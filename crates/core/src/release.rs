use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::Context;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::release_notice::{Platform, ReleaseNotice};
use crate::version::Version;

const PUBLIC_KEY: &str = "46vmOVepLdxypU8GlHKd94GwJtvToGniARSBIwwpMFc=";
const FIRST_RETRY: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bundle {
    LinuxDeb,
    LinuxRpm,
    MacOsArm,
    WindowsX64,
}

impl Bundle {
    pub const ALL: [Self; 4] = [Self::LinuxDeb, Self::LinuxRpm, Self::MacOsArm, Self::WindowsX64];

    pub const fn key(self) -> &'static str {
        match self {
            Self::LinuxDeb => "linux-x86_64-deb",
            Self::LinuxRpm => "linux-x86_64-rpm",
            Self::MacOsArm => "darwin-aarch64",
            Self::WindowsX64 => "windows-x86_64",
        }
    }

    pub const fn file_suffix(self) -> &'static str {
        match self {
            Self::LinuxDeb => "_amd64.deb",
            Self::LinuxRpm => ".x86_64.rpm",
            Self::MacOsArm => "_aarch64.app.tar.gz",
            Self::WindowsX64 => "_x64-setup.exe",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub url: String,
    pub signature: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    version: Version,
    minimum_version: Option<Version>,
    #[serde(default)]
    notices: Vec<ReleaseNotice>,
    platforms: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub version: Version,
    pub install: InstallMethod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallMethod {
    Manual,
    Direct {
        asset: ReleaseAsset,
        notices: Vec<ReleaseNotice>,
    },
}

impl Manifest {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        serde_json::from_str(text).context("the release manifest is malformed")
    }

    pub fn update_for(
        self,
        current: Version,
        platform: Platform,
        bundle: Option<Bundle>,
    ) -> anyhow::Result<Option<AvailableUpdate>> {
        if self.version <= current {
            return Ok(None);
        }
        let install = if self.minimum_version.is_some_and(|minimum| minimum > current) {
            InstallMethod::Manual
        } else {
            let key = bundle.map_or("this installation", Bundle::key);
            let asset = self
                .platforms
                .get(key)
                .and_then(|asset| ReleaseAsset::deserialize(asset).ok())
                .with_context(|| format!("the release has no update for {key}"))?;
            let notices = self
                .notices
                .into_iter()
                .filter(|notice| notice.applies_to(current, platform))
                .collect();
            InstallMethod::Direct { asset, notices }
        };
        Ok(Some(AvailableUpdate {
            version: self.version,
            install,
        }))
    }
}

pub fn next_retry(previous: Option<Duration>, interval: Duration) -> Duration {
    previous.map_or(FIRST_RETRY, |previous| (previous * 2).min(interval))
}

pub fn verify_release(data: &[u8], signature: &str) -> anyhow::Result<()> {
    verify_signature(data, signature, PUBLIC_KEY).context("the download failed its signature check")
}

fn verify_signature(data: &[u8], signature: &str, public_key: &str) -> anyhow::Result<()> {
    let key = VerifyingKey::try_from(BASE64_STANDARD.decode(public_key)?.as_slice())?;
    let signature = Signature::from_slice(&BASE64_STANDARD.decode(signature)?)?;
    Ok(key.verify_strict(data, &signature)?)
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    use super::*;

    const INSTALLED: Version = Version::new(3, 0, 0);

    fn offered(manifest: Value, bundle: Option<Bundle>) -> anyhow::Result<Option<AvailableUpdate>> {
        Manifest::parse(&manifest.to_string())?.update_for(INSTALLED, Platform::Linux, bundle)
    }

    fn asset() -> Value {
        json!({"url": "https://x/tether.rpm", "signature": "c2ln"})
    }

    #[test]
    fn offers_only_a_later_version() {
        for (version, newer) in [("3.0.1", true), ("3.1.0", true), ("3.0.0", false), ("2.9.9", false)] {
            let manifest = json!({"version": version, "platforms": {"linux-x86_64-rpm": asset()}});
            assert_eq!(offered(manifest, Some(Bundle::LinuxRpm)).unwrap().is_some(), newer);
        }
    }

    #[test]
    fn fails_a_newer_release_without_the_installed_bundle() {
        let manifest = json!({
            "version": "3.1.1",
            "platforms": {"linux-x86_64-rpm": asset(), "linux-x86_64-deb": {"url": "https://x/tether.deb"}},
        });
        let error = offered(manifest.clone(), Some(Bundle::LinuxDeb)).unwrap_err();
        assert_eq!(error.to_string(), "the release has no update for linux-x86_64-deb");
        assert!(offered(manifest, None).is_err());
        assert!(Manifest::parse(r#"{"platforms":{}}"#).is_err());
    }

    #[test]
    fn asks_for_a_fresh_install_below_the_minimum_version() {
        let manifest = json!({"version": "3.1.1", "minimumVersion": "3.0.1", "platforms": {}});
        assert_eq!(
            offered(manifest, Some(Bundle::LinuxDeb)).unwrap(),
            Some(AvailableUpdate {
                version: Version::new(3, 1, 1),
                install: InstallMethod::Manual,
            })
        );
    }

    #[test]
    fn selects_the_notices_for_the_installed_version_and_platform() {
        let notice = |id: &str, version: &str, platforms: Value| json!({"id": id, "message": "Read", "fromVersion": version, "throughVersion": version, "platforms": platforms});
        let manifest = json!({
            "version": "3.1.1",
            "platforms": {"linux-x86_64-rpm": asset()},
            "notices": [
                notice("linux", "3.0.0", json!(["linux"])),
                notice("mac", "3.0.0", json!(["darwin"])),
                notice("old", "2.9.9", Value::Null),
            ],
        });
        let update = offered(manifest, Some(Bundle::LinuxRpm)).unwrap().unwrap();
        let InstallMethod::Direct { notices, .. } = update.install else {
            panic!("expected a direct install");
        };
        assert_eq!(
            notices.iter().map(|notice| notice.id.as_str()).collect::<Vec<_>>(),
            ["linux"]
        );
    }

    #[test]
    fn backs_off_a_failed_check_up_to_the_interval() {
        let minutes = |count: u64| Duration::from_secs(count * 60);
        assert_eq!(next_retry(None, minutes(60)), minutes(5));
        assert_eq!(next_retry(Some(minutes(20)), minutes(60)), minutes(40));
        assert_eq!(next_retry(Some(minutes(40)), minutes(60)), minutes(60));
    }

    #[test]
    fn accepts_only_a_download_signed_with_the_release_key() {
        let signing = SigningKey::from_bytes(&[7; 32]);
        let key = BASE64_STANDARD.encode(signing.verifying_key().as_bytes());
        let signature = BASE64_STANDARD.encode(signing.sign(b"release bundle").to_bytes());
        assert!(verify_signature(b"release bundle", &signature, &key).is_ok());
        assert!(verify_signature(b"tampered", &signature, &key).is_err());
        assert!(verify_signature(b"release bundle", "not a signature", &key).is_err());
        assert!(verify_release(b"release bundle", &signature).is_err());
    }
}

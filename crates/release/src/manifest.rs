use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, bail};
use serde::Serialize;
use tether_core::release::{Bundle, ReleaseAsset, verify_release};
use tether_core::version::Version;

use crate::policy::{PublishedRelease, ReleasePolicy, release_policy};
use crate::sign::signature_path;

#[derive(Serialize)]
struct Manifest {
    version: Version,
    platforms: BTreeMap<&'static str, ReleaseAsset>,
    #[serde(flatten)]
    policy: ReleasePolicy,
}

pub fn write_manifest(version: Version, repository: &str, directory: &Path) -> anyhow::Result<()> {
    let releases: Vec<PublishedRelease> = serde_json::from_slice(&published_releases(repository)?)?;
    let manifest = Manifest {
        version,
        platforms: platforms(version, repository, directory)?,
        policy: release_policy(
            version,
            &releases,
            serde_json::from_slice(&fs::read("release-notices.json")?)?,
        )?,
    };
    fs::write(directory.join("latest.json"), serde_json::to_string_pretty(&manifest)?)?;
    Ok(())
}

fn platforms(
    version: Version,
    repository: &str,
    directory: &Path,
) -> anyhow::Result<BTreeMap<&'static str, ReleaseAsset>> {
    let mut platforms = BTreeMap::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(bundle) = bundle_named(&name) else {
            continue;
        };
        let signature = fs::read_to_string(signature_path(&path)).with_context(|| format!("{name} is not signed"))?;
        let signature = signature.trim().to_owned();
        verify_release(&fs::read(&path)?, &signature).with_context(|| format!("{name} has a bad signature"))?;
        let url = format!("https://github.com/{repository}/releases/download/v{version}/{name}");
        platforms.insert(bundle.key(), ReleaseAsset { url, signature });
    }
    for bundle in [Bundle::LinuxDeb, Bundle::LinuxRpm, Bundle::MacOsArm, Bundle::WindowsX64] {
        if !platforms.contains_key(bundle.key()) {
            bail!("no bundle for {}", bundle.key());
        }
    }
    Ok(platforms)
}

fn bundle_named(name: &str) -> Option<Bundle> {
    [
        ("_amd64.deb", Bundle::LinuxDeb),
        (".x86_64.rpm", Bundle::LinuxRpm),
        ("_aarch64.app.tar.gz", Bundle::MacOsArm),
        ("_x64-setup.exe", Bundle::WindowsX64),
    ]
    .into_iter()
    .find_map(|(suffix, bundle)| name.ends_with(suffix).then_some(bundle))
}

fn published_releases(repository: &str) -> anyhow::Result<Vec<u8>> {
    let output = Command::new("gh")
        .args(["api", &format!("repos/{repository}/releases?per_page=100")])
        .output()
        .context("could not run gh")?;
    if !output.status.success() {
        bail!(
            "could not list the releases: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

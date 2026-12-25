use anyhow::bail;
use serde::{Deserialize, Serialize};

use crate::version::Version;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platform {
    #[serde(rename = "linux")]
    Linux,
    #[serde(rename = "darwin")]
    MacOs,
    #[serde(rename = "win32")]
    Windows,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "NoticeFields", rename_all = "camelCase")]
pub struct ReleaseNotice {
    pub id: String,
    pub message: String,
    pub from_version: Version,
    pub through_version: Version,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platforms: Option<Vec<Platform>>,
}

impl ReleaseNotice {
    pub fn applies_to(&self, version: Version, platform: Platform) -> bool {
        (self.from_version..=self.through_version).contains(&version)
            && self
                .platforms
                .as_ref()
                .is_none_or(|platforms| platforms.contains(&platform))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NoticeFields {
    id: String,
    message: String,
    from_version: Version,
    through_version: Version,
    platforms: Option<Vec<Platform>>,
}

impl TryFrom<NoticeFields> for ReleaseNotice {
    type Error = anyhow::Error;

    fn try_from(fields: NoticeFields) -> anyhow::Result<Self> {
        if fields.id.is_empty() || fields.message.is_empty() {
            bail!("a release notice needs an id and a message");
        }
        if fields.from_version > fields.through_version {
            bail!("release notice {} ends before it starts", fields.id);
        }
        Ok(Self {
            id: fields.id,
            message: fields.message,
            from_version: fields.from_version,
            through_version: fields.through_version,
            platforms: fields.platforms,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn rejects_a_malformed_notice() {
        for notice in [
            json!({"id": "", "message": "Read", "fromVersion": "1.0.0", "throughVersion": "1.0.0"}),
            json!({"id": "a", "message": "Read", "fromVersion": "1.0.1", "throughVersion": "1.0.0"}),
            json!({"id": "a", "message": "Read", "fromVersion": "1.0", "throughVersion": "1.0.0"}),
            json!({"id": "a", "message": "Read", "fromVersion": "1.0.0", "throughVersion": "1.0.0", "platforms": ["beos"]}),
        ] {
            assert!(serde_json::from_value::<ReleaseNotice>(notice).is_err());
        }
    }
}

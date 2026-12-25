use std::collections::HashSet;

use anyhow::bail;
use serde::{Deserialize, Serialize};
use tether_core::release_notice::ReleaseNotice;
use tether_core::version::Version;

const DIRECT_UPDATE_LIMIT: usize = 15;

#[derive(Debug, Deserialize)]
pub struct PublishedRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleasePolicy {
    pub minimum_version: Version,
    pub notices: Vec<ReleaseNotice>,
}

pub fn release_policy(
    latest: Version,
    releases: &[PublishedRelease],
    notices: Vec<ReleaseNotice>,
) -> anyhow::Result<ReleasePolicy> {
    let mut previous: Vec<Version> = releases
        .iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| release.tag_name.strip_prefix('v')?.parse().ok())
        .filter(|version| *version < latest)
        .collect();
    previous.sort_by(|a, b| b.cmp(a));
    previous.truncate(DIRECT_UPDATE_LIMIT);
    let minimum_version = previous.last().copied().unwrap_or(Version::new(0, 0, 0));

    let mut ids = HashSet::new();
    if let Some(repeated) = notices.iter().find(|notice| !ids.insert(&notice.id)) {
        bail!("Duplicate release notice: {}", repeated.id);
    }
    Ok(ReleasePolicy {
        minimum_version,
        notices: notices
            .into_iter()
            .filter(|notice| notice.through_version >= minimum_version && notice.from_version < latest)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn releases(patches: std::ops::RangeInclusive<u64>) -> Vec<PublishedRelease> {
        patches
            .map(|patch| PublishedRelease {
                tag_name: format!("v1.0.{patch}"),
                draft: false,
                prerelease: false,
            })
            .collect()
    }

    fn notice(id: &str, from: &str, through: &str) -> ReleaseNotice {
        serde_json::from_value(
            json!({"id": id, "message": "Read this", "fromVersion": from, "throughVersion": through}),
        )
        .unwrap()
    }

    #[test]
    fn limits_direct_updates_and_keeps_notices_that_still_affect_eligible_versions() {
        let notices = vec![notice("old", "1.0.1", "1.0.2"), notice("eligible", "1.0.3", "1.0.4")];
        assert_eq!(
            release_policy(Version::new(1, 0, 18), &releases(1..=17), notices).unwrap(),
            ReleasePolicy {
                minimum_version: Version::new(1, 0, 3),
                notices: vec![notice("eligible", "1.0.3", "1.0.4")],
            }
        );
    }

    #[test]
    fn rejects_duplicate_notice_identifiers() {
        let notices = vec![notice("same", "1.0.1", "1.0.1"), notice("same", "1.0.1", "1.0.1")];
        let error = release_policy(Version::new(1, 0, 2), &releases(1..=1), notices).unwrap_err();
        assert_eq!(error.to_string(), "Duplicate release notice: same");
    }
}

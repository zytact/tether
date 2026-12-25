use std::cmp::Reverse;
use std::sync::LazyLock;

use anyhow::Context;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

use crate::version::Version;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    New,
    Fixed,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChange {
    pub kind: ChangeKind,
    pub scope: Option<String>,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseNotes {
    pub version: Version,
    pub published_at: Option<DateTime<Utc>>,
    pub changes: Vec<ReleaseChange>,
}

#[derive(Deserialize)]
struct PublishedRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    published_at: Option<DateTime<Utc>>,
}

pub fn parse_releases(text: &str, after: Version, through: Version) -> anyhow::Result<Vec<ReleaseNotes>> {
    let releases: Vec<Value> = serde_json::from_str(text).context("the release list is malformed")?;
    let mut notes: Vec<_> = releases
        .into_iter()
        .filter_map(|release| serde_json::from_value::<PublishedRelease>(release).ok())
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let tag = release.tag_name.strip_prefix('v').unwrap_or(&release.tag_name);
            let version = tag.parse().ok()?;
            (version > after && version <= through).then(|| ReleaseNotes {
                version,
                published_at: release.published_at,
                changes: release.body.as_deref().map(parse_changes).unwrap_or_default(),
            })
        })
        .collect();
    notes.sort_by_key(|release| Reverse(release.version));
    Ok(notes)
}

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("valid pattern")
}

fn parse_changes(body: &str) -> Vec<ReleaseChange> {
    static HEADING: LazyLock<Regex> = LazyLock::new(|| pattern(r"^#+\s+(.*)$"));
    static BULLET: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*[-*]\s+(.+)$"));
    static GENERATED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(.*) by @\S+ in \S+$"));

    let mut section = "";
    let mut changes = Vec::new();
    for line in body.lines() {
        if let Some(heading) = HEADING.captures(line) {
            section = heading.get(1).map_or("", |title| title.as_str().trim());
            continue;
        }
        if section == "New Contributors" || section.contains("BREAKING CHANGES") {
            continue;
        }
        let Some(bullet) = BULLET.captures(line) else { continue };
        changes.push(match GENERATED.captures(&bullet[1]) {
            Some(generated) => generated_change(generated[1].trim()),
            None => release_please_change(&bullet[1], section),
        });
    }
    changes
}

fn generated_change(title: &str) -> ReleaseChange {
    static COMMIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(\w+)(?:\(([^)]*)\))?!?:\s*(.+)$"));
    let Some(commit) = COMMIT.captures(title) else {
        return ReleaseChange {
            kind: ChangeKind::Changed,
            scope: None,
            summary: title.into(),
        };
    };
    ReleaseChange {
        kind: match &commit[1] {
            "feat" => ChangeKind::New,
            "fix" => ChangeKind::Fixed,
            _ => ChangeKind::Changed,
        },
        scope: commit
            .get(2)
            .map(|scope| scope.as_str().to_owned())
            .filter(|scope| !scope.is_empty()),
        summary: commit[3].into(),
    }
}

fn release_please_change(line: &str, section: &str) -> ReleaseChange {
    static CLOSES: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i),\s+closes\s+\[.*$"));
    static REFERENCES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s*\(\[(?:#\d+|[0-9a-f]{7,40})\]\([^)]*\)\)"));
    static SCOPED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\*\*([^*]+):\*\*\s*(.+)$"));

    let text = CLOSES.replace(line, "");
    let text = REFERENCES.replace_all(&text, "");
    let (scope, summary) = match SCOPED.captures(&text) {
        Some(scoped) => (Some(scoped[1].to_owned()), plain_text(&scoped[2])),
        None => (None, plain_text(&text)),
    };
    ReleaseChange {
        kind: match section {
            "Features" => ChangeKind::New,
            "Bug Fixes" => ChangeKind::Fixed,
            _ => ChangeKind::Changed,
        },
        scope,
        summary,
    }
}

fn plain_text(markdown: &str) -> String {
    static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[([^\]]*)\]\([^)]*\)"));
    LINK.replace_all(markdown, "$1")
        .replace("**", "")
        .replace('`', "")
        .trim()
        .into()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn change(kind: ChangeKind, scope: Option<&str>, summary: &str) -> ReleaseChange {
        ReleaseChange {
            kind,
            scope: scope.map(Into::into),
            summary: summary.into(),
        }
    }

    #[test]
    fn collects_the_notes_between_the_installed_and_target_versions() {
        let release = |tag: &str, draft: bool, body: &str| json!({"tag_name": tag, "draft": draft, "prerelease": false, "body": body, "published_at": "2026-01-01T00:00:00Z"});
        let releases = json!([
            release("v2.9.0", false, "* feat: too old"),
            release("v3.0.1", false, "* tidy the docs by @a in https://x"),
            release("v3.1.0", false, "* feat(ui): show progress by @a in https://x\n* fix: retry installs by @a in https://x"),
            release("v3.1.1", true, "* feat: draft"),
            release("v3.2.0", false, "* feat: too new"),
            {"tag_name": 3},
        ]);
        let notes = parse_releases(&releases.to_string(), Version::new(3, 0, 0), Version::new(3, 1, 1)).unwrap();
        let versions: Vec<_> = notes.iter().map(|release| release.version.to_string()).collect();
        assert_eq!(versions, ["3.1.0", "3.0.1"]);
        assert!(notes[0].published_at.is_some());
        assert_eq!(
            notes[0].changes,
            [
                change(ChangeKind::New, Some("ui"), "show progress"),
                change(ChangeKind::Fixed, None, "retry installs"),
            ]
        );
        assert_eq!(notes[1].changes, [change(ChangeKind::Changed, None, "tidy the docs")]);
    }

    #[test]
    fn reads_release_please_notes_as_plain_text_grouped_by_section() {
        let body = "\
## [3.4.0](https://x/compare/v3.3.0...v3.4.0) (2026-10-03)
### ⚠ BREAKING CHANGES
* **tray:** drop the old icon
### Features
* **tray:** drop the old icon ([#30](https://x/30)) ([abc1234](https://x/abc1234))
* color the tray by wear ([#27](https://x/27)) ([820785c](https://x/820785c))  
### Bug Fixes
* keep `vp check` and [docs](https://x/docs) readable ([def5678](https://x/def5678))
* show the ([setup guide](https://x/setup)) ([#31](https://x/31)) ([0a1b2c3](https://x/0a1b2c3)), closes [#26](https://x/26)";
        assert_eq!(
            parse_changes(body),
            [
                change(ChangeKind::New, Some("tray"), "drop the old icon"),
                change(ChangeKind::New, None, "color the tray by wear"),
                change(ChangeKind::Fixed, None, "keep vp check and docs readable"),
                change(ChangeKind::Fixed, None, "show the (setup guide)"),
            ]
        );
    }
}

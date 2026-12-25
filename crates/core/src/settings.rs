use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::json_file::read_json_file;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub above: u64,
    pub below: u64,
    pub above_enabled: bool,
    pub below_enabled: bool,
    pub sound_path: Option<PathBuf>,
    pub urgency: Urgency,
    pub interval_seconds: u64,
    pub notify_attempts: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            above: 85,
            below: 20,
            above_enabled: true,
            below_enabled: true,
            sound_path: None,
            urgency: Urgency::Normal,
            interval_seconds: 120,
            notify_attempts: 15,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberSetting {
    Above,
    Below,
    IntervalSeconds,
    NotifyAttempts,
}

impl NumberSetting {
    pub const fn range(self) -> RangeInclusive<u64> {
        const LARGEST_JSON_INTEGER: u64 = (1 << 53) - 1;
        match self {
            Self::Above | Self::Below => 0..=100,
            Self::IntervalSeconds => 1..=86_400,
            Self::NotifyAttempts => 1..=LARGEST_JSON_INTEGER,
        }
    }

    pub fn parse(self, text: &str) -> Result<u64, String> {
        let range = self.range();
        text.trim()
            .parse()
            .ok()
            .filter(|value| range.contains(value))
            .ok_or_else(|| format!("Enter a whole number from {} to {}.", range.start(), range.end()))
    }

    pub fn step(self, text: &str, by: i64) -> Option<u64> {
        let range = self.range();
        let value: u64 = text.trim().parse().ok()?;
        Some(value.saturating_add_signed(by).clamp(*range.start(), *range.end()))
    }

    pub fn get(self, settings: &Settings) -> u64 {
        match self {
            Self::Above => settings.above,
            Self::Below => settings.below,
            Self::IntervalSeconds => settings.interval_seconds,
            Self::NotifyAttempts => settings.notify_attempts,
        }
    }

    pub fn set(self, settings: &mut Settings, value: u64) {
        let field = match self {
            Self::Above => &mut settings.above,
            Self::Below => &mut settings.below,
            Self::IntervalSeconds => &mut settings.interval_seconds,
            Self::NotifyAttempts => &mut settings.notify_attempts,
        };
        *field = value;
    }
}

pub fn load_settings(path: &Path) -> Settings {
    let Some(Value::Object(saved)) = read_json_file(path) else {
        return Settings::default();
    };
    let mut settings = Settings::default();
    restore(&saved, "aboveEnabled", &mut settings.above_enabled, |_| true);
    restore(&saved, "belowEnabled", &mut settings.below_enabled, |_| true);
    restore(&saved, "urgency", &mut settings.urgency, |_| true);
    restore(&saved, "soundPath", &mut settings.sound_path, |path| {
        path.as_ref().is_none_or(|path| !path.as_os_str().is_empty())
    });
    for (key, setting) in [
        ("above", NumberSetting::Above),
        ("below", NumberSetting::Below),
        ("intervalSeconds", NumberSetting::IntervalSeconds),
        ("notifyAttempts", NumberSetting::NotifyAttempts),
    ] {
        let mut value = setting.get(&settings);
        restore(&saved, key, &mut value, |value| setting.range().contains(value));
        setting.set(&mut settings, value);
    }
    settings
}

fn restore<T: DeserializeOwned>(saved: &Map<String, Value>, key: &str, field: &mut T, valid: impl Fn(&T) -> bool) {
    let Some(value) = saved.get(key) else { return };
    match T::deserialize(value) {
        Ok(value) if valid(&value) => *field = value,
        _ => eprintln!("Ignoring the saved {key} setting."),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::json_file::write_json_file;

    #[test]
    fn starts_from_the_defaults_and_survives_a_reload() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("nested").join("settings.json");
        assert_eq!(load_settings(&file), Settings::default());
        let changed = Settings {
            above: 90,
            sound_path: Some("/tmp/alert.wav".into()),
            ..Settings::default()
        };
        write_json_file(&file, &changed).unwrap();
        assert_eq!(load_settings(&file), changed);
    }

    #[test]
    fn falls_back_per_field() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("settings.json");
        fs::write(
            &file,
            r#"{"above":101,"below":15,"urgency":"loud","notifyAttempts":0,"soundPath":"","unknown":true}"#,
        )
        .unwrap();
        assert_eq!(
            load_settings(&file),
            Settings {
                below: 15,
                ..Settings::default()
            }
        );
        fs::write(&file, "not json").unwrap();
        assert_eq!(load_settings(&file), Settings::default());
    }

    #[test]
    fn reads_the_file_the_electron_app_saved() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("settings.json");
        fs::write(
            &file,
            r#"{"above":90,"below":15,"aboveEnabled":false,"belowEnabled":true,"soundPath":"/tmp/a.wav","urgency":"critical","intervalSeconds":30,"notifyAttempts":3}"#,
        )
        .unwrap();
        assert_eq!(
            load_settings(&file),
            Settings {
                above: 90,
                below: 15,
                above_enabled: false,
                below_enabled: true,
                sound_path: Some("/tmp/a.wav".into()),
                urgency: Urgency::Critical,
                interval_seconds: 30,
                notify_attempts: 3,
            }
        );
    }

    #[test]
    fn accepts_only_whole_numbers_in_range() {
        assert_eq!(NumberSetting::Above.parse(" 100 "), Ok(100));
        assert_eq!(NumberSetting::IntervalSeconds.parse("86400"), Ok(86_400));
        for text in ["101", "-1", "1.5", "", "ten"] {
            assert_eq!(
                NumberSetting::Below.parse(text),
                Err("Enter a whole number from 0 to 100.".into())
            );
        }
        assert!(NumberSetting::IntervalSeconds.parse("0").is_err());
        assert!(NumberSetting::NotifyAttempts.parse("0").is_err());
    }

    #[test]
    fn steps_within_the_range() {
        assert_eq!(NumberSetting::Above.step("100", 1), Some(100));
        assert_eq!(NumberSetting::Above.step("0", -1), Some(0));
        assert_eq!(NumberSetting::NotifyAttempts.step("5000000", 1), Some(5_000_001));
        assert_eq!(NumberSetting::IntervalSeconds.step("ten", 1), None);
    }
}

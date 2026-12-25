use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::battery::{BatteryCheck, WholePercent, battery_health};
use crate::json_file::read_json_file;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthSample {
    pub day: NaiveDate,
    pub health: WholePercent,
}

pub fn record_health(history: &mut Vec<HealthSample>, check: &BatteryCheck) -> bool {
    let Some(health) = battery_health(Some(check)) else {
        return false;
    };
    let day = check.checked_at.date_naive();
    match history.last_mut() {
        Some(last) if day < last.day => return false,
        Some(last) if day == last.day => {
            let changed = last.health != health;
            last.health = health;
            return changed;
        }
        _ => history.push(HealthSample { day, health }),
    }
    true
}

pub fn load_health_history(path: &Path) -> Vec<HealthSample> {
    let Some(Value::Array(saved)) = read_json_file(path) else {
        return Vec::new();
    };
    saved
        .into_iter()
        .filter_map(|sample| serde_json::from_value::<HealthSample>(sample).ok())
        .map(|sample| (sample.day, sample.health))
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .map(|(day, health)| HealthSample { day, health })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chrono::{Local, TimeZone};

    use super::*;
    use crate::battery::BatteryReading;

    fn check(day: u32, hour: u32, health: Option<f64>) -> BatteryCheck {
        BatteryCheck {
            checked_at: Local.with_ymd_and_hms(2026, 9, day, hour, 0, 0).unwrap(),
            result: Ok(BatteryReading {
                percent: 50.0,
                charging: false,
                health,
            }),
        }
    }

    fn sample(day: u32, health: f64) -> HealthSample {
        HealthSample {
            day: NaiveDate::from_ymd_opt(2026, 9, day).unwrap(),
            health: WholePercent::rounded(health),
        }
    }

    #[test]
    fn keeps_the_last_health_of_each_day() {
        let mut history = Vec::new();
        for check in [
            check(1, 9, Some(101.0)),
            check(2, 9, Some(90.4)),
            check(2, 18, Some(88.6)),
            check(4, 9, Some(88.0)),
        ] {
            assert!(record_health(&mut history, &check));
        }
        assert_eq!(history, [sample(1, 100.0), sample(2, 89.0), sample(4, 88.0)]);
    }

    #[test]
    fn reports_no_change_when_nothing_new_is_recorded() {
        let mut history = vec![sample(2, 90.0)];
        let failed = BatteryCheck {
            result: Err("No battery found.".into()),
            ..check(3, 9, None)
        };
        for check in [
            check(2, 18, Some(90.2)),
            check(3, 9, None),
            check(1, 9, Some(80.0)),
            failed,
        ] {
            assert!(!record_health(&mut history, &check));
        }
        assert_eq!(history, [sample(2, 90.0)]);
    }

    #[test]
    fn drops_malformed_samples_and_keeps_one_per_day_oldest_first() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("health-history.json");
        assert_eq!(load_health_history(&file), []);
        fs::write(
            &file,
            r#"[
                {"day":"2026-09-03","health":89},
                {"day":"2026-09-01","health":91},
                {"day":"2026-09-03","health":88},
                {"day":"yesterday","health":90},
                {"day":"2026-02-31","health":90},
                {"day":"2026-09-02","health":90.5},
                {"day":"2026-09-02","health":101},
                {"day":"2026-09-02"}
            ]"#,
        )
        .unwrap();
        assert_eq!(load_health_history(&file), [sample(1, 91.0), sample(3, 88.0)]);
    }
}

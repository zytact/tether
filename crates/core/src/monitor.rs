use std::time::{Duration, Instant};

use crate::alerts::{AlertSession, ChangeEffect, crossed_threshold, next_alert, settings_changed};
use crate::battery::BatteryReading;
use crate::settings::Settings;

pub struct Monitor {
    settings: Settings,
    session: Option<AlertSession>,
    next_check: Instant,
}

impl Monitor {
    pub fn new(settings: Settings, now: Instant) -> Self {
        Self {
            settings,
            session: None,
            next_check: now,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn next_check(&self) -> Instant {
        self.next_check
    }

    pub fn update(&mut self, next: Settings, now: Instant) {
        let (session, effect) = settings_changed(self.session, &self.settings, &next);
        self.session = session;
        self.settings = next;
        match effect {
            ChangeEffect::CheckNow => self.next_check = now,
            ChangeEffect::RestartInterval => self.schedule(now),
            ChangeEffect::KeepSchedule => {}
        }
    }

    pub fn finish_check(&mut self, reading: Option<&BatteryReading>, now: Instant) -> bool {
        self.schedule(now);
        let Some(reading) = reading else { return false };
        let crossed = crossed_threshold(&self.settings, reading);
        let (session, alert) = next_alert(self.session, crossed, self.settings.notify_attempts);
        self.session = session;
        alert
    }

    fn schedule(&mut self, now: Instant) {
        self.next_check = now + Duration::from_secs(self.settings.interval_seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOW: BatteryReading = BatteryReading {
        percent: 10.0,
        charging: false,
        health: None,
    };

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    fn checked_once(start: Instant) -> Monitor {
        let settings = Settings {
            interval_seconds: 60,
            ..Settings::default()
        };
        let mut monitor = Monitor::new(settings, start);
        assert_eq!(monitor.next_check(), start);
        assert!(monitor.finish_check(Some(&LOW), start));
        monitor
    }

    #[test]
    fn checks_on_the_interval_even_after_a_failed_reading() {
        let start = Instant::now();
        let mut monitor = checked_once(start);
        assert_eq!(monitor.next_check(), start + seconds(60));
        assert!(!monitor.finish_check(None, start + seconds(60)));
        assert_eq!(monitor.next_check(), start + seconds(120));
    }

    #[test]
    fn checks_at_once_when_a_threshold_changes_then_restarts_the_interval() {
        let start = Instant::now();
        let mut monitor = checked_once(start);
        let changed = start + seconds(30);
        let next = Settings {
            below: 60,
            ..monitor.settings().clone()
        };
        monitor.update(next, changed);
        assert_eq!(monitor.next_check(), changed);
        assert!(monitor.finish_check(Some(&LOW), changed));
        assert_eq!(monitor.next_check(), changed + seconds(60));
    }

    #[test]
    fn keeps_the_next_check_through_a_sound_change_and_moves_it_on_an_interval_change() {
        let start = Instant::now();
        let mut monitor = checked_once(start);
        let changed = start + seconds(30);
        let louder = Settings {
            sound_path: Some("/tmp/alert.wav".into()),
            ..monitor.settings().clone()
        };
        monitor.update(louder, changed);
        assert_eq!(monitor.next_check(), start + seconds(60));
        let sooner = Settings {
            interval_seconds: 10,
            ..monitor.settings().clone()
        };
        monitor.update(sooner, changed);
        assert_eq!(monitor.next_check(), changed + seconds(10));
    }

    #[test]
    fn a_change_during_a_reading_is_covered_by_that_reading() {
        let start = Instant::now();
        let mut monitor = Monitor::new(Settings::default(), start);
        let landed = start + seconds(1);
        let next = Settings {
            below: 5,
            ..Settings::default()
        };
        monitor.update(next, start);
        assert!(!monitor.finish_check(Some(&LOW), landed));
        assert_eq!(monitor.next_check(), landed + seconds(120));
    }
}

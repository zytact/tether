use crate::battery::BatteryReading;
use crate::settings::Settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Threshold {
    Above,
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertSession {
    pub threshold: Threshold,
    pub sent: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeEffect {
    CheckNow,
    RestartInterval,
    KeepSchedule,
}

pub fn crossed_threshold(settings: &Settings, reading: &BatteryReading) -> Option<Threshold> {
    if reading.charging {
        (settings.above_enabled && reading.percent >= settings.above as f64).then_some(Threshold::Above)
    } else {
        (settings.below_enabled && reading.percent <= settings.below as f64).then_some(Threshold::Below)
    }
}

pub fn next_alert(
    session: Option<AlertSession>,
    crossed: Option<Threshold>,
    notify_attempts: u64,
) -> (Option<AlertSession>, bool) {
    let Some(threshold) = crossed else {
        return (None, false);
    };
    let sent = session
        .filter(|session| session.threshold == threshold)
        .map_or(0, |session| session.sent);
    let alert = sent < notify_attempts;
    let sent = sent + u64::from(alert);
    (Some(AlertSession { threshold, sent }), alert)
}

pub fn settings_changed(
    session: Option<AlertSession>,
    previous: &Settings,
    next: &Settings,
) -> (Option<AlertSession>, ChangeEffect) {
    let above_changed = (previous.above, previous.above_enabled) != (next.above, next.above_enabled);
    let below_changed = (previous.below, previous.below_enabled) != (next.below, next.below_enabled);
    if above_changed || below_changed {
        let keeps_session = session.is_some_and(|session| match session.threshold {
            Threshold::Above => !above_changed,
            Threshold::Below => !below_changed,
        });
        return match keeps_session {
            true => (session, ChangeEffect::KeepSchedule),
            false => (None, ChangeEffect::CheckNow),
        };
    }
    match previous.interval_seconds == next.interval_seconds {
        true => (session, ChangeEffect::KeepSchedule),
        false => (session, ChangeEffect::RestartInterval),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Urgency;

    fn reading(percent: f64, charging: bool) -> BatteryReading {
        BatteryReading {
            percent,
            charging,
            health: None,
        }
    }

    fn session(threshold: Threshold, sent: u64) -> Option<AlertSession> {
        Some(AlertSession { threshold, sent })
    }

    #[test]
    fn a_threshold_includes_itself_and_follows_the_charging_state() {
        let settings = Settings::default();
        for (percent, charging, crossed) in [
            (85.0, true, Some(Threshold::Above)),
            (84.9, true, None),
            (20.0, false, Some(Threshold::Below)),
            (20.1, false, None),
            (95.0, false, None),
            (5.0, true, None),
        ] {
            assert_eq!(crossed_threshold(&settings, &reading(percent, charging)), crossed);
        }
    }

    #[test]
    fn a_switched_off_threshold_is_never_crossed() {
        let settings = Settings {
            above_enabled: false,
            below_enabled: false,
            ..Settings::default()
        };
        assert_eq!(crossed_threshold(&settings, &reading(95.0, true)), None);
        assert_eq!(crossed_threshold(&settings, &reading(5.0, false)), None);
    }

    fn alerts(crossings: &[Option<Threshold>], attempts: u64) -> Vec<bool> {
        crossings
            .iter()
            .scan(None, |session, crossed| {
                let (next, alert) = next_alert(*session, *crossed, attempts);
                *session = next;
                Some(alert)
            })
            .collect()
    }

    #[test]
    fn a_session_stops_at_the_limit_until_the_battery_leaves_the_threshold() {
        let below = Some(Threshold::Below);
        assert_eq!(
            alerts(&[below, below, below, below, None, below], 2),
            [true, true, false, false, false, true]
        );
    }

    #[test]
    fn moving_straight_to_the_other_threshold_starts_a_fresh_session() {
        let (above, below) = (Some(Threshold::Above), Some(Threshold::Below));
        assert_eq!(alerts(&[above, above, below], 2), [true, true, true]);
    }

    #[test]
    fn raising_the_limit_resumes_a_spent_session() {
        let spent = session(Threshold::Above, 2);
        assert_eq!(next_alert(spent, Some(Threshold::Above), 2), (spent, false));
        assert_eq!(
            next_alert(spent, Some(Threshold::Above), 3),
            (session(Threshold::Above, 3), true)
        );
    }

    #[test]
    fn a_changed_threshold_ends_its_session_and_checks_at_once() {
        let spent = session(Threshold::Above, 15);
        let defaults = Settings::default();
        let raised = Settings {
            above: 90,
            ..Settings::default()
        };
        let above_off = Settings {
            above_enabled: false,
            ..Settings::default()
        };
        let below_off = Settings {
            below_enabled: false,
            ..Settings::default()
        };
        assert_eq!(
            settings_changed(spent, &defaults, &raised),
            (None, ChangeEffect::CheckNow)
        );
        assert_eq!(
            settings_changed(spent, &defaults, &above_off),
            (None, ChangeEffect::CheckNow)
        );
        assert_eq!(
            settings_changed(None, &below_off, &defaults),
            (None, ChangeEffect::CheckNow)
        );
    }

    #[test]
    fn a_changed_threshold_leaves_the_other_ones_session_and_schedule() {
        let below = session(Threshold::Below, 1);
        let raised = Settings {
            above: 90,
            ..Settings::default()
        };
        assert_eq!(
            settings_changed(below, &Settings::default(), &raised),
            (below, ChangeEffect::KeepSchedule)
        );
    }

    #[test]
    fn only_a_new_interval_restarts_the_schedule() {
        let below = session(Threshold::Below, 1);
        let sooner = Settings {
            interval_seconds: 30,
            ..Settings::default()
        };
        let louder = Settings {
            sound_path: Some("/tmp/alert.wav".into()),
            urgency: Urgency::Critical,
            notify_attempts: 3,
            ..Settings::default()
        };
        assert_eq!(
            settings_changed(below, &Settings::default(), &sooner),
            (below, ChangeEffect::RestartInterval)
        );
        assert_eq!(
            settings_changed(below, &Settings::default(), &louder),
            (below, ChangeEffect::KeepSchedule)
        );
    }
}

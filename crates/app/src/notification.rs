use notify_rust::Notification;
use tether_core::battery::BatteryReading;
use tether_core::settings::Settings;

use crate::identity::IDENTITY;

pub fn send_alert(reading: &BatteryReading, settings: &Settings) {
    if let Err(error) = alert_notification(reading, settings).show() {
        eprintln!("Failed to send the notification: {error}");
    }
}

fn alert_notification(reading: &BatteryReading, settings: &Settings) -> Notification {
    let state = if reading.charging { "Charging" } else { "Discharging" };
    let mut notification = Notification::new();
    notification
        .appname(IDENTITY.product_name)
        .summary(&format!("Battery Status: {state}"))
        .body(&format!("Charge: {}%", reading.percent.round()));
    add_platform_details(&mut notification, settings);
    notification
}

#[cfg(target_os = "linux")]
fn add_platform_details(notification: &mut Notification, settings: &Settings) {
    notification.icon(crate::identity::EXECUTABLE_NAME);
    for hint in hints(settings) {
        notification.hint(hint);
    }
}

#[cfg(target_os = "linux")]
fn hints(settings: &Settings) -> [notify_rust::Hint; 3] {
    use notify_rust::{Hint, Urgency};
    use tether_core::settings;

    [
        Hint::DesktopEntry(IDENTITY.product_name.into()),
        Hint::SuppressSound(settings.sound_path.is_some()),
        Hint::Urgency(match settings.urgency {
            settings::Urgency::Low => Urgency::Low,
            settings::Urgency::Normal => Urgency::Normal,
            settings::Urgency::Critical => Urgency::Critical,
        }),
    ]
}

#[cfg(not(target_os = "linux"))]
fn add_platform_details(notification: &mut Notification, settings: &Settings) {
    #[cfg(windows)]
    notification.app_id(IDENTITY.app_id);
    if settings.sound_path.is_none() {
        notification.sound_name(if cfg!(windows) {
            "Default"
        } else {
            "NSUserNotificationDefaultSoundName"
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_charging_state_and_rounds_the_charge() {
        let reading = BatteryReading {
            percent: 12.5,
            charging: false,
            health: None,
        };
        let notification = alert_notification(&reading, &Settings::default());
        assert_eq!(notification.summary, "Battery Status: Discharging");
        assert_eq!(notification.body, "Charge: 13%");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn carries_the_urgency_and_silences_the_system_sound_for_a_chosen_one() {
        use notify_rust::{Hint, Urgency};
        use tether_core::settings;

        let [_, silent, _] = hints(&Settings::default());
        assert_eq!(silent, Hint::SuppressSound(false));
        let [_, silent, urgency] = hints(&Settings {
            urgency: settings::Urgency::Critical,
            sound_path: Some("/tmp/alert.wav".into()),
            ..Settings::default()
        });
        assert_eq!(silent, Hint::SuppressSound(true));
        assert_eq!(urgency, Hint::Urgency(Urgency::Critical));
    }
}

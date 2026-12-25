use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Instant;

use chrono::Local;
use tether_core::battery::{BatteryCheck, BatteryReading, read_battery};
use tether_core::monitor::Monitor;
use tether_core::settings::Settings;

pub trait MonitorEffects: Send + 'static {
    fn checked(&self, check: BatteryCheck);
    fn alert(&self, reading: &BatteryReading, settings: &Settings);
}

pub fn spawn(settings: Settings, power_supply: PathBuf, effects: impl MonitorEffects) -> Sender<Settings> {
    let (sender, changes) = mpsc::channel();
    thread::spawn(move || {
        let mut monitor = Monitor::new(settings, Instant::now());
        loop {
            let wait = monitor.next_check().saturating_duration_since(Instant::now());
            match changes.recv_timeout(wait) {
                Ok(next) => {
                    monitor.update(next, Instant::now());
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let result = read_battery(&power_supply);
            for next in changes.try_iter() {
                monitor.update(next, Instant::now());
            }
            let alert = monitor.finish_check(result.as_ref().ok(), Instant::now());
            if let Err(error) = &result {
                eprintln!("Failed to read the battery: {error:#}");
            }
            if let (true, Ok(reading)) = (alert, &result) {
                effects.alert(reading, monitor.settings());
            }
            effects.checked(BatteryCheck {
                checked_at: Local::now(),
                result: result.map_err(|error| format!("{error:#}")),
            });
        }
    });
    sender
}

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use tether_core::battery::{BatteryCheck, WholePercent, battery_health, battery_label, health_label};
use tether_core::health_icon::{IconShape, health_icon};
use tether_core::version::Version;

use crate::app;
use crate::identity::{IDENTITY, PREVIEW};
use crate::ui::Tray;

pub fn create() -> Result<Tray, slint::PlatformError> {
    let tray = Tray::new()?;
    tray.set_product_name(IDENTITY.product_name.into());
    tray.set_preview(PREVIEW);
    tray.on_show_window(|| app::with_app(|app| app.show_window()));
    tray.on_quit(|| slint::quit_event_loop().expect("the event loop is running"));
    show_check(&tray, None);
    show_when_ready(&tray);
    Ok(tray)
}

pub fn show_check(tray: &Tray, check: Option<&BatteryCheck>) {
    let health = battery_health(check);
    tray.set_battery(battery_label(check).into());
    tray.set_health(health_label(check).into());
    if cfg!(target_os = "macos") {
        let title = health.map(|health| format!("{}%", health.get()));
        tray.set_menu_bar_title(title.unwrap_or_default().into());
    } else {
        tray.set_health_icon(health.map(health_image).unwrap_or_default());
        tray.set_menu_bar_title(IDENTITY.product_name.into());
    }
}

pub fn show_update(tray: &Tray, version: Option<Version>) {
    tray.set_update_version(version.map(|version| version.to_string()).unwrap_or_default().into());
}

fn health_image(health: WholePercent) -> Image {
    let shape = if cfg!(windows) {
        IconShape::Square
    } else {
        IconShape::Wide
    };
    let icon = health_icon(health, shape);
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        &icon.rgba,
        icon.width as u32,
        icon.height as u32,
    ))
}

#[cfg(not(target_os = "linux"))]
fn show_when_ready(tray: &Tray) {
    tray.set_has_host(true);
}

#[cfg(target_os = "linux")]
fn show_when_ready(tray: &Tray) {
    use std::thread;
    use std::time::Duration;

    let tray = tray.as_weak();
    thread::spawn(move || {
        while !has_tray_host().unwrap_or(false) {
            thread::sleep(Duration::from_secs(2));
        }
        let _ = tray.upgrade_in_event_loop(|tray| tray.set_has_host(true));
    });
}

#[cfg(target_os = "linux")]
fn has_tray_host() -> zbus::Result<bool> {
    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    let bus = zbus::blocking::Connection::session()?;
    zbus::blocking::Proxy::new(&bus, WATCHER, "/StatusNotifierWatcher", WATCHER)?
        .get_property("IsStatusNotifierHostRegistered")
}

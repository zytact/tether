use std::cell::RefCell;
use std::thread;
use std::time::Duration;

use anyhow::Context;
use ksni::MenuItem;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use tether_core::battery::{BatteryCheck, WholePercent, battery_health, battery_label, health_label};
use tether_core::health_icon::{HealthIcon, IconShape, health_icon};
use tether_core::version::Version;

use crate::app;
use crate::identity::{IDENTITY, PREVIEW};

const RETRY_DELAY: Duration = Duration::from_secs(2);

const MARK: &[u8] = if PREVIEW {
    include_bytes!("../../../build/icons/preview/tray.png")
} else {
    include_bytes!("../../../build/icons/tray.png")
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Gnome,
    Other,
}

pub struct Tray {
    item: RefCell<Item>,
    shown: RefCell<Option<Handle<Item>>>,
}

#[derive(Clone)]
struct Item {
    status: Status,
    icon: Icon,
}

#[derive(Clone, PartialEq)]
struct Status {
    host: Host,
    battery: String,
    health: Option<WholePercent>,
    health_label: String,
    update: Option<Version>,
}

#[derive(Clone)]
enum Icon {
    File(String),
    Pixels(ksni::Icon),
}

pub fn create() -> anyhow::Result<Tray> {
    let tray = Tray {
        item: RefCell::new(Item {
            status: Status {
                host: Host::Other,
                battery: battery_label(None),
                health: None,
                health_label: health_label(None),
                update: None,
            },
            icon: Icon::Pixels(mark()?),
        }),
        shown: RefCell::new(None),
    };
    thread::spawn(join_when_ready);
    Ok(tray)
}

fn join_when_ready() {
    let host = loop {
        match tray_host() {
            Ok(Some(host)) => break host,
            _ => thread::sleep(RETRY_DELAY),
        }
    };
    app::with_app(move |app| app.tray_host_joined(host));
}

pub fn show_check(tray: &Tray, check: Option<&BatteryCheck>) {
    tray.change(|status| {
        status.battery = battery_label(check);
        status.health = battery_health(check);
        status.health_label = health_label(check);
    });
}

pub fn show_update(tray: &Tray, version: Option<Version>) {
    tray.change(|status| status.update = version);
}

impl Tray {
    pub fn join(&self, host: Host) {
        self.change(|status| status.host = host);
        match self.item.borrow().clone().spawn() {
            Ok(handle) => *self.shown.borrow_mut() = Some(handle),
            Err(error) => {
                eprintln!("Failed to show the tray icon: {error}");
                thread::spawn(|| {
                    thread::sleep(RETRY_DELAY);
                    join_when_ready();
                });
            }
        }
    }

    fn change(&self, change: impl FnOnce(&mut Status)) {
        let mut item = self.item.borrow_mut();
        let previous = item.status.clone();
        change(&mut item.status);
        if item.status == previous {
            return;
        }
        if (item.status.host, item.status.health) != (previous.host, previous.health) {
            match draw_icon(item.status.host, item.status.health) {
                Ok(icon) => item.icon = icon,
                Err(error) => eprintln!("Failed to draw the tray icon: {error:#}"),
            }
        }
        if let Some(shown) = self.shown.borrow().as_ref() {
            let next = item.clone();
            shown.update(move |item| *item = next);
        }
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        IDENTITY.app_id.into()
    }

    fn title(&self) -> String {
        IDENTITY.product_name.into()
    }

    fn icon_name(&self) -> String {
        match &self.icon {
            Icon::File(path) => path.clone(),
            Icon::Pixels(_) => String::new(),
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        match &self.icon {
            Icon::File(_) => Vec::new(),
            Icon::Pixels(pixels) => vec![pixels.clone()],
        }
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: format!(
                "{}\n{}\n{}",
                IDENTITY.product_name, self.status.battery, self.status.health_label
            ),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        open_window();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let update = self
            .status
            .update
            .map(|version| action(format!("Update to v{version}"), open_window));
        [
            reading(&self.status.battery),
            reading(&self.status.health_label),
            MenuItem::Separator,
        ]
        .into_iter()
        .chain(update)
        .chain([
            action(format!("Open {}", IDENTITY.product_name), open_window),
            action("Quit".into(), || {
                app::with_app(|_| slint::quit_event_loop().expect("the event loop is running"));
            }),
        ])
        .collect()
    }
}

fn open_window() {
    app::with_app(|app| app.show_window());
}

fn reading(label: &str) -> MenuItem<Item> {
    StandardItem {
        label: label.into(),
        enabled: false,
        ..Default::default()
    }
    .into()
}

fn action(label: String, run: fn()) -> MenuItem<Item> {
    StandardItem {
        label,
        activate: Box::new(move |_| run()),
        ..Default::default()
    }
    .into()
}

fn draw_icon(host: Host, health: Option<WholePercent>) -> anyhow::Result<Icon> {
    let Some(health) = health else {
        return mark().map(Icon::Pixels);
    };
    let icon = health_icon(health, IconShape::Wide);
    if host == Host::Gnome {
        match save_for_gnome(health, &icon) {
            Ok(path) => return Ok(Icon::File(path)),
            Err(error) => eprintln!("Failed to save the tray icon, so GNOME will shrink it: {error:#}"),
        }
    }
    Ok(Icon::Pixels(pixels(icon.width as u32, icon.height as u32, icon.rgba)))
}

fn save_for_gnome(health: WholePercent, icon: &HealthIcon) -> anyhow::Result<String> {
    let directory = dirs::runtime_dir()
        .context("this session has no runtime directory")?
        .join(IDENTITY.app_id);
    std::fs::create_dir_all(&directory)?;
    let path = directory.join(format!("health-{}.png", health.get()));
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, icon.width as u32, icon.height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&icon.rgba)?;
    std::fs::write(&path, encoded)?;
    path.into_os_string()
        .into_string()
        .ok()
        .context("the runtime directory is not valid UTF-8")
}

fn mark() -> anyhow::Result<ksni::Icon> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(MARK));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info()?;
    let mut rgba = vec![0; reader.output_buffer_size().context("the mark is too large")?];
    let frame = reader.next_frame(&mut rgba)?;
    Ok(pixels(frame.width, frame.height, rgba))
}

fn pixels(width: u32, height: u32, mut data: Vec<u8>) -> ksni::Icon {
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    ksni::Icon {
        width: width as i32,
        height: height as i32,
        data,
    }
}

fn tray_host() -> zbus::Result<Option<Host>> {
    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    let bus = zbus::blocking::Connection::session()?;
    let has_host: bool = zbus::blocking::Proxy::new(&bus, WATCHER, "/StatusNotifierWatcher", WATCHER)?
        .get_property("IsStatusNotifierHostRegistered")?;
    if !has_host {
        return Ok(None);
    }
    let names = zbus::blocking::fdo::DBusProxy::new(&bus)?;
    let watcher = names.get_name_owner(WATCHER.try_into()?)?;
    let is_gnome = names
        .get_name_owner("org.gnome.Shell".try_into()?)
        .is_ok_and(|shell| shell == watcher);
    Ok(Some(if is_gnome { Host::Gnome } else { Host::Other }))
}

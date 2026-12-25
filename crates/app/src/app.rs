use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;

use anyhow::Context;
use slint::{CloseRequestResponse, ComponentHandle};
use tether_core::battery::{BatteryCheck, BatteryReading};
use tether_core::health_history::{HealthSample, load_health_history, record_health};
use tether_core::json_file::write_json_file;
use tether_core::release::{AvailableUpdate, InstallMethod};
use tether_core::settings::{NumberSetting, Settings, load_settings};

use crate::identity::PREVIEW;
use crate::monitor_thread::{self, MonitorEffects};
use crate::tray::Tray;
use crate::ui::{NotesState, SettingsWindow};
use crate::updater::{InstallProgress, Updater};
use crate::{notification, open_at_login, sound, tray, window};

thread_local! {
    static APP: OnceCell<App> = const { OnceCell::new() };
}

pub struct App {
    tray: Tray,
    window: RefCell<Option<SettingsWindow>>,
    executable: PathBuf,
    settings: RefCell<Settings>,
    settings_path: PathBuf,
    monitor: Sender<Settings>,
    check: RefCell<Option<BatteryCheck>>,
    history: RefCell<Vec<HealthSample>>,
    history_path: PathBuf,
    updater: Updater,
    update: RefCell<Option<AvailableUpdate>>,
    progress: Cell<Option<InstallProgress>>,
}

struct Effects {
    sound: sound::SoundPlayer,
}

impl MonitorEffects for Effects {
    fn checked(&self, check: BatteryCheck) {
        with_app(move |app| app.checked(check));
    }

    fn alert(&self, reading: &BatteryReading, settings: &Settings) {
        notification::send_alert(reading, settings);
        if let Some(path) = &settings.sound_path {
            self.sound.play(path.clone());
        }
    }
}

pub fn with_app(task: impl FnOnce(&App) + Send + 'static) {
    let sent = slint::invoke_from_event_loop(move || {
        APP.with(|app| {
            if let Some(app) = app.get() {
                task(app);
            }
        });
    });
    if let Err(error) = sent {
        eprintln!("The app is closing: {error}");
    }
}

pub fn start(data_directory: &Path, executable: PathBuf, hidden: bool) -> anyhow::Result<()> {
    let settings_path = data_directory.join("settings.json");
    let history_path = data_directory.join("health-history.json");
    let settings = load_settings(&settings_path);
    slint::BackendSelector::new().select()?;
    let tray = tray::create()?;
    slint::set_xdg_app_id(crate::identity::IDENTITY.product_name)?;
    #[cfg(target_os = "macos")]
    if let Err(error) = open_at_login::adopt_electron_login_item(&executable) {
        eprintln!("Failed to carry over opening at login: {error:#}");
    }
    let updater = Updater::new(executable.clone());
    let effects = Effects {
        sound: sound::SoundPlayer::default(),
    };
    let app = App {
        tray,
        window: RefCell::new(None),
        executable,
        monitor: monitor_thread::spawn(settings.clone(), power_supply(), effects),
        settings: RefCell::new(settings),
        settings_path,
        check: RefCell::new(None),
        history: RefCell::new(load_health_history(&history_path)),
        history_path,
        updater,
        update: RefCell::new(None),
        progress: Cell::new(None),
    };
    app.updater
        .watch(|update| with_app(move |app| app.update_checked(update)));
    if !hidden {
        app.show_window();
    }
    APP.with(|slot| slot.set(app).ok().context("the app started twice"))
}

fn power_supply() -> PathBuf {
    std::env::var_os("TETHER_POWER_SUPPLY")
        .filter(|path| PREVIEW && !path.is_empty())
        .map_or_else(|| "/sys/class/power_supply".into(), PathBuf::from)
}

impl App {
    pub fn show_window(&self) {
        let mut slot = self.window.borrow_mut();
        let opened = match slot.as_ref() {
            Some(window) => window::raise(window),
            None => self.open_window().map(|window| *slot = Some(window)),
        };
        if let Err(error) = opened {
            eprintln!("Failed to open the window: {error}");
        }
    }

    fn open_window(&self) -> Result<SettingsWindow, slint::PlatformError> {
        let window = SettingsWindow::new()?;
        window::set_up(&window);
        window.window().on_close_requested(|| {
            with_app(|app| {
                app.window.take();
            });
            CloseRequestResponse::HideWindow
        });
        window::show_settings(&window, &self.settings.borrow());
        window::show_check(&window, self.check.borrow().as_ref());
        window::show_history(&window, &self.history.borrow());
        window::show_update(&window, self.update.borrow().as_ref());
        window::show_progress(&window, self.update.borrow().as_ref(), self.progress.get());
        window::show_login_item(&window, open_at_login::is_enabled(&self.executable));
        window.show()?;
        Ok(window)
    }

    pub fn with_window(&self, task: impl FnOnce(&SettingsWindow)) {
        if let Some(window) = self.window.borrow().as_ref() {
            task(window);
        }
    }

    fn checked(&self, check: BatteryCheck) {
        if record_health(&mut self.history.borrow_mut(), &check) {
            let history = self.history.borrow();
            if let Err(error) = write_json_file(&self.history_path, &*history) {
                eprintln!("Failed to save the health history: {error:#}");
            }
            self.with_window(|window| window::show_history(window, &history));
        }
        tray::show_check(&self.tray, Some(&check));
        self.with_window(|window| window::show_check(window, Some(&check)));
        self.check.replace(Some(check));
    }

    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut next = self.settings.borrow().clone();
        change(&mut next);
        let error = match write_json_file(&self.settings_path, &next) {
            Ok(()) => {
                self.monitor
                    .send(next.clone())
                    .expect("the monitor runs until the app quits");
                self.settings.replace(next);
                String::new()
            }
            Err(error) => format!("Could not save settings: {error:#}"),
        };
        self.with_window(|window| {
            window::show_settings(window, &self.settings.borrow());
            window.set_settings_error(error.into());
        });
    }

    pub fn commit_number(&self, setting: NumberSetting, text: &str) {
        match setting.parse(text) {
            Ok(value) => self.change_settings(|settings| setting.set(settings, value)),
            Err(error) => self.with_window(|window| window.set_settings_error(error.into())),
        }
    }

    pub fn toggle_login_item(&self) {
        let toggled = open_at_login::is_enabled(&self.executable)
            .and_then(|enabled| open_at_login::set_enabled(&self.executable, !enabled));
        self.with_window(|window| {
            window::show_login_item(window, open_at_login::is_enabled(&self.executable));
            if let Err(error) = toggled {
                window.set_login_error(format!("Could not change opening at login: {error:#}").into());
            }
        });
    }

    pub fn check_for_update(&self) {
        self.with_window(|window| {
            window.set_checking(true);
            window.set_is_latest(false);
            window.set_check_error("".into());
        });
        let updater = self.updater.clone();
        thread::spawn(move || {
            let result = updater.check();
            with_app(move |app| {
                let error = match result {
                    Ok(update) => {
                        app.with_window(|window| window.set_is_latest(update.is_none()));
                        app.update_checked(update);
                        String::new()
                    }
                    Err(error) => format!("Could not check for updates: {error:#}"),
                };
                app.with_window(|window| {
                    window.set_checking(false);
                    window.set_check_error(error.into());
                });
            });
        });
    }

    fn update_checked(&self, update: Option<AvailableUpdate>) {
        if *self.update.borrow() == update || self.progress.get().is_some() {
            return;
        }
        tray::show_update(&self.tray, update.as_ref().map(|update| update.version));
        self.with_window(|window| window::show_update(window, update.as_ref()));
        self.update.replace(update);
    }

    pub fn install_update(&self) {
        let acknowledged = self
            .window
            .borrow()
            .as_ref()
            .is_some_and(|window| window.get_acknowledged());
        let Some(InstallMethod::Direct { asset, notices }) =
            self.update.borrow().as_ref().map(|update| update.install.clone())
        else {
            return;
        };
        if self.progress.get().is_some() || !(acknowledged || notices.is_empty()) {
            return;
        }
        self.with_window(|window| window.set_install_error("".into()));
        self.report_progress(Some(InstallProgress::Download {
            received: 0,
            total: None,
        }));
        let updater = self.updater.clone();
        thread::spawn(move || {
            let result = updater.install(&asset, |progress| {
                with_app(move |app| app.report_progress(Some(progress)));
            });
            with_app(move |app| match result {
                Ok(()) => slint::quit_event_loop().expect("the event loop is running"),
                Err(error) => {
                    app.report_progress(None);
                    app.with_window(|window| {
                        window.set_install_error(format!("Could not install the update: {error:#}").into());
                    });
                }
            });
        });
    }

    fn report_progress(&self, progress: Option<InstallProgress>) {
        self.progress.set(progress);
        self.with_window(|window| window::show_progress(window, self.update.borrow().as_ref(), progress));
    }

    pub fn load_release_notes(&self) {
        let Some(target) = self.update.borrow().as_ref().map(|update| update.version) else {
            return;
        };
        self.with_window(|window| window.set_notes_state(NotesState::Loading));
        let updater = self.updater.clone();
        thread::spawn(move || {
            let result = updater.release_notes(target);
            with_app(move |app| {
                app.with_window(|window| match result {
                    Ok(releases) => window::show_release_notes(window, &releases),
                    Err(error) => {
                        eprintln!("Failed to load the release notes: {error:#}");
                        window.set_notes_state(NotesState::Unavailable);
                    }
                });
            });
        });
    }

    #[cfg(target_os = "linux")]
    pub fn tray_host_joined(&self, host: tray::Host) {
        self.tray.join(host);
    }

    pub fn resize_chart(&self) {
        self.with_window(|window| window::show_history(window, &self.history.borrow()));
    }
}

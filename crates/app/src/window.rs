use std::rc::Rc;

use chrono::{Local, NaiveDate};
use rfd::AsyncFileDialog;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, ModelRc, PlatformError, SharedString, VecModel};
use tether_core::battery::{BatteryCheck, battery_health, battery_label, health_label};
use tether_core::health_history::HealthSample;
use tether_core::health_plot::HealthPlot;
use tether_core::release::{AvailableUpdate, InstallMethod};
use tether_core::release_notes::{ChangeKind, ReleaseNotes};
use tether_core::settings::{NumberSetting, Settings, Urgency};

use crate::app::with_app;
use crate::identity::{IDENTITY, PREVIEW};
use crate::sound;
use crate::ui::{
    AlertSettings, Change, ChangeGroup, Chart, ChartPoint, ChartTick, LoginItem, NotesState, NumberKey, Progress,
    Release, SettingsWindow, Update,
};
use crate::updater::{InstallProgress, current_version};

const URGENCIES: [Urgency; 3] = [Urgency::Low, Urgency::Normal, Urgency::Critical];

pub fn set_up(window: &SettingsWindow) {
    window.set_product_name(IDENTITY.product_name.into());
    window.set_preview(PREVIEW);
    window.set_version(current_version().to_string().into());
    window.set_has_urgency(cfg!(target_os = "linux"));

    window.on_chart_resized(|| with_app(|app| app.resize_chart()));
    window.on_commit_number(|key, text| {
        with_app(move |app| app.commit_number(number_setting(key), &text));
    });
    window.on_toggle_above(|| change_settings(|settings| settings.above_enabled = !settings.above_enabled));
    window.on_toggle_below(|| change_settings(|settings| settings.below_enabled = !settings.below_enabled));
    window.on_clear_sound(|| change_settings(|settings| settings.sound_path = None));
    window.on_choose_urgency(|index| {
        if let Some(urgency) = usize::try_from(index).ok().and_then(|index| URGENCIES.get(index)) {
            change_settings(|settings| settings.urgency = *urgency);
        }
    });
    let weak = window.as_weak();
    window.on_choose_sound(move || {
        if let Some(window) = weak.upgrade() {
            choose_sound(&window);
        }
    });
    window.on_toggle_login_item(|| with_app(|app| app.toggle_login_item()));
    window.on_check_for_update(|| with_app(|app| app.check_for_update()));
    let weak = window.as_weak();
    window.on_install_update(move || {
        let acknowledged = weak.upgrade().is_some_and(|window| window.get_acknowledged());
        with_app(move |app| app.install_update(acknowledged));
    });
    window.on_load_notes(|| with_app(|app| app.load_release_notes()));
}

fn change_settings(change: impl FnOnce(&mut Settings) + Send + 'static) {
    with_app(move |app| app.change_settings(change));
}

fn number_setting(key: NumberKey) -> NumberSetting {
    match key {
        NumberKey::Above => NumberSetting::Above,
        NumberKey::Below => NumberSetting::Below,
        NumberKey::NotifyAttempts => NumberSetting::NotifyAttempts,
        NumberKey::IntervalSeconds => NumberSetting::IntervalSeconds,
    }
}

fn choose_sound(window: &SettingsWindow) {
    let dialog = AsyncFileDialog::new()
        .set_title("Choose an alert sound")
        .add_filter("Audio", &sound::EXTENSIONS)
        .set_parent(&window.window().window_handle());
    let choice = slint::spawn_local(async move {
        if let Some(file) = dialog.pick_file().await {
            let path = file.path().to_owned();
            change_settings(|settings| settings.sound_path = Some(path));
        }
    });
    if let Err(error) = choice {
        eprintln!("Failed to open the file chooser: {error}");
    }
}

pub fn raise(window: &SettingsWindow) -> Result<(), PlatformError> {
    window.window().set_minimized(false);
    window.show()?;
    window.window().with_winit_window(|window| window.focus_window());
    Ok(())
}

pub fn show_settings(window: &SettingsWindow, settings: &Settings) {
    let sound = settings.sound_path.as_deref();
    window.set_settings(AlertSettings {
        above: number(settings.above),
        below: number(settings.below),
        above_enabled: settings.above_enabled,
        below_enabled: settings.below_enabled,
        notify_attempts: number(settings.notify_attempts),
        interval_seconds: number(settings.interval_seconds),
        sound_name: sound
            .and_then(|path| path.file_name())
            .unwrap_or_default()
            .to_string_lossy()
            .as_ref()
            .into(),
        sound_path: sound.unwrap_or("".as_ref()).to_string_lossy().as_ref().into(),
        urgency: URGENCIES
            .iter()
            .position(|urgency| *urgency == settings.urgency)
            .unwrap_or_default() as i32,
    });
}

fn number(value: u64) -> SharedString {
    value.to_string().into()
}

pub fn show_check(window: &SettingsWindow, check: Option<&BatteryCheck>) {
    let health = battery_health(check);
    let error = check.and_then(|check| check.result.as_ref().err());
    window.set_battery(battery_label(check).into());
    window.set_battery_error(error.map(SharedString::from).unwrap_or_default());
    window.set_health_percent(health.map(|health| health.get().to_string()).unwrap_or_default().into());
    window.set_health_status(match health {
        Some(_) => "Health".into(),
        None => health_label(check).into(),
    });
}

pub fn show_login_item(window: &SettingsWindow, enabled: anyhow::Result<bool>) {
    let (item, error) = match enabled {
        Ok(true) => (LoginItem::On, ""),
        Ok(false) => (LoginItem::Off, ""),
        Err(_) => (LoginItem::Unavailable, "Could not read the startup setting."),
    };
    window.set_login_item(item);
    window.set_login_error(error.into());
}

pub fn show_history(window: &SettingsWindow, history: &[HealthSample]) {
    window.set_chart(chart(window, history).unwrap_or_default());
}

fn chart(window: &SettingsWindow, history: &[HealthSample]) -> Option<Chart> {
    let plot = HealthPlot::new(history, window.get_chart_width())?;
    let (first, last) = (history.first()?, history.last()?);
    let chart = Chart {
        line: plot.line().into(),
        ticks: model(plot.ticks.iter().map(|tick| ChartTick {
            label: format!("{}%", tick.health).into(),
            y: tick.y,
        })),
        points: model(plot.points.iter().zip(history).map(|(point, sample)| ChartPoint {
            x: point.x,
            y: point.y,
            along: point.along,
            health: format!("{}%", sample.health.get()).into(),
            day: day(sample.day),
        })),
        summary: format!(
            "Battery health went from {}% on {} to {}% on {}.",
            first.health.get(),
            day(first.day),
            last.health.get(),
            day(last.day)
        )
        .into(),
    };
    window.on_nearest_point(move |x| plot.nearest(x).unwrap_or_default() as i32);
    Some(chart)
}

fn day(day: NaiveDate) -> SharedString {
    day.format("%b %-d, %Y").to_string().into()
}

fn model<T: Clone + 'static>(items: impl IntoIterator<Item = T>) -> ModelRc<T> {
    Rc::new(items.into_iter().collect::<VecModel<_>>()).into()
}

pub fn show_update(window: &SettingsWindow, update: Option<&AvailableUpdate>) {
    window.set_acknowledged(false);
    window.set_install_error(SharedString::default());
    window.set_update(match update {
        None => Update::default(),
        Some(update) => Update {
            version: update.version.to_string().into(),
            manual: update.install == InstallMethod::Manual,
            notices: match &update.install {
                InstallMethod::Manual => ModelRc::default(),
                InstallMethod::Direct { notices, .. } => {
                    model(notices.iter().map(|notice| SharedString::from(&notice.message)))
                }
            },
        },
    });
    if !matches!(
        update,
        Some(AvailableUpdate {
            install: InstallMethod::Direct { .. },
            ..
        })
    ) {
        window.set_notes_open(false);
    }
}

pub fn show_progress(window: &SettingsWindow, update: Option<&AvailableUpdate>, progress: Option<InstallProgress>) {
    window.set_installing(progress.is_some());
    let (Some(update), Some(progress)) = (update, progress) else {
        return;
    };
    let version = update.version;
    window.set_progress(match progress {
        InstallProgress::Install => Progress {
            label: "Installing".into(),
            detail: format!("v{version}").into(),
            percent: -1,
        },
        InstallProgress::Download { received, total } => Progress {
            label: "Downloading".into(),
            detail: match total {
                Some(total) => format!("v{version} · {} of {} MB", megabytes(received), megabytes(total)),
                None => format!("v{version} · {} MB", megabytes(received)),
            }
            .into(),
            percent: match total {
                Some(total) if total > 0 => (received * 100 / total).min(100) as i32,
                _ => -1,
            },
        },
    });
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e6)
}

pub fn show_release_notes(window: &SettingsWindow, releases: &[ReleaseNotes]) {
    window.set_releases(model(releases.iter().map(|release| {
        Release {
            version: release.version.to_string().into(),
            date: release
                .published_at
                .map(|published| day(published.with_timezone(&Local).date_naive()))
                .unwrap_or_default(),
            groups: model(change_groups(release)),
        }
    })));
    window.set_notes_state(NotesState::Loaded);
}

fn change_groups(release: &ReleaseNotes) -> impl Iterator<Item = ChangeGroup> {
    [
        (ChangeKind::New, "New"),
        (ChangeKind::Fixed, "Fixed"),
        (ChangeKind::Changed, "Changed"),
    ]
    .into_iter()
    .filter(|(kind, _)| release.changes.iter().any(|change| change.kind == *kind))
    .map(|(kind, label)| ChangeGroup {
        label: label.into(),
        changes: model(
            release
                .changes
                .iter()
                .filter(|change| change.kind == kind)
                .map(|change| Change {
                    summary: SharedString::from(&change.summary),
                    scope: change.scope.as_ref().map(SharedString::from).unwrap_or_default(),
                }),
        ),
    })
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
#[cfg(target_os = "macos")]
mod dock;
mod identity;
mod instance;
mod monitor_thread;
mod notification;
mod open_at_login;
mod sound;
mod tray;
mod updater;
mod window;

mod ui {
    #![allow(clippy::all, unsafe_code)]
    slint::include_modules!();
}

use anyhow::Context;

use crate::identity::IDENTITY;
use crate::instance::Instance;
use crate::open_at_login::HIDDEN_FLAG;

fn main() -> anyhow::Result<()> {
    let executable = std::env::current_exe()?;
    let data_directory = dirs::config_dir()
        .context("this account has no configuration directory")?
        .join(IDENTITY.app_id);
    let Some(instance) = Instance::claim(&data_directory)? else {
        return Ok(());
    };

    let start_hidden = std::env::args().any(|argument| argument == HIDDEN_FLAG);
    app::start(&data_directory, executable, start_hidden)?;
    #[cfg(target_os = "macos")]
    {
        notify_rust::set_application(IDENTITY.app_id)?;
        app::with_app(|_| dock::open_window_on_click());
    }
    instance.on_second_launch(|| app::with_app(|app| app.show_window()));
    slint::run_event_loop_until_quit()?;
    Ok(())
}

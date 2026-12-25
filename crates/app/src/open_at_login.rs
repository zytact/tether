pub const HIDDEN_FLAG: &str = "--hidden";

pub use platform::{is_enabled, set_enabled};

#[cfg(target_os = "macos")]
pub fn adopt_electron_login_item(executable: &std::path::Path) -> anyhow::Result<()> {
    use objc2::runtime::AnyClass;
    use objc2_service_management::{SMAppService, SMAppServiceStatus};

    if AnyClass::get(c"SMAppService").is_none() {
        return Ok(());
    }
    #[allow(unsafe_code)]
    let (item, status) = unsafe {
        let item = SMAppService::mainAppService();
        let status = item.status();
        (item, status)
    };
    if status != SMAppServiceStatus::Enabled {
        return Ok(());
    }
    set_enabled(executable, true)?;
    #[allow(unsafe_code)]
    unsafe { item.unregisterAndReturnError() }
        .map_err(|error| anyhow::anyhow!("could not remove the previous login item: {error}"))
}

#[cfg(target_os = "linux")]
mod platform {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};

    use anyhow::Context;

    use super::HIDDEN_FLAG;
    use crate::identity::IDENTITY;

    fn autostart_entry() -> anyhow::Result<PathBuf> {
        let config = dirs::config_dir().context("this account has no configuration directory")?;
        Ok(config
            .join("autostart")
            .join(format!("{}.desktop", IDENTITY.executable_name)))
    }

    pub fn is_enabled(_executable: &Path) -> anyhow::Result<bool> {
        Ok(autostart_entry()?.try_exists()?)
    }

    pub fn set_enabled(executable: &Path, enabled: bool) -> anyhow::Result<()> {
        let entry = autostart_entry()?;
        if !enabled {
            return match fs::remove_file(entry) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
                _ => Ok(()),
            };
        }
        fs::create_dir_all(entry.parent().context("the autostart entry has no directory")?)?;
        let command = exec_quoted(&executable.to_string_lossy());
        let name = IDENTITY.product_name;
        fs::write(
            entry,
            format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec=\"{command}\" {HIDDEN_FLAG}\nX-GNOME-Autostart-enabled=true\n"
            ),
        )?;
        Ok(())
    }

    fn exec_quoted(path: &str) -> String {
        path.chars().fold(String::new(), |mut quoted, character| {
            match character {
                '\\' => quoted.push_str(r"\\\\"),
                '"' | '`' | '$' => quoted.extend(['\\', character]),
                '%' => quoted.push_str("%%"),
                _ => quoted.push(character),
            }
            quoted
        })
    }

    #[cfg(test)]
    mod tests {
        use super::exec_quoted;

        #[test]
        fn escapes_a_path_for_a_quoted_exec_argument() {
            assert_eq!(exec_quoted("/opt/Rust charge/tether"), "/opt/Rust charge/tether");
            assert_eq!(exec_quoted(r#"/opt/a\b/"$`/100%"#), r#"/opt/a\\\\b/\"\$\`/100%%"#);
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use std::path::Path;

    use auto_launch::{AutoLaunch, AutoLaunchBuilder};

    use super::HIDDEN_FLAG;
    use crate::identity::IDENTITY;

    fn login_item(executable: &Path) -> anyhow::Result<AutoLaunch> {
        let path = executable.to_string_lossy();
        let quoted = if cfg!(windows) {
            format!("\"{path}\"")
        } else {
            path.into_owned()
        };
        Ok(AutoLaunchBuilder::new()
            .set_app_name(IDENTITY.app_id)
            .set_app_path(&quoted)
            .set_use_launch_agent(true)
            .set_args(&[HIDDEN_FLAG])
            .build()?)
    }

    pub fn is_enabled(executable: &Path) -> anyhow::Result<bool> {
        Ok(login_item(executable)?.is_enabled()?)
    }

    pub fn set_enabled(executable: &Path, enabled: bool) -> anyhow::Result<()> {
        let item = login_item(executable)?;
        match enabled {
            true => item.enable()?,
            false => item.disable()?,
        }
        Ok(())
    }
}

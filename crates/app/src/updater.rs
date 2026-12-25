use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(unix)]
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Context;
use tether_core::release::{AvailableUpdate, Bundle, Manifest, ReleaseAsset, next_retry, verify_release};
use tether_core::release_notes::{ReleaseNotes, parse_releases};
use tether_core::release_notice::Platform;
use tether_core::version::Version;
use ureq::Agent;

use crate::identity::PREVIEW;

const MANIFEST_URL: &str = "https://github.com/zytact/tether/releases/latest/download/latest.json";
const RELEASES_URL: &str = "https://api.github.com/repos/zytact/tether/releases?per_page=100";
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const LARGEST_RESPONSE: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallProgress {
    Download { received: u64, total: Option<u64> },
    Install,
}

#[derive(Clone)]
pub struct Updater {
    executable: PathBuf,
    manifest_url: Option<String>,
}

impl Updater {
    pub fn new(executable: PathBuf) -> Self {
        let manifest_url = if PREVIEW {
            std::env::var("TETHER_UPDATE_MANIFEST")
                .ok()
                .filter(|url| !url.is_empty())
        } else {
            (!cfg!(debug_assertions)).then(|| MANIFEST_URL.into())
        };
        Self {
            executable,
            manifest_url,
        }
    }

    pub fn watch(&self, found: impl Fn(Option<AvailableUpdate>) + Send + 'static) {
        if self.manifest_url.is_none() {
            return;
        }
        let updater = self.clone();
        thread::spawn(move || {
            let mut retry = None;
            loop {
                retry = match updater.check() {
                    Ok(update) => {
                        found(update);
                        None
                    }
                    Err(error) => {
                        eprintln!("Update check failed: {error:#}");
                        Some(next_retry(retry, CHECK_INTERVAL))
                    }
                };
                thread::sleep(retry.unwrap_or(CHECK_INTERVAL));
            }
        });
    }

    pub fn check(&self) -> anyhow::Result<Option<AvailableUpdate>> {
        let url = self
            .manifest_url
            .as_deref()
            .context("dev and preview builds never update")?;
        let text = get_text(url).context("could not read the release manifest")?;
        Manifest::parse(&text)?.update_for(current_version(), Platform::current(), self.installed_bundle())
    }

    pub fn release_notes(&self, target: Version) -> anyhow::Result<Vec<ReleaseNotes>> {
        parse_releases(&get_text(RELEASES_URL)?, current_version(), target)
    }

    pub fn install(&self, asset: &ReleaseAsset, report: impl Fn(InstallProgress)) -> anyhow::Result<()> {
        let directory = tempfile::Builder::new().prefix("tether-update-").tempdir()?;
        let file = download(asset, directory.path(), &report)?;
        report(InstallProgress::Install);
        self.install_file(&file)?;
        if cfg!(windows) {
            let _left_for_the_running_installer = directory.keep();
        }
        Ok(())
    }

    fn installed_bundle(&self) -> Option<Bundle> {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return Some(Bundle::MacOsArm);
        }
        if cfg!(all(windows, target_arch = "x86_64")) {
            return Some(Bundle::WindowsX64);
        }
        let marker = self.executable.parent()?.join("resources").join("package-type");
        match fs::read_to_string(marker).ok()?.trim() {
            "deb" => Some(Bundle::LinuxDeb),
            "rpm" => Some(Bundle::LinuxRpm),
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    fn install_file(&self, file: &Path) -> anyhow::Result<()> {
        let status = fs::read_to_string("/proc/self/status")?;
        let cannot_elevate = status
            .lines()
            .filter_map(|line| line.strip_prefix("NoNewPrivs:"))
            .any(|value| value.trim() == "1");
        if cannot_elevate {
            anyhow::bail!("Tether needs a restart first. Quit and reopen it, then install again.");
        }
        let installer = match self.installed_bundle() {
            Some(Bundle::LinuxDeb) => &["dpkg", "-i"][..],
            Some(Bundle::LinuxRpm) => &["rpm", "-U", "--nosignature"],
            Some(Bundle::MacOsArm | Bundle::WindowsX64) | None => {
                anyhow::bail!("Tether was not installed from a deb or rpm package.")
            }
        };
        run(Command::new("pkexec").args(installer).arg(file))?;
        relaunch_after_exit(&self.executable, std::env::args_os().skip(1))
    }

    #[cfg(windows)]
    fn install_file(&self, file: &Path) -> anyhow::Result<()> {
        Command::new(file).args(["--updated", "/S", "--force-run"]).spawn()?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn install_file(&self, file: &Path) -> anyhow::Result<()> {
        let bundle = self
            .executable
            .ancestors()
            .nth(3)
            .context("Tether is not running from an app bundle")?;
        replace_app_bundle(file, bundle)?;
        relaunch_after_exit(Path::new("/usr/bin/open"), [bundle.as_os_str().to_owned()])
    }
}

pub fn current_version() -> Version {
    env!("CARGO_PKG_VERSION")
        .parse()
        .expect("the package version is three numbers")
}

fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(concat!("tether/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn get_text(url: &str) -> anyhow::Result<String> {
    let mut response = agent(REQUEST_TIMEOUT).get(url).call()?;
    Ok(response
        .body_mut()
        .with_config()
        .limit(LARGEST_RESPONSE)
        .read_to_string()?)
}

fn download(asset: &ReleaseAsset, directory: &Path, report: &impl Fn(InstallProgress)) -> anyhow::Result<PathBuf> {
    let path = asset.url.split(['?', '#']).next().unwrap_or_default();
    let name = path
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty() && !name.contains('\\'))
        .context("the download has no file name")?;
    let mut response = agent(DOWNLOAD_TIMEOUT).get(&asset.url).call()?;
    let total = response.body().content_length();
    let data = read_reporting(response.body_mut().as_reader(), |received| {
        report(InstallProgress::Download { received, total });
    })?;
    verify_release(&data, &asset.signature)?;
    let file = directory.join(name);
    fs::write(&file, data)?;
    Ok(file)
}

fn read_reporting(mut body: impl Read, report: impl Fn(u64)) -> anyhow::Result<Vec<u8>> {
    const REPORT_EVERY: Duration = Duration::from_millis(100);
    let mut data = Vec::new();
    let mut chunk = vec![0; 64 * 1024];
    let mut reported_at: Option<Instant> = None;
    loop {
        let count = body.read(&mut chunk)?;
        if count == 0 {
            report(data.len() as u64);
            return Ok(data);
        }
        data.extend_from_slice(&chunk[..count]);
        if reported_at.is_none_or(|at| at.elapsed() >= REPORT_EVERY) {
            report(data.len() as u64);
            reported_at = Some(Instant::now());
        }
    }
}

#[cfg(unix)]
fn run(command: &mut Command) -> anyhow::Result<()> {
    let output = command.stdin(Stdio::null()).output()?;
    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("{} failed: {}", command.get_program().display(), details.trim());
    }
    Ok(())
}

#[cfg(unix)]
fn relaunch_after_exit(program: &Path, arguments: impl IntoIterator<Item = std::ffi::OsString>) -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;

    Command::new("sh")
        .args(["-c", r#"while kill -0 "$0" 2>/dev/null; do sleep 0.1; done; exec "$@""#])
        .arg(std::process::id().to_string())
        .arg(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn replace_app_bundle(archive: &Path, bundle: &Path) -> anyhow::Result<()> {
    let parent = bundle.parent().context("the app bundle has no directory")?;
    let name = bundle.file_name().context("the app bundle has no name")?;
    let staging = tempfile::Builder::new().prefix(".tether-update-").tempdir_in(parent)?;
    let unpacked = staging.path().join(name);
    let previous = staging.path().join("previous.app");
    run(Command::new("tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(staging.path()))?;
    if !unpacked.join("Contents").join("Info.plist").exists() {
        anyhow::bail!("the update does not hold {}", name.display());
    }
    fs::rename(bundle, &previous)?;
    if let Err(error) = fs::rename(&unpacked, bundle) {
        if fs::rename(&previous, bundle).is_err() {
            let kept = staging.keep();
            anyhow::bail!(
                "could not swap the app bundle, and the previous one is in {}",
                kept.display()
            );
        }
        return Err(error.into());
    }
    Ok(())
}

# Tether

A tray app for Linux, macOS, and Windows, written in Rust. It watches the battery and sends a desktop notification, with an optional sound, when a charging battery reaches the high level or a discharging one drops to the low level.

It has no flags and no `set` command. Every setting lives in its window and applies to the running monitor as soon as it changes.

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

## Run

```sh
cargo run
```

Building on Linux needs the ALSA and fontconfig headers, `alsa-lib-devel fontconfig-devel` on Fedora or `libasound2-dev libfontconfig-dev` on Debian.

Launching Tether opens the settings window. The window and the tray show the battery health, which is the full charge as a percent of the design capacity. On Linux and Windows the tray icon becomes a heart and that number, green from 80, amber from 60, and red below. On macOS the number sits beside the icon. Closing the window leaves the monitor running in the tray, whose menu shows the latest battery reading, reopens the window, and quits. Only one instance runs at a time, so launching it again reopens the window of the one already running. **Open at login** starts it in the tray without the window.

## Settings

| Setting             | Default     | What it does                                                                         |
| ------------------- | ----------- | ------------------------------------------------------------------------------------ |
| High battery        | 85%, on     | Alert while charging at or above the level.                                          |
| Low battery         | 20%, on     | Alert while discharging at or below the level.                                       |
| Alerts per crossing | 15          | Alerts stop after this many until the battery leaves the level and crosses it again. |
| Check every         | 120 seconds | How often the battery is read, from 1 second to a day.                               |
| Sound               | none        | A file played with each alert. Without one, the notification keeps the system sound. |
| Urgency             | Normal      | Linux only. Low, Normal, or Critical.                                                |
| Open at login       | off         | Starts the app in the tray at sign-in.                                               |

Settings are saved to `settings.json` in the app's config directory, which is `~/.config/dev.arnab.tether/` on Linux. A saved value that is no longer valid falls back to its default without resetting the others.

Changing a threshold or switching it on or off ends that threshold's alerts and reads the battery at once, so a new level can alert straight away. Changing the interval starts a new one from that moment. Sound, urgency, and alert count changes keep the current alerts' count and the next scheduled check.

A sound can be an MP3, WAV, Ogg Vorbis, FLAC, M4A, or AAC file. When an alert arrives while the previous sound is still playing, its sound is skipped.

## Battery readings

- Linux reads the first `/sys/class/power_supply` entry of type `Battery`, skipping peripheral batteries with a `Device` scope. Only the `Charging` status counts as charging, so a full battery on AC is not charging.
- macOS reads `pmset -g batt`.
- Windows reads the battery driver's `BatteryStatus` and `BatteryFullChargedCapacity` through PowerShell, and counts only its charging flag as charging, so a full battery on AC is not charging.

## Build and check

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

`packaging/linux/package.sh`, `packaging/macos/package.sh`, and `packaging/windows/package.sh` build the release bundles into `release/tether/`: a deb and an rpm on Linux, a dmg and the updater's tarball on macOS, and an NSIS installer on Windows. Build each platform's bundles on that platform. Linux needs `cargo-deb` and `cargo-generate-rpm`, and Windows needs NSIS.

## Preview builds

A preview is a separate app. `crates/app/src/identity.rs` gives it its own product name, app id, and executable name, so it runs beside a release build and keeps its own settings directory, autostart entry, and single-instance lock. Its icons are blue rather than orange.

```sh
cargo run --features preview
```

Only a preview build reads `TETHER_POWER_SUPPLY`, which replaces the Linux sysfs directory with a stand-in battery for verification.

## Releases

Merge PRs with conventional commit titles into `main`, and [release-please](https://github.com/googleapis/release-please) maintains a release PR that bumps the version in the root `Cargo.toml` and writes `CHANGELOG.md`. Merging the release PR creates the `v<version>` tag and a draft GitHub release. `.github/workflows/release.yml` then builds the installers and signed updater assets on Linux, macOS, and Windows, uploads them, and publishes the release. A failed build or upload leaves the release as a draft so update checks keep using the previous release. Leave version bumps and the changelog to release-please.

GitHub Actions must be allowed to create pull requests under Settings > Actions > General, and `UPDATE_SIGNING_KEY` must contain the updater's private signing key.

Pushing a `v<version>` tag matching the version in `Cargo.toml` also builds the bundles and creates a draft release if one does not exist. Running the workflow by hand without **publish** is a dry run that keeps the bundles as workflow artifacts. Enable **publish** and supply a tag to upload assets to an existing release or create a draft.

Release builds check the latest published GitHub release at launch and every 6 hours. Settings can check on demand. A newer version appears in the window and tray menu. The window shows release notes for every intervening release, download and installation progress, and any notices that need acknowledgement. Installing verifies the bundle's Ed25519 signature, installs the matching deb, rpm, macOS tarball, or Windows NSIS installer, and relaunches. Linux package installation asks for an administrator password through polkit. Dev and preview builds do not check for updates.

Direct updates cover the latest 15 published releases. An older version links to the latest release for a fresh install after quitting Tether. The release workflow records the oldest eligible version in `latest.json`. Add urgent notices to `release-notices.json` with a unique `id`, a plain `message`, and inclusive `fromVersion` and `throughVersion` values. Use `platforms` with `linux`, `darwin`, or `win32` for system-specific notices. Matching notices require acknowledgement before installation. The workflow retains them while affected versions remain eligible for direct updates.

macOS builds are ad-hoc signed rather than signed with an Apple Developer ID, so the first launch of a downloaded dmg needs **Open** from the app's context menu, or `xattr -dr com.apple.quarantine /Applications/Tether.app`.

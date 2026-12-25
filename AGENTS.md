# AGENTS.md

Tether is a battery monitor for the desktop, written in Rust. It runs in the system tray, and its window is a settings page whose changes apply to the running monitor at once. There is no CLI.

- `crates/core` holds everything that can be tested without a desktop: battery parsing, alert decisions, the monitor's schedule, settings, health history, and the update rules.
- `crates/app` is the app: the [Slint](https://slint.dev) window and tray in `ui/`, and the threads and platform calls in `src/`.
- `crates/release` signs bundles and writes the `latest.json` that installed copies read.
- `packaging` builds the deb, rpm, dmg and Windows installer.

## Conventions

- Keep alert decisions in `crates/core/src/alerts.rs` as pure functions, and test them apart from the battery, notifications, and sound. Focus tests on threshold boundaries, charging state, and attempt limits.
- UI state lives in `App` on the main thread. Other threads reach it only through `app::with_app`.
- Notification urgency is Linux-only. Keep platform checks next to the code they guard.
- Installed copies update in place, so `/opt/Tether/tether`, `Tether.app/Contents/MacOS/Tether`, the Windows install directory and registry keys, and the config directory must not move.
- Prove behavior in the real app with the `verify-tether` skill.

## Releases

`workspace.package.version` in the root `Cargo.toml` is the only release version. release-please manages version bumps and `CHANGELOG.md`; leave both to the release PR. See `README.md#releases` for the pipeline.

PRs are squash-merged, so the PR title sets the bump: `fix` patch, `feat` minor, and `!` such as `feat!:` or a `BREAKING CHANGE:` footer major. Mark changes that break installed apps, updates, or persisted settings as breaking.

## Validation

After every change, run the following commands. Building on Linux needs the ALSA and fontconfig headers, `alsa-lib-devel fontconfig-devel` on Fedora or `libasound2-dev libfontconfig-dev` on Debian.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

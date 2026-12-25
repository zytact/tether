---
name: verify-tether
description: Build and drive the isolated Tether Preview tray app against a fake battery, then capture proof of its notifications, urgency, sound, settings window, persistence, tray menu, and updates. Use when verifying a change to alert thresholds, alert sessions, settings changes, sound playback, open at login, the tray, or the updater.
---

# Verify Tether

Tether is a native Rust tray app. A monitor thread reads the battery on an interval, `crates/core/src/alerts.rs` decides alerts, and the app sends notifications and plays the chosen sound. The Slint window is a settings page. Alert settings save to `settings.json` and apply to the running monitor at once. Open at login changes the operating system registration. There is no CLI.

Verification uses the built preview app on Linux. Drive its real window through its accessibility tree and X11 input, its tray menu over D-Bus, and its battery through a fake sysfs tree.

## Isolation

`crates/app/src/identity.rs` gives the preview its own product name `Tether Preview`, app id `dev.arnab.tether.preview`, and executable `tether-preview`, so its settings, autostart entry, and single-instance lock never touch an installed release.

`launch.sh` adds three more layers:

- An Xvfb display, so the window never appears on the desktop.
- `XDG_CONFIG_HOME` under `/tmp/tether-verify/home/config`, so settings and the autostart entry land in scratch space.
- `TETHER_POWER_SUPPLY` pointing at a fake sysfs tree under `/tmp/tether-verify/power_supply`. Only preview builds read it. The tree also holds a 5% wireless-mouse battery with a `Device` scope, which the app must skip.

Three things are not isolated. `launch.sh` turns on the session's `org.a11y.Status.IsEnabled` flag, without which apps publish no accessibility tree, and `cleanup.sh` puts the previous value back. The session D-Bus and the audio server are the real ones, so alerts pop up on the user's desktop, the sound is audible, and the preview's tray icon shows in the user's panel while it runs. That is what makes notifications, sound, and the tray observable. Keep runs short.

Only one harness preview runs at a time. `launch.sh` refuses a second launch until `cleanup.sh` runs. Never kill Tether processes by name: the user may run the release app.

## Launch

Run from the repository root. Needs `cargo`, the ALSA and fontconfig headers, Xvfb, `xprop`, `dbus-monitor`, `pactl`, `gdbus`, `ffmpeg`, `libXtst`, and `python3` with PyGObject and the AT-SPI typelib.

```sh
S=.agents/skills/verify-tether/scripts
EVIDENCE=verification-evidence/tether-$(date -u +%Y%m%dT%H%M%SZ)-<name>
mkdir -p "$EVIDENCE"
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=880:duration=0.4" "$EVIDENCE/beep.wav"
$S/build-preview.sh 2>&1 | tail -1
$S/launch.sh --settings "{\"intervalSeconds\":2,\"notifyAttempts\":3,\"soundPath\":\"$PWD/$EVIDENCE/beep.wav\"}"
$S/doctor.sh
```

Ready means `launch.sh` prints `Ready: Tether Preview` and `doctor.sh` ends with `DOCTOR: worth driving`. The fake battery starts at `Discharging 50%` with 87% health, which crosses no default threshold.

- `--settings JSON` seeds `settings.json` before the first launch. Use it for a short interval and a sound path, since the file chooser is a native dialog the harness cannot drive. Fields left out take their defaults.
- `--health N | none` sets the fake battery's starting health instead of 87%.
- `--history JSON` seeds `health-history.json`, an array of `{"day":"YYYY-MM-DD","health":N}` samples, since the app keeps the latest reading for each local day.
- `--real-battery` skips the fake tree and reads the machine's battery. Use it once to confirm the fake tree is not lying.
- `--restart` quits and relaunches only the preview, keeping the display, recorders, battery, and saved settings. That is how a proof shows a setting survives a restart.

`build-preview.sh` builds the `preview` feature in release mode and copies the binary to `target/preview/tether-preview`. `TETHER_PROFILE=dev` builds much faster while iterating; use the release profile for final proof. Run `cleanup.sh` before rebuilding. Doctor fails when `crates` is newer than the binary.

## Doctor

```sh
$S/doctor.sh
```

Read-only. It checks the preview identity, that the binary is newer than `crates`, that the recorded PID runs the built binary, the Xvfb display, the window's accessibility tree, both recorders, that a notification server owns `org.freedesktop.Notifications`, and the battery mode. Run it before the first drive and whenever something looks off.

## Drive

Set the battery. The app reads it on its next check:

```sh
$S/battery.sh Discharging 12
$S/battery.sh Charging 90
$S/battery.sh Charging 90 64
$S/battery.sh Charging 90 none
```

The optional third argument sets the health, and `none` makes the battery report none. Without it the health stays as it was.

Drive the window by ARIA role and accessible name, as `snapshot` prints them:

```sh
$S/drive.py snapshot
$S/drive.py fill "Low battery level" 15
$S/drive.py click switch "High battery alerts"
$S/drive.py select Urgency Critical
$S/drive.py hover img "Battery health"
$S/drive.py press img "Battery health" Left
$S/drive.py screenshot "$EVIDENCE" settings
$S/drive.py close
```

The handles are: spinbuttons `High battery level`, `Low battery level`, `Alerts per crossing`, `Check every`; switches `High battery alerts`, `Low battery alerts`, `Open at login`; buttons `Choose` and `Clear` for the sound; combobox `Urgency`; buttons `Check for updates` and, while a release is on offer, `What's new` and `Install update`. The header text reads the latest check, such as `12% · Not charging`. Beside it the health reads as `87%` and `Health`, or only `Health unavailable` when the battery reports none. Below the header, `Health over time` is an `img` whose name starts with `Battery health went from`, a line saying the graph appears after the second day, or nothing when no health was ever saved. A rejected entry shows the reason as text and puts the saved value back. `fill` commits with Enter, which is how the window saves a number.

The tree holds only the rows in view, as it does for a screen reader. `click`, `hover`, `fill` and `select` scroll to their element with the wheel. Before a `snapshot` of lower rows, run `drive.py scroll down`, or `drive.py resize 460 1060` to show the whole page.

Read and click the tray menu, and save the tray icon with its tooltip:

```sh
$S/tray.py layout
$S/tray.py click "Open Tether Preview"
$S/tray.py activate
$S/tray.py click Quit
$S/tray.py icon "$EVIDENCE" tray-12
```

`close` destroys the window and leaves the monitor in the tray. `drive.py` then reports no window until the tray reopens it.

## Evidence

```sh
$S/collect.sh "$EVIDENCE"
```

Run it after each step worth proving; it reflects everything since launch. It writes into the evidence directory:

| File | What it proves |
| --- | --- |
| `summary.txt` | notification count by payload, audio streams, sound and battery errors |
| `notifications.txt` | one line per notification: app, summary, body, urgency byte (0 low, 1 normal, 2 critical) |
| `notifications.raw` | the `dbus-monitor` trace behind it |
| `audio-streams.txt` | `tether-preview` sink inputs, with first and last time seen |
| `battery-timeline.log` | every launch and battery change, with times |
| `preview.log` | the app's own errors, such as `Failed to play` or `Skipped the alert sound` |
| `settings.json` | what the app saved |
| `health-history.json` | the daily health samples the app saved |

Add screenshots with `drive.py screenshot` after each materially different window state, including rows below the window, and a short `notes.md` naming what was covered and what could not be.

Proof standards:

- Drive the real user path: the window's fields and switches, the tray, and the battery the app reads. Do not edit `settings.json` while the app runs. `--settings` is only for the starting state.
- Capture the transition. Collect before and after a change so the count moves, rather than showing one final number.
- Verify side effects alongside the window: `notifications.txt` for alerts, `audio-streams.txt` and `preview.log` for sound, `settings.json` for persistence.
- Each play opens its own audio stream. The recorder polls every 0.2 seconds, so pair the count with `preview.log`, where a skipped or failed sound always logs.
- `notifications.txt` counts only calls addressed to the notification server. The server forwards each one to the shell, and the parser drops those copies.

## Cleanup

```sh
$S/cleanup.sh
ls "$EVIDENCE"
```

It stops only the preview, Xvfb, and the two recorders that `launch.sh` recorded by PID and executable, then removes `/tmp/tether-verify`. Evidence under `verification-evidence/` (gitignored) survives. Run cleanup after every failed attempt too.

## Helpers

All scripts live in `scripts/` and are executable:

- `build-preview.sh` builds the unpacked preview app.
- `launch.sh [--real-battery] [--health N | none] [--settings JSON] [--history JSON] | --restart` starts the preview with its display, recorders, and fake battery.
- `doctor.sh` checks the instance without changing it.
- `battery.sh <status> <percent> [health | none]` rewrites the fake battery.
- `drive.py <snapshot | wait-hidden TEXT | click ROLE NAME | scroll up|down | hover ROLE NAME | press ROLE NAME KEY... | fill NAME VALUE | select NAME OPTION | resize W H | screenshot DIR [NAME] | close>` drives the window. Names match by prefix. `wait-hidden` waits up to 35 seconds for exact text to disappear.
- `tray.py <layout | click LABEL | activate | icon DIR [NAME]>` reads or clicks the tray menu, or saves the tray icon and prints its tooltip.
- `collect.sh <dir>` copies and parses the recordings.
- `update-server.py <dir>` serves a local update manifest and a slow, unsigned download. [updates](features/updates.md) owns its setup and teardown.
- `cleanup.sh` stops what the harness started and keeps evidence.

`common.sh` holds the shared paths and is sourced by the others.

## Feature map

Read [`features/README.md`](features/README.md) before driving a feature. A proof that drives one threshold is incomplete when the map lists more.

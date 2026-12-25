# Settings window

Alert settings save on commit: numbers on Enter or when focus leaves, switches and urgency on change. The app validates it, writes `settings.json`, then applies it. An out-of-range number shows `Enter a whole number from <min> to <max>.` and puts the saved value back. On launch, a saved field that is missing or invalid falls back to its default on its own.

Open at login writes an XDG autostart entry on Linux that launches with `--hidden`, and a login item on macOS and Windows. The switch reads the operating system when a new window is created.

## Sub-features

- Number validation and the error alert.
- An edit in progress saves when focus moves to another control or to empty space.
- Persistence across a restart.
- The `Open at login` switch and its autostart entry.
- The `Version` row. [updates](updates.md) covers its button.

## How to get to it (user POV)

Open the window from the tray or a launch.

## Driving it with the harness

```sh
$S/drive.py fill "Check every" 0 && $S/drive.py resize 460 1060 && $S/drive.py snapshot | grep -E 'Enter|Check every'
$S/drive.py fill "Low battery level" 15
$S/drive.py click switch "Open at login"
cat /tmp/tether-verify/home/config/autostart/tether-preview.desktop
$S/launch.sh --restart && $S/drive.py snapshot
$S/collect.sh "$EVIDENCE"
```

Proof: the reason as text and `spinbutton "Check every"` keeping its saved value; the autostart file with `Exec=".../tether-preview" --hidden`; after the restart, `Low battery level` still 15 and `Open at login` still on; `settings.json` in the evidence matching. Switch Open at login off again and confirm the file is gone.

## Gotchas

- The autostart entry lands in the scratch `XDG_CONFIG_HOME`, never the user's. A launch with `--hidden` opens no window, so `drive.py` finds nothing until the tray opens it.
- The window reads settings once when it opens. After `--restart`, drive the new window, not a stale connection.

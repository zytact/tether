# Sound and urgency

With a sound chosen, each alert plays that file and the notification is silent, so the two never overlap. Without one, the notification keeps the system sound. An alert that arrives while the previous sound still plays skips its sound and logs `Skipped the alert sound`. A file that cannot be read or decoded logs `Failed to play`.

Urgency is Linux-only. It sets the notification's `urgency` hint: Low 0, Normal 1, Critical 2. Other platforms hide the row.

## Sub-features

- `Choose` opens a native file dialog for an audio file.
- `Clear` returns to the system sound. The row shows the file name, with the full path as its tooltip.
- The `Urgency` combobox.

## How to get to it (user POV)

The `Sound` and `Urgency` rows in the window.

## Driving it with the harness

The file dialog is native and cannot be driven, so seed the path:

```sh
$S/launch.sh --settings "{\"intervalSeconds\":2,\"notifyAttempts\":2,\"soundPath\":\"$PWD/$EVIDENCE/beep.wav\"}"
$S/drive.py select Urgency Critical
$S/battery.sh Discharging 10 && sleep 6 && $S/collect.sh "$EVIDENCE"
$S/drive.py click button Clear && $S/drive.py snapshot | grep -A1 '"Sound"'
$S/collect.sh "$EVIDENCE/cleared"
```

Proof: `notifications.txt` shows `urgency=2`, `audio-streams.txt` lists a `tether-preview` stream inside the alert window, and `preview.log` has no `Failed to play`. After `Clear`, the row reads `The system notification sound.` and `settings.json` holds `"soundPath": null`.

## Gotchas

- Playable formats are MP3, WAV, Ogg Vorbis, FLAC, M4A and AAC. An Opus or WebM file, which the Electron app could play, logs `Failed to play`.
- A sound longer than the interval makes the next alert skip its sound. That is expected.
- Pressing `Choose` under Xvfb opens a dialog nobody can close. Do not click it.

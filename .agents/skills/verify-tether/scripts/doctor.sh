#!/usr/bin/env bash
# Read-only check that the harness-owned preview is worth driving.
set -u
. "$(dirname "$0")/common.sh"
fail=0
ok() { echo "OK $*"; }
bad() { echo "FAIL $*"; fail=1; }

grep -q 'product_name: "Tether Preview"' "$REPO/crates/app/src/identity.rs" &&
  grep -q 'app_id: "dev.arnab.tether.preview"' "$REPO/crates/app/src/identity.rs" &&
  ok "preview identity is separate from the release" || bad "preview identity config is incomplete"

if [ -x "$BIN" ] && [ -z "$(find "$REPO/crates" -newer "$BIN" -print -quit)" ]; then
  ok "preview binary is newer than crates"
else
  bad "preview binary is missing or older than crates; run build-preview.sh"
fi

owned_alive "$RUN_DIR/run.pid" "$BIN" && ok "pid $(cat "$RUN_DIR/run.pid") is the built preview" ||
  bad "preview process is missing or foreign"

display="$(cat "$RUN_DIR/run.display" 2>/dev/null || true)"
owned_alive "$RUN_DIR/xvfb.pid" "$(cat "$RUN_DIR/xvfb.exe" 2>/dev/null)" && DISPLAY="$display" xprop -root >/dev/null 2>&1 &&
  ok "isolated display $display belongs to harness Xvfb" || bad "isolated display is missing or foreign"

"$SKILL_DIR/scripts/drive.py" snapshot >/dev/null 2>&1 &&
  ok "the window publishes its accessibility tree" || bad "no window to drive; open it from the tray or relaunch"

owned_alive "$RUN_DIR/dbus-monitor.pid" "$(cat "$RUN_DIR/dbus-monitor.exe" 2>/dev/null)" &&
  ok "notification recorder is running" || bad "notification recorder is not running"
owned_alive "$RUN_DIR/audio-poller.pid" "$(cat "$RUN_DIR/audio-poller.exe" 2>/dev/null)" &&
  ok "audio recorder is running" || bad "audio recorder is not running"

dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.NameHasOwner \
  string:org.freedesktop.Notifications 2>/dev/null | grep -q 'boolean true' &&
  ok "a notification server owns org.freedesktop.Notifications" || bad "no notification server on the session bus"

# Informational: without a watcher the preview publishes no tray menu, so only tray.py is affected.
if dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.NameHasOwner \
  string:org.kde.StatusNotifierWatcher 2>/dev/null | grep -q 'boolean true'; then
  ok "a StatusNotifierWatcher is on the session bus, so tray.py can read the menu"
else
  echo "WARN no StatusNotifierWatcher on the session bus; tray.py cannot run until the desktop's tray host is back"
fi

mode="$(cat "$RUN_DIR/run.mode" 2>/dev/null || echo unknown)"
if [ "$mode" = fake ]; then
  [ -f "$POWER_SUPPLY/BAT0/capacity" ] && ok "fake battery: $(cat "$POWER_SUPPLY/BAT0/status") $(cat "$POWER_SUPPLY/BAT0/capacity")%" ||
    bad "fake battery mode but $POWER_SUPPLY is missing"
else
  ok "real battery mode"
fi

[ "$fail" -eq 0 ] && echo "DOCTOR: worth driving" || { echo "DOCTOR: not worth driving"; exit 1; }

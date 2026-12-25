#!/usr/bin/env bash
# Build the separately identified preview app without installing or packaging it. TETHER_PROFILE=dev builds
# faster while iterating.
set -euo pipefail
. "$(dirname "$0")/common.sh"
cd "$REPO"
owned_alive "$RUN_DIR/run.pid" "$BIN" && { echo "Refusing to replace a running preview. Run cleanup.sh first." >&2; exit 1; }
profile="${TETHER_PROFILE:-release}"

cargo build --package tether --features preview --profile "$profile" --locked
[ "$profile" = dev ] && built=target/debug/tether || built="target/$profile/tether"
mkdir -p "$(dirname "$BIN")"
install -m 755 "$built" "$BIN"
echo "PREVIEW-BUILD: pass ($BIN, $profile profile)"

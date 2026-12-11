#!/bin/zsh
# Build (debug), launch the standalone app, and screenshot its window.
# Usage: tools/gui-test/shot.sh <out.png> [tab]   tab: synth|effects|presets|ai|audio_copy
# Leaves the app running so you can click it; stop it with: pkill -f target/debug/osc3-mcp-rust
set -e
cd "$(dirname "$0")/../.."
D=tools/gui-test/bin; mkdir -p $D
[[ -x $D/winid ]] || swiftc -O tools/gui-test/winid.swift -o $D/winid
[[ -x $D/click ]] || swiftc -O tools/gui-test/click.swift -o $D/click
cargo build -q
pkill -f target/debug/osc3-mcp-rust || true; sleep 0.5
TONEMORPH_START_TAB=${2:-synth} ./target/debug/osc3-mcp-rust ${AUDIO_ARGS:-} > target/app.log 2>&1 &
export TARGET_PID=$!
echo $TARGET_PID > target/app.pid
for i in {1..40}; do id=$($D/winid osc3); [[ "$id" != "0" ]] && break; sleep 0.25; done
sleep 1.5
screencapture -x -o -l$id "$1"
echo "window $id -> $1"

#!/bin/sh
# Real-hc test kit for herdr-rtui issue #3 (the v0.1.0 gate).
#
# Safe by design: creates ONE throwaway terminal named
# "rtui-check", echoes into it, runs herdr-rtui --check and
# --snapshot against the live core, then removes the terminal.
# It never touches other terminals and never tags/releases.
#
# Usage:  scripts/test-real-hc.sh [path-to-herdr-rtui-binary]
# Default binary: ./target/debug/herdr-rtui (built if missing).
# Env: HC_SOCKET / HC_SESSION are passed through untouched.
set -eu

cd "$(dirname "$0")/.."
BIN="${1:-./target/debug/herdr-rtui}"
NAME="rtui-check"
MARKER="hello-from-rtui-check"

cleanup() {
    hc kill "$NAME" >/dev/null 2>&1 || true
    hc rm "$NAME" >/dev/null 2>&1 || true
}
trap cleanup EXIT INT TERM

echo "== hc =="
command -v hc >/dev/null || { echo "FAIL: hc not on PATH"; exit 1; }
hc --version || true
hc server status || echo "(server status failed; hc run below may start the core)"

echo "== build herdr-rtui if needed =="
if [ ! -x "$BIN" ]; then
    cargo build -p herdr-rtui
fi
"$BIN" --version

echo "== create throwaway terminal =="
cleanup
hc run --bg --name "$NAME" sh -c "echo $MARKER; sleep 600"
sleep 1
hc ls

echo "== herdr-rtui --check (must say: hc connected) =="
"$BIN" --check | tee /tmp/herdr-rtui-check.out
grep -q "hc connected" /tmp/herdr-rtui-check.out \
    || { echo "FAIL: --check did not connect to hc (demo fallback?)"; exit 1; }
grep -q "$NAME" /tmp/herdr-rtui-check.out \
    || { echo "FAIL: --check did not list terminal $NAME"; exit 1; }

echo "== herdr-rtui --snapshot (pane must show marker) =="
"$BIN" --snapshot | tee /tmp/herdr-rtui-snapshot.out
grep -q "$MARKER" /tmp/herdr-rtui-snapshot.out \
    || { echo "FAIL: snapshot pane did not show terminal output"; exit 1; }

echo "== terminal.send via hc (sanity, same RPC rtui uses) =="
hc send "$NAME" "echo sent-via-hc-send"
sleep 4
hc read "$NAME" --lines 50 | tee /tmp/herdr-rtui-read.out
grep -q "sent-via-hc-send" /tmp/herdr-rtui-read.out \
    || { echo "FAIL: sent line not visible in terminal.read"; exit 1; }

echo "== PASS (automated part) =="
echo "Still manual (see docs/release-checklist.md): TUI select/focus/"
echo "type/Esc/Ctrl+B q, and live events (create a terminal while TUI is open)."

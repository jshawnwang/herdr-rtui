#!/bin/sh
# verify-real: the anti-fake gate. Adapted from the Gemini
# verify-real pattern to this repo.
#
# "Tests pass" kept shipping demo-good nonsense: placeholder
# prompts, label tabs, demo data where real hc was expected.
# This gate fails on the ways a change can *look* done without
# being real:
#
#   1. stubs        todo!/unimplemented!/TODO/FIXME left in
#                   production code (known intentional stubs
#                   are listed below, not silently allowed)
#   2. tests        cargo test --workspace --exclude deskdive
#   3. no-quickjs   cargo test --no-default-features (the
#                   JSON-mod / Termux-prebuilt path)
#   4. missing hc   HC_SOCKET=<missing> --check must exit
#                   nonzero and must not pass on demo data:
#                   naming a socket means "that real core"
#   5. snapshot     --snapshot --demo renders, labelled demo
#   6. self-review  scripts/self-review.py (frame nonsense,
#                   docs drift incl. --skill index anti-drift
#                   gate refs #591, every mod snapshots)
#   7. idle-cpu     scripts/test-idle-cpu-pty.py: idle TUI
#                   must not redraw/re-derive per frame
#                   (refs #564, human-found 53% CPU)
#   8. principles   module docstring headers name a known
#                   Principle/Class (refs #672) and the
#                   rustdoc book builds warning-free
#   9. mod-compat   registry/baseline/vocabulary/trace gate:
#                   every upstream
#                   export/method + rtui-only binding
#                   classified, baseline pin fresh,
#                   convert-mod names in registry (#692)
#
# Any gate failing exits nonzero. Nothing here needs a live
# hc, a TTY, or the network — live-hc proof is separate
# (scripts/test-real-hc.sh) and stays UNVERIFIED until run.
#
# Usage: sh scripts/verify-real.sh
set -u
cd "$(dirname "$0")/.." || exit 2
command -v cargo >/dev/null 2>&1 || PATH="$HOME/.cargo/bin:$PATH"

fail=0
gate() { # gate <name> <status>
    if [ "$2" -eq 0 ]; then
        echo "PASS $1"
    else
        echo "FAIL $1"
        fail=1
    fi
}

# --- 1. stubs -------------------------------------------------
# Known intentional stubs, documented in code/docs, NOT gated:
#   - loader.rs Node-builtin stub modules (fs/child_process/…)
#     throw ENOENT on use; compat host APIs throw clearly.
#   - convert-mod emits TODO(convert-mod) markers into its
#     *output* and lists unsupported items — that is the
#     product, not unfinished work in this repo.
# Anything else unfinished in production code fails here.
stubs=$(grep -rnE 'todo!|unimplemented!|panic!\("not implemented|// *(TODO|FIXME|XXX)\b' \
    crates/*/src/*.rs mods/*/mod.js 2>/dev/null \
    | grep -v 'TODO(convert-mod)' \
    | grep -v 'appending TODO comments' || true)
if [ -n "$stubs" ]; then
    echo "$stubs"
    gate "stubs (unfinished markers in production code)" 1
else
    gate "stubs (unfinished markers in production code)" 0
fi

# --- 2. tests -------------------------------------------------
cargo test --workspace --exclude deskdive
gate "tests (cargo test --workspace --exclude deskdive)" $?

BIN=target/debug/herdr-rtui
# cargo test does not guarantee target/debug/herdr-rtui is
# relinked; probing a stale binary is a fake pass. Build it.
cargo build --workspace --exclude deskdive
gate "build (cargo build --workspace --exclude deskdive, fresh binary)" $?

# --- 4. missing hc socket: no fake pass -----------------------
# Run before the no-QuickJS build so $BIN is the QuickJS one.
missing_sock="${TMPDIR:-/tmp}/herdr-rtui-verify-real-missing-$$.sock"
rm -f "$missing_sock"
out=$(HC_SOCKET="$missing_sock" "$BIN" --check --no-config --no-auto-launch 2>&1)
rc=$?
if [ "$rc" -ne 0 ] \
    && printf '%s' "$out" | grep -q 'check: failed' \
    && ! printf '%s' "$out" | grep -q 'check: ok' \
    && ! printf '%s' "$out" | grep -q '^hc: .*connected'; then
    gate "missing hc (HC_SOCKET check nonzero, no fake pass)" 0
else
    echo "$out" | tail -5
    echo "missing-hc check exited $rc (want nonzero + 'check: failed')"
    gate "missing hc (HC_SOCKET check nonzero, no fake pass)" 1
fi

# --- 5. snapshot ----------------------------------------------
snap=$("$BIN" --snapshot --demo --no-config 2>&1)
rc=$?
if [ "$rc" -eq 0 ] && [ -n "$snap" ] \
    && printf '%s' "$snap" | grep -qi 'demo'; then
    gate "snapshot (--snapshot --demo renders, labelled demo)" 0
else
    echo "snapshot rc=$rc"
    gate "snapshot (--snapshot --demo renders, labelled demo)" 1
fi

# --- 7. idle cpu (refs #564) ----------------------------------
python3 scripts/test-idle-cpu-pty.py "$BIN"
gate "idle-cpu (scripts/test-idle-cpu-pty.py)" $?

# --- 6. self-review -------------------------------------------
python3 scripts/self-review.py
gate "self-review (scripts/self-review.py)" $?

# --- 8. module principles + rustdoc book (refs #672) -----
python3 scripts/check-module-principles.py
gate "module-principles (scripts/check-module-principles.py)" $?
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --exclude deskdive --no-deps \
    --document-private-items >/dev/null
gate "rustdoc (cargo doc --document-private-items, -D warnings)" $?

# --- 9. mod compat registry + baseline (refs #692) -----------
python3 scripts/mod-compat.py check
gate "mod-compat (scripts/mod-compat.py check)" $?
python3 scripts/mod-compat.py trace --check --bin "$BIN"
gate "mod-trace (corpus trace vs compat/trace-baseline.json)" $?

# --- 10. changelog fragments + generated docs What's new --
python3 scripts/changelog.py check
gate "changelog (scripts/changelog.py check)" $?

# --- 3. no-quickjs (separate target dir: must not overwrite
#        the QuickJS binary the gates above just verified) ---
CARGO_TARGET_DIR=target/verify-real-noquickjs \
    cargo test --workspace --exclude deskdive --no-default-features
gate "no-quickjs (cargo test --no-default-features)" $?

echo
if [ "$fail" -eq 0 ]; then
    echo "verify-real: PASS (live hc / other platforms still UNVERIFIED until run)"
else
    echo "verify-real: FAIL — fix the gate above; do not claim done"
fi
exit "$fail"

#!/bin/sh
# Verify the vendored Ghostty terminal-part AARs (refs #575).
#
# The terminal surface is terminal-emulator + terminal-view from our
# staging fork jshawnwang/termux-app-ghostty at the pinned commit
# below (Ghostty/libghostty-vt pin inside it), built arm64-v8a only.
# The Termux app, bootstrap/userland, pkg/apt and com.termux identity
# are NOT taken. Bumping the pin is a deliberate change: rebuild the
# AARs from the new fork commit, update the hashes here and in
# android/README.md in the same change, never silently.
#
# Rebuild (in the fork clone):
#   TERMUX_ABIS=arm64-v8a ./gradlew \
#     :terminal-emulator:assembleRelease :terminal-view:assembleRelease
#
# Usage: sh android/scripts/verify-terminal-aars.sh
# Needs: sha256sum (or shasum).
set -eu

FORK_COMMIT="787b2498c78b6b4d3ea53a4989b856ec0db28284"
EMULATOR_AAR="terminal-emulator-ghostty-787b2498.aar"
EMULATOR_SHA256="b22a324096e57e06d4de4b57a503170ab862126704a69d1e5479907291032f27"
VIEW_AAR="terminal-view-ghostty-787b2498.aar"
VIEW_SHA256="c27cff3ea5d6dc0cb02b66d43bac7b759c1f35c60961d0ec0f61adf0af322d6a"

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
libs_dir="$script_dir/../app/libs"

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    else
        shasum -a 256 "$1" | awk '{print $1}'
    fi
}

check() {
    file="$libs_dir/$1"
    expected="$2"
    if [ ! -f "$file" ]; then
        echo "FAIL: missing $file" >&2
        exit 1
    fi
    actual=$(sha256_of "$file")
    if [ "$actual" != "$expected" ]; then
        echo "FAIL: $1 sha256 $actual != pinned $expected" >&2
        exit 1
    fi
    echo "ok: $1 sha256 $actual"
}

echo "terminal AAR pin: jshawnwang/termux-app-ghostty $FORK_COMMIT"
check "$EMULATOR_AAR" "$EMULATOR_SHA256"
check "$VIEW_AAR" "$VIEW_SHA256"

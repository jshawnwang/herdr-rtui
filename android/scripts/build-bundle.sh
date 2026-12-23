#!/bin/sh
# Stage the complete bundled front door for a local Android build
# (refs #600 slice 1), the same pieces CI stages before
# assembleRelease: BusyBox + pinned hc + herdr-rtui in
# jniLibs/arm64-v8a, then verify the bundle and the vendored
# Ghostty terminal AARs. After this, `gradle -p android
# assembleDebug` (or assembleRelease) produces an APK whose front
# door is live on launch; without it the app honestly reports
# not-bundled and falls back to a shell.
#
# Usage: sh android/scripts/build-bundle.sh
# Needs: everything build-busybox.sh, fetch-hc.sh and
# build-rtui.sh need (NDK, curl, Rust aarch64-linux-android,
# libclang). Binaries land in gitignored jniLibs; nothing here is
# committed.
set -eu

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

sh "$script_dir/build-busybox.sh"
sh "$script_dir/fetch-hc.sh"
sh "$script_dir/build-rtui.sh"
sh "$script_dir/verify-bundle.sh"
sh "$script_dir/verify-terminal-aars.sh"
echo "bundle ready: gradle -p android assembleDebug"

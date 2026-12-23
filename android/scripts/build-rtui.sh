#!/bin/sh
# Build herdr-rtui for aarch64-linux-android and stage it as the APK
# jniLibs libherdr-rtui.so (refs #600 slice 1).
#
# This is the exact cargo step CI (.github/workflows/android.yml)
# used to inline, extracted so a local build bundles the same front
# door CI does instead of silently shipping the not-bundled fallback.
# Default features (QuickJS JS mods) plus bindgen, which
# ratatui-shell documents for targets without pre-generated QuickJS
# bindings such as aarch64-linux-android.
#
# Usage: sh android/scripts/build-rtui.sh [jniLibs-dir]
# Needs: Rust with the aarch64-linux-android target
# (rustup target add aarch64-linux-android), Android NDK
# (ANDROID_NDK_HOME / ANDROID_NDK_ROOT / ANDROID_NDK_LATEST_HOME,
# or an SDK under ANDROID_HOME / ANDROID_SDK_ROOT /
# ~/.local/share/android-sdk / the GitHub runner layout), and
# libclang for bindgen (LIBCLANG_PATH, /usr/lib, or the NDK's own).
set -eu

API_LEVEL="26"
repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
jni_dir=${1:-"$repo_root/android/app/src/main/jniLibs/arm64-v8a"}

ndk="${ANDROID_NDK_LATEST_HOME:-${ANDROID_NDK_ROOT:-${ANDROID_NDK_HOME:-}}}"
if [ -z "$ndk" ] || [ ! -d "$ndk" ]; then
    for sdk in "${ANDROID_SDK_ROOT:-}" "${ANDROID_HOME:-}" \
        "$HOME/.local/share/android-sdk" /usr/local/lib/android/sdk; do
        [ -n "$sdk" ] && [ -d "$sdk/ndk" ] || continue
        ndk=$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -1 || true)
        [ -n "$ndk" ] && [ -d "$ndk" ] && break
    done
fi
if [ -z "$ndk" ] || [ ! -d "$ndk" ]; then
    echo "error: Android NDK not found (set ANDROID_NDK_HOME)" >&2
    exit 1
fi
bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
clang="$bin/aarch64-linux-android${API_LEVEL}-clang"
[ -x "$clang" ] || { echo "error: $clang not found" >&2; exit 1; }

command -v cargo >/dev/null 2>&1 || {
    echo "error: cargo not found (install Rust, add ~/.cargo/bin to PATH)" >&2
    exit 1
}
if command -v rustup >/dev/null 2>&1; then
    rustup target list --installed | grep -qx aarch64-linux-android || {
        echo "error: Rust target aarch64-linux-android not installed" >&2
        echo "       run: rustup target add aarch64-linux-android" >&2
        exit 1
    }
fi

# bindgen needs a host libclang. Prefer an explicit LIBCLANG_PATH,
# then a system libclang (CI installs libclang-dev), then the NDK's.
if [ -z "${LIBCLANG_PATH:-}" ] || ! ls "$LIBCLANG_PATH"/libclang.so* >/dev/null 2>&1; then
    LIBCLANG_PATH=""
    for candidate in \
        $(find /usr/lib -maxdepth 3 -name 'libclang.so*' 2>/dev/null | head -1) \
        "$ndk/toolchains/llvm/prebuilt/linux-x86_64/lib/libclang.so"; do
        if [ -n "$candidate" ] && [ -f "$candidate" ]; then
            LIBCLANG_PATH=$(dirname "$candidate")
            break
        fi
    done
fi
if [ -z "$LIBCLANG_PATH" ] || ! ls "$LIBCLANG_PATH"/libclang.so* >/dev/null 2>&1; then
    echo "error: libclang not found for bindgen (set LIBCLANG_PATH or install libclang-dev)" >&2
    exit 1
fi
export LIBCLANG_PATH

export CC_aarch64_linux_android="$clang"
export CXX_aarch64_linux_android="$bin/aarch64-linux-android${API_LEVEL}-clang++"
export AR_aarch64_linux_android="$bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang"
export BINDGEN_EXTRA_CLANG_ARGS="--target=aarch64-linux-android${API_LEVEL} --sysroot=$ndk/toolchains/llvm/prebuilt/linux-x86_64/sysroot"

cd "$repo_root"
cargo build --locked --release --features bindgen \
    -p herdr-rtui --target aarch64-linux-android
mkdir -p "$jni_dir"
cp target/aarch64-linux-android/release/herdr-rtui \
    "$jni_dir/libherdr-rtui.so"
chmod 755 "$jni_dir/libherdr-rtui.so"
echo "herdr-rtui -> $jni_dir/libherdr-rtui.so"
ls -l "$jni_dir/libherdr-rtui.so"
file "$jni_dir/libherdr-rtui.so" || true

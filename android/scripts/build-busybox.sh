#!/bin/sh
# Build the bundled BusyBox (basic utilities) for arm64 Android.
#
# BusyBox is GPL-2.0-only. This script is the corresponding-source
# recipe: pinned upstream tarball + sha256 + the committed config
# fragment in android/busybox/. The binary ships as a separate
# libbusybox.so, never linked into herdr-rtui.
#
# Usage: sh android/scripts/build-busybox.sh [output-dir]
# Needs: Android NDK (ANDROID_NDK_HOME / ANDROID_NDK_ROOT /
# ANDROID_NDK_LATEST_HOME, or the GitHub runner SDK layout), curl,
# tar, make, a host C compiler for BusyBox's build tools.
set -eu

BUSYBOX_VERSION="1.36.1"
BUSYBOX_SHA256="b8cc24c9574d809e7279c3be349795c5d5ceb6fdf19ca709f80cde50e47de314"
API_LEVEL="28" # bionic glob() for ash, API 28+

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
out_dir=${1:-"$repo_root/android/app/src/main/jniLibs/arm64-v8a"}
work_dir=$(mktemp -d)
trap 'rm -rf "$work_dir"' EXIT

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
llvm_bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
clang="$llvm_bin/aarch64-linux-android${API_LEVEL}-clang"
[ -x "$clang" ] || { echo "error: $clang not found" >&2; exit 1; }

# BusyBox expects a GNU-style $(CROSS_COMPILE)gcc/ar/strip/... prefix.
# Shim those names onto the NDK clang/llvm tools. Wrapper scripts, not
# symlinks: the NDK clang driver is itself a script that resolves its
# sibling `clang` relative to its own path, so a symlink in another
# directory breaks it (CI run 49443671748).
shim_dir="$work_dir/shim"
mkdir -p "$shim_dir"
for pair in "gcc:$clang" "ar:$llvm_bin/llvm-ar" \
    "strip:$llvm_bin/llvm-strip" "nm:$llvm_bin/llvm-nm" \
    "objcopy:$llvm_bin/llvm-objcopy" "objdump:$llvm_bin/llvm-objdump" \
    "ld:$llvm_bin/ld.lld"; do
    name=${pair%%:*}
    target=${pair#*:}
    printf '#!/bin/sh\nexec "%s" "$@"\n' "$target" \
        >"$shim_dir/aarch64-linux-android-$name"
    chmod +x "$shim_dir/aarch64-linux-android-$name"
done

cd "$work_dir"
echo "downloading busybox-$BUSYBOX_VERSION.tar.bz2"
# busybox.net timed out from CI (run 49444493072); try mirrors, the
# pinned sha256 below decides what is acceptable either way.
downloaded=""
for url in \
    "https://busybox.net/downloads/busybox-$BUSYBOX_VERSION.tar.bz2" \
    "https://www.busybox.net/downloads/busybox-$BUSYBOX_VERSION.tar.bz2" \
    "https://distfiles.alpinelinux.org/distfiles/v3.20/busybox-$BUSYBOX_VERSION.tar.bz2"; do
    echo "trying $url"
    if curl -fsSL --connect-timeout 20 --max-time 180 \
        --retry 2 --retry-delay 5 -o busybox.tar.bz2 "$url"; then
        downloaded="$url"
        break
    fi
done
[ -n "$downloaded" ] || { echo "error: BusyBox download failed" >&2; exit 1; }
echo "downloaded from $downloaded"
echo "$BUSYBOX_SHA256  busybox.tar.bz2" | sha256sum -c -
tar -xjf busybox.tar.bz2
cd "busybox-$BUSYBOX_VERSION"

make allnoconfig >/dev/null
# Apply the committed basic-utilities fragment.
while IFS= read -r line; do
    case "$line" in
        CONFIG_*=*)
            symbol=${line%%=*}
            value=${line#*=}
            if grep -q "^$symbol=" .config; then
                sed -i "s|^$symbol=.*|$symbol=$value|" .config
            elif grep -q "^# $symbol is not set" .config; then
                sed -i "s|^# $symbol is not set|$symbol=$value|" .config
            else
                echo "$symbol=$value" >>.config
            fi
            ;;
    esac
done <"$repo_root/android/busybox/config-fragment"

cat >>.config <<EOF
CONFIG_EXTRA_CFLAGS="-DANDROID -D__ANDROID__ -D__ANDROID_API__=$API_LEVEL -D_GNU_SOURCE -Wno-error=implicit-function-declaration -Os"
CONFIG_CROSS_COMPILER_PREFIX="$shim_dir/aarch64-linux-android-"
CONFIG_SYSROOT="$ndk/toolchains/llvm/prebuilt/linux-x86_64/sysroot"
EOF

# Fill remaining symbols with defaults; never prompt in CI.
# HOSTCC is the host compiler for BusyBox's own build tools (fixdep);
# without it the cross shim gets used for host binaries.
yes "" | make HOSTCC="${HOSTCC:-cc}" oldconfig >/dev/null

# oldconfig defaults (via CONFIG_DESKTOP) pull in loginutils that do
# not build on bionic (crypt.h, getpass) and are not basic utilities
# for an app shell anyway. Force them off after oldconfig.
for symbol in CONFIG_PASSWD CONFIG_LOGIN CONFIG_SU CONFIG_GETTY \
    CONFIG_CRYPTPW CONFIG_MKPASSWD CONFIG_FEATURE_VI_REGEX_SEARCH \
    CONFIG_FEATURE_SHADOWPASSWDS CONFIG_ADDUSER CONFIG_DELUSER \
    CONFIG_ADDGROUP CONFIG_DELGROUP; do
    sed -i "s|^$symbol=.*|# $symbol is not set|" .config
done

make -j"$(nproc 2>/dev/null || echo 4)" \
    ARCH=arm64 HOSTCC="${HOSTCC:-cc}" \
    CROSS_COMPILE="$shim_dir/aarch64-linux-android-"

mkdir -p "$out_dir"
cp busybox "$out_dir/libbusybox.so"
"$llvm_bin/llvm-strip" "$out_dir/libbusybox.so" || true
echo "busybox $BUSYBOX_VERSION -> $out_dir/libbusybox.so"
ls -l "$out_dir/libbusybox.so"
file "$out_dir/libbusybox.so" || true

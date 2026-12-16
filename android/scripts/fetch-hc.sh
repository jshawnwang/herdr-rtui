#!/bin/sh
# Fetch the pinned fork-built herdr-core (hc) linux-aarch64 static
# binary for Android (refs #309). Source is our maintained fork
# jshawnwang/herdr-core (immutable `dev-<short12>` prerelease),
# not an official upstream release, so fork patches are what ships.
# The pinned fork commit + sha256 below are the identity, and
# bumping them is a deliberate change.
#
# One binary, two homes: in the APK it ships as jniLibs libhc.so
# (extracted to nativeLibraryDir, exec-allowed under W^X); the same
# file is copied to the standalone artifact dir as plain `hc` for a
# Termux test ($PREFIX/bin/hc, chmod +x). It is statically linked
# with no interpreter and no dynamic deps, and has no hardcoded app
# paths: HOME / XDG_* / HC_SOCKET env decides where its state and
# socket live, so the app and Termux each point it at their own.
#
# herdr-core is Apache-2.0; LICENSE + THIRD-PARTY-NOTICES from the
# release tarball are copied into the APK assets and the artifact.
#
# Usage: sh android/scripts/fetch-hc.sh [jniLibs-dir] [artifact-dir]
# Needs: curl, tar, sha256sum (or shasum), python3 (ELF report).
set -eu

HC_VERSION="0.1.23"
HC_FORK_COMMIT="652029e7ed0f69814caaf29e9b078569a24c4c07"
HC_TARGET="linux-aarch64"
HC_TARBALL_SHA256="10492d6f6f805c024507b6d62297153f79b0f857f8cc2ec1f133101ee7481232"
HC_BINARY_SHA256="4a338ccb9df4c3a8131759a263d48769dff2f0323228e4cd8108eb432e0df1a9"
HC_URL="https://github.com/jshawnwang/herdr-core/releases/download/dev-652029e7ed0f/herdr-core-${HC_TARGET}.tar.gz"

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
jni_dir=${1:-"$repo_root/android/app/src/main/jniLibs/arm64-v8a"}
artifact_dir=${2:-"$repo_root/android/hc-android-artifact"}
assets_dir="$repo_root/android/app/src/main/assets/herdr-core"
work_dir=$(mktemp -d)
trap 'rm -rf "$work_dir"' EXIT

check_sha256() {
    # $1 = expected, $2 = file
    if command -v sha256sum >/dev/null 2>&1; then
        echo "$1  $2" | sha256sum -c -
    else
        actual=$(shasum -a 256 "$2" | awk '{print $1}')
        [ "$actual" = "$1" ] || {
            echo "error: sha256 mismatch for $2: $actual != $1" >&2
            exit 1
        }
        echo "$2: OK"
    fi
}

echo "downloading fork herdr-core $HC_VERSION ($HC_TARGET, fork commit $HC_FORK_COMMIT)"
curl -fsSL --connect-timeout 20 --max-time 180 \
    --retry 3 --retry-delay 5 -o "$work_dir/hc.tar.gz" "$HC_URL"
check_sha256 "$HC_TARBALL_SHA256" "$work_dir/hc.tar.gz"

mkdir -p "$work_dir/unpacked"
tar --no-same-owner -xzf "$work_dir/hc.tar.gz" -C "$work_dir/unpacked"
binary="$work_dir/unpacked/herdr-core"
[ -f "$binary" ] || { echo "error: herdr-core missing in tarball" >&2; exit 1; }
check_sha256 "$HC_BINARY_SHA256" "$binary"
# The tarball's own VERSION.txt must name the pinned fork commit,
# so a swapped asset can never silently change the build.
grep -q "^fork commit $HC_FORK_COMMIT$" "$work_dir/unpacked/VERSION.txt" || {
    echo "error: tarball VERSION.txt does not name fork commit $HC_FORK_COMMIT" >&2
    cat "$work_dir/unpacked/VERSION.txt" >&2
    exit 1
}

# ELF report + gate: must be aarch64, statically linked, with no
# PT_INTERP (interpreter) and no PT_DYNAMIC (dynamic deps), or it
# will not exec from nativeLibraryDir / Termux as a plain file.
python3 - "$binary" <<'PYEOF'
import struct
import sys

path = sys.argv[1]
data = open(path, "rb").read()
if data[:4] != b"\x7fELF":
    sys.exit("error: not an ELF file: %s" % path)
ei_class, ei_data = data[4], data[5]
if ei_class != 2 or ei_data != 1:
    sys.exit("error: expected 64-bit little-endian ELF, got class=%d data=%d"
             % (ei_class, ei_data))
e_type, e_machine = struct.unpack_from("<HH", data, 16)
e_phoff = struct.unpack_from("<Q", data, 32)[0]
e_phentsize, e_phnum = struct.unpack_from("<HH", data, 54)
if e_machine != 183:  # EM_AARCH64
    sys.exit("error: expected aarch64 (e_machine=183), got %d" % e_machine)
interp = dynamic = False
for i in range(e_phnum):
    p_type = struct.unpack_from("<I", data, e_phoff + i * e_phentsize)[0]
    if p_type == 3:  # PT_INTERP
        interp = True
    if p_type == 2:  # PT_DYNAMIC
        dynamic = True
print("hc ELF: aarch64, e_type=%d, interpreter=%s, dynamic=%s, %d bytes"
      % (e_type, "yes" if interp else "none",
         "yes" if dynamic else "none (statically linked)", len(data)))
if interp or dynamic:
    sys.exit("error: hc binary is dynamically linked; it would not exec "
             "as a plain file on Android/Termux")
PYEOF

mkdir -p "$jni_dir" "$artifact_dir" "$assets_dir"
cp "$binary" "$jni_dir/libhc.so"
chmod 755 "$jni_dir/libhc.so"
cp "$binary" "$artifact_dir/hc"
chmod 755 "$artifact_dir/hc"
for notice in LICENSE THIRD-PARTY-NOTICES; do
    cp "$work_dir/unpacked/$notice" "$assets_dir/$notice"
    cp "$work_dir/unpacked/$notice" "$artifact_dir/$notice"
done
printf 'herdr-core %s (fork dev build, %s, statically linked aarch64)\nfork commit %s\ntarball sha256 %s\nbinary sha256 %s\nsource %s\nbinary reports upstream base version: hc %s\nlicense Apache-2.0 (see LICENSE + THIRD-PARTY-NOTICES)\n' \
    "$HC_VERSION" "$HC_TARGET" "$HC_FORK_COMMIT" "$HC_TARBALL_SHA256" \
    "$HC_BINARY_SHA256" "$HC_URL" "$HC_VERSION" >"$assets_dir/VERSION.txt"
cp "$assets_dir/VERSION.txt" "$artifact_dir/VERSION.txt"
(cd "$artifact_dir" && sha256sum hc >hc.sha256 2>/dev/null \
    || shasum -a 256 hc >hc.sha256)

echo "hc $HC_VERSION -> $jni_dir/libhc.so"
echo "hc $HC_VERSION -> $artifact_dir/hc (standalone, for Termux)"
ls -l "$jni_dir/libhc.so" "$artifact_dir/hc"
cat "$artifact_dir/hc.sha256"

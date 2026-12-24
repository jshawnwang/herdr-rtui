#!/bin/sh
# Verify the bundled front door is actually staged for the APK
# (refs #600 slice 1): libhc.so + libherdr-rtui.so + libbusybox.so
# in jniLibs/arm64-v8a, each an aarch64 ELF, plus the herdr-core
# licence assets. Prints size + sha256 per binary so a build report
# names exactly what shipped. Fails honestly (exit 1, named missing
# piece) instead of letting assembleDebug produce a not-bundled APK
# that only reveals itself on device.
#
# Usage: sh android/scripts/verify-bundle.sh [jniLibs-dir]
# Needs: python3 (ELF check), sha256sum (or shasum).
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
jni_dir=${1:-"$repo_root/android/app/src/main/jniLibs/arm64-v8a"}
assets_dir="$repo_root/android/app/src/main/assets/herdr-core"

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    else
        shasum -a 256 "$1" | awk '{print $1}'
    fi
}

fail=0
for name in libhc.so libherdr-rtui.so libbusybox.so; do
    file="$jni_dir/$name"
    if [ ! -f "$file" ]; then
        echo "FAIL: missing $file (run sh android/scripts/build-bundle.sh)" >&2
        fail=1
        continue
    fi
    if ! python3 - "$file" <<'PYEOF'
import struct
import sys

path = sys.argv[1]
data = open(path, "rb").read(64)
if data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
    sys.exit("not a 64-bit little-endian ELF")
e_machine = struct.unpack_from("<H", data, 18)[0]
if e_machine != 183:  # EM_AARCH64
    sys.exit("e_machine=%d, expected aarch64 (183)" % e_machine)
PYEOF
    then
        echo "FAIL: $file is not an aarch64 ELF" >&2
        fail=1
        continue
    fi
    size=$(wc -c <"$file" | tr -d ' ')
    echo "ok: $name $size bytes sha256 $(sha256_of "$file")"
done

for notice in LICENSE THIRD-PARTY-NOTICES VERSION.txt; do
    if [ ! -f "$assets_dir/$notice" ]; then
        echo "FAIL: missing $assets_dir/$notice (run sh android/scripts/fetch-hc.sh)" >&2
        fail=1
    else
        echo "ok: assets/herdr-core/$notice"
    fi
done

[ "$fail" -eq 0 ] || exit 1
echo "bundle front door staged: hc + herdr-rtui + BusyBox (arm64-v8a)"

#!/bin/sh
# Bundle a pinned, unmodified herdr-core beside herdr-rtui in a
# package directory (issue #127), so a plain first run is real
# with zero network. User-installed hc/herdr-core still wins:
# discovery checks hc_path/$HC_BIN/PATH before exe-adjacent.
# herdr-core is Apache-2.0; its LICENSE + THIRD-PARTY-NOTICES
# are copied to licenses/herdr-core/ in the package.
# Usage: sh scripts/bundle-hc.sh <rust-target> <package-dir>
# Exit 0 with no bundle for targets without a verified hc
# transport/upstream build (Windows, Android/Termux).
set -eu
HC_VERSION="0.1.23"
target="${1:?rust target required}"
pkg="${2:?package dir required}"
case "$target" in
  x86_64-unknown-linux-gnu|x86_64-unknown-linux-musl)
    hc_target="linux-x86_64"
    sha="c2779a183d8dae5183e08a3492b7fcb24e95d5da26386428365a884a9c02066d" ;;
  aarch64-unknown-linux-musl)
    hc_target="linux-aarch64"
    sha="7ea2d4a3ed1d5b8b93331f72666aabf6e219dc73c1791a84ab4ff4a6ef93483d" ;;
  aarch64-apple-darwin)
    hc_target="macos-aarch64"
    sha="42627cb9328d181b80aaa82f64e4f404fd7df12f9f8c723269d7208d5ea76d09" ;;
  x86_64-apple-darwin)
    hc_target="macos-x86_64"
    sha="e0fb56a1ed6209bfff082ad78344e2b5847fbe3122db55df355d5bbb4c2a8e33" ;;
  *)
    echo "bundle-hc: no bundled herdr-core for $target (notify-only)"
    exit 0 ;;
esac
url="https://releases.herdr.dev/core/${HC_VERSION}/herdr-core-${hc_target}.tar.gz"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
echo "bundle-hc: downloading herdr-core ${HC_VERSION} (${hc_target})"
curl -fsSL "$url" -o "$tmp/hc.tar.gz"
if command -v sha256sum >/dev/null 2>&1; then
  echo "${sha}  $tmp/hc.tar.gz" | sha256sum -c -
else
  actual="$(shasum -a 256 "$tmp/hc.tar.gz" | awk '{print $1}')"
  [ "$actual" = "$sha" ] || { echo "bundle-hc: SHA-256 mismatch: $actual != $sha" >&2; exit 1; }
  echo "$tmp/hc.tar.gz: OK"
fi
mkdir -p "$tmp/unpacked" "$pkg/licenses/herdr-core"
tar -xzf "$tmp/hc.tar.gz" -C "$tmp/unpacked"
cp "$tmp/unpacked/herdr-core" "$pkg/herdr-core"
chmod 755 "$pkg/herdr-core"
cp "$tmp/unpacked/LICENSE" "$tmp/unpacked/THIRD-PARTY-NOTICES" "$pkg/licenses/herdr-core/"
printf 'herdr-core %s (%s)\nsha256 %s\nsource %s\nlicense Apache-2.0 (see licenses/herdr-core/)\n' "$HC_VERSION" "$hc_target" "$sha" "$url" > "$pkg/licenses/herdr-core/VERSION.txt"
echo "bundle-hc: bundled herdr-core ${HC_VERSION} into $pkg"

#!/bin/sh
# Bundle a pinned herdr-core beside herdr-rtui in a package
# directory (issue #127), so a plain first run is real with zero
# network. User-installed hc/herdr-core still wins: discovery
# checks hc_path/$HC_BIN/PATH before exe-adjacent, so installing
# your own hc overrides the bundled one.
#
# Linux bundles our fork (jshawnwang/herdr-core): sharing and
# Tailscale machine routes are fork features, so the official
# core would leave them dead in a downloaded archive. The pin is
# an immutable per-commit `dev-<short12>` prerelease + tarball
# sha256 + fork commit, verified fail-closed; never pin the
# rolling `dev` release (it moves under the pin). Bumping the
# fork pin is a deliberate change: update commit + both sha256
# from that release's SHA256SUMS.txt together.
# macOS keeps the pinned official core (the fork publishes no
# macOS build yet), so fork-only features need a user-installed
# fork hc there. herdr-core is Apache-2.0 either way; LICENSE +
# THIRD-PARTY-NOTICES are copied to licenses/herdr-core/.
# Usage: sh scripts/bundle-hc.sh <rust-target> <package-dir>
# Exit 0 with no bundle for targets without a verified hc
# transport/build (Windows, Android/Termux).
set -eu
HC_VERSION="0.1.23"
HC_FORK_COMMIT="41a592fc986102d81f7f520e876489e646e2c867"
target="${1:?rust target required}"
pkg="${2:?package dir required}"
case "$target" in
  x86_64-unknown-linux-gnu|x86_64-unknown-linux-musl)
    hc_target="linux-x86_64"
    sha="6a306cc6e828ec36a195000002926235c932439b788645114e2344f4c42c91fa"
    url="https://github.com/jshawnwang/herdr-core/releases/download/dev-41a592fc9861/herdr-core-${hc_target}.tar.gz"
    source_desc="fork jshawnwang/herdr-core commit ${HC_FORK_COMMIT}" ;;
  aarch64-unknown-linux-musl)
    hc_target="linux-aarch64"
    sha="f8dc3e4a5921769e358426651e82b02b53e520c01259c30096e2480339a86507"
    url="https://github.com/jshawnwang/herdr-core/releases/download/dev-41a592fc9861/herdr-core-${hc_target}.tar.gz"
    source_desc="fork jshawnwang/herdr-core commit ${HC_FORK_COMMIT}" ;;
  aarch64-apple-darwin)
    hc_target="macos-aarch64"
    sha="42627cb9328d181b80aaa82f64e4f404fd7df12f9f8c723269d7208d5ea76d09"
        source_desc="official herdr-core ${HC_VERSION} (fork publishes no macOS build yet)" ;;
  x86_64-apple-darwin)
    hc_target="macos-x86_64"
    sha="e0fb56a1ed6209bfff082ad78344e2b5847fbe3122db55df355d5bbb4c2a8e33"
        source_desc="official herdr-core ${HC_VERSION} (fork publishes no macOS build yet)" ;;
  *)
    echo "bundle-hc: no bundled herdr-core for $target (notify-only)"
    exit 0 ;;
esac
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
echo "bundle-hc: downloading herdr-core ${HC_VERSION} (${hc_target}, ${source_desc})"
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
printf 'herdr-core %s (%s)\nsha256 %s\nsource %s\n%s\nlicense Apache-2.0 (see licenses/herdr-core/)\n' "$HC_VERSION" "$hc_target" "$sha" "$url" "$source_desc" > "$pkg/licenses/herdr-core/VERSION.txt"
echo "bundle-hc: bundled herdr-core ${HC_VERSION} (${source_desc}) into $pkg"

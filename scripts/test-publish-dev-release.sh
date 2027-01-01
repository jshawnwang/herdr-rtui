#!/bin/sh
# Stub test for publish-dev-release.sh (refs #839): fake
# `gh` records every call; fixture dist carries the dev
# matrix (x86_64 gnu desktop default + aarch64 musl +
# windows zip/tar.gz + vsix). Asserts the stable asset
# names, SHA256SUMS over exactly those, upload of the gnu
# default (never x86_64 musl), and deletion of a stale
# x86_64 musl asset left on the rolling dev prerelease.
set -eu
cd "$(dirname "$0")/.."
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/dist" "$tmp/bin"
for name in \
  herdr-rtui-v0.3.1-x86_64-unknown-linux-gnu.tar.gz \
  herdr-rtui-v0.3.1-aarch64-unknown-linux-musl.tar.gz \
  herdr-rtui-v0.3.1-x86_64-pc-windows-msvc.zip \
  herdr-rtui-v0.3.1-x86_64-pc-windows-msvc.tar.gz \
  herdr-rtui-0.3.1.vsix; do
  echo "fixture $name" > "$tmp/dist/$name"
done
cat > "$tmp/bin/gh" <<'EOF'
#!/bin/sh
echo "gh $*" >> "$GH_LOG"
case "$*" in
  *"release view"*"--json assets"*)
    printf '%s\n' \
      herdr-rtui-dev-x86_64-unknown-linux-musl.tar.gz \
      herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz \
      SHA256SUMS.txt
    ;;
esac
exit 0
EOF
chmod +x "$tmp/bin/gh"
GH_LOG="$tmp/gh.log" PATH="$tmp/bin:$PATH" \
  VERSION=0.3.1-pr839-01012200 GITHUB_SHA=0123456789abcdef \
  sh scripts/publish-dev-release.sh "$tmp/dist" > "$tmp/out.log"

fail() { echo "test-publish-dev-release: FAIL: $1" >&2; cat "$tmp/gh.log" >&2; exit 1; }
for asset in \
  herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz \
  herdr-rtui-dev-aarch64-unknown-linux-musl.tar.gz \
  herdr-rtui-dev-x86_64-pc-windows-msvc.zip \
  herdr-rtui-dev-x86_64-pc-windows-msvc.tar.gz \
  herdr-rtui-0.3.1.vsix SHA256SUMS.txt; do
  [ -f "$tmp/dist/$asset" ] || fail "missing renamed asset $asset"
  grep -q "$asset" "$tmp/dist/SHA256SUMS.txt" || \
    [ "$asset" = SHA256SUMS.txt ] || fail "SHA256SUMS lacks $asset"
done
grep -q 'release upload dev .*herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz' \
  "$tmp/gh.log" || fail "gnu default not uploaded"
grep -q 'release upload dev .*aarch64-unknown-linux-musl' \
  "$tmp/gh.log" || fail "aarch64 musl not uploaded"
grep -q 'release upload dev .*x86_64-pc-windows-msvc.zip' \
  "$tmp/gh.log" || fail "windows zip not uploaded"
if grep 'release upload' "$tmp/gh.log" | \
     grep -q 'x86_64-unknown-linux-musl'; then
  fail "stale x86_64 musl uploaded as dev default"
fi
grep -q 'release delete-asset dev herdr-rtui-dev-x86_64-unknown-linux-musl.tar.gz' \
  "$tmp/gh.log" || fail "stale x86_64 musl asset not deleted"
grep -q 'glibc desktop' "$tmp/gh.log" || fail "title lacks glibc desktop"
echo "test-publish-dev-release: PASS (gnu default + aarch64 musl + windows + vsix + SHA, stale x86 musl deleted)"

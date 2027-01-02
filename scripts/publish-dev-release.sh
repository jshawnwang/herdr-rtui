#!/bin/sh
# Publish the rolling dev build as a public GitHub prerelease
# (issue #94).
#
# Why not a workflow artifact: Actions artifacts need a signed-in
# GitHub session, so `wget <artifact-url>` 404s. Release assets on
# a public repo download anonymously, so the dev build lives on a
# rolling prerelease with the fixed tag `dev` and a fixed asset
# name — one stable wget URL, replaced on every merge to main:
#
#   https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
#
# It is a prerelease (never "Latest"): x86_64 glibc desktop
# build (AlmaLinux 8-class, GLIBC <= 2.28, desktop feature
# built in, HUD auto-on; refs #839) is the default dev
# download, aarch64 musl serves the unkernel try page
# (Pages fetches it from here; Android stays musl-based,
# desktop feature off), Windows x86_64 rides along, and it
# never
# touches npm or the formal multi-platform release. The `dev`
# tag is force-moved to the built commit each time; stale assets
# from earlier runs are deleted so nothing accumulates.
#
# Usage: VERSION=0.2.10-pr111-12122229 GITHUB_SHA=<sha> \
#          sh scripts/publish-dev-release.sh [dist-dir]
# Needs: gh (authenticated; in CI GH_TOKEN with contents: write),
#        the packaged gnu/musl/windows archives in dist-dir.
set -eu

dist="${1:-dist}"
version="${VERSION:?VERSION (stamped dev version) is required}"
sha="${GITHUB_SHA:?GITHUB_SHA (built commit) is required}"
repo="${GITHUB_REPOSITORY:-jshawnwang/herdr-rtui}"
tag="dev"
asset="herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz"
asset_arm="herdr-rtui-dev-aarch64-unknown-linux-musl.tar.gz"
asset_win="herdr-rtui-dev-x86_64-pc-windows-msvc.zip"
asset_win_tar="herdr-rtui-dev-x86_64-pc-windows-msvc.tar.gz"
# VS Code extension, version matching the rtui line (base of
# the dev stamp: 0.2.14-prNNN-stamp -> herdr-rtui-0.2.14.vsix).
vsix="herdr-rtui-${version%%-*}.vsix"
url="https://github.com/${repo}/releases/download/${tag}/${asset}"

# Exactly one packaged tarball per Linux leg (versioned
# names from the build job): x86_64 gnu desktop default +
# aarch64 musl try-page asset (refs #839). Rename to the
# stable asset names so the download URLs never change.
# Directories inside stay versioned. A stale x86_64 musl
# asset from earlier dev runs is not in the keep-list
# below, so it is deleted on publish.
for spec in "x86_64-unknown-linux-gnu" "aarch64-unknown-linux-musl"; do
  set -- "$dist"/herdr-rtui-v*-"${spec}".tar.gz
  if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
    echo "publish-dev-release: expected one ${spec} tarball in $dist, got: $*" >&2
    exit 1
  fi
  mv "$1" "$dist/herdr-rtui-dev-${spec}.tar.gz"
done
# Windows dev bundle (refs #719 device gate): rtui.exe +
# bundled herdr-core.exe + conpty, exact dev stamp inside.
for ext in zip tar.gz; do
  set -- "$dist"/herdr-rtui-v*-x86_64-pc-windows-msvc."$ext"
  if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
    echo "publish-dev-release: expected one windows $ext in $dist, got: $*" >&2
    exit 1
  fi
  mv "$1" "$dist/herdr-rtui-dev-x86_64-pc-windows-msvc.$ext"
done
if [ ! -f "$dist/$vsix" ]; then
  echo "publish-dev-release: expected VS Code extension $vsix in $dist (scripts/package-vsix.py)" >&2
  exit 1
fi
(cd "$dist" && sha256sum "$asset" "$asset_arm" "$asset_win" "$asset_win_tar" "$vsix" > SHA256SUMS.txt)
cat "$dist/SHA256SUMS.txt"

notes="$(mktemp)"
trap 'rm -f "$notes"' EXIT
cat > "$notes" <<EOF
Rolling **dev** build (Linux x86_64 glibc desktop default + aarch64 musl, Windows x86_64), replaced on
every merge to \`main\`. Not a formal release: it is a
prerelease, never marked Latest, and npm is not published
from it. For the stable multi-platform release see the
latest \`v*\` release.

- Version: \`herdr-rtui ${version}\` (\`--version\` prints this)
- Commit: \`${sha}\`

Download and test (no GitHub login needed):

\`\`\`sh
wget ${url}
wget https://github.com/${repo}/releases/download/${tag}/${vsix}
wget https://github.com/${repo}/releases/download/${tag}/${asset_win}
wget https://github.com/${repo}/releases/download/${tag}/SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt
tar xzf ${asset}
./herdr-rtui-v*/herdr-rtui --version
code --install-extension ${vsix}   # VS Code extension, same version line
\`\`\`

Android APKs are not built for dev (refs #415): they ship with
formal \`v*\` releases, or by manual dispatch
(\`gh workflow run android.yml\`) when a phone test is needed.

The aarch64 asset (\`${asset_arm}\`) is what the
[unkernel try page](https://jshawnwang.github.io/herdr-rtui/try.html)
runs, so the browser try tracks dev, not the formal release.
EOF

title="herdr-rtui dev ${version} (glibc desktop + aarch64 musl + windows, rolling)"

if gh release view "$tag" --repo "$repo" >/dev/null 2>&1; then
  # Replace in place: drop stale assets (old names from earlier
  # runs), clobber-upload the stable names, refresh title/notes,
  # keep it a prerelease, then move the tag to this commit.
  assets_list="$(mktemp)"
  gh release view "$tag" --repo "$repo" --json assets \
    --jq '.assets[].name' > "$assets_list"
  while IFS= read -r name; do
    case "$name" in
      "$asset"|"$asset_arm"|"$asset_win"|"$asset_win_tar"|"$vsix"|SHA256SUMS.txt) ;; # stale APK/old names deleted (refs #415)
      *) gh release delete-asset "$tag" "$name" --repo "$repo" --yes ;;
    esac
  done < "$assets_list"
  rm -f "$assets_list"
  gh release upload "$tag" "$dist/$asset" "$dist/$asset_arm" "$dist/$asset_win" "$dist/$asset_win_tar" "$dist/$vsix" "$dist/SHA256SUMS.txt" \
    --repo "$repo" --clobber
  gh release edit "$tag" --repo "$repo" \
    --title "$title" --notes-file "$notes" --prerelease
  # Force-move the rolling tag; create the ref if it vanished.
  gh api -X PATCH "repos/${repo}/git/refs/tags/${tag}" \
    -f sha="$sha" -F force=true >/dev/null 2>&1 ||
  gh api -X POST "repos/${repo}/git/refs" \
    -f ref="refs/tags/${tag}" -f sha="$sha" >/dev/null
else
  gh release create "$tag" "$dist/$asset" "$dist/$asset_arm" "$dist/$asset_win" "$dist/$asset_win_tar" "$dist/$vsix" "$dist/SHA256SUMS.txt" \
    --repo "$repo" --prerelease --latest=false \
    --target "$sha" --title "$title" --notes-file "$notes"
fi

echo "dev prerelease updated: $url"

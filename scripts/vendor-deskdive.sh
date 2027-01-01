#!/bin/sh
# vendor-deskdive: sync crates/vendor/deskdive to an upstream
# DeskDive commit (refs #811). Extracts the clean upstream tree,
# then reapplies the numbered local patches in
# crates/vendor/deskdive/patches/ in order. UPSTREAM.md and
# patches/ are ours and are preserved.
#
# Usage: sh scripts/vendor-deskdive.sh [upstream-commit]
# Default pin: the commit recorded in UPSTREAM.md.
set -eu
cd "$(dirname "$0")/.."
repo_root=$(pwd)
dest=crates/vendor/deskdive
pin=${1:-68349a83f7df0d822dd96dd9ac20d9a7d2ed553c}
upstream=https://github.com/lymvista/DeskDive.git

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/vendor-deskdive.XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT INT TERM

echo "+ git clone $upstream"
git clone --quiet "$upstream" "$tmpdir/upstream"
git -C "$tmpdir/upstream" checkout --quiet "$pin"
full=$(git -C "$tmpdir/upstream" rev-parse HEAD)
echo "upstream pin: $full"

# Remove the old vendored tree except our UPSTREAM.md + patches/.
find "$dest" -mindepth 1 -maxdepth 1 \
    ! -name UPSTREAM.md ! -name patches \
    -exec rm -rf {} +

# Extract clean upstream, minus the paths UPSTREAM.md lists as
# not vendored (.github, site, Cargo.lock, .gitignore, .config).
git -C "$tmpdir/upstream" archive "$full" \
    | tar -x -C "$dest" \
        --exclude=.github --exclude=site --exclude=.config \
        --exclude=Cargo.lock --exclude=.gitignore

for patch in "$dest"/patches/[0-9]*.patch; do
    [ -e "$patch" ] || continue
    echo "+ git apply $patch"
    git -C "$repo_root" apply "$patch"
done

echo "vendored DeskDive at $full into $dest"
echo "next: update the pin + sync log in $dest/UPSTREAM.md,"
echo "      cargo update -p deskdive && cargo check -p deskdive"

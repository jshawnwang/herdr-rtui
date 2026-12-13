#!/bin/sh
# Fixture tests for scripts/upstream-sync-apply.sh (refs #193).
# Builds a fake upstream repo (crates/herdr-shell) and a fake hr
# root (vendor/herdr-shell + patches/herdr-shell + UPSTREAM.toml)
# in a temp dir; no network, no cargo. Cases:
#   1. no drift            -> exit 0, vendor untouched
#   2. irrelevant drift    -> exit 0, pin not advanced
#   3. clean relevant drift-> exit 2, vendor = pristine + patch,
#                             pin_rev advanced to upstream tip
#   4. broken patch        -> exit 3, vendor + pin untouched
#   5. upstream workflow change on clean drift -> exit 2 and the
#      report carries the manual-path note (never applied)
#
# Usage: sh scripts/test-upstream-sync-apply.sh
set -u

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd) || exit 1
apply="$script_dir/upstream-sync-apply.sh"
[ -f "$apply" ] || { echo "FAIL: $apply not found" >&2; exit 1; }

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/hr-test-upstream-sync-apply.XXXXXX") || exit 1
if [ "${HR_TEST_KEEP_TMP:-0}" = 1 ]; then
    echo "keeping fixture dir: $tmpdir"
else
    trap 'rm -rf "$tmpdir"' EXIT
fi
fail=0
check() { # check <name> <status>
    if [ "$2" -eq 0 ]; then echo "PASS $1"; else echo "FAIL $1"; fail=1; fi
}

export GIT_AUTHOR_NAME=fixture GIT_AUTHOR_EMAIL=fixture@example.invalid
export GIT_COMMITTER_NAME=fixture GIT_COMMITTER_EMAIL=fixture@example.invalid
export GIT_CONFIG_NOSYSTEM=1 HOME="$tmpdir/home"
mkdir -p "$HOME"

# --- fake upstream ------------------------------------------------
upstream="$tmpdir/upstream"
mkdir -p "$upstream/crates/herdr-shell/src" "$upstream/.github/workflows"
cd "$upstream" || exit 1
git init -q -b master .
printf '[package]\nname = "herdr-shell"\nversion = "0.1.0"\n' > crates/herdr-shell/Cargo.toml
printf 'pub fn value() -> u32 { 1 }\n' > crates/herdr-shell/src/lib.rs
printf 'name: ci\n' > .github/workflows/ci.yml
printf '# upstream\n' > README.md
git add -A && git commit -qm "upstream v1"
pin_rev=$(git rev-parse HEAD)

# --- fake hr root ---------------------------------------------------
make_root() { # make_root <dir>: vendor = pristine v1 + patch stack
    root=$1
    mkdir -p "$root/vendor" "$root/patches/herdr-shell" "$root/scripts"
    # Vendor starts at the pinned rev, not current upstream tip.
    git -C "$upstream" archive "$pin_rev" crates/herdr-shell \
        | tar -x -C "$root" --strip-components=1
    mv "$root/herdr-shell" "$root/vendor/herdr-shell"
    # Patch: headless marker in lib.rs + UPSTREAM.toml creation,
    # mirroring patches/herdr-shell/0001 + 0003 shape.
    cat > "$root/patches/herdr-shell/0001-headless.patch" <<'PATCH'
diff --git a/vendor/herdr-shell/src/lib.rs b/vendor/herdr-shell/src/lib.rs
--- a/vendor/herdr-shell/src/lib.rs
+++ b/vendor/herdr-shell/src/lib.rs
@@ -1 +1,2 @@
 pub fn value() -> u32 { 1 }
+pub fn headless() -> bool { true }
PATCH
    cat > "$root/patches/herdr-shell/0002-pin.patch" <<PATCH
diff --git a/vendor/herdr-shell/UPSTREAM.toml b/vendor/herdr-shell/UPSTREAM.toml
new file mode 100644
--- /dev/null
+++ b/vendor/herdr-shell/UPSTREAM.toml
@@ -0,0 +1,4 @@
+# Vendored herdr-shell pin (refs #193).
+repo = "$upstream"
+path = "crates/herdr-shell"
+pin_rev = "$pin_rev"
PATCH
    # Installed vendor tree = patched pristine, as in the real repo.
    git -C "$root" init -q .
    git -C "$root" apply patches/herdr-shell/0001-headless.patch
    git -C "$root" apply patches/herdr-shell/0002-pin.patch
    git -C "$root" add -A && git -C "$root" commit -qm "vendored at pin"
}

run_apply() { # run_apply <root> -> exit code; report at $root/report.md
    HR_REPO_ROOT=$1 sh "$apply" "$1/report.md" >/dev/null 2>&1
    echo $?
}

# Case 1: no drift.
root="$tmpdir/root-nodrift"; make_root "$root"
rc=$(run_apply "$root")
[ "$rc" -eq 0 ] && grep -q "pin_rev = \"$pin_rev\"" "$root/vendor/herdr-shell/UPSTREAM.toml"
check "no drift: exit 0, pin unchanged" $?

# Case 2: irrelevant drift (upstream README only).
printf '# upstream v2\n' > "$upstream/README.md"
git -C "$upstream" commit -qam "docs only"
root="$tmpdir/root-irrelevant"; make_root "$root"
rc=$(run_apply "$root")
[ "$rc" -eq 0 ] && grep -q "pin_rev = \"$pin_rev\"" "$root/vendor/herdr-shell/UPSTREAM.toml" \
    && grep -q 'no relevant drift' "$root/report.md"
check "irrelevant drift: exit 0, pin not advanced" $?

# Case 3+5: clean relevant drift + upstream workflow change.
printf 'pub fn extra() -> u32 { 2 }\n' \
    > "$upstream/crates/herdr-shell/src/extra.rs"
printf 'name: ci\n# v2\n' > "$upstream/.github/workflows/ci.yml"
git -C "$upstream" add -A && git -C "$upstream" commit -qm "shell extra + workflow"
tip_rev=$(git -C "$upstream" rev-parse HEAD)
root="$tmpdir/root-clean"; make_root "$root"
rc=$(run_apply "$root")
# Patch context is the value() line, still present: applies after it.
[ "$rc" -eq 2 ] \
    && grep -q "pin_rev = \"$tip_rev\"" "$root/vendor/herdr-shell/UPSTREAM.toml" \
    && grep -q 'pub fn extra' "$root/vendor/herdr-shell/src/extra.rs" \
    && grep -q 'pub fn headless' "$root/vendor/herdr-shell/src/lib.rs" \
    && grep -q 'Manual path: upstream workflow changes' "$root/report.md" \
    && [ ! -e "$root/.github" ]
check "clean drift: exit 2, vendor synced, pin advanced, workflow manual-path only" $?

# Case 4: broken patch (upstream rewrites the patched line).
printf 'pub fn value() -> u32 { 99 }\n' > "$upstream/crates/herdr-shell/src/lib.rs"
git -C "$upstream" commit -qam "shell rewrite"
root="$tmpdir/root-broken"; make_root "$root"
before=$(cat "$root/vendor/herdr-shell/src/lib.rs")
rc=$(run_apply "$root")
[ "$rc" -eq 3 ] \
    && [ "$(cat "$root/vendor/herdr-shell/src/lib.rs")" = "$before" ] \
    && grep -q "pin_rev = \"$pin_rev\"" "$root/vendor/herdr-shell/UPSTREAM.toml" \
    && grep -q 'drift, broken' "$root/report.md"
check "broken patch: exit 3, vendor + pin untouched" $?

if [ "$fail" -eq 0 ]; then
    echo "test-upstream-sync-apply: all cases pass"
else
    echo "test-upstream-sync-apply: FAILURES" >&2
fi
exit "$fail"

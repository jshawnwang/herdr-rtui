#!/bin/sh
# upstream-sync-apply: materialize a clean upstream sync of the
# vendored herdr-shell into this working tree (refs #193).
#
# Companion to scripts/upstream-sync-canary.sh (detect + report,
# never writes). This script is the write half used by
# .github/workflows/upstream-sync.yml to build the one updating
# sync PR:
#
#   1. Read repo / path / pin_rev from
#      vendor/herdr-shell/UPSTREAM.toml.
#   2. Fetch upstream branch tip + pinned rev (shallow, same
#      fallback as the canary).
#   3. Path-filter pin..tip to the vendored crate plus upstream
#      Cargo.toml / Cargo.lock. No relevant change: exit 0,
#      working tree untouched.
#   4. On relevant drift, stage pristine upstream crate as
#      vendor/herdr-shell in a temp repo root and apply
#      patches/herdr-shell/*.patch in name order. Any patch
#      failure: exit 3, working tree untouched (broken drift is
#      a human patch-stack rebase, never a bot guess).
#   5. On clean apply, replace vendor/herdr-shell with the
#      patched tree and advance pin_rev in UPSTREAM.toml to the
#      fetched tip. That pin advance is visible in the sync PR
#      diff and only lands when a human merges it: no silent pin
#      advance. Exit 2 = synced tree ready in the working copy.
#
# This script writes ONLY under vendor/herdr-shell/. It never
# touches .github/workflows/, scripts/, patches/, Cargo.toml, or
# Cargo.lock; the workflow validates the resulting diff against
# that allowlist (plus Cargo.lock, which cargo itself updates)
# before committing. Upstream workflow changes are reported as a
# manual-path note, never vendored or applied.
#
# Usage: sh scripts/upstream-sync-apply.sh [report-file]
#
# Env overrides (all optional, mirroring the canary):
#   HR_REPO_ROOT       repo root (default: parent of scripts/)
#   HR_UPSTREAM_TOML   pin file
#   HR_UPSTREAM_REPO   upstream git URL/path (default: pin file)
#   HR_UPSTREAM_PATH   vendored path upstream
#   HR_UPSTREAM_BRANCH upstream branch (default: master)
#   HR_PATCH_DIR       patch dir (default: patches/herdr-shell)
#   HR_REPORT_FILE     report path if no argument is given
#   HR_SYNC_ALLOW_DIRTY=1
#                      proceed even if vendor/herdr-shell has
#                      uncommitted changes (default: refuse, so a
#                      local run cannot clobber human edits)
#
# Exit codes (same as the canary):
#   0  no relevant drift; working tree untouched
#   2  clean drift synced into the working tree; ready to commit
#   3  drift, broken (patch stack does not apply); untouched
#   1  operational error; untouched, not drift evidence
set -u

report_arg=${1:-}
case "$report_arg" in
    -h|--help)
        sed -n '2,58p' "$0" | sed 's/^# \{0,1\}//'
        exit 0 ;;
    -*)
        echo "upstream-sync-apply: unknown argument: $report_arg" >&2
        exit 1 ;;
esac
[ "$#" -le 1 ] || { echo "upstream-sync-apply: too many arguments" >&2; exit 1; }

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd) || exit 1
repo_root=${HR_REPO_ROOT:-$(dirname -- "$script_dir")}
upstream_toml=${HR_UPSTREAM_TOML:-"$repo_root/vendor/herdr-shell/UPSTREAM.toml"}
patch_dir=${HR_PATCH_DIR:-"$repo_root/patches/herdr-shell"}
branch=${HR_UPSTREAM_BRANCH:-master}
allow_dirty=${HR_SYNC_ALLOW_DIRTY:-0}
report_file=${report_arg:-${HR_REPORT_FILE:-"$repo_root/upstream-sync-report.md"}}
vendor_dir="$repo_root/vendor/herdr-shell"

report_dir=$(dirname -- "$report_file")
mkdir -p "$report_dir" 2>/dev/null || {
    echo "upstream-sync-apply: cannot create report directory: $report_dir" >&2
    exit 1
}
: > "$report_file" 2>/dev/null || {
    echo "upstream-sync-apply: cannot write report file: $report_file" >&2
    exit 1
}
report() { printf '%s\n' "$*" >> "$report_file"; }
report_block() {
    block_lines=$(wc -l < "$1" | tr -d ' ')
    report '```'
    head -n "${2:-200}" "$1" >> "$report_file"
    report '```'
    [ "$block_lines" -gt "${2:-200}" ] && report "($block_lines lines total, first ${2:-200} shown)"
    return 0
}

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/hr-upstream-sync-apply.XXXXXX") || exit 1
trap 'rm -rf "$tmpdir"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

die() {
    report ""
    report "## Verdict: error (exit 1)"
    report ""
    report "$1"
    report ""
    report "Operational failure, not drift evidence. Working tree untouched."
    echo "upstream-sync-apply: error: $1" >&2
    exit 1
}

command -v git >/dev/null 2>&1 || die "git not found on PATH"
[ -f "$upstream_toml" ] || die "pin file not found: $upstream_toml"
[ -d "$vendor_dir" ] || die "vendor dir not found: $vendor_dir"

toml_get() {
    value=$(sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*\"\([^\"]*\)\".*/\1/p" "$upstream_toml" | head -n 1)
    [ -n "$value" ] || value=$(sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*'\([^']*\)'.*/\1/p" "$upstream_toml" | head -n 1)
    printf '%s' "$value"
}

pin_rev=$(toml_get pin_rev)
upstream_repo=${HR_UPSTREAM_REPO:-$(toml_get repo)}
upstream_path=${HR_UPSTREAM_PATH:-$(toml_get path)}
[ -n "$upstream_path" ] || upstream_path=crates/herdr-shell
[ -n "$pin_rev" ] || die "no pin_rev in $upstream_toml"
[ -n "$upstream_repo" ] || die "no repo in $upstream_toml and HR_UPSTREAM_REPO is unset"

# Values from a file become git arguments / paths: refuse anything
# that could be read as an option or escape the temp tree.
case "$pin_rev" in
    -*|*..*|*[[:space:]]*|*[!A-Za-z0-9._/-]*) die "suspicious pin_rev: $pin_rev" ;;
esac
case "$branch" in
    -*|*..*|*[[:space:]]*|*[!A-Za-z0-9._/-]*|'') die "suspicious branch: $branch" ;;
esac
case "$upstream_repo" in
    -*|*[[:space:]]*) die "suspicious upstream repo: $upstream_repo" ;;
esac
case "$upstream_path" in
    /*|-*|..|../*|*/..|*/../*|*[[:space:]]*|'') die "suspicious upstream path: $upstream_path" ;;
esac

# Refuse to clobber uncommitted vendor edits on a local run. CI
# checkouts are clean; fixture roots may not be git repos at all.
if [ "$allow_dirty" != 1 ] && git -C "$repo_root" rev-parse --git-dir >/dev/null 2>&1; then
    dirty=$(git -C "$repo_root" status --porcelain -- vendor/herdr-shell 2>/dev/null)
    [ -z "$dirty" ] || die "vendor/herdr-shell has uncommitted changes; refusing to overwrite (HR_SYNC_ALLOW_DIRTY=1 to override)"
fi

report "# upstream sync: herdr-shell"
report ""
report "- generated: $(date -u '+%Y-%m-%dT%H:%M:%SZ') (UTC)"
report "- upstream repo: \`$upstream_repo\`"
report "- upstream branch: \`$branch\`"
report "- vendored path: \`$upstream_path\` -> \`vendor/herdr-shell\`"
report "- pin_rev (before): \`$pin_rev\`"
report ""

# --- fetch upstream tip + pin, shallow --------------------------
upstream_dir="$tmpdir/upstream"
mkdir -p "$upstream_dir" || die "cannot create temp upstream dir"
git init -q "$upstream_dir" || die "git init failed in temp dir"
git -C "$upstream_dir" remote add origin "$upstream_repo" \
    || die "git remote add failed for $upstream_repo"

git -C "$upstream_dir" fetch -q --depth=1 --no-tags origin "$branch" 2> "$tmpdir/fetch-tip.err" \
    || { report_block "$tmpdir/fetch-tip.err" 50; die "fetching upstream $branch failed from $upstream_repo"; }
tip_rev=$(git -C "$upstream_dir" rev-parse FETCH_HEAD) \
    || die "cannot resolve fetched upstream $branch"
report "- upstream $branch: \`$tip_rev\`"

pin_full=
if git -C "$upstream_dir" cat-file -e "$pin_rev^{commit}" 2>/dev/null; then
    pin_full=$(git -C "$upstream_dir" rev-parse "$pin_rev^{commit}")
elif git -C "$upstream_dir" fetch -q --depth=1 --no-tags origin "$pin_rev" 2> "$tmpdir/fetch-pin.err" \
    && git -C "$upstream_dir" cat-file -e "$pin_rev^{commit}" 2>/dev/null; then
    pin_full=$(git -C "$upstream_dir" rev-parse "$pin_rev^{commit}")
else
    report ""
    report "Note: shallow fetch of pin_rev \`$pin_rev\` failed; fetching full \`$branch\` history."
    git -C "$upstream_dir" fetch -q --no-tags origin "$branch" 2> "$tmpdir/fetch-full.err" \
        || { report_block "$tmpdir/fetch-full.err" 50; die "fetching upstream $branch history failed"; }
    git -C "$upstream_dir" cat-file -e "$pin_rev^{commit}" 2>/dev/null \
        || die "pin_rev $pin_rev not found in upstream $branch history"
    pin_full=$(git -C "$upstream_dir" rev-parse "$pin_rev^{commit}")
fi
report "- pin resolved: \`$pin_full\`"

if [ "$pin_full" = "$tip_rev" ]; then
    report ""
    report "## Verdict: no drift (exit 0)"
    report ""
    report "pin_rev is upstream \`$branch\` tip. Nothing to sync."
    echo "upstream-sync-apply: no drift (pin == $branch $tip_rev); report: $report_file"
    exit 0
fi

# --- path-filtered drift -----------------------------------------
relevant="$tmpdir/relevant.txt"
git -C "$upstream_dir" diff --name-only "$pin_full" "$tip_rev" -- \
    "$upstream_path" Cargo.toml Cargo.lock > "$relevant" \
    || die "git diff pin..$branch failed"

# Upstream workflow changes are never vendored/applied by the bot
# (it must not need workflow-file permission); surface them as a
# manual-path note in the report / PR body / drift issue.
wf_changes="$tmpdir/workflows.txt"
git -C "$upstream_dir" diff --name-only "$pin_full" "$tip_rev" -- \
    .github/workflows > "$wf_changes" 2>/dev/null || : > "$wf_changes"
if [ -s "$wf_changes" ]; then
    report ""
    report "## Manual path: upstream workflow changes"
    report ""
    report "Upstream changed workflow files since the pin. The sync automation never applies workflow files; a human decides whether hr's workflows follow:"
    report ""
    report_block "$wf_changes" 50
fi

if [ ! -s "$relevant" ]; then
    report ""
    report "## Verdict: no relevant drift (exit 0)"
    report ""
    report "Upstream \`$branch\` moved (\`$pin_full\` -> \`$tip_rev\`), but nothing under \`$upstream_path\`, \`Cargo.toml\`, or \`Cargo.lock\` changed. Pin not advanced."
    echo "upstream-sync-apply: no relevant drift ($pin_full -> $tip_rev); report: $report_file"
    exit 0
fi

relevant_count=$(wc -l < "$relevant" | tr -d ' ')
report ""
report "## Relevant upstream change"
report ""
report "$relevant_count file(s) changed under \`$upstream_path\`, \`Cargo.toml\`, or \`Cargo.lock\` between pin \`$pin_full\` and \`$branch\` \`$tip_rev\`:"
report ""
report_block "$relevant" 200
git -C "$upstream_dir" diff --stat "$pin_full" "$tip_rev" -- \
    "$upstream_path" Cargo.toml Cargo.lock > "$tmpdir/diffstat.txt" 2>/dev/null
[ -s "$tmpdir/diffstat.txt" ] && { report ""; report_block "$tmpdir/diffstat.txt" 200; }

# --- stage pristine upstream + apply patch stack -----------------
work_dir="$tmpdir/work"
stage_dir="$tmpdir/stage"
mkdir -p "$work_dir/vendor" "$stage_dir" || die "cannot create temp work dirs"
git -C "$upstream_dir" archive -o "$tmpdir/upstream.tar" "$tip_rev" -- "$upstream_path" \
    || die "git archive of $upstream_path at $tip_rev failed"
tar -xf "$tmpdir/upstream.tar" -C "$stage_dir" \
    || die "extracting pristine upstream $upstream_path failed"
if [ "$upstream_path" = . ]; then
    mv "$stage_dir" "$work_dir/vendor/herdr-shell" || die "staging pristine upstream failed"
else
    [ -d "$stage_dir/$upstream_path" ] || die "pristine upstream tree has no $upstream_path directory"
    mv "$stage_dir/$upstream_path" "$work_dir/vendor/herdr-shell" \
        || die "staging pristine upstream failed"
fi

report ""
report "## Patch stack"
report ""
broken=0
patch_count=0
if [ -d "$patch_dir" ]; then
    patch_dir_abs=$(CDPATH= cd -- "$patch_dir" && pwd) || patch_dir_abs=$patch_dir
    for patch in "$patch_dir_abs"/*.patch; do
        [ -e "$patch" ] || continue
        patch_count=$((patch_count + 1))
        patch_name=$(basename -- "$patch")
        if git -C "$work_dir" apply --check "$patch" > "$tmpdir/patch.log" 2>&1 \
            && git -C "$work_dir" apply "$patch" >> "$tmpdir/patch.log" 2>&1; then
            report "- OK \`$patch_name\` applies"
        else
            report "- BROKEN \`$patch_name\` does not apply:"
            report_block "$tmpdir/patch.log" 100
            broken=1
            report "- stopping here; later patches may depend on this one"
            break
        fi
    done
fi
[ "$patch_count" -eq 0 ] && report "- no patches found in \`$patch_dir\`"

if [ "$broken" -ne 0 ]; then
    report ""
    report "## Verdict: drift, broken (exit 3)"
    report ""
    report "Patch stack does not carry over to \`$tip_rev\`. Working tree untouched, pin not advanced. A human rebases \`patches/herdr-shell/\` and syncs manually."
    echo "upstream-sync-apply: drift BROKEN ($pin_full -> $tip_rev); report: $report_file"
    exit 3
fi

# --- install synced tree + advance pin (visible in PR diff) ------
# The patch stack recreates UPSTREAM.toml with the old pin values;
# advance pin_rev to the fetched tip. Other pin fields
# (latest_release_*, crate_version, quickjs/stdlib revs) are left
# for the human reviewer to confirm in the PR.
new_toml="$work_dir/vendor/herdr-shell/UPSTREAM.toml"
[ -f "$new_toml" ] || die "patched tree has no vendor/herdr-shell/UPSTREAM.toml; refusing to install"
sed "s/^[[:space:]]*pin_rev[[:space:]]*=.*/pin_rev = \"$tip_rev\"/" \
    "$new_toml" > "$tmpdir/UPSTREAM.toml" || die "updating pin_rev failed"
grep -q "^pin_rev = \"$tip_rev\"\$" "$tmpdir/UPSTREAM.toml" \
    || die "pin_rev line not found in patched UPSTREAM.toml; refusing to install"
cp "$tmpdir/UPSTREAM.toml" "$new_toml" || die "writing updated UPSTREAM.toml failed"

# Swap vendor tree last, after every check above passed.
rm -rf "$vendor_dir" || die "removing old vendor/herdr-shell failed"
mkdir -p "$(dirname -- "$vendor_dir")" || die "creating vendor parent dir failed"
cp -RP "$work_dir/vendor/herdr-shell" "$vendor_dir" \
    || die "installing synced vendor/herdr-shell failed (tree may be partial; restore from git)"

report ""
report "## Verdict: drift, clean, synced (exit 2)"
report ""
report "- pin_rev: \`$pin_full\` -> \`$tip_rev\` (in \`vendor/herdr-shell/UPSTREAM.toml\`; lands only when a human merges the sync PR)"
report "- \`vendor/herdr-shell/\` replaced with pristine \`$upstream_path\` at \`$tip_rev\` + patch stack ($patch_count patch(es))"
report "- confirm in review: \`latest_release_*\`, \`crate_version\`, \`quickjs_rev\`, \`stdlib_rev\` in UPSTREAM.toml still match upstream"
echo "upstream-sync-apply: synced $pin_full -> $tip_rev into vendor/herdr-shell; report: $report_file"
exit 2

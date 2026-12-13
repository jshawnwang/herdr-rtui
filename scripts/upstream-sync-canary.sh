#!/bin/sh
# upstream-sync-canary: notice when upstream herdr-shell moves,
# and whether our vendor patch stack still applies to it.
#
# refs #193. vendor/herdr-shell is a pinned, patched copy of
# upstream crates/herdr-shell; the pin lives in
# vendor/herdr-shell/UPSTREAM.toml (repo, path, pin_rev,
# latest_release_tag, crate_version, quickjs_rev, stdlib_rev).
# Patches in patches/herdr-shell/*.patch apply at the repo root
# to vendor/herdr-shell/... paths.
#
# What this does, and only this:
#   1. Read repo / path / pin_rev from UPSTREAM.toml.
#   2. Fetch upstream master shallow (depth 1) into a temp dir,
#      plus the pinned rev shallow. (If the server will not serve
#      the pinned rev by SHA, fall back to fetching the branch
#      history; the report says so.)
#   3. Path-filter the pin..master diff to the vendored crate
#      plus upstream Cargo.toml / Cargo.lock. Master moving
#      elsewhere is not drift for us: quiet success.
#   4. On relevant drift, copy the pristine upstream crate into
#      temp/vendor/herdr-shell (temp acts as a repo root), apply
#      patches/herdr-shell/*.patch there in name order, and --
#      only when asked via env flag -- run the forbidden-deps
#      guard and/or `cargo check` headless on the patched tree.
#   5. Write a Markdown report (arg, else $HR_REPORT_FILE, else
#      ./upstream-sync-report.md in the repo root).
#
# It never creates a branch, commit, PR, or issue, and never
# touches the working tree. A human does the actual sync PR;
# .github/workflows/upstream-sync.yml turns a drift report into
# one tracking issue. No fake sync PR.
#
# Usage: sh scripts/upstream-sync-canary.sh [report-file]
#
# Env overrides (all optional):
#   HR_REPO_ROOT          repo root (default: parent of scripts/)
#   HR_UPSTREAM_TOML      pin file (default:
#                         $HR_REPO_ROOT/vendor/herdr-shell/UPSTREAM.toml)
#   HR_UPSTREAM_REPO      upstream git URL/path (default: `repo`
#                         from UPSTREAM.toml)
#   HR_UPSTREAM_PATH      vendored path upstream (default: `path`
#                         from UPSTREAM.toml, else crates/herdr-shell)
#   HR_UPSTREAM_BRANCH    upstream branch (default: master)
#   HR_REPORT_FILE        report path if no argument is given
#   HR_PATCH_DIR          patch dir (default:
#                         $HR_REPO_ROOT/patches/herdr-shell)
#   HR_CANARY_RUN_GUARD=1 run scripts/check-forbidden-deps.sh on
#                         the patched temp vendor tree (default 0:
#                         patch-apply only, no cargo resolution)
#   HR_CANARY_RUN_CHECK=1 run cargo check --no-default-features
#                         --features $HR_VENDOR_FEATURES on the
#                         patched temp vendor tree (default 0:
#                         compiles QuickJS, needs network/toolchain)
#   HR_VENDOR_FEATURES    features for guard/check (default quickjs)
#   HR_CANARY_STAGE_SUPPORT=0
#                         do not stage repo support dirs into the
#                         temp repo root (default: stage
#                         $HR_CANARY_SUPPORT_PATHS when present in
#                         this repo, so relative path deps in the
#                         patched manifest resolve as they do here)
#   HR_CANARY_SUPPORT_PATHS
#                         space-separated repo-relative dirs
#                         (default: "vendor/gpui-kit crates/rquickjs-compat")
#   HR_CANARY_KEEP_TMP=1  keep the temp dir and print its path
#   CARGO                 cargo binary (default: cargo)
#
# Exit codes:
#   0  quiet / clean: pin == master, or master moved but nothing
#      relevant (vendored path, Cargo.toml, Cargo.lock) changed
#   2  drift, clean: relevant upstream change, and the patch
#      stack applies (plus guard/check pass when enabled)
#   3  drift, broken: relevant upstream change, but a patch does
#      not apply, or an enabled guard/check fails or cannot run
#   1  operational error: missing/unparseable pin file, clone or
#      fetch failure, unwritable report, bad configuration.
#      Not drift evidence either way; the report says what failed.
set -u

usage() {
    sed -n '2,76p' "$0" | sed 's/^# \{0,1\}//'
}

report_arg=
case "${1:-}" in
    -h|--help)
        usage
        exit 0
        ;;
    '')
        ;;
    -*)
        echo "upstream-sync-canary: unknown argument: $1" >&2
        echo "usage: sh scripts/upstream-sync-canary.sh [report-file]" >&2
        exit 1
        ;;
    *)
        report_arg=$1
        ;;
esac
if [ "$#" -gt 1 ]; then
    echo "upstream-sync-canary: too many arguments" >&2
    exit 1
fi

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd) || exit 1
repo_root=${HR_REPO_ROOT:-$(dirname -- "$script_dir")}
upstream_toml=${HR_UPSTREAM_TOML:-"$repo_root/vendor/herdr-shell/UPSTREAM.toml"}
patch_dir=${HR_PATCH_DIR:-"$repo_root/patches/herdr-shell"}
branch=${HR_UPSTREAM_BRANCH:-master}
run_guard=${HR_CANARY_RUN_GUARD:-0}
run_check=${HR_CANARY_RUN_CHECK:-0}
stage_support=${HR_CANARY_STAGE_SUPPORT:-1}
support_paths=${HR_CANARY_SUPPORT_PATHS:-"vendor/gpui-kit crates/rquickjs-compat"}
vendor_features=${HR_VENDOR_FEATURES:-quickjs}
keep_tmp=${HR_CANARY_KEEP_TMP:-0}
cargo_bin=${CARGO:-cargo}
report_file=${report_arg:-${HR_REPORT_FILE:-"$repo_root/upstream-sync-report.md"}}

for v in "$run_guard" "$run_check" "$stage_support" "$keep_tmp"; do
    case "$v" in
        0|1) ;;
        *)
            echo "upstream-sync-canary: HR_CANARY_RUN_GUARD/HR_CANARY_RUN_CHECK/HR_CANARY_STAGE_SUPPORT/HR_CANARY_KEEP_TMP must be 0 or 1" >&2
            exit 1
            ;;
    esac
done

# --- report plumbing -------------------------------------------
report_dir=$(dirname -- "$report_file")
mkdir -p "$report_dir" 2>/dev/null || {
    echo "upstream-sync-canary: cannot create report directory: $report_dir" >&2
    exit 1
}
: > "$report_file" 2>/dev/null || {
    echo "upstream-sync-canary: cannot write report file: $report_file" >&2
    exit 1
}
report() {
    printf '%s\n' "$*" >> "$report_file"
}
# report_block <file> [max-lines]: fenced, capped copy of a file.
report_block() {
    block_file=$1
    block_max=${2:-200}
    block_lines=$(wc -l < "$block_file" | tr -d ' ')
    report '```'
    head -n "$block_max" "$block_file" >> "$report_file"
    report '```'
    if [ "$block_lines" -gt "$block_max" ]; then
        report "($block_lines lines total, first $block_max shown)"
    fi
}

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/hr-upstream-sync-canary.XXXXXX") || exit 1
cleanup() {
    if [ "$keep_tmp" = 1 ]; then
        echo "upstream-sync-canary: kept temp dir: $tmpdir"
    else
        rm -rf "$tmpdir"
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

die() {
    # Operational error: report it, exit 1. Not drift evidence.
    report ""
    report "## Verdict: error (exit 1)"
    report ""
    report "$1"
    report ""
    report "This is an operational failure, not evidence of drift or of a clean sync."
    echo "upstream-sync-canary: error: $1" >&2
    echo "upstream-sync-canary: report: $report_file" >&2
    exit 1
}

command -v git >/dev/null 2>&1 || die "git not found on PATH"
# Same cargo fallback as scripts/verify-real.sh (rustup installs
# under ~/.cargo/bin, not always on PATH locally). Only the
# optional guard/check need cargo; a missing cargo there is
# reported as broken, not silently skipped.
if [ "$cargo_bin" = cargo ] && ! command -v cargo >/dev/null 2>&1 \
    && [ -x "$HOME/.cargo/bin/cargo" ]; then
    PATH="$HOME/.cargo/bin:$PATH"
    export PATH
fi

# --- read the pin ----------------------------------------------
[ -f "$upstream_toml" ] || die "pin file not found: $upstream_toml (vendor/herdr-shell/UPSTREAM.toml is created with the vendor import, refs #193)"

toml_get() {
    # toml_get <key>: first `key = "value"` (or 'value') in the pin
    # file. Deliberately a small subset of TOML: the pin file is
    # flat string keys by design; anything fancier is a bug there.
    value=$(sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*\"\\([^\"]*\\)\".*/\\1/p" "$upstream_toml" | head -n 1)
    if [ -z "$value" ]; then
        value=$(sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*'\\([^']*\\)'.*/\\1/p" "$upstream_toml" | head -n 1)
    fi
    printf '%s' "$value"
}

pin_rev=$(toml_get pin_rev)
upstream_repo=${HR_UPSTREAM_REPO:-$(toml_get repo)}
upstream_path=${HR_UPSTREAM_PATH:-$(toml_get path)}
[ -n "$upstream_path" ] || upstream_path=crates/herdr-shell
latest_release_tag=$(toml_get latest_release_tag)
crate_version=$(toml_get crate_version)
quickjs_rev=$(toml_get quickjs_rev)
stdlib_rev=$(toml_get stdlib_rev)

[ -n "$pin_rev" ] || die "no pin_rev in $upstream_toml"
[ -n "$upstream_repo" ] || die "no repo in $upstream_toml and HR_UPSTREAM_REPO is unset"

# Values from a file become git arguments: refuse anything that
# could be read as an option or escape the temp tree.
case "$pin_rev" in
    -*|*..*|*[[:space:]]*|*[!A-Za-z0-9._/-]*)
        die "suspicious pin_rev in $upstream_toml: $pin_rev" ;;
esac
case "$branch" in
    -*|*..*|*[[:space:]]*|*[!A-Za-z0-9._/-]*|'')
        die "suspicious HR_UPSTREAM_BRANCH: $branch" ;;
esac
case "$upstream_repo" in
    -*|*[[:space:]]*)
        die "suspicious upstream repo: $upstream_repo" ;;
esac
case "$upstream_path" in
    /*|-*|..|../*|*/..|*/../*|*[[:space:]]*|'')
        die "suspicious upstream path: $upstream_path" ;;
esac

report "# upstream sync canary: herdr-shell"
report ""
report "- generated: $(date -u '+%Y-%m-%dT%H:%M:%SZ') (UTC)"
report "- pin file: \`$upstream_toml\`"
report "- upstream repo: \`$upstream_repo\`"
report "- upstream branch: \`$branch\`"
report "- vendored path: \`$upstream_path\` -> \`vendor/herdr-shell\`"
report "- pin_rev: \`$pin_rev\`"
[ -n "$latest_release_tag" ] && report "- latest_release_tag: \`$latest_release_tag\`"
[ -n "$crate_version" ] && report "- crate_version: \`$crate_version\`"
[ -n "$quickjs_rev" ] && report "- quickjs_rev: \`$quickjs_rev\`"
[ -n "$stdlib_rev" ] && report "- stdlib_rev: \`$stdlib_rev\`"
report "- guard: $([ "$run_guard" = 1 ] && echo enabled || echo 'not run (HR_CANARY_RUN_GUARD=1 to enable)')"
report "- cargo check: $([ "$run_check" = 1 ] && echo enabled || echo 'not run (HR_CANARY_RUN_CHECK=1 to enable)')"
report ""

# --- fetch upstream master + pin, shallow -----------------------
upstream_dir="$tmpdir/upstream"
mkdir -p "$upstream_dir" || die "cannot create temp upstream dir"
git init -q "$upstream_dir" || die "git init failed in temp dir"
git -C "$upstream_dir" remote add origin "$upstream_repo" \
    || die "git remote add failed for $upstream_repo"

if ! git -C "$upstream_dir" fetch -q --depth=1 --no-tags origin "$branch" 2> "$tmpdir/fetch-master.err"; then
    report_block "$tmpdir/fetch-master.err" 50
    die "fetching upstream $branch (shallow) failed from $upstream_repo"
fi
master_rev=$(git -C "$upstream_dir" rev-parse FETCH_HEAD) \
    || die "cannot resolve fetched upstream $branch"
report "- upstream $branch: \`$master_rev\`"

pin_full=
if git -C "$upstream_dir" cat-file -e "$pin_rev^{commit}" 2>/dev/null; then
    pin_full=$(git -C "$upstream_dir" rev-parse "$pin_rev^{commit}")
else
    # Pin is not the branch tip: fetch just that rev, shallow.
    if git -C "$upstream_dir" fetch -q --depth=1 --no-tags origin "$pin_rev" 2> "$tmpdir/fetch-pin.err" \
        && git -C "$upstream_dir" cat-file -e "$pin_rev^{commit}" 2>/dev/null; then
        pin_full=$(git -C "$upstream_dir" rev-parse "$pin_rev^{commit}")
    else
        # Some servers refuse arbitrary-SHA fetches, and a short
        # pin_rev cannot be fetched by name at all. Fall back to
        # the branch history and say so in the report.
        report ""
        report "Note: shallow fetch of pin_rev \`$pin_rev\` failed; falling back to fetching the full \`$branch\` history."
        if ! git -C "$upstream_dir" fetch -q --no-tags origin "$branch" 2> "$tmpdir/fetch-full.err"; then
            report_block "$tmpdir/fetch-full.err" 50
            die "fetching upstream $branch history failed (pin_rev $pin_rev not fetchable shallow)"
        fi
        if git -C "$upstream_dir" cat-file -e "$pin_rev^{commit}" 2>/dev/null; then
            pin_full=$(git -C "$upstream_dir" rev-parse "$pin_rev^{commit}")
        else
            die "pin_rev $pin_rev not found in upstream $branch history"
        fi
    fi
fi
report "- pin resolved: \`$pin_full\`"

if [ "$pin_full" = "$master_rev" ]; then
    report ""
    report "## Verdict: no drift (exit 0)"
    report ""
    report "pin_rev is upstream \`$branch\` tip. Nothing to sync."
    echo "upstream-sync-canary: no drift (pin == $branch $master_rev); report: $report_file"
    exit 0
fi

# --- path-filtered drift ----------------------------------------
relevant="$tmpdir/relevant.txt"
git -C "$upstream_dir" diff --name-only "$pin_full" "$master_rev" -- \
    "$upstream_path" Cargo.toml Cargo.lock > "$relevant" \
    || die "git diff pin..$branch failed"

if [ ! -s "$relevant" ]; then
    report ""
    report "## Verdict: no relevant drift (exit 0)"
    report ""
    report "Upstream \`$branch\` moved (\`$pin_full\` -> \`$master_rev\`), but nothing under \`$upstream_path\`, \`Cargo.toml\`, or \`Cargo.lock\` changed. Nothing to sync."
    echo "upstream-sync-canary: no relevant drift ($pin_full -> $master_rev); report: $report_file"
    exit 0
fi

relevant_count=$(wc -l < "$relevant" | tr -d ' ')
report ""
report "## Relevant upstream change"
report ""
report "$relevant_count file(s) changed under \`$upstream_path\`, \`Cargo.toml\`, or \`Cargo.lock\` between pin \`$pin_full\` and \`$branch\` \`$master_rev\`:"
report ""
report_block "$relevant" 200
git -C "$upstream_dir" diff --stat "$pin_full" "$master_rev" -- \
    "$upstream_path" Cargo.toml Cargo.lock > "$tmpdir/diffstat.txt" 2>/dev/null
if [ -s "$tmpdir/diffstat.txt" ]; then
    report ""
    report_block "$tmpdir/diffstat.txt" 200
fi

# --- stage pristine upstream + apply patch stack ----------------
work_dir="$tmpdir/work"
stage_dir="$tmpdir/stage"
mkdir -p "$work_dir/vendor" "$stage_dir" || die "cannot create temp work dirs"
git -C "$upstream_dir" archive -o "$tmpdir/upstream.tar" "$master_rev" -- "$upstream_path" \
    || die "git archive of $upstream_path at $master_rev failed"
tar -xf "$tmpdir/upstream.tar" -C "$stage_dir" \
    || die "extracting pristine upstream $upstream_path failed"
if [ "$upstream_path" = . ]; then
    mv "$stage_dir" "$work_dir/vendor/herdr-shell" || die "staging pristine upstream failed"
else
    [ -d "$stage_dir/$upstream_path" ] \
        || die "pristine upstream tree has no $upstream_path directory"
    mv "$stage_dir/$upstream_path" "$work_dir/vendor/herdr-shell" \
        || die "staging pristine upstream failed"
fi
report ""
report "## Patch stack"
report ""
report "Pristine \`$upstream_path\` at \`$master_rev\` staged as \`vendor/herdr-shell\` in a temp repo root."

if [ "$stage_support" = 1 ]; then
    for support in $support_paths; do
        case "$support" in
            /*|-*|..|../*|*/..|*/../*) continue ;;
        esac
        if [ -e "$repo_root/$support" ] && [ ! -e "$work_dir/$support" ]; then
            mkdir -p "$work_dir/$(dirname -- "$support")" || continue
            if cp -RP "$repo_root/$support" "$work_dir/$support"; then
                report "- staged repo support dir \`$support\` (relative path deps resolve as in this repo)"
            else
                report "- WARNING: could not stage repo support dir \`$support\`"
            fi
        fi
    done
fi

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
            report "- stopping patch application here; later patches may depend on this one"
            break
        fi
    done
fi
if [ "$patch_count" -eq 0 ]; then
    report "- no patches found in \`$patch_dir\` (pristine upstream needs no local patch, or the stack is missing)"
fi

# --- optional guard / check on the patched tree -----------------
if [ "$run_guard" = 1 ]; then
    report ""
    report "## Forbidden-deps guard"
    report ""
    guard_script="$repo_root/scripts/check-forbidden-deps.sh"
    if [ ! -f "$guard_script" ]; then
        report "BROKEN: guard requested but $guard_script not found; drift cannot be certified clean."
        broken=1
    elif HR_SKIP_ROOT=1 \
        HR_VENDOR_MANIFEST="$work_dir/vendor/herdr-shell/Cargo.toml" \
        HR_VENDOR_PACKAGE=none \
        HR_REPO_ROOT="$work_dir" \
        HR_VENDOR_FEATURES="$vendor_features" \
        sh "$guard_script" > "$tmpdir/guard.log" 2>&1; then
        report "OK: no forbidden deps in patched headless vendor graph."
        report_block "$tmpdir/guard.log" 100
    else
        report "BROKEN: forbidden-deps guard failed on patched headless vendor graph:"
        report_block "$tmpdir/guard.log" 100
        broken=1
    fi
fi

if [ "$run_check" = 1 ]; then
    report ""
    report "## cargo check (headless)"
    report ""
    set -- "$cargo_bin" check \
        --manifest-path "$work_dir/vendor/herdr-shell/Cargo.toml" \
        --no-default-features
    if [ -n "$vendor_features" ] && [ "$vendor_features" != none ]; then
        set -- "$@" --features "$vendor_features"
    fi
    report "Command: \`$*\` (CARGO_TARGET_DIR in temp)"
    if CARGO_TARGET_DIR="$tmpdir/cargo-target" "$@" > "$tmpdir/check.log" 2>&1; then
        report ""
        report "OK: patched vendor tree checks headless."
        tail -n 30 "$tmpdir/check.log" > "$tmpdir/check-tail.log"
        report_block "$tmpdir/check-tail.log" 30
    else
        report ""
        report "BROKEN: cargo check failed on patched vendor tree (last 100 lines):"
        tail -n 100 "$tmpdir/check.log" > "$tmpdir/check-tail.log"
        report_block "$tmpdir/check-tail.log" 100
        broken=1
    fi
fi

# --- verdict ------------------------------------------------------
report ""
if [ "$broken" -ne 0 ]; then
    report "## Verdict: drift, broken (exit 3)"
    report ""
    report "Upstream \`$upstream_path\` changed since pin \`$pin_full\` and the current patch stack / checks do not carry over to \`$master_rev\`. A human sync PR needs to rebase \`patches/herdr-shell/\`, update \`vendor/herdr-shell/\` and \`UPSTREAM.toml\` (pin_rev and friends), and re-run the guard."
    echo "upstream-sync-canary: drift BROKEN ($pin_full -> $master_rev); report: $report_file"
    exit 3
fi
report "## Verdict: drift, clean (exit 2)"
report ""
report "Upstream \`$upstream_path\` changed since pin \`$pin_full\`; the patch stack applies cleanly to \`$master_rev\`$([ "$run_guard" = 1 ] || [ "$run_check" = 1 ] && echo ' and enabled guard/check pass'). A human sync PR can update \`vendor/herdr-shell/\` and \`UPSTREAM.toml\` (pin_rev and friends). This canary created no branch, commit, or PR."
echo "upstream-sync-canary: drift clean ($pin_full -> $master_rev); report: $report_file"
exit 2

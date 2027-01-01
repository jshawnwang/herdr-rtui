#!/bin/sh
# check-forbidden-deps: fail if the actual cargo dependency graph
# pulls in a GUI / GPU / windowing stack.
#
# hr is terminal-only and headless by design (see the workspace
# Cargo.toml note). Vendoring herdr-shell (refs #193) must not
# smuggle GPUI & friends back in through an optional feature, a
# build dependency, a dev dependency, or a platform-specific
# dependency for an OS this machine is not running. So this checks
# the resolved graph `cargo tree` reports -- not Cargo.toml text,
# which can name a crate that is never resolved, and can hide one
# that arrives transitively.
#
# Checked, by default:
#   1. root workspace   Cargo.toml (thin TUI members, default
#                       features; the vendored DeskDive desktop
#                       crate, refs #811, is the one allowed
#                       desktop stack and is excluded)
#   2. vendored shell   vendor/herdr-shell/Cargo.toml, headless:
#                       --no-default-features --features quickjs
# Both with --edges normal,build,dev and --target all, so a
# forbidden crate cannot hide behind a cfg for another platform.
#
# Forbidden crate-name prefixes (matched on the resolved package
# name, i.e. the `package = "..."` name when renamed):
#   gpui*  wgpu*  wayland*  x11*  font-kit*  zed-font-kit*
#   cranelift*
# That covers gpui-pre / gpui-pre-platform / gpui-base / gpui-fps,
# wgpu-core & co, wayland-client & co, x11rb / x11-dl & co, and
# the cranelift JIT stack behind a `jit` feature.
#
# Usage: sh scripts/check-forbidden-deps.sh [--help]
#
# Env overrides (all optional):
#   HR_REPO_ROOT        repo root (default: parent of scripts/)
#   HR_ROOT_MANIFEST    root manifest   (default: $HR_REPO_ROOT/Cargo.toml)
#   HR_VENDOR_MANIFEST  vendor manifest (default:
#                       $HR_REPO_ROOT/vendor/herdr-shell/Cargo.toml)
#   HR_SKIP_ROOT=1      skip the root workspace check
#   HR_SKIP_VENDOR=1    skip the vendored herdr-shell check
#   HR_VENDOR_FEATURES  vendor features (default: quickjs;
#                       "none" for no --features at all)
#   HR_ROOT_FEATURES    extra root features (default: none, i.e.
#                       workspace default features only)
#   HR_TREE_TARGET      cargo tree --target value (default: all;
#                       "none" to omit, i.e. host target only)
#   HR_CHECK_LOCKED=1   pass --locked (only sensible when every
#                       checked manifest has an up-to-date lockfile;
#                       the excluded vendor crate may not)
#   CARGO               cargo binary (default: cargo)
#
# Exit codes: 0 = no forbidden crate in any checked graph,
#             1 = forbidden crate found, a manifest is missing,
#                 or `cargo tree` itself failed (no evidence is
#                 not a pass),
#             2 = usage / configuration error.
set -u

usage() {
    sed -n '2,53p' "$0" | sed 's/^# \{0,1\}//'
}

case "${1:-}" in
    -h|--help)
        usage
        exit 0
        ;;
    '')
        ;;
    *)
        echo "check-forbidden-deps: unknown argument: $1" >&2
        echo "usage: sh scripts/check-forbidden-deps.sh [--help]" >&2
        exit 2
        ;;
esac
if [ "$#" -gt 1 ]; then
    echo "check-forbidden-deps: too many arguments" >&2
    exit 2
fi

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd) || exit 2
repo_root=${HR_REPO_ROOT:-$(dirname -- "$script_dir")}
root_manifest=${HR_ROOT_MANIFEST:-"$repo_root/Cargo.toml"}
vendor_manifest=${HR_VENDOR_MANIFEST:-"$repo_root/vendor/herdr-shell/Cargo.toml"}
cargo_bin=${CARGO:-cargo}
tree_target=${HR_TREE_TARGET:-all}
vendor_features=${HR_VENDOR_FEATURES:-quickjs}
# Default vendor graph = proof crate in root workspace (locked,
# no vendor Cargo.lock generation). HR_VENDOR_PACKAGE=none checks
# the standalone vendor manifest instead (sync canary temp tree).
vendor_package=${HR_VENDOR_PACKAGE:-herdr-shell-headless}
root_features=${HR_ROOT_FEATURES:-}
skip_root=${HR_SKIP_ROOT:-0}
skip_vendor=${HR_SKIP_VENDOR:-0}
check_locked=${HR_CHECK_LOCKED:-0}

for v in "$skip_root" "$skip_vendor" "$check_locked"; do
    case "$v" in
        0|1) ;;
        *)
            echo "check-forbidden-deps: HR_SKIP_ROOT/HR_SKIP_VENDOR/HR_CHECK_LOCKED must be 0 or 1" >&2
            exit 2
            ;;
    esac
done
if [ "$skip_root" = 1 ] && [ "$skip_vendor" = 1 ]; then
    echo "check-forbidden-deps: both checks skipped; nothing checked is not a pass" >&2
    exit 2
fi
# Same fallback as scripts/verify-real.sh: rustup installs cargo
# under ~/.cargo/bin, which is not always on PATH locally.
if [ "$cargo_bin" = cargo ] && ! command -v cargo >/dev/null 2>&1 \
    && [ -x "$HOME/.cargo/bin/cargo" ]; then
    PATH="$HOME/.cargo/bin:$PATH"
    export PATH
fi
command -v "$cargo_bin" >/dev/null 2>&1 || {
    echo "check-forbidden-deps: cargo not found: $cargo_bin" >&2
    exit 2
}
# Keep `cargo tree` output plain even on a TTY / in CI logs.
CARGO_TERM_COLOR=never
export CARGO_TERM_COLOR

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/hr-check-forbidden-deps.XXXXXX") || exit 2
trap 'rm -rf "$tmpdir"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

fail=0
checked=0

is_forbidden() {
    case "$1" in
        gpui*|wgpu*|wayland*|x11*|font-kit|font-kit-*|zed-font-kit|zed-font-kit-*|cranelift*)
            return 0
            ;;
        *)
            return 1
            ;;
    esac
}

# check_one <label> <manifest> <root|vendor>
check_one() {
    label=$1
    manifest=$2
    kind=$3
    out="$tmpdir/$label.tree"
    err="$tmpdir/$label.err"
    offenders="$tmpdir/$label.offenders"
    : > "$offenders"

    if [ ! -f "$manifest" ]; then
        echo "FAIL $label: manifest not found: $manifest"
        echo "     (set HR_ROOT_MANIFEST/HR_VENDOR_MANIFEST, or HR_SKIP_ROOT=1/HR_SKIP_VENDOR=1 to skip explicitly)"
        fail=1
        return
    fi
    checked=$((checked + 1))

    # Build the command in "$@" so paths with spaces survive and
    # the echoed command is the command actually run.
    set -- "$cargo_bin" tree \
        --manifest-path "$manifest" \
        --edges normal,build,dev \
        --prefix none \
        --format '{p}'
    if [ "$tree_target" != none ]; then
        set -- "$@" --target "$tree_target"
    fi
    if [ "$check_locked" = 1 ]; then
        set -- "$@" --locked
    fi
    if [ "$kind" = root ]; then
        set -- "$@" --workspace
        # Vendored DeskDive (refs #811) is the desktop base and
        # legitimately carries x11rb/wayland; the guard protects
        # the thin TUI graph, so exclude that one package.
        if [ -f "$repo_root/crates/vendor/deskdive/Cargo.toml" ]; then
            set -- "$@" --exclude deskdive
        fi
        if [ -n "$root_features" ]; then
            set -- "$@" --features "$root_features"
        fi
    else
        if [ "$vendor_package" != none ]; then
            set -- "$cargo_bin" tree \
                --manifest-path "$repo_root/Cargo.toml" \
                --edges normal,build,dev \
                --prefix none \
                --format '{p}' \
                -p "$vendor_package"
            if [ "$tree_target" != none ]; then
                set -- "$@" --target "$tree_target"
            fi
            if [ "$check_locked" = 1 ]; then
                set -- "$@" --locked
            fi
        fi
        set -- "$@" --no-default-features
        if [ -n "$vendor_features" ] && [ "$vendor_features" != none ]; then
            set -- "$@" --features "$vendor_features"
        fi
    fi

    echo "+ $*"
    if ! "$@" > "$out" 2> "$err"; then
        echo "FAIL $label: cargo tree failed for $manifest; no graph, no pass"
        sed 's/^/     /' "$err"
        fail=1
        return
    fi
    if [ -s "$err" ]; then
        echo "note $label: cargo tree wrote to stderr:"
        sed 's/^/     /' "$err"
    fi
    if [ ! -s "$out" ]; then
        echo "FAIL $label: cargo tree produced no output for $manifest"
        fail=1
        return
    fi

    # '{p}' lines look like:  name vX.Y.Z (source-or-path)
    # The package name is the first field. Deduped subtrees still
    # print their root line, so presence is never hidden.
    lines=0
    while IFS= read -r line || [ -n "$line" ]; do
        [ -n "$line" ] || continue
        lines=$((lines + 1))
        name=${line%% *}
        case "$name" in
            ''|*[!A-Za-z0-9_-]*)
                echo "FAIL $label: unparseable cargo tree line: $line"
                fail=1
                continue
                ;;
        esac
        if is_forbidden "$name"; then
            printf '%s\n' "$line" >> "$offenders"
        fi
    done < "$out"

    unique=$(awk '{print $1}' "$out" | sort -u | wc -l)
    unique=$(printf '%s' "$unique" | tr -d ' ')
    if [ -s "$offenders" ]; then
        echo "FAIL $label: forbidden crate(s) in graph of $manifest:"
        sort -u "$offenders" | sed 's/^/     /'
        fail=1
    else
        echo "OK $label: $manifest"
        echo "   $lines package line(s), $unique unique crate(s), 0 forbidden"
        echo "   (forbidden: gpui* wgpu* wayland* x11* font-kit* zed-font-kit* cranelift*)"
    fi
}

if [ "$skip_root" != 1 ]; then
    check_one root "$root_manifest" root
fi
if [ "$skip_vendor" != 1 ]; then
    check_one vendor "$vendor_manifest" vendor
fi

if [ "$checked" -eq 0 ]; then
    echo "check-forbidden-deps: FAIL (nothing was checked)"
    exit 1
fi
if [ "$fail" -ne 0 ]; then
    echo "check-forbidden-deps: FAIL"
    exit 1
fi
echo "check-forbidden-deps: OK ($checked graph(s) checked, no forbidden deps)"
exit 0

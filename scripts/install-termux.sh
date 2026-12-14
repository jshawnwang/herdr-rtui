#!/data/data/com.termux/files/usr/bin/sh
# Install herdr-rtui inside Termux (Android arm64), building natively
# with Termux's own rust + clang. This is the reliable path if the
# prebuilt aarch64-linux-android release archive does not run on
# your device, or if you want to build from a checkout you have.
#
# Usage:
#   sh scripts/install-termux.sh [--no-default-features]
#   HERDR_RTUI_DIR=~/herdr-rtui sh install-termux.sh
#
# --no-default-features builds the compiler-free JSON-mod subset
# (no QuickJS); the default build needs clang for QuickJS C code.
set -eu

case "${PREFIX:-}" in
  *com.termux*) ;;
  *)
    echo "warning: \$PREFIX does not look like Termux ($PREFIX)" >&2
    echo "continuing anyway; set PREFIX to your Termux prefix if this is wrong" >&2
    ;;
esac
PREFIX="${PREFIX:-/data/data/com.termux/files/usr}"
export TMPDIR="${TMPDIR:-$PREFIX/tmp}"
mkdir -p "$TMPDIR"

FEATURES=""
if [ "${1:-}" = "--no-default-features" ]; then
  FEATURES="--no-default-features"
fi

# Toolchain: rust + clang (QuickJS) + git (clone/update).
missing=""
command -v cargo >/dev/null 2>&1 || missing="$missing rust"
if [ -z "$FEATURES" ]; then
  command -v clang >/dev/null 2>&1 || missing="$missing clang"
fi
command -v git >/dev/null 2>&1 || missing="$missing git"
if [ -n "$missing" ]; then
  echo "installing Termux packages:$missing"
  # shellcheck disable=SC2086
  pkg install -y $missing
fi

# Source: use HERDR_RTUI_DIR, else a checkout next to this script,
# else clone into ~/herdr-rtui.
SCRIPT_DIR="$(cd "$(dirname "$0")" 2>/dev/null && pwd || echo .)"
if [ -n "${HERDR_RTUI_DIR:-}" ]; then
  SRC="$HERDR_RTUI_DIR"
elif [ -f "$SCRIPT_DIR/../Cargo.toml" ]; then
  SRC="$(cd "$SCRIPT_DIR/.." && pwd)"
else
  SRC="$HOME/herdr-rtui"
  if [ -d "$SRC/.git" ]; then
    git -C "$SRC" pull --ff-only
  else
    git clone https://github.com/jshawnwang/herdr-rtui "$SRC"
  fi
fi

echo "building in $SRC (features: ${FEATURES:-default/quickjs})"
cd "$SRC"
# shellcheck disable=SC2086
cargo build --release --workspace $FEATURES

mkdir -p "$PREFIX/bin"
cp target/release/herdr-rtui "$PREFIX/bin/herdr-rtui"
cp target/release/convert-mod "$PREFIX/bin/convert-mod"
chmod +x "$PREFIX/bin/herdr-rtui" "$PREFIX/bin/convert-mod"

# Mods + small-screen config, only if not already present.
mkdir -p "$HOME/.config/herdr-rtui"
if [ ! -d "$HOME/.config/herdr-rtui/mods" ]; then
  cp -r mods "$HOME/.config/herdr-rtui/mods"
fi
if [ ! -f "$HOME/.config/herdr-rtui/settings.json" ]; then
  cat > "$HOME/.config/herdr-rtui/settings.json" <<'JSON'
{
  "sidebar_width": 18,
  "border_style": "rounded"
}
JSON
  echo "wrote small-screen settings.json (sidebar_width 18; try \"border_style\": \"none\" for more room)"
fi

"$PREFIX/bin/herdr-rtui" --version
"$PREFIX/bin/herdr-rtui" --check --demo >/dev/null && echo "demo check ok"
echo "installed: $PREFIX/bin/herdr-rtui"
echo "run: herdr-rtui --demo    # or herdr-rtui once hc is reachable"

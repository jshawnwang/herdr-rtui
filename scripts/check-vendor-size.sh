#!/bin/sh
# Build the headless vendor proof binary, strip a copy, report size,
# and fail over budget (refs #193). Budget: HR_VENDOR_SIZE_BUDGET bytes.
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
budget="${HR_VENDOR_SIZE_BUDGET:-16777216}"
target="${HR_VENDOR_TARGET:-}"
if [ -n "$target" ]; then
  cargo build --locked --release -p herdr-shell-headless --target "$target"
  bin="target/$target/release/herdr-shell-headless"
else
  cargo build --locked --release -p herdr-shell-headless
  bin="target/release/herdr-shell-headless"
fi
[ -f "$bin.exe" ] && bin="$bin.exe"
tmp="$(mktemp)"
cp "$bin" "$tmp"
strip "$tmp" 2>/dev/null || true
size="$(wc -c < "$tmp" | tr -d ' ')"
rm -f "$tmp"
echo "vendor headless proof stripped size: $size bytes (budget $budget)"
if [ "$size" -gt "$budget" ]; then
  echo "FAIL: vendor headless proof over size budget" >&2
  exit 1
fi
echo "vendor size budget OK"

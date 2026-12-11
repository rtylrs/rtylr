#!/usr/bin/env bash
# Renders one route of a debug build in preview mode (synthetic owner, no
# session) on a private X display and saves a screenshot.
# Usage: scripts/screenshot.sh <route> <out.png> [en|fr|ar]
# Needs: a debug build (`cargo build -p rtylr-desktop`), Xvfb, ImageMagick
# `import`, and a Vulkan driver (VK_ICD_FILENAMES for software rendering).
set -euo pipefail
route="$1"; out="$2"; lang="${3:-en}"
bin="${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR to the desktop build dir}/debug/rtylr"
import_bin="${IMPORT_BIN:-$(command -v import || echo "$HOME/.local/gpui-env/im/bin/import")}"
work="$(mktemp -d)"
display=":$((200 + RANDOM % 600))"
Xvfb "$display" -screen 0 1360x860x24 -nolisten tcp >"$work/xvfb.log" 2>&1 &
xvfb=$!
cleanup() {
  kill "${app:-}" "$xvfb" 2>/dev/null || true
  wait 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
sleep 1
DISPLAY="$display" XDG_CONFIG_HOME="$work" RTYLR_PREVIEW=1 RTYLR_ROUTE="$route" \
  RTYLR_LANG="$lang" RUST_LOG=error timeout 30 "$bin" >"$work/app.log" 2>&1 &
app=$!
sleep "${SCREENSHOT_DELAY:-8}"
"$import_bin" -display "$display" -window root "$out"
grep -iE 'panicked|error' "$work/app.log" | grep -viE 'xinput|failed to load font' || true

#!/usr/bin/env bash
set -euo pipefail
PREFIX="${PREFIX:-$HOME/.local}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
"$PREFIX/bin/asanad" service uninstall 2>/dev/null || true
pkill -u "$(id -u)" -x asana-ui 2>/dev/null || true
pkill -u "$(id -u)" -f '(^|/)asanad[[:space:]]+serve([[:space:]]|$)' 2>/dev/null || true
rm -f "$PREFIX/bin/asanad" "$PREFIX/bin/asana-ui" \
      "$DATA_DIR/applications/asana-ui.desktop" \
      "$DATA_DIR/icons/hicolor/scalable/apps/asana-ui.svg"
command -v update-desktop-database >/dev/null && update-desktop-database "$DATA_DIR/applications" 2>/dev/null || true
echo "removed"

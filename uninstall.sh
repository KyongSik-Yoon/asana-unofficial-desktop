#!/usr/bin/env bash
set -euo pipefail
PREFIX="${PREFIX:-$HOME/.local}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
"$PREFIX/bin/asanad" service uninstall 2>/dev/null || true
pkill -x asana-ui 2>/dev/null || true
pkill -f "asanad serve" 2>/dev/null || true
rm -f "$PREFIX/bin/asanad" "$PREFIX/bin/asana-ui" \
      "$DATA_DIR/applications/asana-ui.desktop" \
      "$DATA_DIR/icons/hicolor/scalable/apps/asana-ui.svg"
echo "removed"

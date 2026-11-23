#!/usr/bin/env bash
# asanad(Go) + asana-ui(Rust) 를 빌드해 ~/.local 에 설치한다.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
WITH_SERVICE=0
[[ "${1:-}" == "--with-service" ]] && WITH_SERVICE=1

echo "[1/3] asanad (Go)"
(cd "$ROOT_DIR" && go build -trimpath -ldflags "-s -w" -o "$ROOT_DIR/asanad" ./cmd/asanad)
echo "[2/3] asana-ui (Rust, release)"
(cd "$ROOT_DIR/ui" && cargo build --release)

echo "[3/3] install → $BIN_DIR"
install -Dm755 "$ROOT_DIR/asanad" "$BIN_DIR/asanad"
install -Dm755 "$ROOT_DIR/ui/target/release/asana-ui" "$BIN_DIR/asana-ui"
install -Dm644 "$ROOT_DIR/assets/asana-ui.desktop" "$DATA_DIR/applications/asana-ui.desktop"
install -Dm644 "$ROOT_DIR/assets/asana-ui.svg" "$DATA_DIR/icons/hicolor/scalable/apps/asana-ui.svg"
command -v update-desktop-database >/dev/null && update-desktop-database "$DATA_DIR/applications" || true

if [[ $WITH_SERVICE -eq 1 ]]; then
  "$BIN_DIR/asanad" service install
fi
"$BIN_DIR/asanad" doctor || true
echo "done. 실행: asana-ui (데몬이 없으면 UI 가 asanad serve 를 띄운다)"

#!/usr/bin/env bash
# asanad(Go) + asana-ui(Rust) 를 빌드해 ~/.local 에 설치한다.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
WITH_SERVICE=0
[[ "${1:-}" == "--with-service" ]] && WITH_SERVICE=1

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "[1/3] asanad (Go)"
(cd "$ROOT_DIR" && go build -trimpath -ldflags "-s -w" -o "$TMP_DIR/asanad" ./cmd/asanad)
echo "[2/3] asana-ui (Rust, release)"
(cd "$ROOT_DIR/ui" && cargo build --release)

echo "[3/3] install → $BIN_DIR"
install -Dm755 "$TMP_DIR/asanad" "$BIN_DIR/asanad"
install -Dm755 "$ROOT_DIR/ui/target/release/asana-ui" "$BIN_DIR/asana-ui"
sed "s|^Exec=.*|Exec=$BIN_DIR/asana-ui %U|" "$ROOT_DIR/assets/asana-ui.desktop" > "$TMP_DIR/asana-ui.desktop"
install -Dm644 "$TMP_DIR/asana-ui.desktop" "$DATA_DIR/applications/asana-ui.desktop"
install -Dm644 "$ROOT_DIR/assets/asana-ui.svg" "$DATA_DIR/icons/hicolor/scalable/apps/asana-ui.svg"
install -Dm644 "$ROOT_DIR/extensions/chromium/manifest.json" "$DATA_DIR/asana-unofficial/chromium-extension/manifest.json"
install -Dm644 "$ROOT_DIR/extensions/chromium/background.js" "$DATA_DIR/asana-unofficial/chromium-extension/background.js"
command -v update-desktop-database >/dev/null && update-desktop-database "$DATA_DIR/applications" || true
command -v xdg-mime >/dev/null && xdg-mime default asana-ui.desktop x-scheme-handler/asana || true

if [[ $WITH_SERVICE -eq 1 ]]; then
  "$BIN_DIR/asanad" service install
elif command -v systemctl >/dev/null && systemctl --user is-active --quiet asanad.service 2>/dev/null; then
  systemctl --user restart asanad.service
  echo "기존 asanad.service 를 새 바이너리로 재시작했습니다."
elif pgrep -u "$(id -u)" -f '(^|/)asanad[[:space:]]+serve([[:space:]]|$)' >/dev/null 2>&1; then
  echo "안내: 기존 asanad serve 프로세스가 실행 중입니다. 새 바이너리를 적용하려면 기존 프로세스를 종료(pkill -u \"\$(id -u)\" -f '(^|/)asanad[[:space:]]+serve([[:space:]]|\$)')한 뒤 다시 실행하세요."
fi
"$BIN_DIR/asanad" doctor || true
echo "done. 실행: asana-ui (데몬이 없으면 UI 가 asanad serve 를 띄운다)"

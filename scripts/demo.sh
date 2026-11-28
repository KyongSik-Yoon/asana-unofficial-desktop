#!/bin/sh
# 데모: Asana 계정 없이 가상의 워크스페이스("Acme Inc.")로 앱을 띄운다. 아무것도 바깥으로 보내지 않는다.
# 실제 데몬·설정과 섞이지 않게 소켓과 설정 폴더를 임시로 쓴다. 사용: sh scripts/demo.sh
set -e
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
daemon=
cleanup() {
  if [ -n "$daemon" ]; then
    kill "$daemon" 2>/dev/null || true
    wait "$daemon" 2>/dev/null || true
  fi
  rm -rf "$tmp"
}
trap cleanup EXIT INT TERM
real_config=${XDG_CONFIG_HOME:-$HOME/.config}
export ASANA_DESKTOP_SOCKET="$tmp/demo.sock" XDG_CONFIG_HOME="$tmp/config" ASANA_UI_NO_SPAWN=1
mkdir -p "$XDG_CONFIG_HOME"
# 글꼴 설정은 그대로(설정 폴더를 바꾸면 fontconfig 도 그 아래를 본다)
[ -d "$real_config/fontconfig" ] && ln -s "$real_config/fontconfig" "$XDG_CONFIG_HOME/fontconfig"
asanad=${ASANAD:-$root/asanad}
[ -x "$asanad" ] || (cd "$root" && go build -o "$asanad" ./cmd/asanad)
ui=${ASANA_UI:-$root/ui/target/release/asana-ui}
[ -x "$ui" ] || (cd "$root/ui" && cargo build --release)
"$asanad" demo &
daemon=$!
for _ in $(seq 1 50); do
  if [ -S "$ASANA_DESKTOP_SOCKET" ]; then
    break
  fi
  if ! kill -0 "$daemon" 2>/dev/null; then
    echo "demo.sh: asanad demo 가 소켓 생성 전에 종료되었습니다" >&2
    exit 1
  fi
  sleep 0.1
done
if [ ! -S "$ASANA_DESKTOP_SOCKET" ]; then
  echo "demo.sh: asanad demo 소켓($ASANA_DESKTOP_SOCKET) 대기 시간 초과" >&2
  exit 1
fi
"$ui" "$@"

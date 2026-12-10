#!/bin/sh
# 사용: sh scripts/verify/scenario.sh <시나리오|view> <출력 디렉터리> [단계 중 함께 돌릴 명령]
# 헤드리스 출력 ASANATEST 를 (없으면) 만들고 배율 1로 맞춘 뒤, asana-ui 를 그 작업 공간에서 돌려 단계마다 grim 으로 찍는다.
# 끝나도 출력은 남겨 둔다 — 다 쓰면 `hyprctl output remove ASANATEST`.
# 창은 여기서 띄운 프로세스의 PID 로만 고른다. class 로 고르면 사용자가 쓰던 앱 창을 헤드리스 출력으로 옮겨 버린다.
# 바이너리는 ASANA_UI 로 바꿀 수 있다(기본: 릴리즈 빌드).
set -e
scenario=$1; out=$2; extra=$3
root=$(cd "$(dirname "$0")/../.." && pwd)
ui=${ASANA_UI:-$root/ui/target/release/asana-ui}
hyprctl monitors -j | jq -e '.[] | select(.name=="ASANATEST")' >/dev/null || hyprctl output create headless ASANATEST >/dev/null
# 위치는 실제 모니터와 떨어뜨린다. "auto" 로 옆에 붙이면 마우스가 보이지 않는 출력으로 넘어가 포커스가 따라가고,
# 그 뒤 사용자가 여는 창이 안 보이는 화면에 뜬다.
hyprctl eval 'hl.monitor({ output = "ASANATEST", mode = "1920x1080@60", position = "12000x12000", scale = 1 })' >/dev/null
ws=$(hyprctl monitors -j | jq -r '.[] | select(.name=="ASANATEST") | .activeWorkspace.id')
rm -rf "$out"; mkdir -p "$out"
[ "$scenario" = view ] && scenario=
cd "$root"
ASANA_UI_SCENARIO=$scenario ASANA_UI_SHOT="$out" ASANA_UI_SHOT_CMD="sh scripts/verify/shotcmd.sh" SHOT_OUT="$out" "$ui" >"$out/log.txt" 2>&1 &
pid=$!
export ASANA_UI_PID=$pid
a=
for i in $(seq 1 50); do
  a=$(hyprctl clients -j | jq -r --argjson pid "$pid" '[.[]|select(.pid==$pid)][0].address // empty')
  [ -n "$a" ] && break
  kill -0 "$pid" 2>/dev/null || { echo "scenario.sh: asana-ui 가 창을 띄우기 전에 끝났습니다 ($out/log.txt)" >&2; exit 1; }
  sleep 0.1
done
[ -n "$a" ] || { echo "scenario.sh: asana-ui 창을 찾지 못했습니다" >&2; kill "$pid" 2>/dev/null; exit 1; }
hyprctl dispatch "hl.dsp.window.move({ workspace = \"$ws\", follow = false, window = \"address:$a\" })" >/dev/null
[ -n "$extra" ] && sh -c "$extra"
while kill -0 "$pid" 2>/dev/null; do sleep 0.5; done
ls "$out"

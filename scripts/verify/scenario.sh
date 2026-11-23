#!/bin/sh
# 사용: sh scripts/verify/scenario.sh <시나리오|view> <출력 디렉터리> [단계 중 함께 돌릴 명령]
# 헤드리스 출력 ASANATEST 를 (없으면) 만들고 배율 1로 맞춘 뒤, asana-ui 를 그 작업 공간에서 돌려 단계마다 grim 으로 찍는다.
# 끝나도 출력은 남겨 둔다 — 다 쓰면 `hyprctl output remove ASANATEST`.
set -e
scenario=$1; out=$2; extra=$3
root=$(cd "$(dirname "$0")/../.." && pwd)
hyprctl monitors -j | jq -e '.[] | select(.name=="ASANATEST")' >/dev/null || hyprctl output create headless ASANATEST >/dev/null
hyprctl eval 'hl.monitor({ output = "ASANATEST", mode = "1920x1080@60", position = "auto", scale = 1 })' >/dev/null
ws=$(hyprctl monitors -j | jq -r '.[] | select(.name=="ASANATEST") | .activeWorkspace.id')
rm -rf "$out"; mkdir -p "$out"
[ "$scenario" = view ] && scenario=
( cd "$root" && ASANA_UI_SCENARIO=$scenario ASANA_UI_SHOT="$out" ASANA_UI_SHOT_CMD="sh scripts/verify/shotcmd.sh" SHOT_OUT="$out" ./ui/target/release/asana-ui >"$out/log.txt" 2>&1 & )
a=
for i in $(seq 1 50); do a=$(hyprctl clients -j | jq -r '[.[]|select(.class=="asana-ui")][0].address // empty'); [ -n "$a" ] && break; sleep 0.1; done
hyprctl dispatch "hl.dsp.window.move({ workspace = \"$ws\", follow = false, window = \"address:$a\" })" >/dev/null
[ -n "$extra" ] && sh -c "$extra"
while pgrep -x asana-ui >/dev/null; do sleep 0.5; done
ls "$out"

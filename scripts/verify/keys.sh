#!/bin/sh
# ASANA_UI_SCENARIO=keys 와 함께 쓴다. 단계 캡처가 생길 때마다 다음 단축키를 asana-ui 창에 보낸다(포커스를 옮기지 않음).
# 인자: $1 = SHOT_OUT 디렉터리. 키를 보낼 창은 ASANA_UI_PID(scenario.sh 가 넘긴다)로 고른다 — 사용자가 쓰던 앱 창에 키를 보내지 않는다.
out=$1
[ -n "$ASANA_UI_PID" ] || { echo "keys.sh: ASANA_UI_PID 가 없습니다" >&2; exit 1; }
send() { # $1 mods, $2 key
  a=$(hyprctl clients -j | jq -r --argjson pid "$ASANA_UI_PID" '[.[]|select(.pid==$pid)][0].address // empty')
  [ -n "$a" ] || exit 1
  hyprctl dispatch "hl.dsp.send_key_state({ mods = \"$1\", key = \"$2\", state = \"down\", window = \"address:$a\" })" >/dev/null
  sleep 0.05
  hyprctl dispatch "hl.dsp.send_key_state({ mods = \"$1\", key = \"$2\", state = \"up\", window = \"address:$a\" })" >/dev/null
}
wait_shot() { while ! ls "$out"/*-"$1".png >/dev/null 2>&1; do kill -0 "$ASANA_UI_PID" 2>/dev/null || exit 1; sleep 0.2; done; sleep 0.3; }
wait_shot k1-typed;        send "CTRL ALT" 1
wait_shot k2-ctrl-alt-1;   send "CTRL SHIFT" 8
wait_shot k3-ctrl-shift-8; send "CTRL" b
wait_shot k4-ctrl-b;       send "CTRL ALT" 0
wait_shot k5-ctrl-alt-0;   send "CTRL SHIFT" c
wait_shot k6-ctrl-shift-c; send "CTRL" k

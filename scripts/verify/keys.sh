#!/bin/sh
# ASANA_UI_SCENARIO=keys 와 함께 쓴다. 단계 캡처가 생길 때마다 다음 단축키를 asana-ui 창에 보낸다(포커스를 옮기지 않음).
# 인자: $1 = SHOT_OUT 디렉터리
out=$1
send() { # $1 mods, $2 key
  a=$(hyprctl clients -j | jq -r '[.[]|select(.class=="asana-ui")][0].address')
  hyprctl dispatch "hl.dsp.send_key_state({ mods = \"$1\", key = \"$2\", state = \"down\", window = \"address:$a\" })" >/dev/null
  sleep 0.05
  hyprctl dispatch "hl.dsp.send_key_state({ mods = \"$1\", key = \"$2\", state = \"up\", window = \"address:$a\" })" >/dev/null
}
wait_shot() { while ! ls "$out"/*-"$1".png >/dev/null 2>&1; do pgrep -x asana-ui >/dev/null || exit 1; sleep 0.2; done; sleep 0.3; }
wait_shot k1-typed;        send "CTRL ALT" 1
wait_shot k2-ctrl-alt-1;   send "CTRL SHIFT" 8
wait_shot k3-ctrl-shift-8; send "CTRL" b
wait_shot k4-ctrl-b;       send "CTRL ALT" 0
wait_shot k5-ctrl-alt-0;   send "CTRL SHIFT" c
wait_shot k6-ctrl-shift-c; send "CTRL" k

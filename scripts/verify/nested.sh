#!/bin/sh
# 사용: sh scripts/verify/nested.sh <명령…>
# 사용자 화면(Hyprland)과 떨어진 헤드리스 sway 를 따로 띄우고 그 안에서 명령을 돌린다. 창이 사용자 화면에 뜨지 않고 포커스도 뺏지 않는다.
# 창을 여러 번 여닫는 검증(ASANA_UI_SCENARIO=hide)에 쓴다 — 다시 열린 창은 "지금 보는 작업 공간"에 뜨기 때문이다.
# 명령에는 WAYLAND_DISPLAY·XDG_RUNTIME_DIR(임시 폴더)·SWAYSOCK 이 주어지고 HYPRLAND_INSTANCE_SIGNATURE·DISPLAY 는 지워진다.
# 창 세기: swaymsg -t get_tree | jq '[.. | objects | select(.pid? == PID)] | length', 창 닫기 요청: swaymsg "[pid=PID] kill".
set -e
[ $# -gt 0 ] || { echo "사용: sh scripts/verify/nested.sh <명령…>" >&2; exit 2; }
command -v sway >/dev/null || { echo "nested.sh: sway 가 필요합니다" >&2; exit 1; }
d=$(mktemp -d /tmp/asv.XXXX)
mkdir -m 700 "$d/run"
printf 'output HEADLESS-1 resolution 1920x1080 scale 1\ndefault_border none\n' >"$d/sway.conf"
env -u WAYLAND_DISPLAY -u DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE -u SWAYSOCK -u I3SOCK \
  XDG_RUNTIME_DIR="$d/run" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 sway -c "$d/sway.conf" >"$d/sway.log" 2>&1 &
sway=$!
trap 'kill $sway 2>/dev/null; rm -rf "$d"' EXIT INT TERM
for i in $(seq 1 50); do [ -S "$d/run/wayland-1" ] && break; sleep 0.1; done
[ -S "$d/run/wayland-1" ] || { echo "nested.sh: sway 가 뜨지 않았습니다" >&2; cat "$d/sway.log" >&2; exit 1; }
SWAYSOCK=$(ls "$d"/run/sway-ipc.*.sock | head -n1)
env -u DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_RUNTIME_DIR="$d/run" WAYLAND_DISPLAY=wayland-1 SWAYSOCK="$SWAYSOCK" "$@"

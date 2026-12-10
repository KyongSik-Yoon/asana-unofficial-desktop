#!/bin/sh
# $1 = 단계 이름. 헤드리스 출력에서 asana-ui 창 영역만 grim 으로 찍는다.
# 창은 class 가 아니라 PID(ASANA_UI_PID — asana-ui 가 넘겨 준다)로 고른다: 사용자가 평소 쓰는 앱 창이 떠 있어도 그 창을 찍지 않는다.
[ -n "$ASANA_UI_PID" ] || { echo "shotcmd.sh: ASANA_UI_PID 가 없습니다" >&2; exit 1; }
geo=$(hyprctl clients -j | jq -r --argjson pid "$ASANA_UI_PID" '[.[] | select(.pid==$pid)][0] | "\(.at[0]),\(.at[1]) \(.size[0])x\(.size[1])"')
grim -g "$geo" "$SHOT_OUT/$1.png"

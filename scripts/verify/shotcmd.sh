#!/bin/sh
# $1 = 단계 이름. 헤드리스 출력에서 asana-ui 창 영역만 grim 으로 찍는다.
geo=$(hyprctl clients -j | jq -r '[.[] | select(.class=="asana-ui")][0] | "\(.at[0]),\(.at[1]) \(.size[0])x\(.size[1])"')
grim -g "$geo" "$SHOT_OUT/$1.png"

#!/bin/sh
# 버전 올리기: 데몬·UI 의 버전 문자열 네 곳을 한 번에 바꾼다. 사용: sh scripts/bump-version.sh 0.4.1
# release.yml 의 수동 실행(workflow_dispatch)과 로컬 릴리즈가 같은 스크립트를 쓴다.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
v=${1:-}
v=${v#v}
case "$v" in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) echo "사용: $0 <major.minor.patch>  (예: 0.4.1)" >&2; exit 2 ;;
esac
if ! printf '%s' "$v" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
  echo "버전 형식이 아니다: $v" >&2; exit 2
fi

old=$(sed -n 's/^var version = "v\(.*\)"$/\1/p' "$root/cmd/asanad/main.go")
[ -n "$old" ] || { echo "cmd/asanad/main.go 에서 현재 버전을 못 찾았다" >&2; exit 1; }
[ "$old" != "$v" ] || { echo "이미 v$v 이다" >&2; exit 1; }

sed -i "s/^var version = \"v$old\"$/var version = \"v$v\"/" "$root/cmd/asanad/main.go"
sed -i "s/\"v$old\"/\"v$v\"/; s/want v$old/want v$v/" "$root/cmd/asanad/main_test.go"
sed -i "0,/^version = \"$old\"$/s//version = \"$v\"/" "$root/ui/Cargo.toml"
# Cargo.lock: name = "asana-ui" 바로 다음 줄의 version 만 바꾼다.
awk -v old="$old" -v new="$v" '
  hit && $0 == "version = \"" old "\"" { print "version = \"" new "\""; hit = 0; next }
  { hit = ($0 == "name = \"asana-ui\"") ; print }
' "$root/ui/Cargo.lock" > "$root/ui/Cargo.lock.tmp" && mv "$root/ui/Cargo.lock.tmp" "$root/ui/Cargo.lock"

# 네 곳이 모두 바뀌었는지 확인한다.
n=$(grep -c "v$v\|\"$v\"" "$root/cmd/asanad/main.go" "$root/cmd/asanad/main_test.go" "$root/ui/Cargo.toml" | awk -F: '$2>0' | wc -l)
grep -A1 '^name = "asana-ui"$' "$root/ui/Cargo.lock" | grep -q "^version = \"$v\"$" && n=$((n+1))
[ "$n" -eq 4 ] || { echo "버전 갱신 실패: $n/4 파일만 바뀜" >&2; exit 1; }
echo "v$old → v$v"

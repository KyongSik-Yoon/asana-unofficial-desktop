# asana-desktop-linux 하네스

Go 데몬(`asanad`: `cmd/`, `internal/`) + Rust iced UI(`asana-ui`: `ui/`). 계약은 `docs/IPC.md` — 한쪽을 바꾸면 문서와 반대쪽을 같이 바꾼다.

## 불변조건

- **유휴 작업 0**: 데몬은 SSE 클라이언트가 없으면 타이머·폴링을 돌리지 않는다. UI 는 상시 `time::every` 금지
  (예외: 편집 중 dirty 상태일 때만 2초 저장 타이머). 전역 이벤트는 `event::listen_with` 로 필요한 키만 통과.
- **API 비용**: Asana 호출에는 항상 `opt_fields` 를 준다. 반복 조회는 데몬 TTL 캐시 + singleflight 로 합친다.
  변경(PATCH/POST) 후에는 영향 받는 캐시를 무효화한다.
- **에셋**: 맥 Asana.app 에서 뽑은 CSS·아이콘·폰트 파일을 커밋하지 않는다. 파생 값(색·치수)만 코드에 쓰고 토큰 이름을 주석으로 남긴다.
- **비밀**: 토큰은 로그·문서·커밋에 쓰지 않는다. 이미지 프록시는 Authorization 을 붙이지 않는다.
- **API 공백 화면**은 재현하지 않고 브라우저로 연다(`Message::OpenUrl`, http/https 만).

## 검증

- 데몬: `go vet ./... && go test -race ./...`
- UI: `cd ui && cargo test && cargo clippy`
- 화면 캡처(사용자 화면을 가리지 않음):
  1. `hyprctl output create headless ASANATEST` → `hyprctl eval 'hl.monitor({ output = "ASANATEST", mode = "1920x1080@60", position = "auto", scale = 1 })'`
  2. `ASANA_UI_SHOT=<dir> asana-ui` 실행 후 창을 그 출력의 작업 공간으로 이동
     (`hyprctl dispatch 'hl.dsp.window.move({ workspace = "<id>", follow = false, window = "address:<addr>" })'`).
     숨김 special 작업 공간은 다시 그려지지 않아 캡처가 깨지므로 쓰지 않는다.
  3. `<dir>/*.rgba` → `magick -size WxH -depth 8 rgba:f out.png`. 끝나면 `hyprctl output remove ASANATEST`.
- 웹과의 일치도 검수는 Claude in Chrome 이 필요하므로 Code Mode 가 아닌 세션에서 한다
  (`CLAUDE_CODE_EXPERIMENTAL_CODE_MODE=0 claude --chrome`). 체크리스트: `docs/PARITY.md`.

# asana-unofficial-desktop 하네스

앱 이름은 "Asana Unofficial"(`ui/src/main.rs` `APP`). 사용자에게 보이는 이름에 "Asana" 만 단독으로 쓰지 않는다(Asana 브랜드 가이드라인 — 공식 앱으로 오해 금지).

Go 데몬(`asanad`: `cmd/`, `internal/`) + Rust iced UI(`asana-ui`: `ui/`). 계약은 `docs/IPC.md` — 한쪽을 바꾸면 문서와 반대쪽을 같이 바꾼다.

## 불변조건

- **유휴 작업 0**: 데몬은 SSE 클라이언트가 없으면 타이머·폴링을 돌리지 않는다. UI 는 상시 `time::every` 금지
  (예외: 편집 중 dirty 상태일 때만 2초 저장 타이머). 전역 이벤트는 `event::listen_with` 로 필요한 키만 통과.
  창을 닫아 트레이에 숨은 동안에는 보던 프로젝트·작업을 지켜보지 않는다(`watch_key` 비움 — 데몬은 수신함·내 작업만 본다).
- **API 비용**: Asana 호출에는 항상 `opt_fields` 를 준다. 반복 조회는 데몬 TTL 캐시 + singleflight 로 합친다.
  변경(PATCH/POST) 후에는 영향 받는 캐시를 무효화한다.
- **에셋**: 맥 Asana.app 에서 뽑은 CSS·아이콘·폰트 파일을 커밋하지 않는다. 파생 값(색·치수)만 코드에 쓰고 토큰 이름을 주석으로 남긴다.
- **비밀**: 토큰은 로그·문서·커밋에 쓰지 않는다. 이미지 프록시는 Authorization 을 붙이지 않는다.
- **API 공백 화면**은 재현하지 않고 브라우저로 연다(`Message::OpenUrl`, http/https 만).

## 검증

- 데몬: `go vet ./... && go test -race ./...`
- UI: `cd ui && cargo test && cargo clippy`
- 화면 캡처(사용자 화면을 가리지 않음):
  1. `hyprctl output create headless ASANATEST` → `hyprctl eval 'hl.monitor({ output = "ASANATEST", mode = "1920x1080@60", position = "12000x12000", scale = 1 })'`
     (위치는 실제 모니터에서 떨어뜨린다 — `auto` 로 옆에 붙이면 마우스가 안 보이는 출력으로 넘어가 포커스가 따라가고, 사용자가 여는 창이 거기에 뜬다)
  2. `ASANA_UI_SHOT=<dir> asana-ui` 실행 후 창을 그 출력의 작업 공간으로 이동
     (`hyprctl dispatch 'hl.dsp.window.move({ workspace = "<id>", follow = false, window = "address:<addr>" })'`).
     숨김 special 작업 공간은 다시 그려지지 않아 캡처가 깨지므로 쓰지 않는다.
     옮길 창은 class 가 아니라 **띄운 프로세스의 PID** 로 고른다(`scripts/verify/scenario.sh`) — class 로 고르면 사용자가 쓰던 앱 창이 옮겨진다.
  3. `<dir>/*.rgba` → `magick -size WxH -depth 8 rgba:f out.png`. 끝나면 `hyprctl output remove ASANATEST`.
  - 다크·라이트를 모두 찍으려면 `ASANA_UI_THEME=dark|light`(캡처 실행에서만 듣는다). 화면이 잠겨 있으면 grim 은 잠금 화면을 찍으므로 iced 자체 캡처만 쓴다.
  - 글자 수로 줄이는 말줄임(`widgets::ellipsize`)은 한글 폭이 라틴의 약 1.7배라 한국어 제목에서 먼저 깨진다. 데모는 영어뿐이니
    목록·달력을 고치면 데모 작업 이름을 긴 한국어로 바꿔(`PATCH /v1/tasks/{gid}`) 한 번 더 찍는다.
- iced `window::screenshot` 은 text_editor 내용(태스크 제목·설명)을 찍지 못한다. 그 화면은 `ASANA_UI_SHOT_CMD` 로 grim 을 써서
  헤드리스 출력에서 창 영역만 찍는다(`hyprctl clients -j` 의 at/size). 헤드리스 출력은 배율이 2로 돌아가곤 하므로 캡처 전에 매번 scale=1 로 맞춘다.
- 웹 비교: 전용 프로필 Chrome 을 `--remote-debugging-port=9222 --remote-debugging-address=127.0.0.1` 로 띄워 CDP 로 뷰포트 1896×990 고정,
  DOM 실측과 스크린샷을 asana-ui 캡처와 비교한다. 체크리스트·결과: `docs/PARITY.md`.
- 공개용 화면(README 스크린샷 등)은 실제 계정이 아닌 데모 데이터로만 찍는다: `asanad demo`(internal/demo, 가상 워크스페이스)를
  `ASANA_DESKTOP_SOCKET`(짧은 경로 — Unix 소켓은 108바이트 제한)과 `ASANA_UI_NO_SPAWN=1` 로 띄우고 시나리오를 돌린다. 직접 써 보기는 `sh scripts/demo.sh`.
- 창을 여닫는 검증(트레이로 숨기 — `ASANA_UI_SCENARIO=hide`, 트레이 누르기, 앱 다시 실행)은 다시 열린 창이 지금 보는 작업 공간에 뜨므로
  위 헤드리스 출력 대신 따로 띄운 헤드리스 sway 안에서 돌린다: `sh scripts/verify/nested.sh <명령…>`(사용자 화면에 안 보이고 포커스도 안 뺏는다).
  트레이는 캡처 실행에서 띄우지 않으니 시나리오가 `tray_online` 을 켠다. 진짜 트레이 길을 볼 때는 따로 띄운 D-Bus 에 가짜 StatusNotifierWatcher 를 둔다.
- 쓰기 검증: `ASANA_UI_SCENARIO=write`(생성→제목→설명→댓글→완료), `ASANA_UI_SCENARIO=watch ASANA_UI_WATCH_TASK=<gid>`(웹 변경의 실시간 반영).
  실제 계정에 쓰므로 이름이 `[asana-desktop 테스트]` 로 시작하는 작업만 만들고 끝나면 지운다.

## iced 함정

- **소수 배율(1.5배) 화면의 SVG 아이콘**: 찌그러지거나 흐리면 원인은 둘 중 하나다. 배율 1·2 캡처로는 안 보이므로 1.5배 모니터(또는 헤드리스 출력 scale=1.5)에서 확인한다.
  - 아이콘 크기 × 배율이 정수가 아니면(19 × 1.5 = 28.5) 그린 그림(29픽셀)과 놓는 자리(28픽셀)가 어긋난다. 아이콘 크기는 짝수만 쓴다.
  - `iced_wgpu 0.14.0` 의 `src/shader/image.wgsl` 은 귀퉁이를 `round`(.5 는 짝수 쪽)로 따로 맞춰서, 반 픽셀 자리에 놓인 그림이 1픽셀 늘거나 준다(선 한 줄이 빠져 흐려진다). `floor(x + 0.5)` 로 패치해야 고쳐진다. 고친 예: 형제 저장소 `slack-desktop-linux` 의 `patches/iced_wgpu`(커밋 `6421bcb`).

## 릴리즈

- Actions → Release → Run workflow 에 버전(예: `0.4.1`)을 넣는다(`gh workflow run release.yml -f version=0.4.1`).
  버전 올리기·테스트·커밋·태그·빌드·게시를 워크플로가 한 번에 한다. 에이전트는 버전을 직접 올리거나 태그를 만들지 않는다.
- 로컬에서는 `sh scripts/bump-version.sh 0.4.1` → 커밋 → `git tag v0.4.1 && git push origin main v0.4.1`.

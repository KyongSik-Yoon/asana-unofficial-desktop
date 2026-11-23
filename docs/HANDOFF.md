# 세션 인계 (2026-11-24)

다음 세션이 이어받을 때 먼저 읽는 문서다. 다 이어받았으면 이 파일은 지워도 된다(상태는 `git log` 가 정본).

## 목표와 판정 기준

- Linux 용 Asana 네이티브 클라이언트. Go 데몬 `asanad` + Rust iced 0.14 UI `asana-ui`. 브라우저(~1GB)보다 가볍게 만든다.
  지금 측정값은 UI RSS 84MiB(PSS 39), 데몬 21MiB.
- 판정 기준(사용자 지정): **웹 Asana 를 쓰던 사람이 새로 배우지 않고 바로 쓸 수 있을 것**(조작 동일성이 먼저), 겉모양까지 같으면 가장 좋다.
- 검수는 크롬에 띄운 Asana 웹을 하나하나 눌러 보며 앱과 나란히 비교하는 방식이다(아래 "검증 환경").

먼저 읽을 문서: `AGENTS.md`(불변조건·검증 절차), `docs/IPC.md`(데몬↔UI 계약), `docs/INTERACTION.md`(조작 규칙 대조표),
`docs/PARITY.md`(화면 일치도·남은 차이), `docs/SHORTCUTS.md`.

## 지금까지 된 것 (브랜치 `feat/vertical-slice-1`, main 에는 커밋 없음)

- **데몬**: Unix 소켓 HTTP, TTL 캐시+singleflight, 이미지 프록시, SSE 변경 알림(클라이언트가 있을 때만 Events API 폴링),
  작업 생성·수정·삭제·이동·복제(Job), 댓글(text/html_text), 타이프어헤드, 작업 유형 상태 배지 글자.
- **화면**: 탭 바·탑바·사이드바, 내 작업(목록/보드), 프로젝트, 홈, 수신함, 태스크 패널. 다크 테마. 탭 세션 복원.
- **조작**: 그 자리 이름 편집, Enter 로 아래에 새 작업, ↑↓/Shift+↑↓ 선택, Ctrl/Shift+클릭 여러 개 선택과 일괄 작업 바,
  우클릭 메뉴(복제 대화상자·새 탭·링크 복사·삭제), Tab 조합 단축키, Ctrl+↑↓ 이동, 끌어서 옮기기(목록 ⋮⋮ 손잡이, 보드 카드),
  마감일 팝오버, 담당자 선택, 탑바 검색, 하위 작업 펼침, 좋아요, 서식 있는 설명·댓글 표시(html 하위 집합 파서 `ui/src/html.rs`).
- **실계정 검증 완료**: 생성·이름·설명·댓글·완료·좋아요·담당자·삭제·삽입 위치·이동·복제·끌어서 옮기기(서버 순서 반영 확인),
  서식 댓글(html_text 가 웹에 서식대로 보임), 웹 변경의 실시간 반영(SSE).

## 댓글 서식 도구 줄 — 웹 대조 끝남

웹·앱 나란히 비교, 메뉴가 열린 화면, 실계정 전송(웹에 서식대로 보임), 실제 창 단축키까지 확인했다. 결과는 INTERACTION.md·PARITY.md.
남은 차이: ⋯ 메뉴에 AI 항목 없음, 아래 줄 +·이모지·@·Appreciations 버튼은 동작 없음(@ 는 아래 3번과 같은 일).

## 남은 일 (우선순위 순 제안)

1. PARITY.md 에 "동작 없음"으로 남은 버튼: 목록 툴바 필터·정렬·그룹·옵션, 패널 툴바 하위 작업·더보기(⋯) 등.
   (PARITY.md 91행은 좋아요도 "동작 없음"이라 적혀 있으나 좋아요는 구현돼 있다 — 문서가 낡았으니 확인하고 고칠 것)
2. 댓글 @멘션 작성(타이프어헤드는 이미 있음 → `<a data-asana-gid=… data-asana-type="user">` 로 보냄), 표시는 알약 모양으로 돼 있다.
3. 서식 있는 설명은 지금 읽기 전용 + 브라우저 편집 링크다. fmt.rs 방식으로 편집하게 할지는 결정이 필요하다(html_notes 왕복 손실 위험).
4. PARITY.md "남은 차이": 태스크 공개 범위 띠("This task is private to you" 등), 활동 문구 한국어화, 사이드바 Work 묶음·댓글 수·
   수신함 프로젝트 이름(공개 API 없음 → 재현하지 않음), 트레이·알림음(미구현).

## 검증 환경 (이전 세션의 임시 폴더는 사라지니 다시 만든다)

- 도구: `scripts/verify/` — `cdp.mjs`(Chrome 조작·실측·스크린샷), `shotcmd.sh`(grim 창 캡처), `findtest.mjs`/`deltest.mjs`(테스트 작업 찾기·지우기, 데몬 경유).
- 데몬: `go build -o asanad ./cmd/asanad && ./asanad serve`. **Go 를 고친 뒤에는 떠 있는 옛 데몬을 꼭 재시작**한다.
- 웹 비교용 Chrome(사용자가 로그인해 둔 전용 프로필):
  `/opt/google/chrome/chrome --user-data-dir=$HOME/.config/asana-desktop/chrome-cdp --remote-debugging-port=9222 --remote-debugging-address=127.0.0.1 --no-first-run --no-default-browser-check --window-size=1920,1080 --ozone-platform=wayland https://app.asana.com/`
  창은 사용자 요청으로 작업 공간 7번에 둔다. 그 창에는 사용자의 다른 탭도 있으니 Asana 탭만 건드린다.
- 앱 캡처: AGENTS.md 의 헤드리스 출력 절차. 헤드리스 출력은 배율이 2로 돌아가니 실행 전마다 scale=1 을 다시 준다.
  `ASANA_UI_SHOT=<dir> ASANA_UI_SHOT_CMD="sh scripts/verify/shotcmd.sh" SHOT_OUT=<dir>` (text_editor 내용은 iced 스크린샷에 안 찍혀 grim 을 쓴다).
  단계 목록은 `ui/src/shots.rs`, 단계 동작은 `ui/src/main.rs` 의 시나리오 match.
- 웹 기준 캡처(이전 세션 임시 폴더)는 사라진다. 비교가 필요하면 다시 찍는다.
- 웹 조작은 일반 세션에서 Claude in Chrome 확장(`mcp__claude-in-chrome__*`)으로 직접 한다(사용자 선호). 연결된 Chrome 이 둘이면
  "Browser 1" 을 고른다. 확장 탭의 뷰포트는 1526×784 라 1896×990 실측이 필요할 때만 cdp.mjs 를 쓴다.
- 앱에 실제 키 보내기: `hl.dsp.send_key_state({ mods, key, state, window = "address:…" })` 는 포커스를 옮기지 않고 그 창에 키를 준다.
  `ASANA_UI_SCENARIO=keys` + `sh scripts/verify/keys.sh <SHOT_OUT>` 가 단계마다 서식 단축키를 보낸다(서버에 쓰지 않음).

## 지켜야 할 것·함정

- 토큰: `~/.claude/.credentials.json` 의 `pluginSecrets["desk-asana@cc-desktop-mod"].asanaToken`(PAT). 출력·로그·커밋 금지.
  `~/dev/asana/token` 읽기는 거부됐으니 다시 시도하지 않는다. asana-v2 MCP OAuth 토큰은 REST 를 못 부른다.
- 실계정에는 이름이 `[asana-desktop 테스트]` 로 시작하는 작업만 만들고 끝나면 지운다(`findtest.mjs` 결과가 `[]` 인지 확인).
- 웹에서 새 작업 줄에 Enter 를 치면 빈 작업이 서버에 생긴다 — 웹 실측 중 만들었으면 지운다.
- 맥 Asana.app 에셋(CSS·아이콘·폰트)은 커밋하지 않는다. push·MR 은 사용자가 요청할 때만.
- Code Mode REPL 은 `\u` 이스케이프가 든 코드를 실행하지 않는다.

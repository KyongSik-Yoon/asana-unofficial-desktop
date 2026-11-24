# 세션 인계 (2026-11-24)

다음 세션이 이어받을 때 먼저 읽는 문서다. 다 이어받았으면 이 파일은 지워도 된다(상태는 `git log` 가 정본).

## 목표와 판정 기준

- Linux 용 Asana 네이티브 클라이언트. Go 데몬 `asanad` + Rust iced 0.14 UI `asana-ui`. 브라우저(~1GB)보다 가볍게 만든다.
  지금 측정값은 UI RSS 85MiB(PSS 40), 데몬 23MiB(2026-11-24 세션 끝).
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

## 웹 대조로 채운 조작 (2026-11-24 두 번째 세션) — 표는 INTERACTION.md

화면마다 웹 버튼을 Claude in Chrome 으로 눌러 보고, 앱의 빈 버튼을 채웠다. 모두 시뮬레이터 클릭 테스트가 있다(63개).
- 내 작업 목록: 툴바 Filter·Sort·Group·Options(열 보이기)·작업 추가 ▾(승인·마일스톤·섹션), 머리글 ▾·"+", 섹션 머리글 +·⋯
  (이름 바꾸기·위/아래 섹션 추가·펼치기/접기·빈 묶음 숨기기·삭제), 내가 누른 좋아요 표시.
- 태스크 패널: 좋아요, ⋯ 메뉴, 비공개 띠, 승인 버튼, 마일스톤, 하위 작업 추가, 프로젝트·섹션·태그·의존 관계·협업자,
  첨부(목록·올리기·끌어 놓기·지우기), 활동 탭·정렬, 담당자 옆 섹션 ▾, 댓글 @멘션.
- 수신함: Filter·Sort·Density·⋯, @Mentioned, 작업별 한 카드, 멘션 "@이름". 홈: My tasks 위젯 탭.

실제 창에서 확인한 것: 평소 실행(세션·보기 설정 읽기), 포털 파일 선택기가 뜨는지(고르지 않고 닫음 — 사용 중인 화면에 잠깐
뜰 수 있다), 댓글 칸 Ctrl+K = 링크(검색이 열리지 않음, keys 시나리오). 마우스로 직접 누른 적은 없다 — hover 로 나오는
섹션 +·⋯, 머리글 ▾, 파일 끌어 놓기는 시뮬레이터·메시지로만 확인했다.

**실계정 확인**(사용자 허락, 2026-11-24): 비공개 시험 프로젝트를 만들어 섹션 추가→이름 바꾸기→삭제, 작업을 프로젝트에 넣기→
섹션 옮기기→빼기, 협업자(나) 빼기→넣기를 데몬 경로로 확인하고 프로젝트는 웹에서 지웠다. 수신함 읽음 처리도 실제 알림 하나로
읽음↔안 읽음을 확인하고 원상태로 돌렸다. 아직 안 한 것: 태그(워크스페이스에 태그가 없고, 만들면 모두에게 보임), 동료 협업자 추가(알림).
시험 프로젝트가 필요하면 asana-v2 MCP `create_project`(privacy private)로 만들고, 지우기는 웹 프로젝트 ▾ → Delete project.

## 남은 일

웹 대조는 끝났고(2026-11-24), "API 가 없어 브라우저로" 넘기던 것도 대부분 앱으로 옮겼다:
- API 로 직접: 프로젝트 설정·공유(멤버·공개 범위)·상태 업데이트·아이콘·복제·템플릿·포트폴리오, 새 포트폴리오·목표,
  "Tasks I've assigned"(검색 API — 이 계정은 유료), 수신함 프로젝트 이름, 첨부 이미지 썸네일, 행 숫자(댓글·첨부·미완료 하위 작업, batch API).
- 우리 방식으로: 후속 작업, CSV 내보내기·인쇄, 캘린더·타임라인·대시보드 보기, 한국어 활동 문구, 새 알림 데스크톱 알림·Inbox 안 읽은 수.
- 이 PC 에만 저장(웹과 동기화 안 됨, 화면에 "이 PC" 표시): 즐겨찾기, 수신함 보관·북마크, 사이드바 Work 순서.

아직 안 한 것(사용자와 합의):
1. AI 기능(요약·하위 작업 초안·수신함 요약) — 사용자가 제외(회사 작업 내용이 외부로 나감).
2. 바로 서식이 보이는 편집기(WYSIWYG) — iced 로 새 편집 위젯을 만들어야 하고 한글 입력기(IME) 처리까지 필요한 큰 작업. 지금은 표시 문법 편집.
3. 트레이 아이콘 — StatusNotifierItem(dbus) 의존성이 필요. 알림은 notify-send 로 대신.
정말 불가능한 것(공개 API 없음): 웹 저장된 보기·홈 배치·즐겨찾기·보관·북마크와의 동기화, 자동화 규칙, 공개 전환, 페이지·메시지·Knowledge,
중복 병합, 표 만들기·가져오기, 의존 관계 종류(FS ▾). 확인 덜 한 것: 태그 실계정(워크스페이스에 태그 없음), 새 알림이 실제로 뜨는 것
(다른 사람이 움직여야 생김), hover·우클릭 메뉴의 실제 마우스 조작, 템플릿·포트폴리오·목표 만들기·멤버 추가 실계정(남에게 보임).

## 검증 환경 (이전 세션의 임시 폴더는 사라지니 다시 만든다)

- 도구: `scripts/verify/` — `scenario.sh <시나리오> <디렉터리>`(헤드리스 출력에서 앱 단계별 캡처, 시나리오 목록은 `ui/src/shots.rs`),
  `keys.sh`(실제 창에 서식 단축키), `cdp.mjs`(고정 뷰포트 실측), `shotcmd.sh`, `findtest.mjs`/`deltest.mjs`(테스트 작업 찾기·지우기).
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

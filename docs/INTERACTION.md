# 조작 규칙 (웹 실측, 2026-11-24)

기준: app.asana.com 에서 CDP 로 직접 눌러 본 결과. 단축키 전체는 [SHORTCUTS.md](SHORTCUTS.md).

## 목록(내 작업·프로젝트)
| 동작 | 웹 결과 | asana-ui |
|---|---|---|
| 행의 빈 곳 클릭 | 행 선택 + 태스크 패널 열림 | 구현 |
| 작업 이름 클릭 | 그 자리에서 이름 편집(패널은 안 열림), 행 hover 시 하위작업·`>`(상세) 버튼 | 구현 |
| 이름 편집 중 Enter | 이름 저장 + 바로 아래 빈 새 작업 줄("Write a task name")에 포커스 | 구현 |
| 빈 새 작업 줄에서 Esc | 화면에서는 사라지지만 **웹은 Enter 순간 빈 작업을 서버에 만들고 남긴다**(2026-11-24 실측) | 의도적 차이: 이름을 입력하고 Enter 할 때만 만든다 |
| ↑ / ↓ | 선택 행 이동(패널이 열려 있으면 패널도 따라감) | 구현 |
| 마감일 칸 클릭 / Tab+D | 날짜 선택 팝오버(276 폭, 일요일 시작, 주말 회색, 오늘 원, Clear) | 구현 |
| 담당자 칸 클릭 / Tab+A | 250×36 입력 + "Suggested people"(나 먼저) 450 폭 목록, × 해제 | 구현 |
| 탑바 검색 / Ctrl+K | 572 폭 드롭다운, 필터 칩, Recents·그룹, 일치 굵게, Enter=전체 결과 | 구현(Enter·전체 결과 보기·`Tasks I've created` 칩은 인앱 검색 결과 페이지로 표시, 402 유료 API 오류 시 브라우저 검색 URL 로 자동 폴백 + 안내 토스트. 사람 항목 클릭 및 본문·댓글 `@멘션` 클릭 시 인앱 사용자 프로필(`Page::Profile`: 아바타·이름·이메일·소속 팀 칩·미완료 담당 작업 목록)으로 이동) |
| Ctrl+↑/↓, Ctrl+Shift+↑/↓, Tab+1~9 | 순서 변경, 이웃 섹션, 내 작업 N 번째 섹션 | 구현 |
| 하위 작업 ▸ | 30px 들여쓰기 행, 담당자 아바타, "Add subtask", 완료는 숨김(기본 필터) | 구현 |
| 끌어서 옮기기, 여러 개 선택, 우클릭 메뉴 | 목록: 행 왼쪽 ⋮⋮ 손잡이 + 파란 삽입선, 보드: 카드를 다른 카드·열 머리글로 / Ctrl·Shift+클릭 / 우클릭 메뉴 | 같음 |
| 툴바 Filter | 패널: 빠른 필터 칩(Incomplete·Completed·Due this week·Due next week), "All filters" 조건 줄(완료 상태·마감일, ▾·×), "+ Add filter", Clear. 걸려 있으면 파란 칩 "Filters: N ×"(내 작업 기본값 Incomplete → "Filters: 1") | 같음. 완료 작업은 데몬이 받는 최근 7일치만(웹 Completed ▾ 의 기간 선택 없음). Add filter 는 완료 상태·마감일만 |
| 툴바 Sort | 정렬 없으면 9가지 목록(시작일·마감일·만든 사람·만든 날짜·마지막 수정·완료 날짜·좋아요·가나다·프로젝트), 고르면 바로 적용·닫힘. 적용 후 "Sorts: 1 ×" 칩 → 기준·오름/내림 패널. 섹션은 그대로 두고 섹션 안에서 정렬 | 같음. 열 머리글 화살표 표시는 없음 |
| 툴바 Group | Sections·Custom order 기본. 기준 바꾸면 "Groups: 1 ×". 날짜 기준은 Before M-2 · M-2 · M-1 · Last 30 days · Last 7 days · Yesterday · Today · Tomorrow · Next 7 days · Next 30 days · M+1 · M+2 · After M+2 · No due date(빈 묶음도 보임) | 같음. 빈 묶음의 "Add task" 줄과 ⋯(빈 묶음 숨기기)는 없음. 정렬·다른 그룹 중에는 끌어서 옮기기·Ctrl+↑↓ 가 막힘(웹과 같음) |
| 툴바 Options | 오른쪽 패널: 보기 이름, Show/hide columns(N hidden), Filters(N applied), Sorts, Groups, Subtasks(Collapsed) | 팝오버로 같은 항목. 열은 기본 4개 + 만든 사람·만든 날짜·마지막 수정·완료 날짜(태그·Blocked by·Blocking·사용자 정의 필드는 없음). 보기 이름 바꾸기·하위 작업 펼침 설정 없음 |
| 그리드 머리글 "+" | 열(필드) 추가 | 같은 열 보이기/숨기기 목록 |
| 작업 추가 ▾ | Task(Default) · Approval · Milestone(Shift Tab M) · Section(Tab N) | 같음. 섹션은 맨 위에 이름 입력 칸, 목록·보드 끝 "+ Add section" 은 맨 끝에 추가 |
| 섹션 머리글 | 마우스를 올리면 ⋮⋮ · ▾ · 이름 · + (맨 위에 작업 추가) · ⋯. 이름을 누르면 그 자리에서 이름 바꾸기 | 같음(⋮⋮ 섹션 끌기는 없음) |
| 섹션 ⋯ 메뉴 | Add automation to section › · Rename section · Add section ›(위·아래) · Duplicate section · Expand or collapse groups › · Hide all empty groups · Delete section(빈 섹션만, 기본 섹션은 비활성) | 같은 항목을 펼친 목록으로(› 하위 메뉴 대신 "위에/아래에 섹션 추가", "모두 펼치기/접기"). 섹션 복제는 인앱 실행(최대 50건 작업 복제 후 순서 유지 배치 + 완료 토스트), 자동화는 공개 API 가 없어 브라우저로 연다 |
| 열 머리글 ▾ | Sort ›(오름·내림) · Filter · Group › · Add column · Move column ›(왼쪽·오른쪽) · Hide column. 이름 열은 정렬만 | 같음(› 대신 펼친 항목). 협업자·공개 범위 열은 정렬·그룹 없음 |
| 행의 좋아요 수 | 내가 누른 작업은 파란 꽉 찬 엄지 | 같음 |
| 행의 숫자 | 👍 · 💬 댓글 · ⧉ 미완료 하위 작업(모두 완료면 ▸ 도 없음) · 📎 첨부(설명·댓글의 인라인 이미지는 안 셈) | 같음. 데몬이 Asana batch API 로 모으고 작업별 10분 캐시(목록을 열 때 보이는 미완료 작업 60개까지), 2026-11-24 웹과 행마다 같은 숫자 확인 |
| 필터·정렬·그룹 저장 | 웹은 저장된 보기(서버)에 남는다 | 앱은 목록마다 `~/.config/asana-desktop/views.json` 에만 저장 — 웹과 동기화하지 않음 |

## 태스크 패널
| 동작 | 웹 결과 | asana-ui |
|---|---|---|
| 제목 편집 중 Enter | 줄바꿈 없이 저장 | 구현 |
| 댓글 입력 Enter | 줄바꿈 | 구현 |
| 댓글 입력 Ctrl+Enter | 전송 | 구현 |
| 댓글 입력 포커스 | 입력하면 서식 도구 줄 `[A≡ Normal text ▾] \| B I S U 링크 강조 코드 인용 ⋯` 이 펼쳐짐(버튼 28×28 간격 4) | 같은 구성. 웹은 바로 서식이 보이는 편집기지만, 앱은 표시(`**굵게**`, `==강조==`, `` `코드` ``, `# 제목`, `> 인용`, ```` ``` ```` 등)를 넣고 보낼 때 html_text 로 바꾼다(iced text_editor 는 서식 편집을 못 함) |
| 글 스타일 메뉴(Normal text ▾) | 7항목(일반·큰/중간/작은 제목, 글머리표·번호 목록, 코드 블록)과 단축키 키캡. 버튼 이름·아이콘과 메뉴 체크는 **커서 줄의 스타일**을 따름 | 같음(2026-11-24 웹·앱 나란히 확인) |
| 서식 단축키 | Ctrl+B/I/U, Ctrl+Shift+X/M/H, Ctrl+Alt+0~3, Ctrl+Shift+8/7/C | 같음. 실제 창에 키를 보내 확인(`ASANA_UI_SCENARIO=keys` + `scripts/verify/keys.sh`). Ctrl+Alt+숫자는 탭 전환·확대 초기화로 새지 않는다 |
| ⋯ 메뉴, 아래 줄 | ⋯: AI("Work with Dash")·Copy as Markdown / 아래 줄: + · 이모지 · @ · Appreciations(원 안의 별), 오른쪽 "N people will be notified" | ⋯ 는 복사만(AI 없음). "+" 는 파일 첨부, "@" 는 멘션 시작, 이모지·Appreciations 피커로 삽입 동작 |
| 서식 있는 설명 | 서식대로 보이고, 누르면 그 자리에서 서식 편집 | 서식대로 그려 두고, 누르면 표시 문법(`**굵게**`·`# 제목`·`- 목록`·`> 인용`·`[글](주소)`·`@이름`·`---`) 편집기로 바뀐다. 저장하면 html_notes 로 되돌린다(멘션·작업 링크 유지). "브라우저에서 서식 편집" 링크는 선택. 표·이미지·여러 단계 목록·강조·h3 이 있으면 되돌릴 때 잃으므로 읽기 전용 + 브라우저 편집 |
| 입력 중 서식 | 웹은 WYSIWYG(기호 없이 서식만) | 댓글 칸·설명 편집기에서 표시 문법을 입력하는 동안 서식대로 보인다: 굵게·제목은 굵게, 기울임(라틴 글자만), `코드` 고정폭, 링크·멘션 파란색, 취소선·인용 흐리게, 기호는 흐리게 남는다. 글자는 그대로라 한글 입력·되돌리기가 그대로. 한계: 제목 글자 크기·취소선/밑줄 선은 없음, 공백 없이 붙은 영문(`AAA**BBB**`)은 서식이 안 보일 수 있음(cosmic-text 0.15) — 보내는 결과는 같다 |
| 패널 툴바 좋아요 | 누르면 좋아요, 파란 꽉 찬 엄지 | 같음 |
| 패널 툴바 ⋯ | Add to projects(Tab P)·Add subtask(Tab S)·Add tags(Tab T)·Attach files·Create follow-up task·Merge duplicate tasks·Summarize·Draft subtasks·Convert to ›·Duplicate task·Print·Make public·Delete task(Tab Bksp) | 같은 항목. 하위 작업 추가·변환(작업·마일스톤·승인)·복제·삭제(5초 되돌리기 토스트)·후속 작업(Shift Tab F, 웹과 같은 창: 제목 "Follow up on …"·설명에 원래 작업 링크)·패널 전체화면 확장(`Tab+X`)은 앱에서, 인쇄(인쇄용 화면)는 앱, 중복 병합·AI·공개 전환은 브라우저 |
| 비공개 안내 띠 | 프로젝트 없는 작업: "This task is private to you.", 비공개 프로젝트의 작업: "This task is private to members of this project." + Make public | 같음(비공개 프로젝트는 그 프로젝트를 받아 둔 경우, Make public 은 브라우저) |
| 승인 작업 | Mark complete 대신 Approve · Request changes · Reject, 고른 것은 "Approved/Changes requested/Rejected" 색 바탕 | 같음(다시 누르면 pending) |
| 마일스톤 | 제목 위 "◇ Milestone" | 같음 |
| 하위 작업 | "Subtasks 0 / 1 +" 머리글, 맨 끝 "Add subtask" 입력 줄(Enter 로 만들고 다음 줄 유지) | 같음 |
| 프로젝트 줄 | "Projects +"(프로젝트 찾기, Tab P), 프로젝트마다 섹션 ▾(그 프로젝트 섹션으로 옮기기)·빼기 | 같음 |
| 태그 | ⋯ Add tags(Tab T) → 태그 찾기, 칩 × 로 빼기 | 같음(태그는 있거나 고르는 중일 때만 줄이 보임) |
| 의존 관계 | "Add dependencies" → 작업 찾기, "⧖ Blocked by · FS ▾ ◯ 작업". 웹은 처음에 "Show hidden dependencies" 뒤에 숨기기도 함 | 찾기·붙이기·빼기 같음. FS(관계 종류) ▾ 는 없음 |
| 협업자 "+" | 협업자 목록(빼기) + 이름·이메일로 추가 | 같음 |
| 댓글 @멘션 | "@" 입력(또는 아래 줄 @) → 사람 목록, Enter·Tab·클릭으로 고르면 이름 알약 | 목록·고르기 같음. 입력 칸에는 "@이름" 글자로 보이고, 보낼 때 멘션 링크(`<a data-asana-gid/>`)로 바뀌어 웹에서 알약으로 보인다 |
| 첨부 파일 | "Attachments N +", 카드(파일 아이콘·이름·"Text File · Download"), 점선 "+" 카드, 패널에 파일 끌어 놓기, ⋯ Attach files, 댓글 칸 "+" | 같음. 파일 선택은 xdg 데스크톱 포털, 이미지는 썸네일. `host == "asana"` 카드를 누르면 데몬이 다운로드해 `$XDG_CACHE_HOME/asana-desktop/attachments/` 에 저장한 뒤 `xdg-open` 으로 로컬 열기(외부 호스트·실패 시 브라우저 `view_url` 폴백), × 로 지우기 |
| 활동 탭·정렬 | Comments(댓글·완료·승인 등) / All activity, 오른쪽 "⇅ Newest"(누르면 Oldest) | 같음 |
| 댓글에 마우스 | 오른쪽 위 [👍 👀 🙌 😀+ \| Reply \| ⋯], ⋯ = Pin to top · Edit comment · Copy comment link · Stop notifications · Delete comment(수정·삭제는 내 댓글만, 삭제는 묻지 않고 되돌리기 토스트). 반응은 본문 아래 알약, 고정하면 맨 위 노란 사본 + 왼쪽 노란 막대, 수정하면 "(edited)" | 👍(좋아요)·Reply(대댓글 스레드 표시 및 인앱 답글 작성, Ctrl+Enter 전송 — 구버전 레거시 댓글 등 `comment_gid`가 없는 경우만 웹으로)·고정·수정(평문·서식·멘션·URL 인앱 편집, Ctrl+Enter 저장 — 표·이미지 등 손실 요소가 있는 댓글만 안내 후 웹으로)·링크 복사·알림 끄기(Stop notifications: 현재 사용자를 작업 팔로워에서 제거하고 토스트 표시, `me` 없을 때만 웹 폴백)·삭제는 앱에서. 삭제는 웹처럼 되돌리기 토스트(5초)가 떠 있는 동안 미뤘다가 보낸다(지운 댓글을 되살리는 API 는 없다). 👀·🙌·반응 추가는 공개 API 가 없어 그 댓글을 브라우저로 연다. 다른 사람의 반응 알약은 보이기만 한다. 대댓글은 부모 댓글 아래에 들여쓰기·세로선으로 묶어 오래된 순으로 보여준다 |
| 담당자 옆 섹션 ▾ | 내 작업 섹션 목록 → 옮기기 | 같음 |

## 수신함
| 동작 | 웹 결과 | asana-ui |
|---|---|---|
| 카드 | 같은 작업의 알림은 한 카드(최신 활동), 안 읽음 파란 점, 위에 "■ 프로젝트 이름" | 같음(알림은 프로젝트를 비워 줘서 데몬이 작업별로 한 번 조회, 10분 캐시 — 처음 열 때 몇 초 더 걸림) |
| 댓글 속 멘션 | "@이름" 알약 | "@이름" 글자(데몬이 html_text 에서 평문을 만든다) |
| Filter | 빠른 필터: Mentioned · Assigned to me · Assigned by me · Unread only · For me · From(자주 보낸 3명), "Filters: N" | 같음(받아 둔 알림에서 거름). Add filter 없음 |
| Sort / Density | Newest·Oldest / Detailed·Compact | 같음 |
| ⋯ | Inbox AI summary · Expand notifications · Archive all | 펼치기는 앱에서, AI·모두 보관은 브라우저(보관 API 없음) |
| 탭 | Activity · Bookmarks · Archive · @Mentioned | 모두 앱. Bookmarks·Archive 는 공개 API 가 없어 **이 PC 에만** 저장(카드 hover 의 북마크·보관), 탭 위에 안내 문구 |
| 트레이 | (맥 앱: Dock 아이콘·배지) | 시스템 트레이(StatusNotifierItem): 누르면 창 열기, 메뉴 = 창 열기 · 수신함(안 읽은 수) · 새 작업 · 종료, 안 읽은 알림이 있으면 아이콘에 빨간 점·제목 "Asana Unofficial (N)". 아이콘은 앱 고유 그림(Asana 로고 아님) |
| 창 닫기(닫기 버튼·Ctrl+Shift+W) | (웹: 탭이 닫힘. 맥 앱의 동작은 재지 않음) | 트레이 아이콘이 떠 있으면 창만 닫고 앱은 트레이에 남는다: 수신함 알림과 빨간 점이 이어지고, 트레이 아이콘·메뉴, 알림 누르기, 앱 다시 실행으로 창이 돌아온다(보던 탭 그대로, 화면은 새로 읽음). 저장 안 된 수정은 닫기 전에 보낸다. 끄기는 Ctrl+Q·트레이 메뉴 "종료". 트레이가 없거나(바가 꺼짐 포함) 연결 전 화면이면 창 닫기 = 끄기 |
| 새 알림 | 데스크톱 알림·Dock 배지(맥 앱) | 앱이 켜져 있는 동안(데몬이 수신함 변화를 SSE 로 알림) 새 안 읽은 알림을 데스크톱 알림(notify-send)으로, 넷 이상이면 묶어서. 사이드바 Inbox 옆에 안 읽은 카드 수. `ASANA_UI_NOTIFY=0` 이면 끔 |
| 읽음 처리 | 카드를 열면 그 작업의 알림이 읽음 | 같음(`POST /users/me/notifications/markRead`, 실제 알림 하나로 읽음↔안 읽음 확인 후 원상태) |

## 홈
| 동작 | 웹 결과 | asana-ui |
|---|---|---|
| My tasks 위젯 탭 | Upcoming · Overdue · Completed | 같음(받아 둔 내 작업에서 거름, 완료는 최근 7일치) |
| 위젯 ⋯ | My tasks: Create task · View all my tasks · Half/Full size · Remove widget / Projects: New project · 크기 · 제거 | 같은 항목. 크기는 앱 안에서만(웹 홈 배치와 동기화 안 함), 위젯 제거는 브라우저 |
| Projects "Recents ▾" | Recents · Starred · Recommended | Recents·Starred 는 앱, Recommended 는 브라우저(추천 API 없음) |
| Create task / Browse projects / Add widgets | 위젯 안 새 작업 줄 / 프로젝트 둘러보기 / 위젯 추가 | 내 작업 새 작업 줄 / 인앱 프로젝트 전체 목록(`Projects`) / 브라우저 (Projects 위젯의 `New project`·`Create project` 는 인앱 새 프로젝트 대화상자) |
| Tasks I've assigned | 다른 사람에게 배정한 작업, This week · Upcoming · Overdue(개수) · Completed, 마감일 없는 것은 안 보임 | 같음(검색 API — 이 계정은 유료 요금제라 됨) |

## 보드·프로젝트 페이지
| 동작 | 웹 결과 | asana-ui |
|---|---|---|
| 보드 카드 | 담당자 아바타(없으면 빈 아바타), 마우스를 올리면 연필(이름 바꾸기)·마감일·좋아요 | 같음(빈 아바타 → 담당자 고르기, 마감일 → 날짜 팝오버, 연필 → 그 자리 이름 바꾸기, Enter 는 저장만) |
| 보드 카드의 프로젝트 칩 | 프로젝트 보드에서는 그 프로젝트 칩을 숨김 | 같음 |
| 보드 열 머리글 | 마우스를 올리면 ⇤(열 접기) · + · ⋯, 이름을 누르면 이름 바꾸기, 접은 열은 좁은 세로 띠 | 같음(⋯ 메뉴는 목록 섹션 메뉴와 같은 항목, 문구만 "열") |
| 프로젝트 제목 ▾ | Edit project settings · Manage permissions · Set color & icon › · Copy project link · Duplicate · Save as template · Add to portfolio · Create table · Import › · Export or sync › · Archive · Delete project | 같은 항목. 설정(이름·소유자·마감일·설명)·권한(멤버·공개 범위)·색과 아이콘·링크 복사·복제(끝나면 새 프로젝트로)·템플릿 저장·포트폴리오 추가·가져오기(로컬 CSV 파일 선택기 → 최대 200행 생성 + 완료 토스트)·보관·삭제는 앱에서, Export or sync › 의 CSV 저장(포털 저장 창)·인쇄(인쇄용 화면을 브라우저 인쇄 창으로)는 앱, 표 만들기·시트 동기화와 설정의 의존 관계·일정·알림 탭은 브라우저 |
| 즐겨찾기 ☆ | 즐겨찾기(사이드바 Starred) | Asana 즐겨찾기는 그대로 보이고(해제는 브라우저), 그 밖의 프로젝트는 ☆·사이드바 우클릭으로 **이 PC 즐겨찾기**에 넣고 뺀다(Starred 에 "· PC") |
| 제목 옆 ☆ · 상태 | 즐겨찾기 · "● On track" 칩(없으면 Set status) → 상태 업데이트 | 상태 칩·상태 업데이트 대화상자(5가지 상태·제목·요약)는 앱, ☆ 는 브라우저(즐겨찾기 API 없음) |
| Share | 멤버·초대·볼 수 있는 사람 | 공유 대화상자(멤버 추가·빼기, 공개 범위 나만·팀·워크스페이스) |
| Customize | 커스텀 필드·태스크 템플릿·자동화(Rules)·양식(Forms) | 인앱 Customize 대화상자(프로젝트 커스텀 필드 조회·제거·워크스페이스 필드 추가·새 필드 `text\|number\|date` 생성, 태스크 템플릿 클릭 시 작업 생성 후 패널 열기; 자동화·양식은 하단 버튼으로 브라우저 폴백) |
| 보기 탭 | Overview · List · Board · Timeline · Dashboard · Calendar · Messages · Knowledge · + | 같은 탭. Overview·List·Board·Timeline(시작~마감 막대, 날짜 없음 목록)·Dashboard(숫자·막대)·Calendar(주간/월간 달력)는 앱, Messages·Knowledge·+ 는 브라우저 |
| 내 작업 제목 ▾ | Add tasks via AI · Add tasks via email · Sync/Export › | 같은 항목 + 앱의 CSV 저장·인쇄, 나머지는 브라우저(API 없음) |
| 프로젝트 기본 필터 | 없음(완료 작업도 보임) | 같음(내 작업만 기본 Incomplete) |

## 셸(탑바·사이드바·레일)
| 동작 | 웹 결과 | asana-ui |
|---|---|---|
| Create | Task · Project · Page · Message · Team · Portfolio · Goal · AI Teammate · Table · Invite | 같은 항목. Task·Project(이름·팀·기본 보기·공개 범위·설명)·Team(이름·공개 범위·설명)·Portfolio·Goal·Invite(이메일·워크스페이스/팀 선택) 는 앱 대화상자, 나머지는 브라우저 |
| 사이드바 Projects | 전체 프로젝트 목록 페이지 | 인앱 프로젝트 전체 목록(`Projects`: 검색/필터·색 아이콘·팀·소유자·상태 배지·`+ 새 프로젝트`) |
| 사이드바 Portfolios · 개별 포트폴리오 | 포트폴리오 목록·상세 페이지 | 인앱 포트폴리오 목록(`Portfolios`: `+ 새 포트폴리오`·새로고침) 및 상세(`Portfolio`: 소유자·상태·항목 클릭 이동·`+ 프로젝트 추가`·`×` 제거, 402/403 오류 시 안내와 브라우저 열기 버튼) |
| 사이드바 Teams · 개별 팀 | 팀 Overview 페이지 | 인앱 팀 Overview(`Team`: 팀 이름·공개 범위 배지·팀 소개·멤버 목록 및 `×` 제거·`+ 멤버 초대`·팀 프로젝트 목록 클릭 이동·`+ 새 프로젝트` 시 해당 팀 기본 선택) |
| 사이드바 Work "+" | New project · New portfolio | 모두 앱 대화상자(`New project`·`New portfolio`) |
| 사이드바 프로젝트 우클릭 | Share project · Open in new tab · Copy link · Set color & icon › · Remove from starred · Add to portfolio | 같음(Asana 즐겨찾기 해제만 브라우저) + Work 프로젝트는 "위로·아래로 옮기기(이 PC)" — 웹 배치는 API 로 읽고 쓸 수 없어 이 PC 순서로 |
| 도움말 ? | Help & getting started 창(도움말·지원·개인정보·앱 연동·단축키·데스크톱 앱) | 같은 항목 메뉴(외부 도움말 사이트로) |
| 프로필 아바타 | 이름·이메일, Set out of office · My organization · Invite · Profile · Settings · Add another account · Log out | 로그아웃 빼고 같음(앱은 토큰을 써서 로그아웃 개념이 없음). Profile(`Page::Profile`)·Invite·Settings(`Ctrl+,`)·단축키(`Ctrl+/`)는 앱, 나머지는 브라우저 |
| 프로젝트 목록 | 비어 있는 "Untitled section" 숨김(보드는 보임) | 같음 |


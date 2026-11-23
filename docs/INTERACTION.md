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
| 탑바 검색 / Ctrl+K | 572 폭 드롭다운, 필터 칩, Recents·그룹, 일치 굵게, Enter=전체 결과 | 구현(전체 결과는 유료 API 라 웹으로) |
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
| 섹션 ⋯ 메뉴 | Add automation to section › · Rename section · Add section ›(위·아래) · Duplicate section · Expand or collapse groups › · Hide all empty groups · Delete section(빈 섹션만, 기본 섹션은 비활성) | 같은 항목을 펼친 목록으로(› 하위 메뉴 대신 "위에/아래에 섹션 추가", "모두 펼치기/접기"). 자동화·복제는 공개 API 가 없어 브라우저로 연다 |
| 열 머리글 ▾ | Sort ›(오름·내림) · Filter · Group › · Add column · Move column ›(왼쪽·오른쪽) · Hide column. 이름 열은 정렬만 | 같음(› 대신 펼친 항목). 협업자·공개 범위 열은 정렬·그룹 없음 |
| 행의 좋아요 수 | 내가 누른 작업은 파란 꽉 찬 엄지 | 같음 |
| 행의 하위 작업 수 | 미완료 하위 작업만 센다(모두 완료면 ▸ 도 없음) | API `num_subtasks` 는 완료 포함 — 맞추려면 작업마다 하위 작업 조회가 필요해 하지 않음 |
| 행의 댓글 수·첨부 수 | "2 ○" · "1 📎" | 공개 API 에 없음 — 표시 안 함 |
| 필터·정렬·그룹 저장 | 웹은 저장된 보기(서버)에 남는다 | 앱은 목록마다 `~/.config/asana-desktop/views.json` 에만 저장 — 웹과 동기화하지 않음 |

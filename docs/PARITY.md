# 화면 일치도 체크리스트

기준: Chrome 의 app.asana.com(한국어, 라이트)과 맥 Asana.app 2.11.1. 검수 때 각 항목을 실제 화면과 나란히 보고
"검수" 칸을 `OK` 또는 `차이: …` 로 채운다. **추정** 은 화면을 보지 못하고 정한 값이라 우선 확인 대상이다.
캡처 방법은 AGENTS.md "검증" 참조(`ASANA_UI_SHOT`).

## 1. 화면 범위

### 구현됨
홈, 내 작업(목록·보드), 프로젝트(목록·보드), 수신함(활동), 태스크 상세 패널, 데스크톱 탭 바, 탑바, 사이드바.

### 공개 API 는 있으나 아직 안 만듦 (다음 작업 후보 — 지금은 브라우저로 연다)
| 화면 | 근거 API |
|---|---|
| 포트폴리오 목록·항목 | portfolios, portfolio items |
| 목표 목록·상세 | goals, goal relationships, time periods |
| 프로젝트 개요 | project brief, status updates |
| 프로젝트 타임라인·캘린더, 내 작업 캘린더 | start_on/due_on, dependencies |
| 프로젝트·내 작업 파일 | attachments(parent=project) |
| 팀 페이지 | teams, team projects |
| 검색 타이프어헤드 | /workspaces/{gid}/typeahead (태스크 전체 검색은 유료 플랜 전용) |
| 하위 작업 추가, 담당자·마감일 편집, 좋아요 표시 | tasks/subtasks, task update (좋아요 쓰기는 API 없음) |
| 알림 읽음 처리 | "Mark notifications as read" — 경로 미확인, 데몬은 501 |

### 공개 API 없음 (브라우저로 연다)
보고·대시보드(universal reporting), 프로젝트 메시지, 수신함 보관함, 좋아요 쓰기, AI 기능, 팀원 초대.

## 2. 셸

| 항목 | 현재 구현 | 출처 | 검수 |
|---|---|---|---|
| 탭 바 높이·탭 폭·구분선·비활성 투명도 | 40px, 200/64px, 1px border-strong, opacity .5 | 맥 앱 CSS (확정) | |
| 탑바 높이 | 48px | 추정 | |
| 생성 버튼 | 흰 알약 + 코랄 원형 + | 토큰 확정, 모양 추정 | |
| 검색창 폭·모양 | 최대 640px, radius 16 | 추정 | |
| 사이드바 폭·항목 높이 | 240px, 32px, radius 6 | 추정 | |
| 사이드바 그룹 머리글 | chevron + 14px medium + "+" | 추정 | |
| 본문 카드 | 흰 배경, radius 8, 1px nav-border, 우·하 8px 여백 | 추정 | |
| 폰트 | Liberation Sans + Noto Sans CJK KR | 추정 (Chrome 이 Helvetica→Nimbus Sans 로 고를 수 있음. 검수 때 DevTools Computed 의 렌더 폰트 확인) | |
| 색 | 맥 앱 CSS 토큰(라이트 :root, 다크 theme--darkMode) | 확정 | |

## 3. 맥 앱 단축키 (번들 main/index.js 메뉴 템플릿에서 추출, CmdOrCtrl → Ctrl)

라벨↔단축키 짝은 메뉴 배열 순서로 추정했다.

| 동작 | 맥 | 이 앱 |
|---|---|---|
| 새 탭 / 탭 닫기 / 닫은 탭 다시 열기 | Cmd+T / Cmd+W / Cmd+Shift+T | 구현 |
| 다음·이전 탭 | Ctrl+Tab, Ctrl+PgDn, Cmd+Alt+→, Cmd+} / 반대 | 구현 |
| 탭 왼쪽·오른쪽으로 이동 | Ctrl+Shift+PgUp / PgDn | 구현 |
| N번째 탭 / 마지막 탭 | Cmd+1‥8 / Cmd+9 | 구현 |
| 뒤로 / 앞으로 | Cmd+[ , Cmd+← / Cmd+] , Cmd+→ | 구현 (입력 칸이 키를 소비하면 무시) |
| 새로고침 / 강력 새로고침 | Cmd+R / Cmd+Shift+R | Ctrl+R 만 (데몬 캐시 TTL 때문에 즉시 최신이 아닐 수 있음) |
| 확대 / 축소 | Cmd+= , Cmd+Shift+= / Cmd+- , Cmd+Shift+- | 구현 (+ Ctrl+0 원래대로) |
| 페이지 링크 복사 | Cmd+Shift+L | 구현 |
| 찾기 | Cmd+F | 검색창 포커스 |
| 새 창 | Cmd+N | 새 프로세스 |
| 창 닫기 | Cmd+Shift+W | 구현 |
| 환경설정 | Cmd+, | 없음 |
| 실행 취소 / 다시 실행, 서식 없이 붙여넣기 | Cmd+Z / Cmd+Shift+Z, Cmd+Alt+Shift+V | 입력 위젯 기본 동작에 맡김 |
| 개발자 도구 | Cmd+Alt+I | 해당 없음 |

그 밖의 맥 앱 셸 동작: 탭 세션 복원(구현, 항상 복원 — 맥 앱은 복원 여부를 묻는 배너), 트레이·배지·알림음(Chime/Cowbell/Funky/Speech, 미구현).

## 4. 내 작업

| 항목 | 현재 구현 | 검수 |
|---|---|---|
| 헤더: 아바타 36 + 제목 20px semibold + chevron | 추정 | |
| 뷰 탭: 목록·보드·캘린더·대시보드·파일 (+) | 캘린더 이후는 브라우저 (URL /0/<목록 gid>/<뷰> 는 추정) | |
| 툴바: 파란 "작업 추가" + 필터·정렬·그룹·옵션 | 필터 등은 아직 동작 없음 | |
| 그리드 열: 이름 / 마감일 120 / 협업자 120 / 프로젝트 160 / 작업 공개 범위 160 | 추정. 협업자 열은 비어 있음 | |
| 행 37px, 섹션 머리글 16px semibold | 추정 | |
| 마감일 색: 지남=danger, 오늘·내일=success | 추정 | |
| 프로젝트 칩 | customization-surface-*-secondary 토큰, 구 색 이름 매핑은 추정 | |
| 완료한 작업 | 새로고침 전까지 체크된 채 남김 | |

## 5. 태스크 패널

| 항목 | 현재 구현 | 검수 |
|---|---|---|
| 툴바: 완료로 표시 + 좋아요·첨부·하위작업·링크·확장·더보기·닫기 | 좋아요·하위작업·더보기는 동작 없음 | |
| 제목 24px semibold, 필드 라벨 120px 12px | 추정 | |
| 설명 | 서식(html_notes) 있으면 읽기 전용 + 브라우저 편집 링크 | |
| 활동 | 시스템 활동 문구는 API 가 영어로만 준다 | |

## 6. 쓰기 경로 상태

2026-11-24 실제 계정에서 데몬 소켓 경유로 검증(비공개 테스트 작업을 만든 뒤 삭제): 생성(요청 섹션에 들어감), 완료/해제, 이름 변경,
설명 저장(특수문자 포함 평문 → html_notes 는 이스케이프된 평문), 댓글, 변경 후 내 작업 캐시 무효화 — 모두 정상.
UI 버튼을 눌러 보는 클릭 검증은 아직 하지 않았다(캡처 순회는 화면 상태만 확인).

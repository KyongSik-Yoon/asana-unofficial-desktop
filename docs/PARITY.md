# 화면 일치도 체크리스트

기준: Chrome 의 app.asana.com(이 계정은 **영어** UI, 라이트)과 맥 Asana.app 2.11.1.
검수 방법: 전용 프로필 Chrome 을 CDP(127.0.0.1:9222)로 열어 뷰포트를 asana-ui 본문과 같은 1896×990 으로 맞추고,
DOM 실측(getBoundingClientRect·getComputedStyle)과 스크린샷을 asana-ui 캡처(헤드리스 출력 + grim)와 나란히 비교한다.

## 2026-11-25 1~3단계 정밀 비교·개선 요약

- **데이터·API 정확도**: 커스텀 작업 상태 전체 옵션 조회·인앱 변경(`custom_type_status_option`), 프로젝트 커스텀 필드 정의/값 목록 열 및 패널 인라인 편집(`enum`·`multi_enum`·`text`·`number`·`date`), 인라인 이미지 `<img data-asana-gid>` 분리 렌더링(첨부 목록 중복 제거), 프로젝트 `privacy_setting` 기반 공개 범위, 내 작업 하위 작업 `parent_projects`, `my_section_gid` 분리 보존, `dependents`(후행 작업) 조회·편집, 태그 색상·즉시 생성(`POST /v1/tags`), `GET /v1/projects/{gid}/overview`, `?refresh=1` 캐시 우회(`Ctrl+R`), `completed=all` 및 90일 완료 범위, Events API `has_more` 루프.
- **화면·상호작용**: 수신함 반화면 상단 전체 폭 헤더 + 멀티 알림/번들 카드 + 서식 댓글·멘션 알약·`See more`·인라인 `👍`·안 읽음 처리, 프로젝트 `Overview` 앱 내 뷰 + 팀 브레드크럼·멤버 아바타·파란 `Share`·커스텀 작업 추가 버튼, 캘린더 주간 기본/월간 전환·`No date` 사이드바·기간 막대·`+N more` 팝오버, 타임라인 섹션 트리·오늘 선·줌·`No date`, 대시보드 완료 비율·14일 완료 추이·프로젝트 분포, 시작일·마감 시각 피커, 설명/댓글 수정 서식 도구줄, 이모지/감사 피커, 다중 선택 바 팝오버(섹션·프로젝트·일괄 완료), 검색 필터·커스텀 상태 배지·`↑/↓` 키보드 탐색, 사이드바 포트폴리오·팀·동적 말줄임표·아이콘 선택, 인앱 설정(`Ctrl+,`)·단축키 모달·워크스페이스 전환.

## 2026-11-24 검수 결과 요약

- 셸·내 작업 목록·보드·홈·수신함·태스크 패널을 웹 실측 치수로 다시 만들었다(아래 표의 값은 모두 실측).
- 쓰기: 앱에서 생성→제목 수정→설명→댓글→완료 후 웹 화면에서 그대로 보임을 확인. 반대로 웹에서 댓글·완료 해제를 하자
  열려 있던 앱 패널이 새로고침 없이 갱신(Events API→SSE). 테스트 작업은 매번 삭제.
- 같은 날 두 번째 세션: 목록 툴바·머리글·섹션 메뉴, 태스크 패널(⋯·승인·비공개 띠·하위 작업·프로젝트·태그·의존 관계·
  협업자·첨부·멘션), 수신함 툴바, 홈 위젯 탭을 웹과 눌러 보며 채웠다(INTERACTION.md).
- 이어서 API 로 직접 하거나 우리 방식으로 대신 만든 것: 프로젝트 설정·공유·상태·복제, 행 숫자, 수신함 프로젝트 이름,
  캘린더·타임라인·대시보드, CSV·인쇄, 후속 작업, 데스크톱 알림·트레이(README "브라우저로 여는 것" 참고).
- 남은 차이: 사이드바 "Work" 묶음은 웹 배치를 읽을 수 없어 이 PC 순서, 즐겨찾기·수신함 보관·북마크·필터 보기는 이 PC 에만,
  댓글 칸의 멘션은 "@이름" 글자(보낸 뒤 웹에서는 알약), 웹 탑바 오른쪽의 조직 로고·AI 버튼, 편집기는 표시 문법 + 입력 중 서식(기호는 흐리게 남음, WYSIWYG 아님),
  보드·프로젝트 페이지·셸 메뉴도 같은 날 웹과 대조해 채웠다.

## 1. 화면 범위

### 구현됨
홈, 내 작업(목록·보드·캘린더·대시보드), 프로젝트(개요·목록·보드·타임라인·대시보드·캘린더), 전체 프로젝트 목록, 포트폴리오 목록·상세, 팀 페이지, 사용자 프로필, 검색 타이프어헤드·전체 검색 결과, 수신함(활동·북마크·보관·@멘션), 태스크 상세 패널(인앱 풀스크린 토글 포함), 데스크톱 탭 바, 탑바, 사이드바.

### 공개 API 는 있으나 아직 안 만듦 (다음 작업 후보 — 지금은 브라우저로 연다)
| 화면 | 근거 API |
|---|---|
| 목표 목록·상세 | goals, goal relationships, time periods |
| 프로젝트·내 작업 파일 탭 | attachments(parent=project) |

### 공개 API 없음 (브라우저로 연다)
보고·대시보드(universal reporting), 프로젝트 메시지, 수신함 보관함·북마크, AI 기능, 팀원 초대, 공개 전환(Make public),
후속 작업·중복 병합, 섹션 복제·자동화.

## 2. 셸

| 항목 | 현재 구현 | 출처 | 검수 |
|---|---|---|---|
| 탭 바 높이·탭 폭·구분선·비활성 투명도 | 40px, 200/64px, 1px border-strong, opacity .5 | 맥 앱 CSS (확정) | |
| 탑바 높이 | 48px | 추정 | |
| 생성 버튼 | 흰 알약 + 코랄 원형 + | 토큰 확정, 모양 추정 | |
| 검색창 폭·모양 | 최대 640px, radius 16 | 추정 | |
| 검색·멘션·고르기의 입력 중 조회 | 입력이 200ms 멈춘 뒤 마지막 검색어만 조회(글자마다 조회하지 않음) | 추정(웹의 지연 미실측) | API 호출 수를 줄이려는 값 |
| 고르기·멘션에서 글자를 치고 바로 Enter | 그 검색어의 결과가 온 뒤에 고른다(이전 검색어의 목록에서 고르지 않음). 더 치면 취소, 조회 실패면 아무것도 고르지 않음 | 추정(웹의 동작 미실측) | 엉뚱한 사람이 담당자·협업자·멘션이 되지 않게 하는 값 |
| 제목·설명을 고치고 바로 끄기·창 닫기(Ctrl+Q·트레이 종료, 닫기 버튼·Ctrl+Shift+W) | 떠나기 전에 저장을 보내고 결과를 받은 뒤 끄거나 트레이로 숨는다. 저장이 실패하면 오류를 보이고 남고, 한 번 더 하면 떠난다 | 추정(웹에서 탭을 닫을 때의 동작 미실측) | 자동 저장이 입력 2초 뒤라 그 사이에 끄면 수정이 사라지던 것을 막는 값. `ASANA_UI_SCENARIO=quit`·`hide` 로 확인 |
| 사이드바 폭·항목 높이 | 240px, 32px, radius 6 | 추정 | |
| 사이드바 그룹 머리글 | chevron + 14px medium + "+" | 추정 | |
| 본문 카드 | 흰 배경, radius 8, 1px nav-border, 우·하 8px 여백 | 추정 | |
| 폰트 | IBM Plex Sans KR(라틴·한글, 내장), 고정폭 JetBrains Mono(내장) | 의도적으로 웹과 다름 — 한글·라틴 가독성과 미설치 환경 폴백 튐 방지를 위해 바이너리에 직접 내장(SIL OFL 1.1). | |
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
| 새로고침 / 강력 새로고침 | Cmd+R / Cmd+Shift+R | 구현 (`Ctrl+R` 로 `?refresh=1` 캐시 우회) |
| 확대 / 축소 | Cmd+= , Cmd+Shift+= / Cmd+- , Cmd+Shift+- | 구현 (+ Ctrl+0 원래대로) |
| 페이지 링크 복사 | Cmd+Shift+L | 구현 |
| 찾기 | Cmd+F | 검색창 포커스 |
| 새 창 | Cmd+N | 새 프로세스 |
| 창 닫기 | Cmd+Shift+W | 구현 (트레이가 있으면 창만 닫고 트레이에 남는다, 없으면 끈다 — INTERACTION.md) |
| 환경설정 | Cmd+, | 구현 (인앱 설정 모달: 테마·언어·단축키) |
| 실행 취소 / 다시 실행, 서식 없이 붙여넣기 | Cmd+Z / Cmd+Shift+Z, Cmd+Alt+Shift+V | 입력 위젯 기본 동작에 맡김 |
| 개발자 도구 | Cmd+Alt+I | 해당 없음 |

그 밖의 맥 앱 셸 동작: 탭 세션 복원(구현, 항상 복원 — 맥 앱은 복원 여부를 묻는 배너), 트레이·배지(구현 — INTERACTION.md), 알림음(Chime/Cowbell/Funky/Speech, 미구현).

## 4. 내 작업

| 항목 | 현재 구현 | 검수 |
|---|---|---|
| 헤더: 아바타 36 + 제목 20px semibold + chevron | 추정 | |
| 뷰 탭: 목록·보드·캘린더·대시보드·파일 (+) | 캘린더 이후는 브라우저 (URL /0/<목록 gid>/<뷰> 는 추정) | |
| 툴바: 파란 "작업 추가" + 필터·정렬·그룹·옵션 | 필터·정렬·그룹·옵션(열 보이기)·작업 추가 ▾ 구현(INTERACTION.md) | 2026-11-24 웹 패널과 나란히 비교 |
| 그리드 열: 이름 / 마감일 120 / 협업자 120 / 프로젝트 160 / 작업 공개 범위 160 | 추정. 협업자 열은 비어 있음 | |
| 행 37px, 섹션 머리글 16px semibold | 추정 | |
| 마감일 글자·색·줄바꿈 | 웹 실측 규칙 그대로(§9). 패널은 날짜 규칙만 공유(시각·모양 추정) | 2026-12-10 웹 실측 |
| 프로젝트 칩 | customization-surface-*-secondary 토큰, 구 색 이름 매핑은 추정 | |
| 완료한 작업 | 새로고침 전까지 체크된 채 남김 | |

## 5. 태스크 패널

| 항목 | 현재 구현 | 검수 |
|---|---|---|
| 툴바: 완료로 표시(승인 작업은 승인 버튼 셋) + 협업자·공유·좋아요·링크·확장·더보기·닫기 | 좋아요·⋯ 메뉴·협업자 "+"·인앱 전체화면 확장(`Tab+X`) 동작(INTERACTION.md). 공유는 브라우저 | 2026-11-24 웹 패널과 나란히 비교 |
| 제목 24px semibold, 필드 라벨 120px 12px | 추정 | |
| 설명·댓글 | 서식(html_notes/html_text)을 굵게·기울임·코드·링크·목록·제목·인라인 이미지로 그림. 일반 서식은 인앱 편집 + 입력 중 실시간 서식, 표·중첩 목록 등 손실 요소가 있는 경우 읽기 전용 + 브라우저 편집 링크 | 인라인 코드·작업 링크 알약 스타일은 웹 실측값 |
| 활동 | 시스템 활동 문구 주요 항목은 한국어 번역(미매칭 문구는 API 영문 유지) | |
| 댓글 입력 칸 | 서식 도구 줄·글 스타일 메뉴·⋯ 메뉴·알림 받을 사람 수 | 2026-11-24 웹과 나란히 비교: 구성·순서·메뉴 항목·키캡 일치. ⋯ 메뉴 AI 항목 없음, 아래 줄 +·이모지·@·Appreciations 피커 동작 |

## 6. 쓰기 경로 상태

2026-11-24 실제 계정에서 데몬 소켓 경유로 검증(비공개 테스트 작업을 만든 뒤 삭제): 생성(요청 섹션에 들어감), 완료/해제, 이름 변경,
설명 저장(특수문자 포함 평문 → html_notes 는 이스케이프된 평문), 댓글, 변경 후 내 작업 캐시 무효화 — 모두 정상.
UI 버튼을 눌러 보는 클릭 검증은 아직 하지 않았다(캡처 순회는 화면 상태만 확인).

## 7. 호버·툴팁 (웹 실측 2026-11-30, 라이트·영어 UI)

### 모양·지연·위치
- **기본 툴팁**: 배경 `#333333`, 글자 `#f3f3f3`, `radius 4px`, `padding 8px 12px`, `12px/18px` weight 400, 긴 문구 `max_width ~174px` 줄바꿈.
- **키캡**: 배경 `#1e1e1e`, 테두리 `1px #a0a0a0`, `radius 4px`, `12px` weight 500, 좌우 `4px` 패딩, 높이 `16px`, 문구·키 사이 `4px` 간격(앱이 실제 지원하는 단축키만 표시).
- **지연**: 기본 `300ms`. 약 `500ms`(사이드바 말줄임 항목·목록 열 머리글·보드 카드 좋아요 수·패널 좋아요·패널 마감일 필드·댓글 `Add reaction`·작성창 `Add content`/`Emoji`/`At-mention`/`Appreciations`). `1000ms`(보드 카드 미완료 체크 원).
- **위치**: 기본 대상 위 가운데, 창 상단 버튼은 아래.

### 화면별 실측 반영
| 영역 | 실측 툴팁·호버 동작 | 툴팁 없음 |
|---|---|---|
| 상단바·사이드바 | 사이드바 토글 `"Hide sidebar"`(아래), 도움말 `"Help with Asana"`, Work `+` `"New project or portfolio"`, 사이드바 말줄임된 항목만 전체 이름(500ms) | 검색창(`Ctrl K` 포함), Create, 프로필 아바타, 안 잘린 사이드바 항목(배경 강조만, 호버 `⋯` 없음) |
| 홈 | 위젯 `⋯` `"Actions"`, 상태 배지(상태 이름), 빈 마감일 `"Add due date"` | 자물쇠, 작업 제목, 프로젝트 칩(말줄임 포함), My week, 완료 수, 협업자 수 |
| 목록 보기 | 행 호버 `⇅` `"Move tasks between sections"`(`Tab U`, 섹션 있는 화면만) · `>` 아이콘 `"Details"`, 완료 체크 녹색 호버, 하위작업 수 `"View subtasks"`, 상태 배지(상태 이름), 빈 마감일 `"Add due date"`, 생성일·수정일 칸 절대 시각(`"Jan 27, 2026 at 4:48pm"` 형식, 300ms — 웹 실측은 생성일 칸만), 협업자 묶음(1줄 1명), Projects 칸 `"This task is also part of these projects"`, 공개 범위 `"This task is visible to everyone in <workspace>."`, 섹션 접기 `"Collapse this group"`, 기본 열 머리글 열 이름(`Name` 제외, 500ms), 커스텀 필드 열 머리글 이름+설명 2줄(500ms), 열 추가 `+` `"Add field"`, 툴바 `▾` `"More actions"`, 필터 `×` `"Clear filters"`, 검색 `"Search this view"`, 제목 `▾` `"Actions"`, My tasks `Share` `"Share this space with teammates to let them organize your work."`, 탭 `+` `"Add tab"` | 왼쪽 드래그 손잡이, 목록 완료 체크, 펼침 삼각형·댓글/좋아요/첨부 수, 부모 링크·작업 제목, `Name` 열 머리글, 담당자 칸, 날짜가 채워진 마감일(패널을 열어 좁아진 목록에서만 측정), Add task, Filter/Sort/Group/Options (참고: 프로젝트 목록 섹션 헤더 호버는 웹에서 왼쪽 드래그 손잡이만 보였으나(필터가 켜진 목록의 한 지점만 확인) 기존 앱 버튼·툴팁은 유지) |
| 프로젝트 헤더 | 제목 `▾` `"Actions"`, 별 `"Remove from starred"` / `"Add to starred"`(300ms) | 팀 브레드크럼, Set status, Share, Customize, 멤버 아바타 묶음 |
| 보드 | 열 머리글 접기 `"Collapse group"` / `+` `"Add task"` / `⋯` `"More actions"`, 카드 연필 `"Edit"`, 미완료 체크 원 `"Mark task complete"`(1000ms), 빈 마감일 `"Add due date"`, 좋아요 수 `"<이름> liked this"`(500ms, 호버 시 지연 조회), 댓글 수 `"View comments"`(300ms) | — |
| 캘린더·타임라인 | 캘린더 `"Previous week"` / `"Next week"`, 타임라인 `"Previous period"` / `"Next period"` / `"Zoom out"` / `"Zoom in"` | Today |
| 태스크 패널 | Mark complete 호버색(`#d7fed8` / `#46a75a` / `#257137`), 협업자 묶음·`+` 모두 협업자 이름 1줄 1명(본인 `"You"`), 좋아요 `"Like this task"`(500ms), 링크 복사 `"Copy task link"`(300ms), 전체화면 `"Full screen"`(`Tab X`), `⋯` `"More"`, 닫기 `"Close"`(`Esc`), 담당자 `×` `"Remove assignee"`, 마감일 `"Due date"`(`Tab D`, 500ms), Projects `+` `"Add project"`, 프로젝트 행 호버 `×` `"Remove project"`, 하위작업 `+` `"Add subtask"`, 첨부 `+` `"Add attachment"`, 댓글 시각 절대 시각(`Nov 27, 2026 at 5:18pm`), 댓글 호버 바(`"React with :+1:"` / `"Remove :+1: reaction"`, `"React with :eyes:"`, `"Add reaction"` 500ms, `"Reply in thread"`, `"More options"`), 반응 알약 호버 `"👍 You and <이름>"`(호버 시 지연 조회, 데몬 60초 TTL 캐시·singleflight), 반응 추가 `+` `"Add reaction"`(500ms), 작성창 `"Add content"` / `"Emoji"` / `"At-mention"` / `"Appreciations"`(각 500ms) / 전송 `"Comment"` | Mark complete, Share, 담당자 이름, `"Add dependencies"` |
| 수신함 | 카드 호버 북마크 `"Add to bookmarks"`(`W`) · 보관 `"Archive"`(`E`), 우상단 `⋯` `"More actions"`, 탭 추가 `+` `"Add tab"` | Filter, Sort, Density |

### API 확인 결과 · 미측정 · 미반영 · 앱 고유
- **API 확인(읽기 라이브 확인 2026-11-30, 쓰기 미지원은 문서 확인만)**:
  - `GET /reactions?target=<story_gid>&emoji_base=<emoji>`: 읽기 라이브 확인(`200`, `users[].gid`·`name` 반환, `opt_fields=emoji,user.gid,user.name`, 페이지네이션) → 데몬 `GET /v1/stories/{gid}/reactions` + 60초 TTL 캐시·singleflight + `liked` 변경 시 무효화로 구현.
  - `GET /tasks/{gid}?opt_fields=likes.user.gid,likes.user.name`: 데몬 `GET /v1/tasks/{gid}/likes` + 60초 TTL 캐시·singleflight + 작업 변경 시 무효화로 구현(보드 카드 좋아요 수 호버 지연 조회).
  - 수신함 반응 알림(`story_reaction_added`): `notifFields` 에 `story.story.*` 추가 + 비어 있으면 `GET /stories/{gid}` (`storyMeta` 10분 TTL 캐시, `opt_fields` 필수)로 대상 댓글 인용·반응 보강(실계정 검증 예정).
  - 수신함 규칙 알림: 공개 REST API 의 `Story`/`Notification` 스키마에 규칙 이름 필드가 없어 `created_by == null` 일 때 `⚡` 아이콘 + `"Asana"` 표시로 맞춤.
  - 임의 이모지 반응 쓰기(`👀`·`🙌` 등): 공식 API 문서상 쓰기 엔드포인트 없음(읽기 전용 `GET /reactions` 만 존재, `👍` 만 `PUT /stories/{gid}` `liked`) → 기존 브라우저 폴백 유지.
  - 담당자 프로필 카드: `GET /users/{gid}`(`name`, `email`, `photo`) 는 기존 `handleUserProfile` 에 있으나, "Collaborating with you on N projects" 를 싸게 얻는 단일 API 없음 → 호버 카드 미구현.
  - 섹션 이동(`⇅` / `Tab U`): 기존 `POST /v1/tasks/{gid}/move` 재사용(새 API 불필요).
- **미측정**: 다크 테마 툴팁 색, 태그 칩, 수신함 안 읽음 점, 정렬/그룹 `×`, 홈 `My month` 달력 월 기준(추정), 홈 협업자 수 정의(공식 근거 없어 기존 유지).
- **앱에 없어 미반영**: 상단바/레일 `Invite`, `Work with Dash`(`Tab J`), 목록 검색 단축키 `Ctrl Shift G` 키캡, 하위작업 `"Filter / Sort"`(패널 하위작업 정렬 아이콘은 추가, `"Add subtask"` 생성 전 날짜·담당자 피커는 미구현), 수신함 카드 호버 `⋯`·반응 바, 보드 카드 담당자 아바타 프로필 호버 카드, 툴팁 작은 삼각 caret(iced 기본 `tooltip` 위젯 한계).
- **웹 근거 없음(앱 고유 유지)**: 탭 바 닫기(`Ctrl W`)·새 탭(`Ctrl T`)·잘린 탭 제목 툴팁, 리사이즈 경계선 호버 강조, 이 PC 즐겨찾기.


## 8. 실데이터 대조 (웹 실측 2026-11-30, 실제 계정 · 읽기만)

같은 작업·알림을 웹과 앱(`ASANA_UI_SCENARIO=audit`)에 띄워 맞춘 규칙.

- **시각**(수신함·패널 공통): 오늘 "Today at 4:01pm", 2~29일 "N days ago"(3·21·27일 확인), 30일 이상 "Oct 30"(31·81일 확인). 1시간 미만("N minutes ago")과 어제("Yesterday at …")는 이번에 못 쟀다.
- **공개 범위 띠** "This custom task is visible to <ws>.": My tasks 에서 연 패널에만. 프로젝트·수신함에서 연 같은 작업엔 없다.
- **패널 머리글**: 좋아요가 있으면 "1 👍". 협업자 아바타 3개 + 전체 수(예: 6).
- **Projects**: "Projects 1 +" 머리글, 오른쪽 돋보기는 **Search fields**(이름·값으로 필드 줄을 거르고, 검색 중엔 프로젝트 줄을 숨김). 프로젝트 줄 왼쪽 ▾ 로 필드 접기. 필드는 2:3 칸 나뉜 표. 하위 작업은 부모의 프로젝트(`parent_projects`) 중 직접 붙지 않은 것을 회색 머리글 "▾ Inherited projects ⓘ"(툴팁 "Projects that have a relationship to this task through the parent task", 누르면 접기) 아래 보이고, 직접 프로젝트가 없으면 그 위에 "No direct projects" + 필드 표를 상속 프로젝트 밑으로 들여 보인다. 개수 배지는 상속 포함(이슈 #2, 로컬 시각 검증 필요 — "No direct…" 문구 끝은 웹 캡처에서 가려져 추정).
- **댓글**: Comments 탭은 최신 3개 + "N more comments". "created this task" 줄은 Comments 탭에도 있다.
- **하위 작업**: 빈 마감일·담당자 원과 ">" 는 줄에 올렸을 때만 보인다. "Add subtask" 는 작은 회색 글씨.
- **수신함**: 묶음 수 배지 없음. 아바타 배지는 반응=이모지, 단독 댓글=말풍선, 완료=초록 ✓. 스레드 카드 아바타는 첫 댓글 작성자. 머리글은 나도 실명으로 맨 뒤에 넣고 "david, Ryan, and 1 other".
- **API 로 못 맞춘 것**: 규칙 알림의 규칙 이름(story `created_by` 가 null, 문구는 "Asana changed …"). 홈 협업자 수(웹 1명의 정의를 알 수 없음, 툴팁·목록 없음). 멘션 알약 아바타. 하위 작업 입력 줄의 마감일·담당자(생성 전 값을 받으려면 subtasks POST 계약 확장 필요).

## 9. 마감일 표시 (웹 실측 2026-12-10 목 23:08 KST, 라이트·영어 UI, 내 작업 목록·보드)

비공개 시험 작업 35개(`[asana-desktop 테스트] …`)를 만들어 재고 지웠다. 목록과 보드 카드는 같은 글자를 쓴다(보드는 칸이 넓어 한 줄).

| 시작 | 마감 | 웹 표시 | 색 |
|---|---|---|---|
| – | 오늘 | `Today` | 초록 |
| – | 내일 | `Tomorrow` | 초록 |
| – | 어제 | `Yesterday` | 빨강 |
| – | +2일(토) / +6일(수) | `Saturday` / `Wednesday` | 기본 |
| – | +7일 | `Dec 17` | 기본 |
| – | −2일 | `Dec 8` | 빨강 |
| – | 다른 해 | `Jan 19, 2027` / `Dec 24, 2025`(빨강) | 기본 |
| – | 오늘 17:00 (지남) / 09:05 (지남) | `Today 5:00pm` / `Today 9:05am` | 빨강 |
| – | 오늘 23:55 (아직) | `Today 11:55pm` | 초록 |
| – | 내일 10:00 | `Tomorrow 10:00am` | 초록 |
| – | 어제 10:00 / 토 10:00 / 12-22 09:00 / 2027-01-19 10:00 | `Yesterday` / `Saturday` / `Dec 22` / `Jan 19, 2027` (시각 없음) | 빨강 / 기본 |
| 12-12 | 12-16 | `Dec 12 – 16` | 기본 |
| 12-20 | 12-24 | `Dec 20 – 24` | 기본 |
| 11-28 | 12-16 | `Nov 28 – Dec 16` | 기본 |
| 12-09(어제) | 12-11(내일) | `Dec 9 – 11` | 초록 |
| 12-01 | 12-09(어제) | `Dec 1 – 9` | 빨강 |
| 12-07 | 오늘 | `Dec 7 – Today` | 초록 |
| 오늘 | 12-14 | `Today – Dec 14` | 기본 |
| 오늘 | 내일 | `Today – Dec 11` | 초록 |
| 오늘 | 오늘 | `Today` | 초록 |
| 12-07 | 12-14 17:30 | `Dec 7 – 14` (시각 없음) | 기본 |
| 12-07 | 오늘 23:50 | `Dec 7 – Today 11:50pm` | 초록 |
| 오늘 | 내일 10:00 | `Today – Dec 11 10:00am` | 초록 |
| 2026-10-31 | 2027-01-19 | `Oct 31, 2026 – Jan 19, 2027` | 기본 |
| 2027-01-05 | 2027-01-19 | `Jan 5, 2027 – Jan 19, 2027` | 기본 |
| 2027-01-05 | 2027-02-19 | `Jan 5, 2027 – Feb 19, 2027` | 기본 |
| 2025-12-20 | 2026-12-24 | `Dec 20, 2025 – Dec 24, 2026` | 기본 |
| 2026-12-01 | 2027-12-10 | `Dec 1, 2026 – Dec 10, 2027` | 기본 |
| 2025-11-20 | 2025-12-24 | `Nov 20, 2025 – Dec 24, 2025` | 빨강 |
| 2025-12-20 | 오늘 | `Dec 20, 2025 – Today` | 초록 |

읽어 낸 규칙:

- **한 날짜**: 오늘·내일·어제는 낱말, +2~+6일은 요일, 그 밖은 `Mon D`, 올해가 아니면 `Mon D, YYYY`.
- **범위**: 끝점이 오늘이면 `Today`. 그 밖의 끝점은 항상 날짜(내일·어제·요일 낱말을 쓰지 않는다). 두 끝점 중 하나라도 올해가 아니면 `Today` 가 아닌 끝점 모두에 연도. 둘 다 올해·같은 달이고 시작이 `Today` 가 아니면 끝은 날짜 숫자만. 시작=마감이면 한 날짜.
- **시각**: 마감이 오늘·내일일 때만 붙인다(` 5:00pm`, 쉼표 없음). 범위에서도 같다.
- **색**: 기본 `--color-text`(#050505, 약한 글자색이 아님), 지남 `--color-danger-text`, 오늘·내일 `--color-success-text`. 시각이 있으면 그 시각이 지난 순간부터 빨강. 범위는 마감 기준.
- **글자**: 12px(이름 칸만 14px). 목록 칸 120px, 칸 여백 좌우 4px, 글자는 칸 왼쪽에서 8.6px. 줄 높이 14px.
- **목록에서 긴 범위**: 말줄임하지 않고 두 줄로 접는다. 첫 줄 시작 날짜, 둘째 줄 `– 끝`. 120px 칸에서 `Nov 28 – Dec 16`(89px)·`Tomorrow 10:00am`(103px)은 한 줄, `Dec 7 – Today 11:50pm`·연도가 붙은 범위는 두 줄.
- **못 잰 것**: 태스크 패널의 마감일(뒤에 숨은 탭에서는 패널이 자리표시자에서 멈춘다), 한국어 UI 의 표기, 패널 하위 작업 줄.

## 10. 다크 테마 토큰 (웹 실측 2026-12-10)

웹은 `prefers-color-scheme: dark` 규칙 안에 다크 값을 둔다(계정 설정을 바꾸지 않고 스타일시트에서 읽음). `ui/src/theme.rs` `Palette::DARK` 의 47개 토큰과 값만 대조했다(화면별로 어느 토큰을 쓰는지는 대조하지 않음).

- **같음**: 43개. 프로젝트·태그 색 표(`CUSTOM_COLORS`) 16색 × (아이콘 바탕, 칩 바탕·글자 라이트/다크) 80개 값도 모두 같다.
- **달라서 고친 것**: `--color-button-creation-background` 웹 `#ff584a`(앱은 흰색이었다), `--color-button-creation-icon` 웹 `#f3f3f3`(앱 `#1e1e1e`), `--color-shadow-large` 웹 `#00000042`(앱은 0.5), `--color-button-background-secondary-hover` 웹 `#1e1e1e`(앱 `#262626`).
- **보조 버튼 호버**: 웹은 라이트에서 바탕 `#f3f3f3` + 테두리 `#c6c6c6`, 다크에서 바탕 그대로 + 테두리 `#505050`(`--color-button-border-secondary-hover`). 앱 `secondary_style` 이 같은 값을 쓴다.
- **만들기 버튼 호버**(버튼에 걸린 규칙에서 읽음): 바탕 `--color-navigation-background-strong`(라이트 `#eaeaea`, 다크 `#333`), 테두리 `--color-navigation-border-hover`(라이트 `#aaa`, 다크 `#505050`). 앱도 같게 고쳤다. 호버 화면은 찍지 못해 눈으로 대조하지는 못했다.
- **일부러 다르게 둔 것**: `--color-selected-text` 웹 `#6ca0f8`, 앱 `#8ab4f8`(대비 AAA 를 맞추려는 선택).
- **못 잰 것**: 도움말 `?` 버튼·검색 "브라우저로 열기"·패널 상태 칩의 호버 바탕(예전 색 그대로 둠).

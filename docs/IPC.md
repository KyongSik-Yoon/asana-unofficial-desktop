# asanad ↔ asana-ui IPC 계약

전송: Unix 도메인 소켓 위 HTTP/1.1 + JSON. 소켓 경로는 `$ASANA_DESKTOP_SOCKET`(데모 등), 없으면 `$XDG_RUNTIME_DIR/asana-desktop.sock`
(그것도 없으면 `~/.config/asana-desktop/daemon.sock`). 권한 0600. 오류는 `{"error": "...", "status": <asana http status>}` 와 해당 HTTP 코드.

시각은 RFC3339 문자열, 날짜는 `YYYY-MM-DD`. 빈 값은 필드 생략이 아니라 `null`/`""`/`[]`.

## 공통 타입

```
Ref        { gid, name }
UserRef    { gid, name, photo: string|null }            // photo = image_60x60 URL
ProjectRef { gid, name, color: string|null,             // Asana 색 이름 ("dark-red" 등) 그대로
             icon: string|null }                         // Asana icon 이름 ("list" | "rocket" | "board" | "timeline" | ...)
CustomStatus { name, color, abbr: string }               // custom_type_status_option; color 는 "none" 일 수 있음.
                                                         // abbr = 체크박스 대신 웹 UI 가 보이는 1글자 배지: 같은 custom type 의 다른 옵션 이름에
                                                         // 나오지 않는 첫 단어의 첫 글자(rune), 없으면 이름의 첫 글자. 옵션 목록은 GET /custom_types/{gid}
                                                         // (1시간 캐시); 조회 실패 시 이름의 첫 글자로 대체
TaskRow    { gid, name, completed, completed_at|null, due_on|null, due_at|null, start_on|null,
             resource_subtype,                           // "default_task" | "milestone" | "approval" | "section"(구분선)
             assignee: UserRef|null, section_gid|null,   // my-tasks: assignee_section, 프로젝트: 해당 프로젝트 membership 의 section
             projects: [ProjectRef], num_subtasks, num_likes, liked, parent: Ref|null,
             custom_status: CustomStatus|null,
             followers: [UserRef],                       // 목록용: 최대 8명 (TaskDetail.followers 는 전체)
             created_at, modified_at, created_by: UserRef|null }   // 목록 정렬·그룹(만든 날짜·수정 날짜·만든 사람)용
Story      { gid, type, resource_subtype, text, html_text, created_at, created_by: UserRef|null, num_likes, liked,
             is_pinned, is_editable, is_edited, permalink_url, reaction_summary: [{emoji_base, count, reacted}] }
             // 👍 반응 = like(num_likes·liked). reaction_summary 는 Asana 가 늦게 채우기도 한다. 다른 이모지 반응은 쓰기 API 가 없다
TaskDetail = TaskRow + { notes, html_notes, approval_status,       // approval_status: 승인 작업만, 아니면 ""
             attachments: [{gid, name, host, view_url, download_url, created_at, size}],  // GET /attachments?parent= (download_url 은 곧 만료)
             followers: [UserRef],                       // TaskRow.followers 를 덮어씀(상한 없음)
             custom_type: {name}|null, permalink_url, memberships: [{project: ProjectRef, section: Ref|null}],
             tags: [Ref], custom_fields: [{gid, name, type, display_value|null, enum_color|null}],
             dependencies: [Ref], subtasks: [TaskRow], stories: [Story] }
Notification { gid, created_at, is_read, created_by: UserRef|null, story_resource_subtype, story_gid|null,
               story_text: string, project: ProjectRef|null,   // project: 알림이 비워 주면 작업별 GET /tasks/{gid}?opt_fields=projects.*(10분 캐시, 동시 6개)로 채움
                                     // story.html_text 를 평문으로(멘션은 "@이름"), 없으면 story.text, 둘 다 없으면 ""
               project: ProjectRef|null,                 // 첫 task work object 의 첫 프로젝트 (work_objects.projects 로 추가 요청 없이)
               work_objects: [{gid, name, resource_type}] }
```

## 엔드포인트

| 메서드 경로 | 응답 |
|---|---|
| GET /health | `{ok, authenticated}` |
| GET /v1/me | `{gid, name, email, photo, workspaces:[Ref], workspace: Ref}` (Ref.name 포함; workspace = 기본, 설정에서 고른 것 또는 첫 번째) |
| GET /v1/sidebar?workspace= | `{favorites:[ProjectRef], projects:[ProjectRef], teams:[Ref]}` (projects = 내가 속한 팀들의 비보관 프로젝트, 최대 50) |
| GET /v1/my-tasks?workspace= | `{list_gid, sections:[Ref], tasks:[TaskRow]}` (미완료 + 최근 완료) |
| GET /v1/counts?gids=a,b,… | `{gid: {comments, attachments, open_subtasks}}`(1..60개, 아니면 400) — 목록 행 옆 숫자. 캐시에 없는 작업만 Asana batch API(`POST /batch`, 작업당 설명·stories·attachments·subtasks 4개 GET, 요청당 2작업, 동시 4개)로. 웹처럼 설명·댓글의 인라인 이미지(`<img data-asana-gid>`)는 첨부로 세지 않는다. 작업별 10분 캐시, 그 작업이 바뀌면 무효화 |
| GET /v1/assigned-by-me?workspace= | `{tasks:[TaskRow]}` — 내가 배정한 작업(홈 위젯). 업스트림 검색 `GET /workspaces/{ws}/tasks/search?assigned_by.any=me`(유료 요금제 전용, 아니면 402 전달), 미완료 50 + 최근 7일 완료 20 을 병렬로. 60초 캐시, 작업 변경 시 무효화 |
| GET /v1/projects/{gid} | (아래 행) + 프로젝트 설정용 `notes, due_on, start_on, owner: UserRef, team: Ref, privacy_setting, members: [UserRef], status: {status_type, title}\|null` |
| GET /v1/projects/{gid} | `{gid, name, color, icon, sections:[Ref], tasks:[TaskRow], permalink_url}` |
| GET /v1/tasks/{gid} | TaskDetail |
| PATCH /v1/tasks/{gid} | body `{completed?, name?, notes?, due_on?, due_at?, start_on?, assignee?, liked?, resource_subtype?, approval_status?, html_notes?}` (html_notes: 서식 있는 설명 전체, `<body>…</body>` 아니면 400; resource_subtype: default_task\|milestone\|approval — 웹 "Convert to"; approval_status: pending\|approved\|rejected\|changes_requested — 그 밖은 400) (due_on/due_at/start_on "" = 지움; due_at 은 RFC3339, 아니면 400; assignee "me" \| "" = 해제 \| user gid; liked: bool — Asana `liked` 는 PUT /tasks 에서 쓰기 가능) → TaskDetail |
| DELETE /v1/tasks/{gid} | → `{ok:true}` (캐시 무효화) |
| POST /v1/tasks | body `{workspace, name, section_gid?, project_gid?, assignee_me: bool, insert_after?, insert_before?, resource_subtype?, html_notes?}` → TaskRow (html_notes: 처음 설명 `<body>…</body>`, 아니면 400; resource_subtype: "default_task"\|"approval"\|"milestone", 그 밖은 400; insert_* 는 task gid, section_gid 필수·서로 배타, 위반 시 400; 생성 후 POST /sections/{section_gid}/addTask 로 위치 지정) |
| POST /v1/sections | body `{project_gid, name, insert_before?, insert_after?}`(섹션 gid, 서로 배타) → Ref. 업스트림 `POST /projects/{project_gid}/sections`. 내 작업 목록 gid 도 프로젝트라 같이 쓴다. my-tasks/project 캐시 무효화 |
| PATCH /v1/projects/{gid} | body `{color?, archived?, name?, notes?, due_on?, start_on?, owner?, icon?, privacy_setting?}`(color: none\|dark-*\|light-*; due_on/start_on "" = 지움; privacy: public_to_workspace\|private_to_team\|private; 이름 빈 값·모르는 값·빈 body 는 400) → `{ok}`. 업스트림 `PUT /projects/{gid}`. 프로젝트·사이드바 캐시 무효화 |
| POST /v1/projects/{gid}/members · DELETE …/members/{user} | body `{gid}` → `{ok}`. 업스트림 addMembers / removeMembers `{members:[gid]}` |
| POST /v1/projects/{gid}/status | body `{status_type, title, text?}`(on_track\|at_risk\|off_track\|on_hold\|complete, title 필수) → `{ok}`. 업스트림 `POST /status_updates {parent,…}` |
| POST /v1/projects/{gid}/duplicate · …/template | body `{name}` → Ref(새 프로젝트·템플릿). 업스트림 `POST /projects/{gid}/duplicate`(멤버·설명·작업 내용 포함) · `saveAsTemplate {name, team\|workspace, public:false}` → Job 폴링(작업 복제와 같은 백오프·시간 제한) |
| GET /v1/portfolios?workspace= · POST /v1/portfolios · POST /v1/portfolios/{gid}/items · POST /v1/goals | 내 포트폴리오 목록 `{portfolios:[Ref]}` · 만들기 `{name}`→Ref · 프로젝트 넣기 `{gid}`(addItem) · 목표 만들기 `{name}`→Ref |
| DELETE /v1/projects/{gid} | → `{ok}`. 업스트림 `DELETE /projects/{gid}`. 프로젝트·사이드바·내 작업 캐시 무효화 |
| PATCH /v1/sections/{gid} | body `{name}`(비면 400) → `{ok}`. 업스트림 `PUT /sections/{gid}`. 캐시 무효화 |
| DELETE /v1/sections/{gid} | → `{ok}`. Asana 는 빈 섹션만 지운다(마지막 섹션도 불가) — 업스트림 4xx 를 그대로 전달. 캐시 무효화 |
| POST /v1/tasks/{gid}/subtasks | body `{name}`(비면 400) → TaskRow(맨 끝에 추가). 업스트림 `POST /tasks/{gid}/subtasks`. 캐시 무효화 |
| POST /v1/tasks/{gid}/rel/{rel} | rel = projects\|tags\|dependencies\|followers(그 외 400), body `{gid, section_gid?}`(gid 필수; section_gid 는 projects 만) → TaskDetail. 업스트림 `POST /tasks/{gid}/addProject{project,section?}` · `addTag{tag}` · `addDependencies{dependencies:[gid]}` · `addFollowers{followers:[gid]}`. 캐시 무효화 |
| DELETE /v1/tasks/{gid}/rel/{rel}/{other} | 위의 반대(removeProject·removeTag·removeDependencies·removeFollowers) → TaskDetail |
| POST /v1/tasks/{gid}/attachments | body `{path}`(로컬 파일 경로, 일반 파일·100MB 이하, 아니면 400) → Attachment. 데몬이 파일을 읽어 업스트림 `POST /attachments` multipart `{parent, file}`. 작업 캐시 무효화 |
| DELETE /v1/attachments/{gid}?task= | → `{ok}`. task 는 캐시를 지울 부모 작업 |
| POST /v1/tasks/{gid}/move | body `{section_gid, insert_before?, insert_after?}` → `{ok:true}` (my-tasks 섹션·프로젝트 섹션 모두 가능; section_gid 필수, insert_* 는 task gid 이며 서로 배타 — 위반 시 400. 업스트림 `POST /sections/{section_gid}/addTask` `{"data":{"task":gid,"insert_before"\|"insert_after":...}}`. **기본 위치**: insert_* 를 생략하면 Asana 문서상 섹션의 **맨 위**에 삽입(끝 아님). 프로젝트의 다른 섹션에서는 제거됨. 구분선(resource_subtype=section)은 이동 불가. my-tasks/project/task 캐시 무효화) |
| POST /v1/tasks/{gid}/duplicate | body `{name}` (필수, 비면 400) → TaskRow. 업스트림 `POST /tasks/{gid}/duplicate` `{"data":{"name":...,"include":["notes","assignee","subtasks","attachments","tags","followers","projects","dates","parent"]}}` 는 Job 을 돌려주고, `GET /jobs/{gid}`(opt_fields=status,new_task.gid) 를 300ms→1s 백오프로 최대 ~10초 폴링해 succeeded 가 되면 새 태스크를 일반 TaskRow 필드로 조회해 반환(section_gid: my-tasks 섹션, 없으면 첫 프로젝트 membership 섹션). job failed → 502, 시간 초과 → 504 (오류 봉투). my-tasks/project/task 캐시 무효화 |
| POST /v1/tasks/{gid}/comments | body `{text}` 또는 `{html_text}`(`<body>…</body>` 로 감싼 Asana HTML, 아니면 400) → Story |
| PATCH /v1/stories/{gid}?task= | body 에 아무거나: `{text?\|html_text?, is_pinned?, liked?}`(html_text 는 비지 않은 `<body>…</body>`, text 는 비지 않게, 하나도 없으면 400) → Story. 업스트림 `PUT /stories/{gid}`(수정은 내 댓글만 — is_editable). task 의 상세·숫자 캐시만 무효화 |
| DELETE /v1/stories/{gid}?task= | → `{ok}`. 업스트림 `DELETE /stories/{gid}`. task 의 상세·숫자 캐시만 무효화 |
| GET /v1/typeahead?workspace=&type=&query=&count= | type = `user`\|`task`\|`project`\|`tag`\|`all`(기본 all, 그 외 400; tag 는 all 에 들지 않음); query 비어 있어도 됨(관련도/최근 순); count 기본 10, 1..20 으로 clamp(정수 아님 → 400). → `{users:[UserRef + email?], projects:[ProjectRef], tasks:[{gid,name,completed,projects:[ProjectRef],assignee:UserRef\|null}], tags:[Ref]}` — 네 키 항상 존재, 요청하지 않은 type 은 `[]`. email 은 Asana 가 주지 않으면 생략. 업스트림 `GET /workspaces/{ws}/typeahead?resource_type=` (all 은 3개 병렬). 20초 캐시 + singleflight, 백그라운드 작업 없음 |
| GET /v1/inbox?workspace= | `{notifications:[Notification]}` (최대 50) |
| POST /v1/inbox/read | body `{gids:[...], unread?: bool, workspace?}`(1..50개, 아니면 400) → `{ok, failed_gids:[...]}`. 업스트림 `POST /users/me/notifications/markRead`(unread 면 `markUnread`, 보관된 알림은 수신함 맨 위로 돌아옴) `{"data":{workspace, notification_gids}}`. 수신함 캐시 무효화 |
| GET /v1/image?url= | 원격 이미지 바이트 프록시(LRU 캐시). 허용 호스트: *.asana.com, s3.amazonaws.com 계열 |
| GET /v1/events | SSE. `event: changed` `data: {"resource":"task"|"project"|"my-tasks"|"inbox","gid":"..."}` — 데몬이 Asana Events API/폴링으로 감지한 변경 |

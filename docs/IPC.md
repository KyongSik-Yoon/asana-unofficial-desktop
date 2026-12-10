# asanad ↔ asana-ui IPC 계약

전송: Unix 도메인 소켓 위 HTTP/1.1 + JSON. 소켓 경로는 `$ASANA_DESKTOP_SOCKET`(데모 등), 없으면 `$XDG_RUNTIME_DIR/asana-desktop.sock`
(그것도 없으면 `~/.config/asana-desktop/daemon.sock`). 권한 0600. 오류는 `{"error": "...", "status": <asana http status>}` 와 해당 HTTP 코드.

시각은 RFC3339 문자열, 날짜는 `YYYY-MM-DD`. 빈 값은 필드 생략이 아니라 `null`/`""`/`[]`.

이 계약은 시험으로 묶여 있다. `docs/ipc-fixtures/*.json` 은 데몬 응답 타입의 모든 필드를 채운 본보기이고,
데몬 시험(`TestIPCContractFixtures`)은 데몬이 보내는 JSON 이 본보기와 같은지, UI 시험(`ipc_contract_fixtures_fill_every_field_the_ui_reads`)은
UI 가 읽는 필드가 본보기에 다 있는지 본다. 응답 모양을 바꾸면 이 문서와 UI 타입(`ui/src/ipc.rs`)을 함께 고치고
`UPDATE_IPC_FIXTURES=1 go test ./internal/localapi -run TestIPCContractFixtures` 로 본보기를 다시 만든다.

## 공통 타입

```
Ref        { gid, name }
TagRef     { gid, name, color?: string|null }
TaskLink   { gid, name, completed: bool }
UserRef    { gid, name, photo: string|null }            // photo = image_60x60 URL
ProjectRef { gid, name, color: string|null,             // Asana 색 이름 ("dark-red" 등) 그대로
             icon: string|null }                         // Asana icon 이름 ("list" | "rocket" | "board" | "timeline" | ...)
ProjectSummary { gid, name, color: string|null, icon: string|null,
                 owner: UserRef|null, team: Ref|null, privacy_setting: string,
                 modified_at: string, status: {status_type, title}|null }
PortfolioRef   { gid, name, color: string|null }
PortfolioItem  { gid, name, resource_type, color: string|null, icon: string|null,
                 owner: UserRef|null, due_on: string|null, status: {status_type, title}|null }
PortfolioDetail { gid, name, color: string|null, permalink_url, owner: UserRef|null,
                  status: {status_type, title}|null, items: [PortfolioItem] }
TeamDetail      { gid, name, description, html_description, visibility, permalink_url,
                  members: [UserRef], projects: [ProjectSummary] }
UserProfile     { gid, name, email, photo: string|null, teams: [Ref], tasks: [TaskRow] }
ProjectCustomize { task_templates: [Ref], workspace_fields: [CustomField] }
CustomStatus { gid?, name, color, abbr: string }        // custom_type_status_option; color 는 "none" 일 수 있음.
                                                         // abbr = 체크박스 대신 웹 UI 가 보이는 1글자 배지: 같은 custom type 의 다른 옵션 이름에
                                                         // 나오지 않는 첫 단어의 첫 글자(rune), 없으면 이름의 첫 글자. 옵션 목록은 GET /custom_types/{gid}
                                                         // (1시간 캐시); 조회 실패 시 이름의 첫 글자로 대체
CustomStatusOption { gid, name, color, abbr: string }
EnumOption { gid, name, color: string|null, enabled: bool }
CustomField { gid, name, type, display_value|null, enum_color|null, enum_value_gid?, multi_enum_values?,
              enum_options?, number_value?, text_value?, date_value?, enabled: bool }
TaskRow    { gid, name, completed, completed_at|null, due_on|null, due_at|null, start_on|null,
             resource_subtype,                           // "default_task" | "milestone" | "approval" | "section"(구분선)
             assignee: UserRef|null, section_gid|null,   // my-tasks: assignee_section, 프로젝트: 해당 프로젝트 membership 의 section
             my_section_gid|null,                        // 항상 내 작업 assignee_section (프로젝트 작업에서도 보존)
             projects: [ProjectRef], parent_projects: [ProjectRef],
             visibility: "workspace"|"collaborators"|"private"|"parent",
             num_subtasks, num_likes, liked, parent: Ref|null,
             custom_status: CustomStatus|null,
             followers: [UserRef],                       // 목록용: 최대 8명 (TaskDetail.followers 는 전체)
             tags: [TagRef], custom_fields: [CustomField],
             created_at, modified_at, created_by: UserRef|null }   // 목록 정렬·그룹(만든 날짜·수정 날짜·만든 사람)용
Story      { gid, type, resource_subtype, text, html_text, created_at, created_by: UserRef|null, num_likes, liked,
             is_pinned, is_editable, is_edited, permalink_url, comment_gid: string|null, anchor_gid: string|null,
             reaction_summary: [{emoji_base, count, reacted}] }
             // 👍 반응 = like(num_likes·liked). reaction_summary 는 Asana 가 늦게 채우기도 한다. 다른 이모지 반응은 쓰기 API 가 없다.
             // 대댓글: 최상위 댓글은 anchor_gid = 작업 gid, 대댓글은 anchor_gid = 부모 댓글의 comment_gid(구버전 댓글은 comment_gid=null)
TaskDetail = TaskRow + { notes, html_notes, approval_status,       // approval_status: 승인 작업만, 아니면 ""
             attachments: [{gid, name, host, view_url, download_url, created_at, size}],  // 인라인 이미지(<img data-asana-gid>) 제외
             inline_images: {attachment_gid: url},       // 본문·댓글 인라인 이미지 URL 맵
             followers: [UserRef],                       // TaskRow.followers 를 덮어씀(상한 없음)
             custom_type: {gid?, name}|null, custom_status_options: [CustomStatusOption],
             permalink_url, memberships: [{project: ProjectRef, section: Ref|null}],
             tags: [TagRef], custom_fields: [CustomField],
             dependencies: [TaskLink], dependents: [TaskLink], subtasks: [TaskRow], stories: [Story] }
Notification { gid, created_at, is_read, created_by: UserRef|null, story_resource_subtype, story_gid|null,
               story_comment_gid|null, story_anchor_gid|null, story_is_edited?: bool,
               story_target_gid|null, story_target_anchor_gid?: string|null, story_target_comment_gid?: string|null,
               story_target_text?: string, story_target_html_text?: string,
               thread_parent?: {gid, created_at, created_by: UserRef|null, text, html_text?},
               story_text: string, story_html_text: string, story_num_likes, story_liked, story_reactions: [Reaction],
               project: ProjectRef|null,   // 작업별 메타(10분, 직접 프로젝트 없으면 부모 작업 프로젝트 상속) + 반응 대상 댓글(storyMeta 10분, 빈 결과 미캐시) + 스레드 부모 댓글(inboxTaskStories 2분) 보강
               parent_task?: WorkObject,   // 서브태스크의 부모 작업(브레드크럼 표시용)
               work_objects: [{gid, name, resource_type, completed, resource_subtype, custom_status, num_likes}] }
```

## 엔드포인트

모든 `GET /v1/*` 캐시 엔드포인트는 `?refresh=1` 을 주면 TTL 캐시를 우회해 최신 데이터를 다시 받는다.

| 메서드 경로 | 응답 |
|---|---|
| GET /health | `{ok, authenticated}` |
| POST /v1/auth/token | 무인증 상태에서도 호출 가능(데모 모드에서는 400). body `{token}`(공백 제거 후 비면 400) → 업스트림 `GET /users/me?opt_fields=gid,name`으로 토큰 유효성 검증(실패 시 401/업스트림 상태 반환, 토큰은 로그·오류에 절대 미노출) → `~/.config/asana-desktop/token`(`0600`, 디렉터리 `0700`)에 원자 저장 후 데몬 인증 클라이언트 즉시 교체·캐시 초기화 → `{ok: true, user: Ref}` |
| GET /v1/me | `{gid, name, email, photo, workspaces:[Ref], workspace: Ref}` (Ref.name 포함; workspace = 기본, 설정에서 고른 것 또는 첫 번째) |
| GET /v1/sidebar?workspace= | `{favorites:[ProjectRef], projects:[ProjectRef], teams:[Ref], portfolios:[ProjectRef]}` (projects = 내가 속한 팀들의 비보관 프로젝트, 최대 100) |
| GET /v1/my-tasks?workspace=&completed= | `{list_gid, sections:[Ref], tasks:[TaskRow]}` (미완료 + 최근 90일 완료; `completed=all` 이면 완료 기간 제한 없음, 최대 500) |
| GET /v1/counts?gids=a,b,… | `{gid: {comments, attachments, open_subtasks, cover_image?}}`(1..60개, 아니면 400) — 목록 행 옆 숫자 + 보드 커버 이미지 URL. 캐시에 없는 작업만 Asana batch API(`POST /batch`, 작업당 4개 GET, 요청당 2작업, 동시 4개)로. 웹처럼 설명·댓글의 인라인 이미지(`<img data-asana-gid>`)는 첨부로 세지 않는다. 작업별 10분 캐시, 그 작업이 바뀌면 무효화 |
| GET /v1/assigned-by-me?workspace= | `{tasks:[TaskRow]}` — 내가 배정한 작업(홈 위젯). 업스트림 검색 `GET /workspaces/{ws}/tasks/search?assigned_by.any=me`(유료 요금제 전용, 아니면 402 전달), 미완료 50 + 최근 완료 20 을 병렬로. 60초 캐시, 작업 변경 시 무효화 |
| GET /v1/search?workspace=&q=&created_by= | `{tasks:[TaskRow]}` — 워크스페이스 전체 작업 검색 및 "내가 만든 작업"(`created_by=me`). `q` 와 `created_by` 가 모두 비거나 지원하지 않는 `created_by` 면 400. 업스트림 `GET /workspaces/{ws}/tasks/search`(`opt_fields=taskRowFields`, `limit=100`, `sort_by=modified_at`, `sort_ascending=false`, `text={q}`, `created_by.any=me`, 유료 요금제 전용 — 402 그대로 전달). 30초 TTL 캐시, `?refresh=1` 우회, 작업 변경 시 무효화 |
| GET /v1/projects?workspace= | `{projects:[ProjectSummary]}` — 워크스페이스 비보관 프로젝트 전체 목록. 업스트림 `GET /projects`(`workspace={ws}`, `archived=false`, `opt_fields=gid,name,color,icon,owner.gid,owner.name,owner.photo.image_60x60,team.gid,team.name,privacy_setting,modified_at,current_status_update.status_type,current_status_update.title`, 최대 200건). 60초 TTL 캐시, `?refresh=1` 우회, 프로젝트 생성·수정·상태 변경·복제·삭제 시 무효화 |
| POST /v1/projects | body `{workspace?, name, team_gid?, default_view?, privacy_setting?, color?, notes?}` (`name` 비면 400; `default_view` 는 빈 값 또는 `list\|board\|timeline\|calendar`; `privacy_setting` 은 빈 값 또는 `public_to_workspace\|private_to_team\|private`; `color` 는 빈 값 또는 허용 프로젝트 색) → `ProjectRef`. 업스트림 `POST /projects`(`opt_fields=gid,name,color,icon`). 성공 시 `sidebar`·`projects`·`typeahead` 캐시 무효화 |
| GET /v1/projects/{gid} | `{gid, name, color, icon, sections:[Ref], tasks:[TaskRow], permalink_url, notes, due_on, start_on, owner, team, privacy_setting, members, status, custom_field_settings:[CustomField], default_custom_type:{gid,name}|null}` (완료 포함 최대 500건) |
| GET /v1/projects/{gid}/overview | `{gid, name, notes, due_on, start_on, owner, team, privacy_setting, members, brief:{gid,title,text,html_text}|null, status_updates:[{gid,status_type,title,text,html_text,created_at,created_by}]}` (60초 캐시) |
| GET /v1/users/{gid}?workspace= | `UserProfile` — 업스트림 `GET /users/{gid}`(`opt_fields=gid,name,email,photo.image_60x60`) + `GET /users/{gid}/teams`(`organization={ws}`, `opt_fields=gid,name`, 402/403 실패 시 `[]`) + `GET /tasks`(`assignee={gid}`, `workspace={ws}`, `completed_since=now`, 최대 500건, `opt_fields=taskRowFields`, 402/403 실패 시 `[]`) 병렬 조회. 60초 TTL 캐시, `?refresh=1` 우회, 작업·팀 멤버 변경 시 무효화 |
| GET /v1/projects/{gid}/customize?workspace= | `ProjectCustomize` — 업스트림 `GET /task_templates`(`project={gid}`, `opt_fields=gid,name`) + `GET /workspaces/{ws}/custom_fields`(`opt_fields=gid,name,type,enabled`) 병렬 조회(402/403 실패는 빈 배열 폴백). 60초 TTL 캐시, `?refresh=1` 우회, 커스텀 필드 추가·제거 시 무효화 |
| POST /v1/projects/{gid}/custom-fields | body `{custom_field_gid}`(업스트림 `POST /projects/{gid}/addCustomFieldSetting`) 또는 `{workspace?, name, type}`(`name` 필수, `type`은 `text\|number\|date`만 허용, 아니면 400 — `POST /custom_fields` `opt_fields=gid` 후 `addCustomFieldSetting`) → `{ok:true}` (프로젝트·customize 캐시 무효화) |
| DELETE /v1/projects/{gid}/custom-fields/{field} | 업스트림 `POST /projects/{gid}/removeCustomFieldSetting` → `{ok:true}` (프로젝트·customize 캐시 무효화) |
| POST /v1/task-templates/{gid}/instantiate | body `{name?}` → 업스트림 `POST /task_templates/{gid}/instantiateTask` + Job 폴링(`waitJob`) → 생성된 작업(`GET /tasks/{new_gid}?opt_fields=taskRowFields`) `TaskRow` 반환 (project/my-tasks 캐시 무효화) |
| GET /v1/tasks/{gid} | TaskDetail |
| PATCH /v1/tasks/{gid} | body `{completed?, name?, notes?, due_on?, due_at?, start_on?, assignee?, liked?, resource_subtype?, approval_status?, html_notes?, custom_type_status_option?, custom_fields?}` (`due_on`/`start_on`: `YYYY-MM-DD` 또는 `""`; `custom_type_status_option`: 상태 옵션 gid 또는 `""`; `custom_fields`: `{field_gid: value}`) → TaskDetail |
| POST /v1/tags | body `{workspace?, name, color?}` → `TagRef` (새 태그 생성, typeahead 캐시 무효화) |
| DELETE /v1/tasks/{gid} | → `{ok:true}` (캐시 무효화). 이미 없는 작업(상위 404)도 `{ok:true}` |
| POST /v1/tasks | body `{workspace, name, section_gid?, project_gid?, assignee_me: bool, insert_after?, insert_before?, resource_subtype?, html_notes?}` → TaskRow (html_notes: 처음 설명 `<body>…</body>`, 아니면 400; resource_subtype: "default_task"\|"approval"\|"milestone", 그 밖은 400; insert_* 는 task gid, section_gid 필수·서로 배타, 위반 시 400; 생성 후 POST /sections/{section_gid}/addTask 로 위치 지정) |
| POST /v1/sections | body `{project_gid, name, insert_before?, insert_after?}`(섹션 gid, 서로 배타) → Ref. 업스트림 `POST /projects/{project_gid}/sections`. 내 작업 목록 gid 도 프로젝트라 같이 쓴다. my-tasks/project 캐시 무효화 |
| PATCH /v1/projects/{gid} | body `{color?, archived?, name?, notes?, due_on?, start_on?, owner?, icon?, privacy_setting?}`(color: none\|dark-*\|light-*; due_on/start_on: `YYYY-MM-DD` 또는 `""` 지움; privacy: public_to_workspace\|private_to_team\|private; 이름 빈 값·모르는 값·빈 body 는 400) → `{ok}`. 업스트림 `PUT /projects/{gid}`. 프로젝트·사이드바·팀·포트폴리오·typeahead 캐시 무효화 |
| POST /v1/projects/{gid}/members · DELETE …/members/{user} | body `{gid}` → `{ok}`. 업스트림 addMembers / removeMembers `{members:[gid]}` (프로젝트·overview 캐시 무효화) |
| POST /v1/projects/{gid}/status | body `{status_type, title, text?}`(on_track\|at_risk\|off_track\|on_hold\|complete, title 필수) → `{ok}`. 업스트림 `POST /status_updates {parent,…}` (프로젝트·overview·목록·포트폴리오 캐시 무효화) |
| POST /v1/projects/{gid}/duplicate · …/template | body `{name}` → Ref(새 프로젝트·템플릿). 업스트림 `POST /projects/{gid}/duplicate`(멤버·설명·작업 내용 포함) · `saveAsTemplate {name, team\|workspace, public:false}` → 응답이 이미 `succeeded`면 즉시 반환, 아니면 Job 폴링(최대 ~30초) |
| POST /v1/projects/{gid}/import-csv | body `{path}`(일반 로컬 파일·5MB 이하, `O_NONBLOCK` 검증, 아니면 400) → `{created: int, failed: int}`. UTF-8(BOM 제거) CSV 첫 줄 헤더에서 `Name`/`Task`/`제목`/`이름`(없으면 0번 열), 선택 `Section`/`섹션`, `Due Date`/`Due`/`마감일`(`YYYY-MM-DD` 형식만 적용), `Notes`/`Description`/`설명` 매핑. 빈 이름 행 제외 최대 200행 처리(동시 4개), `Section` 이 있으면 `GET /projects/{gid}/sections?opt_fields=gid,name` 조회 후 없으면 생성, 각 행은 `POST /tasks`(`memberships: [{project, section}]` 포함, `opt_fields=gid`) 단건 호출로 배치. project/my-tasks 캐시 무효화 |
| GET /v1/portfolios?workspace= | `{portfolios:[PortfolioRef]}` — 내 포트폴리오(`GET /portfolios?workspace={ws}&owner=me`)와 즐겨찾기 포트폴리오(`GET /users/me/favorites?workspace={ws}&resource_type=portfolio`)를 중복 제거해 병합(`opt_fields=gid,name,color`). favorites 조회 실패는 무시, 기본 조회 402/403 은 그대로 전달. 60초 TTL 캐시, `?refresh=1` 우회, 포트폴리오 생성 시 무효화 |
| GET /v1/portfolios/{gid} | `PortfolioDetail` — 업스트림 `GET /portfolios/{gid}`(`opt_fields=gid,name,color,permalink_url,owner.gid,owner.name,owner.photo.image_60x60,current_status_update.status_type,current_status_update.title`) + `GET /portfolios/{gid}/items`(`opt_fields=gid,name,resource_type,color,icon,owner.gid,owner.name,owner.photo.image_60x60,due_on,current_status_update.status_type,current_status_update.title`, 최대 200건) 병렬 조회. 60초 TTL 캐시, `?refresh=1` 우회, 항목 추가·제거 시 무효화 |
| POST /v1/portfolios · POST /v1/goals | 만들기 `{workspace?, name}`→Ref (포트폴리오 생성 시 사이드바·포트폴리오 캐시 무효화) |
| POST /v1/portfolios/{gid}/items · DELETE /v1/portfolios/{gid}/items/{item} | 항목 넣기 `{gid}`(업스트림 `addItem`) · 항목 빼기(업스트림 `removeItem`) → `{ok:true}`. 성공 시 해당 포트폴리오 상세 캐시 무효화 |
| GET /v1/teams/{gid} | `TeamDetail` — 업스트림 `GET /teams/{gid}`(`opt_fields=gid,name,description,html_description,visibility,permalink_url`) + `GET /teams/{gid}/users`(`opt_fields=gid,name,email,photo.image_60x60`, 최대 200건) + `GET /teams/{gid}/projects`(`archived=false`, `opt_fields=projectListFields`, 최대 200건) 병렬 조회. 60초 TTL 캐시, `?refresh=1` 우회, 팀 변경·멤버 추가/제거·프로젝트 생성/삭제 시 무효화 |
| POST /v1/teams | body `{workspace?, name, description?, visibility?}` (`name` 비면 400; `visibility` 는 빈 값 또는 `secret\|request_to_join\|public`) → `Ref`. 업스트림 `POST /teams`(`{"data":{"organization":ws,"name":…}}`, `opt_fields=gid,name`). 성공 시 `sidebar`·`teamDetail` 캐시 무효화 |
| POST /v1/invite | body `{workspace?, team_gid?, user}` (`user` 비면 400). `team_gid != ""` 이면 업스트림 `POST /teams/{team_gid}/addUser`, 비어 있으면 `POST /workspaces/{ws}/addUser`(`{"data":{"user":user}}`) → `{ok:true}`. 팀 상세·프로필·사이드바·typeahead 캐시 무효화 |
| DELETE /v1/teams/{gid}/members/{user} | 업스트림 `POST /teams/{gid}/removeUser`(`{"data":{"user":user}}`) → `{ok:true}`. 해당 팀 상세·프로필·사이드바·typeahead 캐시 무효화 |
| DELETE /v1/projects/{gid} | → `{ok}`. 업스트림 `DELETE /projects/{gid}`. 프로젝트·overview·customize·목록·팀·포트폴리오·사이드바·내 작업·typeahead·검색 캐시 무효화 |
| PATCH /v1/sections/{gid} | body `{name}`(비면 400) → `{ok}`. 업스트림 `PUT /sections/{gid}`. 캐시 무효화 |
| DELETE /v1/sections/{gid} | → `{ok}`. Asana 는 빈 섹션만 지운다(마지막 섹션도 불가) — 업스트림 4xx 를 그대로 전달. 캐시 무효화 |
| POST /v1/sections/{gid}/duplicate | body `{project_gid, name?}`(`project_gid` 비면 400; `name` 비면 `GET /sections/{gid}?opt_fields=name` 으로 `Copy of <name>` 결정) → `{section: Ref, copied: int, failed: int}`. `POST /projects/{project_gid}/sections`(`insert_after: gid`, `opt_fields=gid,name`) 로 새 섹션을 만들고 `GET /sections/{gid}/tasks?opt_fields=gid,name,resource_subtype&limit=50`(구분선 제외) 각 작업을 제한 동시성(4)으로 `POST /tasks/{task_gid}/duplicate`(`include: ["notes","assignee","subtasks","attachments","tags","followers","dates"]`) + Job 폴링 후 `POST /sections/{new_sec_gid}/addTask`(`insert_after` 체이닝) 로 순서 유지 배치. my-tasks/project/task 캐시 무효화 |
| POST /v1/tasks/{gid}/subtasks | body `{name}`(비면 400) → TaskRow(맨 끝에 추가). 업스트림 `POST /tasks/{gid}/subtasks`. 캐시 무효화 |
| POST /v1/tasks/{gid}/rel/{rel} | rel = projects\|tags\|dependencies\|dependents\|followers(그 외 400), body `{gid, section_gid?}`(gid 필수; section_gid 는 projects 만) → TaskDetail. 업스트림 `POST /tasks/{gid}/addProject{project,section?}` · `addTag{tag}` · `addDependencies{dependencies:[gid]}` · `addDependents{dependents:[gid]}` · `addFollowers{followers:[gid]}`. 캐시 무효화 |
| DELETE /v1/tasks/{gid}/rel/{rel}/{other} | 위의 반대(removeProject·removeTag·removeDependencies·removeDependents·removeFollowers) → TaskDetail |
| POST /v1/tasks/{gid}/attachments | body `{path}`(로컬 파일 경로, 일반 파일·100MB 이하, 아니면 400) → Attachment. 데몬이 파일을 스트리밍으로 읽어 업스트림 `POST /attachments` multipart `{parent, file}`. 작업 캐시 무효화 |
| GET /v1/attachments/{gid}/file | 업스트림 `GET /attachments/{gid}`(`opt_fields=name,host,download_url,view_url`) 로 신선한 `download_url` 을 매번 조회. `host == "asana"` 이고 `download_url` 이 있으면 Authorization 헤더 없이(`imgClient` 정책 + 허용 호스트 검증) 크기 제한 스트리밍으로 내려받아 원본 `Content-Type` + `X-Attachment-Name` + RFC 5987 `Content-Disposition` 헤더와 함께 바이트 반환(최대 100MB, 초과 413). 외부 호스트이거나 `download_url` 이 비면 `422` |
| DELETE /v1/attachments/{gid}?task= | → `{ok}`. task 는 캐시를 지울 부모 작업 |
| POST /v1/tasks/{gid}/move | body `{section_gid, insert_before?, insert_after?}` → `{ok:true}` (my-tasks 섹션·프로젝트 섹션 모두 가능; section_gid 필수, insert_* 는 task gid 이며 서로 배타 — 위반 시 400. 업스트림 `POST /sections/{section_gid}/addTask` `{"data":{"task":gid,"insert_before"\|"insert_after":...}}`. **기본 위치**: insert_* 를 생략하면 Asana 문서상 섹션의 **맨 위**에 삽입(끝 아님). 프로젝트의 다른 섹션에서는 제거됨. 구분선(resource_subtype=section)은 이동 불가. my-tasks/project/task 캐시 무효화) |
| POST /v1/tasks/{gid}/duplicate | body `{name, include?: [string]}` (`name` 필수, 비면 400; `include` 생략 시 기본값 `["notes","assignee","subtasks","attachments","tags","projects","dependencies","parent"]`) → TaskRow. 업스트림 `POST /tasks/{gid}/duplicate` 가 돌려준 Job 을 `GET /jobs/{gid}`(opt_fields=status,new_task.gid) 로 300ms→1s 백오프로 최대 ~10초 폴링(`waitJob`)해 succeeded 가 되면 새 태스크를 일반 TaskRow 필드로 조회해 반환(section_gid: my-tasks 섹션, 없으면 첫 프로젝트 membership 섹션). job failed → 502, 시간 초과 → 504 (오류 봉투). my-tasks/project/task 캐시 무효화 |
| POST /v1/tasks/{gid}/comments | body `{text, parent_comment?}` 또는 `{html_text, parent_comment?}`(`<body>…</body>` 로 감싼 Asana HTML, 아니면 400; `parent_comment` 는 부모 댓글의 `comment_gid` — 대댓글 작성용) → Story |
| GET /v1/tasks/{gid}/likes | 특정 작업에 좋아요를 누른 사용자 목록 → `{users:[{gid,name}]}`. 업스트림 `GET /tasks/{gid}?opt_fields=likes.user.gid,likes.user.name`. 60초 TTL 캐시 + singleflight, `?refresh=1` 우회. `PATCH /v1/tasks/{gid}` 등 작업 변경 시 무효화 |
| GET /v1/stories/{gid}/reactions?emoji_base= | 특정 댓글·스토리에 해당 이모지(`emoji_base`)로 반응한 사용자 목록 → `{users:[{gid,name}]}`. 업스트림 `GET /reactions?target={gid}&emoji_base={emoji}&opt_fields=emoji,user.gid,user.name`(페이지네이션 최대 100건). 60초 TTL 캐시 + singleflight, `?refresh=1` 우회. `PATCH /v1/stories/{gid}` 의 `liked` 변경 시 `👍` 캐시 무효화 |
| PATCH /v1/stories/{gid}?task= | body 에 아무거나: `{text?\|html_text?, is_pinned?, liked?}`(html_text 는 비지 않은 `<body>…</body>`, text 는 비지 않게, 하나도 없으면 400) → Story. 업스트림 `PUT /stories/{gid}`(수정은 내 댓글만 — is_editable). task 의 상세·숫자 캐시 및 `liked` 변경 시 `storyReactions(gid\|👍)` 캐시 무효화(task 미지정 시 전체 무효화) |
| DELETE /v1/stories/{gid}?task= | → `{ok}`. 업스트림 `DELETE /stories/{gid}`. task 의 상세·숫자 캐시 무효화(task 미지정 시 전체 무효화) |
| GET /v1/typeahead?workspace=&type=&query=&count= | type = `user`\|`task`\|`project`\|`tag`\|`all`(기본 all, 그 외 400; tag 는 all 에 들지 않음); query 비어 있어도 됨(관련도/최근 순); count 기본 10, 1..20 으로 clamp(정수 아님 → 400). → `{users:[UserRef + email?], projects:[ProjectRef], tasks:[{gid,name,completed,projects:[ProjectRef],assignee:UserRef\|null,custom_status?:CustomStatus,custom_id?:string}], tags:[TagRef]}` — 네 키 항상 존재, 요청하지 않은 type 은 `[]`. email 은 Asana 가 주지 않으면 생략. 업스트림 `GET /workspaces/{ws}/typeahead?resource_type=` (all 은 3개 병렬). 20초 캐시 + singleflight, `?refresh=1` 우회, 백그라운드 작업 없음. UI 는 글자를 치는 중에는 200ms 멈춘 뒤 마지막 검색어만 보낸다(검색·멘션·담당자/프로젝트 고르기 공통. 검색어마다 업스트림 typeahead 가 종류 수만큼 나가므로). 열기·종류 바꾸기·빈 검색어는 바로 보낸다 |
| GET /v1/inbox?workspace=&offset= | `{notifications:[Notification], next_offset: string|null}` (페이지당 최대 50; `offset`으로 다음 페이지 조회, `?refresh=1`은 수신함 캐시 무효화) |
| POST /v1/inbox/read | body `{gids:[...], unread?: bool, workspace?}`(1..50개, 아니면 400) → `{ok, failed_gids:[...]}`. 업스트림 `POST /users/me/notifications/markRead`(unread 면 `markUnread`, 보관된 알림은 수신함 맨 위로 돌아옴) `{"data":{workspace, notification_gids}}`. 수신함 캐시 무효화 |
| GET /v1/image?url= | 원격 이미지 바이트 프록시(LRU 캐시). 허용 호스트: `*.asana.com`, `*.asanausercontent.com`, `*.s3.amazonaws.com` 및 리전별 S3(`*.s3.<region>.amazonaws.com`), `*.cloudfront.net` |
| GET /v1/events | SSE. `event: changed` `data: {"resource":"task"|"project"|"my-tasks"|"inbox","gid":"..."}` — 데몬이 Asana Events API/경량 폴링으로 감지한 변경(마지막 클라이언트 종료 후 짧은 1초 유예 뒤 폴러 중단으로 빠른 `watch` 재연결 시 중복 폴링 방지, 유휴 작업 0 유지). 연결이 끊긴 동안의 변경은 다시 보내지 않는다 — UI 는 같은 구독이 다시 붙으면 지금 보이는 화면·수신함·열린 작업을 `refresh=1` 로 한 번 다시 읽는다(끊긴 동안에는 폴러가 멈춰 캐시가 옛 값일 수 있다. 붙자마자 끊기는 동안에는 재연결 간격을 30초까지 늘린다) |

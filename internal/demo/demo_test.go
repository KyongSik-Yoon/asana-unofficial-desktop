package demo

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func call(t *testing.T, h http.Handler, method, path, body string) (int, map[string]any) {
	t.Helper()
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(method, path, strings.NewReader(body)))
	var out map[string]any
	_ = json.Unmarshal(rec.Body.Bytes(), &out)
	return rec.Code, out
}

func TestDemoReadsAndWrites(t *testing.T) {
	s := New()
	for _, p := range []string{"/users/me", "/user_task_lists/L1/tasks", "/projects/p1/tasks", "/projects/p1", "/tasks/t1",
		"/tasks/t1/subtasks", "/tasks/t1/stories", "/users/me/notifications", "/users/me/teams", "/teams/tm1/projects",
		"/workspaces/w1/typeahead?resource_type=user&query=pri", "/workspaces/w1/tasks/search?completed=false"} {
		if code, _ := call(t, s, "GET", p, ""); code != 200 {
			t.Errorf("GET %s = %d", p, code)
		}
	}
	if _, out := call(t, s, "GET", "/tasks/t1/subtasks", ""); len(out["data"].([]any)) != 3 {
		t.Errorf("subtasks: %v", out)
	}
	// 담당자 지우기(null) 뒤에도 목록이 깨지지 않는다
	call(t, s, "PUT", "/tasks/t2", `{"data":{"assignee":null,"completed":true}}`)
	if code, out := call(t, s, "GET", "/user_task_lists/L1/tasks", ""); code != 200 || strings.Contains(asJSON(out), `"t2"`) {
		t.Errorf("my tasks after unassign: %d %v", code, out)
	}
	call(t, s, "POST", "/tasks/t1/stories", `{"data":{"text":"hi"}}`)
	if _, out := call(t, s, "GET", "/tasks/t1/stories", ""); len(out["data"].([]any)) != 4 {
		t.Errorf("comment not added: %v", out)
	}
	// 대댓글은 parent_comment 를 anchor_gid 로 돌려준다
	if _, out := call(t, s, "POST", "/tasks/t1/stories", `{"data":{"text":"nested","parent_comment":"cm2"}}`); out["data"].(map[string]any)["anchor_gid"] != "cm2" {
		t.Errorf("reply anchor_gid: %v", out)
	}
	// 댓글 좋아요 취소는 👍 반응도 빼고, 수정은 edited 로, 삭제는 목록에서 뺀다
	if _, out := call(t, s, "PUT", "/stories/st2", `{"data":{"liked":false,"is_pinned":true}}`); asJSON(out["data"].(map[string]any)["reaction_summary"]) != `[{"count":2,"emoji_base":"👀","reacted":false}]` {
		t.Errorf("unlike: %v", out)
	}
	if _, out := call(t, s, "PUT", "/stories/st3", `{"data":{"html_text":"<body>v2</body>"}}`); out["data"].(map[string]any)["is_edited"] != true {
		t.Errorf("edit: %v", out)
	}
	call(t, s, "DELETE", "/stories/st3", "")
	if _, out := call(t, s, "GET", "/tasks/t1/stories", ""); len(out["data"].([]any)) != 4 {
		t.Errorf("story not deleted: %v", out)
	}
	if code, _ := call(t, s, "GET", "/events", ""); code != http.StatusPreconditionFailed {
		t.Errorf("events without sync = %d", code)
	}
}

func TestDemoSearch(t *testing.T) {
	s := New()

	// 1. text 부분 일치(대소문자 무시)
	code, out := call(t, s, "GET", "/workspaces/w1/tasks/search?text=PRICING", "")
	if code != 200 {
		t.Fatalf("text search = %d", code)
	}
	items := out["data"].([]any)
	if len(items) != 1 || items[0].(map[string]any)["gid"] != "t1" {
		t.Fatalf("text search unexpected: %v", items)
	}

	// 2. created_by.any=me 필터
	code, out = call(t, s, "GET", "/workspaces/w1/tasks/search?created_by.any=me", "")
	if code != 200 {
		t.Fatalf("created_by search = %d", code)
	}
	items = out["data"].([]any)
	if len(items) != 4 {
		t.Fatalf("created_by=me count = %d, want 4: %v", len(items), items)
	}
	for _, raw := range items {
		cb := raw.(map[string]any)["created_by"].(map[string]any)["gid"]
		if cb != me {
			t.Fatalf("expected created_by=%s, got %v", me, cb)
		}
	}

	// 3. 기존 assigned_by.any=me 동작 유지(미완료 2건: t12, t13)
	code, out = call(t, s, "GET", "/workspaces/w1/tasks/search?assigned_by.any=me&completed=false", "")
	if code != 200 {
		t.Fatalf("assigned_by search = %d", code)
	}
	items = out["data"].([]any)
	if len(items) != 2 {
		t.Fatalf("assigned_by=me open count = %d, want 2: %v", len(items), items)
	}
}

func TestDemoProjects(t *testing.T) {
	s := New()

	// 기본 3개 프로젝트 조회
	code, out := call(t, s, "GET", "/projects?workspace=w1&archived=false", "")
	if code != 200 {
		t.Fatalf("GET /projects = %d", code)
	}
	items := out["data"].([]any)
	if len(items) != 3 {
		t.Fatalf("initial projects count = %d, want 3", len(items))
	}

	// 새 프로젝트 생성 후 전체 목록·팀 목록·섹션 조회 반영 확인
	code, created := call(t, s, "POST", "/projects", `{"data":{"workspace":"w1","name":"Demo Roadmap","team":"tm2","default_view":"board","privacy_setting":"private_to_team","color":"dark-purple","notes":"hello"}}`)
	if code != 200 {
		t.Fatalf("POST /projects = %d", code)
	}
	proj := created["data"].(map[string]any)
	gid, _ := proj["gid"].(string)
	if gid == "" || proj["name"] != "Demo Roadmap" || proj["color"] != "dark-purple" || proj["icon"] != "board" {
		t.Fatalf("unexpected created project: %v", proj)
	}

	code, out = call(t, s, "GET", "/projects?workspace=w1&archived=false", "")
	if code != 200 || len(out["data"].([]any)) != 4 {
		t.Fatalf("projects after create: code=%d data=%v", code, out)
	}
	code, secs := call(t, s, "GET", "/projects/"+gid+"/sections", "")
	if code != 200 || len(secs["data"].([]any)) == 0 {
		t.Fatalf("sections for created project: code=%d data=%v", code, secs)
	}
}

func TestDemoPortfolios(t *testing.T) {
	s := New()

	// 기본 포트폴리오 상세 및 항목 조회
	code, out := call(t, s, "GET", "/portfolios/pf1", "")
	if code != 200 || out["data"].(map[string]any)["name"] != "Product Roadmap" {
		t.Fatalf("GET /portfolios/pf1 = %d %v", code, out)
	}
	code, itemsOut := call(t, s, "GET", "/portfolios/pf1/items", "")
	if code != 200 || len(itemsOut["data"].([]any)) != 2 {
		t.Fatalf("GET /portfolios/pf1/items = %d %v", code, itemsOut)
	}

	// 새 포트폴리오 생성
	code, created := call(t, s, "POST", "/portfolios", `{"data":{"workspace":"w1","name":"Q4 Goals","color":"dark-teal"}}`)
	if code != 200 {
		t.Fatalf("POST /portfolios = %d %v", code, created)
	}
	pfGID, _ := created["data"].(map[string]any)["gid"].(string)
	if pfGID == "" {
		t.Fatalf("missing created portfolio gid: %v", created)
	}

	// 항목 추가 및 제거
	code, _ = call(t, s, "POST", "/portfolios/"+pfGID+"/addItem", `{"data":{"item":"p3"}}`)
	if code != 200 {
		t.Fatalf("POST addItem = %d", code)
	}
	code, itemsOut = call(t, s, "GET", "/portfolios/"+pfGID+"/items", "")
	if code != 200 || len(itemsOut["data"].([]any)) != 1 || itemsOut["data"].([]any)[0].(map[string]any)["gid"] != "p3" {
		t.Fatalf("items after addItem: %d %v", code, itemsOut)
	}

	code, _ = call(t, s, "POST", "/portfolios/"+pfGID+"/removeItem", `{"data":{"item":"p3"}}`)
	if code != 200 {
		t.Fatalf("POST removeItem = %d", code)
	}
	code, itemsOut = call(t, s, "GET", "/portfolios/"+pfGID+"/items", "")
	if code != 200 || len(itemsOut["data"].([]any)) != 0 {
		t.Fatalf("items after removeItem: %d %v", code, itemsOut)
	}
}

func TestDemoTeamsAndInvite(t *testing.T) {
	s := New()

	// 기본 팀 상세 및 멤버 조회
	code, out := call(t, s, "GET", "/teams/tm1", "")
	if code != 200 || out["data"].(map[string]any)["name"] != "Product" {
		t.Fatalf("GET /teams/tm1 = %d %v", code, out)
	}
	code, usersOut := call(t, s, "GET", "/teams/tm1/users", "")
	if code != 200 || len(usersOut["data"].([]any)) != 4 {
		t.Fatalf("GET /teams/tm1/users = %d %v", code, usersOut)
	}

	// 새 팀 생성 후 목록·상세 반영 확인
	code, created := call(t, s, "POST", "/teams", `{"data":{"organization":"w1","name":"Platform","description":"Core infra","visibility":"secret"}}`)
	if code != 200 {
		t.Fatalf("POST /teams = %d %v", code, created)
	}
	tmGID, _ := created["data"].(map[string]any)["gid"].(string)
	if tmGID == "" {
		t.Fatalf("missing created team gid: %v", created)
	}
	code, teamsOut := call(t, s, "GET", "/users/me/teams", "")
	if code != 200 || len(teamsOut["data"].([]any)) != 3 {
		t.Fatalf("teams after create: %d %v", code, teamsOut)
	}

	// 팀 멤버 초대(addUser) 및 제거(removeUser)
	code, _ = call(t, s, "POST", "/teams/"+tmGID+"/addUser", `{"data":{"user":"newbie@example.com"}}`)
	if code != 200 {
		t.Fatalf("POST addUser = %d", code)
	}
	code, usersOut = call(t, s, "GET", "/teams/"+tmGID+"/users", "")
	if code != 200 || len(usersOut["data"].([]any)) != 2 {
		t.Fatalf("team users after addUser = %d %v", code, usersOut)
	}
	code, _ = call(t, s, "POST", "/teams/"+tmGID+"/removeUser", `{"data":{"user":"newbie@example.com"}}`)
	if code != 200 {
		t.Fatalf("POST removeUser = %d", code)
	}
	code, usersOut = call(t, s, "GET", "/teams/"+tmGID+"/users", "")
	if code != 200 || len(usersOut["data"].([]any)) != 1 {
		t.Fatalf("team users after removeUser = %d %v", code, usersOut)
	}

	// 워크스페이스 초대(addUser) 후 typeahead 반영
	code, _ = call(t, s, "POST", "/workspaces/w1/addUser", `{"data":{"user":"guest@example.com"}}`)
	if code != 200 {
		t.Fatalf("POST workspace addUser = %d", code)
	}
	code, taOut := call(t, s, "GET", "/workspaces/w1/typeahead?resource_type=user&query=guest", "")
	if code != 200 || len(taOut["data"].([]any)) != 1 {
		t.Fatalf("typeahead after workspace invite = %d %v", code, taOut)
	}
}

func TestDemoSectionDuplicateAndCSVImport(t *testing.T) {
	s := New()

	// 1. 섹션 단건 조회 및 섹션 작업 조회
	code, secOut := call(t, s, "GET", "/sections/ps1", "")
	if code != 200 || secOut["data"].(map[string]any)["name"] != "To do" {
		t.Fatalf("GET /sections/ps1 = %d %v", code, secOut)
	}
	code, secTasks := call(t, s, "GET", "/sections/ps1/tasks", "")
	if code != 200 || len(secTasks["data"].([]any)) == 0 {
		t.Fatalf("GET /sections/ps1/tasks = %d %v", code, secTasks)
	}

	// 2. 새 섹션 생성(insert_after) → 작업 복제 → job 조회 → 새 섹션에 추가
	code, newSecOut := call(t, s, "POST", "/projects/p1/sections", `{"data":{"name":"Copy of To do","insert_after":"ps1"}}`)
	if code != 200 {
		t.Fatalf("POST /projects/p1/sections = %d", code)
	}
	newSecGID := newSecOut["data"].(map[string]any)["gid"].(string)

	code, dupOut := call(t, s, "POST", "/tasks/t3/duplicate", `{"data":{"name":"Prepare launch checklist"}}`)
	if code != 200 {
		t.Fatalf("POST /tasks/t3/duplicate = %d", code)
	}
	jobData := dupOut["data"].(map[string]any)
	jobGID := jobData["gid"].(string)
	newTaskGID := jobData["new_task"].(map[string]any)["gid"].(string)

	code, jobOut := call(t, s, "GET", "/jobs/"+jobGID, "")
	if code != 200 || jobOut["data"].(map[string]any)["status"] != "succeeded" {
		t.Fatalf("GET /jobs/%s = %d %v", jobGID, code, jobOut)
	}
	code, _ = call(t, s, "POST", "/sections/"+newSecGID+"/addTask", `{"data":{"task":"`+newTaskGID+`"}}`)
	if code != 200 {
		t.Fatalf("POST addTask = %d", code)
	}
	code, newSecTasks := call(t, s, "GET", "/sections/"+newSecGID+"/tasks", "")
	if code != 200 || len(newSecTasks["data"].([]any)) != 1 {
		t.Fatalf("GET new section tasks = %d %v", code, newSecTasks)
	}

	// 3. CSV 가져오기 경로: POST /tasks(projects·notes·due_on) 후 섹션 배치
	code, createdOut := call(t, s, "POST", "/tasks", `{"data":{"workspace":"w1","name":"Imported task","projects":["p1"],"notes":"from csv","due_on":"2026-12-31"}}`)
	if code != 200 {
		t.Fatalf("POST /tasks = %d", code)
	}
	created := createdOut["data"].(map[string]any)
	if created["due_on"] != "2026-12-31" || created["notes"] != "from csv" {
		t.Fatalf("unexpected created task: %v", created)
	}
}

func TestDemoUserProfileAndCustomize(t *testing.T) {
	s := New()

	// 1. 사용자 프로필·소속 팀·미완료 담당 작업 조회
	code, userOut := call(t, s, "GET", "/users/u2", "")
	if code != 200 || userOut["data"].(map[string]any)["name"] != "Jordan Lee" {
		t.Fatalf("GET /users/u2 = %d %v", code, userOut)
	}
	code, teamsOut := call(t, s, "GET", "/users/u2/teams?organization=w1", "")
	if code != 200 || len(teamsOut["data"].([]any)) != 1 {
		t.Fatalf("GET /users/u2/teams = %d %v", code, teamsOut)
	}
	code, tasksOut := call(t, s, "GET", "/tasks?assignee=u2&workspace=w1&completed_since=now", "")
	if code != 200 || len(tasksOut["data"].([]any)) == 0 {
		t.Fatalf("GET /tasks?assignee=u2 = %d %v", code, tasksOut)
	}

	// 2. 프로젝트 Customize 조회(템플릿 + 워크스페이스 커스텀 필드)
	code, tplsOut := call(t, s, "GET", "/task_templates?project=p1", "")
	if code != 200 || len(tplsOut["data"].([]any)) != 2 {
		t.Fatalf("GET /task_templates = %d %v", code, tplsOut)
	}
	code, cfsOut := call(t, s, "GET", "/workspaces/w1/custom_fields", "")
	if code != 200 || len(cfsOut["data"].([]any)) < 4 {
		t.Fatalf("GET /workspaces/w1/custom_fields = %d %v", code, cfsOut)
	}

	// 3. 새 커스텀 필드 생성·연결·제거
	code, newCFOut := call(t, s, "POST", "/custom_fields", `{"data":{"workspace":"w1","name":"Notes URL","resource_subtype":"text"}}`)
	if code != 200 {
		t.Fatalf("POST /custom_fields = %d", code)
	}
	newCFGID := newCFOut["data"].(map[string]any)["gid"].(string)
	code, _ = call(t, s, "POST", "/projects/p1/addCustomFieldSetting", `{"data":{"custom_field":"`+newCFGID+`"}}`)
	if code != 200 {
		t.Fatalf("POST addCustomFieldSetting = %d", code)
	}
	code, projOut := call(t, s, "GET", "/projects/p1", "")
	if code != 200 || len(projOut["data"].(map[string]any)["custom_field_settings"].([]any)) != 3 {
		t.Fatalf("GET /projects/p1 custom_field_settings = %d %v", code, projOut)
	}
	code, _ = call(t, s, "POST", "/projects/p1/removeCustomFieldSetting", `{"data":{"custom_field":"`+newCFGID+`"}}`)
	if code != 200 {
		t.Fatalf("POST removeCustomFieldSetting = %d", code)
	}

	// 4. 태스크 템플릿 실행
	code, instOut := call(t, s, "POST", "/task_templates/tt1/instantiateTask", `{"data":{"name":"Demo bug"}}`)
	if code != 200 {
		t.Fatalf("POST instantiateTask = %d", code)
	}
	instData := instOut["data"].(map[string]any)
	newTaskGID := instData["new_task"].(map[string]any)["gid"].(string)
	code, taskOut := call(t, s, "GET", "/tasks/"+newTaskGID, "")
	if code != 200 || taskOut["data"].(map[string]any)["name"] != "Demo bug" {
		t.Fatalf("GET instantiated task = %d %v", code, taskOut)
	}
}

func asJSON(v any) string { b, _ := json.Marshal(v); return string(b) }


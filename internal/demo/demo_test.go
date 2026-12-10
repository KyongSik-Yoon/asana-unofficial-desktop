package demo

import (
	"bytes"
	"encoding/json"
	"mime/multipart"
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
	// 하위 작업은 실제 API 처럼 parent.projects(상속 프로젝트)를 함께 준다
	if _, out := call(t, s, "GET", "/tasks/t1s1", ""); !strings.Contains(asJSON(out["data"].(map[string]any)["parent"]), `"projects":[{`) {
		t.Errorf("subtask parent.projects: %v", out)
	}
	if _, out := call(t, s, "GET", "/tasks/t1/subtasks", ""); !strings.Contains(asJSON(out["data"]), `"parent":{"gid":"t1","name":`) || !strings.Contains(asJSON(out["data"]), `"projects":[{`) {
		t.Errorf("subtasks parent.projects: %v", out)
	}
	if _, ok := s.tasks["t1s1"]["parent"].(obj)["projects"]; ok {
		t.Errorf("stored subtask mutated")
	}
	// 멤버십의 프로젝트는 실제 데몬이 받는 것처럼 색·아이콘을 함께 준다(상세 패널의 프로젝트 색 네모)
	if _, out := call(t, s, "GET", "/tasks/t1", ""); !strings.Contains(asJSON(out["data"].(map[string]any)["memberships"]), `"color":"`+s.projects["p1"].color+`"`) {
		t.Errorf("membership project color: %v", out["data"].(map[string]any)["memberships"])
	}
	// 담당자 지우기(null) 뒤에도 목록이 깨지지 않는다
	call(t, s, "PUT", "/tasks/t2", `{"data":{"assignee":null,"completed":true}}`)
	if code, out := call(t, s, "GET", "/user_task_lists/L1/tasks", ""); code != 200 || strings.Contains(asJSON(out), `"t2"`) {
		t.Errorf("my tasks after unassign: %d %v", code, out)
	}
	call(t, s, "POST", "/tasks/t1/stories", `{"data":{"text":"hi"}}`)
	if _, out := call(t, s, "GET", "/tasks/t1/stories", ""); len(out["data"].([]any)) != 5 {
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
	if _, out := call(t, s, "GET", "/tasks/t1/stories", ""); len(out["data"].([]any)) != 5 {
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

// callDecode 는 데모 API 응답의 data 필드를 지정된 Go 타입으로 엄격히 언마샬한다(localapi 의 aTask/aUser 디코딩과 동일 계약).
func callDecode(t *testing.T, h http.Handler, method, path, body string, out any) int {
	t.Helper()
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(method, path, strings.NewReader(body)))
	if out != nil && rec.Code == 200 {
		var env struct {
			Data json.RawMessage `json:"data"`
		}
		if err := json.Unmarshal(rec.Body.Bytes(), &env); err != nil {
			t.Fatalf("%s %s envelope decode failed: %v (body=%s)", method, path, err, rec.Body.String())
		}
		if err := json.Unmarshal(env.Data, out); err != nil {
			t.Fatalf("%s %s data decode failed: %v (data=%s)", method, path, err, string(env.Data))
		}
	}
	return rec.Code
}

type decodedUser struct {
	GID   string `json:"gid"`
	Name  string `json:"name"`
	Email string `json:"email"`
}

type decodedRef struct {
	GID  string `json:"gid"`
	Name string `json:"name"`
}

type decodedTask struct {
	GID             string       `json:"gid"`
	Name            string       `json:"name"`
	Completed       bool         `json:"completed"`
	CompletedAt     *string      `json:"completed_at"`
	ResourceSubtype string       `json:"resource_subtype"`
	ApprovalStatus  string       `json:"approval_status"`
	HTMLNotes       string       `json:"html_notes"`
	Assignee        *decodedUser `json:"assignee"`
	CustomType      *decodedRef  `json:"custom_type"`
	CustomStatus    *struct {
		GID   string `json:"gid"`
		Name  string `json:"name"`
		Color string `json:"color"`
	} `json:"custom_type_status_option"`
	Projects    []decodedRef `json:"projects"`
	Memberships []struct {
		Project *decodedRef `json:"project"`
		Section *decodedRef `json:"section"`
	} `json:"memberships"`
	Tags         []decodedRef `json:"tags"`
	Followers    []decodedUser `json:"followers"`
	Dependencies []struct {
		GID       string `json:"gid"`
		Name      string `json:"name"`
		Completed bool   `json:"completed"`
	} `json:"dependencies"`
	Dependents []struct {
		GID       string `json:"gid"`
		Name      string `json:"name"`
		Completed bool   `json:"completed"`
	} `json:"dependents"`
	CustomFields []struct {
		GID          string   `json:"gid"`
		Name         string   `json:"name"`
		Type         string   `json:"type"`
		DisplayValue *string  `json:"display_value"`
		NumberValue  *float64 `json:"number_value"`
		TextValue    *string  `json:"text_value"`
		EnumValue    *struct {
			GID   string `json:"gid"`
			Name  string `json:"name"`
			Color string `json:"color"`
		} `json:"enum_value"`
		DateValue *struct {
			Date *string `json:"date"`
		} `json:"date_value"`
	} `json:"custom_fields"`
}

func TestDemoTaskPutAndStrictDecoding(t *testing.T) {
	s := New()

	// 1. 담당자를 문자열 GID 로 변경해도 재조회 시 aUser 객체로 정상 디코딩된다
	var tk decodedTask
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"assignee":"u2"}}`, &tk); code != 200 {
		t.Fatalf("PUT assignee=u2 = %d", code)
	}
	if tk.Assignee == nil || tk.Assignee.GID != "u2" || tk.Assignee.Name != "Jordan Lee" {
		t.Fatalf("unexpected assignee after PUT: %+v", tk.Assignee)
	}
	var fetched decodedTask
	if code := callDecode(t, s, "GET", "/tasks/t1", "", &fetched); code != 200 || fetched.Assignee == nil || fetched.Assignee.GID != "u2" {
		t.Fatalf("GET /tasks/t1 after assignee update: code=%d assignee=%+v", code, fetched.Assignee)
	}

	// 담당자 해제("") 및 null → nil
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"assignee":""}}`, &tk); code != 200 || tk.Assignee != nil {
		t.Fatalf("PUT assignee='' = %d assignee=%+v", code, tk.Assignee)
	}
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"assignee":"me"}}`, &tk); code != 200 || tk.Assignee == nil || tk.Assignee.GID != "u1" {
		t.Fatalf("PUT assignee='me' = %d assignee=%+v", code, tk.Assignee)
	}
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"assignee":null}}`, &tk); code != 200 || tk.Assignee != nil {
		t.Fatalf("PUT assignee=null = %d assignee=%+v", code, tk.Assignee)
	}

	// 2. completed 토글: true 시 completed_at 설정, false 시 nil 초기화
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"completed":true}}`, &tk); code != 200 || !tk.Completed || tk.CompletedAt == nil {
		t.Fatalf("PUT completed=true = %d completed=%v completed_at=%v", code, tk.Completed, tk.CompletedAt)
	}
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"completed":false}}`, &tk); code != 200 || tk.Completed || tk.CompletedAt != nil {
		t.Fatalf("PUT completed=false = %d completed=%v completed_at=%v", code, tk.Completed, tk.CompletedAt)
	}

	// 3. custom_type_status_option 문자열 GID → 객체 변환 및 해제
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"custom_type_status_option":"ctso2"}}`, &tk); code != 200 {
		t.Fatalf("PUT custom_type_status_option = %d", code)
	}
	if tk.CustomStatus == nil || tk.CustomStatus.GID != "ctso2" || tk.CustomStatus.Name != "In progress" || tk.CustomType == nil || tk.CustomType.GID != "ct1" {
		t.Fatalf("unexpected custom_status/custom_type: %+v / %+v", tk.CustomStatus, tk.CustomType)
	}
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"custom_type_status_option":""}}`, &tk); code != 200 || tk.CustomStatus != nil {
		t.Fatalf("PUT clear custom_type_status_option = %d status=%+v", code, tk.CustomStatus)
	}

	// 4. custom_fields 맵 업데이트(enum, number, date, text) 후 배열 스키마 유지
	if code := callDecode(t, s, "PUT", "/tasks/t1", `{"data":{"custom_fields":{"cf1":"cfo2","cf2":8,"cf3":{"date":"2026-12-20"},"cf4":"https://example.com/spec"}}}`, &tk); code != 200 {
		t.Fatalf("PUT custom_fields = %d", code)
	}
	found := map[string]bool{}
	for _, cf := range tk.CustomFields {
		found[cf.GID] = true
		switch cf.GID {
		case "cf1":
			if cf.EnumValue == nil || cf.EnumValue.GID != "cfo2" || cf.DisplayValue == nil || *cf.DisplayValue != "Medium" {
				t.Fatalf("cf1 mismatch: %+v", cf)
			}
		case "cf2":
			if cf.NumberValue == nil || *cf.NumberValue != 8 || cf.DisplayValue == nil || *cf.DisplayValue != "8" {
				t.Fatalf("cf2 mismatch: %+v", cf)
			}
		case "cf3":
			if cf.DateValue == nil || cf.DateValue.Date == nil || *cf.DateValue.Date != "2026-12-20" {
				t.Fatalf("cf3 mismatch: %+v", cf)
			}
		case "cf4":
			if cf.TextValue == nil || *cf.TextValue != "https://example.com/spec" {
				t.Fatalf("cf4 mismatch: %+v", cf)
			}
		}
	}
	for _, want := range []string{"cf1", "cf2", "cf3", "cf4"} {
		if !found[want] {
			t.Fatalf("missing custom field %s in %+v", want, tk.CustomFields)
		}
	}

	// 5. DELETE /tasks/{gid}: 작업 삭제 및 섹션/프로젝트 목록에서 제거
	if code, _ := call(t, s, "DELETE", "/tasks/t11", ""); code != 200 {
		t.Fatalf("DELETE /tasks/t11 = %d", code)
	}
	if code, _ := call(t, s, "GET", "/tasks/t11", ""); code != 404 {
		t.Fatalf("GET deleted task = %d, want 404", code)
	}
	code, secTasks := call(t, s, "GET", "/sections/ps1/tasks", "")
	if code != 200 || strings.Contains(asJSON(secTasks["data"]), `"t11"`) {
		t.Fatalf("deleted task still in section: %d %v", code, secTasks)
	}
}

func TestDemoTaskCreateSubtaskAndSectionOrdering(t *testing.T) {
	s := New()

	// 1. POST /tasks: memberships, resource_subtype, html_notes, assignee: null 반영
	var tk decodedTask
	code := callDecode(t, s, "POST", "/tasks", `{"data":{
		"workspace":"w1",
		"name":"Review launch approval",
		"memberships":[{"project":"p1","section":"ps3"}],
		"resource_subtype":"approval",
		"html_notes":"<body>Please <strong>approve</strong></body>",
		"assignee":null
	}}`, &tk)
	if code != 200 {
		t.Fatalf("POST /tasks = %d", code)
	}
	if tk.ResourceSubtype != "approval" || tk.ApprovalStatus != "pending" {
		t.Fatalf("unexpected subtype/approval: %+v", tk)
	}
	if tk.HTMLNotes != "<body>Please <strong>approve</strong></body>" {
		t.Fatalf("unexpected html_notes: %q", tk.HTMLNotes)
	}
	if tk.Assignee != nil {
		t.Fatalf("expected nil assignee, got %+v", tk.Assignee)
	}
	if len(tk.Memberships) != 1 || tk.Memberships[0].Project.GID != "p1" || tk.Memberships[0].Section.GID != "ps3" {
		t.Fatalf("unexpected memberships: %+v", tk.Memberships)
	}

	// milestone subtype 도 지원
	var msTask decodedTask
	if code := callDecode(t, s, "POST", "/tasks", `{"data":{"workspace":"w1","name":"GA Release","resource_subtype":"milestone"}}`, &msTask); code != 200 || msTask.ResourceSubtype != "milestone" {
		t.Fatalf("POST milestone task = %d %+v", code, msTask)
	}

	// 2. 없는 부모 작업에 하위 작업 생성 시 패닉 대신 404 반환
	if code, _ := call(t, s, "POST", "/tasks/no-such-task/subtasks", `{"data":{"name":"orphan"}}`); code != 404 {
		t.Fatalf("POST subtask on missing parent = %d, want 404", code)
	}

	// 3. 섹션 addTask 의 insert_before 및 insert_after 순서 검증
	// ps1 초기 작업: t3, t11, t13
	if code, _ := call(t, s, "POST", "/sections/ps1/addTask", `{"data":{"task":"t13","insert_before":"t3"}}`); code != 200 {
		t.Fatalf("addTask insert_before = %d", code)
	}
	getSectionOrder := func(sec string) string {
		code, secTasks := call(t, s, "GET", "/sections/"+sec+"/tasks", "")
		if code != 200 {
			t.Fatalf("GET /sections/%s/tasks = %d", sec, code)
		}
		var res []string
		for _, item := range secTasks["data"].([]any) {
			res = append(res, item.(map[string]any)["gid"].(string))
		}
		return strings.Join(res, ",")
	}
	if ord := getSectionOrder("ps1"); ord != "t13,t3,t11" {
		t.Fatalf("order after insert_before = %s, want t13,t3,t11", ord)
	}
	if code, _ := call(t, s, "POST", "/sections/ps1/addTask", `{"data":{"task":"t13","insert_after":"t3"}}`); code != 200 {
		t.Fatalf("addTask insert_after = %d", code)
	}
	if ord := getSectionOrder("ps1"); ord != "t3,t13,t11" {
		t.Fatalf("order after insert_after = %s, want t3,t13,t11", ord)
	}

	// 4. 섹션 이름 변경(PUT) 및 빈 섹션 삭제(DELETE)
	code, out := call(t, s, "PUT", "/sections/ps1", `{"data":{"name":"Backlog"}}`)
	if code != 200 || out["data"].(map[string]any)["name"] != "Backlog" {
		t.Fatalf("PUT /sections/ps1 = %d %v", code, out)
	}
	if code, _ = call(t, s, "DELETE", "/sections/ps1", ""); code != 400 {
		t.Fatalf("DELETE non-empty section = %d, want 400", code)
	}
	code, newSec := call(t, s, "POST", "/projects/p1/sections", `{"data":{"name":"Temp"}}`)
	if code != 200 {
		t.Fatalf("POST section = %d", code)
	}
	tempGID := newSec["data"].(map[string]any)["gid"].(string)
	if code, _ = call(t, s, "DELETE", "/sections/"+tempGID, ""); code != 200 {
		t.Fatalf("DELETE empty section = %d, want 200", code)
	}
	if code, _ = call(t, s, "GET", "/sections/"+tempGID, ""); code != 404 {
		t.Fatalf("GET deleted section = %d, want 404", code)
	}
}

func TestDemoTaskRelations(t *testing.T) {
	s := New()

	// addProject / removeProject
	if code, _ := call(t, s, "POST", "/tasks/t1/addProject", `{"data":{"project":"p2","section":"qs2"}}`); code != 200 {
		t.Fatalf("addProject = %d", code)
	}
	var tk decodedTask
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	if !strings.Contains(asJSON(tk.Projects), `"p2"`) || !strings.Contains(asJSON(tk.Memberships), `"qs2"`) {
		t.Fatalf("addProject not reflected: projects=%+v memberships=%+v", tk.Projects, tk.Memberships)
	}
	if code, _ := call(t, s, "POST", "/tasks/t1/removeProject", `{"data":{"project":"p2"}}`); code != 200 {
		t.Fatalf("removeProject = %d", code)
	}
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	if strings.Contains(asJSON(tk.Projects), `"p2"`) {
		t.Fatalf("removeProject not reflected: %+v", tk.Projects)
	}

	// addTag / removeTag
	code, tagOut := call(t, s, "POST", "/tags", `{"data":{"name":"backend","color":"dark-teal"}}`)
	if code != 200 {
		t.Fatalf("POST /tags = %d", code)
	}
	tagGID := tagOut["data"].(map[string]any)["gid"].(string)
	if code, _ := call(t, s, "POST", "/tasks/t1/addTag", `{"data":{"tag":"`+tagGID+`"}}`); code != 200 {
		t.Fatalf("addTag = %d", code)
	}
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	if !strings.Contains(asJSON(tk.Tags), `"`+tagGID+`"`) {
		t.Fatalf("addTag not reflected: %+v", tk.Tags)
	}
	if code, _ := call(t, s, "POST", "/tasks/t1/removeTag", `{"data":{"tag":"`+tagGID+`"}}`); code != 200 {
		t.Fatalf("removeTag = %d", code)
	}
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	if strings.Contains(asJSON(tk.Tags), `"`+tagGID+`"`) {
		t.Fatalf("removeTag not reflected: %+v", tk.Tags)
	}

	// addDependencies / removeDependencies (양방향 반영 검증)
	if code, _ := call(t, s, "POST", "/tasks/t1/addDependencies", `{"data":{"dependencies":["t2"]}}`); code != 200 {
		t.Fatalf("addDependencies = %d", code)
	}
	var t2 decodedTask
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	callDecode(t, s, "GET", "/tasks/t2", "", &t2)
	if len(tk.Dependencies) != 1 || tk.Dependencies[0].GID != "t2" || len(t2.Dependents) != 1 || t2.Dependents[0].GID != "t1" {
		t.Fatalf("dependencies not reciprocated: t1.deps=%+v t2.dependents=%+v", tk.Dependencies, t2.Dependents)
	}
	if code, _ := call(t, s, "POST", "/tasks/t1/removeDependencies", `{"data":{"dependencies":["t2"]}}`); code != 200 {
		t.Fatalf("removeDependencies = %d", code)
	}
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	callDecode(t, s, "GET", "/tasks/t2", "", &t2)
	if len(tk.Dependencies) != 0 || len(t2.Dependents) != 0 {
		t.Fatalf("removeDependencies not reciprocated: t1=%+v t2=%+v", tk.Dependencies, t2.Dependents)
	}

	// addDependents / removeDependents
	if code, _ := call(t, s, "POST", "/tasks/t1/addDependents", `{"data":{"dependents":["t3"]}}`); code != 200 {
		t.Fatalf("addDependents = %d", code)
	}
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	if len(tk.Dependents) != 1 || tk.Dependents[0].GID != "t3" {
		t.Fatalf("addDependents not reflected: %+v", tk.Dependents)
	}
	if code, _ := call(t, s, "POST", "/tasks/t1/removeDependents", `{"data":{"dependents":["t3"]}}`); code != 200 {
		t.Fatalf("removeDependents = %d", code)
	}
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	if len(tk.Dependents) != 0 {
		t.Fatalf("removeDependents not reflected: %+v", tk.Dependents)
	}

	// addFollowers / removeFollowers
	if code, _ := call(t, s, "POST", "/tasks/t1/addFollowers", `{"data":{"followers":["u4"]}}`); code != 200 {
		t.Fatalf("addFollowers = %d", code)
	}
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	if !strings.Contains(asJSON(tk.Followers), `"u4"`) {
		t.Fatalf("addFollowers not reflected: %+v", tk.Followers)
	}
	if code, _ := call(t, s, "POST", "/tasks/t1/removeFollowers", `{"data":{"followers":["u4"]}}`); code != 200 {
		t.Fatalf("removeFollowers = %d", code)
	}
	callDecode(t, s, "GET", "/tasks/t1", "", &tk)
	if strings.Contains(asJSON(tk.Followers), `"u4"`) {
		t.Fatalf("removeFollowers not reflected: %+v", tk.Followers)
	}
}

func TestDemoProjectMutationsStatusJobsAnd404(t *testing.T) {
	s := New()

	// 1. 존재하지 않는 프로젝트는 404 반환
	if code, _ := call(t, s, "GET", "/projects/no-such-proj", ""); code != 404 {
		t.Fatalf("GET missing project = %d, want 404", code)
	}

	// 2. PUT /projects/{gid}: 이름·색·아이콘·설명·공개범위·보관 수정
	code, out := call(t, s, "PUT", "/projects/p1", `{"data":{"name":"Web v3","color":"dark-teal","icon":"star","notes":"Updated notes","privacy_setting":"private_to_team"}}`)
	if code != 200 {
		t.Fatalf("PUT /projects/p1 = %d %v", code, out)
	}
	p := out["data"].(map[string]any)
	if p["name"] != "Web v3" || p["color"] != "dark-teal" || p["icon"] != "star" || p["notes"] != "Updated notes" || p["privacy_setting"] != "private_to_team" {
		t.Fatalf("updated project mismatch: %v", p)
	}

	// 3. 프로젝트 멤버 추가/제거
	if code, _ = call(t, s, "POST", "/projects/p1/addMembers", `{"data":{"members":["u5"]}}`); code != 200 {
		t.Fatalf("addMembers = %d", code)
	}
	_, out = call(t, s, "GET", "/projects/p1", "")
	if !strings.Contains(asJSON(out["data"].(map[string]any)["members"]), `"u5"`) {
		t.Fatalf("u5 not in project members: %v", out)
	}
	if code, _ = call(t, s, "POST", "/projects/p1/removeMembers", `{"data":{"members":["u5"]}}`); code != 200 {
		t.Fatalf("removeMembers = %d", code)
	}
	_, out = call(t, s, "GET", "/projects/p1", "")
	if strings.Contains(asJSON(out["data"].(map[string]any)["members"]), `"u5"`) {
		t.Fatalf("u5 not removed from project members: %v", out)
	}

	// 4. POST /status_updates → GET /status_updates 및 current_status_update 반영
	code, suOut := call(t, s, "POST", "/status_updates", `{"data":{"parent":"p1","status_type":"off_track","title":"Blocked on API","text":"Waiting for review"}}`)
	if code != 200 || suOut["data"].(map[string]any)["status_type"] != "off_track" {
		t.Fatalf("POST /status_updates = %d %v", code, suOut)
	}
	_, out = call(t, s, "GET", "/projects/p1", "")
	cur := out["data"].(map[string]any)["current_status_update"].(map[string]any)
	if cur["status_type"] != "off_track" || cur["title"] != "Blocked on API" {
		t.Fatalf("current_status_update mismatch: %v", cur)
	}
	_, listSU := call(t, s, "GET", "/status_updates?parent=p1", "")
	sus := listSU["data"].([]any)
	if len(sus) < 2 || sus[0].(map[string]any)["title"] != "Blocked on API" {
		t.Fatalf("status_updates list mismatch: %v", sus)
	}

	// 5. POST /projects/{gid}/duplicate + GET /jobs/{gid}
	code, dupOut := call(t, s, "POST", "/projects/p1/duplicate", `{"data":{"name":"Web v3 Copy"}}`)
	if code != 200 {
		t.Fatalf("POST /projects/p1/duplicate = %d %v", code, dupOut)
	}
	dupJob := dupOut["data"].(map[string]any)
	jobGID := dupJob["gid"].(string)
	newProjGID := dupJob["new_project"].(map[string]any)["gid"].(string)
	if dupJob["status"] != "succeeded" || newProjGID == "" {
		t.Fatalf("unexpected duplicate job: %v", dupJob)
	}
	code, jobOut := call(t, s, "GET", "/jobs/"+jobGID, "")
	if code != 200 || jobOut["data"].(map[string]any)["new_project"].(map[string]any)["gid"] != newProjGID {
		t.Fatalf("GET /jobs/%s = %d %v", jobGID, code, jobOut)
	}
	if code, _ = call(t, s, "GET", "/projects/"+newProjGID, ""); code != 200 {
		t.Fatalf("GET duplicated project = %d, want 200", code)
	}

	// 6. POST /projects/{gid}/saveAsTemplate + GET /jobs/{gid}
	code, tplOut := call(t, s, "POST", "/projects/p1/saveAsTemplate", `{"data":{"name":"Web Template"}}`)
	if code != 200 {
		t.Fatalf("POST saveAsTemplate = %d %v", code, tplOut)
	}
	tplJob := tplOut["data"].(map[string]any)
	tplJobGID := tplJob["gid"].(string)
	newTplGID := tplJob["new_project_template"].(map[string]any)["gid"].(string)
	code, tplJobGet := call(t, s, "GET", "/jobs/"+tplJobGID, "")
	if code != 200 || tplJobGet["data"].(map[string]any)["new_project_template"].(map[string]any)["gid"] != newTplGID {
		t.Fatalf("GET template job = %d %v", code, tplJobGet)
	}

	// 7. 프로젝트 보관(archived) 필터 및 DELETE /projects/{gid} 후 404
	if code, _ = call(t, s, "PUT", "/projects/"+newProjGID, `{"data":{"archived":true}}`); code != 200 {
		t.Fatalf("archive project = %d", code)
	}
	_, activeProjs := call(t, s, "GET", "/projects?archived=false", "")
	if strings.Contains(asJSON(activeProjs["data"]), `"`+newProjGID+`"`) {
		t.Fatalf("archived project still in archived=false list: %v", activeProjs)
	}
	if code, _ = call(t, s, "DELETE", "/projects/"+newProjGID, ""); code != 200 {
		t.Fatalf("DELETE project = %d", code)
	}
	if code, _ = call(t, s, "GET", "/projects/"+newProjGID, ""); code != 404 {
		t.Fatalf("GET deleted project = %d, want 404", code)
	}
}

func TestDemoNotificationsGoalsAttachmentsTypeaheadAndCustomTypes(t *testing.T) {
	s := New()

	// 1. 알림 읽음/안읽음 실제 반영
	code, out := call(t, s, "POST", "/users/me/notifications/markRead", `{"data":{"workspace":"w1","notification_gids":["n1","missing_notif"]}}`)
	if code != 200 {
		t.Fatalf("markRead = %d %v", code, out)
	}
	if failed := out["data"].(map[string]any)["failed_gids"].([]any); len(failed) != 1 || failed[0] != "missing_notif" {
		t.Fatalf("unexpected failed_gids: %v", failed)
	}
	findNotif := func(gid string) map[string]any {
		_, nOut := call(t, s, "GET", "/users/me/notifications", "")
		for _, raw := range nOut["data"].([]any) {
			n := raw.(map[string]any)
			if n["gid"] == gid {
				return n
			}
		}
		return nil
	}
	if n1 := findNotif("n1"); n1 == nil || n1["is_read"] != true {
		t.Fatalf("n1 should be read: %v", n1)
	}
	if code, _ = call(t, s, "POST", "/users/me/notifications/markUnread", `{"data":{"workspace":"w1","notification_gids":["n1"]}}`); code != 200 {
		t.Fatalf("markUnread = %d", code)
	}
	if n1 := findNotif("n1"); n1 == nil || n1["is_read"] != false {
		t.Fatalf("n1 should be unread: %v", n1)
	}

	// 2. 목표 생성(POST /goals)
	var goal decodedRef
	if code := callDecode(t, s, "POST", "/goals", `{"data":{"workspace":"w1","name":"Ship v2.0"}}`, &goal); code != 200 || goal.GID == "" || goal.Name != "Ship v2.0" {
		t.Fatalf("POST /goals = %d %+v", code, goal)
	}

	// 3. 첨부 생성(multipart POST /attachments), 조회, batch 집계, 삭제(DELETE /attachments/{gid})
	var buf bytes.Buffer
	mw := multipart.NewWriter(&buf)
	_ = mw.WriteField("parent", "t1")
	fw, _ := mw.CreateFormFile("file", "notes.txt")
	_, _ = fw.Write([]byte("hello attachment"))
	_ = mw.Close()
	req := httptest.NewRequest(http.MethodPost, "/attachments", &buf)
	req.Header.Set("Content-Type", mw.FormDataContentType())
	rec := httptest.NewRecorder()
	s.ServeHTTP(rec, req)
	if rec.Code != 200 {
		t.Fatalf("POST /attachments multipart = %d %s", rec.Code, rec.Body.String())
	}
	var attEnv struct {
		Data struct {
			GID  string `json:"gid"`
			Name string `json:"name"`
			Size int64  `json:"size"`
		} `json:"data"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &attEnv); err != nil || attEnv.Data.GID == "" || attEnv.Data.Name != "notes.txt" || attEnv.Data.Size != int64(len("hello attachment")) {
		t.Fatalf("unexpected attachment upload response: err=%v data=%+v", err, attEnv.Data)
	}
	attGID := attEnv.Data.GID
	code, attList := call(t, s, "GET", "/attachments?parent=t1", "")
	if code != 200 || len(attList["data"].([]any)) != 1 {
		t.Fatalf("GET /attachments?parent=t1 = %d %v", code, attList)
	}
	// batch 조회에서도 첨부 반영 확인
	code, batchOut := call(t, s, "POST", "/batch", `{"data":{"actions":[{"relative_path":"/attachments","method":"get","data":{"parent":"t1"}}]}}`)
	if code != 200 || !strings.Contains(asJSON(batchOut), `"`+attGID+`"`) {
		t.Fatalf("POST /batch attachments = %d %v", code, batchOut)
	}
	if code, _ = call(t, s, "DELETE", "/attachments/"+attGID, ""); code != 200 {
		t.Fatalf("DELETE /attachments/%s = %d", attGID, code)
	}
	code, attList = call(t, s, "GET", "/attachments?parent=t1", "")
	if code != 200 || len(attList["data"].([]any)) != 0 {
		t.Fatalf("GET /attachments after delete = %d %v", code, attList)
	}
	if code, _ = call(t, s, "GET", "/attachments/"+attGID, ""); code != 404 {
		t.Fatalf("GET deleted attachment = %d, want 404", code)
	}

	// 4. typeahead: resource_type=tag 및 count 제한 적용
	code, taTag := call(t, s, "GET", "/workspaces/w1/typeahead?resource_type=tag&query=des", "")
	if code != 200 {
		t.Fatalf("typeahead tag = %d", code)
	}
	tags := taTag["data"].([]any)
	if len(tags) != 1 || tags[0].(map[string]any)["gid"] != "tg1" {
		t.Fatalf("unexpected tag typeahead: %v", tags)
	}
	code, taLimited := call(t, s, "GET", "/workspaces/w1/typeahead?resource_type=user&count=2", "")
	if code != 200 || len(taLimited["data"].([]any)) != 2 {
		t.Fatalf("typeahead count=2 mismatch: %d %v", code, taLimited)
	}

	// 5. GET /custom_types/{gid} 는 배열이 아닌 객체 반환(localapi/abbr.go 계약 일치)
	var ct struct {
		GID           string `json:"gid"`
		Name          string `json:"name"`
		StatusOptions []struct {
			GID   string `json:"gid"`
			Name  string `json:"name"`
			Color string `json:"color"`
		} `json:"status_options"`
	}
	if code := callDecode(t, s, "GET", "/custom_types/ct1", "", &ct); code != 200 || ct.GID != "ct1" || len(ct.StatusOptions) != 3 {
		t.Fatalf("GET /custom_types/ct1 = %d %+v", code, ct)
	}
	var ctUnknown struct {
		GID           string `json:"gid"`
		Name          string `json:"name"`
		StatusOptions []any  `json:"status_options"`
	}
	if code := callDecode(t, s, "GET", "/custom_types/unknown_ct", "", &ctUnknown); code != 200 || ctUnknown.GID != "unknown_ct" || len(ctUnknown.StatusOptions) != 0 {
		t.Fatalf("GET /custom_types/unknown_ct = %d %+v", code, ctUnknown)
	}
}


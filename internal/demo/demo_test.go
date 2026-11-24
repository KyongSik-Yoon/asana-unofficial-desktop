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
	if code, _ := call(t, s, "GET", "/events", ""); code != http.StatusPreconditionFailed {
		t.Errorf("events without sync = %d", code)
	}
}

func asJSON(v any) string { b, _ := json.Marshal(v); return string(b) }

package localapi

import (
	"bufio"
	"context"
	"crypto/tls"
	"encoding/json"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/asana"
)

type fake struct {
	mu       sync.Mutex
	hits     map[string]int
	total    int32
	puts     []string
	posts    []string     // "path body" for POST /tasks and POST /sections/*/addTask
	modified string       // my-tasks modified_at, mutable
	events   int32        // GET /events call count
	ctFail   int32        // GET /custom_types/{gid} answers 500 when set
	ta       []url.Values // GET /workspaces/*/typeahead queries (raw-decoded), in arrival order
	taRaw    []string
	dupBody  string // last POST /tasks/t1/duplicate body
	cmtBody  string // last POST /tasks/t1/stories body
	dupPend  int32  // GET /jobs/j1 answers in_progress this many times before succeeded (-1 = forever, -2 = failed)
	jobPolls int32
}

func (f *fake) count(k string) int {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.hits[k]
}

func newFake(t *testing.T) (*fake, *httptest.Server) {
	f := &fake{hits: map[string]int{}, modified: "m1"}
	mux := http.NewServeMux()
	data := func(w http.ResponseWriter, s string) { io.WriteString(w, `{"data":`+s+`}`) }
	mux.HandleFunc("/", func(w http.ResponseWriter, r *http.Request) {
		t.Errorf("unexpected request %s %s", r.Method, r.URL)
		w.WriteHeader(404)
	})
	mux.HandleFunc("GET /users/me", func(w http.ResponseWriter, r *http.Request) {
		data(w, `{"gid":"u1","name":"Me","email":"me@x","photo":{"image_60x60":"https://s3.amazonaws.com/p.png"},"workspaces":[{"gid":"w1","name":"WS1"},{"gid":"w2","name":"WS2"}]}`)
	})
	mux.HandleFunc("GET /users/me/user_task_list", func(w http.ResponseWriter, r *http.Request) { data(w, `{"gid":"L1"}`) })
	mux.HandleFunc("GET /projects/L1/sections", func(w http.ResponseWriter, r *http.Request) {
		data(w, `[{"gid":"s1","name":"Recently assigned"},{"gid":"s2","name":"Today"}]`)
	})
	mux.HandleFunc("GET /user_task_lists/L1/tasks", func(w http.ResponseWriter, r *http.Request) {
		f.mu.Lock()
		mod := f.modified
		f.mu.Unlock()
		if r.URL.Query().Get("opt_fields") == "gid,modified_at" {
			data(w, `[{"gid":"t1","modified_at":"`+mod+`"}]`)
			return
		}
		if r.URL.Query().Get("completed_since") == "" {
			t.Error("completed_since missing")
		}
		data(w, `[{"gid":"t1","name":"A","completed":false,"assignee_section":{"gid":"s2"},"projects":[{"gid":"p1","name":"P","color":"dark-red","icon":"rocket"}],"assignee":{"gid":"u1","name":"Me","photo":null},
		"custom_type":{"gid":"ct1"},"custom_type_status_option":{"name":"On track","color":"green"},
		"followers":[{"gid":"f1","name":"F1","photo":{"image_60x60":"https://x/f1.png"}},{"gid":"f2","name":"F2"},{"gid":"f3","name":"F3"},{"gid":"f4","name":"F4"},{"gid":"f5","name":"F5"},{"gid":"f6","name":"F6"},{"gid":"f7","name":"F7"},{"gid":"f8","name":"F8"},{"gid":"f9","name":"F9"}]},
		{"gid":"t2","name":"B","completed":true,"completed_at":"2026-01-01T00:00:00Z","assignee_section":null,"parent":{"gid":"t1","name":"A"}}]`)
	})
	mux.HandleFunc("GET /custom_types/ct1", func(w http.ResponseWriter, r *http.Request) {
		if atomic.LoadInt32(&f.ctFail) != 0 {
			w.WriteHeader(500)
			io.WriteString(w, `{"errors":[{"message":"boom"}]}`)
			return
		}
		if r.URL.Query().Get("opt_fields") != "status_options.name" {
			t.Errorf("custom_types opt_fields: %q", r.URL.RawQuery)
		}
		data(w, `{"gid":"ct1","status_options":[{"name":"On track"},{"name":"On hold"},{"name":"At risk"}]}`)
	})
	mux.HandleFunc("GET /tasks/t1", func(w http.ResponseWriter, r *http.Request) {
		data(w, `{"gid":"t1","name":"A","notes":"n","html_notes":"<body>n</body>","created_at":"c","modified_at":"m",
		"created_by":{"gid":"u2","name":"Boss","photo":{"image_60x60":"https://x.asana.com/a.png"}},
		"followers":[{"gid":"u1","name":"Me"}],"num_subtasks":1,"custom_type":{"gid":"ct1","name":"Bug"},"custom_type_status_option":{"name":"At risk","color":"none"},"permalink_url":"https://app.asana.com/0/1/t1",
		"memberships":[{"project":{"gid":"p1","name":"P","color":null},"section":{"gid":"s9","name":"Doing"}}],
		"custom_fields":[{"gid":"c1","name":"Pri","type":"enum","display_value":"High","enum_value":{"color":"red"}}]}`)
	})
	mux.HandleFunc("GET /tasks/t1/subtasks", func(w http.ResponseWriter, r *http.Request) {
		data(w, `[{"gid":"t3","name":"sub","parent":{"gid":"t1","name":"A"}}]`)
	})
	mux.HandleFunc("POST /tasks/t1/stories", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.cmtBody = string(b)
		f.mu.Unlock()
		w.Write([]byte(`{"data":{"gid":"st9","type":"comment","resource_subtype":"comment_added","text":"x","created_at":"2026-11-24T00:00:00Z"}}`))
	})
	mux.HandleFunc("PUT /stories/st2", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.cmtBody = string(b)
		f.mu.Unlock()
		w.Write([]byte(`{"data":{"gid":"st2","type":"comment","text":"edited","is_edited":true,"is_pinned":true,"is_editable":true,"liked":true,"num_likes":1,"permalink_url":"https://app.asana.com/0/t1/t1/st2","reaction_summary":[{"emoji_base":"👍","count":1,"reacted":true}],"created_at":"2026-02-02T00:00:00Z"}}`))
	})
	mux.HandleFunc("DELETE /stories/st2", func(w http.ResponseWriter, r *http.Request) { data(w, `{}`) })
	mux.HandleFunc("GET /tasks/t1/stories", func(w http.ResponseWriter, r *http.Request) {
		data(w, `[{"gid":"st2","type":"comment","text":"later","created_at":"2026-02-02T00:00:00Z"},{"gid":"st1","type":"system","text":"first","created_at":"2026-01-01T00:00:00Z"}]`)
	})
	mux.HandleFunc("PUT /tasks/t1", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.puts = append(f.puts, string(b))
		f.mu.Unlock()
		data(w, `{"gid":"t1"}`)
	})
	mux.HandleFunc("DELETE /tasks/t1", func(w http.ResponseWriter, r *http.Request) { data(w, `{}`) })
	mux.HandleFunc("POST /tasks", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.posts = append(f.posts, r.URL.Path+" "+string(b))
		f.mu.Unlock()
		data(w, `{"gid":"n1","name":"New"}`)
	})
	mux.HandleFunc("POST /projects/L1/sections", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.posts = append(f.posts, r.URL.Path+" "+string(b))
		f.mu.Unlock()
		data(w, `{"gid":"s9","name":"New section"}`)
	})
	mux.HandleFunc("PUT /sections/s2", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.puts = append(f.puts, r.URL.Path+" "+string(b))
		f.mu.Unlock()
		data(w, `{"gid":"s2"}`)
	})
	mux.HandleFunc("DELETE /sections/s2", func(w http.ResponseWriter, r *http.Request) { data(w, `{}`) })
	mux.HandleFunc("POST /tasks/t1/subtasks", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.posts = append(f.posts, r.URL.Path+" "+string(b))
		f.mu.Unlock()
		data(w, `{"gid":"st9","name":"Sub","parent":{"gid":"t1","name":"A"}}`)
	})
	for _, op := range []string{"addProject", "removeProject", "addTag", "removeTag", "addDependencies", "removeDependencies", "addFollowers", "removeFollowers"} {
		mux.HandleFunc("POST /tasks/t1/"+op, func(w http.ResponseWriter, r *http.Request) {
			b, _ := io.ReadAll(r.Body)
			f.mu.Lock()
			f.posts = append(f.posts, r.URL.Path+" "+string(b))
			f.mu.Unlock()
			data(w, `{}`)
		})
	}
	mux.HandleFunc("GET /attachments", func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Query().Get("parent") == "t1" {
			data(w, `[{"gid":"a1","name":"spec.pdf","host":"asana","view_url":"https://app.asana.com/app/asana/-/get_asset?asset_id=a1","size":12}]`)
			return
		}
		data(w, `[]`)
	})
	mux.HandleFunc("POST /attachments", func(w http.ResponseWriter, r *http.Request) {
		if err := r.ParseMultipartForm(1 << 20); err != nil {
			http.Error(w, err.Error(), 400)
			return
		}
		file, h, err := r.FormFile("file")
		if err != nil {
			http.Error(w, err.Error(), 400)
			return
		}
		b, _ := io.ReadAll(file)
		f.mu.Lock()
		f.posts = append(f.posts, "/attachments parent="+r.FormValue("parent")+" "+h.Filename+" "+string(b))
		f.mu.Unlock()
		data(w, `{"gid":"a2","name":"`+h.Filename+`","host":"asana"}`)
	})
	mux.HandleFunc("DELETE /attachments/a1", func(w http.ResponseWriter, r *http.Request) { data(w, `{}`) })
	for _, op := range []string{"markRead", "markUnread"} {
		mux.HandleFunc("POST /users/me/notifications/"+op, func(w http.ResponseWriter, r *http.Request) {
			b, _ := io.ReadAll(r.Body)
			f.mu.Lock()
			f.posts = append(f.posts, r.URL.Path+" "+string(b))
			f.mu.Unlock()
			data(w, `{"failed_gids":[]}`)
		})
	}
	mux.HandleFunc("PUT /projects/p1", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.puts = append(f.puts, r.URL.Path+" "+string(b))
		f.mu.Unlock()
		data(w, `{"gid":"p1"}`)
	})
	mux.HandleFunc("DELETE /projects/p1", func(w http.ResponseWriter, r *http.Request) { data(w, `{}`) })
	mux.HandleFunc("GET /tasks/t2", func(w http.ResponseWriter, r *http.Request) { data(w, `{"gid":"t2","projects":[]}`) })
	post := func(path, reply string) {
		mux.HandleFunc("POST "+path, func(w http.ResponseWriter, r *http.Request) {
			b, _ := io.ReadAll(r.Body)
			f.mu.Lock()
			f.posts = append(f.posts, r.URL.Path+" "+string(b))
			f.mu.Unlock()
			data(w, reply)
		})
	}
	post("/projects/p1/addMembers", `{"gid":"p1"}`)
	post("/projects/p1/removeMembers", `{"gid":"p1"}`)
	post("/status_updates", `{"gid":"su1"}`)
	post("/projects/p1/duplicate", `{"gid":"pj1","status":"in_progress"}`)
	post("/portfolios", `{"gid":"pf9","name":"PF"}`)
	post("/goals", `{"gid":"g9","name":"Goal"}`)
	post("/portfolios/pf1/addItem", `{}`)
	mux.HandleFunc("GET /jobs/pj1", func(w http.ResponseWriter, r *http.Request) {
		data(w, `{"gid":"pj1","status":"succeeded","new_project":{"gid":"p2"}}`)
	})
	mux.HandleFunc("GET /portfolios", func(w http.ResponseWriter, r *http.Request) { data(w, `[{"gid":"pf1","name":"Mine"}]`) })
	mux.HandleFunc("POST /batch", func(w http.ResponseWriter, r *http.Request) {
		// t1 만 묻는다고 가정: 설명에 인라인 이미지 a2 · 댓글 2(시스템 1 섞임) · 첨부 2(a2 는 인라인) · 하위 작업 2(완료 1)
		io.WriteString(w, `{"data":[
			{"status_code":200,"body":{"data":{"html_notes":"<body><img data-asana-gid=\"9002\" data-asana-type=\"attachment\"/></body>"}}},
			{"status_code":200,"body":{"data":[{"resource_subtype":"comment_added","html_text":"<body>x</body>"},{"resource_subtype":"assigned"},{"resource_subtype":"comment_added"}]}},
			{"status_code":200,"body":{"data":[{"gid":"9001","name":"a.pdf"},{"gid":"9002","name":"image.png"}]}},
			{"status_code":200,"body":{"data":[{"completed":true},{"completed":false}]}}]}`)
	})
	mux.HandleFunc("POST /sections/s2/addTask", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.posts = append(f.posts, r.URL.Path+" "+string(b))
		f.mu.Unlock()
		data(w, `{}`)
	})
	mux.HandleFunc("POST /tasks/t1/duplicate", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.dupBody = string(b)
		f.mu.Unlock()
		if r.URL.Query().Get("opt_fields") != "status,new_task.gid" {
			t.Errorf("duplicate opt_fields: %q", r.URL.RawQuery)
		}
		data(w, `{"gid":"j1","status":"not_started","new_task":null}`)
	})
	mux.HandleFunc("GET /jobs/j1", func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Query().Get("opt_fields") != "status,new_task.gid" {
			t.Errorf("jobs opt_fields: %q", r.URL.RawQuery)
		}
		n := atomic.AddInt32(&f.jobPolls, 1)
		p := atomic.LoadInt32(&f.dupPend)
		switch {
		case p == -2:
			data(w, `{"gid":"j1","status":"failed","new_task":null}`)
		case p == -1 || n <= p:
			data(w, `{"gid":"j1","status":"in_progress","new_task":null}`)
		default:
			data(w, `{"gid":"j1","status":"succeeded","new_task":{"gid":"n2"}}`)
		}
	})
	mux.HandleFunc("GET /tasks/n2", func(w http.ResponseWriter, r *http.Request) {
		if !strings.Contains(r.URL.Query().Get("opt_fields"), "assignee_section.gid") {
			t.Errorf("task row fields missing: %q", r.URL.RawQuery)
		}
		data(w, `{"gid":"n2","name":"Copy","assignee_section":{"gid":"s2"},"custom_type":{"gid":"ct1"},"custom_type_status_option":{"name":"On hold","color":"none"}}`)
	})
	mux.HandleFunc("GET /projects/p1", func(w http.ResponseWriter, r *http.Request) {
		data(w, `{"gid":"p1","name":"P","color":"dark-red","permalink_url":"u"}`)
	})
	mux.HandleFunc("GET /projects/p1/sections", func(w http.ResponseWriter, r *http.Request) { data(w, `[{"gid":"s9","name":"Doing"}]`) })
	mux.HandleFunc("GET /projects/p1/tasks", func(w http.ResponseWriter, r *http.Request) {
		data(w, `[{"gid":"t1","name":"A","memberships":[{"project":{"gid":"other"},"section":{"gid":"x"}},{"project":{"gid":"p1"},"section":{"gid":"s9"}}]}]`)
	})
	mux.HandleFunc("GET /users/me/notifications", func(w http.ResponseWriter, r *http.Request) {
		data(w, `[{"gid":"n1","created_at":"c","is_read":false,"story":{"gid":"sg","text":"hello"},"story_resource_subtype":"comment_added","work_objects":[{"gid":"t1","name":"A","resource_type":"task","projects":[{"gid":"p1","name":"P","color":"dark-red","icon":"list"}]}]},
		{"gid":"n2","created_at":"c","is_read":true,"story_resource_subtype":"assigned","work_objects":[{"gid":"t2","name":"B","resource_type":"task"}]}]`)
	})
	mux.HandleFunc("GET /workspaces/{ws}/typeahead", func(w http.ResponseWriter, r *http.Request) {
		f.mu.Lock()
		f.ta = append(f.ta, r.URL.Query())
		f.taRaw = append(f.taRaw, r.URL.RawQuery)
		f.mu.Unlock()
		switch r.URL.Query().Get("resource_type") {
		case "user":
			data(w, `[{"gid":"u1","name":"Ann","email":"ann@x","photo":{"image_60x60":"https://s3.amazonaws.com/a.png"}},{"gid":"u2","name":"Bob"}]`)
		case "project":
			data(w, `[{"gid":"p1","name":"P","color":"dark-red","icon":"rocket"}]`)
		case "task":
			data(w, `[{"gid":"t1","name":"T","completed":true,"projects":[{"gid":"p1","name":"P","color":"dark-red"}],"assignee":{"gid":"u1","name":"Ann"}},{"gid":"t2","name":"U"}]`)
		default:
			t.Errorf("bad resource_type %q", r.URL.RawQuery)
			w.WriteHeader(400)
		}
	})
	mux.HandleFunc("GET /events", func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(&f.events, 1)
		if r.URL.Query().Get("sync") == "" {
			w.WriteHeader(412)
			io.WriteString(w, `{"errors":[{"message":"sync"}],"sync":"S0"}`)
			return
		}
		data2 := `{"data":[{"resource":{"gid":"t1","resource_type":"task"}}],"sync":"S1","has_more":false}`
		io.WriteString(w, data2)
	})
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(&f.total, 1)
		f.mu.Lock()
		f.hits[r.Method+" "+r.URL.Path]++
		f.mu.Unlock()
		mux.ServeHTTP(w, r)
	}))
	t.Cleanup(srv.Close)
	return f, srv
}

func newTestServer(t *testing.T) (*fake, *Server, *httptest.Server) {
	f, asrv := newFake(t)
	s := New(asana.NewWithBase("tok", asrv.URL), "")
	s.eventsEvery, s.sigEvery, s.heartbeat = 40*time.Millisecond, 40*time.Millisecond, 30*time.Millisecond
	api := httptest.NewServer(s.Handler())
	t.Cleanup(api.Close)
	return f, s, api
}

func getJSON(t *testing.T, url string, v any) int {
	t.Helper()
	resp, err := http.Get(url)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	b, _ := io.ReadAll(resp.Body)
	if v != nil {
		if err := json.Unmarshal(b, v); err != nil {
			t.Fatalf("decode %s: %v", b, err)
		}
	}
	return resp.StatusCode
}

func TestMeAndMyTasksMapping(t *testing.T) {
	_, _, api := newTestServer(t)
	var me Me
	if getJSON(t, api.URL+"/v1/me", &me) != 200 || me.Name != "Me" || me.Workspace.GID != "w1" || len(me.Workspaces) != 2 || me.Photo == nil {
		t.Fatalf("%+v", me)
	}
	var mt MyTasks
	if getJSON(t, api.URL+"/v1/my-tasks", &mt) != 200 {
		t.Fatal("status")
	}
	if mt.ListGID != "L1" || len(mt.Sections) != 2 || len(mt.Tasks) != 2 {
		t.Fatalf("%+v", mt)
	}
	if mt.Tasks[0].SectionGID == nil || *mt.Tasks[0].SectionGID != "s2" || mt.Tasks[1].SectionGID != nil {
		t.Fatalf("section mapping: %+v", mt.Tasks)
	}
	if mt.Tasks[0].Projects[0].Color == nil || *mt.Tasks[0].Projects[0].Color != "dark-red" || mt.Tasks[1].Parent == nil || mt.Tasks[1].Parent.GID != "t1" {
		t.Fatalf("%+v", mt.Tasks)
	}
	if me.Workspace.Name != "WS1" {
		t.Fatalf("workspace name: %+v", me.Workspace)
	}
	t0, t1 := mt.Tasks[0], mt.Tasks[1]
	if t0.CustomStatus == nil || t0.CustomStatus.Name != "On track" || t0.CustomStatus.Color != "green" || t1.CustomStatus != nil {
		t.Fatalf("custom_status: %+v %+v", t0.CustomStatus, t1.CustomStatus)
	}
	if t0.CustomStatus.Abbr != "t" {
		t.Fatalf("abbr: %+v", t0.CustomStatus)
	}
	if t0.Projects[0].Icon == nil || *t0.Projects[0].Icon != "rocket" {
		t.Fatalf("icon: %+v", t0.Projects)
	}
	if len(t0.Followers) != 8 || t0.Followers[0].Photo == nil || t0.Followers[1].Photo != nil || t1.Followers == nil || len(t1.Followers) != 0 {
		t.Fatalf("followers cap/shape: %d %+v", len(t0.Followers), t1.Followers)
	}
	// null/[] conventions in raw JSON
	resp, _ := http.Get(api.URL + "/v1/my-tasks")
	raw, _ := io.ReadAll(resp.Body)
	resp.Body.Close()
	if !strings.Contains(string(raw), `"projects":[]`) || !strings.Contains(string(raw), `"due_on":null`) || !strings.Contains(string(raw), `"section_gid":null`) {
		t.Fatalf("conventions: %s", raw)
	}
}

func TestTaskDetailMappingAndPatchInvalidation(t *testing.T) {
	f, _, api := newTestServer(t)
	var d TaskDetail
	if getJSON(t, api.URL+"/v1/tasks/t1", &d) != 200 {
		t.Fatal("status")
	}
	if d.Notes != "n" || d.CreatedBy == nil || d.CreatedBy.Name != "Boss" || *d.CreatedBy.Photo != "https://x.asana.com/a.png" ||
		len(d.Followers) != 1 || len(d.Memberships) != 1 || d.Memberships[0].Section.GID != "s9" ||
		len(d.Subtasks) != 1 || d.Subtasks[0].Parent == nil || d.CustomFields[0].EnumColor == nil || *d.CustomFields[0].EnumColor != "red" ||
		d.Tags == nil || d.Dependencies == nil {
		t.Fatalf("%+v", d)
	}
	if d.CustomType == nil || d.CustomType.Name != "Bug" || d.CustomStatus == nil || d.CustomStatus.Name != "At risk" ||
		d.CustomStatus.Color != "none" || d.CustomStatus.Abbr != "A" || d.NumSubtasks != 1 || d.Subtasks[0].CustomStatus != nil || d.Subtasks[0].Followers == nil {
		t.Fatalf("detail custom/num_subtasks: %+v", d)
	}
	if len(d.Stories) != 2 || d.Stories[0].GID != "st1" || d.Stories[1].GID != "st2" {
		t.Fatalf("stories newest-last: %+v", d.Stories)
	}
	// cached: second GET does not hit upstream
	getJSON(t, api.URL+"/v1/tasks/t1", nil)
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	getJSON(t, api.URL+"/v1/projects/p1", nil)
	if f.count("GET /tasks/t1") != 1 || f.count("GET /user_task_lists/L1/tasks") != 1 || f.count("GET /projects/p1") != 1 {
		t.Fatalf("expected cache hits: %v", f.hits)
	}
	// PATCH invalidates task + my-tasks + project
	req, _ := http.NewRequest("PATCH", api.URL+"/v1/tasks/t1", strings.NewReader(`{"completed":true,"due_on":""}`))
	resp, err := http.DefaultClient.Do(req)
	if err != nil || resp.StatusCode != 200 {
		t.Fatalf("patch %v %v", resp, err)
	}
	resp.Body.Close()
	f.mu.Lock()
	puts := append([]string(nil), f.puts...)
	f.mu.Unlock()
	if len(puts) != 1 || !strings.Contains(puts[0], `"completed":true`) || !strings.Contains(puts[0], `"due_on":null`) {
		t.Fatalf("put body: %v", puts)
	}
	if f.count("GET /tasks/t1") != 2 {
		t.Fatalf("task refetched after patch: %v", f.hits)
	}
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	getJSON(t, api.URL+"/v1/projects/p1", nil)
	if f.count("GET /user_task_lists/L1/tasks") != 2 || f.count("GET /projects/p1") != 2 {
		t.Fatalf("my-tasks/project not invalidated: %v", f.hits)
	}
	// empty patch is a 400 with the error envelope
	req, _ = http.NewRequest("PATCH", api.URL+"/v1/tasks/t1", strings.NewReader(`{}`))
	resp, _ = http.DefaultClient.Do(req)
	var eb errBody
	json.NewDecoder(resp.Body).Decode(&eb)
	resp.Body.Close()
	if resp.StatusCode != 400 || eb.Error == "" || eb.Status != 400 {
		t.Fatalf("%d %+v", resp.StatusCode, eb)
	}
}

func TestProjectSectionMapping(t *testing.T) {
	_, _, api := newTestServer(t)
	var p ProjectView
	if getJSON(t, api.URL+"/v1/projects/p1", &p) != 200 || p.Name != "P" || len(p.Sections) != 1 ||
		len(p.Tasks) != 1 || p.Tasks[0].SectionGID == nil || *p.Tasks[0].SectionGID != "s9" {
		t.Fatalf("%+v", p)
	}
}

func TestInboxAndRead(t *testing.T) {
	f, _, api := newTestServer(t)
	var in struct {
		Notifications []Notification `json:"notifications"`
	}
	if getJSON(t, api.URL+"/v1/inbox", &in) != 200 || len(in.Notifications) != 2 || in.Notifications[0].StoryGID == nil || in.Notifications[0].WorkObjects[0].ResourceType != "task" {
		t.Fatalf("%+v", in)
	}
	n0, n1 := in.Notifications[0], in.Notifications[1]
	if n0.StoryText != "hello" || n0.Project == nil || n0.Project.GID != "p1" || n0.Project.Icon == nil || *n0.Project.Icon != "list" ||
		n1.StoryText != "" || n1.Project != nil {
		t.Fatalf("story_text/project: %+v %+v", n0, n1)
	}
	code, b := doReq(t, "POST", api.URL+"/v1/inbox/read", `{"workspace":"w1","gids":["n1"]}`)
	if code != 200 || strings.TrimSpace(b) != `{"failed_gids":[],"ok":true}` {
		t.Fatalf("%d %s", code, b)
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/inbox/read", `{"workspace":"w1","gids":["n2"],"unread":true}`); code != 200 {
		t.Fatalf("unread %d", code)
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/inbox/read", `{"gids":[]}`); code != 400 {
		t.Fatalf("empty gids must be 400")
	}
	f.mu.Lock()
	got := append([]string(nil), f.posts...)
	f.mu.Unlock()
	want := []string{
		`/users/me/notifications/markRead {"data":{"notification_gids":["n1"],"workspace":"w1"}}`,
		`/users/me/notifications/markUnread {"data":{"notification_gids":["n2"],"workspace":"w1"}}`,
	}
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got %q", got)
	}
}

func TestNoTokenIs401(t *testing.T) {
	s := New(nil, "")
	api := httptest.NewServer(s.Handler())
	defer api.Close()
	var h map[string]bool
	if getJSON(t, api.URL+"/health", &h) != 200 || !h["ok"] || h["authenticated"] {
		t.Fatalf("%v", h)
	}
	if getJSON(t, api.URL+"/v1/me", nil) != 401 {
		t.Fatal("want 401")
	}
}

func TestImageAllowlist(t *testing.T) {
	ok := []string{"https://s3.amazonaws.com/a/b.png", "https://bucket.s3.amazonaws.com/x", "https://d1.cloudfront.net/x", "https://app.asana.com/x", "https://asana.com/x", "https://asanausercontent.com/p.png", "https://s3.asanausercontent.com/p.png"}
	bad := []string{"http://app.asana.com/x", "https://evilasana.com/x", "https://asana.com.evil.com/x", "https://evilasanausercontent.com/x", "https://evil.com/s3.amazonaws.com",
		"https://u:p@app.asana.com/x", "https://app.asana.com:8443/x", "https://amazonaws.com/x", "https://cloudfront.net/x", "file:///etc/passwd", "", "%%"}
	for _, u := range ok {
		if _, a := imageURLAllowed(u); !a {
			t.Errorf("should allow %s", u)
		}
	}
	for _, u := range bad {
		if _, a := imageURLAllowed(u); a {
			t.Errorf("should reject %s", u)
		}
	}
	_, _, api := newTestServer(t)
	if c := getJSON(t, api.URL+"/v1/image?url=https://evil.com/x.png", nil); c != 400 {
		t.Fatalf("handler status %d", c)
	}
}

func TestImageFetchAndCache(t *testing.T) {
	var n int32
	img := httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(&n, 1)
		if r.Header.Get("Authorization") != "" {
			t.Error("token leaked to image host")
		}
		if r.URL.Path == "/fake.png" { // 헤더만 image/png 인 HTML → 거부
			w.Header().Set("Content-Type", "image/png")
			w.Write([]byte("<html>nope</html>"))
			return
		}
		// 실제 프로필 사진 버킷처럼 binary/octet-stream 으로 PNG 를 준다
		w.Header().Set("Content-Type", "binary/octet-stream")
		w.Write(pngBytes)
	}))
	defer img.Close()
	s := New(asana.NewWithBase("tok", "http://unused"), "")
	s.imgClient = &http.Client{Transport: &http.Transport{
		TLSClientConfig: &tls.Config{InsecureSkipVerify: true},
		DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
			return (&net.Dialer{}).DialContext(ctx, "tcp", img.Listener.Addr().String())
		},
	}}
	api := httptest.NewServer(s.Handler())
	defer api.Close()
	for i := 0; i < 2; i++ {
		resp, err := http.Get(api.URL + "/v1/image?url=https://x.asana.com/a.png")
		if err != nil {
			t.Fatal(err)
		}
		b, _ := io.ReadAll(resp.Body)
		resp.Body.Close()
		if resp.StatusCode != 200 || string(b) != string(pngBytes) || resp.Header.Get("Content-Type") != "image/png" {
			t.Fatalf("%d %q %v", resp.StatusCode, b, resp.Header)
		}
	}
	if n != 1 {
		t.Fatalf("upstream hit %d times, want 1 (LRU cache)", n)
	}
	resp, err := http.Get(api.URL + "/v1/image?url=https://x.asana.com/fake.png")
	if err != nil {
		t.Fatal(err)
	}
	resp.Body.Close()
	if resp.StatusCode != http.StatusBadGateway {
		t.Fatalf("non-image body accepted: %d", resp.StatusCode)
	}
}

var pngBytes = append([]byte("\x89PNG\r\n\x1a\n"), make([]byte, 16)...)

func TestImageCacheLRUEviction(t *testing.T) {
	c := newImageCache(100)
	c.Put("a", make([]byte, 40), "image/png")
	c.Put("b", make([]byte, 40), "image/png")
	c.Get("a")
	c.Put("c", make([]byte, 40), "image/png") // evicts b
	if _, _, ok := c.Get("b"); ok {
		t.Fatal("b should be evicted")
	}
	if _, _, ok := c.Get("a"); !ok {
		t.Fatal("a should remain")
	}
	c.Put("big", make([]byte, 60), "image/png") // > max/2: refused
	if _, _, ok := c.Get("big"); ok {
		t.Fatal("oversized entry cached")
	}
}

func TestSingleflightCancelNotContagious(t *testing.T) {
	c := newTTLMap[int](time.Minute)
	var calls int32
	release := make(chan struct{})
	fn := func(ctx context.Context) (int, error) {
		atomic.AddInt32(&calls, 1)
		<-release
		return 7, ctx.Err()
	}
	ctx1, cancel1 := context.WithCancel(context.Background())
	done1 := make(chan error, 1)
	go func() { _, err := c.Get(ctx1, "k", fn); done1 <- err }()
	time.Sleep(20 * time.Millisecond)
	res2 := make(chan int, 1)
	go func() { v, _ := c.Get(context.Background(), "k", fn); res2 <- v }()
	time.Sleep(20 * time.Millisecond)
	cancel1()
	if err := <-done1; err == nil {
		t.Fatal("caller 1 should see cancel")
	}
	close(release)
	if v := <-res2; v != 7 || calls != 1 {
		t.Fatalf("v=%d calls=%d", v, calls)
	}
}

func readEvent(t *testing.T, br *bufio.Reader, want string) string {
	t.Helper()
	done := make(chan string, 1)
	go func() {
		for {
			line, err := br.ReadString('\n')
			if err != nil {
				done <- ""
				return
			}
			if strings.HasPrefix(line, want) {
				done <- strings.TrimSpace(line)
				return
			}
		}
	}()
	select {
	case l := <-done:
		return l
	case <-time.After(3 * time.Second):
		t.Fatalf("timeout waiting for %q", want)
		return ""
	}
}

func TestSSEPollingOnlyWhileConnected(t *testing.T) {
	f, s, api := newTestServer(t)
	// idle: nothing polls
	time.Sleep(150 * time.Millisecond)
	if n := atomic.LoadInt32(&f.total); n != 0 {
		t.Fatalf("idle made %d upstream requests", n)
	}
	ctx, cancel := context.WithCancel(context.Background())
	req, _ := http.NewRequestWithContext(ctx, "GET", api.URL+"/v1/events?watch=task:t1,bogus,project:p1", nil)
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	if ct := resp.Header.Get("Content-Type"); ct != "text/event-stream" {
		t.Fatal(ct)
	}
	br := bufio.NewReader(resp.Body)
	readEvent(t, br, ": ") // connected or heartbeat comment
	readEvent(t, br, ": ping")
	// first /events call gets 412 -> token; second returns an event -> changed
	got := readEvent(t, br, "data: ")
	if !strings.Contains(got, `"resource"`) || !strings.Contains(got, `"gid"`) {
		t.Fatalf("data: %s", got)
	}
	if atomic.LoadInt32(&f.events) < 2 {
		t.Fatal("events API not polled")
	}
	// signature change -> my-tasks changed event
	f.mu.Lock()
	f.modified = "m2"
	f.mu.Unlock()
	for i := 0; i < 20; i++ {
		if strings.Contains(readEvent(t, br, "data: "), `"my-tasks"`) {
			break
		}
		if i == 19 {
			t.Fatal("no my-tasks event")
		}
	}
	cancel()
	resp.Body.Close()
	// poller stops after the last client leaves
	deadline := time.Now().Add(2 * time.Second)
	for {
		s.hub.mu.Lock()
		stopped := len(s.hub.clients) == 0 && s.hub.cancel == nil
		s.hub.mu.Unlock()
		if stopped {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("hub did not stop")
		}
		time.Sleep(10 * time.Millisecond)
	}
	time.Sleep(100 * time.Millisecond) // let any in-flight request finish
	before := atomic.LoadInt32(&f.total)
	time.Sleep(200 * time.Millisecond)
	if after := atomic.LoadInt32(&f.total); after != before {
		t.Fatalf("polling continued after disconnect: %d -> %d", before, after)
	}
}

func TestStatusAbbr(t *testing.T) {
	opts := []string{"검토 중", "진행 예정", "진행 중", "배포 대기 중", "완료", "보류", "취소/미진행"}
	for name, want := range map[string]string{"검토 중": "검", "진행 예정": "예", "진행 중": "진", "배포 대기 중": "배", "완료": "완", "보류": "보", "취소/미진행": "취"} {
		if got := statusAbbr(name, opts); got != want {
			t.Errorf("%q: got %q want %q", name, got, want)
		}
	}
	if got := statusAbbr("a b", []string{"a b", "a", "b"}); got != "a" {
		t.Errorf("all shared: got %q", got)
	}
	if got := statusAbbr("Done", nil); got != "D" {
		t.Errorf("no options: got %q", got)
	}
	if got := statusAbbr("", nil); got != "" {
		t.Errorf("empty: got %q", got)
	}
}

func TestAbbrFallbackWhenCustomTypeFails(t *testing.T) {
	f, _, api := newTestServer(t)
	atomic.StoreInt32(&f.ctFail, 1)
	var mt MyTasks
	if getJSON(t, api.URL+"/v1/my-tasks", &mt) != 200 || mt.Tasks[0].CustomStatus == nil || mt.Tasks[0].CustomStatus.Abbr != "O" {
		t.Fatalf("fallback: %+v", mt.Tasks[0].CustomStatus)
	}
}

func TestCustomTypeCached(t *testing.T) {
	f, _, api := newTestServer(t)
	var mt MyTasks
	getJSON(t, api.URL+"/v1/my-tasks", &mt)
	var d TaskDetail
	getJSON(t, api.URL+"/v1/tasks/t1", &d)
	if n := f.count("GET /custom_types/ct1"); n != 1 {
		t.Fatalf("custom_types fetched %d times", n)
	}
}

func doReq(t *testing.T, method, url, body string) (int, string) {
	t.Helper()
	req, _ := http.NewRequest(method, url, strings.NewReader(body))
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	b, _ := io.ReadAll(resp.Body)
	return resp.StatusCode, string(b)
}

func TestPatchExtendedFields(t *testing.T) {
	f, _, api := newTestServer(t)
	cases := []struct{ body, want string }{
		{`{"assignee":"me"}`, `{"data":{"assignee":"me"}}`},
		{`{"assignee":""}`, `{"data":{"assignee":null}}`},
		{`{"assignee":"u9"}`, `{"data":{"assignee":"u9"}}`},
		{`{"liked":true}`, `{"data":{"liked":true}}`},
		{`{"liked":false}`, `{"data":{"liked":false}}`},
		{`{"due_at":"2026-05-01T09:30:00Z"}`, `{"data":{"due_at":"2026-05-01T09:30:00Z"}}`},
		{`{"due_at":""}`, `{"data":{"due_at":null}}`},
		{`{"start_on":"2026-04-01"}`, `{"data":{"start_on":"2026-04-01"}}`},
		{`{"start_on":""}`, `{"data":{"start_on":null}}`},
	}
	for i, c := range cases {
		if code, b := doReq(t, "PATCH", api.URL+"/v1/tasks/t1", c.body); code != 200 {
			t.Fatalf("%s: %d %s", c.body, code, b)
		}
		f.mu.Lock()
		got := f.puts[len(f.puts)-1]
		n := len(f.puts)
		f.mu.Unlock()
		if n != i+1 || got != c.want {
			t.Fatalf("%s: upstream body %q want %q", c.body, got, c.want)
		}
	}
	if code, _ := doReq(t, "PATCH", api.URL+"/v1/tasks/t1", `{"due_at":"tomorrow"}`); code != 400 {
		t.Fatalf("bad due_at: %d", code)
	}
	f.mu.Lock()
	n := len(f.puts)
	f.mu.Unlock()
	if n != len(cases) {
		t.Fatalf("invalid due_at reached upstream")
	}
}

func TestDeleteTaskInvalidates(t *testing.T) {
	f, _, api := newTestServer(t)
	getJSON(t, api.URL+"/v1/tasks/t1", nil)
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	getJSON(t, api.URL+"/v1/projects/p1", nil)
	code, b := doReq(t, "DELETE", api.URL+"/v1/tasks/t1", "")
	if code != 200 || strings.TrimSpace(b) != `{"ok":true}` {
		t.Fatalf("%d %s", code, b)
	}
	if f.count("DELETE /tasks/t1") != 1 {
		t.Fatalf("delete not sent upstream")
	}
	getJSON(t, api.URL+"/v1/tasks/t1", nil)
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	getJSON(t, api.URL+"/v1/projects/p1", nil)
	if f.count("GET /tasks/t1") != 2 || f.count("GET /user_task_lists/L1/tasks") != 2 || f.count("GET /projects/p1") != 2 {
		t.Fatalf("caches not invalidated")
	}
}

func TestCreateTaskInsertPosition(t *testing.T) {
	f, _, api := newTestServer(t)
	post := func(body string) (int, string) { return doReq(t, "POST", api.URL+"/v1/tasks", body) }
	if code, b := post(`{"workspace":"w1","name":"X","section_gid":"s2","insert_after":"t1"}`); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	if code, b := post(`{"workspace":"w1","name":"X","section_gid":"s2","insert_before":"t1"}`); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	for _, b := range []string{
		`{"workspace":"w1","name":"X","section_gid":"s2","insert_after":"a","insert_before":"b"}`,
		`{"workspace":"w1","name":"X","insert_after":"a"}`,
	} {
		if code, _ := post(b); code != 400 {
			t.Fatalf("%s: %d", b, code)
		}
	}
	f.mu.Lock()
	got := append([]string(nil), f.posts...)
	f.mu.Unlock()
	want := []string{
		`/tasks {"data":{"name":"X","workspace":"w1"}}`,
		`/sections/s2/addTask {"data":{"insert_after":"t1","task":"n1"}}`,
		`/tasks {"data":{"name":"X","workspace":"w1"}}`,
		`/sections/s2/addTask {"data":{"insert_before":"t1","task":"n1"}}`,
	}
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got %q", got)
	}
}

func TestCreateSubtypeAndSection(t *testing.T) {
	f, _, api := newTestServer(t)
	if code, b := doReq(t, "POST", api.URL+"/v1/tasks", `{"workspace":"w1","name":"M","resource_subtype":"milestone"}`); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/tasks", `{"workspace":"w1","name":"M","resource_subtype":"section"}`); code != 400 {
		t.Fatalf("bad subtype must be 400, got %d", code)
	}
	code, b := doReq(t, "POST", api.URL+"/v1/sections", `{"project_gid":"L1","name":"New section","insert_before":"s1"}`)
	if code != 200 || strings.TrimSpace(b) != `{"gid":"s9","name":"New section"}` {
		t.Fatalf("%d %s", code, b)
	}
	for _, body := range []string{`{"name":"x"}`, `{"project_gid":"L1","name":" "}`, `{"project_gid":"L1","name":"x","insert_before":"a","insert_after":"b"}`} {
		if code, _ := doReq(t, "POST", api.URL+"/v1/sections", body); code != 400 {
			t.Fatalf("%s: %d", body, code)
		}
	}
	f.mu.Lock()
	got := append([]string(nil), f.posts...)
	f.mu.Unlock()
	want := []string{
		`/tasks {"data":{"name":"M","resource_subtype":"milestone","workspace":"w1"}}`,
		`/projects/L1/sections {"data":{"insert_before":"s1","name":"New section"}}`,
	}
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got %q", got)
	}
}

func TestRenameDeleteSection(t *testing.T) {
	f, _, api := newTestServer(t)
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	if code, b := doReq(t, "PATCH", api.URL+"/v1/sections/s2", `{"name":"Renamed"}`); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	if code, _ := doReq(t, "PATCH", api.URL+"/v1/sections/s2", `{"name":""}`); code != 400 {
		t.Fatalf("empty name must be 400")
	}
	if code, b := doReq(t, "DELETE", api.URL+"/v1/sections/s2", ""); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	f.mu.Lock()
	puts := append([]string(nil), f.puts...)
	f.mu.Unlock()
	if len(puts) != 1 || puts[0] != `/sections/s2 {"data":{"name":"Renamed"}}` {
		t.Fatalf("puts %q", puts)
	}
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	if f.count("GET /user_task_lists/L1/tasks") != 2 {
		t.Fatalf("my-tasks cache not invalidated after rename+delete")
	}
}

func TestPatchHTMLNotes(t *testing.T) {
	f, _, api := newTestServer(t)
	if code, b := doReq(t, "PATCH", api.URL+"/v1/tasks/t1", `{"html_notes":"<body><strong>x</strong></body>"}`); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	if code, _ := doReq(t, "PATCH", api.URL+"/v1/tasks/t1", `{"html_notes":"<b>x</b>"}`); code != 400 {
		t.Fatalf("unwrapped html must be 400")
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if last := f.puts[len(f.puts)-1]; last != `{"data":{"html_notes":"\u003cbody\u003e\u003cstrong\u003ex\u003c/strong\u003e\u003c/body\u003e"}}` {
		t.Fatalf("put %s", last)
	}
}

func TestSubtaskConvertApprove(t *testing.T) {
	f, _, api := newTestServer(t)
	code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/subtasks", `{"name":"Sub"}`)
	if code != 200 || !strings.Contains(b, `"gid":"st9"`) || !strings.Contains(b, `"parent":{"gid":"t1"`) {
		t.Fatalf("%d %s", code, b)
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/tasks/t1/subtasks", `{"name":""}`); code != 400 {
		t.Fatalf("empty name must be 400")
	}
	if code, b := doReq(t, "PATCH", api.URL+"/v1/tasks/t1", `{"resource_subtype":"milestone","approval_status":"approved"}`); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	for _, body := range []string{`{"resource_subtype":"section"}`, `{"approval_status":"maybe"}`} {
		if code, _ := doReq(t, "PATCH", api.URL+"/v1/tasks/t1", body); code != 400 {
			t.Fatalf("%s must be 400", body)
		}
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if len(f.posts) != 1 || f.posts[0] != `/tasks/t1/subtasks {"data":{"name":"Sub"}}` {
		t.Fatalf("posts %q", f.posts)
	}
	if last := f.puts[len(f.puts)-1]; last != `{"data":{"approval_status":"approved","resource_subtype":"milestone"}}` {
		t.Fatalf("put %s", last)
	}
}

func TestTaskRelations(t *testing.T) {
	f, _, api := newTestServer(t)
	steps := []struct{ method, path, body string }{
		{"POST", "/v1/tasks/t1/rel/projects", `{"gid":"p1","section_gid":"s2"}`},
		{"DELETE", "/v1/tasks/t1/rel/projects/p1", ""},
		{"POST", "/v1/tasks/t1/rel/tags", `{"gid":"g1"}`},
		{"DELETE", "/v1/tasks/t1/rel/tags/g1", ""},
		{"POST", "/v1/tasks/t1/rel/dependencies", `{"gid":"t9"}`},
		{"DELETE", "/v1/tasks/t1/rel/dependencies/t9", ""},
		{"POST", "/v1/tasks/t1/rel/followers", `{"gid":"u2"}`},
		{"DELETE", "/v1/tasks/t1/rel/followers/u2", ""},
	}
	for _, st := range steps {
		if code, b := doReq(t, st.method, api.URL+st.path, st.body); code != 200 || !strings.Contains(b, `"gid":"t1"`) {
			t.Fatalf("%s %s: %d %s", st.method, st.path, code, b)
		}
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/tasks/t1/rel/likes", `{"gid":"x"}`); code != 400 {
		t.Fatalf("unknown relation must be 400")
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/tasks/t1/rel/tags", `{}`); code != 400 {
		t.Fatalf("missing gid must be 400")
	}
	f.mu.Lock()
	got := append([]string(nil), f.posts...)
	f.mu.Unlock()
	want := []string{
		`/tasks/t1/addProject {"data":{"project":"p1","section":"s2"}}`,
		`/tasks/t1/removeProject {"data":{"project":"p1"}}`,
		`/tasks/t1/addTag {"data":{"tag":"g1"}}`,
		`/tasks/t1/removeTag {"data":{"tag":"g1"}}`,
		`/tasks/t1/addDependencies {"data":{"dependencies":["t9"]}}`,
		`/tasks/t1/removeDependencies {"data":{"dependencies":["t9"]}}`,
		`/tasks/t1/addFollowers {"data":{"followers":["u2"]}}`,
		`/tasks/t1/removeFollowers {"data":{"followers":["u2"]}}`,
	}
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got %q", got)
	}
}

func TestAttachments(t *testing.T) {
	f, _, api := newTestServer(t)
	var d TaskDetail
	getJSON(t, api.URL+"/v1/tasks/t1", &d)
	if len(d.Attachments) != 1 || d.Attachments[0].Name != "spec.pdf" {
		t.Fatalf("attachments %+v", d.Attachments)
	}
	p := filepath.Join(t.TempDir(), "note.txt")
	if err := os.WriteFile(p, []byte("hi"), 0o600); err != nil {
		t.Fatal(err)
	}
	code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/attachments", `{"path":"`+p+`"}`)
	if code != 200 || !strings.Contains(b, `"name":"note.txt"`) {
		t.Fatalf("%d %s", code, b)
	}
	for _, body := range []string{`{}`, `{"path":"/nonexistent/x"}`, `{"path":"` + filepath.Dir(p) + `"}`} {
		if code, _ := doReq(t, "POST", api.URL+"/v1/tasks/t1/attachments", body); code != 400 {
			t.Fatalf("%s must be 400", body)
		}
	}
	if code, b := doReq(t, "DELETE", api.URL+"/v1/attachments/a1?task=t1", ""); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if len(f.posts) != 1 || f.posts[0] != "/attachments parent=t1 note.txt hi" {
		t.Fatalf("posts %q", f.posts)
	}
}

func TestInboxProjectLookupIsCached(t *testing.T) {
	f, _, api := newTestServer(t)
	getJSON(t, api.URL+"/v1/inbox?workspace=w1", nil)
	doReq(t, "POST", api.URL+"/v1/inbox/read", `{"workspace":"w1","gids":["n1"]}`) // drops the inbox cache
	getJSON(t, api.URL+"/v1/inbox?workspace=w1", nil)
	if n := f.count("GET /tasks/t2"); n != 1 {
		t.Fatalf("task project lookup should be cached, got %d calls", n)
	}
}

func TestHTMLToPlainMentions(t *testing.T) {
	got := htmlToPlain(`<body><a href="https://app.asana.com/1/x/profile/9" data-asana-type="user">@Alex</a> 님 &amp; 팀<br/>둘째 줄</body>`)
	if got != "@Alex 님 & 팀\n둘째 줄" {
		t.Fatalf("%q", got)
	}
}

func TestPatchDeleteProject(t *testing.T) {
	f, _, api := newTestServer(t)
	for _, b := range []string{`{"color":"dark-green"}`, `{"archived":true}`} {
		if code, out := doReq(t, "PATCH", api.URL+"/v1/projects/p1", b); code != 200 {
			t.Fatalf("%s: %d %s", b, code, out)
		}
	}
	for _, b := range []string{`{"color":"neon"}`, `{}`} {
		if code, _ := doReq(t, "PATCH", api.URL+"/v1/projects/p1", b); code != 400 {
			t.Fatalf("%s must be 400", b)
		}
	}
	if code, out := doReq(t, "DELETE", api.URL+"/v1/projects/p1", ""); code != 200 {
		t.Fatalf("%d %s", code, out)
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if strings.Join(f.puts, "\n") != `/projects/p1 {"data":{"color":"dark-green"}}`+"\n"+`/projects/p1 {"data":{"archived":true}}` {
		t.Fatalf("puts %q", f.puts)
	}
}

func TestProjectSettingsMembersStatusJobsPortfolios(t *testing.T) {
	f, srv, api := newTestServer(t)
	srv.dupBackoff = 5 * time.Millisecond
	steps := []struct{ method, path, body, want string }{
		{"PATCH", "/v1/projects/p1", `{"name":"N","notes":"D","due_on":"","owner":"u2","icon":"rocket","privacy_setting":"private"}`, `"ok":true`},
		{"POST", "/v1/projects/p1/members", `{"gid":"u2"}`, `"ok":true`},
		{"DELETE", "/v1/projects/p1/members/u2", "", `"ok":true`},
		{"POST", "/v1/projects/p1/status", `{"status_type":"at_risk","title":"T","text":"x"}`, `"ok":true`},
		{"POST", "/v1/projects/p1/duplicate", `{"name":"Copy"}`, `"gid":"p2"`},
		{"GET", "/v1/portfolios?workspace=w1", "", `"Mine"`},
		{"POST", "/v1/portfolios/pf1/items", `{"gid":"p1"}`, `"ok":true`},
		{"POST", "/v1/portfolios", `{"workspace":"w1","name":"PF"}`, `"gid":"pf9"`},
		{"POST", "/v1/goals", `{"workspace":"w1","name":"Goal"}`, `"gid":"g9"`},
	}
	for _, st := range steps {
		code, b := doReq(t, st.method, api.URL+st.path, st.body)
		if code != 200 || !strings.Contains(b, st.want) {
			t.Fatalf("%s %s: %d %s", st.method, st.path, code, b)
		}
	}
	for _, bad := range []struct{ path, body string }{
		{"/v1/projects/p1/status", `{"status_type":"meh","title":"T"}`},
		{"/v1/projects/p1/status", `{"status_type":"on_track","title":""}`},
		{"/v1/projects/p1/duplicate", `{"name":" "}`},
	} {
		if code, _ := doReq(t, "POST", api.URL+bad.path, bad.body); code != 400 {
			t.Fatalf("%s %s must be 400", bad.path, bad.body)
		}
	}
	if code, _ := doReq(t, "PATCH", api.URL+"/v1/projects/p1", `{"privacy_setting":"secret"}`); code != 400 {
		t.Fatalf("bad privacy must be 400")
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	joined := strings.Join(f.posts, "\n")
	for _, w := range []string{`/projects/p1/addMembers {"data":{"members":["u2"]}}`, `/status_updates {"data":{"parent":"p1","status_type":"at_risk","text":"x","title":"T"}}`, `/portfolios/pf1/addItem {"data":{"item":"p1"}}`} {
		if !strings.Contains(joined, w) {
			t.Fatalf("missing %s in %s", w, joined)
		}
	}
	if !strings.Contains(strings.Join(f.puts, "\n"), `"due_on":null`) {
		t.Fatalf("due_on clear: %q", f.puts)
	}
}

func TestCountsBatchAndCache(t *testing.T) {
	f, _, api := newTestServer(t)
	var got map[string]Counts
	getJSON(t, api.URL+"/v1/counts?gids=t1", &got)
	if got["t1"] != (Counts{Comments: 2, Attachments: 1, OpenSubs: 1}) {
		t.Fatalf("%+v", got)
	}
	getJSON(t, api.URL+"/v1/counts?gids=t1", &got)
	if n := f.count("POST /batch"); n != 1 {
		t.Fatalf("second call should hit cache, batch calls=%d", n)
	}
	if code, _ := doReq(t, "GET", api.URL+"/v1/counts?gids=", ""); code != 400 {
		t.Fatalf("empty gids must be 400")
	}
}

func TestMoveTask(t *testing.T) {
	f, _, api := newTestServer(t)
	reset := func() {
		f.mu.Lock()
		f.posts = nil
		f.mu.Unlock()
	}
	posts := func() []string {
		f.mu.Lock()
		defer f.mu.Unlock()
		return append([]string(nil), f.posts...)
	}
	cases := []struct{ name, body, want string }{
		{"before", `{"section_gid":"s2","insert_before":"t9"}`, `/sections/s2/addTask {"data":{"insert_before":"t9","task":"t1"}}`},
		{"after", `{"section_gid":"s2","insert_after":"t9"}`, `/sections/s2/addTask {"data":{"insert_after":"t9","task":"t1"}}`},
		{"neither", `{"section_gid":"s2"}`, `/sections/s2/addTask {"data":{"task":"t1"}}`},
	}
	for _, c := range cases {
		reset()
		getJSON(t, api.URL+"/v1/tasks/t1", nil)
		getJSON(t, api.URL+"/v1/my-tasks", nil)
		getJSON(t, api.URL+"/v1/projects/p1", nil)
		code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/move", c.body)
		if code != 200 || strings.TrimSpace(b) != `{"ok":true}` {
			t.Fatalf("%s: %d %s", c.name, code, b)
		}
		if got := posts(); len(got) != 1 || got[0] != c.want {
			t.Fatalf("%s: got %q want %q", c.name, got, c.want)
		}
	}
	// caches were invalidated after each of the 3 moves
	getJSON(t, api.URL+"/v1/tasks/t1", nil)
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	getJSON(t, api.URL+"/v1/projects/p1", nil)
	if f.count("GET /tasks/t1") != 4 || f.count("GET /user_task_lists/L1/tasks") != 4 || f.count("GET /projects/p1") != 4 {
		t.Fatalf("caches not invalidated")
	}
	reset()
	for _, body := range []string{
		`{"section_gid":"s2","insert_before":"a","insert_after":"b"}`,
		`{"insert_before":"a"}`,
		`not json`,
	} {
		if code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/move", body); code != 400 {
			t.Fatalf("%s: %d %s", body, code, b)
		}
	}
	if got := posts(); len(got) != 0 {
		t.Fatalf("invalid move reached upstream: %q", got)
	}
}

func TestTypeaheadAllFanOutAndMapping(t *testing.T) {
	f, _, api := newTestServer(t)
	var ta Typeahead
	if getJSON(t, api.URL+"/v1/typeahead?workspace=w1&type=all&query=a%20%26b%2Bc%3Fd%C3%A9", &ta) != 200 {
		t.Fatal("status")
	}
	if len(ta.Users) != 2 || ta.Users[0].Email != "ann@x" || ta.Users[0].Photo == nil || ta.Users[1].Email != "" || ta.Users[1].Photo != nil ||
		len(ta.Projects) != 1 || ta.Projects[0].Icon == nil || *ta.Projects[0].Icon != "rocket" ||
		len(ta.Tasks) != 2 || !ta.Tasks[0].Completed || ta.Tasks[0].Assignee == nil || ta.Tasks[0].Assignee.Name != "Ann" ||
		len(ta.Tasks[0].Projects) != 1 || ta.Tasks[1].Assignee != nil || ta.Tasks[1].Projects == nil {
		t.Fatalf("%+v", ta)
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if len(f.ta) != 3 {
		t.Fatalf("expected 3 upstream calls, got %d", len(f.ta))
	}
	seen := map[string]bool{}
	for i, q := range f.ta {
		seen[q.Get("resource_type")] = true
		if q.Get("query") != "a &b+c?dé" || q.Get("count") != "10" || q.Get("opt_fields") == "" {
			t.Errorf("upstream query %q", f.taRaw[i])
		}
		if !strings.Contains(f.taRaw[i], "query=a+%26b%2Bc%3Fd%C3%A9") {
			t.Errorf("query not URL-encoded: %s", f.taRaw[i])
		}
	}
	if !seen["user"] || !seen["project"] || !seen["task"] {
		t.Fatalf("fan-out: %v", seen)
	}
}

func TestTypeaheadSingleTypeEmptyArraysEmptyQueryAndCache(t *testing.T) {
	f, _, api := newTestServer(t)
	resp, err := http.Get(api.URL + "/v1/typeahead?workspace=w1&type=project")
	if err != nil {
		t.Fatal(err)
	}
	raw, _ := io.ReadAll(resp.Body)
	resp.Body.Close()
	if resp.StatusCode != 200 || !strings.Contains(string(raw), `"users":[]`) || !strings.Contains(string(raw), `"tasks":[]`) || strings.Contains(string(raw), `"projects":[]`) {
		t.Fatalf("%d %s", resp.StatusCode, raw)
	}
	getJSON(t, api.URL+"/v1/typeahead?workspace=w1&type=project", nil) // cached
	getJSON(t, api.URL+"/v1/typeahead?workspace=w1&type=project&query=x", nil)
	f.mu.Lock()
	defer f.mu.Unlock()
	if len(f.ta) != 2 {
		t.Fatalf("expected 2 upstream calls (cache hit on repeat), got %d", len(f.ta))
	}
	if q, ok := f.ta[0]["query"]; !ok || q[0] != "" || f.ta[0].Get("resource_type") != "project" {
		t.Fatalf("empty query passthrough: %q", f.taRaw[0])
	}
}

func TestTypeaheadCountClampAndValidation(t *testing.T) {
	f, _, api := newTestServer(t)
	for _, c := range []string{"100", "0", "-5", "7"} {
		if getJSON(t, api.URL+"/v1/typeahead?workspace=w1&type=user&query=q&count="+c, nil) != 200 {
			t.Fatalf("count=%s", c)
		}
	}
	for _, bad := range []string{"type=bogus", "type=user&count=abc"} {
		var eb errBody
		if getJSON(t, api.URL+"/v1/typeahead?workspace=w1&"+bad, &eb) != 400 || eb.Error == "" {
			t.Fatalf("%s: %+v", bad, eb)
		}
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	var got []string
	for _, q := range f.ta {
		got = append(got, q.Get("count"))
	}
	if strings.Join(got, ",") != "20,1,7" { // 0 and -5 both clamp to 1 and share one cache entry {
		t.Fatalf("clamped counts: %v", got)
	}
}

func TestDuplicateTask(t *testing.T) {
	f, s, api := newTestServer(t)
	s.dupBackoff = 5 * time.Millisecond
	atomic.StoreInt32(&f.dupPend, 2)
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	getJSON(t, api.URL+"/v1/projects/p1", nil)
	code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/duplicate", `{"name":"Copy"}`)
	if code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	var row TaskRow
	if err := json.Unmarshal([]byte(b), &row); err != nil {
		t.Fatal(err)
	}
	if row.GID != "n2" || row.Name != "Copy" || row.SectionGID == nil || *row.SectionGID != "s2" ||
		row.CustomStatus == nil || row.CustomStatus.Name != "On hold" || row.CustomStatus.Abbr == "" {
		t.Fatalf("%+v", row)
	}
	if n := atomic.LoadInt32(&f.jobPolls); n != 3 {
		t.Fatalf("job polls = %d, want 3", n)
	}
	f.mu.Lock()
	body := f.dupBody
	f.mu.Unlock()
	want := `{"data":{"include":["notes","assignee","subtasks","attachments","tags","projects","dependencies","parent"],"name":"Copy"}}`
	if body != want {
		t.Fatalf("body %s", body)
	}
	getJSON(t, api.URL+"/v1/my-tasks", nil)
	getJSON(t, api.URL+"/v1/projects/p1", nil)
	if f.count("GET /user_task_lists/L1/tasks") != 2 || f.count("GET /projects/p1") != 2 {
		t.Fatal("caches not invalidated")
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/tasks/t1/duplicate", `{"name":" "}`); code != 400 {
		t.Fatalf("empty name: %d", code)
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/tasks/t1/duplicate", `{"name":"X","include":["notes","bogus"]}`); code != 400 {
		t.Fatalf("bad include: %d", code)
	}
	// 대화상자에서 고른 include 가 그대로 간다
	if code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/duplicate", `{"name":"Copy2","include":["notes","dates"]}`); code != 200 {
		t.Fatalf("custom include: %d %s", code, b)
	}
	f.mu.Lock()
	body = f.dupBody
	f.mu.Unlock()
	if body != `{"data":{"include":["notes","dates"],"name":"Copy2"}}` {
		t.Fatalf("custom body %s", body)
	}
}

func TestDuplicateTaskTimeoutAndFailure(t *testing.T) {
	f, s, api := newTestServer(t)
	s.dupBackoff, s.dupTimeout = 5*time.Millisecond, 80*time.Millisecond
	atomic.StoreInt32(&f.dupPend, -1)
	code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/duplicate", `{"name":"Copy"}`)
	var eb errBody
	if json.Unmarshal([]byte(b), &eb) != nil || code != 504 || eb.Status != 504 || eb.Error == "" {
		t.Fatalf("timeout: %d %s", code, b)
	}
	atomic.StoreInt32(&f.dupPend, -2)
	code, b = doReq(t, "POST", api.URL+"/v1/tasks/t1/duplicate", `{"name":"Copy"}`)
	if json.Unmarshal([]byte(b), &eb) != nil || code != 502 || eb.Status != 502 {
		t.Fatalf("failed: %d %s", code, b)
	}
}

func lastCommentData(t *testing.T, f *fake) map[string]string {
	t.Helper()
	f.mu.Lock()
	raw := f.cmtBody
	f.mu.Unlock()
	var env struct {
		Data map[string]string `json:"data"`
	}
	if err := json.Unmarshal([]byte(raw), &env); err != nil {
		t.Fatalf("decode %q: %v", raw, err)
	}
	return env.Data
}

func TestCommentHTMLText(t *testing.T) {
	f, _, api := newTestServer(t)
	if code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/comments", `{"text":"plain"}`); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	if d := lastCommentData(t, f); d["text"] != "plain" || len(d) != 1 {
		t.Fatalf("plain %v", d)
	}
	if code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/comments", `{"html_text":"<body><strong>b</strong></body>"}`); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	if d := lastCommentData(t, f); d["html_text"] != "<body><strong>b</strong></body>" || len(d) != 1 {
		t.Fatalf("html %v", d)
	}
	if code, _ := doReq(t, "POST", api.URL+"/v1/tasks/t1/comments", `{"html_text":"<strong>b</strong>"}`); code != 400 {
		t.Fatalf("unwrapped html should be 400: %d", code)
	}
}

func TestPatchAndDeleteStory(t *testing.T) {
	f, _, api := newTestServer(t)
	patch := func(body string) (int, string) {
		return doReq(t, "PATCH", api.URL+"/v1/stories/st2?task=t1", body)
	}
	code, b := patch(`{"html_text":"<body>edited</body>","is_pinned":true}`)
	if code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	var st Story
	if err := json.Unmarshal([]byte(b), &st); err != nil || !st.IsEdited || !st.IsPinned || st.PermalinkURL == "" ||
		len(st.ReactionSummary) != 1 || st.ReactionSummary[0].EmojiBase != "👍" || !st.ReactionSummary[0].Reacted {
		t.Fatalf("story %+v (%v)", st, err)
	}
	f.mu.Lock()
	raw := f.cmtBody
	f.mu.Unlock()
	var env struct{ Data map[string]any }
	_ = json.Unmarshal([]byte(raw), &env)
	if env.Data["html_text"] != "<body>edited</body>" || env.Data["is_pinned"] != true || len(env.Data) != 2 {
		t.Fatalf("upstream body %s", raw)
	}
	if code, b := patch(`{"liked":false}`); code != 200 {
		t.Fatalf("like %d %s", code, b)
	}
	for _, bad := range []string{`{}`, `{"text":"  "}`, `{"html_text":"<b>x</b>"}`, `{"html_text":"<body></body>"}`} {
		if code, _ := patch(bad); code != 400 {
			t.Fatalf("%s should be 400, got %d", bad, code)
		}
	}
	if code, b := doReq(t, "DELETE", api.URL+"/v1/stories/st2?task=t1", ""); code != 200 || !strings.Contains(b, "ok") {
		t.Fatalf("delete %d %s", code, b)
	}
}

package localapi

import (
	"bufio"
	"context"
	"crypto/tls"
	"encoding/json"
	"errors"
	"fmt"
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
	"syscall"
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
	mux.HandleFunc("GET /users/me/favorites", func(w http.ResponseWriter, r *http.Request) { data(w, `[]`) })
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
		if r.URL.Query().Get("opt_fields") != "status_options.gid,status_options.name,status_options.color" {
			t.Errorf("custom_types opt_fields: %q", r.URL.RawQuery)
		}
		data(w, `{"gid":"ct1","status_options":[{"gid":"opt1","name":"On track","color":"green"},{"gid":"opt2","name":"On hold","color":"yellow"},{"gid":"opt3","name":"At risk","color":"red"}]}`)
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
		w.Write([]byte(`{"data":{"gid":"st9","type":"comment","resource_subtype":"comment_added","text":"x","comment_gid":"cm9","anchor_gid":"cm2","created_at":"2026-11-24T00:00:00Z"}}`))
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
		data(w, `[{"gid":"st2","type":"comment","text":"later","comment_gid":"cm2","anchor_gid":"t1","created_at":"2026-02-02T00:00:00Z"},{"gid":"st1","type":"system","text":"first","created_at":"2026-01-01T00:00:00Z"}]`)
	})
	mux.HandleFunc("PUT /tasks/t1", func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.puts = append(f.puts, string(b))
		f.mu.Unlock()
		data(w, `{"gid":"t1"}`)
	})
	mux.HandleFunc("DELETE /tasks/t1", func(w http.ResponseWriter, r *http.Request) { data(w, `{}`) })
	mux.HandleFunc("DELETE /tasks/gone", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(404)
		io.WriteString(w, `{"errors":[{"message":"task: Unknown object: gone"}]}`)
	})
	mux.HandleFunc("DELETE /tasks/denied", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(403)
		io.WriteString(w, `{"errors":[{"message":"Forbidden"}]}`)
	})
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
	for _, op := range []string{"addProject", "removeProject", "addTag", "removeTag", "addDependencies", "removeDependencies", "addDependents", "removeDependents", "addFollowers", "removeFollowers"} {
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
		if r.URL.Query().Get("opt_fields") != "gid,status,new_task.gid" {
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

// 다른 곳에서 먼저 지운 작업을 지우면(상위 404) 성공으로 답한다 — 바라던 상태이고, 오류로 답하면 UI 가 없는 작업의 패널을 열어 둔다.
// 권한 오류(403) 같은 다른 실패는 그대로 오류다.
func TestDeleteTaskAlreadyGoneIsSuccess(t *testing.T) {
	f, _, api := newTestServer(t)
	code, b := doReq(t, "DELETE", api.URL+"/v1/tasks/gone", "")
	if code != 200 || strings.TrimSpace(b) != `{"ok":true}` {
		t.Fatalf("already-deleted task: %d %s", code, b)
	}
	if f.count("DELETE /tasks/gone") != 1 {
		t.Fatalf("delete not sent upstream")
	}
	if code, b := doReq(t, "DELETE", api.URL+"/v1/tasks/denied", ""); code != 403 || !strings.Contains(b, "Forbidden") {
		t.Fatalf("forbidden delete must stay an error: %d %s", code, b)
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
	// 대댓글: parent_comment 가 업스트림 POST /tasks/{gid}/stories 로 전달되고 comment_gid·anchor_gid 를 돌려준다
	if code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/comments", `{"text":"reply","parent_comment":"cm2"}`); code != 200 {
		t.Fatalf("reply %d %s", code, b)
	} else {
		var st Story
		if err := json.Unmarshal([]byte(b), &st); err != nil || st.CommentGID == nil || *st.CommentGID != "cm9" || st.AnchorGID == nil || *st.AnchorGID != "cm2" {
			t.Fatalf("reply story %+v (%v)", st, err)
		}
	}
	if d := lastCommentData(t, f); d["text"] != "reply" || d["parent_comment"] != "cm2" || len(d) != 2 {
		t.Fatalf("reply upstream %v", d)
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

func TestCustomStatusFieldsAndRefresh(t *testing.T) {
	f, _, api := newTestServer(t)
	// TaskDetail includes custom_status_options and my_section_gid
	code, b := doReq(t, "GET", api.URL+"/v1/tasks/t1", "")
	if code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	var d TaskDetail
	if err := json.Unmarshal([]byte(b), &d); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if len(d.CustomStatusOptions) != 3 || d.CustomStatusOptions[0].GID != "opt1" {
		t.Fatalf("custom_status_options %+v", d.CustomStatusOptions)
	}
	// PATCH custom_type_status_option + custom_fields
	code, b = doReq(t, "PATCH", api.URL+"/v1/tasks/t1", `{"custom_type_status_option":"opt2","custom_fields":{"c1":"e9","c2":"JKD-1"}}`)
	if code != 200 {
		t.Fatalf("patch %d %s", code, b)
	}
	f.mu.Lock()
	lastPut := f.puts[len(f.puts)-1]
	f.mu.Unlock()
	if !strings.Contains(lastPut, `"custom_type_status_option":"opt2"`) || !strings.Contains(lastPut, `"c1":"e9"`) {
		t.Fatalf("upstream put: %s", lastPut)
	}
	// dependents relation
	if code, b := doReq(t, "POST", api.URL+"/v1/tasks/t1/rel/dependents", `{"gid":"t9"}`); code != 200 {
		t.Fatalf("dependents %d %s", code, b)
	}
	// ?refresh=1 bypasses cache
	n0 := f.count("GET /tasks/t1")
	if code, _ := doReq(t, "GET", api.URL+"/v1/tasks/t1", ""); code != 200 {
		t.Fatalf("cached get %d", code)
	}
	if f.count("GET /tasks/t1") != n0 {
		t.Fatalf("expected cache hit")
	}
	if code, _ := doReq(t, "GET", api.URL+"/v1/tasks/t1?refresh=1", ""); code != 200 {
		t.Fatalf("refresh get %d", code)
	}
	if f.count("GET /tasks/t1") != n0+1 {
		t.Fatalf("expected refresh to hit upstream, before=%d after=%d", n0, f.count("GET /tasks/t1"))
	}
}

type roundTripFunc func(*http.Request) (*http.Response, error)

func (f roundTripFunc) RoundTrip(r *http.Request) (*http.Response, error) { return f(r) }

func TestAttachmentFile(t *testing.T) {
	var sawOptFields string
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		sawOptFields = r.URL.Query().Get("opt_fields")
		w.Header().Set("Content-Type", "application/json")
		switch r.URL.Path {
		case "/attachments/a_asana":
			_, _ = w.Write([]byte(`{"data":{"gid":"a_asana","name":"spec.txt","host":"asana","download_url":"https://app.asana.com/0/0","view_url":"https://app.asana.com/0/0"}}`))
		case "/attachments/a_ext":
			_, _ = w.Write([]byte(`{"data":{"gid":"a_ext","name":"doc","host":"dropbox","download_url":"https://app.asana.com/0/0","view_url":"https://app.asana.com/0/0"}}`))
		case "/attachments/a_empty":
			_, _ = w.Write([]byte(`{"data":{"gid":"a_empty","name":"empty.bin","host":"asana","download_url":"","view_url":"https://app.asana.com/0/0"}}`))
		default:
			http.Error(w, `{"errors":[{"message":"not found"}]}`, 404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "")
	// download_url 요청에는 인증 헤더가 붙지 않아야 한다.
	s.imgClient = &http.Client{Transport: roundTripFunc(func(r *http.Request) (*http.Response, error) {
		if len(r.Header) > 0 {
			t.Errorf("unexpected headers on download_url: %v", r.Header)
		}
		h := make(http.Header)
		h.Set("Content-Type", "text/plain")
		return &http.Response{
			StatusCode: http.StatusOK,
			Header:     h,
			Body:       io.NopCloser(strings.NewReader("hello attachment")),
		}, nil
	})}
	h := s.Handler()

	// 1. Asana 호스팅 첨부 파일 정상 다운로드
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/attachments/a_asana/file", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("status=%d body=%s", rec.Code, rec.Body.String())
	}
	if sawOptFields != "name,host,download_url,view_url" {
		t.Fatalf("opt_fields=%q", sawOptFields)
	}
	if rec.Header().Get("Content-Type") != "text/plain" || rec.Header().Get("X-Attachment-Name") != "spec.txt" {
		t.Fatalf("headers ct=%q name=%q", rec.Header().Get("Content-Type"), rec.Header().Get("X-Attachment-Name"))
	}
	if rec.Body.String() != "hello attachment" {
		t.Fatalf("body=%q", rec.Body.String())
	}

	// 2. 외부 호스트 및 빈 download_url 은 422 반환
	for _, gid := range []string{"a_ext", "a_empty"} {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/attachments/"+gid+"/file", nil))
		if rec.Code != http.StatusUnprocessableEntity {
			t.Fatalf("%s: got %d (%s), want 422", gid, rec.Code, rec.Body.String())
		}
	}
}

func TestSearch(t *testing.T) {
	var hits int32
	var return402 int32
	var mu sync.Mutex
	var lastQuery url.Values
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/workspaces/w1/tasks/search":
			atomic.AddInt32(&hits, 1)
			mu.Lock()
			lastQuery = r.URL.Query()
			mu.Unlock()
			if atomic.LoadInt32(&return402) != 0 {
				w.WriteHeader(http.StatusPaymentRequired)
				_, _ = w.Write([]byte(`{"errors":[{"message":"Payment Required"}]}`))
				return
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"t1","name":"Review pricing page design","completed":false,"modified_at":"2026-11-24T00:00:00Z"}]}`))
		case r.Method == http.MethodPut && r.URL.Path == "/tasks/t1":
			_, _ = w.Write([]byte(`{"data":{"gid":"t1","name":"Updated","completed":true}}`))
		case r.Method == http.MethodGet && r.URL.Path == "/tasks/t1":
			_, _ = w.Write([]byte(`{"data":{"gid":"t1","name":"Updated","completed":true}}`))
		case r.Method == http.MethodGet && (r.URL.Path == "/tasks/t1/subtasks" || r.URL.Path == "/tasks/t1/stories" || r.URL.Path == "/attachments"):
			_, _ = w.Write([]byte(`{"data":[]}`))
		default:
			http.Error(w, `{"errors":[{"message":"unexpected"}]}`, 404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()

	// 1. q 와 created_by 가 모두 비거나 잘못된 created_by 면 400
	for _, p := range []string{"/v1/search?workspace=w1", "/v1/search?workspace=w1&q=%20", "/v1/search?workspace=w1&created_by=other"} {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest("GET", p, nil))
		if rec.Code != http.StatusBadRequest {
			t.Fatalf("GET %s = %d, want 400", p, rec.Code)
		}
	}

	// 2. 텍스트 검색 파라미터 검증 및 응답 형식 확인
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/search?workspace=w1&q=design", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("search status=%d body=%s", rec.Code, rec.Body.String())
	}
	var resp struct {
		Tasks []TaskRow `json:"tasks"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &resp); err != nil || len(resp.Tasks) != 1 || resp.Tasks[0].GID != "t1" {
		t.Fatalf("unexpected search body: %s", rec.Body.String())
	}
	mu.Lock()
	if lastQuery.Get("text") != "design" || lastQuery.Get("created_by.any") != "" ||
		lastQuery.Get("opt_fields") != taskRowFields || lastQuery.Get("limit") != "100" ||
		lastQuery.Get("sort_by") != "modified_at" || lastQuery.Get("sort_ascending") != "false" {
		t.Fatalf("unexpected upstream query: %v", lastQuery)
	}
	mu.Unlock()

	// 3. 같은 요청은 캐시 히트, refresh=1 은 캐시 우회
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/search?workspace=w1&q=design", nil))
	if atomic.LoadInt32(&hits) != 1 {
		t.Fatalf("expected cache hit, hits=%d", atomic.LoadInt32(&hits))
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/search?workspace=w1&q=design&refresh=1", nil))
	if atomic.LoadInt32(&hits) != 2 {
		t.Fatalf("expected refresh to bypass cache, hits=%d", atomic.LoadInt32(&hits))
	}

	// 4. 작업 변경 시 검색 캐시 무효화
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("PATCH", "/v1/tasks/t1", strings.NewReader(`{"completed":true}`)))
	if rec.Code != http.StatusOK {
		t.Fatalf("patch status=%d body=%s", rec.Code, rec.Body.String())
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/search?workspace=w1&q=design", nil))
	if atomic.LoadInt32(&hits) != 3 {
		t.Fatalf("expected mutation to invalidate search cache, hits=%d", atomic.LoadInt32(&hits))
	}

	// 5. created_by=me 필터 검증
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/search?workspace=w1&created_by=me", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("created_by=me status=%d body=%s", rec.Code, rec.Body.String())
	}
	mu.Lock()
	if lastQuery.Get("created_by.any") != "me" || lastQuery.Get("text") != "" {
		t.Fatalf("unexpected created_by query: %v", lastQuery)
	}
	mu.Unlock()

	// 6. 업스트림 402 는 그대로 전달
	atomic.StoreInt32(&return402, 1)
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/search?workspace=w1&q=paid", nil))
	if rec.Code != http.StatusPaymentRequired {
		t.Fatalf("402 passthrough: got %d, want 402", rec.Code)
	}
}

func TestProjectsListAndCreate(t *testing.T) {
	var (
		mu             sync.Mutex
		listHits       int32
		sidebarHits    int32
		lastListQuery  url.Values
		lastPostQuery  url.Values
		lastPostBody   map[string]any
	)
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/users/me":
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Me","email":"me@x","workspaces":[{"gid":"w1","name":"WS1"}]}}`))
		case r.Method == http.MethodGet && r.URL.Path == "/users/me/favorites":
			atomic.AddInt32(&sidebarHits, 1)
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/users/me/teams":
			_, _ = w.Write([]byte(`{"data":[{"gid":"tm1","name":"Product"}]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/teams/tm1/projects":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/portfolios":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/projects":
			atomic.AddInt32(&listHits, 1)
			mu.Lock()
			lastListQuery = r.URL.Query()
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":[{"gid":"p1","name":"Website relaunch","color":"dark-blue","icon":"rocket","owner":{"gid":"u2","name":"Jordan","photo":{"image_60x60":"https://x/u2.png"}},"team":{"gid":"tm1","name":"Product"},"privacy_setting":"public_to_workspace","modified_at":"2026-11-26T00:00:00Z","current_status_update":{"status_type":"on_track","title":"Good"}}]}`))
		case r.Method == http.MethodPost && r.URL.Path == "/projects":
			var raw struct {
				Data map[string]any `json:"data"`
			}
			_ = json.NewDecoder(r.Body).Decode(&raw)
			mu.Lock()
			lastPostQuery = r.URL.Query()
			lastPostBody = raw.Data
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"p99","name":"New Project","color":"dark-green","icon":"board"}}`))
		case r.Method == http.MethodPut && r.URL.Path == "/projects/p1":
			_, _ = w.Write([]byte(`{"data":{"gid":"p1"}}`))
		case r.Method == http.MethodDelete && r.URL.Path == "/projects/p1":
			_, _ = w.Write([]byte(`{"data":{}}`))
		default:
			http.Error(w, `{"errors":[{"message":"unexpected"}]}`, 404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()

	// 1. GET /v1/projects: 쿼리 파라미터·응답 필드 확인
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/projects?workspace=w1", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("GET /v1/projects = %d body=%s", rec.Code, rec.Body.String())
	}
	var listResp struct {
		Projects []ProjectSummary `json:"projects"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &listResp); err != nil || len(listResp.Projects) != 1 {
		t.Fatalf("unexpected projects body: %s", rec.Body.String())
	}
	p := listResp.Projects[0]
	if p.GID != "p1" || p.Name != "Website relaunch" || p.Owner == nil || p.Owner.Name != "Jordan" ||
		p.Team == nil || p.Team.GID != "tm1" || p.PrivacySetting != "public_to_workspace" ||
		p.ModifiedAt != "2026-11-26T00:00:00Z" || p.Status == nil || p.Status.Type != "on_track" {
		t.Fatalf("unexpected ProjectSummary: %+v", p)
	}
	mu.Lock()
	if lastListQuery.Get("workspace") != "w1" || lastListQuery.Get("archived") != "false" || lastListQuery.Get("opt_fields") != projectListFields {
		t.Fatalf("unexpected GET /projects query: %v", lastListQuery)
	}
	mu.Unlock()

	// 2. 캐시 히트 및 refresh=1 우회
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/projects?workspace=w1", nil))
	if atomic.LoadInt32(&listHits) != 1 {
		t.Fatalf("expected cache hit, hits=%d", atomic.LoadInt32(&listHits))
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/projects?workspace=w1&refresh=1", nil))
	if atomic.LoadInt32(&listHits) != 2 {
		t.Fatalf("expected refresh bypass, hits=%d", atomic.LoadInt32(&listHits))
	}

	// 사이드바 캐시 미리 채우기
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/sidebar?workspace=w1", nil))
	if rec.Code != http.StatusOK || atomic.LoadInt32(&sidebarHits) != 1 {
		t.Fatalf("sidebar warm failed: code=%d hits=%d", rec.Code, atomic.LoadInt32(&sidebarHits))
	}

	// 3. POST /v1/projects 유효성 검증(400)
	for _, bad := range []string{
		`{"name":"   "}`,
		`{"name":"A","default_view":"gantt"}`,
		`{"name":"A","privacy_setting":"everyone"}`,
		`{"name":"A","color":"neon-pink"}`,
	} {
		rec = httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest("POST", "/v1/projects", strings.NewReader(bad)))
		if rec.Code != http.StatusBadRequest {
			t.Fatalf("POST /v1/projects %s = %d, want 400", bad, rec.Code)
		}
	}

	// 4. POST /v1/projects 정상 생성 및 sidebar·projects 캐시 무효화
	body := `{"workspace":"w1","name":"New Project","team_gid":"tm1","default_view":"board","privacy_setting":"private_to_team","color":"dark-green","notes":"desc"}`
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("POST", "/v1/projects", strings.NewReader(body)))
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /v1/projects = %d body=%s", rec.Code, rec.Body.String())
	}
	var created ProjectRef
	if err := json.Unmarshal(rec.Body.Bytes(), &created); err != nil || created.GID != "p99" || created.Name != "New Project" {
		t.Fatalf("unexpected ProjectRef: %s", rec.Body.String())
	}
	mu.Lock()
	if lastPostQuery.Get("opt_fields") != "gid,name,color,icon" ||
		lastPostBody["workspace"] != "w1" || lastPostBody["team"] != "tm1" ||
		lastPostBody["default_view"] != "board" || lastPostBody["privacy_setting"] != "private_to_team" ||
		lastPostBody["color"] != "dark-green" || lastPostBody["notes"] != "desc" {
		t.Fatalf("unexpected POST /projects upstream: query=%v body=%v", lastPostQuery, lastPostBody)
	}
	mu.Unlock()

	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/projects?workspace=w1", nil))
	if atomic.LoadInt32(&listHits) != 3 {
		t.Fatalf("expected POST to invalidate projects cache, hits=%d", atomic.LoadInt32(&listHits))
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/sidebar?workspace=w1", nil))
	if atomic.LoadInt32(&sidebarHits) != 2 {
		t.Fatalf("expected POST to invalidate sidebar cache, hits=%d", atomic.LoadInt32(&sidebarHits))
	}

	// 5. PATCH / DELETE 시 projects 캐시 무효화
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("PATCH", "/v1/projects/p1", strings.NewReader(`{"name":"Renamed"}`)))
	if rec.Code != http.StatusOK {
		t.Fatalf("PATCH /v1/projects/p1 = %d", rec.Code)
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/projects?workspace=w1", nil))
	if atomic.LoadInt32(&listHits) != 4 {
		t.Fatalf("expected PATCH to invalidate projects cache, hits=%d", atomic.LoadInt32(&listHits))
	}

	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("DELETE", "/v1/projects/p1", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("DELETE /v1/projects/p1 = %d", rec.Code)
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/projects?workspace=w1", nil))
	if atomic.LoadInt32(&listHits) != 5 {
		t.Fatalf("expected DELETE to invalidate projects cache, hits=%d", atomic.LoadInt32(&listHits))
	}
}

func TestPortfoliosList(t *testing.T) {
	var favStatus int32 = http.StatusOK
	var ownedStatus int32 = http.StatusOK
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/users/me":
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Me","workspaces":[{"gid":"w1","name":"WS1"}]}}`))
		case r.Method == http.MethodGet && r.URL.Path == "/portfolios":
			if st := atomic.LoadInt32(&ownedStatus); st != http.StatusOK {
				w.WriteHeader(int(st))
				_, _ = w.Write([]byte(`{"errors":[{"message":"err"}]}`))
				return
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"pf1","name":"Product Roadmap","color":"dark-purple"},{"gid":"pf2","name":"Shared Dup","color":"dark-blue"}]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/users/me/favorites" && r.URL.Query().Get("resource_type") == "portfolio":
			if st := atomic.LoadInt32(&favStatus); st != http.StatusOK {
				w.WriteHeader(int(st))
				_, _ = w.Write([]byte(`{"errors":[{"message":"fav err"}]}`))
				return
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"pf2","name":"Shared Dup","color":"dark-blue"},{"gid":"pf3","name":"Shared Starred","color":"dark-green"}]}`))
		default:
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()

	// owner=me + favorites(portfolio) 중복 제거 병합 및 color 포함
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/portfolios?workspace=w1", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("GET /v1/portfolios = %d body=%s", rec.Code, rec.Body.String())
	}
	var listResp struct {
		Portfolios []PortfolioRef `json:"portfolios"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &listResp); err != nil || len(listResp.Portfolios) != 3 {
		t.Fatalf("unexpected merged portfolios: %s", rec.Body.String())
	}
	if listResp.Portfolios[0].GID != "pf1" || listResp.Portfolios[0].Color == nil || *listResp.Portfolios[0].Color != "dark-purple" || listResp.Portfolios[2].GID != "pf3" {
		t.Fatalf("unexpected portfolio refs: %+v", listResp.Portfolios)
	}

	// favorites 조회 실패는 무시(?refresh=1 로 캐시 우회)
	atomic.StoreInt32(&favStatus, http.StatusInternalServerError)
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/portfolios?workspace=w1&refresh=1", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("favorites failure should be ignored, got %d", rec.Code)
	}
	listResp.Portfolios = nil
	_ = json.Unmarshal(rec.Body.Bytes(), &listResp)
	if len(listResp.Portfolios) != 2 {
		t.Fatalf("expected 2 owned portfolios, got %+v", listResp.Portfolios)
	}

	// 402/403 은 그대로 전달(?refresh=1 로 캐시 우회)
	for _, code := range []int32{http.StatusPaymentRequired, http.StatusForbidden} {
		atomic.StoreInt32(&ownedStatus, code)
		rec = httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/portfolios?workspace=w1&refresh=1", nil))
		if rec.Code != int(code) {
			t.Fatalf("expected %d passthrough, got %d", code, rec.Code)
		}
	}
}

func TestPortfolioDetailAndRemove(t *testing.T) {
	var detailHits, itemsHits int32
	var gotDetailOpt, gotItemsOpt, gotRemoved string
	var mu sync.Mutex
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		switch r.URL.Path {
		case "/portfolios/pf1":
			atomic.AddInt32(&detailHits, 1)
			mu.Lock()
			gotDetailOpt = r.URL.Query().Get("opt_fields")
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"pf1","name":"Roadmap","color":"dark-purple","owner":{"gid":"u1","name":"Alex"},"current_status_update":{"status_type":"on_track","title":"Good"}}}`))
		case "/portfolios/pf1/items":
			atomic.AddInt32(&itemsHits, 1)
			mu.Lock()
			gotItemsOpt = r.URL.Query().Get("opt_fields")
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":[{"gid":"p1","name":"Web","resource_type":"project","color":"dark-blue","icon":"rocket","due_on":"2026-12-31"},{"gid":"pf9","name":"Sub","resource_type":"portfolio","color":"dark-orange"}]}`))
		case "/portfolios/pf1/addItem":
			_, _ = w.Write([]byte(`{"data":{}}`))
		case "/portfolios/pf1/removeItem":
			var raw struct{ Data struct{ Item string } }
			_ = json.NewDecoder(r.Body).Decode(&raw)
			mu.Lock()
			gotRemoved = raw.Data.Item
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{}}`))
		default:
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()
	req := func(m, p, b string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(m, p, strings.NewReader(b)))
		return rec
	}

	// 상세 조회 + opt_fields + 캐시 히트 + refresh=1 우회
	rec := req("GET", "/v1/portfolios/pf1", "")
	if rec.Code != 200 {
		t.Fatalf("GET detail = %d %s", rec.Code, rec.Body.String())
	}
	var detail PortfolioDetail
	if err := json.Unmarshal(rec.Body.Bytes(), &detail); err != nil || len(detail.Items) != 2 || detail.Items[1].ResourceType != "portfolio" {
		t.Fatalf("detail: %v %+v", err, detail)
	}
	mu.Lock()
	if gotDetailOpt != portfolioFields || gotItemsOpt != portfolioItemFields {
		t.Fatalf("opt_fields mismatch: %q / %q", gotDetailOpt, gotItemsOpt)
	}
	mu.Unlock()
	if req("GET", "/v1/portfolios/pf1", "").Code != 200 || atomic.LoadInt32(&detailHits) != 1 || atomic.LoadInt32(&itemsHits) != 1 {
		t.Fatalf("expected cache hit: %d/%d", detailHits, itemsHits)
	}
	if req("GET", "/v1/portfolios/pf1?refresh=1", "").Code != 200 || atomic.LoadInt32(&detailHits) != 2 {
		t.Fatalf("expected refresh bypass: %d", detailHits)
	}

	// 항목 추가·제거 시 상세 캐시 무효화
	if req("POST", "/v1/portfolios/pf1/items", `{"gid":"p3"}`).Code != 200 {
		t.Fatalf("addItem failed")
	}
	if req("GET", "/v1/portfolios/pf1", "").Code != 200 || atomic.LoadInt32(&detailHits) != 3 {
		t.Fatalf("expected addItem cache invalidation: %d", detailHits)
	}
	if req("DELETE", "/v1/portfolios/pf1/items/p1", "").Code != 200 {
		t.Fatalf("removeItem failed")
	}
	mu.Lock()
	if gotRemoved != "p1" {
		t.Fatalf("gotRemoved = %q", gotRemoved)
	}
	mu.Unlock()
	if req("GET", "/v1/portfolios/pf1", "").Code != 200 || atomic.LoadInt32(&detailHits) != 4 {
		t.Fatalf("expected removeItem cache invalidation: %d", detailHits)
	}
}

func TestTeamDetailAndCreate(t *testing.T) {
	var teamHits, usersHits, projsHits, sidebarHits int32
	var gotTeamOpt, gotUsersOpt, gotProjsOpt, gotProjsArchived, gotOrg, gotVis string
	var mu sync.Mutex

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/users/me":
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Me","workspaces":[{"gid":"w1","name":"WS1"}]}}`))
		case r.Method == http.MethodGet && r.URL.Path == "/users/me/favorites":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/users/me/teams":
			atomic.AddInt32(&sidebarHits, 1)
			_, _ = w.Write([]byte(`{"data":[{"gid":"tm1","name":"Product"}]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/teams/tm1":
			atomic.AddInt32(&teamHits, 1)
			mu.Lock()
			gotTeamOpt = r.URL.Query().Get("opt_fields")
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"tm1","name":"Product","description":"Core team","html_description":"<body>Core team</body>","visibility":"public"}}`))
		case r.Method == http.MethodGet && r.URL.Path == "/teams/tm1/users":
			atomic.AddInt32(&usersHits, 1)
			mu.Lock()
			gotUsersOpt = r.URL.Query().Get("opt_fields")
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":[{"gid":"u1","name":"Alex"},{"gid":"u2","name":"Jordan"}]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/teams/tm1/projects":
			atomic.AddInt32(&projsHits, 1)
			mu.Lock()
			gotProjsOpt = r.URL.Query().Get("opt_fields")
			gotProjsArchived = r.URL.Query().Get("archived")
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":[{"gid":"p1","name":"Website","color":"dark-blue","icon":"rocket","privacy_setting":"public_to_workspace","modified_at":"2026-11-26T00:00:00Z"}]}`))
		case r.Method == http.MethodPost && r.URL.Path == "/teams":
			var raw struct {
				Data struct {
					Organization string `json:"organization"`
					Name         string `json:"name"`
					Visibility   string `json:"visibility"`
				} `json:"data"`
			}
			_ = json.NewDecoder(r.Body).Decode(&raw)
			mu.Lock()
			gotOrg = raw.Data.Organization
			gotVis = raw.Data.Visibility
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"tm9","name":"Platform"}}`))
		default:
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()
	call := func(m, p, b string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(m, p, strings.NewReader(b)))
		return rec
	}

	// GET /v1/teams/tm1: opt_fields 검증, 캐시 히트 및 refresh=1 우회
	rec := call("GET", "/v1/teams/tm1", "")
	if rec.Code != 200 {
		t.Fatalf("GET /v1/teams/tm1 = %d %s", rec.Code, rec.Body.String())
	}
	var detail TeamDetail
	if err := json.Unmarshal(rec.Body.Bytes(), &detail); err != nil || detail.Name != "Product" || len(detail.Members) != 2 || len(detail.Projects) != 1 {
		t.Fatalf("unexpected team detail: %v %+v", err, detail)
	}
	mu.Lock()
	if gotTeamOpt != teamFields || gotUsersOpt != teamUserFields || gotProjsOpt != projectListFields || gotProjsArchived != "false" {
		t.Fatalf("opt_fields/archived mismatch: %q / %q / %q / %q", gotTeamOpt, gotUsersOpt, gotProjsOpt, gotProjsArchived)
	}
	mu.Unlock()
	if call("GET", "/v1/teams/tm1", "").Code != 200 || atomic.LoadInt32(&teamHits) != 1 || atomic.LoadInt32(&usersHits) != 1 || atomic.LoadInt32(&projsHits) != 1 {
		t.Fatalf("expected team detail cache hit: %d/%d/%d", teamHits, usersHits, projsHits)
	}
	if call("GET", "/v1/teams/tm1?refresh=1", "").Code != 200 || atomic.LoadInt32(&teamHits) != 2 {
		t.Fatalf("expected refresh=1 bypass: %d", teamHits)
	}

	// POST /v1/teams: 입력 검증 + 생성 + sidebar 캐시 무효화
	if call("POST", "/v1/teams", `{"name":"   "}`).Code != http.StatusBadRequest {
		t.Fatalf("empty team name should return 400")
	}
	if call("POST", "/v1/teams", `{"name":"X","visibility":"invalid"}`).Code != http.StatusBadRequest {
		t.Fatalf("invalid visibility should return 400")
	}
	if call("GET", "/v1/sidebar?workspace=w1", "").Code != 200 || atomic.LoadInt32(&sidebarHits) != 1 {
		t.Fatalf("initial sidebar load failed: hits=%d", sidebarHits)
	}
	rec = call("POST", "/v1/teams", `{"name":"Platform","description":"Infra","visibility":"request_to_join"}`)
	if rec.Code != 200 {
		t.Fatalf("POST /v1/teams = %d %s", rec.Code, rec.Body.String())
	}
	var created Ref
	if err := json.Unmarshal(rec.Body.Bytes(), &created); err != nil || created.GID != "tm9" || created.Name != "Platform" {
		t.Fatalf("unexpected created team: %s", rec.Body.String())
	}
	mu.Lock()
	if gotOrg != "w1" || gotVis != "request_to_join" {
		t.Fatalf("create payload mismatch: org=%q vis=%q", gotOrg, gotVis)
	}
	mu.Unlock()
	if call("GET", "/v1/sidebar?workspace=w1", "").Code != 200 || atomic.LoadInt32(&sidebarHits) != 2 {
		t.Fatalf("expected POST /v1/teams to invalidate sidebar cache: hits=%d", sidebarHits)
	}
}

func TestTeamInviteAndRemoveMember(t *testing.T) {
	var teamHits, typeaheadHits int32
	var gotTeamAdd, gotWsAdd, gotRemoved string
	var mu sync.Mutex

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/users/me":
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Me","workspaces":[{"gid":"w1","name":"WS1"}]}}`))
		case r.Method == http.MethodGet && r.URL.Path == "/teams/tm1":
			atomic.AddInt32(&teamHits, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"tm1","name":"Product","visibility":"public"}}`))
		case r.Method == http.MethodGet && (r.URL.Path == "/teams/tm1/users" || r.URL.Path == "/teams/tm1/projects"):
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == http.MethodGet && r.URL.Path == "/workspaces/w1/typeahead":
			atomic.AddInt32(&typeaheadHits, 1)
			_, _ = w.Write([]byte(`{"data":[{"gid":"u1","name":"Me"}]}`))
		case r.Method == http.MethodPost && r.URL.Path == "/teams/tm1/addUser":
			var raw struct{ Data struct{ User string } }
			_ = json.NewDecoder(r.Body).Decode(&raw)
			mu.Lock()
			gotTeamAdd = raw.Data.User
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{}}`))
		case r.Method == http.MethodPost && r.URL.Path == "/workspaces/w1/addUser":
			var raw struct{ Data struct{ User string } }
			_ = json.NewDecoder(r.Body).Decode(&raw)
			mu.Lock()
			gotWsAdd = raw.Data.User
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{}}`))
		case r.Method == http.MethodPost && r.URL.Path == "/teams/tm1/removeUser":
			var raw struct{ Data struct{ User string } }
			_ = json.NewDecoder(r.Body).Decode(&raw)
			mu.Lock()
			gotRemoved = raw.Data.User
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{}}`))
		default:
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()
	call := func(m, p, b string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(m, p, strings.NewReader(b)))
		return rec
	}

	if call("POST", "/v1/invite", `{"user":""}`).Code != http.StatusBadRequest {
		t.Fatalf("empty user should return 400")
	}
	_ = call("GET", "/v1/teams/tm1", "")
	_ = call("GET", "/v1/typeahead?workspace=w1&type=user&query=a", "")

	// 팀 초대 → 팀 상세·typeahead 캐시 무효화
	if rec := call("POST", "/v1/invite", `{"team_gid":"tm1","user":"u9"}`); rec.Code != 200 {
		t.Fatalf("team invite = %d %s", rec.Code, rec.Body.String())
	}
	mu.Lock()
	if gotTeamAdd != "u9" {
		t.Fatalf("gotTeamAdd = %q", gotTeamAdd)
	}
	mu.Unlock()
	_ = call("GET", "/v1/teams/tm1", "")
	_ = call("GET", "/v1/typeahead?workspace=w1&type=user&query=a", "")
	if atomic.LoadInt32(&teamHits) != 2 || atomic.LoadInt32(&typeaheadHits) != 2 {
		t.Fatalf("expected team invite cache invalidation: team=%d ta=%d", teamHits, typeaheadHits)
	}

	// 워크스페이스 초대 → 팀 상세 캐시 무효화
	if rec := call("POST", "/v1/invite", `{"user":"u10"}`); rec.Code != 200 {
		t.Fatalf("workspace invite = %d %s", rec.Code, rec.Body.String())
	}
	mu.Lock()
	if gotWsAdd != "u10" {
		t.Fatalf("gotWsAdd = %q", gotWsAdd)
	}
	mu.Unlock()
	_ = call("GET", "/v1/teams/tm1", "")
	if atomic.LoadInt32(&teamHits) != 3 {
		t.Fatalf("expected workspace invite cache invalidation: team=%d", teamHits)
	}

	// 팀 멤버 제거 → 팀 상세 캐시 무효화
	if rec := call("DELETE", "/v1/teams/tm1/members/u2", ""); rec.Code != 200 {
		t.Fatalf("remove member = %d %s", rec.Code, rec.Body.String())
	}
	mu.Lock()
	if gotRemoved != "u2" {
		t.Fatalf("gotRemoved = %q", gotRemoved)
	}
	mu.Unlock()
	_ = call("GET", "/v1/teams/tm1", "")
	if atomic.LoadInt32(&teamHits) != 4 {
		t.Fatalf("expected member removal cache invalidation: team=%d", teamHits)
	}
}

func TestDuplicateSection(t *testing.T) {
	var mu sync.Mutex
	var createdSecBody map[string]any
	var addTaskBodies []map[string]string
	var dupBodies []map[string]any
	var jobPolls int32
	var projHits int32

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == "GET" && r.URL.Path == "/projects/p1":
			atomic.AddInt32(&projHits, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"p1","name":"P1"}}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1/sections":
			_, _ = w.Write([]byte(`{"data":[{"gid":"s1","name":"Todo"}]}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1/tasks":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/sections/s1":
			if r.URL.Query().Get("opt_fields") != "name" {
				t.Errorf("GET /sections/s1 opt_fields = %q", r.URL.RawQuery)
			}
			_, _ = w.Write([]byte(`{"data":{"gid":"s1","name":"Sprint 1"}}`))
		case r.Method == "POST" && r.URL.Path == "/projects/p1/sections":
			if r.URL.Query().Get("opt_fields") != "gid,name" {
				t.Errorf("POST /projects/p1/sections opt_fields = %q", r.URL.RawQuery)
			}
			var env struct{ Data map[string]any }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			createdSecBody = env.Data
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"s_new","name":"` + env.Data["name"].(string) + `"}}`))
		case r.Method == "GET" && r.URL.Path == "/sections/s1/tasks":
			if r.URL.Query().Get("opt_fields") != "gid,name,resource_subtype" || r.URL.Query().Get("limit") != "50" {
				t.Errorf("GET /sections/s1/tasks query = %q", r.URL.RawQuery)
			}
			_, _ = w.Write([]byte(`{"data":[` +
				`{"gid":"t1","name":"First","resource_subtype":"default_task"},` +
				`{"gid":"t_div","name":"Divider","resource_subtype":"section"},` +
				`{"gid":"t2","name":"Second","resource_subtype":"default_task"},` +
				`{"gid":"t_fail","name":"Broken","resource_subtype":"default_task"}` +
				`]}`))
		case r.Method == "POST" && r.URL.Path == "/tasks/t1/duplicate":
			var env struct{ Data map[string]any }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			dupBodies = append(dupBodies, env.Data)
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"j1","status":"in_progress"}}`))
		case r.Method == "GET" && r.URL.Path == "/jobs/j1":
			atomic.AddInt32(&jobPolls, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"j1","status":"succeeded","new_task":{"gid":"nt1"}}}`))
		case r.Method == "POST" && r.URL.Path == "/tasks/t2/duplicate":
			var env struct{ Data map[string]any }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			dupBodies = append(dupBodies, env.Data)
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"j2","status":"succeeded","new_task":{"gid":"nt2"}}}`))
		case r.Method == "POST" && r.URL.Path == "/tasks/t_fail/duplicate":
			w.WriteHeader(500)
			_, _ = w.Write([]byte(`{"errors":[{"message":"boom"}]}`))
		case r.Method == "POST" && r.URL.Path == "/sections/s_new/addTask":
			var env struct{ Data map[string]string }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			addTaskBodies = append(addTaskBodies, env.Data)
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{}}`))
		default:
			t.Errorf("unexpected %s %s", r.Method, r.URL.String())
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	s.dupBackoff = 2 * time.Millisecond
	h := s.Handler()
	call := func(m, p, b string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(m, p, strings.NewReader(b)))
		return rec
	}

	// project_gid 누락 시 400
	if rec := call("POST", "/v1/sections/s1/duplicate", `{}`); rec.Code != http.StatusBadRequest {
		t.Fatalf("missing project_gid = %d", rec.Code)
	}

	// 캐시 워밍업
	_ = call("GET", "/v1/projects/p1", "")
	if atomic.LoadInt32(&projHits) != 1 {
		t.Fatalf("projHits = %d", projHits)
	}

	// 이름 생략 시 원본 이름 조회 → Copy of Sprint 1 생성, 구분선 제외, 순서 체이닝, 실패 1건 집계
	rec := call("POST", "/v1/sections/s1/duplicate", `{"project_gid":"p1"}`)
	if rec.Code != 200 {
		t.Fatalf("duplicate section = %d %s", rec.Code, rec.Body.String())
	}
	var out struct {
		Section Ref `json:"section"`
		Copied  int `json:"copied"`
		Failed  int `json:"failed"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &out); err != nil {
		t.Fatal(err)
	}
	if out.Section.GID != "s_new" || out.Section.Name != "Copy of Sprint 1" || out.Copied != 2 || out.Failed != 1 {
		t.Fatalf("unexpected response: %+v", out)
	}
	if atomic.LoadInt32(&jobPolls) != 1 {
		t.Fatalf("expected 1 job poll for j1, got %d", jobPolls)
	}
	mu.Lock()
	if createdSecBody["insert_after"] != "s1" || createdSecBody["name"] != "Copy of Sprint 1" {
		t.Fatalf("createdSecBody = %+v", createdSecBody)
	}
	if len(addTaskBodies) != 2 || addTaskBodies[0]["task"] != "nt1" || addTaskBodies[0]["insert_after"] != "" ||
		addTaskBodies[1]["task"] != "nt2" || addTaskBodies[1]["insert_after"] != "nt1" {
		t.Fatalf("addTaskBodies = %+v", addTaskBodies)
	}
	if len(dupBodies) != 2 {
		t.Fatalf("dupBodies len = %d", len(dupBodies))
	}
	mu.Unlock()

	// 캐시 무효화 확인
	_ = call("GET", "/v1/projects/p1", "")
	if atomic.LoadInt32(&projHits) != 2 {
		t.Fatalf("expected project cache invalidation, projHits=%d", projHits)
	}
}

func TestSSEReconnectWithinGraceReusesPoller(t *testing.T) {
	var sigHits int32
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/users/me":
			w.Write([]byte(`{"data":{"gid":"u1","name":"U","workspaces":[{"gid":"w1","name":"W"}]}}`))
		case "/users/me/notifications":
			atomic.AddInt32(&sigHits, 1)
			w.Write([]byte(`{"data":[]}`))
		case "/users/me/user_task_list":
			w.Write([]byte(`{"data":{"gid":"utl1"}}`))
		case "/user_task_lists/utl1/tasks":
			w.Write([]byte(`{"data":[]}`))
		case "/events":
			w.Write([]byte(`{"data":[],"sync":"s1","has_more":false}`))
		default:
			w.Write([]byte(`{"data":[]}`))
		}
	}))
	defer up.Close()
	s := New(asana.NewWithBase("test", up.URL), "")
	s.eventsEvery = 5 * time.Second
	s.sigEvery = 5 * time.Second
	s.pollGrace = 400 * time.Millisecond
	defer s.hub.stop()

	c1 := &sseClient{ch: make(chan []byte, 4), watch: []watchRef{{"task", "t1"}}}
	s.hub.add(c1)
	time.Sleep(120 * time.Millisecond)
	if before := atomic.LoadInt32(&sigHits); before != 1 {
		t.Fatalf("expected 1 initial sig poll, got %d", before)
	}
	s.hub.remove(c1)
	c2 := &sseClient{ch: make(chan []byte, 4), watch: []watchRef{{"task", "t2"}}}
	s.hub.add(c2)
	time.Sleep(150 * time.Millisecond)
	if after := atomic.LoadInt32(&sigHits); after != 1 {
		t.Fatalf("rapid reconnect should reuse poller without extra sig poll, got %d", after)
	}
	s.hub.remove(c2)
	time.Sleep(550 * time.Millisecond)
	s.hub.mu.Lock()
	stopped := s.hub.cancel == nil
	s.hub.mu.Unlock()
	if !stopped {
		t.Fatal("expected poller to stop after pollGrace")
	}
}

func TestCountsPutIfGenAndParRecover(t *testing.T) {
	m := newTTLMap[Counts](time.Minute)
	gen := m.Gen()
	m.Invalidate("t1")
	if m.PutIfGen("t1", gen, Counts{Comments: 99}) {
		t.Fatal("PutIfGen should reject stale generation")
	}
	gen2 := m.Gen()
	if !m.PutIfGen("t1", gen2, Counts{Comments: 2}) {
		t.Fatal("PutIfGen should succeed for current generation")
	}
	if err := par(func() error { panic("boom") }); err == nil || !strings.Contains(err.Error(), "boom") {
		t.Fatalf("expected recovered panic error, got %v", err)
	}
	if err := parCtx(context.Background(), func(ctx context.Context) error { panic("boom2") }); err == nil || !strings.Contains(err.Error(), "boom2") {
		t.Fatalf("expected recovered parCtx panic error, got %v", err)
	}
}

func TestPatchTaskValidatesYYYYMMDDAndTypeaheadRefresh(t *testing.T) {
	var hits int32
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/users/me":
			w.Write([]byte(`{"data":{"gid":"u1","name":"U","workspaces":[{"gid":"w1","name":"W"}]}}`))
		case "/workspaces/w1/typeahead":
			atomic.AddInt32(&hits, 1)
			w.Write([]byte(`{"data":[{"gid":"t1","name":"T","completed":false,"custom_fields":[{"gid":"cf1","name":"Note","type":"text","display_value":"alpha-beta"},{"gid":"cf2","name":"Key","type":"custom_id","display_value":"ENG-42"}]}]}`))
		default:
			w.Write([]byte(`{"data":{}}`))
		}
	}))
	defer up.Close()
	h := New(asana.NewWithBase("test", up.URL), "").Handler()
	for _, body := range []string{`{"due_on":"2026/11/26"}`, `{"start_on":"bad-date"}`} {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest("PATCH", "/v1/tasks/t1", strings.NewReader(body)))
		if rec.Code != http.StatusBadRequest {
			t.Fatalf("body=%s want 400 got %d", body, rec.Code)
		}
	}
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/typeahead?workspace=w1&type=task&query=T", nil))
	var ta Typeahead
	if err := json.Unmarshal(rec.Body.Bytes(), &ta); err != nil || len(ta.Tasks) != 1 || ta.Tasks[0].CustomID != "ENG-42" {
		t.Fatalf("expected custom_id ENG-42, got %+v", ta.Tasks)
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/typeahead?workspace=w1&type=task&query=T", nil))
	if atomic.LoadInt32(&hits) != 1 {
		t.Fatalf("expected cache hit, hits=%d", hits)
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/typeahead?workspace=w1&type=task&query=T&refresh=1", nil))
	if atomic.LoadInt32(&hits) != 2 {
		t.Fatalf("expected refresh bypass, hits=%d", hits)
	}
}

func TestUserProfile(t *testing.T) {
	var userHits int32
	var failTeams, failTasks atomic.Bool
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == "GET" && r.URL.Path == "/users/u2":
			atomic.AddInt32(&userHits, 1)
			if got := r.URL.Query().Get("opt_fields"); !strings.Contains(got, "photo.image_60x60") {
				t.Errorf("missing opt_fields: %q", got)
			}
			_, _ = w.Write([]byte(`{"data":{"gid":"u2","name":"Jordan Lee","email":"jordan","photo":null}}`))
		case r.Method == "GET" && r.URL.Path == "/users/u2/teams":
			if failTeams.Load() {
				w.WriteHeader(403)
				_, _ = w.Write([]byte(`{"errors":[{"message":"forbidden"}]}`))
				return
			}
			if r.URL.Query().Get("organization") != "w1" {
				t.Errorf("organization = %q", r.URL.Query().Get("organization"))
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"tm1","name":"Product"}]}`))
		case r.Method == "GET" && r.URL.Path == "/tasks":
			if failTasks.Load() {
				w.WriteHeader(402)
				_, _ = w.Write([]byte(`{"errors":[{"message":"upgrade required"}]}`))
				return
			}
			q := r.URL.Query()
			if q.Get("assignee") != "u2" || q.Get("workspace") != "w1" || q.Get("completed_since") != "now" {
				t.Errorf("unexpected tasks query: %s", r.URL.RawQuery)
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"t12","name":"Migrate blog","completed":false,"resource_subtype":"default_task"}]}`))
		default:
			t.Errorf("unexpected %s %s", r.Method, r.URL.String())
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()
	call := func(p string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest("GET", p, nil))
		return rec
	}

	// 정상 조회 + 캐시 히트 확인
	rec := call("/v1/users/u2?workspace=w1")
	if rec.Code != 200 {
		t.Fatalf("profile = %d %s", rec.Code, rec.Body.String())
	}
	var out UserProfile
	if err := json.Unmarshal(rec.Body.Bytes(), &out); err != nil {
		t.Fatal(err)
	}
	if out.GID != "u2" || out.Name != "Jordan Lee" || out.Email != "jordan" || len(out.Teams) != 1 || len(out.Tasks) != 1 {
		t.Fatalf("unexpected profile: %+v", out)
	}
	_ = call("/v1/users/u2?workspace=w1")
	if atomic.LoadInt32(&userHits) != 1 {
		t.Fatalf("expected cache hit, userHits=%d", userHits)
	}

	// ?refresh=1 우회 + 팀/작업 실패 시 빈 배열 폴백 확인
	failTeams.Store(true)
	failTasks.Store(true)
	rec = call("/v1/users/u2?workspace=w1&refresh=1")
	if rec.Code != 200 {
		t.Fatalf("profile refresh = %d %s", rec.Code, rec.Body.String())
	}
	if atomic.LoadInt32(&userHits) != 2 {
		t.Fatalf("expected cache bypass, userHits=%d", userHits)
	}
	var out2 UserProfile
	if err := json.Unmarshal(rec.Body.Bytes(), &out2); err != nil {
		t.Fatal(err)
	}
	if len(out2.Teams) != 0 || len(out2.Tasks) != 0 {
		t.Fatalf("expected empty teams/tasks fallback, got %+v", out2)
	}
}

func TestProjectCustomizeAndTemplateInstantiate(t *testing.T) {
	var projHits int32
	var jobPolls int32
	var paidBlock atomic.Bool
	var addedFields []string
	var removedFields []string
	var createdCF map[string]any
	var mu sync.Mutex

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == "GET" && r.URL.Path == "/users/me":
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Me","workspaces":[{"gid":"w1","name":"W"}]}}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1":
			atomic.AddInt32(&projHits, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"p1","name":"Proj"}}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1/sections":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1/tasks":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/task_templates":
			if paidBlock.Load() {
				w.WriteHeader(402)
				_, _ = w.Write([]byte(`{"errors":[{"message":"premium only"}]}`))
				return
			}
			if r.URL.Query().Get("project") != "p1" {
				t.Errorf("project query = %q", r.URL.Query().Get("project"))
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"tt1","name":"Bug report"}]}`))
		case r.Method == "GET" && r.URL.Path == "/workspaces/w1/custom_fields":
			if paidBlock.Load() {
				w.WriteHeader(403)
				_, _ = w.Write([]byte(`{"errors":[{"message":"forbidden"}]}`))
				return
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"cf1","name":"Priority","type":"enum","enabled":true}]}`))
		case r.Method == "POST" && r.URL.Path == "/custom_fields":
			var env struct{ Data map[string]any }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			createdCF = env.Data
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"cf_new"}}`))
		case r.Method == "POST" && r.URL.Path == "/projects/p1/addCustomFieldSetting":
			var env struct{ Data map[string]string }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			addedFields = append(addedFields, env.Data["custom_field"])
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{}}`))
		case r.Method == "POST" && r.URL.Path == "/projects/p1/removeCustomFieldSetting":
			var env struct{ Data map[string]string }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			removedFields = append(removedFields, env.Data["custom_field"])
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{}}`))
		case r.Method == "POST" && r.URL.Path == "/task_templates/tt1/instantiateTask":
			_, _ = w.Write([]byte(`{"data":{"gid":"j1","status":"in_progress"}}`))
		case r.Method == "GET" && r.URL.Path == "/jobs/j1":
			atomic.AddInt32(&jobPolls, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"j1","status":"succeeded","new_task":{"gid":"t_inst"}}}`))
		case r.Method == "GET" && r.URL.Path == "/tasks/t_inst":
			_, _ = w.Write([]byte(`{"data":{"gid":"t_inst","name":"Bug report #1","completed":false,"resource_subtype":"default_task"}}`))
		default:
			t.Errorf("unexpected %s %s", r.Method, r.URL.String())
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	s.dupBackoff = 5 * time.Millisecond
	h := s.Handler()
	call := func(m, p, b string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(m, p, strings.NewReader(b)))
		return rec
	}

	// 1. Customize 조회 정상 + 402/403 폴백
	rec := call("GET", "/v1/projects/p1/customize?workspace=w1", "")
	if rec.Code != 200 {
		t.Fatalf("customize = %d %s", rec.Code, rec.Body.String())
	}
	var cust ProjectCustomize
	if err := json.Unmarshal(rec.Body.Bytes(), &cust); err != nil {
		t.Fatal(err)
	}
	if len(cust.TaskTemplates) != 1 || cust.TaskTemplates[0].GID != "tt1" || len(cust.WorkspaceFields) != 1 || cust.WorkspaceFields[0].GID != "cf1" {
		t.Fatalf("unexpected customize: %+v", cust)
	}

	paidBlock.Store(true)
	rec = call("GET", "/v1/projects/p1/customize?workspace=w1&refresh=1", "")
	if rec.Code != 200 {
		t.Fatalf("customize 402/403 fallback = %d %s", rec.Code, rec.Body.String())
	}
	var custEmpty ProjectCustomize
	if err := json.Unmarshal(rec.Body.Bytes(), &custEmpty); err != nil {
		t.Fatal(err)
	}
	if len(custEmpty.TaskTemplates) != 0 || len(custEmpty.WorkspaceFields) != 0 {
		t.Fatalf("expected empty fallback, got %+v", custEmpty)
	}

	// 2. 커스텀 필드 검증 오류(400)
	if rec := call("POST", "/v1/projects/p1/custom-fields", `{}`); rec.Code != 400 {
		t.Fatalf("empty body = %d", rec.Code)
	}
	if rec := call("POST", "/v1/projects/p1/custom-fields", `{"name":"Foo","type":"enum"}`); rec.Code != 400 {
		t.Fatalf("invalid type = %d", rec.Code)
	}

	// 3. 기존 커스텀 필드 추가 + 새 커스텀 필드 생성·연결 + 제거 및 캐시 무효화
	_ = call("GET", "/v1/projects/p1", "")
	if rec := call("POST", "/v1/projects/p1/custom-fields", `{"custom_field_gid":"cf1"}`); rec.Code != 200 {
		t.Fatalf("add existing cf = %d %s", rec.Code, rec.Body.String())
	}
	if rec := call("POST", "/v1/projects/p1/custom-fields", `{"name":"Estimate","type":"number"}`); rec.Code != 200 {
		t.Fatalf("create cf = %d %s", rec.Code, rec.Body.String())
	}
	if rec := call("DELETE", "/v1/projects/p1/custom-fields/cf1", ""); rec.Code != 200 {
		t.Fatalf("remove cf = %d %s", rec.Code, rec.Body.String())
	}
	_ = call("GET", "/v1/projects/p1", "")
	if atomic.LoadInt32(&projHits) != 2 {
		t.Fatalf("expected project cache invalidation, projHits=%d", projHits)
	}
	mu.Lock()
	if len(addedFields) != 2 || addedFields[0] != "cf1" || addedFields[1] != "cf_new" {
		t.Fatalf("addedFields = %+v", addedFields)
	}
	if createdCF["resource_subtype"] != "number" || createdCF["name"] != "Estimate" {
		t.Fatalf("createdCF = %+v", createdCF)
	}
	if len(removedFields) != 1 || removedFields[0] != "cf1" {
		t.Fatalf("removedFields = %+v", removedFields)
	}
	mu.Unlock()

	// 4. 태스크 템플릿 실행(waitJob 폴링) + 캐시 무효화
	rec = call("POST", "/v1/task-templates/tt1/instantiate", `{"name":"Bug report #1"}`)
	if rec.Code != 200 {
		t.Fatalf("instantiate = %d %s", rec.Code, rec.Body.String())
	}
	var row TaskRow
	if err := json.Unmarshal(rec.Body.Bytes(), &row); err != nil {
		t.Fatal(err)
	}
	if row.GID != "t_inst" || row.Name != "Bug report #1" || atomic.LoadInt32(&jobPolls) != 1 {
		t.Fatalf("unexpected instantiate result: %+v polls=%d", row, jobPolls)
	}
	_ = call("GET", "/v1/projects/p1", "")
	if atomic.LoadInt32(&projHits) != 3 {
		t.Fatalf("expected project cache invalidation after instantiate, projHits=%d", projHits)
	}
}

func TestImportProjectCSV(t *testing.T) {
	var mu sync.Mutex
	var createdSections []string
	var createdTasks []map[string]any
	var addedToSec []string
	var projHits int32
	taskSeq := 0

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == "GET" && r.URL.Path == "/users/me":
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Sam","workspaces":[{"gid":"w1","name":"W"}]}}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1":
			atomic.AddInt32(&projHits, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"p1","name":"P1"}}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1/tasks":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1/sections":
			_, _ = w.Write([]byte(`{"data":[{"gid":"s1","name":"할 일"}]}`))
		case r.Method == "POST" && r.URL.Path == "/projects/p1/sections":
			var env struct{ Data map[string]string }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			createdSections = append(createdSections, env.Data["name"])
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"s_new","name":"` + env.Data["name"] + `"}}`))
		case r.Method == "POST" && r.URL.Path == "/tasks":
			if r.URL.Query().Get("opt_fields") != "gid" {
				t.Errorf("POST /tasks opt_fields = %q", r.URL.RawQuery)
			}
			var env struct{ Data map[string]any }
			_ = json.NewDecoder(r.Body).Decode(&env)
			mu.Lock()
			taskSeq++
			gid := fmt.Sprintf("nt%d", taskSeq)
			createdTasks = append(createdTasks, env.Data)
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{"gid":"` + gid + `"}}`))
		case r.Method == "POST" && strings.HasPrefix(r.URL.Path, "/sections/") && strings.HasSuffix(r.URL.Path, "/addTask"):
			var env struct{ Data map[string]string }
			_ = json.NewDecoder(r.Body).Decode(&env)
			secGID := strings.TrimSuffix(strings.TrimPrefix(r.URL.Path, "/sections/"), "/addTask")
			mu.Lock()
			addedToSec = append(addedToSec, secGID+":"+env.Data["task"])
			mu.Unlock()
			_, _ = w.Write([]byte(`{"data":{}}`))
		default:
			t.Errorf("unexpected %s %s", r.Method, r.URL.String())
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()
	call := func(m, p, b string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(m, p, strings.NewReader(b)))
		return rec
	}

	// 잘못된 경로·디렉터리·5MB 초과 검증
	if rec := call("POST", "/v1/projects/p1/import-csv", `{}`); rec.Code != 400 {
		t.Fatalf("empty path = %d", rec.Code)
	}
	dir := t.TempDir()
	if rec := call("POST", "/v1/projects/p1/import-csv", fmt.Sprintf(`{"path":%q}`, dir)); rec.Code != 400 {
		t.Fatalf("dir path = %d", rec.Code)
	}
	bigFile := filepath.Join(dir, "big.csv")
	if err := os.WriteFile(bigFile, make([]byte, maxCSVImportBytes+1), 0o600); err != nil {
		t.Fatal(err)
	}
	if rec := call("POST", "/v1/projects/p1/import-csv", fmt.Sprintf(`{"path":%q}`, bigFile)); rec.Code != 400 {
		t.Fatalf("oversize file = %d", rec.Code)
	}

	// UTF-8 BOM + 한글 헤더 + 빈 이름 행 + 잘못된 날짜 무시 + 기존/신규 섹션 매핑
	csvPath := filepath.Join(dir, "tasks.csv")
	csvContent := "\xEF\xBB\xBF제목,섹션,마감일,설명\n" +
		"첫 번째 작업,할 일,2026-12-01,메모1\n" +
		"   ,할 일,2026-12-02,빈 이름 행은 제외\n" +
		"두 번째 작업,진행 중,invalid-date,메모2\n"
	if err := os.WriteFile(csvPath, []byte(csvContent), 0o600); err != nil {
		t.Fatal(err)
	}

	_ = call("GET", "/v1/projects/p1", "")
	rec := call("POST", "/v1/projects/p1/import-csv", fmt.Sprintf(`{"path":%q}`, csvPath))
	if rec.Code != 200 {
		t.Fatalf("import csv = %d %s", rec.Code, rec.Body.String())
	}
	var out struct {
		Created int `json:"created"`
		Failed  int `json:"failed"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &out); err != nil {
		t.Fatal(err)
	}
	if out.Created != 2 || out.Failed != 0 {
		t.Fatalf("unexpected import result: %+v", out)
	}
	mu.Lock()
	if len(createdSections) != 1 || createdSections[0] != "진행 중" {
		t.Fatalf("createdSections = %+v", createdSections)
	}
	if len(createdTasks) != 2 {
		t.Fatalf("createdTasks len = %d: %+v", len(createdTasks), createdTasks)
	}
	byName := map[string]map[string]any{}
	for _, ct := range createdTasks {
		byName[ct["name"].(string)] = ct
	}
	t1, ok1 := byName["첫 번째 작업"]
	t2, ok2 := byName["두 번째 작업"]
	if !ok1 || !ok2 || t1["due_on"] != "2026-12-01" || t1["notes"] != "메모1" {
		t.Fatalf("createdTasks = %+v", createdTasks)
	}
	if _, hasDue := t2["due_on"]; hasDue {
		t.Fatalf("invalid due_on should be ignored: %+v", t2)
	}
	// 섹션이 있는 CSV 행은 addTask 재호출 대신 POST /tasks 의 memberships 로 한 번에 배치된다.
	if len(addedToSec) != 0 {
		t.Fatalf("expected 0 addTask calls (memberships used directly), got %+v", addedToSec)
	}
	checkMembership := func(task map[string]any, wantSec string) {
		ms, ok := task["memberships"].([]any)
		if !ok || len(ms) != 1 {
			t.Fatalf("expected memberships on task %+v", task)
		}
		m := ms[0].(map[string]any)
		if m["project"] != "p1" || m["section"] != wantSec {
			t.Fatalf("membership = %+v, want project=p1 section=%s", m, wantSec)
		}
	}
	checkMembership(t1, "s1")
	checkMembership(t2, "s_new")
	mu.Unlock()

	// 캐시 무효화 확인
	_ = call("GET", "/v1/projects/p1", "")
	if atomic.LoadInt32(&projHits) != 2 {
		t.Fatalf("expected project cache invalidation, projHits=%d", projHits)
	}
}

func TestTTLMapBoundsAndInlinePrune(t *testing.T) {
	c := newTTLMap[int](40*time.Millisecond, 3)
	c.Put("a", 1)
	c.Put("b", 2)
	c.Put("c", 3)
	c.Put("d", 4) // 상한 3 초과 → 가장 오래된 "a" 축출
	if _, ok := c.Peek("a"); ok {
		t.Fatal("oldest entry 'a' should have been evicted")
	}
	if v, ok := c.Peek("d"); !ok || v != 4 {
		t.Fatalf("expected 'd'=4, got %d %v", v, ok)
	}
	time.Sleep(55 * time.Millisecond)
	// 만료 후 Get/Put 시 백그라운드 고루틴 없이 인라인 정리
	c.Put("e", 5)
	c.mu.Lock()
	n := len(c.m)
	c.mu.Unlock()
	if n != 1 {
		t.Fatalf("expected expired entries pruned inline, len=%d", n)
	}
}

func TestPollSignaturesLightweightAndIndependent(t *testing.T) {
	var notifOptFields string
	var taskMetaCalls int32
	var inboxFail atomic.Bool
	var modVer atomic.Int32
	modVer.Store(1)
	var mu sync.Mutex

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/users/me":
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Me","workspaces":[{"gid":"w1","name":"W"}]}}`))
		case "/users/me/user_task_list":
			_, _ = w.Write([]byte(`{"data":{"gid":"L1"}}`))
		case "/users/me/notifications":
			mu.Lock()
			notifOptFields = r.URL.Query().Get("opt_fields")
			mu.Unlock()
			if inboxFail.Load() {
				w.WriteHeader(http.StatusInternalServerError)
				_, _ = w.Write([]byte(`{"errors":[{"message":"boom"}]}`))
				return
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"n1","is_read":false}]}`))
		case "/user_task_lists/L1/tasks":
			_, _ = w.Write([]byte(fmt.Sprintf(`{"data":[{"gid":"t1","modified_at":"m%d"}]}`, modVer.Load())))
		case "/tasks/t1":
			atomic.AddInt32(&taskMetaCalls, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"t1"}}`))
		default:
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	c := &sseClient{ch: make(chan []byte, 8)}
	s.hub.mu.Lock()
	s.hub.clients[c] = struct{}{}
	s.hub.mu.Unlock()
	defer func() {
		s.hub.mu.Lock()
		delete(s.hub.clients, c)
		s.hub.mu.Unlock()
	}()

	// 수신함이 계속 실패해도 my-tasks 기준선은 독립적으로 수립되어 변경을 감지해야 한다.
	inboxFail.Store(true)
	var st pollSigState
	s.pollSignatures(context.Background(), &st)
	if !st.haveMyTasks || st.haveInbox {
		t.Fatalf("unexpected sig state: %+v", st)
	}
	modVer.Store(2)
	s.pollSignatures(context.Background(), &st)
	select {
	case msg := <-c.ch:
		if !strings.Contains(string(msg), `"my-tasks"`) {
			t.Fatalf("expected my-tasks event, got %s", msg)
		}
	default:
		t.Fatal("expected my-tasks change event even when inbox failed")
	}

	// 수신함 정상 조회 시 경량 opt_fields 만 쓰고 개별 /tasks/{gid} 메타 조회는 하지 않는다.
	inboxFail.Store(false)
	s.pollSignatures(context.Background(), &st)
	mu.Lock()
	gotOpt := notifOptFields
	mu.Unlock()
	if gotOpt != "gid,is_read" {
		t.Fatalf("expected lightweight opt_fields gid,is_read, got %q", gotOpt)
	}
	if atomic.LoadInt32(&taskMetaCalls) != 0 {
		t.Fatalf("pollSignatures should not fetch per-task metadata, got %d calls", taskMetaCalls)
	}
}

func TestOpenRegularFileRejectsFIFOWithoutBlocking(t *testing.T) {
	fifo := filepath.Join(t.TempDir(), "pipe.fifo")
	if err := syscall.Mkfifo(fifo, 0o600); err != nil {
		t.Skipf("mkfifo unavailable: %v", err)
	}
	done := make(chan error, 1)
	go func() {
		f, _, err := openRegularFile(fifo, maxUploadBytes)
		if f != nil {
			f.Close()
		}
		done <- err
	}()
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("expected FIFO to be rejected as non-regular")
		}
	case <-time.After(time.Second):
		t.Fatal("openRegularFile blocked on FIFO")
	}
}

func TestAttachmentFileChunkedStreamingAndHeaderEncoding(t *testing.T) {
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"data":{"gid":"a_kr","name":"보고서\r\n\t최종.pdf","host":"asana","download_url":"https://app.asana.com/0/chunk","view_url":"https://app.asana.com/0/chunk"}}`))
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "")
	payload := strings.Repeat("chunked-data-", 100)
	s.imgClient = &http.Client{Transport: roundTripFunc(func(r *http.Request) (*http.Response, error) {
		h := make(http.Header)
		h.Set("Content-Type", "application/pdf")
		return &http.Response{
			StatusCode:    http.StatusOK,
			ContentLength: -1, // chunked / unknown length
			Header:        h,
			Body:          io.NopCloser(strings.NewReader(payload)),
		}, nil
	})}

	rec := httptest.NewRecorder()
	s.Handler().ServeHTTP(rec, httptest.NewRequest("GET", "/v1/attachments/a_kr/file", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("status=%d body=%s", rec.Code, rec.Body.String())
	}
	if rec.Body.String() != payload {
		t.Fatalf("chunked payload mismatch: len=%d want=%d", rec.Body.Len(), len(payload))
	}
	if rec.Header().Get("Content-Length") != "" {
		t.Fatalf("chunked response should stream without buffering Content-Length, got %q", rec.Header().Get("Content-Length"))
	}
	if got := rec.Header().Get("X-Attachment-Name"); got != "보고서최종.pdf" {
		t.Fatalf("X-Attachment-Name = %q, want control chars stripped", got)
	}
	cd := rec.Header().Get("Content-Disposition")
	if !strings.Contains(cd, "filename*=UTF-8''"+url.PathEscape("보고서최종.pdf")) {
		t.Fatalf("Content-Disposition missing RFC 5987 encoding: %q", cd)
	}
}

func TestCacheInvalidationRefinementsAndDefaultCustomType(t *testing.T) {
	var overviewHits, inboxHits, teamHits, sidebarHits, projectsHits, taskHits, customizeHits, myTasksHits, profileHits, jobPolls int32
	var failAddCF atomic.Bool

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == "GET" && r.URL.Path == "/users/me":
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Me","workspaces":[{"gid":"w1","name":"W"}]}}`))
		case r.Method == "GET" && r.URL.Path == "/users/me/user_task_list":
			_, _ = w.Write([]byte(`{"data":{"gid":"L1"}}`))
		case r.Method == "GET" && r.URL.Path == "/projects/L1/sections":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/user_task_lists/L1/tasks":
			atomic.AddInt32(&myTasksHits, 1)
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1":
			if strings.Contains(r.URL.Query().Get("opt_fields"), "project_brief") {
				atomic.AddInt32(&overviewHits, 1)
			}
			_, _ = w.Write([]byte(`{"data":{"gid":"p1","name":"P1"}}`))
		case r.Method == "GET" && r.URL.Path == "/status_updates":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1/sections":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/projects/p1/tasks":
			// 동률(각 1건): GID 오름차순으로 "ct_a" 가 항상 선택되어야 한다.
			_, _ = w.Write([]byte(`{"data":[{"gid":"t1","name":"A","custom_type":{"gid":"ct_b","name":"Beta"}},{"gid":"t2","name":"B","custom_type":{"gid":"ct_a","name":"Alpha"}}]}`))
		case r.Method == "GET" && r.URL.Path == "/users/me/notifications":
			atomic.AddInt32(&inboxHits, 1)
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/teams/tm1":
			atomic.AddInt32(&teamHits, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"tm1","name":"T"}}`))
		case r.Method == "GET" && (r.URL.Path == "/teams/tm1/users" || r.URL.Path == "/teams/tm1/projects"):
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/users/me/favorites":
			atomic.AddInt32(&sidebarHits, 1)
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/users/me/teams":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/portfolios":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/projects":
			atomic.AddInt32(&projectsHits, 1)
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/tasks/t1":
			atomic.AddInt32(&taskHits, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"t1","name":"A"}}`))
		case r.Method == "GET" && (r.URL.Path == "/tasks/t1/subtasks" || r.URL.Path == "/tasks/t1/stories" || r.URL.Path == "/attachments"):
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "PUT" && r.URL.Path == "/tasks/t1":
			_, _ = w.Write([]byte(`{"data":{"gid":"t1"}}`))
		case r.Method == "PUT" && r.URL.Path == "/stories/st1":
			_, _ = w.Write([]byte(`{"data":{"gid":"st1","text":"ok"}}`))
		case r.Method == "POST" && r.URL.Path == "/status_updates":
			_, _ = w.Write([]byte(`{"data":{"gid":"su1"}}`))
		case r.Method == "POST" && r.URL.Path == "/projects/p1/addMembers":
			_, _ = w.Write([]byte(`{"data":{"gid":"p1"}}`))
		case r.Method == "GET" && r.URL.Path == "/task_templates":
			atomic.AddInt32(&customizeHits, 1)
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "GET" && r.URL.Path == "/workspaces/w1/custom_fields":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "POST" && r.URL.Path == "/custom_fields":
			_, _ = w.Write([]byte(`{"data":{"gid":"cf_created"}}`))
		case r.Method == "POST" && r.URL.Path == "/projects/p1/addCustomFieldSetting":
			if failAddCF.Load() {
				w.WriteHeader(500)
				_, _ = w.Write([]byte(`{"errors":[{"message":"attach failed"}]}`))
				return
			}
			_, _ = w.Write([]byte(`{"data":{"gid":"cfs1"}}`))
		case r.Method == "GET" && r.URL.Path == "/users/u2":
			atomic.AddInt32(&profileHits, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"u2","name":"U2"}}`))
		case r.Method == "GET" && (r.URL.Path == "/users/u2/teams" || r.URL.Path == "/tasks"):
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.Method == "POST" && r.URL.Path == "/projects/p1/duplicate":
			// 이미 succeeded 로 돌아오면 /jobs 폴링을 생략해야 한다.
			_, _ = w.Write([]byte(`{"data":{"gid":"j_done","status":"succeeded","new_project":{"gid":"p_dup"}}}`))
		case r.Method == "GET" && r.URL.Path == "/jobs/j_done":
			atomic.AddInt32(&jobPolls, 1)
			_, _ = w.Write([]byte(`{"data":{"gid":"j_done","status":"succeeded","new_project":{"gid":"p_dup"}}}`))
		default:
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()
	call := func(m, p, b string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(m, p, strings.NewReader(b)))
		return rec
	}

	// 1. DefaultCustomType 동률 시 GID 오름차순("ct_a") 결정적 선택
	for i := 0; i < 10; i++ {
		rec := call("GET", "/v1/projects/p1?refresh=1", "")
		var pv ProjectView
		_ = json.Unmarshal(rec.Body.Bytes(), &pv)
		if pv.DefaultCustomType == nil || pv.DefaultCustomType.GID != "ct_a" {
			t.Fatalf("want deterministic ct_a, got %+v", pv.DefaultCustomType)
		}
	}

	// 2. 태스크 PATCH 시 projectOverview 는 불필요하게 무효화되지 않는다.
	_ = call("GET", "/v1/projects/p1/overview", "")
	_ = call("PATCH", "/v1/tasks/t1", `{"completed":true}`)
	_ = call("GET", "/v1/projects/p1/overview", "")
	if atomic.LoadInt32(&overviewHits) != 1 {
		t.Fatalf("task mutation should not invalidate projectOverview, hits=%d", overviewHits)
	}

	// 3. invalidateStory → inbox 무효화
	_ = call("GET", "/v1/inbox?workspace=w1", "")
	_ = call("PATCH", "/v1/stories/st1?task=t1", `{"liked":true}`)
	_ = call("GET", "/v1/inbox?workspace=w1", "")
	if atomic.LoadInt32(&inboxHits) != 2 {
		t.Fatalf("story patch should invalidate inbox, hits=%d", inboxHits)
	}

	// 4. handleProjectStatus → teamDetail 무효화
	_ = call("GET", "/v1/teams/tm1", "")
	_ = call("POST", "/v1/projects/p1/status", `{"status_type":"on_track","title":"Good"}`)
	_ = call("GET", "/v1/teams/tm1", "")
	if atomic.LoadInt32(&teamHits) != 2 {
		t.Fatalf("project status should invalidate teamDetail, hits=%d", teamHits)
	}

	// 5. handleProjectMember → sidebar & projects 무효화
	_ = call("GET", "/v1/sidebar?workspace=w1", "")
	_ = call("GET", "/v1/projects?workspace=w1", "")
	_ = call("POST", "/v1/projects/p1/members", `{"gid":"u2"}`)
	_ = call("GET", "/v1/sidebar?workspace=w1", "")
	_ = call("GET", "/v1/projects?workspace=w1", "")
	if atomic.LoadInt32(&sidebarHits) != 2 || atomic.LoadInt32(&projectsHits) != 2 {
		t.Fatalf("project member should invalidate sidebar/projects: %d/%d", sidebarHits, projectsHits)
	}

	// 6. handleProjectAddCustomField: POST /custom_fields 성공 후 addCustomFieldSetting 실패 시 projectCustomize 무효화, 성공 시 task 무효화
	_ = call("GET", "/v1/projects/p1/customize?workspace=w1", "")
	failAddCF.Store(true)
	if rec := call("POST", "/v1/projects/p1/custom-fields", `{"name":"Size","type":"number"}`); rec.Code != 500 {
		t.Fatalf("expected 500 on attach failure, got %d", rec.Code)
	}
	_ = call("GET", "/v1/projects/p1/customize?workspace=w1", "")
	if atomic.LoadInt32(&customizeHits) != 2 {
		t.Fatalf("created custom field must invalidate projectCustomize even if attach fails, hits=%d", customizeHits)
	}
	failAddCF.Store(false)
	tBefore := atomic.LoadInt32(&taskHits)
	_ = call("GET", "/v1/tasks/t1", "")
	_ = call("POST", "/v1/projects/p1/custom-fields", `{"custom_field_gid":"cf_created"}`)
	_ = call("GET", "/v1/tasks/t1", "")
	if atomic.LoadInt32(&taskHits) <= tBefore+1 {
		t.Fatalf("addCustomField should invalidate task cache, before=%d after=%d", tBefore, taskHits)
	}

	// 7. handleProjectJob duplicate: 이미 succeeded 면 폴링 생략 + myTasks/userProfile 무효화
	_ = call("GET", "/v1/my-tasks?workspace=w1", "")
	_ = call("GET", "/v1/users/u2?workspace=w1", "")
	rec := call("POST", "/v1/projects/p1/duplicate", `{"name":"Dup"}`)
	if rec.Code != 200 || !strings.Contains(rec.Body.String(), `"gid":"p_dup"`) {
		t.Fatalf("project duplicate: %d %s", rec.Code, rec.Body.String())
	}
	if atomic.LoadInt32(&jobPolls) != 0 {
		t.Fatalf("already-succeeded project duplicate should skip job polling, polls=%d", jobPolls)
	}
	_ = call("GET", "/v1/my-tasks?workspace=w1", "")
	_ = call("GET", "/v1/users/u2?workspace=w1", "")
	if atomic.LoadInt32(&myTasksHits) != 2 || atomic.LoadInt32(&profileHits) != 2 {
		t.Fatalf("project duplicate should invalidate myTasks/userProfile: %d/%d", myTasksHits, profileHits)
	}
}

func TestPartialFailureDoesNotPoisonCache(t *testing.T) {
	var favFail atomic.Bool
	var favHits int32
	var tasks500 atomic.Bool
	favFail.Store(true)
	tasks500.Store(true)

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/portfolios":
			_, _ = w.Write([]byte(`{"data":[{"gid":"pf1","name":"Owned"}]}`))
		case "/users/me/favorites":
			atomic.AddInt32(&favHits, 1)
			if favFail.Load() {
				w.WriteHeader(500)
				_, _ = w.Write([]byte(`{"errors":[{"message":"tmp"}]}`))
				return
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"pf2","name":"Fav"}]}`))
		case "/users/u2":
			_, _ = w.Write([]byte(`{"data":{"gid":"u2","name":"U2"}}`))
		case "/users/u2/teams":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case "/tasks":
			if tasks500.Load() {
				w.WriteHeader(500)
				_, _ = w.Write([]byte(`{"errors":[{"message":"upstream 500"}]}`))
				return
			}
			_, _ = w.Write([]byte(`{"data":[{"gid":"t1","name":"Work"}]}`))
		default:
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	h := s.Handler()

	// 1. favorites 가 500 이면 owned 를 반환하되 캐시하지 않으므로 다음 호출에서 즉시 재시도한다.
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/portfolios?workspace=w1", nil))
	if rec.Code != 200 || !strings.Contains(rec.Body.String(), "Owned") {
		t.Fatalf("first portfolios: %d %s", rec.Code, rec.Body.String())
	}
	favFail.Store(false)
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/portfolios?workspace=w1", nil))
	if rec.Code != 200 || !strings.Contains(rec.Body.String(), "Fav") || atomic.LoadInt32(&favHits) != 2 {
		t.Fatalf("partial portfolios must not be cached: code=%d body=%s favHits=%d", rec.Code, rec.Body.String(), favHits)
	}

	// 2. userProfile 에서 /tasks 가 500 이면 빈 배열로 삼키지 않고 500 오류를 반환한다.
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/users/u2?workspace=w1", nil))
	if rec.Code != 500 {
		t.Fatalf("userProfile 500 on tasks should not be swallowed, got %d %s", rec.Code, rec.Body.String())
	}
}

func TestParCtxReturnsRootCauseNotSiblingCanceled(t *testing.T) {
	// 1. 단위 수준: 뒷순서 fn 이 먼저 실패해 앞순서 fn 이 context.Canceled 로 중단돼도 원인 에러를 반환해야 한다.
	rootErr := errors.New("root cause failure")
	started := make(chan struct{})
	err := parCtx(context.Background(),
		func(ctx context.Context) error {
			close(started)
			<-ctx.Done()
			return fmt.Errorf("sibling aborted: %w", ctx.Err())
		},
		func(ctx context.Context) error {
			<-started
			return rootErr
		},
	)
	if !errors.Is(err, rootErr) {
		t.Fatalf("parCtx should return root cause error, got %v", err)
	}

	// 2. HTTP 종단간: /users/u2 가 응답 전에 /tasks 가 500 을 반환해 형제가 취소돼도 502(context canceled)가 아닌 500 을 반환해야 한다.
	userReqStarted := make(chan struct{}, 1)
	release := make(chan struct{})
	defer close(release)
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/users/u2":
			select {
			case userReqStarted <- struct{}{}:
			default:
			}
			select {
			case <-r.Context().Done():
			case <-release:
			}
		case "/users/u2/teams":
			select {
			case <-r.Context().Done():
			case <-release:
			}
		case "/tasks":
			<-userReqStarted
			w.WriteHeader(http.StatusInternalServerError)
			_, _ = w.Write([]byte(`{"errors":[{"message":"upstream 500"}]}`))
		default:
			w.WriteHeader(http.StatusNotFound)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	rec := httptest.NewRecorder()
	s.Handler().ServeHTTP(rec, httptest.NewRequest("GET", "/v1/users/u2?workspace=w1", nil))
	if rec.Code != http.StatusInternalServerError {
		t.Fatalf("expected 500 from /tasks root cause, got %d %s", rec.Code, rec.Body.String())
	}
	if !strings.Contains(rec.Body.String(), "upstream 500") {
		t.Fatalf("expected upstream 500 message, got %s", rec.Body.String())
	}
}

func TestSidebarTeamCapDoesNotSwallowRealError(t *testing.T) {
	makeProjects := func(n int) []aProject {
		out := make([]aProject, n)
		for i := range n {
			out[i] = aProject{GID: fmt.Sprintf("p%d", i), Name: fmt.Sprintf("Proj %d", i)}
		}
		return out
	}
	teams := []aRef{{GID: "tm1", Name: "Team 1"}, {GID: "tm2", Name: "Team 2"}}

	// 1. tm1 이 100개 상한에 도달해 teamCtx 를 취소한 직후, 이미 응답을 받은 tm2 가 실제 500 에러를 반환하면
	//    100개 결과는 유지하되 partial=true(캐시 생략)로 표시되어야 하며, 에러를 조용히 삼켜 캐시하면 안 된다.
	tm2Started := make(chan struct{})
	perTeam, partial, err := fetchSidebarTeamProjects(context.Background(), teams, func(ctx context.Context, gid string) ([]aProject, error) {
		if gid == "tm1" {
			<-tm2Started
			return makeProjects(100), nil
		}
		close(tm2Started)
		<-ctx.Done() // tm1 의 상한 도달로 cancelTeams() 가 호출된 직후 시점을 결정적으로 강제
		return nil, &asana.Error{Status: http.StatusInternalServerError, Message: "upstream 500"}
	})
	if err != nil {
		t.Fatalf("cap already reached: should return partial result instead of failing sidebar, got err=%v", err)
	}
	if !partial {
		t.Fatalf("real 500 error after cap must mark partial=true (skip cache), got partial=false")
	}
	if len(perTeam[0]) != 100 {
		t.Fatalf("expected 100 collected projects from tm1, got %d", len(perTeam[0]))
	}

	// 2. 상한 도달로 인해 tm2 가 실제로 context.Canceled 로 중단된 경우는 정상 조기 중단(partial=false, err=nil).
	tm2Started2 := make(chan struct{})
	_, partial2, err2 := fetchSidebarTeamProjects(context.Background(), teams, func(ctx context.Context, gid string) ([]aProject, error) {
		if gid == "tm1" {
			<-tm2Started2
			return makeProjects(100), nil
		}
		close(tm2Started2)
		<-ctx.Done()
		return nil, fmt.Errorf("asana: Get: %w", ctx.Err())
	})
	if err2 != nil || partial2 {
		t.Fatalf("expected clean early stop on sibling context.Canceled, got partial=%v err=%v", partial2, err2)
	}

	// 3. 상한 미달 상태에서 tm2 가 500 으로 먼저 실패해 tm1 이 context.Canceled 로 중단되면,
	//    tm1 의 context.Canceled 가 아니라 tm2 의 실제 500 에러를 반환해야 한다.
	tm1Started := make(chan struct{})
	_, _, err3 := fetchSidebarTeamProjects(context.Background(), teams, func(ctx context.Context, gid string) ([]aProject, error) {
		if gid == "tm1" {
			close(tm1Started)
			<-ctx.Done()
			return nil, fmt.Errorf("asana: Get: %w", ctx.Err())
		}
		<-tm1Started
		return nil, &asana.Error{Status: http.StatusInternalServerError, Message: "team2 500"}
	})
	var ae *asana.Error
	if !errors.As(err3, &ae) || ae.Status != http.StatusInternalServerError {
		t.Fatalf("expected real 500 error before cap, got %v", err3)
	}
}

func TestCountsUsesInlineImgRegexOnly(t *testing.T) {
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/batch" {
			// <a data-asana-gid="9001"> 는 링크 멘션이므로 첨부 9001 을 인라인 이미지로 오인하면 안 된다.
			_, _ = io.WriteString(w, `{"data":[
				{"status_code":200,"body":{"data":{"html_notes":"<body><a data-asana-gid=\"9001\">link</a><img data-asana-gid=\"9002\"/></body>"}}},
				{"status_code":200,"body":{"data":[]}},
				{"status_code":200,"body":{"data":[{"gid":"9001","name":"doc.pdf"},{"gid":"9002","name":"pic.png"}]}},
				{"status_code":200,"body":{"data":[]}}]}`)
			return
		}
		w.WriteHeader(404)
	}))
	defer up.Close()
	s := New(asana.NewWithBase("t", up.URL), "w1")
	rec := httptest.NewRecorder()
	s.Handler().ServeHTTP(rec, httptest.NewRequest("GET", "/v1/counts?gids=t1", nil))
	var got map[string]Counts
	_ = json.Unmarshal(rec.Body.Bytes(), &got)
	if got["t1"].Attachments != 1 {
		t.Fatalf("expected 1 non-inline attachment (9001), got %+v", got["t1"])
	}
}

func TestSetClientReloadsAndClearsCache(t *testing.T) {
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Reloaded","workspaces":[{"gid":"w1","name":"W"}]}}`))
	}))
	defer up.Close()

	s := New(nil, "")
	h := s.Handler()
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/me", nil))
	if rec.Code != http.StatusUnauthorized {
		t.Fatalf("want 401 before SetClient, got %d", rec.Code)
	}
	s.SetClient(asana.NewWithBase("tok", up.URL))
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest("GET", "/v1/me", nil))
	if rec.Code != http.StatusOK || !strings.Contains(rec.Body.String(), "Reloaded") {
		t.Fatalf("want 200 after SetClient, got %d %s", rec.Code, rec.Body.String())
	}
}

func TestGetSidebarEarlyStopAt100Projects(t *testing.T) {
	var teamCalls int32
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.URL.Path == "/users/me/favorites" || r.URL.Path == "/portfolios":
			_, _ = w.Write([]byte(`{"data":[]}`))
		case r.URL.Path == "/users/me/teams":
			var ts []string
			for i := 0; i < 20; i++ {
				ts = append(ts, fmt.Sprintf(`{"gid":"tm%d","name":"T%d"}`, i, i))
			}
			_, _ = w.Write([]byte(`{"data":[` + strings.Join(ts, ",") + `]}`))
		case strings.HasPrefix(r.URL.Path, "/teams/") && strings.HasSuffix(r.URL.Path, "/projects"):
			atomic.AddInt32(&teamCalls, 1)
			var ps []string
			for i := 0; i < 100; i++ {
				ps = append(ps, fmt.Sprintf(`{"gid":"p%d","name":"P%d"}`, i, i))
			}
			_, _ = w.Write([]byte(`{"data":[` + strings.Join(ps, ",") + `]}`))
		default:
			w.WriteHeader(404)
		}
	}))
	defer up.Close()

	s := New(asana.NewWithBase("t", up.URL), "w1")
	sb, err := s.getSidebar(context.Background(), "w1")
	if err != nil {
		t.Fatal(err)
	}
	if len(sb.Projects) != 100 {
		t.Fatalf("expected 100 projects, got %d", len(sb.Projects))
	}
	if calls := atomic.LoadInt32(&teamCalls); calls >= 20 {
		t.Fatalf("expected early stop before fetching all 20 teams, got %d calls", calls)
	}
}

func TestSetTokenEndpoint(t *testing.T) {
	xdg := t.TempDir()
	t.Setenv("XDG_CONFIG_HOME", xdg)
	t.Setenv("ASANA_TOKEN", "")

	const validTok = "1/valid-secret-token"
	const invalidTok = "1/invalid-secret-token"

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/users/me" {
			w.WriteHeader(http.StatusNotFound)
			return
		}
		if r.Header.Get("Authorization") != "Bearer "+validTok {
			w.WriteHeader(http.StatusUnauthorized)
			// 업스트림이 실수로 토큰 문자열을 오류 메시지에 되돌려도 응답에 노출되지 않아야 한다.
			_, _ = io.WriteString(w, `{"errors":[{"message":"not authorized for `+invalidTok+`"}]}`)
			return
		}
		_, _ = io.WriteString(w, `{"data":{"gid":"u1","name":"Alice","email":"a@example.com","workspaces":[{"gid":"w1","name":"WS1"}]}}`)
	}))
	defer up.Close()

	// 1. 무인증 서버에서 잘못된 입력·인증 실패·성공 흐름 검증
	s := New(nil, "")
	s.SetTokenBaseURL(up.URL)
	api := httptest.NewServer(s.Handler())
	defer api.Close()

	// 빈 토큰 / 공백 / 개행 / 제어문자 / 4KB 초과 본문 → 400
	for _, body := range []string{
		`{}`,
		`{"token":""}`,
		`{"token":"   "}`,
		`{"token":"1/abc\ndef"}`,
		`{"token":"1/abc\rdef"}`,
		`{"token":"1/abc\u0000def"}`,
		`{"token":"` + strings.Repeat("a", 5000) + `"}`,
		`not-json`,
	} {
		code, resp := doReq(t, "POST", api.URL+"/v1/auth/token", body)
		if code != http.StatusBadRequest {
			t.Fatalf("body len=%d: got %d (%s), want 400", len(body), code, resp)
		}
	}

	// 잘못된 토큰 → 401, 토큰 미노출, 파일 미생성, 여전히 미인증 상태
	code, resp := doReq(t, "POST", api.URL+"/v1/auth/token", `{"token":"`+invalidTok+`"}`)
	if code != http.StatusUnauthorized {
		t.Fatalf("invalid token: got %d (%s), want 401", code, resp)
	}
	if strings.Contains(resp, invalidTok) {
		t.Fatalf("token leaked in error response: %s", resp)
	}
	tokenFile := filepath.Join(xdg, "asana-desktop", "token")
	if _, err := os.Stat(tokenFile); !os.IsNotExist(err) {
		t.Fatalf("token file must not exist after failed auth: %v", err)
	}
	var health map[string]bool
	if getJSON(t, api.URL+"/health", &health) != http.StatusOK || health["authenticated"] {
		t.Fatalf("expected unauthenticated health, got %v", health)
	}

	// 유효한 토큰 → 200 + 파일 저장(0600) + 즉시 인증 활성화
	code, resp = doReq(t, "POST", api.URL+"/v1/auth/token", `{"token":"  `+validTok+`  "}`)
	if code != http.StatusOK {
		t.Fatalf("valid token: got %d (%s), want 200", code, resp)
	}
	var setRes struct {
		OK   bool `json:"ok"`
		User Ref  `json:"user"`
	}
	if err := json.Unmarshal([]byte(resp), &setRes); err != nil {
		t.Fatalf("decode response: %v (%s)", err, resp)
	}
	if !setRes.OK || setRes.User.GID != "u1" || setRes.User.Name != "Alice" {
		t.Fatalf("unexpected set token response: %+v", setRes)
	}
	st, err := os.Stat(tokenFile)
	if err != nil {
		t.Fatalf("token file not saved: %v", err)
	}
	if st.Mode().Perm() != 0o600 {
		t.Fatalf("token file perm = %04o, want 0600", st.Mode().Perm())
	}
	saved, err := os.ReadFile(tokenFile)
	if err != nil || string(saved) != validTok+"\n" {
		t.Fatalf("saved token = %q err=%v", string(saved), err)
	}

	// 이후 /health authenticated: true 및 /v1/me 200 성공
	health = nil
	if getJSON(t, api.URL+"/health", &health) != http.StatusOK || !health["ok"] || !health["authenticated"] {
		t.Fatalf("expected authenticated health, got %v", health)
	}
	var me Me
	if getJSON(t, api.URL+"/v1/me", &me) != http.StatusOK || me.GID != "u1" || me.Name != "Alice" {
		t.Fatalf("GET /v1/me after token set: %+v", me)
	}

	// 2. 데모 모드에서는 400 거부
	demoSrv := New(nil, "")
	demoSrv.SetDemoMode(true)
	demoSrv.SetTokenBaseURL(up.URL)
	demoAPI := httptest.NewServer(demoSrv.Handler())
	defer demoAPI.Close()

	code, resp = doReq(t, "POST", demoAPI.URL+"/v1/auth/token", `{"token":"`+validTok+`"}`)
	var eb errBody
	_ = json.Unmarshal([]byte(resp), &eb)
	if code != http.StatusBadRequest || eb.Error != "cannot set token in demo mode" || eb.Status != http.StatusBadRequest {
		t.Fatalf("demo mode: got %d %+v (%s)", code, eb, resp)
	}
}

func TestStoryReactionsCacheAndInvalidation(t *testing.T) {
	var hits atomic.Int32
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/reactions":
			n := hits.Add(1)
			if r.URL.Query().Get("target") != "st1" || r.URL.Query().Get("emoji_base") != "👍" {
				http.Error(w, "bad query", 400)
				return
			}
			if r.URL.Query().Get("opt_fields") == "" {
				http.Error(w, "missing opt_fields", 400)
				return
			}
			users := []map[string]any{
				{"gid": "rx1", "emoji": "👍", "user": map[string]any{"gid": "u1", "name": "Alice"}},
				{"gid": "rx2", "emoji": "👍", "user": map[string]any{"gid": "u2", "name": "Bob"}},
			}
			if n > 1 {
				users = users[:1]
			}
			_ = json.NewEncoder(w).Encode(map[string]any{"data": users})
		case r.Method == http.MethodPut && r.URL.Path == "/stories/st1":
			_ = json.NewEncoder(w).Encode(map[string]any{"data": map[string]any{"gid": "st1", "liked": false, "num_likes": 1}})
		default:
			http.Error(w, "not found", 404)
		}
	}))
	defer up.Close()

	srv := New(asana.NewWithBase("test-tok", up.URL), "ws1")
	api := httptest.NewServer(srv.Handler())
	defer api.Close()

	// emoji_base 누락 → 400
	var eb errBody
	if code := getJSON(t, api.URL+"/v1/stories/st1/reactions", &eb); code != http.StatusBadRequest {
		t.Fatalf("missing emoji_base: got %d", code)
	}

	// 첫 조회 → 2명, 두 번째 조회 → 캐시 히트(업스트림 1회)
	var res struct {
		Users []UserRef `json:"users"`
	}
	if code := getJSON(t, api.URL+"/v1/stories/st1/reactions?emoji_base="+url.QueryEscape("👍"), &res); code != http.StatusOK || len(res.Users) != 2 {
		t.Fatalf("first fetch: code=%d users=%+v", code, res.Users)
	}
	res.Users = nil
	if code := getJSON(t, api.URL+"/v1/stories/st1/reactions?emoji_base="+url.QueryEscape("👍"), &res); code != http.StatusOK || len(res.Users) != 2 {
		t.Fatalf("cached fetch: code=%d users=%+v", code, res.Users)
	}
	if hits.Load() != 1 {
		t.Fatalf("expected 1 upstream hit, got %d", hits.Load())
	}

	// liked 변경 시 👍 반응 캐시 무효화
	if code, body := doReq(t, http.MethodPatch, api.URL+"/v1/stories/st1?task=t1", `{"liked":false}`); code != http.StatusOK {
		t.Fatalf("patch story: %d %s", code, body)
	}
	res.Users = nil
	if code := getJSON(t, api.URL+"/v1/stories/st1/reactions?emoji_base="+url.QueryEscape("👍"), &res); code != http.StatusOK || len(res.Users) != 1 {
		t.Fatalf("after invalidation: code=%d users=%+v", code, res.Users)
	}
	if hits.Load() != 2 {
		t.Fatalf("expected 2 upstream hits after invalidation, got %d", hits.Load())
	}
}

func TestInboxReactionTargetEnrichmentAndCache(t *testing.T) {
	var taskStoriesHits atomic.Int32
	var singleStoryHits atomic.Int32
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/users/me/notifications":
			// 실계정 구조:
			// 1) story_reaction_added: 알림의 story.story.gid == story.gid(자기 자신). 실제 대상 댓글은 /tasks/t1/stories 의 rx1.story.gid.
			// 2) comment_liked: 같은 구조(알림의 story.story.gid == lk1, 실제 대상 댓글은 /tasks/t1/stories 의 lk1.story.gid).
			// 3) 삭제된 대상 댓글: /tasks/t2/stories 에 없고 GET /stories/rx_missing 도 404 → 음성 캐시로 재호출 방지.
			_ = json.NewEncoder(w).Encode(map[string]any{"data": []map[string]any{
				{
					"gid": "n1", "created_at": "2026-11-30T10:00:00Z", "is_read": false,
					"created_by":             map[string]any{"gid": "u2", "name": "Bob"},
					"story_resource_subtype": "story_reaction_added",
					"story": map[string]any{
						"gid": "rx1", "text": "", "html_text": "",
						"story": map[string]any{"gid": "rx1"},
					},
					"work_objects": []map[string]any{{"gid": "t1", "name": "Task 1", "resource_type": "task"}},
				},
				{
					"gid": "n2", "created_at": "2026-11-30T10:01:00Z", "is_read": false,
					"created_by":             map[string]any{"gid": "u3", "name": "Carol"},
					"story_resource_subtype": "comment_liked",
					"story": map[string]any{
						"gid": "lk1", "text": "Carol liked your comment", "html_text": "",
						"story": map[string]any{"gid": "lk1"},
					},
					"work_objects": []map[string]any{{"gid": "t1", "name": "Task 1", "resource_type": "task"}},
				},
				{
					"gid": "n3", "created_at": "2026-11-30T10:02:00Z", "is_read": false,
					"created_by":             map[string]any{"gid": "u2", "name": "Bob"},
					"story_resource_subtype": "story_reaction_added",
					"story": map[string]any{
						"gid": "rx_missing", "text": "", "html_text": "",
						"story": map[string]any{"gid": "rx_missing"},
					},
					"work_objects": []map[string]any{{"gid": "t2", "name": "Task 2", "resource_type": "task"}},
				},
			}})
		case r.Method == http.MethodGet && (r.URL.Path == "/tasks/t1" || r.URL.Path == "/tasks/t2"):
			gid := strings.TrimPrefix(r.URL.Path, "/tasks/")
			_ = json.NewEncoder(w).Encode(map[string]any{"data": map[string]any{"gid": gid, "name": "Task " + gid}})
		case r.Method == http.MethodGet && r.URL.Path == "/tasks/t1/stories":
			taskStoriesHits.Add(1)
			of := r.URL.Query().Get("opt_fields")
			if !strings.Contains(of, "story.gid") {
				http.Error(w, "missing story.gid opt_field", 400)
				return
			}
			_ = json.NewEncoder(w).Encode(map[string]any{"data": []map[string]any{
				{
					"gid": "cm_target1", "type": "comment", "resource_subtype": "comment_added",
					"text": "Quoted original comment", "num_likes": 2, "liked": true,
					"reaction_summary": []map[string]any{{"emoji_base": "👍", "count": 2, "reacted": true}},
				},
				{
					"gid": "cm_target2", "type": "comment", "resource_subtype": "comment_added",
					"text": "Liked comment body", "num_likes": 1, "liked": false,
				},
				{
					"gid": "rx1", "type": "system", "resource_subtype": "story_reaction_added",
					"story": map[string]any{"gid": "cm_target1"},
				},
				{
					"gid": "lk1", "type": "system", "resource_subtype": "comment_liked",
					"text": "Carol liked your comment",
					"story": map[string]any{"gid": "cm_target2"},
				},
			}})
		case r.Method == http.MethodGet && r.URL.Path == "/tasks/t2/stories":
			_ = json.NewEncoder(w).Encode(map[string]any{"data": []any{}})
		case r.Method == http.MethodGet && r.URL.Path == "/stories/rx_missing":
			singleStoryHits.Add(1)
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, http.StatusNotFound)
		case r.Method == http.MethodGet && r.URL.Path == "/stories/rx1":
			singleStoryHits.Add(1)
			_ = json.NewEncoder(w).Encode(map[string]any{"data": map[string]any{
				"gid": "rx1", "resource_subtype": "story_reaction_added", "text": "",
				"story": map[string]any{"gid": "cm_target1"},
			}})
		default:
			http.Error(w, "not found", 404)
		}
	}))
	defer up.Close()

	srv := New(asana.NewWithBase("test-tok", up.URL), "ws1")
	api := httptest.NewServer(srv.Handler())
	defer api.Close()

	var res struct {
		Notifications []Notification `json:"notifications"`
	}
	if code := getJSON(t, api.URL+"/v1/inbox?workspace=ws1", &res); code != http.StatusOK || len(res.Notifications) != 3 {
		t.Fatalf("first inbox: code=%d notifs=%+v", code, res.Notifications)
	}
	// 1. story_reaction_added: task stories 에서 대상 댓글(cm_target1) 해결, story_target_gid 도 올바른 대상 gid 로 덮어써짐
	n1 := res.Notifications[0]
	if n1.StoryTargetGID == nil || *n1.StoryTargetGID != "cm_target1" || n1.StoryTargetText != "Quoted original comment" || n1.StoryNumLikes != 2 || !n1.StoryLiked {
		t.Fatalf("n1 reaction target mismatch: %+v", n1)
	}
	// 2. comment_liked: 같은 경로로 cm_target2 해결
	n2 := res.Notifications[1]
	if n2.StoryTargetGID == nil || *n2.StoryTargetGID != "cm_target2" || n2.StoryTargetText != "Liked comment body" {
		t.Fatalf("n2 comment_liked target mismatch: %+v", n2)
	}
	// 3. t1 은 /tasks/t1/stories 1회로 해결되어 /stories/rx1 단건 호출 0회, rx_missing 은 1회 조회 후 음성 캐시
	if taskStoriesHits.Load() != 1 {
		t.Fatalf("expected 1 /tasks/t1/stories hit, got %d", taskStoriesHits.Load())
	}
	if singleStoryHits.Load() != 1 {
		t.Fatalf("expected 1 single-story hit (rx_missing only), got %d", singleStoryHits.Load())
	}
	// 4. 두 번째 inbox?refresh=1 에서도 rx_missing 은 음성 캐시 적중으로 재호출하지 않는다
	res.Notifications = nil
	if code := getJSON(t, api.URL+"/v1/inbox?workspace=ws1&refresh=1", &res); code != http.StatusOK || len(res.Notifications) != 3 {
		t.Fatalf("second inbox: code=%d", code)
	}
	if singleStoryHits.Load() != 1 {
		t.Fatalf("negative cache should prevent repeat /stories/rx_missing call, got %d hits", singleStoryHits.Load())
	}
}

func TestInboxThreadEnrichmentWithoutCommentGID(t *testing.T) {
	var storiesHits atomic.Int32
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/users/me/notifications":
			// 실계정 Notification API 처럼 comment_gid 는 null, anchor_gid 만 존재.
			_ = json.NewEncoder(w).Encode(map[string]any{"data": []map[string]any{
				{
					"gid": "n_reply", "created_at": "2026-11-30T10:05:00Z", "is_read": false,
					"created_by":             map[string]any{"gid": "u2", "name": "Bob"},
					"story_resource_subtype": "comment_added",
					"story":                  map[string]any{"gid": "s_reply", "anchor_gid": "cm_parent", "text": "Latest reply"},
					"work_objects":           []map[string]any{{"gid": "t1", "name": "Task 1", "resource_type": "task"}},
				},
				{
					"gid": "n_parent", "created_at": "2026-11-30T09:00:00Z", "is_read": true,
					"created_by":             map[string]any{"gid": "u1", "name": "Alice"},
					"story_resource_subtype": "comment_added",
					"story":                  map[string]any{"gid": "s_parent", "anchor_gid": "t1", "text": "Parent comment"},
					"work_objects":           []map[string]any{{"gid": "t1", "name": "Task 1", "resource_type": "task"}},
				},
			}})
		case r.Method == http.MethodGet && r.URL.Path == "/tasks/t1":
			_ = json.NewEncoder(w).Encode(map[string]any{"data": map[string]any{"gid": "t1", "name": "Task 1"}})
		case r.Method == http.MethodGet && r.URL.Path == "/tasks/t1/stories":
			storiesHits.Add(1)
			_ = json.NewEncoder(w).Encode(map[string]any{"data": []map[string]any{
				{
					"gid": "s_parent", "type": "comment", "created_at": "2026-11-30T09:00:00Z",
					"created_by": map[string]any{"gid": "u1", "name": "Alice"},
					"text": "Parent comment", "comment_gid": "cm_parent", "anchor_gid": "t1",
				},
				{
					"gid": "s_reply", "type": "comment", "created_at": "2026-11-30T10:05:00Z",
					"created_by": map[string]any{"gid": "u2", "name": "Bob"},
					"text": "Latest reply", "comment_gid": "cm_reply", "anchor_gid": "cm_parent",
				},
			}})
		default:
			http.Error(w, "not found", 404)
		}
	}))
	defer up.Close()

	srv := New(asana.NewWithBase("test-tok", up.URL), "ws1")
	api := httptest.NewServer(srv.Handler())
	defer api.Close()

	var res struct {
		Notifications []Notification `json:"notifications"`
	}
	if code := getJSON(t, api.URL+"/v1/inbox?workspace=ws1", &res); code != http.StatusOK || len(res.Notifications) != 2 {
		t.Fatalf("inbox: code=%d len=%d", code, len(res.Notifications))
	}
	reply := res.Notifications[0]
	parent := res.Notifications[1]
	if parent.StoryCommentGID == nil || *parent.StoryCommentGID != "cm_parent" {
		t.Fatalf("parent story_comment_gid should be backfilled to cm_parent, got %+v", parent.StoryCommentGID)
	}
	if reply.ThreadParent == nil || reply.ThreadParent.Text != "Parent comment" || reply.ThreadParent.GID != "s_parent" {
		t.Fatalf("reply thread_parent mismatch: %+v", reply.ThreadParent)
	}
	if storiesHits.Load() != 1 {
		t.Fatalf("expected 1 stories fetch, got %d", storiesHits.Load())
	}
}

func TestTaskLikesCacheAndInvalidation(t *testing.T) {
	var hits atomic.Int32
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/tasks/t1":
			of := r.URL.Query().Get("opt_fields")
			if strings.Contains(of, "likes.user.gid") && strings.Contains(of, "likes.user.name") {
				n := hits.Add(1)
				likes := []map[string]any{
					{"gid": "lk1", "user": map[string]any{"gid": "u1", "name": "Alice"}},
					{"gid": "lk2", "user": map[string]any{"gid": "u2", "name": "Bob"}},
				}
				if n > 1 {
					likes = likes[:1]
				}
				_ = json.NewEncoder(w).Encode(map[string]any{"data": map[string]any{"gid": "t1", "likes": likes}})
				return
			}
			_ = json.NewEncoder(w).Encode(map[string]any{"data": map[string]any{"gid": "t1", "name": "Task"}})
		case r.Method == http.MethodGet && (r.URL.Path == "/tasks/t1/subtasks" || r.URL.Path == "/tasks/t1/stories" || r.URL.Path == "/attachments" || r.URL.Path == "/tasks/t1/dependencies" || r.URL.Path == "/tasks/t1/dependents"):
			_ = json.NewEncoder(w).Encode(map[string]any{"data": []any{}})
		case r.Method == http.MethodPut && r.URL.Path == "/tasks/t1":
			_ = json.NewEncoder(w).Encode(map[string]any{"data": map[string]any{"gid": "t1"}})
		default:
			http.Error(w, "not found", 404)
		}
	}))
	defer up.Close()

	srv := New(asana.NewWithBase("test-tok", up.URL), "ws1")
	api := httptest.NewServer(srv.Handler())
	defer api.Close()

	var res struct {
		Users []UserRef `json:"users"`
	}
	if code := getJSON(t, api.URL+"/v1/tasks/t1/likes", &res); code != http.StatusOK || len(res.Users) != 2 {
		t.Fatalf("first fetch: code=%d users=%+v", code, res.Users)
	}
	res.Users = nil
	if code := getJSON(t, api.URL+"/v1/tasks/t1/likes", &res); code != http.StatusOK || len(res.Users) != 2 {
		t.Fatalf("cached fetch: code=%d users=%+v", code, res.Users)
	}
	if hits.Load() != 1 {
		t.Fatalf("expected 1 upstream hit, got %d", hits.Load())
	}

	// liked 변경 시 taskLikes 캐시 무효화
	if code, body := doReq(t, http.MethodPatch, api.URL+"/v1/tasks/t1", `{"liked":false}`); code != http.StatusOK {
		t.Fatalf("patch task: %d %s", code, body)
	}
	res.Users = nil
	if code := getJSON(t, api.URL+"/v1/tasks/t1/likes", &res); code != http.StatusOK || len(res.Users) != 1 {
		t.Fatalf("after invalidation: code=%d users=%+v", code, res.Users)
	}
	if hits.Load() != 2 {
		t.Fatalf("expected 2 upstream hits after invalidation, got %d", hits.Load())
	}
}

func TestImageCacheKeyIgnoresEphemeralSignature(t *testing.T) {
	png := []byte{0x89, 'P', 'N', 'G', '\r', '\n', 0x1a, '\n', 0, 0, 0, 0}
	var hits atomic.Int32
	srv := New(asana.NewWithBase("tok", "http://127.0.0.1:1"), "ws1")
	srv.imgClient = &http.Client{Transport: roundTripFunc(func(r *http.Request) (*http.Response, error) {
		hits.Add(1)
		// 업스트림 요청에는 원본 서명 쿼리가 그대로 전달되어야 한다
		if r.URL.Host == "asanausercontent.com" && (r.URL.Query().Get("e") == "" || r.URL.Query().Get("t") == "") {
			t.Errorf("upstream fetch lost signature params: %s", r.URL.String())
		}
		return &http.Response{
			StatusCode: 200,
			Header:     http.Header{"Content-Type": {"application/octet-stream"}},
			Body:       io.NopCloser(strings.NewReader(string(png))),
		}, nil
	})}
	api := httptest.NewServer(srv.Handler())
	defer api.Close()

	// 1. e/t 서명 쿼리만 달라진 동일 Asana CDN 아바타 URL 은 캐시 히트(업스트림 1회)
	u1 := "https://asanausercontent.com/us1/1/profile_photos/2/abc_60x60.png?e=1700000100&v=0&t=AAA"
	u2 := "https://asanausercontent.com/us1/1/profile_photos/2/abc_60x60.png?e=1700000999&v=0&t=BBB"
	for _, raw := range []string{u1, u2} {
		resp, err := http.Get(api.URL + "/v1/image?url=" + url.QueryEscape(raw))
		if err != nil {
			t.Fatal(err)
		}
		_ = resp.Body.Close()
		if resp.StatusCode != 200 {
			t.Fatalf("status=%d for %s", resp.StatusCode, raw)
		}
	}
	if hits.Load() != 1 {
		t.Fatalf("expected 1 upstream hit for re-signed avatar, got %d", hits.Load())
	}

	// 2. asset_id 처럼 식별 쿼리가 다르면 별도로 캐시한다
	a1 := "https://app.asana.com/app/asana/-/get_asset?asset_id=1"
	a2 := "https://app.asana.com/app/asana/-/get_asset?asset_id=2"
	for _, raw := range []string{a1, a2} {
		resp, err := http.Get(api.URL + "/v1/image?url=" + url.QueryEscape(raw))
		if err != nil {
			t.Fatal(err)
		}
		_ = resp.Body.Close()
		if resp.StatusCode != 200 {
			t.Fatalf("status=%d for %s", resp.StatusCode, raw)
		}
	}
	if hits.Load() != 3 {
		t.Fatalf("expected 3 total upstream hits (distinct asset_id), got %d", hits.Load())
	}
}

func TestInboxPaginationThreadReactionAndParentMeta(t *testing.T) {
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == http.MethodGet && r.URL.Path == "/users/me/notifications":
			off := r.URL.Query().Get("offset")
			if off == "" {
				_ = json.NewEncoder(w).Encode(map[string]any{
					"data": []map[string]any{
						{
							"gid": "n_rx_reply", "created_at": "2026-12-02T07:28:00Z", "is_read": true,
							"created_by":             map[string]any{"gid": "u2", "name": "Aiden"},
							"story_resource_subtype": "story_reaction_added",
							"story":                  map[string]any{"gid": "st_rx", "story": map[string]any{"gid": "st_rx"}},
							"work_objects":           []map[string]any{{"gid": "t_sub", "name": "토큰관리", "resource_type": "task"}},
						},
						{
							"gid": "n_root", "created_at": "2026-12-02T06:08:00Z", "is_read": true,
							"created_by":             map[string]any{"gid": "u2", "name": "Aiden"},
							"story_resource_subtype": "comment_added",
							"story":                  map[string]any{"gid": "st_root", "anchor_gid": "t_sub", "is_edited": true, "text": "Root comment"},
							"work_objects":           []map[string]any{{"gid": "t_sub", "name": "토큰관리", "resource_type": "task"}},
						},
					},
					"next_page": map[string]any{"offset": "page2"},
				})
				return
			}
			if off == "page2" {
				_ = json.NewEncoder(w).Encode(map[string]any{
					"data": []map[string]any{
						{
							"gid": "n_old", "created_at": "2026-11-20T01:00:00Z", "is_read": true,
							"created_by":             map[string]any{"gid": "u3", "name": "David"},
							"story_resource_subtype": "marked_complete",
							"story":                  map[string]any{"gid": "st_old", "text": "David completed this task"},
							"work_objects":           []map[string]any{{"gid": "t_sub", "name": "토큰관리", "resource_type": "task"}},
						},
					},
					"next_page": nil,
				})
				return
			}
			http.Error(w, "unexpected offset", 400)
		case r.Method == http.MethodGet && r.URL.Path == "/tasks/t_sub":
			// 서브태스크: 직접 프로젝트가 없고 부모 작업에만 프로젝트가 있는 경우
			_ = json.NewEncoder(w).Encode(map[string]any{"data": map[string]any{
				"gid": "t_sub", "name": "토큰관리", "completed": false, "resource_subtype": "default_task",
				"parent": map[string]any{
					"gid": "t_parent", "name": "클라라 서버와의 자연스러운 통합", "completed": false, "resource_subtype": "default_task",
					"projects": []map[string]any{{"gid": "p1", "name": "APM 독립 프로젝트", "color": "dark-blue"}},
				},
			}})
		case r.Method == http.MethodGet && r.URL.Path == "/tasks/t_sub/stories":
			_ = json.NewEncoder(w).Encode(map[string]any{"data": []map[string]any{
				{
					"gid": "st_root", "type": "comment", "resource_subtype": "comment_added",
					"created_at": "2026-12-02T06:08:00Z", "created_by": map[string]any{"gid": "u2", "name": "Aiden"},
					"text": "Root comment", "comment_gid": "cm_root", "anchor_gid": "t_sub",
				},
				{
					"gid": "st_my_reply", "type": "comment", "resource_subtype": "comment_added",
					"created_at": "2026-12-02T07:00:00Z", "created_by": map[string]any{"gid": "u1", "name": "Sam"},
					"text": "My reply in thread", "comment_gid": "cm_reply", "anchor_gid": "cm_root",
					"num_likes": 1, "liked": false,
				},
				{
					"gid": "st_rx", "type": "system", "resource_subtype": "story_reaction_added",
					"story": map[string]any{"gid": "st_my_reply"},
				},
			}})
		default:
			http.Error(w, "not found", 404)
		}
	}))
	defer up.Close()

	srv := New(asana.NewWithBase("test-tok", up.URL), "ws1")
	api := httptest.NewServer(srv.Handler())
	defer api.Close()

	var p1 InboxPage
	if code := getJSON(t, api.URL+"/v1/inbox?workspace=ws1", &p1); code != http.StatusOK {
		t.Fatalf("page1 status=%d", code)
	}
	if len(p1.Notifications) != 2 || p1.NextOffset == nil || *p1.NextOffset != "page2" {
		t.Fatalf("page1 mismatch: len=%d next=%v", len(p1.Notifications), p1.NextOffset)
	}
	rx := p1.Notifications[0]
	if rx.StoryTargetAnchorGID == nil || *rx.StoryTargetAnchorGID != "cm_root" {
		t.Fatalf("expected reaction target anchor cm_root, got %+v", rx.StoryTargetAnchorGID)
	}
	if rx.ThreadParent == nil || rx.ThreadParent.GID != "st_root" || rx.ThreadParent.Text != "Root comment" {
		t.Fatalf("expected reaction thread_parent st_root, got %+v", rx.ThreadParent)
	}
	if rx.ParentTask == nil || rx.ParentTask.GID != "t_parent" || rx.ParentTask.Name != "클라라 서버와의 자연스러운 통합" {
		t.Fatalf("expected parent_task t_parent, got %+v", rx.ParentTask)
	}
	if rx.Project == nil || rx.Project.Name != "APM 독립 프로젝트" {
		t.Fatalf("expected inherited project from parent, got %+v", rx.Project)
	}
	if !p1.Notifications[1].StoryIsEdited {
		t.Fatalf("expected story_is_edited=true on root comment")
	}

	var p2 InboxPage
	if code := getJSON(t, api.URL+"/v1/inbox?workspace=ws1&offset=page2", &p2); code != http.StatusOK {
		t.Fatalf("page2 status=%d", code)
	}
	if len(p2.Notifications) != 1 || p2.Notifications[0].GID != "n_old" || p2.NextOffset != nil {
		t.Fatalf("page2 mismatch: %+v", p2)
	}
}

func TestInboxExpiredOffsetInvalidatesCache(t *testing.T) {
	var page1Calls atomic.Int32
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/users/me/notifications" {
			http.NotFound(w, r)
			return
		}
		off := r.URL.Query().Get("offset")
		if off == "" {
			n := page1Calls.Add(1)
			next := "cursor_old"
			if n >= 2 {
				next = "cursor_fresh"
			}
			_ = json.NewEncoder(w).Encode(map[string]any{
				"data": []map[string]any{
					{"gid": "n1", "created_at": "2026-12-07T01:00:00Z", "is_read": false},
				},
				"next_page": map[string]any{"offset": next},
			})
			return
		}
		if off == "cursor_old" {
			w.WriteHeader(http.StatusBadRequest)
			_ = json.NewEncoder(w).Encode(map[string]any{
				"errors": []map[string]any{{"message": "offset: Your pagination token has expired."}},
			})
			return
		}
		if off == "cursor_fresh" {
			_ = json.NewEncoder(w).Encode(map[string]any{
				"data": []map[string]any{
					{"gid": "n2", "created_at": "2026-12-06T01:00:00Z", "is_read": true},
				},
				"next_page": nil,
			})
			return
		}
		http.Error(w, "unexpected offset", http.StatusBadRequest)
	}))
	defer up.Close()

	srv := New(asana.NewWithBase("test-tok", up.URL), "ws1")
	api := httptest.NewServer(srv.Handler())
	defer api.Close()

	var p1 InboxPage
	if code := getJSON(t, api.URL+"/v1/inbox?workspace=ws1", &p1); code != http.StatusOK {
		t.Fatalf("first page1 status=%d", code)
	}
	if p1.NextOffset == nil || *p1.NextOffset != "cursor_old" {
		t.Fatalf("expected cursor_old, got %v", p1.NextOffset)
	}

	var errResp map[string]any
	if code := getJSON(t, api.URL+"/v1/inbox?workspace=ws1&offset=cursor_old", &errResp); code != http.StatusBadRequest {
		t.Fatalf("expired offset status=%d, want 400", code)
	}

	// 만료 응답으로 수신함 캐시가 무효화되어 refresh=1 없이도 새 커서를 받아온다.
	var refreshed InboxPage
	if code := getJSON(t, api.URL+"/v1/inbox?workspace=ws1", &refreshed); code != http.StatusOK {
		t.Fatalf("refreshed page1 status=%d", code)
	}
	if refreshed.NextOffset == nil || *refreshed.NextOffset != "cursor_fresh" {
		t.Fatalf("expected cursor_fresh after cache invalidation, got %v", refreshed.NextOffset)
	}
	if page1Calls.Load() != 2 {
		t.Fatalf("expected 2 upstream page1 calls, got %d", page1Calls.Load())
	}
}

func TestCommentReplyBackfillsMissingOrTaskAnchorGID(t *testing.T) {
	var respAnchor any
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method == http.MethodPost && r.URL.Path == "/tasks/t1/stories" {
			dataObj := map[string]any{
				"gid":              "st_reply",
				"type":             "comment",
				"resource_subtype": "comment_added",
				"text":             "reply",
				"comment_gid":      "cm_reply",
				"created_at":       "2026-12-02T08:00:00Z",
			}
			if respAnchor != nil {
				dataObj["anchor_gid"] = respAnchor
			}
			_ = json.NewEncoder(w).Encode(map[string]any{"data": dataObj})
			return
		}
		http.Error(w, "not found", 404)
	}))
	defer up.Close()

	srv := New(asana.NewWithBase("test-tok", up.URL), "ws1")
	api := httptest.NewServer(srv.Handler())
	defer api.Close()

	cases := []struct {
		name       string
		respAnchor any
		wantAnchor string
	}{
		{name: "null anchor_gid", respAnchor: nil, wantAnchor: "cm_parent"},
		{name: "empty anchor_gid", respAnchor: "", wantAnchor: "cm_parent"},
		{name: "task gid anchor_gid", respAnchor: "t1", wantAnchor: "cm_parent"},
		{name: "normalized root anchor_gid preserved", respAnchor: "cm_root", wantAnchor: "cm_root"},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			respAnchor = tc.respAnchor
			code, b := doReq(t, http.MethodPost, api.URL+"/v1/tasks/t1/comments", `{"text":"reply","parent_comment":"cm_parent"}`)
			if code != http.StatusOK {
				t.Fatalf("status=%d body=%s", code, b)
			}
			var st Story
			if err := json.Unmarshal([]byte(b), &st); err != nil {
				t.Fatalf("unmarshal: %v", err)
			}
			if st.AnchorGID == nil || *st.AnchorGID != tc.wantAnchor {
				t.Fatalf("anchor_gid = %v, want %q", st.AnchorGID, tc.wantAnchor)
			}
		})
	}
}








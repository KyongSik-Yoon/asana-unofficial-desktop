// Package demo is an in-memory stand-in for the Asana REST API with a small fictional
// workspace ("Acme Inc."). `asanad demo` points the daemon at it so the app can be tried —
// and screenshots taken — without an Asana account or token. Nothing leaves the machine;
// writes (complete, edit, comment, create) only change the in-memory data.
package demo

import (
	"encoding/json"
	"io"
	"log"
	"net/http"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

type obj = map[string]any

// Server holds the fictional workspace.
type Server struct {
	mu      sync.Mutex
	today   time.Time
	users   map[string]obj
	tasks   map[string]obj
	order   []string // task gids in creation order
	stories map[string][]obj
	notifs  []obj
	nextID  int
}

const me = "u1"

func ref(gid, name string) obj { return obj{"gid": gid, "name": name} }

// New builds the demo data with dates relative to now.
func New() *Server {
	s := &Server{today: time.Now(), users: map[string]obj{}, tasks: map[string]obj{}, stories: map[string][]obj{}, nextID: 9000}
	for _, u := range [][2]string{{"u1", "Alex Morgan"}, {"u2", "Jordan Lee"}, {"u3", "Priya Patel"}, {"u4", "Chen Wei"}, {"u5", "Maria Garcia"}} {
		s.users[u[0]] = obj{"gid": u[0], "name": u[1], "email": strings.ToLower(strings.Fields(u[1])[0]) + "@example.com", "photo": nil}
	}
	type t struct {
		gid, name, proj, sec, mySec, who string
		due, start                       int // days from today; 999 = none
		done                             bool
		subtype                          string
		likes, subs                      int
	}
	const none = 999
	for _, x := range []t{
		{"t1", "Review pricing page design", "p1", "ps2", "s2", me, 0, -3, false, "", 2, 3},
		{"t2", "Write release notes for v2.4", "p2", "qs2", "s2", me, 1, none, false, "", 0, 0},
		{"t3", "Prepare launch checklist", "p1", "ps1", "s2", me, 2, none, false, "", 1, 4},
		{"t4", "Fix login redirect on Android", "p2", "qs2", "s1", me, -1, none, false, "", 0, 0},
		{"t5", "Draft Q4 campaign brief", "p3", "rs1", "s3", me, 6, 2, false, "", 0, 2},
		{"t6", "1:1 agenda with Jordan", "", "", "s3", me, 7, none, false, "", 0, 0},
		{"t7", "Update onboarding emails", "p3", "rs1", "s4", me, 14, 10, false, "", 0, 0},
		{"t8", "Approve final logo variations", "p1", "ps3", "s1", me, 3, none, false, "approval", 0, 0},
		{"t9", "Public beta launch", "p2", "qs3", "s4", me, 20, none, false, "milestone", 3, 0},
		{"t10", "Collect customer interview notes", "p3", "rs3", "s4", me, -2, none, true, "", 0, 0},
		{"t11", "Audit page speed", "p1", "ps1", "s3", me, 5, 1, false, "", 0, 0},
		{"t12", "Migrate blog to the new CMS", "p1", "ps2", "", "u2", 4, 0, false, "", 0, 2},
		{"t13", "Accessibility pass on checkout", "p1", "ps1", "", "u3", 9, 6, false, "", 1, 0},
		{"t14", "Set up analytics events", "p1", "ps4", "", "u4", -4, none, true, "", 0, 0},
	} {
		task := obj{
			"gid": x.gid, "name": x.name, "completed": x.done, "resource_subtype": "default_task",
			"assignee": s.users[x.who], "num_likes": x.likes, "liked": false, "num_subtasks": x.subs,
			"created_at": s.ts(-10), "modified_at": s.ts(0), "created_by": s.users["u2"],
			"followers": []obj{s.users[x.who]}, "permalink_url": "https://app.asana.com/0/0/" + x.gid,
			"notes": "", "html_notes": "<body></body>", "tags": []obj{}, "custom_fields": []obj{}, "dependencies": []obj{},
		}
		if x.subtype != "" {
			task["resource_subtype"] = x.subtype
		}
		if x.subtype == "approval" {
			task["approval_status"] = "pending"
		}
		if x.due != none {
			task["due_on"] = s.day(x.due)
		}
		if x.start != none {
			task["start_on"] = s.day(x.start)
		}
		if x.done {
			task["completed_at"] = s.ts(x.due)
		}
		if x.mySec != "" {
			task["assignee_section"] = ref(x.mySec, "")
		}
		task["projects"], task["memberships"] = []obj{}, []obj{}
		if x.proj != "" {
			p := projects[x.proj]
			task["projects"] = []obj{{"gid": x.proj, "name": p.name, "color": p.color, "icon": p.icon}}
			task["memberships"] = []obj{{"project": ref(x.proj, p.name), "section": ref(x.sec, sectionName(x.proj, x.sec))}}
		}
		s.tasks[x.gid] = task
		s.order = append(s.order, x.gid)
	}
	t1 := s.tasks["t1"]
	t1["html_notes"] = `<body><h2>Goals</h2><ul><li>Make the <strong>value proposition</strong> obvious above the fold</li><li>Match the new brand palette</li><li>Keep the plan comparison to <em>three</em> columns</li></ul>Check the <a href="https://example.com/design">design file</a> before leaving comments.</body>`
	t1["notes"] = "Goals\nMake the value proposition obvious above the fold\nMatch the new brand palette\nKeep the plan comparison to three columns\nCheck the design file before leaving comments."
	t1["followers"] = []obj{s.users["u1"], s.users["u2"], s.users["u3"]}
	t1["custom_fields"] = []obj{{"gid": "cf1", "name": "Priority", "type": "enum", "display_value": "High", "enum_value": obj{"color": "red"}}}
	t1["tags"] = []obj{{"gid": "tg1", "name": "design", "color": "light-purple"}}
	for i, n := range []string{"Compare with competitor pages", "Check mobile breakpoints", "Sign off with marketing"} {
		g := "t1s" + string(rune('1'+i))
		s.tasks[g] = obj{"gid": g, "name": n, "completed": i == 0, "parent": ref("t1", t1["name"].(string)), "assignee": s.users[[]string{"u1", "u3", "u2"}[i]], "resource_subtype": "default_task", "projects": []obj{}, "memberships": []obj{}}
		s.order = append(s.order, g)
	}
	s.stories["t1"] = []obj{
		{"gid": "st1", "type": "system", "resource_subtype": "added_to_project", "text": "added to Website relaunch", "created_at": s.ts(-10), "created_by": s.users["u2"]},
		{"gid": "st2", "type": "comment", "resource_subtype": "comment_added", "text": "Looks great! Could we try a darker call-to-action button?", "html_text": "<body>Looks great! Could we try a <strong>darker</strong> call-to-action button?</body>", "created_at": s.ts(-1), "created_by": s.users["u3"], "num_likes": 1, "liked": true,
			"reaction_summary": []obj{{"emoji_base": "👍", "count": 1, "reacted": true}, {"emoji_base": "👀", "count": 2, "reacted": false}}},
		{"gid": "st3", "type": "comment", "resource_subtype": "comment_added", "text": "Pushed a new version with the darker button 👍", "html_text": "<body>Pushed a new version with the darker button 👍</body>", "created_at": s.ts(0), "created_by": s.users["u1"], "is_editable": true},
	}
	for _, st := range s.stories["t1"] {
		st["permalink_url"] = "https://app.asana.com/0/t1/t1/" + st["gid"].(string)
	}
	note := func(gid, task, who, sub, text string, read bool, days int) obj {
		tk := s.tasks[task]
		return obj{"gid": gid, "created_at": s.ts(days), "is_read": read, "created_by": s.users[who],
			"story": obj{"gid": "ns" + gid, "text": text, "html_text": "<body>" + text + "</body>"}, "story_resource_subtype": sub,
			"work_objects": []obj{{"gid": task, "name": tk["name"], "resource_type": "task", "projects": tk["projects"]}}}
	}
	s.notifs = []obj{
		note("n1", "t1", "u3", "comment_added", "Looks great! Could we try a darker call-to-action button?", false, 0),
		note("n2", "t4", "u2", "assigned", "assigned to you", false, 0),
		note("n3", "t5", "u5", "comment_added", "I added last quarter's numbers to the brief.", true, -1),
		note("n4", "t14", "u4", "marked_complete", "completed this task", true, -2),
	}
	return s
}

type project struct{ name, color, icon, team, status string }

var projects = map[string]project{
	"p1": {"Website relaunch", "dark-blue", "rocket", "tm1", "on_track"},
	"p2": {"Mobile app v2", "dark-green", "bug", "tm1", "at_risk"},
	"p3": {"Q4 campaign", "dark-orange", "megaphone", "tm2", "on_track"},
}

var sections = map[string][][2]string{
	"L1": {{"s1", "Recently assigned"}, {"s2", "Do today"}, {"s3", "Do next week"}, {"s4", "Do later"}},
	"p1": {{"ps1", "To do"}, {"ps2", "In progress"}, {"ps3", "Review"}, {"ps4", "Done"}},
	"p2": {{"qs1", "Backlog"}, {"qs2", "This sprint"}, {"qs3", "Milestones"}},
	"p3": {{"rs1", "Planning"}, {"rs2", "In progress"}, {"rs3", "Done"}},
}

func sectionName(proj, sec string) string {
	for _, x := range sections[proj] {
		if x[0] == sec {
			return x[1]
		}
	}
	return ""
}

func (s *Server) day(n int) string { return s.today.AddDate(0, 0, n).Format("2006-01-02") }
func (s *Server) ts(n int) string {
	return s.today.AddDate(0, 0, n).UTC().Format("2006-01-02T15:04:05.000Z")
}

func data(w http.ResponseWriter, v any) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(obj{"data": v})
}

func (s *Server) projectObj(gid string) obj {
	p := projects[gid]
	members := []obj{}
	for _, u := range []string{"u1", "u2", "u3", "u4"} {
		members = append(members, s.users[u])
	}
	return obj{"gid": gid, "name": p.name, "color": p.color, "icon": p.icon, "permalink_url": "https://app.asana.com/0/" + gid,
		"notes": "", "owner": s.users["u2"], "team": ref(p.team, teamName(p.team)), "privacy_setting": "public_to_workspace",
		"members": members, "due_on": s.day(30), "start_on": s.day(-14),
		"current_status_update": obj{"status_type": p.status, "title": "Weekly update"}}
}

func teamName(t string) string {
	if t == "tm1" {
		return "Product"
	}
	return "Marketing"
}

func (s *Server) list(filter func(obj) bool) []obj {
	out := []obj{}
	for _, g := range s.order {
		if t := s.tasks[g]; filter(t) {
			out = append(out, t)
		}
	}
	return out
}

// gidOf reads {"gid": …} from a decoded or built object; nil-safe (PUT may set assignee to null).
func gidOf(v any) string {
	switch o := v.(type) {
	case obj:
		g, _ := o["gid"].(string)
		return g
	}
	return ""
}

func inProject(t obj, p string) bool {
	ms, _ := t["memberships"].([]obj)
	for _, m := range ms {
		if gidOf(m["project"]) == p {
			return true
		}
	}
	return false
}

// ServeHTTP answers the subset of the Asana API the daemon uses.
func (s *Server) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	s.mu.Lock()
	defer s.mu.Unlock()
	path := strings.TrimSuffix(r.URL.Path, "/")
	seg := strings.Split(strings.TrimPrefix(path, "/"), "/")
	q := r.URL.Query()
	get := r.Method == http.MethodGet
	switch {
	case get && path == "/users/me":
		u := obj{}
		for k, v := range s.users[me] {
			u[k] = v
		}
		u["workspaces"] = []obj{ref("w1", "Acme Inc.")}
		data(w, u)
	case get && path == "/users/me/user_task_list":
		data(w, ref("L1", "My tasks"))
	case get && path == "/users/me/favorites":
		data(w, []obj{s.projectObj("p1")})
	case get && path == "/users/me/teams":
		data(w, []obj{ref("tm1", "Product"), ref("tm2", "Marketing")})
	case get && len(seg) == 3 && seg[0] == "teams" && seg[2] == "projects":
		out := []obj{}
		for _, g := range []string{"p1", "p2", "p3"} {
			if projects[g].team == seg[1] {
				out = append(out, s.projectObj(g))
			}
		}
		data(w, out)
	case get && len(seg) == 3 && seg[0] == "projects" && seg[2] == "sections":
		out := []obj{}
		for _, x := range sections[seg[1]] {
			out = append(out, ref(x[0], x[1]))
		}
		data(w, out)
	case get && path == "/user_task_lists/L1/tasks":
		data(w, s.list(func(t obj) bool { return gidOf(t["assignee"]) == me && t["parent"] == nil }))
	case get && len(seg) == 3 && seg[0] == "projects" && seg[2] == "tasks":
		data(w, s.list(func(t obj) bool { return inProject(t, seg[1]) }))
	case get && len(seg) == 2 && seg[0] == "projects":
		data(w, s.projectObj(seg[1]))
	case get && len(seg) == 2 && seg[0] == "tasks":
		if t, ok := s.tasks[seg[1]]; ok {
			data(w, t)
			return
		}
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
	case get && len(seg) == 3 && seg[0] == "tasks" && seg[2] == "subtasks":
		data(w, s.list(func(t obj) bool { return gidOf(t["parent"]) == seg[1] }))
	case get && len(seg) == 3 && seg[0] == "tasks" && seg[2] == "stories":
		data(w, append([]obj{}, s.stories[seg[1]]...))
	case get && path == "/users/me/notifications":
		data(w, s.notifs)
	case get && len(seg) == 4 && seg[0] == "workspaces" && seg[2] == "tasks" && seg[3] == "search":
		data(w, s.list(func(t obj) bool {
			return gidOf(t["assignee"]) != me && gidOf(t["created_by"]) == "u2" && t["parent"] == nil && t["completed"] == (q.Get("completed") != "false")
		}))
	case get && len(seg) == 3 && seg[0] == "workspaces" && seg[2] == "typeahead":
		s.typeahead(w, q.Get("resource_type"), strings.ToLower(q.Get("query")))
	case get && path == "/events":
		if q.Get("sync") == "" {
			w.WriteHeader(http.StatusPreconditionFailed)
			_, _ = io.WriteString(w, `{"errors":[{"message":"sync token required"}],"sync":"demo"}`)
			return
		}
		_ = json.NewEncoder(w).Encode(obj{"data": []obj{}, "sync": "demo", "has_more": false})
	case get && (path == "/attachments" || path == "/portfolios" || strings.HasPrefix(path, "/custom_types")):
		data(w, []obj{})
	case r.Method == http.MethodPost && path == "/batch":
		s.batch(w, r)
	case r.Method == http.MethodPut && len(seg) == 2 && seg[0] == "tasks":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		t := s.tasks[seg[1]]
		if t == nil {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		for k, v := range body.Data {
			t[k] = v
		}
		if body.Data["completed"] == true {
			t["completed_at"] = s.ts(0)
		}
		t["modified_at"] = time.Now().UTC().Format(time.RFC3339Nano)
		data(w, t)
	case (r.Method == http.MethodPut || r.Method == http.MethodDelete) && len(seg) == 2 && seg[0] == "stories":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		for task, list := range s.stories {
			for i, st := range list {
				if st["gid"] != seg[1] {
					continue
				}
				if r.Method == http.MethodDelete {
					s.stories[task] = append(list[:i:i], list[i+1:]...)
					data(w, obj{})
					return
				}
				s.patchStory(st, body.Data)
				data(w, st)
				return
			}
		}
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "tasks" && seg[2] == "stories":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		html, _ := body.Data["html_text"].(string)
		text, _ := body.Data["text"].(string)
		if text == "" {
			text = html
		}
		sg := "st" + strconv.Itoa(s.nextID)
		st := obj{"gid": sg, "type": "comment", "resource_subtype": "comment_added", "text": text, "html_text": html, "created_at": time.Now().UTC().Format(time.RFC3339Nano), "created_by": s.users[me],
			"is_editable": true, "permalink_url": "https://app.asana.com/0/" + seg[1] + "/" + seg[1] + "/" + sg}
		s.stories[seg[1]] = append(s.stories[seg[1]], st)
		data(w, st)
	case r.Method == http.MethodPost && (path == "/tasks" || (len(seg) == 3 && seg[0] == "tasks" && seg[2] == "subtasks")):
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "t" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		t := obj{"gid": g, "name": name, "completed": false, "resource_subtype": "default_task", "assignee": s.users[me],
			"assignee_section": ref("s1", ""), "projects": []obj{}, "memberships": []obj{}, "followers": []obj{s.users[me]},
			"created_at": s.ts(0), "modified_at": s.ts(0), "created_by": s.users[me], "html_notes": "<body></body>"}
		if len(seg) == 3 {
			t["parent"] = ref(seg[1], s.tasks[seg[1]]["name"].(string))
			delete(t, "assignee_section")
		}
		s.tasks[g] = t
		s.order = append(s.order, g)
		data(w, t)
	default:
		// 그 밖의 쓰기는 받기만 한다(데모는 바깥에 아무것도 보내지 않는다)
		if !get {
			data(w, obj{})
			return
		}
		log.Printf("demo: no data for %s %s", r.Method, r.URL.Path)
		data(w, []obj{})
	}
}

func (s *Server) typeahead(w http.ResponseWriter, kind, query string) {
	out := []obj{}
	match := func(name string) bool { return query == "" || strings.Contains(strings.ToLower(name), query) }
	switch kind {
	case "user":
		keys := make([]string, 0, len(s.users))
		for k := range s.users {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		for _, k := range keys {
			if u := s.users[k]; match(u["name"].(string)) {
				out = append(out, u)
			}
		}
	case "project":
		for _, g := range []string{"p1", "p2", "p3"} {
			if p := s.projectObj(g); match(p["name"].(string)) {
				out = append(out, p)
			}
		}
	default:
		out = s.list(func(t obj) bool { return t["parent"] == nil && match(t["name"].(string)) })
	}
	data(w, out)
}

// batch answers the row-count actions (GET /tasks/{gid}, …/stories, /attachments, …/subtasks).
func (s *Server) batch(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Data struct {
			Actions []struct {
				RelativePath string `json:"relative_path"`
			} `json:"actions"`
		} `json:"data"`
	}
	_ = json.NewDecoder(r.Body).Decode(&body)
	out := []obj{}
	for _, a := range body.Data.Actions {
		seg := strings.Split(strings.TrimPrefix(a.RelativePath, "/"), "/")
		var v any = []obj{}
		switch {
		case len(seg) == 2 && seg[0] == "tasks":
			v = s.tasks[seg[1]]
		case len(seg) == 3 && seg[2] == "stories":
			v = append([]obj{}, s.stories[seg[1]]...)
		case len(seg) == 3 && seg[2] == "subtasks":
			v = s.list(func(t obj) bool { return gidOf(t["parent"]) == seg[1] })
		}
		out = append(out, obj{"status_code": 200, "body": obj{"data": v}})
	}
	data(w, out)
}

// patchStory applies PUT /stories fields the app sends: text|html_text (marks edited), is_pinned, liked (keeps 👍 in reaction_summary).
func (s *Server) patchStory(st, d obj) {
	if h, ok := d["html_text"].(string); ok {
		st["html_text"], st["text"], st["is_edited"] = h, h, true
	}
	if t, ok := d["text"].(string); ok {
		st["text"], st["html_text"], st["is_edited"] = t, "", true
	}
	if p, ok := d["is_pinned"].(bool); ok {
		st["is_pinned"] = p
	}
	if l, ok := d["liked"].(bool); ok && l != (st["liked"] == true) {
		n, _ := st["num_likes"].(int)
		if l {
			n++
		} else {
			n--
		}
		st["liked"], st["num_likes"] = l, n
		rs, _ := st["reaction_summary"].([]obj)
		out := []obj{}
		for _, r := range rs {
			if r["emoji_base"] != "👍" {
				out = append(out, r)
			}
		}
		if n > 0 {
			out = append([]obj{{"emoji_base": "👍", "count": n, "reacted": l}}, out...)
		}
		st["reaction_summary"] = out
	}
}

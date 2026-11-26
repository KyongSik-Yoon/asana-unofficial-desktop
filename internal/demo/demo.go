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
	mu         sync.Mutex
	today      time.Time
	users      map[string]obj
	teams      map[string]*team
	teamOrder  []string
	projects   map[string]project
	projOrder  []string
	portfolios map[string]*portfolio
	portOrder  []string
	sections      map[string][][2]string
	tasks         map[string]obj
	order         []string // task gids in creation order
	stories       map[string][]obj
	jobs          map[string]string // job gid -> 생성된 task gid
	customFields  map[string]obj
	cfOrder       []string
	projFields    map[string][]string
	taskTemplates map[string][]obj
	notifs        []obj
	nextID        int
}

const me = "u1"

func ref(gid, name string) obj { return obj{"gid": gid, "name": name} }

// New builds the demo data with dates relative to now.
func New() *Server {
	s := &Server{
		today: time.Now(),
		users: map[string]obj{},
		teams: map[string]*team{
			"tm1": {name: "Product", description: "Product design and engineering", visibility: "public", members: []string{"u1", "u2", "u3", "u4"}},
			"tm2": {name: "Marketing", description: "Brand, campaigns, and growth", visibility: "request_to_join", members: []string{"u1", "u5"}},
		},
		teamOrder:  []string{"tm1", "tm2"},
		projects:   map[string]project{},
		projOrder:  []string{"p1", "p2", "p3"},
		portfolios: map[string]*portfolio{"pf1": {name: "Product Roadmap", color: "dark-purple", owner: me, status: "on_track", items: []string{"p1", "p2"}}},
		portOrder:  []string{"pf1"},
		sections:   map[string][][2]string{},
		tasks:      map[string]obj{},
		stories:    map[string][]obj{},
		jobs:       map[string]string{},
		customFields: map[string]obj{
			"cf1": {"gid": "cf1", "name": "Priority", "type": "enum", "enabled": true},
			"cf2": {"gid": "cf2", "name": "Story Points", "type": "number", "enabled": true},
			"cf3": {"gid": "cf3", "name": "Target Date", "type": "date", "enabled": true},
			"cf4": {"gid": "cf4", "name": "Spec Link", "type": "text", "enabled": true},
		},
		cfOrder: []string{"cf1", "cf2", "cf3", "cf4"},
		projFields: map[string][]string{
			"p1": {"cf1", "cf2"},
			"p2": {"cf1"},
		},
		taskTemplates: map[string][]obj{
			"p1": {ref("tt1", "Bug report"), ref("tt2", "Design review")},
			"p2": {ref("tt3", "Release checklist")},
		},
		nextID: 9000,
	}
	for k, v := range defaultProjects {
		s.projects[k] = v
	}
	for k, v := range defaultSections {
		s.sections[k] = append([][2]string(nil), v...)
	}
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
		// 데모 모드에서도 "내가 만든 작업"(created_by.any=me)이 비어 있지 않도록 내 작업 일부의 생성자를 me 로 둔다.
		if x.gid == "t1" || x.gid == "t2" || x.gid == "t3" || x.gid == "t6" {
			task["created_by"] = s.users[me]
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
			p := s.projects[x.proj]
			task["projects"] = []obj{{"gid": x.proj, "name": p.name, "color": p.color, "icon": p.icon}}
			task["memberships"] = []obj{{"project": ref(x.proj, p.name), "section": ref(x.sec, s.sectionName(x.proj, x.sec))}}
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
			"comment_gid": "cm2", "anchor_gid": "t1",
			"reaction_summary": []obj{{"emoji_base": "👍", "count": 1, "reacted": true}, {"emoji_base": "👀", "count": 2, "reacted": false}}},
		{"gid": "st3", "type": "comment", "resource_subtype": "comment_added", "text": "Pushed a new version with the darker button 👍", "html_text": "<body>Pushed a new version with the darker button 👍</body>", "created_at": s.ts(0), "created_by": s.users["u1"], "is_editable": true,
			"comment_gid": "cm3", "anchor_gid": "t1"},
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

type project struct{ name, color, icon, team, status, privacy, notes string }

type team struct {
	name, description, visibility string
	members                       []string
}

type portfolio struct {
	name, color, owner, status string
	items                      []string
}

var defaultProjects = map[string]project{
	"p1": {"Website relaunch", "dark-blue", "rocket", "tm1", "on_track", "public_to_workspace", ""},
	"p2": {"Mobile app v2", "dark-green", "bug", "tm1", "at_risk", "public_to_workspace", ""},
	"p3": {"Q4 campaign", "dark-orange", "megaphone", "tm2", "on_track", "public_to_workspace", ""},
}

var defaultSections = map[string][][2]string{
	"L1": {{"s1", "Recently assigned"}, {"s2", "Do today"}, {"s3", "Do next week"}, {"s4", "Do later"}},
	"p1": {{"ps1", "To do"}, {"ps2", "In progress"}, {"ps3", "Review"}, {"ps4", "Done"}},
	"p2": {{"qs1", "Backlog"}, {"qs2", "This sprint"}, {"qs3", "Milestones"}},
	"p3": {{"rs1", "Planning"}, {"rs2", "In progress"}, {"rs3", "Done"}},
}

func (s *Server) sectionName(proj, sec string) string {
	for _, x := range s.sections[proj] {
		if x[0] == sec {
			return x[1]
		}
	}
	return ""
}

// findSection 은 섹션 gid 로 소속 프로젝트(또는 L1)와 이름을 찾는다.
func (s *Server) findSection(secGID string) (projGID, name string, ok bool) {
	for p, list := range s.sections {
		for _, x := range list {
			if x[0] == secGID {
				return p, x[1], true
			}
		}
	}
	return "", "", false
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
	p := s.projects[gid]
	members := []obj{}
	for _, u := range []string{"u1", "u2", "u3", "u4"} {
		members = append(members, s.users[u])
	}
	privacy := p.privacy
	if privacy == "" {
		privacy = "public_to_workspace"
	}
	out := obj{"gid": gid, "name": p.name, "color": p.color, "icon": p.icon, "permalink_url": "https://app.asana.com/0/" + gid,
		"notes": p.notes, "owner": s.users["u2"], "team": ref(p.team, s.teamName(p.team)), "privacy_setting": privacy,
		"members": members, "due_on": s.day(30), "start_on": s.day(-14), "modified_at": s.ts(0)}
	if p.status != "" {
		out["current_status_update"] = obj{"status_type": p.status, "title": "Weekly update"}
	}
	cfs := make([]obj, 0, len(s.projFields[gid]))
	for _, fg := range s.projFields[gid] {
		if cf, ok := s.customFields[fg]; ok {
			cfs = append(cfs, obj{"custom_field": cf})
		}
	}
	out["custom_field_settings"] = cfs
	return out
}

// portfolioObj 는 데모 포트폴리오를 Asana API 응답 형식으로 직렬화한다.
func (s *Server) portfolioObj(gid string) obj {
	pf := s.portfolios[gid]
	owner := s.users[pf.owner]
	if owner == nil {
		owner = s.users[me]
	}
	out := obj{
		"gid":           gid,
		"name":          pf.name,
		"color":         pf.color,
		"resource_type": "portfolio",
		"permalink_url": "https://app.asana.com/0/portfolio/" + gid + "/list",
		"owner":         owner,
	}
	if pf.status != "" {
		out["current_status_update"] = obj{"status_type": pf.status, "title": "Roadmap on track"}
	}
	return out
}

// teamObj 는 데모 팀을 Asana API 응답 형식으로 직렬화한다.
func (s *Server) teamObj(gid string) obj {
	tm := s.teams[gid]
	vis := tm.visibility
	if vis == "" {
		vis = "public"
	}
	htmlDesc := ""
	if tm.description != "" {
		htmlDesc = "<body>" + tm.description + "</body>"
	}
	return obj{
		"gid":              gid,
		"name":             tm.name,
		"description":      tm.description,
		"html_description": htmlDesc,
		"visibility":       vis,
		"permalink_url":    "https://app.asana.com/0/" + gid + "/overview",
	}
}

func (s *Server) teamName(t string) string {
	if tm, ok := s.teams[t]; ok {
		return tm.name
	}
	if t == "tm1" {
		return "Product"
	}
	return "Marketing"
}

// ensureUser 는 gid 또는 이메일로 사용자를 찾고 없으면 데모 사용자를 추가해 gid 를 돌려준다.
func (s *Server) ensureUser(ident string) string {
	ident = strings.TrimSpace(ident)
	if ident == "" {
		return ""
	}
	if _, ok := s.users[ident]; ok {
		return ident
	}
	low := strings.ToLower(ident)
	for gid, u := range s.users {
		if email, _ := u["email"].(string); strings.ToLower(email) == low {
			return gid
		}
	}
	s.nextID++
	gid := "u" + strconv.Itoa(s.nextID)
	name := ident
	if at := strings.IndexByte(ident, '@'); at > 0 {
		name = ident[:at]
	}
	s.users[gid] = obj{"gid": gid, "name": name, "email": ident, "photo": nil}
	return gid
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
		if q.Get("resource_type") == "portfolio" {
			data(w, []obj{s.portfolioObj("pf1")})
			return
		}
		data(w, []obj{s.projectObj("p1")})
	case get && path == "/users/me/teams":
		out := make([]obj, 0, len(s.teamOrder))
		for _, g := range s.teamOrder {
			if tm, ok := s.teams[g]; ok {
				out = append(out, ref(g, tm.name))
			}
		}
		data(w, out)
	case get && len(seg) == 2 && seg[0] == "teams":
		if _, ok := s.teams[seg[1]]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		data(w, s.teamObj(seg[1]))
	case get && len(seg) == 3 && seg[0] == "teams" && seg[2] == "users":
		tm, ok := s.teams[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		out := make([]obj, 0, len(tm.members))
		for _, uid := range tm.members {
			if u, ok := s.users[uid]; ok {
				out = append(out, u)
			}
		}
		data(w, out)
	case get && len(seg) == 3 && seg[0] == "teams" && seg[2] == "projects":
		out := []obj{}
		for _, g := range s.projOrder {
			if s.projects[g].team == seg[1] {
				out = append(out, s.projectObj(g))
			}
		}
		data(w, out)
	case r.Method == http.MethodPost && path == "/teams":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "tm" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		desc, _ := body.Data["description"].(string)
		vis, _ := body.Data["visibility"].(string)
		if vis == "" {
			vis = "public"
		}
		s.teams[g] = &team{name: name, description: desc, visibility: vis, members: []string{me}}
		s.teamOrder = append(s.teamOrder, g)
		data(w, s.teamObj(g))
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "teams" && seg[2] == "addUser":
		tm, ok := s.teams[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		ident, _ := body.Data["user"].(string)
		if uid := s.ensureUser(ident); uid != "" {
			found := false
			for _, m := range tm.members {
				if m == uid {
					found = true
					break
				}
			}
			if !found {
				tm.members = append(tm.members, uid)
			}
		}
		data(w, obj{})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "teams" && seg[2] == "removeUser":
		tm, ok := s.teams[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		ident, _ := body.Data["user"].(string)
		low := strings.ToLower(strings.TrimSpace(ident))
		next := tm.members[:0]
		for _, m := range tm.members {
			email := ""
			if u, ok := s.users[m]; ok {
				email, _ = u["email"].(string)
			}
			if m != ident && strings.ToLower(email) != low {
				next = append(next, m)
			}
		}
		tm.members = next
		data(w, obj{})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "workspaces" && seg[2] == "addUser":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		ident, _ := body.Data["user"].(string)
		s.ensureUser(ident)
		data(w, obj{})
	case get && path == "/projects":
		// 워크스페이스 전체 비보관 프로젝트 목록을 생성 순으로 돌려준다.
		out := make([]obj, 0, len(s.projOrder))
		for _, g := range s.projOrder {
			out = append(out, s.projectObj(g))
		}
		data(w, out)
	case r.Method == http.MethodPost && path == "/projects":
		// 새 프로젝트를 인메모리에 추가하고 기본 섹션을 만든다.
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "p" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		team, _ := body.Data["team"].(string)
		if team == "" {
			team = "tm1"
		}
		color, _ := body.Data["color"].(string)
		if color == "" {
			color = "dark-blue"
		}
		icon := "list"
		if dv, _ := body.Data["default_view"].(string); dv != "" {
			icon = dv
		}
		privacy, _ := body.Data["privacy_setting"].(string)
		if privacy == "" {
			privacy = "public_to_workspace"
		}
		notes, _ := body.Data["notes"].(string)
		s.projects[g] = project{name: name, color: color, icon: icon, team: team, privacy: privacy, notes: notes}
		s.projOrder = append(s.projOrder, g)
		s.sections[g] = [][2]string{{g + "s1", "To do"}, {g + "s2", "In progress"}, {g + "s3", "Done"}}
		data(w, s.projectObj(g))
	case get && len(seg) == 3 && seg[0] == "projects" && seg[2] == "sections":
		out := []obj{}
		for _, x := range s.sections[seg[1]] {
			out = append(out, ref(x[0], x[1]))
		}
		data(w, out)
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "projects" && seg[2] == "sections":
		// 새 섹션을 생성하고 insert_after/insert_before 위치에 삽입한다.
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "sec" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		insAfter, _ := body.Data["insert_after"].(string)
		insBefore, _ := body.Data["insert_before"].(string)
		list := s.sections[seg[1]]
		entry := [2]string{g, name}
		inserted := false
		if insAfter != "" || insBefore != "" {
			for i, x := range list {
				if insAfter != "" && x[0] == insAfter {
					list = append(list[:i+1], append([][2]string{entry}, list[i+1:]...)...)
					inserted = true
					break
				}
				if insBefore != "" && x[0] == insBefore {
					list = append(list[:i], append([][2]string{entry}, list[i:]...)...)
					inserted = true
					break
				}
			}
		}
		if !inserted {
			list = append(list, entry)
		}
		s.sections[seg[1]] = list
		data(w, ref(g, name))
	case get && len(seg) == 2 && seg[0] == "sections":
		if _, name, ok := s.findSection(seg[1]); ok {
			data(w, ref(seg[1], name))
			return
		}
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
	case get && len(seg) == 3 && seg[0] == "sections" && seg[2] == "tasks":
		// 섹션에 속한 작업 목록(내 작업 섹션과 프로젝트 섹션 모두 지원)을 반환한다.
		secGID := seg[1]
		data(w, s.list(func(t obj) bool {
			if gidOf(t["assignee_section"]) == secGID && t["parent"] == nil {
				return true
			}
			ms, _ := t["memberships"].([]obj)
			for _, m := range ms {
				if gidOf(m["section"]) == secGID {
					return true
				}
			}
			return false
		}))
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "sections" && seg[2] == "addTask":
		// 작업을 지정 섹션에 배치하고 insert_after 가 있으면 순서를 맞춘다.
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		taskGID, _ := body.Data["task"].(string)
		insAfter, _ := body.Data["insert_after"].(string)
		t := s.tasks[taskGID]
		projGID, secName, ok := s.findSection(seg[1])
		if t == nil || !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		if projGID == "L1" {
			t["assignee_section"] = ref(seg[1], secName)
		} else {
			p := s.projects[projGID]
			ms, _ := t["memberships"].([]obj)
			found := false
			for i, m := range ms {
				if gidOf(m["project"]) == projGID {
					ms[i]["section"] = ref(seg[1], secName)
					found = true
					break
				}
			}
			if !found {
				ms = append(ms, obj{"project": ref(projGID, p.name), "section": ref(seg[1], secName)})
			}
			t["memberships"] = ms
			ps, _ := t["projects"].([]obj)
			hasProj := false
			for _, pr := range ps {
				if gidOf(pr) == projGID {
					hasProj = true
					break
				}
			}
			if !hasProj {
				t["projects"] = append(ps, obj{"gid": projGID, "name": p.name, "color": p.color, "icon": p.icon})
			}
		}
		if insAfter != "" && insAfter != taskGID {
			// 기존 위치에서 빼고 insAfter 바로 뒤에 넣는다.
			next := make([]string, 0, len(s.order))
			for _, g := range s.order {
				if g != taskGID {
					next = append(next, g)
				}
			}
			placed := false
			for i, g := range next {
				if g == insAfter {
					next = append(next[:i+1], append([]string{taskGID}, next[i+1:]...)...)
					placed = true
					break
				}
			}
			if !placed {
				next = append(next, taskGID)
			}
			s.order = next
		}
		data(w, obj{})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "tasks" && seg[2] == "duplicate":
		// 작업을 복제하고 즉시 완료된 Job 을 돌려준다.
		orig := s.tasks[seg[1]]
		if orig == nil {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		newGID := "t" + strconv.Itoa(s.nextID)
		jobGID := "j" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		if name == "" {
			name, _ = orig["name"].(string)
		}
		dup := obj{}
		for k, v := range orig {
			dup[k] = v
		}
		dup["gid"] = newGID
		dup["name"] = name
		dup["completed"] = false
		delete(dup, "completed_at")
		dup["projects"] = []obj{}
		dup["memberships"] = []obj{}
		delete(dup, "assignee_section")
		dup["created_at"] = s.ts(0)
		dup["modified_at"] = s.ts(0)
		dup["permalink_url"] = "https://app.asana.com/0/0/" + newGID
		s.tasks[newGID] = dup
		s.order = append(s.order, newGID)
		s.jobs[jobGID] = newGID
		data(w, obj{"gid": jobGID, "status": "succeeded", "new_task": ref(newGID, name)})
	case get && len(seg) == 2 && seg[0] == "jobs":
		if newGID, ok := s.jobs[seg[1]]; ok {
			name := ""
			if t := s.tasks[newGID]; t != nil {
				name, _ = t["name"].(string)
			}
			data(w, obj{"gid": seg[1], "status": "succeeded", "new_task": ref(newGID, name)})
			return
		}
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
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
		// text 부분 일치와 created_by.any=me 필터를 지원한다(기존 assigned_by.any=me 동작 유지).
		text := strings.ToLower(strings.TrimSpace(q.Get("text")))
		createdBy := q.Get("created_by.any")
		if text != "" || createdBy != "" {
			data(w, s.list(func(t obj) bool {
				if t["parent"] != nil {
					return false
				}
				if createdBy == "me" && gidOf(t["created_by"]) != me {
					return false
				}
				if q.Get("assigned_by.any") == "me" && (gidOf(t["assignee"]) == me || gidOf(t["created_by"]) != "u2") {
					return false
				}
				if q.Has("completed") && t["completed"] != (q.Get("completed") == "true") {
					return false
				}
				if text != "" {
					name, _ := t["name"].(string)
					notes, _ := t["notes"].(string)
					if !strings.Contains(strings.ToLower(name), text) && !strings.Contains(strings.ToLower(notes), text) {
						return false
					}
				}
				return true
			}))
		} else {
			data(w, s.list(func(t obj) bool {
				return gidOf(t["assignee"]) != me && gidOf(t["created_by"]) == "u2" && t["parent"] == nil && t["completed"] == (q.Get("completed") != "false")
			}))
		}
	case get && len(seg) == 3 && seg[0] == "workspaces" && seg[2] == "typeahead":
		s.typeahead(w, q.Get("resource_type"), strings.ToLower(q.Get("query")))
	case get && path == "/events":
		if q.Get("sync") == "" {
			w.WriteHeader(http.StatusPreconditionFailed)
			_, _ = io.WriteString(w, `{"errors":[{"message":"sync token required"}],"sync":"demo"}`)
			return
		}
		_ = json.NewEncoder(w).Encode(obj{"data": []obj{}, "sync": "demo", "has_more": false})
	case get && path == "/status_updates":
		p := q.Get("parent")
		pr := s.projects[p]
		data(w, []obj{{"gid": "su1", "status_type": pr.status, "title": "Weekly update", "text": "Everything is progressing smoothly.", "html_text": "<body>Everything is progressing smoothly.</body>", "created_at": s.ts(-1), "created_by": s.users["u2"]}})
	case get && path == "/portfolios":
		out := make([]obj, 0, len(s.portOrder))
		for _, g := range s.portOrder {
			out = append(out, s.portfolioObj(g))
		}
		data(w, out)
	case get && len(seg) == 2 && seg[0] == "portfolios":
		if _, ok := s.portfolios[seg[1]]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		data(w, s.portfolioObj(seg[1]))
	case get && len(seg) == 3 && seg[0] == "portfolios" && seg[2] == "items":
		pf, ok := s.portfolios[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		out := make([]obj, 0, len(pf.items))
		for _, ig := range pf.items {
			if _, ok := s.projects[ig]; ok {
				po := s.projectObj(ig)
				po["resource_type"] = "project"
				out = append(out, po)
			} else if _, ok := s.portfolios[ig]; ok {
				out = append(out, s.portfolioObj(ig))
			}
		}
		data(w, out)
	case r.Method == http.MethodPost && path == "/portfolios":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "pf" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		color, _ := body.Data["color"].(string)
		if color == "" {
			color = "dark-purple"
		}
		s.portfolios[g] = &portfolio{name: name, color: color, owner: me, items: []string{}}
		s.portOrder = append(s.portOrder, g)
		data(w, s.portfolioObj(g))
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "portfolios" && seg[2] == "addItem":
		pf, ok := s.portfolios[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		item, _ := body.Data["item"].(string)
		if item != "" {
			found := false
			for _, x := range pf.items {
				if x == item {
					found = true
					break
				}
			}
			if !found {
				pf.items = append(pf.items, item)
			}
		}
		data(w, obj{})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "portfolios" && seg[2] == "removeItem":
		pf, ok := s.portfolios[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		item, _ := body.Data["item"].(string)
		next := pf.items[:0]
		for _, x := range pf.items {
			if x != item {
				next = append(next, x)
			}
		}
		pf.items = next
		data(w, obj{})
	case get && (path == "/attachments" || strings.HasPrefix(path, "/custom_types")):
		data(w, []obj{})
	case get && len(seg) == 2 && seg[0] == "attachments":
		// 데모 모드는 외부 다운로드 서버가 없으므로 download_url 을 비워 422 폴백 경로를 탄다.
		data(w, obj{"gid": seg[1], "name": "demo.txt", "host": "asana", "download_url": "", "view_url": "https://app.asana.com/0/0"})
	case r.Method == http.MethodPost && path == "/tags":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		name, _ := body.Data["name"].(string)
		data(w, obj{"gid": "tg" + strconv.Itoa(s.nextID), "name": name, "color": "light-blue"})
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
		anchor := seg[1]
		if pc, _ := body.Data["parent_comment"].(string); pc != "" {
			anchor = pc
		}
		st := obj{"gid": sg, "type": "comment", "resource_subtype": "comment_added", "text": text, "html_text": html, "created_at": time.Now().UTC().Format(time.RFC3339Nano), "created_by": s.users[me],
			"is_editable": true, "permalink_url": "https://app.asana.com/0/" + seg[1] + "/" + seg[1] + "/" + sg,
			"comment_gid": "cm" + strconv.Itoa(s.nextID), "anchor_gid": anchor}
		s.stories[seg[1]] = append(s.stories[seg[1]], st)
		data(w, st)
	case r.Method == http.MethodPost && (path == "/tasks" || (len(seg) == 3 && seg[0] == "tasks" && seg[2] == "subtasks")):
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "t" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		notes, _ := body.Data["notes"].(string)
		htmlNotes := "<body></body>"
		if notes != "" {
			htmlNotes = "<body>" + notes + "</body>"
		}
		t := obj{"gid": g, "name": name, "completed": false, "resource_subtype": "default_task", "assignee": s.users[me],
			"assignee_section": ref("s1", ""), "projects": []obj{}, "memberships": []obj{}, "followers": []obj{s.users[me]},
			"created_at": s.ts(0), "modified_at": s.ts(0), "created_by": s.users[me], "notes": notes, "html_notes": htmlNotes}
		if dueOn, _ := body.Data["due_on"].(string); dueOn != "" {
			t["due_on"] = dueOn
		}
		if rawProjs, ok := body.Data["projects"].([]any); ok {
			ps, ms := []obj{}, []obj{}
			for _, rp := range rawProjs {
				pg, _ := rp.(string)
				if p, ok := s.projects[pg]; ok {
					ps = append(ps, obj{"gid": pg, "name": p.name, "color": p.color, "icon": p.icon})
					var secObj any
					if secs := s.sections[pg]; len(secs) > 0 {
						secObj = ref(secs[0][0], secs[0][1])
					}
					ms = append(ms, obj{"project": ref(pg, p.name), "section": secObj})
				}
			}
			t["projects"] = ps
			t["memberships"] = ms
		}
		if len(seg) == 3 {
			t["parent"] = ref(seg[1], s.tasks[seg[1]]["name"].(string))
			delete(t, "assignee_section")
		}
		s.tasks[g] = t
		s.order = append(s.order, g)
		data(w, t)
	case get && len(seg) == 2 && seg[0] == "users":
		u, ok := s.users[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		data(w, u)
	case get && len(seg) == 3 && seg[0] == "users" && seg[2] == "teams":
		out := []obj{}
		for _, g := range s.teamOrder {
			tm := s.teams[g]
			if tm == nil {
				continue
			}
			for _, m := range tm.members {
				if m == seg[1] {
					out = append(out, ref(g, tm.name))
					break
				}
			}
		}
		data(w, out)
	case get && path == "/tasks":
		assignee := q.Get("assignee")
		onlyIncomplete := q.Get("completed_since") == "now"
		data(w, s.list(func(t obj) bool {
			if t["parent"] != nil {
				return false
			}
			if assignee != "" && gidOf(t["assignee"]) != assignee {
				return false
			}
			if onlyIncomplete && t["completed"] == true {
				return false
			}
			return true
		}))
	case get && path == "/task_templates":
		proj := q.Get("project")
		out := []obj{}
		for _, tpl := range s.taskTemplates[proj] {
			out = append(out, ref(tpl["gid"].(string), tpl["name"].(string)))
		}
		data(w, out)
	case get && len(seg) == 3 && seg[0] == "workspaces" && seg[2] == "custom_fields":
		out := make([]obj, 0, len(s.cfOrder))
		for _, g := range s.cfOrder {
			if cf, ok := s.customFields[g]; ok {
				out = append(out, cf)
			}
		}
		data(w, out)
	case r.Method == http.MethodPost && path == "/custom_fields":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "cf" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		typ, _ := body.Data["resource_subtype"].(string)
		if typ == "" {
			typ = "text"
		}
		cf := obj{"gid": g, "name": name, "type": typ, "enabled": true}
		s.customFields[g] = cf
		s.cfOrder = append(s.cfOrder, g)
		data(w, cf)
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "projects" && seg[2] == "addCustomFieldSetting":
		if _, ok := s.projects[seg[1]]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		fg, _ := body.Data["custom_field"].(string)
		if fg != "" {
			found := false
			for _, x := range s.projFields[seg[1]] {
				if x == fg {
					found = true
					break
				}
			}
			if !found {
				s.projFields[seg[1]] = append(s.projFields[seg[1]], fg)
			}
		}
		data(w, obj{})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "projects" && seg[2] == "removeCustomFieldSetting":
		if _, ok := s.projects[seg[1]]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		fg, _ := body.Data["custom_field"].(string)
		next := s.projFields[seg[1]][:0]
		for _, x := range s.projFields[seg[1]] {
			if x != fg {
				next = append(next, x)
			}
		}
		s.projFields[seg[1]] = next
		data(w, obj{})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "task_templates" && seg[2] == "instantiateTask":
		// 태스크 템플릿을 찾아 새 작업을 만들고 Job 을 완료 상태로 기록한다.
		var tpl obj
		var projGID string
		for p, list := range s.taskTemplates {
			for _, item := range list {
				if item["gid"] == seg[1] {
					tpl = item
					projGID = p
					break
				}
			}
		}
		if tpl == nil {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		name, _ := body.Data["name"].(string)
		if strings.TrimSpace(name) == "" {
			name, _ = tpl["name"].(string)
		}
		s.nextID++
		newGID := "t" + strconv.Itoa(s.nextID)
		jobGID := "j" + strconv.Itoa(s.nextID)
		t := obj{
			"gid": newGID, "name": name, "completed": false, "resource_subtype": "default_task",
			"assignee": s.users[me], "assignee_section": ref("s1", ""),
			"projects": []obj{}, "memberships": []obj{}, "followers": []obj{s.users[me]},
			"created_at": s.ts(0), "modified_at": s.ts(0), "created_by": s.users[me],
			"notes": "", "html_notes": "<body></body>", "tags": []obj{}, "custom_fields": []obj{}, "dependencies": []obj{},
			"permalink_url": "https://app.asana.com/0/0/" + newGID,
		}
		if p, ok := s.projects[projGID]; ok {
			t["projects"] = []obj{{"gid": projGID, "name": p.name, "color": p.color, "icon": p.icon}}
			var secObj any
			if secs := s.sections[projGID]; len(secs) > 0 {
				secObj = ref(secs[0][0], secs[0][1])
			}
			t["memberships"] = []obj{{"project": ref(projGID, p.name), "section": secObj}}
		}
		s.tasks[newGID] = t
		s.order = append(s.order, newGID)
		s.jobs[jobGID] = newGID
		data(w, obj{"gid": jobGID, "status": "succeeded", "new_task": ref(newGID, name)})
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
		for _, g := range s.projOrder {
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

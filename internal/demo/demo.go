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

type jobRecord struct {
	field string
	item  obj
}

// Server holds the fictional workspace.
type Server struct {
	mu               sync.Mutex
	today            time.Time
	users            map[string]obj
	teams            map[string]*team
	teamOrder        []string
	projects         map[string]*project
	projOrder        []string
	portfolios       map[string]*portfolio
	portOrder        []string
	sections         map[string][][2]string
	tasks            map[string]obj
	order            []string // task gids in creation order
	stories          map[string][]obj
	jobs             map[string]jobRecord
	customFields     map[string]obj
	cfOrder          []string
	projFields       map[string][]string
	taskTemplates    map[string][]obj
	customTypes      map[string]obj
	customStatusOpts map[string]obj
	customStatusType map[string]string // status option gid -> custom type gid
	tags             map[string]obj
	tagOrder         []string
	statusUpdates    map[string][]obj
	attachments      map[string]obj
	attOrder         map[string][]string
	attParent        map[string]string
	goals            map[string]obj
	notifs           []obj
	nextID           int
}

const me = "u1"

func ref(gid, name string) obj { return obj{"gid": gid, "name": name} }

// projRef is a task membership's project: like the real daemon's `memberships.project.{gid,name,color,icon}`,
// it carries the colour and icon so the task pane draws the project's swatch instead of a grey square.
func projRef(gid string, p *project) obj {
	return obj{"gid": gid, "name": p.name, "color": p.color, "icon": p.icon}
}

// New builds the demo data with dates relative to now.
func New() *Server {
	priorityOpts := []obj{
		{"gid": "cfo1", "name": "High", "color": "red", "enabled": true},
		{"gid": "cfo2", "name": "Medium", "color": "yellow-orange", "enabled": true},
		{"gid": "cfo3", "name": "Low", "color": "green", "enabled": true},
	}
	issueStatusOpts := []obj{
		{"gid": "ctso1", "name": "Open", "color": "blue", "enabled": true},
		{"gid": "ctso2", "name": "In progress", "color": "yellow-orange", "enabled": true},
		{"gid": "ctso3", "name": "Resolved", "color": "green", "enabled": true},
	}
	s := &Server{
		today: time.Now(),
		users: map[string]obj{},
		teams: map[string]*team{
			"tm1": {name: "Product", description: "Product design and engineering", visibility: "public", members: []string{"u1", "u2", "u3", "u4"}},
			"tm2": {name: "Marketing", description: "Brand, campaigns, and growth", visibility: "request_to_join", members: []string{"u1", "u5"}},
		},
		teamOrder:  []string{"tm1", "tm2"},
		projects:   map[string]*project{},
		projOrder:  []string{"p1", "p2", "p3"},
		portfolios: map[string]*portfolio{"pf1": {name: "Product Roadmap", color: "dark-purple", owner: me, status: "on_track", items: []string{"p1", "p2"}}},
		portOrder:  []string{"pf1"},
		sections:   map[string][][2]string{},
		tasks:      map[string]obj{},
		stories:    map[string][]obj{},
		jobs:       map[string]jobRecord{},
		customFields: map[string]obj{
			"cf1": {"gid": "cf1", "name": "Priority", "description": "Task priority level", "type": "enum", "enabled": true, "enum_options": priorityOpts},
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
		customTypes: map[string]obj{
			"ct1": {"gid": "ct1", "name": "Issue", "status_options": issueStatusOpts},
		},
		customStatusOpts: map[string]obj{},
		customStatusType: map[string]string{},
		tags: map[string]obj{
			"tg1": {"gid": "tg1", "name": "design", "color": "light-purple"},
			"tg2": {"gid": "tg2", "name": "urgent", "color": "dark-red"},
		},
		tagOrder:      []string{"tg1", "tg2"},
		statusUpdates: map[string][]obj{},
		attachments:   map[string]obj{},
		attOrder:      map[string][]string{},
		attParent:     map[string]string{},
		goals:         map[string]obj{},
		nextID:        9000,
	}
	for _, opt := range issueStatusOpts {
		og := opt["gid"].(string)
		s.customStatusOpts[og] = obj{"gid": og, "name": opt["name"], "color": opt["color"]}
		s.customStatusType[og] = "ct1"
	}
	for _, u := range [][2]string{{"u1", "Alex Morgan"}, {"u2", "Jordan Lee"}, {"u3", "Priya Patel"}, {"u4", "Chen Wei"}, {"u5", "Maria Garcia"}} {
		s.users[u[0]] = obj{"gid": u[0], "name": u[1], "email": strings.ToLower(strings.Fields(u[1])[0]) + "@example.com", "photo": nil}
	}
	for k, v := range defaultProjects {
		cp := v
		cp.owner = "u2"
		cp.dueOn = s.day(30)
		cp.startOn = s.day(-14)
		cp.statusTitle = "Weekly update"
		cp.members = []string{"u1", "u2", "u3", "u4"}
		s.projects[k] = &cp
		if cp.status != "" {
			s.statusUpdates[k] = []obj{{
				"gid":         "su_" + k,
				"status_type": cp.status,
				"title":       cp.statusTitle,
				"text":        "Everything is progressing smoothly.",
				"html_text":   "<body>Everything is progressing smoothly.</body>",
				"created_at":  s.ts(-1),
				"created_by":  s.users["u2"],
			}}
		}
	}
	for k, v := range defaultSections {
		s.sections[k] = append([][2]string(nil), v...)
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
		likePool := []string{"u2", "u3", "u4", "u5"}
		likes := make([]obj, 0, x.likes)
		for i := 0; i < x.likes && i < len(likePool); i++ {
			likes = append(likes, obj{"gid": x.gid + "_lk" + string(rune('1'+i)), "user": s.users[likePool[i]]})
		}
		task := obj{
			"gid": x.gid, "name": x.name, "completed": x.done, "resource_subtype": "default_task",
			"assignee": s.users[x.who], "num_likes": x.likes, "liked": false, "likes": likes, "num_subtasks": x.subs,
			"created_at": s.ts(-10), "modified_at": s.ts(0), "created_by": s.users["u2"],
			"followers": []obj{s.users[x.who]}, "permalink_url": "https://app.asana.com/0/0/" + x.gid,
			"notes": "", "html_notes": "<body></body>", "tags": []obj{}, "custom_fields": []obj{}, "dependencies": []obj{}, "dependents": []obj{},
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
			task["memberships"] = []obj{{"project": projRef(x.proj, p), "section": ref(x.sec, s.sectionName(x.proj, x.sec))}}
		}
		s.tasks[x.gid] = task
		s.order = append(s.order, x.gid)
	}
	t1 := s.tasks["t1"]
	t1["html_notes"] = `<body><h2>Goals</h2><ul><li>Make the <strong>value proposition</strong> obvious above the fold</li><li>Match the new brand palette</li><li>Keep the plan comparison to <em>three</em> columns</li></ul>Check the <a href="https://example.com/design">design file</a> before leaving comments.</body>`
	t1["notes"] = "Goals\nMake the value proposition obvious above the fold\nMatch the new brand palette\nKeep the plan comparison to three columns\nCheck the design file before leaving comments."
	t1["followers"] = []obj{s.users["u1"], s.users["u2"], s.users["u3"]}
	t1["custom_fields"] = []obj{{
		"gid": "cf1", "name": "Priority", "type": "enum", "enabled": true,
		"display_value": "High",
		"enum_value":    obj{"gid": "cfo1", "name": "High", "color": "red", "enabled": true},
		"enum_options":  priorityOpts,
	}}
	t1["tags"] = []obj{s.tags["tg1"]}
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
	// 데모 수신함: 실계정 Notification API 와 동일하게 story.comment_gid 없이 anchor_gid 만 내려오고,
	// story_reaction_added 는 story.text="reacted to your comment" + story.story.gid 만 내려온다.
	if st, ok := s.notifs[0]["story"].(obj); ok {
		st["gid"] = "st2"
		st["anchor_gid"] = "t1"
		st["num_likes"] = 1
		st["liked"] = true
	}
	replyNotif := note("n1r", "t1", "u2", "comment_added", "Agreed, the darker button reads much better on light surfaces.", false, 0)
	if st, ok := replyNotif["story"].(obj); ok {
		st["gid"] = "st2r"
		st["anchor_gid"] = "cm2"
	}
	s.stories["t1"] = append(s.stories["t1"], obj{
		"gid": "st_rx1", "type": "system", "resource_subtype": "story_reaction_added",
		"text": "", "created_at": s.ts(0), "created_by": s.users["u2"],
		"story": obj{"gid": "st3"},
	})
	reactNotif := obj{
		"gid": "n5", "created_at": s.ts(0), "is_read": false, "created_by": s.users["u2"],
		"story": obj{
			"gid": "st_rx1", "text": "", "html_text": "",
			// 실계정 Notification API 처럼 story.story.gid == 자기 자신(st_rx1)
			"story": obj{"gid": "st_rx1"},
		},
		"story_resource_subtype": "story_reaction_added",
		"work_objects":           []obj{{"gid": "t1", "name": s.tasks["t1"]["name"], "resource_type": "task", "projects": s.tasks["t1"]["projects"]}},
	}
	ruleNotif := obj{
		"gid": "n6", "created_at": s.ts(0), "is_read": true, "created_by": nil,
		"story":                  obj{"gid": "ns_rule", "text": "changed Priority to High", "html_text": "<body>changed Priority to High</body>"},
		"story_resource_subtype": "enum_custom_field_changed",
		"work_objects":           []obj{{"gid": "t1", "name": s.tasks["t1"]["name"], "resource_type": "task", "projects": s.tasks["t1"]["projects"]}},
	}
	s.notifs = append([]obj{replyNotif, reactNotif, ruleNotif}, s.notifs...)
	return s
}

type project struct {
	name, color, icon, team, status, statusTitle, privacy, notes, dueOn, startOn, owner string
	archived                                                                            bool
	members                                                                             []string
}

type team struct {
	name, description, visibility string
	members                       []string
}

type portfolio struct {
	name, color, owner, status string
	items                      []string
}

var defaultProjects = map[string]project{
	"p1": {name: "Website relaunch", color: "dark-blue", icon: "rocket", team: "tm1", status: "on_track", privacy: "public_to_workspace"},
	"p2": {name: "Mobile app v2", color: "dark-green", icon: "bug", team: "tm1", status: "at_risk", privacy: "public_to_workspace"},
	"p3": {name: "Q4 campaign", color: "dark-orange", icon: "megaphone", team: "tm2", status: "on_track", privacy: "public_to_workspace"},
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
	if p == nil {
		return obj{"gid": gid}
	}
	members := make([]obj, 0, len(p.members))
	for _, u := range p.members {
		if uo, ok := s.users[u]; ok {
			members = append(members, uo)
		}
	}
	privacy := p.privacy
	if privacy == "" {
		privacy = "public_to_workspace"
	}
	owner := s.users[p.owner]
	if owner == nil && p.owner == "" {
		owner = s.users["u2"]
	}
	var dueOn, startOn any
	if p.dueOn != "" {
		dueOn = p.dueOn
	}
	if p.startOn != "" {
		startOn = p.startOn
	}
	out := obj{"gid": gid, "name": p.name, "color": p.color, "icon": p.icon, "permalink_url": "https://app.asana.com/0/" + gid,
		"notes": p.notes, "owner": owner, "team": ref(p.team, s.teamName(p.team)), "privacy_setting": privacy,
		"archived": p.archived, "members": members, "due_on": dueOn, "start_on": startOn, "modified_at": s.ts(0)}
	if p.status != "" {
		title := p.statusTitle
		if title == "" {
			title = "Weekly update"
		}
		out["current_status_update"] = obj{"status_type": p.status, "title": title}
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

// withParentProjects returns a shallow copy of t whose parent carries the parent's current projects,
// like the real API's parent.projects opt_field (UI "Inherited projects"). Stored objects stay untouched.
func (s *Server) withParentProjects(t obj) obj {
	pg := gidOf(t["parent"])
	if pg == "" {
		return t
	}
	p, ok := s.tasks[pg]
	if !ok {
		return t
	}
	out := make(obj, len(t))
	for k, v := range t {
		out[k] = v
	}
	pr := obj{"gid": pg, "name": p["name"], "projects": []obj{}}
	if ps, ok := p["projects"].([]obj); ok {
		pr["projects"] = ps
	}
	out["parent"] = pr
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
		archivedFilter := q.Get("archived")
		out := []obj{}
		for _, g := range s.projOrder {
			p := s.projects[g]
			if p == nil || p.team != seg[1] {
				continue
			}
			if archivedFilter == "false" && p.archived {
				continue
			}
			if archivedFilter == "true" && !p.archived {
				continue
			}
			out = append(out, s.projectObj(g))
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
		// 워크스페이스 전체 프로젝트 목록을 생성 순으로 돌려준다(archived 필터 지원).
		archivedFilter := q.Get("archived")
		out := make([]obj, 0, len(s.projOrder))
		for _, g := range s.projOrder {
			p := s.projects[g]
			if p == nil {
				continue
			}
			if archivedFilter == "false" && p.archived {
				continue
			}
			if archivedFilter == "true" && !p.archived {
				continue
			}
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
		s.projects[g] = &project{name: name, color: color, icon: icon, team: team, privacy: privacy, notes: notes, owner: me, members: []string{me}}
		s.projOrder = append(s.projOrder, g)
		s.sections[g] = [][2]string{{g + "s1", "To do"}, {g + "s2", "In progress"}, {g + "s3", "Done"}}
		data(w, s.projectObj(g))
	case r.Method == http.MethodPut && len(seg) == 2 && seg[0] == "projects":
		p, ok := s.projects[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		if v, ok := body.Data["name"].(string); ok {
			p.name = v
		}
		if v, ok := body.Data["color"].(string); ok {
			p.color = v
		}
		if v, ok := body.Data["icon"].(string); ok {
			p.icon = v
		}
		if v, ok := body.Data["notes"].(string); ok {
			p.notes = v
		}
		if v, ok := body.Data["archived"].(bool); ok {
			p.archived = v
		}
		if v, ok := body.Data["privacy_setting"].(string); ok {
			p.privacy = v
		}
		if raw, exists := body.Data["due_on"]; exists {
			if raw == nil {
				p.dueOn = ""
			} else if v, ok := raw.(string); ok {
				p.dueOn = v
			}
		}
		if raw, exists := body.Data["start_on"]; exists {
			if raw == nil {
				p.startOn = ""
			} else if v, ok := raw.(string); ok {
				p.startOn = v
			}
		}
		if raw, exists := body.Data["owner"]; exists {
			if raw == nil {
				p.owner = ""
			} else if v, ok := raw.(string); ok {
				if v == "me" {
					v = me
				}
				p.owner = v
			}
		}
		s.syncProjectRefs(seg[1])
		data(w, s.projectObj(seg[1]))
	case r.Method == http.MethodDelete && len(seg) == 2 && seg[0] == "projects":
		pg := seg[1]
		if _, ok := s.projects[pg]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		delete(s.projects, pg)
		delete(s.sections, pg)
		delete(s.projFields, pg)
		delete(s.taskTemplates, pg)
		delete(s.statusUpdates, pg)
		s.projOrder = removeStr(s.projOrder, pg)
		for _, pf := range s.portfolios {
			pf.items = removeStr(pf.items, pg)
		}
		for _, t := range s.tasks {
			s.detachTaskProject(t, pg)
		}
		data(w, obj{})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "projects" && seg[2] == "addMembers":
		p, ok := s.projects[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		for _, ident := range stringList(body.Data["members"]) {
			if ident == "me" {
				ident = me
			}
			uid := s.ensureUser(ident)
			if uid != "" && !containsStr(p.members, uid) {
				p.members = append(p.members, uid)
			}
		}
		data(w, s.projectObj(seg[1]))
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "projects" && seg[2] == "removeMembers":
		p, ok := s.projects[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		drop := map[string]bool{}
		for _, ident := range stringList(body.Data["members"]) {
			if ident == "me" {
				ident = me
			}
			drop[strings.ToLower(strings.TrimSpace(ident))] = true
		}
		next := make([]string, 0, len(p.members))
		for _, m := range p.members {
			email := ""
			if u, ok := s.users[m]; ok {
				email, _ = u["email"].(string)
			}
			if !drop[strings.ToLower(m)] && !drop[strings.ToLower(email)] {
				next = append(next, m)
			}
		}
		p.members = next
		data(w, s.projectObj(seg[1]))
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "projects" && seg[2] == "duplicate":
		orig, ok := s.projects[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		name, _ := body.Data["name"].(string)
		if strings.TrimSpace(name) == "" {
			name = "Copy of " + orig.name
		}
		s.nextID++
		newGID := "p" + strconv.Itoa(s.nextID)
		jobGID := "j" + strconv.Itoa(s.nextID)
		cp := *orig
		cp.name = name
		cp.archived = false
		cp.members = append([]string(nil), orig.members...)
		s.projects[newGID] = &cp
		s.projOrder = append(s.projOrder, newGID)
		if origSecs := s.sections[seg[1]]; len(origSecs) > 0 {
			secs := make([][2]string, 0, len(origSecs))
			for _, sec := range origSecs {
				s.nextID++
				secs = append(secs, [2]string{"sec" + strconv.Itoa(s.nextID), sec[1]})
			}
			s.sections[newGID] = secs
		} else {
			s.sections[newGID] = [][2]string{{newGID + "s1", "To do"}}
		}
		if cfs := s.projFields[seg[1]]; len(cfs) > 0 {
			s.projFields[newGID] = append([]string(nil), cfs...)
		}
		item := ref(newGID, name)
		s.jobs[jobGID] = jobRecord{field: "new_project", item: item}
		data(w, obj{"gid": jobGID, "status": "succeeded", "new_project": item})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "projects" && seg[2] == "saveAsTemplate":
		orig, ok := s.projects[seg[1]]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		name, _ := body.Data["name"].(string)
		if strings.TrimSpace(name) == "" {
			name = orig.name + " template"
		}
		s.nextID++
		tplGID := "pt" + strconv.Itoa(s.nextID)
		jobGID := "j" + strconv.Itoa(s.nextID)
		item := ref(tplGID, name)
		s.jobs[jobGID] = jobRecord{field: "new_project_template", item: item}
		data(w, obj{"gid": jobGID, "status": "succeeded", "new_project_template": item})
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
	case r.Method == http.MethodPut && len(seg) == 2 && seg[0] == "sections":
		projGID, _, ok := s.findSection(seg[1])
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		name, _ := body.Data["name"].(string)
		for i, x := range s.sections[projGID] {
			if x[0] == seg[1] {
				s.sections[projGID][i][1] = name
				break
			}
		}
		for _, t := range s.tasks {
			if gidOf(t["assignee_section"]) == seg[1] {
				t["assignee_section"] = ref(seg[1], name)
			}
			ms, _ := t["memberships"].([]obj)
			for i, m := range ms {
				if gidOf(m["section"]) == seg[1] {
					ms[i]["section"] = ref(seg[1], name)
				}
			}
		}
		data(w, ref(seg[1], name))
	case r.Method == http.MethodDelete && len(seg) == 2 && seg[0] == "sections":
		projGID, _, ok := s.findSection(seg[1])
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		if len(s.sections[projGID]) <= 1 {
			http.Error(w, `{"errors":[{"message":"Cannot delete the last section"}]}`, http.StatusBadRequest)
			return
		}
		for _, t := range s.tasks {
			if projGID == "L1" && gidOf(t["assignee_section"]) == seg[1] && t["parent"] == nil {
				http.Error(w, `{"errors":[{"message":"Section is not empty"}]}`, http.StatusBadRequest)
				return
			}
			ms, _ := t["memberships"].([]obj)
			for _, m := range ms {
				if gidOf(m["section"]) == seg[1] {
					http.Error(w, `{"errors":[{"message":"Section is not empty"}]}`, http.StatusBadRequest)
					return
				}
			}
		}
		list := s.sections[projGID]
		next := make([][2]string, 0, len(list)-1)
		for _, x := range list {
			if x[0] != seg[1] {
				next = append(next, x)
			}
		}
		s.sections[projGID] = next
		data(w, obj{})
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
		// 작업을 지정 섹션에 배치하고 insert_before/insert_after 에 따라 순서를 맞춘다.
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		taskGID, _ := body.Data["task"].(string)
		insBefore, _ := body.Data["insert_before"].(string)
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
				ms = append(ms, obj{"project": projRef(projGID, p), "section": ref(seg[1], secName)})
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
		s.reorderTask(taskGID, insBefore, insAfter)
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
		item := ref(newGID, name)
		s.jobs[jobGID] = jobRecord{field: "new_task", item: item}
		data(w, obj{"gid": jobGID, "status": "succeeded", "new_task": item})
	case get && len(seg) == 2 && seg[0] == "jobs":
		if jr, ok := s.jobs[seg[1]]; ok {
			data(w, obj{"gid": seg[1], "status": "succeeded", jr.field: jr.item})
			return
		}
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
	case get && path == "/user_task_lists/L1/tasks":
		data(w, s.list(func(t obj) bool { return gidOf(t["assignee"]) == me && t["parent"] == nil }))
	case get && len(seg) == 3 && seg[0] == "projects" && seg[2] == "tasks":
		if _, ok := s.projects[seg[1]]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		data(w, s.list(func(t obj) bool { return inProject(t, seg[1]) }))
	case get && len(seg) == 2 && seg[0] == "projects":
		if _, ok := s.projects[seg[1]]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		data(w, s.projectObj(seg[1]))
	case get && len(seg) == 2 && seg[0] == "tasks":
		if t, ok := s.tasks[seg[1]]; ok {
			data(w, s.withParentProjects(t))
			return
		}
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
	case get && len(seg) == 3 && seg[0] == "tasks" && seg[2] == "subtasks":
		subs := s.list(func(t obj) bool { return gidOf(t["parent"]) == seg[1] })
		for i, t := range subs {
			subs[i] = s.withParentProjects(t)
		}
		data(w, subs)
	case get && len(seg) == 3 && seg[0] == "tasks" && seg[2] == "stories":
		data(w, append([]obj{}, s.stories[seg[1]]...))
	case get && len(seg) == 2 && seg[0] == "stories":
		for _, list := range s.stories {
			for _, st := range list {
				if gidOf(st) == seg[1] {
					data(w, st)
					return
				}
			}
		}
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
	case get && path == "/reactions":
		target := q.Get("target")
		emoji := q.Get("emoji_base")
		out := []obj{}
		if target == "st2" {
			liked := true
			for _, st := range s.stories["t1"] {
				if gidOf(st) == "st2" {
					if v, ok := st["liked"].(bool); ok {
						liked = v
					}
				}
			}
			switch emoji {
			case "👍":
				if liked {
					out = append(out, obj{"gid": "rx1", "emoji": "👍", "user": s.users["u1"]})
				}
				out = append(out, obj{"gid": "rx2", "emoji": "👍", "user": s.users["u3"]})
			case "👀":
				out = append(out, obj{"gid": "rx3", "emoji": "👀", "user": s.users["u2"]})
				out = append(out, obj{"gid": "rx4", "emoji": "👀", "user": s.users["u4"]})
			}
		}
		data(w, out)
	case get && path == "/users/me/notifications":
		start := 0
		if off := r.URL.Query().Get("offset"); off != "" {
			if v, err := strconv.Atoi(off); err == nil && v >= 0 {
				start = v
			}
		}
		limit := 50
		if lim := r.URL.Query().Get("limit"); lim != "" {
			if v, err := strconv.Atoi(lim); err == nil && v > 0 && v <= 100 {
				limit = v
			}
		}
		if start > len(s.notifs) {
			start = len(s.notifs)
		}
		end := start + limit
		if end > len(s.notifs) {
			end = len(s.notifs)
		}
		env := obj{"data": s.notifs[start:end]}
		if end < len(s.notifs) {
			env["next_page"] = obj{"offset": strconv.Itoa(end)}
		} else {
			env["next_page"] = nil
		}
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(env)
	case r.Method == http.MethodPost && (path == "/users/me/notifications/markRead" || path == "/users/me/notifications/markUnread"):
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		readVal := path == "/users/me/notifications/markRead"
		byGID := make(map[string]obj, len(s.notifs))
		for _, n := range s.notifs {
			if g, _ := n["gid"].(string); g != "" {
				byGID[g] = n
			}
		}
		failed := []string{}
		for _, g := range stringList(body.Data["notification_gids"]) {
			if n, ok := byGID[g]; ok {
				n["is_read"] = readVal
			} else {
				failed = append(failed, g)
			}
		}
		data(w, obj{"failed_gids": failed})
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
		count, _ := strconv.Atoi(q.Get("count"))
		s.typeahead(w, q.Get("resource_type"), strings.ToLower(q.Get("query")), count)
	case get && path == "/events":
		if q.Get("sync") == "" {
			w.WriteHeader(http.StatusPreconditionFailed)
			_, _ = io.WriteString(w, `{"errors":[{"message":"sync token required"}],"sync":"demo"}`)
			return
		}
		_ = json.NewEncoder(w).Encode(obj{"data": []obj{}, "sync": "demo", "has_more": false})
	case get && path == "/status_updates":
		p := q.Get("parent")
		list := append([]obj{}, s.statusUpdates[p]...)
		data(w, list)
	case r.Method == http.MethodPost && path == "/status_updates":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		parent, _ := body.Data["parent"].(string)
		statusType, _ := body.Data["status_type"].(string)
		title, _ := body.Data["title"].(string)
		text, _ := body.Data["text"].(string)
		htmlText, _ := body.Data["html_text"].(string)
		if htmlText == "" {
			htmlText = "<body>" + text + "</body>"
		}
		if p, ok := s.projects[parent]; ok {
			p.status = statusType
			p.statusTitle = title
		} else if pf, ok := s.portfolios[parent]; ok {
			pf.status = statusType
		}
		s.nextID++
		sg := "su" + strconv.Itoa(s.nextID)
		su := obj{
			"gid":         sg,
			"status_type": statusType,
			"title":       title,
			"text":        text,
			"html_text":   htmlText,
			"created_at":  time.Now().UTC().Format(time.RFC3339Nano),
			"created_by":  s.users[me],
		}
		s.statusUpdates[parent] = append([]obj{su}, s.statusUpdates[parent]...)
		data(w, su)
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
	case get && path == "/attachments":
		data(w, s.attachmentsFor(q.Get("parent")))
	case r.Method == http.MethodPost && path == "/attachments":
		s.handleCreateAttachment(w, r)
	case get && len(seg) == 2 && seg[0] == "attachments":
		if att, ok := s.attachments[seg[1]]; ok {
			data(w, att)
			return
		}
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
	case r.Method == http.MethodDelete && len(seg) == 2 && seg[0] == "attachments":
		g := seg[1]
		if _, ok := s.attachments[g]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		parent := s.attParent[g]
		delete(s.attachments, g)
		delete(s.attParent, g)
		if parent != "" {
			s.attOrder[parent] = removeStr(s.attOrder[parent], g)
		}
		data(w, obj{})
	case get && path == "/custom_types":
		out := make([]obj, 0, len(s.customTypes))
		keys := make([]string, 0, len(s.customTypes))
		for k := range s.customTypes {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		for _, k := range keys {
			out = append(out, s.customTypes[k])
		}
		data(w, out)
	case get && len(seg) == 2 && seg[0] == "custom_types":
		if ct, ok := s.customTypes[seg[1]]; ok {
			data(w, ct)
			return
		}
		data(w, obj{"gid": seg[1], "name": "", "status_options": []obj{}})
	case r.Method == http.MethodPost && path == "/tags":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "tg" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		color, _ := body.Data["color"].(string)
		if color == "" {
			color = "light-blue"
		}
		tg := obj{"gid": g, "name": name, "color": color}
		s.tags[g] = tg
		s.tagOrder = append(s.tagOrder, g)
		data(w, tg)
	case r.Method == http.MethodPost && path == "/goals":
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		s.nextID++
		g := "gl" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		ws, _ := body.Data["workspace"].(string)
		if ws == "" {
			ws = "w1"
		}
		goal := obj{"gid": g, "name": name, "workspace": ref(ws, "Acme Inc."), "owner": s.users[me]}
		s.goals[g] = goal
		data(w, goal)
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
		s.patchTask(t, body.Data)
		data(w, t)
	case r.Method == http.MethodDelete && len(seg) == 2 && seg[0] == "tasks":
		gid := seg[1]
		if _, ok := s.tasks[gid]; !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		s.deleteTask(gid)
		data(w, obj{})
	case r.Method == http.MethodPost && len(seg) == 3 && seg[0] == "tasks" && isTaskRelationOp(seg[2]):
		s.handleTaskRelation(w, r, seg[1], seg[2])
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
		var parent obj
		if len(seg) == 3 {
			parent = s.tasks[seg[1]]
			if parent == nil {
				http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
				return
			}
		}
		s.nextID++
		g := "t" + strconv.Itoa(s.nextID)
		name, _ := body.Data["name"].(string)
		notes, _ := body.Data["notes"].(string)
		htmlNotes, _ := body.Data["html_notes"].(string)
		if htmlNotes == "" {
			if notes != "" {
				htmlNotes = "<body>" + notes + "</body>"
			} else {
				htmlNotes = "<body></body>"
			}
		}
		subtype := "default_task"
		if st, _ := body.Data["resource_subtype"].(string); st != "" {
			subtype = st
		}
		t := obj{
			"gid": g, "name": name, "completed": false, "resource_subtype": subtype,
			"projects": []obj{}, "memberships": []obj{}, "followers": []obj{s.users[me]},
			"tags": []obj{}, "custom_fields": []obj{}, "dependencies": []obj{}, "dependents": []obj{},
			"created_at": s.ts(0), "modified_at": s.ts(0), "created_by": s.users[me],
			"notes": notes, "html_notes": htmlNotes, "permalink_url": "https://app.asana.com/0/0/" + g,
		}
		if subtype == "approval" {
			t["approval_status"] = "pending"
		}
		if dueOn, _ := body.Data["due_on"].(string); dueOn != "" {
			t["due_on"] = dueOn
		}
		if dueAt, _ := body.Data["due_at"].(string); dueAt != "" {
			t["due_at"] = dueAt
		}
		if startOn, _ := body.Data["start_on"].(string); startOn != "" {
			t["start_on"] = startOn
		}
		ps, ms := []obj{}, []obj{}
		seenProj := map[string]bool{}
		if rawMemberships, ok := body.Data["memberships"].([]any); ok {
			for _, rm := range rawMemberships {
				m, _ := rm.(map[string]any)
				pg, _ := m["project"].(string)
				sg, _ := m["section"].(string)
				if p, ok := s.projects[pg]; ok {
					if !seenProj[pg] {
						seenProj[pg] = true
						ps = append(ps, obj{"gid": pg, "name": p.name, "color": p.color, "icon": p.icon})
					}
					var secObj any
					if sg != "" {
						secObj = ref(sg, s.sectionName(pg, sg))
					} else if secs := s.sections[pg]; len(secs) > 0 {
						secObj = ref(secs[0][0], secs[0][1])
					}
					ms = append(ms, obj{"project": projRef(pg, p), "section": secObj})
				}
			}
		}
		if rawProjs, ok := body.Data["projects"].([]any); ok {
			for _, rp := range rawProjs {
				pg, _ := rp.(string)
				if seenProj[pg] {
					continue
				}
				if p, ok := s.projects[pg]; ok {
					seenProj[pg] = true
					ps = append(ps, obj{"gid": pg, "name": p.name, "color": p.color, "icon": p.icon})
					var secObj any
					if secs := s.sections[pg]; len(secs) > 0 {
						secObj = ref(secs[0][0], secs[0][1])
					}
					ms = append(ms, obj{"project": projRef(pg, p), "section": secObj})
				}
			}
		}
		t["projects"] = ps
		t["memberships"] = ms
		if rawAssignee, hasAssignee := body.Data["assignee"]; hasAssignee {
			s.setTaskAssignee(t, rawAssignee, len(seg) == 3)
		} else if len(ps) == 0 && len(seg) != 3 {
			t["assignee"] = s.users[me]
			t["assignee_section"] = ref("s1", "")
		} else {
			t["assignee"] = nil
		}
		if parent != nil {
			parentName, _ := parent["name"].(string)
			t["parent"] = ref(seg[1], parentName)
			delete(t, "assignee_section")
			if n, ok := parent["num_subtasks"].(int); ok {
				parent["num_subtasks"] = n + 1
			} else {
				parent["num_subtasks"] = 1
			}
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
			"notes": "", "html_notes": "<body></body>", "tags": []obj{}, "custom_fields": []obj{}, "dependencies": []obj{}, "dependents": []obj{},
			"permalink_url": "https://app.asana.com/0/0/" + newGID,
		}
		if p, ok := s.projects[projGID]; ok {
			t["projects"] = []obj{{"gid": projGID, "name": p.name, "color": p.color, "icon": p.icon}}
			var secObj any
			if secs := s.sections[projGID]; len(secs) > 0 {
				secObj = ref(secs[0][0], secs[0][1])
			}
			t["memberships"] = []obj{{"project": projRef(projGID, p), "section": secObj}}
		}
		s.tasks[newGID] = t
		s.order = append(s.order, newGID)
		item := ref(newGID, name)
		s.jobs[jobGID] = jobRecord{field: "new_task", item: item}
		data(w, obj{"gid": jobGID, "status": "succeeded", "new_task": item})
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

func (s *Server) typeahead(w http.ResponseWriter, kind, query string, count int) {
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
			if p := s.projects[g]; p != nil && !p.archived && match(p.name) {
				out = append(out, s.projectObj(g))
			}
		}
	case "tag":
		for _, g := range s.tagOrder {
			if tg, ok := s.tags[g]; ok && match(tg["name"].(string)) {
				out = append(out, tg)
			}
		}
	default:
		out = s.list(func(t obj) bool { return t["parent"] == nil && match(t["name"].(string)) })
	}
	if count > 0 && len(out) > count {
		out = out[:count]
	}
	data(w, out)
}

// batch answers the row-count actions (GET /tasks/{gid}, …/stories, /attachments, …/subtasks).
func (s *Server) batch(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Data struct {
			Actions []struct {
				RelativePath string `json:"relative_path"`
				Data         obj    `json:"data"`
			} `json:"actions"`
		} `json:"data"`
	}
	_ = json.NewDecoder(r.Body).Decode(&body)
	out := []obj{}
	for _, a := range body.Data.Actions {
		seg := strings.Split(strings.TrimPrefix(a.RelativePath, "/"), "/")
		var v any = []obj{}
		switch {
		case a.RelativePath == "/attachments":
			parent, _ := a.Data["parent"].(string)
			v = s.attachmentsFor(parent)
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

func cloneObj(src obj) obj {
	if src == nil {
		return nil
	}
	dst := make(obj, len(src))
	for k, v := range src {
		dst[k] = v
	}
	return dst
}

func containsStr(list []string, target string) bool {
	for _, x := range list {
		if x == target {
			return true
		}
	}
	return false
}

func removeStr(list []string, target string) []string {
	out := make([]string, 0, len(list))
	for _, x := range list {
		if x != target {
			out = append(out, x)
		}
	}
	return out
}

func stringList(v any) []string {
	switch x := v.(type) {
	case []any:
		out := make([]string, 0, len(x))
		for _, item := range x {
			if s, ok := item.(string); ok && strings.TrimSpace(s) != "" {
				out = append(out, strings.TrimSpace(s))
			}
		}
		return out
	case []string:
		out := make([]string, 0, len(x))
		for _, s := range x {
			if strings.TrimSpace(s) != "" {
				out = append(out, strings.TrimSpace(s))
			}
		}
		return out
	case string:
		var out []string
		for _, part := range strings.Split(x, ",") {
			if p := strings.TrimSpace(part); p != "" {
				out = append(out, p)
			}
		}
		return out
	}
	return nil
}

func toFloat(v any) (float64, bool) {
	switch x := v.(type) {
	case float64:
		return x, true
	case int:
		return float64(x), true
	case string:
		n, err := strconv.ParseFloat(strings.TrimSpace(x), 64)
		return n, err == nil
	}
	return 0, false
}

func taskLinkObj(t obj) obj {
	name, _ := t["name"].(string)
	done, _ := t["completed"].(bool)
	return obj{"gid": t["gid"], "name": name, "completed": done}
}

func (s *Server) syncProjectRefs(projGID string) {
	p := s.projects[projGID]
	if p == nil {
		return
	}
	for _, t := range s.tasks {
		ps, _ := t["projects"].([]obj)
		for i, pr := range ps {
			if gidOf(pr) == projGID {
				ps[i] = obj{"gid": projGID, "name": p.name, "color": p.color, "icon": p.icon}
			}
		}
		ms, _ := t["memberships"].([]obj)
		for i, m := range ms {
			if gidOf(m["project"]) == projGID {
				ms[i]["project"] = ref(projGID, p.name)
			}
		}
	}
}

func (s *Server) detachTaskProject(t obj, projGID string) {
	ps, _ := t["projects"].([]obj)
	nextP := make([]obj, 0, len(ps))
	for _, pr := range ps {
		if gidOf(pr) != projGID {
			nextP = append(nextP, pr)
		}
	}
	t["projects"] = nextP
	ms, _ := t["memberships"].([]obj)
	nextM := make([]obj, 0, len(ms))
	for _, m := range ms {
		if gidOf(m["project"]) != projGID {
			nextM = append(nextM, m)
		}
	}
	t["memberships"] = nextM
}

func (s *Server) reorderTask(taskGID, insBefore, insAfter string) {
	if insBefore == taskGID || insAfter == taskGID {
		return
	}
	next := make([]string, 0, len(s.order))
	for _, g := range s.order {
		if g != taskGID {
			next = append(next, g)
		}
	}
	if insBefore == "" && insAfter == "" {
		s.order = append([]string{taskGID}, next...)
		return
	}
	placed := false
	for i, g := range next {
		if insBefore != "" && g == insBefore {
			next = append(next[:i:i], append([]string{taskGID}, next[i:]...)...)
			placed = true
			break
		}
		if insAfter != "" && g == insAfter {
			next = append(next[:i+1:i+1], append([]string{taskGID}, next[i+1:]...)...)
			placed = true
			break
		}
	}
	if !placed {
		next = append(next, taskGID)
	}
	s.order = next
}

func (s *Server) setTaskAssignee(t obj, raw any, isSubtask bool) {
	if raw == nil {
		t["assignee"] = nil
		delete(t, "assignee_section")
		return
	}
	switch v := raw.(type) {
	case string:
		gid := strings.TrimSpace(v)
		if gid == "" {
			t["assignee"] = nil
			delete(t, "assignee_section")
			return
		}
		if gid == "me" {
			gid = me
		}
		if u, ok := s.users[gid]; ok {
			t["assignee"] = u
		} else {
			t["assignee"] = obj{"gid": gid, "name": gid, "photo": nil}
		}
		if gid == me && !isSubtask {
			if t["assignee_section"] == nil {
				t["assignee_section"] = ref("s1", "")
			}
		} else {
			delete(t, "assignee_section")
		}
	case map[string]any:
		t["assignee"] = v
	}
}

func (s *Server) patchTask(t, d obj) {
	for k, v := range d {
		switch k {
		case "assignee":
			s.setTaskAssignee(t, v, t["parent"] != nil)
		case "completed":
			done, _ := v.(bool)
			t["completed"] = done
			if done {
				t["completed_at"] = s.ts(0)
			} else {
				t["completed_at"] = nil
			}
		case "custom_type_status_option":
			if v == nil {
				t["custom_type_status_option"] = nil
				continue
			}
			switch opt := v.(type) {
			case string:
				og := strings.TrimSpace(opt)
				if og == "" {
					t["custom_type_status_option"] = nil
				} else if known, ok := s.customStatusOpts[og]; ok {
					t["custom_type_status_option"] = cloneObj(known)
					if t["custom_type"] == nil {
						if ctGID := s.customStatusType[og]; ctGID != "" {
							if ct := s.customTypes[ctGID]; ct != nil {
								name, _ := ct["name"].(string)
								t["custom_type"] = ref(ctGID, name)
							}
						}
					}
				} else {
					t["custom_type_status_option"] = obj{"gid": og, "name": og, "color": ""}
				}
			case map[string]any:
				t["custom_type_status_option"] = opt
			}
		case "custom_fields":
			if cfMap, ok := v.(map[string]any); ok {
				s.applyCustomFields(t, cfMap)
			}
		case "liked":
			if l, ok := v.(bool); ok && l != (t["liked"] == true) {
				n, _ := t["num_likes"].(int)
				cur, _ := t["likes"].([]obj)
				if l {
					n++
					cur = append(cur, obj{"gid": "lk_me", "user": s.users[me]})
				} else {
					if n > 0 {
						n--
					}
					filtered := cur[:0]
					for _, item := range cur {
						if gidOf(item["user"]) != me {
							filtered = append(filtered, item)
						}
					}
					cur = filtered
				}
				t["liked"], t["num_likes"], t["likes"] = l, n, cur
			}
		default:
			t[k] = v
			if k == "resource_subtype" && v == "approval" {
				if as, _ := t["approval_status"].(string); as == "" {
					t["approval_status"] = "pending"
				}
			}
		}
	}
	t["modified_at"] = time.Now().UTC().Format(time.RFC3339Nano)
}

func (s *Server) applyCustomFields(t obj, updates map[string]any) {
	cfs, _ := t["custom_fields"].([]obj)
	keys := make([]string, 0, len(updates))
	for k := range updates {
		keys = append(keys, k)
	}
	sort.Strings(keys)

	findEnumOpt := func(cf obj, fg, optGID string) obj {
		if opts, ok := cf["enum_options"].([]obj); ok {
			for _, o := range opts {
				if gidOf(o) == optGID {
					return o
				}
			}
		}
		if def, ok := s.customFields[fg]; ok {
			if opts, ok := def["enum_options"].([]obj); ok {
				for _, o := range opts {
					if gidOf(o) == optGID {
						return o
					}
				}
			}
		}
		return nil
	}

	for _, fg := range keys {
		val := updates[fg]
		var target obj
		for _, cf := range cfs {
			if gidOf(cf) == fg {
				target = cf
				break
			}
		}
		if target == nil {
			if def, ok := s.customFields[fg]; ok {
				target = cloneObj(def)
			} else {
				typ := "text"
				if _, ok := val.(float64); ok {
					typ = "number"
				} else if _, ok := val.(map[string]any); ok {
					typ = "date"
				} else if _, ok := val.([]any); ok {
					typ = "multi_enum"
				}
				target = obj{"gid": fg, "name": fg, "type": typ, "enabled": true}
			}
			cfs = append(cfs, target)
		}
		typ, _ := target["type"].(string)
		switch typ {
		case "enum":
			if val == nil || val == "" {
				target["enum_value"] = nil
				target["display_value"] = nil
			} else if optGID, ok := val.(string); ok {
				if opt := findEnumOpt(target, fg, optGID); opt != nil {
					target["enum_value"] = cloneObj(opt)
					target["display_value"] = opt["name"]
				} else {
					target["enum_value"] = obj{"gid": optGID, "name": optGID}
					target["display_value"] = optGID
				}
			}
		case "multi_enum":
			gids := stringList(val)
			vals := make([]obj, 0, len(gids))
			names := make([]string, 0, len(gids))
			for _, og := range gids {
				if opt := findEnumOpt(target, fg, og); opt != nil {
					vals = append(vals, cloneObj(opt))
					if n, _ := opt["name"].(string); n != "" {
						names = append(names, n)
					}
				} else {
					vals = append(vals, obj{"gid": og, "name": og})
					names = append(names, og)
				}
			}
			target["multi_enum_values"] = vals
			if len(names) > 0 {
				target["display_value"] = strings.Join(names, ", ")
			} else {
				target["display_value"] = nil
			}
		case "number":
			if val == nil || val == "" {
				target["number_value"] = nil
				target["display_value"] = nil
			} else if n, ok := toFloat(val); ok {
				target["number_value"] = n
				target["display_value"] = strconv.FormatFloat(n, 'f', -1, 64)
			}
		case "date":
			dateStr := ""
			switch d := val.(type) {
			case string:
				dateStr = strings.TrimSpace(d)
			case map[string]any:
				if ds, ok := d["date"].(string); ok {
					dateStr = strings.TrimSpace(ds)
				}
			}
			if dateStr == "" {
				target["date_value"] = nil
				target["display_value"] = nil
			} else {
				target["date_value"] = obj{"date": dateStr}
				target["display_value"] = dateStr
			}
		default:
			if val == nil || val == "" {
				target["text_value"] = nil
				target["display_value"] = nil
			} else if str, ok := val.(string); ok {
				target["text_value"] = str
				target["display_value"] = str
			}
		}
	}
	t["custom_fields"] = cfs
}

func (s *Server) deleteTask(gid string) {
	t := s.tasks[gid]
	if t == nil {
		return
	}
	if parentGID := gidOf(t["parent"]); parentGID != "" {
		if pt := s.tasks[parentGID]; pt != nil {
			if n, ok := pt["num_subtasks"].(int); ok && n > 0 {
				pt["num_subtasks"] = n - 1
			}
		}
	}
	delete(s.tasks, gid)
	delete(s.stories, gid)
	s.order = removeStr(s.order, gid)
	for _, ag := range s.attOrder[gid] {
		delete(s.attachments, ag)
		delete(s.attParent, ag)
	}
	delete(s.attOrder, gid)
	// 다른 작업의 종속성·하위 작업 정리
	var subToDelete []string
	for otherGID, other := range s.tasks {
		if gidOf(other["parent"]) == gid {
			ps, _ := other["projects"].([]obj)
			if len(ps) == 0 {
				subToDelete = append(subToDelete, otherGID)
				continue
			}
		}
		for _, field := range []string{"dependencies", "dependents"} {
			links, _ := other[field].([]obj)
			if len(links) == 0 {
				continue
			}
			next := make([]obj, 0, len(links))
			for _, lk := range links {
				if gidOf(lk) != gid {
					next = append(next, lk)
				}
			}
			other[field] = next
		}
	}
	for _, sg := range subToDelete {
		s.deleteTask(sg)
	}
}

func isTaskRelationOp(op string) bool {
	switch op {
	case "addProject", "removeProject",
		"addTag", "removeTag",
		"addDependencies", "removeDependencies",
		"addDependents", "removeDependents",
		"addFollowers", "removeFollowers":
		return true
	}
	return false
}

func (s *Server) handleTaskRelation(w http.ResponseWriter, r *http.Request, taskGID, op string) {
	t := s.tasks[taskGID]
	if t == nil {
		http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
		return
	}
	var body struct{ Data obj }
	_ = json.NewDecoder(r.Body).Decode(&body)
	switch op {
	case "addProject":
		pg, _ := body.Data["project"].(string)
		p, ok := s.projects[pg]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		secGID, _ := body.Data["section"].(string)
		ps, _ := t["projects"].([]obj)
		hasProj := false
		for _, pr := range ps {
			if gidOf(pr) == pg {
				hasProj = true
				break
			}
		}
		if !hasProj {
			t["projects"] = append(ps, obj{"gid": pg, "name": p.name, "color": p.color, "icon": p.icon})
		}
		ms, _ := t["memberships"].([]obj)
		var secObj any
		if secGID != "" {
			secObj = ref(secGID, s.sectionName(pg, secGID))
		} else if secs := s.sections[pg]; len(secs) > 0 {
			secObj = ref(secs[0][0], secs[0][1])
		}
		foundMem := false
		for i, m := range ms {
			if gidOf(m["project"]) == pg {
				if secGID != "" {
					ms[i]["section"] = secObj
				}
				foundMem = true
				break
			}
		}
		if !foundMem {
			ms = append(ms, obj{"project": projRef(pg, p), "section": secObj})
		}
		t["memberships"] = ms
	case "removeProject":
		pg, _ := body.Data["project"].(string)
		s.detachTaskProject(t, pg)
	case "addTag":
		tgGID, _ := body.Data["tag"].(string)
		tg, ok := s.tags[tgGID]
		if !ok {
			http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
			return
		}
		tags, _ := t["tags"].([]obj)
		exists := false
		for _, existing := range tags {
			if gidOf(existing) == tgGID {
				exists = true
				break
			}
		}
		if !exists {
			t["tags"] = append(tags, tg)
		}
	case "removeTag":
		tgGID, _ := body.Data["tag"].(string)
		tags, _ := t["tags"].([]obj)
		next := make([]obj, 0, len(tags))
		for _, existing := range tags {
			if gidOf(existing) != tgGID {
				next = append(next, existing)
			}
		}
		t["tags"] = next
	case "addDependencies":
		s.addTaskLinks(t, "dependencies", "dependents", stringList(body.Data["dependencies"]))
	case "removeDependencies":
		s.removeTaskLinks(t, "dependencies", "dependents", stringList(body.Data["dependencies"]))
	case "addDependents":
		s.addTaskLinks(t, "dependents", "dependencies", stringList(body.Data["dependents"]))
	case "removeDependents":
		s.removeTaskLinks(t, "dependents", "dependencies", stringList(body.Data["dependents"]))
	case "addFollowers":
		followers, _ := t["followers"].([]obj)
		for _, ident := range stringList(body.Data["followers"]) {
			if ident == "me" {
				ident = me
			}
			uid := s.ensureUser(ident)
			if uid == "" {
				continue
			}
			exists := false
			for _, f := range followers {
				if gidOf(f) == uid {
					exists = true
					break
				}
			}
			if !exists {
				followers = append(followers, s.users[uid])
			}
		}
		t["followers"] = followers
	case "removeFollowers":
		drop := map[string]bool{}
		for _, ident := range stringList(body.Data["followers"]) {
			if ident == "me" {
				ident = me
			}
			drop[strings.ToLower(strings.TrimSpace(ident))] = true
		}
		followers, _ := t["followers"].([]obj)
		next := make([]obj, 0, len(followers))
		for _, f := range followers {
			g := strings.ToLower(gidOf(f))
			email, _ := f["email"].(string)
			if !drop[g] && !drop[strings.ToLower(email)] {
				next = append(next, f)
			}
		}
		t["followers"] = next
	}
	t["modified_at"] = time.Now().UTC().Format(time.RFC3339Nano)
	data(w, obj{})
}

func (s *Server) addTaskLinks(t obj, selfField, otherField string, targets []string) {
	selfGID := gidOf(t)
	links, _ := t[selfField].([]obj)
	for _, targetGID := range targets {
		if targetGID == "" || targetGID == selfGID {
			continue
		}
		other := s.tasks[targetGID]
		if other == nil {
			continue
		}
		exists := false
		for _, lk := range links {
			if gidOf(lk) == targetGID {
				exists = true
				break
			}
		}
		if !exists {
			links = append(links, taskLinkObj(other))
		}
		rev, _ := other[otherField].([]obj)
		revExists := false
		for _, lk := range rev {
			if gidOf(lk) == selfGID {
				revExists = true
				break
			}
		}
		if !revExists {
			other[otherField] = append(rev, taskLinkObj(t))
		}
	}
	t[selfField] = links
}

func (s *Server) removeTaskLinks(t obj, selfField, otherField string, targets []string) {
	selfGID := gidOf(t)
	drop := map[string]bool{}
	for _, g := range targets {
		drop[g] = true
	}
	links, _ := t[selfField].([]obj)
	next := make([]obj, 0, len(links))
	for _, lk := range links {
		if !drop[gidOf(lk)] {
			next = append(next, lk)
		}
	}
	t[selfField] = next
	for g := range drop {
		other := s.tasks[g]
		if other == nil {
			continue
		}
		rev, _ := other[otherField].([]obj)
		nextRev := make([]obj, 0, len(rev))
		for _, lk := range rev {
			if gidOf(lk) != selfGID {
				nextRev = append(nextRev, lk)
			}
		}
		other[otherField] = nextRev
	}
}

func (s *Server) attachmentsFor(parent string) []obj {
	gids := s.attOrder[parent]
	out := make([]obj, 0, len(gids))
	for _, g := range gids {
		if att, ok := s.attachments[g]; ok {
			out = append(out, att)
		}
	}
	return out
}

func (s *Server) handleCreateAttachment(w http.ResponseWriter, r *http.Request) {
	var parent, name string
	var size int64
	if strings.HasPrefix(r.Header.Get("Content-Type"), "multipart/form-data") {
		if err := r.ParseMultipartForm(32 << 20); err != nil {
			http.Error(w, `{"errors":[{"message":"invalid multipart form"}]}`, http.StatusBadRequest)
			return
		}
		defer func() {
			if r.MultipartForm != nil {
				_ = r.MultipartForm.RemoveAll()
			}
		}()
		parent = strings.TrimSpace(r.FormValue("parent"))
		name = strings.TrimSpace(r.FormValue("name"))
		if f, hdr, err := r.FormFile("file"); err == nil {
			n, _ := io.Copy(io.Discard, f)
			_ = f.Close()
			size = n
			if hdr != nil && hdr.Filename != "" {
				name = hdr.Filename
			}
		}
	} else {
		var body struct{ Data obj }
		_ = json.NewDecoder(r.Body).Decode(&body)
		parent, _ = body.Data["parent"].(string)
		name, _ = body.Data["name"].(string)
		if n, ok := toFloat(body.Data["size"]); ok {
			size = int64(n)
		}
	}
	if parent != "" {
		if s.tasks[parent] == nil {
			if _, ok := s.projects[parent]; !ok {
				http.Error(w, `{"errors":[{"message":"Not found"}]}`, 404)
				return
			}
		}
	}
	if name == "" {
		name = "attachment.bin"
	}
	s.nextID++
	g := "att" + strconv.Itoa(s.nextID)
	att := obj{
		"gid":          g,
		"name":         name,
		"host":         "asana",
		"view_url":     "https://app.asana.com/0/0/" + g,
		"download_url": "",
		"created_at":   time.Now().UTC().Format(time.RFC3339Nano),
		"size":         size,
	}
	s.attachments[g] = att
	if parent != "" {
		s.attParent[g] = parent
		s.attOrder[parent] = append(s.attOrder[parent], g)
	}
	data(w, att)
}

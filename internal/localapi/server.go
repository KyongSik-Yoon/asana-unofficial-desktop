// Package localapi serves docs/IPC.md over a Unix-domain socket.
package localapi

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"time"

	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/asana"
)

const (
	taskRowFields = "gid,name,completed,completed_at,due_on,due_at,start_on,resource_subtype," +
		"assignee.gid,assignee.name,assignee.photo.image_60x60,assignee_section.gid," +
		"projects.gid,projects.name,projects.color,projects.icon,num_subtasks,num_likes,liked,parent.gid,parent.name," +
		"memberships.project.gid,memberships.section.gid," +
		"custom_type.gid,custom_type_status_option.name,custom_type_status_option.color,followers.gid,followers.name,followers.photo.image_60x60," +
		"created_at,modified_at,created_by.gid,created_by.name,created_by.photo.image_60x60"
	taskDetailFields = taskRowFields + ",notes,html_notes,approval_status," +
		"permalink_url,custom_type.name," +
		"memberships.project.name,memberships.project.color,memberships.project.icon,memberships.section.name," +
		"tags.gid,tags.name,custom_fields.gid,custom_fields.name,custom_fields.type,custom_fields.display_value," +
		"custom_fields.enum_value.color,dependencies.gid,dependencies.name"
	storyFields = "gid,type,resource_subtype,text,html_text,created_at,created_by.gid,created_by.name," +
		"created_by.photo.image_60x60,num_likes,liked,is_pinned,is_editable,is_edited,permalink_url," +
		"reaction_summary.emoji_base,reaction_summary.count,reaction_summary.reacted"
	notifFields = "created_at,is_read,created_by.gid,created_by.name,created_by.photo.image_60x60,story.gid," +
		"story.text,story.html_text,story_resource_subtype,work_objects.gid,work_objects.name,work_objects.resource_type," +
		"work_objects.projects.name,work_objects.projects.color,work_objects.projects.icon"

	maxListItems    = 500
	recentCompleted = 7 * 24 * time.Hour

	attachmentFields = "name,host,view_url,download_url,created_at,size"
	projectFields    = "gid,name,color,icon,permalink_url,notes,due_on,start_on,owner.name,owner.photo.image_60x60,team.name," +
		"privacy_setting,members.name,members.photo.image_60x60,current_status_update.status_type,current_status_update.title"
	maxUploadBytes = 100 << 20 // Asana: 100MB per file
)

// Server implements the IPC contract.
type Server struct {
	ac        *asana.Client // nil when no token was found
	workspace string        // preferred workspace gid from config ("" = first)
	me        *ttlMap[*Me]
	sidebar   *ttlMap[*Sidebar]
	myTasks   *ttlMap[*MyTasks]
	project   *ttlMap[*ProjectView]
	task      *ttlMap[*TaskDetail]
	inbox     *ttlMap[[]Notification]
	assigned  *ttlMap[[]TaskRow]
	// taskProjects: 수신함 카드 위 프로젝트 이름(알림은 work_objects.projects 를 비워 준다)
	taskProjects *ttlMap[[]ProjectRef]
	// counts: 목록 행의 댓글·첨부·미완료 하위 작업 수(작업별 10분 캐시)
	counts      *ttlMap[Counts]
	typeahead   *ttlMap[*Typeahead]
	listGIDs    *ttlMap[string]
	customTypes *ttlMap[[]string]
	images      *imageCache
	imgSF       singleflightGroup[cachedImage]
	imgClient   *http.Client
	hub         *hub
	quit        chan struct{}
	quitOnce    sync.Once
	eventsEvery time.Duration
	sigEvery    time.Duration
	heartbeat   time.Duration
	dupTimeout  time.Duration // max wait for a duplicate-task job
	dupBackoff  time.Duration // first job poll interval (grows x1.5 up to dupBackoffMax)
}

type cachedImage struct {
	data []byte
	ct   string
}

// New builds a Server. ac may be nil (unauthenticated: /health works, /v1 returns 401).
func New(ac *asana.Client, workspaceGID string) *Server {
	s := &Server{
		ac: ac, workspace: workspaceGID,
		me:           newTTLMap[*Me](10 * time.Minute),
		sidebar:      newTTLMap[*Sidebar](5 * time.Minute),
		myTasks:      newTTLMap[*MyTasks](30 * time.Second),
		project:      newTTLMap[*ProjectView](30 * time.Second),
		task:         newTTLMap[*TaskDetail](15 * time.Second),
		assigned:     newTTLMap[[]TaskRow](60 * time.Second),
		taskProjects: newTTLMap[[]ProjectRef](10 * time.Minute),
		counts:       newTTLMap[Counts](10 * time.Minute),
		inbox:        newTTLMap[[]Notification](30 * time.Second),
		typeahead:    newTTLMap[*Typeahead](typeaheadTTL),
		listGIDs:     newTTLMap[string](10 * time.Minute),
		customTypes:  newTTLMap[[]string](customTypeTTL),
		images:       newImageCache(32 << 20),
		quit:         make(chan struct{}),
		eventsEvery:  15 * time.Second,
		sigEvery:     60 * time.Second,
		heartbeat:    25 * time.Second,
		dupTimeout:   10 * time.Second,
		dupBackoff:   300 * time.Millisecond,
	}
	s.imgClient = &http.Client{
		Timeout: 20 * time.Second,
		CheckRedirect: func(req *http.Request, via []*http.Request) error {
			if len(via) >= 3 {
				return errors.New("too many redirects")
			}
			if _, ok := imageURLAllowed(req.URL.String()); !ok {
				return errors.New("redirect to disallowed host")
			}
			return nil
		},
	}
	s.hub = newHub(s)
	return s
}

// Handler returns the HTTP handler.
func (s *Server) Handler() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /health", s.handleHealth)
	v1 := func(pattern string, h http.HandlerFunc) {
		mux.HandleFunc(pattern, func(w http.ResponseWriter, r *http.Request) {
			if s.ac == nil {
				writeJSON(w, http.StatusUnauthorized, errBody{"no asana token configured", http.StatusUnauthorized})
				return
			}
			h(w, r)
		})
	}
	v1("GET /v1/me", s.handleMe)
	v1("GET /v1/sidebar", s.handleSidebar)
	v1("GET /v1/my-tasks", s.handleMyTasks)
	v1("GET /v1/counts", s.handleCounts)
	v1("GET /v1/assigned-by-me", s.handleAssignedByMe)
	v1("GET /v1/projects/{gid}", s.handleProject)
	v1("GET /v1/tasks/{gid}", s.handleTask)
	v1("PATCH /v1/tasks/{gid}", s.handlePatchTask)
	v1("DELETE /v1/tasks/{gid}", s.handleDeleteTask)
	v1("POST /v1/tasks", s.handleCreateTask)
	v1("POST /v1/tasks/{gid}/move", s.handleMoveTask)
	v1("POST /v1/tasks/{gid}/subtasks", s.handleCreateSubtask)
	v1("POST /v1/tasks/{gid}/attachments", s.handleUpload)
	v1("DELETE /v1/attachments/{gid}", s.handleDeleteAttachment)
	v1("PATCH /v1/stories/{gid}", s.handlePatchStory)
	v1("DELETE /v1/stories/{gid}", s.handleDeleteStory)
	v1("POST /v1/tasks/{gid}/rel/{rel}", s.handleTaskRelation)
	v1("DELETE /v1/tasks/{gid}/rel/{rel}/{other}", s.handleTaskRelation)
	v1("POST /v1/sections", s.handleCreateSection)
	v1("PATCH /v1/projects/{gid}", s.handlePatchProject)
	v1("POST /v1/projects/{gid}/members", s.handleProjectMember)
	v1("DELETE /v1/projects/{gid}/members/{user}", s.handleProjectMember)
	v1("POST /v1/projects/{gid}/status", s.handleProjectStatus)
	v1("POST /v1/projects/{gid}/duplicate", s.handleProjectJob)
	v1("POST /v1/projects/{gid}/template", s.handleProjectJob)
	v1("GET /v1/portfolios", s.handlePortfolios)
	v1("POST /v1/portfolios", s.handleCreatePortfolio)
	v1("POST /v1/portfolios/{gid}/items", s.handlePortfolioItem)
	v1("POST /v1/goals", s.handleCreateGoal)
	v1("DELETE /v1/projects/{gid}", s.handleDeleteProject)
	v1("PATCH /v1/sections/{gid}", s.handleRenameSection)
	v1("DELETE /v1/sections/{gid}", s.handleDeleteSection)
	v1("POST /v1/tasks/{gid}/duplicate", s.handleDuplicateTask)
	v1("POST /v1/tasks/{gid}/comments", s.handleComment)
	v1("GET /v1/typeahead", s.handleTypeahead)
	v1("GET /v1/inbox", s.handleInbox)
	v1("POST /v1/inbox/read", s.handleInboxRead)
	v1("GET /v1/image", s.handleImage)
	v1("GET /v1/events", s.handleEvents)
	return mux
}

// Serve listens on sock until ctx is done.
func (s *Server) Serve(ctx context.Context, sock string) error {
	if err := os.MkdirAll(filepath.Dir(sock), 0o700); err != nil {
		return err
	}
	if c, err := net.DialTimeout("unix", sock, time.Second); err == nil {
		c.Close()
		return fmt.Errorf("another asanad is already listening on %s", sock)
	}
	if st, err := os.Lstat(sock); err == nil {
		if st.Mode()&os.ModeSocket == 0 {
			return fmt.Errorf("%s exists and is not a socket", sock)
		}
		_ = os.Remove(sock) // stale
	}
	ln, err := net.Listen("unix", sock)
	if err != nil {
		return err
	}
	if err := os.Chmod(sock, 0o600); err != nil {
		ln.Close()
		return err
	}
	srv := &http.Server{Handler: s.Handler(), ReadHeaderTimeout: 10 * time.Second}
	errc := make(chan error, 1)
	go func() { errc <- srv.Serve(ln) }()
	select {
	case err := <-errc:
		return err
	case <-ctx.Done():
	}
	s.quitOnce.Do(func() { close(s.quit) })
	sctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	_ = srv.Shutdown(sctx)
	return nil
}

// ---- responses ----

type errBody struct {
	Error  string `json:"error"`
	Status int    `json:"status"`
}

func writeJSON(w http.ResponseWriter, code int, v any) {
	b, err := json.Marshal(v)
	if err != nil {
		code, b = 500, []byte(`{"error":"encode failed","status":500}`)
	}
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(code)
	w.Write(b)
}

func writeErr(w http.ResponseWriter, err error) {
	var ae *asana.Error
	switch {
	case errors.As(err, &ae):
		code := ae.Status
		if code < 400 || code > 599 {
			code = http.StatusBadGateway
		}
		writeJSON(w, code, errBody{ae.Message, ae.Status})
	case errors.Is(err, context.DeadlineExceeded):
		writeJSON(w, http.StatusGatewayTimeout, errBody{"upstream timeout", http.StatusGatewayTimeout})
	default:
		writeJSON(w, http.StatusBadGateway, errBody{err.Error(), http.StatusBadGateway})
	}
}

func badRequest(w http.ResponseWriter, msg string) {
	writeJSON(w, http.StatusBadRequest, errBody{msg, http.StatusBadRequest})
}

// ---- data access (cached) ----

func (s *Server) getMe(ctx context.Context) (*Me, error) {
	return s.me.Get(ctx, "me", func(ctx context.Context) (*Me, error) {
		var u aUser
		var raw struct {
			aUser
			Workspaces []aRef `json:"workspaces"`
		}
		q := url.Values{"opt_fields": {"gid,name,email,photo.image_60x60,workspaces.gid,workspaces.name"}}
		if err := s.ac.Get(ctx, "/users/me", q, &raw); err != nil {
			return nil, err
		}
		u = raw.aUser
		m := &Me{GID: u.GID, Name: u.Name, Email: u.Email, Workspaces: refs(raw.Workspaces)}
		if u.Photo != nil {
			m.Photo = u.Photo.Image60
		}
		if len(m.Workspaces) == 0 {
			return nil, &asana.Error{Status: http.StatusNotFound, Message: "user has no workspaces"}
		}
		m.Workspace = m.Workspaces[0]
		for _, w := range m.Workspaces {
			if w.GID == s.workspace {
				m.Workspace = w
			}
		}
		return m, nil
	})
}

func (s *Server) workspaceFor(ctx context.Context, r *http.Request) (string, error) {
	if w := r.URL.Query().Get("workspace"); w != "" {
		return w, nil
	}
	return s.defaultWorkspace(ctx)
}

func (s *Server) defaultWorkspace(ctx context.Context) (string, error) {
	m, err := s.getMe(ctx)
	if err != nil {
		return "", err
	}
	return m.Workspace.GID, nil
}

func (s *Server) getSidebar(ctx context.Context, ws string) (*Sidebar, error) {
	return s.sidebar.Get(ctx, ws, func(ctx context.Context) (*Sidebar, error) {
		out := &Sidebar{Favorites: []ProjectRef{}, Projects: []ProjectRef{}, Teams: []Ref{}}
		var favs []aProject
		var teams []aRef
		var teamsErr error
		err := par(
			func() (err error) {
				favs, err = asana.GetAll[aProject](ctx, s.ac, "/users/me/favorites", url.Values{
					"resource_type": {"project"}, "workspace": {ws}, "opt_fields": {"gid,name,color,icon"}}, 100)
				return
			},
			func() error {
				teams, teamsErr = asana.GetAll[aRef](ctx, s.ac, "/users/me/teams", url.Values{
					"workspace": {ws}, "opt_fields": {"gid,name"}}, 100)
				return nil
			},
		)
		if err != nil {
			return nil, err
		}
		if teamsErr != nil { // personal workspaces have no teams
			var ae *asana.Error
			if !errors.As(teamsErr, &ae) || ae.Status >= 500 || ae.Status == 401 || ae.Status == 429 {
				return nil, teamsErr
			}
			teams = nil
		}
		out.Favorites = projectRefs(favs)
		out.Teams = refs(teams)
		perTeam := make([][]aProject, len(teams))
		sem := make(chan struct{}, 4)
		fns := make([]func() error, len(teams))
		for i, t := range teams {
			fns[i] = func() (err error) {
				sem <- struct{}{}
				defer func() { <-sem }()
				perTeam[i], err = asana.GetAll[aProject](ctx, s.ac, "/teams/"+t.GID+"/projects", url.Values{
					"archived": {"false"}, "opt_fields": {"gid,name,color,icon"}}, 50)
				return
			}
		}
		if err := par(fns...); err != nil {
			return nil, err
		}
		seen := map[string]bool{}
	outer:
		for _, ps := range perTeam {
			for _, p := range ps {
				if seen[p.GID] {
					continue
				}
				seen[p.GID] = true
				out.Projects = append(out.Projects, p.ref())
				if len(out.Projects) >= 50 {
					break outer
				}
			}
		}
		return out, nil
	})
}

func (s *Server) userTaskListGID(ctx context.Context, ws string) (string, error) {
	return s.listGIDs.Get(ctx, ws, func(ctx context.Context) (string, error) {
		var l aRef
		if err := s.ac.Get(ctx, "/users/me/user_task_list", url.Values{"workspace": {ws}, "opt_fields": {"gid"}}, &l); err != nil {
			return "", err
		}
		return l.GID, nil
	})
}

func completedSince(d time.Duration) string {
	return time.Now().Add(-d).UTC().Format(time.RFC3339)
}

func (s *Server) getMyTasks(ctx context.Context, ws string) (*MyTasks, error) {
	return s.myTasks.Get(ctx, ws, func(ctx context.Context) (*MyTasks, error) {
		list, err := s.userTaskListGID(ctx, ws)
		if err != nil {
			return nil, err
		}
		var secs []aRef
		var tasks []aTask
		err = par(
			func() (err error) {
				secs, err = asana.GetAll[aRef](ctx, s.ac, "/projects/"+list+"/sections", url.Values{"opt_fields": {"gid,name"}}, maxListItems)
				return
			},
			func() (err error) {
				tasks, err = asana.GetAll[aTask](ctx, s.ac, "/user_task_lists/"+list+"/tasks", url.Values{
					"completed_since": {completedSince(recentCompleted)}, "opt_fields": {taskRowFields}}, maxListItems)
				return
			},
		)
		if err != nil {
			return nil, err
		}
		ab := s.customTypeOptions(ctx, tasks)
		out := &MyTasks{ListGID: list, Sections: refs(secs), Tasks: make([]TaskRow, 0, len(tasks))}
		for _, t := range tasks {
			out.Tasks = append(out.Tasks, toRow(t, myTaskSection(t), ab))
		}
		return out, nil
	})
}

func (s *Server) getProject(ctx context.Context, gid string) (*ProjectView, error) {
	return s.project.Get(ctx, gid, func(ctx context.Context) (*ProjectView, error) {
		var p aProject
		var secs []aRef
		var tasks []aTask
		err := par(
			func() error {
				return s.ac.Get(ctx, "/projects/"+url.PathEscape(gid), url.Values{"opt_fields": {projectFields}}, &p)
			},
			func() (err error) {
				secs, err = asana.GetAll[aRef](ctx, s.ac, "/projects/"+url.PathEscape(gid)+"/sections", url.Values{"opt_fields": {"gid,name"}}, maxListItems)
				return
			},
			func() (err error) {
				tasks, err = asana.GetAll[aTask](ctx, s.ac, "/projects/"+url.PathEscape(gid)+"/tasks", url.Values{
					"completed_since": {completedSince(recentCompleted)}, "opt_fields": {taskRowFields}}, maxListItems)
				return
			},
		)
		if err != nil {
			return nil, err
		}
		ab := s.customTypeOptions(ctx, tasks)
		out := &ProjectView{GID: p.GID, Name: p.Name, Color: p.Color, Icon: p.Icon, PermalinkURL: p.PermalinkURL,
			Sections: refs(secs), Tasks: make([]TaskRow, 0, len(tasks)),
			Notes: p.Notes, DueOn: p.DueOn, StartOn: p.StartOn, Owner: p.Owner.ref(), PrivacySetting: p.PrivacySetting, Members: []UserRef{}}
		if p.Team != nil && p.Team.GID != "" {
			out.Team = &Ref{GID: p.Team.GID, Name: p.Team.Name}
		}
		for _, m := range p.Members {
			if u := m.ref(); u != nil {
				out.Members = append(out.Members, *u)
			}
		}
		if p.CurrentStatus != nil && p.CurrentStatus.StatusType != "" {
			out.Status = &Status{Type: p.CurrentStatus.StatusType, Title: p.CurrentStatus.Title}
		}
		for _, t := range tasks {
			out.Tasks = append(out.Tasks, toRow(t, sectionIn(t, gid), ab))
		}
		return out, nil
	})
}

func (s *Server) getTask(ctx context.Context, gid string) (*TaskDetail, error) {
	return s.task.Get(ctx, gid, func(ctx context.Context) (*TaskDetail, error) {
		var t aTask
		var subs []aTask
		var stories []aStory
		var atts []Attachment
		p := "/tasks/" + url.PathEscape(gid)
		err := par(
			func() (err error) {
				atts, err = asana.GetAll[Attachment](ctx, s.ac, "/attachments", url.Values{"parent": {gid}, "opt_fields": {attachmentFields}}, maxListItems)
				return
			},
			func() error { return s.ac.Get(ctx, p, url.Values{"opt_fields": {taskDetailFields}}, &t) },
			func() (err error) {
				subs, err = asana.GetAll[aTask](ctx, s.ac, p+"/subtasks", url.Values{"opt_fields": {taskRowFields}}, maxListItems)
				return
			},
			func() (err error) {
				stories, err = asana.GetAll[aStory](ctx, s.ac, p+"/stories", url.Values{"opt_fields": {storyFields}}, maxListItems)
				return
			},
		)
		if err != nil {
			return nil, err
		}
		// Asana 는 dependencies.name 을 펼쳐 주지 않는다 — 이름이 빈 것만 따로 받는다(보통 0~3개, 작업 캐시와 함께 저장)
		var fns []func() error
		for i := range t.Dependencies {
			if t.Dependencies[i].Name != "" {
				continue
			}
			dep := &t.Dependencies[i]
			fns = append(fns, func() error {
				var x aRef
				if err := s.ac.Get(ctx, "/tasks/"+url.PathEscape(dep.GID), url.Values{"opt_fields": {"name"}}, &x); err == nil {
					dep.Name = x.Name
				}
				return nil
			})
		}
		_ = par(fns...)
		d := toDetail(t, subs, stories, s.customTypeOptions(ctx, []aTask{t}, subs))
		if atts != nil {
			d.Attachments = atts
		}
		return d, nil
	})
}

func (s *Server) getInbox(ctx context.Context, ws string) ([]Notification, error) {
	return s.inbox.Get(ctx, ws, func(ctx context.Context) ([]Notification, error) { return s.fetchInbox(ctx, ws) })
}

func (s *Server) fetchInbox(ctx context.Context, ws string) ([]Notification, error) {
	raw, err := asana.GetAll[aNotification](ctx, s.ac, "/users/me/notifications", url.Values{
		"workspace": {ws}, "opt_fields": {notifFields}}, 50)
	if err != nil {
		return nil, err
	}
	out := make([]Notification, 0, len(raw))
	for _, n := range raw {
		out = append(out, toNotification(n))
	}
	s.fillInboxProjects(ctx, raw, out)
	return out, nil
}

// fillInboxProjects sets Notification.Project for task notifications whose projects came back empty:
// one GET /tasks/{gid}?opt_fields=projects.* per distinct task (10-minute cache, at most 6 in flight).
func (s *Server) fillInboxProjects(ctx context.Context, raw []aNotification, out []Notification) {
	need := map[string][]int{}
	for i, n := range out {
		if n.Project != nil || len(raw[i].WorkObjects) == 0 || raw[i].WorkObjects[0].ResourceType != "task" {
			continue
		}
		g := raw[i].WorkObjects[0].GID
		need[g] = append(need[g], i)
	}
	var mu sync.Mutex
	sem := make(chan struct{}, 6)
	var fns []func() error
	for g, idx := range need {
		fns = append(fns, func() error {
			sem <- struct{}{}
			defer func() { <-sem }()
			ps, err := s.taskProjects.Get(ctx, g, func(ctx context.Context) ([]ProjectRef, error) {
				var t aTask
				if err := s.ac.Get(ctx, "/tasks/"+url.PathEscape(g), url.Values{"opt_fields": {"projects.name,projects.color,projects.icon"}}, &t); err != nil {
					return nil, err
				}
				return projectRefs(t.Projects), nil
			})
			if err != nil || len(ps) == 0 {
				return nil // 이름이 없을 뿐 수신함은 보인다
			}
			mu.Lock()
			for _, i := range idx {
				p := ps[0]
				out[i].Project = &p
			}
			mu.Unlock()
			return nil
		})
	}
	_ = par(fns...)
}

// invalidateMutation drops the affected task plus every my-tasks and project view.
func (s *Server) invalidateMutation(taskGID string) {
	if taskGID != "" {
		s.task.Invalidate(taskGID)
		s.counts.Invalidate(taskGID)
	}
	s.assigned.InvalidateAll()
	s.myTasks.InvalidateAll()
	s.project.InvalidateAll()
}

// par runs fns concurrently and returns the first error.
func par(fns ...func() error) error {
	errs := make([]error, len(fns))
	var wg sync.WaitGroup
	for i, fn := range fns {
		wg.Add(1)
		go func() {
			defer wg.Done()
			errs[i] = fn()
		}()
	}
	wg.Wait()
	for _, e := range errs {
		if e != nil {
			return e
		}
	}
	return nil
}

// ---- handlers ----

func (s *Server) handleHealth(w http.ResponseWriter, r *http.Request) {
	auth := false
	if s.ac != nil {
		ctx, cancel := context.WithTimeout(r.Context(), 8*time.Second)
		defer cancel()
		_, err := s.getMe(ctx)
		auth = err == nil
	}
	writeJSON(w, 200, map[string]bool{"ok": true, "authenticated": auth})
}

func (s *Server) handleMe(w http.ResponseWriter, r *http.Request) {
	m, err := s.getMe(r.Context())
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, m)
}

func (s *Server) handleSidebar(w http.ResponseWriter, r *http.Request) {
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	v, err := s.getSidebar(r.Context(), ws)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, v)
}

func (s *Server) handleMyTasks(w http.ResponseWriter, r *http.Request) {
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	v, err := s.getMyTasks(r.Context(), ws)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, v)
}

// handleAssignedByMe lists tasks I assigned to others (home "Tasks I've assigned"):
// GET /workspaces/{ws}/tasks/search?assigned_by.any=me (search is a paid-plan API; 402 is passed on). 60s cache.
func (s *Server) handleAssignedByMe(w http.ResponseWriter, r *http.Request) {
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	rows, err := s.assigned.Get(r.Context(), ws, func(ctx context.Context) ([]TaskRow, error) {
		// 검색 API 는 completed_since 를 받지 않는다: 미완료 + 최근 7일 완료를 따로 받는다
		var open, done []aTask
		p := "/workspaces/" + url.PathEscape(ws) + "/tasks/search"
		if err := par(
			func() error {
				return s.ac.Get(ctx, p, url.Values{"assigned_by.any": {"me"}, "completed": {"false"}, "sort_by": {"due_date"}, "sort_ascending": {"true"},
					"limit": {"50"}, "opt_fields": {taskRowFields}}, &open)
			},
			func() error {
				return s.ac.Get(ctx, p, url.Values{"assigned_by.any": {"me"}, "completed_at.after": {completedSince(recentCompleted)},
					"limit": {"20"}, "opt_fields": {taskRowFields}}, &done)
			},
		); err != nil {
			return nil, err
		}
		raw := append(open, done...)
		out := make([]TaskRow, 0, len(raw))
		ab := s.customTypeOptions(ctx, raw)
		for _, t := range raw {
			out = append(out, toRow(t, nil, ab))
		}
		return out, nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]any{"tasks": rows})
}

var reAsanaGID = regexp.MustCompile(`data-asana-gid="(\d+)"`)

// Counts is what the web shows next to a row name: comments, attachments and incomplete subtasks.
type Counts struct {
	Comments    int `json:"comments"`
	Attachments int `json:"attachments"`
	OpenSubs    int `json:"open_subtasks"`
}

// handleCounts returns {gid: Counts} for ?gids=a,b,… (at most 60). Uncached tasks are fetched with the Asana batch API:
// three GETs per task (stories, attachments, subtasks), ten actions per POST /batch, four batches in flight. 10-minute cache.
func (s *Server) handleCounts(w http.ResponseWriter, r *http.Request) {
	var gids []string
	for _, g := range strings.Split(r.URL.Query().Get("gids"), ",") {
		if g = strings.TrimSpace(g); g != "" {
			gids = append(gids, g)
		}
	}
	if len(gids) == 0 || len(gids) > 60 {
		badRequest(w, "gids must list 1..60 task gids")
		return
	}
	ctx := r.Context()
	out := map[string]Counts{}
	var mu sync.Mutex
	var missing []string
	for _, g := range gids {
		if c, ok := s.counts.Peek(g); ok {
			out[g] = c
		} else {
			missing = append(missing, g)
		}
	}
	type action struct {
		RelativePath string         `json:"relative_path"`
		Method       string         `json:"method"`
		Data         map[string]any `json:"data,omitempty"`
		Options      map[string]any `json:"options"`
	}
	sem := make(chan struct{}, 4)
	var fns []func() error
	// 작업당 4개(설명·스토리·첨부·하위 작업) → 요청당 2개 작업(8개)
	for i := 0; i < len(missing); i += 2 {
		chunk := missing[i:min(i+2, len(missing))]
		fns = append(fns, func() error {
			sem <- struct{}{}
			defer func() { <-sem }()
			var acts []action
			for _, g := range chunk {
				p := "/tasks/" + url.PathEscape(g)
				acts = append(acts,
					action{p, "get", nil, map[string]any{"fields": []string{"html_notes"}}},
					action{p + "/stories", "get", nil, map[string]any{"fields": []string{"resource_subtype", "html_text"}, "limit": 100}},
					action{"/attachments", "get", map[string]any{"parent": g}, map[string]any{"fields": []string{"name"}, "limit": 100}},
					action{p + "/subtasks", "get", nil, map[string]any{"fields": []string{"completed"}, "limit": 100}})
			}
			type item struct {
				GID             string `json:"gid"`
				ResourceSubtype string `json:"resource_subtype"`
				HTMLText        string `json:"html_text"`
				HTMLNotes       string `json:"html_notes"`
				Completed       bool   `json:"completed"`
			}
			var res []struct {
				StatusCode int             `json:"status_code"`
				Body       json.RawMessage `json:"body"`
			}
			if err := s.ac.Post(ctx, "/batch", nil, map[string]any{"actions": acts}, &res); err != nil {
				return err
			}
			mu.Lock()
			defer mu.Unlock()
			list := func(i int) []item {
				var b struct {
					Data []item `json:"data"`
				}
				_ = json.Unmarshal(res[i].Body, &b)
				return b.Data
			}
			one := func(i int) item {
				var b struct {
					Data item `json:"data"`
				}
				_ = json.Unmarshal(res[i].Body, &b)
				return b.Data
			}
			for k, g := range chunk {
				if len(res) < 4*k+4 {
					break
				}
				// 웹 행 숫자는 설명·댓글에 붙여 넣은 인라인 이미지(<img data-asana-gid=첨부>)를 첨부로 세지 않는다
				inline := map[string]bool{}
				html := one(4 * k).HTMLNotes
				var c Counts
				for _, x := range list(4*k + 1) {
					if x.ResourceSubtype == "comment_added" {
						c.Comments++
						html += x.HTMLText
					}
				}
				for _, m := range reAsanaGID.FindAllStringSubmatch(html, -1) {
					inline[m[1]] = true
				}
				for _, x := range list(4*k + 2) {
					if !inline[x.GID] {
						c.Attachments++
					}
				}
				for _, x := range list(4*k + 3) {
					if !x.Completed {
						c.OpenSubs++
					}
				}
				ok := true
				for j := 0; j < 4; j++ {
					ok = ok && res[4*k+j].StatusCode == 200
				}
				if ok {
					s.counts.Put(g, c)
				}
				out[g] = c
			}
			return nil
		})
	}
	if err := par(fns...); err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, out)
}

func (s *Server) handleProject(w http.ResponseWriter, r *http.Request) {
	v, err := s.getProject(r.Context(), r.PathValue("gid"))
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, v)
}

func (s *Server) handleTask(w http.ResponseWriter, r *http.Request) {
	v, err := s.getTask(r.Context(), r.PathValue("gid"))
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, v)
}

func decodeBody(r *http.Request, v any) error {
	return json.NewDecoder(io.LimitReader(r.Body, 1<<20)).Decode(v)
}

func (s *Server) handlePatchTask(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Completed *bool   `json:"completed"`
		Name      *string `json:"name"`
		Notes     *string `json:"notes"`
		// HTMLNotes replaces the rich description; must be <body>…</body> (Asana rejects other shapes with 400)
		HTMLNotes *string `json:"html_notes"`
		DueOn     *string `json:"due_on"`
		DueAt     *string `json:"due_at"`
		StartOn   *string `json:"start_on"`
		Assignee  *string `json:"assignee"`
		Liked     *bool   `json:"liked"`
		// ResourceSubtype converts the task (web "Convert to"): default_task | milestone | approval
		ResourceSubtype *string `json:"resource_subtype"`
		// ApprovalStatus for approval tasks: pending | approved | rejected | changes_requested
		ApprovalStatus *string `json:"approval_status"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	data := map[string]any{}
	if v := body.ResourceSubtype; v != nil {
		switch *v {
		case "default_task", "milestone", "approval":
			data["resource_subtype"] = *v
		default:
			badRequest(w, "resource_subtype must be default_task, milestone or approval")
			return
		}
	}
	if v := body.ApprovalStatus; v != nil {
		switch *v {
		case "pending", "approved", "rejected", "changes_requested":
			data["approval_status"] = *v
		default:
			badRequest(w, "approval_status must be pending, approved, rejected or changes_requested")
			return
		}
	}
	// "" clears the field (Asana null).
	if body.DueAt != nil && *body.DueAt != "" {
		if _, perr := time.Parse(time.RFC3339, *body.DueAt); perr != nil {
			badRequest(w, "due_at must be RFC3339")
			return
		}
	}
	if body.Assignee != nil {
		if *body.Assignee == "" {
			data["assignee"] = nil
		} else {
			data["assignee"] = *body.Assignee
		}
	}
	if body.Liked != nil {
		data["liked"] = *body.Liked
	}
	for k, v := range map[string]*string{"due_at": body.DueAt, "start_on": body.StartOn} {
		if v == nil {
			continue
		}
		if *v == "" {
			data[k] = nil
		} else {
			data[k] = *v
		}
	}
	if body.Completed != nil {
		data["completed"] = *body.Completed
	}
	if body.Name != nil {
		data["name"] = *body.Name
	}
	if body.Notes != nil {
		data["notes"] = *body.Notes
	}
	if body.HTMLNotes != nil {
		h := strings.TrimSpace(*body.HTMLNotes)
		if !strings.HasPrefix(h, "<body>") || !strings.HasSuffix(h, "</body>") {
			badRequest(w, "html_notes must be wrapped in <body>…</body>")
			return
		}
		data["html_notes"] = h
	}
	if body.DueOn != nil {
		if *body.DueOn == "" {
			data["due_on"] = nil
		} else {
			data["due_on"] = *body.DueOn
		}
	}
	if len(data) == 0 {
		badRequest(w, "no fields to update")
		return
	}
	err := s.ac.Put(r.Context(), "/tasks/"+url.PathEscape(gid), url.Values{"opt_fields": {"gid"}}, data, nil)
	s.invalidateMutation(gid) // also on error: state is unknown
	if err != nil {
		writeErr(w, err)
		return
	}
	d, err := s.getTask(r.Context(), gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, d)
}

func (s *Server) handleDeleteTask(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	_, err := s.ac.Do(r.Context(), http.MethodDelete, "/tasks/"+url.PathEscape(gid), nil, nil)
	s.invalidateMutation(gid) // also on error: state is unknown
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

func (s *Server) handleCreateTask(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Workspace  string `json:"workspace"`
		Name       string `json:"name"`
		SectionGID string `json:"section_gid"`
		ProjectGID string `json:"project_gid"`
		AssigneeMe bool   `json:"assignee_me"`
		// InsertAfter/InsertBefore position the task inside section_gid (at most one, section_gid required).
		InsertAfter  string `json:"insert_after"`
		InsertBefore string `json:"insert_before"`
		// ResourceSubtype: "" | "default_task" | "approval" | "milestone" (web "Add task ▾")
		ResourceSubtype string `json:"resource_subtype"`
		// HTMLNotes: 처음 설명(<body>…</body>, 웹 "Create follow-up task" 는 원래 작업 링크를 넣는다)
		HTMLNotes string `json:"html_notes"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	if strings.TrimSpace(body.Name) == "" {
		badRequest(w, "name is required")
		return
	}
	switch body.ResourceSubtype {
	case "", "default_task", "approval", "milestone":
	default:
		badRequest(w, "resource_subtype must be default_task, approval or milestone")
		return
	}
	if body.InsertAfter != "" && body.InsertBefore != "" {
		badRequest(w, "insert_after and insert_before are mutually exclusive")
		return
	}
	if (body.InsertAfter != "" || body.InsertBefore != "") && body.SectionGID == "" {
		badRequest(w, "insert_after/insert_before require section_gid")
		return
	}
	ctx := r.Context()
	if body.Workspace == "" {
		ws, err := s.defaultWorkspace(ctx)
		if err != nil {
			writeErr(w, err)
			return
		}
		body.Workspace = ws
	}
	data := map[string]any{"workspace": body.Workspace, "name": body.Name}
	if body.ResourceSubtype != "" && body.ResourceSubtype != "default_task" {
		data["resource_subtype"] = body.ResourceSubtype
	}
	if h := strings.TrimSpace(body.HTMLNotes); h != "" {
		if !strings.HasPrefix(h, "<body>") || !strings.HasSuffix(h, "</body>") {
			badRequest(w, "html_notes must be wrapped in <body>…</body>")
			return
		}
		data["html_notes"] = h
	}
	if body.AssigneeMe {
		data["assignee"] = "me"
	}
	myTasksSection := false
	switch {
	case body.ProjectGID != "" && body.SectionGID != "":
		data["memberships"] = []map[string]string{{"project": body.ProjectGID, "section": body.SectionGID}}
	case body.ProjectGID != "":
		data["projects"] = []string{body.ProjectGID}
	case body.SectionGID != "":
		myTasksSection = true
	}
	var t aTask
	err := s.ac.Post(ctx, "/tasks", url.Values{"opt_fields": {taskRowFields}}, data, &t)
	if err != nil {
		s.invalidateMutation("")
		writeErr(w, err)
		return
	}
	if myTasksSection || body.InsertAfter != "" || body.InsertBefore != "" {
		add := map[string]string{"task": t.GID}
		if body.InsertAfter != "" {
			add["insert_after"] = body.InsertAfter
		} else if body.InsertBefore != "" {
			add["insert_before"] = body.InsertBefore
		}
		err = s.ac.Post(ctx, "/sections/"+url.PathEscape(body.SectionGID)+"/addTask", nil, add, nil)
	}
	s.invalidateMutation(t.GID)
	if err != nil {
		writeErr(w, err)
		return
	}
	var sec *string
	if body.SectionGID != "" {
		sec = &body.SectionGID
	} else {
		sec = myTaskSection(t)
	}
	writeJSON(w, 200, toRow(t, sec, s.customTypeOptions(ctx, []aTask{t})))
}

// taskRelations maps a relation name to the upstream add/remove endpoints and how the other gid is sent.
var taskRelations = map[string]struct {
	add, remove, key string
	list             bool
}{
	"projects":     {"addProject", "removeProject", "project", false},
	"tags":         {"addTag", "removeTag", "tag", false},
	"dependencies": {"addDependencies", "removeDependencies", "dependencies", true},
	"followers":    {"addFollowers", "removeFollowers", "followers", true},
}

// handleTaskRelation attaches (POST body {gid, section_gid?}) or detaches (DELETE …/{other}) a project, tag,
// dependency or follower, then returns the fresh TaskDetail. section_gid only applies to projects.
func (s *Server) handleTaskRelation(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	rel, ok := taskRelations[r.PathValue("rel")]
	if !ok {
		badRequest(w, "relation must be projects, tags, dependencies or followers")
		return
	}
	other, op := r.PathValue("other"), rel.remove
	var body struct {
		GID        string `json:"gid"`
		SectionGID string `json:"section_gid"`
	}
	if r.Method == http.MethodPost {
		op = rel.add
		if err := decodeBody(r, &body); err != nil || body.GID == "" {
			badRequest(w, "gid is required")
			return
		}
		other = body.GID
	}
	data := map[string]any{}
	if rel.list {
		data[rel.key] = []string{other}
	} else {
		data[rel.key] = other
	}
	if op == "addProject" && body.SectionGID != "" {
		data["section"] = body.SectionGID
	}
	err := s.ac.Post(r.Context(), "/tasks/"+url.PathEscape(gid)+"/"+op, nil, data, nil)
	s.invalidateMutation(gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	d, err := s.getTask(r.Context(), gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, d)
}

// handleUpload attaches a local file (body {path}) to a task: POST /attachments multipart {parent, file}.
// The UI and daemon run as the same user, so the daemon reads the path itself.
func (s *Server) handleUpload(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Path string `json:"path"`
	}
	if err := decodeBody(r, &body); err != nil || body.Path == "" {
		badRequest(w, "path is required")
		return
	}
	st, err := os.Stat(body.Path)
	if err != nil || !st.Mode().IsRegular() {
		badRequest(w, "path must be a regular file")
		return
	}
	if st.Size() > maxUploadBytes {
		badRequest(w, "file is larger than 100MB")
		return
	}
	data, err := os.ReadFile(body.Path)
	if err != nil {
		badRequest(w, "cannot read file")
		return
	}
	var a Attachment
	err = s.ac.Upload(r.Context(), "/attachments?opt_fields="+url.QueryEscape(attachmentFields), map[string]string{"parent": gid}, filepath.Base(body.Path), data, &a)
	s.invalidateMutation(gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, a)
}

// handleDeleteAttachment deletes an attachment; ?task= is the parent whose cache to drop.
func (s *Server) handleDeleteAttachment(w http.ResponseWriter, r *http.Request) {
	_, err := s.ac.Do(r.Context(), http.MethodDelete, "/attachments/"+url.PathEscape(r.PathValue("gid")), nil, nil)
	s.invalidateMutation(r.URL.Query().Get("task"))
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleCreateSubtask adds a subtask at the end: POST /tasks/{gid}/subtasks {"data":{name}} → TaskRow.
func (s *Server) handleCreateSubtask(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Name string `json:"name"`
	}
	if err := decodeBody(r, &body); err != nil || strings.TrimSpace(body.Name) == "" {
		badRequest(w, "name is required")
		return
	}
	var t aTask
	err := s.ac.Post(r.Context(), "/tasks/"+url.PathEscape(gid)+"/subtasks", url.Values{"opt_fields": {taskRowFields}}, map[string]any{"name": body.Name}, &t)
	s.invalidateMutation(gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, toRow(t, nil, s.customTypeOptions(r.Context(), []aTask{t})))
}

// handleCreateSection adds a section to a project (my-tasks list gid works too: it is a project).
// Upstream POST /projects/{gid}/sections {"data":{name, insert_before?|insert_after?}} (section gids).
func (s *Server) handleCreateSection(w http.ResponseWriter, r *http.Request) {
	var body struct {
		ProjectGID   string `json:"project_gid"`
		Name         string `json:"name"`
		InsertBefore string `json:"insert_before"`
		InsertAfter  string `json:"insert_after"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	if body.ProjectGID == "" || strings.TrimSpace(body.Name) == "" {
		badRequest(w, "project_gid and name are required")
		return
	}
	if body.InsertAfter != "" && body.InsertBefore != "" {
		badRequest(w, "insert_after and insert_before are mutually exclusive")
		return
	}
	data := map[string]any{"name": body.Name}
	if body.InsertBefore != "" {
		data["insert_before"] = body.InsertBefore
	} else if body.InsertAfter != "" {
		data["insert_after"] = body.InsertAfter
	}
	var sec aRef
	err := s.ac.Post(r.Context(), "/projects/"+url.PathEscape(body.ProjectGID)+"/sections", url.Values{"opt_fields": {"gid,name"}}, data, &sec)
	s.invalidateMutation("")
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, Ref{GID: sec.GID, Name: sec.Name})
}

var projectColors = map[string]bool{"none": true}

func init() {
	for _, c := range []string{"pink", "green", "blue", "red", "teal", "brown", "orange", "purple", "warm-gray"} {
		projectColors["dark-"+c] = true
		projectColors["light-"+c] = true
	}
}

// handlePatchProject changes a project's color or archived flag (web project ▾ "Set color" / "Archive"): PUT /projects/{gid}.
func (s *Server) handlePatchProject(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Color    *string `json:"color"`
		Archived *bool   `json:"archived"`
		Name     *string `json:"name"`
		Notes    *string `json:"notes"`
		DueOn    *string `json:"due_on"`   // "" = 지움
		StartOn  *string `json:"start_on"` // "" = 지움
		Owner    *string `json:"owner"`    // 사용자 gid
		Icon     *string `json:"icon"`
		Privacy  *string `json:"privacy_setting"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	data := map[string]any{}
	if body.Color != nil {
		if !projectColors[*body.Color] {
			badRequest(w, "unknown project color")
			return
		}
		data["color"] = *body.Color
	}
	if body.Archived != nil {
		data["archived"] = *body.Archived
	}
	if body.Name != nil {
		if strings.TrimSpace(*body.Name) == "" {
			badRequest(w, "name must not be empty")
			return
		}
		data["name"] = *body.Name
	}
	if body.Notes != nil {
		data["notes"] = *body.Notes
	}
	for k, v := range map[string]*string{"due_on": body.DueOn, "start_on": body.StartOn} {
		if v != nil {
			if *v == "" {
				data[k] = nil
			} else {
				data[k] = *v
			}
		}
	}
	if body.Owner != nil {
		data["owner"] = *body.Owner
	}
	if body.Icon != nil {
		data["icon"] = *body.Icon
	}
	if body.Privacy != nil {
		switch *body.Privacy {
		case "public_to_workspace", "private_to_team", "private":
			data["privacy_setting"] = *body.Privacy
		default:
			badRequest(w, "privacy_setting must be public_to_workspace, private_to_team or private")
			return
		}
	}
	if len(data) == 0 {
		badRequest(w, "no fields to update")
		return
	}
	err := s.ac.Put(r.Context(), "/projects/"+url.PathEscape(gid), url.Values{"opt_fields": {"gid"}}, data, nil)
	s.project.Invalidate(gid)
	s.sidebar.InvalidateAll()
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleProjectMember adds (POST {gid}) or removes (DELETE …/{user}) a project member: addMembers / removeMembers.
func (s *Server) handleProjectMember(w http.ResponseWriter, r *http.Request) {
	gid, user, op := r.PathValue("gid"), r.PathValue("user"), "removeMembers"
	if r.Method == http.MethodPost {
		var body struct {
			GID string `json:"gid"`
		}
		if err := decodeBody(r, &body); err != nil || body.GID == "" {
			badRequest(w, "gid is required")
			return
		}
		user, op = body.GID, "addMembers"
	}
	err := s.ac.Post(r.Context(), "/projects/"+url.PathEscape(gid)+"/"+op, url.Values{"opt_fields": {"gid"}}, map[string]any{"members": []string{user}}, nil)
	s.project.Invalidate(gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleProjectStatus posts a status update: POST /status_updates {parent, status_type, title, text}.
func (s *Server) handleProjectStatus(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Type  string `json:"status_type"`
		Title string `json:"title"`
		Text  string `json:"text"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	switch body.Type {
	case "on_track", "at_risk", "off_track", "on_hold", "complete":
	default:
		badRequest(w, "status_type must be on_track, at_risk, off_track, on_hold or complete")
		return
	}
	if strings.TrimSpace(body.Title) == "" {
		badRequest(w, "title is required")
		return
	}
	err := s.ac.Post(r.Context(), "/status_updates", url.Values{"opt_fields": {"gid"}},
		map[string]any{"parent": gid, "status_type": body.Type, "title": body.Title, "text": body.Text}, nil)
	s.project.Invalidate(gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// waitJob polls /jobs/{gid} (same backoff/timeout as task duplicate) until it succeeds, returning the gid in field.
func (s *Server) waitJob(ctx context.Context, jobGID, status, field string) (string, int, error) {
	pctx, cancel := context.WithTimeout(ctx, s.dupTimeout)
	defer cancel()
	wait := s.dupBackoff
	q := url.Values{"opt_fields": {"status," + field + ".gid"}}
	result := ""
	for status != "succeeded" || result == "" {
		if status == "failed" {
			return "", http.StatusBadGateway, errors.New("job failed")
		}
		select {
		case <-time.After(wait):
		case <-pctx.Done():
			if ctx.Err() != nil {
				return "", 0, ctx.Err()
			}
			return "", http.StatusGatewayTimeout, errors.New("job timed out")
		}
		if wait = wait * 3 / 2; wait > dupBackoffMax {
			wait = dupBackoffMax
		}
		var job map[string]json.RawMessage
		if err := s.ac.Get(pctx, "/jobs/"+url.PathEscape(jobGID), q, &job); err != nil {
			return "", 0, err
		}
		_ = json.Unmarshal(job["status"], &status)
		var ref aRef
		if json.Unmarshal(job[field], &ref) == nil {
			result = ref.GID
		}
	}
	return result, 0, nil
}

// handleProjectJob duplicates a project (…/duplicate {name}) or saves it as a template (…/template {name}) and waits for the job.
func (s *Server) handleProjectJob(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Name string `json:"name"`
	}
	if err := decodeBody(r, &body); err != nil || strings.TrimSpace(body.Name) == "" {
		badRequest(w, "name is required")
		return
	}
	ctx := r.Context()
	op, field, data := "duplicate", "new_project", map[string]any{"name": body.Name,
		"include": []string{"members", "notes", "task_notes", "task_assignee", "task_subtasks", "task_attachments", "task_dates", "task_dependencies", "task_followers", "task_tags", "task_projects"}}
	if strings.HasSuffix(r.URL.Path, "/template") {
		var p aProject
		if err := s.ac.Get(ctx, "/projects/"+url.PathEscape(gid), url.Values{"opt_fields": {"team.gid"}}, &p); err != nil {
			writeErr(w, err)
			return
		}
		op, field, data = "saveAsTemplate", "new_project_template", map[string]any{"name": body.Name, "public": false}
		if p.Team != nil && p.Team.GID != "" {
			data["team"] = p.Team.GID
		} else {
			ws, err := s.defaultWorkspace(ctx)
			if err != nil {
				writeErr(w, err)
				return
			}
			data["workspace"] = ws
		}
	}
	var job struct {
		GID    string `json:"gid"`
		Status string `json:"status"`
	}
	if err := s.ac.Post(ctx, "/projects/"+url.PathEscape(gid)+"/"+op, url.Values{"opt_fields": {"gid,status"}}, data, &job); err != nil {
		writeErr(w, err)
		return
	}
	newGID, code, err := s.waitJob(ctx, job.GID, job.Status, field)
	s.sidebar.InvalidateAll()
	if err != nil {
		if code != 0 {
			writeJSON(w, code, errBody{err.Error(), code})
		} else {
			writeErr(w, err)
		}
		return
	}
	writeJSON(w, 200, Ref{GID: newGID, Name: body.Name})
}

// handlePortfolios lists my portfolios (for "Add to portfolio"): GET /portfolios?workspace&owner=me.
func (s *Server) handlePortfolios(w http.ResponseWriter, r *http.Request) {
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	var raw []aRef
	if err := s.ac.Get(r.Context(), "/portfolios", url.Values{"workspace": {ws}, "owner": {"me"}, "limit": {"100"}, "opt_fields": {"name"}}, &raw); err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]any{"portfolios": refs(raw)})
}

func (s *Server) handleCreatePortfolio(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Workspace string `json:"workspace"`
		Name      string `json:"name"`
	}
	if err := decodeBody(r, &body); err != nil || strings.TrimSpace(body.Name) == "" {
		badRequest(w, "name is required")
		return
	}
	s.createIn(w, r, "/portfolios", body.Workspace, map[string]any{"name": body.Name})
}

func (s *Server) handleCreateGoal(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Workspace string `json:"workspace"`
		Name      string `json:"name"`
	}
	if err := decodeBody(r, &body); err != nil || strings.TrimSpace(body.Name) == "" {
		badRequest(w, "name is required")
		return
	}
	s.createIn(w, r, "/goals", body.Workspace, map[string]any{"name": body.Name})
}

// createIn POSTs data (+workspace) to path and returns {gid, name}.
func (s *Server) createIn(w http.ResponseWriter, r *http.Request, path, ws string, data map[string]any) {
	ctx := r.Context()
	if ws == "" {
		var err error
		if ws, err = s.defaultWorkspace(ctx); err != nil {
			writeErr(w, err)
			return
		}
	}
	data["workspace"] = ws
	var out aRef
	if err := s.ac.Post(ctx, path, url.Values{"opt_fields": {"gid,name"}}, data, &out); err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, Ref{GID: out.GID, Name: out.Name})
}

// handlePortfolioItem adds a project to a portfolio: POST /portfolios/{gid}/addItem {item}.
func (s *Server) handlePortfolioItem(w http.ResponseWriter, r *http.Request) {
	var body struct {
		GID string `json:"gid"`
	}
	if err := decodeBody(r, &body); err != nil || body.GID == "" {
		badRequest(w, "gid is required")
		return
	}
	if err := s.ac.Post(r.Context(), "/portfolios/"+url.PathEscape(r.PathValue("gid"))+"/addItem", nil, map[string]any{"item": body.GID}, nil); err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleDeleteProject deletes a project (web project ▾ "Delete project"): DELETE /projects/{gid}.
func (s *Server) handleDeleteProject(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	_, err := s.ac.Do(r.Context(), http.MethodDelete, "/projects/"+url.PathEscape(gid), nil, nil)
	s.project.Invalidate(gid)
	s.sidebar.InvalidateAll()
	s.myTasks.InvalidateAll()
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleRenameSection renames a section: PUT /sections/{gid} {"data":{"name":...}}.
func (s *Server) handleRenameSection(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Name string `json:"name"`
	}
	if err := decodeBody(r, &body); err != nil || strings.TrimSpace(body.Name) == "" {
		badRequest(w, "name is required")
		return
	}
	err := s.ac.Put(r.Context(), "/sections/"+url.PathEscape(gid), url.Values{"opt_fields": {"gid"}}, map[string]any{"name": body.Name}, nil)
	s.invalidateMutation("")
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleDeleteSection deletes a section. Asana only deletes empty sections (and never the last one); its 4xx is passed on.
func (s *Server) handleDeleteSection(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	_, err := s.ac.Do(r.Context(), http.MethodDelete, "/sections/"+url.PathEscape(gid), nil, nil)
	s.invalidateMutation("")
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleMoveTask moves a task into a section (my-tasks or project) via POST /sections/{gid}/addTask.
// Without insert_before/insert_after Asana puts the task at the top of the section.
func (s *Server) handleMoveTask(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		SectionGID   string `json:"section_gid"`
		InsertBefore string `json:"insert_before"`
		InsertAfter  string `json:"insert_after"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	if body.SectionGID == "" {
		badRequest(w, "section_gid is required")
		return
	}
	if body.InsertAfter != "" && body.InsertBefore != "" {
		badRequest(w, "insert_after and insert_before are mutually exclusive")
		return
	}
	add := map[string]string{"task": gid}
	if body.InsertAfter != "" {
		add["insert_after"] = body.InsertAfter
	} else if body.InsertBefore != "" {
		add["insert_before"] = body.InsertBefore
	}
	err := s.ac.Post(r.Context(), "/sections/"+url.PathEscape(body.SectionGID)+"/addTask", nil, add, nil)
	s.invalidateMutation(gid) // also on error: state is unknown
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// duplicateInclude is the documented set of POST /tasks/{gid}/duplicate "include" values that the web
// "Duplicate task" dialog copies by default (dependencies is left out).
// 웹 "Duplicate task" 대화상자의 기본 체크(설명·담당자·하위작업·첨부·태그·프로젝트·종속성·상위작업; 협업자·마감일은 해제)
var duplicateInclude = []string{"notes", "assignee", "subtasks", "attachments", "tags", "projects", "dependencies", "parent"}

// Asana duplicate API 가 받는 include 값
var duplicateAllowed = map[string]bool{"assignee": true, "attachments": true, "dates": true, "dependencies": true, "followers": true, "notes": true, "parent": true, "projects": true, "subtasks": true, "tags": true}

const dupBackoffMax = time.Second

// handleDuplicateTask duplicates a task (async Asana job), waits for the job and returns the new task row.
func (s *Server) handleDuplicateTask(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Name    string    `json:"name"`
		Include *[]string `json:"include"`
	}
	if err := decodeBody(r, &body); err != nil || strings.TrimSpace(body.Name) == "" {
		badRequest(w, "name is required")
		return
	}
	include := duplicateInclude
	if body.Include != nil {
		include = *body.Include
		for _, v := range include {
			if !duplicateAllowed[v] {
				badRequest(w, "unknown include value: "+v)
				return
			}
		}
	}
	ctx := r.Context()
	var job struct {
		GID     string `json:"gid"`
		Status  string `json:"status"`
		NewTask *aRef  `json:"new_task"`
	}
	jobQ := url.Values{"opt_fields": {"status,new_task.gid"}}
	err := s.ac.Post(ctx, "/tasks/"+url.PathEscape(gid)+"/duplicate", jobQ,
		map[string]any{"name": body.Name, "include": include}, &job)
	s.invalidateMutation("") // also on error: state is unknown
	if err != nil {
		writeErr(w, err)
		return
	}
	pctx, cancel := context.WithTimeout(ctx, s.dupTimeout)
	defer cancel()
	wait := s.dupBackoff
	for job.Status != "succeeded" || job.NewTask == nil || job.NewTask.GID == "" {
		if job.Status == "failed" {
			writeJSON(w, http.StatusBadGateway, errBody{"duplicate job failed", http.StatusBadGateway})
			return
		}
		select {
		case <-time.After(wait):
		case <-pctx.Done():
			if ctx.Err() != nil {
				writeErr(w, ctx.Err())
			} else {
				writeJSON(w, http.StatusGatewayTimeout, errBody{"duplicate job timed out", http.StatusGatewayTimeout})
			}
			return
		}
		if wait = wait * 3 / 2; wait > dupBackoffMax {
			wait = dupBackoffMax
		}
		if job.GID == "" {
			writeJSON(w, http.StatusBadGateway, errBody{"duplicate job has no gid", http.StatusBadGateway})
			return
		}
		if err := s.ac.Get(pctx, "/jobs/"+url.PathEscape(job.GID), jobQ, &job); err != nil {
			if errors.Is(err, context.DeadlineExceeded) && ctx.Err() == nil {
				writeJSON(w, http.StatusGatewayTimeout, errBody{"duplicate job timed out", http.StatusGatewayTimeout})
				return
			}
			writeErr(w, err)
			return
		}
	}
	var t aTask
	if err := s.ac.Get(ctx, "/tasks/"+url.PathEscape(job.NewTask.GID), url.Values{"opt_fields": {taskRowFields}}, &t); err != nil {
		writeErr(w, err)
		return
	}
	s.invalidateMutation(t.GID)
	sec := myTaskSection(t)
	if sec == nil {
		for _, m := range t.Memberships {
			if m.Section != nil && m.Section.GID != "" {
				g := m.Section.GID
				sec = &g
				break
			}
		}
	}
	writeJSON(w, 200, toRow(t, sec, s.customTypeOptions(ctx, []aTask{t})))
}

func (s *Server) handleComment(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Text     string `json:"text"`
		HTMLText string `json:"html_text"`
	}
	if err := decodeBody(r, &body); err != nil || (strings.TrimSpace(body.Text) == "" && strings.TrimSpace(body.HTMLText) == "") {
		badRequest(w, "text or html_text is required")
		return
	}
	// 서식 있는 댓글은 html_text(<body>…</body>)로 보낸다
	payload := map[string]string{"text": body.Text}
	if h := strings.TrimSpace(body.HTMLText); h != "" {
		if !strings.HasPrefix(h, "<body>") || !strings.HasSuffix(h, "</body>") {
			badRequest(w, "html_text must be wrapped in <body>")
			return
		}
		payload = map[string]string{"html_text": h}
	}
	var st aStory
	err := s.ac.Post(r.Context(), "/tasks/"+url.PathEscape(gid)+"/stories", url.Values{"opt_fields": {storyFields}}, payload, &st)
	s.invalidateMutation(gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, toStory(st))
}

// invalidateStory drops only what a comment change affects: that task's detail and its row counts.
func (s *Server) invalidateStory(taskGID string) {
	if taskGID != "" {
		s.task.Invalidate(taskGID)
		s.counts.Invalidate(taskGID)
	}
}

// handlePatchStory edits a comment: PUT /stories/{gid} with any of text|html_text, is_pinned, liked.
// ?task= names the parent task whose cache is dropped.
func (s *Server) handlePatchStory(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Text     *string `json:"text"`
		HTMLText *string `json:"html_text"`
		IsPinned *bool   `json:"is_pinned"`
		Liked    *bool   `json:"liked"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid body")
		return
	}
	payload := map[string]any{}
	switch {
	case body.HTMLText != nil:
		h := strings.TrimSpace(*body.HTMLText)
		if !strings.HasPrefix(h, "<body>") || !strings.HasSuffix(h, "</body>") || h == "<body></body>" {
			badRequest(w, "html_text must be non-empty and wrapped in <body>")
			return
		}
		payload["html_text"] = h
	case body.Text != nil:
		if strings.TrimSpace(*body.Text) == "" {
			badRequest(w, "text must not be empty")
			return
		}
		payload["text"] = *body.Text
	}
	if body.IsPinned != nil {
		payload["is_pinned"] = *body.IsPinned
	}
	if body.Liked != nil {
		payload["liked"] = *body.Liked
	}
	if len(payload) == 0 {
		badRequest(w, "nothing to change")
		return
	}
	var st aStory
	err := s.ac.Put(r.Context(), "/stories/"+url.PathEscape(r.PathValue("gid")), url.Values{"opt_fields": {storyFields}}, payload, &st)
	s.invalidateStory(r.URL.Query().Get("task"))
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, toStory(st))
}

func (s *Server) handleDeleteStory(w http.ResponseWriter, r *http.Request) {
	_, err := s.ac.Do(r.Context(), http.MethodDelete, "/stories/"+url.PathEscape(r.PathValue("gid")), nil, nil)
	s.invalidateStory(r.URL.Query().Get("task"))
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

func (s *Server) handleInbox(w http.ResponseWriter, r *http.Request) {
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	n, err := s.getInbox(r.Context(), ws)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]any{"notifications": n})
}

// handleInboxRead: TODO(asana): the public "Mark notifications as read" endpoint path could not be
// confirmed from developers.asana.com (reference page marknotificationsasread exposes no path in its
// static HTML and /users/me/notifications/mark_read is "No matching route"). Implement once confirmed.
// handleInboxRead marks notifications read (or unread with "unread":true):
// POST /users/me/notifications/markRead|markUnread {"data":{workspace, notification_gids}} (1..50 gids).
func (s *Server) handleInboxRead(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Workspace string   `json:"workspace"`
		GIDs      []string `json:"gids"`
		Unread    bool     `json:"unread"`
	}
	if err := decodeBody(r, &body); err != nil || len(body.GIDs) == 0 || len(body.GIDs) > 50 {
		badRequest(w, "gids must have 1..50 notification gids")
		return
	}
	ctx := r.Context()
	if body.Workspace == "" {
		ws, err := s.defaultWorkspace(ctx)
		if err != nil {
			writeErr(w, err)
			return
		}
		body.Workspace = ws
	}
	op := "markRead"
	if body.Unread {
		op = "markUnread"
	}
	var out struct {
		FailedGIDs []string `json:"failed_gids"`
	}
	err := s.ac.Post(ctx, "/users/me/notifications/"+op, nil, map[string]any{"workspace": body.Workspace, "notification_gids": body.GIDs}, &out)
	s.inbox.InvalidateAll()
	if err != nil {
		writeErr(w, err)
		return
	}
	if out.FailedGIDs == nil {
		out.FailedGIDs = []string{}
	}
	writeJSON(w, 200, map[string]any{"ok": true, "failed_gids": out.FailedGIDs})
}

// ---- image proxy ----

func imageURLAllowed(raw string) (*url.URL, bool) {
	u, err := url.Parse(raw)
	if err != nil || u.Scheme != "https" || u.User != nil {
		return nil, false
	}
	if p := u.Port(); p != "" && p != "443" {
		return nil, false
	}
	h := strings.ToLower(u.Hostname())
	// 프로필 사진은 asanausercontent.com 에서 내려온다(실측).
	ok := h == "asana.com" || strings.HasSuffix(h, ".asana.com") ||
		h == "asanausercontent.com" || strings.HasSuffix(h, ".asanausercontent.com") ||
		h == "s3.amazonaws.com" || strings.HasSuffix(h, ".s3.amazonaws.com") ||
		strings.HasSuffix(h, ".cloudfront.net")
	return u, ok
}

const maxImageBytes = 8 << 20

func (s *Server) handleImage(w http.ResponseWriter, r *http.Request) {
	raw := r.URL.Query().Get("url")
	u, ok := imageURLAllowed(raw)
	if !ok {
		badRequest(w, "url host not allowed")
		return
	}
	key := u.String()
	img, ct, hit := s.images.Get(key)
	if !hit {
		ci, err := s.imgSF.Do(r.Context(), key, func(ctx context.Context) (cachedImage, error) {
			req, err := http.NewRequestWithContext(ctx, http.MethodGet, key, nil) // no Authorization header
			if err != nil {
				return cachedImage{}, err
			}
			resp, err := s.imgClient.Do(req)
			if err != nil {
				return cachedImage{}, errors.New("image fetch failed")
			}
			defer resp.Body.Close()
			if resp.StatusCode != 200 {
				return cachedImage{}, &asana.Error{Status: http.StatusBadGateway, Message: fmt.Sprintf("image upstream status %d", resp.StatusCode)}
			}
			data, err := io.ReadAll(io.LimitReader(resp.Body, maxImageBytes+1))
			if err != nil || len(data) > maxImageBytes {
				return cachedImage{}, errors.New("image too large or unreadable")
			}
			// 프로필 사진 버킷은 Content-Type 을 binary/octet-stream 으로 주므로 헤더 대신 바이트로 판정한다.
			ct := http.DetectContentType(data)
			if !strings.HasPrefix(ct, "image/") {
				return cachedImage{}, errors.New("upstream is not an image")
			}
			s.images.Put(key, data, ct)
			return cachedImage{data, ct}, nil
		})
		if err != nil {
			writeErr(w, err)
			return
		}
		img, ct = ci.data, ci.ct
	}
	w.Header().Set("Content-Type", ct)
	w.Header().Set("Cache-Control", "private, max-age=86400")
	w.Header().Set("X-Content-Type-Options", "nosniff")
	w.Write(img)
}

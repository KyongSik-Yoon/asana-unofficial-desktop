// Package localapi serves docs/IPC.md over a Unix-domain socket.
package localapi

import (
	"bytes"
	"context"
	"encoding/csv"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"
	"unicode"

	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/asana"
	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/config"
)

const (
	taskRowFields = "gid,name,completed,completed_at,due_on,due_at,start_on,resource_subtype," +
		"assignee.gid,assignee.name,assignee.photo.image_60x60,assignee_section.gid," +
		"projects.gid,projects.name,projects.color,projects.icon,projects.public,projects.privacy_setting," +
		"num_subtasks,num_likes,liked,parent.gid,parent.name," +
		"parent.projects.gid,parent.projects.name,parent.projects.color,parent.projects.icon," +
		"memberships.project.gid,memberships.section.gid," +
		"custom_type.gid,custom_type.name,custom_type_status_option.gid,custom_type_status_option.name,custom_type_status_option.color," +
		"followers.gid,followers.name,followers.photo.image_60x60," +
		"tags.gid,tags.name,tags.color," +
		"custom_fields.gid,custom_fields.name,custom_fields.type,custom_fields.display_value," +
		"custom_fields.enum_value.gid,custom_fields.enum_value.name,custom_fields.enum_value.color," +
		"custom_fields.multi_enum_values.gid,custom_fields.multi_enum_values.name,custom_fields.multi_enum_values.color," +
		"custom_fields.number_value,custom_fields.text_value,custom_fields.date_value.date," +
		"created_at,modified_at,created_by.gid,created_by.name,created_by.photo.image_60x60"
	taskDetailFields = taskRowFields + ",notes,html_notes,approval_status," +
		"permalink_url," +
		"memberships.project.name,memberships.project.color,memberships.project.icon,memberships.section.name," +
		"custom_fields.enabled,custom_fields.enum_options.gid,custom_fields.enum_options.name,custom_fields.enum_options.color,custom_fields.enum_options.enabled," +
		"dependencies.gid,dependencies.name,dependencies.completed,dependents.gid,dependents.name,dependents.completed"
	storyFields = "gid,type,resource_subtype,text,html_text,created_at,created_by.gid,created_by.name," +
		"created_by.photo.image_60x60,num_likes,liked,is_pinned,is_editable,is_edited,permalink_url," +
		"comment_gid,anchor_gid," +
		"reaction_summary.emoji_base,reaction_summary.count,reaction_summary.reacted"
	notifFields = "created_at,is_read,created_by.gid,created_by.name,created_by.photo.image_60x60,story.gid," +
		"story.comment_gid,story.anchor_gid,story.is_edited," +
		"story.text,story.html_text,story.num_likes,story.liked," +
		"story.reaction_summary.emoji_base,story.reaction_summary.count,story.reaction_summary.reacted," +
		"story.story.gid,story.story.text,story.story.html_text,story.story.num_likes,story.story.liked," +
		"story.story.reaction_summary.emoji_base,story.story.reaction_summary.count,story.story.reaction_summary.reacted," +
		"story_resource_subtype,work_objects.gid,work_objects.name,work_objects.resource_type," +
		"work_objects.projects.name,work_objects.projects.color,work_objects.projects.icon"

	maxListItems    = 500
	recentCompleted = 90 * 24 * time.Hour

	attachmentFields = "name,host,view_url,download_url,created_at,size"
	projectFields    = "gid,name,color,icon,permalink_url,notes,due_on,start_on,owner.name,owner.photo.image_60x60,team.name," +
		"privacy_setting,members.name,members.photo.image_60x60,current_status_update.status_type,current_status_update.title," +
		"custom_field_settings.custom_field.gid,custom_field_settings.custom_field.name,custom_field_settings.custom_field.description,custom_field_settings.custom_field.type," +
		"custom_field_settings.custom_field.enabled,custom_field_settings.custom_field.enum_options.gid," +
		"custom_field_settings.custom_field.enum_options.name,custom_field_settings.custom_field.enum_options.color," +
		"custom_field_settings.custom_field.enum_options.enabled"
	projectOverviewFields = "gid,name,notes,due_on,start_on,owner.name,owner.photo.image_60x60,team.name," +
		"privacy_setting,members.name,members.photo.image_60x60," +
		"project_brief.gid,project_brief.title,project_brief.text,project_brief.html_text"
	projectListFields = "gid,name,color,icon,owner.gid,owner.name,owner.photo.image_60x60," +
		"team.gid,team.name,privacy_setting,modified_at," +
		"current_status_update.status_type,current_status_update.title"
	portfolioFields = "gid,name,color,permalink_url,owner.gid,owner.name,owner.photo.image_60x60," +
		"current_status_update.status_type,current_status_update.title"
	portfolioItemFields = "gid,name,resource_type,color,icon,owner.gid,owner.name,owner.photo.image_60x60," +
		"due_on,current_status_update.status_type,current_status_update.title"
	teamFields        = "gid,name,description,html_description,visibility,permalink_url"
	teamUserFields    = "gid,name,email,photo.image_60x60"
	maxProjectsList   = 200
	maxPortfolioItems = 200
	maxTeamUsers      = 200
	maxTeamProjects   = 200
	maxUploadBytes    = 100 << 20 // Asana: 100MB per file
	maxCSVImportBytes = 5 << 20   // CSV 가져오기 최대 5MB
	maxCSVImportRows  = 200       // CSV 가져오기 최대 200행
	maxDupSectionTask = 50        // 섹션 복제 시 최대 50개 작업
)

type inboxTaskMeta struct {
	Projects        []ProjectRef
	ParentProjects  []ProjectRef
	Parent          *WorkObject
	Completed       bool
	ResourceSubtype string
	CustomStatus    *CustomStatus
	NumLikes        int
}

// Server implements the IPC contract.
type Server struct {
	acPtr            atomic.Pointer[asana.Client] // nil when no token was found
	workspace        string                       // preferred workspace gid from config ("" = first)
	me               *ttlMap[*Me]
	sidebar          *ttlMap[*Sidebar]
	myTasks          *ttlMap[*MyTasks]
	projects         *ttlMap[[]ProjectSummary]
	project          *ttlMap[*ProjectView]
	projectOverview  *ttlMap[*ProjectOverview]
	projectCustomize *ttlMap[*ProjectCustomize]
	portfolios       *ttlMap[[]PortfolioRef]
	portfolioDetail  *ttlMap[*PortfolioDetail]
	teamDetail       *ttlMap[*TeamDetail]
	userProfile      *ttlMap[*UserProfile]
	task             *ttlMap[*TaskDetail]
	inbox            *ttlMap[InboxPage]
	assigned         *ttlMap[[]TaskRow]
	search           *ttlMap[[]TaskRow]
	// taskMeta: 수신함 카드 위 프로젝트·상태·완료 정보(알림은 work_objects 상세를 비워 준다)
	taskMeta         *ttlMap[inboxTaskMeta]
	storyMeta        *ttlMap[Story]
	storyMiss        *ttlMap[bool]
	inboxTaskStories *ttlMap[[]Story]
	storyReactions   *ttlMap[[]UserRef]
	taskLikes      *ttlMap[[]UserRef]
	// counts: 목록 행의 댓글·첨부·미완료 하위 작업 수·커버 이미지(작업별 10분 캐시)
	counts         *ttlMap[Counts]
	typeahead      *ttlMap[*Typeahead]
	listGIDs       *ttlMap[string]
	customTypes    *ttlMap[[]CustomStatusOption]
	images         *imageCache
	imgSF          singleflightGroup[cachedImage]
	imgClient      *http.Client
	hub            *hub
	quit           chan struct{}
	quitOnce       sync.Once
	eventsEvery    time.Duration
	sigEvery       time.Duration
	heartbeat      time.Duration
	pollGrace      time.Duration // grace window before cancelling poll on 0 SSE clients
	pollLog        pollLogLimiter // keeps a sustained outage from logging one line per poll tick
	dupTimeout     time.Duration // max wait for a duplicate-task job
	projJobTimeout time.Duration // max wait for a project duplicate/template job
	dupBackoff     time.Duration // first job poll interval (grows x1.5 up to dupBackoffMax)
	demoMode       bool          // 데모 모드에서는 토큰 저장 차단
	tokenBaseURL   string        // 비어 있으면 기본 Asana API, 테스트에서 업스트림 대체용
}

// SetDemoMode는 데모 모드 여부를 설정한다.
func (s *Server) SetDemoMode(v bool) {
	s.demoMode = v
}

// SetTokenBaseURL은 토큰 검증 시 사용할 업스트림 베이스 URL을 설정한다(테스트용).
func (s *Server) SetTokenBaseURL(base string) {
	s.tokenBaseURL = base
}

func (s *Server) client() *asana.Client {
	return s.acPtr.Load()
}

// SetClient atomically replaces the Asana API client (e.g. on SIGHUP token reload) and clears all caches.
func (s *Server) SetClient(ac *asana.Client) {
	s.acPtr.Store(ac)
	s.invalidateAllCaches()
}

func (s *Server) invalidateAllCaches() {
	s.me.InvalidateAll()
	s.sidebar.InvalidateAll()
	s.myTasks.InvalidateAll()
	s.projects.InvalidateAll()
	s.project.InvalidateAll()
	s.projectOverview.InvalidateAll()
	s.projectCustomize.InvalidateAll()
	s.portfolios.InvalidateAll()
	s.portfolioDetail.InvalidateAll()
	s.teamDetail.InvalidateAll()
	s.userProfile.InvalidateAll()
	s.task.InvalidateAll()
	s.inbox.InvalidateAll()
	s.assigned.InvalidateAll()
	s.search.InvalidateAll()
	s.taskMeta.InvalidateAll()
	s.storyMeta.InvalidateAll()
	s.storyMiss.InvalidateAll()
	s.inboxTaskStories.InvalidateAll()
	s.storyReactions.InvalidateAll()
	s.taskLikes.InvalidateAll()
	s.counts.InvalidateAll()
	s.typeahead.InvalidateAll()
	s.listGIDs.InvalidateAll()
	s.customTypes.InvalidateAll()
}

type cachedImage struct {
	data []byte
	ct   string
}

func checkAllowedRedirect(req *http.Request, via []*http.Request) error {
	if len(via) >= 3 {
		return errors.New("too many redirects")
	}
	if _, ok := imageURLAllowed(req.URL.String()); !ok {
		return errors.New("redirect to disallowed host")
	}
	return nil
}

// New builds a Server. ac may be nil (unauthenticated: /health works, /v1 returns 401).
func New(ac *asana.Client, workspaceGID string) *Server {
	s := &Server{
		workspace:        workspaceGID,
		me:               newTTLMap[*Me](10*time.Minute, 16),
		sidebar:          newTTLMap[*Sidebar](5*time.Minute, 32),
		myTasks:          newTTLMap[*MyTasks](30*time.Second, 64),
		projects:         newTTLMap[[]ProjectSummary](60*time.Second, 64),
		project:          newTTLMap[*ProjectView](30*time.Second, 256),
		projectOverview:  newTTLMap[*ProjectOverview](60*time.Second, 256),
		projectCustomize: newTTLMap[*ProjectCustomize](60*time.Second, 256),
		portfolios:       newTTLMap[[]PortfolioRef](60*time.Second, 64),
		portfolioDetail:  newTTLMap[*PortfolioDetail](60*time.Second, 256),
		teamDetail:       newTTLMap[*TeamDetail](60*time.Second, 256),
		userProfile:      newTTLMap[*UserProfile](60*time.Second, 256),
		task:             newTTLMap[*TaskDetail](15*time.Second, 512),
		assigned:         newTTLMap[[]TaskRow](60*time.Second, 64),
		search:           newTTLMap[[]TaskRow](30*time.Second, 256),
		taskMeta:         newTTLMap[inboxTaskMeta](10*time.Minute, 2048),
		storyMeta:        newTTLMap[Story](10*time.Minute, 512),
		storyMiss:        newTTLMap[bool](60*time.Second, 512),
		inboxTaskStories: newTTLMap[[]Story](2*time.Minute, 256),
		storyReactions:   newTTLMap[[]UserRef](60*time.Second, 256),
		taskLikes:        newTTLMap[[]UserRef](60*time.Second, 256),
		counts:           newTTLMap[Counts](10*time.Minute, 2048),
		inbox:            newTTLMap[InboxPage](30*time.Second, 64),
		typeahead:        newTTLMap[*Typeahead](typeaheadTTL, 512),
		listGIDs:         newTTLMap[string](10*time.Minute, 64),
		customTypes:      newTTLMap[[]CustomStatusOption](customTypeTTL, 512),
		images:           newImageCache(32 << 20),
		quit:             make(chan struct{}),
		eventsEvery:      15 * time.Second,
		sigEvery:         60 * time.Second,
		heartbeat:        25 * time.Second,
		pollGrace:        1 * time.Second,
		dupTimeout:       10 * time.Second,
		projJobTimeout:   30 * time.Second,
		dupBackoff:       300 * time.Millisecond,
	}
	s.acPtr.Store(ac)
	s.imgClient = &http.Client{
		Timeout:       20 * time.Second,
		CheckRedirect: checkAllowedRedirect,
	}
	s.hub = newHub(s)
	return s
}

// Handler returns the HTTP handler.
func (s *Server) Handler() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /health", s.handleHealth)
	mux.HandleFunc("POST /v1/auth/token", s.handleSetToken)
	v1 := func(pattern string, h http.HandlerFunc) {
		mux.HandleFunc(pattern, func(w http.ResponseWriter, r *http.Request) {
			if s.client() == nil {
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
	v1("GET /v1/search", s.handleSearch)
	v1("GET /v1/projects", s.handleProjects)
	v1("POST /v1/projects", s.handleCreateProject)
	v1("GET /v1/users/{gid}", s.handleUserProfile)
	v1("GET /v1/projects/{gid}", s.handleProject)
	v1("GET /v1/projects/{gid}/overview", s.handleProjectOverview)
	v1("GET /v1/projects/{gid}/customize", s.handleProjectCustomize)
	v1("POST /v1/projects/{gid}/custom-fields", s.handleProjectAddCustomField)
	v1("DELETE /v1/projects/{gid}/custom-fields/{field}", s.handleProjectRemoveCustomField)
	v1("POST /v1/task-templates/{gid}/instantiate", s.handleInstantiateTaskTemplate)
	v1("GET /v1/tasks/{gid}", s.handleTask)
	v1("GET /v1/tasks/{gid}/likes", s.handleTaskLikes)
	v1("POST /v1/tags", s.handleCreateTag)
	v1("PATCH /v1/tasks/{gid}", s.handlePatchTask)
	v1("DELETE /v1/tasks/{gid}", s.handleDeleteTask)
	v1("POST /v1/tasks", s.handleCreateTask)
	v1("POST /v1/tasks/{gid}/move", s.handleMoveTask)
	v1("POST /v1/tasks/{gid}/subtasks", s.handleCreateSubtask)
	v1("POST /v1/tasks/{gid}/attachments", s.handleUpload)
	v1("GET /v1/attachments/{gid}/file", s.handleAttachmentFile)
	v1("DELETE /v1/attachments/{gid}", s.handleDeleteAttachment)
	v1("GET /v1/stories/{gid}/reactions", s.handleStoryReactions)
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
	v1("POST /v1/projects/{gid}/import-csv", s.handleImportProjectCSV)
	v1("GET /v1/portfolios", s.handlePortfolios)
	v1("GET /v1/portfolios/{gid}", s.handlePortfolioDetail)
	v1("POST /v1/portfolios", s.handleCreatePortfolio)
	v1("POST /v1/portfolios/{gid}/items", s.handlePortfolioItem)
	v1("DELETE /v1/portfolios/{gid}/items/{item}", s.handlePortfolioRemoveItem)
	v1("GET /v1/teams/{gid}", s.handleTeamDetail)
	v1("POST /v1/teams", s.handleCreateTeam)
	v1("POST /v1/invite", s.handleInvite)
	v1("DELETE /v1/teams/{gid}/members/{user}", s.handleRemoveTeamMember)
	v1("POST /v1/goals", s.handleCreateGoal)
	v1("DELETE /v1/projects/{gid}", s.handleDeleteProject)
	v1("PATCH /v1/sections/{gid}", s.handleRenameSection)
	v1("DELETE /v1/sections/{gid}", s.handleDeleteSection)
	v1("POST /v1/sections/{gid}/duplicate", s.handleDuplicateSection)
	v1("POST /v1/tasks/{gid}/duplicate", s.handleDuplicateTask)
	v1("POST /v1/tasks/{gid}/comments", s.handleComment)
	v1("GET /v1/typeahead", s.handleTypeahead)
	v1("GET /v1/inbox", s.handleInbox)
	v1("POST /v1/inbox/read", s.handleInboxRead)
	v1("GET /v1/image", s.handleImage)
	v1("GET /v1/events", s.handleEvents)
	return mux
}

var listenUmaskMu sync.Mutex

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
	// 소켓 생성 시점의 umask 를 0177 로 제한해 listen~chmod 사이의 권한 TOCTOU 를 막는다.
	listenUmaskMu.Lock()
	oldMask := syscall.Umask(0o177)
	ln, err := net.Listen("unix", sock)
	syscall.Umask(oldMask)
	listenUmaskMu.Unlock()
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
	s.hub.stop()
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
		if code >= 500 {
			log.Printf("asanad: upstream error (%d): %v", code, err)
		}
		writeJSON(w, code, errBody{ae.Message, ae.Status})
	case errors.Is(err, context.DeadlineExceeded):
		log.Printf("asanad: upstream timeout: %v", err)
		writeJSON(w, http.StatusGatewayTimeout, errBody{"upstream timeout", http.StatusGatewayTimeout})
	default:
		log.Printf("asanad: upstream error (502): %v", err)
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
		if err := s.client().Get(ctx, "/users/me", q, &raw); err != nil {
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

func isPlanPermOrNotFound(err error) bool {
	var ae *asana.Error
	return errors.As(err, &ae) && (ae.Status == http.StatusPaymentRequired || ae.Status == http.StatusForbidden || ae.Status == http.StatusNotFound)
}

func (s *Server) getSidebar(ctx context.Context, ws string) (*Sidebar, error) {
	return s.sidebar.GetCond(ctx, ws, func(ctx context.Context) (*Sidebar, bool, error) {
		ac := s.client()
		out := &Sidebar{Favorites: []ProjectRef{}, Projects: []ProjectRef{}, Teams: []Ref{}, Portfolios: []ProjectRef{}}
		var favs []aProject
		var teams []aRef
		var ports []aProject
		var teamsErr error
		var portsPartial atomic.Bool
		err := par(
			func() (err error) {
				favs, err = asana.GetAll[aProject](ctx, ac, "/users/me/favorites", url.Values{
					"resource_type": {"project"}, "workspace": {ws}, "opt_fields": {"gid,name,color,icon"}}, 100)
				return
			},
			func() error {
				teams, teamsErr = asana.GetAll[aRef](ctx, ac, "/users/me/teams", url.Values{
					"workspace": {ws}, "opt_fields": {"gid,name"}}, 100)
				return nil
			},
			func() error {
				// 포트폴리오는 유료 플랜 전용(402/403)이거나 미지원(404)일 수 있다. 일시적 오류(401/429/5xx)는 빈 결과로 캐시 오염시키지 않는다.
				if perr := ac.Get(ctx, "/portfolios", url.Values{
					"workspace": {ws}, "owner": {"me"}, "limit": {"100"}, "opt_fields": {"gid,name,color"}}, &ports); perr != nil {
					if !isPlanPermOrNotFound(perr) {
						portsPartial.Store(true)
						log.Printf("asanad: sidebar portfolios fetch failed (skipping cache): %v", perr)
					}
				}
				return nil
			},
		)
		if err != nil {
			return nil, false, err
		}
		if teamsErr != nil { // personal workspaces have no teams
			var ae *asana.Error
			if !errors.As(teamsErr, &ae) || ae.Status >= 500 || ae.Status == 401 || ae.Status == 429 {
				return nil, false, teamsErr
			}
			teams = nil
		}
		out.Favorites = projectRefs(favs)
		out.Teams = refs(teams)
		out.Portfolios = projectRefs(ports)

		// 팀별 프로젝트 조회: 100개 상한에 도달하면 남은 팀 호출을 조기 중단한다.
		perTeam, teamsPartial, err := fetchSidebarTeamProjects(ctx, teams, func(c context.Context, teamGID string) ([]aProject, error) {
			return asana.GetAll[aProject](c, ac, "/teams/"+url.PathEscape(teamGID)+"/projects", url.Values{
				"archived": {"false"}, "opt_fields": {"gid,name,color,icon"}}, 100)
		})
		if err != nil {
			return nil, false, err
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
				if len(out.Projects) >= 100 {
					break outer
				}
			}
		}
		return out, !portsPartial.Load() && !teamsPartial, nil
	})
}

// fetchSidebarTeamProjects fetches projects per team with concurrency 4 and early-cancels remaining
// teams once 100 unique projects are collected. Only context.Canceled caused by our own cancelTeams()
// is ignored. If a real upstream error occurs after the 100-project cap is already reached, it returns
// the collected projects with partial=true (skipping cache, matching portsPartial) instead of failing
// the whole sidebar; if a real error occurs before the cap is reached, it fails with that error.
func fetchSidebarTeamProjects(
	ctx context.Context,
	teams []aRef,
	fetch func(ctx context.Context, teamGID string) ([]aProject, error),
) ([][]aProject, bool, error) {
	perTeam := make([][]aProject, len(teams))
	if len(teams) == 0 {
		return perTeam, false, nil
	}
	teamCtx, cancelTeams := context.WithCancel(ctx)
	defer cancelTeams()
	var (
		seenMu     sync.Mutex
		seenQuick  = make(map[string]bool, 100)
		capReached atomic.Bool
		partial    atomic.Bool
		errOnce    sync.Once
		firstErr   error
	)
	sem := make(chan struct{}, 4)
	fns := make([]func() error, len(teams))
	for i, t := range teams {
		fns[i] = func() error {
			select {
			case sem <- struct{}{}:
				defer func() { <-sem }()
			case <-teamCtx.Done():
				return nil
			}
			if teamCtx.Err() != nil {
				return nil
			}
			ps, terr := fetch(teamCtx, t.GID)
			if terr != nil {
				// 우리가 일으킨 cancelTeams()로 인한 context.Canceled 만 무시한다.
				if errors.Is(terr, context.Canceled) && ctx.Err() == nil && teamCtx.Err() != nil {
					return nil
				}
				// 이미 100개 상한을 채운 뒤 다른 팀에서 실제 오류가 났다면 사이드바를 비우지 않고 부분 결과로 반환하되 캐시는 건너뛴다.
				if capReached.Load() {
					partial.Store(true)
					log.Printf("asanad: sidebar team %s projects fetch failed after cap (skipping cache): %v", t.GID, terr)
					return nil
				}
				errOnce.Do(func() {
					firstErr = terr
					cancelTeams()
				})
				return nil
			}
			perTeam[i] = ps
			seenMu.Lock()
			for _, p := range ps {
				seenQuick[p.GID] = true
			}
			reached := len(seenQuick) >= 100
			seenMu.Unlock()
			if reached {
				capReached.Store(true)
				cancelTeams()
			}
			return nil
		}
	}
	if err := par(fns...); err != nil {
		return nil, false, err
	}
	if firstErr != nil {
		if capReached.Load() {
			partial.Store(true)
			log.Printf("asanad: sidebar team projects partial failure after cap (skipping cache): %v", firstErr)
			return perTeam, true, nil
		}
		return nil, false, firstErr
	}
	return perTeam, partial.Load(), nil
}

func (s *Server) userTaskListGID(ctx context.Context, ws string) (string, error) {
	return s.listGIDs.Get(ctx, ws, func(ctx context.Context) (string, error) {
		var l aRef
		if err := s.client().Get(ctx, "/users/me/user_task_list", url.Values{"workspace": {ws}, "opt_fields": {"gid"}}, &l); err != nil {
			return "", err
		}
		return l.GID, nil
	})
}

func completedSince(d time.Duration) string {
	return time.Now().Add(-d).UTC().Format(time.RFC3339)
}

func (s *Server) getMyTasks(ctx context.Context, ws string, allCompleted bool) (*MyTasks, error) {
	key := ws
	if allCompleted {
		key = ws + "|all"
	}
	return s.myTasks.Get(ctx, key, func(ctx context.Context) (*MyTasks, error) {
		ac := s.client()
		list, err := s.userTaskListGID(ctx, ws)
		if err != nil {
			return nil, err
		}
		var secs []aRef
		var tasks []aTask
		err = par(
			func() (err error) {
				secs, err = asana.GetAll[aRef](ctx, ac, "/projects/"+list+"/sections", url.Values{"opt_fields": {"gid,name"}}, maxListItems)
				return
			},
			func() (err error) {
				q := url.Values{"opt_fields": {taskRowFields}}
				if !allCompleted {
					q.Set("completed_since", completedSince(recentCompleted))
				}
				tasks, err = asana.GetAll[aTask](ctx, ac, "/user_task_lists/"+list+"/tasks", q, maxListItems)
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
		ac := s.client()
		var p aProject
		var secs []aRef
		var tasks []aTask
		err := par(
			func() error {
				return ac.Get(ctx, "/projects/"+url.PathEscape(gid), url.Values{"opt_fields": {projectFields}}, &p)
			},
			func() (err error) {
				secs, err = asana.GetAll[aRef](ctx, ac, "/projects/"+url.PathEscape(gid)+"/sections", url.Values{"opt_fields": {"gid,name"}}, maxListItems)
				return
			},
			func() (err error) {
				tasks, err = asana.GetAll[aTask](ctx, ac, "/projects/"+url.PathEscape(gid)+"/tasks", url.Values{
					"opt_fields": {taskRowFields}}, maxListItems)
				return
			},
		)
		if err != nil {
			return nil, err
		}
		ab := s.customTypeOptions(ctx, tasks)
		out := &ProjectView{GID: p.GID, Name: p.Name, Color: p.Color, Icon: p.Icon, PermalinkURL: p.PermalinkURL,
			Sections: refs(secs), Tasks: make([]TaskRow, 0, len(tasks)),
			Notes: p.Notes, DueOn: p.DueOn, StartOn: p.StartOn, Owner: p.Owner.ref(), PrivacySetting: p.PrivacySetting,
			Members: []UserRef{}, CustomFieldSettings: []CustomField{}}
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
		for _, s := range p.CustomFieldSettings {
			if s.CustomField != nil && s.CustomField.GID != "" {
				out.CustomFieldSettings = append(out.CustomFieldSettings, toCustomField(*s.CustomField))
			}
		}
		// 프로젝트 작업들에 공통으로 쓰이는 커스텀 타입(예: "클라라 이슈")을 감지해 "+ Add <유형>" 버튼에 쓴다(동률 시 GID 오름차순).
		typeCounts := map[string]int{}
		typeNames := map[string]string{}
		for _, t := range tasks {
			out.Tasks = append(out.Tasks, toRow(t, sectionIn(t, gid), ab))
			if t.CustomType != nil && t.CustomType.Name != "" {
				typeCounts[t.CustomType.GID]++
				typeNames[t.CustomType.GID] = t.CustomType.Name
			}
		}
		bestGID, bestN := "", 0
		for g, n := range typeCounts {
			if n > bestN || (n == bestN && (bestGID == "" || g < bestGID)) {
				bestGID, bestN = g, n
			}
		}
		if bestGID != "" {
			out.DefaultCustomType = &CustomType{GID: bestGID, Name: typeNames[bestGID]}
		}
		return out, nil
	})
}

func (s *Server) getProjectOverview(ctx context.Context, gid string) (*ProjectOverview, error) {
	return s.projectOverview.Get(ctx, gid, func(ctx context.Context) (*ProjectOverview, error) {
		ac := s.client()
		var p aProject
		var updates []struct {
			GID       string `json:"gid"`
			Type      string `json:"status_type"`
			Title     string `json:"title"`
			Text      string `json:"text"`
			HTMLText  string `json:"html_text"`
			CreatedAt string `json:"created_at"`
			CreatedBy *aUser `json:"created_by"`
		}
		err := par(
			func() error {
				return ac.Get(ctx, "/projects/"+url.PathEscape(gid), url.Values{"opt_fields": {projectOverviewFields}}, &p)
			},
			func() error {
				if e := ac.Get(ctx, "/status_updates", url.Values{
					"parent": {gid}, "limit": {"20"},
					"opt_fields": {"gid,status_type,title,text,html_text,created_at,created_by.gid,created_by.name,created_by.photo.image_60x60"},
				}, &updates); e != nil {
					if isPlanPermOrNotFound(e) {
						return nil
					}
					return e
				}
				return nil
			},
		)
		if err != nil {
			return nil, err
		}
		out := &ProjectOverview{
			GID: p.GID, Name: p.Name, Notes: p.Notes, DueOn: p.DueOn, StartOn: p.StartOn,
			Owner: p.Owner.ref(), PrivacySetting: p.PrivacySetting,
			Members: []UserRef{}, StatusUpdates: []StatusUpdate{},
		}
		if p.Team != nil && p.Team.GID != "" {
			out.Team = &Ref{GID: p.Team.GID, Name: p.Team.Name}
		}
		for _, m := range p.Members {
			if u := m.ref(); u != nil {
				out.Members = append(out.Members, *u)
			}
		}
		if p.ProjectBrief != nil && p.ProjectBrief.GID != "" {
			out.Brief = &ProjectBrief{GID: p.ProjectBrief.GID, Title: p.ProjectBrief.Title, Text: p.ProjectBrief.Text, HTMLText: p.ProjectBrief.HTMLText}
		}
		for _, u := range updates {
			out.StatusUpdates = append(out.StatusUpdates, StatusUpdate{
				GID: u.GID, Type: u.Type, Title: u.Title, Text: u.Text, HTMLText: u.HTMLText,
				CreatedAt: u.CreatedAt, CreatedBy: u.CreatedBy.ref(),
			})
		}
		return out, nil
	})
}

var reInlineImg = regexp.MustCompile(`(?i)<img[^>]*data-asana-gid="(\d+)"[^>]*>`)

func (s *Server) getTask(ctx context.Context, gid string) (*TaskDetail, error) {
	return s.task.Get(ctx, gid, func(ctx context.Context) (*TaskDetail, error) {
		ac := s.client()
		var t aTask
		var subs []aTask
		var stories []aStory
		var atts []Attachment
		p := "/tasks/" + url.PathEscape(gid)
		err := par(
			func() (err error) {
				atts, err = asana.GetAll[Attachment](ctx, ac, "/attachments", url.Values{"parent": {gid}, "opt_fields": {attachmentFields}}, maxListItems)
				return
			},
			func() error { return ac.Get(ctx, p, url.Values{"opt_fields": {taskDetailFields}}, &t) },
			func() (err error) {
				subs, err = asana.GetAll[aTask](ctx, ac, p+"/subtasks", url.Values{"opt_fields": {taskRowFields}}, maxListItems)
				return
			},
			func() (err error) {
				stories, err = asana.GetAll[aStory](ctx, ac, p+"/stories", url.Values{"opt_fields": {storyFields}}, maxListItems)
				return
			},
		)
		if err != nil {
			return nil, err
		}
		// Asana 는 dependencies/dependents.name 을 펼쳐 주지 않는다 — 이름이 빈 것만 제한 동시성(4)으로 따로 받는다
		sem := make(chan struct{}, 4)
		var fns []func() error
		fillLinks := func(links []aTaskLink) {
			for i := range links {
				if links[i].Name != "" {
					continue
				}
				dep := &links[i]
				fns = append(fns, func() error {
					select {
					case sem <- struct{}{}:
						defer func() { <-sem }()
					case <-ctx.Done():
						return nil
					}
					var x aTaskLink
					if err := ac.Get(ctx, "/tasks/"+url.PathEscape(dep.GID), url.Values{"opt_fields": {"name,completed"}}, &x); err == nil {
						dep.Name = x.Name
						dep.Completed = x.Completed
					}
					return nil
				})
			}
		}
		fillLinks(t.Dependencies)
		fillLinks(t.Dependents)
		_ = par(fns...)
		d := toDetail(t, subs, stories, s.customTypeOptions(ctx, []aTask{t}, subs))
		// 설명·댓글 본문에 인라인 <img data-asana-gid="..."> 로 들어 있는 첨부는 inline_images 로 분리하고
		// Attachments 카드 목록에서 제외한다(웹과 일치).
		inline := map[string]bool{}
		collectInline := func(h string) {
			for _, m := range reInlineImg.FindAllStringSubmatch(h, -1) {
				inline[m[1]] = true
			}
		}
		collectInline(t.HTMLNotes)
		for _, st := range stories {
			if st.HTMLText != "" {
				collectInline(st.HTMLText)
			}
		}
		for _, a := range atts {
			if inline[a.GID] {
				u := a.DownloadURL
				if u == "" {
					u = a.ViewURL
				}
				if u != "" {
					d.InlineImages[a.GID] = u
				}
				continue
			}
			d.Attachments = append(d.Attachments, a)
		}
		return d, nil
	})
}

func (s *Server) getInbox(ctx context.Context, ws, offset string) (InboxPage, error) {
	key := ws
	if offset != "" {
		key = ws + "|" + offset
	}
	return s.inbox.GetCond(ctx, key, func(ctx context.Context) (InboxPage, bool, error) {
		out, partial, err := s.fetchInbox(ctx, ws, offset)
		return out, !partial, err
	})
}

func (s *Server) fetchInbox(ctx context.Context, ws, offset string) (InboxPage, bool, error) {
	q := url.Values{
		"workspace":  {ws},
		"limit":      {"50"},
		"opt_fields": {notifFields},
	}
	if offset != "" {
		q.Set("offset", offset)
	}
	env, err := s.client().Do(ctx, http.MethodGet, "/users/me/notifications", q, nil)
	if err != nil {
		return InboxPage{}, false, err
	}
	var raw []aNotification
	if len(env.Data) > 0 {
		if err := json.Unmarshal(env.Data, &raw); err != nil {
			return InboxPage{}, false, fmt.Errorf("asana: decode notifications: %w", err)
		}
	}
	var nextOffset *string
	if env.NextPage != nil && env.NextPage.Offset != "" {
		off := env.NextPage.Offset
		nextOffset = &off
	}
	out := make([]Notification, 0, len(raw))
	for _, n := range raw {
		out = append(out, toNotification(n))
	}
	partial := s.fillInboxTaskMeta(ctx, raw, out)
	// 작업 stories(inboxTaskStories)에서 스레드 부모와 반응/좋아요 대상 댓글을 먼저 한 번에 해결한다.
	if s.fillInboxThreads(ctx, out) {
		partial = true
	}
	// 작업 stories(최근 100건)에 없던 반응/좋아요 대상만 단건 GET /stories 로 폴백한다.
	if s.fillInboxReactionTargets(ctx, out) {
		partial = true
	}
	return InboxPage{Notifications: out, NextOffset: nextOffset}, partial, nil
}

func isReactionOrLikeNotif(subtype string) bool {
	return subtype == "story_reaction_added" || subtype == "comment_liked"
}

func applyTargetComment(n *Notification, target Story) {
	tg := target.GID
	n.StoryTargetGID = &tg
	if target.AnchorGID != nil && *target.AnchorGID != "" {
		ag := *target.AnchorGID
		n.StoryTargetAnchorGID = &ag
	}
	if target.CommentGID != nil && *target.CommentGID != "" {
		cg := *target.CommentGID
		n.StoryTargetCommentGID = &cg
	}
	if target.HTMLText != "" {
		n.StoryTargetHTMLText = target.HTMLText
		n.StoryTargetText = htmlToPlain(target.HTMLText)
	} else {
		n.StoryTargetText = target.Text
	}
	if n.StoryNumLikes == 0 && len(n.StoryReactions) == 0 {
		n.StoryNumLikes = target.NumLikes
		n.StoryLiked = target.Liked
		if len(target.ReactionSummary) > 0 {
			n.StoryReactions = append([]Reaction{}, target.ReactionSummary...)
		}
	}
}

// fillInboxReactionTargets is the fallback for story_reaction_added / comment_liked notifications
// whose reaction or target comment was not in the task's stories list.
// Resolves reaction_gid -> story.gid -> target comment via GET /stories/{gid}, with 10m positive
// cache (storyMeta) and 60s negative cache (storyMiss) for deleted/empty targets.
func (s *Server) fillInboxReactionTargets(ctx context.Context, out []Notification) bool {
	ac := s.client()
	type item struct {
		idx         int
		reactionGID string
		targetGID   string
	}
	var todo []item
	for i := range out {
		n := &out[i]
		if !isReactionOrLikeNotif(n.StoryResourceSubtype) || n.StoryTargetText != "" {
			continue
		}
		rxGID := ""
		if n.StoryGID != nil {
			rxGID = *n.StoryGID
		}
		tgGID := ""
		if n.StoryTargetGID != nil && *n.StoryTargetGID != "" && *n.StoryTargetGID != rxGID {
			tgGID = *n.StoryTargetGID
		}
		if tgGID == "" && rxGID == "" {
			continue
		}
		todo = append(todo, item{idx: i, reactionGID: rxGID, targetGID: tgGID})
	}
	if len(todo) == 0 {
		return false
	}
	var mu sync.Mutex
	var partial atomic.Bool
	sem := make(chan struct{}, 6)
	var fns []func() error
	for _, it := range todo {
		fns = append(fns, func() error {
			select {
			case sem <- struct{}{}:
				defer func() { <-sem }()
			case <-ctx.Done():
				partial.Store(true)
				return nil
			}
			targetGID := it.targetGID
			if targetGID == "" {
				if _, missed := s.storyMiss.Peek("rx:" + it.reactionGID); missed {
					return nil
				}
				rx, err := s.storyMeta.GetCond(ctx, "rx:"+it.reactionGID, func(ctx context.Context) (Story, bool, error) {
					var raw aStory
					if err := ac.Get(ctx, "/stories/"+url.PathEscape(it.reactionGID), url.Values{"opt_fields": {"gid,story.gid"}}, &raw); err != nil {
						return Story{}, false, err
					}
					st := toStory(raw)
					if st.TargetStoryGID == "" || st.TargetStoryGID == it.reactionGID {
						return st, false, nil
					}
					return st, true, nil
				})
				if err != nil {
					log.Printf("asanad: inbox reaction story %s fetch failed: %v", it.reactionGID, err)
					if isPlanPermOrNotFound(err) {
						s.storyMiss.Put("rx:"+it.reactionGID, true)
					} else {
						partial.Store(true)
					}
					return nil
				}
				if rx.TargetStoryGID == "" || rx.TargetStoryGID == it.reactionGID {
					s.storyMiss.Put("rx:"+it.reactionGID, true)
					return nil
				}
				targetGID = rx.TargetStoryGID
			}
			if _, missed := s.storyMiss.Peek("tg:" + targetGID); missed {
				return nil
			}
			st, err := s.storyMeta.GetCond(ctx, targetGID, func(ctx context.Context) (Story, bool, error) {
				var raw aStory
				q := url.Values{"opt_fields": {"gid,text,html_text,comment_gid,anchor_gid,num_likes,liked,reaction_summary.emoji_base,reaction_summary.count,reaction_summary.reacted"}}
				if err := ac.Get(ctx, "/stories/"+url.PathEscape(targetGID), q, &raw); err != nil {
					return Story{}, false, err
				}
				res := toStory(raw)
				if res.Text == "" && res.HTMLText == "" {
					log.Printf("asanad: inbox reaction target story %s returned empty text (negative-cached 60s)", targetGID)
					return res, false, nil
				}
				return res, true, nil
			})
			if err != nil {
				log.Printf("asanad: inbox reaction target story %s fetch failed: %v", targetGID, err)
				if isPlanPermOrNotFound(err) {
					s.storyMiss.Put("tg:"+targetGID, true)
				} else {
					partial.Store(true)
				}
				return nil
			}
			if st.Text == "" && st.HTMLText == "" {
				s.storyMiss.Put("tg:"+targetGID, true)
				return nil
			}
			mu.Lock()
			applyTargetComment(&out[it.idx], st)
			mu.Unlock()
			return nil
		})
	}
	_ = par(fns...)
	return partial.Load()
}

// fillInboxThreads fetches GET /tasks/{gid}/stories (2m TTL cache inboxTaskStories) once per distinct
// task that has either a threaded reply (story_anchor_gid != task_gid) or a reaction/like notification
// (story_reaction_added / comment_liked). It backfills story_comment_gid, attaches thread_parent,
// and resolves reaction/like target comments in-memory with zero extra GET /stories calls.
func (s *Server) fillInboxThreads(ctx context.Context, out []Notification) bool {
	ac := s.client()
	needTasks := map[string]struct{}{}
	byTask := map[string][]int{}
	for i := range out {
		n := &out[i]
		if len(n.WorkObjects) == 0 {
			continue
		}
		wo := n.WorkObjects[0]
		if wo.ResourceType != "task" || wo.GID == "" {
			continue
		}
		isComment := n.StoryResourceSubtype == "comment_added"
		isReaction := isReactionOrLikeNotif(n.StoryResourceSubtype)
		if !isComment && !isReaction {
			continue
		}
		byTask[wo.GID] = append(byTask[wo.GID], i)
		if isComment && n.StoryAnchorGID != nil && *n.StoryAnchorGID != "" && *n.StoryAnchorGID != wo.GID {
			needTasks[wo.GID] = struct{}{}
		}
		if isReaction && (n.StoryTargetText == "" || n.StoryTargetAnchorGID == nil) {
			needTasks[wo.GID] = struct{}{}
		}
	}
	if len(needTasks) == 0 {
		return false
	}
	const inboxStoryFields = "gid,type,resource_subtype,text,html_text,created_at," +
		"created_by.gid,created_by.name,created_by.photo.image_60x60," +
		"comment_gid,anchor_gid,story.gid," +
		"num_likes,liked,reaction_summary.emoji_base,reaction_summary.count,reaction_summary.reacted"
	var mu sync.Mutex
	var partial atomic.Bool
	sem := make(chan struct{}, 6)
	var fns []func() error
	for taskGID := range needTasks {
		idxs := byTask[taskGID]
		fns = append(fns, func() error {
			select {
			case sem <- struct{}{}:
				defer func() { <-sem }()
			case <-ctx.Done():
				partial.Store(true)
				return nil
			}
			stories, err := s.inboxTaskStories.Get(ctx, taskGID, func(ctx context.Context) ([]Story, error) {
				raw, err := asana.GetAll[aStory](ctx, ac, "/tasks/"+url.PathEscape(taskGID)+"/stories", url.Values{
					"opt_fields": {inboxStoryFields},
				}, 100)
				if err != nil {
					return nil, err
				}
				res := make([]Story, 0, len(raw))
				for _, r := range raw {
					if r.Type == "comment" || isReactionOrLikeNotif(r.ResourceSubtype) {
						res = append(res, toStory(r))
					}
				}
				return res, nil
			})
			if err != nil {
				log.Printf("asanad: inbox task %s stories fetch failed: %v", taskGID, err)
				if !isPlanPermOrNotFound(err) {
					partial.Store(true)
				}
				return nil
			}
			byGID := make(map[string]Story, len(stories))
			commentByStory := make(map[string]string, len(stories))
			parentByComment := make(map[string]Story, len(stories))
			for _, st := range stories {
				byGID[st.GID] = st
				if st.Type == "comment" && st.CommentGID != nil && *st.CommentGID != "" {
					cg := *st.CommentGID
					commentByStory[st.GID] = cg
					if st.AnchorGID == nil || *st.AnchorGID == "" || *st.AnchorGID == taskGID || *st.AnchorGID == cg {
						parentByComment[cg] = st
					}
				}
			}
			mu.Lock()
			for _, idx := range idxs {
				n := &out[idx]
				if n.StoryResourceSubtype == "comment_added" {
					if (n.StoryCommentGID == nil || *n.StoryCommentGID == "") && n.StoryGID != nil {
						if cg, ok := commentByStory[*n.StoryGID]; ok {
							cCopy := cg
							n.StoryCommentGID = &cCopy
						}
					}
					if n.StoryAnchorGID != nil && *n.StoryAnchorGID != "" && *n.StoryAnchorGID != taskGID {
						if p, ok := parentByComment[*n.StoryAnchorGID]; ok {
							n.ThreadParent = &ThreadComment{
								GID:       p.GID,
								CreatedAt: p.CreatedAt,
								CreatedBy: p.CreatedBy,
								Text:      p.Text,
								HTMLText:  p.HTMLText,
							}
						}
					}
				} else if isReactionOrLikeNotif(n.StoryResourceSubtype) && n.StoryGID != nil {
					tg := ""
					if n.StoryTargetGID != nil && *n.StoryTargetGID != "" && *n.StoryTargetGID != *n.StoryGID {
						tg = *n.StoryTargetGID
					} else if rx, ok := byGID[*n.StoryGID]; ok && rx.TargetStoryGID != "" && rx.TargetStoryGID != *n.StoryGID {
						tg = rx.TargetStoryGID
						tgCopy := tg
						n.StoryTargetGID = &tgCopy
					}
					if tg != "" {
						if target, ok := byGID[tg]; ok {
							if n.StoryTargetText == "" && (target.Text != "" || target.HTMLText != "") {
								applyTargetComment(n, target)
							} else {
								if target.AnchorGID != nil && *target.AnchorGID != "" {
									ag := *target.AnchorGID
									n.StoryTargetAnchorGID = &ag
								}
								if target.CommentGID != nil && *target.CommentGID != "" {
									cg := *target.CommentGID
									n.StoryTargetCommentGID = &cg
								}
							}
							// 반응 대상 댓글이 대댓글(anchor_gid != taskGID)이면 스레드 부모 댓글도 함께 보강한다.
							if target.AnchorGID != nil && *target.AnchorGID != "" && *target.AnchorGID != taskGID {
								if p, ok := parentByComment[*target.AnchorGID]; ok {
									n.ThreadParent = &ThreadComment{
										GID:       p.GID,
										CreatedAt: p.CreatedAt,
										CreatedBy: p.CreatedBy,
										Text:      p.Text,
										HTMLText:  p.HTMLText,
									}
								}
							}
						}
					}
				}
			}
			mu.Unlock()
			return nil
		})
	}
	_ = par(fns...)
	return partial.Load()
}

// fillInboxTaskMeta enriches task notifications with project, completed, resource_subtype and custom_status:
// one GET /tasks/{gid} per distinct task (10-minute cache, at most 6 in flight).
// Returns true if any task lookup failed transiently (caller should avoid caching partial inbox data).
func (s *Server) fillInboxTaskMeta(ctx context.Context, raw []aNotification, out []Notification) bool {
	ac := s.client()
	type target struct{ notifIdx, objIdx int }
	need := map[string][]target{}
	for i := range out {
		for j, wo := range raw[i].WorkObjects {
			if wo.ResourceType != "task" || wo.GID == "" {
				continue
			}
			need[wo.GID] = append(need[wo.GID], target{i, j})
		}
	}
	var mu sync.Mutex
	var partial atomic.Bool
	sem := make(chan struct{}, 6)
	var fns []func() error
	for g, targets := range need {
		fns = append(fns, func() error {
			select {
			case sem <- struct{}{}:
				defer func() { <-sem }()
			case <-ctx.Done():
				partial.Store(true)
				return nil
			}
			meta, err := s.taskMeta.Get(ctx, g, func(ctx context.Context) (inboxTaskMeta, error) {
				var t aTask
				q := url.Values{"opt_fields": {
					"projects.gid,projects.name,projects.color,projects.icon,completed,resource_subtype,num_likes," +
						"custom_type.gid,custom_type_status_option.gid,custom_type_status_option.name,custom_type_status_option.color," +
						"parent.gid,parent.name,parent.completed,parent.resource_subtype," +
						"parent.custom_type.gid,parent.custom_type_status_option.gid,parent.custom_type_status_option.name,parent.custom_type_status_option.color," +
						"parent.projects.gid,parent.projects.name,parent.projects.color,parent.projects.icon",
				}}
				if err := ac.Get(ctx, "/tasks/"+url.PathEscape(g), q, &t); err != nil {
					return inboxTaskMeta{}, err
				}
				m := inboxTaskMeta{
					Projects:        projectRefs(t.Projects),
					Completed:       t.Completed,
					ResourceSubtype: t.ResourceSubtype,
					NumLikes:        t.NumLikes,
				}
				var ctTasks []aTask
				if t.CustomStatus != nil && t.CustomStatus.Name != "" {
					ctTasks = append(ctTasks, t)
				}
				var parentAsTask aTask
				if t.Parent != nil && t.Parent.GID != "" {
					m.ParentProjects = projectRefs(t.Parent.Projects)
					if t.Parent.CustomStatus != nil && t.Parent.CustomStatus.Name != "" {
						parentAsTask = aTask{
							GID:          t.Parent.GID,
							CustomType:   t.Parent.CustomType,
							CustomStatus: t.Parent.CustomStatus,
						}
						ctTasks = append(ctTasks, parentAsTask)
					}
				}
				var ab typeOptions
				if len(ctTasks) > 0 {
					ab = s.customTypeOptions(ctx, ctTasks)
				}
				if t.CustomStatus != nil && t.CustomStatus.Name != "" {
					m.CustomStatus = &CustomStatus{GID: t.CustomStatus.GID, Name: t.CustomStatus.Name, Color: t.CustomStatus.Color, Abbr: ab.abbr(t)}
				}
				if t.Parent != nil && t.Parent.GID != "" {
					pwo := &WorkObject{
						GID:             t.Parent.GID,
						Name:            t.Parent.Name,
						ResourceType:    "task",
						Completed:       t.Parent.Completed,
						ResourceSubtype: t.Parent.ResourceSubtype,
					}
					if t.Parent.CustomStatus != nil && t.Parent.CustomStatus.Name != "" {
						pwo.CustomStatus = &CustomStatus{
							GID:   t.Parent.CustomStatus.GID,
							Name:  t.Parent.CustomStatus.Name,
							Color: t.Parent.CustomStatus.Color,
							Abbr:  ab.abbr(parentAsTask),
						}
					}
					m.Parent = pwo
				}
				return m, nil
			})
			if err != nil {
				if !isPlanPermOrNotFound(err) {
					partial.Store(true)
				}
				return nil
			}
			mu.Lock()
			for _, tg := range targets {
				wo := &out[tg.notifIdx].WorkObjects[tg.objIdx]
				wo.Completed = meta.Completed
				wo.ResourceSubtype = meta.ResourceSubtype
				wo.CustomStatus = meta.CustomStatus
				wo.NumLikes = meta.NumLikes
				if meta.Parent != nil && out[tg.notifIdx].ParentTask == nil {
					p := *meta.Parent
					out[tg.notifIdx].ParentTask = &p
				}
				if out[tg.notifIdx].Project == nil {
					if len(meta.Projects) > 0 {
						p := meta.Projects[0]
						out[tg.notifIdx].Project = &p
					} else if len(meta.ParentProjects) > 0 {
						p := meta.ParentProjects[0]
						out[tg.notifIdx].Project = &p
					}
				}
			}
			mu.Unlock()
			return nil
		})
	}
	_ = par(fns...)
	return partial.Load()
}

// invalidateMutation drops the affected task plus task-list, inbox, search, userProfile and typeahead views.
func (s *Server) invalidateMutation(taskGID string) {
	if taskGID != "" {
		s.task.Invalidate(taskGID)
		s.counts.Invalidate(taskGID)
		s.taskMeta.Invalidate(taskGID)
		s.taskLikes.Invalidate(taskGID)
	} else {
		s.taskMeta.InvalidateAll()
		s.taskLikes.InvalidateAll()
	}
	s.inbox.InvalidateAll()
	s.assigned.InvalidateAll()
	s.search.InvalidateAll()
	s.myTasks.InvalidateAll()
	s.project.InvalidateAll()
	s.userProfile.InvalidateAll()
	s.typeahead.InvalidateAll()
}

// par runs fns concurrently with panic recovery and returns the first error.
func par(fns ...func() error) error {
	errs := make([]error, len(fns))
	var wg sync.WaitGroup
	for i, fn := range fns {
		wg.Add(1)
		go func() {
			defer wg.Done()
			defer func() {
				if r := recover(); r != nil {
					log.Printf("asanad: par panic: %v", r)
					errs[i] = fmt.Errorf("internal panic: %v", r)
				}
			}()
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

// parCtx runs fns concurrently with panic recovery and cancels sibling contexts on the first error,
// returning the first error that triggered cancellation rather than a sibling's context.Canceled.
func parCtx(ctx context.Context, fns ...func(context.Context) error) error {
	cctx, cancel := context.WithCancel(ctx)
	defer cancel()
	var (
		errOnce sync.Once
		first   error
		wg      sync.WaitGroup
	)
	record := func(err error) {
		errOnce.Do(func() {
			first = err
			cancel()
		})
	}
	for _, fn := range fns {
		wg.Add(1)
		go func() {
			defer wg.Done()
			defer func() {
				if r := recover(); r != nil {
					log.Printf("asanad: parCtx panic: %v", r)
					record(fmt.Errorf("internal panic: %v", r))
				}
			}()
			if err := fn(cctx); err != nil {
				record(err)
			}
		}()
	}
	wg.Wait()
	return first
}

// ---- handlers ----

func (s *Server) handleHealth(w http.ResponseWriter, r *http.Request) {
	auth := false
	if s.client() != nil {
		ctx, cancel := context.WithTimeout(r.Context(), 8*time.Second)
		defer cancel()
		_, err := s.getMe(ctx)
		auth = err == nil
	}
	writeJSON(w, 200, map[string]bool{"ok": true, "authenticated": auth})
}

const maxTokenBodyBytes = 4096

func hasControlChar(s string) bool {
	for _, r := range s {
		if r < 0x20 || r == 0x7f || unicode.IsControl(r) {
			return true
		}
	}
	return false
}

// sanitizeTokenErr는 업스트림 오류 메시지나 로그에 토큰 원문이 섞이지 않도록 마스킹한다.
func sanitizeTokenErr(err error, tok string) error {
	if err == nil || tok == "" {
		return err
	}
	var ae *asana.Error
	if errors.As(err, &ae) {
		if strings.Contains(ae.Message, tok) {
			return &asana.Error{
				Status:  ae.Status,
				Message: strings.ReplaceAll(ae.Message, tok, "[REDACTED]"),
				Sync:    ae.Sync,
			}
		}
		return ae
	}
	if errors.Is(err, context.DeadlineExceeded) {
		return context.DeadlineExceeded
	}
	msg := err.Error()
	if strings.Contains(msg, tok) {
		return errors.New(strings.ReplaceAll(msg, tok, "[REDACTED]"))
	}
	return err
}

func (s *Server) handleSetToken(w http.ResponseWriter, r *http.Request) {
	if s.demoMode {
		badRequest(w, "cannot set token in demo mode")
		return
	}
	raw, err := io.ReadAll(io.LimitReader(r.Body, maxTokenBodyBytes+1))
	if err != nil || len(raw) > maxTokenBodyBytes {
		badRequest(w, "invalid token")
		return
	}
	var body struct {
		Token string `json:"token"`
	}
	if err := json.Unmarshal(raw, &body); err != nil {
		badRequest(w, "invalid token")
		return
	}
	tok := strings.TrimSpace(body.Token)
	if tok == "" || hasControlChar(tok) {
		badRequest(w, "invalid token")
		return
	}
	var newAC *asana.Client
	if s.tokenBaseURL != "" {
		newAC = asana.NewWithBase(tok, s.tokenBaseURL)
	} else {
		newAC = asana.New(tok)
	}
	ctx, cancel := context.WithTimeout(r.Context(), 15*time.Second)
	defer cancel()
	var me Ref
	if err := newAC.Get(ctx, "/users/me", url.Values{"opt_fields": {"gid,name"}}, &me); err != nil {
		writeErr(w, sanitizeTokenErr(err, tok))
		return
	}
	if _, err := config.SaveToken(tok); err != nil {
		log.Printf("asanad: 토큰 저장 실패: %v", err)
		writeJSON(w, http.StatusInternalServerError, errBody{"failed to save token", http.StatusInternalServerError})
		return
	}
	s.SetClient(newAC)
	writeJSON(w, http.StatusOK, map[string]any{
		"ok":   true,
		"user": Ref{GID: me.GID, Name: me.Name},
	})
}

func isRefresh(r *http.Request) bool {
	return r.URL.Query().Get("refresh") == "1"
}

func (s *Server) handleMe(w http.ResponseWriter, r *http.Request) {
	if isRefresh(r) {
		s.me.Invalidate("me")
	}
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
	if isRefresh(r) {
		s.sidebar.Invalidate(ws)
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
	all := r.URL.Query().Get("completed") == "all"
	if isRefresh(r) {
		s.myTasks.Invalidate(ws)
	}
	v, err := s.getMyTasks(r.Context(), ws, all)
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
	if isRefresh(r) {
		s.assigned.Invalidate(ws)
	}
	rows, err := s.assigned.Get(r.Context(), ws, func(ctx context.Context) ([]TaskRow, error) {
		ac := s.client()
		// 검색 API 는 completed_since 를 받지 않는다: 미완료 + 최근 90일 완료를 따로 받는다
		var open, done []aTask
		p := "/workspaces/" + url.PathEscape(ws) + "/tasks/search"
		if err := par(
			func() error {
				return ac.Get(ctx, p, url.Values{"assigned_by.any": {"me"}, "completed": {"false"}, "sort_by": {"due_date"}, "sort_ascending": {"true"},
					"limit": {"50"}, "opt_fields": {taskRowFields}}, &open)
			},
			func() error {
				return ac.Get(ctx, p, url.Values{"assigned_by.any": {"me"}, "completed_at.after": {completedSince(recentCompleted)},
					"sort_by": {"completed_at"}, "sort_ascending": {"false"},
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

// handleSearch 는 워크스페이스 전체 작업 검색과 "내가 만든 작업"(created_by=me)을 조회한다.
// 업스트림 GET /workspaces/{ws}/tasks/search 를 호출하며(유료 요금제 전용, 402 는 그대로 전달), 30초 TTL 캐시를 쓴다.
func (s *Server) handleSearch(w http.ResponseWriter, r *http.Request) {
	q := strings.TrimSpace(r.URL.Query().Get("q"))
	createdBy := strings.TrimSpace(r.URL.Query().Get("created_by"))
	if q == "" && createdBy == "" {
		writeJSON(w, http.StatusBadRequest, errBody{"q or created_by required", http.StatusBadRequest})
		return
	}
	if createdBy != "" && createdBy != "me" {
		writeJSON(w, http.StatusBadRequest, errBody{"unsupported created_by", http.StatusBadRequest})
		return
	}
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	key := ws + "\x00" + q + "\x00" + createdBy
	if isRefresh(r) {
		s.search.Invalidate(key)
	}
	rows, err := s.search.Get(r.Context(), key, func(ctx context.Context) ([]TaskRow, error) {
		params := url.Values{
			"opt_fields":     {taskRowFields},
			"limit":          {"100"},
			"sort_by":        {"modified_at"},
			"sort_ascending": {"false"},
		}
		if q != "" {
			params.Set("text", q)
		}
		if createdBy == "me" {
			params.Set("created_by.any", "me")
		}
		var raw []aTask
		p := "/workspaces/" + url.PathEscape(ws) + "/tasks/search"
		if err := s.client().Get(ctx, p, params, &raw); err != nil {
			return nil, err
		}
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

// Counts is what the web shows next to a row name: comments, attachments, incomplete subtasks, and board cover image.
type Counts struct {
	Comments    int    `json:"comments"`
	Attachments int    `json:"attachments"`
	OpenSubs    int    `json:"open_subtasks"`
	CoverImage  string `json:"cover_image,omitempty"`
}

func isImageFileName(name string) bool {
	if i := strings.LastIndexByte(name, '.'); i >= 0 {
		switch strings.ToLower(name[i+1:]) {
		case "png", "jpg", "jpeg", "gif", "webp":
			return true
		}
	}
	return false
}

// handleCounts returns {gid: Counts} for ?gids=a,b,… (at most 60). Uncached tasks are fetched with the Asana batch API:
// four GETs per task (html_notes, stories, attachments, subtasks), eight actions per POST /batch, four batches in flight. 10-minute cache.
func (s *Server) handleCounts(w http.ResponseWriter, r *http.Request) {
	var gids []string
	seenGID := map[string]bool{}
	for _, g := range strings.Split(r.URL.Query().Get("gids"), ",") {
		if g = strings.TrimSpace(g); g != "" && !seenGID[g] {
			seenGID[g] = true
			gids = append(gids, g)
		}
	}
	if len(gids) == 0 || len(gids) > 60 {
		badRequest(w, "gids must list 1..60 task gids")
		return
	}
	refresh := isRefresh(r)
	ctx := r.Context()
	out := map[string]Counts{}
	var mu sync.Mutex
	var missing []string
	for _, g := range gids {
		if refresh {
			s.counts.Invalidate(g)
		}
		if c, ok := s.counts.Peek(g); ok {
			out[g] = c
		} else {
			missing = append(missing, g)
		}
	}
	gen := s.counts.Gen()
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
			select {
			case sem <- struct{}{}:
				defer func() { <-sem }()
			case <-ctx.Done():
				return ctx.Err()
			}
			var acts []action
			for _, g := range chunk {
				p := "/tasks/" + url.PathEscape(g)
				acts = append(acts,
					action{p, "get", nil, map[string]any{"fields": []string{"html_notes"}}},
					action{p + "/stories", "get", nil, map[string]any{"fields": []string{"resource_subtype", "html_text"}, "limit": 100}},
					action{"/attachments", "get", map[string]any{"parent": g}, map[string]any{"fields": []string{"name", "download_url", "view_url"}, "limit": 100}},
					action{p + "/subtasks", "get", nil, map[string]any{"fields": []string{"completed"}, "limit": 100}})
			}
			type item struct {
				GID             string `json:"gid"`
				Name            string `json:"name"`
				DownloadURL     string `json:"download_url"`
				ViewURL         string `json:"view_url"`
				ResourceSubtype string `json:"resource_subtype"`
				HTMLText        string `json:"html_text"`
				HTMLNotes       string `json:"html_notes"`
				Completed       bool   `json:"completed"`
			}
			var res []struct {
				StatusCode int             `json:"status_code"`
				Body       json.RawMessage `json:"body"`
			}
			if err := s.client().Post(ctx, "/batch", nil, map[string]any{"actions": acts}, &res); err != nil {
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
				for _, m := range reInlineImg.FindAllStringSubmatch(html, -1) {
					inline[m[1]] = true
				}
				for _, x := range list(4*k + 2) {
					if !inline[x.GID] {
						c.Attachments++
					}
					if c.CoverImage == "" && isImageFileName(x.Name) {
						if x.DownloadURL != "" {
							c.CoverImage = x.DownloadURL
						} else if x.ViewURL != "" {
							c.CoverImage = x.ViewURL
						}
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
					s.counts.PutIfGen(g, gen, c)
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

// handleProjects 는 워크스페이스의 비보관 프로젝트 전체 목록을 조회한다(60초 TTL 캐시, ?refresh=1 우회).
func (s *Server) handleProjects(w http.ResponseWriter, r *http.Request) {
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	if isRefresh(r) {
		s.projects.Invalidate(ws)
	}
	list, err := s.projects.Get(r.Context(), ws, func(ctx context.Context) ([]ProjectSummary, error) {
		raw, err := asana.GetAll[aProject](ctx, s.client(), "/projects", url.Values{
			"workspace":  {ws},
			"archived":   {"false"},
			"opt_fields": {projectListFields},
		}, maxProjectsList)
		if err != nil {
			return nil, err
		}
		out := make([]ProjectSummary, 0, len(raw))
		for _, p := range raw {
			out = append(out, toProjectSummary(p))
		}
		return out, nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]any{"projects": list})
}

// handleCreateProject 는 새 프로젝트를 생성하고 sidebar·projects·typeahead 캐시를 무효화한다.
func (s *Server) handleCreateProject(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Workspace      string `json:"workspace"`
		Name           string `json:"name"`
		TeamGID        string `json:"team_gid"`
		DefaultView    string `json:"default_view"`
		PrivacySetting string `json:"privacy_setting"`
		Color          string `json:"color"`
		Notes          string `json:"notes"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	name := strings.TrimSpace(body.Name)
	if name == "" {
		badRequest(w, "name is required")
		return
	}
	switch body.DefaultView {
	case "", "list", "board", "timeline", "calendar":
	default:
		badRequest(w, "default_view must be list, board, timeline or calendar")
		return
	}
	switch body.PrivacySetting {
	case "", "public_to_workspace", "private_to_team", "private":
	default:
		badRequest(w, "privacy_setting must be public_to_workspace, private_to_team or private")
		return
	}
	if body.Color != "" && !projectColors[body.Color] {
		badRequest(w, "unknown project color")
		return
	}
	ctx := r.Context()
	ws := strings.TrimSpace(body.Workspace)
	if ws == "" {
		var err error
		if ws, err = s.defaultWorkspace(ctx); err != nil {
			writeErr(w, err)
			return
		}
	}
	data := map[string]any{
		"workspace": ws,
		"name":      name,
	}
	if tid := strings.TrimSpace(body.TeamGID); tid != "" {
		data["team"] = tid
	}
	if body.DefaultView != "" {
		data["default_view"] = body.DefaultView
	}
	if body.PrivacySetting != "" {
		data["privacy_setting"] = body.PrivacySetting
	}
	if body.Color != "" {
		data["color"] = body.Color
	}
	if body.Notes != "" {
		data["notes"] = body.Notes
	}
	var out aProject
	if err := s.client().Post(ctx, "/projects", url.Values{"opt_fields": {"gid,name,color,icon"}}, data, &out); err != nil {
		writeErr(w, err)
		return
	}
	s.sidebar.InvalidateAll()
	s.projects.InvalidateAll()
	s.teamDetail.InvalidateAll()
	s.typeahead.InvalidateAll()
	writeJSON(w, 200, out.ref())
}

func (s *Server) handleProject(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if isRefresh(r) {
		s.project.Invalidate(gid)
	}
	v, err := s.getProject(r.Context(), gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, v)
}

func (s *Server) handleProjectOverview(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if isRefresh(r) {
		s.projectOverview.Invalidate(gid)
	}
	v, err := s.getProjectOverview(r.Context(), gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, v)
}

func (s *Server) handleTask(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if isRefresh(r) {
		s.task.Invalidate(gid)
	}
	v, err := s.getTask(r.Context(), gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, v)
}

func (s *Server) handleCreateTag(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Workspace string `json:"workspace"`
		Name      string `json:"name"`
		Color     string `json:"color"`
	}
	if err := decodeBody(r, &body); err != nil || strings.TrimSpace(body.Name) == "" {
		badRequest(w, "name is required")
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
	data := map[string]any{"workspace": body.Workspace, "name": strings.TrimSpace(body.Name)}
	if body.Color != "" {
		data["color"] = body.Color
	}
	var out aTag
	if err := s.client().Post(ctx, "/tags", url.Values{"opt_fields": {"gid,name,color"}}, data, &out); err != nil {
		writeErr(w, err)
		return
	}
	s.typeahead.InvalidateAll()
	writeJSON(w, 200, TagRef{GID: out.GID, Name: out.Name, Color: out.Color})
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
		// CustomStatusOption sets custom_type_status_option gid ("" clears)
		CustomStatusOption *string `json:"custom_type_status_option"`
		// CustomFields updates custom field values: {field_gid: value}
		CustomFields map[string]any `json:"custom_fields"`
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
	if body.DueOn != nil && *body.DueOn != "" && !isValidYYYYMMDD(*body.DueOn) {
		badRequest(w, "due_on must be YYYY-MM-DD")
		return
	}
	if body.StartOn != nil && *body.StartOn != "" && !isValidYYYYMMDD(*body.StartOn) {
		badRequest(w, "start_on must be YYYY-MM-DD")
		return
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
	if body.CustomStatusOption != nil {
		if *body.CustomStatusOption == "" {
			data["custom_type_status_option"] = nil
		} else {
			data["custom_type_status_option"] = *body.CustomStatusOption
		}
	}
	if len(body.CustomFields) > 0 {
		data["custom_fields"] = body.CustomFields
	}
	if len(data) == 0 {
		badRequest(w, "no fields to update")
		return
	}
	err := s.client().Put(r.Context(), "/tasks/"+url.PathEscape(gid), url.Values{"opt_fields": {"gid"}}, data, nil)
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
	_, err := s.client().Do(r.Context(), http.MethodDelete, "/tasks/"+url.PathEscape(gid), nil, nil)
	s.invalidateMutation(gid) // also on error: state is unknown
	// 이미 없는 작업(다른 곳에서 먼저 지움)을 지우려던 것이면 바라던 상태다 — 오류로 돌려주면 UI 가 없는 작업의 패널을 열어 둔 채 오류를 띄운다.
	var ae *asana.Error
	if err != nil && !(errors.As(err, &ae) && ae.Status == http.StatusNotFound) {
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
	ac := s.client()
	var t aTask
	err := ac.Post(ctx, "/tasks", url.Values{"opt_fields": {taskRowFields}}, data, &t)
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
		err = ac.Post(ctx, "/sections/"+url.PathEscape(body.SectionGID)+"/addTask", nil, add, nil)
		if err != nil {
			// 작업이 이미 생성됐으므로 요청 취소와 무관하게 5초 타임아웃으로 고아 삭제를 시도한다.
			delCtx, delCancel := context.WithTimeout(context.WithoutCancel(r.Context()), 5*time.Second)
			if _, delErr := ac.Do(delCtx, http.MethodDelete, "/tasks/"+url.PathEscape(t.GID), nil, nil); delErr != nil {
				log.Printf("asanad: orphan task %s cleanup failed: %v", t.GID, delErr)
			}
			delCancel()
			s.invalidateMutation(t.GID)
			writeErr(w, err)
			return
		}
	}
	s.invalidateMutation(t.GID)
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
	"dependents":   {"addDependents", "removeDependents", "dependents", true},
	"followers":    {"addFollowers", "removeFollowers", "followers", true},
}

// handleTaskRelation attaches (POST body {gid, section_gid?}) or detaches (DELETE …/{other}) a project, tag,
// dependency, dependent or follower, then returns the fresh TaskDetail. section_gid only applies to projects.
func (s *Server) handleTaskRelation(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	rel, ok := taskRelations[r.PathValue("rel")]
	if !ok {
		badRequest(w, "relation must be projects, tags, dependencies, dependents or followers")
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
	err := s.client().Post(r.Context(), "/tasks/"+url.PathEscape(gid)+"/"+op, url.Values{"opt_fields": {"gid"}}, data, nil)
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

// openRegularFile opens path once with O_NONBLOCK (prevents hanging on FIFOs) and verifies it is a regular file within maxBytes.
func openRegularFile(path string, maxBytes int64) (*os.File, os.FileInfo, error) {
	f, err := os.OpenFile(path, os.O_RDONLY|syscall.O_NONBLOCK, 0)
	if err != nil {
		return nil, nil, err
	}
	st, err := f.Stat()
	if err != nil {
		f.Close()
		return nil, nil, err
	}
	if !st.Mode().IsRegular() {
		f.Close()
		return nil, nil, errors.New("not regular")
	}
	if st.Size() > maxBytes {
		f.Close()
		return nil, st, errors.New("too large")
	}
	return f, st, nil
}

// handleUpload attaches a local file (body {path}) to a task via streaming multipart upload.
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
	f, st, err := openRegularFile(body.Path, maxUploadBytes)
	if err != nil {
		if st != nil && st.Size() > maxUploadBytes {
			badRequest(w, "file is larger than 100MB")
			return
		}
		badRequest(w, "path must be a regular file")
		return
	}
	defer f.Close()
	// 이미 열어 검증한 파일 디스크립터를 그대로 스트리밍해 재오픈 TOCTOU 를 제거한다.
	firstAttempt := true
	var a Attachment
	err = s.client().UploadStream(r.Context(), "/attachments?opt_fields="+url.QueryEscape(attachmentFields),
		map[string]string{"parent": gid}, filepath.Base(body.Path), func() (io.ReadCloser, error) {
			if !firstAttempt {
				if _, serr := f.Seek(0, io.SeekStart); serr != nil {
					return nil, serr
				}
			}
			firstAttempt = false
			return io.NopCloser(io.LimitReader(f, maxUploadBytes)), nil
		}, &a)
	s.invalidateMutation(gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, a)
}

// handleDeleteAttachment deletes an attachment; ?task= is the parent whose cache to drop.
func (s *Server) handleDeleteAttachment(w http.ResponseWriter, r *http.Request) {
	_, err := s.client().Do(r.Context(), http.MethodDelete, "/attachments/"+url.PathEscape(r.PathValue("gid")), nil, nil)
	s.invalidateMutation(r.URL.Query().Get("task"))
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// sanitizeAttachmentHeader strips invalid UTF-8 and ASCII control characters (<0x20, 0x7f) for safe HTTP header values.
func sanitizeAttachmentHeader(name string) string {
	valid := strings.ToValidUTF8(name, "")
	var sb strings.Builder
	sb.Grow(len(valid))
	for _, r := range valid {
		if r < 0x20 || r == 0x7f {
			continue
		}
		sb.WriteRune(r)
	}
	return strings.TrimSpace(sb.String())
}

// asciiAttachmentFallback builds an ASCII-only filename for Content-Disposition's legacy filename parameter.
func asciiAttachmentFallback(clean string) string {
	var sb strings.Builder
	sb.Grow(len(clean))
	for _, r := range clean {
		if r >= 0x20 && r <= 0x7e && r != '"' && r != '\\' && r != '/' {
			sb.WriteRune(r)
		} else {
			sb.WriteByte('_')
		}
	}
	out := strings.TrimSpace(sb.String())
	if out == "" {
		return "file"
	}
	return out
}

// handleAttachmentFile 은 Asana 호스팅 첨부 파일의 신선한 download_url 을 조회해
// Authorization 헤더 없이 스트리밍으로 내려받아 원본 Content-Type·X-Attachment-Name·Content-Disposition 과 함께 반환한다.
func (s *Server) handleAttachmentFile(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var a Attachment
	err := s.client().Get(r.Context(), "/attachments/"+url.PathEscape(gid), url.Values{"opt_fields": {"name,host,download_url,view_url"}}, &a)
	if err != nil {
		writeErr(w, err)
		return
	}
	if a.Host != "asana" || a.DownloadURL == "" {
		writeJSON(w, http.StatusUnprocessableEntity, errBody{"attachment cannot be downloaded directly", http.StatusUnprocessableEntity})
		return
	}
	u, ok := imageURLAllowed(a.DownloadURL)
	if !ok {
		writeJSON(w, http.StatusBadGateway, errBody{"download_url host not allowed", http.StatusBadGateway})
		return
	}
	req, err := http.NewRequestWithContext(r.Context(), http.MethodGet, u.String(), nil) // Authorization 헤더 금지
	if err != nil {
		writeErr(w, err)
		return
	}
	attClient := *s.imgClient
	attClient.Timeout = 5 * time.Minute
	resp, err := attClient.Do(req)
	if err != nil {
		writeErr(w, &asana.Error{Status: http.StatusBadGateway, Message: "attachment fetch failed"})
		return
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		writeErr(w, &asana.Error{Status: http.StatusBadGateway, Message: fmt.Sprintf("attachment upstream status %d", resp.StatusCode)})
		return
	}
	if resp.ContentLength > maxUploadBytes {
		writeJSON(w, http.StatusRequestEntityTooLarge, errBody{"attachment is larger than 100MB", http.StatusRequestEntityTooLarge})
		return
	}
	head := make([]byte, 512)
	hn, herr := io.ReadFull(resp.Body, head)
	if herr != nil && !errors.Is(herr, io.EOF) && !errors.Is(herr, io.ErrUnexpectedEOF) {
		writeErr(w, &asana.Error{Status: http.StatusBadGateway, Message: "attachment read failed"})
		return
	}
	head = head[:hn]
	ct := resp.Header.Get("Content-Type")
	if ct == "" {
		ct = http.DetectContentType(head)
	}
	cleanName := sanitizeAttachmentHeader(a.Name)
	w.Header().Set("Content-Type", ct)
	// Content-Length 가 확정된 경우에만 헤더에 쓰고, 청크/미확정 응답은 전량 RAM 버퍼링 없이 스트리밍한다.
	knownLen := resp.ContentLength > 0 || (resp.ContentLength == 0 && len(head) == 0)
	if knownLen {
		w.Header().Set("Content-Length", fmt.Sprintf("%d", resp.ContentLength))
	}
	if cleanName != "" {
		w.Header().Set("X-Attachment-Name", cleanName)
		w.Header().Set("Content-Disposition", fmt.Sprintf(`attachment; filename="%s"; filename*=UTF-8''%s`,
			asciiAttachmentFallback(cleanName), url.PathEscape(cleanName)))
	}
	w.Header().Set("X-Content-Type-Options", "nosniff")
	w.WriteHeader(http.StatusOK)
	if len(head) > 0 {
		if _, werr := w.Write(head); werr != nil {
			return
		}
	}
	if knownLen {
		_, _ = io.Copy(w, io.LimitReader(resp.Body, maxUploadBytes-int64(len(head))))
		return
	}
	// 미확정/청크 응답: 100MB+1 까지만 스트리밍(초과 시 클라이언트가 크기 상한으로 거부할 수 있게 하며 메모리 스파이크 차단).
	limit := maxUploadBytes + 1 - int64(len(head))
	n, _ := io.Copy(w, io.LimitReader(resp.Body, limit))
	if int64(len(head))+n > maxUploadBytes {
		log.Printf("asanad: attachment %s stream exceeded %d bytes", gid, maxUploadBytes)
	}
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
	err := s.client().Post(r.Context(), "/tasks/"+url.PathEscape(gid)+"/subtasks", url.Values{"opt_fields": {taskRowFields}}, map[string]any{"name": body.Name}, &t)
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
	err := s.client().Post(r.Context(), "/projects/"+url.PathEscape(body.ProjectGID)+"/sections", url.Values{"opt_fields": {"gid,name"}}, data, &sec)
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
				if !isValidYYYYMMDD(*v) {
					badRequest(w, k+" must be YYYY-MM-DD")
					return
				}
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
	err := s.client().Put(r.Context(), "/projects/"+url.PathEscape(gid), url.Values{"opt_fields": {"gid"}}, data, nil)
	s.project.Invalidate(gid)
	s.projectOverview.Invalidate(gid)
	s.projects.InvalidateAll()
	s.sidebar.InvalidateAll()
	s.teamDetail.InvalidateAll()
	s.portfolioDetail.InvalidateAll()
	s.typeahead.InvalidateAll()
	s.myTasks.InvalidateAll()
	s.taskMeta.InvalidateAll()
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
	err := s.client().Post(r.Context(), "/projects/"+url.PathEscape(gid)+"/"+op, url.Values{"opt_fields": {"gid"}}, map[string]any{"members": []string{user}}, nil)
	s.project.Invalidate(gid)
	s.projectOverview.Invalidate(gid)
	s.sidebar.InvalidateAll()
	s.projects.InvalidateAll()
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
	err := s.client().Post(r.Context(), "/status_updates", url.Values{"opt_fields": {"gid"}},
		map[string]any{"parent": gid, "status_type": body.Type, "title": body.Title, "text": body.Text}, nil)
	s.project.Invalidate(gid)
	s.projectOverview.Invalidate(gid)
	s.projects.InvalidateAll()
	s.teamDetail.InvalidateAll()
	s.portfolioDetail.InvalidateAll()
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// waitJob polls /jobs/{gid} (same backoff/timeout as task duplicate) until it succeeds, returning the gid in field.
func (s *Server) waitJob(ctx context.Context, jobGID, status, field string) (string, int, error) {
	return s.waitJobWithTimeout(ctx, s.dupTimeout, jobGID, status, field)
}

func (s *Server) waitJobWithTimeout(ctx context.Context, timeout time.Duration, jobGID, status, field string) (string, int, error) {
	ac := s.client()
	pctx, cancel := context.WithTimeout(ctx, timeout)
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
		if err := ac.Get(pctx, "/jobs/"+url.PathEscape(jobGID), q, &job); err != nil {
			if errors.Is(err, context.DeadlineExceeded) && ctx.Err() == nil {
				return "", http.StatusGatewayTimeout, errors.New("job timed out")
			}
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
	ac := s.client()
	op, field, data := "duplicate", "new_project", map[string]any{"name": body.Name,
		"include": []string{"members", "notes", "task_notes", "task_assignee", "task_subtasks", "task_attachments", "task_dates", "task_dependencies", "task_followers", "task_tags", "task_projects"}}
	if strings.HasSuffix(r.URL.Path, "/template") {
		var p aProject
		if err := ac.Get(ctx, "/projects/"+url.PathEscape(gid), url.Values{"opt_fields": {"team.gid"}}, &p); err != nil {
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
		GID                string `json:"gid"`
		Status             string `json:"status"`
		NewProject         *aRef  `json:"new_project"`
		NewProjectTemplate *aRef  `json:"new_project_template"`
	}
	if err := ac.Post(ctx, "/projects/"+url.PathEscape(gid)+"/"+op, url.Values{"opt_fields": {"gid,status," + field + ".gid"}}, data, &job); err != nil {
		writeErr(w, err)
		return
	}
	var newGID string
	var code int
	var err error
	if job.Status == "succeeded" {
		if field == "new_project" && job.NewProject != nil {
			newGID = job.NewProject.GID
		} else if field == "new_project_template" && job.NewProjectTemplate != nil {
			newGID = job.NewProjectTemplate.GID
		}
	}
	if newGID == "" {
		timeout := s.projJobTimeout
		if timeout <= 0 {
			timeout = s.dupTimeout
		}
		newGID, code, err = s.waitJobWithTimeout(ctx, timeout, job.GID, job.Status, field)
	}
	s.sidebar.InvalidateAll()
	s.projects.InvalidateAll()
	s.teamDetail.InvalidateAll()
	s.typeahead.InvalidateAll()
	if op == "duplicate" {
		s.myTasks.InvalidateAll()
		s.userProfile.InvalidateAll()
	}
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

// handlePortfolios 는 내 포트폴리오(GET /portfolios?workspace&owner=me)와 즐겨찾기 포트폴리오
// (GET /users/me/favorites?workspace&resource_type=portfolio)를 병렬 조회해 중복 제거 후 반환한다(60초 TTL 캐시, ?refresh=1 우회).
// favorites 조회의 402/403/404 는 무시하고, 일시적 오류(401/429/5xx)는 부분 결과로 반환하되 캐시하지 않는다. 기본 포트폴리오 조회 오류는 그대로 전달한다.
func (s *Server) handlePortfolios(w http.ResponseWriter, r *http.Request) {
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	if isRefresh(r) {
		s.portfolios.Invalidate(ws)
	}
	out, err := s.portfolios.GetCond(r.Context(), ws, func(ctx context.Context) ([]PortfolioRef, bool, error) {
		ac := s.client()
		var owned []aPortfolio
		var favs []aPortfolio
		var ownedErr error
		var favPartial atomic.Bool
		_ = par(
			func() error {
				owned, ownedErr = asana.GetAll[aPortfolio](ctx, ac, "/portfolios", url.Values{
					"workspace": {ws}, "owner": {"me"}, "opt_fields": {"gid,name,color"},
				}, maxPortfolioItems)
				return nil
			},
			func() error {
				// 공유받은 즐겨찾기 포트폴리오 보강 — 일시 오류 시 빈 결과로 캐시 오염시키지 않는다.
				fs, e := asana.GetAll[aPortfolio](ctx, ac, "/users/me/favorites", url.Values{
					"workspace": {ws}, "resource_type": {"portfolio"}, "opt_fields": {"gid,name,color"},
				}, maxPortfolioItems)
				if e == nil {
					favs = fs
				} else if !isPlanPermOrNotFound(e) {
					favPartial.Store(true)
					log.Printf("asanad: portfolio favorites fetch failed (skipping cache): %v", e)
				}
				return nil
			},
		)
		if ownedErr != nil {
			return nil, false, ownedErr
		}
		list := make([]PortfolioRef, 0, len(owned)+len(favs))
		seen := make(map[string]bool, len(owned)+len(favs))
		for _, p := range owned {
			if p.GID == "" || seen[p.GID] {
				continue
			}
			seen[p.GID] = true
			list = append(list, toPortfolioRef(p))
		}
		for _, p := range favs {
			if p.GID == "" || seen[p.GID] {
				continue
			}
			seen[p.GID] = true
			list = append(list, toPortfolioRef(p))
		}
		return list, !favPartial.Load(), nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]any{"portfolios": out})
}

// handlePortfolioDetail 은 개별 포트폴리오 메타와 항목(최대 200건)을 병렬 조회한다(60초 TTL 캐시, ?refresh=1 우회).
func (s *Server) handlePortfolioDetail(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if isRefresh(r) {
		s.portfolioDetail.Invalidate(gid)
	}
	detail, err := s.portfolioDetail.Get(r.Context(), gid, func(ctx context.Context) (*PortfolioDetail, error) {
		ac := s.client()
		var rawPort aPortfolio
		var rawItems []aPortfolioItem
		err := par(
			func() error {
				return ac.Get(ctx, "/portfolios/"+url.PathEscape(gid), url.Values{
					"opt_fields": {portfolioFields},
				}, &rawPort)
			},
			func() (err error) {
				rawItems, err = asana.GetAll[aPortfolioItem](ctx, ac, "/portfolios/"+url.PathEscape(gid)+"/items", url.Values{
					"opt_fields": {portfolioItemFields},
				}, maxPortfolioItems)
				return
			},
		)
		if err != nil {
			return nil, err
		}
		return toPortfolioDetail(rawPort, rawItems), nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, detail)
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
	if s.createIn(w, r, "/portfolios", body.Workspace, map[string]any{"name": body.Name}) {
		s.sidebar.InvalidateAll()
		s.portfolios.InvalidateAll()
	}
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
func (s *Server) createIn(w http.ResponseWriter, r *http.Request, path, ws string, data map[string]any) bool {
	ctx := r.Context()
	if ws == "" {
		var err error
		if ws, err = s.defaultWorkspace(ctx); err != nil {
			writeErr(w, err)
			return false
		}
	}
	data["workspace"] = ws
	var out aRef
	if err := s.client().Post(ctx, path, url.Values{"opt_fields": {"gid,name"}}, data, &out); err != nil {
		writeErr(w, err)
		return false
	}
	writeJSON(w, 200, Ref{GID: out.GID, Name: out.Name})
	return true
}

// handlePortfolioItem 은 포트폴리오에 항목(프로젝트·하위 포트폴리오)을 추가하고 상세 캐시를 무효화한다.
func (s *Server) handlePortfolioItem(w http.ResponseWriter, r *http.Request) {
	var body struct {
		GID string `json:"gid"`
	}
	if err := decodeBody(r, &body); err != nil || body.GID == "" {
		badRequest(w, "gid is required")
		return
	}
	gid := r.PathValue("gid")
	if err := s.client().Post(r.Context(), "/portfolios/"+url.PathEscape(gid)+"/addItem", nil, map[string]any{"item": body.GID}, nil); err != nil {
		writeErr(w, err)
		return
	}
	s.portfolioDetail.Invalidate(gid)
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handlePortfolioRemoveItem 은 포트폴리오에서 항목을 제거하고 상세 캐시를 무효화한다.
func (s *Server) handlePortfolioRemoveItem(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	item := r.PathValue("item")
	if gid == "" || item == "" {
		badRequest(w, "gid and item are required")
		return
	}
	if err := s.client().Post(r.Context(), "/portfolios/"+url.PathEscape(gid)+"/removeItem", nil, map[string]any{"item": item}, nil); err != nil {
		writeErr(w, err)
		return
	}
	s.portfolioDetail.Invalidate(gid)
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleTeamDetail 은 팀 메타·멤버(최대 200건)·비보관 프로젝트(최대 200건)를 병렬 조회한다(60초 TTL 캐시, ?refresh=1 우회).
func (s *Server) handleTeamDetail(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if isRefresh(r) {
		s.teamDetail.Invalidate(gid)
	}
	detail, err := s.teamDetail.Get(r.Context(), gid, func(ctx context.Context) (*TeamDetail, error) {
		ac := s.client()
		var rawTeam aTeam
		var rawUsers []aUser
		var rawProjects []aProject
		err := par(
			func() error {
				return ac.Get(ctx, "/teams/"+url.PathEscape(gid), url.Values{
					"opt_fields": {teamFields},
				}, &rawTeam)
			},
			func() (err error) {
				rawUsers, err = asana.GetAll[aUser](ctx, ac, "/teams/"+url.PathEscape(gid)+"/users", url.Values{
					"opt_fields": {teamUserFields},
				}, maxTeamUsers)
				return
			},
			func() (err error) {
				rawProjects, err = asana.GetAll[aProject](ctx, ac, "/teams/"+url.PathEscape(gid)+"/projects", url.Values{
					"archived":   {"false"},
					"opt_fields": {projectListFields},
				}, maxTeamProjects)
				return
			},
		)
		if err != nil {
			return nil, err
		}
		return toTeamDetail(rawTeam, rawUsers, rawProjects), nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, detail)
}

// handleCreateTeam 은 새 팀을 생성하고 sidebar·teamDetail 캐시를 무효화한다.
func (s *Server) handleCreateTeam(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Workspace   string `json:"workspace"`
		Name        string `json:"name"`
		Description string `json:"description"`
		Visibility  string `json:"visibility"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	name := strings.TrimSpace(body.Name)
	if name == "" {
		badRequest(w, "name is required")
		return
	}
	switch body.Visibility {
	case "", "secret", "request_to_join", "public":
	default:
		badRequest(w, "visibility must be secret, request_to_join or public")
		return
	}
	ctx := r.Context()
	ws := strings.TrimSpace(body.Workspace)
	if ws == "" {
		var err error
		if ws, err = s.defaultWorkspace(ctx); err != nil {
			writeErr(w, err)
			return
		}
	}
	data := map[string]any{
		"organization": ws,
		"name":         name,
	}
	if body.Description != "" {
		data["description"] = body.Description
	}
	if body.Visibility != "" {
		data["visibility"] = body.Visibility
	}
	var out aRef
	if err := s.client().Post(ctx, "/teams", url.Values{"opt_fields": {"gid,name"}}, data, &out); err != nil {
		writeErr(w, err)
		return
	}
	s.sidebar.InvalidateAll()
	s.teamDetail.InvalidateAll()
	writeJSON(w, 200, Ref{GID: out.GID, Name: out.Name})
}

// handleInvite 는 특정 팀 또는 워크스페이스에 사용자를 초대하고 팀 상세·typeahead 캐시를 무효화한다.
func (s *Server) handleInvite(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Workspace string `json:"workspace"`
		TeamGID   string `json:"team_gid"`
		User      string `json:"user"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	user := strings.TrimSpace(body.User)
	if user == "" {
		badRequest(w, "user is required")
		return
	}
	ctx := r.Context()
	ac := s.client()
	teamGID := strings.TrimSpace(body.TeamGID)
	if teamGID != "" {
		if err := ac.Post(ctx, "/teams/"+url.PathEscape(teamGID)+"/addUser", url.Values{"opt_fields": {"gid"}}, map[string]any{"user": user}, nil); err != nil {
			writeErr(w, err)
			return
		}
		s.teamDetail.Invalidate(teamGID)
	} else {
		ws := strings.TrimSpace(body.Workspace)
		if ws == "" {
			var err error
			if ws, err = s.defaultWorkspace(ctx); err != nil {
				writeErr(w, err)
				return
			}
		}
		if err := ac.Post(ctx, "/workspaces/"+url.PathEscape(ws)+"/addUser", url.Values{"opt_fields": {"gid"}}, map[string]any{"user": user}, nil); err != nil {
			writeErr(w, err)
			return
		}
		s.teamDetail.InvalidateAll()
	}
	s.userProfile.InvalidateAll()
	s.sidebar.InvalidateAll()
	s.typeahead.InvalidateAll()
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleRemoveTeamMember 는 팀에서 멤버를 제거하고 팀 상세·프로필·사이드바·typeahead 캐시를 무효화한다.
func (s *Server) handleRemoveTeamMember(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	user := r.PathValue("user")
	if gid == "" || user == "" {
		badRequest(w, "gid and user are required")
		return
	}
	if err := s.client().Post(r.Context(), "/teams/"+url.PathEscape(gid)+"/removeUser", nil, map[string]any{"user": user}, nil); err != nil {
		writeErr(w, err)
		return
	}
	s.teamDetail.Invalidate(gid)
	s.userProfile.InvalidateAll()
	s.sidebar.InvalidateAll()
	s.typeahead.InvalidateAll()
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleUserProfile 은 사용자 기본 정보·소속 팀·미완료 담당 작업을 병렬 조회한다(60초 TTL 캐시, ?refresh=1 우회).
func (s *Server) handleUserProfile(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if gid == "" {
		badRequest(w, "gid is required")
		return
	}
	ctx := r.Context()
	ws, err := s.workspaceFor(ctx, r)
	if err != nil {
		writeErr(w, err)
		return
	}
	key := ws + "|" + gid
	if isRefresh(r) {
		s.userProfile.Invalidate(key)
	}
	profile, err := s.userProfile.Get(ctx, key, func(ctx context.Context) (*UserProfile, error) {
		ac := s.client()
		var rawUser aUser
		var rawTeams []aRef
		var rawTasks []aTask
		err := parCtx(ctx,
			func(ctx context.Context) error {
				return ac.Get(ctx, "/users/"+url.PathEscape(gid), url.Values{
					"opt_fields": {"gid,name,email,photo.image_60x60"},
				}, &rawUser)
			},
			func(ctx context.Context) error {
				// 개인 워크스페이스 등 팀 API 미지원(400/402/403/404)일 때만 빈 배열 폴백하고, 401/429/5xx 는 오류로 돌려보낸다.
				ts, e := asana.GetAll[aRef](ctx, ac, "/users/"+url.PathEscape(gid)+"/teams", url.Values{
					"organization": {ws},
					"opt_fields":   {"gid,name"},
				}, maxTeamProjects)
				if e != nil {
					var ae *asana.Error
					if errors.As(e, &ae) && (ae.Status == http.StatusBadRequest || ae.Status == http.StatusPaymentRequired || ae.Status == http.StatusForbidden || ae.Status == http.StatusNotFound) {
						return nil
					}
					return e
				}
				rawTeams = ts
				return nil
			},
			func(ctx context.Context) error {
				// 요금제·권한 제한(402/403)일 때만 빈 배열 폴백하고, 401/429/5xx 는 캐시 오염 방지를 위해 오류로 반환한다.
				ts, e := asana.GetAll[aTask](ctx, ac, "/tasks", url.Values{
					"assignee":        {gid},
					"workspace":       {ws},
					"completed_since": {"now"},
					"opt_fields":      {taskRowFields},
				}, maxListItems)
				if e != nil {
					if isPlanOrPermErr(e) {
						return nil
					}
					return e
				}
				rawTasks = ts
				return nil
			},
		)
		if err != nil {
			return nil, err
		}
		var photo *string
		if rawUser.Photo != nil {
			photo = rawUser.Photo.Image60
		}
		ab := s.customTypeOptions(ctx, rawTasks)
		tasks := make([]TaskRow, 0, len(rawTasks))
		for _, t := range rawTasks {
			tasks = append(tasks, toRow(t, myTaskSection(t), ab))
		}
		teams := refs(rawTeams)
		if teams == nil {
			teams = []Ref{}
		}
		return &UserProfile{
			GID:   rawUser.GID,
			Name:  rawUser.Name,
			Email: rawUser.Email,
			Photo: photo,
			Teams: teams,
			Tasks: tasks,
		}, nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, profile)
}

// isPlanOrPermErr 는 유료 요금제 제한(402) 또는 권한 부족(403) 오류인지 판별한다.
func isPlanOrPermErr(err error) bool {
	var ae *asana.Error
	return errors.As(err, &ae) && (ae.Status == http.StatusPaymentRequired || ae.Status == http.StatusForbidden)
}

// handleProjectCustomize 는 프로젝트 태스크 템플릿과 워크스페이스 커스텀 필드 목록을 병렬 조회한다(60초 TTL 캐시, ?refresh=1 우회).
func (s *Server) handleProjectCustomize(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if gid == "" {
		badRequest(w, "gid is required")
		return
	}
	ctx := r.Context()
	ws, err := s.workspaceFor(ctx, r)
	if err != nil {
		writeErr(w, err)
		return
	}
	key := gid + "|" + ws
	if isRefresh(r) {
		s.projectCustomize.Invalidate(key)
	}
	res, err := s.projectCustomize.Get(ctx, key, func(ctx context.Context) (*ProjectCustomize, error) {
		ac := s.client()
		var rawTemplates []aRef
		var rawFields []aCustomField
		err := parCtx(ctx,
			func(ctx context.Context) error {
				ts, e := asana.GetAll[aRef](ctx, ac, "/task_templates", url.Values{
					"project":    {gid},
					"opt_fields": {"gid,name"},
				}, maxProjectsList)
				if e != nil {
					if isPlanOrPermErr(e) {
						return nil
					}
					return e
				}
				rawTemplates = ts
				return nil
			},
			func(ctx context.Context) error {
				fs, e := asana.GetAll[aCustomField](ctx, ac, "/workspaces/"+url.PathEscape(ws)+"/custom_fields", url.Values{
					"opt_fields": {"gid,name,type,enabled"},
				}, maxProjectsList)
				if e != nil {
					if isPlanOrPermErr(e) {
						return nil
					}
					return e
				}
				rawFields = fs
				return nil
			},
		)
		if err != nil {
			return nil, err
		}
		templates := refs(rawTemplates)
		if templates == nil {
			templates = []Ref{}
		}
		fields := make([]CustomField, 0, len(rawFields))
		for _, f := range rawFields {
			fields = append(fields, toCustomField(f))
		}
		return &ProjectCustomize{
			TaskTemplates:   templates,
			WorkspaceFields: fields,
		}, nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, res)
}

// handleProjectAddCustomField 는 기존 워크스페이스 커스텀 필드를 프로젝트에 연결하거나 새 필드를 만들어 연결한다.
func (s *Server) handleProjectAddCustomField(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if gid == "" {
		badRequest(w, "gid is required")
		return
	}
	var body struct {
		CustomFieldGID string `json:"custom_field_gid"`
		Workspace      string `json:"workspace"`
		Name           string `json:"name"`
		Type           string `json:"type"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	ctx := r.Context()
	ac := s.client()
	fieldGID := strings.TrimSpace(body.CustomFieldGID)
	createdNew := false
	if fieldGID == "" {
		name := strings.TrimSpace(body.Name)
		if name == "" {
			badRequest(w, "custom_field_gid or name is required")
			return
		}
		switch body.Type {
		case "text", "number", "date":
		default:
			badRequest(w, "type must be text, number or date")
			return
		}
		ws := strings.TrimSpace(body.Workspace)
		if ws == "" {
			var err error
			if ws, err = s.defaultWorkspace(ctx); err != nil {
				writeErr(w, err)
				return
			}
		}
		var created aRef
		if err := ac.Post(ctx, "/custom_fields", url.Values{"opt_fields": {"gid"}}, map[string]any{
			"workspace":        ws,
			"name":             name,
			"resource_subtype": body.Type,
		}, &created); err != nil {
			writeErr(w, err)
			return
		}
		fieldGID = created.GID
		createdNew = true
	}
	if err := ac.Post(ctx, "/projects/"+url.PathEscape(gid)+"/addCustomFieldSetting", url.Values{"opt_fields": {"gid"}}, map[string]any{
		"custom_field": fieldGID,
	}, nil); err != nil {
		if createdNew {
			s.projectCustomize.InvalidateAll()
		}
		writeErr(w, err)
		return
	}
	s.project.Invalidate(gid)
	s.projectCustomize.InvalidateAll()
	s.task.InvalidateAll()
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleProjectRemoveCustomField 는 프로젝트에서 커스텀 필드 연결을 제거하고 프로젝트·작업 캐시를 무효화한다.
func (s *Server) handleProjectRemoveCustomField(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	field := r.PathValue("field")
	if gid == "" || field == "" {
		badRequest(w, "gid and field are required")
		return
	}
	if err := s.client().Post(r.Context(), "/projects/"+url.PathEscape(gid)+"/removeCustomFieldSetting", url.Values{"opt_fields": {"gid"}}, map[string]any{
		"custom_field": field,
	}, nil); err != nil {
		writeErr(w, err)
		return
	}
	s.project.Invalidate(gid)
	s.projectCustomize.Invalidate(gid)
	s.task.InvalidateAll()
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// handleInstantiateTaskTemplate 은 태스크 템플릿으로 새 작업을 생성하고 Job 폴링 후 생성된 TaskRow 를 반환한다.
func (s *Server) handleInstantiateTaskTemplate(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if gid == "" {
		badRequest(w, "gid is required")
		return
	}
	var body struct {
		Name string `json:"name"`
	}
	if err := decodeBody(r, &body); err != nil && !errors.Is(err, io.EOF) {
		badRequest(w, "invalid JSON body")
		return
	}
	ctx := r.Context()
	ac := s.client()
	data := map[string]any{}
	if name := strings.TrimSpace(body.Name); name != "" {
		data["name"] = name
	}
	var job struct {
		GID     string `json:"gid"`
		Status  string `json:"status"`
		NewTask *aRef  `json:"new_task"`
	}
	if err := ac.Post(ctx, "/task_templates/"+url.PathEscape(gid)+"/instantiateTask", url.Values{
		"opt_fields": {"gid,status,new_task.gid"},
	}, data, &job); err != nil {
		writeErr(w, err)
		return
	}
	var newGID string
	if job.Status == "succeeded" && job.NewTask != nil && job.NewTask.GID != "" {
		newGID = job.NewTask.GID
	} else {
		var code int
		var err error
		newGID, code, err = s.waitJob(ctx, job.GID, job.Status, "new_task")
		if err != nil {
			s.invalidateMutation("")
			if code != 0 {
				writeJSON(w, code, errBody{err.Error(), code})
			} else {
				writeErr(w, err)
			}
			return
		}
	}
	var t aTask
	if err := ac.Get(ctx, "/tasks/"+url.PathEscape(newGID), url.Values{"opt_fields": {taskRowFields}}, &t); err != nil {
		s.invalidateMutation("")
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

// handleDeleteProject deletes a project (web project ▾ "Delete project"): DELETE /projects/{gid}.
func (s *Server) handleDeleteProject(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	_, err := s.client().Do(r.Context(), http.MethodDelete, "/projects/"+url.PathEscape(gid), nil, nil)
	s.project.Invalidate(gid)
	s.projectOverview.Invalidate(gid)
	s.projectCustomize.Invalidate(gid)
	s.projects.InvalidateAll()
	s.teamDetail.InvalidateAll()
	s.portfolioDetail.InvalidateAll()
	s.typeahead.InvalidateAll()
	s.search.InvalidateAll()
	s.taskMeta.InvalidateAll()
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
	err := s.client().Put(r.Context(), "/sections/"+url.PathEscape(gid), url.Values{"opt_fields": {"gid"}}, map[string]any{"name": body.Name}, nil)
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
	_, err := s.client().Do(r.Context(), http.MethodDelete, "/sections/"+url.PathEscape(gid), nil, nil)
	s.invalidateMutation("")
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// sectionDupInclude 는 섹션 복제 시 각 작업 복제에 포함하는 필드 목록이다.
var sectionDupInclude = []string{"notes", "assignee", "subtasks", "attachments", "tags", "followers", "dates"}

const batchWriteConcurrency = 4

// handleDuplicateSection 은 섹션과 그 안의 작업(최대 50건, 구분선 제외)을 제한 동시성(4)으로 복제해 원본 섹션 바로 뒤에 순서대로 배치한다.
func (s *Server) handleDuplicateSection(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		ProjectGID string `json:"project_gid"`
		Name       string `json:"name"`
	}
	if err := decodeBody(r, &body); err != nil {
		badRequest(w, "invalid JSON body")
		return
	}
	body.ProjectGID = strings.TrimSpace(body.ProjectGID)
	if body.ProjectGID == "" {
		badRequest(w, "project_gid is required")
		return
	}
	ctx := r.Context()
	ac := s.client()
	name := strings.TrimSpace(body.Name)
	if name == "" {
		var orig aRef
		if err := ac.Get(ctx, "/sections/"+url.PathEscape(gid), url.Values{"opt_fields": {"name"}}, &orig); err != nil {
			writeErr(w, err)
			return
		}
		name = "Copy of " + orig.Name
	}
	var newSec aRef
	err := ac.Post(ctx, "/projects/"+url.PathEscape(body.ProjectGID)+"/sections", url.Values{"opt_fields": {"gid,name"}},
		map[string]any{"name": name, "insert_after": gid}, &newSec)
	s.invalidateMutation("")
	if err != nil {
		writeErr(w, err)
		return
	}
	var tasks []struct {
		GID             string `json:"gid"`
		Name            string `json:"name"`
		ResourceSubtype string `json:"resource_subtype"`
	}
	err = ac.Get(ctx, "/sections/"+url.PathEscape(gid)+"/tasks",
		url.Values{"opt_fields": {"gid,name,resource_subtype"}, "limit": {fmt.Sprintf("%d", maxDupSectionTask)}}, &tasks)
	if err != nil {
		writeErr(w, err)
		return
	}
	type dupSrc struct{ gid, name string }
	var srcs []dupSrc
	for _, t := range tasks {
		if t.ResourceSubtype == "section" {
			continue
		}
		srcs = append(srcs, dupSrc{t.GID, t.Name})
	}
	// 1단계: 작업 복제 + Job 대기를 제한 동시성(4)으로 병렬 실행
	newGIDs := make([]string, len(srcs))
	jobQ := url.Values{"opt_fields": {"gid,status,new_task.gid"}}
	sem := make(chan struct{}, batchWriteConcurrency)
	var wg sync.WaitGroup
	for i, src := range srcs {
		wg.Add(1)
		go func(idx int, t dupSrc) {
			defer wg.Done()
			defer func() {
				if rec := recover(); rec != nil {
					log.Printf("asanad: duplicateSection worker panic: %v", rec)
				}
			}()
			select {
			case sem <- struct{}{}:
				defer func() { <-sem }()
			case <-ctx.Done():
				return
			}
			var job struct {
				GID     string `json:"gid"`
				Status  string `json:"status"`
				NewTask *aRef  `json:"new_task"`
			}
			if err := ac.Post(ctx, "/tasks/"+url.PathEscape(t.gid)+"/duplicate", jobQ,
				map[string]any{"name": t.name, "include": sectionDupInclude}, &job); err != nil {
				return
			}
			if job.Status == "succeeded" && job.NewTask != nil && job.NewTask.GID != "" {
				newGIDs[idx] = job.NewTask.GID
				return
			}
			if g, _, err := s.waitJob(ctx, job.GID, job.Status, "new_task"); err == nil && g != "" {
				newGIDs[idx] = g
			}
		}(i, src)
	}
	wg.Wait()
	// 2단계: 원래 순서를 유지해 새 섹션에 배치
	copied, failed := 0, 0
	prevGID := ""
	for idx, newTaskGID := range newGIDs {
		if ctx.Err() != nil {
			failed += len(newGIDs) - idx
			break
		}
		if newTaskGID == "" {
			failed++
			continue
		}
		add := map[string]string{"task": newTaskGID}
		if prevGID != "" {
			add["insert_after"] = prevGID
		}
		if err := ac.Post(ctx, "/sections/"+url.PathEscape(newSec.GID)+"/addTask", nil, add, nil); err != nil {
			failed++
			continue
		}
		copied++
		prevGID = newTaskGID
	}
	s.invalidateMutation("")
	writeJSON(w, 200, map[string]any{
		"section": Ref{GID: newSec.GID, Name: newSec.Name},
		"copied":  copied,
		"failed":  failed,
	})
}

// isValidYYYYMMDD 는 문자열이 유효한 YYYY-MM-DD 날짜인지 검사한다.
func isValidYYYYMMDD(s string) bool {
	if len(s) != 10 || s[4] != '-' || s[7] != '-' {
		return false
	}
	_, err := time.Parse("2006-01-02", s)
	return err == nil
}

// handleImportProjectCSV 는 로컬 CSV 파일(5MB 이하, 최대 200행)을 읽어 프로젝트에 작업을 생성한다.
func (s *Server) handleImportProjectCSV(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	var body struct {
		Path string `json:"path"`
	}
	if err := decodeBody(r, &body); err != nil || strings.TrimSpace(body.Path) == "" {
		badRequest(w, "path is required")
		return
	}
	f, st, err := openRegularFile(body.Path, maxCSVImportBytes)
	if err != nil {
		if st != nil && st.Size() > maxCSVImportBytes {
			badRequest(w, "file is larger than 5MB")
			return
		}
		badRequest(w, "path must be a regular file")
		return
	}
	data, err := io.ReadAll(io.LimitReader(f, maxCSVImportBytes+1))
	f.Close()
	if err != nil {
		badRequest(w, "cannot read file")
		return
	}
	if len(data) > maxCSVImportBytes {
		badRequest(w, "file is larger than 5MB")
		return
	}
	data = bytes.TrimPrefix(data, []byte{0xEF, 0xBB, 0xBF})
	cr := csv.NewReader(bytes.NewReader(data))
	cr.FieldsPerRecord = -1
	records, err := cr.ReadAll()
	if err != nil {
		badRequest(w, "invalid CSV format")
		return
	}
	if len(records) <= 1 {
		writeJSON(w, 200, map[string]int{"created": 0, "failed": 0})
		return
	}
	// 첫 줄 헤더에서 열 위치 매핑
	nameCol, secCol, dueCol, notesCol := -1, -1, -1, -1
	for i, h := range records[0] {
		k := strings.ToLower(strings.TrimSpace(h))
		switch k {
		case "name", "task", "제목", "이름":
			if nameCol < 0 {
				nameCol = i
			}
		case "section", "섹션":
			if secCol < 0 {
				secCol = i
			}
		case "due date", "due", "마감일":
			if dueCol < 0 {
				dueCol = i
			}
		case "notes", "description", "설명":
			if notesCol < 0 {
				notesCol = i
			}
		}
	}
	if nameCol < 0 {
		nameCol = 0
	}
	cell := func(row []string, idx int) string {
		if idx < 0 || idx >= len(row) {
			return ""
		}
		return strings.TrimSpace(row[idx])
	}
	type importRow struct {
		name, section, dueOn, notes string
	}
	rows := make([]importRow, 0, min(len(records)-1, maxCSVImportRows))
	hasSection := false
	for _, rec := range records[1:] {
		name := cell(rec, nameCol)
		if name == "" {
			continue
		}
		sec := cell(rec, secCol)
		if sec != "" {
			hasSection = true
		}
		due := cell(rec, dueCol)
		if !isValidYYYYMMDD(due) {
			due = ""
		}
		rows = append(rows, importRow{
			name:    name,
			section: sec,
			dueOn:   due,
			notes:   cell(rec, notesCol),
		})
		if len(rows) >= maxCSVImportRows {
			break
		}
	}
	if len(rows) == 0 {
		writeJSON(w, 200, map[string]int{"created": 0, "failed": 0})
		return
	}
	ctx := r.Context()
	ac := s.client()
	// 프로젝트 소속 워크스페이스를 우선 사용(다중 워크스페이스 대응), 단일 워크스페이스면 추가 조회 생략
	ws := strings.TrimSpace(r.URL.Query().Get("workspace"))
	if ws == "" {
		me, err := s.getMe(ctx)
		if err != nil {
			writeErr(w, err)
			return
		}
		if len(me.Workspaces) > 1 {
			var pMeta struct {
				Workspace *aRef `json:"workspace"`
			}
			if err := ac.Get(ctx, "/projects/"+url.PathEscape(gid), url.Values{"opt_fields": {"workspace.gid"}}, &pMeta); err == nil && pMeta.Workspace != nil && pMeta.Workspace.GID != "" {
				ws = pMeta.Workspace.GID
			}
		}
		if ws == "" {
			ws = me.Workspace.GID
		}
	}
	secMap := map[string]string{}
	if hasSection {
		secs, err := asana.GetAll[aRef](ctx, ac, "/projects/"+url.PathEscape(gid)+"/sections", url.Values{"opt_fields": {"gid,name"}}, maxListItems)
		if err != nil {
			writeErr(w, err)
			return
		}
		for _, sec := range secs {
			secMap[strings.ToLower(strings.TrimSpace(sec.Name))] = sec.GID
		}
		for _, row := range rows {
			if row.section == "" {
				continue
			}
			k := strings.ToLower(row.section)
			if _, ok := secMap[k]; ok {
				continue
			}
			var newSec aRef
			if err := ac.Post(ctx, "/projects/"+url.PathEscape(gid)+"/sections", url.Values{"opt_fields": {"gid,name"}},
				map[string]any{"name": row.section}, &newSec); err == nil && newSec.GID != "" {
				secMap[k] = newSec.GID
			}
		}
	}
	var mu sync.Mutex
	created, failed := 0, 0
	sem := make(chan struct{}, batchWriteConcurrency)
	var wg sync.WaitGroup
	for _, row := range rows {
		wg.Add(1)
		go func(row importRow) {
			defer wg.Done()
			defer func() {
				if rec := recover(); rec != nil {
					log.Printf("asanad: importCSV worker panic: %v", rec)
					mu.Lock()
					failed++
					mu.Unlock()
				}
			}()
			select {
			case sem <- struct{}{}:
				defer func() { <-sem }()
			case <-ctx.Done():
				mu.Lock()
				failed++
				mu.Unlock()
				return
			}
			secGID := ""
			if row.section != "" {
				secGID = secMap[strings.ToLower(row.section)]
			}
			// memberships 를 직접 넘겨 POST /tasks 1회로 섹션 배치까지 끝내고 고아 작업을 방지한다.
			taskData := map[string]any{
				"workspace": ws,
				"name":      row.name,
			}
			if secGID != "" {
				taskData["memberships"] = []map[string]string{{"project": gid, "section": secGID}}
			} else {
				taskData["projects"] = []string{gid}
			}
			if row.notes != "" {
				taskData["notes"] = row.notes
			}
			if row.dueOn != "" {
				taskData["due_on"] = row.dueOn
			}
			var createdTask aRef
			if err := ac.Post(ctx, "/tasks", url.Values{"opt_fields": {"gid"}}, taskData, &createdTask); err != nil || createdTask.GID == "" {
				mu.Lock()
				failed++
				mu.Unlock()
				return
			}
			mu.Lock()
			created++
			mu.Unlock()
		}(row)
	}
	wg.Wait()
	s.invalidateMutation("")
	writeJSON(w, 200, map[string]int{"created": created, "failed": failed})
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
	err := s.client().Post(r.Context(), "/sections/"+url.PathEscape(body.SectionGID)+"/addTask", nil, add, nil)
	s.invalidateMutation(gid) // also on error: state is unknown
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

// duplicateInclude is the documented set of POST /tasks/{gid}/duplicate "include" values that the web
// "Duplicate task" dialog copies by default (followers and dates are left out).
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
	ac := s.client()
	var job struct {
		GID     string `json:"gid"`
		Status  string `json:"status"`
		NewTask *aRef  `json:"new_task"`
	}
	jobQ := url.Values{"opt_fields": {"gid,status,new_task.gid"}}
	err := ac.Post(ctx, "/tasks/"+url.PathEscape(gid)+"/duplicate", jobQ,
		map[string]any{"name": body.Name, "include": include}, &job)
	s.invalidateMutation("") // also on error: state is unknown
	if err != nil {
		writeErr(w, err)
		return
	}
	var newGID string
	if job.Status == "succeeded" && job.NewTask != nil && job.NewTask.GID != "" {
		newGID = job.NewTask.GID
	} else {
		if job.GID == "" && job.Status != "failed" {
			writeJSON(w, http.StatusBadGateway, errBody{"duplicate job has no gid", http.StatusBadGateway})
			return
		}
		var code int
		newGID, code, err = s.waitJob(ctx, job.GID, job.Status, "new_task")
		if err != nil {
			if code != 0 {
				writeJSON(w, code, errBody{"duplicate " + err.Error(), code})
			} else {
				writeErr(w, err)
			}
			return
		}
	}
	var t aTask
	if err := ac.Get(ctx, "/tasks/"+url.PathEscape(newGID), url.Values{"opt_fields": {taskRowFields}}, &t); err != nil {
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
		Text          string `json:"text"`
		HTMLText      string `json:"html_text"`
		ParentComment string `json:"parent_comment"`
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
	pc := strings.TrimSpace(body.ParentComment)
	if pc != "" {
		payload["parent_comment"] = pc
	}
	var st aStory
	err := s.client().Post(r.Context(), "/tasks/"+url.PathEscape(gid)+"/stories", url.Values{"opt_fields": {storyFields}}, payload, &st)
	s.invalidateMutation(gid)
	if err != nil {
		writeErr(w, err)
		return
	}
	// Asana POST /tasks/{gid}/stories 응답은 대댓글에서도 anchor_gid 를 비우거나 작업 gid 로 돌려줄 수 있다.
	// 이 경우 직후 UI 가 최상위 댓글로 오분류했다가 SSE 재조회 시 스레드로 튀므로 요청한 parent_comment 로 보정한다.
	if pc != "" && (st.AnchorGID == nil || strings.TrimSpace(*st.AnchorGID) == "" || *st.AnchorGID == gid) {
		anchor := pc
		st.AnchorGID = &anchor
	}
	writeJSON(w, 200, toStory(st))
}

// invalidateStory drops what a comment change affects: that task's detail, its row counts, and inbox
// (or all cached tasks/counts when ?task= is omitted).
func (s *Server) invalidateStory(taskGID string) {
	if taskGID != "" {
		s.task.Invalidate(taskGID)
		s.counts.Invalidate(taskGID)
	} else {
		s.task.InvalidateAll()
		s.counts.InvalidateAll()
	}
	s.storyMeta.InvalidateAll()
	s.storyMiss.InvalidateAll()
	s.inboxTaskStories.InvalidateAll()
	s.inbox.InvalidateAll()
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
	gid := r.PathValue("gid")
	var st aStory
	err := s.client().Put(r.Context(), "/stories/"+url.PathEscape(gid), url.Values{"opt_fields": {storyFields}}, payload, &st)
	s.invalidateStory(r.URL.Query().Get("task"))
	if body.Liked != nil {
		s.storyReactions.Invalidate(gid + "|👍")
	}
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, toStory(st))
}

// handleStoryReactions returns users who reacted with emoji_base on a story.
// Upstream: GET /reactions?target={story_gid}&emoji_base={emoji}&opt_fields=emoji,user.gid,user.name.
// Cached per (story_gid, emoji_base) for 60s with singleflight (?refresh=1 bypasses).
func (s *Server) handleStoryReactions(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	emoji := r.URL.Query().Get("emoji_base")
	if gid == "" || emoji == "" {
		badRequest(w, "gid and emoji_base are required")
		return
	}
	key := gid + "|" + emoji
	if isRefresh(r) {
		s.storyReactions.Invalidate(key)
	}
	users, err := s.storyReactions.Get(r.Context(), key, func(ctx context.Context) ([]UserRef, error) {
		type aReaction struct {
			Emoji string `json:"emoji"`
			User  *aUser `json:"user"`
		}
		raw, err := asana.GetAll[aReaction](ctx, s.client(), "/reactions", url.Values{
			"target":     {gid},
			"emoji_base": {emoji},
			"opt_fields": {"emoji,user.gid,user.name"},
		}, 100)
		if err != nil {
			return nil, err
		}
		out := make([]UserRef, 0, len(raw))
		seen := make(map[string]struct{}, len(raw))
		for _, item := range raw {
			if item.User == nil || item.User.GID == "" {
				continue
			}
			if _, dup := seen[item.User.GID]; dup {
				continue
			}
			seen[item.User.GID] = struct{}{}
			out = append(out, UserRef{GID: item.User.GID, Name: item.User.Name})
		}
		return out, nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]any{"users": users})
}

// handleTaskLikes returns users who liked a task.
// Upstream: GET /tasks/{gid}?opt_fields=likes.user.gid,likes.user.name.
// Cached per task gid for 60s with singleflight (?refresh=1 bypasses).
func (s *Server) handleTaskLikes(w http.ResponseWriter, r *http.Request) {
	gid := r.PathValue("gid")
	if gid == "" {
		badRequest(w, "gid is required")
		return
	}
	if isRefresh(r) {
		s.taskLikes.Invalidate(gid)
	}
	users, err := s.taskLikes.Get(r.Context(), gid, func(ctx context.Context) ([]UserRef, error) {
		var res struct {
			Likes []struct {
				User *aUser `json:"user"`
			} `json:"likes"`
		}
		if err := s.client().Get(ctx, "/tasks/"+url.PathEscape(gid), url.Values{
			"opt_fields": {"likes.user.gid,likes.user.name"},
		}, &res); err != nil {
			return nil, err
		}
		out := make([]UserRef, 0, len(res.Likes))
		seen := make(map[string]struct{}, len(res.Likes))
		for _, item := range res.Likes {
			if item.User == nil || item.User.GID == "" {
				continue
			}
			if _, dup := seen[item.User.GID]; dup {
				continue
			}
			seen[item.User.GID] = struct{}{}
			out = append(out, UserRef{GID: item.User.GID, Name: item.User.Name})
		}
		return out, nil
	})
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]any{"users": users})
}

func (s *Server) handleDeleteStory(w http.ResponseWriter, r *http.Request) {
	_, err := s.client().Do(r.Context(), http.MethodDelete, "/stories/"+url.PathEscape(r.PathValue("gid")), nil, nil)
	s.invalidateStory(r.URL.Query().Get("task"))
	s.storyReactions.InvalidateAll()
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, map[string]bool{"ok": true})
}

func isPaginationTokenExpired(err error) bool {
	var ae *asana.Error
	if !errors.As(err, &ae) || ae.Status != http.StatusBadRequest {
		return false
	}
	msg := strings.ToLower(ae.Message)
	return strings.Contains(msg, "pagination token") && strings.Contains(msg, "expired")
}

func (s *Server) handleInbox(w http.ResponseWriter, r *http.Request) {
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	offset := strings.TrimSpace(r.URL.Query().Get("offset"))
	if isRefresh(r) {
		s.inbox.InvalidateAll()
	}
	page, err := s.getInbox(r.Context(), ws, offset)
	if err != nil {
		if offset != "" && isPaginationTokenExpired(err) {
			s.inbox.InvalidateAll()
		}
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, page)
}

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
	err := s.client().Post(ctx, "/users/me/notifications/"+op, nil, map[string]any{"workspace": body.Workspace, "notification_gids": body.GIDs}, &out)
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

// reRegionalS3 matches regional AWS S3 endpoints such as s3.us-east-1.amazonaws.com or
// bucket.s3.us-east-1.amazonaws.com (and s3-region forms).
var reRegionalS3 = regexp.MustCompile(`^([a-z0-9][a-z0-9.-]*\.)?s3[.-][a-z0-9-]+\.amazonaws\.com$`)

func imageURLAllowed(raw string) (*url.URL, bool) {
	u, err := url.Parse(raw)
	if err != nil || u.Scheme != "https" || u.User != nil {
		return nil, false
	}
	if p := u.Port(); p != "" && p != "443" {
		return nil, false
	}
	h := strings.ToLower(u.Hostname())
	// 프로필 사진·첨부는 asanausercontent.com, S3(전역·리전별), CloudFront 에서 내려온다.
	ok := h == "asana.com" || strings.HasSuffix(h, ".asana.com") ||
		h == "asanausercontent.com" || strings.HasSuffix(h, ".asanausercontent.com") ||
		h == "s3.amazonaws.com" || strings.HasSuffix(h, ".s3.amazonaws.com") ||
		reRegionalS3.MatchString(h) ||
		strings.HasSuffix(h, ".cloudfront.net")
	return u, ok
}

const maxImageBytes = 8 << 20

// imageCacheKey strips ephemeral signature/expiration query parameters so re-signed Asana CDN/S3/CloudFront
// URLs for the same asset hit the daemon cache while preserving identifying params such as asset_id.
func imageCacheKey(u *url.URL) string {
	cp := *u
	cp.Fragment = ""
	if cp.RawQuery != "" {
		q := cp.Query()
		for k := range q {
			kl := strings.ToLower(k)
			if strings.HasPrefix(kl, "x-amz-") || kl == "e" || kl == "t" || kl == "expires" ||
				kl == "signature" || kl == "key-pair-id" || kl == "policy" || kl == "awsaccesskeyid" {
				q.Del(k)
			}
		}
		cp.RawQuery = q.Encode()
	}
	return cp.String()
}

func (s *Server) handleImage(w http.ResponseWriter, r *http.Request) {
	raw := r.URL.Query().Get("url")
	u, ok := imageURLAllowed(raw)
	if !ok {
		badRequest(w, "url host not allowed")
		return
	}
	fetchURL := u.String()
	key := imageCacheKey(u)
	img, ct, hit := s.images.Get(key)
	if !hit {
		ci, err := s.imgSF.Do(r.Context(), key, func(ctx context.Context) (cachedImage, error) {
			req, err := http.NewRequestWithContext(ctx, http.MethodGet, fetchURL, nil) // no Authorization header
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

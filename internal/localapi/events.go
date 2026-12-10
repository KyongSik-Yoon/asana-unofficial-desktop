package localapi

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"net/http"
	"net/url"
	"sort"
	"strings"
	"sync"
	"time"

	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/asana"
)

type watchRef struct{ kind, gid string }

type sseClient struct {
	ch    chan []byte
	watch []watchRef
}

// hub tracks SSE clients. The background poller exists only while at least one client is connected
// (plus a short grace window so rapid watch_key reconnects reuse syncTokens and signatures without
// hammering upstream). After the grace window with zero clients, the poller is cancelled (idle cost 0).
type hub struct {
	s          *Server
	mu         sync.Mutex
	clients    map[*sseClient]struct{}
	cancel     context.CancelFunc
	graceTimer *time.Timer
	graceGen   uint64
}

func newHub(s *Server) *hub { return &hub{s: s, clients: map[*sseClient]struct{}{}} }

func (h *hub) add(c *sseClient) {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.clients[c] = struct{}{}
	h.graceGen++
	if h.graceTimer != nil {
		h.graceTimer.Stop()
		h.graceTimer = nil
	}
	if h.cancel == nil {
		ctx, cancel := context.WithCancel(context.Background())
		h.cancel = cancel
		go h.s.poll(ctx)
	}
}

func (h *hub) remove(c *sseClient) {
	h.mu.Lock()
	defer h.mu.Unlock()
	delete(h.clients, c)
	if len(h.clients) != 0 || h.cancel == nil {
		return
	}
	grace := h.s.pollGrace
	if grace <= 0 {
		h.graceGen++
		h.cancel()
		h.cancel = nil
		return
	}
	if h.graceTimer != nil {
		h.graceTimer.Stop()
	}
	h.graceGen++
	gen := h.graceGen
	h.graceTimer = time.AfterFunc(grace, func() {
		h.mu.Lock()
		defer h.mu.Unlock()
		if h.graceGen != gen {
			return
		}
		h.graceTimer = nil
		if len(h.clients) == 0 && h.cancel != nil {
			h.cancel()
			h.cancel = nil
		}
	})
}

func (h *hub) stop() {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.graceGen++
	if h.graceTimer != nil {
		h.graceTimer.Stop()
		h.graceTimer = nil
	}
	if h.cancel != nil {
		h.cancel()
		h.cancel = nil
	}
}

func (h *hub) watched() []watchRef {
	h.mu.Lock()
	defer h.mu.Unlock()
	seen := map[watchRef]bool{}
	for c := range h.clients {
		for _, w := range c.watch {
			seen[w] = true
		}
	}
	out := make([]watchRef, 0, len(seen))
	for w := range seen {
		out = append(out, w)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].kind+out[i].gid < out[j].kind+out[j].gid })
	return out
}

func (h *hub) broadcast(resource, gid string) {
	b, _ := json.Marshal(map[string]string{"resource": resource, "gid": gid})
	h.mu.Lock()
	defer h.mu.Unlock()
	for c := range h.clients {
		select {
		case c.ch <- b:
		default: // slow client: drop, it will refetch on the next event
		}
	}
}

func parseWatch(q string) []watchRef {
	var out []watchRef
	for _, part := range strings.Split(q, ",") {
		kind, gid, ok := strings.Cut(strings.TrimSpace(part), ":")
		if !ok || gid == "" || strings.ContainsAny(gid, "/?# ") || (kind != "project" && kind != "task") {
			continue
		}
		out = append(out, watchRef{kind, gid})
		if len(out) >= 20 {
			break
		}
	}
	return out
}

func (s *Server) handleEvents(w http.ResponseWriter, r *http.Request) {
	fl, ok := w.(http.Flusher)
	if !ok {
		writeJSON(w, 500, errBody{"streaming unsupported", 500})
		return
	}
	c := &sseClient{ch: make(chan []byte, 32), watch: parseWatch(r.URL.Query().Get("watch"))}
	s.hub.add(c)
	defer s.hub.remove(c)
	h := w.Header()
	h.Set("Content-Type", "text/event-stream")
	h.Set("Cache-Control", "no-cache")
	h.Set("X-Accel-Buffering", "no")
	w.WriteHeader(200)
	if _, err := fmt.Fprint(w, ": connected\n\n"); err != nil {
		return
	}
	fl.Flush()
	hb := time.NewTicker(s.heartbeat) // exists only while this client is connected
	defer hb.Stop()
	for {
		select {
		case <-r.Context().Done():
			return
		case <-s.quit:
			return
		case b := <-c.ch:
			if _, err := fmt.Fprintf(w, "event: changed\ndata: %s\n\n", b); err != nil {
				return
			}
			fl.Flush()
		case <-hb.C:
			if _, err := fmt.Fprint(w, ": ping\n\n"); err != nil {
				return
			}
			fl.Flush()
		}
	}
}

// change invalidates caches for a detected change and notifies clients.
func (s *Server) change(resource, gid string) {
	switch resource {
	case "task":
		s.invalidateMutation(gid)
	case "project":
		s.project.Invalidate(gid)
		s.projectOverview.Invalidate(gid)
		s.projects.InvalidateAll()
		s.sidebar.InvalidateAll()
		s.teamDetail.InvalidateAll()
		s.portfolioDetail.InvalidateAll()
		s.myTasks.InvalidateAll()
	case "my-tasks":
		s.myTasks.InvalidateAll()
	case "inbox":
		s.inbox.InvalidateAll()
	}
	s.hub.broadcast(resource, gid)
}

func safeCall(fn func()) {
	defer func() {
		if r := recover(); r != nil {
			log.Printf("asanad: poller panic: %v", r)
		}
	}()
	fn()
}

// pollLogLimiter keeps a sustained outage from writing one line per poll tick (the poller runs every 15s per
// watched resource, so a day offline would otherwise write megabytes). A failure is logged when it first appears,
// when its text changes (at most once per pollLogChangeEvery) and otherwise once per pollLogEvery with the number of
// repeats; the recovery is logged once.
type pollLogLimiter struct {
	mu   sync.Mutex
	last map[string]pollLogState
	now  func() time.Time     // nil = time.Now (tests)
	logf func(string, ...any) // nil = log.Printf (tests)
}

type pollLogState struct {
	msg      string
	at       time.Time
	repeats  int // failures since the last logged line
	failures int // failures since the last success
}

const (
	pollLogEvery       = 10 * time.Minute
	pollLogChangeEvery = time.Minute
	pollLogMaxKeys     = 256
)

func (l *pollLogLimiter) out(format string, args ...any) {
	if l.logf != nil {
		l.logf(format, args...)
		return
	}
	log.Printf(format, args...)
}

func (l *pollLogLimiter) clock() time.Time {
	if l.now != nil {
		return l.now()
	}
	return time.Now()
}

// fail records a failed poll of what (e.g. "poll events (project:1)") and logs it unless it would repeat.
func (l *pollLogLimiter) fail(what string, err error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	now, msg := l.clock(), err.Error()
	st, seen := l.last[what]
	st.failures++
	if seen {
		since := now.Sub(st.at)
		if since < pollLogChangeEvery || (msg == st.msg && since < pollLogEvery) {
			st.repeats++
			l.last[what] = st
			return
		}
	}
	if st.repeats > 0 {
		l.out("asanad: %s: %v (%d more failures since the last line)", what, err, st.repeats)
	} else {
		l.out("asanad: %s: %v", what, err)
	}
	if l.last == nil || len(l.last) >= pollLogMaxKeys {
		l.last = map[string]pollLogState{}
	}
	l.last[what] = pollLogState{msg: msg, at: now, failures: st.failures}
}

// ok records a successful poll; it logs once if what had been failing.
func (l *pollLogLimiter) ok(what string) {
	l.mu.Lock()
	defer l.mu.Unlock()
	st, seen := l.last[what]
	if !seen {
		return
	}
	delete(l.last, what)
	l.out("asanad: %s: recovered after %d failures", what, st.failures)
}

type pollSigState struct {
	inbox, myTasks         string
	haveInbox, haveMyTasks bool
}

// poll runs while at least one SSE client is connected (ctx is cancelled after pollGrace with 0 clients).
func (s *Server) poll(ctx context.Context) {
	syncTokens := map[string]string{}
	var sigs pollSigState
	safeCall(func() { s.pollEvents(ctx, syncTokens) })
	safeCall(func() { s.pollSignatures(ctx, &sigs) })

	evT := time.NewTicker(s.eventsEvery)
	defer evT.Stop()
	sigT := time.NewTicker(s.sigEvery)
	defer sigT.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-s.quit:
			return
		case <-evT.C:
			safeCall(func() { s.pollEvents(ctx, syncTokens) })
		case <-sigT.C:
			safeCall(func() { s.pollSignatures(ctx, &sigs) })
		}
	}
}

func (s *Server) pollEvents(ctx context.Context, tokens map[string]string) {
	ac := s.client()
	if ac == nil {
		return
	}
	watched := s.hub.watched()
	live := map[string]bool{}
	for _, w := range watched {
		key := w.kind + ":" + w.gid
		live[key] = true
		tok, had := tokens[key]
		touched := map[string]bool{}
		changed := false
		for page := 0; page < 5; page++ {
			q := url.Values{
				"resource":   {w.gid},
				"opt_fields": {"resource.gid,resource.resource_type"},
			}
			if had {
				q.Set("sync", tok)
			}
			env, err := ac.Do(ctx, http.MethodGet, "/events", q, nil)
			var ae *asana.Error
			switch {
			case err == nil:
				s.pollLog.ok("poll events (" + key + ")")
				tok, had = env.Sync, true
				tokens[key] = env.Sync
				var evs []struct {
					Resource struct {
						GID          string `json:"gid"`
						ResourceType string `json:"resource_type"`
					} `json:"resource"`
				}
				_ = json.Unmarshal(env.Data, &evs)
				if len(evs) > 0 {
					changed = true
					for _, e := range evs {
						if e.Resource.ResourceType == "task" && e.Resource.GID != "" && e.Resource.GID != w.gid && !touched[e.Resource.GID] {
							touched[e.Resource.GID] = true
							s.change("task", e.Resource.GID)
						}
					}
				}
				if !env.HasMore {
					page = 5
				}
			case errors.As(err, &ae) && ae.Status == http.StatusPreconditionFailed:
				s.pollLog.ok("poll events (" + key + ")")
				tokens[key] = ae.Sync
				if had { // token expired: we may have missed changes
					changed = true
				}
				page = 5
			default:
				// transient failure (network, 429, 404): keep the token, try again next tick
				if ctx.Err() == nil {
					s.pollLog.fail("poll events ("+key+")", err)
				}
				page = 5
			}
		}
		if changed {
			s.change(w.kind, w.gid)
		}
	}
	for k := range tokens {
		if !live[k] {
			delete(tokens, k)
		}
	}
}

func (s *Server) pollSignatures(ctx context.Context, st *pollSigState) {
	ac := s.client()
	if ac == nil {
		return
	}
	ws, err := s.defaultWorkspace(ctx)
	if err != nil {
		if ctx.Err() == nil {
			s.pollLog.fail("poll workspace", err)
		}
		return
	}
	s.pollLog.ok("poll workspace")
	// 수신함 시그니처는 작업별 메타 보강 없이 gid·is_read 만 경량 조회한다.
	type notifSig struct {
		GID    string `json:"gid"`
		IsRead bool   `json:"is_read"`
	}
	if ns, err := asana.GetAll[notifSig](ctx, ac, "/users/me/notifications", url.Values{
		"workspace":  {ws},
		"opt_fields": {"gid,is_read"},
	}, 50); err == nil {
		var sb strings.Builder
		for _, n := range ns {
			fmt.Fprintf(&sb, "%s:%t;", n.GID, n.IsRead)
		}
		ib := sb.String()
		if st.haveInbox && ib != st.inbox {
			s.change("inbox", "")
		}
		st.inbox = ib
		st.haveInbox = true
		s.pollLog.ok("poll inbox signature")
	} else if ctx.Err() == nil {
		s.pollLog.fail("poll inbox signature", err)
	}

	if list, err := s.userTaskListGID(ctx, ws); err == nil {
		s.pollLog.ok("poll user_task_list")
		ts, err := asana.GetAll[aTask](ctx, ac, "/user_task_lists/"+list+"/tasks", url.Values{
			"completed_since": {"now"}, "opt_fields": {"gid,modified_at"}}, 100)
		if err == nil {
			var sb strings.Builder
			for _, t := range ts {
				fmt.Fprintf(&sb, "%s:%s;", t.GID, t.ModifiedAt)
			}
			mt := sb.String()
			if st.haveMyTasks && mt != st.myTasks {
				s.change("my-tasks", "")
			}
			st.myTasks = mt
			st.haveMyTasks = true
			s.pollLog.ok("poll my-tasks signature")
		} else if ctx.Err() == nil {
			s.pollLog.fail("poll my-tasks signature", err)
		}
	} else if ctx.Err() == nil {
		s.pollLog.fail("poll user_task_list", err)
	}
}

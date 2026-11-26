package localapi

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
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
}

func newHub(s *Server) *hub { return &hub{s: s, clients: map[*sseClient]struct{}{}} }

func (h *hub) add(c *sseClient) {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.clients[c] = struct{}{}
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
		h.cancel()
		h.cancel = nil
		return
	}
	if h.graceTimer != nil {
		h.graceTimer.Stop()
	}
	h.graceTimer = time.AfterFunc(grace, func() {
		h.mu.Lock()
		defer h.mu.Unlock()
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
	fmt.Fprint(w, ": connected\n\n")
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
			fmt.Fprintf(w, "event: changed\ndata: %s\n\n", b)
			fl.Flush()
		case <-hb.C:
			fmt.Fprint(w, ": ping\n\n")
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
	defer func() { _ = recover() }()
	fn()
}

// poll runs while at least one SSE client is connected (ctx is cancelled after pollGrace with 0 clients).
func (s *Server) poll(ctx context.Context) {
	syncTokens := map[string]string{}
	var sigs struct {
		inbox, myTasks string
		have           bool
	}
	safeCall(func() { s.pollEvents(ctx, syncTokens) })
	safeCall(func() { s.pollSignatures(ctx, &sigs.inbox, &sigs.myTasks, &sigs.have) })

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
			safeCall(func() { s.pollSignatures(ctx, &sigs.inbox, &sigs.myTasks, &sigs.have) })
		}
	}
}

func (s *Server) pollEvents(ctx context.Context, tokens map[string]string) {
	watched := s.hub.watched()
	live := map[string]bool{}
	for _, w := range watched {
		key := w.kind + ":" + w.gid
		live[key] = true
		tok, had := tokens[key]
		touched := map[string]bool{}
		changed := false
		for page := 0; page < 5; page++ {
			q := url.Values{"resource": {w.gid}}
			if had {
				q.Set("sync", tok)
			}
			env, err := s.ac.Do(ctx, http.MethodGet, "/events", q, nil)
			var ae *asana.Error
			switch {
			case err == nil:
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
				tokens[key] = ae.Sync
				if had { // token expired: we may have missed changes
					changed = true
				}
				page = 5
			default:
				// transient failure (network, 429, 404): keep the token, try again next tick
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

func (s *Server) pollSignatures(ctx context.Context, inboxSig, tasksSig *string, have *bool) {
	ws, err := s.defaultWorkspace(ctx)
	if err != nil {
		return
	}
	var ib, mt string
	ibOK, mtOK := false, false
	if ns, err := s.fetchInbox(ctx, ws); err == nil {
		var sb strings.Builder
		for _, n := range ns {
			fmt.Fprintf(&sb, "%s:%t;", n.GID, n.IsRead)
		}
		ib, ibOK = sb.String(), true
	}
	if list, err := s.userTaskListGID(ctx, ws); err == nil {
		ts, err := asana.GetAll[aTask](ctx, s.ac, "/user_task_lists/"+list+"/tasks", url.Values{
			"completed_since": {"now"}, "opt_fields": {"gid,modified_at"}}, 100)
		if err == nil {
			var sb strings.Builder
			for _, t := range ts {
				fmt.Fprintf(&sb, "%s:%s;", t.GID, t.ModifiedAt)
			}
			mt, mtOK = sb.String(), true
		}
	}
	if *have {
		if ibOK && ib != *inboxSig {
			s.change("inbox", "")
		}
		if mtOK && mt != *tasksSig {
			s.change("my-tasks", "")
		}
	}
	if ibOK {
		*inboxSig = ib
	}
	if mtOK {
		*tasksSig = mt
	}
	if ibOK && mtOK {
		*have = true
	}
}

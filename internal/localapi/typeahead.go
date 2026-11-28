package localapi

import (
	"context"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"time"
)

const (
	typeaheadTTL          = 20 * time.Second
	typeaheadDefaultCount = 10
	typeaheadMaxCount     = 20

	typeaheadUserFields    = "name,photo.image_60x60,email"
	typeaheadProjectFields = "name,color,icon"
	typeaheadTaskFields    = "name,completed,projects.name,projects.color,projects.icon,assignee.name,assignee.photo.image_60x60," +
		"custom_type.gid,custom_type_status_option.gid,custom_type_status_option.name,custom_type_status_option.color," +
		"custom_fields.gid,custom_fields.name,custom_fields.type,custom_fields.display_value"
)

// TypeaheadUser is a UserRef plus the optional email (omitted when Asana did not return one).
type TypeaheadUser struct {
	UserRef
	Email string `json:"email,omitempty"`
}

type TypeaheadTask struct {
	GID          string        `json:"gid"`
	Name         string        `json:"name"`
	Completed    bool          `json:"completed"`
	Projects     []ProjectRef  `json:"projects"`
	Assignee     *UserRef      `json:"assignee"`
	CustomStatus *CustomStatus `json:"custom_status,omitempty"`
	CustomID     string        `json:"custom_id,omitempty"`
}

// Typeahead always carries all keys; types that were not requested stay empty.
type Typeahead struct {
	Users    []TypeaheadUser `json:"users"`
	Projects []ProjectRef    `json:"projects"`
	Tasks    []TypeaheadTask `json:"tasks"`
	Tags     []TagRef        `json:"tags"`
}

func newTypeahead() *Typeahead {
	return &Typeahead{Users: []TypeaheadUser{}, Projects: []ProjectRef{}, Tasks: []TypeaheadTask{}, Tags: []TagRef{}}
}

func taskCustomID(t aTask) string {
	for _, cf := range t.CustomFields {
		if cf.DisplayValue == nil || *cf.DisplayValue == "" {
			continue
		}
		if cf.Type == "custom_id" {
			return *cf.DisplayValue
		}
	}
	return ""
}

// typeaheadGet fetches (ws, typ, query, count) through a 20s TTL cache + singleflight.
// typ is "user", "project", "task", "tag" or "all" (the three upstream calls run in parallel).
func (s *Server) typeaheadGet(ctx context.Context, ws, typ, query string, count int, refresh bool) (*Typeahead, error) {
	key := ws + "|" + typ + "|" + strconv.Itoa(count) + "|" + query
	if refresh {
		s.typeahead.Invalidate(key)
	}
	return s.typeahead.Get(ctx, key, func(ctx context.Context) (*Typeahead, error) {
		out := newTypeahead()
		var fns []func() error
		if typ == "user" || typ == "all" {
			fns = append(fns, func() error {
				var raw []aUser
				if err := s.typeaheadFetch(ctx, ws, "user", typeaheadUserFields, query, count, &raw); err != nil {
					return err
				}
				for _, u := range raw {
					if r := u.ref(); r != nil {
						out.Users = append(out.Users, TypeaheadUser{UserRef: *r, Email: u.Email})
					}
				}
				return nil
			})
		}
		if typ == "project" || typ == "all" {
			fns = append(fns, func() error {
				var raw []aProject
				if err := s.typeaheadFetch(ctx, ws, "project", typeaheadProjectFields, query, count, &raw); err != nil {
					return err
				}
				out.Projects = projectRefs(raw)
				return nil
			})
		}
		if typ == "task" || typ == "all" {
			fns = append(fns, func() error {
				var raw []aTask
				if err := s.typeaheadFetch(ctx, ws, "task", typeaheadTaskFields, query, count, &raw); err != nil {
					return err
				}
				ab := s.customTypeOptions(ctx, raw)
				for _, t := range raw {
					var cs *CustomStatus
					if t.CustomStatus != nil && t.CustomStatus.Name != "" {
						cs = &CustomStatus{GID: t.CustomStatus.GID, Name: t.CustomStatus.Name, Color: t.CustomStatus.Color, Abbr: ab.abbr(t)}
					}
					out.Tasks = append(out.Tasks, TypeaheadTask{
						GID: t.GID, Name: t.Name, Completed: t.Completed,
						Projects: projectRefs(t.Projects), Assignee: t.Assignee.ref(),
						CustomStatus: cs, CustomID: taskCustomID(t),
					})
				}
				return nil
			})
		}
		// 태그는 "all" 에 넣지 않는다(검색 화면은 태그를 보이지 않음)
		if typ == "tag" {
			fns = append(fns, func() error {
				var raw []aTag
				if err := s.typeaheadFetch(ctx, ws, "tag", "name,color", query, count, &raw); err != nil {
					return err
				}
				for _, t := range raw {
					out.Tags = append(out.Tags, TagRef{GID: t.GID, Name: t.Name, Color: t.Color})
				}
				return nil
			})
		}
		if err := par(fns...); err != nil {
			return nil, err
		}
		return out, nil
	})
}

func (s *Server) typeaheadFetch(ctx context.Context, ws, resourceType, fields, query string, count int, out any) error {
	return s.client().Get(ctx, "/workspaces/"+url.PathEscape(ws)+"/typeahead", url.Values{
		"resource_type": {resourceType}, "query": {query}, "count": {strconv.Itoa(count)}, "opt_fields": {fields}}, out)
}

func (s *Server) handleTypeahead(w http.ResponseWriter, r *http.Request) {
	q := r.URL.Query()
	typ := strings.TrimSpace(q.Get("type"))
	if typ == "" {
		typ = "all"
	}
	switch typ {
	case "user", "task", "project", "tag", "all":
	default:
		badRequest(w, "type must be user, task, project, tag or all")
		return
	}
	count := typeaheadDefaultCount
	if c := q.Get("count"); c != "" {
		n, err := strconv.Atoi(c)
		if err != nil {
			badRequest(w, "count must be an integer")
			return
		}
		count = min(max(n, 1), typeaheadMaxCount)
	}
	ws, err := s.workspaceFor(r.Context(), r)
	if err != nil {
		writeErr(w, err)
		return
	}
	v, err := s.typeaheadGet(r.Context(), ws, typ, q.Get("query"), count, isRefresh(r))
	if err != nil {
		writeErr(w, err)
		return
	}
	writeJSON(w, 200, v)
}

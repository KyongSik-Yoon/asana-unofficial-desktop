package localapi

import (
	"context"
	"log"
	"net/url"
	"strings"
	"sync"
	"time"
	"unicode/utf8"
)

const (
	customTypeTTL         = time.Hour
	customTypeConcurrency = 4
)

// CustomStatusOption is one selectable status option of a task's custom type.
type CustomStatusOption struct {
	GID   string `json:"gid"`
	Name  string `json:"name"`
	Color string `json:"color"`
	Abbr  string `json:"abbr"`
}

// typeOptions maps custom type gid -> full status options. A missing type means the fetch failed.
type typeOptions map[string][]CustomStatusOption

// abbr returns the badge character for a's custom status, falling back to the first rune of the
// status name when the type's options are unknown.
func (o typeOptions) abbr(a aTask) string {
	if a.CustomStatus == nil || a.CustomStatus.Name == "" {
		return ""
	}
	gid := ""
	if a.CustomType != nil {
		gid = a.CustomType.GID
	}
	return o.abbrFor(gid, a.CustomStatus.Name)
}

func (o typeOptions) abbrFor(typeGID, statusName string) string {
	if statusName == "" {
		return ""
	}
	opts := o[typeGID]
	names := make([]string, 0, len(opts))
	for _, opt := range opts {
		if opt.Name == statusName && opt.Abbr != "" {
			return opt.Abbr
		}
		names = append(names, opt.Name)
	}
	return statusAbbr(statusName, names)
}

func (o typeOptions) options(typeGID string) []CustomStatusOption {
	if typeGID == "" {
		return nil
	}
	opts := o[typeGID]
	if len(opts) == 0 {
		return nil
	}
	out := make([]CustomStatusOption, len(opts))
	copy(out, opts)
	return out
}

// statusAbbr mirrors Asana's web badge: the first rune of the first word of name that appears in
// no other option's name; if every word is shared, the first rune of the whole name.
func statusAbbr(name string, options []string) string {
	used := map[string]bool{}
	skipped := false
	for _, o := range options {
		if o == name && !skipped {
			skipped = true
			continue
		}
		for _, w := range strings.Fields(o) {
			used[w] = true
		}
	}
	for _, w := range strings.Fields(name) {
		if !used[w] {
			return firstRune(w)
		}
	}
	return firstRune(name)
}

func firstRune(s string) string {
	r, n := utf8.DecodeRuneInString(s)
	if n == 0 || r == utf8.RuneError {
		return ""
	}
	return string(r)
}

// customTypeOptions loads status options for each distinct custom type of tasks that carries
// a custom type or status (cached 1h, ≤4 concurrent fetches). Failed types are omitted, never an error.
func (s *Server) customTypeOptions(ctx context.Context, tasks ...[]aTask) typeOptions {
	seen := map[string]bool{}
	var gids []string
	for _, ts := range tasks {
		for _, t := range ts {
			if t.CustomType == nil || t.CustomType.GID == "" || seen[t.CustomType.GID] {
				continue
			}
			if t.CustomStatus == nil || t.CustomStatus.Name == "" {
				continue
			}
			seen[t.CustomType.GID] = true
			gids = append(gids, t.CustomType.GID)
		}
	}
	return s.loadCustomTypeOptions(ctx, gids)
}

func (s *Server) loadCustomTypeOptions(ctx context.Context, gids []string) typeOptions {
	out := typeOptions{}
	if len(gids) == 0 {
		return out
	}
	var mu sync.Mutex
	var wg sync.WaitGroup
	sem := make(chan struct{}, customTypeConcurrency)
	for _, gid := range gids {
		select {
		case sem <- struct{}{}:
		case <-ctx.Done():
			wg.Wait()
			return out
		}
		wg.Add(1)
		go func() {
			defer wg.Done()
			defer func() { <-sem }()
			defer func() {
				if r := recover(); r != nil {
					log.Printf("asanad: customTypeOptions panic: %v", r)
				}
			}()
			opts, err := s.customTypes.Get(ctx, gid, func(ctx context.Context) ([]CustomStatusOption, error) {
				var ct struct {
					StatusOptions []struct {
						GID   string `json:"gid"`
						Name  string `json:"name"`
						Color string `json:"color"`
					} `json:"status_options"`
				}
				if err := s.client().Get(ctx, "/custom_types/"+url.PathEscape(gid), url.Values{"opt_fields": {"status_options.gid,status_options.name,status_options.color"}}, &ct); err != nil {
					return nil, err
				}
				names := make([]string, 0, len(ct.StatusOptions))
				for _, o := range ct.StatusOptions {
					names = append(names, o.Name)
				}
				res := make([]CustomStatusOption, 0, len(ct.StatusOptions))
				for _, o := range ct.StatusOptions {
					res = append(res, CustomStatusOption{
						GID:   o.GID,
						Name:  o.Name,
						Color: o.Color,
						Abbr:  statusAbbr(o.Name, names),
					})
				}
				return res, nil
			})
			if err != nil {
				return
			}
			mu.Lock()
			out[gid] = opts
			mu.Unlock()
		}()
	}
	wg.Wait()
	return out
}

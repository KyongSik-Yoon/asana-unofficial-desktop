package localapi

import (
	"context"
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

// typeOptions maps custom type gid -> status option names. A missing type means the fetch failed.
type typeOptions map[string][]string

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
	return statusAbbr(a.CustomStatus.Name, o[gid])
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

// customTypeOptions loads status option names for each distinct custom type of tasks that carries
// a status (cached 1h, ≤4 concurrent fetches). Failed types are omitted, never an error.
func (s *Server) customTypeOptions(ctx context.Context, tasks ...[]aTask) typeOptions {
	seen := map[string]bool{}
	var gids []string
	for _, ts := range tasks {
		for _, t := range ts {
			if t.CustomStatus == nil || t.CustomStatus.Name == "" || t.CustomType == nil || t.CustomType.GID == "" || seen[t.CustomType.GID] {
				continue
			}
			seen[t.CustomType.GID] = true
			gids = append(gids, t.CustomType.GID)
		}
	}
	out := typeOptions{}
	var mu sync.Mutex
	var wg sync.WaitGroup
	sem := make(chan struct{}, customTypeConcurrency)
	for _, gid := range gids {
		wg.Add(1)
		sem <- struct{}{}
		go func() {
			defer wg.Done()
			defer func() { <-sem }()
			names, err := s.customTypes.Get(ctx, gid, func(ctx context.Context) ([]string, error) {
				var ct struct {
					StatusOptions []struct {
						Name string `json:"name"`
					} `json:"status_options"`
				}
				if err := s.ac.Get(ctx, "/custom_types/"+url.PathEscape(gid), url.Values{"opt_fields": {"status_options.name"}}, &ct); err != nil {
					return nil, err
				}
				names := make([]string, 0, len(ct.StatusOptions))
				for _, o := range ct.StatusOptions {
					names = append(names, o.Name)
				}
				return names, nil
			})
			if err != nil {
				return
			}
			mu.Lock()
			out[gid] = names
			mu.Unlock()
		}()
	}
	wg.Wait()
	return out
}

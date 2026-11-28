package localapi

import (
	"container/list"
	"context"
	"fmt"
	"log"
	"strings"
	"sync"
	"time"
)

const defaultMaxCacheEntries = 512

// singleflightGroup merges concurrent calls per key. The shared execution runs on a detached
// context so one caller's cancellation does not cancel the others.
type singleflightGroup[T any] struct {
	mu    sync.Mutex
	calls map[string]*sfCall[T]
}

type sfCall[T any] struct {
	done chan struct{}
	val  T
	err  error
}

func (g *singleflightGroup[T]) Do(ctx context.Context, key string, fn func(context.Context) (T, error)) (T, error) {
	g.mu.Lock()
	if g.calls == nil {
		g.calls = make(map[string]*sfCall[T])
	}
	if c, ok := g.calls[key]; ok {
		g.mu.Unlock()
		select {
		case <-c.done:
			return c.val, c.err
		case <-ctx.Done():
			var zero T
			return zero, ctx.Err()
		}
	}
	c := &sfCall[T]{done: make(chan struct{})}
	g.calls[key] = c
	g.mu.Unlock()

	go func() {
		runCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), 30*time.Second)
		defer cancel()
		defer func() {
			if r := recover(); r != nil {
				log.Printf("asanad: singleflight panic: %v", r)
				c.err = fmt.Errorf("singleflight panic: %v", r)
			}
			g.mu.Lock()
			delete(g.calls, key)
			g.mu.Unlock()
			close(c.done)
		}()
		c.val, c.err = fn(runCtx)
	}()

	select {
	case <-c.done:
		return c.val, c.err
	case <-ctx.Done():
		var zero T
		return zero, ctx.Err()
	}
}

type ttlEntry[T any] struct {
	key string
	val T
	at  time.Time
}

// ttlMap is a bounded keyed TTL cache with singleflight. Expired entries are pruned inline on
// access (no background goroutine), and oldest entries are evicted when maxEntries is exceeded.
// A generation counter keeps a fetch that was in flight during an invalidation from re-populating
// the cache with stale data.
type ttlMap[T any] struct {
	ttl        time.Duration
	maxEntries int
	mu         sync.Mutex
	gen        uint64
	order      *list.List // front = newest, back = oldest
	m          map[string]*list.Element
	sf         singleflightGroup[T]
}

func newTTLMap[T any](ttl time.Duration, maxEntries ...int) *ttlMap[T] {
	capN := defaultMaxCacheEntries
	if len(maxEntries) > 0 && maxEntries[0] > 0 {
		capN = maxEntries[0]
	}
	return &ttlMap[T]{
		ttl:        ttl,
		maxEntries: capN,
		order:      list.New(),
		m:          make(map[string]*list.Element),
	}
}

func (c *ttlMap[T]) pruneExpiredLocked(now time.Time) {
	for {
		back := c.order.Back()
		if back == nil {
			return
		}
		e := back.Value.(*ttlEntry[T])
		if now.Sub(e.at) < c.ttl {
			return
		}
		c.order.Remove(back)
		delete(c.m, e.key)
	}
}

func (c *ttlMap[T]) putLocked(key string, v T, now time.Time) {
	c.pruneExpiredLocked(now)
	if el, ok := c.m[key]; ok {
		e := el.Value.(*ttlEntry[T])
		e.val = v
		e.at = now
		c.order.MoveToFront(el)
	} else {
		el := c.order.PushFront(&ttlEntry[T]{key: key, val: v, at: now})
		c.m[key] = el
	}
	for len(c.m) > c.maxEntries {
		back := c.order.Back()
		if back == nil {
			break
		}
		e := back.Value.(*ttlEntry[T])
		c.order.Remove(back)
		delete(c.m, e.key)
	}
}

func (c *ttlMap[T]) Get(ctx context.Context, key string, fn func(context.Context) (T, error)) (T, error) {
	return c.GetCond(ctx, key, func(ctx context.Context) (T, bool, error) {
		v, err := fn(ctx)
		return v, true, err
	})
}

// GetCond caches the result of fn only when err == nil and cacheable == true (prevents partial-failure cache poisoning).
func (c *ttlMap[T]) GetCond(ctx context.Context, key string, fn func(context.Context) (T, bool, error)) (T, error) {
	now := time.Now()
	c.mu.Lock()
	c.pruneExpiredLocked(now)
	if el, ok := c.m[key]; ok {
		e := el.Value.(*ttlEntry[T])
		if now.Sub(e.at) < c.ttl {
			c.mu.Unlock()
			return e.val, nil
		}
		c.order.Remove(el)
		delete(c.m, key)
	}
	c.mu.Unlock()
	return c.sf.Do(ctx, key, func(runCtx context.Context) (T, error) {
		c.mu.Lock()
		gen := c.gen
		c.mu.Unlock()
		v, cacheable, err := fn(runCtx)
		if err == nil && cacheable {
			c.mu.Lock()
			if c.gen == gen {
				c.putLocked(key, v, time.Now())
			}
			c.mu.Unlock()
		}
		return v, err
	})
}

// Peek returns a fresh cached value without fetching.
func (c *ttlMap[T]) Peek(key string) (T, bool) {
	now := time.Now()
	c.mu.Lock()
	defer c.mu.Unlock()
	c.pruneExpiredLocked(now)
	if el, ok := c.m[key]; ok {
		e := el.Value.(*ttlEntry[T])
		if now.Sub(e.at) < c.ttl {
			return e.val, true
		}
		c.order.Remove(el)
		delete(c.m, key)
	}
	var zero T
	return zero, false
}

// Gen returns the current invalidation generation counter.
func (c *ttlMap[T]) Gen() uint64 {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.gen
}

// Put stores a value fetched elsewhere (batch requests).
func (c *ttlMap[T]) Put(key string, v T) {
	c.mu.Lock()
	c.putLocked(key, v, time.Now())
	c.mu.Unlock()
}

// PutIfGen stores v only if no invalidation happened since gen was captured.
func (c *ttlMap[T]) PutIfGen(key string, gen uint64, v T) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.gen != gen {
		return false
	}
	c.putLocked(key, v, time.Now())
	return true
}

// Invalidate drops one key; keys with a "|" suffix scope (e.g. "gid|ws") are matched by prefix "gid|".
func (c *ttlMap[T]) Invalidate(key string) {
	c.mu.Lock()
	c.gen++
	if el, ok := c.m[key]; ok {
		c.order.Remove(el)
		delete(c.m, key)
	}
	prefix := key + "|"
	for k, el := range c.m {
		if strings.HasPrefix(k, prefix) {
			c.order.Remove(el)
			delete(c.m, k)
		}
	}
	c.mu.Unlock()
}

func (c *ttlMap[T]) InvalidateAll() {
	c.mu.Lock()
	c.gen++
	c.order.Init()
	c.m = make(map[string]*list.Element)
	c.mu.Unlock()
}

type imageEntry struct {
	key         string
	data        []byte
	contentType string
}

// imageCache is a byte-bounded LRU of proxied images.
type imageCache struct {
	mu       sync.Mutex
	maxBytes int
	cur      int
	order    *list.List
	items    map[string]*list.Element
}

func newImageCache(maxBytes int) *imageCache {
	return &imageCache{maxBytes: maxBytes, order: list.New(), items: make(map[string]*list.Element)}
}

func (c *imageCache) Get(key string) ([]byte, string, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	el, ok := c.items[key]
	if !ok {
		return nil, "", false
	}
	c.order.MoveToFront(el)
	e := el.Value.(*imageEntry)
	return e.data, e.contentType, true
}

func (c *imageCache) Put(key string, data []byte, ct string) {
	if len(data) == 0 || len(data) > c.maxBytes/2 {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if el, ok := c.items[key]; ok {
		c.cur -= len(el.Value.(*imageEntry).data)
		c.order.Remove(el)
		delete(c.items, key)
	}
	c.items[key] = c.order.PushFront(&imageEntry{key, data, ct})
	c.cur += len(data)
	for c.cur > c.maxBytes {
		back := c.order.Back()
		if back == nil {
			break
		}
		e := back.Value.(*imageEntry)
		c.cur -= len(e.data)
		delete(c.items, e.key)
		c.order.Remove(back)
	}
}

package localapi

import (
	"container/list"
	"context"
	"fmt"
	"strings"
	"sync"
	"time"
)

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
	val T
	at  time.Time
}

// ttlMap is a keyed TTL cache with singleflight. A generation counter keeps a fetch that was
// in flight during an invalidation from re-populating the cache with stale data.
type ttlMap[T any] struct {
	ttl time.Duration
	mu  sync.Mutex
	gen uint64
	m   map[string]ttlEntry[T]
	sf  singleflightGroup[T]
}

func newTTLMap[T any](ttl time.Duration) *ttlMap[T] {
	return &ttlMap[T]{ttl: ttl, m: make(map[string]ttlEntry[T])}
}

func (c *ttlMap[T]) Get(ctx context.Context, key string, fn func(context.Context) (T, error)) (T, error) {
	c.mu.Lock()
	if e, ok := c.m[key]; ok && time.Since(e.at) < c.ttl {
		c.mu.Unlock()
		return e.val, nil
	}
	c.mu.Unlock()
	return c.sf.Do(ctx, key, func(runCtx context.Context) (T, error) {
		c.mu.Lock()
		gen := c.gen
		c.mu.Unlock()
		v, err := fn(runCtx)
		if err == nil {
			c.mu.Lock()
			if c.gen == gen {
				c.m[key] = ttlEntry[T]{val: v, at: time.Now()}
			}
			c.mu.Unlock()
		}
		return v, err
	})
}

// Peek returns a fresh cached value without fetching.
func (c *ttlMap[T]) Peek(key string) (T, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if e, ok := c.m[key]; ok && time.Since(e.at) < c.ttl {
		return e.val, true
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
	c.m[key] = ttlEntry[T]{val: v, at: time.Now()}
	c.mu.Unlock()
}

// PutIfGen stores v only if no invalidation happened since gen was captured.
func (c *ttlMap[T]) PutIfGen(key string, gen uint64, v T) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.gen != gen {
		return false
	}
	c.m[key] = ttlEntry[T]{val: v, at: time.Now()}
	return true
}

// Invalidate drops one key; keys with a "|" suffix scope (e.g. "gid|ws") are matched by prefix "gid|".
func (c *ttlMap[T]) Invalidate(key string) {
	c.mu.Lock()
	c.gen++
	delete(c.m, key)
	for k := range c.m {
		if strings.HasPrefix(k, key+"|") {
			delete(c.m, k)
		}
	}
	c.mu.Unlock()
}

func (c *ttlMap[T]) InvalidateAll() {
	c.mu.Lock()
	c.gen++
	c.m = make(map[string]ttlEntry[T])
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

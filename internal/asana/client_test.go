package asana

import (
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"sync/atomic"
	"testing"
	"time"
)

func TestGetAllPagination(t *testing.T) {
	var calls int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(&calls, 1)
		if r.Header.Get("Authorization") != "Bearer tok" {
			t.Error("missing bearer")
		}
		if l := r.URL.Query().Get("limit"); l != "100" && l != "2" {
			t.Errorf("limit=%s", l)
		}
		if r.URL.Query().Get("offset") == "" {
			w.Write([]byte(`{"data":[{"gid":"1"},{"gid":"2"}],"next_page":{"offset":"abc"}}`))
			return
		}
		if r.URL.Query().Get("offset") != "abc" {
			t.Error("bad offset")
		}
		w.Write([]byte(`{"data":[{"gid":"3"}],"next_page":null}`))
	}))
	defer srv.Close()
	c := NewWithBase("tok", srv.URL)
	type it struct {
		GID string `json:"gid"`
	}
	got, err := GetAll[it](context.Background(), c, "/x", nil, 0)
	if err != nil || len(got) != 3 || got[2].GID != "3" || calls != 2 {
		t.Fatalf("%v %v calls=%d", got, err, calls)
	}
	got, err = GetAll[it](context.Background(), c, "/x", nil, 2)
	if err != nil || len(got) != 2 {
		t.Fatalf("cap: %v %v", got, err)
	}
}

func TestRetry429(t *testing.T) {
	var n int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if atomic.AddInt32(&n, 1) <= 2 {
			w.Header().Set("Retry-After", "0")
			w.WriteHeader(429)
			return
		}
		w.Write([]byte(`{"data":{"gid":"ok"}}`))
	}))
	defer srv.Close()
	c := NewWithBase("t", srv.URL)
	var out struct {
		GID string `json:"gid"`
	}
	if err := c.Get(context.Background(), "/x", nil, &out); err != nil || out.GID != "ok" || n != 3 {
		t.Fatalf("%v %v n=%d", out, err, n)
	}
	// a third 429 in a row surfaces as error
	atomic.StoreInt32(&n, -100)
	err := c.Get(context.Background(), "/x", nil, &out)
	var ae *Error
	if !errors.As(err, &ae) || ae.Status != 429 {
		t.Fatalf("want 429 error, got %v", err)
	}
}

func TestErrorMessageAndSync(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(412)
		w.Write([]byte(`{"errors":[{"message":"Sync token invalid"},{"message":"second"}],"sync":"s1"}`))
	}))
	defer srv.Close()
	_, err := NewWithBase("t", srv.URL).Do(context.Background(), "GET", "/events", nil, nil)
	var ae *Error
	if !errors.As(err, &ae) || ae.Status != 412 || ae.Message != "Sync token invalid" || ae.Sync != "s1" {
		t.Fatalf("%+v", err)
	}
}

func TestRetryAfterHTTPDateAndCap(t *testing.T) {
	// 과거 HTTP-date 는 대기 0
	past := time.Now().Add(-5 * time.Second).UTC().Format(http.TimeFormat)
	if d := retryAfterDelay(past); d != 0 {
		t.Fatalf("past HTTP-date want 0, got %v", d)
	}
	// 아주 먼 미래 HTTP-date 는 maxWait(60s) 로 상한
	far := time.Now().Add(5 * time.Minute).UTC().Format(http.TimeFormat)
	if d := retryAfterDelay(far); d != maxWait {
		t.Fatalf("far HTTP-date want %v, got %v", maxWait, d)
	}
	// 큰 초 값도 maxWait(60s) 로 상한
	if d := retryAfterDelay("999"); d != maxWait {
		t.Fatalf("large seconds want %v, got %v", maxWait, d)
	}
	// 1초는 지터 포함 [1s, 1.2s] 범위
	if d := retryAfterDelay("1"); d < time.Second || d > 1250*time.Millisecond {
		t.Fatalf("1s with jitter out of range: %v", d)
	}
	// 429 HTTP-date 실제 재시도 확인
	var calls int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if atomic.AddInt32(&calls, 1) == 1 {
			w.Header().Set("Retry-After", time.Now().Add(-time.Second).UTC().Format(http.TimeFormat))
			w.WriteHeader(http.StatusTooManyRequests)
			return
		}
		_, _ = w.Write([]byte(`{"data":{"gid":"ok"}}`))
	}))
	defer srv.Close()
	c := NewWithBase("tok", srv.URL)
	var out struct {
		GID string `json:"gid"`
	}
	if err := c.Get(context.Background(), "/x", nil, &out); err != nil || out.GID != "ok" || atomic.LoadInt32(&calls) != 2 {
		t.Fatalf("http-date retry: out=%+v err=%v calls=%d", out, err, calls)
	}
}

func TestTransientGetRetriesAndNonGetNoRetry(t *testing.T) {
	var getCalls int32
	var postCalls int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method == http.MethodGet {
			n := atomic.AddInt32(&getCalls, 1)
			if n == 1 {
				w.WriteHeader(http.StatusBadGateway)
				return
			}
			if n == 2 {
				w.WriteHeader(http.StatusServiceUnavailable)
				return
			}
			_, _ = w.Write([]byte(`{"data":{"gid":"recovered"}}`))
			return
		}
		atomic.AddInt32(&postCalls, 1)
		w.WriteHeader(http.StatusServiceUnavailable)
	}))
	defer srv.Close()

	c := NewWithBase("tok", srv.URL)
	c.retryBase = time.Millisecond
	var out struct {
		GID string `json:"gid"`
	}
	if err := c.Get(context.Background(), "/x", nil, &out); err != nil || out.GID != "recovered" || atomic.LoadInt32(&getCalls) != 3 {
		t.Fatalf("GET transient retry: out=%+v err=%v calls=%d", out, err, getCalls)
	}
	// 비멱등 POST 는 503 에서 재시도하지 않아야 한다.
	err := c.Post(context.Background(), "/x", nil, map[string]any{"a": 1}, nil)
	var ae *Error
	if !errors.As(err, &ae) || ae.Status != http.StatusServiceUnavailable || atomic.LoadInt32(&postCalls) != 1 {
		t.Fatalf("POST must not retry 503: err=%v calls=%d", err, postCalls)
	}
}

func TestCheckRedirectStripsAuthCrossHost(t *testing.T) {
	var leakedAuth atomic.Bool
	ext := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "" {
			leakedAuth.Store(true)
		}
		_, _ = w.Write([]byte(`{"data":{"gid":"ext"}}`))
	}))
	defer ext.Close()

	api := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer secret-tok" {
			t.Errorf("missing auth on origin")
		}
		http.Redirect(w, r, ext.URL+"/target", http.StatusFound)
	}))
	defer api.Close()

	c := NewWithBase("secret-tok", api.URL)
	var out struct {
		GID string `json:"gid"`
	}
	if err := c.Get(context.Background(), "/redir", nil, &out); err != nil || out.GID != "ext" {
		t.Fatalf("redirect request failed: out=%+v err=%v", out, err)
	}
	if leakedAuth.Load() {
		t.Fatal("Authorization header leaked across hosts on redirect")
	}
}

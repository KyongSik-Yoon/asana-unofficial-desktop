package asana

import (
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"sync/atomic"
	"testing"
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

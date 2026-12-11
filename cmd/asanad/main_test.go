package main

import (
	"bytes"
	"context"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/asana"
	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/localapi"
)

func TestVersion(t *testing.T) {
	if version != "v0.4.11" {
		t.Fatalf("version = %q, want v0.4.11", version)
	}
}

func TestRenderServiceUnit(t *testing.T) {
	u := renderServiceUnit("/home/user/.local/bin/asanad")
	for _, want := range []string{
		"Description=Asana Unofficial desktop daemon (asanad)",
		"After=network-online.target",
		"ExecStart=/home/user/.local/bin/asanad serve",
		"ExecReload=/bin/kill -HUP $MAINPID",
		"UMask=0077",
		"NoNewPrivileges=yes",
	} {
		if !strings.Contains(u, want) {
			t.Errorf("unit missing %q:\n%s", want, u)
		}
	}
}

func TestDoctorChecksTokenPermAndSocketHealth(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	t.Setenv("XDG_CONFIG_HOME", "")
	t.Setenv("ASANA_TOKEN", "")
	sock := filepath.Join(t.TempDir(), "d.sock")
	t.Setenv("ASANA_DESKTOP_SOCKET", sock)

	// 0644 권한 토큰 파일 생성 → WARN 출력 확인
	tokenPath := filepath.Join(home, ".config", "asana-desktop", "token")
	if err := os.MkdirAll(filepath.Dir(tokenPath), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(tokenPath, []byte("1/test-secret\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.Chmod(tokenPath, 0o644); err != nil {
		t.Fatal(err)
	}

	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/users/me" {
			_, _ = w.Write([]byte(`{"data":{"gid":"u1","name":"Tester","workspaces":[{"gid":"w1","name":"W"}]}}`))
			return
		}
		w.WriteHeader(404)
	}))
	defer up.Close()

	// 무토큰 데몬을 Unix 소켓으로 띄워 doctor 가 unauthenticated 를 감지하는지 확인
	srv := localapi.New(nil, "")
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { done <- srv.Serve(ctx, sock) }()
	for i := 0; i < 50; i++ {
		if _, err := os.Stat(sock); err == nil {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}

	var buf bytes.Buffer
	if err := runDoctor(&buf, up.URL); err != nil {
		t.Fatalf("runDoctor failed: %v\n%s", err, buf.String())
	}
	out := buf.String()
	if !strings.Contains(out, "WARN token file") || !strings.Contains(out, "0644") {
		t.Fatalf("expected token file permission warning, got:\n%s", out)
	}
	if !strings.Contains(out, "NOT authenticated") {
		t.Fatalf("expected unauthenticated daemon warning, got:\n%s", out)
	}
	if strings.Contains(out, "1/test-secret") {
		t.Fatalf("token leaked in doctor output:\n%s", out)
	}

	// 토큰 리로드 후 authenticated 확인
	srv.SetClient(asana.NewWithBase("1/test-secret", up.URL))
	buf.Reset()
	if err := runDoctor(&buf, up.URL); err != nil {
		t.Fatalf("runDoctor after reload failed: %v\n%s", err, buf.String())
	}
	if !strings.Contains(buf.String(), "daemon running, authenticated") {
		t.Fatalf("expected authenticated daemon ok, got:\n%s", buf.String())
	}

	cancel()
	<-done
}

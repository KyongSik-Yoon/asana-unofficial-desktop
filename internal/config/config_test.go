package config

import (
	"os"
	"path/filepath"
	"testing"
)

func setup(t *testing.T) string {
	h := t.TempDir()
	t.Setenv("HOME", h)
	t.Setenv("XDG_CONFIG_HOME", "")
	t.Setenv("ASANA_TOKEN", "")
	return h
}

func put(t *testing.T, p, s string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(p), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(p, []byte(s), 0o600); err != nil {
		t.Fatal(err)
	}
}

func TestTokenOrder(t *testing.T) {
	h := setup(t)
	if _, _, err := ResolveToken(); err != ErrNoToken {
		t.Fatalf("want ErrNoToken, got %v", err)
	}
	put(t, filepath.Join(h, ".claude", ".credentials.json"), `{"pluginSecrets":{
	  "a@inline":{"asanaToken":"1/aaa"},
	  "desk-asana@cc-desktop-mod":{"asanaToken":"2/pref"},
	  "bad":{"asanaToken":"nope"}}}`)
	if tok, _, err := ResolveToken(); err != nil || tok != "2/pref" {
		t.Fatalf("credentials: %q %v", tok, err)
	}
	put(t, filepath.Join(h, ".claude", ".credentials.json"), `{"pluginSecrets":{"z":{"asanaToken":"9/z"},"b":{"asanaToken":"3/b"},"x":{"asanaToken":"bad"}}}`)
	if tok, _, _ := ResolveToken(); tok != "3/b" {
		t.Fatalf("fallback: %q", tok)
	}
	put(t, filepath.Join(h, ".config", "asana-desktop", "token"), "  4/file\n")
	if tok, _, _ := ResolveToken(); tok != "4/file" {
		t.Fatalf("file: %q", tok)
	}
	t.Setenv("ASANA_TOKEN", "5/env")
	tok, src, _ := ResolveToken()
	if tok != "5/env" || src != "env ASANA_TOKEN" {
		t.Fatalf("env: %q %q", tok, src)
	}
}

func TestWorkspaceFileAndSocket(t *testing.T) {
	h := setup(t)
	if LoadFile().WorkspaceGID != "" {
		t.Fatal("expected empty")
	}
	put(t, filepath.Join(h, ".config", "asana-desktop", "config.json"), `{"workspace_gid":"42"}`)
	if LoadFile().WorkspaceGID != "42" {
		t.Fatal("workspace not loaded")
	}
	rd := t.TempDir()
	t.Setenv("XDG_RUNTIME_DIR", rd)
	if SocketPath() != filepath.Join(rd, "asana-desktop.sock") {
		t.Fatal(SocketPath())
	}
	t.Setenv("XDG_RUNTIME_DIR", "")
	if SocketPath() != filepath.Join(h, ".config", "asana-desktop", "daemon.sock") {
		t.Fatal(SocketPath())
	}
}

func TestTokenFilePermUnsafe(t *testing.T) {
	dir := t.TempDir()
	missing := filepath.Join(dir, "missing")
	if _, unsafe := TokenFilePermUnsafe(missing); unsafe {
		t.Fatal("missing file should not be reported unsafe")
	}
	safe := filepath.Join(dir, "token-safe")
	if err := os.WriteFile(safe, []byte("1/tok\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if perm, unsafe := TokenFilePermUnsafe(safe); unsafe || perm != 0o600 {
		t.Fatalf("0600 file: perm=%o unsafe=%v", perm, unsafe)
	}
	wide := filepath.Join(dir, "token-wide")
	if err := os.WriteFile(wide, []byte("1/tok\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.Chmod(wide, 0o644); err != nil {
		t.Fatal(err)
	}
	if perm, unsafe := TokenFilePermUnsafe(wide); !unsafe || perm != 0o644 {
		t.Fatalf("0644 file should be unsafe: perm=%o unsafe=%v", perm, unsafe)
	}
}

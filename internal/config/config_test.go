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

func TestSaveToken(t *testing.T) {
	setup(t)
	xdg := t.TempDir()
	t.Setenv("XDG_CONFIG_HOME", xdg)

	// 빈 토큰 또는 공백만 있는 토큰은 거부한다.
	for _, bad := range []string{"", "   ", "\n\t"} {
		if _, err := SaveToken(bad); err == nil {
			t.Fatalf("SaveToken(%q) should fail", bad)
		}
	}
	if _, err := os.Stat(TokenFilePath()); !os.IsNotExist(err) {
		t.Fatalf("token file must not be created on empty token: %v", err)
	}

	// 정상 저장: 0700 디렉터리, 0600 파일, ResolveToken 연동 확인.
	savedPath, err := SaveToken("  1/first-token  \n")
	if err != nil {
		t.Fatalf("SaveToken failed: %v", err)
	}
	if savedPath != TokenFilePath() {
		t.Fatalf("path mismatch: got %q want %q", savedPath, TokenFilePath())
	}
	dirInfo, err := os.Stat(Dir())
	if err != nil {
		t.Fatal(err)
	}
	if dirInfo.Mode().Perm() != 0o700 {
		t.Fatalf("dir perm = %04o, want 0700", dirInfo.Mode().Perm())
	}
	if perm, unsafe := TokenFilePermUnsafe(savedPath); unsafe || perm != 0o600 {
		t.Fatalf("token file perm = %04o unsafe=%v, want 0600", perm, unsafe)
	}
	raw, err := os.ReadFile(savedPath)
	if err != nil {
		t.Fatal(err)
	}
	if string(raw) != "1/first-token\n" {
		t.Fatalf("file content = %q", string(raw))
	}
	tok, src, err := ResolveToken()
	if err != nil || tok != "1/first-token" || src != "file "+savedPath {
		t.Fatalf("ResolveToken = (%q, %q, %v)", tok, src, err)
	}

	// 원자 덮어쓰기 및 임시 파일 미잔류 확인.
	if _, err := SaveToken("2/second-token"); err != nil {
		t.Fatalf("SaveToken overwrite failed: %v", err)
	}
	tok, _, err = ResolveToken()
	if err != nil || tok != "2/second-token" {
		t.Fatalf("ResolveToken after overwrite = (%q, %v)", tok, err)
	}
	entries, err := os.ReadDir(Dir())
	if err != nil {
		t.Fatal(err)
	}
	if len(entries) != 1 || entries[0].Name() != "token" {
		t.Fatalf("unexpected files left in config dir: %v", entries)
	}
}

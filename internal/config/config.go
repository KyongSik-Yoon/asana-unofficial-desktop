// Package config resolves XDG paths and the Asana token for asanad.
package config

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"regexp"
	"strings"
)

// File is the optional ~/.config/asana-desktop/config.json.
type File struct {
	WorkspaceGID string `json:"workspace_gid"`
}

var tokenRe = regexp.MustCompile(`^[0-9]+/`)

const preferredPluginKey = "desk-asana@cc-desktop-mod"

// ErrNoToken is returned when no token source yields a token.
var ErrNoToken = errors.New("asana token not found (set ASANA_TOKEN, ~/.config/asana-desktop/token, or Claude Code pluginSecrets)")

func home() string {
	h, err := os.UserHomeDir()
	if err != nil {
		return ""
	}
	return h
}

// Dir returns the asana-desktop config directory (XDG_CONFIG_HOME aware).
func Dir() string {
	if x := os.Getenv("XDG_CONFIG_HOME"); x != "" {
		return filepath.Join(x, "asana-desktop")
	}
	return filepath.Join(home(), ".config", "asana-desktop")
}

// SocketPath returns the daemon socket path per docs/IPC.md.
func SocketPath() string {
	if p := os.Getenv("ASANA_DESKTOP_SOCKET"); p != "" {
		return p
	}
	if rd := os.Getenv("XDG_RUNTIME_DIR"); rd != "" {
		if st, err := os.Stat(rd); err == nil && st.IsDir() {
			return filepath.Join(rd, "asana-desktop.sock")
		}
	}
	return filepath.Join(Dir(), "daemon.sock")
}

// LoadFile reads config.json; a missing or invalid file yields zero values.
func LoadFile() File {
	var f File
	data, err := os.ReadFile(filepath.Join(Dir(), "config.json"))
	if err != nil {
		return f
	}
	_ = json.Unmarshal(data, &f)
	return f
}

// TokenFilePath returns the default token file path (~/.config/asana-desktop/token).
func TokenFilePath() string {
	return filepath.Join(Dir(), "token")
}

// SaveToken은 토큰을 TokenFilePath()에 0600 권한(디렉터리 0700)으로 원자 저장한다.
// 오류 메시지에는 토큰 원문을 포함하지 않는다.
func SaveToken(token string) (string, error) {
	tok := strings.TrimSpace(token)
	if tok == "" {
		return "", errors.New("asana token is empty")
	}
	dir := Dir()
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return "", err
	}
	if err := os.Chmod(dir, 0o700); err != nil {
		return "", err
	}
	f, err := os.CreateTemp(dir, ".token-*")
	if err != nil {
		return "", err
	}
	tmp := f.Name()
	committed := false
	defer func() {
		if !committed {
			_ = f.Close()
			_ = os.Remove(tmp)
		}
	}()
	if err := f.Chmod(0o600); err != nil {
		return "", err
	}
	if _, err := f.WriteString(tok + "\n"); err != nil {
		return "", err
	}
	if err := f.Sync(); err != nil {
		return "", err
	}
	if err := f.Close(); err != nil {
		return "", err
	}
	target := filepath.Join(dir, "token")
	if err := os.Rename(tmp, target); err != nil {
		return "", err
	}
	committed = true
	return target, nil
}

// TokenFilePermUnsafe reports whether path exists and grants any group/other permissions (mode & 0077 != 0).
func TokenFilePermUnsafe(path string) (os.FileMode, bool) {
	st, err := os.Stat(path)
	if err != nil {
		return 0, false
	}
	perm := st.Mode().Perm()
	return perm, perm&0o077 != 0
}

// ResolveToken returns the token and a human-readable source label (never the token itself in the label).
func ResolveToken() (token, source string, err error) {
	if t := strings.TrimSpace(os.Getenv("ASANA_TOKEN")); t != "" {
		return t, "env ASANA_TOKEN", nil
	}
	tf := TokenFilePath()
	if data, rerr := os.ReadFile(tf); rerr == nil {
		if t := strings.TrimSpace(string(data)); t != "" {
			return t, "file " + tf, nil
		}
	}
	if t, ok := claudeCredentialsToken(filepath.Join(home(), ".claude", ".credentials.json")); ok {
		return t, "claude credentials pluginSecrets", nil
	}
	return "", "", ErrNoToken
}

func claudeCredentialsToken(path string) (string, bool) {
	data, err := os.ReadFile(path)
	if err != nil {
		return "", false
	}
	var cred struct {
		PluginSecrets map[string]struct {
			AsanaToken string `json:"asanaToken"`
		} `json:"pluginSecrets"`
	}
	if json.Unmarshal(data, &cred) != nil {
		return "", false
	}
	if e, ok := cred.PluginSecrets[preferredPluginKey]; ok && tokenRe.MatchString(e.AsanaToken) {
		return e.AsanaToken, true
	}
	// deterministic order for the fallback
	best := ""
	for k, e := range cred.PluginSecrets {
		if tokenRe.MatchString(e.AsanaToken) && (best == "" || k < best) {
			best = k
		}
	}
	if best == "" {
		return "", false
	}
	return cred.PluginSecrets[best].AsanaToken, true
}

// Command asanad is the Asana Unofficial desktop daemon: it serves docs/IPC.md on a Unix socket.
package main

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/asana"
	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/config"
	demoapi "github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/demo"
	"github.com/KyongSik-Yoon/asana-unofficial-desktop/internal/localapi"
)

// version can be overridden at build time via -ldflags "-X main.version=...".
var version = "v0.4.11"

const usage = `usage: asanad [serve | demo | doctor | version | service install | service uninstall]`

func main() {
	args := os.Args[1:]
	cmd := "serve"
	if len(args) > 0 {
		cmd = args[0]
	}
	var err error
	switch cmd {
	case "serve":
		err = serve()
	case "demo":
		err = demo()
	case "doctor":
		err = doctor()
	case "version", "-v", "--version":
		fmt.Println("asanad", version)
		return
	case "service":
		if len(args) < 2 {
			fmt.Fprintln(os.Stderr, usage)
			os.Exit(2)
		}
		switch args[1] {
		case "install":
			err = serviceInstall()
		case "uninstall":
			err = serviceUninstall()
		default:
			fmt.Fprintln(os.Stderr, usage)
			os.Exit(2)
		}
	case "-h", "--help", "help":
		fmt.Println(usage)
		return
	default:
		fmt.Fprintln(os.Stderr, usage)
		os.Exit(2)
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "asanad:", err)
		os.Exit(1)
	}
}

func serve() error {
	var ac *asana.Client
	token, src, err := config.ResolveToken()
	if err != nil {
		fmt.Fprintln(os.Stderr, "asanad: warning:", err, "- running unauthenticated")
	} else {
		fmt.Fprintln(os.Stderr, "asanad: token source:", src)
		ac = asana.New(token)
	}
	srv := localapi.New(ac, config.LoadFile().WorkspaceGID)
	sock := config.SocketPath()
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	// SIGHUP 수신 시 토큰을 다시 읽어 무토큰 기동 후에도 재시작 없이 복구할 수 있게 한다(유휴 폴링 0).
	sighup := make(chan os.Signal, 1)
	signal.Notify(sighup, syscall.SIGHUP)
	defer signal.Stop(sighup)
	go func() {
		for {
			select {
			case <-ctx.Done():
				return
			case <-sighup:
				tok, src, rerr := config.ResolveToken()
				if rerr != nil {
					fmt.Fprintln(os.Stderr, "asanad: SIGHUP token reload failed:", rerr)
					continue
				}
				srv.SetClient(asana.New(tok))
				fmt.Fprintln(os.Stderr, "asanad: reloaded token from", src)
			}
		}
	}()

	fmt.Fprintln(os.Stderr, "asanad: listening on", sock)
	return srv.Serve(ctx, sock)
}

// demo serves the IPC API backed by an in-memory fictional workspace (internal/demo) instead of
// Asana — no token, nothing sent anywhere. Run it with its own XDG_RUNTIME_DIR (scripts/demo.sh)
// so it does not take the real daemon's socket.
func demo() error {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		return err
	}
	go func() { _ = http.Serve(ln, demoapi.New()) }()
	ac := asana.NewWithBase("demo", "http://"+ln.Addr().String())
	srv := localapi.New(ac, "")
	srv.SetDemoMode(true)
	sock := config.SocketPath()
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	fmt.Fprintln(os.Stderr, "asanad: demo workspace (no Asana account), listening on", sock)
	return srv.Serve(ctx, sock)
}

type socketHealth struct {
	listening     bool
	ok            bool
	authenticated bool
	err           error
}

func probeSocketHealth(ctx context.Context, sock string) socketHealth {
	c, err := net.DialTimeout("unix", sock, time.Second)
	if err != nil {
		return socketHealth{listening: false}
	}
	_ = c.Close()
	hc := &http.Client{
		Timeout: 5 * time.Second,
		Transport: &http.Transport{
			DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
				return (&net.Dialer{Timeout: time.Second}).DialContext(ctx, "unix", sock)
			},
		},
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, "http://unix/health", nil)
	if err != nil {
		return socketHealth{listening: true, err: err}
	}
	resp, err := hc.Do(req)
	if err != nil {
		return socketHealth{listening: true, err: err}
	}
	defer resp.Body.Close()
	var body struct {
		OK            bool `json:"ok"`
		Authenticated bool `json:"authenticated"`
	}
	if err := json.NewDecoder(io.LimitReader(resp.Body, 4096)).Decode(&body); err != nil {
		return socketHealth{listening: true, err: err}
	}
	return socketHealth{listening: true, ok: body.OK, authenticated: body.Authenticated}
}

func doctor() error {
	return runDoctor(os.Stdout, asana.DefaultBase)
}

func runDoctor(w io.Writer, apiBase string) error {
	failed := false
	tokenFile := config.TokenFilePath()
	if perm, unsafe := config.TokenFilePermUnsafe(tokenFile); unsafe {
		fmt.Fprintf(w, "WARN token file %s has permissions %04o (recommend chmod 600)\n", tokenFile, perm)
	}
	token, src, err := config.ResolveToken()
	if err != nil {
		fmt.Fprintln(w, "FAIL token:", err)
		failed = true
	} else {
		fmt.Fprintln(w, "ok   token found via", src)
		ctx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
		defer cancel()
		var me struct {
			Name string `json:"name"`
		}
		if err := asana.NewWithBase(token, apiBase).Get(ctx, "/users/me", map[string][]string{"opt_fields": {"name"}}, &me); err != nil {
			fmt.Fprintln(w, "FAIL GET /users/me:", err)
			failed = true
		} else {
			fmt.Fprintln(w, "ok   GET /users/me as", me.Name)
		}
	}
	sock := config.SocketPath()
	hctx, hcancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer hcancel()
	sh := probeSocketHealth(hctx, sock)
	switch {
	case !sh.listening:
		fmt.Fprintln(w, "info socket", sock, "(no daemon listening)")
	case sh.err != nil:
		fmt.Fprintln(w, "WARN socket", sock, "(daemon listening, /health error:", sh.err, ")")
	case sh.ok && sh.authenticated:
		fmt.Fprintln(w, "ok   socket", sock, "(daemon running, authenticated)")
	case sh.ok && !sh.authenticated:
		fmt.Fprintln(w, "WARN socket", sock, "(daemon running, NOT authenticated — send SIGHUP or restart)")
	default:
		fmt.Fprintln(w, "WARN socket", sock, "(daemon unhealthy)")
	}
	if failed {
		return fmt.Errorf("doctor found problems")
	}
	return nil
}

func unitPath() (string, error) {
	base := os.Getenv("XDG_CONFIG_HOME")
	if base == "" {
		h, err := os.UserHomeDir()
		if err != nil {
			return "", err
		}
		base = filepath.Join(h, ".config")
	}
	return filepath.Join(base, "systemd", "user", "asanad.service"), nil
}

func systemctl(args ...string) error {
	out, err := exec.Command("systemctl", append([]string{"--user"}, args...)...).CombinedOutput()
	if err != nil {
		return fmt.Errorf("systemctl --user %s: %v: %s", strings.Join(args, " "), err, strings.TrimSpace(string(out)))
	}
	return nil
}

func renderServiceUnit(exe string) string {
	return fmt.Sprintf(`[Unit]
Description=Asana Unofficial desktop daemon (asanad)
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
ExecStart=%s serve
ExecReload=/bin/kill -HUP $MAINPID
Restart=on-failure
RestartSec=3
UMask=0077
NoNewPrivileges=yes

[Install]
WantedBy=default.target
`, exe)
}

func serviceInstall() error {
	exe, err := os.Executable()
	if err != nil {
		return err
	}
	if exe, err = filepath.EvalSymlinks(exe); err != nil {
		return err
	}
	if strings.ContainsAny(exe, " \t\n\"'\\%$") {
		return fmt.Errorf("executable path %q contains characters unsafe for a systemd unit", exe)
	}
	p, err := unitPath()
	if err != nil {
		return err
	}
	unit := renderServiceUnit(exe)
	if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
		return err
	}
	if err := os.WriteFile(p, []byte(unit), 0o644); err != nil {
		return err
	}
	fmt.Println("wrote", p)
	if err := systemctl("daemon-reload"); err != nil {
		return err
	}
	if err := systemctl("enable", "asanad.service"); err != nil {
		return err
	}
	if err := systemctl("restart", "asanad.service"); err != nil {
		return err
	}
	fmt.Println("asanad.service enabled and restarted")
	return nil
}

func serviceUninstall() error {
	p, err := unitPath()
	if err != nil {
		return err
	}
	_ = systemctl("disable", "--now", "asanad.service") // may not be installed
	if err := os.Remove(p); err != nil && !os.IsNotExist(err) {
		return err
	}
	_ = systemctl("daemon-reload")
	fmt.Println("removed", p)
	return nil
}

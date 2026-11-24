// Command asanad is the Asana desktop daemon: it serves docs/IPC.md on a Unix socket.
package main

import (
	"context"
	"fmt"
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

const usage = `usage: asanad [serve | demo | doctor | service install | service uninstall]`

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
	sock := config.SocketPath()
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	fmt.Fprintln(os.Stderr, "asanad: demo workspace (no Asana account), listening on", sock)
	return srv.Serve(ctx, sock)
}

func doctor() error {
	failed := false
	token, src, err := config.ResolveToken()
	if err != nil {
		fmt.Println("FAIL token:", err)
		failed = true
	} else {
		fmt.Println("ok   token found via", src)
		ctx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
		defer cancel()
		var me struct {
			Name string `json:"name"`
		}
		if err := asana.New(token).Get(ctx, "/users/me", map[string][]string{"opt_fields": {"name"}}, &me); err != nil {
			fmt.Println("FAIL GET /users/me:", err)
			failed = true
		} else {
			fmt.Println("ok   GET /users/me as", me.Name)
		}
	}
	sock := config.SocketPath()
	if c, err := net.DialTimeout("unix", sock, time.Second); err == nil {
		c.Close()
		fmt.Println("ok   socket", sock, "(daemon running)")
	} else {
		fmt.Println("info socket", sock, "(no daemon listening)")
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
	unit := fmt.Sprintf(`[Unit]
Description=Asana desktop daemon (asanad)

[Service]
Type=simple
ExecStart=%s serve
Restart=on-failure
RestartSec=3

[Install]
WantedBy=default.target
`, exe)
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
	if err := systemctl("enable", "--now", "asanad.service"); err != nil {
		return err
	}
	fmt.Println("asanad.service enabled and started")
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

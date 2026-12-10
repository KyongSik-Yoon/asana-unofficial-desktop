# asana-unofficial-desktop

[한국어 (Korean)](./README.ko.md)

A **native Linux desktop client for Asana** — Rust [`iced`](https://github.com/iced-rs/iced) UI plus a small Go daemon.
It looks and works like Asana on the web, so there is nothing new to learn, but it runs in a fraction of the memory
of a browser tab and does no work while it sits idle.

> **Unofficial.** This project is not made, sponsored or endorsed by Asana, Inc. Asana is a trademark of Asana, Inc.
> You sign in with your own Asana personal access token; no tokens, secrets or Asana app assets are bundled.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/screenshots/my-tasks-dark.webp" />
    <img alt="My tasks with the task pane open" src="./assets/screenshots/task-pane.webp" width="100%" />
  </picture>
</p>

<sub>All screenshots use the built-in demo workspace (`sh scripts/demo.sh`) — fictional people and projects.</sub>

## Why

- **Light.** About **85 MB** for the app and **23 MB** for the daemon, against roughly **1 GB** for Asana in a browser.
- **Quiet when idle.** No timers and no polling unless a window is open. The daemon caches and merges duplicate requests
  and always asks Asana for just the fields it shows.
- **Works like the web.** Same layout, the same `Tab` + key shortcuts, `Ctrl+Enter` to send, the same menus and pickers.
  It was built by clicking through the web app control by control and matching each one.
- **More views, not fewer.** List, Board, Timeline, Calendar and Dashboard all run in the app, alongside Home, Inbox and My tasks.
- **Rich text that you can see while you type.** Comments and descriptions keep bold, italic, code, headings, lists,
  links and @mentions. Formatting appears as you type and is saved back as Asana rich text.
- **A real desktop app.** Tabs that come back after a restart, a system tray icon with an unread count,
  desktop notifications, drag-and-drop attachments, CSV export and printing.
  Closing the window keeps the app in the tray so that notifications keep coming (quit with Ctrl+Q or the tray menu).
  Light and dark themes follow your system, and the interface is in English or Korean based on your locale.
- **Private by design.** Your token stays on your machine, and it is never written to logs. Images are fetched through a local
  proxy that never forwards your credentials.

## Screenshots

| Board | Timeline |
| :---: | :---: |
| ![Board](./assets/screenshots/board.webp) | ![Timeline](./assets/screenshots/timeline.webp) |

| Inbox | Home |
| :---: | :---: |
| ![Inbox](./assets/screenshots/inbox.webp) | ![Home](./assets/screenshots/home.webp) |

| Calendar | Dark theme |
| :---: | :---: |
| ![Calendar](./assets/screenshots/calendar.webp) | ![Dark theme](./assets/screenshots/my-tasks-dark.webp) |

Formatting shows up while you type, and is sent as Asana rich text:

![Live formatting in the comment box](./assets/screenshots/live-formatting.webp)

## Try it without an account

```bash
sh scripts/demo.sh
```

This builds the app if needed and opens it on a fictional workspace ("Acme Inc."). The data lives in memory, and nothing
is sent anywhere. You can complete tasks, edit them and leave comments; everything resets when you close the app.

## Install

Requirements: Go 1.22+, Rust 1.85+ (edition 2024), and Noto Color Emoji (comment reactions). IBM Plex Sans KR and JetBrains Mono are embedded in the binary (SIL OFL 1.1).
It is developed and tested on Arch Linux with Hyprland (Wayland).

```bash
./install.sh                  # installs asanad + asana-ui to ~/.local/bin, plus a launcher and icon
./install.sh --with-service   # also runs asanad as a systemd --user service
asanad doctor                 # checks the token, the API and the socket
```

Then start **Asana Unofficial** from your launcher, or run `asana-ui`. The app starts the daemon itself if it isn't running.
Daemon logs go to `journalctl --user -u asanad` when it runs as a service, and to `~/.local/state/asana-desktop/asanad.log` when the app started it (tokens are never logged).

### Sign in

Create a [personal access token](https://developers.asana.com/docs/personal-access-token) in Asana.
On first launch without a token, **Asana Unofficial** shows a sign-in screen where you can paste your token — it validates against Asana and saves it locally to `~/.config/asana-desktop/token` (`0600`).

You can also provide a token manually in **one** of these ways (checked in this order):

1. the `ASANA_TOKEN` environment variable
2. the file `~/.config/asana-desktop/token`
3. a Claude Code plugin secret (`pluginSecrets.*.asanaToken` in `~/.claude/.credentials.json`)

## How it works

```
asana-ui (Rust, iced)  ──HTTP over a Unix socket──▶  asanad (Go)  ──HTTPS──▶  Asana REST API
   all screens                                       cache · batching · events · image proxy
```

- **`asanad`** talks to the Asana API. It keeps short-lived caches and merges identical requests,
  and asks Asana for changes only while a window is open, sending them to the UI as server-sent events (SSE).
- **`asana-ui`** draws everything natively. It redraws only when something changes.
- The contract between them is in [docs/IPC.md](docs/IPC.md). How each control behaves compared with the web is in
  [docs/INTERACTION.md](docs/INTERACTION.md), and the side-by-side check against the web is in [docs/PARITY.md](docs/PARITY.md).

## What opens in the browser

A few Asana features have no public API, so their buttons open the web app instead:
project Messages, Knowledge, rules and automations, and making a private task public.
A few things the web app stores on Asana's servers — stars, inbox bookmarks and archive, and the order of projects in the sidebar —
are kept on this PC instead, and are marked "this PC" in the app.

## Development

```bash
go vet ./... && go test -race ./...         # daemon
cd ui && cargo test && cargo clippy         # UI
```

`scripts/verify/` has the scenario runners used to capture screens and compare them with the web app (see [AGENTS.md](AGENTS.md)).

## License

[MIT](LICENSE)

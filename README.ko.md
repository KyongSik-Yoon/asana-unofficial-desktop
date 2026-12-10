# asana-unofficial-desktop

[English](./README.md)

**Linux 용 네이티브 Asana 데스크톱 클라이언트**입니다. 화면은 Rust [`iced`](https://github.com/iced-rs/iced), 뒤에서 Asana 와 통신하는 것은 작은 Go 데몬이 맡습니다.
웹 Asana 와 같은 모양·같은 조작이라 새로 배울 것이 없고, 메모리는 브라우저 탭보다 훨씬 적게 쓰며, 창을 띄워 두기만 할 때는 아무 일도 하지 않습니다.

> **비공식 프로젝트입니다.** Asana, Inc. 가 만들거나 후원·보증하지 않으며 관계가 없습니다. Asana 는 Asana, Inc. 의 상표입니다.
> 본인의 Asana 개인 액세스 토큰으로 로그인하며, 토큰·비밀값·Asana 앱 에셋은 들어 있지 않습니다.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/screenshots/my-tasks-dark.webp" />
    <img alt="내 작업과 작업 패널" src="./assets/screenshots/task-pane.webp" width="100%" />
  </picture>
</p>

<sub>모든 스크린샷은 내장 데모 워크스페이스(`sh scripts/demo.sh`)로 찍었습니다 — 사람·프로젝트는 모두 가상입니다.</sub>

## 장점

- **가볍습니다.** 앱 약 **85 MB**, 데몬 **23 MB**. 브라우저에서 Asana 를 열면 **1 GB** 안팎입니다.
- **쉴 때는 조용합니다.** 창이 없으면 타이머도 폴링도 돌지 않습니다. 같은 요청은 데몬이 캐시하고 합치며,
  Asana 에는 화면에 쓰는 필드만 요청합니다.
- **웹과 똑같이 씁니다.** 같은 배치, 같은 `Tab` + 키 단축키, `Ctrl+Enter` 로 보내기, 같은 메뉴와 선택 창.
  웹 앱의 버튼을 하나씩 눌러 보며 맞춰 만들었습니다.
- **보기가 더 많습니다.** 목록·보드·타임라인·캘린더·대시보드를 앱 안에서 그립니다. 홈·수신함·내 작업도 물론 있습니다.
- **쓰는 동안 서식이 보입니다.** 댓글과 설명에서 굵게·기울임·코드·제목·목록·링크·@멘션이 입력하는 동안 서식대로 보이고,
  Asana 서식 있는 글로 저장됩니다.
- **진짜 데스크톱 앱입니다.** 다시 켜도 돌아오는 탭, 안 읽은 수가 보이는 트레이 아이콘, 데스크톱 알림,
  창을 닫아도 트레이에 남아 알림을 받습니다(끄기는 Ctrl+Q 또는 트레이 메뉴의 종료).
  파일 끌어 놓기 첨부, CSV 내보내기·인쇄. 라이트/다크는 시스템을 따라가고, 화면은 로캘에 따라 한국어·영어로 나옵니다.
- **개인 정보를 지킵니다.** 토큰은 이 PC 를 떠나지 않고 로그에도 남지 않습니다. 이미지는 인증 정보를 붙이지 않는
  로컬 프록시로 받아 옵니다.

## 스크린샷

| 보드 | 타임라인 |
| :---: | :---: |
| ![보드](./assets/screenshots/board.webp) | ![타임라인](./assets/screenshots/timeline.webp) |

| 수신함 | 홈 |
| :---: | :---: |
| ![수신함](./assets/screenshots/inbox.webp) | ![홈](./assets/screenshots/home.webp) |

| 캘린더 | 다크 테마 |
| :---: | :---: |
| ![캘린더](./assets/screenshots/calendar.webp) | ![다크 테마](./assets/screenshots/my-tasks-dark.webp) |

입력하는 동안 서식이 보이고, 보내면 Asana 서식 있는 글이 됩니다:

![댓글 칸의 입력 중 서식](./assets/screenshots/live-formatting.webp)

## 계정 없이 써 보기

```bash
sh scripts/demo.sh
```

필요하면 빌드한 뒤 가상의 워크스페이스("Acme Inc.")로 앱을 엽니다. 데이터는 메모리에만 있고 어디에도 보내지 않습니다.
작업 완료·편집·댓글을 해 볼 수 있고, 앱을 닫으면 처음으로 돌아갑니다.

## 설치

필요한 것: Go 1.22+, Rust 1.85+(edition 2024), Noto Color Emoji(댓글 반응). IBM Plex Sans KR 과 JetBrains Mono 는 바이너리에 내장되어 있습니다(SIL OFL 1.1).
Arch Linux + Hyprland(Wayland)에서 만들고 시험했습니다.

```bash
./install.sh                  # ~/.local/bin 에 asanad, asana-ui 와 런처·아이콘 설치
./install.sh --with-service   # asanad 를 systemd --user 서비스로도 실행
asanad doctor                 # 토큰·API·소켓 점검
```

런처에서 **Asana Unofficial** 을 열거나 `asana-ui` 를 실행합니다. 데몬이 없으면 앱이 직접 띄웁니다.
데몬 로그는 서비스로 돌 때 `journalctl --user -u asanad`, 앱이 직접 띄웠을 때 `~/.local/state/asana-desktop/asanad.log` 에 남습니다(토큰은 로그에 쓰지 않습니다).

### 로그인

Asana 에서 [개인 액세스 토큰](https://developers.asana.com/docs/personal-access-token)을 만듭니다.
토큰 없이 앱을 처음 실행하면 인앱 로그인 화면이 나타나며, 토큰을 붙여넣으면 유효성 확인 뒤 `~/.config/asana-desktop/token`(`0600`)에 안전하게 저장됩니다.

직접 설정하려면 다음 중 **하나**로 넣을 수도 있습니다(이 순서로 찾습니다).

1. 환경 변수 `ASANA_TOKEN`
2. 파일 `~/.config/asana-desktop/token`
3. Claude Code 플러그인 비밀값(`~/.claude/.credentials.json` 의 `pluginSecrets.*.asanaToken`)

## 구조

```
asana-ui (Rust, iced)  ──Unix 소켓 위 HTTP──▶  asanad (Go)  ──HTTPS──▶  Asana REST API
   모든 화면                                   캐시 · 묶음 요청 · 변경 감지 · 이미지 프록시
```

- **`asanad`** 가 Asana API 와 통신합니다. 짧은 캐시와 같은 요청 합치기를 하고,
  창이 열려 있을 때만 Asana 에 변경 사항을 물어 SSE(서버 전송 이벤트)로 앱에 알립니다.
- **`asana-ui`** 는 모든 화면을 직접 그리며, 바뀐 것이 있을 때만 다시 그립니다.
- 둘 사이의 약속은 [docs/IPC.md](docs/IPC.md), 조작별로 웹과 어떻게 같은지는 [docs/INTERACTION.md](docs/INTERACTION.md),
  웹과 나란히 놓고 대조한 결과는 [docs/PARITY.md](docs/PARITY.md)에 있습니다.

## 브라우저로 여는 것

공개 API 가 없는 몇 가지는 버튼을 누르면 웹 앱이 열립니다: 프로젝트 Messages, Knowledge, 규칙·자동화, 비공개 작업 공개 전환.
웹이 Asana 서버에 저장하는 것 중 몇 가지 — 즐겨찾기, 수신함 북마크·보관, 사이드바 프로젝트 순서 — 는 이 PC 에 저장하고 앱에 "이 PC" 로 표시합니다.

## 개발

```bash
go vet ./... && go test -race ./...         # 데몬
cd ui && cargo test && cargo clippy         # 앱
```

`scripts/verify/` 에 화면을 찍어 웹과 대조할 때 쓰는 시나리오 실행기가 있습니다([AGENTS.md](AGENTS.md) 참고).

## 라이선스

[MIT](LICENSE)

# asana-unofficial-desktop

> **비공식 프로젝트입니다.** Asana, Inc. 가 만들거나 후원·보증하지 않으며 관계가 없습니다.
> Asana 는 Asana, Inc. 의 상표입니다. Unofficial client — not affiliated with, sponsored or endorsed by Asana, Inc.

Linux 용 비공식 네이티브 Asana 클라이언트. 맥 Asana.app 과 같은 외형·사용성을 목표로 하되,
웹앱/Electron 대신 **Rust `iced` UI(`asana-ui`) + Go 데몬(`asanad`)** 으로 만든다
(스택은 [gemini-desktop-linux](https://github.com/KyongSik-Yoon/gemini-desktop-linux) 를 따름).

| | 메모리 (실측, 1920×1080·배율 1, My Tasks 43건·수신함 50건 로드 후) |
|---|---|
| asana-ui | RSS 84 MiB (PSS 39 MiB) |
| asanad | RSS 21 MiB |
| 브라우저의 Asana 웹 | ~1 GB |

## 설치

```bash
./install.sh            # ~/.local/bin 에 asanad, asana-ui + 런처·아이콘
./install.sh --with-service   # asanad 를 systemd --user 서비스로 상시 실행
asanad doctor           # 토큰·API·소켓 점검
```

요구: Go 1.27+, Rust 1.85+(edition 2024), Noto Sans CJK KR(한글), Liberation Sans.

## 인증

Asana 개인 액세스 토큰(PAT)을 다음 순서로 찾는다. 토큰 값은 로그에 남기지 않는다.

1. `ASANA_TOKEN` 환경변수
2. `~/.config/asana-desktop/token`
3. Claude Code 자격증명(`~/.claude/.credentials.json` 의 `pluginSecrets.*.asanaToken`)

## 구현 범위

- 데스크톱 탭 바(맥 앱 메뉴 단축키, 탭 세션 복원), 탑바(생성·검색·도움말·프로필), 사이드바
- 홈, 내 작업(목록·보드), 프로젝트(목록·보드), 수신함, 태스크 상세 패널(완료, 제목·설명 편집, 하위 작업, 댓글)
  - 쓰기(완료·편집·생성·댓글)는 실제 계정에서 데몬 경유로 검증함(docs/PARITY.md §6)
- 라이트/다크(시스템 테마 추종), 한국어/영어(로캘)
- 실시간 갱신: 창이 열려 있을 때만 데몬이 Events API·폴링으로 변경을 감지해 SSE 로 알린다. 닫혀 있으면 백그라운드 작업 0.

아직 만들지 않은 화면(포트폴리오, 목표, 타임라인, 캘린더 등 — API 는 있음)과 공개 API 가 없는 화면(보고·대시보드, 메시지,
수신함 보관함 등)은 브라우저로 연다. 화면별 상태는 [docs/PARITY.md](docs/PARITY.md).

## 구조

```
cmd/asanad, internal/{asana,config,localapi}   Go 데몬: REST 클라이언트, TTL 캐시, 이미지 프록시, SSE
ui/src                                          iced UI (theme.rs = 맥 앱 CSS 토큰)
docs/IPC.md                                     데몬 ↔ UI 계약
```

라이선스: MIT. Asana 는 Asana, Inc. 의 상표이며 이 프로젝트는 Asana 와 무관하다. Asana 의 아이콘·폰트·CSS 파일은 포함하지 않는다.

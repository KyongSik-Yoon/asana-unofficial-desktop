@AGENTS.md

## GitHub Actions 에서 실행될 때

- 러너(ubuntu-latest)에는 Hyprland·헤드리스 출력·Chrome CDP 가 없다. 화면 캡처와 웹 비교 검증은 하지 않고, PR 설명에 "로컬 시각 검증 필요"로 남긴다.
- `ASANA_TOKEN` 은 주어지지 않는다. 실제 계정에 쓰는 시나리오(`ASANA_UI_SCENARIO=write`, `watch`)는 돌리지 않는다. 동작 확인이 필요하면 `asanad demo`(internal/demo) 만 쓴다.
- 변경을 마치기 전에 반드시 돌린다:
  - `go vet ./... && go test -race -count=1 ./...`
  - `cd ui && cargo test && cargo clippy --all-targets -- -D warnings`
- IPC 를 바꾸면 docs/IPC.md 와 반대쪽 구현을 같은 PR 에서 함께 바꾼다.
- 커밋 메시지와 PR 설명은 한국어로 쓴다.

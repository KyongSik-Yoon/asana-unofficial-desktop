//! 개발용 화면 순회·시나리오. 일반 실행에는 영향이 없다.
//! - ASANA_UI_SHOT=<dir>: 정해진 화면을 차례로 띄워 캡처하고 종료(검수용)
//! - ASANA_UI_SCENARIO=write: 쓰기 시나리오(생성→열기→제목·설명 수정→댓글→완료)를 실제 계정에 실행
//! - ASANA_UI_SCENARIO=keys: 서식 단축키 확인용. 탭 2개·작업 패널·댓글 입력 상태를 만든 뒤 각 단계 사이에
//!   밖에서 실제 키를 보낸다(scripts/verify/keys.sh). 아무것도 서버에 쓰지 않는다.
//! - ASANA_UI_SCENARIO=toolbar: 목록 툴바(필터·정렬·그룹·옵션·작업 추가 ▾) 캡처. 보기 설정은 저장하지 않는다.
//!   마지막 두 단계는 실제 계정에 "[asana-desktop 테스트]" 마일스톤·승인 작업을 만든다(끝나면 deltest.mjs 로 지울 것).
//! - ASANA_UI_SCENARIO=menus: 섹션 머리글 ⋯ 메뉴·열 머리글 ▾ 메뉴·섹션 이름 바꾸기 입력 캡처(서버에 쓰지 않음).
//! - ASANA_UI_SCENARIO=pane ASANA_UI_WATCH_TASK=<gid>: 그 작업 패널, ⋯ 메뉴, 하위 작업 입력, 댓글 도구 줄·메뉴(첫 댓글은 화면에서만 고정) 캡처(서버에 쓰지 않음).
//! - ASANA_UI_SCENARIO=rich ASANA_UI_WATCH_TASK=<gid>: 서식 있는 설명 끝에 글을 덧붙여 저장(실제 계정에 쓴다 — 테스트 작업만).
//! - ASANA_UI_SCENARIO=proj ASANA_UI_PROJECT=<gid>: 프로젝트 목록·보드·열 메뉴·카드 hover·제목 메뉴 캡처(서버에 쓰지 않음).
//! - ASANA_UI_SCENARIO=live [ASANA_UI_LIVE_TEXT=<"\n" 로 줄 나눈 글>]: 첫 작업 댓글 칸에 표시 문법을 입력만 해 실시간 서식 캡처(보내지 않음).
//!   ASANA_UI_WATCH_TASK=<gid> 를 주면 그 작업을 열고 설명 편집기에도 같은 글을 넣어 찍은 뒤 지워 저장한다(실제 계정에 쓴다 — 테스트 작업만).
//! - ASANA_UI_SHOT_CMD=<cmd>: 캡처를 iced 대신 외부 명령으로(인자: 단계 이름). text_editor 내용까지 찍으려면 grim 사용

use std::path::PathBuf;

pub const VIEW_STEPS: &[&str] = &["my-tasks", "expand-subtasks", "due-picker", "search-empty", "search-typed", "task-pane", "rich-pane", "assignee-picker", "multi-select", "dup-dialog", "board", "home", "inbox", "project", "dark-my-tasks"];
pub const WATCH_STEPS: &[&str] = &["v0-open", "v1", "v2", "v3", "v4", "v5", "v6", "v7", "v8", "v9", "v10", "v11", "v12-end"];
pub const KEYS_STEPS: &[&str] = &["k0-open", "k1-typed", "k2-ctrl-alt-1", "k3-ctrl-shift-8", "k4-ctrl-b", "k5-ctrl-alt-0", "k6-ctrl-shift-c", "k7-ctrl-k"];
pub const TOOLBAR_STEPS: &[&str] = &["t0-my-tasks", "t1-filter-panel", "t2-sort-menu", "t3-sort-dir", "t4-group-field", "t5-grouped-due", "t6-sorted-likes", "t7-options", "t8-columns", "t9-add-menu", "t10-new-cols", "t11-add-section", "t12-milestone", "t13-approval"];
pub const MENUS_STEPS: &[&str] = &["m0-my-tasks", "m1-section-menu", "m2-column-menu", "m3-rename-section", "m4-liked-rows"];
pub const PANE_STEPS: &[&str] = &["p0-open", "p1-more-menu", "p2-subtask-input", "p3-followers", "p4-projects", "p5-file-picker", "p6-comment-tools", "p7-comment-menu"];
pub const INBOX_STEPS: &[&str] = &["i0-inbox", "i1-filter", "i2-compact"];
pub const RICH_STEPS: &[&str] = &["r0-open", "r1-edited", "r2-reload"];
pub const PROJ_STEPS: &[&str] = &["j0-list", "j1-board", "j2-column-menu", "j3-card-hover", "j4-header-menu", "j5-timeline"];
pub const SHELL_STEPS: &[&str] = &["s0-home", "s1-create", "s2-work-plus", "s3-profile", "s4-project-menu"];
pub const LIVE_STEPS: &[&str] = &["l0-open", "l1-typed", "l2-notes", "l3-notes-cleared"];
pub const VIEWS_STEPS: &[&str] = &["c0-my-tasks", "c1-calendar", "c2-dashboard"];
pub const WRITE_STEPS: &[&str] = &["w0-my-tasks", "w1-create", "w2-open", "w3-title", "w4-notes", "w5-comment", "w5b-drag", "w5c-fmt-toolbar", "w5c2-style-menu", "w5c3-more-menu", "w5d-fmt-send", "w6-complete", "w7-reload"];

pub fn dir() -> Option<PathBuf> {
    std::env::var("ASANA_UI_SHOT").ok().filter(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn steps() -> &'static [&'static str] {
    match std::env::var("ASANA_UI_SCENARIO").as_deref() {
        Ok("write") => WRITE_STEPS,
        Ok("watch") => WATCH_STEPS,
        Ok("keys") => KEYS_STEPS,
        Ok("live") => LIVE_STEPS,
        Ok("toolbar") => TOOLBAR_STEPS,
        Ok("menus") => MENUS_STEPS,
        Ok("pane") => PANE_STEPS,
        Ok("inbox") => INBOX_STEPS,
        Ok("rich") => RICH_STEPS,
        Ok("proj") => PROJ_STEPS,
        Ok("shell") => SHELL_STEPS,
        Ok("views") => VIEWS_STEPS,
        _ => VIEW_STEPS,
    }
}

pub fn external_cmd() -> Option<String> {
    std::env::var("ASANA_UI_SHOT_CMD").ok().filter(|s| !s.is_empty())
}

pub fn save(dir: &std::path::Path, step: usize, shot: &iced::window::Screenshot) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let name = format!("{:02}-{}_{}x{}.rgba", step, steps()[step], shot.size.width, shot.size.height);
    std::fs::write(dir.join(name), &shot.rgba[..])
}

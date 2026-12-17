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
//! - ASANA_UI_SCENARIO=quit ASANA_UI_WATCH_TASK=<gid>: 그 작업 제목 끝에 " (끄기 전 수정)" 을 붙이고 저장되기 전에 끈다(`Message::Quit`).
//!   끄기 전에 저장이 나가는지 확인용 — 끝난 뒤 데몬에서 그 제목을 읽어 본다(쓴다 — 데모·테스트 작업만). `q2-not-reached` 캡처가 생기면 꺼지지 않은 것.
//! - ASANA_UI_SCENARIO=hide ASANA_UI_WATCH_TASK=<gid>: 제목 끝에 " (숨기 전 수정)" 을 붙이고 창을 닫는다(트레이가 떠 있는 것으로 친다) → 창 없이 남는다 →
//!   트레이 "창 열기"로 다시 연다, 를 세 번 되풀이하고 끈다(쓴다 — 데모·테스트 작업만). 창이 없는 단계는 캡처가 없다.
//!   다시 여는 창은 지금 보고 있는 작업 공간에 뜨므로 사용자 화면이 아닌 곳에서 돌린다: `sh scripts/verify/nested.sh <명령>`.
//! - ASANA_UI_SCENARIO=proj ASANA_UI_PROJECT=<gid>: 프로젝트 목록·보드·열 메뉴·카드 hover·제목 메뉴 캡처(서버에 쓰지 않음).
//! - ASANA_UI_SCENARIO=narrow ASANA_UI_PROJECT=<gid> ASANA_UI_WATCH_TASK=<gid>: 작업 패널을 넓혀 가며 좁아진 목록의 머리글·탭·툴바 캡처(서버에 쓰지 않음).
//! - ASANA_UI_SCENARIO=live [ASANA_UI_LIVE_TEXT=<"\n" 로 줄 나눈 글>]: 첫 작업 댓글 칸에 표시 문법을 입력만 해 실시간 서식 캡처(보내지 않음).
//!   ASANA_UI_WATCH_TASK=<gid> 를 주면 그 작업을 열고 설명 편집기에도 같은 글을 넣어 찍은 뒤 지워 저장한다(실제 계정에 쓴다 — 테스트 작업만).
//! - ASANA_UI_SHOT_CMD=<cmd>: 캡처를 iced 대신 외부 명령으로(인자: 단계 이름, 환경: ASANA_UI_PID=이 프로세스). text_editor 내용까지 찍으려면 grim 사용
//! - ASANA_UI_THEME=dark|light: 캡처 실행에서 테마를 고정(시스템 테마와 무관하게 두 테마를 모두 찍을 때)

use std::path::PathBuf;

pub const VIEW_STEPS: &[&str] = &["my-tasks", "expand-subtasks", "due-picker", "search-empty", "search-typed", "task-pane", "rich-pane", "assignee-picker", "multi-select", "dup-dialog", "board", "home", "inbox", "project", "dark-my-tasks"];
pub const WATCH_STEPS: &[&str] = &["v0-open", "v1", "v2", "v3", "v4", "v5", "v6", "v7", "v8", "v9", "v10", "v11", "v12-end"];
pub const KEYS_STEPS: &[&str] = &["k0-open", "k1-typed", "k2-ctrl-alt-1", "k3-ctrl-shift-8", "k4-ctrl-b", "k5-ctrl-alt-0", "k6-ctrl-shift-c", "k7-ctrl-k"];
pub const TOOLBAR_STEPS: &[&str] = &["t0-my-tasks", "t1-filter-panel", "t2-sort-menu", "t3-sort-dir", "t4-group-field", "t5-grouped-due", "t6-sorted-likes", "t7-options", "t8-columns", "t9-add-menu", "t10-new-cols", "t11-add-section", "t12-milestone", "t13-approval"];
pub const MENUS_STEPS: &[&str] = &["m0-my-tasks", "m1-section-menu", "m2-column-menu", "m3-rename-section", "m4-liked-rows"];
pub const PANE_STEPS: &[&str] = &["p0-open", "p1-more-menu", "p2-subtask-input", "p3-followers", "p4-projects", "p5-file-picker", "p6-comment-tools", "p7-comment-menu"];
pub const QUIT_STEPS: &[&str] = &["p0-open", "q1-edit-quit", "q2-not-reached"];
/// 트레이로 숨기: 제목을 고치고 창을 닫는다(숨기 전에 저장) → 창 없이 살아 있다 → 다시 연다 → 다시 닫고 연다 → 끈다.
/// `ASANA_UI_SCENARIO=hide ASANA_UI_WATCH_TASK=<gid>`. 트레이는 띄우지 않고 떠 있는 것으로 친다(`tray_online`).
pub const HIDE_STEPS: &[&str] = &["p0-open", "h1-edit-close", "h2-hidden", "h3-reopen", "h4-close", "h5-reopen", "h6-close", "h7-reopen"];
pub const INBOX_STEPS: &[&str] = &["i0-inbox", "i1-filter", "i2-compact"];
pub const RICH_STEPS: &[&str] = &["r0-open", "r1-edited", "r2-reload"];
pub const PROJ_STEPS: &[&str] = &["j0-list", "j1-board", "j2-column-menu", "j3-card-hover", "j4-header-menu", "j5-timeline"];
/// 이름 끝의 숫자 = 목록에 남길 폭
pub const NARROW_STEPS: &[&str] = &["n0-open", "n1-project-900", "n2-project-700", "n3-project-560", "n4-project-440", "n5-project-320", "n6-project-320-tabs", "n7-my-tasks-560", "n8-my-tasks-320"];
pub const SHELL_STEPS: &[&str] = &["s0-home", "s1-create", "s2-work-plus", "s3-profile", "s4-project-menu"];
pub const LIVE_STEPS: &[&str] = &["l0-open", "l1-typed", "l2-notes", "l3-notes-cleared"];
pub const VIEWS_STEPS: &[&str] = &["c0-my-tasks", "c1-calendar", "c1b-calendar-pane", "c1c-calendar-month-pane", "c1d-calendar-month", "c2-dashboard"];
pub const HOVER_STEPS: &[&str] = &["h0-row-section", "p0-open", "p6-comment-tools"];
pub const AUDIT_STEPS: &[&str] = &["a0-home", "a1-inbox", "a1b-inbox-2", "a1c-inbox-3", "a2-pane", "a3-pane-mid", "a4-pane-end", "a5-threads-open", "a6-deps-picker", "a7-deps-blocking", "a8-fields-collapsed", "a8b-field-search", "a9-pane-sub", "a10-subtask-hover", "a11-subtask-input", "a12-project-pane"];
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
        Ok("quit") => QUIT_STEPS,
        Ok("hide") => HIDE_STEPS,
        Ok("inbox") => INBOX_STEPS,
        Ok("rich") => RICH_STEPS,
        Ok("proj") => PROJ_STEPS,
        Ok("narrow") => NARROW_STEPS,
        Ok("shell") => SHELL_STEPS,
        Ok("views") => VIEWS_STEPS,
        Ok("hover") => HOVER_STEPS,
        Ok("audit") => AUDIT_STEPS,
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

/// 화면 순회·시나리오 한 단계 실행(`main.rs` 에서 분리).
pub fn run_step(app: &mut crate::App, i: usize) -> iced::Task<crate::Message> {
    use crate::{Fmt, ListMode, Message, Page, PickKind, SecPos, ShellMenu, inbox, pane, picker, theme, viewopts};
    use iced::Task;
    use std::time::Duration;

    if i >= steps().len() {
        return iced::exit();
    }
    let setup = match steps()[i] {
        "w0-my-tasks" => app.navigate(Page::MyTasks),
        "i0-inbox" => app.navigate(Page::Inbox),
        "i1-filter" => app.update(Message::InboxMenu(Some(inbox::Menu::Filter))),
        "i2-compact" => {
            let _ = app.update(Message::InboxMenu(None));
            app.update(Message::InboxDensity(true))
        }
        "j0-list" => match std::env::var("ASANA_UI_PROJECT") {
            Ok(g) => app.navigate(Page::Project { gid: g, name: String::new() }),
            Err(_) => Task::none(),
        },
        "j1-board" => app.update(Message::SetMode(ListMode::Board)),
        "j2-column-menu" => match app.current_list().and_then(|l| l.sections.get(1)).map(|s| s.gid.clone()) {
            Some(g) => {
                let _ = app.update(Message::SectionHover(Some(g.clone())));
                app.update(Message::SectionMenu(Some(g)))
            }
            None => Task::none(),
        },
        "j3-card-hover" => {
            app.section_menu = None;
            app.section_hover = None;
            match app.current_list().and_then(|l| l.tasks.first()).map(|t| t.gid.clone()) {
                Some(g) => app.update(Message::Hover(Some(g))),
                None => Task::none(),
            }
        }
        "j4-header-menu" => app.update(Message::HeaderMenu(true)),
        "j5-timeline" => {
            app.header_menu = None;
            app.update(Message::SetMode(ListMode::Timeline))
        }
        // audit: 실데이터 눈 검사(서버에 쓰지 않음). ASANA_UI_WATCH_TASK=댓글·스레드 작업, ASANA_UI_AUDIT_TASK2=하위 작업 있는 작업
        "a0-home" => app.navigate(Page::Home),
        "a1-inbox" => app.navigate(Page::Inbox),
        "a1b-inbox-2" => iced::widget::operation::scroll_by(crate::pages::INBOX_SCROLL_ID, iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 850.0 }),
        "a1c-inbox-3" => iced::widget::operation::scroll_by(crate::pages::INBOX_SCROLL_ID, iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 850.0 }),
        "a2-pane" => {
            let nav = app.navigate(Page::MyTasks);
            match std::env::var("ASANA_UI_WATCH_TASK") {
                Ok(g) => Task::batch([nav, app.update(Message::OpenTask(g))]),
                Err(_) => nav,
            }
        }
        "a3-pane-mid" => iced::widget::operation::snap_to(pane::PANE_SCROLL_ID, iced::widget::scrollable::RelativeOffset { x: 0.0, y: 0.5 }),
        "a4-pane-end" => iced::widget::operation::snap_to_end(pane::PANE_SCROLL_ID),
        "a5-threads-open" => {
            if let Some(g) = app.tab().pane.clone()
                && let Some(d) = app.details.get(&g)
            {
                app.comments_expanded.insert(g.clone());
                let keys: Vec<String> = d.stories.iter().filter(|s| s.kind == "comment").map(|s| s.comment_gid.clone().unwrap_or_else(|| s.gid.clone())).collect();
                app.expanded_threads.extend(keys);
            }
            iced::widget::operation::snap_to_end(pane::PANE_SCROLL_ID)
        }
        "a6-deps-picker" => Task::batch([iced::widget::operation::snap_to(pane::PANE_SCROLL_ID, iced::widget::scrollable::RelativeOffset::START), app.update(Message::OpenPanePicker(PickKind::Deps))]),
        "a7-deps-blocking" => app.update(Message::OpenPanePicker(PickKind::Dependents)),
        "a8-fields-collapsed" => {
            app.pane_picker = None;
            app.update(Message::TogglePaneProjFields)
        }
        "a8b-field-search" => {
            let _ = app.update(Message::TogglePaneProjFields);
            let _ = app.update(Message::PaneFieldSearch(Some(String::new())));
            app.update(Message::PaneFieldSearch(Some("JK".into())))
        }
        "a9-pane-sub" => {
            app.pane_field_query = None;
            match std::env::var("ASANA_UI_AUDIT_TASK2") {
                Ok(g) => app.update(Message::OpenTask(g)),
                Err(_) => Task::none(),
            }
        }
        "a10-subtask-hover" => {
            let first = app.tab().pane.clone().and_then(|g| app.details.get(&g)).and_then(|d| d.subtasks.first()).map(|x| x.gid.clone());
            app.hovered = first;
            iced::widget::operation::snap_to_end(pane::PANE_SCROLL_ID)
        }
        "a11-subtask-input" => {
            app.hovered = None;
            Task::batch([app.update(Message::StartSubtask), iced::widget::operation::snap_to_end(pane::PANE_SCROLL_ID)])
        }
        // 프로젝트 화면에서 연 같은 작업: 공개 범위 띠가 없어야 한다
        "a12-project-pane" => {
            app.subtask_input = None;
            match (std::env::var("ASANA_UI_PROJECT"), std::env::var("ASANA_UI_WATCH_TASK")) {
                (Ok(p), Ok(g)) => Task::batch([app.navigate(Page::Project { gid: p, name: String::new() }), app.update(Message::OpenTask(g))]),
                _ => Task::none(),
            }
        }
        "n0-open" => match std::env::var("ASANA_UI_PROJECT") {
            Ok(g) => app.navigate(Page::Project { gid: g, name: String::new() }),
            Err(_) => Task::none(),
        },
        "n6-project-320-tabs" => app.update(Message::ViewMenu(Some(viewopts::Menu::MoreTabs))),
        s if s.starts_with("n") && s.rsplit('-').next().is_some_and(|w| w.parse::<f32>().is_ok()) => {
            let list_w: f32 = s.rsplit('-').next().and_then(|w| w.parse().ok()).unwrap_or(crate::shell::LIST_MIN);
            let nav = if s.contains("my-tasks") && app.tab().page != Page::MyTasks { app.navigate(Page::MyTasks) } else { Task::none() };
            let open = match std::env::var("ASANA_UI_WATCH_TASK") {
                Ok(g) => app.update(Message::OpenTask(g)),
                Err(_) => Task::none(),
            };
            app.local.pane_w = Some(app.width - crate::shell::panel_w(app) - 2.0 - list_w);
            Task::batch([nav, open])
        }
        "c0-my-tasks" => app.navigate(Page::MyTasks),
        "c1-calendar" => app.update(Message::SetMode(ListMode::Calendar)),
        // 상세 패널을 열어 달력 칸이 좁아진 상태(알약 제목이 칸 폭을 따라 줄어야 한다)
        "c1b-calendar-pane" => match app.my_tasks.as_ref().and_then(|l| l.tasks.first()).map(|t| t.gid.clone()) {
            Some(g) => app.update(Message::OpenTask(g)),
            None => Task::none(),
        },
        "c1c-calendar-month-pane" => app.update(Message::CalToggleWeek(false)),
        "c1d-calendar-month" => app.update(Message::ClosePane),
        "c2-dashboard" => {
            let week = app.update(Message::CalToggleWeek(true));
            Task::batch([week, app.update(Message::SetMode(ListMode::Dashboard))])
        }
        "s0-home" => app.navigate(Page::MyTasks),
        "s1-create" => app.update(Message::ShellMenu(Some(ShellMenu::Create))),
        "s2-work-plus" => app.update(Message::ShellMenu(Some(ShellMenu::WorkPlus))),
        "s3-profile" => app.update(Message::ShellMenu(Some(ShellMenu::Profile))),
        "s4-project-menu" => match app.sidebar.projects.first().map(|p| p.gid.clone()) {
            Some(g) => app.update(Message::ShellProject(g, false)),
            None => Task::none(),
        },
        "t0-my-tasks" => app.navigate(Page::MyTasks),
        "t1-filter-panel" => app.update(Message::ViewMenu(Some(viewopts::Menu::Filter))),
        "t2-sort-menu" => app.update(Message::ViewMenu(Some(viewopts::Menu::Sort))),
        "t3-sort-dir" => {
            let _ = app.update(Message::ViewSet(viewopts::Change::Sort(Some(viewopts::SortKey::DueDate))));
            app.update(Message::ViewMenu(Some(viewopts::Menu::SortDir)))
        }
        "t4-group-field" => {
            let _ = app.update(Message::ViewSet(viewopts::Change::Sort(None)));
            app.update(Message::ViewMenu(Some(viewopts::Menu::GroupField)))
        }
        "t5-grouped-due" => {
            let _ = app.update(Message::ViewSet(viewopts::Change::Group(viewopts::GroupKey::DueDate)));
            app.update(Message::ViewMenu(None))
        }
        "t6-sorted-likes" => {
            let _ = app.update(Message::ViewSet(viewopts::Change::Group(viewopts::GroupKey::Sections)));
            app.update(Message::ViewSet(viewopts::Change::Sort(Some(viewopts::SortKey::Likes))))
        }
        "t7-options" => {
            let _ = app.update(Message::ViewSet(viewopts::Change::Sort(None)));
            app.update(Message::ViewMenu(Some(viewopts::Menu::Options)))
        }
        "t8-columns" => app.update(Message::ViewMenu(Some(viewopts::Menu::OptionsColumns))),
        "t9-add-menu" => app.update(Message::ViewMenu(Some(viewopts::Menu::AddTask))),
        "t10-new-cols" => {
            let _ = app.update(Message::ViewMenu(None));
            let _ = app.update(Message::ViewSet(viewopts::Change::ToggleCol(viewopts::ColId::CreatedBy, true)));
            app.update(Message::ViewSet(viewopts::Change::ToggleCol(viewopts::ColId::CreatedOn, true)))
        }
        "t11-add-section" => app.update(Message::StartAddSection(SecPos::Top)),
        "t12-milestone" => {
            let _ = app.update(Message::SectionCancel);
            let open = app.update(Message::CreateKind(Some("milestone")));
            let _ = app.update(Message::AddEdited("[asana-desktop 테스트] 마일스톤".into()));
            Task::batch([open, app.update(Message::AddSubmit)])
        }
        "t13-approval" => {
            let _ = app.update(Message::AddCancel);
            let open = app.update(Message::CreateKind(Some("approval")));
            let _ = app.update(Message::AddEdited("[asana-desktop 테스트] 승인".into()));
            Task::batch([open, app.update(Message::AddSubmit)])
        }
        "m0-my-tasks" => app.navigate(Page::MyTasks),
        "m1-section-menu" => match app.my_tasks.as_ref().and_then(|l| l.sections.first()).map(|s| s.gid.clone()) {
            Some(g) => {
                let _ = app.update(Message::SectionHover(Some(g.clone())));
                app.update(Message::SectionMenu(Some(g)))
            }
            None => Task::none(),
        },
        "m2-column-menu" => {
            app.section_menu = None;
            app.section_hover = None;
            let _ = app.update(Message::HeaderHover(Some(Some(viewopts::ColId::Due))));
            app.update(Message::ViewMenu(Some(viewopts::Menu::Column(Some(viewopts::ColId::Due)))))
        }
        "m3-rename-section" => {
            let _ = app.update(Message::ViewMenu(None));
            let _ = app.update(Message::HeaderHover(None));
            match app.my_tasks.as_ref().and_then(|l| l.sections.first()).map(|s| s.gid.clone()) {
                Some(g) => app.update(Message::StartRenameSection(g)),
                None => Task::none(),
            }
        }
        "m4-liked-rows" => app.update(Message::SectionCancel),
        "k0-open" => {
            let new = app.update(Message::NewTab);
            let nav = app.navigate(Page::MyTasks);
            let open = match app.my_tasks.as_ref().and_then(|l| l.tasks.first()).map(|t| t.gid.clone()) {
                Some(g) => app.update(Message::OpenTask(g)),
                None => Task::none(),
            };
            Task::batch([new, nav, open])
        }
        "l0-open" => match std::env::var("ASANA_UI_WATCH_TASK").ok().or_else(|| app.my_tasks.as_ref().and_then(|l| l.tasks.first()).map(|t| t.gid.clone())) {
            Some(g) => app.update(Message::OpenTask(g)),
            None => Task::none(),
        },
        "l1-typed" => {
            use iced::widget::text_editor::{Action, Edit};
            let text = std::env::var("ASANA_UI_LIVE_TEXT").map(|t| t.replace("\\n", "\n")).unwrap_or_else(|_| "# 제목 줄\n**굵게** 와 *italic* 과 `code` 와 ~~취소~~\n> 인용 [링크](https://asana.com)\n- 목록 항목".into());
            for ch in text.chars() {
                let e = if ch == '\n' { Edit::Enter } else { Edit::Insert(ch) };
                let _ = app.update(Message::CommentAction(Action::Edit(e)));
            }
            app.update(Message::FocusComment)
        }
        "l2-notes" if std::env::var("ASANA_UI_WATCH_TASK").is_ok() => {
            use iced::widget::text_editor::{Action, Edit, Motion};
            let text = std::env::var("ASANA_UI_LIVE_TEXT").map(|t| t.replace("\\n", "\n")).unwrap_or_else(|_| "# 제목 줄\n**굵게** 와 *italic* 과 `code` 와 ~~취소~~\n> 인용 [링크](https://asana.com)\n- 목록 항목".into());
            let _ = app.update(Message::NotesAction(Action::Move(Motion::DocumentEnd)));
            for ch in text.chars() {
                let e = if ch == '\n' { Edit::Enter } else { Edit::Insert(ch) };
                let _ = app.update(Message::NotesAction(Action::Edit(e)));
            }
            Task::none()
        }
        "l3-notes-cleared" if std::env::var("ASANA_UI_WATCH_TASK").is_ok() => {
            use iced::widget::text_editor::{Action, Edit};
            let _ = app.update(Message::NotesAction(Action::SelectAll));
            let _ = app.update(Message::NotesAction(Action::Edit(Edit::Backspace)));
            app.update(Message::FlushDraft)
        }
        "k1-typed" => {
            use iced::widget::text_editor::{Action, Edit};
            for ch in "단축키 시험".chars() {
                let _ = app.update(Message::CommentAction(Action::Edit(Edit::Insert(ch))));
            }
            app.update(Message::FocusComment)
        }
        "p1-more-menu" => app.update(Message::PaneMenu(true)),
        "p2-subtask-input" => {
            app.pane_menu = false;
            app.update(Message::StartSubtask)
        }
        "p3-followers" => {
            app.subtask_input = None;
            app.update(Message::OpenPanePicker(PickKind::Followers))
        }
        "p4-projects" => app.update(Message::OpenPanePicker(PickKind::Projects)),
        "p5-file-picker" => {
            app.pane_picker = None;
            app.update(Message::AttachFiles)
        }
        "h0-row-section" => {
            app.hovered = Some("t1".into());
            app.row_section_menu = Some("t1".into());
            Task::none()
        }
        "p6-comment-tools" => {
            app.row_section_menu = None;
            app.pane_picker = None;
            let Some(g) = app.tab().pane.clone() else { return Task::none() };
            let Some(d) = app.details.get_mut(&g) else { return Task::none() };
            let comments: Vec<usize> = d.stories.iter().enumerate().filter(|(_, s)| s.kind == "comment").map(|(i, _)| i).collect();
            if let Some(&idx) = comments.first() {
                d.stories[idx].is_pinned = true;
            }
            app.story_hover = comments.last().map(|&idx| d.stories[idx].gid.clone());
            iced::widget::operation::snap_to_end(pane::PANE_SCROLL_ID)
        }
        "p7-comment-menu" => {
            app.story_menu = app.story_hover.clone();
            iced::widget::operation::snap_to_end(pane::PANE_SCROLL_ID)
        }
        "r1-edited" => {
            use iced::widget::text_editor::{Action, Edit, Motion};
            let _ = app.update(Message::NotesAction(Action::Move(Motion::DocumentEnd)));
            let _ = app.update(Message::NotesAction(Action::Edit(Edit::Enter)));
            for ch in "앱에서 덧붙인 **굵은** 줄".chars() {
                let _ = app.update(Message::NotesAction(Action::Edit(Edit::Insert(ch))));
            }
            app.update(Message::FlushDraft)
        }
        "r2-reload" => match app.tab().pane.clone() {
            Some(g) => {
                app.details.remove(&g);
                app.draft = None;
                app.load_task(g)
            }
            None => Task::none(),
        },
        "v0-open" | "p0-open" | "r0-open" => match std::env::var("ASANA_UI_WATCH_TASK") {
            Ok(g) => app.update(Message::OpenTask(g)),
            Err(_) => Task::none(),
        },
        "w1-create" => {
            let open = app.update(Message::Create);
            let _ = app.update(Message::AddEdited("[asana-desktop 테스트] UI 에서 작성".into()));
            Task::batch([open, app.update(Message::AddSubmit)])
        }
        "w2-open" => {
            app.adding = None;
            match app.last_created.clone() {
                Some(g) => app.update(Message::OpenTask(g)),
                None => Task::none(),
            }
        }
        "h1-edit-close" => {
            use iced::widget::text_editor::{Action, Edit, Motion};
            app.tray_online = true;
            let _ = app.update(Message::TitleAction(Action::Move(Motion::DocumentEnd)));
            for ch in " (숨기 전 수정)".chars() {
                let _ = app.update(Message::TitleAction(Action::Edit(Edit::Insert(ch))));
            }
            app.update(Message::CloseWindow)
        }
        "h4-close" | "h6-close" => app.update(Message::CloseWindow),
        "h3-reopen" | "h5-reopen" | "h7-reopen" => app.update(Message::Tray(crate::tray::Event::Open)),
        "q1-edit-quit" => {
            use iced::widget::text_editor::{Action, Edit, Motion};
            let _ = app.update(Message::TitleAction(Action::Move(Motion::DocumentEnd)));
            for ch in " (끄기 전 수정)".chars() {
                let _ = app.update(Message::TitleAction(Action::Edit(Edit::Insert(ch))));
            }
            app.update(Message::Quit)
        }
        "w3-title" => {
            use iced::widget::text_editor::{Action, Edit, Motion};
            let _ = app.update(Message::TitleAction(Action::Move(Motion::DocumentEnd)));
            for ch in " (수정됨)".chars() {
                let _ = app.update(Message::TitleAction(Action::Edit(Edit::Insert(ch))));
            }
            app.update(Message::FlushDraft)
        }
        "w4-notes" => {
            use iced::widget::text_editor::{Action, Edit};
            for ch in "설명을 앱에서 작성했습니다.".chars() {
                let _ = app.update(Message::NotesAction(Action::Edit(Edit::Insert(ch))));
            }
            let _ = app.update(Message::NotesAction(Action::Edit(Edit::Enter)));
            for ch in "둘째 줄 & <특수문자>".chars() {
                let _ = app.update(Message::NotesAction(Action::Edit(Edit::Insert(ch))));
            }
            app.update(Message::FlushDraft)
        }
        "w5-comment" => {
            use iced::widget::text_editor::{Action, Edit};
            for ch in "앱에서 단 댓글입니다 👍".chars() {
                let _ = app.update(Message::CommentAction(Action::Edit(Edit::Insert(ch))));
            }
            let _ = app.update(Message::CommentAction(Action::Edit(Edit::Enter)));
            for ch in "둘째 줄".chars() {
                let _ = app.update(Message::CommentAction(Action::Edit(Edit::Insert(ch))));
            }
            app.update(Message::CommentSubmit)
        }
        "w5b-drag" => {
            let order = app.visible_order();
            match app.last_created.clone() {
                Some(g) => match order.iter().position(|x| *x == g).and_then(|idx| order.get(idx + 2)).cloned() {
                    Some(target) => {
                        let _ = app.update(Message::DragStart(g));
                        let _ = app.update(Message::Hover(Some(target)));
                        app.update(Message::DragEnd)
                    }
                    None => Task::none(),
                },
                None => Task::none(),
            }
        }
        "w5c-fmt-toolbar" => {
            use iced::widget::text_editor::{Action, Edit, Motion};
            for ch in "서식 ".chars() {
                let _ = app.update(Message::CommentAction(Action::Edit(Edit::Insert(ch))));
            }
            let _ = app.update(Message::CommentFormat(Fmt::Bold));
            for ch in "굵게".chars() {
                let _ = app.update(Message::CommentAction(Action::Edit(Edit::Insert(ch))));
            }
            let _ = app.update(Message::CommentAction(Action::Move(Motion::DocumentEnd)));
            for ch in " 와 ".chars() {
                let _ = app.update(Message::CommentAction(Action::Edit(Edit::Insert(ch))));
            }
            let _ = app.update(Message::CommentFormat(Fmt::Code));
            for ch in "x=1".chars() {
                let _ = app.update(Message::CommentAction(Action::Edit(Edit::Insert(ch))));
            }
            Task::none()
        }
        "w5c2-style-menu" => app.update(Message::FmtMenu(Some(0))),
        "w5c3-more-menu" => app.update(Message::FmtMenu(Some(1))),
        "w5d-fmt-send" => {
            app.fmt_menu = None;
            app.update(Message::CommentSubmit)
        }
        "w6-complete" => match app.tab().pane.clone() {
            Some(g) => app.update(Message::ToggleComplete(g, true)),
            None => Task::none(),
        },
        "w7-reload" => {
            let pane = app.tab().pane.clone();
            app.details.clear();
            Task::batch([app.load_page(), pane.map(|g| app.load_task(g)).unwrap_or(Task::none())])
        }
        "my-tasks" => app.navigate(Page::MyTasks),
        "create-input" => app.update(Message::Create),
        "expand-subtasks" => match app.my_tasks.as_ref().and_then(|l| l.tasks.iter().find(|t| t.num_subtasks > 0)).map(|t| t.gid.clone()) {
            Some(g) => app.update(Message::ToggleSubtasks(g)),
            None => Task::none(),
        },
        "due-picker" => match app.my_tasks.as_ref().and_then(|l| l.tasks.first()).map(|t| t.gid.clone()) {
            Some(g) => app.update(Message::OpenDuePicker(g, picker::Anchor::Row)),
            None => Task::none(),
        },
        "search-empty" => {
            app.due_picker = None;
            app.update(Message::OpenSearch)
        }
        "search-typed" => app.update(Message::SearchEdited("design".into())),
        "rich-pane" => match app.my_tasks.as_ref().and_then(|l| l.tasks.iter().find(|t| t.name.contains("통합 시험")).or(l.tasks.get(3))).map(|t| t.gid.clone()) {
            Some(g) => app.update(Message::OpenTask(g)),
            None => Task::none(),
        },
        "assignee-picker" => match app.tab().pane.clone() {
            Some(g) => app.update(Message::OpenAssigneePicker(g)),
            None => Task::none(),
        },
        "multi-select" => {
            app.assignee_picker = None;
            let _ = app.update(Message::ClosePane);
            app.multi = app.my_tasks.as_ref().map(|l| l.tasks.iter().take(3).map(|t| t.gid.clone()).collect()).unwrap_or_default();
            Task::none()
        }
        "dup-dialog" => match app.multi.get(1).cloned() {
            Some(g) => {
                app.multi.clear();
                app.update(Message::CtxDuplicate(g))
            }
            None => Task::none(),
        },
        "board" if app.assignee_picker.is_some() || app.dup.is_some() => {
            app.assignee_picker = None;
            app.dup = None;
            let close = app.update(Message::ClosePane);
            app.tab_mut().mode = ListMode::Board;
            close
        }
        "task-pane" if app.due_picker.is_some() || app.search_open => {
            app.due_picker = None;
            app.search_open = false;
            match app.my_tasks.as_ref().and_then(|l| l.tasks.iter().find(|t| !t.projects.is_empty()).or(l.tasks.first())) {
                Some(t) => {
                    let g = t.gid.clone();
                    app.update(Message::OpenTask(g))
                }
                None => Task::none(),
            }
        }
        "task-pane" => match app.my_tasks.as_ref().and_then(|l| l.tasks.iter().find(|t| !t.projects.is_empty()).or(l.tasks.first())) {
            Some(t) => {
                let g = t.gid.clone();
                app.update(Message::OpenTask(g))
            }
            None => Task::none(),
        },
        "board" => {
            let close = app.update(Message::ClosePane);
            app.tab_mut().mode = ListMode::Board;
            close
        }
        "home" => {
            app.tab_mut().mode = ListMode::List;
            app.navigate(Page::Home)
        }
        "inbox" => app.navigate(Page::Inbox),
        "project" => match app.sidebar.favorites.first().or(app.sidebar.projects.first()).cloned() {
            Some(p) => app.navigate(Page::Project { gid: p.gid, name: p.name }),
            None => Task::none(),
        },
        "dark-my-tasks" => {
            app.pal = theme::Palette::DARK;
            app.navigate(Page::MyTasks)
        }
        _ => Task::none(),
    };
    Task::batch([setup, Task::perform(tokio::time::sleep(Duration::from_millis(3500)), move |_| Message::ShotTake(i))])
}

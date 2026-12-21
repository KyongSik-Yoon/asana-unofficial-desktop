//! 헤드리스 상호작용 테스트: 실제 위젯에 클릭·타이핑을 흘려 웹 Asana 와 같은 조작 결과인지 확인한다.
//! 규칙 출처: docs/INTERACTION.md, docs/SHORTCUTS.md

use crate::ipc::{Me, Ref, TaskDetail, TaskList, TaskRow};
use crate::{App, Conn, Leave, Message, Page, list, pane, shell};
use iced::keyboard::{self, Key, key::Named};
use iced_test::simulator::Simulator;

fn row(gid: &str, name: &str) -> TaskRow {
    TaskRow { gid: gid.into(), name: name.into(), section_gid: Some("s1".into()), ..Default::default() }
}

fn fixture() -> App {
    let (mut app, _) = App::new();
    app.conn = Conn::Ready;
    app.me = Some(Me { gid: "me".into(), name: "Sam".into(), workspace: Ref { gid: "ws".into(), name: "Acme".into() }, ..Default::default() });
    app.my_tasks = Some(TaskList {
        gid: "list".into(),
        sections: vec![Ref { gid: "s1".into(), name: "Recently assigned".into() }],
        tasks: vec![row("t1", "Write spec"), row("t2", "Review PR"), row("t3", "Ship it")],
        ..Default::default()
    });
    app
}

fn sim(app: &App) -> Simulator<'_, Message> {
    Simulator::with_size(iced::Settings::default(), (1600.0, 1000.0), shell::view(app))
}

fn apply(app: &mut App, msgs: Vec<Message>) {
    for m in msgs {
        let _ = app.update(m);
    }
}

fn ctrl_enter() -> iced::Event {
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(Named::Enter),
        modified_key: Key::Named(Named::Enter),
        physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::CTRL,
        text: None,
        repeat: false,
    })
}

#[test]
fn name_click_starts_inline_rename_not_pane() {
    let app = fixture();
    let mut ui = sim(&app);
    ui.click("Write spec").expect("task name visible");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.iter().any(|m| matches!(m, Message::StartRename(g) if g == "t1")), "got {msgs:?}");
    assert!(!msgs.iter().any(|m| matches!(m, Message::OpenTask(_))), "name click must not open the pane: {msgs:?}");
}

#[test]
fn rename_enter_saves_and_opens_new_row_below() {
    let mut app = fixture();
    let _ = app.update(Message::StartRename("t1".into()));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(list::RENAME_ID)).expect("rename input");
        ui.typewrite(" v2");
        ui.tap_key(Key::Named(Named::Enter));
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::RenameSubmit)), "Enter must submit: {msgs:?}");
    apply(&mut app, msgs);
    assert_eq!(app.find_row("t1").unwrap().name, "Write spec v2");
    assert_eq!(app.adding_after.as_deref(), Some("t1"), "web: new empty row right below");
    let mut ui = sim(&app);
    assert!(ui.find(app.s.write_task_name).is_ok(), "placeholder of the new row");
}

#[test]
fn row_click_outside_name_opens_pane() {
    let app = fixture();
    let mut ui = sim(&app);
    // 공개 범위 칸(행 버튼 안의 일반 텍스트)을 누른다
    ui.click(app.s.only_me).expect("visibility cell");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.iter().any(|m| matches!(m, Message::RowClick(_))), "got {msgs:?}");
}

fn key(app: &mut App, k: Key, mods: keyboard::Modifiers) {
    let _ = app.update(Message::Key(k, mods, false));
}

#[test]
fn arrows_move_selection_and_ctrl_enter_completes() {
    let mut app = fixture();
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    assert_eq!(app.tab().selected.as_deref(), Some("t1"));
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    assert_eq!(app.tab().selected.as_deref(), Some("t2"));
    key(&mut app, Key::Named(Named::ArrowUp), keyboard::Modifiers::empty());
    assert_eq!(app.tab().selected.as_deref(), Some("t1"));
    key(&mut app, Key::Named(Named::Enter), keyboard::Modifiers::CTRL);
    assert!(app.find_row("t1").unwrap().completed, "Ctrl+Enter completes the selected task");
}

#[test]
fn enter_on_selected_row_opens_new_row_below() {
    let mut app = fixture();
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    key(&mut app, Key::Named(Named::Enter), keyboard::Modifiers::empty());
    assert_eq!(app.adding_after.as_deref(), Some("t1"));
}

#[test]
fn tab_chords_navigate() {
    let mut app = fixture();
    let _ = app.update(Message::Navigate(Page::Home));
    let _ = app.update(Message::TabKey(true));
    key(&mut app, Key::Character("z".into()), keyboard::Modifiers::empty());
    assert_eq!(app.tab().page, Page::MyTasks, "Tab+Z jumps to My tasks");
    key(&mut app, Key::Character("i".into()), keyboard::Modifiers::empty());
    assert_eq!(app.tab().page, Page::Inbox, "Tab+I jumps to Inbox");
    let _ = app.update(Message::TabKey(false));
    key(&mut app, Key::Character("z".into()), keyboard::Modifiers::empty());
    assert_eq!(app.tab().page, Page::Inbox, "plain Z without Tab does nothing");
}

#[test]
fn escape_cancels_rename_then_closes_pane() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t2".into()));
    let _ = app.update(Message::StartRename("t1".into()));
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.renaming.is_none());
    assert!(app.tab().pane.is_some());
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.tab().pane.is_none());
}

#[test]
fn comment_enter_is_newline_ctrl_enter_sends() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let detail = TaskDetail { row: row("t1", "Write spec"), ..Default::default() };
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(detail)));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::COMMENT_ID)).expect("comment editor");
        ui.typewrite("first");
        ui.tap_key(Key::Named(Named::Enter));
        ui.typewrite("second");
        ui.into_messages().collect()
    };
    assert!(!msgs.iter().any(|m| matches!(m, Message::CommentSubmit)), "plain Enter must not send: {msgs:?}");
    apply(&mut app, msgs);
    assert_eq!(app.draft.as_ref().unwrap().comment.text().trim_end(), "first\nsecond");
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::COMMENT_ID)).expect("comment editor");
        ui.simulate([ctrl_enter()]);
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::CommentSubmit)), "Ctrl+Enter sends: {msgs:?}");
}

#[test]
fn due_cell_click_opens_picker_and_day_click_sets_due() {
    let mut app = fixture();
    let due = crate::dates::today() + chrono::Duration::days(30);
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[0].due_on = Some(due.format("%Y-%m-%d").to_string());
    }
    let (label, _) = crate::dates::due_label(&due.format("%Y-%m-%d").to_string(), app.s, app.lang, crate::dates::today());
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(label.as_str()).expect("due label");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDuePicker(g, crate::picker::Anchor::Row) if g == "t1")), "{msgs:?}");
    apply(&mut app, msgs);
    // 달을 고정하고 날짜를 누른다
    app.due_picker.as_mut().unwrap().month = chrono::NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        assert!(ui.find("November 2026").is_ok(), "month title");
        ui.click("25").expect("day 25");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::SetDue(g, Some(d)) if g == "t1" && d == "2026-11-25")), "{msgs:?}");
    apply(&mut app, msgs);
    assert!(app.due_picker.is_none());
    assert_eq!(app.find_row("t1").unwrap().due_on.as_deref(), Some("2026-11-25"));
}

#[test]
fn picker_clear_and_outside_click() {
    let mut app = fixture();
    let _ = app.update(Message::OpenDuePicker("t2".into(), crate::picker::Anchor::Row));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Clear").expect("clear");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::SetDue(g, None) if g == "t2")), "{msgs:?}");
    let _ = app.update(Message::OpenDuePicker("t2".into(), crate::picker::Anchor::Row));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Ship it").expect("outside");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::CloseDuePicker)), "{msgs:?}");
    assert!(!msgs.iter().any(|m| matches!(m, Message::StartRename(_))), "outside click must be swallowed: {msgs:?}");
}

#[test]
fn tab_d_opens_picker_and_escape_closes() {
    let mut app = fixture();
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    let _ = app.update(Message::TabKey(true));
    key(&mut app, Key::Character("d".into()), keyboard::Modifiers::empty());
    let _ = app.update(Message::TabKey(false));
    assert_eq!(app.due_picker.as_ref().map(|p| p.gid.as_str()), Some("t1"));
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.due_picker.is_none());
}

#[test]
fn search_opens_from_topbar_and_picks_results() {
    let mut app = fixture();
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Search Acme").expect("topbar search");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenSearch)), "{msgs:?}");
    apply(&mut app, msgs);
    app.search = "spec".into();
    app.search_results = Some(crate::ipc::Typeahead {
        tasks: vec![crate::ipc::TypeaheadTask { gid: "t1".into(), name: "Write spec".into(), ..Default::default() }],
        projects: vec![crate::ipc::ProjectRef { gid: "p1".into(), name: "Spec project".into(), ..Default::default() }],
        ..Default::default()
    });
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Show more tasks").expect("show more");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::SearchSubmit)), "{msgs:?}");
    // 검색어가 비면 Recents(일반 텍스트). 목록에 없는 작업을 골라 패널이 열리는지 본다
    app.search.clear();
    app.search_results = Some(crate::ipc::Typeahead {
        tasks: vec![crate::ipc::TypeaheadTask { gid: "t9".into(), name: "Draft plan".into(), ..Default::default() }],
        ..Default::default()
    });
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Draft plan").expect("recent task");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::SearchPickTask(g) if g == "t9")), "{msgs:?}");
    apply(&mut app, msgs);
    assert!(!app.search_open);
    assert_eq!(app.tab().pane.as_deref(), Some("t9"));
}

#[test]
fn search_escape_closes() {
    let mut app = fixture();
    let _ = app.update(Message::OpenSearch);
    assert!(app.search_open);
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(!app.search_open);
}

#[test]
fn search_page_and_created_by_me_and_fallback() {
    let mut app = fixture();
    // 1. Enter(SearchSubmit) 로 인앱 검색 페이지 이동
    app.search_open = true;
    app.search = "pricing".into();
    let _ = app.update(Message::SearchSubmit);
    assert!(!app.search_open);
    assert_eq!(
        app.tab().page,
        Page::Search { title: "Search: pricing".into(), query: "pricing".into(), created_by_me: false }
    );

    // 검색 결과 로드 후 목록 표시 및 행 클릭 시 태스크 패널 열림
    let item = row("t_s1", "Review pricing page design");
    let _ = app.update(Message::SearchPageLoaded("pricing".into(), false, Ok(vec![item])));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Review pricing page design").is_ok());
        assert!(ui.find("1 result").is_ok());
    }
    let _ = app.update(Message::RowClick("t_s1".into()));
    assert_eq!(app.tab().pane.as_deref(), Some("t_s1"));

    // 2. "Tasks I've created" 칩 클릭 → Page::Search { created_by_me: true }
    app.search_open = true;
    app.search.clear();
    app.search_results = Some(crate::ipc::Typeahead::default());
    let msgs = clicks(&app, "Tasks I've created");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Search { created_by_me: true, .. }))));
    apply(&mut app, msgs);
    assert!(!app.search_open);
    assert!(matches!(&app.tab().page, Page::Search { query, created_by_me: true, .. } if query.is_empty()));

    // 3. 402 응답 시 자동 브라우저 폴백 안내 토스트 및 오류 상태 설정
    let _ = app.update(Message::SearchPageLoaded(String::new(), true, Err("upgrade needed (402)".into())));
    assert!(app.toast.as_deref().is_some_and(|t| t.contains("paid plan")));
    assert!(app.search_page_error.is_some());
    assert!(crate::search::web_url("pricing", false).ends_with("?q=pricing"));
    assert!(crate::search::web_url("", true).ends_with("?created_by.any=me"));
}

fn open_with_assignee(app: &mut App) {
    let _ = app.update(Message::OpenTask("t1".into()));
    let mut detail = TaskDetail { row: row("t1", "Write spec"), ..Default::default() };
    detail.row.assignee = Some(crate::ipc::UserRef { gid: "me".into(), name: "Sam".into(), photo: None });
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(detail)));
}

#[test]
fn assignee_click_opens_picker_and_pick_assigns() {
    let mut app = fixture();
    open_with_assignee(&mut app);
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Sam").expect("assignee name");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenAssigneePicker(g) if g == "t1")), "{msgs:?}");
    apply(&mut app, msgs);
    app.assignee_picker.as_mut().unwrap().results = Some(vec![crate::ipc::TypeaheadUser { gid: "u2".into(), name: "david".into(), email: Some("david@example.com".into()), photo: None }]);
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        assert!(ui.find("Suggested people").is_ok());
        ui.click("david").expect("user row");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::PickAssignee(g, Some(u)) if g == "t1" && u.gid == "u2")), "{msgs:?}");
    apply(&mut app, msgs);
    assert!(app.assignee_picker.is_none());
    assert_eq!(app.details["t1"].row.assignee.as_ref().map(|u| u.name.as_str()), Some("david"));
}

#[test]
fn tab_a_opens_assignee_picker() {
    let mut app = fixture();
    open_with_assignee(&mut app);
    let _ = app.update(Message::TabKey(true));
    key(&mut app, Key::Character("a".into()), keyboard::Modifiers::empty());
    let _ = app.update(Message::TabKey(false));
    assert_eq!(app.assignee_picker.as_ref().map(|p| p.gid.as_str()), Some("t1"));
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.assignee_picker.is_none());
    assert!(app.tab().pane.is_some(), "first Esc closes only the picker");
}

fn order(app: &App) -> Vec<String> {
    app.my_tasks.as_ref().unwrap().tasks.iter().map(|t| t.gid.clone()).collect()
}

#[test]
fn ctrl_arrows_reorder_within_section() {
    let mut app = fixture();
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty()); // t2 선택
    key(&mut app, Key::Named(Named::ArrowUp), keyboard::Modifiers::CTRL);
    assert_eq!(order(&app), vec!["t2", "t1", "t3"]);
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::CTRL);
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::CTRL);
    assert_eq!(order(&app), vec!["t1", "t3", "t2"]);
}

#[test]
fn tab_number_moves_to_section() {
    let mut app = fixture();
    app.my_tasks.as_mut().unwrap().sections.push(Ref { gid: "s2".into(), name: "Do today".into() });
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty()); // t1
    let _ = app.update(Message::TabKey(true));
    key(&mut app, Key::Character("2".into()), keyboard::Modifiers::empty());
    let _ = app.update(Message::TabKey(false));
    assert_eq!(app.find_row("t1").unwrap().section_gid.as_deref(), Some("s2"));
    // Ctrl+Shift+↑ 로 첫 섹션 맨 위로 되돌림
    key(&mut app, Key::Named(Named::ArrowUp), keyboard::Modifiers::CTRL | keyboard::Modifiers::SHIFT);
    assert_eq!(app.find_row("t1").unwrap().section_gid.as_deref(), Some("s1"));
    assert_eq!(order(&app)[0], "t1");
}

#[test]
fn expand_subtasks_shows_rows_and_add_subtask() {
    let mut app = fixture();
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[1].num_subtasks = 1;
    }
    let mut d = TaskDetail { row: row("t2", "Review PR"), ..Default::default() };
    d.subtasks = vec![TaskRow { gid: "c1".into(), name: "Check tests".into(), ..Default::default() }];
    app.details.insert("t2".into(), d);
    let _ = app.update(Message::ToggleSubtasks("t2".into()));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        assert!(ui.find(app.s.add_subtask).is_ok());
        ui.click("Check tests").expect("subtask row");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenTask(g) if g == "c1")), "{msgs:?}");
    let _ = app.update(Message::ToggleSubtasks("t2".into()));
    let mut ui = sim(&app);
    assert!(ui.find("Check tests").is_err(), "collapsed again");
}

#[test]
fn ctrl_click_multi_select_and_bulk_actions() {
    let mut app = fixture();
    // 창 폭을 시뮬레이터(1600)와 맞추고 패널을 최소 폭으로 둔다: 패널이 열려도 공개 범위 칸이 화면 안에 있다
    // (자리가 모자라면 그 칸은 가로 스크롤 밖으로 나간다 — narrow_list_keeps_name_column_and_scrolls_sideways).
    app.width = 1600.0;
    app.local.pane_w = Some(shell::PANE_MIN);
    let _ = app.update(Message::RowClick("t1".into())); // 일반 클릭: 패널 열림
    assert_eq!(app.tab().pane.as_deref(), Some("t1"));
    app.mods = keyboard::Modifiers::CTRL;
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(app.s.only_me).ok(); // 첫 행 공개 범위 칸(행 버튼)
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::RowClick(_))), "row click message: {msgs:?}");
    let _ = app.update(Message::RowClick("t3".into()));
    assert_eq!(app.multi, vec!["t1".to_string(), "t3".to_string()]);
    assert_eq!(app.tab().pane.as_deref(), Some("t1"), "Ctrl+click must not open another pane");
    app.mods = keyboard::Modifiers::empty();
    {
        let mut ui = sim(&app);
        assert!(ui.find("2 tasks selected").is_ok(), "bulk bar");
    }
    // Ctrl+Enter: 선택 전체 완료
    key(&mut app, Key::Named(Named::Enter), keyboard::Modifiers::CTRL);
    assert!(app.find_row("t1").unwrap().completed && app.find_row("t3").unwrap().completed);
    assert!(!app.find_row("t2").unwrap().completed);
    // 마감일 일괄
    let _ = app.update(Message::SetDue("t1".into(), Some("2026-12-01".into())));
    assert_eq!(app.find_row("t3").unwrap().due_on.as_deref(), Some("2026-12-01"));
    // Esc: 선택 해제
    let _ = app.update(Message::CloseDuePicker);
    let _ = app.update(Message::ClosePane);
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.multi.is_empty());
}

#[test]
fn shift_click_selects_range() {
    let mut app = fixture();
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty()); // t1
    app.mods = keyboard::Modifiers::SHIFT;
    let _ = app.update(Message::RowClick("t3".into()));
    assert_eq!(app.multi, vec!["t1".to_string(), "t2".to_string(), "t3".to_string()]);
}

fn right_click_on(ui: &mut Simulator<'_, Message>, text: &str) {
    let target = ui.find(text).expect("target");
    let b = target.visible_bounds().expect("visible");
    ui.point_at(b.center());
    ui.simulate([
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Right)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Right)),
    ]);
}

#[test]
fn right_click_menu_and_duplicate_dialog() {
    let mut app = fixture();
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        right_click_on(&mut ui, "Review PR");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenContextMenu(g) if g == "t2")), "{msgs:?}");
    apply(&mut app, msgs);
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        for label in ["Create follow-up task", "Open task details", "Copy task link", "Delete task"] {
            assert!(ui.find(label).is_ok(), "menu item {label}");
        }
        ui.click("Duplicate task").expect("duplicate");
        ui.into_messages().collect()
    };
    apply(&mut app, msgs);
    assert!(app.context_menu.is_none());
    let d = app.dup.as_ref().expect("dialog");
    assert_eq!(d.name, "Duplicate of Review PR");
    assert!(!d.include[5] && !d.include[7], "collaborators/due date unchecked by default");
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Parent task").expect("checkbox");
        ui.click("Create new task").expect("submit");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::DupToggle(9))), "{msgs:?}");
    assert!(!msgs.iter().any(|m| matches!(m, Message::DupClose)), "clicks inside the modal must not close it: {msgs:?}");
    assert!(msgs.iter().any(|m| matches!(m, Message::DupSubmit)), "{msgs:?}");
    apply(&mut app, msgs);
    assert!(!app.dup.as_ref().unwrap().include[9]);
    assert!(app.dup.as_ref().unwrap().busy);
}

#[test]
fn escape_closes_context_menu() {
    let mut app = fixture();
    let _ = app.update(Message::OpenContextMenu("t1".into()));
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.context_menu.is_none());
}

#[test]
fn drag_handle_reorders_rows() {
    let mut app = fixture();
    let _ = app.update(Message::Hover(Some("t1".into())));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        let name = ui.find("Write spec").expect("row");
        let y = name.visible_bounds().unwrap().center().y;
        ui.point_at(iced::Point::new(shell::PANEL_W + 1.0 + 12.0, y)); // 그리드 왼쪽 여백의 손잡이
        ui.simulate(iced_test::simulator::click());
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::DragStart(g) if g == "t1")), "{msgs:?}");
    assert!(!msgs.iter().any(|m| matches!(m, Message::RowClick(_))), "grip press must not click the row: {msgs:?}");
    apply(&mut app, msgs);
    let _ = app.update(Message::Hover(Some("t3".into()))); // 아래 행 위로
    let _ = app.update(Message::DragEnd);
    assert_eq!(order(&app), vec!["t2", "t3", "t1"], "dropped below t3");
    assert!(app.dragging.is_none());
}

#[test]
fn board_card_drag_to_section_and_click_opens() {
    let mut app = fixture();
    app.my_tasks.as_mut().unwrap().sections.push(Ref { gid: "s2".into(), name: "Do today".into() });
    let _ = app.update(Message::SetMode(crate::ListMode::Board));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Review PR").expect("card");
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::DragStart(g) if g == "t2")), "{msgs:?}");
    apply(&mut app, msgs);
    let _ = app.update(Message::DragOverSection("s2".into()));
    let _ = app.update(Message::DragEnd);
    assert_eq!(app.find_row("t2").unwrap().section_gid.as_deref(), Some("s2"));
    // 움직이지 않고 놓으면 열림
    let _ = app.update(Message::DragStart("t3".into()));
    let _ = app.update(Message::DragEnd);
    assert_eq!(app.tab().pane.as_deref(), Some("t3"));
}

#[test]
fn style_button_follows_cursor_line() {
    use crate::{Fmt, line_style};
    let text = "보통\n# 큰\n## 중간\n### 작은\n- 점\n12. 번호\n> 인용\n```\nx=1\n```";
    let want = [Fmt::Normal, Fmt::H1, Fmt::H2, Fmt::H3, Fmt::Bullet, Fmt::Numbered, Fmt::Normal, Fmt::CodeBlock, Fmt::CodeBlock, Fmt::CodeBlock];
    for (i, f) in want.iter().enumerate() {
        assert_eq!(line_style(text, i), *f, "line {i}");
    }
    assert_eq!(line_style("", 3), Fmt::Normal);
}

#[test]
fn ctrl_alt_digit_is_text_style_not_tab_switch() {
    // 댓글 칸의 Ctrl+Alt+1(큰 제목)이 1번 탭 전환으로 새지 않는다. Ctrl+1 은 그대로 탭 전환.
    let mut app = fixture();
    let _ = app.update(Message::NewTab);
    assert_eq!(app.active, 1);
    let zoom = app.zoom;
    let _ = app.update(Message::Zoom(1));
    let ca = keyboard::Modifiers::CTRL | keyboard::Modifiers::ALT;
    let _ = app.update(Message::Key(Key::Character("1".into()), ca, true));
    assert_eq!(app.active, 1, "Ctrl+Alt+1 switched tab");
    let _ = app.update(Message::Key(Key::Character("0".into()), ca, true));
    assert_ne!(app.zoom, zoom, "Ctrl+Alt+0 reset zoom");
    key(&mut app, Key::Character("1".into()), keyboard::Modifiers::CTRL);
    assert_eq!(app.active, 0);
}

/// 버튼을 눌러 나온 메시지를 앱에 적용한다
fn click(app: &mut App, target: &str) {
    let msgs: Vec<Message> = {
        let mut ui = sim(app);
        ui.click(target).unwrap_or_else(|_| panic!("{target} not clickable"));
        ui.into_messages().collect()
    };
    assert!(!msgs.is_empty(), "{target}: no message");
    apply(app, msgs);
}

fn visible(app: &App) -> Vec<String> {
    app.visible_order_pub()
}

#[test]
fn toolbar_sort_menu_sorts_and_chip_clears() {
    let mut app = fixture();
    click(&mut app, "Sort");
    assert_eq!(app.view_menu, Some(crate::viewopts::Menu::Sort));
    click(&mut app, "Alphabetical");
    assert_eq!(app.view_menu, None, "web: picking a sort closes the menu");
    assert_eq!(visible(&app), ["t2", "t3", "t1"], "Review PR, Ship it, Write spec");
    // 칩 "Sorts: 1" → 패널 → 방향
    click(&mut app, "Sorts: 1");
    click(&mut app, "Ascending");
    assert_eq!(app.view_menu, Some(crate::viewopts::Menu::SortDir));
    click(&mut app, "Descending");
    assert_eq!(visible(&app), ["t1", "t3", "t2"]);
    click(&mut app, "Clear");
    assert_eq!(visible(&app), ["t1", "t2", "t3"]);
    assert!(app.view_opts().sort.is_none());
}

#[test]
fn toolbar_filter_quick_chips() {
    let mut app = fixture();
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[2].completed = true;
    }
    assert_eq!(visible(&app), ["t1", "t2"], "default: incomplete tasks");
    click(&mut app, "Filters: 1");
    click(&mut app, "Completed tasks");
    assert_eq!(visible(&app), ["t3"]);
    assert_eq!(app.view_menu, Some(crate::viewopts::Menu::Filter), "panel stays open");
    click(&mut app, "Clear");
    assert_eq!(visible(&app), ["t1", "t2", "t3"]);
    let mut ui = sim(&app);
    assert!(ui.find("Filter").is_ok(), "no filters → plain Filter button");
}

#[test]
fn toolbar_group_by_project_shows_groups() {
    let mut app = fixture();
    click(&mut app, "Group");
    click(&mut app, "Sections");
    assert_eq!(app.view_menu, Some(crate::viewopts::Menu::GroupField));
    click(&mut app, "Project");
    assert_eq!(app.view_opts().group, crate::viewopts::GroupKey::Project);
    let _ = app.update(Message::ViewMenu(None));
    {
        let mut ui = sim(&app);
        assert!(ui.find("No project").is_ok(), "group header");
        assert!(ui.find("Groups: 1").is_ok());
        assert!(ui.find(app.s.add_task_row).is_err(), "no add-task rows inside date groups");
    }
    // 그룹이 바뀌면 순서 바꾸기는 막힌다
    let _ = app.update(Message::RowClick("t1".into()));
    let _ = app.update(Message::MoveSelected { dir: 1, across: false });
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks[0].gid, "t1");
}

#[test]
fn options_show_hide_columns_and_header_plus() {
    let mut app = fixture();
    click(&mut app, "Options");
    assert_eq!(app.view_menu, Some(crate::viewopts::Menu::Options));
    click(&mut app, "Show/hide columns");
    assert_eq!(app.view_menu, Some(crate::viewopts::Menu::OptionsColumns));
    click(&mut app, "Created on");
    assert!(app.view_opts().columns(true).contains(&crate::viewopts::ColId::CreatedOn));
    assert_eq!(app.view_menu, Some(crate::viewopts::Menu::OptionsColumns), "toggling keeps the page open");
    let _ = app.update(Message::ViewMenu(None));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Created on").is_ok(), "new column header");
    }
    // 머리글 "+" 도 같은 목록
    let _ = app.update(Message::ViewMenu(Some(crate::viewopts::Menu::AddColumn)));
    click(&mut app, "Last modified on");
    assert!(app.view_opts().columns(true).contains(&crate::viewopts::ColId::Modified));
}

#[test]
fn add_task_dropdown_milestone_and_section() {
    let mut app = fixture();
    let _ = app.update(Message::ViewMenu(Some(crate::viewopts::Menu::AddTask)));
    click(&mut app, "Milestone");
    assert_eq!(app.add_subtype, Some("milestone"));
    assert!(app.adding.is_some(), "add row opened");
    let _ = app.update(Message::AddCancel);
    assert_eq!(app.add_subtype, None);
    click(&mut app, "Add section");
    assert_eq!(app.adding_section, Some((crate::SecPos::Bottom, String::new())));
    // Tab+N: 맨 위 섹션 입력
    let _ = app.update(Message::SectionCancel);
    let _ = app.update(Message::TabKey(true));
    key(&mut app, Key::Character("n".into()), keyboard::Modifiers::empty());
    assert_eq!(app.adding_section, Some((crate::SecPos::Top, String::new())));
}

#[test]
fn section_header_hover_menu_and_rename() {
    let mut app = fixture();
    // 마우스를 올리면 + · ⋯
    let _ = app.update(Message::SectionHover(Some("s1".into())));
    let _ = app.update(Message::SectionMenu(Some("s1".into())));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Rename section").is_ok());
        assert!(ui.find("Hide all empty groups").is_ok());
    }
    click(&mut app, "Add section above");
    assert_eq!(app.adding_section, Some((crate::SecPos::Before("s1".into()), String::new())));
    let _ = app.update(Message::SectionCancel);
    // 섹션 이름을 누르면 그 자리에서 이름 바꾸기
    click(&mut app, "Recently assigned");
    assert_eq!(app.renaming_section, Some(("s1".into(), "Recently assigned".into())));
    let _ = app.update(Message::SectionRenameEdited("Inbox zero".into()));
    let _ = app.update(Message::SectionRenameSubmit);
    assert_eq!(app.my_tasks.as_ref().unwrap().sections[0].name, "Inbox zero", "optimistic rename");
    // 접기·펼치기 전부
    let _ = app.update(Message::CollapseAll(true));
    assert!(app.collapsed.contains("s1"));
    let _ = app.update(Message::CollapseAll(false));
    assert!(app.collapsed.is_empty());
}

#[test]
fn column_header_menu_sorts_moves_and_hides() {
    let mut app = fixture();
    let _ = app.update(Message::HeaderHover(Some(Some(crate::viewopts::ColId::Projects))));
    let _ = app.update(Message::ViewMenu(Some(crate::viewopts::Menu::Column(Some(crate::viewopts::ColId::Projects)))));
    click(&mut app, "Move column left");
    assert_eq!(app.view_opts().columns(true)[1], crate::viewopts::ColId::Projects);
    assert_eq!(app.view_menu, None);
    let _ = app.update(Message::ViewMenu(Some(crate::viewopts::Menu::Column(Some(crate::viewopts::ColId::Projects)))));
    click(&mut app, "Hide column");
    assert!(!app.view_opts().columns(true).contains(&crate::viewopts::ColId::Projects));
    // 이름 열: 가나다 내림차순
    let _ = app.update(Message::ViewMenu(Some(crate::viewopts::Menu::Column(None))));
    click(&mut app, "Sort descending");
    assert_eq!(visible(&app), ["t1", "t3", "t2"]);
}

fn with_pane(kind: &str) -> App {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let mut r = row("t1", "Write spec");
    r.resource_subtype = kind.into();
    let detail = TaskDetail { row: r, permalink_url: "https://app.asana.com/0/0/t1/f".into(), ..Default::default() };
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(detail)));
    app
}

/// 누른 결과로 나온 메시지(앱에 적용하지 않음)
fn press(app: &App, target: &str) -> Vec<Message> {
    let mut ui = sim(app);
    ui.click(target).unwrap_or_else(|_| panic!("{target} not clickable"));
    ui.into_messages().collect()
}

#[test]
fn pane_private_banner_more_menu_and_convert() {
    let mut app = with_pane("default_task");
    {
        let mut ui = sim(&app);
        assert!(ui.find("This task is private to you.").is_ok(), "web banner for tasks without projects");
        assert!(ui.find("Make public").is_ok());
    }
    let _ = app.update(Message::PaneMenu(true));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Add to projects").is_ok());
        assert!(ui.find("Convert to task").is_err(), "already a task");
    }
    let msgs = press(&app, "Convert to milestone");
    assert!(msgs.iter().any(|m| matches!(m, Message::Convert(g, "milestone") if g == "t1")), "{msgs:?}");
    let msgs = press(&app, "Duplicate task");
    assert!(msgs.iter().any(|m| matches!(m, Message::CtxDuplicate(g) if g == "t1")), "{msgs:?}");
}

#[test]
fn pane_subtask_input_and_approval_buttons() {
    let mut app = with_pane("default_task");
    click(&mut app, "Add subtask");
    assert_eq!(app.subtask_input.as_deref(), Some(""));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::SUBTASK_INPUT_ID)).expect("subtask input");
        ui.typewrite("child");
        ui.tap_key(Key::Named(Named::Enter));
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::SubtaskSubmit)), "{msgs:?}");
    apply(&mut app, msgs);
    assert_eq!(app.subtask_input.as_deref(), Some(""), "web: next input row stays open");
    // 승인 작업은 Mark complete 대신 승인 버튼 셋
    let app = with_pane("approval");
    let msgs = press(&app, "Approve");
    assert!(msgs.iter().any(|m| matches!(m, Message::SetApproval(g, "approved") if g == "t1")), "{msgs:?}");
    let mut ui = sim(&app);
    assert!(ui.find("Mark complete").is_err());
    assert!(ui.find("This approval is private to you.").is_ok());
}

#[test]
fn pane_inherited_projects_from_parent() {
    use crate::ipc::{CustomField, Membership, ProjectRef};
    let mut app = with_pane("default_task");
    if let Some(d) = app.details.get_mut("t1") {
        d.row.parent = Some(Ref { gid: "t0".into(), name: "Parent".into() });
        d.row.parent_projects = vec![ProjectRef { gid: "p1".into(), name: "Alpha".into(), ..Default::default() }];
        d.custom_fields = vec![CustomField { gid: "cf1".into(), name: "Priority".into(), kind: "enum".into(), enabled: true, ..Default::default() }];
    }
    // 이슈 #2: 직접 프로젝트가 없어도 부모 작업의 프로젝트가 "Inherited projects" 아래 보이고, 필드 표도 그 밑에 보인다
    {
        let mut ui = sim(&app);
        assert!(ui.find("No direct projects").is_ok());
        assert!(ui.find("Inherited projects").is_ok());
        assert!(ui.find("Alpha").is_ok());
        assert!(ui.find("Priority").is_ok());
    }
    let msgs = press(&app, "Alpha");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Project { gid, .. }) if gid == "p1")), "{msgs:?}");
    // 머리글을 누르면 상속 프로젝트와 그 밑의 필드 표가 함께 접힌다
    click(&mut app, "Inherited projects");
    assert!(app.pane_inherited_collapsed);
    {
        let mut ui = sim(&app);
        assert!(ui.find("Inherited projects").is_ok());
        assert!(ui.find("Alpha").is_err());
        assert!(ui.find("Priority").is_err());
    }
    click(&mut app, "Inherited projects");
    assert!(!app.pane_inherited_collapsed);
    // 부모의 프로젝트에 직접도 붙어 있으면 상속 섹션 없이 직접 프로젝트로만 보인다
    if let Some(d) = app.details.get_mut("t1") {
        d.memberships = vec![Membership { project: ProjectRef { gid: "p1".into(), name: "Alpha".into(), ..Default::default() }, section: None }];
    }
    let mut ui = sim(&app);
    assert!(ui.find("Inherited projects").is_err());
    assert!(ui.find("No direct projects").is_err());
    assert!(ui.find("Alpha").is_ok());
}

#[test]
fn pane_pickers_projects_tags_deps_followers() {
    use crate::ipc::{Membership, ProjectRef, Typeahead, TypeaheadTask};
    let mut app = with_pane("default_task");
    if let Some(d) = app.details.get_mut("t1") {
        d.memberships = vec![Membership { project: ProjectRef { gid: "p1".into(), name: "Alpha".into(), ..Default::default() }, section: Some(Ref { gid: "ps1".into(), name: "Doing".into() }) }];
    }
    // Tab+P → 프로젝트 찾기, 결과를 눌러 붙이기(이미 붙은 Alpha 는 결과에서 빠짐)
    let _ = app.update(Message::TabKey(true));
    key(&mut app, Key::Character("p".into()), keyboard::Modifiers::empty());
    let _ = app.update(Message::TabKey(false));
    assert_eq!(app.pane_picker.as_ref().map(|p| p.kind), Some(crate::PickKind::Projects));
    let seq = 1;
    let res = Typeahead {
        projects: vec![ProjectRef { gid: "p1".into(), name: "Alpha".into(), ..Default::default() }, ProjectRef { gid: "p2".into(), name: "Beta".into(), ..Default::default() }],
        ..Default::default()
    };
    let _ = app.update(Message::PanePickerResults(seq, Ok(res)));
    let msgs = press(&app, "Beta");
    assert!(msgs.iter().any(|m| matches!(m, Message::PanePick(crate::PickKind::Projects, g) if g == "p2")), "{msgs:?}");
    // 섹션 ▾ → 그 프로젝트 섹션으로 옮기기
    let _ = app.update(Message::ClosePanePicker);
    app.projects.insert("p1".into(), TaskList { gid: "p1".into(), sections: vec![Ref { gid: "ps1".into(), name: "Doing".into() }, Ref { gid: "ps2".into(), name: "Done".into() }], ..Default::default() });
    click(&mut app, "Doing");
    assert_eq!(app.pane_section_menu.as_deref(), Some("p1"));
    let msgs = press(&app, "Done");
    assert!(msgs.iter().any(|m| matches!(m, Message::PaneMoveSection(t, s) if t == "t1" && s == "ps2")), "{msgs:?}");
    // 의존 관계 찾기
    let _ = app.update(Message::PaneSectionMenu(None));
    click(&mut app, "Add dependencies");
    assert_eq!(app.pane_picker.as_ref().map(|p| p.kind), Some(crate::PickKind::Deps));
    let res = Typeahead { tasks: vec![TypeaheadTask { gid: "t9".into(), name: "Blocker".into(), ..Default::default() }], ..Default::default() };
    let _ = app.update(Message::PanePickerResults(app.pane_picker.as_ref().unwrap().seq_for_test(), Ok(res)));
    let msgs = press(&app, "Blocker");
    assert!(msgs.iter().any(|m| matches!(m, Message::PanePick(crate::PickKind::Deps, g) if g == "t9")), "{msgs:?}");
}

#[test]
fn pane_activity_tabs_and_my_tasks_section_menu() {
    use crate::ipc::Story;
    let mut app = with_pane("default_task");
    if let Some(d) = app.details.get_mut("t1") {
        d.stories = vec![
            Story { gid: "a".into(), kind: "system".into(), resource_subtype: "due_date_changed".into(), text: "changed the due date".into(), ..Default::default() },
            Story { gid: "b".into(), kind: "comment".into(), text: "hello there".into(), ..Default::default() },
        ];
        d.row.section_gid = Some("s2".into());
        d.row.assignee = Some(crate::ipc::UserRef { gid: "me".into(), name: "Sam".into(), photo: None });
    }
    {
        let mut ui = sim(&app);
        assert!(ui.find("hello there").is_ok());
        assert!(ui.find("changed the due date").is_err(), "Comments tab hides system events");
    }
    click(&mut app, "All activity");
    {
        let mut ui = sim(&app);
        assert!(ui.find("changed the due date").is_ok());
    }
    click(&mut app, "Newest");
    assert!(app.activity_oldest);
    // 담당자 옆 내 작업 섹션 ▾(그리드의 같은 이름 머리글과 겹치지 않게 빈 섹션을 숨긴다)
    app.my_tasks.as_mut().unwrap().sections.push(Ref { gid: "s2".into(), name: "Later".into() });
    let _ = app.update(Message::ViewSet(crate::viewopts::Change::HideEmpty(true)));
    click(&mut app, "Later");
    assert_eq!(app.pane_section_menu.as_deref(), Some("my"));
}

#[test]
fn pane_attachments_open_delete_and_add() {
    let mut app = with_pane("default_task");
    if let Some(d) = app.details.get_mut("t1") {
        d.attachments = vec![crate::ipc::Attachment { gid: "a1".into(), name: "spec.pdf".into(), view_url: "https://app.asana.com/x".into(), size: 2048, ..Default::default() }];
    }
    let msgs = press(&app, "spec.pdf");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenUrl(u) if u == "https://app.asana.com/x")), "{msgs:?}");
    // 끌어 놓기 = 첨부
    let t = app.update(Message::FileDropped("/tmp/x.txt".into()));
    drop(t);
    let _ = app.update(Message::Uploaded("t1".into(), Ok(crate::ipc::Attachment { gid: "a2".into(), name: "x.txt".into(), ..Default::default() })));
    assert_eq!(app.details["t1"].attachments.len(), 2);
    let _ = app.update(Message::DeleteAttachment("t1".into(), "a1".into()));
    assert_eq!(app.details["t1"].attachments.len(), 1, "optimistic delete");
}

#[test]
fn comment_mention_typeahead_pick_and_send_html() {
    use crate::ipc::{Typeahead, TypeaheadUser};
    let mut app = with_pane("default_task");
    // "@" 버튼(아이콘뿐이라 메시지로) → 커서 앞 "@" → 사람 찾기 시작
    let _ = app.update(Message::InsertAt);
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::COMMENT_ID)).expect("comment editor");
        ui.typewrite("Al");
        ui.into_messages().collect()
    };
    apply(&mut app, msgs);
    assert_eq!(app.mention.as_ref().map(|m| m.query.as_str()), Some("Al"));
    let seq = app.mention.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::MentionResults(seq, Ok(Typeahead { users: vec![TypeaheadUser { gid: "u7".into(), name: "Alvin".into(), ..Default::default() }], ..Default::default() })));
    click(&mut app, "Alvin");
    let d = app.draft.as_ref().unwrap();
    assert_eq!(d.comment.text().trim_end(), "@Alvin");
    assert_eq!(d.mentions, vec![("Alvin".to_string(), "u7".to_string())]);
    assert!(app.mention.is_none());
    assert_eq!(crate::fmt::to_html_with(&d.comment.text(), &d.mentions).unwrap(), "<body><a data-asana-gid=\"u7\"/></body>");
}

#[test]
fn mention_popover_keeps_open_and_cursor_survives_task_reload() {
    use crate::ipc::{Typeahead, TypeaheadUser};
    let mut app = with_pane("default_task");
    let _ = app.update(Message::InsertAt);
    let seq = app.mention.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::MentionResults(seq, Ok(Typeahead { users: vec![TypeaheadUser { gid: "u7".into(), name: "Alvin".into(), ..Default::default() }], ..Default::default() })));
    // SSE 로 작업 상세가 다시 로드돼도 작성 중인 댓글의 커서(골뱅이 뒤 column=1)가 유지된다
    let reloaded = app.details["t1"].clone();
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(reloaded)));
    assert_eq!(app.draft.as_ref().unwrap().comment.cursor().position.column, 1);
    // 멘션 팝오버가 열린 채로 댓글 입력 칸을 한 번만 클릭해도 팝오버가 닫히지 않고 바로 입력된다
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::COMMENT_ID)).expect("comment editor clickable with mention popup open");
        ui.typewrite("Al");
        ui.into_messages().collect()
    };
    assert!(!msgs.iter().any(|m| matches!(m, Message::CloseMention)), "clicking anchor must not dismiss mention popover: {msgs:?}");
    apply(&mut app, msgs);
    assert_eq!(app.draft.as_ref().unwrap().comment.text().trim_end(), "@Al");
    assert_eq!(app.mention.as_ref().map(|m| m.query.as_str()), Some("Al"));
}

#[test]
fn plain_notes_typing_keeps_focus_and_enter_works_without_title_steal() {
    let mut app = with_pane("default_task");
    // 평문 설명에 마크다운 여러 줄 입력 시 title_editor 가 Enter 를 가로채지 않고 포커스가 유지된다
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::NOTES_ID)).expect("notes editor");
        ui.typewrite("대략적으론");
        ui.tap_key(iced::keyboard::key::Named::Enter);
        ui.typewrite("---");
        ui.tap_key(iced::keyboard::key::Named::Enter);
        ui.typewrite("- 기간");
        ui.into_messages().collect()
    };
    assert!(!msgs.iter().any(|m| matches!(m, Message::FlushDraft)), "title_editor must not steal Enter: {msgs:?}");
    apply(&mut app, msgs);
    let text = app.draft.as_ref().unwrap().notes.text();
    assert_eq!(text.trim_end(), "대략적으론\n---\n- 기간");
    // 완료(Done / Esc / 바깥 클릭) 시 즉시 서식 프리뷰 생성 및 전환
    let _ = app.update(Message::FinishNotesEdit);
    let dr = app.draft.as_ref().unwrap();
    assert!(dr.notes_rich && !dr.notes_editing && !dr.notes_dirty);
    assert!(app.rich.contains_key("notes:t1"));
}

#[test]
fn notes_and_story_edit_support_at_mentions() {
    use crate::ipc::{Typeahead, TypeaheadUser};
    let mut app = with_pane("default_task");
    // 설명 편집기에서 @aiden 입력 → 멘션 팝업 → 선택 → html_notes 에 <a data-asana-gid/> 반영
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::NOTES_ID)).expect("notes editor");
        ui.typewrite("@aid");
        ui.into_messages().collect()
    };
    apply(&mut app, msgs);
    let m = app.mention.as_ref().expect("notes mention active");
    assert_eq!((m.target, m.query.as_str()), (crate::MentionTarget::Notes, "aid"));
    let seq = m.seq_for_test();
    let _ = app.update(Message::MentionResults(
        seq,
        Ok(Typeahead {
            users: vec![
                TypeaheadUser { gid: "u8".into(), name: "Alvin".into(), ..Default::default() },
                TypeaheadUser { gid: "u9".into(), name: "Aiden".into(), ..Default::default() },
            ],
            ..Default::default()
        }),
    ));
    // ↓ 키로 두 번째 사용자(Aiden)를 고르고 Enter 로 확정한다
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::NOTES_ID)).expect("notes editor");
        ui.tap_key(iced::keyboard::key::Named::ArrowDown);
        ui.into_messages().collect()
    };
    apply(&mut app, msgs);
    assert_eq!(app.mention.as_ref().unwrap().selected, 1);
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::NOTES_ID)).expect("notes editor");
        ui.tap_key(iced::keyboard::key::Named::Enter);
        ui.into_messages().collect()
    };
    apply(&mut app, msgs);
    let d = app.draft.as_ref().unwrap();
    assert_eq!(d.notes.text().trim_end(), "@Aiden");
    assert_eq!(d.notes_mentions, vec![("Aiden".to_string(), "u9".to_string())]);
    assert!(crate::fmt::to_notes_html(&d.notes.text(), &d.notes_mentions).unwrap().contains("data-asana-gid=\"u9\""));
}

#[test]
fn inbox_toolbar_filter_sort_density_and_mentioned_tab() {
    use crate::ipc::{Notification, UserRef, WorkObject};
    let mut app = fixture();
    let n = |gid: &str, task: &str, sub: &str, read: bool| Notification {
        gid: gid.into(),
        created_at: "2026-11-24T01:00:00Z".into(),
        story_resource_subtype: sub.into(),
        story_text: format!("text {gid}"),
        is_read: read,
        created_by: Some(UserRef { gid: "u1".into(), name: "Alvin".into(), photo: None }),
        work_objects: vec![WorkObject { gid: task.into(), name: format!("Task {task}"), resource_type: "task".into(), ..Default::default() }],
        ..Default::default()
    };
    app.inbox = Some(vec![n("1", "A", "comment_added", false), n("2", "A", "assigned", true), n("3", "B", "at_mention", true)]);
    let _ = app.update(Message::Navigate(Page::Inbox));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Task A").is_ok() && ui.find("Task B").is_ok());
    }
    click(&mut app, "Filter");
    click(&mut app, "Unread only");
    assert_eq!(app.inbox_view.filters, vec![crate::inbox::Filter::Unread]);
    let _ = app.update(Message::InboxMenu(None));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Task B").is_err(), "read item filtered out");
        assert!(ui.find("Filters: 1").is_ok());
    }
    let _ = app.update(Message::InboxClearFilters);
    click(&mut app, "@Mentioned");
    {
        let mut ui = sim(&app);
        assert!(ui.find("Task A").is_err() && ui.find("Task B").is_ok());
    }
    click(&mut app, "Density: Detailed");
    click(&mut app, "Compact");
    assert!(app.inbox_view.compact);
}

#[test]
fn home_my_tasks_widget_tabs() {
    let mut app = fixture();
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[0].due_on = Some("2020-01-01".into());
        l.tasks[2].completed = true;
    }
    let _ = app.update(Message::Navigate(Page::Home));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Review PR").is_ok() && ui.find("Write spec").is_err(), "Upcoming hides overdue");
    }
    click(&mut app, "Overdue");
    {
        let mut ui = sim(&app);
        assert!(ui.find("Write spec").is_ok() && ui.find("Review PR").is_err());
    }
    click(&mut app, "Completed");
    let mut ui = sim(&app);
    assert!(ui.find("Ship it").is_ok());
}

#[test]
fn hover_exit_does_not_clear_newer_enter() {
    let mut app = fixture();
    // 빠르게 옆 머리글로: 새 머리글 들어가기가 옛 머리글 나가기보다 먼저 와도 hover 가 남는다
    let _ = app.update(Message::HeaderHover(Some(Some(crate::viewopts::ColId::Due))));
    let _ = app.update(Message::HeaderHover(Some(None)));
    let _ = app.update(Message::HeaderUnhover(Some(crate::viewopts::ColId::Due)));
    assert_eq!(app.header_hover, Some(None));
    let _ = app.update(Message::SectionHover(Some("s2".into())));
    let _ = app.update(Message::SectionUnhover("s1".into()));
    assert_eq!(app.section_hover.as_deref(), Some("s2"));
}

#[test]
fn mention_query_korean_name_with_text_after_cursor() {
    use iced::widget::text_editor::{Action, Content, Motion};
    let mut c = Content::with_text("안녕 @민수 다음 글");
    c.perform(Action::Move(Motion::DocumentStart));
    for _ in 0.."안녕 @민수".chars().count() {
        c.perform(Action::Move(Motion::Right));
    }
    assert_eq!(crate::mention_query(&c).as_deref(), Some("민수"));
    // 공백 뒤로 가면 멘션이 아니다
    c.perform(Action::Move(Motion::Right));
    assert_eq!(crate::mention_query(&c), None);
    // 이메일 같은 "a@b" 는 멘션이 아니다
    let mut e = Content::with_text("mail a@b");
    e.perform(Action::Move(Motion::DocumentEnd));
    assert_eq!(crate::mention_query(&e), None);
}


#[test]
fn opening_inbox_card_marks_its_notifications_read() {
    use crate::ipc::{Notification, WorkObject};
    let mut app = fixture();
    let n = |gid: &str, read: bool| Notification {
        gid: gid.into(),
        created_at: "2026-11-24T01:00:00Z".into(),
        story_text: "x".into(),
        is_read: read,
        work_objects: vec![WorkObject { gid: "t1".into(), name: "Write spec card".into(), resource_type: "task".into(), ..Default::default() }],
        ..Default::default()
    };
    app.inbox = Some(vec![n("1", false), n("2", false)]);
    let _ = app.update(Message::Navigate(Page::Inbox));
    let msgs = press(&app, "Write spec card");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenNotification(t) if t == "t1")), "{msgs:?}");
    apply(&mut app, msgs);
    assert!(app.inbox.as_ref().unwrap().iter().all(|n| n.is_read), "both notifications of the task are read");
    assert_eq!(app.tab().pane.as_deref(), Some("t1"));
}

#[test]
fn rich_description_is_editable_and_saves_html_notes() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let detail = TaskDetail {
        row: row("t1", "Write spec"),
        notes: "Plan\nstep".into(),
        html_notes: "<body><strong>Plan</strong>\n<ul><li>step</li></ul></body>".into(),
        permalink_url: "https://app.asana.com/0/0/t1/f".into(),
        ..Default::default()
    };
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(detail)));
    let d = app.draft.as_ref().unwrap();
    assert!(d.notes_rich && !d.notes_locked);
    assert_eq!(d.notes.text().trim_end(), "**Plan**\n- step");
    // 평소엔 서식대로(편집기 없음), 누르면 편집기 + 브라우저 링크(선택)
    {
        let mut ui = sim(&app);
        assert!(ui.find("Edit formatting in browser").is_err());
    }
    // 서식 글은 rich_text 조각이라 시뮬레이터 글 찾기에 안 잡힌다 — 누름은 메시지로
    let _ = app.update(Message::EditNotes);
    assert!(app.draft.as_ref().unwrap().notes_editing);
    {
        let mut ui = sim(&app);
        assert!(ui.find("Edit formatting in browser").is_ok(), "browser editing stays optional");
    }
    // 편집 → 저장 패치는 html_notes
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::NOTES_ID)).expect("notes editor");
        ui.tap_key(Key::Named(Named::End));
        ui.typewrite(" two");
        ui.into_messages().collect()
    };
    apply(&mut app, msgs);
    assert!(app.draft.as_ref().unwrap().notes_dirty);
    let d = app.draft.as_ref().unwrap();
    let html = crate::fmt::to_notes_html(&d.notes.text(), &d.notes_mentions).unwrap();
    assert!(html.contains("<strong>Plan</strong>") && html.contains("<li>step") , "{html}");
    // 완료 시 SSE 15초 대기 없이 즉시 프리뷰 모드로 전환
    let _ = app.update(Message::FinishNotesEdit);
    let d = app.draft.as_ref().unwrap();
    assert!(!d.notes_editing && d.notes_rich && !d.notes_dirty);
    assert!(app.rich.contains_key("notes:t1"));
    // 표가 있는 설명은 잠근다
    let _ = app.update(Message::OpenTask("t2".into()));
    let t = TaskDetail { row: row("t2", "Review PR"), html_notes: "<body><table><tr><td>a</td></tr></table></body>".into(), ..Default::default() };
    let _ = app.update(Message::TaskLoaded("t2".into(), Ok(t)));
    assert!(app.draft.as_ref().unwrap().notes_locked);
}

#[test]
fn board_card_hover_controls_and_column_header() {
    let mut app = fixture();
    let _ = app.update(Message::SetMode(crate::ListMode::Board));
    // 카드에 마우스 → 연필·좋아요, 빈 담당자 아바타는 담당자 고르기
    let _ = app.update(Message::Hover(Some("t1".into())));
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click("Write spec").ok();
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::DragStart(g) if g == "t1")), "card body still drags/opens: {msgs:?}");
    let _ = app.update(Message::LikeTask("t1".into()));
    assert!(app.find_row("t1").unwrap().liked && app.find_row("t1").unwrap().num_likes == 1, "optimistic like");
    // 열 머리글: 이름 누르면 이름 바꾸기, ⋯ 메뉴는 "열" 문구
    let _ = app.update(Message::SectionHover(Some("s1".into())));
    let _ = app.update(Message::SectionMenu(Some("s1".into())));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Hide all empty columns").is_ok());
    }
    let _ = app.update(Message::SectionMenu(None));
    click(&mut app, "Recently assigned");
    assert_eq!(app.renaming_section.as_ref().map(|r| r.0.as_str()), Some("s1"));
    // 접은 열은 좁은 띠, 누르면 펼침
    let _ = app.update(Message::SectionCancel);
    let _ = app.update(Message::ToggleSection("s1".into()));
    assert!(app.collapsed.contains("s1"));
}

#[test]
fn project_header_menu_color_archive_delete_confirm() {
    let mut app = fixture();
    app.projects.insert("p9".into(), TaskList { gid: "p9".into(), name: "Alpha".into(), sections: vec![Ref { gid: "ps".into(), name: "Todo".into() }], ..Default::default() });
    let _ = app.update(Message::Navigate(Page::Project { gid: "p9".into(), name: "Alpha".into() }));
    let _ = app.update(Message::HeaderMenu(true));
    {
        let mut ui = sim(&app);
        for x in ["Edit project settings", "Copy project link", "Archive", "Delete project", "Set status"] {
            assert!(ui.find(x).is_ok(), "{x}");
        }
    }
    click(&mut app, "Set color & icon");
    assert_eq!(app.header_menu, Some(1));
    let _ = app.update(Message::ProjectColor("p9".into(), "dark-green".into()));
    assert_eq!(app.projects["p9"].color.as_deref(), Some("dark-green"));
    let _ = app.update(Message::HeaderMenu(true));
    click(&mut app, "Delete project");
    assert_eq!(app.header_menu, Some(2), "delete asks first");
    let msgs = press(&app, "Delete");
    assert!(msgs.iter().any(|m| matches!(m, Message::DeleteProject(g) if g == "p9")), "{msgs:?}");
}

#[test]
fn shell_create_help_profile_and_sidebar_project_menus() {
    use crate::ShellMenu;
    let mut app = fixture();
    app.sidebar.projects = vec![crate::ipc::ProjectRef { gid: "p1".into(), name: "Alpha".into(), ..Default::default() }];
    click(&mut app, "Create");
    assert_eq!(app.shell_menu, Some(ShellMenu::Create));
    {
        let mut ui = sim(&app);
        for x in ["Task", "Project", "Portfolio", "Goal", "Invite"] {
            assert!(ui.find(x).is_ok(), "{x}");
        }
    }
    let msgs = press(&app, "Task");
    assert!(msgs.iter().any(|m| matches!(m, Message::Create)), "{msgs:?}");
    // 사이드바 프로젝트 우클릭 메뉴(메시지로 연다 — 시뮬레이터에 우클릭이 없다)
    let _ = app.update(Message::ShellProject("p1".into(), false));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Open in new tab").is_ok() && ui.find("Remove from starred").is_err(), "not starred → no remove item");
    }
    click(&mut app, "Open in new tab");
    assert_eq!(app.tabs.len(), 2);
    assert!(matches!(&app.tab().page, Page::Project { gid, .. } if gid == "p1"));
    let _ = app.update(Message::ShellMenu(Some(ShellMenu::Profile)));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Set out of office").is_ok() && ui.find("Settings").is_ok());
        // 좌측 모드 레일은 제거되어 Work 전용으로 동작한다
        assert!(ui.find("Agents").is_err() && ui.find("Strategy").is_err());
    }
    // 사이드바를 접어도 탑바 오른쪽에서 도움말·프로필 메뉴를 열 수 있다
    app.sidebar_open = false;
    let _ = app.update(Message::ShellMenu(Some(ShellMenu::Help)));
    let mut ui = sim(&app);
    assert!(ui.find("Keyboard shortcuts").is_ok());
}

#[test]
fn home_widget_menus_size_and_starred_projects() {
    let mut app = fixture();
    app.sidebar.favorites = vec![crate::ipc::ProjectRef { gid: "f1".into(), name: "Fav".into(), ..Default::default() }];
    app.sidebar.projects = vec![crate::ipc::ProjectRef { gid: "w1".into(), name: "Other".into(), ..Default::default() }];
    let _ = app.update(Message::Navigate(Page::Home));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Other").is_ok());
    }
    click(&mut app, "Recents");
    assert_eq!(app.home_menu, Some(1));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Recommended").is_ok());
    }
    // "Starred" 는 사이드바 머리글과 글이 겹쳐 메시지로 고른다
    let _ = app.update(Message::HomeProjStarred(true));
    {
        let mut ui = sim(&app);
        // 사이드바도 같은 이름을 보여 "Other" 가 없는지는 시뮬레이터로 가릴 수 없다
        assert!(ui.find("Fav").is_ok());
    }
    let _ = app.update(Message::HomeMenu(Some(0)));
    click(&mut app, "Half size");
    assert!(app.home_half[0]);
    let _ = app.update(Message::HomeMenu(Some(0)));
    let msgs = press(&app, "View all my tasks");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::MyTasks))), "{msgs:?}");
}

#[test]
fn home_tasks_i_assigned_tabs() {
    let mut app = fixture();
    let mk = |gid: &str, name: &str, due: Option<&str>, who: &str| TaskRow {
        gid: gid.into(),
        name: name.into(),
        due_on: due.map(str::to_string),
        assignee: Some(crate::ipc::UserRef { gid: who.into(), name: who.into(), photo: None }),
        ..Default::default()
    };
    let _ = app.update(Message::Navigate(Page::Home));
    let _ = app.update(Message::AssignedLoaded(Ok(vec![mk("a1", "Overdue thing", Some("2020-01-01"), "u2"), mk("a2", "Mine", Some("2020-01-01"), "me"), mk("a3", "No date", None, "u3")])));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Overdue (1)").is_ok(), "own tasks and undated tasks are not counted");
    }
    click(&mut app, "Overdue (1)");
    let mut ui = sim(&app);
    assert!(ui.find("Overdue thing").is_ok());
}

#[test]
fn project_dialogs_settings_status_duplicate_members() {
    use crate::dialogs::Kind;
    let mut app = fixture();
    app.projects.insert(
        "p9".into(),
        TaskList { gid: "p9".into(), name: "Alpha".into(), notes: "old".into(), owner: Some(crate::ipc::UserRef { gid: "me".into(), name: "Sam".into(), photo: None }), ..Default::default() },
    );
    let _ = app.update(Message::Navigate(Page::Project { gid: "p9".into(), name: "Alpha".into() }));
    // 제목 ▾ → Edit project settings → 이름·설명이 채워진 설정 창
    let _ = app.update(Message::HeaderMenu(true));
    click(&mut app, "Edit project settings");
    let d = app.dialog.as_ref().expect("settings dialog");
    assert_eq!((d.kind, d.name.as_str(), d.notes.text().trim_end()), (Kind::Settings, "Alpha", "old"));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Project settings").is_ok() && ui.find("Save").is_ok());
    }
    let _ = app.update(Message::DialogName("Beta".into()));
    let msgs = press(&app, "Save");
    assert!(msgs.iter().any(|m| matches!(m, Message::DialogSubmit)), "{msgs:?}");
    apply(&mut app, msgs);
    assert!(app.dialog.as_ref().unwrap().busy);
    let _ = app.update(Message::DialogDone(Ok(None)));
    assert!(app.dialog.is_none());
    // Set status 칩 → 상태 창
    click(&mut app, "Set status");
    assert_eq!(app.dialog.as_ref().map(|d| d.kind), Some(Kind::Status));
    click(&mut app, "At risk");
    assert_eq!(app.dialog.as_ref().unwrap().status, "at_risk");
    let _ = app.update(Message::DialogClose);
    // 복제가 끝나면 새 프로젝트로
    let _ = app.update(Message::OpenDialog(Kind::Duplicate, "p9".into()));
    assert_eq!(app.dialog.as_ref().unwrap().name, "Duplicate of Alpha");
    let _ = app.update(Message::DialogDone(Ok(Some(Ref { gid: "p10".into(), name: "Duplicate of Alpha".into() }))));
    assert!(matches!(&app.tab().page, Page::Project { gid, .. } if gid == "p10"));
    // 공유 창: 사람을 고르면 멤버 추가 요청
    let _ = app.update(Message::OpenDialog(Kind::Members, "p9".into()));
    let seq = app.dialog.as_ref().unwrap().seq;
    let _ = app.update(Message::DialogUsers(seq, Ok(crate::ipc::Typeahead { users: vec![crate::ipc::TypeaheadUser { gid: "u5".into(), name: "Alvin".into(), ..Default::default() }], ..Default::default() })));
    let msgs = press(&app, "Alvin");
    assert!(msgs.iter().any(|m| matches!(m, Message::DialogPick(g, _) if g == "u5")), "{msgs:?}");
}

#[test]
fn follow_up_task_dialog() {
    let mut app = with_pane("default_task");
    let _ = app.update(Message::PaneMenu(true));
    click(&mut app, "Create follow-up task");
    let d = app.dialog.as_ref().expect("follow-up dialog");
    assert_eq!((d.kind, d.name.as_str()), (crate::dialogs::Kind::FollowUp, "Follow up on \"Write spec\""));
    let msgs = press(&app, "Create task");
    assert!(msgs.iter().any(|m| matches!(m, Message::DialogSubmit)), "{msgs:?}");
}

#[test]
fn export_csv_follows_visible_order_and_print_html() {
    let mut app = fixture();
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[1].completed = true;
        l.tasks[0].name = "Write, spec".into();
    }
    let csv = crate::export::list_csv(&app, app.my_tasks.as_ref().unwrap());
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "Task ID,Name,Section/Column,Assignee,Due Date,Completed At,Projects,Notes Link");
    assert_eq!(lines.len(), 3, "completed task hidden by default filter: {csv}");
    assert!(lines[1].starts_with("t1,\"Write, spec\",Recently assigned,"), "{}", lines[1]);
    let html = crate::export::list_html(&app, app.my_tasks.as_ref().unwrap(), "My tasks");
    assert!(html.contains("<h2>Recently assigned</h2>") && html.contains("print()"));
    // 메뉴에서 CSV·인쇄
    let _ = app.update(Message::HeaderMenu(true));
    let mut ui = sim(&app);
    assert!(ui.find("Export CSV").is_ok() && ui.find("Print").is_ok());
}

#[test]
fn calendar_and_dashboard_views() {
    let mut app = fixture();
    let today = crate::dates::today();
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[0].due_on = Some(today.to_string());
    }
    click(&mut app, "Calendar");
    assert_eq!(app.tab().mode, crate::ListMode::Calendar);
    let msgs = press(&app, "Write spec");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenTask(g) if g == "t1")), "{msgs:?}");
    let before = app.calendar_month;
    let _ = app.update(Message::CalMonth(1));
    assert_ne!(app.calendar_month, before);
    click(&mut app, "Today");
    assert_eq!(app.calendar_month, before);
    click(&mut app, "Dashboard");
    let mut ui = sim(&app);
    assert!(ui.find("Total incomplete tasks").is_ok() && ui.find("Total overdue tasks").is_ok());
}

#[test]
fn inbox_unread_badge_counts_cards() {
    use crate::ipc::{InboxPage, Notification, WorkObject};
    let mut app = fixture();
    let n = |gid: &str, task: &str, read: bool| Notification {
        gid: gid.into(),
        is_read: read,
        work_objects: vec![WorkObject { gid: task.into(), name: task.into(), resource_type: "task".into(), ..Default::default() }],
        ..Default::default()
    };
    let _ = app.update(Message::InboxLoaded(Ok(InboxPage {
        notifications: vec![n("1", "A", false), n("2", "A", false), n("3", "B", true)],
        next_offset: None,
    })));
    {
        let mut ui = sim(&app);
        assert!(ui.find("1").is_ok(), "one unread card (task A)");
    }
    // 두 번째 목록에 새 안 읽은 알림 — 알림은 테스트에서 꺼져 있고 목록만 바뀐다
    let _ = app.update(Message::InboxLoaded(Ok(InboxPage {
        notifications: vec![n("4", "C", false), n("1", "A", false), n("2", "A", false), n("3", "B", true)],
        next_offset: None,
    })));
    let mut ui = sim(&app);
    assert!(ui.find("2").is_ok(), "two unread cards");
}

#[test]
fn inbox_pagination_thread_reaction_and_parent_breadcrumb() {
    use crate::ipc::{InboxPage, Notification, ProjectRef, ThreadComment, UserRef, WorkObject};
    let mut app = fixture();
    let _ = app.update(Message::Navigate(Page::Inbox));
    let mut rx = Notification {
        gid: "n1".into(),
        created_at: "2026-12-02T07:28:00Z".into(),
        is_read: true,
        created_by: Some(UserRef { gid: "u2".into(), name: "Aiden".into(), photo: None }),
        story_resource_subtype: "story_reaction_added".into(),
        story_gid: Some("sr1".into()),
        story_target_gid: Some("s_reply".into()),
        story_target_anchor_gid: Some("cm_root".into()),
        story_target_text: "Quoted reply text".into(),
        thread_parent: Some(ThreadComment {
            gid: "s_root".into(),
            created_at: "2026-12-02T06:08:00Z".into(),
            created_by: Some(UserRef { gid: "u2".into(), name: "Aiden".into(), photo: None }),
            text: "Root thread message".into(),
            html_text: String::new(),
        }),
        project: Some(ProjectRef { gid: "p1".into(), name: "APM Project".into(), color: None, icon: None }),
        parent_task: Some(WorkObject { gid: "t_parent".into(), name: "Parent Integration".into(), resource_type: "task".into(), ..Default::default() }),
        work_objects: vec![WorkObject { gid: "t1".into(), name: "Token Mgmt".into(), resource_type: "task".into(), ..Default::default() }],
        ..Default::default()
    };
    rx.story_num_likes = 1;
    let _ = app.update(Message::InboxLoaded(Ok(InboxPage {
        notifications: vec![rx],
        next_offset: Some("cursor2".into()),
    })));
    assert_eq!(app.inbox_next_offset.as_deref(), Some("cursor2"));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Parent Integration").is_ok(), "parent task breadcrumb rendered");
        assert!(ui.find("Thread with Aiden and Sam").is_ok(), "reaction inside thread rendered as thread card");
        assert!(ui.find("Root thread message").is_ok(), "thread root comment rendered");
        assert!(ui.find("\"Quoted reply text\"").is_ok(), "indented reaction quote rendered");
        assert!(ui.find("Load more").is_ok(), "load more button visible when next_offset is present");
    }
    let _ = app.update(Message::InboxLoadMore);
    assert!(app.inbox_loading_more);
    let old = Notification {
        gid: "n2".into(),
        created_at: "2026-11-20T01:00:00Z".into(),
        is_read: true,
        created_by: Some(UserRef { gid: "u3".into(), name: "David".into(), photo: None }),
        story_resource_subtype: "marked_complete".into(),
        story_text: "David completed this task".into(),
        work_objects: vec![WorkObject { gid: "t2".into(), name: "Older Task".into(), resource_type: "task".into(), ..Default::default() }],
        ..Default::default()
    };
    let _ = app.update(Message::InboxMoreLoaded(Ok(InboxPage {
        notifications: vec![old],
        next_offset: None,
    })));
    assert!(!app.inbox_loading_more);
    assert!(app.inbox_next_offset.is_none());
    assert_eq!(app.inbox.as_ref().unwrap().len(), 2);
}

#[test]
fn inbox_expired_pagination_token_auto_recovers_once() {
    use crate::ipc::{InboxPage, Notification, WorkObject};
    let mut app = fixture();
    let _ = app.update(Message::Navigate(Page::Inbox));
    let notif = |gid: &str, name: &str| Notification {
        gid: gid.into(),
        created_at: "2026-12-07T01:00:00Z".into(),
        is_read: true,
        story_text: name.into(),
        work_objects: vec![WorkObject { gid: format!("t_{gid}"), name: name.into(), resource_type: "task".into(), ..Default::default() }],
        ..Default::default()
    };

    // 첫 페이지 로드 후 만료된 커서로 추가 로드 시도
    let _ = app.update(Message::InboxLoaded(Ok(InboxPage {
        notifications: vec![notif("n1", "First")],
        next_offset: Some("expired_cursor".into()),
    })));
    let _ = app.update(Message::InboxLoadMore);
    assert!(app.inbox_loading_more);

    // 400 만료 오류: 토스트 없이 커서를 비우고 첫 페이지 강제 재조회 상태로 전환
    let _ = app.update(Message::InboxMoreLoaded(Err("offset: Your pagination token has expired. (400)".into())));
    assert!(app.error.is_none(), "expired token recovery should not flash error toast");
    assert!(app.inbox_more_error.is_none());
    assert!(app.inbox_next_offset.is_none());
    assert!(app.inbox_loading_more);
    assert!(app.inbox_refreshing_for_more);

    // 첫 페이지가 새 커서와 함께 도착하면 바로 다음 페이지 이어서 로드
    let _ = app.update(Message::InboxLoaded(Ok(InboxPage {
        notifications: vec![notif("n1", "First")],
        next_offset: Some("fresh_cursor".into()),
    })));
    assert!(!app.inbox_refreshing_for_more);
    assert!(app.inbox_loading_more, "should immediately chain next page with fresh cursor");
    assert!(app.inbox_more_recovered);
    assert_eq!(app.inbox_next_offset.as_deref(), Some("fresh_cursor"));

    // 정상 완료되면 복구 가드 해제
    let _ = app.update(Message::InboxMoreLoaded(Ok(InboxPage {
        notifications: vec![notif("n2", "Second")],
        next_offset: Some("cursor3".into()),
    })));
    assert!(!app.inbox_loading_more);
    assert!(!app.inbox_more_recovered);
    assert_eq!(app.inbox.as_ref().unwrap().len(), 2);

    // 만약 복구 체인 직후 또 만료 오류가 나면 무한 루프 없이 멈추고 재시도 버튼을 노출한다.
    let _ = app.update(Message::InboxLoadMore);
    let _ = app.update(Message::InboxMoreLoaded(Err("offset: Your pagination token has expired. (400)".into())));
    let _ = app.update(Message::InboxLoaded(Ok(InboxPage {
        notifications: vec![notif("n1", "First")],
        next_offset: Some("broken_cursor".into()),
    })));
    assert!(app.inbox_more_recovered);
    let _ = app.update(Message::InboxMoreLoaded(Err("offset: Your pagination token has expired. (400)".into())));
    assert!(!app.inbox_loading_more);
    assert!(!app.inbox_refreshing_for_more);
    assert!(!app.inbox_more_recovered);
    assert!(app.inbox_next_offset.is_none());
    assert!(app.inbox_more_error.is_some());
    assert!(app.error.is_some());
    {
        let mut ui = sim(&app);
        assert!(ui.find("Retry").is_ok(), "retry button visible after failed recovery");
    }

    // 수동 Retry 클릭 시 다시 첫 페이지 강제 재조회로 복구 가능
    let _ = app.update(Message::InboxLoadMore);
    assert!(app.inbox_loading_more);
    assert!(app.inbox_refreshing_for_more);
    assert!(app.inbox_more_error.is_none());
}

#[test]
fn local_star_and_inbox_archive_bookmark() {
    use crate::ipc::{Notification, ProjectRef, WorkObject};
    let mut app = fixture();
    app.sidebar.projects = vec![ProjectRef { gid: "p1".into(), name: "Alpha".into(), ..Default::default() }];
    // 사이드바 우클릭 → 즐겨찾기에 추가(이 PC) → Starred 에 "· PC"
    let _ = app.update(Message::ShellProject("p1".into(), false));
    click(&mut app, "Add to starred (this PC)");
    assert!(app.local.is_starred("p1"));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Alpha · PC").is_ok());
    }
    // 수신함: 카드 hover → 보관 → Activity 에서 사라지고 Archive 탭에
    let n = |gid: &str, task: &str| Notification {
        gid: gid.into(),
        created_at: "2026-11-24T01:00:00Z".into(),
        work_objects: vec![WorkObject { gid: task.into(), name: format!("Task {task}"), resource_type: "task".into(), ..Default::default() }],
        ..Default::default()
    };
    app.inbox = Some(vec![n("1", "A"), n("2", "B")]);
    let _ = app.update(Message::Navigate(Page::Inbox));
    let _ = app.update(Message::Hover(Some("1".into())));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Bookmark").is_ok(), "hover shows card buttons");
    }
    // "Archive" 는 탭 글과 겹쳐 메시지로
    let _ = app.update(Message::ArchiveCard("A".into()));
    assert_eq!(app.local.archived, vec!["1".to_string()]);
    {
        let mut ui = sim(&app);
        assert!(ui.find("Task A").is_err() && ui.find("Task B").is_ok());
    }
    let _ = app.update(Message::InboxLocalTab(Some(2)));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Task A").is_ok() && ui.find("Task B").is_err());
    }
    let _ = app.update(Message::BookmarkCard("B".into()));
    let _ = app.update(Message::InboxLocalTab(Some(1)));
    let mut ui = sim(&app);
    assert!(ui.find("Task B").is_ok());
}

#[test]
fn row_counts_comments_open_subtasks_attachments() {
    let mut app = fixture();
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[0].num_subtasks = 3;
        l.tasks[1].num_subtasks = 2;
    }
    let mut m = std::collections::HashMap::new();
    m.insert("t1".to_string(), crate::ipc::Counts { comments: 4, attachments: 8, open_subtasks: 2, ..Default::default() });
    m.insert("t2".to_string(), crate::ipc::Counts { comments: 0, attachments: 0, open_subtasks: 0, ..Default::default() });
    let _ = app.update(Message::CountsLoaded(Ok(m)));
    let mut ui = sim(&app);
    assert!(ui.find("4").is_ok() && ui.find("8").is_ok() && ui.find("2").is_ok(), "comments, attachments, open subtasks");
    assert!(ui.find("3").is_err(), "API subtask count (incl. completed) replaced by open count");
}

#[test]
fn timeline_bars_and_unscheduled() {
    let mut app = fixture();
    let today = crate::dates::today();
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[0].start_on = Some(today.to_string());
        l.tasks[0].due_on = Some((today + chrono::Duration::days(3)).to_string());
    }
    let _ = app.update(Message::SetMode(crate::ListMode::Timeline));
    {
        let mut ui = sim(&app);
        assert!(ui.find("No date (2)").is_ok());
    }
    click(&mut app, "No date (2)");
    let mut ui = sim(&app);
    assert!(ui.find("Review PR").is_ok());
}

fn press_at(app: &App, x: f32) -> Vec<Message> {
    let mut ui = sim(app);
    ui.point_at(iced::Point::new(x, 500.0));
    ui.simulate(iced_test::simulator::click());
    ui.into_messages().collect()
}

#[test]
fn column_borders_have_resize_grips() {
    use shell::{Divider, LIST_MIN, PANE_MIN, PANE_W, PANEL_W};
    let mut app = fixture();
    app.width = 1600.0;
    app.tab_mut().pane = Some("t1".into());
    // 사이드바 선(x = 패널 폭)과 작업 패널 선(x = 창 폭 - 패널 폭 - 1)을 누르면 끌기가 시작된다
    let msgs = press_at(&app, PANEL_W);
    assert!(msgs.iter().any(|m| matches!(m, Message::ResizeStart(Divider::Sidebar))), "got {msgs:?}");
    let msgs = press_at(&app, 1600.0 - PANE_W - 1.0);
    assert!(msgs.iter().any(|m| matches!(m, Message::ResizeStart(Divider::Pane))), "got {msgs:?}");
    // 선에서 먼 곳은 손잡이가 아니다
    let msgs = press_at(&app, PANEL_W + 20.0);
    assert!(!msgs.iter().any(|m| matches!(m, Message::ResizeStart(_))), "got {msgs:?}");

    apply(&mut app, vec![Message::ResizeStart(Divider::Pane), Message::ResizeMove(799.0)]);
    assert_eq!(shell::pane_w(&app), 800.0);
    // 목록 최소 폭과 패널 최소 폭에서 멈춘다
    apply(&mut app, vec![Message::ResizeMove(0.0)]);
    assert_eq!(shell::pane_w(&app), 1600.0 - (PANEL_W + 1.0) - 1.0 - LIST_MIN);
    apply(&mut app, vec![Message::ResizeMove(1590.0), Message::ResizeEnd]);
    assert_eq!(shell::pane_w(&app), PANE_MIN);
    assert!(app.resizing.is_none());
    // 놓은 뒤의 커서 이동은 폭을 바꾸지 않는다
    apply(&mut app, vec![Message::ResizeMove(900.0)]);
    assert_eq!(shell::pane_w(&app), PANE_MIN);

    apply(&mut app, vec![Message::ResizeStart(Divider::Sidebar), Message::ResizeMove(250.0), Message::ResizeEnd]);
    assert_eq!(shell::panel_w(&app), 250.0);
    // 바뀐 위치의 선에서 다시 잡힌다
    let msgs = press_at(&app, 250.0);
    assert!(msgs.iter().any(|m| matches!(m, Message::ResizeStart(Divider::Sidebar))), "got {msgs:?}");
    // 더블클릭(Reset)은 기본 폭으로
    apply(&mut app, vec![Message::ResizeReset(Divider::Sidebar), Message::ResizeReset(Divider::Pane)]);
    assert_eq!((shell::panel_w(&app), shell::pane_w(&app)), (PANEL_W, PANE_W));

    // 넓은 창에서 정한 폭이라도 좁은 창에서는 목록 몫을 남기고, 손잡이는 실제 선 위에 있다
    app.local.pane_w = Some(1500.0);
    app.width = 1100.0;
    let w = shell::pane_w(&app);
    assert_eq!(w, 1100.0 - (PANEL_W + 1.0) - 1.0 - LIST_MIN);
    let mut ui = Simulator::with_size(iced::Settings::default(), (1100.0, 1000.0), shell::view(&app));
    ui.point_at(iced::Point::new(1100.0 - w - 1.0, 500.0));
    ui.simulate(iced_test::simulator::click());
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.iter().any(|m| matches!(m, Message::ResizeStart(Divider::Pane))), "got {msgs:?}");
}

fn story(gid: &str, who: &str, text: &str, mine: bool) -> crate::ipc::Story {
    crate::ipc::Story {
        gid: gid.into(),
        kind: "comment".into(),
        resource_subtype: "comment_added".into(),
        text: text.into(),
        html_text: format!("<body>{text}</body>"),
        created_at: "2026-11-20T00:00:00Z".into(),
        created_by: Some(crate::ipc::UserRef { gid: if mine { "me".into() } else { "u2".into() }, name: who.into(), ..Default::default() }),
        is_editable: mine,
        permalink_url: format!("https://app.asana.com/0/t1/t1/{gid}"),
        ..Default::default()
    }
}

fn comments_app() -> App {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let mut other = story("s2", "Ryan", "Looks good", false);
    other.num_likes = 2;
    other.reaction_summary = vec![crate::ipc::Reaction { emoji_base: "👀".into(), count: 1, reacted: false }];
    let detail = TaskDetail { row: row("t1", "Write spec"), stories: vec![story("s1", "Sam", "My note", true), other], ..Default::default() };
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(detail)));
    app.activity_oldest = true; // s1(내 댓글)이 먼저
    app
}

/// 댓글은 패널 맨 아래라 키 큰 화면에서 본다
fn tall(app: &App) -> Simulator<'_, Message> {
    Simulator::with_size(iced::Settings::default(), (1600.0, 2400.0), shell::view(app))
}

fn clicks(app: &App, target: &str) -> Vec<Message> {
    let mut ui = tall(app);
    ui.click(target).unwrap_or_else(|_| panic!("{target} visible"));
    ui.into_messages().collect()
}

#[test]
fn comment_hover_toolbar_and_menu() {
    let mut app = comments_app();
    // 마우스를 올리기 전에는 도구 줄이 없다
    assert!(tall(&app).find("Reply").is_err());
    // 아래 → 위로 옮기면 '들어옴'이 '나감'보다 먼저 와도 올라간 댓글이 남는다
    apply(&mut app, vec![Message::StoryHover("s2".into(), true), Message::StoryHover("s1".into(), true), Message::StoryHover("s2".into(), false)]);
    assert_eq!(app.story_hover.as_deref(), Some("s1"));

    // 👍 = 좋아요(앱에서 토글), comment_gid 가 없는 구버전 댓글의 Reply 는 웹으로
    let msgs = clicks(&app, "👍");
    assert!(msgs.iter().any(|m| matches!(m, Message::StoryLike(t, s) if t == "t1" && s == "s1")), "got {msgs:?}");
    apply(&mut app, msgs);
    let s1 = &app.details["t1"].stories[0];
    assert!(s1.liked && s1.num_likes == 1);
    let msgs = clicks(&app, "Reply");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenUrl(u) if u.ends_with("/s1"))), "got {msgs:?}");

    // 내 댓글 ⋯: 고정·수정·링크·알림 끄기·삭제
    apply(&mut app, vec![Message::StoryMenu(Some("s1".into()))]);
    for label in ["Pin to top", "Edit comment", "Copy comment link", "Stop notifications", "Delete comment"] {
        assert!(tall(&app).find(label).is_ok(), "{label} missing");
    }
    // 남의 댓글에는 수정·삭제가 없다
    apply(&mut app, vec![Message::StoryHover("s2".into(), true), Message::StoryMenu(Some("s2".into()))]);
    assert!(tall(&app).find("Edit comment").is_err() && tall(&app).find("Delete comment").is_err());
    assert!(tall(&app).find("Pin to top").is_ok());

    // 고정: 맨 위 사본이 생기고 메뉴는 '고정 해제'로
    let msgs = clicks(&app, "Pin to top");
    assert!(msgs.iter().any(|m| matches!(m, Message::StoryPin(_, s, true) if s == "s2")), "got {msgs:?}");
    apply(&mut app, msgs);
    assert!(app.details["t1"].stories[1].is_pinned && app.story_menu.is_none());
    apply(&mut app, vec![Message::StoryHover("pin:s2".into(), true), Message::StoryMenu(Some("pin:s2".into()))]);
    assert!(tall(&app).find("Unpin from top").is_ok());
}

#[test]
fn comment_edit_and_delete() {
    let mut app = comments_app();
    apply(&mut app, vec![Message::StoryHover("s1".into(), true), Message::StoryMenu(Some("s1".into()))]);
    let m = clicks(&app, "Edit comment");
    apply(&mut app, m);
    let e = app.story_edit.as_ref().expect("editing");
    assert_eq!(e.content.text().trim_end(), "My note");
    // 편집 중에는 도구 줄을 숨기고 저장·취소 버튼을 보인다
    assert!(tall(&app).find("Reply").is_err() && tall(&app).find("Save changes").is_ok());
    app.story_edit.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("My note **v2**");
    let m = clicks(&app, "Save changes");
    apply(&mut app, m);
    let s1 = &app.details["t1"].stories[0];
    assert!(app.story_edit.is_none() && s1.is_edited && s1.text == "My note **v2**");
    assert!(app.rich.contains_key("story:s1"), "markup saved as rich html");
    let when = format!("· {} (edited)", crate::dates::relative_time("2026-11-20T00:00:00Z", app.lang));
    assert!(tall(&app).find(when.as_str()).is_ok(), "{when} not shown");

    apply(&mut app, vec![Message::StoryMenu(Some("s1".into()))]);
    let m = clicks(&app, "Delete comment");
    apply(&mut app, m);
    assert!(app.details["t1"].stories.iter().all(|s| s.gid != "s1"));
    assert!(tall(&app).find("My note").is_err());
    // 웹처럼 되돌리기 토스트: 누르면 그 자리로 돌아오고 삭제는 보내지 않는다
    let m = clicks(&app, "Undo");
    apply(&mut app, m);
    assert_eq!(app.details["t1"].stories[0].gid, "s1");
    assert!(app.pending_delete.is_none() && app.toast.is_none());
    // 다시 지우고 시간이 지나면 보낸다(그 사이 작업을 다시 받아도 숨긴 채로)
    apply(&mut app, vec![Message::StoryDelete("t1".into(), "s1".into())]);
    let reloaded = TaskDetail { row: row("t1", "Write spec"), stories: vec![story("s1", "Sam", "My note", true)], ..Default::default() };
    apply(&mut app, vec![Message::TaskLoaded("t1".into(), Ok(reloaded))]);
    assert!(app.details["t1"].stories.is_empty());
    apply(&mut app, vec![Message::StoryDeleteCommit("s1".into())]);
    assert!(app.pending_delete.is_none() && app.toast.is_none());
}

#[test]
fn comment_threads_and_reply() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let mut p1 = story("s1", "Ryan", "Parent comment", false);
    p1.comment_gid = Some("cm1".into());
    p1.anchor_gid = Some("t1".into());
    let mut r1 = story("s2", "Sam", "First reply", true);
    r1.comment_gid = Some("cm2".into());
    r1.anchor_gid = Some("cm1".into());
    let mut p2 = story("s3", "Jordan", "Later comment", false);
    p2.comment_gid = Some("cm3".into());
    p2.anchor_gid = Some("t1".into());
    let detail = TaskDetail { row: row("t1", "Write spec"), stories: vec![p1, r1, p2], ..Default::default() };
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(detail)));

    // 스레드: 기본은 접혀 "1 reply · ..." 요약이 보이고, 누르면 대댓글 본문과 'Reply...' 가 펼쳐진다
    assert!(tall(&app).find("Parent comment").is_ok());
    assert!(tall(&app).find("First reply").is_err(), "replies should be collapsed by default");
    let _ = app.update(Message::ToggleThread("cm1".into()));
    assert!(tall(&app).find("First reply").is_ok());
    assert!(tall(&app).find("Reply...").is_ok());

    // 부모 댓글의 Reply 클릭 → 인앱 답글 입력창 열림
    apply(&mut app, vec![Message::StoryHover("s1".into(), true)]);
    let msgs = clicks(&app, "Reply");
    assert!(msgs.iter().any(|m| matches!(m, Message::StoryReplyStart(t, s) if t == "t1" && s == "s1")), "got {msgs:?}");
    apply(&mut app, msgs);
    let rep = app.story_reply.as_ref().expect("reply editor opened");
    assert_eq!(rep.parent_story_gid, "s1");
    assert_eq!(rep.parent_comment_gid, "cm1");
    assert!(tall(&app).find("Send reply").is_ok());

    // 대댓글에서 Reply 를 눌러도 1단계 중첩 규칙에 따라 부모 스레드(cm1)를 가리킨다
    apply(&mut app, vec![Message::StoryReplyCancel, Message::StoryReplyStart("t1".into(), "s2".into())]);
    let rep = app.story_reply.as_ref().expect("reply from child opens parent thread");
    assert_eq!(rep.parent_story_gid, "s1");
    assert_eq!(rep.parent_comment_gid, "cm1");

    // 내용 입력 후 전송 → story_reply 닫힘, 응답 Story 수신 시 스레드에 표시
    app.story_reply.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("Second reply");
    let msgs = clicks(&app, "Send reply");
    assert!(msgs.iter().any(|m| matches!(m, Message::StoryReplySubmit)), "got {msgs:?}");
    apply(&mut app, msgs);
    assert!(app.story_reply.is_none());
    let mut r2 = story("s4", "Sam", "Second reply", true);
    r2.comment_gid = Some("cm4".into());
    r2.anchor_gid = Some("cm1".into());
    apply(&mut app, vec![Message::CommentAdded("t1".into(), Some("cm1".into()), Ok(r2))]);
    assert!(tall(&app).find("Second reply").is_ok());

    // Newest 정렬에서 대댓글 응답에 anchor_gid 가 누락(None)되거나 작업 gid("t1")로 와도
    // 맨 위 최상위 댓글로 튀지 않고 부모 댓글(s1) 아래 스레드 자식으로 즉시 배치된다
    app.activity_oldest = false;
    apply(&mut app, vec![Message::StoryReplyStart("t1".into(), "s1".into())]);
    app.story_reply.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("Reply without anchor");
    apply(&mut app, vec![Message::StoryReplySubmit]);
    let mut r3 = story("s5", "Sam", "Reply without anchor", true);
    r3.comment_gid = Some("cm5".into());
    r3.anchor_gid = None;
    apply(&mut app, vec![Message::CommentAdded("t1".into(), Some("cm1".into()), Ok(r3))]);
    assert_eq!(app.details["t1"].stories.last().unwrap().anchor_gid.as_deref(), Some("cm1"));

    apply(&mut app, vec![Message::StoryReplyStart("t1".into(), "s1".into())]);
    app.story_reply.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("Reply with task anchor");
    apply(&mut app, vec![Message::StoryReplySubmit]);
    let mut r4 = story("s6", "Sam", "Reply with task anchor", true);
    r4.comment_gid = Some("cm6".into());
    r4.anchor_gid = Some("t1".into());
    apply(&mut app, vec![Message::CommentAdded("t1".into(), Some("cm1".into()), Ok(r4))]);
    assert_eq!(app.details["t1"].stories.last().unwrap().anchor_gid.as_deref(), Some("cm1"));

    {
        let mut ui = tall(&app);
        let later_b = ui.find("Later comment").expect("later top comment").bounds();
        let parent_b = ui.find("Parent comment").expect("parent comment").bounds();
        let r3_b = ui.find("Reply without anchor").expect("reply without anchor").bounds();
        let r4_b = ui.find("Reply with task anchor").expect("reply with task anchor").bounds();
        assert!(parent_b.y > later_b.y, "Newest 정렬에서 최신 최상위 댓글(Later comment)이 부모 댓글(Parent comment) 위여야 함");
        assert!(r3_b.y > parent_b.y && r3_b.x > parent_b.x, "대댓글이 부모 아래 들여쓰기 위치여야 함: parent={parent_b:?}, r3={r3_b:?}");
        assert!(r4_b.y > r3_b.y && r4_b.x > parent_b.x, "작업 gid anchor 응답도 부모 아래 들여쓰기 위치여야 함: r3={r3_b:?}, r4={r4_b:?}");
    }

    // 대댓글 수정/좋아요 응답(StoryUpdated)에 anchor_gid 가 누락돼도 기존 스레드 소속을 유지한다
    let mut patched = story("s6", "Sam", "Reply edited", true);
    patched.anchor_gid = None;
    patched.comment_gid = None;
    apply(&mut app, vec![Message::StoryUpdated("t1".into(), Ok(patched))]);
    let s6 = app.details["t1"].stories.iter().find(|s| s.gid == "s6").unwrap();
    assert_eq!(s6.anchor_gid.as_deref(), Some("cm1"));
    assert_eq!(s6.comment_gid.as_deref(), Some("cm6"));
}

#[test]
fn comment_edit_guards() {
    let mut app = comments_app();
    // 바꾸지 않고 저장하면 보내지 않는다(수정 표시도 붙지 않는다)
    apply(&mut app, vec![Message::StoryEditStart("t1".into(), "s1".into()), Message::StoryEditSave]);
    assert!(!app.details["t1"].stories[0].is_edited);
    // 방금 앱에서 작성한 평문 댓글(html_text 가 <body>…</body> 로 감싸져 옴)도 인앱에서 바로 수정된다
    let mut added = story("s3", "Sam", "매트릭 만으로는\n우선 엎그레이드를", true);
    added.html_text = "<body>매트릭 만으로는\n우선 엎그레이드를</body>".into();
    apply(&mut app, vec![Message::CommentAdded("t1".into(), None, Ok(added))]);
    assert!(!app.rich.contains_key("story:s3"));
    let _ = app.update(Message::StoryEditStart("t1".into(), "s3".into()));
    assert_eq!(app.story_edit.as_ref().expect("newly added plain comment editable").gid, "s3");
    app.story_edit = None;
    // 글자 그대로의 * 가 있는 평문 댓글도 plain_only 로 앱에서 안전하게 수정·저장된다(기울임 변환 안 함)
    app.details.get_mut("t1").unwrap().stories[0].text = "2 * 3 * 4".into();
    let _ = app.update(Message::StoryEditStart("t1".into(), "s1".into()));
    assert!(app.story_edit.as_ref().is_some_and(|e| e.plain_only));
    app.story_edit.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("2 * 3 * 5");
    let _ = app.update(Message::StoryEditSave);
    assert!(app.story_edit.is_none() && !app.rich.contains_key("story:s1") && app.details["t1"].stories[0].text == "2 * 3 * 5");
    // 표·이미지처럼 표시 문법으로 되돌릴 수 없는 리치 댓글만 웹으로 열고 토스트로 알린다
    let mut img = story("s4", "Sam", "img", true);
    img.html_text = "<body><img src=\"https://x/a.png\"/></body>".into();
    apply(&mut app, vec![Message::CommentAdded("t1".into(), None, Ok(img))]);
    let _ = app.update(Message::StoryEditStart("t1".into(), "s4".into()));
    assert!(app.story_edit.is_none() && app.toast.is_some());
}

#[test]
fn comment_hover_from_real_cursor() {
    // 실제 커서 이동(CursorMoved)으로 댓글에 들어가면 hover 메시지가 난다
    let app = comments_app();
    let mut ui = tall(&app);
    let b = ui.find("My note").expect("comment visible").bounds();
    ui.point_at(b.center());
    ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: b.center() })]);
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.iter().any(|m| matches!(m, Message::StoryHover(k, true) if k == "s1")), "got {msgs:?}");
}

#[test]
fn custom_status_dropdown_and_project_custom_field_columns() {
    use crate::ipc::{CustomField, CustomStatus, CustomStatusOption, EnumOption};
    let mut app = fixture();
    let cf = CustomField {
        gid: "cf1".into(),
        name: "Priority".into(),
        kind: "enum".into(),
        display_value: Some("High".into()),
        enum_color: Some("red".into()),
        enum_value_gid: Some("e1".into()),
        enum_options: vec![
            EnumOption { gid: "e1".into(), name: "High".into(), color: Some("red".into()), enabled: true },
            EnumOption { gid: "e2".into(), name: "Low".into(), color: Some("green".into()), enabled: true },
        ],
        enabled: true,
        ..Default::default()
    };
    let mut t = row("t1", "Bug fix");
    t.custom_status = Some(CustomStatus { gid: "st1".into(), name: "In Progress".into(), color: "yellow".into(), abbr: "P".into() });
    t.custom_fields = vec![cf.clone()];
    app.projects.insert(
        "p1".into(),
        TaskList {
            gid: "p1".into(),
            name: "APM".into(),
            sections: vec![Ref { gid: "s1".into(), name: "Active".into() }],
            tasks: vec![t.clone()],
            custom_field_settings: vec![cf],
            default_custom_type: Some(Ref { gid: "ct1".into(), name: "Jira".into() }),
            ..Default::default()
        },
    );
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "APM".into() }));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Priority").is_ok(), "project custom field column header");
        assert!(ui.find("High").is_ok(), "project custom field cell value");
        assert!(ui.find("Add Jira").is_ok(), "default custom type button label");
    }
    // 패널에서 커스텀 상태 드롭다운 열기 → 상태 변경
    let _ = app.update(Message::OpenTask("t1".into()));
    let mut d = TaskDetail { row: t, ..Default::default() };
    d.custom_status_options = vec![
        CustomStatusOption { gid: "st1".into(), name: "In Progress".into(), color: "yellow".into(), abbr: "P".into() },
        CustomStatusOption { gid: "st2".into(), name: "Resolved".into(), color: "green".into(), abbr: "R".into() },
    ];
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(d)));
    click(&mut app, "In Progress");
    assert!(app.custom_status_menu);
    click(&mut app, "Resolved");
    assert!(!app.custom_status_menu);
    assert_eq!(app.details["t1"].row.custom_status.as_ref().map(|s| s.name.as_str()), Some("Resolved"));
}

#[test]
fn project_overview_and_settings_shortcuts_modals() {
    use crate::ipc::{ProjectBrief, ProjectOverview, StatusUpdate, UserRef};
    let mut app = fixture();
    app.projects.insert("p1".into(), TaskList { gid: "p1".into(), name: "APM".into(), ..Default::default() });
    app.project_overviews.insert(
        "p1".into(),
        ProjectOverview {
            gid: "p1".into(),
            name: "APM".into(),
            owner: Some(UserRef { gid: "me".into(), name: "Sam".into(), photo: None }),
            brief: Some(ProjectBrief { text: "Core observability roadmap".into(), ..Default::default() }),
            status_updates: vec![StatusUpdate { status_type: "on_track".into(), title: "Week 47 update".into(), ..Default::default() }],
            ..Default::default()
        },
    );
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "APM".into() }));
    click(&mut app, "Overview");
    assert_eq!(app.tab().mode, crate::ListMode::Overview);
    {
        let mut ui = sim(&app);
        assert!(ui.find("Core observability roadmap").is_ok());
        assert!(ui.find("Week 47 update").is_ok());
    }
    // 인앱 설정·단축키 모달
    let _ = app.update(Message::ToggleSettings(true));
    assert!(app.settings_open);
    click(&mut app, "Dark");
    assert!(app.pal.dark);
    click(&mut app, "Keyboard shortcuts");
    assert!(app.shortcuts_open && !app.settings_open);
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(!app.shortcuts_open);
}

#[test]
fn due_picker_start_date_and_time_preset() {
    let mut app = fixture();
    let _ = app.update(Message::OpenDuePicker("t1".into(), crate::picker::Anchor::Row));
    let _ = app.update(Message::DuePickerMode(true));
    let _ = app.update(Message::SetStartDate("t1".into(), Some("2026-11-20".into())));
    assert_eq!(app.find_row("t1").unwrap().start_on.as_deref(), Some("2026-11-20"));
    let _ = app.update(Message::SetDue("t1".into(), Some("2026-11-25".into())));
    let _ = app.update(Message::OpenDuePicker("t1".into(), crate::picker::Anchor::Row));
    let _ = app.update(Message::DueTimePreset("t1".into(), "15:00"));
    assert!(app.find_row("t1").unwrap().due_at.is_some());
}

#[test]
fn rename_outside_click_commits_and_exits_without_new_row() {
    let mut app = fixture();
    let _ = app.update(Message::StartRename("t1".into()));
    assert!(app.renaming.is_some());
    // 입력창 내부 클릭(포커스 유지)은 편집 상태를 유지한다
    let _ = app.update(Message::RenameFocusChecked(true));
    assert!(app.renaming.is_some());
    // 이름 변경 후 외부 클릭(포커스 해제) 시 저장·편집 해제하되 아래에 새 작업 줄은 열지 않는다
    let _ = app.update(Message::RenameEdited("Write spec v3".into()));
    let _ = app.update(Message::RenameFocusChecked(false));
    assert!(app.renaming.is_none());
    assert_eq!(app.find_row("t1").unwrap().name, "Write spec v3");
    assert!(app.adding.is_none(), "outside click must not open a new task row");
    // 변경 없이 외부 클릭해도 편집이 깔끔히 해제된다
    let _ = app.update(Message::StartRename("t1".into()));
    let _ = app.update(Message::RenameFocusChecked(false));
    assert!(app.renaming.is_none());
    assert_eq!(app.find_row("t1").unwrap().name, "Write spec v3");
}

#[test]
fn section_rename_outside_click_exits_and_saves_when_changed() {
    let mut app = fixture();
    let _ = app.update(Message::StartRenameSection("s1".into()));
    assert!(app.renaming_section.is_some());
    let _ = app.update(Message::SectionRenameFocusChecked(true));
    assert!(app.renaming_section.is_some());
    let _ = app.update(Message::SectionRenameEdited("In progress".into()));
    let _ = app.update(Message::SectionRenameFocusChecked(false));
    assert!(app.renaming_section.is_none());
    assert_eq!(app.my_tasks.as_ref().unwrap().sections[0].name, "In progress");
}

/// 글자를 치고 결과가 오기 전에 Enter 를 누르면, 이전 검색어의 목록에서 고르지 않고 새 결과가 온 뒤에 고른다.
/// (옛 목록의 첫 사람이 담당자가 되거나, 엉뚱한 사람이 협업자로 붙거나, 다른 사람이 멘션되지 않게)
#[test]
fn enter_before_results_arrive_waits_for_the_results_of_what_was_typed() {
    use crate::ipc::{Typeahead, TypeaheadUser};
    let user = |gid: &str, name: &str| TypeaheadUser { gid: gid.into(), name: name.into(), ..Default::default() };
    let users = |v: &[(&str, &str)]| Typeahead { users: v.iter().map(|(g, n)| user(g, n)).collect(), ..Default::default() };

    // 담당자 고르기
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let before = app.find_row("t1").unwrap().assignee.as_ref().map(|u| u.gid.clone());
    let _ = app.update(Message::OpenAssigneePicker("t1".into()));
    let seq = app.assignee_picker.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::AssigneeResults(seq, Ok(users(&[("u1", "Aiden"), ("u2", "David")]))));
    let _ = app.update(Message::AssigneeQuery("dav".into()));
    let _ = app.update(Message::AssigneeSubmit);
    assert!(app.assignee_picker.is_some(), "Enter while the lookup is in flight must not pick yet");
    assert_eq!(app.find_row("t1").unwrap().assignee.as_ref().map(|u| u.gid.clone()), before, "nobody from the old list gets assigned");
    // 늦게 온 옛 조회 결과는 무시된다
    let _ = app.update(Message::AssigneeResults(seq, Ok(users(&[("u9", "Stale")]))));
    assert!(app.assignee_picker.is_some());
    let seq = app.assignee_picker.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::AssigneeResults(seq, Ok(users(&[("u2", "David")]))));
    assert!(app.assignee_picker.is_none(), "the pending Enter picks once the right results are in");
    assert_eq!(app.find_row("t1").unwrap().assignee.as_ref().map(|u| u.gid.as_str()), Some("u2"));

    // 더 치면 기다리던 Enter 는 취소된다. 조회가 실패하면 아무도 고르지 않고 옛 목록도 지운다.
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::OpenAssigneePicker("t1".into()));
    let seq = app.assignee_picker.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::AssigneeResults(seq, Ok(users(&[("u1", "Aiden")]))));
    let _ = app.update(Message::AssigneeQuery("d".into()));
    let _ = app.update(Message::AssigneeSubmit);
    let _ = app.update(Message::AssigneeQuery("da".into()));
    let seq = app.assignee_picker.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::AssigneeResults(seq, Ok(users(&[("u2", "David")]))));
    assert!(app.assignee_picker.is_some(), "typing again cancels the pending Enter");
    let _ = app.update(Message::AssigneeQuery("dax".into()));
    let _ = app.update(Message::AssigneeSubmit);
    let seq = app.assignee_picker.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::AssigneeResults(seq, Err("offline".into())));
    assert!(app.assignee_picker.as_ref().is_some_and(|p| p.results.is_none()), "a failed lookup picks nobody and drops the old list");

    // 패널 고르기(협업자)
    let mut app = with_pane("default_task");
    let _ = app.update(Message::OpenPanePicker(crate::PickKind::Followers));
    let seq = app.pane_picker.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::PanePickerResults(seq, Ok(users(&[("u1", "Aiden"), ("u2", "David")]))));
    let _ = app.update(Message::PanePickerQuery("dav".into()));
    let waited = app.update(Message::PanePickerSubmit);
    // 고르면 고르기가 닫히고 추가 요청이 나간다 — 조회 중에는 둘 다 일어나지 않는다
    assert!(app.pane_picker.is_some() && waited.units() == 0, "nobody from the old list is added");
    let seq = app.pane_picker.as_ref().unwrap().seq_for_test();
    let added = app.update(Message::PanePickerResults(seq, Ok(users(&[("u2", "David")]))));
    assert!(app.pane_picker.is_none() && added.units() > 0, "the pending Enter adds the person that was typed");

    // 멘션
    let mut app = with_pane("default_task");
    let _ = app.update(Message::InsertAt);
    let seq = app.mention.as_ref().unwrap().seq_for_test();
    assert!(app.mention.as_ref().unwrap().waiting());
    let _ = app.update(Message::MentionResults(seq, Ok(users(&[("u1", "Aiden")]))));
    assert!(!app.mention.as_ref().unwrap().waiting());
    let typed: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::COMMENT_ID)).expect("comment editor");
        ui.typewrite("Al");
        ui.into_messages().collect()
    };
    apply(&mut app, typed);
    assert_eq!(app.mention.as_ref().map(|m| m.query.as_str()), Some("Al"));
    assert!(app.mention.as_ref().unwrap().waiting(), "the list on screen is still the one for the old query");
    let msgs: Vec<Message> = {
        let mut ui = sim(&app);
        ui.click(iced::widget::Id::new(pane::COMMENT_ID)).expect("comment editor");
        ui.tap_key(Key::Named(Named::Enter));
        ui.into_messages().collect()
    };
    assert!(msgs.iter().any(|m| matches!(m, Message::MentionPickWhenReady)), "Enter during the lookup waits: {msgs:?}");
    assert!(!msgs.iter().any(|m| matches!(m, Message::PickMention(..))), "and does not pick from the old list: {msgs:?}");
    apply(&mut app, msgs);
    assert_eq!(app.mention.as_ref().map(|m| m.query.as_str()), Some("Al"));
    let seq = app.mention.as_ref().unwrap().seq_for_test();
    let _ = app.update(Message::MentionResults(seq, Ok(users(&[("u7", "Alvin")]))));
    let d = app.draft.as_ref().unwrap();
    assert_eq!(d.comment.text().trim_end(), "@Alvin");
    assert_eq!(d.mentions, vec![("Alvin".to_string(), "u7".to_string())]);
}

#[test]
fn assignee_picker_arrow_keys_navigate_popup_not_task_list() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::OpenAssigneePicker("t1".into()));
    let seq = app.assignee_picker.as_ref().unwrap().seq_for_test();
    let users = vec![
        crate::ipc::TypeaheadUser { gid: "u1".into(), name: "Aiden".into(), email: Some("aiden@example.com".into()), photo: None },
        crate::ipc::TypeaheadUser { gid: "u2".into(), name: "David".into(), email: Some("david@example.com".into()), photo: None },
    ];
    let _ = app.update(Message::AssigneeResults(seq, Ok(crate::ipc::Typeahead { users, ..Default::default() })));
    // 아래 방향키를 눌러도 좌측 태스크 목록 선택(t1)과 패널이 이동하지 않고 피커 내부 항목만 이동한다
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    assert_eq!(app.tab().selected.as_deref(), Some("t1"));
    assert_eq!(app.tab().pane.as_deref(), Some("t1"));
    assert_eq!(app.assignee_picker.as_ref().unwrap().selected, 1);
    // Enter 로 선택된 담당자(둘째 줄 — 검색어가 비면 "나"가 맨 앞에 온다)가 바로 배정된다
    let second = app.assignee_picker.as_ref().unwrap().results.as_ref().unwrap()[1].gid.clone();
    let _ = app.update(Message::AssigneeSubmit);
    assert!(app.assignee_picker.is_none());
    assert_eq!(app.find_row("t1").unwrap().assignee.as_ref().map(|u| u.gid.clone()), Some(second));
}

#[test]
fn pane_picker_arrow_keys_do_not_move_task_list() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let detail = TaskDetail { row: row("t1", "Write spec"), ..Default::default() };
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(detail)));
    let _ = app.update(Message::OpenPanePicker(crate::PickKind::Projects));
    let res = crate::ipc::Typeahead {
        projects: vec![
            crate::ipc::ProjectRef { gid: "p1".into(), name: "Alpha".into(), color: None, icon: None },
            crate::ipc::ProjectRef { gid: "p2".into(), name: "Beta".into(), color: None, icon: None },
        ],
        ..Default::default()
    };
    let _ = app.update(Message::PanePickerResults(app.pane_picker.as_ref().unwrap().seq_for_test(), Ok(res)));
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    assert_eq!(app.tab().selected.as_deref(), Some("t1"));
    assert_eq!(app.tab().pane.as_deref(), Some("t1"));
    assert_eq!(app.pane_picker.as_ref().unwrap().selected, 1);
}

fn assert_scroll_preserved_on_pane_toggle_at(
    app: &mut App,
    width: f32,
    height: f32,
    anchor_label: &str,
    scroll_over_label: &str,
    task_gid: &str,
    expect_horizontal_switch: bool,
) {
    use iced_test::core::{Event, Font, Size, clipboard, mouse, renderer::Headless, widget};
    use iced_test::futures::futures::executor;
    use iced_test::renderer::Renderer;
    use iced_test::runtime::{UserInterface, user_interface};
    use iced_test::selector::Selector;

    let size = Size::new(width, height);
    app.width = size.width;
    let mut renderer = executor::block_on(Renderer::new(
        Font::with_name("Fira Sans"),
        iced::Settings::default().default_text_size,
        std::env::var("ICED_TEST_BACKEND").ok().as_deref(),
    ))
    .expect("headless renderer");

    let find_box = |ui: &mut UserInterface<'_, Message, iced::Theme, Renderer>, renderer: &Renderer, label: &str| {
        use widget::Operation;
        let mut op = Selector::find(label);
        ui.operate(renderer, &mut widget::operation::black_box(&mut op));
        match op.finish() {
            widget::operation::Outcome::Some(Some(found)) => found.visible_bounds().expect("visible bounds"),
            _ => panic!("selector not found: {label}"),
        }
    };

    if expect_horizontal_switch {
        let l = app.current_list().expect("list").clone();
        let (_, _, scroll_w) = list::layout_probe(app, &l, list::Kind::Project);
        assert!(scroll_w.is_none(), "expected no horizontal scroll before opening pane, got {scroll_w:?}");
    }

    let mut ui = UserInterface::build(shell::view(app), size, user_interface::Cache::default(), &mut renderer);
    let y_before = find_box(&mut ui, &renderer, anchor_label).y;
    let cursor_pos = find_box(&mut ui, &renderer, scroll_over_label).center();

    // 좌측 목록을 아래로 스크롤한다
    let mut msgs = Vec::new();
    let mut clip = clipboard::Null;
    let _ = ui.update(
        &[Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -320.0 } })],
        mouse::Cursor::Available(cursor_pos),
        &mut renderer,
        &mut clip,
        &mut msgs,
    );
    let cache = ui.into_cache();
    let mut ui = UserInterface::build(shell::view(app), size, cache, &mut renderer);
    let y_scrolled = find_box(&mut ui, &renderer, anchor_label).y;
    assert!(y_scrolled < y_before - 100.0, "expected scroll down: before={y_before}, scrolled={y_scrolled}");

    // 닫혀 있던 우측 상세 패널을 열어도 좌측 목록 스크롤 위치가 최상단으로 초기화되지 않는다
    let cache = ui.into_cache();
    let _ = app.update(Message::OpenTask(task_gid.into()));
    if expect_horizontal_switch {
        let l = app.current_list().expect("list").clone();
        let (_, _, scroll_w) = list::layout_probe(app, &l, list::Kind::Project);
        assert!(scroll_w.is_some(), "expected horizontal scroll after opening pane");
    }
    let mut ui = UserInterface::build(shell::view(app), size, cache, &mut renderer);
    let y_opened = find_box(&mut ui, &renderer, anchor_label).y;
    assert!((y_opened - y_scrolled).abs() < 1.0, "opening pane reset scroll: scrolled={y_scrolled}, opened={y_opened}");

    // 우측 상세 패널을 다시 닫아도 스크롤 위치가 유지된다
    let cache = ui.into_cache();
    let _ = app.update(Message::ClosePane);
    if expect_horizontal_switch {
        let l = app.current_list().expect("list").clone();
        let (_, _, scroll_w) = list::layout_probe(app, &l, list::Kind::Project);
        assert!(scroll_w.is_none(), "expected no horizontal scroll after closing pane, got {scroll_w:?}");
    }
    let mut ui = UserInterface::build(shell::view(app), size, cache, &mut renderer);
    let y_closed = find_box(&mut ui, &renderer, anchor_label).y;
    assert!((y_closed - y_scrolled).abs() < 1.0, "closing pane reset scroll: scrolled={y_scrolled}, closed={y_closed}");
}

fn assert_scroll_preserved_on_pane_toggle(app: &mut App, anchor_label: &str, scroll_over_label: &str, task_gid: &str) {
    assert_scroll_preserved_on_pane_toggle_at(app, 1920.0, 900.0, anchor_label, scroll_over_label, task_gid, false);
}

#[test]
fn opening_and_closing_pane_preserves_list_scroll() {
    let mut app = fixture();
    app.my_tasks.as_mut().unwrap().tasks = (0..40).map(|i| row(&format!("t{i:02}"), &format!("Task {i:02}"))).collect();
    assert_scroll_preserved_on_pane_toggle(&mut app, "Task 12", "Task 05", "t12");

    // 프로젝트 목록에서도 동일하게 스크롤 위치가 유지된다
    let mut app = fixture();
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "Proj".into() }));
    app.projects.insert(
        "p1".into(),
        TaskList {
            gid: "p1".into(),
            name: "Proj".into(),
            sections: vec![Ref { gid: "s1".into(), name: "Sec".into() }],
            tasks: (0..40).map(|i| row(&format!("pt{i:02}"), &format!("Proj task {i:02}"))).collect(),
            ..Default::default()
        },
    );
    assert_scroll_preserved_on_pane_toggle(&mut app, "Proj task 12", "Proj task 05", "pt12");

    // 1280px 창 + 커스텀 필드 3개 프로젝트: 상세 패널 여닫을 때 scroll_table_w 가 None -> Some -> None 으로 바뀌어도 세로 스크롤이 유지된다
    let mut app = fixture();
    let _ = app.update(Message::Navigate(Page::Project { gid: "p2".into(), name: "CF Proj".into() }));
    app.projects.insert(
        "p2".into(),
        TaskList {
            gid: "p2".into(),
            name: "CF Proj".into(),
            sections: vec![Ref { gid: "s1".into(), name: "Sec".into() }],
            custom_field_settings: (0..3)
                .map(|i| crate::ipc::CustomField {
                    gid: format!("cf{i}"),
                    name: format!("필드 {i}"),
                    kind: "text".into(),
                    ..Default::default()
                })
                .collect(),
            tasks: (0..40).map(|i| row(&format!("ct{i:02}"), &format!("CF task {i:02}"))).collect(),
            ..Default::default()
        },
    );
    assert_scroll_preserved_on_pane_toggle_at(&mut app, 1280.0, 900.0, "CF task 12", "CF task 05", "ct01", true);
}

#[test]
fn details_button_keeps_full_width_with_long_korean_row() {
    use iced_test::core::{Font, Size, renderer::Headless, widget};
    use iced_test::futures::futures::executor;
    use iced_test::renderer::Renderer;
    use iced_test::runtime::{UserInterface, user_interface};
    use iced_test::selector::Selector;

    let mut renderer = executor::block_on(Renderer::new(
        Font::with_name("Fira Sans"),
        iced::Settings::default().default_text_size,
        std::env::var("ICED_TEST_BACKEND").ok().as_deref(),
    ))
    .expect("headless renderer");

    for width in [1280.0f32, 1400.0, 1600.0] {
        let mut app = fixture();
        app.width = width;
        let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "APM 독립 프로젝트".into() }));
        let mut task = row("t_long", "토큰관리 - apm 서버에서 등록, 삭제를 지원하기 위한 매우 긴 한국어 작업 제목");
        task.parent = Some(Ref { gid: "parent1".into(), name: "클라라 서버와의 자연스러운 통합을 위한 상위 작업".into() });
        task.num_likes = 3;
        task.num_subtasks = 4;
        task.section_gid = Some("s1".into());
        app.counts.insert(
            "t_long".into(),
            crate::ipc::Counts { comments: 15, attachments: 2, open_subtasks: 4, cover_image: String::new() },
        );
        let proj = TaskList {
            gid: "p1".into(),
            name: "APM 독립 프로젝트".into(),
            sections: vec![Ref { gid: "s1".into(), name: "설치".into() }],
            tasks: vec![task],
            ..Default::default()
        };
        app.projects.insert("p1".into(), proj.clone());
        let _ = app.update(Message::OpenTask("t_long".into()));
        app.hovered = Some("t_long".into());

        let (name_w, _, _) = list::layout_probe(&app, &proj, list::Kind::Project);
        let size = Size::new(width, 900.0);
        let mut ui = UserInterface::build(shell::view(&app), size, user_interface::Cache::default(), &mut renderer);

        use widget::Operation;
        let mut op = Selector::find(widget::Id::from("details-btn-t_long"));
        ui.operate(&renderer, &mut widget::operation::black_box(&mut op));
        let bounds = match op.finish() {
            widget::operation::Outcome::Some(Some(found)) => found.visible_bounds().expect("details btn bounds"),
            _ => panic!("width {width}: details-btn-t_long not found"),
        };
        assert!((bounds.width - 24.0).abs() <= 0.5, "width {width}: details button width {} != 24.0", bounds.width);
        let name_col_right = (shell::panel_w(&app) + 1.0) + 24.0 + name_w;
        assert!(
            bounds.x + bounds.width <= name_col_right + 0.5,
            "width {width}: details button right {} overflows name col right {name_col_right}",
            bounds.x + bounds.width
        );
    }
}

#[test]
fn list_scrollbars_stay_in_viewport_and_sync_horizontal_scroll() {
    use iced_test::core::{Event, Font, Rectangle, Size, Vector, clipboard, mouse, renderer::Headless, widget};
    use iced_test::futures::futures::executor;
    use iced_test::renderer::Renderer;
    use iced_test::runtime::{UserInterface, user_interface};

    struct FindScrollable {
        target: widget::Id,
        found: Option<(Rectangle, Rectangle, Vector)>,
    }
    impl widget::Operation<()> for FindScrollable {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation<()>)) {
            operate(self);
        }
        fn scrollable(
            &mut self,
            id: Option<&widget::Id>,
            bounds: Rectangle,
            content_bounds: Rectangle,
            translation: Vector,
            _state: &mut dyn widget::operation::Scrollable,
        ) {
            if id == Some(&self.target) {
                self.found = Some((bounds, content_bounds, translation));
            }
        }
    }

    let mut app = fixture();
    let size = Size::new(1280.0, 900.0);
    app.width = size.width;
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "CF Proj".into() }));
    let proj = TaskList {
        gid: "p1".into(),
        name: "CF Proj".into(),
        sections: vec![Ref { gid: "s1".into(), name: "Sec".into() }],
        custom_field_settings: (0..3)
            .map(|i| crate::ipc::CustomField {
                gid: format!("cf{i}"),
                name: format!("필드 {i}"),
                kind: "text".into(),
                ..Default::default()
            })
            .collect(),
        tasks: (0..40).map(|i| row(&format!("t{i:02}"), &format!("Task {i:02}"))).collect(),
        ..Default::default()
    };
    app.projects.insert("p1".into(), proj.clone());
    app.details.insert(
        "t01".into(),
        TaskDetail {
            row: row("t01", "Task 01"),
            notes: "body".into(),
            ..Default::default()
        },
    );
    let _ = app.update(Message::OpenTask("t01".into()));

    let (_, _, scroll_w) = list::layout_probe(&app, &proj, list::Kind::Project);
    assert!(scroll_w.is_some(), "expected horizontal scroll mode at 1280px with 3 CFs and open pane");

    let mut renderer = executor::block_on(Renderer::new(
        Font::with_name("Fira Sans"),
        iced::Settings::default().default_text_size,
        std::env::var("ICED_TEST_BACKEND").ok().as_deref(),
    ))
    .expect("headless renderer");

    let query = |ui: &mut UserInterface<'_, Message, iced::Theme, Renderer>, renderer: &Renderer, id: &'static str| {
        let mut op = FindScrollable { target: widget::Id::new(id), found: None };
        ui.operate(renderer, &mut widget::operation::black_box(&mut op));
        op.found.unwrap_or_else(|| panic!("scrollable not found: {id}"))
    };

    let mut ui = UserInterface::build(shell::view(&app), size, user_interface::Cache::default(), &mut renderer);
    let (body_bounds, body_content, _) = query(&mut ui, &renderer, list::LIST_BODY_SCROLL_ID);
    let (_, _, _) = query(&mut ui, &renderer, list::LIST_HEAD_SCROLL_ID);
    let (pane_bounds, _, _) = query(&mut ui, &renderer, pane::PANE_SCROLL_ID);

    let avail = list::avail_table_width(&app);
    assert!(body_bounds.width <= avail + 1.0, "body bounds {} exceed avail {avail}", body_bounds.width);
    assert!(body_content.width > body_bounds.width, "expected horizontal overflow: {} <= {}", body_content.width, body_bounds.width);
    assert!(body_content.height > body_bounds.height, "expected vertical overflow: {} <= {}", body_content.height, body_bounds.height);
    assert!(pane_bounds.width <= shell::pane_w(&app) + 1.0, "pane bounds {} exceed pane_w {}", pane_bounds.width, shell::pane_w(&app));

    // 가로 스크롤 시 ListBodyScrolled 가 발생하고 app.list_scroll_x 가 갱신되며 head 오프셋 동기화 Task 를 돌려준다
    let mut msgs = Vec::new();
    let mut clip = clipboard::Null;
    let _ = ui.update(
        &[Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Pixels { x: -120.0, y: 0.0 } })],
        mouse::Cursor::Available(body_bounds.center()),
        &mut renderer,
        &mut clip,
        &mut msgs,
    );
    let scrolled_msg = msgs.into_iter().find(|m| matches!(m, Message::ListBodyScrolled(_))).expect("expected ListBodyScrolled");
    let cache = ui.into_cache();
    let task = app.update(scrolled_msg);
    assert!(app.list_scroll_x > 50.0, "expected list_scroll_x > 50, got {}", app.list_scroll_x);
    assert!(task.units() > 0, "expected scroll_to task for head sync");

    // head 에 동기화 scroll_to 를 적용하면 head 와 body 의 x 오프셋이 일치한다
    let mut ui = UserInterface::build(shell::view(&app), size, cache, &mut renderer);
    let target_x = app.list_scroll_x;
    struct SyncX {
        target: widget::Id,
        x: f32,
    }
    impl widget::Operation<()> for SyncX {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation<()>)) {
            operate(self);
        }
        fn scrollable(
            &mut self,
            id: Option<&widget::Id>,
            _bounds: Rectangle,
            _content_bounds: Rectangle,
            _translation: Vector,
            state: &mut dyn widget::operation::Scrollable,
        ) {
            if id == Some(&self.target) {
                state.scroll_to(widget::operation::scrollable::AbsoluteOffset { x: Some(self.x), y: None });
            }
        }
    }
    let mut sync_op = SyncX { target: widget::Id::new(list::LIST_HEAD_SCROLL_ID), x: target_x };
    ui.operate(&renderer, &mut widget::operation::black_box(&mut sync_op));
    let (_, _, head_tr) = query(&mut ui, &renderer, list::LIST_HEAD_SCROLL_ID);
    let (_, _, body_tr) = query(&mut ui, &renderer, list::LIST_BODY_SCROLL_ID);
    assert!((head_tr.x - body_tr.x).abs() < 1.0, "head x {} != body x {}", head_tr.x, body_tr.x);
}

#[test]
fn opening_and_closing_pane_preserves_inbox_scroll() {
    let mut app = fixture();
    let _ = app.update(Message::Navigate(Page::Inbox));
    app.inbox = Some(
        (0..25)
            .map(|i| crate::ipc::Notification {
                gid: format!("n{i:02}"),
                created_at: "2026-11-25T09:00:00Z".into(),
                story_text: format!("Inbox item {i:02}"),
                work_objects: vec![crate::ipc::WorkObject {
                    gid: format!("t{i:02}"),
                    name: format!("Inbox task {i:02}"),
                    resource_type: "task".into(),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
    );
    assert_scroll_preserved_on_pane_toggle(&mut app, "Inbox task 06", "Inbox task 02", "t06");
}

#[test]
fn comment_composer_keeps_focus_across_active_transitions() {
    use iced::advanced::widget;
    use iced::{Event, Font, Size, mouse};
    use iced_test::core::clipboard;
    use iced_test::core::renderer::Headless as _;
    use iced_test::futures::futures::executor;
    use iced_test::renderer::Renderer;
    use iced_test::runtime::{UserInterface, user_interface};
    use iced_test::selector::Selector;

    let mut app = with_pane("default_task");
    let size = Size::new(1600.0, 1000.0);
    app.width = size.width;
    let mut renderer = executor::block_on(Renderer::new(
        Font::with_name("Fira Sans"),
        iced::Settings::default().default_text_size,
        std::env::var("ICED_TEST_BACKEND").ok().as_deref(),
    ))
    .expect("headless renderer");

    let is_focused = |ui: &mut UserInterface<'_, Message, iced::Theme, Renderer>, renderer: &Renderer| {
        use widget::Operation;
        let mut op = iced::advanced::widget::operation::focusable::is_focused(widget::Id::new(pane::COMMENT_ID));
        ui.operate(renderer, &mut widget::operation::black_box(&mut op));
        match op.finish() {
            widget::operation::Outcome::Some(v) => v,
            other => panic!("unexpected is_focused outcome: {other:?}"),
        }
    };

    let find_comment = |ui: &mut UserInterface<'_, Message, iced::Theme, Renderer>, renderer: &Renderer| {
        use widget::Operation;
        let mut op = Selector::find(widget::Id::new(pane::COMMENT_ID));
        ui.operate(renderer, &mut widget::operation::black_box(&mut op));
        match op.finish() {
            widget::operation::Outcome::Some(Some(found)) => found.visible_bounds().expect("comment bounds"),
            _ => panic!("comment editor not found"),
        }
    };

    let mut clip = clipboard::Null;
    let mut ui = UserInterface::build(shell::view(&app), size, user_interface::Cache::default(), &mut renderer);
    let pos = find_comment(&mut ui, &renderer).center();

    // 1. 댓글 입력창 클릭 → 포커스 획득
    let mut msgs = Vec::new();
    let _ = ui.update(
        &[
            Event::Mouse(mouse::Event::CursorMoved { position: pos }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(pos),
        &mut renderer,
        &mut clip,
        &mut msgs,
    );
    let cache = ui.into_cache();
    apply(&mut app, msgs);
    let mut ui = UserInterface::build(shell::view(&app), size, cache, &mut renderer);
    assert!(is_focused(&mut ui, &renderer), "clicked comment editor must be focused");

    let press_char = |ch: &str, code: keyboard::key::Code| {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character(ch.into()),
            modified_key: Key::Character(ch.into()),
            physical_key: keyboard::key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: Some(ch.into()),
            repeat: false,
        })
    };
    let press_bs = || {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Backspace),
            modified_key: Key::Named(Named::Backspace),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Backspace),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    };

    // 2. 첫 글자 'd' 입력 (active: false -> true) 후 재빌드해도 포커스 유지, 클릭 없이 'f' 연속 입력 가능
    let mut msgs = Vec::new();
    let _ = ui.update(&[press_char("d", keyboard::key::Code::KeyD)], mouse::Cursor::Available(pos), &mut renderer, &mut clip, &mut msgs);
    let cache = ui.into_cache();
    apply(&mut app, msgs);
    assert_eq!(app.draft.as_ref().unwrap().comment.text().trim_end(), "d");
    let mut ui = UserInterface::build(shell::view(&app), size, cache, &mut renderer);
    assert!(is_focused(&mut ui, &renderer), "comment editor lost focus after typing first char 'd'");

    let mut msgs = Vec::new();
    let _ = ui.update(&[press_char("f", keyboard::key::Code::KeyF)], mouse::Cursor::Available(pos), &mut renderer, &mut clip, &mut msgs);
    let cache = ui.into_cache();
    apply(&mut app, msgs);
    assert_eq!(app.draft.as_ref().unwrap().comment.text().trim_end(), "df");
    let mut ui = UserInterface::build(shell::view(&app), size, cache, &mut renderer);
    assert!(is_focused(&mut ui, &renderer), "comment editor lost focus after second char 'f'");

    // 3. 백스페이스로 모두 제거 (active: true -> false) 후 재빌드해도 포커스 유지, 클릭 없이 바로 재입력 가능
    for expected in ["d", ""] {
        let mut msgs = Vec::new();
        let _ = ui.update(&[press_bs()], mouse::Cursor::Available(pos), &mut renderer, &mut clip, &mut msgs);
        let cache = ui.into_cache();
        apply(&mut app, msgs);
        assert_eq!(app.draft.as_ref().unwrap().comment.text().trim_end(), expected);
        ui = UserInterface::build(shell::view(&app), size, cache, &mut renderer);
        assert!(is_focused(&mut ui, &renderer), "comment editor lost focus after Backspace (remaining={expected:?})");
    }

    let mut msgs = Vec::new();
    let _ = ui.update(&[press_char("a", keyboard::key::Code::KeyA)], mouse::Cursor::Available(pos), &mut renderer, &mut clip, &mut msgs);
    let cache = ui.into_cache();
    apply(&mut app, msgs);
    assert_eq!(app.draft.as_ref().unwrap().comment.text().trim_end(), "a");
    let mut ui = UserInterface::build(shell::view(&app), size, cache, &mut renderer);
    assert!(is_focused(&mut ui, &renderer), "comment editor lost focus after re-typing 'a'");
}

#[test]
fn story_menu_stop_notifications_in_app_and_fallback() {
    let mut app = comments_app();
    app.me = Some(crate::ipc::Me { gid: "u1".into(), name: "Me".into(), ..Default::default() });
    if let Some(d) = app.details.get_mut("t1") {
        d.row.followers = vec![
            crate::ipc::UserRef { gid: "u1".into(), name: "Me".into(), photo: None },
            crate::ipc::UserRef { gid: "u2".into(), name: "Bob".into(), photo: None },
        ];
    }
    apply(&mut app, vec![Message::StoryHover("s1".into(), true), Message::StoryMenu(Some("s1".into()))]);
    let msgs = clicks(&app, "Stop notifications");
    assert!(msgs.iter().any(|m| matches!(m, Message::StopNotifications(t) if t == "t1")), "got {msgs:?}");
    apply(&mut app, msgs);
    assert!(app.story_menu.is_none());
    assert_eq!(app.details["t1"].row.followers.len(), 1);
    assert_eq!(app.details["t1"].row.followers[0].gid, "u2");
    assert_eq!(app.toast.as_deref(), Some("Stopped notifications for this task"));

    // 한국어 토스트 확인
    app.lang = crate::i18n::Lang::Ko;
    let _ = app.update(Message::StopNotifications("t1".into()));
    assert_eq!(app.toast.as_deref(), Some("이 작업의 알림을 껐습니다"));

    // app.me 가 없으면 기존 OpenUrl 폴백
    app.me = None;
    apply(&mut app, vec![Message::StoryHover("s1".into(), true), Message::StoryMenu(Some("s1".into()))]);
    let msgs = clicks(&app, "알림 끄기");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenUrl(u) if u.ends_with("/s1"))), "got {msgs:?}");
}

#[test]
fn pane_attachment_asana_opens_locally_and_external_falls_back() {
    let mut app = with_pane("default_task");
    if let Some(d) = app.details.get_mut("t1") {
        d.attachments = vec![
            crate::ipc::Attachment { gid: "a1".into(), name: "spec.txt".into(), host: "asana".into(), view_url: "https://app.asana.com/0/0".into(), size: 1024, ..Default::default() },
            crate::ipc::Attachment { gid: "a2".into(), name: "slides.txt".into(), host: "dropbox".into(), view_url: "https://app.asana.com/0/1".into(), size: 0, ..Default::default() },
        ];
    }
    let msgs = press(&app, "spec.txt");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::OpenAttachment(g, n, u) if g == "a1" && n == "spec.txt" && u == "https://app.asana.com/0/0")),
        "got {msgs:?}"
    );
    let msgs = press(&app, "slides.txt");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenUrl(u) if u == "https://app.asana.com/0/1")), "got {msgs:?}");

    // 실패 시 브라우저 폴백 및 파일명 정제 확인
    let _ = app.update(Message::AttachmentOpened("https://app.asana.com/0/0".into(), Err("422".into())));
    let safe = crate::ipc::sanitize_attachment_name("a/b/spec.txt");
    assert!(!safe.contains('/') && !safe.contains(".."), "unsafe={safe:?}");
}

#[test]
fn new_project_dialog_entry_points_and_submit() {
    let mut app = fixture();
    app.sidebar.teams = vec![
        crate::ipc::Ref { gid: "tm1".into(), name: "Product".into() },
        crate::ipc::Ref { gid: "tm2".into(), name: "Marketing".into() },
    ];

    // 1. Create > Project 진입점
    let _ = app.update(Message::ShellMenu(Some(crate::ShellMenu::Create)));
    let msgs = clicks(&app, "Project");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::NewProject, g) if g.is_empty())), "got {msgs:?}");

    // 2. 사이드바 Work + > New project 진입점
    let _ = app.update(Message::ShellMenu(Some(crate::ShellMenu::WorkPlus)));
    let msgs = clicks(&app, "New project");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::NewProject, g) if g.is_empty())), "got {msgs:?}");

    // 3. 홈 Create project 진입점 (열려 있던 사이드바 메뉴를 닫고 이동)
    let _ = app.update(Message::ShellMenu(None));
    let _ = app.update(Message::Navigate(Page::Home));
    let msgs = clicks(&app, "Create project");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::NewProject, g) if g.is_empty())), "got {msgs:?}");

    // 4. 다이얼로그 열기: 첫 팀이 기본 선택되어야 한다
    let _ = app.update(Message::OpenDialog(crate::dialogs::Kind::NewProject, String::new()));
    let d = app.dialog.as_ref().expect("dialog should be open");
    assert_eq!(d.kind, crate::dialogs::Kind::NewProject);
    assert_eq!(d.team_gid.as_deref(), Some("tm1"));
    assert_eq!(d.default_view, "list");
    assert_eq!(d.privacy, "public_to_workspace");

    // 5. 입력값 변경(이름·팀·기본 보기·공개 범위)
    let _ = app.update(Message::DialogName("Q1 Roadmap".into()));
    let _ = app.update(Message::DialogTeam("tm2".into()));
    let _ = app.update(Message::DialogDefaultView("board"));
    let _ = app.update(Message::DialogPrivacy("private_to_team"));
    let d = app.dialog.as_ref().unwrap();
    assert_eq!(d.name, "Q1 Roadmap");
    assert_eq!(d.team_gid.as_deref(), Some("tm2"));
    assert_eq!(d.default_view, "board");
    assert_eq!(d.privacy, "private_to_team");

    // 6. 생성 완료 → 다이얼로그 닫힘 + 새 프로젝트 페이지 이동 + 기본 보기 적용
    let _ = app.update(Message::DialogDone(Ok(Some(crate::ipc::Ref { gid: "p99".into(), name: "Q1 Roadmap".into() }))));
    assert!(app.dialog.is_none());
    assert_eq!(app.tab().page, Page::Project { gid: "p99".into(), name: "Q1 Roadmap".into() });
    assert_eq!(app.tab().mode, crate::ListMode::Board);
}

#[test]
fn projects_page_navigation_filter_and_open() {
    let mut app = fixture();

    // 1. 사이드바 Projects 클릭 → Page::Projects
    let msgs = clicks(&app, "Projects");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Projects))), "got {msgs:?}");

    // 2. 홈 Browse projects 클릭 → Page::Projects
    let _ = app.update(Message::Navigate(Page::Home));
    let msgs = clicks(&app, "Browse projects");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Projects))), "got {msgs:?}");

    // 3. Page::Projects 이동 및 프로젝트 목록 로드
    let _ = app.update(Message::Navigate(Page::Projects));
    let _ = app.update(Message::ProjectsListLoaded(Ok(vec![
        crate::ipc::ProjectSummary {
            gid: "p1".into(),
            name: "Website relaunch".into(),
            color: Some("dark-blue".into()),
            icon: Some("rocket".into()),
            owner: Some(crate::ipc::UserRef { gid: "u2".into(), name: "Jordan Lee".into(), photo: None }),
            team: Some(crate::ipc::Ref { gid: "tm1".into(), name: "Product".into() }),
            privacy_setting: "public_to_workspace".into(),
            modified_at: "2026-11-26T00:00:00Z".into(),
            status: Some(crate::ipc::ProjectStatus { status_type: "on_track".into(), title: "Weekly".into() }),
        },
        crate::ipc::ProjectSummary {
            gid: "p2".into(),
            name: "Mobile app v2".into(),
            color: Some("dark-green".into()),
            icon: Some("bug".into()),
            owner: Some(crate::ipc::UserRef { gid: "u3".into(), name: "Priya Patel".into(), photo: None }),
            team: Some(crate::ipc::Ref { gid: "tm2".into(), name: "Marketing".into() }),
            privacy_setting: "private_to_team".into(),
            modified_at: "2026-11-25T00:00:00Z".into(),
            status: Some(crate::ipc::ProjectStatus { status_type: "at_risk".into(), title: "Blocked".into() }),
        },
    ])));

    // 헤더의 New project 버튼 → NewProject 다이얼로그
    let msgs = clicks(&app, "New project");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::NewProject, g) if g.is_empty())), "got {msgs:?}");

    // 필터 입력 시 일치 항목만 남고 클릭하면 해당 프로젝트로 이동
    let _ = app.update(Message::ProjectsFilter("mobile".into()));
    let msgs = clicks(&app, "Mobile app v2");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Project { gid, name }) if gid == "p2" && name == "Mobile app v2")),
        "got {msgs:?}"
    );
    let mut ui = sim(&app);
    assert!(ui.find("Website relaunch").is_err(), "filtered-out project should not be visible");
}

#[test]
fn portfolios_page_and_portfolio_detail_flow() {
    let mut app = fixture();
    app.sidebar.portfolios = vec![crate::ipc::ProjectRef {
        gid: "pf1".into(),
        name: "Product Roadmap".into(),
        color: Some("dark-purple".into()),
        icon: None,
    }];
    app.sidebar.projects = vec![
        crate::ipc::ProjectRef { gid: "p1".into(), name: "Website relaunch".into(), color: Some("dark-blue".into()), icon: Some("rocket".into()) },
        crate::ipc::ProjectRef { gid: "p2".into(), name: "Mobile app v2".into(), color: Some("dark-green".into()), icon: Some("bug".into()) },
    ];

    // 1. 사이드바 Portfolios 클릭 → Page::Portfolios
    let msgs = clicks(&app, "Portfolios");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Portfolios))), "got {msgs:?}");

    // 2. 사이드바 개별 포트폴리오 클릭 → Page::Portfolio
    let msgs = clicks(&app, "Product Roadmap");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Portfolio { gid, name }) if gid == "pf1" && name == "Product Roadmap")),
        "got {msgs:?}"
    );

    // 3. Page::Portfolios 목록 로드·새 포트폴리오 다이얼로그·행 클릭 이동
    let _ = app.update(Message::Navigate(Page::Portfolios));
    let _ = app.update(Message::PortfoliosListLoaded(Ok(vec![
        crate::ipc::PortfolioRef { gid: "pf1".into(), name: "Product Roadmap".into(), color: Some("dark-purple".into()) },
        crate::ipc::PortfolioRef { gid: "pf2".into(), name: "Shared Q4".into(), color: Some("dark-teal".into()) },
    ])));
    let msgs = clicks(&app, "New portfolio");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::NewPortfolio, g) if g.is_empty())), "got {msgs:?}");
    let msgs = clicks(&app, "Shared Q4");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Portfolio { gid, name }) if gid == "pf2" && name == "Shared Q4")),
        "got {msgs:?}"
    );

    // 4. Page::Portfolios 402 오류 시 안내 및 브라우저 열기 버튼
    let _ = app.update(Message::PortfoliosListLoaded(Err("402 Payment Required".into())));
    let msgs = clicks(&app, "Open in browser");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenUrl(u) if u.ends_with("/portfolios"))), "got {msgs:?}");

    // 5. Page::Portfolio 상세 로드·항목 클릭(프로젝트/하위 포트폴리오)·프로젝트 추가 드롭다운
    let _ = app.update(Message::Navigate(Page::Portfolio { gid: "pf1".into(), name: "Product Roadmap".into() }));
    let _ = app.update(Message::PortfolioDetailLoaded(
        "pf1".into(),
        Ok(crate::ipc::PortfolioDetail {
            gid: "pf1".into(),
            name: "Product Roadmap".into(),
            color: Some("dark-purple".into()),
            permalink_url: String::new(),
            owner: Some(crate::ipc::UserRef { gid: "u1".into(), name: "Alex Morgan".into(), photo: None }),
            status: Some(crate::ipc::ProjectStatus { status_type: "on_track".into(), title: "Good".into() }),
            items: vec![
                crate::ipc::PortfolioItem {
                    gid: "p1".into(),
                    name: "Website relaunch".into(),
                    resource_type: "project".into(),
                    color: Some("dark-blue".into()),
                    icon: Some("rocket".into()),
                    owner: Some(crate::ipc::UserRef { gid: "u2".into(), name: "Jordan Lee".into(), photo: None }),
                    due_on: Some("2026-12-31".into()),
                    status: Some(crate::ipc::ProjectStatus { status_type: "at_risk".into(), title: "Tight".into() }),
                },
                crate::ipc::PortfolioItem {
                    gid: "pf9".into(),
                    name: "Sub Portfolio".into(),
                    resource_type: "portfolio".into(),
                    color: Some("dark-orange".into()),
                    ..Default::default()
                },
            ],
        }),
    ));

    // 프로젝트 항목 클릭 → Page::Project, 포트폴리오 항목 클릭 → Page::Portfolio
    let msgs = clicks(&app, "Website relaunch");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Project { gid, name }) if gid == "p1" && name == "Website relaunch")),
        "got {msgs:?}"
    );
    let msgs = clicks(&app, "Sub Portfolio");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Portfolio { gid, name }) if gid == "pf9" && name == "Sub Portfolio")),
        "got {msgs:?}"
    );

    // + Add project 드롭다운: 사이드바와 텍스트 충돌을 피하려고 사이드바를 접고 후보(p2)를 클릭해 PortfolioAddItem 확인
    app.sidebar_open = false;
    let _ = app.update(Message::PortfolioAddMenu(true));
    let msgs = clicks(&app, "Mobile app v2");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::PortfolioAddItem(pf, proj) if pf == "pf1" && proj == "p2")),
        "got {msgs:?}"
    );
    app.sidebar_open = true;

    // 6. 상세 403 오류 시 브라우저 열기 버튼 표시
    let _ = app.update(Message::PortfolioDetailLoaded("pf1".into(), Err("403 Forbidden".into())));
    let msgs = clicks(&app, "Open in browser");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenUrl(u) if u.contains("pf1"))), "got {msgs:?}");
}

#[test]
fn team_overview_create_team_and_invite_dialogs() {
    let mut app = fixture();
    app.sidebar.teams = vec![
        crate::ipc::Ref { gid: "tm1".into(), name: "Product".into() },
        crate::ipc::Ref { gid: "tm2".into(), name: "Marketing".into() },
    ];

    // 1. Create 메뉴 > Team / Invite → 인앱 다이얼로그
    let _ = app.update(Message::ShellMenu(Some(crate::ShellMenu::Create)));
    let msgs = clicks(&app, "Team");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::NewTeam, g) if g.is_empty())), "got {msgs:?}");
    let msgs = clicks(&app, "Invite");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::Invite, g) if g.is_empty())), "got {msgs:?}");

    // 2. 프로필 메뉴 > Invite people → 인앱 Invite 다이얼로그
    let _ = app.update(Message::ShellMenu(Some(crate::ShellMenu::Profile)));
    let msgs = clicks(&app, "Invite people");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::Invite, g) if g.is_empty())), "got {msgs:?}");
    let _ = app.update(Message::ShellMenu(None));

    // 3. 사이드바 팀 클릭 → Page::Team 이동
    let msgs = clicks(&app, "Product");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Team { gid, name }) if gid == "tm1" && name == "Product")),
        "got {msgs:?}"
    );

    // 4. Page::Team 로드·공개 범위 배지·멤버·프로젝트·버튼 동작
    let _ = app.update(Message::Navigate(Page::Team { gid: "tm1".into(), name: "Product".into() }));
    let _ = app.update(Message::TeamDetailLoaded(
        "tm1".into(),
        Ok(crate::ipc::TeamDetail {
            gid: "tm1".into(),
            name: "Product".into(),
            description: "Core product team".into(),
            html_description: "<body>Core product team</body>".into(),
            visibility: "request_to_join".into(),
            permalink_url: String::new(),
            members: vec![
                crate::ipc::UserRef { gid: "u1".into(), name: "Alex Morgan".into(), photo: None },
                crate::ipc::UserRef { gid: "u2".into(), name: "Jordan Lee".into(), photo: None },
            ],
            projects: vec![crate::ipc::ProjectSummary {
                gid: "p1".into(),
                name: "Website relaunch".into(),
                color: Some("dark-blue".into()),
                icon: Some("rocket".into()),
                owner: Some(crate::ipc::UserRef { gid: "u2".into(), name: "Jordan Lee".into(), photo: None }),
                team: Some(crate::ipc::Ref { gid: "tm1".into(), name: "Product".into() }),
                privacy_setting: "public_to_workspace".into(),
                modified_at: "2026-11-26T00:00:00Z".into(),
                status: Some(crate::ipc::ProjectStatus { status_type: "on_track".into(), title: "Good".into() }),
            }],
        }),
    ));

    // + Invite members → 해당 팀이 기본 선택된 Invite 다이얼로그
    let msgs = clicks(&app, "Invite members");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::Invite, g) if g == "tm1")), "got {msgs:?}");

    // + New project → 해당 팀이 기본 선택된 NewProject 다이얼로그
    let msgs = clicks(&app, "New project");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::NewProject, g) if g == "tm1")), "got {msgs:?}");
    let _ = app.update(Message::OpenDialog(crate::dialogs::Kind::NewProject, "tm2".into()));
    assert_eq!(app.dialog.as_ref().and_then(|d| d.team_gid.as_deref()), Some("tm2"));
    let _ = app.update(Message::DialogClose);

    // 팀 프로젝트 클릭 → Page::Project 이동
    app.sidebar_open = false;
    let msgs = clicks(&app, "Website relaunch");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Project { gid, name }) if gid == "p1" && name == "Website relaunch")),
        "got {msgs:?}"
    );
    app.sidebar_open = true;

    // 5. NewTeam 다이얼로그 열기·공개 범위 변경·완료 후 Page::Team 이동
    let _ = app.update(Message::OpenDialog(crate::dialogs::Kind::NewTeam, String::new()));
    assert_eq!(app.dialog.as_ref().map(|d| d.kind), Some(crate::dialogs::Kind::NewTeam));
    assert_eq!(app.dialog.as_ref().map(|d| d.privacy), Some("public"));
    let _ = app.update(Message::DialogPrivacy("secret"));
    assert_eq!(app.dialog.as_ref().map(|d| d.privacy), Some("secret"));
    let _ = app.update(Message::DialogDone(Ok(Some(crate::ipc::Ref { gid: "tm9".into(), name: "Platform".into() }))));
    assert!(app.dialog.is_none());
    assert_eq!(app.tab().page, Page::Team { gid: "tm9".into(), name: "Platform".into() });

    // 6. Invite 다이얼로그: 팀 기본 선택 → 워크스페이스 전체 전환 → 완료 토스트
    let _ = app.update(Message::OpenDialog(crate::dialogs::Kind::Invite, "tm1".into()));
    assert_eq!(app.dialog.as_ref().and_then(|d| d.team_gid.as_deref()), Some("tm1"));
    let _ = app.update(Message::DialogTeam(String::new()));
    assert_eq!(app.dialog.as_ref().and_then(|d| d.team_gid.as_deref()), None);
    let _ = app.update(Message::DialogTeam("tm1".into()));
    assert_eq!(app.dialog.as_ref().and_then(|d| d.team_gid.as_deref()), Some("tm1"));
    let _ = app.update(Message::DialogDone(Ok(None)));
    assert!(app.dialog.is_none());
    assert!(app.toast.is_some());
}

#[test]
fn section_duplicate_and_project_csv_import_ui() {
    let mut app = fixture();
    app.my_tasks.as_mut().unwrap().gid = "L1".into();
    let _ = app.update(Message::SectionMenu(Some("s1".into())));
    let msgs = press(&app, "Duplicate section");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::DuplicateSection(p, s, n) if p == "L1" && s == "s1" && n == "Recently assigned")),
        "expected DuplicateSection for my-tasks, got {msgs:?}"
    );
    assert!(!msgs.iter().any(|m| matches!(m, Message::OpenUrl(_))), "Duplicate section should not open browser: {msgs:?}");

    let _ = app.update(Message::DuplicateSection("L1".into(), "s1".into(), "Recently assigned".into()));
    assert!(app.section_menu.is_none());
    assert_eq!(app.toast.as_deref(), Some("Duplicating section…"));

    let _ = app.update(Message::SectionDuplicated(Ok(crate::ipc::DuplicateSectionResult {
        section: Ref { gid: "s9".into(), name: "Copy of Today".into() },
        copied: 3,
        failed: 0,
    })));
    assert_eq!(app.toast.as_deref(), Some("Section duplicated (3 tasks)"));

    app.lang = crate::i18n::Lang::Ko;
    let _ = app.update(Message::SectionDuplicated(Ok(crate::ipc::DuplicateSectionResult {
        section: Ref { gid: "s9".into(), name: "Copy of Today".into() },
        copied: 3,
        failed: 0,
    })));
    assert_eq!(app.toast.as_deref(), Some("섹션을 복제했습니다 (3개 작업)"));
    app.lang = crate::i18n::Lang::En;

    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "Website".into() }));
    let _ = app.update(Message::ProjectLoaded(
        "p1".into(),
        Ok(TaskList {
            gid: "p1".into(),
            name: "Website".into(),
            sections: vec![Ref { gid: "ps1".into(), name: "Backlog".into() }],
            tasks: vec![],
            ..Default::default()
        }),
    ));
    let _ = app.update(Message::SectionMenu(Some("ps1".into())));
    let msgs = press(&app, "Duplicate section");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::DuplicateSection(p, s, n) if p == "p1" && s == "ps1" && n == "Backlog")),
        "expected DuplicateSection for project, got {msgs:?}"
    );
    let _ = app.update(Message::SectionMenu(None));

    let _ = app.update(Message::HeaderMenu(true));
    let msgs = press(&app, "Import");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::ImportCsv(g) if g == "p1")),
        "expected ImportCsv for project, got {msgs:?}"
    );
    assert!(!msgs.iter().any(|m| matches!(m, Message::OpenUrl(_))), "Import should not open browser: {msgs:?}");

    let _ = app.update(Message::CsvFilePicked("p1".into(), Some("sample.csv".into())));
    assert_eq!(app.toast.as_deref(), Some("Importing CSV…"));

    let _ = app.update(Message::CsvImported("p1".into(), Ok(crate::ipc::ImportCsvResult { created: 5, failed: 0 })));
    assert_eq!(app.toast.as_deref(), Some("Imported 5 tasks"));

    app.lang = crate::i18n::Lang::Ko;
    let _ = app.update(Message::CsvImported("p1".into(), Ok(crate::ipc::ImportCsvResult { created: 5, failed: 0 })));
    assert_eq!(app.toast.as_deref(), Some("5개 작업을 가져왔습니다"));
}

#[test]
fn user_profile_page_from_search_and_mention() {
    let mut app = fixture();

    // 1. 검색 드롭다운에서 사람 클릭 → Page::Profile 이동
    app.search_open = true;
    app.search_results = Some(crate::ipc::Typeahead {
        users: vec![crate::ipc::TypeaheadUser {
            gid: "u2".into(),
            name: "Jordan Lee".into(),
            photo: None,
            email: Some("jordan".into()),
        }],
        projects: vec![],
        tasks: vec![],
        tags: vec![],
    });
    let msgs = clicks(&app, "Jordan Lee");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Profile { gid, name }) if gid == "u2" && name == "Jordan Lee")),
        "expected Navigate(Page::Profile), got {msgs:?}"
    );
    app.search_open = false;

    // 2. HTML 사용자 멘션 링크 클릭 → Page::Profile 이동
    let _ = app.update(Message::HtmlLink(crate::html::Link::User("u2".into())));
    assert!(matches!(&app.tab().page, Page::Profile { gid, .. } if gid == "u2"));

    // 3. UserProfileLoaded → 이름·팀 칩(클릭 시 Page::Team)·미완료 작업 목록 렌더링
    let _ = app.update(Message::UserProfileLoaded(
        "u2".into(),
        Ok(crate::ipc::UserProfile {
            gid: "u2".into(),
            name: "Jordan Lee".into(),
            email: "jordan".into(),
            photo: None,
            teams: vec![Ref { gid: "tm1".into(), name: "Product".into() }],
            tasks: vec![row("t12", "Migrate blog")],
        }),
    ));
    assert_eq!(app.tab().page, Page::Profile { gid: "u2".into(), name: "Jordan Lee".into() });

    app.sidebar_open = false;
    let msgs = clicks(&app, "Product");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Team { gid, name }) if gid == "tm1" && name == "Product")),
        "expected team chip navigate, got {msgs:?}"
    );
    // 담당 작업이 current_list / visible_order 에 반영되어 행 클릭으로 패널을 열 수 있어야 한다.
    assert_eq!(app.visible_order_pub(), vec!["t12".to_string()]);
    let _ = app.update(Message::OpenTask("t12".into()));
    assert_eq!(app.tab().pane.as_deref(), Some("t12"));
}

#[test]
fn project_customize_dialog_fields_and_templates() {
    let mut app = fixture();
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "Website".into() }));
    let _ = app.update(Message::ProjectLoaded(
        "p1".into(),
        Ok(TaskList {
            gid: "p1".into(),
            name: "Website".into(),
            sections: vec![Ref { gid: "ps1".into(), name: "To do".into() }],
            tasks: vec![],
            custom_field_settings: vec![crate::ipc::CustomField {
                gid: "cf1".into(),
                name: "Priority".into(),
                kind: "enum".into(),
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
    ));

    // 1. 프로젝트 헤더 Customize 버튼 클릭 → 인앱 Customize 다이얼로그 열기
    let msgs = clicks(&app, "Customize");
    assert!(
        msgs.iter().any(|m| matches!(m, Message::OpenDialog(crate::dialogs::Kind::Customize, g) if g == "p1")),
        "expected OpenDialog(Customize), got {msgs:?}"
    );

    // 2. Customize 데이터 로드 후 기존 필드 추가·새 필드 유형 전환·템플릿 실행 버튼 확인
    let _ = app.update(Message::OpenDialog(crate::dialogs::Kind::Customize, "p1".into()));
    let _ = app.update(Message::DialogCustomizeLoaded(
        "p1".into(),
        Ok(crate::ipc::ProjectCustomize {
            task_templates: vec![Ref { gid: "tt1".into(), name: "Bug report".into() }],
            workspace_fields: vec![
                crate::ipc::CustomField { gid: "cf1".into(), name: "Priority".into(), kind: "enum".into(), enabled: true, ..Default::default() },
                crate::ipc::CustomField { gid: "cf2".into(), name: "Story Points".into(), kind: "number".into(), enabled: true, ..Default::default() },
            ],
        }),
    ));

    let msgs = clicks(&app, "Story Points");
    assert!(msgs.iter().any(|m| matches!(m, Message::DialogAddCustomField(g) if g == "cf2")), "got {msgs:?}");

    let _ = app.update(Message::DialogFieldType("date"));
    assert_eq!(app.dialog.as_ref().map(|d| d.field_type), Some("date"));

    let msgs = clicks(&app, "Bug report");
    assert!(msgs.iter().any(|m| matches!(m, Message::DialogInstantiateTemplate(g, _) if g == "tt1")), "got {msgs:?}");

    let msgs = clicks(&app, "Open Rules & Forms in browser");
    assert!(msgs.iter().any(|m| matches!(m, Message::OpenUrl(_))), "expected browser fallback for Rules/Forms, got {msgs:?}");

    // 3. 템플릿 실행 완료 → 다이얼로그 닫힘 + 생성된 작업 패널 열림
    let _ = app.update(Message::DialogTemplateInstantiated("p1".into(), Ok(row("t99", "Bug report"))));
    assert!(app.dialog.is_none());
    assert_eq!(app.tab().pane.as_deref(), Some("t99"));
}

#[test]
fn flush_draft_failure_restores_dirty_and_orig() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(crate::ipc::TaskDetail { row: row("t1", "Write spec"), ..Default::default() })));
    let _ = app.update(Message::TitleEdited("Write updated spec".into()));
    assert!(app.draft.as_ref().is_some_and(|d| d.title_dirty));

    let _ = app.update(Message::FlushDraft);
    assert!(app.draft.as_ref().is_some_and(|d| !d.title_dirty && d.saving_title.as_deref() == Some("Write spec")));

    // 저장 실패 시 dirty 플래그와 이전 원본이 복구되어 편집이 유실되지 않는다
    let _ = app.update(Message::Patched("t1".into(), Err("upstream timeout (504)".into())));
    let d = app.draft.as_ref().expect("draft kept");
    assert!(d.title_dirty, "title_dirty should be restored on save failure");
    assert!(d.save_failed, "save_failed should pause 2s auto-retry timer");
    assert_eq!(d.orig_title, "Write spec");
    assert_eq!(d.title, "Write updated spec");
    assert!(app.toast.as_deref().is_some_and(|s| s.contains("504")));

    // 사용자가 다시 편집하거나 수동 FlushDraft 를 호출하면 save_failed 가 해제된다
    let _ = app.update(Message::TitleEdited("Write updated spec v2".into()));
    assert!(!app.draft.as_ref().unwrap().save_failed);
    let _ = app.update(Message::FlushDraft);
    let _ = app.update(Message::Patched("t1".into(), Err("503".into())));
    assert!(app.draft.as_ref().unwrap().save_failed);
    let _ = app.update(Message::FlushDraft);
    assert!(!app.draft.as_ref().unwrap().save_failed);
}

/// 시작 화면의 실패 문장: 데몬에 못 붙음 / Asana 에서 답이 없음(5xx·시간 초과) / 그 밖 — 오류 원문이 아니라 무엇을 할지 말한다.
#[test]
fn start_screen_failure_says_what_to_do_instead_of_only_the_raw_error() {
    use crate::i18n::{EN, KO};
    use crate::shell::connect_failure_headline as h;
    let no_daemon = "daemon socket /run/user/1000/asana-desktop/daemon.sock: No such file or directory (os error 2)";
    let offline = "Get \"https://app.asana.com/api/1.0/users/me\": dial tcp: lookup app.asana.com: no such host (502)";
    assert_eq!(h(&KO, no_daemon), KO.daemon_unreachable);
    assert_eq!(h(&KO, "daemon socket /tmp/a.sock timed out"), KO.daemon_unreachable);
    assert_eq!(h(&KO, offline), KO.server_unreachable);
    assert_eq!(h(&EN, "upstream timeout (504)"), EN.server_unreachable);
    assert_eq!(h(&EN, "Service Unavailable (503)"), EN.server_unreachable);
    assert_eq!(h(&EN, "timeout: GET /v1/me"), EN.server_unreachable);
    // 4xx 는 인터넷 문제가 아니다 — 일반 문장 + 원문
    assert_eq!(h(&KO, "Forbidden (403)"), KO.connect_failed);
    assert_eq!(h(&EN, "decode /v1/me: missing field `gid`"), EN.connect_failed);
    // 두 언어 모두 문장이 비어 있지 않고 서로 다르다
    for s in [&KO, &EN] {
        assert!(!s.daemon_unreachable.is_empty() && !s.server_unreachable.is_empty() && !s.connect_failed.is_empty());
        assert_ne!(s.daemon_unreachable, s.server_unreachable);
    }
    assert!(KO.daemon_unreachable.contains("asanad") && EN.daemon_unreachable.contains("asanad"));
}

/// 고친 글이 저장되기 전에 끄면(Ctrl+Q·트레이 종료, 트레이가 없을 때의 창 닫기) 먼저 저장을 보내고, 그 결과를 받은 뒤에 끈다.
#[test]
fn quit_sends_an_unsaved_edit_first_and_waits_for_the_result() {
    let open_and_edit = || {
        let mut app = fixture();
        let _ = app.update(Message::OpenTask("t1".into()));
        let _ = app.update(Message::TaskLoaded("t1".into(), Ok(crate::ipc::TaskDetail { row: row("t1", "Write spec"), ..Default::default() })));
        let _ = app.update(Message::TitleEdited("Write updated spec".into()));
        app
    };
    // 고친 것이 없으면 바로 끈다
    let mut app = fixture();
    assert!(app.leave_requested(Leave::Quit).0);

    // 고친 것이 있으면 저장을 보내고 기다린다
    let mut app = open_and_edit();
    let (now, wait) = app.leave_requested(Leave::Quit);
    assert!(!now && wait.units() > 0, "an unsaved edit must be sent before quitting");
    assert!(app.draft.as_ref().is_some_and(|d| d.saving_title.as_deref() == Some("Write spec")), "the save went out");
    // 저장됐다 → 끈다
    let _ = app.update(Message::Patched("t1".into(), Ok(crate::ipc::TaskDetail { row: row("t1", "Write updated spec"), ..Default::default() })));
    assert!(app.leave_after_save(Leave::Quit), "saved: quit now");

    // 기다리는 중에 한 번 더 끄면 기다리지 않고 끈다
    let mut app = open_and_edit();
    assert!(!app.leave_requested(Leave::Quit).0);
    assert!(app.leave_requested(Leave::Quit).0, "a second quit request must never be blocked");

    // 저장 실패 → 끄지 않고 남는다(고친 글과 오류가 그대로). 그 상태에서 다시 끄면 끈다.
    let mut app = open_and_edit();
    assert!(!app.leave_requested(Leave::Quit).0);
    let _ = app.update(Message::Patched("t1".into(), Err("upstream timeout (504)".into())));
    assert!(!app.leave_after_save(Leave::Quit), "a failed save must not be thrown away silently");
    let d = app.draft.as_ref().unwrap();
    assert!(d.title_dirty && d.title == "Write updated spec");
    assert!(app.toast.as_deref().is_some_and(|s| s.contains("504")));
    assert!(app.leave_requested(Leave::Quit).0, "after seeing the error, quitting again exits");
}

/// 창 닫기(닫기 버튼·Ctrl+Shift+W)는 트레이 아이콘이 떠 있을 때만 "트레이로 숨기"다. 숨으면 창만 없어지고 앱은 남는다.
/// 트레이가 없거나(다시 열 길이 없다) 연결 전 화면이면 지금처럼 끈다. Ctrl+Q·트레이 종료는 언제나 끈다.
#[test]
fn closing_the_window_hides_to_the_tray_only_when_the_tray_is_there() {
    // 트레이 없음 → 숨지 않는다(끄기 길로 간다 — 창 상태는 그대로)
    let mut app = fixture();
    assert!(app.window.is_some() && !app.hides_on_close());
    let _ = app.update(Message::CloseWindow);
    assert!(app.window.is_some(), "without a tray, closing must quit, not leave a windowless app behind");

    // 트레이 있음 → 창만 닫는다
    let mut app = fixture();
    app.tray_online = true;
    assert!(app.hides_on_close());
    let _ = app.update(Message::CloseWindow);
    assert!(app.window.is_none(), "with a tray, closing hides the window");

    // 연결 전 화면(시작 실패·토큰 입력)은 뒤에 남길 것이 없다 → 끈다
    for conn in [Conn::Connecting, Conn::NoToken, Conn::Failed("daemon socket: connection refused".into())] {
        let mut app = fixture();
        app.tray_online = true;
        app.conn = conn;
        assert!(!app.hides_on_close());
        let _ = app.update(Message::CloseWindow);
        assert!(app.window.is_some());
    }

    // 바가 사라지면(트레이 오프라인) 숨지 않고, 돌아오면 다시 숨는다
    let mut app = fixture();
    app.tray_online = true;
    let _ = app.update(Message::Tray(crate::tray::Event::Offline));
    assert!(!app.hides_on_close());
    let _ = app.update(Message::Tray(crate::tray::Event::Online));
    assert!(app.hides_on_close());
}

/// 키: Ctrl+Q 는 끄기(숨지 않는다), Ctrl+Shift+W 는 창 닫기(트레이가 있으면 숨기).
#[test]
fn ctrl_q_quits_and_ctrl_shift_w_closes_the_window() {
    let mut app = fixture();
    app.tray_online = true;
    key(&mut app, Key::Character("q".into()), keyboard::Modifiers::CTRL);
    assert!(app.window.is_some(), "Ctrl+Q quits; it must not turn into hiding");
    key(&mut app, Key::Character("W".into()), keyboard::Modifiers::CTRL | keyboard::Modifiers::SHIFT);
    assert!(app.window.is_none(), "Ctrl+Shift+W closes the window to the tray");
}

/// 숨어 있던 앱은 트레이 메뉴·알림 누르기·앱 다시 실행 어느 길로든 창을 다시 연다. 트레이 "종료"는 창을 열지 않는다.
#[test]
fn a_hidden_app_reopens_its_window_from_every_way_back_in() {
    let hidden = || {
        let mut app = fixture();
        app.tray_online = true;
        let _ = app.update(Message::CloseWindow);
        assert!(app.window.is_none());
        app
    };
    let mut app = hidden();
    let _ = app.update(Message::Tray(crate::tray::Event::Open));
    assert!(app.window.is_some(), "tray: open window");

    let mut app = hidden();
    let _ = app.update(Message::Tray(crate::tray::Event::Inbox));
    assert!(app.window.is_some() && app.tab().page == Page::Inbox, "tray: inbox");

    let mut app = hidden();
    let _ = app.update(Message::Tray(crate::tray::Event::NewTask));
    assert!(app.window.is_some() && app.tab().page == Page::MyTasks, "tray: new task");

    let mut app = hidden();
    let _ = app.update(Message::ExternalOpen(None));
    assert!(app.window.is_some(), "launching the app again brings the window back");

    let mut app = hidden();
    let _ = app.update(Message::NotifyActivated(crate::notify::Action::Inbox));
    assert!(app.window.is_some() && app.tab().page == Page::Inbox, "clicking a desktop notification");

    // 종료는 창을 다시 열지 않는다(열었다고만 적고 끄면 상태가 어긋난다)
    let mut app = hidden();
    let _ = app.update(Message::Tray(crate::tray::Event::Quit));
    assert!(app.window.is_none());

    // 이미 열려 있으면 새 창을 만들지 않는다
    let mut app = fixture();
    let before = app.window;
    let _ = app.update(Message::Tray(crate::tray::Event::Open));
    assert_eq!(app.window, before);

    // 앱이 닫지 않은 창이 닫혔다는 소식: 지금 창이면 상태를 맞추고, 옛 창이면 무시한다
    let mut app = fixture();
    app.tray_online = true;
    let old = app.window.unwrap();
    let _ = app.update(Message::CloseWindow);
    let _ = app.update(Message::Tray(crate::tray::Event::Open));
    let now = app.window.unwrap();
    assert_ne!(old, now);
    let _ = app.update(Message::WindowClosed(old));
    assert_eq!(app.window, Some(now), "a late close notice for the previous window must not drop the new one");
    let _ = app.update(Message::WindowClosed(now));
    assert!(app.window.is_none());
}

/// 숨어 있는 동안에는 보던 프로젝트·열린 작업을 데몬에게 지켜봐 달라고 하지 않는다(수신함·내 작업만 남는다).
/// 다시 열면 지켜보기가 돌아오고, 그 사이 못 받은 변경을 메우려 지금 화면을 새로 읽는다.
#[test]
fn a_hidden_app_stops_watching_what_was_on_screen_and_rereads_it_when_reopened() {
    let mut app = fixture();
    app.tray_online = true;
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "Website".into() }));
    let _ = app.update(Message::OpenTask("t1".into()));
    assert_eq!(app.watch_key(), "project:p1,task:t1");
    let _ = app.update(Message::CloseWindow);
    assert_eq!(app.watch_key(), "", "nothing on screen to keep fresh while hidden");
    let reopen = app.update(Message::Tray(crate::tray::Event::Open));
    assert_eq!(app.watch_key(), "project:p1,task:t1");
    // 창 열기 1 + 다시 읽기(현재 화면·수신함·열린 작업) — 다시 읽기가 빠지면 몇 시간 묵은 목록이 보인다
    assert!(reopen.units() > 1, "reopening must also re-read the current screen");
}

/// 고친 글이 남은 채 창을 닫으면 먼저 저장을 보내고, 저장된 뒤에 숨는다. 저장이 실패하면 창을 열어 둔 채 오류를 보인다.
#[test]
fn closing_with_an_unsaved_edit_saves_before_hiding() {
    let open_and_edit = || {
        let mut app = fixture();
        app.tray_online = true;
        let _ = app.update(Message::OpenTask("t1".into()));
        let _ = app.update(Message::TaskLoaded("t1".into(), Ok(crate::ipc::TaskDetail { row: row("t1", "Write spec"), ..Default::default() })));
        let _ = app.update(Message::TitleEdited("Write updated spec".into()));
        app
    };
    // 저장을 보내고 기다린다 → 저장되면 숨는다
    let mut app = open_and_edit();
    let wait = app.update(Message::CloseWindow);
    assert!(app.window.is_some() && wait.units() > 0, "the edit goes out first; the window stays until the result");
    assert!(app.draft.as_ref().is_some_and(|d| d.saving_title.as_deref() == Some("Write spec")), "the save went out");
    let _ = app.update(Message::Patched("t1".into(), Ok(crate::ipc::TaskDetail { row: row("t1", "Write updated spec"), ..Default::default() })));
    let _ = app.update(Message::LeaveAfterSave(Leave::Hide));
    assert!(app.window.is_none(), "saved: hide now");

    // 저장 실패 → 숨지 않는다(고친 글과 오류가 보인다). 그 상태에서 다시 닫으면 숨는다 — 앱이 살아 있어 글은 남는다.
    let mut app = open_and_edit();
    let _ = app.update(Message::CloseWindow);
    let _ = app.update(Message::Patched("t1".into(), Err("upstream timeout (504)".into())));
    let _ = app.update(Message::LeaveAfterSave(Leave::Hide));
    assert!(app.window.is_some(), "a failed save must be seen, not hidden");
    assert!(app.toast.as_deref().is_some_and(|s| s.contains("504")));
    let _ = app.update(Message::CloseWindow);
    assert!(app.window.is_none());
    assert!(app.draft.as_ref().is_some_and(|d| d.title_dirty && d.title == "Write updated spec"), "the edit is still there");

    // 기다리는 중에 끄기(Ctrl+Q)를 누르면 숨기 결과가 뒤늦게 와도 아무 일도 하지 않는다
    let mut app = open_and_edit();
    let _ = app.update(Message::CloseWindow);
    assert!(app.leave_requested(Leave::Quit).0, "a second request leaves at once");
    assert!(!app.leave_after_save(Leave::Hide), "the stale hide result is ignored");
}

#[test]
fn error_toast_dismiss_and_refresh_clears_error() {
    let mut app = fixture();
    app.error = Some("daemon unreachable".into());
    {
        let mut ui = sim(&app);
        assert!(ui.find("daemon unreachable").is_ok(), "error toast should be visible");
    }
    let _ = app.update(Message::DismissError);
    assert!(app.error.is_none());

    app.error = Some("temporary timeout".into());
    let _ = app.update(Message::Refresh);
    assert!(app.error.is_none(), "Refresh should clear stale error");
}

#[test]
fn toast_generation_prevents_stale_dismiss_from_clearing_undo() {
    let mut app = comments_app();
    let _ = app.update(Message::StopNotifications("t1".into()));
    let old_seq = app.toast_seq;
    assert!(app.toast.is_some());

    // 새 Undo 토스트가 표시된 뒤 이전 토스트의 만료 타이머가 도착해도 최신 Undo 토스트를 지우지 않는다
    let _ = app.update(Message::StoryDelete("t1".into(), "s1".into()));
    let new_seq = app.toast_seq;
    assert!(new_seq > old_seq);
    let undo_msg = app.toast.clone().expect("undo toast visible");

    let _ = app.update(Message::DismissToast(old_seq));
    assert_eq!(app.toast.as_deref(), Some(undo_msg.as_str()), "stale dismiss must not clear newer toast");

    let _ = app.update(Message::DismissToast(new_seq));
    assert!(app.toast.is_none(), "matching seq clears current toast");
}

#[test]
fn comment_reply_and_story_edit_failure_restores_input() {
    let mut app = comments_app();

    // 1. 일반 댓글 전송 실패 → 입력창 복원 + 오류 토스트
    app.draft.as_mut().unwrap().comment = iced::widget::text_editor::Content::with_text("Important note");
    let _ = app.update(Message::CommentSubmit);
    assert!(app.draft.as_ref().unwrap().comment.text().trim().is_empty());
    let _ = app.update(Message::CommentAdded("t1".into(), None, Err("500 comment fail".into())));
    assert_eq!(app.draft.as_ref().unwrap().comment.text().trim(), "Important note");
    assert!(app.toast.as_deref().is_some_and(|s| s.contains("500 comment fail")));

    // 2. 대댓글 전송 실패 → 답글 에디터 복원 + 오류 토스트
    if let Some(d) = app.details.get_mut("t1") {
        d.stories[0].comment_gid = Some("cm1".into());
    }
    let _ = app.update(Message::StoryReplyStart("t1".into(), "s1".into()));
    app.story_reply.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("Reply draft");
    let _ = app.update(Message::StoryReplySubmit);
    assert!(app.story_reply.is_none());
    let _ = app.update(Message::CommentAdded("t1".into(), Some("cm1".into()), Err("502 reply fail".into())));
    let rep = app.story_reply.as_ref().expect("reply editor restored");
    assert_eq!(rep.content.text().trim(), "Reply draft");
    assert!(app.toast.as_deref().is_some_and(|s| s.contains("502 reply fail")));
    app.story_reply = None;

    // 3. 댓글 수정 저장 실패 → 수정 에디터 복원 + 오류 토스트
    let _ = app.update(Message::StoryEditStart("t1".into(), "s1".into()));
    app.story_edit.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("Edited note");
    let _ = app.update(Message::StoryEditSave);
    assert!(app.story_edit.is_none());
    let _ = app.update(Message::StoryUpdated("t1".into(), Err("503 edit fail".into())));
    let ed = app.story_edit.as_ref().expect("story edit restored");
    assert_eq!(ed.content.text().trim(), "Edited note");
    assert!(app.toast.as_deref().is_some_and(|s| s.contains("503 edit fail")));
}

#[test]
fn task_delete_single_and_bulk_undo_and_commit() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks.len(), 3);

    // 1. 단건 삭제 → 즉시 화면에서 숨기고 Undo 토스트 표시, Undo 로 원상 복구
    let _ = app.update(Message::DeleteSelected);
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks.len(), 2);
    assert!(app.tab().pane.is_none());
    assert!(app.pending_task_delete.is_some());
    {
        let mut ui = sim(&app);
        assert!(ui.find("Undo").is_ok(), "Undo button should appear for task delete");
    }
    let _ = app.update(Message::TaskDeleteUndo);
    assert!(app.pending_task_delete.is_none());
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks.len(), 3);
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks[0].gid, "t1");
    assert_eq!(app.tab().pane.as_deref(), Some("t1"));

    // 2. 다중 선택 삭제 → 2건 숨김 + Undo 시 2건 및 다중 선택 복구
    app.multi.push("t1".into());
    app.multi.push("t2".into());
    let _ = app.update(Message::DeleteSelected);
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks.len(), 1);
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks[0].gid, "t3");
    assert!(app.multi.is_empty());
    let _ = app.update(Message::TaskDeleteUndo);
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks.len(), 3);
    assert!(app.multi.iter().any(|g| g == "t1") && app.multi.iter().any(|g| g == "t2"));

    // 3. CtxDelete 후 타이머 확정(TaskDeleteCommit)으로 대기 삭제 종료
    let _ = app.update(Message::CtxDelete("t2".into()));
    let id = app.pending_task_delete.as_ref().expect("pending delete").id;
    assert_eq!(app.my_tasks.as_ref().unwrap().tasks.len(), 2);
    let _ = app.update(Message::TaskDeleteCommit(id));
    assert!(app.pending_task_delete.is_none());
    assert!(app.toast.is_none());
}

#[test]
fn core_pages_and_pane_show_error_and_retry_on_load_failure() {
    // 1. My Tasks 로드 실패
    let mut app = fixture();
    app.my_tasks = None;
    let _ = app.update(Message::MyTasksLoaded(Err("my tasks offline".into())));
    assert!(app.my_tasks_error.is_some());
    {
        let mut ui = sim(&app);
        assert!(ui.find("my tasks offline").is_ok());
        assert!(ui.find("Retry").is_ok());
    }

    // 2. Project 로드 실패
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "Proj".into() }));
    let _ = app.update(Message::ProjectLoaded("p1".into(), Err("project 500".into())));
    {
        let mut ui = sim(&app);
        assert!(ui.find("project 500").is_ok());
        assert!(ui.find("Retry").is_ok());
    }

    // 3. Project Overview 로드 실패
    app.tab_mut().mode = crate::ListMode::Overview;
    let _ = app.update(Message::ProjectOverviewLoaded("p1".into(), Err("overview 502".into())));
    {
        let mut ui = sim(&app);
        assert!(ui.find("overview 502").is_ok());
        assert!(ui.find("Retry").is_ok());
    }

    // 4. Inbox 로드 실패
    let _ = app.update(Message::Navigate(Page::Inbox));
    let _ = app.update(Message::InboxLoaded(Err("inbox 503".into())));
    {
        let mut ui = sim(&app);
        assert!(ui.find("inbox 503").is_ok());
        assert!(ui.find("Retry").is_ok());
    }

    // 5. Task detail 패널 로드 실패
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::TaskLoaded("t1".into(), Err("task 504".into())));
    {
        let mut ui = sim(&app);
        assert!(ui.find("task 504").is_ok());
        assert!(ui.find("Retry").is_ok());
    }
}

#[test]
fn dark_mode_custom_status_none_contrast_and_theme_switch() {
    use crate::ipc::CustomStatus;
    let mut app = fixture();
    let _ = app.update(Message::SetThemeOverride(Some("dark".into())));
    assert!(app.pal.dark);
    let (bg, fg) = crate::theme::custom_status_colors(Some("none"), &app.pal);
    let lum = |c: iced::Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    assert!((lum(fg) - lum(bg)).abs() > 0.35, "dark mode none status badge must remain readable: bg={bg:?}, fg={fg:?}");

    app.my_tasks.as_mut().unwrap().tasks[0].custom_status = Some(CustomStatus {
        gid: "st0".into(),
        name: "Backlog".into(),
        color: "none".into(),
        abbr: "B".into(),
    });
    {
        let mut ui = sim(&app);
        assert!(ui.find("B").is_ok(), "list row shows custom status abbr badge");
    }
    app.search_open = true;
    app.search_results = Some(crate::ipc::Typeahead {
        tasks: vec![crate::ipc::TypeaheadTask {
            gid: "t1".into(),
            name: "Write spec".into(),
            completed: false,
            custom_status: Some(CustomStatus { gid: "st0".into(), name: "Backlog".into(), color: "none".into(), abbr: "Q".into() }),
            ..Default::default()
        }],
        ..Default::default()
    });
    {
        let mut ui = sim(&app);
        assert!(ui.find("Q").is_ok(), "search dropdown shows custom status abbr badge");
    }
}

#[test]
fn switch_workspace_and_navigate_clear_stale_state() {
    let mut app = fixture();
    app.renaming = Some(("t1".into(), "Edited".into()));
    app.renaming_section = Some(("s1".into(), "Sec".into()));
    app.header_menu = Some(0);
    app.section_menu = Some("s1".into());
    app.multi.push("t1".into());
    app.pane_menu = true;

    let _ = app.update(Message::Navigate(Page::Home));
    assert!(app.renaming.is_none());
    assert!(app.renaming_section.is_none());
    assert!(app.header_menu.is_none());
    assert!(app.section_menu.is_none());
    assert!(app.multi.is_empty());
    assert!(!app.pane_menu);

    // SwitchWorkspace 시 탭·닫힌 탭·완료 목록·워크스페이스별 캐시 초기화
    let _ = app.update(Message::NewTab);
    assert_eq!(app.tabs.len(), 2);
    app.closed_tabs.push(crate::Tab::new(Page::Inbox));
    app.session_completed.insert("t1".into());
    app.projects.insert("p1".into(), TaskList { gid: "p1".into(), name: "Proj".into(), ..Default::default() });
    app.failed_images.insert("https://example.com/broken.png".into());
    let _ = app.update(Message::SwitchWorkspace("ws2".into()));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tabs[0].page, Page::MyTasks);
    assert!(app.closed_tabs.is_empty());
    assert!(app.session_completed.is_empty());
    assert!(app.projects.is_empty());
    assert!(app.my_tasks.is_none());
    assert!(app.failed_images.is_empty());
}

#[test]
fn unfocused_modal_navigation_block_and_captured_global_shortcuts() {
    let mut app = fixture();
    let _ = app.update(Message::TabKey(true));
    app.mods = keyboard::Modifiers::CTRL;
    let _ = app.update(Message::Unfocused);
    assert!(!app.tab_down, "Unfocused must release stuck tab_down");
    assert!(app.mods.is_empty(), "Unfocused must clear stuck modifiers");

    // 메뉴/모달이 열려 있을 때는 화살표 목록 이동이 차단된다
    app.header_menu = Some(0);
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    assert!(app.tab().selected.is_none());
    app.header_menu = None;

    app.shell_menu = Some(crate::ShellMenu::Create);
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    assert!(app.tab().selected.is_none());
    app.shell_menu = None;

    app.section_menu = Some("s1".into());
    key(&mut app, Key::Named(Named::ArrowDown), keyboard::Modifiers::empty());
    assert!(app.tab().selected.is_none());
    app.section_menu = None;

    // 입력창이 포커스된 상태(captured=true)에서는 Ctrl+K/H/M 전역 단축키가 개입하지 않는다
    let _ = app.update(Message::Key(Key::Character("k".into()), keyboard::Modifiers::CTRL, true));
    assert!(!app.search_open, "captured Ctrl+K must not open search");
    let _ = app.update(Message::Key(Key::Character("k".into()), keyboard::Modifiers::CTRL, false));
    assert!(app.search_open, "uncaptured Ctrl+K opens search");
    app.search_open = false;

    let t_h_cap = app.update(Message::Key(Key::Character("h".into()), keyboard::Modifiers::CTRL, true));
    let t_m_cap = app.update(Message::Key(Key::Character("m".into()), keyboard::Modifiers::CTRL, true));
    let t_h_shift = app.update(Message::Key(Key::Character("h".into()), keyboard::Modifiers::CTRL | keyboard::Modifiers::SHIFT, false));
    let t_m_shift = app.update(Message::Key(Key::Character("m".into()), keyboard::Modifiers::CTRL | keyboard::Modifiers::SHIFT, false));
    assert!(t_h_cap.units() == 0 && t_m_cap.units() == 0, "captured Ctrl+H/M must not trigger Minimize");
    assert!(t_h_shift.units() == 0 && t_m_shift.units() == 0, "Ctrl+Shift+H/M must not trigger Minimize");
    let t_h = app.update(Message::Key(Key::Character("h".into()), keyboard::Modifiers::CTRL, false));
    let t_m = app.update(Message::Key(Key::Character("m".into()), keyboard::Modifiers::CTRL, false));
    assert!(t_h.units() > 0 && t_m.units() > 0, "uncaptured Ctrl+H/M triggers Minimize");
}

#[test]
fn shortcuts_modal_inbox_keys_in_app_links_and_pane_fullscreen() {
    use crate::ipc::{Notification, ProjectOverview, TeamDetail, UserRef, WorkObject};
    let mut app = fixture();

    // 1. Ctrl+/ 단축키 모달 토글
    key(&mut app, Key::Character("/".into()), keyboard::Modifiers::CTRL);
    assert!(app.shortcuts_open);
    key(&mut app, Key::Character("/".into()), keyboard::Modifiers::CTRL);
    assert!(!app.shortcuts_open);

    // 2. 수신함 J/K, A/S/D, W/E/U 단축키
    let _ = app.update(Message::Navigate(Page::Inbox));
    app.inbox = Some(vec![
        Notification {
            gid: "n1".into(),
            created_at: "2026-11-26T09:00:00Z".into(),
            is_read: true,
            story_text: "First update".into(),
            work_objects: vec![WorkObject { gid: "t1".into(), name: "Task 1".into(), resource_type: "task".into(), ..Default::default() }],
            ..Default::default()
        },
        Notification {
            gid: "n2".into(),
            created_at: "2026-11-26T08:00:00Z".into(),
            is_read: true,
            story_text: "Second update".into(),
            work_objects: vec![WorkObject { gid: "t2".into(), name: "Task 2".into(), resource_type: "task".into(), ..Default::default() }],
            ..Default::default()
        },
    ]);
    key(&mut app, Key::Character("j".into()), keyboard::Modifiers::empty());
    assert_eq!(app.tab().selected.as_deref(), Some("t1"));
    key(&mut app, Key::Character("j".into()), keyboard::Modifiers::empty());
    assert_eq!(app.tab().selected.as_deref(), Some("t2"));
    key(&mut app, Key::Character("k".into()), keyboard::Modifiers::empty());
    assert_eq!(app.tab().selected.as_deref(), Some("t1"));
    key(&mut app, Key::Character("w".into()), keyboard::Modifiers::empty());
    assert!(app.local.bookmarks.iter().any(|g| g == "n1"));
    key(&mut app, Key::Character("u".into()), keyboard::Modifiers::empty());
    assert!(!app.inbox.as_ref().unwrap()[0].is_read);
    key(&mut app, Key::Character("e".into()), keyboard::Modifiers::empty());
    assert!(app.local.archived.iter().any(|g| g == "n1"));
    key(&mut app, Key::Character("s".into()), keyboard::Modifiers::empty());
    assert_eq!(app.inbox_view.local_tab, Some(1));
    key(&mut app, Key::Character("d".into()), keyboard::Modifiers::empty());
    assert_eq!(app.inbox_view.local_tab, Some(2));
    key(&mut app, Key::Character("a".into()), keyboard::Modifiers::empty());
    assert_eq!(app.inbox_view.local_tab, None);
    assert!(!app.inbox_view.mentioned_tab);

    // 3. 프로필 메뉴 Profile → 인앱 Page::Profile
    let _ = app.update(Message::ShellMenu(Some(crate::ShellMenu::Profile)));
    let msgs = clicks(&app, "Profile");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Profile { gid, .. }) if gid == "me")), "got {msgs:?}");
    let _ = app.update(Message::ShellMenu(None));

    // 4. 프로젝트 팀 브레드크럼 → Page::Team, 프로젝트 개요 멤버 → Page::Profile
    app.projects.insert(
        "p1".into(),
        TaskList { gid: "p1".into(), name: "APM".into(), team: Some(Ref { gid: "tm1".into(), name: "Core Team".into() }), ..Default::default() },
    );
    app.project_overviews.insert(
        "p1".into(),
        ProjectOverview {
            gid: "p1".into(),
            name: "APM".into(),
            owner: Some(UserRef { gid: "u2".into(), name: "Jordan Lee".into(), photo: None }),
            ..Default::default()
        },
    );
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "APM".into() }));
    let msgs = clicks(&app, "Core Team");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Team { gid, .. }) if gid == "tm1")), "got {msgs:?}");

    app.tab_mut().mode = crate::ListMode::Overview;
    let msgs = clicks(&app, "Jordan Lee");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Profile { gid, .. }) if gid == "u2")), "got {msgs:?}");

    // 팀 페이지 멤버 클릭 → Page::Profile
    let _ = app.update(Message::Navigate(Page::Team { gid: "tm1".into(), name: "Core Team".into() }));
    let _ = app.update(Message::TeamDetailLoaded(
        "tm1".into(),
        Ok(TeamDetail {
            gid: "tm1".into(),
            name: "Core Team".into(),
            members: vec![UserRef { gid: "u3".into(), name: "Priya Patel".into(), photo: None }],
            ..Default::default()
        }),
    ));
    let msgs = clicks(&app, "Priya Patel");
    assert!(msgs.iter().any(|m| matches!(m, Message::Navigate(Page::Profile { gid, .. }) if gid == "u3")), "got {msgs:?}");

    // 5. 태스크 패널 전체화면 토글 (Tab+X) 및 Escape 2단계 해제
    let _ = app.update(Message::Navigate(Page::MyTasks));
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::TabKey(true));
    key(&mut app, Key::Character("x".into()), keyboard::Modifiers::empty());
    assert!(app.pane_fullscreen);
    let _ = app.update(Message::TabKey(false));
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(!app.pane_fullscreen, "first Escape exits fullscreen");
    assert!(app.tab().pane.is_some(), "pane stays open after exiting fullscreen");
    key(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.tab().pane.is_none(), "second Escape closes pane");
}

#[test]
fn sse_task_reload_preserves_dirty_draft_edits() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(TaskDetail { row: row("t1", "Original"), notes: "Old body".into(), ..Default::default() })));
    let _ = app.update(Message::TitleEdited("Local title edit".into()));
    let _ = app.update(Message::NotesAction(iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert('!'))));
    assert!(app.draft.as_ref().is_some_and(|d| d.title_dirty && d.notes_dirty));

    // SSE 재로딩이 와도 dirty 상태인 제목·설명은 덮어쓰지 않고 보존한다
    let _ = app.update(Message::TaskLoaded(
        "t1".into(),
        Ok(TaskDetail { row: row("t1", "Remote title"), notes: "Remote body".into(), ..Default::default() }),
    ));
    let d = app.draft.as_ref().unwrap();
    assert_eq!(d.title, "Local title edit");
    assert!(d.notes.text().contains('!'));
}

#[test]
fn multiline_title_sanitize_delete_project_failure_and_starred_sync() {
    let mut app = fixture();
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::TaskLoaded("t1".into(), Ok(TaskDetail { row: row("t1", "Spec"), ..Default::default() })));
    let _ = app.update(Message::TitleEdited("Line 1\r\nLine 2\nLine 3".into()));
    assert_eq!(app.draft.as_ref().unwrap().title, "Line 1 Line 2 Line 3");

    // DeleteProject 실패 시 프로젝트를 유지하고 홈으로 이탈하지 않는다
    app.sidebar.projects.push(crate::ipc::ProjectRef { gid: "p1".into(), name: "APM".into(), color: Some("dark-blue".into()), icon: None });
    app.local.starred.push(crate::localstore::LocalProject { gid: "p1".into(), name: "APM".into(), color: Some("dark-blue".into()), icon: None });
    let _ = app.update(Message::Navigate(Page::Project { gid: "p1".into(), name: "APM".into() }));
    let _ = app.update(Message::DeleteProject("p1".into()));
    assert!(app.sidebar.projects.iter().any(|p| p.gid == "p1"));
    let _ = app.update(Message::ProjectDone(Some("p1".into()), true, Err("403 forbidden".into())));
    assert!(app.sidebar.projects.iter().any(|p| p.gid == "p1"));
    assert_eq!(app.tab().page, Page::Project { gid: "p1".into(), name: "APM".into() });

    // 프로젝트 색/아이콘 변경 시 local.starred 메타도 동기화된다
    let _ = app.update(Message::ProjectColor("p1".into(), "dark-green".into()));
    let _ = app.update(Message::ProjectIcon("p1".into(), "rocket".into()));
    assert_eq!(app.local.starred[0].color.as_deref(), Some("dark-green"));
    assert_eq!(app.local.starred[0].icon.as_deref(), Some("rocket"));

    // 삭제 성공 시 비로소 사이드바에서 제거되고 홈으로 이동한다
    let _ = app.update(Message::ProjectDone(Some("p1".into()), true, Ok(())));
    assert!(!app.sidebar.projects.iter().any(|p| p.gid == "p1"));
    assert_eq!(app.tab().page, Page::Home);
}

#[test]
fn onboarding_no_token_flow_and_non_token_error_separation() {
    let (mut app, _) = App::new();
    app.lang = crate::i18n::Lang::En;
    app.s = crate::i18n::strings(app.lang);

    // 1. 무인증 401 응답 → Conn::NoToken 전이, 초기 오류 메시지는 비워 두고 로그인 카드 렌더링
    let _ = app.update(Message::Booted(Err("no asana token configured (401)".into())));
    assert_eq!(app.conn, Conn::NoToken);
    assert!(app.token_error.is_none());
    {
        let mut ui = sim(&app);
        assert!(ui.find("Sign in to Asana Unofficial").is_ok());
        assert!(ui.find("Create personal access token ↗").is_ok());
        assert!(ui.find("Connect").is_ok());
        assert!(ui.find("Retry").is_ok());
    }
    let link_msgs = press(&app, "Create personal access token ↗");
    assert!(
        link_msgs.iter().any(|m| matches!(m, Message::OpenUrl(u) if u == "https://app.asana.com/0/my-apps")),
        "{link_msgs:?}"
    );

    // 2. 빈 토큰 제출 시 오류 메시지 설정 및 화면 표시
    let _ = app.update(Message::TokenSubmit);
    assert!(!app.token_busy);
    assert!(app.token_error.as_deref().is_some_and(|e| e.contains("personal access token")));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Please enter your personal access token.").is_ok());
    }

    // 3. Conn::NoToken 상태에서 전역 워크스페이스 단축키가 입력을 가로채지 않음
    key(&mut app, Key::Character("k".into()), keyboard::Modifiers::CTRL);
    assert!(!app.search_open, "Ctrl+K must not open search during onboarding");
    key(&mut app, Key::Character("f".into()), keyboard::Modifiers::CTRL);
    assert!(!app.search_open, "Ctrl+F must not open search during onboarding");

    // 4. 토큰 입력 시 오류 초기화 → 저장 실패(Err) 시 오류 표시 및 입력 보존
    let _ = app.update(Message::TokenInput("2/1234567890abcdef".into()));
    assert!(app.token_error.is_none());
    assert_eq!(app.token_input, "2/1234567890abcdef");
    let _ = app.update(Message::TokenSubmit);
    assert!(app.token_busy);
    let _ = app.update(Message::TokenSaved(Err("invalid token (401)".into())));
    assert!(!app.token_busy);
    assert_eq!(app.token_input, "2/1234567890abcdef", "input preserved on error");
    assert_eq!(app.token_error.as_deref(), Some("invalid token (401)"));
    {
        let mut ui = sim(&app);
        assert!(ui.find("invalid token (401)").is_ok());
    }

    // 5. 저장 성공(Ok) 시 입력 초기화, 토스트 표시, Conn::Connecting 재시도 전이
    let _ = app.update(Message::TokenSaved(Ok(Ref { gid: "u1".into(), name: "Sam".into() })));
    assert!(!app.token_busy);
    assert!(app.token_input.is_empty());
    assert!(app.token_error.is_none());
    assert_eq!(app.conn, Conn::Connecting);
    assert!(app.toast.as_deref().is_some_and(|t| t.contains("Sam")));

    // 6. 일반 소켓 오류는 Conn::Failed 로 유지
    let sock_err = "daemon socket /run/user/1000/asana-desktop.sock: Connection refused";
    let _ = app.update(Message::Booted(Err(sock_err.into())));
    assert_eq!(app.conn, Conn::Failed(sock_err.into()));
}

#[test]
fn deeplink_cold_boot_and_running_external_open() {
    let (mut app, _) = App::new();
    let me = crate::ipc::Me {
        gid: "10".into(),
        name: "Sam".into(),
        email: "sam@example.com".into(),
        photo: None,
        workspaces: vec![
            Ref { gid: "100".into(), name: "Main WS".into() },
            Ref { gid: "200".into(), name: "Other WS".into() },
        ],
        workspace: Ref { gid: "100".into(), name: "Main WS".into() },
    };

    // 1. 연결 전 들어온 딥링크는 pending_deeplink 에 보관됐다가 Booted 직후 적용된다
    let _ = app.update(Message::ExternalOpen(Some(
        "https://app.asana.com/1/100/project/500/board/999/task/600/comment/700".into(),
    )));
    assert!(app.pending_deeplink.is_some());

    let _ = app.update(Message::Booted(Ok(me)));
    assert!(app.pending_deeplink.is_none());
    assert_eq!(app.tab().page, Page::Project { gid: "500".into(), name: String::new() });
    assert_eq!(app.tab().mode, crate::ListMode::Board);
    assert_eq!(app.tab().pane.as_deref(), Some("600"));
    assert_eq!(app.highlighted_comment.as_deref(), Some("700"));

    // 2. 프로젝트 로드 완료 시 빈 탭 이름이 서버 이름으로 채워진다
    let _ = app.update(Message::ProjectLoaded(
        "500".into(),
        Ok(TaskList { gid: "500".into(), name: "Backend Roadmap".into(), ..Default::default() }),
    ));
    assert_eq!(app.tab().page, Page::Project { gid: "500".into(), name: "Backend Roadmap".into() });

    // 3. 실행 중 다른 워크스페이스 링크 수신 시 워크스페이스 전환 후 해당 페이지·태스크로 이동
    let _ = app.update(Message::ExternalOpen(Some("https://app.asana.com/1/200/inbox/800/item/900/story/901".into())));
    assert_eq!(app.workspace(), "200");
    assert_eq!(app.tab().page, Page::Inbox);
    assert_eq!(app.tab().pane.as_deref(), Some("900"));
    assert_eq!(app.highlighted_comment.as_deref(), Some("901"));

    // 4. 구형 프로필·포트폴리오·작업 전용 링크 이동
    let _ = app.update(Message::ExternalOpen(Some("https://app.asana.com/0/portfolio/777/list".into())));
    assert_eq!(app.tab().page, Page::Portfolio { gid: "777".into(), name: String::new() });
    assert_eq!(app.tab().pane, None);
    assert_eq!(app.highlighted_comment, None);

    let _ = app.update(Message::ExternalOpen(Some("https://app.asana.com/0/0/444/555".into())));
    assert_eq!(app.tab().page, Page::Portfolio { gid: "777".into(), name: String::new() });
    assert_eq!(app.tab().pane.as_deref(), Some("444"));
    assert_eq!(app.highlighted_comment.as_deref(), Some("555"));

    // 5. 앱 미지원 웹 전용 링크(messages, rules 등)는 현재 화면 상태를 깨뜨리지 않고 브라우저 폴백
    let _ = app.update(Message::ExternalOpen(Some("https://app.asana.com/1/200/project/500/messages".into())));
    assert_eq!(app.tab().page, Page::Portfolio { gid: "777".into(), name: String::new() });
    assert_eq!(app.tab().pane.as_deref(), Some("444"));
}

#[test]
fn desktop_notification_activation_opens_task_project_or_inbox() {
    let mut app = fixture();
    app.inbox = Some(vec![crate::ipc::Notification {
        gid: "n1".into(),
        is_read: false,
        story_gid: Some("s1".into()),
        work_objects: vec![crate::ipc::WorkObject {
            gid: "t1".into(),
            name: "테스트 작업".into(),
            resource_type: "task".into(),
            ..Default::default()
        }],
        ..Default::default()
    }]);

    // 1. 작업 알림 클릭 → 수신함 이동 + 읽음 처리 + 작업 패널 열기 + 댓글 강조
    let _ = app.update(Message::NotifyActivated(crate::notify::Action::Task {
        task_gid: "t1".into(),
        story_gid: Some("s1".into()),
    }));
    assert_eq!(app.tab().page, Page::Inbox);
    assert_eq!(app.tab().pane.as_deref(), Some("t1"));
    assert_eq!(app.highlighted_comment.as_deref(), Some("s1"));
    assert!(app.inbox.as_ref().unwrap()[0].is_read);

    // 2. 프로젝트 알림 클릭 → 해당 프로젝트 페이지로 이동
    let _ = app.update(Message::NotifyActivated(crate::notify::Action::Project {
        gid: "p1".into(),
        name: "Website relaunch".into(),
    }));
    assert_eq!(app.tab().page, Page::Project { gid: "p1".into(), name: "Website relaunch".into() });

    // 3. 묶음 알림 클릭 → 수신함으로 이동
    let _ = app.update(Message::NotifyActivated(crate::notify::Action::Inbox));
    assert_eq!(app.tab().page, Page::Inbox);
}

#[test]
fn table_column_resize_drag_clamp_reset_and_renders() {
    use crate::viewopts::{ColId, ColWidthTarget};

    let mut app = fixture();
    // 1. Projects 열 드래그 리사이즈(+120px)
    let _ = app.update(Message::ColResizeStart(ColWidthTarget::Col(ColId::Projects), 199.0));
    assert!(app.col_resizing.is_some());
    let _ = app.update(Message::ColResizeMove(400.0));
    let _ = app.update(Message::ColResizeMove(520.0));
    let _ = app.update(Message::ColResizeEnd);
    assert!(app.col_resizing.is_none());
    assert_eq!(app.view_opts().col_widths.get(&ColId::Projects).copied(), Some(319.0));

    // 열 머리글 메뉴에 "Reset column width" 항목이 노출되고 클릭 시 초기화된다
    let _ = app.update(Message::ViewMenu(Some(crate::viewopts::Menu::Column(Some(ColId::Projects)))));
    let msgs = clicks(&app, "Reset column width");
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            Message::ViewSet(crate::viewopts::Change::ResetColWidth(ColWidthTarget::Col(ColId::Projects)))
        )),
        "got {msgs:?}"
    );
    let _ = app.update(Message::ViewMenu(None));

    // 2. 극단값 클램프 및 더블클릭 초기화
    let _ = app.update(Message::ColResizeStart(ColWidthTarget::Col(ColId::Due), 119.0));
    let _ = app.update(Message::ColResizeMove(300.0));
    let _ = app.update(Message::ColResizeMove(50.0)); // -250 → COL_MIN(64)
    assert_eq!(app.view_opts().col_widths.get(&ColId::Due).copied(), Some(crate::list::COL_MIN));
    let _ = app.update(Message::ColResizeReset(ColWidthTarget::Col(ColId::Due)));
    assert!(!app.view_opts().col_widths.contains_key(&ColId::Due));

    // 3. 이름 열 + 여러 열을 크게 넓혀 가로 스크롤 상태에서도 레이아웃·렌더링이 깨지지 않는다
    let _ = app.update(Message::ColResizeStart(ColWidthTarget::Name, 500.0));
    let _ = app.update(Message::ColResizeMove(100.0));
    let _ = app.update(Message::ColResizeMove(700.0)); // +600 → 1100
    let _ = app.update(Message::ColResizeEnd);
    assert_eq!(app.view_opts().name_width, Some(1100.0));

    let _ = app.update(Message::ColResizeStart(ColWidthTarget::Col(ColId::Visibility), 170.0));
    let _ = app.update(Message::ColResizeMove(100.0));
    let _ = app.update(Message::ColResizeMove(900.0)); // clamp COL_MAX(600)
    let _ = app.update(Message::ColResizeEnd);
    assert_eq!(app.view_opts().col_widths.get(&ColId::Visibility).copied(), Some(crate::list::COL_MAX));

    let _ = sim(&app);
}

#[test]
fn hover_pane_project_remove_grip_and_absolute_time() {
    let mut app = fixture();
    // 1. 태스크 패널 프로젝트 행 호버 시 unhover 레이스 없이 상태가 유지되고 렌더링된다
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::PaneProjHover(Some("p1".into())));
    assert_eq!(app.pane_proj_hover.as_deref(), Some("p1"));
    let _ = app.update(Message::PaneProjHover(Some("p2".into())));
    let _ = app.update(Message::PaneProjUnhover("p1".into()));
    assert_eq!(app.pane_proj_hover.as_deref(), Some("p2"));
    let _ = sim(&app);
    let _ = app.update(Message::PaneProjUnhover("p2".into()));
    assert_eq!(app.pane_proj_hover, None);

    // 2. 리사이즈 경계선 호버 상태 전환
    let _ = app.update(Message::GripHover(Some(crate::shell::Divider::Sidebar)));
    assert_eq!(app.grip_hover, Some(crate::shell::Divider::Sidebar));
    let _ = app.update(Message::GripHover(Some(crate::shell::Divider::Pane)));
    let _ = app.update(Message::GripUnhover(crate::shell::Divider::Sidebar));
    assert_eq!(app.grip_hover, Some(crate::shell::Divider::Pane));
    let _ = app.update(Message::GripUnhover(crate::shell::Divider::Pane));
    assert_eq!(app.grip_hover, None);

    // 3. 댓글 절대 시각 포맷
    let en = crate::dates::absolute_time("2026-11-27T08:18:00Z", crate::i18n::Lang::En);
    assert!(en.contains("2026 at "), "got {en}");
    let ko = crate::dates::absolute_time("2026-11-27T08:18:00Z", crate::i18n::Lang::Ko);
    assert!(ko.contains("2026년"), "got {ko}");

    // 4. 목록에서 Tab+U 는 행 섹션 이동 메뉴를 열고, PaneMoveSection 이 메뉴를 닫는다
    let _ = app.update(Message::ClosePane);
    let _ = app.update(Message::Select("t1".into()));
    let _ = app.update(Message::TabKey(true));
    let _ = app.update(Message::Key(iced::keyboard::Key::Character("u".into()), iced::keyboard::Modifiers::empty(), false));
    let _ = app.update(Message::TabKey(false));
    assert_eq!(app.row_section_menu.as_deref(), Some("t1"));
    let _ = sim(&app);
    let _ = app.update(Message::PaneMoveSection("t1".into(), "s2".into()));
    assert_eq!(app.row_section_menu, None);

    // 5. 반응 알약 호버 조회 결과 저장, 캐시가 있어도 재호버 시 재조회(로딩 중 중복 방지·기존 값 유지)
    let _ = app.update(Message::OpenTask("t1".into()));
    let _ = app.update(Message::ReactionUsersLoaded(
        "st1".into(),
        "👍".into(),
        Ok(vec![
            crate::ipc::UserRef { gid: "u1".into(), name: "Me".into(), photo: None },
            crate::ipc::UserRef { gid: "u2".into(), name: "Bob".into(), photo: None },
        ]),
    ));
    let rx_key = ("st1".into(), "👍".into());
    assert_eq!(app.reaction_users.get(&rx_key).map(Vec::len), Some(2));
    let t_re = app.update(Message::ReactionHover("st1".into(), "👍".into()));
    assert!(t_re.units() > 0, "cached ReactionHover should re-fetch from daemon");
    assert!(app.reaction_loading.contains(&rx_key));
    assert_eq!(app.reaction_users.get(&rx_key).map(Vec::len), Some(2), "existing cached value stays while loading");
    let t_dup = app.update(Message::ReactionHover("st1".into(), "👍".into()));
    assert_eq!(t_dup.units(), 0, "in-flight ReactionHover should not duplicate");
    let _ = app.update(Message::ReactionUsersLoaded("st1".into(), "👍".into(), Ok(vec![
        crate::ipc::UserRef { gid: "u1".into(), name: "Me".into(), photo: None },
    ])));
    assert!(!app.reaction_loading.contains(&rx_key));
    assert_eq!(app.reaction_users.get(&rx_key).map(Vec::len), Some(1));
    let _ = sim(&app);

    // 6. 보드 카드 좋아요 사용자 지연 조회 저장, 캐시가 있어도 재조회(로딩 중 중복 방지) 및 LikeTask 시 무효화
    let users = vec![
        crate::ipc::UserRef { gid: "u1".into(), name: "Alex".into(), photo: None },
        crate::ipc::UserRef { gid: "u2".into(), name: "Bob".into(), photo: None },
    ];
    assert_eq!(crate::widgets::format_user_list(&users, "u1", false).as_deref(), Some("You and Bob"));
    assert_eq!(crate::widgets::format_user_list(&users, "u1", true).as_deref(), Some("나, Bob"));
    let _ = app.update(Message::TaskLikesLoaded("t1".into(), Ok(users)));
    assert_eq!(app.task_likes.get("t1").map(Vec::len), Some(2));
    let t_re = app.update(Message::TaskLikesHover("t1".into()));
    assert!(t_re.units() > 0, "cached TaskLikesHover should re-fetch from daemon");
    assert!(app.task_likes_loading.contains("t1"));
    assert_eq!(app.task_likes.get("t1").map(Vec::len), Some(2), "existing cached likes stay while loading");
    let t_dup = app.update(Message::TaskLikesHover("t1".into()));
    assert_eq!(t_dup.units(), 0, "in-flight TaskLikesHover should not duplicate");
    let _ = app.update(Message::LikeTask("t1".into()));
    assert!(!app.task_likes.contains_key("t1"));
    assert!(!app.task_likes_loading.contains("t1"));
}

#[test]
fn comment_reply_and_edit_preview_toggle() {
    use crate::{Fmt, MentionTarget};
    let mut app = comments_app();

    // 1. 댓글 입력창: 비어 있을 때는 미리보기가 켜지지 않는다
    apply(&mut app, vec![Message::ToggleCommentPreview(MentionTarget::Comment)]);
    assert!(app.draft.as_ref().unwrap().comment_preview.is_none());

    // 리치 마크다운 입력 후 Preview 버튼 클릭 → HTML 렌더링 뷰 + Edit 버튼 표시
    let sample = "**굵게** [문서](https://example.com)\n- 항목 1";
    app.draft.as_mut().unwrap().comment = iced::widget::text_editor::Content::with_text(sample);
    let msgs = clicks(&app, "Preview");
    assert!(msgs.iter().any(|m| matches!(m, Message::ToggleCommentPreview(MentionTarget::Comment))), "got {msgs:?}");
    apply(&mut app, msgs);
    let blocks = app.draft.as_ref().unwrap().comment_preview.as_ref().expect("comment preview enabled");
    assert_eq!(blocks.len(), 2);
    assert!(matches!(&blocks[0], crate::html::Block::Para(inlines) if inlines.iter().any(|i| i.bold && i.text == "굵게") && inlines.iter().any(|i| matches!(&i.link, Some(crate::html::Link::Url(u)) if u == "https://example.com"))));
    assert!(matches!(&blocks[1], crate::html::Block::Item { ordered: false, content, .. } if content.iter().any(|i| i.text == "항목 1")));
    {
        let mut ui = tall(&app);
        assert!(ui.find("Edit").is_ok());
        assert!(ui.find("•").is_ok());
    }

    // Edit 클릭 → 편집 복귀(작성 원문 유지)
    let msgs = clicks(&app, "Edit");
    assert!(msgs.iter().any(|m| matches!(m, Message::ToggleCommentPreview(MentionTarget::Comment))), "got {msgs:?}");
    apply(&mut app, msgs);
    assert!(app.draft.as_ref().unwrap().comment_preview.is_none());
    assert_eq!(app.draft.as_ref().unwrap().comment.text().trim(), sample);

    // 미리보기 상태에서 전송해도 comment_preview 가 깔끔히 해제된다
    apply(&mut app, vec![Message::ToggleCommentPreview(MentionTarget::Comment), Message::CommentSubmit]);
    assert!(app.draft.as_ref().unwrap().comment_preview.is_none());

    // 2. 답글 입력창 미리보기 토글
    app.details.get_mut("t1").unwrap().stories[0].comment_gid = Some("cm1".into());
    apply(&mut app, vec![Message::StoryReplyStart("t1".into(), "s1".into())]);
    app.story_reply.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("`code` [링크](https://a.io)");
    apply(&mut app, vec![Message::ToggleCommentPreview(MentionTarget::StoryReply)]);
    assert!(app.story_reply.as_ref().unwrap().preview.as_ref().is_some_and(|b| !b.is_empty()));
    assert!(tall(&app).find("Edit").is_ok());
    apply(&mut app, vec![Message::ToggleCommentPreview(MentionTarget::StoryReply)]);
    assert!(app.story_reply.as_ref().unwrap().preview.is_none());
    apply(&mut app, vec![Message::StoryReplyCancel]);

    // 3. 댓글 수정 입력창 미리보기 토글 및 서식 버튼 클릭 시 편집 자동 복귀
    apply(&mut app, vec![Message::StoryEditStart("t1".into(), "s1".into())]);
    app.story_edit.as_mut().unwrap().content = iced::widget::text_editor::Content::with_text("**수정된 댓글**");
    apply(&mut app, vec![Message::ToggleCommentPreview(MentionTarget::StoryEdit)]);
    assert!(app.story_edit.as_ref().unwrap().preview.as_ref().is_some_and(|b| !b.is_empty()));
    apply(&mut app, vec![Message::StoryEditFormat(Fmt::Bold)]);
    assert!(app.story_edit.as_ref().unwrap().preview.is_none());
}

#[test]
fn signed_avatar_url_reuses_cache_across_comment_add_and_edit() {
    use crate::ipc::{Story, UserRef};

    // 1. 서명·만료 쿼리만 다른 URL 은 같은 캐시 키로 정규화되고, 식별 쿼리(asset_id, v)는 보존된다
    let photo_v1 = "https://asanausercontent.com/us1/1/profile_photos/2/abc_60x60.png?e=1700000100&v=0&t=AAA";
    let photo_v2 = "https://asanausercontent.com/us1/1/profile_photos/2/abc_60x60.png?e=1700000999&v=0&t=BBB";
    assert_eq!(crate::image_cache_key(photo_v1), crate::image_cache_key(photo_v2));
    assert_eq!(
        crate::image_cache_key("https://bucket.s3.amazonaws.com/a/b.png?X-Amz-Date=1&X-Amz-Signature=x"),
        "https://bucket.s3.amazonaws.com/a/b.png"
    );
    assert_ne!(
        crate::image_cache_key("https://app.asana.com/app/asana/-/get_asset?asset_id=1"),
        crate::image_cache_key("https://app.asana.com/app/asana/-/get_asset?asset_id=2")
    );

    let mut app = comments_app();
    app.me.as_mut().unwrap().photo = Some(photo_v1.into());
    let _ = app.update(Message::ImageLoaded(photo_v1.into(), Ok(vec![1, 2, 3, 4])));
    assert!(app.cached_image(photo_v1).is_some());
    assert!(app.cached_image(photo_v2).is_some(), "서명 쿼리가 바뀐 URL 도 캐시 히트해야 한다");

    // 2. 댓글 등록 응답에 새로 서명된 URL 이 와도 캐시 히트되어 중복 로드하지 않는다
    let added = Story {
        gid: "s_new".into(),
        kind: "comment".into(),
        text: "hello".into(),
        created_by: Some(UserRef { gid: "me".into(), name: "Sam".into(), photo: Some(photo_v2.into()) }),
        ..Default::default()
    };
    let _ = app.update(Message::CommentAdded("t1".into(), None, Ok(added)));
    assert!(app.pending_images.is_empty(), "이미 캐시된 아바타는 다시 요청하지 않는다");

    // 3. 캐시에 없는 작성자의 댓글 등록 응답이면 이미지 로드를 즉시 트리거한다
    let other_url = "https://asanausercontent.com/us1/1/profile_photos/9/other_60x60.png?e=1&v=0&t=X";
    let other_added = Story {
        gid: "s_other".into(),
        kind: "comment".into(),
        text: "from other".into(),
        created_by: Some(UserRef { gid: "u9".into(), name: "Other".into(), photo: Some(other_url.into()) }),
        ..Default::default()
    };
    let _ = app.update(Message::CommentAdded("t1".into(), None, Ok(other_added)));
    assert!(app.pending_images.contains(&crate::image_cache_key(other_url)));

    // 4. 댓글 수정 응답에 새 서명 URL 이나 photo=None 이 와도 아바타가 유지된다
    app.details.get_mut("t1").unwrap().stories[0].created_by =
        Some(UserRef { gid: "me".into(), name: "Sam".into(), photo: Some(photo_v1.into()) });
    let edited_resigned = Story {
        gid: "s1".into(),
        kind: "comment".into(),
        text: "edited 1".into(),
        is_edited: true,
        created_by: Some(UserRef { gid: "me".into(), name: "Sam".into(), photo: Some(photo_v2.into()) }),
        ..Default::default()
    };
    let _ = app.update(Message::StoryUpdated("t1".into(), Ok(edited_resigned)));
    let after1 = app.details.get("t1").unwrap().stories[0].created_by.as_ref().unwrap().photo.as_deref().unwrap();
    assert!(app.cached_image(after1).is_some());

    let edited_null_photo = Story {
        gid: "s1".into(),
        kind: "comment".into(),
        text: "edited 2".into(),
        is_edited: true,
        created_by: Some(UserRef { gid: "me".into(), name: "Sam".into(), photo: None }),
        ..Default::default()
    };
    let _ = app.update(Message::StoryUpdated("t1".into(), Ok(edited_null_photo)));
    let after2 = app.details.get("t1").unwrap().stories[0].created_by.as_ref().unwrap().photo.as_deref();
    assert_eq!(after2, Some(photo_v2), "응답에 photo 가 비어도 기존 아바타 URL 을 유지한다");
}

#[test]
fn loading_state_detection_and_frame_phase_cycle() {
    use crate::ListMode;
    use crate::ipc::ProjectOverview;
    let mut app = fixture();
    // 1. 연결 중에는 로딩 활성, 토큰 미입력/연결 실패 시에는 비활성
    app.conn = Conn::Connecting;
    assert!(app.is_loading());
    app.conn = Conn::NoToken;
    assert!(!app.is_loading());

    // 2. 준비 완료 + 데이터가 이미 있는 화면에서는 유휴(로딩 비활성)
    app.conn = Conn::Ready;
    assert!(!app.is_loading());

    // 3. 미로딩 프로젝트로 이동하면 로딩 활성, 오류 또는 데이터 도착 시 즉시 비활성
    app.tab_mut().page = Page::Project { gid: "p_new".into(), name: "New".into() };
    app.tab_mut().mode = ListMode::List;
    assert!(app.is_loading());
    app.project_errors.insert("p_new".into(), "boom".into());
    assert!(!app.is_loading(), "오류 화면에서는 로딩 애니메이션을 꺼야 한다");
    app.project_errors.remove("p_new");
    app.projects.insert("p_new".into(), TaskList { gid: "p_new".into(), name: "New".into(), ..Default::default() });
    assert!(!app.is_loading());

    // 4. Overview 모드는 project_overviews 기준으로 판별
    app.tab_mut().mode = ListMode::Overview;
    assert!(app.is_loading());
    app.project_overviews.insert("p_new".into(), ProjectOverview::default());
    assert!(!app.is_loading());

    // 5. 우측 태스크 패널·검색 팝오버 로딩 판별
    app.tab_mut().pane = Some("t_loading".into());
    assert!(app.is_loading());
    app.tab_mut().pane = None;
    assert!(!app.is_loading());

    app.search_open = true;
    app.search_results = None;
    assert!(app.is_loading());
    app.search_open = false;
    assert!(!app.is_loading());

    // 6. 프레임 틱으로 위상(0.0..1.0)이 진행되고, 500ms 이상 공백 뒤 새 로딩이면 0.0 부터 재시작
    let t0 = std::time::Instant::now();
    let _ = app.update(Message::LoadingFrame(t0));
    assert!((app.loading_phase - 0.0).abs() < 1e-4);
    let _ = app.update(Message::LoadingFrame(t0 + std::time::Duration::from_millis(362)));
    assert!(app.loading_phase > 0.2 && app.loading_phase < 0.35);
    let _ = app.update(Message::LoadingFrame(t0 + std::time::Duration::from_millis(1200)));
    assert!((app.loading_phase - 0.0).abs() < 1e-4, "500ms 이상 멈췄다 재개되면 주기를 처음부터 시작한다");
}

#[test]
fn skeleton_and_spinner_views_render_in_light_and_dark() {
    use crate::ListMode;
    use crate::theme::Palette;
    for dark in [false, true] {
        let mut app = fixture();
        app.pal = if dark { Palette::DARK } else { Palette::LIGHT };
        app.loading_phase = 0.42;

        // 연결 중 중앙 스피너
        app.conn = Conn::Connecting;
        let _ = sim(&app);

        // 프로젝트 각 보기 모드 스켈레톤
        app.conn = Conn::Ready;
        app.tab_mut().page = Page::Project { gid: "p_wait".into(), name: "Wait".into() };
        for mode in [ListMode::List, ListMode::Board, ListMode::Calendar, ListMode::Dashboard, ListMode::Timeline, ListMode::Overview] {
            app.tab_mut().mode = mode;
            let _ = sim(&app);
        }

        // 수신함·홈·프로젝트 목록·상세 패널 스켈레톤
        app.inbox = None;
        app.tab_mut().page = Page::Inbox;
        let _ = sim(&app);

        app.my_tasks = None;
        app.tab_mut().page = Page::Home;
        let _ = sim(&app);

        app.projects_list = None;
        app.tab_mut().page = Page::Projects;
        app.tab_mut().pane = Some("t_wait".into());
        let _ = sim(&app);
    }
}

#[test]
fn inbox_project_bundle_shows_unread_indicators_and_mark_read() {
    use crate::ipc::{Notification, ProjectRef, UserRef, WorkObject};
    let mut app = fixture();
    let proj = ProjectRef { gid: "p1".into(), name: "JENNIFER5 AI".into(), color: Some("light-red".into()), icon: None };
    let make = |gid: &str, task: &str, name: &str, read: bool| Notification {
        gid: gid.into(),
        created_at: "2026-12-10T01:00:00Z".into(),
        story_resource_subtype: "added_to_project".into(),
        is_read: read,
        created_by: Some(UserRef { gid: "u1".into(), name: "Alice".into(), photo: None }),
        project: Some(proj.clone()),
        work_objects: vec![WorkObject { gid: task.into(), name: name.into(), resource_type: "task".into(), ..Default::default() }],
        ..Default::default()
    };
    // 번들 4건(1번째·4번째 안 읽음) + 다른 작업의 별도 댓글 알림 1건(안 읽음)
    let mut unrelated = make("n_other", "t1", "Task 1", false);
    unrelated.story_resource_subtype = "comment_added".into();
    unrelated.story_text = "separate comment".into();
    app.inbox = Some(vec![
        make("n1", "t1", "Task 1", false),
        make("n2", "t2", "Task 2", true),
        make("n3", "t3", "Task 3", true),
        make("n4", "t4", "Task 4", false),
        unrelated,
    ]);
    let _ = app.update(Message::Navigate(Page::Inbox));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Show more tasks · 1 unread").is_ok(), "접힌 번들에 안 읽은 작업 수 표시");
        assert!(ui.find("Mark read").is_err(), "hover 전에는 읽음 표시 버튼 숨김");
    }
    let _ = app.update(Message::Hover(Some("n1".into())));
    {
        let mut ui = sim(&app);
        assert!(ui.find("Mark read").is_ok(), "번들 hover 시 읽음 표시 버튼 노출");
    }
    let msgs = press(&app, "Mark read");
    assert!(msgs.iter().any(|m| matches!(m, Message::InboxMarkRead(g) if g == &vec!["n1".to_string(), "n4".to_string()])), "{msgs:?}");
    apply(&mut app, msgs);
    let items = app.inbox.as_ref().unwrap();
    assert!(items.iter().find(|n| n.gid == "n1").unwrap().is_read);
    assert!(items.iter().find(|n| n.gid == "n4").unwrap().is_read);
    assert!(!items.iter().find(|n| n.gid == "n_other").unwrap().is_read, "번들 외 별도 알림은 유지");
    {
        let mut ui = sim(&app);
        assert!(ui.find("Show more tasks · 1 unread").is_err());
        assert!(ui.find("Show more tasks").is_ok());
        assert!(ui.find("Mark read").is_err());
    }
}






#[test]
fn latin_key_maps_non_latin_layout_to_physical_key() {
    use iced::keyboard::key::{Code, Physical};
    // 두벌식 ㅠ(물리 B 자리) → 단축키는 b 로 본다
    assert_eq!(crate::latin_key(Key::Character("ㅠ".into()), Physical::Code(Code::KeyB)), Key::Character("b".into()));
    // 키릴 и(물리 B 자리)도 같다
    assert_eq!(crate::latin_key(Key::Character("и".into()), Physical::Code(Code::KeyB)), Key::Character("b".into()));
    // 라틴 글자·기호·이름 있는 키는 그대로
    assert_eq!(crate::latin_key(Key::Character("k".into()), Physical::Code(Code::KeyK)), Key::Character("k".into()));
    assert_eq!(crate::latin_key(Key::Character("K".into()), Physical::Code(Code::KeyK)), Key::Character("K".into()));
    assert_eq!(crate::latin_key(Key::Character("/".into()), Physical::Code(Code::Slash)), Key::Character("/".into()));
    assert_eq!(crate::latin_key(Key::Named(Named::Enter), Physical::Code(Code::Enter)), Key::Named(Named::Enter));
    // 물리 키를 모르면 손대지 않는다
    let unknown = Physical::Unidentified(keyboard::key::NativeCode::Unidentified);
    assert_eq!(crate::latin_key(Key::Character("ㅠ".into()), unknown), Key::Character("ㅠ".into()));
}

#[test]
fn english_counts_use_singular_for_one() {
    assert_eq!(crate::i18n::en_plural(0, "task", "tasks"), "tasks");
    assert_eq!(crate::i18n::en_plural(1, "task", "tasks"), "task");
    assert_eq!(crate::i18n::en_plural(2, "task", "tasks"), "tasks");
    // 홈 머리글: 완료 1개일 때 "1 task completed"
    let mut app = fixture();
    let now = chrono::Local::now().to_rfc3339();
    if let Some(l) = app.my_tasks.as_mut() {
        l.tasks[0].completed = true;
        l.tasks[0].completed_at = Some(now);
    }
    let _ = app.navigate(Page::Home);
    let mut ui = sim(&app);
    assert!(ui.find("1 task completed").is_ok());
}

#[test]
fn ellipsize_budgets_wide_glyphs_by_width_not_char_count() {
    use crate::widgets::{ellipsize, fits};
    // 라틴: 예전과 같다(예산 = 글자 수)
    assert_eq!(ellipsize("abcdef", 6), "abcdef");
    assert_eq!(ellipsize("abcdefg", 6), "abcde…");
    // 한글은 한 글자가 라틴 1.7글자 폭: 예산 10 이면 5글자(8.5)까지 들어가고 6글자(10.2)는 줄인다
    assert!(fits("가나다라마", 10));
    assert!(!fits("가나다라마바", 10));
    assert_eq!(ellipsize("가나다라마", 10), "가나다라마");
    assert_eq!(ellipsize("가나다라마바사아자차", 10), "가나다라마…");
    // 섞인 제목: 줄인 결과의 폭이 예산을 넘지 않는다
    let out = ellipsize("[asana-desktop 테스트] 릴리즈 노트 작성 및 배포 일정 확인", 24);
    assert!(out.ends_with('…'), "{out}");
    assert!(fits(out.trim_end_matches('…'), 23), "{out}");
    // 예산 0·1 에서도 패닉 없이 줄임표만
    assert_eq!(ellipsize("가나다", 1), "…");
    assert_eq!(ellipsize("가나다", 0), "…");
    assert_eq!(ellipsize("", 0), "");
}

/// AGENTS.md "유휴 작업 0" 을 소스에서 지킨다: 무필터 `event::listen(` 금지(필요한 키만 `event::listen_with`),
/// 상시 타이머 금지 — `time::every(` 는 편집 중 dirty 일 때만 도는 저장 타이머 한 곳뿐이어야 한다.
/// 새 타이머·구독이 정말 필요하면 조건부인지 확인한 뒤 이 테스트의 허용 목록을 함께 고친다.
#[test]
fn idle_work_invariant_no_unfiltered_listen_or_extra_timers() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut listens = Vec::new();
    let mut timers = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".rs") || name == "ui_tests.rs" {
            continue;
        }
        for (i, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("event::listen(") {
                listens.push(format!("{name}:{}", i + 1));
            }
            if code.contains("time::every(") {
                timers.push((name.clone(), code.trim().to_string()));
            }
        }
    }
    assert!(listens.is_empty(), "unfiltered event::listen( is not allowed (use event::listen_with): {listens:?}");
    assert_eq!(timers.len(), 1, "only the dirty-draft save timer may use time::every: {timers:?}");
    assert!(timers[0].0 == "main.rs" && timers[0].1.contains("Message::FlushDraft"), "unexpected timer: {timers:?}");
}

/// 기본 크기 창(1280)에서 상세 패널을 열면 목록 폭이 열 합계보다 좁아진다.
/// 이름 칸이 0 으로 접혀 작업 이름이 사라지면 안 되고(고정 폭), 나머지 열은 가로 스크롤로 넘어가야 한다.
#[test]
fn narrow_list_keeps_name_column_and_scrolls_sideways() {
    let mut app = fixture();
    app.width = 1280.0;
    let list = app.my_tasks.clone().unwrap();
    // 패널이 닫혀 있으면 자리가 넉넉하다: 이름 칸이 남는 폭을 채우고 가로 스크롤은 없다
    let (name_w, fixed, scroll_w) = list::layout_probe(&app, &list, list::Kind::MyTasks);
    assert!(!fixed && scroll_w.is_none(), "wide list: name fills, no sideways scroll");
    assert!(name_w >= list::NAME_MIN);

    let _ = app.update(Message::RowClick("t2".into()));
    assert_eq!(app.tab().pane.as_deref(), Some("t2"));
    let (name_w, fixed, scroll_w) = list::layout_probe(&app, &list, list::Kind::MyTasks);
    assert!(fixed, "narrow list: the name column must get a fixed width instead of collapsing to zero");
    assert!(name_w >= list::NAME_MIN, "name column width {name_w}");
    assert!(scroll_w.is_some_and(|w| w > name_w), "the other columns scroll sideways: {scroll_w:?}");

    // 창 폭을 1px 씩 줄여 가도 이름 칸 폭은 튀지 않는다(채움 → 고정 폭으로 넘어가는 경계 포함)
    let mut prev: Option<f32> = None;
    let mut switched = false;
    for w in (1100..=2400).rev() {
        app.width = w as f32;
        let (name_w, fixed, _) = list::layout_probe(&app, &list, list::Kind::MyTasks);
        assert!(name_w >= list::NAME_MIN - 0.01, "width {w}: name column {name_w}");
        if let Some(p) = prev {
            assert!((p - name_w).abs() <= 1.01, "width {w}: name column jumped {p} -> {name_w}");
        }
        switched |= fixed;
        prev = Some(name_w);
    }
    assert!(switched, "the sweep must cross the fill -> fixed switch point");
}

/// 이름 칸이 최소 폭(NAME_MIN)일 때도 이름 뒤 숫자·하위 작업 담당자가 칸 안에 들어간다
/// (글자당 7.5px 로 잡은 예산 기준. 예전에는 바닥 10자가 칸보다 넓어 댓글 아이콘·얼굴이 잘렸다).
/// 목록의 마감일 열(웹 실측 2026-12-10, docs/PARITY.md §9): 한 줄에 들어가는 글은 그대로, 긴 범위는 웹처럼
/// 시작 날짜 / `– 끝` 두 줄로 접는다. 그 한 줄도 안 들어가는 좁은 열에서만 `…` 로 줄인다(글자 중간에서 잘리지 않는다).
#[test]
fn due_cell_wraps_long_ranges_like_the_web_and_ellipsizes_only_when_narrow() {
    // 글자 폭 추정이 웹 실측 폭(12px)과 3px 안에서 맞는다
    for (text, web_px) in [("Today", 32.0), ("Tomorrow", 53.0), ("Yesterday", 53.0), ("Dec 17", 38.0), ("Jan 19, 2027", 69.0), ("Today 5:00pm", 75.0),
        ("Tomorrow 10:00am", 103.0), ("Nov 28 – Dec 16", 89.0), ("Dec 7 – Today 11:50pm", 126.0), ("Dec 20, 2025 – Today", 117.0), ("Today – Dec 11 10:00am", 133.0)]
    {
        let got = list::due_text_px(text);
        assert!((got - web_px).abs() <= 3.0, "{text:?}: estimated {got}px, web {web_px}px");
    }
    // 한국어는 웹을 못 재서 앱 캡처에서 잰 폭과 맞춘다(한글 한 글자 약 10.4px)
    for (text, app_px) in [("일요일", 31.0), ("2026년 10월 31일", 95.0), ("– 2027년 1월 9일", 91.0)] {
        let got = list::due_text_px(text);
        assert!((got - app_px).abs() <= 4.0, "{text:?}: estimated {got}px, captured {app_px}px");
    }
    // 기본 마감일 열(119px): 웹이 한 줄로 그리는 글은 한 줄에 들어간다
    let w = 119.0;
    for ok in ["Today", "Wednesday", "Dec 31, 2027", "Tomorrow 10:00am", "Nov 28 – Dec 16", "Dec 12 – 16", "Today – Dec 14", "내일 오전 10:00", "12월 12일 – 16일"] {
        assert!(list::due_fits(ok, w), "{ok:?} is one line at 120px");
    }
    // 웹이 두 줄로 접는 글은 한 줄에 안 들어가고, 접은 각 줄은 들어간다
    for (first, second) in [("Dec 7", "– Today 11:50pm"), ("Oct 31, 2026", "– Jan 19, 2027"), ("Dec 20, 2025", "– Today"), ("Today", "– Dec 11 10:00am"), ("11월 28일", "– 12월 16일"), ("2026년 10월 31일", "– 2027년 12월 19일")] {
        assert!(!list::due_fits(&format!("{first} {second}"), w), "{first} {second} wraps at 120px");
        assert!(list::due_fits(first, w) && list::due_fits(second, w), "{first:?} / {second:?} each fit one line");
    }

    // 화면: 기본 폭에서 긴 범위는 두 줄(시작 / – 끝)로 그려지고, 한 줄짜리 전체 글은 그려지지 않는다
    let mut app = fixture();
    app.width = 1600.0;
    let today = crate::dates::today();
    let l = app.my_tasks.as_mut().unwrap();
    l.tasks[0].start_on = Some((today - chrono::Duration::days(400)).format("%Y-%m-%d").to_string());
    l.tasks[0].due_on = Some((today + chrono::Duration::days(400)).format("%Y-%m-%d").to_string());
    l.tasks[0].due_at = None;
    let due = crate::dates::due_parts(l.tasks[0].start_on.as_deref(), l.tasks[0].due_on.as_deref(), None, app.s, app.lang, crate::dates::now(), crate::dates::TimeShown::TodayTomorrow)
        .unwrap();
    let (full, first, second) = (due.one_line(), due.start.clone().unwrap(), due.second_line());
    assert!(!list::due_fits(&full, w), "test setup: {full:?} must be longer than the cell");
    {
        let mut ui = sim(&app);
        assert!(ui.find(full.as_str()).is_err(), "the one-line range {full:?} must not be drawn in a 119px cell (it would be clipped)");
        assert!(ui.find(first.as_str()).is_ok(), "first line {first:?}");
        assert!(ui.find(second.as_str()).is_ok(), "second line {second:?}");
    }

    // 열을 최소 폭(COL_MIN)까지 좁히면 각 줄을 `…` 로 줄인다
    use crate::viewopts::{ColId, ColWidthTarget};
    let _ = app.update(Message::ColResizeStart(ColWidthTarget::Col(ColId::Due), 119.0));
    let _ = app.update(Message::ColResizeMove(300.0));
    let _ = app.update(Message::ColResizeMove(50.0));
    let _ = app.update(Message::ColResizeEnd);
    let m = list::COL_MIN - 1.0;
    assert!(!list::due_fits(&second, m), "test setup: {second:?} must not fit the narrowest column");
    let cut = list::due_ellipsize(&second, m);
    assert!(cut.ends_with('…') && list::due_fits(&cut, m), "{cut:?} must fit the narrowest column");
    let mut ui = sim(&app);
    assert!(ui.find(second.as_str()).is_err(), "the full second line must not be drawn in the narrowest column");
    assert!(ui.find(cut.as_str()).is_ok(), "the ellipsized second line {cut:?} must be drawn");
}

/// 실시간 연결이 다시 붙으면(`resync`) 지금 보이는 화면·수신함·열린 작업을 다시 읽는다. 모르는 알림은 아무것도 하지 않는다.
#[test]
fn resync_after_reconnect_reloads_what_is_on_screen() {
    let mut app = fixture();
    let unknown = app.update(Message::Changed(crate::ipc::Changed { resource: "something-new".into(), gid: String::new() }));
    assert_eq!(unknown.units(), 0, "unknown change kinds are ignored");
    let page_only = app.update(Message::Changed(crate::ipc::Changed { resource: crate::ipc::RESYNC.into(), gid: String::new() }));
    assert!(page_only.units() >= 2, "resync reloads the page and the inbox badge: {}", page_only.units());
    let _ = app.update(Message::OpenTask("t1".into()));
    let with_pane = app.update(Message::Changed(crate::ipc::Changed { resource: crate::ipc::RESYNC.into(), gid: String::new() }));
    assert!(with_pane.units() > page_only.units(), "resync also reloads the open task: {} vs {}", with_pane.units(), page_only.units());
}

#[test]
fn name_budget_leaves_room_for_counts_and_assignee_at_min_width() {
    let w = list::NAME_MIN;
    // 숫자 0~1개: 예전과 같은 예산(120 을 비움)
    assert_eq!(list::counts_width(&[0, 0, 0, 0]), 0.0);
    assert_eq!(list::row_name_chars(w, 0.0), 10);
    assert_eq!(list::row_name_chars(w, list::counts_width(&[3, 0, 0, 0])), 10);
    assert_eq!(list::row_name_chars(800.0, list::counts_width(&[3, 0, 0, 0])), 90);
    // 숫자가 늘면 그만큼 이름을 줄여 72 + 이름 + 8 + 숫자가 칸을 넘지 않는다
    for nums in [[2, 2, 0, 0], [2, 2, 3, 0], [12, 34, 5, 1]] {
        let cw = list::counts_width(&nums);
        let chars = list::row_name_chars(w, cw);
        assert!(chars >= 4);
        if chars > 4 {
            assert!(72.0 + chars as f32 * 7.5 + 8.0 + cw <= w, "{nums:?}: {chars} chars + counts {cw} overflow {w}");
        }
    }
    assert!(list::row_name_chars(w, list::counts_width(&[2, 2, 0, 0])) < 10, "two counts must shorten the name at min width");
    // 하위 작업: 126 + 이름 + 담당자 24 + 12 가 (이름 칸 + 24) 안에
    let sub = list::subtask_name_chars(w);
    assert!(126.0 + sub as f32 * 7.5 + 24.0 + 12.0 <= w + 24.0, "subtask name {sub} chars overflow");
    assert_eq!(list::subtask_name_chars(600.0), 60);
}

/// 작업 패널 경계를 끌어 목록이 좁아져도 머리글·탭·툴바 글자가 눌려 잘리지 않는다(들어갈 때만 글자, 아니면 아이콘·메뉴).
#[test]
fn narrow_header_never_clips_labels() {
    use crate::ipc::UserRef;
    use crate::viewopts::{Change, Completion, GroupKey, SortKey};
    let long = "엄청나게 긴 이름을 가진 한국어 프로젝트 제목입니다 그래도 잘리면 안 됩니다";
    for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Ko] {
        for (title, filtered) in [("Alpha", false), (long, true)] {
            let mut app = fixture();
            app.lang = lang;
            app.s = crate::i18n::strings(lang);
            let members = (0..10).map(|i| UserRef { gid: format!("u{i}"), name: format!("User {i}"), photo: None }).collect();
            app.projects.insert("p9".into(), TaskList { gid: "p9".into(), name: title.into(), members, ..Default::default() });
            let _ = app.update(Message::Navigate(Page::Project { gid: "p9".into(), name: title.into() }));
            let _ = app.update(Message::SetMode(crate::ListMode::Dashboard));
            if filtered {
                for c in [Change::Completion(Completion::Completed), Change::Sort(Some(SortKey::DueDate)), Change::Group(GroupKey::Assignee)] {
                    let _ = app.update(Message::ViewSet(c));
                }
            }
            let ko = lang == crate::i18n::Lang::Ko;
            let s = app.s;
            let mut labels: Vec<&str> = vec![s.share, s.customize, s.options, s.add_task, s.overview, s.dashboard, s.messages, s.knowledge, if ko { "상태 설정" } else { "Set status" }];
            if filtered {
                labels.extend(if ko { ["필터: 1", "정렬: 1", "그룹: 1"] } else { ["Filters: 1", "Sorts: 1", "Groups: 1"] });
            } else {
                labels.extend([s.filter, s.sort, s.group]);
            }
            let side = shell::PANEL_W + 1.0;
            let measure = |app: &App, list_w: f32| -> Vec<Option<iced::Rectangle>> {
                let mut ui = Simulator::with_size(iced::Settings::default(), (side + list_w, 1000.0), shell::view(app));
                // 사이드바에도 같은 글자가 있을 수 있어 본문 쪽만 본다
                labels.iter().map(|l| ui.find(*l).ok().map(|t| t.bounds()).filter(|b| b.x > side)).collect()
            };
            app.width = side + 2400.0;
            let wide = measure(&app, 2400.0);
            assert!(wide.iter().all(Option::is_some), "넓으면 다 보인다: {wide:?}");
            let mut list_w = shell::LIST_MIN;
            while list_w <= 1300.0 {
                app.width = side + list_w;
                let got = measure(&app, list_w);
                for ((label, w), g) in labels.iter().zip(&wide).zip(&got) {
                    if let (Some(w), Some(g)) = (w, g) {
                        assert!(g.width >= w.width - 0.5, "{label} 잘림: {} < {} (목록 폭 {list_w})", g.width, w.width);
                        assert!(g.x + g.width <= side + list_w, "{label} 밖으로 나감(목록 폭 {list_w})");
                    }
                }
                assert!(got[5].is_some(), "지금 보는 탭은 늘 보인다(목록 폭 {list_w})");
                list_w += 20.0;
            }
        }
    }
}

#[test]
fn hidden_view_tabs_open_from_more_menu() {
    let mut app = fixture();
    app.projects.insert("p9".into(), TaskList { gid: "p9".into(), name: "Alpha".into(), ..Default::default() });
    let _ = app.update(Message::Navigate(Page::Project { gid: "p9".into(), name: "Alpha".into() }));
    app.width = shell::PANEL_W + 1.0 + shell::LIST_MIN;
    let press = |app: &App, label: &str| -> Vec<Message> {
        let mut ui = Simulator::with_size(iced::Settings::default(), (app.width, 1000.0), shell::view(app));
        ui.click(label).unwrap_or_else(|_| panic!("{label} not clickable"));
        ui.into_messages().collect()
    };
    let more = {
        let mut ui = Simulator::with_size(iced::Settings::default(), (app.width, 1000.0), shell::view(&app));
        assert!(ui.find("Dashboard").is_err(), "좁으면 뒤쪽 탭은 숨는다");
        (1..8).map(|n| format!("{n} more")).find(|l| ui.find(l.as_str()).is_ok()).expect("more tab")
    };
    let msgs = press(&app, &more);
    apply(&mut app, msgs);
    let msgs = press(&app, "Dashboard");
    apply(&mut app, msgs);
    assert_eq!(app.tab().mode, crate::ListMode::Dashboard);
    assert!(app.view_menu.is_none(), "고르면 메뉴가 닫힌다");
}

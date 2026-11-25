//! 헤드리스 상호작용 테스트: 실제 위젯에 클릭·타이핑을 흘려 웹 Asana 와 같은 조작 결과인지 확인한다.
//! 규칙 출처: docs/INTERACTION.md, docs/SHORTCUTS.md

use crate::ipc::{Me, Ref, TaskDetail, TaskList, TaskRow};
use crate::{App, Conn, Message, Page, list, pane, shell};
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
        ui.point_at(iced::Point::new(245.0 + 12.0, y)); // 그리드 왼쪽 여백의 손잡이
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
        work_objects: vec![WorkObject { gid: task.into(), name: format!("Task {task}"), resource_type: "task".into() }],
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
        work_objects: vec![WorkObject { gid: "t1".into(), name: "Write spec card".into(), resource_type: "task".into() }],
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
    let mut ui = sim(&app);
    assert!(ui.find("Set out of office").is_ok() && ui.find("Settings").is_ok());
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
    assert!(ui.find("Incomplete tasks").is_ok() && ui.find("Overdue tasks").is_ok());
}

#[test]
fn inbox_unread_badge_counts_cards() {
    use crate::ipc::{Notification, WorkObject};
    let mut app = fixture();
    let n = |gid: &str, task: &str, read: bool| Notification {
        gid: gid.into(),
        is_read: read,
        work_objects: vec![WorkObject { gid: task.into(), name: task.into(), resource_type: "task".into() }],
        ..Default::default()
    };
    let _ = app.update(Message::InboxLoaded(Ok(vec![n("1", "A", false), n("2", "A", false), n("3", "B", true)])));
    {
        let mut ui = sim(&app);
        assert!(ui.find("1").is_ok(), "one unread card (task A)");
    }
    // 두 번째 목록에 새 안 읽은 알림 — 알림은 테스트에서 꺼져 있고 목록만 바뀐다
    let _ = app.update(Message::InboxLoaded(Ok(vec![n("4", "C", false), n("1", "A", false), n("2", "A", false), n("3", "B", true)])));
    let mut ui = sim(&app);
    assert!(ui.find("2").is_ok(), "two unread cards");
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
        work_objects: vec![WorkObject { gid: task.into(), name: format!("Task {task}"), resource_type: "task".into() }],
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
    m.insert("t1".to_string(), crate::ipc::Counts { comments: 4, attachments: 8, open_subtasks: 2 });
    m.insert("t2".to_string(), crate::ipc::Counts { comments: 0, attachments: 0, open_subtasks: 0 });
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
    let mut ui = sim(&app);
    assert!(ui.find("Unscheduled (2)").is_ok());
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
    use shell::{Divider, LIST_MIN, PANE_MIN, PANE_W, PANEL_W, RAIL_W};
    let mut app = fixture();
    app.width = 1600.0;
    app.tab_mut().pane = Some("t1".into());
    // 사이드바 선(x = 레일 + 패널 폭)과 작업 패널 선(x = 창 폭 - 패널 폭 - 1)을 누르면 끌기가 시작된다
    let msgs = press_at(&app, RAIL_W + PANEL_W);
    assert!(msgs.iter().any(|m| matches!(m, Message::ResizeStart(Divider::Sidebar))), "got {msgs:?}");
    let msgs = press_at(&app, 1600.0 - PANE_W - 1.0);
    assert!(msgs.iter().any(|m| matches!(m, Message::ResizeStart(Divider::Pane))), "got {msgs:?}");
    // 선에서 먼 곳은 손잡이가 아니다
    let msgs = press_at(&app, RAIL_W + PANEL_W + 20.0);
    assert!(!msgs.iter().any(|m| matches!(m, Message::ResizeStart(_))), "got {msgs:?}");

    apply(&mut app, vec![Message::ResizeStart(Divider::Pane), Message::ResizeMove(799.0)]);
    assert_eq!(shell::pane_w(&app), 800.0);
    // 목록 최소 폭과 패널 최소 폭에서 멈춘다
    apply(&mut app, vec![Message::ResizeMove(0.0)]);
    assert_eq!(shell::pane_w(&app), 1600.0 - RAIL_W - (PANEL_W + 1.0) - 2.0 - LIST_MIN);
    apply(&mut app, vec![Message::ResizeMove(1590.0), Message::ResizeEnd]);
    assert_eq!(shell::pane_w(&app), PANE_MIN);
    assert!(app.resizing.is_none());
    // 놓은 뒤의 커서 이동은 폭을 바꾸지 않는다
    apply(&mut app, vec![Message::ResizeMove(900.0)]);
    assert_eq!(shell::pane_w(&app), PANE_MIN);

    apply(&mut app, vec![Message::ResizeStart(Divider::Sidebar), Message::ResizeMove(RAIL_W + 250.0), Message::ResizeEnd]);
    assert_eq!(shell::panel_w(&app), 250.0);
    // 바뀐 위치의 선에서 다시 잡힌다
    let msgs = press_at(&app, RAIL_W + 250.0);
    assert!(msgs.iter().any(|m| matches!(m, Message::ResizeStart(Divider::Sidebar))), "got {msgs:?}");
    // 더블클릭(Reset)은 기본 폭으로
    apply(&mut app, vec![Message::ResizeReset(Divider::Sidebar), Message::ResizeReset(Divider::Pane)]);
    assert_eq!((shell::panel_w(&app), shell::pane_w(&app)), (PANEL_W, PANE_W));

    // 넓은 창에서 정한 폭이라도 좁은 창에서는 목록 몫을 남기고, 손잡이는 실제 선 위에 있다
    app.local.pane_w = Some(1500.0);
    app.width = 1100.0;
    let w = shell::pane_w(&app);
    assert_eq!(w, 1100.0 - RAIL_W - (PANEL_W + 1.0) - 2.0 - LIST_MIN);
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

    // 👍 = 좋아요(앱에서 토글), Reply 는 스레드 API 가 없어 웹으로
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
fn comment_edit_guards() {
    let mut app = comments_app();
    // 바꾸지 않고 저장하면 보내지 않는다(수정 표시도 붙지 않는다)
    apply(&mut app, vec![Message::StoryEditStart("t1".into(), "s1".into()), Message::StoryEditSave]);
    assert!(!app.details["t1"].stories[0].is_edited);
    // 글자 그대로의 * 가 있는 댓글은 앱에서 고치면 기울임이 되므로 웹으로 연다
    app.details.get_mut("t1").unwrap().stories[0].text = "2 * 3 * 4".into();
    let _ = app.update(Message::StoryEditStart("t1".into(), "s1".into()));
    assert!(app.story_edit.is_none());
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

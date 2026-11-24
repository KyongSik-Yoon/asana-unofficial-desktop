//! 태스크 그리드(목록 보기)와 보드 보기. 내 작업·프로젝트가 같이 쓴다.

use crate::dates::{self, DueTone};
use crate::icons::Icon;
use crate::ipc::{Ref, TaskList, TaskRow};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, row_style, t};
use crate::{App, ListMode, Message};
use iced::widget::{button, column, container, mouse_area, row, scrollable, space, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

pub const ADD_INPUT_ID: &str = "add-task-input";
pub const RENAME_ID: &str = "rename-task-input";
pub const SECTION_INPUT_ID: &str = "add-section-input";
pub const SECTION_RENAME_ID: &str = "rename-section-input";
pub const NO_SECTION: &str = "__none__";
const ROW_H: f32 = 36.0;
const COL_DUE: f32 = 119.0;
const COL_COLLAB: f32 = 129.0;
const COL_PROJECTS: f32 = 199.0;
const COL_VIS: f32 = 170.0;
const COL_ASSIGNEE: f32 = 160.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    MyTasks,
    Project,
}

use crate::viewopts::ColId as Col;

fn col_width(c: Col) -> f32 {
    match c {
        Col::Due => COL_DUE,
        Col::Collab => COL_COLLAB,
        Col::Projects => COL_PROJECTS,
        Col::Visibility => COL_VIS,
        Col::Assignee | Col::CreatedBy => COL_ASSIGNEE,
        Col::CreatedOn | Col::Modified | Col::CompletedOn => COL_DUE + 21.0,
    }
}

/// 보기 설정의 열(Options → Show/hide columns)
fn columns(app: &App, kind: Kind) -> Vec<(Col, f32)> {
    app.view_opts().columns(kind == Kind::MyTasks).into_iter().map(|c| (c, col_width(c))).collect()
}

pub fn col_label(app: &App, c: Col) -> &'static str {
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    match c {
        Col::Due => s.col_due,
        Col::Collab => s.col_collab,
        Col::Projects => s.col_projects,
        Col::Visibility => s.col_visibility,
        Col::Assignee => s.col_assignee,
        Col::CreatedBy => if ko { "만든 사람" } else { "Created by" },
        Col::CreatedOn => if ko { "만든 날짜" } else { "Created on" },
        Col::Modified => if ko { "마지막 수정 날짜" } else { "Last modified on" },
        Col::CompletedOn => if ko { "완료 날짜" } else { "Completed on" },
    }
}

pub fn col_icon(c: Col) -> Icon {
    match c {
        Col::Due => Icon::Calendar,
        Col::Collab => Icon::Users,
        Col::Projects => Icon::Clipboard,
        Col::Visibility => Icon::Lock,
        Col::Assignee | Col::CreatedBy => Icon::Person,
        Col::CreatedOn | Col::Modified => Icon::Clock,
        Col::CompletedOn => Icon::CheckCircle,
    }
}

/// 보기 설정(필터·그룹·정렬, viewopts)대로 묶는다. 섹션 그룹이면 섹션이 없는 태스크는 맨 앞 "섹션 없음" 묶음.
pub fn grouped<'a>(app: &App, list: &'a TaskList) -> Vec<(Ref, Vec<&'a TaskRow>)> {
    let keep = |t: &TaskRow| app.session_completed.contains(&t.gid);
    crate::viewopts::arrange(&app.view_opts(), list, &keep, crate::dates::today(), app.lang == crate::i18n::Lang::Ko, NO_SECTION)
}

pub fn view<'a>(app: &'a App, list: &'a TaskList, kind: Kind) -> Element<'a, Message> {
    match app.tab().mode {
        ListMode::List => grid(app, list, kind),
        ListMode::Board => board(app, list),
        ListMode::Calendar => crate::calendar::view(app, list),
        ListMode::Dashboard => crate::calendar::dashboard(app, list),
        ListMode::Timeline => crate::calendar::timeline(app, list),
    }
}

fn header_cell<'a>(app: &'a App, label: &'a str, width: Length, pad: f32, key: Option<Col>, my: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let open = app.view_menu == Some(crate::viewopts::Menu::Column(key));
    let hovered = app.header_hover == Some(key);
    // 웹: 머리글에 마우스를 올리면 ▾(열 옵션)
    let caret: Element<Message> = if hovered || open {
        let b = button(container(Icon::ChevronDown.view(12.0, pal.icon)).center(Length::Fill))
            .on_press(Message::ViewMenu(if open { None } else { Some(crate::viewopts::Menu::Column(key)) }))
            .width(Length::Fixed(22.0))
            .height(Length::Fixed(22.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 4.0, pal.icon));
        crate::popover::popover(b, open.then(|| crate::toolbar::column_menu(app, key, my)), Message::ViewMenu(None)).into()
    } else {
        space().width(0).into()
    };
    mouse_area(
        container(row![t(label, ty::SMALL, pal.text_weak, theme::regular()), space::horizontal(), caret].align_y(Alignment::Center))
            .width(width)
            .height(Length::Fill)
            .padding(Padding { left: pad, right: 6.0, ..Padding::ZERO })
            .center_y(Length::Fill),
    )
    .on_enter(Message::HeaderHover(Some(key)))
    .on_exit(Message::HeaderUnhover(key))
    .into()
}

/// 웹 실측(그리드 왼쪽 기준): 머리글 36, 행 36, 이름 셀 = 펼침 +34 · 배지 +48 · 이름 +72.
const PLUS_COL: f32 = 42.0;
/// 그리드 왼쪽 여백(웹: 끌기 손잡이 ⋮⋮ 가 여기 뜬다, 선택 배경도 여기까지)
const GUTTER: f32 = 24.0;
const TRAIL_COL: f32 = 137.0;

fn grid<'a>(app: &'a App, list: &'a TaskList, kind: Kind) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let narrow = app.tab().pane.is_some();
    let my = kind == Kind::MyTasks;
    let mut head = row![space().width(GUTTER), header_cell(app, s.col_name, Length::Fill, 4.0, None, my)];
    for (c, w) in columns(app, kind) {
        head = head.push(widgets::vline(pal.border, ROW_H));
        head = head.push(header_cell(app, col_label(app, c), Length::Fixed(w), 8.0, Some(c), my));
    }
    head = head.push(widgets::vline(pal.border, ROW_H));
    // 웹: 머리글 "+" → 열 추가(앱은 보이기/숨기기 목록)
    head = head.push(crate::toolbar::add_column(app, kind == Kind::MyTasks, PLUS_COL, ROW_H));
    if !narrow {
        head = head.push(space().width(TRAIL_COL));
    }
    let head = column![
        row![space().width(GUTTER), widgets::divider(pal.border)],
        head.height(Length::Fixed(ROW_H - 1.0)).align_y(Alignment::Center),
        row![space().width(GUTTER), widgets::divider(pal.border)],
    ];

    let mut body = column![];
    let new_section = |pos: &crate::SecPos| -> Option<&'a str> { app.adding_section.as_ref().filter(|(p, _)| p == pos).map(|(_, n)| n.as_str()) };
    if let Some(name) = new_section(&crate::SecPos::Top) {
        body = body.push(section_input(app, name));
    }
    let real_sections = list.sections.len();
    for (section, rows) in grouped(app, list) {
        // 웹 목록: 비어 있는 기본 섹션 "Untitled section" 은 숨긴다(보드에서는 보임)
        if rows.is_empty() && section.name == "Untitled section" && app.adding.as_ref().is_none_or(|(s, _)| *s != section.gid) {
            continue;
        }
        let collapsed = app.collapsed.contains(&section.gid);
        if let Some(name) = new_section(&crate::SecPos::Before(section.gid.clone())) {
            body = body.push(section_input(app, name));
        }
        if section.gid != NO_SECTION {
            let deletable = real_sections > 1 && list.tasks.iter().all(|t| t.section_gid.as_deref() != Some(section.gid.as_str()));
            // 웹 링크가 없으면(내 작업) 목록 gid 로 만든다
            let url = if list.permalink_url.is_empty() { format!("https://app.asana.com/0/{}/list", list.gid) } else { list.permalink_url.clone() };
            body = body.push(section_header(app, section.gid.clone(), section.name.clone(), collapsed, deletable, url));
        }
        if collapsed && let Some(name) = new_section(&crate::SecPos::After(section.gid.clone())) {
            body = body.push(section_input(app, name));
            continue;
        }
        if collapsed {
            continue;
        }
        let here = app.adding.as_ref().is_some_and(|(s, _)| *s == section.gid);
        let top_input = here && app.adding_top;
        let after = if here { app.adding_after.clone() } else { None };
        if top_input {
            body = body.push(add_row(app, &section.gid, true, app.s.add_task_row));
        }
        for task in rows {
            body = body.push(task_row(app, task, kind, narrow));
            if app.expanded.contains(&task.gid) {
                body = body.push(subtask_rows(app, task, kind, narrow));
            }
            if after.as_deref() == Some(task.gid.as_str()) {
                body = body.push(add_row(app, &section.gid, true, app.s.write_task_name));
            }
        }
        let bottom_input = here && !top_input && after.is_none();
        if !section.gid.starts_with(crate::viewopts::GROUP_PREFIX) {
            body = body.push(add_row(app, &section.gid, bottom_input, app.s.add_task_row));
        }
        if !collapsed && let Some(name) = new_section(&crate::SecPos::After(section.gid.clone())) {
            body = body.push(section_input(app, name));
        }
    }
    // 웹: 목록 끝 "+ Add section"(섹션 그룹일 때만)
    if app.view_opts().group == crate::viewopts::GroupKey::Sections {
        body = body.push(match &app.adding_section {
            Some((crate::SecPos::Bottom, name)) => section_input(app, name),
            _ => button(row![Icon::Plus.view(14.0, pal.text_weak), t(s.add_section, ty::BODY, pal.text_weak, theme::medium())].spacing(6).align_y(Alignment::Center))
                .on_press(Message::StartAddSection(crate::SecPos::Bottom))
                .padding(Padding { left: 8.0 + GUTTER, top: 16.0, bottom: 16.0, right: 8.0 })
                .style(row_style(Color::TRANSPARENT, None))
                .into(),
        });
    }
    container(
        column![
            head,
            scrollable(body.padding(Padding { bottom: 120.0, ..Padding::ZERO }))
                .height(Length::Fill)
                .direction(crate::shell::thin_scrollbar())
                .style(crate::shell::scroll_style(app.pal)),
        ],
    )
    .padding(Padding { left: 0.0, right: 24.0, ..Padding::ZERO })
    .into()
}

/// 새 섹션 이름 입력(Enter 로 만들기, Esc 로 취소)
fn section_input<'a>(app: &'a App, value: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    container(
        text_input(if ko { "섹션 이름" } else { "Untitled section" }, value)
            .id(SECTION_INPUT_ID)
            .on_input(Message::SectionEdited)
            .on_submit(Message::SectionSubmit)
            .size(16)
            .padding([4, 8])
            .font(theme::medium())
            .style(move |_, _| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 6.0.into(), width: 1.0, color: pal.primary_bg },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            }),
    )
    .width(Length::Fixed(360.0))
    .padding(Padding { left: 26.0 + GUTTER, top: 9.0, bottom: 8.0, right: 0.0 })
    .into()
}

fn section_header<'a>(app: &'a App, gid: String, name: String, collapsed: bool, deletable: bool, url: String) -> Element<'a, Message> {
    let pal = app.pal;
    let real = !gid.starts_with(crate::viewopts::GROUP_PREFIX);
    let toggle = button(container((if collapsed { Icon::TriangleRight } else { Icon::Triangle }).view(16.0, pal.text_weak)).center(Length::Fill))
        .on_press(Message::ToggleSection(gid.clone()))
        .width(Length::Fixed(24.0))
        .height(Length::Fixed(24.0))
        .padding(0)
        .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
    let renaming = app.renaming_section.as_ref().filter(|(g, _)| *g == gid);
    // 웹: 섹션 이름을 누르면 그 자리에서 이름 바꾸기(묶음 이름은 바꿀 수 없음)
    let title: Element<Message> = match renaming {
        Some((_, value)) => text_input("", value)
            .id(SECTION_RENAME_ID)
            .on_input(Message::SectionRenameEdited)
            .on_submit(Message::SectionRenameSubmit)
            .size(16)
            .padding([2, 6])
            .font(theme::medium())
            .width(Length::Fixed(360.0))
            .style(move |_, _| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 6.0.into(), width: 1.0, color: pal.primary_bg },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None if real => button(t(name, (16.0, 24.0), pal.text, theme::medium()))
            .on_press(Message::StartRenameSection(gid.clone()))
            .padding([0, 4])
            .style(widgets::ghost_style(pal, 4.0, pal.text))
            .into(),
        None => button(t(name, (16.0, 24.0), pal.text, theme::medium())).on_press(Message::ToggleSection(gid.clone())).padding([0, 4]).style(row_style(Color::TRANSPARENT, None)).into(),
    };
    let mut r = row![toggle, title].spacing(2).align_y(Alignment::Center);
    let menu_open = app.section_menu.as_deref() == Some(gid.as_str());
    if real && (app.section_hover.as_deref() == Some(gid.as_str()) || menu_open) {
        r = r.push(widgets::icon_button(pal, Icon::Plus, 14.0, 24.0, Message::StartAddTop(gid.clone())));
        let empty = deletable;
        let more = widgets::icon_button(pal, Icon::More, 14.0, 24.0, Message::SectionMenu(if menu_open { None } else { Some(gid.clone()) }));
        let menu = menu_open.then(|| crate::toolbar::section_menu(app, &gid, empty, deletable, Some(url).filter(|u| !u.is_empty())));
        r = r.push(crate::popover::popover(more, menu, Message::SectionMenu(None)));
    }
    mouse_area(container(r).height(Length::Fixed(ROW_H + 17.0)).padding(Padding { left: 4.0 + GUTTER, top: 4.0, ..Padding::ZERO }).center_y(Length::Fixed(ROW_H + 17.0)))
        .on_enter(Message::SectionHover(Some(gid.clone())))
        .on_exit(Message::SectionUnhover(gid.clone()))
        .into()
}

/// 커스텀 작업 유형 상태 배지(웹: 16×16, 상태 이름 첫 글자, 상태 색 배경). 상태가 없으면 체크 원.
pub fn status_mark<'a>(app: &'a App, task: &'a TaskRow, size: f32) -> Element<'a, Message> {
    let pal = app.pal;
    if let Some(st) = task.custom_status.as_ref().filter(|s| !s.name.is_empty())
        && !task.completed
    {
        let bg = if st.color.is_empty() || st.color == "none" { pal.bg_strong } else { theme::project_swatch(Some(st.color.as_str())) };
        let ch: String = if st.abbr.is_empty() { st.name.chars().take(1).collect() } else { st.abbr.clone() };
        return container(t(ch, (size * 0.75, size), Color::from_rgb8(0x05, 0x05, 0x05), theme::medium()))
            .center(Length::Fixed(size))
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                border: Border { radius: 3.0.into(), ..Border::default() },
                ..Default::default()
            })
            .into();
    }
    check(app, task, size)
}

fn check<'a>(app: &'a App, task: &'a TaskRow, size: f32) -> Element<'a, Message> {
    let pal = app.pal;
    let (icon, color) = if task.completed {
        (Icon::CheckCircleFilled, pal.success_icon)
    } else if task.resource_subtype == "milestone" {
        (Icon::Milestone, pal.icon)
    } else {
        (Icon::CheckCircle, pal.icon)
    };
    button(icon.view(size, color))
        .on_press(Message::ToggleComplete(task.gid.clone(), !task.completed))
        .padding(0)
        .style(row_style(Color::TRANSPARENT, None))
        .into()
}

pub fn due_text<'a>(app: &'a App, due: Option<&str>) -> Element<'a, Message> {
    let pal = app.pal;
    match due {
        Some(d) => {
            let (label, tone) = dates::due_label(d, app.s, app.lang, dates::today());
            let color = match tone {
                DueTone::Overdue => pal.danger_text,
                DueTone::Soon => pal.success_text,
                DueTone::Normal => pal.text_weak,
            };
            t(label, ty::BODY, color, theme::regular()).into()
        }
        None => Icon::DueEmpty.view(24.0, pal.icon).into(),
    }
}

/// 마감일 칸: 누르면 날짜 선택 팝오버(웹: 칸 클릭)
pub fn due_cell<'a>(app: &'a App, task: &'a TaskRow, anchor: crate::picker::Anchor) -> Element<'a, Message> {
    let open = app.due_picker.as_ref().filter(|p| p.gid == task.gid && p.anchor == anchor);
    let base = button(due_text(app, task.due_on.as_deref().or(task.due_at.as_deref())))
        .on_press(Message::OpenDuePicker(task.gid.clone(), anchor))
        .padding(0)
        .style(row_style(Color::TRANSPARENT, None));
    crate::popover::popover(base, open.map(|p| crate::picker::view(app, p, task.due_on.as_deref())), Message::CloseDuePicker).into()
}

fn cell<'a>(content: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    container(content)
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .padding([0, 8])
        .center_y(Length::Fill)
        .clip(true)
        .into()
}

/// 좋아요 수(내가 눌렀으면 웹처럼 파란 꽉 찬 엄지)
fn like_count<'a>(app: &'a App, task: &TaskRow) -> Element<'a, Message> {
    if !task.liked {
        return count(app, task.num_likes, Icon::Like);
    }
    let c = app.pal.primary_text;
    row![t(task.num_likes.to_string(), ty::SMALL, c, theme::regular()), Icon::LikeFilled.view(12.0, c)].spacing(2).align_y(Alignment::Center).into()
}

fn count<'a>(app: &'a App, n: u32, icon: Icon) -> Element<'a, Message> {
    let pal = app.pal;
    row![t(n.to_string(), ty::SMALL, pal.text_weak, theme::regular()), icon.view(12.0, pal.text_weak)]
        .spacing(2)
        .align_y(Alignment::Center)
        .into()
}

/// 웹 칩: 회색 바탕 r4, 색 사각형 12 r3 + 이름 14px.
pub fn project_chip<'a>(app: &'a App, name: &str, color: Option<&str>) -> Element<'a, Message> {
    let pal = app.pal;
    container(
        row![widgets::swatch(color, 12.0, 3.0), t(ellipsize(name, 16), (14.0, 20.0), pal.nav_text, theme::regular())]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([1, 6])
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.bg_medium)),
        border: Border { radius: 4.0.into(), ..Border::default() },
        ..Default::default()
    })
    .into()
}

fn task_row<'a>(app: &'a App, task: &'a TaskRow, kind: Kind, narrow: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let selected = app.tab().pane.as_deref() == Some(task.gid.as_str()) || app.tab().selected.as_deref() == Some(task.gid.as_str()) || app.multi.contains(&task.gid);
    let name_color = if task.completed { pal.text_weak } else { pal.text };
    let renaming = app.renaming.as_ref().filter(|(g, _)| *g == task.gid).map(|(_, v)| v.as_str());
    let hovered = app.hovered.as_deref() == Some(task.gid.as_str());
    let open = app.expanded.contains(&task.gid);
    // 하위 작업이 모두 완료면 웹처럼 ▸ 도 없다(숫자를 받은 뒤)
    let open_subs = app.counts.get(&task.gid).map(|c| c.open_subtasks).unwrap_or(task.num_subtasks);
    let expander: Element<Message> = if open_subs > 0 {
        button(container((if open { Icon::Triangle } else { Icon::TriangleRight }).view(14.0, pal.text_weak)).center(Length::Fill))
            .on_press(Message::ToggleSubtasks(task.gid.clone()))
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak))
            .into()
    } else {
        space().width(20).into()
    };
    let mut name = row![
        space().width(28),
        expander,
        status_mark(app, task, 16.0),
        space().width(8),
    ]
    .align_y(Alignment::Center);
    // 웹: 이름을 누르면 그 자리에서 편집, Enter 저장 + 아래 새 줄
    let name_el: Element<Message> = match renaming {
        Some(value) => text_input("", value)
            .id(RENAME_ID)
            .on_input(Message::RenameEdited)
            .on_submit(Message::RenameSubmit)
            .size(14)
            .padding([1, 4])
            .font(theme::regular())
            .width(Length::Fixed(if narrow { 300.0 } else { 600.0 }))
            .style(move |_, _| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 2.0.into(), width: 1.0, color: pal.border_hover },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None => button(t(ellipsize(&task.name, if narrow { 40 } else { 90 }), (14.0, 20.0), name_color, theme::regular()))
            .on_press(Message::StartRename(task.gid.clone()))
            .padding(0)
            .style(row_style(Color::TRANSPARENT, None))
            .into(),
    };
    name = name.push(name_el);
    if let Some(p) = &task.parent {
        name = name.push(space().width(8));
        name = name.push(t(format!("‹ {}", ellipsize(&p.name, 24)), (14.0, 20.0), pal.text_weak, theme::regular()));
    }
    // 웹: 👍 · 💬 · ⧉(미완료 하위 작업) · 📎. 숫자를 받기 전에는 API 의 하위 작업 수(완료 포함)
    let mut counts = row![].spacing(8).align_y(Alignment::Center);
    if task.num_likes > 0 {
        counts = counts.push(like_count(app, task));
    }
    let known = app.counts.get(&task.gid);
    if let Some(c) = known.filter(|c| c.comments > 0) {
        counts = counts.push(count(app, c.comments, Icon::Comment2));
    }
    let subs = known.map(|c| c.open_subtasks).unwrap_or(task.num_subtasks);
    if subs > 0 {
        counts = counts.push(count(app, subs, Icon::Subtask));
    }
    if let Some(c) = known.filter(|c| c.attachments > 0) {
        counts = counts.push(count(app, c.attachments, Icon::Attach));
    }
    name = name.push(space().width(8)).push(counts).push(space::horizontal());
    if hovered || selected {
        name = name.push(
            button(container(Icon::ChevronRight.view(14.0, pal.icon)).center(Length::Fill))
                .on_press(Message::OpenTask(task.gid.clone()))
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(widgets::ghost_style(pal, 4.0, pal.icon)),
        );
        name = name.push(space().width(8));
    }
    // 끌기 손잡이(행에 마우스가 있을 때만)
    let handle: Element<Message> = if hovered && app.dragging.is_none() && app.view_opts().custom_order() {
        mouse_area(container(Icon::Grip.view(14.0, pal.icon)).center(Length::Fixed(GUTTER)).height(Length::Fill))
            .on_press(Message::DragStart(task.gid.clone()))
            .interaction(iced::mouse::Interaction::Grab)
            .into()
    } else {
        space().width(GUTTER).into()
    };
    let mut r = row![handle, container(name).width(Length::Fill).height(Length::Fill).center_y(Length::Fill).clip(true)];
    let ws_name = app.me.as_ref().map(|m| m.workspace.name.as_str()).unwrap_or("");
    for (c, w) in columns(app, kind) {
        let date_cell = |d: Option<&str>| -> Element<Message> {
            match d.and_then(crate::dates::parse) {
                Some(d) => t(crate::dates::absolute(d, app.lang, crate::dates::today()), ty::SMALL, pal.text, theme::regular()).into(),
                None => space().into(),
            }
        };
        let content: Element<Message> = match c {
            Col::CreatedBy => match &task.created_by {
                Some(a) => row![app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0), t(ellipsize(&a.name, 14), ty::BODY, pal.text, theme::regular())]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
                None => space().into(),
            },
            Col::CreatedOn => date_cell(Some(task.created_at.as_str())),
            Col::Modified => date_cell(Some(task.modified_at.as_str())),
            Col::CompletedOn => date_cell(task.completed_at.as_deref()),
            Col::Due => due_cell(app, task, crate::picker::Anchor::Row),
            Col::Collab => {
                let mut av = row![].spacing(-3.0);
                // 웹: 담당자(보통 나)를 뺀 협업자만
                let skip = task.assignee.as_ref().map(|a| a.gid.as_str()).unwrap_or("");
                for f in task.followers.iter().filter(|f| f.gid != skip).take(4) {
                    av = av.push(app.avatar(&f.gid, &f.name, f.photo.as_deref(), 24.0));
                }
                av.into()
            }
            Col::Projects => match task.projects.first() {
                Some(p) => project_chip(app, &p.name, p.color.as_deref()),
                None => space().into(),
            },
            Col::Visibility => {
                let (icon, label) = if task.parent.is_some() {
                    (Icon::Subtask, app.s.see_parent.to_string())
                } else if !task.projects.is_empty() {
                    (Icon::Building, ws_name.to_string())
                } else if task.followers.len() > 1 {
                    (Icon::Users, app.s.collaborators.to_string())
                } else {
                    (Icon::Lock, app.s.only_me.to_string())
                };
                row![icon.view(14.0, pal.text_weak), t(label, ty::SMALL, pal.text_weak, theme::regular())]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into()
            }
            Col::Assignee => match &task.assignee {
                Some(a) => row![app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0), t(ellipsize(&a.name, 14), ty::BODY, pal.text, theme::regular())]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
                None => space().into(),
            },
        };
        r = r.push(widgets::vline(pal.border, ROW_H));
        r = r.push(cell(content, w));
    }
    r = r.push(widgets::vline(pal.border, ROW_H));
    r = r.push(space().width(PLUS_COL));
    if !narrow {
        r = r.push(space().width(TRAIL_COL));
    }
    let gid = task.gid.clone();
    let dragged = app.dragging.as_deref() == Some(task.gid.as_str());
    let line_here = app.dragging.is_some() && !dragged && app.drag_over.as_deref() == Some(task.gid.as_str());
    let up = line_here && {
        let order = app.visible_order_pub();
        let d = app.dragging.as_ref().and_then(|g| order.iter().position(|x| x == g));
        let t = order.iter().position(|x| *x == task.gid);
        matches!((d, t), (Some(a), Some(b)) if a > b)
    };
    let menu = (app.context_menu.as_deref() == Some(task.gid.as_str())).then(|| crate::ctxmenu::menu(app, &task.gid));
    let drop_line = || -> Element<Message> {
        container(space()).width(Length::Fill).height(Length::Fixed(2.0)).style(move |_| container::Style { background: Some(Background::Color(pal.primary_bg)), ..Default::default() }).into()
    };
    let mut stackcol = column![];
    if line_here && up {
        stackcol = stackcol.push(drop_line());
    }
    stackcol = stackcol.push(
        button(r.height(Length::Fixed(ROW_H - 1.0)).align_y(Alignment::Center))
            .on_press(Message::RowClick(task.gid.clone()))
            .padding(0)
            .width(Length::Fill)
            .style(row_style(pal.bg_hover, if dragged { Some(pal.bg_strong) } else { selected.then_some(pal.selected_bg) })),
    );
    stackcol = stackcol.push(if line_here && !up { drop_line() } else { row![space().width(GUTTER), widgets::divider(pal.border)].into() });
    let row_el = mouse_area(stackcol)
    .on_enter(Message::Hover(Some(gid.clone())))
    .on_exit(Message::Hover(None));
    crate::popover::context_area(row_el, menu, Message::OpenContextMenu(gid), Message::CloseContextMenu).into()
}

/// 펼친 하위 작업(웹: 30px 들여쓰기, 이름 칸 끝에 담당자 아바타, 마지막에 "Add subtask")
fn subtask_rows<'a>(app: &'a App, parent: &'a TaskRow, kind: Kind, narrow: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let mut col = column![];
    let Some(d) = app.details.get(&parent.gid) else {
        return container(t(app.s.loading, ty::SMALL, pal.text_weak, theme::regular())).padding(Padding { left: 102.0, top: 8.0, bottom: 8.0, ..Padding::ZERO }).into();
    };
    // 웹(내 작업 기본 필터: 미완료)처럼 완료된 하위 작업은 숨긴다(이번 세션에 완료한 것은 남김)
    for st in d.subtasks.iter().filter(|s| !s.completed || app.session_completed.contains(&s.gid)) {
        let selected = app.tab().pane.as_deref() == Some(st.gid.as_str()) || app.tab().selected.as_deref() == Some(st.gid.as_str());
        let mut name = row![
            space().width(78 + GUTTER as u32),
            status_mark(app, st, 16.0),
            space().width(8),
            t(ellipsize(&st.name, if narrow { 36 } else { 80 }), (14.0, 20.0), if st.completed { pal.text_weak } else { pal.text }, theme::regular()),
            space::horizontal(),
        ]
        .align_y(Alignment::Center);
        if let Some(a) = &st.assignee {
            name = name.push(app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0));
            name = name.push(space().width(12));
        }
        let mut r = row![container(name).width(Length::Fill).height(Length::Fill).center_y(Length::Fill).clip(true)];
        for (c, w) in columns(app, kind) {
            let content: Element<Message> = match c {
                Col::Due => due_text(app, st.due_on.as_deref()),
                _ => space().into(),
            };
            r = r.push(widgets::vline(pal.border, ROW_H));
            r = r.push(cell(content, w));
        }
        r = r.push(widgets::vline(pal.border, ROW_H));
        r = r.push(space().width(PLUS_COL));
        if !narrow {
            r = r.push(space().width(TRAIL_COL));
        }
        col = col.push(column![
            button(r.height(Length::Fixed(ROW_H - 1.0)).align_y(Alignment::Center))
                .on_press(Message::OpenTask(st.gid.clone()))
                .padding(0)
                .width(Length::Fill)
                .style(row_style(pal.bg_hover, selected.then_some(pal.selected_bg))),
            widgets::divider(pal.border),
        ]);
    }
    col = col.push(column![
        button(container(t(app.s.add_subtask, (14.0, 20.0), pal.text_weak, theme::regular())).height(Length::Fixed(ROW_H - 1.0)).center_y(Length::Fixed(ROW_H - 1.0)))
            .on_press(Message::OpenTask(parent.gid.clone()))
            .padding(Padding { left: 84.0 + GUTTER, ..Padding::ZERO })
            .width(Length::Fill)
            .style(row_style(pal.bg_hover, None)),
        widgets::divider(pal.border),
    ]);
    col.into()
}

fn add_row<'a>(app: &'a App, section: &str, as_input: bool, placeholder: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let editing = app.adding.as_ref().filter(|(s, _)| as_input && s == section);
    let inner: Element<Message> = match editing {
        Some((_, value)) => add_input_with(app, value, placeholder),
        None => t(app.s.add_task_row, ty::BODY, pal.text_disabled, theme::regular()).into(),
    };
    let btn = button(container(inner).height(Length::Fixed(ROW_H)).center_y(Length::Fixed(ROW_H)))
        .padding(Padding { left: 48.0 + GUTTER, right: 8.0, ..Padding::ZERO })
        .width(Length::Fill)
        .style(row_style(pal.bg_hover, None));
    let btn = if editing.is_some() { btn } else { btn.on_press(Message::StartAdd(section.to_string())) };
    btn.into()
}

fn add_input<'a>(app: &'a App, value: &'a str) -> Element<'a, Message> {
    add_input_with(app, value, app.s.add_task_row)
}

fn add_input_with<'a>(app: &'a App, value: &'a str, placeholder: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let icon = match app.add_subtype {
        Some("milestone") => Icon::Milestone,
        Some("approval") => Icon::Approval,
        _ => Icon::CheckCircle,
    };
    row![
            icon.view(16.0, pal.icon),
            text_input(placeholder, value)
                .id(ADD_INPUT_ID)
                .on_input(Message::AddEdited)
                .on_submit(Message::AddSubmit)
                .size(14)
                .padding(0)
                .font(theme::regular())
                .style(move |_, _| text_input::Style {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border::default(),
                    icon: pal.icon,
                    placeholder: pal.text_disabled,
                    value: pal.text,
                    selection: pal.selected_bg,
                }),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

// ---------- 보드 (웹 실측: 열 304 + 간격 16, 머리글 상자 48, 본문 상자, 카드 r8 패딩 16) ----------

fn board<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    let pal = app.pal;
    let gray = move |_: &iced::Theme| container::Style {
        background: Some(Background::Color(pal.bg_medium)),
        border: Border { radius: 8.0.into(), ..Border::default() },
        ..Default::default()
    };
    let mut cols = row![].spacing(16).padding(Padding { top: 16.0, left: 24.0, right: 24.0, bottom: 16.0 });
    let real_sections = list.sections.len();
    for (section, rows) in grouped(app, list) {
        let title = if section.gid == NO_SECTION { String::new() } else { section.name.clone() };
        let header_over = app.drag_over.as_deref() == Some(format!("section:{}", section.gid).as_str());
        let real = section.gid != NO_SECTION && !section.gid.starts_with(crate::viewopts::GROUP_PREFIX);
        // 웹: 접힌 열은 좁은 세로 띠(누르면 펼침)
        if app.collapsed.contains(&section.gid) {
            let mut letters = column![t(rows.len().to_string(), (14.0, 20.0), pal.text_weak, theme::regular())].spacing(2).align_x(Alignment::Center);
            for ch in title.chars().take(14) {
                letters = letters.push(t(ch.to_string(), (14.0, 18.0), pal.text, theme::medium()));
            }
            cols = cols.push(
                button(container(letters).padding([12, 0]).center_x(Length::Fill))
                    .on_press(Message::ToggleSection(section.gid.clone()))
                    .width(Length::Fixed(48.0))
                    .height(Length::Fill)
                    .padding(0)
                    .style(move |_, st| button::Style {
                        background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg_medium })),
                        border: Border { radius: 8.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
            );
            continue;
        }
        let renaming = app.renaming_section.as_ref().filter(|(g, _)| *g == section.gid);
        let name: Element<Message> = match renaming {
            Some((_, v)) => text_input("", v)
                .id(SECTION_RENAME_ID)
                .on_input(Message::SectionRenameEdited)
                .on_submit(Message::SectionRenameSubmit)
                .size(16)
                .padding([2, 6])
                .font(theme::medium())
                .width(Length::Fixed(180.0))
                .into(),
            None if real => button(t(ellipsize(&title, 22), (16.0, 24.0), if header_over { pal.primary_text } else { pal.text }, theme::medium()))
                .on_press(Message::StartRenameSection(section.gid.clone()))
                .padding(0)
                .style(row_style(Color::TRANSPARENT, None))
                .into(),
            None => t(ellipsize(&title, 26), (16.0, 24.0), if header_over { pal.primary_text } else { pal.text }, theme::medium()).into(),
        };
        let mut head_row = row![name, t(rows.len().to_string(), (14.0, 20.0), pal.text_weak, theme::regular()), space::horizontal()].spacing(12).align_y(Alignment::Center);
        let menu_open = app.section_menu.as_deref() == Some(section.gid.as_str());
        if real && (app.section_hover.as_deref() == Some(section.gid.as_str()) || menu_open) {
            // 웹: ⇤(열 접기) · + (맨 위에 작업) · ⋯
            let deletable = real_sections > 1 && list.tasks.iter().all(|t| t.section_gid.as_deref() != Some(section.gid.as_str()));
            let url = if list.permalink_url.is_empty() { format!("https://app.asana.com/0/{}/board", list.gid) } else { list.permalink_url.clone() };
            let more = widgets::icon_button(pal, Icon::More, 14.0, 24.0, Message::SectionMenu(if menu_open { None } else { Some(section.gid.clone()) }));
            let menu = menu_open.then(|| crate::toolbar::section_menu(app, &section.gid, deletable, deletable, Some(url)));
            head_row = head_row
                .push(widgets::icon_button(pal, Icon::ChevronLeft, 14.0, 24.0, Message::ToggleSection(section.gid.clone())))
                .push(widgets::icon_button(pal, Icon::Plus, 14.0, 24.0, Message::StartAddTop(section.gid.clone())))
                .push(crate::popover::popover(more, menu, Message::SectionMenu(None)));
        }
        let header = container(head_row.spacing(4))
            .padding([0, 12])
            .height(Length::Fixed(48.0))
            .center_y(Length::Fixed(48.0))
            .width(Length::Fill)
            .style(gray);
        let mut cards = column![].spacing(8);
        for task in rows {
            cards = cards.push(card(app, task));
        }
        let editing = app.adding.as_ref().filter(|(s, _)| *s == section.gid);
        let add: Element<Message> = match editing {
            Some((_, value)) => container(add_input(app, value))
                .padding(16)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.card_bg)),
                    border: Border { radius: 8.0.into(), width: 1.0, color: pal.border_hover },
                    ..Default::default()
                })
                .into(),
            None => button(row![Icon::Plus.view(14.0, pal.text_weak), t(app.s.add_task, (14.0, 20.0), pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center))
                .on_press(Message::StartAdd(section.gid.clone()))
                .width(Length::Fill)
                .padding([8, 12])
                .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
                .into(),
        };
        if !section.gid.starts_with(crate::viewopts::GROUP_PREFIX) {
            cards = cards.push(add);
        }
        let body = container(scrollable(cards).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)))
            .padding(12)
            .width(Length::Fill)
            .style(gray);
        let header = mouse_area(mouse_area(header).on_enter(Message::DragOverSection(section.gid.clone())))
            .on_enter(Message::SectionHover(Some(section.gid.clone())))
            .on_exit(Message::SectionUnhover(section.gid.clone()));
        cols = cols.push(column![header, body].spacing(10).width(Length::Fixed(304.0)).height(Length::Fill));
    }
    if app.view_opts().group == crate::viewopts::GroupKey::Sections {
        cols = cols.push(match &app.adding_section {
            Some((crate::SecPos::Bottom, name)) => section_input(app, name),
            _ => button(row![Icon::Plus.view(14.0, pal.text_weak), t(app.s.add_section, (14.0, 20.0), pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center))
                .on_press(Message::StartAddSection(crate::SecPos::Bottom))
                .padding([14, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
                .into(),
        });
    }
    scrollable(cols)
        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(6).scroller_width(6)))
        .style(crate::shell::scroll_style(app.pal))
        .height(Length::Fill)
        .into()
}

fn card<'a>(app: &'a App, task: &'a TaskRow) -> Element<'a, Message> {
    let pal = app.pal;
    let selected = app.tab().pane.as_deref() == Some(task.gid.as_str());
    let hovered = app.hovered.as_deref() == Some(task.gid.as_str());
    let renaming = app.renaming.as_ref().filter(|(g, _)| *g == task.gid).map(|(_, v)| v.as_str());
    // 웹: 이름(마우스를 올리면 오른쪽 위 연필 → 그 자리에서 이름 바꾸기)
    let name: Element<Message> = match renaming {
        Some(v) => text_input("", v)
            .id(RENAME_ID)
            .on_input(Message::RenameEdited)
            .on_submit(Message::RenameSubmit)
            .size(14)
            .padding([1, 4])
            .font(theme::regular())
            .style(move |_, _| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 2.0.into(), width: 1.0, color: pal.border_hover },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None => t(ellipsize(&task.name, 80), (14.0, 22.0), pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).width(Length::Fill).into(),
    };
    let mut top = row![container(status_mark(app, task, 16.0)).padding(Padding { top: 2.0, ..Padding::ZERO }), name].spacing(8);
    if hovered && renaming.is_none() {
        top = top.push(widgets::icon_button(pal, Icon::Pencil, 12.0, 22.0, Message::StartRename(task.gid.clone())));
    }
    let mut body = column![top].spacing(12);
    // 웹: 프로젝트 보드에서는 그 프로젝트 칩을 보이지 않는다(내 작업 보드만)
    let own = match &app.tab().page {
        crate::Page::Project { gid, .. } => Some(gid.as_str()),
        _ => None,
    };
    if let Some(p) = task.projects.iter().find(|p| Some(p.gid.as_str()) != own) {
        body = body.push(project_chip(app, &p.name, p.color.as_deref()));
    }
    // 아래 줄: 담당자(없으면 빈 아바타 → 담당자 고르기) · 마감일(없으면 마우스를 올렸을 때 달력) … 좋아요 · 하위 작업
    let mut meta = row![].spacing(8).align_y(Alignment::Center);
    let who: Element<Message> = match &task.assignee {
        Some(a) => app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0),
        None => app.empty_avatar(24.0),
    };
    meta = meta.push(button(who).on_press(Message::OpenAssigneePicker(task.gid.clone())).padding(0).style(row_style(Color::TRANSPARENT, None)));
    let has_due = task.due_on.is_some() || task.due_at.is_some();
    let picker_open = app.due_picker.as_ref().is_some_and(|p| p.gid == task.gid);
    if has_due || hovered || picker_open {
        meta = meta.push(due_cell(app, task, crate::picker::Anchor::Row));
    }
    meta = meta.push(space::horizontal());
    if task.num_likes > 0 || hovered || task.liked {
        let like: Element<Message> = if task.num_likes > 0 { like_count(app, task) } else { Icon::Like.view(14.0, pal.icon).into() };
        meta = meta.push(button(like).on_press(Message::LikeTask(task.gid.clone())).padding([2, 4]).style(widgets::ghost_style(pal, 4.0, pal.icon)));
    }
    if task.num_subtasks > 0 {
        meta = meta.push(count(app, task.num_subtasks, Icon::Subtask));
    }
    body = body.push(meta);
    let over = app.dragging.is_some() && app.dragging.as_deref() != Some(task.gid.as_str()) && app.drag_over.as_deref() == Some(task.gid.as_str());
    let dragged = app.dragging.as_deref() == Some(task.gid.as_str());
    let gid = task.gid.clone();
    let card_el = container(body)
        .width(Length::Fill)
        .padding(16)
        .style(move |_| container::Style {
            background: Some(Background::Color(if selected { pal.selected_bg } else { pal.card_bg })),
            text_color: Some(pal.text),
            border: Border {
                radius: 8.0.into(),
                width: if over { 2.0 } else { 1.0 },
                color: if over { pal.primary_bg } else if dragged || hovered { pal.border_hover } else { pal.border },
            },
            ..Default::default()
        });
    // 보드는 카드를 바로 끈다: 누르면 끌기 시작, 움직이지 않고 놓으면 클릭(DragEnd 에서 처리)
    mouse_area(card_el)
        .on_press(Message::DragStart(gid.clone()))
        .on_enter(Message::Hover(Some(gid)))
        .on_exit(Message::Hover(None))
        .into()
}

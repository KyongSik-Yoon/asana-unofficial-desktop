//! 태스크 그리드(목록 보기)와 보드 보기. 내 작업·프로젝트가 같이 쓴다.

use crate::dates::{self, DueTone};
use crate::icons::Icon;
use crate::ipc::{Ref, TaskList, TaskRow};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, row_style, t};
use crate::{App, ListMode, Message};
use iced::widget::{button, column, container, row, scrollable, space, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow};

pub const ADD_INPUT_ID: &str = "add-task-input";
pub const NO_SECTION: &str = "__none__";
const ROW_H: f32 = 37.0;
const COL_DUE: f32 = 120.0;
const COL_COLLAB: f32 = 120.0;
const COL_PROJECTS: f32 = 160.0;
const COL_VIS: f32 = 160.0;
const COL_ASSIGNEE: f32 = 160.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    MyTasks,
    Project,
}

fn columns(kind: Kind) -> &'static [(Col, f32)] {
    match kind {
        Kind::MyTasks => &[(Col::Due, COL_DUE), (Col::Collab, COL_COLLAB), (Col::Projects, COL_PROJECTS), (Col::Visibility, COL_VIS)],
        Kind::Project => &[(Col::Assignee, COL_ASSIGNEE), (Col::Due, COL_DUE)],
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Col {
    Due,
    Collab,
    Projects,
    Visibility,
    Assignee,
}

/// 섹션 순서대로 묶는다. 섹션이 없는 태스크는 맨 앞 "섹션 없음" 묶음.
pub fn grouped<'a>(app: &App, list: &'a TaskList) -> Vec<(Ref, Vec<&'a TaskRow>)> {
    let visible = |t: &&TaskRow| !t.completed || app.session_completed.contains(&t.gid);
    let mut out: Vec<(Ref, Vec<&TaskRow>)> = Vec::new();
    let loose: Vec<&TaskRow> = list
        .tasks
        .iter()
        .filter(visible)
        .filter(|t| t.section_gid.as_deref().is_none_or(|s| !list.sections.iter().any(|x| x.gid == s)))
        .collect();
    if !loose.is_empty() || list.sections.is_empty() {
        out.push((Ref { gid: NO_SECTION.into(), name: String::new() }, loose));
    }
    for s in &list.sections {
        let rows = list.tasks.iter().filter(visible).filter(|t| t.section_gid.as_deref() == Some(&s.gid)).collect();
        out.push((s.clone(), rows));
    }
    out
}

pub fn view<'a>(app: &'a App, list: &'a TaskList, kind: Kind) -> Element<'a, Message> {
    match app.tab().mode {
        ListMode::List => grid(app, list, kind),
        ListMode::Board => board(app, list),
    }
}

fn header_cell<'a>(app: &'a App, label: &'a str, width: Length) -> Element<'a, Message> {
    container(t(label, ty::SMALL, app.pal.text_weak, theme::regular()))
        .width(width)
        .height(Length::Fill)
        .padding([0, 8])
        .center_y(Length::Fill)
        .into()
}

fn grid<'a>(app: &'a App, list: &'a TaskList, kind: Kind) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let mut head = row![header_cell(app, s.col_name, Length::Fill)];
    for (c, w) in columns(kind) {
        let label = match c {
            Col::Due => s.col_due,
            Col::Collab => s.col_collab,
            Col::Projects => s.col_projects,
            Col::Visibility => s.col_visibility,
            Col::Assignee => s.col_assignee,
        };
        head = head.push(widgets::vline(pal.border, ROW_H));
        head = head.push(header_cell(app, label, Length::Fixed(*w)));
    }
    let head = column![
        widgets::divider(pal.border),
        container(head.height(Length::Fixed(ROW_H)).align_y(Alignment::Center)).padding(Padding { left: 24.0, ..Padding::ZERO }),
        widgets::divider(pal.border),
    ];

    let mut body = column![];
    for (section, rows) in grouped(app, list) {
        let collapsed = app.collapsed.contains(&section.gid);
        if section.gid != NO_SECTION {
            body = body.push(section_header(app, section.gid.clone(), section.name.clone(), collapsed));
        }
        if collapsed {
            continue;
        }
        let top_input = app.adding_top && app.adding.as_ref().is_some_and(|(s, _)| *s == section.gid);
        if top_input {
            body = body.push(add_row(app, &section.gid));
        }
        for task in rows {
            body = body.push(task_row(app, task, kind));
        }
        if !top_input {
            body = body.push(add_row(app, &section.gid));
        }
    }
    column![
        head,
        scrollable(body.padding(Padding { bottom: 120.0, ..Padding::ZERO }))
            .height(Length::Fill)
            .direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)),
    ]
    .into()
}

fn section_header<'a>(app: &'a App, gid: String, name: String, collapsed: bool) -> Element<'a, Message> {
    let pal = app.pal;
    button(
        row![
            (if collapsed { Icon::ChevronRight } else { Icon::ChevronDown }).view(16.0, pal.icon),
            t(name, ty::LARGE, pal.text, theme::semibold()),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleSection(gid))
    .padding(Padding { top: 20.0, bottom: 8.0, left: 4.0, right: 8.0 })
    .style(row_style(Color::TRANSPARENT, None))
    .into()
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
        None => space().into(),
    }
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

fn task_row<'a>(app: &'a App, task: &'a TaskRow, kind: Kind) -> Element<'a, Message> {
    let pal = app.pal;
    let selected = app.tab().pane.as_deref() == Some(task.gid.as_str());
    let name_color = if task.completed { pal.text_weak } else { pal.text };
    let mut name = row![
        check(app, task, 16.0),
        t(ellipsize(&task.name, 90), ty::BODY, name_color, theme::regular()),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if task.num_subtasks > 0 {
        name = name.push(
            row![t(task.num_subtasks.to_string(), ty::SMALL, pal.text_weak, theme::regular()), Icon::Subtask.view(12.0, pal.icon)]
                .spacing(2)
                .align_y(Alignment::Center),
        );
    }
    let mut r = row![container(name).width(Length::Fill).height(Length::Fill).center_y(Length::Fill).padding([0, 8]).clip(true)];
    for (c, w) in columns(kind) {
        let content: Element<Message> = match c {
            Col::Due => due_text(app, task.due_on.as_deref().or(task.due_at.as_deref())),
            Col::Collab => space().into(),
            Col::Projects => match task.projects.first() {
                Some(p) => {
                    let mut chips = row![widgets::project_chip(pal, &p.name, p.color.as_deref())].spacing(4).align_y(Alignment::Center);
                    if task.projects.len() > 1 {
                        chips = chips.push(t(format!("+{}", task.projects.len() - 1), ty::SMALL, pal.text_weak, theme::regular()));
                    }
                    chips.into()
                }
                None => space().into(),
            },
            Col::Visibility => {
                let label = if task.projects.is_empty() { app.s.only_me } else { app.s.in_project };
                row![Icon::Lock.view(12.0, pal.icon), t(label, ty::SMALL, pal.text_weak, theme::regular())]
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
        r = r.push(cell(content, *w));
    }
    column![
        button(r.height(Length::Fixed(ROW_H)).align_y(Alignment::Center))
            .on_press(Message::OpenTask(task.gid.clone()))
            .padding(Padding { left: 24.0, ..Padding::ZERO })
            .width(Length::Fill)
            .style(row_style(pal.bg_hover, selected.then_some(pal.selected_bg))),
        widgets::divider(pal.border),
    ]
    .into()
}

fn add_row<'a>(app: &'a App, section: &str) -> Element<'a, Message> {
    let pal = app.pal;
    let editing = app.adding.as_ref().filter(|(s, _)| s == section);
    let inner: Element<Message> = match editing {
        Some((_, value)) => add_input(app, value),
        None => t(app.s.add_task_row, ty::BODY, pal.text_disabled, theme::regular()).into(),
    };
    let btn = button(container(inner).height(Length::Fixed(ROW_H)).center_y(Length::Fixed(ROW_H)))
        .padding(Padding { left: 56.0, right: 8.0, ..Padding::ZERO })
        .width(Length::Fill)
        .style(row_style(pal.bg_hover, None));
    let btn = if editing.is_some() { btn } else { btn.on_press(Message::StartAdd(section.to_string())) };
    btn.into()
}

fn add_input<'a>(app: &'a App, value: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    row![
            Icon::CheckCircle.view(16.0, pal.icon),
            text_input(app.s.add_task_row, value)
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

// ---------- 보드 ----------

fn board<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    let pal = app.pal;
    let mut cols = row![].spacing(16).padding([16, 24]);
    for (section, rows) in grouped(app, list) {
        let title = if section.gid == NO_SECTION { String::new() } else { section.name.clone() };
        let mut col = column![
            row![
                t(ellipsize(&title, 28), ty::BODY, pal.text, theme::semibold()),
                t(rows.len().to_string(), ty::BODY, pal.text_weak, theme::regular()),
            ]
            .spacing(8)
            .padding([4, 4]),
        ]
        .spacing(8)
        .width(Length::Fixed(280.0));
        for task in rows {
            col = col.push(card(app, task));
        }
        let editing = app.adding.as_ref().filter(|(s, _)| *s == section.gid);
        let add: Element<Message> = match editing {
            Some((_, value)) => container(add_input(app, value))
                .padding(12)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.card_bg)),
                    border: Border { radius: 8.0.into(), width: 1.0, color: pal.border_hover },
                    ..Default::default()
                })
                .into(),
            None => button(row![Icon::Plus.view(14.0, pal.text_weak), t(app.s.add_task, ty::BODY, pal.text_weak, theme::regular())].spacing(6))
                .on_press(Message::StartAdd(section.gid.clone()))
                .width(Length::Fill)
                .padding([6, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
                .into(),
        };
        col = col.push(add);
        cols = cols.push(
            container(scrollable(col).height(Length::Fill).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)))
                .padding(8)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.bg_medium)),
                    border: Border { radius: 12.0.into(), ..Border::default() },
                    ..Default::default()
                }),
        );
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
    let mut meta = row![].spacing(8).align_y(Alignment::Center);
    if let Some(a) = &task.assignee {
        meta = meta.push(app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0));
    }
    meta = meta.push(due_text(app, task.due_on.as_deref().or(task.due_at.as_deref())));
    let mut body = column![
        row![check(app, task, 16.0), t(ellipsize(&task.name, 60), ty::BODY, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word)]
            .spacing(8),
    ]
    .spacing(12);
    if let Some(p) = task.projects.first() {
        body = body.push(widgets::project_chip(pal, &p.name, p.color.as_deref()));
    }
    body = body.push(meta);
    button(body)
        .on_press(Message::OpenTask(task.gid.clone()))
        .width(Length::Fill)
        .padding(12)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if selected { pal.selected_bg } else { pal.card_bg })),
            text_color: pal.text,
            border: Border {
                radius: 8.0.into(),
                width: 1.0,
                color: if matches!(status, button::Status::Hovered) { pal.border_hover } else { pal.border_strong },
            },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

//! 목록 툴바 오른쪽(웹 실측 2026-11-24): Filter · Sort · Group | Options · 검색.
//! 걸려 있으면 파란 칩 "Filters: N ×" / "Sorts: 1 ×" / "Groups: 1 ×", 누르면 패널(안에 드롭다운).

use crate::icons::Icon;
use crate::popover::popover;
use crate::theme::{self, ty};
use crate::viewopts::{Change, Completion, DueWindow, GroupKey, Menu, SortKey, ViewOpts};
use crate::widgets::{self, ellipsize, t};
use crate::{App, Message};
use iced::widget::{button, column, container, row, space};
use iced::{Alignment, Background, Border, Element, Length, Padding};

fn l(ko: bool, en: &'static str, k: &'static str) -> &'static str {
    if ko { k } else { en }
}

pub fn sort_label(k: SortKey, ko: bool) -> (Icon, &'static str) {
    match k {
        SortKey::StartDate => (Icon::Calendar, l(ko, "Start date", "시작일")),
        SortKey::DueDate => (Icon::Calendar, l(ko, "Due date", "마감일")),
        SortKey::Assignee => (Icon::Person, l(ko, "Assignee", "담당자")),
        SortKey::CreatedBy => (Icon::Person, l(ko, "Created by", "만든 사람")),
        SortKey::CreatedOn => (Icon::Clock, l(ko, "Created on", "만든 날짜")),
        SortKey::Modified => (Icon::Clock, l(ko, "Last modified on", "마지막 수정 날짜")),
        SortKey::CompletedOn => (Icon::Clock, l(ko, "Completed on", "완료 날짜")),
        SortKey::Likes => (Icon::Like, l(ko, "Likes", "좋아요")),
        SortKey::Alphabetical => (Icon::TextStyle, l(ko, "Alphabetical", "가나다순")),
        SortKey::Project => (Icon::Clipboard, l(ko, "Project", "프로젝트")),
    }
}

pub fn group_label(g: GroupKey, ko: bool) -> (Icon, &'static str) {
    match g {
        GroupKey::Sections => (Icon::Group, l(ko, "Sections", "섹션")),
        GroupKey::Assignee => sort_label(SortKey::Assignee, ko),
        GroupKey::StartDate => sort_label(SortKey::StartDate, ko),
        GroupKey::DueDate => sort_label(SortKey::DueDate, ko),
        GroupKey::CreatedBy => sort_label(SortKey::CreatedBy, ko),
        GroupKey::CreatedOn => sort_label(SortKey::CreatedOn, ko),
        GroupKey::Modified => sort_label(SortKey::Modified, ko),
        GroupKey::CompletedOn => sort_label(SortKey::CompletedOn, ko),
        GroupKey::Project => sort_label(SortKey::Project, ko),
    }
}

fn completion_label(c: Completion, ko: bool) -> &'static str {
    match c {
        Completion::Incomplete => l(ko, "Incomplete tasks", "미완료 작업"),
        Completion::Completed => l(ko, "Completed tasks", "완료된 작업"),
        Completion::All => l(ko, "All tasks", "모든 작업"),
    }
}

fn due_label(w: DueWindow, ko: bool) -> &'static str {
    match w {
        DueWindow::Overdue => l(ko, "Overdue", "기한 지남"),
        DueWindow::Today => l(ko, "Due today", "오늘 마감"),
        DueWindow::ThisWeek => l(ko, "Due this week", "이번 주 마감"),
        DueWindow::NextWeek => l(ko, "Due next week", "다음 주 마감"),
    }
}

/// 툴바 버튼: 꺼져 있으면 회색 글자 버튼, 걸려 있으면 파란 칩 + ×.
/// `compact` 면 아이콘만 남기고(걸려 있으면 파란 바탕) 이름은 툴팁으로 보인다. 지우기는 패널 안의 Clear 로 한다.
fn tool<'a>(app: &'a App, icon: Icon, label: String, active: bool, open: Menu, clear: Option<Message>, compact: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let fg = if active { pal.primary_text } else { pal.text_weak };
    let mut face = row![icon.view(12.0, fg)].spacing(4).align_y(Alignment::Center).height(Length::Fill);
    if !compact {
        face = face.push(t(label.clone(), ty::SMALL, fg, theme::regular()));
    }
    let main = button(face)
        .on_press(Message::ViewMenu(if app.view_menu == Some(open) { None } else { Some(open) }))
        .height(Length::Fixed(28.0))
        .padding([0, 8])
        .style(if active {
            Box::new(move |_: &iced::Theme, st: button::Status| button::Style {
                background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_active } else { pal.selected_bg })),
                text_color: fg,
                border: Border { radius: 6.0.into(), ..Border::default() },
                ..Default::default()
            }) as Box<dyn Fn(&iced::Theme, button::Status) -> button::Style>
        } else {
            Box::new(widgets::ghost_style(pal, 6.0, fg))
        });
    if compact {
        // 메뉴가 열려 있을 때 툴팁이 그 위를 덮지 않게 한다
        return if app.view_menu.is_some() { main.into() } else { widgets::tip_top(pal, main, label) };
    }
    match clear.filter(|_| active) {
        Some(msg) => {
            let ko = app.lang == crate::i18n::Lang::Ko;
            let clear_btn = button(container(Icon::Close.view(12.0, pal.primary_text)).center(Length::Fill))
                .on_press(msg)
                .width(Length::Fixed(22.0))
                .height(Length::Fixed(28.0))
                .padding(0)
                .style(widgets::ghost_style(pal, 6.0, pal.primary_text));
            let clear_el: Element<Message> = if open == Menu::Filter {
                widgets::tip_top(pal, clear_btn, if ko { "필터 지우기" } else { "Clear filters" })
            } else {
                clear_btn.into()
            };
            container(row![main, clear_el].align_y(Alignment::Center))
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.selected_bg)),
                    border: Border { radius: 6.0.into(), ..Border::default() },
                    ..Default::default()
                })
                .into()
        }
        None => main.into(),
    }
}

/// 메뉴 항목 한 줄(아이콘 + 글, 선택이면 체크)
fn item<'a>(app: &'a App, icon: Option<Icon>, label: impl iced::widget::text::IntoFragment<'a>, checked: Option<bool>, msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    if let Some(c) = checked {
        r = r.push(container(if c { Element::from(Icon::Check.view(12.0, pal.text)) } else { space().width(12).into() }).width(Length::Fixed(14.0)));
    }
    if let Some(i) = icon {
        r = r.push(i.view(16.0, pal.icon));
    }
    r = r.push(t(label, ty::BODY, pal.text, theme::regular()));
    button(r.height(Length::Fill))
        .on_press(msg)
        .width(Length::Fill)
        .height(Length::Fixed(36.0))
        .padding([0, 12])
        .style(widgets::ghost_style(pal, 6.0, pal.text))
        .into()
}

fn menu<'a>(app: &'a App, items: Vec<Element<'a, Message>>, width: f32) -> Element<'a, Message> {
    container(column(items).padding(4)).width(Length::Fixed(width)).style(widgets::menu_style(app.pal)).into()
}

/// 패널 안의 드롭다운 상자(아이콘·글·▾). 누르면 드롭다운 메뉴가 그 아래 뜬다.
fn select<'a>(app: &'a App, icon: Option<Icon>, label: String, width: f32, open: Menu, parent: Menu, list: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    if let Some(i) = icon {
        r = r.push(i.view(16.0, pal.icon));
    }
    r = r.push(t(ellipsize(&label, 18), ty::BODY, pal.text, theme::regular()));
    r = r.push(space::horizontal());
    r = r.push(Icon::ChevronDown.view(12.0, pal.icon));
    let b = button(r.height(Length::Fill))
        .on_press(Message::ViewMenu(Some(if app.view_menu == Some(open) { parent } else { open })))
        .width(Length::Fixed(width))
        .height(Length::Fixed(36.0))
        .padding([0, 12])
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg })),
            text_color: pal.text,
            border: Border { radius: 6.0.into(), width: 1.0, color: pal.border_strong },
            ..Default::default()
        });
    popover(b, list, Message::ViewMenu(Some(parent))).into()
}

fn remove<'a>(app: &'a App, msg: Message) -> Element<'a, Message> {
    widgets::icon_button(app.pal, Icon::Close, 14.0, 28.0, msg)
}

/// 패널 틀: 제목 + Clear, 본문
fn panel<'a>(app: &'a App, title: &'a str, clear: Option<Message>, body: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    let pal = app.pal;
    let mut head = row![t(title, ty::LARGE, pal.text, theme::regular()), space::horizontal()].align_y(Alignment::Center);
    if let Some(m) = clear {
        head = head.push(
            button(t(l(app.lang == crate::i18n::Lang::Ko, "Clear", "지우기"), ty::BODY, pal.text_weak, theme::regular()))
                .on_press(m)
                .padding([4, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
        );
    }
    container(column![head, body].spacing(12).padding(Padding { top: 16.0, bottom: 16.0, left: 20.0, right: 16.0 }))
        .width(Length::Fixed(width))
        .style(widgets::menu_style(pal))
        .into()
}

fn chip<'a>(app: &'a App, icon: Icon, label: &'a str, on: bool, msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    let fg = if on { pal.primary_text } else { pal.text };
    let lead = if on { Icon::Check } else { icon };
    button(row![lead.view(12.0, if on { pal.primary_text } else { pal.icon }), t(label, ty::SMALL, fg, theme::regular())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
        .on_press(msg)
        .height(Length::Fixed(28.0))
        .padding([0, 10])
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if on {
                pal.selected_bg
            } else if matches!(st, button::Status::Hovered) {
                pal.bg_hover
            } else {
                pal.bg
            })),
            text_color: fg,
            border: Border { radius: 14.0.into(), width: if on { 0.0 } else { 1.0 }, color: pal.border_strong },
            ..Default::default()
        })
        .into()
}

fn filter_panel<'a>(app: &'a App, o: &ViewOpts) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let my = app.list_key() == "my";
    let m = app.view_menu;
    let set = |c: Change| Message::ViewSet(c);
    let toggle_completion = |c: Completion| set(Change::Completion(if o.completion == c { Completion::All } else { c }));
    let toggle_due = |w: DueWindow| set(Change::Due(if o.due == Some(w) { None } else { Some(w) }));
    let quick = row![
        chip(app, Icon::CheckCircle, completion_label(Completion::Incomplete, ko), o.completion == Completion::Incomplete, toggle_completion(Completion::Incomplete)),
        chip(app, Icon::CheckCircle, completion_label(Completion::Completed, ko), o.completion == Completion::Completed, toggle_completion(Completion::Completed)),
        chip(app, Icon::Calendar, due_label(DueWindow::Overdue, ko), o.due == Some(DueWindow::Overdue), toggle_due(DueWindow::Overdue)),
        chip(app, Icon::Calendar, due_label(DueWindow::Today, ko), o.due == Some(DueWindow::Today), toggle_due(DueWindow::Today)),
        chip(app, Icon::Calendar, due_label(DueWindow::ThisWeek, ko), o.due == Some(DueWindow::ThisWeek), toggle_due(DueWindow::ThisWeek)),
        chip(app, Icon::Calendar, due_label(DueWindow::NextWeek, ko), o.due == Some(DueWindow::NextWeek), toggle_due(DueWindow::NextWeek)),
    ]
    .spacing(8)
    .wrap();
    let mut body = column![t(l(ko, "Quick filters", "빠른 필터"), ty::SMALL, pal.text_weak, theme::regular()), quick].spacing(8);

    // 현재 목록의 담당자·프로젝트 후보 수집
    let mut assignees: Vec<(String, String)> = Vec::new();
    let mut projects: Vec<(String, String)> = Vec::new();
    if let Some(list) = app.current_list() {
        for task in &list.tasks {
            if let Some(a) = &task.assignee
                && !assignees.iter().any(|(g, _)| g == &a.gid)
            {
                assignees.push((a.gid.clone(), a.name.clone()));
            }
            for p in task.projects.iter().chain(task.parent_projects.iter()) {
                if !projects.iter().any(|(g, _)| g == &p.gid) {
                    projects.push((p.gid.clone(), p.name.clone()));
                }
            }
        }
    }
    assignees.sort_by_key(|a| a.1.to_lowercase());
    projects.sort_by_key(|a| a.1.to_lowercase());

    let mut rows = column![].spacing(8);
    if o.completion != Completion::All {
        let list = (m == Some(Menu::FilterCompletion)).then(|| {
            menu(
                app,
                [Completion::Incomplete, Completion::Completed, Completion::All]
                    .into_iter()
                    .map(|c| item(app, None, completion_label(c, ko), Some(o.completion == c), set(Change::Completion(c))))
                    .collect(),
                220.0,
            )
        });
        rows = rows.push(
            row![
                select(app, Some(Icon::CheckCircle), l(ko, "Completion status", "완료 상태").into(), 160.0, Menu::Filter, Menu::Filter, None),
                select(app, None, completion_label(o.completion, ko).into(), 190.0, Menu::FilterCompletion, Menu::Filter, list),
                remove(app, set(Change::Completion(Completion::All))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if my && o.completion != Completion::Incomplete && !app.my_tasks_all_completed {
        rows = rows.push(
            button(row![Icon::Refresh.view(12.0, pal.primary_text), t(l(ko, "Load all older completed tasks", "90일 이전 완료 작업까지 모두 불러오기"), ty::SMALL, pal.primary_text, theme::regular())].spacing(6).align_y(Alignment::Center))
                .on_press(Message::LoadAllCompleted)
                .padding([4, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.primary_text)),
        );
    }
    if let Some(w) = o.due {
        let list = (m == Some(Menu::FilterDue)).then(|| {
            menu(
                app,
                [DueWindow::Overdue, DueWindow::Today, DueWindow::ThisWeek, DueWindow::NextWeek]
                    .into_iter()
                    .map(|x| item(app, None, due_label(x, ko), Some(w == x), set(Change::Due(Some(x)))))
                    .collect(),
                220.0,
            )
        });
        rows = rows.push(
            row![
                select(app, Some(Icon::Calendar), l(ko, "Due date", "마감일").into(), 160.0, Menu::Filter, Menu::Filter, None),
                select(app, None, due_label(w, ko).into(), 190.0, Menu::FilterDue, Menu::Filter, list),
                remove(app, set(Change::Due(None))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if let Some(ag) = &o.assignee {
        let cur_name = if ag == "__none__" {
            l(ko, "Unassigned", "담당자 없음").to_string()
        } else {
            assignees.iter().find(|(g, _)| g == ag).map(|(_, n)| n.clone()).unwrap_or_else(|| ag.clone())
        };
        let list = (m == Some(Menu::FilterAssignee)).then(|| {
            let mut items = vec![item(app, None, l(ko, "Unassigned", "담당자 없음"), Some(ag == "__none__"), set(Change::Assignee(Some("__none__".into()))))];
            for (g, n) in assignees.iter().take(12) {
                items.push(item(app, None, ellipsize(n, 24), Some(ag == g), set(Change::Assignee(Some(g.clone())))));
            }
            menu(app, items, 240.0)
        });
        rows = rows.push(
            row![
                select(app, Some(Icon::Person), l(ko, "Assignee", "담당자").into(), 160.0, Menu::Filter, Menu::Filter, None),
                select(app, None, cur_name, 190.0, Menu::FilterAssignee, Menu::Filter, list),
                remove(app, set(Change::Assignee(None))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if let Some(pg) = &o.project {
        let cur_name = projects.iter().find(|(g, _)| g == pg).map(|(_, n)| n.clone()).unwrap_or_else(|| pg.clone());
        let list = (m == Some(Menu::FilterProject)).then(|| {
            let items: Vec<Element<Message>> = projects
                .iter()
                .take(15)
                .map(|(g, n)| item(app, None, ellipsize(n, 24), Some(pg == g), set(Change::Project(Some(g.clone())))))
                .collect();
            menu(app, items, 240.0)
        });
        rows = rows.push(
            row![
                select(app, Some(Icon::Clipboard), l(ko, "Project", "프로젝트").into(), 160.0, Menu::Filter, Menu::Filter, None),
                select(app, None, cur_name, 190.0, Menu::FilterProject, Menu::Filter, list),
                remove(app, set(Change::Project(None))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if o.filter_count() > 0 {
        body = body.push(space().height(4));
        body = body.push(t(l(ko, "All filters", "모든 필터"), ty::SMALL, pal.text_weak, theme::regular()));
        body = body.push(rows);
    }
    // + Add filter ▾: 아직 없는 조건만
    let mut adds: Vec<Element<Message>> = Vec::new();
    if o.completion == Completion::All {
        adds.push(item(app, Some(Icon::CheckCircle), l(ko, "Completion status", "완료 상태"), None, set(Change::Completion(Completion::Incomplete))));
    }
    if o.due.is_none() {
        adds.push(item(app, Some(Icon::Calendar), l(ko, "Due date", "마감일"), None, set(Change::Due(Some(DueWindow::ThisWeek)))));
    }
    if !my && o.assignee.is_none() {
        let first = assignees.first().map(|(g, _)| g.clone()).unwrap_or_else(|| "__none__".into());
        adds.push(item(app, Some(Icon::Person), l(ko, "Assignee", "담당자"), None, set(Change::Assignee(Some(first)))));
    }
    if my && o.project.is_none() && !projects.is_empty() {
        let first = projects[0].0.clone();
        adds.push(item(app, Some(Icon::Clipboard), l(ko, "Project", "프로젝트"), None, set(Change::Project(Some(first)))));
    }
    if !adds.is_empty() {
        let list = (m == Some(Menu::FilterAdd)).then(|| menu(app, adds, 220.0));
        let b = button(row![Icon::Plus.view(12.0, pal.text_weak), t(l(ko, "Add filter", "필터 추가"), ty::SMALL, pal.text_weak, theme::regular()), Icon::ChevronDown.view(10.0, pal.text_weak)].spacing(4).align_y(Alignment::Center))
            .on_press(Message::ViewMenu(Some(if m == Some(Menu::FilterAdd) { Menu::Filter } else { Menu::FilterAdd })))
            .padding([4, 6])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak));
        body = body.push(popover(b, list, Message::ViewMenu(Some(Menu::Filter))));
    }
    panel(app, l(ko, "Filters", "필터"), Some(set(Change::ClearFilters)), body.into(), 580.0)
}

fn sort_panel<'a>(app: &'a App, o: &ViewOpts) -> Element<'a, Message> {
    let ko = app.lang == crate::i18n::Lang::Ko;
    let set = |c: Change| Message::ViewSet(c);
    let Some(k) = o.sort else {
        // 정렬이 없으면 기준 목록만(웹: 고르면 바로 적용되고 닫힘)
        return menu(app, SortKey::ALL.iter().map(|k| { let (i, s) = sort_label(*k, ko); item(app, Some(i), s, None, set(Change::Sort(Some(*k)))) }).collect(), 220.0);
    };
    let m = app.view_menu;
    let (icon, label) = sort_label(k, ko);
    let fields = (m == Some(Menu::SortField)).then(|| menu(app, SortKey::ALL.iter().map(|x| { let (i, s) = sort_label(*x, ko); item(app, Some(i), s, None, set(Change::Sort(Some(*x)))) }).collect(), 220.0));
    let dirs = (m == Some(Menu::SortDir)).then(|| {
        menu(
            app,
            vec![
                item(app, None, l(ko, "Ascending", "오름차순"), Some(o.sort_asc), set(Change::SortAsc(true))),
                item(app, None, l(ko, "Descending", "내림차순"), Some(!o.sort_asc), set(Change::SortAsc(false))),
            ],
            180.0,
        )
    });
    let body = row![
        select(app, Some(icon), label.into(), 170.0, Menu::SortField, Menu::Sort, fields),
        select(app, None, if o.sort_asc { l(ko, "Ascending", "오름차순") } else { l(ko, "Descending", "내림차순") }.into(), 150.0, Menu::SortDir, Menu::Sort, dirs),
        remove(app, set(Change::Sort(None))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    panel(app, l(ko, "Sorts", "정렬"), Some(set(Change::Sort(None))), body.into(), 410.0)
}

fn group_panel<'a>(app: &'a App, o: &ViewOpts) -> Element<'a, Message> {
    let ko = app.lang == crate::i18n::Lang::Ko;
    let set = |c: Change| Message::ViewSet(c);
    let m = app.view_menu;
    let (icon, label) = group_label(o.group, ko);
    let fields = (m == Some(Menu::GroupField)).then(|| {
        menu(app, GroupKey::ALL.iter().filter(|g| **g != o.group).map(|g| { let (i, s) = group_label(*g, ko); item(app, Some(i), s, None, set(Change::Group(*g))) }).collect(), 220.0)
    });
    // 섹션은 사용자 순서만, 나머지는 오름·내림
    let order = if o.group == GroupKey::Sections { l(ko, "Custom order", "사용자 순서") } else if o.group_asc { l(ko, "Ascending", "오름차순") } else { l(ko, "Descending", "내림차순") };
    let dirs = (m == Some(Menu::GroupDir) && o.group != GroupKey::Sections).then(|| {
        menu(
            app,
            vec![
                item(app, None, l(ko, "Ascending", "오름차순"), Some(o.group_asc), set(Change::GroupAsc(true))),
                item(app, None, l(ko, "Descending", "내림차순"), Some(!o.group_asc), set(Change::GroupAsc(false))),
            ],
            180.0,
        )
    });
    let body = row![
        select(app, Some(icon), label.into(), 170.0, Menu::GroupField, Menu::Group, fields),
        select(app, None, order.into(), 150.0, Menu::GroupDir, Menu::Group, dirs),
        remove(app, set(Change::Group(GroupKey::Sections))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    panel(app, l(ko, "Groups", "그룹"), Some(set(Change::Group(GroupKey::Sections))), body.into(), 410.0)
}

/// 툴바 오른쪽 Filter · Sort · Group (Options·검색은 pages.rs)
pub fn tools(app: &App, compact: bool) -> Element<'_, Message> {
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let o = app.view_opts();
    let m = app.view_menu;
    let close = Message::ViewMenu(None);
    let n = o.filter_count();
    let filter_label = if n > 0 { if ko { format!("필터: {n}") } else { format!("Filters: {n}") } } else { s.filter.to_string() };
    let filter_open = matches!(m, Some(Menu::Filter | Menu::FilterCompletion | Menu::FilterDue | Menu::FilterAssignee | Menu::FilterProject | Menu::FilterAdd));
    let sort_open = matches!(m, Some(Menu::Sort | Menu::SortField | Menu::SortDir));
    let group_open = matches!(m, Some(Menu::Group | Menu::GroupField | Menu::GroupDir));
    let filter = popover(
        tool(app, Icon::Filter, filter_label, n > 0, Menu::Filter, Some(Message::ViewSet(Change::ClearFilters)), compact),
        filter_open.then(|| filter_panel(app, &o)),
        close.clone(),
    );
    let sort = popover(
        tool(app, Icon::Sort, if o.sort.is_some() { l(ko, "Sorts: 1", "정렬: 1").to_string() } else { s.sort.to_string() }, o.sort.is_some(), Menu::Sort, Some(Message::ViewSet(Change::Sort(None))), compact),
        sort_open.then(|| sort_panel(app, &o)),
        close.clone(),
    );
    let grouped = o.group != GroupKey::Sections;
    let group = popover(
        tool(app, Icon::Group, if grouped { l(ko, "Groups: 1", "그룹: 1").to_string() } else { s.group.to_string() }, grouped, Menu::Group, Some(Message::ViewSet(Change::Group(GroupKey::Sections))), compact),
        group_open.then(|| group_panel(app, &o)),
        close,
    );
    row![filter, sort, group].spacing(4).align_y(Alignment::Center).into()
}

/// 열 보이기/숨기기 목록(웹 Options → Show/hide columns, 머리글 "+")
fn columns_page<'a>(app: &'a App, o: &ViewOpts, my: bool, back: Option<Menu>) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let shown = o.columns(my);
    let mut head = row![].spacing(8).align_y(Alignment::Center);
    if let Some(b) = back {
        head = head.push(widgets::icon_button(pal, Icon::ChevronLeft, 16.0, 28.0, Message::ViewMenu(Some(b))));
    }
    head = head.push(t(l(ko, "Show/hide columns", "열 표시/숨기기"), ty::LARGE, pal.text, theme::regular()));
    let mut list = column![t(l(ko, "Show or hide columns in this view", "이 보기에 보일 열을 고릅니다"), ty::SMALL, pal.text_weak, theme::regular())].spacing(4);
    for c in crate::viewopts::ColId::choices(my) {
        let on = shown.contains(&c);
        let msg = Message::ViewSet(Change::ToggleCol(c, my));
        let sw = iced::widget::toggler(on).on_toggle(move |_| Message::ViewSet(Change::ToggleCol(c, my))).size(16.0);
        list = list.push(
            button(
                row![crate::list::col_icon(c).view(16.0, pal.icon), t(crate::list::col_label(app, c), ty::BODY, pal.text, theme::regular()), space::horizontal(), sw]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .height(Length::Fill),
            )
            .on_press(msg)
            .width(Length::Fill)
            .height(Length::Fixed(36.0))
            .padding([0, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text)),
        );
    }
    // 프로젝트 커스텀 필드 열 토글
    if !my
        && let Some(cur) = app.current_list()
        && !cur.custom_field_settings.is_empty()
    {
        list = list.push(container(widgets::divider(pal.border)).padding([4, 0]));
        list = list.push(t(l(ko, "Custom fields", "사용자 정의 필드"), ty::SMALL, pal.text_weak, theme::regular()));
        for cf in &cur.custom_field_settings {
            let on = !o.hidden_cf.contains(&cf.gid);
            let gid = cf.gid.clone();
            let gid2 = cf.gid.clone();
            let sw = iced::widget::toggler(on).on_toggle(move |_| Message::ViewSet(Change::ToggleCustomField(gid2.clone()))).size(16.0);
            list = list.push(
                button(
                    row![Icon::Customize.view(16.0, pal.icon), t(ellipsize(&cf.name, 20), ty::BODY, pal.text, theme::regular()), space::horizontal(), sw]
                        .spacing(10)
                        .align_y(Alignment::Center)
                        .height(Length::Fill),
                )
                .on_press(Message::ViewSet(Change::ToggleCustomField(gid)))
                .width(Length::Fill)
                .height(Length::Fixed(36.0))
                .padding([0, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.text)),
            );
        }
    }
    container(
        column![
            head,
            iced::widget::scrollable(list).height(Length::Shrink).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(pal))
        ]
        .spacing(12)
        .padding(16),
    )
    .width(Length::Fixed(320.0))
    .max_height(480.0)
    .style(widgets::menu_style(pal))
    .into()
}

/// Options 패널(웹: 보기 이름 · Show/hide columns(목록 전용) · Filters · Sorts · Groups)
fn options_panel<'a>(app: &'a App, o: &ViewOpts, my: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let is_list = app.tab().mode == crate::ListMode::List;
    if is_list && app.view_menu == Some(Menu::OptionsColumns) {
        return columns_page(app, o, my, Some(Menu::Options));
    }
    let hidden = crate::viewopts::ColId::choices(my).len().saturating_sub(o.columns(my).len()) + o.hidden_cf.len();
    let link = |icon: Icon, label: &'static str, meta: String, to: Menu| -> Element<'a, Message> {
        button(
            row![icon.view(16.0, pal.icon), t(label, ty::BODY, pal.text, theme::regular()), space::horizontal(), t(meta, ty::SMALL, pal.text_weak, theme::regular()), Icon::ChevronRight.view(12.0, pal.icon)]
                .spacing(8)
                .align_y(Alignment::Center)
                .height(Length::Fill),
        )
        .on_press(Message::ViewMenu(Some(to)))
        .width(Length::Fill)
        .height(Length::Fixed(36.0))
        .padding([0, 8])
        .style(widgets::ghost_style(pal, 6.0, pal.text))
        .into()
    };
    let n = o.filter_count();
    let view_name = match app.tab().mode {
        crate::ListMode::Overview => l(ko, "Overview", "개요"),
        crate::ListMode::List => l(ko, "List", "목록"),
        crate::ListMode::Board => l(ko, "Board", "보드"),
        crate::ListMode::Calendar => l(ko, "Calendar", "캘린더"),
        crate::ListMode::Dashboard => l(ko, "Dashboard", "대시보드"),
        crate::ListMode::Timeline => l(ko, "Timeline", "타임라인"),
    };
    let mut body = column![t(view_name, ty::LARGE, pal.text, theme::regular()), space().height(8)].spacing(2).padding(16);
    if is_list {
        body = body.push(link(
            Icon::Customize,
            l(ko, "Show/hide columns", "열 표시/숨기기"),
            if hidden > 0 { if ko { format!("{hidden}개 숨김") } else { format!("{hidden} hidden") } } else { String::new() },
            Menu::OptionsColumns,
        ));
    }
    body = body
        .push(link(Icon::Filter, l(ko, "Filters", "필터"), if n > 0 { if ko { format!("{n}개 적용") } else { format!("{n} applied") } } else { String::new() }, Menu::Filter))
        .push(link(Icon::Sort, l(ko, "Sorts", "정렬"), if o.sort.is_some() { l(ko, "1 applied", "1개 적용").to_string() } else { String::new() }, Menu::Sort))
        .push(link(Icon::Group, l(ko, "Groups", "그룹"), String::new(), Menu::Group));
    container(body).width(Length::Fixed(320.0)).style(widgets::menu_style(pal)).into()
}

pub fn options(app: &App, compact: bool) -> Element<'_, Message> {
    let o = app.view_opts();
    let my = app.list_key() == "my";
    let open = matches!(app.view_menu, Some(Menu::Options | Menu::OptionsColumns));
    let b = tool(app, Icon::Options, app.s.options.to_string(), false, Menu::Options, None, compact);
    popover(b, open.then(|| options_panel(app, &o, my)), Message::ViewMenu(None)).into()
}

/// 그리드 머리글 오른쪽 "+"
pub fn add_column(app: &App, my: bool, w: f32, h: f32) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let open = app.view_menu == Some(Menu::AddColumn);
    let b = button(container(Icon::Plus.view_hover(14.0, pal.icon, pal.icon_hover)).center(Length::Fill))
        .on_press(Message::ViewMenu(if open { None } else { Some(Menu::AddColumn) }))
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .padding(0)
        .style(widgets::ghost_style(pal, 0.0, pal.icon));
    let anchor: Element<Message> = if open {
        b.into()
    } else {
        widgets::tip_top(pal, b, if ko { "필드 추가" } else { "Add field" })
    };
    let o = app.view_opts();
    popover(anchor, open.then(|| columns_page(app, &o, my, None)), Message::ViewMenu(None)).into()
}

/// 웹 "Add task ▾": Task(Default) · Approval · Milestone(Shift Tab M) · Section(Tab N)
pub fn add_task_menu(app: &App) -> Option<Element<'_, Message>> {
    if app.view_menu != Some(Menu::AddTask) {
        return None;
    }
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let keycap = |k: &'static str| -> Element<'_, Message> {
        container(t(k, ty::SMALL, pal.text_weak, crate::theme::mono()))
            .padding([1, 5])
            .style(move |_| container::Style { background: Some(Background::Color(pal.bg_medium)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() })
            .into()
    };
    let entry = |icon: Icon, label: &'static str, keys: Vec<&'static str>, msg: Message| -> Element<'_, Message> {
        let mut r = row![icon.view(16.0, pal.icon), t(label, ty::BODY, pal.text, theme::regular()), space::horizontal()].spacing(8).align_y(Alignment::Center);
        for k in keys {
            r = r.push(keycap(k));
        }
        button(r.spacing(4).height(Length::Fill)).on_press(msg).width(Length::Fill).height(Length::Fixed(36.0)).padding([0, 10]).style(widgets::ghost_style(pal, 6.0, pal.text)).into()
    };
    Some(menu(
        app,
        vec![
            entry(Icon::CheckCircle, l(ko, "Task", "작업"), vec![l(ko, "Default", "기본")], Message::CreateKind(None)),
            entry(Icon::Approval, l(ko, "Approval", "승인"), vec![], Message::CreateKind(Some("approval"))),
            entry(Icon::Milestone, l(ko, "Milestone", "마일스톤"), vec!["Shift", "Tab", "M"], Message::CreateKind(Some("milestone"))),
            entry(Icon::Group, l(ko, "Section", "섹션"), vec!["Tab", "N"], Message::StartAddSection(crate::SecPos::Top)),
        ],
        260.0,
    ))
}

/// 열 머리글 ▾ 메뉴(웹: Sort › · Filter · Group › · Add column · Move column › · Hide column; 이름 열은 정렬만)
pub fn column_menu(app: &App, col: Option<crate::viewopts::ColId>, my: bool) -> Element<'_, Message> {
    let ko = app.lang == crate::i18n::Lang::Ko;
    let set = |c: Change| Message::ViewSet(c);
    let mut items: Vec<Element<Message>> = Vec::new();
    let sort = match col {
        None => Some(SortKey::Alphabetical),
        Some(c) => c.sort_key(),
    };
    if let Some(k) = sort {
        items.push(item(app, Some(Icon::Sort), l(ko, "Sort ascending", "오름차순 정렬"), None, set(Change::SortBy(k, true))));
        items.push(item(app, Some(Icon::Sort), l(ko, "Sort descending", "내림차순 정렬"), None, set(Change::SortBy(k, false))));
    }
    let width_target = match col {
        None => crate::viewopts::ColWidthTarget::Name,
        Some(c) => crate::viewopts::ColWidthTarget::Col(c),
    };
    let has_custom_w = app.view_opts().has_custom_width(&width_target);
    let Some(c) = col else {
        if has_custom_w {
            items.push(item(app, Some(Icon::Refresh), l(ko, "Reset column width", "열 너비 초기화"), None, set(Change::ResetColWidth(width_target))));
        }
        return menu(app, items, 220.0);
    };
    items.push(item(app, Some(Icon::Filter), l(ko, "Filter", "필터"), None, Message::ViewMenu(Some(Menu::Filter))));
    if let Some(g) = c.group_key() {
        items.push(item(app, Some(Icon::Group), l(ko, "Group by this column", "이 열로 그룹"), None, set(Change::Group(g))));
    }
    items.push(item(app, Some(Icon::Plus), l(ko, "Add column", "열 추가"), None, Message::ViewMenu(Some(Menu::AddColumn))));
    let cols = app.view_opts().columns(my);
    let i = cols.iter().position(|x| *x == c).unwrap_or(0);
    if i > 0 {
        items.push(item(app, Some(Icon::ChevronLeft), l(ko, "Move column left", "열을 왼쪽으로"), None, set(Change::MoveCol(c, -1, my))));
    }
    if i + 1 < cols.len() {
        items.push(item(app, Some(Icon::ChevronRight), l(ko, "Move column right", "열을 오른쪽으로"), None, set(Change::MoveCol(c, 1, my))));
    }
    if has_custom_w {
        items.push(item(app, Some(Icon::Refresh), l(ko, "Reset column width", "열 너비 초기화"), None, set(Change::ResetColWidth(width_target))));
    }
    items.push(item(app, Some(Icon::Close), l(ko, "Hide column", "열 숨기기"), None, set(Change::ToggleCol(c, my))));
    menu(app, items, 230.0)
}

/// 섹션 ⋯ 메뉴(웹: 자동화 추가 › · Rename section · Add section › · Duplicate section · Expand or collapse groups › ·
/// Hide all empty groups · Delete section). 자동화는 공개 API 가 없어 브라우저로 열고, 복제는 인앱으로 처리한다.
pub fn section_menu<'a>(app: &'a App, gid: &str, empty: bool, deletable: bool, url: Option<String>) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let o = app.view_opts();
    let mut items: Vec<Element<Message>> = Vec::new();
    if let Some(u) = url {
        items.push(item(app, Some(Icon::Open), l(ko, "Add automation to section", "섹션에 자동화 추가"), None, Message::OpenUrl(u)));
    }
    items.push(item(app, Some(Icon::TextStyle), l(ko, "Rename section", "섹션 이름 바꾸기"), None, Message::StartRenameSection(gid.to_string())));
    items.push(item(app, Some(Icon::Plus), l(ko, "Add section above", "위에 섹션 추가"), None, Message::StartAddSection(crate::SecPos::Before(gid.to_string()))));
    items.push(item(app, Some(Icon::Plus), l(ko, "Add section below", "아래에 섹션 추가"), None, Message::StartAddSection(crate::SecPos::After(gid.to_string()))));
    if let Some(list) = app.current_list().filter(|l| !l.gid.is_empty()) {
        let sec_name = list.sections.iter().find(|s| s.gid == gid).map(|s| s.name.clone()).unwrap_or_default();
        items.push(item(
            app,
            Some(Icon::Copy),
            l(ko, "Duplicate section", "섹션 복제"),
            None,
            Message::DuplicateSection(list.gid.clone(), gid.to_string(), sec_name),
        ));
    }
    items.push(widgets::divider(pal.border));
    // 보드에서는 "열", 목록에서는 "묶음"(웹 문구)
    let board = app.tab().mode == crate::ListMode::Board;
    let (ex, co, sh, hi) = if board {
        (l(ko, "Expand all columns", "모든 열 펼치기"), l(ko, "Collapse all columns", "모든 열 접기"), l(ko, "Show all empty columns", "빈 열 보이기"), l(ko, "Hide all empty columns", "빈 열 숨기기"))
    } else {
        (l(ko, "Expand all groups", "모든 묶음 펼치기"), l(ko, "Collapse all groups", "모든 묶음 접기"), l(ko, "Show all empty groups", "빈 묶음 보이기"), l(ko, "Hide all empty groups", "빈 묶음 숨기기"))
    };
    items.push(item(app, Some(Icon::ChevronDown), ex, None, Message::CollapseAll(false)));
    items.push(item(app, Some(Icon::ChevronRight), co, None, Message::CollapseAll(true)));
    items.push(item(
        app,
        Some(Icon::Filter),
        if o.hide_empty { sh } else { hi },
        None,
        Message::ViewSet(Change::HideEmpty(!o.hide_empty)),
    ));
    items.push(widgets::divider(pal.border));
    // Asana 는 빈 섹션만 지운다(웹도 기본 섹션은 비활성)
    let del: Element<Message> = if empty && deletable {
        item(app, Some(Icon::Trash), l(ko, "Delete section", "섹션 삭제"), None, Message::DeleteSection(gid.to_string()))
    } else {
        container(row![Icon::Trash.view(16.0, pal.text_disabled), t(l(ko, "Delete section", "섹션 삭제"), ty::BODY, pal.text_disabled, theme::regular())].spacing(8).align_y(Alignment::Center))
            .height(Length::Fixed(36.0))
            .padding([0, 12])
            .center_y(Length::Fixed(36.0))
            .into()
    };
    items.push(del);
    menu(app, items, 260.0)
}

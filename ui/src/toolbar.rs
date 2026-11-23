//! 목록 툴바 오른쪽(웹 실측 2026-11-24): Filter · Sort · Group | Options · 검색.
//! 걸려 있으면 파란 칩 "Filters: N ×" / "Sorts: 1 ×" / "Groups: 1 ×", 누르면 패널(안에 드롭다운).

use crate::icons::Icon;
use crate::popover::popover;
use crate::theme::{self, ty};
use crate::viewopts::{Change, Completion, DueWindow, GroupKey, Menu, SortKey, ViewOpts};
use crate::widgets::{self, t};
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
        DueWindow::ThisWeek => l(ko, "Due this week", "이번 주 마감"),
        DueWindow::NextWeek => l(ko, "Due next week", "다음 주 마감"),
    }
}

/// 툴바 버튼: 꺼져 있으면 회색 글자 버튼, 걸려 있으면 파란 칩 + ×
fn tool<'a>(app: &'a App, icon: Icon, label: String, active: bool, open: Menu, clear: Option<Message>) -> Element<'a, Message> {
    let pal = app.pal;
    let fg = if active { pal.primary_text } else { pal.text_weak };
    let main = button(row![icon.view(12.0, fg), t(label, ty::SMALL, fg, theme::regular())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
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
    match clear.filter(|_| active) {
        Some(msg) => container(
            row![
                main,
                button(container(Icon::Close.view(12.0, pal.primary_text)).center(Length::Fill))
                    .on_press(msg)
                    .width(Length::Fixed(22.0))
                    .height(Length::Fixed(28.0))
                    .padding(0)
                    .style(widgets::ghost_style(pal, 6.0, pal.primary_text)),
            ]
            .align_y(Alignment::Center),
        )
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.selected_bg)),
            border: Border { radius: 6.0.into(), ..Border::default() },
            ..Default::default()
        })
        .into(),
        None => main.into(),
    }
}

/// 메뉴 항목 한 줄(아이콘 + 글, 선택이면 체크)
fn item<'a>(app: &'a App, icon: Option<Icon>, label: &'a str, checked: Option<bool>, msg: Message) -> Element<'a, Message> {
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
fn select<'a>(app: &'a App, icon: Option<Icon>, label: &'a str, width: f32, open: Menu, parent: Menu, list: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    if let Some(i) = icon {
        r = r.push(i.view(16.0, pal.icon));
    }
    r = r.push(t(label, ty::BODY, pal.text, theme::regular()));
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
    let m = app.view_menu;
    let set = |c: Change| Message::ViewSet(c);
    let toggle_completion = |c: Completion| set(Change::Completion(if o.completion == c { Completion::All } else { c }));
    let toggle_due = |w: DueWindow| set(Change::Due(if o.due == Some(w) { None } else { Some(w) }));
    let quick = row![
        chip(app, Icon::CheckCircle, completion_label(Completion::Incomplete, ko), o.completion == Completion::Incomplete, toggle_completion(Completion::Incomplete)),
        chip(app, Icon::CheckCircle, completion_label(Completion::Completed, ko), o.completion == Completion::Completed, toggle_completion(Completion::Completed)),
        chip(app, Icon::Calendar, due_label(DueWindow::ThisWeek, ko), o.due == Some(DueWindow::ThisWeek), toggle_due(DueWindow::ThisWeek)),
        chip(app, Icon::Calendar, due_label(DueWindow::NextWeek, ko), o.due == Some(DueWindow::NextWeek), toggle_due(DueWindow::NextWeek)),
    ]
    .spacing(8);
    let mut body = column![t(l(ko, "Quick filters", "빠른 필터"), ty::SMALL, pal.text_weak, theme::regular()), quick].spacing(8);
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
                select(app, Some(Icon::CheckCircle), l(ko, "Completion status", "완료 상태"), 160.0, Menu::Filter, Menu::Filter, None),
                select(app, None, completion_label(o.completion, ko), 180.0, Menu::FilterCompletion, Menu::Filter, list),
                remove(app, set(Change::Completion(Completion::All))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if let Some(w) = o.due {
        let list = (m == Some(Menu::FilterDue)).then(|| {
            menu(
                app,
                [DueWindow::ThisWeek, DueWindow::NextWeek].into_iter().map(|x| item(app, None, due_label(x, ko), Some(w == x), set(Change::Due(Some(x))))).collect(),
                220.0,
            )
        });
        rows = rows.push(
            row![
                select(app, Some(Icon::Calendar), l(ko, "Due date", "마감일"), 160.0, Menu::Filter, Menu::Filter, None),
                select(app, None, due_label(w, ko), 180.0, Menu::FilterDue, Menu::Filter, list),
                remove(app, set(Change::Due(None))),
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
    if !adds.is_empty() {
        let list = (m == Some(Menu::FilterAdd)).then(|| menu(app, adds, 220.0));
        let b = button(row![Icon::Plus.view(12.0, pal.text_weak), t(l(ko, "Add filter", "필터 추가"), ty::SMALL, pal.text_weak, theme::regular()), Icon::ChevronDown.view(10.0, pal.text_weak)].spacing(4).align_y(Alignment::Center))
            .on_press(Message::ViewMenu(Some(if m == Some(Menu::FilterAdd) { Menu::Filter } else { Menu::FilterAdd })))
            .padding([4, 6])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak));
        body = body.push(popover(b, list, Message::ViewMenu(Some(Menu::Filter))));
    }
    panel(app, l(ko, "Filters", "필터"), Some(set(Change::ClearFilters)), body.into(), 560.0)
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
        select(app, Some(icon), label, 170.0, Menu::SortField, Menu::Sort, fields),
        select(app, None, if o.sort_asc { l(ko, "Ascending", "오름차순") } else { l(ko, "Descending", "내림차순") }, 150.0, Menu::SortDir, Menu::Sort, dirs),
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
        select(app, Some(icon), label, 170.0, Menu::GroupField, Menu::Group, fields),
        select(app, None, order, 150.0, Menu::GroupDir, Menu::Group, dirs),
        remove(app, set(Change::Group(GroupKey::Sections))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    panel(app, l(ko, "Groups", "그룹"), Some(set(Change::Group(GroupKey::Sections))), body.into(), 410.0)
}

/// 툴바 오른쪽 Filter · Sort · Group (Options·검색은 pages.rs)
pub fn tools(app: &App) -> Element<'_, Message> {
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let o = app.view_opts();
    let m = app.view_menu;
    let close = Message::ViewMenu(None);
    let n = o.filter_count();
    let filter_label = if n > 0 { if ko { format!("필터: {n}") } else { format!("Filters: {n}") } } else { s.filter.to_string() };
    let filter_open = matches!(m, Some(Menu::Filter | Menu::FilterCompletion | Menu::FilterDue | Menu::FilterAdd));
    let sort_open = matches!(m, Some(Menu::Sort | Menu::SortField | Menu::SortDir));
    let group_open = matches!(m, Some(Menu::Group | Menu::GroupField | Menu::GroupDir));
    let filter = popover(
        tool(app, Icon::Filter, filter_label, n > 0, Menu::Filter, Some(Message::ViewSet(Change::ClearFilters))),
        filter_open.then(|| filter_panel(app, &o)),
        close.clone(),
    );
    let sort = popover(
        tool(app, Icon::Sort, if o.sort.is_some() { l(ko, "Sorts: 1", "정렬: 1").to_string() } else { s.sort.to_string() }, o.sort.is_some(), Menu::Sort, Some(Message::ViewSet(Change::Sort(None)))),
        sort_open.then(|| sort_panel(app, &o)),
        close.clone(),
    );
    let grouped = o.group != GroupKey::Sections;
    let group = popover(
        tool(app, Icon::Group, if grouped { l(ko, "Groups: 1", "그룹: 1").to_string() } else { s.group.to_string() }, grouped, Menu::Group, Some(Message::ViewSet(Change::Group(GroupKey::Sections)))),
        group_open.then(|| group_panel(app, &o)),
        close,
    );
    row![filter, sort, group].spacing(4).align_y(Alignment::Center).into()
}

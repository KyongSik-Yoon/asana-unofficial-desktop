//! 탑바 검색 드롭다운(웹 실측: 572 폭, 필터 팝오버, Recents 커스텀 상태 배지 + 커스텀 ID, 키보드 ↑/↓ 탐색, 일치 굵게).

use crate::icons::Icon;
use crate::ipc::{ProjectRef, Typeahead, TypeaheadTask, TypeaheadUser};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, row_style, t};
use crate::{App, Message, Page};
use iced::widget::{button, column, container, mouse_area, rich_text, row, space, span, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    All,
    Tasks,
    Projects,
    People,
}

impl Kind {
    pub fn api(self) -> &'static str {
        match self {
            Kind::All => "all",
            Kind::Tasks => "task",
            Kind::Projects => "project",
            Kind::People => "user",
        }
    }
}

/// 키보드 탐색용 검색 결과 항목
#[derive(Debug, Clone)]
pub enum Entry {
    Task(String),
    Project(String, String),
    User(String, String),
}

pub fn visible_entries(app: &App) -> Vec<Entry> {
    let Some(r) = app.search_results.as_ref() else { return Vec::new() };
    let q = app.search.trim();
    let filter_task = |tk: &&TypeaheadTask| !app.search_only_incomplete || !tk.completed;
    let mut out = Vec::new();
    if q.is_empty() {
        for tk in r.tasks.iter().filter(filter_task).take(4) {
            out.push(Entry::Task(tk.gid.clone()));
        }
        for u in r.users.iter().take(2) {
            out.push(Entry::User(u.gid.clone(), u.name.clone()));
        }
        for p in r.projects.iter().take(2) {
            out.push(Entry::Project(p.gid.clone(), p.name.clone()));
        }
    } else {
        for tk in r.tasks.iter().filter(filter_task).take(5) {
            out.push(Entry::Task(tk.gid.clone()));
        }
        for p in r.projects.iter().take(3) {
            out.push(Entry::Project(p.gid.clone(), p.name.clone()));
        }
        for u in r.users.iter().take(3) {
            out.push(Entry::User(u.gid.clone(), u.name.clone()));
        }
    }
    out
}

/// 유니코드 안전 문자 단위 검색어 강조(대소문자 변환 시 바이트 길이가 달라도 안전)
fn highlight<'a>(name: &str, query: &str, color: Color) -> Element<'a, Message> {
    let name = ellipsize(name, 70);
    let q: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
    if q.is_empty() {
        return t(name, (14.0, 20.0), color, theme::regular()).into();
    }
    let orig: Vec<char> = name.chars().collect();
    let lower: Vec<char> = orig.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    if lower.len() < q.len() {
        return t(name, (14.0, 20.0), color, theme::regular()).into();
    }
    let mut spans: Vec<iced::widget::text::Span<'a, Message>> = Vec::new();
    let mut i = 0;
    let mut seg_start = 0;
    let mut matched = false;
    while i + q.len() <= lower.len() {
        if lower[i..i + q.len()] == q[..] {
            if i > seg_start {
                spans.push(span(orig[seg_start..i].iter().collect::<String>()).color(color).font(theme::regular()));
            }
            spans.push(span(orig[i..i + q.len()].iter().collect::<String>()).color(color).font(theme::bold_font()));
            i += q.len();
            seg_start = i;
            matched = true;
        } else {
            i += 1;
        }
    }
    if !matched {
        return t(name, (14.0, 20.0), color, theme::regular()).into();
    }
    if seg_start < orig.len() {
        spans.push(span(orig[seg_start..].iter().collect::<String>()).color(color).font(theme::regular()));
    }
    rich_text(spans).size(14).line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(20.0))).into()
}

fn group_title<'a>(app: &'a App, label: &'a str) -> Element<'a, Message> {
    container(t(label, ty::SMALL, app.pal.text_weak, theme::regular())).padding(Padding { top: 10.0, bottom: 4.0, left: 16.0, right: 16.0 }).into()
}

fn item<'a>(app: &'a App, lead: Element<'a, Message>, title: Element<'a, Message>, sub: Option<Element<'a, Message>>, trail: Element<'a, Message>, msg: Message, active: bool) -> Element<'a, Message> {
    let mut col = column![title].spacing(2);
    if let Some(s) = sub {
        col = col.push(s);
    }
    button(row![container(lead).width(Length::Fixed(24.0)), col, space::horizontal(), trail].spacing(8).align_y(Alignment::Center))
        .on_press(msg)
        .width(Length::Fill)
        .padding([8, 16])
        .style(row_style(app.pal.bg_hover, active.then_some(app.pal.selected_bg)))
        .into()
}

fn status_badge<'a>(app: &'a App, tk: &'a TypeaheadTask) -> Element<'a, Message> {
    let pal = app.pal;
    if let Some(st) = tk.custom_status.as_ref().filter(|s| !s.name.is_empty()) {
        let bg = if st.color.is_empty() || st.color == "none" { pal.bg_strong } else { theme::project_swatch(Some(st.color.as_str())) };
        let ch: String = if st.abbr.is_empty() { st.name.chars().take(1).collect() } else { st.abbr.clone() };
        return container(t(ch, (12.0, 16.0), Color::from_rgb8(0x05, 0x05, 0x05), theme::medium()))
            .center(Length::Fixed(16.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                border: Border { radius: 3.0.into(), ..Border::default() },
                ..Default::default()
            })
            .into();
    }
    if tk.completed {
        Icon::CheckCircleFilled.view(16.0, pal.success_icon).into()
    } else {
        Icon::CheckCircle.view(16.0, pal.icon).into()
    }
}

fn task_item<'a>(app: &'a App, tk: &'a TypeaheadTask, q: &str, active: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let lead = status_badge(app, tk);
    let title: Element<Message> = if tk.custom_id.is_empty() {
        highlight(&tk.name, q, pal.text)
    } else {
        row![
            t(format!("{} ·", tk.custom_id), ty::SMALL, pal.text_weak, theme::regular()),
            highlight(&tk.name, q, pal.text),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    };
    let sub = tk.projects.first().map(|p| {
        row![widgets::swatch(p.color.as_deref(), 6.0, 3.0), t(ellipsize(&p.name, 50), ty::SMALL, pal.text_weak, theme::regular())]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
    });
    let trail: Element<Message> = match &tk.assignee {
        Some(a) => app.avatar(&a.gid, &a.name, a.photo.as_deref(), 20.0),
        None => space().into(),
    };
    item(app, lead, title, sub, trail, Message::SearchPickTask(tk.gid.clone()), active)
}

fn user_item<'a>(app: &'a App, u: &'a TypeaheadUser, q: &str, active: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let title = row![highlight(&u.name, q, pal.text), t(u.email.clone().unwrap_or_default(), ty::SMALL, pal.text_weak, theme::regular())]
        .spacing(8)
        .align_y(Alignment::Center);
    item(
        app,
        app.avatar(&u.gid, &u.name, u.photo.as_deref(), 20.0),
        title.into(),
        None,
        space().into(),
        Message::Navigate(Page::Profile { gid: u.gid.clone(), name: u.name.clone() }),
        active,
    )
}

pub fn view<'a>(app: &'a App) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let q = app.search.as_str();
    let ws_name = app.me.as_ref().map(|m| m.workspace.name.clone()).unwrap_or_default();

    let mut input_row = row![
        text_input(&app.s.search_in.replace("{}", &ws_name), q)
            .id(crate::shell::SEARCH_ID)
            .on_input(Message::SearchEdited)
            .on_submit(Message::SearchSubmit)
            .size(14)
            .padding(0)
            .font(theme::regular())
            .style(move |_, _| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                icon: pal.icon,
                placeholder: pal.text_weak,
                value: pal.text,
                selection: pal.selected_bg,
            }),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if !q.is_empty() {
        input_row = input_row.push(widgets::icon_button(pal, Icon::Close, 12.0, 20.0, Message::SearchEdited(String::new())));
    }
    let filter_on = app.search_filters_open || app.search_only_incomplete || app.search_kind != Kind::All;
    let filter_fg = if filter_on { pal.primary_text } else { pal.text_weak };
    input_row = input_row.push(
        button(row![Icon::Filter.view(12.0, filter_fg), t(if ko { "필터" } else { "Filters" }, ty::SMALL, filter_fg, theme::regular())].spacing(4).align_y(Alignment::Center))
            .on_press(Message::SearchToggleFilters)
            .padding([3, 6])
            .style(widgets::ghost_style(pal, 6.0, filter_fg)),
    );
    let input = container(input_row).padding([0, 16]).height(Length::Fixed(36.0)).center_y(Length::Fixed(36.0)).style(move |_| container::Style {
        background: Some(Background::Color(pal.bg)),
        border: Border { radius: 18.0.into(), width: 2.0, color: pal.primary_bg },
        ..Default::default()
    });

    let chip = |icon: Icon, label: &'static str, kind: Kind| -> Element<'a, Message> {
        let on = app.search_kind == kind;
        button(row![icon.view(14.0, pal.text), t(label, ty::BODY, pal.text, theme::regular())].spacing(6).align_y(Alignment::Center))
            .on_press(Message::SearchKind(if on { Kind::All } else { kind }))
            .padding([4, 12])
            .style(move |_, st| button::Style {
                background: Some(Background::Color(if on { pal.selected_bg } else if matches!(st, button::Status::Hovered) { pal.btn2_hover } else { pal.bg })),
                text_color: pal.text,
                border: Border { radius: 16.0.into(), width: 1.0, color: if on { pal.primary_bg } else { pal.border_strong } },
                shadow: Shadow::default(),
                snap: true,
            })
            .into()
    };
    let chips = row![
        chip(Icon::CheckCircle, if ko { "작업" } else { "Tasks" }, Kind::Tasks),
        chip(Icon::Clipboard, if ko { "프로젝트" } else { "Projects" }, Kind::Projects),
        chip(Icon::Person, if ko { "사람" } else { "People" }, Kind::People),
        link_chip(app, Icon::UserPlus, if ko { "AI 팀원" } else { "AI Teammates" }, "https://app.asana.com/0/ai"),
        link_chip(app, Icon::More, if ko { "더보기" } else { "More" }, "https://app.asana.com/0/search"),
    ]
    .spacing(8);

    let filter_bar: Option<Element<Message>> = app.search_filters_open.then(|| {
        let inc = app.search_only_incomplete;
        container(
            row![
                button(
                    row![
                        (if inc { Icon::Check } else { Icon::CheckCircle }).view(12.0, if inc { pal.primary_text } else { pal.text_weak }),
                        t(if ko { "미완료 작업만" } else { "Incomplete tasks only" }, ty::SMALL, if inc { pal.primary_text } else { pal.text }, theme::regular()),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SearchToggleIncomplete)
                .padding([4, 10])
                .style(move |_, st| button::Style {
                    background: Some(Background::Color(if inc { pal.selected_bg } else if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg_medium })),
                    border: Border { radius: 12.0.into(), width: if inc { 1.0 } else { 0.0 }, color: pal.primary_bg },
                    ..Default::default()
                }),
                space::horizontal(),
                button(t(if ko { "웹에서 고급 검색" } else { "Advanced search in browser" }, ty::SMALL, pal.primary_text, theme::regular()))
                    .on_press(Message::OpenUrl(web_url(q, false)))
                    .padding([4, 8])
                    .style(widgets::ghost_style(pal, 4.0, pal.primary_text)),
            ]
            .align_y(Alignment::Center),
        )
        .padding(Padding { left: 16.0, right: 16.0, bottom: 8.0, top: 0.0 })
        .into()
    });

    let mut body = column![];
    match &app.search_results {
        None => body = body.push(container(t(app.s.loading, ty::SMALL, pal.text_weak, theme::regular())).padding(16)),
        Some(r) => body = body.push(results(app, r, q)),
    }
    let footer: Element<Message> = if q.is_empty() {
        column![
            group_title(app, if ko { "저장된 검색" } else { "Saved searches" }),
            container(column![
                row![
                    saved_chip(
                        app,
                        Icon::CheckCircle,
                        if ko { "내가 만든 작업" } else { "Tasks I've created" },
                        Message::Navigate(Page::Search {
                            title: if ko { "내가 만든 작업" } else { "Tasks I've created" }.into(),
                            query: String::new(),
                            created_by_me: true,
                        }),
                    ),
                    saved_chip(app, Icon::ChevronRight, if ko { "내가 배정한 작업" } else { "Tasks I've assigned to others" }, Message::Navigate(Page::Home)),
                    saved_chip(app, Icon::CheckCircleFilled, if ko { "최근 완료한 작업" } else { "Recently completed tasks" }, Message::SearchCompletedShortcut),
                ]
                .spacing(8),
                saved_chip(app, Icon::Trash, if ko { "삭제됨" } else { "Deleted" }, Message::OpenUrl("https://app.asana.com/0/search?is_deleted=true".into())),
            ]
            .spacing(8))
            .padding(Padding { left: 16.0, right: 16.0, bottom: 16.0, top: 4.0 }),
        ]
        .into()
    } else {
        button(row![Icon::Search.view(16.0, pal.icon), t("↵ Enter", ty::SMALL, pal.text, theme::medium()), t(if ko { "전체 결과 보기" } else { "to view all results" }, ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center))
            .on_press(Message::SearchSubmit)
            .width(Length::Fill)
            .padding([12, 16])
            .style(row_style(pal.bg_hover, None))
            .into()
    };

    let mut panel_col = column![container(input).padding(Padding { top: 6.0, left: 16.0, right: 16.0, bottom: 0.0 }), container(chips).padding([12, 16])];
    if let Some(fb) = filter_bar {
        panel_col = panel_col.push(fb);
    }
    let panel = container(panel_col.push(body).push(footer))
        .width(Length::Fixed(572.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border { radius: 4.0.into(), width: 1.0, color: pal.border },
            shadow: Shadow { color: pal.shadow, offset: Vector::new(0.0, 6.0), blur_radius: 12.0 },
            ..Default::default()
        });
    iced::widget::stack![
        mouse_area(container(space()).width(Length::Fill).height(Length::Fill)).on_press(Message::CloseSearch),
        container(mouse_area(panel).on_press(Message::Noop)).padding(Padding { top: crate::shell::TAB_BAR_H, left: ((app.width - 540.0) / 2.0 - 16.0).max(0.0), ..Padding::ZERO }),
    ]
    .into()
}

fn link_chip<'a>(app: &'a App, icon: Icon, label: &'a str, url: &'static str) -> Element<'a, Message> {
    let pal = app.pal;
    button(row![icon.view(14.0, pal.text), t(label, ty::BODY, pal.text, theme::regular())].spacing(6).align_y(Alignment::Center))
        .on_press(Message::OpenUrl(url.into()))
        .padding([4, 12])
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.btn2_hover } else { pal.bg })),
            text_color: pal.text,
            border: Border { radius: 16.0.into(), width: 1.0, color: pal.border_strong },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

fn saved_chip<'a>(app: &'a App, icon: Icon, label: &'a str, msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    button(row![icon.view(12.0, pal.text), t(label, ty::SMALL, pal.text, theme::regular())].spacing(4).align_y(Alignment::Center))
        .on_press(msg)
        .padding([4, 10])
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg_medium })),
            text_color: pal.text,
            border: Border { radius: 14.0.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

fn results<'a>(app: &'a App, r: &'a Typeahead, q: &str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let filter_task = |tk: &&TypeaheadTask| !app.search_only_incomplete || !tk.completed;
    let mut col = column![];
    let mut idx = 0usize;
    let mut next_active = || {
        let on = app.search_cursor == Some(idx);
        idx += 1;
        on
    };
    if q.is_empty() {
        col = col.push(group_title(app, if ko { "최근 항목" } else { "Recents" }));
        for tk in r.tasks.iter().filter(filter_task).take(4) {
            col = col.push(task_item(app, tk, q, next_active()));
        }
        for u in r.users.iter().take(2) {
            col = col.push(user_item(app, u, q, next_active()));
        }
        for p in r.projects.iter().take(2) {
            col = col.push(project_item(app, p, q, next_active()));
        }
        return col.into();
    }
    let tasks: Vec<&TypeaheadTask> = r.tasks.iter().filter(filter_task).take(5).collect();
    if !tasks.is_empty() {
        col = col.push(group_title(app, if ko { "작업" } else { "Tasks" }));
        for tk in tasks {
            col = col.push(task_item(app, tk, q, next_active()));
        }
        col = col.push(show_more(app, if ko { "작업 더 보기" } else { "Show more tasks" }));
    }
    if !r.projects.is_empty() {
        col = col.push(group_title(app, if ko { "프로젝트" } else { "Projects" }));
        for p in r.projects.iter().take(3) {
            col = col.push(project_item(app, p, q, next_active()));
        }
    }
    if !r.users.is_empty() {
        col = col.push(group_title(app, if ko { "사람" } else { "People" }));
        for u in r.users.iter().take(3) {
            col = col.push(user_item(app, u, q, next_active()));
        }
    }
    if idx == 0 {
        col = col.push(container(t(if ko { "결과가 없습니다" } else { "No results" }, ty::BODY, pal.text_weak, theme::regular())).padding(16));
    }
    col.into()
}

fn show_more<'a>(app: &'a App, label: &'a str) -> Element<'a, Message> {
    button(t(label, ty::SMALL, app.pal.primary_text, theme::regular()))
        .on_press(Message::SearchSubmit)
        .padding([4, 16])
        .style(row_style(Color::TRANSPARENT, None))
        .into()
}

fn project_item<'a>(app: &'a App, p: &'a ProjectRef, q: &str, active: bool) -> Element<'a, Message> {
    item(
        app,
        crate::shell::project_icon(p.color.as_deref(), p.icon.as_deref(), 20.0, 12.0, 6.0),
        highlight(&p.name, q, app.pal.text),
        None,
        space().into(),
        Message::SearchPickProject(p.gid.clone(), p.name.clone()),
        active,
    )
}

/// 브라우저 폴백·외부 열기용 Asana 웹 검색 URL 생성
pub fn web_url(query: &str, created_by_me: bool) -> String {
    let mut params = Vec::new();
    let q = query.trim();
    if !q.is_empty() {
        params.push(format!("q={}", crate::ipc::enc(q)));
    }
    if created_by_me {
        params.push("created_by.any=me".into());
    }
    if params.is_empty() {
        "https://app.asana.com/0/search".into()
    } else {
        format!("https://app.asana.com/0/search?{}", params.join("&"))
    }
}

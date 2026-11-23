//! 탑바 검색 드롭다운(웹 실측: 572 폭, 흰 배경 r4, 1px #eaeaea + 0 6 12 그림자, 필터 칩, Recents/그룹, 일치 부분 굵게).

use crate::icons::Icon;
use crate::ipc::{Typeahead, TypeaheadTask, TypeaheadUser};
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

/// 이름에서 검색어와 일치하는 부분을 굵게
fn highlight<'a>(name: &str, query: &str, color: Color) -> Element<'a, Message> {
    let name = ellipsize(name, 70);
    let q = query.trim();
    if q.is_empty() || !name.to_lowercase().contains(&q.to_lowercase()) {
        return t(name, (14.0, 20.0), color, theme::regular()).into();
    }
    let lower = name.to_lowercase();
    let mut spans: Vec<iced::widget::text::Span<'a, Message>> = Vec::new();
    if !q.is_empty() {
        let ql = q.to_lowercase();
        let mut last = 0;
        for (i, _) in lower.match_indices(&ql) {
            if i < last || !name.is_char_boundary(i) || !name.is_char_boundary(i + ql.len()) {
                continue;
            }
            spans.push(span(name[last..i].to_string()).color(color).font(theme::regular()));
            spans.push(span(name[i..i + ql.len()].to_string()).color(color).font(theme::bold_font()));
            last = i + ql.len();
        }
        spans.push(span(name[last..].to_string()).color(color).font(theme::regular()));
    } else {
        spans.push(span(name.clone()).color(color).font(theme::regular()));
    }
    rich_text(spans).size(14).line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(20.0))).into()
}

fn group_title<'a>(app: &'a App, label: &'a str) -> Element<'a, Message> {
    container(t(label, ty::SMALL, app.pal.text_weak, theme::regular())).padding(Padding { top: 10.0, bottom: 4.0, left: 16.0, right: 16.0 }).into()
}

fn item<'a>(app: &'a App, lead: Element<'a, Message>, title: Element<'a, Message>, sub: Option<Element<'a, Message>>, trail: Element<'a, Message>, msg: Message) -> Element<'a, Message> {
    let mut col = column![title].spacing(2);
    if let Some(s) = sub {
        col = col.push(s);
    }
    button(row![container(lead).width(Length::Fixed(24.0)), col, space::horizontal(), trail].spacing(8).align_y(Alignment::Center))
        .on_press(msg)
        .width(Length::Fill)
        .padding([8, 16])
        .style(row_style(app.pal.bg_hover, None))
        .into()
}

fn task_item<'a>(app: &'a App, tk: &'a TypeaheadTask, q: &str) -> Element<'a, Message> {
    let pal = app.pal;
    let lead: Element<Message> = if tk.completed { Icon::CheckCircleFilled.view(16.0, pal.success_icon).into() } else { Icon::CheckCircle.view(16.0, pal.icon).into() };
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
    item(app, lead, highlight(&tk.name, q, pal.text), sub, trail, Message::SearchPickTask(tk.gid.clone()))
}

fn user_item<'a>(app: &'a App, u: &'a TypeaheadUser, q: &str) -> Element<'a, Message> {
    let pal = app.pal;
    let title = row![highlight(&u.name, q, pal.text), t(u.email.clone().unwrap_or_default(), ty::SMALL, pal.text_weak, theme::regular())]
        .spacing(8)
        .align_y(Alignment::Center);
    item(
        app,
        app.avatar(&u.gid, &u.name, u.photo.as_deref(), 20.0),
        title.into(),
        None,
        Icon::Search.view(0.0, pal.icon).into(),
        Message::OpenUrl(format!("https://app.asana.com/0/profile/{}", u.gid)),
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
    input_row = input_row.push(
        row![Icon::Filter.view(12.0, pal.text_weak), t(if ko { "필터" } else { "Filters" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center),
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
                    saved_chip(app, Icon::CheckCircle, if ko { "내가 만든 작업" } else { "Tasks I've created" }),
                    saved_chip(app, Icon::ChevronRight, if ko { "내가 배정한 작업" } else { "Tasks I've assigned to others" }),
                    saved_chip(app, Icon::CheckCircleFilled, if ko { "최근 완료한 작업" } else { "Recently completed tasks" }),
                ]
                .spacing(8),
                saved_chip(app, Icon::Trash, if ko { "삭제됨" } else { "Deleted" }),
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

    let panel = container(column![container(input).padding(Padding { top: 6.0, left: 16.0, right: 16.0, bottom: 0.0 }), container(chips).padding([12, 16]), body, footer])
        .width(Length::Fixed(572.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border { radius: 4.0.into(), width: 1.0, color: pal.border },
            shadow: Shadow { color: pal.shadow, offset: Vector::new(0.0, 6.0), blur_radius: 12.0 },
            ..Default::default()
        });
    // 바깥 클릭 → 닫기(웹)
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

fn saved_chip<'a>(app: &'a App, icon: Icon, label: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    button(row![icon.view(12.0, pal.text), t(label, ty::SMALL, pal.text, theme::regular())].spacing(4).align_y(Alignment::Center))
        .on_press(Message::OpenUrl("https://app.asana.com/0/search".into()))
        .padding([4, 10])
        .style(move |_, _| button::Style {
            background: Some(Background::Color(pal.bg_medium)),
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
    let mut col = column![];
    if q.is_empty() {
        // 웹 Recents: 작업 → 사람 → 프로젝트
        col = col.push(group_title(app, if ko { "최근 항목" } else { "Recents" }));
        for tk in r.tasks.iter().take(3) {
            col = col.push(task_item(app, tk, q));
        }
        for u in r.users.iter().take(2) {
            col = col.push(user_item(app, u, q));
        }
        for p in r.projects.iter().take(2) {
            col = col.push(project_item(app, p, q));
        }
        return col.into();
    }
    if !r.tasks.is_empty() {
        col = col.push(group_title(app, if ko { "작업" } else { "Tasks" }));
        for tk in r.tasks.iter().take(3) {
            col = col.push(task_item(app, tk, q));
        }
        col = col.push(show_more(app, if ko { "작업 더 보기" } else { "Show more tasks" }));
    }
    if !r.projects.is_empty() {
        col = col.push(group_title(app, if ko { "프로젝트" } else { "Projects" }));
        for p in r.projects.iter().take(3) {
            col = col.push(project_item(app, p, q));
        }
    }
    if !r.users.is_empty() {
        col = col.push(group_title(app, if ko { "사람" } else { "People" }));
        for u in r.users.iter().take(3) {
            col = col.push(user_item(app, u, q));
        }
    }
    if r.tasks.is_empty() && r.projects.is_empty() && r.users.is_empty() {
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

fn project_item<'a>(app: &'a App, p: &'a crate::ipc::ProjectRef, q: &str) -> Element<'a, Message> {
    item(
        app,
        crate::shell::project_icon(p.color.as_deref(), p.icon.as_deref(), 20.0, 12.0, 6.0),
        highlight(&p.name, q, app.pal.text),
        None,
        space().into(),
        Message::SearchPickProject(p.gid.clone(), p.name.clone()),
    )
}

#[allow(dead_code)]
fn _page(_: Page) {}

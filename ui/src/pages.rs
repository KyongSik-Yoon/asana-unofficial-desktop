//! 페이지 본문: 홈, 내 작업, 수신함, 프로젝트.

use crate::dates;
use crate::icons::Icon;
use crate::ipc::TaskRow;
use crate::list::{self, Kind};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, row_style, t};
use crate::{App, ListMode, Message, Page};
use iced::widget::{button, column, container, row, scrollable, space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow};

/// 뷰 탭 하나: (라벨, 이 앱이 그리는 모드 또는 브라우저로 넘길 URL)
enum TabTarget {
    Mode(ListMode),
    Browser(String),
}

fn view_tabs<'a>(app: &'a App, tabs: Vec<(&'a str, TabTarget)>) -> Element<'a, Message> {
    let pal = app.pal;
    let current = app.tab().mode;
    let mut r = row![].spacing(16).align_y(Alignment::End);
    for (label, target) in tabs {
        let (active, msg) = match target {
            TabTarget::Mode(m) => (m == current, Message::SetMode(m)),
            TabTarget::Browser(url) => (false, Message::OpenUrl(url)),
        };
        let underline = container(space())
            .width(Length::Fill)
            .height(Length::Fixed(2.0))
            .style(move |_| container::Style {
                background: active.then_some(Background::Color(pal.text)),
                ..Default::default()
            });
        r = r.push(
            button(
                column![
                    container(t(label, ty::BODY, if active { pal.text } else { pal.text_weak }, theme::medium())).padding([0, 2]),
                    underline,
                ]
                .spacing(8)
                .width(Length::Shrink),
            )
            .on_press(msg)
            .padding(Padding { top: 4.0, ..Padding::ZERO })
            .style(row_style(Color::TRANSPARENT, None)),
        );
    }
    r = r.push(container(Icon::Plus.view(16.0, pal.icon)).padding(Padding { bottom: 10.0, ..Padding::ZERO }));
    r.into()
}

fn page_header<'a>(app: &'a App, icon: Element<'a, Message>, title: String, tabs: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut col = column![
        row![icon, t(title, ty::H5, pal.text, theme::semibold()), Icon::ChevronDown.view(16.0, pal.icon)]
            .spacing(12)
            .align_y(Alignment::Center),
    ]
    .spacing(8)
    .padding(Padding { top: 16.0, left: 24.0, right: 24.0, bottom: 0.0 });
    if let Some(tabs) = tabs {
        col = col.push(tabs);
    }
    column![col, widgets::divider(pal.border)].into()
}

fn toolbar<'a>(app: &'a App, add_section: String) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let add = button(
        row![Icon::Plus.view(14.0, Color::WHITE), t(s.add_task, ty::BODY, Color::WHITE, theme::medium())]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .on_press(Message::StartAdd(add_section))
    .padding([4, 10])
    .style(widgets::primary_style(pal));
    let tool = |icon: Icon, label: &'a str| -> Element<'a, Message> {
        button(row![icon.view(16.0, pal.text_weak), t(label, ty::BODY, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
            .on_press(Message::Noop)
            .padding([4, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
            .into()
    };
    row![
        add,
        space::horizontal(),
        tool(Icon::Filter, s.filter),
        tool(Icon::Sort, s.sort),
        tool(Icon::Group, s.group),
        tool(Icon::Options, s.options),
    ]
    .spacing(4)
    .padding([12, 24])
    .align_y(Alignment::Center)
    .into()
}

fn loading<'a>(app: &'a App) -> Element<'a, Message> {
    container(t(app.s.loading, ty::BODY, app.pal.text_weak, theme::regular())).center(Length::Fill).into()
}

// ---------- 내 작업 ----------

pub fn my_tasks(app: &App) -> Element<'_, Message> {
    let s = app.s;
    let me = app.me.as_ref();
    let icon = match me {
        Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 36.0),
        None => app.empty_avatar(36.0),
    };
    let tabs = view_tabs(
        app,
        vec![
            (s.list, TabTarget::Mode(ListMode::List)),
            (s.board, TabTarget::Mode(ListMode::Board)),
            (s.calendar, TabTarget::Browser("https://app.asana.com/0/my-tasks/calendar".into())),
            (s.dashboard, TabTarget::Browser("https://app.asana.com/0/my-tasks/dashboard".into())),
            (s.files, TabTarget::Browser("https://app.asana.com/0/my-tasks/files".into())),
        ],
    );
    let body: Element<Message> = match &app.my_tasks {
        Some(l) => {
            let first = l.sections.first().map(|x| x.gid.clone()).unwrap_or_default();
            column![toolbar(app, first), list::view(app, l, Kind::MyTasks)].into()
        }
        None => loading(app),
    };
    column![page_header(app, icon, s.my_tasks.into(), Some(tabs)), body].into()
}

// ---------- 프로젝트 ----------

pub fn project<'a>(app: &'a App, gid: &'a str, name: &'a str) -> Element<'a, Message> {
    let s = app.s;
    let data = app.projects.get(gid);
    let color = data.and_then(|d| d.color.as_deref());
    let base = format!("https://app.asana.com/0/{gid}");
    let icon = container(Icon::List.view(20.0, Color::from_rgb8(0x05, 0x05, 0x05)))
        .center(Length::Fixed(36.0))
        .style({
            let c = theme::project_swatch(color);
            move |_| container::Style {
                background: Some(Background::Color(c)),
                border: Border { radius: 8.0.into(), ..Border::default() },
                ..Default::default()
            }
        });
    let tabs = view_tabs(
        app,
        vec![
            (s.overview, TabTarget::Browser(format!("{base}/overview"))),
            (s.list, TabTarget::Mode(ListMode::List)),
            (s.board, TabTarget::Mode(ListMode::Board)),
            (s.timeline, TabTarget::Browser(format!("{base}/timeline"))),
            (s.dashboard, TabTarget::Browser(format!("{base}/dashboard"))),
            (s.calendar, TabTarget::Browser(format!("{base}/calendar"))),
            (s.messages, TabTarget::Browser(format!("{base}/messages"))),
            (s.files, TabTarget::Browser(format!("{base}/files"))),
        ],
    );
    let body: Element<Message> = match data {
        Some(l) => {
            let first = l.sections.first().map(|x| x.gid.clone()).unwrap_or_else(|| list::NO_SECTION.into());
            column![toolbar(app, first), list::view(app, l, Kind::Project)].into()
        }
        None => loading(app),
    };
    column![page_header(app, icon.into(), name.to_string(), Some(tabs)), body].into()
}

// ---------- 수신함 ----------

fn story_phrase(app: &App, subtype: &str) -> String {
    let ko = app.lang == crate::i18n::Lang::Ko;
    let (k, e) = match subtype {
        "comment_added" => ("님이 댓글을 남겼습니다", "commented"),
        "assigned" => ("님이 작업을 배정했습니다", "assigned this task"),
        "section_changed" => ("님이 섹션을 이동했습니다", "moved this task"),
        "marked_complete" => ("님이 완료로 표시했습니다", "marked this complete"),
        "due_date_changed" => ("님이 마감일을 변경했습니다", "changed the due date"),
        "liked" | "story_liked" => ("님이 좋아요를 눌렀습니다", "liked this"),
        "added_to_project" => ("님이 프로젝트에 추가했습니다", "added this to a project"),
        "collaborator_added" | "follower_added" => ("님이 협업자로 추가했습니다", "added you as a collaborator"),
        "notes_changed" => ("님이 설명을 변경했습니다", "changed the description"),
        "name_changed" => ("님이 이름을 변경했습니다", "changed the name"),
        _ => ("님의 활동", "updated this"),
    };
    if ko { k.to_string() } else { e.to_string() }
}

pub fn inbox(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let tabs = row![
        column![
            t(s.activity, ty::BODY, pal.text, theme::medium()),
            container(space()).width(Length::Fill).height(Length::Fixed(2.0)).style(move |_| container::Style {
                background: Some(Background::Color(pal.text)),
                ..Default::default()
            }),
        ]
        .spacing(8)
        .width(Length::Shrink),
        button(t(s.archive, ty::BODY, pal.text_weak, theme::medium()))
            .on_press(Message::OpenUrl("https://app.asana.com/0/inbox/archive".into()))
            .padding(Padding { bottom: 10.0, ..Padding::ZERO })
            .style(row_style(Color::TRANSPARENT, None)),
    ]
    .spacing(16)
    .padding(Padding { top: 4.0, ..Padding::ZERO });
    let header = page_header(app, Icon::Bell.view(24.0, pal.icon).into(), s.inbox.into(), Some(tabs.into()));
    let body: Element<Message> = match &app.inbox {
        None => loading(app),
        Some(items) if items.is_empty() => container(t(s.inbox_empty, ty::LARGE, pal.text_weak, theme::regular())).center(Length::Fill).into(),
        Some(items) => {
            let mut col = column![].spacing(8).padding([16, 24]).max_width(860);
            for n in items {
                let who = n.created_by.as_ref();
                let obj = n.work_objects.first();
                let title = obj.map(|o| o.name.clone()).unwrap_or_default();
                let target = obj.filter(|o| o.resource_type == "task").map(|o| Message::OpenTask(o.gid.clone()));
                let who_name = who.map(|u| u.name.clone()).unwrap_or_default();
                let line = row![
                    match who {
                        Some(u) => app.avatar(&u.gid, &u.name, u.photo.as_deref(), 24.0),
                        None => app.empty_avatar(24.0),
                    },
                    t(format!("{who_name}{}{}", if app.lang == crate::i18n::Lang::Ko { "" } else { " " }, story_phrase(app, &n.story_resource_subtype)), ty::BODY, pal.text, theme::regular()),
                    space::horizontal(),
                    t(dates::relative_time(&n.created_at, app.lang), ty::SMALL, pal.text_weak, theme::regular()),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                let dot: Element<Message> = if n.is_read {
                    space().width(8).into()
                } else {
                    container(space()).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)).style(move |_| container::Style {
                        background: Some(Background::Color(pal.primary_bg)),
                        border: Border { radius: 4.0.into(), ..Border::default() },
                        ..Default::default()
                    }).into()
                };
                let card = column![
                    row![dot, Icon::CheckCircle.view(16.0, pal.icon), t(ellipsize(&title, 80), ty::BODY, pal.text, theme::semibold())]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    container(line).padding(Padding { left: 32.0, ..Padding::ZERO }),
                ]
                .spacing(8);
                let mut b = button(card).width(Length::Fill).padding([12, 16]).style(move |_, status| button::Style {
                    background: Some(Background::Color(if matches!(status, button::Status::Hovered) { pal.bg_hover } else { pal.card_bg })),
                    text_color: pal.text,
                    border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
                    shadow: Shadow::default(),
                    snap: true,
                });
                if let Some(m) = target {
                    b = b.on_press(m);
                }
                col = col.push(b);
            }
            scrollable(container(col).center_x(Length::Fill)).height(Length::Fill).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)).into()
        }
    };
    column![header, body].into()
}

// ---------- 홈 ----------

fn greeting(app: &App) -> String {
    use chrono::Timelike;
    let h = chrono::Local::now().hour();
    let s = app.s;
    let g = if h < 12 { s.morning } else if h < 18 { s.afternoon } else { s.evening };
    let name = app.me.as_ref().map(|m| m.name.split_whitespace().next().unwrap_or("").to_string()).unwrap_or_default();
    if app.lang == crate::i18n::Lang::Ko { format!("{g}, {name}님") } else { format!("{g}, {name}") }
}

fn home_card<'a>(app: &'a App, header: Element<'a, Message>, body: Element<'a, Message>) -> Element<'a, Message> {
    let pal = app.pal;
    container(column![header, body].spacing(12))
        .padding(20)
        .width(Length::Fill)
        .height(Length::Fixed(420.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border_strong },
            ..Default::default()
        })
        .into()
}

fn mini_task<'a>(app: &'a App, task: &'a TaskRow) -> Element<'a, Message> {
    let pal = app.pal;
    let mut r = row![
        Icon::CheckCircle.view(16.0, pal.icon),
        t(ellipsize(&task.name, 48), ty::BODY, pal.text, theme::regular()),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(p) = task.projects.first() {
        r = r.push(widgets::project_chip(pal, &p.name, p.color.as_deref()));
    }
    r = r.push(list::due_text(app, task.due_on.as_deref()));
    column![
        button(r.height(Length::Fixed(36.0)))
            .on_press(Message::OpenTask(task.gid.clone()))
            .width(Length::Fill)
            .padding([0, 4])
            .style(row_style(pal.bg_hover, None)),
        widgets::divider(pal.border),
    ]
    .into()
}

pub fn home(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let head = column![
        t(dates::home_date(app.lang, s), ty::BODY, pal.text, theme::medium()),
        t(greeting(app), (32.0, 40.0), pal.text, theme::regular()),
    ]
    .spacing(4)
    .align_x(Alignment::Center);

    let me_head = row![
        match app.me.as_ref() {
            Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 40.0),
            None => app.empty_avatar(40.0),
        },
        column![
            button(row![t(s.my_tasks, ty::H5, pal.text, theme::semibold()), Icon::Lock.view(14.0, pal.icon)].spacing(6).align_y(Alignment::Center))
                .on_press(Message::Navigate(Page::MyTasks))
                .padding(0)
                .style(row_style(Color::TRANSPARENT, None)),
            row![
                t(s.upcoming, ty::BODY, pal.text, theme::medium()),
                t(s.overdue, ty::BODY, pal.text_weak, theme::regular()),
                t(s.completed_tab, ty::BODY, pal.text_weak, theme::regular()),
            ]
            .spacing(16),
        ]
        .spacing(4),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let today = dates::today();
    let tasks_body: Element<Message> = match &app.my_tasks {
        None => loading(app),
        Some(l) => {
            let mut upcoming: Vec<&TaskRow> = l
                .tasks
                .iter()
                .filter(|t| !t.completed)
                .filter(|t| t.due_on.as_deref().and_then(dates::parse).is_none_or(|d| d >= today))
                .collect();
            upcoming.sort_by_key(|t| t.due_on.clone().unwrap_or_else(|| "9999".into()));
            let mut col = column![];
            for task in upcoming.into_iter().take(30) {
                col = col.push(mini_task(app, task));
            }
            scrollable(col).height(Length::Fill).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)).into()
        }
    };

    let proj_head = row![t(s.projects, ty::H5, pal.text, theme::semibold()), space::horizontal(), t(s.recents, ty::BODY, pal.text_weak, theme::regular())]
        .align_y(Alignment::Center);
    let mut grid = column![].spacing(8);
    let mut seen = std::collections::HashSet::new();
    for p in app.sidebar.favorites.iter().chain(app.sidebar.projects.iter()) {
        if !seen.insert(p.gid.clone()) || seen.len() > 8 {
            continue;
        }
        let tile = container(Icon::List.view(24.0, Color::from_rgb8(0x05, 0x05, 0x05)))
            .center(Length::Fixed(48.0))
            .style({
                let c = theme::project_swatch(p.color.as_deref());
                move |_| container::Style {
                    background: Some(Background::Color(c)),
                    border: Border { radius: 12.0.into(), ..Border::default() },
                    ..Default::default()
                }
            });
        grid = grid.push(
            button(row![tile, t(ellipsize(&p.name, 40), ty::BODY, pal.text, theme::medium())].spacing(12).align_y(Alignment::Center))
                .on_press(Message::Navigate(Page::Project { gid: p.gid.clone(), name: p.name.clone() }))
                .width(Length::Fill)
                .padding(6)
                .style(widgets::ghost_style(pal, 8.0, pal.text)),
        );
    }

    let cards = row![
        home_card(app, me_head.into(), tasks_body),
        home_card(app, proj_head.into(), scrollable(grid).height(Length::Fill).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)).into()),
    ]
    .spacing(16);

    scrollable(
        container(column![head, cards].spacing(32).max_width(1100).padding([32, 24]))
            .center_x(Length::Fill),
    )
    .height(Length::Fill)
    .direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal))
    .into()
}

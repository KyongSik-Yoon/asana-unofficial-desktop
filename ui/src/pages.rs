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
    let mut r = row![].spacing(4).align_y(Alignment::Center);
    for (label, target) in tabs {
        let (active, msg) = match target {
            TabTarget::Mode(m) => (m == current, Message::SetMode(m)),
            TabTarget::Browser(url) => (false, Message::OpenUrl(url)),
        };
        // 웹 실측: 알약 r6, padding 4/8, 높이 28, 14px/500. 선택 = selected-background + selected-text
        r = r.push(
            button(t(label, (14.0, 20.0), if active { pal.selected_text } else { pal.text_weak }, theme::medium()))
                .on_press(msg)
                .height(Length::Fixed(28.0))
                .padding([4, 8])
                .style(move |_, status| button::Style {
                    background: if active {
                        Some(Background::Color(pal.selected_bg))
                    } else if matches!(status, button::Status::Hovered) {
                        Some(Background::Color(pal.bg_hover))
                    } else {
                        None
                    },
                    text_color: pal.text,
                    border: Border { radius: 6.0.into(), ..Border::default() },
                    shadow: Shadow::default(),
                    snap: true,
                }),
        );
    }
    r = r.push(container(Icon::Plus.view(16.0, pal.icon)).center(Length::Fixed(28.0)));
    r.into()
}

fn small_button<'a>(app: &'a App, icon: Icon, label: &'a str, msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    button(row![icon.view(12.0, pal.text), t(label, ty::SMALL, pal.text, theme::medium())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
        .on_press(msg)
        .height(Length::Fixed(28.0))
        .padding([0, 8])
        .style(widgets::secondary_style(pal))
        .into()
}

/// 웹 실측: 위 여백 12, 제목 행 28(아바타 28 + 20px/500), 간격 8, 탭 행 28, 아래 6, 구분선
fn page_header<'a>(app: &'a App, icon: Element<'a, Message>, title: String, tabs: Option<Element<'a, Message>>, link: Option<String>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut title_row = row![icon, t(title, ty::H5, pal.text, theme::medium()), Icon::ChevronDown.view(16.0, pal.icon)]
        .spacing(12)
        .align_y(Alignment::Center)
        .height(Length::Fixed(28.0));
    if let Some(url) = link {
        title_row = title_row.push(space::horizontal());
        title_row = title_row.push(small_button(app, Icon::Share, app.s.share, Message::OpenUrl(url.clone())));
        title_row = title_row.push(space().width(16));
        title_row = title_row.push(small_button(app, Icon::Customize, app.s.customize, Message::OpenUrl(url)));
    }
    let mut col = column![title_row].spacing(8).padding(Padding { top: 12.0, left: 24.0, right: 24.0, bottom: 6.0 });
    if let Some(tabs) = tabs {
        col = col.push(tabs);
    }
    column![col, widgets::divider(pal.border)].into()
}

fn toolbar<'a>(app: &'a App) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    // 웹: 파란 분할 버튼(왼쪽 "+ Add task", 오른쪽 ▾), 높이 28, r6, 12px
    let add = row![
        button(row![Icon::Plus.view(12.0, Color::WHITE), t(s.add_task, ty::SMALL, Color::WHITE, theme::medium())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
            .on_press(Message::Create)
            .height(Length::Fixed(28.0))
            .padding([0, 8])
            .style(move |th, st| {
                let mut b = widgets::primary_style(pal)(th, st);
                b.border.radius = iced::border::Radius { top_left: 6.0, bottom_left: 6.0, top_right: 0.0, bottom_right: 0.0 };
                b
            }),
        container(space()).width(Length::Fixed(1.0)).height(Length::Fixed(28.0)).style(move |_| container::Style {
            background: Some(Background::Color(pal.primary_bg_hover)),
            ..Default::default()
        }),
        button(container(Icon::ChevronDown.view(12.0, Color::WHITE)).center(Length::Fill))
            .on_press(Message::Create)
            .width(Length::Fixed(22.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(move |th, st| {
                let mut b = widgets::primary_style(pal)(th, st);
                b.border.radius = iced::border::Radius { top_left: 0.0, bottom_left: 0.0, top_right: 6.0, bottom_right: 6.0 };
                b
            }),
    ];
    let tool = |icon: Icon, label: &'a str| -> Element<'a, Message> {
        button(row![icon.view(12.0, pal.text_weak), t(label, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
            .on_press(Message::Noop)
            .height(Length::Fixed(28.0))
            .padding([0, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
            .into()
    };
    row![
        add,
        space::horizontal(),
        tool(Icon::Filter, s.filter),
        tool(Icon::Sort, s.sort),
        tool(Icon::Group, s.group),
        container(widgets::vline(pal.border_strong, 16.0)).padding([0, 4]),
        tool(Icon::Options, s.options),
        widgets::icon_button(pal, Icon::Search, 14.0, 28.0, Message::Find),
    ]
    .spacing(4)
    .padding(Padding { top: 14.0, bottom: 14.0, left: 24.0, right: 24.0 })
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
        Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0),
        None => app.empty_avatar(28.0),
    };
    // 웹 경로 /0/<목록 gid>/<뷰> 형식은 맥 앱 번들의 /0/<gid>/list 에서 유추했다(뷰별 경로는 검수 전).
    let base = match app.my_tasks.as_ref().filter(|l| !l.gid.is_empty()) {
        Some(l) => format!("https://app.asana.com/0/{}", l.gid),
        None => "https://app.asana.com/0/home".into(),
    };
    let tabs = view_tabs(
        app,
        vec![
            (s.list, TabTarget::Mode(ListMode::List)),
            (s.board, TabTarget::Mode(ListMode::Board)),
            (s.calendar, TabTarget::Browser(format!("{base}/calendar"))),
            (s.dashboard, TabTarget::Browser(format!("{base}/dashboard"))),
            (s.knowledge, TabTarget::Browser(format!("{base}/knowledge"))),
        ],
    );
    let body: Element<Message> = match &app.my_tasks {
        Some(l) => column![toolbar(app), list::view(app, l, Kind::MyTasks)].into(),
        None => loading(app),
    };
    column![page_header(app, icon, s.my_tasks.into(), Some(tabs), Some(base.clone())), body].into()
}

// ---------- 프로젝트 ----------

pub fn project<'a>(app: &'a App, gid: &'a str, name: &'a str) -> Element<'a, Message> {
    let s = app.s;
    let data = app.projects.get(gid);
    let color = data.and_then(|d| d.color.as_deref());
    let base = format!("https://app.asana.com/0/{gid}");
    let icon_name = data.and_then(|d| d.icon.as_deref());
    let icon = crate::shell::project_icon(color, icon_name, 28.0, 16.0, 6.0);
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
        Some(l) => column![toolbar(app), list::view(app, l, Kind::Project)].into(),
        None => loading(app),
    };
    column![page_header(app, icon.into(), name.to_string(), Some(tabs), Some(base.clone())), body].into()
}

// ---------- 수신함 (웹 실측: 가운데 800px 열, 날짜 묶음, 항목 사이 전체 폭 구분선) ----------

pub fn inbox(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let tabs = {
        let pill = |label: &'static str, active: bool, msg: Message| -> Element<Message> {
            button(t(label, (14.0, 20.0), if active { pal.selected_text } else { pal.text_weak }, theme::medium()))
                .on_press(msg)
                .height(Length::Fixed(28.0))
                .padding([4, 8])
                .style(move |_, st| button::Style {
                    background: if active { Some(Background::Color(pal.selected_bg)) } else if matches!(st, button::Status::Hovered) { Some(Background::Color(pal.bg_hover)) } else { None },
                    text_color: pal.text,
                    border: Border { radius: 6.0.into(), ..Border::default() },
                    shadow: Shadow::default(),
                    snap: true,
                })
                .into()
        };
        row![
            pill(s.activity, true, Message::Noop),
            pill(s.bookmarks, false, Message::OpenUrl("https://app.asana.com/0/inbox/bookmarks".into())),
            pill(s.archive, false, Message::OpenUrl("https://app.asana.com/0/inbox/archive".into())),
            pill(s.mentioned, false, Message::OpenUrl("https://app.asana.com/0/inbox/mentions".into())),
            container(Icon::Plus.view(16.0, pal.icon)).center(Length::Fixed(28.0)),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
    };
    let title_row = row![
        t(s.inbox, ty::H5, pal.text, theme::medium()),
        space::horizontal(),
        button(t(s.manage_notifications, ty::SMALL, pal.text, theme::medium()))
            .on_press(Message::OpenUrl("https://app.asana.com/0/inbox/settings".into()))
            .height(Length::Fixed(28.0))
            .padding([5, 8])
            .style(widgets::secondary_style(pal)),
    ]
    .align_y(Alignment::Center)
    .height(Length::Fixed(28.0));
    let header = column![
        column![title_row, tabs].spacing(8).padding(Padding { top: 12.0, left: 24.0, right: 24.0, bottom: 6.0 }),
        widgets::divider(pal.border),
    ];
    let tool = |icon: Icon, label: String| -> Element<'_, Message> {
        button(row![icon.view(12.0, pal.text_weak), t(label, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
            .on_press(Message::Noop)
            .height(Length::Fixed(28.0))
            .padding([0, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
            .into()
    };
    let ko = app.lang == crate::i18n::Lang::Ko;
    let toolbar = column![
        row![
            tool(Icon::Filter, s.filter.into()),
            tool(Icon::Sort, if ko { "정렬: 최신순".into() } else { "Sort: Newest".into() }),
            tool(Icon::List, if ko { "밀도: 자세히".into() } else { "Density: Detailed".into() }),
            space::horizontal(),
            widgets::icon_button(pal, Icon::More, 16.0, 28.0, Message::Noop),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .padding(Padding { top: 14.0, bottom: 14.0, left: 24.0, right: 24.0 }),
        widgets::divider(pal.border),
    ];
    let body: Element<Message> = match &app.inbox {
        None => loading(app),
        Some(items) if items.is_empty() => container(t(s.inbox_empty, ty::LARGE, pal.text_weak, theme::regular())).center(Length::Fill).into(),
        Some(items) => {
            let mut col = column![];
            let mut last_group = String::new();
            for n in items {
                let group = dates::day_group(&n.created_at, app.lang);
                if group != last_group {
                    col = col.push(
                        container(container(t(group.clone(), (14.0, 20.0), pal.text, theme::medium())).width(Length::Fixed(800.0)))
                            .center_x(Length::Fill)
                            .padding([8, 0]),
                    );
                    col = col.push(widgets::divider(pal.border));
                    last_group = group;
                }
                col = col.push(inbox_item(app, n));
                col = col.push(widgets::divider(pal.border));
            }
            scrollable(col.padding(Padding { bottom: 80.0, ..Padding::ZERO }))
                .height(Length::Fill)
                .direction(crate::shell::thin_scrollbar())
                .style(crate::shell::scroll_style(app.pal))
                .into()
        }
    };
    column![header, toolbar, body].into()
}

fn inbox_item<'a>(app: &'a App, n: &'a crate::ipc::Notification) -> Element<'a, Message> {
    let pal = app.pal;
    let who = n.created_by.as_ref();
    let who_name = who.map(|u| u.name.as_str()).unwrap_or("");
    let obj = n.work_objects.first();
    let title = obj.map(|o| o.name.as_str()).unwrap_or("");
    let when = dates::relative_time(&n.created_at, app.lang);
    let avatar = match who {
        Some(u) => app.avatar(&u.gid, &u.name, u.photo.as_deref(), 28.0),
        None => app.empty_avatar(28.0),
    };
    // 시스템 활동은 "이름 동작…" 한 줄, 댓글은 "이름 · 시각" 다음 줄에 본문
    let activity: Element<Message> = if n.story_resource_subtype == "comment_added" {
        column![
            row![t(who_name, (14.0, 20.0), pal.text, theme::semibold()), t(format!(" · {when}"), ty::SMALL, pal.text_weak, theme::regular())].align_y(Alignment::Center),
            t(ellipsize(n.story_text.trim(), 220), (14.0, 22.0), pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
        ]
        .spacing(4)
        .into()
    } else {
        let rest = n.story_text.strip_prefix(who_name).unwrap_or(&n.story_text).trim().to_string();
        row![
            t(who_name, (14.0, 20.0), pal.text, theme::semibold()),
            t(format!(" {rest}"), (14.0, 20.0), pal.text, theme::regular()),
            t(format!(" · {when}"), ty::SMALL, pal.text_weak, theme::regular()),
        ]
        .align_y(Alignment::Center)
        .into()
    };
    let mut head = row![
        Icon::CheckCircle.view(16.0, pal.icon),
        t(ellipsize(title, 80), (16.0, 24.0), pal.text, theme::regular()),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if !n.is_read {
        head = head.push(container(space()).width(Length::Fixed(12.0)).height(Length::Fixed(12.0)).style(move |_| container::Style {
            background: Some(Background::Color(pal.primary_bg_hover)),
            border: Border { radius: 6.0.into(), ..Border::default() },
            ..Default::default()
        }));
    }
    let content = column![head, row![avatar, activity].spacing(12).align_y(Alignment::Start)].spacing(16).width(Length::Fixed(800.0));
    let target = obj.filter(|o| o.resource_type == "task").map(|o| Message::OpenTask(o.gid.clone()));
    let mut b = button(container(content).center_x(Length::Fill).padding([20, 0]))
        .width(Length::Fill)
        .padding(0)
        .style(row_style(pal.bg_hover, None));
    if let Some(m) = target {
        b = b.on_press(m);
    }
    b.into()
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

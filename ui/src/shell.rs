//! 창 골격: 데스크톱 탭 바(40px) → 탑바 → [사이드바 | 본문 카드].

use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, ghost_style, t};
use crate::{App, Conn, Message, Page};
use iced::widget::{button, column, container, mouse_area, row, scrollable, space, stack, text_input};
#[allow(unused_imports)]
use iced::widget::text;
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};

pub const TAB_BAR_H: f32 = 40.0; // HorizontalDesktopTabList-newTabButton height
pub const TOPBAR_H: f32 = 48.0;
pub const RAIL_W: f32 = 64.0;
pub const PANEL_W: f32 = 180.0;
pub const PANE_W: f32 = 700.0;
pub const SEARCH_ID: &str = "topbar-search";

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let body: Element<Message> = match &app.conn {
        Conn::Connecting => center_note(app, app.s.connecting, None),
        Conn::Failed(e) => center_note(app, e, Some(Message::Retry)),
        Conn::Ready => {
            let mut main = row![rail(app)];
            if app.sidebar_open {
                main = main.push(sidebar(app));
            }
            main = main.push(widgets::vline(pal.nav_border_strong, 10_000.0));
            main.push(card(app)).height(Length::Fill).into()
        }
    };
    let root = column![tab_bar(app), topbar(app), body];
    let base = container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style { background: Some(Background::Color(pal.nav_bg)), ..Default::default() });

    let mut layers: Vec<Element<Message>> = vec![base.into()];
    if let Some(msg) = app.toast.as_deref().or(app.error.as_deref()) {
        layers.push(toast(app, msg, app.error.is_some() && app.toast.is_none()));
    }
    stack(layers).into()
}

fn center_note<'a>(app: &'a App, msg: &'a str, retry: Option<Message>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut col = column![t(msg, ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word)]
        .spacing(12)
        .align_x(Alignment::Center)
        .max_width(560);
    if let Some(m) = retry {
        col = col.push(
            button(t(app.s.retry, ty::BODY, pal.text, theme::medium()))
                .on_press(m)
                .padding([4, 12])
                .style(widgets::secondary_style(pal)),
        );
    }
    container(col).center(Length::Fill).into()
}

fn toast<'a>(app: &'a App, msg: &'a str, is_error: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let bg = if pal.dark { Color::from_rgb8(0xf3, 0xf3, 0xf3) } else { Color::from_rgb8(0x1e, 0x1e, 0x1e) };
    let fg = if pal.dark { Color::from_rgb8(0x1e, 0x1e, 0x1e) } else { Color::WHITE };
    let close = if is_error { Message::Refresh } else { Message::DismissToast };
    let bubble = container(
        row![
            t(ellipsize(msg, 120), ty::BODY, fg, theme::regular()),
            button(Icon::Close.view(14.0, fg)).on_press(close).padding(2).style(ghost_style(pal, 4.0, fg)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([10, 16])
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border { radius: 8.0.into(), ..Border::default() },
        shadow: Shadow { color: Color::from_rgba8(0, 0, 0, 0.2), offset: Vector::new(0.0, 4.0), blur_radius: 16.0 },
        ..Default::default()
    });
    container(bubble)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Start)
        .align_y(Alignment::End)
        .padding(Padding { left: 24.0, bottom: 24.0, ..Padding::ZERO })
        .into()
}

// ---------- 데스크톱 탭 바 ----------

fn page_icon(page: &Page) -> Icon {
    match page {
        Page::Home => Icon::Home,
        Page::MyTasks => Icon::CheckCircle,
        Page::Inbox => Icon::Bell,
        Page::Project { .. } => Icon::List,
    }
}

pub fn page_title(app: &App, page: &Page) -> String {
    match page {
        Page::Home => app.s.home.into(),
        Page::MyTasks => app.s.my_tasks.into(),
        Page::Inbox => app.s.inbox.into(),
        Page::Project { name, .. } => name.clone(),
    }
}

fn tab_bar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let mut tabs = row![];
    for (i, tab) in app.tabs.iter().enumerate() {
        let active = i == app.active;
        // DesktopTabPresentation: 비활성 opacity .5, 활성 배경 = 탑바 배경
        let fg = if active { pal.nav_text } else { pal.nav_text.scale_alpha(0.5) };
        let title = page_title(app, &tab.page);
        let mut inner = row![
            page_icon(&tab.page).view(16.0, fg),
            space().width(4),
            t(ellipsize(&title, 22), ty::SMALL, fg, theme::regular()),
            space::horizontal(),
        ]
        .align_y(Alignment::Center)
        .height(Length::Fill);
        if app.tabs.len() > 1 {
            inner = inner.push(
                button(Icon::Close.view(12.0, pal.nav_icon))
                    .on_press(Message::CloseTab(i))
                    .padding(2)
                    .style(ghost_style(pal, 4.0, pal.nav_icon)),
            );
        }
        let sep = if active || (i > 0 && i - 1 == app.active) { pal.nav_tabs_bg } else { pal.nav_border_strong };
        tabs = tabs.push(widgets::vline(sep, TAB_BAR_H));
        tabs = tabs.push(
            button(inner)
                .on_press(Message::SelectTab(i))
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(TAB_BAR_H))
                .padding([0, 12])
                .style(move |_, status| iced::widget::button::Style {
                    background: if active {
                        Some(Background::Color(pal.nav_topbar_bg))
                    } else if matches!(status, iced::widget::button::Status::Hovered) {
                        Some(Background::Color(pal.nav_hover))
                    } else {
                        None
                    },
                    text_color: fg,
                    border: Border::default(),
                    shadow: Shadow::default(),
                    snap: true,
                }),
        );
    }
    let last_active = app.active + 1 == app.tabs.len();
    tabs = tabs.push(widgets::vline(if last_active { pal.nav_tabs_bg } else { pal.nav_border_strong }, TAB_BAR_H));
    tabs = tabs.push(
        button(container(Icon::Plus.view(14.0, pal.nav_icon)).center(Length::Fill))
            .on_press(Message::NewTab)
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(TAB_BAR_H))
            .padding(0)
            .style(ghost_style(pal, 0.0, pal.nav_icon)),
    );
    let drag = mouse_area(container(space()).width(Length::Fill).height(Length::Fixed(TAB_BAR_H)))
        .on_press(Message::DragWindow);
    container(row![tabs, drag].align_y(Alignment::Center))
        .width(Length::Fill)
        .height(Length::Fixed(TAB_BAR_H))
        .style(move |_| container::Style { background: Some(Background::Color(pal.nav_tabs_bg)), ..Default::default() })
        .into()
}

// ---------- 탑바 (웹 실측: 높이 48, 햄버거 28×28@x18, Create 87×32 r16, 검색 540×32 r16 가운데) ----------

fn topbar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let create = button(
        row![
            container(Icon::Plus.view(12.0, pal.creation_icon))
                .center(Length::Fixed(20.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.creation)),
                    border: Border { radius: 10.0.into(), ..Border::default() },
                    ..Default::default()
                }),
            t(s.create, (14.0, 22.0), pal.nav_text, theme::regular()),
        ]
        .spacing(6)
        .height(Length::Fill)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Create)
    .height(Length::Fixed(32.0))
    .padding(Padding { top: 0.0, bottom: 0.0, left: 6.0, right: 12.0 })
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(match status {
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => pal.btn2_hover,
            _ => pal.omni_bg,
        })),
        text_color: pal.nav_text,
        border: Border { radius: 16.0.into(), width: 1.0, color: pal.nav_border_strong },
        shadow: Shadow::default(),
        snap: true,
    });

    let ws_name = app.me.as_ref().map(|m| m.workspace.name.clone()).unwrap_or_default();
    let placeholder = s.search_in.replace("{}", &ws_name);
    let search = container(
        row![
            Icon::Search.view(16.0, pal.nav_icon),
            text_input(&placeholder, &app.search)
                .id(SEARCH_ID)
                .on_input(Message::SearchEdited)
                .size(14)
                .padding(0)
                .font(theme::regular())
                .style(move |_, _| text_input::Style {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border::default(),
                    icon: pal.nav_icon,
                    placeholder: pal.nav_text_weak,
                    value: pal.nav_text,
                    selection: pal.selected_bg,
                }),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([0, 12])
    .width(Length::Fixed(540.0))
    .height(Length::Fixed(32.0))
    .center_y(Length::Fixed(32.0))
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.nav_search_bg)),
        border: Border { radius: 16.0.into(), width: 1.0, color: pal.nav_border_strong },
        ..Default::default()
    });

    let hamburger = button(container(Icon::Menu.view(16.0, pal.text_weak)).center(Length::Fill))
        .on_press(Message::ToggleSidebar)
        .padding(0)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .style(ghost_style(pal, 6.0, pal.text_weak));

    let left = row![hamburger, space().width(18), create]
        .align_y(Alignment::Center)
        .padding(Padding { left: 18.0, ..Padding::ZERO })
        .height(Length::Fixed(TOPBAR_H));
    let layers = stack![
        container(left).width(Length::Fill).height(Length::Fixed(TOPBAR_H)),
        container(search).center_x(Length::Fill).center_y(Length::Fixed(TOPBAR_H)),
    ];
    container(layers)
        .width(Length::Fill)
        .height(Length::Fixed(TOPBAR_H))
        .style(move |_| container::Style { background: Some(Background::Color(pal.nav_topbar_bg)), ..Default::default() })
        .into()
}

// ---------- 모드 레일 (폭 64, 버튼 64×60, 아이콘 상자 32 r8, 라벨 10/12) ----------

fn rail(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let mode = |i: usize, icon: Icon, active: bool, msg: Message| -> Element<Message> {
        let fg = if active { pal.nav_text } else { pal.nav_icon };
        let boxed = container(icon.view(16.0, fg)).center(Length::Fixed(32.0)).style(move |_| container::Style {
            background: active.then_some(Background::Color(pal.nav_active)),
            border: Border { radius: 8.0.into(), ..Border::default() },
            ..Default::default()
        });
        button(
            column![boxed, t(s.modes[i], (10.0, 12.0), fg, theme::regular())]
                .spacing(4)
                .align_x(Alignment::Center)
                .width(Length::Fill),
        )
        .on_press(msg)
        .width(Length::Fixed(RAIL_W))
        .height(Length::Fixed(60.0))
        .padding(Padding { top: 4.0, ..Padding::ZERO })
        .style(move |_, _| iced::widget::button::Style { text_color: fg, ..Default::default() })
        .into()
    };
    let circle = |icon: Icon, msg: Message| -> Element<Message> {
        button(container(icon.view(12.0, pal.nav_icon)).center(Length::Fill))
            .on_press(msg)
            .padding(0)
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .style(move |_, status| iced::widget::button::Style {
                background: Some(Background::Color(if matches!(status, iced::widget::button::Status::Hovered) { pal.btn2_hover } else { pal.omni_bg })),
                text_color: pal.nav_icon,
                border: Border { radius: 14.0.into(), width: 1.0, color: pal.nav_border_strong },
                shadow: Shadow::default(),
                snap: true,
            })
            .into()
    };
    let web = |path: &str| Message::OpenUrl(format!("https://app.asana.com/{path}"));
    let avatar = match app.me.as_ref() {
        Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0),
        None => app.empty_avatar(28.0),
    };
    column![
        mode(0, Icon::ModeWork, true, Message::Navigate(Page::Home)),
        mode(1, Icon::ModeAgents, false, web("0/ai")),
        mode(2, Icon::ModeStrategy, false, web("0/goals")),
        mode(3, Icon::ModeKnowledge, false, web("0/knowledge")),
        mode(4, Icon::ModePeople, false, web("0/people")),
        mode(5, Icon::More, false, web("")),
        space::vertical(),
        circle(Icon::UserPlus, web("0/invite")),
        space().height(16),
        circle(Icon::Question, Message::OpenUrl("https://help.asana.com".into())),
        space().height(16),
        avatar,
        space().height(19),
    ]
    .align_x(Alignment::Center)
    .width(Length::Fixed(RAIL_W))
    .height(Length::Fill)
    .into()
}

// ---------- 사이드바 패널 (폭 179, 항목 171×32 r8, 아이콘@+8, 글자@+32 14/22) ----------

fn nav_item<'a>(app: &'a App, icon: Element<'a, Message>, label: String, active: bool, msg: Message, badge: Option<usize>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut r = row![
        container(icon).width(Length::Fixed(24.0)),
        t(ellipsize(&label, 19), (14.0, 22.0), pal.nav_text, theme::regular()),
        space::horizontal(),
    ]
    .align_y(Alignment::Center);
    if let Some(n) = badge.filter(|n| *n > 0) {
        r = r.push(t(n.to_string(), ty::SMALL, pal.nav_text_weak, theme::regular()));
    }
    button(r.height(Length::Fill))
        .on_press(msg)
        .width(Length::Fill)
        .height(Length::Fixed(32.0))
        .padding(Padding { left: 8.0, right: 8.0, ..Padding::ZERO })
        .style(move |_, status| iced::widget::button::Style {
            background: if active {
                Some(Background::Color(pal.nav_active))
            } else if matches!(status, iced::widget::button::Status::Hovered) {
                Some(Background::Color(pal.nav_hover))
            } else {
                None
            },
            text_color: pal.nav_text,
            border: Border { radius: 8.0.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

fn group_header<'a>(app: &'a App, key: &'static str, label: &'a str, plus: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let collapsed = app.collapsed.contains(key);
    let mut r = row![
        container((if collapsed { Icon::TriangleRight } else { Icon::Triangle }).view(16.0, pal.nav_icon)).width(Length::Fixed(24.0)),
        t(label, (12.0, 18.0), pal.nav_text_weak, theme::medium()),
        space::horizontal(),
    ]
    .align_y(Alignment::Center);
    if plus {
        r = r.push(container(Icon::Plus.view(12.0, pal.nav_icon)).center(Length::Fixed(20.0)));
    }
    button(r.height(Length::Fill))
        .on_press(Message::ToggleSection(key.to_string()))
        .width(Length::Fill)
        .height(Length::Fixed(28.0))
        .padding(Padding { left: 8.0, right: 8.0, ..Padding::ZERO })
        .style(ghost_style(pal, 6.0, pal.nav_text_weak))
        .into()
}

fn separator<'a>(app: &'a App) -> Element<'a, Message> {
    container(widgets::divider(app.pal.nav_border)).padding([8, 4]).into()
}

pub fn project_icon<'a>(color: Option<&str>, icon: Option<&str>, size: f32, glyph: f32, radius: f32) -> Element<'a, Message> {
    let bg = theme::project_swatch(color);
    container(Icon::project(icon).view(glyph, Color::from_rgb8(0x05, 0x05, 0x05)))
        .center(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border { radius: radius.into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let page = &app.tab().page;
    let icon = |i: Icon| -> Element<Message> { i.view(16.0, pal.nav_icon).into() };

    let mut col = column![
        container(t(s.work, (12.0, 18.0), pal.nav_text_weak, theme::medium()))
            .height(Length::Fixed(30.0))
            .padding(Padding { top: 4.0, left: 8.0, ..Padding::ZERO }),
        nav_item(app, icon(Icon::Home), s.home.into(), *page == Page::Home, Message::Navigate(Page::Home), None),
        nav_item(app, icon(Icon::Bell), s.inbox.into(), *page == Page::Inbox, Message::Navigate(Page::Inbox), None),
        separator(app),
        nav_item(app, icon(Icon::CheckCircle), s.my_tasks.into(), *page == Page::MyTasks, Message::Navigate(Page::MyTasks), None),
        nav_item(app, icon(Icon::Clipboard), s.projects.into(), false, Message::OpenUrl("https://app.asana.com/0/projects".into()), None),
        nav_item(app, icon(Icon::Folder), s.portfolios.into(), false, Message::OpenUrl("https://app.asana.com/0/portfolios".into()), None),
        space().height(12),
        group_header(app, "nav:starred", s.starred, false),
    ];
    let project_entry = |p: &crate::ipc::ProjectRef| {
        let active = matches!(page, Page::Project { gid, .. } if *gid == p.gid);
        nav_item(
            app,
            container(project_icon(p.color.as_deref(), p.icon.as_deref(), 20.0, 12.0, 6.0)).padding(Padding { left: -2.0, ..Padding::ZERO }).into(),
            p.name.clone(),
            active,
            Message::Navigate(Page::Project { gid: p.gid.clone(), name: p.name.clone() }),
            None,
        )
    };
    if !app.collapsed.contains("nav:starred") {
        for p in &app.sidebar.favorites {
            col = col.push(project_entry(p));
        }
    }
    col = col.push(space().height(12));
    col = col.push(group_header(app, "nav:work", s.work, true));
    if !app.collapsed.contains("nav:work") {
        for p in &app.sidebar.projects {
            col = col.push(project_entry(p));
        }
    }

    container(
        scrollable(col.padding(Padding { top: 4.0, left: 4.0, right: 4.0, bottom: 16.0 }))
            .height(Length::Fill)
            .direction(thin_scrollbar())
            .style(scroll_style(app.pal)),
    )
    .width(Length::Fixed(PANEL_W))
    .height(Length::Fill)
    .into()
}

// ---------- 본문 (흰 배경, 패널과는 1px nav-border-strong 경계) ----------

fn card(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let page: Element<Message> = match &app.tab().page {
        Page::Home => crate::pages::home(app),
        Page::MyTasks => crate::pages::my_tasks(app),
        Page::Inbox => crate::pages::inbox(app),
        Page::Project { gid, name } => crate::pages::project(app, gid, name),
    };
    // 웹: 태스크 패널은 목록 위 오른쪽 오버레이(폭 ~700, 왼쪽 1px border)이고 목록은 남은 폭으로 줄어든다
    let content: Element<Message> = match &app.tab().pane {
        Some(gid) => row![
            container(page).width(Length::Fill),
            widgets::vline(pal.border, 10_000.0),
            container(crate::pane::view(app, gid)).width(Length::Fixed(PANE_W)),
        ]
        .into(),
        None => page,
    };
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style { background: Some(Background::Color(pal.nav_body_bg)), ..Default::default() })
        .into()
}

/// 맥 오버레이 스크롤바처럼: 레일은 투명, 스크롤러는 hover·드래그 중에만 보인다.
pub fn scroll_style(pal: crate::theme::Palette) -> impl Fn(&iced::Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut st = scrollable::default(theme, status);
        let show = matches!(status, scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. });
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(if show { pal.border_hover } else { Color::TRANSPARENT }),
                border: Border { radius: 3.0.into(), ..Border::default() },
            },
        };
        st.vertical_rail = rail;
        st.horizontal_rail = rail;
        st
    }
}

pub fn thin_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(6).margin(1))
}

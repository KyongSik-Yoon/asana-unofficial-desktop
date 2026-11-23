//! 창 골격: 데스크톱 탭 바(40px) → 탑바 → [사이드바 | 본문 카드].

use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, ghost_style, swatch, t};
use crate::{App, Conn, Message, Page};
use iced::widget::{button, column, container, mouse_area, row, scrollable, space, stack, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};

pub const TAB_BAR_H: f32 = 40.0; // HorizontalDesktopTabList-newTabButton height
pub const TOPBAR_H: f32 = 48.0;
pub const SIDEBAR_W: f32 = 240.0;
pub const SEARCH_ID: &str = "topbar-search";

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let body: Element<Message> = match &app.conn {
        Conn::Connecting => center_note(app, app.s.connecting, None),
        Conn::Failed(e) => center_note(app, e, Some(Message::Retry)),
        Conn::Ready => {
            let mut main = row![];
            if app.sidebar_open {
                main = main.push(sidebar(app));
            }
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

// ---------- 탑바 ----------

fn topbar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let create = button(
        row![
            container(Icon::Plus.view(12.0, pal.creation_icon))
                .center(Length::Fixed(18.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.creation)),
                    border: Border { radius: 9.0.into(), ..Border::default() },
                    ..Default::default()
                }),
            t(s.create, ty::BODY, pal.nav_text, theme::medium()),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Create)
    .padding(Padding { top: 4.0, bottom: 4.0, left: 6.0, right: 12.0 })
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(match status {
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => pal.omni_hover,
            _ => pal.omni_bg,
        })),
        text_color: pal.nav_text,
        border: Border { radius: 16.0.into(), width: 1.0, color: pal.nav_border },
        shadow: Shadow::default(),
        snap: true,
    });

    let search = container(
        row![
            Icon::Search.view(16.0, pal.nav_icon),
            text_input(s.search, &app.search)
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
    .height(Length::Fixed(32.0))
    .center_y(Length::Fixed(32.0))
    .max_width(640)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.nav_search_bg)),
        border: Border { radius: 16.0.into(), width: 1.0, color: pal.nav_border },
        ..Default::default()
    });

    let me = app.me.as_ref();
    let avatar = match me {
        Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0),
        None => app.empty_avatar(28.0),
    };
    let bar = row![
        widgets::icon_button(pal, Icon::Menu, 18.0, 32.0, Message::ToggleSidebar),
        create,
        space::horizontal(),
        search,
        space::horizontal(),
        widgets::icon_button(pal, Icon::Help, 18.0, 32.0, Message::OpenUrl("https://help.asana.com".into())),
        avatar,
    ]
    .spacing(8)
    .padding([0, 12])
    .align_y(Alignment::Center)
    .height(Length::Fixed(TOPBAR_H));
    container(bar)
        .width(Length::Fill)
        .style(move |_| container::Style { background: Some(Background::Color(pal.nav_topbar_bg)), ..Default::default() })
        .into()
}

// ---------- 사이드바 ----------

fn nav_item<'a>(app: &'a App, icon: Element<'a, Message>, label: String, active: bool, msg: Message, badge: Option<usize>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut r = row![icon, t(ellipsize(&label, 26), ty::BODY, pal.nav_text, theme::regular()), space::horizontal()]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(n) = badge.filter(|n| *n > 0) {
        r = r.push(
            container(t(n.to_string(), ty::SMALL, pal.nav_text_weak, theme::regular())).padding([0, 2]),
        );
    }
    button(r.height(Length::Fill))
        .on_press(msg)
        .width(Length::Fill)
        .height(Length::Fixed(32.0))
        .padding([0, 12])
        .style(move |_, status| iced::widget::button::Style {
            background: if active {
                Some(Background::Color(pal.nav_active))
            } else if matches!(status, iced::widget::button::Status::Hovered) {
                Some(Background::Color(pal.nav_hover))
            } else {
                None
            },
            text_color: pal.nav_text,
            border: Border { radius: 6.0.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

fn group_header<'a>(app: &'a App, label: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    row![
        Icon::ChevronDown.view(14.0, pal.nav_icon),
        t(label, ty::BODY, pal.nav_text, theme::medium()),
        space::horizontal(),
        Icon::Plus.view(16.0, pal.nav_icon),
    ]
    .spacing(6)
    .padding(Padding { top: 16.0, bottom: 4.0, left: 8.0, right: 12.0 })
    .align_y(Alignment::Center)
    .into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let page = &app.tab().page;
    let unread = app.inbox.as_ref().map(|n| n.iter().filter(|x| !x.is_read).count());
    let icon = |i: Icon| -> Element<Message> { i.view(16.0, pal.nav_icon).into() };

    let mut col = column![
        nav_item(app, icon(Icon::Home), s.home.into(), *page == Page::Home, Message::Navigate(Page::Home), None),
        nav_item(app, icon(Icon::CheckCircle), s.my_tasks.into(), *page == Page::MyTasks, Message::Navigate(Page::MyTasks), None),
        nav_item(app, icon(Icon::Bell), s.inbox.into(), *page == Page::Inbox, Message::Navigate(Page::Inbox), unread),
        group_header(app, s.insights),
        nav_item(app, icon(Icon::Chart), s.reporting.into(), false, Message::OpenUrl("https://app.asana.com/0/reporting".into()), None),
        nav_item(app, icon(Icon::Portfolio), s.portfolios.into(), false, Message::OpenUrl("https://app.asana.com/0/portfolios".into()), None),
        nav_item(app, icon(Icon::Goal), s.goals.into(), false, Message::OpenUrl("https://app.asana.com/0/goals".into()), None),
        group_header(app, s.projects),
    ]
    .spacing(2);

    let mut seen = std::collections::HashSet::new();
    for p in app.sidebar.favorites.iter().chain(app.sidebar.projects.iter()) {
        if !seen.insert(p.gid.clone()) {
            continue;
        }
        let active = matches!(page, Page::Project { gid, .. } if *gid == p.gid);
        col = col.push(nav_item(
            app,
            container(swatch(p.color.as_deref(), 12.0, 3.0)).center(Length::Fixed(16.0)).into(),
            p.name.clone(),
            active,
            Message::Navigate(Page::Project { gid: p.gid.clone(), name: p.name.clone() }),
            None,
        ));
    }
    col = col.push(group_header(app, s.teams));
    for team in &app.sidebar.teams {
        col = col.push(nav_item(
            app,
            icon(Icon::Users),
            team.name.clone(),
            false,
            Message::OpenUrl(format!("https://app.asana.com/0/team/{}", team.gid)),
            None,
        ));
    }

    let invite = button(
        row![Icon::Users.view(16.0, pal.nav_text), t(s.invite, ty::BODY, pal.nav_text, theme::regular())]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .on_press(Message::OpenUrl("https://app.asana.com/0/invite".into()))
    .width(Length::Fill)
    .padding([5, 12])
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(if matches!(status, iced::widget::button::Status::Hovered) { pal.nav_hover } else { Color::TRANSPARENT })),
        text_color: pal.nav_text,
        border: Border { radius: 6.0.into(), width: 1.0, color: pal.invite_border },
        shadow: Shadow::default(),
        snap: true,
    });

    container(
        column![
            scrollable(col.padding([8, 8])).height(Length::Fill).direction(thin_scrollbar()).style(scroll_style(app.pal)),
            container(invite).padding([12, 16]),
        ]
        .height(Length::Fill),
    )
    .width(Length::Fixed(SIDEBAR_W))
    .height(Length::Fill)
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

// ---------- 본문 카드 ----------

fn card(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let page: Element<Message> = match &app.tab().page {
        Page::Home => crate::pages::home(app),
        Page::MyTasks => crate::pages::my_tasks(app),
        Page::Inbox => crate::pages::inbox(app),
        Page::Project { gid, name } => crate::pages::project(app, gid, name),
    };
    let content: Element<Message> = match &app.tab().pane {
        Some(gid) => row![
            container(page).width(Length::FillPortion(1)),
            widgets::vline(pal.border, 10_000.0),
            container(crate::pane::view(app, gid)).width(Length::FillPortion(1)),
        ]
        .into(),
        None => page,
    };
    let inner = container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.nav_body_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.nav_border },
            ..Default::default()
        })
        .padding(1);
    container(inner).padding(card_margin()).into()
}

pub fn card_margin() -> Padding {
    Padding { top: 0.0, right: 8.0, bottom: 8.0, left: 0.0 }
}

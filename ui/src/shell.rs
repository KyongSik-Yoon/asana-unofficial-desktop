//! 창 골격: 데스크톱 탭 바(40px) → 탑바 → [사이드바 | 본문 카드].

use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, ghost_style, t};
use crate::{App, Conn, Message, Page, ShellMenu};
use iced::widget::{button, column, container, mouse_area, row, scrollable, space, stack};
#[allow(unused_imports)]
use iced::widget::text;
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};

pub const TAB_BAR_H: f32 = 40.0; // HorizontalDesktopTabList-newTabButton height
pub const TOPBAR_H: f32 = 48.0;
pub const RAIL_W: f32 = 64.0;
pub const PANEL_W: f32 = 180.0;
pub const PANE_W: f32 = 700.0;
pub const PANEL_MIN: f32 = 140.0;
pub const PANEL_MAX: f32 = 480.0;
pub const PANE_MIN: f32 = 440.0;
/// 작업 패널을 넓혀도 목록에 남기는 폭
pub const LIST_MIN: f32 = 320.0;
/// 경계선 양옆으로 마우스를 받는 폭(선 1px 포함 5px)
const GRIP: f32 = 2.0;
pub const SEARCH_ID: &str = "topbar-search";

/// 끌어서 폭을 바꾸는 세로 경계
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Divider {
    /// 사이드바 | 본문
    Sidebar,
    /// 목록 | 작업 패널
    Pane,
}

pub fn panel_w(app: &App) -> f32 {
    app.local.sidebar_w.unwrap_or(PANEL_W).clamp(PANEL_MIN, PANEL_MAX)
}

/// 저장된 폭이어도 창이 좁으면 목록에 LIST_MIN 을 남기도록 줄인다(창 크기·배율은 수시로 바뀐다)
pub fn pane_w(app: &App) -> f32 {
    app.local.pane_w.unwrap_or(PANE_W).clamp(PANE_MIN, pane_max(app))
}

fn pane_max(app: &App) -> f32 {
    let side = if app.sidebar_open { panel_w(app) + 1.0 } else { 0.0 };
    (app.width - RAIL_W - side - 1.0 - 1.0 - LIST_MIN).max(PANE_MIN)
}

/// 커서 x(창 기준 논리 좌표)에서 경계의 새 폭. 사이드바 선은 x = RAIL_W + 폭, 패널 선은 x = 창 폭 - 폭 - 1.
pub fn resized_width(app: &App, d: Divider, x: f32) -> f32 {
    match d {
        Divider::Sidebar => (x - RAIL_W).clamp(PANEL_MIN, PANEL_MAX).round(),
        Divider::Pane => (app.width - 1.0 - x).clamp(PANE_MIN, pane_max(app)).round(),
    }
}

/// 경계선 위에 겹치는 투명 손잡이(배치는 그대로, 선 ±GRIP 만 마우스를 받는다)
fn grip<'a>(app: &App, d: Divider) -> Element<'a, Message> {
    let pal = app.pal;
    let line = if app.resizing == Some(d) { pal.primary_bg } else { Color::TRANSPARENT };
    let side = || space().width(Length::Fixed(GRIP)).height(Length::Fill);
    mouse_area(row![
        side(),
        container(space()).width(Length::Fixed(1.0)).height(Length::Fill).style(move |_| container::Style {
            background: Some(Background::Color(line)),
            ..Default::default()
        }),
        side(),
    ])
    .on_press(Message::ResizeStart(d))
    .on_double_click(Message::ResizeReset(d))
    .interaction(iced::mouse::Interaction::ResizingHorizontally)
    .into()
}

/// 본문 위에 겹치는 손잡이 줄: 사이드바 경계(열려 있을 때)와 작업 패널 경계(열려 있을 때)
fn grips(app: &App) -> Element<'_, Message> {
    let mut r = row![].height(Length::Fill);
    if app.sidebar_open {
        r = r.push(space().width(Length::Fixed(RAIL_W + panel_w(app) - GRIP))).push(grip(app, Divider::Sidebar));
    }
    r = r.push(space().width(Length::Fill));
    if app.tab().pane.is_some() {
        r = r.push(grip(app, Divider::Pane)).push(space().width(Length::Fixed(pane_w(app) - GRIP)));
    }
    r.into()
}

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
            stack![main.push(card(app)).height(Length::Fill), grips(app)].height(Length::Fill).into()
        }
    };
    let root = column![tab_bar(app), topbar(app), body];
    let base = container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style { background: Some(Background::Color(pal.nav_bg)), ..Default::default() });

    let mut layers: Vec<Element<Message>> = vec![base.into()];
    if app.multi.len() > 1 && app.conn == Conn::Ready {
        layers.push(crate::bulk::view(app));
    }
    if let Some(d) = app.dup.as_ref() {
        layers.push(crate::ctxmenu::dialog(app, d));
    }
    if let Some(d) = app.dialog.as_ref() {
        layers.push(crate::dialogs::view(app, d));
    }
    if app.search_open && app.conn == Conn::Ready {
        layers.push(crate::search::view(app));
    }
    if let Some(msg) = app.toast.as_deref().or(app.error.as_deref()) {
        layers.push(toast(app, msg, app.error.is_some() && app.toast.is_none()));
    }
    // 끄는 동안 커서가 손잡이를 벗어나도 좌우 화살표 커서를 유지하고 아래 hover 를 막는다
    if app.resizing.is_some() {
        layers.push(
            mouse_area(space().width(Length::Fill).height(Length::Fill))
                .interaction(iced::mouse::Interaction::ResizingHorizontally)
                .into(),
        );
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
    let mut line = row![t(ellipsize(msg, 120), ty::BODY, fg, theme::regular())].spacing(12).align_y(Alignment::Center);
    // 댓글 삭제는 토스트가 떠 있는 동안 되돌릴 수 있다(웹과 같음)
    if !is_error && app.pending_delete.is_some() && msg == crate::story_deleted_msg(app.lang) {
        let ko = app.lang == crate::i18n::Lang::Ko;
        line = line.push(button(t(if ko { "되돌리기" } else { "Undo" }, ty::BODY, fg, theme::semibold())).on_press(Message::StoryDeleteUndo).padding([2, 6]).style(ghost_style(pal, 4.0, fg)));
    }
    let bubble = container(line.push(button(Icon::Close.view(14.0, fg)).on_press(close).padding(2).style(ghost_style(pal, 4.0, fg))))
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
    .on_press(Message::ShellMenu(if app.shell_menu == Some(ShellMenu::Create) { None } else { Some(ShellMenu::Create) }))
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
    // 웹: 누르면 같은 자리에서 검색 드롭다운이 펼쳐진다(search.rs)
    let search = button(
        row![Icon::Search.view(16.0, pal.nav_icon), t(placeholder, (14.0, 22.0), pal.nav_text_weak, theme::regular())]
            .spacing(8)
            .align_y(Alignment::Center)
            .height(Length::Fill),
    )
    .on_press(Message::OpenSearch)
    .padding([0, 12])
    .width(Length::Fixed(540.0))
    .height(Length::Fixed(32.0))
    .style(move |_, st| iced::widget::button::Style {
        background: Some(Background::Color(pal.nav_search_bg)),
        text_color: pal.nav_text,
        border: Border { radius: 16.0.into(), width: 1.0, color: if matches!(st, iced::widget::button::Status::Hovered) { pal.border_hover } else { pal.nav_border_strong } },
        shadow: Shadow::default(),
        snap: true,
    });

    let hamburger = button(container(Icon::Menu.view(16.0, pal.text_weak)).center(Length::Fill))
        .on_press(Message::ToggleSidebar)
        .padding(0)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .style(ghost_style(pal, 6.0, pal.text_weak));

    let create = crate::popover::popover(create, (app.shell_menu == Some(ShellMenu::Create)).then(|| create_menu(app)), Message::ShellMenu(None));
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
        crate::popover::popover(
            circle(Icon::Question, Message::ShellMenu(if app.shell_menu == Some(ShellMenu::Help) { None } else { Some(ShellMenu::Help) })),
            (app.shell_menu == Some(ShellMenu::Help)).then(|| help_menu(app)),
            Message::ShellMenu(None),
        ),
        space().height(16),
        crate::popover::popover(
            button(avatar).on_press(Message::ShellMenu(if app.shell_menu == Some(ShellMenu::Profile) { None } else { Some(ShellMenu::Profile) })).padding(0).style(ghost_style(pal, 14.0, pal.nav_icon)),
            (app.shell_menu == Some(ShellMenu::Profile)).then(|| profile_menu(app)),
            Message::ShellMenu(None),
        ),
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
        // 웹 Work "+": New project · New portfolio(둘 다 웹 대화상자라 브라우저)
        let ko = app.lang == crate::i18n::Lang::Ko;
        let open = app.shell_menu == Some(ShellMenu::WorkPlus);
        let b = button(container(Icon::Plus.view(12.0, pal.nav_icon)).center(Length::Fill))
            .on_press(Message::ShellMenu(if open { None } else { Some(ShellMenu::WorkPlus) }))
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .padding(0)
            .style(ghost_style(pal, 4.0, pal.nav_icon));
        let menu = open.then(|| {
            sm_card(
                app,
                vec![
                    sm_item(app, Icon::Clipboard, if ko { "새 프로젝트" } else { "New project" }, web("0/projects/new")),
                    sm_item(app, Icon::Folder, if ko { "새 포트폴리오" } else { "New portfolio" }, web("0/portfolios")),
                ],
                200.0,
            )
        });
        r = r.push(crate::popover::popover(b, menu, Message::ShellMenu(None)));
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

/// 안 읽은 수(작업별 한 카드로 센다, 수신함 카드와 같은 기준). 없으면 None.
pub fn unread_cards(app: &App) -> Option<usize> {
    let items = app.inbox.as_ref()?;
    let mut seen = std::collections::HashSet::new();
    let n = items.iter().filter(|x| !x.is_read).filter(|x| seen.insert(x.work_objects.first().map(|o| o.gid.clone()).unwrap_or_else(|| x.gid.clone()))).count();
    (n > 0).then_some(n)
}

fn local_star_entry<'a>(app: &'a App, lp: &'a crate::localstore::LocalProject) -> Element<'a, Message> {
    let active = matches!(&app.tab().page, Page::Project { gid, .. } if *gid == lp.gid);
    let ko = app.lang == crate::i18n::Lang::Ko;
    let item = nav_item(
        app,
        container(project_icon(lp.color.as_deref(), lp.icon.as_deref(), 20.0, 12.0, 6.0)).padding(Padding { left: -2.0, ..Padding::ZERO }).into(),
        format!("{} · {}", lp.name, if ko { "이 PC" } else { "PC" }),
        active,
        Message::Navigate(Page::Project { gid: lp.gid.clone(), name: lp.name.clone() }),
        None,
    );
    let open = app.shell_menu == Some(ShellMenu::Project(format!("local:{}", lp.gid)));
    let menu = open.then(|| sm_card(app, vec![sm_item(app, Icon::PStar, if ko { "이 PC 즐겨찾기에서 빼기" } else { "Remove from starred (this PC)" }, Message::ToggleLocalStar(lp.to_ref()))], 260.0));
    crate::popover::context_area(item, menu, Message::ShellMenu(Some(ShellMenu::Project(format!("local:{}", lp.gid)))), Message::ShellMenu(None)).into()
}

/// 사이드바 프로젝트 항목(웹: 우클릭 메뉴)
fn project_entry<'a>(app: &'a App, p: &'a crate::ipc::ProjectRef, starred: bool) -> Element<'a, Message> {
    let active = matches!(&app.tab().page, Page::Project { gid, .. } if *gid == p.gid);
    let item = nav_item(
        app,
        container(project_icon(p.color.as_deref(), p.icon.as_deref(), 20.0, 12.0, 6.0)).padding(Padding { left: -2.0, ..Padding::ZERO }).into(),
        p.name.clone(),
        active,
        Message::Navigate(Page::Project { gid: p.gid.clone(), name: p.name.clone() }),
        None,
    );
    let open = matches!(&app.shell_menu, Some(ShellMenu::Project(g) | ShellMenu::ProjectColor(g)) if *g == p.gid) && app.shell_starred == starred;
    crate::popover::context_area(item, open.then(|| project_menu(app, p, starred)), Message::ShellProject(p.gid.clone(), starred), Message::ShellMenu(None)).into()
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
        nav_item(app, icon(Icon::Bell), s.inbox.into(), *page == Page::Inbox, Message::Navigate(Page::Inbox), unread_cards(app)),
        separator(app),
        nav_item(app, icon(Icon::CheckCircle), s.my_tasks.into(), *page == Page::MyTasks, Message::Navigate(Page::MyTasks), None),
        nav_item(app, icon(Icon::Clipboard), s.projects.into(), false, Message::OpenUrl("https://app.asana.com/0/projects".into()), None),
        nav_item(app, icon(Icon::Folder), s.portfolios.into(), false, Message::OpenUrl("https://app.asana.com/0/portfolios".into()), None),
        space().height(12),
        group_header(app, "nav:starred", s.starred, false),
    ];
    if !app.collapsed.contains("nav:starred") {
        for p in &app.sidebar.favorites {
            col = col.push(project_entry(app, p, true));
        }
        // 이 PC 에만 저장한 즐겨찾기(웹과 동기화 안 됨) — 이름 뒤 "· PC"
        for lp in app.local.starred.iter().filter(|lp| !app.sidebar.favorites.iter().any(|p| p.gid == lp.gid)) {
            col = col.push(local_star_entry(app, lp));
        }
    }
    col = col.push(space().height(12));
    col = col.push(group_header(app, "nav:work", s.work, true));
    if !app.collapsed.contains("nav:work") {
        // 웹 Work 배치는 API 로 읽을 수 없어 이 PC 순서(우클릭 위·아래로 옮기기)를 쓴다
        for p in app.local.ordered(&app.sidebar.projects, |p| p.gid.as_str()) {
            col = col.push(project_entry(app, p, false));
        }
    }

    container(
        scrollable(col.padding(Padding { top: 4.0, left: 4.0, right: 4.0, bottom: 16.0 }))
            .height(Length::Fill)
            .direction(thin_scrollbar())
            .style(scroll_style(app.pal)),
    )
    .width(Length::Fixed(panel_w(app)))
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
            container(crate::pane::view(app, gid)).width(Length::Fixed(pane_w(app))),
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

// ---------- 셸 메뉴(웹 실측 2026-11-24) ----------

fn sm_item<'a>(app: &'a App, icon: Icon, label: &'a str, msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    button(row![icon.view(16.0, pal.icon), t(label, (14.0, 20.0), pal.text, theme::regular())].spacing(10).align_y(Alignment::Center).height(Length::Fill))
        .on_press(msg)
        .width(Length::Fill)
        .height(Length::Fixed(32.0))
        .padding([0, 10])
        .style(ghost_style(pal, 6.0, pal.text))
        .into()
}

fn sm_card<'a>(app: &'a App, items: Vec<Element<'a, Message>>, width: f32) -> Element<'a, Message> {
    container(column(items).padding(4)).width(Length::Fixed(width)).style(widgets::menu_style(app.pal)).into()
}

fn web(path: &str) -> Message {
    Message::OpenUrl(format!("https://app.asana.com/{path}"))
}

/// 탑바 Create: Task 는 앱, 나머지(프로젝트·페이지·메시지·팀·포트폴리오·목표·AI 팀원·표·초대)는 웹 대화상자라 브라우저
fn create_menu(app: &App) -> Element<'_, Message> {
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    sm_card(
        app,
        vec![
            sm_item(app, Icon::CheckCircle, l("Task", "작업"), Message::Create),
            sm_item(app, Icon::Clipboard, l("Project", "프로젝트"), web("0/projects/new")),
            sm_item(app, Icon::Comment2, l("Page", "페이지"), web("0/home")),
            sm_item(app, Icon::Comment, l("Message", "메시지"), web("0/home")),
            sm_item(app, Icon::Users, l("Team", "팀"), web("0/home")),
            sm_item(app, Icon::Folder, l("Portfolio", "포트폴리오"), Message::OpenDialog(crate::dialogs::Kind::NewPortfolio, String::new())),
            sm_item(app, Icon::Triangle, l("Goal", "목표"), Message::OpenDialog(crate::dialogs::Kind::NewGoal, String::new())),
            sm_item(app, Icon::ModeAgents, l("AI Teammate", "AI 팀원"), web("0/ai")),
            sm_item(app, Icon::List, l("Table", "표"), web("0/home")),
            container(widgets::divider(app.pal.border)).padding([4, 0]).into(),
            sm_item(app, Icon::UserPlus, l("Invite", "초대"), web("0/invite")),
        ],
        220.0,
    )
}

fn help_menu(app: &App) -> Element<'_, Message> {
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    let url = |u: &str| Message::OpenUrl(u.to_string());
    sm_card(
        app,
        vec![
            sm_item(app, Icon::Question, l("Help with features", "기능 도움말"), url("https://help.asana.com")),
            sm_item(app, Icon::Comment2, l("Contact support", "지원 문의"), url("https://asana.com/support")),
            sm_item(app, Icon::Lock, l("Privacy statement", "개인정보 처리방침"), url("https://asana.com/terms")),
            sm_item(app, Icon::Customize, l("Apps and integrations", "앱·연동"), url("https://asana.com/apps")),
            sm_item(app, Icon::List, l("Keyboard shortcuts", "키보드 단축키"), url("https://help.asana.com")),
        ],
        240.0,
    )
}

fn profile_menu(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    let (name, email, gid) = app.me.as_ref().map(|m| (m.name.clone(), m.email.clone(), m.gid.clone())).unwrap_or_default();
    let mut items: Vec<Element<Message>> = vec![
        container(column![t(name, (14.0, 20.0), pal.text, theme::medium()), t(email, ty::SMALL, pal.text_weak, theme::regular())].spacing(2)).padding([6, 10]).into(),
        container(widgets::divider(pal.border)).padding([4, 0]).into(),
    ];
    // 웹 항목 그대로. 모두 웹 설정 화면이라 브라우저. 로그아웃은 앱이 토큰을 쓰므로 없음.
    items.push(sm_item(app, Icon::Clock, l("Set out of office", "부재 설정"), web(&format!("0/profile/{gid}"))));
    items.push(sm_item(app, Icon::Building, l("My organization", "내 조직"), web("0/admin")));
    items.push(sm_item(app, Icon::UserPlus, l("Invite to Asana", "Asana 에 초대"), web("0/invite")));
    items.push(container(widgets::divider(pal.border)).padding([4, 0]).into());
    items.push(sm_item(app, Icon::Person, l("Profile", "프로필"), web(&format!("0/profile/{gid}"))));
    items.push(sm_item(app, Icon::Customize, l("Settings", "설정"), web("0/settings")));
    items.push(sm_item(app, Icon::UserPlus, l("Add another account", "다른 계정 추가"), web("")));
    sm_card(app, items, 260.0)
}

/// 사이드바 프로젝트 우클릭(웹): Share project · Open in new tab · Copy link · Set color & icon › · Remove from starred · Add to portfolio
fn project_menu<'a>(app: &'a App, p: &'a crate::ipc::ProjectRef, starred: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    let url = format!("https://app.asana.com/0/{}/list", p.gid);
    if app.shell_menu == Some(ShellMenu::ProjectColor(p.gid.clone())) {
        let names = ["dark-red", "dark-orange", "light-orange", "dark-brown", "light-green", "dark-green", "light-teal", "dark-teal", "light-blue", "dark-blue", "light-purple", "dark-purple", "light-pink", "dark-pink", "light-red", "light-warm-gray", "dark-warm-gray", "none"];
        let mut grid = column![].spacing(6);
        for chunk in names.chunks(6) {
            let mut r = row![].spacing(6);
            for c in chunk {
                r = r.push(button(widgets::swatch(Some(c), 20.0, 4.0)).on_press(Message::ProjectColor(p.gid.clone(), c.to_string())).padding(2).style(ghost_style(pal, 4.0, pal.text)));
            }
            grid = grid.push(r);
        }
        return container(column![t(l("Set color", "색 설정"), ty::SMALL, pal.text_weak, theme::regular()), grid].spacing(8).padding(8)).style(widgets::menu_style(pal)).into();
    }
    let mut items = vec![
        sm_item(app, Icon::Users, l("Share project", "프로젝트 공유"), Message::OpenDialog(crate::dialogs::Kind::Members, p.gid.clone())),
        sm_item(app, Icon::Open, l("Open in new tab", "새 탭에서 열기"), Message::ProjectNewTab(p.gid.clone(), p.name.clone())),
        sm_item(app, Icon::Link, l("Copy link", "링크 복사"), Message::CopyText(url.clone())),
        sm_item(app, Icon::Square, l("Set color & icon", "색과 아이콘 설정"), Message::ShellMenu(Some(ShellMenu::ProjectColor(p.gid.clone())))),
    ];
    if starred {
        items.push(sm_item(app, Icon::PStar, l("Remove from starred", "즐겨찾기에서 빼기"), Message::OpenUrl(url.clone())));
    } else if !app.sidebar.favorites.iter().any(|f| f.gid == p.gid) {
        let local = app.local.is_starred(&p.gid);
        items.push(sm_item(
            app,
            Icon::PStar,
            if local { l("Remove from starred (this PC)", "이 PC 즐겨찾기에서 빼기") } else { l("Add to starred (this PC)", "즐겨찾기에 추가(이 PC)") },
            Message::ToggleLocalStar(p.clone()),
        ));
    }
    items.push(sm_item(app, Icon::Plus, l("Add to portfolio", "포트폴리오에 추가"), Message::OpenDialog(crate::dialogs::Kind::Portfolio, p.gid.clone())));
    if !starred {
        items.push(container(widgets::divider(app.pal.border)).padding([4, 0]).into());
        items.push(sm_item(app, Icon::ChevronLeft, l("Move up (this PC)", "위로 옮기기(이 PC)"), Message::MoveSidebar(p.gid.clone(), -1)));
        items.push(sm_item(app, Icon::ChevronRight, l("Move down (this PC)", "아래로 옮기기(이 PC)"), Message::MoveSidebar(p.gid.clone(), 1)));
    }
    let _ = url;
    sm_card(app, items, 230.0)
}

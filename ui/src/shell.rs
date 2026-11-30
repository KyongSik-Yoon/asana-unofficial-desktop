//! 창 골격: 데스크톱 탭 바(40px) → 탑바 → [사이드바 | 본문 카드].

use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, ghost_style, t};
use crate::{App, Conn, Message, Page, ShellMenu};
use iced::widget::{button, column, container, mouse_area, row, scrollable, space, stack, text_input};
#[allow(unused_imports)]
use iced::widget::text;
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};

pub const TAB_BAR_H: f32 = 40.0;
pub const TOPBAR_H: f32 = 48.0;
pub const PANEL_W: f32 = 180.0;
pub const PANE_W: f32 = 700.0;
pub const PANEL_MIN: f32 = 140.0;
pub const PANEL_MAX: f32 = 480.0;
pub const PANE_MIN: f32 = 440.0;
pub const LIST_MIN: f32 = 320.0;
const GRIP: f32 = 2.0;
pub const SEARCH_ID: &str = "topbar-search";
pub const TOKEN_INPUT_ID: &str = "onboarding-token-input";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Divider {
    Sidebar,
    Pane,
}

pub fn panel_w(app: &App) -> f32 {
    app.local.sidebar_w.unwrap_or(PANEL_W).clamp(PANEL_MIN, PANEL_MAX)
}

pub fn pane_w(app: &App) -> f32 {
    app.local.pane_w.unwrap_or(PANE_W).clamp(PANE_MIN, pane_max(app))
}

fn pane_max(app: &App) -> f32 {
    let side = if app.sidebar_open { panel_w(app) + 1.0 } else { 0.0 };
    (app.width - side - 1.0 - LIST_MIN).max(PANE_MIN)
}

pub fn resized_width(app: &App, d: Divider, x: f32) -> f32 {
    match d {
        Divider::Sidebar => x.clamp(PANEL_MIN, PANEL_MAX).round(),
        Divider::Pane => (app.width - 1.0 - x).clamp(PANE_MIN, pane_max(app)).round(),
    }
}

fn grip<'a>(app: &App, d: Divider) -> Element<'a, Message> {
    let pal = app.pal;
    let resizing = app.resizing == Some(d);
    let hovered = app.grip_hover == Some(d);
    let line = if resizing {
        pal.primary_bg
    } else if hovered {
        pal.border_hover
    } else {
        Color::TRANSPARENT
    };
    let w = if resizing || hovered { 2.0 } else { 1.0 };
    let side = || space().width(Length::Fixed(GRIP)).height(Length::Fill);
    mouse_area(row![
        side(),
        container(space()).width(Length::Fixed(w)).height(Length::Fill).style(move |_| container::Style {
            background: Some(Background::Color(line)),
            ..Default::default()
        }),
        side(),
    ])
    .on_enter(Message::GripHover(Some(d)))
    .on_exit(Message::GripUnhover(d))
    .on_press(Message::ResizeStart(d))
    .on_double_click(Message::ResizeReset(d))
    .interaction(iced::mouse::Interaction::ResizingHorizontally)
    .into()
}

fn grips(app: &App) -> Element<'_, Message> {
    let mut r = row![].height(Length::Fill);
    if app.sidebar_open {
        r = r.push(space().width(Length::Fixed(panel_w(app) - GRIP))).push(grip(app, Divider::Sidebar));
    }
    r = r.push(space().width(Length::Fill));
    if app.tab().pane.is_some() && !app.pane_fullscreen {
        r = r.push(grip(app, Divider::Pane)).push(space().width(Length::Fixed(pane_w(app) - GRIP)));
    }
    r.into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let body: Element<Message> = match &app.conn {
        Conn::Connecting => center_note(app, app.s.connecting, None),
        Conn::NoToken => no_token_view(app),
        Conn::Failed(e) => center_note(app, e, Some(Message::Retry)),
        Conn::Ready => {
            let mut main = row![];
            if app.sidebar_open {
                main = main.push(sidebar(app)).push(widgets::vline(pal.nav_border_strong, 10_000.0));
            }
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
    if app.settings_open {
        layers.push(settings_modal(app));
    }
    if app.shortcuts_open {
        layers.push(shortcuts_modal(app));
    }
    if app.search_open && app.conn == Conn::Ready {
        layers.push(crate::search::view(app));
    }
    if let Some(msg) = app.toast.as_deref().or(app.error.as_deref()) {
        layers.push(toast(app, msg, app.error.is_some() && app.toast.is_none()));
    }
    if app.resizing.is_some() || app.col_resizing.is_some() {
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

fn no_token_view(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let title = if ko { "Asana Unofficial 시작하기" } else { "Sign in to Asana Unofficial" };
    let desc = if ko {
        "Asana 개인 액세스 토큰(PAT)을 입력하면 유효성을 확인한 뒤 ~/.config/asana-desktop/token (권한 0600)에 로컬 저장합니다. 토큰은 이 PC 밖으로 공유되지 않습니다."
    } else {
        "Enter your Asana Personal Access Token (PAT). It is verified with Asana and saved locally to ~/.config/asana-desktop/token (mode 0600), and is never shared externally."
    };
    let link_label = if ko { "개인 액세스 토큰 발급하기 ↗" } else { "Create personal access token ↗" };
    let submit_label = if app.token_busy {
        if ko { "확인 중..." } else { "Verifying..." }
    } else if ko {
        "연결하기"
    } else {
        "Connect"
    };
    let retry_label = if ko { "다시 확인" } else { "Retry" };
    let has_err = app.token_error.is_some();

    let pat_input = text_input("2/1234567890...", &app.token_input)
        .id(TOKEN_INPUT_ID)
        .secure(true)
        .on_input(Message::TokenInput)
        .on_submit(Message::TokenSubmit)
        .size(14)
        .padding([10, 12])
        .font(theme::regular())
        .style(move |_, st| text_input::Style {
            background: Background::Color(pal.bg),
            border: Border {
                radius: 6.0.into(),
                width: 1.0,
                color: match st {
                    text_input::Status::Focused { .. } => pal.primary_bg,
                    _ if has_err => pal.danger_text,
                    text_input::Status::Hovered => pal.border_hover,
                    _ => pal.border_strong,
                },
            },
            icon: pal.icon,
            placeholder: pal.text_disabled,
            value: pal.text,
            selection: pal.selected_bg,
        });

    let mut content = column![
        t(title, ty::H5, pal.text, theme::semibold()).wrapping(iced::widget::text::Wrapping::Word),
        t(desc, ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
        button(t(link_label, ty::BODY, pal.primary_text, theme::medium()))
            .on_press(Message::OpenUrl("https://app.asana.com/0/my-apps".into()))
            .padding([4, 6])
            .style(ghost_style(pal, 6.0, pal.primary_text)),
        pat_input,
    ]
    .spacing(14);

    if let Some(err) = &app.token_error {
        content = content.push(
            t(err.as_str(), ty::SMALL, pal.danger_text, theme::regular())
                .wrapping(iced::widget::text::Wrapping::Word),
        );
    }

    let connect_btn = button(t(submit_label, ty::BODY, Color::WHITE, theme::medium()))
        .on_press_maybe((!app.token_busy).then_some(Message::TokenSubmit))
        .padding([8, 16])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => pal.primary_bg_hover,
                button::Status::Disabled => pal.primary_bg.scale_alpha(0.6),
                _ => pal.primary_bg,
            })),
            text_color: Color::WHITE,
            border: Border { radius: 6.0.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        });
    let retry_btn = button(t(retry_label, ty::BODY, pal.text, theme::medium()))
        .on_press_maybe((!app.token_busy).then_some(Message::Retry))
        .padding([8, 14])
        .style(widgets::secondary_style(pal));

    content = content.push(
        row![connect_btn, retry_btn]
            .spacing(10)
            .align_y(Alignment::Center),
    );

    let card = container(content)
        .width(Length::Fill)
        .max_width(480)
        .padding(28)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border { radius: 12.0.into(), width: 1.0, color: pal.border },
            shadow: Shadow { color: pal.shadow, offset: Vector::new(0.0, 4.0), blur_radius: 16.0 },
            ..Default::default()
        });

    container(card).center(Length::Fill).padding(24).into()
}

fn toast_btn_style(dark: bool, fg: Color) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = if dark { Color::from_rgba(0.0, 0.0, 0.0, 0.08) } else { Color::from_rgba(1.0, 1.0, 1.0, 0.14) };
        let press = if dark { Color::from_rgba(0.0, 0.0, 0.0, 0.14) } else { Color::from_rgba(1.0, 1.0, 1.0, 0.22) };
        button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(hover)),
                button::Status::Pressed => Some(Background::Color(press)),
                _ => None,
            },
            text_color: fg,
            border: Border { radius: 4.0.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

fn toast<'a>(app: &'a App, msg: &'a str, is_error: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let bg = if pal.dark { Color::from_rgb8(0xf3, 0xf3, 0xf3) } else { Color::from_rgb8(0x1e, 0x1e, 0x1e) };
    let fg = if pal.dark { Color::from_rgb8(0x1e, 0x1e, 0x1e) } else { Color::WHITE };
    let close = if is_error { Message::DismissError } else { Message::DismissToast(app.toast_seq) };
    let ko = app.lang == crate::i18n::Lang::Ko;
    let mut line = row![t(ellipsize(msg, 120), ty::BODY, fg, theme::regular())].spacing(12).align_y(Alignment::Center);
    if !is_error && app.pending_delete.is_some() && msg == crate::story_deleted_msg(app.lang) {
        line = line.push(
            button(t(if ko { "되돌리기" } else { "Undo" }, ty::BODY, fg, theme::semibold()))
                .on_press(Message::StoryDeleteUndo)
                .padding([2, 6])
                .style(toast_btn_style(pal.dark, fg)),
        );
    } else if !is_error && app.pending_task_delete.as_ref().is_some_and(|p| msg == crate::task_deleted_msg(app.lang, p.entries.len())) {
        line = line.push(
            button(t(if ko { "되돌리기" } else { "Undo" }, ty::BODY, fg, theme::semibold()))
                .on_press(Message::TaskDeleteUndo)
                .padding([2, 6])
                .style(toast_btn_style(pal.dark, fg)),
        );
    }
    let bubble = container(line.push(button(Icon::Close.view(14.0, fg)).on_press(close).padding(2).style(toast_btn_style(pal.dark, fg))))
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
        Page::Projects => Icon::Clipboard,
        Page::Project { .. } => Icon::List,
        Page::Portfolios | Page::Portfolio { .. } => Icon::Folder,
        Page::Team { .. } => Icon::Users,
        Page::Profile { .. } => Icon::Users,
        Page::Search { .. } => Icon::Search,
    }
}

pub fn page_title(app: &App, page: &Page) -> String {
    match page {
        Page::Home => app.s.home.into(),
        Page::MyTasks => app.s.my_tasks.into(),
        Page::Inbox => app.s.inbox.into(),
        Page::Projects => app.s.projects.into(),
        Page::Project { name, .. } => name.clone(),
        Page::Portfolios => app.s.portfolios.into(),
        Page::Portfolio { name, .. } => name.clone(),
        Page::Team { name, .. } => name.clone(),
        Page::Profile { name, .. } => name.clone(),
        Page::Search { title, .. } => title.clone(),
    }
}

fn tab_bar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let mut tabs = row![].align_y(Alignment::Center);
    for (i, tab) in app.tabs.iter().enumerate() {
        let active = i == app.active;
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
            let close_btn = button(Icon::Close.view_hover(12.0, pal.nav_icon, pal.nav_icon_hover))
                .on_press(Message::CloseTab(i))
                .padding(2)
                .style(ghost_style(pal, 4.0, pal.nav_icon));
            inner = inner.push(widgets::tip_bottom_k(pal, close_btn, if ko { "탭 닫기" } else { "Close tab" }, &["Ctrl", "W"]));
        }
        let sep = if active || (i > 0 && i - 1 == app.active) { pal.nav_tabs_bg } else { pal.nav_border_strong };
        tabs = tabs.push(widgets::vline(sep, TAB_BAR_H));
        let tab_btn = button(inner)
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
            });
        tabs = tabs.push(widgets::tip_if_truncated(pal, tab_btn, title, 22, iced::widget::tooltip::Position::Bottom));
    }
    let last_active = app.active + 1 == app.tabs.len();
    tabs = tabs.push(widgets::vline(if last_active { pal.nav_tabs_bg } else { pal.nav_border_strong }, TAB_BAR_H));
    tabs = tabs.push(space().width(6));
    let new_tab = button(container(Icon::Plus.view_hover(16.0, pal.nav_icon, pal.nav_icon_hover)).center(Length::Fill))
        .on_press(Message::NewTab)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .padding(0)
        .style(ghost_style(pal, 6.0, pal.nav_icon));
    tabs = tabs.push(widgets::tip_bottom_k(pal, new_tab, if ko { "새 탭" } else { "New tab" }, &["Ctrl", "T"]));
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
    let ko = app.lang == crate::i18n::Lang::Ko;
    let create_open = app.shell_menu == Some(ShellMenu::Create);
    let create_btn = button(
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
    .on_press(Message::ShellMenu(if create_open { None } else { Some(ShellMenu::Create) }))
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
    let create_btn: Element<Message> = if create_open {
        create_btn.into()
    } else {
        widgets::tip_bottom(pal, create_btn, if ko { "빠른 추가" } else { "Quick add" })
    };

    let ws_name = app.me.as_ref().map(|m| m.workspace.name.clone()).unwrap_or_default();
    let placeholder = s.search_in.replace("{}", &ws_name);
    let search_w = (app.width - 360.0).clamp(220.0, 540.0);
    let search_btn = button(
        row![Icon::Search.view(16.0, pal.nav_icon), t(placeholder, (14.0, 22.0), pal.nav_text_weak, theme::regular())]
            .spacing(8)
            .align_y(Alignment::Center)
            .height(Length::Fill),
    )
    .on_press(Message::OpenSearch)
    .padding([0, 12])
    .width(Length::Fixed(search_w))
    .height(Length::Fixed(32.0))
    .style(move |_, st| iced::widget::button::Style {
        background: Some(Background::Color(pal.nav_search_bg)),
        text_color: pal.nav_text,
        border: Border { radius: 16.0.into(), width: 1.0, color: if matches!(st, iced::widget::button::Status::Hovered) { pal.border_hover } else { pal.nav_border_strong } },
        shadow: Shadow::default(),
        snap: true,
    });
    let search = widgets::tip_bottom_k(pal, search_btn, if ko { "검색" } else { "Search" }, &["Ctrl", "K"]);

    let hamburger_btn = button(container(Icon::Menu.view_hover(16.0, pal.text_weak, pal.nav_icon_hover)).center(Length::Fill))
        .on_press(Message::ToggleSidebar)
        .padding(0)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .style(ghost_style(pal, 6.0, pal.text_weak));
    let hamburger = widgets::tip_bottom(
        pal,
        hamburger_btn,
        if app.sidebar_open {
            if ko { "사이드바 숨기기" } else { "Hide sidebar" }
        } else if ko {
            "사이드바 보이기"
        } else {
            "Show sidebar"
        },
    );

    let help_open = app.shell_menu == Some(ShellMenu::Help);
    let help_btn = button(container(Icon::Question.view_hover(12.0, pal.nav_icon, pal.nav_icon_hover)).center(Length::Fill))
        .on_press(Message::ShellMenu(if help_open { None } else { Some(ShellMenu::Help) }))
        .padding(0)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .style(move |_, status| iced::widget::button::Style {
            background: Some(Background::Color(if matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed) { pal.btn2_hover } else { pal.omni_bg })),
            text_color: pal.nav_icon,
            border: Border { radius: 14.0.into(), width: 1.0, color: pal.nav_border_strong },
            shadow: Shadow::default(),
            snap: true,
        });
    let help_anchor: Element<Message> = if help_open {
        help_btn.into()
    } else {
        widgets::tip_bottom(pal, help_btn, if ko { "도움말 및 시작하기" } else { "Help & getting started" })
    };
    let help = crate::popover::popover(help_anchor, help_open.then(|| help_menu(app)), Message::ShellMenu(None));
    let avatar = match app.me.as_ref() {
        Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0),
        None => app.empty_avatar(28.0),
    };
    let profile_open = app.shell_menu == Some(ShellMenu::Profile);
    let profile_btn = button(avatar)
        .on_press(Message::ShellMenu(if profile_open { None } else { Some(ShellMenu::Profile) }))
        .padding(2)
        .style(ghost_style(pal, 16.0, pal.nav_icon));
    let profile_anchor: Element<Message> = if profile_open {
        profile_btn.into()
    } else {
        let lbl = app
            .me
            .as_ref()
            .map(|m| m.name.clone())
            .unwrap_or_else(|| if ko { "프로필 및 설정".into() } else { "Profile & settings".into() });
        widgets::tip_bottom(pal, profile_btn, lbl)
    };
    let profile = crate::popover::popover(profile_anchor, profile_open.then(|| profile_menu(app)), Message::ShellMenu(None));

    let create = crate::popover::popover(create_btn, create_open.then(|| create_menu(app)), Message::ShellMenu(None));
    let left = row![hamburger, space().width(12), create]
        .align_y(Alignment::Center)
        .padding(Padding { left: 12.0, ..Padding::ZERO })
        .height(Length::Fixed(TOPBAR_H));
    let right = row![help, profile]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(Padding { right: 12.0, ..Padding::ZERO })
        .height(Length::Fixed(TOPBAR_H));
    let layers = stack![
        row![left, space::horizontal(), right].width(Length::Fill).height(Length::Fixed(TOPBAR_H)),
        container(search).center_x(Length::Fill).center_y(Length::Fixed(TOPBAR_H)),
    ];
    container(layers)
        .width(Length::Fill)
        .height(Length::Fixed(TOPBAR_H))
        .style(move |_| container::Style { background: Some(Background::Color(pal.nav_topbar_bg)), ..Default::default() })
        .into()
}

// ---------- 사이드바 패널 ----------

fn nav_max_chars(app: &App) -> usize {
    ((panel_w(app) - 54.0) / 7.2).clamp(12.0, 56.0) as usize
}

fn nav_item<'a>(app: &'a App, icon: Element<'a, Message>, label: String, active: bool, msg: Message, badge: Option<usize>) -> Element<'a, Message> {
    nav_item_trailing(app, icon, label, active, msg, badge, None)
}

fn nav_item_trailing<'a>(
    app: &'a App,
    icon: Element<'a, Message>,
    label: String,
    active: bool,
    msg: Message,
    badge: Option<usize>,
    trailing: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let pal = app.pal;
    let extra = if badge.is_some_and(|n| n > 0) || trailing.is_some() { 3 } else { 0 };
    let max_c = nav_max_chars(app).saturating_sub(extra);
    let mut r = row![
        container(icon).width(Length::Fixed(24.0)),
        t(ellipsize(&label, max_c), (14.0, 22.0), pal.nav_text, theme::regular()),
        space::horizontal(),
    ]
    .align_y(Alignment::Center);
    if let Some(tr) = trailing {
        r = r.push(tr);
    } else if let Some(n) = badge.filter(|n| *n > 0) {
        r = r.push(t(n.to_string(), ty::SMALL, pal.nav_text_weak, theme::regular()));
    }
    let btn = button(r.height(Length::Fill))
        .on_press(msg)
        .width(Length::Fill)
        .height(Length::Fixed(32.0))
        .padding(Padding { left: 8.0, right: 6.0, ..Padding::ZERO })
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
        });
    widgets::tip_if_truncated(pal, btn, label, max_c, iced::widget::tooltip::Position::Right)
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
        let ko = app.lang == crate::i18n::Lang::Ko;
        let open = app.shell_menu == Some(ShellMenu::WorkPlus);
        let b = button(container(Icon::Plus.view_hover(12.0, pal.nav_icon, pal.nav_icon_hover)).center(Length::Fill))
            .on_press(Message::ShellMenu(if open { None } else { Some(ShellMenu::WorkPlus) }))
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .padding(0)
            .style(ghost_style(pal, 4.0, pal.nav_icon));
        let b: Element<Message> = if open {
            b.into()
        } else {
            widgets::tip_bottom(pal, b, if ko { "프로젝트 또는 포트폴리오 추가" } else { "Add project or portfolio" })
        };
        let menu = open.then(|| {
            sm_card(
                app,
                vec![
                    sm_item(app, Icon::Clipboard, if ko { "새 프로젝트" } else { "New project" }, Message::OpenDialog(crate::dialogs::Kind::NewProject, String::new())),
                    sm_item(app, Icon::Folder, if ko { "새 포트폴리오" } else { "New portfolio" }, Message::OpenDialog(crate::dialogs::Kind::NewPortfolio, String::new())),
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

pub fn unread_cards(app: &App) -> Option<usize> {
    let items = app.inbox.as_ref()?;
    let mut seen = std::collections::HashSet::new();
    let n = items.iter().filter(|x| !x.is_read).filter(|x| seen.insert(x.work_objects.first().map(|o| o.gid.clone()).unwrap_or_else(|| x.gid.clone()))).count();
    (n > 0).then_some(n)
}

fn local_star_entry<'a>(app: &'a App, lp: &'a crate::localstore::LocalProject) -> Element<'a, Message> {
    let pal = app.pal;
    let active = matches!(&app.tab().page, Page::Project { gid, .. } if *gid == lp.gid);
    let ko = app.lang == crate::i18n::Lang::Ko;
    let hover_key = format!("local:{}", lp.gid);
    let open = app.shell_menu == Some(ShellMenu::Project(hover_key.clone()));
    let hovered = app.sidebar_hover.as_deref() == Some(hover_key.as_str());
    let trailing = (hovered || open).then(|| {
        let more = button(container(Icon::More.view_hover(14.0, pal.nav_icon, pal.nav_icon_hover)).center(Length::Fill))
            .on_press(Message::ShellMenu(if open { None } else { Some(ShellMenu::Project(hover_key.clone())) }))
            .width(Length::Fixed(22.0))
            .height(Length::Fixed(22.0))
            .padding(0)
            .style(ghost_style(pal, 4.0, pal.nav_icon));
        if open {
            more.into()
        } else {
            widgets::tip_bottom(pal, more, if ko { "더보기" } else { "More actions" })
        }
    });
    let item = nav_item_trailing(
        app,
        container(project_icon(lp.color.as_deref(), lp.icon.as_deref(), 20.0, 12.0, 6.0)).padding(Padding { left: -2.0, ..Padding::ZERO }).into(),
        format!("{} · {}", lp.name, if ko { "이 PC" } else { "PC" }),
        active,
        Message::Navigate(Page::Project { gid: lp.gid.clone(), name: lp.name.clone() }),
        None,
        trailing,
    );
    let item = mouse_area(item)
        .on_enter(Message::SidebarHover(Some(hover_key.clone())))
        .on_exit(Message::SidebarUnhover(hover_key.clone()));
    let menu = open.then(|| sm_card(app, vec![sm_item(app, Icon::PStar, if ko { "이 PC 즐겨찾기에서 빼기" } else { "Remove from starred (this PC)" }, Message::ToggleLocalStar(lp.to_ref()))], 260.0));
    crate::popover::context_area(item, menu, Message::ShellMenu(Some(ShellMenu::Project(hover_key))), Message::ShellMenu(None)).into()
}

fn project_entry<'a>(app: &'a App, p: &'a crate::ipc::ProjectRef, starred: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let active = matches!(&app.tab().page, Page::Project { gid, .. } if *gid == p.gid);
    let hover_key = format!("{}:{}", if starred { "star" } else { "work" }, p.gid);
    let open = matches!(&app.shell_menu, Some(ShellMenu::Project(g) | ShellMenu::ProjectColor(g)) if *g == p.gid) && app.shell_starred == starred;
    let hovered = app.sidebar_hover.as_deref() == Some(hover_key.as_str());
    let trailing = (hovered || open).then(|| {
        let more = button(container(Icon::More.view_hover(14.0, pal.nav_icon, pal.nav_icon_hover)).center(Length::Fill))
            .on_press(if open { Message::ShellMenu(None) } else { Message::ShellProject(p.gid.clone(), starred) })
            .width(Length::Fixed(22.0))
            .height(Length::Fixed(22.0))
            .padding(0)
            .style(ghost_style(pal, 4.0, pal.nav_icon));
        if open {
            more.into()
        } else {
            widgets::tip_bottom(pal, more, if ko { "더보기" } else { "More actions" })
        }
    });
    let item = nav_item_trailing(
        app,
        container(project_icon(p.color.as_deref(), p.icon.as_deref(), 20.0, 12.0, 6.0)).padding(Padding { left: -2.0, ..Padding::ZERO }).into(),
        p.name.clone(),
        active,
        Message::Navigate(Page::Project { gid: p.gid.clone(), name: p.name.clone() }),
        None,
        trailing,
    );
    let item = mouse_area(item)
        .on_enter(Message::SidebarHover(Some(hover_key.clone())))
        .on_exit(Message::SidebarUnhover(hover_key));
    crate::popover::context_area(item, open.then(|| project_menu(app, p, starred)), Message::ShellProject(p.gid.clone(), starred), Message::ShellMenu(None)).into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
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
        nav_item(app, icon(Icon::Clipboard), s.projects.into(), *page == Page::Projects, Message::Navigate(Page::Projects), None),
        nav_item(app, icon(Icon::Folder), s.portfolios.into(), *page == Page::Portfolios, Message::Navigate(Page::Portfolios), None),
        space().height(12),
        group_header(app, "nav:starred", s.starred, false),
    ];
    if !app.collapsed.contains("nav:starred") {
        for p in &app.sidebar.favorites {
            col = col.push(project_entry(app, p, true));
        }
        for lp in app.local.starred.iter().filter(|lp| !app.sidebar.favorites.iter().any(|p| p.gid == lp.gid)) {
            col = col.push(local_star_entry(app, lp));
        }
    }
    col = col.push(space().height(12));
    col = col.push(group_header(app, "nav:work", s.work, true));
    if !app.collapsed.contains("nav:work") {
        for p in app.local.ordered(&app.sidebar.projects, |p| p.gid.as_str()) {
            col = col.push(project_entry(app, p, false));
        }
    }
    if !app.sidebar.portfolios.is_empty() {
        col = col.push(space().height(12));
        col = col.push(group_header(app, "nav:portfolios", s.portfolios, false));
        if !app.collapsed.contains("nav:portfolios") {
            for pf in &app.sidebar.portfolios {
                let active = matches!(page, Page::Portfolio { gid, .. } if *gid == pf.gid);
                col = col.push(nav_item(
                    app,
                    container(project_icon(pf.color.as_deref(), Some("folder"), 20.0, 12.0, 6.0)).padding(Padding { left: -2.0, ..Padding::ZERO }).into(),
                    pf.name.clone(),
                    active,
                    Message::Navigate(Page::Portfolio { gid: pf.gid.clone(), name: pf.name.clone() }),
                    None,
                ));
            }
        }
    }
    if !app.sidebar.teams.is_empty() {
        col = col.push(space().height(12));
        col = col.push(group_header(app, "nav:teams", if ko { "팀" } else { "Teams" }, false));
        if !app.collapsed.contains("nav:teams") {
            for tm in &app.sidebar.teams {
                let active = matches!(page, Page::Team { gid, .. } if *gid == tm.gid);
                col = col.push(nav_item(
                    app,
                    icon(Icon::Users),
                    tm.name.clone(),
                    active,
                    Message::Navigate(Page::Team { gid: tm.gid.clone(), name: tm.name.clone() }),
                    None,
                ));
            }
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
    // 인앱 전체화면 패널 토글 시 태스크 패널이 본문 전체를 채운다
    let content: Element<Message> = if app.pane_fullscreen
        && let Some(gid) = &app.tab().pane
    {
        container(crate::pane::view(app, gid)).width(Length::Fill).height(Length::Fill).into()
    } else if app.tab().page == Page::Inbox {
        // 웹 수신함: 태스크 패널이 열려도 "Inbox" 헤더와 탭이 상단 전체 폭을 차지해 반화면 겹침을 없앤다
        let mut body = row![container(crate::pages::inbox_body(app)).width(Length::Fill).height(Length::Fill)].height(Length::Fill);
        if let Some(gid) = &app.tab().pane {
            body = body
                .push(widgets::vline(pal.border, 10_000.0))
                .push(container(crate::pane::view(app, gid)).width(Length::Fixed(pane_w(app))));
        }
        column![crate::pages::inbox_header(app), body].into()
    } else {
        let page: Element<Message> = match &app.tab().page {
            Page::Home => crate::pages::home(app),
            Page::MyTasks => crate::pages::my_tasks(app),
            Page::Projects => crate::pages::projects(app),
            Page::Project { gid, name } => crate::pages::project(app, gid, name),
            Page::Portfolios => crate::pages::portfolios(app),
            Page::Portfolio { gid, name } => crate::pages::portfolio(app, gid, name),
            Page::Team { gid, name } => crate::pages::team(app, gid, name),
            Page::Profile { gid, name } => crate::pages::profile(app, gid, name),
            Page::Search { title, query, created_by_me } => crate::pages::search(app, title, query, *created_by_me),
            Page::Inbox => unreachable!(),
        };
        let mut split = row![container(page).width(Length::Fill).height(Length::Fill)].height(Length::Fill);
        if let Some(gid) = &app.tab().pane {
            split = split
                .push(widgets::vline(pal.border, 10_000.0))
                .push(container(crate::pane::view(app, gid)).width(Length::Fixed(pane_w(app))));
        }
        split.into()
    };
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style { background: Some(Background::Color(pal.nav_body_bg)), ..Default::default() })
        .into()
}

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

// ---------- 셸 메뉴 ----------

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

fn create_menu(app: &App) -> Element<'_, Message> {
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    sm_card(
        app,
        vec![
            sm_item(app, Icon::CheckCircle, l("Task", "작업"), Message::Create),
            sm_item(app, Icon::Clipboard, l("Project", "프로젝트"), Message::OpenDialog(crate::dialogs::Kind::NewProject, String::new())),
            sm_item(app, Icon::Comment2, l("Page", "페이지"), web("0/home")),
            sm_item(app, Icon::Comment, l("Message", "메시지"), web("0/home")),
            sm_item(app, Icon::Users, l("Team", "팀"), Message::OpenDialog(crate::dialogs::Kind::NewTeam, String::new())),
            sm_item(app, Icon::Folder, l("Portfolio", "포트폴리오"), Message::OpenDialog(crate::dialogs::Kind::NewPortfolio, String::new())),
            sm_item(app, Icon::Triangle, l("Goal", "목표"), Message::OpenDialog(crate::dialogs::Kind::NewGoal, String::new())),
            sm_item(app, Icon::ModeAgents, l("AI Teammate", "AI 팀원"), web("0/ai")),
            sm_item(app, Icon::List, l("Table", "표"), web("0/home")),
            container(widgets::divider(app.pal.border)).padding([4, 0]).into(),
            sm_item(app, Icon::UserPlus, l("Invite", "초대"), Message::OpenDialog(crate::dialogs::Kind::Invite, String::new())),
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
            sm_item(app, Icon::List, l("Keyboard shortcuts", "키보드 단축키"), Message::ToggleShortcuts(true)),
        ],
        240.0,
    )
}

fn profile_menu(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    let (name, email, gid) = app.me.as_ref().map(|m| (m.name.clone(), m.email.clone(), m.gid.clone())).unwrap_or_default();
    let profile_msg = if !gid.is_empty() {
        Message::Navigate(Page::Profile { gid: gid.clone(), name: name.clone() })
    } else {
        web("0/home")
    };
    let mut items: Vec<Element<Message>> = vec![
        container(column![t(name, (14.0, 20.0), pal.text, theme::medium()), t(email, ty::SMALL, pal.text_weak, theme::regular())].spacing(2)).padding([6, 10]).into(),
        container(widgets::divider(pal.border)).padding([4, 0]).into(),
    ];
    // 워크스페이스가 2개 이상이면 전환 메뉴 표시
    if let Some(me) = &app.me
        && me.workspaces.len() > 1
    {
        let cur_ws = app.workspace();
        for ws in &me.workspaces {
            let active = ws.gid == cur_ws;
            items.push(
                button(
                    row![
                        container(if active { Element::from(Icon::Check.view(12.0, pal.primary_text)) } else { space().width(12).into() }).width(Length::Fixed(14.0)),
                        t(ellipsize(&ws.name, 24), (14.0, 20.0), pal.text, if active { theme::medium() } else { theme::regular() }),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .height(Length::Fill),
                )
                .on_press(Message::SwitchWorkspace(ws.gid.clone()))
                .width(Length::Fill)
                .height(Length::Fixed(32.0))
                .padding([0, 10])
                .style(ghost_style(pal, 6.0, pal.text))
                .into(),
            );
        }
        items.push(container(widgets::divider(pal.border)).padding([4, 0]).into());
    }
    items.push(sm_item(app, Icon::Clock, l("Set out of office", "부재 설정"), web(&format!("0/profile/{gid}"))));
    items.push(sm_item(app, Icon::Building, l("My organization", "내 조직"), web("0/admin")));
    items.push(sm_item(app, Icon::UserPlus, l("Invite people", "사용자 초대"), Message::OpenDialog(crate::dialogs::Kind::Invite, String::new())));
    items.push(container(widgets::divider(pal.border)).padding([4, 0]).into());
    items.push(sm_item(app, Icon::Person, l("Profile", "프로필"), profile_msg));
    items.push(sm_item(app, Icon::Customize, l("Settings", "설정"), Message::ToggleSettings(true)));
    items.push(sm_item(app, Icon::Open, l("Web settings", "웹 설정 열기"), web("0/settings")));
    sm_card(app, items, 260.0)
}

/// 사이드바 프로젝트 우클릭: 색 + 아이콘 모두 지원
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
        let icon_names = ["list", "board", "timeline", "calendar", "rocket", "people", "graph", "star", "bug", "light_bulb", "globe", "gear", "notebook", "computer", "check", "target", "megaphone", "chat_bubbles", "briefcase", "mountain_flag", "puzzle", "presentation", "ticket", "coins"];
        let mut icons = column![].spacing(6);
        for chunk in icon_names.chunks(6) {
            let mut r = row![].spacing(6);
            for n in chunk {
                r = r.push(button(project_icon(p.color.as_deref(), Some(n), 22.0, 13.0, 5.0)).on_press(Message::ProjectIcon(p.gid.clone(), n.to_string())).padding(2).style(ghost_style(pal, 4.0, pal.text)));
            }
            icons = icons.push(r);
        }
        return container(column![t(l("Set color", "색 설정"), ty::SMALL, pal.text_weak, theme::regular()), grid, t(l("Set icon", "아이콘 설정"), ty::SMALL, pal.text_weak, theme::regular()), icons].spacing(8).padding(8))
            .style(widgets::menu_style(pal))
            .into();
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

// ---------- 인앱 설정 · 단축키 모달 ----------

fn modal_shell<'a>(app: &'a App, title: &'a str, width: f32, close: Message, body: Element<'a, Message>) -> Element<'a, Message> {
    let pal = app.pal;
    let header = row![t(title, (20.0, 28.0), pal.text, theme::regular()), space::horizontal(), widgets::icon_button(pal, Icon::Close, 20.0, 32.0, close.clone())]
        .align_y(Alignment::Center)
        .padding([16, 24]);
    let card = container(column![header, widgets::divider(pal.border), container(body).padding([16, 24])])
        .width(Length::Fixed(width))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border { radius: 8.0.into(), ..Border::default() },
            shadow: Shadow { color: Color::from_rgba8(0, 0, 0, 0.2), offset: Vector::new(0.0, 8.0), blur_radius: 24.0 },
            ..Default::default()
        });
    stack![
        mouse_area(container(space()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba8(0, 0, 0, 0.3))),
            ..Default::default()
        }))
        .on_press(close),
        container(mouse_area(card).on_press(Message::Noop)).center(Length::Fill),
    ]
    .into()
}

fn settings_modal(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    let choice = |label: &'static str, on: bool, msg: Message| -> Element<'_, Message> {
        button(t(label, ty::SMALL, if on { pal.primary_text } else { pal.text }, if on { theme::medium() } else { theme::regular() }))
            .on_press(msg)
            .padding([6, 12])
            .style(move |_, st| button::Style {
                background: Some(Background::Color(if on { pal.selected_bg } else if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg })),
                border: Border { radius: 6.0.into(), width: 1.0, color: if on { pal.primary_bg } else { pal.border_strong } },
                ..Default::default()
            })
            .into()
    };
    let th = app.local.theme_override.as_deref();
    let lg = app.local.lang_override.as_deref();
    let body = column![
        t(l("Appearance", "테마"), ty::SMALL, pal.text_weak, theme::medium()),
        row![
            choice(l("System", "시스템 기본"), th.is_none(), Message::SetThemeOverride(None)),
            choice(l("Light", "라이트"), th == Some("light"), Message::SetThemeOverride(Some("light".into()))),
            choice(l("Dark", "다크"), th == Some("dark"), Message::SetThemeOverride(Some("dark".into()))),
        ]
        .spacing(8),
        space().height(4),
        t(l("Language", "언어"), ty::SMALL, pal.text_weak, theme::medium()),
        row![
            choice(l("System", "시스템 기본"), lg.is_none(), Message::SetLangOverride(None)),
            choice("한국어", lg == Some("ko"), Message::SetLangOverride(Some("ko".into()))),
            choice("English", lg == Some("en"), Message::SetLangOverride(Some("en".into()))),
        ]
        .spacing(8),
        space().height(8),
        widgets::divider(pal.border),
        row![
            button(t(l("Keyboard shortcuts", "키보드 단축키 보기"), ty::SMALL, pal.primary_text, theme::regular()))
                .on_press(Message::ToggleShortcuts(true))
                .padding([4, 8])
                .style(ghost_style(pal, 6.0, pal.primary_text)),
            space::horizontal(),
            button(t(l("Open web settings", "웹 설정 열기"), ty::SMALL, pal.text_weak, theme::regular()))
                .on_press(web("0/settings"))
                .padding([4, 8])
                .style(ghost_style(pal, 6.0, pal.text_weak)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(10);
    modal_shell(app, l("Settings", "설정"), 460.0, Message::ToggleSettings(false), body.into())
}

fn shortcuts_modal(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    let rows: [(&str, &str); 18] = [
        ("Ctrl + K / Ctrl + F", l("Quick search", "빠른 검색")),
        ("Ctrl + /", l("Keyboard shortcuts", "키보드 단축키")),
        ("Ctrl + R", l("Refresh (bypass cache)", "새로고침 (캐시 우회)")),
        ("Ctrl + T / Ctrl + W", l("New tab / Close tab", "새 탭 / 탭 닫기")),
        ("Ctrl + [ / Ctrl + ]", l("Back / Forward", "뒤로 / 앞으로")),
        ("Ctrl + Enter", l("Mark task complete", "작업 완료 토글")),
        ("Ctrl + ↑ / ↓", l("Move task up / down", "작업 위/아래 이동")),
        ("Tab + Q", l("Create task", "새 작업 만들기")),
        ("Tab + A / Tab + M", l("Assign / Assign to me", "담당자 지정 / 나에게 배정")),
        ("Tab + D", l("Set due date", "마감일 지정")),
        ("Tab + S / Tab + P / Tab + T", l("Add subtask / project / tag", "하위 작업 / 프로젝트 / 태그 추가")),
        ("Tab + C / Tab + R", l("Focus comment / description", "댓글 / 설명으로 이동")),
        ("Tab + X", l("Toggle fullscreen task pane", "작업 패널 전체화면 토글")),
        ("Tab + H / Z / I", l("Home / My tasks / Inbox", "홈 / 내 작업 / 수신함")),
        ("Tab + O", l("Toggle sidebar", "사이드바 토글")),
        ("J / K · A / S / D · W / E / U", l("Inbox: move / tabs / bookmark / archive / unread", "수신함: 이동 / 탭 / 북마크 / 보관 / 안 읽음")),
        ("Ctrl + B / I / U / K", l("Bold / Italic / Underline / Link", "굵게 / 기울임 / 밑줄 / 링크")),
        ("Ctrl + Shift + X / M / H", l("Strikethrough / Inline code / Highlight", "취소선 / 인라인 코드 / 강조")),
    ];
    let mut list = column![].spacing(6);
    for (k, desc) in rows {
        list = list.push(
            row![
                t(desc, ty::BODY, pal.text, theme::regular()),
                space::horizontal(),
                container(t(k, ty::SMALL, pal.text_weak, theme::mono()))
                    .padding([2, 6])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(pal.bg_medium)),
                        border: Border { radius: 4.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
            ]
            .align_y(Alignment::Center),
        );
    }
    modal_shell(
        app,
        l("Keyboard shortcuts", "키보드 단축키"),
        520.0,
        Message::ToggleShortcuts(false),
        container(scrollable(list).direction(thin_scrollbar()).style(scroll_style(pal))).max_height(460.0).into(),
    )
}

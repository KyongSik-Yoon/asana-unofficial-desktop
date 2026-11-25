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
    let add_view_url = tabs
        .iter()
        .find_map(|(_, t)| match t {
            TabTarget::Browser(u) => Some(u.rsplit_once('/').map(|(b, _)| b.to_string()).unwrap_or_else(|| u.clone())),
            TabTarget::Mode(_) => None,
        })
        .unwrap_or_else(|| "https://app.asana.com/0/home".into());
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
    // 웹 "+"(보기 추가)는 브라우저로
    r = r.push(widgets::icon_button(pal, Icon::Plus, 16.0, 28.0, Message::OpenUrl(add_view_url)));
    r.into()
}

fn menu_item<'a>(app: &'a App, icon: Icon, label: &'a str, msg: Message, danger: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let fg = if danger { pal.danger_text } else { pal.text };
    button(row![icon.view(16.0, if danger { pal.danger_text } else { pal.icon }), t(label, ty::BODY, fg, theme::regular())].spacing(10).align_y(Alignment::Center).height(Length::Fill))
        .on_press(msg)
        .width(Length::Fill)
        .height(Length::Fixed(32.0))
        .padding([0, 10])
        .style(widgets::ghost_style(pal, 6.0, fg))
        .into()
}

/// 웹 프로젝트 제목 ▾(2026-11-24 실측). 색·링크 복사·보관·삭제는 앱에서, 나머지(설정·권한·복제·템플릿·포트폴리오·표·가져오기·
/// 내보내기·아이콘)는 공개 API 가 없거나 웹 대화상자라 브라우저로.
fn project_menu<'a>(app: &'a App, gid: &'a str, url: String) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    let web = || Message::OpenUrl(url.clone());
    let sep = || -> Element<'a, Message> { container(widgets::divider(pal.border)).padding([4, 0]).into() };
    let body: Element<Message> = match app.header_menu {
        Some(1) => {
            // 색 고르기: Asana 프로젝트 색 18가지 + 없음
            let mut grid = column![].spacing(6);
            let names = ["dark-red", "dark-orange", "light-orange", "dark-brown", "light-green", "dark-green", "light-teal", "dark-teal", "light-blue", "dark-blue", "light-purple", "dark-purple", "light-pink", "dark-pink", "light-red", "light-warm-gray", "dark-warm-gray", "none"];
            for chunk in names.chunks(6) {
                let mut r = row![].spacing(6);
                for c in chunk {
                    r = r.push(button(widgets::swatch(Some(c), 20.0, 4.0)).on_press(Message::ProjectColor(gid.to_string(), c.to_string())).padding(2).style(widgets::ghost_style(pal, 4.0, pal.text)));
                }
                grid = grid.push(r);
            }
            // 아이콘(Asana 프로젝트 아이콘 이름)
            let color = app.projects.get(gid).and_then(|p| p.color.clone());
            let mut icons = column![].spacing(6);
            let names = ["list", "board", "timeline", "calendar", "rocket", "people", "graph", "star", "bug", "light_bulb", "globe", "gear", "notebook", "computer", "check", "target", "megaphone", "chat_bubbles", "briefcase", "mountain_flag", "puzzle", "presentation", "ticket", "coins"];
            for chunk in names.chunks(6) {
                let mut r = row![].spacing(6);
                for n in chunk {
                    r = r.push(button(crate::shell::project_icon(color.as_deref(), Some(n), 24.0, 14.0, 5.0)).on_press(Message::ProjectIcon(gid.to_string(), n.to_string())).padding(2).style(widgets::ghost_style(pal, 4.0, pal.text)));
                }
                icons = icons.push(r);
            }
            column![t(l("Set color", "색 설정"), ty::SMALL, pal.text_weak, theme::regular()), grid, t(l("Set icon", "아이콘 설정"), ty::SMALL, pal.text_weak, theme::regular()), icons].spacing(8).padding(8).into()
        }
        // Export or sync ›: CSV·인쇄는 앱에서(지금 보이는 목록), 시트 동기화 등은 브라우저
        Some(3) => column![
            menu_item(app, Icon::List, l("CSV", "CSV 로 저장"), Message::ExportCsv, false),
            menu_item(app, Icon::Clipboard, l("Print", "인쇄"), Message::PrintList, false),
            menu_item(app, Icon::Open, l("Sync to sheets & more", "시트 동기화 등(브라우저)"), web(), false),
        ]
        .padding(4)
        .into(),
        Some(2) => column![
            t(l("Delete project?", "프로젝트를 삭제할까요?"), ty::LARGE, pal.text, theme::medium()),
            t(l("Unassigned tasks that are only in this project are deleted too.", "이 프로젝트에만 있는 담당자 없는 작업도 함께 삭제됩니다."), ty::SMALL, pal.text_weak, theme::regular()),
            row![
                space::horizontal(),
                button(t(l("Cancel", "취소"), ty::BODY, pal.text, theme::regular())).on_press(Message::HeaderMenu(false)).padding([4, 10]).style(widgets::secondary_style(pal)),
                button(t(l("Delete", "삭제"), ty::BODY, iced::Color::WHITE, theme::medium()))
                    .on_press(Message::DeleteProject(gid.to_string()))
                    .padding([4, 10])
                    .style(move |_, _| button::Style { background: Some(Background::Color(pal.danger_text)), border: Border { radius: 6.0.into(), ..Border::default() }, ..Default::default() }),
            ]
            .spacing(8),
        ]
        .spacing(8)
        .padding(12)
        .into(),
        _ => column![
            menu_item(app, Icon::Customize, l("Edit project settings", "프로젝트 설정 편집"), Message::OpenDialog(crate::dialogs::Kind::Settings, gid.to_string()), false),
            menu_item(app, Icon::Lock, l("Manage project permissions", "프로젝트 권한 관리"), Message::OpenDialog(crate::dialogs::Kind::Members, gid.to_string()), false),
            menu_item(app, Icon::Square, l("Set color & icon", "색과 아이콘 설정"), Message::HeaderSub(1), false),
            sep(),
            menu_item(app, Icon::Link, l("Copy project link", "프로젝트 링크 복사"), Message::CopyLink, false),
            menu_item(app, Icon::Copy, l("Duplicate", "복제"), Message::OpenDialog(crate::dialogs::Kind::Duplicate, gid.to_string()), false),
            menu_item(app, Icon::Clipboard, l("Save as template", "템플릿으로 저장"), Message::OpenDialog(crate::dialogs::Kind::Template, gid.to_string()), false),
            menu_item(app, Icon::Portfolio, l("Add to portfolio", "포트폴리오에 추가"), Message::OpenDialog(crate::dialogs::Kind::Portfolio, gid.to_string()), false),
            menu_item(app, Icon::List, l("Create table from project", "프로젝트로 표 만들기"), web(), false),
            sep(),
            menu_item(app, Icon::Open, l("Import", "가져오기"), web(), false),
            menu_item(app, Icon::Open, l("Export or sync", "내보내기·동기화"), Message::HeaderSub(3), false),
            sep(),
            menu_item(app, Icon::Folder, l("Archive", "보관"), Message::ArchiveProject(gid.to_string()), false),
            menu_item(app, Icon::Trash, l("Delete project", "프로젝트 삭제"), Message::HeaderSub(2), true),
        ]
        .padding(4)
        .into(),
    };
    container(body).width(Length::Fixed(280.0)).style(widgets::menu_style(pal)).into()
}

/// 내 작업 제목 ▾(웹 실측): Add tasks via AI · Add tasks via email · Sync/Export › — 모두 공개 API 가 없어 브라우저로
fn my_tasks_menu<'a>(app: &'a App, url: String) -> Element<'a, Message> {
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    container(
        column![
            menu_item(app, Icon::ModeAgents, l("Add tasks via AI", "AI 로 작업 추가"), Message::OpenUrl(url.clone()), false),
            menu_item(app, Icon::Comment2, l("Add tasks via email", "이메일로 작업 추가"), Message::OpenUrl(url.clone()), false),
            menu_item(app, Icon::List, l("Export CSV", "CSV 로 저장"), Message::ExportCsv, false),
            menu_item(app, Icon::Clipboard, l("Print", "인쇄"), Message::PrintList, false),
            menu_item(app, Icon::Refresh, l("Sync/Export", "동기화·내보내기"), Message::OpenUrl(url), false),
        ]
        .padding(4),
    )
        .width(Length::Fixed(240.0))
        .style(widgets::menu_style(app.pal))
        .into()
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
fn page_header<'a>(app: &'a App, icon: Element<'a, Message>, title: String, tabs: Option<Element<'a, Message>>, link: Option<String>, project: Option<&'a str>) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    // 웹: 제목 ▾ = 프로젝트 메뉴, ☆ 즐겨찾기, "Set status"(둘은 공개 API 가 없어 브라우저)
    let open = app.header_menu.is_some();
    let caret = widgets::icon_button(pal, Icon::ChevronDown, 16.0, 24.0, Message::HeaderMenu(!open));
    let caret: Element<Message> = match (project, link.clone()) {
        (Some(gid), Some(url)) => crate::popover::popover(caret, open.then(|| project_menu(app, gid, url)), Message::HeaderMenu(false)).into(),
        (_, Some(url)) => crate::popover::popover(caret, open.then(|| my_tasks_menu(app, url)), Message::HeaderMenu(false)).into(),
        _ => Icon::ChevronDown.view(16.0, pal.icon).into(),
    };
    let mut title_row = row![icon, t(title.clone(), ty::H5, pal.text, theme::medium()), caret]
        .spacing(12)
        .align_y(Alignment::Center)
        .height(Length::Fixed(28.0));
    if let (Some(_), Some(url)) = (project, link.clone()) {
        // ☆: Asana 즐겨찾기면 채운 별(해제는 브라우저 — API 없음), 아니면 이 PC 즐겨찾기 토글
        let gid0 = project.unwrap_or_default();
        let fav = app.sidebar.favorites.iter().any(|p| p.gid == gid0);
        let local = app.local.is_starred(gid0);
        let pref = app.projects.get(gid0).map(|p| crate::ipc::ProjectRef { gid: p.gid.clone(), name: p.name.clone(), color: p.color.clone(), icon: p.icon.clone() }).unwrap_or_else(|| crate::ipc::ProjectRef { gid: gid0.to_string(), name: title.clone(), ..Default::default() });
        let star_msg = if fav { Message::OpenUrl(url.clone()) } else { Message::ToggleLocalStar(pref) };
        title_row = title_row.push(
            button(container(Icon::PStar.view(14.0, if fav || local { pal.warning_text } else { pal.icon })).center(Length::Fill))
                .on_press(star_msg)
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(widgets::ghost_style(pal, 6.0, pal.icon)),
        );
        // 웹: 상태가 있으면 "● On track" 칩, 없으면 "Set status" — 누르면 상태 업데이트 대화상자
        let gid = project.unwrap_or_default().to_string();
        let status = app.projects.get(&gid).and_then(|p| p.status.clone());
        let (dot, label) = match &status {
            Some(st) => (crate::dialogs::status_color(app, &st.status_type), crate::dialogs::status_label(app, &st.status_type)),
            None => (pal.text_weak, if ko { "상태 설정" } else { "Set status" }),
        };
        let _ = url;
        title_row = title_row.push(
            button(row![container(space()).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)).style(move |_| container::Style { background: Some(Background::Color(dot)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() }), t(label, ty::SMALL, if status.is_some() { pal.text } else { pal.text_weak }, theme::regular())].spacing(6).align_y(Alignment::Center))
                .on_press(Message::OpenDialog(crate::dialogs::Kind::Status, gid))
                .padding([2, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
        );
    }
    if let Some(url) = link {
        title_row = title_row.push(space::horizontal());
        // 프로젝트 Share → 공유 대화상자(멤버·공개 범위), 내 작업은 브라우저
        let share = match project {
            Some(g) => Message::OpenDialog(crate::dialogs::Kind::Members, g.to_string()),
            None => Message::OpenUrl(url.clone()),
        };
        title_row = title_row.push(small_button(app, Icon::Share, app.s.share, share));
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
        crate::popover::popover(
        button(container(Icon::ChevronDown.view(12.0, Color::WHITE)).center(Length::Fill))
            .on_press(Message::ViewMenu(if app.view_menu == Some(crate::viewopts::Menu::AddTask) { None } else { Some(crate::viewopts::Menu::AddTask) }))
            .width(Length::Fixed(22.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(move |th, st| {
                let mut b = widgets::primary_style(pal)(th, st);
                b.border.radius = iced::border::Radius { top_left: 0.0, bottom_left: 0.0, top_right: 6.0, bottom_right: 6.0 };
                b
            }),
            crate::toolbar::add_task_menu(app),
            Message::ViewMenu(None),
        ),
    ];
    row![
        add,
        space::horizontal(),
        crate::toolbar::tools(app),
        container(widgets::vline(pal.border_strong, 16.0)).padding([0, 4]),
        crate::toolbar::options(app),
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
            (s.calendar, TabTarget::Mode(ListMode::Calendar)),
            (s.dashboard, TabTarget::Mode(ListMode::Dashboard)),
            (s.knowledge, TabTarget::Browser(format!("{base}/knowledge"))),
        ],
    );
    let body: Element<Message> = match &app.my_tasks {
        Some(l) => column![toolbar(app), list::view(app, l, Kind::MyTasks)].into(),
        None => loading(app),
    };
    column![page_header(app, icon, s.my_tasks.into(), Some(tabs), Some(base.clone()), None), body].into()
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
            (s.timeline, TabTarget::Mode(ListMode::Timeline)),
            (s.dashboard, TabTarget::Mode(ListMode::Dashboard)),
            (s.calendar, TabTarget::Mode(ListMode::Calendar)),
            (s.messages, TabTarget::Browser(format!("{base}/messages"))),
            (s.knowledge, TabTarget::Browser(format!("{base}/knowledge"))),
        ],
    );
    let body: Element<Message> = match data {
        Some(l) => column![toolbar(app), list::view(app, l, Kind::Project)].into(),
        None => loading(app),
    };
    let title = if name.is_empty() { data.map(|d| d.name.clone()).unwrap_or_default() } else { name.to_string() };
    column![page_header(app, icon, title, Some(tabs), Some(base.clone()), Some(gid)), body].into()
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
            pill(s.activity, !app.inbox_view.mentioned_tab && app.inbox_view.local_tab.is_none(), Message::InboxTab(false)),
            // 북마크·보관함은 공개 API 가 없어 이 PC 에만 저장한다(웹과 동기화 안 됨), @Mentioned 는 받아 둔 알림에서 거른다
            pill(s.bookmarks, app.inbox_view.local_tab == Some(1), Message::InboxLocalTab(Some(1))),
            pill(s.archive, app.inbox_view.local_tab == Some(2), Message::InboxLocalTab(Some(2))),
            pill(s.mentioned, app.inbox_view.mentioned_tab, Message::InboxTab(true)),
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
    let toolbar = crate::inbox::toolbar(app);
    let body: Element<Message> = match &app.inbox {
        None => loading(app),
        Some(items) if items.is_empty() => container(t(s.inbox_empty, ty::LARGE, pal.text_weak, theme::regular())).center(Length::Fill).into(),
        Some(items) => {
            let mut col = column![];
            let mut last_group = String::new();
            let me = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
            if app.inbox_view.local_tab.is_some() {
                let ko = app.lang == crate::i18n::Lang::Ko;
                col = col.push(
                    container(t(if ko { "이 PC 에만 저장된 목록입니다 — 웹·다른 기기의 북마크·보관함과 다를 수 있습니다." } else { "Saved on this PC only — may differ from bookmarks/archive on the web." }, ty::SMALL, pal.text_weak, theme::regular()))
                        .center_x(Length::Fill)
                        .padding([8, 0]),
                );
            }
            for n in crate::inbox::visible_local(&app.inbox_view, items, me, &app.local) {
                let group = dates::day_group(&n.created_at, app.lang);
                if group != last_group {
                    col = col.push(
                        container(container(t(group.clone(), (14.0, 20.0), pal.text, theme::medium())).width(Length::Fill).max_width(800.0))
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
            t(if app.inbox_view.expand { n.story_text.trim().to_string() } else { ellipsize(n.story_text.trim(), 220) }, (14.0, 22.0), pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
        ]
        .spacing(4)
        .into()
    } else {
        let rest = crate::i18n::activity(app.lang, n.story_text.strip_prefix(who_name).unwrap_or(&n.story_text).trim());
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
    // 웹: 카드에 마우스를 올리면 북마크·보관(✓). 이 PC 에만 저장된다.
    if let Some(o) = obj.filter(|_| app.hovered.as_deref() == Some(n.gid.as_str())) {
        let ko = app.lang == crate::i18n::Lang::Ko;
        let marked = app.local.bookmarks.contains(&n.gid);
        let archived = app.local.archived.contains(&n.gid);
        head = head.push(
            button(row![Icon::PStar.view(12.0, if marked { pal.primary_text } else { pal.icon }), t(if ko { "북마크" } else { "Bookmark" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
                .on_press(Message::BookmarkCard(o.gid.clone()))
                .padding([2, 6])
                .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
        );
        head = head.push(
            button(row![Icon::Check.view(12.0, pal.icon), t(if archived { if ko { "보관 해제" } else { "Unarchive" } } else if ko { "보관" } else { "Archive" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
                .on_press(Message::ArchiveCard(o.gid.clone()))
                .padding([2, 6])
                .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
        );
    }
    if !n.is_read {
        head = head.push(container(space()).width(Length::Fixed(12.0)).height(Length::Fixed(12.0)).style(move |_| container::Style {
            background: Some(Background::Color(pal.primary_bg_hover)),
            border: Border { radius: 6.0.into(), ..Border::default() },
            ..Default::default()
        }));
    }
    // 간단히(Compact): 제목 줄 아래 한 줄 요약만
    // 웹: 제목 위에 작은 "■ 프로젝트 이름"
    let head: Element<Message> = match &n.project {
        Some(p) => column![
            row![widgets::swatch(p.color.as_deref(), 8.0, 2.0), t(ellipsize(&p.name, 60), ty::SMALL, pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center),
            head
        ]
        .spacing(4)
        .into(),
        None => head.into(),
    };
    let content: Element<Message> = if app.inbox_view.compact {
        let line = format!("{who_name} · {}", ellipsize(n.story_text.trim(), 90));
        column![head, t(line, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).width(Length::Fill).max_width(800.0).into()
    } else {
        column![head, row![avatar, activity].spacing(12).align_y(Alignment::Start)].spacing(16).width(Length::Fill).max_width(800.0).into()
    };
    let pad = if app.inbox_view.compact { 10 } else { 20 };
    let target = obj.filter(|o| o.resource_type == "task").map(|o| Message::OpenNotification(o.gid.clone()));
    let mut b = button(container(content).center_x(Length::Fill).padding([pad, 0]))
        .width(Length::Fill)
        .padding(0)
        .style(row_style(pal.bg_hover, None));
    if let Some(m) = target {
        b = b.on_press(m);
    }
    iced::widget::mouse_area(b).on_enter(Message::Hover(Some(n.gid.clone()))).on_exit(Message::Hover(None)).into()
}

// ---------- 홈 (웹 실측: 1200 폭 가운데, My tasks 위젯 전체 폭 400, 아래 2열 위젯) ----------

fn greeting(app: &App) -> String {
    use chrono::Timelike;
    let h = chrono::Local::now().hour();
    let s = app.s;
    let g = if h < 12 { s.morning } else if h < 18 { s.afternoon } else { s.evening };
    let name = app.me.as_ref().map(|m| m.name.split_whitespace().next().unwrap_or("").to_string()).unwrap_or_default();
    if app.lang == crate::i18n::Lang::Ko { format!("{g}, {name}님") } else { format!("{g}, {name}") }
}

fn widget<'a>(app: &'a App, header: Element<'a, Message>, body: Element<'a, Message>, height: f32) -> Element<'a, Message> {
    let pal = app.pal;
    container(column![header, body].spacing(8))
        .padding(Padding { top: 24.0, left: 24.0, right: 24.0, bottom: 16.0 })
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border_strong },
            ..Default::default()
        })
        .into()
}

fn home_item<'a>(app: &'a App, checked: bool, label: &'a str, msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    button(
        row![container(if checked { Element::from(Icon::Check.view(12.0, pal.text)) } else { space().width(12).into() }).width(Length::Fixed(14.0)), t(label, ty::BODY, pal.text, theme::regular())]
            .spacing(8)
            .align_y(Alignment::Center)
            .height(Length::Fill),
    )
    .on_press(msg)
    .width(Length::Fill)
    .height(Length::Fixed(32.0))
    .padding([0, 10])
    .style(widgets::ghost_style(pal, 6.0, pal.text))
    .into()
}

/// 홈 위젯 ⋯(웹): 위젯별 항목 · Half size / Full size · Remove widget(웹 홈 배치라 브라우저)
fn widget_more<'a>(app: &'a App, id: u8, extra: Vec<(Icon, &'a str, Message)>) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let open = app.home_menu == Some(id);
    let idx = match id {
        0 => 0,
        2 => 1,
        _ => 2,
    };
    let half = app.home_half[idx];
    let b = widgets::icon_button(pal, Icon::More, 16.0, 28.0, Message::HomeMenu(if open { None } else { Some(id) }));
    let menu = open.then(|| {
        let mut col = column![].padding(4);
        for (icon, label, msg) in extra {
            col = col.push(menu_item(app, icon, label, msg, false));
        }
        col = col
            .push(container(widgets::divider(pal.border)).padding([4, 0]))
            .push(home_item(app, half, if ko { "절반 크기" } else { "Half size" }, Message::HomeSize(idx, true)))
            .push(home_item(app, !half, if ko { "전체 크기" } else { "Full size" }, Message::HomeSize(idx, false)))
            .push(container(widgets::divider(pal.border)).padding([4, 0]))
            .push(menu_item(app, Icon::Trash, if ko { "위젯 제거" } else { "Remove widget" }, Message::OpenUrl("https://app.asana.com/0/home".into()), true));
        container(col).width(Length::Fixed(220.0)).style(widgets::menu_style(pal)).into()
    });
    crate::popover::popover(b, menu, Message::HomeMenu(None)).into()
}

/// 홈 위젯 탭(누르면 바뀜)
fn home_tabs<'a>(app: &'a App, labels: Vec<String>) -> Element<'a, Message> {
    tab_pills(app, labels, app.home_tab, Message::HomeTab)
}

fn tab_pills<'a>(app: &'a App, labels: Vec<String>, current: usize, msg: fn(usize) -> Message) -> Element<'a, Message> {
    let pal = app.pal;
    let mut r = row![].spacing(4).align_y(Alignment::Center);
    for (i, label) in labels.into_iter().enumerate() {
        let on = i == current;
        r = r.push(
            button(t(label, (14.0, 20.0), if on { pal.selected_text } else { pal.text_weak }, theme::regular()))
                .on_press(msg(i))
                .padding([4, 8])
                .style(move |_, st| button::Style {
                    background: if on { Some(Background::Color(pal.selected_bg)) } else if matches!(st, button::Status::Hovered) { Some(Background::Color(pal.bg_hover)) } else { None },
                    border: Border { radius: 6.0.into(), ..Border::default() },
                    ..Default::default()
                }),
        );
    }
    r.into()
}

fn mini_task<'a>(app: &'a App, task: &'a TaskRow) -> Element<'a, Message> {
    let pal = app.pal;
    let mut r = row![
        list::status_mark(app, task, 16.0),
        t(ellipsize(&task.name, 90), (14.0, 20.0), pal.text, theme::regular()),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(p) = task.projects.first() {
        r = r.push(list::project_chip(app, &ellipsize(&p.name, 4), p.color.as_deref()));
    }
    r = r.push(list::due_text(app, task.due_on.as_deref()));
    column![
        button(r.height(Length::Fixed(34.0)))
            .on_press(Message::OpenTask(task.gid.clone()))
            .width(Length::Fill)
            .padding([0, 0])
            .style(row_style(pal.bg_hover, None)),
        widgets::divider(pal.border),
    ]
    .into()
}

pub fn home(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let today = dates::today();

    let stat = |icon: Icon, label: String| -> Element<'_, Message> {
        row![icon.view(12.0, pal.text_weak), t(label, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center).into()
    };
    let completed_week = app.my_tasks.as_ref().map(|l| l.tasks.iter().filter(|t| t.completed).count()).unwrap_or(0);
    let head = row![
        column![
            t(dates::home_date(app.lang, s), (14.0, 20.0), pal.text, theme::medium()),
            t(greeting(app), (32.0, 40.0), pal.text, theme::regular()),
        ]
        .spacing(4),
        space::horizontal(),
        row![
            stat(Icon::ChevronDown, if ko { "이번 주".into() } else { "My week".into() }),
            stat(Icon::Check, if ko { format!("완료한 작업 {completed_week}개") } else { format!("{completed_week} tasks completed") }),
            stat(Icon::Users, if ko { "협업자 1명".into() } else { "1 collaborator".into() }),
            button(row![Icon::Plus.view(12.0, pal.text), t(if ko { "위젯 추가" } else { "Add widgets" }, ty::SMALL, pal.text, theme::medium())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
                .on_press(Message::OpenUrl("https://app.asana.com/0/home".into()))
                .height(Length::Fixed(28.0))
                .padding([0, 8])
                .style(widgets::secondary_style(pal)),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    ]
    .align_y(Alignment::End);

    // My tasks 위젯
    let me_head = column![
        row![
            match app.me.as_ref() {
                Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0),
                None => app.empty_avatar(28.0),
            },
            button(t(s.my_tasks, ty::H5, pal.text, theme::medium())).on_press(Message::Navigate(Page::MyTasks)).padding(0).style(row_style(Color::TRANSPARENT, None)),
            Icon::Lock.view(12.0, pal.icon),
            space::horizontal(),
            widget_more(app, 0, vec![
                (Icon::Plus, if ko { "작업 생성" } else { "Create task" }, Message::Create),
                (Icon::CheckCircle, if ko { "내 작업 모두 보기" } else { "View all my tasks" }, Message::Navigate(Page::MyTasks)),
            ]),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        home_tabs(app, vec![s.upcoming.into(), s.overdue.into(), s.completed_tab.into()]),
        widgets::divider(pal.border),
        button(row![Icon::Plus.view(12.0, pal.text_weak), t(if ko { "작업 생성" } else { "Create task" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center))
            .on_press(Message::Create)
            .padding([10, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
    ]
    .spacing(8);
    let tasks_body: Element<Message> = match &app.my_tasks {
        None => loading(app),
        Some(l) => {
            // 탭: Upcoming(미완료, 마감 없음·오늘 이후) / Overdue(미완료, 마감 지남) / Completed(받아 둔 최근 완료)
            let due = |t: &TaskRow| t.due_on.as_deref().and_then(dates::parse);
            let shown: Vec<&TaskRow> = l
                .tasks
                .iter()
                .filter(|t| match app.home_tab {
                    1 => !t.completed && due(t).is_some_and(|d| d < today),
                    2 => t.completed,
                    _ => !t.completed && due(t).is_none_or(|d| d >= today),
                })
                .collect();
            let mut col = column![widgets::divider(pal.border)];
            for task in shown.into_iter().take(6) {
                col = col.push(mini_task(app, task));
            }
            col = col.push(
                button(t(if ko { "더 보기" } else { "Show more" }, ty::SMALL, pal.text_weak, theme::regular()))
                    .on_press(Message::Navigate(Page::MyTasks))
                    .padding([8, 8])
                    .style(row_style(Color::TRANSPARENT, None)),
            );
            col.into()
        }
    };

    // Projects 위젯: 2열 타일(아이콘 40 r8)
    let proj_head = row![
        t(s.projects, ty::H5, pal.text, theme::medium()),
        space().width(16),
        {
            // 웹 "Recents ▾": Recents · Starred · Recommended(추천은 API 가 없어 브라우저)
            let open = app.home_menu == Some(1);
            let label = if app.home_proj_starred { s.starred } else { s.recents };
            let b = button(row![t(label, ty::SMALL, pal.text_weak, theme::regular()), Icon::ChevronDown.view(12.0, pal.text_weak)].spacing(4).align_y(Alignment::Center))
                .on_press(Message::HomeMenu(if open { None } else { Some(1) }))
                .padding([2, 4])
                .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
            let menu = open.then(|| {
                container(
                    column![
                        home_item(app, !app.home_proj_starred, s.recents, Message::HomeProjStarred(false)),
                        home_item(app, app.home_proj_starred, s.starred, Message::HomeProjStarred(true)),
                        home_item(app, false, if ko { "추천" } else { "Recommended" }, Message::OpenUrl("https://app.asana.com/0/home".into())),
                    ]
                    .padding(4),
                )
                .width(Length::Fixed(200.0))
                .style(widgets::menu_style(pal))
                .into()
            });
            crate::popover::popover(b, menu, Message::HomeMenu(None))
        },
        space().width(24),
        button(row![Icon::List.view(12.0, pal.text_weak), t(if ko { "프로젝트 둘러보기" } else { "Browse projects" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
            .on_press(Message::OpenUrl("https://app.asana.com/0/projects".into()))
            .padding([2, 4])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
        space::horizontal(),
        widget_more(app, 2, vec![(Icon::Plus, if ko { "새 프로젝트" } else { "New project" }, Message::OpenUrl("https://app.asana.com/0/projects/new".into()))]),
    ]
    .align_y(Alignment::Center);
    let tile = |icon: Element<'static, Message>, label: String, msg: Message| -> Element<'static, Message> {
        button(row![icon, t(ellipsize(&label, 24), (14.0, 20.0), pal.text, theme::regular())].spacing(20).align_y(Alignment::Center))
            .on_press(msg)
            .width(Length::Fill)
            .padding([16, 12])
            .style(widgets::ghost_style(pal, 8.0, pal.text))
            .into()
    };
    let create_tile = container(Icon::Plus.view(16.0, pal.text_weak)).center(Length::Fixed(40.0)).style(move |_| container::Style {
        border: Border { radius: 8.0.into(), width: 1.0, color: pal.border_hover },
        ..Default::default()
    });
    let mut items: Vec<Element<Message>> = vec![tile(create_tile.into(), if ko { "프로젝트 생성".into() } else { "Create project".into() }, Message::OpenUrl("https://app.asana.com/0/projects/new".into()))];
    let mut seen = std::collections::HashSet::new();
    let starred_only = app.home_proj_starred;
    for p in app.sidebar.favorites.iter().chain(app.sidebar.projects.iter().filter(|_| !starred_only)) {
        if items.len() >= 8 || !seen.insert(p.gid.clone()) {
            continue;
        }
        items.push(tile(
            crate::shell::project_icon(p.color.as_deref(), p.icon.as_deref(), 40.0, 22.0, 8.0),
            p.name.clone(),
            Message::Navigate(Page::Project { gid: p.gid.clone(), name: p.name.clone() }),
        ));
    }
    let mut grid = column![].spacing(0);
    let mut it = items.into_iter();
    while let Some(a) = it.next() {
        let b: Element<Message> = it.next().unwrap_or_else(|| space().width(Length::Fill).into());
        grid = grid.push(row![container(a).width(Length::FillPortion(1)), container(b).width(Length::FillPortion(1))].spacing(8));
    }

    // Tasks I've assigned 위젯(웹: This week · Upcoming · Overdue · Completed, 마감일 없는 작업은 어느 탭에도 없음, 다른 사람에게 배정한 것만)
    let me_gid = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
    let week_end = {
        use chrono::Datelike;
        today + chrono::Duration::days(6 - today.weekday().num_days_from_sunday() as i64)
    };
    let mine: Vec<&TaskRow> = match &app.assigned {
        Some(Ok(v)) => v.iter().filter(|t| t.assignee.as_ref().is_some_and(|a| a.gid != me_gid)).collect(),
        _ => Vec::new(),
    };
    let due = |t: &TaskRow| t.due_on.as_deref().and_then(dates::parse);
    let bucket = |i: usize, t: &TaskRow| match i {
        0 => !t.completed && due(t).is_some_and(|d| d >= today && d <= week_end),
        1 => !t.completed && due(t).is_some_and(|d| d > week_end),
        2 => !t.completed && due(t).is_some_and(|d| d < today),
        _ => t.completed,
    };
    let counts: Vec<usize> = (0..4).map(|i| mine.iter().filter(|t| bucket(i, t)).count()).collect();
    let labels: Vec<String> = if ko {
        vec![format!("이번 주 ({})", counts[0]), format!("예정 ({})", counts[1]), format!("기한 지남 ({})", counts[2]), "완료됨".into()]
    } else {
        vec![format!("This week ({})", counts[0]), format!("Upcoming ({})", counts[1]), format!("Overdue ({})", counts[2]), "Completed".into()]
    };
    let assigned_head = column![
        row![t(if ko { "내가 배정한 작업" } else { "Tasks I've assigned" }, ty::H5, pal.text, theme::medium()), space::horizontal(), widget_more(app, 3, vec![(Icon::Plus, if ko { "작업 배정" } else { "Assign task" }, Message::Create)])].align_y(Alignment::Center),
        tab_pills(app, labels, app.assigned_tab, Message::AssignedTab),
        widgets::divider(pal.border),
    ]
    .spacing(8);
    let shown: Vec<&TaskRow> = mine.iter().copied().filter(|t| bucket(app.assigned_tab, t)).collect();
    let assigned_body: Element<Message> = if shown.is_empty() {
        container(
            column![
                container(Icon::Check.view(28.0, pal.icon)).center(Length::Fixed(52.0)).style(move |_| container::Style {
                    border: Border { radius: 26.0.into(), width: 1.5, color: pal.border_hover },
                    ..Default::default()
                }),
                t(if ko { "이번 주 마감인 배정한 작업이 여기에 표시됩니다." } else { "Tasks you assign that are due this week will show up here." }, (14.0, 20.0), pal.text_weak, theme::regular()),
                button(t(if ko { "작업 배정" } else { "Assign task" }, (14.0, 20.0), pal.text, theme::regular())).on_press(Message::Create).padding([6, 12]).style(widgets::secondary_style(pal)),
            ]
            .spacing(20)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else {
        let mut col = column![];
        for task in shown.into_iter().take(8) {
            col = col.push(mini_task(app, task));
        }
        scrollable(col).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)).into()
    };

    // 웹: 위젯마다 절반/전체 크기. 절반 위젯은 이웃 절반과 한 줄에.
    let widgets_all: Vec<Element<Message>> = vec![
        widget(app, me_head.into(), tasks_body, 400.0),
        widget(app, proj_head.into(), scrollable(grid).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)).into(), 400.0),
        widget(app, assigned_head.into(), assigned_body, 400.0),
    ];
    let mut page = column![head].spacing(16).max_width(1200);
    let mut pending: Option<Element<Message>> = None;
    for (i, w) in widgets_all.into_iter().enumerate() {
        if app.home_half[i] {
            match pending.take() {
                Some(a) => page = page.push(row![a, w].spacing(16)),
                None => pending = Some(w),
            }
        } else {
            if let Some(a) = pending.take() {
                page = page.push(row![a, space().width(Length::Fill)].spacing(16));
            }
            page = page.push(w);
        }
    }
    if let Some(a) = pending.take() {
        page = page.push(row![a, space().width(Length::Fill)].spacing(16));
    }

    scrollable(container(page).center_x(Length::Fill).padding(Padding { top: 34.0, bottom: 40.0, left: 24.0, right: 24.0 }))
        .height(Length::Fill)
        .direction(crate::shell::thin_scrollbar())
        .style(crate::shell::scroll_style(app.pal))
        .into()
}

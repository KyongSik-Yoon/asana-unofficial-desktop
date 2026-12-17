//! 페이지 본문: 홈, 내 작업, 수신함, 프로젝트(개요 포함).

use crate::dates;
use crate::icons::Icon;
use crate::ipc::TaskRow;
use crate::list::{self, Kind};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, row_style, t};
use crate::{App, ListMode, Message, Page};
use iced::widget::{button, column, container, row, scrollable, space, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow};

/// 뷰 탭 하나: (라벨, 이 앱이 그리는 모드 또는 브라우저로 넘길 URL)
enum TabTarget {
    Mode(ListMode),
    Browser(String),
}

/// 보기 탭 줄. 다 안 들어가면 뒤쪽 탭부터 "N more ▾" 메뉴로 옮긴다(지금 보는 탭은 늘 줄에 남는다).
fn view_tabs<'a>(app: &'a App, tabs: Vec<(&'a str, TabTarget)>) -> Element<'a, Message> {
    let add_view_url = tabs
        .iter()
        .find_map(|(_, t)| match t {
            TabTarget::Browser(u) => Some(u.rsplit_once('/').map(|(b, _)| b.to_string()).unwrap_or_else(|| u.clone())),
            TabTarget::Mode(_) => None,
        })
        .unwrap_or_else(|| "https://app.asana.com/0/home".into());
    let current = app.tab().mode;
    let tabs: Vec<(&'a str, bool, Message)> = tabs
        .into_iter()
        .map(|(label, target)| match target {
            TabTarget::Mode(m) => (label, m == current, Message::SetMode(m)),
            TabTarget::Browser(url) => (label, false, Message::OpenUrl(url)),
        })
        .collect();
    let active = tabs.iter().position(|(_, on, _)| *on);
    let variants = (1..=tabs.len()).rev().map(|n| {
        let shown = shown_tabs(tabs.len(), n, active);
        view_tab_row(app, &tabs, &shown, &add_view_url)
    });
    crate::fit::fit(variants.collect()).into()
}

/// 탭 `total` 개 중 줄에 남길 `n` 개. 지금 보는 탭이 밀려나면 마지막 자리와 바꾼다.
fn shown_tabs(total: usize, n: usize, active: Option<usize>) -> Vec<usize> {
    let mut shown: Vec<usize> = (0..n.min(total)).collect();
    if let (Some(a), Some(last)) = (active, shown.last_mut())
        && a > *last
    {
        *last = a;
    }
    shown
}

fn view_tab_row<'a>(app: &'a App, tabs: &[(&'a str, bool, Message)], shown: &[usize], add_view_url: &str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let mut r = row![].spacing(4).align_y(Alignment::Center);
    for &i in shown {
        let (label, active, msg) = &tabs[i];
        let active = *active;
        r = r.push(
            button(t(*label, (14.0, 20.0), if active { pal.selected_text } else { pal.text_weak }, theme::medium()))
                .on_press(msg.clone())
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
    let hidden: Vec<usize> = (0..tabs.len()).filter(|i| !shown.contains(i)).collect();
    if !hidden.is_empty() {
        use crate::viewopts::Menu;
        let open = app.view_menu == Some(Menu::MoreTabs);
        let label = if ko { format!("{}개 더", hidden.len()) } else { format!("{} more", hidden.len()) };
        let more = button(row![t(label, (14.0, 20.0), pal.text_weak, theme::medium()), Icon::ChevronDown.view(12.0, pal.icon)].spacing(4).align_y(Alignment::Center))
            .on_press(Message::ViewMenu(if open { None } else { Some(Menu::MoreTabs) }))
            .height(Length::Fixed(28.0))
            .padding([4, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak));
        let menu = open.then(|| {
            let items = hidden.iter().map(|&i| {
                let (label, _, msg) = &tabs[i];
                button(container(t(*label, ty::BODY, pal.text, theme::regular())).center_y(Length::Fill))
                    .on_press(msg.clone())
                    .width(Length::Fill)
                    .height(Length::Fixed(32.0))
                    .padding([0, 10])
                    .style(widgets::ghost_style(pal, 6.0, pal.text))
                    .into()
            });
            container(column(items).padding(4)).width(Length::Fixed(180.0)).style(widgets::menu_style(pal)).into()
        });
        r = r.push(crate::popover::popover(more, menu, Message::ViewMenu(None)));
    }
    r = r.push(widgets::tip_top(
        pal,
        widgets::icon_button(pal, Icon::Plus, 16.0, 28.0, Message::OpenUrl(add_view_url.to_string())),
        if ko { "탭 추가" } else { "Add tab" },
    ));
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

/// 웹 프로젝트 제목 ▾(2026-11-24 실측).
fn project_menu<'a>(app: &'a App, gid: &'a str, url: String) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let l = |en: &'static str, k: &'static str| if ko { k } else { en };
    let web = || Message::OpenUrl(url.clone());
    let sep = || -> Element<'a, Message> { container(widgets::divider(pal.border)).padding([4, 0]).into() };
    let body: Element<Message> = match app.header_menu {
        Some(1) => {
            let mut grid = column![].spacing(6);
            let names = ["dark-red", "dark-orange", "light-orange", "dark-brown", "light-green", "dark-green", "light-teal", "dark-teal", "light-blue", "dark-blue", "light-purple", "dark-purple", "light-pink", "dark-pink", "light-red", "light-warm-gray", "dark-warm-gray", "none"];
            for chunk in names.chunks(6) {
                let mut r = row![].spacing(6);
                for c in chunk {
                    r = r.push(button(widgets::swatch(Some(c), 20.0, 4.0)).on_press(Message::ProjectColor(gid.to_string(), c.to_string())).padding(2).style(widgets::ghost_style(pal, 4.0, pal.text)));
                }
                grid = grid.push(r);
            }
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
        Some(3) => column![
            menu_item(app, Icon::List, l("CSV", "CSV 로 저장"), Message::ExportCsv, false),
            menu_item(app, Icon::Clipboard, l("Print", "인쇄"), Message::PrintList, false),
            menu_item(app, Icon::Open, l("Sync to sheets & more", "시트 동기화 등(브라우저)"), web(), false),
        ]
        .padding(4)
        .into(),
        Some(2) => column![
            t(l("Delete project?", "프로젝트를 삭제할까요?"), ty::LARGE, pal.text, theme::medium()),
            t(l("Unassigned tasks that are only in this project are deleted too.", "이 프로젝트에만 있는 담당자 없는 작업도 함께 삭제됩니다."), ty::SMALL, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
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
            menu_item(app, Icon::Open, l("Import", "가져오기"), Message::ImportCsv(gid.to_string()), false),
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
    header_button(app, icon, label, msg, false, true)
}

/// 높이 28 머리글 버튼. `labeled` 가 아니면 아이콘만 있는 정사각형(이름은 부르는 쪽이 툴팁으로 단다).
fn header_button<'a>(app: &'a App, icon: Icon, label: &'a str, msg: Message, primary: bool, labeled: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let fg = if primary { Color::WHITE } else { pal.text };
    let b = if labeled {
        button(row![icon.view(12.0, fg), t(label, ty::SMALL, fg, theme::medium())].spacing(4).align_y(Alignment::Center).height(Length::Fill)).padding([0, if primary { 10 } else { 8 }])
    } else {
        button(container(icon.view(12.0, fg)).center(Length::Fill)).padding(0).width(Length::Fixed(28.0))
    };
    let b = b.on_press(msg).height(Length::Fixed(28.0));
    if primary { b.style(widgets::primary_style(pal)).into() } else { b.style(widgets::secondary_style(pal)).into() }
}

/// 제목 줄을 얼마나 줄여 그릴지. 폭이 줄면 `HEADER_STEPS` 차례로 넘어간다.
#[derive(Debug, Clone, Copy)]
struct HeaderStep {
    /// 제목 글자 예산(라틴 글자 수, `widgets::ellipsize`)
    title: usize,
    customize: bool,
    status: bool,
    share: bool,
    /// 보일 멤버 아바타 수(0 이면 묶음째 숨긴다 — 같은 창을 Share 가 연다)
    avatars: usize,
    spacing: f32,
}

/// 아주 긴 제목부터 자르고, 덜 쓰는 글자(Customize → 상태 → Share)와 아바타를 접은 뒤 제목을 더 줄인다.
const HEADER_STEPS: [HeaderStep; 12] = {
    const fn h(title: usize, customize: bool, status: bool, share: bool, avatars: usize, spacing: f32) -> HeaderStep {
        HeaderStep { title, customize, status, share, avatars, spacing }
    }
    [
        h(usize::MAX / 10, true, true, true, 4, 12.0),
        h(60, true, true, true, 4, 12.0),
        h(40, true, true, true, 4, 12.0),
        h(40, false, true, true, 4, 12.0),
        h(40, false, false, true, 4, 12.0),
        h(40, false, false, false, 4, 12.0),
        h(40, false, false, false, 1, 8.0),
        h(26, false, false, false, 1, 8.0),
        h(16, false, false, false, 1, 8.0),
        h(16, false, false, false, 0, 8.0),
        h(7, false, false, false, 0, 4.0),
        h(4, false, false, false, 0, 4.0),
    ]
};

/// 제목 줄 하나(`step` 만큼 줄여서). 폭에 맞는 것을 고르는 일은 `page_header` 의 `fit` 이 한다.
fn title_row<'a>(app: &'a App, icon: Element<'a, Message>, title: &str, link: Option<String>, project: Option<&'a str>, step: HeaderStep) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let open = app.header_menu.is_some();
    let caret_btn = widgets::icon_button(pal, Icon::ChevronDown, 16.0, 24.0, Message::HeaderMenu(!open));
    let caret_anchor: Element<Message> = if open {
        caret_btn
    } else {
        widgets::tip_bottom(pal, caret_btn, if ko { "작업" } else { "Actions" })
    };
    let caret: Element<Message> = match (project, link.clone()) {
        (Some(gid), Some(url)) => crate::popover::popover(caret_anchor, open.then(|| project_menu(app, gid, url)), Message::HeaderMenu(false)).into(),
        (_, Some(url)) => crate::popover::popover(caret_anchor, open.then(|| my_tasks_menu(app, url)), Message::HeaderMenu(false)).into(),
        _ => Icon::ChevronDown.view(16.0, pal.icon).into(),
    };
    let name = t(ellipsize(title, step.title), ty::H5, pal.text, theme::medium());
    let name = widgets::tip_if_truncated(pal, name, title, step.title, iced::widget::tooltip::Position::Bottom);
    let mut title_row = row![icon, name, caret]
        .spacing(step.spacing)
        .align_y(Alignment::Center)
        .height(Length::Fixed(28.0));
    if let (Some(gid0), Some(url)) = (project, link.clone()) {
        let fav = app.sidebar.favorites.iter().any(|p| p.gid == gid0);
        let local = app.local.is_starred(gid0);
        let pref = app.projects.get(gid0).map(|p| crate::ipc::ProjectRef { gid: p.gid.clone(), name: p.name.clone(), color: p.color.clone(), icon: p.icon.clone() }).unwrap_or_else(|| crate::ipc::ProjectRef { gid: gid0.to_string(), name: title.to_string(), ..Default::default() });
        let star_msg = if fav { Message::OpenUrl(url) } else { Message::ToggleLocalStar(pref) };
        let star_btn = button(container(Icon::PStar.view(14.0, if fav || local { pal.warning_text } else { pal.icon })).center(Length::Fill))
            .on_press(star_msg)
            .width(Length::Fixed(24.0))
            .height(Length::Fixed(24.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 6.0, pal.icon));
        title_row = title_row.push(widgets::tip_bottom(
            pal,
            star_btn,
            if fav || local {
                if ko { "즐겨찾기에서 제거" } else { "Remove from starred" }
            } else if ko {
                "즐겨찾기에 추가"
            } else {
                "Add to starred"
            },
        ));
        let status = app.projects.get(gid0).and_then(|p| p.status.clone());
        let (dot, label) = match &status {
            Some(st) => (crate::dialogs::status_color(app, &st.status_type), crate::dialogs::status_label(app, &st.status_type)),
            None => (pal.text_weak, if ko { "상태 설정" } else { "Set status" }),
        };
        let dot = container(space()).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)).style(move |_| container::Style { background: Some(Background::Color(dot)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() });
        let mut face = row![dot].spacing(6).align_y(Alignment::Center).height(Length::Fixed(18.0));
        if step.status {
            face = face.push(t(label, ty::SMALL, if status.is_some() { pal.text } else { pal.text_weak }, theme::regular()));
        }
        let status_btn = button(face)
            .on_press(Message::OpenDialog(crate::dialogs::Kind::Status, gid0.to_string()))
            .padding([2, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak));
        title_row = title_row.push(if step.status { status_btn.into() } else { widgets::tip_bottom(pal, status_btn, label) });
    }
    if let Some(url) = link {
        title_row = title_row.push(space::horizontal());
        // 프로젝트 헤더: 멤버 아바타 스택(최대 4 + "+N") + 파란 Share 버튼
        if let Some(gid0) = project
            && let Some(p) = app.projects.get(gid0)
            && !p.members.is_empty()
            && step.avatars > 0
        {
            let mut av = row![].spacing(-5.0).align_y(Alignment::Center);
            for m in p.members.iter().take(step.avatars) {
                av = av.push(app.avatar(&m.gid, &m.name, m.photo.as_deref(), 24.0));
            }
            if p.members.len() > step.avatars {
                av = av.push(
                    container(t(format!("+{}", p.members.len() - step.avatars), (10.0, 14.0), pal.text_weak, theme::medium()))
                        .center(Length::Fixed(24.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(pal.bg_medium)),
                            border: Border { radius: 12.0.into(), width: 1.0, color: pal.border },
                            ..Default::default()
                        }),
                );
            }
            title_row = title_row.push(
                button(av)
                    .on_press(Message::OpenDialog(crate::dialogs::Kind::Members, gid0.to_string()))
                    .padding([0, 4])
                    .style(row_style(Color::TRANSPARENT, None)),
            );
        }
        let (share_msg, customize_msg) = match project {
            Some(g) => (Message::OpenDialog(crate::dialogs::Kind::Members, g.to_string()), Message::OpenDialog(crate::dialogs::Kind::Customize, g.to_string())),
            None => (Message::OpenUrl(url.clone()), Message::OpenUrl(url)),
        };
        let share = header_button(app, Icon::Share, app.s.share, share_msg, project.is_some(), step.share);
        title_row = title_row.push(match project {
            Some(_) if step.share => share,
            Some(_) => widgets::tip_bottom(pal, share, app.s.share),
            None => widgets::tip_bottom(
                pal,
                share,
                if ko {
                    "팀원과 이 공간을 공유하여 함께 업무를 정리할 수 있습니다."
                } else {
                    "Share this space with teammates to let them organize your work."
                },
            ),
        });
        let customize = header_button(app, Icon::Customize, app.s.customize, customize_msg, false, step.customize);
        title_row = title_row.push(if step.customize { customize } else { widgets::tip_bottom(pal, customize, app.s.customize) });
    }
    title_row.into()
}

/// 웹 실측: 프로젝트는 팀 브레드크럼 + 멤버 아바타 스택 + 파란 Share + Customize
fn page_header<'a>(app: &'a App, icon: impl Fn() -> Element<'a, Message>, title: String, tabs: Option<Element<'a, Message>>, link: Option<String>, project: Option<&'a str>) -> Element<'a, Message> {
    let pal = app.pal;
    let title_row = crate::fit::fit(HEADER_STEPS.iter().map(|&step| title_row(app, icon(), &title, link.clone(), project, step)).collect());

    let mut col = column![].spacing(6).padding(Padding { top: 10.0, left: 24.0, right: 24.0, bottom: 6.0 });
    // 프로젝트 팀 브레드크럼(웹 실측: 제목 위 작은 팀 이름, 클릭 시 인앱 팀 페이지로 이동, 툴팁 없음)
    if let Some(gid0) = project
        && let Some(team) = app.projects.get(gid0).and_then(|p| p.team.as_ref())
        && !team.name.is_empty()
    {
        col = col.push(
            button(
                row![Icon::Users.view(11.0, pal.text_weak), t(team.name.as_str(), (11.0, 14.0), pal.text_weak, theme::regular())]
                    .spacing(4)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::Navigate(Page::Team { gid: team.gid.clone(), name: team.name.clone() }))
            .padding([2, 4])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
        );
    }
    col = col.push(title_row);
    if let Some(tabs) = tabs {
        col = col.push(tabs);
    }
    column![col, widgets::divider(pal.border)].into()
}

/// 목록 툴바. 좁아지면 Filter·Sort·Group → Options → 작업 추가 순서로 글자를 접고 아이콘만 남긴다.
fn toolbar<'a>(app: &'a App, project_gid: Option<&'a str>) -> Element<'a, Message> {
    let steps = [(true, true, true), (false, true, true), (false, false, true), (false, false, false)];
    crate::fit::fit(steps.into_iter().map(|(tools, options, add)| toolbar_row(app, project_gid, tools, options, add)).collect()).into()
}

fn toolbar_row<'a>(app: &'a App, project_gid: Option<&'a str>, tools_label: bool, options_label: bool, add_text: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let is_project = project_gid.is_some();
    let add_label = match project_gid.and_then(|g| app.projects.get(g)).and_then(|p| p.default_custom_type.as_ref()) {
        Some(ct) if !ct.name.is_empty() => if ko { format!("{} 추가", ct.name) } else { format!("Add {}", ct.name) },
        _ => s.add_task.to_string(),
    };
    // 웹: 내 작업은 파란 분할 버튼, 프로젝트 목록/보드는 흰 테두리 분할 버튼
    let add_open = app.view_menu == Some(crate::viewopts::Menu::AddTask);
    let add_face = |fg: Color| {
        let mut face = row![Icon::Plus.view(12.0, fg)].spacing(4).align_y(Alignment::Center).height(Length::Fill);
        if add_text {
            face = face.push(t(add_label.clone(), ty::SMALL, fg, theme::medium()));
        }
        face
    };
    let add: Element<Message> = if is_project {
        let drop_btn = button(container(Icon::ChevronDown.view(12.0, pal.icon)).center(Length::Fill))
            .on_press(Message::ViewMenu(if add_open { None } else { Some(crate::viewopts::Menu::AddTask) }))
            .width(Length::Fixed(22.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(move |th, st| {
                let mut b = widgets::secondary_style(pal)(th, st);
                b.border.radius = iced::border::Radius { top_left: 0.0, bottom_left: 0.0, top_right: 6.0, bottom_right: 6.0 };
                b
            });
        let drop_anchor: Element<Message> = if add_open {
            drop_btn.into()
        } else {
            widgets::tip_top(pal, drop_btn, if ko { "더보기" } else { "More actions" })
        };
        row![
            button(add_face(pal.text))
                .on_press(Message::Create)
                .height(Length::Fixed(28.0))
                .padding([0, 8])
                .style(move |th, st| {
                    let mut b = widgets::secondary_style(pal)(th, st);
                    b.border.radius = iced::border::Radius { top_left: 6.0, bottom_left: 6.0, top_right: 0.0, bottom_right: 0.0 };
                    b
                }),
            crate::popover::popover(drop_anchor, crate::toolbar::add_task_menu(app), Message::ViewMenu(None)),
        ]
        .into()
    } else {
        let drop_btn = button(container(Icon::ChevronDown.view(12.0, Color::WHITE)).center(Length::Fill))
            .on_press(Message::ViewMenu(if add_open { None } else { Some(crate::viewopts::Menu::AddTask) }))
            .width(Length::Fixed(22.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(move |th, st| {
                let mut b = widgets::primary_style(pal)(th, st);
                b.border.radius = iced::border::Radius { top_left: 0.0, bottom_left: 0.0, top_right: 6.0, bottom_right: 6.0 };
                b
            });
        let drop_anchor: Element<Message> = if add_open {
            drop_btn.into()
        } else {
            widgets::tip_top(pal, drop_btn, if ko { "더보기" } else { "More actions" })
        };
        row![
            button(add_face(Color::WHITE))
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
            crate::popover::popover(drop_anchor, crate::toolbar::add_task_menu(app), Message::ViewMenu(None)),
        ]
        .into()
    };
    row![
        add,
        space::horizontal(),
        crate::toolbar::tools(app, !tools_label),
        container(widgets::vline(pal.border_strong, 16.0)).padding([0, 4]),
        crate::toolbar::options(app, !options_label),
        widgets::tip_top(
            pal,
            widgets::icon_button(pal, Icon::Search, 14.0, 28.0, Message::Find),
            if ko { "이 보기에서 검색" } else { "Search this view" },
        ),
    ]
    .spacing(4)
    .padding(Padding { top: 14.0, bottom: 14.0, left: 24.0, right: 24.0 })
    .align_y(Alignment::Center)
    .into()
}

fn error_note<'a>(app: &'a App, err: &'a str, retry: Message) -> Element<'a, Message> {
    let pal = app.pal;
    container(
        column![
            t(err, ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
            small_button(app, Icon::Refresh, app.s.retry, retry),
        ]
        .spacing(12)
        .align_x(Alignment::Center)
        .max_width(520),
    )
    .center(Length::Fill)
    .padding(24)
    .into()
}

// ---------- 내 작업 ----------

pub fn my_tasks(app: &App) -> Element<'_, Message> {
    let s = app.s;
    let me = app.me.as_ref();
    let icon = || match me {
        Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0),
        None => app.empty_avatar(28.0),
    };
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
        Some(l) => column![toolbar(app, None), list::view(app, l, Kind::MyTasks)].into(),
        None => match app.my_tasks_error.as_deref() {
            Some(err) => error_note(app, err, Message::Refresh),
            None => crate::loading::for_mode(app),
        },
    };
    column![page_header(app, icon, s.my_tasks.into(), Some(tabs), Some(base), None), body].into()
}

// ---------- 프로젝트 ----------

fn project_overview<'a>(app: &'a App, gid: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let ov = app.project_overviews.get(gid);
    let proj = app.projects.get(gid);
    let Some(ov) = ov else {
        if let Some(err) = app.project_overview_errors.get(gid) {
            return error_note(app, err, Message::Refresh);
        }
        return crate::loading::overview(app);
    };

    let mut left = column![].spacing(20);
    // 프로젝트 설명/브리프
    let notes_text = ov.brief.as_ref().map(|b| b.text.as_str()).filter(|s| !s.is_empty()).unwrap_or(ov.notes.as_str());
    let brief_body: Element<Message> = if let Some(blocks) = app.rich.get(&format!("brief:{gid}")) {
        crate::html::view(app, blocks)
    } else if !notes_text.is_empty() {
        t(notes_text, ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).into()
    } else {
        t(if ko { "프로젝트 설명이 아직 없습니다." } else { "No project description yet." }, ty::BODY, pal.text_weak, theme::regular()).into()
    };
    left = left.push(
        column![
            t(if ko { "우리가 협업하는 방식" } else { "How we'll collaborate" }, ty::H5, pal.text, theme::medium()),
            container(brief_body).padding(16).width(Length::Fill).style(move |_| container::Style {
                background: Some(Background::Color(pal.card_bg)),
                border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
                ..Default::default()
            }),
        ]
        .spacing(10),
    );

    // 프로젝트 역할(소유자·멤버, 클릭 시 인앱 프로필 페이지로 이동)
    let mut roles = row![].spacing(12);
    if let Some(o) = &ov.owner {
        roles = roles.push(
            button(
                row![
                    app.avatar(&o.gid, &o.name, o.photo.as_deref(), 32.0),
                    column![
                        t(ellipsize(&o.name, 20), ty::BODY, pal.text, theme::medium()),
                        t(if ko { "프로젝트 소유자" } else { "Project owner" }, ty::SMALL, pal.text_weak, theme::regular()),
                    ]
                    .spacing(2),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Navigate(Page::Profile { gid: o.gid.clone(), name: o.name.clone() }))
            .padding([4, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text)),
        );
    }
    for m in ov.members.iter().filter(|m| ov.owner.as_ref().is_none_or(|o| o.gid != m.gid)).take(8) {
        roles = roles.push(
            button(
                row![
                    app.avatar(&m.gid, &m.name, m.photo.as_deref(), 32.0),
                    column![
                        t(ellipsize(&m.name, 20), ty::BODY, pal.text, theme::regular()),
                        t(if ko { "멤버" } else { "Member" }, ty::SMALL, pal.text_weak, theme::regular()),
                    ]
                    .spacing(2),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Navigate(Page::Profile { gid: m.gid.clone(), name: m.name.clone() }))
            .padding([4, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text)),
        );
    }
    left = left.push(
        column![
            row![
                t(if ko { "프로젝트 역할" } else { "Project roles" }, ty::H5, pal.text, theme::medium()),
                space::horizontal(),
                button(t(if ko { "+ 멤버 추가" } else { "+ Add member" }, ty::SMALL, pal.primary_text, theme::medium()))
                    .on_press(Message::OpenDialog(crate::dialogs::Kind::Members, gid.to_string()))
                    .padding([4, 8])
                    .style(widgets::ghost_style(pal, 6.0, pal.primary_text)),
            ]
            .align_y(Alignment::Center),
            roles.wrap(),
        ]
        .spacing(10),
    );

    // 일정 & 주요 마일스톤
    if let Some(p) = proj {
        let milestones: Vec<&TaskRow> = p.tasks.iter().filter(|t| t.resource_subtype == "milestone").take(8).collect();
        if !milestones.is_empty() {
            let mut mcol = column![t(if ko { "마일스톤" } else { "Milestones" }, ty::H5, pal.text, theme::medium())].spacing(8);
            for ms in milestones {
                mcol = mcol.push(
                    button(
                        row![
                            list::status_mark(app, ms, 16.0),
                            t(ellipsize(&ms.name, 60), ty::BODY, pal.text, theme::regular()),
                            space::horizontal(),
                            list::due_text(app, ms.due_on.as_deref()),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::OpenTask(ms.gid.clone()))
                    .width(Length::Fill)
                    .padding([6, 8])
                    .style(widgets::ghost_style(pal, 6.0, pal.text)),
                );
            }
            left = left.push(mcol);
        }
    }

    // 오른쪽: 상태 업데이트 이력
    let mut right = column![
        row![
            t(if ko { "상태 업데이트" } else { "Status updates" }, ty::H5, pal.text, theme::medium()),
            space::horizontal(),
            button(t(if ko { "상태 업데이트" } else { "Update status" }, ty::SMALL, Color::WHITE, theme::medium()))
                .on_press(Message::OpenDialog(crate::dialogs::Kind::Status, gid.to_string()))
                .padding([5, 10])
                .style(widgets::primary_style(pal)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12);
    if ov.start_on.is_some() || ov.due_on.is_some() {
        let date_str = format!("{} – {}", ov.start_on.as_deref().unwrap_or("—"), ov.due_on.as_deref().unwrap_or("—"));
        right = right.push(
            container(row![Icon::Calendar.view(14.0, pal.icon), t(date_str, ty::SMALL, pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center))
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.bg_medium)),
                    border: Border { radius: 6.0.into(), ..Border::default() },
                    ..Default::default()
                }),
        );
    }
    if ov.status_updates.is_empty() {
        right = right.push(t(if ko { "아직 상태 업데이트가 없습니다." } else { "No status updates yet." }, ty::BODY, pal.text_weak, theme::regular()));
    } else {
        for su in &ov.status_updates {
            let c = crate::dialogs::status_color(app, &su.status_type);
            let lbl = crate::dialogs::status_label(app, &su.status_type);
            let who = su.created_by.as_ref().map(|u| u.name.as_str()).unwrap_or("");
            let when = dates::relative_time(&su.created_at, app.lang);
            let mut card = column![
                row![
                    container(space()).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)).style(move |_| container::Style { background: Some(Background::Color(c)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() }),
                    t(lbl, ty::SMALL, c, theme::medium()),
                    space::horizontal(),
                    t(format!("{who} · {when}"), ty::SMALL, pal.text_weak, theme::regular()),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                t(su.title.as_str(), ty::BODY, pal.text, theme::semibold()).wrapping(iced::widget::text::Wrapping::Word),
            ]
            .spacing(6);
            if !su.text.trim().is_empty() {
                card = card.push(t(ellipsize(su.text.trim(), 320), ty::SMALL, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word));
            }
            right = right.push(
                container(card).padding(12).width(Length::Fill).style(move |_| container::Style {
                    background: Some(Background::Color(pal.card_bg)),
                    border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
                    ..Default::default()
                }),
            );
        }
    }

    let layout = row![
        container(left).width(Length::FillPortion(2)),
        widgets::vline(pal.border, 600.0),
        container(right).width(Length::FillPortion(1)),
    ]
    .spacing(24)
    .padding(24);
    scrollable(layout)
        .height(Length::Fill)
        .direction(crate::shell::thin_scrollbar())
        .style(crate::shell::scroll_style(pal))
        .into()
}

pub fn project<'a>(app: &'a App, gid: &'a str, name: &'a str) -> Element<'a, Message> {
    let s = app.s;
    let data = app.projects.get(gid);
    let color = data.and_then(|d| d.color.as_deref());
    let base = format!("https://app.asana.com/0/{gid}");
    let icon_name = data.and_then(|d| d.icon.as_deref());
    let icon = || crate::shell::project_icon(color, icon_name, 28.0, 16.0, 6.0);
    let tabs = view_tabs(
        app,
        vec![
            (s.overview, TabTarget::Mode(ListMode::Overview)),
            (s.list, TabTarget::Mode(ListMode::List)),
            (s.board, TabTarget::Mode(ListMode::Board)),
            (s.timeline, TabTarget::Mode(ListMode::Timeline)),
            (s.dashboard, TabTarget::Mode(ListMode::Dashboard)),
            (s.calendar, TabTarget::Mode(ListMode::Calendar)),
            (s.messages, TabTarget::Browser(format!("{base}/messages"))),
            (s.knowledge, TabTarget::Browser(format!("{base}/knowledge"))),
        ],
    );
    let body: Element<Message> = if app.tab().mode == ListMode::Overview {
        project_overview(app, gid)
    } else {
        match data {
            Some(l) => column![toolbar(app, Some(gid)), list::view(app, l, Kind::Project)].into(),
            None => match app.project_errors.get(gid) {
                Some(err) => error_note(app, err, Message::Refresh),
                None => crate::loading::for_mode(app),
            },
        }
    };
    let title = if name.is_empty() { data.map(|d| d.name.clone()).unwrap_or_default() } else { name.to_string() };
    column![page_header(app, icon, title, Some(tabs), Some(base), Some(gid)), body].into()
}

// ---------- 수신함 (웹 실측: 상단 전체 폭 헤더 + 가운데 800px 열, 날짜 묶음, 카드 그룹화) ----------

pub const INBOX_SCROLL_ID: &str = "inbox-scroll";

pub fn inbox_header(app: &App) -> Element<'_, Message> {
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
            pill(s.bookmarks, app.inbox_view.local_tab == Some(1), Message::InboxLocalTab(Some(1))),
            pill(s.archive, app.inbox_view.local_tab == Some(2), Message::InboxLocalTab(Some(2))),
            pill(s.mentioned, app.inbox_view.mentioned_tab, Message::InboxTab(true)),
            widgets::tip_top(
                pal,
                widgets::icon_button(pal, Icon::Plus, 16.0, 28.0, Message::OpenUrl("https://app.asana.com/0/inbox".into())),
                if app.lang == crate::i18n::Lang::Ko { "탭 추가" } else { "Add tab" },
            ),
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
    column![
        column![title_row, tabs].spacing(8).padding(Padding { top: 12.0, left: 24.0, right: 24.0, bottom: 6.0 }),
        widgets::divider(pal.border),
    ]
    .into()
}

pub fn inbox_body(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let s = app.s;
    let toolbar = crate::inbox::toolbar(app);
    let body: Element<Message> = match &app.inbox {
        None => match app.inbox_error.as_deref() {
            Some(err) => error_note(app, err, Message::Refresh),
            None => crate::loading::inbox(app),
        },
        Some(items) if items.is_empty() => container(t(s.inbox_empty, ty::LARGE, pal.text_weak, theme::regular())).center(Length::Fill).into(),
        Some(items) => {
            let ko = app.lang == crate::i18n::Lang::Ko;
            let me = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
            let cards = crate::inbox::visible_cards(&app.inbox_view, items, me, &app.local);
            let mut col = column![];
            let mut last_group = String::new();
            if app.inbox_view.local_tab.is_some() {
                col = col.push(
                    container(
                        t(
                            if ko { "이 PC 에만 저장된 목록입니다 — 웹·다른 기기의 북마크·보관함과 다를 수 있습니다." } else { "Saved on this PC only — may differ from bookmarks/archive on the web." },
                            ty::SMALL,
                            pal.text_weak,
                            theme::regular(),
                        )
                        .wrapping(iced::widget::text::Wrapping::Word),
                    )
                    .center_x(Length::Fill)
                    .padding([8, 12]),
                );
            }
            if cards.is_empty() {
                let empty_msg = match app.inbox_view.local_tab {
                    Some(1) => if ko { "북마크한 알림이 없습니다." } else { "No bookmarked notifications." },
                    Some(2) => if ko { "보관된 알림이 없습니다." } else { "No archived notifications." },
                    _ if app.inbox_view.mentioned_tab => if ko { "멘션된 알림이 없습니다." } else { "No @mentioned notifications." },
                    _ if !app.inbox_view.filters.is_empty() => if ko { "필터 조건에 맞는 알림이 없습니다." } else { "No notifications match your filters." },
                    _ => s.inbox_empty,
                };
                let mut empty_col = column![
                    t(empty_msg, ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                ]
                .spacing(12)
                .align_x(Alignment::Center);
                if app.inbox_loading_more {
                    empty_col = empty_col.push(crate::loading::inline(
                        pal,
                        app.loading_phase,
                        if ko { "더 불러오는 중..." } else { "Loading more..." },
                    ));
                } else if app.inbox_more_error.is_some() {
                    empty_col = empty_col.push(t(if ko { "이전 알림을 불러오지 못했습니다." } else { "Couldn't load older notifications." }, ty::SMALL, pal.danger_text, theme::regular()));
                    empty_col = empty_col.push(
                        button(t(if ko { "다시 시도" } else { "Retry" }, ty::SMALL, pal.primary_text, theme::medium()))
                            .on_press(Message::InboxLoadMore)
                            .padding([6, 12])
                            .style(widgets::secondary_style(pal)),
                    );
                } else if app.inbox_next_offset.is_some() {
                    empty_col = empty_col.push(
                        button(t(if ko { "이전 알림 더 불러오기" } else { "Load older notifications" }, ty::SMALL, pal.primary_text, theme::medium()))
                            .on_press(Message::InboxLoadMore)
                            .padding([6, 12])
                            .style(widgets::secondary_style(pal)),
                    );
                }
                col = col.push(container(empty_col).center(Length::Fill).padding(48));
                return column![toolbar, col.height(Length::Fill)].into();
            }
            for card in cards {
                let group = dates::day_group(&card.head.created_at, app.lang);
                if group != last_group {
                    col = col.push(
                        container(container(t(group.clone(), (14.0, 20.0), pal.text, theme::medium())).width(Length::Fill).max_width(800.0))
                            .center_x(Length::Fill)
                            .padding([8, 16]),
                    );
                    col = col.push(widgets::divider(pal.border));
                    last_group = group;
                }
                col = col.push(inbox_card(app, &card, me));
                col = col.push(widgets::divider(pal.border));
            }
            if app.inbox_loading_more {
                col = col.push(
                    container(crate::loading::inline(
                        pal,
                        app.loading_phase,
                        if ko { "더 불러오는 중..." } else { "Loading more..." },
                    ))
                    .center_x(Length::Fill)
                    .padding([16, 16]),
                );
            } else if app.inbox_more_error.is_some() {
                col = col.push(
                    container(
                        row![
                            t(if ko { "더 불러오지 못했습니다." } else { "Couldn't load more." }, ty::SMALL, pal.danger_text, theme::regular()),
                            button(t(if ko { "다시 시도" } else { "Retry" }, ty::SMALL, pal.text, theme::medium()))
                                .on_press(Message::InboxLoadMore)
                                .padding([6, 14])
                                .style(widgets::secondary_style(pal)),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .center_x(Length::Fill)
                    .padding([16, 16]),
                );
            } else if app.inbox_next_offset.is_some() {
                col = col.push(
                    container(
                        button(t(if ko { "더 불러오기" } else { "Load more" }, ty::SMALL, pal.text_weak, theme::medium()))
                            .on_press(Message::InboxLoadMore)
                            .padding([6, 14])
                            .style(widgets::secondary_style(pal)),
                    )
                    .center_x(Length::Fill)
                    .padding([16, 16]),
                );
            }
            scrollable(col.padding(Padding { bottom: 80.0, ..Padding::ZERO }))
                .id(INBOX_SCROLL_ID)
                .on_scroll(Message::InboxScrolled)
                .height(Length::Fill)
                .direction(crate::shell::thin_scrollbar())
                .style(crate::shell::scroll_style(app.pal))
                .into()
        }
    };
    column![toolbar, body].into()
}

fn work_obj_icon<'a>(pal: theme::Palette, o: &crate::ipc::WorkObject) -> Element<'a, Message> {
    if let Some(st) = o.custom_status.as_ref().filter(|s| !s.name.is_empty()) {
        return list::status_badge(pal, st, o.completed, 16.0);
    }
    if o.completed {
        Icon::CheckCircleFilled.view(16.0, pal.success_icon).into()
    } else if o.resource_subtype == "milestone" {
        Icon::Milestone.view(16.0, pal.icon).into()
    } else {
        Icon::CheckCircle.view(16.0, pal.icon).into()
    }
}

fn inbox_card<'a>(app: &'a App, card: &crate::inbox::InboxCard<'a>, me: &str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let n = card.head;
    let who = n.created_by.as_ref();
    let is_rule = who.is_none() && n.story_resource_subtype != "comment_added";
    let who_name = who.map(|u| u.name.as_str()).unwrap_or(if is_rule { "Asana" } else { "" });
    let when = dates::relative_time(&n.created_at, app.lang);
    let avatar: Element<Message> = if is_rule {
        container(t("⚡", (15.0, 20.0), pal.warning_text, theme::medium()))
            .center(Length::Fixed(28.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg_medium)),
                border: Border { radius: 14.0.into(), width: 1.0, color: pal.border },
                ..Default::default()
            })
            .into()
    } else {
        match who {
            Some(u) => app.avatar(&u.gid, &u.name, u.photo.as_deref(), 28.0),
            None => app.empty_avatar(28.0),
        }
    };

    let unread_dot = |size: f32, tip: String| -> Element<'a, Message> {
        widgets::tip_top(
            pal,
            container(space()).width(Length::Fixed(size)).height(Length::Fixed(size)).style(move |_| container::Style {
                background: Some(Background::Color(pal.primary_bg_hover)),
                border: Border { radius: (size / 2.0).into(), ..Border::default() },
                ..Default::default()
            }),
            tip,
        )
    };

    // 같은 프로젝트에 여러 작업이 추가된 번들 카드(웹 TaskAddedToPotInboxThread: 기본 3개 + Show more tasks)
    if card.bundle.len() > 1 {
        let proj = n.project.as_ref();
        let proj_name = proj.map(|p| p.name.as_str()).unwrap_or("");
        let bundle_key = proj
            .map(|p| if !p.gid.is_empty() { p.gid.clone() } else { p.name.clone() })
            .unwrap_or_else(|| n.gid.clone());
        let bundle_expanded = app.inbox_bundle_expanded.contains(&bundle_key);
        let bundle_has_unread = card.unread_count > 0;
        let bundle_hovered = app.hovered.as_deref() == Some(n.gid.as_str());
        let mut authors: Vec<&str> = Vec::new();
        for bn in &card.bundle {
            if let Some(u) = bn.created_by.as_ref()
                && !u.name.is_empty()
                && !authors.contains(&u.name.as_str())
            {
                authors.push(u.name.as_str());
            }
        }
        let who_summary = match authors.as_slice() {
            [] => who_name.to_string(),
            [a] => (*a).to_string(),
            [a, b] => if ko { format!("{a}, {b}") } else { format!("{a} and {b}") },
            [a, b, rest @ ..] => {
                if ko {
                    format!("{a}, {b} 외 {}명", rest.len())
                } else if rest.len() == 1 {
                    format!("{a}, {b}, and 1 other")
                } else {
                    format!("{a}, {b}, and {} others", rest.len())
                }
            }
        };
        let summary = if ko {
            format!("{who_summary}님이 새 작업 {}개를 추가했습니다 · {when}", card.bundle.len())
        } else {
            format!("{who_summary} added new tasks · {when}")
        };
        let mut items_col = column![].spacing(8).width(Length::Fill).max_width(800.0);
        let bundle_tip = if card.unread_count == 1 {
            if ko { "안 읽음".into() } else { "Unread".into() }
        } else if ko {
            format!("안 읽음 {}개", card.unread_count)
        } else {
            format!("{} unread", card.unread_count)
        };
        let mark_read_btn = || {
            let gids: Vec<String> = card.unread_gids.iter().map(|g| (*g).to_string()).collect();
            button(
                row![Icon::Check.view(12.0, pal.icon), t(if ko { "읽음 표시" } else { "Mark read" }, ty::SMALL, pal.text_weak, theme::regular())]
                    .spacing(4)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::InboxMarkRead(gids))
            .padding([2, 6])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak))
        };
        if let Some(p) = proj {
            let mut hdr = row![
                widgets::swatch(p.color.as_deref(), 12.0, 3.0),
                t(ellipsize(&p.name, 60), (16.0, 24.0), pal.text, theme::medium()),
                space::horizontal(),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if bundle_hovered && bundle_has_unread {
                hdr = hdr.push(mark_read_btn());
            }
            if bundle_has_unread {
                hdr = hdr.push(unread_dot(10.0, bundle_tip));
            }
            items_col = items_col.push(hdr);
            items_col = items_col.push(
                row![avatar, t(summary, (14.0, 20.0), pal.text_weak, theme::regular())].spacing(10).align_y(Alignment::Center),
            );
        } else {
            let mut sum_row = row![avatar, t(summary, (14.0, 20.0), pal.text_weak, theme::regular()), space::horizontal()]
                .spacing(10)
                .align_y(Alignment::Center);
            if bundle_hovered && bundle_has_unread {
                sum_row = sum_row.push(mark_read_btn());
            }
            if bundle_has_unread {
                sum_row = sum_row.push(unread_dot(10.0, bundle_tip));
            }
            items_col = items_col.push(sum_row);
        }
        let limit = if bundle_expanded { card.bundle.len() } else { 3 };
        for item_n in card.bundle.iter().take(limit) {
            if let Some(o) = item_n.work_objects.first() {
                let item_unread = !item_n.is_read;
                let row_selected = app.tab().selected.as_deref() == Some(o.gid.as_str());
                let mut task_row = row![
                    work_obj_icon(pal, o),
                    t(
                        ellipsize(&o.name, 74),
                        ty::BODY,
                        pal.text,
                        if item_unread { theme::medium() } else { theme::regular() },
                    ),
                    space::horizontal(),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                if item_unread {
                    task_row = task_row.push(unread_dot(8.0, if ko { "안 읽음".into() } else { "Unread".into() }));
                }
                let mut b = button(task_row)
                    .on_press(Message::OpenNotification(o.gid.clone()))
                    .width(Length::Fill)
                    .padding([4, 8]);
                b = if row_selected {
                    b.style(move |_, _| button::Style {
                        background: Some(Background::Color(pal.selected_bg)),
                        border: Border { radius: 6.0.into(), ..Border::default() },
                        text_color: pal.text,
                        ..Default::default()
                    })
                } else {
                    b.style(widgets::ghost_style(pal, 6.0, pal.text))
                };
                items_col = items_col.push(b);
            }
        }
        if card.bundle.len() > 3 {
            let hidden = card.bundle.len() - 3;
            let hidden_unread = card.bundle.iter().skip(3).filter(|bn| !bn.is_read).count();
            let more_label = if bundle_expanded {
                if ko { "작업 접기".into() } else { "Show fewer tasks".into() }
            } else if hidden_unread > 0 {
                if ko {
                    format!("작업 {hidden}개 더 보기 · 안 읽음 {hidden_unread}개")
                } else {
                    format!("Show more tasks · {hidden_unread} unread")
                }
            } else if ko {
                format!("작업 {hidden}개 더 보기")
            } else {
                "Show more tasks".into()
            };
            let more_content: Element<Message> = if !bundle_expanded && hidden_unread > 0 {
                row![
                    container(space()).width(Length::Fixed(6.0)).height(Length::Fixed(6.0)).style(move |_| container::Style {
                        background: Some(Background::Color(pal.primary_bg_hover)),
                        border: Border { radius: 3.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
                    t(more_label, ty::SMALL, pal.primary_text, theme::medium()),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            } else {
                t(more_label, ty::SMALL, pal.primary_text, theme::medium()).into()
            };
            items_col = items_col.push(
                button(more_content)
                    .on_press(Message::InboxToggleBundle(bundle_key))
                    .padding([4, 8])
                    .style(row_style(Color::TRANSPARENT, None)),
            );
        }
        let _ = proj_name;
        return iced::widget::mouse_area(container(items_col).center_x(Length::Fill).padding([16, 16]))
            .on_enter(Message::Hover(Some(n.gid.clone())))
            .on_exit(Message::Hover(None))
            .into();
    }

    let obj = n.work_objects.first();
    let title = obj.map(|o| o.name.as_str()).unwrap_or("");
    let mentioned = crate::inbox::is_mention(n, me);
    let expanded = app.inbox_view.expand || app.inbox_expanded.contains(&n.gid);

    // 반응 줄 헬퍼: count == 0 인 빈 👍 알약은 숨기고, 반응 추가 버튼은 유지
    let reaction_bar = |notif: &'a crate::ipc::Notification, target_sg: &'a str| -> Element<'a, Message> {
        let mut react_row = row![].spacing(6).align_y(Alignment::Center);
        if notif.story_num_likes > 0 {
            let like_fg = if notif.story_liked { pal.primary_text } else { pal.text_weak };
            react_row = react_row.push(
                button(t(format!("👍 {}", notif.story_num_likes), ty::SMALL, like_fg, theme::regular()))
                    .on_press(Message::InboxLikeStory(notif.gid.clone(), target_sg.to_string()))
                    .padding([2, 6])
                    .style(move |_, st| button::Style {
                        background: Some(Background::Color(if notif.story_liked { pal.selected_bg } else if matches!(st, button::Status::Hovered) { pal.bg_hover } else { Color::TRANSPARENT })),
                        border: Border { radius: 6.0.into(), width: 1.0, color: if notif.story_liked { pal.primary_bg } else { pal.border } },
                        ..Default::default()
                    }),
            );
        }
        for r in notif.story_reactions.iter().filter(|r| r.emoji_base != "👍" && r.count > 0) {
            react_row = react_row.push(
                container(t(format!("{} {}", r.emoji_base, r.count), ty::SMALL, pal.text_weak, theme::regular()))
                    .padding([2, 6])
                    .style(move |_| container::Style { border: Border { radius: 6.0.into(), width: 1.0, color: pal.border }, ..Default::default() }),
            );
        }
        let add_btn = button(Icon::EmojiAdd.view_hover(14.0, pal.icon, pal.icon_hover))
            .on_press(Message::InboxLikeStory(notif.gid.clone(), target_sg.to_string()))
            .padding([2, 4])
            .style(widgets::ghost_style(pal, 6.0, pal.icon));
        react_row = react_row.push(widgets::tip_top_delay(pal, add_btn, if ko { "반응 추가" } else { "Add reaction" }, 500));
        container(react_row).padding(Padding { top: 4.0, ..Padding::ZERO }).into()
    };

    let comment_body = |notif: &'a crate::ipc::Notification, exp: bool| -> (Element<'a, Message>, bool) {
        let rich_key = format!("inbox:{}", notif.gid);
        match app.rich.get(&rich_key) {
            Some(blocks) => (crate::html::view_preview(app, blocks, if exp { 100 } else { 3 }), blocks.len() > 3),
            None => {
                let txt = notif.story_text.trim();
                let long = txt.chars().count() > 220;
                let shown = if exp { txt.to_string() } else { ellipsize(txt, 220) };
                (t(shown, (14.0, 22.0), pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).into(), long)
            }
        }
    };

    let task_gid_str = obj.map(|o| o.gid.as_str()).unwrap_or("");
    let is_thread = !card.thread.is_empty() || n.thread_parent.is_some();
    // 스레드 루트 댓글 탐색: card.thread 안의 최상위 댓글 알림 우선, 없으면 데몬 보강 thread_parent, 마지막으로 card.thread.last()
    let thread_root_notif: Option<&crate::ipc::Notification> = if is_thread {
        card.thread
            .iter()
            .rev()
            .copied()
            .find(|tn| {
                tn.story_resource_subtype == "comment_added"
                    && tn.story_anchor_gid.as_deref().is_none_or(|a| a.is_empty() || a == task_gid_str)
            })
    } else {
        None
    };
    let thread_root_parent: Option<&crate::ipc::ThreadComment> = if is_thread && thread_root_notif.is_none() {
        card.thread.iter().find_map(|tn| tn.thread_parent.as_ref()).or(n.thread_parent.as_ref())
    } else {
        None
    };

    // 본문: 스레드(CommentEnvelope: 첫 댓글 + 들여쓴 최신 대댓글 또는 반응 알림) / 단독 반응·좋아요 / 단일 댓글 / 시스템·규칙 알림
    let activity: Element<Message> = if is_thread {
        // 웹 스레드 카드: "Thread with <참여자>" + 스레드 첫 댓글 + 들여쓴 최신 하위 스토리(답글 또는 반응)
        let mut participants: Vec<crate::ipc::UserRef> = Vec::new();
        if let Some(rn) = thread_root_notif
            && let Some(u) = &rn.created_by
        {
            participants.push(u.clone());
        } else if let Some(tp) = thread_root_parent
            && let Some(u) = &tp.created_by
        {
            participants.push(u.clone());
        }
        for tn in card.thread.iter().rev() {
            if let Some(u) = &tn.created_by && !participants.iter().any(|p| p.gid == u.gid) {
                participants.push(u.clone());
            }
        }
        if participants.is_empty() && let Some(u) = who {
            participants.push(u.clone());
        }
        // 웹 실측: 알림을 받은 나도 스레드 팔로워라 실명으로 맨 뒤에 붙고("Thread with Ryan and Sam"),
        // 3명부터는 앞 두 명 + "and N other(s)"("Thread with david, Ryan, and 1 other")
        if let Some(m) = app.me.as_ref()
            && !participants.iter().any(|p| p.gid == m.gid)
        {
            participants.push(crate::ipc::UserRef { gid: m.gid.clone(), name: m.name.clone(), ..Default::default() });
        }
        let names: Vec<&str> = participants.iter().map(|p| p.name.as_str()).filter(|x| !x.is_empty()).collect();
        let who_list = match names.as_slice() {
            [] => who_name.to_string(),
            [a] => a.to_string(),
            [a, b] => if ko { format!("{a}, {b}") } else { format!("{a} and {b}") },
            [a, b, rest @ ..] => {
                let n = rest.len();
                if ko {
                    format!("{a}, {b} 외 {n}명")
                } else if n == 1 {
                    format!("{a}, {b}, and 1 other")
                } else {
                    format!("{a}, {b}, and {n} others")
                }
            }
        };
        let thread_hdr = row![
            Icon::Comment.view(12.0, pal.text_weak),
            t(
                if ko { format!("{who_list}님과의 스레드") } else { format!("Thread with {who_list}") },
                ty::SMALL,
                pal.text_weak,
                theme::regular(),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let latest = card.thread.first().copied().unwrap_or(n);
        let first_block: Element<Message> = if let Some(first) = thread_root_notif.filter(|f| f.gid != latest.gid) {
            let f_who = first.created_by.as_ref().map(|u| u.name.as_str()).unwrap_or("");
            let f_when = dates::relative_time(&first.created_at, app.lang);
            let f_exp = app.inbox_view.expand || app.inbox_expanded.contains(&first.gid);
            let (f_body, f_can_expand) = comment_body(first, f_exp);
            let mut fc = column![
                row![t(f_who, (14.0, 20.0), pal.text, theme::semibold()), t(format!(" · {f_when}"), ty::SMALL, pal.text_weak, theme::regular())].align_y(Alignment::Center),
                f_body,
            ]
            .spacing(2);
            if f_can_expand {
                fc = fc.push(
                    button(t(if f_exp { if ko { "접기" } else { "See less" } } else if ko { "더 보기" } else { "See more" }, ty::SMALL, pal.primary_text, theme::regular()))
                        .on_press(Message::InboxToggleExpand(first.gid.clone()))
                        .padding([2, 0])
                        .style(row_style(Color::TRANSPARENT, None)),
                );
            }
            fc.into()
        } else if let Some(tp) = thread_root_parent {
            let f_who = tp.created_by.as_ref().map(|u| u.name.as_str()).unwrap_or("");
            let f_when = dates::relative_time(&tp.created_at, app.lang);
            let tp_key = format!("tp:{}", tp.gid);
            let f_exp = app.inbox_view.expand || app.inbox_expanded.contains(&tp_key);
            let f_raw = tp.text.trim();
            let f_long = f_raw.chars().count() > 220;
            let f_txt = if f_exp { f_raw.to_string() } else { ellipsize(f_raw, 220) };
            let mut fc = column![
                row![t(f_who, (14.0, 20.0), pal.text, theme::semibold()), t(format!(" · {f_when}"), ty::SMALL, pal.text_weak, theme::regular())].align_y(Alignment::Center),
                t(f_txt, (14.0, 22.0), pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
            ]
            .spacing(2);
            if f_long {
                fc = fc.push(
                    button(t(if f_exp { if ko { "접기" } else { "See less" } } else if ko { "더 보기" } else { "See more" }, ty::SMALL, pal.primary_text, theme::regular()))
                        .on_press(Message::InboxToggleExpand(tp_key))
                        .padding([2, 0])
                        .style(row_style(Color::TRANSPARENT, None)),
                );
            }
            fc.into()
        } else {
            space().height(0).into()
        };

        let l_av: Element<Message> = match &latest.created_by {
            Some(u) => app.avatar(&u.gid, &u.name, u.photo.as_deref(), 22.0),
            None => app.empty_avatar(22.0),
        };
        let l_who = latest.created_by.as_ref().map(|u| u.name.as_str()).unwrap_or("");
        let l_when = dates::relative_time(&latest.created_at, app.lang);
        let l_exp = app.inbox_view.expand || app.inbox_expanded.contains(&latest.gid);
        let latest_is_reaction = latest.story_resource_subtype == "story_reaction_added" || latest.story_resource_subtype == "comment_liked";
        let latest_inner = if latest_is_reaction {
            let phrase = crate::i18n::activity(
                app.lang,
                if latest.story_resource_subtype == "comment_liked" { "liked your comment" } else { "reacted to your comment" },
            );
            let mut lc = column![
                row![
                    t(l_who, (14.0, 20.0), pal.text, theme::semibold()),
                    t(format!(" {phrase}"), (14.0, 20.0), pal.text_weak, theme::regular()),
                    t(format!(" · {l_when}"), ty::SMALL, pal.text_weak, theme::regular()),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(4);
            let raw_quote = latest.story_target_text.trim();
            if !raw_quote.is_empty() {
                let long = raw_quote.chars().count() > 220;
                let shown = if l_exp { raw_quote.to_string() } else { ellipsize(raw_quote, 220) };
                lc = lc.push(
                    t(format!("\"{shown}\""), (14.0, 20.0), pal.text_weak, theme::regular())
                        .wrapping(iced::widget::text::Wrapping::Word),
                );
                if long {
                    lc = lc.push(
                        button(t(if l_exp { if ko { "접기" } else { "See less" } } else if ko { "더 보기" } else { "See more" }, ty::SMALL, pal.primary_text, theme::regular()))
                            .on_press(Message::InboxToggleExpand(latest.gid.clone()))
                            .padding([2, 0])
                            .style(row_style(Color::TRANSPARENT, None)),
                    );
                }
            }
            if let Some(sg) = latest.story_target_gid.as_deref().or(latest.story_gid.as_deref()).filter(|s| !s.is_empty()) {
                lc = lc.push(reaction_bar(latest, sg));
            }
            lc
        } else {
            let edited = if latest.story_is_edited { if ko { " (수정됨)" } else { " (edited)" } } else { "" };
            let (l_body, l_can_expand) = comment_body(latest, l_exp);
            let mut lc = column![
                row![t(l_who, (14.0, 20.0), pal.text, theme::semibold()), t(format!(" · {l_when}{edited}"), ty::SMALL, pal.text_weak, theme::regular())].align_y(Alignment::Center),
                l_body,
            ]
            .spacing(2);
            if l_can_expand {
                lc = lc.push(
                    button(t(if l_exp { if ko { "접기" } else { "See less" } } else if ko { "더 보기" } else { "See more" }, ty::SMALL, pal.primary_text, theme::regular()))
                        .on_press(Message::InboxToggleExpand(latest.gid.clone()))
                        .padding([2, 0])
                        .style(row_style(Color::TRANSPARENT, None)),
                );
            }
            if let Some(sg) = latest.story_gid.as_deref().filter(|s| !s.is_empty()) {
                lc = lc.push(reaction_bar(latest, sg));
            }
            lc
        };
        let indented_reply = container(
            row![
                container(space()).width(Length::Fixed(2.0)).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(pal.border)), ..Default::default() }),
                l_av,
                latest_inner,
            ]
            .spacing(8)
            .align_y(Alignment::Start)
            .height(Length::Shrink),
        )
        .padding(Padding { left: 8.0, top: 6.0, ..Padding::ZERO });

        column![thread_hdr, first_block, indented_reply].spacing(6).into()
    } else if n.story_resource_subtype == "story_reaction_added" || n.story_resource_subtype == "comment_liked" {
        let phrase = crate::i18n::activity(
            app.lang,
            if n.story_resource_subtype == "comment_liked" { "liked your comment" } else { "reacted to your comment" },
        );
        let header_line = row![
            t(who_name, (14.0, 20.0), pal.text, theme::semibold()),
            t(format!(" {phrase}"), (14.0, 20.0), pal.text_weak, theme::regular()),
            t(format!(" · {when}"), ty::SMALL, pal.text_weak, theme::regular()),
        ]
        .align_y(Alignment::Center);
        let mut col = column![header_line].spacing(4);
        let raw_quote = n.story_target_text.trim();
        if !raw_quote.is_empty() {
            let long = raw_quote.chars().count() > 220;
            let shown = if expanded { raw_quote.to_string() } else { ellipsize(raw_quote, 220) };
            col = col.push(
                t(format!("\"{shown}\""), (14.0, 20.0), pal.text_weak, theme::regular())
                    .wrapping(iced::widget::text::Wrapping::Word),
            );
            if long {
                col = col.push(
                    button(t(if expanded { if ko { "접기" } else { "See less" } } else if ko { "더 보기" } else { "See more" }, ty::SMALL, pal.primary_text, theme::regular()))
                        .on_press(Message::InboxToggleExpand(n.gid.clone()))
                        .padding([2, 0])
                        .style(row_style(Color::TRANSPARENT, None)),
                );
            }
        }
        if let Some(sg) = n.story_target_gid.as_deref().or(n.story_gid.as_deref()).filter(|s| !s.is_empty()) {
            col = col.push(reaction_bar(n, sg));
        }
        col.into()
    } else if n.story_resource_subtype == "comment_added" {
        let edited = if n.story_is_edited { if ko { " (수정됨)" } else { " (edited)" } } else { "" };
        let header_line = if mentioned {
            row![
                t(who_name, (14.0, 20.0), pal.text, theme::semibold()),
                t(if ko { "님이 나를 멘션했습니다" } else { " mentioned you" }, ty::SMALL, pal.text_weak, theme::regular()),
                t(format!(" · {when}{edited}"), ty::SMALL, pal.text_weak, theme::regular()),
            ]
            .align_y(Alignment::Center)
        } else {
            row![
                t(who_name, (14.0, 20.0), pal.text, theme::semibold()),
                t(format!(" · {when}{edited}"), ty::SMALL, pal.text_weak, theme::regular()),
            ]
            .align_y(Alignment::Center)
        };
        let (body_el, can_expand) = comment_body(n, expanded);
        let mut col = column![header_line, body_el].spacing(4);
        if can_expand {
            col = col.push(
                button(t(if expanded { if ko { "접기" } else { "See less" } } else if ko { "더 보기" } else { "See more" }, ty::SMALL, pal.primary_text, theme::regular()))
                    .on_press(Message::InboxToggleExpand(n.gid.clone()))
                    .padding([2, 0])
                    .style(row_style(Color::TRANSPARENT, None)),
            );
        }
        if let Some(sg) = n.story_gid.as_deref().filter(|s| !s.is_empty()) {
            col = col.push(reaction_bar(n, sg));
        }
        col.into()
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

    let task_icon: Element<Message> = match obj {
        Some(o) => work_obj_icon(pal, o),
        None => Icon::CheckCircle.view(16.0, pal.icon).into(),
    };
    let mut head = row![
        task_icon,
        t(ellipsize(title, 76), (16.0, 24.0), pal.text, theme::regular()),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if card.unread_comment_count > 0 {
        let c = card.unread_comment_count;
        let tip = if ko {
            format!("새 댓글 {c}개")
        } else if c == 1 {
            "1 new comment".into()
        } else {
            format!("{c} new comments")
        };
        head = head.push(widgets::tip_top(
            pal,
            row![Icon::Comment.view(12.0, pal.text_weak), t(c.to_string(), ty::SMALL, pal.text_weak, theme::regular())]
                .spacing(3)
                .align_y(Alignment::Center),
            tip,
        ));
    }

    // hover 시 북마크(W) · 안 읽음 · 보관(E)
    if let Some(o) = obj.filter(|_| app.hovered.as_deref() == Some(n.gid.as_str())) {
        let marked = app.local.bookmarks.contains(&n.gid);
        let archived = app.local.archived.contains(&n.gid);
        let bookmark_btn = button(row![Icon::PStar.view(12.0, if marked { pal.primary_text } else { pal.icon }), t(if ko { "북마크" } else { "Bookmark" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
            .on_press(Message::BookmarkCard(o.gid.clone()))
            .padding([2, 6])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
        head = head.push(widgets::tip_top_k(
            pal,
            bookmark_btn,
            if marked {
                if ko { "북마크에서 제거" } else { "Remove from bookmarks" }
            } else if ko {
                "북마크에 추가"
            } else {
                "Add to bookmarks"
            },
            &["W"],
        ));
        if card.unread_count == 0 && n.is_read {
            head = head.push(
                button(row![Icon::Bell.view(12.0, pal.icon), t(if ko { "안 읽음" } else { "Unread" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
                    .on_press(Message::InboxMarkUnread(o.gid.clone()))
                    .padding([2, 6])
                    .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
            );
        }
        let archive_btn = button(row![Icon::Check.view(12.0, pal.icon), t(if archived { if ko { "보관 해제" } else { "Unarchive" } } else if ko { "보관" } else { "Archive" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
            .on_press(Message::ArchiveCard(o.gid.clone()))
            .padding([2, 6])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
        head = head.push(widgets::tip_top_k(
            pal,
            archive_btn,
            if archived {
                if ko { "보관 해제" } else { "Unarchive" }
            } else if ko {
                "보관"
            } else {
                "Archive"
            },
            &["E"],
        ));
    }
    if card.unread_count > 0 || !n.is_read {
        head = head.push(unread_dot(10.0, if ko { "안 읽음".into() } else { "Unread".into() }));
    }

    let context_row: Option<Element<Message>> = match (&n.project, &n.parent_task) {
        (Some(p), Some(pt)) => Some(
            row![
                widgets::swatch(p.color.as_deref(), 8.0, 2.0),
                t(ellipsize(&p.name, 40), ty::SMALL, pal.text_weak, theme::regular()),
                t("›", ty::SMALL, pal.text_weak, theme::regular()),
                work_obj_icon(pal, pt),
                t(ellipsize(&pt.name, 42), ty::SMALL, pal.text_weak, theme::regular()),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        ),
        (Some(p), None) => Some(
            row![widgets::swatch(p.color.as_deref(), 8.0, 2.0), t(ellipsize(&p.name, 60), ty::SMALL, pal.text_weak, theme::regular())]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
        ),
        (None, Some(pt)) => Some(
            row![work_obj_icon(pal, pt), t(ellipsize(&pt.name, 60), ty::SMALL, pal.text_weak, theme::regular())]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
        ),
        (None, None) => None,
    };
    let head: Element<Message> = match context_row {
        Some(ctx) => column![ctx, head].spacing(4).into(),
        None => head.into(),
    };
    // 웹 실측: 반응 알림은 행위자 아바타 오른쪽 아래에 반응 이모지, 단독 댓글 알림은 말풍선 배지(스레드 카드·규칙 알림엔 없음)
    let badge: Option<Element<Message>> = if is_rule || is_thread {
        None
    } else if n.story_resource_subtype == "story_reaction_added" || n.story_resource_subtype == "comment_liked" {
        let emoji = n.story_reactions.iter().find(|r| r.count > 0).map(|r| r.emoji_base.clone()).unwrap_or_else(|| "👍".into());
        Some(t(emoji, (9.0, 12.0), pal.text, theme::regular()).into())
    } else if n.story_resource_subtype == "comment_added" {
        Some(Icon::Comment2.view(9.0, pal.bg).into())
    } else if n.story_resource_subtype == "marked_complete" {
        // 웹 실측: "completed this task" 는 초록 원 안의 흰 체크
        Some(Icon::Check.view(9.0, pal.bg).into())
    } else {
        None
    };
    // 웹 실측: 스레드 카드 왼쪽 아바타는 스레드 첫 댓글 작성자(답글·반응 작성자는 들여쓴 영역 쪽에)
    let thread_first_author = thread_root_notif
        .and_then(|f| f.created_by.as_ref())
        .or_else(|| thread_root_parent.and_then(|tp| tp.created_by.as_ref()))
        .or_else(|| card.thread.last().and_then(|f| f.created_by.as_ref()));
    let avatar: Element<Message> = match (is_thread, thread_first_author) {
        (true, Some(u)) => app.avatar(&u.gid, &u.name, u.photo.as_deref(), 28.0),
        _ => avatar,
    };
    let avatar: Element<Message> = match badge {
        Some(b) => {
            let chip_bg = match n.story_resource_subtype.as_str() {
                "comment_added" => pal.text_weak,
                "marked_complete" => pal.success_icon,
                _ => pal.bg,
            };
            let chip = container(b).center(Length::Fixed(16.0)).style(move |_| container::Style {
                background: Some(Background::Color(chip_bg)),
                border: Border { radius: 8.0.into(), width: 1.5, color: pal.bg },
                ..Default::default()
            });
            iced::widget::stack![
                container(avatar).width(Length::Fixed(34.0)).height(Length::Fixed(34.0)),
                container(chip).align_right(Length::Fixed(34.0)).align_bottom(Length::Fixed(34.0)),
            ]
            .into()
        }
        None => avatar,
    };
    let content: Element<Message> = if app.inbox_view.compact {
        let line = format!("{who_name} · {}", ellipsize(n.story_text.trim(), 90));
        column![head, t(line, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).width(Length::Fill).max_width(800.0).into()
    } else {
        column![head, row![avatar, activity].spacing(12).align_y(Alignment::Start)].spacing(14).width(Length::Fill).max_width(800.0).into()
    };
    let pad = if app.inbox_view.compact { 10 } else { 18 };
    let target = obj.filter(|o| o.resource_type == "task").map(|o| Message::OpenNotification(o.gid.clone()));
    let key_gid = obj.map(|o| o.gid.as_str()).unwrap_or(n.gid.as_str());
    let selected = app.tab().selected.as_deref() == Some(key_gid);
    let mut b = button(container(content).center_x(Length::Fill).padding([pad, 16]))
        .width(Length::Fill)
        .padding(0)
        .style(row_style(pal.bg_hover, selected.then_some(pal.selected_bg)));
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
    let anchor: Element<Message> = if open { b } else { widgets::tip_top(pal, b, if ko { "작업" } else { "Actions" }) };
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
    crate::popover::popover(anchor, menu, Message::HomeMenu(None)).into()
}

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

fn mini_task<'a>(app: &'a App, task: &'a TaskRow, show_assignee: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let mut r = row![
        list::status_mark(app, task, 16.0),
        t(ellipsize(&task.name, 78), (14.0, 20.0), if task.completed { pal.text_weak } else { pal.text }, theme::regular()),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if show_assignee && let Some(a) = &task.assignee {
        r = r.push(app.avatar(&a.gid, &a.name, a.photo.as_deref(), 20.0));
    }
    if let Some(p) = task.projects.first().or_else(|| task.parent_projects.first()) {
        r = r.push(list::project_chip_icon(app, &ellipsize(&p.name, 10), p.color.as_deref(), p.icon.as_deref()));
    }
    let due_raw = task.due_on.as_deref().or(task.due_at.as_deref());
    let due_el: Element<Message> = match due_raw {
        Some(_) => list::due_text(app, due_raw),
        None => widgets::tip_top(pal, list::due_text(app, None), if ko { "마감일 추가" } else { "Add due date" }),
    };
    r = r.push(due_el);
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
    let me_gid = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");

    let stat = |icon: Icon, label: String| -> Element<'_, Message> {
        row![icon.view(12.0, pal.text_weak), t(label, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center).into()
    };
    let cutoff = dates::home_period_start(today, app.home_period);
    let completed_count = app
        .my_tasks
        .as_ref()
        .map(|l| {
            l.tasks
                .iter()
                .filter(|t| t.completed && t.completed_at.as_deref().and_then(dates::parse).is_some_and(|d| d >= cutoff))
                .count()
        })
        .unwrap_or(0);
    // 실제 협업자 수 집계(내 작업의 followers 중 나 제외 고유 수)
    let collab_count = app
        .my_tasks
        .as_ref()
        .map(|l| {
            let mut uniq = std::collections::HashSet::new();
            for t in &l.tasks {
                for f in &t.followers {
                    if f.gid != me_gid {
                        uniq.insert(f.gid.as_str());
                    }
                }
            }
            uniq.len()
        })
        .unwrap_or(0);

    let period_lbl = match (app.home_period, ko) {
        (1, true) => "이번 달",
        (1, false) => "My month",
        (_, true) => "이번 주",
        (_, false) => "My week",
    };
    let period_open = app.home_menu == Some(4);
    let period_btn = crate::popover::popover(
        button(row![t(period_lbl, ty::SMALL, pal.text_weak, theme::regular()), Icon::ChevronDown.view(12.0, pal.text_weak)].spacing(4).align_y(Alignment::Center))
            .on_press(Message::HomeMenu(if period_open { None } else { Some(4) }))
            .padding([4, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
        period_open.then(|| {
            container(
                column![
                    home_item(app, app.home_period == 0, if ko { "이번 주" } else { "My week" }, Message::HomePeriod(0)),
                    home_item(app, app.home_period == 1, if ko { "이번 달" } else { "My month" }, Message::HomePeriod(1)),
                ]
                .padding(4),
            )
            .width(Length::Fixed(160.0))
            .style(widgets::menu_style(pal))
            .into()
        }),
        Message::HomeMenu(None),
    );
    let collab_lbl = if ko {
        format!("협업자 {collab_count}명")
    } else if collab_count == 1 {
        "1 collaborator".into()
    } else {
        format!("{collab_count} collaborators")
    };
    let head = row![
        column![
            t(dates::home_date(app.lang, s), (14.0, 20.0), pal.text, theme::medium()),
            t(greeting(app), (32.0, 40.0), pal.text, theme::regular()),
        ]
        .spacing(4),
        space::horizontal(),
        row![
            period_btn,
            stat(Icon::Check, if ko { format!("완료한 작업 {completed_count}개") } else { format!("{completed_count} {} completed", crate::i18n::en_plural(completed_count, "task", "tasks")) }),
            stat(Icon::Users, collab_lbl),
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
        None => match app.my_tasks_error.as_deref() {
            Some(err) => error_note(app, err, Message::Refresh),
            None => crate::loading::home_tasks(app),
        },
        Some(l) => {
            let due = |t: &TaskRow| t.due_at.as_deref().or(t.due_on.as_deref()).and_then(dates::parse);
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
                col = col.push(mini_task(app, task, false));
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

    // Projects 위젯
    let proj_head = row![
        t(s.projects, ty::H5, pal.text, theme::medium()),
        space().width(16),
        {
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
            .on_press(Message::Navigate(Page::Projects))
            .padding([2, 4])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
        space::horizontal(),
        widget_more(app, 2, vec![(Icon::Plus, if ko { "새 프로젝트" } else { "New project" }, Message::OpenDialog(crate::dialogs::Kind::NewProject, String::new()))]),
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
    let mut items: Vec<Element<Message>> = vec![tile(create_tile.into(), if ko { "프로젝트 생성".into() } else { "Create project".into() }, Message::OpenDialog(crate::dialogs::Kind::NewProject, String::new()))];
    let mut seen = std::collections::HashSet::new();
    let starred_only = app.home_proj_starred;
    let local_starred: Vec<crate::ipc::ProjectRef> = app.local.starred.iter().map(|lp| lp.to_ref()).collect();
    for p in app
        .sidebar
        .favorites
        .iter()
        .chain(local_starred.iter())
        .chain(app.sidebar.projects.iter().filter(|_| !starred_only))
    {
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

    // Tasks I've assigned 위젯
    let week_end = {
        use chrono::Datelike;
        today + chrono::Duration::days(6 - today.weekday().num_days_from_sunday() as i64)
    };
    let mine: Vec<&TaskRow> = match &app.assigned {
        Some(Ok(v)) => v.iter().filter(|t| t.assignee.as_ref().is_some_and(|a| a.gid != me_gid)).collect(),
        _ => Vec::new(),
    };
    let due = |t: &TaskRow| t.due_at.as_deref().or(t.due_on.as_deref()).and_then(dates::parse);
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
    let assigned_body: Element<Message> = if let Some(Err(_)) = &app.assigned {
        container(
            column![
                t(if ko { "이 위젯은 Asana 유료 워크스페이스 검색 API 가 필요합니다." } else { "This widget requires Asana's paid search API." }, ty::SMALL, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                button(t(if ko { "웹에서 보기" } else { "Open in browser" }, ty::SMALL, pal.text, theme::regular()))
                    .on_press(Message::OpenUrl("https://app.asana.com/0/home".into()))
                    .padding([6, 12])
                    .style(widgets::secondary_style(pal)),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else if shown.is_empty() {
        let empty_msg = match (app.assigned_tab, ko) {
            (1, true) => "예정된 배정 작업이 여기에 표시됩니다.",
            (1, false) => "Upcoming tasks you assign will show up here.",
            (2, true) => "기한이 지난 배정 작업이 없습니다.",
            (2, false) => "No overdue assigned tasks.",
            (3, true) => "최근 완료된 배정 작업이 여기에 표시됩니다.",
            (3, false) => "Completed tasks you assigned will show up here.",
            (_, true) => "이번 주 마감인 배정한 작업이 여기에 표시됩니다.",
            (_, false) => "Tasks you assign that are due this week will show up here.",
        };
        container(
            column![
                container(Icon::Check.view(28.0, pal.icon)).center(Length::Fixed(52.0)).style(move |_| container::Style {
                    border: Border { radius: 26.0.into(), width: 1.5, color: pal.border_hover },
                    ..Default::default()
                }),
                t(empty_msg, (14.0, 20.0), pal.text_weak, theme::regular()),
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
            col = col.push(mini_task(app, task, true));
        }
        scrollable(col).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)).into()
    };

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

// ---------- 검색 결과 ----------

pub fn search<'a>(app: &'a App, title: &'a str, query: &'a str, created_by_me: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let web_url = crate::search::web_url(query, created_by_me);
    let count = match &app.search_page_tasks {
        Some(l) if ko => format!("{}건", l.tasks.len()),
        Some(l) => format!("{} {}", l.tasks.len(), crate::i18n::en_plural(l.tasks.len(), "result", "results")),
        None => String::new(),
    };
    let open_label = if ko { "브라우저에서 열기" } else { "Open in browser" };
    let head_row = |(chars, labeled): (usize, bool)| -> Element<'a, Message> {
        let open = header_button(app, Icon::Open, open_label, Message::OpenUrl(web_url.clone()), false, labeled);
        let name = t(ellipsize(title, chars), ty::H5, pal.text, theme::medium());
        row![
            Icon::Search.view(20.0, pal.icon),
            widgets::tip_if_truncated(pal, name, title, chars, iced::widget::tooltip::Position::Bottom),
            t(count.clone(), ty::SMALL, pal.text_weak, theme::regular()),
            space::horizontal(),
            widgets::icon_button(pal, Icon::Refresh, 14.0, 28.0, Message::Refresh),
            if labeled { open } else { widgets::tip_bottom(pal, open, open_label) },
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding(Padding { top: 14.0, bottom: 12.0, left: 24.0, right: 24.0 })
        .into()
    };
    let head = column![
        crate::fit::fit([(60, true), (40, true), (40, false), (24, false), (10, false)].into_iter().map(head_row).collect()),
        widgets::divider(pal.border),
    ];

    let body: Element<Message> = if let Some(err) = &app.search_page_error {
        container(
            column![
                t(err.as_str(), ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                row![
                    small_button(app, Icon::Refresh, if ko { "다시 시도" } else { "Retry" }, Message::Refresh),
                    small_button(app, Icon::Open, if ko { "브라우저에서 열기" } else { "Open in browser" }, Message::OpenUrl(web_url)),
                ]
                .spacing(8),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else {
        match &app.search_page_tasks {
            None => crate::loading::list(app, false),
            Some(l) if l.tasks.is_empty() => container(
                t(if ko { "검색 결과가 없습니다." } else { "No matching tasks." }, ty::BODY, pal.text_weak, theme::regular()),
            )
            .center(Length::Fill)
            .into(),
            Some(l) => {
                let bar = |compact: bool| {
                    row![
                        space::horizontal(),
                        crate::toolbar::tools(app, compact),
                        container(widgets::vline(pal.border_strong, 16.0)).padding([0, 4]),
                        crate::toolbar::options(app, compact),
                    ]
                    .spacing(4)
                    .padding(Padding { top: 10.0, bottom: 10.0, left: 24.0, right: 24.0 })
                    .align_y(Alignment::Center)
                    .into()
                };
                column![crate::fit::fit(vec![bar(false), bar(true)]), list::view(app, l, Kind::Search)].into()
            }
        }
    };

    column![head, body].into()
}

// ---------- 프로젝트 전체 목록 ----------

pub fn projects<'a>(app: &'a App) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let q = app.projects_filter.trim().to_lowercase();
    let filtered: Vec<&crate::ipc::ProjectSummary> = app
        .projects_list
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter(|p| {
            if q.is_empty() {
                return true;
            }
            p.name.to_lowercase().contains(&q)
                || p.team.as_ref().is_some_and(|tm| tm.name.to_lowercase().contains(&q))
                || p.owner.as_ref().is_some_and(|o| o.name.to_lowercase().contains(&q))
        })
        .collect();

    let count_badge: Element<Message> = match &app.projects_list {
        Some(all) => {
            let label = if q.is_empty() {
                if ko { format!("{}개", all.len()) } else { format!("{} {}", all.len(), crate::i18n::en_plural(all.len(), "project", "projects")) }
            } else if ko {
                format!("{} / {}개", filtered.len(), all.len())
            } else {
                format!("{} of {}", filtered.len(), all.len())
            };
            t(label, ty::SMALL, pal.text_weak, theme::regular()).into()
        }
        None => space().width(0).into(),
    };

    let new_btn = button(row![Icon::Plus.view(12.0, Color::WHITE), t(if ko { "새 프로젝트" } else { "New project" }, ty::SMALL, Color::WHITE, theme::medium())].spacing(6).align_y(Alignment::Center))
        .on_press(Message::OpenDialog(crate::dialogs::Kind::NewProject, String::new()))
        .padding([6, 12])
        .style(widgets::primary_style(pal));

    let head = column![
        row![
            Icon::Clipboard.view(20.0, pal.icon),
            t(app.s.projects, ty::H5, pal.text, theme::medium()),
            count_badge,
            space::horizontal(),
            widgets::icon_button(pal, Icon::Refresh, 14.0, 28.0, Message::Refresh),
            new_btn,
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding(Padding { top: 14.0, bottom: 12.0, left: 24.0, right: 24.0 }),
        widgets::divider(pal.border),
    ];

    let filter_input = text_input(
        if ko { "프로젝트 이름·팀·소유자 검색…" } else { "Filter projects by name, team, or owner…" },
        &app.projects_filter,
    )
    .id("projects-filter")
    .on_input(Message::ProjectsFilter)
    .size(14)
    .padding([7, 10])
    .font(theme::regular())
    .style(move |_, st| text_input::Style {
        background: Background::Color(pal.bg),
        border: Border {
            radius: 6.0.into(),
            width: 1.0,
            color: if matches!(st, text_input::Status::Focused { .. }) { pal.primary_bg } else { pal.border_strong },
        },
        icon: pal.icon,
        placeholder: pal.text_disabled,
        value: pal.text,
        selection: pal.selected_bg,
    });
    let mut filter_bar = row![Icon::Search.view(14.0, pal.text_weak), container(filter_input).width(Length::Fixed(320.0))]
        .spacing(8)
        .align_y(Alignment::Center);
    if !app.projects_filter.is_empty() {
        filter_bar = filter_bar.push(widgets::icon_button(pal, Icon::Close, 12.0, 24.0, Message::ProjectsFilter(String::new())));
    }
    let toolbar = container(filter_bar).padding(Padding { top: 12.0, bottom: 12.0, left: 24.0, right: 24.0 });

    let body: Element<Message> = if let Some(err) = &app.projects_list_error {
        container(
            column![
                t(err.as_str(), ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                small_button(app, Icon::Refresh, if ko { "다시 시도" } else { "Retry" }, Message::Refresh),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else {
        match &app.projects_list {
            None => crate::loading::table_list(app),
            Some(_) if filtered.is_empty() => container(
                t(
                    if q.is_empty() {
                        if ko { "표시할 프로젝트가 없습니다." } else { "No projects yet." }
                    } else if ko {
                        "조건에 맞는 프로젝트가 없습니다."
                    } else {
                        "No matching projects."
                    },
                    ty::BODY,
                    pal.text_weak,
                    theme::regular(),
                ),
            )
            .center(Length::Fill)
            .into(),
            Some(_) => {
                let col_head = row![
                    container(t(if ko { "프로젝트 이름" } else { "Project name" }, ty::SMALL, pal.text_weak, theme::medium())).width(Length::FillPortion(5)),
                    container(t(if ko { "팀" } else { "Team" }, ty::SMALL, pal.text_weak, theme::medium())).width(Length::FillPortion(2)),
                    container(t(if ko { "소유자" } else { "Owner" }, ty::SMALL, pal.text_weak, theme::medium())).width(Length::FillPortion(2)),
                    container(t(if ko { "상태" } else { "Status" }, ty::SMALL, pal.text_weak, theme::medium())).width(Length::FillPortion(2)),
                ]
                .spacing(12)
                .padding(Padding { top: 6.0, bottom: 6.0, left: 24.0, right: 24.0 })
                .align_y(Alignment::Center);

                let mut rows = column![col_head, widgets::divider(pal.border)].spacing(0);
                for p in filtered {
                    let team_name = p.team.as_ref().map(|tm| tm.name.as_str()).unwrap_or("—");
                    let owner_el: Element<Message> = match &p.owner {
                        Some(o) => row![
                            app.avatar(&o.gid, &o.name, o.photo.as_deref(), 22.0),
                            t(ellipsize(&o.name, 20), ty::SMALL, pal.text, theme::regular()),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into(),
                        None => t("—", ty::SMALL, pal.text_weak, theme::regular()).into(),
                    };
                    let status_el: Element<Message> = match &p.status {
                        Some(st) if !st.status_type.is_empty() => {
                            let c = crate::dialogs::status_color(app, &st.status_type);
                            let lbl = crate::dialogs::status_label(app, &st.status_type);
                            let text = if lbl.is_empty() { st.title.as_str() } else { lbl };
                            container(
                                row![
                                    container(space()).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)).style(move |_| container::Style {
                                        background: Some(Background::Color(c)),
                                        border: Border { radius: 4.0.into(), ..Border::default() },
                                        ..Default::default()
                                    }),
                                    t(text, ty::SMALL, c, theme::medium()),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .padding([3, 8])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(pal.bg_hover)),
                                border: Border { radius: 10.0.into(), ..Border::default() },
                                ..Default::default()
                            })
                            .into()
                        }
                        _ => t("—", ty::SMALL, pal.text_weak, theme::regular()).into(),
                    };

                    let line = row![
                        container(
                            row![
                                crate::shell::project_icon(p.color.as_deref(), p.icon.as_deref(), 28.0, 15.0, 6.0),
                                t(ellipsize(&p.name, 48), ty::BODY, pal.text, theme::medium()),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::FillPortion(5)),
                        container(t(ellipsize(team_name, 24), ty::SMALL, pal.text_weak, theme::regular())).width(Length::FillPortion(2)),
                        container(owner_el).width(Length::FillPortion(2)),
                        container(status_el).width(Length::FillPortion(2)),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center);

                    rows = rows
                        .push(
                            button(line)
                                .on_press(Message::Navigate(Page::Project { gid: p.gid.clone(), name: p.name.clone() }))
                                .width(Length::Fill)
                                .padding(Padding { top: 10.0, bottom: 10.0, left: 24.0, right: 24.0 })
                                .style(row_style(Color::TRANSPARENT, None)),
                        )
                        .push(widgets::divider(pal.border));
                }

                scrollable(rows)
                    .height(Length::Fill)
                    .direction(crate::shell::thin_scrollbar())
                    .style(crate::shell::scroll_style(app.pal))
                    .into()
            }
        }
    };

    column![head, toolbar, body].into()
}

/// 포트폴리오 오류 문자열에서 402/403 접근 제한 여부를 판별해 안내 문구를 만든다.
fn portfolio_error_notice(ko: bool, err: &str) -> String {
    if matches!(crate::ipc::error_status(err), Some(402 | 403)) {
        if ko {
            format!("포트폴리오 기능에 접근할 수 없습니다(요금제 또는 권한 제한). 브라우저에서 확인해 주세요.\n({err})")
        } else {
            format!("Unable to access Portfolios due to plan or permission restrictions. Open in browser to view.\n({err})")
        }
    } else {
        err.to_string()
    }
}

/// 상태 배지(프로젝트 목록·포트폴리오 상세 공용).
fn status_badge<'a>(app: &'a App, st: &'a crate::ipc::ProjectStatus) -> Element<'a, Message> {
    let pal = app.pal;
    let c = crate::dialogs::status_color(app, &st.status_type);
    let lbl = crate::dialogs::status_label(app, &st.status_type);
    let text = if lbl.is_empty() { st.title.as_str() } else { lbl };
    container(
        row![
            container(space()).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)).style(move |_| container::Style {
                background: Some(Background::Color(c)),
                border: Border { radius: 4.0.into(), ..Border::default() },
                ..Default::default()
            }),
            t(text, ty::SMALL, c, theme::medium()),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([3, 8])
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.bg_hover)),
        border: Border { radius: 10.0.into(), ..Border::default() },
        ..Default::default()
    })
    .into()
}

/// 인앱 포트폴리오 전체 목록 페이지(사이드바 Portfolios).
pub fn portfolios(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let web_url = "https://app.asana.com/0/portfolios".to_string();

    let count_badge: Element<Message> = match &app.portfolios_list {
        Some(all) => {
            let label = if ko { format!("{}개", all.len()) } else { format!("{} {}", all.len(), crate::i18n::en_plural(all.len(), "portfolio", "portfolios")) };
            t(label, ty::SMALL, pal.text_weak, theme::regular()).into()
        }
        None => space().width(0).into(),
    };

    let new_btn = button(
        row![
            Icon::Plus.view(12.0, Color::WHITE),
            t(if ko { "새 포트폴리오" } else { "New portfolio" }, ty::SMALL, Color::WHITE, theme::medium()),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenDialog(crate::dialogs::Kind::NewPortfolio, String::new()))
    .padding([6, 12])
    .style(widgets::primary_style(pal));

    let head = column![
        row![
            Icon::Folder.view(20.0, pal.icon),
            t(app.s.portfolios, ty::H5, pal.text, theme::medium()),
            count_badge,
            space::horizontal(),
            widgets::icon_button(pal, Icon::Refresh, 14.0, 28.0, Message::Refresh),
            new_btn,
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding(Padding { top: 14.0, bottom: 12.0, left: 24.0, right: 24.0 }),
        widgets::divider(pal.border),
    ];

    let body: Element<Message> = if let Some(err) = &app.portfolios_list_error {
        container(
            column![
                t(portfolio_error_notice(ko, err), ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                row![
                    small_button(app, Icon::Refresh, if ko { "다시 시도" } else { "Retry" }, Message::Refresh),
                    small_button(app, Icon::Open, if ko { "브라우저에서 열기" } else { "Open in browser" }, Message::OpenUrl(web_url)),
                ]
                .spacing(8),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else {
        match &app.portfolios_list {
            None => crate::loading::table_list(app),
            Some(all) if all.is_empty() => container(
                t(
                    if ko { "표시할 포트폴리오가 없습니다." } else { "No portfolios yet." },
                    ty::BODY,
                    pal.text_weak,
                    theme::regular(),
                ),
            )
            .center(Length::Fill)
            .into(),
            Some(all) => {
                let mut rows = column![].spacing(0);
                for pf in all {
                    let line = row![
                        crate::shell::project_icon(pf.color.as_deref(), Some("folder"), 28.0, 15.0, 6.0),
                        t(ellipsize(&pf.name, 60), ty::BODY, pal.text, theme::medium()),
                        space::horizontal(),
                        Icon::ChevronRight.view(14.0, pal.text_weak),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);

                    rows = rows
                        .push(
                            button(line)
                                .on_press(Message::Navigate(Page::Portfolio { gid: pf.gid.clone(), name: pf.name.clone() }))
                                .width(Length::Fill)
                                .padding(Padding { top: 12.0, bottom: 12.0, left: 24.0, right: 24.0 })
                                .style(row_style(Color::TRANSPARENT, None)),
                        )
                        .push(widgets::divider(pal.border));
                }
                scrollable(rows)
                    .height(Length::Fill)
                    .direction(crate::shell::thin_scrollbar())
                    .style(crate::shell::scroll_style(app.pal))
                    .into()
            }
        }
    };

    column![head, body].into()
}

/// 인앱 개별 포트폴리오 상세 페이지.
pub fn portfolio<'a>(app: &'a App, gid: &'a str, fallback_name: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let detail = app.portfolio_details.get(gid);
    let title = detail
        .map(|d| d.name.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| (!fallback_name.is_empty()).then_some(fallback_name))
        .unwrap_or(app.s.portfolios);
    let color = detail.and_then(|d| d.color.as_deref());
    let web_url = detail
        .map(|d| d.permalink_url.as_str())
        .filter(|u| !u.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://app.asana.com/0/portfolio/{gid}/list"));

    let mut head_left = row![
        crate::shell::project_icon(color, Some("folder"), 30.0, 16.0, 7.0),
        t(ellipsize(title, 48), ty::H5, pal.text, theme::medium()),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if let Some(owner) = detail.and_then(|d| d.owner.as_ref()) {
        head_left = head_left.push(
            row![
                app.avatar(&owner.gid, &owner.name, owner.photo.as_deref(), 22.0),
                t(ellipsize(&owner.name, 20), ty::SMALL, pal.text_weak, theme::regular()),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    if let Some(st) = detail.and_then(|d| d.status.as_ref()).filter(|s| !s.status_type.is_empty()) {
        head_left = head_left.push(status_badge(app, st));
    }

    let add_btn = button(
        row![
            Icon::Plus.view(12.0, Color::WHITE),
            t(if ko { "프로젝트 추가" } else { "Add project" }, ty::SMALL, Color::WHITE, theme::medium()),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::PortfolioAddMenu(!app.portfolio_add_open))
    .padding([6, 12])
    .style(widgets::primary_style(pal));

    let head = column![
        row![
            head_left,
            space::horizontal(),
            add_btn,
            widgets::icon_button(pal, Icon::Refresh, 14.0, 28.0, Message::Refresh),
            widgets::icon_button(pal, Icon::Open, 14.0, 28.0, Message::OpenUrl(web_url.clone())),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(Padding { top: 14.0, bottom: 12.0, left: 24.0, right: 24.0 }),
        widgets::divider(pal.border),
    ];

    // + 프로젝트 추가 선택 드롭다운: 사이드바 프로젝트 중 미포함 항목만 표시
    let mut page_col = column![head].spacing(0);
    if app.portfolio_add_open {
        let existing: std::collections::HashSet<&str> = detail
            .map(|d| d.items.iter().map(|it| it.gid.as_str()).collect())
            .unwrap_or_default();
        let mut seen = std::collections::HashSet::new();
        let mut candidates: Vec<&crate::ipc::ProjectRef> = Vec::new();
        for p in app.sidebar.projects.iter().chain(app.sidebar.favorites.iter()) {
            if !existing.contains(p.gid.as_str()) && seen.insert(p.gid.as_str()) {
                candidates.push(p);
            }
        }

        let mut menu = column![
            row![
                t(if ko { "추가할 프로젝트 선택" } else { "Select a project to add" }, ty::SMALL, pal.text_weak, theme::medium()),
                space::horizontal(),
                widgets::icon_button(pal, Icon::Close, 12.0, 22.0, Message::PortfolioAddMenu(false)),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        if candidates.is_empty() {
            menu = menu.push(t(
                if ko { "추가할 수 있는 프로젝트가 없습니다." } else { "No available projects to add." },
                ty::SMALL,
                pal.text_weak,
                theme::regular(),
            ));
        } else {
            let mut list = column![].spacing(2);
            for p in candidates {
                list = list.push(
                    button(
                        row![
                            crate::shell::project_icon(p.color.as_deref(), p.icon.as_deref(), 20.0, 11.0, 5.0),
                            t(ellipsize(&p.name, 44), ty::BODY, pal.text, theme::regular()),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::PortfolioAddItem(gid.to_string(), p.gid.clone()))
                    .width(Length::Fill)
                    .padding([6, 8])
                    .style(widgets::ghost_style(pal, 6.0, pal.text)),
                );
            }
            menu = menu.push(
                scrollable(list)
                    .height(Length::Shrink)
                    .direction(crate::shell::thin_scrollbar())
                    .style(crate::shell::scroll_style(app.pal)),
            );
        }

        let panel = container(menu)
            .width(Length::Fill)
            .max_height(240.0)
            .padding(Padding { top: 10.0, bottom: 10.0, left: 24.0, right: 24.0 })
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg_hover)),
                ..Default::default()
            });
        page_col = page_col.push(panel).push(widgets::divider(pal.border));
    }

    let body: Element<Message> = if let Some(err) = app.portfolio_detail_errors.get(gid) {
        container(
            column![
                t(portfolio_error_notice(ko, err), ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                row![
                    small_button(app, Icon::Refresh, if ko { "다시 시도" } else { "Retry" }, Message::Refresh),
                    small_button(app, Icon::Open, if ko { "브라우저에서 열기" } else { "Open in browser" }, Message::OpenUrl(web_url)),
                ]
                .spacing(8),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else {
        match detail {
            None => crate::loading::table_list(app),
            Some(d) if d.items.is_empty() => container(
                t(
                    if ko { "이 포트폴리오에 포함된 항목이 없습니다." } else { "No items in this portfolio yet." },
                    ty::BODY,
                    pal.text_weak,
                    theme::regular(),
                ),
            )
            .center(Length::Fill)
            .into(),
            Some(d) => {
                let col_head = row![
                    container(t(if ko { "이름" } else { "Name" }, ty::SMALL, pal.text_weak, theme::medium())).width(Length::FillPortion(5)),
                    container(t(if ko { "소유자" } else { "Owner" }, ty::SMALL, pal.text_weak, theme::medium())).width(Length::FillPortion(2)),
                    container(t(if ko { "마감일" } else { "Due date" }, ty::SMALL, pal.text_weak, theme::medium())).width(Length::FillPortion(2)),
                    container(t(if ko { "상태" } else { "Status" }, ty::SMALL, pal.text_weak, theme::medium())).width(Length::FillPortion(2)),
                    space().width(28),
                ]
                .spacing(12)
                .padding(Padding { top: 8.0, bottom: 6.0, left: 24.0, right: 24.0 })
                .align_y(Alignment::Center);

                let mut rows = column![col_head, widgets::divider(pal.border)].spacing(0);
                for it in &d.items {
                    let is_portfolio = it.resource_type == "portfolio";
                    let nav = if is_portfolio {
                        Page::Portfolio { gid: it.gid.clone(), name: it.name.clone() }
                    } else {
                        Page::Project { gid: it.gid.clone(), name: it.name.clone() }
                    };
                    let icon_el = if is_portfolio {
                        crate::shell::project_icon(it.color.as_deref(), Some("folder"), 28.0, 15.0, 6.0)
                    } else {
                        crate::shell::project_icon(it.color.as_deref(), it.icon.as_deref(), 28.0, 15.0, 6.0)
                    };
                    let owner_el: Element<Message> = match &it.owner {
                        Some(o) => row![
                            app.avatar(&o.gid, &o.name, o.photo.as_deref(), 22.0),
                            t(ellipsize(&o.name, 20), ty::SMALL, pal.text, theme::regular()),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into(),
                        None => t("—", ty::SMALL, pal.text_weak, theme::regular()).into(),
                    };
                    let due_el: Element<Message> = match &it.due_on {
                        Some(due) if !due.is_empty() => t(due.as_str(), ty::SMALL, pal.text_weak, theme::regular()).into(),
                        _ => t("—", ty::SMALL, pal.text_weak, theme::regular()).into(),
                    };
                    let status_el: Element<Message> = match &it.status {
                        Some(st) if !st.status_type.is_empty() => status_badge(app, st),
                        _ => t("—", ty::SMALL, pal.text_weak, theme::regular()).into(),
                    };

                    let main_row = row![
                        container(
                            row![icon_el, t(ellipsize(&it.name, 48), ty::BODY, pal.text, theme::medium())]
                                .spacing(10)
                                .align_y(Alignment::Center),
                        )
                        .width(Length::FillPortion(5)),
                        container(owner_el).width(Length::FillPortion(2)),
                        container(due_el).width(Length::FillPortion(2)),
                        container(status_el).width(Length::FillPortion(2)),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center);

                    let remove_btn = widgets::icon_button(
                        pal,
                        Icon::Close,
                        12.0,
                        28.0,
                        Message::PortfolioRemoveItem(gid.to_string(), it.gid.clone()),
                    );

                    let full_row = row![
                        button(main_row)
                            .on_press(Message::Navigate(nav))
                            .width(Length::Fill)
                            .padding(Padding { top: 10.0, bottom: 10.0, left: 0.0, right: 0.0 })
                            .style(row_style(Color::TRANSPARENT, None)),
                        remove_btn,
                    ]
                    .spacing(8)
                    .padding(Padding { top: 0.0, bottom: 0.0, left: 24.0, right: 24.0 })
                    .align_y(Alignment::Center);

                    rows = rows.push(full_row).push(widgets::divider(pal.border));
                }

                scrollable(rows)
                    .height(Length::Fill)
                    .direction(crate::shell::thin_scrollbar())
                    .style(crate::shell::scroll_style(app.pal))
                    .into()
            }
        }
    };

    page_col.push(body).into()
}

/// 팀 공개 범위 배지 문구
fn team_visibility_label(ko: bool, v: &str) -> &'static str {
    match v {
        "secret" => if ko { "비공개" } else { "Private" },
        "request_to_join" => if ko { "가입 요청" } else { "Request to join" },
        "public" => if ko { "전체 공개" } else { "Public" },
        _ => "",
    }
}

/// 인앱 팀 Overview 페이지(Page::Team).
pub fn team<'a>(app: &'a App, gid: &'a str, fallback_name: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let detail = app.team_details.get(gid);
    let title = detail
        .map(|d| d.name.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| (!fallback_name.is_empty()).then_some(fallback_name))
        .unwrap_or(if ko { "팀" } else { "Team" });
    let web_url = detail
        .map(|d| d.permalink_url.as_str())
        .filter(|u| !u.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://app.asana.com/0/{gid}/overview"));

    let mut head_left = row![
        Icon::Users.view(22.0, pal.icon),
        t(ellipsize(title, 48), ty::H5, pal.text, theme::medium()),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if let Some(vis) = detail.map(|d| team_visibility_label(ko, &d.visibility)).filter(|s| !s.is_empty()) {
        head_left = head_left.push(
            container(t(vis, ty::SMALL, pal.text_weak, theme::medium()))
                .padding([3, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.bg_hover)),
                    border: Border { radius: 12.0.into(), width: 1.0, color: pal.border },
                    ..Default::default()
                }),
        );
    }

    let invite_btn = button(
        row![
            Icon::Plus.view(12.0, Color::WHITE),
            t(if ko { "멤버 초대" } else { "Invite members" }, ty::SMALL, Color::WHITE, theme::medium()),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenDialog(crate::dialogs::Kind::Invite, gid.to_string()))
    .padding([6, 12])
    .style(widgets::primary_style(pal));

    let head = column![
        row![
            head_left,
            space::horizontal(),
            invite_btn,
            widgets::icon_button(pal, Icon::Refresh, 14.0, 28.0, Message::Refresh),
            widgets::icon_button(pal, Icon::Open, 14.0, 28.0, Message::OpenUrl(web_url.clone())),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(Padding { top: 14.0, bottom: 12.0, left: 24.0, right: 24.0 }),
        widgets::divider(pal.border),
    ];

    let body: Element<Message> = if let Some(err) = app.team_detail_errors.get(gid) {
        container(
            column![
                t(err.as_str(), ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                row![
                    small_button(app, Icon::Refresh, if ko { "다시 시도" } else { "Retry" }, Message::Refresh),
                    small_button(app, Icon::Open, if ko { "브라우저에서 열기" } else { "Open in browser" }, Message::OpenUrl(web_url)),
                ]
                .spacing(8),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else {
        match detail {
            None => crate::loading::overview(app),
            Some(d) => {
                let mut content = column![].spacing(20).padding(Padding { top: 20.0, bottom: 28.0, left: 24.0, right: 24.0 });

                // 팀 설명(서식 HTML 이 있으면 html::view 로 렌더, 아니면 줄바꿈 평문)
                let desc_el: Element<Message> = if let Some(blocks) = app.rich.get(&format!("team:{gid}")) {
                    crate::html::view(app, blocks)
                } else {
                    let desc_text = if d.description.trim().is_empty() {
                        if ko { "팀 설명이 없습니다." } else { "No team description yet." }
                    } else {
                        d.description.trim()
                    };
                    t(desc_text, ty::BODY, if d.description.trim().is_empty() { pal.text_weak } else { pal.text }, theme::regular())
                        .wrapping(iced::widget::text::Wrapping::Word)
                        .into()
                };
                content = content.push(
                    column![
                        t(if ko { "팀 소개" } else { "About us" }, ty::BODY, pal.text, theme::medium()),
                        desc_el,
                    ]
                    .spacing(6),
                );

                // 멤버 목록(클릭 시 인앱 프로필 페이지로 이동)
                let mut members_col = column![
                    t(
                        if ko { format!("멤버 ({})", d.members.len()) } else { format!("Members ({})", d.members.len()) },
                        ty::BODY,
                        pal.text,
                        theme::medium(),
                    ),
                ]
                .spacing(8);
                if d.members.is_empty() {
                    members_col = members_col.push(t(
                        if ko { "팀 멤버가 없습니다." } else { "No team members yet." },
                        ty::SMALL,
                        pal.text_weak,
                        theme::regular(),
                    ));
                } else {
                    let mut m_list = column![].spacing(4);
                    for m in &d.members {
                        m_list = m_list.push(
                            container(
                                row![
                                    button(
                                        row![
                                            app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0),
                                            t(ellipsize(&m.name, 36), ty::BODY, pal.text, theme::regular()),
                                        ]
                                        .spacing(10)
                                        .align_y(Alignment::Center),
                                    )
                                    .on_press(Message::Navigate(Page::Profile { gid: m.gid.clone(), name: m.name.clone() }))
                                    .width(Length::Fill)
                                    .padding([2, 4])
                                    .style(widgets::ghost_style(pal, 6.0, pal.text)),
                                    widgets::icon_button(pal, Icon::Close, 12.0, 26.0, Message::TeamRemoveMember(gid.to_string(), m.gid.clone())),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            )
                            .padding([4, 8])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(pal.bg)),
                                border: Border { radius: 6.0.into(), width: 1.0, color: pal.border },
                                ..Default::default()
                            }),
                        );
                    }
                    members_col = members_col.push(m_list);
                }
                content = content.push(members_col);

                // 팀 프로젝트 목록
                let new_proj_btn = small_button(
                    app,
                    Icon::Plus,
                    if ko { "새 프로젝트" } else { "New project" },
                    Message::OpenDialog(crate::dialogs::Kind::NewProject, gid.to_string()),
                );

                let mut projs_col = column![
                    row![
                        t(
                            if ko { format!("프로젝트 ({})", d.projects.len()) } else { format!("Projects ({})", d.projects.len()) },
                            ty::BODY,
                            pal.text,
                            theme::medium(),
                        ),
                        space::horizontal(),
                        new_proj_btn,
                    ]
                    .align_y(Alignment::Center),
                ]
                .spacing(8);

                if d.projects.is_empty() {
                    projs_col = projs_col.push(t(
                        if ko { "이 팀에 속한 프로젝트가 없습니다." } else { "No projects in this team yet." },
                        ty::SMALL,
                        pal.text_weak,
                        theme::regular(),
                    ));
                } else {
                    let mut p_list = column![].spacing(0);
                    for p in &d.projects {
                        let owner_el: Element<Message> = match &p.owner {
                            Some(o) => row![
                                app.avatar(&o.gid, &o.name, o.photo.as_deref(), 22.0),
                                t(ellipsize(&o.name, 20), ty::SMALL, pal.text_weak, theme::regular()),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center)
                            .into(),
                            None => t("—", ty::SMALL, pal.text_weak, theme::regular()).into(),
                        };
                        let status_el: Element<Message> = match &p.status {
                            Some(st) if !st.status_type.is_empty() => status_badge(app, st),
                            _ => t("—", ty::SMALL, pal.text_weak, theme::regular()).into(),
                        };
                        let p_row = row![
                            container(
                                row![
                                    crate::shell::project_icon(p.color.as_deref(), p.icon.as_deref(), 28.0, 15.0, 6.0),
                                    t(ellipsize(&p.name, 44), ty::BODY, pal.text, theme::medium()),
                                ]
                                .spacing(10)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::FillPortion(5)),
                            container(owner_el).width(Length::FillPortion(3)),
                            container(status_el).width(Length::FillPortion(2)),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center);

                        p_list = p_list
                            .push(
                                button(p_row)
                                    .on_press(Message::Navigate(Page::Project { gid: p.gid.clone(), name: p.name.clone() }))
                                    .width(Length::Fill)
                                    .padding([10, 6])
                                    .style(row_style(Color::TRANSPARENT, None)),
                            )
                            .push(widgets::divider(pal.border));
                    }
                    projs_col = projs_col.push(p_list);
                }
                content = content.push(projs_col);

                scrollable(content)
                    .height(Length::Fill)
                    .direction(crate::shell::thin_scrollbar())
                    .style(crate::shell::scroll_style(app.pal))
                    .into()
            }
        }
    };

    column![head, body].into()
}

/// 인앱 사용자 프로필 페이지(Page::Profile): 아바타·이름·이메일·소속 팀 칩 + 미완료 담당 작업 목록.
pub fn profile<'a>(app: &'a App, gid: &'a str, fallback_name: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let prof = app.user_profiles.get(gid);
    let title = prof
        .map(|p| p.name.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| (!fallback_name.is_empty()).then_some(fallback_name))
        .unwrap_or(if ko { "사용자" } else { "User" });
    let email = prof.map(|p| p.email.as_str()).unwrap_or("");
    let photo = prof.and_then(|p| p.photo.as_deref());
    let web_url = format!("https://app.asana.com/0/profile/{gid}");

    let mut info_col = column![t(ellipsize(title, 48), ty::H5, pal.text, theme::medium())].spacing(4);
    if !email.is_empty() {
        info_col = info_col.push(t(email, ty::SMALL, pal.text_weak, theme::regular()));
    }
    if let Some(p) = prof
        && !p.teams.is_empty()
    {
        let mut chips = row![].spacing(6).align_y(Alignment::Center);
        for tm in &p.teams {
            chips = chips.push(
                button(
                    row![
                        Icon::Users.view(12.0, pal.icon),
                        t(ellipsize(&tm.name, 24), ty::SMALL, pal.text, theme::medium()),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::Navigate(Page::Team { gid: tm.gid.clone(), name: tm.name.clone() }))
                .padding([3, 10])
                .style(move |_, st| button::Style {
                    background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg })),
                    text_color: pal.text,
                    border: Border { radius: 12.0.into(), width: 1.0, color: pal.border },
                    ..Default::default()
                }),
            );
        }
        info_col = info_col.push(chips);
    }

    let head = column![
        row![
            app.avatar(gid, title, photo, 44.0),
            info_col,
            space::horizontal(),
            widgets::icon_button(pal, Icon::Refresh, 14.0, 28.0, Message::Refresh),
            widgets::icon_button(pal, Icon::Open, 14.0, 28.0, Message::OpenUrl(web_url.clone())),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding(Padding { top: 14.0, bottom: 12.0, left: 24.0, right: 24.0 }),
        widgets::divider(pal.border),
    ];

    let body: Element<Message> = if let Some(err) = app.user_profile_errors.get(gid) {
        container(
            column![
                t(err.as_str(), ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                row![
                    small_button(app, Icon::Refresh, if ko { "다시 시도" } else { "Retry" }, Message::Refresh),
                    small_button(app, Icon::Open, if ko { "브라우저에서 열기" } else { "Open in browser" }, Message::OpenUrl(web_url)),
                ]
                .spacing(8),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else {
        match app.user_profile_lists.get(gid) {
            None => crate::loading::list(app, false),
            Some(l) if l.tasks.is_empty() => container(
                t(
                    if ko { "미완료 담당 작업이 없습니다." } else { "No incomplete assigned tasks." },
                    ty::BODY,
                    pal.text_weak,
                    theme::regular(),
                ),
            )
            .center(Length::Fill)
            .into(),
            Some(l) => list::view(app, l, Kind::Search),
        }
    };

    column![head, body].into()
}


#[cfg(test)]
mod narrow_tests {
    use super::*;

    /// 끌어서 줄일 수 있는 가장 좁은 목록에서도 마지막 단계는 눌리지 않고 들어간다(아이콘 버튼까지).
    #[test]
    fn last_steps_fit_the_narrowest_list() {
        use crate::viewopts::{Change, Completion, GroupKey, SortKey};
        let room = crate::shell::LIST_MIN - 48.0;
        for title in ["가나다라마바사아", "WWWWWWWWWWWW"] {
            let (mut app, _) = App::new();
            let members = (0..10).map(|i| crate::ipc::UserRef { gid: format!("u{i}"), name: format!("User {i}"), photo: None }).collect();
            app.projects.insert("p9".into(), crate::ipc::TaskList { gid: "p9".into(), name: title.into(), members, ..Default::default() });
            let _ = app.update(Message::Navigate(Page::Project { gid: "p9".into(), name: title.into() }));
            for c in [Change::Completion(Completion::Completed), Change::Sort(Some(SortKey::DueDate)), Change::Group(GroupKey::Assignee)] {
                let _ = app.update(Message::ViewSet(c));
            }
            let icon = crate::shell::project_icon(None, None, 28.0, 16.0, 6.0);
            let header = title_row(&app, icon, title, Some("https://app.asana.com/0/p9".into()), Some("p9"), HEADER_STEPS[HEADER_STEPS.len() - 1]);
            let w = crate::fit::natural_width(header);
            assert!(w <= room, "제목 줄 {w} > {room} ({title})");
            let w = crate::fit::natural_width(toolbar_row(&app, Some("p9"), false, false, false));
            assert!(w <= room + 48.0, "툴바 {w}");
        }
    }
}

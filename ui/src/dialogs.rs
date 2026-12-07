//! 프로젝트 대화상자(웹: Edit project settings · Share/Manage permissions · Set status · Duplicate · Save as template ·
//! Add to portfolio, Create 메뉴의 Portfolio · Goal). 모두 공개 API 로 앱 안에서 처리한다.

use crate::icons::Icon;
use crate::ipc::{self, Ref, TypeaheadUser};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, t};
use crate::{App, Message};
use iced::widget::{button, column, container, mouse_area, row, scrollable, space, text_editor, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Vector};

pub const NAME_ID: &str = "dialog-name";
pub const QUERY_ID: &str = "dialog-query";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Settings,
    Members,
    Status,
    Duplicate,
    Template,
    Portfolio,
    NewProject,
    NewPortfolio,
    NewGoal,
    NewTeam,
    Invite,
    /// 프로젝트 커스텀 필드·태스크 템플릿 관리(Customize)
    Customize,
    /// 웹 "Create follow-up task"(gid = 원래 작업)
    FollowUp,
}

pub struct Dialog {
    pub kind: Kind,
    /// 대상 프로젝트(새 프로젝트·포트폴리오·목표는 빈 값)
    pub gid: String,
    pub name: String,
    pub notes: text_editor::Content,
    pub start: String,
    pub due: String,
    pub owner: Option<(String, String)>,
    /// 새 프로젝트 생성용: 팀·기본 보기·공개 범위
    pub team_gid: Option<String>,
    pub default_view: &'static str,
    pub privacy: &'static str,
    /// 사람 찾기(멤버 추가·소유자 바꾸기)
    pub query: String,
    pub users: Option<Vec<TypeaheadUser>>,
    pub seq: u64,
    pub status: &'static str,
    pub portfolios: Option<Vec<crate::ipc::PortfolioRef>>,
    /// 프로젝트 Customize 데이터(태스크 템플릿·워크스페이스 커스텀 필드)
    pub customize: Option<ipc::ProjectCustomize>,
    /// 새 커스텀 필드 유형(text|number|date)
    pub field_type: &'static str,
    pub busy: bool,
    pub error: Option<String>,
}

impl Dialog {
    pub fn new(kind: Kind, gid: String) -> Self {
        Self {
            kind,
            gid,
            name: String::new(),
            notes: text_editor::Content::new(),
            start: String::new(),
            due: String::new(),
            owner: None,
            team_gid: None,
            default_view: "list",
            privacy: "public_to_workspace",
            query: String::new(),
            users: None,
            seq: 0,
            status: "on_track",
            portfolios: None,
            customize: None,
            field_type: "text",
            busy: false,
            error: None,
        }
    }
}

/// (값, 영어, 한국어, 색 토큰) — 웹 상태 업데이트 칩
pub const STATUSES: [(&str, &str, &str); 5] = [("on_track", "On track", "순조로움"), ("at_risk", "At risk", "위험"), ("off_track", "Off track", "지연"), ("on_hold", "On hold", "보류"), ("complete", "Complete", "완료")];

pub fn status_color(app: &App, s: &str) -> Color {
    let pal = app.pal;
    match s {
        "on_track" | "complete" => pal.success_text,
        "at_risk" => pal.warning_text,
        "off_track" => pal.danger_text,
        _ => pal.primary_text,
    }
}

pub fn status_label(app: &App, s: &str) -> &'static str {
    let ko = app.lang == crate::i18n::Lang::Ko;
    STATUSES.iter().find(|x| x.0 == s).map(|x| if ko { x.2 } else { x.1 }).unwrap_or("")
}

fn l(app: &App, en: &'static str, k: &'static str) -> &'static str {
    if app.lang == crate::i18n::Lang::Ko { k } else { en }
}

fn cf_kind_label(app: &App, kind: &str) -> String {
    let ko = app.lang == crate::i18n::Lang::Ko;
    match kind {
        "text" => if ko { "텍스트" } else { "Text" }.into(),
        "number" => if ko { "숫자" } else { "Number" }.into(),
        "date" => if ko { "날짜" } else { "Date" }.into(),
        "enum" => if ko { "단일 선택" } else { "Single-select" }.into(),
        "multi_enum" => if ko { "다중 선택" } else { "Multi-select" }.into(),
        "people" => if ko { "사람" } else { "People" }.into(),
        other => other.to_string(),
    }
}

fn input<'a>(app: &'a App, ph: &'a str, v: &'a str, on: fn(String) -> Message, id: &'static str) -> Element<'a, Message> {
    let pal = app.pal;
    text_input(ph, v)
        .id(id)
        .on_input(on)
        .on_submit(Message::DialogSubmit)
        .size(14)
        .padding([8, 10])
        .font(theme::regular())
        .style(move |_, st| text_input::Style {
            background: Background::Color(pal.bg),
            border: Border { radius: 6.0.into(), width: 1.0, color: if matches!(st, text_input::Status::Focused { .. }) { pal.primary_bg } else { pal.border_strong } },
            icon: pal.icon,
            placeholder: pal.text_disabled,
            value: pal.text,
            selection: pal.selected_bg,
        })
        .into()
}

fn label<'a>(app: &'a App, s: &'a str) -> Element<'a, Message> {
    t(s, ty::SMALL, app.pal.text_weak, theme::regular()).into()
}

fn primary<'a>(app: &'a App, s: &'a str, enabled: bool) -> Element<'a, Message> {
    button(t(s, ty::BODY, Color::WHITE, theme::medium()))
        .on_press_maybe(enabled.then_some(Message::DialogSubmit))
        .padding([6, 14])
        .style(widgets::primary_style(app.pal))
        .into()
}

fn user_results<'a>(app: &'a App, d: &'a Dialog, pick: fn(String, String) -> Message, skip: Vec<String>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut col = column![].spacing(0);
    for u in d.users.iter().flatten().filter(|u| !skip.contains(&u.gid)).take(6) {
        col = col.push(
            button(row![app.avatar(&u.gid, &u.name, u.photo.as_deref(), 24.0), t(ellipsize(&u.name, 24), ty::BODY, pal.text, theme::regular()), t(u.email.clone().unwrap_or_default(), ty::SMALL, pal.text_weak, theme::regular())].spacing(8).align_y(Alignment::Center).height(Length::Fill))
                .on_press(pick(u.gid.clone(), u.name.clone()))
                .width(Length::Fill)
                .height(Length::Fixed(36.0))
                .padding([0, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.text)),
        );
    }
    col.into()
}

pub fn view<'a>(app: &'a App, d: &'a Dialog) -> Element<'a, Message> {
    let pal = app.pal;
    let project = app.projects.get(&d.gid);
    let (title, width): (&str, f32) = match d.kind {
        Kind::Settings => (l(app, "Project settings", "프로젝트 설정"), 640.0),
        Kind::Members => (l(app, "Share project", "프로젝트 공유"), 560.0),
        Kind::Status => (l(app, "Set status", "상태 설정"), 560.0),
        Kind::Duplicate => (l(app, "Duplicate project", "프로젝트 복제"), 480.0),
        Kind::Template => (l(app, "Save as template", "템플릿으로 저장"), 480.0),
        Kind::Portfolio => (l(app, "Add to portfolio", "포트폴리오에 추가"), 420.0),
        Kind::NewProject => (l(app, "New project", "새 프로젝트"), 560.0),
        Kind::NewPortfolio => (l(app, "New portfolio", "새 포트폴리오"), 480.0),
        Kind::NewGoal => (l(app, "New goal", "새 목표"), 480.0),
        Kind::NewTeam => (l(app, "New team", "새 팀"), 520.0),
        Kind::Invite => (l(app, "Invite people", "멤버 초대"), 480.0),
        Kind::Customize => (l(app, "Customize project", "프로젝트 사용자 지정"), 580.0),
        Kind::FollowUp => (l(app, "Create follow-up task", "후속 작업 만들기"), 520.0),
    };
    let header = row![t(title, (20.0, 28.0), pal.text, theme::regular()), space::horizontal(), widgets::icon_button(pal, Icon::Close, 20.0, 32.0, Message::DialogClose)]
        .align_y(Alignment::Center)
        .padding([16, 24]);
    let body: Element<Message> = match d.kind {
        Kind::Settings => {
            // 웹: 이름 · 연결된 팀 · 소유자 · 마감일 · 설명 (Dependencies·Scheduling·Notifications 탭은 브라우저)
            let team = project.and_then(|p| p.team.as_ref()).map(|t| t.name.clone()).unwrap_or_default();
            let owner: Element<Message> = match &d.owner {
                Some((g, n)) => row![app.avatar(g, n, project.and_then(|p| p.owner.as_ref()).filter(|o| o.gid == *g).and_then(|o| o.photo.as_deref()), 24.0), t(n.clone(), ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center).into(),
                None => t("—", ty::BODY, pal.text_weak, theme::regular()).into(),
            };
            let url = project.map(|p| p.permalink_url.clone()).unwrap_or_default();
            column![
                row![
                    column![label(app, l(app, "Name", "이름")), input(app, "", &d.name, Message::DialogName, NAME_ID)].spacing(4).width(Length::FillPortion(1)),
                    column![label(app, l(app, "Associated team", "연결된 팀")), t(team, ty::BODY, pal.text, theme::regular())].spacing(10).width(Length::FillPortion(1)),
                ]
                .spacing(16),
                row![
                    column![label(app, l(app, "Owner", "소유자")), owner, input(app, l(app, "Change owner…", "소유자 바꾸기…"), &d.query, Message::DialogQuery, QUERY_ID), user_results(app, d, Message::DialogPick, Vec::new())].spacing(6).width(Length::FillPortion(1)),
                    column![
                        label(app, l(app, "Start date (YYYY-MM-DD)", "시작일(YYYY-MM-DD)")),
                        input(app, l(app, "No start date", "시작일 없음"), &d.start, Message::DialogStart, "dialog-start"),
                        label(app, l(app, "Due date (YYYY-MM-DD)", "마감일(YYYY-MM-DD)")),
                        input(app, l(app, "No due date", "마감일 없음"), &d.due, Message::DialogDue, "dialog-due"),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(1)),
                ]
                .spacing(16),
                label(app, l(app, "Project description", "프로젝트 설명")),
                text_editor(&d.notes)
                    .placeholder(l(app, "What's this project about?", "이 프로젝트는 무엇에 관한 것인가요?"))
                    .on_action(Message::DialogNotes)
                    .height(Length::Fixed(140.0))
                    .padding(8),
                row![
                    button(t(l(app, "Dependencies · Scheduling · Notifications in browser", "의존 관계·일정·알림 설정은 브라우저에서"), ty::SMALL, pal.text_weak, theme::regular()))
                        .on_press(Message::OpenUrl(url))
                        .padding([4, 0])
                        .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
                    space::horizontal(),
                    primary(app, l(app, "Save", "저장"), !d.busy && !d.name.trim().is_empty()),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(12)
            .into()
        }
        Kind::Members => {
            // 웹 Share: 멤버(× 빼기) · 이름이나 이메일로 추가 · 누가 볼 수 있나(공개 범위)
            let members: Vec<crate::ipc::UserRef> = project.map(|p| p.members.clone()).unwrap_or_default();
            let skip: Vec<String> = members.iter().map(|m| m.gid.clone()).collect();
            let mut list = column![].spacing(0);
            for m in &members {
                list = list.push(
                    row![app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0), t(ellipsize(&m.name, 30), ty::BODY, pal.text, theme::regular()), space::horizontal(), widgets::icon_button(pal, Icon::Close, 12.0, 24.0, Message::DialogRemove(m.gid.clone()))]
                        .spacing(10)
                        .align_y(Alignment::Center)
                        .height(Length::Fixed(40.0)),
                );
            }
            let privacy = project.map(|p| p.privacy_setting.clone()).unwrap_or_default();
            let mut pr = row![].spacing(6);
            for (v, en, k) in [("private", "Private to me", "나만"), ("private_to_team", "My team", "우리 팀"), ("public_to_workspace", "My workspace", "워크스페이스 전체")] {
                let on = privacy == v;
                pr = pr.push(
                    button(t(l(app, en, k), ty::SMALL, if on { pal.primary_text } else { pal.text }, theme::regular()))
                        .on_press(Message::DialogPrivacy(v))
                        .padding([4, 10])
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(if on { pal.selected_bg } else { pal.bg })),
                            border: Border { radius: 14.0.into(), width: if on { 0.0 } else { 1.0 }, color: pal.border_strong },
                            ..Default::default()
                        }),
                );
            }
            column![
                input(app, l(app, "Add members by name or email", "이름이나 이메일로 멤버 추가"), &d.query, Message::DialogQuery, QUERY_ID),
                user_results(app, d, Message::DialogPick, skip),
                label(app, l(app, "Members", "멤버")),
                list,
                label(app, l(app, "Who has access", "볼 수 있는 사람")),
                pr,
            ]
            .spacing(10)
            .into()
        }
        Kind::Status => {
            let mut chips = row![].spacing(6);
            for (v, _, _) in STATUSES {
                let on = d.status == v;
                let c = status_color(app, v);
                chips = chips.push(
                    button(row![container(space()).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)).style(move |_| container::Style { background: Some(Background::Color(c)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() }), t(status_label(app, v), ty::SMALL, pal.text, theme::regular())].spacing(6).align_y(Alignment::Center))
                        .on_press(Message::DialogStatus(v))
                        .padding([4, 10])
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(if on { pal.selected_bg } else { pal.bg })),
                            border: Border { radius: 14.0.into(), width: if on { 2.0 } else { 1.0 }, color: if on { c } else { pal.border_strong } },
                            ..Default::default()
                        }),
                );
            }
            column![
                chips,
                input(app, l(app, "Status title", "상태 제목"), &d.name, Message::DialogName, NAME_ID),
                text_editor(&d.notes).placeholder(l(app, "Summary", "요약")).on_action(Message::DialogNotes).height(Length::Fixed(160.0)).padding(8),
                row![space::horizontal(), primary(app, l(app, "Publish update", "업데이트 게시"), !d.busy && !d.name.trim().is_empty())],
            ]
            .spacing(12)
            .into()
        }
        Kind::NewProject => {
            // 새 프로젝트: 이름 · 팀(사이드바 팀이 있으면 선택) · 기본 보기 · 공개 범위 · 설명
            let mut col = column![
                label(app, l(app, "Project name", "프로젝트 이름")),
                input(app, l(app, "Enter project name", "프로젝트 이름 입력"), &d.name, Message::DialogName, NAME_ID),
            ]
            .spacing(10);
            if !app.sidebar.teams.is_empty() {
                let mut team_row = row![].spacing(6);
                for tm in &app.sidebar.teams {
                    let on = d.team_gid.as_deref() == Some(tm.gid.as_str());
                    team_row = team_row.push(
                        button(t(ellipsize(&tm.name, 24), ty::SMALL, if on { pal.primary_text } else { pal.text }, theme::regular()))
                            .on_press(Message::DialogTeam(tm.gid.clone()))
                            .padding([4, 10])
                            .style(move |_, _| button::Style {
                                background: Some(Background::Color(if on { pal.selected_bg } else { pal.bg })),
                                border: Border { radius: 14.0.into(), width: if on { 0.0 } else { 1.0 }, color: pal.border_strong },
                                ..Default::default()
                            }),
                    );
                }
                col = col.push(label(app, l(app, "Team", "팀"))).push(team_row.wrap());
            }
            let mut views = row![].spacing(6);
            for (v, en, k) in [("list", "List", "목록"), ("board", "Board", "보드"), ("timeline", "Timeline", "타임라인"), ("calendar", "Calendar", "캘린더")] {
                let on = d.default_view == v;
                views = views.push(
                    button(t(l(app, en, k), ty::SMALL, if on { pal.primary_text } else { pal.text }, theme::regular()))
                        .on_press(Message::DialogDefaultView(v))
                        .padding([4, 10])
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(if on { pal.selected_bg } else { pal.bg })),
                            border: Border { radius: 14.0.into(), width: if on { 0.0 } else { 1.0 }, color: pal.border_strong },
                            ..Default::default()
                        }),
                );
            }
            let mut pr = row![].spacing(6);
            for (v, en, k) in [("public_to_workspace", "My workspace", "워크스페이스 전체"), ("private_to_team", "My team", "우리 팀"), ("private", "Private to me", "나만")] {
                let on = d.privacy == v;
                pr = pr.push(
                    button(t(l(app, en, k), ty::SMALL, if on { pal.primary_text } else { pal.text }, theme::regular()))
                        .on_press(Message::DialogPrivacy(v))
                        .padding([4, 10])
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(if on { pal.selected_bg } else { pal.bg })),
                            border: Border { radius: 14.0.into(), width: if on { 0.0 } else { 1.0 }, color: pal.border_strong },
                            ..Default::default()
                        }),
                );
            }
            col = col
                .push(label(app, l(app, "Default view", "기본 보기")))
                .push(views)
                .push(label(app, l(app, "Privacy", "공개 범위")))
                .push(pr)
                .push(label(app, l(app, "Description", "설명")))
                .push(
                    text_editor(&d.notes)
                        .placeholder(l(app, "What's this project about?", "이 프로젝트는 무엇에 관한 것인가요?"))
                        .on_action(Message::DialogNotes)
                        .height(Length::Fixed(100.0))
                        .padding(8),
                )
                .push(row![
                    space::horizontal(),
                    primary(app, if d.busy { l(app, "Creating…", "만드는 중…") } else { l(app, "Create project", "프로젝트 만들기") }, !d.busy && !d.name.trim().is_empty()),
                ]);
            col.into()
        }
        Kind::NewTeam => {
            // 새 팀: 이름 · 공개 범위(public|request_to_join|secret) · 설명
            let mut vis = row![].spacing(6);
            for (v, en, k) in [
                ("public", "Public to organization", "조직 전체 공개"),
                ("request_to_join", "Membership by request", "가입 요청 필요"),
                ("secret", "Private to members", "비공개"),
            ] {
                let on = d.privacy == v;
                vis = vis.push(
                    button(t(l(app, en, k), ty::SMALL, if on { pal.primary_text } else { pal.text }, theme::regular()))
                        .on_press(Message::DialogPrivacy(v))
                        .padding([4, 10])
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(if on { pal.selected_bg } else { pal.bg })),
                            border: Border { radius: 14.0.into(), width: if on { 0.0 } else { 1.0 }, color: pal.border_strong },
                            ..Default::default()
                        }),
                );
            }
            column![
                label(app, l(app, "Team name", "팀 이름")),
                input(app, l(app, "Enter team name", "팀 이름 입력"), &d.name, Message::DialogName, NAME_ID),
                label(app, l(app, "Privacy", "공개 범위")),
                vis.wrap(),
                label(app, l(app, "Description", "설명")),
                text_editor(&d.notes)
                    .placeholder(l(app, "What's this team about?", "이 팀의 역할을 설명해 주세요"))
                    .on_action(Message::DialogNotes)
                    .height(Length::Fixed(100.0))
                    .padding(8),
                row![
                    space::horizontal(),
                    primary(app, if d.busy { l(app, "Creating…", "만드는 중…") } else { l(app, "Create team", "팀 만들기") }, !d.busy && !d.name.trim().is_empty()),
                ],
            ]
            .spacing(10)
            .into()
        }
        Kind::Invite => {
            // 멤버 초대: 이메일 입력 + 대상 팀(워크스페이스 전체 또는 특정 팀)
            let ws_on = d.team_gid.is_none();
            let mut targets = row![
                button(t(l(app, "Workspace", "워크스페이스 전체"), ty::SMALL, if ws_on { pal.primary_text } else { pal.text }, theme::regular()))
                    .on_press(Message::DialogTeam(String::new()))
                    .padding([4, 10])
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(if ws_on { pal.selected_bg } else { pal.bg })),
                        border: Border { radius: 14.0.into(), width: if ws_on { 0.0 } else { 1.0 }, color: pal.border_strong },
                        ..Default::default()
                    }),
            ]
            .spacing(6);
            for tm in &app.sidebar.teams {
                let on = d.team_gid.as_deref() == Some(tm.gid.as_str());
                targets = targets.push(
                    button(t(ellipsize(&tm.name, 24), ty::SMALL, if on { pal.primary_text } else { pal.text }, theme::regular()))
                        .on_press(Message::DialogTeam(tm.gid.clone()))
                        .padding([4, 10])
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(if on { pal.selected_bg } else { pal.bg })),
                            border: Border { radius: 14.0.into(), width: if on { 0.0 } else { 1.0 }, color: pal.border_strong },
                            ..Default::default()
                        }),
                );
            }
            column![
                label(app, l(app, "Email address", "이메일 주소")),
                input(app, "name@company.com", &d.name, Message::DialogName, NAME_ID),
                label(app, l(app, "Add to", "초대 대상")),
                targets.wrap(),
                row![
                    space::horizontal(),
                    primary(app, if d.busy { l(app, "Sending…", "보내는 중…") } else { l(app, "Send invite", "초대 보내기") }, !d.busy && !d.name.trim().is_empty()),
                ],
            ]
            .spacing(10)
            .into()
        }
        Kind::Duplicate | Kind::Template | Kind::NewPortfolio | Kind::NewGoal => {
            let go = match d.kind {
                Kind::Duplicate => l(app, "Create new project", "새 프로젝트 만들기"),
                Kind::Template => l(app, "Save template", "템플릿 저장"),
                _ => l(app, "Create", "만들기"),
            };
            column![
                label(app, l(app, "Name", "이름")),
                input(app, "", &d.name, Message::DialogName, NAME_ID),
                row![space::horizontal(), primary(app, if d.busy { l(app, "Working…", "처리 중…") } else { go }, !d.busy && !d.name.trim().is_empty())],
            ]
            .spacing(8)
            .into()
        }
        Kind::FollowUp => {
            // 웹: 제목 · For(나) · 설명에 원래 작업 링크 · Create task
            let orig = app.details.get(&d.gid).map(|x| x.row.name.clone()).unwrap_or_default();
            let me = app.me.as_ref();
            column![
                input(app, "", &d.name, Message::DialogName, NAME_ID),
                row![
                    label(app, l(app, "For", "담당")),
                    match me {
                        Some(m) => Element::from(row![app.avatar(&m.gid, &m.name, m.photo.as_deref(), 20.0), t(m.name.clone(), ty::SMALL, pal.text, theme::regular())].spacing(6).align_y(Alignment::Center)),
                        None => space().into(),
                    },
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![Icon::CheckCircle.view(14.0, pal.icon), t(ellipsize(&orig, 50), ty::SMALL, pal.text, theme::regular())].spacing(6).align_y(Alignment::Center),
                row![space::horizontal(), primary(app, l(app, "Create task", "작업 만들기"), !d.busy && !d.name.trim().is_empty())],
            ]
            .spacing(12)
            .into()
        }
        Kind::Portfolio => {
            let mut col = column![].spacing(0);
            match &d.portfolios {
                None => col = col.push(container(crate::loading::inline(pal, app.loading_phase, app.s.loading)).padding([6, 0])),
                Some(v) if v.is_empty() => col = col.push(t(l(app, "You have no portfolios yet.", "아직 포트폴리오가 없습니다."), ty::BODY, pal.text_weak, theme::regular())),
                Some(v) => {
                    for p in v {
                        col = col.push(
                            button(row![Icon::Folder.view(16.0, pal.icon), t(ellipsize(&p.name, 36), ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center).height(Length::Fill))
                                .on_press(Message::DialogPick(p.gid.clone(), p.name.clone()))
                                .width(Length::Fill)
                                .height(Length::Fixed(36.0))
                                .padding([0, 8])
                                .style(widgets::ghost_style(pal, 6.0, pal.text)),
                        );
                    }
                }
            }
            col.into()
        }
        Kind::Customize => {
            // 프로젝트 커스텀 필드 관리 + 태스크 템플릿 실행 + 자동화·양식 브라우저 폴백
            let current_fields: Vec<ipc::CustomField> = project.map(|p| p.custom_field_settings.clone()).unwrap_or_default();
            let attached_gids: std::collections::HashSet<&str> = current_fields.iter().map(|f| f.gid.as_str()).collect();
            let url = project
                .map(|p| p.permalink_url.clone())
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| format!("https://app.asana.com/0/{}/list", d.gid));

            let mut sec_fields = column![label(app, l(app, "Project custom fields", "프로젝트 커스텀 필드"))].spacing(6);
            if current_fields.is_empty() {
                sec_fields = sec_fields.push(t(l(app, "No custom fields attached.", "연결된 커스텀 필드가 없습니다."), ty::SMALL, pal.text_weak, theme::regular()));
            } else {
                for f in &current_fields {
                    let badge = container(t(cf_kind_label(app, &f.kind), ty::SMALL, pal.text_weak, theme::regular()))
                        .padding([2, 6])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(pal.bg_hover)),
                            border: Border { radius: 4.0.into(), width: 1.0, color: pal.border },
                            ..Default::default()
                        });
                    sec_fields = sec_fields.push(
                        container(
                            row![
                                t(ellipsize(&f.name, 34), ty::BODY, pal.text, theme::regular()),
                                badge,
                                space::horizontal(),
                                widgets::icon_button(pal, Icon::Close, 12.0, 24.0, Message::DialogRemoveCustomField(f.gid.clone())),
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
            }

            let mut sec_existing = column![label(app, l(app, "Add from workspace", "워크스페이스 기존 필드 추가"))].spacing(6);
            match &d.customize {
                None => {
                    sec_existing = sec_existing.push(crate::loading::inline(pal, app.loading_phase, l(app, "Loading…", "불러오는 중…")));
                }
                Some(c) => {
                    let avail: Vec<&ipc::CustomField> = c.workspace_fields.iter().filter(|f| f.enabled && !attached_gids.contains(f.gid.as_str())).collect();
                    if avail.is_empty() {
                        sec_existing = sec_existing.push(t(l(app, "No available workspace fields.", "추가할 수 있는 워크스페이스 필드가 없습니다."), ty::SMALL, pal.text_weak, theme::regular()));
                    } else {
                        let mut list = column![].spacing(4);
                        for f in avail.into_iter().take(12) {
                            let msg = if d.busy { Message::Noop } else { Message::DialogAddCustomField(f.gid.clone()) };
                            list = list.push(
                                button(
                                    row![
                                        Icon::Plus.view(12.0, pal.icon),
                                        t(ellipsize(&f.name, 32), ty::BODY, pal.text, theme::regular()),
                                        space::horizontal(),
                                        t(cf_kind_label(app, &f.kind), ty::SMALL, pal.text_weak, theme::regular()),
                                    ]
                                    .spacing(8)
                                    .align_y(Alignment::Center),
                                )
                                .on_press(msg)
                                .width(Length::Fill)
                                .padding([6, 8])
                                .style(widgets::ghost_style(pal, 6.0, pal.text)),
                            );
                        }
                        sec_existing = sec_existing.push(list);
                    }
                }
            }

            let mut type_row = row![].spacing(6).align_y(Alignment::Center);
            for (ft, en, k) in [("text", "Text", "텍스트"), ("number", "Number", "숫자"), ("date", "Date", "날짜")] {
                let on = d.field_type == ft;
                let bg = if on { pal.selected_bg } else { pal.bg };
                let bc = if on { pal.primary_bg } else { pal.border_strong };
                let fg = if on { pal.primary_text } else { pal.text };
                type_row = type_row.push(
                    button(t(l(app, en, k), ty::SMALL, fg, if on { theme::medium() } else { theme::regular() }))
                        .on_press(Message::DialogFieldType(ft))
                        .padding([5, 10])
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(bg)),
                            text_color: fg,
                            border: Border { radius: 6.0.into(), width: 1.0, color: bc },
                            ..Default::default()
                        }),
                );
            }
            let create_row = row![
                input(app, l(app, "New field name", "새 필드 이름"), &d.name, Message::DialogName, NAME_ID),
                primary(app, l(app, "Add", "만들기"), !d.busy && !d.name.trim().is_empty()),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            let sec_new = column![label(app, l(app, "Create new field", "새 커스텀 필드 만들기")), type_row, create_row].spacing(6);

            let mut sec_tpl = column![label(app, l(app, "Task templates", "태스크 템플릿"))].spacing(6);
            match &d.customize {
                None => {
                    sec_tpl = sec_tpl.push(crate::loading::inline(pal, app.loading_phase, l(app, "Loading…", "불러오는 중…")));
                }
                Some(c) if c.task_templates.is_empty() => {
                    sec_tpl = sec_tpl.push(t(l(app, "No task templates in this project.", "이 프로젝트에 태스크 템플릿이 없습니다."), ty::SMALL, pal.text_weak, theme::regular()));
                }
                Some(c) => {
                    for tpl in &c.task_templates {
                        let msg = if d.busy { Message::Noop } else { Message::DialogInstantiateTemplate(tpl.gid.clone(), tpl.name.clone()) };
                        sec_tpl = sec_tpl.push(
                            button(
                                row![
                                    Icon::Plus.view(12.0, pal.primary_text),
                                    t(ellipsize(&tpl.name, 40), ty::BODY, pal.text, theme::regular()),
                                    space::horizontal(),
                                    t(l(app, "Create task", "작업 생성"), ty::SMALL, pal.primary_text, theme::medium()),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            )
                            .on_press(msg)
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(widgets::ghost_style(pal, 6.0, pal.text)),
                        );
                    }
                }
            }

            let footer = row![
                button(
                    row![
                        Icon::Open.view(13.0, pal.text_weak),
                        t(l(app, "Open Rules & Forms in browser", "자동화(Rules)·양식(Forms)은 브라우저에서 열기"), ty::SMALL, pal.text_weak, theme::regular()),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::OpenUrl(url))
                .padding([6, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
                space::horizontal(),
            ];

            scrollable(column![sec_fields, widgets::divider(pal.border), sec_existing, widgets::divider(pal.border), sec_new, widgets::divider(pal.border), sec_tpl, widgets::divider(pal.border), footer].spacing(12))
                .height(Length::Shrink)
                .into()
        }
    };
    let mut inner = column![header, widgets::divider(pal.border), container(body).padding([16, 24])];
    if let Some(e) = &d.error {
        inner = inner.push(container(t(e.clone(), ty::SMALL, pal.danger_text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word)).padding([0, 24]));
    }
    let modal = container(inner.push(space().height(8)))
        .width(Length::Fixed(width))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border { radius: 8.0.into(), ..Border::default() },
            shadow: Shadow { color: Color::from_rgba8(0, 0, 0, 0.2), offset: Vector::new(0.0, 8.0), blur_radius: 24.0 },
            ..Default::default()
        });
    iced::widget::stack![
        mouse_area(container(space()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba8(0, 0, 0, 0.3))),
            ..Default::default()
        }))
        .on_press(Message::DialogClose),
        container(mouse_area(modal).on_press(Message::Noop)).center(Length::Fill),
    ]
    .into()
}

/// 대화상자를 연다(초기 값은 받아 둔 프로젝트에서)
pub fn open(app: &App, kind: Kind, gid: String) -> Dialog {
    let mut d = Dialog::new(kind, gid.clone());
    let p = app.projects.get(&gid);
    let ko = app.lang == crate::i18n::Lang::Ko;
    match kind {
        Kind::Settings => {
            if let Some(p) = p {
                d.name = p.name.clone();
                d.notes = text_editor::Content::with_text(&p.notes);
                d.start = p.start_on.clone().unwrap_or_default();
                d.due = p.due_on.clone().unwrap_or_default();
                d.owner = p.owner.as_ref().map(|o| (o.gid.clone(), o.name.clone()));
            }
        }
        Kind::Duplicate => d.name = p.map(|p| if ko { format!("{} 복제본", p.name) } else { format!("Duplicate of {}", p.name) }).unwrap_or_default(),
        Kind::Template => d.name = p.map(|p| p.name.clone()).unwrap_or_default(),
        Kind::FollowUp => {
            let name = app.details.get(&gid).map(|x| x.row.name.clone()).or_else(|| app.find_row(&gid).map(|r| r.name.clone())).unwrap_or_default();
            d.name = if ko { format!("\"{name}\" 후속 작업") } else { format!("Follow up on \"{name}\"") };
        }
        Kind::Status => d.status = p.and_then(|p| p.status.as_ref()).map(|s| STATUSES.iter().find(|x| x.0 == s.status_type).map(|x| x.0).unwrap_or("on_track")).unwrap_or("on_track"),
        Kind::NewProject => {
            // gid 로 팀 GID 를 받으면 해당 팀을 기본 선택하고, 아니면 사이드바 첫 번째 팀을 고른다.
            d.team_gid = if !gid.is_empty() {
                Some(gid.clone())
            } else {
                app.sidebar.teams.first().map(|t| t.gid.clone())
            };
            d.gid.clear();
        }
        Kind::NewTeam => {
            d.privacy = "public";
        }
        Kind::Invite => {
            // gid 로 팀 GID 를 받으면 해당 팀을 기본 선택하고, 비어 있으면 워크스페이스 전체를 선택한다.
            d.team_gid = (!gid.is_empty()).then_some(gid.clone());
        }
        _ => {}
    }
    d
}

/// 확인 버튼 → 보낼 작업. 끝나면 Message::DialogDone.
pub fn submit(app: &App, d: &Dialog) -> iced::Task<Message> {
    let gid = d.gid.clone();
    let ws = app.workspace_pub();
    match d.kind {
        Kind::Settings => {
            let p = app.projects.get(&gid);
            let mut body = serde_json::json!({ "name": d.name.trim() });
            let notes = d.notes.text().trim_end().to_string();
            if p.is_none_or(|p| p.notes != notes) {
                body["notes"] = notes.into();
            }
            if p.is_none_or(|p| p.start_on.clone().unwrap_or_default() != d.start.trim()) {
                body["start_on"] = d.start.trim().into();
            }
            if p.is_none_or(|p| p.due_on.clone().unwrap_or_default() != d.due.trim()) {
                body["due_on"] = d.due.trim().into();
            }
            if let Some((o, _)) = &d.owner
                && p.and_then(|p| p.owner.as_ref()).is_none_or(|x| x.gid != *o)
            {
                body["owner"] = o.clone().into();
            }
            iced::Task::perform(ipc::patch_project(gid, body), |r| Message::DialogDone(r.map(|_| None)))
        }
        Kind::Status => iced::Task::perform(ipc::project_status(gid, d.status.to_string(), d.name.trim().to_string(), d.notes.text().trim_end().to_string()), |r| Message::DialogDone(r.map(|_| None))),
        Kind::Duplicate => iced::Task::perform(ipc::project_job(gid, "duplicate", d.name.trim().to_string()), |r| Message::DialogDone(r.map(Some))),
        Kind::Template => iced::Task::perform(ipc::project_job(gid, "template", d.name.trim().to_string()), |r| Message::DialogDone(r.map(|_| None))),
        Kind::NewProject => {
            let notes = d.notes.text().trim_end().to_string();
            let req = ipc::NewProject {
                workspace: ws,
                name: d.name.trim().to_string(),
                team_gid: d.team_gid.clone().filter(|s| !s.is_empty()),
                default_view: Some(d.default_view.to_string()),
                privacy_setting: Some(d.privacy.to_string()),
                color: None,
                notes: (!notes.is_empty()).then_some(notes),
            };
            iced::Task::perform(ipc::create_project(req), |r| Message::DialogDone(r.map(|p| Some(Ref { gid: p.gid, name: p.name }))))
        }
        Kind::NewTeam => {
            let desc = d.notes.text().trim_end().to_string();
            iced::Task::perform(
                ipc::create_team(ws, d.name.trim().to_string(), (!desc.is_empty()).then_some(desc), Some(d.privacy.to_string())),
                |r| Message::DialogDone(r.map(Some)),
            )
        }
        Kind::Invite => iced::Task::perform(
            ipc::invite_user(ws, d.team_gid.clone().filter(|s| !s.is_empty()), d.name.trim().to_string()),
            |r| Message::DialogDone(r.map(|_| None)),
        ),
        Kind::NewPortfolio => iced::Task::perform(ipc::create_named("/v1/portfolios", ws, d.name.trim().to_string()), |r| Message::DialogDone(r.map(|_| None))),
        Kind::NewGoal => iced::Task::perform(ipc::create_named("/v1/goals", ws, d.name.trim().to_string()), |r| Message::DialogDone(r.map(|_| None))),
        Kind::FollowUp => {
            let new = ipc::NewTask {
                workspace: ws,
                name: d.name.trim().to_string(),
                section_gid: None,
                project_gid: None,
                assignee_me: true,
                insert_after: None,
                resource_subtype: None,
                html_notes: Some(format!("<body><a data-asana-gid=\"{}\"/></body>", gid)),
            };
            iced::Task::perform(ipc::create_task(new), |r| Message::DialogDone(r.map(|row| Some(Ref { gid: row.gid, name: row.name }))))
        }
        Kind::Customize => {
            let name = d.name.trim().to_string();
            if name.is_empty() {
                return iced::Task::none();
            }
            let ft = d.field_type.to_string();
            let g = gid.clone();
            iced::Task::perform(ipc::project_create_custom_field(gid, ws, name, ft), move |r| Message::DialogCustomFieldDone(g.clone(), r))
        }
        Kind::Members | Kind::Portfolio => iced::Task::none(),
    }
}

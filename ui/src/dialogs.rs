//! 프로젝트 대화상자(웹: Edit project settings · Share/Manage permissions · Set status · Duplicate · Save as template ·
//! Add to portfolio, Create 메뉴의 Portfolio · Goal). 모두 공개 API 로 앱 안에서 처리한다.

use crate::icons::Icon;
use crate::ipc::{self, Ref, TypeaheadUser};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, t};
use crate::{App, Message};
use iced::widget::{button, column, container, mouse_area, row, space, text_editor, text_input};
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
    NewPortfolio,
    NewGoal,
    /// 웹 "Create follow-up task"(gid = 원래 작업)
    FollowUp,
}

pub struct Dialog {
    pub kind: Kind,
    /// 대상 프로젝트(새 포트폴리오·목표는 빈 값)
    pub gid: String,
    pub name: String,
    pub notes: text_editor::Content,
    pub due: String,
    pub owner: Option<(String, String)>,
    /// 사람 찾기(멤버 추가·소유자 바꾸기)
    pub query: String,
    pub users: Option<Vec<TypeaheadUser>>,
    pub seq: u64,
    pub status: &'static str,
    pub portfolios: Option<Vec<Ref>>,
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
            due: String::new(),
            owner: None,
            query: String::new(),
            users: None,
            seq: 0,
            status: "on_track",
            portfolios: None,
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
        Kind::NewPortfolio => (l(app, "New portfolio", "새 포트폴리오"), 480.0),
        Kind::NewGoal => (l(app, "New goal", "새 목표"), 480.0),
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
                    column![label(app, l(app, "Due date (YYYY-MM-DD)", "마감일(YYYY-MM-DD)")), input(app, l(app, "No due date", "마감일 없음"), &d.due, Message::DialogDue, "dialog-due")].spacing(4).width(Length::FillPortion(1)),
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
                None => col = col.push(t(app.s.loading, ty::SMALL, pal.text_weak, theme::regular())),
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
    };
    let mut inner = column![header, widgets::divider(pal.border), container(body).padding([16, 24])];
    if let Some(e) = &d.error {
        inner = inner.push(container(t(e.clone(), ty::SMALL, pal.danger_text, theme::regular())).padding([0, 24]));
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
        Kind::Members | Kind::Portfolio => iced::Task::none(),
    }
}

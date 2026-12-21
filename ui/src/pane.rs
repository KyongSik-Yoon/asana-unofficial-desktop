//! 오른쪽 태스크 상세 패널.

use crate::dates;
use crate::icons::Icon;
use crate::ipc::TaskDetail;
use crate::list;
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, icon_button, row_style, t};
use crate::{App, Message};
use iced::widget::{button, column, container, row, scrollable, space, text_editor, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow};

pub const COMMENT_ID: &str = "comment-editor";
pub const STORY_EDIT_ID: &str = "story-edit-editor";
pub const STORY_REPLY_ID: &str = "story-reply-editor";
pub const PANE_SCROLL_ID: &str = "pane-scroll";
pub const FIELD_SEARCH_ID: &str = "pane-field-search";
pub const NOTES_ID: &str = "notes-editor";
pub const ASSIGNEE_ID: &str = "assignee-input";
pub const SUBTASK_INPUT_ID: &str = "subtask-input";
pub const PICKER_ID: &str = "pane-picker-input";

/// 패널 피커에서 현재 선택 가능한 결과 메시지 목록(렌더링·방향키·Enter 가 같은 순서를 공유한다).
pub fn pane_picker_messages(d: &TaskDetail, p: &crate::PanePicker) -> Vec<Message> {
    use crate::PickKind;
    let Some(r) = &p.results else { return Vec::new() };
    let mut out = Vec::new();
    match p.kind {
        PickKind::Projects => {
            for x in r.projects.iter().filter(|x| !d.memberships.iter().any(|m| m.project.gid == x.gid)) {
                out.push(Message::PanePick(PickKind::Projects, x.gid.clone()));
            }
        }
        PickKind::Tags => {
            for x in r.tags.iter().filter(|x| !d.tags.iter().any(|g| g.gid == x.gid)) {
                out.push(Message::PanePick(PickKind::Tags, x.gid.clone()));
            }
            let q = p.query.trim();
            if !q.is_empty() && !r.tags.iter().any(|x| x.name.eq_ignore_ascii_case(q)) && !d.tags.iter().any(|x| x.name.eq_ignore_ascii_case(q)) {
                out.push(Message::CreateTagAndAttach(q.to_string()));
            }
        }
        PickKind::Deps | PickKind::Dependents => {
            let existing: &[crate::ipc::TaskLinkRef] = if p.kind == PickKind::Deps { &d.dependencies } else { &d.dependents };
            for x in r.tasks.iter().filter(|x| x.gid != d.row.gid && !existing.iter().any(|g| g.gid == x.gid)) {
                out.push(Message::PanePick(p.kind, x.gid.clone()));
            }
        }
        PickKind::Followers => {
            for x in r.users.iter().filter(|x| !d.row.followers.iter().any(|f| f.gid == x.gid)) {
                out.push(Message::PanePick(PickKind::Followers, x.gid.clone()));
            }
        }
    }
    out
}

/// 패널에서 붙일 것을 찾는 팝업(입력 + 결과). 이미 붙은 것은 결과에서 뺀다.
fn picker_popup<'a>(app: &'a App, d: &'a TaskDetail) -> Option<Element<'a, Message>> {
    use crate::PickKind;
    let p = app.pane_picker.as_ref()?;
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let ph = match (p.kind, ko) {
        (PickKind::Projects, false) => "Add task to a project",
        (PickKind::Projects, true) => "프로젝트에 작업 추가",
        (PickKind::Tags, false) => "Add or create a tag",
        (PickKind::Tags, true) => "태그 찾기 또는 새 태그 만들기",
        (PickKind::Deps, false) => "Search for a blocking task",
        (PickKind::Deps, true) => "선행 작업 찾기",
        (PickKind::Dependents, false) => "Search for a dependent task",
        (PickKind::Dependents, true) => "후행 작업 찾기",
        (PickKind::Followers, false) => "Add a collaborator by name or email",
        (PickKind::Followers, true) => "이름이나 이메일로 협업자 추가",
    };
    let input = iced::widget::text_input(ph, &p.query)
        .id(PICKER_ID)
        .on_input(Message::PanePickerQuery)
        .on_submit(Message::PanePickerSubmit)
        .size(14)
        .padding([6, 10])
        .font(theme::regular())
        .style(move |_, _| iced::widget::text_input::Style {
            background: Background::Color(pal.bg),
            border: Border { radius: 6.0.into(), width: 1.0, color: pal.primary_bg },
            icon: pal.icon,
            placeholder: pal.text_disabled,
            value: pal.text,
            selection: pal.selected_bg,
        });
    let total = pane_picker_messages(d, p).len();
    let sel = if total > 0 { Some(p.selected.min(total - 1)) } else { None };
    let mut item_idx = 0usize;
    let mut row_btn = |content: Element<'a, Message>, msg: Message| -> Element<'a, Message> {
        let active = sel == Some(item_idx);
        item_idx += 1;
        button(content)
            .on_press(msg)
            .width(Length::Fill)
            .height(Length::Fixed(36.0))
            .padding([0, 8])
            .style(move |_, st| button::Style {
                background: if active {
                    Some(Background::Color(pal.selected_bg))
                } else if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                    Some(Background::Color(pal.bg_hover))
                } else {
                    None
                },
                text_color: pal.text,
                border: Border { radius: 6.0.into(), ..Border::default() },
                ..Default::default()
            })
            .into()
    };
    let mut list = column![].spacing(0);
    // 협업자: 지금 협업자(×로 빼기)를 먼저(웹 "Collaborators" 상자)
    if p.kind == PickKind::Followers {
        for f in &d.row.followers {
            list = list.push(
                row![app.avatar(&f.gid, &f.name, f.photo.as_deref(), 24.0), t(ellipsize(&f.name, 28), ty::BODY, pal.text, theme::regular()), space::horizontal(), icon_button(pal, Icon::Close, 12.0, 24.0, Message::RemoveRel(PickKind::Followers, f.gid.clone()))]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .height(Length::Fixed(36.0))
                    .padding([0, 8]),
            );
        }
        list = list.push(widgets::divider(pal.border));
    }
    match &p.results {
        None => list = list.push(container(crate::loading::inline(pal, app.loading_phase, app.s.loading)).padding(8)),
        Some(r) => match p.kind {
            PickKind::Projects => {
                for x in r.projects.iter().filter(|x| !d.memberships.iter().any(|m| m.project.gid == x.gid)) {
                    list = list.push(row_btn(row![widgets::swatch(x.color.as_deref(), 12.0, 3.0), t(ellipsize(&x.name, 34), ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center).height(Length::Fill).into(), Message::PanePick(PickKind::Projects, x.gid.clone())));
                }
            }
            PickKind::Tags => {
                for x in r.tags.iter().filter(|x| !d.tags.iter().any(|g| g.gid == x.gid)) {
                    list = list.push(row_btn(row![list::tag_pill(pal, &x.name, x.color.as_deref())].spacing(8).align_y(Alignment::Center).height(Length::Fill).into(), Message::PanePick(PickKind::Tags, x.gid.clone())));
                }
                let q = p.query.trim();
                if !q.is_empty() && !r.tags.iter().any(|x| x.name.eq_ignore_ascii_case(q)) && !d.tags.iter().any(|x| x.name.eq_ignore_ascii_case(q)) {
                    let lbl = if ko { format!("새 태그 만들기 \"{q}\"") } else { format!("Create tag \"{q}\"") };
                    list = list.push(widgets::divider(pal.border));
                    list = list.push(row_btn(
                        row![Icon::Plus.view(14.0, pal.primary_text), t(ellipsize(&lbl, 34), ty::BODY, pal.primary_text, theme::medium())]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .height(Length::Fill)
                            .into(),
                        Message::CreateTagAndAttach(q.to_string()),
                    ));
                }
            }
            PickKind::Deps | PickKind::Dependents => {
                let existing: &[crate::ipc::TaskLinkRef] = if p.kind == PickKind::Deps { &d.dependencies } else { &d.dependents };
                for x in r.tasks.iter().filter(|x| x.gid != d.row.gid && !existing.iter().any(|g| g.gid == x.gid)) {
                    let proj = x.projects.first().map(|p| p.name.clone()).unwrap_or_default();
                    list = list.push(row_btn(
                        row![
                            (if x.completed { Icon::CheckCircleFilled } else { Icon::CheckCircle }).view(14.0, if x.completed { pal.success_icon } else { pal.icon }),
                            t(ellipsize(&x.name, 30), ty::BODY, pal.text, theme::regular()),
                            space::horizontal(),
                            t(ellipsize(&proj, 14), ty::SMALL, pal.text_weak, theme::regular())
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .height(Length::Fill)
                        .into(),
                        Message::PanePick(p.kind, x.gid.clone()),
                    ));
                }
            }
            PickKind::Followers => {
                for x in r.users.iter().filter(|x| !d.row.followers.iter().any(|f| f.gid == x.gid)) {
                    list = list.push(row_btn(
                        row![app.avatar(&x.gid, &x.name, x.photo.as_deref(), 24.0), t(ellipsize(&x.name, 22), ty::BODY, pal.text, theme::regular()), t(x.email.clone().unwrap_or_default(), ty::SMALL, pal.text_weak, theme::regular())]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .height(Length::Fill)
                            .into(),
                        Message::PanePick(PickKind::Followers, x.gid.clone()),
                    ));
                }
            }
        },
    }
    let mut pop = column![].spacing(6).padding(8);
    if matches!(p.kind, PickKind::Deps | PickKind::Dependents) {
        let mode_btn = |k: PickKind, lbl: &'static str| -> Element<'a, Message> {
            let on = p.kind == k;
            button(t(lbl, ty::SMALL, if on { pal.primary_text } else { pal.text_weak }, if on { theme::medium() } else { theme::regular() }))
                .on_press(Message::OpenPanePicker(k))
                .padding([3, 8])
                .style(move |_, st| button::Style {
                    background: Some(Background::Color(if on { pal.selected_bg } else if matches!(st, button::Status::Hovered) { pal.bg_hover } else { Color::TRANSPARENT })),
                    border: Border { radius: 6.0.into(), ..Border::default() },
                    ..Default::default()
                })
                .into()
        };
        pop = pop.push(
            row![
                mode_btn(PickKind::Deps, if ko { "선행 작업 (Blocked by)" } else { "Blocked by" }),
                mode_btn(PickKind::Dependents, if ko { "후행 작업 (Blocking)" } else { "Blocking" }),
            ]
            .spacing(4),
        );
    }
    pop = pop.push(input).push(list);
    Some(container(pop).width(Length::Fixed(360.0)).style(widgets::menu_style(pal)).into())
}

/// 웹 "Attachments +": 첨부가 없어도 제목과 + 버튼은 항상 표시한다.
fn attachments_section<'a>(app: &'a App, d: &'a TaskDetail) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let mut head = row![t(if ko { "첨부 파일" } else { "Attachments" }, (14.0, 20.0), pal.text, theme::medium())].spacing(4).align_y(Alignment::Center);
    if !d.attachments.is_empty() {
        head = head.push(
            container(t(d.attachments.len().to_string(), ty::SMALL, pal.text_weak, theme::regular()))
                .padding([0, 5])
                .style(move |_| container::Style { background: Some(Background::Color(pal.bg_medium)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() }),
        );
    }
    head = head.push(widgets::tip_top(pal, icon_button(pal, Icon::Plus, 14.0, 24.0, Message::AttachFiles), if ko { "첨부 파일 추가" } else { "Add attachment" }));
    if d.attachments.is_empty() {
        return head.into();
    }
    // 웹 카드: 회색 칸의 파일 아이콘 · 이름 · "Text File · Download", 끝에 점선 "+" 카드
    let mut cards = iced::widget::Row::new().spacing(8);
    for a in &d.attachments {
        let ext = a.name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        let kind = match (ext.as_str(), ko) {
            ("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg", false) => "Image",
            ("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg", true) => "이미지",
            ("pdf", _) => "PDF",
            ("txt" | "md" | "log" | "csv", false) => "Text File",
            ("txt" | "md" | "log" | "csv", true) => "텍스트 파일",
            (_, false) => "File",
            (_, true) => "파일",
        };
        // 이미지면 받아 둔 미리보기(웹: 썸네일), 아니면 파일 아이콘
        let thumb: Element<Message> = match app.cached_image(&a.download_url).filter(|_| a.is_image()) {
            Some(h) => container(iced::widget::image(h.clone()).width(Length::Fixed(36.0)).height(Length::Fixed(36.0)).content_fit(iced::ContentFit::Cover)).clip(true).into(),
            None => container(Icon::Attach.view(16.0, pal.icon)).center(Length::Fixed(36.0)).style(move |_| container::Style { background: Some(Background::Color(pal.bg_medium)), border: Border { radius: 6.0.into(), ..Border::default() }, ..Default::default() }).into(),
        };
        let card = button(
            row![
                thumb,
                column![t(ellipsize(&a.name, 18), ty::BODY, pal.text, theme::regular()), t(format!("{kind} · {}", if ko { "다운로드" } else { "Download" }), ty::SMALL, pal.text_weak, theme::regular())].spacing(2),
                space::horizontal(),
                icon_button(pal, Icon::Close, 12.0, 22.0, Message::DeleteAttachment(d.row.gid.clone(), a.gid.clone())),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(if a.host == "asana" {
            Message::OpenAttachment(a.gid.clone(), a.name.clone(), a.view_url.clone())
        } else {
            Message::OpenUrl(a.view_url.clone())
        })
        .width(Length::Fixed(240.0))
        .padding(10)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg })),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
            ..Default::default()
        });
        cards = cards.push(card);
    }
    cards = cards.push(
        button(container(Icon::Plus.view(20.0, pal.icon)).center(Length::Fill))
            .on_press(Message::AttachFiles)
            .width(Length::Fixed(68.0))
            .height(Length::Fixed(58.0))
            .padding(0)
            .style(move |_, st| button::Style {
                background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg })),
                border: Border { radius: 8.0.into(), width: 1.0, color: pal.border_strong },
                ..Default::default()
            }),
    );
    column![head, cards.wrap()].spacing(8).into()
}

/// 프로젝트 줄 섹션 ▾ 목록(그 프로젝트의 섹션, 고르면 옮김)
fn section_dropdown<'a>(app: &'a App, task: &str, project: &str, current: Option<&str>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut col = column![].spacing(0).padding(4);
    // "my" = 내 작업 섹션(담당자 줄의 ▾)
    let list = if project == "my" { app.my_tasks.as_ref() } else { app.projects.get(project) };
    match list {
        None => col = col.push(container(crate::loading::inline(pal, app.loading_phase, app.s.loading)).padding(8)),
        Some(l) => {
            for sec in &l.sections {
                let on = current == Some(sec.gid.as_str());
                col = col.push(
                    button(row![container(if on { Element::from(Icon::Check.view(12.0, pal.text)) } else { space().width(12).into() }).width(Length::Fixed(14.0)), t(ellipsize(&sec.name, 30), ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center).height(Length::Fill))
                        .on_press(Message::PaneMoveSection(task.to_string(), sec.gid.clone()))
                        .width(Length::Fill)
                        .height(Length::Fixed(32.0))
                        .padding([0, 8])
                        .style(widgets::ghost_style(pal, 6.0, pal.text)),
                );
            }
        }
    }
    container(col).width(Length::Fixed(260.0)).style(widgets::menu_style(pal)).into()
}

/// 커스텀 상태 드롭다운 메뉴
fn custom_status_dropdown<'a>(app: &'a App, d: &'a TaskDetail) -> Element<'a, Message> {
    let pal = app.pal;
    let cur = d.row.custom_status.as_ref().map(|s| s.gid.as_str()).unwrap_or("");
    let mut col = column![].padding(4).spacing(2);
    for opt in &d.custom_status_options {
        let on = !cur.is_empty() && cur == opt.gid;
        let st = crate::ipc::CustomStatus { gid: opt.gid.clone(), name: opt.name.clone(), color: opt.color.clone(), abbr: opt.abbr.clone() };
        col = col.push(
            button(
                row![
                    container(if on { Element::from(Icon::Check.view(12.0, pal.text)) } else { space().width(12).into() }).width(Length::Fixed(14.0)),
                    list::status_badge(pal, &st, false, 16.0),
                    t(ellipsize(&opt.name, 26), ty::BODY, pal.text, theme::regular()),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .height(Length::Fill),
            )
            .on_press(Message::SetCustomStatus(d.row.gid.clone(), opt.gid.clone()))
            .width(Length::Fill)
            .height(Length::Fixed(34.0))
            .padding([0, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text)),
        );
    }
    container(col).width(Length::Fixed(240.0)).style(widgets::menu_style(pal)).into()
}

/// 웹 태스크 ⋯ 메뉴(2026-11-24 실측). 공개 API 가 없는 항목(중복 병합·AI·공개 전환)은
/// 브라우저로 연다.
fn task_menu<'a>(app: &'a App, d: &'a TaskDetail) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let g = d.row.gid.clone();
    let web = Message::OpenUrl(d.permalink_url.clone());
    let keycap = |k: &'static str| -> Element<'a, Message> {
        container(t(k, ty::SMALL, pal.text_weak, crate::theme::mono()))
            .padding([1, 5])
            .style(move |_| container::Style { background: Some(Background::Color(pal.bg_medium)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() })
            .into()
    };
    let item = |icon: Icon, en: &'static str, kr: &'static str, keys: &[&'static str], msg: Message, danger: bool| -> Element<'a, Message> {
        let fg = if danger { pal.danger_text } else { pal.text };
        let mut r = row![icon.view(16.0, if danger { pal.danger_text } else { pal.icon }), t(if ko { kr } else { en }, ty::BODY, fg, theme::regular()), space::horizontal()].spacing(8).align_y(Alignment::Center);
        for k in keys {
            r = r.push(keycap(k));
        }
        button(r.spacing(4).height(Length::Fill)).on_press(msg).width(Length::Fill).height(Length::Fixed(32.0)).padding([0, 10]).style(widgets::ghost_style(pal, 6.0, fg)).into()
    };
    let sep = || -> Element<'a, Message> { container(widgets::divider(pal.border)).padding([4, 0]).into() };
    let kind = d.row.resource_subtype.as_str();
    let mut col = column![
        item(Icon::Clipboard, "Add to projects", "프로젝트에 추가", &["Tab", "P"], Message::OpenPanePicker(crate::PickKind::Projects), false),
        item(Icon::Subtask, "Add subtask", "하위 작업 추가", &["Tab", "S"], Message::StartSubtask, false),
        item(Icon::Customize, "Add tags", "태그 추가", &["Tab", "T"], Message::OpenPanePicker(crate::PickKind::Tags), false),
        item(Icon::Attach, "Attach files", "파일 첨부", &[], Message::AttachFiles, false),
        item(Icon::CheckCircle, "Create follow-up task", "후속 작업 만들기", &["Shift", "Tab", "F"], Message::OpenDialog(crate::dialogs::Kind::FollowUp, g.clone()), false),
        item(Icon::Copy, "Merge duplicate tasks", "중복 작업 병합", &["Shift", "Tab", "D"], web.clone(), false),
        sep(),
        item(Icon::ModeAgents, "Summarize task", "작업 요약", &[], web.clone(), false),
        item(Icon::ModeAgents, "Draft subtasks", "하위 작업 초안", &[], web.clone(), false),
        sep(),
    ];
    // Convert to ›: 지금 종류가 아닌 것만(프로젝트로 바꾸기는 브라우저)
    for (k, icon, en, kr) in [("default_task", Icon::CheckCircle, "Convert to task", "작업으로 변환"), ("milestone", Icon::Milestone, "Convert to milestone", "마일스톤으로 변환"), ("approval", Icon::Approval, "Convert to approval", "승인으로 변환")] {
        if kind != k && !(k == "default_task" && kind.is_empty()) {
            col = col.push(item(icon, en, kr, &[], Message::Convert(g.clone(), k), false));
        }
    }
    col = col
        .push(item(Icon::Open, "Convert to project", "프로젝트로 변환", &[], web.clone(), false))
        .push(item(Icon::Copy, "Duplicate task", "작업 복제", &[], Message::CtxDuplicate(g.clone()), false))
        .push(item(Icon::Clipboard, "Print", "인쇄", &[], Message::PrintTask(g.clone()), false));
    if d.memberships.is_empty() {
        let ws = app.me.as_ref().map(|m| m.workspace.name.clone()).unwrap_or_default();
        let label = if ko { "조직에 공개".to_string() } else { format!("Make public to {ws}") };
        col = col.push(
            button(row![Icon::Users.view(16.0, pal.icon), t(label, ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center).height(Length::Fill))
                .on_press(web)
                .width(Length::Fill)
                .height(Length::Fixed(32.0))
                .padding([0, 10])
                .style(widgets::ghost_style(pal, 6.0, pal.text)),
        );
    }
    col = col.push(sep()).push(item(Icon::Trash, "Delete task", "작업 삭제", &["Tab", "Bksp"], Message::CtxDelete(g), true));
    container(col.padding(4)).width(Length::Fixed(300.0)).style(widgets::menu_style(pal)).into()
}

/// "Suggested people" 목록(패널 담당자 칸과 여러 개 선택 바가 같이 쓴다)
pub fn assignee_dropdown<'a>(app: &'a App, p: &'a crate::AssigneePicker, permalink: String) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let gid = p.gid.clone();
    let mut list = column![container(t(if ko { "추천 사용자" } else { "Suggested people" }, ty::SMALL, pal.text_weak, theme::regular())).padding([8, 12])];
    match &p.results {
        None => list = list.push(container(crate::loading::inline(pal, app.loading_phase, s.loading)).padding([6, 12])),
        Some(users) => {
            let count = users.len().min(8);
            let sel = if count > 0 { Some(p.selected.min(count - 1)) } else { None };
            for (idx, u) in users.iter().take(8).enumerate() {
                let active = sel == Some(idx);
                let pick = crate::ipc::UserRef { gid: u.gid.clone(), name: u.name.clone(), photo: u.photo.clone() };
                list = list.push(
                    button(
                        row![
                            app.avatar(&u.gid, &u.name, u.photo.as_deref(), 24.0),
                            t(u.name.as_str(), ty::BODY, pal.text, if active { theme::medium() } else { theme::regular() }),
                            t(u.email.clone().unwrap_or_default(), ty::SMALL, pal.text_weak, theme::regular()),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::PickAssignee(gid.clone(), Some(pick)))
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(move |_, st| button::Style {
                        background: if active {
                            Some(Background::Color(pal.selected_bg))
                        } else if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                            Some(Background::Color(pal.bg_hover))
                        } else {
                            None
                        },
                        text_color: pal.text,
                        ..Default::default()
                    }),
                );
            }
        }
    }
    list = list.push(widgets::divider(pal.border));
    list = list.push(
        button(row![Icon::Users.view(14.0, pal.primary_text), t(if ko { "여러 명에게 배정" } else { "Assign to multiple people" }, ty::BODY, pal.primary_text, theme::regular())].spacing(8).align_y(Alignment::Center))
            .on_press(Message::OpenUrl(permalink))
            .width(Length::Fill)
            .padding([10, 12])
            .style(row_style(pal.bg_hover, None)),
    );
    let dropdown = container(list).width(Length::Fixed(450.0)).style(move |_| container::Style {
        background: Some(Background::Color(pal.bg)),
        border: Border { radius: 4.0.into(), width: 1.0, color: pal.border },
        shadow: Shadow { color: pal.shadow, offset: iced::Vector::new(0.0, 6.0), blur_radius: 12.0 },
        ..Default::default()
    });
    dropdown.into()
}

/// 담당자 칸(웹: 누르면 250×36 입력 + 450 폭 "Suggested people" 목록, × 는 해제)
fn assignee_field<'a>(app: &'a App, d: &'a TaskDetail) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let gid = d.row.gid.clone();
    let current = d.row.assignee.as_ref();
    // my_section_gid 우선 사용: 프로젝트 작업이라도 내 작업 섹션 칩이 항상 표시된다
    let my_sec_gid = d.row.my_section_gid.as_deref().or(d.row.section_gid.as_deref());
    let section = my_sec_gid.and_then(|g| app.my_tasks.as_ref()?.sections.iter().find(|x| x.gid == g));
    let avatar: Element<Message> = match current {
        Some(a) => app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0),
        None => app.empty_avatar(24.0),
    };
    let picker = app.assignee_picker.as_ref().filter(|p| p.gid == gid && app.multi.len() < 2);
    let main: Element<Message> = match picker {
        Some(p) => {
            let input = container(
                row![
                    avatar,
                    text_input(current.map(|a| a.name.as_str()).unwrap_or(if ko { "이름 또는 이메일" } else { "Name or email" }), &p.query)
                        .id(ASSIGNEE_ID)
                        .on_input(Message::AssigneeQuery)
                        .on_submit(Message::AssigneeSubmit)
                        .size(14)
                        .padding(0)
                        .font(theme::regular())
                        .style(move |_, _| iced::widget::text_input::Style {
                            background: Background::Color(Color::TRANSPARENT),
                            border: Border::default(),
                            icon: pal.icon,
                            placeholder: pal.text_weak,
                            value: pal.text,
                            selection: pal.selected_bg,
                        }),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([0, 8])
            .width(Length::Fixed(250.0))
            .height(Length::Fixed(36.0))
            .center_y(Length::Fixed(36.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg)),
                border: Border { radius: 6.0.into(), width: 2.0, color: pal.primary_bg },
                ..Default::default()
            });
            let dropdown = assignee_dropdown(app, p, d.permalink_url.clone());
            crate::popover::popover(input, Some(dropdown), Message::CloseAssigneePicker).keep_open_on_anchor().into()
        }
        None => button(
            row![
                avatar,
                match current {
                    Some(a) => t(a.name.as_str(), ty::BODY, pal.text, theme::regular()),
                    None => t(s.no_assignee, ty::BODY, pal.text_weak, theme::regular()),
                },
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press(Message::OpenAssigneePicker(gid.clone()))
        .padding([4, 6])
        .style(widgets::ghost_style(pal, 8.0, pal.text))
        .into(),
    };
    let mut r = row![main].spacing(8).align_y(Alignment::Center);
    if current.is_some() {
        let rm = button(container(Icon::Close.view_hover(14.0, pal.text_weak, pal.icon_hover)).center(Length::Fill))
            .on_press(Message::PickAssignee(gid.clone(), None))
            .width(Length::Fixed(24.0))
            .height(Length::Fixed(24.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
        r = r.push(widgets::tip_top(pal, rm, if ko { "담당자 제거" } else { "Remove assignee" }));
    }
    if let Some(sec) = section {
        // 웹: 내 작업 섹션 이름 ▾ → 내 작업의 다른 섹션으로 옮기기
        r = r.push(space().width(24));
        let open = app.pane_section_menu.as_deref() == Some("my");
        let chip = button(row![t(sec.name.as_str(), ty::SMALL, pal.text_weak, theme::medium()), Icon::ChevronDown.view(12.0, pal.text_weak)].spacing(4).align_y(Alignment::Center))
            .on_press(Message::PaneSectionMenu(if open { None } else { Some("my".into()) }))
            .padding([2, 6])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
        r = r.push(crate::popover::popover(chip, open.then(|| section_dropdown(app, &gid, "my", Some(sec.gid.as_str()))), Message::PaneSectionMenu(None)));
    }
    r.into()
}

/// 설명·댓글 수정용 컴팩트 서식 도구줄
fn mini_fmt_bar<'a>(app: &'a App, on_fmt: fn(crate::Fmt) -> Message) -> Element<'a, Message> {
    let pal = app.pal;
    let ib = |icon: Icon, f: crate::Fmt| -> Element<'a, Message> { widgets::icon_button(pal, icon, 14.0, 24.0, on_fmt(f)) };
    row![
        ib(Icon::Bold, crate::Fmt::Bold),
        ib(Icon::Italic, crate::Fmt::Italic),
        ib(Icon::Strike, crate::Fmt::Strike),
        ib(Icon::Underline, crate::Fmt::Underline),
        ib(Icon::Link, crate::Fmt::Link),
        ib(Icon::Code, crate::Fmt::Code),
        ib(Icon::Quote, crate::Fmt::Quote),
        ib(Icon::List, crate::Fmt::Bullet),
        ib(Icon::NumList, crate::Fmt::Numbered),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .into()
}

fn selected_mention(app: &App, target: crate::MentionTarget) -> Option<(String, String)> {
    let m = app.mention.as_ref().filter(|m| m.target == target)?;
    let r = m.results.as_ref()?;
    let len = r.len().min(6);
    if len == 0 {
        return None;
    }
    let u = r.get(m.selected.min(len - 1))?;
    Some((u.gid.clone(), u.name.clone()))
}

/// 멘션 조회가 아직 오지 않았다(보이는 목록은 이전 검색어의 것).
fn mention_waiting(app: &App, target: crate::MentionTarget) -> bool {
    app.mention.as_ref().is_some_and(|m| m.target == target && m.waiting())
}

fn mention_key_binding(kp: &text_editor::KeyPress, pick: Option<(String, String)>, waiting: bool) -> Option<text_editor::Binding<Message>> {
    if waiting {
        // 결과가 오기 전의 Enter/Tab: 옛 목록에서 고르지 않고, 결과가 오면 맨 위를 고른다
        let enter = matches!(kp.key.as_ref(), iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter | iced::keyboard::key::Named::Tab));
        return enter.then_some(text_editor::Binding::Custom(Message::MentionPickWhenReady));
    }
    let u = pick?;
    match kp.key.as_ref() {
        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => Some(text_editor::Binding::Custom(Message::MentionMove(1))),
        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => Some(text_editor::Binding::Custom(Message::MentionMove(-1))),
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter | iced::keyboard::key::Named::Tab) => Some(text_editor::Binding::Custom(Message::PickMention(u.0, u.1))),
        _ => None,
    }
}

fn mention_popup<'a>(app: &'a App, target: crate::MentionTarget) -> Option<Element<'a, Message>> {
    let pal = app.pal;
    let m = app.mention.as_ref().filter(|m| m.target == target)?;
    let r = m.results.as_ref().filter(|r| !r.is_empty())?;
    let len = r.len().min(6);
    let sel = m.selected.min(len - 1);
    let mut col = column![].padding(4).spacing(2);
    for (idx, u) in r.iter().take(6).enumerate() {
        let active = idx == sel;
        col = col.push(
            button(
                row![
                    app.avatar(&u.gid, &u.name, u.photo.as_deref(), 24.0),
                    t(ellipsize(&u.name, 22), ty::BODY, pal.text, if active { theme::medium() } else { theme::regular() }),
                    t(u.email.clone().unwrap_or_default(), ty::SMALL, pal.text_weak, theme::regular()),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .height(Length::Fill),
            )
            .on_press(Message::PickMention(u.gid.clone(), u.name.clone()))
            .width(Length::Fill)
            .height(Length::Fixed(36.0))
            .padding([0, 8])
            .style(move |_, st| button::Style {
                background: if active {
                    Some(Background::Color(pal.selected_bg))
                } else if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                    Some(Background::Color(pal.bg_hover))
                } else {
                    None
                },
                text_color: pal.text,
                border: Border { radius: 6.0.into(), ..Border::default() },
                ..Default::default()
            }),
        );
    }
    Some(container(col).width(Length::Fixed(360.0)).style(widgets::menu_style(pal)).into())
}

pub fn view<'a>(app: &'a App, gid: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let detail = app.details.get(gid);
    let completed = detail.map(|d| d.row.completed).unwrap_or(false);
    let permalink = detail.map(|d| d.permalink_url.clone()).unwrap_or_default();

    // 왼쪽: 커스텀 유형이면 상태 칩(배지+이름+▾ → 인앱 드롭다운), 승인 작업이면 3버튼, 아니면 "Mark complete"
    let chip_style = move |active_bg: Option<iced::Color>, border: iced::Color| {
        move |_: &iced::Theme, status: button::Status| button::Style {
            background: Some(Background::Color(match (active_bg, status) {
                (Some(c), _) => c,
                (None, button::Status::Hovered) => pal.bg_medium,
                _ => pal.btn2_bg,
            })),
            text_color: pal.text,
            border: Border { radius: 6.0.into(), width: 1.0, color: border },
            shadow: Shadow::default(),
            snap: true,
        }
    };
    let approval = detail.filter(|d| d.row.resource_subtype == "approval");
    let left: Element<Message> = if let Some(d) = approval {
        let ko = app.lang == crate::i18n::Lang::Ko;
        let st = d.approval_status.as_str();
        let b = |icon: Icon, label: (&'static str, &'static str, &'static str, &'static str), status: &'static str, color: iced::Color| -> Element<'a, Message> {
            let on = st == status;
            let (en, kr) = if on { (label.2, label.3) } else { (label.0, label.1) };
            let tint = iced::Color { a: 0.14, ..color };
            button(row![icon.view(12.0, color), t(if ko { kr } else { en }, ty::SMALL, pal.text, theme::regular())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
                .on_press(Message::SetApproval(d.row.gid.clone(), if on { "pending" } else { status }))
                .height(Length::Fixed(28.0))
                .padding([0, 8])
                .style(chip_style(on.then_some(tint), if on { color } else { pal.border_strong }))
                .into()
        };
        row![
            b(Icon::Check, ("Approve", "승인", "Approved", "승인됨"), "approved", pal.success_text),
            b(Icon::Refresh, ("Request changes", "변경 요청", "Changes requested", "변경 요청됨"), "changes_requested", pal.warning_text),
            b(Icon::Close, ("Reject", "거절", "Rejected", "거절됨"), "rejected", pal.danger_text),
        ]
        .spacing(6)
        .into()
    } else {
        match detail.and_then(|d| d.row.custom_status.as_ref().map(|st| (d, st))) {
            Some((d, st)) => {
                let has_opts = !d.custom_status_options.is_empty();
                let btn = button(
                    row![list::status_mark(app, &d.row, 16.0), t(st.name.as_str(), ty::SMALL, pal.text, theme::regular()), Icon::ChevronDown.view(12.0, pal.icon)]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .height(Length::Fill),
                )
                .on_press(if has_opts {
                    Message::CustomStatusMenu(!app.custom_status_menu)
                } else {
                    Message::OpenUrl(permalink.clone())
                })
                .height(Length::Fixed(28.0))
                .padding([0, 8])
                .style(chip_style(None, pal.border_strong));
                crate::popover::popover(btn, (has_opts && app.custom_status_menu).then(|| custom_status_dropdown(app, d)), Message::CustomStatusMenu(false)).into()
            }
            None => {
                let (icon, color, label, bg, border) = if completed {
                    (Icon::CheckCircleFilled, pal.success_text, s.completed, Some(pal.success_bg), pal.success_icon)
                } else {
                    (Icon::CheckCircle, pal.text_weak, s.mark_complete, None, pal.border_strong)
                };
                // 웹 실측: 호버 시 배경 #d7fed8, 테두리 #46a75a, 글자·아이콘 #257137 (툴팁 없음)
                let hover_bg = if pal.dark { pal.success_bg } else { Color::from_rgb8(0xd7, 0xfe, 0xd8) };
                let hover_border = Color::from_rgb8(0x46, 0xa7, 0x5a);
                let hover_fg = if pal.dark { pal.success_text } else { Color::from_rgb8(0x25, 0x71, 0x37) };
                let lbl = iced::widget::text(label)
                    .size(ty::SMALL.0)
                    .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(ty::SMALL.1)))
                    .font(theme::regular())
                    .wrapping(iced::widget::text::Wrapping::None);
                button(row![icon.view_hover(14.0, color, hover_fg), lbl].spacing(6).align_y(Alignment::Center).height(Length::Fill))
                    .on_press(Message::ToggleComplete(gid.to_string(), !completed))
                    .height(Length::Fixed(28.0))
                    .padding([0, 8])
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: if completed {
                                bg.map(Background::Color)
                            } else if hov {
                                Some(Background::Color(hover_bg))
                            } else {
                                None
                            },
                            text_color: if completed {
                                color
                            } else if hov {
                                hover_fg
                            } else {
                                color
                            },
                            border: Border {
                                radius: 6.0.into(),
                                width: 1.0,
                                color: if completed {
                                    border
                                } else if hov {
                                    hover_border
                                } else {
                                    border
                                },
                            },
                            shadow: Shadow::default(),
                            snap: true,
                        }
                    })
                    .into()
            }
        }
    };
    let ko = app.lang == crate::i18n::Lang::Ko;
    let me_gid = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
    let mut avatars = row![].spacing(-4.0).align_y(Alignment::Center);
    let mut collab_tip: Option<String> = None;
    if let Some(d) = detail && !d.row.followers.is_empty() {
        let mut group = row![].spacing(-4.0).align_y(Alignment::Center);
        // 웹 실측: 아바타 3개 + 전체 협업자 수(예: "6")를 회색 원에 표시(4명 이상일 때)
        for f in d.row.followers.iter().take(3) {
            group = group.push(app.avatar(&f.gid, &f.name, f.photo.as_deref(), 24.0));
        }
        if d.row.followers.len() > 3 {
            group = group.push(
                container(t(d.row.followers.len().to_string(), (10.0, 14.0), pal.text_weak, theme::medium()))
                    .center(Length::Fixed(24.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(pal.bg_medium)),
                        border: Border { radius: 12.0.into(), width: 1.0, color: pal.border },
                        ..Default::default()
                    }),
            );
        }
        let names: Vec<String> = d
            .row
            .followers
            .iter()
            .map(|f| {
                if !me_gid.is_empty() && f.gid == me_gid {
                    if ko { "나".into() } else { "You".into() }
                } else {
                    f.name.clone()
                }
            })
            .collect();
        let joined = names.join("\n");
        avatars = avatars.push(widgets::tip_bottom(pal, group, joined.clone()));
        collab_tip = Some(joined);
    }
    // 웹: 협업자 아바타 옆 "+" → 협업자 추가·빼기(툴팁은 협업자 묶음과 같은 이름 목록)
    let followers_open = app.pane_picker.as_ref().is_some_and(|p| p.kind == crate::PickKind::Followers);
    let plus = button(container(Icon::Plus.view_hover(12.0, pal.icon, pal.icon_hover)).center(Length::Fill))
        .on_press(Message::OpenPanePicker(crate::PickKind::Followers))
        .width(Length::Fixed(24.0))
        .height(Length::Fixed(24.0))
        .padding(0)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg })),
            border: Border { radius: 12.0.into(), width: 1.0, color: pal.border_hover },
            ..Default::default()
        });
    let plus_anchor: Element<Message> = match collab_tip.filter(|_| !followers_open) {
        Some(names) => widgets::tip_bottom(pal, plus, names),
        None => plus.into(),
    };
    avatars = avatars.push(crate::popover::popover(plus_anchor, detail.filter(|_| followers_open).and_then(|d| picker_popup(app, d)), Message::ClosePanePicker));
    let share = button(row![Icon::Users.view(12.0, pal.text), t(s.share, ty::SMALL, pal.text, theme::regular())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
        .on_press(Message::OpenUrl(permalink.clone()))
        .height(Length::Fixed(28.0))
        .padding([0, 8])
        .style(chip_style(None, pal.border_strong));
    // 웹: 좋아요(500ms), 첨부(📎), 하위작업(⧉), 링크 복사, 인앱 전체화면 토글, ⋯, 닫기
    let liked = detail.is_some_and(|d| d.row.liked);
    let likes = detail.map(|d| d.row.num_likes).unwrap_or(0);
    // 웹 실측: 좋아요가 있으면 엄지 왼쪽에 수("1 👍"), 없으면 아이콘만
    let like_icon: Element<Message> = if liked { Icon::LikeFilled.view(16.0, pal.primary_text).into() } else { Icon::Like.view_hover(16.0, pal.icon, pal.icon_hover).into() };
    let like_inner: Element<Message> = if likes > 0 {
        row![t(likes.to_string(), ty::SMALL, if liked { pal.primary_text } else { pal.text_weak }, theme::regular()), like_icon].spacing(4).align_y(Alignment::Center).into()
    } else {
        like_icon
    };
    let like: Element<Message> = widgets::tip_bottom_delay(
        pal,
        button(container(like_inner).center_y(Length::Fill).center_x(Length::Shrink).padding([0, 6]))
            .on_press(Message::ToggleLike)
            .width(Length::Shrink)
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 6.0, pal.icon)),
        if ko { "이 작업 좋아요" } else { "Like this task" },
        500,
    );
    let expand_btn: Element<Message> = widgets::tip_bottom_k(
        pal,
        button(container(Icon::Expand.view_hover(16.0, if app.pane_fullscreen { pal.primary_text } else { pal.icon }, pal.icon_hover)).center(Length::Fill))
            .on_press(Message::TogglePaneFullscreen)
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(move |_, st| button::Style {
                background: if app.pane_fullscreen {
                    Some(Background::Color(pal.selected_bg))
                } else if matches!(st, button::Status::Hovered) {
                    Some(Background::Color(pal.nav_hover))
                } else if matches!(st, button::Status::Pressed) {
                    Some(Background::Color(pal.nav_active))
                } else {
                    None
                },
                text_color: if app.pane_fullscreen { pal.primary_text } else { pal.icon },
                border: Border { radius: 6.0.into(), ..Border::default() },
                shadow: Shadow::default(),
                snap: true,
            }),
        if ko { "전체 화면" } else { "Full screen" },
        &["Tab", "X"],
    );
    let more_btn = icon_button(pal, Icon::More, 16.0, 28.0, Message::PaneMenu(!app.pane_menu));
    let more_anchor: Element<Message> = if app.pane_menu {
        more_btn
    } else {
        widgets::tip_bottom(pal, more_btn, if ko { "더보기" } else { "More" })
    };
    let more: Element<Message> = crate::popover::popover(
        more_anchor,
        detail.filter(|_| app.pane_menu).map(|d| task_menu(app, d)),
        Message::PaneMenu(false),
    )
    .into();
    let toolbar = row![
        left,
        space::horizontal(),
        avatars,
        space().width(8),
        share,
        space().width(8),
        like,
        widgets::tip_bottom(pal, icon_button(pal, Icon::Link, 16.0, 28.0, Message::CopyLink), if ko { "작업 링크 복사" } else { "Copy task link" }),
        expand_btn,
        more,
        widgets::tip_bottom_k(pal, icon_button(pal, Icon::ClosePane, 16.0, 28.0, Message::ClosePane), if ko { "닫기" } else { "Close" }, &["Esc"]),
    ]
    .spacing(4)
    .padding([0, 20])
    .height(Length::Fixed(56.0))
    .align_y(Alignment::Center);

    let body: Element<Message> = match detail {
        Some(d) => body(app, d),
        None => match app.task_errors.get(gid) {
            Some(err) => container(
                column![
                    t(err.as_str(), ty::BODY, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                    button(t(s.retry, ty::BODY, pal.text, theme::medium()))
                        .on_press(Message::Refresh)
                        .padding([4, 12])
                        .style(widgets::secondary_style(pal)),
                ]
                .spacing(12)
                .align_x(Alignment::Center)
                .max_width(420),
            )
            .center(Length::Fill)
            .padding(24)
            .into(),
            None => crate::loading::pane(app),
        },
    };

    // 웹: 제목 위 공개 범위 회색 띠(비공개/협업자 한정은 기존 규칙 + "Make public", 워크스페이스 공개는 "This [custom ]task is visible to <ws>." + ⓘ)
    let private_project = detail.is_some_and(|d| {
        !d.memberships.is_empty() && d.memberships.iter().all(|m| app.projects.get(&m.project.gid).is_some_and(|p| p.privacy_setting == "private"))
    });
    let ws_name = app.me.as_ref().map(|m| m.workspace.name.as_str()).unwrap_or("");
    // 웹 실측(2026-11-30): 워크스페이스 공개 띠는 My tasks 에서 연 패널에만 뜬다(프로젝트·수신함에서 연 같은 작업엔 없음)
    let in_my_tasks = matches!(app.tab().page, crate::Page::MyTasks);
    let banner: Element<Message> = match detail.filter(|d| d.row.parent.is_none()) {
        Some(d) => {
            let ko = app.lang == crate::i18n::Lang::Ko;
            let what = if d.row.custom_status.is_some() {
                if ko { "커스텀 작업" } else { "custom task" }
            } else {
                match d.row.resource_subtype.as_str() {
                    "milestone" => if ko { "마일스톤" } else { "milestone" },
                    "approval" => if ko { "승인" } else { "approval" },
                    _ => if ko { "작업" } else { "task" },
                }
            };
            let is_private_banner = d.memberships.is_empty() || private_project || matches!(d.row.visibility.as_str(), "private" | "collaborators");
            if is_private_banner {
                let me = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
                let others = d.row.visibility == "collaborators" || d.row.followers.iter().any(|f| f.gid != me);
                let msg = match (others, ko) {
                    _ if private_project => if ko { format!("이 {what}은(는) 프로젝트 멤버만 볼 수 있습니다.") } else { format!("This {what} is private to members of this project.") },
                    (false, false) => format!("This {what} is private to you."),
                    (false, true) => format!("이 {what}은(는) 나만 볼 수 있습니다."),
                    (true, false) => format!("This {what} is visible to its collaborators."),
                    (true, true) => format!("이 {what}은(는) 협업자만 볼 수 있습니다."),
                };
                container(
                    row![
                        Icon::Lock.view(12.0, pal.text_weak),
                        t(msg, ty::SMALL, pal.text_weak, theme::regular()),
                        space::horizontal(),
                        button(t(if ko { "공개로 전환" } else { "Make public" }, ty::SMALL, pal.text, theme::regular()))
                            .on_press(Message::OpenUrl(d.permalink_url.clone()))
                            .padding([4, 8])
                            .style(widgets::secondary_style(pal)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 24])
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(Background::Color(pal.bg_medium)), ..Default::default() })
                .into()
            } else if !ws_name.is_empty() && in_my_tasks {
                let msg = if ko {
                    format!("이 {what}은(는) {ws_name}에 공개되어 있습니다.")
                } else {
                    format!("This {what} is visible to {ws_name}.")
                };
                container(
                    row![
                        t(msg, ty::SMALL, pal.text_weak, theme::regular()),
                        Icon::Help.view(12.0, pal.text_weak),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 24])
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(Background::Color(pal.bg_medium)), ..Default::default() })
                .into()
            } else {
                space().into()
            }
        }
        // space().height(0) 은 Size::is_void() 로 column! 에서 빠져 뒤의 body·composer 트리 인덱스를 민다
        None => space().into(),
    };
    column![toolbar, widgets::divider(pal.border), banner, body, composer(app)]
        .height(Length::Fill)
        .into()
}

fn field<'a>(app: &'a App, label: &'a str, value: Element<'a, Message>) -> Element<'a, Message> {
    row![
        container(t(label, ty::SMALL, app.pal.text_weak, theme::regular())).width(Length::Fixed(128.0)),
        value,
    ]
    .align_y(Alignment::Center)
    .height(Length::Fixed(40.0))
    .into()
}

fn weak<'a>(app: &'a App, s: &'a str) -> Element<'a, Message> {
    t(s, ty::BODY, app.pal.text_weak, theme::regular()).into()
}

fn cf_type_icon(kind: &str) -> Icon {
    match kind {
        "enum" | "multi_enum" => Icon::ChevronDown,
        "date" => Icon::Calendar,
        "people" => Icon::Users,
        "number" => Icon::Sort,
        "text" => Icon::TextStyle,
        _ => Icon::Customize,
    }
}

fn body<'a>(app: &'a App, d: &'a TaskDetail) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let draft = app.draft.as_ref().filter(|x| x.gid == d.row.gid);

    let title: Element<Message> = match draft {
        Some(dr) => text_editor(&dr.title_editor)
            .on_action(Message::TitleAction)
            .key_binding(|kp| {
                if !matches!(kp.status, text_editor::Status::Focused { .. }) {
                    return None;
                }
                if matches!(kp.key.as_ref(), iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)) {
                    Some(text_editor::Binding::Custom(Message::FlushDraft))
                } else {
                    text_editor::Binding::from_key_press(kp)
                }
            })
            .size(24)
            .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(32.0)))
            .font(theme::medium())
            .padding([0, 0])
            .height(Length::Shrink)
            .min_height(32)
            .style(move |_, status| text_editor::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border {
                    radius: 6.0.into(),
                    width: 1.0,
                    color: match status {
                        text_editor::Status::Hovered | text_editor::Status::Focused { .. } => pal.border_hover,
                        _ => Color::TRANSPARENT,
                    },
                },
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None => t(d.row.name.as_str(), (24.0, 32.0), pal.text, theme::medium()).wrapping(iced::widget::text::Wrapping::Word).into(),
    };
    let parent: Option<Element<Message>> = d.row.parent.as_ref().map(|p| {
        button(t(ellipsize(&p.name, 60), (14.0, 22.0), pal.text_weak, theme::regular()))
            .on_press(Message::OpenTask(p.gid.clone()))
            .padding(0)
            .style(row_style(Color::TRANSPARENT, None))
            .into()
    });

    let assignee = assignee_field(app, d);

    // 웹: Due date(시작일~마감일·시각 포함) 누르면 날짜·시각 선택 팝오버
    let circle = container(Icon::Calendar.view(14.0, pal.icon)).center(Length::Fixed(24.0)).style(move |_| container::Style {
        border: Border { radius: 12.0.into(), width: 1.0, color: pal.border_hover },
        ..Default::default()
    });
    let due_label: Element<Message> = match dates::range_label(d.row.start_on.as_deref(), d.row.due_on.as_deref(), d.row.due_at.as_deref(), app.s, app.lang, dates::now()) {
        Some((lbl, tone)) => {
            let color = match tone {
                dates::DueTone::Overdue => pal.danger_text,
                dates::DueTone::Soon => pal.success_text,
                dates::DueTone::Normal => pal.text,
            };
            t(lbl, ty::BODY, color, theme::regular()).into()
        }
        None => weak(app, s.no_due),
    };
    let open = app.due_picker.as_ref().filter(|p| p.gid == d.row.gid && p.anchor == crate::picker::Anchor::Pane);
    let due_btn = button(row![circle, due_label].spacing(8).align_y(Alignment::Center))
        .on_press(Message::OpenDuePicker(d.row.gid.clone(), crate::picker::Anchor::Pane))
        .padding([2, 4])
        .style(widgets::ghost_style(pal, 8.0, pal.text));
    let due_anchor: Element<Message> = if open.is_some() {
        due_btn.into()
    } else {
        widgets::tip_top_k_delay(pal, due_btn, if ko { "마감일" } else { "Due date" }, &["Tab", "D"], 500)
    };
    let due: Element<Message> = crate::popover::popover(
        due_anchor,
        open.map(|p| crate::picker::view_full(app, p, d.row.start_on.as_deref(), d.row.due_on.as_deref(), d.row.due_at.as_deref())),
        Message::CloseDuePicker,
    )
    .into();

    use crate::PickKind;
    let picking = |k: PickKind| app.pane_picker.as_ref().is_some_and(|p| p.kind == k);
    let mut projects = column![].spacing(4);
    let has_fields = !d.custom_fields.is_empty();
    // 부모 작업의 프로젝트 중 이 작업에 직접 붙지 않은 것 = 웹 "Inherited projects"
    let inherited: Vec<&crate::ipc::ProjectRef> = d.row.parent_projects.iter().filter(|p| !d.memberships.iter().any(|m| m.project.gid == p.gid)).collect();
    // 필드 표가 상속 프로젝트 아래에 붙는 경우(직접 프로젝트 없음) — 웹은 필드를 그 프로젝트 밑에 들여 보인다
    let fields_under_inherited = d.memberships.is_empty() && !inherited.is_empty();
    // 웹 실측: 프로젝트 줄 왼쪽 ▾(필드 접기/펼치기), 필드가 없으면 같은 폭만 비운다
    let caret = |show: bool| -> Element<Message> {
        if show {
            widgets::tip_top(
                pal,
                icon_button(pal, if app.pane_proj_collapsed { Icon::ChevronRight } else { Icon::ChevronDown }, 12.0, 20.0, Message::TogglePaneProjFields),
                if app.pane_proj_collapsed {
                    if ko { "필드 펼치기" } else { "Show fields" }
                } else if ko {
                    "필드 접기"
                } else {
                    "Hide fields"
                },
            )
        } else {
            space().width(20).into()
        }
    };
    for m in &d.memberships {
        let mut r = row![
            caret(has_fields),
            widgets::swatch(m.project.color.as_deref(), 12.0, 3.0),
            button(t(ellipsize(&m.project.name, 36), ty::BODY, pal.text, theme::regular()))
                .on_press(Message::Navigate(crate::Page::Project { gid: m.project.gid.clone(), name: m.project.name.clone() }))
                .padding(0)
                .style(row_style(Color::TRANSPARENT, None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let open = app.pane_section_menu.as_deref() == Some(m.project.gid.as_str());
        let sec_name = m.section.as_ref().map(|x| x.name.clone()).unwrap_or_else(|| if ko { "섹션 없음".into() } else { "Untitled section".into() });
        let chip = button(row![t(ellipsize(&sec_name, 24), ty::SMALL, pal.text_weak, theme::regular()), Icon::ChevronDown.view(12.0, pal.icon)].spacing(2).align_y(Alignment::Center))
            .on_press(Message::PaneSectionMenu(if open { None } else { Some(m.project.gid.clone()) }))
            .padding([2, 6])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
        r = r.push(crate::popover::popover(chip, open.then(|| section_dropdown(app, &d.row.gid, &m.project.gid, m.section.as_ref().map(|x| x.gid.as_str()))), Message::PaneSectionMenu(None)));
        if app.pane_proj_hover.as_deref() == Some(m.project.gid.as_str()) || open {
            r = r.push(widgets::tip_top(
                pal,
                icon_button(pal, Icon::Close, 12.0, 22.0, Message::RemoveRel(PickKind::Projects, m.project.gid.clone())),
                if ko { "프로젝트 제거" } else { "Remove project" },
            ));
        } else {
            r = r.push(space().width(22));
        }
        let proj_row = iced::widget::mouse_area(r)
            .on_enter(Message::PaneProjHover(Some(m.project.gid.clone())))
            .on_exit(Message::PaneProjUnhover(m.project.gid.clone()));
        projects = projects.push(proj_row);
    }
    if !inherited.is_empty() {
        if d.memberships.is_empty() {
            projects = projects.push(
                container(t(if ko { "직접 추가된 프로젝트 없음" } else { "No direct projects" }, ty::BODY, pal.text_weak, theme::regular())).padding(Padding { top: 2.0, bottom: 4.0, ..Padding::ZERO }),
            );
        }
        // 웹 실측: 회색 둥근 머리글 "▾ Inherited projects ⓘ"(누르면 접기), ⓘ 툴팁 "Projects that have a relationship to this task through the parent task"
        let collapsed = app.pane_inherited_collapsed;
        let info = widgets::tip_top(
            pal,
            container(Icon::Info.view(14.0, pal.icon)).padding(2),
            if ko { "부모 작업을 통해 이 작업과 연결된 프로젝트" } else { "Projects that have a relationship to this task through the parent task" },
        );
        let head = button(
            row![
                (if collapsed { Icon::TriangleRight } else { Icon::Triangle }).view(12.0, pal.text_weak),
                t(if ko { "상속된 프로젝트" } else { "Inherited projects" }, ty::BODY, pal.text, theme::regular()),
                info,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press(Message::TogglePaneInherited)
        .width(Length::Fill)
        .padding([6, 8])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if matches!(status, button::Status::Hovered) { pal.bg_hover } else { pal.bg_medium })),
            border: Border { radius: 8.0.into(), ..Border::default() },
            text_color: pal.text,
            ..Default::default()
        });
        projects = projects.push(head);
        if !collapsed {
            for p in &inherited {
                projects = projects.push(
                    row![
                        caret(has_fields && fields_under_inherited),
                        widgets::swatch(p.color.as_deref(), 12.0, 3.0),
                        button(t(ellipsize(&p.name, 36), ty::BODY, pal.text, theme::regular()))
                            .on_press(Message::Navigate(crate::Page::Project { gid: p.gid.clone(), name: p.name.clone() }))
                            .padding(0)
                            .style(row_style(Color::TRANSPARENT, None)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .padding(Padding { left: 20.0, top: 4.0, bottom: 4.0, ..Padding::ZERO }),
                );
            }
        }
    }
    let add_project = crate::popover::popover(
        widgets::tip_top(pal, icon_button(pal, Icon::Plus, 14.0, 24.0, Message::OpenPanePicker(PickKind::Projects)), if ko { "프로젝트 추가" } else { "Add project" }),
        if picking(PickKind::Projects) { picker_popup(app, d) } else { None },
        Message::ClosePanePicker,
    );
    let mut projects_label = row![t(s.col_projects, ty::BODY, pal.text, theme::regular())].spacing(4).align_y(Alignment::Center);
    // 웹 실측: 개수 배지는 상속 프로젝트까지 센다(직접 0 + 상속 1 → "Projects 1")
    let proj_count = d.memberships.len() + inherited.len();
    if proj_count > 0 {
        projects_label = projects_label.push(
            container(t(proj_count.to_string(), ty::SMALL, pal.text_weak, theme::regular()))
                .padding([0, 5])
                .style(move |_| container::Style { background: Some(Background::Color(pal.bg_medium)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() }),
        );
    }
    let projects_label = projects_label.push(add_project);
    let mut proj_right_tools = row![].spacing(2).align_y(Alignment::Center);
    // 웹 실측: 오른쪽 돋보기 = "Search fields". 누르면 같은 자리에 검색 칸(× 로 지우고 닫기), 입력하면 이름·값이 맞는 필드 줄만 남고 프로젝트 줄은 숨는다
    let field_q = app.pane_field_query.as_deref();
    if has_fields {
        match field_q {
            Some(q) => {
                proj_right_tools = proj_right_tools.push(
                    container(
                        row![
                            Icon::Search.view(14.0, pal.icon),
                            iced::widget::text_input(if ko { "필드 검색" } else { "Search fields" }, q)
                                .id(FIELD_SEARCH_ID)
                                .on_input(|v| Message::PaneFieldSearch(Some(v)))
                                .size(14)
                                .padding(0)
                                .font(theme::regular())
                                .style(move |_, _| iced::widget::text_input::Style {
                                    background: Background::Color(Color::TRANSPARENT),
                                    border: Border::default(),
                                    icon: pal.icon,
                                    placeholder: pal.text_disabled,
                                    value: pal.text,
                                    selection: pal.selected_bg,
                                })
                                .width(Length::Fixed(180.0)),
                            widgets::tip_top(pal, icon_button(pal, Icon::Close, 12.0, 20.0, Message::PaneFieldSearch(None)), if ko { "검색 지우기" } else { "Clear search" }),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([3, 8])
                    .style(move |_| container::Style {
                        border: Border { radius: 6.0.into(), width: 1.0, color: pal.primary_bg },
                        ..Default::default()
                    }),
                );
            }
            None => {
                proj_right_tools = proj_right_tools.push(widgets::tip_top(
                    pal,
                    icon_button(pal, Icon::Search, 14.0, 24.0, Message::PaneFieldSearch(Some(String::new()))),
                    if ko { "필드 검색" } else { "Search fields" },
                ));
            }
        }
    }

    // 태그: 색상 알약 + × 빼기 + 새 태그 생성 지원
    let tags: Option<Element<Message>> = (!d.tags.is_empty() || picking(PickKind::Tags)).then(|| {
        let mut r = row![].spacing(6).align_y(Alignment::Center);
        for g in &d.tags {
            let (bg, fg) = theme::project_chip(g.color.as_deref(), pal.dark);
            r = r.push(
                container(row![t(ellipsize(&g.name, 20), ty::SMALL, fg, theme::regular()), icon_button(pal, Icon::Close, 10.0, 18.0, Message::RemoveRel(PickKind::Tags, g.gid.clone()))].spacing(2).align_y(Alignment::Center))
                    .padding(Padding { left: 8.0, right: 2.0, top: 2.0, bottom: 2.0 })
                    .style(move |_| container::Style { background: Some(Background::Color(bg)), border: Border { radius: 12.0.into(), ..Border::default() }, ..Default::default() }),
            );
        }
        r = r.push(crate::popover::popover(
            icon_button(pal, Icon::Plus, 14.0, 24.0, Message::OpenPanePicker(PickKind::Tags)),
            if picking(PickKind::Tags) { picker_popup(app, d) } else { None },
            Message::ClosePanePicker,
        ));
        field(app, if ko { "태그" } else { "Tags" }, r.wrap().into())
    });

    // 의존 관계: 선행(Blocked by) + 후행(Blocking) 모두 표시, 추가 버튼은 웹처럼 "Add dependencies" 하나(팝오버 안에서 선행/후행 전환)
    let mut deps = column![].spacing(4);
    for x in &d.dependencies {
        let (ic, col_ic) = if x.completed { (Icon::CheckCircleFilled, pal.success_icon) } else { (Icon::CheckCircle, pal.icon) };
        deps = deps.push(
            row![
                Icon::Clock.view(12.0, pal.text_weak),
                t(if ko { "선행 작업" } else { "Blocked by" }, ty::SMALL, pal.text_weak, theme::regular()),
                ic.view(14.0, col_ic),
                button(t(ellipsize(&x.name, 38), ty::BODY, if x.completed { pal.text_weak } else { pal.text }, theme::regular())).on_press(Message::OpenTask(x.gid.clone())).padding(0).style(row_style(Color::TRANSPARENT, None)),
                icon_button(pal, Icon::Close, 12.0, 22.0, Message::RemoveRel(PickKind::Deps, x.gid.clone())),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    for x in &d.dependents {
        let (ic, col_ic) = if x.completed { (Icon::CheckCircleFilled, pal.success_icon) } else { (Icon::CheckCircle, pal.icon) };
        deps = deps.push(
            row![
                Icon::ChevronRight.view(12.0, pal.text_weak),
                t(if ko { "후행 작업" } else { "Blocking" }, ty::SMALL, pal.text_weak, theme::regular()),
                ic.view(14.0, col_ic),
                button(t(ellipsize(&x.name, 38), ty::BODY, if x.completed { pal.text_weak } else { pal.text }, theme::regular())).on_press(Message::OpenTask(x.gid.clone())).padding(0).style(row_style(Color::TRANSPARENT, None)),
                icon_button(pal, Icon::Close, 12.0, 22.0, Message::RemoveRel(PickKind::Dependents, x.gid.clone())),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    let dep_picker_open = picking(PickKind::Deps) || picking(PickKind::Dependents);
    let dep_btn = crate::popover::popover(
        button(t(s.add_dependencies, ty::SMALL, pal.text_weak, theme::regular()))
            .on_press(Message::OpenPanePicker(PickKind::Deps))
            .padding([2, 4])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
        if dep_picker_open { picker_popup(app, d) } else { None },
        Message::ClosePanePicker,
    );
    deps = deps.push(dep_btn);

    let mut fields = column![
        field(app, s.assignee, assignee),
        field(app, s.due_date, due),
        row![container(t(s.dependencies, ty::SMALL, pal.text_weak, theme::regular())).width(Length::Fixed(128.0)).padding(Padding { top: 10.0, ..Padding::ZERO }), deps.padding([6, 0])],
    ];
    // 웹 실측: "Projects 1 +" 머리글(오른쪽 검색) → 프로젝트 줄들 → 칸 나뉜 필드 표(왼쪽 2/5 유형 아이콘+이름 | 오른쪽 값)
    let query = field_q.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
    let mut proj_block = column![row![projects_label, space::horizontal(), proj_right_tools].align_y(Alignment::Center).height(Length::Fixed(36.0))].spacing(2);
    if query.is_none() {
        proj_block = proj_block.push(projects.padding(Padding { bottom: 4.0, ..Padding::ZERO }));
    }
    // 필드가 상속 프로젝트 밑에 있을 때는 "Inherited projects" 를 접으면 함께 숨는다(검색 중엔 보임)
    let inherited_hidden = fields_under_inherited && app.pane_inherited_collapsed && query.is_none();
    if has_fields && (!app.pane_proj_collapsed || query.is_some()) && !inherited_hidden {
        let mut table = column![widgets::divider(pal.border)];
        let matches = |f: &&crate::ipc::CustomField| match &query {
            Some(q) => f.name.to_lowercase().contains(q.as_str()) || f.display_value.as_deref().is_some_and(|v| v.to_lowercase().contains(q.as_str())),
            None => true,
        };
        for f in d.custom_fields.iter().filter(matches) {
            table = table.push(
                row![
                    container(
                        row![cf_type_icon(&f.kind).view(12.0, pal.icon), t(ellipsize(&f.name, 24), ty::SMALL, pal.text_weak, theme::regular())]
                            .spacing(6)
                            .align_y(Alignment::Center),
                    )
                    .padding([0, 4])
                    .center_y(Length::Fill)
                    .width(Length::FillPortion(2)),
                    container(space()).width(Length::Fixed(1.0)).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(pal.border)), ..Default::default() }),
                    container(list::cf_cell(app, &d.row.gid, f, Some(f))).padding([0, 8]).center_y(Length::Fill).width(Length::FillPortion(3)),
                ]
                .height(Length::Fixed(36.0)),
            );
            table = table.push(widgets::divider(pal.border));
        }
        let indent = if fields_under_inherited && query.is_none() { 20.0 } else { 0.0 };
        proj_block = proj_block.push(container(table).padding(Padding { left: indent, ..Padding::ZERO }));
    }
    fields = fields.push(container(proj_block).padding(Padding { top: 6.0, ..Padding::ZERO }));
    if let Some(tg) = tags {
        fields = fields.push(tg);
    }

    let notes: Element<Message> = match draft {
        Some(dr) if dr.notes_locked => column![
            match app.rich.get(&format!("notes:{}", d.row.gid)) {
                Some(blocks) => crate::html::view_with_images(app, blocks, Some(&d.inline_images)),
                None => t(d.notes.as_str(), ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).into(),
            },
            button(
                row![
                    Icon::Open.view(12.0, pal.primary_text),
                    t(s.rich_notes_hint, ty::SMALL, pal.primary_text, theme::regular())
                        .wrapping(iced::widget::text::Wrapping::Word)
                        .width(Length::Fill),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .on_press(Message::OpenUrl(d.permalink_url.clone()))
            .width(Length::Fill)
            .padding(0)
            .style(row_style(Color::TRANSPARENT, None)),
        ]
        .spacing(8)
        .into(),
        Some(dr) if dr.notes_rich && !dr.notes_editing => button(match app.rich.get(&format!("notes:{}", d.row.gid)) {
            Some(blocks) => crate::html::view_with_images(app, blocks, Some(&d.inline_images)),
            None => t(d.notes.as_str(), ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).into(),
        })
        .on_press(Message::EditNotes)
        .width(Length::Fill)
        .padding(8)
        .style(move |_, st| button::Style {
            border: Border { radius: 6.0.into(), width: 1.0, color: if matches!(st, button::Status::Hovered) { pal.border_hover } else { Color::TRANSPARENT } },
            ..Default::default()
        })
        .into(),
        Some(dr) => {
            let notes_mention = selected_mention(app, crate::MentionTarget::Notes);
    let notes_waiting = mention_waiting(app, crate::MentionTarget::Notes);
            let ed: Element<Message> = text_editor(&dr.notes)
                .id(NOTES_ID)
                .highlight_with::<crate::livefmt::Live>(crate::livefmt::Settings::new(&pal, dr.notes_mentions.iter().map(|m| m.0.clone()).collect(), &dr.notes), crate::livefmt::to_format)
                .placeholder(match (d.row.resource_subtype.as_str(), ko) {
                    ("approval", true) => "이 승인은 무엇에 관한 것인가요?",
                    ("approval", false) => "What is this approval about?",
                    ("milestone", true) => "이 마일스톤은 무엇에 관한 것인가요?",
                    ("milestone", false) => "What is this milestone about?",
                    _ => s.description_ph,
                })
                .on_action(Message::NotesAction)
                .key_binding(move |kp| {
                    if !matches!(kp.status, text_editor::Status::Focused { .. }) {
                        return None;
                    }
                    if let Some(b) = mention_key_binding(&kp, notes_mention.clone(), notes_waiting) {
                        return Some(b);
                    }
                    if let Some(f) = fmt_shortcut(&kp) {
                        return Some(text_editor::Binding::Custom(Message::NotesFormat(f)));
                    }
                    if let Some(b) = paste_binding(&kp, crate::MentionTarget::Notes) {
                        return Some(b);
                    }
                    text_editor::Binding::from_key_press(kp)
                })
                .size(14)
                .font(theme::regular())
                .padding(8)
                .height(Length::Shrink)
                .min_height(80)
                .style(move |_, status| text_editor::Style {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border {
                        radius: 6.0.into(),
                        width: 1.0,
                        color: match status {
                            text_editor::Status::Hovered | text_editor::Status::Focused { .. } => pal.border_hover,
                            _ => Color::TRANSPARENT,
                        },
                    },
                    placeholder: pal.text_disabled,
                    value: pal.text,
                    selection: pal.selected_bg,
                })
                .into();
            let ed: Element<Message> = crate::popover::popover(ed, mention_popup(app, crate::MentionTarget::Notes), Message::CloseMention).keep_open_on_anchor().into();
            let mut box_ = column![ed].spacing(4);
            if dr.notes_editing || dr.notes_dirty {
                let web_btn = || {
                    button(
                        row![
                            Icon::Open.view(12.0, pal.text_weak),
                            t(if ko { "브라우저에서 서식 편집" } else { "Edit formatting in browser" }, ty::SMALL, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::None),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::OpenUrl(d.permalink_url.clone()))
                    .padding([2, 8])
                    .style(widgets::ghost_style(pal, 4.0, pal.text_weak))
                };
                let done_btn = button(t(if ko { "완료" } else { "Done" }, ty::SMALL, pal.text, theme::medium()).wrapping(iced::widget::text::Wrapping::None))
                    .on_press(Message::FinishNotesEdit)
                    .padding([3, 12])
                    .style(widgets::secondary_style(pal));
                let narrow = crate::shell::pane_w(app) < 560.0;
                if dr.notes_rich && narrow {
                    box_ = box_
                        .push(row![mini_fmt_bar(app, Message::NotesFormat), space::horizontal(), done_btn].spacing(8).align_y(Alignment::Center))
                        .push(row![space::horizontal(), web_btn()].align_y(Alignment::Center));
                } else {
                    let mut foot = row![mini_fmt_bar(app, Message::NotesFormat), space::horizontal()].spacing(8).align_y(Alignment::Center);
                    if dr.notes_rich {
                        foot = foot.push(web_btn());
                    }
                    foot = foot.push(done_btn);
                    box_ = box_.push(foot);
                }
            }
            box_.into()
        }
        None => t(d.notes.as_str(), ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).into(),
    };

    // 웹: "Subtasks +" 머리글 + 오른쪽 정렬 아이콘, 목록(상태 배지·담당자 아바타·인라인 마감일), 맨 끝 "Add subtask" 입력 줄
    let mut sub_head = row![t(s.subtasks, (14.0, 20.0), pal.text, theme::medium())].spacing(4).align_y(Alignment::Center);
    if !d.subtasks.is_empty() {
        let done = d.subtasks.iter().filter(|x| x.completed).count();
        sub_head = sub_head.push(
            container(t(format!("{done} / {}", d.subtasks.len()), ty::SMALL, pal.text_weak, theme::regular()))
                .padding([0, 6])
                .style(move |_| container::Style { background: Some(Background::Color(pal.bg_medium)), border: Border { radius: 4.0.into(), ..Border::default() }, ..Default::default() }),
        );
    }
    sub_head = sub_head.push(widgets::tip_bottom(pal, icon_button(pal, Icon::Plus, 14.0, 24.0, Message::StartSubtask), if ko { "하위 작업 추가" } else { "Add subtask" }));
    sub_head = sub_head.push(space::horizontal());
    let sort_btn = button(container(Icon::Sort.view_hover(14.0, if app.subtask_sort_incomplete { pal.primary_text } else { pal.icon }, pal.icon_hover)).center(Length::Fill))
        .on_press(Message::ToggleSubtaskSort)
        .width(Length::Fixed(24.0))
        .height(Length::Fixed(24.0))
        .padding(0)
        .style(widgets::ghost_style(pal, 4.0, pal.icon));
    sub_head = sub_head.push(widgets::tip_top(
        pal,
        sort_btn,
        if app.subtask_sort_incomplete {
            if ko { "원래 순서" } else { "Original order" }
        } else if ko {
            "미완료 우선 정렬"
        } else {
            "Sort incomplete first"
        },
    ));
    let mut subtasks = column![sub_head].spacing(4);
    if !d.subtasks.is_empty() {
        subtasks = subtasks.push(widgets::divider(pal.border));
    }
    let mut ordered_subs: Vec<&crate::ipc::TaskRow> = d.subtasks.iter().collect();
    if app.subtask_sort_incomplete {
        ordered_subs.sort_by_key(|st| st.completed);
    }
    for st in ordered_subs {
        let done = st.completed;
        let st_avatar: Element<Message> = match &st.assignee {
            Some(a) => app.avatar(&a.gid, &a.name, a.photo.as_deref(), 22.0),
            None => app.empty_avatar(22.0),
        };
        // 웹 실측: 빈 마감일·담당자 원과 ">" 는 줄에 올렸을 때만(값이 있으면 항상) 보인다
        let hov = app.hovered.as_deref() == Some(st.gid.as_str());
        let picking_this = app.due_picker.as_ref().is_some_and(|p| p.gid == st.gid) || app.assignee_picker.as_ref().is_some_and(|p| p.gid == st.gid);
        let mut st_row = row![
            list::status_mark(app, st, 16.0),
            t(ellipsize(&st.name, 58), ty::BODY, if done { pal.text_weak } else { pal.text }, theme::regular()),
            space::horizontal(),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .height(Length::Fixed(36.0));
        if hov || picking_this || st.due_on.is_some() || st.due_at.is_some() || st.start_on.is_some() {
            st_row = st_row.push(list::due_cell(app, st, crate::picker::Anchor::Subtask, list::DueLook::PaneSubtask));
        }
        if hov || picking_this || st.assignee.is_some() {
            st_row = st_row.push(button(st_avatar).on_press(Message::OpenAssigneePicker(st.gid.clone())).padding(0).style(row_style(Color::TRANSPARENT, None)));
        }
        st_row = st_row.push(container(if hov { Element::from(Icon::ChevronRight.view(12.0, pal.icon)) } else { space().width(12).into() }).width(Length::Fixed(12.0)));
        subtasks = subtasks.push(
            column![
                iced::widget::mouse_area(
                    button(st_row)
                        .on_press(Message::OpenTask(st.gid.clone()))
                        .width(Length::Fill)
                        .padding([0, 4])
                        .style(row_style(pal.bg_hover, None)),
                )
                .on_enter(Message::Hover(Some(st.gid.clone())))
                .on_exit(Message::Hover(None)),
                widgets::divider(pal.border),
            ],
        );
    }
    let subtask_add: Element<Message> = match &app.subtask_input {
        Some(v) => {
            let mut c = column![];
            if d.subtasks.is_empty() {
                c = c.push(widgets::divider(pal.border));
            }
            c.push(
                row![
                    Icon::CheckCircle.view(16.0, pal.icon),
                    iced::widget::text_input(s.add_subtask, v)
                        .id(SUBTASK_INPUT_ID)
                        .on_input(Message::SubtaskEdited)
                        .on_submit(Message::SubtaskSubmit)
                        .size(14)
                        .padding(0)
                        .font(theme::regular())
                        .style(move |_, _| iced::widget::text_input::Style {
                            background: Background::Color(Color::TRANSPARENT),
                            border: Border::default(),
                            icon: pal.icon,
                            placeholder: pal.text_disabled,
                            value: pal.text,
                            selection: pal.selected_bg,
                        }),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .height(Length::Fixed(36.0))
                .padding([0, 4]),
            )
            .push(widgets::divider(pal.border))
            .into()
        }
        None => {
            let mut c = column![];
            if d.subtasks.is_empty() {
                c = c.push(widgets::divider(pal.border));
            }
            c.push(
                button(
                    row![
                        t(s.add_subtask, ty::SMALL, pal.text_weak, theme::regular()),
                        space::horizontal(),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .height(Length::Fixed(36.0)),
                )
                .on_press(Message::StartSubtask)
                .width(Length::Fill)
                .height(Length::Fixed(36.0))
                .padding([0, 4])
                .style(row_style(pal.bg_hover, None)),
            )
            .push(widgets::divider(pal.border))
            .into()
        }
    };
    subtasks = subtasks.push(subtask_add);

    // 웹: Comments(댓글·완료·승인 같은 주요 활동) / All activity 탭, 오른쪽 "⇅ Newest"(누르면 Oldest)
    let tab = |label: &'a str, on: bool, msg: Message| -> Element<'a, Message> {
        button(t(label, ty::BODY, if on { pal.primary_text } else { pal.text_weak }, if on { theme::medium() } else { theme::regular() }))
            .on_press(msg)
            .padding([4, 8])
            .style(move |_, st| button::Style {
                background: Some(Background::Color(if on { pal.selected_bg } else if matches!(st, button::Status::Hovered) { pal.bg_hover } else { Color::TRANSPARENT })),
                border: Border { radius: 6.0.into(), ..Border::default() },
                ..Default::default()
            })
            .into()
    };
    let order = button(row![Icon::Sort.view(12.0, pal.text_weak), t(if app.activity_oldest { if ko { "오래된 순" } else { "Oldest" } } else if ko { "최신순" } else { "Newest" }, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
        .on_press(Message::ActivityOrder(!app.activity_oldest))
        .padding([4, 8])
        .style(widgets::ghost_style(pal, 6.0, pal.text_weak));
    let mut activity = column![
        row![tab(s.comments, !app.activity_all, Message::ActivityTab(false)), tab(s.all_activity, app.activity_all, Message::ActivityTab(true)), space::horizontal(), order]
            .spacing(4)
            .align_y(Alignment::Center),
    ]
    .spacing(16);
    let comment_gids: std::collections::HashSet<&str> = d.stories.iter().filter(|st| st.kind == "comment").filter_map(|st| st.comment_gid.as_deref().filter(|s| !s.is_empty())).collect();
    // 최상위 댓글의 comment_gid(다른 댓글에 앵커되지 않은 댓글)만 부모로 인정해 1단계 중첩 유지
    let top_comment_gids: std::collections::HashSet<&str> = d
        .stories
        .iter()
        .filter(|st| st.kind == "comment")
        .filter(|st| st.anchor_gid.as_deref().is_none_or(|a| !comment_gids.contains(a) || st.comment_gid.as_deref() == Some(a)))
        .filter_map(|st| st.comment_gid.as_deref().filter(|s| !s.is_empty()))
        .collect();
    let mut replies_by_parent: std::collections::HashMap<&str, Vec<&crate::ipc::Story>> = std::collections::HashMap::new();
    let mut reply_story_gids: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for st in &d.stories {
        if st.kind == "comment"
            && let Some(anchor) = st.anchor_gid.as_deref().filter(|a| top_comment_gids.contains(a) && st.comment_gid.as_deref() != Some(*a))
        {
            replies_by_parent.entry(anchor).or_default().push(st);
            reply_story_gids.insert(st.gid.as_str());
        }
    }
    let key_event = |st: &crate::ipc::Story| st.kind == "comment" || matches!(st.resource_subtype.as_str(), "marked_complete" | "marked_incomplete") || st.resource_subtype.contains("approv") || st.resource_subtype == "attachment_added";
    let shown: Vec<&crate::ipc::Story> = d.stories.iter().filter(|st| !reply_story_gids.contains(st.gid.as_str()) && (app.activity_all || key_event(st))).collect();
    let mut shown: Vec<&crate::ipc::Story> = if app.activity_oldest { shown } else { shown.into_iter().rev().collect() };
    // 웹 실측(2026-11-30): Comments 탭은 최신 3개만 보이고 오래된 쪽에 "N more comments" 링크(누르면 전부)
    let hidden = if !app.activity_all && !app.comments_expanded.contains(&d.row.gid) && shown.len() > 3 { shown.len() - 3 } else { 0 };
    let more_link: Option<Element<Message>> = (hidden > 0).then(|| {
        button(t(
            if ko {
                format!("댓글 {hidden}개 더 보기")
            } else if hidden == 1 {
                "1 more comment".to_string()
            } else {
                format!("{hidden} more comments")
            },
            ty::BODY,
            pal.primary_text,
            theme::regular(),
        ))
        .on_press(Message::ExpandComments(d.row.gid.clone()))
        .padding(Padding { left: 28.0, ..Padding::ZERO })
        .style(row_style(Color::TRANSPARENT, None))
        .into()
    });
    if hidden > 0 {
        if app.activity_oldest {
            shown.drain(..hidden);
        } else {
            shown.truncate(3);
        }
    }
    // 웹 실측: "created this task" 줄은 Comments 탭에서도 맨 오래된 자리에 보인다
    let mut created = d.row.created_by.as_ref().map(|c| system_line(app, &c.name, if ko { "님이 이 작업을 생성했습니다" } else { "created this task" }, &d.row.created_at));
    let mut more_link = more_link;
    if app.activity_oldest {
        if let Some(c) = created.take() {
            activity = activity.push(c);
        }
        if let Some(m) = more_link.take() {
            activity = activity.push(m);
        }
    }
    // 웹: 고정한 댓글은 맨 위에 노란 사본으로도 보인다
    for st in d.stories.iter().filter(|st| st.kind == "comment" && st.is_pinned) {
        activity = activity.push(comment(app, d, st, true, false));
    }
    for st in shown {
        let who = st.created_by.as_ref();
        let name = who.map(|u| u.name.as_str()).unwrap_or("");
        if st.kind == "comment" {
            let parent_view = comment(app, d, st, false, false);
            let replies = st.comment_gid.as_deref().and_then(|cg| replies_by_parent.get(cg));
            let reply_draft = app.story_reply.as_ref().filter(|r| r.task == d.row.gid && r.parent_story_gid == st.gid);
            if replies.is_some() || reply_draft.is_some() {
                let thread_key = st.comment_gid.clone().unwrap_or_else(|| st.gid.clone());
                let expanded = reply_draft.is_some() || app.expanded_threads.contains(&thread_key);
                if let Some(list) = replies && !list.is_empty() && !expanded {
                    let last = list.last().unwrap();
                    let last_av: Element<Message> = match &last.created_by {
                        Some(u) => app.avatar(&u.gid, &u.name, u.photo.as_deref(), 20.0),
                        None => app.empty_avatar(20.0),
                    };
                    let cnt_lbl = if ko {
                        format!("답글 {}개", list.len())
                    } else if list.len() == 1 {
                        "1 reply".into()
                    } else {
                        format!("{} replies", list.len())
                    };
                    let rel = dates::relative_time(&last.created_at, app.lang);
                    let summary = if rel.is_empty() { cnt_lbl } else { format!("{cnt_lbl} · {rel}") };
                    let toggle = container(
                        button(
                            row![last_av, t(summary, ty::SMALL, pal.text_weak, theme::medium())]
                                .spacing(8)
                                .align_y(Alignment::Center),
                        )
                        .on_press(Message::ToggleThread(thread_key))
                        .padding([4, 8])
                        .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
                    )
                    .padding(Padding { left: 32.0, top: 4.0, ..Padding::ZERO });
                    activity = activity.push(column![parent_view, toggle].spacing(0));
                } else {
                    let mut thread_col = column![].spacing(12).width(Length::Fill);
                    if let Some(list) = replies {
                        for rep in list {
                            thread_col = thread_col.push(comment(app, d, rep, false, true));
                        }
                    }
                    if let Some(r) = reply_draft {
                        thread_col = thread_col.push(reply_editor(app, r));
                    } else if st.comment_gid.as_deref().is_some_and(|s| !s.is_empty()) {
                        let trigger = button(
                            row![
                                Icon::Comment.view(13.0, pal.text_weak),
                                t(if ko { "답글 달기..." } else { "Reply..." }, ty::SMALL, pal.text_weak, theme::regular()),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::StoryReplyStart(d.row.gid.clone(), st.gid.clone()))
                        .padding([4, 8])
                        .style(widgets::ghost_style(pal, 6.0, pal.text_weak));
                        thread_col = thread_col.push(trigger);
                    }
                    let thread = container(
                        row![
                            container(space())
                                .width(Length::Fixed(2.0))
                                .height(Length::Fill)
                                .style(move |_| container::Style { background: Some(Background::Color(pal.border)), ..Default::default() }),
                            thread_col,
                        ]
                        .spacing(14)
                        .height(Length::Shrink),
                    )
                    .padding(Padding { left: 15.0, top: 8.0, ..Padding::ZERO })
                    .width(Length::Fill);
                    activity = activity.push(column![parent_view, thread].spacing(0));
                }
            } else {
                activity = activity.push(parent_view);
            }
        } else {
            activity = activity.push(system_line(app, name, &st.text, &st.created_at));
        }
    }

    if let Some(m) = more_link {
        activity = activity.push(m);
    }
    if let Some(c) = created {
        activity = activity.push(c);
    }
    let mut content = column![];
    if let Some(p) = parent {
        content = content.push(p);
    }
    if d.row.resource_subtype == "milestone" {
        content = content.push(
            row![Icon::Milestone.view(14.0, pal.success_icon), t(if ko { "마일스톤" } else { "Milestone" }, ty::SMALL, pal.text_weak, theme::regular())]
                .spacing(6)
                .align_y(Alignment::Center),
        );
    }
    let body_col = column![
        title,
        fields.spacing(0),
        column![t(s.description, (14.0, 20.0), pal.text, theme::medium()), notes].spacing(8),
        subtasks,
        attachments_section(app, d),
    ]
    .spacing(20);
    let content = content.push(body_col.push(widgets::divider(pal.border)).push(activity))
        .spacing(4)
        .padding(Padding { top: 16.0, left: 24.0, right: 24.0, bottom: 32.0 });

    scrollable(content).id(PANE_SCROLL_ID).width(Length::Fill).height(Length::Fill).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)).into()
}

/// 댓글 한 개(웹 실측): 이름 · 시간 (edited), 본문(인라인 이미지·표·알약 포함), 반응 알약.
fn comment<'a>(app: &'a App, d: &'a TaskDetail, st: &'a crate::ipc::Story, pinned_copy: bool, is_reply: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let task = d.row.gid.clone();
    let sg = st.gid.clone();
    let key = if pinned_copy { format!("pin:{sg}") } else { sg.clone() };
    let web = Message::OpenUrl(st.permalink_url.clone());
    let can_reply = is_reply || st.comment_gid.as_deref().is_some_and(|s| !s.is_empty());
    let reply_msg = if can_reply { Message::StoryReplyStart(task.clone(), sg.clone()) } else { web.clone() };
    let editing = app.story_edit.as_ref().is_some_and(|e| e.gid == st.gid && e.pinned_copy == pinned_copy);
    let menu_open = app.story_menu.as_deref() == Some(key.as_str());
    let show_tools = !editing && (menu_open || app.story_hover.as_deref() == Some(key.as_str()));
    let who = st.created_by.as_ref();
    let name = who.map(|u| u.name.as_str()).unwrap_or("");

    let mut when = format!("· {}", dates::relative_time(&st.created_at, app.lang));
    if st.is_edited {
        when.push_str(if ko { " (수정됨)" } else { " (edited)" });
    }
    let abs_ts = dates::absolute_time(&st.created_at, app.lang);
    let when_el: Element<Message> = if abs_ts.is_empty() {
        t(when, ty::SMALL, pal.text_weak, theme::regular()).into()
    } else {
        widgets::tip_top(pal, t(when, ty::SMALL, pal.text_weak, theme::regular()), abs_ts)
    };
    let mut head = row![t(name, ty::BODY, pal.text, theme::semibold()), when_el].spacing(6).align_y(Alignment::Center).height(Length::Fixed(32.0));
    if show_tools {
        let icon_tool = |content: Element<'a, Message>, msg: Message, label: &'a str, delay_ms: u64| -> Element<'a, Message> {
            let btn = button(container(content).center(Length::Fill)).on_press(msg).width(Length::Fixed(28.0)).height(Length::Fixed(24.0)).padding(0).style(widgets::ghost_style(pal, 6.0, pal.icon));
            widgets::tip_top_delay(pal, btn, label, delay_ms)
        };
        let text_tool = |content: Element<'a, Message>, msg: Message, label: &'a str| -> Element<'a, Message> {
            let btn = button(container(content).center_y(Length::Fill)).on_press(msg).height(Length::Fixed(24.0)).padding([0, 8]).style(widgets::ghost_style(pal, 6.0, pal.icon));
            widgets::tip_top(pal, btn, label)
        };
        let emoji = |e: &'a str| -> Element<'a, Message> { t(e, (14.0, 18.0), pal.text, theme::regular()).into() };
        let sep = || widgets::vline(pal.border, 16.0);
        let more_btn: Element<'a, Message> = {
            let btn = button(container(Icon::More.view(16.0, pal.icon)).center(Length::Fill))
                .on_press(Message::StoryMenu(if menu_open { None } else { Some(key.clone()) }))
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(widgets::ghost_style(pal, 6.0, pal.icon));
            if menu_open { btn.into() } else { widgets::tip_top(pal, btn, if ko { "더 많은 옵션" } else { "More options" }) }
        };
        let more = crate::popover::popover(more_btn, menu_open.then(|| story_menu(app, &task, st)), Message::StoryMenu(None));
        let like_tip = if st.liked {
            if ko { ":+1: 반응 제거" } else { "Remove :+1: reaction" }
        } else if ko {
            ":+1: 반응"
        } else {
            "React with :+1:"
        };
        let bar = row![
            icon_tool(emoji("👍"), Message::StoryLike(task.clone(), sg.clone()), like_tip, 300),
            icon_tool(emoji("👀"), web.clone(), if ko { ":eyes: 반응" } else { "React with :eyes:" }, 300),
            icon_tool(emoji("🙌"), web.clone(), if ko { ":raised_hands: 반응" } else { "React with :raised_hands:" }, 300),
            icon_tool(Icon::EmojiAdd.view(16.0, pal.icon).into(), web.clone(), if ko { "반응 추가" } else { "Add reaction" }, 500),
            sep(),
            text_tool(
                row![Icon::Comment.view(14.0, pal.icon), t(if ko { "답글" } else { "Reply" }, ty::SMALL, pal.text_weak, theme::medium())].spacing(4).align_y(Alignment::Center).into(),
                reply_msg,
                if ko { "스레드에 답글 달기" } else { "Reply in thread" },
            ),
            sep(),
            more,
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        head = head.push(space::horizontal()).push(container(bar).padding([3, 4]).style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border_hover },
            shadow: Shadow { color: Color { a: 0.08, ..Color::BLACK }, offset: iced::Vector::new(0.0, 1.0), blur_radius: 4.0 },
            ..Default::default()
        }));
    }

    let body: Element<'a, Message> = match app.story_edit.as_ref().filter(|_| editing) {
        Some(e) => {
            let edit_mention = selected_mention(app, crate::MentionTarget::StoryEdit);
    let edit_waiting = mention_waiting(app, crate::MentionTarget::StoryEdit);
            let base = text_editor(&e.content)
                .id(STORY_EDIT_ID)
                .on_action(Message::StoryEditAction)
                .key_binding(move |kp| {
                    if !matches!(kp.status, text_editor::Status::Focused { .. }) {
                        return None;
                    }
                    if kp.modifiers.control() && matches!(kp.key.as_ref(), iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)) {
                        return Some(text_editor::Binding::Custom(Message::StoryEditSave));
                    }
                    if let Some(b) = mention_key_binding(&kp, edit_mention.clone(), edit_waiting) {
                        return Some(b);
                    }
                    if let Some(f) = fmt_shortcut(&kp) {
                        return Some(text_editor::Binding::Custom(Message::StoryEditFormat(f)));
                    }
                    if let Some(b) = paste_binding(&kp, crate::MentionTarget::StoryEdit) {
                        return Some(b);
                    }
                    text_editor::Binding::from_key_press(kp)
                })
                .size(14)
                .font(theme::regular())
                .padding([8, 12])
                .height(Length::Shrink)
                .min_height(36)
                .style(move |_, _| text_editor::Style { background: Background::Color(pal.card_bg), border: Border { radius: 6.0.into(), width: 1.0, color: pal.primary_bg }, placeholder: pal.text_weak, value: pal.text, selection: pal.selected_bg });
            let editor: Element<'a, Message> = match e.preview.as_deref() {
                Some(blocks) => preview_box(app, blocks, e.content.text(), true),
                None => {
                    let ed: Element<'a, Message> = if e.plain_only {
                        base.into()
                    } else {
                        base.highlight_with::<crate::livefmt::Live>(crate::livefmt::Settings::new(&pal, e.mentions.iter().map(|m| m.0.clone()).collect(), &e.content), crate::livefmt::to_format).into()
                    };
                    crate::popover::popover(ed, mention_popup(app, crate::MentionTarget::StoryEdit), Message::CloseMention).keep_open_on_anchor().into()
                }
            };
            let in_preview = e.preview.is_some();
            let toggle = preview_toggle_btn(pal, ko, in_preview, crate::MentionTarget::StoryEdit);
            let cancel = button(t(if ko { "취소" } else { "Cancel" }, ty::SMALL, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::None)).on_press(Message::StoryEditCancel).padding([4, 10]).style(widgets::ghost_style(pal, 6.0, pal.text));
            let save = button(t(if ko { "변경 사항 저장" } else { "Save changes" }, ty::SMALL, Color::WHITE, theme::medium()).wrapping(iced::widget::text::Wrapping::None)).on_press(Message::StoryEditSave).padding([4, 10]).style(move |_, st| button::Style {
                background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.primary_bg_hover } else { pal.primary_bg })),
                text_color: Color::WHITE,
                border: Border { radius: 6.0.into(), ..Border::default() },
                ..Default::default()
            });
            let imgs = composer_images_strip(app, &e.images, crate::MentionTarget::StoryEdit, false);
            if in_preview {
                column![editor, row![toggle, space::horizontal(), cancel, save].spacing(8).align_y(Alignment::Center)].spacing(6).into()
            } else if crate::shell::pane_w(app) < 520.0 {
                column![editor, imgs, mini_fmt_bar(app, Message::StoryEditFormat), row![toggle, space::horizontal(), cancel, save].spacing(8).align_y(Alignment::Center)].spacing(6).into()
            } else {
                column![editor, imgs, row![mini_fmt_bar(app, Message::StoryEditFormat), space::horizontal(), toggle, cancel, save].spacing(8).align_y(Alignment::Center)].spacing(6).into()
            }
        }
        None => match app.rich.get(&format!("story:{}", st.gid)) {
            Some(blocks) => crate::html::view_with_images(app, blocks, Some(&d.inline_images)),
            None => t(st.text.as_str(), ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).into(),
        },
    };

    // 반응 알약: 👍 는 좋아요 수(누르면 토글), 다른 이모지는 보기만(누르면 웹), 호버 시 지연 조회로 반응 사용자 툴팁 표시
    let mut col = column![head, body].spacing(2);
    let others: Vec<&crate::ipc::Reaction> = st.reaction_summary.iter().filter(|r| r.emoji_base != "👍" && r.count > 0).collect();
    if st.num_likes > 0 || !others.is_empty() {
        let me_gid = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
        let format_rx = |emoji: &str, users: Option<&Vec<crate::ipc::UserRef>>, mine: bool, count: u32| -> String {
            if let Some(list) = users
                && let Some(body) = widgets::format_user_list(list, me_gid, ko)
            {
                return format!("{emoji} {body}");
            }
            if mine && count == 1 {
                format!("{emoji} {}", if ko { "나" } else { "You" })
            } else {
                format!("{emoji} {count}")
            }
        };
        let chip = |emoji: String, count: u32, mine: bool, msg: Message| -> Element<'a, Message> {
            let tip_lbl = format_rx(&emoji, app.reaction_users.get(&(sg.clone(), emoji.clone())), mine, count);
            let btn = button(row![t(emoji.clone(), (14.0, 18.0), pal.text, theme::regular()), t(count.to_string(), ty::SMALL, if mine { pal.primary_text } else { pal.text_weak }, theme::regular())].spacing(4).align_y(Alignment::Center))
                .on_press(msg)
                .padding([2, 8])
                .style(move |_, s| button::Style {
                    background: Some(Background::Color(if mine { pal.selected_bg } else if matches!(s, button::Status::Hovered) { pal.bg_hover } else { Color::TRANSPARENT })),
                    text_color: pal.text,
                    border: Border { radius: 6.0.into(), width: 1.0, color: if mine { pal.primary_bg } else { pal.border } },
                    ..Default::default()
                });
            let area = iced::widget::mouse_area(btn).on_enter(Message::ReactionHover(sg.clone(), emoji));
            widgets::tip_top(pal, area, tip_lbl)
        };
        let mut chips = row![].spacing(6).align_y(Alignment::Center);
        if st.num_likes > 0 {
            chips = chips.push(chip("👍".into(), st.num_likes, st.liked, Message::StoryLike(task.clone(), sg.clone())));
        }
        for r in others {
            chips = chips.push(chip(r.emoji_base.clone(), r.count, r.reacted, web.clone()));
        }
        chips = chips.push(widgets::tip_top_delay(
            pal,
            button(Icon::EmojiAdd.view_hover(16.0, pal.icon, pal.icon_hover)).on_press(web.clone()).padding(4).style(widgets::ghost_style(pal, 6.0, pal.icon)),
            if ko { "반응 추가" } else { "Add reaction" },
            500,
        ));
        col = col.push(container(chips).padding(Padding { top: 6.0, ..Padding::ZERO }));
    }

    let av_sz = if is_reply { 24.0 } else { 32.0 };
    let inner = row![
        match who {
            Some(u) => app.avatar(&u.gid, &u.name, u.photo.as_deref(), av_sz),
            None => app.empty_avatar(av_sz),
        },
        col.width(Length::Fill),
    ]
    .spacing(if is_reply { 10 } else { 12 });
    let highlighted = !pinned_copy
        && app
            .highlighted_comment
            .as_deref()
            .is_some_and(|h| h == st.gid || st.comment_gid.as_deref() == Some(h));
    // 고정: 왼쪽 노란 막대(원래 자리도), 맨 위 사본은 노란 배경까지; 딥링크 대상 댓글은 선택 강조
    let framed: Element<'a, Message> = if st.is_pinned {
        row![
            container(space()).width(Length::Fixed(3.0)).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(pal.pinned_bar)), ..Default::default() }),
            container(inner).padding([8, 12]).width(Length::Fill),
        ]
        .height(Length::Shrink)
        .into()
    } else if highlighted {
        container(inner).padding([8, 12]).width(Length::Fill).into()
    } else {
        inner.into()
    };
    let framed = container(framed).width(Length::Fill).style(move |_| container::Style {
        background: if pinned_copy && st.is_pinned {
            Some(Background::Color(pal.pinned_bg))
        } else if highlighted {
            Some(Background::Color(pal.selected_bg))
        } else {
            None
        },
        border: if highlighted {
            Border { radius: 8.0.into(), width: 1.0, color: pal.primary_bg }
        } else {
            Border::default()
        },
        ..Default::default()
    });
    iced::widget::mouse_area(framed).on_enter(Message::StoryHover(key.clone(), true)).on_exit(Message::StoryHover(key, false)).into()
}

/// 인라인 대댓글 입력기: 표시 문법 라이브 서식·@멘션·미니 서식 바, Ctrl+Enter 전송, Esc 취소
fn reply_editor<'a>(app: &'a App, r: &'a crate::StoryReply) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let can_send = !r.content.text().trim().is_empty() || !r.images.is_empty();
    let reply_mention = selected_mention(app, crate::MentionTarget::StoryReply);
    let reply_waiting = mention_waiting(app, crate::MentionTarget::StoryReply);
    let editor: Element<'a, Message> = text_editor(&r.content)
        .id(STORY_REPLY_ID)
        .placeholder(if ko { "답글을 입력하세요..." } else { "Write a reply..." })
        .on_action(Message::StoryReplyAction)
        .key_binding(move |kp| {
            if !matches!(kp.status, text_editor::Status::Focused { .. }) {
                return None;
            }
            if kp.modifiers.control() && matches!(kp.key.as_ref(), iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)) {
                return Some(text_editor::Binding::Custom(Message::StoryReplySubmit));
            }
            if let Some(b) = mention_key_binding(&kp, reply_mention.clone(), reply_waiting) {
                return Some(b);
            }
            if let Some(f) = fmt_shortcut(&kp) {
                return Some(text_editor::Binding::Custom(Message::StoryReplyFormat(f)));
            }
            if let Some(b) = paste_binding(&kp, crate::MentionTarget::StoryReply) {
                return Some(b);
            }
            text_editor::Binding::from_key_press(kp)
        })
        .highlight_with::<crate::livefmt::Live>(crate::livefmt::Settings::new(&pal, r.mentions.iter().map(|m| m.0.clone()).collect(), &r.content), crate::livefmt::to_format)
        .size(14)
        .font(theme::regular())
        .padding([8, 12])
        .height(Length::Shrink)
        .min_height(36)
        .style(move |_, _| text_editor::Style {
            background: Background::Color(pal.card_bg),
            border: Border { radius: 6.0.into(), width: 1.0, color: pal.primary_bg },
            placeholder: pal.text_weak,
            value: pal.text,
            selection: pal.selected_bg,
        })
        .into();
    let in_preview = r.preview.is_some();
    let editor: Element<'a, Message> = match r.preview.as_deref() {
        Some(blocks) => preview_box(app, blocks, r.content.text(), true),
        None => crate::popover::popover(editor, mention_popup(app, crate::MentionTarget::StoryReply), Message::CloseMention).keep_open_on_anchor().into(),
    };
    let toggle: Element<'a, Message> = if can_send || in_preview {
        preview_toggle_btn(pal, ko, in_preview, crate::MentionTarget::StoryReply)
    } else {
        space().width(0).into()
    };
    let cancel = button(t(if ko { "취소" } else { "Cancel" }, ty::SMALL, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::None))
        .on_press(Message::StoryReplyCancel)
        .padding([4, 10])
        .style(widgets::ghost_style(pal, 6.0, pal.text));
    let send = button(t(if ko { "답글 등록" } else { "Send reply" }, ty::SMALL, if can_send { Color::WHITE } else { pal.text_weak }, theme::medium()).wrapping(iced::widget::text::Wrapping::None))
        .on_press_maybe(can_send.then_some(Message::StoryReplySubmit))
        .padding([4, 10])
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if !can_send {
                pal.bg_medium
            } else if matches!(st, button::Status::Hovered) {
                pal.primary_bg_hover
            } else {
                pal.primary_bg
            })),
            text_color: if can_send { Color::WHITE } else { pal.text_weak },
            border: Border { radius: 6.0.into(), ..Border::default() },
            ..Default::default()
        });
    let imgs = composer_images_strip(app, &r.images, crate::MentionTarget::StoryReply, false);
    let box_col: Element<'a, Message> = if in_preview {
        column![editor, row![toggle, space::horizontal(), cancel, send].spacing(8).align_y(Alignment::Center)].spacing(6).into()
    } else if crate::shell::pane_w(app) < 520.0 {
        column![editor, imgs, mini_fmt_bar(app, Message::StoryReplyFormat), row![toggle, space::horizontal(), cancel, send].spacing(8).align_y(Alignment::Center)].spacing(6).into()
    } else {
        column![editor, imgs, row![mini_fmt_bar(app, Message::StoryReplyFormat), space::horizontal(), toggle, cancel, send].spacing(8).align_y(Alignment::Center)].spacing(6).into()
    };
    let me_av = match app.me.as_ref() {
        Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 24.0),
        None => app.empty_avatar(24.0),
    };
    row![me_av, container(box_col).width(Length::Fill)].spacing(10).width(Length::Fill).into()
}

/// 댓글 ⋯ 메뉴(웹 실측 순서). 수정·삭제는 내 댓글(is_editable)만.
fn story_menu<'a>(app: &'a App, task: &str, st: &'a crate::ipc::Story) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let item = |label: &'static str, msg: Message, danger: bool| -> Element<'a, Message> {
        let fg = if danger { pal.danger_text } else { pal.text };
        button(container(t(label, ty::BODY, fg, theme::regular())).center_y(Length::Fill)).on_press(msg).width(Length::Fill).height(Length::Fixed(32.0)).padding([0, 10]).style(widgets::ghost_style(pal, 6.0, fg)).into()
    };
    let (task, sg) = (task.to_string(), st.gid.clone());
    let mut col = column![item(
        match (st.is_pinned, ko) {
            (false, false) => "Pin to top",
            (false, true) => "맨 위에 고정",
            (true, false) => "Unpin from top",
            (true, true) => "고정 해제",
        },
        Message::StoryPin(task.clone(), sg.clone(), !st.is_pinned),
        false
    )];
    if st.is_editable {
        col = col.push(item(if ko { "댓글 수정" } else { "Edit comment" }, Message::StoryEditStart(task.clone(), sg.clone()), false));
    }
    let stop_notif = if app.me.as_ref().is_some_and(|m| !m.gid.is_empty()) {
        Message::StopNotifications(task.clone())
    } else {
        Message::OpenUrl(st.permalink_url.clone())
    };
    col = col
        .push(item(if ko { "댓글 링크 복사" } else { "Copy comment link" }, Message::StoryCopyLink(st.permalink_url.clone()), false))
        .push(item(if ko { "알림 끄기" } else { "Stop notifications" }, stop_notif, false));
    if st.is_editable {
        col = col.push(item(if ko { "댓글 삭제" } else { "Delete comment" }, Message::StoryDelete(task, sg), true));
    }
    container(col.padding(4)).width(Length::Fixed(200.0)).style(widgets::menu_style(pal)).into()
}

fn system_line<'a>(app: &'a App, who: &str, what: &str, at: &str) -> Element<'a, Message> {
    let pal = app.pal;
    let what_owned;
    let what = if app.lang == crate::i18n::Lang::Ko {
        let rest = if !who.is_empty() { what.strip_prefix(who).unwrap_or(what).trim() } else { what };
        let k = crate::i18n::activity(app.lang, rest);
        what_owned = if k != rest { format!("{who}님이 {k}") } else { what.to_string() };
        what_owned.as_str()
    } else {
        what
    };
    let line = if who.is_empty() || what.starts_with(who) {
        what.to_string()
    } else {
        let sep = if app.lang == crate::i18n::Lang::Ko && what.starts_with('님') { "" } else { " " };
        format!("{who}{sep}{what}")
    };
    row![
        t(line, ty::SMALL, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
        t(format!(" · {}", dates::relative_time(at, app.lang)), ty::SMALL, pal.text_weak, theme::regular()),
    ]
    .padding(Padding { left: 44.0, ..Padding::ZERO })
    .into()
}

fn emoji_popup(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let emojis = ["👍", "❤️", "🎉", "🚀", "🙌", "👀", "✅", "🔥", "💡", "🙏", "😊", "🤔", "👏", "💯", "📌", "⚡"];
    let mut grid = column![].spacing(4).padding(8);
    for chunk in emojis.chunks(8) {
        let mut r = row![].spacing(4);
        for e in chunk {
            r = r.push(
                button(container(t(*e, (16.0, 20.0), pal.text, theme::regular())).center(Length::Fill))
                    .on_press(Message::InsertTextInComment((*e).to_string()))
                    .width(Length::Fixed(30.0))
                    .height(Length::Fixed(30.0))
                    .padding(0)
                    .style(widgets::ghost_style(pal, 6.0, pal.text)),
            );
        }
        grid = grid.push(r);
    }
    container(grid).style(widgets::menu_style(pal)).into()
}

fn appreciate_popup(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let items: [(&str, &str); 5] = if ko {
        [
            ("🙌 감사해요!", "🙌 감사합니다!"),
            ("🎉 축하해요!", "🎉 축하합니다!"),
            ("🚀 멋져요!", "🚀 훌륭합니다!"),
            ("🌟 최고예요!", "🌟 정말 잘하셨어요!"),
            ("💡 좋은 아이디어!", "💡 멋진 아이디어입니다!"),
        ]
    } else {
        [
            ("🙌 Thank you!", "🙌 Thank you!"),
            ("🎉 Celebrate!", "🎉 Way to go!"),
            ("🚀 Great work!", "🚀 Awesome job!"),
            ("🌟 Superstar!", "🌟 You're a star!"),
            ("💡 Great idea!", "💡 Brilliant idea!"),
        ]
    };
    let mut col = column![].padding(4).spacing(2);
    for (lbl, txt) in items {
        col = col.push(
            button(t(lbl, ty::BODY, pal.text, theme::regular()))
                .on_press(Message::InsertTextInComment(txt.to_string()))
                .width(Length::Fill)
                .padding([6, 10])
                .style(widgets::ghost_style(pal, 6.0, pal.text)),
        );
    }
    container(col).width(Length::Fixed(200.0)).style(widgets::menu_style(pal)).into()
}

/// 웹: 패널 아래 고정, r6 상자(자리표시 14px) + 아래 도구 줄(+, 이모지, @, 감사) + 전송 버튼
fn composer<'a>(app: &'a App) -> Element<'a, Message> {
    let pal = app.pal;
    let draft = app.draft.as_ref();
    // 프레임당 text() 1회만 호출해 중복 문자열 할당을 방지한다
    let comment_text = draft.map(|d| d.comment.text()).unwrap_or_default();
    let has_images = draft.is_some_and(|d| !d.comment_images.is_empty());
    let active = !comment_text.trim().is_empty() || has_images;
    let can_send = active;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let placeholder = if ko { "댓글을 추가하거나 팀원을 @멘션하세요" } else { "Add a comment or @mention a teammate" };
    let comment_mention = selected_mention(app, crate::MentionTarget::Comment);
    let comment_waiting = mention_waiting(app, crate::MentionTarget::Comment);
    // 웹: Enter 는 줄바꿈, Ctrl+Enter 가 전송
    let input: Element<Message> = match draft {
        Some(d) => text_editor(&d.comment)
            .id(COMMENT_ID)
            .highlight_with::<crate::livefmt::Live>(crate::livefmt::Settings::new(&pal, d.mentions.iter().map(|m| m.0.clone()).collect(), &d.comment), crate::livefmt::to_format)
            .placeholder(placeholder)
            .on_action(Message::CommentAction)
            .key_binding(move |kp| {
                if !matches!(kp.status, text_editor::Status::Focused { .. }) {
                    return None;
                }
                if kp.modifiers.control() && matches!(kp.key.as_ref(), iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)) {
                    return Some(text_editor::Binding::Custom(Message::CommentSubmit));
                }
                if let Some(b) = mention_key_binding(&kp, comment_mention.clone(), comment_waiting) {
                    return Some(b);
                }
                if let Some(f) = fmt_shortcut(&kp) {
                    return Some(text_editor::Binding::Custom(Message::CommentFormat(f)));
                }
                if let Some(b) = paste_binding(&kp, crate::MentionTarget::Comment) {
                    return Some(b);
                }
                text_editor::Binding::from_key_press(kp)
            })
            .size(14)
            .font(theme::regular())
            .padding([8, 16])
            .height(Length::Shrink)
            .min_height(36)
            .style(move |_, _| text_editor::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                placeholder: pal.text_weak,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None => container(t(placeholder, (14.0, 22.0), pal.text_weak, theme::regular())).padding([8, 16]).into(),
    };
    let send = widgets::tip_top(
        pal,
        button(container(Icon::ArrowUp.view(14.0, if can_send { Color::WHITE } else { pal.icon })).center(Length::Fill))
            .on_press_maybe(can_send.then_some(Message::CommentSubmit))
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(move |_, _| button::Style {
                background: Some(Background::Color(if can_send { pal.primary_bg } else { Color::TRANSPARENT })),
                text_color: pal.icon,
                border: Border { radius: 14.0.into(), width: if can_send { 0.0 } else { 1.0 }, color: pal.border_strong },
                shadow: Shadow::default(),
                snap: true,
            }),
        if ko { "댓글" } else { "Comment" },
    );
    let notify: Element<Message> = match (active, app.details.get(draft.map(|d| d.gid.as_str()).unwrap_or(""))) {
        (true, Some(d)) => {
            let me = app.me.as_ref().map(|m| m.gid.as_str());
            let n = d.row.followers.iter().filter(|f| Some(f.gid.as_str()) != me).count();
            let label = if ko { format!("{n}명에게 알림이 갑니다") } else if n == 1 { "1 person will be notified".to_string() } else { format!("{n} people will be notified") };
            t(label, ty::SMALL, pal.text_weak, theme::regular()).into()
        }
        _ => space().width(0).into(),
    };
    let toggle_icon = |icon: Icon, open: bool, msg: Message, tip: &'static str| -> Element<'a, Message> {
        let fg = if open { pal.primary_text } else { pal.icon };
        widgets::tip_top_delay(
            pal,
            button(container(icon.view(16.0, fg)).center(Length::Fill))
                .on_press(msg)
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(move |_, st| button::Style {
                    background: if open {
                        Some(Background::Color(pal.selected_bg))
                    } else if matches!(st, button::Status::Hovered) {
                        Some(Background::Color(pal.nav_hover))
                    } else if matches!(st, button::Status::Pressed) {
                        Some(Background::Color(pal.nav_active))
                    } else {
                        None
                    },
                    text_color: fg,
                    border: Border { radius: 6.0.into(), ..Border::default() },
                    shadow: Shadow::default(),
                    snap: true,
                }),
            tip,
            500,
        )
    };
    let emoji_btn = crate::popover::popover(
        toggle_icon(Icon::Emoji, app.composer_popup == Some(0), Message::ComposerPopup(if app.composer_popup == Some(0) { None } else { Some(0) }), if ko { "이모지" } else { "Emoji" }),
        (app.composer_popup == Some(0)).then(|| emoji_popup(app)),
        Message::ComposerPopup(None),
    );
    let app_btn = crate::popover::popover(
        toggle_icon(Icon::Appreciate, app.composer_popup == Some(1), Message::ComposerPopup(if app.composer_popup == Some(1) { None } else { Some(1) }), if ko { "감사 표현" } else { "Appreciations" }),
        (app.composer_popup == Some(1)).then(|| appreciate_popup(app)),
        Message::ComposerPopup(None),
    );
    let tools = row![
        widgets::tip_top_delay(pal, icon_button(pal, Icon::Plus, 16.0, 24.0, Message::AttachFiles), if ko { "콘텐츠 추가" } else { "Add content" }, 500),
        emoji_btn,
        widgets::tip_top_delay(pal, icon_button(pal, Icon::At, 16.0, 24.0, Message::InsertAt), if ko { "멘션" } else { "At-mention" }, 500),
        app_btn,
        space::horizontal(),
        notify,
        send,
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .padding(Padding { left: 16.0, right: 12.0, bottom: 10.0, top: 4.0 });
    // 웹: 입력 중이면 위에 서식 도구 줄이 펼쳐진다
    let ib = |icon: Icon, f: crate::Fmt| -> Element<'a, Message> { widgets::icon_button(pal, icon, 16.0, 28.0, Message::CommentFormat(f)) };
    let in_preview = draft.and_then(|d| d.comment_preview.as_ref()).is_some();
    let toolbar: Element<Message> = if active {
        let toggle_btn = preview_toggle_btn(pal, ko, in_preview, crate::MentionTarget::Comment);
        if in_preview {
            row![
                t(if ko { "미리보기" } else { "Preview" }, ty::SMALL, pal.text_weak, theme::medium()),
                space::horizontal(),
                toggle_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .padding(Padding { left: 16.0, right: 12.0, top: 8.0, bottom: 0.0 })
            .into()
        } else {
            let cur = draft.map(|d| crate::line_style(&comment_text, d.comment.cursor().position.line)).unwrap_or(crate::Fmt::Normal);
            let (cur_icon, cur_label) = style_label(cur, ko);
            let style_btn = button(
                row![cur_icon.view(16.0, pal.icon), t(cur_label, ty::SMALL, pal.text_weak, theme::regular()), Icon::ChevronDown.view(12.0, pal.icon)]
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::FmtMenu(if app.fmt_menu == Some(0) { None } else { Some(0) }))
            .padding([4, 8])
            .height(Length::Fixed(28.0))
            .style(widgets::ghost_style(pal, 4.0, pal.icon));
            let style_menu = (app.fmt_menu == Some(0)).then(|| fmt_style_menu(app, cur));
            let more_btn = widgets::icon_button(pal, Icon::More, 16.0, 28.0, Message::FmtMenu(if app.fmt_menu == Some(1) { None } else { Some(1) }));
            let more_menu = (app.fmt_menu == Some(1)).then(|| -> Element<'a, Message> {
                container(widgets::icon_button(pal, Icon::Copy, 14.0, 28.0, Message::CopyCommentMarkdown))
                    .padding(6)
                    .style(widgets::menu_style(pal))
                    .into()
            });
            row![
                crate::popover::popover(style_btn, style_menu, Message::FmtMenu(None)),
                space().width(4),
                widgets::vline(pal.border_strong, 20.0),
                space().width(4),
                ib(Icon::Bold, crate::Fmt::Bold),
                ib(Icon::Italic, crate::Fmt::Italic),
                ib(Icon::Strike, crate::Fmt::Strike),
                ib(Icon::Underline, crate::Fmt::Underline),
                ib(Icon::Link, crate::Fmt::Link),
                ib(Icon::Highlight, crate::Fmt::Highlight),
                ib(Icon::Code, crate::Fmt::Code),
                ib(Icon::Quote, crate::Fmt::Quote),
                crate::popover::popover(more_btn, more_menu, Message::FmtMenu(None)),
                space::horizontal(),
                toggle_btn,
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .padding(Padding { left: 12.0, right: 12.0, top: 8.0, bottom: 0.0 })
            .into()
        }
    } else {
        // space().height(0) 은 Size::is_void() 로 column! 에서 빠져 active 전환마다 input 인덱스가 0↔1 로 밀리며 포커스가 풀린다
        row![].into()
    };
    let input: Element<Message> = match draft.and_then(|d| d.comment_preview.as_deref()) {
        Some(blocks) => preview_box(app, blocks, comment_text.clone(), false),
        None => crate::popover::popover(input, mention_popup(app, crate::MentionTarget::Comment), Message::CloseMention).keep_open_on_anchor().into(),
    };
    let images_strip: Element<Message> = match draft {
        Some(d) if !in_preview => composer_images_strip(app, &d.comment_images, crate::MentionTarget::Comment, true),
        _ => row![].into(),
    };
    let focused_or_active = active || app.comment_focused;
    let boxed = container(column![toolbar, input, images_strip, space().height(if active { 8 } else { 4 }), tools])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border {
                radius: 6.0.into(),
                width: if active { 2.0 } else if app.comment_focused { 1.5 } else { 1.0 },
                color: if focused_or_active { pal.primary_bg } else { pal.border_strong },
            },
            ..Default::default()
        });
    container(boxed).padding(Padding { top: 12.0, bottom: 16.0, left: 24.0, right: 24.0 }).width(Length::Fill).into()
}

/// 댓글·답글·수정 전송 전 서식 미리보기/편집 전환 버튼
fn preview_toggle_btn<'a>(pal: theme::Palette, ko: bool, active: bool, target: crate::MentionTarget) -> Element<'a, Message> {
    let label = match (active, ko) {
        (true, true) => "편집",
        (true, false) => "Edit",
        (false, true) => "미리보기",
        (false, false) => "Preview",
    };
    let fg = if active { pal.primary_text } else { pal.text_weak };
    button(t(label, ty::SMALL, fg, if active { theme::medium() } else { theme::regular() }).wrapping(iced::widget::text::Wrapping::None))
        .on_press(Message::ToggleCommentPreview(target))
        .padding([4, 8])
        .style(move |_, st| button::Style {
            background: if active {
                Some(Background::Color(pal.selected_bg))
            } else if matches!(st, button::Status::Hovered) {
                Some(Background::Color(pal.bg_hover))
            } else {
                None
            },
            text_color: fg,
            border: Border { radius: 6.0.into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

/// 댓글·답글·수정 입력창 안에 붙여넣은 인라인 이미지 썸네일 스트립(전송 시 댓글 본문에 인라인 삽입됨)
fn composer_images_strip<'a>(app: &'a App, images: &'a [crate::InlineAttachment], target: crate::MentionTarget, inset: bool) -> Element<'a, Message> {
    if images.is_empty() {
        return row![].into();
    }
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let mut strip = row![].spacing(8);
    for img in images {
        let thumb: Element<'a, Message> = match app.cached_image(&img.url) {
            Some(h) => container(iced::widget::image(h.clone()).width(56).height(42).content_fit(iced::ContentFit::Cover))
                .width(56)
                .height(42)
                .clip(true)
                .style(move |_| container::Style {
                    border: Border { radius: 4.0.into(), ..Border::default() },
                    ..Default::default()
                })
                .into(),
            None => container(Icon::Attach.view(16.0, pal.icon))
                .center(Length::Fill)
                .width(56)
                .height(42)
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.bg_medium)),
                    border: Border { radius: 4.0.into(), ..Border::default() },
                    ..Default::default()
                })
                .into(),
        };
        let meta = column![
            t(widgets::ellipsize(&img.name, 20), ty::SMALL, pal.text, theme::medium()).wrapping(iced::widget::text::Wrapping::None),
            t(if ko { "댓글 인라인 이미지" } else { "Inline image" }, (11.0, 15.0), pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(2);
        let remove = widgets::tip_top(
            pal,
            icon_button(pal, Icon::Close, 12.0, 22.0, Message::RemoveComposerImage(target, img.gid.clone())),
            if ko { "이미지 제거" } else { "Remove image" },
        );
        let card = container(row![thumb, meta, remove].spacing(8).align_y(Alignment::Center))
            .padding([6, 8])
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg_medium)),
                border: Border { radius: 6.0.into(), width: 1.0, color: pal.border },
                ..Default::default()
            });
        strip = strip.push(card);
    }
    let pad = if inset { Padding { top: 4.0, bottom: 2.0, left: 16.0, right: 16.0 } } else { Padding::ZERO };
    container(strip.wrap()).padding(pad).width(Length::Fill).into()
}

/// 댓글·답글·수정 전송 전 HTML 렌더링 미리보기 영역(링크 클릭 검증 가능)
fn preview_box<'a>(app: &'a App, blocks: &'a [crate::html::Block], raw_text: String, bordered: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let inline_map = app.tab().pane.as_deref().and_then(|g| app.details.get(g)).map(|d| &d.inline_images);
    let content: Element<'a, Message> = if !blocks.is_empty() {
        crate::html::view_with_images(app, blocks, inline_map)
    } else {
        t(raw_text, ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).into()
    };
    container(content)
        .width(Length::Fill)
        .padding(if bordered { [8, 12] } else { [8, 16] })
        .style(move |_| container::Style {
            background: if bordered { Some(Background::Color(pal.card_bg)) } else { None },
            border: if bordered { Border { radius: 6.0.into(), width: 1.0, color: pal.border_strong } } else { Border::default() },
            ..Default::default()
        })
        .into()
}

/// 웹 서식 단축키: Ctrl+B/I/U/K, Ctrl+Alt+0~3(글 스타일), Ctrl+Shift+8/7/C/X/M/H(글머리표·번호·코드 블록·취소선·인라인 코드·강조)
pub fn fmt_shortcut(kp: &text_editor::KeyPress) -> Option<crate::Fmt> {
    use crate::Fmt;
    let m = kp.modifiers;
    if !m.control() {
        return None;
    }
    let latin = kp.key.to_latin(kp.physical_key).map(|c| c.to_ascii_lowercase());
    match (m.shift(), m.alt(), latin) {
        (false, false, Some('b')) => Some(Fmt::Bold),
        (false, false, Some('i')) => Some(Fmt::Italic),
        (false, false, Some('u')) => Some(Fmt::Underline),
        (false, false, Some('k')) => Some(Fmt::Link),
        (false, true, Some('0')) => Some(Fmt::Normal),
        (false, true, Some('1')) => Some(Fmt::H1),
        (false, true, Some('2')) => Some(Fmt::H2),
        (false, true, Some('3')) => Some(Fmt::H3),
        (true, false, Some('8')) => Some(Fmt::Bullet),
        (true, false, Some('7')) => Some(Fmt::Numbered),
        (true, false, Some('c')) => Some(Fmt::CodeBlock),
        (true, false, Some('x')) => Some(Fmt::Strike),
        (true, false, Some('m')) => Some(Fmt::Code),
        (true, false, Some('h')) => Some(Fmt::Highlight),
        _ => None,
    }
}

/// Ctrl+V 는 리치 붙여넣기(text/html 우선), Ctrl+Shift+V 는 순수 평문 붙여넣기
fn paste_binding(kp: &text_editor::KeyPress, target: crate::MentionTarget) -> Option<text_editor::Binding<Message>> {
    let m = kp.modifiers;
    if !m.control() || m.alt() {
        return None;
    }
    let latin = kp.key.to_latin(kp.physical_key).map(|c| c.to_ascii_lowercase());
    match (m.shift(), latin) {
        (false, Some('v')) => Some(text_editor::Binding::Custom(Message::EditorPaste(target))),
        (true, Some('v')) => Some(text_editor::Binding::Paste),
        _ => None,
    }
}

/// 글 스타일의 아이콘과 이름(웹 "Normal text" 메뉴 항목과 같은 글)
fn style_label(f: crate::Fmt, ko: bool) -> (Icon, &'static str) {
    use crate::Fmt;
    let (icon, en, k) = match f {
        Fmt::H1 => (Icon::H1, "Large heading", "큰 제목"),
        Fmt::H2 => (Icon::H2, "Medium heading", "중간 제목"),
        Fmt::H3 => (Icon::H3, "Small heading", "작은 제목"),
        Fmt::Bullet => (Icon::List, "Bulleted list", "글머리 기호 목록"),
        Fmt::Numbered => (Icon::NumList, "Numbered list", "번호 매기기 목록"),
        Fmt::CodeBlock => (Icon::CodeBlock, "Code block", "코드 블록"),
        _ => (Icon::TextStyle, "Normal text", "일반 텍스트"),
    };
    (icon, if ko { k } else { en })
}

/// "Normal text" 메뉴: 웹과 같은 7항목·단축키 표시(289×36), 체크는 커서 줄의 스타일
fn fmt_style_menu(app: &App, cur: crate::Fmt) -> Element<'_, Message> {
    use crate::Fmt;
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let chip = |k: &'static str| -> Element<'_, Message> {
        container(t(k, ty::SMALL, pal.text_weak, crate::theme::mono()))
            .padding([1, 5])
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg_medium)),
                border: Border { radius: 4.0.into(), ..Border::default() },
                ..Default::default()
            })
            .into()
    };
    let item = |keys: [&'static str; 3], f: Fmt| -> Element<'_, Message> {
        let (icon, label) = style_label(f, ko);
        let mut r = row![
            container(if f == cur { Element::from(Icon::Check.view(12.0, pal.text)) } else { space().width(12).into() }).width(Length::Fixed(18.0)),
            Icon::view(icon, 16.0, pal.icon),
            space().width(6),
            t(label, ty::BODY, pal.text, theme::regular()),
            space::horizontal(),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        for k in keys {
            r = r.push(chip(k));
        }
        button(r.spacing(4))
            .on_press(Message::CommentFormat(f))
            .width(Length::Fill)
            .height(Length::Fixed(36.0))
            .padding([0, 10])
            .style(widgets::ghost_style(pal, 6.0, pal.text))
            .into()
    };
    container(
        column![
            item(["Ctrl", "Alt", "0"], Fmt::Normal),
            item(["Ctrl", "Alt", "1"], Fmt::H1),
            item(["Ctrl", "Alt", "2"], Fmt::H2),
            item(["Ctrl", "Alt", "3"], Fmt::H3),
            container(widgets::divider(pal.border)).padding([4, 0]),
            item(["Ctrl", "Shift", "8"], Fmt::Bullet),
            item(["Ctrl", "Shift", "7"], Fmt::Numbered),
            item(["Ctrl", "Shift", "C"], Fmt::CodeBlock),
        ]
        .padding(4),
    )
    .width(Length::Fixed(289.0))
    .style(widgets::menu_style(pal))
    .into()
}

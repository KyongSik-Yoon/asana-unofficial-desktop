//! 작업 행 우클릭 메뉴(웹 실측: 196 폭, r4, 항목 36·14px, 네 묶음, 인앱 Convert to 포함, 삭제는 빨강)와 복제 대화상자(560 폭 모달).

use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::{self, row_style, t};
use crate::{App, Message};
use iced::widget::{button, checkbox, column, container, mouse_area, row, space, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};

/// (웹 라벨 영, 한, API include 값, 기본 체크)
pub const DUP_INCLUDE: [(&str, &str, &str, bool); 10] = [
    ("Task description", "작업 설명", "notes", true),
    ("Assignee", "담당자", "assignee", true),
    ("Subtasks", "하위 작업", "subtasks", true),
    ("Attachments", "첨부 파일", "attachments", true),
    ("Tags", "태그", "tags", true),
    ("Collaborators", "협업자", "followers", false),
    ("Projects", "프로젝트", "projects", true),
    ("Due date", "마감일", "dates", false),
    ("Dependencies", "종속성", "dependencies", true),
    ("Parent task", "상위 작업", "parent", true),
];

#[derive(Debug, Clone)]
pub struct DupDialog {
    pub gid: String,
    pub name: String,
    pub include: [bool; 10],
    pub busy: bool,
}

pub fn menu<'a>(app: &'a App, gid: &str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let item = |icon: Icon, en: &'static str, kr: &'static str, msg: Message, danger: bool| -> Element<'a, Message> {
        let fg = if danger { pal.danger_text } else { pal.text };
        button(row![icon.view(16.0, if danger { pal.danger_text } else { pal.icon }), t(if ko { kr } else { en }, (14.0, 20.0), fg, theme::regular())].spacing(10).align_y(Alignment::Center).height(Length::Fill))
            .on_press(msg)
            .width(Length::Fill)
            .height(Length::Fixed(36.0))
            .padding([0, 12])
            .style(row_style(pal.bg_hover, None))
            .into()
    };
    let g = gid.to_string();
    let sep = || -> Element<'a, Message> { container(widgets::divider(pal.border)).padding([4, 0]).into() };
    let mut col = column![
        item(Icon::Copy, "Duplicate task", "작업 복제", Message::CtxDuplicate(g.clone()), false),
        item(Icon::CheckCircle, "Create follow-up task", "후속 작업 만들기", Message::OpenDialog(crate::dialogs::Kind::FollowUp, g.clone()), false),
        item(Icon::Subtask, "Add subtask", "하위 작업 추가", Message::CtxAddSubtask(g.clone()), false),
        sep(),
    ]
    .padding([4, 0]);
    if app.ctx_convert_open {
        col = col
            .push(item(Icon::ChevronLeft, "Convert to", "변환", Message::CtxConvertMenu(false), false))
            .push(item(Icon::CheckCircle, "Task", "일반 작업", Message::Convert(g.clone(), "default_task"), false))
            .push(item(Icon::Milestone, "Milestone", "마일스톤", Message::Convert(g.clone(), "milestone"), false))
            .push(item(Icon::Approval, "Approval", "승인", Message::Convert(g.clone(), "approval"), false));
    } else {
        col = col.push(item(Icon::Refresh, "Convert to ›", "변환 ›", Message::CtxConvertMenu(true), false));
    }
    col = col
        .push(sep())
        .push(item(Icon::Open, "Open task details", "작업 상세 열기", Message::OpenTask(g.clone()), false))
        .push(item(Icon::Expand, "Open in new tab", "새 탭에서 열기", Message::CtxNewTab(g.clone()), false))
        .push(item(Icon::Link, "Copy task link", "작업 링크 복사", Message::CtxCopyLink(g.clone()), false))
        .push(sep())
        .push(item(Icon::Trash, "Delete task", "작업 삭제", Message::CtxDelete(g), true));
    container(col)
        .width(Length::Fixed(196.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border { radius: 4.0.into(), width: 1.0, color: pal.border },
            shadow: Shadow { color: pal.shadow, offset: Vector::new(0.0, 6.0), blur_radius: 12.0 },
            ..Default::default()
        })
        .into()
}

pub const DUP_NAME_ID: &str = "dup-name";

pub fn dialog<'a>(app: &'a App, d: &'a DupDialog) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let header = row![
        t(if ko { "작업 복제" } else { "Duplicate task" }, (20.0, 28.0), pal.text, theme::regular()),
        space::horizontal(),
        widgets::icon_button(pal, Icon::Close, 20.0, 32.0, Message::DupClose),
    ]
    .align_y(Alignment::Center)
    .padding([16, 24]);
    let mut checks = column![].spacing(11);
    for (i, (en, kr, _, _)) in DUP_INCLUDE.iter().enumerate() {
        checks = checks.push(
            checkbox(d.include[i])
                .label(if ko { *kr } else { *en })
                .on_toggle(move |_| Message::DupToggle(i))
                .size(14)
                .text_size(13)
                .font(theme::regular()),
        );
    }
    let body = column![
        t(if ko { "작업 이름" } else { "Task Name" }, ty::SMALL, pal.text_weak, theme::regular()),
        text_input("", &d.name)
            .id(DUP_NAME_ID)
            .on_input(Message::DupName)
            .on_submit(Message::DupSubmit)
            .size(14)
            .padding([8, 12])
            .style(move |_, _| iced::widget::text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 6.0.into(), width: 2.0, color: pal.primary_bg },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            }),
        space().height(16),
        t(if ko { "포함" } else { "Include" }, ty::SMALL, pal.text_weak, theme::regular()),
        checks,
        space().height(32),
        row![
            space::horizontal(),
            button(t(if ko { "새 작업 만들기" } else { "Create new task" }, ty::BODY, Color::WHITE, theme::regular()))
                .on_press_maybe((!d.busy && !d.name.trim().is_empty()).then_some(Message::DupSubmit))
                .padding([8, 14])
                .style(widgets::primary_style(pal)),
        ],
    ]
    .spacing(8)
    .padding(Padding { top: 20.0, left: 32.0, right: 24.0, bottom: 24.0 });
    let modal = container(column![header, widgets::divider(pal.border), body])
        .width(Length::Fixed(560.0))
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
        .on_press(Message::DupClose),
        // 모달 안의 빈 곳 클릭이 배경(닫기)으로 새지 않게 흡수
        container(mouse_area(modal).on_press(Message::Noop)).center(Length::Fill),
    ]
    .into()
}

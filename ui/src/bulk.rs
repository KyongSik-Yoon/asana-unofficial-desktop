//! 여러 개 선택 바(웹 실측: 본문 아래 가운데, 어두운 알약, "N tasks selected" + 섹션 이동·프로젝트·담당자·마감일·삭제·더보기)

use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, t};
use crate::{App, Message};
use iced::widget::{button, column, container, row, scrollable, space, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow};

pub fn view<'a>(app: &'a App) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let n = app.multi.len();
    let fg = Color::WHITE;
    let ic = |icon: Icon, label: &'static str, msg: Option<Message>| -> Element<'a, Message> {
        let btn = button(container(icon.view(18.0, if msg.is_some() { fg } else { fg.scale_alpha(0.4) })).center(Length::Fill))
            .on_press_maybe(msg)
            .width(Length::Fixed(32.0))
            .height(Length::Fixed(32.0))
            .padding(0)
            .style(move |_, st| button::Style {
                background: matches!(st, button::Status::Hovered).then_some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.12))),
                text_color: fg,
                border: Border { radius: 6.0.into(), ..Border::default() },
                shadow: Shadow::default(),
                snap: true,
            });
        widgets::tip_top(pal, btn, label)
    };

    // 섹션 이동 팝오버
    let move_btn: Element<Message> = {
        let open = app.bulk_menu == Some(0);
        let popup = open.then(|| {
            let mut col = column![t(if ko { "섹션으로 이동" } else { "Move to section" }, ty::SMALL, pal.text_weak, theme::medium())].spacing(4).padding(6);
            if let Some(list) = app.current_list() {
                for sec in &list.sections {
                    col = col.push(
                        button(t(ellipsize(&sec.name, 28), ty::BODY, pal.text, theme::regular()))
                            .on_press(Message::BulkMoveSection(sec.gid.clone()))
                            .width(Length::Fill)
                            .padding([6, 8])
                            .style(widgets::ghost_style(pal, 6.0, pal.text)),
                    );
                }
            }
            container(scrollable(col).height(Length::Shrink)).max_height(260.0).width(Length::Fixed(220.0)).style(widgets::menu_style(pal)).into()
        });
        crate::popover::popover(ic(Icon::Sort, if ko { "섹션으로 이동" } else { "Move to section" }, Some(Message::BulkMenu(if open { None } else { Some(0) }))), popup, Message::BulkMenu(None)).into()
    };

    // 프로젝트 추가 팝오버
    let proj_btn: Element<Message> = {
        let open = app.bulk_menu == Some(1);
        let popup = open.then(|| {
            let mut col = column![t(if ko { "프로젝트에 추가" } else { "Add to project" }, ty::SMALL, pal.text_weak, theme::medium())].spacing(4).padding(6);
            let mut seen = std::collections::HashSet::new();
            for p in app.sidebar.favorites.iter().chain(app.sidebar.projects.iter()) {
                if !seen.insert(p.gid.as_str()) {
                    continue;
                }
                col = col.push(
                    button(row![widgets::swatch(p.color.as_deref(), 10.0, 2.0), t(ellipsize(&p.name, 26), ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center))
                        .on_press(Message::BulkAddProject(p.gid.clone()))
                        .width(Length::Fill)
                        .padding([6, 8])
                        .style(widgets::ghost_style(pal, 6.0, pal.text)),
                );
            }
            container(scrollable(col).height(Length::Shrink)).max_height(260.0).width(Length::Fixed(240.0)).style(widgets::menu_style(pal)).into()
        });
        crate::popover::popover(ic(Icon::Clipboard, if ko { "프로젝트에 추가" } else { "Add to project" }, Some(Message::BulkMenu(if open { None } else { Some(1) }))), popup, Message::BulkMenu(None)).into()
    };

    let assignee_btn: Element<Message> = {
        let open = app.assignee_picker.as_ref().filter(|p| app.multi.contains(&p.gid));
        let popup = open.map(|p| {
            let input = container(
                text_input(if ko { "이름 또는 이메일" } else { "Name or email" }, &p.query)
                    .id(crate::pane::ASSIGNEE_ID)
                    .on_input(Message::AssigneeQuery)
                    .on_submit(Message::AssigneeSubmit)
                    .size(14)
                    .padding([8, 12]),
            )
            .width(Length::Fixed(450.0));
            column![input, crate::pane::assignee_dropdown(app, p, "https://app.asana.com/0/home".into())].into()
        });
        crate::popover::popover(ic(Icon::Person, if ko { "담당자 지정" } else { "Assign" }, Some(Message::BulkAssignee)), popup, Message::CloseAssigneePicker).into()
    };

    let due_btn: Element<Message> = {
        let open = app.due_picker.as_ref().filter(|p| p.anchor == crate::picker::Anchor::Bulk);
        crate::popover::popover(ic(Icon::Calendar, if ko { "마감일 지정" } else { "Set due date" }, Some(Message::BulkDue)), open.map(|p| crate::picker::view(app, p, None)), Message::CloseDuePicker).into()
    };

    // 더보기(일괄 완료 / 미완료)
    let more_btn: Element<Message> = {
        let open = app.bulk_menu == Some(2);
        let popup = open.then(|| {
            container(
                column![
                    button(row![Icon::CheckCircleFilled.view(14.0, pal.success_icon), t(if ko { "모두 완료로 표시" } else { "Mark complete" }, ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center))
                        .on_press(Message::BulkComplete(true))
                        .width(Length::Fill)
                        .padding([6, 10])
                        .style(widgets::ghost_style(pal, 6.0, pal.text)),
                    button(row![Icon::CheckCircle.view(14.0, pal.icon), t(if ko { "모두 미완료로 표시" } else { "Mark incomplete" }, ty::BODY, pal.text, theme::regular())].spacing(8).align_y(Alignment::Center))
                        .on_press(Message::BulkComplete(false))
                        .width(Length::Fill)
                        .padding([6, 10])
                        .style(widgets::ghost_style(pal, 6.0, pal.text)),
                ]
                .padding(4),
            )
            .width(Length::Fixed(200.0))
            .style(widgets::menu_style(pal))
            .into()
        });
        crate::popover::popover(ic(Icon::More, if ko { "더보기" } else { "More actions" }, Some(Message::BulkMenu(if open { None } else { Some(2) }))), popup, Message::BulkMenu(None)).into()
    };

    let bar = container(
        row![
            t(if ko { format!("작업 {n}개 선택됨") } else { format!("{n} {} selected", crate::i18n::en_plural(n, "task", "tasks")) }, ty::BODY, fg, theme::regular()),
            space().width(24),
            move_btn,
            proj_btn,
            assignee_btn,
            due_btn,
            ic(Icon::Trash, if ko { "선택한 작업 삭제" } else { "Delete selected" }, Some(Message::DeleteSelected)),
            more_btn,
            ic(Icon::Close, if ko { "선택 해제" } else { "Clear selection" }, Some(Message::ClearMulti)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: 9.0, bottom: 9.0, left: 24.0, right: 16.0 })
    .style(move |_| container::Style {
        background: Some(Background::Color(if pal.dark { Color::from_rgb8(0x3a, 0x3a, 0x3a) } else { Color::from_rgb8(0x1e, 0x1e, 0x1e) })),
        border: Border { radius: 25.0.into(), ..Border::default() },
        shadow: Shadow { color: Color::from_rgba8(0, 0, 0, 0.2), offset: iced::Vector::new(0.0, 4.0), blur_radius: 16.0 },
        ..Default::default()
    });
    let side = if app.sidebar_open { crate::shell::panel_w(app) + 1.0 } else { 0.0 };
    row![
        space().width(Length::Fixed(side)),
        container(bar).center_x(Length::Fill).height(Length::Fill).align_y(Alignment::End).padding(Padding { bottom: 48.0, ..Padding::ZERO }),
    ]
    .height(Length::Fill)
    .into()
}

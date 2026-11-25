//! 여러 개 선택 바(웹 실측: 본문 아래 가운데, 어두운 알약, "N tasks selected" + 아이콘들)

use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::t;
use crate::{App, Message};
use iced::widget::{button, column, container, row, space, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow};

pub fn view<'a>(app: &'a App) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let n = app.multi.len();
    let fg = Color::WHITE;
    let ic = |icon: Icon, msg: Option<Message>| -> Element<'a, Message> {
        button(container(icon.view(18.0, if msg.is_some() { fg } else { fg.scale_alpha(0.4) })).center(Length::Fill))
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
            })
            .into()
    };
    let assignee_btn: Element<Message> = {
        let open = app.assignee_picker.as_ref().filter(|p| app.multi.contains(&p.gid));
        let popup = open.map(|p| {
            let input = container(
                text_input(if ko { "이름 또는 이메일" } else { "Name or email" }, &p.query)
                    .id(crate::pane::ASSIGNEE_ID)
                    .on_input(Message::AssigneeQuery)
                    .size(14)
                    .padding([8, 12]),
            )
            .width(Length::Fixed(450.0));
            column![input, crate::pane::assignee_dropdown(app, p, String::new())].into()
        });
        crate::popover::popover(ic(Icon::Person, Some(Message::BulkAssignee)), popup, Message::CloseAssigneePicker).into()
    };
    let due_btn: Element<Message> = {
        let open = app.due_picker.as_ref().filter(|p| p.anchor == crate::picker::Anchor::Bulk);
        crate::popover::popover(ic(Icon::Calendar, Some(Message::BulkDue)), open.map(|p| crate::picker::view(app, p, None)), Message::CloseDuePicker).into()
    };
    let bar = container(
        row![
            t(if ko { format!("작업 {n}개 선택됨") } else { format!("{n} tasks selected") }, ty::BODY, fg, theme::regular()),
            space().width(24),
            ic(Icon::Sort, None),
            ic(Icon::Clipboard, None),
            assignee_btn,
            due_btn,
            ic(Icon::Trash, Some(Message::DeleteSelected)),
            ic(Icon::More, None),
            ic(Icon::Close, Some(Message::ClearMulti)),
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
    let side = if app.sidebar_open { crate::shell::RAIL_W + crate::shell::panel_w(app) + 1.0 } else { crate::shell::RAIL_W + 1.0 };
    row![
        space().width(Length::Fixed(side)),
        container(bar).center_x(Length::Fill).height(Length::Fill).align_y(Alignment::End).padding(Padding { bottom: 48.0, ..Padding::ZERO }),
    ]
    .height(Length::Fill)
    .into()
}

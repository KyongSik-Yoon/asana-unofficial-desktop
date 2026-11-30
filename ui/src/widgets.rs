//! 화면 공용 위젯과 스타일 헬퍼.

use crate::icons::Icon;
use crate::theme::{self, Palette};
use crate::{App, Message};
use iced::widget::{button, container, image, text};
use iced::{Background, Border, Color, Element, Font, Length, Padding, Pixels, Shadow};

pub fn t<'a>(s: impl iced::widget::text::IntoFragment<'a>, (size, lh): (f32, f32), color: Color, font: Font) -> iced::widget::Text<'a> {
    text(s)
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(Pixels(lh)))
        .color(color)
        .font(font)
        .wrapping(iced::widget::text::Wrapping::None)
}

pub fn ellipsize(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    let mut out = String::new();
    match parts.as_slice() {
        [] => {}
        [one] => out.extend(one.chars().take(2)),
        [first, .., last] => {
            out.extend(first.chars().take(1));
            out.extend(last.chars().take(1));
        }
    }
    out.to_uppercase()
}

pub fn ghost_style(pal: Palette, radius: f32, fg: Color) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            button::Status::Hovered => Some(Background::Color(pal.nav_hover)),
            button::Status::Pressed => Some(Background::Color(pal.nav_active)),
            _ => None,
        },
        text_color: fg,
        border: Border { radius: radius.into(), ..Border::default() },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn secondary_style(pal: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered => pal.btn2_hover,
            button::Status::Pressed => pal.bg_strong,
            _ => pal.btn2_bg,
        })),
        text_color: pal.text,
        border: Border {
            radius: 6.0.into(),
            width: 1.0,
            color: if matches!(status, button::Status::Hovered) { pal.border_hover } else { pal.btn2_border },
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn primary_style(pal: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered | button::Status::Pressed => pal.primary_bg_hover,
            _ => pal.primary_bg,
        })),
        text_color: Color::WHITE,
        border: Border { radius: 6.0.into(), ..Border::default() },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// 투명 배경 + hover 시 배경색만 바뀌는 행(태스크 행·사이드바 항목 등).
pub fn row_style(hover: Color, active: Option<Color>) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match (active, status) {
            (Some(a), _) => Some(Background::Color(a)),
            (None, button::Status::Hovered | button::Status::Pressed) => Some(Background::Color(hover)),
            _ => None,
        },
        text_color: Color::BLACK,
        border: Border::default(),
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn icon_button<'a>(pal: Palette, icon: Icon, size: f32, box_size: f32, msg: Message) -> Element<'a, Message> {
    button(container(icon.view_hover(size, pal.icon, pal.icon_hover)).center(Length::Fill))
        .on_press(msg)
        .padding(0)
        .width(Length::Fixed(box_size))
        .height(Length::Fixed(box_size))
        .style(ghost_style(pal, 6.0, pal.icon))
        .into()
}

pub fn divider<'a>(color: Color) -> Element<'a, Message> {
    container(iced::widget::space())
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(move |_| container::Style { background: Some(Background::Color(color)), ..Default::default() })
        .into()
}

pub fn vline<'a>(color: Color, height: f32) -> Element<'a, Message> {
    container(iced::widget::space())
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(height))
        .style(move |_| container::Style { background: Some(Background::Color(color)), ..Default::default() })
        .into()
}

/// 프로젝트 색 사각형(사이드바, 헤더).
pub fn swatch<'a>(color: Option<&str>, size: f32, radius: f32) -> Element<'a, Message> {
    let c = theme::project_swatch(color);
    container(iced::widget::space())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(Background::Color(c)),
            border: Border { radius: radius.into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

/// 태스크 행의 프로젝트 칩.
pub fn project_chip<'a>(pal: Palette, name: &str, color: Option<&str>) -> Element<'a, Message> {
    let (bg, fg) = theme::project_chip(color, pal.dark);
    container(t(ellipsize(name, 18), theme::ty::SMALL, fg, theme::regular()))
        .padding(Padding::from([1.0, 6.0]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border { radius: 4.0.into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

impl App {
    /// 원형 아바타: 사진이 캐시에 있으면 사진, 없으면 이니셜.
    pub fn avatar<'a>(&self, gid: &str, name: &str, photo: Option<&str>, size: f32) -> Element<'a, Message> {
        if let Some(url) = photo
            && let Some(h) = self.images.get(url)
        {
            return image(h.clone())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .border_radius(size / 2.0)
                .into();
        }
        let bg = theme::avatar_color(if gid.is_empty() { name } else { gid });
        let fs = (size * 0.42).round();
        container(t(initials(name), (fs, size), Color::from_rgb8(0x05, 0x05, 0x05), theme::medium()))
            .center(Length::Fixed(size))
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                border: Border { radius: (size / 2.0).into(), ..Border::default() },
                ..Default::default()
            })
            .into()
    }

    /// 비어 있는 담당자 자리(점선 원 + 사람 아이콘).
    pub fn empty_avatar<'a>(&self, size: f32) -> Element<'a, Message> {
        let pal = self.pal;
        container(Icon::Person.view(size * 0.6, pal.icon))
            .center(Length::Fixed(size))
            .style(move |_| container::Style {
                border: Border { radius: (size / 2.0).into(), width: 1.0, color: pal.border_hover },
                ..Default::default()
            })
            .into()
    }
}

/// 떠 있는 메뉴(팝오버) 카드: 흰 바탕·r8·그림자
pub fn menu_style(pal: Palette) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_| iced::widget::container::Style {
        background: Some(iced::Background::Color(pal.bg)),
        border: iced::Border { radius: 8.0.into(), width: 1.0, color: pal.border },
        shadow: iced::Shadow { color: Color::from_rgba8(0, 0, 0, 0.15), offset: iced::Vector::new(0.0, 4.0), blur_radius: 12.0 },
        ..Default::default()
    }
}

/// Asana 웹 스타일 어두운 툴팁 배경(라이트: #1e1f21 + 흰 글자, 다크: #2e2e30 + 테두리).
pub fn tooltip_style(pal: Palette) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_| iced::widget::container::Style {
        background: Some(Background::Color(if pal.dark { Color::from_rgb8(0x2e, 0x2e, 0x30) } else { Color::from_rgb8(0x1e, 0x1f, 0x21) })),
        border: Border {
            radius: 6.0.into(),
            width: if pal.dark { 1.0 } else { 0.0 },
            color: if pal.dark { pal.border_hover } else { Color::TRANSPARENT },
        },
        shadow: Shadow { color: Color::from_rgba8(0, 0, 0, 0.22), offset: iced::Vector::new(0.0, 2.0), blur_radius: 10.0 },
        ..Default::default()
    }
}

fn tooltip_fg(pal: Palette) -> Color {
    if pal.dark { Color::from_rgb8(0xf3, 0xf3, 0xf3) } else { Color::WHITE }
}

/// 아이콘·요소 호버 툴팁(Asana 웹 다크 툴팁 스타일).
pub fn tip<'a>(
    pal: Palette,
    content: impl Into<Element<'a, Message>>,
    label: impl iced::widget::text::IntoFragment<'a>,
    pos: iced::widget::tooltip::Position,
) -> Element<'a, Message> {
    iced::widget::tooltip(
        content,
        container(t(label, theme::ty::SMALL, tooltip_fg(pal), theme::regular()))
            .padding([5, 9])
            .style(tooltip_style(pal)),
        pos,
    )
    .gap(6.0)
    .delay(std::time::Duration::from_millis(300))
    .into()
}

pub fn tip_top<'a>(pal: Palette, content: impl Into<Element<'a, Message>>, label: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    tip(pal, content, label, iced::widget::tooltip::Position::Top)
}

pub fn tip_bottom<'a>(pal: Palette, content: impl Into<Element<'a, Message>>, label: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    tip(pal, content, label, iced::widget::tooltip::Position::Bottom)
}

/// 단축키 키캡이 함께 표시되는 툴팁(Asana 웹 툴팁 스타일: 라벨 + 키캡 알약).
pub fn tip_keys<'a>(
    pal: Palette,
    content: impl Into<Element<'a, Message>>,
    label: impl iced::widget::text::IntoFragment<'a>,
    keys: &'a [&'a str],
    pos: iced::widget::tooltip::Position,
) -> Element<'a, Message> {
    let fg = tooltip_fg(pal);
    let mut r = iced::widget::row![t(label, theme::ty::SMALL, fg, theme::regular())]
        .spacing(4)
        .align_y(iced::Alignment::Center);
    if !keys.is_empty() {
        r = r.push(iced::widget::space().width(4));
        for k in keys {
            r = r.push(
                container(t(*k, (11.0, 14.0), fg, theme::medium()))
                    .padding([1, 5])
                    .style(move |_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))),
                        border: Border { radius: 3.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
            );
        }
    }
    iced::widget::tooltip(
        content,
        container(r).padding([5, 9]).style(tooltip_style(pal)),
        pos,
    )
    .gap(6.0)
    .delay(std::time::Duration::from_millis(300))
    .into()
}

pub fn tip_top_k<'a>(pal: Palette, content: impl Into<Element<'a, Message>>, label: impl iced::widget::text::IntoFragment<'a>, keys: &'a [&'a str]) -> Element<'a, Message> {
    tip_keys(pal, content, label, keys, iced::widget::tooltip::Position::Top)
}

pub fn tip_bottom_k<'a>(pal: Palette, content: impl Into<Element<'a, Message>>, label: impl iced::widget::text::IntoFragment<'a>, keys: &'a [&'a str]) -> Element<'a, Message> {
    tip_keys(pal, content, label, keys, iced::widget::tooltip::Position::Bottom)
}

/// 텍스트가 말줄임(`max_chars` 초과)된 경우에만 호버 시 전체 텍스트를 툴팁으로 표시한다.
pub fn tip_if_truncated<'a>(
    pal: Palette,
    content: impl Into<Element<'a, Message>>,
    full: impl Into<String>,
    max_chars: usize,
    pos: iced::widget::tooltip::Position,
) -> Element<'a, Message> {
    let full = full.into();
    if full.chars().count() > max_chars {
        tip(pal, content, full, pos)
    } else {
        content.into()
    }
}

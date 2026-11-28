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
    button(container(icon.view(size, pal.icon)).center(Length::Fill))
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

/// 아이콘 전용 버튼 접근성 툴팁.
pub fn tip<'a>(pal: Palette, content: impl Into<Element<'a, Message>>, label: &'a str, pos: iced::widget::tooltip::Position) -> Element<'a, Message> {
    iced::widget::tooltip(
        content,
        container(t(label, theme::ty::SMALL, pal.text, theme::regular()))
            .padding([4, 8])
            .style(menu_style(pal)),
        pos,
    )
    .gap(6.0)
    .delay(std::time::Duration::from_millis(350))
    .into()
}

pub fn tip_top<'a>(pal: Palette, content: impl Into<Element<'a, Message>>, label: &'a str) -> Element<'a, Message> {
    tip(pal, content, label, iced::widget::tooltip::Position::Top)
}

pub fn tip_bottom<'a>(pal: Palette, content: impl Into<Element<'a, Message>>, label: &'a str) -> Element<'a, Message> {
    tip(pal, content, label, iced::widget::tooltip::Position::Bottom)
}

//! 날짜 선택 팝오버(웹 실측: 276 폭, 흰 배경 r4, 1px #eaeaea + 0 6 12 그림자, 일요일 시작 6주 격자).

use crate::dates;
use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::{self, t};
use crate::{App, Message};
use chrono::{Datelike, Duration, NaiveDate};
use iced::widget::{button, column, container, row, space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Row,
    Pane,
    /// 여러 개 선택 바의 달력 버튼
    Bulk,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DuePicker {
    pub gid: String,
    pub month: NaiveDate,
    pub anchor: Anchor,
}

pub fn first_of_month(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

pub fn shift_month(d: NaiveDate, by: i32) -> NaiveDate {
    let m0 = d.year() * 12 + d.month0() as i32 + by;
    NaiveDate::from_ymd_opt(m0.div_euclid(12), (m0.rem_euclid(12) + 1) as u32, 1).unwrap_or(d)
}

pub fn view<'a>(app: &'a App, p: &'a DuePicker, current: Option<&'a str>) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let today = dates::today();
    let selected = current.and_then(dates::parse);

    let due_box = container(match selected {
        Some(d) => t(dates::absolute(d, app.lang, today), ty::BODY, pal.text, theme::regular()),
        None => t(if ko { "마감일" } else { "Due date" }, ty::BODY, pal.text_disabled, theme::regular()),
    })
    .padding([8, 12])
    .width(Length::Fixed(116.0))
    .style(move |_| container::Style {
        border: Border { radius: 6.0.into(), width: 2.0, color: pal.primary_bg },
        ..Default::default()
    });
    let header = row![
        button(row![Icon::Plus.view(12.0, pal.text_weak), t(if ko { "시작일" } else { "Start date" }, ty::BODY, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
            .on_press(Message::Noop)
            .padding([6, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
        space::horizontal(),
        due_box,
    ]
    .align_y(Alignment::Center);

    const MON_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let title = if ko { format!("{}년 {}월", p.month.year(), p.month.month()) } else { format!("{} {}", MON_EN[p.month.month0() as usize], p.month.year()) };
    let nav = row![
        widgets::icon_button(pal, Icon::ChevronLeft, 14.0, 24.0, Message::DuePickerMonth(-1)),
        container(t(title, ty::BODY, pal.text_weak, theme::regular())).center_x(Length::Fill),
        widgets::icon_button(pal, Icon::ChevronRight, 14.0, 24.0, Message::DuePickerMonth(1)),
    ]
    .align_y(Alignment::Center);

    let wd: [&str; 7] = if ko { ["일", "월", "화", "수", "목", "금", "토"] } else { ["S", "M", "T", "W", "T", "F", "S"] };
    let mut head = row![];
    for w in wd {
        head = head.push(container(t(w, ty::SMALL, pal.text_weak, theme::regular())).center_x(Length::Fixed(34.0)));
    }
    let start = p.month - Duration::days(p.month.weekday().num_days_from_sunday() as i64);
    let mut grid = column![container(head).padding(Padding { bottom: 6.0, ..Padding::ZERO })].spacing(0);
    for w in 0..6 {
        let mut r = row![];
        for d in 0..7 {
            let day = start + Duration::days(w * 7 + d);
            let in_month = day.month() == p.month.month();
            let is_sel = selected == Some(day);
            let is_today = day == today;
            // 웹: 주말·다른 달은 회색, 평일은 진한 색
            let weekend = d == 0 || d == 6;
            let fg = if is_sel { Color::WHITE } else if in_month && !weekend { pal.text } else { pal.text_weak };
            r = r.push(
                button(container(t(day.day().to_string(), (12.0, 16.0), fg, if is_sel || is_today { theme::semibold() } else { theme::regular() })).center(Length::Fill))
                    .on_press(Message::SetDue(p.gid.clone(), Some(day.format("%Y-%m-%d").to_string())))
                    .width(Length::Fixed(34.0))
                    .height(Length::Fixed(28.0))
                    .padding([2, 5])
                    .style(move |_, st| button::Style {
                        background: if is_sel {
                            Some(Background::Color(pal.primary_bg))
                        } else if matches!(st, button::Status::Hovered) {
                            Some(Background::Color(pal.bg_hover))
                        } else {
                            None
                        },
                        text_color: fg,
                        border: Border { radius: 12.0.into(), width: if is_today && !is_sel { 1.0 } else { 0.0 }, color: pal.primary_bg },
                        shadow: Shadow::default(),
                        snap: true,
                    }),
            );
        }
        grid = grid.push(r);
    }

    let footer = row![
        Icon::Clock.view(16.0, pal.icon),
        space().width(20),
        Icon::Refresh.view(16.0, pal.icon),
        space::horizontal(),
        button(t(if ko { "지우기" } else { "Clear" }, ty::BODY, pal.text_weak, theme::regular()))
            .on_press(Message::SetDue(p.gid.clone(), None))
            .padding([4, 6])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
    ]
    .align_y(Alignment::Center);

    container(column![header, nav, grid, widgets::divider(pal.border), footer].spacing(14))
        .width(Length::Fixed(276.0))
        .padding(Padding { top: 14.0, bottom: 12.0, left: 20.0, right: 14.0 })
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border { radius: 4.0.into(), width: 1.0, color: pal.border },
            shadow: Shadow { color: pal.shadow, offset: Vector::new(0.0, 6.0), blur_radius: 12.0 },
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn month_shift() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        assert_eq!(shift_month(d, 1), NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        assert_eq!(shift_month(d, 2), NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
        assert_eq!(shift_month(d, -11), NaiveDate::from_ymd_opt(2025, 12, 1).unwrap());
    }
}

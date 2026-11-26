//! 날짜 선택 팝오버(웹 실측: 276 폭, 흰 배경 r4, 시작일·마감일·시각 선택, 일요일 시작 6주 격자).

use crate::dates;
use crate::icons::Icon;
use crate::theme::{self, ty};
use crate::widgets::{self, t};
use crate::{App, Message};
use chrono::{Datelike, Duration, NaiveDate};
use iced::widget::{button, column, container, row, space, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Row,
    Pane,
    /// 여러 개 선택 바의 달력 버튼
    Bulk,
    /// 태스크 패널 하위 작업 줄
    Subtask,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DuePicker {
    pub gid: String,
    pub month: NaiveDate,
    pub anchor: Anchor,
    /// true 면 시작일(start_on) 선택 중, false 면 마감일(due_on)
    pub picking_start: bool,
    /// 하단 시계 버튼으로 연 마감 시각 입력 줄
    pub show_time: bool,
    /// "HH:MM" 형식
    pub time_text: String,
}

pub fn first_of_month(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

pub fn shift_month(d: NaiveDate, by: i32) -> NaiveDate {
    let m0 = d.year() * 12 + d.month0() as i32 + by;
    NaiveDate::from_ymd_opt(m0.div_euclid(12), (m0.rem_euclid(12) + 1) as u32, 1).unwrap_or(d)
}

pub fn view<'a>(app: &'a App, p: &'a DuePicker, current_due: Option<&'a str>) -> Element<'a, Message> {
    view_full(app, p, None, current_due, None)
}

pub fn view_full<'a>(
    app: &'a App,
    p: &'a DuePicker,
    current_start: Option<&'a str>,
    current_due: Option<&'a str>,
    current_due_at: Option<&'a str>,
) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let today = dates::today();
    let sel_due = current_due_at.or(current_due).and_then(dates::parse);
    let sel_start = current_start.and_then(dates::parse);

    let box_style = move |active: bool| {
        move |_: &iced::Theme, st: button::Status| button::Style {
            background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg })),
            text_color: pal.text,
            border: Border {
                radius: 6.0.into(),
                width: if active { 2.0 } else { 1.0 },
                color: if active { pal.primary_bg } else { pal.border_strong },
            },
            shadow: Shadow::default(),
            snap: true,
        }
    };

    let start_btn: Element<Message> = if sel_start.is_some() || p.picking_start {
        button(match sel_start {
            Some(d) => t(dates::absolute(d, app.lang, today), ty::BODY, pal.text, theme::regular()),
            None => t(if ko { "시작일" } else { "Start date" }, ty::BODY, pal.text_disabled, theme::regular()),
        })
        .on_press(Message::DuePickerMode(true))
        .padding([8, 10])
        .width(Length::Fixed(112.0))
        .style(box_style(p.picking_start))
        .into()
    } else {
        button(row![Icon::Plus.view(12.0, pal.text_weak), t(if ko { "시작일" } else { "Start date" }, ty::BODY, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
            .on_press(Message::DuePickerMode(true))
            .padding([6, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
            .into()
    };

    let due_btn = button(match sel_due {
        Some(d) => t(dates::absolute(d, app.lang, today), ty::BODY, pal.text, theme::regular()),
        None => t(if ko { "마감일" } else { "Due date" }, ty::BODY, pal.text_disabled, theme::regular()),
    })
    .on_press(Message::DuePickerMode(false))
    .padding([8, 10])
    .width(Length::Fixed(116.0))
    .style(box_style(!p.picking_start));

    let header = row![start_btn, space::horizontal(), due_btn].align_y(Alignment::Center);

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
            let is_sel = sel_due == Some(day) || sel_start == Some(day);
            let in_range = matches!((sel_start, sel_due), (Some(s), Some(e)) if day > s && day < e);
            let is_today = day == today;
            let weekend = d == 0 || d == 6;
            let fg = if is_sel { Color::WHITE } else if in_month && !weekend { pal.text } else { pal.text_weak };
            let iso = day.format("%Y-%m-%d").to_string();
            let msg = if p.picking_start {
                Message::SetStartDate(p.gid.clone(), Some(iso))
            } else {
                Message::SetDue(p.gid.clone(), Some(iso))
            };
            r = r.push(
                button(container(t(day.day().to_string(), (12.0, 16.0), fg, if is_sel || is_today { theme::semibold() } else { theme::regular() })).center(Length::Fill))
                    .on_press(msg)
                    .width(Length::Fixed(34.0))
                    .height(Length::Fixed(28.0))
                    .padding([2, 5])
                    .style(move |_, st| button::Style {
                        background: if is_sel {
                            Some(Background::Color(pal.primary_bg))
                        } else if in_range {
                            Some(Background::Color(pal.selected_bg))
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

    let mut body = column![header, nav, grid].spacing(12);
    if p.show_time || current_due_at.is_some() {
        let presets = row![
            for_preset(pal, &p.gid, "09:00"),
            for_preset(pal, &p.gid, "12:00"),
            for_preset(pal, &p.gid, "15:00"),
            for_preset(pal, &p.gid, "18:00"),
        ]
        .spacing(4);
        let time_row = row![
            text_input("HH:MM", &p.time_text)
                .on_input(Message::DueTimeEdited)
                .on_submit(Message::DueTimeApply(p.gid.clone()))
                .size(12)
                .padding([4, 8])
                .width(Length::Fixed(74.0)),
            button(t(if ko { "적용" } else { "Set" }, ty::SMALL, Color::WHITE, theme::medium()))
                .on_press(Message::DueTimeApply(p.gid.clone()))
                .padding([4, 8])
                .style(widgets::primary_style(pal)),
            space::horizontal(),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        body = body.push(widgets::divider(pal.border)).push(column![time_row, presets].spacing(6));
    }

    let clock_active = p.show_time || current_due_at.is_some();
    let clear_msg = if p.picking_start {
        Message::SetStartDate(p.gid.clone(), None)
    } else {
        Message::SetDue(p.gid.clone(), None)
    };
    let footer = row![
        button(container(Icon::Clock.view(16.0, if clock_active { pal.primary_text } else { pal.icon })).center(Length::Fill))
            .on_press(Message::DuePickerToggleTime)
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 6.0, pal.icon)),
        space::horizontal(),
        button(t(if ko { "지우기" } else { "Clear" }, ty::BODY, pal.text_weak, theme::regular()))
            .on_press(clear_msg)
            .padding([4, 6])
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
    ]
    .align_y(Alignment::Center);

    container(body.push(widgets::divider(pal.border)).push(footer))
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

fn for_preset<'a>(pal: theme::Palette, gid: &str, hhmm: &'static str) -> Element<'a, Message> {
    let g = gid.to_string();
    button(t(hhmm, ty::SMALL, pal.text_weak, theme::regular()))
        .on_press(Message::DueTimePreset(g, hhmm))
        .padding([2, 6])
        .style(widgets::ghost_style(pal, 4.0, pal.text_weak))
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

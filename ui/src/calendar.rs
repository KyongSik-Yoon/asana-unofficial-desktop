//! 캘린더·대시보드 보기(웹 "Calendar"·"Dashboard" 탭을 앱 안에서). 받아 둔 목록의 마감일·섹션·담당자로 그린다(추가 호출 없음).

use crate::dates;
use crate::icons::Icon;
use crate::ipc::{TaskList, TaskRow};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, t};
use crate::{App, Message};
use chrono::{Datelike, Months, NaiveDate};
use iced::widget::{button, column, container, row, scrollable, space};
use iced::{Alignment, Background, Border, Element, Length, Padding};

fn l(app: &App, en: &'static str, k: &'static str) -> &'static str {
    if app.lang == crate::i18n::Lang::Ko { k } else { en }
}

fn due(t: &TaskRow) -> Option<NaiveDate> {
    t.due_on.as_deref().or(t.due_at.as_deref()).and_then(dates::parse)
}

/// 달의 첫날이 들어 있는 주의 일요일부터 6주(42칸)
pub fn month_cells(first: NaiveDate) -> Vec<NaiveDate> {
    let start = first - chrono::Duration::days(first.weekday().num_days_from_sunday() as i64);
    (0..42).map(|i| start + chrono::Duration::days(i)).collect()
}

pub fn view<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let first = app.calendar_month;
    let today = dates::today();
    let title = if ko { format!("{}년 {}월", first.year(), first.month()) } else { first.format("%B %Y").to_string() };
    let head = row![
        button(t(l(app, "Today", "오늘"), ty::SMALL, pal.text, theme::regular())).on_press(Message::CalMonth(0)).padding([4, 10]).style(widgets::secondary_style(pal)),
        widgets::icon_button(pal, Icon::ChevronLeft, 14.0, 28.0, Message::CalMonth(-1)),
        widgets::icon_button(pal, Icon::ChevronRight, 14.0, 28.0, Message::CalMonth(1)),
        t(title, ty::LARGE, pal.text, theme::medium()),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding(Padding { top: 0.0, bottom: 8.0, left: 24.0, right: 24.0 });
    let names: Vec<&str> = if ko { vec!["일", "월", "화", "수", "목", "금", "토"] } else { vec!["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] };
    let mut weekdays = row![].spacing(0);
    for n in names {
        weekdays = weekdays.push(container(t(n, ty::SMALL, pal.text_weak, theme::regular())).width(Length::FillPortion(1)).padding([4, 8]));
    }
    // 보기 설정(필터)을 따른다
    let tasks: Vec<&TaskRow> = crate::list::grouped(app, list).into_iter().flat_map(|(_, r)| r).collect();
    let cells = month_cells(first);
    let mut grid = column![].spacing(0);
    for week in cells.chunks(7) {
        let mut r = row![].spacing(0).height(Length::Fill);
        for &day in week {
            let in_month = day.month() == first.month();
            let mut col = column![container(t(day.day().to_string(), ty::SMALL, if day == today { iced::Color::WHITE } else if in_month { pal.text } else { pal.text_disabled }, theme::regular())).padding([0, 6]).style(move |_| container::Style {
                background: (day == today).then_some(Background::Color(pal.primary_bg)),
                border: Border { radius: 10.0.into(), ..Border::default() },
                ..Default::default()
            })]
            .spacing(2);
            let todays: Vec<&&TaskRow> = tasks.iter().filter(|t| due(t) == Some(day)).collect();
            for task in todays.iter().take(3) {
                let done = task.completed;
                col = col.push(
                    button(t(ellipsize(&task.name, 18), ty::SMALL, if done { pal.text_weak } else { pal.text }, theme::regular()))
                        .on_press(Message::OpenTask(task.gid.clone()))
                        .width(Length::Fill)
                        .padding([2, 6])
                        .style(move |_, st| button::Style {
                            background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg_medium })),
                            border: Border { radius: 4.0.into(), ..Border::default() },
                            ..Default::default()
                        }),
                );
            }
            if todays.len() > 3 {
                col = col.push(t(if ko { format!("{}개 더", todays.len() - 3) } else { format!("{} more", todays.len() - 3) }, ty::SMALL, pal.text_weak, theme::regular()));
            }
            r = r.push(container(col).width(Length::FillPortion(1)).height(Length::Fill).padding(4).style(move |_| container::Style {
                background: (!in_month).then_some(Background::Color(pal.bg_medium)),
                border: Border { width: 0.5, color: pal.border, ..Border::default() },
                ..Default::default()
            }));
        }
        grid = grid.push(r);
    }
    let undated = tasks.iter().filter(|t| due(t).is_none() && !t.completed).count();
    let foot = t(
        if ko { format!("마감일 없는 작업 {undated}개는 캘린더에 보이지 않습니다") } else { format!("{undated} tasks without a due date are not shown") },
        ty::SMALL,
        pal.text_weak,
        theme::regular(),
    );
    column![head, container(column![weekdays, grid.height(Length::Fill)]).padding(Padding { left: 24.0, right: 24.0, ..Padding::ZERO }).height(Length::Fill), container(foot).padding([6, 24])].into()
}

/// 대시보드: 미완료·완료·기한 지남·마감 없음 숫자, 섹션별·담당자별 미완료 막대
pub fn dashboard<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    let pal = app.pal;
    let today = dates::today();
    let all = &list.tasks;
    let open: Vec<&TaskRow> = all.iter().filter(|t| !t.completed).collect();
    let overdue = open.iter().filter(|t| due(t).is_some_and(|d| d < today)).count();
    let done = all.iter().filter(|t| t.completed).count();
    let no_due = open.iter().filter(|t| due(t).is_none()).count();
    let tile = |label: &'static str, n: usize, color: iced::Color| -> Element<'a, Message> {
        container(column![t(label, ty::SMALL, pal.text_weak, theme::regular()), t(n.to_string(), (32.0, 40.0), color, theme::medium())].spacing(4))
            .padding(16)
            .width(Length::FillPortion(1))
            .style(move |_| container::Style { border: Border { radius: 8.0.into(), width: 1.0, color: pal.border }, ..Default::default() })
            .into()
    };
    let tiles = row![
        tile(l(app, "Incomplete tasks", "미완료 작업"), open.len(), pal.text),
        tile(l(app, "Completed (last 7 days)", "완료(최근 7일)"), done, pal.success_text),
        tile(l(app, "Overdue tasks", "기한 지난 작업"), overdue, pal.danger_text),
        tile(l(app, "No due date", "마감일 없음"), no_due, pal.text_weak),
    ]
    .spacing(16);
    let bars = |title: &'static str, counts: Vec<(String, usize)>| -> Element<'a, Message> {
        let max = counts.iter().map(|c| c.1).max().unwrap_or(1).max(1);
        let mut col = column![t(title, ty::LARGE, pal.text, theme::medium())].spacing(8);
        for (name, n) in counts.into_iter().take(10) {
            let w = n as f32 / max as f32;
            col = col.push(
                row![
                    container(t(ellipsize(&name, 22), ty::SMALL, pal.text, theme::regular())).width(Length::Fixed(180.0)),
                    container(space()).width(Length::FillPortion(((w * 1000.0) as u16).max(1))).height(Length::Fixed(16.0)).style(move |_| container::Style {
                        background: Some(Background::Color(pal.primary_bg)),
                        border: Border { radius: 3.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
                    container(space()).width(Length::FillPortion((((1.0 - w) * 1000.0) as u16).max(1))),
                    container(t(n.to_string(), ty::SMALL, pal.text_weak, theme::regular())).width(Length::Fixed(40.0)).padding([0, 6]),
                ]
                .align_y(Alignment::Center),
            );
        }
        container(col).padding(16).width(Length::FillPortion(1)).style(move |_| container::Style { border: Border { radius: 8.0.into(), width: 1.0, color: pal.border }, ..Default::default() }).into()
    };
    let mut by_section: Vec<(String, usize)> = list.sections.iter().map(|s| (s.name.clone(), open.iter().filter(|t| t.section_gid.as_deref() == Some(s.gid.as_str())).count())).collect();
    by_section.retain(|x| x.1 > 0);
    let mut by_who: Vec<(String, usize)> = Vec::new();
    for t in &open {
        let n = t.assignee.as_ref().map(|a| a.name.clone()).unwrap_or_else(|| l(app, "Unassigned", "담당자 없음").to_string());
        match by_who.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => by_who.push((n, 1)),
        }
    }
    by_who.sort_by_key(|x| std::cmp::Reverse(x.1));
    let mut by_due: Vec<(String, usize)> = Vec::new();
    for t in &open {
        let (_, n) = crate::viewopts::date_bucket(due(t), today, app.lang == crate::i18n::Lang::Ko);
        let n = if n.is_empty() { l(app, "No due date", "마감일 없음").to_string() } else { n };
        match by_due.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => by_due.push((n, 1)),
        }
    }
    scrollable(
        column![
            tiles,
            row![bars(l(app, "Incomplete tasks by section", "섹션별 미완료"), by_section), bars(l(app, "Incomplete tasks by assignee", "담당자별 미완료"), by_who)].spacing(16),
            row![bars(l(app, "Incomplete tasks by due date", "마감일별 미완료"), by_due), space().width(Length::FillPortion(1))].spacing(16),
        ]
        .spacing(16)
        .padding(24),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_grid_starts_on_sunday() {
        let c = month_cells(NaiveDate::from_ymd_opt(2026, 11, 1).unwrap());
        assert_eq!(c.len(), 42);
        assert_eq!(c[0], NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(), "Nov 1 2026 is a Sunday");
        let d = month_cells(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        assert_eq!(d[0], NaiveDate::from_ymd_opt(2026, 11, 29).unwrap());
    }
}

pub fn shift(first: NaiveDate, dir: i32) -> NaiveDate {
    match dir {
        0 => dates::today().with_day(1).unwrap_or(first),
        d if d > 0 => first + Months::new(d as u32),
        d => first - Months::new((-d) as u32),
    }
}

/// 타임라인(웹 Timeline): 주 단위 머리글, 작업마다 시작일~마감일 막대(시작일 없으면 마감일 하루), 날짜 없는 작업은 아래 목록.
pub fn timeline<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    const DAY: f32 = 28.0;
    const DAYS: i64 = 42;
    const NAME_W: f32 = 260.0;
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let start = app.timeline_start;
    let today = dates::today();
    let head = row![
        button(t(l(app, "Today", "오늘"), ty::SMALL, pal.text, theme::regular())).on_press(Message::TimelineShift(0)).padding([4, 10]).style(widgets::secondary_style(pal)),
        widgets::icon_button(pal, Icon::ChevronLeft, 14.0, 28.0, Message::TimelineShift(-1)),
        widgets::icon_button(pal, Icon::ChevronRight, 14.0, 28.0, Message::TimelineShift(1)),
        t(if ko { format!("{}년 {}월", start.year(), start.month()) } else { start.format("%B %Y").to_string() }, ty::LARGE, pal.text, theme::medium()),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding(Padding { top: 0.0, bottom: 8.0, left: 24.0, right: 24.0 });
    // 날짜 머리글(주 시작마다 "11/22")
    let mut days = row![container(space()).width(Length::Fixed(NAME_W))].spacing(0);
    for i in 0..DAYS {
        let d = start + chrono::Duration::days(i);
        let label = if d.weekday().num_days_from_sunday() == 0 { format!("{}/{}", d.month(), d.day()) } else { String::new() };
        days = days.push(container(t(label, ty::SMALL, if d == today { pal.primary_text } else { pal.text_weak }, theme::regular())).width(Length::Fixed(DAY)).padding([2, 2]));
    }
    let tasks: Vec<&TaskRow> = crate::list::grouped(app, list).into_iter().flat_map(|(_, r)| r).collect();
    let mut rows = column![].spacing(2);
    let mut unscheduled = Vec::new();
    for task in &tasks {
        let end = due(task);
        let begin = task.start_on.as_deref().and_then(dates::parse).or(end);
        let (Some(b), Some(e)) = (begin, end.or(begin)) else {
            unscheduled.push(*task);
            continue;
        };
        let from = (b - start).num_days().clamp(0, DAYS);
        let to = ((e - start).num_days() + 1).clamp(0, DAYS);
        let mut r = row![container(t(ellipsize(&task.name, 30), ty::SMALL, pal.text, theme::regular())).width(Length::Fixed(NAME_W)).padding([4, 8])].align_y(Alignment::Center);
        if to > from {
            r = r.push(space().width(Length::Fixed(from as f32 * DAY)));
            let done = task.completed;
            r = r.push(
                button(t(ellipsize(&task.name, ((to - from) as usize * 3).max(2)), ty::SMALL, iced::Color::WHITE, theme::regular()))
                    .on_press(Message::OpenTask(task.gid.clone()))
                    .width(Length::Fixed((to - from) as f32 * DAY))
                    .height(Length::Fixed(22.0))
                    .padding([2, 6])
                    .style(move |_, st| button::Style {
                        background: Some(Background::Color(if done { pal.text_disabled } else if matches!(st, button::Status::Hovered) { pal.primary_bg_hover } else { pal.primary_bg })),
                        border: Border { radius: 4.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
            );
        } else {
            // 보이는 기간 밖(← 이전, → 이후)
            let before = e < start;
            r = r.push(t(if before { "←" } else { "→" }, ty::SMALL, pal.text_weak, theme::regular()));
        }
        rows = rows.push(r.height(Length::Fixed(26.0)));
    }
    let mut col = column![days, widgets::divider(pal.border), rows].spacing(4);
    if !unscheduled.is_empty() {
        col = col.push(space().height(12)).push(t(if ko { format!("날짜 없음 ({})", unscheduled.len()) } else { format!("Unscheduled ({})", unscheduled.len()) }, ty::BODY, pal.text, theme::medium()));
        for task in unscheduled.into_iter().take(50) {
            col = col.push(
                button(t(ellipsize(&task.name, 60), ty::SMALL, pal.text, theme::regular()))
                    .on_press(Message::OpenTask(task.gid.clone()))
                    .padding([3, 8])
                    .style(widgets::ghost_style(pal, 4.0, pal.text)),
            );
        }
    }
    column![head, scrollable(container(col).padding(Padding { left: 24.0, right: 24.0, bottom: 40.0, ..Padding::ZERO })).direction(scrollable::Direction::Both { vertical: Default::default(), horizontal: Default::default() }).height(Length::Fill)].into()
}

/// 타임라인 시작(일요일): 0 = 이번 주 한 주 전부터, ±1 = 2주씩
pub fn timeline_shift(start: NaiveDate, dir: i32) -> NaiveDate {
    let this_week = dates::today() - chrono::Duration::days(dates::today().weekday().num_days_from_sunday() as i64);
    match dir {
        0 => this_week - chrono::Duration::days(7),
        d => start + chrono::Duration::days(14 * d as i64),
    }
}

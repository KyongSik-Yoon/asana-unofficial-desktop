//! 캘린더(주간·월간 + No date 사이드바 + 기간 막대) · 대시보드(KPI·완료비율·시계열·분포) · 타임라인(섹션 트리·오늘 선·줌·No date 패널).

use crate::dates;
use crate::icons::Icon;
use crate::ipc::{TaskList, TaskRow};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, t};
use crate::{App, Message};
use chrono::{Datelike, Duration, Months, NaiveDate};
use iced::widget::{button, column, container, row, scrollable, space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

fn l(app: &App, en: &'static str, k: &'static str) -> &'static str {
    if app.lang == crate::i18n::Lang::Ko { k } else { en }
}

fn due(t: &TaskRow) -> Option<NaiveDate> {
    t.due_at.as_deref().or(t.due_on.as_deref()).and_then(dates::parse)
}

fn spans_day(t: &TaskRow, day: NaiveDate) -> bool {
    let e = due(t);
    let s = t.start_on.as_deref().and_then(dates::parse);
    match (s, e) {
        (Some(a), Some(b)) => day >= a && day <= b,
        (None, Some(b)) => day == b,
        (Some(a), None) => day == a,
        (None, None) => false,
    }
}

/// 달의 첫날이 들어 있는 주의 일요일부터 6주(42칸)
pub fn month_cells(first: NaiveDate) -> Vec<NaiveDate> {
    let start = first - Duration::days(first.weekday().num_days_from_sunday() as i64);
    (0..42).map(|i| start + Duration::days(i)).collect()
}

pub fn week_start(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_sunday() as i64)
}

/// 알약 안에서 제목 글자가 아닌 부분의 폭: 알약 좌우 여백 12 + 테두리 2 + 상태 표시 14 + 간격 4 = 32, 여기에 칸 안쪽 여백을 더한다.
const WEEK_PILL_CHROME: f32 = 32.0 + 16.0;
const MONTH_PILL_CHROME: f32 = 32.0 + 8.0;

/// 칸 폭에 들어가는 알약 제목 글자 수(12px 글자: 라틴 소문자 평균 6.0px, 한글 10.8px = 1.7글자 → 글자당 6.5px).
/// 대문자만 있는 제목처럼 평균보다 넓으면 알약이 잘라 준다(`clip`).
fn pill_chars(col_w: f32, chrome: f32) -> usize {
    (((col_w - chrome) / 6.5).floor().max(4.0) as usize).min(80)
}

fn task_pill<'a>(app: &'a App, task: &'a TaskRow, max_chars: usize) -> Element<'a, Message> {
    let pal = app.pal;
    let done = task.completed;
    let accent = task.projects.first().and_then(|p| p.color.as_deref());
    let bg = if done { pal.bg_medium } else { pal.card_bg };
    let border_c = accent.map(|c| theme::project_swatch(Some(c))).unwrap_or(pal.border_strong);
    button(
        row![
            crate::list::status_mark(app, task, 14.0),
            t(ellipsize(&task.name, max_chars), ty::SMALL, if done { pal.text_weak } else { pal.text }, theme::regular()),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenTask(task.gid.clone()))
    .width(Length::Fill)
    .padding([3, 6])
    .clip(true)
    .style(move |_, st| button::Style {
        background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { bg })),
        border: Border { radius: 4.0.into(), width: 1.0, color: border_c },
        ..Default::default()
    })
    .into()
}

pub fn view<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let today = dates::today();
    let tasks: Vec<&TaskRow> = crate::list::grouped(app, list).into_iter().flat_map(|(_, r)| r).collect();
    let undated: Vec<&TaskRow> = tasks.iter().copied().filter(|t| due(t).is_none() && t.start_on.is_none() && !t.completed).collect();

    let anchor = if app.cal_week_mode { app.cal_week_start } else { app.calendar_month };
    let title = if ko { format!("{}년 {}월", anchor.year(), anchor.month()) } else { anchor.format("%B %Y").to_string() };
    let prev_msg = if app.cal_week_mode { Message::CalWeekShift(-1) } else { Message::CalMonth(-1) };
    let next_msg = if app.cal_week_mode { Message::CalWeekShift(1) } else { Message::CalMonth(1) };
    let today_msg = if app.cal_week_mode { Message::CalWeekShift(0) } else { Message::CalMonth(0) };

    let mode_btn = |label: &'static str, active: bool, week: bool| -> Element<'a, Message> {
        button(t(label, ty::SMALL, if active { pal.selected_text } else { pal.text_weak }, theme::medium()))
            .on_press(Message::CalToggleWeek(week))
            .padding([4, 10])
            .style(move |_, st| button::Style {
                background: if active {
                    Some(Background::Color(pal.selected_bg))
                } else if matches!(st, button::Status::Hovered) {
                    Some(Background::Color(pal.bg_hover))
                } else {
                    None
                },
                border: Border { radius: 6.0.into(), width: if active { 0.0 } else { 1.0 }, color: pal.border },
                ..Default::default()
            })
            .into()
    };

    let prev_tip = if app.cal_week_mode { l(app, "Previous week", "이전 주") } else { l(app, "Previous month", "이전 달") };
    let next_tip = if app.cal_week_mode { l(app, "Next week", "다음 주") } else { l(app, "Next month", "다음 달") };
    let head = row![
        widgets::tip_top(pal, widgets::icon_button(pal, Icon::ChevronLeft, 14.0, 28.0, prev_msg), prev_tip),
        button(t(l(app, "Today", "오늘"), ty::SMALL, pal.text, theme::regular())).on_press(today_msg).padding([4, 10]).style(widgets::secondary_style(pal)),
        widgets::tip_top(pal, widgets::icon_button(pal, Icon::ChevronRight, 14.0, 28.0, next_msg), next_tip),
        t(title, ty::LARGE, pal.text, theme::medium()),
        space::horizontal(),
        button(t(if ko { format!("날짜 없음 ({})", undated.len()) } else { format!("No date ({})", undated.len()) }, ty::SMALL, if app.cal_show_undated { pal.primary_text } else { pal.text_weak }, theme::regular()))
            .on_press(Message::CalToggleUndated)
            .padding([4, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
        mode_btn(l(app, "Weeks", "주"), app.cal_week_mode, true),
        mode_btn(l(app, "Month", "월"), !app.cal_week_mode, false),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding(Padding { top: 0.0, bottom: 8.0, left: 24.0, right: 24.0 });

    let names: [&str; 7] = if ko { ["일", "월", "화", "수", "목", "금", "토"] } else { ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] };

    // 달력 본문 폭(좌우 여백 24, 열려 있으면 "날짜 없음" 옆칸 281 제외). 알약 제목 예산은 칸 폭에서 구한다:
    // 고정 글자 수로는 폭이 절반인 주말 칸이나 상세 패널이 열린 화면에서 제목이 알약 밖으로 넘친다.
    let body_w = crate::list::avail_table_width(app) - 24.0 - if app.cal_show_undated { 281.0 } else { 0.0 };

    let cal_body: Element<Message> = if app.cal_week_mode {
        // 웹 기본 Calendar: 7일 주간 뷰(요일·날짜 머리글 + "+ Add task" + 카드 목록)
        let mut cols = row![].spacing(0).height(Length::Fill);
        for i in 0..7i64 {
            let day = app.cal_week_start + Duration::days(i);
            let is_today = day == today;
            let day_badge = container(t(day.day().to_string(), (14.0, 20.0), if is_today { Color::WHITE } else { pal.text }, theme::medium()))
                .padding([2, 8])
                .style(move |_| container::Style {
                    background: is_today.then_some(Background::Color(pal.primary_bg)),
                    border: Border { radius: 6.0.into(), ..Border::default() },
                    ..Default::default()
                });
            let day_head = column![
                t(names[i as usize], ty::SMALL, pal.text_weak, theme::regular()),
                day_badge,
            ]
            .spacing(4)
            .padding([8, 10]);

            let mut items = column![
                button(row![Icon::Plus.view(12.0, pal.text_weak), t(app.s.add_task, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center))
                    .on_press(Message::CalAddOnDay(day))
                    .width(Length::Fill)
                    .padding([6, 8])
                    .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
            ]
            .spacing(6)
            .padding(8);
            let weekend = i == 0 || i == 6;
            let max_chars = pill_chars(body_w * if weekend { 1.0 } else { 2.0 } / 12.0, WEEK_PILL_CHROME);
            for task in tasks.iter().filter(|t| spans_day(t, day)) {
                items = items.push(task_pill(app, task, max_chars));
            }
            cols = cols.push(
                container(column![day_head, widgets::divider(pal.border), scrollable(items).height(Length::Fill).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(pal))])
                    .width(Length::FillPortion(if weekend { 1 } else { 2 }))
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: weekend.then_some(Background::Color(pal.bg_medium)),
                        border: Border { width: 0.5, color: pal.border, ..Border::default() },
                        ..Default::default()
                    }),
            );
        }
        cols.into()
    } else {
        let mut weekdays = row![].spacing(0);
        for n in names {
            weekdays = weekdays.push(container(t(n, ty::SMALL, pal.text_weak, theme::regular())).width(Length::FillPortion(1)).padding([4, 8]));
        }
        let cells = month_cells(app.calendar_month);
        let mut grid = column![].spacing(0);
        for week in cells.chunks(7) {
            let mut r = row![].spacing(0).height(Length::Fill);
            for &day in week {
                let in_month = day.month() == app.calendar_month.month();
                let mut col = column![row![
                    container(t(day.day().to_string(), ty::SMALL, if day == today { Color::WHITE } else if in_month { pal.text } else { pal.text_disabled }, theme::regular()))
                        .padding([0, 6])
                        .style(move |_| container::Style {
                            background: (day == today).then_some(Background::Color(pal.primary_bg)),
                            border: Border { radius: 10.0.into(), ..Border::default() },
                            ..Default::default()
                        }),
                    space::horizontal(),
                    widgets::icon_button(pal, Icon::Plus, 10.0, 18.0, Message::CalAddOnDay(day)),
                ]
                .align_y(Alignment::Center)]
                .spacing(2);
                let todays: Vec<&&TaskRow> = tasks.iter().filter(|t| spans_day(t, day)).collect();
                let max_chars = pill_chars(body_w / 7.0, MONTH_PILL_CHROME);
                for task in todays.iter().take(3) {
                    col = col.push(task_pill(app, task, max_chars));
                }
                if todays.len() > 3 {
                    let more_open = app.cal_more_day == Some(day);
                    let more_btn = button(t(if ko { format!("+{}개 더", todays.len() - 3) } else { format!("+{} more", todays.len() - 3) }, ty::SMALL, pal.primary_text, theme::regular()))
                        .on_press(Message::CalMoreDay(if more_open { None } else { Some(day) }))
                        .padding([1, 4])
                        .style(widgets::ghost_style(pal, 4.0, pal.primary_text));
                    let popup = more_open.then(|| {
                        let mut list_col = column![t(dates::absolute(day, app.lang, today), ty::SMALL, pal.text_weak, theme::medium())].spacing(4).padding(8);
                        for task in &todays {
                            list_col = list_col.push(task_pill(app, task, 28));
                        }
                        container(scrollable(list_col).height(Length::Shrink)).max_height(260.0).width(Length::Fixed(240.0)).style(widgets::menu_style(pal)).into()
                    });
                    col = col.push(crate::popover::popover(more_btn, popup, Message::CalMoreDay(None)));
                }
                r = r.push(container(col).width(Length::FillPortion(1)).height(Length::Fill).padding(4).style(move |_| container::Style {
                    background: (!in_month).then_some(Background::Color(pal.bg_medium)),
                    border: Border { width: 0.5, color: pal.border, ..Border::default() },
                    ..Default::default()
                }));
            }
            grid = grid.push(r);
        }
        column![weekdays, grid.height(Length::Fill)].into()
    };

    let main_area: Element<Message> = if app.cal_show_undated {
        row![
            container(cal_body).width(Length::Fill).height(Length::Fill),
            widgets::vline(pal.border, 10_000.0),
            undated_sidebar(app, &undated, Message::CalToggleUndated),
        ]
        .height(Length::Fill)
        .into()
    } else {
        container(cal_body).width(Length::Fill).height(Length::Fill).into()
    };

    column![head, container(main_area).padding(Padding { left: 24.0, right: 24.0, bottom: 12.0, ..Padding::ZERO }).height(Length::Fill)].into()
}

fn undated_sidebar<'a>(app: &'a App, undated: &[&'a TaskRow], close_msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let head = row![
        t(if ko { format!("날짜 없음 ({})", undated.len()) } else { format!("No date ({})", undated.len()) }, ty::BODY, pal.text, theme::medium()),
        space::horizontal(),
        widgets::icon_button(pal, Icon::ClosePane, 14.0, 24.0, close_msg),
    ]
    .align_y(Alignment::Center)
    .padding([10, 12]);
    let mut col = column![].spacing(6).padding([8, 12]);
    for task in undated.iter().take(80) {
        let av: Element<Message> = match &task.assignee {
            Some(a) => app.avatar(&a.gid, &a.name, a.photo.as_deref(), 20.0),
            None => space().width(0).into(),
        };
        col = col.push(
            button(
                row![
                    crate::list::status_mark(app, task, 14.0),
                    t(ellipsize(&task.name, 26), ty::SMALL, pal.text, theme::regular()),
                    space::horizontal(),
                    av,
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::OpenTask(task.gid.clone()))
            .width(Length::Fill)
            .padding([6, 8])
            .style(move |_, st| button::Style {
                background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.card_bg })),
                border: Border { radius: 6.0.into(), width: 1.0, color: pal.border },
                ..Default::default()
            }),
        );
    }
    if undated.len() > 80 {
        let rem = undated.len() - 80;
        col = col.push(
            container(t(if ko { format!("+{rem}개 더") } else { format!("+{rem} more") }, ty::SMALL, pal.text_weak, theme::regular()))
                .center_x(Length::Fill)
                .padding([6, 0]),
        );
    }
    container(column![head, widgets::divider(pal.border), scrollable(col).height(Length::Fill).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(pal))])
        .width(Length::Fixed(280.0))
        .height(Length::Fill)
        .into()
}

/// 대시보드: 필터 반영 + 전체 KPI 4개 + 완료 비율 카드 + 최근 14일 완료 추이 + 섹션/담당자/프로젝트별 막대
pub fn dashboard<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let today = dates::today();
    let all = &list.tasks;
    let open: Vec<&TaskRow> = all.iter().filter(|t| !t.completed).collect();
    let overdue = open.iter().filter(|t| due(t).is_some_and(|d| d < today)).count();
    let done = all.iter().filter(|t| t.completed).count();
    let total = all.len();

    let tile = |label: &'static str, n: usize, sub: &'static str, color: Color| -> Element<'a, Message> {
        container(
            column![
                t(label, ty::BODY, pal.text, theme::medium()),
                container(t(n.to_string(), (36.0, 44.0), color, theme::medium())).center_x(Length::Fill).padding([12, 0]),
                container(t(sub, ty::SMALL, pal.text_weak, theme::regular())).center_x(Length::Fill),
            ]
            .spacing(4),
        )
        .padding(16)
        .width(Length::FillPortion(1))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
            ..Default::default()
        })
        .into()
    };
    let tiles = row![
        tile(l(app, "Total completed tasks", "완료한 작업"), done, l(app, "Completed", "완료됨"), pal.text),
        tile(l(app, "Total incomplete tasks", "미완료 작업"), open.len(), l(app, "Incomplete", "미완료"), pal.text),
        tile(l(app, "Total overdue tasks", "기한 지난 작업"), overdue, l(app, "Overdue", "기한 지남"), if overdue > 0 { pal.danger_text } else { pal.text }),
        tile(l(app, "Total tasks", "전체 작업"), total, l(app, "All loaded tasks", "전체"), pal.text),
    ]
    .spacing(16);

    // 완료 비율 카드(도넛 차트 대체 시각 비율 바)
    let done_pct = if total > 0 { (done as f32 / total as f32 * 100.0).round() as usize } else { 0 };
    let ratio_card = {
        let done_p = ((done * 1000) / total.max(1)).max(if done > 0 { 1 } else { 0 }) as u16;
        let open_p = ((open.len() * 1000) / total.max(1)).max(if !open.is_empty() { 1 } else { 0 }) as u16;
        let mut bar = row![].height(Length::Fixed(24.0)).width(Length::Fill);
        if done_p > 0 {
            bar = bar.push(container(space()).width(Length::FillPortion(done_p)).height(Length::Fill).style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(0xa9, 0x9b, 0xf2))),
                border: Border { radius: 4.0.into(), ..Border::default() },
                ..Default::default()
            }));
        }
        if open_p > 0 {
            bar = bar.push(container(space()).width(Length::FillPortion(open_p)).height(Length::Fill).style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(0xb4, 0xdc, 0x78))),
                border: Border { radius: 4.0.into(), ..Border::default() },
                ..Default::default()
            }));
        }
        container(
            column![
                t(l(app, "Total tasks by completion status", "완료 상태별 작업"), ty::LARGE, pal.text, theme::medium()),
                space().height(12),
                row![
                    t(format!("{done_pct}%"), (28.0, 34.0), pal.text, theme::semibold()),
                    t(if ko { format!("완료 ({done}/{total})") } else { format!("completed ({done}/{total})") }, ty::BODY, pal.text_weak, theme::regular()),
                ]
                .spacing(10)
                .align_y(Alignment::End),
                bar,
                row![
                    row![widgets::swatch(Some("light-purple"), 10.0, 2.0), t(if ko { format!("완료 {done}") } else { format!("Completed {done}") }, ty::SMALL, pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center),
                    row![widgets::swatch(Some("light-green"), 10.0, 2.0), t(if ko { format!("미완료 {}", open.len()) } else { format!("Incomplete {}", open.len()) }, ty::SMALL, pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center),
                ]
                .spacing(16),
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::FillPortion(1))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
            ..Default::default()
        })
    };

    // 최근 14일 일별 완료 추이
    let trend_card = {
        let mut days: Vec<(NaiveDate, usize)> = (0..14).rev().map(|i| (today - Duration::days(i), 0)).collect();
        for task in all.iter().filter(|t| t.completed) {
            if let Some(cd) = task.completed_at.as_deref().and_then(dates::parse)
                && let Some(slot) = days.iter_mut().find(|(d, _)| *d == cd)
            {
                slot.1 += 1;
            }
        }
        let max_d = days.iter().map(|x| x.1).max().unwrap_or(1).max(1);
        let mut cols = row![].spacing(6).align_y(Alignment::End).height(Length::Fixed(120.0));
        for (d, cnt) in days {
            let h = (cnt as f32 / max_d as f32 * 84.0).max(if cnt > 0 { 6.0 } else { 2.0 });
            cols = cols.push(
                column![
                    t(if cnt > 0 { cnt.to_string() } else { String::new() }, ty::SMALL, pal.text_weak, theme::regular()),
                    container(space()).width(Length::Fixed(18.0)).height(Length::Fixed(h)).style(move |_| container::Style {
                        background: Some(Background::Color(if cnt > 0 { Color::from_rgb8(0xa9, 0x9b, 0xf2) } else { pal.bg_medium })),
                        border: Border { radius: 3.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
                    t(format!("{}/{}", d.month(), d.day()), (10.0, 14.0), pal.text_weak, theme::regular()),
                ]
                .spacing(4)
                .align_x(Alignment::Center)
                .width(Length::FillPortion(1)),
            );
        }
        container(column![t(l(app, "Task completion over time (14 days)", "일별 작업 완료 추이 (최근 14일)"), ty::LARGE, pal.text, theme::medium()), cols].spacing(12))
            .padding(16)
            .width(Length::FillPortion(1))
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.card_bg)),
                border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
                ..Default::default()
            })
    };

    let bars = |title: &'static str, counts: Vec<(String, usize)>| -> Element<'a, Message> {
        let max = counts.iter().map(|c| c.1).max().unwrap_or(1).max(1);
        let mut col = column![t(title, ty::LARGE, pal.text, theme::medium())].spacing(8);
        for (name, n) in counts.into_iter().take(10) {
            let w = n as f32 / max as f32;
            col = col.push(
                row![
                    container(t(ellipsize(&name, 22), ty::SMALL, pal.text, theme::regular())).width(Length::Fixed(180.0)),
                    container(space()).width(Length::FillPortion(((w * 1000.0) as u16).max(1))).height(Length::Fixed(16.0)).style(move |_| container::Style {
                        background: Some(Background::Color(Color::from_rgb8(0xa9, 0x9b, 0xf2))),
                        border: Border { radius: 3.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
                    container(space()).width(Length::FillPortion((((1.0 - w) * 1000.0) as u16).max(1))),
                    container(t(n.to_string(), ty::SMALL, pal.text_weak, theme::regular())).width(Length::Fixed(40.0)).padding([0, 6]),
                ]
                .align_y(Alignment::Center),
            );
        }
        container(col).padding(16).width(Length::FillPortion(1)).style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
            ..Default::default()
        }).into()
    };

    let filtered_open: Vec<&TaskRow> = crate::list::grouped(app, list).into_iter().flat_map(|(_, r)| r).filter(|t| !t.completed).collect();
    let mut by_section: Vec<(String, usize)> = list.sections.iter().map(|s| (s.name.clone(), filtered_open.iter().filter(|t| t.section_gid.as_deref() == Some(s.gid.as_str())).count())).collect();
    by_section.retain(|x| x.1 > 0);
    let mut by_who: Vec<(String, usize)> = Vec::new();
    for t in &filtered_open {
        let n = t.assignee.as_ref().map(|a| a.name.clone()).unwrap_or_else(|| l(app, "Unassigned", "담당자 없음").to_string());
        match by_who.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => by_who.push((n, 1)),
        }
    }
    by_who.sort_by_key(|x| std::cmp::Reverse(x.1));
    let mut by_proj: Vec<(String, usize)> = Vec::new();
    for t in &filtered_open {
        let n = t.projects.first().or_else(|| t.parent_projects.first()).map(|p| p.name.clone()).unwrap_or_else(|| l(app, "No project", "프로젝트 없음").to_string());
        match by_proj.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => by_proj.push((n, 1)),
        }
    }
    by_proj.sort_by_key(|x| std::cmp::Reverse(x.1));

    scrollable(
        column![
            tiles,
            row![bars(l(app, "Incomplete tasks by section", "섹션별 미완료"), by_section), ratio_card].spacing(16),
            row![bars(l(app, "Incomplete tasks by assignee", "담당자별 미완료"), by_who), trend_card].spacing(16),
            row![bars(l(app, "Incomplete tasks by project", "프로젝트별 미완료"), by_proj), space().width(Length::FillPortion(1))].spacing(16),
        ]
        .spacing(16)
        .padding(24),
    )
    .height(Length::Fill)
    .direction(crate::shell::thin_scrollbar())
    .style(crate::shell::scroll_style(pal))
    .into()
}

pub fn shift(first: NaiveDate, dir: i32) -> NaiveDate {
    match dir {
        0 => dates::today().with_day(1).unwrap_or(first),
        d if d > 0 => first + Months::new(d as u32),
        d => first - Months::new((-d) as u32),
    }
}

/// 타임라인(웹 Timeline): 좌측 섹션 트리(접기/펼치기), 오늘 파란 선, Weeks -/+ 줌, 우측 No date 접이식 패널.
pub fn timeline<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    let day_w: f32 = match app.timeline_zoom {
        z if z < 0 => 18.0,
        z if z > 0 => 42.0,
        _ => 28.0,
    };
    let days_n: i64 = match app.timeline_zoom {
        z if z < 0 => 70,
        z if z > 0 => 28,
        _ => 42,
    };
    const NAME_W: f32 = 240.0;
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let start = app.timeline_start;
    let today = dates::today();

    let groups = crate::list::grouped(app, list);
    let mut undated: Vec<&TaskRow> = Vec::new();
    for (_, rows) in &groups {
        for task in rows {
            if due(task).is_none() && task.start_on.is_none() {
                undated.push(task);
            }
        }
    }

    let head = row![
        widgets::tip_top(pal, widgets::icon_button(pal, Icon::ChevronLeft, 14.0, 28.0, Message::TimelineShift(-1)), l(app, "Previous period", "이전 기간")),
        button(t(l(app, "Today", "오늘"), ty::SMALL, pal.text, theme::regular())).on_press(Message::TimelineShift(0)).padding([4, 10]).style(widgets::secondary_style(pal)),
        widgets::tip_top(pal, widgets::icon_button(pal, Icon::ChevronRight, 14.0, 28.0, Message::TimelineShift(1)), l(app, "Next period", "다음 기간")),
        t(if ko { format!("{}년 {}월", start.year(), start.month()) } else { start.format("%B %Y").to_string() }, ty::LARGE, pal.text, theme::medium()),
        space::horizontal(),
        button(t(if ko { format!("날짜 없음 ({})", undated.len()) } else { format!("No date ({})", undated.len()) }, ty::SMALL, if app.timeline_show_undated { pal.primary_text } else { pal.text_weak }, theme::regular()))
            .on_press(Message::TimelineToggleUndated)
            .padding([4, 8])
            .style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
        t(l(app, "Weeks", "주"), ty::SMALL, pal.text_weak, theme::regular()),
        widgets::tip_top(
            pal,
            button(container(t("−", (14.0, 16.0), pal.icon, theme::medium())).center(Length::Fill))
                .on_press(Message::TimelineZoom(-1))
                .padding(0)
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .style(widgets::ghost_style(pal, 6.0, pal.icon)),
            l(app, "Zoom out", "축소"),
        ),
        widgets::tip_top(pal, widgets::icon_button(pal, Icon::Plus, 12.0, 24.0, Message::TimelineZoom(1)), l(app, "Zoom in", "확대")),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding(Padding { top: 0.0, bottom: 8.0, left: 24.0, right: 24.0 });

    let mut days = row![container(space()).width(Length::Fixed(NAME_W))].spacing(0);
    for i in 0..days_n {
        let d = start + Duration::days(i);
        let label = if d.weekday().num_days_from_sunday() == 0 { format!("{}/{}", d.month(), d.day()) } else { String::new() };
        let is_today = d == today;
        days = days.push(
            container(t(label, ty::SMALL, if is_today { Color::WHITE } else { pal.text_weak }, theme::regular()))
                .width(Length::Fixed(day_w))
                .padding([2, 2])
                .style(move |_| container::Style {
                    background: is_today.then_some(Background::Color(pal.primary_bg)),
                    border: Border { radius: if is_today { 4.0 } else { 0.0 }.into(), ..Border::default() },
                    ..Default::default()
                }),
        );
    }

    let mut rows = column![].spacing(2);
    for (sec, sec_tasks) in &groups {
        let collapsed = app.collapsed.contains(&sec.gid);
        if sec.gid != crate::list::NO_SECTION {
            rows = rows.push(
                button(
                    row![
                        (if collapsed { Icon::TriangleRight } else { Icon::Triangle }).view(14.0, pal.text_weak),
                        t(ellipsize(&sec.name, 26), ty::BODY, pal.text, theme::medium()),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ToggleSection(sec.gid.clone()))
                .width(Length::Fixed(NAME_W))
                .padding([6, 8])
                .style(widgets::ghost_style(pal, 4.0, pal.text)),
            );
        }
        if collapsed {
            continue;
        }
        for task in sec_tasks {
            let end = due(task);
            let begin = task.start_on.as_deref().and_then(dates::parse).or(end);
            let (Some(b), Some(e)) = (begin, end.or(begin)) else {
                continue;
            };
            let from = (b - start).num_days().clamp(0, days_n);
            let to = ((e - start).num_days() + 1).clamp(0, days_n);
            let mut r = row![
                button(t(ellipsize(&task.name, 26), ty::SMALL, pal.text, theme::regular()))
                    .on_press(Message::OpenTask(task.gid.clone()))
                    .width(Length::Fixed(NAME_W))
                    .padding([4, 16])
                    .style(widgets::ghost_style(pal, 4.0, pal.text)),
            ]
            .align_y(Alignment::Center);
            if to > from {
                r = r.push(space().width(Length::Fixed(from as f32 * day_w)));
                let done = task.completed;
                r = r.push(
                    button(t(ellipsize(&task.name, ((to - from) as usize * 3).max(2)), ty::SMALL, Color::WHITE, theme::regular()))
                        .on_press(Message::OpenTask(task.gid.clone()))
                        .width(Length::Fixed((to - from) as f32 * day_w))
                        .height(Length::Fixed(22.0))
                        .padding([2, 6])
                        .style(move |_, st| button::Style {
                            background: Some(Background::Color(if done { pal.text_disabled } else if matches!(st, button::Status::Hovered) { pal.primary_bg_hover } else { pal.primary_bg })),
                            border: Border { radius: 4.0.into(), ..Border::default() },
                            ..Default::default()
                        }),
                );
            } else {
                let before = e < start;
                r = r.push(t(if before { "←" } else { "→" }, ty::SMALL, pal.text_weak, theme::regular()));
            }
            rows = rows.push(r.height(Length::Fixed(28.0)));
        }
    }

    // 오늘 파란 세로선 오버레이
    let today_idx = (today - start).num_days();
    let grid_content: Element<Message> = if today_idx >= 0 && today_idx < days_n {
        let offset = NAME_W + today_idx as f32 * day_w + day_w / 2.0;
        iced::widget::stack![
            column![days, widgets::divider(pal.border), rows].spacing(4),
            row![space().width(Length::Fixed(offset)), container(space()).width(Length::Fixed(2.0)).height(Length::Fill).style(move |_| container::Style {
                background: Some(Background::Color(Color { a: 0.45, ..pal.primary_bg })),
                ..Default::default()
            })],
        ]
        .into()
    } else {
        column![days, widgets::divider(pal.border), rows].spacing(4).into()
    };

    let timeline_scroll = scrollable(container(grid_content).padding(Padding { left: 24.0, right: 24.0, bottom: 40.0, ..Padding::ZERO }))
        .direction(scrollable::Direction::Both { vertical: Default::default(), horizontal: Default::default() })
        .width(Length::Fill)
        .height(Length::Fill);

    let main_area: Element<Message> = if app.timeline_show_undated && !undated.is_empty() {
        row![timeline_scroll, widgets::vline(pal.border, 10_000.0), undated_sidebar(app, &undated, Message::TimelineToggleUndated)].height(Length::Fill).into()
    } else {
        timeline_scroll.into()
    };

    column![head, main_area].into()
}

/// 타임라인 시작(일요일): 0 = 이번 주 한 주 전부터, ±1 = 2주씩
pub fn timeline_shift(start: NaiveDate, dir: i32) -> NaiveDate {
    let this_week = week_start(dates::today());
    match dir {
        0 => this_week - Duration::days(7),
        d => start + Duration::days(14 * d as i64),
    }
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

    #[test]
    fn pill_title_budget_follows_column_width() {
        // 본문 1667(창 1896, 사이드바 열림): 평일 칸 278, 주말 칸 139
        let weekday = pill_chars(1667.0 * 2.0 / 12.0, WEEK_PILL_CHROME);
        let weekend = pill_chars(1667.0 / 12.0, WEEK_PILL_CHROME);
        assert_eq!(weekday, 35);
        assert_eq!(weekend, 13);
        // 제목이 차지하는 폭(글자당 6.5px)이 알약 안쪽 폭을 넘지 않는다
        assert!(weekend as f32 * 6.5 <= 1667.0 / 12.0 - WEEK_PILL_CHROME);
        // 아주 좁아도 최소 4글자
        assert_eq!(pill_chars(40.0, WEEK_PILL_CHROME), 4);
        assert_eq!(pill_chars(1667.0 / 7.0, MONTH_PILL_CHROME), 30);
    }
}

//! 로딩 UI: 화면 형태에 맞춘 쉬머·펄스 스켈레톤과 소형 영역용 3점 미니 스피너.
//! 애니메이션 위상(`App::loading_phase`)은 실제 로딩 위젯이 화면에 떠 있을 때만
//! `window::frames()` 구독으로 갱신해 유휴 작업 0 원칙을 지킨다.

use crate::theme::{self, Palette, ty};
use crate::widgets::{self, t};
use crate::{App, ListMode, Message};
use iced::gradient::Linear;
use iced::widget::{column, container, row, space};
use iced::{Alignment, Background, Border, Color, Element, Gradient, Length, Padding, Radians};

/// 쉬머 한 주기(초). 느긋하지만 멈춰 보이지 않는 리듬.
pub const CYCLE_SECS: f32 = 1.45;

/// 테스트·스크린샷처럼 정지 프레임이 필요할 때의 기본 위상(빛줄기가 중앙 부근을 지나는 지점).
pub const STATIC_PHASE: f32 = 0.38;

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn shimmer_palette(pal: Palette) -> (Color, Color) {
    if pal.dark {
        (Color::from_rgb8(0x2a, 0x2a, 0x2e), Color::from_rgb8(0x3f, 0x3f, 0x46))
    } else {
        (Color::from_rgb8(0xe8, 0xe8, 0xec), Color::from_rgb8(0xf6, 0xf6, 0xf9))
    }
}

/// 수평에 가깝게 기울어진 선형 그라데이션 쉬머 + 미세한 밝기 호흡(펄스).
fn shimmer_bg(pal: Palette, phase: f32, stagger: f32) -> Background {
    let (base, hi) = shimmer_palette(pal);
    let p = (phase - stagger).rem_euclid(1.0);
    // 미세한 전체 호흡(펄스)으로 뼈대가 살아 숨 쉬는 느낌을 보탠다.
    let pulse = 0.5 + 0.5 * (p * std::f32::consts::TAU).sin();
    let base_pulsed = lerp_color(base, hi, pulse * 0.14);

    // 빛줄기 중심이 -0.35 -> 1.35 로 부드럽게 통과하도록 이동
    let center = -0.35 + p * 1.70;
    let half_w = 0.30;

    let sample = |pos: f32| -> Color {
        let d = ((pos - center).abs() / half_w).clamp(0.0, 1.0);
        // 코사인 프로필로 경계가 자연스럽게 풀림
        let k = 0.5 * (1.0 + (d * std::f32::consts::PI).cos());
        lerp_color(base_pulsed, hi, k)
    };

    let candidates = [0.0, center - half_w, center - half_w * 0.5, center, center + half_w * 0.5, center + half_w, 1.0];
    let mut grad = Linear::new(Radians(std::f32::consts::FRAC_PI_2 - 0.18));
    let mut last: Option<f32> = None;
    for raw in candidates {
        if !(0.0..=1.0).contains(&raw) {
            continue;
        }
        if last.is_some_and(|prev| (raw - prev).abs() < 0.005) {
            continue;
        }
        grad = grad.add_stop(raw, sample(raw));
        last = Some(raw);
    }
    if last.is_none_or(|prev| (1.0 - prev).abs() >= 0.005) {
        grad = grad.add_stop(1.0, sample(1.0));
    }
    Background::Gradient(Gradient::Linear(grad))
}

/// 스켈레톤 직사각형 블록(모서리 둥근 바).
fn bar(pal: Palette, phase: f32, stagger: f32, width: Length, height: f32, radius: f32) -> Element<'static, Message> {
    let bg = shimmer_bg(pal, phase, stagger);
    container(space())
        .width(width)
        .height(Length::Fixed(height))
        .style(move |_| container::Style {
            background: Some(bg),
            border: Border { radius: radius.into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

/// 부모 폭의 `num / den` 비율을 차지하는 스켈레톤 바(열 안에서 자연스러운 문장 폭 표현).
fn frac_bar(pal: Palette, phase: f32, stagger: f32, num: u16, den: u16, height: f32, radius: f32) -> Element<'static, Message> {
    let rest = den.saturating_sub(num);
    if rest == 0 {
        return bar(pal, phase, stagger, Length::Fill, height, radius);
    }
    row![
        bar(pal, phase, stagger, Length::FillPortion(num), height, radius),
        space().width(Length::FillPortion(rest)),
    ]
    .width(Length::Fill)
    .into()
}

/// 스켈레톤 원형 블록(체크 원·아바타 자리).
fn circle(pal: Palette, phase: f32, stagger: f32, size: f32) -> Element<'static, Message> {
    bar(pal, phase, stagger, Length::Fixed(size), size, size / 2.0)
}

/// 헤더 바로 아래에 붙는 2px 흐르는 인디터미네이트 진행선.
pub fn top_bar(pal: Palette, phase: f32) -> Element<'static, Message> {
    let p = phase.rem_euclid(1.0);
    let center = -0.25 + p * 1.50;
    let half_w = 0.24;
    let track = if pal.dark { Color::from_rgba8(255, 255, 255, 0.05) } else { Color::from_rgba8(0, 0, 0, 0.04) };
    let mut accent = pal.primary_bg;
    accent.a = if pal.dark { 0.85 } else { 0.72 };

    let sample = |pos: f32| -> Color {
        let d = ((pos - center).abs() / half_w).clamp(0.0, 1.0);
        let k = 0.5 * (1.0 + (d * std::f32::consts::PI).cos());
        lerp_color(track, accent, k)
    };

    let candidates = [0.0, center - half_w, center, center + half_w, 1.0];
    let mut grad = Linear::new(Radians(std::f32::consts::FRAC_PI_2));
    let mut last: Option<f32> = None;
    for raw in candidates {
        if !(0.0..=1.0).contains(&raw) {
            continue;
        }
        if last.is_some_and(|prev| (raw - prev).abs() < 0.005) {
            continue;
        }
        grad = grad.add_stop(raw, sample(raw));
        last = Some(raw);
    }
    if last.is_none_or(|prev| (1.0 - prev).abs() >= 0.005) {
        grad = grad.add_stop(1.0, sample(1.0));
    }

    container(space())
        .width(Length::Fill)
        .height(Length::Fixed(2.0))
        .style(move |_| container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            ..Default::default()
        })
        .into()
}

/// 3개의 점이 위상차를 두고 물결치는 미니 스피너.
pub fn spinner(pal: Palette, phase: f32, dot_size: f32) -> Element<'static, Message> {
    let dim = if pal.dark { Color::from_rgba8(160, 160, 168, 0.35) } else { Color::from_rgba8(110, 110, 120, 0.28) };
    let active = pal.primary_bg;
    let mut r = row![].spacing((dot_size * 0.75).max(3.5)).align_y(Alignment::Center);
    for i in 0..3 {
        let dp = (phase - i as f32 * 0.17).rem_euclid(1.0);
        // 0..0.55 구간에서 부드럽게 부풀어 오르고 0.55..1.0 은 쉬는 경쾌한 파형
        let wave = if dp < 0.55 {
            (dp / 0.55 * std::f32::consts::PI).sin().powf(1.6)
        } else {
            0.0
        };
        let color = lerp_color(dim, active, wave);
        let sz = dot_size * (0.82 + 0.28 * wave);
        let box_sz = dot_size * 1.15;
        let dot = container(
            container(space())
                .width(Length::Fixed(sz))
                .height(Length::Fixed(sz))
                .style(move |_| container::Style {
                    background: Some(Background::Color(color)),
                    border: Border { radius: (sz / 2.0).into(), ..Border::default() },
                    ..Default::default()
                }),
        )
        .width(Length::Fixed(box_sz))
        .height(Length::Fixed(box_sz))
        .center(Length::Fixed(box_sz));
        r = r.push(dot);
    }
    r.into()
}

/// 팝오버·다이얼로그·하위작업·더보기 등 작은 영역용 미니 스피너 + 문구.
pub fn inline<'a>(pal: Palette, phase: f32, label: &'a str) -> Element<'a, Message> {
    row![spinner(pal, phase, 5.0), t(label, ty::SMALL, pal.text_weak, theme::regular())]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

/// 초기 데몬 연결 중 중앙 화면.
pub fn connecting<'a>(pal: Palette, phase: f32, label: &'a str) -> Element<'a, Message> {
    container(
        column![
            spinner(pal, phase, 8.0),
            t(label, ty::BODY, pal.text_weak, theme::regular()),
        ]
        .spacing(14)
        .align_x(Alignment::Center),
    )
    .center(Length::Fill)
    .into()
}

/// 상단 툴바 뼈대(작업 추가 버튼 + 우측 필터/정렬/그룹/옵션 버튼).
fn toolbar_skeleton(pal: Palette, phase: f32) -> Element<'static, Message> {
    column![
        row![
            bar(pal, phase, 0.0, Length::Fixed(96.0), 28.0, 6.0),
            space::horizontal(),
            bar(pal, phase, 0.04, Length::Fixed(62.0), 24.0, 6.0),
            bar(pal, phase, 0.08, Length::Fixed(58.0), 24.0, 6.0),
            bar(pal, phase, 0.12, Length::Fixed(64.0), 24.0, 6.0),
            bar(pal, phase, 0.16, Length::Fixed(68.0), 24.0, 6.0),
        ]
        .spacing(8)
        .padding(Padding { top: 12.0, bottom: 12.0, left: 24.0, right: 24.0 })
        .align_y(Alignment::Center),
        widgets::divider(pal.border),
    ]
    .into()
}

/// 리스트 뷰 스켈레톤(내 작업·프로젝트 List·검색 결과·프로필).
pub fn list(app: &App, with_toolbar: bool) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let mut col = column![top_bar(pal, phase)].spacing(0);
    if with_toolbar {
        col = col.push(toolbar_skeleton(pal, phase));
    }

    // 컬럼 헤더
    let col_head = row![
        container(bar(pal, phase, 0.02, Length::Fixed(84.0), 11.0, 4.0)).width(Length::FillPortion(6)),
        container(bar(pal, phase, 0.06, Length::Fixed(54.0), 11.0, 4.0)).width(Length::FillPortion(2)),
        container(bar(pal, phase, 0.10, Length::Fixed(58.0), 11.0, 4.0)).width(Length::FillPortion(2)),
        container(bar(pal, phase, 0.14, Length::Fixed(62.0), 11.0, 4.0)).width(Length::FillPortion(2)),
    ]
    .spacing(16)
    .padding(Padding { top: 9.0, bottom: 9.0, left: 24.0, right: 24.0 })
    .align_y(Alignment::Center);
    col = col.push(col_head).push(widgets::divider(pal.border));

    let sections: &[(&[u16], f32)] = &[
        (&[240, 320, 190, 285, 220], 132.0),
        (&[265, 175, 305], 108.0),
    ];

    let mut idx = 0usize;
    for (rows, sec_w) in sections {
        let sec_stagger = (idx as f32) * 0.045;
        idx += 1;
        col = col.push(
            row![
                bar(pal, phase, sec_stagger, Length::Fixed(10.0), 10.0, 3.0),
                bar(pal, phase, sec_stagger, Length::Fixed(*sec_w), 14.0, 4.0),
            ]
            .spacing(10)
            .padding(Padding { top: 18.0, bottom: 10.0, left: 24.0, right: 24.0 })
            .align_y(Alignment::Center),
        );
        col = col.push(widgets::divider(pal.border));

        for (i, title_w) in rows.iter().enumerate() {
            let st = (idx as f32) * 0.045;
            idx += 1;
            let assignee_w = 52.0 + ((i * 19) % 34) as f32;
            let date_w = 48.0 + ((i * 13) % 24) as f32;
            let chip_w = 64.0 + ((i * 23) % 36) as f32;
            let line = row![
                container(
                    row![
                        circle(pal, phase, st, 16.0),
                        bar(pal, phase, st + 0.02, Length::Fixed(*title_w as f32), 12.0, 4.0),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::FillPortion(6)),
                container(
                    row![
                        circle(pal, phase, st + 0.04, 22.0),
                        bar(pal, phase, st + 0.05, Length::Fixed(assignee_w), 11.0, 4.0),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::FillPortion(2)),
                container(bar(pal, phase, st + 0.07, Length::Fixed(date_w), 11.0, 4.0)).width(Length::FillPortion(2)),
                container(bar(pal, phase, st + 0.09, Length::Fixed(chip_w), 20.0, 10.0)).width(Length::FillPortion(2)),
            ]
            .spacing(16)
            .padding(Padding { top: 0.0, bottom: 0.0, left: 24.0, right: 24.0 })
            .height(Length::Fixed(37.0))
            .align_y(Alignment::Center);
            col = col.push(line).push(widgets::divider(pal.border));
        }
    }

    container(col).width(Length::Fill).height(Length::Fill).into()
}

/// 보드 뷰 스켈레톤(가로 컬럼 4개 + 카드).
pub fn board(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let cols_spec: &[(f32, &[bool])] = &[
        (110.0, &[true, false, true]),
        (92.0, &[false, true]),
        (124.0, &[true, true, false]),
        (86.0, &[false, true]),
    ];

    let mut board_row = row![].spacing(16).padding(20).align_y(Alignment::Start);
    for (ci, (head_w, cards)) in cols_spec.iter().enumerate() {
        let base_st = ci as f32 * 0.07;
        let mut col = column![
            row![
                bar(pal, phase, base_st, Length::Fixed(*head_w), 14.0, 4.0),
                space::horizontal(),
                bar(pal, phase, base_st + 0.02, Length::Fixed(20.0), 14.0, 4.0),
            ]
            .padding([4, 4])
            .align_y(Alignment::Center),
        ]
        .spacing(10)
        .width(Length::Fixed(288.0));

        for (ri, two_lines) in cards.iter().enumerate() {
            let st = base_st + (ri as f32 + 1.0) * 0.05;
            let mut card_col = column![
                row![
                    circle(pal, phase, st, 16.0),
                    bar(pal, phase, st + 0.02, Length::FillPortion(4), 12.0, 4.0),
                    space().width(Length::FillPortion(1)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(10);

            if *two_lines {
                card_col = card_col.push(
                    row![
                        space().width(24),
                        bar(pal, phase, st + 0.03, Length::Fixed(140.0 + ((ci * 29 + ri * 17) % 50) as f32), 11.0, 4.0),
                    ]
                    .align_y(Alignment::Center),
                );
            }

            card_col = card_col.push(
                row![
                    bar(pal, phase, st + 0.05, Length::Fixed(58.0 + ((ci + ri) % 3) as f32 * 14.0), 18.0, 9.0),
                    space::horizontal(),
                    circle(pal, phase, st + 0.06, 22.0),
                    bar(pal, phase, st + 0.07, Length::Fixed(42.0), 10.0, 4.0),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );

            let card = container(card_col)
                .width(Length::Fill)
                .padding(14)
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.card_bg)),
                    border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
                    ..Default::default()
                });
            col = col.push(card);
        }

        board_row = board_row.push(col);
    }

    column![top_bar(pal, phase), toolbar_skeleton(pal, phase), board_row]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// 캘린더 뷰 스켈레톤(요일 헤더 + 5주×7일 그리드).
pub fn calendar(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let mut head_row = row![].spacing(0).padding([8, 24]);
    for d in 0..7 {
        head_row = head_row.push(
            container(bar(pal, phase, d as f32 * 0.03, Length::Fixed(32.0), 11.0, 4.0))
                .width(Length::FillPortion(1))
                .padding([4, 8]),
        );
    }

    let mut grid = column![].spacing(0).padding([0, 24]);
    for week in 0..5 {
        let mut r = row![].spacing(0).height(Length::Fixed(108.0));
        for day in 0..7 {
            let st = (week * 7 + day) as f32 * 0.018;
            let mut cell_col = column![bar(pal, phase, st, Length::Fixed(20.0), 11.0, 4.0)].spacing(8);
            if (week + day * 2) % 3 == 0 {
                cell_col = cell_col.push(bar(pal, phase, st + 0.03, Length::Fill, 20.0, 5.0));
            }
            if (week * 3 + day) % 5 == 1 {
                cell_col = cell_col.push(frac_bar(pal, phase, st + 0.06, 3, 4, 20.0, 5.0));
            }
            let cell = container(cell_col)
                .width(Length::FillPortion(1))
                .height(Length::Fill)
                .padding(8)
                .style(move |_| container::Style {
                    border: Border { radius: 0.0.into(), width: 0.5, color: pal.border },
                    ..Default::default()
                });
            r = r.push(cell);
        }
        grid = grid.push(r);
    }

    column![top_bar(pal, phase), toolbar_skeleton(pal, phase), head_row, grid]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// 대시보드 뷰 스켈레톤(KPI 4카드 + 차트 2카드).
pub fn dashboard(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let mut kpis = row![].spacing(16);
    for i in 0..4 {
        let st = i as f32 * 0.06;
        let card = container(
            column![
                bar(pal, phase, st, Length::Fixed(92.0 + (i % 2) as f32 * 24.0), 12.0, 4.0),
                bar(pal, phase, st + 0.04, Length::Fixed(56.0), 28.0, 6.0),
                bar(pal, phase, st + 0.08, Length::Fixed(110.0), 10.0, 4.0),
            ]
            .spacing(12),
        )
        .width(Length::FillPortion(1))
        .padding(18)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
            ..Default::default()
        });
        kpis = kpis.push(card);
    }

    // 막대그래프 모양 차트 카드 + 수평 막대 차트 카드
    let bar_heights = [76.0, 124.0, 96.0, 148.0, 64.0, 112.0];
    let mut bars = row![].spacing(18).align_y(Alignment::End).height(Length::Fixed(164.0));
    for (i, h) in bar_heights.iter().enumerate() {
        bars = bars.push(
            container(bar(pal, phase, 0.12 + i as f32 * 0.04, Length::Fixed(28.0), *h, 5.0))
                .width(Length::FillPortion(1))
                .center_x(Length::FillPortion(1)),
        );
    }
    let chart_left = container(
        column![
            bar(pal, phase, 0.08, Length::Fixed(150.0), 14.0, 4.0),
            space().height(12),
            bars,
        ]
        .spacing(8),
    )
    .width(Length::FillPortion(1))
    .padding(20)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.card_bg)),
        border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
        ..Default::default()
    });

    let mut hbars = column![
        bar(pal, phase, 0.14, Length::Fixed(165.0), 14.0, 4.0),
        space().height(8),
    ]
    .spacing(14);
    for (i, ratio) in [8u16, 6, 9, 4, 7].iter().enumerate() {
        let st = 0.16 + i as f32 * 0.04;
        hbars = hbars.push(
            row![
                bar(pal, phase, st, Length::Fixed(72.0), 11.0, 4.0),
                bar(pal, phase, st + 0.02, Length::FillPortion(*ratio), 14.0, 5.0),
                space().width(Length::FillPortion(10 - *ratio)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }
    let chart_right = container(hbars)
        .width(Length::FillPortion(1))
        .padding(20)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
            ..Default::default()
        });

    let body = column![kpis, row![chart_left, chart_right].spacing(16)]
        .spacing(20)
        .padding(24);

    column![top_bar(pal, phase), body].width(Length::Fill).height(Length::Fill).into()
}

/// 타임라인 뷰 스켈레톤(좌측 작업열 + 우측 간트 바).
pub fn timeline(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let bars_spec: &[(f32, f32, f32)] = &[
        (130.0, 40.0, 180.0),
        (165.0, 110.0, 210.0),
        (115.0, 210.0, 150.0),
        (150.0, 70.0, 240.0),
        (140.0, 260.0, 190.0),
        (120.0, 160.0, 170.0),
        (155.0, 90.0, 220.0),
    ];

    let mut rows_col = column![].spacing(0);
    for (i, (name_w, offset, span_w)) in bars_spec.iter().enumerate() {
        let st = i as f32 * 0.05;
        let line = row![
            container(
                row![
                    circle(pal, phase, st, 15.0),
                    bar(pal, phase, st + 0.02, Length::Fixed(*name_w), 12.0, 4.0),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fixed(240.0))
            .padding([0, 20]),
            widgets::vline(pal.border, 44.0),
            row![
                space().width(Length::Fixed(*offset)),
                bar(pal, phase, st + 0.06, Length::Fixed(*span_w), 24.0, 6.0),
            ]
            .padding([0, 16])
            .align_y(Alignment::Center),
        ]
        .height(Length::Fixed(44.0))
        .align_y(Alignment::Center);
        rows_col = rows_col.push(line).push(widgets::divider(pal.border));
    }

    column![top_bar(pal, phase), toolbar_skeleton(pal, phase), rows_col]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// 프로젝트 개요·팀 개요 스켈레톤(2:1 2열 레이아웃).
pub fn overview(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let brief_card = container(
        column![
            bar(pal, phase, 0.04, Length::Fill, 12.0, 4.0),
            frac_bar(pal, phase, 0.08, 9, 10, 12.0, 4.0),
            frac_bar(pal, phase, 0.12, 7, 10, 12.0, 4.0),
            frac_bar(pal, phase, 0.16, 4, 10, 12.0, 4.0),
        ]
        .spacing(12),
    )
    .padding(18)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.card_bg)),
        border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
        ..Default::default()
    });

    let mut roles = column![bar(pal, phase, 0.14, Length::Fixed(130.0), 15.0, 4.0)].spacing(14);
    for i in 0..3 {
        let st = 0.18 + i as f32 * 0.05;
        roles = roles.push(
            row![
                circle(pal, phase, st, 32.0),
                column![
                    bar(pal, phase, st + 0.02, Length::Fixed(120.0 + i as f32 * 20.0), 12.0, 4.0),
                    bar(pal, phase, st + 0.04, Length::Fixed(84.0), 10.0, 4.0),
                ]
                .spacing(6),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }

    let left = column![
        bar(pal, phase, 0.0, Length::Fixed(160.0), 16.0, 4.0),
        brief_card,
        space().height(8),
        roles,
    ]
    .spacing(14);

    let status_card = container(
        column![
            bar(pal, phase, 0.08, Length::Fixed(88.0), 22.0, 11.0),
            bar(pal, phase, 0.12, Length::Fill, 12.0, 4.0),
            bar(pal, phase, 0.16, Length::Fixed(170.0), 12.0, 4.0),
        ]
        .spacing(12),
    )
    .padding(18)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.card_bg)),
        border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
        ..Default::default()
    });

    let right = column![
        bar(pal, phase, 0.04, Length::Fixed(110.0), 16.0, 4.0),
        status_card,
    ]
    .spacing(14);

    let layout = row![
        container(left).width(Length::FillPortion(2)),
        widgets::vline(pal.border, 460.0),
        container(right).width(Length::FillPortion(1)),
    ]
    .spacing(24)
    .padding(24);

    column![top_bar(pal, phase), layout].width(Length::Fill).height(Length::Fill).into()
}

/// 수신함 스켈레톤(중앙 800px 알림 카드 열).
pub fn inbox(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let mut col = column![
        top_bar(pal, phase),
        container(
            container(bar(pal, phase, 0.0, Length::Fixed(72.0), 13.0, 4.0))
                .width(Length::Fill)
                .max_width(800.0),
        )
        .center_x(Length::Fill)
        .padding([12, 16]),
        widgets::divider(pal.border),
    ];

    for i in 0..5 {
        let st = 0.04 + i as f32 * 0.06;
        let title_w = 210.0 + ((i * 47) % 130) as f32;
        let body_w = 340.0 + ((i * 53) % 160) as f32;
        let card = row![
            circle(pal, phase, st, 28.0),
            column![
                row![
                    bar(pal, phase, st + 0.02, Length::Fixed(title_w), 13.0, 4.0),
                    space::horizontal(),
                    bar(pal, phase, st + 0.04, Length::Fixed(52.0), 10.0, 4.0),
                ]
                .align_y(Alignment::Center),
                bar(pal, phase, st + 0.05, Length::Fixed(body_w), 11.0, 4.0),
                bar(pal, phase, st + 0.07, Length::Fixed((body_w * 0.65).max(160.0)), 11.0, 4.0),
            ]
            .spacing(8)
            .width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Start);

        col = col
            .push(
                container(container(card).width(Length::Fill).max_width(800.0))
                    .center_x(Length::Fill)
                    .padding([16, 16]),
            )
            .push(widgets::divider(pal.border));
    }

    container(col).width(Length::Fill).height(Length::Fill).into()
}

/// 프로젝트 전체·포트폴리오 전체·포트폴리오 상세용 테이블 목록 스켈레톤.
pub fn table_list(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let mut col = column![top_bar(pal, phase)];
    let col_head = row![
        container(bar(pal, phase, 0.0, Length::Fixed(96.0), 11.0, 4.0)).width(Length::FillPortion(5)),
        container(bar(pal, phase, 0.04, Length::Fixed(54.0), 11.0, 4.0)).width(Length::FillPortion(2)),
        container(bar(pal, phase, 0.08, Length::Fixed(64.0), 11.0, 4.0)).width(Length::FillPortion(2)),
        container(bar(pal, phase, 0.12, Length::Fixed(52.0), 11.0, 4.0)).width(Length::FillPortion(2)),
    ]
    .spacing(12)
    .padding(Padding { top: 8.0, bottom: 8.0, left: 24.0, right: 24.0 })
    .align_y(Alignment::Center);
    col = col.push(col_head).push(widgets::divider(pal.border));

    for i in 0..7 {
        let st = 0.04 + i as f32 * 0.05;
        let name_w = 150.0 + ((i * 41) % 120) as f32;
        let line = row![
            container(
                row![
                    bar(pal, phase, st, Length::Fixed(28.0), 28.0, 6.0),
                    bar(pal, phase, st + 0.02, Length::Fixed(name_w), 13.0, 4.0),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::FillPortion(5)),
            container(bar(pal, phase, st + 0.04, Length::Fixed(76.0), 11.0, 4.0)).width(Length::FillPortion(2)),
            container(
                row![
                    circle(pal, phase, st + 0.06, 22.0),
                    bar(pal, phase, st + 0.07, Length::Fixed(64.0), 11.0, 4.0),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::FillPortion(2)),
            container(bar(pal, phase, st + 0.09, Length::Fixed(72.0), 20.0, 10.0)).width(Length::FillPortion(2)),
        ]
        .spacing(12)
        .padding(Padding { top: 10.0, bottom: 10.0, left: 24.0, right: 24.0 })
        .align_y(Alignment::Center);
        col = col.push(line).push(widgets::divider(pal.border));
    }

    container(col).width(Length::Fill).height(Length::Fill).into()
}

/// 홈 화면 "내 작업" 카드 안 컴팩트 스켈레톤.
pub fn home_tasks(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let mut col = column![widgets::divider(pal.border)];
    for (i, w) in [180.0, 230.0, 155.0, 210.0, 170.0].iter().enumerate() {
        let st = i as f32 * 0.06;
        let line = row![
            circle(pal, phase, st, 15.0),
            bar(pal, phase, st + 0.02, Length::Fixed(*w), 12.0, 4.0),
            space::horizontal(),
            bar(pal, phase, st + 0.05, Length::Fixed(52.0), 11.0, 4.0),
        ]
        .spacing(10)
        .padding([10, 8])
        .align_y(Alignment::Center);
        col = col.push(line).push(widgets::divider(pal.border));
    }
    col.into()
}

/// 우측 태스크 상세 패널 스켈레톤.
pub fn pane(app: &App) -> Element<'static, Message> {
    let pal = app.pal;
    let phase = app.loading_phase;

    let mut fields = column![].spacing(14);
    for (i, val_w) in [140.0, 110.0, 175.0, 125.0].iter().enumerate() {
        let st = 0.06 + i as f32 * 0.05;
        let val: Element<'static, Message> = if i == 0 {
            row![
                circle(pal, phase, st + 0.02, 24.0),
                bar(pal, phase, st + 0.04, Length::Fixed(*val_w), 12.0, 4.0),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        } else if i == 2 {
            bar(pal, phase, st + 0.03, Length::Fixed(*val_w), 22.0, 11.0)
        } else {
            bar(pal, phase, st + 0.03, Length::Fixed(*val_w), 12.0, 4.0)
        };
        fields = fields.push(
            row![
                container(bar(pal, phase, st, Length::Fixed(72.0), 11.0, 4.0)).width(Length::Fixed(112.0)),
                val,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }

    let desc = column![
        bar(pal, phase, 0.24, Length::Fixed(64.0), 12.0, 4.0),
        container(
            column![
                bar(pal, phase, 0.28, Length::Fill, 12.0, 4.0),
                frac_bar(pal, phase, 0.32, 9, 10, 12.0, 4.0),
                frac_bar(pal, phase, 0.36, 6, 10, 12.0, 4.0),
            ]
            .spacing(10),
        )
        .padding(14)
        .width(Length::Fill)
        .style(move |_| container::Style {
            border: Border { radius: 8.0.into(), width: 1.0, color: pal.border },
            ..Default::default()
        }),
    ]
    .spacing(10);

    let mut comments = column![].spacing(14);
    for i in 0..2 {
        let st = 0.40 + i as f32 * 0.08;
        comments = comments.push(
            row![
                circle(pal, phase, st, 26.0),
                column![
                    row![
                        bar(pal, phase, st + 0.02, Length::Fixed(92.0 + i as f32 * 22.0), 12.0, 4.0),
                        bar(pal, phase, st + 0.04, Length::Fixed(48.0), 10.0, 4.0),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    bar(pal, phase, st + 0.05, Length::Fill, 11.0, 4.0),
                    bar(pal, phase, st + 0.07, Length::Fixed(180.0), 11.0, 4.0),
                ]
                .spacing(8)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Start),
        );
    }

    let content = column![
        bar(pal, phase, 0.0, Length::Fixed(280.0), 22.0, 5.0),
        fields,
        widgets::divider(pal.border),
        desc,
        widgets::divider(pal.border),
        comments,
    ]
    .spacing(18)
    .padding(Padding { top: 20.0, bottom: 24.0, left: 24.0, right: 24.0 });

    column![top_bar(pal, phase), content].width(Length::Fill).height(Length::Fill).into()
}

/// 현재 탭의 보기 모드(`ListMode`)에 맞는 스켈레톤을 반환한다.
pub fn for_mode(app: &App) -> Element<'static, Message> {
    match app.tab().mode {
        ListMode::Overview => overview(app),
        ListMode::List => list(app, true),
        ListMode::Board => board(app),
        ListMode::Calendar => calendar(app),
        ListMode::Dashboard => dashboard(app),
        ListMode::Timeline => timeline(app),
    }
}

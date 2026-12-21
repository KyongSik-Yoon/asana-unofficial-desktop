//! 태스크 그리드(목록 보기)와 보드 보기. 내 작업·프로젝트가 같이 쓴다.

use crate::dates::{self, DueTone};
use crate::icons::Icon;
use crate::ipc::{CustomField, Ref, TaskList, TaskRow};
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, row_style, t};
use crate::{App, ListMode, Message};
use iced::widget::{button, column, container, mouse_area, row, scrollable, space, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

pub const ADD_INPUT_ID: &str = "add-task-input";
pub const RENAME_ID: &str = "rename-task-input";
pub const LIST_HEAD_SCROLL_ID: &str = "list-head-scroll";
pub const LIST_BODY_SCROLL_ID: &str = "list-body-scroll";
pub const SECTION_INPUT_ID: &str = "add-section-input";
pub const SECTION_RENAME_ID: &str = "rename-section-input";
pub const CF_EDIT_ID: &str = "cf-edit-input";
pub const NO_SECTION: &str = "__none__";
pub const NAME_MIN: f32 = 200.0;
pub const NAME_MAX: f32 = 1200.0;
pub const COL_MIN: f32 = 64.0;
pub const COL_MAX: f32 = 600.0;
const COL_GRIP_HALF: f32 = 3.0;
const ROW_H: f32 = 36.0;
const COL_DUE: f32 = 119.0;
const COL_COLLAB: f32 = 129.0;
const COL_PROJECTS: f32 = 199.0;
const COL_VIS: f32 = 170.0;
const COL_ASSIGNEE: f32 = 160.0;
const COL_CF: f32 = 136.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    MyTasks,
    Project,
    Search,
}

/// 테이블 열 경계 드래그 상태.
#[derive(Debug, Clone, PartialEq)]
pub struct ColResize {
    pub target: crate::viewopts::ColWidthTarget,
    pub start_x: Option<f32>,
    pub start_w: f32,
}

pub fn clamp_col_width(target: &crate::viewopts::ColWidthTarget, w: f32) -> f32 {
    match target {
        crate::viewopts::ColWidthTarget::Name => w.clamp(NAME_MIN, NAME_MAX).round(),
        crate::viewopts::ColWidthTarget::Col(_) | crate::viewopts::ColWidthTarget::CustomField(_) => w.clamp(COL_MIN, COL_MAX).round(),
    }
}

use crate::viewopts::ColId as Col;

fn default_col_width(c: Col) -> f32 {
    match c {
        Col::Due | Col::StartDate => COL_DUE,
        Col::Collab => COL_COLLAB,
        Col::Projects | Col::Tags => COL_PROJECTS,
        Col::Visibility => COL_VIS,
        Col::Assignee | Col::CreatedBy => COL_ASSIGNEE,
        Col::Likes => 84.0,
        Col::CreatedOn | Col::Modified | Col::CompletedOn => COL_DUE + 21.0,
    }
}

fn effective_col_width(opts: &crate::viewopts::ViewOpts, c: Col) -> f32 {
    opts.col_widths
        .get(&c)
        .copied()
        .map(|w| w.clamp(COL_MIN, COL_MAX))
        .unwrap_or_else(|| default_col_width(c))
}

fn effective_cf_width(opts: &crate::viewopts::ViewOpts, gid: &str) -> f32 {
    opts.cf_widths.get(gid).copied().map(|w| w.clamp(COL_MIN, COL_MAX)).unwrap_or(COL_CF)
}

fn chars_for(w: f32, reserved: f32, per_char: f32, min: usize, max: usize) -> usize {
    (((w - reserved) / per_char).floor().max(min as f32) as usize).min(max)
}

/// 이름 뒤 숫자 묶음(👍 · 💬 · ⧉ · 📎)의 폭. 한 개 = 숫자(12px, 자리당 약 7.3) + 2 + 아이콘 12, 사이 8. 0 인 것은 안 그린다.
pub(crate) fn counts_width(nums: &[u32]) -> f32 {
    let shown: Vec<f32> = nums.iter().filter(|n| **n > 0).map(|n| 14.0 + 7.3 * n.to_string().len() as f32).collect();
    match shown.len() {
        0 => 0.0,
        n => shown.iter().sum::<f32>() + 8.0 * (n - 1) as f32,
    }
}

/// 행 이름의 글자 예산. 이름 칸 = 72(들여쓰기·펼침·체크·간격) + 이름 + 8 + 숫자 묶음.
/// 숫자가 하나쯤이면 예전처럼 120 을 비우고, 더 많으면 그만큼 이름을 더 줄인다
/// (좁은 칸에서 댓글·첨부 숫자가 칸 밖으로 잘리지 않게). 바닥이 높으면 최소 폭 칸에서 넘친다.
pub(crate) fn row_name_chars(name_w: f32, counts_w: f32) -> usize {
    chars_for(name_w, (84.0 + counts_w).max(120.0), 7.5, 4, 200)
}

/// 하위 작업 이름의 글자 예산. 칸(이름 칸 + GUTTER) = 126(들여쓰기·체크·간격) + 이름 + 담당자 24 + 12.
pub(crate) fn subtask_name_chars(name_w: f32) -> usize {
    chars_for(name_w, 150.0, 7.5, 6, 180)
}

/// 보기 설정의 열(Options → Show/hide columns)과 실제 적용 너비
fn columns(app: &App, kind: Kind) -> Vec<(Col, f32)> {
    let opts = app.view_opts();
    opts.columns(kind == Kind::MyTasks)
        .into_iter()
        .map(|c| (c, effective_col_width(&opts, c)))
        .collect()
}

/// 프로젝트 목록에서 보일 커스텀 필드 열(숨기지 않은 것 최대 6개)과 실제 적용 너비
fn visible_cfs<'a>(app: &'a App, list: &'a TaskList, kind: Kind) -> Vec<(&'a CustomField, f32)> {
    if kind != Kind::Project {
        return Vec::new();
    }
    let opts = app.view_opts();
    list.custom_field_settings
        .iter()
        .filter(|cf| !opts.hidden_cf.contains(&cf.gid))
        .take(6)
        .map(|cf| (cf, effective_cf_width(&opts, &cf.gid)))
        .collect()
}

pub(crate) fn avail_table_width(app: &App) -> f32 {
    let side = if app.sidebar_open { crate::shell::panel_w(app) + 1.0 } else { 0.0 };
    let pane = if app.tab().pane.is_some() && !app.pane_fullscreen { crate::shell::pane_w(app) + 1.0 } else { 0.0 };
    (app.width - side - pane - 24.0).max(320.0)
}

/// 테스트용: (이름 칸 폭, 고정 폭 배치인가, 가로 스크롤 테이블 폭).
#[cfg(test)]
pub fn layout_probe(app: &App, list: &TaskList, kind: Kind) -> (f32, bool, Option<f32>) {
    let l = table_layout(app, list, kind);
    (l.name_w, matches!(l.name_len, Length::Fixed(_)), l.scroll_table_w)
}

struct TableLayout<'a> {
    cols: Vec<(Col, f32)>,
    cfs: Vec<(&'a CustomField, f32)>,
    name_w: f32,
    name_len: Length,
    subtask_name_len: Length,
    trail: f32,
    extra_right: f32,
    scroll_table_w: Option<f32>,
}

fn table_layout<'a>(app: &'a App, list: &'a TaskList, kind: Kind) -> TableLayout<'a> {
    let opts = app.view_opts();
    let narrow = app.tab().pane.is_some();
    let cols = columns(app, kind);
    let cfs = visible_cfs(app, list, kind);
    let trail = if !narrow && cfs.is_empty() { TRAIL_COL } else { 0.0 };
    let fixed_others = GUTTER
        + cols.iter().map(|(_, w)| w + 1.0).sum::<f32>()
        + cfs.iter().map(|(_, w)| w + 1.0).sum::<f32>()
        + 1.0
        + PLUS_COL
        + trail;
    let avail = avail_table_width(app);
    // 이름 칸 최소 폭조차 안 나오면(기본 크기 창에서 상세 패널을 연 경우 등) 고정 폭 + 가로 스크롤로 간다.
    // 채움(Fill) 그대로 두면 이름 칸이 0 으로 접혀 작업 이름이 통째로 사라진다.
    // 이때 이름 칸은 최소 폭으로 둔다: 자리가 딱 맞는 경계(이름 = NAME_MIN)와 이어져 창 폭을 줄일 때 칸이 튀지 않는다.
    // (웹이 이 상황에서 어떻게 그리는지는 실측하지 못했다.)
    let has_room = NAME_MIN + fixed_others <= avail;
    let auto_name_w = if has_room { avail - fixed_others } else { NAME_MIN };
    let use_fixed = opts.name_width.is_some() || !has_room;
    let name_w = opts.name_width.map(|w| w.clamp(NAME_MIN, NAME_MAX)).unwrap_or(auto_name_w);
    let total_w = name_w + fixed_others;
    let extra_right = if use_fixed { (avail - total_w).max(0.0) } else { 0.0 };
    let scroll_table_w = (use_fixed && total_w > avail + 0.5).then_some(total_w);
    TableLayout {
        cols,
        cfs,
        name_w,
        name_len: if use_fixed { Length::Fixed(name_w) } else { Length::Fill },
        subtask_name_len: if use_fixed { Length::Fixed(name_w + GUTTER) } else { Length::Fill },
        trail,
        extra_right,
        scroll_table_w,
    }
}

pub fn col_label(app: &App, c: Col) -> &'static str {
    let s = app.s;
    let ko = app.lang == crate::i18n::Lang::Ko;
    match c {
        Col::Due => s.col_due,
        Col::StartDate => if ko { "시작일" } else { "Start date" },
        Col::Collab => s.col_collab,
        Col::Projects => s.col_projects,
        Col::Tags => if ko { "태그" } else { "Tags" },
        Col::Likes => if ko { "좋아요" } else { "Likes" },
        Col::Visibility => s.col_visibility,
        Col::Assignee => s.col_assignee,
        Col::CreatedBy => if ko { "만든 사람" } else { "Created by" },
        Col::CreatedOn => if ko { "만든 날짜" } else { "Created on" },
        Col::Modified => if ko { "마지막 수정 날짜" } else { "Last modified on" },
        Col::CompletedOn => if ko { "완료 날짜" } else { "Completed on" },
    }
}

pub fn col_icon(c: Col) -> Icon {
    match c {
        Col::Due | Col::StartDate => Icon::Calendar,
        Col::Collab => Icon::Users,
        Col::Projects => Icon::Clipboard,
        Col::Tags => Icon::Customize,
        Col::Likes => Icon::Like,
        Col::Visibility => Icon::Lock,
        Col::Assignee | Col::CreatedBy => Icon::Person,
        Col::CreatedOn | Col::Modified => Icon::Clock,
        Col::CompletedOn => Icon::CheckCircle,
    }
}

/// 보기 설정(필터·그룹·정렬, viewopts)대로 묶는다. 섹션 그룹이면 섹션이 없는 태스크는 맨 앞 "섹션 없음" 묶음.
pub fn grouped<'a>(app: &App, list: &'a TaskList) -> Vec<(Ref, Vec<&'a TaskRow>)> {
    let keep = |t: &TaskRow| app.session_completed.contains(&t.gid);
    crate::viewopts::arrange(&app.view_opts(), list, &keep, crate::dates::today(), app.lang == crate::i18n::Lang::Ko, NO_SECTION)
}

pub fn view<'a>(app: &'a App, list: &'a TaskList, kind: Kind) -> Element<'a, Message> {
    if kind == Kind::Search {
        return grid(app, list, kind);
    }
    match app.tab().mode {
        ListMode::List | ListMode::Overview => grid(app, list, kind),
        ListMode::Board => board(app, list),
        ListMode::Calendar => crate::calendar::view(app, list),
        ListMode::Dashboard => crate::calendar::dashboard(app, list),
        ListMode::Timeline => crate::calendar::timeline(app, list),
    }
}

fn header_cell<'a>(app: &'a App, label: &'a str, width: Length, pad_left: f32, pad_right: f32, key: Option<Col>, my: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let open = app.view_menu == Some(crate::viewopts::Menu::Column(key));
    let hovered = app.header_hover == Some(key);
    // 웹: 머리글에 마우스를 올리면 ▾(열 옵션)
    let caret: Element<Message> = if hovered || open {
        let b = button(container(Icon::ChevronDown.view_hover(12.0, pal.icon, pal.icon_hover)).center(Length::Fill))
            .on_press(Message::ViewMenu(if open { None } else { Some(crate::viewopts::Menu::Column(key)) }))
            .width(Length::Fixed(22.0))
            .height(Length::Fixed(22.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 4.0, pal.icon));
        crate::popover::popover(b, open.then(|| crate::toolbar::column_menu(app, key, my)), Message::ViewMenu(None)).into()
    } else {
        space().width(0).into()
    };
    let label_el: Element<Message> = container(t(label, ty::SMALL, pal.text_weak, theme::regular())).width(Length::Fill).clip(true).into();
    let cell_el: Element<Message> = container(
        row![label_el, caret].spacing(2).align_y(Alignment::Center),
    )
    .width(width)
    .height(Length::Fill)
    .padding(Padding { left: pad_left, right: pad_right, ..Padding::ZERO })
    .center_y(Length::Fill)
    .into();
    let cell_el: Element<Message> = if key.is_some() {
        widgets::tip_top_delay(pal, cell_el, label, 500)
    } else {
        cell_el
    };
    mouse_area(cell_el)
        .on_enter(Message::HeaderHover(Some(key)))
        .on_exit(Message::HeaderUnhover(key))
        .into()
}

/// 열 머리글 오른쪽 경계의 드래그 리사이즈 그립(7px 히트 영역 = 좌 3px + 선 1px + 우 3px).
/// 인접 헤더 셀에서 좌·우 3px씩 빼므로 중앙 1px 선이 본문 `vline`과 픽셀 단위로 정확히 일치한다.
fn col_grip<'a>(app: &'a App, target: crate::viewopts::ColWidthTarget, current_w: f32) -> Element<'a, Message> {
    let pal = app.pal;
    let active = app.col_resizing.as_ref().is_some_and(|r| r.target == target);
    let line_color = if active { pal.primary_bg } else { pal.border };
    let line_w = if active { 2.0 } else { 1.0 };
    let right_pad = if active { COL_GRIP_HALF - 1.0 } else { COL_GRIP_HALF };
    let h = ROW_H - 1.0;
    mouse_area(
        row![
            space().width(Length::Fixed(COL_GRIP_HALF)).height(Length::Fixed(h)),
            container(space()).width(Length::Fixed(line_w)).height(Length::Fixed(h)).style(move |_| container::Style {
                background: Some(Background::Color(line_color)),
                ..Default::default()
            }),
            space().width(Length::Fixed(right_pad)).height(Length::Fixed(h)),
        ]
        .height(Length::Fixed(h)),
    )
    .on_press(Message::ColResizeStart(target.clone(), current_w))
    .on_double_click(Message::ColResizeReset(target))
    .interaction(iced::mouse::Interaction::ResizingHorizontally)
    .into()
}

/// 웹 실측(그리드 왼쪽 기준): 머리글 36, 행 36, 이름 셀 = 펼침 +34 · 배지 +48 · 이름 +72.
const PLUS_COL: f32 = 42.0;
/// 그리드 왼쪽 여백(웹: 끌기 손잡이 ⋮⋮ 가 여기 뜬다, 선택 배경도 여기까지)
const GUTTER: f32 = 24.0;
const TRAIL_COL: f32 = 137.0;

fn grid<'a>(app: &'a App, list: &'a TaskList, kind: Kind) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let my = kind == Kind::MyTasks;
    let layout = table_layout(app, list, kind);
    let name_head_len = match layout.name_len {
        Length::Fixed(w) => Length::Fixed((w - COL_GRIP_HALF).max(0.0)),
        other => other,
    };
    let mut head = row![
        space().width(GUTTER),
        header_cell(app, s.col_name, name_head_len, 4.0, 3.0, None, my),
        col_grip(app, crate::viewopts::ColWidthTarget::Name, layout.name_w),
    ];
    for &(c, w) in &layout.cols {
        head = head.push(header_cell(
            app,
            col_label(app, c),
            Length::Fixed((w - COL_GRIP_HALF * 2.0).max(0.0)),
            5.0,
            3.0,
            Some(c),
            my,
        ));
        head = head.push(col_grip(app, crate::viewopts::ColWidthTarget::Col(c), w));
    }
    for &(cf, w) in &layout.cfs {
        let cf_cell = container(t(ellipsize(&cf.name, chars_for(w, 16.0, 7.2, 4, 60)), ty::SMALL, pal.text_weak, theme::regular()))
            .width(Length::Fixed((w - COL_GRIP_HALF * 2.0).max(0.0)))
            .height(Length::Fill)
            .padding([0, 5])
            .center_y(Length::Fill)
            .clip(true);
        let cf_tip = if cf.description.trim().is_empty() {
            cf.name.clone()
        } else {
            format!("{}\n{}", cf.name, cf.description.trim())
        };
        head = head.push(widgets::tip_top_delay(pal, cf_cell, cf_tip, 500));
        head = head.push(col_grip(app, crate::viewopts::ColWidthTarget::CustomField(cf.gid.clone()), w));
    }
    // 웹: 머리글 "+" → 열 추가(앱은 보이기/숨기기 목록)
    head = head.push(crate::toolbar::add_column(app, kind == Kind::MyTasks, PLUS_COL - COL_GRIP_HALF, ROW_H));
    if layout.trail > 0.0 {
        head = head.push(space().width(layout.trail));
    }
    if layout.extra_right > 0.0 {
        head = head.push(space().width(layout.extra_right));
    }
    let head = column![
        row![space().width(GUTTER), widgets::divider(pal.border)],
        head.height(Length::Fixed(ROW_H - 1.0)).align_y(Alignment::Center),
        row![space().width(GUTTER), widgets::divider(pal.border)],
    ];

    let mut body = column![];
    let new_section = |pos: &crate::SecPos| -> Option<&'a str> { app.adding_section.as_ref().filter(|(p, _)| p == pos).map(|(_, n)| n.as_str()) };
    if let Some(name) = new_section(&crate::SecPos::Top) {
        body = body.push(section_input(app, name));
    }
    let real_sections = list.sections.len();
    for (section, rows) in grouped(app, list) {
        // 웹 목록: 비어 있는 기본 섹션 "Untitled section" 은 숨긴다(보드에서는 보임)
        if rows.is_empty() && section.name == "Untitled section" && app.adding.as_ref().is_none_or(|(s, _)| *s != section.gid) {
            continue;
        }
        let collapsed = app.collapsed.contains(&section.gid);
        if let Some(name) = new_section(&crate::SecPos::Before(section.gid.clone())) {
            body = body.push(section_input(app, name));
        }
        if section.gid != NO_SECTION {
            let deletable = real_sections > 1 && list.tasks.iter().all(|t| t.section_gid.as_deref() != Some(section.gid.as_str()));
            // 웹 링크가 없으면(내 작업) 목록 gid 로 만든다
            let url = if list.permalink_url.is_empty() { format!("https://app.asana.com/0/{}/list", list.gid) } else { list.permalink_url.clone() };
            body = body.push(section_header(app, section.gid.clone(), section.name.clone(), collapsed, deletable, url));
        }
        if collapsed && let Some(name) = new_section(&crate::SecPos::After(section.gid.clone())) {
            body = body.push(section_input(app, name));
            continue;
        }
        if collapsed {
            continue;
        }
        let here = app.adding.as_ref().is_some_and(|(s, _)| *s == section.gid);
        let top_input = here && app.adding_top;
        let after = if here { app.adding_after.clone() } else { None };
        if top_input {
            body = body.push(add_row(app, &section.gid, true, app.s.add_task_row));
        }
        for task in rows {
            body = body.push(task_row(app, task, &layout));
            if app.expanded.contains(&task.gid) {
                body = body.push(subtask_rows(app, task, &layout));
            }
            if after.as_deref() == Some(task.gid.as_str()) {
                body = body.push(add_row(app, &section.gid, true, app.s.write_task_name));
            }
        }
        let bottom_input = here && !top_input && after.is_none();
        if kind != Kind::Search && !section.gid.starts_with(crate::viewopts::GROUP_PREFIX) {
            body = body.push(add_row(app, &section.gid, bottom_input, app.s.add_task_row));
        }
        if !collapsed && let Some(name) = new_section(&crate::SecPos::After(section.gid.clone())) {
            body = body.push(section_input(app, name));
        }
    }
    // 웹: 목록 끝 "+ Add section"(섹션 그룹일 때만; 검색 결과에서는 숨김)
    if kind != Kind::Search && app.view_opts().group == crate::viewopts::GroupKey::Sections {
        body = body.push(match &app.adding_section {
            Some((crate::SecPos::Bottom, name)) => section_input(app, name),
            _ => button(row![Icon::Plus.view(14.0, pal.text_weak), t(s.add_section, ty::BODY, pal.text_weak, theme::medium())].spacing(6).align_y(Alignment::Center))
                .on_press(Message::StartAddSection(crate::SecPos::Bottom))
                .padding(Padding { left: 8.0 + GUTTER, top: 16.0, bottom: 16.0, right: 8.0 })
                .style(row_style(Color::TRANSPARENT, None))
                .into(),
        });
    }
    // 가로 스크롤 유무(None/Some)와 무관하게 head/body 두 scrollable 트리 구조를 고정해
    // 상세 패널을 여닫아도 body 의 세로 스크롤 위치(offset_y)가 유지되고,
    // 세로 스크롤바가 뷰포트 오른쪽 가장자리 안에 항상 남도록 한다.
    let (table_w, head_dir, body_dir) = match layout.scroll_table_w {
        Some(w) => (
            Length::Fixed(w),
            scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden()),
            scrollable::Direction::Both {
                vertical: scrollable::Scrollbar::new().width(6).scroller_width(6).margin(1),
                horizontal: scrollable::Scrollbar::new().width(6).scroller_width(6).margin(1),
            },
        ),
        None => (
            Length::Fill,
            scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()),
            crate::shell::thin_scrollbar(),
        ),
    };
    let head_scroll = scrollable(head.width(table_w))
        .id(LIST_HEAD_SCROLL_ID)
        .width(Length::Fill)
        .height(Length::Shrink)
        .direction(head_dir)
        .on_scroll(Message::ListHeadScrolled)
        .style(crate::shell::scroll_style(app.pal));
    let body_scroll = scrollable(
        body.width(table_w)
            .padding(Padding { bottom: 120.0, ..Padding::ZERO }),
    )
    .id(LIST_BODY_SCROLL_ID)
    .width(Length::Fill)
    .height(Length::Fill)
    .direction(body_dir)
    .on_scroll(Message::ListBodyScrolled)
    .style(crate::shell::scroll_style(app.pal));
    let inner = column![head_scroll, body_scroll].width(Length::Fill).height(Length::Fill);
    container(inner)
        .padding(Padding { left: 0.0, right: 24.0, ..Padding::ZERO })
        .into()
}

/// 새 섹션 이름 입력(Enter 로 만들기, Esc 로 취소)
fn section_input<'a>(app: &'a App, value: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    container(
        text_input(if ko { "섹션 이름" } else { "Untitled section" }, value)
            .id(SECTION_INPUT_ID)
            .on_input(Message::SectionEdited)
            .on_submit(Message::SectionSubmit)
            .size(16)
            .padding([4, 8])
            .font(theme::medium())
            .style(move |_, _| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 6.0.into(), width: 1.0, color: pal.primary_bg },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            }),
    )
    .width(Length::Fixed(360.0))
    .padding(Padding { left: 26.0 + GUTTER, top: 9.0, bottom: 8.0, right: 0.0 })
    .into()
}

fn section_header<'a>(app: &'a App, gid: String, name: String, collapsed: bool, deletable: bool, url: String) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let real = !gid.starts_with(crate::viewopts::GROUP_PREFIX);
    let toggle_btn = button(container((if collapsed { Icon::TriangleRight } else { Icon::Triangle }).view(16.0, pal.text_weak)).center(Length::Fill))
        .on_press(Message::ToggleSection(gid.clone()))
        .width(Length::Fixed(24.0))
        .height(Length::Fixed(24.0))
        .padding(0)
        .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
    let toggle = widgets::tip_top(
        pal,
        toggle_btn,
        if collapsed {
            if ko { "이 그룹 펼치기" } else { "Expand this group" }
        } else if ko {
            "이 그룹 접기"
        } else {
            "Collapse this group"
        },
    );
    let renaming = app.renaming_section.as_ref().filter(|(g, _)| *g == gid);
    // 웹: 섹션 이름을 누르면 그 자리에서 이름 바꾸기(묶음 이름은 바꿀 수 없음)
    let header_over = app.dragging.is_some() && app.drag_over.as_deref() == Some(format!("section:{gid}").as_str());
    let title: Element<Message> = match renaming {
        Some((_, value)) => text_input("", value)
            .id(SECTION_RENAME_ID)
            .on_input(Message::SectionRenameEdited)
            .on_submit(Message::SectionRenameSubmit)
            .size(16)
            .padding([2, 6])
            .font(theme::medium())
            .width(Length::Fixed(360.0))
            .style(move |_, _| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 6.0.into(), width: 1.0, color: pal.primary_bg },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None if real => button(t(name, (16.0, 24.0), if header_over { pal.primary_text } else { pal.text }, theme::medium()))
            .on_press(Message::StartRenameSection(gid.clone()))
            .padding([0, 4])
            .style(widgets::ghost_style(pal, 4.0, pal.text))
            .into(),
        None => button(t(name, (16.0, 24.0), if header_over { pal.primary_text } else { pal.text }, theme::medium())).on_press(Message::ToggleSection(gid.clone())).padding([0, 4]).style(row_style(Color::TRANSPARENT, None)).into(),
    };
    let mut r = row![toggle, title].spacing(2).align_y(Alignment::Center);
    let menu_open = app.section_menu.as_deref() == Some(gid.as_str());
    if real && (app.section_hover.as_deref() == Some(gid.as_str()) || menu_open) {
        r = r.push(widgets::tip_top(
            pal,
            widgets::icon_button(pal, Icon::Plus, 14.0, 24.0, Message::StartAddTop(gid.clone())),
            if ko { "섹션에 작업 추가" } else { "Add task to section" },
        ));
        let empty = deletable;
        let more_btn = widgets::icon_button(pal, Icon::More, 14.0, 24.0, Message::SectionMenu(if menu_open { None } else { Some(gid.clone()) }));
        let more: Element<Message> = if menu_open {
            more_btn
        } else {
            widgets::tip_top(pal, more_btn, if ko { "섹션 더보기" } else { "More section actions" })
        };
        let menu = menu_open.then(|| crate::toolbar::section_menu(app, &gid, empty, deletable, Some(url).filter(|u| !u.is_empty())));
        r = r.push(crate::popover::popover(more, menu, Message::SectionMenu(None)));
    }
    let header_box = container(r)
        .width(Length::Fill)
        .height(Length::Fixed(ROW_H + 17.0))
        .padding(Padding { left: 4.0 + GUTTER, top: 4.0, ..Padding::ZERO })
        .center_y(Length::Fixed(ROW_H + 17.0));
    let body: Element<Message> = if header_over {
        column![
            header_box,
            container(space()).width(Length::Fill).height(Length::Fixed(2.0)).style(move |_| container::Style {
                background: Some(Background::Color(pal.primary_bg)),
                ..Default::default()
            }),
        ]
        .into()
    } else {
        header_box.into()
    };
    let with_drag: Element<Message> = if real {
        mouse_area(body).on_enter(Message::DragOverSection(gid.clone())).into()
    } else {
        body
    };
    mouse_area(with_drag)
        .on_enter(Message::SectionHover(Some(gid.clone())))
        .on_exit(Message::SectionUnhover(gid.clone()))
        .into()
}

/// 커스텀 상태 배지(웹: 16×16, 상태 약어, 상태 색 배경). 완료된 커스텀 상태도 웹처럼 배지를 유지하고 살짝 흐린다.
pub fn status_badge<'a>(pal: crate::theme::Palette, st: &crate::ipc::CustomStatus, completed: bool, size: f32) -> Element<'a, Message> {
    let (mut bg, fg) = theme::custom_status_colors(Some(st.color.as_str()), &pal);
    if completed {
        bg = bg.scale_alpha(0.65);
    }
    let ch: String = if st.abbr.is_empty() { st.name.chars().take(1).collect() } else { st.abbr.clone() };
    let badge = container(t(ch, (size * 0.75, size), fg, theme::medium()))
        .center(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border { radius: 3.0.into(), ..Border::default() },
            ..Default::default()
        });
    if st.name.is_empty() {
        badge.into()
    } else {
        widgets::tip_top(pal, badge, st.name.clone())
    }
}

/// 커스텀 작업 유형 상태 배지. 상태가 없으면 체크 원(목록·홈: 툴팁 없음).
pub fn status_mark<'a>(app: &'a App, task: &'a TaskRow, size: f32) -> Element<'a, Message> {
    if let Some(st) = task.custom_status.as_ref().filter(|s| !s.name.is_empty()) {
        return status_badge(app.pal, st, task.completed, size);
    }
    check(app, task, size, false)
}

/// 보드 카드용 상태 배지(미완료 체크 원에 1000ms 지연 "Mark task complete" 툴팁).
fn status_mark_board<'a>(app: &'a App, task: &'a TaskRow, size: f32) -> Element<'a, Message> {
    if let Some(st) = task.custom_status.as_ref().filter(|s| !s.name.is_empty()) {
        return status_badge(app.pal, st, task.completed, size);
    }
    check(app, task, size, true)
}

fn check<'a>(app: &'a App, task: &'a TaskRow, size: f32, board_tip: bool) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let completed = task.completed;
    let icon_el: Element<Message> = if completed {
        Icon::CheckCircleFilled.view(size, pal.success_icon).into()
    } else if task.resource_subtype == "milestone" {
        Icon::Milestone.view_hover(size, pal.icon, pal.success_icon).into()
    } else {
        Icon::CheckCircle.view_hover(size, pal.icon, pal.success_icon).into()
    };
    let btn = button(icon_el)
        .on_press(Message::ToggleComplete(task.gid.clone(), !completed))
        .padding(0)
        .style(move |_, st| button::Style {
            background: if matches!(st, button::Status::Hovered) {
                Some(Background::Color(if completed { pal.bg_hover } else { pal.success_bg }))
            } else {
                None
            },
            text_color: pal.icon,
            border: Border { radius: (size / 2.0).into(), ..Border::default() },
            ..Default::default()
        });
    if board_tip && !completed {
        widgets::tip_top_delay(pal, btn, if ko { "작업 완료로 표시" } else { "Mark task complete" }, 1000)
    } else {
        btn.into()
    }
}

pub fn due_text<'a>(app: &'a App, due: Option<&str>) -> Element<'a, Message> {
    let pal = app.pal;
    match due {
        Some(d) => {
            let (label, tone) = dates::due_label(d, app.s, app.lang, dates::today());
            let color = match tone {
                DueTone::Overdue => pal.danger_text,
                DueTone::Soon => pal.success_text,
                DueTone::Normal => pal.text_weak,
            };
            t(label, ty::BODY, color, theme::regular()).into()
        }
        None => Icon::DueEmpty.view(24.0, pal.icon).into(),
    }
}

/// 마감일 칸의 모양. 웹에서 잰 곳(목록 줄·보드 카드 — docs/PARITY.md §9)만 웹 값으로 그리고, 못 잰 곳은 예전 모양을 둔다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DueLook {
    /// 목록의 마감일 열(열 폭). 12px, 한 줄에 안 들어가는 범위는 두 줄로 접는다.
    List(f32),
    /// 보드 카드. 12px 한 줄.
    Card,
    /// 패널의 하위 작업 줄(웹 미측정 — 14px, 약한 글자색, 시각 항상).
    PaneSubtask,
}

/// 목록 마감일 열에서 글자가 쓸 수 있는 폭을 뺀 나머지: 왼쪽 8(칸 4 + 버튼 4), 오른쪽 6(버튼 4 + 칸 2).
/// 웹은 120px 칸에서 글자가 왼쪽 8.6px 에서 시작하고 최대 106px 까지 쓴다.
const DUE_INSET: f32 = 14.0;

/// 12px 날짜 글의 대략 폭(px). 날짜에는 좁은 글자(공백·쉼표·콜론)가 많아 글자 수 평균(`widgets::fits`)으로는
/// 한 줄/두 줄 경계가 어긋난다. 글자 종류별 폭은 웹 실측 폭에 맞췄다: "Today" 32, "Tomorrow 10:00am" 103,
/// "Nov 28 – Dec 16" 89, "Dec 7 – Today 11:50pm" 126, "Dec 20, 2025 – Today" 117 (오차 ±3px).
/// 앱 글꼴은 웹보다 약 4% 넓다(캡처 실측: "Tomorrow 10:00am" 107px). 칸 끝까지는 111px 라 한 줄 판정(105px 이하)을
/// 통과한 글은 잘리지 않는다 — `DUE_INSET` 이나 칸 여백을 바꾸면 이 여유를 다시 캡처로 확인한다.
pub(crate) fn due_text_px(s: &str) -> f32 {
    s.chars()
        .map(|c| match c {
            ' ' | ',' | '.' | ':' => 3.3,
            '–' | '…' => 6.6,
            '0'..='9' => 6.9,
            'i' | 'j' | 'l' | 't' | 'f' | 'r' => 4.0,
            'm' | 'w' => 9.5,
            'M' | 'W' => 11.0,
            'A'..='Z' => 7.6,
            // 한글: 앱 캡처 실측("일요일" 31px, "2026년 10월 31일" 95px)
            c if (c as u32) >= 0x1100 => 10.5,
            _ => 6.2,
        })
        .sum()
}

/// 마감일 열(폭 `col_w`)에 한 줄로 들어가는가.
/// 기본 폭에서는 웹처럼 "Tomorrow 10:00am"·"Nov 28 – Dec 16" 은 한 줄, "Dec 7 – Today 11:50pm" 은 두 줄이 된다.
pub(crate) fn due_fits(s: &str, col_w: f32) -> bool {
    due_text_px(s) <= col_w - DUE_INSET
}

/// 안 들어가는 글의 끝을 `…` 로 줄인다(들어가면 그대로).
pub(crate) fn due_ellipsize(s: &str, col_w: f32) -> String {
    if due_fits(s, col_w) {
        return s.to_string();
    }
    let budget = col_w - DUE_INSET - due_text_px("…");
    let mut used = 0.0;
    let mut out = String::new();
    for c in s.chars() {
        used += due_text_px(c.encode_utf8(&mut [0; 4]));
        if used > budget {
            break;
        }
        out.push(c);
    }
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

/// 마감일 칸: 누르면 날짜·시각 선택 팝오버(웹: 빈 마감일에만 "Add due date" 툴팁).
/// 목록 열에서 한 줄에 안 들어가는 범위는 웹처럼 시작 날짜 / `– 끝` 두 줄로 접고, 그 한 줄조차 안 들어가는
/// 좁은 열에서만 `…` 로 줄이고 전체를 툴팁에 둔다.
pub fn due_cell<'a>(app: &'a App, task: &'a TaskRow, anchor: crate::picker::Anchor, look: DueLook) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let open = app.due_picker.as_ref().filter(|p| p.gid == task.gid && p.anchor == anchor);
    let time = if look == DueLook::PaneSubtask { dates::TimeShown::Always } else { dates::TimeShown::TodayTomorrow };
    let due = dates::due_parts(task.start_on.as_deref(), task.due_on.as_deref(), task.due_at.as_deref(), app.s, app.lang, dates::now(), time);
    let has_date = due.is_some();
    let mut cut_full: Option<String> = None;
    let label: Element<Message> = match due {
        Some(due) => {
            let color = match due.tone {
                DueTone::Overdue => pal.danger_text,
                DueTone::Soon => pal.success_text,
                // 웹 목록·보드: 기본 글자색(--color-text)
                DueTone::Normal if look == DueLook::PaneSubtask => pal.text_weak,
                DueTone::Normal => pal.text,
            };
            let full = due.one_line();
            match look {
                DueLook::PaneSubtask => t(full, ty::BODY, color, theme::regular()).into(),
                DueLook::Card => t(full, ty::SMALL, color, theme::regular()).into(),
                DueLook::List(w) => {
                    let mut fit = |line: String| {
                        if due_fits(&line, w) {
                            line
                        } else {
                            cut_full = Some(full.clone());
                            due_ellipsize(&line, w)
                        }
                    };
                    match &due.start {
                        Some(start) if !due_fits(&full, w) => {
                            // 줄 높이 14px × 2 — 36px 줄 안에 들어간다(웹도 14px)
                            let lh = (ty::SMALL.0, 14.0);
                            let (first, second) = (fit(start.clone()), fit(due.second_line()));
                            column![t(first, lh, color, theme::regular()), t(second, lh, color, theme::regular())].into()
                        }
                        _ => t(fit(full.clone()), ty::SMALL, color, theme::regular()).into(),
                    }
                }
            }
        }
        None => Icon::DueEmpty.view_hover(24.0, pal.icon, pal.icon_hover).into(),
    };
    let base = button(label)
        .on_press(Message::OpenDuePicker(task.gid.clone(), anchor))
        .padding([2, 4])
        .style(widgets::ghost_style(pal, 4.0, pal.text_weak));
    let trigger: Element<Message> = match cut_full {
        Some(full) if open.is_none() => widgets::tip_top(pal, base, full),
        _ if open.is_some() || has_date => base.into(),
        _ => widgets::tip_top(pal, base, if ko { "마감일 추가" } else { "Add due date" }),
    };
    crate::popover::popover(
        trigger,
        open.map(|p| crate::picker::view_full(app, p, task.start_on.as_deref(), task.due_on.as_deref(), task.due_at.as_deref())),
        Message::CloseDuePicker,
    )
    .into()
}

/// 마감일 열의 칸. 글자가 웹처럼 칸 왼쪽 8px 에서 시작하도록 다른 칸(8)보다 여백이 좁다(버튼 여백 4 가 더해진다).
fn due_col_cell<'a>(content: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    container(content)
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .padding(iced::Padding { top: 0.0, right: 2.0, bottom: 0.0, left: 4.0 })
        .center_y(Length::Fill)
        .clip(true)
        .into()
}

fn cell<'a>(content: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    container(content)
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .padding([0, 8])
        .center_y(Length::Fill)
        .clip(true)
        .into()
}

/// 좋아요 수(내가 눌렀으면 웹처럼 파란 꽉 찬 엄지, 툴팁 없음)
fn like_count<'a>(app: &'a App, task: &TaskRow) -> Element<'a, Message> {
    if !task.liked {
        return count(app, task.num_likes, Icon::Like);
    }
    let c = app.pal.primary_text;
    row![t(task.num_likes.to_string(), ty::SMALL, c, theme::regular()), Icon::LikeFilled.view(12.0, c)].spacing(2).align_y(Alignment::Center).into()
}

fn count<'a>(app: &'a App, n: u32, icon: Icon) -> Element<'a, Message> {
    let pal = app.pal;
    row![t(n.to_string(), ty::SMALL, pal.text_weak, theme::regular()), icon.view(12.0, pal.text_weak)]
        .spacing(2)
        .align_y(Alignment::Center)
        .into()
}

fn count_tip<'a>(app: &'a App, n: u32, icon: Icon, label: &'a str) -> Element<'a, Message> {
    widgets::tip_top(app.pal, count(app, n, icon), label)
}

/// 웹 칩: 회색 바탕 r4, 색 사각형(아이콘 포함) 14 r3 + 이름 14px.
pub fn project_chip_icon<'a>(app: &'a App, name: &str, color: Option<&str>, icon: Option<&str>) -> Element<'a, Message> {
    project_chip_icon_max(app, name, color, icon, 16)
}

fn project_chip_icon_max<'a>(app: &'a App, name: &str, color: Option<&str>, icon: Option<&str>, max_chars: usize) -> Element<'a, Message> {
    let pal = app.pal;
    let mark: Element<Message> = match icon.filter(|s| !s.is_empty()) {
        Some(ic) => crate::shell::project_icon(color, Some(ic), 14.0, 9.0, 3.0),
        None => widgets::swatch(color, 12.0, 3.0),
    };
    container(
        row![mark, t(ellipsize(name, max_chars), (14.0, 20.0), pal.nav_text, theme::regular())]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([1, 6])
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.bg_medium)),
        border: Border { radius: 4.0.into(), ..Border::default() },
        ..Default::default()
    })
    .into()
}

/// 태그 알약(색상 반영)
pub fn tag_pill<'a>(pal: crate::theme::Palette, name: &str, color: Option<&str>) -> Element<'a, Message> {
    tag_pill_max(pal, name, color, 14)
}

fn tag_pill_max<'a>(pal: crate::theme::Palette, name: &str, color: Option<&str>, max_chars: usize) -> Element<'a, Message> {
    let (bg, fg) = theme::project_chip(color, pal.dark);
    let pill = container(t(ellipsize(name, max_chars), ty::SMALL, fg, theme::regular()))
        .padding([1, 7])
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border { radius: 10.0.into(), ..Border::default() },
            ..Default::default()
        });
    widgets::tip_if_truncated(pal, pill, name, max_chars, iced::widget::tooltip::Position::Top)
}

/// 프로젝트 커스텀 필드 셀(읽기 + 인라인 편집)
pub fn cf_cell<'a>(app: &'a App, task_gid: &str, def: &'a CustomField, val: Option<&'a CustomField>) -> Element<'a, Message> {
    cf_cell_w(app, task_gid, def, val, None)
}

fn cf_cell_w<'a>(app: &'a App, task_gid: &str, def: &'a CustomField, val: Option<&'a CustomField>, col_w: Option<f32>) -> Element<'a, Message> {
    let pal = app.pal;
    let f = val.unwrap_or(def);
    let kind = if !f.kind.is_empty() { f.kind.as_str() } else { def.kind.as_str() };
    let opts = if !f.enum_options.is_empty() { &f.enum_options } else { &def.enum_options };
    let tg = task_gid.to_string();
    let fg = def.gid.clone();
    let enum_max = col_w.map(|w| chars_for(w, 34.0, 7.2, 4, 60)).unwrap_or(14);
    let multi_max = col_w.map(|w| chars_for(w / 2.0, 22.0, 7.2, 4, 30)).unwrap_or(12);
    let multi_count = col_w.map(|w| if w >= 260.0 { 4 } else if w >= 190.0 { 3 } else { 2 }).unwrap_or(2);
    let text_max = col_w.map(|w| chars_for(w, 28.0, 7.2, 4, 80)).unwrap_or(16);

    match kind {
        "enum" | "multi_enum" => {
            let open = app.cf_menu.as_ref().is_some_and(|(t, c)| t == task_gid && c == &def.gid);
            let display: Element<Message> = if kind == "multi_enum" && !f.multi_enum_values.is_empty() {
                let mut r = row![].spacing(4).align_y(Alignment::Center);
                for ev in f.multi_enum_values.iter().take(multi_count) {
                    r = r.push(widgets::project_chip(pal, &ellipsize(&ev.name, multi_max), ev.color.as_deref()));
                }
                if f.multi_enum_values.len() > multi_count {
                    r = r.push(t(format!("+{}", f.multi_enum_values.len() - multi_count), ty::SMALL, pal.text_weak, theme::regular()));
                }
                r.into()
            } else if let Some(dv) = f.display_value.as_deref().filter(|s| !s.is_empty()) {
                widgets::project_chip(pal, &ellipsize(dv, enum_max), f.enum_color.as_deref())
            } else {
                t("—", ty::SMALL, pal.text_disabled, theme::regular()).into()
            };
            let btn = button(display)
                .on_press(Message::CfOpenMenu(if open { None } else { Some((tg.clone(), fg.clone())) }))
                .padding([2, 4])
                .style(widgets::ghost_style(pal, 4.0, pal.text));
            let menu = open.then(|| {
                let ko = app.lang == crate::i18n::Lang::Ko;
                let mut col = column![].padding(4).spacing(2);
                if kind == "enum" {
                    col = col.push(
                        button(t(if ko { "— (비우기)" } else { "— (Clear)" }, ty::SMALL, pal.text_weak, theme::regular()))
                            .on_press(Message::CfSetEnum(tg.clone(), fg.clone(), None))
                            .width(Length::Fill)
                            .padding([6, 8])
                            .style(widgets::ghost_style(pal, 4.0, pal.text_weak)),
                    );
                }
                for opt in opts.iter().filter(|o| o.enabled) {
                    let selected = if kind == "multi_enum" {
                        f.multi_enum_values.iter().any(|v| v.gid == opt.gid)
                    } else {
                        f.enum_value_gid.as_deref() == Some(opt.gid.as_str())
                    };
                    let msg = if kind == "multi_enum" {
                        Message::CfToggleMultiEnum(tg.clone(), fg.clone(), opt.gid.clone())
                    } else {
                        Message::CfSetEnum(tg.clone(), fg.clone(), Some(opt.gid.clone()))
                    };
                    col = col.push(
                        button(
                            row![
                                container(if selected { Element::from(Icon::Check.view(12.0, pal.text)) } else { space().width(12).into() }).width(Length::Fixed(14.0)),
                                widgets::project_chip(pal, &ellipsize(&opt.name, 22), opt.color.as_deref()),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .on_press(msg)
                        .width(Length::Fill)
                        .padding([4, 8])
                        .style(widgets::ghost_style(pal, 4.0, pal.text)),
                    );
                }
                container(scrollable(col).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(pal)))
                    .width(Length::Fixed(220.0))
                    .max_height(260.0)
                    .style(widgets::menu_style(pal))
                    .into()
            });
            crate::popover::popover(btn, menu, Message::CfOpenMenu(None)).into()
        }
        "text" | "number" | "date" => {
            if let Some((_, _, v)) = app.cf_edit.as_ref().filter(|(t, c, _)| t == task_gid && c == &def.gid) {
                return text_input("", v)
                    .id(CF_EDIT_ID)
                    .on_input(Message::CfEditChanged)
                    .on_submit(Message::CfEditSubmit)
                    .size(13)
                    .padding([2, 6])
                    .width(Length::Fill)
                    .into();
            }
            let cur = match kind {
                "number" => f.number_value.map(|n| if n.fract() == 0.0 { format!("{}", n as i64) } else { n.to_string() }).or_else(|| f.display_value.clone()).unwrap_or_default(),
                "date" => f.date_value.clone().or_else(|| f.display_value.clone()).unwrap_or_default(),
                _ => f.text_value.clone().or_else(|| f.display_value.clone()).unwrap_or_default(),
            };
            let shown = f.display_value.as_deref().filter(|s| !s.is_empty()).unwrap_or("—");
            let color = if shown == "—" { pal.text_disabled } else { pal.text };
            button(t(ellipsize(shown, text_max), ty::SMALL, color, theme::regular()))
                .on_press(Message::CfStartEdit(tg, fg, cur))
                .padding([2, 4])
                .style(widgets::ghost_style(pal, 4.0, color))
                .into()
        }
        _ => {
            let shown = f.display_value.as_deref().filter(|s| !s.is_empty()).unwrap_or("—");
            t(ellipsize(shown, text_max), ty::SMALL, if shown == "—" { pal.text_disabled } else { pal.text_weak }, theme::regular()).into()
        }
    }
}

fn task_row<'a>(app: &'a App, task: &'a TaskRow, layout: &TableLayout<'a>) -> Element<'a, Message> {
    let pal = app.pal;
    let selected = app.tab().pane.as_deref() == Some(task.gid.as_str()) || app.tab().selected.as_deref() == Some(task.gid.as_str()) || app.multi.contains(&task.gid);
    let name_color = if task.completed { pal.text_weak } else { pal.text };
    let renaming = app.renaming.as_ref().filter(|(g, _)| *g == task.gid).map(|(_, v)| v.as_str());
    let hovered = app.hovered.as_deref() == Some(task.gid.as_str());
    let ko = app.lang == crate::i18n::Lang::Ko;
    let open = app.expanded.contains(&task.gid);
    // 하위 작업이 모두 완료면 웹처럼 ▸ 도 없다(숫자를 받은 뒤)
    let open_subs = app.counts.get(&task.gid).map(|c| c.open_subtasks).unwrap_or(task.num_subtasks);
    let expander: Element<Message> = if open_subs > 0 {
        button(container((if open { Icon::Triangle } else { Icon::TriangleRight }).view_hover(14.0, pal.text_weak, pal.icon_hover)).center(Length::Fill))
            .on_press(Message::ToggleSubtasks(task.gid.clone()))
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 4.0, pal.text_weak))
            .into()
    } else {
        space().width(20).into()
    };
    let mut left_part = row![
        space().width(28),
        expander,
        status_mark(app, task, 16.0),
        space().width(8),
    ]
    .align_y(Alignment::Center);
    let row_sec_open = app.row_section_menu.as_deref() == Some(task.gid.as_str());
    let sections = app.current_list().map(|l| l.sections.as_slice()).unwrap_or(&[]);
    let show_actions = renaming.is_none() && (hovered || selected || row_sec_open);
    let actions_w = if show_actions {
        if !sections.is_empty() { 62.0 } else { 36.0 }
    } else {
        0.0
    };
    let parent_max = ((layout.name_w - 220.0) / 14.0).floor().clamp(0.0, 24.0) as usize;
    let shown_parent = task.parent.as_ref().filter(|_| parent_max >= 1).map(|p| format!("‹ {}", ellipsize(&p.name, parent_max)));
    let parent_w = shown_parent.as_deref().map_or(0.0, |s| 8.0 + 14.0 + crate::widgets::text_units(s) as f32 * 0.75);
    // 웹: 이름을 누르면 그 자리에서 편집, Enter 저장 + 아래 새 줄
    let known = app.counts.get(&task.gid);
    let subs = known.map(|c| c.open_subtasks).unwrap_or(task.num_subtasks);
    let counts_w = counts_width(&[task.num_likes, known.map_or(0, |c| c.comments), subs, known.map_or(0, |c| c.attachments)]);
    let name_max = row_name_chars(layout.name_w, counts_w + parent_w + actions_w);
    let name_el: Element<Message> = match renaming {
        Some(value) => text_input("", value)
            .id(RENAME_ID)
            .on_input(Message::RenameEdited)
            .on_submit(Message::RenameSubmit)
            .size(14)
            .padding([1, 4])
            .font(theme::regular())
            .width(Length::Fixed((layout.name_w - 90.0).clamp(160.0, 800.0)))
            .style(move |_, _| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 2.0.into(), width: 1.0, color: pal.border_hover },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None => button(t(ellipsize(&task.name, name_max), (14.0, 20.0), name_color, theme::regular()))
            .on_press(Message::StartRename(task.gid.clone()))
            .padding(0)
            .style(row_style(Color::TRANSPARENT, None))
            .into(),
    };
    left_part = left_part.push(name_el);
    if let Some(p_text) = shown_parent {
        left_part = left_part.push(space().width(8));
        left_part = left_part.push(t(p_text, (14.0, 20.0), pal.text_weak, theme::regular()));
    }
    // 웹: 👍 · 💬 · ⧉(미완료 하위 작업) · 📎. 하위작업 수만 "View subtasks" 툴팁.
    let mut counts = row![].spacing(8).align_y(Alignment::Center);
    let mut has_counts = false;
    if task.num_likes > 0 {
        counts = counts.push(like_count(app, task));
        has_counts = true;
    }
    if let Some(c) = known.filter(|c| c.comments > 0) {
        counts = counts.push(count(app, c.comments, Icon::Comment2));
        has_counts = true;
    }
    if subs > 0 {
        counts = counts.push(count_tip(app, subs, Icon::Subtask, if ko { "하위 작업 보기" } else { "View subtasks" }));
        has_counts = true;
    }
    if let Some(c) = known.filter(|c| c.attachments > 0) {
        counts = counts.push(count(app, c.attachments, Icon::Attach));
        has_counts = true;
    }
    if has_counts {
        left_part = left_part.push(space().width(8)).push(counts);
    }
    // 좌측(이름·상위 작업·카운트)은 남은 폭(Fill) 안에서 잘리고, 우측 액션 버튼은 항상 고정 크기를 확보한다.
    let mut name_cell = row![
        container(left_part).width(Length::Fill).height(Length::Fill).center_y(Length::Fill).clip(true),
    ]
    .align_y(Alignment::Center);
    if show_actions {
        name_cell = name_cell.push(space().width(4));
        if !sections.is_empty() {
            let move_btn = button(container(Icon::Sort.view_hover(14.0, pal.icon, pal.icon_hover)).center(Length::Fill))
                .on_press(Message::RowSectionMenu(if row_sec_open { None } else { Some(task.gid.clone()) }))
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(widgets::ghost_style(pal, 4.0, pal.icon));
            let move_anchor: Element<Message> = if row_sec_open {
                move_btn.into()
            } else {
                widgets::tip_top_k(
                    pal,
                    move_btn,
                    if ko { "섹션 간 작업 이동" } else { "Move tasks between sections" },
                    &["Tab", "U"],
                )
            };
            let menu = row_sec_open.then(|| {
                let mut col = column![].spacing(0).padding(4);
                for sec in sections {
                    let on = task.section_gid.as_deref() == Some(sec.gid.as_str());
                    col = col.push(
                        button(
                            row![
                                container(if on { Element::from(Icon::Check.view(12.0, pal.text)) } else { space().width(12).into() }).width(Length::Fixed(14.0)),
                                t(ellipsize(&sec.name, 28), ty::BODY, pal.text, theme::regular()),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .height(Length::Fill),
                        )
                        .on_press(Message::PaneMoveSection(task.gid.clone(), sec.gid.clone()))
                        .width(Length::Fill)
                        .height(Length::Fixed(32.0))
                        .padding([0, 8])
                        .style(widgets::ghost_style(pal, 6.0, pal.text)),
                    );
                }
                container(col).width(Length::Fixed(240.0)).style(widgets::menu_style(pal)).into()
            });
            name_cell = name_cell.push(crate::popover::popover(move_anchor, menu, Message::RowSectionMenu(None)));
            name_cell = name_cell.push(space().width(2));
        }
        let details_btn = button(container(Icon::ChevronRight.view_hover(14.0, pal.icon, pal.icon_hover)).center(Length::Fill))
            .on_press(Message::OpenTask(task.gid.clone()))
            .width(Length::Fixed(24.0))
            .height(Length::Fixed(24.0))
            .padding(0)
            .style(widgets::ghost_style(pal, 4.0, pal.icon));
        #[cfg(test)]
        let details_btn = container(details_btn).id(iced::widget::Id::from(format!("details-btn-{}", task.gid)));
        name_cell = name_cell.push(widgets::tip_top(pal, details_btn, if ko { "상세" } else { "Details" }));
        name_cell = name_cell.push(space().width(8));
    }
    // 끌기 손잡이(행에 마우스가 있을 때만, 툴팁 없음)
    let handle: Element<Message> = if hovered && app.dragging.is_none() && app.view_opts().custom_order() {
        mouse_area(container(Icon::Grip.view_hover(14.0, pal.icon, pal.icon_hover)).center(Length::Fixed(GUTTER)).height(Length::Fill))
            .on_press(Message::DragStart(task.gid.clone()))
            .interaction(iced::mouse::Interaction::Grab)
            .into()
    } else {
        space().width(GUTTER).into()
    };
    let mut r = row![handle, container(name_cell).width(layout.name_len).height(Length::Fill).center_y(Length::Fill).clip(true)];
    let ws_name = app.me.as_ref().map(|m| m.workspace.name.as_str()).unwrap_or("");
    let dim_text = if task.completed { pal.text_weak } else { pal.text };
    for &(c, w) in &layout.cols {
        let date_cell = |d: Option<&str>, with_time_tip: bool| -> Element<Message> {
            match d.and_then(crate::dates::parse) {
                Some(parsed) => {
                    let el: Element<Message> = t(crate::dates::absolute(parsed, app.lang, crate::dates::today()), ty::SMALL, dim_text, theme::regular()).into();
                    if with_time_tip && let Some(raw) = d {
                        let abs = crate::dates::absolute_time(raw, app.lang);
                        if !abs.is_empty() {
                            return widgets::tip_top(pal, el, abs);
                        }
                    }
                    el
                }
                None => space().into(),
            }
        };
        let content: Element<Message> = match c {
            Col::CreatedBy => match &task.created_by {
                Some(a) => {
                    let max_n = chars_for(w, 48.0, 8.0, 3, 60);
                    row![app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0), t(ellipsize(&a.name, max_n), ty::BODY, dim_text, theme::regular())]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into()
                }
                None => space().into(),
            },
            Col::StartDate => date_cell(task.start_on.as_deref(), false),
            Col::CreatedOn => date_cell(Some(task.created_at.as_str()), true),
            Col::Modified => date_cell(Some(task.modified_at.as_str()), true),
            Col::CompletedOn => date_cell(task.completed_at.as_deref(), false),
            Col::Due => due_cell(app, task, crate::picker::Anchor::Row, DueLook::List(w)),
            Col::Collab => {
                let mut av = row![].spacing(-3.0);
                // 웹: 담당자(보통 나)를 뺀 협업자만, 묶음 전체에 이름을 한 줄에 하나씩 툴팁
                let skip = task.assignee.as_ref().map(|a| a.gid.as_str()).unwrap_or("");
                let others: Vec<_> = task.followers.iter().filter(|f| f.gid != skip).collect();
                let max_av = (((w - 24.0) / 21.0).floor() as usize).clamp(1, 12);
                for f in others.iter().take(max_av) {
                    av = av.push(app.avatar(&f.gid, &f.name, f.photo.as_deref(), 24.0));
                }
                if others.len() > max_av {
                    av = av.push(t(format!(" +{}", others.len() - max_av), ty::SMALL, pal.text_weak, theme::regular()));
                }
                if others.is_empty() {
                    av.into()
                } else {
                    let names: Vec<&str> = others.iter().map(|f| f.name.as_str()).collect();
                    widgets::tip_top(pal, av, names.join("\n"))
                }
            }
            Col::Projects => {
                // 하위 작업이면 parent_projects 도 표시(웹 내 작업과 동일)
                let list_p = if !task.projects.is_empty() { &task.projects } else { &task.parent_projects };
                match list_p.first() {
                    Some(p) => {
                        let extra = if list_p.len() > 1 { 24.0 } else { 0.0 };
                        let chip_max = chars_for(w, 54.0 + extra, 8.0, 4, 80);
                        let mut pr = row![project_chip_icon_max(app, &p.name, p.color.as_deref(), p.icon.as_deref(), chip_max)]
                            .spacing(4)
                            .align_y(Alignment::Center);
                        if list_p.len() > 1 {
                            pr = pr.push(t(format!("+{}", list_p.len() - 1), ty::SMALL, pal.text_weak, theme::regular()));
                        }
                        widgets::tip_top(
                            pal,
                            pr,
                            if ko {
                                "이 작업은 다음 프로젝트에도 속해 있습니다"
                            } else {
                                "This task is also part of these projects"
                            },
                        )
                    }
                    None => space().into(),
                }
            }
            Col::Tags => {
                let max_tags = if w >= 340.0 { 4 } else if w >= 240.0 { 3 } else { 2 };
                let shown = task.tags.len().min(max_tags).max(1) as f32;
                let tag_max = chars_for(w / shown, 24.0, 7.5, 4, 60);
                let mut tr = row![].spacing(4).align_y(Alignment::Center);
                for g in task.tags.iter().take(max_tags) {
                    tr = tr.push(tag_pill_max(pal, &g.name, g.color.as_deref(), tag_max));
                }
                if task.tags.len() > max_tags {
                    let rest: Vec<&str> = task.tags.iter().skip(max_tags).map(|g| g.name.as_str()).collect();
                    tr = tr.push(widgets::tip_top(
                        pal,
                        t(format!("+{}", task.tags.len() - max_tags), ty::SMALL, pal.text_weak, theme::regular()),
                        rest.join(", "),
                    ));
                }
                tr.into()
            }
            Col::Likes => button(if task.num_likes > 0 { like_count(app, task) } else { Icon::Like.view_hover(12.0, pal.text_disabled, pal.icon_hover).into() })
                .on_press(Message::LikeTask(task.gid.clone()))
                .padding([2, 6])
                .style(widgets::ghost_style(pal, 4.0, pal.icon))
                .into(),
            Col::Visibility => {
                let is_ws = task.visibility == "workspace" || (task.visibility.is_empty() && task.parent.is_none() && !task.projects.is_empty());
                let (icon, label) = match task.visibility.as_str() {
                    "parent" => (Icon::Subtask, app.s.see_parent.to_string()),
                    "workspace" => (Icon::Building, ws_name.to_string()),
                    "collaborators" => (Icon::Users, app.s.collaborators.to_string()),
                    "private" => (Icon::Lock, app.s.only_me.to_string()),
                    _ if task.parent.is_some() => (Icon::Subtask, app.s.see_parent.to_string()),
                    _ if !task.projects.is_empty() => (Icon::Building, ws_name.to_string()),
                    _ if task.followers.len() > 1 => (Icon::Users, app.s.collaborators.to_string()),
                    _ => (Icon::Lock, app.s.only_me.to_string()),
                };
                let vis = row![icon.view(14.0, pal.text_weak), t(label, ty::SMALL, pal.text_weak, theme::regular())]
                    .spacing(4)
                    .align_y(Alignment::Center);
                if is_ws && !ws_name.is_empty() {
                    let tip = if ko {
                        format!("이 작업은 {ws_name}의 모든 사용자에게 표시됩니다.")
                    } else {
                        format!("This task is visible to everyone in {ws_name}.")
                    };
                    widgets::tip_top(pal, vis, tip)
                } else {
                    vis.into()
                }
            }
            Col::Assignee => {
                let max_n = chars_for(w, 48.0, 8.0, 3, 60);
                let inner: Element<Message> = match &task.assignee {
                    Some(a) => row![app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0), t(ellipsize(&a.name, max_n), ty::BODY, dim_text, theme::regular())]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into(),
                    None if hovered => app.empty_avatar(24.0),
                    None => space().into(),
                };
                button(inner)
                    .on_press(Message::OpenAssigneePicker(task.gid.clone()))
                    .padding([2, 4])
                    .style(widgets::ghost_style(pal, 6.0, dim_text))
                    .into()
            }
        };
        r = r.push(widgets::vline(pal.border, ROW_H));
        r = r.push(if c == Col::Due { due_col_cell(content, w) } else { cell(content, w) });
    }
    for &(cf, w) in &layout.cfs {
        let val = task.custom_fields.iter().find(|x| x.gid == cf.gid);
        r = r.push(widgets::vline(pal.border, ROW_H));
        r = r.push(cell(cf_cell_w(app, &task.gid, cf, val, Some(w)), w));
    }
    r = r.push(widgets::vline(pal.border, ROW_H));
    r = r.push(space().width(PLUS_COL));
    if layout.trail > 0.0 {
        r = r.push(space().width(layout.trail));
    }
    if layout.extra_right > 0.0 {
        r = r.push(space().width(layout.extra_right));
    }
    let gid = task.gid.clone();
    let dragged = app.dragging.as_deref() == Some(task.gid.as_str());
    let line_here = app.dragging.is_some() && !dragged && app.drag_over.as_deref() == Some(task.gid.as_str());
    let up = line_here && {
        let order = app.visible_order_pub();
        let d = app.dragging.as_ref().and_then(|g| order.iter().position(|x| x == g));
        let t = order.iter().position(|x| *x == task.gid);
        matches!((d, t), (Some(a), Some(b)) if a > b)
    };
    let menu = (app.context_menu.as_deref() == Some(task.gid.as_str())).then(|| crate::ctxmenu::menu(app, &task.gid));
    let drop_line = || -> Element<Message> {
        container(space()).width(Length::Fill).height(Length::Fixed(2.0)).style(move |_| container::Style { background: Some(Background::Color(pal.primary_bg)), ..Default::default() }).into()
    };
    let mut stackcol = column![];
    if line_here && up {
        stackcol = stackcol.push(drop_line());
    }
    stackcol = stackcol.push(
        button(r.height(Length::Fixed(ROW_H - 1.0)).align_y(Alignment::Center))
            .on_press(Message::RowClick(task.gid.clone()))
            .padding(0)
            .width(Length::Fill)
            .style(row_style(pal.bg_hover, if dragged { Some(pal.bg_strong) } else { selected.then_some(pal.selected_bg) })),
    );
    stackcol = stackcol.push(if line_here && !up { drop_line() } else { row![space().width(GUTTER), widgets::divider(pal.border)].into() });
    let row_el = mouse_area(stackcol)
        .on_enter(Message::Hover(Some(gid.clone())))
        .on_exit(Message::Hover(None));
    crate::popover::context_area(row_el, menu, Message::OpenContextMenu(gid), Message::CloseContextMenu).into()
}

/// 펼친 하위 작업(웹: 30px 들여쓰기, 이름 칸 끝에 담당자 아바타·클릭 편집, 마감일 피커, 마지막에 "Add subtask")
fn subtask_rows<'a>(app: &'a App, parent: &'a TaskRow, layout: &TableLayout<'a>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut col = column![];
    let Some(d) = app.details.get(&parent.gid) else {
        return container(crate::loading::inline(pal, app.loading_phase, app.s.loading))
            .padding(Padding { left: 102.0, top: 8.0, bottom: 8.0, ..Padding::ZERO })
            .into();
    };
    let sub_name_max = subtask_name_chars(layout.name_w);
    // 웹(내 작업 기본 필터: 미완료)처럼 완료된 하위 작업은 숨긴다(이번 세션에 완료한 것은 남김)
    for st in d.subtasks.iter().filter(|s| !s.completed || app.session_completed.contains(&s.gid)) {
        let selected = app.tab().pane.as_deref() == Some(st.gid.as_str()) || app.tab().selected.as_deref() == Some(st.gid.as_str());
        let mut name = row![
            space().width(78 + GUTTER as u32),
            status_mark(app, st, 16.0),
            space().width(8),
            t(ellipsize(&st.name, sub_name_max), (14.0, 20.0), if st.completed { pal.text_weak } else { pal.text }, theme::regular()),
            space::horizontal(),
        ]
        .align_y(Alignment::Center);
        let who: Element<Message> = match &st.assignee {
            Some(a) => app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0),
            None => app.empty_avatar(24.0),
        };
        name = name.push(button(who).on_press(Message::OpenAssigneePicker(st.gid.clone())).padding(0).style(row_style(Color::TRANSPARENT, None)));
        name = name.push(space().width(12));
        let mut r = row![container(name).width(layout.subtask_name_len).height(Length::Fill).center_y(Length::Fill).clip(true)];
        for &(c, w) in &layout.cols {
            let content: Element<Message> = match c {
                Col::Due => due_cell(app, st, crate::picker::Anchor::Row, DueLook::List(w)),
                _ => space().into(),
            };
            r = r.push(widgets::vline(pal.border, ROW_H));
            r = r.push(if c == Col::Due { due_col_cell(content, w) } else { cell(content, w) });
        }
        for &(_, w) in &layout.cfs {
            r = r.push(widgets::vline(pal.border, ROW_H));
            r = r.push(cell(space().into(), w));
        }
        r = r.push(widgets::vline(pal.border, ROW_H));
        r = r.push(space().width(PLUS_COL));
        if layout.trail > 0.0 {
            r = r.push(space().width(layout.trail));
        }
        if layout.extra_right > 0.0 {
            r = r.push(space().width(layout.extra_right));
        }
        col = col.push(column![
            button(r.height(Length::Fixed(ROW_H - 1.0)).align_y(Alignment::Center))
                .on_press(Message::OpenTask(st.gid.clone()))
                .padding(0)
                .width(Length::Fill)
                .style(row_style(pal.bg_hover, selected.then_some(pal.selected_bg))),
            widgets::divider(pal.border),
        ]);
    }
    col = col.push(column![
        button(container(t(app.s.add_subtask, (14.0, 20.0), pal.text_weak, theme::regular())).height(Length::Fixed(ROW_H - 1.0)).center_y(Length::Fixed(ROW_H - 1.0)))
            .on_press(Message::CtxAddSubtask(parent.gid.clone()))
            .padding(Padding { left: 84.0 + GUTTER, ..Padding::ZERO })
            .width(Length::Fill)
            .style(row_style(pal.bg_hover, None)),
        widgets::divider(pal.border),
    ]);
    col.into()
}

fn add_row<'a>(app: &'a App, section: &str, as_input: bool, placeholder: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let editing = app.adding.as_ref().filter(|(s, _)| as_input && s == section);
    let inner: Element<Message> = match editing {
        Some((_, value)) => add_input_with(app, value, placeholder),
        None => t(app.s.add_task_row, ty::BODY, pal.text_disabled, theme::regular()).into(),
    };
    let btn = button(container(inner).height(Length::Fixed(ROW_H)).center_y(Length::Fixed(ROW_H)))
        .padding(Padding { left: 48.0 + GUTTER, right: 8.0, ..Padding::ZERO })
        .width(Length::Fill)
        .style(row_style(pal.bg_hover, None));
    let btn = if editing.is_some() { btn } else { btn.on_press(Message::StartAdd(section.to_string())) };
    btn.into()
}

fn add_input<'a>(app: &'a App, value: &'a str) -> Element<'a, Message> {
    add_input_with(app, value, app.s.add_task_row)
}

fn add_input_with<'a>(app: &'a App, value: &'a str, placeholder: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let icon = match app.add_subtype {
        Some("milestone") => Icon::Milestone,
        Some("approval") => Icon::Approval,
        _ => Icon::CheckCircle,
    };
    row![
        icon.view(16.0, pal.icon),
        text_input(placeholder, value)
            .id(ADD_INPUT_ID)
            .on_input(Message::AddEdited)
            .on_submit(Message::AddSubmit)
            .size(14)
            .padding(0)
            .font(theme::regular())
            .style(move |_, _| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            }),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

// ---------- 보드 (웹 실측: 열 304 + 간격 16, 머리글 상자 48, 본문 상자, 카드 r8 패딩 16) ----------

fn board<'a>(app: &'a App, list: &'a TaskList) -> Element<'a, Message> {
    let pal = app.pal;
    let gray = move |_: &iced::Theme| container::Style {
        background: Some(Background::Color(pal.bg_medium)),
        border: Border { radius: 8.0.into(), ..Border::default() },
        ..Default::default()
    };
    let mut cols = row![].spacing(16).padding(Padding { top: 16.0, left: 24.0, right: 24.0, bottom: 16.0 });
    let real_sections = list.sections.len();
    for (section, rows) in grouped(app, list) {
        let title = if section.gid == NO_SECTION { String::new() } else { section.name.clone() };
        let header_over = app.drag_over.as_deref() == Some(format!("section:{}", section.gid).as_str());
        let real = section.gid != NO_SECTION && !section.gid.starts_with(crate::viewopts::GROUP_PREFIX);
        // 웹: 접힌 열은 좁은 세로 띠(누르면 펼침)
        if app.collapsed.contains(&section.gid) {
            let mut letters = column![t(rows.len().to_string(), (14.0, 20.0), pal.text_weak, theme::regular())].spacing(2).align_x(Alignment::Center);
            for ch in title.chars().take(14) {
                letters = letters.push(t(ch.to_string(), (14.0, 18.0), pal.text, theme::medium()));
            }
            cols = cols.push(
                button(container(letters).padding([12, 0]).center_x(Length::Fill))
                    .on_press(Message::ToggleSection(section.gid.clone()))
                    .width(Length::Fixed(48.0))
                    .height(Length::Fill)
                    .padding(0)
                    .style(move |_, st| button::Style {
                        background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg_medium })),
                        border: Border { radius: 8.0.into(), ..Border::default() },
                        ..Default::default()
                    }),
            );
            continue;
        }
        let renaming = app.renaming_section.as_ref().filter(|(g, _)| *g == section.gid);
        let name: Element<Message> = match renaming {
            Some((_, v)) => text_input("", v)
                .id(SECTION_RENAME_ID)
                .on_input(Message::SectionRenameEdited)
                .on_submit(Message::SectionRenameSubmit)
                .size(16)
                .padding([2, 6])
                .font(theme::medium())
                .width(Length::Fixed(180.0))
                .into(),
            None if real => button(t(ellipsize(&title, 22), (16.0, 24.0), if header_over { pal.primary_text } else { pal.text }, theme::medium()))
                .on_press(Message::StartRenameSection(section.gid.clone()))
                .padding(0)
                .style(row_style(Color::TRANSPARENT, None))
                .into(),
            None => t(ellipsize(&title, 26), (16.0, 24.0), if header_over { pal.primary_text } else { pal.text }, theme::medium()).into(),
        };
        let mut head_row = row![name, t(rows.len().to_string(), (14.0, 20.0), pal.text_weak, theme::regular()), space::horizontal()].spacing(12).align_y(Alignment::Center);
        let menu_open = app.section_menu.as_deref() == Some(section.gid.as_str());
        if real && (app.section_hover.as_deref() == Some(section.gid.as_str()) || menu_open) {
            // 웹: ⇤(열 접기) · + (맨 위에 작업) · ⋯
            let deletable = real_sections > 1 && list.tasks.iter().all(|t| t.section_gid.as_deref() != Some(section.gid.as_str()));
            let url = if list.permalink_url.is_empty() { format!("https://app.asana.com/0/{}/board", list.gid) } else { list.permalink_url.clone() };
            let ko = app.lang == crate::i18n::Lang::Ko;
            let more_btn = widgets::icon_button(pal, Icon::More, 14.0, 24.0, Message::SectionMenu(if menu_open { None } else { Some(section.gid.clone()) }));
            let more: Element<Message> = if menu_open {
                more_btn
            } else {
                widgets::tip_top(pal, more_btn, if ko { "더보기" } else { "More actions" })
            };
            let menu = menu_open.then(|| crate::toolbar::section_menu(app, &section.gid, deletable, deletable, Some(url)));
            head_row = head_row
                .push(widgets::tip_top(
                    pal,
                    widgets::icon_button(pal, Icon::ChevronLeft, 14.0, 24.0, Message::ToggleSection(section.gid.clone())),
                    if ko { "그룹 접기" } else { "Collapse group" },
                ))
                .push(widgets::tip_top(
                    pal,
                    widgets::icon_button(pal, Icon::Plus, 14.0, 24.0, Message::StartAddTop(section.gid.clone())),
                    if ko { "작업 추가" } else { "Add task" },
                ))
                .push(crate::popover::popover(more, menu, Message::SectionMenu(None)));
        }
        let header = container(head_row.spacing(4))
            .padding([0, 12])
            .height(Length::Fixed(48.0))
            .center_y(Length::Fixed(48.0))
            .width(Length::Fill)
            .style(gray);
        let mut cards = column![].spacing(8);
        for task in rows {
            cards = cards.push(card(app, task));
        }
        let editing = app.adding.as_ref().filter(|(s, _)| *s == section.gid);
        let add: Element<Message> = match editing {
            Some((_, value)) => container(add_input(app, value))
                .padding(16)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.card_bg)),
                    border: Border { radius: 8.0.into(), width: 1.0, color: pal.border_hover },
                    ..Default::default()
                })
                .into(),
            None => button(row![Icon::Plus.view(14.0, pal.text_weak), t(app.s.add_task, (14.0, 20.0), pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center))
                .on_press(Message::StartAdd(section.gid.clone()))
                .width(Length::Fill)
                .padding([8, 12])
                .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
                .into(),
        };
        if !section.gid.starts_with(crate::viewopts::GROUP_PREFIX) {
            cards = cards.push(add);
        }
        let body = container(scrollable(cards).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)))
            .padding(12)
            .width(Length::Fill)
            .style(gray);
        let header = mouse_area(mouse_area(header).on_enter(Message::DragOverSection(section.gid.clone())))
            .on_enter(Message::SectionHover(Some(section.gid.clone())))
            .on_exit(Message::SectionUnhover(section.gid.clone()));
        cols = cols.push(column![header, body].spacing(10).width(Length::Fixed(304.0)).height(Length::Fill));
    }
    if app.view_opts().group == crate::viewopts::GroupKey::Sections {
        cols = cols.push(match &app.adding_section {
            Some((crate::SecPos::Bottom, name)) => section_input(app, name),
            _ => button(row![Icon::Plus.view(14.0, pal.text_weak), t(app.s.add_section, (14.0, 20.0), pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center))
                .on_press(Message::StartAddSection(crate::SecPos::Bottom))
                .padding([14, 8])
                .style(widgets::ghost_style(pal, 6.0, pal.text_weak))
                .into(),
        });
    }
    scrollable(cols)
        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(6).scroller_width(6)))
        .style(crate::shell::scroll_style(app.pal))
        .height(Length::Fill)
        .into()
}

fn card<'a>(app: &'a App, task: &'a TaskRow) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let selected = app.tab().pane.as_deref() == Some(task.gid.as_str());
    let hovered = app.hovered.as_deref() == Some(task.gid.as_str());
    let renaming = app.renaming.as_ref().filter(|(g, _)| *g == task.gid).map(|(_, v)| v.as_str());
    let known = app.counts.get(&task.gid);
    // 웹: 이름(마우스를 올리면 오른쪽 위 연필 → 그 자리에서 이름 바꾸기)
    let name: Element<Message> = match renaming {
        Some(v) => text_input("", v)
            .id(RENAME_ID)
            .on_input(Message::RenameEdited)
            .on_submit(Message::RenameSubmit)
            .size(14)
            .padding([1, 4])
            .font(theme::regular())
            .style(move |_, _| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border { radius: 2.0.into(), width: 1.0, color: pal.border_hover },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None => t(ellipsize(&task.name, 80), (14.0, 22.0), if task.completed { pal.text_weak } else { pal.text }, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).width(Length::Fill).into(),
    };
    let mut top = row![container(status_mark_board(app, task, 16.0)).padding(Padding { top: 2.0, ..Padding::ZERO }), name].spacing(8);
    if hovered && renaming.is_none() {
        top = top.push(widgets::tip_top(
            pal,
            widgets::icon_button(pal, Icon::Pencil, 12.0, 22.0, Message::StartRename(task.gid.clone())),
            if ko { "편집" } else { "Edit" },
        ));
    }
    let mut body = column![].spacing(10);
    // 커버 이미지(웹 보드 카드 상단 썸네일)
    if let Some(cover) = known.map(|c| c.cover_image.as_str()).filter(|s| !s.is_empty())
        && let Some(h) = app.cached_image(cover)
    {
        body = body.push(
            container(iced::widget::image(h.clone()).width(Length::Fill).height(Length::Fixed(132.0)).content_fit(iced::ContentFit::Cover))
                .clip(true)
                .style(move |_| container::Style { border: Border { radius: 6.0.into(), ..Border::default() }, ..Default::default() }),
        );
    }
    body = body.push(top);

    // 프로젝트·태그·커스텀 필드 칩
    let own = match &app.tab().page {
        crate::Page::Project { gid, .. } => Some(gid.as_str()),
        _ => None,
    };
    let mut chips = row![].spacing(4).align_y(Alignment::Center);
    let mut has_chips = false;
    if let Some(p) = task.projects.iter().chain(task.parent_projects.iter()).find(|p| Some(p.gid.as_str()) != own) {
        chips = chips.push(project_chip_icon(app, &p.name, p.color.as_deref(), p.icon.as_deref()));
        has_chips = true;
    }
    for g in task.tags.iter().take(2) {
        chips = chips.push(tag_pill(pal, &g.name, g.color.as_deref()));
        has_chips = true;
    }
    if let Some(cf) = task.custom_fields.iter().find(|f| f.display_value.as_deref().is_some_and(|s| !s.is_empty()) && f.enum_color.is_some()) {
        chips = chips.push(widgets::project_chip(pal, cf.display_value.as_deref().unwrap_or(""), cf.enum_color.as_deref()));
        has_chips = true;
    }
    if has_chips {
        body = body.push(chips.wrap());
    }

    // 아래 줄: 담당자 · 마감일 … 좋아요 · 댓글 · 첨부 · 미완료 하위 작업
    let mut meta = row![].spacing(8).align_y(Alignment::Center);
    let who: Element<Message> = match &task.assignee {
        Some(a) => app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0),
        None => app.empty_avatar(24.0),
    };
    meta = meta.push(button(who).on_press(Message::OpenAssigneePicker(task.gid.clone())).padding(0).style(row_style(Color::TRANSPARENT, None)));
    let has_due = task.due_on.is_some() || task.due_at.is_some();
    let picker_open = app.due_picker.as_ref().is_some_and(|p| p.gid == task.gid);
    if has_due || hovered || picker_open {
        meta = meta.push(due_cell(app, task, crate::picker::Anchor::Row, DueLook::Card));
    }
    meta = meta.push(space::horizontal());
    if task.num_likes > 0 || hovered || task.liked {
        let like: Element<Message> = if task.num_likes > 0 { like_count(app, task) } else { Icon::Like.view_hover(14.0, pal.icon, pal.icon_hover).into() };
        let like_btn = button(like).on_press(Message::LikeTask(task.gid.clone())).padding([2, 4]).style(widgets::ghost_style(pal, 4.0, pal.icon));
        if task.num_likes > 0 {
            let me_gid = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
            let tip_lbl = if let Some(list) = app.task_likes.get(&task.gid)
                && let Some(body) = widgets::format_user_list(list, me_gid, ko)
            {
                if ko { format!("{body}님이 좋아요를 눌렀습니다") } else { format!("{body} liked this") }
            } else if task.liked && task.num_likes == 1 {
                if ko { "내가 좋아요를 눌렀습니다".into() } else { "You liked this".into() }
            } else if ko {
                format!("{}명이 좋아요를 눌렀습니다", task.num_likes)
            } else {
                format!("{} liked this", task.num_likes)
            };
            let area = mouse_area(like_btn).on_enter(Message::TaskLikesHover(task.gid.clone()));
            meta = meta.push(widgets::tip_top_delay(pal, area, tip_lbl, 500));
        } else {
            meta = meta.push(like_btn);
        }
    }
    if let Some(c) = known.filter(|c| c.comments > 0) {
        meta = meta.push(count_tip(app, c.comments, Icon::Comment2, if ko { "댓글 보기" } else { "View comments" }));
    }
    if let Some(c) = known.filter(|c| c.attachments > 0) {
        meta = meta.push(count(app, c.attachments, Icon::Attach));
    }
    let subs = known.map(|c| c.open_subtasks).unwrap_or(task.num_subtasks);
    if subs > 0 {
        meta = meta.push(count_tip(app, subs, Icon::Subtask, if ko { "하위 작업 보기" } else { "View subtasks" }));
    }
    body = body.push(meta);
    let over = app.dragging.is_some() && app.dragging.as_deref() != Some(task.gid.as_str()) && app.drag_over.as_deref() == Some(task.gid.as_str());
    let dragged = app.dragging.as_deref() == Some(task.gid.as_str());
    let gid = task.gid.clone();
    let card_el = container(body)
        .width(Length::Fill)
        .padding(16)
        .style(move |_| container::Style {
            background: Some(Background::Color(if selected { pal.selected_bg } else { pal.card_bg })),
            text_color: Some(pal.text),
            border: Border {
                radius: 8.0.into(),
                width: if over { 2.0 } else { 1.0 },
                color: if over { pal.primary_bg } else if dragged || hovered { pal.border_hover } else { pal.border },
            },
            ..Default::default()
        });
    let menu = (app.context_menu.as_deref() == Some(task.gid.as_str())).then(|| crate::ctxmenu::menu(app, &task.gid));
    // 보드는 카드를 바로 끈다: 누르면 끌기 시작, 움직이지 않고 놓으면 클릭(DragEnd 에서 처리). 우클릭은 컨텍스트 메뉴.
    let area = mouse_area(card_el)
        .on_press(Message::DragStart(gid.clone()))
        .on_enter(Message::Hover(Some(gid.clone())))
        .on_exit(Message::Hover(None));
    crate::popover::context_area(area, menu, Message::OpenContextMenu(gid), Message::CloseContextMenu).into()
}

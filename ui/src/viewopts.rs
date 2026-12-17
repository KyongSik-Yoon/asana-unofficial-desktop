//! 목록 툴바의 필터·정렬·그룹(웹 "Filters / Sort / Group"). 받아 둔 목록 위에서만 계산하고 Asana 호출은 하지 않는다.
//! 선택은 목록(내 작업·프로젝트)마다 ~/.config/asana-desktop/views.json 에 저장한다 — 웹의 저장된 보기와는 동기화하지 않는다.

use crate::dates;
use crate::ipc::{Ref, TaskList, TaskRow};
use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Completion {
    #[default]
    Incomplete,
    Completed,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DueWindow {
    Overdue,
    Today,
    ThisWeek,
    NextWeek,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKey {
    StartDate,
    DueDate,
    Assignee,
    CreatedBy,
    CreatedOn,
    Modified,
    CompletedOn,
    Likes,
    Alphabetical,
    Project,
}

impl SortKey {
    pub const ALL: [SortKey; 10] = [
        SortKey::StartDate,
        SortKey::DueDate,
        SortKey::Assignee,
        SortKey::CreatedBy,
        SortKey::CreatedOn,
        SortKey::Modified,
        SortKey::CompletedOn,
        SortKey::Likes,
        SortKey::Alphabetical,
        SortKey::Project,
    ];
}

/// 그룹 기준. Sections 는 목록의 섹션(사용자 순서).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GroupKey {
    #[default]
    Sections,
    Assignee,
    StartDate,
    DueDate,
    CreatedBy,
    CreatedOn,
    Modified,
    CompletedOn,
    Project,
}

impl GroupKey {
    pub const ALL: [GroupKey; 9] = [
        GroupKey::Sections,
        GroupKey::Assignee,
        GroupKey::StartDate,
        GroupKey::DueDate,
        GroupKey::CreatedBy,
        GroupKey::CreatedOn,
        GroupKey::Modified,
        GroupKey::CompletedOn,
        GroupKey::Project,
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewOpts {
    #[serde(default)]
    pub completion: Completion,
    #[serde(default)]
    pub due: Option<DueWindow>,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub sort: Option<SortKey>,
    #[serde(default = "yes")]
    pub sort_asc: bool,
    #[serde(default)]
    pub group: GroupKey,
    #[serde(default = "yes")]
    pub group_asc: bool,
    /// 보이는 열(순서대로). None 이면 목록 종류의 기본 열.
    #[serde(default)]
    pub cols: Option<Vec<ColId>>,
    /// 프로젝트 커스텀 필드 열 중 숨긴 gid 목록
    #[serde(default)]
    pub hidden_cf: Vec<String>,
    /// 섹션 ⋯ "Hide all empty groups"
    #[serde(default)]
    pub hide_empty: bool,
    /// 이름 열 너비(None 이면 창 폭에 맞춰 자동 채움)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_width: Option<f32>,
    /// 기본 열별 사용자 지정 너비(px)
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub col_widths: HashMap<ColId, f32>,
    /// 프로젝트 커스텀 필드 열별 사용자 지정 너비(gid → px)
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub cf_widths: HashMap<String, f32>,
}

/// 너비 조절 대상 열.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColWidthTarget {
    Name,
    Col(ColId),
    CustomField(String),
}

/// 그리드 열. 웹 "Show/hide columns" 가운데 앱이 데이터를 가진 것.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColId {
    Due,
    StartDate,
    Collab,
    Projects,
    Tags,
    Likes,
    Visibility,
    Assignee,
    CreatedBy,
    CreatedOn,
    Modified,
    CompletedOn,
}

impl ColId {
    pub fn sort_key(self) -> Option<SortKey> {
        match self {
            ColId::Due => Some(SortKey::DueDate),
            ColId::StartDate => Some(SortKey::StartDate),
            ColId::Assignee => Some(SortKey::Assignee),
            ColId::CreatedBy => Some(SortKey::CreatedBy),
            ColId::CreatedOn => Some(SortKey::CreatedOn),
            ColId::Modified => Some(SortKey::Modified),
            ColId::CompletedOn => Some(SortKey::CompletedOn),
            ColId::Projects => Some(SortKey::Project),
            ColId::Likes => Some(SortKey::Likes),
            _ => None,
        }
    }

    pub fn group_key(self) -> Option<GroupKey> {
        match self {
            ColId::Due => Some(GroupKey::DueDate),
            ColId::StartDate => Some(GroupKey::StartDate),
            ColId::Assignee => Some(GroupKey::Assignee),
            ColId::CreatedBy => Some(GroupKey::CreatedBy),
            ColId::CreatedOn => Some(GroupKey::CreatedOn),
            ColId::Modified => Some(GroupKey::Modified),
            ColId::CompletedOn => Some(GroupKey::CompletedOn),
            ColId::Projects => Some(GroupKey::Project),
            _ => None,
        }
    }

    pub fn defaults(my_tasks: bool) -> Vec<ColId> {
        if my_tasks { vec![ColId::Due, ColId::Collab, ColId::Projects, ColId::Visibility] } else { vec![ColId::Assignee, ColId::Due] }
    }

    /// Show/hide columns 목록 순서
    pub fn choices(my_tasks: bool) -> Vec<ColId> {
        let mut v = Self::defaults(my_tasks);
        if !my_tasks {
            v.extend([ColId::Collab, ColId::Projects]);
        }
        v.extend([ColId::StartDate, ColId::Tags, ColId::Likes, ColId::CreatedBy, ColId::CreatedOn, ColId::Modified, ColId::CompletedOn]);
        v
    }
}

fn yes() -> bool {
    true
}

impl Default for ViewOpts {
    fn default() -> Self {
        Self {
            completion: Completion::Incomplete,
            due: None,
            assignee: None,
            project: None,
            sort: None,
            sort_asc: true,
            group: GroupKey::Sections,
            group_asc: true,
            cols: None,
            hidden_cf: Vec::new(),
            hide_empty: false,
            name_width: None,
            col_widths: HashMap::new(),
            cf_widths: HashMap::new(),
        }
    }
}

impl ViewOpts {
    /// 웹 "Filters: N" 의 N
    pub fn filter_count(&self) -> usize {
        usize::from(self.completion != Completion::All)
            + usize::from(self.due.is_some())
            + usize::from(self.assignee.is_some())
            + usize::from(self.project.is_some())
    }

    /// 섹션 순서 그대로(끌어서 옮기기·Ctrl+↑↓·섹션 안 작업 추가가 뜻이 있음)
    pub fn custom_order(&self) -> bool {
        self.sort.is_none() && self.group == GroupKey::Sections
    }

    pub fn columns(&self, my_tasks: bool) -> Vec<ColId> {
        self.cols.clone().unwrap_or_else(|| ColId::defaults(my_tasks))
    }

    pub fn set_width(&mut self, target: &ColWidthTarget, width: f32) {
        match target {
            ColWidthTarget::Name => self.name_width = Some(width),
            ColWidthTarget::Col(c) => {
                self.col_widths.insert(*c, width);
            }
            ColWidthTarget::CustomField(gid) => {
                self.cf_widths.insert(gid.clone(), width);
            }
        }
    }

    pub fn reset_width(&mut self, target: &ColWidthTarget) -> bool {
        match target {
            ColWidthTarget::Name => self.name_width.take().is_some(),
            ColWidthTarget::Col(c) => self.col_widths.remove(c).is_some(),
            ColWidthTarget::CustomField(gid) => self.cf_widths.remove(gid).is_some(),
        }
    }

    pub fn has_custom_width(&self, target: &ColWidthTarget) -> bool {
        match target {
            ColWidthTarget::Name => self.name_width.is_some(),
            ColWidthTarget::Col(c) => self.col_widths.contains_key(c),
            ColWidthTarget::CustomField(gid) => self.cf_widths.contains_key(gid),
        }
    }
}

/// 열린 툴바 메뉴(웹: 버튼마다 팝오버, 그 안의 드롭다운)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Filter,
    FilterCompletion,
    FilterDue,
    FilterAssignee,
    FilterProject,
    FilterAdd,
    Sort,
    SortField,
    SortDir,
    Group,
    GroupField,
    GroupDir,
    Options,
    OptionsColumns,
    /// 그리드 머리글 "+" 에서 연 열 목록
    AddColumn,
    /// 열 머리글 ▾ 메뉴(None = 이름 열)
    Column(Option<ColId>),
    AddTask,
    /// 좁아서 다 못 보인 보기 탭 목록("N more ▾")
    MoreTabs,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Completion(Completion),
    Due(Option<DueWindow>),
    Assignee(Option<String>),
    Project(Option<String>),
    ClearFilters,
    Sort(Option<SortKey>),
    SortAsc(bool),
    /// 열 머리글 메뉴: 그 열로 오름/내림 정렬
    SortBy(SortKey, bool),
    Group(GroupKey),
    GroupAsc(bool),
    /// 열 보이기/숨기기(내 작업이면 true)
    ToggleCol(ColId, bool),
    /// 프로젝트 커스텀 필드 열 보이기/숨기기
    ToggleCustomField(String),
    /// 열을 왼쪽(-1)·오른쪽(+1)으로
    MoveCol(ColId, i32, bool),
    HideEmpty(bool),
    /// 열 너비를 기본값으로 되돌리기
    ResetColWidth(ColWidthTarget),
}

impl ViewOpts {
    pub fn apply(&mut self, c: Change) {
        match c {
            Change::Completion(v) => self.completion = v,
            Change::Due(v) => self.due = v,
            Change::Assignee(v) => self.assignee = v,
            Change::Project(v) => self.project = v,
            Change::ClearFilters => {
                self.completion = Completion::All;
                self.due = None;
                self.assignee = None;
                self.project = None;
            }
            Change::Sort(v) => {
                self.sort = v;
                self.sort_asc = true;
            }
            Change::SortAsc(v) => self.sort_asc = v,
            Change::SortBy(k, asc) => {
                self.sort = Some(k);
                self.sort_asc = asc;
            }
            Change::Group(v) => {
                self.group = v;
                self.group_asc = true;
            }
            Change::GroupAsc(v) => self.group_asc = v,
            Change::HideEmpty(v) => self.hide_empty = v,
            Change::ResetColWidth(target) => {
                self.reset_width(&target);
            }
            Change::ToggleCustomField(gid) => {
                if let Some(i) = self.hidden_cf.iter().position(|x| x == &gid) {
                    self.hidden_cf.remove(i);
                } else {
                    self.hidden_cf.push(gid);
                }
            }
            Change::MoveCol(c, dir, my) => {
                let mut cols = self.columns(my);
                if let Some(i) = cols.iter().position(|x| *x == c) {
                    let j = i as i32 + dir;
                    if j >= 0 && (j as usize) < cols.len() {
                        cols.swap(i, j as usize);
                    }
                }
                self.cols = Some(cols);
            }
            Change::ToggleCol(c, my) => {
                let mut cols = self.columns(my);
                match cols.iter().position(|x| *x == c) {
                    Some(i) => {
                        cols.remove(i);
                    }
                    // 켜면 목록 순서대로 제자리에
                    None => {
                        let rank = |x: &ColId| ColId::choices(my).iter().position(|y| y == x).unwrap_or(usize::MAX);
                        let at = cols.iter().position(|x| rank(x) > rank(&c)).unwrap_or(cols.len());
                        cols.insert(at, c);
                    }
                }
                self.cols = Some(cols);
            }
        }
    }
}

// ---------- 저장 ----------

fn path() -> Option<PathBuf> {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("asana-desktop").join("views.json"))
}

fn load_from(p: &std::path::Path) -> HashMap<String, ViewOpts> {
    let Ok(raw) = std::fs::read(p) else {
        return HashMap::new();
    };
    match serde_json::from_slice(&raw) {
        Ok(map) => map,
        Err(_) => {
            crate::localstore::backup_corrupt(p);
            HashMap::new()
        }
    }
}

pub fn load() -> HashMap<String, ViewOpts> {
    path().map(|p| load_from(&p)).unwrap_or_default()
}

pub fn save(all: &HashMap<String, ViewOpts>) {
    let Some(p) = path() else { return };
    if let Ok(bytes) = serde_json::to_vec(all) {
        let _ = crate::localstore::atomic_write(&p, &bytes);
    }
}

// ---------- 계산 ----------

/// 일요일 시작 주(웹 날짜 선택기와 같음)
fn week_start(d: NaiveDate) -> NaiveDate {
    d - chrono::Duration::days(d.weekday().num_days_from_sunday() as i64)
}

fn passes(o: &ViewOpts, t: &TaskRow, keep: &dyn Fn(&TaskRow) -> bool, today: NaiveDate) -> bool {
    let done_ok = match o.completion {
        // 이번 세션에 완료한 작업은 새로고침 전까지 남긴다(웹과 같음)
        Completion::Incomplete => !t.completed || keep(t),
        Completion::Completed => t.completed,
        Completion::All => true,
    };
    let due_d = t.due_at.as_deref().or(t.due_on.as_deref()).and_then(dates::parse);
    let due_ok = match o.due {
        None => true,
        Some(DueWindow::Overdue) => due_d.is_some_and(|d| d < today),
        Some(DueWindow::Today) => due_d == Some(today),
        Some(DueWindow::ThisWeek) => {
            let start = week_start(today);
            due_d.is_some_and(|d| d >= start && d < start + chrono::Duration::days(7))
        }
        Some(DueWindow::NextWeek) => {
            let start = week_start(today) + chrono::Duration::days(7);
            due_d.is_some_and(|d| d >= start && d < start + chrono::Duration::days(7))
        }
    };
    let assignee_ok = match o.assignee.as_deref() {
        None => true,
        Some("__none__") => t.assignee.is_none(),
        Some(g) => t.assignee.as_ref().is_some_and(|a| a.gid == g),
    };
    let project_ok = match o.project.as_deref() {
        None => true,
        Some(g) => t.projects.iter().chain(t.parent_projects.iter()).any(|p| p.gid == g),
    };
    done_ok && due_ok && assignee_ok && project_ok
}

fn date_of(t: &TaskRow, k: SortKey) -> Option<NaiveDate> {
    match k {
        SortKey::StartDate => t.start_on.as_deref().and_then(dates::parse),
        SortKey::DueDate => t.due_at.as_deref().or(t.due_on.as_deref()).and_then(dates::parse),
        SortKey::CreatedOn => dates::parse(&t.created_at),
        SortKey::Modified => dates::parse(&t.modified_at),
        SortKey::CompletedOn => t.completed_at.as_deref().and_then(dates::parse),
        _ => None,
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortVal<'a> {
    Str(std::borrow::Cow<'a, str>),
    Date(NaiveDate),
    Num(u32),
}

fn sort_key_of<'a>(t: &'a TaskRow, k: SortKey) -> Option<SortVal<'a>> {
    use std::borrow::Cow;
    match k {
        SortKey::DueDate => t
            .due_at
            .as_deref()
            .map(|s| SortVal::Str(Cow::Borrowed(s)))
            .or_else(|| t.due_on.as_deref().map(|d| SortVal::Str(Cow::Owned(format!("{d}T23:59:59Z"))))),
        SortKey::StartDate | SortKey::CompletedOn => date_of(t, k).map(SortVal::Date),
        SortKey::CreatedOn => (!t.created_at.is_empty()).then(|| SortVal::Str(Cow::Borrowed(&t.created_at))),
        SortKey::Modified => (!t.modified_at.is_empty()).then(|| SortVal::Str(Cow::Borrowed(&t.modified_at))),
        SortKey::Assignee => t.assignee.as_ref().map(|u| SortVal::Str(Cow::Owned(u.name.to_lowercase()))),
        SortKey::CreatedBy => t.created_by.as_ref().map(|u| SortVal::Str(Cow::Owned(u.name.to_lowercase()))),
        SortKey::Likes => (t.num_likes > 0).then_some(SortVal::Num(t.num_likes)),
        SortKey::Alphabetical => Some(SortVal::Str(Cow::Owned(t.name.to_lowercase()))),
        SortKey::Project => t.projects.first().or_else(|| t.parent_projects.first()).map(|p| SortVal::Str(Cow::Owned(p.name.to_lowercase()))),
    }
}

fn sort_rows(rows: &mut [&TaskRow], k: SortKey, asc: bool) {
    use std::cmp::Ordering;
    if rows.len() < 2 {
        return;
    }
    // 좋아요는 많은 것부터가 "오름차순"(웹: Likes 를 고르면 많은 순)
    let asc = if k == SortKey::Likes { !asc } else { asc };
    // 정렬 키를 O(N) 으로 한 번만 계산해 매 비교마다 발생하는 to_lowercase()/format!() 힙 할당을 없앤다.
    let mut keyed: Vec<(&TaskRow, Option<SortVal<'_>>)> = rows.iter().map(|&t| (t, sort_key_of(t, k))).collect();
    // 값이 없는 작업은 방향과 상관없이 뒤로(웹과 같음)
    keyed.sort_by(|(_, a), (_, b)| match (a, b) {
        (Some(x), Some(y)) => {
            let o = x.cmp(y);
            if asc { o } else { o.reverse() }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    });
    for (slot, (t, _)) in rows.iter_mut().zip(keyed) {
        *slot = t;
    }
}

/// 날짜 묶음(웹 실측 2026-11-24)
pub fn date_bucket(d: Option<NaiveDate>, today: NaiveDate, ko: bool) -> (i32, String) {
    let Some(d) = d else { return (100, String::new()) };
    let month = |m: NaiveDate| if ko { format!("{}년 {}월", m.year(), m.month()) } else { m.format("%B %Y").to_string() };
    let first = today.with_day(1).unwrap_or(today);
    let diff = (d - today).num_days();
    let l = |en: &str, k: &str| if ko { k.to_string() } else { en.to_string() };
    match diff {
        0 => (6, l("Today", "오늘")),
        -1 => (5, l("Yesterday", "어제")),
        1 => (7, l("Tomorrow", "내일")),
        -7..=-2 => (4, l("Last 7 days", "지난 7일")),
        2..=7 => (8, l("Next 7 days", "다음 7일")),
        -30..=-8 => (3, l("Last 30 days", "지난 30일")),
        8..=30 => (9, l("Next 30 days", "다음 30일")),
        _ if diff < 0 => {
            let m1 = first - Months::new(1);
            let m2 = first - Months::new(2);
            if d >= m1 {
                (2, month(m1))
            } else if d >= m2 {
                (1, month(m2))
            } else {
                (0, if ko { format!("{} 이전", month(m2)) } else { format!("Before {}", month(m2)) })
            }
        }
        _ => {
            let m1 = first + Months::new(1);
            let m2 = first + Months::new(2);
            let m3 = first + Months::new(3);
            if d < m2 {
                (10, month(m1))
            } else if d < m3 {
                (11, month(m2))
            } else {
                (12, if ko { format!("{} 이후", month(m2)) } else { format!("After {}", month(m2)) })
            }
        }
    }
}

fn no_value_label(g: GroupKey, ko: bool) -> String {
    let (en, k) = match g {
        GroupKey::Assignee => ("Unassigned", "담당자 없음"),
        GroupKey::StartDate => ("No start date", "시작일 없음"),
        GroupKey::DueDate => ("No due date", "마감일 없음"),
        GroupKey::CompletedOn => ("Not completed", "완료되지 않음"),
        GroupKey::CreatedBy => ("No creator", "만든 사람 없음"),
        GroupKey::Project => ("No project", "프로젝트 없음"),
        _ => ("No date", "날짜 없음"),
    };
    if ko { k.to_string() } else { en.to_string() }
}

/// 섹션 대신 쓰는 묶음의 gid(접기 상태 키). 실제 섹션 gid 와 겹치지 않는다.
pub const GROUP_PREFIX: &str = "group:";

/// 필터 → 묶기 → 정렬. 웹처럼 날짜 묶음은 빈 묶음도 보인다(작업 추가 줄은 없음).
pub fn arrange<'a>(o: &ViewOpts, list: &'a TaskList, keep: &dyn Fn(&TaskRow) -> bool, today: NaiveDate, ko: bool, no_section: &str) -> Vec<(Ref, Vec<&'a TaskRow>)> {
    let tasks: Vec<&TaskRow> = list.tasks.iter().filter(|t| passes(o, t, keep, today)).collect();
    let mut out: Vec<(Ref, Vec<&'a TaskRow>)> = match o.group {
        GroupKey::Sections => {
            let mut out = Vec::new();
            let loose: Vec<&TaskRow> =
                tasks.iter().copied().filter(|t| t.section_gid.as_deref().is_none_or(|s| !list.sections.iter().any(|x| x.gid == s))).collect();
            if !loose.is_empty() || list.sections.is_empty() {
                out.push((Ref { gid: no_section.into(), name: String::new() }, loose));
            }
            for s in &list.sections {
                out.push((s.clone(), tasks.iter().copied().filter(|t| t.section_gid.as_deref() == Some(&s.gid)).collect()));
            }
            out
        }
        GroupKey::Assignee | GroupKey::CreatedBy | GroupKey::Project => {
            let name_of = |t: &'a TaskRow| -> Option<&'a str> {
                match o.group {
                    GroupKey::Assignee => t.assignee.as_ref().map(|u| u.name.as_str()),
                    GroupKey::CreatedBy => t.created_by.as_ref().map(|u| u.name.as_str()),
                    _ => t.projects.first().or_else(|| t.parent_projects.first()).map(|p| p.name.as_str()),
                }
            };
            let mut by_name: HashMap<&'a str, Vec<&'a TaskRow>> = HashMap::new();
            let mut none: Vec<&'a TaskRow> = Vec::new();
            for &t in &tasks {
                match name_of(t) {
                    Some(n) => by_name.entry(n).or_default().push(t),
                    None => none.push(t),
                }
            }
            let mut names: Vec<&'a str> = by_name.keys().copied().collect();
            names.sort_by_cached_key(|n| n.to_lowercase());
            if !o.group_asc {
                names.reverse();
            }
            let mut out: Vec<(Ref, Vec<&TaskRow>)> = names
                .into_iter()
                .map(|n| {
                    let rows = by_name.remove(n).unwrap_or_default();
                    (Ref { gid: format!("{GROUP_PREFIX}{n}"), name: n.to_string() }, rows)
                })
                .collect();
            if !none.is_empty() {
                out.push((Ref { gid: format!("{GROUP_PREFIX}none"), name: no_value_label(o.group, ko) }, none));
            }
            out
        }
        g => {
            let k = match g {
                GroupKey::StartDate => SortKey::StartDate,
                GroupKey::CreatedOn => SortKey::CreatedOn,
                GroupKey::Modified => SortKey::Modified,
                GroupKey::CompletedOn => SortKey::CompletedOn,
                _ => SortKey::DueDate,
            };
            let past_only = matches!(g, GroupKey::CreatedOn | GroupKey::Modified | GroupKey::CompletedOn);
            let probe: Vec<NaiveDate> = {
                let first = today.with_day(1).unwrap_or(today);
                let mut v = vec![
                    first - Months::new(3),
                    first - Months::new(2),
                    first - Months::new(1),
                    today - chrono::Duration::days(20),
                    today - chrono::Duration::days(3),
                    today - chrono::Duration::days(1),
                    today,
                ];
                if !past_only {
                    v.extend([
                        today + chrono::Duration::days(1),
                        today + chrono::Duration::days(3),
                        today + chrono::Duration::days(20),
                        first + Months::new(1) + chrono::Duration::days(27),
                        first + Months::new(2) + chrono::Duration::days(27),
                        first + Months::new(4),
                    ]);
                }
                v
            };
            let mut buckets: Vec<(i32, String)> = probe.into_iter().map(|d| date_bucket(Some(d), today, ko)).collect();
            buckets.sort();
            buckets.dedup();
            let mut out: Vec<(i32, Ref, Vec<&TaskRow>)> = buckets
                .into_iter()
                .map(|(i, name)| (i, Ref { gid: format!("{GROUP_PREFIX}{i}"), name }, Vec::new()))
                .collect();
            out.push((100, Ref { gid: format!("{GROUP_PREFIX}none"), name: no_value_label(g, ko) }, Vec::new()));
            for t in &tasks {
                let (i, _) = date_bucket(date_of(t, k), today, ko);
                if let Some(slot) = out.iter_mut().find(|(j, _, _)| *j == i) {
                    slot.2.push(t);
                }
            }
            for (_, _, rows) in out.iter_mut() {
                sort_rows(rows, k, true);
            }
            let mut out: Vec<(Ref, Vec<&TaskRow>)> = out.into_iter().map(|(_, r, rows)| (r, rows)).collect();
            if !o.group_asc {
                let none = out.pop();
                out.reverse();
                out.extend(none);
            }
            out
        }
    };
    if let Some(k) = o.sort {
        for (_, rows) in out.iter_mut() {
            sort_rows(rows, k, o.sort_asc);
        }
    }
    if o.hide_empty {
        out.retain(|(_, rows)| !rows.is_empty());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{ProjectRef, UserRef};

    fn d(s: &str) -> NaiveDate {
        dates::parse(s).unwrap()
    }

    fn row(gid: &str, due: Option<&str>, done: bool) -> TaskRow {
        TaskRow { gid: gid.into(), name: gid.into(), due_on: due.map(str::to_string), completed: done, ..Default::default() }
    }

    #[test]
    fn views_json_round_trip_and_old_files() {
        let mut all = HashMap::new();
        let mut o = ViewOpts { sort: Some(SortKey::Likes), sort_asc: false, group: GroupKey::DueDate, hide_empty: true, ..Default::default() };
        o.apply(Change::ToggleCol(ColId::CreatedBy, true));
        o.set_width(&ColWidthTarget::Name, 420.0);
        o.set_width(&ColWidthTarget::Col(ColId::Projects), 280.0);
        o.set_width(&ColWidthTarget::CustomField("cf1".into()), 210.0);
        all.insert("my".to_string(), o.clone());
        let raw = serde_json::to_vec(&all).unwrap();
        let back: HashMap<String, ViewOpts> = serde_json::from_slice(&raw).unwrap();
        assert_eq!(back["my"], o);
        assert!(back["my"].has_custom_width(&ColWidthTarget::Name));
        assert!(back["my"].has_custom_width(&ColWidthTarget::Col(ColId::Projects)));
        assert!(back["my"].has_custom_width(&ColWidthTarget::CustomField("cf1".into())));
        let mut reset_o = back["my"].clone();
        reset_o.apply(Change::ResetColWidth(ColWidthTarget::Col(ColId::Projects)));
        assert!(!reset_o.has_custom_width(&ColWidthTarget::Col(ColId::Projects)));
        let old: HashMap<String, ViewOpts> = serde_json::from_str(r#"{"p1":{"completion":"All"}}"#).unwrap();
        assert_eq!(old["p1"].completion, Completion::All);
        assert!(old["p1"].sort_asc && old["p1"].cols.is_none());
        assert!(old["p1"].name_width.is_none() && old["p1"].col_widths.is_empty() && old["p1"].cf_widths.is_empty());
    }

    #[test]
    fn toggle_columns_keeps_menu_order() {
        let mut o = ViewOpts::default();
        o.apply(Change::ToggleCol(ColId::Collab, true));
        assert_eq!(o.columns(true), [ColId::Due, ColId::Projects, ColId::Visibility]);
        o.apply(Change::ToggleCol(ColId::CreatedOn, true));
        o.apply(Change::ToggleCol(ColId::Collab, true));
        assert_eq!(o.columns(true), [ColId::Due, ColId::Collab, ColId::Projects, ColId::Visibility, ColId::CreatedOn]);
    }

    #[test]
    fn buckets_match_web_on_2026_11_24() {
        let today = d("2026-11-24");
        let names: Vec<String> = [
            "2026-08-30", "2026-09-10", "2026-10-03", "2026-11-01", "2026-11-20", "2026-11-23", "2026-11-24", "2026-11-25", "2026-11-30",
            "2026-12-20", "2026-12-28", "2027-01-15", "2027-03-01",
        ]
        .iter()
        .map(|s| date_bucket(Some(d(s)), today, false).1)
        .collect();
        assert_eq!(
            names,
            [
                "Before September 2026", "September 2026", "October 2026", "Last 30 days", "Last 7 days", "Yesterday", "Today", "Tomorrow",
                "Next 7 days", "Next 30 days", "December 2026", "January 2027", "After January 2027"
            ]
        );
    }

    #[test]
    fn group_by_due_lists_every_bucket_in_web_order() {
        let list = TaskList { tasks: vec![row("a", Some("2026-11-24"), false), row("b", None, false)], ..Default::default() };
        let o = ViewOpts { group: GroupKey::DueDate, ..Default::default() };
        let g = arrange(&o, &list, &|_| false, d("2026-11-24"), false, "__none__");
        let names: Vec<&str> = g.iter().map(|(r, _)| r.name.as_str()).collect();
        assert_eq!(names.len(), 14);
        assert_eq!(names[0], "Before September 2026");
        assert_eq!(names[6], "Today");
        assert_eq!(names[13], "No due date");
        assert_eq!(g[6].1[0].gid, "a");
        assert_eq!(g[13].1[0].gid, "b");
    }

    #[test]
    fn filters_and_sort() {
        let today = d("2026-11-24"); // 화요일 → 이번 주 11/22(일)~11/28
        let list = TaskList {
            tasks: vec![row("late", Some("2026-11-27"), false), row("next", Some("2026-11-30"), false), row("done", Some("2026-11-23"), true), row("early", Some("2026-11-22"), false)],
            ..Default::default()
        };
        let names = |o: &ViewOpts| -> Vec<String> { arrange(o, &list, &|_| false, today, false, "__none__").into_iter().flat_map(|(_, r)| r.into_iter().map(|t| t.gid.clone())).collect() };
        assert_eq!(names(&ViewOpts::default()), ["late", "next", "early"]);
        assert_eq!(names(&ViewOpts { completion: Completion::Completed, ..Default::default() }), ["done"]);
        assert_eq!(names(&ViewOpts { due: Some(DueWindow::ThisWeek), ..Default::default() }), ["late", "early"]);
        assert_eq!(names(&ViewOpts { due: Some(DueWindow::NextWeek), ..Default::default() }), ["next"]);
        assert_eq!(names(&ViewOpts { sort: Some(SortKey::DueDate), ..Default::default() }), ["early", "late", "next"]);
        assert_eq!(names(&ViewOpts { sort: Some(SortKey::DueDate), sort_asc: false, ..Default::default() }), ["next", "late", "early"]);
    }

    #[test]
    fn group_by_project_and_creator() {
        let mut a = row("a", None, false);
        a.projects = vec![ProjectRef { gid: "p2".into(), name: "Zeta".into(), ..Default::default() }];
        a.created_by = Some(UserRef { gid: "u".into(), name: "Sam".into(), photo: None });
        let mut b = row("b", None, false);
        b.projects = vec![ProjectRef { gid: "p1".into(), name: "Alpha".into(), ..Default::default() }];
        let c = row("c", None, false);
        let list = TaskList { tasks: vec![a, b, c], ..Default::default() };
        let today = d("2026-11-24");
        let g = arrange(&ViewOpts { group: GroupKey::Project, ..Default::default() }, &list, &|_| false, today, false, "__none__");
        let names: Vec<&str> = g.iter().map(|(r, _)| r.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Zeta", "No project"]);
        let g = arrange(&ViewOpts { group: GroupKey::CreatedBy, ..Default::default() }, &list, &|_| false, today, false, "__none__");
        assert_eq!(g.iter().map(|(r, rows)| (r.name.as_str(), rows.len())).collect::<Vec<_>>(), [("Sam", 1), ("No creator", 2)]);
    }
}

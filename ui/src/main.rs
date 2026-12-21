//! asana-ui: 맥 Asana.app 의 외형·사용성을 따르는 네이티브 Linux 클라이언트.
//! 데이터는 asanad(Go 데몬)가 Asana REST API 로 가져오고, 이 프로세스는 그리기만 한다.

mod dates;
mod deeplink;
mod fmt;
mod html;
mod i18n;
mod icons;
mod inbox;
mod instance;
mod ipc;
mod list;
mod livefmt;
mod loading;
mod localstore;
mod notify;
mod pages;
mod pane;
mod paste;
mod picker;
mod popover;
mod bulk;
mod ctxmenu;
mod calendar;
mod dialogs;
#[allow(dead_code)]
mod export;
mod fit;
mod search;
mod shell;
#[allow(dead_code)]
mod session;
mod shots;
mod theme;
mod tray;

/// 사용자에게 보이는 앱 이름. Asana 공식 앱으로 오해하지 않게 "Unofficial" 을 붙인다(Asana 브랜드 가이드라인).
pub const APP: &str = "Asana Unofficial";
mod toolbar;
mod viewopts;
mod widgets;
#[cfg(test)]
mod ui_tests;

use iced::widget::{image, text_editor};
use serde::{Deserialize, Serialize};
use iced::{Element, Event, Size, Subscription, Task, event, keyboard, window};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

fn main() -> iced::Result {
    // CLI URL 인자 처리: 앱이 지원하지 않는 웹 전용 경로는 창을 띄우지 않고 즉시 브라우저로 폴백한다.
    let cli_url = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let initial_route = if let Some(url) = cli_url.as_deref() {
        match deeplink::parse(url) {
            deeplink::Target::External(ext) => {
                // 우회 환경변수가 이미 설정돼 있으면 재귀 실행을 막는다.
                if std::env::var_os(deeplink::BROWSER_BYPASS_ENV).is_none() {
                    deeplink::open_in_browser(&ext);
                }
                return Ok(());
            }
            deeplink::Target::InApp(route) => Some(route),
        }
    } else {
        None
    };

    // 단일 인스턴스: 이미 실행 중인 asana-ui가 있으면 URL/포커스를 전달하고 종료한다.
    let _socket_guard = if shots::dir().is_none() && std::env::var_os("ASANA_UI_ALLOW_MULTI").is_none() {
        match instance::acquire(cli_url.as_deref()) {
            instance::AcquireResult::Forwarded => return Ok(()),
            instance::AcquireResult::Primary(guard) => Some(guard),
            instance::AcquireResult::Disabled => None,
        }
    } else {
        None
    };

    if let Some(route) = initial_route {
        deeplink::set_initial(route);
    }

    // 창이 없어도 살아 있는 앱(iced::daemon): 트레이가 있으면 창을 닫아도 꺼지지 않고 트레이에 남는다(Message::CloseWindow).
    // Wayland 에서는 창을 감출 수 없어(winit set_visible 미지원) 창을 닫고, 다시 열 때 새로 만든다. 첫 창은 App::new 가 연다.
    let mut app = iced::daemon(App::new, App::update_and_persist, App::view_window)
        .title(App::title_window)
        .theme(App::theme_window)
        .subscription(App::subscription)
        .default_font(theme::regular())
        .scale_factor(|app: &App, _id: window::Id| app.zoom);
    for &bytes in theme::EMBEDDED_FONTS {
        app = app.font(bytes);
    }
    app.run()
}

#[derive(Debug, Clone, PartialEq)]
struct SessionSnapshot {
    tabs: Vec<(Page, ListMode, Option<String>)>,
    active: usize,
    win: session::WindowState,
}

impl App {
    fn session_snapshot(&self) -> SessionSnapshot {
        let win = session::WindowState {
            width: Some((self.width * self.zoom).round()),
            height: Some((self.height * self.zoom).round()),
            zoom: Some(self.zoom),
        }
        .sanitized();
        SessionSnapshot {
            tabs: self.tabs.iter().map(|t| (t.page.clone(), t.mode, t.pane.clone())).collect(),
            active: self.active,
            win,
        }
    }

    /// 탭 구성·활성 탭·창 크기·배율이 실제로 바뀐 경우에만 세션을 저장한다(매 키 입력마다 동기 디스크 쓰기 방지).
    fn update_and_persist(&mut self, msg: Message) -> Task<Message> {
        let before = (!cfg!(test) && shots::dir().is_none()).then(|| self.session_snapshot());
        let task = self.update(msg);
        if let Some(prev) = before {
            let after = self.session_snapshot();
            if after != prev {
                session::save_with_window(&self.tabs, self.active, after.win);
            }
        }
        task
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Page {
    Home,
    MyTasks,
    Inbox,
    Projects,
    Project { gid: String, name: String },
    Portfolios,
    Portfolio { gid: String, name: String },
    Team { gid: String, name: String },
    Profile { gid: String, name: String },
    Search { title: String, query: String, created_by_me: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ListMode {
    Overview,
    #[default]
    List,
    Board,
    /// 웹 Calendar·Dashboard 탭을 앱 안에서(calendar.rs)
    Calendar,
    Dashboard,
    Timeline,
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub page: Page,
    pub pane: Option<String>,
    pub mode: ListMode,
    /// 뒤로/앞으로(맥 앱 CmdOrCtrl+[ / ])
    pub back: Vec<Page>,
    pub fwd: Vec<Page>,
    /// 목록에서 선택된 행(↑/↓·Ctrl+Enter·Tab 단축키의 대상)
    pub selected: Option<String>,
}

impl Tab {
    pub fn new(page: Page) -> Self {
        Self { page, pane: None, mode: ListMode::List, back: Vec::new(), fwd: Vec::new(), selected: None }
    }
}

/// Chrome/Electron 과 같은 확대 단계
const ZOOM_STEPS: [f32; 11] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

/// 창을 떠나는 두 가지 길
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    /// 앱을 끈다
    Quit,
    /// 창만 닫고 트레이에 남는다
    Hide,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Conn {
    Connecting,
    NoToken,
    Ready,
    Failed(String),
}

/// 열린 태스크 패널의 편집 상태(현재 탭의 pane 과 같은 gid 일 때만 유효).
/// 댓글 수정 중(웹 "Edit comment"): 표시 문법으로 편집하고 저장할 때 html_text 로 되돌린다
/// 댓글·답글·수정 입력창에 붙여넣어 전송 시 `<img data-asana-gid="…"/>` 로 인라인 삽입할 이미지
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineAttachment {
    pub gid: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug)]
pub struct StoryEdit {
    pub task: String,
    pub gid: String,
    /// 처음 표시 글(바뀌지 않았으면 저장하지 않는다)
    pub orig: String,
    pub content: text_editor::Content,
    pub mentions: Vec<(String, String)>,
    pub images: Vec<InlineAttachment>,
    /// 원래 평문인데 글자 그대로의 `*` 등 충돌 기호가 있어 서식 변환 없이 평문(`text`)으로 저장한다
    pub plain_only: bool,
    /// 고정된 맨 위 사본에서 편집을 시작했는지
    pub pinned_copy: bool,
    /// 전송 전 서식 미리보기 블록(`Some` 이면 편집기 대신 렌더링 뷰 표시)
    pub preview: Option<Vec<html::Block>>,
}

/// 대댓글 작성 중(웹 "Reply"): 부모 댓글의 comment_gid 를 parent_comment 로 보낸다
#[derive(Debug)]
pub struct StoryReply {
    pub task: String,
    /// 화면에서 어느 부모 댓글 스레드 아래에 입력창을 붙일지(story gid)
    pub parent_story_gid: String,
    /// API parent_comment 에 보낼 부모 댓글의 comment_gid
    pub parent_comment_gid: String,
    pub content: text_editor::Content,
    pub mentions: Vec<(String, String)>,
    pub images: Vec<InlineAttachment>,
    /// 전송 전 서식 미리보기 블록(`Some` 이면 편집기 대신 렌더링 뷰 표시)
    pub preview: Option<Vec<html::Block>>,
}

fn story_is_rich(html_text: &str) -> bool {
    let inner = html_text.trim().trim_start_matches("<body>").trim_end_matches("</body>");
    inner.contains('<')
}

/// 댓글·답글·수정 입력창의 표시 문법과 인라인 이미지를 전송 전 미리보기용 `html::Block` 으로 변환한다.
fn preview_blocks(text: &str, mentions: &[(String, String)], images: &[InlineAttachment], plain_only: bool) -> Vec<html::Block> {
    if plain_only && images.is_empty() {
        return Vec::new();
    }
    let gids: Vec<String> = images.iter().map(|i| i.gid.clone()).collect();
    fmt::to_html_with_images(text, mentions, &gids).map(|h| html::parse(&h)).unwrap_or_default()
}

/// 웹처럼 삭제는 되돌리기 토스트가 떠 있는 동안 미뤘다가 보낸다(Asana 는 지운 댓글을 되살리는 API 가 없다)
#[derive(Debug, Clone)]
pub struct PendingDelete {
    pub task: String,
    pub index: usize,
    pub story: ipc::Story,
}

pub const STORY_UNDO_SECS: u64 = 5;
pub const TASK_UNDO_SECS: u64 = 5;

pub fn story_deleted_msg(lang: i18n::Lang) -> &'static str {
    if lang == i18n::Lang::Ko { "댓글을 삭제했습니다" } else { "Comment deleted" }
}

/// 단축키용 키 정규화: 한글·키릴처럼 라틴이 아닌 글자가 오면 물리 키 자리의 라틴 글자로 바꾼다
/// (두벌식에서 Ctrl+ㅠ → Ctrl+B). 편집기 쪽 단축키(`pane::fmt_shortcut`)와 같은 기준이다.
pub fn latin_key(key: keyboard::Key, physical: keyboard::key::Physical) -> keyboard::Key {
    let keyboard::Key::Character(s) = &key else {
        return key;
    };
    match key.to_latin(physical) {
        Some(c) if s.chars().ne(std::iter::once(c)) => keyboard::Key::Character(c.to_string().as_str().into()),
        _ => key,
    }
}

pub fn task_deleted_msg(lang: i18n::Lang, count: usize) -> String {
    if count <= 1 {
        i18n::strings(lang).task_deleted.to_string()
    } else if lang == i18n::Lang::Ko {
        format!("작업 {count}개를 삭제했습니다")
    } else {
        format!("{count} tasks deleted")
    }
}

/// 댓글 전송 실패 시 입력창 복원용 스냅샷.
struct PendingComment {
    task: String,
    text: String,
    mentions: Vec<(String, String)>,
    images: Vec<InlineAttachment>,
}

/// 대댓글 전송 실패 시 입력창 복원용 스냅샷.
struct PendingReply {
    task: String,
    parent_story_gid: String,
    parent_comment_gid: String,
    text: String,
    mentions: Vec<(String, String)>,
    images: Vec<InlineAttachment>,
}

/// 댓글 수정 전송 실패 시 입력창 복원용 스냅샷.
struct PendingStoryEdit {
    task: String,
    gid: String,
    orig: String,
    edited: String,
    mentions: Vec<(String, String)>,
    images: Vec<InlineAttachment>,
    plain_only: bool,
    pinned_copy: bool,
}

/// 작업 단건·다중 삭제 5초 Undo 대기 항목(되돌리기 시 목록·패널·선택 상태 복구용)
#[derive(Debug, Clone)]
pub struct PendingTaskDeleteEntry {
    pub gid: String,
    pub my_tasks_pos: Option<(usize, ipc::TaskRow)>,
    pub project_positions: Vec<(String, usize, ipc::TaskRow)>,
    pub search_pos: Option<(usize, ipc::TaskRow)>,
    pub detail: Option<ipc::TaskDetail>,
}

#[derive(Debug, Clone)]
pub struct PendingTaskDelete {
    pub id: u64,
    pub entries: Vec<PendingTaskDeleteEntry>,
    pub prev_pane: Option<String>,
    pub prev_selected: Option<String>,
    pub prev_multi: Vec<String>,
}

pub struct Draft {
    pub gid: String,
    /// 서버에서 받은 원본(변경이 없으면 저장하지 않는다)
    pub orig_title: String,
    pub orig_notes: String,
    /// 표시 문법으로 옮길 수 없는 서식(표·이미지·중첩 목록 등)이 있으면 편집을 막는다
    pub notes_locked: bool,
    /// 서식 있는 설명을 표시 문법으로 편집 중(저장할 때 html_notes 로 되돌린다), 그 안의 멘션·작업 링크
    pub notes_rich: bool,
    pub notes_mentions: Vec<(String, String)>,
    /// 서식 있는 설명은 평소 서식대로 그리고, 누르면 표시 문법 편집기로(웹은 그 자리에서 편집)
    pub notes_editing: bool,
    pub title: String,
    pub title_editor: text_editor::Content,
    pub title_dirty: bool,
    pub notes: text_editor::Content,
    pub notes_dirty: bool,
    /// 저장 실패 시 2초 자동 저장 재시도 폭주를 막는다(사용자 재편집·수동 저장 시 해제)
    pub save_failed: bool,
    /// 저장 요청 진행 중 이전 원본 값(저장 실패 시 dirty·원본 복구용)
    pub saving_title: Option<String>,
    pub saving_notes: Option<String>,
    pub comment: text_editor::Content,
    /// 댓글에 넣은 멘션(이름, 사용자 gid) — 보낼 때 멘션 링크로 바꾼다
    pub mentions: Vec<(String, String)>,
    /// 댓글 입력창에 붙여넣은 인라인 이미지 목록 — 보낼 때 `<img data-asana-gid="…"/>` 로 본문에 포함된다
    pub comment_images: Vec<InlineAttachment>,
    /// 전송 전 댓글 서식 미리보기 블록(`Some` 이면 입력창 대신 렌더링 뷰 표시)
    pub comment_preview: Option<Vec<html::Block>>,
}

/// 댓글 칸의 "@검색어" 사람 찾기
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MentionTarget {
    #[default]
    Comment,
    Notes,
    StoryEdit,
    StoryReply,
}

#[derive(Debug, Clone, Default)]
pub struct Mention {
    pub target: MentionTarget,
    pub query: String,
    pub results: Option<Vec<ipc::TypeaheadUser>>,
    pub selected: usize,
    seq: u64,
    /// 지금 보이는 결과가 속한 조회 순번. `seq` 와 다르면 그 결과는 이전 검색어의 것이다(조회 중).
    results_seq: u64,
    /// 결과가 오기 전에 Enter/Tab 을 눌렀다 — 결과가 오면 맨 위를 고른다.
    pick_pending: bool,
}

impl Mention {
    /// 조회 중: 보이는 목록은 지금 검색어의 것이 아니다.
    pub fn waiting(&self) -> bool {
        self.results_seq != self.seq
    }
}

#[cfg(test)]
impl Mention {
    pub fn seq_for_test(&self) -> u64 {
        self.seq
    }
}

/// 커서 앞 "@검색어"(앞이 줄 처음이나 공백, 검색어에 공백 없음)
pub fn mention_query(content: &text_editor::Content) -> Option<String> {
    let pos = content.cursor().position;
    let text = content.text();
    // iced 커서 column 은 바이트 위치다(한글은 3바이트)
    let full = text.split('\n').nth(pos.line)?;
    let line = full.get(..pos.column.min(full.len()))?;
    let at = line.rfind('@')?;
    let before_ok = line[..at].chars().last().is_none_or(char::is_whitespace);
    let q = &line[at + 1..];
    (before_ok && !q.contains(char::is_whitespace) && q.chars().count() <= 30).then(|| q.to_string())
}

/// 댓글 도구 줄 서식(웹: B, I, S, U, 링크, 코드, 번호·글머리표 목록)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fmt {
    Bold,
    Italic,
    Strike,
    Underline,
    Highlight,
    Code,
    Link,
    Quote,
    // "Normal text" 메뉴(줄 단위)
    Normal,
    H1,
    H2,
    H3,
    Bullet,
    Numbered,
    CodeBlock,
}

impl Fmt {
    /// 줄 머리 표시
    fn prefix(self) -> &'static str {
        match self {
            Fmt::H1 => "# ",
            Fmt::H2 => "## ",
            Fmt::H3 => "### ",
            Fmt::Bullet => "- ",
            Fmt::Numbered => "1. ",
            Fmt::Quote => "> ",
            _ => "",
        }
    }
}

/// 셸 메뉴(탑바 Create, 사이드바 Work +, 도움말, 프로필, 사이드바 프로젝트 우클릭·색)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellMenu {
    Create,
    WorkPlus,
    Help,
    Profile,
    Project(String),
    ProjectColor(String),
}

/// 새 섹션을 넣을 자리(웹 Add task ▾ Section = 맨 위, 목록 끝 "+ Add section" = 맨 끝, 섹션 ⋯ 위·아래)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecPos {
    Top,
    Bottom,
    Before(String),
    After(String),
}

/// 커서 줄의 글 스타일(웹: "Normal text" 버튼 이름과 메뉴 체크가 이것을 따른다)
pub fn line_style(text: &str, line: usize) -> Fmt {
    let lines: Vec<&str> = text.split('\n').collect();
    let Some(cur) = lines.get(line) else { return Fmt::Normal };
    // 위쪽에 열린 ``` 가 있으면 코드 블록 안
    if cur.starts_with("```") || lines[..line].iter().filter(|l| l.starts_with("```")).count() % 2 == 1 {
        return Fmt::CodeBlock;
    }
    for f in [Fmt::H3, Fmt::H2, Fmt::H1, Fmt::Bullet] {
        if cur.starts_with(f.prefix()) {
            return f;
        }
    }
    if strip_block_prefix(cur).len() != cur.len() && !cur.starts_with("> ") {
        return Fmt::Numbered;
    }
    Fmt::Normal
}

/// 줄 머리의 블록 표시를 떼어 낸 나머지
fn strip_block_prefix(line: &str) -> &str {
    for p in ["### ", "## ", "# ", "- ", "> "] {
        if let Some(r) = line.strip_prefix(p) {
            return r;
        }
    }
    match line.split_once(". ") {
        Some((n, r)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => r,
        _ => line,
    }
}

/// 태스크 패널에서 붙이는 것(웹: Projects +, Tags, Add dependencies/dependents, 협업자 +)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKind {
    Projects,
    Tags,
    Deps,
    Dependents,
    Followers,
}

impl PickKind {
    pub fn rel(self) -> &'static str {
        match self {
            PickKind::Projects => "projects",
            PickKind::Tags => "tags",
            PickKind::Deps => "dependencies",
            PickKind::Dependents => "dependents",
            PickKind::Followers => "followers",
        }
    }

    fn typeahead(self) -> &'static str {
        match self {
            PickKind::Projects => "project",
            PickKind::Tags => "tag",
            PickKind::Deps | PickKind::Dependents => "task",
            PickKind::Followers => "user",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PanePicker {
    pub kind: PickKind,
    pub query: String,
    pub results: Option<ipc::Typeahead>,
    pub selected: usize,
    seq: u64,
    /// 지금 보이는 결과가 속한 조회 순번(`seq` 와 다르면 조회 중)
    results_seq: u64,
    /// 결과가 오기 전에 Enter 를 눌렀다 — 결과가 오면 고른다
    submit_pending: bool,
}

#[cfg(test)]
impl PanePicker {
    pub fn seq_for_test(&self) -> u64 {
        self.seq
    }
}

#[derive(Debug, Clone, Default)]
pub struct AssigneePicker {
    pub gid: String,
    pub query: String,
    pub results: Option<Vec<ipc::TypeaheadUser>>,
    pub selected: usize,
    seq: u64,
    /// 지금 보이는 결과가 속한 조회 순번(`seq` 와 다르면 조회 중)
    results_seq: u64,
    /// 결과가 오기 전에 Enter 를 눌렀다 — 결과가 오면 고른다
    submit_pending: bool,
}

#[cfg(test)]
impl AssigneePicker {
    pub fn seq_for_test(&self) -> u64 {
        self.seq
    }
}

pub struct App {
    pub pal: theme::Palette,
    pub system_dark: bool,
    pub lang: i18n::Lang,
    pub s: &'static i18n::S,
    pub conn: Conn,
    pub token_input: String,
    pub token_busy: bool,
    pub token_error: Option<String>,
    pub me: Option<ipc::Me>,
    pub sidebar: ipc::Sidebar,
    pub sidebar_open: bool,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub my_tasks: Option<ipc::TaskList>,
    pub projects: HashMap<String, ipc::TaskList>,
    pub inbox: Option<Vec<ipc::Notification>>,
    pub details: HashMap<String, ipc::TaskDetail>,
    details_lru: VecDeque<String>,
    /// 서식 있는 설명·댓글의 파싱 결과("notes:<gid>", "story:<gid>") — view 에서 매번 파싱하지 않도록
    pub rich: HashMap<String, Vec<html::Block>>,
    rich_lru: VecDeque<String>,
    pub collapsed: HashSet<String>,
    /// 목록에서 하위 작업을 펼친 작업
    pub expanded: HashSet<String>,
    /// 이번 세션에 완료 처리한 태스크: 새로고침 전까지 목록에 체크된 채로 남긴다(Asana 동작).
    pub session_completed: HashSet<String>,
    pub images: HashMap<String, image::Handle>,
    images_lru: VecDeque<String>,
    pending_images: HashSet<String>,
    failed_images: HashSet<String>,
    pub draft: Option<Draft>,
    pub adding: Option<(String, String)>,
    pending_create: bool,
    /// 입력 칸을 섹션 맨 위에 연다(툴바·탑바의 작업 추가). false 면 섹션 맨 아래 "작업 추가..." 행.
    pub adding_top: bool,
    /// 새로 만들 작업 종류("approval"|"milestone", 웹 Add task ▾), 없으면 일반 작업
    pub add_subtype: Option<&'static str>,
    /// 섹션 추가 입력(위치, 이름)
    pub adding_section: Option<(SecPos, String)>,
    /// 섹션 머리글: 마우스가 올라간 섹션, ⋯ 메뉴가 열린 섹션, 이름 바꾸는 중(gid, 이름)
    pub section_hover: Option<String>,
    pub section_menu: Option<String>,
    pub renaming_section: Option<(String, String)>,
    /// 태스크 패널 ⋯ 메뉴, 패널 안 하위 작업 입력
    pub pane_menu: bool,
    /// 마우스가 올라간 댓글(도구 줄을 보인다), ⋯ 메뉴가 열린 댓글, 수정·답글 중인 댓글
    pub story_hover: Option<String>,
    pub story_menu: Option<String>,
    pub story_edit: Option<StoryEdit>,
    pub story_reply: Option<StoryReply>,
    pub pending_delete: Option<PendingDelete>,
    pub pending_task_delete: Option<PendingTaskDelete>,
    task_delete_seq: u64,
    /// 댓글·대댓글·댓글 수정 전송 중 실패 복원용 임시 보관
    pending_comment: Option<PendingComment>,
    pending_reply: Option<PendingReply>,
    pending_story_edit: Option<PendingStoryEdit>,
    pub pane_fullscreen: bool,
    /// 페이지 제목 ▾ 메뉴: 0 메뉴, 1 색 고르기, 2 삭제 확인
    pub header_menu: Option<u8>,
    /// 프로젝트 대화상자(설정·공유·상태·복제·템플릿·포트폴리오, 새 포트폴리오·목표)
    pub dialog: Option<dialogs::Dialog>,
    pub shell_menu: Option<ShellMenu>,
    /// 우클릭 메뉴를 연 사이드바 항목이 즐겨찾기 묶음인지(같은 프로젝트가 두 묶음에 있을 수 있다)
    pub shell_starred: bool,
    pub subtask_input: Option<String>,
    pub pane_picker: Option<PanePicker>,
    pub mention: Option<Mention>,
    pub inbox_view: inbox::View,
    /// 시스템 트레이(없으면 None — 트레이 호스트가 없는 데스크톱)
    pub tray: Option<tray::Handle>,
    /// D-Bus 데스크톱 알림 핸들(없으면 notify-send 폴백)
    pub notifier: Option<notify::Handle>,
    /// 목록 행 옆 숫자(웹: 💬 · 📎 · 미완료 하위 작업)
    pub counts: HashMap<String, ipc::Counts>,
    /// 이 PC 에만 저장하는 즐겨찾기·수신함 보관·북마크(localstore.rs)
    pub local: localstore::Local,
    /// 홈 My tasks 위젯 탭(0 Upcoming, 1 Overdue, 2 Completed)
    pub home_tab: usize,
    /// 캘린더 보기의 달(1일)
    pub calendar_month: chrono::NaiveDate,
    pub timeline_start: chrono::NaiveDate,
    /// 홈 "Tasks I've assigned"(None = 아직, Some(Err) = 못 받음 — 검색 API 가 유료 전용) 과 탭
    pub assigned: Option<Result<Vec<ipc::TaskRow>, String>>,
    pub assigned_tab: usize,
    /// 홈 위젯 메뉴(0 My tasks ⋯, 1 Projects Recents ▾, 2 Projects ⋯, 3 Tasks I've assigned ⋯), 프로젝트 위젯 보기(0 최근, 1 즐겨찾기),
    /// 위젯 크기(절반이면 true: My tasks · Projects · Tasks I've assigned) — 앱 안에서만(웹 홈 배치와 동기화 안 함)
    pub home_menu: Option<u8>,
    pub home_proj_starred: bool,
    pub home_half: [bool; 3],
    /// 활동: All activity 탭, 오래된 순
    pub activity_all: bool,
    pub activity_oldest: bool,
    /// 프로젝트 줄의 섹션 ▾ 가 열린 프로젝트
    pub pane_section_menu: Option<String>,
    /// 열 머리글에 마우스가 올라간 열(Some(None) = 이름 열)
    pub header_hover: Option<Option<viewopts::ColId>>,
    /// 이 작업 바로 아래에 새 작업 입력 줄(웹: 이름 편집 중 Enter)
    pub adding_after: Option<String>,
    /// 목록에서 이름을 바로 편집 중인 작업 (gid, 값)
    pub renaming: Option<(String, String)>,
    /// 마우스가 올라간 행(상세 열기 버튼 표시)
    pub hovered: Option<String>,
    /// 목록 행 ⇅ 버튼으로 열린 섹션 이동 메뉴(작업 gid)
    pub row_section_menu: Option<String>,
    /// 댓글 반응 알약 호버 시 지연 조회한 반응 사용자 목록((story_gid, emoji_base) -> users)
    pub reaction_users: HashMap<(String, String), Vec<ipc::UserRef>>,
    reaction_loading: HashSet<(String, String)>,
    /// 보드 카드 좋아요 수 호버 시 지연 조회한 사용자 목록(task_gid -> users)
    pub task_likes: HashMap<String, Vec<ipc::UserRef>>,
    task_likes_loading: HashSet<String>,
    /// 태스크 패널에서 펼친 답글 스레드(부모 comment_gid 또는 story gid)
    pub expanded_threads: HashSet<String>,
    /// 웹처럼 최신 댓글 3개만 보이다가 "N more comments" 를 누른 작업
    pub comments_expanded: HashSet<String>,
    /// 태스크 패널 프로젝트 아래 커스텀 필드 접힘 여부
    pub pane_proj_collapsed: bool,
    /// 태스크 패널 "Inherited projects"(부모 작업의 프로젝트) 접힘 여부
    pub pane_inherited_collapsed: bool,
    /// 웹 "Search fields": Some 이면 프로젝트 머리글에 검색 칸을 열고 필드 줄을 이름·값으로 거른다
    pub pane_field_query: Option<String>,
    /// 태스크 패널 하위작업 정렬(true: 미완료 우선)
    pub subtask_sort_incomplete: bool,
    /// 마우스가 올라간 태스크 패널 프로젝트 행(× 제거 버튼 표시)
    pub pane_proj_hover: Option<String>,
    /// 마우스가 올라간 리사이즈 경계선
    pub grip_hover: Option<shell::Divider>,
    pub search_open: bool,
    pub search_kind: search::Kind,
    pub search_results: Option<ipc::Typeahead>,
    search_seq: u64,
    /// 입력 중 조회(검색·멘션·고르기)를 글자마다 보내지 않게 하는 표
    type_pause: ipc::TypePause,
    /// 끄기·창 닫기 전에 보낸 저장의 결과를 기다리는 중(`Message::Quit`·`Message::CloseWindow` → `Message::LeaveAfterSave`)
    leave_pending: Option<Leave>,
    /// 열려 있는 창. 트레이에 숨어 있는 동안에는 `None`(창 없이 앱만 살아 있다)
    pub window: Option<window::Id>,
    /// 트레이 아이콘이 떠 있다(`Message::TrayReady`). 이때만 창 닫기가 숨기가 된다 — 트레이가 없으면 다시 열 길이 없다.
    pub tray_online: bool,
    /// 열린 담당자 선택 (작업 gid, 검색어, 결과, 요청 순번)
    pub assignee_picker: Option<AssigneePicker>,
    /// 열린 마감일 선택 팝오버
    pub due_picker: Option<picker::DuePicker>,
    /// 끌고 있는 작업과 현재 놓일 대상(행 gid 또는 "section:<gid>")
    pub dragging: Option<String>,
    /// 끌고 있는 세로 경계(사이드바·작업 패널 폭)
    pub resizing: Option<shell::Divider>,
    /// 끌고 있는 테이블 열 경계
    pub col_resizing: Option<list::ColResize>,
    /// 댓글 도구 줄의 열린 메뉴: 0 = 글 스타일(Normal text), 1 = 더보기
    pub fmt_menu: Option<u8>,
    /// 목록마다 필터·정렬·그룹(viewopts), 열린 툴바 메뉴
    pub views: HashMap<String, viewopts::ViewOpts>,
    pub view_menu: Option<viewopts::Menu>,
    pub drag_over: Option<String>,
    /// 우클릭 메뉴가 열린 작업
    pub context_menu: Option<String>,
    /// 복제 대화상자
    pub dup: Option<ctxmenu::DupDialog>,
    /// 여러 개 선택(Ctrl+클릭, Shift+↑/↓). 2개 이상이면 아래 일괄 작업 바
    pub multi: Vec<String>,
    /// 현재 눌린 수식키(행 클릭이 Ctrl/Shift 와 함께인지 판단)
    pub mods: keyboard::Modifiers,
    /// Tab 을 누르고 있는 동안(Tab 조합 단축키)
    tab_down: bool,
    pub search: String,
    pub toast: Option<String>,
    pub toast_seq: u64,
    pub error: Option<String>,
    pub width: f32,
    pub height: f32,
    pub zoom: f32,
    closed_tabs: Vec<Tab>,
    last_created: Option<String>,
    /// 1~3단계 확장 상태
    pub bulk_menu: Option<u8>,
    pub ctx_convert_open: bool,
    pub search_cursor: Option<usize>,
    pub search_filters_open: bool,
    pub search_only_incomplete: bool,
    pub cal_week_mode: bool,
    pub cal_week_start: chrono::NaiveDate,
    pub cal_show_undated: bool,
    pub cal_more_day: Option<chrono::NaiveDate>,
    pub timeline_zoom: i8,
    pub timeline_show_undated: bool,
    pub custom_status_menu: bool,
    pub cf_menu: Option<(String, String)>,
    pub cf_edit: Option<(String, String, String)>,
    pub composer_popup: Option<u8>,
    pub comment_focused: bool,
    pub project_overviews: HashMap<String, ipc::ProjectOverview>,
    pub home_period: u8,
    pub inbox_expanded: HashSet<String>,
    pub inbox_bundle_expanded: HashSet<String>,
    pub inbox_next_offset: Option<String>,
    pub inbox_loading_more: bool,
    pub inbox_more_error: Option<String>,
    pub inbox_refreshing_for_more: bool,
    pub inbox_more_recovered: bool,
    pub list_scroll_x: f32,
    pub settings_open: bool,
    pub shortcuts_open: bool,
    pub my_tasks_all_completed: bool,
    /// 인앱 검색 결과 페이지 상태(None = 로딩 중)
    pub search_page_tasks: Option<ipc::TaskList>,
    pub search_page_error: Option<String>,
    /// 인앱 프로젝트 전체 목록 페이지 상태(None = 로딩 중)
    pub projects_list: Option<Vec<ipc::ProjectSummary>>,
    pub projects_list_error: Option<String>,
    pub projects_filter: String,
    /// 인앱 포트폴리오 목록 및 개별 상세 페이지 상태
    pub portfolios_list: Option<Vec<ipc::PortfolioRef>>,
    pub portfolios_list_error: Option<String>,
    pub portfolio_details: HashMap<String, ipc::PortfolioDetail>,
    pub portfolio_detail_errors: HashMap<String, String>,
    pub portfolio_add_open: bool,
    /// 인앱 팀 Overview 페이지 상태
    pub team_details: HashMap<String, ipc::TeamDetail>,
    pub team_detail_errors: HashMap<String, String>,
    /// 인앱 사용자 프로필 페이지 상태
    pub user_profiles: HashMap<String, ipc::UserProfile>,
    pub user_profile_lists: HashMap<String, ipc::TaskList>,
    pub user_profile_errors: HashMap<String, String>,
    /// 핵심 5개 화면 로드 실패 오류 상태(무한 Loading 대신 오류+재시도 표시)
    pub my_tasks_error: Option<String>,
    pub project_errors: HashMap<String, String>,
    pub project_overview_errors: HashMap<String, String>,
    pub inbox_error: Option<String>,
    pub task_errors: HashMap<String, String>,
    /// 기동 직후 또는 연결 완료 후 적용할 대기 중 딥링크
    pub pending_deeplink: Option<deeplink::Route>,
    /// 딥링크로 지정된 강조 대상 댓글/스토리 GID
    pub highlighted_comment: Option<String>,
    /// 로딩 스켈레톤·미니 스피너 애니메이션 위상(0.0..1.0, 로딩 중에만 프레임 구독으로 갱신)
    pub loading_phase: f32,
    loading_origin: Option<std::time::Instant>,
    loading_last_frame: Option<std::time::Instant>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Booted(Result<ipc::Me, String>),
    Retry,
    TokenInput(String),
    TokenSubmit,
    TokenSaved(Result<ipc::Ref, String>),
    SidebarLoaded(Result<ipc::Sidebar, String>),
    MyTasksLoaded(Result<ipc::TaskList, String>),
    ProjectLoaded(String, Result<ipc::TaskList, String>),
    InboxLoaded(Result<ipc::InboxPage, String>),
    InboxScrolled(iced::widget::scrollable::Viewport),
    ListBodyScrolled(iced::widget::scrollable::Viewport),
    ListHeadScrolled(iced::widget::scrollable::Viewport),
    InboxLoadMore,
    InboxMoreLoaded(Result<ipc::InboxPage, String>),
    InboxToggleBundle(String),
    TaskLoaded(String, Result<ipc::TaskDetail, String>),
    ImageLoaded(String, Result<Vec<u8>, String>),
    Navigate(Page),
    SetMode(ListMode),
    OpenTask(String),
    ClosePane,
    ToggleSidebar,
    ToggleSection(String),
    ToggleComplete(String, bool),
    Patched(String, Result<ipc::TaskDetail, String>),
    TitleEdited(String),
    TitleAction(text_editor::Action),
    NotesAction(text_editor::Action),
    /// 서식대로 그려 둔 설명을 눌러 편집 시작
    EditNotes,
    FinishNotesEdit,
    CheckNotesFocus,
    NotesFocusChecked(bool),
    FlushDraft,
    CommentAction(text_editor::Action),
    CommentFormat(Fmt),
    FmtMenu(Option<u8>),
    ViewMenu(Option<viewopts::Menu>),
    ViewSet(viewopts::Change),
    CopyCommentMarkdown,
    CommentSubmit,
    CommentAdded(String, Option<String>, Result<ipc::Story, String>),
    StartAdd(String),
    Select(String),
    Hover(Option<String>),
    RowSectionMenu(Option<String>),
    ReactionHover(String, String),
    ReactionUsersLoaded(String, String, Result<Vec<ipc::UserRef>, String>),
    TaskLikesHover(String),
    TaskLikesLoaded(String, Result<Vec<ipc::UserRef>, String>),
    ToggleThread(String),
    ExpandComments(String),
    TogglePaneProjFields,
    TogglePaneInherited,
    PaneFieldSearch(Option<String>),
    ToggleSubtaskSort,
    PaneProjHover(Option<String>),
    PaneProjUnhover(String),
    GripHover(Option<shell::Divider>),
    GripUnhover(shell::Divider),
    StartRename(String),
    RenameEdited(String),
    RenameSubmit,
    CheckRenameFocus,
    RenameFocusChecked(bool),
    MoveSelection(i32),
    AssignMe,
    ToggleLike,
    DeleteSelected,
    TaskDeleteUndo,
    TaskDeleteCommit(u64),
    Deleted(String, Result<(), String>),
    TogglePaneFullscreen,
    FocusComment,
    FocusDescription,
    TabKey(bool),
    Minimize,
    OpenSearch,
    CloseSearch,
    SearchKind(search::Kind),
    SearchSubmit,
    SearchResults(u64, Result<ipc::Typeahead, String>),
    SearchPickTask(String),
    SearchPickProject(String, String),
    /// Ctrl+↑/↓ (같은 섹션 안), Ctrl+Shift+↑/↓ (이웃 섹션)
    MoveSelected { dir: i32, across: bool },
    /// 목록 행 클릭(Ctrl: 선택 토글, Shift: 범위 선택, 그 외: 패널 열기)
    RowClick(String),
    HtmlLink(html::Link),
    DragStart(String),
    DragOverSection(String),
    DragEnd,
    /// 세로 경계 끌기: 누름, 커서 x(창 기준), 놓음, 더블클릭(기본 폭으로)
    ResizeStart(shell::Divider),
    ResizeMove(f32),
    ResizeEnd,
    ResizeReset(shell::Divider),
    /// 테이블 열 너비 끌기: 누름(대상, 시작 너비), 커서 x, 놓음, 더블클릭(기본 폭으로)
    ColResizeStart(viewopts::ColWidthTarget, f32),
    ColResizeMove(f32),
    ColResizeEnd,
    ColResizeReset(viewopts::ColWidthTarget),
    OpenContextMenu(String),
    CloseContextMenu,
    CtxDuplicate(String),
    CtxNewTab(String),
    CtxCopyLink(String),
    CtxDelete(String),
    DupName(String),
    DupToggle(usize),
    DupSubmit,
    DupClose,
    Duplicated(String, Result<ipc::TaskRow, String>),
    Modifiers(keyboard::Modifiers),
    ClearMulti,
    BulkAssignee,
    BulkDue,
    ToggleSubtasks(String),
    /// Tab+1..9: 내 작업 N 번째 섹션으로
    MoveToSection(usize),
    Moved(Result<(), String>),
    OpenAssigneePicker(String),
    AssigneeQuery(String),
    AssigneeSubmit,
    AssigneeResults(u64, Result<ipc::Typeahead, String>),
    PickAssignee(String, Option<ipc::UserRef>),
    CloseAssigneePicker,
    OpenDuePicker(String, picker::Anchor),
    DuePickerMonth(i32),
    CloseDuePicker,
    SetDue(String, Option<String>),
    /// 탑바 "생성": 현재 목록의 첫 섹션에 입력 칸을 연다(목록이 아니면 내 작업으로 이동 후)
    Create,
    AddEdited(String),
    AddSubmit,
    AddCancel,
    /// 웹 "Add task ▾": 작업 종류를 고르고 입력 시작
    CreateKind(Option<&'static str>),
    StartAddSection(SecPos),
    StartAddTop(String),
    PaneMenu(bool),
    /// 댓글 hover 도구 줄·⋯ 메뉴: (작업 gid, 댓글 gid)
    /// (댓글 키, 들어옴): 나갈 때는 지금 그 키일 때만 지운다(아래→위로 옮길 때 들어옴이 먼저 온다)
    StoryHover(String, bool),
    StoryMenu(Option<String>),
    StoryLike(String, String),
    StoryPin(String, String, bool),
    StoryCopyLink(String),
    StoryEditStart(String, String),
    StoryEditAction(text_editor::Action),
    StoryEditSave,
    StoryEditCancel,
    StoryReplyStart(String, String),
    StoryReplyAction(text_editor::Action),
    StoryReplySubmit,
    StoryReplyCancel,
    StoryDelete(String, String),
    StoryDeleteUndo,
    /// 되돌리기 시간이 지나면 그 댓글 삭제를 보낸다
    StoryDeleteCommit(String),
    StoryUpdated(String, Result<ipc::Story, String>),
    StoryDeleted(String, Result<(), String>),
    HeaderMenu(bool),
    /// 지금 목록을 CSV 로 저장(포털 저장 창) / 인쇄용 화면으로 열기, 작업 인쇄
    ExportCsv,
    PrintList,
    PrintTask(String),
    Exported(Result<Option<String>, String>),
    OpenDialog(dialogs::Kind, String),
    DialogClose,
    DialogName(String),
    DialogNotes(text_editor::Action),
    DialogDue(String),
    DialogQuery(String),
    DialogUsers(u64, Result<ipc::Typeahead, String>),
    DialogPick(String, String),
    DialogRemove(String),
    DialogTeam(String),
    DialogDefaultView(&'static str),
    DialogPrivacy(&'static str),
    DialogStatus(&'static str),
    DialogSubmit,
    DialogDone(Result<Option<ipc::Ref>, String>),
    DialogPortfolios(Result<Vec<ipc::PortfolioRef>, String>),
    DialogMemberDone(Result<(), String>),
    ProjectsListLoaded(Result<Vec<ipc::ProjectSummary>, String>),
    ProjectsFilter(String),
    PortfoliosListLoaded(Result<Vec<ipc::PortfolioRef>, String>),
    PortfolioDetailLoaded(String, Result<ipc::PortfolioDetail, String>),
    PortfolioAddMenu(bool),
    PortfolioAddItem(String, String),
    PortfolioRemoveItem(String, String),
    PortfolioMutated(String, Result<(), String>),
    TeamDetailLoaded(String, Result<ipc::TeamDetail, String>),
    TeamRemoveMember(String, String),
    TeamMemberRemoved(String, Result<(), String>),
    UserProfileLoaded(String, Result<ipc::UserProfile, String>),
    DialogCustomizeLoaded(String, Result<ipc::ProjectCustomize, String>),
    DialogFieldType(&'static str),
    DialogAddCustomField(String),
    DialogRemoveCustomField(String),
    DialogCustomFieldDone(String, Result<(), String>),
    DialogInstantiateTemplate(String, String),
    DialogTemplateInstantiated(String, Result<ipc::TaskRow, String>),
    ProjectIcon(String, String),
    ShellMenu(Option<ShellMenu>),
    ShellProject(String, bool),
    /// 사이드바 프로젝트 "Open in new tab"
    ProjectNewTab(String, String),
    /// 글을 클립보드에 넣고 알림
    CopyText(String),
    HeaderSub(u8),
    ProjectColor(String, String),
    ArchiveProject(String),
    DeleteProject(String),
    ProjectDone(Option<String>, bool, Result<(), String>),
    /// 그 작업 좋아요 토글(보드 카드 엄지)
    LikeTask(String),
    ActivityTab(bool),
    InboxMenu(Option<inbox::Menu>),
    Tray(tray::Event),
    TrayReady(tray::Handle),
    NotifyReady(notify::Handle),
    NotifyActivated(notify::Action),
    CountsLoaded(Result<HashMap<String, ipc::Counts>, String>),
    /// 이 PC 즐겨찾기 토글, 수신함 카드 보관·북마크(그 작업의 알림 전부), Bookmarks·Archive 탭
    ToggleLocalStar(ipc::ProjectRef),
    /// 사이드바 Work 프로젝트를 위·아래로(이 PC 순서)
    MoveSidebar(String, i32),
    ArchiveCard(String),
    BookmarkCard(String),
    InboxLocalTab(Option<u8>),
    HomeTab(usize),
    /// 캘린더 달 옮기기(-1 이전, +1 다음, 0 오늘)
    CalMonth(i32),
    TimelineShift(i32),
    AssignedLoaded(Result<Vec<ipc::TaskRow>, String>),
    SearchPageLoaded(String, bool, Result<Vec<ipc::TaskRow>, String>),
    AssignedTab(usize),
    HomeMenu(Option<u8>),
    HomeProjStarred(bool),
    HomeSize(usize, bool),
    /// 수신함 카드 열기: 그 작업으로 가고, 그 작업의 알림을 읽음으로(웹과 같음)
    OpenNotification(String),
    InboxReadDone(Result<(), String>),
    InboxFilter(inbox::Filter),
    InboxClearFilters,
    InboxSort(bool),
    InboxDensity(bool),
    InboxExpand(bool),
    /// 수신함 탭: false = Activity, true = @Mentioned
    InboxTab(bool),
    MentionResults(u64, Result<ipc::Typeahead, String>),
    MentionPickWhenReady,
    /// 끄기 요청(Ctrl+Q·트레이 종료)
    Quit,
    /// 창 닫기 요청(창 닫기 버튼·Ctrl+Shift+W). 트레이가 떠 있으면 창만 닫고 트레이에 남고, 없으면 끈다
    CloseWindow,
    /// 끄기·창 닫기 전에 보낸 저장이 끝났다
    LeaveAfterSave(Leave),
    /// 창이 닫혔다(앱이 닫은 것이 아니면 여기서 상태를 맞춘다)
    WindowClosed(window::Id),
    MentionMove(i32),
    /// 멘션 고르기(gid, 이름)
    PickMention(String, String),
    /// 댓글 칸 아래 "@" 버튼
    InsertAt,
    CloseMention,
    /// 첨부: 파일 선택기 열기, 고른/끌어 놓은 파일 올리기, 지우기
    AttachFiles,
    FilesPicked(String, Vec<String>),
    FileDropped(std::path::PathBuf),
    Uploaded(String, Result<ipc::Attachment, String>),
    DeleteAttachment(String, String),
    AttachmentDeleted(String, Result<(), String>),
    /// Asana 호스팅 첨부 파일 로컬 열기(gid, 이름, 실패 시 폴백 view_url)
    OpenAttachment(String, String, String),
    AttachmentOpened(String, Result<std::path::PathBuf, String>),
    /// 댓글 ⋯ '알림 끄기': 현재 사용자를 작업 팔로워에서 제거한다
    StopNotifications(String),
    ActivityOrder(bool),
    OpenPanePicker(PickKind),
    PanePickerQuery(String),
    PanePickerSubmit,
    PanePickerResults(u64, Result<ipc::Typeahead, String>),
    PanePick(PickKind, String),
    RemoveRel(PickKind, String),
    ClosePanePicker,
    PaneSectionMenu(Option<String>),
    /// 패널 프로젝트 줄에서 섹션 바꾸기(작업, 섹션)
    PaneMoveSection(String, String),
    RelDone(String, Result<(), String>),
    /// 웹 "Convert to"(작업·마일스톤·승인)
    Convert(String, &'static str),
    /// 승인 작업: Approve · Request changes · Reject
    SetApproval(String, &'static str),
    StartSubtask,
    SubtaskEdited(String),
    SubtaskSubmit,
    SubtaskCreated(String, Result<ipc::TaskRow, String>),
    /// 패치 후 목록도 다시 읽는다(종류가 바뀌는 변경)
    PatchedReload(String, Result<ipc::TaskDetail, String>),
    SectionHover(Option<String>),
    /// 마우스가 그 섹션 머리글을 떠남(다른 머리글에 먼저 들어갔으면 무시)
    SectionUnhover(String),
    SectionMenu(Option<String>),
    StartRenameSection(String),
    SectionRenameEdited(String),
    SectionRenameSubmit,
    CheckSectionRenameFocus,
    SectionRenameFocusChecked(bool),
    DeleteSection(String),
    /// 섹션 복제(project_gid, section_gid, section_name)
    DuplicateSection(String, String, String),
    SectionDuplicated(Result<ipc::DuplicateSectionResult, String>),
    /// 프로젝트 CSV 가져오기(project_gid)
    ImportCsv(String),
    CsvFilePicked(String, Option<String>),
    CsvImported(String, Result<ipc::ImportCsvResult, String>),
    SectionDone(Result<(), String>),
    /// 섹션 ⋯ "Expand / Collapse all groups"
    CollapseAll(bool),
    HeaderHover(Option<Option<viewopts::ColId>>),
    HeaderUnhover(Option<viewopts::ColId>),
    SectionEdited(String),
    SectionSubmit,
    SectionCancel,
    SectionCreated(Result<ipc::Ref, String>),
    Created(Result<ipc::TaskRow, String>),
    SearchEdited(String),
    NewTab,
    CloseTab(usize),
    SelectTab(usize),
    CycleTab(i32),
    DragWindow,
    Changed(ipc::Changed),
    Refresh,
    OpenUrl(String),
    SystemTheme(iced::theme::Mode),
    Resized(Size),
    Unfocused,
    /// (키, 수식키, 입력 위젯이 이미 소비했는가)
    Key(keyboard::Key, keyboard::Modifiers, bool),
    Back,
    Forward,
    ReopenTab,
    MoveTab(i32),
    Zoom(i32),
    CopyLink,
    Find,
    NewWindow,
    DismissToast(u64),
    DismissError,
    Noop,
    ShotRun(usize),
    ShotTake(usize),
    ShotSaved(usize, window::Screenshot),
    /// 1~3단계 신규 메시지
    ForceRefresh,
    LoadAllCompleted,
    DuePickerMode(bool),
    DuePickerToggleTime,
    DueTimeEdited(String),
    DueTimeApply(String),
    DueTimePreset(String, &'static str),
    SetStartDate(String, Option<String>),
    BulkMenu(Option<u8>),
    BulkMoveSection(String),
    BulkAddProject(String),
    BulkComplete(bool),
    CtxAddSubtask(String),
    CtxConvertMenu(bool),
    SearchToggleFilters,
    SearchToggleIncomplete,
    SearchCompletedShortcut,
    CalToggleWeek(bool),
    CalWeekShift(i32),
    CalToggleUndated,
    CalMoreDay(Option<chrono::NaiveDate>),
    CalAddOnDay(chrono::NaiveDate),
    TimelineZoom(i8),
    TimelineToggleUndated,
    CustomStatusMenu(bool),
    SetCustomStatus(String, String),
    CfOpenMenu(Option<(String, String)>),
    CfSetEnum(String, String, Option<String>),
    CfToggleMultiEnum(String, String, String),
    CfStartEdit(String, String, String),
    CfEditChanged(String),
    CfEditSubmit,
    CfEditCancel,
    CreateTagAndAttach(String),
    TagCreated(String, Result<ipc::TagRef, String>),
    NotesFormat(Fmt),
    StoryEditFormat(Fmt),
    StoryReplyFormat(Fmt),
    ToggleCommentPreview(MentionTarget),
    EditorPaste(MentionTarget),
    EditorPasteRead(MentionTarget, Option<paste::ClipContent>),
    EditorPasteApply(MentionTarget, String, Vec<(String, String)>),
    ClipboardImageUploaded(MentionTarget, String, Result<ipc::Attachment, String>),
    RemoveComposerImage(MentionTarget, String),
    ComposerPopup(Option<u8>),
    InsertTextInComment(String),
    ProjectOverviewLoaded(String, Result<ipc::ProjectOverview, String>),
    HomePeriod(u8),
    InboxToggleExpand(String),
    InboxLikeStory(String, String),
    InboxMarkRead(Vec<String>),
    InboxMarkUnread(String),
    DialogStart(String),
    ToggleSettings(bool),
    ToggleShortcuts(bool),
    SetThemeOverride(Option<String>),
    SetLangOverride(Option<String>),
    SwitchWorkspace(String),
    /// 단일 인스턴스 소켓으로 전달된 외부 URL(또는 단순 창 포커스 요청)
    ExternalOpen(Option<String>),
    /// 로딩 UI 표시 중에만 수신하는 프레임 틱(유휴 시 구독 해제)
    LoadingFrame(std::time::Instant),
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let mut local = if cfg!(test) || shots::dir().is_some() { localstore::Local::default() } else { localstore::load() };
        // 캡처 실행에서만: ASANA_UI_THEME=dark|light 로 테마를 고정한다(시스템 테마와 무관하게 두 테마를 모두 찍기 위함).
        if !cfg!(test) && shots::dir().is_some() && let Ok(t) = std::env::var("ASANA_UI_THEME") {
            local.theme_override = Some(t);
        }
        let lang = match local.lang_override.as_deref() {
            Some("ko") => i18n::Lang::Ko,
            Some("en") => i18n::Lang::En,
            _ => i18n::detect(),
        };
        let pal = match local.theme_override.as_deref() {
            Some("dark") => theme::Palette::DARK,
            _ => theme::Palette::LIGHT,
        };
        let home_half = local.home_half.unwrap_or([false, true, true]);
        let (tabs, active, win) = if cfg!(test) || shots::dir().is_some() {
            (vec![Tab::new(Page::MyTasks)], 0, session::WindowState::default())
        } else {
            session::load_full().unwrap_or_else(|| (vec![Tab::new(Page::MyTasks)], 0, session::WindowState::default()))
        };
        let zoom = win.zoom.unwrap_or(1.0);
        let width = win.width.unwrap_or(1280.0) / zoom;
        let height = win.height.unwrap_or(860.0) / zoom;
        let today = dates::today();
        let (window_id, open_window) = window::open(Self::window_settings(Size::new(win.width.unwrap_or(1280.0), win.height.unwrap_or(860.0))));
        let app = Self {
            pal,
            system_dark: false,
            lang,
            s: i18n::strings(lang),
            conn: Conn::Connecting,
            token_input: String::new(),
            token_busy: false,
            token_error: None,
            me: None,
            sidebar: ipc::Sidebar::default(),
            sidebar_open: true,
            tabs,
            active,
            my_tasks: None,
            projects: HashMap::new(),
            inbox: None,
            details: HashMap::new(),
            details_lru: VecDeque::new(),
            rich: HashMap::new(),
            rich_lru: VecDeque::new(),
            collapsed: HashSet::new(),
            expanded: HashSet::new(),
            session_completed: HashSet::new(),
            images: HashMap::new(),
            images_lru: VecDeque::new(),
            pending_images: HashSet::new(),
            failed_images: HashSet::new(),
            draft: None,
            adding: None,
            pending_create: false,
            adding_top: false,
            add_subtype: None,
            adding_section: None,
            section_hover: None,
            section_menu: None,
            renaming_section: None,
            header_hover: None,
            pane_menu: false,
            story_hover: None,
            story_menu: None,
            story_edit: None,
            story_reply: None,
            pending_delete: None,
            pending_task_delete: None,
            task_delete_seq: 0,
            pending_comment: None,
            pending_reply: None,
            pending_story_edit: None,
            pane_fullscreen: false,
            header_menu: None,
            dialog: None,
            shell_menu: None,
            shell_starred: false,
            subtask_input: None,
            pane_picker: None,
            mention: None,
            inbox_view: inbox::View::default(),
            tray: None,
            notifier: None,
            counts: HashMap::new(),
            local,
            home_tab: 0,
            timeline_start: calendar::timeline_shift(today, 0),
            calendar_month: {
                use chrono::Datelike;
                today.with_day(1).unwrap_or(today)
            },
            assigned: None,
            assigned_tab: 0,
            home_menu: None,
            home_proj_starred: false,
            home_half,
            activity_all: false,
            activity_oldest: false,
            pane_section_menu: None,
            adding_after: None,
            renaming: None,
            hovered: None,
            row_section_menu: None,
            reaction_users: HashMap::new(),
            reaction_loading: HashSet::new(),
            task_likes: HashMap::new(),
            task_likes_loading: HashSet::new(),
            expanded_threads: HashSet::new(),
            comments_expanded: HashSet::new(),
            pane_proj_collapsed: false,
            pane_inherited_collapsed: false,
            pane_field_query: None,
            subtask_sort_incomplete: false,
            pane_proj_hover: None,
            grip_hover: None,
            tab_down: false,
            multi: Vec::new(),
            context_menu: None,
            dragging: None,
            resizing: None,
            col_resizing: None,
            fmt_menu: None,
            views: if cfg!(test) || shots::dir().is_some() { HashMap::new() } else { viewopts::load() },
            view_menu: None,
            drag_over: None,
            dup: None,
            mods: keyboard::Modifiers::empty(),
            due_picker: None,
            assignee_picker: None,
            search_open: false,
            search_kind: search::Kind::All,
            search_results: None,
            search_seq: 0,
            type_pause: ipc::TypePause::default(),
            leave_pending: None,
            window: Some(window_id),
            tray_online: false,
            search: String::new(),
            toast: None,
            toast_seq: 0,
            error: None,
            width,
            height,
            zoom,
            closed_tabs: Vec::new(),
            last_created: None,
            bulk_menu: None,
            ctx_convert_open: false,
            search_cursor: None,
            search_filters_open: false,
            search_only_incomplete: false,
            cal_week_mode: true,
            cal_week_start: calendar::week_start(today),
            cal_show_undated: false,
            cal_more_day: None,
            timeline_zoom: 0,
            timeline_show_undated: false,
            custom_status_menu: false,
            cf_menu: None,
            cf_edit: None,
            composer_popup: None,
            comment_focused: false,
            project_overviews: HashMap::new(),
            home_period: 0,
            inbox_expanded: HashSet::new(),
            inbox_bundle_expanded: HashSet::new(),
            inbox_next_offset: None,
            inbox_loading_more: false,
            inbox_more_error: None,
            inbox_refreshing_for_more: false,
            inbox_more_recovered: false,
            list_scroll_x: 0.0,
            settings_open: false,
            shortcuts_open: false,
            my_tasks_all_completed: false,
            search_page_tasks: None,
            search_page_error: None,
            projects_list: None,
            projects_list_error: None,
            projects_filter: String::new(),
            portfolios_list: None,
            portfolios_list_error: None,
            portfolio_details: HashMap::new(),
            portfolio_detail_errors: HashMap::new(),
            portfolio_add_open: false,
            team_details: HashMap::new(),
            team_detail_errors: HashMap::new(),
            user_profiles: HashMap::new(),
            user_profile_lists: HashMap::new(),
            user_profile_errors: HashMap::new(),
            my_tasks_error: None,
            project_errors: HashMap::new(),
            project_overview_errors: HashMap::new(),
            inbox_error: None,
            task_errors: HashMap::new(),
            pending_deeplink: deeplink::take_initial(),
            highlighted_comment: None,
            loading_phase: loading::STATIC_PHASE,
            loading_origin: None,
            loading_last_frame: None,
        };
        let boot = Task::batch([
            open_window.discard(),
            Task::perform(ipc::ensure_daemon(), Message::Booted),
            iced::system::theme().map(Message::SystemTheme),
        ]);
        (app, boot)
    }

    /// 창 설정(첫 창과 트레이에서 다시 여는 창이 같이 쓴다). `size` 는 배율을 곱한 크기.
    fn window_settings(size: Size) -> window::Settings {
        window::Settings {
            size,
            // 맥 앱 BrowserWindow minWidth 500 / minHeight 700
            min_size: Some(Size::new(500.0, 700.0)),
            // 창 닫기 요청은 앱이 받는다(`Message::CloseWindow`: 저장 안 된 수정을 먼저 보내고, 숨거나 끈다)
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                application_id: "asana-ui".into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn title(&self) -> String {
        match &self.tab().page {
            Page::Home => format!("{} - {APP}", self.s.home),
            Page::MyTasks => format!("{} - {APP}", self.s.my_tasks),
            Page::Inbox => format!("{} - {APP}", self.s.inbox),
            Page::Projects => format!("{} - {APP}", self.s.projects),
            Page::Project { name, .. } => format!("{name} - {APP}"),
            Page::Portfolios => format!("{} - {APP}", self.s.portfolios),
            Page::Portfolio { name, .. } => format!("{name} - {APP}"),
            Page::Team { name, .. } => format!("{name} - {APP}"),
            Page::Profile { name, .. } => format!("{name} - {APP}"),
            Page::Search { title, .. } => format!("{title} - {APP}"),
        }
    }

    fn theme(&self) -> iced::Theme {
        self.pal.iced_theme()
    }

    // iced::daemon 은 창마다 묻는다. 창은 하나뿐이라 어느 창이든 같은 답을 준다.
    fn view_window(&self, _id: window::Id) -> Element<'_, Message> {
        self.view()
    }

    fn title_window(&self, _id: window::Id) -> String {
        self.title()
    }

    fn theme_window(&self, _id: window::Id) -> iced::Theme {
        self.theme()
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub(crate) fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    fn set_toast(&mut self, msg: impl Into<String>, secs: u64) -> Task<Message> {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast = Some(msg.into());
        if secs == 0 {
            Task::none()
        } else {
            Task::perform(async move { tokio::time::sleep(Duration::from_secs(secs)).await }, move |_| Message::DismissToast(seq))
        }
    }

    fn clear_toast(&mut self) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        self.toast = None;
    }

    fn touch_lru(order: &mut VecDeque<String>, key: &str) {
        if let Some(pos) = order.iter().position(|k| k == key) {
            order.remove(pos);
        }
        order.push_back(key.to_string());
    }

    fn insert_rich(&mut self, key: String, blocks: Vec<html::Block>) {
        const MAX_UI_RICH: usize = 512;
        Self::touch_lru(&mut self.rich_lru, &key);
        self.rich.insert(key, blocks);
        let protected_notes = self.tab().pane.as_ref().map(|g| format!("notes:{g}"));
        while self.rich.len() > MAX_UI_RICH {
            let Some(pos) = self.rich_lru.iter().position(|k| Some(k) != protected_notes.as_ref()) else {
                break;
            };
            if let Some(evict) = self.rich_lru.remove(pos) {
                self.rich.remove(&evict);
            }
        }
    }

    /// 열려 있는 팝오버·인라인 편집·다중 선택 상태를 일괄 정리한다(화면 전환·워크스페이스 전환 시 누수 방지).
    fn clear_transient_ui(&mut self) {
        self.search_open = false;
        self.search_cursor = None;
        self.portfolio_add_open = false;
        self.renaming = None;
        self.renaming_section = None;
        self.adding = None;
        self.adding_top = false;
        self.adding_after = None;
        self.add_subtype = None;
        self.adding_section = None;
        self.pane_picker = None;
        self.assignee_picker = None;
        self.due_picker = None;
        self.context_menu = None;
        self.ctx_convert_open = false;
        self.view_menu = None;
        self.header_menu = None;
        self.section_menu = None;
        self.pane_menu = false;
        self.pane_section_menu = None;
        self.row_section_menu = None;
        self.shell_menu = None;
        self.home_menu = None;
        self.inbox_view.menu = None;
        self.bulk_menu = None;
        self.fmt_menu = None;
        self.composer_popup = None;
        self.comment_focused = false;
        self.custom_status_menu = false;
        self.story_menu = None;
        self.story_edit = None;
        self.story_reply = None;
        self.mention = None;
        self.subtask_input = None;
        self.cf_menu = None;
        self.cf_edit = None;
        self.multi.clear();
        self.dragging = None;
        self.drag_over = None;
        self.cal_more_day = None;
        self.pane_fullscreen = false;
    }

    fn commit_pending_task_delete(&mut self) -> Task<Message> {
        let Some(p) = self.pending_task_delete.take() else { return Task::none() };
        if self.toast.as_deref() == Some(task_deleted_msg(self.lang, p.entries.len()).as_str()) {
            self.clear_toast();
        }
        Task::batch(
            p.entries
                .into_iter()
                .map(|e| {
                    let gg = e.gid.clone();
                    Task::perform(ipc::delete_task(e.gid), move |r| Message::Deleted(gg.clone(), r))
                })
                .collect::<Vec<_>>(),
        )
    }

    fn start_task_delete(&mut self, targets: Vec<String>) -> Task<Message> {
        let mut uniq = Vec::new();
        for g in targets {
            if !g.is_empty() && !uniq.contains(&g) {
                uniq.push(g);
            }
        }
        if uniq.is_empty() {
            return Task::none();
        }
        // 앞서 미뤄 둔 삭제가 있으면 즉시 확정한다.
        let earlier = self.commit_pending_task_delete();
        let prev_pane = self.tab().pane.clone();
        let prev_selected = self.tab().selected.clone();
        let prev_multi = std::mem::take(&mut self.multi);

        let mut entries = Vec::with_capacity(uniq.len());
        for gid in &uniq {
            let my_tasks_pos = self.my_tasks.as_mut().and_then(|l| {
                let idx = l.tasks.iter().position(|t| t.gid == *gid)?;
                Some((idx, l.tasks.remove(idx)))
            });
            let mut project_positions = Vec::new();
            for (pgid, list) in &mut self.projects {
                if let Some(idx) = list.tasks.iter().position(|t| t.gid == *gid) {
                    project_positions.push((pgid.clone(), idx, list.tasks.remove(idx)));
                }
            }
            let search_pos = self.search_page_tasks.as_mut().and_then(|l| {
                let idx = l.tasks.iter().position(|t| t.gid == *gid)?;
                Some((idx, l.tasks.remove(idx)))
            });
            let detail = self.details.remove(gid);
            if let Some(pos) = self.details_lru.iter().position(|k| k == gid) {
                self.details_lru.remove(pos);
            }
            entries.push(PendingTaskDeleteEntry { gid: gid.clone(), my_tasks_pos, project_positions, search_pos, detail });
        }
        if prev_pane.as_ref().is_some_and(|p| uniq.contains(p)) {
            self.tab_mut().pane = None;
            self.draft = None;
            self.pane_fullscreen = false;
        }
        if prev_selected.as_ref().is_some_and(|s| uniq.contains(s)) {
            self.tab_mut().selected = None;
        }

        self.task_delete_seq = self.task_delete_seq.wrapping_add(1);
        let id = self.task_delete_seq;
        let count = entries.len();
        self.pending_task_delete = Some(PendingTaskDelete { id, entries, prev_pane, prev_selected, prev_multi });
        let toast_t = self.set_toast(task_deleted_msg(self.lang, count), 0);
        let commit_t = Task::perform(async { tokio::time::sleep(Duration::from_secs(TASK_UNDO_SECS)).await }, move |_| Message::TaskDeleteCommit(id));
        Task::batch([earlier, toast_t, commit_t])
    }

    fn inbox_visible_keys(&self) -> Vec<String> {
        let Some(items) = self.inbox.as_ref() else { return Vec::new() };
        let me = self.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
        inbox::visible_cards(&self.inbox_view, items, me, &self.local)
            .into_iter()
            .map(|c| c.head.work_objects.first().map(|o| o.gid.clone()).unwrap_or_else(|| c.head.gid.clone()))
            .collect()
    }

    pub fn workspace(&self) -> String {
        if let Some(ws) = self.local.workspace_gid.as_ref()
            && self.me.as_ref().is_some_and(|m| m.workspaces.iter().any(|w| &w.gid == ws))
        {
            return ws.clone();
        }
        self.me.as_ref().map(|m| m.workspace.gid.clone()).unwrap_or_default()
    }

    fn apply_theme_pal(&mut self) {
        self.pal = match self.local.theme_override.as_deref() {
            Some("dark") => theme::Palette::DARK,
            Some("light") => theme::Palette::LIGHT,
            _ => if self.system_dark { theme::Palette::DARK } else { theme::Palette::LIGHT },
        };
    }

    /// 현재 탭이 보여 줄 데이터를 불러온다(캐시는 데몬 쪽 TTL 이 담당).
    pub(crate) fn load_page(&self) -> Task<Message> {
        self.load_page_opt(false)
    }

    fn load_page_opt(&self, refresh: bool) -> Task<Message> {
        let ws = self.workspace();
        if ws.is_empty() {
            return Task::none();
        }
        let all_done = self.my_tasks_all_completed;
        let page_task = match &self.tab().page {
            Page::Home => Task::batch([
                Task::perform(ipc::my_tasks_opt(ws.clone(), refresh, all_done), Message::MyTasksLoaded),
                Task::perform(ipc::assigned_by_me_opt(ws.clone(), refresh), Message::AssignedLoaded),
            ]),
            Page::MyTasks => Task::perform(ipc::my_tasks_opt(ws.clone(), refresh, all_done), Message::MyTasksLoaded),
            Page::Inbox => Task::perform(ipc::inbox_opt(ws.clone(), refresh), Message::InboxLoaded),
            Page::Projects => Task::perform(ipc::projects_list(ws.clone(), refresh), Message::ProjectsListLoaded),
            Page::Portfolios => Task::perform(ipc::portfolios(ws.clone()), Message::PortfoliosListLoaded),
            Page::Portfolio { gid, .. } => {
                let g = gid.clone();
                Task::perform(ipc::portfolio_detail(g.clone(), refresh), move |r| Message::PortfolioDetailLoaded(g.clone(), r))
            }
            Page::Team { gid, .. } => {
                let g = gid.clone();
                Task::perform(ipc::team_detail(g.clone(), refresh), move |r| Message::TeamDetailLoaded(g.clone(), r))
            }
            Page::Profile { gid, .. } => {
                let g = gid.clone();
                Task::perform(ipc::user_profile(g.clone(), ws.clone(), refresh), move |r| Message::UserProfileLoaded(g.clone(), r))
            }
            Page::Project { gid, .. } => {
                let g = gid.clone();
                let list_t = Task::perform(ipc::project_opt(g.clone(), refresh), move |r| Message::ProjectLoaded(g.clone(), r));
                if self.tab().mode == ListMode::Overview {
                    let g2 = gid.clone();
                    Task::batch([list_t, Task::perform(ipc::project_overview(g2.clone(), refresh), move |r| Message::ProjectOverviewLoaded(g2.clone(), r))])
                } else {
                    list_t
                }
            }
            Page::Search { query, created_by_me, .. } => {
                let q = query.clone();
                let cbm = *created_by_me;
                Task::perform(ipc::search_tasks(ws.clone(), q.clone(), cbm, refresh), move |r| Message::SearchPageLoaded(q.clone(), cbm, r))
            }
        };
        let pane_task = match &self.tab().pane {
            Some(gid) => self.load_task_opt(gid.clone(), refresh),
            None => Task::none(),
        };
        Task::batch([page_task, pane_task])
    }

    pub(crate) fn load_task(&self, gid: String) -> Task<Message> {
        self.load_task_opt(gid, false)
    }

    fn load_task_opt(&self, gid: String, refresh: bool) -> Task<Message> {
        let g = gid.clone();
        Task::perform(ipc::task_opt(gid, refresh), move |r| Message::TaskLoaded(g.clone(), r))
    }

    pub(crate) fn cached_image(&self, url: &str) -> Option<&image::Handle> {
        if url.is_empty() {
            return None;
        }
        let key = image_cache_key(url);
        self.images.get(&key)
    }

    fn want_image(&mut self, url: Option<&str>) -> Task<Message> {
        let Some(url) = url.filter(|u| !u.is_empty()) else {
            return Task::none();
        };
        let key = image_cache_key(url);
        if self.images.contains_key(&key) {
            Self::touch_lru(&mut self.images_lru, &key);
            return Task::none();
        }
        if self.failed_images.contains(url) || !self.pending_images.insert(key) {
            return Task::none();
        }
        let u = url.to_string();
        Task::perform(ipc::image(u.clone()), move |r| Message::ImageLoaded(u.clone(), r))
    }

    fn want_images<'a>(&mut self, urls: impl IntoIterator<Item = Option<&'a str>>) -> Task<Message> {
        let urls: Vec<String> = urls.into_iter().flatten().map(String::from).collect();
        Task::batch(urls.iter().map(|u| self.want_image(Some(u))).collect::<Vec<_>>())
    }

    fn set_draft_from(&mut self, d: &ipc::TaskDetail) {
        // 같은 작업이 SSE 등으로 다시 로드될 때 작성 중이던 댓글 Content 자체를 유지해 커서 위치가 (0, 0) 으로 초기화되지 않게 한다
        let (keep_comment, keep_mentions, keep_images) = match self.draft.take() {
            Some(old) if old.gid == d.row.gid => (old.comment, old.mentions, old.comment_images),
            _ => (text_editor::Content::new(), Vec::new(), Vec::new()),
        };
        // 서식 있는 설명: 표시 문법으로 바꿔 편집(되돌려도 잃는 것이 없을 때만)
        let (notes_text, notes_rich, notes_locked, notes_mentions) = if d.has_rich_notes() {
            let (md, mentions, ok) = html::to_markup(&d.html_notes, &html::parse(&d.html_notes));
            if ok { (md, true, false, mentions) } else { (d.notes.clone(), false, true, Vec::new()) }
        } else {
            (d.notes.clone(), false, false, Vec::new())
        };
        self.draft = Some(Draft {
            gid: d.row.gid.clone(),
            orig_title: d.row.name.clone(),
            orig_notes: notes_text.clone(),
            notes_locked,
            notes_rich,
            notes_mentions,
            notes_editing: false,
            title: d.row.name.clone(),
            title_editor: text_editor::Content::with_text(&d.row.name),
            title_dirty: false,
            notes: text_editor::Content::with_text(&notes_text),
            notes_dirty: false,
            save_failed: false,
            saving_title: None,
            saving_notes: None,
            comment: keep_comment,
            mentions: keep_mentions,
            comment_images: keep_images,
            comment_preview: None,
        });
    }

    /// 편집 중인 제목·설명을 저장한다(패널 닫기, 다른 태스크 열기, 유휴 타이머).
    /// 끄기·창 닫기 요청. `true` 면 지금 떠난다. `false` 면 저장 안 된 수정(제목·설명)을 방금 보냈으니, 돌려준 작업이 끝나며 오는
    /// `Message::LeaveAfterSave` 까지 기다린다 — 자동 저장은 입력 2초 뒤라, 고치고 바로 끄면 그 수정이 사라졌다.
    /// 기다리는 중에 한 번 더 요청하거나, 직전 저장이 이미 실패해 오류를 본 상태면 저장하지 않고 떠난다(떠날 수 없게 되지 않도록).
    fn leave_requested(&mut self, how: Leave) -> (bool, Task<Message>) {
        let failed_before = self.draft.as_ref().is_some_and(|d| d.save_failed);
        if self.leave_pending.take().is_some() || failed_before {
            return (true, Task::none());
        }
        let save = self.flush_draft();
        if save.units() == 0 {
            return (true, Task::none());
        }
        self.leave_pending = Some(how);
        (false, save.chain(Task::done(Message::LeaveAfterSave(how))))
    }

    /// 떠나기 전 저장이 끝났다. 저장됐으면 `true`(떠난다). 실패해 수정이 그대로 남았으면 `false` — 오류를 보인 채 남는다.
    /// 기다리는 사이에 다른 요청으로 이미 떠났으면(`leave_pending` 이 비었다) 아무것도 하지 않는다.
    fn leave_after_save(&mut self, how: Leave) -> bool {
        if self.leave_pending.take() != Some(how) {
            return false;
        }
        !self.draft.as_ref().is_some_and(|d| d.title_dirty || d.notes_dirty)
    }

    /// 창 닫기가 "트레이로 숨기"인가. 트레이 아이콘이 떠 있고 연결된 화면일 때만 — 트레이가 없으면 다시 열 길이 없고,
    /// 시작 실패·토큰 입력 화면은 뒤에 남겨 둘 것이 없다. 그 밖에는 창 닫기 = 끄기.
    fn hides_on_close(&self) -> bool {
        self.tray_online && self.conn == Conn::Ready
    }

    /// 창을 닫고 트레이에 남는다. 앱은 살아 있어 수신함 알림과 트레이의 빨간 점이 이어진다.
    fn hide_window(&mut self) -> Task<Message> {
        match self.window.take() {
            Some(id) => window::close(id),
            None => Task::none(),
        }
    }

    /// 트레이에 숨어 있던 앱의 창을 다시 연다. 숨어 있는 동안에는 보던 프로젝트·작업을 지켜보지 않았으니
    /// (`watch_key`) 다시 붙었을 때처럼 지금 화면을 새로 읽는다. `then` 은 창이 만들어진 뒤에 돌린다(읽기를 기다리지 않는다).
    fn open_window(&mut self, then: Task<Message>) -> Task<Message> {
        let size = Size::new((self.width * self.zoom).round(), (self.height * self.zoom).round());
        let (id, open) = window::open(Self::window_settings(size));
        self.window = Some(id);
        let resync = if self.conn == Conn::Ready {
            self.on_changed(ipc::Changed { resource: ipc::RESYNC.into(), gid: String::new() })
        } else {
            Task::none()
        };
        Task::batch([open.discard().chain(then), resync])
    }

    fn flush_draft(&mut self) -> Task<Message> {
        let Some(d) = self.draft.as_mut() else {
            return Task::none();
        };
        if !d.title_dirty && !d.notes_dirty {
            return Task::none();
        }
        let mut patch = ipc::TaskPatch::default();
        if d.title_dirty && !d.title.trim().is_empty() && d.title != d.orig_title {
            d.saving_title = Some(d.orig_title.clone());
            patch.name = Some(d.title.clone());
            d.orig_title = d.title.clone();
        }
        if d.notes_dirty && !d.notes_locked {
            let text = d.notes.text().trim_end_matches('\n').to_string();
            if text != d.orig_notes.trim_end_matches('\n') {
                d.saving_notes = Some(d.orig_notes.clone());
                d.orig_notes = text.clone();
                // 서식 있는 설명이었거나 표시 문법을 쓰면 html_notes 로, 아니면 평문
                match fmt::to_notes_html(&text, &d.notes_mentions) {
                    Some(h) => patch.html_notes = Some(h),
                    None if d.notes_rich => patch.html_notes = Some(format!("<body>{}</body>", text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"))),
                    None => patch.notes = Some(text),
                }
            }
        }
        d.title_dirty = false;
        d.notes_dirty = false;
        if patch.name.is_none() && patch.notes.is_none() && patch.html_notes.is_none() {
            return Task::none();
        }
        let gid = d.gid.clone();
        // 목록에 바로 반영
        if let Some(name) = &patch.name {
            self.rename_everywhere(&gid, name);
        }
        let g = gid.clone();
        Task::perform(ipc::patch_task(gid, patch), move |r| Message::Patched(g.clone(), r))
    }

    fn rename_everywhere(&mut self, gid: &str, name: &str) {
        let lists = self.my_tasks.iter_mut().chain(self.projects.values_mut());
        for l in lists {
            for t in l.tasks.iter_mut().filter(|t| t.gid == gid) {
                t.name = name.to_string();
            }
        }
    }

    /// 인라인 작업 이름 편집을 저장하고 종료한다. Enter(open_next=true) 일 때만 아래에 새 작업 줄을 연다.
    fn commit_rename(&mut self, open_next: bool) -> Task<Message> {
        let Some((gid, value)) = self.renaming.take() else { return Task::none() };
        let section = self.find_row(&gid).and_then(|t| t.section_gid.clone()).unwrap_or_else(|| list::NO_SECTION.into());
        let changed = self.find_row(&gid).is_some_and(|t| t.name != value) && !value.trim().is_empty();
        // 보드 카드 연필 편집·바깥 클릭은 저장만(Enter 일 때만 웹처럼 아래 새 줄)
        let focus = if !open_next || self.tab().mode == ListMode::Board {
            Task::none()
        } else {
            self.adding = Some((section, String::new()));
            self.adding_top = false;
            self.adding_after = Some(gid.clone());
            iced::widget::operation::focus(list::ADD_INPUT_ID)
        };
        if !changed {
            return focus;
        }
        self.rename_everywhere(&gid, &value);
        let g = gid.clone();
        Task::batch([
            focus,
            Task::perform(ipc::patch_task(gid, ipc::TaskPatch { name: Some(value), ..Default::default() }), move |r| Message::Patched(g.clone(), r)),
        ])
    }

    /// 인라인 섹션 이름 편집을 저장하고 종료한다. 변경이 없으면 API 를 호출하지 않는다.
    fn commit_section_rename(&mut self) -> Task<Message> {
        let Some((gid, name)) = self.renaming_section.take() else { return Task::none() };
        let name = name.trim().to_string();
        if name.is_empty() {
            return Task::none();
        }
        let key = self.list_key();
        let list = if key == "my" { self.my_tasks.as_mut() } else { self.projects.get_mut(&key) };
        let mut changed = false;
        if let Some(s) = list.and_then(|l| l.sections.iter_mut().find(|s| s.gid == gid))
            && s.name != name
        {
            s.name = name.clone();
            changed = true;
        }
        if !changed {
            return Task::none();
        }
        Task::perform(ipc::rename_section(gid, name), Message::SectionDone)
    }

    fn cache_rich(&mut self, d: &ipc::TaskDetail) {
        if d.has_rich_notes() {
            self.insert_rich(format!("notes:{}", d.row.gid), html::parse(&d.html_notes));
        }
        for s in &d.stories {
            if s.kind == "comment" && story_is_rich(&s.html_text) {
                let key = format!("story:{}", s.gid);
                if !self.rich.contains_key(&key) {
                    self.insert_rich(key, html::parse(&s.html_text));
                } else {
                    Self::touch_lru(&mut self.rich_lru, &key);
                }
            }
        }
    }

    /// 받은 작업 상세를 넣는다. 되돌리기를 기다리는 삭제 댓글은 다시 받아도 숨긴다. LRU 로 오래된 항목부터 축출한다.
    fn store_detail(&mut self, gid: String, mut d: ipc::TaskDetail) {
        const MAX_UI_DETAILS: usize = 128;
        if let Some(p) = self.pending_delete.as_ref().filter(|p| p.task == gid) {
            d.stories.retain(|s| s.gid != p.story.gid);
        }
        Self::touch_lru(&mut self.details_lru, &gid);
        self.details.insert(gid, d);
        let protected: HashSet<String> = self.tabs.iter().filter_map(|t| t.pane.clone()).collect();
        while self.details.len() > MAX_UI_DETAILS {
            let Some(pos) = self.details_lru.iter().position(|k| !protected.contains(k)) else {
                break;
            };
            if let Some(evict) = self.details_lru.remove(pos) {
                self.details.remove(&evict);
            }
        }
    }

    fn story_mut(&mut self, task: &str, story: &str) -> Option<&mut ipc::Story> {
        self.details.get_mut(task)?.stories.iter_mut().find(|s| s.gid == story)
    }

    pub fn find_row(&self, gid: &str) -> Option<&ipc::TaskRow> {
        self.my_tasks.iter().chain(self.projects.values()).flat_map(|l| l.tasks.iter()).find(|t| t.gid == gid)
    }

    pub fn find_row_mut(&mut self, gid: &str) -> Option<&mut ipc::TaskRow> {
        self.my_tasks.iter_mut().chain(self.projects.values_mut()).flat_map(|l| l.tasks.iter_mut()).find(|t| t.gid == gid)
    }

    /// 트레이 제목·아이콘 점을 안 읽은 수에 맞춘다
    fn sync_tray(&self) -> Task<Message> {
        let Some(h) = self.tray.clone() else { return Task::none() };
        let n = shell::unread_cards(self).unwrap_or(0);
        Task::perform(
            async move {
                h.0.update(move |t| t.unread = n).await;
            },
            |_| Message::Noop,
        )
    }

    fn save_local(&self) {
        if !cfg!(test) && shots::dir().is_none() {
            localstore::save(&self.local);
        }
    }

    /// 지금 목록에서 숫자를 모르는 미완료 작업(최대 60개)의 수를 받는다
    fn fetch_counts(&self, list: &ipc::TaskList) -> Task<Message> {
        if cfg!(test) {
            return Task::none();
        }
        let gids: Vec<String> = list.tasks.iter().filter(|t| !t.completed && !self.counts.contains_key(&t.gid)).take(60).map(|t| t.gid.clone()).collect();
        if gids.is_empty() {
            return Task::none();
        }
        Task::perform(ipc::counts(gids), Message::CountsLoaded)
    }

    pub fn workspace_pub(&self) -> String {
        self.workspace()
    }

    /// 지금 탭 목록의 보기 설정 키(내 작업은 "my", 프로젝트는 gid, 검색은 "search")
    pub fn list_key(&self) -> String {
        match &self.tab().page {
            Page::Project { gid, .. } => gid.clone(),
            Page::Search { .. } => "search".into(),
            _ => "my".into(),
        }
    }

    pub fn view_opts(&self) -> viewopts::ViewOpts {
        let key = self.list_key();
        self.views.get(&key).cloned().unwrap_or_else(|| {
            // 웹 기본값: 내 작업은 "Incomplete tasks"(Filters: 1), 프로젝트·검색은 필터 없음
            let mut o = viewopts::ViewOpts::default();
            if key != "my" {
                o.completion = viewopts::Completion::All;
            }
            o
        })
    }

    /// 현재 목록에서 화면에 보이는 순서(접힌 섹션 제외)
    pub(crate) fn visible_order(&self) -> Vec<String> {
        let list = match &self.tab().page {
            Page::MyTasks | Page::Home => self.my_tasks.as_ref(),
            Page::Project { gid, .. } => self.projects.get(gid),
            Page::Search { .. } => self.search_page_tasks.as_ref(),
            Page::Profile { gid, .. } => self.user_profile_lists.get(gid),
            Page::Inbox | Page::Projects | Page::Portfolios | Page::Portfolio { .. } | Page::Team { .. } => None,
        };
        let Some(list) = list else { return Vec::new() };
        list::grouped(self, list)
            .into_iter()
            .filter(|(s, _)| !self.collapsed.contains(&s.gid))
            .flat_map(|(_, rows)| rows.into_iter().map(|t| t.gid.clone()))
            .collect()
    }

    pub fn visible_order_pub(&self) -> Vec<String> {
        self.visible_order()
    }

    /// 단축키 대상: 열린 패널의 작업, 없으면 선택된 행
    fn target_task(&self) -> Option<String> {
        self.tab().pane.clone().or_else(|| self.tab().selected.clone())
    }

    pub fn current_list(&self) -> Option<&ipc::TaskList> {
        match &self.tab().page {
            Page::MyTasks | Page::Home => self.my_tasks.as_ref(),
            Page::Project { gid, .. } => self.projects.get(gid),
            Page::Search { .. } => self.search_page_tasks.as_ref(),
            Page::Profile { gid, .. } => self.user_profile_lists.get(gid),
            Page::Inbox | Page::Projects | Page::Portfolios | Page::Portfolio { .. } | Page::Team { .. } => None,
        }
    }

    /// 목록에서 바로 옮기고(낙관적) 서버에 반영
    fn move_task(&mut self, gid: String, section: String, before: Option<String>, after: Option<String>) -> Task<Message> {
        let page = self.tab().page.clone();
        let list = match &page {
            Page::Project { gid: p, .. } => self.projects.get_mut(p),
            _ => self.my_tasks.as_mut(),
        };
        if let Some(l) = list
            && let Some(i) = l.tasks.iter().position(|t| t.gid == gid)
        {
            let mut row = l.tasks.remove(i);
            row.section_gid = Some(section.clone()).filter(|s| s != list::NO_SECTION);
            let at = if let Some(b) = &before {
                l.tasks.iter().position(|t| &t.gid == b).unwrap_or(l.tasks.len())
            } else if let Some(a) = &after {
                l.tasks.iter().position(|t| &t.gid == a).map(|p| p + 1).unwrap_or(l.tasks.len())
            } else {
                l.tasks.len()
            };
            l.tasks.insert(at, row);
        }
        if section == list::NO_SECTION {
            return Task::none();
        }
        Task::perform(ipc::move_task(gid, section, before, after), Message::Moved)
    }

    /// 편집기(댓글·설명·댓글 수정)에서 커서 앞 "@검색어" 가 바뀌면 사람을 찾는다(없어지면 목록을 닫는다)
    fn refresh_mention_for(&mut self, target: MentionTarget) -> Task<Message> {
        let q = match target {
            MentionTarget::Comment => self.draft.as_ref().and_then(|d| mention_query(&d.comment)),
            MentionTarget::Notes => self.draft.as_ref().filter(|d| !d.notes_locked).and_then(|d| mention_query(&d.notes)),
            MentionTarget::StoryEdit => self.story_edit.as_ref().and_then(|e| mention_query(&e.content)),
            MentionTarget::StoryReply => self.story_reply.as_ref().and_then(|r| mention_query(&r.content)),
        };
        match q {
            None => {
                if self.mention.as_ref().is_some_and(|m| m.target == target) {
                    self.mention = None;
                }
                Task::none()
            }
            Some(q) if self.mention.as_ref().is_some_and(|m| m.target == target && m.query == q) => Task::none(),
            Some(q) => {
                let m = self.mention.get_or_insert_with(Mention::default);
                if m.target != target {
                    m.target = target;
                    m.results = None;
                }
                m.seq += 1;
                m.query = q.clone();
                m.pick_pending = false;
                let seq = m.seq;
                self.typeahead_task(ipc::TypeCh::Mention, true, "user", q, move |r| Message::MentionResults(seq, r))
            }
        }
    }

    /// 입력 중 조회. `typing`(글자를 치는 중)이고 검색어가 있으면 잠깐 멈춘 뒤 마지막 입력만 조회하고(`ipc::TYPE_PAUSE`),
    /// 그 밖(열기·종류 바꾸기·다 지움)에는 바로 조회한다. 어느 쪽이든 같은 입력란에서 기다리던 이전 조회는 나가지 않는다.
    fn typeahead_task(
        &self,
        ch: ipc::TypeCh,
        typing: bool,
        kind: &'static str,
        q: String,
        f: impl Fn(Result<ipc::Typeahead, String>) -> Message + Send + 'static,
    ) -> Task<Message> {
        Task::perform(ipc::typeahead_typed(self.type_pause.next(ch), typing, self.workspace(), kind, q), f)
    }

    fn fetch_pane_picker(&mut self, typing: bool) -> Task<Message> {
        let Some(p) = self.pane_picker.as_mut() else { return Task::none() };
        p.seq += 1;
        let (seq, q, kind) = (p.seq, p.query.clone(), p.kind.typeahead());
        self.typeahead_task(ipc::TypeCh::PanePicker, typing, kind, q, move |r| Message::PanePickerResults(seq, r))
    }

    fn fetch_assignees(&mut self, typing: bool) -> Task<Message> {
        let Some(p) = self.assignee_picker.as_mut() else { return Task::none() };
        p.seq += 1;
        let (seq, q) = (p.seq, p.query.clone());
        self.typeahead_task(ipc::TypeCh::Assignee, typing, "user", q, move |r| Message::AssigneeResults(seq, r))
    }

    fn set_assignee_everywhere(&mut self, gid: &str, user: Option<ipc::UserRef>) {
        for l in self.my_tasks.iter_mut().chain(self.projects.values_mut()) {
            for t in l.tasks.iter_mut().filter(|t| t.gid == gid) {
                t.assignee = user.clone();
            }
        }
        for d in self.details.values_mut() {
            if d.row.gid == gid {
                d.row.assignee = user.clone();
            }
        }
    }

    fn fetch_search(&mut self, typing: bool) -> Task<Message> {
        self.search_seq += 1;
        let seq = self.search_seq;
        if self.workspace().is_empty() {
            return Task::none();
        }
        self.typeahead_task(ipc::TypeCh::Search, typing, self.search_kind.api(), self.search.clone(), move |r| Message::SearchResults(seq, r))
    }

    fn set_due_everywhere(&mut self, gid: &str, due: Option<String>) {
        for l in self.my_tasks.iter_mut().chain(self.projects.values_mut()) {
            for t in l.tasks.iter_mut().filter(|t| t.gid == gid) {
                t.due_on = due.clone();
                t.due_at = None;
            }
        }
        for d in self.details.values_mut() {
            if d.row.gid == gid {
                d.row.due_on = due.clone();
                d.row.due_at = None;
            }
            for s in d.subtasks.iter_mut().filter(|s| s.gid == gid) {
                s.due_on = due.clone();
                s.due_at = None;
            }
        }
    }

    fn set_due_at_everywhere(&mut self, gid: &str, due_at: Option<String>) {
        let due_on = due_at.as_deref().and_then(dates::parse).map(|d| d.format("%Y-%m-%d").to_string());
        for l in self.my_tasks.iter_mut().chain(self.projects.values_mut()) {
            for t in l.tasks.iter_mut().filter(|t| t.gid == gid) {
                t.due_at = due_at.clone();
                if due_on.is_some() {
                    t.due_on = due_on.clone();
                }
            }
        }
        for d in self.details.values_mut() {
            if d.row.gid == gid {
                d.row.due_at = due_at.clone();
                if due_on.is_some() {
                    d.row.due_on = due_on.clone();
                }
            }
            for s in d.subtasks.iter_mut().filter(|s| s.gid == gid) {
                s.due_at = due_at.clone();
                if due_on.is_some() {
                    s.due_on = due_on.clone();
                }
            }
        }
    }

    fn set_start_everywhere(&mut self, gid: &str, start: Option<String>) {
        for l in self.my_tasks.iter_mut().chain(self.projects.values_mut()) {
            for t in l.tasks.iter_mut().filter(|t| t.gid == gid) {
                t.start_on = start.clone();
            }
        }
        for d in self.details.values_mut() {
            if d.row.gid == gid {
                d.row.start_on = start.clone();
            }
            for s in d.subtasks.iter_mut().filter(|s| s.gid == gid) {
                s.start_on = start.clone();
            }
        }
    }

    fn apply_format(content: &mut text_editor::Content, f: Fmt, lang: i18n::Lang) {
        use iced::widget::text_editor::{Action, Edit, Motion};
        let sel = content.selection().unwrap_or_default();
        let paste = |c: &mut text_editor::Content, s: String| c.perform(Action::Edit(Edit::Paste(std::sync::Arc::new(s))));
        match f {
            Fmt::Normal | Fmt::H1 | Fmt::H2 | Fmt::H3 | Fmt::Bullet | Fmt::Numbered | Fmt::Quote | Fmt::CodeBlock => {
                let line_no = content.cursor().position.line;
                let text = content.text();
                let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
                if lines.is_empty() {
                    lines.push(String::new());
                }
                let i = line_no.min(lines.len() - 1);
                let cur = lines[i].clone();
                let body = strip_block_prefix(&cur).to_string();
                let same = f != Fmt::Normal && f != Fmt::CodeBlock && cur.starts_with(f.prefix()) && (f != Fmt::Numbered || cur != body);
                let mut extra = 0;
                if f == Fmt::CodeBlock {
                    lines.splice(i..=i, ["```".to_string(), body, "```".to_string()]);
                    extra = 1;
                } else {
                    lines[i] = if same || f == Fmt::Normal { body } else { format!("{}{body}", f.prefix()) };
                }
                *content = text_editor::Content::with_text(&lines.join("\n"));
                content.perform(Action::Move(Motion::DocumentStart));
                for _ in 0..i + extra {
                    content.perform(Action::Move(Motion::Down));
                }
                content.perform(Action::Move(Motion::End));
            }
            Fmt::Link => {
                let label = if sel.is_empty() {
                    if lang == i18n::Lang::Ko { "링크" } else { "link" }
                } else {
                    &sel
                };
                paste(content, format!("[{label}](https://)"));
            }
            _ => {
                let m = match f {
                    Fmt::Bold => "**",
                    Fmt::Italic => "*",
                    Fmt::Strike => "~~",
                    Fmt::Underline => "__",
                    Fmt::Highlight => "==",
                    _ => "`",
                };
                paste(content, format!("{m}{sel}{m}"));
                if sel.is_empty() {
                    for _ in 0..m.chars().count() {
                        content.perform(Action::Move(Motion::Left));
                    }
                }
            }
        }
    }

    fn set_completed_everywhere(&mut self, gid: &str, done: bool) {
        let lists = self.my_tasks.iter_mut().chain(self.projects.values_mut()).chain(self.search_page_tasks.iter_mut()).chain(self.user_profile_lists.values_mut());
        for l in lists {
            for t in l.tasks.iter_mut().filter(|t| t.gid == gid) {
                t.completed = done;
            }
        }
        for d in self.details.values_mut() {
            if d.row.gid == gid {
                d.row.completed = done;
            }
            for s in d.subtasks.iter_mut().filter(|s| s.gid == gid) {
                s.completed = done;
            }
        }
    }

    /// 창을 앞으로 가져온다(최소화돼 있으면 되살림 + Hyprland 포커스). 트레이에 숨어 창이 없으면 새로 연다 —
    /// 트레이 메뉴·알림 누르기·앱 다시 실행이 모두 이 길로 온다.
    fn focus_window(&mut self) -> Task<Message> {
        let hypr_focus = if cfg!(test) || shots::dir().is_some() {
            Task::none()
        } else {
            Task::perform(instance::focus_hyprland_window(), |_| Message::Noop)
        };
        match self.window {
            Some(id) => Task::batch([window::minimize(id, false), window::gain_focus(id), hypr_focus]),
            // 새로 연 창은 만들어진 뒤에야 찾을 수 있다
            None => self.open_window(hypr_focus),
        }
    }

    /// 새 수신함 알림을 데스크톱 알림으로 발송(D-Bus 우선, 실패·미연결 시 notify-send 폴백).
    fn notify_desktop(&self, fresh: &[&ipc::Notification]) {
        if fresh.is_empty() || cfg!(test) || shots::dir().is_some() || std::env::var("ASANA_UI_NOTIFY").is_ok_and(|v| v == "0") {
            return;
        }
        for req in notify::build_requests(fresh, self.lang) {
            if let Some(h) = &self.notifier {
                if let Err(unsent) = h.send(req) {
                    notify::fallback_notify_send(&unsent.title, &unsent.body);
                }
            } else {
                notify::fallback_notify_send(&req.title, &req.body);
            }
        }
    }

    /// 워크스페이스 전환 시 탭·캐시·오류 상태를 초기화하고 선택한 워크스페이스를 저장한다.
    fn reset_workspace_state(&mut self, ws_gid: &str) {
        self.clear_transient_ui();
        self.dialog = None;
        self.dup = None;
        self.local.workspace_gid = Some(ws_gid.to_string());
        self.save_local();
        self.tabs = vec![Tab::new(Page::MyTasks)];
        self.active = 0;
        self.closed_tabs.clear();
        self.session_completed.clear();
        self.expanded.clear();
        self.draft = None;
        self.highlighted_comment = None;
        self.last_created = None;
        self.error = None;
        self.sidebar = ipc::Sidebar::default();
        self.my_tasks = None;
        self.my_tasks_error = None;
        self.projects.clear();
        self.project_errors.clear();
        self.project_overviews.clear();
        self.project_overview_errors.clear();
        self.inbox = None;
        self.inbox_error = None;
        self.inbox_expanded.clear();
        self.inbox_bundle_expanded.clear();
        self.inbox_next_offset = None;
        self.inbox_loading_more = false;
        self.inbox_more_error = None;
        self.inbox_refreshing_for_more = false;
        self.inbox_more_recovered = false;
        self.details.clear();
        self.details_lru.clear();
        self.task_errors.clear();
        self.rich.clear();
        self.rich_lru.clear();
        self.counts.clear();
        self.assigned = None;
        self.failed_images.clear();
        self.projects_list = None;
        self.projects_list_error = None;
        self.projects_filter.clear();
        self.portfolios_list = None;
        self.portfolios_list_error = None;
        self.portfolio_details.clear();
        self.portfolio_detail_errors.clear();
        self.team_details.clear();
        self.team_detail_errors.clear();
        self.user_profiles.clear();
        self.user_profile_lists.clear();
        self.user_profile_errors.clear();
        self.search_results = None;
        self.search_page_tasks = None;
        self.search_page_error = None;
    }

    /// 파싱된 Asana 딥링크를 현재 탭에 적용한다.
    /// `cold_boot == true`이면 워크스페이스 전환 후 사이드바/수신함 로딩은 `Booted`에서 한 번만 수행한다.
    pub(crate) fn apply_deeplink(&mut self, route: deeplink::Route, cold_boot: bool) -> Task<Message> {
        let mut tasks = Vec::new();
        let flush = self.flush_draft();
        tasks.push(flush);

        // URL에 명시된 워크스페이스가 현재와 다르고 내 계정에 속하면 먼저 전환한다.
        let mut switched_ws = false;
        if let Some(ws) = route.workspace.as_deref()
            && ws != self.workspace()
            && self.me.as_ref().is_some_and(|me| me.workspaces.iter().any(|w| w.gid == ws))
        {
            self.reset_workspace_state(ws);
            switched_ws = true;
            if !cold_boot {
                let ws_s = ws.to_string();
                tasks.push(Task::perform(ipc::sidebar(ws_s.clone()), Message::SidebarLoaded));
                tasks.push(Task::perform(ipc::inbox(ws_s), Message::InboxLoaded));
            }
        }

        self.clear_transient_ui();
        self.settings_open = false;
        self.shortcuts_open = false;
        self.dialog = None;
        self.dup = None;

        let target_page = match route.dest {
            deeplink::RouteDest::Home => Some(Page::Home),
            deeplink::RouteDest::MyTasks => Some(Page::MyTasks),
            deeplink::RouteDest::Inbox => Some(Page::Inbox),
            deeplink::RouteDest::Projects => Some(Page::Projects),
            deeplink::RouteDest::Portfolios => Some(Page::Portfolios),
            deeplink::RouteDest::Project(gid) => {
                if self.my_tasks.as_ref().is_some_and(|m| m.gid == gid) {
                    Some(Page::MyTasks)
                } else if route.mode == Some(ListMode::Overview) && self.sidebar.teams.iter().any(|t| t.gid == gid) {
                    let name = self.sidebar.teams.iter().find(|t| t.gid == gid).map(|t| t.name.clone()).unwrap_or_default();
                    Some(Page::Team { gid, name })
                } else {
                    let name = self
                        .sidebar
                        .projects
                        .iter()
                        .chain(self.sidebar.favorites.iter())
                        .find(|p| p.gid == gid)
                        .map(|p| p.name.clone())
                        .or_else(|| self.projects.get(&gid).map(|l| l.name.clone()))
                        .unwrap_or_default();
                    Some(Page::Project { gid, name })
                }
            }
            deeplink::RouteDest::Portfolio(gid) => {
                let name = self
                    .sidebar
                    .portfolios
                    .iter()
                    .find(|p| p.gid == gid)
                    .map(|p| p.name.clone())
                    .or_else(|| self.portfolio_details.get(&gid).map(|d| d.name.clone()))
                    .unwrap_or_default();
                Some(Page::Portfolio { gid, name })
            }
            deeplink::RouteDest::Team(gid) => {
                let name = self
                    .sidebar
                    .teams
                    .iter()
                    .find(|t| t.gid == gid)
                    .map(|t| t.name.clone())
                    .or_else(|| self.team_details.get(&gid).map(|d| d.name.clone()))
                    .unwrap_or_default();
                Some(Page::Team { gid, name })
            }
            deeplink::RouteDest::Profile(gid) => {
                let name = self
                    .user_profiles
                    .get(&gid)
                    .map(|p| p.name.clone())
                    .or_else(|| self.me.as_ref().filter(|m| m.gid == gid).map(|m| m.name.clone()))
                    .unwrap_or_default();
                Some(Page::Profile { gid, name })
            }
            deeplink::RouteDest::Search(query) => {
                self.search_page_tasks = None;
                self.search_page_error = None;
                Some(Page::Search { title: query.clone(), query, created_by_me: false })
            }
            deeplink::RouteDest::TaskOnly => None,
        };

        let mut page_changed = false;
        if let Some(page) = target_page {
            let tab = self.tab_mut();
            if tab.page != page {
                let prev = std::mem::replace(&mut tab.page, page);
                if !cold_boot && !switched_ws {
                    tab.back.push(prev);
                    tab.fwd.clear();
                }
                page_changed = true;
            }
            if let Some(mode) = route.mode {
                tab.mode = mode;
            }
            if route.task_gid.is_none() {
                tab.pane = None;
                self.draft = None;
                self.highlighted_comment = None;
            }
        }

        if let Some(task_gid) = route.task_gid {
            self.highlighted_comment = route.comment_gid;
            let same_pane = self.tab().pane.as_deref() == Some(task_gid.as_str());
            self.tab_mut().pane = Some(task_gid.clone());
            self.tab_mut().selected = Some(task_gid.clone());
            self.task_errors.remove(&task_gid);
            if let Some(d) = self.details.get(&task_gid).cloned() {
                Self::touch_lru(&mut self.details_lru, &task_gid);
                if !same_pane {
                    self.set_draft_from(&d);
                }
                if self.highlighted_comment.is_some() {
                    tasks.push(iced::widget::operation::snap_to(pane::PANE_SCROLL_ID, iced::widget::scrollable::RelativeOffset::END));
                }
            } else {
                self.draft = None;
            }
            if cold_boot || switched_ws || page_changed {
                // `load_page`가 페이지와 함께 현재 `tab.pane`도 로드한다.
                tasks.push(self.load_page());
            } else {
                tasks.push(self.load_task(task_gid));
            }
        } else if cold_boot || switched_ws || page_changed || route.mode.is_some() {
            tasks.push(self.load_page());
        }

        Task::batch(tasks)
    }

    pub(crate) fn navigate(&mut self, page: Page) -> Task<Message> {
        let flush = self.flush_draft();
        self.clear_transient_ui();
        if matches!(page, Page::Search { .. }) {
            self.search_page_tasks = None;
            self.search_page_error = None;
        }
        let tab = self.tab_mut();
        if tab.page != page {
            let prev = std::mem::replace(&mut tab.page, page);
            tab.back.push(prev);
            tab.fwd.clear();
        }
        tab.pane = None;
        self.draft = None;
        self.highlighted_comment = None;
        let reset_x = if self.list_scroll_x != 0.0 {
            self.list_scroll_x = 0.0;
            Task::batch([
                iced::widget::operation::scroll_to(
                    list::LIST_HEAD_SCROLL_ID,
                    iced::widget::scrollable::AbsoluteOffset { x: Some(0.0), y: None },
                ),
                iced::widget::operation::scroll_to(
                    list::LIST_BODY_SCROLL_ID,
                    iced::widget::scrollable::AbsoluteOffset { x: Some(0.0), y: None },
                ),
            ])
        } else {
            Task::none()
        };
        Task::batch([flush, reset_x, self.load_page()])
    }

    pub(crate) fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Booted(Ok(me)) => {
                self.conn = Conn::Ready;
                self.token_busy = false;
                self.token_error = None;
                let photo = me.photo.clone();
                self.me = Some(me);
                let initial_task = if let Some(route) = self.pending_deeplink.take() {
                    self.apply_deeplink(route, true)
                } else {
                    self.load_page()
                };
                let ws = self.workspace();
                let shots = if shots::dir().is_some() {
                    Task::perform(tokio::time::sleep(Duration::from_secs(4)), |_| Message::ShotRun(0))
                } else {
                    Task::none()
                };
                Task::batch([
                    Task::perform(ipc::sidebar(ws.clone()), Message::SidebarLoaded),
                    Task::perform(ipc::inbox(ws), Message::InboxLoaded),
                    initial_task,
                    self.want_image(photo.as_deref()),
                    shots,
                ])
            }
            Message::Booted(Err(e)) => {
                if ipc::is_no_token_error(&e) {
                    self.conn = Conn::NoToken;
                    let lower = e.to_ascii_lowercase();
                    if lower.contains("no asana token") || lower.contains("token not found") {
                        self.token_error = None;
                    } else {
                        self.token_error = Some(e);
                    }
                } else {
                    self.conn = Conn::Failed(e);
                }
                Task::none()
            }
            Message::Retry => {
                self.conn = Conn::Connecting;
                Task::perform(ipc::ensure_daemon(), Message::Booted)
            }
            Message::TokenInput(s) => {
                self.token_input = s;
                self.token_error = None;
                Task::none()
            }
            Message::TokenSubmit => {
                if self.token_busy {
                    return Task::none();
                }
                let tok = self.token_input.trim().to_string();
                if tok.is_empty() {
                    self.token_error = Some(if self.lang == i18n::Lang::Ko {
                        "개인 액세스 토큰을 입력해 주세요.".into()
                    } else {
                        "Please enter your personal access token.".into()
                    });
                    return Task::none();
                }
                self.token_busy = true;
                self.token_error = None;
                Task::perform(ipc::save_token(tok), Message::TokenSaved)
            }
            Message::TokenSaved(Ok(user)) => {
                self.token_busy = false;
                self.token_input.clear();
                self.token_error = None;
                self.error = None;
                let msg = if self.lang == i18n::Lang::Ko {
                    if user.name.is_empty() {
                        "로그인 완료".into()
                    } else {
                        format!("로그인 완료 ({})", user.name)
                    }
                } else if user.name.is_empty() {
                    "Signed in".into()
                } else {
                    format!("Signed in as {}", user.name)
                };
                let toast_t = self.set_toast(msg, 4);
                let retry_t = self.update(Message::Retry);
                Task::batch([toast_t, retry_t])
            }
            Message::TokenSaved(Err(e)) => {
                self.token_busy = false;
                self.token_error = Some(e);
                Task::none()
            }
            Message::SidebarLoaded(r) => {
                match r {
                    Ok(s) => {
                        self.sidebar = s;
                        self.error = None;
                        // 딥링크로 이름 없이 열린 프로젝트·포트폴리오·팀 탭의 제목을 채우고,
                        // 구형 `/0/<team_gid>/overview`가 프로젝트로 파싱된 경우 팀 페이지로 자동 보정한다.
                        let mut redirect_team = None;
                        for (idx, tab) in self.tabs.iter_mut().enumerate() {
                            match &mut tab.page {
                                Page::Project { gid, name } => {
                                    if name.is_empty()
                                        && let Some(p) = self.sidebar.projects.iter().chain(self.sidebar.favorites.iter()).find(|p| p.gid == *gid)
                                    {
                                        *name = p.name.clone();
                                    }
                                    if idx == self.active
                                        && tab.mode == ListMode::Overview
                                        && !self.projects.contains_key(gid)
                                        && !self.sidebar.projects.iter().any(|p| p.gid == *gid)
                                        && let Some(t) = self.sidebar.teams.iter().find(|t| t.gid == *gid)
                                    {
                                        redirect_team = Some((t.gid.clone(), t.name.clone()));
                                    }
                                }
                                Page::Portfolio { gid, name } if name.is_empty() => {
                                    if let Some(p) = self.sidebar.portfolios.iter().find(|p| p.gid == *gid) {
                                        *name = p.name.clone();
                                    }
                                }
                                Page::Team { gid, name } if name.is_empty() => {
                                    if let Some(t) = self.sidebar.teams.iter().find(|t| t.gid == *gid) {
                                        *name = t.name.clone();
                                    }
                                }
                                _ => {}
                            }
                        }
                        if let Some((gid, name)) = redirect_team {
                            self.tab_mut().page = Page::Team { gid, name };
                            return self.load_page();
                        }
                    }
                    Err(e) => self.error = Some(e),
                }
                Task::none()
            }
            Message::MyTasksLoaded(r) => match r {
                Ok(l) => {
                    let photos: Vec<Option<String>> =
                        l.tasks.iter().map(|t| t.assignee.as_ref().and_then(|a| a.photo.clone())).collect();
                    let counts = self.fetch_counts(&l);
                    self.my_tasks = Some(l);
                    self.my_tasks_error = None;
                    self.error = None;
                    let images = Task::batch([self.want_images(photos.iter().map(|p| p.as_deref())), counts]);
                    if std::mem::take(&mut self.pending_create) && self.tab().page == Page::MyTasks {
                        return Task::batch([images, self.update(Message::Create)]);
                    }
                    images
                }
                Err(e) => {
                    self.my_tasks_error = Some(e.clone());
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::ProjectLoaded(gid, r) => match r {
                Ok(l) => {
                    let photos: Vec<Option<String>> =
                        l.tasks.iter().map(|t| t.assignee.as_ref().and_then(|a| a.photo.clone())).collect();
                    let counts = self.fetch_counts(&l);
                    if self.local.update_starred_meta(&gid, Some(&l.name), l.color.as_deref(), l.icon.as_deref()) {
                        self.save_local();
                    }
                    if !l.name.is_empty() {
                        for tab in &mut self.tabs {
                            if let Page::Project { gid: pg, name } = &mut tab.page
                                && *pg == gid
                            {
                                *name = l.name.clone();
                            }
                        }
                    }
                    self.projects.insert(gid.clone(), l);
                    self.project_errors.remove(&gid);
                    self.error = None;
                    Task::batch([self.want_images(photos.iter().map(|p| p.as_deref())), counts])
                }
                Err(e) => {
                    self.project_errors.insert(gid, e.clone());
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::InboxLoaded(r) => match r {
                Ok(page) => {
                    let n = page.notifications;
                    let mut photos: Vec<Option<String>> =
                        n.iter().map(|x| x.created_by.as_ref().and_then(|u| u.photo.clone())).collect();
                    photos.extend(n.iter().map(|x| x.thread_parent.as_ref().and_then(|tp| tp.created_by.as_ref()).and_then(|u| u.photo.clone())));
                    // 수신함 댓글 서식·멘션 알약 파싱 캐시
                    for x in &n {
                        let inner = x.story_html_text.trim().trim_start_matches("<body>").trim_end_matches("</body>");
                        if x.story_resource_subtype == "comment_added" && inner.contains('<') {
                            let key = format!("inbox:{}", x.gid);
                            if !self.rich.contains_key(&key) {
                                self.insert_rich(key, html::parse(&x.story_html_text));
                            }
                        }
                    }
                    // 새로 온 안 읽은 알림은 데스크톱 알림(맥 앱의 알림처럼). 처음 받은 목록은 기준으로만 쓴다.
                    if let Some(old) = self.inbox.as_ref() {
                        let fresh: Vec<&ipc::Notification> = n.iter().filter(|x| !x.is_read && !old.iter().any(|o| o.gid == x.gid)).collect();
                        self.notify_desktop(&fresh);
                    }
                    self.inbox = Some(n);
                    self.inbox_next_offset = page.next_offset;
                    self.inbox_more_error = None;
                    self.inbox_error = None;
                    self.error = None;
                    let recovering = std::mem::take(&mut self.inbox_refreshing_for_more);
                    let mut tasks = vec![self.want_images(photos.iter().map(|p| p.as_deref())), self.sync_tray()];
                    // 만료 커서 자동 복구로 첫 페이지를 다시 받았다면, 수신함에 머무른 경우 새 커서로 다음 페이지를 바로 이어서 불러온다.
                    if recovering
                        && self.tab().page == Page::Inbox
                        && let Some(offset) = self.inbox_next_offset.clone()
                    {
                        self.inbox_loading_more = true;
                        self.inbox_more_recovered = true;
                        let ws = self.workspace();
                        tasks.push(Task::perform(ipc::inbox_page(ws, offset), Message::InboxMoreLoaded));
                    } else {
                        self.inbox_loading_more = false;
                        self.inbox_more_recovered = false;
                    }
                    Task::batch(tasks)
                }
                Err(e) => {
                    self.inbox_refreshing_for_more = false;
                    self.inbox_more_recovered = false;
                    self.inbox_loading_more = false;
                    self.inbox_error = Some(e.clone());
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::ListBodyScrolled(vp) => {
                let x = vp.absolute_offset().x;
                if (x - self.list_scroll_x).abs() > 0.5 {
                    self.list_scroll_x = x;
                    return iced::widget::operation::scroll_to(
                        list::LIST_HEAD_SCROLL_ID,
                        iced::widget::scrollable::AbsoluteOffset { x: Some(x), y: None },
                    );
                }
                Task::none()
            }
            Message::ListHeadScrolled(vp) => {
                let x = vp.absolute_offset().x;
                if (x - self.list_scroll_x).abs() > 0.5 {
                    self.list_scroll_x = x;
                    return iced::widget::operation::scroll_to(
                        list::LIST_BODY_SCROLL_ID,
                        iced::widget::scrollable::AbsoluteOffset { x: Some(x), y: None },
                    );
                }
                Task::none()
            }
            Message::InboxScrolled(vp) => {
                let remaining = vp.content_bounds().height - (vp.absolute_offset().y + vp.bounds().height);
                if vp.content_bounds().height > vp.bounds().height
                    && (remaining <= 320.0 || vp.relative_offset().y >= 0.85)
                    && !self.inbox_loading_more
                    && self.inbox_more_error.is_none()
                    && let Some(offset) = self.inbox_next_offset.clone()
                {
                    self.inbox_loading_more = true;
                    let ws = self.workspace();
                    return Task::perform(ipc::inbox_page(ws, offset), Message::InboxMoreLoaded);
                }
                Task::none()
            }
            Message::InboxLoadMore => {
                if !self.inbox_loading_more {
                    let had_error = self.inbox_more_error.take().is_some();
                    self.inbox_more_recovered = false;
                    let ws = self.workspace();
                    if let Some(offset) = self.inbox_next_offset.clone() {
                        self.inbox_loading_more = true;
                        return Task::perform(ipc::inbox_page(ws, offset), Message::InboxMoreLoaded);
                    } else if had_error && !ws.is_empty() {
                        self.inbox_loading_more = true;
                        self.inbox_refreshing_for_more = true;
                        return Task::perform(ipc::inbox_opt(ws, true), Message::InboxLoaded);
                    }
                }
                Task::none()
            }
            Message::InboxMoreLoaded(r) => match r {
                Ok(page) => {
                    self.inbox_loading_more = false;
                    self.inbox_more_error = None;
                    self.inbox_more_recovered = false;
                    let mut photos: Vec<Option<String>> = page
                        .notifications
                        .iter()
                        .map(|x| x.created_by.as_ref().and_then(|u| u.photo.clone()))
                        .collect();
                    photos.extend(
                        page.notifications
                            .iter()
                            .map(|x| x.thread_parent.as_ref().and_then(|tp| tp.created_by.as_ref()).and_then(|u| u.photo.clone())),
                    );
                    for x in &page.notifications {
                        let inner = x.story_html_text.trim().trim_start_matches("<body>").trim_end_matches("</body>");
                        if x.story_resource_subtype == "comment_added" && inner.contains('<') {
                            let key = format!("inbox:{}", x.gid);
                            if !self.rich.contains_key(&key) {
                                self.insert_rich(key, html::parse(&x.story_html_text));
                            }
                        }
                    }
                    self.inbox_next_offset = page.next_offset;
                    let list = self.inbox.get_or_insert_with(Vec::new);
                    let seen: HashSet<String> = list.iter().map(|x| x.gid.clone()).collect();
                    for x in page.notifications {
                        if !seen.contains(&x.gid) {
                            list.push(x);
                        }
                    }
                    Task::batch([self.want_images(photos.iter().map(|p| p.as_deref())), self.sync_tray()])
                }
                Err(e) => {
                    if ipc::is_pagination_token_expired_error(&e) {
                        self.inbox_next_offset = None;
                        let ws = self.workspace();
                        if !self.inbox_more_recovered && !ws.is_empty() {
                            // 페이지네이션 커서가 만료되면 첫 페이지를 강제 재조회해 새 커서로 이어서 불러온다.
                            self.inbox_more_error = None;
                            self.inbox_loading_more = true;
                            self.inbox_refreshing_for_more = true;
                            return Task::perform(ipc::inbox_opt(ws, true), Message::InboxLoaded);
                        }
                    }
                    self.inbox_loading_more = false;
                    self.inbox_more_recovered = false;
                    self.inbox_more_error = Some(e.clone());
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::InboxToggleBundle(key) => {
                if !self.inbox_bundle_expanded.remove(&key) {
                    self.inbox_bundle_expanded.insert(key);
                }
                Task::none()
            }
            Message::TaskLoaded(gid, r) => match r {
                Ok(d) => {
                    let mut photos: Vec<Option<String>> = d.row.followers.iter().map(|u| u.photo.clone()).collect();
                    photos.extend(d.stories.iter().map(|s| s.created_by.as_ref().and_then(|u| u.photo.clone())));
                    photos.extend(d.subtasks.iter().map(|s| s.assignee.as_ref().and_then(|a| a.photo.clone())));
                    photos.push(d.row.assignee.as_ref().and_then(|a| a.photo.clone()));
                    // 첨부·인라인 이미지 미리보기
                    photos.extend(d.attachments.iter().filter(|a| a.is_image() && !a.download_url.is_empty()).map(|a| Some(a.download_url.clone())));
                    photos.extend(d.inline_images.values().filter(|u| !u.is_empty()).map(|u| Some(u.clone())));
                    let editing = self.draft.as_ref().is_some_and(|x| x.gid == gid && (x.title_dirty || x.notes_dirty || x.notes_editing));
                    if self.tab().pane.as_deref() == Some(gid.as_str()) && !editing {
                        self.set_draft_from(&d);
                    }
                    self.cache_rich(&d);
                    if let Some(blocks) = self.rich.get(&format!("notes:{}", d.row.gid)) {
                        for u in html::image_urls(blocks, &d.inline_images) {
                            photos.push(Some(u));
                        }
                    }
                    for s in &d.stories {
                        if let Some(blocks) = self.rich.get(&format!("story:{}", s.gid)) {
                            for u in html::image_urls(blocks, &d.inline_images) {
                                photos.push(Some(u));
                            }
                        }
                    }
                    let should_scroll = self.tab().pane.as_deref() == Some(gid.as_str()) && self.highlighted_comment.is_some();
                    self.task_errors.remove(&gid);
                    self.error = None;
                    self.store_detail(gid, d);
                    let imgs = self.want_images(photos.iter().map(|p| p.as_deref()));
                    if should_scroll {
                        Task::batch([imgs, iced::widget::operation::snap_to(pane::PANE_SCROLL_ID, iced::widget::scrollable::RelativeOffset::END)])
                    } else {
                        imgs
                    }
                }
                Err(e) => {
                    self.task_errors.insert(gid, e.clone());
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::ImageLoaded(url, r) => {
                let key = image_cache_key(&url);
                self.pending_images.remove(&key);
                match r {
                    Ok(bytes) => {
                        const MAX_UI_IMAGES: usize = 256;
                        self.failed_images.remove(&url);
                        Self::touch_lru(&mut self.images_lru, &key);
                        self.images.insert(key, image::Handle::from_bytes(bytes));
                        while self.images.len() > MAX_UI_IMAGES {
                            let Some(evict) = self.images_lru.pop_front() else { break };
                            self.images.remove(&evict);
                        }
                    }
                    Err(_) => {
                        const MAX_FAILED_IMAGES: usize = 256;
                        if self.failed_images.len() >= MAX_FAILED_IMAGES {
                            self.failed_images.clear();
                        }
                        self.failed_images.insert(url);
                    }
                }
                Task::none()
            }
            Message::Navigate(page) => self.navigate(page),
            Message::SetMode(m) => {
                self.view_menu = None;
                self.tab_mut().mode = m;
                if m == ListMode::Overview
                    && let Page::Project { gid, .. } = self.tab().page.clone()
                    && !self.project_overviews.contains_key(&gid)
                {
                    let g = gid.clone();
                    return Task::perform(ipc::project_overview(gid, false), move |r| Message::ProjectOverviewLoaded(g.clone(), r));
                }
                Task::none()
            }
            Message::OpenTask(gid) => {
                self.pane_field_query = None;
                if self.tab().pane.as_deref() == Some(gid.as_str()) {
                    return Task::none();
                }
                let flush = self.flush_draft();
                self.pane_menu = false;
                self.custom_status_menu = false;
                self.cf_menu = None;
                self.cf_edit = None;
                self.composer_popup = None;
                self.comment_focused = false;
                self.story_menu = None;
                self.story_edit = None;
                self.story_reply = None;
                self.subtask_input = None;
                self.pane_picker = None;
                self.pane_section_menu = None;
                self.highlighted_comment = None;
                self.tab_mut().pane = Some(gid.clone());
                self.tab_mut().selected = Some(gid.clone());
                self.task_errors.remove(&gid);
                if let Some(d) = self.details.get(&gid).cloned() {
                    Self::touch_lru(&mut self.details_lru, &gid);
                    self.set_draft_from(&d);
                } else {
                    self.draft = None;
                }
                Task::batch([flush, self.load_task(gid)])
            }
            Message::ClosePane => {
                let flush = self.flush_draft();
                self.tab_mut().pane = None;
                self.pane_fullscreen = false;
                self.draft = None;
                self.story_edit = None;
                self.story_reply = None;
                self.highlighted_comment = None;
                let reset_x = if self.list_scroll_x != 0.0 {
                    self.list_scroll_x = 0.0;
                    Task::batch([
                        iced::widget::operation::scroll_to(
                            list::LIST_HEAD_SCROLL_ID,
                            iced::widget::scrollable::AbsoluteOffset { x: Some(0.0), y: None },
                        ),
                        iced::widget::operation::scroll_to(
                            list::LIST_BODY_SCROLL_ID,
                            iced::widget::scrollable::AbsoluteOffset { x: Some(0.0), y: None },
                        ),
                    ])
                } else {
                    Task::none()
                };
                Task::batch([flush, reset_x])
            }
            Message::TogglePaneFullscreen => {
                if self.tab().pane.is_some() {
                    self.pane_fullscreen = !self.pane_fullscreen;
                    Task::none()
                } else if let Some(gid) = self.tab().selected.clone() {
                    self.pane_fullscreen = true;
                    self.update(Message::OpenTask(gid))
                } else {
                    Task::none()
                }
            }
            Message::ToggleSidebar => {
                self.sidebar_open = !self.sidebar_open;
                Task::none()
            }
            Message::ToggleSection(key) => {
                if !self.collapsed.remove(&key) {
                    self.collapsed.insert(key);
                }
                Task::none()
            }
            Message::ToggleComplete(gid, done) => {
                if done {
                    self.session_completed.insert(gid.clone());
                }
                self.set_completed_everywhere(&gid, done);
                let g = gid.clone();
                Task::perform(
                    ipc::patch_task(gid, ipc::TaskPatch { completed: Some(done), ..Default::default() }),
                    move |r| Message::Patched(g.clone(), r),
                )
            }
            Message::Patched(gid, r) => match r {
                Ok(d) => {
                    let mut photos: Vec<Option<String>> = d.row.followers.iter().map(|u| u.photo.clone()).collect();
                    photos.extend(d.stories.iter().map(|s| s.created_by.as_ref().and_then(|u| u.photo.clone())));
                    photos.extend(d.subtasks.iter().map(|s| s.assignee.as_ref().and_then(|a| a.photo.clone())));
                    photos.push(d.row.assignee.as_ref().and_then(|a| a.photo.clone()));
                    self.counts.remove(&gid);
                    self.set_completed_everywhere(&gid, d.row.completed);
                    self.cache_rich(&d);
                    if let Some(dr) = self.draft.as_mut().filter(|x| x.gid == gid) {
                        dr.saving_title = None;
                        dr.saving_notes = None;
                        dr.save_failed = false;
                        if !dr.notes_dirty {
                            dr.notes_rich = d.has_rich_notes();
                        }
                    }
                    self.store_detail(gid, d);
                    self.want_images(photos.iter().map(|p| p.as_deref()))
                }
                Err(e) => {
                    // 편집 저장이 실패했으면 dirty·이전 원본을 복구하되 save_failed=true 로 2초 무한 재시도 폭주를 막는다
                    let mut restored = false;
                    if let Some(dr) = self.draft.as_mut().filter(|x| x.gid == gid) {
                        if let Some(prev) = dr.saving_title.take() {
                            dr.orig_title = prev;
                            dr.title_dirty = true;
                            restored = true;
                        }
                        if let Some(prev) = dr.saving_notes.take() {
                            dr.orig_notes = prev;
                            dr.notes_dirty = true;
                            restored = true;
                        }
                        if restored {
                            dr.save_failed = true;
                        }
                    }
                    self.error = Some(e.clone());
                    let toast_t = if restored {
                        let msg = if self.lang == i18n::Lang::Ko {
                            format!("저장 실패(편집 내용 유지됨): {e}")
                        } else {
                            format!("Save failed (edits kept): {e}")
                        };
                        self.set_toast(msg, 4)
                    } else {
                        Task::none()
                    };
                    // 낙관적 반영을 되돌리기 위해 다시 불러온다
                    Task::batch([toast_t, self.load_page()])
                }
            },
            Message::TitleEdited(v) => {
                if let Some(d) = self.draft.as_mut() {
                    d.title = v.replace("\r\n", " ").replace(['\r', '\n'], " ");
                    d.title_dirty = true;
                    d.save_failed = false;
                }
                Task::none()
            }
            Message::TitleAction(a) => {
                self.comment_focused = false;
                if let Some(d) = self.draft.as_mut() {
                    let edit = a.is_edit();
                    d.title_editor.perform(a);
                    if edit {
                        let raw = d.title_editor.text();
                        let clean = raw.replace("\r\n", " ").replace(['\r', '\n'], " ").trim_end().to_string();
                        if raw.contains('\r') || raw.contains('\n') {
                            d.title_editor = text_editor::Content::with_text(&clean);
                        }
                        d.title = clean;
                        d.title_dirty = true;
                        d.save_failed = false;
                    }
                }
                Task::none()
            }
            Message::NotesAction(a) => {
                self.comment_focused = false;
                if let Some(d) = self.draft.as_mut() {
                    let edit = a.is_edit();
                    let click = matches!(a, text_editor::Action::Click(_));
                    if edit && d.notes_locked {
                        return Task::none();
                    }
                    d.notes.perform(a);
                    if click && !d.notes_locked {
                        d.notes_editing = true;
                    }
                    if edit {
                        d.notes_dirty = true;
                        d.notes_editing = true;
                        d.save_failed = false;
                    }
                }
                self.refresh_mention_for(MentionTarget::Notes)
            }
            Message::FlushDraft => {
                if let Some(d) = self.draft.as_mut() {
                    d.save_failed = false;
                }
                self.flush_draft()
            }
            Message::EditNotes => {
                if let Some(d) = self.draft.as_mut() {
                    d.notes_editing = true;
                }
                iced::widget::operation::focus(pane::NOTES_ID)
            }
            Message::FinishNotesEdit => {
                if self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::Notes) {
                    self.mention = None;
                }
                let flush = self.flush_draft();
                if let Some(d) = self.draft.as_mut()
                    && !d.notes_locked
                {
                    let gid = d.gid.clone();
                    let text = d.notes.text().trim_end_matches('\n').to_string();
                    match fmt::to_notes_html(&text, &d.notes_mentions) {
                        Some(h) => {
                            let blocks = html::parse(&h);
                            d.notes_rich = true;
                            self.insert_rich(format!("notes:{gid}"), blocks);
                        }
                        None => {
                            self.rich.remove(&format!("notes:{gid}"));
                            d.notes_rich = false;
                        }
                    }
                    if let Some(d) = self.draft.as_mut() {
                        d.notes_editing = false;
                    }
                }
                flush
            }
            Message::CheckNotesFocus => iced::widget::operation::is_focused(pane::NOTES_ID).map(Message::NotesFocusChecked),
            Message::NotesFocusChecked(focused) => {
                if !focused
                    && !self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::Notes)
                    && self.draft.as_ref().is_some_and(|d| d.notes_editing || d.notes_dirty)
                {
                    return self.update(Message::FinishNotesEdit);
                }
                Task::none()
            }
            Message::FmtMenu(v) => {
                self.fmt_menu = v;
                Task::none()
            }
            Message::ViewMenu(m) => {
                self.view_menu = m;
                Task::none()
            }
            Message::ViewSet(c) => {
                // 드롭다운에서 고르면 그 드롭다운만 닫고 부모 패널로 돌아간다(웹과 같음)
                use viewopts::Menu;
                self.view_menu = match self.view_menu {
                    Some(Menu::FilterCompletion | Menu::FilterDue | Menu::FilterAssignee | Menu::FilterProject | Menu::FilterAdd) => Some(Menu::Filter),
                    Some(Menu::SortField | Menu::SortDir) => Some(Menu::Sort),
                    Some(Menu::GroupField | Menu::GroupDir) => Some(Menu::Group),
                    Some(Menu::Column(_)) => None,
                    // 정렬이 없을 때의 Sort 메뉴는 고르면 닫힌다
                    Some(Menu::Sort) if matches!(c, viewopts::Change::Sort(_)) && self.view_opts().sort.is_none() => None,
                    m => m,
                };
                let key = self.list_key();
                let mut o = self.view_opts();
                o.apply(c);
                self.views.insert(key, o);
                if !cfg!(test) && shots::dir().is_none() {
                    viewopts::save(&self.views);
                }
                Task::none()
            }
            Message::CopyCommentMarkdown => {
                self.fmt_menu = None;
                match self.draft.as_ref().map(|d| d.comment.text()) {
                    Some(t) => iced::clipboard::write(t.trim_end().to_string()),
                    None => Task::none(),
                }
            }
            Message::CommentFormat(f) => {
                self.fmt_menu = None;
                self.comment_focused = true;
                let lang = self.lang;
                let Some(d) = self.draft.as_mut() else { return Task::none() };
                d.comment_preview = None;
                Self::apply_format(&mut d.comment, f, lang);
                iced::widget::operation::focus(pane::COMMENT_ID)
            }
            Message::CommentAction(a) => {
                self.comment_focused = true;
                let Some(d) = self.draft.as_mut() else { return Task::none() };
                d.comment.perform(a);
                self.refresh_mention_for(MentionTarget::Comment)
            }
            Message::CloseMention => {
                self.mention = None;
                Task::none()
            }
            Message::InsertAt => {
                use iced::widget::text_editor::{Action, Edit};
                self.comment_focused = true;
                if let Some(d) = self.draft.as_mut() {
                    d.comment_preview = None;
                    d.comment.perform(Action::Edit(Edit::Insert('@')));
                }
                Task::batch([iced::widget::operation::focus(pane::COMMENT_ID), self.refresh_mention_for(MentionTarget::Comment)])
            }
            // 결과가 오기 전의 Enter/Tab: 이전 검색어의 목록에서 고르지 않고 기다린다
            Message::MentionPickWhenReady => {
                if let Some(m) = self.mention.as_mut() {
                    m.pick_pending = m.waiting();
                }
                Task::none()
            }
            Message::MentionResults(seq, r) => {
                if let Some(m) = self.mention.as_mut()
                    && m.seq == seq
                {
                    m.results_seq = seq;
                    let pick = std::mem::take(&mut m.pick_pending);
                    let Ok(t) = r else {
                        // 조회 실패: 이전 검색어의 목록을 지금 것처럼 두지 않는다
                        m.results = None;
                        return Task::none();
                    };
                    if pick && let Some(u) = t.users.first() {
                        return self.update(Message::PickMention(u.gid.clone(), u.name.clone()));
                    }
                    let target = m.target;
                    let was_empty = m.results.as_ref().is_none_or(Vec::is_empty);
                    let has_items = !t.users.is_empty();
                    let photos: Vec<Option<String>> = t.users.iter().map(|u| u.photo.clone()).collect();
                    m.results = Some(t.users);
                    m.selected = 0;
                    let imgs = self.want_images(photos.iter().map(|x| x.as_deref()));
                    if was_empty && has_items {
                        let focus_id = match target {
                            MentionTarget::Comment => pane::COMMENT_ID,
                            MentionTarget::Notes => pane::NOTES_ID,
                            MentionTarget::StoryEdit => pane::STORY_EDIT_ID,
                            MentionTarget::StoryReply => pane::STORY_REPLY_ID,
                        };
                        return Task::batch([iced::widget::operation::focus(focus_id), imgs]);
                    }
                    return imgs;
                }
                Task::none()
            }
            Message::MentionMove(dir) => {
                if let Some(m) = self.mention.as_mut()
                    && let Some(r) = m.results.as_ref()
                {
                    let len = r.len().min(6);
                    if len > 0 {
                        let cur = m.selected.min(len - 1) as i32;
                        m.selected = (cur + dir).rem_euclid(len as i32) as usize;
                    }
                }
                Task::none()
            }
            Message::PickMention(gid, name) => {
                use iced::widget::text_editor::{Action, Edit};
                let Some(m) = self.mention.take() else { return Task::none() };
                let del_chars = m.query.chars().count() + 1;
                let pasted = std::sync::Arc::new(format!("@{name} "));
                match m.target {
                    MentionTarget::Comment => {
                        let Some(d) = self.draft.as_mut() else { return Task::none() };
                        for _ in 0..del_chars {
                            d.comment.perform(Action::Edit(Edit::Backspace));
                        }
                        d.comment.perform(Action::Edit(Edit::Paste(pasted)));
                        if !d.mentions.iter().any(|(_, g)| *g == gid) {
                            d.mentions.push((name, gid));
                        }
                        iced::widget::operation::focus(pane::COMMENT_ID)
                    }
                    MentionTarget::Notes => {
                        let Some(d) = self.draft.as_mut() else { return Task::none() };
                        for _ in 0..del_chars {
                            d.notes.perform(Action::Edit(Edit::Backspace));
                        }
                        d.notes.perform(Action::Edit(Edit::Paste(pasted)));
                        if !d.notes_mentions.iter().any(|(_, g)| *g == gid) {
                            d.notes_mentions.push((name, gid));
                        }
                        d.notes_dirty = true;
                        d.notes_editing = true;
                        d.save_failed = false;
                        iced::widget::operation::focus(pane::NOTES_ID)
                    }
                    MentionTarget::StoryEdit => {
                        let Some(e) = self.story_edit.as_mut() else { return Task::none() };
                        for _ in 0..del_chars {
                            e.content.perform(Action::Edit(Edit::Backspace));
                        }
                        e.content.perform(Action::Edit(Edit::Paste(pasted)));
                        if !e.mentions.iter().any(|(_, g)| *g == gid) {
                            e.mentions.push((name, gid));
                        }
                        e.plain_only = false;
                        iced::widget::operation::focus(pane::STORY_EDIT_ID)
                    }
                    MentionTarget::StoryReply => {
                        let Some(r) = self.story_reply.as_mut() else { return Task::none() };
                        for _ in 0..del_chars {
                            r.content.perform(Action::Edit(Edit::Backspace));
                        }
                        r.content.perform(Action::Edit(Edit::Paste(pasted)));
                        if !r.mentions.iter().any(|(_, g)| *g == gid) {
                            r.mentions.push((name, gid));
                        }
                        iced::widget::operation::focus(pane::STORY_REPLY_ID)
                    }
                }
            }
            Message::CommentSubmit => {
                self.comment_focused = false;
                let Some(d) = self.draft.as_mut() else { return Task::none() };
                let text = d.comment.text().trim().to_string();
                if text.is_empty() && d.comment_images.is_empty() {
                    return Task::none();
                }
                d.comment = text_editor::Content::new();
                d.comment_preview = None;
                let g = d.gid.clone();
                let mentions = std::mem::take(&mut d.mentions);
                let images = std::mem::take(&mut d.comment_images);
                let img_gids: Vec<String> = images.iter().map(|i| i.gid.clone()).collect();
                let html = fmt::to_html_with_images(&text, &mentions, &img_gids);
                self.pending_comment = Some(PendingComment { task: g.clone(), text: text.clone(), mentions, images });
                self.mention = None;
                Task::perform(ipc::add_comment(g.clone(), text, html, None), move |r| Message::CommentAdded(g.clone(), None, r))
            }
            Message::CommentAdded(gid, parent_comment, r) => match r {
                Ok(mut story) => {
                    if let Some(pc) = parent_comment {
                        // 대댓글 등록 응답의 anchor_gid 가 누락되거나 작업 gid 로 내려와도
                        // 즉시 부모 댓글 스레드 아래에 표시되도록 보정한다
                        if story.anchor_gid.as_deref().is_none_or(|a| a.trim().is_empty() || a == gid.as_str()) {
                            story.anchor_gid = Some(pc.clone());
                        }
                        self.expanded_threads.insert(pc.clone());
                        if self.pending_reply.as_ref().is_some_and(|p| p.task == gid && p.parent_comment_gid == pc) {
                            self.pending_reply = None;
                        }
                    } else if self.pending_comment.as_ref().is_some_and(|p| p.task == gid) {
                        self.pending_comment = None;
                    }
                    if let Some(u) = story.created_by.as_mut()
                        && u.photo.is_none()
                        && let Some(me) = self.me.as_ref().filter(|m| m.gid == u.gid)
                    {
                        u.photo = me.photo.clone();
                    }
                    let photo = story.created_by.as_ref().and_then(|u| u.photo.clone());
                    if story_is_rich(&story.html_text) {
                        self.insert_rich(format!("story:{}", story.gid), html::parse(&story.html_text));
                    }
                    if let Some(d) = self.details.get_mut(&gid)
                        && !d.stories.iter().any(|s| s.gid == story.gid)
                    {
                        d.stories.push(story);
                    }
                    self.want_image(photo.as_deref())
                }
                Err(e) => {
                    // 전송 실패 시 작성하던 답글·댓글 본문과 인라인 이미지를 입력창에 복원한다
                    if let Some(pc) = parent_comment {
                        if let Some(p) = self.pending_reply.take_if(|p| p.task == gid && p.parent_comment_gid == pc)
                            && self.story_reply.is_none()
                        {
                            self.story_reply = Some(StoryReply {
                                task: p.task,
                                parent_story_gid: p.parent_story_gid,
                                parent_comment_gid: p.parent_comment_gid,
                                content: text_editor::Content::with_text(&p.text),
                                mentions: p.mentions,
                                images: p.images,
                                preview: None,
                            });
                        }
                    } else if let Some(p) = self.pending_comment.take_if(|p| p.task == gid)
                        && let Some(d) = self.draft.as_mut().filter(|d| d.gid == gid && d.comment.text().trim().is_empty() && d.comment_images.is_empty())
                    {
                        d.comment = text_editor::Content::with_text(&p.text);
                        d.mentions = p.mentions;
                        d.comment_images = p.images;
                    }
                    self.error = Some(e.clone());
                    self.set_toast(e, 4)
                }
            },
            Message::LikeTask(gid) => {
                let liked = self.details.get(&gid).map(|d| d.row.liked).or_else(|| self.find_row(&gid).map(|t| t.liked)).unwrap_or(false);
                if let Some(t) = self.find_row_mut(&gid) {
                    t.liked = !liked;
                    if liked {
                        t.num_likes = t.num_likes.saturating_sub(1);
                    } else {
                        t.num_likes += 1;
                    }
                }
                self.task_likes.remove(&gid);
                self.task_likes_loading.remove(&gid);
                let g = gid.clone();
                Task::perform(ipc::patch_task(gid, ipc::TaskPatch { liked: Some(!liked), ..Default::default() }), move |r| Message::Patched(g.clone(), r))
            }
            Message::ShellMenu(m) => {
                self.shell_menu = m;
                Task::none()
            }
            Message::ShellProject(gid, starred) => {
                self.shell_menu = Some(ShellMenu::Project(gid));
                self.shell_starred = starred;
                Task::none()
            }
            Message::ProjectNewTab(gid, name) => {
                self.shell_menu = None;
                let flush = self.flush_draft();
                self.tabs.insert(self.active + 1, Tab::new(Page::Project { gid, name }));
                self.active += 1;
                Task::batch([flush, self.after_tab_switch()])
            }
            Message::CopyText(text) => {
                self.shell_menu = None;
                let toast_t = self.set_toast(text.clone(), 3);
                Task::batch([iced::clipboard::write(text), toast_t])
            }
            Message::OpenDialog(kind, gid) => {
                self.header_menu = None;
                self.shell_menu = None;
                self.pane_menu = false;
                self.context_menu = None;
                self.dialog = Some(dialogs::open(self, kind, gid.clone()));
                let load = if !gid.is_empty()
                    && !matches!(kind, dialogs::Kind::NewProject | dialogs::Kind::NewTeam | dialogs::Kind::Invite)
                    && !self.projects.contains_key(&gid)
                {
                    let g = gid.clone();
                    Task::perform(ipc::project(g.clone()), move |r| Message::ProjectLoaded(g.clone(), r))
                } else {
                    Task::none()
                };
                let extra = match kind {
                    dialogs::Kind::Portfolio => Task::perform(ipc::portfolios(self.workspace()), Message::DialogPortfolios),
                    dialogs::Kind::Customize => {
                        let g = gid.clone();
                        let ws = self.workspace();
                        Task::batch([
                            Task::perform(ipc::project_customize(g.clone(), ws), move |r| Message::DialogCustomizeLoaded(g.clone(), r)),
                            iced::widget::operation::focus(dialogs::NAME_ID),
                        ])
                    }
                    dialogs::Kind::Members => iced::widget::operation::focus(dialogs::QUERY_ID),
                    _ => iced::widget::operation::focus(dialogs::NAME_ID),
                };
                Task::batch([load, extra])
            }
            Message::DialogClose => {
                self.dialog = None;
                Task::none()
            }
            Message::DialogName(v) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.name = v;
                }
                Task::none()
            }
            Message::DialogNotes(a) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.notes.perform(a);
                }
                Task::none()
            }
            Message::DialogDue(v) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.due = v;
                }
                Task::none()
            }
            Message::DialogQuery(q) => {
                let Some(d) = self.dialog.as_mut() else { return Task::none() };
                d.query = q.clone();
                d.seq += 1;
                let seq = d.seq;
                if q.trim().is_empty() {
                    d.users = None;
                    // 기다리던 조회도 내보내지 않는다
                    let _ = self.type_pause.next(ipc::TypeCh::Dialog);
                    return Task::none();
                }
                self.typeahead_task(ipc::TypeCh::Dialog, true, "user", q, move |r| Message::DialogUsers(seq, r))
            }
            Message::DialogUsers(seq, r) => {
                if let Some(d) = self.dialog.as_mut()
                    && d.seq == seq
                    && let Ok(t) = r
                {
                    let photos: Vec<Option<String>> = t.users.iter().map(|u| u.photo.clone()).collect();
                    d.users = Some(t.users);
                    return self.want_images(photos.iter().map(|x| x.as_deref()));
                }
                Task::none()
            }
            Message::DialogPick(g, n) => {
                let Some(d) = self.dialog.as_mut() else { return Task::none() };
                match d.kind {
                    dialogs::Kind::Settings => {
                        d.owner = Some((g, n));
                        d.query.clear();
                        d.users = None;
                        Task::none()
                    }
                    dialogs::Kind::Members => {
                        d.query.clear();
                        d.users = None;
                        Task::perform(ipc::project_member(d.gid.clone(), g, true), Message::DialogMemberDone)
                    }
                    dialogs::Kind::Portfolio => {
                        d.busy = true;
                        let msg = if self.lang == i18n::Lang::Ko { format!("{n} 포트폴리오에 추가했습니다") } else { format!("Added to {n}") };
                        let gid = d.gid.clone();
                        let toast_t = self.set_toast(msg, 3);
                        Task::batch([toast_t, Task::perform(ipc::portfolio_add(g, gid), |r| Message::DialogDone(r.map(|_| None)))])
                    }
                    _ => Task::none(),
                }
            }
            Message::DialogRemove(user) => match self.dialog.as_ref() {
                Some(d) => Task::perform(ipc::project_member(d.gid.clone(), user, false), Message::DialogMemberDone),
                None => Task::none(),
            },
            Message::DialogTeam(gid) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.team_gid = (!gid.is_empty()).then_some(gid);
                }
                Task::none()
            }
            Message::DialogDefaultView(v) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.default_view = v;
                }
                Task::none()
            }
            Message::DialogPrivacy(v) => match self.dialog.as_mut() {
                Some(d) if matches!(d.kind, dialogs::Kind::NewProject | dialogs::Kind::NewTeam) => {
                    d.privacy = v;
                    Task::none()
                }
                Some(d) => {
                    let gid = d.gid.clone();
                    if let Some(p) = self.projects.get_mut(&gid) {
                        p.privacy_setting = v.to_string();
                    }
                    Task::perform(ipc::patch_project(gid, serde_json::json!({ "privacy_setting": v })), Message::DialogMemberDone)
                }
                None => Task::none(),
            },
            Message::DialogStatus(v) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.status = v;
                }
                Task::none()
            }
            Message::DialogSubmit => {
                let Some(d) = self.dialog.as_ref() else { return Task::none() };
                if d.busy || (d.name.trim().is_empty() && !matches!(d.kind, dialogs::Kind::Members | dialogs::Kind::Portfolio)) {
                    return Task::none();
                }
                let task = dialogs::submit(self, d);
                if let Some(d) = self.dialog.as_mut() {
                    d.busy = true;
                    d.error = None;
                }
                task
            }
            Message::DialogDone(r) => {
                let Some(d) = self.dialog.as_mut() else { return Task::none() };
                match r {
                    Err(e) => {
                        d.busy = false;
                        d.error = Some(e);
                        Task::none()
                    }
                    Ok(new) => {
                        let ko = self.lang == i18n::Lang::Ko;
                        let (kind, gid, saved_name, default_view, team_gid) = (d.kind, d.gid.clone(), d.name.trim().to_string(), d.default_view, d.team_gid.clone());
                        self.dialog = None;
                        if kind == dialogs::Kind::Settings
                            && !gid.is_empty()
                            && self.local.update_starred_meta(&gid, Some(&saved_name), None, None)
                        {
                            self.save_local();
                        }
                        let dismiss = if kind == dialogs::Kind::FollowUp && new.as_ref().is_some_and(|p| !p.gid.is_empty()) {
                            self.set_toast(if ko { "후속 작업을 만들었습니다" } else { "Follow-up task created" }, 3)
                        } else if self.toast.is_none() {
                            let msg = match kind {
                                dialogs::Kind::Template => if ko { "템플릿으로 저장했습니다" } else { "Saved as template" },
                                dialogs::Kind::NewProject => if ko { "프로젝트를 만들었습니다" } else { "Project created" },
                                dialogs::Kind::NewPortfolio => if ko { "포트폴리오를 만들었습니다" } else { "Portfolio created" },
                                dialogs::Kind::NewGoal => if ko { "목표를 만들었습니다" } else { "Goal created" },
                                dialogs::Kind::NewTeam => if ko { "팀을 만들었습니다" } else { "Team created" },
                                dialogs::Kind::Invite => if ko { "초대를 보냈습니다" } else { "Invitation sent" },
                                dialogs::Kind::Status => if ko { "상태 업데이트를 게시했습니다" } else { "Status update published" },
                                _ => if ko { "저장했습니다" } else { "Saved" },
                            };
                            self.set_toast(msg, 3)
                        } else {
                            Task::none()
                        };
                        let ws = self.workspace();
                        let side = Task::perform(ipc::sidebar(ws.clone()), Message::SidebarLoaded);
                        // 새 팀 생성 시 사이드바 새로고침 후 팀 Overview 페이지로 이동한다.
                        if kind == dialogs::Kind::NewTeam
                            && let Some(tm) = new.clone().filter(|t| !t.gid.is_empty())
                        {
                            return Task::batch([side, dismiss, self.navigate(Page::Team { gid: tm.gid, name: tm.name })]);
                        }
                        // 초대 완료 시 토스트 표시 후 대상 팀 상세를 재조회한다.
                        if kind == dialogs::Kind::Invite {
                            let team_reload = match team_gid.filter(|s| !s.is_empty()) {
                                Some(tg) => {
                                    let g = tg.clone();
                                    Task::perform(ipc::team_detail(tg, true), move |res| Message::TeamDetailLoaded(g.clone(), res))
                                }
                                None => Task::none(),
                            };
                            return Task::batch([dismiss, team_reload]);
                        }
                        // 새 프로젝트 생성 시 사이드바·프로젝트 목록을 갱신하고 생성된 프로젝트 페이지로 이동한다.
                        if kind == dialogs::Kind::NewProject
                            && let Some(p) = new.clone().filter(|p| !p.gid.is_empty())
                        {
                            let list_refresh = if !ws.is_empty() {
                                Task::perform(ipc::projects_list(ws, true), Message::ProjectsListLoaded)
                            } else {
                                Task::none()
                            };
                            let nav = self.navigate(Page::Project { gid: p.gid, name: p.name });
                            self.tab_mut().mode = match default_view {
                                "board" => ListMode::Board,
                                "timeline" => ListMode::Timeline,
                                "calendar" => ListMode::Calendar,
                                _ => ListMode::List,
                            };
                            return Task::batch([side, list_refresh, dismiss, nav]);
                        }
                        // 후속 작업은 새 작업을 패널로, 복제하면 새 프로젝트로(웹과 같음)
                        if kind == dialogs::Kind::FollowUp
                            && let Some(t) = new.clone().filter(|p| !p.gid.is_empty())
                        {
                            return Task::batch([dismiss, self.load_page(), self.update(Message::OpenTask(t.gid))]);
                        }
                        if let Some(p) = new.filter(|p| !p.gid.is_empty()) {
                            return Task::batch([side, dismiss, self.navigate(Page::Project { gid: p.gid, name: p.name })]);
                        }
                        if kind == dialogs::Kind::NewPortfolio && !ws.is_empty() {
                            let pf_refresh = Task::perform(ipc::portfolios(ws), Message::PortfoliosListLoaded);
                            return Task::batch([side, dismiss, pf_refresh]);
                        }
                        let reload = if gid.is_empty() {
                            Task::none()
                        } else {
                            let g = gid.clone();
                            Task::perform(ipc::project(g.clone()), move |r| Message::ProjectLoaded(g.clone(), r))
                        };
                        Task::batch([side, dismiss, reload])
                    }
                }
            }
            Message::ProjectsListLoaded(r) => {
                match r {
                    Ok(v) => {
                        let photos: Vec<Option<String>> = v.iter().map(|p| p.owner.as_ref().and_then(|o| o.photo.clone())).collect();
                        self.projects_list = Some(v);
                        self.projects_list_error = None;
                        self.error = None;
                        return self.want_images(photos.iter().map(|x| x.as_deref()));
                    }
                    Err(e) => {
                        self.projects_list_error = Some(e);
                    }
                }
                Task::none()
            }
            Message::ProjectsFilter(v) => {
                self.projects_filter = v;
                Task::none()
            }
            Message::PortfoliosListLoaded(r) => {
                match r {
                    Ok(v) => {
                        self.portfolios_list = Some(v);
                        self.portfolios_list_error = None;
                        self.error = None;
                    }
                    Err(e) => {
                        self.portfolios_list_error = Some(e);
                    }
                }
                Task::none()
            }
            Message::PortfolioDetailLoaded(gid, r) => {
                match r {
                    Ok(d) => {
                        let mut photos: Vec<Option<String>> = Vec::new();
                        if let Some(o) = &d.owner {
                            photos.push(o.photo.clone());
                        }
                        for it in &d.items {
                            if let Some(o) = &it.owner {
                                photos.push(o.photo.clone());
                            }
                        }
                        // 탭 제목이 비어 있으면 서버 이름으로 채운다
                        if let Page::Portfolio { gid: pg, name } = &mut self.tab_mut().page
                            && *pg == gid
                            && !d.name.is_empty()
                        {
                            *name = d.name.clone();
                        }
                        self.portfolio_details.insert(gid.clone(), d);
                        self.portfolio_detail_errors.remove(&gid);
                        self.error = None;
                        return self.want_images(photos.iter().map(|x| x.as_deref()));
                    }
                    Err(e) => {
                        self.portfolio_detail_errors.insert(gid, e);
                    }
                }
                Task::none()
            }
            Message::PortfolioAddMenu(open) => {
                self.portfolio_add_open = open;
                Task::none()
            }
            Message::PortfolioAddItem(pf_gid, proj_gid) => {
                self.portfolio_add_open = false;
                let g = pf_gid.clone();
                Task::perform(ipc::portfolio_add(pf_gid, proj_gid), move |r| Message::PortfolioMutated(g.clone(), r))
            }
            Message::PortfolioRemoveItem(pf_gid, item_gid) => {
                let g = pf_gid.clone();
                Task::perform(ipc::portfolio_remove_item(pf_gid, item_gid), move |r| Message::PortfolioMutated(g.clone(), r))
            }
            Message::PortfolioMutated(pf_gid, r) => match r {
                Ok(()) => {
                    let g = pf_gid.clone();
                    Task::perform(ipc::portfolio_detail(pf_gid, true), move |res| Message::PortfolioDetailLoaded(g.clone(), res))
                }
                Err(e) => self.set_toast(e, 4),
            },
            Message::TeamDetailLoaded(gid, r) => {
                match r {
                    Ok(d) => {
                        let mut photos: Vec<Option<String>> = d.members.iter().map(|m| m.photo.clone()).collect();
                        for p in &d.projects {
                            if let Some(o) = &p.owner {
                                photos.push(o.photo.clone());
                            }
                        }
                        if let Page::Team { gid: tg, name } = &mut self.tab_mut().page
                            && *tg == gid
                            && !d.name.is_empty()
                        {
                            *name = d.name.clone();
                        }
                        let inner_html = d.html_description.trim().trim_start_matches("<body>").trim_end_matches("</body>");
                        if inner_html.contains('<') {
                            self.insert_rich(format!("team:{gid}"), html::parse(&d.html_description));
                        } else {
                            self.rich.remove(&format!("team:{gid}"));
                        }
                        self.team_details.insert(gid.clone(), d);
                        self.team_detail_errors.remove(&gid);
                        self.error = None;
                        return self.want_images(photos.iter().map(|x| x.as_deref()));
                    }
                    Err(e) => {
                        self.team_detail_errors.insert(gid, e);
                    }
                }
                Task::none()
            }
            Message::UserProfileLoaded(gid, r) => {
                match r {
                    Ok(p) => {
                        let mut photos: Vec<Option<String>> = vec![p.photo.clone()];
                        for tk in &p.tasks {
                            if let Some(a) = &tk.assignee {
                                photos.push(a.photo.clone());
                            }
                        }
                        if let Page::Profile { gid: pg, name } = &mut self.tab_mut().page
                            && *pg == gid
                            && !p.name.is_empty()
                        {
                            *name = p.name.clone();
                        }
                        let list = ipc::TaskList {
                            gid: format!("profile:{gid}"),
                            name: p.name.clone(),
                            sections: Vec::new(),
                            tasks: p.tasks.clone(),
                            ..Default::default()
                        };
                        self.user_profile_lists.insert(gid.clone(), list);
                        self.user_profiles.insert(gid.clone(), p);
                        self.user_profile_errors.remove(&gid);
                        self.error = None;
                        return self.want_images(photos.iter().map(|x| x.as_deref()));
                    }
                    Err(e) => {
                        self.user_profile_errors.insert(gid, e);
                    }
                }
                Task::none()
            }
            Message::DialogCustomizeLoaded(gid, r) => {
                if let Some(d) = self.dialog.as_mut()
                    && d.kind == dialogs::Kind::Customize
                    && d.gid == gid
                {
                    match r {
                        Ok(c) => {
                            d.customize = Some(c);
                            d.error = None;
                        }
                        Err(e) => d.error = Some(e),
                    }
                }
                Task::none()
            }
            Message::DialogFieldType(ft) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.field_type = ft;
                }
                Task::none()
            }
            Message::DialogAddCustomField(field_gid) => {
                let Some(d) = self.dialog.as_mut() else { return Task::none() };
                if d.kind != dialogs::Kind::Customize || d.busy {
                    return Task::none();
                }
                d.busy = true;
                d.error = None;
                let proj = d.gid.clone();
                let p2 = proj.clone();
                Task::perform(ipc::project_add_custom_field(proj, field_gid), move |r| Message::DialogCustomFieldDone(p2.clone(), r))
            }
            Message::DialogRemoveCustomField(field_gid) => {
                let Some(d) = self.dialog.as_mut() else { return Task::none() };
                if d.kind != dialogs::Kind::Customize || d.busy {
                    return Task::none();
                }
                d.busy = true;
                d.error = None;
                let proj = d.gid.clone();
                let p2 = proj.clone();
                Task::perform(ipc::project_remove_custom_field(proj, field_gid), move |r| Message::DialogCustomFieldDone(p2.clone(), r))
            }
            Message::DialogCustomFieldDone(proj_gid, r) => {
                if let Some(d) = self.dialog.as_mut()
                    && d.kind == dialogs::Kind::Customize
                    && d.gid == proj_gid
                {
                    d.busy = false;
                    match &r {
                        Ok(()) => {
                            d.name.clear();
                            d.error = None;
                        }
                        Err(e) => {
                            d.error = Some(e.clone());
                            return Task::none();
                        }
                    }
                }
                let ws = self.workspace();
                let p1 = proj_gid.clone();
                let p2 = proj_gid.clone();
                Task::batch([
                    Task::perform(ipc::project_opt(proj_gid.clone(), true), move |res| Message::ProjectLoaded(p1.clone(), res)),
                    Task::perform(ipc::project_customize(proj_gid, ws), move |res| Message::DialogCustomizeLoaded(p2.clone(), res)),
                ])
            }
            Message::DialogInstantiateTemplate(tpl_gid, _tpl_name) => {
                let Some(d) = self.dialog.as_mut() else { return Task::none() };
                if d.kind != dialogs::Kind::Customize || d.busy {
                    return Task::none();
                }
                d.busy = true;
                d.error = None;
                let proj = d.gid.clone();
                Task::perform(ipc::instantiate_task_template(tpl_gid, None), move |r| Message::DialogTemplateInstantiated(proj.clone(), r))
            }
            Message::DialogTemplateInstantiated(proj_gid, r) => match r {
                Ok(row) => {
                    self.dialog = None;
                    let new_gid = row.gid.clone();
                    let p1 = proj_gid.clone();
                    let msg = if self.lang == i18n::Lang::Ko {
                        format!("템플릿으로 \"{}\" 작업을 만들었습니다", row.name)
                    } else {
                        format!("Created \"{}\" from template", row.name)
                    };
                    let toast_t = self.set_toast(msg, 3);
                    Task::batch([
                        Task::perform(ipc::project_opt(proj_gid, true), move |res| Message::ProjectLoaded(p1.clone(), res)),
                        self.update(Message::OpenTask(new_gid)),
                        toast_t,
                    ])
                }
                Err(e) => {
                    if let Some(d) = self.dialog.as_mut() {
                        d.busy = false;
                        d.error = Some(e);
                    }
                    Task::none()
                }
            },
            Message::TeamRemoveMember(team_gid, user_gid) => {
                let g = team_gid.clone();
                Task::perform(ipc::remove_team_member(team_gid, user_gid), move |r| Message::TeamMemberRemoved(g.clone(), r))
            }
            Message::TeamMemberRemoved(team_gid, r) => match r {
                Ok(()) => {
                    let g = team_gid.clone();
                    Task::perform(ipc::team_detail(team_gid, true), move |res| Message::TeamDetailLoaded(g.clone(), res))
                }
                Err(e) => self.set_toast(e, 4),
            },
            Message::DialogPortfolios(r) => {
                if let Some(d) = self.dialog.as_mut() {
                    match r {
                        Ok(v) => d.portfolios = Some(v),
                        Err(e) => d.error = Some(e),
                    }
                }
                Task::none()
            }
            Message::DialogMemberDone(r) => {
                let gid = self.dialog.as_ref().map(|d| d.gid.clone()).unwrap_or_default();
                if let (Err(e), Some(d)) = (r, self.dialog.as_mut()) {
                    d.error = Some(e);
                }
                if gid.is_empty() {
                    return Task::none();
                }
                let g = gid.clone();
                Task::perform(ipc::project(g.clone()), move |r| Message::ProjectLoaded(g.clone(), r))
            }
            Message::ProjectIcon(gid, icon) => {
                self.header_menu = None;
                self.shell_menu = None;
                if let Some(l) = self.projects.get_mut(&gid) {
                    l.icon = Some(icon.clone());
                }
                for p in self.sidebar.projects.iter_mut().chain(self.sidebar.favorites.iter_mut()).filter(|p| p.gid == gid) {
                    p.icon = Some(icon.clone());
                }
                if self.local.update_starred_meta(&gid, None, None, Some(&icon)) {
                    self.save_local();
                }
                Task::perform(ipc::patch_project(gid, serde_json::json!({ "icon": icon })), |r| Message::ProjectDone(None, false, r))
            }
            Message::ExportCsv => {
                self.header_menu = None;
                let Some(list) = self.current_list() else { return Task::none() };
                let csv = export::list_csv_bom(self, list);
                let name = format!("{}.csv", if list.name.is_empty() { self.s.my_tasks.to_string() } else { list.name.clone() });
                Task::perform(ipc::save_file(name, csv.into_bytes()), Message::Exported)
            }
            Message::Exported(r) => match r {
                Ok(Some(p)) => self.set_toast(p, 3),
                Ok(None) => Task::none(),
                Err(e) => self.set_toast(e, 4),
            },
            Message::PrintList => {
                self.header_menu = None;
                let Some(list) = self.current_list() else { return Task::none() };
                let title = if list.name.is_empty() { self.s.my_tasks.to_string() } else { list.name.clone() };
                if let Err(e) = export::open_print(&title, &export::list_html_lang(self, list, &title, self.lang)) {
                    return self.set_toast(e, 4);
                }
                Task::none()
            }
            Message::PrintTask(gid) => {
                self.pane_menu = false;
                if let Some(d) = self.details.get(&gid)
                    && let Err(e) = export::open_print(&d.row.name, &export::task_html_lang(d, self.lang))
                {
                    return self.set_toast(e, 4);
                }
                Task::none()
            }
            Message::HeaderMenu(open) => {
                self.header_menu = open.then_some(0);
                Task::none()
            }
            Message::HeaderSub(n) => {
                self.header_menu = Some(n);
                Task::none()
            }
            Message::ProjectColor(gid, color) => {
                self.header_menu = None;
                self.shell_menu = None;
                for p in self.sidebar.projects.iter_mut().chain(self.sidebar.favorites.iter_mut()).filter(|p| p.gid == gid) {
                    p.color = Some(color.clone());
                }
                if let Some(l) = self.projects.get_mut(&gid) {
                    l.color = Some(color.clone());
                }
                if self.local.update_starred_meta(&gid, None, Some(&color), None) {
                    self.save_local();
                }
                Task::perform(ipc::patch_project(gid, serde_json::json!({ "color": color })), |r| Message::ProjectDone(None, false, r))
            }
            Message::ArchiveProject(gid) => {
                self.header_menu = None;
                let g = gid.clone();
                Task::perform(ipc::patch_project(gid, serde_json::json!({ "archived": true })), move |r| Message::ProjectDone(Some(g.clone()), true, r))
            }
            Message::DeleteProject(gid) => {
                // 실패 시 낙관적 삭제·홈 이탈을 막기 위해 서버 응답 성공 후 제거한다
                self.header_menu = None;
                let g = gid.clone();
                Task::perform(ipc::delete_project(gid), move |r| Message::ProjectDone(Some(g.clone()), true, r))
            }
            Message::ProjectDone(removed_gid, leave, r) => match r {
                Err(e) => self.set_toast(e, 4),
                Ok(()) => {
                    if let Some(gid) = removed_gid {
                        self.projects.remove(&gid);
                        self.project_overviews.remove(&gid);
                        self.project_errors.remove(&gid);
                        self.project_overview_errors.remove(&gid);
                        self.sidebar.projects.retain(|p| p.gid != gid);
                        self.sidebar.favorites.retain(|p| p.gid != gid);
                        if self.local.starred.iter().any(|p| p.gid == gid) {
                            self.local.starred.retain(|p| p.gid != gid);
                            localstore::save(&self.local);
                        }
                    }
                    // 보관·삭제한 프로젝트 화면은 홈으로(웹과 같음), 사이드바는 다시 읽는다
                    let side = Task::perform(ipc::sidebar(self.workspace()), Message::SidebarLoaded);
                    if leave {
                        let toast_t = self.set_toast(if self.lang == i18n::Lang::Ko { "프로젝트를 처리했습니다" } else { "Project updated" }, 3);
                        return Task::batch([side, toast_t, self.navigate(Page::Home)]);
                    }
                    side
                }
            },
            Message::PaneMenu(open) => {
                self.pane_menu = open;
                Task::none()
            }
            Message::AttachFiles => {
                self.pane_menu = false;
                let Some(gid) = self.tab().pane.clone() else { return Task::none() };
                Task::perform(ipc::pick_files(), move |paths| Message::FilesPicked(gid.clone(), paths))
            }
            Message::FilesPicked(gid, paths) => {
                if !paths.is_empty() {
                    let ko = self.lang == i18n::Lang::Ko;
                    let msg = if ko { format!("파일 {}개 올리는 중…", paths.len()) } else { format!("Uploading {} file(s)…", paths.len()) };
                    let _ = self.set_toast(msg, 0);
                }
                Task::batch(paths.into_iter().map(|p| {
                    let g = gid.clone();
                    Task::perform(ipc::upload(gid.clone(), p), move |r| Message::Uploaded(g.clone(), r))
                }))
            }
            Message::FileDropped(path) => match self.tab().pane.clone() {
                // 웹: 패널에 파일을 끌어 놓으면 첨부
                Some(gid) => self.update(Message::FilesPicked(gid, vec![path.to_string_lossy().into_owned()])),
                None => Task::none(),
            },
            Message::Uploaded(gid, r) => match r {
                Ok(a) => {
                    self.clear_toast();
                    let thumb = (a.is_image() && !a.download_url.is_empty()).then(|| a.download_url.clone());
                    if let Some(d) = self.details.get_mut(&gid) {
                        d.attachments.push(a);
                    }
                    self.want_image(thumb.as_deref())
                }
                Err(e) => self.set_toast(e, 4),
            },
            Message::StoryHover(key, on) => {
                if on {
                    self.story_hover = Some(key);
                } else if self.story_hover.as_deref() == Some(key.as_str()) {
                    self.story_hover = None;
                }
                Task::none()
            }
            Message::StoryMenu(g) => {
                self.story_menu = g;
                Task::none()
            }
            Message::StoryLike(task, sg) => {
                let Some(st) = self.story_mut(&task, &sg) else { return Task::none() };
                let liked = !st.liked;
                st.liked = liked;
                st.num_likes = if liked { st.num_likes + 1 } else { st.num_likes.saturating_sub(1) };
                self.reaction_users.remove(&(sg.clone(), "👍".into()));
                self.reaction_loading.remove(&(sg.clone(), "👍".into()));
                let t = task.clone();
                Task::perform(ipc::patch_story(sg, task, serde_json::json!({ "liked": liked })), move |r| Message::StoryUpdated(t.clone(), r))
            }
            Message::StoryPin(task, sg, pin) => {
                self.story_menu = None;
                let Some(st) = self.story_mut(&task, &sg) else { return Task::none() };
                st.is_pinned = pin;
                let t = task.clone();
                Task::perform(ipc::patch_story(sg, task, serde_json::json!({ "is_pinned": pin })), move |r| Message::StoryUpdated(t.clone(), r))
            }
            Message::StoryCopyLink(url) => {
                self.story_menu = None;
                let toast_t = self.set_toast(url.clone(), 3);
                Task::batch([iced::clipboard::write(url), toast_t])
            }
            Message::StoryEditStart(task, sg) => {
                let pinned_copy = self.story_menu.as_deref().is_some_and(|k| k.starts_with("pin:"));
                self.story_menu = None;
                let Some(st) = self.details.get(&task).and_then(|d| d.stories.iter().find(|s| s.gid == sg)) else { return Task::none() };
                // 표·이미지처럼 표시 문법으로 되돌릴 수 없는 댓글만 손실 방지를 위해 브라우저에서 연다
                let Some(ed) = html::comment_markup(&st.html_text, &st.text, self.rich.get(&format!("story:{sg}")).map(|b| b.as_slice())) else {
                    let url = st.permalink_url.clone();
                    let msg = if self.lang == i18n::Lang::Ko {
                        "표·이미지 등 복잡한 서식이 포함된 댓글은 브라우저에서 수정합니다"
                    } else {
                        "Comments with tables or images open in browser to preserve formatting"
                    };
                    let toast_t = self.set_toast(msg, 3);
                    return Task::batch([self.update(Message::OpenUrl(url)), toast_t]);
                };
                self.story_edit = Some(StoryEdit {
                    task,
                    gid: sg,
                    orig: ed.text.clone(),
                    content: text_editor::Content::with_text(&ed.text),
                    mentions: ed.mentions,
                    images: Vec::new(),
                    plain_only: ed.plain_only,
                    pinned_copy,
                    preview: None,
                });
                iced::widget::operation::focus(pane::STORY_EDIT_ID)
            }
            Message::StoryEditAction(a) => {
                if let Some(e) = self.story_edit.as_mut() {
                    e.content.perform(a);
                }
                self.refresh_mention_for(MentionTarget::StoryEdit)
            }
            Message::StoryEditCancel => {
                self.story_edit = None;
                if self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::StoryEdit) {
                    self.mention = None;
                }
                Task::none()
            }
            Message::StoryEditSave => {
                if self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::StoryEdit) {
                    self.mention = None;
                }
                let Some(e) = self.story_edit.take() else { return Task::none() };
                let text = e.content.text().trim().to_string();
                if text.is_empty() && e.images.is_empty() {
                    self.story_edit = Some(e);
                    return Task::none();
                }
                if text == e.orig.trim() && e.images.is_empty() {
                    return Task::none();
                }
                let img_gids: Vec<String> = e.images.iter().map(|i| i.gid.clone()).collect();
                let html = if e.plain_only && img_gids.is_empty() {
                    None
                } else {
                    fmt::to_html_with_images(&text, &e.mentions, &img_gids)
                };
                match &html {
                    Some(h) => {
                        self.insert_rich(format!("story:{}", e.gid), html::parse(h));
                    }
                    None => {
                        self.rich.remove(&format!("story:{}", e.gid));
                    }
                }
                if let Some(st) = self.story_mut(&e.task, &e.gid) {
                    st.text = text.clone();
                    st.html_text = html.clone().unwrap_or_default();
                    st.is_edited = true;
                }
                self.pending_story_edit = Some(PendingStoryEdit {
                    task: e.task.clone(),
                    gid: e.gid.clone(),
                    orig: e.orig,
                    edited: text.clone(),
                    mentions: e.mentions,
                    images: e.images,
                    plain_only: e.plain_only,
                    pinned_copy: e.pinned_copy,
                });
                let body = match html {
                    Some(h) => serde_json::json!({ "html_text": h }),
                    None => serde_json::json!({ "text": text }),
                };
                let t = e.task.clone();
                Task::perform(ipc::patch_story(e.gid, e.task, body), move |r| Message::StoryUpdated(t.clone(), r))
            }
            Message::StoryReplyStart(task, sg) => {
                self.story_menu = None;
                let Some(d) = self.details.get(&task) else { return Task::none() };
                let Some(st) = d.stories.iter().find(|s| s.gid == sg) else { return Task::none() };
                // 대댓글에서 Reply 를 누르면 1단계 중첩 규칙에 따라 부모 댓글 스레드에 답글을 단다
                let target = st
                    .anchor_gid
                    .as_deref()
                    .filter(|a| !a.is_empty() && st.comment_gid.as_deref() != Some(*a))
                    .and_then(|a| d.stories.iter().find(|p| p.kind == "comment" && p.comment_gid.as_deref() == Some(a)))
                    .unwrap_or(st);
                let Some(comment_gid) = target.comment_gid.as_deref().filter(|s| !s.is_empty()).map(str::to_string) else {
                    let url = target.permalink_url.clone();
                    return self.update(Message::OpenUrl(url));
                };
                let parent_story_gid = target.gid.clone();
                self.expanded_threads.insert(comment_gid.clone());
                self.story_edit = None;
                if !self.story_reply.as_ref().is_some_and(|r| r.task == task && r.parent_story_gid == parent_story_gid) {
                    self.story_reply = Some(StoryReply {
                        task,
                        parent_story_gid,
                        parent_comment_gid: comment_gid,
                        content: text_editor::Content::new(),
                        mentions: Vec::new(),
                        images: Vec::new(),
                        preview: None,
                    });
                }
                iced::widget::operation::focus(pane::STORY_REPLY_ID)
            }
            Message::StoryReplyAction(a) => {
                if let Some(r) = self.story_reply.as_mut() {
                    r.content.perform(a);
                }
                self.refresh_mention_for(MentionTarget::StoryReply)
            }
            Message::StoryReplyCancel => {
                self.story_reply = None;
                if self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::StoryReply) {
                    self.mention = None;
                }
                Task::none()
            }
            Message::StoryReplySubmit => {
                if self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::StoryReply) {
                    self.mention = None;
                }
                let Some(r) = self.story_reply.take() else { return Task::none() };
                let text = r.content.text().trim().to_string();
                if text.is_empty() && r.images.is_empty() {
                    self.story_reply = Some(r);
                    return Task::none();
                }
                let img_gids: Vec<String> = r.images.iter().map(|i| i.gid.clone()).collect();
                let html = fmt::to_html_with_images(&text, &r.mentions, &img_gids);
                let g = r.task.clone();
                let parent_comment = r.parent_comment_gid.clone();
                let pc_msg = parent_comment.clone();
                self.pending_reply = Some(PendingReply {
                    task: g.clone(),
                    parent_story_gid: r.parent_story_gid,
                    parent_comment_gid: r.parent_comment_gid,
                    text: text.clone(),
                    mentions: r.mentions,
                    images: r.images,
                });
                Task::perform(ipc::add_comment(g.clone(), text, html, Some(parent_comment)), move |res| Message::CommentAdded(g.clone(), Some(pc_msg), res))
            }
            Message::StoryDelete(task, sg) => {
                self.story_menu = None;
                if self.story_reply.as_ref().is_some_and(|r| r.task == task && r.parent_story_gid == sg) {
                    self.story_reply = None;
                }
                // 앞서 미뤄 둔 삭제가 있으면 지금 보낸다
                let earlier = match self.pending_delete.as_ref() {
                    Some(p) => self.update(Message::StoryDeleteCommit(p.story.gid.clone())),
                    None => Task::none(),
                };
                let Some(d) = self.details.get_mut(&task) else { return earlier };
                let Some(index) = d.stories.iter().position(|s| s.gid == sg) else { return earlier };
                let story = d.stories.remove(index);
                self.pending_delete = Some(PendingDelete { task, index, story });
                let toast_t = self.set_toast(story_deleted_msg(self.lang), 0);
                Task::batch([
                    earlier,
                    toast_t,
                    Task::perform(async { tokio::time::sleep(Duration::from_secs(STORY_UNDO_SECS)).await }, move |_| Message::StoryDeleteCommit(sg.clone())),
                ])
            }
            Message::StoryDeleteUndo => {
                if let Some(p) = self.pending_delete.take()
                    && let Some(d) = self.details.get_mut(&p.task)
                    && !d.stories.iter().any(|s| s.gid == p.story.gid)
                {
                    let i = p.index.min(d.stories.len());
                    d.stories.insert(i, p.story);
                }
                self.clear_toast();
                Task::none()
            }
            Message::StoryDeleteCommit(sg) => {
                let Some(p) = self.pending_delete.take_if(|p| p.story.gid == sg) else { return Task::none() };
                if self.toast.as_deref() == Some(story_deleted_msg(self.lang)) {
                    self.clear_toast();
                }
                self.rich.remove(&format!("story:{sg}"));
                let t = p.task.clone();
                Task::perform(ipc::delete_story(sg, p.task), move |r| Message::StoryDeleted(t.clone(), r))
            }
            Message::StoryUpdated(task, r) => match r {
                Ok(mut st) => {
                    if self.pending_story_edit.as_ref().is_some_and(|p| p.task == task && p.gid == st.gid) {
                        self.pending_story_edit = None;
                    }
                    if story_is_rich(&st.html_text) {
                        self.insert_rich(format!("story:{}", st.gid), html::parse(&st.html_text));
                    } else {
                        self.rich.remove(&format!("story:{}", st.gid));
                    }
                    let me_photo = self.me.as_ref().map(|m| (m.gid.clone(), m.photo.clone()));
                    if let Some(old) = self.story_mut(&task, &st.gid) {
                        // PUT /stories 응답에 스레드 메타가 비어 와도 기존 소속을 유지한다
                        if st.anchor_gid.as_deref().is_none_or(|a| a.trim().is_empty()) {
                            st.anchor_gid = old.anchor_gid.clone();
                        }
                        if st.comment_gid.as_deref().is_none_or(|c| c.trim().is_empty()) {
                            st.comment_gid = old.comment_gid.clone();
                        }
                        if let Some(u) = st.created_by.as_mut()
                            && u.photo.is_none()
                        {
                            if let Some(prev) = old.created_by.as_ref().filter(|p| p.gid == u.gid)
                                && prev.photo.is_some()
                            {
                                u.photo = prev.photo.clone();
                            } else if let Some((_, p)) = me_photo.as_ref().filter(|(g, _)| g == &u.gid) {
                                u.photo = p.clone();
                            }
                        }
                        let photo = st.created_by.as_ref().and_then(|u| u.photo.clone());
                        *old = st;
                        self.want_image(photo.as_deref())
                    } else {
                        Task::none()
                    }
                }
                Err(e) => {
                    if let Some(p) = self.pending_story_edit.take().filter(|p| p.task == task)
                        && self.story_edit.is_none()
                    {
                        self.story_edit = Some(StoryEdit {
                            task: p.task,
                            gid: p.gid,
                            orig: p.orig,
                            content: text_editor::Content::with_text(&p.edited),
                            mentions: p.mentions,
                            images: p.images,
                            plain_only: p.plain_only,
                            pinned_copy: p.pinned_copy,
                            preview: None,
                        });
                    }
                    let toast_t = self.set_toast(e, 4);
                    Task::batch([toast_t, self.load_task(task)])
                }
            },
            Message::StoryDeleted(task, r) => match r {
                Ok(()) => Task::none(),
                Err(e) => {
                    let toast_t = self.set_toast(e, 4);
                    Task::batch([toast_t, self.load_task(task)])
                }
            },
            Message::DeleteAttachment(task, att) => {
                if let Some(d) = self.details.get_mut(&task) {
                    d.attachments.retain(|a| a.gid != att);
                }
                let t = task.clone();
                Task::perform(ipc::delete_attachment(att, task), move |r| Message::AttachmentDeleted(t.clone(), r))
            }
            Message::AttachmentDeleted(task, r) => match r {
                Ok(()) => Task::none(),
                Err(e) => {
                    let toast_t = self.set_toast(e, 4);
                    Task::batch([toast_t, self.load_task(task)])
                }
            },
            Message::OpenAttachment(gid, name, view_url) => {
                let fallback = view_url.clone();
                let ko = self.lang == i18n::Lang::Ko;
                let msg = if ko { format!("\"{name}\" 내려받는 중…") } else { format!("Downloading \"{name}\"…") };
                let toast_t = self.set_toast(msg, 0);
                let fetch = Task::perform(
                    async move {
                        let (hdr_name, bytes) = ipc::attachment_file(gid.clone()).await?;
                        let final_name = if hdr_name.is_empty() { name } else { hdr_name };
                        if ipc::is_executable_attachment(&final_name) {
                            return Err("executable attachment opens in browser".into());
                        }
                        ipc::save_attachment_cache(&gid, &final_name, &bytes).await
                    },
                    move |r| Message::AttachmentOpened(fallback.clone(), r),
                );
                Task::batch([toast_t, fetch])
            }
            Message::AttachmentOpened(view_url, r) => match r {
                Ok(path) => {
                    self.clear_toast();
                    #[cfg(not(test))]
                    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
                    #[cfg(test)]
                    let _ = path;
                    Task::none()
                }
                Err(_) => {
                    let msg = if self.lang == i18n::Lang::Ko {
                        "앱에서 열 수 없어 브라우저에서 열었습니다"
                    } else {
                        "Opened attachment in browser"
                    };
                    let toast_t = self.set_toast(msg, 3);
                    Task::batch([toast_t, self.update(Message::OpenUrl(view_url))])
                }
            },
            Message::StopNotifications(task) => {
                self.story_menu = None;
                let Some(me) = self.me.as_ref().map(|m| m.gid.clone()).filter(|g| !g.is_empty()) else {
                    return Task::none();
                };
                if let Some(d) = self.details.get_mut(&task) {
                    d.row.followers.retain(|f| f.gid != me);
                }
                let msg = if self.lang == i18n::Lang::Ko {
                    "이 작업의 알림을 껐습니다"
                } else {
                    "Stopped notifications for this task"
                };
                let toast_t = self.set_toast(msg, 3);
                let g = task.clone();
                Task::batch([toast_t, Task::perform(ipc::task_rel_remove(task, "followers", me), move |r| Message::PatchedReload(g.clone(), r))])
            }
            Message::OpenNotification(task) => {
                let ws = self.workspace();
                let mut gids: Vec<String> = Vec::new();
                if let Some(items) = self.inbox.as_mut() {
                    for n in items.iter_mut().filter(|n| !n.is_read && n.work_objects.first().is_some_and(|o| o.gid == task)) {
                        n.is_read = true;
                        gids.push(n.gid.clone());
                    }
                }
                gids.truncate(50);
                let open = self.update(Message::OpenTask(task));
                if gids.is_empty() {
                    return open;
                }
                Task::batch([open, self.sync_tray(), Task::perform(ipc::inbox_read(ws, gids, false), Message::InboxReadDone)])
            }
            Message::InboxReadDone(r) => match r {
                Ok(()) => Task::none(),
                Err(e) => self.set_toast(e, 4),
            },
            Message::HomeMenu(m) => {
                self.home_menu = m;
                Task::none()
            }
            Message::HomeProjStarred(v) => {
                self.home_proj_starred = v;
                self.home_menu = None;
                Task::none()
            }
            Message::HomeSize(i, half) => {
                if let Some(x) = self.home_half.get_mut(i) {
                    *x = half;
                }
                self.local.home_half = Some(self.home_half);
                self.save_local();
                self.home_menu = None;
                Task::none()
            }
            Message::AssignedLoaded(r) => {
                let photos: Vec<Option<String>> = r.as_ref().map(|v| v.iter().map(|t| t.assignee.as_ref().and_then(|a| a.photo.clone())).collect()).unwrap_or_default();
                self.assigned = Some(r);
                self.want_images(photos.iter().map(|x| x.as_deref()))
            }
            Message::AssignedTab(i) => {
                self.assigned_tab = i;
                Task::none()
            }
            Message::TimelineShift(dir) => {
                self.timeline_start = calendar::timeline_shift(self.timeline_start, dir);
                Task::none()
            }
            Message::CalMonth(dir) => {
                self.calendar_month = calendar::shift(self.calendar_month, dir);
                Task::none()
            }
            Message::HomeTab(i) => {
                self.home_tab = i;
                Task::none()
            }
            Message::MoveSidebar(gid, dir) => {
                self.shell_menu = None;
                let visible: Vec<String> = self.local.ordered(&self.sidebar.projects, |p| p.gid.as_str()).into_iter().map(|p| p.gid.clone()).collect();
                self.local.move_in(&visible, &gid, dir);
                self.save_local();
                Task::none()
            }
            Message::ToggleLocalStar(p) => {
                self.shell_menu = None;
                self.local.toggle_star(&p);
                self.save_local();
                Task::none()
            }
            Message::ArchiveCard(_) | Message::BookmarkCard(_) => {
                let (archive, task) = match msg {
                    Message::ArchiveCard(t) => (true, t),
                    Message::BookmarkCard(t) => (false, t),
                    _ => unreachable!(),
                };
                let gids: Vec<String> = self.inbox.iter().flatten().filter(|n| n.work_objects.first().is_some_and(|o| o.gid == task)).map(|n| n.gid.clone()).collect();
                let list = if archive { &mut self.local.archived } else { &mut self.local.bookmarks };
                // 하나라도 없으면 모두 넣고, 모두 있으면 모두 뺀다(카드 단위)
                let all_in = gids.iter().all(|g| list.contains(g));
                for g in &gids {
                    let has = list.contains(g);
                    if all_in == has {
                        localstore::Local::toggle(list, g);
                    }
                }
                self.save_local();
                Task::none()
            }
            Message::InboxLocalTab(t) => {
                self.inbox_view.local_tab = t;
                if t.is_some() {
                    self.inbox_view.mentioned_tab = false;
                }
                Task::none()
            }
            Message::CountsLoaded(r) => {
                if let Ok(m) = r {
                    let covers: Vec<Option<String>> = m.values().filter(|c| !c.cover_image.is_empty()).map(|c| Some(c.cover_image.clone())).collect();
                    self.counts.extend(m);
                    return self.want_images(covers.iter().map(|u| u.as_deref()));
                }
                Task::none()
            }
            Message::TrayReady(h) => {
                self.tray = Some(h);
                self.tray_online = true;
                self.sync_tray()
            }
            Message::NotifyReady(h) => {
                self.notifier = Some(h);
                Task::none()
            }
            Message::NotifyActivated(action) => {
                let focus = self.focus_window();
                match action {
                    notify::Action::Inbox => Task::batch([focus, self.navigate(Page::Inbox)]),
                    notify::Action::Project { gid, name } => Task::batch([focus, self.navigate(Page::Project { gid, name })]),
                    notify::Action::Task { task_gid, story_gid } => {
                        let nav = if self.tab().page == Page::Inbox { Task::none() } else { self.navigate(Page::Inbox) };
                        let open = self.update(Message::OpenNotification(task_gid));
                        self.highlighted_comment = story_gid;
                        Task::batch([focus, nav, open])
                    }
                }
            }
            Message::Tray(e) => match e {
                // 창을 앞으로(최소화돼 있으면 되살림 + Hyprland 포커스). 트레이에 숨어 있었으면 창을 다시 연다
                tray::Event::Open => self.focus_window(),
                tray::Event::Inbox => {
                    let focus = self.focus_window();
                    Task::batch([focus, self.navigate(Page::Inbox)])
                }
                tray::Event::NewTask => {
                    let focus = self.focus_window();
                    self.pending_create = true;
                    Task::batch([focus, self.navigate(Page::MyTasks)])
                }
                tray::Event::Quit => self.update(Message::Quit),
                tray::Event::Offline => {
                    self.tray_online = false;
                    Task::none()
                }
                tray::Event::Online => {
                    self.tray_online = true;
                    Task::none()
                }
            },
            Message::InboxMenu(m) => {
                self.inbox_view.menu = m;
                Task::none()
            }
            Message::InboxFilter(f) => {
                let fs = &mut self.inbox_view.filters;
                match fs.iter().position(|x| *x == f) {
                    Some(i) => {
                        fs.remove(i);
                    }
                    None => fs.push(f),
                }
                Task::none()
            }
            Message::InboxClearFilters => {
                self.inbox_view.filters.clear();
                Task::none()
            }
            Message::InboxSort(oldest) => {
                self.inbox_view.oldest = oldest;
                self.inbox_view.menu = None;
                Task::none()
            }
            Message::InboxDensity(compact) => {
                self.inbox_view.compact = compact;
                self.inbox_view.menu = None;
                Task::none()
            }
            Message::InboxExpand(e) => {
                self.inbox_view.expand = e;
                self.inbox_view.menu = None;
                Task::none()
            }
            Message::InboxTab(m) => {
                self.inbox_view.mentioned_tab = m;
                self.inbox_view.local_tab = None;
                Task::none()
            }
            Message::ActivityTab(all) => {
                self.activity_all = all;
                Task::none()
            }
            Message::ActivityOrder(oldest) => {
                self.activity_oldest = oldest;
                Task::none()
            }
            Message::OpenPanePicker(kind) => {
                self.pane_menu = false;
                if self.tab().pane.is_none() {
                    return Task::none();
                }
                self.pane_picker = Some(PanePicker { kind, query: String::new(), results: None, selected: 0, seq: 0, results_seq: 0, submit_pending: false });
                Task::batch([self.fetch_pane_picker(false), iced::widget::operation::focus(pane::PICKER_ID)])
            }
            Message::PanePickerQuery(q) => {
                if let Some(p) = self.pane_picker.as_mut() {
                    p.query = q;
                    p.selected = 0;
                    p.submit_pending = false;
                }
                self.fetch_pane_picker(true)
            }
            Message::PanePickerSubmit => {
                // 조회 중(보이는 목록은 이전 검색어의 것)이면 지금 고르지 않고, 결과가 오면 고른다 —
                // 옛 목록의 첫 항목이 붙거나 이미 있는 태그를 또 만들지 않게
                if let Some(p) = self.pane_picker.as_mut()
                    && p.results_seq != p.seq
                {
                    p.submit_pending = true;
                    return Task::none();
                }
                let picked = self.tab().pane.as_deref()
                    .and_then(|g| self.details.get(g))
                    .and_then(|d| {
                        let p = self.pane_picker.as_ref()?;
                        let msgs = pane::pane_picker_messages(d, p);
                        if msgs.is_empty() { None } else { Some(msgs[p.selected.min(msgs.len() - 1)].clone()) }
                    });
                match picked {
                    Some(msg) => self.update(msg),
                    None => Task::none(),
                }
            }
            Message::PanePickerResults(seq, r) => {
                if let Some(p) = self.pane_picker.as_mut()
                    && p.seq == seq
                {
                    p.results_seq = seq;
                    let submit = std::mem::take(&mut p.submit_pending);
                    let Ok(t) = r else {
                        // 조회 실패: 이전 검색어의 목록을 지금 것처럼 두지 않는다
                        p.results = None;
                        return Task::none();
                    };
                    let photos: Vec<Option<String>> = t.users.iter().map(|u| u.photo.clone()).collect();
                    p.results = Some(t);
                    p.selected = 0;
                    let imgs = self.want_images(photos.iter().map(|x| x.as_deref()));
                    if submit {
                        return Task::batch([imgs, self.update(Message::PanePickerSubmit)]);
                    }
                    return imgs;
                }
                Task::none()
            }
            Message::ClosePanePicker => {
                self.pane_picker = None;
                Task::none()
            }
            Message::PanePick(kind, other) => {
                self.pane_picker = None;
                let Some(gid) = self.tab().pane.clone() else { return Task::none() };
                let g = gid.clone();
                Task::perform(ipc::task_rel_add(gid, kind.rel(), other), move |r| Message::PatchedReload(g.clone(), r))
            }
            Message::RemoveRel(kind, other) => {
                let Some(gid) = self.tab().pane.clone() else { return Task::none() };
                let g = gid.clone();
                Task::perform(ipc::task_rel_remove(gid, kind.rel(), other), move |r| Message::PatchedReload(g.clone(), r))
            }
            Message::PaneSectionMenu(p) => {
                self.pane_section_menu = p.clone();
                // 섹션 목록이 없으면 그 프로젝트를 읽는다(캐시)
                match p.filter(|g| g != "my" && !self.projects.contains_key(g)) {
                    Some(g) => Task::perform(ipc::project(g.clone()), move |r| Message::ProjectLoaded(g.clone(), r)),
                    None => Task::none(),
                }
            }
            Message::PaneMoveSection(task, section) => {
                self.pane_section_menu = None;
                self.row_section_menu = None;
                let t = task.clone();
                Task::perform(ipc::move_task(task, section, None, None), move |r| Message::RelDone(t.clone(), r))
            }
            Message::RelDone(gid, r) => {
                let toast_t = match r {
                    Ok(()) => Task::none(),
                    Err(e) => self.set_toast(e, 4),
                };
                Task::batch([toast_t, self.load_task(gid), self.load_page()])
            }
            Message::Convert(gid, kind) => {
                self.pane_menu = false;
                let gg = gid.clone();
                Task::perform(ipc::patch_task(gid, ipc::TaskPatch { resource_subtype: Some(kind.into()), ..Default::default() }), move |r| Message::PatchedReload(gg.clone(), r))
            }
            Message::SetApproval(gid, status) => {
                if let Some(d) = self.details.get_mut(&gid) {
                    d.approval_status = status.into();
                }
                let gg = gid.clone();
                Task::perform(ipc::patch_task(gid, ipc::TaskPatch { approval_status: Some(status.into()), ..Default::default() }), move |r| Message::Patched(gg.clone(), r))
            }
            Message::PatchedReload(gid, r) => {
                let t = self.update(Message::Patched(gid, r));
                Task::batch([t, self.load_page()])
            }
            Message::StartSubtask => {
                self.pane_menu = false;
                if self.tab().pane.is_none() {
                    return Task::none();
                }
                self.subtask_input = Some(String::new());
                iced::widget::operation::focus(pane::SUBTASK_INPUT_ID)
            }
            Message::SubtaskEdited(v) => {
                if let Some(x) = self.subtask_input.as_mut() {
                    *x = v;
                }
                Task::none()
            }
            Message::SubtaskSubmit => {
                let Some(parent) = self.tab().pane.clone() else { return Task::none() };
                let name = self.subtask_input.as_deref().unwrap_or("").trim().to_string();
                if name.is_empty() {
                    self.subtask_input = None;
                    return Task::none();
                }
                // 웹: Enter 후 다음 하위 작업 입력 줄이 이어진다
                self.subtask_input = Some(String::new());
                let p = parent.clone();
                Task::perform(ipc::create_subtask(parent, name), move |r| Message::SubtaskCreated(p.clone(), r))
            }
            Message::SubtaskCreated(parent, r) => match r {
                Ok(row) => {
                    if let Some(d) = self.details.get_mut(&parent) {
                        d.subtasks.push(row);
                        d.row.num_subtasks += 1;
                    }
                    if let Some(t) = self.find_row_mut(&parent) {
                        t.num_subtasks += 1;
                    }
                    Task::none()
                }
                Err(e) => self.set_toast(e, 4),
            },
            Message::StartAddTop(section) => {
                // 웹 섹션 머리글 "+": 그 섹션 맨 위에 입력 줄
                self.add_subtype = None;
                self.adding_top = true;
                self.adding_after = None;
                self.adding = Some((section, String::new()));
                iced::widget::operation::focus(list::ADD_INPUT_ID)
            }
            Message::StartAdd(section) => {
                self.adding_top = false;
                self.adding_after = None;
                self.adding = Some((section, String::new()));
                iced::widget::operation::focus(list::ADD_INPUT_ID)
            }
            Message::Create => {
                self.shell_menu = None;
                let first = match &self.tab().page {
                    Page::MyTasks => self.my_tasks.as_ref().map(|l| l.sections.first().map(|s| s.gid.clone()).unwrap_or_else(|| list::NO_SECTION.into())),
                    Page::Project { gid, .. } => self.projects.get(gid).map(|l| l.sections.first().map(|s| s.gid.clone()).unwrap_or_else(|| list::NO_SECTION.into())),
                    _ => None,
                };
                match first {
                    Some(section) => {
                        self.adding_top = true;
                        self.adding = Some((section, String::new()));
                        iced::widget::operation::focus(list::ADD_INPUT_ID)
                    }
                    None => {
                        self.pending_create = true;
                        self.navigate(Page::MyTasks)
                    }
                }
            }
            Message::Select(gid) => {
                self.tab_mut().selected = Some(gid);
                Task::none()
            }
            Message::Hover(g) => {
                if self.dragging.is_some()
                    && let Some(t) = g.clone()
                {
                    self.drag_over = Some(t);
                }
                self.hovered = g;
                Task::none()
            }
            Message::RowSectionMenu(g) => {
                self.row_section_menu = g;
                Task::none()
            }
            Message::ReactionHover(sg, emoji) => {
                let key = (sg.clone(), emoji.clone());
                if self.reaction_loading.contains(&key) {
                    return Task::none();
                }
                self.reaction_loading.insert(key);
                let s = sg.clone();
                let e = emoji.clone();
                Task::perform(ipc::get_story_reactions(sg, emoji), move |r| Message::ReactionUsersLoaded(s.clone(), e.clone(), r))
            }
            Message::ReactionUsersLoaded(sg, emoji, res) => {
                let key = (sg, emoji);
                self.reaction_loading.remove(&key);
                if let Ok(users) = res {
                    self.reaction_users.insert(key, users);
                }
                Task::none()
            }
            Message::TaskLikesHover(gid) => {
                if self.task_likes_loading.contains(&gid) {
                    return Task::none();
                }
                self.task_likes_loading.insert(gid.clone());
                let g = gid.clone();
                Task::perform(ipc::get_task_likes(gid), move |r| Message::TaskLikesLoaded(g.clone(), r))
            }
            Message::TaskLikesLoaded(gid, res) => {
                self.task_likes_loading.remove(&gid);
                if let Ok(users) = res {
                    self.task_likes.insert(gid, users);
                }
                Task::none()
            }
            Message::ExpandComments(task) => {
                self.comments_expanded.insert(task);
                Task::none()
            }
            Message::ToggleThread(key) => {
                if !self.expanded_threads.remove(&key) {
                    self.expanded_threads.insert(key);
                }
                Task::none()
            }
            Message::PaneFieldSearch(q) => {
                let opening = self.pane_field_query.is_none() && q.is_some();
                self.pane_field_query = q;
                if opening {
                    return iced::widget::operation::focus(crate::pane::FIELD_SEARCH_ID);
                }
                Task::none()
            }
            Message::TogglePaneProjFields => {
                self.pane_proj_collapsed = !self.pane_proj_collapsed;
                Task::none()
            }
            Message::TogglePaneInherited => {
                self.pane_inherited_collapsed = !self.pane_inherited_collapsed;
                Task::none()
            }
            Message::ToggleSubtaskSort => {
                self.subtask_sort_incomplete = !self.subtask_sort_incomplete;
                Task::none()
            }
            Message::PaneProjHover(k) => {
                self.pane_proj_hover = k;
                Task::none()
            }
            Message::PaneProjUnhover(k) => {
                if self.pane_proj_hover.as_deref() == Some(k.as_str()) {
                    self.pane_proj_hover = None;
                }
                Task::none()
            }
            Message::GripHover(d) => {
                self.grip_hover = d;
                Task::none()
            }
            Message::GripUnhover(d) => {
                if self.grip_hover == Some(d) {
                    self.grip_hover = None;
                }
                Task::none()
            }
            Message::HtmlLink(l) => match l {
                html::Link::Task(g) => self.update(Message::OpenTask(g)),
                html::Link::Project(g) => {
                    let name = self.sidebar.projects.iter().chain(self.sidebar.favorites.iter()).find(|p| p.gid == g).map(|p| p.name.clone()).unwrap_or_default();
                    self.navigate(Page::Project { gid: g, name })
                }
                html::Link::User(g) => {
                    let name = self.user_profiles.get(&g).map(|p| p.name.clone()).unwrap_or_default();
                    self.navigate(Page::Profile { gid: g, name })
                }
                html::Link::Story(_, u) | html::Link::Url(u) => match deeplink::parse(&u) {
                    deeplink::Target::InApp(route) => self.apply_deeplink(route, false),
                    deeplink::Target::External(ext) => self.update(Message::OpenUrl(ext)),
                },
            },
            Message::ResizeStart(d) => {
                self.resizing = Some(d);
                Task::none()
            }
            Message::ResizeMove(x) => {
                if let Some(d) = self.resizing {
                    let w = Some(shell::resized_width(self, d, x));
                    match d {
                        shell::Divider::Sidebar => self.local.sidebar_w = w,
                        shell::Divider::Pane => self.local.pane_w = w,
                    }
                }
                Task::none()
            }
            Message::ResizeEnd => {
                if self.resizing.take().is_some() {
                    self.save_local();
                }
                Task::none()
            }
            Message::ResizeReset(d) => {
                self.resizing = None;
                match d {
                    shell::Divider::Sidebar => self.local.sidebar_w = None,
                    shell::Divider::Pane => self.local.pane_w = None,
                }
                self.save_local();
                Task::none()
            }
            Message::ColResizeStart(target, start_w) => {
                self.col_resizing = Some(list::ColResize {
                    target,
                    start_x: None,
                    start_w,
                });
                Task::none()
            }
            Message::ColResizeMove(x) => {
                if let Some(r) = self.col_resizing.as_mut() {
                    let sx = *r.start_x.get_or_insert(x);
                    let new_w = list::clamp_col_width(&r.target, r.start_w + (x - sx));
                    let target = r.target.clone();
                    let key = self.list_key();
                    let mut o = self.view_opts();
                    o.set_width(&target, new_w);
                    self.views.insert(key, o);
                }
                Task::none()
            }
            Message::ColResizeEnd => {
                if self.col_resizing.take().is_some() && !cfg!(test) && shots::dir().is_none() {
                    viewopts::save(&self.views);
                }
                Task::none()
            }
            Message::ColResizeReset(target) => {
                self.col_resizing = None;
                let key = self.list_key();
                let mut o = self.view_opts();
                if o.reset_width(&target) {
                    self.views.insert(key, o);
                    if !cfg!(test) && shots::dir().is_none() {
                        viewopts::save(&self.views);
                    }
                }
                Task::none()
            }
            Message::DragStart(gid) => {
                self.dragging = Some(gid);
                self.drag_over = None;
                Task::none()
            }
            Message::DragOverSection(s) => {
                if self.dragging.is_some() {
                    self.drag_over = Some(format!("section:{s}"));
                }
                Task::none()
            }
            Message::DragEnd => {
                let (Some(d), over) = (self.dragging.take(), self.drag_over.take()) else { return Task::none() };
                match over {
                    // 움직이지 않고 놓으면 클릭(보드 카드)
                    None => {
                        if self.tab().mode == ListMode::Board {
                            return self.update(Message::OpenTask(d));
                        }
                        Task::none()
                    }
                    Some(t) if t == d => {
                        if self.tab().mode == ListMode::Board {
                            return self.update(Message::OpenTask(d));
                        }
                        Task::none()
                    }
                    Some(_) if !self.view_opts().custom_order() => {
                        if self.tab().mode == ListMode::Board {
                            return self.update(Message::OpenTask(d));
                        }
                        Task::none()
                    }
                    Some(t) => {
                        if let Some(section) = t.strip_prefix("section:") {
                            let first = self.current_list().and_then(|l| l.tasks.iter().find(|x| x.section_gid.as_deref() == Some(section) && x.gid != d)).map(|x| x.gid.clone());
                            return self.move_task(d, section.to_string(), first, None);
                        }
                        let order = self.visible_order();
                        let (di, ti) = (order.iter().position(|g| *g == d), order.iter().position(|g| *g == t));
                        let section = self.find_row(&t).and_then(|x| x.section_gid.clone()).unwrap_or_else(|| list::NO_SECTION.into());
                        match (di, ti) {
                            // 위로 끌면 대상 앞, 아래로 끌면 대상 뒤(웹 삽입선과 같다)
                            (Some(a), Some(b)) if a > b => self.move_task(d, section, Some(t), None),
                            _ => self.move_task(d, section, None, Some(t)),
                        }
                    }
                }
            }
            Message::StartRename(gid) => {
                let prev = Task::batch([self.commit_rename(false), self.commit_section_rename()]);
                let name = self.find_row(&gid).map(|t| t.name.clone()).unwrap_or_default();
                self.tab_mut().selected = Some(gid.clone());
                self.renaming = Some((gid, name));
                Task::batch([prev, iced::widget::operation::focus(list::RENAME_ID)])
            }
            Message::RenameEdited(v) => {
                if let Some(r) = self.renaming.as_mut() {
                    r.1 = v;
                }
                Task::none()
            }
            Message::RenameSubmit => self.commit_rename(true),
            Message::CheckRenameFocus => iced::widget::operation::is_focused(list::RENAME_ID).map(Message::RenameFocusChecked),
            Message::RenameFocusChecked(focused) => {
                if !focused && self.renaming.is_some() {
                    return self.commit_rename(false);
                }
                Task::none()
            }
            Message::MoveSelection(dir) => {
                let order = self.visible_order();
                if order.is_empty() {
                    return Task::none();
                }
                let cur = self.tab().selected.as_ref().and_then(|g| order.iter().position(|x| x == g));
                let next = match cur {
                    Some(i) => (i as i32 + dir).clamp(0, order.len() as i32 - 1) as usize,
                    None => 0,
                };
                let gid = order[next].clone();
                self.tab_mut().selected = Some(gid.clone());
                if self.tab().pane.is_some() {
                    self.update(Message::OpenTask(gid))
                } else {
                    Task::none()
                }
            }
            Message::AssignMe => match self.target_task() {
                Some(g) => {
                    let gg = g.clone();
                    Task::perform(ipc::patch_task(g, ipc::TaskPatch { assignee: Some("me".into()), ..Default::default() }), move |r| Message::Patched(gg.clone(), r))
                }
                None => Task::none(),
            },
            Message::ToggleLike => match self.target_task() {
                Some(g) => {
                    let liked = self.details.get(&g).map(|d| d.row.liked).or_else(|| self.find_row(&g).map(|t| t.liked)).unwrap_or(false);
                    let gg = g.clone();
                    Task::perform(ipc::patch_task(g, ipc::TaskPatch { liked: Some(!liked), ..Default::default() }), move |r| Message::Patched(gg.clone(), r))
                }
                None => Task::none(),
            },
            Message::DeleteSelected if self.multi.len() > 1 => {
                let targets = self.multi.clone();
                self.start_task_delete(targets)
            }
            Message::DeleteSelected => match self.target_task() {
                Some(g) => self.start_task_delete(vec![g]),
                None => Task::none(),
            },
            Message::TaskDeleteUndo => {
                let Some(p) = self.pending_task_delete.take() else { return Task::none() };
                for entry in p.entries.into_iter().rev() {
                    if let Some((idx, row)) = entry.my_tasks_pos
                        && let Some(l) = self.my_tasks.as_mut()
                        && !l.tasks.iter().any(|t| t.gid == row.gid)
                    {
                        let at = idx.min(l.tasks.len());
                        l.tasks.insert(at, row);
                    }
                    for (pgid, idx, row) in entry.project_positions {
                        if let Some(l) = self.projects.get_mut(&pgid)
                            && !l.tasks.iter().any(|t| t.gid == row.gid)
                        {
                            let at = idx.min(l.tasks.len());
                            l.tasks.insert(at, row);
                        }
                    }
                    if let Some((idx, row)) = entry.search_pos
                        && let Some(l) = self.search_page_tasks.as_mut()
                        && !l.tasks.iter().any(|t| t.gid == row.gid)
                    {
                        let at = idx.min(l.tasks.len());
                        l.tasks.insert(at, row);
                    }
                    if let Some(d) = entry.detail {
                        self.store_detail(entry.gid, d);
                    }
                }
                if let Some(pane_gid) = p.prev_pane {
                    self.tab_mut().pane = Some(pane_gid.clone());
                    if let Some(d) = self.details.get(&pane_gid).cloned() {
                        self.set_draft_from(&d);
                    }
                }
                self.tab_mut().selected = p.prev_selected;
                self.multi = p.prev_multi;
                self.clear_toast();
                Task::none()
            }
            Message::TaskDeleteCommit(id) => {
                if self.pending_task_delete.as_ref().is_some_and(|p| p.id == id) {
                    self.commit_pending_task_delete()
                } else {
                    Task::none()
                }
            }
            Message::Deleted(gid, r) => match r {
                Ok(()) => {
                    for l in self.my_tasks.iter_mut().chain(self.projects.values_mut()).chain(self.search_page_tasks.iter_mut()) {
                        l.tasks.retain(|t| t.gid != gid);
                    }
                    if self.tab().pane.as_deref() == Some(gid.as_str()) {
                        self.tab_mut().pane = None;
                        self.pane_fullscreen = false;
                        self.draft = None;
                    }
                    if self.tab().selected.as_deref() == Some(gid.as_str()) {
                        self.tab_mut().selected = None;
                    }
                    Task::none()
                }
                Err(e) => {
                    self.error = Some(e);
                    self.load_page()
                }
            },
            Message::FocusComment => iced::widget::operation::focus(pane::COMMENT_ID),
            Message::FocusDescription => iced::widget::operation::focus(pane::NOTES_ID),
            Message::TabKey(down) => {
                self.tab_down = down;
                Task::none()
            }
            Message::Minimize => window::latest().and_then(|id| window::minimize(id, true)),
            Message::MoveSelected { dir, across } => {
                // 정렬·다른 그룹 기준일 때는 순서를 바꿀 수 없다(웹과 같음)
                if !self.view_opts().custom_order() {
                    return Task::none();
                }
                let Some(gid) = self.tab().selected.clone() else { return Task::none() };
                let Some(list) = self.current_list() else { return Task::none() };
                let groups: Vec<(String, Vec<String>)> = list::grouped(self, list).into_iter().map(|(s, rows)| (s.gid.clone(), rows.into_iter().map(|t| t.gid.clone()).collect())).collect();
                let Some(si) = groups.iter().position(|(_, rows)| rows.contains(&gid)) else { return Task::none() };
                let rows = &groups[si].1;
                let ri = rows.iter().position(|g| *g == gid).unwrap_or(0);
                let (section, before, after) = if across {
                    let ti = si as i32 + dir;
                    if ti < 0 || ti as usize >= groups.len() {
                        return Task::none();
                    }
                    let target = &groups[ti as usize];
                    (target.0.clone(), target.1.first().cloned(), None)
                } else if dir < 0 {
                    if ri == 0 {
                        return Task::none();
                    }
                    (groups[si].0.clone(), Some(rows[ri - 1].clone()), None)
                } else {
                    if ri + 1 >= rows.len() {
                        return Task::none();
                    }
                    (groups[si].0.clone(), None, Some(rows[ri + 1].clone()))
                };
                self.move_task(gid, section, before, after)
            }
            Message::Modifiers(m) => {
                self.mods = m;
                Task::none()
            }
            Message::RowClick(gid) => {
                if self.mods.control() {
                    // 웹: Ctrl+클릭은 패널을 열지 않고 선택만 토글
                    if self.multi.is_empty()
                        && let Some(cur) = self.tab().selected.clone()
                        && cur != gid
                    {
                        self.multi.push(cur);
                    }
                    if let Some(i) = self.multi.iter().position(|g| *g == gid) {
                        self.multi.remove(i);
                    } else {
                        self.multi.push(gid.clone());
                    }
                    self.tab_mut().selected = Some(gid);
                    Task::none()
                } else if self.mods.shift() {
                    let order = self.visible_order();
                    let anchor = self.tab().selected.clone().and_then(|a| order.iter().position(|g| *g == a));
                    if let (Some(a), Some(b)) = (anchor, order.iter().position(|g| *g == gid)) {
                        let (lo, hi) = (a.min(b), a.max(b));
                        self.multi = order[lo..=hi].to_vec();
                    }
                    Task::none()
                } else {
                    self.multi.clear();
                    self.update(Message::OpenTask(gid))
                }
            }
            Message::OpenContextMenu(gid) => {
                let prev = Task::batch([self.commit_rename(false), self.commit_section_rename()]);
                self.tab_mut().selected = Some(gid.clone());
                self.context_menu = Some(gid);
                prev
            }
            Message::CloseContextMenu => {
                self.context_menu = None;
                Task::none()
            }
            Message::CtxDuplicate(gid) => {
                self.context_menu = None;
                let name = self.find_row(&gid).map(|t| t.name.clone()).or_else(|| self.details.get(&gid).map(|d| d.row.name.clone())).unwrap_or_default();
                let prefix = if self.lang == i18n::Lang::Ko { "복제본: " } else { "Duplicate of " };
                self.dup = Some(ctxmenu::DupDialog { gid, name: format!("{prefix}{name}"), include: ctxmenu::DUP_INCLUDE.map(|x| x.3), busy: false });
                Task::batch([iced::widget::operation::focus(ctxmenu::DUP_NAME_ID), iced::widget::operation::select_all(ctxmenu::DUP_NAME_ID)])
            }
            Message::CtxNewTab(gid) => {
                self.context_menu = None;
                let page = self.tab().page.clone();
                let flush = self.flush_draft();
                let mut tab = Tab::new(page);
                tab.pane = Some(gid.clone());
                tab.selected = Some(gid);
                self.tabs.insert(self.active + 1, tab);
                self.active += 1;
                Task::batch([flush, self.after_tab_switch()])
            }
            Message::CtxCopyLink(gid) => {
                self.context_menu = None;
                let url = self.details.get(&gid).map(|d| d.permalink_url.clone()).filter(|u| !u.is_empty()).unwrap_or_else(|| format!("https://app.asana.com/0/0/{gid}/f"));
                let toast_t = self.set_toast(url.clone(), 3);
                Task::batch([iced::clipboard::write(url), toast_t])
            }
            Message::CtxDelete(gid) => {
                self.context_menu = None;
                self.start_task_delete(vec![gid])
            }
            Message::DupName(v) => {
                if let Some(d) = self.dup.as_mut() {
                    d.name = v;
                }
                Task::none()
            }
            Message::DupToggle(i) => {
                if let Some(d) = self.dup.as_mut()
                    && i < d.include.len()
                {
                    d.include[i] = !d.include[i];
                }
                Task::none()
            }
            Message::DupClose => {
                self.dup = None;
                Task::none()
            }
            Message::DupSubmit => {
                let Some(d) = self.dup.as_mut() else { return Task::none() };
                if d.busy || d.name.trim().is_empty() {
                    return Task::none();
                }
                d.busy = true;
                let include: Vec<&'static str> = ctxmenu::DUP_INCLUDE.iter().zip(d.include).filter(|(_, on)| *on).map(|(x, _)| x.2).collect();
                let (gid, name) = (d.gid.clone(), d.name.trim().to_string());
                let g = gid.clone();
                Task::perform(ipc::duplicate_task(gid, name, include), move |r| Message::Duplicated(g.clone(), r))
            }
            Message::Duplicated(orig, r) => {
                self.dup = None;
                match r {
                    Ok(row) => {
                        let page = self.tab().page.clone();
                        let list = match &page {
                            Page::Project { gid, .. } => self.projects.get_mut(gid),
                            _ => self.my_tasks.as_mut(),
                        };
                        if let Some(l) = list {
                            let at = l.tasks.iter().position(|t| t.gid == orig).map(|i| i + 1).unwrap_or(0);
                            l.tasks.insert(at, row);
                        }
                        self.set_toast(self.s.created_task, 4)
                    }
                    Err(e) => {
                        self.error = Some(e);
                        Task::none()
                    }
                }
            }
            Message::ClearMulti => {
                self.multi.clear();
                Task::none()
            }
            Message::BulkAssignee => match self.multi.first().cloned() {
                Some(g) => {
                    self.assignee_picker = Some(AssigneePicker { gid: g, ..Default::default() });
                    Task::batch([self.fetch_assignees(false), iced::widget::operation::focus(pane::ASSIGNEE_ID)])
                }
                None => Task::none(),
            },
            Message::BulkDue => match self.multi.first().cloned() {
                Some(g) => self.update(Message::OpenDuePicker(g, picker::Anchor::Bulk)),
                None => Task::none(),
            },
            Message::ToggleSubtasks(gid) => {
                if !self.expanded.remove(&gid) {
                    self.expanded.insert(gid.clone());
                    if !self.details.contains_key(&gid) {
                        return self.load_task(gid);
                    }
                }
                Task::none()
            }
            Message::MoveToSection(n) => {
                let Some(gid) = self.tab().selected.clone() else { return Task::none() };
                let Some(list) = self.my_tasks.as_ref() else { return Task::none() };
                let Some(section) = list.sections.get(n).map(|s| s.gid.clone()) else { return Task::none() };
                let first = list.tasks.iter().find(|t| t.section_gid.as_deref() == Some(section.as_str()) && t.gid != gid).map(|t| t.gid.clone());
                self.move_task(gid, section, first, None)
            }
            Message::Moved(r) => {
                if let Err(e) = r {
                    self.error = Some(e);
                }
                // 서버 순서와 맞추기
                self.load_page()
            }
            Message::OpenAssigneePicker(gid) => {
                if self.tab().pane.as_deref() != Some(gid.as_str()) {
                    let open = self.update(Message::OpenTask(gid.clone()));
                    self.assignee_picker = Some(AssigneePicker { gid, ..Default::default() });
                    return Task::batch([open, self.fetch_assignees(false), iced::widget::operation::focus(pane::ASSIGNEE_ID)]);
                }
                self.assignee_picker = Some(AssigneePicker { gid, ..Default::default() });
                Task::batch([self.fetch_assignees(false), iced::widget::operation::focus(pane::ASSIGNEE_ID)])
            }
            Message::AssigneeQuery(q) => {
                if let Some(p) = self.assignee_picker.as_mut() {
                    p.query = q;
                    p.selected = 0;
                    p.submit_pending = false;
                }
                self.fetch_assignees(true)
            }
            Message::AssigneeSubmit => {
                // 조회 중(보이는 목록은 이전 검색어의 것)이면 지금 고르지 않고, 결과가 오면 고른다 —
                // 옛 목록의 첫 사람이 담당자가 되지 않게
                if let Some(p) = self.assignee_picker.as_mut()
                    && p.results_seq != p.seq
                {
                    p.submit_pending = true;
                    return Task::none();
                }
                let picked = self.assignee_picker.as_ref().and_then(|p| {
                    let users = p.results.as_ref()?;
                    let count = users.len().min(8);
                    if count == 0 {
                        return None;
                    }
                    let u = &users[p.selected.min(count - 1)];
                    Some((p.gid.clone(), ipc::UserRef { gid: u.gid.clone(), name: u.name.clone(), photo: u.photo.clone() }))
                });
                match picked {
                    Some((gid, user)) => self.update(Message::PickAssignee(gid, Some(user))),
                    None => Task::none(),
                }
            }
            Message::AssigneeResults(seq, r) => {
                if let Some(p) = self.assignee_picker.as_mut()
                    && p.seq == seq
                {
                    p.results_seq = seq;
                    let submit = std::mem::take(&mut p.submit_pending);
                    let Ok(t) = r else {
                        // 조회 실패: 이전 검색어의 목록을 지금 것처럼 두지 않는다
                        p.results = None;
                        return Task::none();
                    };
                    let mut users = t.users;
                    // 웹: 검색어가 비면 나를 맨 앞에
                    if p.query.trim().is_empty()
                        && let Some(me) = self.me.as_ref()
                        && !users.iter().any(|u| u.gid == me.gid)
                    {
                        users.insert(0, ipc::TypeaheadUser { gid: me.gid.clone(), name: me.name.clone(), photo: me.photo.clone(), email: Some(me.email.clone()).filter(|e| !e.is_empty()) });
                    }
                    let photos: Vec<Option<String>> = users.iter().map(|u| u.photo.clone()).collect();
                    p.results = Some(users);
                    p.selected = 0;
                    let imgs = self.want_images(photos.iter().map(|x| x.as_deref()));
                    if submit {
                        return Task::batch([imgs, self.update(Message::AssigneeSubmit)]);
                    }
                    return imgs;
                }
                Task::none()
            }
            Message::CloseAssigneePicker => {
                self.assignee_picker = None;
                Task::none()
            }
            Message::PickAssignee(gid, user) if self.multi.len() > 1 && self.multi.contains(&gid) => {
                self.assignee_picker = None;
                let targets = std::mem::take(&mut self.multi);
                let tasks: Vec<_> = targets.iter().map(|g| self.update(Message::PickAssignee(g.clone(), user.clone()))).collect();
                self.multi = targets;
                Task::batch(tasks)
            }
            Message::PickAssignee(gid, user) => {
                self.assignee_picker = None;
                self.set_assignee_everywhere(&gid, user.clone());
                let value = user.map(|u| u.gid).unwrap_or_default();
                let g = gid.clone();
                Task::perform(ipc::patch_task(gid, ipc::TaskPatch { assignee: Some(value), ..Default::default() }), move |r| Message::Patched(g.clone(), r))
            }
            Message::OpenDuePicker(gid, anchor) => {
                let row_ref = self.details.get(&gid).map(|d| &d.row).or_else(|| self.find_row(&gid));
                let current_due = row_ref.and_then(|r| r.due_at.clone().or_else(|| r.due_on.clone()));
                let current_due_at = row_ref.and_then(|r| r.due_at.clone());
                let base = current_due.as_deref().and_then(dates::parse).unwrap_or_else(dates::today);
                self.tab_mut().selected = Some(gid.clone());
                self.due_picker = Some(picker::DuePicker {
                    gid,
                    month: picker::first_of_month(base),
                    anchor,
                    picking_start: false,
                    show_time: current_due_at.is_some(),
                    time_text: current_due_at.as_deref().and_then(dates::time_hhmm).unwrap_or_else(|| "12:00".into()),
                });
                Task::none()
            }
            Message::DuePickerMonth(by) => {
                if let Some(p) = self.due_picker.as_mut() {
                    p.month = picker::shift_month(p.month, by);
                }
                Task::none()
            }
            Message::CloseDuePicker => {
                self.due_picker = None;
                Task::none()
            }
            Message::SetDue(gid, value) if self.multi.len() > 1 && self.multi.contains(&gid) => {
                self.due_picker = None;
                // 개별 적용 중에는 선택을 비워 이 분기에 다시 들어오지 않게 한다
                let targets = std::mem::take(&mut self.multi);
                let tasks: Vec<_> = targets.iter().map(|g| self.update(Message::SetDue(g.clone(), value.clone()))).collect();
                self.multi = targets;
                Task::batch(tasks)
            }
            Message::SetDue(gid, value) => {
                self.due_picker = None;
                self.set_due_everywhere(&gid, value.clone());
                let g = gid.clone();
                Task::perform(
                    ipc::patch_task(gid, ipc::TaskPatch { due_on: Some(value.unwrap_or_default()), ..Default::default() }),
                    move |r| Message::Patched(g.clone(), r),
                )
            }
            Message::AddEdited(v) => {
                if let Some(a) = self.adding.as_mut() {
                    a.1 = v;
                }
                Task::none()
            }
            Message::CreateKind(kind) => {
                self.view_menu = None;
                self.add_subtype = kind;
                self.update(Message::Create)
            }
            Message::StartAddSection(pos) => {
                self.view_menu = None;
                self.section_menu = None;
                self.adding = None;
                self.adding_section = Some((pos, String::new()));
                iced::widget::operation::focus(list::SECTION_INPUT_ID)
            }
            Message::SectionEdited(v) => {
                if let Some(a) = self.adding_section.as_mut() {
                    a.1 = v;
                }
                Task::none()
            }
            Message::SectionCancel => {
                self.adding_section = None;
                self.renaming_section = None;
                Task::none()
            }
            Message::SectionSubmit => {
                let Some((pos, name)) = self.adding_section.take() else { return Task::none() };
                let name = name.trim().to_string();
                let Some(list) = self.current_list() else { return Task::none() };
                if name.is_empty() || list.gid.is_empty() {
                    return Task::none();
                }
                let (before, after) = match pos {
                    SecPos::Top => (list.sections.first().map(|s| s.gid.clone()), None),
                    SecPos::Bottom => (None, list.sections.last().map(|s| s.gid.clone())),
                    SecPos::Before(g) => (Some(g), None),
                    SecPos::After(g) => (None, Some(g)),
                };
                Task::perform(ipc::create_section(list.gid.clone(), name, before, after), Message::SectionCreated)
            }
            Message::SectionCreated(r) => match r {
                Ok(_) => self.load_page(),
                Err(e) => self.set_toast(e, 4),
            },
            Message::SectionHover(g) => {
                self.section_hover = g;
                Task::none()
            }
            Message::SectionMenu(g) => {
                self.section_menu = g;
                Task::none()
            }
            Message::StartRenameSection(gid) => {
                let prev = Task::batch([self.commit_rename(false), self.commit_section_rename()]);
                self.section_menu = None;
                let name = self.current_list().and_then(|l| l.sections.iter().find(|s| s.gid == gid)).map(|s| s.name.clone()).unwrap_or_default();
                self.renaming_section = Some((gid, name));
                Task::batch([prev, iced::widget::operation::focus(list::SECTION_RENAME_ID)])
            }
            Message::SectionRenameEdited(v) => {
                if let Some(r) = self.renaming_section.as_mut() {
                    r.1 = v;
                }
                Task::none()
            }
            Message::SectionRenameSubmit => self.commit_section_rename(),
            Message::CheckSectionRenameFocus => iced::widget::operation::is_focused(list::SECTION_RENAME_ID).map(Message::SectionRenameFocusChecked),
            Message::SectionRenameFocusChecked(focused) => {
                if !focused && self.renaming_section.is_some() {
                    return self.commit_section_rename();
                }
                Task::none()
            }
            Message::DeleteSection(gid) => {
                self.section_menu = None;
                Task::perform(ipc::delete_section(gid), Message::SectionDone)
            }
            Message::DuplicateSection(project_gid, section_gid, section_name) => {
                self.section_menu = None;
                let ko = self.lang == i18n::Lang::Ko;
                let _ = self.set_toast(if ko { "섹션을 복제하는 중…" } else { "Duplicating section…" }, 0);
                let name = if section_name.trim().is_empty() {
                    None
                } else if ko {
                    Some(format!("{} 사본", section_name.trim()))
                } else {
                    Some(format!("Copy of {}", section_name.trim()))
                };
                Task::perform(ipc::duplicate_section(section_gid, project_gid, name), Message::SectionDuplicated)
            }
            Message::SectionDuplicated(r) => match r {
                Ok(res) => {
                    let ko = self.lang == i18n::Lang::Ko;
                    let msg = if ko {
                        format!("섹션을 복제했습니다 ({}개 작업)", res.copied)
                    } else {
                        format!("Section duplicated ({} tasks)", res.copied)
                    };
                    let toast_t = self.set_toast(msg, 3);
                    Task::batch([toast_t, self.load_page()])
                }
                Err(e) => self.set_toast(e, 4),
            },
            Message::ImportCsv(project_gid) => {
                self.header_menu = None;
                Task::perform(ipc::pick_csv_file(), move |path| Message::CsvFilePicked(project_gid.clone(), path))
            }
            Message::CsvFilePicked(project_gid, path) => match path {
                Some(p) => {
                    let ko = self.lang == i18n::Lang::Ko;
                    let _ = self.set_toast(if ko { "CSV 가져오는 중…" } else { "Importing CSV…" }, 0);
                    Task::perform(ipc::import_project_csv(project_gid.clone(), p), move |r| Message::CsvImported(project_gid.clone(), r))
                }
                None => Task::none(),
            },
            Message::CsvImported(_project_gid, r) => match r {
                Ok(res) => {
                    let ko = self.lang == i18n::Lang::Ko;
                    let msg = if ko {
                        format!("{}개 작업을 가져왔습니다", res.created)
                    } else {
                        format!("Imported {} {}", res.created, i18n::en_plural(res.created, "task", "tasks"))
                    };
                    let toast_t = self.set_toast(msg, 3);
                    Task::batch([toast_t, self.load_page()])
                }
                Err(e) => self.set_toast(e, 4),
            },
            Message::SectionDone(r) => {
                let toast_t = match r {
                    Ok(()) => Task::none(),
                    Err(e) => self.set_toast(e, 4),
                };
                Task::batch([toast_t, self.load_page()])
            }
            Message::CollapseAll(collapse) => {
                self.section_menu = None;
                let gids: Vec<String> = self.current_list().map(|l| list::grouped(self, l).into_iter().map(|(s, _)| s.gid.clone()).collect()).unwrap_or_default();
                for g in gids {
                    if collapse {
                        self.collapsed.insert(g);
                    } else {
                        self.collapsed.remove(&g);
                    }
                }
                Task::none()
            }
            Message::HeaderHover(h) => {
                self.header_hover = h;
                Task::none()
            }
            Message::HeaderUnhover(k) => {
                if self.header_hover == Some(k) {
                    self.header_hover = None;
                }
                Task::none()
            }
            Message::SectionUnhover(g) => {
                if self.section_hover.as_deref() == Some(g.as_str()) {
                    self.section_hover = None;
                }
                Task::none()
            }
            Message::AddCancel => {
                self.add_subtype = None;
                self.adding = None;
                self.adding_top = false;
                self.adding_after = None;
                Task::none()
            }
            Message::AddSubmit => {
                let Some((section, name)) = self.adding.take() else { return Task::none() };
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                let project_gid = match &self.tab().page {
                    Page::Project { gid, .. } => Some(gid.clone()),
                    _ => None,
                };
                let new = ipc::NewTask {
                    workspace: self.workspace(),
                    name,
                    section_gid: Some(section.clone()).filter(|s| !s.is_empty() && s != list::NO_SECTION),
                    assignee_me: project_gid.is_none(),
                    project_gid,
                    insert_after: self.adding_after.clone(),
                    resource_subtype: self.add_subtype.map(str::to_string),
                    html_notes: None,
                };
                // 연속 입력: 같은 섹션에 입력 칸을 다시 연다(Asana 의 Enter 동작)
                self.adding = Some((section, String::new()));
                Task::perform(ipc::create_task(new), Message::Created)
            }
            Message::Created(r) => match r {
                Ok(row) => {
                    let photo = row.assignee.as_ref().and_then(|a| a.photo.clone());
                    self.last_created = Some(row.gid.clone());
                    let project = match &self.tab().page {
                        Page::Project { gid, .. } => Some(gid.clone()),
                        _ => None,
                    };
                    let target = match project {
                        Some(gid) => self.projects.get_mut(&gid),
                        _ => self.my_tasks.as_mut(),
                    };
                    let after = self.adding_after.clone();
                    let new_gid = row.gid.clone();
                    if let Some(l) = target {
                        match after.as_ref().and_then(|a| l.tasks.iter().position(|t| &t.gid == a)) {
                            Some(i) => l.tasks.insert(i + 1, row),
                            None if self.adding_top => l.tasks.insert(0, row),
                            None => l.tasks.push(row),
                        }
                    }
                    // 웹: 새 줄에서 Enter 를 치면 그 아래에 또 새 줄
                    if after.is_some() {
                        self.adding_after = Some(new_gid);
                    }
                    let toast_t = self.set_toast(self.s.created_task, 4);
                    Task::batch([toast_t, self.want_image(photo.as_deref())])
                }
                Err(e) => {
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::SearchEdited(v) => {
                self.search = v;
                self.search_cursor = None;
                self.search_open = true;
                self.fetch_search(true)
            }
            Message::OpenSearch => {
                self.search_open = true;
                self.search_cursor = None;
                Task::batch([iced::widget::operation::focus(shell::SEARCH_ID), self.fetch_search(false)])
            }
            Message::CloseSearch => {
                self.search_open = false;
                self.search_cursor = None;
                Task::none()
            }
            Message::SearchKind(k) => {
                self.search_kind = k;
                self.search_cursor = None;
                self.fetch_search(false)
            }
            Message::SearchResults(seq, r) => {
                if seq == self.search_seq {
                    match r {
                        Ok(t) => {
                            let photos: Vec<Option<String>> = t.users.iter().map(|u| u.photo.clone()).chain(t.tasks.iter().map(|x| x.assignee.as_ref().and_then(|a| a.photo.clone()))).collect();
                            self.search_results = Some(t);
                            return self.want_images(photos.iter().map(|p| p.as_deref()));
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Task::none()
            }
            Message::SearchSubmit => {
                if let Some(idx) = self.search_cursor
                    && let Some(entry) = search::visible_entries(self).into_iter().nth(idx)
                {
                    self.search_open = false;
                    self.search_cursor = None;
                    let msg = match entry {
                        search::Entry::Task(g) => Message::SearchPickTask(g),
                        search::Entry::Project(g, n) => Message::SearchPickProject(g, n),
                        search::Entry::User(g, name) => Message::Navigate(Page::Profile { gid: g, name }),
                    };
                    return self.update(msg);
                }
                self.search_open = false;
                let q = self.search.trim().to_string();
                if q.is_empty() {
                    return Task::none();
                }
                let title = if self.lang == i18n::Lang::Ko {
                    format!("검색: {q}")
                } else {
                    format!("Search: {q}")
                };
                self.navigate(Page::Search { title, query: q, created_by_me: false })
            }
            Message::SearchPageLoaded(q, cbm, r) => {
                // 이미 다른 검색 조건이나 페이지로 이동했으면 늦게 온 응답은 무시한다
                if !matches!(&self.tab().page, Page::Search { query, created_by_me, .. } if *query == q && *created_by_me == cbm) {
                    return Task::none();
                }
                match r {
                    Ok(tasks) => {
                        let photos: Vec<Option<String>> = tasks
                            .iter()
                            .flat_map(|t| {
                                t.assignee
                                    .as_ref()
                                    .map(|a| a.photo.clone())
                                    .into_iter()
                                    .chain(t.followers.iter().map(|f| f.photo.clone()))
                            })
                            .collect();
                        let list = ipc::TaskList { gid: "search".into(), tasks, ..Default::default() };
                        let counts = self.fetch_counts(&list);
                        self.search_page_tasks = Some(list);
                        self.search_page_error = None;
                        self.error = None;
                        Task::batch([self.want_images(photos.iter().map(|x| x.as_deref())), counts])
                    }
                    Err(e) if ipc::error_status(&e) == Some(402) => {
                        // 검색 API 는 유료 요금제 전용 — 402 면 웹 검색 URL 로 자동 폴백 + 토스트 안내
                        let url = search::web_url(&q, cbm);
                        let msg = if self.lang == i18n::Lang::Ko {
                            "검색 API 는 유료 요금제 전용이라 브라우저에서 열었습니다."
                        } else {
                            "Search API requires a paid plan — opened in browser."
                        };
                        self.search_page_tasks = None;
                        self.search_page_error = Some(msg.into());
                        let toast_t = self.set_toast(msg, 4);
                        Task::batch([self.update(Message::OpenUrl(url)), toast_t])
                    }
                    Err(e) => {
                        self.search_page_error = Some(e.clone());
                        self.error = Some(e);
                        Task::none()
                    }
                }
            }
            Message::SearchPickTask(g) => {
                self.search_open = false;
                self.update(Message::OpenTask(g))
            }
            Message::SearchPickProject(gid, name) => {
                self.search_open = false;
                self.navigate(Page::Project { gid, name })
            }
            Message::NewTab => {
                let flush = self.flush_draft();
                self.tabs.push(Tab::new(Page::Home));
                self.active = self.tabs.len() - 1;
                self.draft = None;
                Task::batch([flush, self.load_page()])
            }
            Message::CloseTab(i) => {
                if self.tabs.len() <= 1 || i >= self.tabs.len() {
                    return Task::none();
                }
                let flush = if i == self.active { self.flush_draft() } else { Task::none() };
                let closed = self.tabs.remove(i);
                const MAX_CLOSED_TABS: usize = 20;
                if self.closed_tabs.len() >= MAX_CLOSED_TABS {
                    self.closed_tabs.remove(0);
                }
                self.closed_tabs.push(closed);
                if self.active >= self.tabs.len() || (i < self.active) {
                    self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
                }
                self.draft = None;
                Task::batch([flush, self.after_tab_switch()])
            }
            Message::SelectTab(i) => {
                if i == self.active || i >= self.tabs.len() {
                    return Task::none();
                }
                let flush = self.flush_draft();
                self.active = i;
                Task::batch([flush, self.after_tab_switch()])
            }
            Message::CycleTab(dir) => {
                let n = self.tabs.len() as i32;
                let next = ((self.active as i32 + dir) % n + n) % n;
                self.update(Message::SelectTab(next as usize))
            }
            Message::DragWindow => window::latest().and_then(window::drag),
            Message::Changed(c) => self.on_changed(c),
            Message::Refresh => {
                self.error = None;
                self.failed_images.clear();
                self.my_tasks_error = None;
                self.inbox_error = None;
                self.project_errors.clear();
                self.project_overview_errors.clear();
                self.task_errors.clear();
                if let Some(d) = self.draft.as_mut() {
                    d.save_failed = false;
                }
                Task::batch([
                    self.load_page(),
                    Task::perform(ipc::sidebar(self.workspace()), Message::SidebarLoaded),
                ])
            }
            Message::OpenUrl(url) => {
                deeplink::open_in_browser(&url);
                Task::none()
            }
            Message::SystemTheme(mode) => {
                self.system_dark = matches!(mode, iced::theme::Mode::Dark);
                self.apply_theme_pal();
                Task::none()
            }
            Message::Resized(size) => {
                self.width = size.width;
                self.height = size.height;
                Task::none()
            }
            Message::Quit => {
                let (now, save) = self.leave_requested(Leave::Quit);
                if now { iced::exit() } else { save }
            }
            Message::CloseWindow => {
                if !self.hides_on_close() {
                    return self.update(Message::Quit);
                }
                let (now, save) = self.leave_requested(Leave::Hide);
                if now { self.hide_window() } else { save }
            }
            Message::LeaveAfterSave(how) => match (self.leave_after_save(how), how) {
                (false, _) => Task::none(),
                (true, Leave::Quit) => iced::exit(),
                (true, Leave::Hide) => self.hide_window(),
            },
            Message::WindowClosed(id) => {
                // 앱이 닫은 창이면 이미 비워 뒀다. 그 밖의 길로 닫혔으면 여기서 맞춘다: 숨을 수 없는 상태면 끈다(창 없는 유령 방지).
                if self.window != Some(id) {
                    return Task::none();
                }
                self.window = None;
                if self.hides_on_close() { Task::none() } else { iced::exit() }
            }
            Message::Unfocused => {
                self.tab_down = false;
                self.mods = keyboard::Modifiers::empty();
                if self.col_resizing.take().is_some() && !cfg!(test) && shots::dir().is_none() {
                    viewopts::save(&self.views);
                }
                Task::none()
            }
            Message::Key(key, mods, captured) => self.on_key(key, mods, captured),
            Message::Back | Message::Forward => {
                let back = matches!(msg, Message::Back);
                let flush = self.flush_draft();
                self.clear_transient_ui();
                let tab = self.tab_mut();
                let (from, to) = if back { (&mut tab.back, &mut tab.fwd) } else { (&mut tab.fwd, &mut tab.back) };
                let Some(page) = from.pop() else { return flush };
                to.push(std::mem::replace(&mut tab.page, page));
                tab.pane = None;
                self.draft = None;
                Task::batch([flush, self.load_page()])
            }
            Message::ReopenTab => match self.closed_tabs.pop() {
                Some(tab) => {
                    let flush = self.flush_draft();
                    let at = (self.active + 1).min(self.tabs.len());
                    self.tabs.insert(at, tab);
                    self.active = at;
                    Task::batch([flush, self.after_tab_switch()])
                }
                None => Task::none(),
            },
            Message::MoveTab(dir) => {
                let to = self.active as i32 + dir;
                if to >= 0 && (to as usize) < self.tabs.len() {
                    self.tabs.swap(self.active, to as usize);
                    self.active = to as usize;
                }
                Task::none()
            }
            Message::Zoom(dir) => {
                let idx = ZOOM_STEPS.iter().position(|z| (*z - self.zoom).abs() < 0.01).unwrap_or(5) as i32;
                let old = self.zoom;
                self.zoom = if dir == 0 { 1.0 } else { ZOOM_STEPS[(idx + dir).clamp(0, ZOOM_STEPS.len() as i32 - 1) as usize] };
                // 창 크기는 그대로라 Resized 가 오지 않는다: 논리 크기를 배율 비율로 보정한다
                self.width *= old / self.zoom;
                self.height *= old / self.zoom;
                Task::none()
            }
            Message::CopyLink => {
                let url = self.current_link();
                let toast_t = self.set_toast(url.clone(), 3);
                Task::batch([iced::clipboard::write(url), toast_t])
            }
            Message::Find => self.update(Message::OpenSearch),
            Message::NewWindow => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
                Task::none()
            }
            Message::DismissToast(seq) => {
                if self.toast_seq == seq {
                    self.toast = None;
                }
                Task::none()
            }
            Message::DismissError => {
                self.error = None;
                Task::none()
            }
            Message::Noop => Task::none(),
            Message::ShotRun(i) => shots::run_step(self, i),
            Message::ShotTake(i) => {
                if let Some(cmd) = shots::external_cmd() {
                    let name = format!("{:02}-{}", i, shots::steps()[i]);
                    // 캡처 명령이 이 프로세스의 창만 고르도록 PID 를 넘긴다(같은 class 의 사용자 창을 건드리지 않게).
                    let _ = std::process::Command::new("sh").arg("-c").arg(format!("{cmd} {name}")).env("ASANA_UI_PID", std::process::id().to_string()).status();
                    return self.update(Message::ShotRun(i + 1));
                }
                // 트레이에 숨어 창이 없는 단계는 찍을 것이 없다
                let Some(id) = self.window else {
                    return self.update(Message::ShotRun(i + 1));
                };
                window::screenshot(id).map(move |s| Message::ShotSaved(i, s))
            }
            Message::ShotSaved(i, shot) => {
                if let Some(dir) = shots::dir()
                    && let Err(e) = shots::save(&dir, i, &shot)
                {
                    eprintln!("screenshot save failed: {e}");
                }
                self.update(Message::ShotRun(i + 1))
            }
            // ---------- 1~3단계 신규 핸들러 ----------
            Message::ForceRefresh => {
                let ws = self.workspace();
                self.error = None;
                self.counts.clear();
                self.failed_images.clear();
                self.my_tasks_error = None;
                self.inbox_error = None;
                self.project_errors.clear();
                self.project_overview_errors.clear();
                self.task_errors.clear();
                if let Some(d) = self.draft.as_mut() {
                    d.save_failed = false;
                }
                let toast_t = self.set_toast(if self.lang == i18n::Lang::Ko { "새로고침 중…" } else { "Refreshing…" }, 2);
                Task::batch([
                    self.load_page_opt(true),
                    Task::perform(ipc::sidebar_opt(ws.clone(), true), Message::SidebarLoaded),
                    Task::perform(ipc::inbox_opt(ws, true), Message::InboxLoaded),
                    toast_t,
                ])
            }
            Message::LoadAllCompleted => {
                self.my_tasks_all_completed = true;
                let toast_t = self.set_toast(if self.lang == i18n::Lang::Ko { "완료된 작업을 모두 불러오는 중…" } else { "Loading all completed tasks…" }, 2);
                Task::batch([
                    Task::perform(ipc::my_tasks_opt(self.workspace(), true, true), Message::MyTasksLoaded),
                    toast_t,
                ])
            }
            Message::DuePickerMode(start) => {
                if let Some(p) = self.due_picker.as_mut() {
                    p.picking_start = start;
                }
                Task::none()
            }
            Message::DuePickerToggleTime => {
                if let Some(p) = self.due_picker.as_mut() {
                    p.show_time = !p.show_time;
                }
                Task::none()
            }
            Message::DueTimeEdited(v) => {
                if let Some(p) = self.due_picker.as_mut() {
                    p.time_text = v;
                }
                Task::none()
            }
            Message::DueTimeApply(gid) => {
                let hhmm = self.due_picker.as_ref().map(|p| p.time_text.clone()).unwrap_or_default();
                let base = self
                    .details
                    .get(&gid)
                    .and_then(|d| d.row.due_at.as_deref().or(d.row.due_on.as_deref()))
                    .or_else(|| self.find_row(&gid).and_then(|t| t.due_at.as_deref().or(t.due_on.as_deref())))
                    .and_then(dates::parse)
                    .unwrap_or_else(dates::today);
                let Some(rfc) = dates::combine_due_at(base, &hhmm) else {
                    return self.set_toast(if self.lang == i18n::Lang::Ko { "시각 형식은 HH:MM (예: 14:30) 입니다" } else { "Use HH:MM format (e.g. 14:30)" }, 3);
                };
                self.due_picker = None;
                self.set_due_at_everywhere(&gid, Some(rfc.clone()));
                let g = gid.clone();
                Task::perform(ipc::patch_task(gid, ipc::TaskPatch { due_at: Some(rfc), ..Default::default() }), move |r| Message::Patched(g.clone(), r))
            }
            Message::DueTimePreset(gid, hhmm) => {
                if let Some(p) = self.due_picker.as_mut() {
                    p.time_text = hhmm.to_string();
                }
                self.update(Message::DueTimeApply(gid))
            }
            Message::SetStartDate(gid, value) => {
                if let Some(p) = self.due_picker.as_mut() {
                    p.picking_start = false;
                }
                self.set_start_everywhere(&gid, value.clone());
                let g = gid.clone();
                Task::perform(
                    ipc::patch_task(gid, ipc::TaskPatch { start_on: Some(value.unwrap_or_default()), ..Default::default() }),
                    move |r| Message::Patched(g.clone(), r),
                )
            }
            Message::BulkMenu(m) => {
                self.bulk_menu = m;
                Task::none()
            }
            Message::BulkMoveSection(sec) => {
                self.bulk_menu = None;
                let targets = self.multi.clone();
                Task::batch(targets.into_iter().map(|g| self.move_task(g, sec.clone(), None, None)).collect::<Vec<_>>())
            }
            Message::BulkAddProject(proj) => {
                self.bulk_menu = None;
                let targets = self.multi.clone();
                Task::batch(
                    targets
                        .into_iter()
                        .map(|g| {
                            let gg = g.clone();
                            Task::perform(ipc::task_rel_add(g, "projects", proj.clone()), move |r| Message::PatchedReload(gg.clone(), r))
                        })
                        .collect::<Vec<_>>(),
                )
            }
            Message::BulkComplete(done) => {
                self.bulk_menu = None;
                let targets = self.multi.clone();
                Task::batch(targets.into_iter().map(|g| self.update(Message::ToggleComplete(g, done))).collect::<Vec<_>>())
            }
            Message::CtxAddSubtask(gid) => {
                self.context_menu = None;
                self.ctx_convert_open = false;
                let open = self.update(Message::OpenTask(gid));
                let start = self.update(Message::StartSubtask);
                Task::batch([open, start])
            }
            Message::CtxConvertMenu(open) => {
                self.ctx_convert_open = open;
                Task::none()
            }
            Message::SearchToggleFilters => {
                self.search_filters_open = !self.search_filters_open;
                Task::none()
            }
            Message::SearchToggleIncomplete => {
                self.search_only_incomplete = !self.search_only_incomplete;
                self.search_cursor = None;
                Task::none()
            }
            Message::SearchCompletedShortcut => {
                self.search_open = false;
                let nav = self.navigate(Page::MyTasks);
                let set = self.update(Message::ViewSet(viewopts::Change::Completion(viewopts::Completion::Completed)));
                Task::batch([nav, set])
            }
            Message::CalToggleWeek(week) => {
                self.cal_week_mode = week;
                self.cal_more_day = None;
                Task::none()
            }
            Message::CalWeekShift(dir) => {
                let today = dates::today();
                self.cal_week_start = if dir == 0 {
                    use chrono::Datelike;
                    self.calendar_month = today.with_day(1).unwrap_or(today);
                    calendar::week_start(today)
                } else {
                    self.cal_week_start + chrono::Duration::days(7 * dir as i64)
                };
                self.cal_more_day = None;
                Task::none()
            }
            Message::CalToggleUndated => {
                self.cal_show_undated = !self.cal_show_undated;
                Task::none()
            }
            Message::CalMoreDay(d) => {
                self.cal_more_day = d;
                Task::none()
            }
            Message::CalAddOnDay(day) => {
                let project_gid = match &self.tab().page {
                    Page::Project { gid, .. } => Some(gid.clone()),
                    _ => None,
                };
                let section_gid = self.current_list().and_then(|l| l.sections.first()).map(|s| s.gid.clone());
                let name = if self.lang == i18n::Lang::Ko { "새 작업".into() } else { "New task".into() };
                let iso = day.format("%Y-%m-%d").to_string();
                let ws = self.workspace();
                Task::perform(
                    async move {
                        let created = ipc::create_task(ipc::NewTask {
                            workspace: ws,
                            name,
                            section_gid,
                            project_gid,
                            assignee_me: true,
                            insert_after: None,
                            resource_subtype: None,
                            html_notes: None,
                        })
                        .await?;
                        let patched = ipc::patch_task(created.gid.clone(), ipc::TaskPatch { due_on: Some(iso), ..Default::default() }).await?;
                        Ok(patched.row)
                    },
                    Message::Created,
                )
            }
            Message::TimelineZoom(delta) => {
                self.timeline_zoom = (self.timeline_zoom + delta).clamp(-1, 1);
                Task::none()
            }
            Message::TimelineToggleUndated => {
                self.timeline_show_undated = !self.timeline_show_undated;
                Task::none()
            }
            Message::CustomStatusMenu(open) => {
                self.custom_status_menu = open;
                Task::none()
            }
            Message::SetCustomStatus(gid, opt_gid) => {
                self.custom_status_menu = false;
                if let Some(d) = self.details.get_mut(&gid)
                    && let Some(opt) = d.custom_status_options.iter().find(|o| o.gid == opt_gid).cloned()
                {
                    let st = ipc::CustomStatus { gid: opt.gid.clone(), name: opt.name.clone(), color: opt.color.clone(), abbr: opt.abbr.clone() };
                    d.row.custom_status = Some(st.clone());
                    for l in self.my_tasks.iter_mut().chain(self.projects.values_mut()) {
                        for t in l.tasks.iter_mut().filter(|t| t.gid == gid) {
                            t.custom_status = Some(st.clone());
                        }
                    }
                }
                let g = gid.clone();
                Task::perform(
                    ipc::patch_task(gid, ipc::TaskPatch { custom_type_status_option: Some(opt_gid), ..Default::default() }),
                    move |r| Message::PatchedReload(g.clone(), r),
                )
            }
            Message::CfOpenMenu(m) => {
                self.cf_menu = m;
                Task::none()
            }
            Message::CfSetEnum(task_gid, field_gid, enum_gid) => {
                self.cf_menu = None;
                let mut map = serde_json::Map::new();
                map.insert(field_gid.clone(), match &enum_gid {
                    Some(g) => serde_json::Value::String(g.clone()),
                    None => serde_json::Value::Null,
                });
                let g = task_gid.clone();
                Task::perform(ipc::patch_task(task_gid, ipc::TaskPatch { custom_fields: Some(map), ..Default::default() }), move |r| Message::PatchedReload(g.clone(), r))
            }
            Message::CfToggleMultiEnum(task_gid, field_gid, enum_gid) => {
                let mut cur: Vec<String> = self
                    .details
                    .get(&task_gid)
                    .and_then(|d| d.custom_fields.iter().find(|f| f.gid == field_gid))
                    .or_else(|| self.find_row(&task_gid).and_then(|r| r.custom_fields.iter().find(|f| f.gid == field_gid)))
                    .map(|f| f.multi_enum_values.iter().map(|v| v.gid.clone()).collect())
                    .unwrap_or_default();
                if let Some(pos) = cur.iter().position(|x| x == &enum_gid) {
                    cur.remove(pos);
                } else {
                    cur.push(enum_gid);
                }
                let mut map = serde_json::Map::new();
                map.insert(field_gid, serde_json::Value::Array(cur.into_iter().map(serde_json::Value::String).collect()));
                let g = task_gid.clone();
                Task::perform(ipc::patch_task(task_gid, ipc::TaskPatch { custom_fields: Some(map), ..Default::default() }), move |r| Message::PatchedReload(g.clone(), r))
            }
            Message::CfStartEdit(task_gid, field_gid, val) => {
                self.cf_edit = Some((task_gid, field_gid, val));
                iced::widget::operation::focus(list::CF_EDIT_ID)
            }
            Message::CfEditChanged(v) => {
                if let Some(e) = self.cf_edit.as_mut() {
                    e.2 = v;
                }
                Task::none()
            }
            Message::CfEditCancel => {
                self.cf_edit = None;
                Task::none()
            }
            Message::CfEditSubmit => {
                let Some((task_gid, field_gid, raw)) = self.cf_edit.take() else { return Task::none() };
                let kind = self
                    .details
                    .get(&task_gid)
                    .and_then(|d| d.custom_fields.iter().find(|f| f.gid == field_gid))
                    .or_else(|| self.find_row(&task_gid).and_then(|r| r.custom_fields.iter().find(|f| f.gid == field_gid)))
                    .map(|f| f.kind.clone())
                    .unwrap_or_else(|| "text".into());
                let trimmed = raw.trim();
                let val = if trimmed.is_empty() {
                    serde_json::Value::Null
                } else if kind == "number" {
                    match trimmed.parse::<f64>() {
                        Ok(n) => serde_json::json!(n),
                        Err(_) => {
                            return self.set_toast(if self.lang == i18n::Lang::Ko { "숫자를 입력해 주세요" } else { "Enter a valid number" }, 3);
                        }
                    }
                } else if kind == "date" {
                    serde_json::json!({ "date": trimmed })
                } else {
                    serde_json::Value::String(trimmed.to_string())
                };
                let mut map = serde_json::Map::new();
                map.insert(field_gid, val);
                let g = task_gid.clone();
                Task::perform(ipc::patch_task(task_gid, ipc::TaskPatch { custom_fields: Some(map), ..Default::default() }), move |r| Message::PatchedReload(g.clone(), r))
            }
            Message::CreateTagAndAttach(name) => {
                self.pane_picker = None;
                let Some(task_gid) = self.tab().pane.clone() else { return Task::none() };
                let ws = self.workspace();
                Task::perform(ipc::create_tag(ws, name, None), move |r| Message::TagCreated(task_gid.clone(), r))
            }
            Message::TagCreated(task_gid, r) => match r {
                Ok(tag) => {
                    let g = task_gid.clone();
                    Task::perform(ipc::task_rel_add(task_gid, "tags", tag.gid), move |res| Message::PatchedReload(g.clone(), res))
                }
                Err(e) => self.set_toast(e, 4),
            },
            Message::NotesFormat(f) => {
                let lang = self.lang;
                let Some(d) = self.draft.as_mut() else { return Task::none() };
                if !d.notes_locked {
                    Self::apply_format(&mut d.notes, f, lang);
                    d.notes_dirty = true;
                    d.save_failed = false;
                }
                iced::widget::operation::focus(pane::NOTES_ID)
            }
            Message::StoryEditFormat(f) => {
                let lang = self.lang;
                let Some(e) = self.story_edit.as_mut() else { return Task::none() };
                e.plain_only = false;
                e.preview = None;
                Self::apply_format(&mut e.content, f, lang);
                iced::widget::operation::focus(pane::STORY_EDIT_ID)
            }
            Message::StoryReplyFormat(f) => {
                let lang = self.lang;
                let Some(r) = self.story_reply.as_mut() else { return Task::none() };
                r.preview = None;
                Self::apply_format(&mut r.content, f, lang);
                iced::widget::operation::focus(pane::STORY_REPLY_ID)
            }
            Message::ToggleCommentPreview(target) => match target {
                MentionTarget::Comment => {
                    let Some(d) = self.draft.as_mut() else { return Task::none() };
                    if d.comment_preview.is_some() {
                        d.comment_preview = None;
                        self.comment_focused = true;
                        iced::widget::operation::focus(pane::COMMENT_ID)
                    } else {
                        let txt = d.comment.text();
                        if txt.trim().is_empty() && d.comment_images.is_empty() {
                            return Task::none();
                        }
                        if self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::Comment) {
                            self.mention = None;
                        }
                        self.fmt_menu = None;
                        self.composer_popup = None;
                        d.comment_preview = Some(preview_blocks(&txt, &d.mentions, &d.comment_images, false));
                        Task::none()
                    }
                }
                MentionTarget::StoryEdit => {
                    let Some(e) = self.story_edit.as_mut() else { return Task::none() };
                    if e.preview.is_some() {
                        e.preview = None;
                        iced::widget::operation::focus(pane::STORY_EDIT_ID)
                    } else {
                        let txt = e.content.text();
                        if txt.trim().is_empty() && e.images.is_empty() {
                            return Task::none();
                        }
                        if self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::StoryEdit) {
                            self.mention = None;
                        }
                        e.preview = Some(preview_blocks(&txt, &e.mentions, &e.images, e.plain_only));
                        Task::none()
                    }
                }
                MentionTarget::StoryReply => {
                    let Some(r) = self.story_reply.as_mut() else { return Task::none() };
                    if r.preview.is_some() {
                        r.preview = None;
                        iced::widget::operation::focus(pane::STORY_REPLY_ID)
                    } else {
                        let txt = r.content.text();
                        if txt.trim().is_empty() && r.images.is_empty() {
                            return Task::none();
                        }
                        if self.mention.as_ref().is_some_and(|m| m.target == MentionTarget::StoryReply) {
                            self.mention = None;
                        }
                        r.preview = Some(preview_blocks(&txt, &r.mentions, &r.images, false));
                        Task::none()
                    }
                }
                MentionTarget::Notes => Task::none(),
            },
            Message::EditorPaste(target) => {
                Task::perform(paste::read_clipboard(), move |c| Message::EditorPasteRead(target, c))
            }
            Message::EditorPasteRead(target, content) => match content {
                Some(paste::ClipContent::Html(raw)) => {
                    let (md, mentions) = paste::html_to_markup(&raw, target != MentionTarget::Notes);
                    Task::done(Message::EditorPasteApply(target, md, mentions))
                }
                Some(paste::ClipContent::Plain(plain)) => {
                    Task::done(Message::EditorPasteApply(target, plain, Vec::new()))
                }
                Some(paste::ClipContent::Image { ext, bytes }) => {
                    let Some(gid) = self.tab().pane.clone() else { return Task::none() };
                    let ko = self.lang == i18n::Lang::Ko;
                    let msg = if ko { "이미지 올리는 중…" } else { "Uploading image…" };
                    let _ = self.set_toast(msg.to_string(), 0);
                    let g = gid.clone();
                    if target == MentionTarget::Notes {
                        Task::perform(ipc::upload_clipboard_image(gid, ext, bytes), move |r| {
                            Message::Uploaded(g.clone(), r)
                        })
                    } else {
                        Task::perform(ipc::upload_clipboard_image(gid, ext, bytes), move |r| {
                            Message::ClipboardImageUploaded(target, g.clone(), r)
                        })
                    }
                }
                None => iced::clipboard::read().map(move |s| {
                    Message::EditorPasteApply(target, s.unwrap_or_default(), Vec::new())
                }),
            },
            Message::ClipboardImageUploaded(target, gid, r) => match r {
                Ok(a) => {
                    self.clear_toast();
                    let url = if !a.download_url.is_empty() { a.download_url.clone() } else { a.view_url.clone() };
                    if let Some(d) = self.details.get_mut(&gid)
                        && !url.is_empty()
                    {
                        d.inline_images.insert(a.gid.clone(), url.clone());
                    }
                    let img = InlineAttachment { gid: a.gid, name: a.name, url: url.clone() };
                    match target {
                        MentionTarget::Comment => {
                            self.comment_focused = true;
                            if let Some(d) = self.draft.as_mut().filter(|d| d.gid == gid) {
                                d.comment_images.push(img);
                                if d.comment_preview.is_some() {
                                    let txt = d.comment.text();
                                    d.comment_preview = Some(preview_blocks(&txt, &d.mentions, &d.comment_images, false));
                                }
                            }
                            Task::batch([
                                self.want_image((!url.is_empty()).then_some(url.as_str())),
                                iced::widget::operation::focus(pane::COMMENT_ID),
                            ])
                        }
                        MentionTarget::StoryReply => {
                            if let Some(r) = self.story_reply.as_mut().filter(|r| r.task == gid) {
                                r.images.push(img);
                                if r.preview.is_some() {
                                    let txt = r.content.text();
                                    r.preview = Some(preview_blocks(&txt, &r.mentions, &r.images, false));
                                }
                            }
                            self.want_image((!url.is_empty()).then_some(url.as_str()))
                        }
                        MentionTarget::StoryEdit => {
                            if let Some(e) = self.story_edit.as_mut().filter(|e| e.task == gid) {
                                e.images.push(img);
                                e.plain_only = false;
                                if e.preview.is_some() {
                                    let txt = e.content.text();
                                    e.preview = Some(preview_blocks(&txt, &e.mentions, &e.images, false));
                                }
                            }
                            self.want_image((!url.is_empty()).then_some(url.as_str()))
                        }
                        MentionTarget::Notes => self.want_image((!url.is_empty()).then_some(url.as_str())),
                    }
                }
                Err(e) => self.set_toast(e, 4),
            },
            Message::RemoveComposerImage(target, att_gid) => {
                let task_gid = match target {
                    MentionTarget::Comment => self.draft.as_mut().and_then(|d| {
                        let had = d.comment_images.iter().any(|i| i.gid == att_gid);
                        d.comment_images.retain(|i| i.gid != att_gid);
                        if d.comment_preview.is_some() {
                            let txt = d.comment.text();
                            if txt.trim().is_empty() && d.comment_images.is_empty() {
                                d.comment_preview = None;
                            } else {
                                d.comment_preview = Some(preview_blocks(&txt, &d.mentions, &d.comment_images, false));
                            }
                        }
                        had.then(|| d.gid.clone())
                    }),
                    MentionTarget::StoryReply => self.story_reply.as_mut().and_then(|r| {
                        let had = r.images.iter().any(|i| i.gid == att_gid);
                        r.images.retain(|i| i.gid != att_gid);
                        if r.preview.is_some() {
                            let txt = r.content.text();
                            if txt.trim().is_empty() && r.images.is_empty() {
                                r.preview = None;
                            } else {
                                r.preview = Some(preview_blocks(&txt, &r.mentions, &r.images, false));
                            }
                        }
                        had.then(|| r.task.clone())
                    }),
                    MentionTarget::StoryEdit => self.story_edit.as_mut().and_then(|e| {
                        let had = e.images.iter().any(|i| i.gid == att_gid);
                        e.images.retain(|i| i.gid != att_gid);
                        if e.preview.is_some() {
                            let txt = e.content.text();
                            if txt.trim().is_empty() && e.images.is_empty() {
                                e.preview = None;
                            } else {
                                e.preview = Some(preview_blocks(&txt, &e.mentions, &e.images, e.plain_only));
                            }
                        }
                        had.then(|| e.task.clone())
                    }),
                    MentionTarget::Notes => None,
                };
                if let Some(tg) = task_gid {
                    if let Some(d) = self.details.get_mut(&tg) {
                        d.inline_images.remove(&att_gid);
                    }
                    let t = tg.clone();
                    Task::perform(ipc::delete_attachment(att_gid, tg), move |r| Message::AttachmentDeleted(t.clone(), r))
                } else {
                    Task::none()
                }
            },
            Message::EditorPasteApply(target, text, mentions) => {
                use iced::widget::text_editor::{Action, Edit};
                if text.is_empty() {
                    return Task::none();
                }
                let pasted = std::sync::Arc::new(text);
                let merge_mentions = |dst: &mut Vec<(String, String)>| {
                    for (name, gid) in mentions {
                        if !dst.iter().any(|(_, g)| *g == gid) {
                            dst.push((name, gid));
                        }
                    }
                };
                match target {
                    MentionTarget::Comment => {
                        self.comment_focused = true;
                        let Some(d) = self.draft.as_mut() else { return Task::none() };
                        d.comment.perform(Action::Edit(Edit::Paste(pasted)));
                        merge_mentions(&mut d.mentions);
                        Task::batch([
                            iced::widget::operation::focus(pane::COMMENT_ID),
                            self.refresh_mention_for(MentionTarget::Comment),
                        ])
                    }
                    MentionTarget::Notes => {
                        let Some(d) = self.draft.as_mut() else { return Task::none() };
                        if d.notes_locked {
                            return Task::none();
                        }
                        d.notes.perform(Action::Edit(Edit::Paste(pasted)));
                        merge_mentions(&mut d.notes_mentions);
                        d.notes_dirty = true;
                        d.notes_editing = true;
                        d.save_failed = false;
                        Task::batch([
                            iced::widget::operation::focus(pane::NOTES_ID),
                            self.refresh_mention_for(MentionTarget::Notes),
                        ])
                    }
                    MentionTarget::StoryEdit => {
                        let Some(e) = self.story_edit.as_mut() else { return Task::none() };
                        e.content.perform(Action::Edit(Edit::Paste(pasted)));
                        merge_mentions(&mut e.mentions);
                        e.plain_only = false;
                        Task::batch([
                            iced::widget::operation::focus(pane::STORY_EDIT_ID),
                            self.refresh_mention_for(MentionTarget::StoryEdit),
                        ])
                    }
                    MentionTarget::StoryReply => {
                        let Some(r) = self.story_reply.as_mut() else { return Task::none() };
                        r.content.perform(Action::Edit(Edit::Paste(pasted)));
                        merge_mentions(&mut r.mentions);
                        Task::batch([
                            iced::widget::operation::focus(pane::STORY_REPLY_ID),
                            self.refresh_mention_for(MentionTarget::StoryReply),
                        ])
                    }
                }
            }
            Message::ComposerPopup(p) => {
                self.composer_popup = p;
                Task::none()
            }
            Message::InsertTextInComment(txt) => {
                use iced::widget::text_editor::{Action, Edit};
                self.composer_popup = None;
                self.comment_focused = true;
                if let Some(d) = self.draft.as_mut() {
                    d.comment_preview = None;
                    d.comment.perform(Action::Edit(Edit::Paste(std::sync::Arc::new(txt))));
                }
                iced::widget::operation::focus(pane::COMMENT_ID)
            }
            Message::ProjectOverviewLoaded(gid, r) => match r {
                Ok(ov) => {
                    let mut photos: Vec<Option<String>> = ov.members.iter().map(|m| m.photo.clone()).collect();
                    photos.push(ov.owner.as_ref().and_then(|o| o.photo.clone()));
                    photos.extend(ov.status_updates.iter().map(|s| s.created_by.as_ref().and_then(|u| u.photo.clone())));
                    if let Some(b) = ov.brief.as_ref()
                        && b.html_text.contains('<')
                    {
                        self.insert_rich(format!("brief:{gid}"), html::parse(&b.html_text));
                    }
                    self.project_overviews.insert(gid.clone(), ov);
                    self.project_overview_errors.remove(&gid);
                    self.error = None;
                    self.want_images(photos.iter().map(|p| p.as_deref()))
                }
                Err(e) => {
                    self.project_overview_errors.insert(gid, e.clone());
                    self.set_toast(e, 4)
                }
            },
            Message::HomePeriod(p) => {
                self.home_period = p;
                self.home_menu = None;
                Task::none()
            }
            Message::InboxToggleExpand(gid) => {
                if !self.inbox_expanded.remove(&gid) {
                    self.inbox_expanded.insert(gid);
                }
                Task::none()
            }
            Message::InboxLikeStory(notif_gid, story_gid) => {
                let mut task_gid = String::new();
                let mut next_liked = true;
                if let Some(items) = self.inbox.as_mut()
                    && let Some(n) = items.iter_mut().find(|x| x.gid == notif_gid)
                {
                    next_liked = !n.story_liked;
                    n.story_liked = next_liked;
                    n.story_num_likes = if next_liked { n.story_num_likes + 1 } else { n.story_num_likes.saturating_sub(1) };
                    task_gid = n.work_objects.first().map(|o| o.gid.clone()).unwrap_or_default();
                }
                let t = task_gid.clone();
                Task::perform(ipc::patch_story(story_gid, task_gid, serde_json::json!({ "liked": next_liked })), move |r| Message::StoryUpdated(t.clone(), r))
            }
            Message::InboxMarkRead(gids) => {
                let ws = self.workspace();
                let mut marked = Vec::new();
                if let Some(items) = self.inbox.as_mut() {
                    for n in items.iter_mut() {
                        if marked.len() >= 50 {
                            break;
                        }
                        if !n.is_read && gids.iter().any(|g| g == &n.gid) {
                            n.is_read = true;
                            marked.push(n.gid.clone());
                        }
                    }
                }
                if marked.is_empty() {
                    return Task::none();
                }
                Task::batch([self.sync_tray(), Task::perform(ipc::inbox_read(ws, marked, false), Message::InboxReadDone)])
            }
            Message::InboxMarkUnread(task) => {
                let ws = self.workspace();
                let mut gids = Vec::new();
                if let Some(items) = self.inbox.as_mut() {
                    for n in items.iter_mut().filter(|n| n.is_read && n.work_objects.first().is_some_and(|o| o.gid == task)) {
                        n.is_read = false;
                        gids.push(n.gid.clone());
                    }
                }
                gids.truncate(50);
                if gids.is_empty() {
                    return Task::none();
                }
                Task::batch([self.sync_tray(), Task::perform(ipc::inbox_read(ws, gids, true), Message::InboxReadDone)])
            }
            Message::DialogStart(v) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.start = v;
                }
                Task::none()
            }
            Message::ToggleSettings(open) => {
                self.shell_menu = None;
                self.settings_open = open;
                if open {
                    self.shortcuts_open = false;
                }
                Task::none()
            }
            Message::ToggleShortcuts(open) => {
                self.shell_menu = None;
                self.shortcuts_open = open;
                if open {
                    self.settings_open = false;
                }
                Task::none()
            }
            Message::SetThemeOverride(v) => {
                self.local.theme_override = v;
                self.apply_theme_pal();
                self.save_local();
                Task::none()
            }
            Message::SetLangOverride(v) => {
                self.local.lang_override = v;
                self.lang = match self.local.lang_override.as_deref() {
                    Some("ko") => i18n::Lang::Ko,
                    Some("en") => i18n::Lang::En,
                    _ => i18n::detect(),
                };
                self.s = i18n::strings(self.lang);
                self.save_local();
                Task::none()
            }
            Message::SwitchWorkspace(ws_gid) => {
                let flush = self.flush_draft();
                self.reset_workspace_state(&ws_gid);
                Task::batch([
                    flush,
                    self.load_page(),
                    Task::perform(ipc::sidebar(ws_gid.clone()), Message::SidebarLoaded),
                    Task::perform(ipc::inbox(ws_gid), Message::InboxLoaded),
                ])
            }
            Message::ExternalOpen(url) => match url {
                None => self.focus_window(),
                Some(raw) => match deeplink::parse(&raw) {
                    deeplink::Target::External(ext) => self.update(Message::OpenUrl(ext)),
                    deeplink::Target::InApp(route) => {
                        let focus = self.focus_window();
                        if self.conn == Conn::Ready {
                            Task::batch([focus, self.apply_deeplink(route, false)])
                        } else {
                            self.pending_deeplink = Some(route);
                            focus
                        }
                    }
                },
            },
            Message::LoadingFrame(now) => {
                if self.loading_last_frame.is_none_or(|prev| now.saturating_duration_since(prev) > Duration::from_millis(500)) {
                    self.loading_origin = Some(now);
                }
                self.loading_last_frame = Some(now);
                let origin = *self.loading_origin.get_or_insert(now);
                self.loading_phase = (now.saturating_duration_since(origin).as_secs_f32() / loading::CYCLE_SECS).fract();
                Task::none()
            }
        }
    }

    fn after_tab_switch(&mut self) -> Task<Message> {
        self.pane_fullscreen = false;
        self.list_scroll_x = 0.0;
        let reset_x = Task::batch([
            iced::widget::operation::scroll_to(
                list::LIST_HEAD_SCROLL_ID,
                iced::widget::scrollable::AbsoluteOffset { x: Some(0.0), y: None },
            ),
            iced::widget::operation::scroll_to(
                list::LIST_BODY_SCROLL_ID,
                iced::widget::scrollable::AbsoluteOffset { x: Some(0.0), y: None },
            ),
        ]);
        if let Some(gid) = self.tab().pane.clone()
            && let Some(d) = self.details.get(&gid).cloned()
        {
            Self::touch_lru(&mut self.details_lru, &gid);
            self.set_draft_from(&d);
        } else {
            self.draft = None;
        }
        Task::batch([reset_x, self.load_page()])
    }

    fn on_changed(&mut self, c: ipc::Changed) -> Task<Message> {
        let ws = self.workspace();
        match c.resource.as_str() {
            "inbox" => Task::perform(ipc::inbox(ws), Message::InboxLoaded),
            "my-tasks" => Task::perform(ipc::my_tasks_opt(ws, false, self.my_tasks_all_completed), Message::MyTasksLoaded),
            "project" => {
                let g = c.gid.clone();
                self.project_overviews.remove(&g);
                Task::perform(ipc::project(c.gid), move |r| Message::ProjectLoaded(g.clone(), r))
            }
            "task" => {
                // 작업이 외부에서 바뀌면 상세·배지 카운트·현재 목록을 함께 갱신
                self.counts.remove(&c.gid);
                Task::batch([self.load_task(c.gid), self.load_page()])
            }
            // 실시간 연결이 끊겼다 다시 붙었다(데몬 재시작 등): 그 사이의 변경 알림은 오지 않았으니
            // 지금 보이는 것 — 현재 화면, 수신함 배지, 열린 작업 — 을 다시 읽는다.
            // 데몬이 살아 있던 경우에도 끊긴 동안에는 폴러가 멈춰 캐시(15~30초)가 옛 값일 수 있어 캐시를 건너뛴다.
            // 편집 중인 제목·설명은 TaskLoaded 가 건드리지 않는다.
            ipc::RESYNC => {
                let mut tasks = vec![self.load_page_opt(true)];
                if let Page::Project { gid, .. } = &self.tab().page {
                    let g = gid.clone();
                    self.project_overviews.remove(&g);
                }
                if !matches!(self.tab().page, Page::Inbox) {
                    tasks.push(Task::perform(ipc::inbox_opt(ws, true), Message::InboxLoaded));
                }
                if let Some(g) = self.tab().pane.clone() {
                    self.counts.remove(&g);
                    tasks.push(self.load_task_opt(g, true));
                }
                Task::batch(tasks)
            }
            _ => Task::none(),
        }
    }

    /// 현재 화면의 Asana 웹 링크(태스크 패널이 열려 있으면 태스크).
    fn current_link(&self) -> String {
        if let Some(d) = self.tab().pane.as_ref().and_then(|g| self.details.get(g))
            && !d.permalink_url.is_empty()
        {
            return d.permalink_url.clone();
        }
        match &self.tab().page {
            Page::Project { gid, .. } => self
                .projects
                .get(gid)
                .map(|p| p.permalink_url.clone())
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| format!("https://app.asana.com/0/{gid}/list")),
            Page::MyTasks => match &self.my_tasks {
                Some(l) if !l.gid.is_empty() => format!("https://app.asana.com/0/{}/list", l.gid),
                _ => "https://app.asana.com/".into(),
            },
            Page::Inbox => "https://app.asana.com/0/inbox".into(),
            Page::Home => "https://app.asana.com/0/home".into(),
            Page::Projects => "https://app.asana.com/0/projects".into(),
            Page::Portfolios => "https://app.asana.com/0/portfolios".into(),
            Page::Portfolio { gid, .. } => self
                .portfolio_details
                .get(gid)
                .map(|p| p.permalink_url.clone())
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| format!("https://app.asana.com/0/portfolio/{gid}/list")),
            Page::Team { gid, .. } => self
                .team_details
                .get(gid)
                .map(|t| t.permalink_url.clone())
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| format!("https://app.asana.com/0/{gid}/overview")),
            Page::Profile { gid, .. } => format!("https://app.asana.com/0/profile/{gid}"),
            Page::Search { query, created_by_me, .. } => search::web_url(query, *created_by_me),
        }
    }

    /// 맥 Asana.app 메뉴의 단축키(CmdOrCtrl → Ctrl). docs/PARITY.md 의 단축키 표 참조.
    fn on_key(&mut self, key: keyboard::Key, m: keyboard::Modifiers, captured: bool) -> Task<Message> {
        use keyboard::key::Named;
        // 인증 전(온보딩·연결 중·실패) 화면에서는 워크스페이스 단축키가 토큰 입력을 가로채지 못하게 막는다.
        if self.conn != Conn::Ready {
            return match key.as_ref() {
                keyboard::Key::Named(Named::Escape) if self.settings_open || self.shortcuts_open => {
                    self.settings_open = false;
                    self.shortcuts_open = false;
                    Task::none()
                }
                keyboard::Key::Character(c) if m.control() && !captured => match c.to_ascii_lowercase().as_str() {
                    "q" => self.update(Message::Quit),
                    "w" if m.shift() => self.update(Message::CloseWindow),
                    "," => self.update(Message::ToggleSettings(!self.settings_open)),
                    "=" | "+" => self.update(Message::Zoom(1)),
                    "-" | "_" => self.update(Message::Zoom(-1)),
                    "0" if !m.alt() => self.update(Message::Zoom(0)),
                    _ => Task::none(),
                },
                _ => Task::none(),
            };
        }
        // 검색 팝업이 열려 있을 때 ↑/↓ 로 결과 탐색
        if self.search_open && !m.control() && !m.alt() {
            match key.as_ref() {
                keyboard::Key::Named(Named::ArrowDown) => {
                    let len = search::visible_entries(self).len();
                    if len > 0 {
                        self.search_cursor = Some(match self.search_cursor {
                            Some(i) => (i + 1).min(len - 1),
                            None => 0,
                        });
                    }
                    return Task::none();
                }
                keyboard::Key::Named(Named::ArrowUp) => {
                    let len = search::visible_entries(self).len();
                    if len > 0 {
                        self.search_cursor = Some(match self.search_cursor {
                            Some(i) => i.saturating_sub(1),
                            None => 0,
                        });
                    }
                    return Task::none();
                }
                _ => {}
            }
        }
        // 담당자 피커가 열려 있을 때 ↑/↓ 로 후보 탐색(좌측 목록으로 전파 금지)
        if let Some(p) = self.assignee_picker.as_mut()
            && !m.control()
            && !m.alt()
        {
            let len = p.results.as_ref().map(|u| u.len().min(8)).unwrap_or(0);
            match key.as_ref() {
                keyboard::Key::Named(Named::ArrowDown) => {
                    if len > 0 {
                        p.selected = (p.selected + 1) % len;
                    }
                    return Task::none();
                }
                keyboard::Key::Named(Named::ArrowUp) => {
                    if len > 0 {
                        p.selected = p.selected.checked_sub(1).unwrap_or(len - 1);
                    }
                    return Task::none();
                }
                keyboard::Key::Named(Named::Enter) if !captured => return self.update(Message::AssigneeSubmit),
                _ => {}
            }
        }
        // 패널 피커(프로젝트·태그·종속성·협업자)가 열려 있을 때 ↑/↓ 로 후보 탐색
        if self.pane_picker.is_some() && !m.control() && !m.alt() {
            let len = self
                .tab()
                .pane
                .as_deref()
                .and_then(|g| self.details.get(g))
                .zip(self.pane_picker.as_ref())
                .map(|(d, p)| pane::pane_picker_messages(d, p).len())
                .unwrap_or(0);
            match key.as_ref() {
                keyboard::Key::Named(Named::ArrowDown) => {
                    if let Some(p) = self.pane_picker.as_mut()
                        && len > 0
                    {
                        p.selected = (p.selected + 1) % len;
                    }
                    return Task::none();
                }
                keyboard::Key::Named(Named::ArrowUp) => {
                    if let Some(p) = self.pane_picker.as_mut()
                        && len > 0
                    {
                        p.selected = p.selected.checked_sub(1).unwrap_or(len - 1);
                    }
                    return Task::none();
                }
                keyboard::Key::Named(Named::Enter) if !captured => return self.update(Message::PanePickerSubmit),
                _ => {}
            }
        }
        // 웹 Asana 의 Tab 조합 단축키(docs/SHORTCUTS.md). 입력 칸이 키를 소비했으면 건너뛴다.
        if self.tab_down && !captured && !m.control() {
            let chord = match key.as_ref() {
                keyboard::Key::Character(c) => match c.to_ascii_lowercase().as_str() {
                    "q" => Some(Message::Create),
                    "a" => self.target_task().map(Message::OpenAssigneePicker),
                    d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() && d != "0" => Some(Message::MoveToSection((d.as_bytes()[0] - b'1') as usize)),
                    "d" => self.target_task().map(|g| Message::OpenDuePicker(g, if self.tab().pane.is_some() { picker::Anchor::Pane } else { picker::Anchor::Row })),
                    // 웹: Shift+Tab+M 마일스톤 추가, Tab+M 나에게 할당, Tab+N 섹션 추가
                    "m" if m.shift() => Some(Message::CreateKind(Some("milestone"))),
                    "f" if m.shift() => self.target_task().map(|g| Message::OpenDialog(dialogs::Kind::FollowUp, g)),
                    "m" => Some(Message::AssignMe),
                    "n" => Some(Message::StartAddSection(SecPos::Top)),
                    "s" => Some(Message::StartSubtask),
                    "p" => Some(Message::OpenPanePicker(PickKind::Projects)),
                    "t" => Some(Message::OpenPanePicker(PickKind::Tags)),
                    "k" => Some(Message::ToggleLike),
                    "c" => Some(Message::FocusComment),
                    "r" => Some(Message::FocusDescription),
                    "i" => Some(Message::Navigate(Page::Inbox)),
                    "z" => Some(Message::Navigate(Page::MyTasks)),
                    "h" => Some(Message::Navigate(Page::Home)),
                    "o" => Some(Message::ToggleSidebar),
                    "x" => self.target_task().map(|_| Message::TogglePaneFullscreen),
                    "u" if self.tab().page != Page::Inbox && self.current_list().is_some_and(|l| !l.sections.is_empty()) => {
                        self.target_task().map(|g| Message::RowSectionMenu(Some(g)))
                    }
                    _ => None,
                },
                keyboard::Key::Named(Named::Enter) => self.tab().selected.clone().map(Message::OpenTask),
                keyboard::Key::Named(Named::Backspace | Named::Delete) => Some(Message::DeleteSelected),
                _ => None,
            };
            if let Some(msg) = chord {
                return self.update(msg);
            }
        }
        let list_nav_blocked = self.search_open
            || self.assignee_picker.is_some()
            || self.pane_picker.is_some()
            || self.due_picker.is_some()
            || self.context_menu.is_some()
            || self.renaming.is_some()
            || self.renaming_section.is_some()
            || self.adding.is_some()
            || self.adding_section.is_some()
            || self.cf_edit.is_some()
            || self.cf_menu.is_some()
            || self.subtask_input.is_some()
            || self.settings_open
            || self.shortcuts_open
            || self.dup.is_some()
            || self.dialog.is_some()
            || self.view_menu.is_some()
            || self.header_menu.is_some()
            || self.shell_menu.is_some()
            || self.section_menu.is_some()
            || self.pane_menu
            || self.inbox_view.menu.is_some()
            || self.home_menu.is_some()
            || self.story_menu.is_some()
            || self.mention.is_some()
            || self.story_edit.is_some()
            || self.story_reply.is_some()
            || self.composer_popup.is_some()
            || self.custom_status_menu
            || self.bulk_menu.is_some()
            || self.pane_section_menu.is_some()
            || self.row_section_menu.is_some();
        // 수신함 화면 단축키(J/K 카드 이동, A/S/D 탭 전환, W 북마크, E 보관, U 안 읽음)
        if !captured && !m.control() && !m.alt() && !self.tab_down && !list_nav_blocked && self.tab().page == Page::Inbox {
            match key.as_ref() {
                keyboard::Key::Character(c) => match c.to_ascii_lowercase().as_str() {
                    "j" | "k" => {
                        let keys = self.inbox_visible_keys();
                        if !keys.is_empty() {
                            let dir = if c.eq_ignore_ascii_case("j") { 1 } else { -1 };
                            let cur = self.tab().selected.as_ref().and_then(|g| keys.iter().position(|x| x == g));
                            let next = match cur {
                                Some(i) => (i as i32 + dir).clamp(0, keys.len() as i32 - 1) as usize,
                                None => 0,
                            };
                            let gid = keys[next].clone();
                            self.tab_mut().selected = Some(gid.clone());
                            if self.tab().pane.is_some() {
                                return self.update(Message::OpenNotification(gid));
                            }
                        }
                        return Task::none();
                    }
                    "a" => return self.update(Message::InboxTab(false)),
                    "s" => return self.update(Message::InboxLocalTab(Some(1))),
                    "d" => return self.update(Message::InboxLocalTab(Some(2))),
                    "w" => {
                        if let Some(g) = self.target_task().or_else(|| self.inbox_visible_keys().into_iter().next()) {
                            return self.update(Message::BookmarkCard(g));
                        }
                    }
                    "e" => {
                        if let Some(g) = self.target_task().or_else(|| self.inbox_visible_keys().into_iter().next()) {
                            return self.update(Message::ArchiveCard(g));
                        }
                    }
                    "u" => {
                        if let Some(g) = self.target_task().or_else(|| self.inbox_visible_keys().into_iter().next()) {
                            return self.update(Message::InboxMarkUnread(g));
                        }
                    }
                    _ => {}
                },
                keyboard::Key::Named(Named::Enter) => {
                    if let Some(g) = self.tab().selected.clone() {
                        return self.update(Message::OpenNotification(g));
                    }
                }
                _ => {}
            }
        }
        if !captured && !m.control() && !m.alt() && !list_nav_blocked {
            match key.as_ref() {
                keyboard::Key::Named(Named::ArrowUp | Named::ArrowDown) if m.shift() => {
                    let dir = if matches!(key.as_ref(), keyboard::Key::Named(Named::ArrowUp)) { -1 } else { 1 };
                    if self.multi.is_empty()
                        && let Some(cur) = self.tab().selected.clone()
                    {
                        self.multi.push(cur);
                    }
                    let _ = self.update(Message::MoveSelection(dir));
                    if let Some(g) = self.tab().selected.clone()
                        && !self.multi.contains(&g)
                    {
                        self.multi.push(g);
                    }
                    return Task::none();
                }
                keyboard::Key::Named(Named::ArrowUp) => return self.update(Message::MoveSelection(-1)),
                keyboard::Key::Named(Named::ArrowDown) => return self.update(Message::MoveSelection(1)),
                // 웹: 선택된 작업에서 Enter → 바로 아래 새 작업
                keyboard::Key::Named(Named::Enter) if !self.tab_down => {
                    if let Some(g) = self.tab().selected.clone() {
                        let section = self.find_row(&g).and_then(|t| t.section_gid.clone()).unwrap_or_else(|| list::NO_SECTION.into());
                        self.adding = Some((section, String::new()));
                        self.adding_top = false;
                        self.adding_after = Some(g);
                        return iced::widget::operation::focus(list::ADD_INPUT_ID);
                    }
                }
                _ => {}
            }
        }
        if m.control()
            && !captured
            && matches!(key.as_ref(), keyboard::Key::Named(Named::Enter))
            && let Some(g) = self.target_task()
        {
            let done = self.details.get(&g).map(|d| d.row.completed).or_else(|| self.find_row(&g).map(|t| t.completed)).unwrap_or(false);
            if self.multi.len() > 1 {
                let targets = self.multi.clone();
                return Task::batch(targets.into_iter().map(|t| self.update(Message::ToggleComplete(t, !done))).collect::<Vec<_>>());
            }
            return self.update(Message::ToggleComplete(g, !done));
        }
        match key.as_ref() {
            keyboard::Key::Named(Named::ArrowUp) if m.control() && !captured => self.update(Message::MoveSelected { dir: -1, across: m.shift() }),
            keyboard::Key::Named(Named::ArrowDown) if m.control() && !captured => self.update(Message::MoveSelected { dir: 1, across: m.shift() }),
            keyboard::Key::Named(Named::ArrowLeft) if m.control() && m.alt() => self.update(Message::CycleTab(-1)),
            keyboard::Key::Named(Named::ArrowRight) if m.control() && m.alt() => self.update(Message::CycleTab(1)),
            keyboard::Key::Named(Named::ArrowLeft) if m.control() && !captured => self.update(Message::Back),
            keyboard::Key::Named(Named::ArrowRight) if m.control() && !captured => self.update(Message::Forward),
            keyboard::Key::Named(Named::PageDown) if m.control() && m.shift() => self.update(Message::MoveTab(1)),
            keyboard::Key::Named(Named::PageUp) if m.control() && m.shift() => self.update(Message::MoveTab(-1)),
            keyboard::Key::Named(Named::Escape) => {
                if self.settings_open || self.shortcuts_open {
                    self.settings_open = false;
                    self.shortcuts_open = false;
                    Task::none()
                } else if self.composer_popup.is_some() {
                    self.composer_popup = None;
                    Task::none()
                } else if self.custom_status_menu {
                    self.custom_status_menu = false;
                    Task::none()
                } else if self.cf_menu.is_some() || self.cf_edit.is_some() {
                    self.cf_menu = None;
                    self.cf_edit = None;
                    Task::none()
                } else if self.bulk_menu.is_some() {
                    self.bulk_menu = None;
                    Task::none()
                } else if self.cal_more_day.is_some() {
                    self.cal_more_day = None;
                    Task::none()
                } else if self.fmt_menu.is_some() {
                    self.fmt_menu = None;
                    Task::none()
                } else if self.story_menu.is_some() {
                    self.story_menu = None;
                    Task::none()
                } else if self.mention.is_some() {
                    self.mention = None;
                    Task::none()
                } else if self.story_edit.is_some() {
                    self.story_edit = None;
                    Task::none()
                } else if self.story_reply.is_some() {
                    self.story_reply = None;
                    Task::none()
                } else if self.draft.as_ref().is_some_and(|d| d.notes_editing || d.notes_dirty) {
                    self.update(Message::FinishNotesEdit)
                } else if let Some(m) = self.view_menu {
                    // 안쪽 드롭다운이면 패널로, 패널이면 닫기
                    use viewopts::Menu;
                    self.view_menu = match m {
                        Menu::FilterCompletion | Menu::FilterDue | Menu::FilterAssignee | Menu::FilterProject | Menu::FilterAdd => Some(Menu::Filter),
                        Menu::SortField | Menu::SortDir => Some(Menu::Sort),
                        Menu::GroupField | Menu::GroupDir => Some(Menu::Group),
                        Menu::OptionsColumns => Some(Menu::Options),
                        _ => None,
                    };
                    Task::none()
                } else if self.dragging.is_some() {
                    self.dragging = None;
                    self.drag_over = None;
                    Task::none()
                } else if self.dup.is_some() {
                    self.dup = None;
                    Task::none()
                } else if self.context_menu.is_some() {
                    self.context_menu = None;
                    self.ctx_convert_open = false;
                    Task::none()
                } else if self.search_open {
                    self.search_open = false;
                    self.search_cursor = None;
                    Task::none()
                } else if self.assignee_picker.is_some() {
                    self.assignee_picker = None;
                    Task::none()
                } else if self.due_picker.is_some() {
                    self.due_picker = None;
                    Task::none()
                } else if !self.multi.is_empty() {
                    self.multi.clear();
                    Task::none()
                } else if self.renaming.is_some() {
                    self.renaming = None;
                    Task::none()
                } else if self.inbox_view.menu.is_some() {
                    self.inbox_view.menu = None;
                    Task::none()
                } else if self.pane_picker.is_some() || self.pane_section_menu.is_some() {
                    self.pane_picker = None;
                    self.pane_section_menu = None;
                    self.row_section_menu = None;
                    Task::none()
                } else if self.dialog.is_some() {
                    self.dialog = None;
                    Task::none()
                } else if self.home_menu.is_some() {
                    self.home_menu = None;
                    Task::none()
                } else if self.shell_menu.is_some() {
                    self.shell_menu = None;
                    Task::none()
                } else if self.header_menu.is_some() {
                    self.header_menu = None;
                    Task::none()
                } else if self.portfolio_add_open {
                    self.portfolio_add_open = false;
                    Task::none()
                } else if self.pane_menu {
                    self.pane_menu = false;
                    Task::none()
                } else if self.subtask_input.is_some() {
                    self.subtask_input = None;
                    Task::none()
                } else if self.section_menu.is_some() {
                    self.section_menu = None;
                    Task::none()
                } else if self.adding_section.is_some() || self.renaming_section.is_some() {
                    self.update(Message::SectionCancel)
                } else if self.adding.is_some() {
                    self.update(Message::AddCancel)
                } else if self.pane_fullscreen {
                    self.pane_fullscreen = false;
                    Task::none()
                } else if self.tab().pane.is_some() {
                    self.update(Message::ClosePane)
                } else {
                    Task::none()
                }
            }
            keyboard::Key::Named(Named::Tab) if m.control() => self.update(Message::CycleTab(if m.shift() { -1 } else { 1 })),
            keyboard::Key::Named(Named::PageDown) if m.control() => self.update(Message::CycleTab(1)),
            keyboard::Key::Named(Named::PageUp) if m.control() => self.update(Message::CycleTab(-1)),
            keyboard::Key::Character(c) if m.control() => match c.to_ascii_lowercase().as_str() {
                "t" if m.shift() => self.update(Message::ReopenTab),
                "t" => self.update(Message::NewTab),
                "w" if m.shift() => self.update(Message::CloseWindow),
                "w" => self.update(Message::CloseTab(self.active)),
                "n" => self.update(Message::NewWindow),
                "r" => self.update(Message::ForceRefresh),
                "," => self.update(Message::ToggleSettings(!self.settings_open)),
                "/" | "?" => self.update(Message::ToggleShortcuts(!self.shortcuts_open)),
                "f" => self.update(Message::Find),
                // 입력 칸이 Ctrl+K 를 쓰면(댓글 링크) 검색을 열지 않는다
                "k" if !captured => self.update(Message::Find),
                "m" | "h" if !captured && !m.shift() => self.update(Message::Minimize),
                "q" => self.update(Message::Quit),
                "l" if m.shift() => self.update(Message::CopyLink),
                "=" | "+" => self.update(Message::Zoom(1)),
                "-" | "_" => self.update(Message::Zoom(-1)),
                // Ctrl+Alt+0~3 은 댓글 글 스타일(웹과 같음) — 확대 초기화·탭 전환은 Alt 없을 때만
                "0" if !m.alt() => self.update(Message::Zoom(0)),
                "}" => self.update(Message::CycleTab(1)),
                "{" => self.update(Message::CycleTab(-1)),
                "]" if !captured => self.update(Message::Forward),
                "[" if !captured => self.update(Message::Back),
                d if !m.alt() && d.len() == 1 && d.as_bytes()[0].is_ascii_digit() && d != "0" => {
                    let n = (d.as_bytes()[0] - b'1') as usize;
                    let idx = if d == "9" { self.tabs.len() - 1 } else { n };
                    self.update(Message::SelectTab(idx))
                }
                _ => Task::none(),
            },
            _ => Task::none(),
        }
    }

    /// 데몬에게 지켜봐 달라고 할 것(보고 있는 프로젝트·열린 작업). 트레이에 숨어 창이 없으면 비운다 —
    /// 그러면 데몬은 수신함·내 작업만 본다(알림과 트레이의 빨간 점에 필요한 만큼). 다시 열 때 `open_window` 가 화면을 새로 읽는다.
    fn watch_key(&self) -> String {
        if self.window.is_none() {
            return String::new();
        }
        let mut parts = Vec::new();
        if let Page::Project { gid, .. } = &self.tab().page {
            parts.push(format!("project:{gid}"));
        }
        if let Some(t) = &self.tab().pane {
            parts.push(format!("task:{t}"));
        }
        parts.join(",")
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::system::theme_changes().map(Message::SystemTheme),
            // 트레이·단일 인스턴스 소켓·데스크톱 알림(테스트·캡처 실행에서는 띄우지 않음)
            if cfg!(test) || shots::dir().is_some() { Subscription::none() } else { tray::subscription(self.lang == i18n::Lang::Ko) },
            if cfg!(test) || shots::dir().is_some() { Subscription::none() } else { instance::subscription().map(Message::ExternalOpen) },
            if cfg!(test) || shots::dir().is_some() || std::env::var("ASANA_UI_NOTIFY").is_ok_and(|v| v == "0") {
                Subscription::none()
            } else {
                notify::subscription()
            },
            event::listen_with(|ev, status, id| match ev {
                Event::Window(window::Event::Opened { size, .. }) => Some(Message::Resized(size)),
                Event::Window(window::Event::Closed) => Some(Message::WindowClosed(id)),
                Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
                Event::Window(window::Event::Unfocused) => Some(Message::Unfocused),
                Event::Window(window::Event::CloseRequested) => Some(Message::CloseWindow),
                Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
                Event::Keyboard(keyboard::Event::KeyReleased { key: keyboard::Key::Named(keyboard::key::Named::Tab), .. }) => Some(Message::TabKey(false)),
                Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::Modifiers(m)),
                Event::Keyboard(keyboard::Event::KeyPressed { key, physical_key, modifiers, .. }) => {
                    use keyboard::key::Named;
                    let key = latin_key(key, physical_key);
                    let captured = status == event::Status::Captured;
                    if matches!(key.as_ref(), keyboard::Key::Named(Named::Tab)) && !modifiers.control() {
                        return Some(Message::TabKey(true));
                    }
                    // 입력 칸 밖의 키(목록 이동·Tab 조합)와 Ctrl 조합·Esc 만 통과
                    let wanted = match key.as_ref() {
                        keyboard::Key::Named(Named::Escape) => true,
                        _ if modifiers.control() => true,
                        keyboard::Key::Named(Named::ArrowUp | Named::ArrowDown) => true,
                        keyboard::Key::Named(Named::Enter | Named::Backspace | Named::Delete) => !captured,
                        keyboard::Key::Character(_) => !captured,
                        _ => false,
                    };
                    wanted.then_some(Message::Key(key, modifiers, captured))
                }
                _ => None,
            }),
        ];
        if self.conn == Conn::Ready {
            subs.push(Subscription::run_with(self.watch_key(), ipc::events).map(Message::Changed));
        }
        // 끄는 동안에만 마우스 놓기를 구독(유휴 이벤트 0)
        if self.dragging.is_some() {
            subs.push(event::listen_with(|ev, _, _| match ev {
                Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Message::DragEnd),
                _ => None,
            }));
        }
        // 경계를 끄는 동안에만 커서 이동·놓기를 구독
        if self.resizing.is_some() {
            subs.push(event::listen_with(|ev, _, _| match ev {
                Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Message::ResizeMove(position.x)),
                Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Message::ResizeEnd),
                _ => None,
            }));
        }
        // 테이블 열 경계를 끄는 동안에만 커서 이동·놓기를 구독(유휴 이벤트 0)
        if self.col_resizing.is_some() {
            subs.push(event::listen_with(|ev, _, _| match ev {
                Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Message::ColResizeMove(position.x)),
                Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Message::ColResizeEnd),
                _ => None,
            }));
        }
        // 설명 편집 중에만 바깥 클릭 감지(유휴 이벤트 0 원칙): 바깥 클릭 시 즉시 저장·프리뷰 전환
        if self.draft.as_ref().is_some_and(|d| d.notes_editing || d.notes_dirty) {
            subs.push(event::listen_with(|ev, status, _| match ev {
                Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) if status != event::Status::Captured => Some(Message::CheckNotesFocus),
                _ => None,
            }));
        }
        // 작업·섹션 인라인 이름 편집 중에만 바깥 클릭 감지(유휴 이벤트 0 원칙): 다른 행·버튼 클릭도 text_input 포커스를 해제하므로 status 와 무관하게 확인
        if self.renaming.is_some() {
            subs.push(event::listen_with(|ev, _, _| match ev {
                Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => Some(Message::CheckRenameFocus),
                _ => None,
            }));
        }
        if self.renaming_section.is_some() {
            subs.push(event::listen_with(|ev, _, _| match ev {
                Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => Some(Message::CheckSectionRenameFocus),
                _ => None,
            }));
        }
        // 편집 중일 때만 2초 유휴 저장 타이머를 켠다(유휴 리드로우 0 원칙, 저장 실패 후 무한 재시도 폭주 방지)
        if self.draft.as_ref().is_some_and(|d| (d.title_dirty || d.notes_dirty) && !d.save_failed) {
            subs.push(iced::time::every(Duration::from_secs(2)).map(|_| Message::FlushDraft));
        }
        // 화면에 로딩 UI 가 떠 있을 때만 프레임 구독(완료 즉시 해제 → 유휴 작업 0 원칙)
        if !cfg!(test) && shots::dir().is_none() && self.is_loading() {
            subs.push(window::frames().map(Message::LoadingFrame));
        }
        Subscription::batch(subs)
    }

    /// 현재 화면에 로딩 UI(스켈레톤·미니 스피너)가 표시 중인지 판별한다.
    pub fn is_loading(&self) -> bool {
        if self.conn == Conn::Connecting {
            return true;
        }
        if self.conn != Conn::Ready {
            return false;
        }
        let tab = self.tab();
        let page_loading = match &tab.page {
            Page::Home | Page::MyTasks => self.my_tasks.is_none() && self.my_tasks_error.is_none(),
            Page::Project { gid, .. } => {
                if tab.mode == ListMode::Overview {
                    !self.project_overviews.contains_key(gid) && !self.project_overview_errors.contains_key(gid)
                } else {
                    !self.projects.contains_key(gid) && !self.project_errors.contains_key(gid)
                }
            }
            Page::Inbox => (self.inbox.is_none() && self.inbox_error.is_none()) || self.inbox_loading_more,
            Page::Search { .. } => self.search_page_tasks.is_none() && self.search_page_error.is_none(),
            Page::Projects => self.projects_list.is_none() && self.projects_list_error.is_none(),
            Page::Portfolios => self.portfolios_list.is_none() && self.portfolios_list_error.is_none(),
            Page::Portfolio { gid, .. } => {
                !self.portfolio_details.contains_key(gid) && !self.portfolio_detail_errors.contains_key(gid)
            }
            Page::Team { gid, .. } => !self.team_details.contains_key(gid) && !self.team_detail_errors.contains_key(gid),
            Page::Profile { gid, .. } => {
                !self.user_profile_lists.contains_key(gid) && !self.user_profile_errors.contains_key(gid)
            }
        };
        if page_loading {
            return true;
        }
        if let Some(gid) = tab.pane.as_deref()
            && !self.details.contains_key(gid)
            && !self.task_errors.contains_key(gid)
        {
            return true;
        }
        let cur_list = match &tab.page {
            Page::MyTasks if tab.mode == ListMode::List => self.my_tasks.as_ref(),
            Page::Project { gid, .. } if tab.mode == ListMode::List => self.projects.get(gid),
            Page::Search { .. } => self.search_page_tasks.as_ref(),
            Page::Profile { gid, .. } => self.user_profile_lists.get(gid),
            _ => None,
        };
        if let Some(list) = cur_list
            && list.tasks.iter().any(|t| {
                self.expanded.contains(&t.gid) && !self.details.contains_key(&t.gid) && !self.task_errors.contains_key(&t.gid)
            })
        {
            return true;
        }
        if self.search_open && self.search_results.is_none() {
            return true;
        }
        if self.pane_picker.as_ref().is_some_and(|p| p.results.is_none()) {
            return true;
        }
        if self.assignee_picker.as_ref().is_some_and(|p| p.results.is_none()) {
            return true;
        }
        if let Some(proj) = self.pane_section_menu.as_deref() {
            let loaded = if proj == "my" { self.my_tasks.is_some() } else { self.projects.contains_key(proj) };
            if !loaded {
                return true;
            }
        }
        if let Some(d) = self.dialog.as_ref() {
            let dlg_loading = match d.kind {
                dialogs::Kind::Portfolio => d.portfolios.is_none(),
                dialogs::Kind::Customize => d.customize.is_none(),
                _ => false,
            };
            if dlg_loading {
                return true;
            }
        }
        false
    }

    fn view(&self) -> Element<'_, Message> {
        shell::view(self)
    }
}

/// 서명·만료 쿼리 파라미터가 바뀌어도 같은 이미지로 취급하기 위한 캐시 키.
/// (Asana CDN `e`/`t`, AWS S3/CloudFront `X-Amz-*`/`Expires`/`Signature`/`Key-Pair-Id`/`Policy`/`AWSAccessKeyId` 제거)
pub(crate) fn image_cache_key(url: &str) -> String {
    let no_frag = url.split_once('#').map(|(s, _)| s).unwrap_or(url);
    let Some((base, query)) = no_frag.split_once('?') else {
        return no_frag.to_string();
    };
    let mut kept: Vec<&str> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .filter(|p| {
            let k = p.split_once('=').map(|(k, _)| k).unwrap_or(p);
            let lower = k.to_ascii_lowercase();
            !(lower.starts_with("x-amz-")
                || matches!(lower.as_str(), "e" | "t" | "expires" | "signature" | "key-pair-id" | "policy" | "awsaccesskeyid"))
        })
        .collect();
    if kept.is_empty() {
        base.to_string()
    } else {
        kept.sort_unstable();
        format!("{base}?{}", kept.join("&"))
    }
}

//! asana-ui: 맥 Asana.app 의 외형·사용성을 따르는 네이티브 Linux 클라이언트.
//! 데이터는 asanad(Go 데몬)가 Asana REST API 로 가져오고, 이 프로세스는 그리기만 한다.

mod dates;
mod i18n;
mod icons;
mod ipc;
mod list;
mod pages;
mod pane;
mod shell;
mod shots;
mod theme;
mod widgets;

use iced::widget::{image, text_editor};
use iced::{Element, Event, Size, Subscription, Task, event, keyboard, window};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .default_font(theme::regular())
        .window(window::Settings {
            size: Size::new(1280.0, 860.0),
            // 맥 앱 BrowserWindow minWidth 500 / minHeight 700
            min_size: Some(Size::new(500.0, 700.0)),
            platform_specific: window::settings::PlatformSpecific {
                application_id: "asana-ui".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    MyTasks,
    Inbox,
    Project { gid: String, name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListMode {
    #[default]
    List,
    Board,
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub page: Page,
    pub pane: Option<String>,
    pub mode: ListMode,
}

impl Tab {
    fn new(page: Page) -> Self {
        Self { page, pane: None, mode: ListMode::List }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Conn {
    Connecting,
    Ready,
    Failed(String),
}

/// 열린 태스크 패널의 편집 상태(현재 탭의 pane 과 같은 gid 일 때만 유효).
pub struct Draft {
    pub gid: String,
    pub title: String,
    pub title_dirty: bool,
    pub notes: text_editor::Content,
    pub notes_dirty: bool,
    pub comment: String,
}

pub struct App {
    pub pal: theme::Palette,
    pub system_dark: bool,
    pub lang: i18n::Lang,
    pub s: &'static i18n::S,
    pub conn: Conn,
    pub me: Option<ipc::Me>,
    pub sidebar: ipc::Sidebar,
    pub sidebar_open: bool,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub my_tasks: Option<ipc::TaskList>,
    pub projects: HashMap<String, ipc::TaskList>,
    pub inbox: Option<Vec<ipc::Notification>>,
    pub details: HashMap<String, ipc::TaskDetail>,
    pub collapsed: HashSet<String>,
    /// 이번 세션에 완료 처리한 태스크: 새로고침 전까지 목록에 체크된 채로 남긴다(Asana 동작).
    pub session_completed: HashSet<String>,
    pub images: HashMap<String, image::Handle>,
    pending_images: HashSet<String>,
    pub draft: Option<Draft>,
    pub adding: Option<(String, String)>,
    pub search: String,
    pub toast: Option<String>,
    pub error: Option<String>,
    pub width: f32,
}

#[derive(Debug, Clone)]
pub enum Message {
    Booted(Result<ipc::Me, String>),
    Retry,
    SidebarLoaded(Result<ipc::Sidebar, String>),
    MyTasksLoaded(Result<ipc::TaskList, String>),
    ProjectLoaded(String, Result<ipc::TaskList, String>),
    InboxLoaded(Result<Vec<ipc::Notification>, String>),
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
    NotesAction(text_editor::Action),
    FlushDraft,
    CommentEdited(String),
    CommentSubmit,
    CommentAdded(String, Result<ipc::Story, String>),
    StartAdd(String),
    AddEdited(String),
    AddSubmit,
    AddCancel,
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
    Key(keyboard::Key, keyboard::Modifiers),
    DismissToast,
    Noop,
    ShotRun(usize),
    ShotTake(usize),
    ShotSaved(usize, window::Screenshot),
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let lang = i18n::detect();
        let app = Self {
            pal: theme::Palette::LIGHT,
            system_dark: false,
            lang,
            s: i18n::strings(lang),
            conn: Conn::Connecting,
            me: None,
            sidebar: ipc::Sidebar::default(),
            sidebar_open: true,
            tabs: vec![Tab::new(Page::MyTasks)],
            active: 0,
            my_tasks: None,
            projects: HashMap::new(),
            inbox: None,
            details: HashMap::new(),
            collapsed: HashSet::new(),
            session_completed: HashSet::new(),
            images: HashMap::new(),
            pending_images: HashSet::new(),
            draft: None,
            adding: None,
            search: String::new(),
            toast: None,
            error: None,
            width: 1280.0,
        };
        let boot = Task::batch([
            Task::perform(ipc::ensure_daemon(), Message::Booted),
            iced::system::theme().map(Message::SystemTheme),
        ]);
        (app, boot)
    }

    fn title(&self) -> String {
        match &self.tab().page {
            Page::Home => format!("{} - Asana", self.s.home),
            Page::MyTasks => format!("{} - Asana", self.s.my_tasks),
            Page::Inbox => format!("{} - Asana", self.s.inbox),
            Page::Project { name, .. } => format!("{name} - Asana"),
        }
    }

    fn theme(&self) -> iced::Theme {
        self.pal.iced_theme()
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn workspace(&self) -> String {
        self.me.as_ref().map(|m| m.workspace.gid.clone()).unwrap_or_default()
    }

    /// 현재 탭이 보여 줄 데이터를 불러온다(캐시는 데몬 쪽 TTL 이 담당).
    fn load_page(&self) -> Task<Message> {
        let ws = self.workspace();
        if ws.is_empty() {
            return Task::none();
        }
        let page_task = match &self.tab().page {
            Page::Home | Page::MyTasks => Task::perform(ipc::my_tasks(ws.clone()), Message::MyTasksLoaded),
            Page::Inbox => Task::perform(ipc::inbox(ws.clone()), Message::InboxLoaded),
            Page::Project { gid, .. } => {
                let g = gid.clone();
                Task::perform(ipc::project(g.clone()), move |r| Message::ProjectLoaded(g.clone(), r))
            }
        };
        let pane_task = match &self.tab().pane {
            Some(gid) => self.load_task(gid.clone()),
            None => Task::none(),
        };
        Task::batch([page_task, pane_task])
    }

    fn load_task(&self, gid: String) -> Task<Message> {
        let g = gid.clone();
        Task::perform(ipc::task(gid), move |r| Message::TaskLoaded(g.clone(), r))
    }

    fn want_image(&mut self, url: Option<&str>) -> Task<Message> {
        let Some(url) = url.filter(|u| !u.is_empty()) else {
            return Task::none();
        };
        if self.images.contains_key(url) || !self.pending_images.insert(url.to_string()) {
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
        let keep_comment = self
            .draft
            .as_ref()
            .filter(|x| x.gid == d.row.gid)
            .map(|x| x.comment.clone())
            .unwrap_or_default();
        self.draft = Some(Draft {
            gid: d.row.gid.clone(),
            title: d.row.name.clone(),
            title_dirty: false,
            notes: text_editor::Content::with_text(&d.notes),
            notes_dirty: false,
            comment: keep_comment,
        });
    }

    /// 편집 중인 제목·설명을 저장한다(패널 닫기, 다른 태스크 열기, 유휴 타이머).
    fn flush_draft(&mut self) -> Task<Message> {
        let Some(d) = self.draft.as_mut() else {
            return Task::none();
        };
        if !d.title_dirty && !d.notes_dirty {
            return Task::none();
        }
        let mut patch = ipc::TaskPatch::default();
        if d.title_dirty && !d.title.trim().is_empty() {
            patch.name = Some(d.title.clone());
        }
        if d.notes_dirty {
            patch.notes = Some(d.notes.text().trim_end_matches('\n').to_string());
        }
        d.title_dirty = false;
        d.notes_dirty = false;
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

    fn set_completed_everywhere(&mut self, gid: &str, done: bool) {
        let lists = self.my_tasks.iter_mut().chain(self.projects.values_mut());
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

    fn navigate(&mut self, page: Page) -> Task<Message> {
        let flush = self.flush_draft();
        let tab = self.tab_mut();
        tab.page = page;
        tab.pane = None;
        self.draft = None;
        self.adding = None;
        Task::batch([flush, self.load_page()])
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Booted(Ok(me)) => {
                self.conn = Conn::Ready;
                let ws = me.workspace.gid.clone();
                let photo = me.photo.clone();
                self.me = Some(me);
                let shots = if shots::dir().is_some() {
                    Task::perform(tokio::time::sleep(Duration::from_secs(4)), |_| Message::ShotRun(0))
                } else {
                    Task::none()
                };
                Task::batch([
                    Task::perform(ipc::sidebar(ws.clone()), Message::SidebarLoaded),
                    Task::perform(ipc::inbox(ws), Message::InboxLoaded),
                    self.load_page(),
                    self.want_image(photo.as_deref()),
                    shots,
                ])
            }
            Message::Booted(Err(e)) => {
                self.conn = Conn::Failed(e);
                Task::none()
            }
            Message::Retry => {
                self.conn = Conn::Connecting;
                Task::perform(ipc::ensure_daemon(), Message::Booted)
            }
            Message::SidebarLoaded(r) => {
                match r {
                    Ok(s) => self.sidebar = s,
                    Err(e) => self.error = Some(e),
                }
                Task::none()
            }
            Message::MyTasksLoaded(r) => match r {
                Ok(l) => {
                    let photos: Vec<Option<String>> =
                        l.tasks.iter().map(|t| t.assignee.as_ref().and_then(|a| a.photo.clone())).collect();
                    self.my_tasks = Some(l);
                    self.want_images(photos.iter().map(|p| p.as_deref()))
                }
                Err(e) => {
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::ProjectLoaded(gid, r) => match r {
                Ok(l) => {
                    let photos: Vec<Option<String>> =
                        l.tasks.iter().map(|t| t.assignee.as_ref().and_then(|a| a.photo.clone())).collect();
                    self.projects.insert(gid, l);
                    self.want_images(photos.iter().map(|p| p.as_deref()))
                }
                Err(e) => {
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::InboxLoaded(r) => match r {
                Ok(n) => {
                    let photos: Vec<Option<String>> =
                        n.iter().map(|x| x.created_by.as_ref().and_then(|u| u.photo.clone())).collect();
                    self.inbox = Some(n);
                    self.want_images(photos.iter().map(|p| p.as_deref()))
                }
                Err(e) => {
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::TaskLoaded(gid, r) => match r {
                Ok(d) => {
                    let mut photos: Vec<Option<String>> = d.followers.iter().map(|u| u.photo.clone()).collect();
                    photos.extend(d.stories.iter().map(|s| s.created_by.as_ref().and_then(|u| u.photo.clone())));
                    photos.push(d.row.assignee.as_ref().and_then(|a| a.photo.clone()));
                    let editing = self.draft.as_ref().is_some_and(|x| x.gid == gid && (x.title_dirty || x.notes_dirty));
                    if self.tab().pane.as_deref() == Some(gid.as_str()) && !editing {
                        self.set_draft_from(&d);
                    }
                    self.details.insert(gid, d);
                    self.want_images(photos.iter().map(|p| p.as_deref()))
                }
                Err(e) => {
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::ImageLoaded(url, r) => {
                self.pending_images.remove(&url);
                if let Ok(bytes) = r {
                    self.images.insert(url, image::Handle::from_bytes(bytes));
                }
                Task::none()
            }
            Message::Navigate(page) => self.navigate(page),
            Message::SetMode(m) => {
                self.tab_mut().mode = m;
                Task::none()
            }
            Message::OpenTask(gid) => {
                if self.tab().pane.as_deref() == Some(gid.as_str()) {
                    return Task::none();
                }
                let flush = self.flush_draft();
                self.tab_mut().pane = Some(gid.clone());
                if let Some(d) = self.details.get(&gid).cloned() {
                    self.set_draft_from(&d);
                } else {
                    self.draft = None;
                }
                Task::batch([flush, self.load_task(gid)])
            }
            Message::ClosePane => {
                let flush = self.flush_draft();
                self.tab_mut().pane = None;
                self.draft = None;
                flush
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
                    self.set_completed_everywhere(&gid, d.row.completed);
                    self.details.insert(gid, d);
                    Task::none()
                }
                Err(e) => {
                    self.error = Some(e);
                    // 낙관적 반영을 되돌리기 위해 다시 불러온다
                    self.load_page()
                }
            },
            Message::TitleEdited(v) => {
                if let Some(d) = self.draft.as_mut() {
                    d.title = v;
                    d.title_dirty = true;
                }
                Task::none()
            }
            Message::NotesAction(a) => {
                if let Some(d) = self.draft.as_mut() {
                    let edit = a.is_edit();
                    d.notes.perform(a);
                    if edit {
                        d.notes_dirty = true;
                    }
                }
                Task::none()
            }
            Message::FlushDraft => self.flush_draft(),
            Message::CommentEdited(v) => {
                if let Some(d) = self.draft.as_mut() {
                    d.comment = v;
                }
                Task::none()
            }
            Message::CommentSubmit => {
                let Some(d) = self.draft.as_mut() else { return Task::none() };
                let text = d.comment.trim().to_string();
                if text.is_empty() {
                    return Task::none();
                }
                d.comment.clear();
                let g = d.gid.clone();
                Task::perform(ipc::add_comment(g.clone(), text), move |r| Message::CommentAdded(g.clone(), r))
            }
            Message::CommentAdded(gid, r) => match r {
                Ok(story) => {
                    if let Some(d) = self.details.get_mut(&gid) {
                        d.stories.push(story);
                    }
                    Task::none()
                }
                Err(e) => {
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::StartAdd(section) => {
                self.adding = Some((section, String::new()));
                iced::widget::operation::focus(list::ADD_INPUT_ID)
            }
            Message::AddEdited(v) => {
                if let Some(a) = self.adding.as_mut() {
                    a.1 = v;
                }
                Task::none()
            }
            Message::AddCancel => {
                self.adding = None;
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
                };
                // 연속 입력: 같은 섹션에 입력 칸을 다시 연다(Asana 의 Enter 동작)
                self.adding = Some((section, String::new()));
                Task::perform(ipc::create_task(new), Message::Created)
            }
            Message::Created(r) => match r {
                Ok(row) => {
                    let project = match &self.tab().page {
                        Page::Project { gid, .. } => Some(gid.clone()),
                        _ => None,
                    };
                    let target = match project {
                        Some(gid) => self.projects.get_mut(&gid),
                        _ => self.my_tasks.as_mut(),
                    };
                    if let Some(l) = target {
                        l.tasks.push(row);
                    }
                    self.toast = Some(self.s.created_task.to_string());
                    Task::perform(tokio::time::sleep(Duration::from_secs(4)), |_| Message::DismissToast)
                }
                Err(e) => {
                    self.error = Some(e);
                    Task::none()
                }
            },
            Message::SearchEdited(v) => {
                self.search = v;
                Task::none()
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
                self.tabs.remove(i);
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
            Message::Refresh => Task::batch([
                self.load_page(),
                Task::perform(ipc::sidebar(self.workspace()), Message::SidebarLoaded),
            ]),
            Message::OpenUrl(url) => {
                if url.starts_with("https://") || url.starts_with("http://") {
                    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
                }
                Task::none()
            }
            Message::SystemTheme(mode) => {
                self.system_dark = matches!(mode, iced::theme::Mode::Dark);
                self.pal = if self.system_dark { theme::Palette::DARK } else { theme::Palette::LIGHT };
                Task::none()
            }
            Message::Resized(size) => {
                self.width = size.width;
                Task::none()
            }
            Message::Key(key, mods) => self.on_key(key, mods),
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
            Message::Noop => Task::none(),
            Message::ShotRun(i) => {
                if i >= shots::STEPS.len() {
                    return iced::exit();
                }
                let setup = match shots::STEPS[i] {
                    "my-tasks" => self.navigate(Page::MyTasks),
                    "task-pane" => match self.my_tasks.as_ref().and_then(|l| l.tasks.iter().find(|t| !t.projects.is_empty()).or(l.tasks.first())) {
                        Some(t) => {
                            let g = t.gid.clone();
                            self.update(Message::OpenTask(g))
                        }
                        None => Task::none(),
                    },
                    "board" => {
                        let close = self.update(Message::ClosePane);
                        self.tab_mut().mode = ListMode::Board;
                        close
                    }
                    "home" => {
                        self.tab_mut().mode = ListMode::List;
                        self.navigate(Page::Home)
                    }
                    "inbox" => self.navigate(Page::Inbox),
                    "project" => match self.sidebar.favorites.first().or(self.sidebar.projects.first()).cloned() {
                        Some(p) => self.navigate(Page::Project { gid: p.gid, name: p.name }),
                        None => Task::none(),
                    },
                    "dark-my-tasks" => {
                        self.pal = theme::Palette::DARK;
                        self.navigate(Page::MyTasks)
                    }
                    _ => Task::none(),
                };
                Task::batch([setup, Task::perform(tokio::time::sleep(Duration::from_millis(3500)), move |_| Message::ShotTake(i))])
            }
            Message::ShotTake(i) => window::latest()
                .and_then(window::screenshot)
                .map(move |s| Message::ShotSaved(i, s)),
            Message::ShotSaved(i, shot) => {
                if let Some(dir) = shots::dir()
                    && let Err(e) = shots::save(&dir, i, &shot)
                {
                    eprintln!("screenshot save failed: {e}");
                }
                self.update(Message::ShotRun(i + 1))
            }
        }
    }

    fn after_tab_switch(&mut self) -> Task<Message> {
        if let Some(gid) = self.tab().pane.clone()
            && let Some(d) = self.details.get(&gid).cloned()
        {
            self.set_draft_from(&d);
        } else {
            self.draft = None;
        }
        self.load_page()
    }

    fn on_changed(&mut self, c: ipc::Changed) -> Task<Message> {
        let ws = self.workspace();
        match c.resource.as_str() {
            "inbox" => Task::perform(ipc::inbox(ws), Message::InboxLoaded),
            "my-tasks" => Task::perform(ipc::my_tasks(ws), Message::MyTasksLoaded),
            "project" => {
                let g = c.gid.clone();
                Task::perform(ipc::project(c.gid), move |r| Message::ProjectLoaded(g.clone(), r))
            }
            "task" => self.load_task(c.gid),
            _ => Task::none(),
        }
    }

    /// 맥 앱 메뉴의 단축키를 Linux 의 Ctrl 로 옮겼다(CmdOrCtrl+T/W/R, Ctrl+Tab 등).
    fn on_key(&mut self, key: keyboard::Key, m: keyboard::Modifiers) -> Task<Message> {
        use keyboard::key::Named;
        match key.as_ref() {
            keyboard::Key::Named(Named::Escape) => {
                if self.adding.is_some() {
                    self.adding = None;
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
                "t" => self.update(Message::NewTab),
                "w" => self.update(Message::CloseTab(self.active)),
                "r" => self.update(Message::Refresh),
                "b" => self.update(Message::ToggleSidebar),
                d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() && d != "0" => {
                    let n = (d.as_bytes()[0] - b'1') as usize;
                    let idx = if d == "9" { self.tabs.len() - 1 } else { n };
                    self.update(Message::SelectTab(idx))
                }
                _ => Task::none(),
            },
            _ => Task::none(),
        }
    }

    fn watch_key(&self) -> String {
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
            event::listen_with(|ev, status, _| match ev {
                Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
                Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    let wanted = match key.as_ref() {
                        keyboard::Key::Named(keyboard::key::Named::Escape) => true,
                        keyboard::Key::Named(keyboard::key::Named::Tab | keyboard::key::Named::PageDown | keyboard::key::Named::PageUp) => modifiers.control(),
                        keyboard::Key::Character(_) => modifiers.control(),
                        _ => false,
                    };
                    // 입력 위젯이 소비한 일반 키는 무시하되, Ctrl 조합과 Esc 는 통과
                    let _ = status;
                    wanted.then_some(Message::Key(key, modifiers))
                }
                _ => None,
            }),
        ];
        if self.conn == Conn::Ready {
            subs.push(Subscription::run_with(self.watch_key(), ipc::events).map(Message::Changed));
        }
        // 편집 중일 때만 2초 유휴 저장 타이머를 켠다(유휴 리드로우 0 원칙)
        if self.draft.as_ref().is_some_and(|d| d.title_dirty || d.notes_dirty) {
            subs.push(iced::time::every(Duration::from_secs(2)).map(|_| Message::FlushDraft));
        }
        Subscription::batch(subs)
    }

    fn view(&self) -> Element<'_, Message> {
        shell::view(self)
    }
}

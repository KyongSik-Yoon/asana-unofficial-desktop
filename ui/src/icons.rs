//! 16~20px 라인 아이콘. Asana 원본 아이콘 에셋은 쓰지 않고 같은 의미의 형태를 직접 그렸다.

use iced::widget::svg;
use iced::{Color, Length};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Icon {
    Menu,
    Plus,
    Search,
    Help,
    Home,
    CheckCircle,
    CheckCircleFilled,
    Bell,
    Chart,
    Portfolio,
    Goal,
    ChevronDown,
    ChevronRight,
    Close,
    More,
    Like,
    Attach,
    Subtask,
    Link,
    Expand,
    ClosePane,
    Calendar,
    Person,
    Filter,
    Sort,
    Group,
    Options,
    Lock,
    List,
    Board,
    Users,
    Milestone,
    Comment,
    Open,
    Square,
    Refresh,
    ModeWork,
    ModeAgents,
    ModeStrategy,
    ModeKnowledge,
    ModePeople,
    Folder,
    Clipboard,
    Triangle,
    TriangleRight,
    UserPlus,
    Question,
    PRocket,
    PList,
    PMountain,
    PBoard,
    PTimeline,
    PCalendar,
    PPeople,
    PMegaphone,
    PStar,
    Appreciate,
    Pencil,
    LikeFilled,
    Approval,
    DueEmpty,
    Building,
    Share,
    Customize,
    Comment2,
    Emoji,
    At,
    ArrowUp,
    Check,
    ChevronLeft,
    Clock,
    Trash,
    Copy,
    Grip,
    TextStyle,
    Bold,
    Italic,
    Strike,
    Underline,
    Highlight,
    Code,
    Quote,
    NumList,
    CodeBlock,
    H1,
    H2,
    H3,
    EmojiAdd,
    Info,
}

impl Icon {
    /// API 의 project.icon 값을 글리프로.
    pub fn project(name: Option<&str>) -> Icon {
        match name.unwrap_or("list") {
            "rocket" => Icon::PRocket,
            "mountain_flag" | "mountain" => Icon::PMountain,
            "board" => Icon::PBoard,
            "timeline" => Icon::PTimeline,
            "calendar" => Icon::PCalendar,
            "people" | "team" => Icon::PPeople,
            "megaphone" | "annoucement" | "announcement" => Icon::PMegaphone,
            "star" => Icon::PStar,
            _ => Icon::PList,
        }
    }

    pub const ALL: [Icon; 89] = [Icon::Menu, Icon::Plus, Icon::Search, Icon::Help, Icon::Home, Icon::CheckCircle, Icon::CheckCircleFilled, Icon::Bell, Icon::Chart, Icon::Portfolio, Icon::Goal, Icon::ChevronDown, Icon::ChevronRight, Icon::Close, Icon::More, Icon::Like, Icon::Attach, Icon::Subtask, Icon::Link, Icon::Expand, Icon::ClosePane, Icon::Calendar, Icon::Person, Icon::Filter, Icon::Sort, Icon::Group, Icon::Options, Icon::Lock, Icon::List, Icon::Board, Icon::Users, Icon::Milestone, Icon::Comment, Icon::Open, Icon::Square, Icon::Refresh, Icon::ModeWork, Icon::ModeAgents, Icon::ModeStrategy, Icon::ModeKnowledge, Icon::ModePeople, Icon::Folder, Icon::Clipboard, Icon::Triangle, Icon::TriangleRight, Icon::UserPlus, Icon::Question, Icon::PRocket, Icon::PList, Icon::PMountain, Icon::PBoard, Icon::PTimeline, Icon::PCalendar, Icon::PPeople, Icon::PMegaphone, Icon::PStar, Icon::Appreciate, Icon::Pencil, Icon::LikeFilled, Icon::Approval, Icon::DueEmpty, Icon::Building, Icon::Share, Icon::Customize, Icon::Comment2, Icon::Emoji, Icon::At, Icon::ArrowUp, Icon::Check, Icon::ChevronLeft, Icon::Clock, Icon::Trash, Icon::Copy, Icon::Grip, Icon::TextStyle, Icon::Bold, Icon::Italic, Icon::Strike, Icon::Underline, Icon::Highlight, Icon::Code, Icon::Quote, Icon::NumList, Icon::CodeBlock, Icon::H1, Icon::H2, Icon::H3, Icon::EmojiAdd, Icon::Info];

    fn body(self) -> &'static str {
        match self {
            Icon::Menu => r##"<path d="M3 6h18M3 12h18M3 18h18" stroke-width="2"/>"##,
            Icon::Plus => r##"<path d="M12 5v14M5 12h14" stroke-width="2"/>"##,
            Icon::Search => r##"<circle cx="11" cy="11" r="6.5" stroke-width="2"/><path d="M16 16l4.5 4.5" stroke-width="2"/>"##,
            Icon::Help => r##"<circle cx="12" cy="12" r="9" stroke-width="1.8"/><path d="M9.6 9.4a2.5 2.5 0 1 1 3.4 2.3c-.6.3-1 .8-1 1.5v.6" stroke-width="1.8"/><circle cx="12" cy="17" r="1.1" fill="currentColor" stroke="none"/>"##,
            Icon::Home => r##"<path d="M4 10.5L12 4l8 6.5V20a1 1 0 0 1-1 1h-4.5v-6h-5v6H5a1 1 0 0 1-1-1z" stroke-width="1.8"/>"##,
            Icon::CheckCircle => r##"<circle cx="12" cy="12" r="8.5" stroke-width="1.6"/><path d="M8.3 12.3l2.5 2.5 5-5.3" stroke-width="1.6"/>"##,
            Icon::CheckCircleFilled => r##"<circle cx="12" cy="12" r="9.2" fill="currentColor" stroke="none"/><path d="M8.3 12.3l2.5 2.5 5-5.3" stroke="#fff" stroke-width="1.8"/>"##,
            Icon::Bell => r##"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2H4.5z" stroke-width="1.8"/><path d="M10 20.5a2 2 0 0 0 4 0" stroke-width="1.8"/>"##,
            Icon::Chart => r##"<path d="M5 20V11M12 20V5M19 20v-6" stroke-width="2.2"/>"##,
            Icon::Portfolio => r##"<rect x="3.5" y="7" width="17" height="12.5" rx="1.5" stroke-width="1.8"/><path d="M9 7V5.5A1.5 1.5 0 0 1 10.5 4h3A1.5 1.5 0 0 1 15 5.5V7" stroke-width="1.8"/>"##,
            Icon::Goal => r##"<circle cx="12" cy="12" r="8.5" stroke-width="1.8"/><circle cx="12" cy="12" r="4.5" stroke-width="1.8"/><circle cx="12" cy="12" r="1" fill="currentColor"/>"##,
            Icon::ChevronDown => r##"<path d="M7 10l5 5 5-5" stroke-width="2"/>"##,
            Icon::ChevronRight => r##"<path d="M10 7l5 5-5 5" stroke-width="2"/>"##,
            Icon::Close => r##"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11" stroke-width="2"/>"##,
            Icon::More => r##"<circle cx="5.5" cy="12" r="1.6" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none"/><circle cx="18.5" cy="12" r="1.6" fill="currentColor" stroke="none"/>"##,
            Icon::Like => r##"<path d="M7.5 10.5V20H4.5a1 1 0 0 1-1-1v-7.5a1 1 0 0 1 1-1zM7.5 10.5L11 3.5a2 2 0 0 1 2.2 2.3L12.6 9.5h5.6a2 2 0 0 1 2 2.4l-1.3 6.5A2 2 0 0 1 16.9 20H7.5" stroke-width="1.7"/>"##,
            Icon::Attach => r##"<path d="M19.5 11.5l-7.2 7.2a4.6 4.6 0 0 1-6.5-6.5l7.6-7.6a3 3 0 0 1 4.3 4.3l-7.4 7.4a1.5 1.5 0 0 1-2.1-2.1l6.8-6.8" stroke-width="1.7"/>"##,
            Icon::Subtask => r##"<path d="M6 4v13a2 2 0 0 0 2 2h3M6 9h5" stroke-width="1.8"/><rect x="13" y="6.5" width="7" height="5" rx="1.2" stroke-width="1.7"/><rect x="13" y="16.5" width="7" height="5" rx="1.2" stroke-width="1.7"/>"##,
            Icon::Link => r##"<path d="M10 14a4 4 0 0 0 5.7 0l3.2-3.2a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3.2 3.2a4 4 0 0 0 5.7 5.7l1-1" stroke-width="1.8"/>"##,
            Icon::Expand => r##"<path d="M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7" stroke-width="1.8"/>"##,
            Icon::ClosePane => r##"<path d="M4 12h11M11 7l5 5-5 5M20 4v16" stroke-width="1.8"/>"##,
            Icon::Calendar => r##"<rect x="3.5" y="5" width="17" height="15.5" rx="2" stroke-width="1.7"/><path d="M3.5 10h17M8 3v4M16 3v4" stroke-width="1.7"/>"##,
            Icon::Person => r##"<circle cx="12" cy="8.5" r="3.8" stroke-width="1.7"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0" stroke-width="1.7"/>"##,
            Icon::Filter => r##"<path d="M4 6h16M7 12h10M10 18h4" stroke-width="2"/>"##,
            Icon::Sort => r##"<path d="M7 4v16M3.5 16.5L7 20l3.5-3.5M17 20V4M13.5 7.5L17 4l3.5 3.5" stroke-width="1.8"/>"##,
            Icon::Group => r##"<rect x="3.5" y="4" width="17" height="6" rx="1.3" stroke-width="1.7"/><rect x="3.5" y="14" width="17" height="6" rx="1.3" stroke-width="1.7"/>"##,
            Icon::Options => r##"<path d="M4 7h10M18 7h2M4 17h2M10 17h10" stroke-width="1.8"/><circle cx="16" cy="7" r="2" stroke-width="1.8"/><circle cx="8" cy="17" r="2" stroke-width="1.8"/>"##,
            Icon::Lock => r##"<rect x="5" y="10.5" width="14" height="10" rx="2" stroke-width="1.7"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5" stroke-width="1.7"/>"##,
            Icon::List => r##"<path d="M9 6h11M9 12h11M9 18h11" stroke-width="1.8"/><circle cx="4.5" cy="6" r="1.2" fill="currentColor"/><circle cx="4.5" cy="12" r="1.2" fill="currentColor"/><circle cx="4.5" cy="18" r="1.2" fill="currentColor"/>"##,
            Icon::Board => r##"<rect x="3.5" y="4" width="5" height="16" rx="1.3" stroke-width="1.7"/><rect x="10" y="4" width="5" height="11" rx="1.3" stroke-width="1.7"/><rect x="16.5" y="4" width="4" height="7" rx="1.3" stroke-width="1.7"/>"##,
            Icon::Users => r##"<circle cx="9" cy="8.5" r="3.5" stroke-width="1.7"/><path d="M2.5 20a6.5 6.5 0 0 1 13 0" stroke-width="1.7"/><path d="M15.5 5.2a3.5 3.5 0 0 1 0 6.6M18 14.2a6.5 6.5 0 0 1 3.5 5.8" stroke-width="1.7"/>"##,
            Icon::Milestone => r##"<path d="M12 3.5l8.5 8.5-8.5 8.5L3.5 12z" stroke-width="1.7"/>"##,
            Icon::Comment => r##"<path d="M4 5.5h16v11H9l-5 4z" stroke-width="1.7"/>"##,
            Icon::Open => r##"<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5" stroke-width="1.8"/>"##,
            Icon::Square => r##"<rect x="5" y="5" width="14" height="14" rx="3.5" fill="currentColor" stroke="none"/>"##,
            Icon::Refresh => r##"<path d="M20 12a8 8 0 1 1-2.3-5.7M20 4v5h-5" stroke-width="1.8"/>"##,
            Icon::ModeWork => r##"<circle cx="8" cy="8" r="3.6" fill="currentColor" stroke="none"/><circle cx="16" cy="8" r="3.6" fill="currentColor" stroke="none"/><circle cx="8" cy="16" r="3.6" fill="currentColor" stroke="none"/><circle cx="16" cy="16" r="3.6" fill="currentColor" stroke="none"/>"##,
            Icon::ModeAgents => r##"<path d="M4 12h9M10 7l5 5-5 5" stroke-width="2.4"/><path d="M18 5.5l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9z" fill="currentColor" stroke="none"/>"##,
            Icon::ModeStrategy => r##"<path d="M12 4l9 15H3z" fill="currentColor" stroke="none"/>"##,
            Icon::ModeKnowledge => r##"<path d="M4 5.5c2.8-.8 5.4-.6 8 1v13c-2.6-1.6-5.2-1.8-8-1z" fill="currentColor" stroke="none"/><path d="M12 6.5c2.6-1.6 5.2-1.8 8-1v13c-2.8-.8-5.4-.6-8 1z" fill="currentColor" stroke="none" opacity=".75"/>"##,
            Icon::ModePeople => r##"<circle cx="12" cy="8" r="4" fill="currentColor" stroke="none"/><path d="M4 20.5a8 8 0 0 1 16 0z" fill="currentColor" stroke="none"/>"##,
            Icon::Folder => r##"<path d="M3.5 6.5a1 1 0 0 1 1-1h5l2 2h8a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1z" stroke-width="1.7"/>"##,
            Icon::Clipboard => r##"<rect x="5" y="4.5" width="14" height="16" rx="2" stroke-width="1.7"/><path d="M9 4.5V3.5h6v1M8.5 10h7M8.5 14h7" stroke-width="1.7"/>"##,
            Icon::Triangle => r##"<path d="M5 8.5h14L12 16.5z" fill="currentColor" stroke="none"/>"##,
            Icon::TriangleRight => r##"<path d="M8.5 5v14l8-7z" fill="currentColor" stroke="none"/>"##,
            Icon::UserPlus => r##"<circle cx="10" cy="8.5" r="3.5" stroke-width="2"/><path d="M3.5 20a6.5 6.5 0 0 1 13 0M19 8v6M16 11h6" stroke-width="2"/>"##,
            Icon::Question => r##"<path d="M9 9a3 3 0 1 1 4.2 2.8c-.8.4-1.2 1-1.2 1.8v.6" stroke-width="2.4"/><circle cx="12" cy="18" r="1.4" fill="currentColor" stroke="none"/>"##,
            Icon::PRocket => r##"<path d="M12 3c3 2.2 4.5 5.4 4.5 9.2V16h-9v-3.8C7.5 8.4 9 5.2 12 3z" fill="currentColor" stroke="none"/><path d="M7.5 13.5L5 17.5h3M16.5 13.5l2.5 4h-3" fill="currentColor" stroke="none"/><path d="M10.5 18h3l-1.5 3z" fill="currentColor" stroke="none"/>"##,
            Icon::PList => r##"<path d="M9 7h11M9 12h11M9 17h11" stroke-width="2.6"/><circle cx="4.8" cy="7" r="1.6" fill="currentColor" stroke="none"/><circle cx="4.8" cy="12" r="1.6" fill="currentColor" stroke="none"/><circle cx="4.8" cy="17" r="1.6" fill="currentColor" stroke="none"/>"##,
            Icon::PMountain => r##"<path d="M2.5 20l7-11 3.5 5 2.5-3.5 6 9.5z" fill="currentColor" stroke="none"/><path d="M13 3v6M13 3.5h5l-1.2 1.5 1.2 1.5h-5" fill="currentColor" stroke="currentColor" stroke-width="1.4"/>"##,
            Icon::PBoard => r##"<rect x="3" y="4" width="5" height="16" rx="1.2" fill="currentColor" stroke="none"/><rect x="9.5" y="4" width="5" height="11" rx="1.2" fill="currentColor" stroke="none"/><rect x="16" y="4" width="5" height="7" rx="1.2" fill="currentColor" stroke="none"/>"##,
            Icon::PTimeline => r##"<rect x="3" y="5" width="10" height="3.5" rx="1.2" fill="currentColor" stroke="none"/><rect x="8" y="10.25" width="12" height="3.5" rx="1.2" fill="currentColor" stroke="none"/><rect x="5" y="15.5" width="9" height="3.5" rx="1.2" fill="currentColor" stroke="none"/>"##,
            Icon::PCalendar => r##"<rect x="3.5" y="5" width="17" height="15.5" rx="2" fill="currentColor" stroke="none"/><path d="M8 3v4M16 3v4" stroke-width="2"/><path d="M3.5 10h17" stroke="#fff" stroke-width="1.6"/>"##,
            Icon::PPeople => r##"<circle cx="9" cy="8.5" r="3.5" fill="currentColor" stroke="none"/><path d="M2.5 20a6.5 6.5 0 0 1 13 0z" fill="currentColor" stroke="none"/><circle cx="17" cy="9" r="2.8" fill="currentColor" stroke="none"/><path d="M15.5 14a5.5 5.5 0 0 1 6 6h-4.5" fill="currentColor" stroke="none"/>"##,
            Icon::PMegaphone => r##"<path d="M3.5 10v4h3l8 4.5v-13l-8 4.5z" fill="currentColor" stroke="none"/><path d="M17.5 9.5a3.5 3.5 0 0 1 0 5" stroke-width="2"/><path d="M6.5 14.5l1.5 5h2.5l-1-5" fill="currentColor" stroke="none"/>"##,
            Icon::PStar => r##"<path d="M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.8l-5.2 2.8 1-5.8-4.3-4.1 5.9-.9z" fill="currentColor" stroke="none"/>"##,
            // 웹 댓글 칸 "Appreciations": 원 안의 빈 별
            Icon::Appreciate => r##"<circle cx="12" cy="12" r="9" stroke-width="1.6"/><path d="M12 6.8l1.6 3.3 3.6.5-2.6 2.5.6 3.6L12 15l-3.2 1.7.6-3.6-2.6-2.5 3.6-.5z" stroke-width="1.4" stroke-linejoin="round"/>"##,
            Icon::Pencil => r##"<path d="M15.5 4.5l4 4L9 19H5v-4zM13.5 6.5l4 4" stroke-width="1.6" stroke-linejoin="round"/>"##,
            // 내가 좋아요한 작업(웹: 파란 꽉 찬 엄지)
            Icon::LikeFilled => r##"<path d="M7.5 10.5V20H4.5a1 1 0 0 1-1-1v-7.5a1 1 0 0 1 1-1zM7.5 10.5L11 3.5a2 2 0 0 1 2.2 2.3L12.6 9.5h5.6a2 2 0 0 1 2 2.4l-1.3 6.5A2 2 0 0 1 16.9 20H7.5" fill="currentColor" stroke-width="1.2"/>"##,
            // 웹 승인 작업: 도장
            Icon::Approval => r##"<path d="M9.5 4.5a2.5 2.5 0 0 1 5 0c0 1.6-1 2.6-1 4.5v1.5h4.5a1.5 1.5 0 0 1 1.5 1.5v2.5H5V12a1.5 1.5 0 0 1 1.5-1.5H11V9c0-1.9-1.5-2.9-1.5-4.5zM6 18.5h12" stroke-width="1.6" stroke-linejoin="round"/>"##,
            Icon::DueEmpty => r##"<circle cx="12" cy="12" r="10" stroke-width="1.3" stroke-dasharray="2.2 2.2"/><rect x="7.5" y="8" width="9" height="8.5" rx="1.3" stroke-width="1.4"/><path d="M7.5 11h9M10 6.8v2.4M14 6.8v2.4" stroke-width="1.4"/>"##,
            Icon::Building => r##"<rect x="4" y="3.5" width="10" height="17" rx="1" stroke-width="1.6"/><path d="M14 9.5h5.5a.5.5 0 0 1 .5.5v10.5H14M7 7.5h4M7 11h4M7 14.5h4M10 20.5v-3" stroke-width="1.6"/>"##,
            Icon::Share => r##"<rect x="5" y="10.5" width="14" height="10" rx="2" fill="currentColor" stroke="none"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5" stroke-width="2"/>"##,
            Icon::Customize => r##"<rect x="3.5" y="3.5" width="7" height="7" rx="1.5" stroke-width="1.7"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.5" stroke-width="1.7"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.5" stroke-width="1.7"/><path d="M17 13.5v7M13.5 17h7" stroke-width="1.7"/>"##,
            Icon::Comment2 => r##"<path d="M12 4.5c4.6 0 8 2.9 8 6.6s-3.4 6.6-8 6.6c-.9 0-1.7-.1-2.5-.3L5.5 19.5l.9-3.6C4.9 14.7 4 13 4 11.1 4 7.4 7.4 4.5 12 4.5z" stroke-width="1.7"/>"##,
            Icon::Emoji => r##"<circle cx="12" cy="12" r="8.5" stroke-width="1.7"/><circle cx="9" cy="10" r="1.1" fill="currentColor" stroke="none"/><circle cx="15" cy="10" r="1.1" fill="currentColor" stroke="none"/><path d="M8.5 14a4 4 0 0 0 7 0" stroke-width="1.7"/>"##,
            Icon::At => r##"<circle cx="12" cy="12" r="3.5" stroke-width="1.7"/><path d="M15.5 12v1.5a2.5 2.5 0 0 0 5 0V12a8.5 8.5 0 1 0-3.4 6.8" stroke-width="1.7"/>"##,
            Icon::ArrowUp => r##"<path d="M12 19V5M6 11l6-6 6 6" stroke-width="2"/>"##,
            Icon::Check => r##"<path d="M5 12.5l4.5 4.5L19 7.5" stroke-width="2"/>"##,
            Icon::ChevronLeft => r##"<path d="M14 7l-5 5 5 5" stroke-width="2"/>"##,
            Icon::Clock => r##"<circle cx="12" cy="12" r="8.5" stroke-width="1.7"/><path d="M12 7.5V12l3 2" stroke-width="1.7"/>"##,
            Icon::Trash => r##"<path d="M4.5 6.5h15M9.5 6.5V4.5h5v2M6.5 6.5l1 13h9l1-13" stroke-width="1.7"/>"##,
            Icon::Copy => r##"<rect x="8" y="8" width="12" height="12" rx="2" stroke-width="1.7"/><path d="M16 8V5.5A1.5 1.5 0 0 0 14.5 4h-9A1.5 1.5 0 0 0 4 5.5v9A1.5 1.5 0 0 0 5.5 16H8" stroke-width="1.7"/>"##,
            Icon::Grip => r##"<circle cx="9" cy="6" r="1.5" fill="currentColor" stroke="none"/><circle cx="15" cy="6" r="1.5" fill="currentColor" stroke="none"/><circle cx="9" cy="12" r="1.5" fill="currentColor" stroke="none"/><circle cx="15" cy="12" r="1.5" fill="currentColor" stroke="none"/><circle cx="9" cy="18" r="1.5" fill="currentColor" stroke="none"/><circle cx="15" cy="18" r="1.5" fill="currentColor" stroke="none"/>"##,
            Icon::TextStyle => r##"<path d="M3 18 7.5 6h1L13 18M4.6 14h6.8" stroke-width="1.6"/><path d="M15 9h6M15 13.5h6M15 18h6" stroke-width="1.6"/>"##,
            Icon::Bold => r##"<path d="M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z" stroke-width="2"/>"##,
            Icon::Italic => r##"<path d="M10 5h8M6 19h8M14 5l-4 14" stroke-width="1.7"/>"##,
            Icon::Strike => r##"<path d="M4 12h16M16.5 7.5C16 5.8 14.3 5 12 5c-2.8 0-4.5 1.4-4.5 3.3 0 1.2.6 2.1 2 2.7M8 16.5c.5 1.7 2.2 2.5 4.5 2.5 2.8 0 4.5-1.3 4.5-3.2 0-.9-.3-1.6-1-2.1" stroke-width="1.6"/>"##,
            Icon::Underline => r##"<path d="M7 4v7a5 5 0 0 0 10 0V4M5 20h14" stroke-width="1.6"/>"##,
            Icon::Highlight => r##"<path d="m14.5 4.5 5 5-8.5 8.5H6v-5zM4 20h8M12 7l5 5" stroke-width="1.6"/>"##,
            Icon::Code => r##"<path d="m8.5 7-5 5 5 5M15.5 7l5 5-5 5" stroke-width="1.7"/>"##,
            Icon::Quote => r##"<path d="M5 5v14M10 6h10M10 12h10M10 18h7" stroke-width="1.7"/>"##,
            Icon::NumList => r##"<path d="M10 6h10M10 12h10M10 18h10M4 4.5l1.5-.8V9M3.8 14.3c.4-.6 1-.9 1.6-.8.8.1 1.2.7 1 1.4-.2.8-2.6 2.5-2.6 2.5h2.8" stroke-width="1.5"/>"##,
            Icon::CodeBlock => r##"<rect x="3.5" y="4.5" width="17" height="14" rx="2.5" stroke-width="1.6"/><path d="m10 9.5-2.5 2.5 2.5 2.5M14 9.5l2.5 2.5-2.5 2.5" stroke-width="1.6"/>"##,
            Icon::H1 => r##"<path d="M4 5v14M13 5v14M4 12h9M17.5 12.5l2-1.5v8" stroke-width="1.6"/>"##,
            Icon::H2 => r##"<path d="M4 5v14M13 5v14M4 12h9M16.5 12.5c.4-1 1.3-1.5 2.2-1.3 1.2.2 1.7 1.3 1.3 2.3-.5 1.1-3.5 4.5-3.5 4.5H21" stroke-width="1.5"/>"##,
            Icon::H3 => r##"<path d="M4 5v14M13 5v14M4 12h9M16.5 11.5h4l-2.2 2.6c1.5 0 2.5.8 2.5 2s-1 2-2.3 2c-1 0-1.8-.4-2.2-1.1" stroke-width="1.5"/>"##,
            Icon::EmojiAdd => r##"<path d="M19.5 12.5a8 8 0 1 1-8-8" stroke-width="1.7"/><circle cx="8.8" cy="10.8" r="1.1" fill="currentColor" stroke="none"/><circle cx="14.2" cy="10.8" r="1.1" fill="currentColor" stroke="none"/><path d="M8.3 14.3a3.6 3.6 0 0 0 6.4 0" stroke-width="1.6"/><path d="M18.5 2.8v5.4M15.8 5.5h5.4" stroke-width="1.7"/>"##,
            Icon::Info => r##"<circle cx="12" cy="12" r="8.5" stroke-width="1.8"/><path d="M12 11v5.5" stroke-width="2"/><circle cx="12" cy="7.8" r="1.2" fill="currentColor" stroke="none"/>"##,
        }
    }

    fn handle(self) -> svg::Handle {
        static CACHE: OnceLock<Vec<svg::Handle>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                Icon::ALL
                    .iter()
                    .map(|i| {
                        let src = format!(
                            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
                            i.body()
                        );
                        svg::Handle::from_memory(src.into_bytes())
                    })
                    .collect()
            })[self as usize]
            .clone()
    }

    /// 그릴 크기에 맞는 핸들. `+` 는 크기마다 픽셀 격자에 맞춘 도형을 따로 만든다(`plus_svg`).
    fn handle_for(self, size: f32) -> svg::Handle {
        if self != Icon::Plus {
            return self.handle();
        }
        static PLUS: Mutex<Vec<(u32, svg::Handle)>> = Mutex::new(Vec::new());
        let key = size.to_bits();
        let mut cache = PLUS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, h)) = cache.iter().find(|(k, _)| *k == key) {
            return h.clone();
        }
        let h = svg::Handle::from_memory(plus_svg(size).into_bytes());
        cache.push((key, h.clone()));
        h
    }

    pub fn view<'a>(self, size: f32, color: Color) -> svg::Svg<'a> {
        svg(self.handle_for(size))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .style(move |_, _| svg::Style { color: Some(color) })
    }

    pub fn view_hover<'a>(self, size: f32, color: Color, hover: Color) -> svg::Svg<'a> {
        svg(self.handle_for(size))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .style(move |_, st| svg::Style {
                color: Some(if matches!(st, svg::Status::Hovered) { hover } else { color }),
            })
    }
}

/// 픽셀 격자에 맞춘 `+`. 24 viewBox 의 선(굵기 2, 중심 12)을 12~16px 로 줄이면 굵기 1~1.3px 선이
/// 픽셀 경계에 걸쳐 두 픽셀로 반씩 번져 흐린 회색 줄이 된다(이슈 #1). viewBox 를 그릴 크기와 같게 두고
/// 정수 좌표의 사각형 두 개로 그려 배율 1·2 에서 선이 한 픽셀 열에 꽉 차게 한다.
fn plus_svg(size: f32) -> String {
    let s = size.max(1.0);
    let (start, sw, lo, hi) = plus_geom(s);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {s} {s}" fill="currentColor"><rect x="{start}" y="{lo}" width="{sw}" height="{len}"/><rect x="{lo}" y="{start}" width="{len}" height="{sw}"/></svg>"#,
        len = hi - lo
    )
}

/// (선 시작 좌표, 선 굵기, 팔 시작, 팔 끝) — 모두 정수. 굵기·팔 길이는 기존 아이콘 비율(굵기 2/24, 팔 5..19)을 따른다.
fn plus_geom(s: f32) -> (f32, f32, f32, f32) {
    let sw = (s / 12.0).round().max(1.0);
    let start = ((s - sw) / 2.0).floor();
    let arm = (s * 7.0 / 24.0 - sw / 2.0).round().max(1.0);
    (start, sw, (start - arm).max(0.0), (start + sw + arm).min(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plus_is_pixel_aligned_and_symmetric() {
        for s in [10.0f32, 12.0, 14.0, 16.0, 20.0] {
            let (start, sw, lo, hi) = plus_geom(s);
            for v in [start, sw, lo, hi] {
                assert_eq!(v.fract(), 0.0, "size {s}: {v} 가 정수가 아님");
            }
            assert!(sw >= 1.0 && lo >= 0.0 && hi <= s);
            // 가로 팔이 세로 선 기준 좌우 대칭
            assert_eq!(start - lo, hi - (start + sw), "size {s}");
            // 세로 선이 가운데에서 반 픽셀 넘게 벗어나지 않음
            assert!(((start + sw / 2.0) - s / 2.0).abs() <= 0.5, "size {s}");
        }
    }
    #[test]
    fn cache_index_matches_discriminant() {
        for (i, icon) in Icon::ALL.iter().enumerate() {
            assert_eq!(*icon as usize, i);
        }
    }
}

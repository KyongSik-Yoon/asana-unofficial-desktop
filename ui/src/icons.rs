//! 16~20px 라인 아이콘. Asana 원본 아이콘 에셋은 쓰지 않고 같은 의미의 형태를 직접 그렸다.

use iced::widget::svg;
use iced::{Color, Length};
use std::sync::OnceLock;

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
}

impl Icon {
    pub const ALL: [Icon; 36] = [Icon::Menu, Icon::Plus, Icon::Search, Icon::Help, Icon::Home, Icon::CheckCircle, Icon::CheckCircleFilled, Icon::Bell, Icon::Chart, Icon::Portfolio, Icon::Goal, Icon::ChevronDown, Icon::ChevronRight, Icon::Close, Icon::More, Icon::Like, Icon::Attach, Icon::Subtask, Icon::Link, Icon::Expand, Icon::ClosePane, Icon::Calendar, Icon::Person, Icon::Filter, Icon::Sort, Icon::Group, Icon::Options, Icon::Lock, Icon::List, Icon::Board, Icon::Users, Icon::Milestone, Icon::Comment, Icon::Open, Icon::Square, Icon::Refresh];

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

    pub fn view<'a>(self, size: f32, color: Color) -> svg::Svg<'a> {
        svg(self.handle())
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .style(move |_, _| svg::Style { color: Some(color) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_index_matches_discriminant() {
        for (i, icon) in Icon::ALL.iter().enumerate() {
            assert_eq!(*icon as usize, i);
        }
    }
}

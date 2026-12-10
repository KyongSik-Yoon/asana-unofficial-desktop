//! Asana html_notes / html_text(HTML 하위 집합)를 서식 있는 화면으로 그린다.
//! 웹 실측 스타일: 본문 14/22, 굵게 700, 인라인 코드 #8c7500 + 회색 배경 r4, 작업·멘션·댓글 링크 알약, 인라인 이미지, 표.

use crate::theme::{self, Palette};
use crate::{App, Message};
use iced::font::{Style as FontStyle, Weight};
use iced::widget::text::{LineHeight, Span};
use iced::widget::{button, column, container, rich_text, row, space, span};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Pixels};

#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    Task(String),
    User(String),
    Project(String),
    Story(String, String), // (gid, url)
    Url(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inline {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub mark: bool,
    pub link: Option<Link>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Para(Vec<Inline>),
    Heading(u8, Vec<Inline>),
    Item { ordered: bool, index: usize, level: usize, content: Vec<Inline> },
    Quote(Vec<Inline>),
    Pre(String),
    Image { gid: Option<String>, src: String, alt: String },
    Table { rows: Vec<Vec<Vec<Inline>>> },
    Rule,
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            e if e.starts_with("#x") || e.starts_with("#X") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32),
            e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// 속성 이름 앞 경계를 확인하고 큰따옴표/작은따옴표 모두 파싱한다(data-href 가 href 로 오매칭되지 않게).
fn attr(tag: &str, name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let nb = name.as_bytes();
    let mut i = 0;
    while i + nb.len() + 2 <= bytes.len() {
        if let Some(pos) = tag[i..].find(name) {
            let at = i + pos;
            let boundary = at > 0 && bytes[at - 1].is_ascii_whitespace();
            let after = at + nb.len();
            if boundary && after + 1 < bytes.len() && bytes[after] == b'=' {
                let q = bytes[after + 1];
                if q == b'"' || q == b'\'' {
                    let val_start = after + 2;
                    if let Some(end) = tag[val_start..].find(q as char) {
                        return Some(decode_entities(&tag[val_start..val_start + end]));
                    }
                }
            }
            i = at + 1;
        } else {
            break;
        }
    }
    None
}

#[derive(Default, Clone)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    code: bool,
    mark: bool,
    link: Option<Link>,
}

pub fn parse(html: &str) -> Vec<Block> {
    let body = html.trim();
    let body = body.strip_prefix("<body>").unwrap_or(body);
    let body = body.strip_suffix("</body>").unwrap_or(body);
    let mut blocks = Vec::new();
    let mut cur: Vec<Inline> = Vec::new();
    let mut stack: Vec<Style> = vec![Style::default()];
    // (ordered, next index)
    let mut lists: Vec<(bool, usize)> = Vec::new();
    let mut in_item: Option<(bool, usize, usize)> = None;
    let mut heading: Option<u8> = None;
    let mut quote = false;
    let mut pre: Option<String> = None;
    let mut table_rows: Option<Vec<Vec<Vec<Inline>>>> = None;
    let mut in_cell = false;

    let flush = |blocks: &mut Vec<Block>, cur: &mut Vec<Inline>, in_item: &Option<(bool, usize, usize)>, heading: Option<u8>, quote: bool, force: bool| {
        if cur.is_empty() && !force {
            return;
        }
        let content = std::mem::take(cur);
        if let Some((ordered, index, level)) = *in_item {
            blocks.push(Block::Item { ordered, index, level, content });
        } else if let Some(h) = heading {
            blocks.push(Block::Heading(h, content));
        } else if quote {
            blocks.push(Block::Quote(content));
        } else {
            blocks.push(Block::Para(content));
        }
    };

    let mut rest = body;
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('<') {
            let Some(end) = stripped.find('>') else { break };
            let tag = &stripped[..end];
            rest = &stripped[end + 1..];
            let closing = tag.starts_with('/');
            let self_closing = tag.trim_end().ends_with('/');
            let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_ascii_lowercase();
            if let Some(p) = pre.as_mut() {
                if closing && name == "pre" {
                    blocks.push(Block::Pre(std::mem::take(p)));
                    pre = None;
                }
                continue;
            }
            let top = stack.last().cloned().unwrap_or_default();
            match (name.as_str(), closing) {
                ("strong" | "b", false) => stack.push(Style { bold: true, ..top }),
                ("em" | "i", false) => stack.push(Style { italic: true, ..top }),
                ("u", false) => stack.push(Style { underline: true, ..top }),
                ("s" | "strike" | "del", false) => stack.push(Style { strike: true, ..top }),
                ("code", false) => stack.push(Style { code: true, ..top }),
                ("mark", false) => stack.push(Style { mark: true, ..top }),
                ("a", false) => {
                    let href = attr(tag, "href");
                    let link = match (attr(tag, "data-asana-type").as_deref(), attr(tag, "data-asana-gid")) {
                        (Some("task"), Some(g)) => Some(Link::Task(g)),
                        (Some("user"), Some(g)) => Some(Link::User(g)),
                        (Some("project"), Some(g)) => Some(Link::Project(g)),
                        (Some("comment_envelope") | Some("story"), Some(g)) => Some(Link::Story(g, href.unwrap_or_default())),
                        (None, Some(g)) => Some(Link::User(g)),
                        _ => href.map(Link::Url),
                    };
                    if self_closing {
                        if let Some(link) = link {
                            cur.push(Inline {
                                text: String::new(),
                                bold: top.bold,
                                italic: top.italic,
                                underline: top.underline,
                                strike: top.strike,
                                code: top.code,
                                mark: top.mark,
                                link: Some(link),
                            });
                        }
                    } else {
                        stack.push(Style { link, ..top });
                    }
                }
                ("strong" | "b" | "em" | "i" | "u" | "s" | "strike" | "del" | "code" | "mark" | "a", true) => {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                }
                ("img", false) => {
                    let src = attr(tag, "data-thumbnail-url").or_else(|| attr(tag, "src")).unwrap_or_default();
                    let gid = attr(tag, "data-asana-gid");
                    let alt = attr(tag, "alt")
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "image".into());
                    if !src.is_empty() || gid.is_some() {
                        if !in_cell {
                            flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                            blocks.push(Block::Image { gid, src, alt });
                        } else {
                            cur.push(Inline { text: format!("[{alt}]"), link: (!src.is_empty()).then_some(Link::Url(src)), ..Default::default() });
                        }
                    }
                }
                ("table", false) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    table_rows = Some(Vec::new());
                }
                ("table", true) => {
                    if let Some(mut rows) = table_rows.take() {
                        rows.retain(|r| !r.is_empty());
                        if !rows.is_empty() {
                            let max_cols = rows.iter().map(Vec::len).max().unwrap_or(0);
                            for r in &mut rows {
                                r.resize_with(max_cols, Vec::new);
                            }
                            blocks.push(Block::Table { rows });
                        }
                    }
                    in_cell = false;
                }
                ("tr", false) => {
                    if let Some(rows) = table_rows.as_mut() {
                        rows.push(Vec::new());
                    }
                }
                ("td" | "th", false) => {
                    if table_rows.is_some() {
                        in_cell = true;
                        cur.clear();
                        if name == "th" {
                            stack.push(Style { bold: true, ..top });
                        }
                    }
                }
                ("td" | "th", true) => {
                    if in_cell {
                        if name == "th" && stack.len() > 1 {
                            stack.pop();
                        }
                        if let Some(row_cells) = table_rows.as_mut().and_then(|r| r.last_mut()) {
                            row_cells.push(std::mem::take(&mut cur));
                        }
                        in_cell = false;
                    }
                }
                ("p" | "div", false) => {
                    if !in_cell {
                        flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    }
                }
                ("p" | "div", true) => {
                    if !in_cell {
                        flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    }
                }
                ("ul" | "ol", false) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    if in_item.is_some() {
                        in_item = None;
                    }
                    lists.push((name == "ol", 1));
                }
                ("ul" | "ol", true) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    in_item = None;
                    lists.pop();
                }
                ("li", false) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    let level = lists.len().saturating_sub(1);
                    if let Some((ordered, idx)) = lists.last_mut() {
                        in_item = Some((*ordered, *idx, level));
                        *idx += 1;
                    }
                }
                ("li", true) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    in_item = None;
                }
                ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    heading = Some(name.as_bytes()[1] - b'0');
                }
                ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, true);
                    heading = None;
                }
                ("blockquote", false) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    quote = true;
                }
                ("blockquote", true) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    quote = false;
                }
                ("pre", false) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    pre = Some(String::new());
                }
                ("hr", _) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    blocks.push(Block::Rule);
                }
                ("br", _) => {
                    if in_cell {
                        cur.push(Inline { text: " ".into(), ..Default::default() });
                    } else {
                        flush(&mut blocks, &mut cur, &in_item, heading, quote, true);
                    }
                }
                _ => {}
            }
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let raw = decode_entities(&rest[..end]);
            rest = &rest[end..];
            if let Some(p) = pre.as_mut() {
                p.push_str(&raw);
                continue;
            }
            if table_rows.is_some() && !in_cell {
                continue;
            }
            let style = stack.last().cloned().unwrap_or_default();
            let mut parts = raw.split('\n').peekable();
            while let Some(part) = parts.next() {
                if !part.is_empty() {
                    cur.push(Inline {
                        text: part.to_string(),
                        bold: style.bold,
                        italic: style.italic,
                        underline: style.underline,
                        strike: style.strike,
                        code: style.code,
                        mark: style.mark,
                        link: style.link.clone(),
                    });
                }
                if parts.peek().is_some() {
                    if in_cell {
                        cur.push(Inline { text: " ".into(), ..Default::default() });
                    } else if in_item.is_none() && lists.is_empty() {
                        // 목록 사이의 줄바꿈은 무시(웹과 같이 빈 줄을 만들지 않음)
                        flush(&mut blocks, &mut cur, &in_item, heading, quote, true);
                    }
                }
            }
        }
    }
    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
    blocks
}

/// 인라인 이미지 URL 목록(데몬 이미지 프록시로 미리 불러올 대상)
pub fn image_urls(blocks: &[Block], inline_map: &std::collections::HashMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for b in blocks {
        if let Block::Image { gid, src, .. } = b {
            let url = gid.as_ref().and_then(|g| inline_map.get(g)).cloned().unwrap_or_else(|| src.clone());
            if !url.is_empty() {
                out.push(url);
            }
        }
    }
    out
}

fn resolve_user_name<'a>(app: &'a App, gid: &str) -> Option<&'a str> {
    app.me
        .as_ref()
        .filter(|m| m.gid == gid && !m.name.is_empty())
        .map(|m| m.name.as_str())
        .or_else(|| {
            app.my_tasks
                .as_ref()
                .and_then(|l| l.tasks.iter().find_map(|t| t.assignee.as_ref().filter(|u| u.gid == gid && !u.name.is_empty()).map(|u| u.name.as_str())))
        })
        .or_else(|| {
            app.details.values().find_map(|d| {
                d.row
                    .assignee
                    .as_ref()
                    .filter(|u| u.gid == gid && !u.name.is_empty())
                    .map(|u| u.name.as_str())
                    .or_else(|| d.row.followers.iter().find(|u| u.gid == gid && !u.name.is_empty()).map(|u| u.name.as_str()))
            })
        })
}

fn spans<'a>(app: &'a App, inlines: &'a [Inline], size: f32, base_bold: bool) -> Vec<Span<'a, Link, Font>> {
    let pal: Palette = app.pal;
    let mut out = Vec::with_capacity(inlines.len() * 2);
    let mut prev_pill = false;
    let style_span = |text: String, i: &Inline, font: Font| -> Span<'a, Link, Font> {
        let mut s = span(text).font(font).size(size).underline(i.underline).strikethrough(i.strike);
        s = match &i.link {
            Some(Link::Task(_) | Link::User(_) | Link::Project(_) | Link::Story(..)) => s
                .color(pal.text)
                .background(pal.bg_medium)
                .border(Border { radius: 4.0.into(), width: 0.5, color: pal.border })
                .padding(Padding::from([1, 5])),
            Some(Link::Url(_)) => s.color(pal.primary_text),
            None if i.code => s
                .color(if pal.dark { pal.warning_text } else { Color::from_rgb8(0x8c, 0x75, 0x00) })
                .background(pal.bg_strong)
                .border(Border { radius: 4.0.into(), ..Border::default() })
                .padding(Padding::from([0, 4])),
            // 웹 --color-richtext-highlight-background
            None if i.mark => s.color(pal.text).background(if pal.dark { Color::from_rgb8(0x5c, 0x45, 0x2b) } else { Color::from_rgb8(0xfe, 0xed, 0xd9) }),
            None => s.color(pal.text),
        };
        s.link_maybe(i.link.clone())
    };
    for i in inlines {
        let is_pill = matches!(i.link, Some(Link::Task(_) | Link::User(_) | Link::Project(_) | Link::Story(..)));
        // 웹처럼 연속된 멘션/객체 알약(@Ryan@Sam@Aaron) 사이에 작은 간격을 준다
        if prev_pill && is_pill {
            out.push(span(" ").size(size));
        }
        let base_font = if i.code {
            crate::theme::mono()
        } else if i.bold || base_bold {
            theme::font(Weight::Bold)
        } else {
            theme::regular()
        };
        let label = match &i.link {
            Some(Link::User(gid)) if i.text.is_empty() => match resolve_user_name(app, gid) {
                Some(name) => format!("@{name}"),
                None => format!("@{gid}"),
            },
            Some(Link::User(_)) if !i.text.starts_with('@') => format!("@{}", i.text),
            Some(Link::Story(..)) if i.text.is_empty() || i.text.starts_with("http") => {
                if app.lang == crate::i18n::Lang::Ko { "💬 댓글 링크".into() } else { "💬 Comment".into() }
            }
            Some(Link::Task(gid)) => {
                let text = if i.text.is_empty() {
                    app.details
                        .get(gid)
                        .map(|d| d.row.name.clone())
                        .or_else(|| app.my_tasks.as_ref().and_then(|l| l.tasks.iter().find(|t| t.gid == *gid)).map(|t| t.name.clone()))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("#{gid}"))
                } else {
                    i.text.clone()
                };
                let badge = app
                    .details
                    .get(gid)
                    .and_then(|d| d.row.custom_status.as_ref())
                    .or_else(|| app.my_tasks.as_ref().and_then(|l| l.tasks.iter().find(|t| t.gid == *gid)).and_then(|t| t.custom_status.as_ref()))
                    .map(|s| if s.abbr.is_empty() { s.name.chars().take(1).collect() } else { s.abbr.clone() });
                match badge {
                    Some(b) => format!("[{b}] {text}"),
                    None => text,
                }
            }
            Some(Link::Project(gid)) => {
                let text = if i.text.is_empty() {
                    app.sidebar
                        .projects
                        .iter()
                        .chain(app.sidebar.favorites.iter())
                        .find(|p| p.gid == *gid && !p.name.is_empty())
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| gid.clone())
                } else {
                    i.text.clone()
                };
                format!("▪ {text}")
            }
            _ => i.text.clone(),
        };
        // 한글+라틴 혼합 이탤릭 스팬(*Hello 세계*)에서 라틴 구간만 기울이고 한글은 보통 글꼴로 유지한다.
        if i.italic && !i.code && !is_pill {
            let runs = crate::livefmt::split_italic_runs(&label);
            if runs.len() > 1 {
                for (r, safe) in runs {
                    let mut font = base_font;
                    if safe {
                        font.style = FontStyle::Italic;
                    }
                    out.push(style_span(label[r].to_string(), i, font));
                }
                prev_pill = is_pill;
                continue;
            }
        }
        let mut font = base_font;
        if i.italic && !i.code && label.chars().all(crate::livefmt::is_italic_safe_char) {
            font.style = FontStyle::Italic;
        }
        out.push(style_span(label, i, font));
        prev_pill = is_pill;
    }
    out
}

fn para<'a>(app: &'a App, inlines: &'a [Inline], size: f32, lh: f32, bold: bool) -> Element<'a, Message> {
    if inlines.is_empty() {
        return space().height(Length::Fixed(lh)).into();
    }
    rich_text(spans(app, inlines, size, bold))
        .line_height(LineHeight::Absolute(Pixels(lh)))
        .on_link_click(Message::HtmlLink)
        .into()
}

pub fn view<'a>(app: &'a App, blocks: &'a [Block]) -> Element<'a, Message> {
    view_with_images(app, blocks, None)
}

pub fn view_with_images<'a>(app: &'a App, blocks: &'a [Block], inline_map: Option<&'a std::collections::HashMap<String, String>>) -> Element<'a, Message> {
    let pal = app.pal;
    let mut col = column![].spacing(2);
    for b in blocks {
        let el: Element<Message> = match b {
            Block::Para(i) => para(app, i, 14.0, 22.0, false),
            Block::Heading(1, i) => container(para(app, i, 20.0, 28.0, true)).padding([4, 0]).into(),
            Block::Heading(2, i) => container(para(app, i, 16.0, 24.0, true)).padding([2, 0]).into(),
            Block::Heading(3, i) => para(app, i, 14.0, 22.0, true),
            Block::Heading(_, i) => para(app, i, 13.0, 20.0, true),
            Block::Item { ordered, index, level, content } => {
                let marker = if *ordered { format!("{index}.") } else if level % 2 == 0 { "•".into() } else { "◦".into() };
                let marker_w = if *ordered { 20.0 } else { 14.0 };
                row![
                    container(crate::widgets::t(marker, (14.0, 22.0), pal.text, theme::regular())).width(Length::Fixed(marker_w)),
                    container(para(app, content, 14.0, 22.0, false)).width(Length::Fill),
                ]
                .padding(Padding { left: 10.0 + *level as f32 * 20.0, ..Padding::ZERO })
                .width(Length::Fill)
                .into()
            }
            Block::Quote(i) => container(para(app, i, 14.0, 22.0, false))
                .padding(Padding { top: 2.0, bottom: 2.0, left: 12.0, right: 0.0 })
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(if pal.dark { Color::from_rgba(1.0, 1.0, 1.0, 0.03) } else { Color::from_rgba(0.0, 0.0, 0.0, 0.02) })),
                    border: Border { width: 1.0, color: pal.border_strong, radius: 4.0.into() },
                    ..Default::default()
                })
                .into(),
            Block::Pre(text) => container(crate::widgets::t(text.as_str(), (13.0, 20.0), pal.text, crate::theme::mono()).wrapping(iced::widget::text::Wrapping::Word))
                .padding(12)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(pal.bg_medium)),
                    border: Border { radius: 4.0.into(), ..Border::default() },
                    ..Default::default()
                })
                .into(),
            Block::Image { gid, src, alt } => {
                let url = gid.as_ref().and_then(|g| inline_map.and_then(|m| m.get(g))).map(String::as_str).unwrap_or(src.as_str());
                let open_url = if !url.is_empty() { url.to_string() } else { src.clone() };
                match app.cached_image(url).or_else(|| app.cached_image(src.as_str())) {
                    Some(h) => button(
                        container(iced::widget::image(h.clone()).content_fit(iced::ContentFit::ScaleDown))
                            .max_width(560.0)
                            .max_height(320.0)
                            .clip(true),
                    )
                    .on_press(Message::OpenUrl(open_url))
                    .padding(4)
                    .style(move |_, st| button::Style {
                        background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg_medium })),
                        border: Border { radius: 6.0.into(), width: 1.0, color: pal.border },
                        ..Default::default()
                    })
                    .into(),
                    None => button(
                        row![
                            crate::icons::Icon::Attach.view(14.0, pal.icon),
                            crate::widgets::t(if alt.trim().is_empty() { "image" } else { alt.as_str() }, crate::theme::ty::SMALL, pal.text_weak, theme::regular()),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::OpenUrl(open_url))
                    .padding([8, 12])
                    .style(move |_, st| button::Style {
                        background: Some(Background::Color(if matches!(st, button::Status::Hovered) { pal.bg_hover } else { pal.bg_medium })),
                        border: Border { radius: 6.0.into(), width: 1.0, color: pal.border },
                        ..Default::default()
                    })
                    .into(),
                }
            }
            Block::Table { rows } => {
                let max_cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
                let mut tcol = column![].spacing(0);
                for (ri, rcells) in rows.iter().enumerate() {
                    let mut trow = row![].spacing(0);
                    for ci in 0..max_cols {
                        let cell = rcells.get(ci).map(Vec::as_slice).unwrap_or(&[]);
                        trow = trow.push(
                            container(para(app, cell, 13.0, 20.0, ri == 0))
                                .padding([6, 8])
                                .width(Length::FillPortion(1))
                                .style(move |_| container::Style {
                                    background: (ri == 0).then_some(Background::Color(pal.bg_medium)),
                                    border: Border { width: 0.5, color: pal.border, ..Border::default() },
                                    ..Default::default()
                                }),
                        );
                    }
                    tcol = tcol.push(trow);
                }
                container(tcol)
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        border: Border { width: 1.0, color: pal.border, radius: 4.0.into() },
                        ..Default::default()
                    })
                    .into()
            }
            Block::Rule => container(crate::widgets::divider(pal.border)).padding([8, 0]).width(Length::Fill).into(),
        };
        col = col.push(el);
    }
    col.into()
}

/// 수신함 카드용 짧은 서식 본문(최대 max_blocks 블록만, 클릭 시 링크 동작)
pub fn view_preview<'a>(app: &'a App, blocks: &'a [Block], max_blocks: usize) -> Element<'a, Message> {
    let slice = if blocks.len() > max_blocks { &blocks[..max_blocks] } else { blocks };
    view_with_images(app, slice, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_asana_subset() {
        let html = "<body>첫 줄 &amp; <strong>굵게</strong> <code>x = 1</code>\n<a href=\"https://ex.com\">링크</a>\n<ul><li>항목 <a data-asana-gid=\"42\" data-asana-type=\"task\">작업</a></li><li>둘</li></ul>\n<ol><li>하나</li><li>둘</li></ol></body>";
        let b = parse(html);
        let Block::Para(p0) = &b[0] else { panic!("{b:?}") };
        assert_eq!(p0[0].text, "첫 줄 & ");
        assert!(p0[1].bold && p0[1].text == "굵게");
        assert!(p0[3].code);
        let Block::Para(p1) = &b[1] else { panic!("{b:?}") };
        assert_eq!(p1[0].link, Some(Link::Url("https://ex.com".into())));
        let items: Vec<_> = b.iter().filter(|x| matches!(x, Block::Item { .. })).collect();
        assert_eq!(items.len(), 4);
        let Block::Item { ordered, content, .. } = items[0] else { panic!() };
        assert!(!ordered);
        assert_eq!(content[1].link, Some(Link::Task("42".into())));
        let Block::Item { ordered, index, .. } = items[3] else { panic!() };
        assert!(*ordered && *index == 2);
    }

    #[test]
    fn parses_img_table_and_story_link() {
        let html = r#"<body><img src="https://x/a.png" data-asana-gid="99" alt="shot.png"/><table><tr><th>H1</th><th>H2</th></tr><tr><td>A</td><td>B</td></tr></table><a href="https://app.asana.com/1/x/comment/1" data-asana-gid="77" data-asana-type="comment_envelope">https://app.asana.com/1/x/comment/1</a></body>"#;
        let b = parse(html);
        assert!(matches!(&b[0], Block::Image { gid: Some(g), .. } if g == "99"));
        assert!(matches!(&b[1], Block::Table { rows } if rows.len() == 2 && rows[0].len() == 2));
        let Block::Para(p) = &b[2] else { panic!("{b:?}") };
        assert!(matches!(&p[0].link, Some(Link::Story(g, _)) if g == "77"));
    }

    #[test]
    fn attr_respects_word_boundary() {
        assert_eq!(attr(r#"a data-href="bad" href="good""#, "href").as_deref(), Some("good"));
        assert_eq!(attr(r#"a href='single'"#, "href").as_deref(), Some("single"));
    }

    #[test]
    fn plain_text_paragraphs_and_blank_lines() {
        let b = parse("<body>a\n\nb</body>");
        assert_eq!(b.len(), 3);
        assert_eq!(b[1], Block::Para(vec![]));
    }

    #[test]
    fn parses_self_closing_mentions_h4_to_h6_ragged_tables_and_empty_img_alt() {
        let html = r#"<body>안녕 <a data-asana-gid="123"/> 및 <a data-asana-gid="456" data-asana-type="task"/><h4>소제목4</h4><h6>소제목6</h6><table><tr><th>A</th><th>B</th><th>C</th></tr><tr><td>1</td></tr></table><img src="https://x/a.png" alt="   "/></body>"#;
        let b = parse(html);
        let Block::Para(p) = &b[0] else { panic!("{b:?}") };
        assert!(p.iter().any(|i| i.link == Some(Link::User("123".into()))), "self-closing mention preserved: {p:?}");
        assert!(p.iter().any(|i| i.link == Some(Link::Task("456".into()))), "self-closing task mention preserved: {p:?}");
        assert!(matches!(&b[1], Block::Heading(4, c) if c[0].text == "소제목4"));
        assert!(matches!(&b[2], Block::Heading(6, c) if c[0].text == "소제목6"));
        let Block::Table { rows } = &b[3] else { panic!("{b:?}") };
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].len(), 3);
        assert_eq!(rows[1].len(), 3, "short row padded to match max columns");
        assert!(rows[1][1].is_empty() && rows[1][2].is_empty());
        assert!(matches!(&b[4], Block::Image { alt, .. } if alt == "image"), "empty alt falls back to 'image'");
    }
}

/// 설명 편집용: 블록을 댓글과 같은 표시 문법으로 바꾼다(fmt.rs 의 반대).
/// 반환: (표시 글, 멘션·작업 링크(이름, gid), 되돌려도 잃는 것이 없는지).
/// 표·이미지·중첩 목록·강조(mark)·h3 이상은 작업 설명 html 로 되돌릴 수 없어 false.
pub fn to_markup(raw: &str, blocks: &[Block]) -> (String, Vec<(String, String)>, bool) {
    to_markup_inner(raw, blocks, false)
}

fn to_markup_inner(raw: &str, blocks: &[Block], for_comment: bool) -> (String, Vec<(String, String)>, bool) {
    let mut ok = !["<img", "<table", "<object", "<iframe"].iter().any(|t| raw.contains(t));
    let mut mentions: Vec<(String, String)> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut inl = |items: &[Inline], ok: &mut bool| -> String {
        let mut s = String::new();
        for i in items {
            let mut t = i.text.clone();
            match &i.link {
                Some(Link::User(g)) | Some(Link::Task(g)) | Some(Link::Project(g)) => {
                    // 웹 알약 글("@Sam", 작업 이름) → "@이름"(저장할 때 <a data-asana-gid/> 로 돌아간다)
                    let name = t.trim_start_matches('@').trim().to_string();
                    if name.is_empty() {
                        *ok = false;
                        t.clear();
                    } else {
                        if !mentions.iter().any(|(_, x)| x == g) {
                            mentions.push((name.clone(), g.clone()));
                        }
                        t = format!("@{name}");
                    }
                }
                Some(Link::Story(_, u)) => t = u.clone(),
                Some(Link::Url(u)) => {
                    t = if t == *u && crate::fmt::is_auto_url(u) { u.clone() } else { format!("[{t}]({u})") };
                }
                None => {}
            }
            if i.code {
                t = format!("`{t}`");
            }
            if i.mark {
                if for_comment {
                    t = format!("=={t}==");
                } else {
                    *ok = false;
                }
            }
            if i.strike {
                t = format!("~~{t}~~");
            }
            if i.underline {
                t = format!("__{t}__");
            }
            if i.italic {
                t = format!("*{t}*");
            }
            if i.bold {
                t = format!("**{t}**");
            }
            s.push_str(&t);
        }
        s
    };
    let max_heading = if for_comment { 3 } else { 2 };
    for b in blocks {
        match b {
            Block::Para(c) => lines.push(inl(c, &mut ok)),
            Block::Heading(h, c) => {
                if *h > max_heading {
                    ok = false;
                }
                lines.push(format!("{} {}", "#".repeat((*h).min(max_heading) as usize), inl(c, &mut ok)));
            }
            Block::Item { ordered, index, level, content } => {
                let indent = "  ".repeat(*level);
                let m = if *ordered { format!("{index}. ") } else { "- ".into() };
                lines.push(format!("{indent}{m}{}", inl(content, &mut ok)));
            }
            Block::Quote(c) => lines.push(format!("> {}", inl(c, &mut ok))),
            Block::Pre(t) => {
                lines.push("```".into());
                lines.extend(t.lines().map(str::to_string));
                lines.push("```".into());
            }
            Block::Image { .. } | Block::Table { .. } => {
                ok = false;
            }
            Block::Rule => lines.push("---".into()),
        }
    }
    (lines.join("\n"), mentions, ok)
}

#[cfg(test)]
mod markup_tests {
    use super::*;

    #[test]
    fn round_trip_through_notes_html() {
        let raw = r#"<body><h1>제목</h1>첫 줄 <strong>굵게</strong> <em>기울임</em> <a href="https://x.io">링크</a>
<ul><li>하나</li><li>둘 <code>c</code></li></ul><blockquote>인용</blockquote><a href="https://app.asana.com/0/0/9/f" data-asana-gid="9" data-asana-type="task">작업 A</a> <a data-asana-gid="7" data-asana-type="user">@Sam</a><hr/></body>"#;
        let blocks = parse(raw);
        let (md, mentions, ok) = to_markup(raw, &blocks);
        assert!(ok, "{md}");
        assert!(md.contains("# 제목") && md.contains("**굵게**") && md.contains("[링크](https://x.io)") && md.contains("- 하나") && md.contains("> 인용") && md.contains("@작업 A") && md.contains("@Sam") && md.contains("---"), "{md}");
        assert_eq!(mentions, vec![("작업 A".to_string(), "9".to_string()), ("Sam".to_string(), "7".to_string())]);
        let back = crate::fmt::to_notes_html(&md, &mentions).unwrap();
        assert!(back.contains("<h1>제목</h1>") && back.contains("<strong>굵게</strong>") && back.contains(r#"<a data-asana-gid="9"/>"#) && back.contains("<hr/>") && back.contains("<li>하나</li>"), "{back}");
        // 다시 읽은 글은 같은 표시 글
        let (md2, _, _) = to_markup(&back, &parse(&back));
        assert_eq!(md2.replace("@작업 A", "").replace("@Sam", ""), md.replace("@작업 A", "").replace("@Sam", ""));
    }

    #[test]
    fn nested_lists_round_trip() {
        let raw = "<body><ul><li>상위<ul><li>하위</li></ul></li><li>다음</li></ul></body>";
        let blocks = parse(raw);
        let (md, mentions, ok) = to_markup(raw, &blocks);
        assert!(ok, "{md}");
        assert_eq!(md, "- 상위\n  - 하위\n- 다음");
        let back = crate::fmt::to_notes_html(&md, &mentions).unwrap();
        assert_eq!(back, raw);
    }

    #[test]
    fn lossy_content_stays_read_only() {
        for raw in [r#"<body><table><tr><td>a</td></tr></table></body>"#, "<body><mark>m</mark></body>", "<body><h3>x</h3></body>"] {
            let (_, _, ok) = to_markup(raw, &parse(raw));
            assert!(!ok, "{raw}");
        }
    }
}

/// 댓글 인라인 편집 초기 상태.
#[derive(Debug, Clone, PartialEq)]
pub struct CommentEdit {
    pub text: String,
    pub mentions: Vec<(String, String)>,
    /// 원래 평문 댓글인데 글자 그대로의 `*`, `__`, `- ` 등이 있어 서식 변환 없이 평문(`text`)으로 저장해야 함
    pub plain_only: bool,
}

fn blocks_are_plain(blocks: &[Block]) -> bool {
    blocks.iter().all(|b| match b {
        Block::Para(v) => v.iter().all(|i| !i.bold && !i.italic && !i.underline && !i.strike && !i.code && !i.mark && i.link.is_none()),
        _ => false,
    })
}

fn norm_inlines(v: &[Inline]) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::with_capacity(v.len());
    for i in v {
        let mut item = i.clone();
        if let Some(Link::User(g) | Link::Task(g) | Link::Project(g)) = &item.link {
            item.text.clear();
            item.link = Some(Link::User(g.clone()));
        } else if item.text.is_empty() {
            continue;
        }
        if let Some(prev) = out.last_mut()
            && prev.link.is_none()
            && item.link.is_none()
            && prev.bold == item.bold
            && prev.italic == item.italic
            && prev.underline == item.underline
            && prev.strike == item.strike
            && prev.code == item.code
            && prev.mark == item.mark
        {
            prev.text.push_str(&item.text);
        } else {
            out.push(item);
        }
    }
    out
}

fn norm_blocks(bs: &[Block]) -> Vec<Block> {
    let mut out: Vec<Block> = bs
        .iter()
        .map(|b| match b {
            Block::Para(v) => Block::Para(norm_inlines(v)),
            Block::Heading(l, v) => Block::Heading(*l, norm_inlines(v)),
            Block::Item { ordered, index, level, content } => Block::Item { ordered: *ordered, index: *index, level: *level, content: norm_inlines(content) },
            Block::Quote(v) => Block::Quote(norm_inlines(v)),
            other => other.clone(),
        })
        .collect();
    while matches!(out.last(), Some(Block::Para(v)) if v.is_empty()) {
        out.pop();
    }
    out
}

/// 댓글 수정용 초기 편집 상태를 만든다.
/// - 평문 댓글(또는 `<br>`/`<p>` 등 레이아웃 태그만 있는 평문)은 항상 앱에서 편집한다(글자 그대로의 `*` 등은 `plain_only` 로 보호).
/// - 서식·멘션·링크 댓글은 표시 문법 왕복 결과가 원본과 같을 때만 반환하고, 표·이미지 등 손실 요소가 있으면 None(브라우저).
pub fn comment_markup(html_text: &str, plain: &str, rich: Option<&[Block]>) -> Option<CommentEdit> {
    let Some(blocks) = rich else {
        let plain_only = crate::fmt::to_html_with(plain, &[]).is_some();
        return Some(CommentEdit { text: plain.to_string(), mentions: Vec::new(), plain_only });
    };
    let (markup, mentions, ok) = to_markup_inner(html_text, blocks, true);
    if !ok {
        return None;
    }
    if blocks_are_plain(blocks) {
        let plain_only = crate::fmt::to_html_with(&markup, &[]).is_some();
        return Some(CommentEdit { text: markup, mentions: Vec::new(), plain_only });
    }
    let back_html = match crate::fmt::to_html_with(&markup, &mentions) {
        Some(h) => h,
        None => format!("<body>{}</body>", markup.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")),
    };
    let kept = mentions.iter().all(|(_, g)| back_html.contains(&format!("data-asana-gid=\"{g}\"")));
    (kept && norm_blocks(&parse(&back_html)) == norm_blocks(blocks)).then_some(CommentEdit { text: markup, mentions, plain_only: false })
}

#[cfg(test)]
mod comment_markup_tests {
    use super::*;

    fn roundtrip(html: &str) -> Option<String> {
        let blocks = parse(html);
        comment_markup(html, "", Some(&blocks)).map(|e| e.text)
    }

    #[test]
    fn formatting_survives_edit() {
        for (html, md) in [
            ("<body>a <strong>b</strong> <em>i</em> <u>u</u> <s>s</s> <code>c</code></body>", "a **b** *i* __u__ ~~s~~ `c`"),
            // 한글에 바로 붙은 서식(닫는 표식 앞이 괄호, 뒤가 글자) — CommonMark 는 이 꼴에서 굵게를 놓친다
            ("<body><strong>텍스트(괄호)</strong>입니다</body>", "**텍스트(괄호)**입니다"),
            ("<body>가<em>나(다)</em>라</body>", "가*나(다)*라"),
            ("<body>see <a href=\"https://x.com/a\">link</a> now</body>", "see [link](https://x.com/a) now"),
            ("<body>check <a href=\"https://x.com/a_b__c\">https://x.com/a_b__c</a> now</body>", "check https://x.com/a_b__c now"),
            ("<body><ul><li>a</li><li>b <strong>b2</strong></li></ul>after</body>", "- a\n- b **b2**\nafter"),
            ("<body><ol><li>one</li><li>two</li></ol></body>", "1. one\n2. two"),
            ("<body><blockquote>quoted</blockquote>tail</body>", "> quoted\ntail"),
            ("<body><pre>let x = 1;\nlet y = 2;</pre></body>", "```\nlet x = 1;\nlet y = 2;\n```"),
            ("<body><h1>Title</h1><h3>Sub</h3><mark>hi</mark></body>", "# Title\n### Sub\n==hi=="),
            ("<body>line 1<br/>line 2</body>", "line 1\nline 2"),
            ("<body>a<hr/>b</body>", "a\n---\nb"),
        ] {
            assert_eq!(roundtrip(html).as_deref(), Some(md), "{html}");
        }
    }

    #[test]
    fn mention_survives_as_gid_link() {
        for (html, expected_text) in [
            ("<body>hi <a href=\"https://app.asana.com/0/profile/123\" data-asana-gid=\"123\" data-asana-type=\"user\">@Sam</a> ok</body>", "hi @Sam ok"),
            ("<body><strong><a data-asana-gid=\"123\" data-asana-type=\"user\">@Sam</a></strong></body>", "**@Sam**"),
            ("<body>안녕\n<a data-asana-gid=\"123\" data-asana-type=\"user\">@Sam</a></body>", "안녕\n@Sam"),
        ] {
            let blocks = parse(html);
            let ed = comment_markup(html, "", Some(&blocks)).expect(html);
            assert_eq!((ed.text.as_str(), ed.mentions, ed.plain_only), (expected_text, vec![("Sam".to_string(), "123".to_string())], false));
        }
    }

    #[test]
    fn plain_comments_edit_in_app_and_lossy_rich_goes_to_web() {
        // 평문 댓글은 * 같은 기호가 있어도 plain_only 로 앱에서 안전하게 수정한다
        let ed = comment_markup("", "2 * 3 * 4", None).expect("plain with stars editable");
        assert_eq!((ed.text.as_str(), ed.plain_only), ("2 * 3 * 4", true));
        let ed = comment_markup("<body>매트릭 만으로는\n우선 엎그레이드를</body>", "매트릭 만으로는\n우선 엎그레이드를", Some(&parse("<body>매트릭 만으로는\n우선 엎그레이드를</body>"))).expect("plain wrapped in body");
        assert_eq!((ed.text.as_str(), ed.plain_only), ("매트릭 만으로는\n우선 엎그레이드를", false));
        let ed = comment_markup("", "plain note", None).expect("plain");
        assert_eq!((ed.text.as_str(), ed.plain_only), ("plain note", false));
        // 서식 있는 댓글 안의 글자 그대로 * 는 되돌리면 기울임이 된다 → 웹으로
        assert_eq!(roundtrip("<body><strong>x</strong> 2 * 3 * 4</body>"), None);
        // 이미지·표는 잃지 않게 웹으로
        assert!(roundtrip("<body>img <img src=\"x\"/></body>").is_none());
        assert!(roundtrip("<body><table><tr><td>a</td></tr></table></body>").is_none());
    }
}

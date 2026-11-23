//! Asana html_notes / html_text(작은 HTML 하위 집합)를 서식 있는 화면으로 그린다.
//! 웹 실측 스타일: 본문 14/22, 굵게 700, 인라인 코드 #8c7500 + 회색 배경 r4, 작업 링크는 회색 알약, URL 은 파랑.

use crate::theme::{self, Palette};
use crate::{App, Message};
use iced::font::{Style as FontStyle, Weight};
use iced::widget::text::{LineHeight, Span};
use iced::widget::{column, container, rich_text, row, space, span};
use iced::{Border, Element, Font, Length, Padding, Pixels};

#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    Task(String),
    User(String),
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

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let i = tag.find(&key)? + key.len();
    let j = tag[i..].find('"')? + i;
    Some(decode_entities(&tag[i..j]))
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
                    let link = match (attr(tag, "data-asana-type").as_deref(), attr(tag, "data-asana-gid")) {
                        (Some("task"), Some(g)) => Some(Link::Task(g)),
                        (Some("user"), Some(g)) => Some(Link::User(g)),
                        _ => attr(tag, "href").map(Link::Url),
                    };
                    stack.push(Style { link, ..top });
                }
                ("strong" | "b" | "em" | "i" | "u" | "s" | "strike" | "del" | "code" | "mark" | "a", true) => {
                    if stack.len() > 1 {
                        stack.pop();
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
                ("h1" | "h2" | "h3", false) => {
                    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
                    heading = Some(name.as_bytes()[1] - b'0');
                }
                ("h1" | "h2" | "h3", true) => {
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
                ("br", _) => flush(&mut blocks, &mut cur, &in_item, heading, quote, true),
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
                    // 목록 사이의 줄바꿈은 무시(웹과 같이 빈 줄을 만들지 않음)
                    if in_item.is_none() && lists.is_empty() {
                        flush(&mut blocks, &mut cur, &in_item, heading, quote, true);
                    }
                }
            }
        }
    }
    flush(&mut blocks, &mut cur, &in_item, heading, quote, false);
    blocks
}

fn spans<'a>(app: &'a App, inlines: &'a [Inline], size: f32, base_bold: bool) -> Vec<Span<'a, Link, Font>> {
    let pal: Palette = app.pal;
    inlines
        .iter()
        .map(|i| {
            let mut font = if i.bold || base_bold { theme::font(Weight::Bold) } else { theme::regular() };
            if i.italic {
                font.style = FontStyle::Italic;
            }
            if i.code {
                font = Font::MONOSPACE;
            }
            let label = match &i.link {
                Some(Link::User(_)) if !i.text.starts_with('@') => format!("@{}", i.text),
                _ => i.text.clone(),
            };
            let mut s = span(label).font(font).size(size).underline(i.underline).strikethrough(i.strike);
            s = match &i.link {
                Some(Link::Task(_)) | Some(Link::User(_)) => s
                    .color(pal.text)
                    .background(pal.bg_medium)
                    .border(Border { radius: 4.0.into(), ..Border::default() })
                    .padding(Padding::from([0, 4])),
                Some(Link::Url(_)) => s.color(pal.primary_text),
                None if i.code => s
                    .color(if pal.dark { pal.warning_text } else { iced::Color::from_rgb8(0x8c, 0x75, 0x00) })
                    .background(pal.bg_strong)
                    .border(Border { radius: 4.0.into(), ..Border::default() })
                    .padding(Padding::from([0, 4])),
                // 웹 --color-richtext-highlight-background
                None if i.mark => s.color(pal.text).background(if pal.dark { iced::Color::from_rgb8(0x5c, 0x45, 0x2b) } else { iced::Color::from_rgb8(0xfe, 0xed, 0xd9) }),
                None => s.color(pal.text),
            };
            s.link_maybe(i.link.clone())
        })
        .collect()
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
    let pal = app.pal;
    let mut col = column![].spacing(0);
    for b in blocks {
        let el: Element<Message> = match b {
            Block::Para(i) => para(app, i, 14.0, 22.0, false),
            Block::Heading(1, i) => container(para(app, i, 20.0, 28.0, true)).padding([4, 0]).into(),
            Block::Heading(2, i) => container(para(app, i, 16.0, 24.0, true)).padding([2, 0]).into(),
            Block::Heading(_, i) => para(app, i, 14.0, 22.0, true),
            Block::Item { ordered, index, level, content } => {
                let marker = if *ordered { format!("{index}.") } else if level % 2 == 0 { "•".into() } else { "◦".into() };
                row![
                    container(crate::widgets::t(marker, (14.0, 22.0), pal.text, theme::regular())).width(Length::Fixed(20.0)),
                    para(app, content, 14.0, 22.0, false),
                ]
                .padding(Padding { left: 12.0 + *level as f32 * 24.0, ..Padding::ZERO })
                .into()
            }
            Block::Quote(i) => row![crate::widgets::vline(pal.border_strong, 22.0), container(para(app, i, 14.0, 22.0, false)).padding(Padding { left: 12.0, ..Padding::ZERO })].into(),
            Block::Pre(text) => container(crate::widgets::t(text.as_str(), (13.0, 20.0), pal.text, Font::MONOSPACE).wrapping(iced::widget::text::Wrapping::Word))
                .padding(12)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(iced::Background::Color(pal.bg_medium)),
                    border: Border { radius: 4.0.into(), ..Border::default() },
                    ..Default::default()
                })
                .into(),
            Block::Rule => crate::widgets::divider(pal.border),
        };
        col = col.push(el);
    }
    col.into()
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
    fn plain_text_paragraphs_and_blank_lines() {
        let b = parse("<body>a\n\nb</body>");
        assert_eq!(b.len(), 3);
        assert_eq!(b[1], Block::Para(vec![]));
    }
}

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
            // 한글 등 기울임꼴이 없는 글자에 Italic 을 주면 글자가 사라진다 — 라틴 글자만 기울인다
            if i.italic && i.text.chars().all(|c| (c as u32) < 0x0250 || !c.is_alphanumeric()) {
                font.style = FontStyle::Italic;
            }
            if i.code {
                font = crate::theme::mono();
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
            Block::Pre(text) => container(crate::widgets::t(text.as_str(), (13.0, 20.0), pal.text, crate::theme::mono()).wrapping(iced::widget::text::Wrapping::Word))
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

/// 설명 편집용: 블록을 댓글과 같은 표시 문법으로 바꾼다(fmt.rs 의 반대).
/// 반환: (표시 글, 멘션·작업 링크(이름, gid), 되돌려도 잃는 것이 없는지).
/// 표·이미지·중첩 목록·강조(mark)·h3 이상은 작업 설명 html 로 되돌릴 수 없어 false.
pub fn to_markup(raw: &str, blocks: &[Block]) -> (String, Vec<(String, String)>, bool) {
    let mut ok = !["<img", "<table", "<object", "<iframe"].iter().any(|t| raw.contains(t));
    let mut mentions: Vec<(String, String)> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut inl = |items: &[Inline], ok: &mut bool| -> String {
        let mut s = String::new();
        for i in items {
            let mut t = i.text.clone();
            match &i.link {
                Some(Link::User(g)) | Some(Link::Task(g)) => {
                    // 웹 알약 글("@Sam", 작업 이름) → "@이름"(저장할 때 <a data-asana-gid/> 로 돌아간다)
                    let name = t.trim_start_matches('@').trim().to_string();
                    if !mentions.iter().any(|(_, x)| x == g) {
                        mentions.push((name.clone(), g.clone()));
                    }
                    t = format!("@{name}");
                }
                Some(Link::Url(u)) => t = if t == *u { u.clone() } else { format!("[{t}]({u})") },
                None => {}
            }
            if i.code {
                t = format!("`{t}`");
            }
            if i.mark {
                *ok = false;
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
    for b in blocks {
        match b {
            Block::Para(c) => lines.push(inl(c, &mut ok)),
            Block::Heading(h, c) => {
                if *h > 2 {
                    ok = false;
                }
                lines.push(format!("{} {}", "#".repeat((*h).min(2) as usize), inl(c, &mut ok)));
            }
            Block::Item { ordered, index, level, content } => {
                if *level > 0 {
                    ok = false;
                }
                let m = if *ordered { format!("{index}. ") } else { "- ".into() };
                lines.push(format!("{m}{}", inl(content, &mut ok)));
            }
            Block::Quote(c) => lines.push(format!("> {}", inl(c, &mut ok))),
            Block::Pre(t) => {
                lines.push("```".into());
                lines.extend(t.lines().map(str::to_string));
                lines.push("```".into());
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
    fn lossy_content_stays_read_only() {
        for raw in [r#"<body><table><tr><td>a</td></tr></table></body>"#, "<body><ul><li>a<ul><li>b</li></ul></li></ul></body>", "<body><mark>m</mark></body>", "<body><h3>x</h3></body>"] {
            let (_, _, ok) = to_markup(raw, &parse(raw));
            assert!(!ok, "{raw}");
        }
    }
}

/// 댓글 수정용 표시 문법. 표시 문법으로 옮겼다가 저장할 때 되돌려도 같은 댓글일 때만 (표시 글, 멘션)을 준다.
/// 아니면 None(웹에서 고친다) — 예: 글자 그대로의 "2 * 3 * 4" 가 기울임으로 바뀌거나 표·이미지가 빠지는 경우.
/// 멘션은 `<a data-asana-gid/>` 로 돌아가 Asana 가 이름 알약으로 다시 채우므로 링크 대상만 비교한다.
pub fn comment_markup(html_text: &str, plain: &str, rich: Option<&[Block]>) -> Option<(String, Vec<(String, String)>)> {
    let Some(blocks) = rich else {
        return crate::fmt::to_html_with(plain, &[]).is_none().then(|| (plain.to_string(), Vec::new()));
    };
    let (markup, mentions, ok) = to_markup(html_text, blocks);
    if !ok {
        return None;
    }
    let back = crate::fmt::to_html_with(&markup, &mentions)?;
    let norm = |bs: &[Block]| -> Vec<Block> {
        // `<a data-asana-gid/>` 는 글이 없어 parse 에서 빠진다 → 양쪽 다 멘션 조각을 빼고 비교(대상 gid 는 아래에서 확인)
        let clear = |v: &[Inline]| -> Vec<Inline> { v.iter().filter(|i| !matches!(i.link, Some(Link::User(_)) | Some(Link::Task(_)))).cloned().collect() };
        bs.iter()
            .map(|b| match b {
                Block::Para(v) => Block::Para(clear(v)),
                Block::Heading(l, v) => Block::Heading(*l, clear(v)),
                Block::Item { ordered, index, level, content } => Block::Item { ordered: *ordered, index: *index, level: *level, content: clear(content) },
                Block::Quote(v) => Block::Quote(clear(v)),
                other => other.clone(),
            })
            .collect()
    };
    let kept = mentions.iter().all(|(_, g)| back.contains(&format!("data-asana-gid=\"{g}\"")));
    (kept && norm(&parse(&back)) == norm(blocks)).then_some((markup, mentions))
}

#[cfg(test)]
mod comment_markup_tests {
    use super::*;

    fn roundtrip(html: &str) -> Option<String> {
        let blocks = parse(html);
        comment_markup(html, "", Some(&blocks)).map(|(m, _)| m)
    }

    #[test]
    fn formatting_survives_edit() {
        for (html, md) in [
            ("<body>a <strong>b</strong> <em>i</em> <u>u</u> <s>s</s> <code>c</code></body>", "a **b** *i* __u__ ~~s~~ `c`"),
            ("<body>see <a href=\"https://x.com/a\">link</a> now</body>", "see [link](https://x.com/a) now"),
            ("<body><ul><li>a</li><li>b <strong>b2</strong></li></ul>after</body>", "- a\n- b **b2**\nafter"),
            ("<body><ol><li>one</li><li>two</li></ol></body>", "1. one\n2. two"),
            ("<body><blockquote>quoted</blockquote>tail</body>", "> quoted\ntail"),
            ("<body><pre>let x = 1;\nlet y = 2;</pre></body>", "```\nlet x = 1;\nlet y = 2;\n```"),
            ("<body><h1>Title</h1>text</body>", "# Title\ntext"),
        ] {
            assert_eq!(roundtrip(html).as_deref(), Some(md), "{html}");
        }
    }

    #[test]
    fn mention_survives_as_gid_link() {
        let html = "<body>hi <a href=\"https://app.asana.com/0/profile/123\" data-asana-gid=\"123\" data-asana-type=\"user\">@Sam</a> ok</body>";
        let blocks = parse(html);
        let (m, mentions) = comment_markup(html, "", Some(&blocks)).expect("mention comment is editable");
        assert_eq!((m.as_str(), mentions), ("hi @Sam ok", vec![("Sam".to_string(), "123".to_string())]));
    }

    #[test]
    fn literal_markup_chars_go_to_web() {
        // 서식 있는 댓글 안의 글자 그대로 * 는 되돌리면 기울임이 된다 → 앱에서 고치지 않는다
        assert_eq!(roundtrip("<body><strong>x</strong> 2 * 3 * 4</body>"), None);
        // 서식 없는 댓글도 같다(평문은 html 없이 저장되지만 * 쌍은 서식으로 읽힌다)
        assert!(comment_markup("", "2 * 3 * 4", None).is_none());
        assert_eq!(comment_markup("", "plain note", None).map(|x| x.0).as_deref(), Some("plain note"));
        assert!(roundtrip("<body>img <img src=\"x\"/></body>").is_none());
    }
}

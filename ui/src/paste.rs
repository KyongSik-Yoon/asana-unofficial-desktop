//! 클립보드 리치 텍스트(text/html)·평문·이미지 읽기 및 편집기 마크다운 변환.
//! `Ctrl+V` 시 Wayland(`wl-paste`) / X11(`xclip`)에서 제공 MIME 타입을 먼저 확인해
//! `text/html` → `text/plain` → `image/*` 순으로 안전하게 읽는다(바이너리를 텍스트로 붙여넣지 않는다).

use crate::html::Link;
use std::process::Stdio;
use std::time::Duration;

/// 클립보드 이미지 최대 허용 크기(데몬 업로드 한도 100MB 와 맞춤)
const MAX_CLIPBOARD_IMAGE_BYTES: usize = 100 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq)]
pub enum ClipContent {
    Html(String),
    Plain(String),
    /// 클립보드 이미지(스크린샷·이미지 복사). (확장자, 원시 바이트)
    Image { ext: &'static str, bytes: Vec<u8> },
}

impl std::fmt::Debug for ClipContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Html(s) => f.debug_tuple("Html").field(s).finish(),
            Self::Plain(s) => f.debug_tuple("Plain").field(s).finish(),
            Self::Image { ext, bytes } => {
                f.debug_struct("Image").field("ext", ext).field("bytes_len", &bytes.len()).finish()
            }
        }
    }
}

fn looks_like_binary(bytes: &[u8]) -> bool {
    // 주요 이미지·바이너리 매직 헤더
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || bytes.starts_with(b"%PDF-")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
    {
        return true;
    }
    let sample = &bytes[..bytes.len().min(4096)];
    if sample.contains(&0) {
        return true;
    }
    if std::str::from_utf8(bytes).is_err() {
        let ctrl = sample
            .iter()
            .filter(|&&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0c))
            .count();
        if ctrl * 50 > sample.len() {
            return true;
        }
    }
    false
}

fn decode_clipboard_bytes(bytes: Vec<u8>) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let raw = if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&u16s)
    } else if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
        String::from_utf16_lossy(&u16s)
    } else {
        if looks_like_binary(&bytes) {
            return None;
        }
        match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
        }
    };
    let cleaned = raw.trim_start_matches('\u{feff}').replace('\0', "");
    if cleaned.is_empty() { None } else { Some(cleaned) }
}

async fn run_clip_bytes(prog: &str, args: &[&str], timeout: Duration) -> Option<Vec<u8>> {
    let fut = tokio::process::Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(timeout, fut).await.ok()?.ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(out.stdout)
}

async fn run_clip_cmd(prog: &str, args: &[&str]) -> Option<String> {
    let bytes = run_clip_bytes(prog, args, Duration::from_millis(1500)).await?;
    decode_clipboard_bytes(bytes)
}

fn has_mime(types: &[&str], target: &str) -> bool {
    types.iter().any(|t| t.trim().eq_ignore_ascii_case(target))
}

fn pick_image_mime(types: &[&str]) -> Option<(&'static str, &'static str)> {
    const IMAGE_MIMES: [(&str, &str); 5] = [
        ("image/png", "png"),
        ("image/jpeg", "jpg"),
        ("image/webp", "webp"),
        ("image/gif", "gif"),
        ("image/bmp", "bmp"),
    ];
    IMAGE_MIMES.into_iter().find(|(mime, _)| has_mime(types, mime))
}

fn pick_plain_mime<'a>(types: &[&str], candidates: &[&'a str]) -> Option<&'a str> {
    candidates.iter().copied().find(|mime| has_mime(types, mime))
}

/// 시스템 클립보드에서 제공 MIME 타입을 먼저 조회해 `text/html` → `text/plain` → `image/*` 순으로 읽는다.
/// 타입 지정 없이 원시 출력을 텍스트로 읽지 않으므로 이미지 클립보드가 텍스트 편집기로 흘러 들어가지 않는다.
/// 외부 도구가 없거나 빈 클립보드면 `None`(호출자가 `iced::clipboard::read()` 로 폴백).
pub async fn read_clipboard() -> Option<ClipContent> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && let Some(list_raw) = run_clip_cmd("wl-paste", &["--list-types"]).await
    {
        let types: Vec<&str> = list_raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let img = pick_image_mime(&types);
        if has_mime(&types, "text/html")
            && let Some(html) = run_clip_cmd("wl-paste", &["--no-newline", "--type", "text/html"]).await
        {
            // 브라우저에서 "이미지 복사" 시 빈 <img> HTML 과 image/* 를 함께 올리는 경우 이미지를 우선 첨부한다.
            if img.is_none() || !html_to_markup(&html, true).0.trim().is_empty() {
                return Some(ClipContent::Html(html));
            }
        }
        if let Some(plain_mime) = pick_plain_mime(&types, &["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"])
            && let Some(plain) = run_clip_cmd("wl-paste", &["--no-newline", "--type", plain_mime]).await
        {
            return Some(ClipContent::Plain(plain));
        }
        if let Some((mime, ext)) = img
            && let Some(bytes) = run_clip_bytes("wl-paste", &["--no-newline", "--type", mime], Duration::from_millis(5000)).await
            && bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES
        {
            return Some(ClipContent::Image { ext, bytes });
        }
        return None;
    }
    if std::env::var_os("DISPLAY").is_some()
        && let Some(list_raw) = run_clip_cmd("xclip", &["-o", "-selection", "clipboard", "-t", "TARGETS"]).await
    {
        let types: Vec<&str> = list_raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let img = pick_image_mime(&types);
        if has_mime(&types, "text/html")
            && let Some(html) = run_clip_cmd("xclip", &["-o", "-selection", "clipboard", "-t", "text/html"]).await
        {
            if img.is_none() || !html_to_markup(&html, true).0.trim().is_empty() {
                return Some(ClipContent::Html(html));
            }
        }
        if let Some(plain_mime) = pick_plain_mime(&types, &["UTF8_STRING", "text/plain;charset=utf-8", "text/plain"])
            && let Some(plain) = run_clip_cmd("xclip", &["-o", "-selection", "clipboard", "-t", plain_mime]).await
        {
            return Some(ClipContent::Plain(plain));
        }
        if let Some((mime, ext)) = img
            && let Some(bytes) = run_clip_bytes("xclip", &["-o", "-selection", "clipboard", "-t", mime], Duration::from_millis(5000)).await
            && bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES
        {
            return Some(ClipContent::Image { ext, bytes });
        }
        return None;
    }
    None
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    code: bool,
    mark: bool,
    link: Option<Link>,
}

impl Span {
    fn same_style(&self, other: &Self) -> bool {
        self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && self.strike == other.strike
            && self.code == other.code
            && self.mark == other.mark
            && self.link == other.link
    }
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

#[derive(Debug, Clone)]
enum PasteBlock {
    Para { spans: Vec<Span>, paragraph: bool },
    Blank,
    Heading(u8, Vec<Span>),
    Item { ordered: bool, index: usize, level: usize, spans: Vec<Span> },
    Quote(Vec<Span>),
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
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "hellip" => Some('…'),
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

fn attr_ci(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let nb = name.as_bytes();
    let mut i = 0;
    while i + nb.len() < bytes.len() {
        let Some(pos) = lower[i..].find(name) else { break };
        let at = i + pos;
        let boundary = at > 0 && bytes[at - 1].is_ascii_whitespace();
        let mut after = at + nb.len();
        while after < bytes.len() && bytes[after].is_ascii_whitespace() {
            after += 1;
        }
        if boundary && after < bytes.len() && bytes[after] == b'=' {
            after += 1;
            while after < bytes.len() && bytes[after].is_ascii_whitespace() {
                after += 1;
            }
            if after < bytes.len() {
                let q = bytes[after];
                if q == b'"' || q == b'\'' {
                    let val_start = after + 1;
                    if let Some(end) = tag[val_start..].find(q as char) {
                        return Some(decode_entities(&tag[val_start..val_start + end]));
                    }
                } else {
                    let val_start = after;
                    let end = tag[val_start..].find(|c: char| c.is_ascii_whitespace() || c == '/').unwrap_or(tag.len() - val_start);
                    return Some(decode_entities(&tag[val_start..val_start + end]));
                }
            }
        }
        i = at + 1;
    }
    None
}

fn apply_inline_css(style: &mut Style, css: &str) {
    for decl in css.split(';') {
        let Some((k, v)) = decl.split_once(':') else { continue };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().to_ascii_lowercase();
        match key.as_str() {
            "font-weight" => {
                let first = val.split_whitespace().next().unwrap_or("");
                if matches!(first, "bold" | "bolder") {
                    style.bold = true;
                } else if matches!(first, "normal" | "lighter") {
                    style.bold = false;
                } else if let Ok(num) = first.parse::<u16>() {
                    style.bold = num >= 600;
                }
            }
            "font-style" => {
                if val.contains("italic") || val.contains("oblique") {
                    style.italic = true;
                } else if val == "normal" {
                    style.italic = false;
                }
            }
            "text-decoration" | "text-decoration-line" => {
                if val.contains("underline") {
                    style.underline = true;
                }
                if val.contains("line-through") {
                    style.strike = true;
                }
                if val == "none" {
                    style.underline = false;
                    style.strike = false;
                }
            }
            _ => {}
        }
    }
}

fn find_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    haystack.to_ascii_lowercase().find(needle_lower)
}

fn extract_fragment(raw: &str) -> String {
    let norm = raw.replace("\r\n", "\n").replace('\r', "\n");
    let slice = if let Some(a) = norm.find("<!--StartFragment-->") {
        let start = a + "<!--StartFragment-->".len();
        let end = norm[start..].find("<!--EndFragment-->").map_or(norm.len(), |e| start + e);
        &norm[start..end]
    } else if let Some(b_start) = find_ci(&norm, "<body") {
        if let Some(gt) = norm[b_start..].find('>') {
            let start = b_start + gt + 1;
            let end = find_ci(&norm[start..], "</body").map_or(norm.len(), |e| start + e);
            &norm[start..end]
        } else {
            &norm
        }
    } else {
        &norm
    };
    slice.to_string()
}

fn push_collapsed_text(cur: &mut Vec<Span>, raw: &str, style: &Style) {
    let mut out = String::with_capacity(raw.len());
    let mut prev_ws = cur.last().is_none_or(|s| s.text.ends_with(|c: char| c.is_ascii_whitespace()));
    for ch in raw.chars() {
        if matches!(ch, ' ' | '\t' | '\n') {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    if out.is_empty() {
        return;
    }
    let span = Span {
        text: out,
        bold: style.bold,
        italic: style.italic,
        underline: style.underline,
        strike: style.strike,
        code: style.code,
        mark: style.mark,
        link: style.link.clone(),
    };
    if let Some(last) = cur.last_mut()
        && last.same_style(&span)
    {
        last.text.push_str(&span.text);
    } else {
        cur.push(span);
    }
}

fn trim_spans(spans: &mut Vec<Span>) {
    while let Some(first) = spans.first_mut() {
        let trimmed = first.text.trim_start_matches(' ');
        if trimmed.is_empty() {
            spans.remove(0);
        } else {
            if trimmed.len() != first.text.len() {
                first.text = trimmed.to_string();
            }
            break;
        }
    }
    while let Some(last) = spans.last_mut() {
        let trimmed = last.text.trim_end_matches(' ');
        if trimmed.is_empty() {
            spans.pop();
        } else {
            if trimmed.len() != last.text.len() {
                last.text = trimmed.to_string();
            }
            break;
        }
    }
}

fn parse_clipboard_html(raw: &str) -> Vec<PasteBlock> {
    let body = extract_fragment(raw);
    let mut blocks: Vec<PasteBlock> = Vec::new();
    let mut cur: Vec<Span> = Vec::new();
    let mut stack: Vec<(String, Style)> = vec![(String::new(), Style::default())];
    let mut lists: Vec<(bool, usize)> = Vec::new();
    let mut in_item: Option<(bool, usize, usize)> = None;
    let mut heading: Option<u8> = None;
    let mut quote_depth: usize = 0;
    let mut in_para: bool = false;
    let mut pre: Option<String> = None;
    let mut skip_tag: Option<String> = None;
    let mut table_row: Option<Vec<Vec<Span>>> = None;
    let mut in_cell = false;

    let flush = |blocks: &mut Vec<PasteBlock>, cur: &mut Vec<Span>, in_item: &mut Option<(bool, usize, usize)>, heading: Option<u8>, quote_depth: usize, paragraph: bool| {
        trim_spans(cur);
        if cur.is_empty() {
            return;
        }
        let spans = std::mem::take(cur);
        if let Some((ordered, index, level)) = in_item.take() {
            blocks.push(PasteBlock::Item { ordered, index, level, spans });
        } else if let Some(h) = heading {
            blocks.push(PasteBlock::Heading(h, spans));
        } else if quote_depth > 0 {
            blocks.push(PasteBlock::Quote(spans));
        } else {
            blocks.push(PasteBlock::Para { spans, paragraph });
        }
    };

    let mut rest = body.as_str();
    while !rest.is_empty() {
        if let Some(after_lt) = rest.strip_prefix('<') {
            if let Some(after_comment) = after_lt.strip_prefix("!--") {
                if let Some(end) = after_comment.find("-->") {
                    rest = &after_comment[end + 3..];
                } else {
                    break;
                }
                continue;
            }
            let Some(end) = after_lt.find('>') else { break };
            let tag = &after_lt[..end];
            rest = &after_lt[end + 1..];
            if tag.starts_with('!') || tag.starts_with('?') {
                continue;
            }
            let closing = tag.starts_with('/');
            let self_closing = tag.trim_end().ends_with('/');
            let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_ascii_lowercase();

            if let Some(skip) = skip_tag.as_deref() {
                if closing && name == skip {
                    skip_tag = None;
                }
                continue;
            }
            if !closing && !self_closing && matches!(name.as_str(), "style" | "script" | "head" | "svg" | "noscript" | "title") {
                skip_tag = Some(name);
                continue;
            }

            if let Some(p) = pre.as_mut() {
                if closing && name == "pre" {
                    let trimmed = p.strip_prefix('\n').unwrap_or(p).trim_end_matches('\n').to_string();
                    if !trimmed.is_empty() {
                        blocks.push(PasteBlock::Pre(trimmed));
                    }
                    pre = None;
                } else if (name == "br" || (closing && matches!(name.as_str(), "div" | "p"))) && !p.ends_with('\n') {
                    p.push('\n');
                }
                continue;
            }

            let top = stack.last().map(|(_, s)| s.clone()).unwrap_or_default();
            match (name.as_str(), closing) {
                ("strong" | "b" | "em" | "i" | "u" | "ins" | "s" | "strike" | "del" | "code" | "kbd" | "tt" | "mark" | "span" | "font", false) if !self_closing => {
                    let mut next = top;
                    match name.as_str() {
                        "strong" | "b" => next.bold = true,
                        "em" | "i" => next.italic = true,
                        "u" | "ins" => next.underline = true,
                        "s" | "strike" | "del" => next.strike = true,
                        "code" | "kbd" | "tt" => next.code = true,
                        "mark" => next.mark = true,
                        _ => {}
                    }
                    if let Some(css) = attr_ci(tag, "style") {
                        apply_inline_css(&mut next, &css);
                    }
                    stack.push((name, next));
                }
                ("a", false) => {
                    let href = attr_ci(tag, "href").map(|u| u.trim().to_string());
                    let valid_href = href.filter(|u| u.starts_with("http://") || u.starts_with("https://"));
                    let link = match (attr_ci(tag, "data-asana-type").as_deref(), attr_ci(tag, "data-asana-gid")) {
                        (Some("task"), Some(g)) => Some(Link::Task(g)),
                        (Some("user"), Some(g)) => Some(Link::User(g)),
                        (Some("project"), Some(g)) => Some(Link::Project(g)),
                        (Some("comment_envelope") | Some("story"), Some(g)) => valid_href.map(|u| Link::Story(g, u)),
                        (None, Some(g)) => Some(Link::User(g)),
                        _ => valid_href.map(Link::Url),
                    };
                    if !self_closing {
                        let mut next = Style { link: link.or(top.link), ..top };
                        if let Some(css) = attr_ci(tag, "style") {
                            apply_inline_css(&mut next, &css);
                        }
                        stack.push((name, next));
                    }
                }
                ("strong" | "b" | "em" | "i" | "u" | "ins" | "s" | "strike" | "del" | "code" | "kbd" | "tt" | "mark" | "span" | "font" | "a", true) => {
                    if let Some(pos) = stack.iter().rposition(|(n, _)| n == &name)
                        && pos > 0
                    {
                        stack.truncate(pos);
                    }
                }
                ("table", false) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                }
                ("table", true) => {
                    table_row = None;
                    in_cell = false;
                }
                ("tr", false) => {
                    table_row = Some(Vec::new());
                }
                ("tr", true) => {
                    if let Some(cells) = table_row.take() {
                        let mut row_spans: Vec<Span> = Vec::new();
                        let mut first = true;
                        for mut cell in cells {
                            trim_spans(&mut cell);
                            if cell.is_empty() {
                                continue;
                            }
                            if !first {
                                row_spans.push(Span { text: " | ".into(), ..Default::default() });
                            }
                            first = false;
                            row_spans.extend(cell);
                        }
                        if !row_spans.is_empty() {
                            blocks.push(PasteBlock::Para { spans: row_spans, paragraph: false });
                        }
                    }
                    in_cell = false;
                }
                ("td" | "th", false) => {
                    if table_row.is_some() {
                        in_cell = true;
                        cur.clear();
                        if name == "th" {
                            stack.push((name, Style { bold: true, ..top }));
                        }
                    }
                }
                ("td" | "th", true) => {
                    if in_cell {
                        if name == "th"
                            && let Some(pos) = stack.iter().rposition(|(n, _)| n == "th")
                            && pos > 0
                        {
                            stack.truncate(pos);
                        }
                        if let Some(row) = table_row.as_mut() {
                            row.push(std::mem::take(&mut cur));
                        }
                        in_cell = false;
                    }
                }
                ("p", false) => {
                    if !in_cell {
                        flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                        in_para = true;
                    }
                }
                ("p", true) => {
                    if !in_cell {
                        flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, true);
                        in_para = false;
                    }
                }
                ("div" | "section" | "article" | "header" | "footer" | "main" | "aside", _) => {
                    if !in_cell {
                        flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    }
                }
                ("ul" | "ol", false) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    in_item = None;
                    lists.push((name == "ol", 1));
                }
                ("ul" | "ol", true) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    in_item = None;
                    lists.pop();
                }
                ("li", false) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    let level = lists.len().saturating_sub(1);
                    if let Some((ordered, idx)) = lists.last_mut() {
                        in_item = Some((*ordered, *idx, level));
                        *idx += 1;
                    } else {
                        in_item = Some((false, 1, 0));
                    }
                }
                ("li", true) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    in_item = None;
                }
                ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    heading = Some(name.as_bytes()[1] - b'0');
                }
                ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    heading = None;
                }
                ("blockquote", false) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    quote_depth += 1;
                }
                ("blockquote", true) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    quote_depth = quote_depth.saturating_sub(1);
                }
                ("pre", false) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    pre = Some(String::new());
                }
                ("hr", _) => {
                    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
                    blocks.push(PasteBlock::Rule);
                }
                ("br", _) => {
                    if in_cell {
                        push_collapsed_text(&mut cur, " ", &top);
                    } else if cur.is_empty() {
                        blocks.push(PasteBlock::Blank);
                    } else {
                        flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, false);
                    }
                }
                _ => {}
            }
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let raw_text = decode_entities(&rest[..end]);
            rest = &rest[end..];
            if skip_tag.is_some() {
                continue;
            }
            if let Some(p) = pre.as_mut() {
                p.push_str(&raw_text);
                continue;
            }
            if table_row.is_some() && !in_cell {
                continue;
            }
            let style = stack.last().map(|(_, s)| s.clone()).unwrap_or_default();
            push_collapsed_text(&mut cur, &raw_text, &style);
        }
    }
    flush(&mut blocks, &mut cur, &mut in_item, heading, quote_depth, in_para);
    blocks
}

fn render_spans(spans: &[Span], for_comment: bool, mentions: &mut Vec<(String, String)>) -> String {
    let mut out = String::new();
    for sp in spans {
        let trimmed = sp.text.trim();
        if trimmed.is_empty() {
            if !sp.text.is_empty() {
                out.push_str(&sp.text);
            }
            continue;
        }
        let lead_len = sp.text.len() - sp.text.trim_start().len();
        let trail_len = sp.text.len() - sp.text.trim_end().len();
        let lead = &sp.text[..lead_len];
        let trail = &sp.text[sp.text.len() - trail_len..];

        let mut core = trimmed.to_string();
        let has_link = sp.link.is_some();
        match &sp.link {
            Some(Link::User(g)) | Some(Link::Task(g)) | Some(Link::Project(g)) => {
                let name = core.trim_start_matches('@').trim().to_string();
                if !name.is_empty() {
                    if !mentions.iter().any(|(_, x)| x == g) {
                        mentions.push((name.clone(), g.clone()));
                    }
                    core = format!("@{name}");
                }
            }
            Some(Link::Story(_, u)) => core = u.clone(),
            Some(Link::Url(u)) => {
                if core == *u && crate::fmt::is_auto_url(u) {
                    core = u.clone();
                } else {
                    let safe_label = core.replace('[', "(").replace(']', ")");
                    core = format!("[{safe_label}]({u})");
                }
            }
            None => {}
        }

        // fmt::inline 은 백틱(`) 내부 링크를 해석하지 않으므로 링크가 있으면 백틱을 생략해 링크를 살린다.
        if sp.code && !has_link && !core.contains('`') {
            core = format!("`{core}`");
        }
        if sp.mark && for_comment {
            core = format!("=={core}==");
        }
        if sp.strike {
            core = format!("~~{core}~~");
        }
        if sp.underline {
            core = format!("__{core}__");
        }
        if sp.italic {
            core = format!("*{core}*");
        }
        if sp.bold {
            core = format!("**{core}**");
        }
        out.push_str(lead);
        out.push_str(&core);
        out.push_str(trail);
    }
    out
}

/// 외부 클립보드 HTML 을 편집기 마크다운 문법(`fmt.rs` 호환)으로 변환한다.
pub fn html_to_markup(raw_html: &str, for_comment: bool) -> (String, Vec<(String, String)>) {
    let blocks = parse_clipboard_html(raw_html);
    let max_heading = if for_comment { 3 } else { 2 };
    let mut mentions: Vec<(String, String)> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut prev_was_para = false;
    let mut prev_was_blank = true;

    for b in blocks {
        match b {
            PasteBlock::Blank => {
                if !prev_was_blank {
                    lines.push(String::new());
                    prev_was_blank = true;
                }
                prev_was_para = false;
            }
            PasteBlock::Para { spans, paragraph } => {
                let s = render_spans(&spans, for_comment, &mut mentions);
                if s.is_empty() {
                    continue;
                }
                if paragraph && prev_was_para && !prev_was_blank {
                    lines.push(String::new());
                }
                lines.push(s);
                prev_was_para = paragraph;
                prev_was_blank = false;
            }
            PasteBlock::Heading(h, spans) => {
                let s = render_spans(&spans, for_comment, &mut mentions);
                if s.is_empty() {
                    continue;
                }
                lines.push(format!("{} {s}", "#".repeat(h.min(max_heading) as usize)));
                prev_was_para = false;
                prev_was_blank = false;
            }
            PasteBlock::Item { ordered, index, level, spans } => {
                let s = render_spans(&spans, for_comment, &mut mentions);
                if s.is_empty() {
                    continue;
                }
                let indent = "  ".repeat(level);
                let marker = if ordered { format!("{index}. ") } else { "- ".into() };
                lines.push(format!("{indent}{marker}{s}"));
                prev_was_para = false;
                prev_was_blank = false;
            }
            PasteBlock::Quote(spans) => {
                let s = render_spans(&spans, for_comment, &mut mentions);
                if s.is_empty() {
                    continue;
                }
                lines.push(format!("> {s}"));
                prev_was_para = false;
                prev_was_blank = false;
            }
            PasteBlock::Pre(code) => {
                lines.push("```".into());
                lines.extend(code.lines().map(str::to_string));
                lines.push("```".into());
                prev_was_para = false;
                prev_was_blank = false;
            }
            PasteBlock::Rule => {
                lines.push("---".into());
                prev_was_para = false;
                prev_was_blank = false;
            }
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    (lines.join("\n"), mentions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rich_html_with_links_lists_and_code() {
        let html = r#"<html><head><style>body{color:red}</style></head><body><!--StartFragment-->
<p>아직 <code>intg-demo</code> 에 배포는 안된 상태입니다.</p>
<ul>
  <li><p><strong>주소</strong>: <code>PUT /api/pod-belong/upstream</code></p></li>
  <li><p>요청 예제: <a href="https://github.com/example/repo/blob/main/PodBelongUpstreamApiExamples.kt"><code>PodBelongUpstreamApiExamples.kt</code></a></p></li>
</ul>
<!--EndFragment--></body></html>"#;
        let (md, mentions) = html_to_markup(html, true);
        assert!(mentions.is_empty());
        assert_eq!(
            md,
            "아직 `intg-demo` 에 배포는 안된 상태입니다.\n- **주소**: `PUT /api/pod-belong/upstream`\n- 요청 예제: [PodBelongUpstreamApiExamples.kt](https://github.com/example/repo/blob/main/PodBelongUpstreamApiExamples.kt)"
        );
        let out = crate::fmt::to_html(&md).expect("rich html expected");
        assert!(out.contains("<code>intg-demo</code>"), "{out}");
        assert!(out.contains("<strong>주소</strong>"), "{out}");
        assert!(out.contains(r#"<a href="https://github.com/example/repo/blob/main/PodBelongUpstreamApiExamples.kt">PodBelongUpstreamApiExamples.kt</a>"#), "{out}");
    }

    #[test]
    fn google_docs_normal_weight_b_wrapper_not_bold() {
        let html = r#"<b style="font-weight:normal;" id="docs-internal-guid-123"><p><span style="font-weight:400;">보통 글 </span><span style="font-weight:700;">굵은 글</span> <span style="font-style:italic;text-decoration:underline;">기울임밑줄</span></p></b>"#;
        let (md, _) = html_to_markup(html, true);
        assert_eq!(md, "보통 글 **굵은 글** *__기울임밑줄__*");
    }

    #[test]
    fn preserves_pre_code_block_and_table_text() {
        let html = r#"<pre><code class="language-kt"><span class="k">val</span> x = 1
<span class="k">val</span> y = 2
</code></pre>
<table><tr><th>항목</th><th>링크</th></tr><tr><td>API</td><td><a href="https://example.com/docs">문서</a></td></tr></table>"#;
        let (md, _) = html_to_markup(html, true);
        assert_eq!(md, "```\nval x = 1\nval y = 2\n```\n**항목** | **링크**\nAPI | [문서](https://example.com/docs)");
    }

    #[test]
    fn bare_url_and_invalid_href_and_brackets() {
        let html = r#"<p><a href="https://example.com">https://example.com</a> <a href="/relative">상대</a> <a href="https://a.io">배열[0]</a></p>"#;
        let (md, _) = html_to_markup(html, true);
        assert_eq!(md, "https://example.com 상대 [배열(0)](https://a.io)");
    }

    #[test]
    fn preserves_asana_mentions_and_nested_lists() {
        let html = r#"<p><a data-asana-gid="42" data-asana-type="user">@Ryan</a> 확인 부탁합니다.</p><ol><li>첫째<ul><li>하위</li></ul></li><li>둘째</li></ol>"#;
        let (md, mentions) = html_to_markup(html, true);
        assert_eq!(mentions, vec![("Ryan".to_string(), "42".to_string())]);
        assert_eq!(md, "@Ryan 확인 부탁합니다.\n1. 첫째\n  - 하위\n2. 둘째");
    }

    #[test]
    fn rejects_binary_image_bytes_as_text() {
        let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x01\x00".to_vec();
        assert_eq!(decode_clipboard_bytes(png), None);

        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
        assert_eq!(decode_clipboard_bytes(jpeg), None);

        let webp = b"RIFF\x24\x00\x00\x00WEBPVP8 ".to_vec();
        assert_eq!(decode_clipboard_bytes(webp), None);

        let nul_bin = b"abc\x00def".to_vec();
        assert_eq!(decode_clipboard_bytes(nul_bin), None);

        assert_eq!(decode_clipboard_bytes("안녕하세요".as_bytes().to_vec()), Some("안녕하세요".into()));
        // UTF-16LE BOM ("Hi")
        assert_eq!(decode_clipboard_bytes(vec![0xFF, 0xFE, b'H', 0, b'i', 0]), Some("Hi".into()));
    }

    #[test]
    fn picks_image_and_plain_mimes() {
        assert_eq!(pick_image_mime(&["image/png"]), Some(("image/png", "png")));
        assert_eq!(pick_image_mime(&["image/jpeg", "image/png"]), Some(("image/png", "png")));
        assert_eq!(pick_image_mime(&["image/webp"]), Some(("image/webp", "webp")));
        assert_eq!(pick_image_mime(&["text/plain", "text/html"]), None);
        assert_eq!(
            pick_plain_mime(&["text/plain", "text/plain;charset=utf-8"], &["text/plain;charset=utf-8", "text/plain"]),
            Some("text/plain;charset=utf-8")
        );
    }
}

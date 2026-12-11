//! 댓글 서식: 도구 줄이 넣은 표시(**굵게**, *기울임*, __밑줄__, ~~취소선~~, ==강조==, `코드`, [글](URL),
//! 줄 머리 "# "/"## "/"### " 제목, "- " 목록, "1. " 번호, "> " 인용, ``` 코드 블록)를
//! Asana html_text(<body>…</body>)로 바꾼다. 서식이 하나도 없으면 None(평문 text 로 보낸다).

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// 식별자·단어 경계 판정(ASCII 영숫자, 밑줄, 한글 등 유니코드 영숫자)
pub(crate) fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `@멘션` 뒤쪽 경계 검사: 바로 뒤 글자가 영숫자·밑줄·한글이면 다른 단어의 접두사(`@Sam` vs `@Samsung`)로 보고 스킵한다.
pub(crate) fn is_mention_boundary(after: &str) -> bool {
    after.chars().next().is_none_or(|c| !is_word_char(c))
}

/// 코드 블록 펜스 판정(`livefmt.rs` 와 공유):
/// - 열릴 때: `trim_start().starts_with("```")` 이고 같은 줄에 닫는 백틱이 없음(언어 지정 ```` ```rust ```` 지원)
/// - 닫힐 때: `trim_start().starts_with("```")` 이고 뒤가 공백뿐임
pub(crate) fn is_code_fence(line: &str, in_code: bool) -> bool {
    let t = line.trim_start();
    if !t.starts_with("```") {
        return false;
    }
    let rest = &t[3..];
    if in_code {
        rest.trim().is_empty()
    } else {
        !rest.contains('`')
    }
}

/// 마크다운 링크 `[label](url)` 에서 `url_start`(`](` 직후)부터 괄호 균형을 맞춰 닫는 `)` 바이트 위치를 찾는다.
pub(crate) fn find_link_end(s: &str, url_start: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (rel, ch) in s.get(url_start..)?.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    return Some(url_start + rel);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

fn wrap(s: &str, marker: &str, tag: &str, out_changed: &mut bool) -> String {
    let intraword_guard = marker == "__";
    let mut result = String::new();
    let mut rest = s;
    while let Some(a) = rest.find(marker) {
        if intraword_guard {
            let prev = rest[..a].chars().next_back().or_else(|| result.chars().next_back());
            if prev.is_some_and(is_word_char) {
                result.push_str(&rest[..a + marker.len()]);
                rest = &rest[a + marker.len()..];
                continue;
            }
        }
        let after = &rest[a + marker.len()..];
        let mut search = 0;
        let mut found_b = None;
        while let Some(rel) = after[search..].find(marker) {
            let b = search + rel;
            if b == 0 {
                break;
            }
            if intraword_guard {
                let next = after[b + marker.len()..].chars().next();
                if next.is_some_and(is_word_char) {
                    search = b + marker.len();
                    continue;
                }
            }
            found_b = Some(b);
            break;
        }
        let Some(b) = found_b else {
            if intraword_guard {
                result.push_str(&rest[..a + marker.len()]);
                rest = &rest[a + marker.len()..];
                continue;
            }
            break;
        };
        result.push_str(&rest[..a]);
        result.push_str(&format!("<{tag}>{}</{tag}>", &after[..b]));
        rest = &after[b + marker.len()..];
        *out_changed = true;
    }
    result.push_str(rest);
    result
}

/// bare URL 끝의 문장부호를 떼어낸 유효 길이를 돌려준다.
fn bare_url_len(s: &str) -> usize {
    let mut end = s.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'')).unwrap_or(s.len());
    while end > 0 {
        let last = s[..end].chars().next_back().unwrap();
        let trim = match last {
            '.' | ',' | ';' | ':' | '!' | '?' => true,
            ')' => s[..end].matches(')').count() > s[..end].matches('(').count(),
            ']' => s[..end].matches(']').count() > s[..end].matches('[').count(),
            _ => false,
        };
        if trim {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    end
}

/// URL 전체가 bare URL 자동 링크로 그대로 복원되는지 확인한다.
pub fn is_auto_url(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://"))
        && url.len() > 8
        && bare_url_len(url) == url.len()
        && !url.contains(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
}

fn linkify_plain(s: &str, links: &mut Vec<String>, changed: &mut bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find("https://").into_iter().chain(rest.find("http://")).min() {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let len = bare_url_len(tail);
        let scheme = if tail.starts_with("https://") { 8 } else { 7 };
        if len <= scheme {
            out.push_str(&tail[..scheme]);
            rest = &tail[scheme..];
            continue;
        }
        let url = &tail[..len];
        let slot = links.len();
        links.push(format!("<a href=\"{}\">{}</a>", url.replace('"', "&quot;"), url));
        out.push_str(&format!("\u{E003}{slot}\u{E004}"));
        *changed = true;
        rest = &tail[len..];
    }
    out.push_str(rest);
    out
}

fn inline(line: &str, changed: &mut bool) -> String {
    // 코드 구간은 다른 표시를 해석하지 않는다
    let mut out = String::new();
    let ticks = line.matches('`').count();
    for (i, part) in line.split('`').enumerate() {
        if i % 2 == 1 && ticks >= 2 && i < ticks {
            out.push_str(&format!("<code>{}</code>", esc(part)));
            *changed = true;
            continue;
        }
        let escaped = esc(part);
        // [글](URL) 및 bare URL 을 슬롯으로 빼 둔 뒤 강조 기호(*, __, ~~, ==)를 해석해 URL 안의 기호가 깨지지 않게 한다
        let mut links: Vec<String> = Vec::new();
        let mut p = String::with_capacity(escaped.len());
        let mut cursor = 0;
        while let Some(rel_a) = escaped[cursor..].find('[') {
            let a = cursor + rel_a;
            let Some(b) = escaped[a..].find("](").map(|x| x + a) else { break };
            if escaped[a + 1..b].contains(['[', ']']) {
                p.push_str(&linkify_plain(&escaped[cursor..a + 1], &mut links, changed));
                cursor = a + 1;
                continue;
            }
            let Some(c) = find_link_end(&escaped, b + 2) else {
                p.push_str(&linkify_plain(&escaped[cursor..a + 1], &mut links, changed));
                cursor = a + 1;
                continue;
            };
            let label = &escaped[a + 1..b];
            let url = &escaped[b + 2..c];
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                p.push_str(&linkify_plain(&escaped[cursor..c + 1], &mut links, changed));
                cursor = c + 1;
                continue;
            }
            p.push_str(&linkify_plain(&escaped[cursor..a], &mut links, changed));
            let slot = links.len();
            links.push(format!("<a href=\"{}\">{}</a>", url.replace('"', "&quot;"), label));
            p.push_str(&format!("\u{E003}{slot}\u{E004}"));
            *changed = true;
            cursor = c + 1;
        }
        p.push_str(&linkify_plain(&escaped[cursor..], &mut links, changed));
        p = wrap(&p, "**", "strong", changed);
        p = wrap(&p, "__", "u", changed);
        p = wrap(&p, "~~", "s", changed);
        p = wrap(&p, "==", "mark", changed);
        p = wrap(&p, "*", "em", changed);
        for (slot, tag) in links.iter().enumerate() {
            p = p.replace(&format!("\u{E003}{slot}\u{E004}"), tag);
        }
        out.push_str(&p);
    }
    out
}

#[cfg(test)]
pub fn to_html(text: &str) -> Option<String> {
    to_html_with(text, &[])
}

fn replace_mention(seg: &str, at: &str, replacement: &str) -> (String, bool) {
    let mut out = String::with_capacity(seg.len());
    let mut rest = seg;
    let mut matched = false;
    while let Some(pos) = rest.find(at) {
        let after_idx = pos + at.len();
        let after = &rest[after_idx..];
        if is_mention_boundary(after) {
            out.push_str(&rest[..pos]);
            out.push_str(replacement);
            rest = after;
            matched = true;
        } else {
            out.push_str(&rest[..after_idx]);
            rest = after;
        }
    }
    out.push_str(rest);
    (out, matched)
}

/// 멘션(이름, 사용자 gid)이 있으면 "@이름" 을 Asana 멘션 링크 `<a data-asana-gid="…"/>` 로 바꾼다(웹이 이름 알약으로 보인다).
/// 코드 블록(```)과 인라인 코드(`…`) 안에서는 치환하지 않는다.
pub fn to_html_with(text: &str, mentions: &[(String, String)]) -> Option<String> {
    let mut used: Vec<&str> = Vec::new();
    let mut sorted: Vec<&(String, String)> = mentions.iter().filter(|(n, _)| !n.is_empty()).collect();
    sorted.sort_by_key(|(n, _)| std::cmp::Reverse(n.chars().count()));

    let mut marked = String::with_capacity(text.len());
    let mut in_pre = false;
    let lines: Vec<&str> = text.split('\n').collect();
    for (idx, line) in lines.iter().enumerate() {
        if is_code_fence(line, in_pre) {
            in_pre = !in_pre;
            marked.push_str(line);
        } else if in_pre {
            marked.push_str(line);
        } else if line.trim() == "---" {
            marked.push('\u{E002}');
        } else if sorted.is_empty() {
            marked.push_str(line);
        } else {
            let ticks = line.matches('`').count();
            for (pi, part) in line.split('`').enumerate() {
                if pi > 0 {
                    marked.push('`');
                }
                if pi % 2 == 1 && ticks >= 2 && pi < ticks {
                    marked.push_str(part);
                } else {
                    let mut seg = part.to_string();
                    for (name, gid) in &sorted {
                        let at = format!("@{name}");
                        if !seg.contains(&at) {
                            continue;
                        }
                        let slot = used.iter().position(|u| *u == gid.as_str()).unwrap_or(used.len());
                        let placeholder = format!("\u{E000}{slot}\u{E001}");
                        let (next_seg, matched) = replace_mention(&seg, &at, &placeholder);
                        if matched {
                            if slot == used.len() {
                                used.push(gid.as_str());
                            }
                            seg = next_seg;
                        }
                    }
                    marked.push_str(&seg);
                }
            }
        }
        if idx + 1 < lines.len() {
            marked.push('\n');
        }
    }

    let has_rule = marked.contains('\u{E002}');
    let mut html = to_html_inner(&marked, !used.is_empty() || has_rule)?;
    if has_rule {
        html = html
            .replace("\n\u{E002}\n", "<hr/>")
            .replace("\n\u{E002}", "<hr/>")
            .replace("\u{E002}\n", "<hr/>")
            .replace("\u{E002}", "<hr/>");
    }
    for (i, gid) in used.iter().enumerate() {
        html = html.replace(&format!("\u{E000}{i}\u{E001}"), &format!("<a data-asana-gid=\"{}\"/>", esc(gid)));
    }
    Some(html)
}

/// 댓글·답글·수정용: 인라인 이미지(`<img data-asana-gid="…"/>`)가 있으면 `<body>` 안에 함께 묶어 반환한다.
pub fn to_html_with_images(text: &str, mentions: &[(String, String)], image_gids: &[String]) -> Option<String> {
    if image_gids.is_empty() {
        return to_html_with(text, mentions);
    }
    let imgs: String = image_gids
        .iter()
        .filter(|g| !g.is_empty())
        .map(|g| format!("<img data-asana-gid=\"{}\"/>", esc(g)))
        .collect::<Vec<_>>()
        .join("\n");
    if imgs.is_empty() {
        return to_html_with(text, mentions);
    }
    if text.trim().is_empty() {
        return Some(format!("<body>{imgs}</body>"));
    }
    let base = to_html_with(text, mentions).unwrap_or_else(|| format!("<body>{}</body>", esc(text)));
    let inner = base.strip_prefix("<body>").and_then(|s| s.strip_suffix("</body>")).unwrap_or(&base);
    Some(format!("<body>{imgs}\n{inner}</body>"))
}

/// 작업 설명용(html_notes): 받는 태그가 댓글과 달라 h3 → h2, 강조(mark)는 글만 남기고, "---" 줄은 <hr/>.
pub fn to_notes_html(text: &str, mentions: &[(String, String)]) -> Option<String> {
    let html = to_html_with(text, mentions)?;
    Some(html.replace("<h3>", "<h2>").replace("</h3>", "</h2>").replace("<mark>", "").replace("</mark>", ""))
}

fn close_lists(out: &mut String, stack: &mut Vec<&'static str>, target_len: usize) {
    while stack.len() > target_len {
        let tag = stack.pop().unwrap();
        out.push_str("</li></");
        out.push_str(tag);
        out.push('>');
    }
}

fn parse_list_line(line: &str) -> Option<(&'static str, usize, &str)> {
    let mut spaces = 0usize;
    let mut byte_idx = 0usize;
    for (idx, ch) in line.char_indices() {
        match ch {
            ' ' => spaces += 1,
            '\t' => spaces += 2,
            _ => {
                byte_idx = idx;
                break;
            }
        }
        byte_idx = idx + ch.len_utf8();
    }
    let rest = &line[byte_idx..];
    let level = spaces / 2;
    if let Some(c) = rest.strip_prefix("- ").or_else(|| rest.strip_prefix("• ")) {
        return Some(("ul", level, c));
    }
    if let Some((n, c)) = rest.split_once(". ")
        && !n.is_empty()
        && n.chars().all(|ch| ch.is_ascii_digit())
    {
        return Some(("ol", level, c));
    }
    None
}

fn to_html_inner(text: &str, force: bool) -> Option<String> {
    let mut changed = force;
    let mut out = String::from("<body>");
    let mut list_stack: Vec<&'static str> = Vec::new();
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let mut pre: Option<Vec<&str>> = None;
    for (i, line) in lines.iter().enumerate() {
        // ``` 또는 ```rust 같은 언어 지정 코드 블록(livefmt 와 동일 규칙)
        if is_code_fence(line, pre.is_some()) {
            match pre.take() {
                Some(body) => {
                    close_lists(&mut out, &mut list_stack, 0);
                    out.push_str(&format!("<pre>{}</pre>", esc(&body.join("\n"))));
                    changed = true;
                }
                None => pre = Some(Vec::new()),
            }
            continue;
        }
        if let Some(body) = pre.as_mut() {
            body.push(line);
            continue;
        }
        let block = [("### ", "h3"), ("## ", "h2"), ("# ", "h1"), ("> ", "blockquote")].iter().find_map(|(p, tag)| line.strip_prefix(p).map(|c| (*tag, c)));
        if let Some((tag, content)) = block {
            close_lists(&mut out, &mut list_stack, 0);
            let html = inline(content, &mut changed);
            out.push_str(&format!("<{tag}>{html}</{tag}>"));
            changed = true;
            continue;
        }
        if let Some((kind, raw_level, content)) = parse_list_line(line) {
            let level = raw_level.min(list_stack.len());
            let target = level + 1;
            let html = inline(content, &mut changed);
            changed = true;
            if target > list_stack.len() {
                out.push_str(&format!("<{kind}><li>{html}"));
                list_stack.push(kind);
            } else {
                close_lists(&mut out, &mut list_stack, target);
                if list_stack.last().copied() == Some(kind) {
                    out.push_str(&format!("</li><li>{html}"));
                } else {
                    let old = list_stack.pop().unwrap();
                    out.push_str(&format!("</li></{old}><{kind}><li>{html}"));
                    list_stack.push(kind);
                }
            }
            continue;
        }
        close_lists(&mut out, &mut list_stack, 0);
        let html = inline(line, &mut changed);
        out.push_str(&html);
        if i + 1 < lines.len() {
            out.push('\n');
        }
    }
    close_lists(&mut out, &mut list_stack, 0);
    // 닫히지 않은 ``` 는 그대로 글자로
    if let Some(body) = pre {
        out.push_str("```");
        for l in body {
            out.push('\n');
            out.push_str(&inline(l, &mut changed));
        }
    }
    out.push_str("</body>");
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::{to_html, to_html_with};

    #[test]
    fn plain_stays_plain() {
        assert_eq!(to_html("그냥 <글> & 끝"), None);
    }

    #[test]
    fn mentions_become_links() {
        let m = vec![("Sam Kim".to_string(), "123".to_string()), ("Sam".to_string(), "9".to_string())];
        assert_eq!(to_html_with("hi @Sam Kim and @Sam", &m).unwrap(), "<body>hi <a data-asana-gid=\"123\"/> and <a data-asana-gid=\"9\"/></body>");
        assert_eq!(to_html_with("**@Sam** look", &m).unwrap(), "<body><strong><a data-asana-gid=\"9\"/></strong> look</body>");
        assert_eq!(to_html_with("no mention", &m), None, "plain text stays plain");
        assert_eq!(to_html_with("`@Sam` and @Sam", &m).unwrap(), "<body><code>@Sam</code> and <a data-asana-gid=\"9\"/></body>");
    }

    #[test]
    fn notes_rule_and_heading() {
        assert_eq!(super::to_notes_html("a\n---\n### b", &[]).unwrap(), "<body>a<hr/><h2>b</h2></body>");
    }

    #[test]
    fn inline_marks() {
        assert_eq!(to_html("**굵게** *기울임* __밑줄__ ~~취소~~ `a<b`").unwrap(), "<body><strong>굵게</strong> <em>기울임</em> <u>밑줄</u> <s>취소</s> <code>a&lt;b</code></body>");
    }

    #[test]
    fn links_and_lists() {
        let h = to_html("보기 [x](noturl) [문서](https://ex.com/a)\n- 하나\n- 둘\n1. 첫\n2. 둘째\n끝").unwrap();
        assert_eq!(h, "<body>보기 [x](noturl) <a href=\"https://ex.com/a\">문서</a>\n<ul><li>하나</li><li>둘</li></ul><ol><li>첫</li><li>둘째</li></ol>끝</body>");
    }

    #[test]
    fn nested_lists() {
        let h = to_html("- 상위\n  - 하위 1\n  - 하위 2\n    1. 깊이 2\n- 다음").unwrap();
        assert_eq!(h, "<body><ul><li>상위<ul><li>하위 1</li><li>하위 2<ol><li>깊이 2</li></ol></li></ul></li><li>다음</li></ul></body>");
    }

    #[test]
    fn blocks_and_highlight() {
        let h = to_html("# 큰\n## 중간\n### 작은\n> 인용 ==강조==\n```rust\na < b\n  들여쓰기\n```\n끝").unwrap();
        assert_eq!(h, "<body><h1>큰</h1><h2>중간</h2><h3>작은</h3><blockquote>인용 <mark>강조</mark></blockquote><pre>a &lt; b\n  들여쓰기</pre>끝</body>");
    }

    #[test]
    fn code_is_not_parsed() {
        assert_eq!(to_html("`**x**`").unwrap(), "<body><code>**x**</code></body>");
    }

    #[test]
    fn link_balanced_parens_mention_boundary_and_intraword_underscore() {
        // 괄호가 포함된 URL 이 중간에 잘리지 않는다
        let wiki = "참고 [Rust](https://en.wikipedia.org/wiki/Rust_(programming_language)) 끝";
        assert_eq!(
            to_html(wiki).unwrap(),
            "<body>참고 <a href=\"https://en.wikipedia.org/wiki/Rust_(programming_language)\">Rust</a> 끝</body>"
        );
        // @Sam 은 @Samsung 이나 @Sam김 을 깨뜨리지 않는다
        let m = vec![("Sam".to_string(), "9".to_string()), ("Sam Kim".to_string(), "12".to_string())];
        assert_eq!(to_html_with("hello @Samsung and @Sam_2 and @Sam김", &m), None);
        assert_eq!(
            to_html_with("@Samsung @Sam @Sam Kim", &m).unwrap(),
            "<body>@Samsung <a data-asana-gid=\"9\"/> <a data-asana-gid=\"12\"/></body>"
        );
        // 식별자 내부 __ 는 밑줄로 해석하지 않는다
        assert_eq!(to_html("foo__bar__baz"), None);
        assert_eq!(to_html("foo__bar__baz __실제밑줄__").unwrap(), "<body>foo__bar__baz <u>실제밑줄</u></body>");
    }

    #[test]
    fn inline_images_embed_into_comment_html() {
        let imgs = vec!["9001".to_string()];
        assert_eq!(
            super::to_html_with_images("", &[], &imgs).unwrap(),
            "<body><img data-asana-gid=\"9001\"/></body>"
        );
        assert_eq!(
            super::to_html_with_images("test..", &[], &imgs).unwrap(),
            "<body><img data-asana-gid=\"9001\"/>\ntest..</body>"
        );
        let m = vec![("Arnold".to_string(), "42".to_string())];
        assert_eq!(
            super::to_html_with_images("@Arnold **확인** 부탁드립니다", &m, &["9001".into(), "9002".into()]).unwrap(),
            "<body><img data-asana-gid=\"9001\"/>\n<img data-asana-gid=\"9002\"/>\n<a data-asana-gid=\"42\"/> <strong>확인</strong> 부탁드립니다</body>"
        );
    }
}

//! 표시 문법 실시간 서식(댓글·설명 편집기): `**굵게**` 의 글자는 입력하는 동안 굵게, 표시 기호는 흐리게.
//! iced text_editor 의 highlighter 로 구간마다 색·글꼴만 바꾼다(글자는 그대로라 한글 입력·커서·되돌리기가 그대로 동작).
//! 해석 규칙은 보낼 때 쓰는 fmt.rs 와 같다.

use iced::advanced::text::highlighter::{self, Format};
use iced::font::{Style as FontStyle, Weight};
use iced::{Color, Font};
use std::ops::Range;

/// 구간의 뜻(겹칠 수 있어 비트로)
pub mod flag {
    pub const MARKER: u16 = 1;
    pub const BOLD: u16 = 1 << 1;
    pub const ITALIC: u16 = 1 << 2;
    pub const CODE: u16 = 1 << 3;
    pub const STRIKE: u16 = 1 << 4;
    pub const MARK: u16 = 1 << 5;
    pub const LINK: u16 = 1 << 6;
    pub const URL: u16 = 1 << 7;
    pub const MENTION: u16 = 1 << 8;
    pub const HEADING: u16 = 1 << 9;
    pub const QUOTE: u16 = 1 << 10;
    pub const UNDERLINE: u16 = 1 << 11;
}

/// 기울임꼴(Italic) 적용이 안전한 문자 판정(라틴·ASCII 기호·공백 등 < U+0250).
/// IBM Plex Sans KR 은 한글 기울임꼴이 없어 한글에 Italic 을 주면 글자가 사라질 수 있다.
pub(crate) fn is_italic_safe_char(c: char) -> bool {
    (c as u32) < 0x0250
}

/// 문자열을 기울임꼴 안전 구간(`true`)과 비라틴 구간(`false`)으로 분할한다.
/// 혼합 스팬(`*Hello 세계*`)에서도 라틴 부분에 기울임이 유지되게 한다.
pub(crate) fn split_italic_runs(text: &str) -> Vec<(Range<usize>, bool)> {
    let mut out: Vec<(Range<usize>, bool)> = Vec::new();
    let mut cur_start = 0;
    let mut cur_safe: Option<bool> = None;
    for (idx, ch) in text.char_indices() {
        let safe = is_italic_safe_char(ch);
        match cur_safe {
            None => {
                cur_start = idx;
                cur_safe = Some(safe);
            }
            Some(prev) if prev != safe => {
                out.push((cur_start..idx, prev));
                cur_start = idx;
                cur_safe = Some(safe);
            }
            Some(_) => {}
        }
    }
    if let Some(prev) = cur_safe {
        out.push((cur_start..text.len(), prev));
    }
    out
}

/// 한 줄을 (바이트 구간, 뜻) 들로. in_code = 위에서 ``` 가 열려 있음. names = 이 글에 넣은 멘션 이름.
pub fn analyze(line: &str, in_code: bool, names: &[String]) -> Vec<(Range<usize>, u16)> {
    use flag::*;
    let n = line.len();
    let mut f = vec![0u16; n];
    let set = |f: &mut Vec<u16>, r: Range<usize>, v: u16| {
        for x in &mut f[r] {
            *x |= v;
        }
    };
    if crate::fmt::is_code_fence(line, in_code) {
        set(&mut f, 0..n, MARKER);
        return runs(&f);
    }
    if in_code {
        set(&mut f, 0..n, CODE);
        return runs(&f);
    }
    if line.trim() == "---" {
        set(&mut f, 0..n, MARKER);
        return runs(&f);
    }
    // 줄 머리 표시(들여쓴 중첩 목록 포함)
    let mut start = 0;
    let heads = [("### ", HEADING), ("## ", HEADING), ("# ", HEADING), ("> ", QUOTE)];
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let trimmed = &line[indent_len..];
    if let Some((p, v)) = heads.iter().find(|(p, _)| line.starts_with(p)) {
        start = p.len();
        set(&mut f, 0..start, MARKER | *v);
        set(&mut f, start..n, *v);
    } else if let Some(p) = ["- ", "• "].iter().find(|p| trimmed.starts_with(*p)) {
        start = indent_len + p.len();
        set(&mut f, indent_len..start, MARKER);
    } else if let Some((num, _)) = trimmed.split_once(". ")
        && !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
    {
        start = indent_len + num.len() + 2;
        set(&mut f, indent_len..start, MARKER);
    }
    // 보낼 때(fmt::inline)와 같게: 짝이 맞는 ` 구간만 코드, 홀수 개의 마지막 ` 이후는 평문으로 처리
    let ticks: Vec<usize> = line[start..].match_indices('`').map(|(i, _)| start + i).collect();
    let paired = (ticks.len() / 2) * 2;
    let mut segs: Vec<(usize, usize, bool)> = Vec::new();
    let mut from = start;
    for (k, &t) in ticks.iter().chain(std::iter::once(&n)).enumerate() {
        segs.push((from, t, k % 2 == 1 && k < paired));
        if t < n {
            set(&mut f, t..t + 1, if k < paired { MARKER | CODE } else { 0 });
        }
        from = (t + 1).min(n);
    }
    for (a, b, code) in segs {
        if code {
            set(&mut f, a..b, CODE);
        } else {
            inline(line, a, b, &mut f);
        }
    }
    // @멘션(긴 이름 우선, 코드 밖 + 단어 경계 일치 시에만)
    let mut sorted_names: Vec<&str> = names.iter().map(String::as_str).filter(|x| !x.is_empty()).collect();
    sorted_names.sort_by_key(|name| std::cmp::Reverse(name.chars().count()));
    for name in sorted_names {
        let at = format!("@{name}");
        for (p, _) in line.match_indices(&at) {
            let end = p + at.len();
            if crate::fmt::is_mention_boundary(&line[end..]) && f[p..end].iter().all(|v| *v & (CODE | MENTION) == 0) {
                set(&mut f, p..end, MENTION);
            }
        }
    }
    runs(&f)
}

/// 코드 밖 한 조각 [a, b): [글](http…) 링크, 그다음 **·__·~~·==·* 짝(fmt::wrap 과 같이 왼쪽부터, 빈 짝이면 멈춤)
fn inline(line: &str, a: usize, b: usize, f: &mut [u16]) {
    use flag::*;
    let seg = &line[a..b];
    let mut taken = vec![false; seg.len()];
    let mut i = 0;
    while let Some(o) = seg[i..].find('[').map(|x| x + i) {
        let Some(c) = seg[o..].find("](").map(|x| x + o) else { break };
        if seg[o + 1..c].contains(['[', ']']) {
            i = o + 1;
            continue;
        }
        let Some(e) = crate::fmt::find_link_end(seg, c + 2) else {
            i = o + 1;
            continue;
        };
        let url = &seg[c + 2..e];
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            i = e + 1;
            continue;
        }
        f[a + o] |= MARKER;
        f[a + o + 1..a + c].iter_mut().for_each(|x| *x |= LINK);
        f[a + c..a + e + 1].iter_mut().for_each(|x| *x |= URL);
        taken[o] = true;
        taken[c..=e].iter_mut().for_each(|t| *t = true);
        i = e + 1;
    }
    let free = |taken: &[bool], from: usize, m: &str| -> Option<usize> {
        let mut i = from;
        loop {
            let p = seg.get(i..)?.find(m)? + i;
            if !taken[p..p + m.len()].iter().any(|t| *t) {
                return Some(p);
            }
            i = p + m.len();
        }
    };
    for (m, v) in [("**", BOLD), ("__", UNDERLINE), ("~~", STRIKE), ("==", MARK), ("*", ITALIC)] {
        let intraword_guard = m == "__";
        let mut from = 0;
        while let Some(p) = free(&taken, from, m) {
            if intraword_guard {
                let prev = line[..a + p].chars().next_back();
                if prev.is_some_and(crate::fmt::is_word_char) {
                    from = p + m.len();
                    continue;
                }
            }
            let mut q_from = p + m.len();
            let mut found_q = None;
            while let Some(q) = free(&taken, q_from, m) {
                if q == p + m.len() {
                    break;
                }
                if intraword_guard {
                    let next = line[a + q + m.len()..].chars().next();
                    if next.is_some_and(crate::fmt::is_word_char) {
                        q_from = q + m.len();
                        continue;
                    }
                }
                found_q = Some(q);
                break;
            }
            let Some(q) = found_q else {
                if intraword_guard {
                    from = p + m.len();
                    continue;
                }
                break;
            };
            for r in [p..p + m.len(), q..q + m.len()] {
                f[a + r.start..a + r.end].iter_mut().for_each(|x| *x |= MARKER | v);
                taken[r].iter_mut().for_each(|t| *t = true);
            }
            f[a + p + m.len()..a + q].iter_mut().for_each(|x| *x |= v);
            from = q + m.len();
        }
    }
}

fn runs(f: &[u16]) -> Vec<(Range<usize>, u16)> {
    let mut out: Vec<(Range<usize>, u16)> = Vec::new();
    for (i, v) in f.iter().enumerate() {
        match out.last_mut() {
            Some((r, w)) if *w == *v && r.end == i => r.end = i + 1,
            _ => out.push((i..i + 1, *v)),
        }
    }
    out.retain(|(_, v)| *v != 0);
    out
}

/// 문서 내용 기반 리비전(줄 수, 총 바이트 수, FNV-1a 해시).
/// 커서만 움직일 때는 값이 변하지 않아 매 프레임 0번 줄부터 전체 재하이라이트를 피한다.
fn content_rev(content: &iced::widget::text_editor::Content) -> (usize, usize, usize) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut bytes: usize = 0;
    let mut lines: usize = 0;
    for line in content.lines() {
        lines += 1;
        let b = line.text.as_bytes();
        bytes += b.len();
        for &byte in b {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= b'\n' as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (lines, bytes, hash as usize)
}

/// 칠할 색·글꼴(팔레트에서) + 멘션 이름
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub names: Vec<String>,
    pub weak: Color,
    pub accent: Color,
    pub code: Color,
    pub mark: Color,
    pub base: Font,
    /// 문서 내용이 바뀔 때만 달라지는 버전(줄 수·바이트 수·내용 해시).
    /// 커서 이동만으로는 변하지 않으며, 실제 내용 변경 시에만 update() 가 보이는 줄을 처음부터 다시 칠한다.
    pub rev: (usize, usize, usize),
}

impl Settings {
    /// 앱 팔레트에서. names = 이 글에 넣은 멘션 이름
    pub fn new(pal: &crate::theme::Palette, names: Vec<String>, content: &iced::widget::text_editor::Content) -> Self {
        Self { names, weak: pal.text_weak, accent: pal.primary_text, code: pal.text, mark: pal.warning_text, base: crate::theme::regular(), rev: content_rev(content) }
    }
}

/// text_editor::highlight_with 에 넘기는 변환(구간 값이 곧 서식)
pub fn to_format(f: &Format<Font>, _: &iced::Theme) -> Format<Font> {
    *f
}

pub struct Live {
    settings: Settings,
    /// 줄 번호마다 "그 줄 시작에서 코드 블록 안인지"
    code_open: Vec<bool>,
    line: usize,
}

impl highlighter::Highlighter for Live {
    type Settings = Settings;
    type Highlight = Format<Font>;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Format<Font>)>;

    fn new(settings: &Settings) -> Self {
        Self { settings: settings.clone(), code_open: vec![false], line: 0 }
    }

    fn update(&mut self, s: &Settings) {
        if &self.settings == s {
            return;
        }
        self.settings = s.clone();
        self.change_line(0);
    }

    fn change_line(&mut self, line: usize) {
        self.line = line.min(self.code_open.len().saturating_sub(1));
        self.code_open.truncate(self.line + 1);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let in_code = self.code_open.get(self.line).copied().unwrap_or(false);
        let next = if crate::fmt::is_code_fence(line, in_code) { !in_code } else { in_code };
        self.line += 1;
        if self.code_open.len() <= self.line {
            self.code_open.push(next);
        } else {
            self.code_open[self.line] = next;
        }
        let s = &self.settings;
        let mut out = Vec::new();
        for (r, v) in analyze(line, in_code, &s.names) {
            if v & flag::ITALIC != 0 && v & flag::CODE == 0
                && let Some(slice) = line.get(r.clone())
            {
                for (sub, safe) in split_italic_runs(slice) {
                    out.push((r.start + sub.start..r.start + sub.end, format(v, s, safe)));
                }
            } else {
                out.push((r, format(v, s, false)));
            }
        }
        out.into_iter()
    }

    fn current_line(&self) -> usize {
        self.line
    }
}

/// 표시 기호(MARKER)는 흐린 색이지만 글꼴은 감싼 글자와 같게 한다 — cosmic-text 0.15(iced 0.14)는 ASCII 로만 된
/// 낱말을 첫 글자의 글꼴로 통째로 모양 짓는다(shape.rs "fast path"). `*BBB*` 의 `*` 가 보통 글꼴이면 BBB 도 기울지 않는다.
fn format(v: u16, s: &Settings, latin: bool) -> Format<Font> {
    use flag::*;
    let mut font = s.base;
    let mut color = None;
    if v & (BOLD | HEADING) != 0 {
        font.weight = Weight::Bold;
    }
    // iced 0.14 highlighter::Format 은 color·font 만 지원하고 밑줄(underline)을 직접 그리지 못한다.
    // 편집 중에도 __밑줄__ 구간을 평문과 구분할 수 있게 Medium 굵기 + 강조색(accent)을 적용한다.
    if v & UNDERLINE != 0 {
        if v & (BOLD | HEADING) == 0 {
            font.weight = Weight::Medium;
        }
        color = Some(s.accent);
    }
    // 한글처럼 기울임꼴이 없는 글자에 Italic 을 주면 글자가 사라진다 — 라틴 글자만
    if v & ITALIC != 0 && latin {
        font.style = FontStyle::Italic;
    }
    if v & CODE != 0 {
        font = crate::theme::mono();
        color = Some(s.code);
    }
    if v & (STRIKE | QUOTE) != 0 {
        color = Some(s.weak);
    }
    if v & MARK != 0 {
        color = Some(s.mark);
    }
    if v & (LINK | MENTION) != 0 {
        color = Some(s.accent);
    }
    if v & (URL | MARKER) != 0 {
        color = Some(s.weak);
    }
    Format { color, font: Some(font) }
}

#[cfg(test)]
mod tests {
    use super::flag::*;
    use super::*;

    fn at(spans: &[(Range<usize>, u16)], line: &str, text: &str) -> u16 {
        let p = line.find(text).unwrap();
        spans.iter().find(|(r, _)| r.contains(&p)).map(|(_, v)| *v).unwrap_or(0)
    }

    #[test]
    fn bold_italic_code_markers() {
        let l = "서식 **굵게** 와 *기울임* `x=1`";
        let s = analyze(l, false, &[]);
        assert_eq!(at(&s, l, "굵게"), BOLD);
        assert_eq!(at(&s, l, "**"), MARKER | BOLD, "marker keeps the font of what it wraps");
        assert_eq!(at(&s, l, "기울임"), ITALIC);
        assert_eq!(at(&s, l, "x=1"), CODE);
        assert_eq!(at(&s, l, "와"), 0);
    }

    #[test]
    fn heading_quote_list_link_mention() {
        let h = "# 제목";
        assert_eq!(at(&analyze(h, false, &[]), h, "제목"), HEADING);
        let q = "> 인용";
        assert_eq!(at(&analyze(q, false, &[]), q, "인용"), QUOTE);
        let k = "보기 [링크](https://x.io) @Sam 님";
        let s = analyze(k, false, &["Sam".into()]);
        assert_eq!(at(&s, k, "링크"), LINK);
        assert_eq!(at(&s, k, "https"), URL);
        assert_eq!(at(&s, k, "@Sam"), MENTION);
        // 코드 안의 ** 는 굵게가 아니다, 코드를 건너 짝짓지 않는다, http 가 아닌 링크는 링크 아님
        let c = "`a**b**c`";
        assert_eq!(at(&analyze(c, false, &[]), c, "b"), CODE);
        let x = "**앞 `코드` 뒤**";
        assert_eq!(at(&analyze(x, false, &[]), x, "앞"), 0);
        let y = "[글](foo)";
        assert_eq!(at(&analyze(y, false, &[]), y, "글"), 0);
    }

    #[test]
    fn code_block_state_follows_fences() {
        use iced::advanced::text::highlighter::Highlighter;
        let s = Settings { names: vec![], weak: Color::BLACK, accent: Color::BLACK, code: Color::WHITE, mark: Color::BLACK, base: Font::DEFAULT, rev: (0, 0, 0) };
        let mut h = Live::new(&s);
        let lines = ["보통", "```", "**굵게 아님**", "```", "**굵게**"];
        let out: Vec<Vec<(Range<usize>, Format<Font>)>> = lines.iter().map(|l| h.highlight_line(l).collect()).collect();
        assert_eq!(out[2][0].1.font, Some(crate::theme::mono()), "inside code block");
        assert!(out[4].iter().any(|(_, f)| f.font.is_some_and(|x| x.weight == Weight::Bold)), "after block");
        // 줄이 바뀌면 그 줄부터 다시
        h.change_line(3);
        let again: Vec<_> = h.highlight_line(lines[3]).collect();
        assert_eq!(again[0].1.color, Some(Color::BLACK), "fence marker");
    }

    #[test]
    fn parity_with_fmt_fences_backticks_links_mentions_underline_and_mixed_italic() {
        use iced::advanced::text::highlighter::Highlighter;
        let s = Settings { names: vec!["Sam".into()], weak: Color::BLACK, accent: Color::from_rgb(0.2, 0.4, 0.9), code: Color::WHITE, mark: Color::BLACK, base: Font::DEFAULT, rev: (0, 0, 0) };
        let mut h = Live::new(&s);
        // 1. 언어 지정 코드 블록 펜스
        let lines = ["```rust", "**코드안**", "```", "**코드밖**"];
        let out: Vec<Vec<(Range<usize>, Format<Font>)>> = lines.iter().map(|l| h.highlight_line(l).collect()).collect();
        assert_eq!(out[0][0].1.color, Some(s.weak), "opening ```rust fence is marker");
        assert_eq!(out[1][0].1.font, Some(crate::theme::mono()), "inside ```rust block");
        assert!(out[3].iter().any(|(_, f)| f.font.is_some_and(|x| x.weight == Weight::Bold)), "after closing fence");

        // 2. 홀수 개 백틱: 짝 맞는 구간만 코드, 마지막 홀수 백틱 이후는 평문
        let odd = "`code` 및 `plain";
        let sp = analyze(odd, false, &[]);
        assert_eq!(at(&sp, odd, "code"), CODE);
        assert_eq!(at(&sp, odd, "plain"), 0);

        // 3. 비-HTTP 링크 뒤의 정상 링크와 괄호 균형 URL
        let links = "[x](noturl) [Wiki](https://en.wikipedia.org/wiki/Rust_(programming_language))";
        let sp = analyze(links, false, &[]);
        assert_eq!(at(&sp, links, "x"), 0);
        assert_eq!(at(&sp, links, "Wiki"), LINK);
        assert_eq!(at(&sp, links, "programming_language"), URL);

        // 4. @Sam 은 @Samsung 을 깨지 않음, foo__bar__baz 는 밑줄 아님
        let line = "@Samsung @Sam foo__bar__baz __밑줄__";
        let sp = analyze(line, false, &["Sam".into()]);
        assert_eq!(at(&sp, line, "@Samsung"), 0);
        assert_eq!(at(&sp, line, "@Sam "), MENTION);
        assert_eq!(at(&sp, line, "bar"), 0);
        assert_eq!(at(&sp, line, "밑줄"), UNDERLINE);

        // 5. UNDERLINE 시각 스타일 적용
        let uf = format(UNDERLINE, &s, false);
        assert_eq!(uf.color, Some(s.accent));
        assert_eq!(uf.font.unwrap().weight, Weight::Medium);

        // 6. 혼합 이탤릭(*Hello 세계*): 라틴은 Italic, 한글은 Normal
        let mut h2 = Live::new(&s);
        let mixed = "*Hello 세계*";
        let spans: Vec<_> = h2.highlight_line(mixed).collect();
        let hello_pos = mixed.find("Hello").unwrap();
        let ko_pos = mixed.find("세계").unwrap();
        let hello_fmt = spans.iter().find(|(r, _)| r.contains(&hello_pos)).unwrap().1;
        let ko_fmt = spans.iter().find(|(r, _)| r.contains(&ko_pos)).unwrap().1;
        assert_eq!(hello_fmt.font.unwrap().style, FontStyle::Italic);
        assert_eq!(ko_fmt.font.unwrap().style, FontStyle::Normal);

        // 7. 커서 이동만으로 rev 가 변하지 않음
        let mut c = iced::widget::text_editor::Content::with_text("hello\nworld");
        let r1 = Settings::new(&crate::theme::Palette::LIGHT, vec![], &c).rev;
        c.perform(iced::widget::text_editor::Action::Move(iced::widget::text_editor::Motion::Right));
        let r2 = Settings::new(&crate::theme::Palette::LIGHT, vec![], &c).rev;
        assert_eq!(r1, r2, "cursor movement must not invalidate highlight rev");
    }
}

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
    if line.trim_end() == "```" {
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
    // 줄 머리 표시
    let mut start = 0;
    let heads = [("### ", HEADING), ("## ", HEADING), ("# ", HEADING), ("> ", QUOTE), ("- ", 0), ("• ", 0)];
    if let Some((p, v)) = heads.iter().find(|(p, _)| line.starts_with(p)) {
        start = p.len();
        set(&mut f, 0..start, MARKER | *v);
        set(&mut f, start..n, *v);
    } else if let Some((num, _)) = line.split_once(". ")
        && !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
    {
        start = num.len() + 2;
        set(&mut f, 0..start, MARKER);
    }
    // 보낼 때(fmt::inline)와 같게: ` 로 나눈 홀수 조각은 코드(` 가 둘 이상일 때), 나머지 조각마다 링크·짝 표시
    let ticks: Vec<usize> = line[start..].match_indices('`').map(|(i, _)| start + i).collect();
    let mut segs: Vec<(usize, usize, bool)> = Vec::new();
    let mut from = start;
    for (k, &t) in ticks.iter().chain(std::iter::once(&n)).enumerate() {
        segs.push((from, t, k % 2 == 1 && ticks.len() >= 2));
        if t < n {
            set(&mut f, t..t + 1, if ticks.len() >= 2 { MARKER | CODE } else { 0 });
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
    // @멘션(고른 이름만)
    for name in names.iter().filter(|x| !x.is_empty()) {
        let at = format!("@{name}");
        for (p, _) in line.match_indices(&at) {
            set(&mut f, p..p + at.len(), MENTION);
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
        let Some(e) = seg[c..].find(')').map(|x| x + c) else { break };
        let url = &seg[c + 2..e];
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            break;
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
        let mut from = 0;
        while let Some(p) = free(&taken, from, m) {
            let Some(q) = free(&taken, p + m.len(), m) else { break };
            if q == p + m.len() {
                break;
            }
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

/// 칠할 색·글꼴(팔레트에서) + 멘션 이름
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub names: Vec<String>,
    pub weak: Color,
    pub accent: Color,
    pub code: Color,
    pub mark: Color,
    pub base: Font,
    /// 내용이 바뀔 때마다 달라지는 값(줄 수·커서). iced 0.14 편집기는 다시 그리기 전에 여러 번 고치면 마지막 수정 줄만
    /// 기억해(topmost_line_changed 를 덮어씀) 앞줄 서식이 낡는다 — 이 값이 바뀌면 update() 가 보이는 줄을 처음부터 다시 칠한다.
    pub rev: (usize, usize, usize),
}

impl Settings {
    /// 앱 팔레트에서. names = 이 글에 넣은 멘션 이름
    pub fn new(pal: &crate::theme::Palette, names: Vec<String>, content: &iced::widget::text_editor::Content) -> Self {
        let c = content.cursor().position;
        Self { names, weak: pal.text_weak, accent: pal.primary_text, code: pal.text, mark: pal.warning_text, base: crate::theme::regular(), rev: (content.line_count(), c.line, c.column) }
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
        self.settings = s.clone();
        self.change_line(0);
    }

    fn change_line(&mut self, line: usize) {
        self.line = line.min(self.code_open.len().saturating_sub(1));
        self.code_open.truncate(self.line + 1);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let in_code = self.code_open.get(self.line).copied().unwrap_or(false);
        let next = if line.trim_end() == "```" { !in_code } else { in_code };
        self.line += 1;
        if self.code_open.len() <= self.line {
            self.code_open.push(next);
        } else {
            self.code_open[self.line] = next;
        }
        let s = &self.settings;
        analyze(line, in_code, &s.names)
            .into_iter()
            .map(|(r, v)| {
                let latin = line.get(r.clone()).is_some_and(|t| t.chars().all(|c| (c as u32) < 0x0250 || !c.is_alphanumeric()));
                (r, format(v, s, latin))
            })
            .collect::<Vec<_>>()
            .into_iter()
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
}

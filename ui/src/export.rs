//! 내보내기·인쇄(웹 "Export or sync" · 작업 "Print"): 받아 둔 데이터로 CSV·인쇄용 HTML 을 만든다(Asana 추가 호출 없음).

use crate::html::{self, Block, Inline, Link};
use crate::i18n::Lang;
use crate::ipc::{CustomField, Story, TaskDetail, TaskList};
use crate::App;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PRINT_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
static PRINT_SEQ: AtomicU64 = AtomicU64::new(0);

/// CSV 셀 인코딩: 스프레드시트 수식 인젝션(`=`, `+`, `-`, `@`, `\t`, `\r` 시작) 방어 + RFC 4180 따옴표 처리.
fn csv_field(s: &str) -> String {
    let guarded: Cow<'_, str> = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        Cow::Owned(format!("'{s}"))
    } else {
        Cow::Borrowed(s)
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded.into_owned()
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn safe_href(url: &str) -> Option<&str> {
    let u = url.trim();
    if (u.starts_with("https://") || u.starts_with("http://")) && !u.chars().any(|c| c.is_control()) {
        Some(u)
    } else {
        None
    }
}

fn render_inlines(inlines: &[Inline], out: &mut String) {
    for run in inlines {
        let mut s = esc(&run.text).replace('\n', "<br>");
        if run.code {
            s = format!("<code>{s}</code>");
        }
        if run.mark {
            s = format!("<mark>{s}</mark>");
        }
        if run.strike {
            s = format!("<s>{s}</s>");
        }
        if run.underline {
            s = format!("<u>{s}</u>");
        }
        if run.italic {
            s = format!("<em>{s}</em>");
        }
        if run.bold {
            s = format!("<strong>{s}</strong>");
        }
        if let Some(link) = &run.link {
            let label = if s.is_empty() {
                match link {
                    Link::User(g) => format!("@{}", esc(g)),
                    Link::Task(g) => format!("#{}", esc(g)),
                    Link::Project(g) => esc(g),
                    Link::Story(_, u) | Link::Url(u) => esc(u),
                }
            } else {
                s
            };
            let href = match link {
                Link::Url(u) | Link::Story(_, u) => safe_href(u).map(str::to_string),
                Link::Task(g) => Some(format!("https://app.asana.com/0/0/{g}/f")),
                Link::Project(g) => Some(format!("https://app.asana.com/0/{g}/list")),
                Link::User(g) => Some(format!("https://app.asana.com/0/profile/{g}")),
            };
            s = match href {
                Some(h) => format!("<a href=\"{}\">{label}</a>", esc(&h)),
                None => label,
            };
        }
        out.push_str(&s);
    }
}

/// html::parse AST 를 안전한 태그 화이트리스트로 직렬화한다(XSS 차단).
fn sanitize_html_notes(raw: &str) -> String {
    let blocks = html::parse(raw);
    let mut out = String::new();
    for b in &blocks {
        match b {
            Block::Para(inlines) => {
                out.push_str("<p>");
                render_inlines(inlines, &mut out);
                out.push_str("</p>");
            }
            Block::Heading(lvl, inlines) => {
                let tag = match lvl {
                    1 => "h2",
                    2 => "h3",
                    _ => "h4",
                };
                out.push_str(&format!("<{tag}>"));
                render_inlines(inlines, &mut out);
                out.push_str(&format!("</{tag}>"));
            }
            Block::Quote(inlines) => {
                out.push_str("<blockquote>");
                render_inlines(inlines, &mut out);
                out.push_str("</blockquote>");
            }
            Block::Pre(code) => {
                out.push_str(&format!("<pre><code>{}</code></pre>", esc(code)));
            }
            Block::Rule => out.push_str("<hr>"),
            Block::Item { ordered, index, level, content } => {
                let pad = level.saturating_mul(16);
                let marker = if *ordered { format!("{index}. ") } else { "• ".to_string() };
                out.push_str(&format!("<p style=\"margin-left:{pad}px\">{marker}"));
                render_inlines(content, &mut out);
                out.push_str("</p>");
            }
            Block::Image { alt, src, .. } => {
                if let Some(u) = safe_href(src) {
                    out.push_str(&format!("<p><a href=\"{}\">[image: {}]</a></p>", esc(u), esc(alt)));
                } else {
                    out.push_str(&format!("<p>[image: {}]</p>", esc(alt)));
                }
            }
            Block::Table { rows } => {
                out.push_str("<table>");
                for row in rows {
                    out.push_str("<tr>");
                    for cell in row {
                        out.push_str("<td>");
                        render_inlines(cell, &mut out);
                        out.push_str("</td>");
                    }
                    out.push_str("</tr>");
                }
                out.push_str("</table>");
            }
        }
    }
    out
}

/// 지금 보이는 순서대로(필터·정렬·그룹 반영) CSV. 열은 웹 CSV 내보내기와 같은 이름.
pub fn list_csv(app: &App, list: &TaskList) -> String {
    let mut out = String::from("Task ID,Name,Section/Column,Assignee,Due Date,Completed At,Projects,Notes Link\n");
    for (section, rows) in crate::list::grouped(app, list) {
        for t in rows {
            let projects = t.projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
            let line = [
                t.gid.clone(),
                t.name.clone(),
                section.name.clone(),
                t.assignee.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
                t.due_on.clone().or_else(|| t.due_at.clone()).unwrap_or_default(),
                t.completed_at.clone().unwrap_or_default(),
                projects,
                format!("https://app.asana.com/0/0/{}/f", t.gid),
            ];
            out.push_str(&line.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
            out.push('\n');
        }
    }
    out
}

/// Excel 한글 깨짐 방지를 위해 UTF-8 BOM(`\u{FEFF}`)을 앞에 붙인 CSV.
#[allow(dead_code)]
pub fn list_csv_bom(app: &App, list: &TaskList) -> String {
    format!("\u{FEFF}{}", list_csv(app, list))
}

/// BOM 포함 여부를 선택하는 CSV 내보내기.
#[allow(dead_code)]
pub fn list_csv_with_options(app: &App, list: &TaskList, bom: bool) -> String {
    if bom { list_csv_bom(app, list) } else { list_csv(app, list) }
}

/// 목록 인쇄용 HTML(브라우저에서 열어 인쇄)
pub fn list_html(app: &App, list: &TaskList, title: &str) -> String {
    list_html_lang(app, list, title, app.lang)
}

/// 목록 인쇄용 HTML(언어 지정)
pub fn list_html_lang(app: &App, list: &TaskList, title: &str, lang: Lang) -> String {
    let mut body = String::new();
    for (section, rows) in crate::list::grouped(app, list) {
        if !section.name.is_empty() {
            body.push_str(&format!("<h2>{}</h2>", esc(&section.name)));
        }
        body.push_str("<ul>");
        for t in rows {
            let due = t.due_at.as_deref().or(t.due_on.as_deref()).unwrap_or("");
            let who = t.assignee.as_ref().map(|a| a.name.as_str()).unwrap_or("");
            body.push_str(&format!("<li>{} {}<span>{} {}</span></li>", if t.completed { "☑" } else { "☐" }, esc(&t.name), esc(who), esc(due)));
        }
        body.push_str("</ul>");
    }
    page(title, &body, lang)
}

fn format_custom_field_value(f: &CustomField) -> Option<String> {
    if let Some(dv) = f.display_value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(dv.to_string());
    }
    if !f.multi_enum_values.is_empty() {
        let joined = f.multi_enum_values.iter().map(|o| o.name.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    if let Some(tv) = f.text_value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(tv.to_string());
    }
    if let Some(dv) = f.date_value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(dv.to_string());
    }
    f.number_value.map(|n| if n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n}") })
}

fn render_comment_body(c: &Story) -> String {
    if !c.html_text.is_empty() {
        let rich = sanitize_html_notes(&c.html_text);
        if !rich.is_empty() {
            return rich;
        }
    }
    format!("<p>{}</p>", esc(&c.text).replace('\n', "<br>"))
}

fn render_comment_entry(c: &Story, is_reply: bool) -> String {
    let who = c.created_by.as_ref().map(|u| u.name.as_str()).unwrap_or("");
    let body = render_comment_body(c);
    if is_reply {
        format!("<div class=\"comment reply\"><b>{}</b> <small>{}</small>{body}</div>", esc(who), esc(&c.created_at))
    } else {
        format!("<div class=\"comment\"><b>{}</b> <small>{}</small>{body}</div>", esc(who), esc(&c.created_at))
    }
}

/// 작업 인쇄용 HTML(제목·필드·설명·하위 작업·댓글, 영문 기본 라벨 호환)
pub fn task_html(d: &TaskDetail) -> String {
    task_html_lang(d, Lang::En)
}

/// 작업 인쇄용 HTML(한국어/영어 라벨 지원, 시작일·마감시각·태그·커스텀 필드·서식 댓글·대댓글 반영)
pub fn task_html_lang(d: &TaskDetail, lang: Lang) -> String {
    let ko = lang == Lang::Ko;
    let lbl = |en: &'static str, kr: &'static str| if ko { kr } else { en };
    let mut body = format!("<h1>{}</h1><table>", esc(&d.row.name));
    let field = |k: &str, v: &str| format!("<tr><th>{}</th><td>{}</td></tr>", esc(k), esc(v));
    let assignee = d.row.assignee.as_ref().map(|a| a.name.as_str()).unwrap_or("");
    body.push_str(&field(lbl("Assignee", "담당자"), assignee));
    if let Some(start) = d.row.start_on.as_deref().filter(|s| !s.is_empty()) {
        body.push_str(&field(lbl("Start date", "시작일"), start));
    }
    let due = d.row.due_at.as_deref().or(d.row.due_on.as_deref()).unwrap_or("");
    body.push_str(&field(lbl("Due date", "마감일"), due));
    let projects = d
        .memberships
        .iter()
        .map(|m| match &m.section {
            Some(sec) if !sec.name.is_empty() => format!("{} / {}", m.project.name, sec.name),
            _ => m.project.name.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ");
    body.push_str(&field(lbl("Projects", "프로젝트"), &projects));
    let tags_src = if !d.tags.is_empty() { &d.tags } else { &d.row.tags };
    if !tags_src.is_empty() {
        let tags = tags_src.iter().map(|t| t.name.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        if !tags.is_empty() {
            body.push_str(&field(lbl("Tags", "태그"), &tags));
        }
    }
    let cf_src = if !d.custom_fields.is_empty() { &d.custom_fields } else { &d.row.custom_fields };
    for cf in cf_src {
        if !cf.name.is_empty()
            && let Some(val) = format_custom_field_value(cf)
        {
            body.push_str(&field(&cf.name, &val));
        }
    }
    body.push_str("</table>");
    let safe_notes = sanitize_html_notes(&d.html_notes);
    if !safe_notes.is_empty() {
        body.push_str(&format!("<h2>{}</h2><div class=notes>{safe_notes}</div>", lbl("Description", "설명")));
    } else if !d.notes.is_empty() {
        body.push_str(&format!("<h2>{}</h2><p>{}</p>", lbl("Description", "설명"), esc(&d.notes).replace('\n', "<br>")));
    }
    if !d.subtasks.is_empty() {
        body.push_str(&format!("<h2>{}</h2><ul>", lbl("Subtasks", "하위 작업")));
        for s in &d.subtasks {
            body.push_str(&format!("<li>{} {}</li>", if s.completed { "☑" } else { "☐" }, esc(&s.name)));
        }
        body.push_str("</ul>");
    }
    let comments: Vec<&Story> = d.stories.iter().filter(|s| s.kind == "comment").collect();
    if !comments.is_empty() {
        body.push_str(&format!("<h2>{}</h2>", lbl("Comments", "댓글")));
        // 최상위 댓글의 comment_gid/gid 를 기준으로 대댓글(anchor_gid)을 묶는다
        let mut parent_keys: HashSet<&str> = HashSet::new();
        for c in &comments {
            if let Some(cg) = c.comment_gid.as_deref().filter(|s| !s.is_empty()) {
                parent_keys.insert(cg);
            }
            if !c.gid.is_empty() {
                parent_keys.insert(c.gid.as_str());
            }
        }
        let mut replies_by_anchor: HashMap<&str, Vec<&Story>> = HashMap::new();
        let mut roots: Vec<&Story> = Vec::new();
        for c in &comments {
            let anchor = c.anchor_gid.as_deref().filter(|a| !a.is_empty() && *a != d.row.gid.as_str());
            if let Some(a) = anchor
                && parent_keys.contains(a)
                && c.comment_gid.as_deref() != Some(a)
                && c.gid.as_str() != a
            {
                replies_by_anchor.entry(a).or_default().push(c);
            } else {
                roots.push(c);
            }
        }
        for root in roots {
            body.push_str(&render_comment_entry(root, false));
            let key = root.comment_gid.as_deref().filter(|s| !s.is_empty()).unwrap_or(root.gid.as_str());
            if let Some(reps) = replies_by_anchor.remove(key) {
                for r in reps {
                    body.push_str(&render_comment_entry(r, true));
                }
            }
            if key != root.gid.as_str()
                && let Some(reps) = replies_by_anchor.remove(root.gid.as_str())
            {
                for r in reps {
                    body.push_str(&render_comment_entry(r, true));
                }
            }
        }
    }
    page(&d.row.name, &body, lang)
}

fn page(title: &str, body: &str, lang: Lang) -> String {
    let html_lang = if lang == Lang::Ko { "ko" } else { "en" };
    format!(
        "<!doctype html><html lang={html_lang}><meta charset=utf-8><title>{}</title><style>body{{font:14px/1.5 sans-serif;max-width:800px;margin:24px auto}}h1{{font-size:22px}}h2{{font-size:16px;margin-top:20px}}th{{text-align:left;color:#666;padding-right:16px;font-weight:normal;vertical-align:top}}li span{{color:#666;margin-left:8px;font-size:12px}}.comment{{margin:10px 0}}.reply{{margin-left:24px;border-left:2px solid #ddd;padding-left:10px}}</style><body onload=\"print()\">{}</body></html>",
        esc(title),
        body
    )
}

fn print_dir() -> PathBuf {
    if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(rt).join("asana-desktop-print");
    }
    if let Some(cache) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(cache).join("asana-desktop").join("print");
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join(".cache").join("asana-desktop").join("print");
    }
    std::env::temp_dir().join("asana-desktop-print")
}

/// `max_age` 보다 오래된 임시 인쇄 `.html` 파일을 정리한다.
fn prune_old_prints(dir: &Path, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("html") {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && let Ok(modified) = meta.modified()
            && let Ok(age) = now.duration_since(modified)
            && age >= max_age
        {
            let _ = std::fs::remove_file(&p);
        }
    }
}

fn write_print_file(dir: &Path, name: &str, html: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    prune_old_prints(dir, PRINT_MAX_AGE);
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(40).collect();
    let safe = if safe.is_empty() { "print".into() } else { safe };
    let pid = std::process::id();
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let seq = PRINT_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("{safe}-{pid}-{ts}-{seq}.html"));
    std::fs::write(&path, html).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(path)
}

/// 인쇄용 HTML 을 사용자 전용(0700/0600) 고유 임시 파일로 쓰고 기본 브라우저로 연다(브라우저의 인쇄 창이 뜬다)
pub fn open_print(name: &str, html: &str) -> Result<(), String> {
    let dir = print_dir();
    let path = write_print_file(&dir, name, html)?;
    std::process::Command::new("xdg-open").arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_fields() {
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("line\rbreak"), "\"line\rbreak\"");
        assert_eq!(csv_field("plain"), "plain");
    }

    #[test]
    fn csv_defends_against_formula_injection() {
        assert_eq!(csv_field("=SUM(A1:A2)"), "'=SUM(A1:A2)");
        assert_eq!(csv_field("+1+2"), "'+1+2");
        assert_eq!(csv_field("-cmd"), "'-cmd");
        assert_eq!(csv_field("@user"), "'@user");
        assert_eq!(csv_field("\tindented"), "'\tindented");
        assert_eq!(csv_field("\rcr"), "\"'\rcr\"");
        assert_eq!(csv_field("=HYPERLINK(\"http://x\",\"a,b\")"), "\"'=HYPERLINK(\"\"http://x\"\",\"\"a,b\"\")\"");
        let (app, _) = App::new();
        let list = TaskList {
            tasks: vec![crate::ipc::TaskRow { gid: "1".into(), name: "=SUM(A1)".into(), ..Default::default() }],
            ..Default::default()
        };
        let bom_csv = list_csv_with_options(&app, &list, true);
        assert!(bom_csv.starts_with('\u{FEFF}'), "UTF-8 BOM prefix expected");
        assert!(bom_csv.contains("'=SUM(A1)"), "formula injection escaped in list_csv_bom: {bom_csv}");
        assert!(!list_csv_with_options(&app, &list, false).starts_with('\u{FEFF}'));
    }

    #[test]
    fn task_html_sanitizes_scripts_and_unsafe_links() {
        let d = TaskDetail {
            row: crate::ipc::TaskRow { gid: "1".into(), name: "Test <script>".into(), ..Default::default() },
            html_notes: "<body><p>Hello <strong>world</strong><script>alert(1)</script></p><a href=\"javascript:alert(2)\">bad</a> <a href=\"https://example.com\">good</a><img src=\"x\" onerror=\"alert(3)\" alt=\"pic\"/></body>".into(),
            ..Default::default()
        };
        let out = task_html(&d);
        assert!(!out.contains("<script>"), "script tag leaked: {out}");
        assert!(!out.contains("javascript:"), "javascript href leaked: {out}");
        assert!(!out.contains("onerror"), "onerror attr leaked: {out}");
        assert!(out.contains("<strong>world</strong>"), "safe formatting preserved: {out}");
        assert!(out.contains("href=\"https://example.com\""), "safe link preserved: {out}");
    }

    #[test]
    fn task_html_lang_includes_rich_fields_tags_custom_fields_and_threaded_comments() {
        let d = TaskDetail {
            row: crate::ipc::TaskRow {
                gid: "t1".into(),
                name: "배포 점검".into(),
                start_on: Some("2026-11-20".into()),
                due_at: Some("2026-11-28T15:00:00Z".into()),
                ..Default::default()
            },
            tags: vec![crate::ipc::TagRef { gid: "tg1".into(), name: "긴급".into(), color: None }],
            custom_fields: vec![CustomField {
                gid: "cf1".into(),
                name: "우선순위".into(),
                display_value: Some("P0".into()),
                ..Default::default()
            }],
            stories: vec![
                Story {
                    gid: "s1".into(),
                    kind: "comment".into(),
                    text: "원본 댓글".into(),
                    html_text: "<body><strong>중요</strong> 확인</body>".into(),
                    created_at: "2026-11-28T01:00:00Z".into(),
                    comment_gid: Some("c1".into()),
                    anchor_gid: Some("t1".into()),
                    ..Default::default()
                },
                Story {
                    gid: "s2".into(),
                    kind: "comment".into(),
                    text: "대댓글".into(),
                    html_text: "<body><em>답변</em>입니다</body>".into(),
                    created_at: "2026-11-28T02:00:00Z".into(),
                    comment_gid: Some("c2".into()),
                    anchor_gid: Some("c1".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let out = task_html_lang(&d, Lang::Ko);
        assert!(out.contains("lang=ko"));
        assert!(out.contains("<th>시작일</th><td>2026-11-20</td>"));
        assert!(out.contains("<th>마감일</th><td>2026-11-28T15:00:00Z</td>"));
        assert!(out.contains("<th>태그</th><td>긴급</td>"));
        assert!(out.contains("<th>우선순위</th><td>P0</td>"));
        assert!(out.contains("<strong>중요</strong>"));
        assert!(out.contains("class=\"comment reply\""));
        assert!(out.contains("<em>답변</em>"));
    }

    #[test]
    fn print_files_are_unique_and_prune_stale() {
        let dir = std::env::temp_dir().join(format!("asana-print-test-{}-{}", std::process::id(), PRINT_SEQ.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let p1 = write_print_file(&dir, "same_name", "<html>1</html>").unwrap();
        let p2 = write_print_file(&dir, "same_name", "<html>2</html>").unwrap();
        assert_ne!(p1, p2, "consecutive print files must not collide");
        assert!(p1.exists() && p2.exists());
        // max_age = 0 으로 호출하면 기존 파일이 정리된다
        prune_old_prints(&dir, Duration::ZERO);
        assert!(!p1.exists() && !p2.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

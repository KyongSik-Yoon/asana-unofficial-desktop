//! 내보내기·인쇄(웹 "Export or sync" · 작업 "Print"): 받아 둔 데이터로 CSV·인쇄용 HTML 을 만든다(Asana 추가 호출 없음).

use crate::html::{self, Block, Inline, Link};
use crate::ipc::{TaskDetail, TaskList};
use crate::App;
use std::path::PathBuf;

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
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
            let href = match link {
                Link::Url(u) | Link::Story(_, u) => safe_href(u).map(str::to_string),
                Link::Task(g) => Some(format!("https://app.asana.com/0/0/{g}/f")),
                Link::Project(g) => Some(format!("https://app.asana.com/0/{g}/list")),
                Link::User(g) => Some(format!("https://app.asana.com/0/profile/{g}")),
            };
            if let Some(h) = href {
                s = format!("<a href=\"{}\">{s}</a>", esc(&h));
            }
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

/// 목록 인쇄용 HTML(브라우저에서 열어 인쇄)
pub fn list_html(app: &App, list: &TaskList, title: &str) -> String {
    let mut body = String::new();
    for (section, rows) in crate::list::grouped(app, list) {
        if !section.name.is_empty() {
            body.push_str(&format!("<h2>{}</h2>", esc(&section.name)));
        }
        body.push_str("<ul>");
        for t in rows {
            let due = t.due_on.clone().unwrap_or_default();
            let who = t.assignee.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            body.push_str(&format!("<li>{} {}<span>{} {}</span></li>", if t.completed { "☑" } else { "☐" }, esc(&t.name), esc(&who), esc(&due)));
        }
        body.push_str("</ul>");
    }
    page(title, &body)
}

/// 작업 인쇄용 HTML(제목·필드·설명·하위 작업·댓글)
pub fn task_html(d: &TaskDetail) -> String {
    let mut body = format!("<h1>{}</h1><table>", esc(&d.row.name));
    let field = |k: &str, v: String| format!("<tr><th>{}</th><td>{}</td></tr>", k, esc(&v));
    body.push_str(&field("Assignee", d.row.assignee.as_ref().map(|a| a.name.clone()).unwrap_or_default()));
    body.push_str(&field("Due date", d.row.due_on.clone().unwrap_or_default()));
    body.push_str(&field("Projects", d.memberships.iter().map(|m| m.project.name.clone()).collect::<Vec<_>>().join(", ")));
    body.push_str("</table>");
    let safe_notes = sanitize_html_notes(&d.html_notes);
    if !safe_notes.is_empty() {
        body.push_str(&format!("<h2>Description</h2><div class=notes>{safe_notes}</div>"));
    } else if !d.notes.is_empty() {
        body.push_str(&format!("<h2>Description</h2><p>{}</p>", esc(&d.notes).replace('\n', "<br>")));
    }
    if !d.subtasks.is_empty() {
        body.push_str("<h2>Subtasks</h2><ul>");
        for s in &d.subtasks {
            body.push_str(&format!("<li>{} {}</li>", if s.completed { "☑" } else { "☐" }, esc(&s.name)));
        }
        body.push_str("</ul>");
    }
    let comments: Vec<_> = d.stories.iter().filter(|s| s.kind == "comment").collect();
    if !comments.is_empty() {
        body.push_str("<h2>Comments</h2>");
        for c in comments {
            let who = c.created_by.as_ref().map(|u| u.name.clone()).unwrap_or_default();
            body.push_str(&format!("<p><b>{}</b> <small>{}</small><br>{}</p>", esc(&who), esc(&c.created_at), esc(&c.text).replace('\n', "<br>")));
        }
    }
    page(&d.row.name, &body)
}

fn page(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><meta charset=utf-8><title>{}</title><style>body{{font:14px/1.5 sans-serif;max-width:800px;margin:24px auto}}h1{{font-size:22px}}h2{{font-size:16px;margin-top:20px}}th{{text-align:left;color:#666;padding-right:16px;font-weight:normal}}li span{{color:#666;margin-left:8px;font-size:12px}}</style><body onload=\"print()\">{}</body>",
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

/// 인쇄용 HTML 을 사용자 전용(0700/0600) 임시 파일로 쓰고 기본 브라우저로 연다(브라우저의 인쇄 창이 뜬다)
pub fn open_print(name: &str, html: &str) -> Result<(), String> {
    let dir = print_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(40).collect();
    let safe = if safe.is_empty() { "print".into() } else { safe };
    let path = dir.join(format!("{safe}.html"));
    std::fs::write(&path, html).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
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
}

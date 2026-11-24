//! 내보내기·인쇄(웹 "Export or sync" · 작업 "Print"): 받아 둔 데이터로 CSV·인쇄용 HTML 을 만든다(Asana 추가 호출 없음).

use crate::ipc::{TaskDetail, TaskList};
use crate::App;

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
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
    let notes = d.html_notes.trim().trim_start_matches("<body>").trim_end_matches("</body>");
    if !notes.is_empty() {
        body.push_str(&format!("<h2>Description</h2><div class=notes>{notes}</div>"));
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

/// 인쇄용 HTML 을 임시 파일로 쓰고 기본 브라우저로 연다(브라우저의 인쇄 창이 뜬다)
pub fn open_print(name: &str, html: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join("asana-desktop-print");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(40).collect();
    let path = dir.join(format!("{safe}.html"));
    std::fs::write(&path, html).map_err(|e| e.to_string())?;
    std::process::Command::new("xdg-open").arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_fields() {
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("plain"), "plain");
    }
}

//! Asana 웹 URL(`https://app.asana.com/...`) 파싱·라우팅 및 브라우저 폴백 헬퍼.
//! 구형(`/0/...`)과 신형(`/1/<workspace>/...`) 주소를 모두 지원하며,
//! 앱이 지원하지 않는 웹 전용 경로(Messages, Knowledge, 규칙, 설정 등)는 브라우저로 폴백한다.

use crate::ListMode;
use std::sync::Mutex;

/// `asana-ui` 내부에서 브라우저로 열 때 `link-router` 재진입 루프를 차단하는 우회 환경변수.
pub const BROWSER_BYPASS_ENV: &str = "ASANA_OPEN_IN_BROWSER";

/// 브라우저 확장이 `asana-ui`의 폴백 요청을 다시 가로채지 않도록 붙이는 마커.
const WEB_BYPASS_MARKER: &str = "asana_web=1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteDest {
    Home,
    MyTasks,
    Inbox,
    Projects,
    Project(String),
    Portfolios,
    Portfolio(String),
    Team(String),
    Profile(String),
    Search(String),
    /// 특정 페이지 전환 없이 태스크 상세 패널만 열기(`/0/0/<task>`, `/1/<ws>/task/<task>` 등).
    TaskOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub workspace: Option<String>,
    pub dest: RouteDest,
    pub mode: Option<ListMode>,
    pub task_gid: Option<String>,
    pub comment_gid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    InApp(Route),
    External(String),
}

static INITIAL_ROUTE: Mutex<Option<Route>> = Mutex::new(None);

/// CLI 인자로 받은 초기 딥링크를 저장한다(`App::new`에서 소비).
pub fn set_initial(route: Route) {
    if let Ok(mut g) = INITIAL_ROUTE.lock() {
        *g = Some(route);
    }
}

/// 저장된 초기 딥링크를 꺼낸다.
pub fn take_initial() -> Option<Route> {
    INITIAL_ROUTE.lock().ok().and_then(|mut g| g.take())
}

/// 외부 URL을 기본 브라우저로 연다.
/// `ASANA_OPEN_IN_BROWSER=1`을 부여해 `link-router`가 다시 `asana-ui`로 되돌리지 않도록 차단하고,
/// `app.asana.com` URL에는 `asana_web=1` 마커를 붙여 브라우저 확장의 재진입 루프를 방지한다.
// 테스트 빌드에선 아래 cfg(not(test)) 블록이 빠져 early return 이 마지막 문장이 된다.
#[cfg_attr(test, allow(clippy::needless_return))]
pub fn open_in_browser(url: &str) {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return;
    }
    #[cfg(not(test))]
    {
        let final_url = append_web_bypass_marker(trimmed);
        let _ = std::process::Command::new("xdg-open")
            .arg(&final_url)
            .env(BROWSER_BYPASS_ENV, "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

fn append_web_bypass_marker(url: &str) -> String {
    if !url.contains("app.asana.com") || url.contains(WEB_BYPASS_MARKER) {
        return url.to_string();
    }
    if url.contains('#') {
        format!("{url}&{WEB_BYPASS_MARKER}")
    } else {
        format!("{url}#{WEB_BYPASS_MARKER}")
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `asana://open?url=...` 또는 `asana://app.asana.com/...` 스킴을 `https://...`로 정규화한다.
fn unwrap_asana_scheme(raw: &str) -> std::borrow::Cow<'_, str> {
    let Some(rest) = raw.strip_prefix("asana://") else {
        return std::borrow::Cow::Borrowed(raw);
    };
    if let Some(query) = rest.strip_prefix("open?").or_else(|| rest.strip_prefix("open/?")) {
        for pair in query.split('&') {
            if let Some(val) = pair.strip_prefix("url=") {
                return std::borrow::Cow::Owned(percent_decode(val));
            }
        }
    }
    std::borrow::Cow::Owned(format!("https://{rest}"))
}

fn is_gid(s: &str) -> bool {
    !s.is_empty() && s != "0" && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_project_mode(s: &str) -> Option<ListMode> {
    match s {
        "overview" => Some(ListMode::Overview),
        "list" => Some(ListMode::List),
        "board" => Some(ListMode::Board),
        "calendar" => Some(ListMode::Calendar),
        "dashboard" => Some(ListMode::Dashboard),
        "timeline" | "gantt" => Some(ListMode::Timeline),
        _ => None,
    }
}

fn parse_my_tasks_mode(s: &str) -> Option<ListMode> {
    match s {
        "list" => Some(ListMode::List),
        "board" => Some(ListMode::Board),
        "calendar" => Some(ListMode::Calendar),
        "dashboard" => Some(ListMode::Dashboard),
        "timeline" | "gantt" => Some(ListMode::Timeline),
        _ => None,
    }
}

/// 태스크 GID 뒤의 꼬리 세그먼트를 검증하고 선택적 댓글/스토리 GID를 추출한다.
fn parse_task_tail(tail: &[&str]) -> Option<Option<String>> {
    match tail {
        [] | ["f"] => Some(None),
        ["comment" | "story", cid] | ["comment" | "story", cid, "f"] if is_gid(cid) => Some(Some((*cid).to_string())),
        [cid] | [cid, "f"] if is_gid(cid) => Some(Some((*cid).to_string())),
        _ => None,
    }
}

fn extract_fragment_comment(frag: Option<&str>) -> Option<String> {
    let f = frag?.trim().trim_start_matches('#');
    if is_gid(f) {
        return Some(f.to_string());
    }
    let stripped = f.strip_prefix("comment-").or_else(|| f.strip_prefix("story-"))?;
    is_gid(stripped).then(|| stripped.to_string())
}

fn percent_decode_query(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn query_param(query: Option<&str>, keys: &[&str]) -> Option<String> {
    let q = query?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && keys.contains(&k)
        {
            let decoded = percent_decode_query(v).trim().to_string();
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    None
}

fn split_asana_url(raw: &str) -> Option<(&str, Option<&str>, Option<&str>)> {
    let s = raw.trim();
    let after_scheme = if s.len() > 8 && s[..8].eq_ignore_ascii_case("https://") {
        &s[8..]
    } else if s.len() > 7 && s[..7].eq_ignore_ascii_case("http://") {
        &s[7..]
    } else {
        return None;
    };
    let (authority, rest) = match after_scheme.find(['/', '?', '#']) {
        Some(idx) => (&after_scheme[..idx], &after_scheme[idx..]),
        None => (after_scheme, ""),
    };
    let host = authority.split(':').next().unwrap_or("");
    if !host.eq_ignore_ascii_case("app.asana.com") {
        return None;
    }
    let (before_frag, frag) = match rest.split_once('#') {
        Some((l, r)) => (l, Some(r)),
        None => (rest, None),
    };
    let (path, query) = match before_frag.split_once('?') {
        Some((l, r)) => (l, Some(r)),
        None => (before_frag, None),
    };
    Some((path, query, frag))
}

fn route(workspace: Option<String>, dest: RouteDest, mode: Option<ListMode>, task_gid: Option<String>, comment_gid: Option<String>) -> Route {
    Route { workspace, dest, mode, task_gid, comment_gid }
}

/// 신형 `/1/<workspace>/...` 경로 파싱.
fn parse_v1(ws_gid: &str, rest: &[&str], query: Option<&str>) -> Option<Route> {
    let ws = Some(ws_gid.to_string());
    match rest {
        [] | ["home"] => Some(route(ws, RouteDest::Home, None, None, None)),
        ["inbox"] => Some(route(ws, RouteDest::Inbox, None, None, None)),
        ["inbox", gid] if is_gid(gid) => Some(route(ws, RouteDest::Inbox, None, None, None)),
        ["inbox", igid, "item" | "task", tgid, tail @ ..] if is_gid(igid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::Inbox, None, Some((*tgid).into()), c))
        }
        ["inbox", "item" | "task", tgid, tail @ ..] if is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::Inbox, None, Some((*tgid).into()), c))
        }
        ["my_tasks" | "my-tasks"] => Some(route(ws, RouteDest::MyTasks, None, None, None)),
        ["my_tasks" | "my-tasks", gid] if is_gid(gid) => Some(route(ws, RouteDest::MyTasks, None, None, None)),
        ["my_tasks" | "my-tasks", view] => {
            let m = parse_my_tasks_mode(view)?;
            Some(route(ws, RouteDest::MyTasks, Some(m), None, None))
        }
        ["my_tasks" | "my-tasks", view, vgid] if is_gid(vgid) => {
            let m = parse_my_tasks_mode(view)?;
            Some(route(ws, RouteDest::MyTasks, Some(m), None, None))
        }
        ["my_tasks" | "my-tasks", gid, view] if is_gid(gid) => {
            let m = parse_my_tasks_mode(view)?;
            Some(route(ws, RouteDest::MyTasks, Some(m), None, None))
        }
        ["my_tasks" | "my-tasks", "task", tgid, tail @ ..] if is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::MyTasks, None, Some((*tgid).into()), c))
        }
        ["my_tasks" | "my-tasks", gid, "task", tgid, tail @ ..] if is_gid(gid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::MyTasks, None, Some((*tgid).into()), c))
        }
        ["my_tasks" | "my-tasks", view, "task", tgid, tail @ ..] if is_gid(tgid) => {
            let m = parse_my_tasks_mode(view)?;
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::MyTasks, Some(m), Some((*tgid).into()), c))
        }
        ["my_tasks" | "my-tasks", view, vgid, "task", tgid, tail @ ..] if is_gid(vgid) && is_gid(tgid) => {
            let m = parse_my_tasks_mode(view)?;
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::MyTasks, Some(m), Some((*tgid).into()), c))
        }
        ["my_tasks" | "my-tasks", gid, view, "task", tgid, tail @ ..] if is_gid(gid) && is_gid(tgid) => {
            let m = parse_my_tasks_mode(view)?;
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::MyTasks, Some(m), Some((*tgid).into()), c))
        }
        ["task", tgid, tail @ ..] if is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::TaskOnly, None, Some((*tgid).into()), c))
        }
        ["projects"] => Some(route(ws, RouteDest::Projects, None, None, None)),
        ["project", pgid] if is_gid(pgid) => Some(route(ws, RouteDest::Project((*pgid).into()), None, None, None)),
        ["project", pgid, "task", tgid, tail @ ..] if is_gid(pgid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::Project((*pgid).into()), None, Some((*tgid).into()), c))
        }
        ["project", pgid, view] if is_gid(pgid) => {
            let m = parse_project_mode(view)?;
            Some(route(ws, RouteDest::Project((*pgid).into()), Some(m), None, None))
        }
        ["project", pgid, view, vgid] if is_gid(pgid) && is_gid(vgid) => {
            let m = parse_project_mode(view)?;
            Some(route(ws, RouteDest::Project((*pgid).into()), Some(m), None, None))
        }
        ["project", pgid, view, "task", tgid, tail @ ..] if is_gid(pgid) && is_gid(tgid) => {
            let m = parse_project_mode(view)?;
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::Project((*pgid).into()), Some(m), Some((*tgid).into()), c))
        }
        ["project", pgid, view, vgid, "task", tgid, tail @ ..] if is_gid(pgid) && is_gid(vgid) && is_gid(tgid) => {
            let m = parse_project_mode(view)?;
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::Project((*pgid).into()), Some(m), Some((*tgid).into()), c))
        }
        ["portfolios"] => Some(route(ws, RouteDest::Portfolios, None, None, None)),
        ["portfolio", pfgid] | ["portfolio", pfgid, "list"] if is_gid(pfgid) => {
            Some(route(ws, RouteDest::Portfolio((*pfgid).into()), None, None, None))
        }
        ["portfolio", pfgid, "list", vgid] if is_gid(pfgid) && is_gid(vgid) => {
            Some(route(ws, RouteDest::Portfolio((*pfgid).into()), None, None, None))
        }
        ["team", tgid] | ["team", tgid, "overview" | "projects" | "members"] if is_gid(tgid) => {
            Some(route(ws, RouteDest::Team((*tgid).into()), None, None, None))
        }
        ["user" | "profile", ugid] | ["user" | "profile", ugid, "list" | "profile" | "overview" | "tasks"] if is_gid(ugid) => {
            Some(route(ws, RouteDest::Profile((*ugid).into()), None, None, None))
        }
        ["user" | "profile", ugid, "task", tgid, tail @ ..] if is_gid(ugid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::Profile((*ugid).into()), None, Some((*tgid).into()), c))
        }
        ["search"] => {
            let q = query_param(query, &["q", "text"])?;
            Some(route(ws, RouteDest::Search(q), None, None, None))
        }
        ["search", sgid, "task", tgid, tail @ ..] if is_gid(sgid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(ws, RouteDest::TaskOnly, None, Some((*tgid).into()), c))
        }
        _ => None,
    }
}

/// 구형 `/0/...` 경로 파싱.
fn parse_v0(rest: &[&str], query: Option<&str>) -> Option<Route> {
    match rest {
        [] | ["home"] => Some(route(None, RouteDest::Home, None, None, None)),
        ["home", ws_gid] if is_gid(ws_gid) => Some(route(Some((*ws_gid).into()), RouteDest::Home, None, None, None)),
        ["home", ws_gid, tgid, tail @ ..] if is_gid(ws_gid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(Some((*ws_gid).into()), RouteDest::Home, None, Some((*tgid).into()), c))
        }
        ["inbox"] => Some(route(None, RouteDest::Inbox, None, None, None)),
        ["inbox", igid] if is_gid(igid) => Some(route(None, RouteDest::Inbox, None, None, None)),
        ["inbox", igid, tgid, tail @ ..] if is_gid(igid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(None, RouteDest::Inbox, None, Some((*tgid).into()), c))
        }
        ["projects"] => Some(route(None, RouteDest::Projects, None, None, None)),
        ["portfolios"] => Some(route(None, RouteDest::Portfolios, None, None, None)),
        ["portfolio", pfgid] | ["portfolio", pfgid, "list"] if is_gid(pfgid) => {
            Some(route(None, RouteDest::Portfolio((*pfgid).into()), None, None, None))
        }
        ["profile", ugid] | ["profile", ugid, "list" | "overview" | "tasks"] if is_gid(ugid) => {
            Some(route(None, RouteDest::Profile((*ugid).into()), None, None, None))
        }
        ["profile", ugid, tgid, tail @ ..] if is_gid(ugid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(None, RouteDest::Profile((*ugid).into()), None, Some((*tgid).into()), c))
        }
        ["team", tgid] | ["team", tgid, "overview" | "projects" | "members"] if is_gid(tgid) => {
            Some(route(None, RouteDest::Team((*tgid).into()), None, None, None))
        }
        ["my_tasks" | "my-tasks"] => Some(route(None, RouteDest::MyTasks, None, None, None)),
        ["my_tasks" | "my-tasks", view] => {
            let m = parse_my_tasks_mode(view)?;
            Some(route(None, RouteDest::MyTasks, Some(m), None, None))
        }
        ["search"] => {
            let q = query_param(query, &["q", "text"])?;
            Some(route(None, RouteDest::Search(q), None, None, None))
        }
        ["search", sgid, tgid, tail @ ..] if is_gid(sgid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(None, RouteDest::TaskOnly, None, Some((*tgid).into()), c))
        }
        ["0", tgid, tail @ ..] if is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            Some(route(None, RouteDest::TaskOnly, None, Some((*tgid).into()), c))
        }
        [pgid] if is_gid(pgid) => Some(route(None, RouteDest::Project((*pgid).into()), None, None, None)),
        [pgid, view] if is_gid(pgid) && parse_project_mode(view).is_some() => {
            let m = parse_project_mode(view)?;
            Some(route(None, RouteDest::Project((*pgid).into()), Some(m), None, None))
        }
        [pgid, view, tgid, tail @ ..] if is_gid(pgid) && parse_project_mode(view).is_some() && is_gid(tgid) => {
            let m = parse_project_mode(view)?;
            let c = parse_task_tail(tail)?;
            Some(route(None, RouteDest::Project((*pgid).into()), Some(m), Some((*tgid).into()), c))
        }
        [pgid, tgid, tail @ ..] if is_gid(pgid) && is_gid(tgid) => {
            let c = parse_task_tail(tail)?;
            // 프로젝트 없이 작업 자신 GID가 반복된 구형 댓글 퍼머링크(`/0/<task>/<task>/<story>`) 처리
            let dest = if pgid == tgid { RouteDest::TaskOnly } else { RouteDest::Project((*pgid).into()) };
            Some(route(None, dest, None, Some((*tgid).into()), c))
        }
        _ => None,
    }
}

/// URL을 파싱해 앱 내부 이동 경로(`Target::InApp`) 또는 브라우저 폴백(`Target::External`)으로 분류한다.
pub fn parse(raw: &str) -> Target {
    let unwrapped = unwrap_asana_scheme(raw.trim());
    let trimmed = unwrapped.trim();
    let Some((path, query, frag)) = split_asana_url(trimmed) else {
        return Target::External(trimmed.to_string());
    };
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let parsed = match segments.as_slice() {
        [] => Some(route(None, RouteDest::Home, None, None, None)),
        ["0", rest @ ..] => parse_v0(rest, query),
        ["1", ws, rest @ ..] if is_gid(ws) => parse_v1(ws, rest, query),
        _ => None,
    };
    match parsed {
        Some(mut r) => {
            if r.task_gid.is_some() && r.comment_gid.is_none() {
                r.comment_gid = extract_fragment_comment(frag);
            }
            Target::InApp(r)
        }
        None => Target::External(trimmed.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_app(url: &str) -> Route {
        match parse(url) {
            Target::InApp(r) => r,
            Target::External(u) => panic!("expected InApp for {url}, got External({u})"),
        }
    }

    fn external(url: &str) {
        match parse(url) {
            Target::External(_) => {}
            Target::InApp(r) => panic!("expected External for {url}, got InApp({r:?})"),
        }
    }

    #[test]
    fn root_and_home_urls() {
        assert_eq!(in_app("https://app.asana.com"), route(None, RouteDest::Home, None, None, None));
        assert_eq!(in_app("https://app.asana.com/"), route(None, RouteDest::Home, None, None, None));
        assert_eq!(in_app("https://app.asana.com/0/home"), route(None, RouteDest::Home, None, None, None));
        assert_eq!(
            in_app("https://app.asana.com/0/home/1209821659890361"),
            route(Some("1209821659890361".into()), RouteDest::Home, None, None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/1209821659890361/home"),
            route(Some("1209821659890361".into()), RouteDest::Home, None, None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/1209821659890361/"),
            route(Some("1209821659890361".into()), RouteDest::Home, None, None, None)
        );
    }

    #[test]
    fn legacy_v0_tasks_and_comments() {
        assert_eq!(
            in_app("https://app.asana.com/0/0/123456789/f"),
            route(None, RouteDest::TaskOnly, None, Some("123456789".into()), None)
        );
        assert_eq!(
            in_app("https://app.asana.com/0/0/123456789/987654321"),
            route(None, RouteDest::TaskOnly, None, Some("123456789".into()), Some("987654321".into()))
        );
        assert_eq!(
            in_app("https://app.asana.com/0/111222/333444"),
            route(None, RouteDest::Project("111222".into()), None, Some("333444".into()), None)
        );
        assert_eq!(
            in_app("https://app.asana.com/0/111222/333444/555666"),
            route(None, RouteDest::Project("111222".into()), None, Some("333444".into()), Some("555666".into()))
        );
        // 작업 GID가 반복된 댓글 퍼머링크
        assert_eq!(
            in_app("https://app.asana.com/0/333444/333444/555666"),
            route(None, RouteDest::TaskOnly, None, Some("333444".into()), Some("555666".into()))
        );
        // 프래그먼트 댓글 ID
        assert_eq!(
            in_app("https://app.asana.com/0/111222/333444/f#555666"),
            route(None, RouteDest::Project("111222".into()), None, Some("333444".into()), Some("555666".into()))
        );
        assert_eq!(
            in_app("https://app.asana.com/0/111222/board/333444/f"),
            route(None, RouteDest::Project("111222".into()), Some(ListMode::Board), Some("333444".into()), None)
        );
    }

    #[test]
    fn v1_tasks_comments_and_projects() {
        assert_eq!(
            in_app("https://app.asana.com/1/100/task/200"),
            route(Some("100".into()), RouteDest::TaskOnly, None, Some("200".into()), None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/task/200/comment/300?focus=true"),
            route(Some("100".into()), RouteDest::TaskOnly, None, Some("200".into()), Some("300".into()))
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/project/200/task/300/comment/400"),
            route(Some("100".into()), RouteDest::Project("200".into()), None, Some("300".into()), Some("400".into()))
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/project/200/list/999"),
            route(Some("100".into()), RouteDest::Project("200".into()), Some(ListMode::List), None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/project/200/board/999/task/300/story/400"),
            route(Some("100".into()), RouteDest::Project("200".into()), Some(ListMode::Board), Some("300".into()), Some("400".into()))
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/project/200/overview"),
            route(Some("100".into()), RouteDest::Project("200".into()), Some(ListMode::Overview), None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/project/200/timeline"),
            route(Some("100".into()), RouteDest::Project("200".into()), Some(ListMode::Timeline), None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/project/200/calendar"),
            route(Some("100".into()), RouteDest::Project("200".into()), Some(ListMode::Calendar), None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/project/200/dashboard"),
            route(Some("100".into()), RouteDest::Project("200".into()), Some(ListMode::Dashboard), None, None)
        );
    }

    #[test]
    fn inbox_my_tasks_portfolios_teams_profiles_and_search() {
        assert_eq!(in_app("https://app.asana.com/0/inbox"), route(None, RouteDest::Inbox, None, None, None));
        assert_eq!(
            in_app("https://app.asana.com/0/inbox/111/222/333"),
            route(None, RouteDest::Inbox, None, Some("222".into()), Some("333".into()))
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/inbox/111/item/222/story/333"),
            route(Some("100".into()), RouteDest::Inbox, None, Some("222".into()), Some("333".into()))
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/my_tasks/board"),
            route(Some("100".into()), RouteDest::MyTasks, Some(ListMode::Board), None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/my_tasks/555/task/666"),
            route(Some("100".into()), RouteDest::MyTasks, None, Some("666".into()), None)
        );
        assert_eq!(
            in_app("https://app.asana.com/0/projects"),
            route(None, RouteDest::Projects, None, None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/portfolios"),
            route(Some("100".into()), RouteDest::Portfolios, None, None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/0/portfolio/777/list"),
            route(None, RouteDest::Portfolio("777".into()), None, None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/portfolio/777/list/888"),
            route(Some("100".into()), RouteDest::Portfolio("777".into()), None, None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/team/888/overview"),
            route(Some("100".into()), RouteDest::Team("888".into()), None, None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/0/profile/999"),
            route(None, RouteDest::Profile("999".into()), None, None, None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/user/999/task/200"),
            route(Some("100".into()), RouteDest::Profile("999".into()), None, Some("200".into()), None)
        );
        assert_eq!(
            in_app("https://app.asana.com/1/100/search?q=hello+%ED%95%9C%EA%B8%80"),
            route(Some("100".into()), RouteDest::Search("hello 한글".into()), None, None, None)
        );
    }

    #[test]
    fn web_only_and_external_urls_fall_back_to_browser() {
        external("https://google.com/search?q=asana");
        external("https://developers.asana.com/docs");
        external("https://app.asana.com/0/inbox/settings");
        external("https://app.asana.com/0/my-apps");
        external("https://app.asana.com/1/100/messages");
        external("https://app.asana.com/1/100/knowledge");
        external("https://app.asana.com/1/100/goals");
        external("https://app.asana.com/1/100/reporting");
        external("https://app.asana.com/1/100/settings");
        external("https://app.asana.com/1/100/project/200/messages");
        external("https://app.asana.com/1/100/project/200/rules");
        external("https://app.asana.com/1/100/project/200/forms");
        external("https://app.asana.com/1/100/project/200/files");
        external("https://app.asana.com/1/100/project/200/workflow");
        external("https://app.asana.com/1/100/portfolio/777/timeline");
        external("https://app.asana.com/1/100/team/888/knowledge");
        external("https://app.asana.com/1/100/team/888/messages");
        external("https://app.asana.com/1/100/comment/400");
        external("https://app.asana.com/0/111/messages");
        external("https://app.asana.com/0/111/files");
    }

    #[test]
    fn asana_scheme_unwrapping_and_bypass_marker() {
        assert_eq!(
            in_app("asana://open?url=https%3A%2F%2Fapp.asana.com%2F0%2Fhome"),
            route(None, RouteDest::Home, None, None, None)
        );
        assert_eq!(
            in_app("asana://app.asana.com/1/100/project/200/list"),
            route(Some("100".into()), RouteDest::Project("200".into()), Some(ListMode::List), None, None)
        );
        assert_eq!(
            parse("asana://open?url=https%3A%2F%2Fapp.asana.com%2F1%2F100%2Fmessages"),
            Target::External("https://app.asana.com/1/100/messages".to_string())
        );
        assert_eq!(
            append_web_bypass_marker("https://app.asana.com/1/100/messages"),
            "https://app.asana.com/1/100/messages#asana_web=1"
        );
        assert_eq!(
            append_web_bypass_marker("https://app.asana.com/1/100/messages#sec"),
            "https://app.asana.com/1/100/messages#sec&asana_web=1"
        );
        assert_eq!(
            append_web_bypass_marker("https://app.asana.com/1/100/messages#asana_web=1"),
            "https://app.asana.com/1/100/messages#asana_web=1"
        );
        assert_eq!(
            append_web_bypass_marker("https://google.com/search?q=asana"),
            "https://google.com/search?q=asana"
        );
    }
}

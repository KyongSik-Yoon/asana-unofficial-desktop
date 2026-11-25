//! asanad(Go 데몬)와의 Unix 소켓 HTTP/JSON IPC. 계약: docs/IPC.md

use iced::futures::Stream;
use iced::stream;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_BODY: usize = 32 << 20;

// ---------- 타입 ----------

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Ref {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct UserRef {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub photo: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ProjectRef {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
}

/// 커스텀 작업 유형의 상태(웹 목록에서 체크 원 대신 첫 글자 배지로 보인다)
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct CustomStatus {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String,
    /// 웹 배지 글자(데몬이 같은 유형의 다른 상태와 겹치지 않는 단어로 고른다)
    #[serde(default)]
    pub abbr: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct TaskRow {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub completed_at: Option<String>,
    #[serde(default)]
    pub due_on: Option<String>,
    #[serde(default)]
    pub due_at: Option<String>,
    #[serde(default)]
    pub start_on: Option<String>,
    #[serde(default)]
    pub resource_subtype: String,
    #[serde(default)]
    pub assignee: Option<UserRef>,
    #[serde(default)]
    pub section_gid: Option<String>,
    #[serde(default)]
    pub projects: Vec<ProjectRef>,
    #[serde(default)]
    pub num_subtasks: u32,
    #[serde(default)]
    pub num_likes: u32,
    #[serde(default)]
    pub liked: bool,
    #[serde(default)]
    pub parent: Option<Ref>,
    #[serde(default)]
    pub custom_status: Option<CustomStatus>,
    #[serde(default)]
    pub followers: Vec<UserRef>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub modified_at: String,
    #[serde(default)]
    pub created_by: Option<UserRef>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Story {
    pub gid: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub resource_subtype: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub html_text: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub created_by: Option<UserRef>,
    #[serde(default)]
    pub num_likes: u32,
    #[serde(default)]
    pub liked: bool,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub is_editable: bool,
    #[serde(default)]
    pub is_edited: bool,
    #[serde(default)]
    pub permalink_url: String,
    /// 이모지 반응 묶음. 👍 는 num_likes·liked 로 그린다(Asana 가 묶음을 늦게 채운다)
    #[serde(default)]
    pub reaction_summary: Vec<Reaction>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Reaction {
    #[serde(default)]
    pub emoji_base: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub reacted: bool,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Attachment {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub view_url: String,
    /// 짧게 유효한 서명 주소(이미지 미리보기용, 프록시로 받는다)
    #[serde(default)]
    pub download_url: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub size: u64,
}

impl Attachment {
    pub fn is_image(&self) -> bool {
        let ext = self.name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp")
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Membership {
    pub project: ProjectRef,
    #[serde(default)]
    pub section: Option<Ref>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct CustomField {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub display_value: Option<String>,
    #[serde(default)]
    pub enum_color: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct TaskDetail {
    #[serde(flatten)]
    pub row: TaskRow,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub html_notes: String,
    #[serde(default)]
    pub approval_status: String,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub custom_type: Option<Ref>,
    #[serde(default)]
    pub permalink_url: String,
    #[serde(default)]
    pub memberships: Vec<Membership>,
    #[serde(default)]
    pub tags: Vec<Ref>,
    #[serde(default)]
    pub custom_fields: Vec<CustomField>,
    #[serde(default)]
    pub dependencies: Vec<Ref>,
    #[serde(default)]
    pub subtasks: Vec<TaskRow>,
    #[serde(default)]
    pub stories: Vec<Story>,
}

impl TaskDetail {
    /// 설명에 서식(굵게·목록·링크·멘션 등)이 있는가. `notes`(평문)로 저장하면 Asana 가 html_notes 를
    /// 평문으로 덮어써 서식이 사라지므로, 서식이 있으면 이 앱에서는 설명을 읽기 전용으로 둔다.
    pub fn has_rich_notes(&self) -> bool {
        let body = self.html_notes.trim();
        let inner = body.strip_prefix("<body>").and_then(|b| b.strip_suffix("</body>")).unwrap_or(body);
        inner.contains('<')
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Me {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub photo: Option<String>,
    #[serde(default)]
    pub workspaces: Vec<Ref>,
    #[serde(default)]
    pub workspace: Ref,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Sidebar {
    #[serde(default)]
    pub favorites: Vec<ProjectRef>,
    #[serde(default)]
    pub projects: Vec<ProjectRef>,
    #[serde(default)]
    pub teams: Vec<Ref>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct TaskList {
    #[serde(default, alias = "list_gid")]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub permalink_url: String,
    #[serde(default)]
    pub sections: Vec<Ref>,
    #[serde(default)]
    pub tasks: Vec<TaskRow>,
    // 프로젝트만: 설정·공유·상태(웹 Edit project settings · Share · Set status)
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub due_on: Option<String>,
    #[serde(default)]
    pub owner: Option<UserRef>,
    #[serde(default)]
    pub team: Option<Ref>,
    #[serde(default)]
    pub privacy_setting: String,
    #[serde(default)]
    pub members: Vec<UserRef>,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ProjectStatus {
    #[serde(default)]
    pub status_type: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct WorkObject {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub resource_type: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Notification {
    pub gid: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub is_read: bool,
    #[serde(default)]
    pub created_by: Option<UserRef>,
    #[serde(default)]
    pub story_resource_subtype: String,
    #[serde(default)]
    pub story_text: String,
    #[serde(default)]
    pub project: Option<ProjectRef>,
    #[serde(default)]
    pub work_objects: Vec<WorkObject>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct InboxResponse {
    #[serde(default)]
    notifications: Vec<Notification>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TaskPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// 서식 있는 설명 전체(<body>…</body>)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_on: Option<String>,
    /// "me" | "" (해제) | 사용자 gid
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub liked: Option<bool>,
    /// 웹 "Convert to": default_task | milestone | approval
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource_subtype: Option<String>,
    /// 승인 작업: pending | approved | rejected | changes_requested
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NewTask {
    pub workspace: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section_gid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_gid: Option<String>,
    pub assignee_me: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert_after: Option<String>,
    /// "approval" | "milestone" (웹 "Add task ▾"), 없으면 일반 작업
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource_subtype: Option<String>,
    /// 처음 설명(후속 작업: 원래 작업 링크)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html_notes: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct TypeaheadUser {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub photo: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct TypeaheadTask {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub projects: Vec<ProjectRef>,
    #[serde(default)]
    pub assignee: Option<UserRef>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Typeahead {
    #[serde(default)]
    pub users: Vec<TypeaheadUser>,
    #[serde(default)]
    pub projects: Vec<ProjectRef>,
    #[serde(default)]
    pub tasks: Vec<TypeaheadTask>,
    #[serde(default)]
    pub tags: Vec<Ref>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub resource: String,
    pub gid: String,
}

// ---------- 소켓 ----------

static SOCKET: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn socket_path() -> PathBuf {
    if let Ok(g) = SOCKET.lock()
        && let Some(p) = g.as_ref()
    {
        return p.clone();
    }
    let p = resolve_socket_path();
    if let Ok(mut g) = SOCKET.lock() {
        *g = Some(p.clone());
    }
    p
}

fn resolve_socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("ASANA_DESKTOP_SOCKET").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir).join("asana-desktop.sock");
    }
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config"));
    base.join("asana-desktop").join("daemon.sock")
}

/// 데몬이 떠 있지 않으면 `asanad serve` 를 띄운다(같은 디렉터리의 바이너리 우선, 없으면 PATH).
/// ASANA_UI_NO_SPAWN=1(데모 등)이면 띄우지 않는다 — 데모 데몬이 죽었을 때 실제 계정 데몬이 대신 뜨지 않게.
pub fn spawn_daemon() -> bool {
    if std::env::var_os("ASANA_UI_NO_SPAWN").is_some() {
        return false;
    }
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("asanad")))
        .filter(|p| p.exists());
    let bin = sibling.unwrap_or_else(|| PathBuf::from("asanad"));
    std::process::Command::new(bin)
        .arg("serve")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}

async fn connect() -> Result<UnixStream, String> {
    let path = socket_path();
    match tokio::time::timeout(CONNECT_TIMEOUT, UnixStream::connect(&path)).await {
        Ok(Ok(s)) => Ok(s),
        Ok(Err(e)) => Err(format!("daemon socket {}: {e}", path.display())),
        Err(_) => Err(format!("daemon socket {} timed out", path.display())),
    }
}

struct Response {
    status: u16,
    chunked: bool,
    content_len: Option<usize>,
    reader: BufReader<UnixStream>,
}

async fn send(method: &str, path: &str, body: Option<&[u8]>) -> Result<Response, String> {
    let mut stream = connect().await?;
    let payload = body.unwrap_or(&[]);
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: asanad\r\nConnection: close\r\n");
    if body.is_some() {
        head.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await.map_err(|e| e.to_string())?;
    if !payload.is_empty() {
        stream.write_all(payload).await.map_err(|e| e.to_string())?;
    }
    stream.flush().await.map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await.map_err(|e| e.to_string())?;
    let status = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("bad status line: {line}"))?;
    let mut chunked = false;
    let mut content_len = None;
    loop {
        let mut h = String::new();
        let n = reader.read_line(&mut h).await.map_err(|e| e.to_string())?;
        if n == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim();
            if k == "transfer-encoding" && v.eq_ignore_ascii_case("chunked") {
                chunked = true;
            } else if k == "content-length" {
                content_len = v.parse().ok();
            }
        }
    }
    Ok(Response { status, chunked, content_len, reader })
}

async fn read_chunk(reader: &mut BufReader<UnixStream>) -> Result<Option<Vec<u8>>, String> {
    let mut size = String::new();
    if reader.read_line(&mut size).await.map_err(|e| e.to_string())? == 0 {
        return Ok(None);
    }
    let hex = size.trim().split(';').next().unwrap_or("0");
    let n = usize::from_str_radix(hex, 16).map_err(|e| format!("chunk size {hex}: {e}"))?;
    if n == 0 {
        return Ok(None);
    }
    if n > MAX_BODY {
        return Err("chunk too large".into());
    }
    let mut buf = vec![0u8; n];
    reader.read_exact(&mut buf).await.map_err(|e| e.to_string())?;
    let mut crlf = [0u8; 2];
    reader.read_exact(&mut crlf).await.map_err(|e| e.to_string())?;
    Ok(Some(buf))
}

async fn read_body(resp: &mut Response) -> Result<Vec<u8>, String> {
    if resp.chunked {
        let mut out = Vec::new();
        while let Some(c) = read_chunk(&mut resp.reader).await? {
            if out.len() + c.len() > MAX_BODY {
                return Err("response too large".into());
            }
            out.extend_from_slice(&c);
        }
        Ok(out)
    } else if let Some(n) = resp.content_len {
        if n > MAX_BODY {
            return Err("response too large".into());
        }
        let mut buf = vec![0u8; n];
        resp.reader.read_exact(&mut buf).await.map_err(|e| e.to_string())?;
        Ok(buf)
    } else {
        let mut out = Vec::new();
        (&mut resp.reader)
            .take(MAX_BODY as u64)
            .read_to_end(&mut out)
            .await
            .map_err(|e| e.to_string())?;
        Ok(out)
    }
}

async fn request(method: &str, path: &str, body: Option<&[u8]>) -> Result<Vec<u8>, String> {
    tokio::time::timeout(REQUEST_TIMEOUT, async {
        let mut resp = send(method, path, body).await?;
        let bytes = read_body(&mut resp).await?;
        if resp.status >= 400 {
            let msg = serde_json::from_slice::<serde_json::Value>(&bytes)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
                .unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
            return Err(format!("{} ({})", msg, resp.status));
        }
        Ok(bytes)
    })
    .await
    .map_err(|_| format!("timeout: {method} {path}"))?
}

async fn json<T: for<'de> Deserialize<'de>>(method: &str, path: &str, body: Option<&[u8]>) -> Result<T, String> {
    let bytes = request(method, path, body).await?;
    serde_json::from_slice(&bytes).map_err(|e| format!("decode {path}: {e}"))
}

fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ---------- API ----------

/// 데몬에 연결하고, 안 되면 한 번 띄운 뒤 최대 5초 기다린다.
pub async fn ensure_daemon() -> Result<Me, String> {
    if let Ok(me) = json::<Me>("GET", "/v1/me", None).await {
        return Ok(me);
    }
    if connect().await.is_err() {
        if let Ok(mut g) = SOCKET.lock() {
            *g = None;
        }
        spawn_daemon();
        for _ in 0..25 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if connect().await.is_ok() {
                break;
            }
        }
    }
    json("GET", "/v1/me", None).await
}

pub async fn sidebar(ws: String) -> Result<Sidebar, String> {
    json("GET", &format!("/v1/sidebar?workspace={}", enc(&ws)), None).await
}

pub async fn my_tasks(ws: String) -> Result<TaskList, String> {
    json("GET", &format!("/v1/my-tasks?workspace={}", enc(&ws)), None).await
}

pub async fn project(gid: String) -> Result<TaskList, String> {
    json("GET", &format!("/v1/projects/{}", enc(&gid)), None).await
}

pub async fn task(gid: String) -> Result<TaskDetail, String> {
    json("GET", &format!("/v1/tasks/{}", enc(&gid)), None).await
}

pub async fn patch_task(gid: String, patch: TaskPatch) -> Result<TaskDetail, String> {
    let body = serde_json::to_vec(&patch).map_err(|e| e.to_string())?;
    json("PATCH", &format!("/v1/tasks/{}", enc(&gid)), Some(&body)).await
}

pub async fn create_task(new: NewTask) -> Result<TaskRow, String> {
    let body = serde_json::to_vec(&new).map_err(|e| e.to_string())?;
    json("POST", "/v1/tasks", Some(&body)).await
}

pub async fn create_section(project_gid: String, name: String, insert_before: Option<String>, insert_after: Option<String>) -> Result<Ref, String> {
    let mut body = serde_json::json!({ "project_gid": project_gid, "name": name });
    if let Some(b) = insert_before {
        body["insert_before"] = b.into();
    }
    if let Some(a) = insert_after {
        body["insert_after"] = a.into();
    }
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    json("POST", "/v1/sections", Some(&bytes)).await
}

/// 작업에 프로젝트·태그·의존 관계·협업자를 붙인다(rel = projects|tags|dependencies|followers)
pub async fn task_rel_add(gid: String, rel: &'static str, other: String) -> Result<TaskDetail, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "gid": other })).map_err(|e| e.to_string())?;
    json("POST", &format!("/v1/tasks/{}/rel/{rel}", enc(&gid)), Some(&bytes)).await
}

pub async fn task_rel_remove(gid: String, rel: &'static str, other: String) -> Result<TaskDetail, String> {
    json("DELETE", &format!("/v1/tasks/{}/rel/{rel}/{}", enc(&gid), enc(&other)), None).await
}

/// 로컬 파일을 작업에 첨부(데몬이 파일을 읽어 올린다)
pub async fn upload(gid: String, path: String) -> Result<Attachment, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "path": path })).map_err(|e| e.to_string())?;
    json("POST", &format!("/v1/tasks/{}/attachments", enc(&gid)), Some(&bytes)).await
}

/// 댓글 바꾸기: body 는 {text|html_text, is_pinned, liked} 중 일부
pub async fn patch_story(gid: String, task: String, body: serde_json::Value) -> Result<Story, String> {
    let body = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    json("PATCH", &format!("/v1/stories/{}?task={}", enc(&gid), enc(&task)), Some(&body)).await
}

pub async fn delete_story(gid: String, task: String) -> Result<(), String> {
    request("DELETE", &format!("/v1/stories/{}?task={}", enc(&gid), enc(&task)), None).await.map(|_| ())
}

pub async fn delete_attachment(gid: String, task: String) -> Result<(), String> {
    request("DELETE", &format!("/v1/attachments/{}?task={}", enc(&gid), enc(&task)), None).await.map(|_| ())
}

/// xdg 데스크톱 포털 저장 대화상자 → 고른 경로에 쓴다(취소면 Ok(None))
pub async fn save_file(default_name: String, content: Vec<u8>) -> Result<Option<String>, String> {
    let Some(f) = rfd::AsyncFileDialog::new().set_file_name(&default_name).save_file().await else { return Ok(None) };
    let path = f.path().to_path_buf();
    std::fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// xdg 데스크톱 포털 파일 선택기(여러 개)
pub async fn pick_files() -> Vec<String> {
    rfd::AsyncFileDialog::new().pick_files().await.unwrap_or_default().into_iter().map(|f| f.path().to_string_lossy().into_owned()).collect()
}

/// 알림 읽음(unread 면 안 읽음) 처리, 1..50개
pub async fn inbox_read(workspace: String, gids: Vec<String>, unread: bool) -> Result<(), String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "workspace": workspace, "gids": gids, "unread": unread })).map_err(|e| e.to_string())?;
    request("POST", "/v1/inbox/read", Some(&bytes)).await.map(|_| ())
}

/// 프로젝트 색·보관(웹 프로젝트 ▾)
pub async fn patch_project(gid: String, body: serde_json::Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    request("PATCH", &format!("/v1/projects/{}", enc(&gid)), Some(&bytes)).await.map(|_| ())
}

pub async fn project_status(gid: String, status_type: String, title: String, text: String) -> Result<(), String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "status_type": status_type, "title": title, "text": text })).map_err(|e| e.to_string())?;
    request("POST", &format!("/v1/projects/{}/status", enc(&gid)), Some(&bytes)).await.map(|_| ())
}

/// op = "duplicate" | "template" → 새 프로젝트·템플릿 Ref(Job 이 끝날 때까지 기다린다)
pub async fn project_job(gid: String, op: &'static str, name: String) -> Result<Ref, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "name": name })).map_err(|e| e.to_string())?;
    json("POST", &format!("/v1/projects/{}/{op}", enc(&gid)), Some(&bytes)).await
}

pub async fn project_member(gid: String, user: String, add: bool) -> Result<(), String> {
    if add {
        let bytes = serde_json::to_vec(&serde_json::json!({ "gid": user })).map_err(|e| e.to_string())?;
        request("POST", &format!("/v1/projects/{}/members", enc(&gid)), Some(&bytes)).await.map(|_| ())
    } else {
        request("DELETE", &format!("/v1/projects/{}/members/{}", enc(&gid), enc(&user)), None).await.map(|_| ())
    }
}

/// path = "/v1/portfolios" | "/v1/goals"
pub async fn create_named(path: &'static str, workspace: String, name: String) -> Result<Ref, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "workspace": workspace, "name": name })).map_err(|e| e.to_string())?;
    json("POST", path, Some(&bytes)).await
}

#[derive(Debug, Clone, Default, Deserialize)]
struct PortfoliosResponse {
    #[serde(default)]
    portfolios: Vec<Ref>,
}

pub async fn portfolios(ws: String) -> Result<Vec<Ref>, String> {
    let r: PortfoliosResponse = json("GET", &format!("/v1/portfolios?workspace={}", enc(&ws)), None).await?;
    Ok(r.portfolios)
}

pub async fn portfolio_add(portfolio: String, project: String) -> Result<(), String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "gid": project })).map_err(|e| e.to_string())?;
    request("POST", &format!("/v1/portfolios/{}/items", enc(&portfolio)), Some(&bytes)).await.map(|_| ())
}

pub async fn delete_project(gid: String) -> Result<(), String> {
    request("DELETE", &format!("/v1/projects/{}", enc(&gid)), None).await.map(|_| ())
}

#[derive(Debug, Clone, Default, Deserialize)]
struct TasksResponse {
    #[serde(default)]
    tasks: Vec<TaskRow>,
}

/// 홈 "Tasks I've assigned"(검색 API, 유료 요금제)
pub async fn assigned_by_me(ws: String) -> Result<Vec<TaskRow>, String> {
    let r: TasksResponse = json("GET", &format!("/v1/assigned-by-me?workspace={}", enc(&ws)), None).await?;
    Ok(r.tasks)
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq)]
pub struct Counts {
    #[serde(default)]
    pub comments: u32,
    #[serde(default)]
    pub attachments: u32,
    #[serde(default)]
    pub open_subtasks: u32,
}

/// 목록 행의 댓글·첨부·미완료 하위 작업 수(데몬이 batch API·10분 캐시로 모은다)
pub async fn counts(gids: Vec<String>) -> Result<std::collections::HashMap<String, Counts>, String> {
    json("GET", &format!("/v1/counts?gids={}", enc(&gids.join(","))), None).await
}

pub async fn create_subtask(parent: String, name: String) -> Result<TaskRow, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "name": name })).map_err(|e| e.to_string())?;
    json("POST", &format!("/v1/tasks/{}/subtasks", enc(&parent)), Some(&bytes)).await
}

pub async fn rename_section(gid: String, name: String) -> Result<(), String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "name": name })).map_err(|e| e.to_string())?;
    request("PATCH", &format!("/v1/sections/{}", enc(&gid)), Some(&bytes)).await.map(|_| ())
}

pub async fn delete_section(gid: String) -> Result<(), String> {
    request("DELETE", &format!("/v1/sections/{}", enc(&gid)), None).await.map(|_| ())
}

pub async fn move_task(gid: String, section_gid: String, insert_before: Option<String>, insert_after: Option<String>) -> Result<(), String> {
    let mut body = serde_json::json!({ "section_gid": section_gid });
    if let Some(b) = insert_before {
        body["insert_before"] = b.into();
    }
    if let Some(a) = insert_after {
        body["insert_after"] = a.into();
    }
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    request("POST", &format!("/v1/tasks/{}/move", enc(&gid)), Some(&bytes)).await.map(|_| ())
}

pub async fn duplicate_task(gid: String, name: String, include: Vec<&'static str>) -> Result<TaskRow, String> {
    let body = serde_json::to_vec(&serde_json::json!({ "name": name, "include": include })).map_err(|e| e.to_string())?;
    json("POST", &format!("/v1/tasks/{}/duplicate", enc(&gid)), Some(&body)).await
}

pub async fn delete_task(gid: String) -> Result<(), String> {
    request("DELETE", &format!("/v1/tasks/{}", enc(&gid)), None).await.map(|_| ())
}

pub async fn add_comment(gid: String, text: String, html_text: Option<String>) -> Result<Story, String> {
    let body = match html_text {
        Some(h) => serde_json::to_vec(&serde_json::json!({ "html_text": h })),
        None => serde_json::to_vec(&serde_json::json!({ "text": text })),
    }
    .map_err(|e| e.to_string())?;
    json("POST", &format!("/v1/tasks/{}/comments", enc(&gid)), Some(&body)).await
}

pub async fn inbox(ws: String) -> Result<Vec<Notification>, String> {
    json::<InboxResponse>("GET", &format!("/v1/inbox?workspace={}", enc(&ws)), None)
        .await
        .map(|r| r.notifications)
}

pub async fn typeahead(ws: String, kind: &'static str, query: String) -> Result<Typeahead, String> {
    json("GET", &format!("/v1/typeahead?workspace={}&type={}&query={}&count=6", enc(&ws), kind, enc(&query)), None).await
}

pub async fn image(url: String) -> Result<Vec<u8>, String> {
    request("GET", &format!("/v1/image?url={}", enc(&url)), None).await
}

#[allow(clippy::ptr_arg)] // Subscription::run_with 이 fn(&D) 를 요구한다(D = String)
/// /v1/events SSE 구독. watch 는 "project:GID,task:GID" 형식. 끊기면 3초 후 재연결.
pub fn events(watch: &String) -> impl Stream<Item = Changed> + use<> {
    let watch = watch.clone();
    stream::channel(16, move |mut tx: iced::futures::channel::mpsc::Sender<Changed>| async move {
        loop {
            let path = if watch.is_empty() {
                "/v1/events".to_string()
            } else {
                format!("/v1/events?watch={}", enc(&watch))
            };
            if let Ok(mut resp) = send("GET", &path, None).await
                && resp.status < 400
            {
                let mut pending = String::new();
                let mut event = String::new();
                loop {
                    let piece = if resp.chunked {
                        match read_chunk(&mut resp.reader).await {
                            Ok(Some(c)) => c,
                            _ => break,
                        }
                    } else {
                        let mut l = Vec::new();
                        match resp.reader.read_until(b'\n', &mut l).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => l,
                        }
                    };
                    pending.push_str(&String::from_utf8_lossy(&piece));
                    while let Some(i) = pending.find('\n') {
                        let line: String = pending.drain(..=i).collect();
                        let line = line.trim_end_matches(['\r', '\n']);
                        if let Some(e) = line.strip_prefix("event:") {
                            event = e.trim().to_string();
                        } else if let Some(d) = line.strip_prefix("data:")
                            && event == "changed"
                            && let Ok(v) = serde_json::from_str::<serde_json::Value>(d.trim())
                        {
                            let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                            if tx.try_send(Changed { resource: get("resource"), gid: get("gid") }).is_err() {
                                return;
                            }
                        } else if line.is_empty() {
                            event.clear();
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_detail_flattens_row() {
        let j = r#"{"gid":"1","name":"a","completed":false,"due_on":"2026-11-24","projects":[{"gid":"p","name":"P","color":"red"}],
                    "notes":"n","subtasks":[{"gid":"2","name":"s"}],"stories":[{"gid":"9","type":"comment","text":"hi","created_by":{"gid":"u","name":"U","photo":null}}]}"#;
        let t: TaskDetail = serde_json::from_str(j).unwrap();
        assert_eq!(t.row.name, "a");
        assert_eq!(t.row.projects[0].color.as_deref(), Some("red"));
        assert_eq!(t.subtasks.len(), 1);
        assert_eq!(t.stories[0].kind, "comment");
    }

    #[test]
    fn rich_notes_detection() {
        let mut d = TaskDetail { html_notes: "<body>plain &amp; simple\nline</body>".into(), ..Default::default() };
        assert!(!d.has_rich_notes());
        d.html_notes = "<body>has <strong>bold</strong></body>".into();
        assert!(d.has_rich_notes());
        d.html_notes = "<body><ul><li>x</li></ul></body>".into();
        assert!(d.has_rich_notes());
        d.html_notes = String::new();
        assert!(!d.has_rich_notes());
    }

    #[test]
    fn my_tasks_accepts_list_gid() {
        let t: TaskList = serde_json::from_str(r#"{"list_gid":"L","sections":[{"gid":"s","name":"S"}],"tasks":[]}"#).unwrap();
        assert_eq!(t.gid, "L");
    }

    #[test]
    fn query_encoding() {
        assert_eq!(enc("project:1,task:2"), "project%3A1%2Ctask%3A2");
    }
}

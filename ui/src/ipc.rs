//! asanad(Go 데몬)와의 Unix 소켓 HTTP/JSON IPC. 계약: docs/IPC.md

use iced::futures::Stream;
use iced::stream;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const LONG_REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_BODY: usize = 32 << 20;
const MAX_ATTACHMENT_CACHE_FILES: usize = 50;

/// 구조화된 IPC 오류(HTTP 상태 코드 + 메시지).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpcError {
    pub status: Option<u16>,
    pub message: String,
}

impl IpcError {
    pub fn from_response(status: u16, bytes: &[u8]) -> Self {
        let message = serde_json::from_slice::<serde_json::Value>(bytes)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
            .unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned());
        Self { status: Some(status), message }
    }
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.status {
            Some(code) => write!(f, "{} ({code})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl From<IpcError> for String {
    fn from(e: IpcError) -> Self {
        e.to_string()
    }
}

/// 오류 문자열에서 HTTP 상태 코드(`(402)` 또는 선두 `402 `)를 구조적으로 추출한다.
pub fn error_status(err: &str) -> Option<u16> {
    if let Some(rest) = err.rsplit('(').next()
        && let Some(num) = rest.strip_suffix(')')
        && let Ok(code) = num.parse::<u16>()
        && (100..=599).contains(&code)
    {
        return Some(code);
    }
    let first = err.split_whitespace().next()?;
    first.parse::<u16>().ok().filter(|c| (100..=599).contains(c))
}

/// 인증 토큰 누락·만료(401) 오류인지 판별한다(인앱 토큰 온보딩 화면 전환용).
pub fn is_no_token_error(err: &str) -> bool {
    if error_status(err) == Some(401) {
        return true;
    }
    let lower = err.to_ascii_lowercase();
    lower.contains("no asana token") || lower.contains("token not found")
}

/// 페이지네이션 커서(offset) 만료(400) 오류인지 판별한다.
pub fn is_pagination_token_expired_error(err: &str) -> bool {
    if error_status(err) != Some(400) {
        return false;
    }
    let lower = err.to_ascii_lowercase();
    lower.contains("pagination token") && lower.contains("expired")
}

/// 실행 위험이 있는 첨부 파일 확장자인지 판별한다(로컬 xdg-open 대신 브라우저 폴백용).
pub fn is_executable_attachment(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(
        ext.as_str(),
        "desktop" | "sh" | "bash" | "zsh" | "fish" | "csh" | "ksh" | "py" | "pl" | "rb" | "exe" | "msi" | "bat" | "cmd" | "com" | "appimage" | "run" | "bin" | "command" | "jar"
    )
}

// ---------- 타입 ----------

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Ref {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct TagRef {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct TaskLinkRef {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub completed: bool,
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
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String,
    /// 웹 배지 글자(데몬이 같은 유형의 다른 상태와 겹치지 않는 단어로 고른다)
    #[serde(default)]
    pub abbr: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct CustomStatusOption {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub abbr: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct EnumOption {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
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
    pub my_section_gid: Option<String>,
    #[serde(default)]
    pub projects: Vec<ProjectRef>,
    #[serde(default)]
    pub parent_projects: Vec<ProjectRef>,
    #[serde(default)]
    pub visibility: String,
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
    pub tags: Vec<TagRef>,
    #[serde(default)]
    pub custom_fields: Vec<CustomField>,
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
    /// 대댓글 스레드 식별자: 최상위 댓글은 anchor_gid=작업 gid, 대댓글은 anchor_gid=부모 댓글의 comment_gid
    #[serde(default)]
    pub comment_gid: Option<String>,
    #[serde(default)]
    pub anchor_gid: Option<String>,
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
    #[serde(default)]
    pub description: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub display_value: Option<String>,
    #[serde(default)]
    pub enum_color: Option<String>,
    #[serde(default)]
    pub enum_value_gid: Option<String>,
    #[serde(default)]
    pub multi_enum_values: Vec<EnumOption>,
    #[serde(default)]
    pub enum_options: Vec<EnumOption>,
    #[serde(default)]
    pub number_value: Option<f64>,
    #[serde(default)]
    pub text_value: Option<String>,
    #[serde(default)]
    pub date_value: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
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
    pub inline_images: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub custom_type: Option<Ref>,
    #[serde(default)]
    pub custom_status_options: Vec<CustomStatusOption>,
    #[serde(default)]
    pub permalink_url: String,
    #[serde(default)]
    pub memberships: Vec<Membership>,
    #[serde(default)]
    pub tags: Vec<TagRef>,
    #[serde(default)]
    pub custom_fields: Vec<CustomField>,
    #[serde(default)]
    pub dependencies: Vec<TaskLinkRef>,
    #[serde(default)]
    pub dependents: Vec<TaskLinkRef>,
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
    #[serde(default)]
    pub portfolios: Vec<ProjectRef>,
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
    pub start_on: Option<String>,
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
    #[serde(default)]
    pub custom_field_settings: Vec<CustomField>,
    #[serde(default)]
    pub default_custom_type: Option<Ref>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ProjectStatus {
    #[serde(default)]
    pub status_type: String,
    #[serde(default)]
    pub title: String,
}

/// 워크스페이스 전체 프로젝트 목록(GET /v1/projects)의 한 항목
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ProjectSummary {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub owner: Option<UserRef>,
    #[serde(default)]
    pub team: Option<Ref>,
    #[serde(default)]
    pub privacy_setting: String,
    #[serde(default)]
    pub modified_at: String,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
}

/// 포트폴리오 목록(GET /v1/portfolios)의 한 항목
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct PortfolioRef {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
}

/// 포트폴리오 안에 포함된 프로젝트 또는 하위 포트폴리오 항목
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct PortfolioItem {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub resource_type: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub owner: Option<UserRef>,
    #[serde(default)]
    pub due_on: Option<String>,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
}

/// 개별 포트폴리오 상세(GET /v1/portfolios/{gid}) 응답
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct PortfolioDetail {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub permalink_url: String,
    #[serde(default)]
    pub owner: Option<UserRef>,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
    #[serde(default)]
    pub items: Vec<PortfolioItem>,
}

/// 개별 팀 상세(GET /v1/teams/{gid}) 응답
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct TeamDetail {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub html_description: String,
    #[serde(default)]
    pub visibility: String,
    #[serde(default)]
    pub permalink_url: String,
    #[serde(default)]
    pub members: Vec<UserRef>,
    #[serde(default)]
    pub projects: Vec<ProjectSummary>,
}

/// 개별 사용자 프로필(GET /v1/users/{gid}) 응답
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct UserProfile {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub photo: Option<String>,
    #[serde(default)]
    pub teams: Vec<Ref>,
    #[serde(default)]
    pub tasks: Vec<TaskRow>,
}

/// 프로젝트 Customize 다이얼로그용 응답(GET /v1/projects/{gid}/customize)
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ProjectCustomize {
    #[serde(default)]
    pub task_templates: Vec<Ref>,
    #[serde(default)]
    pub workspace_fields: Vec<CustomField>,
}

/// 새 프로젝트 생성 요청(POST /v1/projects)
#[derive(Debug, Clone, Default, Serialize)]
pub struct NewProject {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub workspace: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_gid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_view: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privacy_setting: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ProjectBrief {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub html_text: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct StatusUpdate {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub status_type: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub html_text: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub created_by: Option<UserRef>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ProjectOverview {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub due_on: Option<String>,
    #[serde(default)]
    pub start_on: Option<String>,
    #[serde(default)]
    pub owner: Option<UserRef>,
    #[serde(default)]
    pub team: Option<Ref>,
    #[serde(default)]
    pub privacy_setting: String,
    #[serde(default)]
    pub members: Vec<UserRef>,
    #[serde(default)]
    pub brief: Option<ProjectBrief>,
    #[serde(default)]
    pub status_updates: Vec<StatusUpdate>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct WorkObject {
    pub gid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub resource_type: String,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub resource_subtype: String,
    #[serde(default)]
    pub custom_status: Option<CustomStatus>,
    #[serde(default)]
    pub num_likes: u32,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ThreadComment {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub created_by: Option<UserRef>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub html_text: String,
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
    pub story_gid: Option<String>,
    #[serde(default)]
    pub story_comment_gid: Option<String>,
    #[serde(default)]
    pub story_anchor_gid: Option<String>,
    #[serde(default)]
    pub story_is_edited: bool,
    #[serde(default)]
    pub story_target_gid: Option<String>,
    #[serde(default)]
    pub story_target_anchor_gid: Option<String>,
    #[serde(default)]
    pub story_target_comment_gid: Option<String>,
    #[serde(default)]
    pub story_target_text: String,
    #[serde(default)]
    pub story_target_html_text: String,
    #[serde(default)]
    pub thread_parent: Option<ThreadComment>,
    #[serde(default)]
    pub story_text: String,
    #[serde(default)]
    pub story_html_text: String,
    #[serde(default)]
    pub story_num_likes: u32,
    #[serde(default)]
    pub story_liked: bool,
    #[serde(default)]
    pub story_reactions: Vec<Reaction>,
    #[serde(default)]
    pub project: Option<ProjectRef>,
    #[serde(default)]
    pub parent_task: Option<WorkObject>,
    #[serde(default)]
    pub work_objects: Vec<WorkObject>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct InboxPage {
    #[serde(default)]
    pub notifications: Vec<Notification>,
    #[serde(default)]
    pub next_offset: Option<String>,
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
    /// RFC3339 마감 시각 ("" = 지움)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_at: Option<String>,
    /// YYYY-MM-DD 시작일 ("" = 지움)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_on: Option<String>,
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
    /// 커스텀 상태 옵션 gid ("" = 지움)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_type_status_option: Option<String>,
    /// 사용자 정의 필드 값 갱신: {field_gid: value}
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_fields: Option<serde_json::Map<String, serde_json::Value>>,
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
    #[serde(default)]
    pub custom_status: Option<CustomStatus>,
    #[serde(default)]
    pub custom_id: String,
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
    pub tags: Vec<TagRef>,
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
    // 데몬은 오류(업스트림 5xx·폴링 실패·패닉)를 stderr 에 쓴다. 버리면 "왜 안 되지"를 추적할 길이 없다.
    let log = daemon_log_path(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
        .and_then(|p| open_daemon_log(&p).ok())
        .map(std::process::Stdio::from)
        .unwrap_or_else(std::process::Stdio::null);
    std::process::Command::new(bin)
        .arg("serve")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(log)
        .spawn()
        .is_ok()
}

/// UI 가 직접 띄운 데몬의 로그 파일: `$XDG_STATE_HOME/asana-desktop/asanad.log`(기본 `~/.local/state`).
/// systemd 서비스로 도는 데몬은 저널(`journalctl --user -u asanad`)에 남으므로 이 파일을 쓰지 않는다.
pub fn daemon_log_path(state_home: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let base = state_home
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".local").join("state")))?;
    Some(base.join("asana-desktop").join("asanad.log"))
}

const DAEMON_LOG_MAX: u64 = 1 << 20;

/// 로그가 1MiB 를 넘으면 `.old` 로 복사하고 원본을 비운다. 이름을 바꾸지 않고 비우는 이유: 데몬은 UI 보다 오래 살고
/// 이 파일을 이어 쓰기(O_APPEND)로 쥐고 있어서, 비우면 그 자리에서 계속 쓰지만 이름을 바꾸면 옛 파일에 끝없이 쓴다.
/// UI 가 켜질 때마다 부른다(데몬이 이미 떠 있어도) — 데몬은 UI 가 붙어 있을 때만 폴링하므로 이걸로 크기가 묶인다.
pub fn rotate_daemon_log(path: &std::path::Path) {
    if !std::fs::metadata(path).is_ok_and(|m| m.len() > DAEMON_LOG_MAX) {
        return;
    }
    if std::fs::copy(path, path.with_extension("log.old")).is_ok()
        && let Ok(f) = std::fs::OpenOptions::new().write(true).open(path)
    {
        let _ = f.set_len(0);
    }
}

/// 로그 파일을 이어 쓰기로 연다. 사용자 전용(디렉터리 0700, 파일 0600)이고, 1MiB 를 넘으면 `.old` 로 넘기고 새로 쓴다.
pub fn open_daemon_log(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    if let Some(dir) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    rotate_daemon_log(path);
    let f = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(path)?;
    // 예전에 다른 권한으로 만들어진 파일도 사용자 전용으로 맞춘다
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    Ok(f)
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
    attachment_name: Option<String>,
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
    let mut attachment_name = None;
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
            } else if k == "x-attachment-name" && !v.is_empty() {
                attachment_name = Some(decode_attachment_header(v));
            }
        }
    }
    Ok(Response { status, chunked, content_len, attachment_name, reader })
}

async fn read_chunk(reader: &mut BufReader<UnixStream>, max_chunk: usize) -> Result<Option<Vec<u8>>, String> {
    let mut size = String::new();
    if reader.read_line(&mut size).await.map_err(|e| e.to_string())? == 0 {
        return Ok(None);
    }
    let hex = size.trim().split(';').next().unwrap_or("0");
    let n = usize::from_str_radix(hex, 16).map_err(|e| format!("chunk size {hex}: {e}"))?;
    if n == 0 {
        return Ok(None);
    }
    if n > max_chunk {
        return Err("chunk too large".into());
    }
    let mut buf = vec![0u8; n];
    reader.read_exact(&mut buf).await.map_err(|e| e.to_string())?;
    let mut crlf = [0u8; 2];
    reader.read_exact(&mut crlf).await.map_err(|e| e.to_string())?;
    Ok(Some(buf))
}

async fn read_body_limit(resp: &mut Response, max_body: usize) -> Result<Vec<u8>, String> {
    if resp.chunked {
        let mut out = Vec::new();
        while let Some(c) = read_chunk(&mut resp.reader, max_body).await? {
            if out.len() + c.len() > max_body {
                return Err("response too large".into());
            }
            out.extend_from_slice(&c);
        }
        Ok(out)
    } else if let Some(n) = resp.content_len {
        if n > max_body {
            return Err("response too large".into());
        }
        let mut buf = vec![0u8; n];
        resp.reader.read_exact(&mut buf).await.map_err(|e| e.to_string())?;
        Ok(buf)
    } else {
        let mut out = Vec::new();
        (&mut resp.reader)
            .take(max_body as u64)
            .read_to_end(&mut out)
            .await
            .map_err(|e| e.to_string())?;
        Ok(out)
    }
}

async fn read_body(resp: &mut Response) -> Result<Vec<u8>, String> {
    read_body_limit(resp, MAX_BODY).await
}

/// Asana 호스팅 첨부 파일 바이트와 원본 파일명을 데몬에서 내려받는다(최대 100MB).
pub async fn attachment_file(gid: String) -> Result<(String, Vec<u8>), String> {
    const MAX_ATT: usize = 100 << 20;
    let path = format!("/v1/attachments/{}/file", enc(&gid));
    tokio::time::timeout(LONG_REQUEST_TIMEOUT, async {
        let mut resp = send("GET", &path, None).await?;
        let bytes = read_body_limit(&mut resp, MAX_ATT).await?;
        if resp.status >= 400 {
            return Err(IpcError::from_response(resp.status, &bytes).to_string());
        }
        Ok((resp.attachment_name.unwrap_or_default(), bytes))
    })
    .await
    .map_err(|_| format!("timeout: GET {path}"))?
}

/// `X-Attachment-Name` 헤더가 퍼센트 인코딩된 경우 UTF-8 로 안전 디코딩한다(평문도 그대로 호환).
pub fn decode_attachment_header(raw: &str) -> String {
    if !raw.contains('%') {
        return raw.to_string();
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_string())
}

/// 첨부 파일명에서 경로 구분자와 상위 경로 토큰을 제거한다.
pub fn sanitize_attachment_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c == '/' || c == '\\' || c == '\0' { '_' } else { c })
        .collect();
    let cleaned = cleaned.replace("..", "_");
    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() { "file".into() } else { cleaned.into() }
}

async fn prune_attachment_cache(dir: &std::path::Path) {
    let Ok(mut rd) = tokio::fs::read_dir(dir).await else { return };
    let mut entries = Vec::new();
    while let Ok(Some(ent)) = rd.next_entry().await {
        if let Ok(meta) = ent.metadata().await
            && meta.is_file()
        {
            let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            entries.push((mtime, ent.path()));
        }
    }
    if entries.len() <= MAX_ATTACHMENT_CACHE_FILES {
        return;
    }
    entries.sort_by_key(|(t, _)| *t);
    let drop_n = entries.len() - MAX_ATTACHMENT_CACHE_FILES;
    for (_, p) in entries.into_iter().take(drop_n) {
        let _ = tokio::fs::remove_file(p).await;
    }
}

/// 내려받은 첨부 파일을 `$XDG_CACHE_HOME/asana-desktop/attachments/{gid}-{name}` 에 사용자 전용 권한(0700/0600)으로 비동기 저장한다.
pub async fn save_attachment_cache(gid: &str, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("asana-desktop").join("attachments");
    tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tokio::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).await;
    }
    let clean_gid: String = gid.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    let clean_name = sanitize_attachment_name(name);
    let path = dir.join(format!("{clean_gid}-{clean_name}"));
    tokio::fs::write(&path, bytes).await.map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).await;
    }
    prune_attachment_cache(&dir).await;
    Ok(path)
}

async fn request_with_timeout(method: &str, path: &str, body: Option<&[u8]>, timeout: Duration) -> Result<Vec<u8>, String> {
    tokio::time::timeout(timeout, async {
        let mut resp = send(method, path, body).await?;
        let bytes = read_body(&mut resp).await?;
        if resp.status >= 400 {
            return Err(IpcError::from_response(resp.status, &bytes).to_string());
        }
        Ok(bytes)
    })
    .await
    .map_err(|_| format!("timeout: {method} {path}"))?
}

async fn request(method: &str, path: &str, body: Option<&[u8]>) -> Result<Vec<u8>, String> {
    request_with_timeout(method, path, body, REQUEST_TIMEOUT).await
}

async fn json_with_timeout<T: for<'de> Deserialize<'de>>(method: &str, path: &str, body: Option<&[u8]>, timeout: Duration) -> Result<T, String> {
    let bytes = request_with_timeout(method, path, body, timeout).await?;
    serde_json::from_slice(&bytes).map_err(|e| format!("decode {path}: {e}"))
}

async fn json<T: for<'de> Deserialize<'de>>(method: &str, path: &str, body: Option<&[u8]>) -> Result<T, String> {
    json_with_timeout(method, path, body, REQUEST_TIMEOUT).await
}

pub(crate) fn enc(s: &str) -> String {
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
    if let Some(p) = daemon_log_path(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME")) {
        rotate_daemon_log(&p);
    }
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

#[derive(Debug, Clone, Default, Deserialize)]
struct SaveTokenResponse {
    #[serde(default)]
    user: Ref,
}

/// 개인 액세스 토큰을 데몬에 검증·저장하고 인증된 사용자 정보를 반환한다(`POST /v1/auth/token`).
pub async fn save_token(token: String) -> Result<Ref, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "token": token })).map_err(|e| e.to_string())?;
    let r: SaveTokenResponse = json("POST", "/v1/auth/token", Some(&bytes)).await?;
    Ok(r.user)
}

pub async fn sidebar(ws: String) -> Result<Sidebar, String> {
    sidebar_opt(ws, false).await
}

pub async fn sidebar_opt(ws: String, refresh: bool) -> Result<Sidebar, String> {
    let q = if refresh { "&refresh=1" } else { "" };
    json("GET", &format!("/v1/sidebar?workspace={}{q}", enc(&ws)), None).await
}

pub async fn my_tasks_opt(ws: String, refresh: bool, all_completed: bool) -> Result<TaskList, String> {
    let mut url = format!("/v1/my-tasks?workspace={}", enc(&ws));
    if refresh {
        url.push_str("&refresh=1");
    }
    if all_completed {
        url.push_str("&completed=all");
    }
    json("GET", &url, None).await
}

pub async fn project(gid: String) -> Result<TaskList, String> {
    project_opt(gid, false).await
}

pub async fn project_opt(gid: String, refresh: bool) -> Result<TaskList, String> {
    let q = if refresh { "?refresh=1" } else { "" };
    json("GET", &format!("/v1/projects/{}{q}", enc(&gid)), None).await
}

pub async fn project_overview(gid: String, refresh: bool) -> Result<ProjectOverview, String> {
    let q = if refresh { "?refresh=1" } else { "" };
    json("GET", &format!("/v1/projects/{}/overview{q}", enc(&gid)), None).await
}

pub async fn task_opt(gid: String, refresh: bool) -> Result<TaskDetail, String> {
    let q = if refresh { "?refresh=1" } else { "" };
    json("GET", &format!("/v1/tasks/{}{q}", enc(&gid)), None).await
}

pub async fn create_tag(workspace: String, name: String, color: Option<String>) -> Result<TagRef, String> {
    let mut body = serde_json::json!({ "workspace": workspace, "name": name });
    if let Some(c) = color {
        body["color"] = c.into();
    }
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    json("POST", "/v1/tags", Some(&bytes)).await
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

/// 로컬 파일을 작업에 첨부(데몬이 파일을 스트리밍으로 읽어 올린다)
pub async fn upload(gid: String, path: String) -> Result<Attachment, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "path": path })).map_err(|e| e.to_string())?;
    json_with_timeout("POST", &format!("/v1/tasks/{}/attachments", enc(&gid)), Some(&bytes), LONG_REQUEST_TIMEOUT).await
}

/// 클립보드 이미지를 사용자 전용 임시 파일(0700/0600)에 저장한 뒤 작업 첨부로 올리고 임시 파일을 정리한다.
pub async fn upload_clipboard_image(gid: String, ext: &'static str, bytes: Vec<u8>) -> Result<Attachment, String> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("asana-desktop").join("clipboard");
    tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tokio::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).await;
    }
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let path = dir.join(format!("image-{ts}.{ext}"));
    tokio::fs::write(&path, &bytes).await.map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).await;
    }
    let res = upload(gid, path.to_string_lossy().into_owned()).await;
    let _ = tokio::fs::remove_file(&path).await;
    res
}

/// 댓글 반응 사용자 목록 조회(호버 시 지연 조회, 데몬 60초 TTL 캐시)
pub async fn get_story_reactions(gid: String, emoji_base: String) -> Result<Vec<UserRef>, String> {
    #[derive(Deserialize)]
    struct Resp {
        #[serde(default)]
        users: Vec<UserRef>,
    }
    let r: Resp = json("GET", &format!("/v1/stories/{}/reactions?emoji_base={}", enc(&gid), enc(&emoji_base)), None).await?;
    Ok(r.users)
}

/// 작업 좋아요 사용자 목록 조회(호버 시 지연 조회, 데몬 60초 TTL 캐시)
pub async fn get_task_likes(gid: String) -> Result<Vec<UserRef>, String> {
    #[derive(Deserialize)]
    struct Resp {
        #[serde(default)]
        users: Vec<UserRef>,
    }
    let r: Resp = json("GET", &format!("/v1/tasks/{}/likes", enc(&gid)), None).await?;
    Ok(r.users)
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

/// xdg 데스크톱 포털 저장 대화상자 → 고른 경로에 비동기로 쓴다(취소면 Ok(None))
pub async fn save_file(default_name: String, content: Vec<u8>) -> Result<Option<String>, String> {
    let Some(f) = rfd::AsyncFileDialog::new().set_file_name(&default_name).save_file().await else { return Ok(None) };
    let path = f.path().to_path_buf();
    tokio::fs::write(&path, content).await.map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// xdg 데스크톱 포털 파일 선택기(여러 개)
pub async fn pick_files() -> Vec<String> {
    rfd::AsyncFileDialog::new().pick_files().await.unwrap_or_default().into_iter().map(|f| f.path().to_string_lossy().into_owned()).collect()
}

/// xdg 데스크톱 포털 CSV 파일 선택기(단일)
pub async fn pick_csv_file() -> Option<String> {
    rfd::AsyncFileDialog::new()
        .add_filter("CSV", &["csv"])
        .pick_file()
        .await
        .map(|f| f.path().to_string_lossy().into_owned())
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

/// 워크스페이스 전체 프로젝트 목록 조회(GET /v1/projects)
#[derive(Debug, Clone, Default, Deserialize)]
struct ProjectsListResponse {
    #[serde(default)]
    projects: Vec<ProjectSummary>,
}

pub async fn projects_list(ws: String, refresh: bool) -> Result<Vec<ProjectSummary>, String> {
    let mut path = format!("/v1/projects?workspace={}", enc(&ws));
    if refresh {
        path.push_str("&refresh=1");
    }
    let r: ProjectsListResponse = json("GET", &path, None).await?;
    Ok(r.projects)
}

/// 새 프로젝트 생성(POST /v1/projects)
pub async fn create_project(body: NewProject) -> Result<ProjectRef, String> {
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    json("POST", "/v1/projects", Some(&bytes)).await
}

/// path = "/v1/portfolios" | "/v1/goals"
pub async fn create_named(path: &'static str, workspace: String, name: String) -> Result<Ref, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "workspace": workspace, "name": name })).map_err(|e| e.to_string())?;
    json("POST", path, Some(&bytes)).await
}

#[derive(Debug, Clone, Default, Deserialize)]
struct PortfoliosResponse {
    #[serde(default)]
    portfolios: Vec<PortfolioRef>,
}

pub async fn portfolios(ws: String) -> Result<Vec<PortfolioRef>, String> {
    let r: PortfoliosResponse = json("GET", &format!("/v1/portfolios?workspace={}", enc(&ws)), None).await?;
    Ok(r.portfolios)
}

/// 개별 포트폴리오 상세 조회(GET /v1/portfolios/{gid})
pub async fn portfolio_detail(gid: String, refresh: bool) -> Result<PortfolioDetail, String> {
    let mut path = format!("/v1/portfolios/{}", enc(&gid));
    if refresh {
        path.push_str("?refresh=1");
    }
    json("GET", &path, None).await
}

pub async fn portfolio_add(portfolio: String, project: String) -> Result<(), String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "gid": project })).map_err(|e| e.to_string())?;
    request("POST", &format!("/v1/portfolios/{}/items", enc(&portfolio)), Some(&bytes)).await.map(|_| ())
}

/// 포트폴리오에서 항목 제거(DELETE /v1/portfolios/{gid}/items/{item})
pub async fn portfolio_remove_item(gid: String, item: String) -> Result<(), String> {
    request("DELETE", &format!("/v1/portfolios/{}/items/{}", enc(&gid), enc(&item)), None).await.map(|_| ())
}

/// 개별 팀 상세 조회(GET /v1/teams/{gid})
pub async fn team_detail(gid: String, refresh: bool) -> Result<TeamDetail, String> {
    let mut path = format!("/v1/teams/{}", enc(&gid));
    if refresh {
        path.push_str("?refresh=1");
    }
    json("GET", &path, None).await
}

/// 새 팀 생성(POST /v1/teams)
pub async fn create_team(workspace: String, name: String, description: Option<String>, visibility: Option<String>) -> Result<Ref, String> {
    let mut body = serde_json::json!({ "name": name });
    if !workspace.is_empty() {
        body["workspace"] = workspace.into();
    }
    if let Some(desc) = description.filter(|s| !s.is_empty()) {
        body["description"] = desc.into();
    }
    if let Some(vis) = visibility.filter(|s| !s.is_empty()) {
        body["visibility"] = vis.into();
    }
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    json("POST", "/v1/teams", Some(&bytes)).await
}

/// 워크스페이스 또는 특정 팀에 사용자 초대(POST /v1/invite)
pub async fn invite_user(ws: String, team_gid: Option<String>, user: String) -> Result<(), String> {
    let mut body = serde_json::json!({ "user": user });
    if !ws.is_empty() {
        body["workspace"] = ws.into();
    }
    if let Some(tg) = team_gid.filter(|s| !s.is_empty()) {
        body["team_gid"] = tg.into();
    }
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    request("POST", "/v1/invite", Some(&bytes)).await.map(|_| ())
}

/// 팀 멤버 제거(DELETE /v1/teams/{gid}/members/{user})
pub async fn remove_team_member(team_gid: String, user: String) -> Result<(), String> {
    request("DELETE", &format!("/v1/teams/{}/members/{}", enc(&team_gid), enc(&user)), None).await.map(|_| ())
}

pub async fn delete_project(gid: String) -> Result<(), String> {
    request("DELETE", &format!("/v1/projects/{}", enc(&gid)), None).await.map(|_| ())
}

#[derive(Debug, Clone, Default, Deserialize)]
struct TasksResponse {
    #[serde(default)]
    tasks: Vec<TaskRow>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Counts {
    #[serde(default)]
    pub comments: u32,
    #[serde(default)]
    pub attachments: u32,
    #[serde(default)]
    pub open_subtasks: u32,
    #[serde(default)]
    pub cover_image: String,
}

/// 목록 행의 댓글·첨부·미완료 하위 작업 수 + 보드 커버 이미지(데몬이 batch API·10분 캐시로 모은다)
pub async fn counts(gids: Vec<String>) -> Result<std::collections::HashMap<String, Counts>, String> {
    counts_opt(gids, false).await
}

pub async fn counts_opt(gids: Vec<String>, refresh: bool) -> Result<std::collections::HashMap<String, Counts>, String> {
    let q = if refresh { "&refresh=1" } else { "" };
    json("GET", &format!("/v1/counts?gids={}{q}", enc(&gids.join(","))), None).await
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

/// 섹션 복제 결과(POST /v1/sections/{gid}/duplicate)
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct DuplicateSectionResult {
    #[serde(default)]
    pub section: Ref,
    #[serde(default)]
    pub copied: usize,
    #[serde(default)]
    pub failed: usize,
}

/// 프로젝트 CSV 가져오기 결과(POST /v1/projects/{gid}/import-csv)
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ImportCsvResult {
    #[serde(default)]
    pub created: usize,
    #[serde(default)]
    pub failed: usize,
}

/// 섹션과 작업 복제(POST /v1/sections/{section_gid}/duplicate)
pub async fn duplicate_section(section_gid: String, project_gid: String, name: Option<String>) -> Result<DuplicateSectionResult, String> {
    let mut body = serde_json::json!({ "project_gid": project_gid });
    if let Some(n) = name.filter(|s| !s.trim().is_empty()) {
        body["name"] = n.into();
    }
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    json_with_timeout("POST", &format!("/v1/sections/{}/duplicate", enc(&section_gid)), Some(&bytes), LONG_REQUEST_TIMEOUT).await
}

/// 로컬 CSV 파일에서 프로젝트 작업 가져오기(POST /v1/projects/{project_gid}/import-csv)
pub async fn import_project_csv(project_gid: String, path: String) -> Result<ImportCsvResult, String> {
    let bytes = serde_json::to_vec(&serde_json::json!({ "path": path })).map_err(|e| e.to_string())?;
    json_with_timeout("POST", &format!("/v1/projects/{}/import-csv", enc(&project_gid)), Some(&bytes), LONG_REQUEST_TIMEOUT).await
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

pub async fn add_comment(gid: String, text: String, html_text: Option<String>, parent_comment: Option<String>) -> Result<Story, String> {
    let mut map = serde_json::Map::new();
    match html_text {
        Some(h) => {
            map.insert("html_text".into(), h.into());
        }
        None => {
            map.insert("text".into(), text.into());
        }
    }
    if let Some(pc) = parent_comment.filter(|s| !s.trim().is_empty()) {
        map.insert("parent_comment".into(), pc.into());
    }
    let body = serde_json::to_vec(&serde_json::Value::Object(map)).map_err(|e| e.to_string())?;
    json("POST", &format!("/v1/tasks/{}/comments", enc(&gid)), Some(&body)).await
}

pub async fn inbox(ws: String) -> Result<InboxPage, String> {
    inbox_opt(ws, false).await
}

pub async fn inbox_opt(ws: String, refresh: bool) -> Result<InboxPage, String> {
    let q = if refresh { "&refresh=1" } else { "" };
    json::<InboxPage>("GET", &format!("/v1/inbox?workspace={}{q}", enc(&ws)), None).await
}

pub async fn inbox_page(ws: String, offset: String) -> Result<InboxPage, String> {
    json::<InboxPage>("GET", &format!("/v1/inbox?workspace={}&offset={}", enc(&ws), enc(&offset)), None).await
}

pub async fn assigned_by_me_opt(ws: String, refresh: bool) -> Result<Vec<TaskRow>, String> {
    let q = if refresh { "&refresh=1" } else { "" };
    let r: TasksResponse = json("GET", &format!("/v1/assigned-by-me?workspace={}{q}", enc(&ws)), None).await?;
    Ok(r.tasks)
}

/// 워크스페이스 작업 검색(`GET /v1/search`). 유료 검색 API 가 아니면 데몬이 402 를 그대로 돌려준다.
pub async fn search_tasks(ws: String, q: String, created_by_me: bool, refresh: bool) -> Result<Vec<TaskRow>, String> {
    let mut path = format!("/v1/search?workspace={}", enc(&ws));
    let q = q.trim();
    if !q.is_empty() {
        path.push_str("&q=");
        path.push_str(&enc(q));
    }
    if created_by_me {
        path.push_str("&created_by=me");
    }
    if refresh {
        path.push_str("&refresh=1");
    }
    let r: TasksResponse = json("GET", &path, None).await?;
    Ok(r.tasks)
}

/// 개별 사용자 프로필(기본 정보·소속 팀·미완료 담당 작업)을 조회한다.
pub async fn user_profile(gid: String, ws: String, refresh: bool) -> Result<UserProfile, String> {
    let mut path = format!("/v1/users/{}?workspace={}", enc(&gid), enc(&ws));
    if refresh {
        path.push_str("&refresh=1");
    }
    json("GET", &path, None).await
}

/// 프로젝트 Customize 다이얼로그용 태스크 템플릿·워크스페이스 커스텀 필드를 조회한다.
pub async fn project_customize(gid: String, ws: String) -> Result<ProjectCustomize, String> {
    json("GET", &format!("/v1/projects/{}/customize?workspace={}", enc(&gid), enc(&ws)), None).await
}

/// 기존 워크스페이스 커스텀 필드를 프로젝트에 연결한다.
pub async fn project_add_custom_field(gid: String, custom_field_gid: String) -> Result<(), String> {
    let body = serde_json::to_vec(&serde_json::json!({ "custom_field_gid": custom_field_gid })).map_err(|e| e.to_string())?;
    let _: serde_json::Value = json("POST", &format!("/v1/projects/{}/custom-fields", enc(&gid)), Some(&body)).await?;
    Ok(())
}

/// 새 커스텀 필드(text|number|date)를 만들어 프로젝트에 연결한다.
pub async fn project_create_custom_field(gid: String, ws: String, name: String, field_type: String) -> Result<(), String> {
    let body = serde_json::to_vec(&serde_json::json!({
        "workspace": ws,
        "name": name,
        "type": field_type,
    }))
    .map_err(|e| e.to_string())?;
    let _: serde_json::Value = json("POST", &format!("/v1/projects/{}/custom-fields", enc(&gid)), Some(&body)).await?;
    Ok(())
}

/// 프로젝트에서 커스텀 필드 연결을 제거한다.
pub async fn project_remove_custom_field(gid: String, field_gid: String) -> Result<(), String> {
    let _: serde_json::Value = json("DELETE", &format!("/v1/projects/{}/custom-fields/{}", enc(&gid), enc(&field_gid)), None).await?;
    Ok(())
}

/// 태스크 템플릿으로 새 작업을 생성해 TaskRow 를 반환한다.
pub async fn instantiate_task_template(gid: String, name: Option<String>) -> Result<TaskRow, String> {
    let mut body = serde_json::json!({});
    if let Some(n) = name.filter(|s| !s.trim().is_empty()) {
        body["name"] = n.into();
    }
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    json("POST", &format!("/v1/task-templates/{}/instantiate", enc(&gid)), Some(&bytes)).await
}

pub async fn typeahead(ws: String, kind: &'static str, query: String) -> Result<Typeahead, String> {
    json("GET", &format!("/v1/typeahead?workspace={}&type={}&query={}&count=10", enc(&ws), kind, enc(&query)), None).await
}

// ---------- 입력 중 조회 ----------

/// 글자를 칠 때마다 조회하지 않고, 입력이 이만큼 멈춘 뒤 한 번만 조회한다. 데몬은 검색어마다 Asana typeahead 를
/// 종류 수만큼(전체 검색은 3번) 부르므로, 글자마다 보내면 낱말 하나에 수십 번이 나간다(API 비용 불변조건).
/// 값은 추정이다(웹의 지연은 재지 못했다).
pub const TYPE_PAUSE: Duration = Duration::from_millis(200);

/// 밀려난 조회가 돌려주는 오류. 받는 쪽은 순번이 달라 결과를 버린다.
pub const SUPERSEDED: &str = "superseded by newer input";

/// 입력 중 조회가 일어나는 입력란. 입력란끼리는 서로 밀어내지 않는다.
#[derive(Clone, Copy, Debug)]
pub enum TypeCh {
    Search,
    Mention,
    PanePicker,
    Assignee,
    Dialog,
}

/// 입력란마다 "가장 최근 입력" 번호를 든다. UI 와 기다리는 조회가 함께 본다.
#[derive(Default)]
pub struct TypePause([Arc<AtomicU64>; 5]);

/// 한 번의 입력에 대한 표. 기다린 뒤에도 최신일 때만 조회가 나간다.
pub struct TypeTicket {
    latest: Arc<AtomicU64>,
    mine: u64,
}

impl TypePause {
    /// 새 입력(또는 새 조회). 같은 입력란에서 기다리던 이전 조회는 나가지 않는다.
    pub fn next(&self, ch: TypeCh) -> TypeTicket {
        let latest = self.0[ch as usize].clone();
        let mine = latest.fetch_add(1, Ordering::SeqCst) + 1;
        TypeTicket { latest, mine }
    }
}

impl TypeTicket {
    async fn still_latest(&self, pause: Duration) -> bool {
        if !pause.is_zero() {
            tokio::time::sleep(pause).await;
        }
        self.latest.load(Ordering::SeqCst) == self.mine
    }
}

/// 멈췄다 조회할지. 글자를 치는 중이고 검색어가 있을 때만 — 열기·종류 바꾸기·다 지운 경우(추천 목록)는 바로 조회한다.
pub fn should_pause(typing: bool, query: &str) -> bool {
    typing && !query.trim().is_empty()
}

/// `typeahead` 와 같지만 `should_pause` 면 `TYPE_PAUSE` 를 기다리고, 그 사이 같은 입력란에 새 입력이 있었으면
/// 데몬에 보내지 않고 `SUPERSEDED` 로 끝난다.
pub async fn typeahead_typed(ticket: TypeTicket, typing: bool, ws: String, kind: &'static str, query: String) -> Result<Typeahead, String> {
    let pause = if should_pause(typing, &query) { TYPE_PAUSE } else { Duration::ZERO };
    if !ticket.still_latest(pause).await {
        return Err(SUPERSEDED.into());
    }
    typeahead(ws, kind, query).await
}

pub async fn image(url: String) -> Result<Vec<u8>, String> {
    let bytes = request("GET", &format!("/v1/image?url={}", enc(&url)), None).await?;
    fit_image(bytes).await
}

/// 한 변이 이보다 긴 그림은 줄여서 쓴다. iced_wgpu 는 그림을 2048×2048 판(atlas)에 올리는데, 이보다 크면
/// 여러 판에 쪼개 올린다 — 9216×3024 한 장이 그래픽 메모리 약 130~250MB(실측). 화면에는 어차피 이보다 작게 그린다.
/// 보드 카드 표지와 첨부 썸네일은 원본 주소를 그대로 받으므로(휴대폰 사진 4000px 대) 여기서 걸러야 한다.
pub const MAX_IMAGE_SIDE: u32 = 2048;
/// 이보다 큰 그림은 풀지 않는다(RGBA 로 풀면 256MB). 실패한 그림 자리로 보인다.
const MAX_IMAGE_PIXELS: u64 = 64_000_000;

/// 받은 그림이 너무 크면 화면 스레드 밖에서 줄여 돌려준다. 크기 안의 그림은 받은 바이트 그대로 둔다
/// (머리만 읽어 크기를 본다 — 아바타·썸네일은 풀지 않는다).
pub async fn fit_image(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let Some((w, h)) = image_size(&bytes) else { return Ok(bytes) };
    if u64::from(w) * u64::from(h) > MAX_IMAGE_PIXELS {
        return Err(format!("image too large: {w}x{h}"));
    }
    if w.max(h) <= MAX_IMAGE_SIDE {
        return Ok(bytes);
    }
    // 한 번에 한 장만 푼다. 큰 그림 넉 장을 동시에 풀면 잠깐 1GB 가까이 쓴다(실측 979MB) — 한 장씩이면 한 장 몫만 쓴다.
    static ONE_AT_A_TIME: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let _turn = ONE_AT_A_TIME.acquire().await.map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || shrink_image(&bytes)).await.map_err(|e| e.to_string())?
}

fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    // 머리만 읽는다(화소를 풀지 않는다). 라이브러리 기본 한도에 걸려 크기를 못 읽으면 아래의 화소 수 검사가 건너뛰어진다.
    reader.no_limits();
    reader.into_dimensions().ok()
}

fn shrink_image(bytes: &[u8]) -> Result<Vec<u8>, String> {
    use image::ImageDecoder;
    let err = |e: image::ImageError| e.to_string();
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let jpeg = reader.format() == Some(image::ImageFormat::Jpeg);
    let mut decoder = reader.into_decoder().map_err(err)?;
    // 휴대폰 사진은 "돌려서 보라"는 표시(EXIF)를 달고 온다. 다시 저장하면 그 표시가 사라지므로 먼저 돌려 둔다.
    let turn = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(err)?;
    img.apply_orientation(turn);
    // thumbnail: 원본 칸을 평균 내 바로 줄인다. resize 는 중간에 원본 폭의 f32 그림을 한 장 더 만든다(9216px 이면 약 100MB).
    let img = img.thumbnail(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE);
    let mut out = Vec::new();
    if jpeg {
        // 사진은 JPEG 로(작다), 그 밖은 PNG 로(투명·글자 가장자리를 지킨다)
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img.to_rgb8()).map_err(err)?;
    } else {
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        img.write_with_encoder(PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive)).map_err(err)?;
    }
    Ok(out)
}

/// SSE 재연결 지수 백오프 단계(초): 3 → 6 → 12 → 30.
pub fn next_sse_backoff(cur_secs: u64) -> u64 {
    match cur_secs {
        0..=3 => 6,
        4..=6 => 12,
        _ => 30,
    }
}

/// SSE 줄 버퍼에서 완성된 줄을 꺼내 "changed" 이벤트를 UI 로 보낸다. 받는 쪽이 사라졌으면 false.
/// 버퍼가 차면 기다린다(`send`). `try_send` 로 하면 이벤트가 한꺼번에 몰릴 때(프로젝트 동기화 한 번에 작업 수십 개)
/// Full 이 나고, 그것을 끊김으로 보고 구독을 끝내 버려 화면을 옮길 때까지 실시간 반영이 죽는다.
async fn forward_sse_lines(pending: &mut String, event: &mut String, tx: &mut iced::futures::channel::mpsc::Sender<Changed>) -> bool {
    use iced::futures::SinkExt;
    while let Some(i) = pending.find('\n') {
        let line: String = pending.drain(..=i).collect();
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some(e) = line.strip_prefix("event:") {
            *event = e.trim().to_string();
        } else if let Some(d) = line.strip_prefix("data:")
            && event == "changed"
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(d.trim())
        {
            let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            if tx.send(Changed { resource: get("resource"), gid: get("gid") }).await.is_err() {
                return false;
            }
        } else if line.is_empty() {
            event.clear();
        }
    }
    true
}

/// 실시간 연결이 끊겼다 다시 붙었을 때 UI 에 보내는 알림의 `resource`. 끊긴 동안의 변경 알림은 받지 못했으니
/// (데몬이 새로 떴다면 무엇이 바뀌었는지 데몬도 모른다) UI 가 보이는 화면을 다시 읽는다.
pub const RESYNC: &str = "resync";

/// 이만큼 붙어 있던 연결이 끊기면 다음 재연결은 3초부터 다시 센다. 붙자마자 끊기는 상태(데몬이 계속 죽는 중)에서는
/// 간격을 계속 늘려, 재연결마다 하는 다시 읽기가 30초에 한 번을 넘지 않게 한다.
const SSE_STABLE: Duration = Duration::from_secs(10);

/// 연결이 끊긴 뒤 기다릴 시간(초). `lived` 는 방금 끊긴 연결이 살아 있던 시간(연결에 실패했으면 None).
pub fn sse_backoff_after(cur_secs: u64, lived: Option<Duration>) -> u64 {
    match lived {
        Some(d) if d >= SSE_STABLE => 3,
        _ => cur_secs,
    }
}

#[allow(clippy::ptr_arg)] // Subscription::run_with 이 fn(&D) 를 요구한다(D = String)
/// /v1/events SSE 구독. watch 는 "project:GID,task:GID" 형식. 끊기면 지수 백오프(3s→6s→12s→30s)로 재연결하고,
/// 다시 붙으면 `RESYNC` 를 한 번 보낸다.
pub fn events(watch: &String) -> impl Stream<Item = Changed> + use<> {
    let watch = watch.clone();
    stream::channel(16, move |mut tx: iced::futures::channel::mpsc::Sender<Changed>| async move {
        use iced::futures::SinkExt;
        let mut backoff = 3u64;
        let mut connected_before = false;
        loop {
            let path = if watch.is_empty() {
                "/v1/events".to_string()
            } else {
                format!("/v1/events?watch={}", enc(&watch))
            };
            let mut lived = None;
            if let Ok(mut resp) = send("GET", &path, None).await
                && resp.status < 400
            {
                let since = std::time::Instant::now();
                if connected_before && tx.send(Changed { resource: RESYNC.into(), gid: String::new() }).await.is_err() {
                    return;
                }
                connected_before = true;
                let mut pending = String::new();
                let mut event = String::new();
                loop {
                    let piece = if resp.chunked {
                        match read_chunk(&mut resp.reader, MAX_BODY).await {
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
                    if !forward_sse_lines(&mut pending, &mut event, &mut tx).await {
                        return;
                    }
                }
                lived = Some(since.elapsed());
            }
            backoff = sse_backoff_after(backoff, lived);
            // 시험에서는 초 대신 10ms 단위로 기다린다(재연결 시험이 3초씩 걸리지 않게)
            tokio::time::sleep(Duration::from_millis(backoff * if cfg!(test) { 10 } else { 1000 })).await;
            backoff = next_sse_backoff(backoff);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(w, h, |x, _| image::Rgba([(x % 251) as u8, 40, 200, 255]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    /// 너무 큰 그림은 줄여서(가로세로 비율 유지), 크기 안의 그림은 받은 그대로 쓴다.
    #[tokio::test]
    async fn oversized_image_is_shrunk_and_small_one_is_left_alone() {
        let small = png_bytes(300, 100);
        assert_eq!(fit_image(small.clone()).await.unwrap(), small, "an image within the cap must pass through untouched");
        let edge = png_bytes(MAX_IMAGE_SIDE, 10);
        assert_eq!(fit_image(edge.clone()).await.unwrap(), edge, "exactly at the cap is still untouched");

        let out = fit_image(png_bytes(3000, 1000)).await.unwrap();
        assert_eq!(image_size(&out), Some((2048, 683)), "longest side becomes the cap, ratio kept");
        assert_eq!(image::guess_format(&out).unwrap(), image::ImageFormat::Png);
        let tall = fit_image(png_bytes(500, 2500)).await.unwrap();
        assert_eq!(image_size(&tall), Some((410, 2048)));

        // 그림이 아닌 바이트는 건드리지 않는다(지금처럼 화면 쪽이 실패 자리로 그린다)
        assert_eq!(fit_image(vec![1, 2, 3, 4]).await.unwrap(), vec![1, 2, 3, 4]);
    }

    /// 휴대폰 사진: 줄여도 "돌려서 보라"는 표시(EXIF)가 그림에 반영돼 있어야 한다. JPEG 는 JPEG 로 남는다.
    #[tokio::test]
    async fn shrunk_photo_keeps_its_exif_rotation() {
        let img = image::RgbImage::from_fn(3000, 1000, |x, _| image::Rgb([(x % 251) as u8, 90, 30]));
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 80).encode_image(&img).unwrap();
        // SOI 바로 뒤에 EXIF(APP1) 한 조각: Orientation(0x0112)=6 — 시계 방향으로 90도 돌려서 보라
        let tiff: [u8; 26] = [b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0];
        let mut app1 = vec![0xFF, 0xE1, 0, 34];
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(&tiff);
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        let mut photo = jpg[..2].to_vec();
        photo.extend_from_slice(&app1);
        photo.extend_from_slice(&jpg[2..]);

        let out = fit_image(photo).await.unwrap();
        assert_eq!(image::guess_format(&out).unwrap(), image::ImageFormat::Jpeg);
        assert_eq!(image_size(&out), Some((683, 2048)), "the 3000x1000 landscape photo must come out upright (portrait)");
    }

    /// 머리에 적힌 크기가 터무니없으면 풀어 보지 않고 거절한다.
    #[tokio::test]
    async fn absurdly_large_image_is_refused_before_decoding() {
        fn crc32(data: &[u8]) -> u32 {
            let mut c = 0xFFFF_FFFFu32;
            for b in data {
                c ^= u32::from(*b);
                for _ in 0..8 {
                    c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
                }
            }
            !c
        }
        // 머리(IHDR)에 크기만 크게 적힌 PNG. 화소 자료는 없다 — 풀어 보려 하면 실패하므로, 거절이 풀기 전에 일어났다는 뜻이다.
        let chunk = |kind: &[u8; 4], data: &[u8]| {
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            let mut c = (data.len() as u32).to_be_bytes().to_vec();
            c.extend_from_slice(&body);
            c.extend_from_slice(&crc32(&body).to_be_bytes());
            c
        };
        let png = |w: u32, h: u32| {
            let mut ihdr = w.to_be_bytes().to_vec();
            ihdr.extend_from_slice(&h.to_be_bytes());
            ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
            let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
            out.extend_from_slice(&chunk(b"IHDR", &ihdr));
            out.extend_from_slice(&chunk(b"IDAT", &[]));
            out.extend_from_slice(&chunk(b"IEND", &[]));
            out
        };
        // 9000×9000(8100만 화소)과 20000×20000(4억 화소, 라이브러리 기본 한도도 넘는다) 둘 다 크기는 읽히고 거절된다
        for side in [9000u32, 20000] {
            assert_eq!(image_size(&png(side, side)), Some((side, side)));
            let e = fit_image(png(side, side)).await.unwrap_err();
            assert!(e.contains("too large"), "{side}: {e}");
        }
        // 한도 안이지만 줄여야 하는 크기는 실제로 풀어 본다 — 화소 자료가 없으니 실패로 돌아온다(그대로 통과시키지 않는다)
        let e = fit_image(png(4000, 4000)).await.unwrap_err();
        assert!(!e.contains("too large"), "{e}");
    }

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

    #[test]
    fn ipc_error_and_status_parsing() {
        let e = IpcError::from_response(402, br#"{"error":"upgrade needed","status":402}"#);
        assert_eq!(e.status, Some(402));
        assert_eq!(e.to_string(), "upgrade needed (402)");
        assert_eq!(error_status(&e.to_string()), Some(402));
        assert_eq!(error_status("402 Payment Required"), Some(402));
        assert_eq!(error_status("network error"), None);
    }

    #[test]
    fn no_token_error_detection() {
        assert!(is_no_token_error("no asana token configured (401)"));
        assert!(is_no_token_error("No Asana Token configured"));
        assert!(is_no_token_error("token not found in config"));
        assert!(is_no_token_error("unauthorized (401)"));
        assert!(!is_no_token_error("daemon socket /tmp/a.sock: Connection refused"));
        assert!(!is_no_token_error("upgrade needed (402)"));
        assert!(!is_no_token_error("internal error (500)"));
    }

    #[test]
    fn pagination_token_expired_detection() {
        assert!(is_pagination_token_expired_error("offset: Your pagination token has expired. (400)"));
        assert!(is_pagination_token_expired_error("400 pagination token expired"));
        assert!(!is_pagination_token_expired_error("offset: Your pagination token has expired. (500)"));
        assert!(!is_pagination_token_expired_error("invalid workspace (400)"));
        assert!(!is_pagination_token_expired_error("unauthorized (401)"));
    }

    #[test]
    fn executable_attachment_detection_and_sanitize() {
        assert!(is_executable_attachment("run.sh"));
        assert!(is_executable_attachment("evil.DESKTOP"));
        assert!(!is_executable_attachment("spec.pdf"));
        assert!(!is_executable_attachment("photo.png"));
        assert_eq!(sanitize_attachment_name("../../etc/passwd"), "____etc_passwd");
    }

    #[test]
    fn decode_attachment_header_utf8_and_plain() {
        assert_eq!(decode_attachment_header("spec.pdf"), "spec.pdf");
        assert_eq!(decode_attachment_header("%ED%95%9C%EA%B8%80%20%EB%AC%B8%EC%84%9C.pdf"), "한글 문서.pdf");
        assert_eq!(decode_attachment_header("100%done.txt"), "100%done.txt");
        assert_eq!(decode_attachment_header("%FF%FEinvalid"), "%FF%FEinvalid");
    }

    /// `{:#?}` 출력에서 기본값("", None, 0, false, [], {})으로 남은 필드의 경로를 모은다.
    /// 모든 키를 채운 본보기를 읽었는데 기본값이면, 데몬이 그 키를 보내지 않거나 이름이 다르다는 뜻이다
    /// (serde 는 모르는 키를 버리고 `#[serde(default)]` 는 없는 키를 채우므로 "읽힌다"만으로는 아무것도 증명하지 못한다).
    fn unfilled_fields<T: std::fmt::Debug>(v: &T) -> Vec<String> {
        let text = format!("{v:#?}");
        let mut stack: Vec<(usize, &str)> = Vec::new();
        let mut out = Vec::new();
        for line in text.lines() {
            let indent = line.len() - line.trim_start().len();
            let Some((field, rest)) = line.trim_start().split_once(": ") else { continue };
            if field.is_empty() || !field.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
                continue;
            }
            while stack.last().is_some_and(|(i, _)| *i >= indent) {
                stack.pop();
            }
            stack.push((indent, field));
            if matches!(rest, "\"\"," | "None," | "0," | "0.0," | "false," | "[]," | "{},") {
                out.push(stack.iter().map(|(_, f)| *f).collect::<Vec<_>>().join("."));
            }
        }
        out
    }

    /// docs/ipc-fixtures/*.json 은 데몬 응답 타입의 모든 필드를 채워 만든 본보기다(internal/localapi/contract_test.go 가 고정).
    /// UI 타입이 읽는 필드 가운데 본보기에 없는 것이 있으면 실패한다 — 데몬 쪽 json 태그를 바꾸고 UI 를 안 고친 경우다.
    #[test]
    fn ipc_contract_fixtures_fill_every_field_the_ui_reads() {
        fn check<T: serde::de::DeserializeOwned + std::fmt::Debug>(name: &str, json: &str, allowed: &[&str]) -> T {
            let v: T = serde_json::from_str(json).unwrap_or_else(|e| panic!("{name}: the UI type cannot read the daemon fixture: {e}"));
            let missing: Vec<String> = unfilled_fields(&v).into_iter().filter(|p| !allowed.contains(&p.as_str())).collect();
            assert!(
                missing.is_empty(),
                "{name}: the UI reads these fields but the daemon fixture does not fill them (renamed or dropped json tag?): {missing:?}"
            );
            v
        }
        let me: Me = check("me", include_str!("../../docs/ipc-fixtures/me.json"), &[]);
        assert_eq!((me.workspace.gid.as_str(), me.workspaces[0].name.as_str()), ("workspace.gid", "workspaces[0].name"));
        check::<Sidebar>("sidebar", include_str!("../../docs/ipc-fixtures/sidebar.json"), &[]);
        // 내 작업은 프로젝트 전용 필드를 보내지 않는다(TaskList 가 두 응답을 함께 받는다)
        let my: TaskList = check(
            "my_tasks",
            include_str!("../../docs/ipc-fixtures/my_tasks.json"),
            &[
                "name", "color", "icon", "permalink_url", "notes", "due_on", "start_on", "owner", "team", "privacy_setting", "members", "status",
                "custom_field_settings", "default_custom_type",
            ],
        );
        assert_eq!(my.gid, "list_gid", "my tasks sends its id as list_gid");
        check::<TaskList>("project", include_str!("../../docs/ipc-fixtures/project.json"), &[]);
        // 상세 응답의 tags·custom_fields 는 TaskDetail 쪽 필드가 받는다(flatten 한 row 쪽은 비어 있다)
        let task: TaskDetail = check("task", include_str!("../../docs/ipc-fixtures/task.json"), &["row.tags", "row.custom_fields"]);
        assert_eq!(task.row.followers[0].gid, "followers[0].gid");
        assert_eq!(task.inline_images.get("k").map(String::as_str), Some("inline_images.k"));
        check::<InboxPage>("inbox", include_str!("../../docs/ipc-fixtures/inbox.json"), &[]);
        check::<ProjectOverview>("project_overview", include_str!("../../docs/ipc-fixtures/project_overview.json"), &[]);
        check::<PortfolioDetail>("portfolio", include_str!("../../docs/ipc-fixtures/portfolio.json"), &[]);
        check::<TeamDetail>("team", include_str!("../../docs/ipc-fixtures/team.json"), &[]);
        check::<UserProfile>("user_profile", include_str!("../../docs/ipc-fixtures/user_profile.json"), &[]);
        check::<ProjectCustomize>("project_customize", include_str!("../../docs/ipc-fixtures/project_customize.json"), &[]);

        // 검사기 자체: 빠진 키는 경로로 잡힌다(중첩·목록 안 포함)
        let partial: Me = serde_json::from_str(r#"{"gid":"1","name":"n","email":"e","photo":"p","workspaces":[{"gid":"w"}],"workspace":{"gid":"w","name":"W"}}"#).unwrap();
        assert_eq!(unfilled_fields(&partial), vec!["workspaces.name".to_string()]);
    }

    #[test]
    fn daemon_log_is_private_appends_and_rotates() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(daemon_log_path(Some("/s".into()), Some("/h".into())), Some(PathBuf::from("/s/asana-desktop/asanad.log")));
        assert_eq!(daemon_log_path(Some("".into()), Some("/h".into())), Some(PathBuf::from("/h/.local/state/asana-desktop/asanad.log")));
        assert_eq!(daemon_log_path(None, None), None);

        let root = std::env::temp_dir().join(format!("asana-daemon-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let path = daemon_log_path(Some(root.clone().into_os_string()), None).unwrap();
        let mut f = open_daemon_log(&path).unwrap();
        writeln!(f, "first").unwrap();
        drop(f);
        let mut f = open_daemon_log(&path).unwrap();
        writeln!(f, "second").unwrap();
        drop(f);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first\nsecond\n", "append, not truncate");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        // 1MiB 를 넘으면 .old 로 넘기고 비운다. 살아 있는 데몬(이어 쓰기로 쥔 핸들)은 비운 파일에 계속 쓴다.
        std::fs::remove_file(&path).unwrap();
        let mut daemon = open_daemon_log(&path).unwrap();
        daemon.write_all(&vec![b'x'; (DAEMON_LOG_MAX + 1) as usize]).unwrap();
        rotate_daemon_log(&path);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
        assert_eq!(std::fs::metadata(path.with_extension("log.old")).unwrap().len(), DAEMON_LOG_MAX + 1);
        writeln!(daemon, "after").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "after\n", "the running daemon keeps writing to the emptied file, not to .old");
        assert_eq!(std::fs::metadata(path.with_extension("log.old")).unwrap().len(), DAEMON_LOG_MAX + 1);
        // 작은 파일은 건드리지 않는다
        rotate_daemon_log(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "after\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 데몬은 이벤트를 한꺼번에 여러 개 보낼 수 있다(클라이언트당 32개 버퍼). UI 채널(16)보다 많이 와도
    /// 하나도 버리지 않고, 구독을 끝내지도 않는다. 받는 쪽이 없어졌을 때만 false.
    #[test]
    fn sse_burst_larger_than_channel_waits_instead_of_ending_the_stream() {
        use iced::futures::{StreamExt, channel::mpsc, executor::block_on, future::join};
        let (mut tx, mut rx) = mpsc::channel::<Changed>(2);
        let mut pending: String = (0..50).map(|i| format!("event: changed\ndata: {{\"resource\":\"task\",\"gid\":\"{i}\"}}\n\n")).collect();
        pending.push_str(": ping\n\nevent: chan"); // 주석 줄은 무시, 덜 온 줄은 다음 조각을 기다린다
        let ((alive, rest), got) = block_on(join(
            async move {
                let mut event = String::new();
                let alive = forward_sse_lines(&mut pending, &mut event, &mut tx).await;
                (alive, pending)
            },
            async {
                let mut gids = Vec::new();
                while let Some(c) = rx.next().await {
                    assert_eq!(c.resource, "task");
                    gids.push(c.gid);
                }
                gids
            },
        ));
        assert!(alive, "a full channel must not end the subscription");
        assert_eq!(got, (0..50).map(|i| i.to_string()).collect::<Vec<_>>());
        assert_eq!(rest, "event: chan");

        // 받는 쪽이 사라지면 끝낸다
        let (mut tx, rx) = mpsc::channel::<Changed>(2);
        drop(rx);
        let mut pending = "event: changed\ndata: {\"resource\":\"inbox\",\"gid\":\"\"}\n\n".to_string();
        let mut event = String::new();
        assert!(!block_on(forward_sse_lines(&mut pending, &mut event, &mut tx)));
    }

    /// 가짜 데몬 소켓을 쓰는 시험은 한 번에 하나만 돈다(전역 `SOCKET` 을 바꾼다).
    static FAKE_DAEMON: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// 시험이 끝나면(중간에 실패해도) 소켓 경로를 되돌리고 임시 폴더를 지운다.
    struct FakeDaemon {
        before: Option<PathBuf>,
        dir: PathBuf,
        _lock: tokio::sync::MutexGuard<'static, ()>,
    }

    impl Drop for FakeDaemon {
        fn drop(&mut self) {
            if let Ok(mut g) = SOCKET.lock() {
                *g = self.before.take();
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    async fn fake_daemon(tag: &str) -> (tokio::net::UnixListener, FakeDaemon) {
        let lock = FAKE_DAEMON.lock().await;
        let dir = std::env::temp_dir().join(format!("asana-ui-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let sock = dir.join("d.sock");
        let _ = std::fs::remove_file(&sock);
        let listener = tokio::net::UnixListener::bind(&sock).unwrap();
        let before = SOCKET.lock().unwrap().replace(sock);
        (listener, FakeDaemon { before, dir, _lock: lock })
    }

    /// 다섯 글자를 연달아 쳐도 데몬에는 마지막 검색어로 한 번만 간다.
    #[tokio::test]
    async fn typing_five_letters_sends_one_typeahead_request() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (listener, _daemon) = fake_daemon("type").await;
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_by_server = seen.clone();
        let server = tokio::spawn(async move {
            loop {
                let (mut conn, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let n = conn.read(&mut buf).await.unwrap_or(0);
                let line = String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or_default().to_string();
                seen_by_server.lock().unwrap().push(line);
                let _ = conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}").await;
            }
        });
        let tp = TypePause::default();
        let lookups: Vec<_> =
            ["p", "pr", "pri", "pric", "price"].into_iter().map(|q| typeahead_typed(tp.next(TypeCh::Search), true, "w".into(), "all", q.into())).collect();
        let results = iced::futures::future::join_all(lookups).await;
        server.abort();
        let requests = seen.lock().unwrap().clone();
        assert_eq!(requests.len(), 1, "{requests:?}");
        assert!(requests[0].contains("query=price"), "{requests:?}");
        assert!(results[..4].iter().all(|r| matches!(r, Err(e) if e == SUPERSEDED)), "{results:?}");
        assert_eq!(results[4], Ok(Typeahead::default()));
    }

    /// 끊겼다 다시 붙으면 그 사이 변경을 놓쳤을 수 있으니 `resync` 를 한 번 보낸다. 처음 붙을 때는 보내지 않는다.
    #[tokio::test]
    async fn sse_reconnect_sends_one_resync_between_the_two_connections() {
        use iced::futures::StreamExt;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (listener, _daemon) = fake_daemon("sse").await;
        let server = tokio::spawn(async move {
            for gid in ["a", "b"] {
                let (mut conn, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1024];
                let _ = conn.read(&mut buf).await;
                let body = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\nevent: changed\ndata: {{\"resource\":\"task\",\"gid\":\"{gid}\"}}\n\n");
                conn.write_all(body.as_bytes()).await.unwrap();
                if gid == "b" {
                    // 둘째 연결은 열어 둔다(시험이 끝날 때까지)
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        });
        let mut stream = Box::pin(events(&String::new()));
        let mut got = Vec::new();
        for _ in 0..3 {
            let c = tokio::time::timeout(Duration::from_secs(5), stream.next()).await.expect("event in time").expect("stream alive");
            got.push(format!("{}:{}", c.resource, c.gid));
        }
        server.abort();
        assert_eq!(got, ["task:a", "resync:", "task:b"]);
    }

    /// 입력 중 조회: 기다리는 동안 같은 입력란에 새 입력이 오면 이전 조회는 데몬에 가지 않는다.
    #[tokio::test]
    async fn typed_lookup_waits_and_only_the_latest_input_goes_out() {
        let tp = TypePause::default();
        let first = tp.next(TypeCh::Search);
        let other = tp.next(TypeCh::Assignee);
        let second = tp.next(TypeCh::Search);
        assert!(!first.still_latest(Duration::ZERO).await, "an older input in the same field is superseded");
        assert!(other.still_latest(Duration::ZERO).await, "another field is not affected");
        // 기다리는 동안 새 입력이 오면 밀려난다
        let waiting = tokio::spawn(async move { second.still_latest(Duration::from_millis(50)).await });
        let third = tp.next(TypeCh::Search);
        assert!(!waiting.await.unwrap());
        // 마지막 입력은 기다린 뒤 나간다
        let t0 = std::time::Instant::now();
        assert!(third.still_latest(Duration::from_millis(50)).await);
        assert!(t0.elapsed() >= Duration::from_millis(50));
        // 밀려난 조회는 소켓을 건드리지 않고 끝난다
        let stale = tp.next(TypeCh::Dialog);
        let _newer = tp.next(TypeCh::Dialog);
        assert_eq!(typeahead_typed(stale, false, "w".into(), "user", "a".into()).await.unwrap_err(), SUPERSEDED);
        // 글자를 치는 중이고 검색어가 있을 때만 멈춘다
        assert!(should_pause(true, "pri"));
        assert!(!should_pause(true, "  "), "cleared input shows suggestions at once");
        assert!(!should_pause(false, "pri"), "opening or switching kind looks up at once");
    }

    #[test]
    fn sse_backoff_resets_only_after_a_connection_that_stayed_up() {
        // 오래 붙어 있다 끊김 → 3초부터
        assert_eq!(sse_backoff_after(30, Some(Duration::from_secs(60))), 3);
        // 붙자마자 끊김(데몬이 계속 죽는 중)·연결 실패 → 간격을 이어서 늘린다
        assert_eq!(sse_backoff_after(12, Some(Duration::from_millis(200))), 12);
        assert_eq!(sse_backoff_after(12, None), 12);
    }

    #[test]
    fn sse_backoff_progression() {
        assert_eq!(next_sse_backoff(3), 6);
        assert_eq!(next_sse_backoff(6), 12);
        assert_eq!(next_sse_backoff(12), 30);
        assert_eq!(next_sse_backoff(30), 30);
    }
}

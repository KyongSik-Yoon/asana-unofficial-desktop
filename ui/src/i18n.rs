//! UI 문자열. 기본은 시스템 로캘(LANG/LC_ALL)이 ko 로 시작하면 한국어.
//! 한국어 문구는 Asana 웹의 한국어 표기를 따르려 했으며, 검수 때 실제 화면 문구로 맞춘다.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ko,
    En,
}

/// 지정한 환경 변수 값들에서 UI 언어를 결정한다.
/// 우선순위: `ASANA_UI_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG` (POSIX 로캘 순서).
/// `ko` 로 시작하면 한국어, 그 외에는 영어.
pub fn detect_from(
    asana_lang: Option<&str>,
    lc_all: Option<&str>,
    lc_messages: Option<&str>,
    lang: Option<&str>,
) -> Lang {
    fn pick(v: Option<&str>) -> Option<&str> {
        v.map(str::trim).filter(|s| !s.is_empty())
    }
    if let Some(v) = pick(asana_lang) {
        return if v.to_ascii_lowercase().starts_with("ko") { Lang::Ko } else { Lang::En };
    }
    let locale = pick(lc_all).or_else(|| pick(lc_messages)).or_else(|| pick(lang));
    match locale {
        Some(v) if v.to_ascii_lowercase().starts_with("ko") => Lang::Ko,
        _ => Lang::En,
    }
}

/// UI 언어를 감지한다. `ASANA_UI_LANG` 이 없으면 시스템 로캘(`LC_ALL` → `LC_MESSAGES` → `LANG`)을 따른다.
/// 테스트 빌드에서는 호스트 로캘(`LANG=ko_KR.UTF-8` 등)로 인해 영어 기준 UI 스냅샷/상호작용 테스트가 깨지지 않도록
/// `ASANA_UI_LANG` 이 없는 경우 영어를 기본값으로 둔다.
pub fn detect() -> Lang {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let asana_lang = env("ASANA_UI_LANG");
    if cfg!(test) {
        return detect_from(asana_lang.as_deref(), None, None, None);
    }
    detect_from(
        asana_lang.as_deref(),
        env("LC_ALL").as_deref(),
        env("LC_MESSAGES").as_deref(),
        env("LANG").as_deref(),
    )
}

pub struct S {
    pub home: &'static str,
    pub my_tasks: &'static str,
    pub inbox: &'static str,
    pub insights: &'static str,
    pub reporting: &'static str,
    pub portfolios: &'static str,
    pub goals: &'static str,
    pub projects: &'static str,
    pub teams: &'static str,
    pub invite: &'static str,
    pub create: &'static str,
    pub search: &'static str,
    pub list: &'static str,
    pub board: &'static str,
    pub calendar: &'static str,
    pub dashboard: &'static str,
    pub files: &'static str,
    pub overview: &'static str,
    pub timeline: &'static str,
    pub messages: &'static str,
    pub add_task: &'static str,
    pub add_task_row: &'static str,
    pub filter: &'static str,
    pub sort: &'static str,
    pub group: &'static str,
    pub options: &'static str,
    pub col_name: &'static str,
    pub col_due: &'static str,
    pub col_collab: &'static str,
    pub col_projects: &'static str,
    pub col_visibility: &'static str,
    pub col_assignee: &'static str,
    pub only_me: &'static str,
    pub in_project: &'static str,
    pub mark_complete: &'static str,
    pub completed: &'static str,
    pub assignee: &'static str,
    pub due_date: &'static str,
    pub dependencies: &'static str,
    pub add_dependencies: &'static str,
    pub fields: &'static str,
    pub description: &'static str,
    pub description_ph: &'static str,
    pub subtasks: &'static str,
    pub add_subtask: &'static str,
    pub comments: &'static str,
    pub all_activity: &'static str,
    pub add_comment: &'static str,
    pub collaborators: &'static str,
    pub no_assignee: &'static str,
    pub no_due: &'static str,
    pub today: &'static str,
    pub tomorrow: &'static str,
    pub yesterday: &'static str,
    pub weekdays: [&'static str; 7],
    pub activity: &'static str,
    pub archive: &'static str,
    pub inbox_empty: &'static str,
    pub upcoming: &'static str,
    pub overdue: &'static str,
    pub completed_tab: &'static str,
    pub open_in_browser: &'static str,
    pub not_available: &'static str,
    pub connecting: &'static str,
    pub new_tab: &'static str,
    pub created_task: &'static str,
    pub morning: &'static str,
    pub afternoon: &'static str,
    pub evening: &'static str,
    pub recents: &'static str,
    pub loading: &'static str,
    pub retry: &'static str,
    /// 시작 화면: 데몬(asanad)에 붙지 못했다
    pub daemon_unreachable: &'static str,
    /// 시작 화면: 데몬은 떴지만 Asana 에서 답을 받지 못했다(오프라인·서버 장애·시간 초과)
    pub server_unreachable: &'static str,
    /// 시작 화면: 그 밖의 실패
    pub connect_failed: &'static str,
    pub rich_notes_hint: &'static str,
    pub work: &'static str,
    pub starred: &'static str,
    pub knowledge: &'static str,
    pub share: &'static str,
    pub customize: &'static str,
    pub add_section: &'static str,
    pub bookmarks: &'static str,
    pub mentioned: &'static str,
    pub manage_notifications: &'static str,
    pub search_in: &'static str,
    pub see_parent: &'static str,
    pub task_deleted: &'static str,
    pub write_task_name: &'static str,
}

pub static KO: S = S {
    home: "홈",
    my_tasks: "내 작업",
    inbox: "수신함",
    insights: "인사이트",
    reporting: "보고",
    portfolios: "포트폴리오",
    goals: "목표",
    projects: "프로젝트",
    teams: "팀",
    invite: "팀원 초대",
    create: "생성",
    search: "검색",
    list: "목록",
    board: "보드",
    calendar: "캘린더",
    dashboard: "대시보드",
    files: "파일",
    overview: "개요",
    timeline: "타임라인",
    messages: "메시지",
    add_task: "작업 추가",
    add_task_row: "작업 추가...",
    filter: "필터",
    sort: "정렬",
    group: "그룹",
    options: "옵션",
    col_name: "이름",
    col_due: "마감일",
    col_collab: "협업자",
    col_projects: "프로젝트",
    col_visibility: "작업 공개 범위",
    col_assignee: "담당자",
    only_me: "나에게만 공개",
    in_project: "프로젝트 내 공개",
    mark_complete: "완료로 표시",
    completed: "완료됨",
    assignee: "담당자",
    due_date: "마감일",
    dependencies: "종속성",
    add_dependencies: "종속성 추가",
    fields: "필드",
    description: "설명",
    description_ph: "이 작업은 무엇에 관한 것인가요?",
    subtasks: "하위 작업",
    add_subtask: "하위 작업 추가",
    comments: "댓글",
    all_activity: "모든 활동",
    add_comment: "댓글 추가",
    collaborators: "협업자",
    no_assignee: "담당자 없음",
    no_due: "마감일 없음",
    today: "오늘",
    tomorrow: "내일",
    yesterday: "어제",
    weekdays: ["월요일", "화요일", "수요일", "목요일", "금요일", "토요일", "일요일"],
    activity: "활동",
    archive: "보관함",
    inbox_empty: "새 알림이 없습니다",
    upcoming: "예정",
    overdue: "기한 지남",
    completed_tab: "완료됨",
    open_in_browser: "브라우저에서 열기",
    not_available: "이 화면은 Asana 공개 API 로 제공되지 않아 브라우저에서 엽니다.",
    connecting: "Asana 에 연결하는 중...",
    new_tab: "새 탭",
    created_task: "작업이 생성되었습니다",
    morning: "좋은 아침입니다",
    afternoon: "좋은 오후입니다",
    evening: "좋은 저녁입니다",
    recents: "최근 항목",
    loading: "불러오는 중...",
    retry: "다시 시도",
    daemon_unreachable: "백그라운드 프로그램(asanad)에 연결하지 못했습니다. 설치되어 있는지 확인한 뒤 다시 시도하세요.",
    server_unreachable: "Asana 에서 응답을 받지 못했습니다. 인터넷 연결을 확인한 뒤 다시 시도하세요.",
    connect_failed: "연결하지 못했습니다.",
    rich_notes_hint: "표·이미지가 포함된 설명은 브라우저에서 편집합니다",
    work: "업무",
    starred: "즐겨찾기",
    knowledge: "지식",
    share: "공유",
    customize: "사용자 지정",
    add_section: "섹션 추가",
    bookmarks: "북마크",
    mentioned: "@멘션",
    manage_notifications: "알림 관리",
    search_in: "{} 검색",
    see_parent: "상위 작업 참조",
    task_deleted: "작업이 삭제되었습니다",
    write_task_name: "작업 이름 입력",
};

pub static EN: S = S {
    home: "Home",
    my_tasks: "My tasks",
    inbox: "Inbox",
    insights: "Insights",
    reporting: "Reporting",
    portfolios: "Portfolios",
    goals: "Goals",
    projects: "Projects",
    teams: "Teams",
    invite: "Invite teammates",
    create: "Create",
    search: "Search",
    list: "List",
    board: "Board",
    calendar: "Calendar",
    dashboard: "Dashboard",
    files: "Files",
    overview: "Overview",
    timeline: "Timeline",
    messages: "Messages",
    add_task: "Add task",
    add_task_row: "Add task...",
    filter: "Filter",
    sort: "Sort",
    group: "Group",
    options: "Options",
    col_name: "Name",
    col_due: "Due date",
    col_collab: "Collaborators",
    col_projects: "Projects",
    col_visibility: "Task visibility",
    col_assignee: "Assignee",
    only_me: "Only me",
    in_project: "Workspace",
    mark_complete: "Mark complete",
    completed: "Completed",
    assignee: "Assignee",
    due_date: "Due date",
    dependencies: "Dependencies",
    add_dependencies: "Add dependencies",
    fields: "Fields",
    description: "Description",
    description_ph: "What is this task about?",
    subtasks: "Subtasks",
    add_subtask: "Add subtask",
    comments: "Comments",
    all_activity: "All activity",
    add_comment: "Add a comment",
    collaborators: "Collaborators",
    no_assignee: "No assignee",
    no_due: "No due date",
    today: "Today",
    tomorrow: "Tomorrow",
    yesterday: "Yesterday",
    weekdays: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    activity: "Activity",
    archive: "Archive",
    inbox_empty: "You're all caught up",
    upcoming: "Upcoming",
    overdue: "Overdue",
    completed_tab: "Completed",
    open_in_browser: "Open in browser",
    not_available: "This view is not available through the public Asana API, so it opens in your browser.",
    connecting: "Connecting to Asana...",
    new_tab: "New tab",
    created_task: "Task created",
    morning: "Good morning",
    afternoon: "Good afternoon",
    evening: "Good evening",
    recents: "Recents",
    loading: "Loading...",
    retry: "Retry",
    daemon_unreachable: "Couldn't reach the background service (asanad). Check that it's installed, then retry.",
    server_unreachable: "Couldn't get a response from Asana. Check your internet connection, then try again.",
    connect_failed: "Couldn't connect.",
    rich_notes_hint: "Descriptions with tables or images are edited in the browser",
    work: "Work",
    starred: "Starred",
    knowledge: "Knowledge",
    share: "Share",
    customize: "Customize",
    add_section: "Add section",
    bookmarks: "Bookmarks",
    mentioned: "@Mentioned",
    manage_notifications: "Manage notifications",
    search_in: "Search {}",
    see_parent: "See parent",
    task_deleted: "Task deleted",
    write_task_name: "Write a task name",
};

pub fn strings(lang: Lang) -> &'static S {
    match lang {
        Lang::Ko => &KO,
        Lang::En => &EN,
    }
}

/// 영어 개수 표기의 단·복수("1 task" / "2 tasks"). 한국어는 수에 따라 바뀌지 않아 쓰지 않는다.
pub fn en_plural(n: usize, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 { one } else { many }
}

/// Asana 시스템 활동 문구(영어로만 온다)를 한국어로. 행위자 이름을 뺀 나머지("completed this task" 등)를 받는다.
/// 모르는 문구는 그대로 둔다.
pub fn activity(lang: Lang, rest: &str) -> String {
    if lang != Lang::Ko {
        return rest.to_string();
    }
    let r = rest.trim();
    let fixed = [
        ("completed this task", "이 작업을 완료했습니다"),
        ("marked this task incomplete", "이 작업을 미완료로 표시했습니다"),
        ("marked incomplete", "미완료로 표시했습니다"),
        ("created this task", "이 작업을 만들었습니다"),
        ("duplicated this task", "이 작업을 복제했습니다"),
        ("assigned to you", "나에게 배정했습니다"),
        ("unassigned this task", "배정을 해제했습니다"),
        ("removed the assignee", "담당자를 해제했습니다"),
        ("removed the due date", "마감일을 지웠습니다"),
        ("removed the start date", "시작일을 지웠습니다"),
        ("changed the due date", "마감일을 바꿨습니다"),
        ("changed the start date", "시작일을 바꿨습니다"),
        ("changed the description", "설명을 바꿨습니다"),
        ("added dependency", "종속성을 추가했습니다"),
        ("removed dependency", "종속성을 제거했습니다"),
        ("liked this task", "이 작업을 좋아합니다"),
        ("liked your comment", "내 댓글을 좋아합니다"),
        ("liked your task", "내 작업을 좋아합니다"),
        ("requested changes on this request", "변경을 요청했습니다"),
        ("approved this request", "승인했습니다"),
        ("rejected this request", "거절했습니다"),
        ("attached", "파일을 첨부했습니다"),
        ("reacted to your comment", "내 댓글에 반응했습니다"),
        ("completed this milestone", "이 마일스톤을 완료했습니다"),
        ("marked this task as a milestone", "이 작업을 마일스톤으로 표시했습니다"),
        ("marked this task as an approval", "이 작업을 승인으로 표시했습니다"),
        ("marked this task as a task", "이 작업을 일반 작업으로 바꿨습니다"),
        ("pinned a comment", "댓글을 고정했습니다"),
        ("unpinned a comment", "댓글 고정을 해제했습니다"),
    ];
    if let Some((_, k)) = fixed.iter().find(|(e, _)| *e == r) {
        return k.to_string();
    }
    let pat = |pre: &str, suf: &str| -> Option<String> { r.strip_prefix(pre).and_then(|x| x.strip_suffix(suf).or(Some(x)).filter(|_| suf.is_empty() || r.ends_with(suf))).map(|x| x.trim().to_string()) };
    if let Some(x) = pat("assigned this task to ", "").or_else(|| pat("assigned to ", "")) {
        return format!("{x} 님에게 배정했습니다");
    }
    if let Some(x) = pat("changed the due date to ", "") {
        return format!("마감일을 {x}(으)로 바꿨습니다");
    }
    if let Some(x) = pat("changed the due date from ", "")
        && let Some((a, b)) = x.split_once(" to ")
    {
        return format!("마감일을 {a}에서 {b}(으)로 바꿨습니다");
    }
    if let Some(x) = pat("changed the start date to ", "") {
        return format!("시작일을 {x}(으)로 바꿨습니다");
    }
    if let Some(x) = pat("changed the start date from ", "")
        && let Some((a, b)) = x.split_once(" to ")
    {
        return format!("시작일을 {a}에서 {b}(으)로 바꿨습니다");
    }
    if let Some(x) = pat("changed the name to ", "") {
        return format!("이름을 {x}(으)로 바꿨습니다");
    }
    if let Some(x) = pat("added subtask ", "") {
        return format!("하위 작업 {x} 을(를) 추가했습니다");
    }
    if let Some(x) = pat("added dependency on ", "").or_else(|| pat("added dependency ", "")) {
        return format!("종속성 {x} 을(를) 추가했습니다");
    }
    if let Some(x) = pat("removed dependency on ", "").or_else(|| pat("removed dependency ", "")) {
        return format!("종속성 {x} 을(를) 제거했습니다");
    }
    if let Some(x) = pat("added tag ", "") {
        return format!("태그 {x} 을(를) 추가했습니다");
    }
    if let Some(x) = pat("removed tag ", "") {
        return format!("태그 {x} 을(를) 제거했습니다");
    }
    if let Some(x) = pat("duplicated this task from ", "") {
        return format!("{x}에서 이 작업을 복제했습니다");
    }
    if let Some(x) = pat("added ", " as a collaborator") {
        return format!("{x} 님을 협업자로 추가했습니다");
    }
    if let Some(x) = pat("removed ", " as a collaborator") {
        return format!("{x} 님을 협업자에서 뺐습니다");
    }
    if let Some(x) = pat("removed this task from ", "") {
        return format!("{x}에서 이 작업을 뺐습니다");
    }
    if let Some(x) = pat("added this task to ", "").or_else(|| pat("added to ", "")) {
        return format!("{x}에 추가했습니다");
    }
    if let Some(x) = pat("attached ", "") {
        return format!("{x} 파일을 첨부했습니다");
    }
    // moved this task from "A" to "B" in P
    if let Some(x) = pat("moved this task from ", "")
        && let Some((from_to, project)) = x.rsplit_once(" in ")
        && let Some((a, b)) = from_to.split_once(" to ")
    {
        return format!("{project}에서 {a} → {b}(으)로 옮겼습니다");
    }
    // changed Field from "A" to "B"
    if let Some(x) = pat("changed ", "")
        && let Some((field, ab)) = x.split_once(" from ")
        && let Some((a, b)) = ab.split_once(" to ")
    {
        return format!("{field} 을(를) {a}에서 {b}(으)로 바꿨습니다");
    }
    rest.to_string()
}

#[cfg(test)]
mod activity_tests {
    use super::*;

    #[test]
    fn korean_activity_lines() {
        let ko = |s: &str| activity(Lang::Ko, s);
        assert_eq!(ko("completed this task"), "이 작업을 완료했습니다");
        assert_eq!(ko("assigned to Alvin"), "Alvin 님에게 배정했습니다");
        assert_eq!(ko("changed the due date to Nov 30"), "마감일을 Nov 30(으)로 바꿨습니다");
        assert_eq!(ko(r#"moved this task from "TODO" to "DONE" in Website Redesign"#), r#"Website Redesign에서 "TODO" → "DONE"(으)로 옮겼습니다"#);
        assert_eq!(ko("changed Issue from Open to Closed"), "Issue 을(를) Open에서 Closed(으)로 바꿨습니다");
        assert_eq!(ko("added Alex as a collaborator"), "Alex 님을 협업자로 추가했습니다");
        assert_eq!(ko("did something new"), "did something new", "unknown stays");
        assert_eq!(activity(Lang::En, "completed this task"), "completed this task");
        // 신규 활동 번역
        assert_eq!(ko("changed the start date"), "시작일을 바꿨습니다");
        assert_eq!(ko("changed the start date to Nov 10"), "시작일을 Nov 10(으)로 바꿨습니다");
        assert_eq!(ko("changed the start date from Nov 1 to Nov 10"), "시작일을 Nov 1에서 Nov 10(으)로 바꿨습니다");
        assert_eq!(ko("added dependency"), "종속성을 추가했습니다");
        assert_eq!(ko("added dependency on Spec"), "종속성 Spec 을(를) 추가했습니다");
        assert_eq!(ko("removed dependency"), "종속성을 제거했습니다");
        assert_eq!(ko("removed dependency on Spec"), "종속성 Spec 을(를) 제거했습니다");
        assert_eq!(ko("added tag Urgent"), "태그 Urgent 을(를) 추가했습니다");
        assert_eq!(ko("removed tag Urgent"), "태그 Urgent 을(를) 제거했습니다");
        assert_eq!(ko("duplicated this task"), "이 작업을 복제했습니다");
        assert_eq!(ko("duplicated this task from Template"), "Template에서 이 작업을 복제했습니다");
    }

    #[test]
    fn locale_detection_priority() {
        assert_eq!(detect_from(Some("ko"), None, None, Some("en_US.UTF-8")), Lang::Ko);
        assert_eq!(detect_from(Some("en"), Some("ko_KR.UTF-8"), None, Some("ko_KR.UTF-8")), Lang::En);
        assert_eq!(detect_from(None, Some("ko_KR.UTF-8"), Some("en_US.UTF-8"), Some("en_US.UTF-8")), Lang::Ko);
        assert_eq!(detect_from(None, Some("C"), Some("ko_KR.UTF-8"), Some("ko_KR.UTF-8")), Lang::En);
        assert_eq!(detect_from(None, None, Some("ko_KR.UTF-8"), Some("en_US.UTF-8")), Lang::Ko);
        assert_eq!(detect_from(None, None, None, Some("ko_KR.UTF-8")), Lang::Ko);
        assert_eq!(detect_from(None, None, None, Some("en_US.UTF-8")), Lang::En);
        assert_eq!(detect_from(None, None, None, None), Lang::En);
    }
}

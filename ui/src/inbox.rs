//! 수신함 보기(웹 실측): Filter(빠른 필터) · Sort · Density · ⋯, @Mentioned 탭, 작업별 그룹화 + 멀티 태스크 묶음 + 좁은 창 반응형 툴바.

use crate::icons::Icon;
use crate::ipc::Notification;
use crate::theme::{self, ty};
use crate::widgets::{self, t};
use crate::{App, Message};
use iced::widget::{button, column, container, row, space};
use iced::{Alignment, Background, Border, Element, Length, Padding};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    Mentioned,
    AssignedToMe,
    AssignedByMe,
    Unread,
    ForMe,
    From(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Filter,
    Sort,
    Density,
    More,
}

#[derive(Debug, Clone, Default)]
pub struct View {
    pub filters: Vec<Filter>,
    pub oldest: bool,
    pub compact: bool,
    /// ⋯ "Expand notifications": 댓글 본문을 자르지 않는다
    pub expand: bool,
    /// @Mentioned 탭
    pub mentioned_tab: bool,
    /// 이 PC 탭: Some(1) Bookmarks, Some(2) Archive
    pub local_tab: Option<u8>,
    pub menu: Option<Menu>,
}

/// 화면 카드 한 장: 대댓글 스레드(CommentEnvelope)·프로젝트 작업 추가 번들(TaskAddedToPot)·일반 작업 카드(TaskInboxThread)를 표현한다.
pub struct InboxCard<'a> {
    pub head: &'a Notification,
    pub count: usize,
    pub unread_count: usize,
    /// 이 카드에 묶인 읽지 않은 알림 GID 목록(번들 일괄 읽음 처리용)
    pub unread_gids: Vec<&'a str>,
    /// 카드에 묶인 읽지 않은 댓글 수(웹 "N new comments" 배지용)
    pub unread_comment_count: usize,
    /// 같은 프로젝트에 추가된 작업들("added_to_project", 중복 작업 제외)
    pub bundle: Vec<&'a Notification>,
    /// 같은 댓글 스레드(대댓글 + 스레드 내 반응 + 루트 댓글)에 속한 알림들(최신순)
    pub thread: Vec<&'a Notification>,
}

fn is_reaction(n: &Notification) -> bool {
    n.story_resource_subtype == "story_reaction_added" || n.story_resource_subtype == "comment_liked"
}

pub fn is_mention(n: &Notification, me: &str) -> bool {
    if n.story_resource_subtype.contains("mention") {
        return true;
    }
    if !me.is_empty() && n.story_html_text.contains(&format!("data-asana-gid=\"{me}\"")) {
        return true;
    }
    false
}

fn is_assign(n: &Notification) -> bool {
    n.story_resource_subtype == "assigned"
}

fn passes(f: &Filter, n: &Notification, me: &str) -> bool {
    let by = n.created_by.as_ref().map(|u| u.gid.as_str()).unwrap_or("");
    match f {
        Filter::Mentioned => is_mention(n, me),
        Filter::AssignedToMe => is_assign(n) && by != me,
        Filter::AssignedByMe => is_assign(n) && by == me,
        Filter::Unread => !n.is_read,
        Filter::ForMe => is_mention(n, me) || is_assign(n),
        Filter::From(g) => by == g,
    }
}

/// 보일 알림(테스트용 단순 목록)
#[cfg(test)]
pub fn visible<'a>(v: &View, items: &'a [Notification], me: &str) -> Vec<&'a Notification> {
    visible_local(v, items, me, &crate::localstore::Local::default())
}

/// 보관한 알림은 Activity 에서 빼고 Archive 탭에, 북마크는 Bookmarks 탭에(이 PC 에만 저장)
#[cfg(test)]
pub fn visible_local<'a>(v: &View, items: &'a [Notification], me: &str, local: &crate::localstore::Local) -> Vec<&'a Notification> {
    visible_cards(v, items, me, local).into_iter().map(|c| c.head).collect()
}

/// 웹과 같은 3종 카드 그룹화(실측 기준):
/// 1) 대댓글이 실제로 존재하는 스레드(`CommentEnvelopeInboxThread`): 대댓글(`anchor_gid != task_gid`)과
///    그 스레드 안의 댓글에 달린 반응 알림(`story_target_anchor_gid`), 그리고 해당 스레드의 루트 댓글 알림을 한 카드로 묶음
/// 2) 같은 프로젝트의 `added_to_project` 알림(`TaskAddedToPotInboxThread`): 날짜·연속 여부와 무관하게 프로젝트 단위로 번들링
/// 3) 그 외 모든 알림(대댓글 없는 최상위 댓글, 최상위 댓글 반응, 완료·배정·상태변경·좋아요 등)은 작업당 1장(`TaskInboxThread`)으로 통합
pub fn visible_cards<'a>(v: &View, items: &'a [Notification], me: &str, local: &crate::localstore::Local) -> Vec<InboxCard<'a>> {
    let filtered: Vec<&Notification> = items
        .iter()
        .filter(|n| match v.local_tab {
            Some(1) => local.bookmarks.contains(&n.gid),
            Some(2) => local.archived.contains(&n.gid),
            _ => !local.archived.contains(&n.gid),
        })
        .filter(|n| !v.mentioned_tab || is_mention(n, me))
        .filter(|n| v.filters.iter().all(|f| passes(f, n, me)))
        .collect();

    // 1패스: 대댓글 또는 대댓글 대상 반응이 존재하는 활성 스레드(task_gid, root_comment_gid) 수집
    let mut active_threads: std::collections::HashSet<(&str, &str)> = std::collections::HashSet::new();
    for n in &filtered {
        let Some(o) = n.work_objects.first() else { continue };
        let task_gid = o.gid.as_str();
        if n.story_resource_subtype == "comment_added" {
            if let Some(a) = n.story_anchor_gid.as_deref().filter(|s| !s.is_empty() && *s != task_gid) {
                active_threads.insert((task_gid, a));
            }
        } else if is_reaction(n)
            && let Some(a) = n.story_target_anchor_gid.as_deref().filter(|s| !s.is_empty() && *s != task_gid)
        {
            active_threads.insert((task_gid, a));
        }
    }

    let mut by_key: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut cards: Vec<InboxCard<'a>> = Vec::new();
    for n in filtered {
        let unread_comment = usize::from(!n.is_read && n.story_resource_subtype == "comment_added");
        if let Some(o) = n.work_objects.first() {
            let task_gid = o.gid.as_str();

            // 같은 프로젝트의 added_to_project 알림은 날짜·연속 여부와 무관하게 프로젝트 번들로 통합
            if n.story_resource_subtype == "added_to_project"
                && let Some(proj) = n.project.as_ref().filter(|p| !p.gid.is_empty() || !p.name.is_empty())
            {
                let pid = if !proj.gid.is_empty() { proj.gid.as_str() } else { proj.name.as_str() };
                let key = format!("pot:{pid}");
                if let Some(&idx) = by_key.get(&key) {
                    cards[idx].count += 1;
                    if !n.is_read {
                        cards[idx].unread_count += 1;
                        cards[idx].unread_gids.push(n.gid.as_str());
                    }
                    if let Some(existing) = cards[idx]
                        .bundle
                        .iter_mut()
                        .find(|b| b.work_objects.first().map(|x| x.gid.as_str()) == Some(task_gid))
                    {
                        if existing.is_read && !n.is_read {
                            *existing = n;
                        }
                    } else {
                        cards[idx].bundle.push(n);
                    }
                    continue;
                }
                by_key.insert(key, cards.len());
                cards.push(InboxCard {
                    head: n,
                    count: 1,
                    unread_count: usize::from(!n.is_read),
                    unread_gids: if !n.is_read { vec![n.gid.as_str()] } else { Vec::new() },
                    unread_comment_count: 0,
                    bundle: vec![n],
                    thread: Vec::new(),
                });
                continue;
            }

            let (key, is_thread) = if n.story_resource_subtype == "comment_added" {
                let anchor = n.story_anchor_gid.as_deref().filter(|s| !s.is_empty() && *s != task_gid);
                let comment_gid = n.story_comment_gid.as_deref().filter(|s| !s.is_empty());
                if let Some(a) = anchor {
                    (format!("thread:{task_gid}:{a}"), true)
                } else if let Some(cg) = comment_gid.filter(|cg| active_threads.contains(&(task_gid, *cg))) {
                    (format!("thread:{task_gid}:{cg}"), true)
                } else {
                    (format!("task:{task_gid}"), false)
                }
            } else if is_reaction(n) {
                let target_anchor = n.story_target_anchor_gid.as_deref().filter(|s| !s.is_empty() && *s != task_gid);
                let target_comment = n.story_target_comment_gid.as_deref().filter(|s| !s.is_empty());
                if let Some(a) = target_anchor {
                    (format!("thread:{task_gid}:{a}"), true)
                } else if let Some(cg) = target_comment.filter(|cg| active_threads.contains(&(task_gid, *cg))) {
                    (format!("thread:{task_gid}:{cg}"), true)
                } else {
                    (format!("task:{task_gid}"), false)
                }
            } else {
                (format!("task:{task_gid}"), false)
            };

            if let Some(&idx) = by_key.get(&key) {
                cards[idx].count += 1;
                if !n.is_read {
                    cards[idx].unread_count += 1;
                    cards[idx].unread_gids.push(n.gid.as_str());
                }
                cards[idx].unread_comment_count += unread_comment;
                if is_thread {
                    cards[idx].thread.push(n);
                }
                continue;
            }
            by_key.insert(key, cards.len());
            cards.push(InboxCard {
                head: n,
                count: 1,
                unread_count: usize::from(!n.is_read),
                unread_gids: if !n.is_read { vec![n.gid.as_str()] } else { Vec::new() },
                unread_comment_count: unread_comment,
                bundle: vec![n],
                thread: if is_thread { vec![n] } else { Vec::new() },
            });
            continue;
        }
        cards.push(InboxCard {
            head: n,
            count: 1,
            unread_count: usize::from(!n.is_read),
            unread_gids: if !n.is_read { vec![n.gid.as_str()] } else { Vec::new() },
            unread_comment_count: unread_comment,
            bundle: vec![n],
            thread: Vec::new(),
        });
    }
    if v.oldest {
        cards.reverse();
    }
    cards
}

/// 자주 보낸 사람 셋(웹 "From …" 칩)
fn top_senders(items: &[Notification], me: &str) -> Vec<(String, String, Option<String>)> {
    let mut count: Vec<(String, String, Option<String>, usize)> = Vec::new();
    for n in items {
        let Some(u) = n.created_by.as_ref().filter(|u| u.gid != me) else { continue };
        match count.iter_mut().find(|c| c.0 == u.gid) {
            Some(c) => c.3 += 1,
            None => count.push((u.gid.clone(), u.name.clone(), u.photo.clone(), 1)),
        }
    }
    count.sort_by_key(|c| std::cmp::Reverse(c.3));
    count.into_iter().take(3).map(|(g, n, p, _)| (g, n, p)).collect()
}

fn l(ko: bool, en: &'static str, k: &'static str) -> &'static str {
    if ko { k } else { en }
}

fn item<'a>(app: &'a App, label: &'a str, checked: bool, msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    button(
        row![container(if checked { Element::from(Icon::Check.view(12.0, pal.text)) } else { space().width(12).into() }).width(Length::Fixed(14.0)), t(label, ty::BODY, pal.text, theme::regular())]
            .spacing(8)
            .align_y(Alignment::Center)
            .height(Length::Fill),
    )
    .on_press(msg)
    .width(Length::Fill)
    .height(Length::Fixed(36.0))
    .padding([0, 10])
    .style(widgets::ghost_style(pal, 6.0, pal.text))
    .into()
}

fn card<'a>(app: &'a App, content: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    container(content).width(Length::Fixed(width)).style(widgets::menu_style(app.pal)).into()
}

fn chip<'a>(app: &'a App, avatar: Option<Element<'a, Message>>, icon: Icon, label: String, on: bool, msg: Message) -> Element<'a, Message> {
    let pal = app.pal;
    let fg = if on { pal.primary_text } else { pal.text };
    let lead: Element<Message> = match avatar {
        Some(a) => a,
        None => (if on { Icon::Check } else { icon }).view(12.0, if on { pal.primary_text } else { pal.icon }).into(),
    };
    button(row![lead, t(label, ty::SMALL, fg, theme::regular())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
        .on_press(msg)
        .height(Length::Fixed(28.0))
        .padding([0, 10])
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if on {
                pal.selected_bg
            } else if matches!(st, button::Status::Hovered) {
                pal.bg_hover
            } else {
                pal.bg
            })),
            border: Border { radius: 14.0.into(), width: if on { 0.0 } else { 1.0 }, color: pal.border_strong },
            ..Default::default()
        })
        .into()
}

fn filter_panel<'a>(app: &'a App, items: &'a [Notification]) -> Element<'a, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let v = &app.inbox_view;
    let me = app.me.as_ref().map(|m| m.gid.as_str()).unwrap_or("");
    let on = |f: &Filter| v.filters.contains(f);
    let mut quick = iced::widget::Row::new().spacing(8);
    for (f, icon, en, k) in [
        (Filter::Mentioned, Icon::At, "Mentioned", "멘션됨"),
        (Filter::AssignedToMe, Icon::Person, "Assigned to me", "나에게 배정"),
        (Filter::AssignedByMe, Icon::Person, "Assigned by me", "내가 배정"),
        (Filter::Unread, Icon::Bell, "Unread only", "읽지 않음만"),
        (Filter::ForMe, Icon::Person, "For me", "나를 위한"),
    ] {
        let o = on(&f);
        quick = quick.push(chip(app, None, icon, l(ko, en, k).to_string(), o, Message::InboxFilter(f)));
    }
    for (g, name, photo) in top_senders(items, me) {
        let f = Filter::From(g.clone());
        let o = on(&f);
        let first = name.split_whitespace().next().unwrap_or(&name).to_string();
        quick = quick.push(chip(app, Some(app.avatar(&g, &name, photo.as_deref(), 18.0)), Icon::Person, if ko { format!("{first} 님이 보냄") } else { format!("From {first}") }, o, Message::InboxFilter(f)));
    }
    let head = row![
        t(l(ko, "Filters", "필터"), ty::LARGE, pal.text, theme::regular()),
        space::horizontal(),
        button(t(l(ko, "Clear", "지우기"), ty::BODY, pal.text_weak, theme::regular())).on_press(Message::InboxClearFilters).padding([4, 8]).style(widgets::ghost_style(pal, 6.0, pal.text_weak)),
    ]
    .align_y(Alignment::Center);
    card(
        app,
        column![head, t(l(ko, "Quick filters", "빠른 필터"), ty::SMALL, pal.text_weak, theme::regular()), quick.wrap()]
            .spacing(10)
            .padding(Padding { top: 16.0, bottom: 16.0, left: 20.0, right: 16.0 })
            .into(),
        460.0,
    )
}

pub fn toolbar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let v = &app.inbox_view;
    let items: &[Notification] = app.inbox.as_deref().unwrap_or(&[]);
    let open = |m: Menu| Message::InboxMenu(if v.menu == Some(m) { None } else { Some(m) });
    // 좁은 수신함 열(태스크 패널이 열려 있고 남은 폭이 좁을 때)에서는 웹처럼 Sort/Density 를 아이콘으로 축약
    let side = if app.sidebar_open { crate::shell::panel_w(app) } else { 0.0 };
    let pane = if app.tab().pane.is_some() { crate::shell::pane_w(app) } else { 0.0 };
    let narrow = (app.width - side - pane) < 560.0;

    let tool = |icon: Icon, label: Option<String>, active: bool, msg: Message| -> Element<'_, Message> {
        let fg = if active { pal.primary_text } else { pal.text_weak };
        let mut r = row![icon.view(12.0, fg)].spacing(4).align_y(Alignment::Center).height(Length::Fill);
        if let Some(lbl) = label {
            r = r.push(t(lbl, ty::SMALL, fg, theme::regular()));
        }
        button(r)
            .on_press(msg)
            .height(Length::Fixed(28.0))
            .padding([0, if narrow { 6 } else { 8 }])
            .style(widgets::ghost_style(pal, 6.0, fg))
            .into()
    };
    let n = v.filters.len();
    let filter_label = if n > 0 { if ko { format!("필터: {n}") } else { format!("Filters: {n}") } } else { l(ko, "Filter", "필터").to_string() };
    let filter = crate::popover::popover(tool(Icon::Filter, Some(filter_label), n > 0, open(Menu::Filter)), (v.menu == Some(Menu::Filter)).then(|| filter_panel(app, items)), Message::InboxMenu(None));
    let sort_label = (!narrow).then(|| (if v.oldest { l(ko, "Sort: Oldest", "정렬: 오래된 순") } else { l(ko, "Sort: Newest", "정렬: 최신순") }).to_string());
    let sort = crate::popover::popover(
        tool(Icon::Sort, sort_label, v.oldest, open(Menu::Sort)),
        (v.menu == Some(Menu::Sort)).then(|| card(app, column![item(app, l(ko, "Newest", "최신순"), !v.oldest, Message::InboxSort(false)), item(app, l(ko, "Oldest", "오래된 순"), v.oldest, Message::InboxSort(true))].padding(4).into(), 200.0)),
        Message::InboxMenu(None),
    );
    let density_label = (!narrow).then(|| (if v.compact { l(ko, "Density: Compact", "밀도: 간단히") } else { l(ko, "Density: Detailed", "밀도: 자세히") }).to_string());
    let density = crate::popover::popover(
        tool(Icon::List, density_label, v.compact, open(Menu::Density)),
        (v.menu == Some(Menu::Density)).then(|| card(app, column![item(app, l(ko, "Detailed", "자세히"), !v.compact, Message::InboxDensity(false)), item(app, l(ko, "Compact", "간단히"), v.compact, Message::InboxDensity(true))].padding(4).into(), 200.0)),
        Message::InboxMenu(None),
    );
    let more_menu = (v.menu == Some(Menu::More)).then(|| {
        card(
            app,
            column![
                item(app, l(ko, "Inbox AI summary", "수신함 AI 요약"), false, Message::OpenUrl("https://app.asana.com/0/inbox".into())),
                item(app, l(ko, "Expand notifications", "알림 펼치기"), v.expand, Message::InboxExpand(!v.expand)),
                item(app, l(ko, "Archive all", "모두 보관"), false, Message::OpenUrl("https://app.asana.com/0/inbox".into())),
            ]
            .padding(4)
            .into(),
            240.0,
        )
    });
    let more_btn = widgets::icon_button(pal, Icon::More, 16.0, 28.0, open(Menu::More));
    let more_anchor: Element<Message> = if v.menu == Some(Menu::More) {
        more_btn
    } else {
        widgets::tip_top(pal, more_btn, l(ko, "More actions", "더보기"))
    };
    let more = crate::popover::popover(more_anchor, more_menu, Message::InboxMenu(None));
    let hpad = if narrow { 12.0 } else { 24.0 };
    column![
        row![filter, sort, density, space::horizontal(), more].spacing(4).align_y(Alignment::Center).padding(Padding { top: 10.0, bottom: 10.0, left: hpad, right: hpad }),
        widgets::divider(pal.border),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{UserRef, WorkObject};

    fn n(gid: &str, task: &str, sub: &str, by: &str, read: bool) -> Notification {
        Notification {
            gid: gid.into(),
            story_resource_subtype: sub.into(),
            is_read: read,
            created_by: Some(UserRef { gid: by.into(), name: by.into(), photo: None }),
            work_objects: vec![WorkObject { gid: task.into(), resource_type: "task".into(), ..Default::default() }],
            ..Default::default()
        }
    }

    #[test]
    fn groups_by_task_filters_and_sorts() {
        let items = vec![n("1", "A", "comment_added", "u1", false), n("2", "A", "assigned", "u2", true), n("3", "B", "at_mention", "u1", true)];
        let ids = |v: &View| visible(v, &items, "me").iter().map(|x| x.gid.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&View::default()), ["1", "3"], "one card per task, newest kept");
        assert_eq!(ids(&View { filters: vec![Filter::Unread], ..Default::default() }), ["1"]);
        assert_eq!(ids(&View { mentioned_tab: true, ..Default::default() }), ["3"]);
        assert_eq!(ids(&View { filters: vec![Filter::From("u2".into())], ..Default::default() }), ["2"]);
        assert_eq!(ids(&View { oldest: true, ..Default::default() }), ["3", "1"]);
        assert_eq!(top_senders(&items, "me")[0].0, "u1");
    }

    #[test]
    fn detects_html_mention_inside_comment() {
        let mut x = n("1", "A", "comment_added", "u1", false);
        x.story_html_text = r#"<body><a data-asana-gid="me" data-asana-type="user">@Me</a> hi</body>"#.into();
        assert!(is_mention(&x, "me"));
    }

    #[test]
    fn groups_web_like_threads_reactions_and_project_bundles() {
        // 1) 스레드(cm1): 루트 댓글 + 대댓글 + 대댓글에 달린 반응 → 하나의 스레드 카드로 통합
        let mut parent = n("c1", "A", "comment_added", "u1", true);
        parent.story_gid = Some("s1".into());
        parent.story_comment_gid = Some("cm1".into());
        parent.story_anchor_gid = Some("A".into());

        let mut reply = n("c2", "A", "comment_added", "u2", false);
        reply.story_gid = Some("s2".into());
        reply.story_comment_gid = Some("cm2".into());
        reply.story_anchor_gid = Some("cm1".into());

        let mut thread_react = n("r_th", "A", "story_reaction_added", "u1", false);
        thread_react.story_gid = Some("sr_th".into());
        thread_react.story_target_anchor_gid = Some("cm1".into());

        // 2) 대댓글 없는 최상위 댓글 + 최상위 댓글 반응 + 완료 → 하나의 TaskInboxThread 카드로 통합
        let mut other_comment = n("c3", "A", "comment_added", "u3", false);
        other_comment.story_gid = Some("s3".into());
        other_comment.story_comment_gid = Some("cm3".into());
        other_comment.story_anchor_gid = Some("A".into());

        let mut top_react = n("r_top", "A", "story_reaction_added", "u2", false);
        top_react.story_gid = Some("sr_top".into());
        top_react.story_target_anchor_gid = Some("A".into());

        let complete = n("done", "A", "marked_complete", "u3", true);

        // 3) 같은 프로젝트 added_to_project 비연속·다일 알림 → 하나의 번들 카드
        let proj = crate::ipc::ProjectRef { gid: "p1".into(), name: "APM".into(), color: None, icon: None };
        let mut pot1 = n("pot1", "B", "added_to_project", "u1", true);
        pot1.created_at = "2026-12-02T05:00:00Z".into();
        pot1.project = Some(proj.clone());
        let mut pot2 = n("pot2", "C", "added_to_project", "u1", true);
        pot2.created_at = "2026-11-28T05:00:00Z".into();
        pot2.project = Some(proj);

        // 최신순 입력
        let items = vec![thread_react, complete, pot1, top_react, other_comment, reply, pot2, parent];
        let cards = visible_cards(&View::default(), &items, "me", &crate::localstore::Local::default());
        assert_eq!(cards.len(), 3, "thread card + task card + project bundle card");
        assert_eq!(cards[0].head.gid, "r_th");
        assert_eq!(cards[0].thread.len(), 3, "thread card absorbs reaction + reply + root");
        assert_eq!(cards[1].head.gid, "done");
        assert_eq!(cards[1].count, 3, "task card merges complete + top reaction + standalone comment");
        assert_eq!(cards[1].unread_comment_count, 1, "counts unread standalone comments");
        assert_eq!(cards[2].head.gid, "pot1");
        assert_eq!(cards[2].bundle.len(), 2, "non-adjacent cross-day added_to_project bundled by project");
    }

    #[test]
    fn project_bundle_tracks_unread_and_prefers_unread_on_duplicate_task() {
        let proj = crate::ipc::ProjectRef { gid: "p1".into(), name: "AI".into(), color: None, icon: None };
        let mut t1_read = n("n1", "T1", "added_to_project", "u1", true);
        t1_read.project = Some(proj.clone());
        let mut t2_unread = n("n2", "T2", "added_to_project", "u2", false);
        t2_unread.project = Some(proj.clone());
        let mut t1_unread_older = n("n3", "T1", "added_to_project", "u1", false);
        t1_unread_older.project = Some(proj);

        let items = vec![t1_read, t2_unread, t1_unread_older];
        let cards = visible_cards(&View::default(), &items, "me", &crate::localstore::Local::default());
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].unread_count, 2);
        assert_eq!(cards[0].unread_gids, vec!["n2", "n3"]);
        assert_eq!(cards[0].bundle.len(), 2);
        assert!(!cards[0].bundle[0].is_read, "duplicate task keeps unread notification");
        assert!(!cards[0].bundle[1].is_read);
    }
}

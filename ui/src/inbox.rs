//! 수신함 보기(웹 실측 2026-11-24): Filter(빠른 필터) · Sort · Density · ⋯, @Mentioned 탭, 작업별로 한 카드.
//! 받아 둔 알림 위에서만 계산한다(Asana 추가 호출 없음).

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

fn is_mention(n: &Notification) -> bool {
    n.story_resource_subtype.contains("mention")
}

fn is_assign(n: &Notification) -> bool {
    n.story_resource_subtype == "assigned"
}

fn passes(f: &Filter, n: &Notification, me: &str) -> bool {
    let by = n.created_by.as_ref().map(|u| u.gid.as_str()).unwrap_or("");
    match f {
        Filter::Mentioned => is_mention(n),
        Filter::AssignedToMe => is_assign(n) && by != me,
        Filter::AssignedByMe => is_assign(n) && by == me,
        Filter::Unread => !n.is_read,
        Filter::ForMe => is_mention(n) || is_assign(n),
        Filter::From(g) => by == g,
    }
}

/// 보일 알림: 필터 → 작업별 최신 하나(웹은 같은 작업의 알림을 한 카드로) → 정렬
#[cfg(test)]
pub fn visible<'a>(v: &View, items: &'a [Notification], me: &str) -> Vec<&'a Notification> {
    visible_local(v, items, me, &crate::localstore::Local::default())
}

/// 보관한 알림은 Activity 에서 빼고 Archive 탭에, 북마크는 Bookmarks 탭에(이 PC 에만 저장)
pub fn visible_local<'a>(v: &View, items: &'a [Notification], me: &str, local: &crate::localstore::Local) -> Vec<&'a Notification> {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<&Notification> = items
        .iter()
        .filter(|n| match v.local_tab {
            Some(1) => local.bookmarks.contains(&n.gid),
            Some(2) => local.archived.contains(&n.gid),
            _ => !local.archived.contains(&n.gid),
        })
        .filter(|n| !v.mentioned_tab || is_mention(n))
        .filter(|n| v.filters.iter().all(|f| passes(f, n, me)))
        .filter(|n| match n.work_objects.first() {
            Some(o) => seen.insert(o.gid.clone()),
            None => true,
        })
        .collect();
    if v.oldest {
        out.reverse();
    }
    out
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
        560.0,
    )
}

pub fn toolbar(app: &App) -> Element<'_, Message> {
    let pal = app.pal;
    let ko = app.lang == crate::i18n::Lang::Ko;
    let v = &app.inbox_view;
    let items: &[Notification] = app.inbox.as_deref().unwrap_or(&[]);
    let open = |m: Menu| Message::InboxMenu(if v.menu == Some(m) { None } else { Some(m) });
    let tool = |icon: Icon, label: String, active: bool, msg: Message| -> Element<'_, Message> {
        let fg = if active { pal.primary_text } else { pal.text_weak };
        button(row![icon.view(12.0, fg), t(label, ty::SMALL, fg, theme::regular())].spacing(4).align_y(Alignment::Center).height(Length::Fill))
            .on_press(msg)
            .height(Length::Fixed(28.0))
            .padding([0, 8])
            .style(widgets::ghost_style(pal, 6.0, fg))
            .into()
    };
    let n = v.filters.len();
    let filter_label = if n > 0 { if ko { format!("필터: {n}") } else { format!("Filters: {n}") } } else { l(ko, "Filter", "필터").to_string() };
    let filter = crate::popover::popover(tool(Icon::Filter, filter_label, n > 0, open(Menu::Filter)), (v.menu == Some(Menu::Filter)).then(|| filter_panel(app, items)), Message::InboxMenu(None));
    let sort_label = if v.oldest { l(ko, "Sort: Oldest", "정렬: 오래된 순") } else { l(ko, "Sort: Newest", "정렬: 최신순") };
    let sort = crate::popover::popover(
        tool(Icon::Sort, sort_label.to_string(), false, open(Menu::Sort)),
        (v.menu == Some(Menu::Sort)).then(|| card(app, column![item(app, l(ko, "Newest", "최신순"), !v.oldest, Message::InboxSort(false)), item(app, l(ko, "Oldest", "오래된 순"), v.oldest, Message::InboxSort(true))].padding(4).into(), 200.0)),
        Message::InboxMenu(None),
    );
    let density_label = if v.compact { l(ko, "Density: Compact", "밀도: 간단히") } else { l(ko, "Density: Detailed", "밀도: 자세히") };
    let density = crate::popover::popover(
        tool(Icon::List, density_label.to_string(), false, open(Menu::Density)),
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
    let more = crate::popover::popover(widgets::icon_button(pal, Icon::More, 16.0, 28.0, open(Menu::More)), more_menu, Message::InboxMenu(None));
    column![
        row![filter, sort, density, space::horizontal(), more].spacing(4).align_y(Alignment::Center).padding(Padding { top: 14.0, bottom: 14.0, left: 24.0, right: 24.0 }),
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
}

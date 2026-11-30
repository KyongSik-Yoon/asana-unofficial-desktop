//! Freedesktop D-Bus(`org.freedesktop.Notifications`) 기반 데스크톱 알림.
//! `default` 액션을 등록하고 `ActionInvoked` 시그널을 구독해 알림 클릭 시 앱 창을 포커스하고
//! 해당 작업(또는 프로젝트·수신함)으로 이동한다. 폴링/자식 프로세스 상주 없이 유휴 작업 0을 유지한다.

use crate::{APP, Message, i18n, ipc};
use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, StreamExt};
use std::collections::{HashMap, VecDeque};
use tokio::sync::mpsc as tokio_mpsc;
use zbus::zvariant::Value;

const APP_ICON: &str = "asana-ui";
const DESKTOP_ENTRY: &str = "asana-ui";
const MAX_PENDING: usize = 128;

/// 데스크톱 알림 클릭 시 앱 안에서 수행할 동작.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Task { task_gid: String, story_gid: Option<String> },
    Project { gid: String, name: String },
    Inbox,
}

/// D-Bus 알림 서비스로 전달할 발송 요청.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub title: String,
    pub body: String,
    pub open_label: String,
    pub action: Action,
}

/// iced `Message`에 실을 수 있는 알림 발송 핸들.
#[derive(Clone)]
pub struct Handle(tokio_mpsc::UnboundedSender<Request>);

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("notify::Handle")
    }
}

impl Handle {
    pub fn send(&self, req: Request) -> Result<(), Box<Request>> {
        self.0.send(req).map_err(|e| Box::new(e.0))
    }
}

/// 새 수신함 알림 목록을 데스크톱 알림 요청으로 변환한다.
/// 셋까지는 하나씩, 그보다 많으면 묶어서 한 건(수신함 열기)으로 보낸다.
pub fn build_requests(fresh: &[&ipc::Notification], lang: i18n::Lang) -> Vec<Request> {
    if fresh.is_empty() {
        return Vec::new();
    }
    let ko = lang == i18n::Lang::Ko;
    let open_label = if ko { "열기" } else { "Open" }.to_string();
    if fresh.len() > 3 {
        let body = if ko { format!("새 알림 {}개", fresh.len()) } else { format!("{} new notifications", fresh.len()) };
        return vec![Request {
            title: APP.into(),
            body,
            open_label,
            action: Action::Inbox,
        }];
    }
    fresh
        .iter()
        .map(|n| {
            let obj = n.work_objects.first();
            let title = obj
                .map(|o| o.name.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(APP)
                .to_string();
            let who = n.created_by.as_ref().map(|u| u.name.as_str()).unwrap_or("");
            let what = i18n::activity(lang, n.story_text.strip_prefix(who).unwrap_or(&n.story_text).trim());
            let body: String = format!("{who} {what}").trim().chars().take(200).collect();
            let action = match obj.filter(|o| !o.gid.is_empty()) {
                Some(o) if o.resource_type.is_empty() || o.resource_type == "task" => Action::Task {
                    task_gid: o.gid.clone(),
                    story_gid: n.story_gid.clone().filter(|s| !s.is_empty()),
                },
                Some(o) if o.resource_type == "project" => Action::Project {
                    gid: o.gid.clone(),
                    name: o.name.clone(),
                },
                _ => Action::Inbox,
            };
            Request {
                title,
                body,
                open_label: open_label.clone(),
                action,
            }
        })
        .collect()
}

/// D-Bus 연결이 없거나 실패했을 때의 단발 폴백(`notify-send`).
pub fn fallback_notify_send(title: &str, body: &str) {
    let _ = std::process::Command::new("notify-send")
        .args(["-a", APP, "-i", APP_ICON, "-h", &format!("string:desktop-entry:{DESKTOP_ENTRY}"), "--", title, body])
        .spawn();
}

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;

    #[zbus(signal)]
    fn action_invoked(&self, id: u32, action_key: String) -> zbus::Result<()>;
}

/// Freedesktop D-Bus 알림 세션에 연결해 발송 핸들을 내보내고 클릭(`ActionInvoked`) 이벤트를 전달한다.
pub fn subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(run)
}

fn run() -> impl iced::futures::Stream<Item = Message> + use<> {
    iced::stream::channel(32, |mut output: mpsc::Sender<Message>| async move {
        let Ok(conn) = zbus::Connection::session().await else {
            return;
        };
        let Ok(proxy) = NotificationsProxy::new(&conn).await else {
            return;
        };
        let Ok(mut invoked) = proxy.receive_action_invoked().await else {
            return;
        };
        let (req_tx, mut req_rx) = tokio_mpsc::unbounded_channel::<Request>();
        if output.send(Message::NotifyReady(Handle(req_tx))).await.is_err() {
            return;
        }
        // 알림 ID → 클릭 시 이동 대상. 일부 데몬은 Close 시그널이 ActionInvoked와 경합할 수 있어 유계 큐로 관리한다.
        let mut pending: VecDeque<(u32, Action)> = VecDeque::new();
        loop {
            tokio::select! {
                req = req_rx.recv() => {
                    let Some(req) = req else { break };
                    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
                    hints.insert("desktop-entry", Value::from(DESKTOP_ENTRY));
                    let actions = ["default", req.open_label.as_str()];
                    match proxy.notify(APP, 0, APP_ICON, &req.title, &req.body, &actions, hints, -1).await {
                        Ok(id) if id != 0 => {
                            pending.retain(|(existing, _)| *existing != id);
                            pending.push_back((id, req.action));
                            while pending.len() > MAX_PENDING {
                                pending.pop_front();
                            }
                        }
                        Ok(_) => {}
                        Err(_) => fallback_notify_send(&req.title, &req.body),
                    }
                }
                sig = invoked.next() => {
                    let Some(sig) = sig else { break };
                    let Ok(args) = sig.args() else { continue };
                    if args.action_key != "default" {
                        continue;
                    }
                    if let Some(pos) = pending.iter().position(|(id, _)| *id == args.id)
                        && let Some((_, action)) = pending.remove(pos)
                        && output.send(Message::NotifyActivated(action)).await.is_err()
                    {
                        break;
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{Notification, UserRef, WorkObject};

    fn sample_notif(gid: &str, obj_gid: &str, obj_type: &str, obj_name: &str, story_gid: Option<&str>) -> Notification {
        Notification {
            gid: gid.into(),
            created_by: Some(UserRef { gid: "u1".into(), name: "david".into(), photo: None }),
            story_gid: story_gid.map(String::from),
            story_text: "david commented on this task".into(),
            work_objects: vec![WorkObject {
                gid: obj_gid.into(),
                name: obj_name.into(),
                resource_type: obj_type.into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn build_requests_maps_task_project_and_batch() {
        let n1 = sample_notif("n1", "t1", "task", "[서비스 맵] 미해석 대상 노드(?)", Some("s1"));
        let reqs = build_requests(&[&n1], i18n::Lang::Ko);
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].title, "[서비스 맵] 미해석 대상 노드(?)");
        assert_eq!(reqs[0].open_label, "열기");
        assert_eq!(
            reqs[0].action,
            Action::Task {
                task_gid: "t1".into(),
                story_gid: Some("s1".into()),
            }
        );

        let n2 = sample_notif("n2", "p1", "project", "로드맵", None);
        let reqs = build_requests(&[&n2], i18n::Lang::En);
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].open_label, "Open");
        assert_eq!(
            reqs[0].action,
            Action::Project {
                gid: "p1".into(),
                name: "로드맵".into(),
            }
        );

        let n3 = sample_notif("n3", "t3", "task", "작업 3", None);
        let n4 = sample_notif("n4", "t4", "task", "작업 4", None);
        let batch = build_requests(&[&n1, &n2, &n3, &n4], i18n::Lang::Ko);
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].title, APP);
        assert_eq!(batch[0].body, "새 알림 4개");
        assert_eq!(batch[0].action, Action::Inbox);
    }

    #[test]
    fn build_requests_empty_or_missing_work_object_falls_back_to_inbox() {
        assert!(build_requests(&[], i18n::Lang::Ko).is_empty());
        let n = Notification {
            gid: "n_empty".into(),
            story_text: "something happened".into(),
            ..Default::default()
        };
        let reqs = build_requests(&[&n], i18n::Lang::En);
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].title, APP);
        assert_eq!(reqs[0].action, Action::Inbox);
    }
}

//! 시스템 트레이(StatusNotifierItem, ksni). 맥 앱의 Dock 아이콘·배지에 해당:
//! 누르면 창 열기, 메뉴 = 열기 · 수신함(안 읽은 수) · 새 작업 · 종료. 안 읽은 알림이 있으면 아이콘에 빨간 점.
//! 아이콘은 Asana 로고가 아닌 앱 고유 그림(코드로 그린다).

use crate::Message;
use iced::futures::channel::mpsc;
use iced::futures::SinkExt;
use ksni::TrayMethods;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Open,
    Inbox,
    NewTask,
    Quit,
}

pub struct AsanaTray {
    tx: mpsc::Sender<Message>,
    pub unread: usize,
    ko: bool,
}

/// iced Message 에 실을 수 있게 감싼 핸들
#[derive(Clone)]
pub struct Handle(pub ksni::Handle<AsanaTray>);

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("tray::Handle")
    }
}

impl AsanaTray {
    fn send(&mut self, e: Event) {
        let _ = self.tx.try_send(Message::Tray(e));
    }
}

/// 32×32 ARGB(네트워크 바이트 순서): 파란 원 + 흰 체크, dot 이면 오른쪽 위 빨간 점
pub fn icon(dot: bool) -> ksni::Icon {
    const N: i32 = 32;
    let mut data = Vec::with_capacity((N * N * 4) as usize);
    let check = |x: f32, y: f32| -> bool {
        // 체크 표시: (9,17)→(14,22)→(23,11) 두 선분, 두께 2.2
        let seg = |ax: f32, ay: f32, bx: f32, by: f32| {
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            let (px, py) = (ax + t * dx - x, ay + t * dy - y);
            (px * px + py * py).sqrt() < 1.6
        };
        seg(9.0, 17.0, 14.0, 22.0) || seg(14.0, 22.0, 23.0, 11.0)
    };
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = ((fx - 16.0).powi(2) + (fy - 16.0).powi(2)).sqrt();
            let dot_d = ((fx - 26.0).powi(2) + (fy - 6.0).powi(2)).sqrt();
            let (a, r, g, b) = if dot && dot_d < 5.5 {
                (255, 0xE8, 0x38, 0x4F)
            } else if d < 14.5 {
                if check(fx, fy) { (255, 255, 255, 255) } else { (255, 0x45, 0x73, 0xD2) }
            } else if d < 15.5 {
                (((15.5 - d) * 255.0) as u8, 0x45, 0x73, 0xD2)
            } else {
                (0, 0, 0, 0)
            };
            data.extend_from_slice(&[a, r, g, b]);
        }
    }
    ksni::Icon { width: N, height: N, data }
}

impl ksni::Tray for AsanaTray {
    fn id(&self) -> String {
        "asana-desktop".into()
    }

    fn title(&self) -> String {
        if self.unread > 0 { format!("{} ({})", crate::APP, self.unread) } else { crate::APP.into() }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![icon(self.unread > 0)]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let desc = match (self.unread, self.ko) {
            (0, _) => String::new(),
            (n, true) => format!("안 읽은 알림 {n}개"),
            (n, false) => format!("{n} unread notifications"),
        };
        ksni::ToolTip { title: crate::APP.into(), description: desc, ..Default::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(Event::Open);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let l = |en: &str, k: &str| if self.ko { k.to_string() } else { en.to_string() };
        let inbox = if self.unread > 0 { format!("{} ({})", l("Inbox", "수신함"), self.unread) } else { l("Inbox", "수신함") };
        vec![
            StandardItem { label: l("Open window", "창 열기"), activate: Box::new(|t: &mut Self| t.send(Event::Open)), ..Default::default() }.into(),
            StandardItem { label: inbox, activate: Box::new(|t: &mut Self| t.send(Event::Inbox)), ..Default::default() }.into(),
            StandardItem { label: l("New task", "새 작업"), activate: Box::new(|t: &mut Self| t.send(Event::NewTask)), ..Default::default() }.into(),
            ksni::MenuItem::Separator,
            StandardItem { label: l("Quit", "종료"), activate: Box::new(|t: &mut Self| t.send(Event::Quit)), ..Default::default() }.into(),
        ]
    }
}

/// 부팅 직후 SNI 호스트 미준비 대비 유한 지수 백오프(총 4회 재시도 후 종료 → 유휴 작업 0 유지)
const RETRY_DELAYS_SECS: [u64; 4] = [2, 4, 8, 16];
/// 연속 클릭 시 이벤트 드롭을 최소화하기 위한 여유 채널 용량
const CHANNEL_CAPACITY: usize = 64;

/// 트레이를 띄우고 그 이벤트를 앱 메시지로 흘려보내는 구독. 트레이 호스트가 없으면 유한 재시도 후 조용히 끝난다.
pub fn subscription(ko: bool) -> iced::Subscription<Message> {
    iced::Subscription::run_with(ko, run)
}

#[allow(clippy::trivially_copy_pass_by_ref)] // Subscription::run_with 이 fn(&D) 를 요구한다
fn run(ko: &bool) -> impl iced::futures::Stream<Item = Message> + use<> {
    let ko = *ko;
    iced::stream::channel(CHANNEL_CAPACITY, move |mut output: mpsc::Sender<Message>| async move {
        let mut delays = RETRY_DELAYS_SECS.iter().copied();
        let handle = loop {
            let tray = AsanaTray { tx: output.clone(), unread: 0, ko };
            match tray.spawn().await {
                Ok(h) => break Some(h),
                Err(_) => match delays.next() {
                    Some(secs) => tokio::time::sleep(std::time::Duration::from_secs(secs)).await,
                    None => break None,
                },
            }
        };
        if let Some(h) = handle {
            let _ = output.send(Message::TrayReady(Handle(h))).await;
            // 트레이는 이 구독이 살아 있는 동안 유지된다
            std::future::pending::<()>().await;
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_is_32x32_argb_with_optional_dot() {
        let plain = super::icon(false);
        let dot = super::icon(true);
        assert_eq!(plain.data.len(), 32 * 32 * 4);
        let px = |i: &ksni::Icon, x: usize, y: usize| i.data[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4].to_vec();
        assert_eq!(px(&dot, 26, 6), vec![255, 0xE8, 0x38, 0x4F], "red dot");
        assert_ne!(px(&plain, 26, 6), px(&dot, 26, 6));
        assert_eq!(px(&plain, 0, 0)[0], 0, "transparent corner");
    }
}

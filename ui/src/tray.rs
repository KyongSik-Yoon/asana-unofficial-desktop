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
    /// 트레이를 보여 주던 쪽(StatusNotifierWatcher — 바)이 사라졌다. 아이콘이 안 보이니 창 닫기는 숨기가 아니라 끄기가 된다
    Offline,
    /// 다시 나타났다(바 재시작 등). 아이콘 등록은 ksni 가 다시 한다
    Online,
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

/// 128×128 가상 좌표계 기준 코랄 레드(`#FF584A`, assets/asana-ui.svg 통일) 둥근 사각형 + 흰 원형 체크.
/// dot 이 true 이면 우상단에 흰 테두리를 두른 알림 점을 얹는다.
fn icon_sized(n: i32, dot: bool) -> ksni::Icon {
    debug_assert!(n > 0);
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    let px_scale = 128.0 / n as f32;
    let cov = |sd: f32| (0.5 - sd / px_scale).clamp(0.0, 1.0);

    // 직선 알파(straight ARGB) Porter-Duff source-over 합성
    let over = |dst: [f32; 4], src: [f32; 4]| -> [f32; 4] {
        let (sa, da) = (src[0], dst[0]);
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            return [0.0; 4];
        }
        let mix = |sc: f32, dc: f32| (sc * sa + dc * da * (1.0 - sa)) / out_a;
        [out_a, mix(src[1], dst[1]), mix(src[2], dst[2]), mix(src[3], dst[3])]
    };

    let sd_rbox = |px: f32, py: f32, bx: f32, by: f32, r: f32| -> f32 {
        let qx = px.abs() - bx + r;
        let qy = py.abs() - by + r;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    };

    let sd_seg = |px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32| -> f32 {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (px - (ax + t * dx)).hypot(py - (ay + t * dy))
    };

    // assets/asana-ui.svg 기반 코랄 레드(#FF584A) 및 대비용 크림슨 배지(#D91E36)
    const CORAL: [f32; 3] = [1.0, 0x58 as f32 / 255.0, 0x4A as f32 / 255.0];
    const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
    const BADGE: [f32; 3] = [0xD9 as f32 / 255.0, 0x1E as f32 / 255.0, 0x36 as f32 / 255.0];

    for y in 0..n {
        let fy = (y as f32 + 0.5) * px_scale;
        for x in 0..n {
            let fx = (x as f32 + 0.5) * px_scale;

            // 1) 코랄 레드 둥근 사각형 (112×112, 여백 8, 라운드 26)
            let bg_a = cov(sd_rbox(fx - 64.0, fy - 64.0, 56.0, 56.0, 26.0));
            let mut px = [bg_a, CORAL[0], CORAL[1], CORAL[2]];

            // 2) 흰 원형 링(r=35, 두께 10) + 체크 마크(두께 10.5)
            let ring_sd = ((fx - 64.0).hypot(fy - 64.0) - 35.0).abs() - 5.0;
            let check_sd = sd_seg(fx, fy, 47.0, 65.0, 59.0, 77.0)
                .min(sd_seg(fx, fy, 59.0, 77.0, 82.0, 52.0))
                - 5.25;
            let glyph_a = cov(ring_sd.min(check_sd));
            if glyph_a > 0.0 {
                px = over(px, [glyph_a, WHITE[0], WHITE[1], WHITE[2]]);
            }

            // 3) 안 읽은 알림 배지: 흰 테두리(r=21) + 크림슨 점(r=14.5)
            if dot {
                let d = (fx - 104.0).hypot(fy - 24.0);
                let halo_a = cov(d - 21.0);
                if halo_a > 0.0 {
                    px = over(px, [halo_a, WHITE[0], WHITE[1], WHITE[2]]);
                }
                let dot_a = cov(d - 14.5);
                if dot_a > 0.0 {
                    px = over(px, [dot_a, BADGE[0], BADGE[1], BADGE[2]]);
                }
            }

            let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            data.extend_from_slice(&[to_u8(px[0]), to_u8(px[1]), to_u8(px[2]), to_u8(px[3])]);
        }
    }
    ksni::Icon { width: n, height: n, data }
}

/// 64×64 ARGB(네트워크 바이트 순서): 코랄 레드 둥근 사각형 + 흰 원형 체크, dot 이면 우상단 알림 점
pub fn icon(dot: bool) -> ksni::Icon {
    icon_sized(64, dot)
}

impl ksni::Tray for AsanaTray {
    fn id(&self) -> String {
        "asana-desktop".into()
    }

    fn title(&self) -> String {
        if self.unread > 0 { format!("{} ({})", crate::APP, self.unread) } else { crate::APP.into() }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let dot = self.unread > 0;
        vec![icon_sized(32, dot), icon(dot)]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let desc = match (self.unread, self.ko) {
            (0, _) => String::new(),
            (n, true) => format!("안 읽은 알림 {n}개"),
            (n, false) => format!("{n} unread notifications"),
        };
        ksni::ToolTip { title: crate::APP.into(), description: desc, ..Default::default() }
    }

    fn watcher_online(&self) {
        let _ = self.tx.clone().try_send(Message::Tray(Event::Online));
    }

    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        let _ = self.tx.clone().try_send(Message::Tray(Event::Offline));
        // 계속 기다린다: 바가 돌아오면 ksni 가 다시 등록한다
        true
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
    fn icon_is_coral_argb_with_optional_badge() {
        let plain = super::icon(false);
        let dot = super::icon(true);
        assert_eq!((plain.width, plain.height), (64, 64));
        assert_eq!(plain.data.len(), 64 * 64 * 4);
        let px = |i: &ksni::Icon, x: usize, y: usize| {
            let w = i.width as usize;
            i.data[(y * w + x) * 4..(y * w + x) * 4 + 4].to_vec()
        };
        // 코랄 배경 내부 픽셀(좌상단 내부: 가상 좌표 (24,24) → 64px 에서 (12,12))
        assert_eq!(px(&plain, 12, 12), vec![255, 0xFF, 0x58, 0x4A], "coral background");
        // 우상단 알림 배지 중심(가상 좌표 (104,24) → 64px 에서 (52,12))
        assert_eq!(px(&dot, 52, 12), vec![255, 0xD9, 0x1E, 0x36], "badge dot");
        assert_ne!(px(&plain, 52, 12), px(&dot, 52, 12));
        // 바깥 여백은 투명
        assert_eq!(px(&plain, 0, 0)[0], 0, "transparent corner");
        // 32px 변형도 동일 비율로 생성된다
        let small = super::icon_sized(32, false);
        assert_eq!(small.data.len(), 32 * 32 * 4);
        assert_eq!(px(&small, 6, 6), vec![255, 0xFF, 0x58, 0x4A]);
    }
}

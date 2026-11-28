//! 탭 세션 저장·복원(맥 앱의 desktop_saved_tabs 에 해당). ~/.config/asana-desktop/tabs.json

use crate::{ListMode, Page, Tab};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 창 크기와 배율(기존 tabs.json 과 100% 하위 호환되는 선택 필드).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub zoom: Option<f32>,
}

impl WindowState {
    pub fn sanitized(self) -> Self {
        Self {
            width: self.width.filter(|v| v.is_finite() && (400.0..=16384.0).contains(v)),
            height: self.height.filter(|v| v.is_finite() && (300.0..=16384.0).contains(v)),
            zoom: self.zoom.filter(|v| v.is_finite() && (0.5..=3.0).contains(v)),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    active: usize,
    tabs: Vec<SavedTab>,
    #[serde(default)]
    width: Option<f32>,
    #[serde(default)]
    height: Option<f32>,
    #[serde(default)]
    zoom: Option<f32>,
}

#[derive(Serialize, Deserialize)]
struct SavedTab {
    page: Page,
    #[serde(default)]
    board: bool,
    #[serde(default)]
    mode: Option<ListMode>,
    #[serde(default)]
    pane: Option<String>,
}

fn path() -> Option<PathBuf> {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("asana-desktop").join("tabs.json"))
}

fn load_from(p: &Path) -> Option<(Vec<Tab>, usize, WindowState)> {
    let raw = std::fs::read(p).ok()?;
    let saved: Saved = match serde_json::from_slice(&raw) {
        Ok(s) => s,
        Err(_) => {
            crate::localstore::backup_corrupt(p);
            return None;
        }
    };
    if saved.tabs.is_empty() {
        return None;
    }
    let tabs: Vec<Tab> = saved
        .tabs
        .into_iter()
        .map(|t| {
            let mut tab = Tab::new(t.page);
            tab.mode = t.mode.unwrap_or(if t.board { ListMode::Board } else { ListMode::List });
            tab.pane = t.pane;
            tab
        })
        .collect();
    let active = saved.active.min(tabs.len() - 1);
    let win = WindowState { width: saved.width, height: saved.height, zoom: saved.zoom }.sanitized();
    Some((tabs, active, win))
}

fn save_to(p: &Path, tabs: &[Tab], active: usize, win: WindowState) {
    let win = win.sanitized();
    let saved = Saved {
        active,
        tabs: tabs
            .iter()
            .map(|t| SavedTab {
                page: t.page.clone(),
                board: t.mode == ListMode::Board,
                mode: Some(t.mode),
                pane: t.pane.clone(),
            })
            .collect(),
        width: win.width,
        height: win.height,
        zoom: win.zoom,
    };
    if let Ok(bytes) = serde_json::to_vec(&saved) {
        let _ = crate::localstore::atomic_write(p, &bytes);
    }
}

pub fn load() -> Option<(Vec<Tab>, usize)> {
    load_full().map(|(tabs, active, _)| (tabs, active))
}

/// 탭 세션과 창 크기·배율(`WindowState`)을 함께 복원한다.
pub fn load_full() -> Option<(Vec<Tab>, usize, WindowState)> {
    load_from(&path()?)
}

pub fn save(tabs: &[Tab], active: usize) {
    save_with_window(tabs, active, WindowState::default());
}

/// 탭 세션과 창 크기·배율(`WindowState`)을 함께 원자적으로 저장한다.
pub fn save_with_window(tabs: &[Tab], active: usize, win: WindowState) {
    let Some(p) = path() else { return };
    save_to(&p, tabs, active, win);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn session_atomic_save_window_state_compat_and_corrupt_backup() {
        let dir = std::env::temp_dir().join(format!("asana-session-test-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tabs.json");
        let bak = dir.join("tabs.json.bak");

        // 1. 기존 tabs.json(width/height/zoom 없음) 하위 호환 로드
        std::fs::write(&file, br#"{"active":0,"tabs":[{"page":"MyTasks","board":true}]}"#).unwrap();
        let (tabs, active, win) = load_from(&file).unwrap();
        assert_eq!(active, 0);
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs[0].mode, ListMode::Board);
        assert_eq!(win, WindowState::default());

        // 2. WindowState 포함 저장·복원
        let w = WindowState { width: Some(1440.0), height: Some(900.0), zoom: Some(1.1) };
        save_to(&file, &tabs, 0, w);
        let (_, _, loaded_win) = load_from(&file).unwrap();
        assert_eq!(loaded_win, w);

        // 3. 손상된 파일은 .bak 으로 1회 백업 후 None 반환
        std::fs::write(&file, b"broken-json").unwrap();
        assert!(load_from(&file).is_none());
        assert_eq!(std::fs::read(&bak).unwrap(), b"broken-json");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

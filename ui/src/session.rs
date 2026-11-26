//! 탭 세션 저장·복원(맥 앱의 desktop_saved_tabs 에 해당). ~/.config/asana-desktop/tabs.json

use crate::{ListMode, Page, Tab};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
struct Saved {
    active: usize,
    tabs: Vec<SavedTab>,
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

pub fn load() -> Option<(Vec<Tab>, usize)> {
    let raw = std::fs::read(path()?).ok()?;
    let saved: Saved = serde_json::from_slice(&raw).ok()?;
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
    Some((tabs, active))
}

pub fn save(tabs: &[Tab], active: usize) {
    let Some(p) = path() else { return };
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
    };
    if let Ok(bytes) = serde_json::to_vec(&saved) {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(tmp, p);
        }
    }
}

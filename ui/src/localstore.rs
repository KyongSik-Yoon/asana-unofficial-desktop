//! 이 PC 에만 저장하는 상태(웹과 동기화하지 않음 — 공개 API 가 없다): 프로젝트 즐겨찾기, 수신함 보관·북마크.
//! ~/.config/asana-desktop/local.json

use crate::ipc::ProjectRef;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Local {
    #[serde(default)]
    pub starred: Vec<LocalProject>,
    /// 보관한 알림 gid
    #[serde(default)]
    pub archived: Vec<String>,
    /// 북마크한 알림 gid
    #[serde(default)]
    pub bookmarks: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LocalProject {
    pub gid: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
}

impl LocalProject {
    pub fn to_ref(&self) -> ProjectRef {
        ProjectRef { gid: self.gid.clone(), name: self.name.clone(), color: self.color.clone(), icon: self.icon.clone() }
    }
}

impl Local {
    pub fn is_starred(&self, gid: &str) -> bool {
        self.starred.iter().any(|p| p.gid == gid)
    }

    pub fn toggle_star(&mut self, p: &ProjectRef) {
        match self.starred.iter().position(|x| x.gid == p.gid) {
            Some(i) => {
                self.starred.remove(i);
            }
            None => self.starred.push(LocalProject { gid: p.gid.clone(), name: p.name.clone(), color: p.color.clone(), icon: p.icon.clone() }),
        }
    }

    /// 목록에 있으면 빼고, 없으면 넣는다
    pub fn toggle(list: &mut Vec<String>, gid: &str) {
        match list.iter().position(|x| x == gid) {
            Some(i) => {
                list.remove(i);
            }
            None => list.push(gid.to_string()),
        }
    }
}

fn path() -> Option<PathBuf> {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("asana-desktop").join("local.json"))
}

pub fn load() -> Local {
    path().and_then(|p| std::fs::read(p).ok()).and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

pub fn save(l: &Local) {
    let Some(p) = path() else { return };
    if let Ok(bytes) = serde_json::to_vec(l) {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(tmp, p);
        }
    }
}

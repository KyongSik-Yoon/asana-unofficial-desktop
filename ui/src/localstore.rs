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
    /// 사이드바 Work 프로젝트 순서(웹은 사용자가 끌어 정한 배치 — 읽고 쓰는 API 가 없다)
    #[serde(default)]
    pub sidebar_order: Vec<String>,
    /// 경계 핸들로 정한 사이드바·작업 패널 폭(None = 기본 폭)
    #[serde(default)]
    pub sidebar_w: Option<f32>,
    #[serde(default)]
    pub pane_w: Option<f32>,
    /// 홈 위젯 절반/전체 크기 배치(이 PC 저장)
    #[serde(default)]
    pub home_half: Option<[bool; 3]>,
    /// 테마 수동 설정("light" | "dark", None = 시스템 따름)
    #[serde(default)]
    pub theme_override: Option<String>,
    /// 언어 수동 설정("ko" | "en", None = 시스템 따름)
    #[serde(default)]
    pub lang_override: Option<String>,
    /// 선택한 워크스페이스 gid(None = 기본)
    #[serde(default)]
    pub workspace_gid: Option<String>,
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

    /// gids 를 이 PC 순서대로(모르는 것은 원래 순서로 뒤에)
    pub fn ordered<'a, T>(&self, items: &'a [T], gid: impl Fn(&T) -> &str) -> Vec<&'a T> {
        let rank = |g: &str| self.sidebar_order.iter().position(|x| x == g).unwrap_or(usize::MAX);
        let mut v: Vec<(usize, &T)> = items.iter().enumerate().collect();
        v.sort_by_key(|(i, t)| (rank(gid(t)), *i));
        v.into_iter().map(|(_, t)| t).collect()
    }

    /// 사이드바에서 한 칸 위(-1)·아래(+1)로. 지금 보이는 순서를 기준으로 저장한다.
    pub fn move_in(&mut self, visible: &[String], gid: &str, dir: i32) {
        let mut order: Vec<String> = visible.to_vec();
        if let Some(i) = order.iter().position(|x| x == gid) {
            let j = i as i32 + dir;
            if j >= 0 && (j as usize) < order.len() {
                order.swap(i, j as usize);
            }
        }
        self.sidebar_order = order;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_order_moves_and_keeps_unknown() {
        let mut l = Local::default();
        let items = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        l.move_in(&items, "c", -1);
        let v: Vec<&String> = l.ordered(&items, |s| s.as_str());
        assert_eq!(v, ["a", "c", "b"]);
        let more = vec!["a".to_string(), "b".to_string(), "c".to_string(), "d".to_string()];
        assert_eq!(l.ordered(&more, |s| s.as_str()), ["a", "c", "b", "d"]);
    }
}

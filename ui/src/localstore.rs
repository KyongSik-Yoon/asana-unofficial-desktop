//! 이 PC 에만 저장하는 상태(웹과 동기화하지 않음 — 공개 API 가 없다): 프로젝트 즐겨찾기, 수신함 보관·북마크.
//! ~/.config/asana-desktop/local.json

use crate::ipc::ProjectRef;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// `archived` / `bookmarks` 최대 보관 개수(최근 항목 우선 유지)
pub const MAX_SAVED_IDS: usize = 2000;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 다중 창(`Ctrl+N`) 경합을 막기 위해 PID + 원자 카운터 기반 고유 임시 파일로 쓰고 rename 한다.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("state.json");
    let tmp = path.with_file_name(format!(".{file_name}.{pid}.{seq}.tmp"));
    let res = (|| -> std::io::Result<()> {
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// JSON 파싱 실패 시 손상 원본을 `.bak` 으로 1회 백업한다(기존 `.bak` 은 덮어쓰지 않음).
pub(crate) fn backup_corrupt(path: &Path) {
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("state.json");
    let bak = path.with_file_name(format!("{file_name}.bak"));
    if !bak.exists() {
        let _ = std::fs::copy(path, &bak);
    }
}

fn trim_cap(list: &mut Vec<String>) {
    if list.len() > MAX_SAVED_IDS {
        let excess = list.len() - MAX_SAVED_IDS;
        list.drain(..excess);
    }
}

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

    /// 즐겨찾기된 프로젝트의 이름·색·아이콘 메타데이터를 갱신한다.
    /// `None` 인 인자는 기존 값을 유지한다. 실제 변경이 발생하면 `true` 를 돌려준다.
    pub fn update_starred_meta(&mut self, gid: &str, name: Option<&str>, color: Option<&str>, icon: Option<&str>) -> bool {
        let Some(entry) = self.starred.iter_mut().find(|p| p.gid == gid) else {
            return false;
        };
        let mut changed = false;
        if let Some(n) = name
            && !n.is_empty()
            && entry.name != n
        {
            entry.name = n.to_string();
            changed = true;
        }
        if let Some(c) = color {
            let next = Some(c.to_string());
            if entry.color != next {
                entry.color = next;
                changed = true;
            }
        }
        if let Some(i) = icon {
            let next = Some(i.to_string());
            if entry.icon != next {
                entry.icon = next;
                changed = true;
            }
        }
        changed
    }

    /// `ProjectRef` 로 즐겨찾기 메타데이터를 동기화한다(`update_starred_meta` 단축).
    pub fn sync_starred_ref(&mut self, p: &ProjectRef) -> bool {
        self.update_starred_meta(&p.gid, Some(&p.name), p.color.as_deref(), p.icon.as_deref())
    }

    /// `archived` / `bookmarks` 가 상한(`MAX_SAVED_IDS`)을 넘지 않도록 오래된 항목부터 정리한다.
    pub fn prune_lists(&mut self) {
        trim_cap(&mut self.archived);
        trim_cap(&mut self.bookmarks);
    }

    /// 목록에 있으면 빼고, 없으면 넣는다(상한 초과 시 오래된 항목 제거)
    pub fn toggle(list: &mut Vec<String>, gid: &str) {
        match list.iter().position(|x| x == gid) {
            Some(i) => {
                list.remove(i);
            }
            None => {
                list.push(gid.to_string());
                trim_cap(list);
            }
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

fn load_from(p: &Path) -> Local {
    let Ok(raw) = std::fs::read(p) else {
        return Local::default();
    };
    match serde_json::from_slice::<Local>(&raw) {
        Ok(mut local) => {
            local.prune_lists();
            local
        }
        Err(_) => {
            backup_corrupt(p);
            Local::default()
        }
    }
}

fn save_to(p: &Path, l: &Local) {
    if let Ok(bytes) = serde_json::to_vec(l) {
        let _ = atomic_write(p, &bytes);
    }
}

pub fn load() -> Local {
    path().map(|p| load_from(&p)).unwrap_or_default()
}

pub fn save(l: &Local) {
    let Some(p) = path() else { return };
    save_to(&p, l);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("asana-localstore-test-{name}-{}-{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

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

    #[test]
    fn atomic_save_corrupt_backup_cap_and_starred_meta() {
        let dir = temp_dir("all");
        let file = dir.join("local.json");
        let bak = dir.join("local.json.bak");

        // 1. 손상된 JSON 은 .bak 으로 1회 백업 후 기본값 반환
        std::fs::write(&file, b"{corrupt json").unwrap();
        let loaded = load_from(&file);
        assert_eq!(loaded, Local::default());
        assert_eq!(std::fs::read(&bak).unwrap(), b"{corrupt json");
        // 두 번째 손상 로드 시 기존 .bak 을 덮어쓰지 않음
        std::fs::write(&file, b"second corrupt").unwrap();
        let _ = load_from(&file);
        assert_eq!(std::fs::read(&bak).unwrap(), b"{corrupt json");

        // 2. 상한 관리(최근 2000건 유지) 및 즐겨찾기 메타 갱신
        let mut l = Local::default();
        for i in 0..(MAX_SAVED_IDS + 5) {
            Local::toggle(&mut l.archived, &format!("n{i}"));
        }
        assert_eq!(l.archived.len(), MAX_SAVED_IDS);
        assert_eq!(l.archived.first().map(String::as_str), Some("n5"));
        assert_eq!(l.archived.last().map(String::as_str), Some(&*format!("n{}", MAX_SAVED_IDS + 4)));

        l.toggle_star(&ProjectRef { gid: "p1".into(), name: "Old".into(), color: Some("blue".into()), icon: None });
        assert!(l.update_starred_meta("p1", Some("New"), Some("red"), Some("star")));
        assert!(!l.update_starred_meta("p1", Some("New"), Some("red"), Some("star")));
        assert!(!l.update_starred_meta("missing", Some("X"), None, None));
        assert_eq!(l.starred[0].name, "New");
        assert_eq!(l.starred[0].color.as_deref(), Some("red"));
        assert_eq!(l.starred[0].icon.as_deref(), Some("star"));

        // 3. 원자 저장 및 복원
        save_to(&file, &l);
        assert_eq!(load_from(&file), l);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

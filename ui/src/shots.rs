//! 개발용 화면 캡처 순회. ASANA_UI_SHOT=<dir> 이면 정해진 화면을 차례로 띄워 RGBA 로 저장하고 종료한다.
//! 검수(웹 화면과 나란히 비교)와 회귀 확인에 쓴다. 일반 실행에는 영향이 없다.

use std::path::PathBuf;

pub const STEPS: &[&str] = &["my-tasks", "create-input", "task-pane", "board", "home", "inbox", "project", "dark-my-tasks"];

pub fn dir() -> Option<PathBuf> {
    std::env::var("ASANA_UI_SHOT").ok().filter(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn save(dir: &std::path::Path, step: usize, shot: &iced::window::Screenshot) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let name = format!("{:02}-{}_{}x{}.rgba", step, STEPS[step], shot.size.width, shot.size.height);
    std::fs::write(dir.join(name), &shot.rgba[..])
}

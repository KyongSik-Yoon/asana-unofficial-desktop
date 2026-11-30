//! 단일 인스턴스 로컬 Unix 소켓 IPC 및 Hyprland 창 포커스.
//! 이미 실행 중인 `asana-ui`가 있으면 새 창을 띄우지 않고 URL을 전달한 뒤 종료하며,
//! 실행 중이 아니면 소켓을 점유하고 비동기 `accept()` 구독으로 유휴 작업 0을 유지한다.

use iced::futures::SinkExt;
use iced::futures::channel::mpsc;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener as StdUnixListener, UnixStream as StdUnixStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader};

const IO_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_LINE_BYTES: usize = 8192;

#[derive(Debug, Serialize, Deserialize)]
struct OpenRequest {
    url: Option<String>,
}

/// 소켓 소유자 가드: 메인 프로세스 정상 종료 시 소켓 파일을 정리한다.
pub struct SocketGuard {
    path: PathBuf,
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub enum AcquireResult {
    /// 기존 인스턴스로 전달 완료 — 호출 프로세스는 즉시 종료한다.
    Forwarded,
    /// 새 단일 인스턴스 소켓을 점유함 — 가드를 `main` 종료까지 유지한다.
    Primary(SocketGuard),
    /// 소켓을 열 수 없음 — 단일 인스턴스 없이 앱은 정상 기동한다.
    Disabled,
}

static LISTENER: Mutex<Option<StdUnixListener>> = Mutex::new(None);

/// UI 단일 인스턴스 소켓 경로를 결정한다.
/// `ASANA_UI_SOCKET` > `ASANA_DESKTOP_SOCKET`과 같은 디렉터리 > `$XDG_RUNTIME_DIR/asana-ui.sock` > `~/.config/asana-desktop/ui.sock`.
pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("ASANA_UI_SOCKET").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    if let Some(p) = std::env::var_os("ASANA_DESKTOP_SOCKET").filter(|p| !p.is_empty()) {
        let desktop = PathBuf::from(p);
        if let Some(parent) = desktop.parent().filter(|d| !d.as_os_str().is_empty()) {
            return parent.join("asana-ui.sock");
        }
    }
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir).join("asana-ui.sock");
    }
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config"));
    base.join("asana-desktop").join("ui.sock")
}

/// 실행 중인 인스턴스로 URL(또는 단순 포커스 요청)을 전달한다.
fn try_forward(path: &Path, url: Option<&str>) -> std::io::Result<()> {
    let mut stream = StdUnixStream::connect(path)?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let req = OpenRequest { url: url.map(String::from) };
    let mut payload = serde_json::to_vec(&req).map_err(std::io::Error::other)?;
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader.read_line(&mut reply)?;
    if reply.trim() == "OK" {
        Ok(())
    } else {
        Err(std::io::Error::new(ErrorKind::InvalidData, "unexpected reply"))
    }
}

fn bind_socket(path: &Path) -> std::io::Result<StdUnixListener> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = StdUnixListener::bind(path)?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// 지정 소켓 경로로 기존 인스턴스 전달을 시도하고, 없으면 소켓을 바인드한다.
fn acquire_at(path: PathBuf, url: Option<&str>) -> AcquireResult {
    if try_forward(&path, url).is_ok() {
        return AcquireResult::Forwarded;
    }
    for attempt in 0..6 {
        match bind_socket(&path) {
            Ok(listener) => {
                if let Ok(mut g) = LISTENER.lock() {
                    *g = Some(listener);
                }
                return AcquireResult::Primary(SocketGuard { path });
            }
            Err(e) if e.kind() == ErrorKind::AddrInUse => {
                match try_forward(&path, url) {
                    Ok(()) => return AcquireResult::Forwarded,
                    Err(fe) if matches!(fe.kind(), ErrorKind::ConnectionRefused | ErrorKind::NotFound) => {
                        // 비정상 종료로 남은 죽은 소켓 파일을 제거한 뒤 재시도
                        let _ = std::fs::remove_file(&path);
                    }
                    Err(_) => {
                        // 동시 기동 경합 중이면 잠시 대기 후 다시 전달 시도
                        if attempt < 5 {
                            std::thread::sleep(Duration::from_millis(80));
                        }
                    }
                }
            }
            Err(_) => return AcquireResult::Disabled,
        }
    }
    if try_forward(&path, url).is_ok() {
        AcquireResult::Forwarded
    } else {
        AcquireResult::Disabled
    }
}

/// 기본 UI 소켓에 대해 단일 인스턴스 전달 또는 바인드를 수행한다.
pub fn acquire(url: Option<&str>) -> AcquireResult {
    acquire_at(socket_path(), url)
}

/// 바인드된 단일 인스턴스 소켓에서 들어오는 URL/포커스 요청을 수신하는 iced 구독.
/// `UnixListener::accept().await` 기반이라 유휴 CPU/타이머가 0이다.
pub fn subscription() -> iced::Subscription<Option<String>> {
    iced::Subscription::run(listen_stream)
}

fn listen_stream() -> impl iced::futures::Stream<Item = Option<String>> + use<> {
    iced::stream::channel(16, |mut tx: mpsc::Sender<Option<String>>| async move {
        let std_listener = LISTENER.lock().ok().and_then(|mut g| g.take());
        let Some(std_listener) = std_listener else {
            std::future::pending::<()>().await;
            return;
        };
        let Ok(listener) = tokio::net::UnixListener::from_std(std_listener) else {
            std::future::pending::<()>().await;
            return;
        };
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            if let Some(req) = handle_client(stream).await
                && tx.send(req.url).await.is_err()
            {
                break;
            }
        }
    })
}

async fn handle_client(stream: tokio::net::UnixStream) -> Option<OpenRequest> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = TokioBufReader::new(read_half);
    let mut buf = Vec::with_capacity(256);
    let read_res = tokio::time::timeout(IO_TIMEOUT, async {
        loop {
            let chunk = reader.fill_buf().await?;
            if chunk.is_empty() {
                break;
            }
            if let Some(nl) = chunk.iter().position(|&b| b == b'\n') {
                let take = (nl + 1).min(MAX_LINE_BYTES.saturating_sub(buf.len()));
                buf.extend_from_slice(&chunk[..take]);
                reader.consume(nl + 1);
                break;
            }
            let remaining = MAX_LINE_BYTES.saturating_sub(buf.len());
            if remaining == 0 {
                return Err(std::io::Error::new(ErrorKind::InvalidData, "request too large"));
            }
            let take = chunk.len().min(remaining);
            buf.extend_from_slice(&chunk[..take]);
            let consumed = chunk.len();
            reader.consume(consumed);
        }
        Ok::<(), std::io::Error>(())
    })
    .await;
    if !matches!(read_res, Ok(Ok(()))) || buf.is_empty() {
        return None;
    }
    let req: OpenRequest = serde_json::from_slice(&buf).ok()?;
    let _ = tokio::time::timeout(IO_TIMEOUT, async {
        let _ = write_half.write_all(b"OK\n").await;
        let _ = write_half.flush().await;
    })
    .await;
    Some(req)
}

/// Hyprland 환경에서 현재 `asana-ui` 창을 찾아 포커스한다(비동기, 비-Hyprland 환경에서는 no-op).
pub async fn focus_hyprland_window() {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return;
    }
    let Ok(Ok(out)) = tokio::time::timeout(
        Duration::from_secs(2),
        tokio::process::Command::new("hyprctl").args(["clients", "-j"]).output(),
    )
    .await
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let Ok(clients) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout) else {
        return;
    };
    let my_pid = std::process::id() as u64;
    let addr = clients
        .iter()
        .find(|c| c.get("pid").and_then(|v| v.as_u64()) == Some(my_pid))
        .or_else(|| {
            clients
                .iter()
                .find(|c| c.get("class").and_then(|v| v.as_str()).is_some_and(|cl| cl.eq_ignore_ascii_case("asana-ui")))
        })
        .and_then(|c| c.get("address").and_then(|v| v.as_str()))
        .map(String::from);
    let Some(addr) = addr.filter(|a| !a.is_empty()) else {
        return;
    };
    // Hyprlua(`hl.dsp.focus`)를 우선 시도하고, 실패하면 표준 `focuswindow`로 폴백한다.
    let lua_cmd = format!(r#"hl.dsp.focus({{ window = "address:{addr}" }})"#);
    let lua_ok = tokio::time::timeout(
        Duration::from_secs(2),
        tokio::process::Command::new("hyprctl").args(["dispatch", &lua_cmd]).output(),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .is_some_and(|r| {
        let txt = String::from_utf8_lossy(&r.stdout);
        r.status.success() && txt.trim().eq_ignore_ascii_case("ok")
    });
    if !lua_ok {
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            tokio::process::Command::new("hyprctl")
                .args(["dispatch", "focuswindow", &format!("address:{addr}")])
                .output(),
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn temp_sock(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("asana-ui-inst-test-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("ui.sock")
    }

    #[tokio::test]
    async fn bind_forward_and_receive_url() {
        let sock = temp_sock("forward");
        let std_listener = bind_socket(&sock).unwrap();
        let mode = std::fs::metadata(&sock).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let listener = tokio::net::UnixListener::from_std(std_listener).unwrap();

        let sock_client = sock.clone();
        let client_task = tokio::task::spawn_blocking(move || {
            try_forward(&sock_client, Some("https://app.asana.com/1/100/task/200")).unwrap();
        });

        let (stream, _) = listener.accept().await.unwrap();
        let req = handle_client(stream).await.expect("valid request");
        assert_eq!(req.url.as_deref(), Some("https://app.asana.com/1/100/task/200"));
        client_task.await.unwrap();

        let _ = std::fs::remove_file(&sock);
        let _ = std::fs::remove_dir(sock.parent().unwrap());
    }

    #[test]
    fn stale_socket_is_recovered() {
        let sock = temp_sock("stale");
        // 소켓을 만들었다 닫아 죽은 소켓 파일을 남긴다
        let listener = StdUnixListener::bind(&sock).unwrap();
        drop(listener);
        assert!(sock.exists());

        match acquire_at(sock.clone(), Some("https://app.asana.com/0/inbox")) {
            AcquireResult::Primary(guard) => {
                // 정적 리스너 정리
                let _ = LISTENER.lock().ok().and_then(|mut g| g.take());
                drop(guard);
                assert!(!sock.exists());
            }
            _ => panic!("expected Primary after recovering stale socket"),
        }
        let _ = std::fs::remove_dir(sock.parent().unwrap());
    }
}

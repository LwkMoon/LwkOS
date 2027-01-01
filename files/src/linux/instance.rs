//! Single instance. The first LwkExplorer listens on a socket; any later
//! launch hands its folder over and quits, and the folder opens as a tab.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;

pub enum Msg {
    /// Open this location ("" means This PC) and bring the window forward.
    Open(String),
}

static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

fn socket() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map_or_else(std::env::temp_dir, PathBuf::from);
    dir.join("lwkexplorer.sock")
}

/// Returns true if this process is the first instance. Later instances get
/// false and should call `forward` and exit.
pub fn claim_primary() -> bool {
    let at = socket();
    if UnixStream::connect(&at).is_ok() {
        return false;
    }
    // Left over from one that is gone.
    let _ = std::fs::remove_file(&at);
    match UnixListener::bind(&at) {
        Ok(l) => {
            *LISTENER.lock().unwrap() = Some(l);
            true
        }
        // Nobody listens and nothing can: work alone.
        Err(_) => true,
    }
}

/// Sends a request to the running instance.
pub fn forward(location: &str) -> bool {
    // It may have another working folder than this one.
    let full = match std::path::absolute(location) {
        Ok(p) if !location.is_empty() && !location.contains(":/") => p.to_string_lossy().into_owned(),
        _ => location.to_owned(),
    };
    let sent = UnixStream::connect(socket()).is_ok_and(|mut s| s.write_all(format!("open\t{full}\n").as_bytes()).is_ok());
    if sent {
        // No app may put itself in front here, so the desktop does it.
        let _ = std::process::Command::new("lwk").args(["front", crate::APP_ID]).status();
    }
    sent
}

pub fn serve(tx: Sender<Msg>, ctx: egui::Context) {
    let Some(listener) = LISTENER.lock().unwrap().take() else { return };
    std::thread::Builder::new()
        .name("lwk-ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut text = String::new();
                let _ = stream.take(64 * 1024).read_to_string(&mut text);
                for line in text.lines() {
                    if let Some(loc) = line.strip_prefix("open\t") {
                        let _ = tx.send(Msg::Open(loc.to_owned()));
                    }
                }
                ctx.request_repaint();
            }
        })
        .expect("spawn ipc thread");
}

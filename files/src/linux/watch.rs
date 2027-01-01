//! Watches the open folder so the view updates by itself when files change,
//! whether LwkExplorer changed them or another app did.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;

pub struct Watcher {
    stop: Arc<AtomicBool>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn watch(path: PathBuf, tab_uid: u64, tx: Sender<u64>, ctx: egui::Context) -> Watcher {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::spawn(move || {
        let Ok(name) = CString::new(path.as_os_str().as_bytes()) else { return };
        let wanted = libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MOVED_FROM
            | libc::IN_MOVED_TO
            | libc::IN_CLOSE_WRITE
            | libc::IN_ATTRIB
            | libc::IN_ONLYDIR;
        // SAFETY: the file is used only on this thread and closed at the end,
        // and everything that is read fits.
        unsafe {
            let notes = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK);
            if notes < 0 {
                return;
            }
            if libc::inotify_add_watch(notes, name.as_ptr(), wanted) >= 0 {
                while !flag.load(Ordering::Relaxed) {
                    let mut wait = libc::pollfd { fd: notes, events: libc::POLLIN, revents: 0 };
                    if libc::poll(&mut wait, 1, 400) <= 0 {
                        continue;
                    }
                    let mut read = [0u8; 8192];
                    while libc::read(notes, read.as_mut_ptr().cast(), read.len()) > 0 {}
                    if flag.load(Ordering::Relaxed) || tx.send(tab_uid).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                    // Many files at once are one change.
                    std::thread::sleep(Duration::from_millis(150));
                }
            }
            libc::close(notes);
        }
    });
    Watcher { stop }
}

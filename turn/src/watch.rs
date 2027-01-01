//! Folders it looks after: whatever lands there becomes what you picked, by itself.

use crate::kinds::kind;
use crate::plan::Wish;
use crate::run::{self, Shop, State};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::mem::MaybeUninit;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Watch {
    pub folder: PathBuf,
    pub goal: String,
    #[serde(default)]
    pub wish: Wish,
}

fn place() -> PathBuf {
    run::home().join("folders.json")
}

fn read() -> Vec<Watch> {
    fs::read_to_string(place()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn all() -> Value {
    json!(read())
}

/// Keeps them, and lets the one in the background begin again.
pub fn set(all: &Value) -> Result<(), String> {
    let all: Vec<Watch> = serde_json::from_value(all.clone()).map_err(|e| e.to_string())?;
    fs::create_dir_all(run::home()).and_then(|()| fs::write(place(), json!(all).to_string())).map_err(|e| e.to_string())?;
    // It is a service of your session, which ends by itself when there is nothing to look after.
    let mut c = Command::new("systemctl")
        .args(["--user", "restart", "lwk-turn-watch.service"])
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || c.wait());
    Ok(())
}

/// Whether it is a file somebody put there, and not one that is still coming or that we made.
fn ours(watch: &Watch, file: &Path, made: &HashSet<PathBuf>) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let coming = name.starts_with('.') || [".part", ".crdownload", ".tmp", ".opdownload"].iter().any(|e| name.ends_with(e));
    !coming
        && !made.contains(file)
        && file.is_file()
        && kind(&name).is_some_and(|k| crate::kinds::goals(k).iter().any(|g| g.0 == watch.goal))
        && !name.to_lowercase().ends_with(&format!(".{}", watch.goal))
}

pub fn run(shop: &Arc<Shop>) {
    let all: Vec<Watch> = read().into_iter().filter(|w| w.folder.is_dir()).collect();
    if all.is_empty() {
        return;
    }
    let Ok(ear) = inotify::init(CreateFlags::CLOEXEC) else { return };
    let mut heard = Vec::new();
    for w in &all {
        match inotify::add_watch(&ear, &w.folder, WatchFlags::CLOSE_WRITE | WatchFlags::MOVED_TO | WatchFlags::ONLYDIR) {
            Ok(number) => heard.push((number, w.clone())),
            Err(e) => eprintln!("cannot look after {}: {e}", w.folder.display()),
        }
    }
    let mut made: HashSet<PathBuf> = HashSet::new();
    let mut room = [MaybeUninit::uninit(); 8192];
    let mut lines = inotify::Reader::new(&ear, &mut room);
    while let Ok(event) = lines.next() {
        if event.events().contains(ReadFlags::IGNORED) {
            continue;
        }
        let Some(name) = event.file_name().and_then(|n| n.to_str().ok()) else { continue };
        for (_, w) in heard.iter().filter(|h| h.0 == event.wd()) {
            let file = w.folder.join(name);
            if !ours(w, &file, &made) {
                continue;
            }
            let job = shop.add(vec![file], &w.goal, &w.wish).remove(0);
            while matches!(job.state(), State::Waits | State::Works) {
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            match job.state() {
                State::Done(at) => {
                    made.insert(at);
                }
                State::Failed(why) => eprintln!("{name}: {why}"),
                _ => {}
            }
            shop.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_takes_what_is_ready_and_new() {
        let at = std::env::temp_dir().join(format!("lwkturn-watch-{}", std::process::id()));
        fs::create_dir_all(&at).unwrap();
        for name in ["a.heic", "b.jpg", ".c.heic", "d.heic.part", "e.mp4", "f.heic"] {
            fs::write(at.join(name), "x").unwrap();
        }
        let w = Watch { folder: at.clone(), goal: "jpg".into(), wish: Wish::default() };
        let made = HashSet::from([at.join("f.heic")]);
        let yes = |n: &str| ours(&w, &at.join(n), &made);
        assert_eq!(
            ["a.heic", "b.jpg", ".c.heic", "d.heic.part", "e.mp4", "f.heic", "gone.heic"].map(yes),
            [true, false, false, false, true, false, false]
        );
        fs::remove_dir_all(at).unwrap();
    }
}

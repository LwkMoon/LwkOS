//! What takes up the room on the disk, and what of it can go. Nothing goes before you said so,
//! and files of yours only go into the trash.

use crate::run;
use gtk::gio;
use gtk::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use std::{env, fs};

/// From here on a file counts as large.
const LARGE: u64 = 100_000_000;
/// An installer that lies around this long has done its work.
const OLD: Duration = Duration::from_secs(14 * 86_400);

/// The files the page was told about. Others can't be touched from there.
static TOLD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn home() -> PathBuf {
    env::var_os("HOME").map_or_else(|| "/nowhere".into(), PathBuf::from)
}

fn trash() -> PathBuf {
    own("XDG_DATA_HOME", ".local/share").join("Trash")
}

fn thumbs() -> PathBuf {
    own("XDG_CACHE_HOME", ".cache").join("thumbnails")
}

fn own(key: &str, or: &str) -> PathBuf {
    env::var_os(key).filter(|d| !d.is_empty()).map_or_else(|| home().join(or), PathBuf::from)
}

struct Found {
    path: PathBuf,
    size: u64,
    age: Duration,
}

/// Everything below a folder, without following links and without leaving the disk.
fn walk(folder: &Path, disk: u64, each: &mut dyn FnMut(Found)) {
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.dev() != disk {
            continue;
        }
        if m.is_dir() {
            walk(&e.path(), disk, each);
        } else {
            // What it takes on the disk, and not how long it says it is.
            let age = m.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok()).unwrap_or_default();
            each(Found { path: e.path(), size: m.blocks() * 512, age });
        }
    }
}

fn size(folder: &Path) -> u64 {
    let mut all = 0;
    if let Ok(m) = fs::metadata(folder) {
        walk(folder, m.dev(), &mut |f| all += f.size);
    }
    all
}

/// Under which name a file counts.
fn group(inside: &Path) -> String {
    let first = inside.iter().next().unwrap_or_default().to_string_lossy();
    if inside.starts_with(".var") || inside.starts_with(".local/share/flatpak") {
        "Apps and what they keep".into()
    } else if inside.starts_with(".local/share/waydroid") {
        "Android apps".into()
    } else if inside.starts_with(".local/share/Trash") {
        "Trash".into()
    } else if first.starts_with('.') {
        "Settings and caches".into()
    } else if inside.iter().nth(1).is_none() {
        "Loose files".into()
    } else {
        first.into_owned()
    }
}

fn installer(name: &str) -> bool {
    let end = name.rsplit_once('.').map(|n| n.1.to_lowercase()).unwrap_or_default();
    ["deb", "exe", "msi", "apk", "iso", "dmg"].contains(&end.as_str())
}

pub fn state() -> Value {
    let home = home();
    let downloads = home.join("Downloads");
    let mut groups: BTreeMap<String, u64> = BTreeMap::new();
    let (mut large, mut old) = (Vec::new(), Vec::new());
    if let Ok(m) = fs::metadata(&home) {
        walk(&home, m.dev(), &mut |f| {
            let Ok(inside) = f.path.strip_prefix(&home) else { return };
            *groups.entry(group(inside)).or_default() += f.size;
            let hidden = inside.iter().any(|p| p.to_string_lossy().starts_with('.'));
            let name = f.path.file_name().unwrap_or_default().to_string_lossy();
            if f.path.parent() == Some(&downloads) && installer(&name) && f.age > OLD {
                old.push(f);
            } else if f.size >= LARGE && !hidden {
                large.push(f);
            }
        });
    }
    large.sort_by_key(|f| std::cmp::Reverse(f.size));
    large.truncate(12);
    let mut groups: Vec<(String, u64)> = groups.into_iter().filter(|g| g.1 > 1_000_000).collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.1));
    groups.truncate(8);
    let tell = |f: &Found| {
        let inside = f.path.strip_prefix(&home).unwrap_or(&f.path);
        let folder = inside.parent().map(|p| p.display().to_string()).unwrap_or_default();
        json!({
            "path": f.path,
            "name": f.path.file_name().unwrap_or_default().to_string_lossy(),
            "folder": if folder.is_empty() { "Your home folder".to_string() } else { folder },
            "size": f.size,
            "days": f.age.as_secs() / 86_400,
        })
    };
    *TOLD.lock().unwrap_or_else(PoisonError::into_inner) = large.iter().chain(&old).map(|f| f.path.clone()).collect();
    let (free, disk) = left(&home);
    json!({
        "free": free,
        "disk": disk,
        "groups": groups,
        "trash": size(&trash()),
        "thumbs": size(&thumbs()),
        "old": old.iter().map(tell).collect::<Vec<_>>(),
        "large": large.iter().map(tell).collect::<Vec<_>>(),
    })
}

/// How much is free, and how large the disk is.
fn left(at: &Path) -> (u64, u64) {
    let text = run(Command::new("df").args(["-B1", "--output=avail,size"]).arg(at)).unwrap_or_default();
    let mut numbers = text.lines().last().unwrap_or("").split_whitespace().map(|n| n.parse().unwrap_or(0));
    (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0))
}

/// Removes what is in a folder, but not the folder.
fn empty(folder: &Path) -> Result<(), String> {
    // A link could lead anywhere.
    if !fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    let mut wrong = None;
    for e in fs::read_dir(folder).map_err(|e| e.to_string())?.flatten() {
        let gone = if e.file_type().is_ok_and(|t| t.is_dir()) { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) };
        wrong = gone.err().or(wrong);
    }
    wrong.map_or(Ok(()), |e| Err(e.to_string()))
}

fn away(file: &Path) -> Result<(), String> {
    gio::File::for_path(file).trash(gio::Cancellable::NONE).map_err(|e| e.to_string())
}

pub fn act(what: &str, path: &str) -> Result<(), String> {
    let told = || {
        let all = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().find(|p| p.as_os_str() == path).cloned().ok_or("That file is not there any more.")
    };
    match what {
        "empty" => empty(&trash().join("files")).and_then(|()| empty(&trash().join("info"))),
        "thumbs" => empty(&thumbs()),
        "trash" => away(&told()?),
        "old" => {
            let all = TOLD.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            all.iter().filter(|p| p.parent() == Some(&home().join("Downloads")) && installer(&name(p))).try_for_each(|p| away(p))
        }
        "show" => {
            let folder = told()?.parent().map(Path::to_path_buf).unwrap_or_default();
            let child = Command::new("xdg-open").arg(folder).stdin(Stdio::null()).spawn();
            child.map(|mut c| drop(std::thread::spawn(move || c.wait()))).map_err(|e| e.to_string())
        }
        _ => Err("no such thing".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_files_count() {
        for (path, name) in [
            ("Videos/trip/a.mp4", "Videos"),
            (".var/app/x/cache", "Apps and what they keep"),
            (".local/share/flatpak/app/x", "Apps and what they keep"),
            (".local/share/waydroid/data/x", "Android apps"),
            (".local/share/Trash/files/x", "Trash"),
            (".cache/x", "Settings and caches"),
            ("notes.txt", "Loose files"),
        ] {
            assert_eq!(group(Path::new(path)), name, "{path}");
        }
        assert!(installer("Setup.EXE") && installer("a.deb") && !installer("photo.jpg") && !installer("Tool.AppImage"));
    }

    #[test]
    fn only_what_is_inside_goes() {
        let base = env::temp_dir().join(format!("lwk-space-{}", std::process::id()));
        fs::create_dir_all(base.join("trash/a/b")).unwrap();
        fs::create_dir_all(base.join("mine")).unwrap();
        fs::write(base.join("mine/keep"), "x").unwrap();
        fs::write(base.join("trash/a/b/c"), [1; 5000]).unwrap();
        std::os::unix::fs::symlink(base.join("mine"), base.join("trash/link")).unwrap();
        std::os::unix::fs::symlink(base.join("mine"), base.join("elsewhere")).unwrap();
        assert!(size(&base.join("trash")) >= 5000);
        empty(&base.join("trash")).unwrap();
        empty(&base.join("elsewhere")).unwrap();
        empty(&base.join("missing")).unwrap();
        assert!(base.join("trash").is_dir() && fs::read_dir(base.join("trash")).unwrap().next().is_none());
        assert!(base.join("mine/keep").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn only_files_that_were_shown() {
        assert!(act("trash", "/etc/passwd").is_err() && act("show", "/").is_err() && act("all", "").is_err());
    }
}

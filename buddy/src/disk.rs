//! What fills the disk. He only reads sizes, and may only clean what he has
//! shown. Files of yours go to the trash and never further.

use crate::hands::trash;
use crate::pc::{folder, open, said};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// Anything smaller is not worth telling about.
const HEAVY: u64 = 150 << 20;
const PATIENCE: Duration = Duration::from_secs(150);
const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
/// These make sense as a whole, so he does not look for the largest file inside.
const WHOLE: [&str; 15] = [
    "node_modules",
    "target",
    ".cargo",
    ".rustup",
    ".gradle",
    ".npm",
    ".cache",
    "cache",
    "code cache",
    "steamapps",
    ".git",
    "docker",
    "flatpak",
    ".wine",
    "waydroid",
];
/// Not on a disk, a second view of something that is, or LwkOS itself, which nobody can make smaller.
const NOWHERE: [&str; 13] = ["proc", "sys", "dev", "run", "tmp", "mnt", "media", "usr", "boot", "lib", "lib64", "bin", "sbin"];

struct Node {
    path: PathBuf,
    size: u64,
    file: bool,
    big: Vec<Node>,
}

/// What `clean` may touch: exactly what was shown, and which kind it is.
static HOGS: Mutex<Vec<(PathBuf, &'static str)>> = Mutex::new(Vec::new());

/// What it really takes up, which is less for files with holes in them.
fn weight(m: &Metadata) -> u64 {
    m.blocks() * 512
}

fn weigh(path: PathBuf, until: Instant, seen: &mut u64) -> Node {
    let mut node = Node { size: 0, file: false, big: Vec::new(), path };
    if Instant::now() > until {
        return node;
    }
    for e in fs::read_dir(&node.path).into_iter().flatten().flatten() {
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_symlink() {
            continue;
        }
        let kid = if kind.is_dir() {
            weigh(e.path(), until, seen)
        } else {
            *seen += 1;
            let size = e.metadata().map_or(0, |m| weight(&m));
            if size < HEAVY {
                node.size += size;
                continue;
            }
            Node { path: e.path(), size, file: true, big: Vec::new() }
        };
        node.size += kid.size;
        if kid.size >= HEAVY {
            node.big.push(kid);
        }
    }
    node
}

/// Goes down to what is really large: a folder is only named when no few things inside explain it.
fn suspects(n: Node, out: &mut Vec<Node>) {
    if n.size < HEAVY {
        return;
    }
    let name = n.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let explained: u64 = n.big.iter().map(|k| k.size).sum();
    if n.file || WHOLE.contains(&name.as_str()) || explained * 2 < n.size {
        out.push(n);
    } else {
        n.big.into_iter().for_each(|k| suspects(k, out));
    }
}

/// Where he looks, in order: your own folders first, because that is what you can do something about.
/// Loose files come back separately.
fn rounds(root: &Path, home: &Path, trash: &Path) -> (VecDeque<PathBuf>, Vec<Node>) {
    let (mut dirs, mut files) = (Vec::new(), Vec::new());
    for (rank, place) in [(0, home), (3, home.parent().unwrap_or(home)), (4, root)] {
        for e in fs::read_dir(place).into_iter().flatten().flatten() {
            let (path, name) = (e.path(), e.file_name().to_string_lossy().to_lowercase());
            let Ok(kind) = e.file_type() else { continue };
            // Folders that hold your home were opened up already.
            if kind.is_symlink() || (rank == 4 && NOWHERE.contains(&name.as_str())) || home.starts_with(&path) {
                continue;
            }
            if kind.is_dir() {
                let first = ["downloads", "videos", "documents", "desktop", "pictures"].contains(&name.as_str());
                let rank = if rank > 0 || first { rank } else { 1 + i32::from(name.starts_with('.')) };
                if trash.starts_with(&path) && name == ".local" {
                    // The trash is weighed by itself.
                    let share = path.join("share");
                    let inside = |p: &Path| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
                    let rest = inside(&path).into_iter().filter(|p| *p != share).chain(inside(&share)).filter(|p| p != trash);
                    dirs.extend(rest.filter(|p| p.is_dir() && !p.is_symlink()).map(|p| (rank, p)));
                } else {
                    dirs.push((rank, path));
                }
            } else if let Ok(m) = e.metadata() {
                files.push(Node { path, size: weight(&m), file: true, big: Vec::new() });
            }
        }
    }
    dirs.sort_by_key(|d| d.0);
    (dirs.into_iter().map(|d| d.1).collect(), files)
}

/// Walks the disk and names the largest things on it.
pub fn look() -> Value {
    let (start, until) = (Instant::now(), Instant::now() + PATIENCE);
    let home = folder().parent().map(Path::to_path_buf).unwrap_or_default();
    let (trash, cache) = (trash(), home.join(".cache"));
    let (jobs, loose) = rounds(Path::new("/"), &home, &trash);
    let mut found = Vec::new();
    loose.into_iter().for_each(|n| suspects(n, &mut found));
    let jobs = Mutex::new(jobs);
    // Two pairs of eyes, so the PC stays usable.
    let looked: u64 = thread::scope(|s| {
        let work = || {
            let (mut seen, mut mine) = (0, Vec::new());
            while let Some(next) = jobs.lock().ok().and_then(|mut j| j.pop_front()) {
                mine.push(weigh(next, until, &mut seen));
            }
            (seen, mine)
        };
        let team = [s.spawn(work), s.spawn(work)];
        let mut all = 0;
        for (seen, mine) in team.into_iter().filter_map(|t| t.join().ok()) {
            all += seen;
            mine.into_iter().for_each(|n| suspects(n, &mut found));
        }
        all
    });
    let kind = |n: &Node| {
        let hidden = n.path.strip_prefix(&home).is_ok_and(|p| p.to_string_lossy().starts_with('.'));
        match () {
            _ if n.path == cache => "temp",
            _ if n.file && n.path.starts_with(&home) && !hidden => "mine",
            _ if n.file => "file",
            _ => "folder",
        }
    };
    let mut hogs: Vec<(PathBuf, u64, &str)> = found.iter().map(|n| (n.path.clone(), n.size, kind(n))).collect();
    let bin = weigh(trash.clone(), until, &mut 0).size;
    if bin > 20 << 20 {
        hogs.push((trash, bin, "bin"));
    }
    hogs.sort_by(|a, b| b.1.cmp(&a.1));
    hogs.truncate(14);
    if let Ok(mut shown) = HOGS.lock() {
        *shown = hogs.iter().map(|(p, _, k)| (p.clone(), *k)).collect();
    }
    let home = home.display().to_string();
    let tell = |(id, (path, size, kind)): (usize, &(PathBuf, u64, &str))| {
        let name = if *kind == "bin" { "Trash".into() } else { path.file_name().unwrap_or(path.as_os_str()).to_string_lossy() };
        json!({ "id": id, "name": name, "path": path.display().to_string().replacen(&home, "~", 1), "size": size, "kind": kind })
    };
    let hogs: Vec<Value> = hogs.iter().enumerate().map(tell).collect();
    json!({ "hogs": hogs, "looked": looked, "seconds": start.elapsed().as_secs(), "cut": Instant::now() > until })
}

fn hog(id: usize) -> Option<(PathBuf, &'static str)> {
    HOGS.lock().ok()?.get(id).cloned()
}

pub fn show(id: usize) -> bool {
    match hog(id) {
        Some((path, "bin")) => open(&path.join("files").display().to_string()),
        Some((path, _)) => path.parent().is_some_and(|p| open(&p.display().to_string())),
        None => false,
    }
}

/// Deletes files nobody has touched for a while. Gives the bytes that are free now.
fn sweep(folder: &Path, before: SystemTime) -> u64 {
    let old = |m: &Metadata| m.modified().is_ok_and(|t| t < before) && m.accessed().is_ok_and(|t| t < before);
    let mut freed = 0;
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let (Ok(kind), Ok(m)) = (e.file_type(), e.metadata()) else { continue };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            freed += sweep(&e.path(), before);
            // Goes only if it is empty and old.
            if m.modified().is_ok_and(|t| t < before) {
                let _ = fs::remove_dir(e.path());
            }
        } else if old(&m) && fs::remove_file(e.path()).is_ok() {
            freed += weight(&m);
        }
    }
    freed
}

/// After a yes to this exact thing. Gives the bytes that are free now, or nothing if it did not work.
pub fn clean(id: usize) -> Option<u64> {
    let (path, kind) = hog(id)?;
    match kind {
        "temp" => Some(sweep(&path, SystemTime::now() - WEEK)),
        "bin" => said("gio", &["trash", "--empty"]).map(|_| 0),
        "mine" => said("gio", &["trash", "--", path.to_str()?]).filter(|_| !path.exists()).map(|_| 0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(name: &str) -> PathBuf {
        let room = std::env::temp_dir().join(format!("lwk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        fs::create_dir_all(&room).unwrap();
        room
    }

    fn node(name: &str, mb: u64, big: Vec<Node>) -> Node {
        Node { path: name.into(), size: mb << 20, file: big.is_empty() && name.contains('.'), big }
    }

    #[test]
    fn looks_at_your_things_first() {
        let r = room("rounds");
        for d in ["home/me/.config", "home/me/Downloads", "home/me/code", "home/me/.local/share/Trash/files", "home/guest", "usr", "proc"] {
            fs::create_dir_all(r.join(d)).unwrap();
        }
        fs::write(r.join("swapfile"), "x").unwrap();
        let home = r.join("home/me");
        let (dirs, files) = rounds(&r, &home, &home.join(".local/share/Trash"));
        let names: Vec<_> = dirs.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Downloads", "code", ".config", "guest", "usr"]);
        assert_eq!(files.len(), 1);
        fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn names_the_real_culprit() {
        let videos = node("videos", 910, vec![node("holiday", 900, vec![node("film.mp4", 900, vec![])])]);
        let app = node("app", 210, vec![node("node_modules", 200, vec![])]);
        let photos = node("photos", 400, vec![]);
        let mut out = Vec::new();
        suspects(node("home", 1520, vec![videos, app, photos]), &mut out);
        let names: Vec<_> = out.iter().map(|n| (n.path.to_string_lossy().into_owned(), n.size >> 20)).collect();
        assert_eq!(names, [("film.mp4".into(), 900), ("node_modules".into(), 200), ("photos".to_string(), 400)]);
    }

    #[test]
    fn sweeps_only_old_files() {
        let r = room("sweep");
        fs::create_dir_all(r.join("a")).unwrap();
        fs::write(r.join("a/file"), "12345").unwrap();
        assert_eq!(sweep(&r, SystemTime::now() - Duration::from_secs(60)), 0);
        assert!(r.join("a/file").exists());
        sweep(&r, SystemTime::now() + Duration::from_secs(60));
        assert!(!r.join("a").exists() && r.exists());
        fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn touches_nothing_he_did_not_show() {
        assert!(!show(9999) && clean(9999).is_none());
    }
}

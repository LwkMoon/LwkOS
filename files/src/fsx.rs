//! File system layer. Everything here that touches the disk runs on a worker
//! thread; the UI only receives finished results through channels.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use eframe::egui;

// Drives, times and everything else that each system does in its own way.
#[cfg(not(windows))]
#[path = "linux/disk.rs"]
mod disk;
#[cfg(windows)]
#[path = "disk.rs"]
mod disk;
pub use disk::*;

pub const ATTR_HIDDEN: u32 = 0x2;
pub const ATTR_SYSTEM: u32 = 0x4;
/// A link or junction: never walked through, they can loop forever.
pub const ATTR_LINK: u32 = 0x400;

/// What there is to know about a file without opening it.
pub struct Facts {
    pub is_dir: bool,
    pub size: u64,
    /// See `Entry::modified`.
    pub modified: u64,
    pub attrs: u32,
}

pub struct Entry {
    pub name: String,
    /// Lowercase name, used for sorting, filtering and type-ahead.
    pub lower: String,
    pub is_dir: bool,
    pub size: u64,
    /// Last write time as a Windows FILETIME (100 ns ticks since 1601).
    pub modified: u64,
    pub attrs: u32,
    /// Folder the item is in, for search results that come from many folders.
    /// None means the tab's own folder.
    pub dir: Option<Arc<Path>>,
}

impl Entry {
    pub fn hidden(&self) -> bool {
        self.attrs & (ATTR_HIDDEN | ATTR_SYSTEM) != 0
    }

    /// Lowercase extension without the dot, empty for folders.
    pub fn ext(&self) -> &str {
        if self.is_dir {
            return "";
        }
        match self.lower.rsplit_once('.') {
            Some((_, ext)) if !ext.is_empty() && ext.len() <= 12 => ext,
            _ => "",
        }
    }

    pub fn type_name(&self) -> String {
        if self.is_dir {
            "File folder".to_owned()
        } else {
            let ext = self.ext();
            if ext.is_empty() {
                "File".to_owned()
            } else {
                format!("{} File", ext.to_uppercase())
            }
        }
    }
}

pub enum LoadMsg {
    Batch(Vec<Entry>),
    Done(Option<String>),
}

/// Reads a directory on a worker thread and streams the entries back in
/// batches, so huge folders start showing immediately.
pub fn spawn_list(path: PathBuf, generation: u64, tx: Sender<(u64, LoadMsg)>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let read = match std::fs::read_dir(&path) {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send((generation, LoadMsg::Done(Some(e.to_string()))));
                ctx.request_repaint();
                return;
            }
        };
        let mut batch = Vec::with_capacity(256);
        let mut last_send = Instant::now();
        let mut first = true;
        for item in read.flatten() {
            // On Windows the metadata comes from the directory listing itself,
            // so this does not cost an extra disk access per file.
            let Some(Facts { is_dir, size, modified, attrs }) = facts(&item) else { continue };
            let name = item.file_name().to_string_lossy().into_owned();
            let lower = name.to_lowercase();
            batch.push(Entry { name, lower, is_dir, size, modified, attrs, dir: None });
            let limit = if first { 200 } else { 4000 };
            if batch.len() >= limit || last_send.elapsed() > Duration::from_millis(60) {
                if tx.send((generation, LoadMsg::Batch(std::mem::take(&mut batch)))).is_err() {
                    return;
                }
                ctx.request_repaint();
                last_send = Instant::now();
                first = false;
            }
        }
        if !batch.is_empty() {
            let _ = tx.send((generation, LoadMsg::Batch(batch)));
        }
        let _ = tx.send((generation, LoadMsg::Done(None)));
        ctx.request_repaint();
    });
}

/// Searches a folder and everything below it for names matching the query
/// (plain text, or a pattern with * and ?). Folders closest to the root are
/// searched first, results stream back as they are found, and cancel stops
/// the walk as soon as the user navigates away.
pub fn spawn_search(
    root: PathBuf,
    query: String,
    inside: bool,
    generation: u64,
    tx: Sender<(u64, LoadMsg)>,
    ctx: egui::Context,
    cancel: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let matcher = NameMatcher::new(&query);
        // Names come first, because they are quick. Then the files are opened.
        let words = query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let inside = inside && !matcher.glob && words.chars().count() > 2;
        let mut closed = Vec::new();
        let mut queue = std::collections::VecDeque::from([root]);
        let mut batch = Vec::new();
        let mut last_send = Instant::now();
        while let Some(dir) = queue.pop_front() {
            if cancel.load(AtomicOrdering::Relaxed) {
                return;
            }
            let Ok(read) = std::fs::read_dir(&dir) else { continue };
            let shared: Arc<Path> = Arc::from(dir.as_path());
            for item in read.flatten() {
                let Some(Facts { is_dir, size, modified, attrs }) = facts(&item) else { continue };
                let name = item.file_name().to_string_lossy().into_owned();
                let lower = name.to_lowercase();
                // Don't follow junctions and links: they can loop forever.
                if is_dir && attrs & ATTR_LINK == 0 && !no_search(&item.path()) {
                    queue.push_back(item.path());
                }
                if matcher.matches(&lower) {
                    batch.push(Entry { name, lower, is_dir, size, modified, attrs, dir: Some(shared.clone()) });
                } else if inside && !is_dir && closed.len() < 60_000 && crate::inside::readable(&lower, size) {
                    closed.push(Entry { name, lower, is_dir, size, modified, attrs, dir: Some(shared.clone()) });
                }
            }
            if !batch.is_empty() && last_send.elapsed() > Duration::from_millis(150) {
                if tx.send((generation, LoadMsg::Batch(std::mem::take(&mut batch)))).is_err() {
                    return;
                }
                ctx.request_repaint();
                last_send = Instant::now();
            }
        }
        if !batch.is_empty() {
            let _ = tx.send((generation, LoadMsg::Batch(batch)));
            ctx.request_repaint();
        }
        for e in closed {
            if cancel.load(AtomicOrdering::Relaxed) {
                return;
            }
            let there = e.dir.as_ref().is_some_and(|d| crate::inside::has(&d.join(&e.name), &e.lower, &words));
            if there {
                if tx.send((generation, LoadMsg::Batch(vec![e]))).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
        let _ = tx.send((generation, LoadMsg::Done(None)));
        ctx.request_repaint();
    });
}

/// Matches lowercase names against a search: "report" finds names containing
/// it, "*.mp4" or "img_??.jpg" work like in Explorer.
pub struct NameMatcher {
    pattern: Vec<char>,
    glob: bool,
    text: String,
}

impl NameMatcher {
    pub fn new(query: &str) -> Self {
        let q = query.trim().to_lowercase();
        let glob = q.contains('*') || q.contains('?');
        Self { pattern: q.chars().collect(), glob, text: q }
    }

    pub fn matches(&self, name: &str) -> bool {
        if self.glob { glob_match(&self.pattern, &name.chars().collect::<Vec<_>>()) } else { name.contains(&self.text) }
    }
}

fn glob_match(p: &[char], s: &[char]) -> bool {
    // Classic two pointer wildcard match with backtracking on '*'.
    let (mut pi, mut si) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while si < s.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = si;
            pi += 1;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Case-insensitive natural order: "file2" sorts before "file10".
/// Both inputs are expected to be lowercase already.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        match (a.first(), b.first()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let an = a.iter().take_while(|c| c.is_ascii_digit()).count();
                let bn = b.iter().take_while(|c| c.is_ascii_digit()).count();
                let (ad, ar) = a.split_at(an);
                let (bd, br) = b.split_at(bn);
                let at = trim_zeros(ad);
                let bt = trim_zeros(bd);
                let ord = at.len().cmp(&bt.len()).then_with(|| at.cmp(bt)).then_with(|| an.cmp(&bn));
                if ord != Ordering::Equal {
                    return ord;
                }
                a = ar;
                b = br;
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(y);
                }
                a = &a[1..];
                b = &b[1..];
            }
        }
    }
}

/// A time the way people say it: today and yesterday by their names.
pub fn say_time(time: u64) -> String {
    const DAY: u64 = 24 * 3600 * 10_000_000;
    let (text, now) = (format_time(time), now());
    let Some((day, clock)) = text.split_once("  ") else { return text };
    let same = |other: u64| format_time(other).starts_with(day);
    if same(now) {
        format!("Today  {clock}")
    } else if same(now.saturating_sub(DAY)) {
        format!("Yesterday  {clock}")
    } else {
        text
    }
}

/// 546602 is hard to read, 546,602 is not.
pub fn commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_times_and_numbers_like_people() {
        const DAY: u64 = 24 * 3600 * 10_000_000;
        assert!(say_time(now()).starts_with("Today  "));
        assert!(say_time(now() - 9 * DAY).starts_with("20"));
        assert_eq!(say_time(0), "");
        assert_eq!([0, 999, 1000, 546_602, 1_234_567].map(commas), ["0", "999", "1,000", "546,602", "1,234,567"]);
    }

    #[test]
    fn natural_order_puts_numbers_in_counting_order() {
        let mut v = vec!["file10", "file2", "file1", "file02", "a", "file"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["a", "file", "file1", "file2", "file02", "file10"]);
    }

    #[test]
    fn natural_order_handles_mixed_text() {
        assert_eq!(natural_cmp("img 9.jpg", "img 10.jpg"), Ordering::Less);
        assert_eq!(natural_cmp("v1.10", "v1.9"), Ordering::Greater);
        assert_eq!(natural_cmp("same", "same"), Ordering::Equal);
    }

    #[test]
    fn search_matches_text_and_wildcards() {
        let m = NameMatcher::new("Report");
        assert!(m.matches("annual report 2026.pdf"));
        assert!(!m.matches("notes.txt"));
        let g = NameMatcher::new("*.MP4");
        assert!(g.matches("holiday.mp4"));
        assert!(!g.matches("holiday.mp4.part"));
        let q = NameMatcher::new("img_??.jpg");
        assert!(q.matches("img_01.jpg"));
        assert!(!q.matches("img_001.jpg"));
        assert!(NameMatcher::new("*").matches("anything"));
        assert!(NameMatcher::new("a*b*c").matches("axxbyyc"));
        assert!(!NameMatcher::new("a*b*c").matches("axxbyy"));
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.00 KB");
        assert_eq!(format_size(734_003_200), "700 MB");
    }
}

fn trim_zeros(d: &[u8]) -> &[u8] {
    let start = d.iter().position(|&c| c != b'0').unwrap_or(d.len());
    &d[start..]
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if v >= 100.0 {
        format!("{v:.0} {}", UNITS[u])
    } else if v >= 10.0 {
        format!("{v:.1} {}", UNITS[u])
    } else {
        format!("{v:.2} {}", UNITS[u])
    }
}

// ---------------------------------------------------------------------------
// Drives and known folders

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Optical,
    #[cfg_attr(not(windows), allow(dead_code))]
    Other,
}

#[derive(Clone)]
pub struct Drive {
    pub root: PathBuf,
    pub letter: char,
    pub label: String,
    pub kind: DriveKind,
    pub total: u64,
    pub free: u64,
    /// Its name for the system, if it can be taken out or has to be opened
    /// first. Empty on Windows.
    pub device: String,
}

impl Drive {
    pub fn display(&self) -> String {
        if self.letter == '\0' { self.label.clone() } else { format!("{} ({}:)", self.label, self.letter) }
    }

    /// A stick that is plugged in, but not opened yet.
    pub fn asleep(&self) -> bool {
        !self.device.is_empty() && self.root.as_os_str() == self.device.as_str()
    }

    pub fn can_eject(&self) -> bool {
        !self.device.is_empty() && !self.asleep() && matches!(self.kind, DriveKind::Removable | DriveKind::Optical)
    }
}

#[derive(Clone)]
pub struct KnownFolder {
    pub name: &'static str,
    pub path: PathBuf,
    pub glyph: &'static str,
}

pub enum SysMsg {
    Known(Vec<KnownFolder>),
    Drives(Vec<Drive>),
    /// A stick was opened, and this is where.
    Mounted(Result<PathBuf, String>),
}

/// Loads the quick access folders and the drive list in the background.
pub fn spawn_sys(tx: Sender<SysMsg>, ctx: egui::Context, with_known: bool) {
    std::thread::spawn(move || {
        if with_known {
            let _ = tx.send(SysMsg::Known(known_folders()));
            ctx.request_repaint();
        }
        let _ = tx.send(SysMsg::Drives(drives()));
        ctx.request_repaint();
    });
}

//! The shelf in the notch: files that wait there until they are dragged on.
//! Only their places are kept, the files stay where they are.

use crate::icons;
use crate::music::file;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, thread};
use tiny_skia::Pixmap;

pub const KEPT: usize = 30;
/// What a list of files is called when it is dragged.
pub const LIST: &str = "text/uri-list";
const LARGEST: u64 = 24 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub path: PathBuf,
    pub folder: bool,
    /// What it looks like, if it is a picture.
    pub small: Option<Pixmap>,
}

impl Held {
    /// None if there is no such file.
    pub fn new(path: PathBuf) -> Option<Self> {
        let about = fs::metadata(&path).ok()?;
        let ending = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
        let picture = about.is_file() && about.len() < LARGEST && ["png", "jpg", "jpeg"].contains(&ending.as_str());
        let small = if picture { fs::read(&path).ok().and_then(|data| icons::decoded(&data)) } else { None };
        Some(Self { folder: about.is_dir(), small, path })
    }

    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or(self.path.as_os_str()).to_string_lossy().into_owned()
    }

    /// `PDF` or `ZIP`, for its tile.
    pub fn ending(&self) -> String {
        let ending = self.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
        if (1..=4).contains(&ending.chars().count()) { ending } else { String::new() }
    }

    /// Its address, as other apps want it.
    pub fn address(&self) -> String {
        let mut out = String::from("file://");
        for byte in self.path.to_string_lossy().bytes() {
            if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
                out.push(byte.into());
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    }
}

fn paths(list: &str) -> Vec<PathBuf> {
    list.lines().filter_map(|line| file(line.trim())).map(PathBuf::from).collect()
}

/// A link from a page. LwkGet knows what to do with it.
fn links(list: &str) -> Vec<String> {
    let web = |l: &&str| ["https://", "http://", "magnet:?"].iter().any(|s| l.starts_with(s)) && l.len() < 4096;
    list.lines().map(str::trim).filter(web).map(str::to_string).collect()
}

/// Waits for what another app dropped: its files, and its links.
pub fn receive(from: &mut UnixStream) -> io::Result<(Vec<PathBuf>, Vec<String>)> {
    from.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut list = Vec::new();
    from.take(1 << 20).read_to_end(&mut list)?;
    let list = String::from_utf8_lossy(&list);
    Ok((paths(&list), links(&list)))
}

/// The new ones come first, and nothing is there twice.
pub fn keep(all: &mut Vec<Held>, new: Vec<Held>) {
    all.retain(|old| new.iter().all(|n| n.path != old.path));
    all.splice(0..0, new);
    all.truncate(KEPT);
}

fn place() -> PathBuf {
    crate::settings::dir().join("shelf.json")
}

/// What was there before the restart.
pub fn load() -> Vec<PathBuf> {
    fs::read_to_string(place()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(all: &[Held]) {
    let list: Vec<&Path> = all.iter().map(|h| h.path.as_path()).collect();
    let Ok(text) = serde_json::to_string(&list) else { return };
    let (to, new) = (place(), place().with_extension("new"));
    let written = fs::create_dir_all(crate::settings::dir()).and_then(|_| fs::write(&new, text)).and_then(|_| fs::rename(new, to));
    if let Err(e) = written {
        eprintln!("cannot keep the shelf: {e}");
    }
}

/// Writes the list for the app that takes it. It may be slow, so on its own thread.
pub fn give(mut to: impl io::Write + Send + 'static, text: String) {
    thread::spawn(move || {
        if let Err(e) = to.write_all(text.as_bytes()) {
            eprintln!("cannot hand over the file: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(path: &str) -> Held {
        Held { path: path.into(), folder: false, small: None }
    }

    #[test]
    fn addresses_go_there_and_back() {
        let one = held("/home/lwk/A b/50% ü#.png");
        assert_eq!(one.address(), "file:///home/lwk/A%20b/50%25%20%C3%BC%23.png");
        let list = format!("# a list\r\n{}\r\nhttps://example.org/a.png\r\n{}\r\n", one.address(), held("/tmp/b").address());
        assert_eq!(paths(&list), [one.path, "/tmp/b".into()]);
        assert_eq!(links(&list), ["https://example.org/a.png"]);
    }

    #[test]
    fn tiles_say_what_it_is() {
        assert_eq!((held("/a/b.pdf").name(), held("/a/b.pdf").ending()), ("b.pdf".into(), "PDF".into()));
        assert_eq!(held("/a/b").ending(), "");
        assert_eq!(held("/a/b.download").ending(), "");
        assert!(Held::new("/there/is/no/file".into()).is_none());
        assert!(Held::new(std::env::temp_dir()).unwrap().folder);
    }

    #[test]
    fn nothing_is_there_twice() {
        let mut all = vec![held("/a"), held("/b"), held("/c")];
        keep(&mut all, vec![held("/d"), held("/b")]);
        assert_eq!(all, ["/d", "/b", "/a", "/c"].map(held));
        keep(&mut all, (0..50).map(|i| held(&format!("/{i}"))).collect());
        assert_eq!(all.len(), KEPT);
    }
}

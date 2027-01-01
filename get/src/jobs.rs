//! The list of downloads, and what may run when. It is a file, so nothing is lost
//! when the power goes.

use crate::names;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    File,
    /// A video or a song from a page.
    Media,
    Torrent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Waits,
    Runs,
    Paused,
    Done,
    Failed,
}

/// How a video or a song should be.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    /// Only the sound of it.
    pub audio: bool,
    /// At most that many lines. 0 is the best there is.
    pub quality: u32,
    /// mp4, mkv, webm, mp3, m4a, opus, flac, wav.
    pub format: String,
    /// Languages of the subtitles, like "en,ur".
    pub subs: String,
    /// "1:00-2:30": only that part.
    pub part: String,
    /// All videos of the list, not only this one.
    pub all: bool,
}

impl Default for Shape {
    fn default() -> Self {
        Self { audio: false, quality: 0, format: "mp4".into(), subs: String::new(), part: String::new(), all: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub id: u64,
    pub url: String,
    pub kind: Kind,
    pub state: State,
    pub name: String,
    pub folder: PathBuf,
    /// Where it is in the end. Empty until that is known.
    pub file: PathBuf,
    /// Whether the name was picked, and is not a guess.
    pub named: bool,
    pub size: u64,
    pub got: u64,
    pub why: String,
    pub shape: Shape,
    /// Only the browser sets these.
    pub headers: Vec<String>,
    pub parts: String,
    pub tag: String,
    /// The picture of it, a name in our own folder.
    pub picture: String,
    /// The SHA-256 it must have.
    pub sha: String,
    pub added: u64,
    pub ended: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub folder: PathBuf,
    /// Videos go to Videos, songs to Music, and so on, all inside of that folder.
    pub rooms: bool,
    pub at_once: usize,
    pub wires: usize,
    /// Kilobytes in a second, for everything. 0 is as fast as it goes.
    pub limit: u64,
    /// Only between these hours, like 1 and 7. The same hour twice means always.
    pub from: u32,
    pub to: u32,
    /// When all is there: "", "sleep", "off", or "run".
    pub then: String,
    pub run: String,
    pub shape: Shape,
    /// Cuts out what somebody was paid to say.
    pub sponsor: bool,
    /// A browser whose sign-in may be used for videos that need one.
    pub cookies: String,
    /// The button in the browser may talk to it.
    pub browser: bool,
    /// Others in the same Wi-Fi may offer files.
    pub near: bool,
    pub notify: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            folder: downloads(),
            rooms: false,
            at_once: 3,
            wires: 16,
            limit: 0,
            from: 0,
            to: 0,
            then: String::new(),
            run: String::new(),
            shape: Shape::default(),
            sponsor: false,
            cookies: String::new(),
            browser: false,
            near: false,
            notify: true,
        }
    }
}

impl Rules {
    /// What somebody typed may be anything.
    pub fn sane(mut self) -> Self {
        self.at_once = self.at_once.clamp(1, 10);
        self.wires = self.wires.clamp(1, 32);
        (self.from, self.to) = (self.from % 24, self.to % 24);
        if !self.folder.is_absolute() {
            self.folder = downloads();
        }
        self
    }

    pub fn open(&self, hour: u32) -> bool {
        match self.from.cmp(&self.to) {
            std::cmp::Ordering::Equal => true,
            std::cmp::Ordering::Less => (self.from..self.to).contains(&hour),
            std::cmp::Ordering::Greater => hour >= self.from || hour < self.to,
        }
    }

    pub fn room(&self, kind: Kind, name: &str, audio: bool) -> PathBuf {
        let room = match kind {
            _ if !self.rooms => None,
            Kind::Media => Some(if audio { "Music" } else { "Videos" }),
            Kind::Torrent => Some("Torrents"),
            Kind::File => names::room(name),
        };
        room.map_or_else(|| self.folder.clone(), |r| self.folder.join(r))
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from)
}

/// What the system calls it. In other languages it has another name.
fn downloads() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home().join(".config"), PathBuf::from);
    let text = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let line = text.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")).map(|v| v.trim_matches('"').to_string());
    match line {
        Some(l) if l.starts_with("$HOME/") && l.len() > 6 => home().join(&l[6..]),
        Some(l) if l.starts_with('/') => l.into(),
        _ => home().join("Downloads"),
    }
}

/// The next ones that may begin.
pub fn next(jobs: &[Job], rules: &Rules, hour: u32) -> Vec<u64> {
    if !rules.open(hour) {
        return Vec::new();
    }
    let runs = jobs.iter().filter(|j| j.state == State::Runs).count();
    jobs.iter().filter(|j| j.state == State::Waits).take(rules.at_once.saturating_sub(runs)).map(|j| j.id).collect()
}

/// What kind of thing an address is, as far as it says so itself.
pub fn guess(url: &str) -> Option<Kind> {
    let low = url.to_lowercase();
    let bare = low.split(['?', '#']).next().unwrap_or("");
    if low.starts_with("magnet:") || bare.ends_with(".torrent") {
        Some(Kind::Torrent)
    } else if bare.ends_with(".m3u8") || bare.ends_with(".mpd") {
        Some(Kind::Media)
    } else if low.starts_with("ftp") || !["other", "picture"].contains(&names::kind(&names::of_url(url))) && !page(&low) {
        Some(Kind::File)
    } else {
        None
    }
}

/// Addresses that end like a file and still are a page.
fn page(low: &str) -> bool {
    ["youtube.com/", "youtu.be/", "instagram.com/", "tiktok.com/", "wikipedia.org/wiki/", "archive.org/details/"]
        .iter()
        .any(|h| low.contains(h))
        || low.ends_with(".com")
        || low.ends_with(".com/")
}

/// The addresses in a text somebody pasted.
pub fn links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || "<>\"".contains(c)) {
        let word = word.trim_end_matches([',', ';']);
        let low = word.to_lowercase();
        let full = ["http://", "https://", "ftp://", "ftps://", "magnet:?"].iter().any(|s| low.starts_with(s) && word.len() > s.len());
        let url = if full {
            word.to_string()
        } else if !word.contains("://")
            && !word.contains('@')
            && word.split('/').next().is_some_and(|h| {
                h.contains('.')
                    && !h.starts_with('.')
                    && !h.ends_with('.')
                    && h.rsplit('.').next().is_some_and(|t| t.len() > 1 && t.chars().all(|c| c.is_ascii_alphabetic()))
            })
            && text.split_whitespace().count() == 1
        {
            format!("https://{word}")
        } else {
            continue;
        };
        if !out.contains(&url) {
            out.push(url);
        }
    }
    out
}

/// Writes it so that there is always a whole one, and only for your eyes.
pub fn keep(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let new = path.with_extension("new");
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    let mut file = how.open(&new)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(new, path)
}

/// "1:02:30" in seconds. None if it is none.
pub fn seconds(text: &str) -> Option<u64> {
    let bits: Vec<&str> = text.trim().split(':').collect();
    if bits.len() > 3 {
        return None;
    }
    bits.iter().try_fold(0u64, |all, b| Some(all * 60 + b.parse::<u64>().ok().filter(|n| *n < 100_000)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: u64, state: State) -> Job {
        Job { id, state, ..Job::default() }
    }

    #[test]
    fn so_many_at_once_and_only_at_night() {
        let jobs = [
            job(1, State::Runs),
            job(2, State::Done),
            job(3, State::Waits),
            job(4, State::Paused),
            job(5, State::Waits),
            job(6, State::Waits),
        ];
        let mut rules = Rules { at_once: 3, ..Rules::default() };
        assert_eq!(next(&jobs, &rules, 12), [3, 5]);
        rules.at_once = 1;
        assert!(next(&jobs, &rules, 12).is_empty());
        (rules.at_once, rules.from, rules.to) = (9, 23, 7);
        assert!(next(&jobs, &rules, 12).is_empty() && next(&jobs, &rules, 7).is_empty());
        assert_eq!(next(&jobs, &rules, 23).len() + next(&jobs, &rules, 3).len(), 6);
        (rules.from, rules.to) = (1, 7);
        assert!(rules.open(1) && rules.open(6) && !rules.open(7) && !rules.open(0));
    }

    #[test]
    fn knows_what_an_address_is() {
        for (url, kind) in [
            ("magnet:?xt=urn:btih:abc", Some(Kind::Torrent)),
            ("https://a.de/x.torrent?y", Some(Kind::Torrent)),
            ("https://a.de/live/index.m3u8?token=1", Some(Kind::Media)),
            ("https://a.de/debian.iso", Some(Kind::File)),
            ("ftp://a.de/thing", Some(Kind::File)),
            ("https://www.youtube.com/watch?v=x.mp4", None),
            ("https://a.de/article", None),
            ("https://example.com", None),
        ] {
            assert_eq!(guess(url), kind, "{url}");
        }
    }

    #[test]
    fn finds_the_links_in_a_text() {
        assert_eq!(links("look: https://a.de/x, and <ftp://b.de/y> https://a.de/x"), ["https://a.de/x", "ftp://b.de/y"]);
        assert_eq!(links(" youtube.com/watch?v=1 "), ["https://youtube.com/watch?v=1"]);
        for none in ["hello you", "a.b said", "me@mail.com", "3.14", "https://", "file:///etc/passwd", "javascript:alert(1)"] {
            assert!(links(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn rooms_and_times() {
        let rules = Rules { folder: "/d".into(), rooms: true, ..Rules::default() };
        assert_eq!(rules.room(Kind::File, "a.pdf", false), Path::new("/d/Documents"));
        assert_eq!(rules.room(Kind::File, "a", false), Path::new("/d"));
        assert_eq!(rules.room(Kind::Media, "", true), Path::new("/d/Music"));
        assert_eq!(
            (seconds("1:02:30"), seconds("90"), seconds("a"), seconds("1:2:3:4"), seconds("")),
            (Some(3750), Some(90), None, None, None)
        );
    }

    #[test]
    fn an_older_list_still_opens() {
        let j: Job = serde_json::from_str(r#"{"id":3,"url":"x","state":"paused","new":1}"#).unwrap();
        assert_eq!((j.id, j.state, j.shape.format.as_str()), (3, State::Paused, "mp4"));
    }
}

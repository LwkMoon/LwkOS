//! What was copied lately. It is only kept in memory and gone after a restart.

use crate::icons;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tiny_skia::Pixmap;

/// How many are kept.
pub const KEPT: usize = 30;
const LONGEST: u64 = 1 << 20;
const LARGEST: u64 = 24 << 20;
/// Password managers put this next to what nobody should keep.
const SECRET: &str = "x-kde-passwordManagerHint";
const TEXTS: [&str; 4] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING"];
const PICTURE: &str = "image/png";

#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    Text(String),
    /// The file, and a small one to look at.
    Picture(Arc<Vec<u8>>, Pixmap),
}

/// The kind to ask for. None if it is a secret, or nothing for this list.
pub fn kind(kinds: &[String]) -> Option<&'static str> {
    let has = |k: &str| kinds.iter().any(|own| own == k);
    if has(SECRET) {
        return None;
    }
    TEXTS.into_iter().chain([PICTURE]).find(|k| has(k))
}

/// Waits for what the app sends. None if it is empty or endless.
pub fn receive(from: &mut UnixStream, kind: &str) -> io::Result<Option<Clip>> {
    from.set_read_timeout(Some(Duration::from_secs(5)))?;
    let most = if kind == PICTURE { LARGEST } else { LONGEST };
    let mut data = Vec::new();
    from.take(most + 1).read_to_end(&mut data)?;
    if data.len() as u64 > most {
        return Ok(None);
    }
    if kind == PICTURE {
        return Ok(icons::decoded(&data).map(|small| Clip::Picture(Arc::new(data), small)));
    }
    let text = String::from_utf8_lossy(&data).into_owned();
    Ok((!text.trim().is_empty()).then_some(Clip::Text(text)))
}

impl Clip {
    /// Copies it again.
    pub fn copy(&self) -> io::Result<()> {
        let (kind, data) = match self {
            Clip::Text(text) => ("text/plain", text.as_bytes()),
            Clip::Picture(data, _) => (PICTURE, data.as_slice()),
        };
        let mut command = Command::new("wl-copy");
        let mut child = command.args(["--type", kind]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        if let Some(mut to) = child.stdin.take() {
            to.write_all(data)?;
        }
        child.wait().map(drop)
    }

    /// In one line, and how much there is.
    pub fn about(&self) -> (String, String) {
        let Clip::Text(text) = self else { return ("Picture".into(), String::new()) };
        let head: String = text.split_whitespace().flat_map(|w| [w, " "]).flat_map(str::chars).take(200).collect();
        let (lines, letters) = (text.trim_end().lines().count(), text.trim().chars().count());
        let much = match (lines, letters) {
            (2.., _) => format!("{lines} lines"),
            (_, 1) => "1 character".into(),
            (_, n) => format!("{n} characters"),
        };
        (head.trim_end().into(), much)
    }
}

/// The newest is the first, and nothing is there twice.
pub fn keep(all: &mut Vec<Clip>, new: Clip) {
    all.retain(|c| *c != new);
    all.insert(0, new);
    all.truncate(KEPT);
}

/// The one link in it, if that is a video, a torrent or a file to keep.
pub fn worth(text: &str) -> Option<&str> {
    const PLACES: [&str; 16] = [
        "youtube.com/watch",
        "youtube.com/shorts/",
        "youtu.be/",
        "instagram.com/reel",
        "instagram.com/p/",
        "tiktok.com/",
        "vm.tiktok.com/",
        "twitter.com/",
        "x.com/",
        "facebook.com/watch",
        "fb.watch/",
        "vimeo.com/",
        "soundcloud.com/",
        "dailymotion.com/video",
        "twitch.tv/",
        "streamable.com/",
    ];
    const ENDS: [&str; 20] = [
        "zip", "7z", "rar", "gz", "xz", "zst", "iso", "exe", "msi", "deb", "appimage", "apk", "mp4", "mkv", "webm", "mp3", "flac", "pdf",
        "epub", "torrent",
    ];
    let link = text.trim();
    if link.len() > 2000 || link.contains(char::is_whitespace) {
        return None;
    }
    let low = link.to_lowercase();
    if low.starts_with("magnet:?") {
        return Some(link);
    }
    let rest = low.strip_prefix("https://").or_else(|| low.strip_prefix("http://"))?;
    let rest = ["www.", "m."].iter().find_map(|w| rest.strip_prefix(w)).unwrap_or(rest);
    let (host, path) = rest.split(['?', '#']).next()?.split_once('/')?;
    let video = PLACES.iter().any(|p| rest.starts_with(p) && rest.len() > p.len())
        // Only a post has a video, not somebody's page.
        && (!["twitter.com", "x.com"].contains(&host) || path.contains("/status/"));
    let file = path.rsplit('/').next().and_then(|n| n.rsplit_once('.')).is_some_and(|(_, end)| ENDS.contains(&end));
    (video || file).then_some(link)
}

/// Asks in the notch whether LwkGet should have it. Once for each.
pub fn offer(text: &str) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let Some(link) = worth(text).map(String::from) else { return };
    if LAST.lock().is_ok_and(|mut last| std::mem::replace(&mut *last, link.clone()) == link) {
        return;
    }
    std::thread::spawn(move || {
        let short: String = link.chars().take(90).collect();
        let said = std::process::Command::new("notify-send")
            .args(["-a", "LwkGet", "-i", "folder-download", "-t", "9000", "-A", "get=Download", "Get what you copied?", &short])
            .output();
        if said.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "get") {
            let _ = std::process::Command::new("lwkget").arg(link).status();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(data: &[u8], kind: &str) -> Option<Clip> {
        let (mut here, mut there) = UnixStream::pair().unwrap();
        let data = data.to_vec();
        let app = std::thread::spawn(move || drop(there.write_all(&data)));
        let clip = receive(&mut here, kind).unwrap();
        drop(here);
        app.join().unwrap();
        clip
    }

    #[test]
    fn what_is_worth_a_download() {
        for yes in [
            "https://www.youtube.com/watch?v=abc",
            " https://youtu.be/abc ",
            "https://www.instagram.com/reel/DhoPu4/?x=1",
            "https://x.com/moon/status/123",
            "https://a.org/b/Big%20File.ZIP?token=1",
            "magnet:?xt=urn:btih:1",
        ] {
            assert_eq!(worth(yes), Some(yes.trim()), "{yes}");
        }
        for no in [
            "https://www.youtube.com/",
            "https://x.com/moon",
            "https://a.org/",
            "https://a.org/page.html",
            "see https://youtu.be/abc",
            "zip",
            "",
        ] {
            assert_eq!(worth(no), None, "{no}");
        }
    }

    #[test]
    fn passwords_are_left_alone() {
        let kinds = |all: &[&str]| all.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        assert_eq!(kind(&kinds(&["text/html", "UTF8_STRING", "image/png"])), Some("UTF8_STRING"));
        assert_eq!(kind(&kinds(&["text/html", "image/png"])), Some("image/png"));
        assert_eq!(kind(&kinds(&["text/plain", SECRET])), None);
        assert_eq!(kind(&kinds(&["application/x-secret"])), None);
    }

    #[test]
    fn texts_and_pictures_arrive() {
        assert_eq!(sent(b"  two\nlines ", "text/plain"), Some(Clip::Text("  two\nlines ".into())));
        assert_eq!(sent(b" \n ", "text/plain"), None);
        assert_eq!(sent(&vec![b'a'; LONGEST as usize + 1], "text/plain"), None);
        assert_eq!(sent(b"no picture", PICTURE), None);
    }

    #[test]
    fn nothing_is_there_twice() {
        let mut all = Vec::new();
        let text = |t: &str| Clip::Text(t.into());
        for t in ["a", "b", "a"] {
            keep(&mut all, text(t));
        }
        assert_eq!(all, [text("a"), text("b")]);
        (0..50).for_each(|i| keep(&mut all, text(&i.to_string())));
        assert_eq!((all.len(), &all[0]), (KEPT, &text("49")));
    }

    #[test]
    fn long_texts_fit_in_a_line() {
        let about = |t: &str| Clip::Text(t.into()).about();
        assert_eq!(about(" one\n  two \n"), ("one two".into(), "2 lines".into()));
        assert_eq!(about("a"), ("a".into(), "1 character".into()));
        assert_eq!(about(&"word ".repeat(500)).0.len(), 199);
    }
}

//! Torrents and magnet links, with aria2. It stops giving when it has everything.

use crate::fetch::{self, End, Live, look, put};
use crate::jobs::{Job, Rules};
use crate::media::{end, group};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

/// Next to where it goes, so that moving it costs nothing.
pub fn nest(job: &Job) -> PathBuf {
    job.folder.join(format!(".lwkget-{}", job.id))
}

/// What is in it: its name, and each file with its size.
pub type Inside = (String, Vec<(String, u64)>);

/// Looks into a torrent. A magnet has to ask others for that first, which may take a moment.
pub fn inside(url: &str) -> Option<Inside> {
    if !url.to_lowercase().starts_with("magnet:") {
        return read(&fetch::bytes(url, &[], 16 << 20).ok()?.0);
    }
    let room = std::env::temp_dir().join(format!("lwkget-look-{}-{}", std::process::id(), ROUND.fetch_add(1, Relaxed)));
    std::fs::create_dir_all(&room).ok()?;
    let mut c = Command::new("aria2c");
    c.args([
        "--no-conf=true",
        "--bt-metadata-only=true",
        "--bt-save-metadata=true",
        "--enable-dht=true",
        "--stop=18",
        "--quiet=true",
        "--dir",
    ]);
    let _ = c.arg(&room).arg("--").arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let file = std::fs::read_dir(&room).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "torrent"));
    let said = file.and_then(|f| std::fs::read(f).ok()).and_then(|b| read(&b));
    let _ = std::fs::remove_dir_all(&room);
    said
}

static ROUND: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The way torrents are written down: i7e, 4:moon, l...e and d...e.
enum Word<'a> {
    Number(u64),
    Text(&'a [u8]),
    List(Vec<Word<'a>>),
    Book(Vec<(&'a [u8], Word<'a>)>),
}

impl<'a> Word<'a> {
    fn read(from: &mut &'a [u8], deep: u8) -> Option<Self> {
        let first = *from.first()?;
        if deep > 20 {
            return None;
        }
        if first.is_ascii_digit() {
            let at = from.iter().take(12).position(|b| *b == b':')?;
            let long: usize = std::str::from_utf8(&from[..at]).ok()?.parse().ok()?;
            let text = from.get(at + 1..(at + 1).checked_add(long)?)?;
            *from = &from[at + 1 + long..];
            return Some(Self::Text(text));
        }
        *from = &from[1..];
        match first {
            b'i' => {
                let at = from.iter().take(24).position(|b| *b == b'e')?;
                let n = std::str::from_utf8(&from[..at]).ok()?.parse::<i64>().ok()?;
                *from = &from[at + 1..];
                Some(Self::Number(n.max(0) as u64))
            }
            b'l' | b'd' => {
                let (mut list, mut book) = (Vec::new(), Vec::new());
                while *from.first()? != b'e' {
                    let word = Self::read(from, deep + 1)?;
                    if first == b'l' {
                        list.push(word);
                    } else {
                        let Self::Text(key) = word else { return None };
                        book.push((key, Self::read(from, deep + 1)?));
                    }
                }
                *from = &from[1..];
                Some(if first == b'l' { Self::List(list) } else { Self::Book(book) })
            }
            _ => None,
        }
    }

    fn at(&self, key: &str) -> Option<&Self> {
        let Self::Book(b) = self else { return None };
        b.iter().find(|(k, _)| *k == key.as_bytes()).map(|(_, v)| v)
    }

    fn text(&self) -> Option<String> {
        let Self::Text(t) = self else { return None };
        Some(String::from_utf8_lossy(t).into_owned())
    }

    fn number(&self) -> Option<u64> {
        let Self::Number(n) = self else { return None };
        Some(*n)
    }
}

fn read(mut bytes: &[u8]) -> Option<Inside> {
    let all = Word::read(&mut bytes, 0)?;
    let info = all.at("info")?;
    let name = info.at("name.utf-8").or_else(|| info.at("name"))?.text()?;
    let Some(Word::List(files)) = info.at("files") else {
        let size = info.at("length")?.number()?;
        return Some((name.clone(), vec![(name, size)]));
    };
    let one = |f: &Word| {
        let Word::List(path) = f.at("path.utf-8").or_else(|| f.at("path"))? else { return None };
        Some((path.iter().filter_map(Word::text).collect::<Vec<_>>().join("/"), f.at("length")?.number()?))
    };
    // Their numbers count, so a broken one makes all of it useless.
    Some((name, files.iter().map(one).collect::<Option<Vec<_>>>()?))
}

/// "1,3,4": the files that were picked.
fn picked(text: &str) -> Option<&str> {
    Some(text).filter(|t| !t.is_empty() && t.split(',').all(|n| n.parse::<u32>().is_ok_and(|n| n > 0)))
}

pub fn get(job: &Job, rules: &Rules, live: &Live) -> Result<End, String> {
    put(&live.word, "Looking for people who have it");
    let mut c = Command::new("aria2c");
    c.args([
        "--no-conf=true",
        "--seed-time=0",
        "--continue=true",
        "--file-allocation=none",
        "--summary-interval=1",
        "--console-log-level=error",
        "--enable-color=false",
    ]);
    c.args([
        "--follow-torrent=mem",
        "--bt-save-metadata=false",
        "--enable-dht=true",
        "--bt-enable-lpd=false",
        "--auto-file-renaming=false",
        "--max-connection-per-server=16",
    ]);
    c.arg(format!("--max-overall-download-limit={}K", rules.limit)).arg("--max-overall-upload-limit=100K");
    c.arg("--dir").arg(nest(job));
    if let Some(only) = picked(&job.shape.part) {
        c.arg(format!("--select-file={only}")).arg("--bt-remove-unselected-file=true");
    }
    c.arg("--").arg(&job.url);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = group(c)?;
    let (send, lines) = std::sync::mpsc::channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            BufReader::new(out).split(b'\n').map_while(Result::ok).try_for_each(|l| send.send(String::from_utf8_lossy(&l).into_owned()))
        });
    }
    let mut why = String::new();
    let mut all = false;
    loop {
        match lines.recv_timeout(Duration::from_millis(200)) {
            // It has everything, and would go on giving for ever.
            Ok(line) if line.trim().starts_with("[#") && line.contains(" SEED(") => {
                live.got.store(live.size.load(Relaxed), Relaxed);
                end(&mut child);
                all = true;
                break;
            }
            Ok(line) => hear(&line, live, &mut why),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
        if live.stop.load(Relaxed) {
            end(&mut child);
            return Ok(End::Stopped);
        }
    }
    let good = all || child.wait().is_ok_and(|s| s.success());
    put(&live.word, "");
    if good {
        // The first file in it. What belongs to the torrent is the folder below ours.
        if let Ok(below) = Path::new(&look(&live.tag)).strip_prefix(nest(job)) {
            if let Some(first) = below.components().next() {
                put(&live.tag, nest(job).join(first).to_string_lossy());
            }
        }
        return Ok(End::Done(fetch::About { name: None, mime: String::new(), size: live.size.load(Relaxed) }));
    }
    Err(if why.is_empty() { "The torrent did not work. Perhaps nobody has it any more.".into() } else { why })
}

fn hear(line: &str, live: &Live, why: &mut String) {
    let line = line.trim();
    if let Some(file) = line.strip_prefix("FILE: ") {
        // "/d/a/b.mkv (3more)", and the list of it while that is not known.
        let file = file.rsplit_once(" (").filter(|(_, r)| r.ends_with("more)")).map_or(file, |f| f.0);
        if !file.starts_with("[METADATA]") && !file.starts_with("[MEMORY]") {
            put(&live.tag, file);
        }
    } else if let Some(now) = line.strip_prefix("[#").and_then(|l| l.split_once(' ')).map(|l| l.1) {
        let mut seeds = 0;
        for word in now.trim_end_matches(']').split(' ') {
            if let Some((got, rest)) = word.split_once('/') {
                if let (Some(g), Some(s)) = (bytes(got), rest.split('(').next().and_then(bytes)) {
                    live.got.store(g, Relaxed);
                    live.size.store(s, Relaxed);
                }
            } else if let Some(n) = word.strip_prefix("CN:") {
                seeds = n.parse().unwrap_or(0);
            }
        }
        live.wires.store(seeds, Relaxed);
        put(&live.word, if seeds == 0 { "Looking for people who have it" } else { "" });
    } else if let Some((_, text)) = line.split_once("errorCode=") {
        *why = text.split_once(' ').map_or(text, |t| t.1).chars().take(200).collect();
    }
}

/// "1.2GiB"
fn bytes(text: &str) -> Option<u64> {
    let at = text.find(|c: char| c.is_ascii_alphabetic())?;
    let by: f64 = match &text[at..] {
        "B" => 1.0,
        "KiB" => 1024.0,
        "MiB" => 1_048_576.0,
        "GiB" => 1_073_741_824.0,
        "TiB" => 1_099_511_627_776.0,
        _ => return None,
    };
    Some((text[..at].replace(',', "").parse::<f64>().ok()? * by) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_into_a_torrent() {
        let many = b"d8:announce3:x:y4:infod5:filesld6:lengthi5e4:pathl4:docs5:a.txteed6:lengthi70e4:pathl5:b.mkveee4:name4:Moon12:piece lengthi16384eee";
        assert_eq!(read(many), Some(("Moon".into(), vec![("docs/a.txt".into(), 5), ("b.mkv".into(), 70)])));
        assert_eq!(read(b"d4:infod6:lengthi9e4:name5:a.isoee"), Some(("a.iso".into(), vec![("a.iso".into(), 9)])));
        for bad in [&b""[..], b"d4:infoe", b"99999999999:x", b"d4:infod4:name9:x", b"<html>", &[b'l'; 500]] {
            assert!(read(bad).is_none());
        }
        assert!(picked("1,3") == Some("1,3") && picked("").is_none() && picked("1;rm").is_none() && picked("1:00-2:30").is_none());
    }

    #[test]
    fn reads_what_aria_says() {
        let (live, mut why) = (Live::default(), String::new());
        for l in [
            "FILE: [METADATA]moon",
            "[#2089b0 1.5MiB/33.2MiB(4%) CN:12 SD:3 DL:115.7KiB ETA:4m51s]",
            "FILE: /d/Moon (2026)/a.mkv (3more)",
            "01/01 10:00:00 [ERROR] CUID#7 - x errorCode=3 Resource not found",
        ] {
            hear(l, &live, &mut why);
        }
        assert_eq!((live.got.load(Relaxed), live.size.load(Relaxed), live.wires.load(Relaxed)), (1_572_864, 34_812_723, 12));
        assert_eq!((look(&live.tag).as_str(), why.as_str()), ("/d/Moon (2026)/a.mkv", "Resource not found"));
        assert_eq!((bytes("0B"), bytes("1,024.5KiB"), bytes("x"), bytes("3kg")), (Some(0), Some(1_049_088), None, None));
    }
}

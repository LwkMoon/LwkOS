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

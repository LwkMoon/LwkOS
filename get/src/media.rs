//! Videos and songs from pages. yt-dlp knows more than a thousand sites, and what it knows
//! gets old fast, so LwkGet fetches the newest one by itself and checks that it is the real one.

use crate::fetch::{self, End, Live, look, put};
use crate::jobs::{Job, Rules, Shape, home, seconds};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

const FROM: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
/// Sites change all the time.
const FRESH: Duration = Duration::from_secs(3 * 24 * 3600);

fn tool() -> PathBuf {
    data().join("yt-dlp")
}

pub fn data() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from).join("lwkget")
}

/// Gets it when it is missing or too old. The old one stays when there is no new one.
pub fn ready(now: bool) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let old = fs::metadata(tool()).and_then(|m| m.modified()).ok();
    let fresh = old.is_some_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < FRESH);
    if fresh && !now {
        return Ok(());
    }
    match renew() {
        Err(_) if old.is_some() && !now => Ok(()),
        other => other,
    }
}

fn renew() -> Result<(), String> {
    let _ = fs::create_dir_all(data());
    let (sums, _) = fetch::text(&format!("{FROM}SHA2-256SUMS"), &[], 1 << 20)?;
    let sum = sums.lines().find_map(|l| l.strip_suffix("  yt-dlp")).ok_or("The list of yt-dlp makes no sense.")?.trim().to_string();
    if sha(&tool()).is_some_and(|s| s == sum) {
        // Still the newest. It counts as looked at.
        let _ = fs::File::options().append(true).open(tool()).and_then(|f| f.set_modified(SystemTime::now()));
        return Ok(());
    }
    let new = data().join("yt-dlp.new");
    let _ = fs::remove_file(&new);
    let want = fetch::Want { url: format!("{FROM}yt-dlp"), file: new.clone(), most: 1, ..fetch::Want::default() };
    fetch::get(&want, &Live::default())?;
    if sha(&new).is_none_or(|s| s != sum) {
        let _ = fs::remove_file(&new);
        return Err("What came is not the real yt-dlp, so it was thrown away.".into());
    }
    fs::rename(&new, tool()).map_err(|e| e.to_string())
}

pub fn sha(path: &Path) -> Option<String> {
    let out = Command::new("sha256sum").arg("--").arg(path).stderr(Stdio::null()).output().ok().filter(|o| o.status.success())?;
    // Names with odd letters get a \ in front.
    String::from_utf8_lossy(&out.stdout).trim_start_matches('\\').split(' ').next().map(str::to_string)
}

/// Which version it is.
pub fn version() -> String {
    let out = Command::new("python3").arg("-I").arg(tool()).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn start(rules: &Rules) -> Command {
    let mut c = Command::new("python3");
    c.arg("-I").arg(tool());
    c.args(["--ignore-config", "--no-warnings", "--no-colors", "--socket-timeout", "20", "--js-runtimes", "quickjs"]);
    if let Some(at) = browsers().into_iter().find(|b| b.0 == rules.cookies) {
        c.arg("--cookies-from-browser").arg(at.1);
    }
    c.stdin(Stdio::null());
    c
}

/// The browsers on this PC that have been used: a name, and what yt-dlp calls them.
pub fn browsers() -> Vec<(String, String)> {
    let all = [
        ("Opera GX", "opera", ".var/app/com.opera.opera-gx/config/opera-gx"),
        ("Opera GX", "opera", ".var/app/com.opera.opera-gx/config/opera"),
        ("Opera", "opera", ".var/app/com.opera.Opera/config/opera"),
        ("Opera", "opera", ".config/opera"),
        ("Chrome", "chrome", ".var/app/com.google.Chrome/config/google-chrome"),
        ("Chrome", "chrome", ".config/google-chrome"),
        ("Chromium", "chromium", ".var/app/org.chromium.Chromium/config/chromium"),
        ("Chromium", "chromium", ".config/chromium"),
        ("Brave", "brave", ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser"),
        ("Brave", "brave", ".config/BraveSoftware/Brave-Browser"),
        ("Firefox", "firefox", ".var/app/org.mozilla.firefox/.mozilla/firefox"),
        ("Firefox", "firefox", ".mozilla/firefox"),
        ("Firefox", "firefox", ".config/mozilla/firefox"),
    ];
    let mut out: Vec<(String, String)> = Vec::new();
    for (name, kind, at) in all {
        let at = home().join(at);
        if at.is_dir() && !out.iter().any(|o| o.0 == name) {
            out.push((name.into(), format!("{kind}:{}", at.display())));
        }
    }
    out
}

/// What is on a page. None if there is nothing to watch or hear.
pub fn on(url: &str, rules: &Rules) -> Result<Option<Value>, String> {
    ready(false)?;
    let mut c = start(rules);
    c.args(["-J", "--flat-playlist", "--playlist-end", "500", "--"]).arg(url);
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    let out = patient(c, Duration::from_secs(75))?;
    if out.0 {
        return Ok(serde_json::from_str::<Value>(&out.1).ok().and_then(|v| sheet(&v)));
    }
    // It only looked at the page like at any other. A site it knows says why it does not work.
    if out.2.contains("Unsupported URL") || out.2.contains("is not a valid URL") || out.2.contains("ERROR: [generic]") {
        return Ok(None);
    }
    Err(people(&out.2))
}

/// Runs something, but not forever: whether it went well, what it said, and what it complained about.
fn patient(mut c: Command, most: Duration) -> Result<(bool, String, String), String> {
    let mut child = c.spawn().map_err(|e| format!("The video helper does not start: {e}"))?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut text);
            }
            String::from_utf8_lossy(&text).into_owned()
        })
    };
    let good = read(child.stdout.take().map(|p| Box::new(p) as _));
    let bad = read(child.stderr.take().map(|p| Box::new(p) as _));
    let since = std::time::Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(s) => break s,
            None if since.elapsed() > most => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("The page takes too long.".into());
            }
            None => thread::sleep(Duration::from_millis(60)),
        }
    };
    Ok((status.success(), good.join().unwrap_or_default(), bad.join().unwrap_or_default()))
}

/// Only what the window wants to know of it.
fn sheet(v: &Value) -> Option<Value> {
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if v["_type"] == "playlist" {
        let list: Vec<Value> = v["entries"]
            .as_array()?
            .iter()
            .filter_map(|e| {
                let url = e["webpage_url"].as_str().or(e["url"].as_str())?;
                Some(json!({ "url": url, "title": e["title"].as_str().unwrap_or(url), "long": e["duration"].as_f64().unwrap_or(0.0) }))
            })
            .collect();
        return (!list.is_empty()).then(
            || json!({ "kind": "list", "title": text("title"), "by": text("uploader"), "site": text("extractor_key"), "list": list }),
        );
    }
    let formats = v["formats"].as_array().cloned().unwrap_or_default();
    let has = |f: &Value, k: &str| f[k].as_str().is_some_and(|c| c != "none");
    let mut lines: Vec<u64> = formats
        .iter()
        .filter(|f| has(f, "vcodec") || f["height"].is_u64() && f["vcodec"].is_null())
        .filter_map(|f| f["height"].as_u64())
        .filter(|h| *h > 0)
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines.reverse();
    let size = |f: &Value| f["filesize"].as_u64().or(f["filesize_approx"].as_u64()).unwrap_or(0);
    let sound = formats.iter().filter(|f| has(f, "acodec") && !has(f, "vcodec")).map(size).max().unwrap_or(0);
    let sizes: Vec<Value> = lines
        .iter()
        .map(|h| {
            let most = formats
                .iter()
                .filter(|f| f["height"].as_u64() == Some(*h))
                .map(|f| size(f) + if has(f, "acodec") { 0 } else { sound })
                .max()
                .unwrap_or(0);
            let of =
                |k: &str| formats.iter().filter(|f| f["height"].as_u64() == Some(*h)).filter_map(|f| f[k].as_f64()).fold(0.0, f64::max);
            let hdr = formats
                .iter()
                .any(|f| f["height"].as_u64() == Some(*h) && f["dynamic_range"].as_str().is_some_and(|d| d.starts_with("HDR")));
            json!({ "lines": h, "size": most, "fps": of("fps"), "hdr": hdr })
        })
        .collect();
    let subs: Vec<&String> =
        v["subtitles"].as_object().map(|s| s.keys().filter(|k| *k != "live_chat").take(60).collect()).unwrap_or_default();
    let any = !formats.is_empty() || v["url"].is_string();
    any.then(|| {
        json!({
            "kind": "media", "title": text("title"), "by": text("uploader"), "site": text("extractor_key"), "long": v["duration"].as_f64().unwrap_or(0.0),
            "picture": text("thumbnail"), "sizes": sizes, "sound": formats.iter().any(|f| has(f, "acodec")) || formats.is_empty(), "subs": subs, "live": v["is_live"] == true,
        })
    })
}

/// How to ask for it.
fn words(shape: &Shape, rules: &Rules) -> Vec<String> {
    let mut w: Vec<String> = Vec::new();
    let mut put = |all: &[&str]| w.extend(all.iter().map(|s| (*s).to_string()));
    let sound = ["mp3", "m4a", "opus", "flac", "wav"].iter().find(|f| **f == shape.format);
    if shape.audio {
        put(&["-f", "ba/b", "-x", "--audio-quality", "0", "--audio-format", sound.unwrap_or(&"mp3"), "--embed-metadata"]);
        if sound != Some(&"wav") {
            put(&["--embed-thumbnail"]);
        }
    } else {
        let most = if shape.quality == 0 { String::new() } else { format!("[height<={}]", shape.quality) };
        let any = format!("bv*{most}+ba/b{most}/bv*+ba/b");
        put(&["-f", &any]);
        match shape.format.as_str() {
            // What every phone and every TV plays, but never fewer lines because of it.
            "webm" => put(&["-S", "res,ext:webm:webm", "--merge-output-format", "webm/mkv"]),
            "mkv" => put(&["--merge-output-format", "mkv", "--remux-video", "mkv"]),
            _ => {
                put(&["-S", "res,fps,vcodec:h264,channels:2,acodec:aac", "--merge-output-format", "mp4/mkv", "--remux-video", "webm>mp4/mov>mp4/mp4"])
            }
        }
        put(&["--embed-metadata", "--embed-chapters"]);
        let subs: String = shape.subs.chars().filter(|c| c.is_ascii_alphanumeric() || ",-_*.".contains(*c)).collect();
        if !subs.is_empty() {
            put(&["--write-subs", "--embed-subs", "--sub-langs", &subs]);
        }
    }
    if let Some((a, b)) = shape.part.split_once('-').and_then(|(a, b)| Some((seconds(a)?, seconds(b)?))).filter(|(a, b)| a < b) {
        put(&["--download-sections", &format!("*{a}-{b}"), "--force-keyframes-at-cuts"]);
    }
    if rules.sponsor {
        put(&["--sponsorblock-remove", "sponsor,selfpromo,interaction"]);
    }
    put(&[if shape.all { "--yes-playlist" } else { "--no-playlist" }]);
    w
}

const MARK: &str = "lwkget>";

/// Where the pieces of it are until it is done.
pub fn nest(id: u64) -> PathBuf {
    data().join("media").join(id.to_string())
}

/// Fetches it. What it is called in the end comes back through `live.tag`.
pub fn get(job: &Job, rules: &Rules, live: &Live) -> Result<End, String> {
    put(&live.word, "Getting ready");
    ready(false)?;
    let mut c = start(rules);
    c.args(words(&job.shape, rules));
    c.args(["--newline", "--progress", "--no-simulate", "--no-mtime", "--continue", "--retries", "10", "--fragment-retries", "10"]);
    c.args(["-N", &rules.wires.clamp(1, 8).to_string()]);
    c.args(["--progress-template", &format!("download:{MARK}now %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s %(info.playlist_index)s %(info.n_entries)s")]);
    c.args(["--progress-template", &format!("postprocess:{MARK}then %(progress.postprocessor)s")]);
    c.args(["--print", &format!("before_dl:{MARK}name %(title)s"), "--print", &format!("after_move:{MARK}file %(filepath)s")]);
    if rules.limit > 0 {
        c.args(["--limit-rate", &format!("{}K", rules.limit)]);
    }
    for h in &job.headers {
        if let Some((k, v)) = h.split_once(": ").filter(|(k, _)| ["Referer", "User-Agent", "Origin"].contains(k)) {
            c.args(["--add-headers", &format!("{k}:{v}")]);
        }
    }
    c.arg("-P").arg(&job.folder).arg("-P").arg("temp:".to_string() + &nest(job.id).to_string_lossy());
    c.args([
        "--trim-filenames",
        "180",
        "-o",
        if job.shape.all { "%(playlist_title,title)s/%(playlist_index)03d %(title)s.%(ext)s" } else { "%(title)s.%(ext)s" },
    ]);
    c.arg("--").arg(&job.url);
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = group(c)?;
    let errors = child.stderr.take().map(|e| {
        thread::spawn(move || BufReader::new(e).lines().map_while(Result::ok).filter(|l| l.contains("ERROR")).last().unwrap_or_default())
    });
    let (send, lines) = std::sync::mpsc::channel();
    if let Some(out) = child.stdout.take() {
        thread::spawn(move || {
            BufReader::new(out).split(b'\n').map_while(Result::ok).try_for_each(|l| send.send(String::from_utf8_lossy(&l).into_owned()))
        });
    }
    let mut at = Progress::default();
    loop {
        match lines.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => at.hear(&line, live),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
        if live.stop.load(Relaxed) {
            end(&mut child);
            return Ok(End::Stopped);
        }
    }
    let good = child.wait().is_ok_and(|s| s.success());
    put(&live.word, "");
    let why = errors.and_then(|e| e.join().ok()).unwrap_or_default();
    // Of a whole list, one that is private should not spoil the rest.
    if good || (job.shape.all && !look(&live.tag).is_empty()) {
        let file = PathBuf::from(look(&live.tag));
        let size = fs::metadata(&file).map_or(at.sum, |m| m.len());
        return Ok(End::Done(fetch::About { name: None, mime: String::new(), size }));
    }
    Err(people(&why))
}

/// Its own group, so that its helpers go with it.
pub fn group(mut c: Command) -> Result<Child, String> {
    use std::os::unix::process::CommandExt;
    c.process_group(0).spawn().map_err(|e| format!("The helper does not start: {e}"))
}

pub fn end(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    if let Some(pid) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(pid, Signal::TERM);
        for _ in 0..30 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = kill_process_group(pid, Signal::KILL);
    }
    let _ = child.wait();
}

/// Picture and sound come one after the other, and each says how far it is on its own.
#[derive(Default)]
struct Progress {
    before: u64,
    last: u64,
    sum: u64,
}

impl Progress {
    fn hear(&mut self, line: &str, live: &Live) {
        let Some(rest) = line.trim().strip_prefix(MARK) else { return };
        let (what, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        match what {
            "now" => {
                let n: Vec<u64> = rest.split(' ').map(|n| n.parse::<f64>().map_or(0, |f| f as u64)).collect();
                let (got, size) =
                    (n.first().copied().unwrap_or(0), n.get(1).copied().filter(|s| *s > 0).or(n.get(2).copied()).unwrap_or(0));
                if got < self.last {
                    self.before += self.last;
                }
                self.last = got;
                self.sum = self.before + got;
                live.got.store(self.sum, Relaxed);
                live.size.store(if size == 0 { 0 } else { self.before + size }, Relaxed);
                live.wires.store(1, Relaxed);
                let of = (n.get(3).copied().unwrap_or(0), n.get(4).copied().unwrap_or(0));
                put(&live.word, if of.1 > 1 { format!("{} of {}", of.0, of.1) } else { String::new() });
            }
            "then" => {
                live.wires.store(0, Relaxed);
                put(
                    &live.word,
                    match rest {
                        "Merger" => "Joining picture and sound",
                        "ExtractAudio" => "Making a song of it",
                        "SponsorBlock" | "ModifyChapters" => "Cutting the ads out",
                        "MoveFiles" => "",
                        _ => "Finishing",
                    },
                );
            }
            "name" => put(&live.name, rest),
            "file" => put(&live.tag, rest),
            _ => {}
        }
    }
}

/// What went wrong, for people.
pub fn people(why: &str) -> String {
    let low = why.to_lowercase();
    let said = |all: &[&str]| all.iter().any(|w| low.contains(w));
    if said(&["sign in to confirm you're not a bot", "sign in to confirm you’re not a bot"]) {
        "The site thinks you are a robot. Pick your browser in the settings of LwkGet, so that it sees you are signed in.".into()
    } else if said(&["login required", "log in", "sign in", "requested content is not available", "cookies", "private"]) {
        "You have to be signed in for this one. Pick your browser in the settings of LwkGet.".into()
    } else if said(&["drm"]) {
        "This one is locked by the site (DRM). Nobody may save it.".into()
    } else if said(&["not available in your country", "geo restrict", "geo-restrict"]) {
        "The site does not show this one in your country.".into()
    } else if said(&["unsupported url", "no video formats", "no video could be found", "there is no video"]) {
        "There is no video here.".into()
    } else if said(&["404", "has been removed", "video unavailable", "does not exist", "no longer available"]) {
        "It is not there any more.".into()
    } else if said(&["getaddrinfo", "failed to resolve", "unable to connect", "timed out", "name resolution"]) {
        "There is no internet, or the site does not answer.".into()
    } else if said(&["no space left"]) {
        "The disk is full.".into()
    } else {
        let bare = why.trim().trim_start_matches("ERROR:").trim();
        let bare = bare.split("; please report").next().unwrap_or(bare);
        if bare.is_empty() { "It did not work, and nobody said why.".into() } else { bare.chars().take(240).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_and_sound_are_one_thing() {
        let (mut p, live) = (Progress::default(), Live::default());
        for l in ["noise", "lwkget>name A moon", "lwkget>now 10 100 NA NA NA", "lwkget>now 100 100 NA NA NA", "lwkget>now 5 NA 20.5 NA NA"]
        {
            p.hear(l, &live);
        }
        assert_eq!((live.got.load(Relaxed), live.size.load(Relaxed)), (105, 120));
        p.hear("lwkget>now 7 20 NA 3 12", &live);
        assert_eq!(look(&live.word), "3 of 12");
        p.hear("lwkget>then Merger", &live);
        p.hear("lwkget>file /d/A moon.mp4", &live);
        assert_eq!(
            (look(&live.word).as_str(), look(&live.tag).as_str(), look(&live.name).as_str()),
            ("Joining picture and sound", "/d/A moon.mp4", "A moon")
        );
    }

    #[test]
    fn what_there_is_to_pick() {
        let v = json!({ "title": "Moon", "uploader": "me", "extractor_key": "Youtube", "duration": 61.5, "thumbnail": "https://x/y.jpg", "subtitles": { "en": [], "live_chat": [] }, "formats": [
            { "vcodec": "none", "acodec": "opus", "filesize": 10 }, { "vcodec": "vp9", "acodec": "none", "height": 2160, "filesize": 500, "fps": 60, "dynamic_range": "HDR10" },
            { "vcodec": "avc1", "acodec": "mp4a", "height": 720, "filesize": 90, "fps": 30 }, { "vcodec": "none", "acodec": "none", "height": 45 } ] });
        let s = sheet(&v).unwrap();
        assert_eq!(
            s["sizes"],
            json!([{ "lines": 2160, "size": 510, "fps": 60.0, "hdr": true }, { "lines": 720, "size": 90, "fps": 30.0, "hdr": false }])
        );
        assert_eq!((&s["subs"], &s["sound"]), (&json!(["en"]), &json!(true)));
        let list = sheet(&json!({ "_type": "playlist", "title": "All", "entries": [{ "url": "u", "title": "One" }, null] })).unwrap();
        assert_eq!((list["kind"].as_str(), list["list"].as_array().unwrap().len()), (Some("list"), 1));
        assert!(sheet(&json!({ "title": "nothing" })).is_none());
    }

    #[test]
    fn asks_for_what_was_picked() {
        let all = |s: Shape| words(&s, &Rules::default()).join(" ");
        assert!(all(Shape { quality: 1080, ..Shape::default() }).contains("bv*[height<=1080]+ba"));
        assert!(all(Shape { audio: true, format: "flac".into(), ..Shape::default() }).contains("--audio-format flac"));
        assert!(all(Shape { audio: true, ..Shape::default() }).contains("--audio-format mp3"));
        assert!(all(Shape { part: "1:00-2:30".into(), ..Shape::default() }).contains("*60-150"));
        assert!(!all(Shape { part: "x; rm-1".into(), subs: "en; rm -rf".into(), ..Shape::default() }).contains("; "));
        assert!(
            people("ERROR: [Instagram] x: Requested content is not available, rate-limit reached or login required").contains("signed in")
        );
        assert_eq!(people("ERROR: odd; please report this issue on x"), "odd");
    }
}

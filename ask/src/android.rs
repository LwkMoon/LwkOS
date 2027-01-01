//! Android apps. Waydroid runs them in a small Android of its own, and each one gets a window
//! like every other app. It is only fetched when the first one is opened.

use crate::card::{Card, card};
use crate::open::{self, Say};
use gtk::prelude::*;
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio, exit};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

const HELPER: &str = "/usr/libexec/lwk-android";

#[derive(PartialEq, Debug)]
pub enum Fit {
    Yes,
    /// Only made for the processors in phones.
    Phones,
    /// Several files that only work together.
    Parts,
}

/// The names of everything that is packed in it.
pub fn inside(file: &Path) -> String {
    let out = Command::new("unzip").arg("-Z1").arg(file).stdin(Stdio::null()).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// Can it run on this kind of PC? An app without parts for a processor runs anywhere.
pub fn fits(names: &str) -> Fit {
    if !names.lines().any(|n| n == "AndroidManifest.xml") {
        return Fit::Parts;
    }
    let kinds: HashSet<&str> = names.lines().filter_map(|n| n.strip_prefix("lib/")?.split_once('/')).map(|n| n.0).collect();
    if kinds.is_empty() || kinds.contains("x86_64") || kinds.contains("x86") { Fit::Yes } else { Fit::Phones }
}

pub fn there() -> bool {
    Path::new("/usr/bin/waydroid").exists() && Path::new("/var/lib/waydroid/images/system.img").exists()
}

fn waydroid(words: &[&str]) -> Command {
    let mut c = Command::new("waydroid");
    c.args(words).stdin(Stdio::null()).stderr(Stdio::null()).env("PYTHONUNBUFFERED", "1");
    c
}

fn told(words: &[&str]) -> String {
    waydroid(words).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// Installs one that was allowed before, without asking again.
pub fn window(file: PathBuf) -> ! {
    let shown = Rc::new(card("Installing the app", "", "Close", "Install"));
    shown.window.show_all();
    shown.yes.hide();
    install(&shown, file);
    gtk::main();
    exit(1)
}

pub fn install(shown: &Rc<Card>, file: PathBuf) {
    shown.yes.hide();
    if !there() {
        shown.what.set_text("Getting ready for Android apps");
        shown.who.set_text("This happens once. The next one is there in a moment.");
        // The password window has to be over this one.
        shown.window.hide();
    }
    shown.say("Starting Android", false);
    let what = file.clone();
    let card = shown.clone();
    open::long(
        shown,
        move |say| all(say, &what),
        move || {
            open::trust(&file);
            card.what.set_text("It is installed");
            card.who.set_text("It opens now. From now on you find it in the launcher.");
            card.say("", false);
            gtk::glib::timeout_add_seconds_local_once(3, || exit(0));
        },
    );
}

fn all(say: Say, file: &Path) -> Result<(), String> {
    if !there() {
        get(say)?;
    }
    say("Starting Android".into(), 0.95);
    awake()?;
    say("Installing".into(), 0.98);
    let name = name(file);
    let before = apps();
    let started = Instant::now();
    if !waydroid(&["app", "install"]).arg(file).stdout(Stdio::null()).status().is_ok_and(|s| s.success()) {
        return Err("Android did not take it.".into());
    }
    // It says yes at once and does it afterwards.
    while started.elapsed() < Duration::from_secs(90) {
        let now = apps();
        let new = match &name {
            // A newer one of something that was there already needs a moment as well.
            Some(name) => now.get(name).filter(|n| !before.contains(*n) || started.elapsed() > Duration::from_secs(12)),
            None => now.difference(&before).next(),
        };
        if let Some(new) = new {
            let _ = waydroid(&["app", "launch", new]).stdout(Stdio::null()).spawn();
            return Ok(());
        }
        if !before.is_empty() && started.elapsed() > Duration::from_secs(40) {
            break;
        }
        thread::sleep(Duration::from_secs(1));
    }
    if before.is_empty() { Err("Android did not take it. It may need a newer Android.".into()) } else { Ok(()) }
}

/// Runs the part that needs the password, and passes on how far it is.
fn get(say: Say) -> Result<(), String> {
    let mut child = Command::new("pkexec")
        .arg(HELPER)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut trouble = child.stderr.take().ok_or("no words")?;
    let why = thread::spawn(move || {
        let mut text = String::new();
        let _ = trouble.read_to_string(&mut text);
        text
    });
    let mut count = Count::default();
    let mut out = BufReader::new(child.stdout.take().ok_or("no words")?);
    let mut piece = Vec::new();
    // It paints over its own line, so a piece ends with either kind of line end.
    while read_piece(&mut out, &mut piece) {
        if let Some((part, text)) = count.hear(&String::from_utf8_lossy(&piece)) {
            say(text, part);
        }
        piece.clear();
    }
    let end = child.wait().map_err(|e| e.to_string())?;
    let why = why.join().unwrap_or_default();
    match end.code() {
        Some(0) => Ok(()),
        Some(126 | 127) => exit(1),
        Some(4) => Err(why.lines().last().unwrap_or("It did not work.").into()),
        _ => {
            eprintln!("lwkask: {why}");
            Err("Android could not be fetched.".into())
        }
    }
}

fn read_piece(from: &mut impl BufRead, to: &mut Vec<u8>) -> bool {
    loop {
        let Ok(new) = from.fill_buf() else { return !to.is_empty() };
        if new.is_empty() {
            return !to.is_empty();
        }
        let end = new.iter().position(|b| matches!(b, b'\r' | b'\n'));
        let n = end.map_or(new.len(), |e| e + 1);
        to.extend_from_slice(&new[..n]);
        from.consume(n);
        if end.is_some() {
            return true;
        }
    }
}

/// How far it is. Two large files arrive one after the other.
#[derive(Default)]
struct Count {
    size: f64,
    files: u32,
}

impl Count {
    fn hear(&mut self, line: &str) -> Option<(f64, String)> {
        let line = line.trim();
        if let Some((part, text)) = line.strip_prefix('@').and_then(|l| l.split_once(' ')) {
            return Some((part.parse::<f64>().ok()? / 100.0, text.into()));
        }
        // "[Downloading]  120.40 MB/810.11 MB    5.21 mbps(approx.)"
        let (before, after) = line.strip_prefix("[Downloading]")?.split_once('/')?;
        let number = |t: &str| t.split_whitespace().next()?.parse::<f64>().ok();
        let (now, size) = (number(before)?, number(after)?);
        if size <= 0.0 {
            return None;
        }
        if (size - self.size).abs() > 0.5 {
            (self.size, self.files) = (size, self.files + 1);
        }
        let part = (f64::from(self.files.clamp(1, 2) - 1) + (now / size).min(1.0)) / 2.0;
        Some((0.15 + part * 0.75, format!("Getting Android, {now:.0} of {size:.0} MB")))
    }
}

/// The packages that are installed in it.
fn apps() -> HashSet<String> {
    told(&["app", "list"]).lines().filter_map(|l| l.trim().strip_prefix("packageName:")).map(|n| n.trim().to_string()).collect()
}

/// What the app calls itself, like "org.fdroid.fdroid".
fn name(file: &Path) -> Option<String> {
    let out = Command::new("unzip").arg("-p").arg(file).arg("AndroidManifest.xml").stdin(Stdio::null()).output().ok()?;
    package(&out.stdout)
}

/// It is written in a packed kind of XML: first a list of all words, then tags that point into it.
fn package(xml: &[u8]) -> Option<String> {
    let short = |at: usize| Some(u16::from_le_bytes(xml.get(at..at + 2)?.try_into().ok()?) as usize);
    let long = |at: usize| Some(u32::from_le_bytes(xml.get(at..at + 4)?.try_into().ok()?) as usize);
    let (mut at, mut list) = (short(2)?, None);
    let word = |list: usize, i: usize| {
        if i >= long(list + 8)? {
            return None;
        }
        let from = list.checked_add(long(list + 20)?)?.checked_add(long(list + short(list + 2)? + i * 4)?)?;
        if long(list + 16)? & 0x100 != 0 {
            // Its length twice: in letters, and in bytes. Long ones take two bytes.
            let from = from + if xml.get(from)? & 0x80 == 0 { 1 } else { 2 };
            let n = *xml.get(from)? as usize;
            let (from, n) = if n & 0x80 == 0 { (from + 1, n) } else { (from + 2, ((n & 0x7f) << 8) | *xml.get(from + 1)? as usize) };
            Some(String::from_utf8_lossy(xml.get(from..from + n)?).into_owned())
        } else {
            let n = short(from)?;
            let letters = xml.get(from + 2..from + 2 + n * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
            Some(String::from_utf16_lossy(&letters.collect::<Vec<_>>()))
        }
    };
    loop {
        let (kind, size) = (short(at)?, long(at + 4)?);
        match (kind, list) {
            (1, None) => list = Some(at),
            // The first tag is the one that has it.
            (0x102, Some(list)) => {
                let (first, each, count) = (at + 16 + short(at + 24)?, short(at + 26)?, short(at + 28)?);
                let found =
                    (0..count).map(|i| first + i * each).find(|a| long(a + 4).and_then(|n| word(list, n)).as_deref() == Some("package"))?;
                let name = word(list, long(found + 8)?)?;
                let fine = name.contains('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "._".contains(c));
                return fine.then_some(name);
            }
            _ => {}
        }
        at = at.checked_add(size.max(8))?;
    }
}

fn running() -> bool {
    told(&["status"]).lines().any(|l| l.starts_with("Session:") && l.contains("RUNNING"))
}

/// Starts Android in the background, and waits until it can do something.
fn awake() -> Result<(), String> {
    if running() && !apps().is_empty() {
        return Ok(());
    }
    start()?;
    // Every app in a window of its own. That takes hold after the next start.
    if told(&["prop", "get", "persist.waydroid.multi_windows"]).trim() != "true" {
        told(&["prop", "set", "persist.waydroid.multi_windows", "true"]);
        told(&["session", "stop"]);
        thread::sleep(Duration::from_secs(2));
        start()?;
    }
    Ok(())
}

fn start() -> Result<(), String> {
    // On its own, so it stays when this window is gone.
    let up = Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", "--unit=lwk-android", "waydroid", "session", "start"])
        .stdin(Stdio::null())
        .status();
    if !up.is_ok_and(|s| s.success()) && !running() {
        return Err("Android did not start.".into());
    }
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(240) {
        if running() && !apps().is_empty() {
            return Ok(());
        }
        thread::sleep(Duration::from_secs(2));
    }
    Err("Android takes too long to start.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_can_run_here() {
        assert_eq!(fits("AndroidManifest.xml\nclasses.dex\nres/a.png"), Fit::Yes);
        assert_eq!(fits("AndroidManifest.xml\nlib/arm64-v8a/liba.so\nlib/x86_64/liba.so"), Fit::Yes);
        assert_eq!(fits("AndroidManifest.xml\nlib/arm64-v8a/liba.so\nlib/armeabi-v7a/liba.so"), Fit::Phones);
        assert_eq!(fits("manifest.json\ncom.game.apk\nconfig.arm64_v8a.apk"), Fit::Parts);
        assert_eq!(fits(""), Fit::Parts);
    }

    /// A small one, made like the tool from Android does it.
    fn manifest(words: &[&str], utf8: bool) -> Vec<u8> {
        let (mut places, mut text) = (Vec::new(), Vec::new());
        for w in words {
            places.extend((text.len() as u32).to_le_bytes());
            if utf8 {
                text.extend([w.len() as u8, w.len() as u8]);
                text.extend(w.as_bytes());
                text.push(0);
            } else {
                text.extend((w.len() as u16).to_le_bytes());
                w.encode_utf16().for_each(|c| text.extend(c.to_le_bytes()));
                text.extend([0, 0]);
            }
        }
        while text.len() % 4 != 0 {
            text.push(0);
        }
        let n = words.len() as u32;
        let mut list = Vec::new();
        list.extend([1, 0, 28, 0]);
        for v in [28 + n * 4 + text.len() as u32, n, 0, if utf8 { 0x100 } else { 0 }, 28 + n * 4, 0] {
            list.extend(v.to_le_bytes());
        }
        list.extend(places);
        list.extend(text);
        let mut tag = vec![2, 1, 16, 0];
        for v in [36 + 40u32, 1, u32::MAX, u32::MAX, 0] {
            tag.extend(v.to_le_bytes());
        }
        for v in [20u16, 20, 2, 0, 0, 0] {
            tag.extend(v.to_le_bytes());
        }
        // versionName="1.0", package="org.fdroid.fdroid"
        for (key, value) in [(1u32, 2u32), (3, 4)] {
            for v in [u32::MAX, key, value, 0x0300_0008, value] {
                tag.extend(v.to_le_bytes());
            }
        }
        let mut all = vec![3, 0, 8, 0];
        all.extend((8 + list.len() as u32 + tag.len() as u32).to_le_bytes());
        all.extend(list);
        all.extend(tag);
        all
    }

    #[test]
    fn knows_what_the_app_is_called() {
        for utf8 in [true, false] {
            let good = manifest(&["manifest", "versionName", "1.0", "package", "org.fdroid.fdroid"], utf8);
            assert_eq!(package(&good).as_deref(), Some("org.fdroid.fdroid"));
            let bad = manifest(&["manifest", "versionName", "1.0", "package", "--help; x.y"], utf8);
            assert_eq!(package(&bad), None);
            // Cut off anywhere, it must not fall over.
            for n in 0..good.len() - 40 {
                assert_eq!(package(&good[..n]), None);
            }
        }
        assert_eq!(package(b""), None);
    }

    #[test]
    fn knows_how_far_it_is() {
        let mut c = Count::default();
        assert_eq!(c.hear("@5 Getting Waydroid\n"), Some((0.05, "Getting Waydroid".into())));
        let (half, text) = c.hear("[Downloading]  400.00 MB/800.00 MB    5.21 mbps(approx.)\r").unwrap();
        assert!((half - 0.3375).abs() < 0.001 && text == "Getting Android, 400 of 800 MB");
        let (more, _) = c.hear("[Downloading]  90.00 MB/180.00 MB    5.21 mbps(approx.)\r").unwrap();
        assert!((more - 0.7125).abs() < 0.001);
        assert!(c.hear("[16:20:01] something else").is_none() && c.hear("[Downloading] 0.00 MB/0.00 MB").is_none());
    }

    #[test]
    fn reads_lines_that_are_painted_over() {
        let mut from = BufReader::new(&b"a 1\ra 2\r\n@9 b"[..]);
        let (mut all, mut piece) = (Vec::new(), Vec::new());
        while read_piece(&mut from, &mut piece) {
            all.push(String::from_utf8_lossy(&piece).trim().to_string());
            piece.clear();
        }
        assert_eq!(all, ["a 1", "a 2", "", "@9 b"]);
    }
}

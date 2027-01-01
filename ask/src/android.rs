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
    let before = apps();
    let started = Instant::now();
    if !waydroid(&["app", "install"]).arg(file).stdout(Stdio::null()).status().is_ok_and(|s| s.success()) {
        return Err("Android did not take it.".into());
    }
    // It says yes at once and does it afterwards.
    while started.elapsed() < Duration::from_secs(90) {
        if let Some(new) = apps().difference(&before).next() {
            let _ = waydroid(&["app", "launch", new]).stdout(Stdio::null()).spawn();
            return Ok(());
        }
        // A newer one of something that was there already changes no list.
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

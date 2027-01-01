//! Installing, updating and removing, one after the other. `flatpak` does it,
//! into the home folder, so nobody has to type a password.

use crate::{afar, makers, shelf};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

const HOME: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job {
    pub id: String,
    /// `get`, `remove`, `update` or `list`.
    pub what: String,
    /// `waits`, `runs`, `done`, `failed` or `stopped`.
    pub state: &'static str,
    pub percent: f64,
    pub speed: String,
    pub left: String,
    pub why: String,
    pid: Option<u32>,
}

#[derive(Default)]
struct Bench {
    jobs: VecDeque<Job>,
    busy: bool,
}

static BENCH: Mutex<Bench> = Mutex::new(Bench { jobs: VecDeque::new(), busy: false });

fn bench() -> MutexGuard<'static, Bench> {
    BENCH.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn flatpak(words: &[&str]) -> Command {
    let mut c = Command::new("flatpak");
    // Its words are read here, so they have to be English. Never shown as they are.
    c.args(words).env("LC_ALL", "C.UTF-8").env("LANGUAGE", "en").stdin(Stdio::null());
    c
}

/// Asks flatpak something that takes a moment.
pub fn ask(words: &[&str]) -> Result<String, String> {
    let out = flatpak(words).output().map_err(|_| "flatpak is not there".to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(plain(&String::from_utf8_lossy(&out.stderr)))
    }
}

/// Whether flatpak was told about Flathub already.
pub fn knows() -> bool {
    let own = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    let data = own.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    data.and_then(|d| std::fs::read_to_string(d.join("flatpak/repo/config")).ok()).is_some_and(|c| c.contains("[remote \"flathub\"]"))
}

/// Tells it, before something is wanted from there.
pub fn know() -> Result<(), String> {
    if knows() { Ok(()) } else { ask(&["remote-add", "--user", "--if-not-exists", "flathub", HOME]).map(drop) }
}

/// Ids go to a command, so they have to look like ids.
pub fn is_id(id: &str) -> bool {
    id.len() < 200
        && id.split('.').count() >= 3
        && !id.starts_with(['-', '.'])
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

pub fn add(what: &str, id: &str) -> Result<(), String> {
    let fine = match what {
        "get" | "remove" => is_id(id),
        "update" => id.is_empty() || is_id(id),
        "list" => id.is_empty(),
        _ => false,
    };
    if !fine {
        return Err("unknown".into());
    }
    let mut b = bench();
    if b.jobs.iter().any(|j| j.id == id && matches!(j.state, "waits" | "runs")) {
        return Ok(());
    }
    // What came of it last time is old news.
    b.jobs.retain(|j| j.id != id);
    b.jobs.push_back(Job { id: id.into(), what: what.into(), state: "waits", ..Job::default() });
    if !std::mem::replace(&mut b.busy, true) {
        thread::spawn(work);
    }
    Ok(())
}

pub fn stop(id: &str) {
    let mut b = bench();
    if let Some(j) = b.jobs.iter_mut().find(|j| j.id == id && matches!(j.state, "waits" | "runs")) {
        j.state = "stopped";
        // What is loaded so far stays, and is not loaded again next time.
        if let Some(pid) = j.pid.and_then(|p| Pid::from_raw(p as i32)) {
            let _ = kill_process(pid, Signal::TERM);
        }
    }
}

pub fn busy() -> bool {
    bench().busy
}

pub fn jobs() -> Value {
    let one = |j: &Job| json!({ "id": j.id, "what": j.what, "state": j.state, "percent": j.percent, "speed": j.speed, "left": j.left, "why": j.why });
    json!(bench().jobs.iter().map(one).collect::<Vec<_>>())
}

fn work() {
    loop {
        let job = {
            let mut b = bench();
            match b.jobs.iter_mut().find(|j| j.state == "waits") {
                Some(j) => {
                    j.state = "runs";
                    j.clone()
                }
                None => return b.busy = false,
            }
        };
        let end = run(&job);
        let mut b = bench();
        if let Some(j) = b.jobs.iter_mut().find(|j| j.id == job.id && j.state == "runs") {
            (j.state, j.why) = match end {
                Ok(()) => ("done", String::new()),
                Err(why) => ("failed", why),
            };
        }
    }
}

fn run(job: &Job) -> Result<(), String> {
    let id = job.id.as_str();
    if let Some(name) = makers::package(id) {
        let what = if job.what == "remove" { "remove" } else { "get" };
        let mut c = Command::new("pkexec");
        c.args(["/usr/libexec/lwk-maker", what, name]).stdin(Stdio::null());
        return watch(job, c, apt);
    }
    if afar::is(id) {
        // Whether it goes on, which it does not when somebody stopped it.
        let tell = |percent: f64, pid: Option<u32>| {
            let mut b = bench();
            let mine = b.jobs.iter_mut().find(|j| j.id == job.id && j.state == "runs");
            mine.map(|j| (j.percent, j.pid) = (percent, pid)).is_some()
        };
        return if job.what == "remove" { afar::remove(id, &tell) } else { afar::get(id, &tell) };
    }
    let watch = |job: &Job, words: &[&str]| watch(job, flatpak(words), progress);
    match job.what.as_str() {
        "list" => shelf::refresh(true).map(drop),
        "get" => {
            know()?;
            watch(job, &["install", "--user", "-y", "--or-update", "flathub", id])
        }
        "update" if id.is_empty() => watch(job, &["update", "--user", "-y"]),
        "update" => watch(job, &["update", "--user", "-y", id]),
        _ => {
            watch(job, &["uninstall", "--user", "-y", id])?;
            // Parts that only this one needed.
            let _ = watch(job, &["uninstall", "--user", "-y", "--unused"]);
            Ok(())
        }
    }
}

/// What a line says: how far it is in percent, how fast, and how long it still takes.
type Step = (f64, String, String);

fn watch(job: &Job, mut command: Command, follow: fn(&str) -> Option<Step>) -> Result<(), String> {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let mine = |b: &mut Bench, f: &mut dyn FnMut(&mut Job)| b.jobs.iter_mut().filter(|j| j.id == job.id && j.state == "runs").for_each(f);
    mine(&mut bench(), &mut |j| j.pid = Some(child.id()));
    // Both have to be read, or a long complaint blocks it.
    let bad = child.stderr.take();
    let bad = thread::spawn(move || {
        let mut text = String::new();
        let _ = bad.map(|mut b| b.read_to_string(&mut text));
        text
    });
    for line in child.stdout.take().into_iter().flat_map(|o| BufReader::new(o).lines().map_while(Result::ok)) {
        if let Some((percent, speed, left)) = follow(&line) {
            mine(&mut bench(), &mut |j| (j.percent, j.speed, j.left) = (percent.max(j.percent), speed.clone(), left.clone()));
        }
    }
    let end = child.wait().map_err(|e| e.to_string())?;
    let bad = bad.join().unwrap_or_default();
    mine(&mut bench(), &mut |j| j.pid = None);
    if end.success() {
        Ok(())
    } else {
        eprintln!("lwkstore: {command:?}: {}", bad.trim());
        Err(plain(&bad))
    }
}

/// "Installing 2/4… ████▌   47%  2.3 MB/s  00:12", as a part of the whole.
fn progress(line: &str) -> Option<Step> {
    let (before, after) = line.split_once('%')?;
    let part: f64 = before.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    let steps = before.split_whitespace().find_map(|w| {
        let (now, all) = w.trim_end_matches(['…', '.']).split_once('/')?;
        Some((now.parse::<f64>().ok()?, all.parse::<f64>().ok()?))
    });
    let (now, all) = steps.filter(|s| s.0 >= 1.0 && s.1 >= s.0).unwrap_or((1.0, 1.0));
    let mut rest = after.split("  ").map(str::trim).filter(|w| !w.is_empty());
    let speed = rest.next().unwrap_or("").replace('\u{a0}', " ");
    Some((((now - 1.0) * 100.0 + part.min(100.0)) / all, speed, rest.next().unwrap_or("").into()))
}

/// "dlstatus:3:47.5:Retrieving...", and then "pmstatus:code:60:Unpacking".
fn apt(line: &str) -> Option<Step> {
    let mut part = line.split(':');
    let what = part.next()?;
    // Names of packages can have a colon as well.
    let percent = part.find_map(|p| p.parse::<f64>().ok().filter(|_| p.contains('.')))?;
    let whole = match what {
        "dlstatus" => percent * 0.7,
        "pmstatus" => 70.0 + percent * 0.3,
        _ => return None,
    };
    Some((whole.min(99.0), String::new(), String::new()))
}

/// Why it did not work, in words that help.
fn plain(said: &str) -> String {
    let low = said.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if any(&["resolve", "connect", "network is unreachable", "timed out", "timeout", "while fetching", "unable to load summary"]) {
        "No internet. Try again when it is back, it goes on where it stopped.".into()
    } else if any(&["no space left", "min-free-space", "disk space", "not enough"]) {
        "There is not enough room on the disk for this.".into()
    } else if any(&["not installed"]) {
        "It is not installed any more.".into()
    } else {
        let line = said.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("That did not work.");
        line.trim_start_matches("error: ").chars().take(200).collect()
    }
}

/// What a table of flatpak says, one row after the other.
pub fn table(text: &str) -> Vec<Vec<String>> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').map(|c| c.trim().replace('\u{a0}', " ")).collect()).collect()
}

/// The size behind a word such as "Download".
pub fn fact(text: &str, name: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| l.starts_with(name));
    line.and_then(|l| l.split_once(':')).map(|l| l.1.trim().replace('\u{a0}', " ")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_progress() {
        let (percent, speed, left) = progress("Installing 2/4… ████▌                 50%  2.3\u{a0}MB/s  00:12").unwrap();
        assert_eq!((percent, speed.as_str(), left.as_str()), (37.5, "2.3 MB/s", "00:12"));
        assert_eq!(progress("Updating…                        7%").unwrap().0, 7.0);
        assert!(progress("Installing 1/3…").is_none() && progress("").is_none());
        assert_eq!(apt("dlstatus:3:50.0000:Retrieving file 3 of 9").unwrap().0, 35.0);
        assert_eq!(apt("pmstatus:libx:amd64:50.0000:Unpacking libx:amd64").unwrap().0, 85.0);
        assert!(apt("Reading package lists...").is_none() && apt("pmerror:x").is_none());
    }

    #[test]
    fn only_ids() {
        assert!(is_id("com.discordapp.Discord") && is_id("org.kde.kdenlive"));
        for bad in ["", "--user", "discord", "a.b", "-a.b.c", "a.b.c;rm", "../a.b.c", "a b.c.d"] {
            assert!(!is_id(bad), "{bad}");
        }
        assert!(add("get", "--all").is_err() && add("list", "a.b.c").is_err() && add("nonsense", "a.b.c").is_err());
    }

    #[test]
    fn says_why() {
        assert!(plain("error: While fetching https://x: [6] Could not resolve hostname").starts_with("No internet"));
        assert!(plain("error: min-free-space-percent '3%' would be exceeded").contains("room"));
        assert_eq!(plain("Warning: a\nerror: Something odd\n"), "Something odd");
        assert_eq!(plain(""), "That did not work.");
    }

    #[test]
    fn reads_tables() {
        assert_eq!(table("a.b.c\t1.0\t2.3\u{a0}MB\n\n"), [["a.b.c", "1.0", "2.3 MB"]]);
        assert_eq!(fact("\n   Ref: x\n   Download: 90.5\u{a0}MB\n", "Download"), "90.5 MB");
        assert_eq!(fact("", "Download"), "");
    }
}

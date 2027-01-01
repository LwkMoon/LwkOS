//! The worker. It has no window, so closing the app stops nothing. Everybody who wants
//! something from it, the window, the command line or the browser, asks here.

use crate::fetch::{self, End, Live, look};
use crate::jobs::{self, Job, Kind, Rules, Shape, State, keep};
use crate::{browser, grab, media, names, near, torrent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub jobs: Vec<Job>,
    pub rules: Rules,
    /// The browsers that may hand something over.
    pub friends: Vec<browser::Friend>,
    last: u64,
}

#[derive(Default)]
struct Hub {
    book: Book,
    lives: HashMap<u64, Arc<Live>>,
    speeds: HashMap<u64, Speed>,
    /// Waits until then before it tries again, and how often it did.
    holds: HashMap<u64, (Instant, u32)>,
    dirty: bool,
    /// Something came since the last time all was done.
    came: bool,
    /// The PC sleeps or goes off then.
    leaves: Option<Instant>,
}

struct Speed {
    at: Instant,
    got: u64,
    now: f64,
}

static HUB: Mutex<Option<Hub>> = Mutex::new(None);
static GUESTS: AtomicUsize = AtomicUsize::new(0);

fn with<T>(f: impl FnOnce(&mut Hub) -> T) -> T {
    let mut held: MutexGuard<Option<Hub>> = HUB.lock().unwrap_or_else(PoisonError::into_inner);
    f(held.get_or_insert_with(Hub::default))
}

/// Something in the book, for the browser's side.
pub fn book<T>(f: impl FnOnce(&mut Book) -> T) -> T {
    with(|h| {
        h.dirty = true;
        f(&mut h.book)
    })
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn socket() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map_or_else(media::data, PathBuf::from).join("lwkget.sock")
}

fn page() -> PathBuf {
    media::data().join("list.json")
}

pub fn read() -> Book {
    let text = fs::read_to_string(page()).unwrap_or_default();
    if text.is_empty() {
        return Book::default();
    }
    serde_json::from_str(&text).unwrap_or_else(|e| {
        // Never throw a list away only because one sign in it is wrong.
        eprintln!("lwkget: the list cannot be read: {e}");
        let _ = fs::copy(page(), page().with_extension("broken"));
        Book::default()
    })
}

/// Whether there is a reason to start after you signed in.
pub fn wanted() -> bool {
    let book = read();
    book.rules.browser || book.rules.near || book.jobs.iter().any(|j| matches!(j.state, State::Waits | State::Runs))
}

pub fn run() {
    let _ = fs::create_dir_all(media::data());
    if UnixStream::connect(socket()).is_ok() {
        return;
    }
    let _ = fs::remove_file(socket());
    let door = match UnixListener::bind(socket()) {
        Ok(d) => d,
        Err(e) => return eprintln!("lwkget: {e}"),
    };
    with(|h| {
        h.book = read();
        // The power went while they ran.
        h.book.jobs.iter_mut().filter(|j| j.state == State::Runs).for_each(|j| j.state = State::Waits);
        fetch::LIMIT.store(h.book.rules.limit * 1024, Relaxed);
    });
    browser::fit();
    thread::spawn(move || {
        for guest in door.incoming().flatten() {
            GUESTS.fetch_add(1, Relaxed);
            thread::spawn(move || {
                serve(guest);
                GUESTS.fetch_sub(1, Relaxed);
            });
        }
    });
    let (on, folder) = with(|h| (h.book.rules.near, h.book.rules.folder.clone()));
    near::mind(on, &folder);
    turn();
    near::mind(false, Path::new(""));
    let _ = fs::remove_file(socket());
}

fn serve(guest: UnixStream) {
    let Ok(mut to) = guest.try_clone() else { return };
    for line in BufReader::new(guest).lines().map_while(Result::ok) {
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        let name = v["name"].as_str().unwrap_or("");
        let said = match answer(name, &v["args"]) {
            Ok(v) => json!({ "good": v }),
            Err(e) => json!({ "bad": e }),
        };
        // These only look.
        if !["list", "look", "rules"].contains(&name) {
            ring();
        }
        if writeln!(to, "{said}").is_err() {
            return;
        }
    }
}

// ---- What runs when --------------------------------------------------------------------

/// Something has changed, so whoever decides what runs need not wait for its next round.
static BELL: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

fn ring() {
    *BELL.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
    BELL.1.notify_all();
}

fn listen(most: Duration) {
    let held = BELL.0.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut rung, _) = BELL.1.wait_timeout_while(held, most, |rung| !*rung).unwrap_or_else(PoisonError::into_inner);
    *rung = false;
}

fn turn() {
    let (mut idle, mut saved, mut clock) = (Instant::now(), Instant::now(), (Instant::now(), hour()));
    loop {
        listen(Duration::from_millis(250));
        if clock.0.elapsed() > Duration::from_secs(20) {
            clock = (Instant::now(), hour());
            let (on, folder) = with(|h| (h.book.rules.near, h.book.rules.folder.clone()));
            near::mind(on, &folder);
        }
        let (todo, busy, last) = with(|h| {
            h.measure();
            let held: Vec<u64> = h.holds.iter().filter(|(_, (t, _))| *t > Instant::now()).map(|(id, _)| *id).collect();
            let free: Vec<Job> = h.book.jobs.iter().filter(|j| !held.contains(&j.id)).cloned().collect();
            let todo: Vec<Job> = jobs::next(&free, &h.book.rules, clock.1).iter().filter_map(|id| h.begin(*id)).collect();
            let busy = h.book.jobs.iter().any(|j| matches!(j.state, State::Runs | State::Waits));
            (todo, busy, h.last_wish(busy))
        });
        for job in todo {
            thread::spawn(move || {
                let end = work(&job);
                with(|h| h.end(job.id, end));
                ring();
            });
        }
        if let Some((what, run)) = last {
            leave(&what, &run);
        }
        let runs = with(|h| !h.lives.is_empty());
        if with(|h| h.dirty) || runs && saved.elapsed() > Duration::from_secs(2) {
            saved = Instant::now();
            save();
        }
        if busy || GUESTS.load(Relaxed) > 0 || with(|h| h.book.rules.browser || h.book.rules.near || h.leaves.is_some()) {
            idle = Instant::now();
        } else if idle.elapsed() > Duration::from_secs(30) {
            return save();
        }
    }
}

fn save() {
    let text = with(|h| {
        h.dirty = false;
        serde_json::to_string(&h.book)
    });
    if let Err(e) = text.map_err(std::io::Error::other).and_then(|t| keep(&page(), &t)) {
        eprintln!("lwkget: the list cannot be written: {e}");
    }
}

/// Your hour, whatever the time zone.
fn hour() -> u32 {
    let out = Command::new("date").arg("+%H").output().ok();
    out.and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0)
}

impl Hub {
    fn job(&mut self, id: u64) -> Option<&mut Job> {
        self.book.jobs.iter_mut().find(|j| j.id == id)
    }

    fn begin(&mut self, id: u64) -> Option<Job> {
        let job = self.job(id)?;
        job.state = State::Runs;
        job.why.clear();
        let job = job.clone();
        let live = Live::default();
        live.got.store(job.got, Relaxed);
        live.size.store(job.size, Relaxed);
        self.lives.insert(id, Arc::new(live));
        self.speeds.remove(&id);
        (self.dirty, self.came) = (true, true);
        Some(job)
    }

    /// What the connections know goes into the list, and how fast it is.
    fn measure(&mut self) {
        for (id, live) in &self.lives {
            let got = live.got.load(Relaxed);
            let speed = self.speeds.entry(*id).or_insert(Speed { at: Instant::now(), got, now: 0.0 });
            let gone = speed.at.elapsed().as_secs_f64();
            if gone > 0.4 {
                let here = got.saturating_sub(speed.got) as f64 / gone;
                let calm = if speed.now == 0.0 { 1.0 } else { 0.35 };
                *speed = Speed { at: Instant::now(), got, now: speed.now * (1.0 - calm) + here * calm };
            }
            if let Some(j) = self.book.jobs.iter_mut().find(|j| j.id == *id) {
                j.got = got;
                j.size = live.size.load(Relaxed).max(if j.kind == Kind::File { j.size } else { 0 });
                let name = look(&live.name);
                if !name.is_empty() && !j.named {
                    j.name = name;
                }
                if j.kind == Kind::File {
                    (j.parts, j.tag) = (look(&live.parts), look(&live.tag));
                }
            }
        }
    }

    fn end(&mut self, id: u64, end: Result<End, String>) {
        self.measure();
        self.lives.remove(&id);
        self.speeds.remove(&id);
        self.dirty = true;
        let notify = self.book.rules.notify;
        let tries = self.holds.get(&id).map_or(0, |h| h.1);
        let Some(job) = self.job(id) else { return };
        match end {
            Ok(End::Stopped) => {
                // Removed ones are gone already. Nobody else stops something that is not paused.
                if job.state == State::Runs {
                    job.state = State::Paused;
                }
                return;
            }
            Ok(End::Done(about)) => {
                (job.state, job.ended) = (State::Done, now());
                if about.size > 0 {
                    (job.size, job.got) = (about.size, about.size);
                }
                job.headers.clear();
                job.parts.clear();
            }
            Err(why) => {
                // Without internet it is nobody's fault, and it goes on when it is back.
                let net = ["no internet", "does not answer", "hung up", "connection broke"].iter().any(|w| why.contains(w));
                if net && tries < 40 {
                    job.state = State::Waits;
                    job.why = format!("{why} It tries again by itself.");
                    self.holds.insert(id, (Instant::now() + Duration::from_secs(30), tries + 1));
                    return;
                }
                (job.state, job.why, job.ended) = (State::Failed, why, now());
                if job.got == 0 && job.kind == Kind::File {
                    let _ = fs::remove_file(half(job));
                }
            }
        }
        let job = job.clone();
        self.holds.remove(&id);
        if notify {
            thread::spawn(move || tell(&job));
        }
    }

    /// When all is there, the PC may sleep. You get a minute to say no.
    fn last_wish(&mut self, busy: bool) -> Option<(String, String)> {
        if busy || self.book.rules.then.is_empty() {
            self.leaves = None;
            return None;
        }
        if !self.came {
            return None;
        }
        let quick = self.book.rules.then == "run";
        match self.leaves {
            None => {
                self.leaves = Some(Instant::now() + Duration::from_secs(if quick { 0 } else { 60 }));
                if !quick {
                    let text =
                        if self.book.rules.then == "off" { "The PC turns off in a minute." } else { "The PC goes to sleep in a minute." };
                    thread::spawn(move || say("All downloads are here", &format!("{text} Open LwkGet to stop that."), &[]));
                }
                None
            }
            Some(t) if t > Instant::now() => None,
            Some(_) => {
                (self.leaves, self.came, self.dirty) = (None, false, true);
                // Only this once. Nobody wants a PC that turns off after every file.
                Some((std::mem::take(&mut self.book.rules.then), self.book.rules.run.clone()))
            }
        }
    }

    fn stop(&mut self, id: u64, to: State) {
        if let Some(live) = self.lives.get(&id) {
            live.stop.store(true, Relaxed);
        }
        if let Some(j) = self.job(id) {
            if matches!(j.state, State::Runs | State::Waits) {
                j.state = to;
            }
        }
        self.dirty = true;
    }
}

fn leave(what: &str, run: &str) {
    save();
    let (program, args): (&str, Vec<&str>) = match what {
        "sleep" => ("systemctl", vec!["suspend"]),
        "off" => ("systemctl", vec!["poweroff"]),
        "run" if !run.trim().is_empty() => ("sh", vec!["-c", run]),
        _ => return,
    };
    match Command::new(program).args(args).stdin(Stdio::null()).spawn() {
        Ok(mut c) => drop(thread::spawn(move || c.wait())),
        Err(e) => eprintln!("lwkget: {program}: {e}"),
    }
}

// ---- One download ----------------------------------------------------------------------

fn work(job: &Job) -> Result<End, String> {
    let (rules, live) = with(|h| (h.book.rules.clone(), h.lives.get(&job.id).cloned()));
    let Some(live) = live else { return Ok(End::Stopped) };
    fs::create_dir_all(&job.folder).map_err(|e| format!("{} cannot be made: {e}", job.folder.display()))?;
    let end = match job.kind {
        Kind::File => file(job, &rules, &live),
        Kind::Media => {
            let end = media::get(job, &rules, &live);
            if matches!(end, Ok(End::Done(_))) {
                let _ = fs::remove_dir_all(media::nest(job.id));
                settle(job.id, PathBuf::from(look(&live.tag)));
            }
            end
        }
        Kind::Torrent => {
            let end = torrent::get(job, &rules, &live);
            if matches!(end, Ok(End::Done(_))) {
                let from = PathBuf::from(look(&live.tag));
                let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("The torrent was empty.")?;
                let to = names::free(&job.folder, &name, Path::exists);
                fs::rename(&from, &to).map_err(|e| format!("It cannot be moved: {e}"))?;
                let _ = fs::remove_dir_all(torrent::nest(job));
                settle(job.id, to);
            }
            end
        }
    }?;
    Ok(end)
}

fn settle(id: u64, file: PathBuf) {
    with(|h| {
        if let Some(j) = h.job(id) {
            if let Some(name) = file.file_name() {
                j.name = name.to_string_lossy().into_owned();
            }
            j.file = file;
        }
    });
}

fn half(job: &Job) -> PathBuf {
    job.folder.join(format!(".lwkget-{}.part", job.id))
}

fn file(job: &Job, rules: &Rules, live: &Live) -> Result<End, String> {
    let want = fetch::Want {
        url: job.url.clone(),
        file: half(job),
        headers: job.headers.clone(),
        most: rules.wires,
        parts: job.parts.clone(),
        tag: job.tag.clone(),
    };
    let end = fetch::get(&want, live)?;
    let End::Done(about) = end else { return Ok(end) };
    if !job.sha.is_empty() {
        fetch::put(&live.word, "Checking it");
        if media::sha(&want.file).is_none_or(|s| !s.eq_ignore_ascii_case(&job.sha)) {
            let _ = fs::remove_file(&want.file);
            with(|h| h.job(job.id).map(|j| (j.parts.clear(), j.tag.clear())));
            return Err("What came is not what it should be, so it was thrown away. Try it again.".into());
        }
    }
    let name = match &about.name {
        Some(name) if !job.named => name.clone(),
        _ if job.named => job.name.clone(),
        _ => names::finish(job.name.clone(), &about.mime),
    };
    // Its name decides where it goes, and that is only sure now.
    let folder =
        if job.folder == rules.room(Kind::File, &job.name, false) { rules.room(Kind::File, &name, false) } else { job.folder.clone() };
    let _ = fs::create_dir_all(&folder);
    let to = names::free(&folder, &name, Path::exists);
    if let Some(up) = to.parent() {
        let _ = fs::create_dir_all(up);
    }
    fs::rename(&want.file, &to).map_err(|e| format!("It cannot be moved: {e}"))?;
    settle(job.id, to);
    Ok(End::Done(about))
}

// ---- Telling you -----------------------------------------------------------------------

fn tell(job: &Job) {
    if job.state == State::Failed {
        return drop(say("A download did not work", &format!("{}: {}", job.name, job.why), &[]));
    }
    let place = job.file.parent().and_then(Path::file_name).map_or_else(String::new, |f| f.to_string_lossy().into_owned());
    match say(&job.name, &format!("It is in {place}."), &[("default", "Open"), ("folder", "Show in folder")]).as_str() {
        "default" => show(&job.file, false),
        "folder" => show(&job.file, true),
        _ => {}
    }
}

/// Which of the buttons was pressed, if any.
fn say(title: &str, text: &str, buttons: &[(&str, &str)]) -> String {
    let mut c = Command::new("notify-send");
    c.args(["-a", "LwkGet", "-i", "folder-download"]);
    for (key, name) in buttons {
        c.arg("-A").arg(format!("{key}={name}"));
    }
    let out = c.arg("--").arg(title).arg(text).stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

pub fn show(file: &Path, folder: bool) {
    let at = if folder { file.parent().unwrap_or(file) } else { file };
    if let Ok(mut c) = Command::new("xdg-open").arg(at).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        thread::spawn(move || c.wait());
    }
}

// ---- What can be asked -----------------------------------------------------------------

pub fn answer(name: &str, args: &Value) -> Result<Value, String> {
    let text = |k: &str| args[k].as_str().unwrap_or("").trim().to_string();
    let ids = || match args["id"].as_u64() {
        Some(id) => vec![id],
        None => with(|h| h.book.jobs.iter().map(|j| j.id).collect()),
    };
    match name {
        "list" => Ok(with(|h| h.list())),
        "look" => see(&text("url")),
        "add" => add(args),
        "pause" => {
            with(|h| ids_of(h, &ids_in(args)).into_iter().for_each(|id| h.stop(id, State::Paused)));
            Ok(json!(true))
        }
        "resume" => {
            for id in ids() {
                with(|h| {
                    let all = args["id"].is_null();
                    h.holds.remove(&id);
                    // The old one may still be putting its things away.
                    let runs = h.lives.contains_key(&id);
                    if let Some(j) = h.job(id).filter(|j| j.state == State::Paused || j.state == State::Failed && !all) {
                        if !runs {
                            (j.state, j.why) = (State::Waits, String::new());
                        }
                    }
                    h.dirty = true;
                });
            }
            Ok(json!(true))
        }
        "remove" => remove(args["id"].as_u64().ok_or("Which one?")?, args["file"] == true),
        "clear" => {
            with(|h| {
                h.book.jobs.retain(|j| j.state != State::Done);
                h.dirty = true;
            });
            sweep();
            Ok(json!(true))
        }
        "move" => with(|h| {
            let at = h.book.jobs.iter().position(|j| Some(j.id) == args["id"].as_u64()).ok_or("Which one?")?;
            let to = at.saturating_add_signed(args["by"].as_i64().unwrap_or(0) as isize).min(h.book.jobs.len() - 1);
            let job = h.book.jobs.remove(at);
            h.book.jobs.insert(to, job);
            h.dirty = true;
            Ok(json!(true))
        }),
        "rules" => {
            let rules = with(|h| serde_json::to_value(&h.book.rules)).map_err(|e| e.to_string())?;
            let friends: Vec<Value> = with(|h| h.book.friends.iter().map(|f| json!({ "name": f.name, "id": f.id })).collect());
            let browsers: Vec<String> = media::browsers().into_iter().map(|b| b.0).collect();
            Ok(json!({ "rules": rules, "browsers": browsers, "friends": friends }))
        }
        "set" => set(args),
        "stay" => {
            with(|h| {
                h.book.rules.then.clear();
                (h.leaves, h.dirty) = (None, true);
            });
            Ok(json!(true))
        }
        "tool" => {
            media::ready(args["now"] == true)?;
            Ok(json!(media::version()))
        }
        "friend" => browser::decide(args["yes"] == true),
        "unfriend" => {
            let id = text("id");
            book(|b| b.friends.retain(|f| f.id != id));
            Ok(json!(true))
        }
        other => Err(format!("unknown: {other}")),
    }
}

fn ids_in(args: &Value) -> Option<u64> {
    args["id"].as_u64()
}
fn ids_of(h: &Hub, id: &Option<u64>) -> Vec<u64> {
    id.map_or_else(|| h.book.jobs.iter().map(|j| j.id).collect(), |id| vec![id])
}

impl Hub {
    fn list(&self) -> Value {
        let one = |j: &Job| {
            let live = self.lives.get(&j.id);
            let word = live.map(|l| look(&l.word)).unwrap_or_default();
            json!({
                "id": j.id, "url": j.url, "host": names::host(&j.url), "kind": j.kind, "state": j.state, "name": j.name, "file": j.file, "folder": j.folder,
                "what": match j.kind { Kind::Media if j.shape.audio => "music", Kind::Media => "video", Kind::Torrent => "torrent", Kind::File => names::kind(&j.name) },
                "size": j.size, "got": j.got, "why": j.why, "word": word, "picture": j.picture, "ended": j.ended,
                "speed": self.speeds.get(&j.id).map_or(0.0, |s| s.now), "wires": live.map_or(0, |l| l.wires.load(Relaxed)), "fields": live.map(|l| look(&l.fields)).unwrap_or_default(),
            })
        };
        json!({
            "jobs": self.book.jobs.iter().map(one).collect::<Vec<_>>(),
            "leaves": self.leaves.map(|t| t.saturating_duration_since(Instant::now()).as_secs()),
            "then": self.book.rules.then, "limit": self.book.rules.limit,
            "asks": browser::asks(),
        })
    }
}

/// What is behind an address, so that you can pick before it begins.
fn see(url: &str) -> Result<Value, String> {
    let url = jobs::links(url).into_iter().next().ok_or("This is no address.")?;
    let rules = with(|h| h.book.rules.clone());
    let with_url = |mut v: Value| {
        v["url"] = json!(url);
        v
    };
    let plain = |about: &fetch::About, at: &str| {
        let name = about.name.clone().unwrap_or_else(|| names::finish(names::of_url(at), &about.mime));
        json!({ "kind": "file", "title": name, "site": names::host(&url), "size": about.size, "what": names::kind(&name) })
    };
    if let Some(list) = grab::hug(&url) {
        return list.map(with_url);
    }
    match jobs::guess(&url) {
        Some(Kind::Torrent) => {
            let name = url
                .split(['?', '&'])
                .find_map(|p| p.strip_prefix("dn="))
                .map(|n| names::plain(&n.replace('+', " ")))
                .unwrap_or_else(|| if url.starts_with("magnet:") { "Magnet link".into() } else { names::of_url(&url) });
            let Some((title, files)) = torrent::inside(&url) else {
                // A magnet may just be slow. A file that is not there never becomes one.
                if !url.to_lowercase().starts_with("magnet:") {
                    return Err("There is no torrent at this address, or the site does not hand it out.".into());
                }
                return Ok(with_url(json!({ "kind": "torrent", "title": name, "site": "" })));
            };
            let size: u64 = files.iter().map(|f| f.1).sum();
            let list: Vec<Value> = files.iter().enumerate().map(|(n, f)| json!({ "name": f.0, "size": f.1, "n": n + 1 })).collect();
            let list = if list.len() > 1 { json!(list) } else { Value::Null };
            return Ok(with_url(json!({ "kind": "torrent", "title": title, "site": "", "size": size, "list": list })));
        }
        Some(Kind::File) => {
            let (about, at) = fetch::peek(&url, &[])?;
            // Some put a page with a button where the file should be.
            if !about.mime.starts_with("text/html") {
                return Ok(with_url(plain(&about, &at)));
            }
        }
        _ => {}
    }
    let about = fetch::peek(&url, &[]);
    if let Ok((about, at)) = &about {
        let mime = about.mime.as_str();
        if !(mime.is_empty()
            || mime.starts_with("text/html")
            || mime.contains("xhtml")
            || mime.contains("mpegurl")
            || mime.contains("dash+xml"))
        {
            return Ok(with_url(plain(about, at)));
        }
    }
    let media = media::on(&url, &rules);
    if let Ok(Some(mut v)) = media {
        let picture = v["picture"].as_str().filter(|p| !p.is_empty()).and_then(frame).unwrap_or_default();
        v["picture"] = json!(picture);
        return Ok(with_url(v));
    }
    media?;
    // No video. Perhaps there are files on it.
    let v = grab::page(&url)?;
    if v["list"].as_array().is_some_and(|l| !l.is_empty()) {
        Ok(with_url(v))
    } else {
        Err("There is nothing to download on this page.".into())
    }
}

/// The picture of a video, in our own folder.
fn frame(url: &str) -> Option<String> {
    let (bytes, _) = fetch::bytes(url, &[], 4 << 20).ok()?;
    let name = format!("{:016x}", url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)));
    fs::create_dir_all(pictures()).ok()?;
    fs::write(pictures().join(&name), bytes).ok()?;
    Some(name)
}

pub fn pictures() -> PathBuf {
    media::data().join("pictures")
}

/// Pictures nobody needs any more.
fn sweep() {
    let used: Vec<String> = with(|h| h.book.jobs.iter().map(|j| j.picture.clone()).collect());
    for file in fs::read_dir(pictures()).into_iter().flatten().flatten() {
        if !used.iter().any(|u| file.file_name() == u.as_str()) {
            let _ = fs::remove_file(file.path());
        }
    }
}

/// One address or many, each with what is known about it.
fn add(args: &Value) -> Result<Value, String> {
    let rules = with(|h| h.book.rules.clone());
    let shape: Shape = if args["shape"].is_object() {
        serde_json::from_value(args["shape"].clone()).map_err(|e| e.to_string())?
    } else {
        rules.shape.clone()
    };
    let list: Vec<Value> = match &args["urls"] {
        Value::Array(a) => a.clone(),
        Value::String(s) => jobs::links(s).into_iter().map(Value::from).collect(),
        _ => Vec::new(),
    };
    let headers: Vec<String> = args["headers"]
        .as_array()
        .map(|h| h.iter().filter_map(|h| h.as_str()).filter(|h| !h.contains(['\r', '\n'])).map(str::to_string).collect())
        .unwrap_or_default();
    let mut ids = Vec::new();
    for one in list {
        let url = one.as_str().or(one["url"].as_str()).unwrap_or("").to_string();
        let Some(url) = jobs::links(&url).into_iter().next().filter(|u| url.len() == u.len() || url.len() + 8 == u.len()) else { continue };
        let kind = match args["kind"].as_str().or(one["kind"].as_str()) {
            Some("media") => Kind::Media,
            Some("torrent") => Kind::Torrent,
            Some("file") => Kind::File,
            // Nobody has looked yet.
            _ => jobs::guess(&url).unwrap_or_else(|| match fetch::peek(&url, &headers) {
                Ok((a, _)) if a.mime.starts_with("text/html") || a.mime.contains("mpegurl") => Kind::Media,
                _ => Kind::File,
            }),
        };
        // A name may be a small path, as the files of a model have it, but never lead out of the folder.
        let given = one["name"].as_str().or(args["name"].as_str()).unwrap_or("");
        let name: Vec<String> = given.split('/').map(names::clean).filter(|n| !n.is_empty()).collect();
        let named = !name.is_empty() && kind == Kind::File && one["guess"] != true;
        let name = if name.is_empty() { names::of_url(&url) } else { name.join("/") };
        let folder = args["folder"]
            .as_str()
            .filter(|f| Path::new(f).is_absolute())
            .map_or_else(|| rules.room(kind, &name, shape.audio), PathBuf::from);
        let id = with(|h| {
            let b = &mut h.book;
            b.last = b.last.max(b.jobs.iter().map(|j| j.id).max().unwrap_or(0)) + 1;
            b.jobs.push(Job {
                id: b.last,
                url,
                kind,
                name,
                named,
                folder,
                shape: shape.clone(),
                headers: headers.clone(),
                size: one["size"].as_u64().unwrap_or(0),
                sha: one["sha"].as_str().unwrap_or("").into(),
                picture: one["picture"].as_str().unwrap_or("").chars().filter(char::is_ascii_hexdigit).collect(),
                state: if args["later"] == true { State::Paused } else { State::Waits },
                added: now(),
                ..Job::default()
            });
            h.dirty = true;
            h.book.last
        });
        ids.push(id);
    }
    if ids.is_empty() { Err("There is no address in it.".into()) } else { Ok(json!(ids)) }
}

fn remove(id: u64, file: bool) -> Result<Value, String> {
    let (job, live) = with(|h| {
        h.stop(id, State::Paused);
        let at = h.book.jobs.iter().position(|j| j.id == id)?;
        Some((h.book.jobs.remove(at), h.lives.get(&id).cloned()))
    })
    .ok_or("It is not in the list.")?;
    thread::spawn(move || {
        // First it has to let go of its files.
        for _ in 0..80 {
            if live.is_none() || with(|h| !h.lives.contains_key(&id)) {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = fs::remove_file(half(&job));
        let _ = fs::remove_dir_all(media::nest(id));
        if job.kind == Kind::Torrent {
            let _ = fs::remove_dir_all(torrent::nest(&job));
        }
        if file && job.state == State::Done && job.file.is_absolute() && job.file.starts_with(&job.folder) && job.file != job.folder {
            // To the trash, never gone for good.
            let _ = Command::new("gio").args(["trash", "--"]).arg(&job.file).status();
        }
        sweep();
    });
    Ok(json!(true))
}

fn set(args: &Value) -> Result<Value, String> {
    let key = args["key"].as_str().unwrap_or("");
    with(|h| {
        let mut all = serde_json::to_value(&h.book.rules).map_err(|e| e.to_string())?;
        let slot = all.pointer_mut(&format!("/{}", key.replace('.', "/"))).ok_or("There is no such setting.")?;
        *slot = args["value"].clone();
        h.book.rules = serde_json::from_value::<Rules>(all).map_err(|e| e.to_string())?.sane();
        h.dirty = true;
        h.came |= key == "then" && !h.lives.is_empty();
        fetch::LIMIT.store(h.book.rules.limit * 1024, Relaxed);
        Ok::<_, String>(())
    })?;
    if ["near", "folder"].contains(&key) {
        let (on, folder) = with(|h| (h.book.rules.near, h.book.rules.folder.clone()));
        near::mind(on, &folder);
    }
    if key == "browser" {
        browser::fit();
    }
    Ok(json!(true))
}

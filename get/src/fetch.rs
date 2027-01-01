//! Gets one file over as many connections as it is worth. curl speaks the languages
//! of the servers, this decides who gets what and puts it in its place.

use crate::names;
use crate::parts::Parts;
use curl::easy::{Easy2, Handler, List, WriteError};
use curl::multi::{Easy2Handle, Multi};
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Less than this is not worth a connection of its own.
const LEAST: u64 = 512 * 1024;
/// How often it asks itself whether more connections would help, and what is there so soon that they would not.
const STEP: Duration = Duration::from_millis(120);
const SOON: f64 = 1.5;
/// So many times in a row nothing may come before it gives up.
const TRIES: u32 = 7;
const AGENT: &str = concat!("LwkGet/", env!("CARGO_PKG_VERSION"), " (LwkOS)");

#[derive(Clone, Debug, Default)]
pub struct Want {
    pub url: String,
    /// It is written there, and gets its real name afterwards.
    pub file: PathBuf,
    /// What a browser would send along: where you came from, and who you are there.
    pub headers: Vec<String>,
    pub most: usize,
    /// How far it was the last time, and what the server called this version of the file.
    pub parts: String,
    pub tag: String,
}

/// How it goes, for everybody who wants to look.
#[derive(Default)]
pub struct Live {
    pub stop: AtomicBool,
    pub got: AtomicU64,
    /// 0 as long as nobody knows.
    pub size: AtomicU64,
    pub wires: AtomicUsize,
    pub parts: Mutex<String>,
    pub fields: Mutex<String>,
    pub tag: Mutex<String>,
    /// What it is called, as soon as the server says so.
    pub name: Mutex<String>,
    /// Anything else there is to say, like "Joining sound and picture".
    pub word: Mutex<String>,
}

pub fn put(at: &Mutex<String>, text: impl Into<String>) {
    *at.lock().unwrap_or_else(PoisonError::into_inner) = text.into();
}
pub fn look(at: &Mutex<String>) -> String {
    at.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[derive(Debug, PartialEq)]
pub enum End {
    Done(About),
    Stopped,
}

/// What the server said about the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub name: Option<String>,
    pub mime: String,
    pub size: u64,
}

// ---- Not faster than you allow -------------------------------------------------------

/// Bytes in a second for everything together. 0 is as fast as it goes.
pub static LIMIT: AtomicU64 = AtomicU64::new(0);
static SPENT: Mutex<Option<(Instant, f64)>> = Mutex::new(None);

/// Waits until there is room for that many bytes. The server notices by itself and slows down.
fn spend(n: u64) {
    let limit = LIMIT.load(Relaxed);
    if limit == 0 {
        return;
    }
    let wait = {
        let mut held = SPENT.lock().unwrap_or_else(PoisonError::into_inner);
        let (since, owed) = held.unwrap_or((Instant::now(), 0.0));
        // What came in the meantime is paid off.
        let owed = (owed - since.elapsed().as_secs_f64()).max(-0.25) + n as f64 / limit as f64;
        *held = Some((Instant::now(), owed));
        owed
    };
    if wait > 0.0 {
        std::thread::sleep(Duration::from_secs_f64(wait.min(2.0)));
    }
}

// ---- One connection ------------------------------------------------------------------

#[derive(Clone, Default)]
struct Head {
    status: u32,
    /// The size of the whole file, from "bytes 0-99/1000".
    whole: Option<u64>,
    begins: Option<u64>,
    long: Option<u64>,
    tag: String,
    about: About,
    later: u64,
}

struct Work {
    file: File,
    parts: Parts,
    /// The server has said what it can, and the pieces are known.
    settled: bool,
    /// It can begin in the middle, so more connections help.
    split: bool,
    tag: String,
    about: About,
    trouble: Option<String>,
    /// It is another file than the last time.
    other: bool,
}

struct Hand {
    work: Rc<RefCell<Work>>,
    /// Its piece is the one that begins here.
    from: u64,
    at: u64,
    /// Where it was asked to begin.
    begin: u64,
    head: Head,
    /// A server of files, not of pages.
    ftp: bool,
}

impl Handler for Hand {
    fn header(&mut self, data: &[u8]) -> bool {
        self.head.read(&String::from_utf8_lossy(data));
        true
    }

    fn write(&mut self, data: &[u8]) -> Result<usize, WriteError> {
        let mut work = self.work.borrow_mut();
        if !self.ftp && !(200..300).contains(&self.head.status) {
            // The page that says what went wrong. Nobody needs it.
            return Ok(data.len());
        }
        if !work.settled {
            let kept = settle(&mut work, &self.head, self.ftp);
            if !work.split {
                // All of it comes, from the beginning.
                (self.from, self.at, self.begin) = (0, 0, 0);
            } else if !kept && self.begin > 0 {
                work.other = true;
                return Ok(0);
            }
        } else if self.head.status == 200 && self.begin > 0 && !self.ftp {
            // Somebody has put another file there, or this server forgot that it can do pieces.
            work.other = true;
            return Ok(0);
        }
        if self.head.begins.is_some_and(|b| b != self.begin) {
            work.trouble = Some("The server sends another piece than the one that was asked for.".into());
            return Ok(0);
        }
        let n = work.parts.room(self.from, data.len() as u64);
        if n > 0 {
            if let Err(e) = work.file.write_all_at(&data[..n as usize], self.at) {
                work.trouble =
                    Some(if e.raw_os_error() == Some(28) { "The disk is full.".into() } else { format!("It cannot be written: {e}") });
                return Ok(0);
            }
            work.parts.wrote(self.from, n);
            self.at += n;
        }
        drop(work);
        spend(n);
        // Less than it was given ends this connection. Its piece is done, or somebody else took the rest.
        Ok(n as usize)
    }
}

/// The first answer decides how the rest is done. Whether what is there already still counts.
fn settle(work: &mut Work, head: &Head, ftp: bool) -> bool {
    work.settled = true;
    work.split = !ftp && head.status == 206 && head.whole.is_some();
    work.about = head.about.clone();
    let size = if work.split { head.whole } else { head.long };
    // Going on where it stopped only works with the same file.
    let kept = work.split && work.parts.size() == size.unwrap_or(0);
    if !kept {
        work.parts = Parts::whole(size.unwrap_or(u64::MAX));
        work.parts.take(1);
    }
    work.tag.clone_from(&head.tag);
    work.about.size = size.unwrap_or(0);
    kept
}

impl Head {
    fn read(&mut self, line: &str) {
        let line = line.trim_end();
        if line.starts_with("HTTP/") {
            // After a detour the next answer starts from the beginning.
            *self = Head { status: line.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0), ..Head::default() };
            return;
        }
        let Some((key, value)) = line.split_once(':') else { return };
        let value = value.trim();
        match key.to_ascii_lowercase().as_str() {
            "content-range" => {
                let (span, whole) = value.trim_start_matches("bytes").trim().split_once('/').unwrap_or_default();
                self.whole = whole.parse().ok();
                self.begins = span.split('-').next().and_then(|b| b.parse().ok());
            }
            "content-length" => self.long = value.parse().ok(),
            // A weak one may stand for two files that only look the same.
            "etag" if !value.starts_with("W/") => self.tag = value.into(),
            "last-modified" if self.tag.is_empty() => self.tag = value.into(),
            "content-disposition" => self.about.name = names::told(value),
            "content-type" => self.about.mime = value.into(),
            "retry-after" => self.later = value.parse().unwrap_or(5).min(60),
            _ => {}
        }
    }
}

// ---- All of them together ------------------------------------------------------------

fn hand(want: &Want, work: &Rc<RefCell<Work>>, from: u64, at: u64, to: Option<u64>) -> Result<Easy2<Hand>, curl::Error> {
    let ftp = want.url.to_lowercase().starts_with("ftp");
    let mut easy = Easy2::new(Hand { work: work.clone(), from, at, begin: at, head: Head::default(), ftp });
    easy.url(&want.url)?;
    easy.useragent(want.headers.iter().find_map(|h| h.strip_prefix("User-Agent: ")).unwrap_or(AGENT))?;
    easy.follow_location(true)?;
    easy.max_redirections(12)?;
    easy.connect_timeout(Duration::from_secs(20))?;
    // A connection that is as good as dead is worse than a new one.
    easy.low_speed_limit(200)?;
    easy.low_speed_time(Duration::from_secs(25))?;
    easy.tcp_keepalive(true)?;
    easy.buffer_size(256 * 1024)?;
    let mut list = List::new();
    for h in want.headers.iter().filter(|h| !h.starts_with("User-Agent: ") && !h.contains(['\r', '\n'])) {
        list.append(h)?;
    }
    let tag = work.borrow().tag.clone();
    if !ftp {
        easy.range(&format!("{at}-{}", to.map_or(String::new(), |t| (t - 1).to_string())))?;
        if at > 0 && !tag.is_empty() {
            list.append(&format!("If-Range: {tag}"))?;
        }
    }
    easy.http_headers(list)?;
    Ok(easy)
}

/// Fetches it, or what is missing of it. Comes back when it is there, or when it was stopped.
pub fn get(want: &Want, live: &Live) -> Result<End, String> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&want.file)
        .map_err(|e| format!("It cannot be written: {e}"))?;
    let old = Parts::read(&want.parts).filter(|p| file.metadata().is_ok_and(|m| m.len() >= p.size()) && p.size() < u64::MAX);
    let tag = if old.is_some() { want.tag.clone() } else { String::new() };
    let fresh = |parts: Option<Parts>, tag: String, file: File| Work {
        file,
        parts: parts.unwrap_or_else(|| Parts::whole(u64::MAX)),
        settled: false,
        split: false,
        tag,
        about: About::default(),
        trouble: None,
        other: false,
    };
    if old.as_ref().is_some_and(Parts::done) {
        return Ok(End::Done(About { size: old.map_or(0, |p| p.size()), ..About::default() }));
    }
    let work = Rc::new(RefCell::new(fresh(old, tag, file)));
    let fail = |e: &dyn std::fmt::Display| e.to_string();

    let mut multi = Multi::new();
    // Each connection is one of its own. Sharing one would be no faster.
    multi.pipelining(false, false).map_err(|e| fail(&e))?;
    let mut busy: Vec<(usize, Easy2Handle<Hand>)> = Vec::new();
    let (mut count, mut most, mut tries, mut best) = (0usize, want.most.clamp(1, 32), 0u32, 0u64);
    let (mut allowed, mut grown, mut rest, mut noted) = (1usize, Instant::now(), None::<Instant>, Instant::now());
    let (mut room_checked, mut before) = (false, None::<u64>);
    loop {
        if live.stop.load(Relaxed) {
            drop(busy);
            note(&work.borrow(), live, 0);
            let _ = work.borrow().file.sync_data();
            return Ok(End::Stopped);
        }
        // More of them, step by step: a server that is asked thirty-two times at once shuts the door.
        // Greeting another one takes longer than the rest of a file that is nearly there.
        let settled = work.borrow().settled;
        if !settled {
            (grown, before) = (Instant::now(), None);
        } else if allowed < most && grown.elapsed() > STEP {
            let w = work.borrow();
            let got = w.parts.got();
            let speed = got.saturating_sub(before.unwrap_or(0)) as f64 / grown.elapsed().as_secs_f64();
            let left = w.parts.size().saturating_sub(got) as f64;
            if left > speed * SOON {
                allowed = (allowed * 2).max(4).min(most);
            }
            (grown, before) = (Instant::now(), Some(got));
        }
        if settled && !room_checked {
            room_checked = true;
            let w = work.borrow();
            if w.about.size > 0 {
                let missing = w.parts.size() - w.parts.got();
                if room(&want.file).is_some_and(|r| r < missing + 50_000_000) {
                    return Err("There is not enough room on the disk.".into());
                }
                // So the disk keeps it together, and it cannot run full halfway.
                let _ = w.file.set_len(w.parts.size());
            }
        }
        let waits = rest.is_some_and(|r| r > Instant::now());
        while !waits && busy.len() < if settled && work.borrow().split { allowed.min(most) } else { 1 } {
            let taken = work.borrow_mut().parts.take(LEAST);
            let Some(p) = taken else { break };
            // The very first one asks for all there is. Where it has to end shows later.
            let to = (settled && p.to < u64::MAX).then_some(p.to);
            let easy = hand(want, &work, p.from, p.at, to).map_err(|e| fail(&e))?;
            let mut handle = multi.add2(easy).map_err(|e| fail(&e))?;
            count += 1;
            handle.set_token(count).map_err(|e| fail(&e))?;
            busy.push((count, handle));
            if !settled {
                break;
            }
        }
        multi.perform().map_err(|e| fail(&e))?;
        let mut over = Vec::new();
        multi.messages(|m| {
            if let (Ok(token), Some(result)) = (m.token(), m.result()) {
                over.push((token, result));
            }
        });
        for (token, result) in over {
            let Some(i) = busy.iter().position(|b| b.0 == token) else { continue };
            let (_, handle) = busy.swap_remove(i);
            let easy = multi.remove2(handle).map_err(|e| fail(&e))?;
            let (head, from) = (easy.get_ref().head.clone(), easy.get_ref().from);
            let mut w = work.borrow_mut();
            if let Some(why) = w.trouble.take() {
                return Err(why);
            }
            if std::mem::take(&mut w.other) {
                // From the beginning, with what is there now.
                busy.clear();
                let file = w.file.try_clone().map_err(|e| fail(&e))?;
                *w = fresh(None, String::new(), file);
                (allowed, room_checked) = (1, false);
                tries += 1;
                if tries > TRIES {
                    return Err("The file on the server changes all the time.".into());
                }
                break;
            }
            let fine = w.parts.leave(from);
            let bad = head.status >= 400;
            if !w.settled && result.is_ok() && !bad {
                // An empty file. There was never anything to write.
                settle(&mut w, &head, easy.get_ref().ftp);
                w.parts = Parts::default();
                continue;
            }
            // Nobody said how long it is, so the end is where it ends.
            if w.parts.size() == u64::MAX && result.is_ok() && !bad && w.settled {
                w.about.size = w.parts.got();
                let size = w.about.size;
                w.parts = Parts::read(&format!("0-{size}:{size}")).unwrap_or_default();
                continue;
            }
            if fine {
                continue;
            }
            // Something is missing. Why?
            if head.status == 416 || (w.parts.size() == u64::MAX && w.parts.got() > 0) {
                // It cannot go on in the middle.
                let file = w.file.try_clone().map_err(|e| fail(&e))?;
                *w = fresh(None, String::new(), file);
                allowed = 1;
            }
            let why = if bad { says(head.status) } else { result.err().map_or_else(|| "The server hung up.".into(), |e| people(&e)) };
            if !busy.is_empty() && w.parts.got() > 0 {
                // The others still work, so there were too many for this server.
                most = busy.len().max(1);
                allowed = most;
                continue;
            }
            let got = w.parts.got();
            tries = if got > best { 1 } else { tries + 1 };
            best = best.max(got);
            let never = bad && matches!(head.status, 400..=407 | 410 | 451) && got == 0;
            if never || tries > TRIES {
                drop(w);
                note(&work.borrow(), live, 0);
                return Err(why);
            }
            put(&live.word, format!("{} Trying again.", why));
            rest = Some(Instant::now() + Duration::from_secs(head.later.max(1 << tries.min(5))));
        }
        if noted.elapsed() > Duration::from_millis(200) {
            noted = Instant::now();
            work.borrow_mut().parts.tidy();
            note(&work.borrow(), live, busy.len());
            if !busy.is_empty() && work.borrow().parts.got() > best {
                put(&live.word, "");
            }
        }
        let w = work.borrow();
        if w.settled && busy.is_empty() && w.parts.done() {
            note(&w, live, 0);
            let _ = w.file.set_len(w.about.size);
            // The disk may take its time with it. Nobody has to wait for that.
            if let Ok(file) = w.file.try_clone() {
                std::thread::spawn(move || file.sync_all());
            }
            return Ok(End::Done(w.about.clone()));
        }
        drop(w);
        if busy.is_empty() {
            std::thread::sleep(Duration::from_millis(50));
        } else {
            multi.wait(&mut [], Duration::from_millis(100)).map_err(|e| fail(&e))?;
        }
    }
}

fn note(work: &Work, live: &Live, wires: usize) {
    live.got.store(work.parts.got(), Relaxed);
    live.size.store(work.about.size, Relaxed);
    live.wires.store(wires, Relaxed);
    if work.split {
        put(&live.parts, work.parts.text());
        put(&live.fields, work.parts.fields(64));
    }
    put(&live.tag, work.tag.clone());
    if let Some(name) = &work.about.name {
        put(&live.name, name.clone());
    }
}

/// What is free where it goes.
pub fn room(file: &std::path::Path) -> Option<u64> {
    let disk = rustix::fs::statvfs(file.parent()?).ok()?;
    Some(disk.f_bavail * disk.f_frsize)
}

fn says(status: u32) -> String {
    match status {
        401 | 407 => "It wants a name and a password.".into(),
        403 => "The server does not give it to you. Perhaps you have to be signed in, or the link is too old.".into(),
        404 | 410 => "It is not there any more.".into(),
        429 => "The server wants a break.".into(),
        451 => "It may not be shown in your country.".into(),
        500..=599 => "The server has trouble of its own.".into(),
        n => format!("The server said no ({n})."),
    }
}

fn people(e: &curl::Error) -> String {
    if e.is_couldnt_resolve_host() {
        "This address does not exist, or there is no internet.".into()
    } else if e.is_couldnt_connect() || e.is_operation_timedout() {
        "The server does not answer.".into()
    } else if e.is_peer_failed_verification() || e.is_ssl_connect_error() || e.is_ssl_cacert() {
        "The connection is not safe: the server cannot prove who it is.".into()
    } else if e.is_unsupported_protocol() || e.is_url_malformed() {
        "This is no address that works here.".into()
    } else {
        format!("The connection broke ({}).", e.description())
    }
}

/// A page or a list, as text, and where it was in the end.
pub fn text(url: &str, headers: &[String], most: usize) -> Result<(String, String), String> {
    bytes(url, headers, most).map(|(b, at)| (String::from_utf8_lossy(&b).into_owned(), at))
}

/// At most that many bytes of something small.
pub fn bytes(url: &str, headers: &[String], most: usize) -> Result<(Vec<u8>, String), String> {
    struct Sheet(Vec<u8>, usize);
    impl Handler for Sheet {
        fn write(&mut self, data: &[u8]) -> Result<usize, WriteError> {
            let n = data.len().min(self.1 - self.0.len());
            self.0.extend_from_slice(&data[..n]);
            Ok(n)
        }
    }
    let fail = |e: curl::Error| people(&e);
    let mut easy = Easy2::new(Sheet(Vec::new(), most));
    easy.url(url).map_err(fail)?;
    easy.useragent(AGENT).map_err(fail)?;
    easy.follow_location(true).map_err(fail)?;
    easy.accept_encoding("").map_err(fail)?;
    easy.timeout(Duration::from_secs(40)).map_err(fail)?;
    let mut list = List::new();
    for h in headers.iter().filter(|h| !h.contains(['\r', '\n'])) {
        list.append(h).map_err(fail)?;
    }
    easy.http_headers(list).map_err(fail)?;
    match easy.perform() {
        // Longer than anybody wants to read.
        Err(e) if e.is_write_error() => {}
        other => other.map_err(fail)?,
    }
    let status = easy.response_code().unwrap_or(0);
    if status >= 400 {
        return Err(says(status));
    }
    let at = easy.effective_url().ok().flatten().unwrap_or(url).to_string();
    Ok((std::mem::take(&mut easy.get_mut().0), at))
}

/// Asks for the first byte only: whether it is a page, what it is called, and how large it is.
pub fn peek(url: &str, headers: &[String]) -> Result<(About, String), String> {
    struct Nose(Head);
    impl Handler for Nose {
        fn header(&mut self, data: &[u8]) -> bool {
            self.0.read(&String::from_utf8_lossy(data));
            true
        }
        fn write(&mut self, _: &[u8]) -> Result<usize, WriteError> {
            // That was enough.
            Ok(0)
        }
    }
    let fail = |e: curl::Error| people(&e);
    let mut easy = Easy2::new(Nose(Head::default()));
    easy.url(url).map_err(fail)?;
    easy.useragent(headers.iter().find_map(|h| h.strip_prefix("User-Agent: ")).unwrap_or(AGENT)).map_err(fail)?;
    easy.follow_location(true).map_err(fail)?;
    easy.timeout(Duration::from_secs(25)).map_err(fail)?;
    easy.range("0-0").map_err(fail)?;
    let mut list = List::new();
    for h in headers.iter().filter(|h| !h.starts_with("User-Agent: ") && !h.contains(['\r', '\n'])) {
        list.append(h).map_err(fail)?;
    }
    easy.http_headers(list).map_err(fail)?;
    match easy.perform() {
        Err(e) if e.is_write_error() => {}
        other => other.map_err(fail)?,
    }
    let at = easy.effective_url().ok().flatten().unwrap_or(url).to_string();
    let head = &easy.get_ref().0;
    if head.status >= 400 && head.status != 416 {
        return Err(says(head.status));
    }
    let size = head.whole.or(head.long.filter(|_| head.status != 206)).unwrap_or(0);
    Ok((About { size, ..head.about.clone() }, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU32;

    /// A server for the tests. How it behaves is in the address.
    fn server(body: Arc<Vec<u8>>, most: usize) -> (String, Arc<AtomicU32>) {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        let asked = Arc::new(AtomicU32::new(0));
        let (count, now) = (asked.clone(), Arc::new(AtomicUsize::new(0)));
        std::thread::spawn(move || {
            for wire in door.incoming().flatten() {
                let (body, count, now) = (body.clone(), count.clone(), now.clone());
                std::thread::spawn(move || {
                    let mut lines = BufReader::new(wire.try_clone().unwrap());
                    let mut wire = wire;
                    loop {
                        let (mut first, mut range, mut tag) = (String::new(), None, None);
                        if lines.read_line(&mut first).unwrap_or(0) == 0 {
                            return;
                        }
                        loop {
                            let mut line = String::new();
                            lines.read_line(&mut line).unwrap();
                            let line = line.trim();
                            if line.is_empty() {
                                break;
                            }
                            if let Some(r) = line.strip_prefix("Range: bytes=") {
                                let (a, b) = r.split_once('-').unwrap();
                                range =
                                    Some((a.parse::<usize>().unwrap(), b.parse::<usize>().map_or(body.len(), |b| (b + 1).min(body.len()))));
                            }
                            tag = tag.or(line.strip_prefix("If-Range: ").map(str::to_string));
                        }
                        let n = count.fetch_add(1, Relaxed);
                        let path = first.split(' ').nth(1).unwrap();
                        let inside = now.fetch_add(1, Relaxed) + 1;
                        let leave = || now.fetch_sub(1, Relaxed);
                        if inside > most || path == "/gone" || (path == "/shy" && n < 2) {
                            let status = if path == "/gone" { "404 Gone" } else { "503 Busy" };
                            let _ = write!(wire, "HTTP/1.1 {status}\r\nContent-Length: 4\r\nRetry-After: 1\r\n\r\nnope");
                            leave();
                            continue;
                        }
                        // "new" has another version by now.
                        let now_tag = if path == "/new" { "\"two\"" } else { "\"one\"" };
                        let range = range.filter(|_| path != "/plain" && path != "/endless" && tag.as_deref().is_none_or(|t| t == now_tag));
                        let (a, b) = range.unwrap_or((0, body.len()));
                        let head = match range {
                            Some(_) => format!(
                                "206 Partial Content\r\nContent-Range: bytes {a}-{}/{}\r\nContent-Length: {}",
                                b - 1,
                                body.len(),
                                b - a
                            ),
                            None if path == "/endless" => "200 OK\r\nConnection: close".into(),
                            None => format!("200 OK\r\nContent-Length: {}", b - a),
                        };
                        let _ = write!(
                            wire,
                            "HTTP/1.1 {head}\r\nETag: {now_tag}\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=\"moon.zip\"\r\n\r\n"
                        );
                        // The first one is slow, so that the others have something to take over.
                        for (i, piece) in body[a..b].chunks(64 * 1024).enumerate() {
                            if path == "/breaks" && i == 3 && n < 4 {
                                leave();
                                return;
                            }
                            if wire.write_all(piece).is_err() {
                                leave();
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(if a == 0 { 12 } else { 6 }));
                        }
                        leave();
                        if path == "/endless" {
                            return;
                        }
                    }
                });
            }
        });
        (at, asked)
    }

    fn body(n: usize) -> Arc<Vec<u8>> {
        Arc::new((0..n as u64).map(|i| ((i * 2_654_435_761) >> 13) as u8).collect())
    }

    fn want(url: String, name: &str) -> Want {
        let file = std::env::temp_dir().join(format!("lwkget-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        Want { url, file, most: 8, ..Want::default() }
    }

    fn same(want: &Want, body: &[u8]) {
        let mut got = Vec::new();
        File::open(&want.file).unwrap().read_to_end(&mut got).unwrap();
        assert!(got == body, "{} of {} bytes, or wrong ones", got.len(), body.len());
        let _ = std::fs::remove_file(&want.file);
    }

    #[test]
    fn many_connections_make_one_file() {
        let body = body(12_000_000);
        let (at, asked) = server(body.clone(), 99);
        let (want, live) = (want(format!("{at}/file"), "many"), Live::default());
        let End::Done(about) = get(&want, &live).unwrap() else { panic!() };
        assert_eq!((about.name.as_deref(), about.size), (Some("moon.zip"), 12_000_000));
        assert!(asked.load(Relaxed) > 4, "only {} times", asked.load(Relaxed));
        assert_eq!(live.got.load(Relaxed), 12_000_000);
        same(&want, &body);
    }

    #[test]
    fn a_server_that_only_takes_two() {
        let body = body(8_000_000);
        let (at, _) = server(body.clone(), 2);
        let want = want(format!("{at}/file"), "two");
        assert!(matches!(get(&want, &Live::default()), Ok(End::Done(_))));
        same(&want, &body);
    }

    #[test]
    fn servers_that_cannot_do_pieces() {
        let body = body(2_000_000);
        let (at, asked) = server(body.clone(), 99);
        for path in ["plain", "endless"] {
            let want = want(format!("{at}/{path}"), path);
            let End::Done(about) = get(&want, &Live::default()).unwrap() else { panic!() };
            assert_eq!(about.size, 2_000_000, "{path}");
            same(&want, &body);
        }
        assert_eq!(asked.load(Relaxed), 2);
    }

    #[test]
    fn broken_connections_go_on() {
        let body = body(6_000_000);
        let (at, _) = server(body.clone(), 99);
        for path in ["breaks", "shy"] {
            let want = want(format!("{at}/{path}"), path);
            assert!(matches!(get(&want, &Live::default()), Ok(End::Done(_))), "{path}");
            same(&want, &body);
        }
        let want = want(format!("{at}/gone"), "gone");
        assert_eq!(get(&want, &Live::default()), Err("It is not there any more.".into()));
    }

    #[test]
    fn stops_and_goes_on_where_it_was() {
        let body = body(10_000_000);
        let (at, _) = server(body.clone(), 99);
        for path in ["file", "new"] {
            let mut want = want(format!("{at}/file"), path);
            let live = Arc::new(Live::default());
            let other = live.clone();
            std::thread::spawn(move || {
                while other.got.load(Relaxed) < 2_000_000 {
                    std::thread::sleep(Duration::from_millis(5));
                }
                other.stop.store(true, Relaxed);
            });
            assert_eq!(get(&want, &live), Ok(End::Stopped));
            let before = live.got.load(Relaxed);
            assert!((2_000_000..10_000_000).contains(&before), "{before}");
            (want.parts, want.tag) = (look(&live.parts), look(&live.tag));
            assert_eq!(want.tag, "\"one\"");
            // The second time the server has another version, and it starts over.
            want.url = format!("{at}/{path}");
            assert!(matches!(get(&want, &Live::default()), Ok(End::Done(_))), "{path}");
            same(&want, &body);
        }
    }

    #[test]
    fn what_servers_say() {
        let mut h = Head::default();
        for line in [
            "HTTP/2 302",
            "Location: /x",
            "ETag: \"old\"",
            "HTTP/1.1 206 Partial Content",
            "content-range: bytes 5-9/10",
            "etag: W/\"weak\"",
            "Last-Modified: Fri",
        ] {
            h.read(line);
        }
        assert_eq!((h.status, h.whole, h.begins, h.tag.as_str()), (206, Some(10), Some(5), "Fri"));
    }
}

//! LwkVault: passwords in one encrypted file. The file is one of KeePass, so
//! KeePassXC and the apps for phones and Macs open it too.

mod book;
mod chest;
mod tree;

#[path = "../../monitor/src/frame.rs"]
mod frame;

use book::Typed;
use chest::Chest;
use gtk::{gdk, gio, glib};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

static PAGE: [(&str, &[u8]); 8] = [
    ("base.css", include_bytes!("../../store/ui/style.css")),
    ("host.js", include_bytes!("../../store/ui/host.js")),
    ("codes.js", include_bytes!("../ui/codes.js")),
    ("index.html", include_bytes!("../ui/index.html")),
    ("main.js", include_bytes!("../ui/main.js")),
    ("moon.js", include_bytes!("../../shell/data/moon.js")),
    ("make.js", include_bytes!("../ui/make.js")),
    ("style.css", include_bytes!("../ui/style.css")),
];

static FRAME: frame::Frame = frame::Frame {
    name: "lwkvault",
    title: "LwkVault",
    id: "io.github.lwkmoon.LwkVault",
    icon: "dialog-password",
    size: (920, 620),
    least: (560, 420),
    page: &PAGE,
    call,
    picture: |_| None,
    busy: || false,
};

struct State {
    chest: Option<Chest>,
    /// The last time somebody did something in the window.
    last: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State { chest: None, last: None });

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A copied password is gone after so many seconds.
const COPY: u32 = 30;
const SHUT: &str = "locked";

fn main() {
    // If it ever crashes, the system does not write its memory to the disk.
    let none = rustix::process::Rlimit { current: Some(0), maximum: Some(0) };
    let _ = rustix::process::setrlimit(rustix::process::Resource::Core, none);
    thread::spawn(guard);
    frame::run(&FRAME);
}

/// Locks it when nobody is there.
fn guard() {
    loop {
        thread::sleep(Duration::from_secs(3));
        let mut s = lock();
        if s.chest.is_some() && (s.last.is_none_or(|l| l.elapsed() > Duration::from_secs(kept().1 * 60)) || away()) {
            s.chest = None;
        }
    }
}

/// The screen is locked.
fn away() -> bool {
    let name = "org.freedesktop.ScreenSaver";
    let ask = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).and_then(|bus| {
        bus.call_sync(
            Some(name),
            "/ScreenSaver",
            name,
            "GetActive",
            None,
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1000,
            gio::Cancellable::NONE,
        )
    });
    ask.ok().and_then(|a| a.child_value(0).get::<bool>()).unwrap_or(false)
}

fn about() -> PathBuf {
    let dir = env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map_or_else(|| chest::home().join(".config"), PathBuf::from);
    dir.join("lwkos/vault.json")
}

/// The file that was open last, and after how many minutes it locks itself.
fn kept() -> (Option<PathBuf>, u64) {
    let v: Value = fs::read_to_string(about()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    (v["file"].as_str().map(PathBuf::from), v["minutes"].as_u64().unwrap_or(5).clamp(1, 240))
}

fn keep(file: Option<&Path>, minutes: u64) {
    let to = about();
    if let Some(dir) = to.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(to, json!({ "file": file, "minutes": minutes }).to_string());
}

fn sheets() -> Vec<PathBuf> {
    let good = |p: &PathBuf| {
        fs::metadata(p).is_ok_and(|m| m.len() < 20_000_000)
            && fs::read_to_string(p).is_ok_and(|t| book::sheet(&t).is_ok_and(|s| !s.is_empty()))
    };
    chest::files(".csv", &chest::home(), 2, true).into_iter().filter(good).collect()
}

fn named(list: Vec<PathBuf>) -> Value {
    let home = chest::home();
    let short = |p: &Path| p.strip_prefix(&home).unwrap_or(p).display().to_string();
    json!(list.iter().map(|p| json!({ "path": p, "name": short(p) })).collect::<Vec<_>>())
}

fn state(s: &State) -> Value {
    let (last, minutes) = kept();
    let mut files = if s.chest.is_some() { Vec::new() } else { chest::files(".kdbx", &chest::home(), 4, false) };
    // The last one is the first choice.
    files.sort_by_key(|f| Some(f) != last.as_ref());
    let list = s.chest.as_ref().map(|c| c.book.list());
    let file = s.chest.as_ref().map(|c| named(vec![c.file.clone()])[0].clone());
    json!({ "open": s.chest.is_some(), "files": named(files), "file": file, "list": list, "minutes": minutes, "copy": COPY })
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let text = |key: &str| args[key].as_str().unwrap_or("");
    let mut s = lock();
    // The page asks for this by itself. Everything else was somebody.
    if name != "still" || args["here"] == true {
        s.last = Some(Instant::now());
    }
    let started = |chest: Chest, s: &mut State| {
        keep(Some(&chest.file), kept().1);
        s.chest = Some(chest);
        Ok(state(s))
    };
    match name {
        "state" => return Ok(state(&s)),
        "still" => return Ok(json!(s.chest.is_some())),
        "make" => {
            let file = chest::home().join("Documents/Passwords.kdbx");
            return started(Chest::make(&file, text("word"))?, &mut s);
        }
        "open" => return started(Chest::open(Path::new(text("file")), text("word"))?, &mut s),
        "lock" => {
            s.chest = None;
            return Ok(state(&s));
        }
        "minutes" => {
            keep(kept().0.as_deref(), args["to"].as_u64().unwrap_or(5));
            return Ok(state(&s));
        }
        _ => {}
    }
    let chest = s.chest.as_mut().ok_or(SHUT)?;
    let id = text("id").to_string();
    match name {
        "secret" => return chest.book.secret(&id, text("which")).map(|t| json!(t)).ok_or_else(|| "There is nothing.".into()),
        "copy" => {
            let what = match args["text"].as_str() {
                Some(t) => t.to_string(),
                None => chest.book.secret(&id, text("which")).ok_or("There is nothing.")?,
            };
            copy(what, text("which") != "user");
            return Ok(json!(COPY));
        }
        "sheets" => return Ok(named(sheets())),
        "keep" => {
            let get = |key: &str| args[key].as_str().map(String::from);
            let (title, user, password) = (get("title"), get("user"), get("password"));
            let typed = Typed { title, user, password, url: get("url"), notes: get("notes"), code: get("code") };
            let id = chest.change(|b| b.keep(Some(id.as_str()).filter(|i| !i.is_empty()), typed))?;
            let mut all = state(&s);
            all["id"] = json!(id);
            return Ok(all);
        }
        "remove" => chest.change(|b| b.remove(&id))?,
        "back" => chest.change(|b| b.back(&id))?,
        "bring" => {
            let file = sheets().into_iter().find(|p| p.to_str() == Some(text("path"))).ok_or("That file is not there any more.")?;
            let all = book::sheet(&fs::read_to_string(file).map_err(|e| e.to_string())?)?;
            let many = chest.change(|b| {
                let had = b.all_of(&["Title", "UserName", "Password"]);
                let mut many = 0;
                for one in all {
                    let same = [&one.title, &one.user, &one.password].map(|f| f.clone().unwrap_or_default());
                    // Brought twice, they are still there once.
                    if !had.iter().any(|h| h[..] == same[..]) {
                        b.keep(None, one)?;
                        many += 1;
                    }
                }
                Ok(many)
            })?;
            let mut all = state(&s);
            all["many"] = json!(many);
            return Ok(all);
        }
        "burn" => {
            let file = sheets().into_iter().find(|p| p.to_str() == Some(text("path"))).ok_or("That file is not there any more.")?;
            fs::remove_file(file).map_err(|e| e.to_string())?;
        }
        "word" => chest.change_word(text("old"), text("new"))?,
        _ => return Err("no such thing".into()),
    }
    Ok(state(&s))
}

/// Into the clipboard, with a sign that tells the notch and others not to keep it.
fn copy(text: String, secret: bool) {
    glib::MainContext::default().invoke(move || {
        let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        if !secret {
            return board.set_text(&text);
        }
        const HINT: &str = "x-kde-passwordManagerHint";
        let kinds: Vec<gtk::TargetEntry> = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", HINT]
            .iter()
            .zip(0..)
            .map(|(k, n)| gtk::TargetEntry::new(k, gtk::TargetFlags::empty(), n))
            .collect();
        let mine = text.clone();
        board.set_with_data(&kinds, move |_, into, which| {
            if which == 3 {
                into.set(&gdk::Atom::intern(HINT), 8, b"secret");
            } else {
                into.set_text(&mine);
            }
        });
        glib::timeout_add_seconds_local_once(COPY, move || {
            board.request_text(move |board, now| {
                if now == Some(text.as_str()) {
                    board.clear();
                }
            });
        });
    });
}

//! LwkPaper reads, marks, fills and edits PDFs. The window is a page, and the work on the
//! file is done by a helper that it talks to line by line.

#[path = "../../monitor/src/frame.rs"]
mod frame;
mod home;

use frame::{Frame, Picture};
use gtk::prelude::*;
use gtk::{gdk, glib};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

const HELPER: &str = "/usr/libexec/lwk-paper";

struct Desk {
    child: Child,
    say: ChildStdin,
    hear: BufReader<ChildStdout>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static DESK: Mutex<Option<Desk>> = Mutex::new(None);
/// How far something long is: done, and of how many.
static HOW: Mutex<(u64, u64)> = Mutex::new((0, 0));

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

static FRAME: Frame = Frame {
    name: "lwkpaper",
    title: "LwkPaper",
    id: "io.github.lwkmoon.LwkPaper",
    icon: "lwkpaper",
    size: (1120, 760),
    least: (680, 480),
    page: &[
        ("index.html", include_bytes!("../ui/index.html")),
        ("style.css", include_bytes!("../ui/style.css")),
        ("host.js", include_bytes!("../ui/host.js")),
        ("say.js", include_bytes!("../ui/say.js")),
        ("signs.js", include_bytes!("../ui/signs.js")),
        ("main.js", include_bytes!("../ui/main.js")),
        ("tools.js", include_bytes!("../ui/tools.js")),
        ("cards.js", include_bytes!("../ui/cards.js")),
    ],
    call,
    picture: |_: &str| -> Option<Picture> { None },
    busy: || false,
};

fn main() {
    frame::run(&FRAME);
    *lock(&DESK) = None;
}

fn start() -> Result<Desk, String> {
    let helper = std::env::var_os("LWK_PAPER").unwrap_or_else(|| HELPER.into());
    let mut child = Command::new(helper)
        .arg("serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("The helper for papers does not start: {e}"))?;
    let (Some(say), Some(hear)) = (child.stdin.take(), child.stdout.take()) else { return Err("The helper does not listen.".into()) };
    Ok(Desk { child, say, hear: BufReader::new(hear) })
}

/// Asks the helper, and waits for what it says.
fn desk(ask: &Value) -> Result<Value, String> {
    let mut held = lock(&DESK);
    if held.is_none() {
        *held = Some(start()?);
    }
    let Some(d) = held.as_mut() else { return Err("The helper is not there.".into()) };
    let said = talk(d, ask);
    *lock(&HOW) = (0, 0);
    said.unwrap_or_else(|| {
        // Papers that are open go with it, so the page has to open them again.
        *held = None;
        Err("The helper fell over.".into())
    })
}

/// None if it is gone.
fn talk(d: &mut Desk, ask: &Value) -> Option<Result<Value, String>> {
    writeln!(d.say, "{ask}").and_then(|()| d.say.flush()).ok()?;
    let mut line = String::new();
    loop {
        line.clear();
        if d.hear.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let Ok(mut v) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(good) = v.get_mut("ok") {
            return Some(Ok(good.take()));
        }
        if let Some(no) = v["no"].as_str() {
            return Some(Err(no.into()));
        }
        if let (Some(done), Some(of)) = (v["done"].as_u64(), v["of"].as_u64()) {
            *lock(&HOW) = (done, of);
        }
    }
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let text = |k: &str| args[k].as_str().unwrap_or("").to_string();
    let file = |k: &str| Some(PathBuf::from(text(k))).filter(|p| p.is_absolute()).ok_or("There is no such file.".to_string());
    match name {
        "desk" => {
            let said = desk(args)?;
            if args["do"] == "open" || args["do"] == "save" {
                if let Some(f) = said["file"].as_str().filter(|f| !f.is_empty()) {
                    home::remember(f);
                }
            }
            Ok(said)
        }
        "how" => {
            let (done, of) = *lock(&HOW);
            Ok(json!({ "done": done, "of": of }))
        }
        "opened" => Ok(json!(frame::files().into_iter().filter(|f| f.is_file()).collect::<Vec<_>>())),
        "dropped" => Ok(json!(frame::dropped().into_iter().filter(|f| f.is_file()).collect::<Vec<_>>())),
        "recent" => Ok(json!(home::recent())),
        "forget" => {
            home::forget();
            Ok(json!([]))
        }
        "pick" => Ok(json!(pick(Ask::Open(args["pictures"] == true)))),
        "where" => Ok(pick(Ask::Save(text("name"), PathBuf::from(text("folder")))).first().map_or(Value::Null, |p| json!(p))),
        "signs" => Ok(json!(home::signs())),
        "sign" => home::sign(&text("data")).map(|()| json!(home::signs())),
        "unsign" => {
            home::unsign(&text("name"));
            Ok(json!(home::signs()))
        }
        "copy" => {
            let words = text("text");
            glib::MainContext::default().invoke(move || {
                let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
                board.set_text(&words);
                board.store();
            });
            Ok(json!(true))
        }
        "link" => {
            let to = text("to");
            // A paper may not start programs or open files.
            if !["http://", "https://", "mailto:"].iter().any(|s| to.starts_with(s)) {
                return Err("This link goes somewhere strange, so it stays closed.".into());
            }
            spawn(Command::new("xdg-open").arg(to));
            Ok(json!(true))
        }
        "folder" => {
            let f = file("file")?;
            spawn(Command::new("xdg-open").arg(f.parent().unwrap_or(Path::new("/"))));
            Ok(json!(true))
        }
        // Everything else a paper can become is made there.
        "become" => {
            spawn(Command::new("lwkturn").arg(file("file")?));
            Ok(json!(true))
        }
        "lwk" => {
            let file = file("file")?;
            let went = Command::new("lwkbuddy").arg(format!("take {}", file.display())).stdin(Stdio::null()).status();
            if went.is_ok_and(|s| s.success()) { Ok(json!(true)) } else { Err("Lwk is not here. Turn him on in LwkSettings first.".into()) }
        }
        "printers" => Ok(json!(printers())),
        "print" => print(args),
        "asks" => {
            frame::asks(args["on"] == true);
            Ok(json!(true))
        }
        "leave" => {
            frame::leave();
            Ok(json!(true))
        }
        _ => Err(format!("nobody knows {name}")),
    }
}

fn spawn(c: &mut Command) {
    match c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut c) => drop(thread::spawn(move || c.wait())),
        Err(e) => eprintln!("lwkpaper: {e}"),
    }
}

/// The first one is the one that is used when nobody says anything.
fn printers() -> Vec<String> {
    let said = |args: &[&str]| {
        let out = Command::new("lpstat").args(args).env("LC_ALL", "C").stdin(Stdio::null()).output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
    };
    let mut all: Vec<String> = said(&["-e"]).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    if let Some(at) = said(&["-d"]).rsplit_once(": ").and_then(|(_, d)| all.iter().position(|p| p == d.trim())) {
        all.swap(0, at);
    }
    all
}

fn print(args: &Value) -> Result<Value, String> {
    let to = args["printer"].as_str().filter(|p| printers().iter().any(|q| q == p)).ok_or("This printer is not there any more.")?;
    let copies = args["copies"].as_u64().unwrap_or(1).clamp(1, 99);
    let pages: String = args["pages"].as_str().unwrap_or("").chars().filter(|c| c.is_ascii_digit() || ",-".contains(*c)).collect();
    let temp = std::env::temp_dir().join(format!("lwkpaper-{}.pdf", std::process::id()));
    desk(&json!({ "do": "copy", "id": args["id"], "to": temp }))?;
    let mut c = Command::new("lp");
    c.args(["-d", to, "-n", &copies.to_string(), "-o", "fit-to-page"]);
    if !pages.is_empty() {
        c.args(["-P", &pages]);
    }
    if args["both"] == true {
        c.args(["-o", "sides=two-sided-long-edge"]);
    }
    let out = c.arg("--").arg(&temp).stdin(Stdio::null()).output();
    // It has its own copy by now.
    let _ = std::fs::remove_file(&temp);
    match out {
        Ok(o) if o.status.success() => Ok(json!(true)),
        Ok(o) => Err(format!("The printer did not take it. {}", String::from_utf8_lossy(&o.stderr).trim())),
        Err(e) => Err(format!("There is nothing here that prints: {e}")),
    }
}

enum Ask {
    /// Pictures, or anything that can be a paper.
    Open(bool),
    Save(String, PathBuf),
}

/// Asks for files. Windows only live on the first thread.
fn pick(what: Ask) -> Vec<PathBuf> {
    let (send, back) = std::sync::mpsc::channel();
    glib::MainContext::default().invoke(move || {
        let (title, way, yes) = match what {
            Ask::Open(_) => ("Which file?", gtk::FileChooserAction::Open, "Open"),
            Ask::Save(..) => ("Where should it go?", gtk::FileChooserAction::Save, "Save"),
        };
        let parent = gtk::gio::Application::default().and_then(|a| a.downcast::<gtk::Application>().ok()).and_then(|a| a.active_window());
        let ask = gtk::FileChooserNative::new(Some(title), parent.as_ref(), way, Some(yes), None);
        match &what {
            Ask::Open(pictures) => {
                let kinds = gtk::FileFilter::new();
                kinds.add_mime_type("image/*");
                if *pictures {
                    kinds.set_name(Some("Pictures"));
                } else {
                    kinds.set_name(Some("Papers and pictures"));
                    kinds.add_mime_type("application/pdf");
                    kinds.add_mime_type("application/epub+zip");
                    kinds.add_pattern("*.pdf");
                }
                ask.add_filter(kinds);
                ask.set_select_multiple(!pictures);
            }
            Ask::Save(name, folder) => {
                ask.set_do_overwrite_confirmation(true);
                ask.set_current_name(name);
                if folder.is_dir() {
                    ask.set_current_folder(folder);
                }
            }
        }
        let yes = ask.run() == gtk::ResponseType::Accept;
        let _ = send.send(if yes { ask.filenames() } else { Vec::new() });
    });
    back.recv_timeout(Duration::from_secs(600)).unwrap_or_default()
}

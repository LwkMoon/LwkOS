//! LwkTurn turns files into other files: pictures, videos, songs, papers, archives. The ring
//! at the cursor belongs to the desktop, which hands the files over. Without a word it opens its window.

#[path = "../../monitor/src/frame.rs"]
mod frame;
mod kinds;
mod plan;
mod run;
mod talk;
mod watch;

use frame::{Frame, Picture};
use gtk::glib;
use gtk::prelude::*;
use run::{Shop, lock};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::Duration;

static SHOP: LazyLock<Arc<Shop>> = LazyLock::new(Arc::default);
/// How fetching LibreOffice goes. Empty is not at all.
static FETCH: Mutex<String> = Mutex::new(String::new());

static FRAME: Frame = Frame {
    name: "lwkturn",
    title: "LwkTurn",
    id: "io.github.lwkmoon.LwkTurn",
    icon: "lwkturn",
    size: (1060, 690),
    least: (600, 460),
    page: &[
        ("index.html", include_bytes!("../ui/index.html")),
        ("style.css", include_bytes!("../ui/style.css")),
        ("host.js", include_bytes!("../ui/host.js")),
        ("say.js", include_bytes!("../ui/say.js")),
        ("main.js", include_bytes!("../ui/main.js")),
    ],
    call,
    picture: |_: &str| -> Option<Picture> { None },
    busy: || SHOP.busy(),
};

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = talk::line(&words, &SHOP) {
        return code;
    }
    frame::run(&FRAME);
    SHOP.stop(None);
    ExitCode::SUCCESS
}

fn paths(v: &Value) -> Vec<PathBuf> {
    v.as_array().into_iter().flatten().filter_map(|f| f.as_str().map(PathBuf::from)).filter(|p| p.is_absolute()).collect()
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let text = |k: &str| args[k].as_str().unwrap_or("").trim().to_string();
    match name {
        // What it was opened with, or what was dropped on it.
        "opened" => Ok(json!(frame::files().into_iter().filter(|f| f.exists()).collect::<Vec<_>>())),
        "dropped" => Ok(json!(frame::dropped())),
        "about" => Ok(run::about(&paths(&args["files"]))),
        "pick" => Ok(json!(pick(false))),
        "pickfolder" => Ok(pick(true).first().map_or(Value::Null, |p| json!(p))),
        "start" => {
            let wish = serde_json::from_value(args["wish"].clone()).map_err(|e| e.to_string())?;
            let new = SHOP.add(paths(&args["files"]), &text("goal"), &wish);
            Ok(json!(new.iter().map(|j| j.id).collect::<Vec<_>>()))
        }
        "jobs" => Ok(
            json!({ "jobs": SHOP.all().iter().map(|j| j.told()).collect::<Vec<_>>(), "fetch": lock(&FETCH).clone(), "office": run::office() }),
        ),
        "stop" => {
            SHOP.stop(args["id"].as_u64());
            Ok(json!(true))
        }
        "clear" => {
            SHOP.clear();
            Ok(json!(true))
        }
        "open" | "folder" => {
            let file = PathBuf::from(text("file"));
            if !file.is_absolute() || !file.exists() {
                return Err("It is not there any more.".into());
            }
            show(&file, name == "folder");
            Ok(json!(true))
        }
        "presets" => Ok(json!(run::presets())),
        "keep" => run::keep(&text("name"), args["preset"].clone()).map(|()| json!(run::presets())),
        "watches" => Ok(json!(watch::all())),
        "watch" => watch::set(&args["watches"]).map(|()| json!(watch::all())),
        "office" => fetch(),
        _ => Err(format!("nobody knows {name}")),
    }
}

pub fn show(file: &Path, folder: bool) {
    let at = if folder { file.parent().unwrap_or(file) } else { file };
    if let Ok(mut c) = Command::new("xdg-open").arg(at).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        thread::spawn(move || c.wait());
    }
}

/// Asks for files or a folder. Windows only live on the first thread.
fn pick(folder: bool) -> Vec<PathBuf> {
    let (send, back) = std::sync::mpsc::channel();
    glib::MainContext::default().invoke(move || {
        let (title, way) = if folder {
            ("Where should it go?", gtk::FileChooserAction::SelectFolder)
        } else {
            ("What should become something else?", gtk::FileChooserAction::Open)
        };
        let ask = gtk::FileChooserNative::new(Some(title), gtk::Window::NONE, way, Some("Take"), None);
        ask.set_select_multiple(!folder);
        let yes = ask.run() == gtk::ResponseType::Accept;
        let _ = send.send(if yes { ask.filenames() } else { Vec::new() });
    });
    back.recv_timeout(Duration::from_secs(600)).unwrap_or_default()
}

/// LibreOffice is only fetched when a paper needs it. The password is asked for by the system.
fn fetch() -> Result<Value, String> {
    let mut now = lock(&FETCH);
    if *now != "runs" && !run::office() {
        *now = "runs".into();
        thread::spawn(|| {
            let out = Command::new("pkexec").arg("/usr/libexec/lwk-office").stdin(Stdio::null()).output();
            let word = match out {
                Ok(o) if o.status.success() => String::new(),
                // You closed the card that asks for the password.
                Ok(o) if matches!(o.status.code(), Some(126 | 127)) => "It was not fetched, because nobody said yes.".into(),
                Ok(o) => {
                    eprintln!("lwkturn: {}", String::from_utf8_lossy(&o.stderr));
                    "It could not be fetched. Is there internet, and room on the disk?".into()
                }
                Err(e) => e.to_string(),
            };
            *lock(&FETCH) = word;
        });
    }
    Ok(json!(true))
}

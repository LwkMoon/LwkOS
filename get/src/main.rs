//! LwkGet gets things from the internet: files over many connections at once, videos and
//! songs from pages, torrents, and everything a page has. Without a word it opens its window.

mod browser;
mod fetch;
#[path = "../../monitor/src/frame.rs"]
mod frame;
mod grab;
mod jobs;
mod media;
mod names;
mod near;
mod parts;
mod talk;
mod torrent;
mod work;

use frame::{Frame, Picture};
use gtk::glib;
use gtk::prelude::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

static FRAME: Frame = Frame {
    name: "lwkget",
    title: "LwkGet",
    id: "io.github.lwkmoon.LwkGet",
    icon: "folder-download",
    size: (980, 640),
    least: (620, 440),
    page: &[
        ("index.html", include_bytes!("../ui/index.html")),
        ("style.css", include_bytes!("../ui/style.css")),
        ("host.js", include_bytes!("../ui/host.js")),
        ("say.js", include_bytes!("../ui/say.js")),
        ("main.js", include_bytes!("../ui/main.js")),
    ],
    call,
    picture,
    // The worker goes on alone. What is sent in the Wi-Fi is not done by it.
    busy: near::busy,
};

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = talk::line(&words) {
        return code;
    }
    frame::run(&FRAME);
    ExitCode::SUCCESS
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let path = || args["file"].as_str().map(PathBuf::from).filter(|p| p.is_absolute()).ok_or("There is no file.");
    match name {
        // What it was opened for, if that is an address.
        "word" => Ok(json!(jobs::links(&frame::word()).join("\n"))),
        "open" | "folder" => {
            let file = path()?;
            if name == "open" && !file.exists() {
                return Err("It is not there any more.".into());
            }
            work::show(&file, name == "folder");
            Ok(json!(true))
        }
        "pick" => Ok(pick().map_or(Value::Null, |p| json!(p))),
        "room" => Ok(json!(fetch::room(&path()?.join("x")))),
        // The browser opens its page for adding it, and it has to find it.
        "button" => button().map(|p| json!(p)),
        _ => near::call(name, args).unwrap_or_else(|| talk::ask(name, args)),
    }
}

/// Asks for a folder. Windows only live on the first thread.
fn pick() -> Option<PathBuf> {
    let (send, back) = std::sync::mpsc::channel();
    glib::MainContext::default().invoke(move || {
        let ask = gtk::FileChooserNative::new(
            Some("Where should downloads go?"),
            gtk::Window::NONE,
            gtk::FileChooserAction::SelectFolder,
            Some("Take this one"),
            None,
        );
        let yes = ask.run() == gtk::ResponseType::Accept;
        let _ = send.send(ask.filename().filter(|_| yes));
    });
    back.recv_timeout(Duration::from_secs(600)).ok().flatten()
}

/// Asks for files to send.
fn pick_files() -> Vec<PathBuf> {
    let (send, back) = std::sync::mpsc::channel();
    glib::MainContext::default().invoke(move || {
        let ask = gtk::FileChooserNative::new(
            Some("What do you want to send?"),
            gtk::Window::NONE,
            gtk::FileChooserAction::Open,
            Some("Take these"),
            None,
        );
        ask.set_select_multiple(true);
        let yes = ask.run() == gtk::ResponseType::Accept;
        let _ = send.send(if yes { ask.filenames() } else { Vec::new() });
    });
    back.recv_timeout(Duration::from_secs(600)).unwrap_or_default()
}

/// Puts the button for the browser where every browser can see it.
fn button() -> Result<PathBuf, String> {
    let rules = talk::ask("rules", &Value::Null)?;
    let to = Path::new(rules["rules"]["folder"].as_str().unwrap_or("/")).join("LwkGet button");
    std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    for file in std::fs::read_dir("/usr/share/lwkget/button").map_err(|e| e.to_string())?.flatten() {
        std::fs::copy(file.path(), to.join(file.file_name())).map_err(|e| e.to_string())?;
    }
    work::show(&to, false);
    Ok(to)
}

fn picture(name: &str) -> Option<Picture> {
    let name: String = name.chars().filter(char::is_ascii_hexdigit).collect();
    let bytes = std::fs::read(work::pictures().join(name)).ok()?;
    let kind = match bytes.get(..4)? {
        [0xff, 0xd8, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G'] => "image/png",
        b"RIFF" => "image/webp",
        _ => "image/avif",
    };
    Some((bytes, kind))
}

//! LwkPlay: all games on one shelf, wherever they are from.

mod find;
mod shelf;

#[path = "../../monitor/src/frame.rs"]
mod frame;

use find::Game;
use gtk::glib;
use gtk::prelude::*;
use serde_json::{Value, json};
use shelf::Shelf;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio, exit};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

static PAGE: [(&str, &[u8]); 6] = [
    ("host.js", include_bytes!("../../store/ui/host.js")),
    ("index.html", include_bytes!("../ui/index.html")),
    ("main.js", include_bytes!("../ui/main.js")),
    ("moon.js", include_bytes!("../../shell/data/moon.js")),
    ("say.js", include_bytes!("../ui/say.js")),
    ("style.css", include_bytes!("../ui/style.css")),
];

static FRAME: frame::Frame = frame::Frame {
    name: "lwkplay",
    title: "LwkPlay",
    id: "io.github.lwkmoon.LwkPlay",
    icon: "applications-games",
    size: (1060, 720),
    least: (620, 460),
    page: &PAGE,
    call,
    picture,
    busy: || false,
};

/// What was found last, so that pictures and starts need no second look at the disk.
static FOUND: Mutex<Vec<Game>> = Mutex::new(Vec::new());

fn main() {
    let words: Vec<String> = env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["run", id] => exit(run(id)),
        ["list"] => look().iter().for_each(|g| println!("{}\t{}\t{}", g.id, g.from, g.name)),
        ["help" | "--help" | "-h"] => println!("lwkplay           the window\nlwkplay list      all games\nlwkplay run ID    starts one"),
        _ => frame::run(&FRAME),
    }
}

fn home() -> PathBuf {
    env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from)
}

fn config() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(".config"))
}

/// Where entries of the launcher and their icons are. Yours come first.
fn data() -> Vec<PathBuf> {
    let own = env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from);
    let boxes =
        [own.join("flatpak/exports/share"), "/var/lib/flatpak/exports/share".into(), "/usr/local/share".into(), "/usr/share".into()];
    [own].into_iter().chain(boxes).collect()
}

/// Every game there is, with what you said about them.
fn look() -> Vec<Game> {
    let (shelf, data) = (Shelf::read(&config()), data());
    let mut all = find::all(&home(), &data);
    if !shelf.added.is_empty() {
        all.extend(find::apps(&data).into_iter().filter(|(g, game)| !game && shelf.added.contains(&g.id)).map(|a| a.0));
    }
    all.extend(shelf.own.iter().map(|o| find::own(&o.id, &o.name, &o.file)));
    for g in &mut all {
        if let Some((last, seconds)) = shelf.times.get(&g.id) {
            (g.last, g.played) = (g.last.max(*last), g.played.max(*seconds));
        }
        if let Some(own) = shelf.covers.get(&g.id).filter(|p| p.is_file()) {
            g.cover = Some(own.clone());
        }
    }
    *FOUND.lock().unwrap_or_else(PoisonError::into_inner) = all.clone();
    all
}

fn told() -> Value {
    let shelf = Shelf::read(&config());
    let games: Vec<Value> = look()
        .iter()
        .map(|g| {
            json!({
                "id": g.id, "name": g.name, "from": g.from, "last": g.last, "played": g.played, "size": g.size,
                "cover": g.cover.is_some(), "icon": g.icon.is_some(),
                "star": shelf.stars.contains(&g.id), "hidden": shelf.hidden.contains(&g.id),
                "own": g.id.starts_with("own:") || shelf.added.contains(&g.id), "yours": shelf.covers.contains_key(&g.id),
            })
        })
        .collect();
    let all = find::apps(&data());
    let here = |id: &str| {
        all.iter().any(|a| a.0.id == format!("app:{id}.desktop"))
            || data().iter().any(|d| d.join(format!("applications/{id}.desktop")).is_file())
    };
    let shops: Vec<Value> = find::SHOPS.iter().map(|(id, name)| json!({ "id": id, "name": name, "here": here(id) })).collect();
    json!({ "games": games, "shops": shops, "now": shelf::now() })
}

/// Starts it and waits, to count how long it was played. Runs on when the window is closed.
fn run(id: &str) -> i32 {
    let Some(g) = look().into_iter().find(|g| g.id == id) else {
        eprintln!("There is no such game. `lwkplay list` shows them all.");
        return 2;
    };
    let (began, clock) = (shelf::now(), Instant::now());
    let mut c = Command::new(&g.run[0]);
    c.args(&g.run[1..]).env("WINEDEBUG", "-all").stdin(Stdio::null());
    if let Some(folder) = Path::new(&g.run[0]).parent().filter(|p| p.is_absolute() && g.id.starts_with("own:")) {
        // Many look for their files next to them.
        c.current_dir(folder);
    }
    let end = c.status();
    // Steam and Heroic only take the order, and count for themselves.
    let seconds = if g.run[0] == "xdg-open" { 0 } else { clock.elapsed().as_secs() };
    let mut shelf = Shelf::read(&config());
    shelf.played(id, began, seconds);
    let _ = shelf.write(&config());
    match end {
        Ok(e) if e.success() || seconds > 20 => 0,
        Ok(_) | Err(_) => {
            let _ = Command::new("notify-send")
                .args([
                    "-a",
                    "LwkPlay",
                    "-i",
                    "applications-games",
                    &format!("{} did not start", g.name),
                    "Start it once from where it is from, to see why.",
                ])
                .status();
            1
        }
    }
}

fn start(c: &mut Command) -> Result<Value, String> {
    use std::os::unix::process::CommandExt;
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).process_group(0).spawn().map_err(|e| e.to_string())?;
    thread::spawn(move || child.wait());
    Ok(Value::Bool(true))
}

fn change(way: impl FnOnce(&mut Shelf)) -> Result<Value, String> {
    let mut shelf = Shelf::read(&config());
    way(&mut shelf);
    shelf.write(&config())?;
    Ok(told())
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let id = args["id"].as_str().unwrap_or("");
    match name {
        "games" => Ok(told()),
        "play" => start(Command::new(env::current_exe().map_err(|e| e.to_string())?).args(["run", id])),
        "star" => change(|s| Shelf::flip(&mut s.stars, id)),
        "hide" => change(|s| Shelf::flip(&mut s.hidden, id)),
        "drop" => change(|s| s.drop(id)),
        "apps" => {
            let shelf = Shelf::read(&config());
            let all =
                find::apps(&data()).into_iter().filter(|(g, game)| !game && !shelf.added.contains(&g.id) && !g.id.starts_with("app:lwk"));
            Ok(all.map(|(g, _)| json!({ "id": g.id, "name": g.name, "from": g.from })).collect())
        }
        "add" => change(|s| Shelf::flip(&mut s.added, id)),
        "file" => {
            let Some(file) = pick("Which game?", &[]) else { return Ok(Value::Null) };
            if fs::metadata(&file).is_ok_and(|m| !may_run(&m)) && !find::own("", "", &file.to_string_lossy()).from.eq("Windows") {
                return Err("This file is no program. Pick an .exe, an AppImage or something that may run.".into());
            }
            let name = file.file_stem().unwrap_or_default().to_string_lossy().replace(['_', '-'], " ");
            change(|s| drop(s.add(&name, &file.to_string_lossy())))
        }
        "cover" => {
            let Some(file) = pick("A picture for it", &["image/jpeg", "image/png", "image/webp"]) else { return Ok(Value::Null) };
            change(|s| drop(s.covers.insert(id.into(), file)))
        }
        "plain" => change(|s| drop(s.covers.remove(id))),
        "shop" => match find::SHOPS.iter().find(|s| s.0 == id) {
            Some((id, name)) if args["here"] == true => start(Command::new("gtk-launch").arg(id)).map_err(|e| format!("{name}: {e}")),
            Some((_, name)) => start(Command::new("lwkstore").arg(name)),
            None => Err("no such shop".into()),
        },
        _ => Err("unknown".into()),
    }
}

fn may_run(m: &fs::Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0
}

fn pick(title: &'static str, kinds: &'static [&'static str]) -> Option<PathBuf> {
    let (send, back) = std::sync::mpsc::channel();
    glib::MainContext::default().invoke(move || {
        let ask = gtk::FileChooserNative::new(Some(title), gtk::Window::NONE, gtk::FileChooserAction::Open, Some("Take"), None);
        if !kinds.is_empty() {
            let only = gtk::FileFilter::new();
            kinds.iter().for_each(|k| only.add_mime_type(k));
            ask.set_filter(&only);
        }
        let yes = ask.run() == gtk::ResponseType::Accept;
        let _ = send.send(ask.filename().filter(|_| yes));
    });
    back.recv_timeout(Duration::from_secs(600)).ok().flatten()
}

/// "cover/3/1" and "icon/3/1": of the game with that number in the list. The last part only makes it a new one.
fn picture(name: &str) -> Option<frame::Picture> {
    let mut parts = name.split('/');
    let (kind, number) = (parts.next()?, parts.next()?);
    let found = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    let g = found.get(number.parse::<usize>().ok()?)?;
    let file = if kind == "cover" { g.cover.clone() } else { g.icon.clone() }?;
    drop(found);
    if fs::metadata(&file).ok()?.len() > 20 << 20 {
        return None;
    }
    let bytes = fs::read(file).ok()?;
    let is = match bytes.as_slice() {
        [0xFF, 0xD8, ..] => "image/jpeg",
        [0x89, b'P', ..] => "image/png",
        [b'R', b'I', b'F', b'F', ..] => "image/webp",
        b if b.iter().take(600).collect::<Vec<_>>().windows(4).any(|w| w == [&b'<', &b's', &b'v', &b'g']) => "image/svg+xml",
        _ => return None,
    };
    Some((bytes, is))
}

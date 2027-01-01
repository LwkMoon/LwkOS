//! LwkSettings: everything that can be changed, in one window. How it looks is
//! a web page. The desktop's own things go through `lwk`, the same command
//! that works in a terminal, so there is only one place that knows the rules.

mod allow;
mod drive;
mod fresh;
mod pc;
mod power;
mod save;
mod space;

#[path = "../../monitor/src/frame.rs"]
mod frame;

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

static PAGE: [(&str, &[u8]); 9] = [
    ("base.css", include_bytes!("../../store/ui/style.css")),
    ("host.js", include_bytes!("../../store/ui/host.js")),
    ("index.html", include_bytes!("../ui/index.html")),
    ("main.js", include_bytes!("../ui/main.js")),
    ("moon.js", include_bytes!("../../shell/data/moon.js")),
    ("places.js", include_bytes!("../ui/places.js")),
    ("studio.js", include_bytes!("../ui/studio.js")),
    ("licenses.js", include_bytes!("../ui/licenses.js")),
    ("style.css", include_bytes!("../ui/style.css")),
];

static FRAME: frame::Frame = frame::Frame {
    name: "lwksettings",
    title: "LwkSettings",
    id: "io.github.lwkmoon.LwkSettings",
    icon: "preferences-system",
    size: (1000, 680),
    least: (600, 440),
    page: &PAGE,
    call,
    picture,
    busy: || false,
};

/// The wallpapers, in the order the page has them.
static WALLS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    // From the terminal: what the apps may do, and `lwksettings allow <app> internet|sound|devices|files on|off`.
    if words.first().is_some_and(|w| w == "allow") {
        match words[1..].iter().map(String::as_str).collect::<Vec<_>>()[..] {
            [] => println!("{:#}", allow::state()),
            [id, what, on @ ("on" | "off")] => {
                if let Err(e) = allow::set(id, what, on == "on") {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
            _ => {
                eprintln!("lwksettings allow <app> internet|sound|devices|files on|off");
                std::process::exit(2);
            }
        }
        return;
    }
    frame::run(&FRAME);
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let text = |key: &str| args[key].as_str().unwrap_or("");
    let words = |key: &str| args[key].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
    match name {
        "word" => Ok(json!(frame::word())),
        "desk" => desk(),
        "lwk" if fitting(&words("words")) => {
            run(Command::new("lwk").args(words("words")))?;
            desk()
        }
        "open" => open(text("what")),
        "wall" => add_wall(text("name"), text("data")),
        "pads" => Ok(pc::pads()),
        "pad" => pc::set_pad(text("kind"), text("what"), &args["value"]).map(|()| pc::pads()),
        "keys" => Ok(pc::keys()),
        "set_keys" => pc::set_keys(&words("list")).map(|()| pc::keys()),
        "layouts" => Ok(pc::layouts()),
        "size" => Ok(json!(run(Command::new("lwk").arg("size"))?.parse::<u32>().unwrap_or(100))),
        "set_size" => run(Command::new("lwk").args(["size", text("to")])).map(|now| json!(now.parse::<u32>().unwrap_or(100))),
        "zone" => Ok(json!(pc::zone())),
        "zones" => Ok(json!(run(Command::new("timedatectl").arg("list-timezones"))?.lines().collect::<Vec<_>>())),
        "set_zone" => pc::set_zone(text("name")).map(|()| json!(pc::zone())),
        "printers" => Ok(pc::printers()),
        "print" => pc::print(text("what"), text("name")).map(|()| pc::printers()),
        "about" => Ok(pc::about()),
        "license" => license(text("text"), text("home")),
        "updates" => Ok(fresh::state()),
        "update" => fresh::start(text("what")).map(|()| fresh::state()),
        "power" => Ok(power::state()),
        "charge" => fresh::start(&format!("charge:{}", args["to"])).map(|()| power::state()),
        "backups" => Ok(save::state()),
        "backup" => save::act(text("what"), text("id")).map(|()| save::state()),
        "drive" => Ok(drive::state()),
        "phone" => phone(&["state"]),
        "use_phone" => {
            let (what, id) = (text("what"), text("id"));
            if !["ring", "screen", "link", "unlink", "pair", "free"].contains(&what) {
                return Err("no such thing".into());
            }
            run(Command::new("lwk").args(["phone", what]).args(Some(id).filter(|i| !i.is_empty())))?;
            // What the desktop was told is true a moment later.
            std::thread::sleep(std::time::Duration::from_millis(600));
            phone(&["state"])
        }
        "use_drive" => drive::act(text("what"), text("id"), text("secret")).map(|()| drive::state()),
        "allowed" => Ok(allow::state()),
        "allow" => allow::set(text("id"), text("what"), args["on"] == true).map(|()| allow::state()),
        "space" => Ok(space::state()),
        "make_space" => space::act(text("what"), text("path")).map(|()| if text("what") == "show" { json!(true) } else { space::state() }),
        "restart" => run(Command::new("systemctl").args(["--no-ask-password", "reboot"])).map(|_| json!(true)),
        _ => Err("no such thing".into()),
    }
}

/// Runs something, and says what it answered or why it did not work.
fn run(command: &mut Command) -> Result<String, String> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
    if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
}

fn phone(words: &[&str]) -> Result<Value, String> {
    serde_json::from_str(&run(Command::new("lwk").arg("phone").args(words))?).map_err(|e| e.to_string())
}

/// Everything the desktop remembers.
fn desk() -> Result<Value, String> {
    let mut all: Value = serde_json::from_str(&run(Command::new("lwk").arg("json"))?).map_err(|e| e.to_string())?;
    let walls: Vec<PathBuf> = all["wallpapers"].as_array().into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).collect();
    // The page only needs their names and which one it is.
    let name = |p: &PathBuf| p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    all["walls"] = json!(walls.iter().map(|p| json!({ "name": name(p), "path": p })).collect::<Vec<_>>());
    let stills = all["stills"].as_array().into_iter().flatten().map(|s| PathBuf::from(s.as_str().unwrap_or_default())).collect();
    *WALLS.lock().unwrap_or_else(PoisonError::into_inner) = stills;
    Ok(all)
}

/// Only what changes a setting. `lwk` itself looks at the rest of it.
fn fitting(words: &[&str]) -> bool {
    match words {
        ["on" | "off" | "glass" | "power" | "rest" | "github" | "wallpaper", _]
        | ["night", _]
        | ["night", _, _]
        | ["color" | "icons" | "fps" | "fps_style", _]
        | ["reset"] => true,
        ["look", "save" | "use" | "forget", rest @ ..] => !rest.is_empty(),
        ["weather" | "projects", rest @ ..] => !rest.is_empty(),
        _ => false,
    }
}

/// Other windows this one points at.
fn open(what: &str) -> Result<Value, String> {
    let (program, word) = match what {
        "screens" => ("lwk", "screens"),
        "switches" => ("lwk", "switches"),
        "drive" => ("lwk", "drive"),
        "lock" => ("lwk", "lock"),
        "install" => ("lwk-install", ""),
        "lwkmonitor" | "lwkstore" | "lwkget" | "lwkturn" | "lwkpaper" | "lwkplay" => (what, ""),
        "mind" | "voice" | "outfits" | "shortcuts" | "settings" | "tour" => ("lwkbuddy", what),
        _ => return Err("no such window".into()),
    };
    let mut c = Command::new(program);
    match program {
        "lwkbuddy" => drop(c.arg(format!("open:{word}"))),
        _ if !word.is_empty() => drop(c.arg(word)),
        _ => {}
    }
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(json!(true))
}

/// The terms of something in LwkOS: "aria2" or "lwkbuddy/whisper.LICENSE". Without a text it is its page.
fn license(text: &str, home: &str) -> Result<Value, String> {
    let docs = Path::new("/usr/share/doc");
    let page = || home.starts_with("https://").then(|| PathBuf::from(home)).ok_or("It is not on this PC.");
    let what = match text {
        "" => page()?,
        "all" => docs.into(),
        "parts" => {
            let mut all = String::new();
            let mut folders: Vec<_> = fs::read_dir(docs).map_err(|e| e.to_string())?.flatten().map(|d| d.path()).collect();
            folders.sort();
            for f in folders {
                all.push_str(&fs::read_to_string(f.join("parts.txt")).unwrap_or_default());
            }
            if all.is_empty() {
                return Err("The list is missing.".into());
            }
            let at = std::env::var_os("XDG_RUNTIME_DIR").map_or(std::env::temp_dir(), PathBuf::from).join("lwkos-parts.txt");
            fs::write(&at, all).map_err(|e| e.to_string())?;
            at
        }
        t if t.contains("..") || t.starts_with('/') => return Err("no such text".into()),
        t => Some(docs.join(t)).map(|p| if p.is_dir() { p.join("copyright") } else { p }).filter(|p| p.is_file()).map_or_else(page, Ok)?,
    };
    let mut child = Command::new("xdg-open").arg(what).stdin(Stdio::null()).stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(json!(true))
}

/// Keeps a picture of yours in Pictures/Wallpapers and shows it.
fn add_wall(name: &str, data: &str) -> Result<Value, String> {
    let bytes = gtk::glib::base64_decode(data);
    let end = kind(&bytes).ok_or("Only JPG and PNG pictures and MP4, WebM and MKV videos can be the wallpaper.")?;
    let home = std::env::var_os("HOME").ok_or("no home")?;
    let folder = PathBuf::from(home).join("Pictures/Wallpapers");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = folder.join(format!("{}.{end}", tame(name)));
    fs::write(&file, bytes).map_err(|e| e.to_string())?;
    run(Command::new("lwk").arg("wallpaper").arg(&file))?;
    desk()
}

fn kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some("mp4"),
        // WebM is a kind of Matroska, and says so a little later.
        [0x1A, 0x45, 0xDF, 0xA3, rest @ ..] => {
            Some(if rest.iter().take(60).collect::<Vec<_>>().windows(4).any(|w| w == [&b'w', &b'e', &b'b', &b'm']) {
                "webm"
            } else {
                "mkv"
            })
        }
        _ => None,
    }
}

/// A name for a file, without its ending and without anything that means a folder.
fn tame(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |n| n.0);
    let good: String = stem.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '-' }).take(60).collect();
    let good = good.trim().trim_start_matches('-');
    if good.is_empty() { "wallpaper".into() } else { good.into() }
}

fn picture(id: &str) -> Option<frame::Picture> {
    let at: usize = id.parse().ok()?;
    let file = WALLS.lock().unwrap_or_else(PoisonError::into_inner).get(at)?.clone();
    let bytes = fs::read(file).ok()?;
    let kind = match kind(&bytes)? {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        _ => return None,
    };
    Some((bytes, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_settings_can_be_changed() {
        assert!(fitting(&["on", "halo"]) && fitting(&["night", "19:00", "06:00"]) && fitting(&["weather", "New", "Delhi"]));
        assert!(
            fitting(&["color", "#6fa8ff"])
                && fitting(&["look", "save", "Blue", "hour"])
                && !fitting(&["look", "save"])
                && !fitting(&["look", "x", "y"])
        );
        assert!(!fitting(&["shelf", "/etc/passwd"]) && !fitting(&["weather"]) && !fitting(&[]) && !fitting(&["drive"]));
        assert!(open("foot").is_err());
    }

    #[test]
    fn names_of_pictures_stay_in_the_folder() {
        assert_eq!(tame("../../my moon.final.png"), "my moon-final");
        assert_eq!(tame(".."), "wallpaper");
        assert_eq!(tame("Mond über Lahore.jpg"), "Mond über Lahore");
        assert_eq!((kind(b"\0\0\0\x20ftypisom"), kind(b"\x1A\x45\xDF\xA3\x01B\x82webm")), (Some("mp4"), Some("webm")));
        assert!(kind(b"<svg>").is_none() && kind(&[0xFF, 0xD8, 0xFF, 0xE0]) == Some("jpg"));
        assert!(picture("0").is_none() && picture("../x").is_none());
    }
}

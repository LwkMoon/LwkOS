//! What he can do on this PC when he is asked: open apps, find files, the
//! music, the sound, what was copied. He only opens things from a list he has
//! just shown.

use crate::apps::{self, App};
use crate::{brain, checkup, disk, ears, hands, mail, mouth, parse, quick, who, work};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zbus::blocking::{Connection, Proxy, fdo::DBusProxy};
use zbus::zvariant::OwnedValue;

type Answer = Result<Value, String>;

pub fn call(name: &str, args: &Value) -> Answer {
    let text = |name: &str| args[name].as_str().unwrap_or_default();
    let number = |name: &str| args[name].as_u64().map(|n| n as usize);
    Ok(match name {
        "load_settings" => load("settings").unwrap_or_else(|| json!({})),
        "save_settings" => return keep("settings", &args["settings"]),
        "store_load" => stored(text("name")).and_then(load).unwrap_or(Value::Null),
        "store_save" => return keep(stored(text("name")).ok_or("unknown store")?, &args["value"]),
        "hello" => return crate::hello::show("hello"),
        "guide" => return crate::hello::show("guide"),
        "version" => json!(env!("CARGO_PKG_VERSION")),
        "health" => health(),
        "volume" => json!(volume()),
        "volume_set" => json!(set_volume(args["level"].as_u64(), args["mute"].as_bool())),
        "tune_now" => song().unwrap_or(Value::Null),
        "tune_do" => json!(tune(text("what")).is_some()),
        "apps" => json!(installed()),
        "app_open" => json!(number("id").and_then(app).is_some_and(|a| a.start())),
        "site_open" => json!(plain_site(text("site")) && open(&format!("https://{}", text("site")))),
        "find_files" => json!(found(&Wanted::deserialize(&args["want"]).map_err(|e| e.to_string())?)),
        "found_open" => json!(number("id").is_some_and(|id| open_found(id, args["folder"].as_bool().unwrap_or(false)))),
        "pc_show" => json!(show(text("path"))),
        "taste" => return taste(Path::new(text("path"))),
        "copies" => json!(copies()),
        "copied" => json!(copied()),
        "copy_back" => json!(copy(text("text"))),
        "distraction" => json!(distraction(&args["words"])),
        "ring" => json!(run(Command::new("pw-play").arg(crate::senses::runtime().join("lwkos/sounds/notice.wav")))),
        "project_state" => project(Path::new(text("folder"))).unwrap_or(Value::Null),
        "postcard_keep" => return postcard(text("day"), text("title"), text("page")),
        "postcard_list" => json!(postcards()),
        "postcard_open" => return open_postcard(text("name")),
        "scrapbook_open" => {
            let path = folder().join("scrapbook.html");
            write_whole(&path, text("page").as_bytes())?;
            json!(open(&path.display().to_string()))
        }
        // The desktop starts him. Its own switch decides about that.
        "wakes_with_windows" => json!(true),
        "sync_menu" | "talk_key" | "wake_with_windows" => Value::Null,
        "ears_open" => {
            ears::open(args["alone"].as_bool().unwrap_or(false), args["type"].as_bool().unwrap_or(false));
            Value::Null
        }
        "ears_close" => {
            ears::close(args["forget"].as_bool().unwrap_or(false));
            Value::Null
        }
        "ears_learn" => {
            ears::learn();
            Value::Null
        }
        "ears_answer" => {
            ears::answer(args["on"].as_bool().unwrap_or(false));
            Value::Null
        }
        "who_state" => who::state(),
        "who_get" => return who::get().map(|()| Value::Null),
        "who_only" => {
            who::only(args["on"].as_bool().unwrap_or(true));
            Value::Null
        }
        "who_begin" => {
            who::begin();
            Value::Null
        }
        "who_forget" => {
            who::forget();
            Value::Null
        }
        "voice_state" => mouth::state(),
        "voice_get" => return mouth::get(text("which")).map(|()| Value::Null),
        "voice_forget" => {
            mouth::forget(text("which"));
            Value::Null
        }
        "voice_warm" => {
            mouth::warm(args);
            Value::Null
        }
        "voice_say" => json!(mouth::say(args)),
        "voice_stop" => {
            mouth::shut();
            Value::Null
        }
        "ears_level" => json!(ears::level()),
        "ears_state" => json!({ "ready": ears::ready(), "sharp": ears::sharp(), "urdu": quick::wide() }),
        "ears_urdu" => {
            quick::widen(args["on"] == true);
            Value::Null
        }
        "ears_urdu_get" => return quick::get(),
        "ears_urdu_forget" => {
            quick::forget();
            Value::Null
        }
        "ears_get" => return ears::get(),
        "wake" => ears::wake(args),
        // New versions of him come with the rest of the system.
        "news_look" => Value::Null,
        "desk" => json!(desk(&args["words"])),
        "desk_state" => {
            let all =
                fs::read_to_string(home().join(".config/lwkos/settings.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
            all.map_or(Value::Null, |s| json!({ "place": s["place"], "fahrenheit": s["fahrenheit"] }))
        }
        "checkup" => checkup::look(),
        "desk_now" => desk_now(),
        "marked" => json!(marked()),
        "bite" => return hands::bite(Path::new(text("path"))),
        "snap" => json!(hands::snap()),
        "snap_copy" => json!(hands::size()),
        "snap_forget" => {
            hands::forget();
            Value::Null
        }
        "crop" => return hands::crop(args),
        "keep_picture" => return hands::keep(args),
        "hear" => json!(hands::hear(args["on"].as_bool().unwrap_or(false))),
        "disk_look" => disk::look(),
        "disk_show" => json!(number("id").is_some_and(disk::show)),
        "disk_clean" => json!(number("id").and_then(disk::clean)),
        "tell_moon" => json!(open(&told(text("place"), text("words")))),
        "work_watching" => json!(work::watching()),
        "work_watch" => return work::watch(args["on"].as_bool().unwrap_or(false)).map(|()| Value::Null),
        "work_answer" => {
            work::answer(args["id"].as_u64().unwrap_or(0), args["allow"].as_bool());
            Value::Null
        }
        "peek" => peek()?,
        "front" => crate::reach::in_front(),
        "card" => json!(crate::reach::card(args)),
        "live_start" => return crate::live::start(args),
        "live_stop" => {
            crate::live::stop("bye");
            Value::Null
        }
        "live_say" => {
            crate::live::say(text("text").chars().take(4000).collect());
            Value::Null
        }
        "windows" => crate::reach::all_windows(),
        "notch_mind" => json!(said("lwk", &["mind", text("state")]).is_some()),
        "errand" => return crate::reach::errand(args),
        "rules" => {
            crate::reach::rules(args);
            Value::Null
        }
        "rules_end" => {
            crate::reach::ask_again();
            Value::Null
        }
        "rules_free" => json!(crate::reach::free()),
        "mail_state" => mail::state(),
        "mail_take" => return mail::take(args).map(|()| Value::Null),
        "mail_forget" => {
            mail::forget();
            Value::Null
        }
        "mail_send" => {
            // The same rule as for everything else that goes out.
            if args["yes"] == true {
                crate::reach::said_yes();
            } else if !crate::reach::free() {
                return Ok(json!({ "ask": true }));
            }
            return mail::send(text("to"), text("title"), text("text"), text("date")).map(|()| json!({ "done": true }));
        }
        "site_go" => json!(text("link").starts_with("https://") && !text("link").contains(char::is_whitespace) && open(text("link"))),
        "trip_start" | "trip_stop" | "translate" | "think" | "dream" | "study_make" | "memory_tidy" | "memory_add" => {
            return brain::call(name, args);
        }
        name if ["mind_", "free_", "other_", "local_"].iter().any(|s| name.starts_with(s)) => return brain::call(name, args),
        name => return Err(format!("{name}: not on LwkOS yet")),
    })
}

/// The screen as it is now, the way his brain takes pictures. Never while passwords are open on it.
fn peek() -> Answer {
    let seen = crate::reach::screen()?;
    let data = seen.iter().find(|b| b["type"] == "image").ok_or("no picture")?;
    Ok(json!({ "type": "image", "source": { "type": "base64", "media_type": data["mimeType"], "data": data["data"] } }))
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from)
}

/// Everything he remembers. It can be read, changed and deleted.
pub fn folder() -> PathBuf {
    home().join(".lwkbuddy")
}

/// Writes beside the file and swaps, so a crash never leaves half of one.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(path.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
    let new = path.with_extension("tmp");
    fs::write(&new, bytes).map_err(|e| e.to_string())?;
    fs::rename(&new, path).map_err(|e| e.to_string())
}

const STORES: [&str; 9] = ["reminders", "pockets", "days", "life", "diary", "songs", "study", "shortcuts", "people"];

fn stored(name: &str) -> Option<&'static str> {
    STORES.into_iter().find(|s| *s == name)
}

fn load(name: &str) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(folder().join(format!("{name}.json"))).ok()?).ok()
}

fn keep(name: &str, value: &Value) -> Answer {
    write_whole(&folder().join(format!("{name}.json")), value.to_string().as_bytes()).map(|()| Value::Null)
}

pub fn run(command: &mut Command) -> bool {
    apps::run(command.stdout(Stdio::null()).stderr(Stdio::null()))
}

pub fn said(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn open(what: &str) -> bool {
    run(Command::new("xdg-open").arg(what))
}

/// A page in a window of its own, so that the one they are looking at stays as it is.
pub fn open_apart(link: &str) -> bool {
    let usual = said("xdg-settings", &["get", "default-web-browser"]).unwrap_or_default();
    let id = usual.trim().trim_end_matches(".desktop").to_string();
    let knows = ["opera", "chrom", "firefox", "brave", "vivaldi", "edge", "zen", "librewolf"];
    let found = apps::installed().into_iter().find(|a| a.id == id && knows.iter().any(|k| id.to_lowercase().contains(k)));
    match found {
        Some(mut app) => {
            app.exec.extend(["--new-window".into(), link.into()]);
            app.start()
        }
        None => open(link),
    }
}

/// Which desktop they are on and how many there are. With `to` it goes to that one.
pub fn desktop(to: Option<i32>) -> Option<(i32, i32)> {
    let bus = Connection::session().ok()?;
    let kwin = |name: &str, to: Option<i32>| {
        let (at, what) = ("/KWin", Some("org.kde.KWin"));
        match to {
            Some(n) => bus.call_method(Some("org.kde.KWin"), at, what, name, &n).ok()?.body().deserialize::<bool>().ok().map(i32::from),
            None => bus.call_method(Some("org.kde.KWin"), at, what, name, &()).ok()?.body().deserialize::<i32>().ok(),
        }
    };
    if to.is_some() {
        kwin("setCurrentDesktop", to)?;
    }
    let all: u32 = Proxy::new(&bus, "org.kde.KWin", "/VirtualDesktopManager", "org.kde.KWin.VirtualDesktopManager")
        .ok()?
        .get_property("count")
        .ok()?;
    Some((kwin("currentDesktop", None)?, all as i32))
}

// ---- Apps and sites ----------------------------------------------------------

static APPS: Mutex<Vec<App>> = Mutex::new(Vec::new());

/// Their names. The place in the list is what `app_open` takes.
fn installed() -> Vec<String> {
    let all = apps::installed();
    let names = all.iter().map(|a| a.name.clone()).collect();
    if let Ok(mut list) = APPS.lock() {
        *list = all;
    }
    names
}

fn app(id: usize) -> Option<App> {
    APPS.lock().ok()?.get(id).cloned()
}

/// How the desktop is set and what is open, so he can see what somebody changed.
fn desk_now() -> Value {
    let list = said("lwk", &["list"]).unwrap_or_default();
    let rows = list.lines().filter_map(|l| l.split_once(' ')).map(|(name, how)| (name, how.trim()));
    let mut now = json!({ "switches": {}, "volume": volume().map(|v| v.0) });
    for (name, how) in rows {
        match how {
            "on" | "off" => now["switches"][name] = json!(how == "on"),
            how => now[name] = json!(how.split(',').next()),
        }
    }
    let all: Value = said("lwk", &["windows"]).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let known = apps::installed();
    let name = |w: &Value| known.iter().find(|a| w["app"].as_str().is_some_and(|app| a.owns(app))).map(|a| a.name.to_lowercase());
    now["apps"] = all.as_array().into_iter().flatten().filter_map(name).collect();
    now
}

/// Tells the desktop. Only what can be undone with one more word: nothing is reset, and no file is touched.
fn desk(words: &Value) -> bool {
    let words: Vec<&str> = words.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    fitting(&words) && run(Command::new("lwk").args(&words))
}

/// The same for his brain, which wants to know how it went.
pub fn tell_desk(words: &[&str]) -> Result<String, String> {
    if !fitting(words) {
        return Err("The desktop has no such words. Use \"list\" to see the switches.".into());
    }
    let out = Command::new("lwk").args(words).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(if out.status.success() { &out.stdout } else { &out.stderr }).trim().to_string();
    if out.status.success() { Ok(if said.is_empty() { "Done.".into() } else { said }) } else { Err(said) }
}

/// Starts an app by its name, as people say it.
pub fn start(name: &str) -> Result<String, String> {
    let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let (want, all) = (bare(name), apps::installed());
    if want.is_empty() {
        return Err("Which app?".into());
    }
    let pick = |fits: &dyn Fn(&App) -> bool| all.iter().filter(|a| fits(a)).min_by_key(|a| a.name.len());
    let found = pick(&|a| bare(&a.name) == want)
        .or_else(|| pick(&|a| bare(&a.name).starts_with(&want)))
        .or_else(|| pick(&|a| bare(&a.name).contains(&want) || a.also.split_whitespace().any(|w| bare(w) == want)));
    match found {
        Some(app) if app.start() => Ok(format!("{} is opening.", app.name)),
        Some(app) => Err(format!("{} did not start.", app.name)),
        None => Err(format!("There is no app called {name}. They can get it in LwkStore: desktop \"store {name}\" opens its page.")),
    }
}

fn fitting(words: &[&str]) -> bool {
    match words {
        ["on" | "off", name] => name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
        ["glass", "bend" | "frost" | "solid"]
        | ["icons", "original" | "theme"]
        | ["color", "moon"]
        | ["night", "off" | "evening" | "always"]
        | ["power", "quiet" | "normal" | "fast"]
        | ["screens", "beside" | "same" | "other" | "own"]
        | ["phone", "ring" | "screen" | "paste" | "files"]
        | ["settings", "phone"]
        | ["get" | "turn" | "paper" | "play"] => true,
        ["get", url] | ["get", url, "audio"] => link(url),
        ["color", hex] => hex.len() == 7 && hex.starts_with('#') && hex[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        ["store", what] => what.chars().count() <= 60 && !what.starts_with('-'),
        ["weather", city] => city.chars().count() <= 60 && !city.starts_with('-'),
        [word] => {
            ["settings", "lock", "record", "color", "text", "emoji", "switches", "launcher", "mic", "brighter", "darker"].contains(word)
        }
        _ => false,
    }
}

/// An address to download from, and nothing that could mean something else on the way.
fn link(url: &str) -> bool {
    let low = url.to_lowercase();
    url.len() < 4000
        && ["http://", "https://", "magnet:?"].iter().any(|s| low.starts_with(s))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Where Moon can be told something. Nothing is sent from here: that is still up to you.
fn told(place: &str, words: &str) -> String {
    if place == "dm" {
        return "https://ig.me/m/lwk.devv".into();
    }
    // A link can only be so long.
    let words: String = words.chars().take(900).collect();
    let plain = |b: u8| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") };
    format!("https://github.com/LwkMoon/LwkOS/issues/new?body={}", words.bytes().map(plain).collect::<String>())
}

/// Only plain https addresses.
fn plain_site(site: &str) -> bool {
    let host = site.split('/').next().unwrap_or("");
    host.contains('.')
        && !host.starts_with(['.', '-'])
        && site.len() < 200
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        && site.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/' | '~'))
}

// ---- Files -------------------------------------------------------------------

/// The files he showed last. Nothing outside this list can be opened.
static SHOWN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

#[derive(Default, Deserialize)]
#[serde(default)]
struct Wanted {
    words: Vec<String>,
    exts: Vec<String>,
    /// Milliseconds since 1970, like in the page.
    from: Option<u64>,
    to: Option<u64>,
}

fn millis(t: std::io::Result<SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

fn search(root: &Path, want: &Wanted, patience: Duration) -> Vec<(u64, PathBuf)> {
    let (start, mut out, mut until) = (Instant::now(), Vec::new(), patience);
    let mut rooms = VecDeque::from([root.to_path_buf()]);
    // "reasons" should find "reason" as well.
    let words: Vec<&str> = want.words.iter().map(|w| if w.len() > 4 { w.trim_end_matches('s') } else { w }).collect();
    while let Some(room) = rooms.pop_front() {
        if start.elapsed() > until {
            break;
        }
        let inside_of = room.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut likely = Vec::new();
        for e in fs::read_dir(&room).into_iter().flatten().flatten() {
            let (Ok(kind), Ok(meta)) = (e.file_type(), e.metadata()) else { continue };
            let name = e.file_name().to_string_lossy().to_lowercase();
            if kind.is_symlink() || name.starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                if matches!(name.as_str(), "node_modules" | "target" | "__pycache__" | "venv" | "google drive") {
                    continue;
                }
                if words.iter().any(|w| name.contains(w)) {
                    likely.push(e.path())
                } else {
                    rooms.push_back(e.path())
                }
                continue;
            }
            let ext = name.rsplit_once('.').map_or("", |(_, x)| x);
            // A download keeps the date it was made, so the day it arrived counts as well.
            let (changed, made) = (millis(meta.modified()), millis(meta.created()));
            let inside = |t: u64| want.from.is_none_or(|f| t >= f) && want.to.is_none_or(|l| t < l);
            if (want.exts.is_empty() || want.exts.iter().any(|x| x == ext))
                && words.iter().all(|w| name.contains(w) || (room != root && inside_of.contains(w)))
                && (inside(changed) || inside(made))
            {
                // Several words in one name is hardly a coincidence, so look around a little more and leave it at that.
                if out.is_empty() && words.len() > 1 {
                    until = until.min(start.elapsed() + Duration::from_secs(3));
                }
                out.push((changed.max(made), e.path()));
            }
        }
        // A folder with the right name goes first.
        likely.into_iter().for_each(|l| rooms.push_front(l));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.truncate(25);
    out
}

/// Looks through the own folders by name, kind and date. Never inside the files.
fn found(want: &Wanted) -> Vec<Value> {
    let files = search(&home(), want, Duration::from_secs(20));
    let home = home().display().to_string();
    // Numbers are never used twice, so an old card cannot open a newer file.
    let Ok(mut shown) = SHOWN.lock() else { return Vec::new() };
    let first = shown.len();
    let tell = |(i, (at, p)): (usize, &(u64, PathBuf))| {
        let folder = p.parent().map(|f| f.display().to_string().replacen(&home, "~", 1)).unwrap_or_default();
        json!({ "id": first + i, "at": at, "name": p.file_name().unwrap_or_default().to_string_lossy(), "folder": folder })
    };
    let out = files.iter().enumerate().map(tell).collect();
    shown.extend(files.into_iter().map(|f| f.1));
    out
}

/// Something he has just made, ready to be opened.
pub fn listed(path: PathBuf) -> Value {
    let Ok(mut shown) = SHOWN.lock() else { return Value::Null };
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    shown.push(path);
    json!({ "id": shown.len() - 1, "name": name })
}

/// The same by words, as plain paths.
pub fn find(words: &str) -> Vec<String> {
    let low = words.to_lowercase();
    let words = low.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string());
    let want = Wanted { words: words.filter(|w| !w.is_empty()).collect(), ..Wanted::default() };
    if want.words.is_empty() {
        return Vec::new();
    }
    search(&home(), &want, Duration::from_secs(12)).into_iter().map(|f| f.1.display().to_string()).collect()
}

/// Documents and pictures open. Anything that could run is only shown in its folder.
pub fn harmless(path: &Path) -> bool {
    const KINDS: [&str; 32] = [
        "pdf", "txt", "md", "csv", "doc", "docx", "ppt", "pptx", "xls", "xlsx", "odt", "rtf", "epub", "png", "jpg", "jpeg", "gif", "webp",
        "bmp", "heic", "mp4", "mov", "mkv", "webm", "avi", "mp3", "wav", "m4a", "flac", "ogg", "opus", "zip",
    ];
    KINDS.contains(&path.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str())
}

fn open_found(id: usize, folder: bool) -> bool {
    let Some(path) = SHOWN.lock().ok().and_then(|s| s.get(id).cloned()) else { return false };
    let what = if folder || !harmless(&path) { path.parent().unwrap_or(&path) } else { &path };
    open(&what.display().to_string())
}

/// A file his brain found: only ever shown in its folder, never opened.
fn show(path: &str) -> bool {
    let path = PathBuf::from(path.trim().trim_matches('"'));
    path.is_absolute() && path.exists() && path.parent().is_some_and(|f| open(&f.display().to_string()))
}

const BITE: usize = 60_000;
const BIG: u64 = 12 * 1024 * 1024;

/// Looks at something that was handed to him.
pub fn taste(path: &Path) -> Answer {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let of = |kind: &str| Ok(json!({ "name": name, "kind": kind, "text": "", "cut": false }));
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        let tell = |e: fs::DirEntry| {
            let folder = e.file_type().is_ok_and(|t| t.is_dir());
            format!("{}{}", e.file_name().to_string_lossy(), if folder { "/" } else { "" })
        };
        let mut names: Vec<String> = fs::read_dir(path).map_err(|e| e.to_string())?.flatten().map(tell).collect();
        names.sort();
        let cut = names.len() > 300;
        names.truncate(300);
        return Ok(json!({ "name": name, "kind": "folder", "text": names.join("\n"), "cut": cut }));
    }
    if parse::is_secret(&name) {
        return of("secret");
    }
    if meta.len() == 0 {
        return of("empty");
    }
    if meta.len() > BIG {
        return of("big");
    }
    let text = match path.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" => return of("image"),
        "pdf" => return of("pdf"),
        "docx" => hands::office(path, "word/document.xml"),
        "pptx" => hands::office(path, "ppt/slides/slide*.xml"),
        "xlsx" => hands::office(path, "xl/sharedStrings.xml"),
        "odt" | "ods" | "odp" => hands::office(path, "content.xml"),
        _ => {
            let mut bytes = Vec::new();
            fs::File::open(path).and_then(|f| f.take(BITE as u64 * 4).read_to_end(&mut bytes)).map_err(|e| e.to_string())?;
            parse::as_text(&bytes)
        }
    };
    match text.filter(|t| !t.trim().is_empty()) {
        Some(text) => {
            let end = text.char_indices().nth(BITE).map(|(i, _)| i);
            Ok(json!({ "name": name, "kind": "text", "text": &text[..end.unwrap_or(text.len())], "cut": end.is_some() }))
        }
        None => of("unknown"),
    }
}

// ---- What was copied ---------------------------------------------------------

const POCKET: usize = 20_000;

/// Only asked when he is told to hold copies too.
fn copied() -> Option<String> {
    let kinds = said("wl-paste", &["--list-types"])?;
    // Password managers mark their copies as private. Those are never picked up.
    if kinds.contains("x-kde-passwordManagerHint") || !kinds.contains("text/plain") {
        return None;
    }
    let text: String = said("wl-paste", &["--no-newline", "--type", "text/plain;charset=utf-8"])?.chars().take(POCKET).collect();
    (!text.trim().is_empty()).then_some(text)
}

/// Another number whenever something else was copied.
fn copies() -> u32 {
    static LAST: Mutex<Option<String>> = Mutex::new(None);
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let now = copied();
    if let Ok(mut last) = LAST.lock() {
        if *last != now {
            *last = now;
            COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
    COUNT.load(Ordering::Relaxed)
}

/// The text that is marked in the app in front. Nothing has to be copied for it.
fn marked() -> Option<String> {
    said("wl-paste", &["--primary", "--no-newline", "--type", "text"]).map(|t| t.chars().take(20_000).collect())
}

pub const TERMINALS: [&str; 9] = ["foot", "konsole", "terminal", "kitty", "alacritty", "wezterm", "ghostty", "ptyxis", "xterm"];

/// The same, but what was copied before is still there afterwards.
pub fn put_back(text: &str) -> bool {
    let before = copied();
    let done = put(text);
    if let Some(before) = before {
        // The app has to fetch it first.
        std::thread::sleep(Duration::from_millis(500));
        copy(&before);
    }
    done
}

/// Types something into the app in front, by pasting it.
pub fn put(text: &str) -> bool {
    let all: Value = said("lwk", &["windows"]).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let front = all.as_array().into_iter().flatten().find(|w| w["front"] == true).and_then(|w| w["app"].as_str()).map(str::to_lowercase);
    let Some(app) = front else {
        // Nobody to type for, but it should not be lost.
        copy(text);
        return false;
    };
    let word = if TERMINALS.iter().any(|t| app.contains(t)) { "paste-terminal" } else { "paste" };
    copy(text) && UnixStream::connect("/run/lwk-keys.sock").and_then(|mut s| writeln!(s, "{word}")).is_ok()
}

fn copy(text: &str) -> bool {
    let child = Command::new("wl-copy").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let sent = child.stdin.take().is_some_and(|mut to| to.write_all(text.as_bytes()).is_ok());
    child.wait().is_ok_and(|s| s.success()) && sent
}

// ---- How the PC is doing -----------------------------------------------------

fn health() -> Value {
    let read = |p: &Path, name: &str| fs::read_to_string(p.join(name)).map(|t| t.trim().to_string()).unwrap_or_default();
    let (mut battery, mut plugged) = (None, false);
    for p in fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|e| e.path()) {
        match read(&p, "type").as_str() {
            "Battery" if read(&p, "scope") != "Device" => battery = read(&p, "capacity").parse::<u8>().ok().map(|b| b.min(100)),
            "Mains" => plugged |= read(&p, "online") == "1",
            _ => {}
        }
    }
    let disk = said("df", &["-B1", "--output=avail,size", &home().display().to_string()]).unwrap_or_default();
    let mut sizes = disk.lines().nth(1).unwrap_or("").split_whitespace().map(|n| n.parse::<f64>().unwrap_or(0.0));
    let mut gb = || (sizes.next().unwrap_or(0.0) / 1_073_741_824.0 * 10.0).round() / 10.0;
    let (free, total) = (gb(), gb());
    json!({ "battery": battery, "plugged": plugged || battery.is_none(), "free_gb": free, "total_gb": total })
}

/// The app in front, compared here with the list. It is never kept or passed on.
fn distraction(words: &Value) -> Option<String> {
    let words: Vec<String> = Vec::deserialize(words).ok()?;
    let all: Value = serde_json::from_str(&said("lwk", &["windows"])?).ok()?;
    let front = all.as_array()?.iter().find(|w| w["front"] == true)?;
    let app = front["app"].as_str()?.to_lowercase();
    // Not every browser is called the same everywhere.
    let known = ["opera", "firefox", "chromium", "chrome", "brave", "vivaldi", "librewolf"].into_iter().find(|b| app.contains(b));
    parse::distraction(known.unwrap_or(&app), front["title"].as_str()?, &words)
}

/// How long a project has gone without a commit. Looks only, never changes anything.
fn project(folder: &Path) -> Option<Value> {
    if !folder.is_absolute() {
        return None;
    }
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(folder).args(["-c", "core.fsmonitor=false"]).args(args);
        command.env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).stderr(Stdio::null());
        command.output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let last: u64 = git(&["log", "-1", "--format=%ct"])?.trim().parse().ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(json!({ "changed": git(&["status", "--porcelain"])?.lines().count(), "since": now.saturating_sub(last) }))
}

// ---- Sound and music ---------------------------------------------------------

/// 0 to 100, and whether it is muted.
fn volume() -> Option<(u32, bool)> {
    heard(&said("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?)
}

fn heard(line: &str) -> Option<(u32, bool)> {
    let level: f32 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(((level * 100.0).round().clamp(0.0, 100.0) as u32, line.contains("MUTED")))
}

fn set_volume(level: Option<u64>, mute: Option<bool>) -> bool {
    let sink = "@DEFAULT_AUDIO_SINK@";
    let a = level.is_none_or(|l| said("wpctl", &["set-volume", sink, &format!("{}%", l.min(100))]).is_some());
    let b = mute.is_none_or(|m| said("wpctl", &["set-mute", sink, if m { "1" } else { "0" }]).is_some());
    a && b
}

/// The player that really plays, rather than one that was paused an hour ago.
fn player(bus: &Connection) -> Option<Proxy<'static>> {
    let names = DBusProxy::new(bus).ok()?.list_names().ok()?;
    let players = names.iter().filter(|n| n.starts_with("org.mpris.MediaPlayer2."));
    let all: Vec<Proxy> =
        players.filter_map(|n| Proxy::new(bus, n.to_string(), "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player").ok()).collect();
    let plays = |p: &Proxy| p.get_property::<String>("PlaybackStatus").is_ok_and(|s| s == "Playing");
    let at = all.iter().position(plays).unwrap_or(0);
    all.into_iter().nth(at)
}

fn song() -> Option<Value> {
    let bus = Connection::session().ok()?;
    let player = player(&bus)?;
    let about: HashMap<String, OwnedValue> = player.get_property("Metadata").ok()?;
    let title = String::try_from(about.get("xesam:title")?.try_clone().ok()?).ok()?;
    let artists = about.get("xesam:artist").and_then(|a| a.try_clone().ok()).and_then(|a| Vec::<String>::try_from(a).ok());
    let playing = player.get_property::<String>("PlaybackStatus").is_ok_and(|s| s == "Playing");
    (!title.trim().is_empty()).then(|| json!({ "title": title, "artist": artists.unwrap_or_default().join(", "), "playing": playing }))
}

fn tune(what: &str) -> Option<()> {
    let order = match what {
        "next" => "Next",
        "prev" => "Previous",
        "play" => "Play",
        "pause" => "Pause",
        _ => return None,
    };
    let bus = Connection::session().ok()?;
    player(&bus)?.call_method(order, &()).ok().map(|_| ())
}

// ---- Postcards ---------------------------------------------------------------

fn postcard(day: &str, title: &str, page: &str) -> Answer {
    let folder = folder().join("postcards");
    let base = format!("{}-{}", parse::slug(day), parse::slug(title));
    let name = |n: u32| if n == 1 { format!("{base}.html") } else { format!("{base}-{n}.html") };
    let name = (1..100).map(name).find(|n| !folder.join(n).exists()).ok_or("too many")?;
    write_whole(&folder.join(&name), page.as_bytes())?;
    Ok(json!(name))
}

/// The newest first.
fn postcards() -> Vec<String> {
    let all = fs::read_dir(folder().join("postcards")).into_iter().flatten().flatten();
    let html = all.filter(|e| e.path().extension().is_some_and(|x| x == "html"));
    let mut all: Vec<_> =
        html.map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.file_name().to_string_lossy().into_owned())).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().take(8).map(|(_, n)| n).collect()
}

fn open_postcard(name: &str) -> Answer {
    let path = folder().join("postcards").join(name);
    if Path::new(name).components().count() != 1 || !name.ends_with(".html") || !path.is_file() {
        return Err("no such postcard".into());
    }
    Ok(json!(open(&path.display().to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_sites() {
        assert!(plain_site("lwkmoon.dev") && plain_site("github.com/LwkMoon/LwkOS"));
        assert!(["localhost", "a.b/?q=1", "-a.b", "a.b/$(x)", "file:///etc", ""].iter().all(|s| !plain_site(s)));
    }

    #[test]
    fn programs_are_only_shown() {
        assert!(harmless(Path::new("/a/b.PDF")) && harmless(Path::new("song.mp3")));
        assert!(["a.sh", "a.desktop", "a.exe", "a.html", "a"].iter().all(|f| !harmless(Path::new(f))));
    }

    #[test]
    fn the_desktop_only_hears_harmless_words() {
        assert!(fitting(&["on", "stage"]) && fitting(&["weather", "new york"]) && fitting(&["color"]));
        assert!(
            fitting(&["phone", "ring"])
                && fitting(&["settings", "phone"])
                && fitting(&["get", "https://a.de/X"])
                && fitting(&["get", "https://a.de/X", "audio"])
        );
        assert!(!fitting(&["get", "--odd"]) && !fitting(&["get", "file:///etc/passwd"]) && !fitting(&["phone", "send"]));
        assert!([&["reset"][..], &["wallpaper", "/etc/passwd"], &["on", "--x"], &["quit"], &[]].iter().all(|w| !fitting(w)));
    }

    #[test]
    fn words_for_moon_fit_into_a_link() {
        assert!(told("git", "a hat & more").ends_with("?body=a%20hat%20%26%20more"));
    }

    #[test]
    fn hears_the_volume() {
        assert_eq!(heard("Volume: 0.45"), Some((45, false)));
        assert_eq!(heard("Volume: 1.20 [MUTED]"), Some((100, true)));
        assert_eq!(heard("nothing"), None);
    }

    #[test]
    fn keeps_only_his_own_files() {
        assert!(stored("reminders").is_some() && stored("../../.ssh/id").is_none());
        assert!(call("something_else", &Value::Null).is_err());
    }
}

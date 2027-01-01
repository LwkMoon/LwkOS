//! LwkStore: finds apps, puts them on this PC and takes them off again. How
//! it looks is a web page. The work is done by flatpak.

mod afar;
mod catalog;
mod makers;
mod work;

#[path = "../../shell/src/apps.rs"]
#[allow(dead_code)]
mod apps;
#[path = "../../monitor/src/frame.rs"]
mod frame;

use catalog::App;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

macro_rules! page {
    ($($name:literal),* $(,)?) => { [$(($name, include_bytes!(concat!("../ui/", $name)).as_slice())),*] };
}

static PAGE: [(&str, &[u8]); 7] = page!["app.js", "host.js", "index.html", "lists.js", "main.js", "reach.js", "style.css"];

static FRAME: frame::Frame = frame::Frame {
    name: "lwkstore",
    title: "LwkStore",
    id: "io.github.lwkmoon.LwkStore",
    icon: "system-software-install",
    size: (1060, 700),
    least: (620, 460),
    page: &PAGE,
    call,
    picture,
    busy: work::busy,
};

/// The apps, and how old the file is that they came from.
static LIST: Mutex<(Option<SystemTime>, Vec<App>)> = Mutex::new((None, Vec::new()));

fn main() {
    // The same search for a terminal.
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.first().is_some_and(|w| w == "--find") {
        let show = |all: &[App]| {
            let found = catalog::search(all, &words[1..].join(" "), &[]);
            found.iter().take(15).for_each(|a| println!("{}\t{}\t{}\t{}", a.id, a.name, if a.checked { "checked" } else { "" }, a.summary));
        };
        if let Err(e) = with(show) {
            eprintln!("{e}");
        }
        return;
    }
    frame::run(&FRAME);
}

/// Does something with all apps. They are read when they are needed first.
fn with<T>(what: impl FnOnce(&[App]) -> T) -> Result<T, String> {
    let mut held = LIST.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = work::shelf().ok_or("no home")?;
    let plain = folder.join("appstream.xml");
    let packed = folder.join("appstream.xml.gz");
    let file = if plain.exists() { plain } else { packed };
    let age = fs::metadata(&file).and_then(|m| m.modified()).map_err(|_| "no list")?;
    if held.0 != Some(age) {
        let list = if file.extension().is_some_and(|e| e == "gz") {
            let mut unpack = Command::new("gzip").arg("-dc").arg(&file).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
            let list = unpack.stdout.take().map(|out| catalog::read(BufReader::new(out))).unwrap_or_default();
            let _ = unpack.wait();
            list
        } else {
            catalog::read(BufReader::new(File::open(&file).map_err(|e| e.to_string())?))
        };
        eprintln!("lwkstore: {} apps", list.len());
        // Once is enough, unless somebody already has the other one.
        let own = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share/flatpak/app");
        let list = list.into_iter().filter(|a| !makers::twin(&a.id, &a.name) || own.join(&a.id).is_dir());
        let list = makers::apps().chain(afar::apps()).chain(list).collect();
        *held = (Some(age), list);
    }
    Ok(what(&held.1))
}

fn picture(id: &str) -> Option<frame::Picture> {
    if !work::is_id(id) {
        return None;
    }
    let icons = work::shelf()?.join("icons");
    let read = |id: &str| ["128x128", "64x64"].iter().find_map(|size| fs::read(icons.join(size).join(format!("{id}.png"))).ok());
    Some((read(id).or_else(|| makers::like(id).iter().find_map(|id| read(id)))?, "image/png"))
}

fn names(list: &Value) -> Vec<&str> {
    list.as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// Room on the disk where apps go.
fn room() -> Option<u64> {
    let home = std::env::var_os("HOME")?;
    let disk = rustix::fs::statvfs(&home).ok()?;
    Some(disk.f_bavail * disk.f_frsize)
}

fn installed() -> Result<Value, String> {
    let rows = work::table(&work::ask(&["list", "--user", "--app", "--columns=application,name,version,size"])?);
    let row = |r: &Vec<String>| {
        let at = |i: usize| r.get(i).cloned().unwrap_or_default();
        json!({ "id": at(0), "name": at(1), "version": at(2), "size": at(3) })
    };
    Ok(json!(rows.iter().map(row).chain(makers::installed()).chain(afar::installed()).collect::<Vec<_>>()))
}

fn updates() -> Result<Value, String> {
    let text = work::ask(&["remote-ls", "--user", "--updates", "--columns=application,name,version,download-size"])?;
    let mut seen = HashSet::new();
    let rows = work::table(&text).into_iter().filter(|r| seen.insert(r.join("\t")));
    let row = |r: Vec<String>| {
        let at = |i: usize| r.get(i).cloned().unwrap_or_default();
        json!({ "id": at(0), "name": at(1), "version": at(2), "size": at(3) })
    };
    Ok(json!(rows.map(row).collect::<Vec<_>>()))
}

/// What comes with LwkOS and is on the front page too.
fn own(id: &str) -> Option<&'static str> {
    let name = id.strip_prefix("lwk.own.")?;
    ["lwkget", "lwkpaper", "lwkturn", "lwkplay", "lwkvault", "lwkmonitor", "lwkexplorer", "lwksettings"].into_iter().find(|o| *o == name)
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let text = |key: &str| args[key].as_str().unwrap_or("");
    let liked = names(&args["liked"]);
    match name {
        "word" => Ok(json!(frame::word())),
        // How things are: is there a list, and how many apps of which kind.
        "start" => with(|all| json!({ "apps": all.len(), "kinds": catalog::count(all) })),
        "some" => with(|all| {
            let find = |id: &&str| all.iter().find(|a| a.id == **id).map(catalog::card);
            json!(names(&args["ids"]).iter().filter_map(find).collect::<Vec<_>>())
        }),
        "search" => with(|all| {
            let found = catalog::search(all, text("text"), &liked);
            json!({ "all": found.len(), "apps": found.into_iter().take(60).map(catalog::card).collect::<Vec<_>>() })
        }),
        "kind" => with(|all| {
            let found = catalog::of_kind(all, text("kind"), &liked);
            let (from, most) = (args["from"].as_u64().unwrap_or(0) as usize, 60);
            json!({ "all": found.len(), "apps": found.into_iter().skip(from).take(most).map(catalog::card).collect::<Vec<_>>() })
        }),
        "app" => with(|all| all.iter().find(|a| a.id == text("id")).map(catalog::page))?.ok_or("It is not on Flathub any more.".into()),
        "cost" if afar::is(text("id")) => {
            let mut said = afar::cost(text("id")).unwrap_or_default();
            said["room"] = json!(room());
            Ok(said)
        }
        "cost" if makers::package(text("id")).is_some() => Ok(json!({ "load": "", "disk": "", "reach": null, "room": room() })),
        // Asked for on its own, because it needs the internet.
        "cost" if work::is_id(text("id")) => {
            let id = text("id");
            let said = work::ask(&["remote-info", "--user", "flathub", id])?;
            let reach = work::ask(&["remote-info", "--user", "--show-metadata", "flathub", id]).unwrap_or_default();
            Ok(json!({ "load": work::fact(&said, "Download"), "disk": work::fact(&said, "Installed"), "reach": reach, "room": room() }))
        }
        "installed" => installed(),
        "updates" => updates(),
        "add" => work::add(text("what"), text("id")).map(|()| Value::Null),
        "stop" => {
            work::stop(text("id"));
            Ok(Value::Null)
        }
        "jobs" => Ok(json!({ "busy": work::busy(), "jobs": work::jobs() })),
        "open" if own(text("id")).is_some() => Ok(json!(own(text("id")).is_some_and(|name| apps::run(&mut Command::new(name))))),
        "open" if afar::is(text("id")) => Ok(json!(afar::command(text("id")).is_some_and(|mut c| apps::run(&mut c)))),
        "open" if makers::package(text("id")).is_some() => Ok(json!(makers::command(text("id")).is_some_and(|mut c| apps::run(&mut c)))),
        "open" if work::is_id(text("id")) => Ok(json!(apps::run(&mut work::flatpak(&["run", "--user", text("id")])))),
        "link" if text("url").starts_with("https://") => Ok(json!(apps::run(Command::new("xdg-open").arg(text("url"))))),
        _ => Err(format!("{name}: unknown")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_complete() {
        for (from, bytes) in PAGE {
            for part in String::from_utf8_lossy(bytes).split("from './").skip(1) {
                let name = part.split('\'').next().unwrap_or_default();
                assert!(PAGE.iter().any(|p| p.0 == name), "{from} needs {name}");
            }
        }
    }

    #[test]
    fn only_does_what_it_knows() {
        assert!(call("nonsense", &Value::Null).is_err());
        assert!(call("link", &json!({ "url": "file:///etc/passwd" })).is_err());
        assert!(call("open", &json!({ "id": "--help" })).is_err());
        assert!(own("lwk.own.lwkvault") == Some("lwkvault") && own("lwk.own.bash").is_none() && own("lwkvault").is_none());
        // The page offers the same ones.
        let list = include_str!("../ui/lists.js");
        assert!(
            list.matches("['lwk.own.").count() == 8
                && list.split("['").filter_map(|p| p.split('\'').next()).all(|id| !id.starts_with("lwk.own.") || own(id).is_some())
        );
        assert!(call("cost", &json!({ "id": "../a.b.c" })).is_err());
        assert!(picture("../../a.b.c").is_none());
        assert!(room().is_some());
    }
}

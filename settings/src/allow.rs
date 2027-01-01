//! What each app from LwkStore may do. Flatpak puts every app in a box of its
//! own; this shows the holes in that box and closes them. The box itself is
//! Flatpak's work, and nothing here weakens it beyond what the app came with.

use crate::run;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

const NET: &str = "internet";
const SOUND: &str = "sound";
const DEVICES: &str = "devices";
const FILES: &str = "files";

/// The parts of `[Context]`, each with what is in it.
type Rights = BTreeMap<String, Vec<String>>;

/// Reads `[Context]` of a Flatpak file into `all`. A `!` takes something away again.
fn add(all: &mut Rights, text: &str) {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Context]";
        } else if let Some((key, list)) = line.split_once('=').filter(|_| inside) {
            let have = all.entry(key.trim().to_string()).or_default();
            for word in list.split(';').map(str::trim).filter(|w| !w.is_empty()) {
                if word == "!host:reset" {
                    have.clear();
                }
                let (name, gone) = word.strip_prefix('!').map_or((word, false), |w| (w, true));
                let place = |w: &str| w.split(':').next().unwrap_or(w).to_string();
                have.retain(|h| place(h) != place(name));
                if !gone {
                    have.push(name.to_string());
                }
            }
        }
    }
}

fn has(all: &Rights, key: &str, word: &str) -> bool {
    all.get(key).is_some_and(|l| l.iter().any(|w| w == word))
}

/// Folders with files of yours. What an app keeps for itself is not one.
fn files(all: &Rights) -> Vec<String> {
    const SYSTEM: [&str; 12] =
        ["xdg-run", "xdg-config", "xdg-data", "xdg-cache", "~/.", "/usr", "/etc", "/sys", "/dev", "/proc", "/run/dbus", "/run/udev"];
    let yours = |w: &&String| {
        let w = w.split(':').next().unwrap_or("");
        let other = ["host-os", "host-etc", "/tmp", "/var/tmp"].contains(&w) || w.starts_with("/var/lib/flatpak");
        !other && !SYSTEM.iter().any(|p| w.starts_with(p))
    };
    all.get("filesystems").into_iter().flatten().filter(yours).cloned().collect()
}

/// For people: which files these are.
fn told(list: &[String]) -> String {
    let name = |w: &String| {
        let (place, mode) = w.split_once(':').unwrap_or((w, ""));
        let place = match place {
            "host" | "home" | "~" => "all your files".to_string(),
            "xdg-download" => "Downloads".into(),
            "xdg-documents" => "Documents".into(),
            "xdg-pictures" => "Pictures".into(),
            "xdg-music" => "Music".into(),
            "xdg-videos" => "Videos".into(),
            "xdg-desktop" => "Desktop".into(),
            "xdg-public-share" => "Public".into(),
            "xdg-templates" => "Templates".into(),
            "/media" | "/run/media" | "/mnt" => "sticks and disks".into(),
            other => other.trim_start_matches("~/").trim_start_matches("xdg-").to_string(),
        };
        if mode == "ro" { format!("{place} (only reading)") } else { place }
    };
    let mut all: Vec<String> = Vec::new();
    for one in list.iter().map(name) {
        if !all.contains(&one) {
            all.push(one);
        }
    }
    if all.iter().any(|a| a == "all your files") {
        return "all your files".into();
    }
    all.join(", ")
}

struct Homes {
    mine: PathBuf,
    shared: PathBuf,
}

fn homes() -> Homes {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let data = env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    Homes { mine: data.join("flatpak"), shared: PathBuf::from("/var/lib/flatpak") }
}

/// What the app came with, and what it may do now.
fn rights(at: &Homes, id: &str) -> Option<(Rights, Rights)> {
    let read = |p: PathBuf| fs::read_to_string(p).unwrap_or_default();
    let about =
        [&at.mine, &at.shared].iter().find_map(|d| fs::read_to_string(d.join("app").join(id).join("current/active/metadata")).ok())?;
    let mut came = Rights::new();
    add(&mut came, &about);
    let mut now = came.clone();
    for dir in [&at.shared, &at.mine] {
        for file in ["global", id] {
            add(&mut now, &read(dir.join("overrides").join(file)));
        }
    }
    Some((came, now))
}

fn one(at: &Homes, id: &str, name: &str) -> Option<Value> {
    let (came, now) = rights(at, id)?;
    let mut may = Vec::new();
    let mut put = |what: &str, had: bool, on: bool, more: String| {
        if had {
            may.push(json!({ "what": what, "on": on, "more": more }));
        }
    };
    put(NET, has(&came, "shared", "network"), has(&now, "shared", "network"), String::new());
    put(SOUND, has(&came, "sockets", "pulseaudio"), has(&now, "sockets", "pulseaudio"), String::new());
    put(DEVICES, has(&came, "devices", "all"), has(&now, "devices", "all"), String::new());
    let (had, left) = (files(&came), files(&now));
    put(FILES, !had.is_empty(), !left.is_empty(), told(&had));
    Some(json!({ "id": id, "name": name, "may": may }))
}

pub fn state() -> Value {
    let at = homes();
    let list = run(Command::new("flatpak").args(["list", "--app", "--columns=application,name"])).unwrap_or_default();
    let mut apps: Vec<(String, String)> = list
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(id, _)| good(id))
        .map(|(id, name)| (id.to_string(), name.trim().to_string()))
        .collect();
    apps.sort_by_key(|(_, name)| name.to_lowercase());
    apps.dedup();
    // These come as packages of Debian and run without a box.
    let open: Vec<&str> = [
        ("/usr/bin/opera-gx", "Opera GX"),
        ("/usr/bin/opera-gx-stable", "Opera GX"),
        ("/usr/bin/claude-desktop", "Claude"),
        ("/usr/bin/code", "Visual Studio Code"),
    ]
    .iter()
    .filter(|(file, _)| PathBuf::from(file).exists())
    .map(|(_, name)| *name)
    .collect();
    let mut names = open.clone();
    names.dedup();
    json!({ "apps": apps.iter().filter_map(|(id, name)| one(&at, id, name)).collect::<Vec<_>>(), "open": names })
}

/// An id of Flatpak, and nothing that could be read as an option or a folder.
fn good(id: &str) -> bool {
    id.contains('.')
        && !id.contains("..")
        && !id.starts_with(['-', '.'])
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// What to tell `flatpak override`.
fn words(came: &Rights, what: &str, on: bool) -> Option<Vec<String>> {
    Some(match (what, on) {
        (NET, true) => vec!["--share=network".into()],
        (NET, false) => vec!["--unshare=network".into()],
        (SOUND, true) => vec!["--socket=pulseaudio".into()],
        (SOUND, false) => vec!["--nosocket=pulseaudio".into()],
        (DEVICES, true) => vec!["--device=all".into()],
        // Without the camera, but it can still draw with the graphics card.
        (DEVICES, false) => vec!["--nodevice=all".into(), "--device=dri".into()],
        (FILES, _) => files(came)
            .iter()
            .map(|f| if on { format!("--filesystem={f}") } else { format!("--nofilesystem={}", f.split(':').next().unwrap_or(f)) })
            .collect(),
        _ => return None,
    })
}

pub fn set(id: &str, what: &str, on: bool) -> Result<(), String> {
    if !good(id) {
        return Err("no such app".into());
    }
    let (came, _) = rights(&homes(), id).ok_or("This app is not here any more.")?;
    let words = words(&came, what, on).filter(|w| !w.is_empty()).ok_or("no such thing")?;
    run(Command::new("flatpak").args(["override", "--user"]).args(words).arg(id))?;
    // Some ask for the camera through the desktop instead, and the answer is remembered there.
    if what == DEVICES {
        let (verb, end): (&str, &[&str]) = if on { ("permission-remove", &[]) } else { ("permission-set", &["no"]) };
        let _ = run(Command::new("flatpak").args([verb, "devices", "camera", id]).args(end));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "[Application]\nname=org.moon.Player\n[Context]\nshared=network;ipc;\nsockets=x11;wayland;pulseaudio;\ndevices=all;\nfilesystems=xdg-music;xdg-download:ro;xdg-run/pipewire-0;~/.cache/x:create;\n[Session Bus Policy]\nshared=nothing\n";

    fn read(texts: &[&str]) -> Rights {
        let mut all = Rights::new();
        texts.iter().for_each(|t| add(&mut all, t));
        all
    }

    #[test]
    fn what_was_taken_away_is_gone() {
        let came = read(&[APP]);
        assert!(has(&came, "shared", "network") && has(&came, "sockets", "pulseaudio") && has(&came, "devices", "all"));
        assert!(!has(&came, "shared", "nothing"));
        assert_eq!(told(&files(&came)), "Music, Downloads (only reading)");
        let now = read(&[APP, "[Context]\nshared=!network;\ndevices=!all;dri;\nfilesystems=!xdg-music;!xdg-download;\n"]);
        assert!(!has(&now, "shared", "network") && has(&now, "shared", "ipc") && has(&now, "sockets", "pulseaudio"));
        assert!(!has(&now, "devices", "all") && has(&now, "devices", "dri"));
        assert!(files(&now).is_empty() && !now["filesystems"].is_empty());
        let back = read(&[APP, "[Context]\nshared=!network;\n", "[Context]\nshared=network;\n"]);
        assert!(has(&back, "shared", "network"));
        assert!(files(&read(&[APP, "[Context]\nfilesystems=!host:reset;\n"])).is_empty());
    }

    #[test]
    fn files_for_people() {
        let all = |list: &str| told(&files(&read(&[&format!("[Context]\nfilesystems={list}\n")])));
        assert_eq!(all("host:ro;xdg-download;/media;"), "all your files (only reading), Downloads, sticks and disks");
        assert_eq!(all("home;xdg-download;"), "all your files");
        assert_eq!(all("~/Games;/run/media;/mnt;"), "Games, sticks and disks");
        assert_eq!(all("xdg-config/kdeglobals:ro;xdg-run/discord-ipc-0;/sys/block;~/.steam;"), "");
    }

    #[test]
    fn only_what_it_came_with_can_be_given_back() {
        let came = read(&[APP]);
        assert_eq!(words(&came, FILES, false).unwrap(), ["--nofilesystem=xdg-music", "--nofilesystem=xdg-download"]);
        assert_eq!(words(&came, FILES, true).unwrap(), ["--filesystem=xdg-music", "--filesystem=xdg-download:ro"]);
        assert_eq!(words(&came, DEVICES, false).unwrap(), ["--nodevice=all", "--device=dri"]);
        assert!(words(&came, "anything", true).is_none());
        assert!(words(&Rights::new(), FILES, true).unwrap().is_empty());
        assert!(good("com.discordapp.Discord") && good("org.x.a-b_c"));
        assert!(!good("--user") && !good("../../etc") && !good("nothing") && !good("a.b;c") && !good(".a.b"));
    }
}

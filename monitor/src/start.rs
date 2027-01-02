//! What opens by itself after you log in. Apps put themselves there, and so
//! can you. A switch never deletes anything, it only says "not now".

use crate::apps::{self, App};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn yours() -> Option<PathBuf> {
    Some(crate::config()?.join("autostart"))
}

struct Starter {
    text: String,
    /// It is in your own folder, not only the system's.
    yours: bool,
}

/// Yours count more than those of the system with the same name.
fn found(system: &Path, yours: &Path) -> BTreeMap<String, Starter> {
    let mut all = BTreeMap::new();
    for (folder, own) in [(system, false), (yours, true)] {
        for path in fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()) {
            let id = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".desktop")).map(str::to_string);
            if let (Some(id), Ok(text)) = (id, fs::read_to_string(&path)) {
                all.insert(id, Starter { text, yours: own });
            }
        }
    }
    all
}

fn all() -> BTreeMap<String, Starter> {
    found(Path::new("/etc/xdg/autostart"), &yours().unwrap_or_default())
}

/// One value of the main part.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let inside = text.lines().skip_while(|l| l.trim() != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('['));
    inside.filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim())
}

/// "Hidden" is the word for off. Some apps use their own.
fn on(text: &str) -> bool {
    value(text, "Hidden") != Some("true") && value(text, "X-GNOME-Autostart-enabled") != Some("false")
}

fn switched(text: &str, on: bool) -> String {
    let mut out = String::new();
    let mut inside = false;
    for l in text.lines() {
        let key = l.split('=').next().unwrap_or("").trim();
        if inside && ["Hidden", "X-GNOME-Autostart-enabled"].contains(&key) {
            continue;
        }
        out.push_str(l);
        out.push('\n');
        if l.starts_with('[') {
            inside = l.trim() == "[Desktop Entry]";
            if inside && !on {
                out.push_str("Hidden=true\n");
            }
        }
    }
    out
}

fn app(id: &str, s: &Starter) -> Option<App> {
    apps::starter(id, &switched(&s.text, true))
}

pub fn list() -> Value {
    let (there, installed) = (all(), apps::installed());
    let mut starts = Vec::new();
    for (id, s) in &there {
        // One that is not made for this desktop would never start.
        let Some(a) = app(id, s) else { continue };
        let known = installed.iter().find(|i| i.id == *id || i.exec.first() == a.exec.first());
        // Parts of the system that nobody should switch off, and what LwkOS starts in its own way.
        let part = value(&s.text, "NoDisplay") == Some("true") && known.is_none();
        if part || (!s.yours && value(&s.text, "Hidden") == Some("true")) {
            continue;
        }
        starts.push(json!({
            "id": id, "name": known.map_or(&a.name, |k| &k.name), "app": known.map(|k| &k.id), "on": on(&s.text), "yours": s.yours,
            "command": a.exec.join(" "),
        }));
    }
    let free = |a: &&App| !there.contains_key(&a.id) && !starts.iter().any(|s| s["app"] == a.id.as_str());
    let more: Vec<Value> = installed.iter().filter(free).map(|a| json!({ "id": a.id, "name": a.name, "app": a.id })).collect();
    json!({ "starts": starts, "more": more })
}

pub fn set(id: &str, on: bool) -> Result<(), String> {
    if id.is_empty() || id.contains(['/', '\0']) || id.starts_with('.') {
        return Err("failed".into());
    }
    let text = match all().remove(id) {
        Some(s) => s.text,
        None => {
            let file = |d: PathBuf| fs::read_to_string(d.join("applications").join(format!("{id}.desktop"))).ok();
            apps::data().into_iter().find_map(file).ok_or("gone")?
        }
    };
    let folder = yours().ok_or("failed")?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let (to, new) = (folder.join(format!("{id}.desktop")), folder.join(format!(".{id}.new")));
    fs::write(&new, switched(&text, on)).and_then(|()| fs::rename(new, to)).map_err(|e| e.to_string())
}

/// Opens all that is switched on.
pub fn everything() {
    for (id, s) in all().iter().filter(|(_, s)| on(&s.text)) {
        if let Some(a) = app(id, s) {
            println!("lwkmonitor: {id} starts by itself: {}", a.start());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str =
        "[Desktop Entry]\nType=Application\nName=Chat\nExec=sh -c true\nX-GNOME-Autostart-enabled=false\n[Desktop Action x]\nHidden=true\n";

    #[test]
    fn switches_on_and_off() {
        assert!(!on(TEXT));
        let yes = switched(TEXT, true);
        assert!(on(&yes) && yes.contains("[Desktop Action x]\nHidden=true"));
        let no = switched(&yes, false);
        assert!(!on(&no) && no.starts_with("[Desktop Entry]\nHidden=true\nType"));
        assert_eq!(switched(&no, true), yes);
        assert_eq!(value(TEXT, "Name"), Some("Chat"));
    }

    #[test]
    fn yours_come_first() {
        let base = std::env::temp_dir().join(format!("lwk-start-{}", std::process::id()));
        let (a, b) = (base.join("system"), base.join("yours"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("chat.desktop"), switched(TEXT, true)).unwrap();
        fs::write(a.join("other.desktop"), TEXT).unwrap();
        fs::write(a.join("notes.txt"), "no").unwrap();
        fs::write(b.join("chat.desktop"), switched(TEXT, false)).unwrap();
        let all = found(&a, &b);
        assert_eq!(all.keys().collect::<Vec<_>>(), ["chat", "other"]);
        assert!(all["chat"].yours && !on(&all["chat"].text));
        assert_eq!(app("chat", &all["chat"]).unwrap().name, "Chat");
        fs::remove_dir_all(base).unwrap();
        assert!(set("../evil", true).is_err());
    }
}

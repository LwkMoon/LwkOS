//! Files to and from others in the same Wi-Fi. The talking is done by hand/near.py.

use crate::jobs::home;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

const HAND: &str = "/usr/libexec/lwk-near";

fn command(words: &[&str]) -> Command {
    let mut c = Command::new(HAND);
    c.args(words).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    c
}

// ---- Taking, in the worker ---------------------------------------------------------------

static DOOR: Mutex<Option<(PathBuf, Child)>> = Mutex::new(None);

/// Holds the door open while the switch is on, and closes it when it is off.
pub fn mind(on: bool, folder: &Path) {
    let mut door = DOOR.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, child)) = door.as_mut() {
        let gone = child.try_wait().is_ok_and(|e| e.is_some());
        if on && !gone && at == folder {
            return;
        }
        if !gone {
            // With a word, so that it can clean up.
            let _ = Command::new("kill").arg(child.id().to_string()).status();
            let _ = child.wait();
        }
        *door = None;
    }
    if on {
        *door = command(&["wait"]).arg(folder).stdout(Stdio::null()).spawn().ok().map(|c| (folder.to_path_buf(), c));
    }
}

// ---- Giving, in the window -----------------------------------------------------------------

struct Hand {
    id: u64,
    name: String,
    files: usize,
    state: String,
    percent: f64,
    why: String,
    pid: u32,
}

static HANDS: Mutex<Vec<Hand>> = Mutex::new(Vec::new());

fn hands() -> MutexGuard<'static, Vec<Hand>> {
    HANDS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn busy() -> bool {
    hands().iter().any(|h| matches!(h.state.as_str(), "asks" | "sends"))
}

/// What another window of ours was asked to send.
fn note() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from).join("lwkget-send.json")
}

/// From the command line. The window finds it there.
pub fn hand_over(files: &[String]) -> Result<(), String> {
    let all: Vec<PathBuf> = files.iter().filter_map(|f| std::path::absolute(f).ok()).collect();
    if let Some(bad) = all.iter().find(|f| !f.is_file()) {
        return Err(format!("{} is not a file.", bad.display()));
    }
    std::fs::write(note(), json!(all).to_string()).map_err(|e| e.to_string())
}

fn facts(files: impl Iterator<Item = PathBuf>) -> Value {
    let one = |f: PathBuf| {
        let size = std::fs::metadata(&f).ok().filter(|m| m.is_file())?.len();
        Some(json!({ "file": f, "name": f.file_name()?.to_string_lossy(), "size": size }))
    };
    files.filter_map(one).collect()
}

pub fn call(name: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match name {
        "handed" => {
            let said = std::fs::read_to_string(note()).ok().and_then(|t| serde_json::from_str::<Vec<PathBuf>>(&t).ok());
            let _ = std::fs::remove_file(note());
            Ok(said.map_or(Value::Null, |f| facts(f.into_iter())))
        }
        "dropped" => Ok(facts(crate::frame::dropped().into_iter())),
        "files" => Ok(facts(crate::pick_files().into_iter())),
        "around" => around(),
        "hand" => hand(args),
        "hands" => Ok(hands()
            .iter()
            .map(|h| json!({ "id": h.id, "name": h.name, "files": h.files, "state": h.state, "percent": h.percent, "why": h.why }))
            .collect()),
        "letgo" => {
            let pid = hands().iter_mut().find(|h| json!(h.id) == args["id"]).map(|h| {
                h.state = "failed".into();
                h.why = "Stopped.".into();
                h.pid
            });
            if let Some(pid) = pid {
                let _ = Command::new("kill").arg(pid.to_string()).status();
            }
            Ok(json!(true))
        }
        _ => return None,
    })
}

fn around() -> Result<Value, String> {
    let out = command(&["look"]).output().map_err(|e| e.to_string())?;
    let all: Vec<Value> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    match all.iter().find_map(|v| v["why"].as_str()) {
        Some(why) => Err(why.into()),
        None => Ok(json!(all)),
    }
}

/// An address and nothing else, like 192.168.1.20 or 192.168.1.20:53317.
fn typed(text: &str) -> Option<(String, u16)> {
    let (at, port) = text.trim().split_once(':').unwrap_or((text.trim(), "53317"));
    Some((at.parse::<std::net::Ipv4Addr>().ok()?.to_string(), port.parse().ok()?))
}

fn hand(args: &Value) -> Result<Value, String> {
    let to = &args["to"];
    let text = |key: &str| to[key].as_str().unwrap_or("");
    let port = to["port"].as_u64().unwrap_or(53317);
    let (address, port) = typed(&format!("{}:{port}", text("address"))).ok_or("That is not an address. It looks like 192.168.1.20.")?;
    let safe = if text("safe") == "http" { "http" } else { "https" };
    let mark = Some(text("mark")).filter(|m| m.len() == 64 && m.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or("-");
    let files: Vec<&str> =
        args["files"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|f| Path::new(f).is_absolute()).collect();
    if files.is_empty() {
        return Err("Pick a file first.".into());
    }
    let mut c = command(&["send", &address, &port.to_string(), safe, mark]);
    let mut child = c.args(&files).current_dir(home()).spawn().map_err(|e| e.to_string())?;
    let out = child.stdout.take();
    let id = {
        let mut all = hands();
        let id = all.iter().map(|h| h.id).max().unwrap_or(0) + 1;
        let name = if text("name").is_empty() { address } else { text("name").into() };
        all.push(Hand { id, name, files: files.len(), state: "asks".into(), percent: 0.0, why: String::new(), pid: child.id() });
        id
    };
    std::thread::spawn(move || {
        for line in out.into_iter().flat_map(|o| BufReader::new(o).lines().map_while(Result::ok)) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(h) = hands().iter_mut().find(|h| h.id == id && h.why.is_empty()) {
                h.state = v["state"].as_str().unwrap_or("sends").into();
                h.percent = v["percent"].as_f64().unwrap_or(h.percent);
                h.why = v["why"].as_str().unwrap_or("").into();
            }
        }
        let good = child.wait().is_ok_and(|s| s.success());
        if let Some(h) = hands().iter_mut().find(|h| h.id == id && matches!(h.state.as_str(), "asks" | "sends")) {
            h.state = if good { "done" } else { "failed" }.into();
            if !good {
                h.why = "It did not work.".into();
            }
        }
    });
    Ok(json!(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_are_addresses() {
        assert_eq!(typed(" 192.168.1.20 "), Some(("192.168.1.20".into(), 53317)));
        assert_eq!(typed("10.0.0.2:99"), Some(("10.0.0.2".into(), 99)));
        for bad in ["", "moon", "1.2.3", "1.2.3.4:x", "-h", "1.2.3.4 5"] {
            assert_eq!(typed(bad), None, "{bad}");
        }
        assert!(hand(&json!({ "to": { "address": "1.2.3.4" }, "files": ["relative"] })).is_err());
    }
}

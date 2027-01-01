//! How he hears about your Claude Code sessions, if you want him to.
//!
//! Claude Code runs `lwkbuddy hook` when something happens. That tiny run
//! passes it on to the buddy on the screen over a socket only this user can
//! open, and leaves. Without him it leaves straight away, so Claude Code never
//! waits for him.

use crate::brain::{clip, number};
use crate::pc::write_whole;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{fs, thread};

const MOST: u64 = 16 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(590);
/// Letters of a request that fit on a card.
const SHOWN: usize = 6000;
const ME: &str = "/usr/bin/lwkbuddy";
const QUIET: [&str; 7] = ["SessionStart", "UserPromptSubmit", "Notification", "Stop", "StopFailure", "Interrupt", "SessionEnd"];

/// He is on the screen, and not behind a film.
pub static SEEN: AtomicBool = AtomicBool::new(false);

type Waiting = HashMap<u64, Sender<Option<bool>>>;

/// Cards that nobody has answered yet.
static DESK: LazyLock<Mutex<Waiting>> = LazyLock::new(Mutex::default);

/// Does another Claude Code wait for a yes?
pub fn asking() -> bool {
    !desk().is_empty()
}

fn desk() -> MutexGuard<'static, Waiting> {
    DESK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn socket() -> PathBuf {
    crate::senses::runtime().join("lwkbuddy-work.sock")
}

// ---- The short side, run by Claude Code ----------------------------------------

pub fn hook(asking: bool) {
    let _ = pass_on(asking);
}

fn pass_on(asking: bool) -> Option<()> {
    // His own chats are not your work.
    if std::env::var_os("LWKBUDDY_CHAT").is_some() {
        return None;
    }
    let mut body = Vec::new();
    std::io::stdin().take(MOST).read_to_end(&mut body).ok()?;
    let mut to = UnixStream::connect(socket()).ok()?;
    let _ = to.set_write_timeout(Some(Duration::from_secs(2)));
    // How much is coming, so that he can tell a hang-up from the end.
    to.write_all(&(body.len() as u32).to_le_bytes()).ok()?;
    to.write_all(&body).ok()?;
    if asking {
        let mut reply = String::new();
        to.read_to_string(&mut reply).ok()?;
        print!("{reply}");
        std::io::stdout().flush().ok()?;
    }
    Some(())
}

// ---- The side that listens -----------------------------------------------------

pub fn listen() {
    let path = socket();
    let _ = fs::remove_file(&path);
    match UnixListener::bind(&path) {
        Ok(all) => drop(thread::spawn(move || {
            for stream in all.incoming().flatten() {
                thread::spawn(move || receive(stream));
            }
        })),
        Err(e) => eprintln!("lwkbuddy: cannot hear about work: {e}"),
    }
}

fn receive(mut stream: UnixStream) -> Option<()> {
    stream.set_read_timeout(Some(Duration::from_secs(4))).ok()?;
    let mut size = [0; 4];
    stream.read_exact(&mut size).ok()?;
    let size = u64::from(u32::from_le_bytes(size));
    if size > MOST {
        return None;
    }
    let mut body = vec![0; size as usize];
    stream.read_exact(&mut body).ok()?;
    let v: Value = serde_json::from_slice(&body).ok()?;
    let mut news = understand(&v);

    // Questions and plans need more than a yes or a no. What is too long to be shown in full, or
    // comes while he can't be seen, is also left to Claude Code itself.
    let tool = v["tool_name"].as_str().unwrap_or("");
    let (detail, whole) = describe(tool, &v["tool_input"]);
    let asks = news["event"] == "PermissionRequest";
    if !asks || matches!(tool, "AskUserQuestion" | "ExitPlanMode") || !whole || !SEEN.load(Ordering::Relaxed) {
        if asks {
            news["kind"] = json!("question");
        }
        crate::tell_later("work", news);
        return Some(());
    }

    let (send, answer) = channel();
    let id = number();
    desk().insert(id, send);
    news["ask"] = json!({ "id": id, "tool": tool, "detail": detail });
    crate::tell_later("work", news);

    let _ = stream.set_nonblocking(true);
    let since = Instant::now();
    let decided = loop {
        match answer.recv_timeout(Duration::from_millis(250)) {
            Ok(choice) => break choice,
            Err(RecvTimeoutError::Disconnected) => break None,
            Err(RecvTimeoutError::Timeout) => {
                // Answered in Claude Code instead, so the other end hung up.
                let gone = match stream.read(&mut [0; 1]) {
                    Ok(n) => n == 0,
                    Err(e) => e.kind() != ErrorKind::WouldBlock,
                };
                if gone || since.elapsed() > PATIENCE {
                    break None;
                }
            }
        }
    };
    desk().remove(&id);
    crate::tell_later("work-answered", json!(id));
    let _ = stream.set_nonblocking(false);
    if let Some(yes) = decided {
        let decision =
            if yes { json!({ "behavior": "allow" }) } else { json!({ "behavior": "deny", "message": "The user said no to this." }) };
        let out = json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } });
        stream.write_all(out.to_string().as_bytes()).ok()?;
    }
    let _ = stream.shutdown(Shutdown::Both);
    Some(())
}

fn understand(v: &Value) -> Value {
    let text = |k: &str| v[k].as_str().unwrap_or("");
    let project = Path::new(text("cwd")).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let message = v["last_assistant_message"].as_str().map_or_else(|| clip(text("message"), 400), |m| clip(m, 1200));
    let running = |t: &Value| matches!(t["status"].as_str(), Some("running" | "pending"));
    json!({
        "event": text("hook_event_name"),
        "session": text("session_id"),
        "project": project,
        "folder": text("cwd"),
        // What kind of notice it is, or why it failed.
        "kind": v["error"].as_str().unwrap_or(text("notification_type")),
        "message": message,
        // Something still runs behind it, so "finished" is not really finished.
        "busy": v["background_tasks"].as_array().is_some_and(|t| t.iter().any(running)),
        "ask": null,
    })
}

/// Exactly what is asked for, and whether that is all of it.
pub fn describe(tool: &str, input: &Value) -> (String, bool) {
    let get = |k: &str| input[k].as_str();
    let cut = |s: &str, max: usize| (clip(s, max).to_string(), s.chars().count() <= max);
    match (tool, get("command"), get("file_path")) {
        ("Bash", Some(command), _) => cut(command, SHOWN),
        ("Write", _, Some(path)) => (format!("{path}\n({} lines)", get("content").map_or(0, |c| c.lines().count())), true),
        ("Read", _, Some(path)) => (path.into(), true),
        ("Edit", _, Some(path)) => {
            let (old, a) = cut(get("old_string").unwrap_or(""), SHOWN / 2);
            let (new, b) = cut(get("new_string").unwrap_or(""), SHOWN / 2);
            (format!("{path}\n\nreplace:\n{old}\n\nwith:\n{new}"), a && b)
        }
        _ => cut(&serde_json::to_string_pretty(input).unwrap_or_default(), SHOWN),
    }
}

/// Yes, no, or nothing, which hands the question back to Claude Code.
pub fn answer(id: u64, allow: Option<bool>) {
    if let Some(to) = desk().remove(&id) {
        let _ = to.send(allow);
    }
}

// ---- Turning it on and off -------------------------------------------------------

fn settings_file() -> PathBuf {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".claude");
    std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(home, PathBuf::from).join("settings.json")
}

fn settings(path: &Path) -> Result<Value, String> {
    match fs::read_to_string(path) {
        Ok(s) if s.trim().is_empty() => Ok(json!({})),
        Ok(s) => serde_json::from_str(&s).map_err(|_| "settings.json could not be read".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}

fn is_ours(hook: &Value) -> bool {
    hook["command"].as_str().is_some_and(|c| c.contains("lwkbuddy\" hook"))
}

pub fn watching() -> bool {
    let has = |v: Value| {
        let groups = v["hooks"]["PermissionRequest"].as_array().cloned().unwrap_or_default();
        groups.iter().any(|g| g["hooks"].as_array().is_some_and(|h| h.iter().any(is_ours)))
    };
    settings(&settings_file()).is_ok_and(has)
}

/// Only ever changed by you, from his menu. The file as it was stays beside it.
pub fn watch(on: bool) -> Result<(), String> {
    let path = settings_file();
    let now = settings(&path)?;
    let next = rewrite(now.clone(), on)?;
    if next == now {
        return Ok(());
    }
    if path.exists() {
        fs::copy(&path, path.with_extension("json.lwkbuddy-backup")).map_err(|e| e.to_string())?;
    }
    write_whole(&path, (serde_json::to_string_pretty(&next).unwrap_or_default() + "\n").as_bytes())
}

/// The same settings without his hooks and, if he is on, with them put back in.
/// All others stay exactly as they were.
fn rewrite(mut settings: Value, on: bool) -> Result<Value, String> {
    let root = settings.as_object_mut().ok_or("settings.json is not an object")?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or("the hooks setting has an unexpected shape")?;
    for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
        groups.retain_mut(|g| {
            let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let before = list.len();
            list.retain(|h| !is_ours(h));
            before == list.len() || !list.is_empty()
        });
    }
    hooks.retain(|_, g| g.as_array().is_none_or(|a| !a.is_empty()));
    if on {
        let mut add = |event: &str, hook: Value| {
            if let Some(list) = hooks.entry(event).or_insert_with(|| json!([])).as_array_mut() {
                list.push(json!({ "hooks": [hook] }));
            }
        };
        for event in QUIET {
            add(event, json!({ "type": "command", "command": format!("\"{ME}\" hook"), "async": true, "timeout": 10 }));
        }
        add("PermissionRequest", json!({ "type": "command", "command": format!("\"{ME}\" hook ask"), "timeout": 600 }));
    }
    if hooks.is_empty() {
        root.shift_remove("hooks");
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn existing() -> Value {
        json!({ "theme": "dark", "hooks": {
            "Stop": [{ "hooks": [{ "type": "command", "command": "other hook" }] }],
            "Notification": [{ "matcher": "", "hooks": [{ "type": "command", "command": "other hook" }] }]
        }, "model": "opus" })
    }

    #[test]
    fn other_hooks_stay_and_off_gives_the_old_file_back() {
        let on = rewrite(existing(), true).unwrap();
        assert_eq!(on["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(on["hooks"]["Stop"][0], existing()["hooks"]["Stop"][0]);
        assert_eq!(rewrite(on.clone(), true).unwrap(), on);
        assert_eq!(rewrite(on, false).unwrap(), existing());
        assert_eq!(rewrite(json!({}), false).unwrap(), json!({}));
    }

    #[test]
    fn odd_settings_are_refused_and_not_overwritten() {
        assert!(rewrite(json!([]), true).is_err() && rewrite(json!({ "hooks": "nope" }), true).is_err());
    }

    #[test]
    fn long_requests_are_not_called_whole() {
        assert_eq!(describe("Bash", &json!({ "command": "ls" })), ("ls".into(), true));
        assert!(!describe("Bash", &json!({ "command": "a".repeat(9000) })).1);
        assert!(!describe("Other", &json!({ "q": "\u{e9}".repeat(9000) })).1);
    }

    #[test]
    fn tells_what_happened() {
        let v = json!({ "hook_event_name": "Stop", "cwd": "/home/a/LwkDock", "last_assistant_message": "Done", "background_tasks": [{ "status": "running" }] });
        let n = understand(&v);
        assert_eq!((n["project"].as_str(), n["message"].as_str(), n["busy"].as_bool()), (Some("LwkDock"), Some("Done"), Some(true)));
    }
}

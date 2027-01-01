//! Google Drive as a folder in your home. rclone does the work, and you sign in
//! with Google itself: the password never comes here. Google wants a key for
//! every program that asks for files, and the shared one of rclone is going
//! away, so you make your own. It is free.

use crate::run;
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{env, fs, thread};

const UNIT: &str = "lwk-drive.service";
pub const NAME: &str = "Google Drive";

/// Signing in, which waits for the browser.
#[derive(Default)]
struct Door {
    child: Option<Child>,
    link: Option<String>,
    problem: String,
}

static DOOR: Mutex<Door> = Mutex::new(Door { child: None, link: None, problem: String::new() });

fn door() -> MutexGuard<'static, Door> {
    DOOR.lock().unwrap_or_else(PoisonError::into_inner)
}

fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default())
}

fn folder(key: &str, or: &str) -> PathBuf {
    env::var_os(key).filter(|d| !d.is_empty()).map_or_else(|| home().join(or), PathBuf::from).join("lwkos")
}

fn book() -> PathBuf {
    folder("XDG_CONFIG_HOME", ".config").join("drive.conf")
}

/// One line of the file that rclone reads.
fn of(text: &str, key: &str) -> String {
    let line = text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key);
    line.map_or(String::new(), |(_, v)| v.trim().to_string())
}

fn on() -> bool {
    run(Command::new("systemctl").args(["--user", "is-enabled", UNIT])).is_ok()
}

fn mounted() -> bool {
    let at = home().join(NAME).display().to_string().replace(' ', "\\040");
    fs::read_to_string("/proc/self/mounts").unwrap_or_default().lines().any(|l| l.split(' ').nth(1) == Some(&at))
}

/// Files that Google does not have yet.
fn on_their_way(dir: &Path) -> usize {
    let all = fs::read_dir(dir).into_iter().flatten().flatten();
    all.map(|e| {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            on_their_way(&path)
        } else {
            usize::from(fs::read_to_string(path).is_ok_and(|t| t.replace(char::is_whitespace, "").contains("\"Dirty\":true")))
        }
    })
    .sum()
}

fn cache() -> PathBuf {
    folder("XDG_CACHE_HOME", ".cache").join("drive")
}

pub fn state() -> Value {
    let text = fs::read_to_string(book()).unwrap_or_default();
    let (kind, known) = (of(&text, "type"), !of(&text, "token").is_empty());
    let here = mounted();
    let room = || {
        let out = run(Command::new("df").args(["--output=size,avail", "-B1"]).arg(home().join(NAME))).ok()?;
        let mut n = out.lines().nth(1)?.split_whitespace().filter_map(|w| w.parse::<u64>().ok());
        Some((n.next()?, n.next()?))
    };
    let (size, free) = if here { room().unwrap_or((0, 0)) } else { (0, 0) };
    let browser = run(Command::new("xdg-settings").args(["get", "default-web-browser"])).is_ok_and(|b| !b.is_empty());
    let d = door();
    json!({
        "key": !of(&text, "client_id").is_empty(),
        // Another kind than Google's was written there by hand, and needs no signing in.
        "known": known || !(kind.is_empty() || kind == "drive"),
        "on": on(),
        "here": here,
        "size": size,
        "free": free,
        "way": on_their_way(&cache().join("vfsMeta")),
        "signing": d.child.is_some(),
        "link": d.link,
        "problem": d.problem,
        "browser": browser,
    })
}

/// What Google shows when the key is made.
fn good(id: &str, secret: &str) -> Result<(), String> {
    let plain = |t: &str| !t.is_empty() && t.len() < 300 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    if !plain(id) || !id.ends_with(".apps.googleusercontent.com") {
        return Err("The client ID ends with .apps.googleusercontent.com. Copy it from the page of Google.".into());
    }
    if !plain(secret) {
        return Err("The client secret is missing. It is on the same page of Google, below the ID.".into());
    }
    Ok(())
}

fn write(id: &str, secret: &str) -> Result<(), String> {
    let file = book();
    let bad = |e: std::io::Error| e.to_string();
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(bad)?;
    }
    let _ = fs::remove_file(&file);
    let mut f = fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&file).map_err(bad)?;
    write!(f, "[drive]\ntype = drive\nclient_id = {id}\nclient_secret = {secret}\nscope = drive\n").map_err(bad)
}

/// Opens the page of Google and waits until you have said yes there.
fn sign_in() -> Result<(), String> {
    let mut d = door();
    if d.child.is_some() {
        return Ok(());
    }
    // Everything it asks has a good answer already, except who you are.
    let mut child = Command::new("rclone")
        .arg("--config")
        .arg(book())
        .args(["config", "update", "drive", "scope", "drive"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let said = child.stderr.take();
    *d = Door { child: Some(child), link: None, problem: String::new() };
    drop(d);
    thread::spawn(move || {
        let mut last = String::new();
        for line in said.into_iter().flat_map(|s| BufReader::new(s).lines().map_while(Result::ok)) {
            if let Some(link) = link(&line) {
                door().link = Some(link);
            } else if let Some((_, why)) = line.split_once(": ").filter(|_| line.contains("Failed") || line.contains("rror")) {
                last = why.to_string();
            }
        }
        // Gone already if somebody stopped it.
        let Some(mut child) = door().child.take() else { return };
        let well = child.wait().is_ok_and(|s| s.success());
        door().link = None;
        if well && !of(&fs::read_to_string(book()).unwrap_or_default(), "token").is_empty() {
            if let Err(e) = turn(true) {
                door().problem = e;
            }
        } else {
            door().problem = if last.is_empty() { "Google did not say yes.".into() } else { last };
        }
    });
    Ok(())
}

fn link(line: &str) -> Option<String> {
    let at = line.find("http://127.0.0.1:")?;
    line[at..].split_whitespace().next().map(String::from)
}

fn stop() {
    let mut d = door();
    if let Some(mut child) = d.child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    *d = Door::default();
}

fn turn(on: bool) -> Result<(), String> {
    // Without the internet it is not there at once, so nobody waits for it.
    let words: &[&str] = if on { &["--user", "enable", "--now", "--no-block", UNIT] } else { &["--user", "disable", "--now", UNIT] };
    run(Command::new("systemctl").args(words)).map(drop)
}

/// With the program for it, and without waiting until that is closed.
fn open(what: &OsStr) -> Result<(), String> {
    let child = Command::new("xdg-open").arg(what).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    child.map(|mut c| drop(thread::spawn(move || c.wait()))).map_err(|e| e.to_string())
}

pub fn act(what: &str, id: &str, secret: &str) -> Result<(), String> {
    match what {
        "key" => {
            good(id.trim(), secret.trim())?;
            write(id.trim(), secret.trim())?;
            sign_in()
        }
        "sign" => sign_in(),
        "stop" => {
            stop();
            Ok(())
        }
        "on" => turn(true),
        "off" => turn(false),
        "show" => open(home().join(NAME).as_os_str()),
        "page" => {
            let page = match id {
                "project" => "https://console.cloud.google.com/projectcreate",
                "api" => "https://console.cloud.google.com/apis/library/drive.googleapis.com",
                "who" => "https://console.cloud.google.com/auth/overview",
                "key" => "https://console.cloud.google.com/auth/clients/create",
                "gone" => "https://myaccount.google.com/connections",
                _ => return Err("no such page".into()),
            };
            open(page.as_ref())
        }
        "forget" => {
            let way = on_their_way(&cache().join("vfsMeta"));
            if way > 0 {
                return Err(format!("{way} of your files are still on their way to Google. Wait until they are there."));
            }
            stop();
            turn(false)?;
            let _ = fs::remove_dir_all(cache());
            fs::remove_file(book()).map_err(|e| e.to_string())
        }
        _ => Err("no such thing".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_google() {
        let id = "1234-abc.apps.googleusercontent.com";
        assert!(good(id, "GOCSPX-a_b").is_ok());
        assert!(
            good("1234", "x").is_err()
                && good(id, "").is_err()
                && good(&format!("{id}\ntoken = x"), "a").is_err()
                && good(id, "a b").is_err()
        );
    }

    #[test]
    fn reads_what_rclone_writes() {
        let text = "[drive]\ntype = drive\nclient_id = a.b\ntoken = {\"access_token\":\"x=y\"}\n";
        assert_eq!(
            (of(text, "type").as_str(), of(text, "token").as_str(), of(text, "none").as_str()),
            ("drive", "{\"access_token\":\"x=y\"}", "")
        );
        let said =
            "2027/01/01 NOTICE: If your browser doesn't open automatically go to the following link: http://127.0.0.1:53682/auth?state=abc";
        assert_eq!(link(said).as_deref(), Some("http://127.0.0.1:53682/auth?state=abc"));
        assert!(link("NOTICE: Waiting for code...").is_none());
    }

    #[test]
    fn counts_what_is_on_its_way() {
        let dir = env::temp_dir().join(format!("lwk-drive-{}", std::process::id()));
        fs::create_dir_all(dir.join("a/b")).unwrap();
        fs::write(dir.join("a/one"), "{\n\t\"Dirty\": true\n}").unwrap();
        fs::write(dir.join("a/b/two"), "{\"Dirty\": false}").unwrap();
        assert_eq!(on_their_way(&dir), 1);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(on_their_way(&dir), 0);
    }
}

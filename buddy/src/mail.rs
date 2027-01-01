//! Sends an email for you, through your own mailbox. Only when you pressed Send on a card, or gave
//! him time to do without. The password is one that your mail service makes just for him.

use crate::pc::folder;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Services that still let a program in with such a password.
const KNOWN: [(&str, &str); 9] = [
    ("gmail.com", "smtp.gmail.com:465"),
    ("googlemail.com", "smtp.gmail.com:465"),
    ("yahoo.com", "smtp.mail.yahoo.com:465"),
    ("icloud.com", "smtp.mail.me.com:587"),
    ("me.com", "smtp.mail.me.com:587"),
    ("gmx.com", "mail.gmx.com:465"),
    ("gmx.de", "mail.gmx.net:465"),
    ("web.de", "smtp.web.de:587"),
    ("fastmail.com", "smtp.fastmail.com:465"),
];

fn file() -> PathBuf {
    folder().join("keys/mail")
}

fn load() -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(file()).ok()?).ok()
}

/// One address and nothing else, so that nothing can be slipped in behind it.
pub fn plain(a: &str) -> bool {
    let odd = |c: char| c.is_whitespace() || c.is_control() || "<>,;:\"\\()[]".contains(c);
    a.is_ascii()
        && a.len() < 200
        && !a.contains(odd)
        && !a.starts_with('-')
        && a.split_once('@').is_some_and(|(who, at)| !who.is_empty() && at.contains('.') && !at.contains('@'))
}

/// A server and its port. Without encryption only inside this PC.
fn place(host: &str) -> Option<(String, bool)> {
    let (name, port) = host.rsplit_once(':').unwrap_or((host, "465"));
    let port: u16 = port.parse().ok()?;
    let fine = !name.is_empty()
        && name.len() < 120
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        && !name.starts_with('-');
    let here = name == "127.0.0.1";
    fine.then(|| (format!("{}://{name}:{port}", if port == 465 { "smtps" } else { "smtp" }), !here))
}

/// curl signs in. What is secret goes in through a pipe, where other programs can't read it.
fn curl(a: &Value, letter: Option<(&str, &str)>) -> Result<(), String> {
    let text = |k: &str| a[k].as_str().unwrap_or("");
    let (url, locked) = place(text("host")).ok_or("mail:host")?;
    let safe = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut c = Command::new("curl");
    c.args(["-q", "-sS", "--connect-timeout", "20", "--max-time", "60", "-K", "-", "--url", &url]);
    if locked {
        c.arg("--ssl-reqd");
    }
    let mut kept = None;
    match letter {
        Some((to, body)) => {
            let path = folder().join("mind").join(format!("mail-{}-{}.eml", std::process::id(), crate::brain::number()));
            crate::pc::write_whole(&path, body.as_bytes())?;
            c.args(["--mail-from", text("address"), "--mail-rcpt", to, "--upload-file"]).arg(&path);
            kept = Some(path);
        }
        None => {
            c.args(["--request", "NOOP"]);
        }
    }
    let child = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn();
    let out = child.map_err(|e| e.to_string()).and_then(|mut child| {
        let login = format!("user = \"{}:{}\"\n", safe(text("address")), safe(text("password")));
        child.stdin.take().ok_or("no stdin")?.write_all(login.as_bytes()).map_err(|e| e.to_string())?;
        child.wait_with_output().map_err(|e| e.to_string())
    });
    if let Some(path) = kept {
        let _ = fs::remove_file(path);
    }
    let out = out?;
    match out.status.code() {
        Some(0) => Ok(()),
        Some(67) => Err("mail:password".into()),
        Some(5..=7 | 28 | 35) => Err("mail:offline".into()),
        _ => {
            eprintln!("lwkbuddy: mail: {}", String::from_utf8_lossy(&out.stderr).trim());
            Err("mail:no".into())
        }
    }
}

/// Words that may have any letters in them, for the top of a mail.
fn word(text: &str) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if text.is_ascii() && !text.contains("=?") {
        return text;
    }
    // Each piece may only be so long, and no letter may be cut in two.
    let (mut pieces, mut piece) = (Vec::new(), String::new());
    for c in text.chars() {
        if piece.len() + c.len_utf8() > 42 {
            pieces.push(std::mem::take(&mut piece));
        }
        piece.push(c);
    }
    pieces.push(piece);
    pieces.iter().map(|p| format!("=?UTF-8?B?{}?=", sixty_four(p.as_bytes()))).collect::<Vec<_>>().join("\r\n ")
}

fn sixty_four(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, b| (n << 8) | u32::from(*b)) << (8 * (3 - three.len()));
        for i in 0..4 {
            out.push(if i <= three.len() { char::from(ABC[((n >> (18 - 6 * i)) & 63) as usize]) } else { '=' });
        }
    }
    out
}

/// The whole mail. `date` comes from the page, which knows how to write one.
fn letter(a: &Value, to: &str, title: &str, text: &str, date: &str) -> String {
    let own = a["address"].as_str().unwrap_or("");
    let name = a["name"].as_str().unwrap_or("").replace(['"', '\\'], "");
    let from = if name.trim().is_empty() {
        own.to_string()
    } else if name.is_ascii() {
        format!("\"{}\" <{own}>", word(&name))
    } else {
        format!("{} <{own}>", word(&name))
    };
    let date: String = date.chars().filter(|c| c.is_ascii_alphanumeric() || " ,:+-".contains(*c)).take(40).collect();
    let body = sixty_four(text.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
    let lines: Vec<&str> = body.as_bytes().chunks(76).filter_map(|l| std::str::from_utf8(l).ok()).collect();
    let id = format!("{}.{}", std::process::id(), std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos()));
    let at = own.split_once('@').map_or("localhost", |a| a.1);
    format!(
        "From: {from}\r\nTo: {to}\r\nSubject: {}\r\nDate: {date}\r\nMessage-ID: <{id}@{at}>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n",
        word(title),
        lines.join("\r\n")
    )
}

/// Which mailbox it is. The password never goes back to the page.
pub fn state() -> Value {
    load().map_or(Value::Null, |a| json!({ "address": a["address"], "name": a["name"] }))
}

/// Tries to sign in, and keeps it only if that works.
pub fn take(args: &Value) -> Result<(), String> {
    let text = |k: &str| args[k].as_str().unwrap_or("").trim().to_string();
    let (address, mut password, mut host) = (text("address"), text("password"), text("host"));
    if !plain(&address) {
        return Err("mail:address".into());
    }
    let at = address.rsplit_once('@').map_or(String::new(), |a| a.1.to_lowercase());
    if host.is_empty() {
        host = KNOWN.iter().find(|k| k.0 == at).map(|k| k.1.to_string()).ok_or("mail:host")?;
    }
    // Google shows it in groups of four.
    if host.contains("gmail") {
        password.retain(|c| !c.is_whitespace());
    }
    if password.is_empty() || password.chars().any(char::is_control) {
        return Err("mail:password".into());
    }
    let a = json!({ "address": address, "name": text("name").chars().take(80).collect::<String>(), "host": host, "password": password });
    curl(&a, None)?;
    let (path, e) = (file(), |e: std::io::Error| e.to_string());
    fs::DirBuilder::new().recursive(true).mode(0o700).create(path.parent().ok_or("no folder")?).map_err(e)?;
    let _ = fs::remove_file(&path);
    let out = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path);
    out.and_then(|mut f| f.write_all(a.to_string().as_bytes())).map_err(e)
}

pub fn forget() {
    let _ = fs::remove_file(file());
}

pub fn send(to: &str, title: &str, text: &str, date: &str) -> Result<(), String> {
    if !plain(to) {
        return Err("mail:to".into());
    }
    let a = load().ok_or("mail:none")?;
    curl(&a, Some((to, &letter(&a, to, title, text, date))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_address_is_one_address() {
        assert!(plain("a.b+c@uni.edu.pk"));
        for bad in ["a@b", "a@b.de, c@d.ef", "a@b.de\r\nBcc: x@y.z", "<a@b.de>", "-oX@b.de", "a b@c.de", "@b.de", "a@@b.de", ""] {
            assert!(!plain(bad), "{bad}");
        }
    }

    #[test]
    fn only_goes_out_encrypted() {
        assert_eq!(place("smtp.gmail.com:465"), Some(("smtps://smtp.gmail.com:465".into(), true)));
        assert_eq!(place("smtp.web.de:587"), Some(("smtp://smtp.web.de:587".into(), true)));
        assert_eq!(place("127.0.0.1:2525"), Some(("smtp://127.0.0.1:2525".into(), false)));
        assert!(["x y:1", "-x:25", "a/b:465", "a:99999", ":465"].iter().all(|h| place(h).is_none()));
    }

    #[test]
    fn letters_of_all_kinds() {
        assert_eq!((sixty_four(b"M"), sixty_four(b"Ma"), sixty_four(b"Man")), ("TQ==".into(), "TWE=".into(), "TWFu".into()));
        assert_eq!(word("Sick today"), "Sick today");
        assert_eq!(word("a\r\nBcc: x@y.z"), "a  Bcc: x@y.z");
        assert_eq!(word("\u{fc}ber"), "=?UTF-8?B?w7xiZXI=?=");
        assert!(word(&"\u{6a9}".repeat(60)).split("\r\n ").all(|p| p.len() <= 75));
        let a = json!({ "address": "me@b.co", "name": "Mo\"on" });
        let l = letter(&a, "x@y.zz", "hi", "one\ntwo", "Fri, 01 Jan 2027 12:00:00 +0000");
        assert!(l.starts_with("From: \"Moon\" <me@b.co>\r\nTo: x@y.zz\r\nSubject: hi\r\nDate: Fri, 01 Jan 2027 12:00:00 +0000\r\n"));
        assert!(l.ends_with(&format!("\r\n\r\n{}\r\n", sixty_four(b"one\r\ntwo"))));
    }
}

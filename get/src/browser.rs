//! The button in your browser. Browsers from the store live in a box and can start no
//! programs, so it knocks here, on this PC only. Nobody gets in whom you did not let in.

use crate::work::{self, book};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

pub const DOOR: u16 = 47_113;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Friend {
    pub name: String,
    /// The first letters of its key, to tell them apart.
    pub id: String,
    pub key: String,
}

/// A browser that asks to be let in.
struct Knock {
    name: String,
    word: String,
    since: Instant,
    key: Option<String>,
}

static KNOCK: Mutex<Option<Knock>> = Mutex::new(None);
static OPEN: AtomicBool = AtomicBool::new(false);

/// Opens or closes the door, as the settings say.
pub fn fit() {
    let on = book(|b| b.rules.browser);
    if OPEN.swap(on, Relaxed) == on {
        return;
    }
    if !on {
        // It wakes up once and sees that it is over.
        let _ = TcpStream::connect(("127.0.0.1", DOOR));
        return;
    }
    thread::spawn(|| {
        let door = match TcpListener::bind(("127.0.0.1", DOOR)) {
            Ok(d) => d,
            Err(e) => {
                OPEN.store(false, Relaxed);
                return eprintln!("lwkget: no door for the browser: {e}");
            }
        };
        for guest in door.incoming().flatten() {
            if !OPEN.load(Relaxed) {
                return;
            }
            thread::spawn(move || {
                let _ = guest.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = serve(guest);
            });
        }
    });
}

/// Who waits for an answer right now.
pub fn asks() -> Option<String> {
    let k = KNOCK.lock().unwrap_or_else(PoisonError::into_inner);
    k.as_ref().filter(|k| k.key.is_none() && k.since.elapsed() < Duration::from_secs(120)).map(|k| k.name.clone())
}

pub fn decide(yes: bool) -> Result<Value, String> {
    let mut held = KNOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(knock) = held.as_mut().filter(|k| k.key.is_none()) else { return Err("Nobody asks any more.".into()) };
    if !yes {
        *held = None;
        return Ok(json!(false));
    }
    let mut bytes = [0u8; 24];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).map_err(|e| e.to_string())?;
    let key: String = bytes.iter().flat_map(|b| [b >> 4, b & 15]).filter_map(|n| char::from_digit(n.into(), 16)).collect();
    knock.key = Some(key.clone());
    let friend = Friend { name: knock.name.clone(), id: key[..8].into(), key };
    book(|b| b.friends.push(friend));
    Ok(json!(true))
}

fn serve(mut guest: TcpStream) -> std::io::Result<()> {
    let mut from = BufReader::new(guest.try_clone()?.take(300_000));
    let mut first = String::new();
    from.read_line(&mut first)?;
    let (mut origin, mut key, mut host, mut long) = (String::new(), String::new(), String::new(), 0usize);
    loop {
        let mut line = String::new();
        if from.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim().to_string();
            match k.to_ascii_lowercase().as_str() {
                "origin" => origin = v,
                "x-lwkget" => key = v,
                "host" => host = v,
                "content-length" => long = v.parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    let mut body = vec![0; long.min(200_000)];
    from.read_exact(&mut body)?;
    let mut bits = first.split(' ');
    let (how, way) = (bits.next().unwrap_or(""), bits.next().unwrap_or(""));
    // A page on the web may knock too. Only an extension may come in.
    let (status, said) = if !extension(&origin) || !(host == format!("127.0.0.1:{DOOR}") || host == format!("localhost:{DOOR}")) {
        ("403 Forbidden", json!({ "bad": "no" }))
    } else if how == "OPTIONS" {
        ("204 No Content", Value::Null)
    } else {
        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
        match hear(how, way, &key, &body) {
            Ok(v) => ("200 OK", json!({ "good": v })),
            Err(e) => ("403 Forbidden", json!({ "bad": e })),
        }
    };
    let text = if said.is_null() { String::new() } else { said.to_string() };
    let allow = if extension(&origin) { origin } else { "null".into() };
    write!(
        guest,
        "HTTP/1.1 {status}\r\nAccess-Control-Allow-Origin: {allow}\r\nAccess-Control-Allow-Headers: x-lwkget, content-type\r\nAccess-Control-Allow-Private-Network: true\r\nVary: Origin\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    )
}

fn extension(origin: &str) -> bool {
    ["chrome-extension://", "moz-extension://"]
        .iter()
        .any(|s| origin.strip_prefix(s).is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')))
}

fn hear(how: &str, way: &str, key: &str, body: &Value) -> Result<Value, String> {
    if how != "POST" {
        return Err("no".into());
    }
    let text = |k: &str, n: usize| body[k].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(n).collect::<String>();
    if way == "/pair" {
        let word = text("word", 64);
        if word.len() < 16 {
            return Err("no".into());
        }
        let mut held = KNOCK.lock().unwrap_or_else(PoisonError::into_inner);
        // The one who asked comes back for the key, once.
        if let Some(k) = held.as_ref().filter(|k| k.word == word) {
            let got = k.key.clone();
            if got.is_some() {
                *held = None;
            }
            return Ok(json!({ "key": got }));
        }
        if held.as_ref().is_some_and(|k| k.since.elapsed() < Duration::from_secs(120)) {
            return Err("Somebody else asks right now.".into());
        }
        *held = Some(Knock { name: text("name", 30), word, since: Instant::now(), key: None });
        drop(held);
        // So that you see the question.
        let _ =
            std::process::Command::new("lwkget").stdin(std::process::Stdio::null()).spawn().map(|mut c| thread::spawn(move || c.wait()));
        return Ok(json!({ "key": null }));
    }
    if key.len() < 32 || !book(|b| b.friends.iter().any(|f| f.key == key)) {
        return Err("unknown".into());
    }
    match way {
        "/hello" => Ok(json!(true)),
        // Nothing else: it can hand something over, but not look at your list, and not change anything.
        "/add" => {
            let headers: Vec<String> = ["Cookie", "Referer", "User-Agent"]
                .iter()
                .filter_map(|h| Some(format!("{h}: {}", Some(text(&h.to_lowercase(), 16_000)).filter(|t| !t.is_empty())?)))
                .collect();
            let kind = text("kind", 8);
            let urls: Vec<Value> =
                body["urls"].as_array().map(|u| u.iter().take(3000).filter(|u| u.is_string()).cloned().collect()).unwrap_or_default();
            let mut all = json!({ "urls": urls, "headers": headers });
            if ["file", "media"].contains(&kind.as_str()) {
                all["kind"] = json!(kind);
            }
            if body["audio"] == true {
                all["shape"] = json!({ "audio": true, "format": "mp3" });
            }
            work::answer("add", &all)
        }
        "/look" => {
            let url = text("url", 4000);
            let shown = std::process::Command::new("lwkget").arg(url).stdin(std::process::Stdio::null()).spawn();
            shown.map(|mut c| drop(thread::spawn(move || c.wait()))).map_err(|e| e.to_string())?;
            Ok(json!(true))
        }
        _ => Err("no".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_extensions_come_in() {
        assert!(extension("chrome-extension://abcdef") && extension("moz-extension://12-ab"));
        assert!(
            !extension("https://evil.com")
                && !extension("null")
                && !extension("")
                && !extension("chrome-extension://")
                && !extension("chrome-extension://a\r\nx")
        );
    }

    #[test]
    fn nobody_without_a_key() {
        for way in ["/hello", "/add", "/look", "/list"] {
            assert!(hear("POST", way, "", &json!({ "urls": ["https://a.de/x.zip"] })).is_err(), "{way}");
        }
        assert!(hear("GET", "/pair", "", &json!({ "word": "0123456789abcdef" })).is_err());
        assert!(hear("POST", "/pair", "", &json!({ "word": "short" })).is_err());
    }
}

//! How everybody talks to the worker, and what LwkGet can do without a window.

use crate::{jobs, near, work};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

const HELP: &str = "lwkget                     opens the window
lwkget ADDRESS             opens the window and looks what is there
lwkget get ADDRESS...      downloads it without a window
    --to FOLDER            where it goes
    --name NAME            what it is called
    --audio                only the sound of a video
    --quality 1080         how sharp a video is at most
    --format mp4           mp4, mkv, webm, mp3, m4a, opus, flac or wav
    --part 1:00-2:30       only that part of a video
    --list                 all videos of a list
    --wait                 stays until it is done
lwkget look ADDRESS        says what is there
lwkget list                what is going on
lwkget pause | resume | remove NUMBER
lwkget pause | resume all
lwkget limit 500           not more than 500 KB a second, 0 is as fast as it goes
lwkget send FILE...        opens the window and sends them in this Wi-Fi
lwkget mcp                 for other programs that talk MCP";

fn door() -> Result<UnixStream, String> {
    if let Ok(s) = UnixStream::connect(work::socket()) {
        return Ok(s);
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut c = Command::new(me);
    // Whoever reads what we say would otherwise wait until the worker rests, too.
    c.arg("work").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir("/");
    // It stays when the window or the terminal is closed.
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    for _ in 0..800 {
        std::thread::sleep(Duration::from_millis(5));
        if let Ok(s) = UnixStream::connect(work::socket()) {
            return Ok(s);
        }
    }
    Err("The worker of LwkGet does not start.".into())
}

pub fn ask(name: &str, args: &Value) -> Result<Value, String> {
    let fail = |e: std::io::Error| e.to_string();
    let mut to = door()?;
    writeln!(to, "{}", json!({ "name": name, "args": args })).map_err(fail)?;
    let mut line = String::new();
    BufReader::new(to).read_line(&mut line).map_err(fail)?;
    let mut v: Value = serde_json::from_str(&line).map_err(|_| "The worker of LwkGet went away.")?;
    match v["bad"].as_str() {
        Some(why) => Err(why.into()),
        None => Ok(v["good"].take()),
    }
}

/// Does what the words say. None means that the window should open.
pub fn line(words: &[String]) -> Option<ExitCode> {
    let first = words.first()?.as_str();
    let rest = &words[1..];
    let id = || match rest.first().map(String::as_str) {
        Some("all") | None => Value::Null,
        Some(n) => n.parse::<u64>().map_or(Value::Null, Value::from),
    };
    let done = match first {
        "work" => {
            work::run();
            return Some(ExitCode::SUCCESS);
        }
        // After you signed in: only if something is left to do.
        "wake" => {
            if work::wanted() {
                work::run();
            }
            return Some(ExitCode::SUCCESS);
        }
        "mcp" => {
            mcp();
            return Some(ExitCode::SUCCESS);
        }
        "-h" | "--help" | "help" => {
            println!("{HELP}");
            return Some(ExitCode::SUCCESS);
        }
        "send" => match near::hand_over(rest) {
            Ok(()) => return None,
            bad => bad,
        },
        "get" => get(rest),
        "list" => ask("list", &Value::Null).map(|v| {
            v["jobs"].as_array().into_iter().flatten().for_each(|j| println!("{}", row(j)));
        }),
        "look" => {
            ask("look", &json!({ "url": rest.first() })).map(|v| println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()))
        }
        "limit" => ask("set", &json!({ "key": "limit", "value": rest.first().and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) })).map(drop),
        "pause" | "resume" if rest.is_empty() => Err("Which one? A number from \"lwkget list\", or all.".into()),
        "pause" | "resume" | "remove" => ask(first, &json!({ "id": id() })).map(drop),
        _ => return None,
    };
    Some(match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    })
}

fn get(words: &[String]) -> Result<(), String> {
    let (args, wait) = wish(words)?;
    let ids = ask("add", &args)?;
    if !wait {
        println!("{}", ids.as_array().into_iter().flatten().map(ToString::to_string).collect::<Vec<_>>().join(" "));
        return Ok(());
    }
    loop {
        std::thread::sleep(Duration::from_millis(40));
        let all = ask("list", &Value::Null)?;
        let mine: Vec<&Value> =
            all["jobs"].as_array().into_iter().flatten().filter(|j| ids.as_array().is_some_and(|i| i.contains(&j["id"]))).collect();
        if let Some(bad) = mine.iter().find(|j| j["state"] == "failed") {
            return Err(bad["why"].as_str().unwrap_or("").into());
        }
        if mine.iter().all(|j| j["state"] != "runs" && j["state"] != "waits") {
            mine.iter().for_each(|j| println!("{}", j["file"].as_str().unwrap_or("")));
            return Ok(());
        }
    }
}

/// What to add, and whether to wait for it.
fn wish(words: &[String]) -> Result<(Value, bool), String> {
    let (mut urls, mut shape, mut all, mut wait) = (Vec::new(), json!({}), json!({}), false);
    let mut next = words.iter();
    while let Some(w) = next.next() {
        let mut value = || next.next().cloned().ok_or(format!("{w} needs something after it."));
        match w.as_str() {
            "--to" => {
                let to = value()?;
                let full = std::path::absolute(Path::new(&to)).map_err(|e| e.to_string())?;
                all["folder"] = json!(full);
            }
            "--name" => all["name"] = json!(value()?),
            "--audio" => shape["audio"] = json!(true),
            "--quality" => {
                shape["quality"] = json!(value()?.trim_end_matches('p').parse::<u32>().map_err(|_| "The quality is a number, like 1080.")?)
            }
            "--format" => shape["format"] = json!(value()?),
            "--part" => shape["part"] = json!(value()?),
            "--list" => shape["all"] = json!(true),
            "--wait" => wait = true,
            f if f.starts_with("--") => return Err(format!("unknown: {f}")),
            url => urls.extend(jobs::links(url)),
        }
    }
    if urls.is_empty() {
        return Err("There is no address in it.".into());
    }
    if shape["audio"] == true && shape["format"].is_null() {
        shape["format"] = json!("mp3");
    }
    if shape.as_object().is_some_and(|s| !s.is_empty()) {
        // Nobody picks the quality of a zip file.
        all["shape"] = shape;
        all["kind"] = json!("media");
    }
    all["urls"] = json!(urls);
    Ok((all, wait))
}

fn row(j: &Value) -> String {
    let (got, size) = (j["got"].as_u64().unwrap_or(0), j["size"].as_u64().unwrap_or(0));
    let part = if size > 0 { format!("{:>3}%", got * 100 / size) } else { "  ? ".into() };
    let speed = j["speed"].as_f64().filter(|s| *s > 0.0).map_or(String::new(), |s| format!("  {:.1} MB/s", s / 1e6));
    format!(
        "{:>4}  {:<7} {part}  {}{speed}  {}",
        j["id"],
        j["state"].as_str().unwrap_or(""),
        j["name"].as_str().unwrap_or(""),
        j["why"].as_str().unwrap_or("")
    )
}

// ---- For other programs ----------------------------------------------------------------

/// The Model Context Protocol: one message in each line.
fn mcp() {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        if let Some(said) = reply(&v, ask) {
            if writeln!(out, "{said}").and_then(|()| out.flush()).is_err() {
                return;
            }
        }
    }
}

fn reply(v: &Value, ask: impl Fn(&str, &Value) -> Result<Value, String>) -> Option<Value> {
    // Without a number nobody waits for an answer.
    let id = v.get("id").filter(|i| !i.is_null())?;
    let good = |r: Value| Some(json!({ "jsonrpc": "2.0", "id": id, "result": r }));
    let number = json!({ "type": "object", "properties": { "id": { "type": "integer", "description": "The number from list_downloads. Without it, all of them." } } });
    match v["method"].as_str().unwrap_or("") {
        "initialize" => good(json!({
            "protocolVersion": v["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": { "tools": {} },
            "serverInfo": { "name": "lwkget", "version": env!("CARGO_PKG_VERSION") },
        })),
        "ping" => good(json!({})),
        "tools/list" => good(json!({ "tools": [
            { "name": "look_at", "description": "Says what is behind an address: a file, a video with its qualities, a list, or the files on a page.", "inputSchema": { "type": "object", "properties": { "url": { "type": "string" } }, "required": ["url"] } },
            { "name": "download", "description": "Downloads addresses with LwkGet. Videos and songs from pages work too.", "inputSchema": { "type": "object", "properties": {
                "urls": { "type": "array", "items": { "type": "string" } }, "folder": { "type": "string", "description": "A full path. Without it, your Downloads." },
                "audio": { "type": "boolean", "description": "Only the sound of a video" }, "quality": { "type": "integer", "description": "At most that many lines, like 1080" } }, "required": ["urls"] } },
            { "name": "list_downloads", "description": "All downloads, and how far they are.", "inputSchema": { "type": "object", "properties": {} } },
            { "name": "pause", "description": "Pauses a download, or all.", "inputSchema": number },
            { "name": "resume", "description": "Goes on with a download, or with all.", "inputSchema": number },
        ] })),
        "tools/call" => {
            let a = &v["params"]["arguments"];
            let done = match v["params"]["name"].as_str().unwrap_or("") {
                "look_at" => ask("look", &json!({ "url": a["url"] })),
                "download" => {
                    let mut all = json!({ "urls": a["urls"], "folder": a["folder"] });
                    if a["audio"] == true || a["quality"].is_u64() {
                        let audio = a["audio"] == true;
                        (all["kind"], all["shape"]) = (json!("media"), json!({ "audio": audio, "quality": a["quality"].as_u64().unwrap_or(0), "format": if audio { "mp3" } else { "mp4" } }));
                    }
                    ask("add", &all)
                }
                "list_downloads" => ask("list", &Value::Null).map(|l| {
                    let brief = |j: &Value| json!({ "id": j["id"], "name": j["name"], "state": j["state"], "got": j["got"], "size": j["size"], "file": j["file"], "why": j["why"] });
                    json!(l["jobs"].as_array().into_iter().flatten().map(brief).collect::<Vec<_>>())
                }),
                w @ ("pause" | "resume") => ask(w, &json!({ "id": a["id"] })),
                other => Err(format!("unknown: {other}")),
            };
            let (text, bad) = done.map_or_else(|e| (e, true), |v| (v.to_string(), false));
            good(json!({ "content": [{ "type": "text", "text": text }], "isError": bad }))
        }
        other => Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("unknown: {other}") } })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_the_command_line() {
        let of = |t: &str| wish(&t.split(' ').map(String::from).collect::<Vec<_>>());
        let (v, wait) = of("https://a.de/x --to /tmp/y --audio --wait").unwrap();
        assert!(wait && v["folder"] == "/tmp/y" && v["shape"] == json!({ "audio": true, "format": "mp3" }) && v["kind"] == "media");
        let (v, wait) = of("https://a.de/x.zip --name moon.zip").unwrap();
        assert!(!wait && v["shape"].is_null() && v["name"] == "moon.zip");
        assert!(
            of("--to").is_err()
                && of("nothing").is_err()
                && of("https://a.de --odd").is_err()
                && of("https://a.de --quality best").is_err()
        );
    }

    #[test]
    fn talks_to_other_programs() {
        let none = |_: &str, _: &Value| Ok(json!([7]));
        let of = |v: Value| reply(&v, none);
        assert!(of(json!({ "method": "notifications/initialized" })).is_none());
        assert_eq!(
            of(json!({ "id": 1, "method": "initialize", "params": { "protocolVersion": "x" } })).unwrap()["result"]["protocolVersion"],
            "x"
        );
        assert_eq!(of(json!({ "id": 2, "method": "tools/list" })).unwrap()["result"]["tools"].as_array().unwrap().len(), 5);
        let call =
            of(json!({ "id": 3, "method": "tools/call", "params": { "name": "download", "arguments": { "urls": ["https://a.de"] } } }))
                .unwrap();
        assert_eq!((&call["result"]["content"][0]["text"], &call["result"]["isError"]), (&json!("[7]"), &json!(false)));
        assert!(of(json!({ "id": 4, "method": "odd" })).unwrap()["error"].is_object());
    }
}

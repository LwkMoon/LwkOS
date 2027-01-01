//! What LwkTurn can do without a window.

use crate::kinds;
use crate::plan::Wish;
use crate::run::{self, Shop, State};
use crate::watch;
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HELP: &str = "lwkturn                    opens the window
lwkturn FILE...            opens the window with these files
lwkturn to FORMAT FILE...  makes it out of them, next to the old ones
    --quality 80           1 to 100
    --side 1920            the longest side of a picture, or the lines of a video
    --turn 90              degrees
    --grey  --clean        without colors, without where and when it was made
    --part 0:10-1:30       only that part of a video or a song
    --mute  --fps 30       for videos
    --rate 192             kilobits in a second, for sound
    --dots 300             for the pages of a PDF
    --pages 1-3,7          only these
    --folder FOLDER        where it goes
    --preset NAME          like you kept it in the window
lwkturn kinds FILE...      what they can become
lwkturn formats            everything there is
lwkturn presets            what you kept
lwkturn watch              looks after the folders you picked";

/// Does what the words say. None means that the window should open.
pub fn line(words: &[String], shop: &Arc<Shop>) -> Option<ExitCode> {
    let rest = &words[1.min(words.len())..];
    match words.first()?.as_str() {
        "to" => Some(to(rest, shop)),
        "kinds" => {
            for (id, name, word) in kinds::common(rest.iter().map(String::as_str)) {
                println!("{id:<10}{name:<12}{word}");
            }
            Some(ExitCode::SUCCESS)
        }
        "formats" => {
            for (kind, ends) in kinds::KINDS {
                let to: Vec<&str> = kinds::goals(kind).iter().map(|g| g.0).collect();
                println!("{kind:?}: {ends}\n    to: {}", to.join(" "));
            }
            Some(ExitCode::SUCCESS)
        }
        "presets" => {
            for (name, p) in run::presets() {
                println!("{name}: {} {}", p["goal"].as_str().unwrap_or(""), p["wish"]);
            }
            Some(ExitCode::SUCCESS)
        }
        "watch" => {
            watch::run(shop);
            Some(ExitCode::SUCCESS)
        }
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            Some(ExitCode::SUCCESS)
        }
        _ => None,
    }
}

struct Order {
    goal: String,
    files: Vec<PathBuf>,
    wish: Wish,
    /// Tells you on the screen instead of in a terminal.
    tell: bool,
}

fn order(words: &[String], presets: impl Fn(&str) -> Option<Value>) -> Result<Order, String> {
    let (mut goal, mut files, mut wish, mut tell) = (String::new(), Vec::new(), Wish::default(), false);
    let mut words = words.iter();
    let mut plain = false;
    while let Some(w) = words.next() {
        let flag = w.strip_prefix("--").filter(|_| !plain);
        let mut value = || words.next().cloned().ok_or(format!("{w} needs something behind it."));
        let number = |v: String| v.trim_end_matches(['%', 'p', 'k']).parse::<u32>().map_err(|_| format!("{v} is no number."));
        match flag {
            Some("") => plain = true,
            Some("quality") => wish.quality = number(value()?)?,
            Some("side") => wish.side = number(value()?)?,
            Some("turn") => wish.turn = number(value()?)?,
            Some("fps") => wish.fps = number(value()?)?,
            Some("rate") => wish.rate = number(value()?)?,
            Some("dots") => wish.dots = number(value()?)?,
            Some("part") => wish.part = value()?,
            Some("pages") => wish.pages = value()?,
            Some("folder") => wish.folder = std::path::absolute(value()?).map_err(|e| e.to_string())?,
            Some("grey") => wish.grey = true,
            Some("clean") => wish.clean = true,
            Some("mute") => wish.mute = true,
            Some("tell") => tell = true,
            Some("preset") => {
                let name = value()?;
                let p = presets(&name).ok_or(format!("There is no preset called {name}."))?;
                wish = serde_json::from_value(p["wish"].clone()).unwrap_or_default();
                goal = p["goal"].as_str().unwrap_or("").into();
            }
            Some(other) => return Err(format!("Nobody knows --{other}. Try: lwkturn help")),
            None if goal.is_empty() => goal = w.to_lowercase(),
            None => files.push(std::path::absolute(w).map_err(|e| e.to_string())?),
        }
    }
    if files.is_empty() {
        return Err("Which files? Try: lwkturn to jpg moon.png".into());
    }
    Ok(Order { goal, files, wish, tell })
}

fn to(words: &[String], shop: &Arc<Shop>) -> ExitCode {
    let order = match order(words, |n| run::presets().remove(n)) {
        Ok(o) => o,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    let many = order.files.len();
    let jobs = shop.add(order.files.clone(), &order.goal, &order.wish);
    let since = Instant::now();
    let mut note = None;
    while shop.busy() {
        std::thread::sleep(Duration::from_millis(50));
        // What is done at once needs no word before.
        if order.tell && note.is_none() && since.elapsed() > Duration::from_millis(1500) {
            let what = if many == 1 { name(&order.files[0]) } else { format!("{many} files") };
            note = Some(say("LwkTurn works on it", &format!("{what} to {}", order.goal.to_uppercase()), None, &[]).0);
        }
    }
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for j in &jobs {
        match j.state() {
            State::Done(at) => good.push(at),
            State::Failed(why) => bad.push((name(&j.files[0]), why)),
            _ => {}
        }
    }
    if !order.tell {
        good.iter().for_each(|f| println!("{}", f.display()));
        bad.iter().for_each(|(name, why)| eprintln!("{name}: {why}"));
        return ExitCode::from(u8::from(!bad.is_empty()));
    }
    let old = note.flatten();
    if let Some((name, why)) = bad.first() {
        // The window can fetch what is missing, and already has the files.
        if why.contains("LibreOffice") {
            let _ = Command::new("lwkturn").args(&order.files).stdin(Stdio::null()).spawn();
            return ExitCode::FAILURE;
        }
        let more = if bad.len() > 1 { format!(" And {} more.", bad.len() - 1) } else { String::new() };
        say("That did not work", &format!("{name}: {why}{more}"), old, &[]);
    } else if let Some(first) = good.first() {
        let title = if good.len() == 1 { name(first) } else { format!("{} files are ready", good.len()) };
        let text = saved(&jobs.iter().map(|j| j.told()).collect::<Vec<_>>());
        match say(&title, &text, old, &[("default", "Open"), ("folder", "Show in folder")]).1.as_str() {
            "default" => crate::show(first, good.len() > 1),
            "folder" => crate::show(first, true),
            _ => {}
        }
    }
    ExitCode::from(u8::from(!bad.is_empty()))
}

fn name(file: &std::path::Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// "4.1 MB became 900 KB"
fn saved(jobs: &[Value]) -> String {
    let all = |k: &str| jobs.iter().filter_map(|j| j[k].as_u64()).sum::<u64>();
    let size = |n: u64| match n {
        0..1_000 => format!("{n} B"),
        1_000..1_000_000 => format!("{} KB", n / 1_000),
        1_000_000..1_000_000_000 => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{:.1} GB", n as f64 / 1e9),
    };
    match (all("before"), all("after")) {
        (b, a) if a > 0 && b > 0 => format!("{} became {}", size(b), size(a)),
        _ => "It is next to the old one.".into(),
    }
}

/// Its number, so that the next one can take its place, and which button was pressed.
fn say(title: &str, text: &str, old: Option<u32>, buttons: &[(&str, &str)]) -> (Option<u32>, String) {
    let mut c = Command::new("notify-send");
    c.args(["-a", "LwkTurn", "-i", "lwkturn", "-p"]);
    if let Some(old) = old {
        c.arg("-r").arg(old.to_string());
    }
    for (key, name) in buttons {
        c.arg("-A").arg(format!("{key}={name}"));
    }
    let out = c.arg("--").arg(title).arg(text).stdin(Stdio::null()).stderr(Stdio::null()).output();
    let said = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut lines = said.lines();
    (lines.next().and_then(|l| l.trim().parse().ok()), lines.next().unwrap_or("").trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(text: &str) -> Result<Order, String> {
        let words: Vec<String> = text.split(' ').map(str::to_string).collect();
        order(&words, |n| (n == "web").then(|| json!({ "goal": "webp", "wish": { "quality": 70, "side": 1600 } })))
    }

    #[test]
    fn understands_what_is_wanted() {
        let o = of("JPG --quality 80 --grey /a.png --side 1080p /b.png").unwrap();
        assert_eq!((o.goal.as_str(), o.files.len(), o.wish.quality, o.wish.side, o.wish.grey), ("jpg", 2, 80, 1080, true));
        let o = of("--preset web --quality 90 -- /--x.png").unwrap();
        assert_eq!((o.goal.as_str(), o.files[0].to_str(), o.wish.quality, o.wish.side), ("webp", Some("/--x.png"), 90, 1600));
        assert!(of("jpg").is_err() && of("jpg --quality x /a").is_err() && of("jpg --what /a").is_err() && of("--preset no /a").is_err());
    }

    #[test]
    fn says_what_was_saved() {
        assert_eq!(saved(&[json!({ "before": 4_100_000, "after": 900_000 })]), "4.1 MB became 900 KB");
        assert_eq!(saved(&[json!({ "before": 10, "after": null })]), "It is next to the old one.");
    }
}

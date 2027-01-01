//! LwkMonitor: what your PC is doing, and what you can do about it. How it
//! looks is a web page. This gives it a window and tells it the numbers.

mod frame;
mod pulse;
mod start;
mod tasks;

#[path = "../../shell/src/apps.rs"]
#[allow(dead_code)]
mod apps;

use gtk::prelude::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::{env, fs, thread};

static FRAME: frame::Frame = frame::Frame {
    name: "lwkmonitor",
    title: "LwkMonitor",
    id: "io.github.lwkmoon.LwkMonitor",
    icon: "utilities-system-monitor",
    size: (1000, 640),
    least: (560, 420),
    page: &PAGE,
    call,
    picture,
    busy: || false,
};

macro_rules! page {
    ($($name:literal),* $(,)?) => { [$(($name, include_bytes!(concat!("../ui/", $name)).as_slice())),*] };
}

static PAGE: [(&str, &[u8]); 10] =
    page!["detail.js", "graph.js", "host.js", "index.html", "main.js", "starts.js", "history.js", "past.js", "style.css", "sums.js"];

static LOOKS: Mutex<Option<(pulse::Pulse, tasks::Tasks)>> = Mutex::new(None);

fn main() {
    // Called once after you log in.
    if env::args().nth(1).as_deref() == Some("--start") {
        return start::everything();
    }
    frame::run(&FRAME);
}

/// The icon of an installed app, by the app's id.
fn picture(id: &str) -> Option<frame::Picture> {
    // The desktop made a tile of every app, so it looks the same here.
    let key = id.to_lowercase();
    let tile = env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join(format!("lwkos/{key}.png")));
    if let Some(bytes) = tile.filter(|_| !key.contains(['/', '.'])).and_then(|t| fs::read(t).ok()) {
        return Some((bytes, "image/png"));
    }
    let icon = apps::installed().into_iter().find(|a| a.id == id)?.icon;
    let file = if icon.starts_with('/') {
        PathBuf::from(icon)
    } else {
        gtk::IconTheme::default()?.lookup_icon(&icon, 64, gtk::IconLookupFlags::empty())?.filename()?
    };
    let kind = match file.extension()?.to_str()? {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => return None,
    };
    Some((fs::read(file).ok().filter(|b| b.len() < 4_000_000)?, kind))
}

pub fn config() -> Option<PathBuf> {
    let home = || Some(PathBuf::from(env::var_os("HOME")?).join(".config"));
    env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(home)
}

fn settings() -> Option<PathBuf> {
    Some(config()?.join("lwkos/monitor.json"))
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let mut held = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    let (pulse, tasks) = held.get_or_insert_with(Default::default);
    match name {
        "look" => {
            let mut look = pulse.look();
            // A first look has nothing to compare with.
            if pulse.seconds == 0.0 {
                tasks.look(0, 0.0);
                thread::sleep(std::time::Duration::from_millis(300));
                look = pulse.look();
            }
            let all = tasks.look(pulse.spent, pulse.seconds);
            look["tasks"] = all["tasks"].clone();
            look["groups"] = all["groups"].clone();
            Ok(look)
        }
        "about" => tasks.about(args["pid"].as_u64().and_then(|p| u32::try_from(p).ok()).ok_or("gone")?),
        "act" => tasks::act(args["what"].as_str().unwrap_or(""), &args["who"]),
        "starts" => Ok(start::list()),
        "start" => start::set(args["id"].as_str().unwrap_or(""), args["on"].as_bool().unwrap_or(false)).map(|()| Value::Null),
        // What LwkShell wrote down, and what was written down when the PC slept.
        "history" => {
            let own = std::env::var_os("XDG_STATE_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
            let state = own.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state"))).unwrap_or_default();
            let text = |p: PathBuf| fs::read_to_string(p).unwrap_or_default();
            Ok(json!({ "looks": text(state.join("lwkos/history")), "sleeps": text("/var/lib/lwk-sleep/log".into()) }))
        }
        "load" => {
            Ok(settings().and_then(|p| fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null))
        }
        "save" => {
            let path = settings().ok_or("failed")?;
            let _ = path.parent().map(fs::create_dir_all);
            fs::write(path, args["what"].to_string()).map(|()| Value::Null).map_err(|e| e.to_string())
        }
        "show" => {
            // Opens the folder something is in.
            let file = PathBuf::from(args["file"].as_str().unwrap_or(""));
            let folder = if file.is_dir() { file } else { file.parent().ok_or("gone")?.to_path_buf() };
            Ok(json!(folder.is_dir() && apps::run(std::process::Command::new("xdg-open").arg(folder))))
        }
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
    fn a_whole_look() {
        let look = call("look", &Value::Null).unwrap();
        assert!(look["tasks"].as_array().is_some_and(|t| !t.is_empty()));
        assert!(look["groups"].as_object().is_some_and(|g| !g.is_empty()));
        assert!(call("nonsense", &Value::Null).is_err());
    }
}

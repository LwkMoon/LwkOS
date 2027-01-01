//! Updates of the system, and the copies of how it was. The work is done by `lwk-update`, which runs as root.

use crate::run;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;

const STORE: &str = "/var/lib/lwk-update";
const NOW: &str = "/run/lwk-update";

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().to_string()
}

pub fn state() -> Value {
    let start = read("/proc/cmdline");
    let job = read(&format!("{NOW}/state"));
    let mut job = job.lines();
    let mut older: Vec<String> = fs::read_dir("/.snapshots")
        .map(|all| all.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| is_copy(n)).collect())
        .unwrap_or_default();
    older.sort_by(|a, b| b.cmp(a));
    json!({
        "stick": start.split(' ').any(|w| w == "boot=live"),
        "runs": start.split(' ').find_map(|w| w.strip_prefix("lwk.older=")),
        "older": older.iter().map(|id| json!({ "id": id, "why": read(&format!("/.snapshots/{id}.txt")) })).collect::<Vec<_>>(),
        "news": read(&format!("{STORE}/news")).lines().filter_map(update).collect::<Vec<_>>(),
        "asked": read(&format!("{STORE}/checked")).parse::<i64>().ok(),
        "problem": read(&format!("{STORE}/problem")),
        "doing": job.next(),
        "part": job.next().and_then(|p| p.parse::<u8>().ok()),
        "restart": Path::new(NOW).join("restart").exists(),
        "daily": run(Command::new("systemctl").args(["is-enabled", "lwk-update.timer"])).is_ok(),
        // Hours between two older versions of your files, or 0 for none.
        "every": if run(Command::new("systemctl").args(["is-enabled", "lwk-history.timer"])).is_ok() {
            read(&format!("{STORE}/history-every")).parse::<u32>().unwrap_or(6)
        } else {
            0
        },
        "pictures": fs::read_dir("/.snapshots/home").map(|all| all.count()).unwrap_or(0),
    })
}

/// `firefox-esr 140.1 140.0`: the name, the new one and the one that is there.
fn update(line: &str) -> Option<Value> {
    let mut words = line.split(' ');
    Some(json!({ "name": words.next()?, "new": words.next()?, "old": words.next() }))
}

/// `2027-01-03_14-05`, sometimes with seconds.
fn is_copy(name: &str) -> bool {
    matches!(name.len(), 16 | 19)
        && name.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 | 13 | 16 => b == b'-',
            10 => b == b'_',
            _ => b.is_ascii_digit(),
        })
}

/// Tells `lwk-update` what to do and does not wait for it, unless it is over at once.
pub fn start(word: &str) -> Result<(), String> {
    let quick = match word.split_once(':') {
        Some(("back" | "forget", id)) if is_copy(id) => true,
        Some(("every", "0" | "1" | "6" | "24")) => true,
        Some(("charge", "60" | "80" | "90" | "100")) => true,
        None if matches!(word, "daily" | "never") => true,
        None if matches!(word, "check" | "install" | "keep") => false,
        _ => return Err("no such thing".into()),
    };
    let unit = format!("lwk-update@{word}.service");
    let mut c = Command::new("systemctl");
    c.args(["--no-ask-password", "start"]);
    if !quick {
        c.arg("--no-block");
    }
    run(c.arg(unit)).map(drop).map_err(|e| {
        let why = read(&format!("{STORE}/problem"));
        if quick && !why.is_empty() { why } else { e }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_of_copies() {
        assert!(is_copy("2027-01-03_14-05") && is_copy("2027-01-03_14-05-59"));
        for bad in ["", "..", "2027-01-03_14-05.txt", "2027-01-03 14-05", "2027-01-03_14-05-", "@-------------05"] {
            assert!(!is_copy(bad), "{bad}");
        }
        for bad in ["back:../..", "snapshot", "check:2027-01-03_14-05", "forget", "install.service"] {
            assert_eq!(start(bad).unwrap_err(), "no such thing", "{bad}");
        }
    }

    #[test]
    fn a_line_of_news() {
        assert_eq!(update("hostname 3.25 3.24"), Some(json!({ "name": "hostname", "new": "3.25", "old": "3.24" })));
        assert_eq!(update("linux-image-6.12 6.12.9").unwrap()["old"], Value::Null);
    }
}

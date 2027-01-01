//! Copies of your files on another disk. The work is done by `lwk-backup`, which runs as you.

use crate::run;
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const TOOL: &str = "/usr/libexec/lwk-backup";

fn folder(key: &str, or: &str) -> PathBuf {
    env::var_os(key).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(or)).join("lwkos")
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().to_string()
}

/// Where the copies are shown while you look at them.
fn shown() -> PathBuf {
    PathBuf::from(env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join("lwk-backup")
}

pub fn state() -> Value {
    let mine = folder("XDG_STATE_HOME", ".local/state");
    let picked = read(folder("XDG_CONFIG_HOME", ".config").join("backup"));
    let job = read(shown().join("state"));
    let mut job = job.lines();
    let list =
        run(Command::new("lsblk").args(["-J", "-b", "-o", "PATH,UUID,LABEL,FSTYPE,SIZE,MOUNTPOINTS,HOTPLUG,MODEL"])).unwrap_or_default();
    let disks = disks(&serde_json::from_str(&list).unwrap_or_default());
    let times: Value = serde_json::from_str(&read(mine.join("backups"))).unwrap_or_default();
    json!({
        "picked": picked,
        "here": disks.iter().any(|d| d["id"] == picked.as_str()),
        "disks": disks,
        "times": times.as_array().into_iter().flatten().filter_map(|t| t["time"].as_str()).collect::<Vec<_>>(),
        "last": read(mine.join("backup-last")).parse::<i64>().ok(),
        "problem": read(mine.join("backup-problem")),
        "doing": job.next(),
        "part": job.next().and_then(|p| p.parse::<u8>().ok()),
        // Hours between two copies, or 0 when only you start them.
        "every": if run(Command::new("systemctl").args(["--user", "is-enabled", "lwk-backup.timer"])).is_ok() {
            read(folder("XDG_CONFIG_HOME", ".config").join("backup-every")).parse::<u32>().unwrap_or(24)
        } else {
            0
        },
    })
}

/// Disks that can be unplugged and that Linux can write on. Not the stick it runs from.
fn disks(list: &Value) -> Vec<Value> {
    let mut all = Vec::new();
    for disk in list["blockdevices"].as_array().into_iter().flatten() {
        let parts = disk["children"].as_array().cloned().unwrap_or_else(|| vec![disk.clone()]);
        let system = |p: &Value| {
            p["mountpoints"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|m| !m.starts_with("/media/") && !m.starts_with("/run/media/"))
        };
        if parts.iter().any(system) || system(disk) {
            continue;
        }
        for p in &parts {
            let (Some(id), Some(kind)) = (p["uuid"].as_str(), p["fstype"].as_str()) else { continue };
            if p["hotplug"] != true || !["ext4", "btrfs", "xfs", "exfat", "vfat", "ntfs"].contains(&kind) {
                continue;
            }
            let name =
                [&p["label"], &disk["model"]].iter().find_map(|n| n.as_str().map(str::trim).filter(|n| !n.is_empty()).map(String::from));
            all.push(json!({ "id": id, "name": name.unwrap_or_else(|| "A disk without a name".into()), "size": p["size"] }));
        }
    }
    all
}

pub fn act(what: &str, id: &str) -> Result<(), String> {
    match what {
        "use" => run(Command::new(TOOL).args(["use", id])).map(drop).map_err(short),
        "now" => {
            Command::new(TOOL).arg("now").stdin(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string()).map(|mut c| {
                std::thread::spawn(move || c.wait());
            })
        }
        "open" => {
            run(Command::new(TOOL).arg("open")).map_err(short)?;
            Command::new("lwkexplorer").arg(shown().join("copies/days")).stdin(Stdio::null()).spawn().map_err(|e| e.to_string()).map(
                |mut c| {
                    std::thread::spawn(move || c.wait());
                },
            )
        }
        "every" if matches!(id, "0" | "6" | "24" | "168") => run(Command::new(TOOL).args(["every", id])).map(drop).map_err(short),
        _ => Err("no such thing".into()),
    }
}

/// What the tool says, without its name.
fn short(e: String) -> String {
    e.lines().last().unwrap_or("").trim_start_matches("lwk-backup: ").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_disks_that_can_be_unplugged() {
        let part = |id: &str, kind: &str, hot: bool, at: Value| json!({ "uuid": id, "label": null, "fstype": kind, "size": 5, "mountpoints": [at], "hotplug": hot });
        let list = json!({ "blockdevices": [
            { "model": "Inside", "mountpoints": [null], "children": [part("aaaa", "ntfs", false, Value::Null)] },
            { "model": "The stick", "mountpoints": [null], "children": [part("bbbb", "iso9660", true, json!("/run/live/medium")), part("cccc", "vfat", true, Value::Null)] },
            { "model": " Passport ", "mountpoints": [null], "children": [part("dddd", "exfat", true, json!("/media/moon/x")), part("eeee", "crypto_LUKS", true, Value::Null)] },
            { "uuid": "ffff", "label": "Whole", "model": null, "fstype": "ext4", "size": 7, "mountpoints": [null], "hotplug": true },
        ] });
        let found = disks(&list);
        assert_eq!(found, [json!({ "id": "dddd", "name": "Passport", "size": 5 }), json!({ "id": "ffff", "name": "Whole", "size": 7 })]);
        assert!(disks(&Value::Null).is_empty());
        assert_eq!(short("x\nlwk-backup: That is no disk.".into()), "That is no disk.");
    }
}

//! Writes down every five minutes how full the battery is and how much came and
//! went over the internet, for the history in LwkMonitor. It stays on this PC.

use crate::settings::Settings;
use crate::status;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{env, fs, thread};

const EVERY: u64 = 300;
/// A month.
const KEPT: u64 = 31 * 86_400;

fn file() -> PathBuf {
    let own = env::var_os("XDG_STATE_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    own.unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/state")).join("lwkos/history")
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Runs on a thread of its own, as the disk may have to wake up for it.
pub fn keep() {
    let file = file();
    let (mut last, mut tidied) = (0, 0);
    loop {
        let now = now();
        // The time of the day and not how long it ran, so that it goes on right after a sleep.
        if now < last || now - last >= EVERY {
            last = now;
            if Settings::load().history {
                if now < tidied || now - tidied > 86_400 {
                    tidied = now;
                    tidy(&file, now);
                }
                if let Err(e) = add(&file, &line(now, Path::new("/sys/class"))) {
                    eprintln!("lwkshell cannot keep the history: {e}");
                }
            } else {
                let _ = fs::remove_file(&file);
            }
        }
        thread::sleep(Duration::from_secs(20));
    }
}

/// `when start in out percent plugged`. The bytes are those since the PC was switched on, and `start` tells which time that was.
fn line(now: u64, class: &Path) -> String {
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    let (mut down, mut up) = (0, 0);
    for card in fs::read_dir(class.join("net")).into_iter().flatten().flatten().map(|e| e.path()) {
        // Only real cards, or what goes through a tunnel would count twice.
        if card.join("device").exists() {
            let count = |n: &str| fs::read_to_string(card.join("statistics").join(n)).ok().and_then(|t| t.trim().parse::<u64>().ok());
            down += count("rx_bytes").unwrap_or(0);
            up += count("tx_bytes").unwrap_or(0);
        }
    }
    let (percent, cable) = match status::battery(&class.join("power_supply")) {
        Some((p, cable)) => (p.to_string(), u8::from(cable)),
        None => ("-".into(), 1),
    };
    format!("{now} {} {down} {up} {percent} {cable}\n", boot.get(..8).unwrap_or("-"))
}

fn add(file: &Path, line: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::OpenOptions::new().append(true).create(true).open(file)?.write_all(line.as_bytes())
}

/// What is older than a month goes.
fn tidy(file: &Path, now: u64) {
    let Ok(text) = fs::read_to_string(file) else { return };
    let young = |l: &&str| l.split(' ').next().and_then(|t| t.parse::<u64>().ok()).is_some_and(|t| t + KEPT >= now);
    let left: String = text.lines().filter(young).flat_map(|l| [l, "\n"]).collect();
    if left.len() < text.len() {
        let new = file.with_extension("new");
        let _ = fs::write(&new, left).and_then(|()| fs::rename(&new, file));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_for_each_look() {
        let dir = env::temp_dir().join(format!("lwk-diary-{}", std::process::id()));
        let put = |name: &str, text: &str| {
            let file = dir.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        for (card, real) in [("wlan0", true), ("tun0", false)] {
            put(&format!("net/{card}/statistics/rx_bytes"), "5000\n");
            put(&format!("net/{card}/statistics/tx_bytes"), "70\n");
            if real {
                put(&format!("net/{card}/device/vendor"), "x");
            }
        }
        assert!(line(9, &dir).ends_with(" 5000 70 - 1\n"));
        put("power_supply/BAT0/type", "Battery\n");
        put("power_supply/BAT0/capacity", "81\n");
        put("power_supply/BAT0/status", "Discharging\n");
        let one = line(40 * 86_400, &dir);
        assert!(one.starts_with("3456000 ") && one.ends_with(" 5000 70 81 0\n"), "{one}");

        let file = dir.join("state/history");
        for l in ["5 a 1 1 50 0\n", "nonsense\n", &one] {
            add(&file, l).unwrap();
        }
        tidy(&file, 40 * 86_400);
        assert_eq!(fs::read_to_string(&file).unwrap(), one);
        fs::remove_dir_all(dir).unwrap();
    }
}

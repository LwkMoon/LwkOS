//! How the PC is doing: processor, memory, disk, internet, graphics, battery
//! and heat. What the hardware does not tell stays out. Nothing is guessed.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

pub fn read(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok().map(|t| t.trim().to_string())
}

fn number(path: impl AsRef<Path>) -> Option<f64> {
    read(path)?.parse().ok()
}

fn inside(folder: &str) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    all.sort();
    all
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn round(n: f64) -> f64 {
    (n * 10.0).round() / 10.0
}

// ---- Processor ---------------------------------------------------------------

/// All the time that went by, and what of it nothing was done. The first is the whole processor, the others are its cores.
fn ticks(stat: &str) -> Vec<(u64, u64)> {
    let lines = stat.lines().take_while(|l| l.starts_with("cpu"));
    lines
        .map(|l| {
            let n: Vec<u64> = l
                .split_whitespace()
                .skip(1)
                .filter_map(|n| n.parse().ok())
                .collect();
            // The time of guests is already in the first two.
            (
                n.iter().take(8).sum(),
                n.get(3).copied().unwrap_or(0) + n.get(4).copied().unwrap_or(0),
            )
        })
        .collect()
}

fn busy(before: (u64, u64), now: (u64, u64)) -> f64 {
    let all = now.0.saturating_sub(before.0);
    if all == 0 {
        0.0
    } else {
        round(100.0 - now.1.saturating_sub(before.1).min(all) as f64 / all as f64 * 100.0)
    }
}

/// How fast the fastest core runs right now, in GHz.
fn speed() -> Option<f64> {
    let cores = inside("/sys/devices/system/cpu");
    let fastest = cores
        .iter()
        .filter_map(|c| number(c.join("cpufreq/scaling_cur_freq")))
        .reduce(f64::max)
        .map(|khz| khz / 1e6);
    let said = || {
        let info = read("/proc/cpuinfo")?;
        let all = info
            .lines()
            .filter(|l| l.starts_with("cpu MHz"))
            .filter_map(|l| l.rsplit(' ').next()?.parse::<f64>().ok());
        all.reduce(f64::max).map(|mhz| mhz / 1e3)
    };
    fastest
        .or_else(said)
        .map(|ghz| (ghz * 100.0).round() / 100.0)
}

fn model() -> String {
    let info = read("/proc/cpuinfo").unwrap_or_default();
    let line = info
        .lines()
        .find(|l| l.starts_with("model name"))
        .and_then(|l| l.split_once(": "))
        .map_or("", |l| l.1);
    line.replace("(R)", "")
        .replace("(TM)", "")
        .replace("CPU ", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The processor's own thermometer, or else the hottest one there is.
fn heat() -> Option<f64> {
    let good = |t: &f64| (1.0..130.0).contains(t);
    let zones: Vec<(String, f64)> = inside("/sys/class/thermal")
        .iter()
        .filter_map(|z| Some((read(z.join("type"))?, number(z.join("temp"))? / 1000.0)))
        .filter(|z| good(&z.1))
        .collect();
    if let Some(z) = zones.iter().find(|z| z.0 == "x86_pkg_temp") {
        return Some(z.1.round());
    }
    let chips = inside("/sys/class/hwmon");
    let own = chips.iter().filter(|h| {
        read(h.join("name"))
            .is_some_and(|n| ["coretemp", "k10temp", "zenpower"].contains(&n.as_str()))
    });
    let chip = own
        .filter_map(|h| number(h.join("temp1_input")))
        .map(|t| t / 1000.0)
        .find(good);
    chip.or_else(|| zones.iter().map(|z| z.1).reduce(f64::max))
        .map(f64::round)
}

fn fan() -> Option<f64> {
    inside("/sys/class/hwmon")
        .iter()
        .filter_map(|h| number(h.join("fan1_input")))
        .reduce(f64::max)
}

// ---- Memory, disk, internet --------------------------------------------------

fn memory(info: &str) -> Value {
    let of = |name: &str| {
        let line = info
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'));
        line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok())
            .unwrap_or(0)
            * 1024
    };
    let (total, free) = (of("MemTotal"), of("MemAvailable"));
    json!({
        "total": total,
        "used": total.saturating_sub(free),
        "kept": free.saturating_sub(of("MemFree")),
        "swap": of("SwapTotal").saturating_sub(of("SwapFree")),
        "swapTotal": of("SwapTotal"),
    })
}

/// Bytes read and written by the real drives, not by what is built on top of them.
fn drives(stats: &str) -> (u64, u64) {
    let real = |name: &str| {
        !["loop", "ram", "zram", "dm-", "md", "sr", "fd"]
            .iter()
            .any(|p| name.starts_with(p))
    };
    let mut sum = (0, 0);
    for l in stats.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if !f
            .get(2)
            .is_some_and(|n| real(n) && Path::new("/sys/block").join(n).exists())
        {
            continue;
        }
        let of = |i: usize| f.get(i).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) * 512;
        sum = (sum.0 + of(5), sum.1 + of(9));
    }
    sum
}

/// Bytes that came in and went out, over real connections.
fn wires(stats: &str, real: impl Fn(&str) -> bool) -> (u64, u64) {
    let mut sum = (0, 0);
    for (name, rest) in stats.lines().filter_map(|l| l.split_once(':')) {
        let n: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        if let (true, Some(down), Some(up)) = (real(name.trim()), n.first(), n.get(8)) {
            sum = (sum.0 + down, sum.1 + up);
        }
    }
    sum
}

/// How full the drives are.
fn space() -> Value {
    let said = Command::new("df")
        .args([
            "-B1",
            "--output=source,size,avail,target",
            "-x",
            "tmpfs",
            "-x",
            "devtmpfs",
            "-x",
            "efivarfs",
        ])
        .output();
    let text = said
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    rooms(&text)
}

fn rooms(df: &str) -> Value {
    let mut seen: Vec<String> = Vec::new();
    let mut all: Vec<Value> = Vec::new();
    for l in df.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        let (Some(from), Some(size), Some(free)) = (
            f.first(),
            f.get(1).and_then(|n| n.parse::<u64>().ok()),
            f.get(2).and_then(|n| n.parse::<u64>().ok()),
        ) else {
            continue;
        };
        let at = f.get(3..).unwrap_or_default().join(" ");
        if at.starts_with("/boot")
            || at.starts_with("/run/live")
            || at.starts_with("/usr/lib/live")
            || seen.iter().any(|s| s == from)
            || size == 0
        {
            continue;
        }
        seen.push((*from).to_string());
        all.push(json!({ "at": at, "size": size, "free": free }));
    }
    json!(all)
}

// ---- Graphics and battery ----------------------------------------------------

/// Intel only tells how long its graphics slept, AMD how busy they are.
fn graphics() -> Option<(Option<f64>, Option<u64>, Option<f64>)> {
    let cards = inside("/sys/class/drm");
    let card = cards.iter().find(|c| {
        let n = name(c);
        n.strip_prefix("card")
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    })?;
    let busy = number(card.join("device/gpu_busy_percent"));
    let slept = number(card.join("power/rc6_residency_ms"))
        .or_else(|| number(card.join("gt/gt0/rc6_residency_ms")))
        .map(|ms| ms as u64);
    let mhz = number(card.join("gt_act_freq_mhz"));
    (busy.is_some() || slept.is_some() || mhz.is_some()).then_some((busy, slept, mhz))
}

fn battery() -> Value {
    let Some(b) = inside("/sys/class/power_supply").into_iter().find(|b| {
        read(b.join("type")).as_deref() == Some("Battery")
            && read(b.join("scope")).as_deref() != Some("Device")
    }) else {
        return Value::Null;
    };
    let of = |n: &str| number(b.join(n));
    let volts = of("voltage_now").map(|v| v / 1e6);
    let watts = of("power_now")
        .map(|p| p / 1e6)
        .or_else(|| Some(of("current_now")? / 1e6 * volts?))
        .map(f64::abs);
    // In watt hours. Some only count the charge.
    let holds = |n: &str| {
        of(&format!("energy_{n}"))
            .map(|e| e / 1e6)
            .or_else(|| Some(of(&format!("charge_{n}"))? / 1e6 * volts?))
    };
    let (now, full, new) = (holds("now"), holds("full"), holds("full_design"));
    let how = read(b.join("status")).unwrap_or_default();
    let left = match (how.as_str(), watts.filter(|w| *w > 0.3)) {
        ("Discharging", Some(w)) => now.map(|n| n / w * 60.0),
        ("Charging", Some(w)) => {
            Some((full.unwrap_or(0.0) - now.unwrap_or(0.0)).max(0.0) / w * 60.0)
        }
        _ => None,
    };
    json!({
        "percent": of("capacity"),
        "how": how.to_lowercase(),
        "watts": watts.map(round),
        "minutes": left.map(f64::round).filter(|m| *m < 6000.0),
        "health": full.zip(new).map(|(f, n)| (f / n * 100.0).round()).filter(|h| (1.0..=130.0).contains(h)),
        "cycles": of("cycle_count").filter(|c| *c > 0.0),
    })
}

// ---- One look ----------------------------------------------------------------

struct Before {
    at: Instant,
    ticks: Vec<(u64, u64)>,
    disk: (u64, u64),
    net: (u64, u64),
    slept: Option<u64>,
}

#[derive(Default)]
pub struct Pulse {
    before: Option<Before>,
    model: String,
    space: Option<(Instant, Value)>,
    /// How much time the whole processor had since the last look.
    pub spent: u64,
    pub seconds: f64,
}

impl Pulse {
    pub fn look(&mut self) -> Value {
        if self.model.is_empty() {
            self.model = model();
        }
        let virtual_ones = inside("/sys/devices/virtual/net")
            .iter()
            .map(|p| name(p))
            .collect::<Vec<_>>();
        let graphics = graphics();
        let now = Before {
            at: Instant::now(),
            ticks: ticks(&read("/proc/stat").unwrap_or_default()),
            disk: drives(&read("/proc/diskstats").unwrap_or_default()),
            net: wires(&read("/proc/net/dev").unwrap_or_default(), |n| {
                !virtual_ones.iter().any(|v| v == n)
            }),
            slept: graphics.and_then(|g| g.1),
        };
        let was = self.before.as_ref();
        let seconds = was.map_or(0.0, |b| now.at.duration_since(b.at).as_secs_f64());
        let rate = |now: u64, then: u64| {
            if seconds > 0.0 {
                (now.saturating_sub(then) as f64 / seconds).round()
            } else {
                0.0
            }
        };
        let then = was.map(|b| b.ticks.clone()).unwrap_or_default();
        let cores: Vec<f64> = now
            .ticks
            .iter()
            .enumerate()
            .map(|(i, n)| then.get(i).map_or(0.0, |t| busy(*t, *n)))
            .collect();
        let (disk, net) = (
            was.map_or(now.disk, |b| b.disk),
            was.map_or(now.net, |b| b.net),
        );
        let awake = was
            .and_then(|b| b.slept)
            .zip(now.slept)
            .filter(|_| seconds > 0.0)
            .map(|(a, b)| {
                round(
                    (100.0 - b.saturating_sub(a) as f64 / (seconds * 1000.0) * 100.0)
                        .clamp(0.0, 100.0),
                )
            });
        self.spent = now
            .ticks
            .first()
            .map_or(0, |n| n.0)
            .saturating_sub(then.first().map_or(0, |t| t.0));
        self.seconds = seconds;
        if self
            .space
            .as_ref()
            .is_none_or(|s| s.0.elapsed().as_secs() > 30)
        {
            self.space = Some((Instant::now(), space()));
        }
        let load = read("/proc/loadavg").unwrap_or_default();
        let up = read("/proc/uptime")
            .and_then(|t| t.split(' ').next()?.parse::<f64>().ok())
            .unwrap_or(0.0);
        let look = json!({
            "cpu": {
                "all": cores.first().copied().unwrap_or(0.0), "cores": cores.get(1..).unwrap_or_default(), "ghz": speed(),
                "model": self.model, "heat": heat(), "fan": fan(), "load": load.split(' ').next().and_then(|n| n.parse::<f64>().ok()),
            },
            "memory": memory(&read("/proc/meminfo").unwrap_or_default()),
            "disk": { "read": rate(now.disk.0, disk.0), "write": rate(now.disk.1, disk.1), "rooms": self.space.as_ref().map(|s| &s.1) },
            "net": { "down": rate(now.net.0, net.0), "up": rate(now.net.1, net.1), "gotAll": now.net.0, "sentAll": now.net.1 },
            "graphics": graphics.map(|g| json!({ "busy": g.0, "awake": awake, "mhz": g.2 })),
            "battery": battery(),
            "up": up.round(),
        });
        self.before = Some(now);
        look
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_busy_it_was() {
        let a = ticks("cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 50 0 25 400 25 0 0 0 0 0\nintr 5");
        let b = ticks("cpu  150 0 100 850 100 0 0 0 0 0\ncpu0 50 0 25 500 25 0 0 0 0 0\nintr 9");
        assert_eq!(
            (a.len(), busy(a[0], b[0]), busy(a[1], b[1])),
            (2, 50.0, 0.0)
        );
        assert_eq!(busy(a[0], a[0]), 0.0);
    }

    #[test]
    fn memory_in_bytes() {
        let m = memory(
            "MemTotal: 8000 kB\nMemFree: 1000 kB\nMemAvailable: 5000 kB\nSwapTotal: 100 kB\nSwapFree: 60 kB",
        );
        assert_eq!(
            (m["used"].as_u64(), m["kept"].as_u64(), m["swap"].as_u64()),
            (Some(3_072_000), Some(4_096_000), Some(40_960))
        );
    }

    #[test]
    fn only_real_connections_count() {
        let text = "Inter-| Receive\n face |bytes\n    lo: 500 1 0 0 0 0 0 0 500 1 0 0 0 0 0 0\n  wlan0: 1000 1 0 0 0 0 0 0 200 1 0 0 0 0 0 0";
        assert_eq!(wires(text, |n| n != "lo"), (1000, 200));
    }

    #[test]
    fn each_drive_once() {
        let df = "Filesystem 1B-blocks Avail Mounted on\n/dev/sda2 1000 400 /\n/dev/sda2 1000 400 /home\n/dev/sda1 100 90 /boot/efi\n/dev/sdb1 50 20 /media/lwk/MY STICK\n";
        let r = rooms(df);
        assert_eq!(
            (r.as_array().map(Vec::len), r[1]["at"].as_str()),
            (Some(2), Some("/media/lwk/MY STICK"))
        );
    }

    #[test]
    fn a_look_at_this_pc() {
        let mut p = Pulse::default();
        p.look();
        std::thread::sleep(std::time::Duration::from_millis(120));
        let look = p.look();
        assert!(look["memory"]["total"].as_u64().is_some_and(|n| n > 0));
        assert!(
            look["cpu"]["all"]
                .as_f64()
                .is_some_and(|n| (0.0..=100.0).contains(&n))
        );
        assert!(p.spent > 0);
    }
}

//! "What is wrong with my PC?" Looks at everything that usually is, and
//! changes nothing. The page puts it into words.

use crate::pc::said;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::thread;
use std::time::Duration;

/// How busy the processor was: all of it, and what of that it did nothing.
fn ticks(stat: &str) -> Option<(u64, u64)> {
    let all: Vec<u64> = stat.lines().next()?.split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
    Some((all.iter().take(8).sum(), all.get(3)? + all.get(4)?))
}

/// The name of a program, its time on the processor, and its memory in pages.
fn program(stat: &str) -> Option<(String, u64, u64)> {
    // A name can have spaces and brackets of its own.
    let (open, close) = (stat.find('(')?, stat.rfind(')')?);
    let rest: Vec<&str> = stat.get(close + 2..)?.split(' ').collect();
    let number = |i: usize| rest.get(i).and_then(|n| n.parse::<u64>().ok());
    Some((stat.get(open + 1..close)?.to_string(), number(11)? + number(12)?, number(21)?))
}

type Programs = HashMap<String, (u64, u64)>;

/// All programs. Several with one name count as one.
fn programs() -> Programs {
    let mut all = Programs::new();
    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
        if !e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Some((name, time, pages)) = fs::read_to_string(e.path().join("stat")).ok().as_deref().and_then(program) {
            let sum = all.entry(name).or_default();
            *sum = (sum.0 + time, sum.1 + pages);
        }
    }
    all
}

/// One number of /proc/meminfo, in megabytes.
fn memory(info: &str, name: &str) -> u64 {
    let line = info.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'));
    line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024
}

fn number(path: impl AsRef<std::path::Path>) -> Option<f64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The hottest part, in degrees.
fn heat() -> Option<f64> {
    let zones = fs::read_dir("/sys/class/thermal").ok()?.flatten().map(|e| e.path().join("temp"));
    zones.filter_map(number).map(|t| t / 1000.0).filter(|t| (1.0..130.0).contains(t)).reduce(f64::max)
}

/// How much of what the battery once held it still holds, in percent.
fn wear() -> Option<f64> {
    fs::read_dir("/sys/class/power_supply").ok()?.flatten().find_map(|e| {
        let of = |kind: &str| Some(number(e.path().join(format!("{kind}_full")))? / number(e.path().join(format!("{kind}_full_design")))?);
        of("energy").or_else(|| of("charge")).map(|p| (p * 100.0).round()).filter(|p| (1.0..=130.0).contains(p))
    })
}

/// The first word of each line.
fn firsts(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.split_whitespace().next()).map(str::to_string).collect()
}

/// What crashed since yesterday, each program once.
fn crashes(list: &str) -> Vec<String> {
    let all: Vec<Value> = serde_json::from_str(list).unwrap_or_default();
    let mut names: Vec<String> = all.iter().filter_map(|c| c["exe"].as_str()?.rsplit('/').next().map(str::to_string)).collect();
    names.sort();
    names.dedup();
    names
}

pub fn look() -> Value {
    let stat = || fs::read_to_string("/proc/stat").ok().as_deref().and_then(ticks);
    let (was, before) = (stat(), programs());
    thread::sleep(Duration::from_millis(1500));
    let (is, after) = (stat(), programs());
    let (mut busy, mut hog) = (0.0, Value::Null);
    if let (Some(a), Some(b)) = (was, is) {
        let all = b.0.saturating_sub(a.0).max(1) as f64;
        busy = 100.0 - (b.1.saturating_sub(a.1) as f64 / all * 100.0);
        let used = |(name, now): (&String, &(u64, u64))| before.get(name).map(|then| (name.clone(), now.0.saturating_sub(then.0)));
        if let Some((name, time)) = after.iter().filter_map(used).max_by_key(|p| p.1) {
            hog = json!({ "name": name, "percent": (time as f64 / all * 100.0).round() });
        }
    }
    let info = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let eater = after.iter().max_by_key(|p| p.1.1).map(|(name, p)| json!({ "name": name, "mb": p.1 * 4096 / 1_048_576 }));
    let units =
        |who: &[&str]| said("systemctl", &[who, &["--failed", "--no-legend", "--plain"]].concat()).map(|t| firsts(&t)).unwrap_or_default();
    let failed = [units(&[]), units(&["--user"])].concat();
    json!({
        "busy": busy.round(),
        "hog": hog,
        "memory": { "all": memory(&info, "MemTotal"), "free": memory(&info, "MemAvailable") },
        "eater": eater,
        "heat": heat().map(f64::round),
        "wear": wear(),
        "net": said("nmcli", &["-t", "-f", "CONNECTIVITY", "general"]).map(|t| t.trim().to_string()),
        "failed": failed,
        "crashed": said("coredumpctl", &["list", "--since=-1d", "--no-pager", "--json=short"]).map(|t| crashes(&t)).unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_how_busy_it_is() {
        assert_eq!(ticks("cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2"), Some((1000, 850)));
        assert_eq!(ticks(""), None);
        let stat = "42 (Web (Content) 1) S 1 2 3 0 -1 4 5 6 7 8 30 12 0 0 20 0 9 0 100 9999 777 1844";
        assert_eq!(program(stat), Some(("Web (Content) 1".into(), 42, 777)));
        assert_eq!(program("nonsense"), None);
    }

    #[test]
    fn reads_memory_and_crashes() {
        assert_eq!(memory("MemTotal:       8000000 kB\nMemAvailable:   2048000 kB\n", "MemAvailable"), 2000);
        assert_eq!(crashes(r#"[{"exe":"/usr/bin/foot"},{"exe":"/usr/bin/foot"},{"exe":null}]"#), ["foot"]);
        assert!(crashes("No coredumps found.").is_empty());
    }
}

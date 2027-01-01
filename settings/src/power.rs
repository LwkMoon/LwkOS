//! How full the battery gets, and how well the PC slept.

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const SUPPLY: &str = "/sys/class/power_supply";
const KEPT: &str = "/var/lib/lwk-update/charge";
const SLEEPS: &str = "/var/lib/lwk-sleep/log";

fn word(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().to_string()
}

/// The battery of the PC, not the one of a mouse.
fn own(dir: &Path) -> Option<PathBuf> {
    let all = fs::read_dir(dir).ok()?.flatten().map(|e| e.path());
    all.filter(|b| word(b.join("type")) == "Battery" && word(b.join("scope")) != "Device").min()
}

pub fn state() -> Value {
    look(Path::new(SUPPLY), &word(KEPT), &word(SLEEPS))
}

fn look(supply: &Path, kept: &str, sleeps: &str) -> Value {
    let battery = own(supply);
    let most = battery.as_ref().and_then(|b| word(b.join("charge_control_end_threshold")).parse::<u32>().ok());
    json!({
        "battery": battery.is_some(),
        // Up to how many percent it charges. Nothing if this PC does not let the system decide that.
        "most": most.map(|m| kept.parse().unwrap_or(m)),
        "slept": sleeps.lines().rev().find_map(slept),
    })
}

/// `from to before after plugged`, the battery in tenths of a percent. What took less than five minutes tells nothing.
fn slept(line: &str) -> Option<Value> {
    let w: Vec<&str> = line.split(' ').collect();
    let (from, to) = (w.first()?.parse::<i64>().ok()?, w.get(1)?.parse::<i64>().ok()?);
    let tenths = |i: usize| w.get(i).and_then(|t| t.parse::<f64>().ok());
    let used = tenths(2).zip(tenths(3)).map(|(a, b)| ((a - b) / 10.0).max(0.0)).filter(|_| w.get(4) == Some(&"0"));
    (to - from >= 300).then(|| json!({ "to": to, "long": to - from, "used": used }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_and_the_last_sleep() {
        let dir = std::env::temp_dir().join(format!("lwk-power-{}", std::process::id()));
        let put = |name: &str, text: &str| {
            let file = dir.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        assert_eq!(look(&dir, "", ""), json!({ "battery": false, "most": null, "slept": null }));
        put("A-mouse/type", "Battery\n");
        put("A-mouse/scope", "Device\n");
        put("BAT0/type", "Battery\n");
        assert_eq!(look(&dir, "80", "")["most"], Value::Null);
        put("BAT0/charge_control_end_threshold", "100\n");
        assert_eq!(look(&dir, "", "")["most"], 100);
        let log = "1000 29800 823 791 0\n30000 30010 790 790 0\nnonsense";
        assert_eq!(look(&dir, "80", log), json!({ "battery": true, "most": 80, "slept": { "to": 29800, "long": 28800, "used": 3.2 } }));
        // On the cable, and without a battery, nobody knows what it cost.
        assert_eq!(slept("1000 29800 823 1000 1").unwrap()["used"], Value::Null);
        assert_eq!(slept("1000 29800 - - 0").unwrap()["used"], Value::Null);
        fs::remove_dir_all(dir).unwrap();
    }
}

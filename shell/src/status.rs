//! Network, sound, battery and brightness, as the menu bar shows them.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Network {
    #[default]
    Off,
    Cable,
    /// How good it is, 0 to 100.
    Wifi(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    pub network: Network,
    /// Percent, and whether it is charging.
    pub battery: Option<(u8, bool)>,
    /// 0 to 1, and whether it is muted. None without speakers.
    pub sound: Option<(f32, bool)>,
    /// 0 to 1. None if the screen cannot be dimmed.
    pub light: Option<f32>,
}

impl Status {
    /// Asks other programs, so it runs on a thread of its own.
    pub fn read() -> Self {
        Self {
            network: network(Path::new("/sys/class/net")),
            battery: battery(Path::new("/sys/class/power_supply")),
            sound: sound(),
            light: light().map(|l| l.1),
        }
    }
}

fn word(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok().map(|t| t.trim().to_string())
}

fn number(path: impl AsRef<Path>) -> Option<f32> {
    word(path)?.parse().ok()
}

fn folders(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut list: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    list.sort();
    list
}

fn network(dir: &Path) -> Network {
    let on: Vec<_> = folders(dir)
        .into_iter()
        // Only real cards: tunnels and bridges have no device.
        .filter(|d| d.join("device").exists() && word(d.join("operstate")).as_deref() == Some("up"))
        .collect();
    if let Some(card) = on.iter().find(|d| d.join("wireless").exists() || d.join("phy80211").exists()) {
        let name = card.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        return Network::Wifi(signal(&fs::read_to_string("/proc/net/wireless").unwrap_or_default(), name).unwrap_or(100));
    }
    if on.is_empty() { Network::Off } else { Network::Cable }
}

/// From a line like `wlan0: 0000   58.  -52.  -256 ...`. The best is 70.
fn signal(table: &str, card: &str) -> Option<u32> {
    let line = table.lines().find_map(|l| l.trim().strip_prefix(card)?.strip_prefix(':'))?;
    let link: f32 = line.split_whitespace().nth(1)?.trim_end_matches('.').parse().ok()?;
    Some((link / 70.0 * 100.0).clamp(0.0, 100.0) as u32)
}

/// Percent, and whether it is on the cable.
pub fn battery(dir: &Path) -> Option<(u8, bool)> {
    let own = folders(dir).into_iter().find(|d| {
        // A mouse has a battery too, and says so.
        word(d.join("type")).as_deref() == Some("Battery") && word(d.join("scope")).as_deref() != Some("Device")
    })?;
    let percent = number(own.join("capacity"))?.clamp(0.0, 100.0) as u8;
    // One that is full enough may say it is used, although the cable is in.
    let cable = folders(dir)
        .into_iter()
        .any(|d| word(d.join("type")).as_deref() == Some("Mains") && number(d.join("online")).is_some_and(|n| n > 0.0));
    Some((percent, cable || matches!(word(own.join("status")).as_deref(), Some("Charging" | "Full" | "Not charging"))))
}

fn sound() -> Option<(f32, bool)> {
    let out =
        Command::new("wpctl").args(["get-volume", "@DEFAULT_AUDIO_SINK@"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    // Without any speakers PipeWire makes one up, which nobody can hear.
    if word("/proc/asound/cards").is_none_or(|t| t.contains("no soundcards")) {
        let about =
            Command::new("wpctl").args(["inspect", "@DEFAULT_AUDIO_SINK@"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        if String::from_utf8_lossy(&about.stdout).contains("\"auto_null\"") {
            return None;
        }
    }
    volume(&String::from_utf8_lossy(&out.stdout))
}

/// `Volume: 0.45 [MUTED]`
fn volume(text: &str) -> Option<(f32, bool)> {
    let level = text.trim().strip_prefix("Volume:")?.split_whitespace().next()?.parse().ok()?;
    Some((level, text.contains("[MUTED]")))
}

pub fn set_sound(level: f32) {
    quiet("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{:.2}", level.clamp(0.0, 1.0))]);
    quiet("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]);
}

pub fn mute() {
    quiet("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]);
}

/// Turns the microphone on or off. Gives whether it is off now.
pub fn mute_mic() -> Option<bool> {
    quiet("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"]);
    let out = Command::new("wpctl").args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"]).stdin(Stdio::null()).output().ok()?;
    volume(&String::from_utf8_lossy(&out.stdout)).map(|v| v.1)
}

/// The name of the lamp, how bright it is, and its most.
fn light() -> Option<(String, f32, f32)> {
    let lamp = folders(Path::new("/sys/class/backlight")).into_iter().next()?;
    let most = number(lamp.join("max_brightness")).filter(|m| *m > 0.0)?;
    Some((lamp.file_name()?.to_str()?.into(), number(lamp.join("brightness"))? / most, most))
}

/// Never all the way down, or nobody finds the slider again.
pub fn set_light(level: f32) {
    let Some((lamp, _, most)) = light() else { return };
    let value = (level.clamp(0.04, 1.0) * most).round().max(1.0) as u32;
    let session = ["org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session"];
    let mut args = vec!["call"];
    args.extend(session);
    let value = value.to_string();
    args.extend(["SetBrightness", "ssu", "backlight", &lamp, &value]);
    quiet("busctl", &args);
}

fn quiet(program: &str, args: &[&str]) {
    let _ = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lwk-{name}-{}", std::process::id()));
        for (file, text) in files {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn signals_and_volumes() {
        let table = "Inter-| sta-|\n face | tus |\n wlan0: 0000   35.  -52.  -256        0\n";
        assert_eq!(signal(table, "wlan0"), Some(50));
        assert_eq!(signal(table, "wlan"), None);
        assert_eq!(volume("Volume: 0.45\n"), Some((0.45, false)));
        assert_eq!(volume("Volume: 1.00 [MUTED]\n"), Some((1.0, true)));
        assert_eq!(volume("no such thing"), None);
    }

    #[test]
    fn the_battery_of_the_laptop_and_not_of_the_mouse() {
        let dir = folder(
            "power",
            &[
                ("AC/type", "Mains\n"),
                ("BAT0/type", "Battery\n"),
                ("BAT0/capacity", "81\n"),
                ("BAT0/status", "Discharging\n"),
                ("A-mouse/type", "Battery\n"),
                ("A-mouse/scope", "Device\n"),
                ("A-mouse/capacity", "5\n"),
            ],
        );
        assert_eq!(battery(&dir), Some((81, false)));
        fs::write(dir.join("AC/online"), "1\n").unwrap();
        assert_eq!(battery(&dir), Some((81, true)));
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(battery(&dir), None);
    }

    #[test]
    fn cables_count_and_tunnels_do_not() {
        let dir =
            folder("net", &[("lo/operstate", "unknown"), ("tun0/operstate", "up"), ("eth0/operstate", "down"), ("eth0/device/x", "")]);
        assert_eq!(network(&dir), Network::Off);
        fs::write(dir.join("eth0/operstate"), "up\n").unwrap();
        assert_eq!(network(&dir), Network::Cable);
        fs::remove_dir_all(dir).unwrap();
    }
}

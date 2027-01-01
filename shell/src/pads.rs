//! Controllers for games: which ones are plugged in, by the names people know them by.

use std::fs;
use std::path::Path;
use std::time::SystemTime;

const SEEN: &str = "/proc/bus/input/devices";

#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    /// Where the kernel keeps it, like js0.
    pub place: String,
    pub name: String,
}

impl Pad {
    /// In percent, if it tells.
    pub fn battery(&self) -> Option<u8> {
        let all = fs::read_dir(Path::new("/sys/class/input").join(&self.place).join("device/device/power_supply")).ok()?;
        all.flatten().find_map(|d| fs::read_to_string(d.path().join("capacity")).ok()?.trim().parse().ok())
    }
}

/// Watches the folder they appear in, which costs nothing while nothing changes.
#[derive(Default)]
pub struct Pads {
    folder: Option<SystemTime>,
    all: Option<Vec<Pad>>,
}

impl Pads {
    /// Those that came, and those that left. What was there from the start is no news.
    pub fn news(&mut self) -> (Vec<Pad>, Vec<Pad>) {
        let now = fs::metadata("/dev/input").and_then(|m| m.modified()).ok();
        if now == self.folder {
            return Default::default();
        }
        self.folder = now;
        self.compare(all())
    }

    fn compare(&mut self, now: Vec<Pad>) -> (Vec<Pad>, Vec<Pad>) {
        let Some(before) = self.all.replace(now.clone()) else { return Default::default() };
        let without = |a: &[Pad], b: &[Pad]| a.iter().filter(|p| !b.contains(p)).cloned().collect();
        (without(&now, &before), without(&before, &now))
    }
}

pub fn all() -> Vec<Pad> {
    fs::read_to_string(SEEN).map(|t| read(&t)).unwrap_or_default()
}

fn read(text: &str) -> Vec<Pad> {
    text.split("\n\n").filter_map(one).collect()
}

fn one(block: &str) -> Option<Pad> {
    let line = |start: &str| block.lines().find_map(|l| l.strip_prefix(start));
    let place = line("H: Handlers=")?.split_whitespace().find(|h| h.strip_prefix("js").is_some_and(|n| n.parse::<u8>().is_ok()))?;
    let told = line("N: Name=")?.trim_matches('"').trim();
    // Some are several devices in one.
    if ["Motion Sensors", "Touchpad", "IMU", "Mouse", "Keyboard", "Consumer Control"].iter().any(|part| told.ends_with(part)) {
        return None;
    }
    // The keyboard program of LwkOS has a pointer that looks like a stick.
    if told.starts_with("keyd ") {
        return None;
    }
    let id = |key: &str| line("I: ").and_then(|l| l.split_whitespace().find_map(|w| w.strip_prefix(key))).unwrap_or("").to_lowercase();
    Some(Pad { place: place.into(), name: known(&id("Vendor="), &id("Product=")).map_or_else(|| tidy(told), Into::into) })
}

/// What is written on the box.
fn known(vendor: &str, product: &str) -> Option<&'static str> {
    Some(match (vendor, product) {
        ("054c", "0268") => "PlayStation 3 controller",
        ("054c", "05c4" | "09cc" | "0ba0") => "PlayStation 4 controller",
        ("054c", "0ce6") => "PlayStation 5 controller",
        ("054c", "0df2") => "PlayStation 5 Edge controller",
        ("057e", "2009") => "Switch Pro controller",
        ("057e", "2006") => "Joy-Con, left",
        ("057e", "2007") => "Joy-Con, right",
        ("057e", "2008" | "200e") => "Joy-Con pair",
        ("045e", "028e" | "028f" | "0291" | "0719" | "02a1") => "Xbox 360 controller",
        ("045e", "02d1" | "02dd" | "02e0" | "02e6" | "02ea" | "02fd") => "Xbox One controller",
        ("045e", "02e3" | "0b00" | "0b05") => "Xbox Elite controller",
        ("045e", "0b12" | "0b13" | "0b20") => "Xbox Series controller",
        ("28de", "1102" | "1142" | "1205") => "Steam controller",
        _ => return None,
    })
}

/// Names of the others come from their makers, and some say the same word twice.
fn tidy(name: &str) -> String {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    words.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    if words.is_empty() { "Controller".into() } else { words.join(" ").chars().take(48).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"I: Bus=0019 Vendor=0000 Product=0001 Version=0000
N: Name="Power Button"
H: Handlers=kbd event0

I: Bus=0003 Vendor=054c Product=0ce6 Version=8111
N: Name="Sony Interactive Entertainment DualSense Wireless Controller"
H: Handlers=event5 js0

I: Bus=0003 Vendor=054c Product=0ce6 Version=8111
N: Name="Sony Interactive Entertainment DualSense Wireless Controller Motion Sensors"
H: Handlers=event6 js1

I: Bus=0003 Vendor=0079 Product=0006 Version=0110
N: Name="DragonRise Inc.   Generic   USB  Joystick  "
H: Handlers=event7 js2

I: Bus=0011 Vendor=0002 Product=0008 Version=0000
N: Name="AlpsPS/2 ALPS GlidePoint"
H: Handlers=mouse1 event8

I: Bus=0003 Vendor=0fac Product=1ade Version=0000
N: Name="keyd virtual pointer"
H: Handlers=mouse2 event9 js3
"#;

    #[test]
    fn finds_controllers_and_nothing_else() {
        let names: Vec<(String, String)> = read(TEXT).into_iter().map(|p| (p.place, p.name)).collect();
        let want = [("js0", "PlayStation 5 controller"), ("js2", "DragonRise Inc. Generic USB Joystick")];
        assert_eq!(names, want.map(|(a, b)| (a.to_string(), b.to_string())));
        assert!(read("").is_empty());
    }

    #[test]
    fn only_changes_are_news() {
        let (mut pads, all) = (Pads::default(), read(TEXT));
        assert_eq!(pads.compare(all[..1].to_vec()), (vec![], vec![]));
        assert_eq!(pads.compare(all.clone()), (vec![all[1].clone()], vec![]));
        assert_eq!(pads.compare(vec![]), (vec![], all));
    }

    #[test]
    fn no_word_twice() {
        assert_eq!((tidy("Microsoft Microsoft Pad"), tidy("  ")), ("Microsoft Pad".into(), "Controller".into()));
    }
}

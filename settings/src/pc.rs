//! What belongs to the PC and not to the desktop: trackpad and mouse, the
//! languages of the keyboard, the time zone, and what is inside.

use crate::run;
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

// ---- Trackpad and mouse ------------------------------------------------------

const KWIN: &str = "org.kde.KWin";
const DEVICES: &str = "/org/kde/KWin/InputDevice";
const DEVICE: &str = "org.kde.KWin.InputDevice";
/// What can be changed, and what kind of value it is.
const CAN: [(&str, &str); 5] =
    [("naturalScroll", "b"), ("tapToClick", "b"), ("disableWhileTyping", "b"), ("leftHanded", "b"), ("pointerAcceleration", "d")];

/// Everything with a cursor, and what KWin knows about it.
fn devices() -> Vec<(String, Value)> {
    let list = run(Command::new("busctl").args([
        "--user",
        "--json=short",
        "get-property",
        KWIN,
        DEVICES,
        "org.kde.KWin.InputDeviceManager",
        "devicesSysNames",
    ]));
    let list: Value = list.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let names = list["data"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let ask = |name: &str| {
        let at = format!("{DEVICES}/{name}");
        let get = ["--user", "--json=short", "call", KWIN, &at, "org.freedesktop.DBus.Properties", "GetAll", "s", DEVICE];
        let said: Value = serde_json::from_str(&run(Command::new("busctl").args(get)).ok()?).ok()?;
        let all = said["data"][0].clone();
        (all["pointer"]["data"] == true || all["touchpad"]["data"] == true).then_some((at, all))
    };
    names.filter_map(ask).collect()
}

fn of_kind(all: &Value, kind: &str) -> bool {
    (all["touchpad"]["data"] == true) == (kind == "touchpad")
}

/// The first one of each kind speaks for all of them.
pub fn pads() -> Value {
    let all = devices();
    let mut out = json!({});
    for kind in ["touchpad", "mouse"] {
        if let Some((_, d)) = all.iter().find(|(_, d)| of_kind(d, kind)) {
            out[kind] = json!({ "name": d["name"]["data"] });
            for (what, _) in CAN {
                out[kind][what] = d[what]["data"].clone();
            }
        }
    }
    out
}

pub fn set_pad(kind: &str, what: &str, value: &Value) -> Result<(), String> {
    let (what, sort) = CAN.into_iter().find(|c| c.0 == what).ok_or("no such setting")?;
    let value = match (sort, value) {
        ("b", Value::Bool(on)) => on.to_string(),
        ("d", v) => v.as_f64().ok_or("not a number")?.clamp(-1.0, 1.0).to_string(),
        _ => return Err("not a switch".into()),
    };
    for (at, _) in devices().into_iter().filter(|(_, d)| of_kind(d, kind)) {
        run(Command::new("busctl").args(["--user", "--", "set-property", KWIN, &at, DEVICE, what, sort, &value]))?;
    }
    Ok(())
}

// ---- Keyboard ----------------------------------------------------------------

/// X, and with it KWin, has room for so many.
const MOST: usize = 4;

fn config(name: &str) -> PathBuf {
    let home = || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config");
    env::var_os("XDG_CONFIG_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(home).join(name)
}

/// The value of a key in one group of a file like KDE's.
fn read(text: &str, group: &str, key: &str) -> String {
    let mut here = false;
    for line in text.lines() {
        if let Some(name) = line.trim().strip_prefix('[') {
            here = name.trim_end_matches(']') == group;
        } else if let Some((k, v)) = line.split_once('=').filter(|_| here) {
            if k.trim() == key {
                return v.trim().into();
            }
        }
    }
    String::new()
}

/// "us" and "", or "us" and "dvorak", as "us" and "us(dvorak)".
fn joined(layouts: &str, variants: &str) -> Vec<String> {
    let mut variants = variants.split(',');
    let one = |l: &str| match variants.next().unwrap_or("") {
        "" => l.to_string(),
        v => format!("{l}({v})"),
    };
    layouts.split(',').filter(|l| !l.is_empty()).map(one).collect()
}

fn apart(id: &str) -> Option<(&str, &str)> {
    let (layout, variant) = match id.split_once('(') {
        Some((l, v)) => (l, v.strip_suffix(')')?),
        None => (id, ""),
    };
    let good = |t: &str| t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
    (!layout.is_empty() && good(layout) && good(variant)).then_some((layout, variant))
}

pub fn keys() -> Value {
    let text = fs::read_to_string(config("kxkbrc")).unwrap_or_default();
    let mut list = joined(&read(&text, "Layout", "LayoutList"), &read(&text, "Layout", "VariantList"));
    if list.is_empty() {
        let system = fs::read_to_string("/etc/default/keyboard").unwrap_or_default();
        let word =
            |key: &str| system.lines().find_map(|l| l.strip_prefix(key)).map(|v| v.trim_matches('"').to_string()).unwrap_or_default();
        list = joined(&word("XKBLAYOUT="), &word("XKBVARIANT="));
    }
    if list.is_empty() {
        list.push("us".into());
    }
    json!(list)
}

pub fn set_keys(list: &[&str]) -> Result<(), String> {
    let parts: Vec<(&str, &str)> = list.iter().filter_map(|id| apart(id)).take(MOST).collect();
    if parts.is_empty() || parts.len() != list.len() {
        return Err(format!("One to {MOST} keyboards."));
    }
    let row = |f: fn(&(&str, &str)) -> String| parts.iter().map(f).collect::<Vec<_>>().join(",");
    for (key, value) in [("LayoutList", row(|p| p.0.into())), ("VariantList", row(|p| p.1.into())), ("Use", "true".into())] {
        run(Command::new("kwriteconfig6").args(["--file", "kxkbrc", "--group", "Layout", "--key", key, &value]))?;
    }
    run(Command::new("busctl").args(["--user", "emit", "/Layouts", "org.kde.keyboard", "reloadConfig"])).map(drop)
}

pub fn layouts() -> Value {
    json!(names(&fs::read_to_string("/usr/share/X11/xkb/rules/evdev.lst").unwrap_or_default()))
}

/// "  pk              Urdu (Pakistan)", and "  dvorak          us: English (Dvorak)".
fn names(text: &str) -> Vec<(String, String)> {
    let (mut part, mut out) = ("", Vec::new());
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("! ") {
            part = name.trim();
        } else if let Some((id, name)) = line.trim().split_once(char::is_whitespace) {
            let name = name.trim();
            match part {
                "layout" if id != "custom" => out.push((id.to_string(), name.to_string())),
                "variant" => out.extend(name.split_once(": ").map(|(l, name)| (format!("{l}({id})"), name.to_string()))),
                _ => {}
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

// ---- Time --------------------------------------------------------------------

pub fn zone() -> String {
    run(Command::new("timedatectl").args(["show", "-p", "Timezone", "--value"])).unwrap_or_default()
}

pub fn set_zone(name: &str) -> Result<(), String> {
    let good = !name.is_empty() && !name.starts_with(['-', '/']) && !name.contains("..");
    if !good || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-+".contains(&b)) {
        return Err("There is no such time zone.".into());
    }
    run(Command::new("timedatectl").args(["--no-ask-password", "set-timezone", name])).map(drop)
}

// ---- Printers ----------------------------------------------------------------

/// All that CUPS finds by itself, in the network and on the cable.
pub fn printers() -> Value {
    let list = run(Command::new("lpstat").arg("-e")).unwrap_or_default();
    let first = run(Command::new("lpstat").arg("-d")).unwrap_or_default();
    json!({
        "list": list.lines().map(str::trim).filter(|n| !n.is_empty()).collect::<Vec<_>>(),
        "first": first.rsplit_once(": ").map(|(_, n)| n.trim()),
    })
}

pub fn print(what: &str, name: &str) -> Result<(), String> {
    // Only one that is there, so a name can never be something else.
    if !printers()["list"].as_array().into_iter().flatten().any(|n| n == name) {
        return Err("That printer is not there any more.".into());
    }
    match what {
        "first" => run(Command::new("lpoptions").args(["-d", name])).map(drop),
        "test" => run(Command::new("lp").args(["-d", name, "-t", "LwkOS", "/usr/share/cups/data/default-testpage.pdf"])).map(drop),
        _ => Err("no such thing".into()),
    }
}

// ---- What is inside ----------------------------------------------------------

pub fn about() -> Value {
    let read = |path: &str| fs::read_to_string(path).map(|t| t.trim().to_string()).unwrap_or_default();
    let after = |text: &str, key: &str| {
        text.lines().find_map(|l| l.strip_prefix(key)).map(|v| v.trim_start_matches([':', '=', ' ', '\t']).trim_matches('"').to_string())
    };
    let (system, cpu, memory) = (read("/etc/os-release"), read("/proc/cpuinfo"), read("/proc/meminfo"));
    let maker = read("/sys/class/dmi/id/sys_vendor");
    let model = read("/sys/class/dmi/id/product_name");
    let graphics = run(Command::new("lspci").arg("-mm")).unwrap_or_default();
    let graphics: Vec<String> =
        graphics.lines().filter(|l| ["VGA", "3D", "Display"].iter().any(|k| l.contains(k))).filter_map(card).collect();
    let disk = rustix::fs::statvfs("/").ok().map(|d| (d.f_blocks * d.f_frsize, d.f_bavail * d.f_frsize));
    json!({
        "system": after(&system, "PRETTY_NAME"),
        "machine": if model.starts_with(&maker) { model } else { format!("{maker} {model}").trim().to_string() },
        "processor": after(&cpu, "model name"),
        "threads": cpu.lines().filter(|l| l.starts_with("processor")).count(),
        "memory": after(&memory, "MemTotal").and_then(|m| m.split(' ').next()?.parse::<u64>().ok()).map(|kib| kib * 1024),
        "graphics": graphics,
        "disk": disk.map(|d| d.0),
        "free": disk.map(|d| d.1),
        "kernel": read("/proc/sys/kernel/osrelease"),
        "on": read("/proc/uptime").split('.').next().and_then(|s| s.parse::<u64>().ok()),
        "stick": read("/proc/cmdline").split(' ').any(|w| w == "boot=live"),
    })
}

/// 00:02.0 "VGA compatible controller" "Intel Corporation" "HD Graphics 5500" -r09 "Dell" "..."
fn card(line: &str) -> Option<String> {
    let mut parts = line.split('"').skip(1).step_by(2).skip(1);
    let (maker, name) = (parts.next()?, parts.next()?);
    let maker = maker.split(' ').next()?.trim_end_matches(',');
    // The name people know is in brackets.
    let name = name.rsplit_once('[').map_or(name, |n| n.1.trim_end_matches(']'));
    Some(format!("{maker} {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboards_there_and_back() {
        let text = "[Other]\nLayoutList=de\n[Layout]\nLayoutList=us,pk,us\nVariantList=,,dvorak\nUse=true\n";
        assert_eq!(joined(&read(text, "Layout", "LayoutList"), &read(text, "Layout", "VariantList")), ["us", "pk", "us(dvorak)"]);
        assert_eq!((apart("us(dvorak)"), apart("pk")), (Some(("us", "dvorak")), Some(("pk", ""))));
        assert!(apart("us;x").is_none() && apart("").is_none() && apart("us(x").is_none());
        assert!(set_keys(&[]).is_err() && set_keys(&["us", "$(x)"]).is_err());
    }

    #[test]
    fn all_layouts_with_their_names() {
        let list = names(
            "! model\n  pc105  Generic\n\n! layout\n  us              English (US)\n  pk  Urdu (Pakistan)\n  custom  x\n\n! variant\n  dvorak  us: English (Dvorak)\n",
        );
        let list: Vec<(&str, &str)> = list.iter().map(|l| (l.0.as_str(), l.1.as_str())).collect();
        assert_eq!(list, [("us(dvorak)", "English (Dvorak)"), ("us", "English (US)"), ("pk", "Urdu (Pakistan)")]);
    }

    #[test]
    fn graphics_by_the_name_people_know() {
        assert_eq!(
            card(r#"00:02.0 "VGA compatible controller" "Intel Corporation" "HD Graphics 5500" -r09 "Dell" "Device 062a""#).unwrap(),
            "Intel HD Graphics 5500"
        );
        assert_eq!(card(r#"01:00.0 "3D controller" "NVIDIA Corporation" "GM108M [GeForce 840M]" "" """#).unwrap(), "NVIDIA GeForce 840M");
    }

    #[test]
    fn wrong_values_change_nothing() {
        assert!(set_pad("mouse", "enabled", &json!(false)).is_err() && set_pad("mouse", "leftHanded", &json!(3)).is_err());
        assert!(set_zone("../etc").is_err() && set_zone("--help").is_err() && set_zone("").is_err());
    }
}

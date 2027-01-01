//! A second screen or a TV: beside this one, showing the same, or alone.
//! KWin finds it by itself. `kscreen-doctor` tells KWin what to do with it.

use serde_json::Value;
use std::io;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// More room, with the windows on both.
    Beside,
    /// The same picture on all of them.
    Same,
    /// Only the one that was plugged in.
    Other,
    /// Only the one of the laptop.
    Own,
}

impl Way {
    pub fn name(self) -> &'static str {
        match self {
            Way::Beside => "Side by side",
            Way::Same => "Same picture",
            Way::Other => "Only the other",
            Way::Own => "Only this one",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Way::Beside => Way::Same,
            Way::Same => Way::Other,
            Way::Other => Way::Own,
            Way::Own => Way::Beside,
        }
    }
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "beside" => Way::Beside,
            "same" => Way::Same,
            "other" => Way::Other,
            "own" => Way::Own,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Mode {
    id: String,
    size: (i64, i64),
    hertz: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    name: String,
    on: bool,
    at: (i64, i64),
    scale: f64,
    mode: Option<Mode>,
    modes: Vec<Mode>,
    /// The one it likes best.
    best: Option<Mode>,
}

impl Screen {
    /// Built into the laptop.
    fn own(&self) -> bool {
        ["eDP", "LVDS", "DSI"].iter().any(|start| self.name.starts_with(start))
    }
}

pub fn read() -> io::Result<Vec<Screen>> {
    let said = Command::new("kscreen-doctor").arg("--json").stdin(Stdio::null()).stderr(Stdio::null()).output()?;
    let said: Value = serde_json::from_slice(&said.stdout)?;
    Ok(sorted(&said))
}

/// The one of the laptop comes first.
fn sorted(said: &Value) -> Vec<Screen> {
    let pair = |v: &Value, a: &str, b: &str| Some((v[a].as_i64()?, v[b].as_i64()?));
    let id = |v: &Value| v.as_str().map(String::from).or_else(|| v.as_i64().map(|n| n.to_string()));
    let mode = |m: &Value| Some(Mode { id: id(&m["id"])?, size: pair(&m["size"], "width", "height")?, hertz: m["refreshRate"].as_f64()? });
    let all = said["outputs"].as_array().into_iter().flatten().filter(|o| o["connected"].as_bool() != Some(false));
    let mut all: Vec<Screen> = all
        .filter_map(|o| {
            let modes: Vec<Mode> = o["modes"].as_array()?.iter().filter_map(mode).collect();
            let find = |wanted: Option<String>| modes.iter().find(|m| Some(&m.id) == wanted.as_ref()).cloned();
            Some(Screen {
                name: o["name"].as_str()?.into(),
                on: o["enabled"].as_bool()?,
                at: pair(&o["pos"], "x", "y").unwrap_or_default(),
                scale: o["scale"].as_f64().filter(|s| *s > 0.0).unwrap_or(1.0),
                mode: find(id(&o["currentModeId"])),
                best: find(o["preferredModes"].get(0).and_then(id)),
                modes,
            })
        })
        .collect();
    all.sort_by_key(|s| !s.own());
    all
}

/// How they are arranged now. None: there is only one.
pub fn way(all: &[Screen]) -> Option<Way> {
    let (first, others) = all.split_first().filter(|(_, o)| !o.is_empty())?;
    Some(match (first.on, others.iter().find(|s| s.on)) {
        (true, Some(other)) if first.at == other.at => Way::Same,
        (true, Some(_)) => Way::Beside,
        (false, _) => Way::Other,
        (true, None) => Way::Own,
    })
}

/// The words for `kscreen-doctor`.
fn orders(all: &[Screen], way: Way) -> Vec<String> {
    let Some((first, others)) = all.split_first().filter(|(_, o)| !o.is_empty()) else { return Vec::new() };
    let mut words = Vec::new();
    let mut say = |s: &Screen, what: &str| words.push(format!("output.{}.{what}", s.name));
    let mut on = |s: &Screen, mode: Option<&Mode>, x: i64| {
        say(s, "enable");
        if let Some(mode) = mode {
            say(s, &format!("mode.{}", mode.id));
        }
        say(s, &format!("position.{x},0"));
    };
    let usual = |s: &Screen| s.best.clone().or_else(|| s.mode.clone());
    match way {
        Way::Beside => {
            let mut x = 0;
            for s in all {
                let mode = usual(s);
                on(s, mode.as_ref(), x);
                x += mode.map_or(1920, |m| (m.size.0 as f64 / s.scale).ceil() as i64);
            }
        }
        Way::Same => {
            // The largest picture that all of them can show.
            let fits = |m: &&Mode| others.iter().all(|o| o.modes.iter().any(|n| n.size == m.size));
            let size = first.modes.iter().filter(fits).map(|m| m.size).max_by_key(|s| s.0 * s.1);
            for s in all {
                let same = s.modes.iter().filter(|m| Some(m.size) == size).max_by(|a, b| a.hertz.total_cmp(&b.hertz));
                on(s, same.or(usual(s).as_ref()), 0);
            }
        }
        Way::Other => {
            others.iter().for_each(|s| on(s, usual(s).as_ref(), 0));
            say(first, "disable");
        }
        Way::Own => {
            on(first, usual(first).as_ref(), 0);
            others.iter().for_each(|s| say(s, "disable"));
        }
    }
    words
}

/// Arranges them, and tells how they are afterwards.
pub fn arrange(way: Way) -> io::Result<Vec<Screen>> {
    let words = orders(&read()?, way);
    if words.is_empty() {
        return Err(io::Error::other("there is only one screen"));
    }
    let done = Command::new("kscreen-doctor").args(&words).stdin(Stdio::null()).stdout(Stdio::null()).status()?;
    if done.success() { read() } else { Err(io::Error::other(format!("kscreen-doctor {}: {done}", words.join(" ")))) }
}

/// How large everything is on the main screen, in percent.
pub fn size() -> io::Result<u32> {
    main(&read()?).map(percent).ok_or_else(|| io::Error::other("there is no screen"))
}

fn main(all: &[Screen]) -> Option<&Screen> {
    all.iter().find(|s| s.on)
}

fn percent(s: &Screen) -> u32 {
    (s.scale * 100.0).round() as u32
}

/// Everything larger or smaller on the main screen. Gives what it is afterwards.
pub fn enlarge(to: u32) -> io::Result<u32> {
    let words = larger(&read()?, to)?;
    let mut now = size()?;
    // While the desktop is still busy with the last change it ignores the next one.
    for pause in [0, 400, 900, 1500] {
        std::thread::sleep(std::time::Duration::from_millis(pause));
        let done = Command::new("kscreen-doctor").args(&words).stdin(Stdio::null()).stdout(Stdio::null()).status()?;
        now = size()?;
        if now == to {
            return Ok(now);
        }
        eprintln!("kscreen-doctor {}: {done}, and it is {now}", words.join(" "));
    }
    Ok(now)
}

fn larger(all: &[Screen], to: u32) -> io::Result<Vec<String>> {
    if !(100..=300).contains(&to) {
        return Err(io::Error::other("Between 100 and 300 percent."));
    }
    let mut all = all.to_vec();
    let Some(s) = all.iter_mut().find(|s| s.on) else { return Err(io::Error::other("there is no screen")) };
    s.scale = f64::from(to) / 100.0;
    // Windows need some room, or their buttons end up outside.
    if s.mode.as_ref().is_some_and(|m| (m.size.0 as f64 / s.scale) < 800.0 || (m.size.1 as f64 / s.scale) < 500.0) {
        return Err(io::Error::other("That is too large for this screen."));
    }
    let mut words = vec![format!("output.{}.scale.{}", s.name, s.scale)];
    // The one beside it has to move.
    if way(&all) == Some(Way::Beside) {
        words.extend(orders(&all, Way::Beside));
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn some(tv: (i64, bool)) -> Vec<Screen> {
        let mode = |id: &str, w, h| json!({"id": id, "size": {"width": w, "height": h}, "refreshRate": 60.0});
        sorted(&json!({"outputs": [
            {"name": "HDMI-A-1", "enabled": tv.1, "connected": true, "pos": {"x": tv.0, "y": 0}, "scale": 1.0, "currentModeId": "4",
             "preferredModes": ["4"], "modes": [mode("4", 3840, 2160), mode("5", 1920, 1080), mode("6", 1280, 720)]},
            {"name": "eDP-1", "enabled": true, "connected": true, "pos": {"x": 0, "y": 0}, "scale": 1.5, "currentModeId": "1",
             "preferredModes": ["1"], "modes": [mode("1", 1366, 768), mode("2", 1280, 720)]},
            {"name": "DP-1", "enabled": false, "connected": false, "modes": []}
        ]}))
    }

    #[test]
    fn everything_larger() {
        let all = some((1366, true));
        assert_eq!(main(&all).map(percent), Some(150));
        let words = larger(&all, 125).unwrap();
        assert_eq!(words[0], "output.eDP-1.scale.1.25");
        assert!(words.contains(&"output.HDMI-A-1.position.1093,0".to_string()), "{words:?}");
        assert_eq!(larger(&all[..1], 100).unwrap(), ["output.eDP-1.scale.1"]);
        assert!(larger(&all, 200).is_err() && larger(&all, 20).is_err() && larger(&[], 100).is_err());
    }

    #[test]
    fn the_laptop_comes_first() {
        let all = some((1366, true));
        assert_eq!(all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["eDP-1", "HDMI-A-1"]);
        assert_eq!((way(&all), way(&some((0, true))), way(&some((0, false)))), (Some(Way::Beside), Some(Way::Same), Some(Way::Own)));
        assert_eq!(way(&all[..1]), None);
    }

    #[test]
    fn words_for_every_way() {
        let all = some((0, false));
        let say = |way| orders(&all, way).join(" ").replace("output.", "").replace("HDMI-A-1", "tv").replace("eDP-1", "own");
        // 1366 pixels at one and a half times the size.
        assert_eq!(say(Way::Beside), "own.enable own.mode.1 own.position.0,0 tv.enable tv.mode.4 tv.position.911,0");
        assert_eq!(say(Way::Same), "own.enable own.mode.2 own.position.0,0 tv.enable tv.mode.6 tv.position.0,0");
        assert_eq!(say(Way::Other), "tv.enable tv.mode.4 tv.position.0,0 own.disable");
        assert_eq!(say(Way::Own), "own.enable own.mode.1 own.position.0,0 tv.disable");
        assert!(orders(&all[..1], Way::Same).is_empty());
        let mut way = Way::Beside;
        (0..4).for_each(|_| way = way.next());
        assert_eq!(way, Way::Beside);
    }
}

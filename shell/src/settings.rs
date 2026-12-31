//! What is switched on. Kept in `~/.config/lwkos/settings.json`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU8, Ordering};
use std::{env, fs, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glass {
    Solid,
    Frost,
    Bend,
}

impl Glass {
    pub fn name(self) -> &'static str {
        match self {
            Glass::Solid => "solid",
            Glass::Frost => "frost",
            Glass::Bend => "bend",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        [Glass::Solid, Glass::Frost, Glass::Bend].into_iter().find(|g| g.name() == s)
    }
    pub fn next(self) -> Self {
        match self {
            Glass::Bend => Glass::Frost,
            Glass::Frost => Glass::Solid,
            Glass::Solid => Glass::Bend,
        }
    }
}

/// Missing entries get their default, so old files keep working.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub glass: Glass,
    pub cursor_light: bool,
    pub halo: bool,
    pub swell: bool,
    pub labels: bool,
    pub dots: bool,
    pub clock: bool,
    pub top_bar: bool,
    pub title: bool,
    pub date: bool,
    pub percent: bool,
    pub seconds: bool,
    /// Icons of apps in the menu bar.
    pub tray: bool,
    /// The Windows key works as Command.
    pub mac_keys: bool,
    /// Close, minimise and maximise are on the left of a window.
    pub buttons_left: bool,
    /// Screenshots go to the clipboard too, not only to the folder.
    pub shot_copy: bool,
    /// The lower corners of the screen show all windows, or those of one app.
    pub corners: bool,
    /// Fetches the covers that players only give an address for.
    pub covers: bool,
    /// The list of what was copied.
    pub clipboard: bool,
    /// Files can be dropped on the notch.
    pub files: bool,
    pub stars: bool,
    pub notch: bool,
    pub wave: bool,
    pub pops: bool,
    pub notices: bool,
    pub quiet: bool,
    pub auto_hide: bool,
    /// A picture, `eclipse`, or nothing for the one LwkOS comes with.
    pub wallpaper: String,
    /// The ids of the apps that stay in the dock.
    pub pinned: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            glass: Glass::Bend,
            cursor_light: true,
            halo: true,
            swell: true,
            labels: true,
            dots: true,
            clock: false,
            top_bar: true,
            title: true,
            date: true,
            percent: true,
            seconds: false,
            tray: true,
            mac_keys: true,
            buttons_left: true,
            shot_copy: true,
            corners: false,
            covers: true,
            clipboard: true,
            files: true,
            stars: true,
            notch: true,
            wave: true,
            pops: true,
            notices: true,
            quiet: false,
            auto_hide: true,
            wallpaper: String::new(),
            pinned: ["foot", "btop"].map(String::from).into(),
        }
    }
}

/// The pages of the switches.
pub const PAGES: [&str; 4] = ["Look", "Dock", "Menu bar", "Notch"];
pub const NOTCH_PAGE: usize = 3;

/// Every switch: its name in the file, what the panel calls it, and its page.
pub const SWITCHES: [(&str, &str, usize); 26] = [
    ("cursor_light", "Light under the cursor", 0),
    ("halo", "Gold halo", 0),
    ("stars", "Stars around the eclipse", 0),
    ("mac_keys", "Keys like on a Mac", 0),
    ("buttons_left", "Window buttons on the left", 0),
    ("shot_copy", "Copy screenshots as well", 0),
    ("corners", "All windows from the lower corners", 0),
    ("swell", "Swelling icons", 1),
    ("labels", "Names over the icons", 1),
    ("dots", "Dots under open apps", 1),
    ("clock", "Clock in the dock", 1),
    ("top_bar", "Menu bar at the top", 2),
    ("title", "Window title", 2),
    ("date", "Date", 2),
    ("percent", "Battery percentage", 2),
    ("seconds", "Seconds", 2),
    ("tray", "Icons of apps", 2),
    ("notch", "Notch", NOTCH_PAGE),
    ("wave", "Moving bars with music", NOTCH_PAGE),
    ("covers", "Album covers from the internet", NOTCH_PAGE),
    ("clipboard", "Remember what was copied", NOTCH_PAGE),
    ("files", "Shelf for files", NOTCH_PAGE),
    ("pops", "Pop-ups for sound, battery, Wi-Fi", NOTCH_PAGE),
    ("notices", "Pop-ups for notifications", NOTCH_PAGE),
    ("quiet", "Do not disturb", NOTCH_PAGE),
    ("auto_hide", "Hide it behind windows", NOTCH_PAGE),
];

/// What `lwk` can tell the running desktop.
pub const WORDS: [&str; 19] = [
    "launcher",
    "switches",
    "drive",
    "notch",
    "louder",
    "quieter",
    "mute",
    "mic",
    "brighter",
    "darker",
    "play",
    "next",
    "previous",
    "wifi",
    "quit",
    "hide",
    "screenshot",
    "snip",
    "capture",
];

impl Settings {
    pub fn switch(&mut self, name: &str) -> Option<&mut bool> {
        Some(match name {
            "cursor_light" => &mut self.cursor_light,
            "halo" => &mut self.halo,
            "swell" => &mut self.swell,
            "labels" => &mut self.labels,
            "dots" => &mut self.dots,
            "clock" => &mut self.clock,
            "top_bar" => &mut self.top_bar,
            "title" => &mut self.title,
            "date" => &mut self.date,
            "percent" => &mut self.percent,
            "seconds" => &mut self.seconds,
            "tray" => &mut self.tray,
            "mac_keys" => &mut self.mac_keys,
            "buttons_left" => &mut self.buttons_left,
            "shot_copy" => &mut self.shot_copy,
            "stars" => &mut self.stars,
            "notch" => &mut self.notch,
            "wave" => &mut self.wave,
            "covers" => &mut self.covers,
            "clipboard" => &mut self.clipboard,
            "files" => &mut self.files,
            "corners" => &mut self.corners,
            "pops" => &mut self.pops,
            "notices" => &mut self.notices,
            "quiet" => &mut self.quiet,
            "auto_hide" => &mut self.auto_hide,
            _ => return None,
        })
    }

    pub fn load() -> Self {
        fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// Written next to the file and then moved, so it is never half there.
    pub fn save(&self) -> io::Result<()> {
        let path = path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let new = path.with_extension("new");
        fs::write(&new, serde_json::to_string_pretty(self)?)?;
        fs::rename(new, path)
    }

    /// Hands the glass and the frames of the windows to KWin.
    pub fn apply(&self) {
        let set = |group: &str, key: &str, value: &str| {
            quiet(Command::new("kwriteconfig6").args(["--file", "kwinrc", "--group", group, "--key", key, value]));
        };
        // Only when it has changed: this makes KWin read everything again.
        static LEFT: AtomicU8 = AtomicU8::new(2);
        if LEFT.swap(self.buttons_left.into(), Ordering::Relaxed) != u8::from(self.buttons_left) {
            let (left, right) = if self.buttons_left { ("XIA", "") } else { ("", "IAX") };
            set("org.kde.kdecoration2", "ButtonsOnLeft", left);
            set("org.kde.kdecoration2", "ButtonsOnRight", right);
            quiet(Command::new("dbus-send").args([
                "--session",
                "--type=method_call",
                "--dest=org.kde.KWin",
                "/KWin",
                "org.kde.KWin.reconfigure",
            ]));
        }
        set("Effect-lwkglass", "Level", &(self.glass as i32).to_string());
        set("Effect-lwkglass", "CursorLight", if self.cursor_light { "true" } else { "false" });
        set("Effect-lwkviews", "Corners", if self.corners { "true" } else { "false" });
        for effect in ["string:lwkglass", "string:lwkviews"] {
            let call =
                ["--session", "--type=method_call", "--dest=org.kde.KWin", "/Effects", "org.kde.kwin.Effects.reconfigureEffect", effect];
            quiet(Command::new("dbus-send").args(call));
        }
    }
}

fn quiet(command: &mut Command) {
    if let Err(e) = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        eprintln!("could not run {:?}: {e}", command.get_program());
    }
}

/// Everything LwkOS remembers is in here.
pub fn dir() -> PathBuf {
    let home = || PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let config = env::var_os("XDG_CONFIG_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| home().join(".config"));
    config.join("lwkos")
}

pub fn path() -> PathBuf {
    dir().join("settings.json")
}

/// Tells the desktop. Gives the exit code.
fn said(word: &str) -> i32 {
    match crate::menu::tell(word) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("The desktop does not answer: {e}");
            1
        }
    }
}

/// `lwk`, the command. Gives the exit code.
pub fn command(args: &[String]) -> i32 {
    let mut s = Settings::load();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words[..] {
        [] | ["list"] => {
            println!("{:<14} {}", "glass", s.glass.name());
            for (name, ..) in SWITCHES {
                println!("{name:<14} {}", if s.switch(name).is_some_and(|on| *on) { "on" } else { "off" });
            }
            return 0;
        }
        [state @ ("on" | "off"), name] => match s.switch(name) {
            Some(on) => *on = state == "on",
            None => {
                eprintln!("There is no switch called {name}. `lwk list` shows them all.");
                return 2;
            }
        },
        ["glass", level] => match Glass::parse(level) {
            Some(g) => s.glass = g,
            None => {
                eprintln!("Glass can be bend, frost or solid.");
                return 2;
            }
        },
        ["wallpaper", "eclipse"] => s.wallpaper = "eclipse".into(),
        ["wallpaper", file] => match std::fs::canonicalize(file).ok().and_then(|f| f.to_str().map(String::from)) {
            Some(f) => s.wallpaper = f,
            None => {
                eprintln!("There is no picture {file}.");
                return 2;
            }
        },
        ["shelf", _] if !s.files => {
            eprintln!("The shelf is switched off. `lwk on files` turns it on.");
            return 2;
        }
        ["shelf", file] => match std::fs::canonicalize(file).ok().and_then(|f| f.to_str().map(String::from)) {
            Some(f) => return said(&format!("shelf {f}")),
            None => {
                eprintln!("There is no file {file}.");
                return 2;
            }
        },
        [word] if WORDS.contains(&word) => return said(word),
        ["reset"] => s = Settings::default(),
        _ => {
            eprintln!(
                "lwk list\nlwk on <switch>\nlwk off <switch>\nlwk glass bend|frost|solid\nlwk wallpaper <picture>|eclipse\nlwk shelf <file>\nlwk reset\nlwk {}",
                WORDS.join("|")
            );
            return 2;
        }
    }
    if let Err(e) = s.save() {
        eprintln!("Could not save the settings: {e}");
        return 1;
    }
    s.apply();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_switch_exists_and_turns() {
        for (name, ..) in SWITCHES {
            let mut s = Settings::default();
            let on = s.switch(name).unwrap_or_else(|| panic!("no switch {name}"));
            *on = !*on;
            assert_ne!(s, Settings::default(), "{name}");
        }
        assert!(Settings::default().switch("nothing").is_none());
    }

    #[test]
    fn old_and_new_files_can_be_read() {
        let s: Settings = serde_json::from_str(r#"{"glass":"frost","later":1}"#).unwrap();
        assert_eq!(s, Settings { glass: Glass::Frost, ..Settings::default() });
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), s);
    }

    #[test]
    fn glass_goes_round() {
        let mut g = Glass::Bend;
        for _ in 0..3 {
            assert_eq!(Glass::parse(g.name()), Some(g));
            g = g.next();
        }
        assert_eq!(g, Glass::Bend);
    }
}

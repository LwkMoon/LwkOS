//! What is switched on. Kept in `~/.config/lwkos/settings.json`.

use crate::apps;
use crate::frames;
use crate::icons;
use crate::look;
use crate::motion::CALM;
use crate::reel;
use crate::screens::{self, Way};
use crate::status;
use crate::theme;
use crate::tint;
use crate::today::{self, Place};
use crate::wallpaper;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Icons {
    #[default]
    Original,
    Theme,
}

/// Warmer colors, so the eyes get tired less.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Night {
    Off,
    Evening,
    Always,
}

/// How much the PC may use. The names are ours, the work is done by power-profiles-daemon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Power {
    Quiet,
    #[default]
    Normal,
    Fast,
}

impl Power {
    const ALL: [(Power, &str, &str); 3] =
        [(Power::Quiet, "quiet", "power-saver"), (Power::Normal, "normal", "balanced"), (Power::Fast, "fast", "performance")];

    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|p| p.1 == s).map(|p| p.0)
    }
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % 3].0
    }
    fn set(self) {
        const AT: [&str; 6] = [
            "set-property",
            "org.freedesktop.UPower.PowerProfiles",
            "/org/freedesktop/UPower/PowerProfiles",
            "org.freedesktop.UPower.PowerProfiles",
            "ActiveProfile",
            "s",
        ];
        quiet(Command::new("busctl").args(AT).arg(Self::ALL[self as usize].2));
    }
}

/// A game fills the screen, and game mode is on.
pub static PLAYS: AtomicBool = AtomicBool::new(false);

/// Everything the PC has, or only what the picked mode gives it. Waits until that is done.
fn run_at(mode: Option<Power>) {
    let speed = |word: &str| {
        quiet(Command::new("systemctl").args(["--no-ask-password", "start", &format!("lwk-speed@{word}.service")]));
    };
    match mode {
        // The processor is let go last and taken back first, or the other one is refused.
        None => {
            Power::Fast.set();
            speed("full");
        }
        Some(mode) => {
            speed("own");
            mode.set();
        }
    }
}

impl Night {
    pub fn name(self) -> &'static str {
        match self {
            Night::Off => "off",
            Night::Evening => "evening",
            Night::Always => "always",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        [Night::Off, Night::Evening, Night::Always].into_iter().find(|n| n.name() == s)
    }
    pub fn next(self) -> Self {
        match self {
            Night::Off => Night::Evening,
            Night::Evening => Night::Always,
            Night::Always => Night::Off,
        }
    }
}

/// `19:30` as KWin wants it.
fn clock(text: &str) -> Option<String> {
    let (h, m) = text.split_once(':')?;
    let (h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then(|| format!("{h:02}{m:02}"))
}

/// How everything looks, under a name of yours.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub name: String,
    pub glass: Glass,
    pub accent: String,
    pub icons: Icons,
    pub wallpaper: String,
    pub live: bool,
    pub stars: bool,
    pub halo: bool,
}

/// Missing entries get their default, so old files keep working.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub glass: Glass,
    /// `#6fa8ff`, which takes the place of gold everywhere. Empty is Gold Moon.
    pub accent: String,
    /// The icons of apps as their makers drew them, or in the color of LwkOS.
    pub icons: Icons,
    /// The wallpaper moves.
    pub live: bool,
    /// Looks that were given a name.
    pub looks: Vec<Look>,
    pub night: Night,
    pub power: Power,
    /// Asks for the password after a break. Off on a stick, which has nothing to protect.
    pub lock: bool,
    /// After so many minutes without you the screen goes dark. Zero is never.
    pub rest: u32,
    /// When the evening begins, and when it is over.
    pub night_from: String,
    pub night_to: String,
    /// 1000 is like a candle, 6500 like daylight.
    pub night_warmth: u32,
    pub cursor_light: bool,
    pub halo: bool,
    pub swell: bool,
    /// The dock leaves its place to a window that is maximised.
    pub aside: bool,
    /// Over an app in full screen it comes up at the lower edge as well.
    pub over_full: bool,
    /// The windows of an app, over its icon.
    pub peek: bool,
    pub labels: bool,
    pub dots: bool,
    pub clock: bool,
    pub top_bar: bool,
    pub title: bool,
    pub date: bool,
    pub percent: bool,
    pub seconds: bool,
    /// Half past seven in the evening is 7:30 PM, not 19:30.
    pub twelve: bool,
    /// Icons of apps in the menu bar.
    pub tray: bool,
    /// A light while an app uses the microphone or the camera.
    pub watch: bool,
    /// The Windows key works as Command.
    pub mac_keys: bool,
    /// Less motion.
    pub calm: bool,
    /// What was open before a restart opens again.
    pub again: bool,
    /// Close, minimise and maximise are on the left of a window.
    pub buttons_left: bool,
    /// Screenshots go to the clipboard too, not only to the folder.
    pub shot_copy: bool,
    /// One app in the middle, all others on the left.
    pub stage: bool,
    /// Lwk, who lives on the desktop.
    pub buddy: bool,
    /// Quiet, awake and fast while a game fills the screen.
    pub gaming: bool,
    /// Says which controller was plugged in.
    pub pads: bool,
    /// The phone in the same Wi-Fi. Off, nothing listens for one.
    pub phone: bool,
    /// What the two share.
    pub phone_notes: bool,
    pub phone_clip: bool,
    pub phone_files: bool,
    pub phone_pause: bool,
    /// The phone is a touchpad and a keyboard for this PC.
    pub phone_pad: bool,
    /// Its screen in a window: whether its sound comes along, and whether it goes dark itself.
    pub phone_sound: bool,
    pub phone_dark: bool,
    /// How smooth a game runs, in the notch.
    pub fps: bool,
    pub fps_style: frames::Style,
    /// Picture in picture goes into a corner and stays over everything.
    pub pip: bool,
    /// The cards on the desktop.
    pub day: bool,
    pub calendar: bool,
    pub music: bool,
    pub battery: bool,
    pub cards_right: bool,
    pub sounds: bool,
    pub downloads: bool,
    pub find_projects: bool,
    /// The battery and the internet of the last month, for LwkMonitor.
    pub history: bool,
    /// On the charger nothing is saved, whatever the mode says.
    pub full: bool,
    /// Every folder in one of these is a project.
    pub projects: Vec<String>,
    /// What a recording hears.
    pub record_sound: bool,
    pub record_mic: bool,
    /// The lower corners of the screen show all windows, or those of one app.
    pub corners: bool,
    /// A window that is dragged to an edge fills half of the screen.
    pub snap: bool,
    /// Fetches the covers that players only give an address for.
    pub covers: bool,
    /// The list of what was copied.
    pub clipboard: bool,
    /// A video or a file that was copied as a link can be downloaded right away.
    pub offer: bool,
    /// Files can be dropped on the notch.
    pub files: bool,
    /// Files that are dragged with Ctrl open a ring to turn them into something else.
    pub ring: bool,
    /// The page with the weather and the year on GitHub.
    pub today: bool,
    /// Tells when a build on GitHub is through.
    pub builds: bool,
    /// Where the weather is asked for. Nothing until somebody types a city.
    pub place: Option<Place>,
    pub fahrenheit: bool,
    /// Whose year and whose builds are shown.
    pub github: String,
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
            accent: String::new(),
            icons: Icons::Original,
            live: false,
            looks: Vec::new(),
            night: Night::Off,
            power: Power::Normal,
            lock: !live(),
            rest: 10,
            night_from: "19:00".into(),
            night_to: "06:00".into(),
            night_warmth: 4000,
            cursor_light: true,
            halo: true,
            swell: true,
            aside: true,
            over_full: true,
            peek: true,
            labels: true,
            dots: true,
            clock: false,
            top_bar: true,
            title: true,
            date: true,
            percent: true,
            seconds: false,
            twelve: false,
            tray: true,
            watch: true,
            mac_keys: true,
            calm: false,
            again: true,
            buttons_left: true,
            shot_copy: true,
            day: true,
            calendar: false,
            music: true,
            battery: true,
            cards_right: false,
            sounds: true,
            downloads: true,
            find_projects: true,
            history: true,
            full: true,
            projects: ["~/Projects", "~/Code", "~/Developer", "~/Documents/GitHub"].map(String::from).to_vec(),
            record_sound: true,
            record_mic: false,
            corners: false,
            snap: true,
            stage: false,
            buddy: true,
            gaming: true,
            pads: true,
            phone: false,
            phone_notes: true,
            phone_clip: true,
            phone_files: true,
            phone_pause: true,
            phone_pad: false,
            phone_sound: true,
            phone_dark: false,
            fps: false,
            fps_style: frames::Style::Line,
            pip: true,
            covers: true,
            clipboard: true,
            offer: false,
            files: true,
            ring: true,
            today: true,
            builds: true,
            place: None,
            fahrenheit: false,
            github: String::new(),
            stars: true,
            notch: true,
            wave: true,
            pops: true,
            notices: true,
            quiet: false,
            auto_hide: true,
            wallpaper: String::new(),
            pinned: ["lwkexplorer", "foot", "lwkmonitor", "lwkstore", "lwksettings"].map(String::from).into(),
        }
    }
}

/// The pages of the switches.
pub const PAGES: [&str; 5] = ["Look", "Dock", "Bar", "Notch", "More"];
pub const NOTCH_PAGE: usize = 3;
pub const MORE_PAGE: usize = 4;

/// Every switch: its name in the file, what the panel calls it, and its page.
pub const SWITCHES: [(&str, &str, usize); 58] = [
    ("cursor_light", "Light under the cursor", 0),
    ("halo", "Gold halo", 0),
    ("stars", "Stars around the eclipse", 0),
    ("live", "Living wallpaper", 0),
    ("mac_keys", "Keys like on a Mac", 0),
    ("calm", "Less motion", 0),
    ("again", "Open my apps again after a restart", 0),
    ("buttons_left", "Window buttons on the left", 0),
    ("lock", "Password after a break", 0),
    ("corners", "All windows from the lower corners", 0),
    ("aside", "Out of the way of large windows", 1),
    ("over_full", "Dock over full screen", 1),
    ("peek", "Open windows on hover", 1),
    ("swell", "Swelling icons", 1),
    ("labels", "Names over the icons", 1),
    ("dots", "Dots under open apps", 1),
    ("clock", "Clock in the dock", 1),
    ("downloads", "Downloads, sorted", 1),
    ("top_bar", "Menu bar at the top", 2),
    ("title", "Window title", 2),
    ("date", "Date", 2),
    ("percent", "Battery percentage", 2),
    ("seconds", "Seconds", 2),
    ("twelve", "Clock with AM and PM", 2),
    ("tray", "Icons of apps", 2),
    ("watch", "Light for camera and microphone", 2),
    ("notch", "Notch", NOTCH_PAGE),
    ("wave", "Moving bars with music", NOTCH_PAGE),
    ("covers", "Album covers from the internet", NOTCH_PAGE),
    ("clipboard", "Remember what was copied", NOTCH_PAGE),
    ("offer", "Offer to download copied links", NOTCH_PAGE),
    ("files", "Shelf for files", NOTCH_PAGE),
    ("today", "Weather and GitHub", NOTCH_PAGE),
    ("fahrenheit", "Fahrenheit", NOTCH_PAGE),
    ("pops", "Pop-ups for sound, battery, Wi-Fi", NOTCH_PAGE),
    ("notices", "Pop-ups for notifications", NOTCH_PAGE),
    ("quiet", "Do not disturb", NOTCH_PAGE),
    ("auto_hide", "Hide it behind windows", NOTCH_PAGE),
    ("gaming", "Game mode", NOTCH_PAGE),
    ("fps", "FPS in games", NOTCH_PAGE),
    ("pads", "Controllers", NOTCH_PAGE),
    ("phone", "Phone", NOTCH_PAGE),
    ("ring", "Ring to turn files, with Ctrl", MORE_PAGE),
    ("buddy", "Lwk, the buddy", MORE_PAGE),
    ("day", "Clock and weather on the desktop", MORE_PAGE),
    ("calendar", "Calendar on the desktop", MORE_PAGE),
    ("music", "Music on the desktop", MORE_PAGE),
    ("battery", "Battery on the desktop", MORE_PAGE),
    ("cards_right", "All of them on the right", MORE_PAGE),
    ("sounds", "Sounds", MORE_PAGE),
    ("find_projects", "Projects in the launcher", MORE_PAGE),
    ("builds", "Pop-ups for builds on GitHub", MORE_PAGE),
    ("history", "History of battery and internet", MORE_PAGE),
    ("full", "Full power on the charger", MORE_PAGE),
    ("snap", "Snap windows at the edges", MORE_PAGE),
    ("stage", "Stage Manager", MORE_PAGE),
    ("pip", "Small videos in the corner", MORE_PAGE),
    ("shot_copy", "Copy screenshots as well", MORE_PAGE),
];

/// What `lwk` can tell the running desktop.
pub const WORDS: [&str; 29] = [
    "launcher",
    "lock",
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
    "color",
    "emoji",
    "record",
    "text",
    "buddy",
    "talk",
    "translate",
    "dictate",
    "read",
];

impl Settings {
    pub fn switch(&mut self, name: &str) -> Option<&mut bool> {
        Some(match name {
            "cursor_light" => &mut self.cursor_light,
            "halo" => &mut self.halo,
            "live" => &mut self.live,
            "swell" => &mut self.swell,
            "aside" => &mut self.aside,
            "over_full" => &mut self.over_full,
            "peek" => &mut self.peek,
            "builds" => &mut self.builds,
            "labels" => &mut self.labels,
            "dots" => &mut self.dots,
            "clock" => &mut self.clock,
            "top_bar" => &mut self.top_bar,
            "title" => &mut self.title,
            "date" => &mut self.date,
            "percent" => &mut self.percent,
            "seconds" => &mut self.seconds,
            "twelve" => &mut self.twelve,
            "tray" => &mut self.tray,
            "watch" => &mut self.watch,
            "lock" => &mut self.lock,
            "mac_keys" => &mut self.mac_keys,
            "calm" => &mut self.calm,
            "again" => &mut self.again,
            "buttons_left" => &mut self.buttons_left,
            "shot_copy" => &mut self.shot_copy,
            "day" => &mut self.day,
            "calendar" => &mut self.calendar,
            "music" => &mut self.music,
            "battery" => &mut self.battery,
            "cards_right" => &mut self.cards_right,
            "sounds" => &mut self.sounds,
            "downloads" => &mut self.downloads,
            "find_projects" => &mut self.find_projects,
            "history" => &mut self.history,
            "full" => &mut self.full,
            "record_sound" => &mut self.record_sound,
            "record_mic" => &mut self.record_mic,
            "stars" => &mut self.stars,
            "today" => &mut self.today,
            "fahrenheit" => &mut self.fahrenheit,
            "notch" => &mut self.notch,
            "wave" => &mut self.wave,
            "covers" => &mut self.covers,
            "clipboard" => &mut self.clipboard,
            "offer" => &mut self.offer,
            "files" => &mut self.files,
            "ring" => &mut self.ring,
            "corners" => &mut self.corners,
            "snap" => &mut self.snap,
            "stage" => &mut self.stage,
            "buddy" => &mut self.buddy,
            "pip" => &mut self.pip,
            "fps" => &mut self.fps,
            "gaming" => &mut self.gaming,
            "pads" => &mut self.pads,
            "phone" => &mut self.phone,
            "phone_notes" => &mut self.phone_notes,
            "phone_clip" => &mut self.phone_clip,
            "phone_files" => &mut self.phone_files,
            "phone_pause" => &mut self.phone_pause,
            "phone_pad" => &mut self.phone_pad,
            "phone_sound" => &mut self.phone_sound,
            "phone_dark" => &mut self.phone_dark,
            "pops" => &mut self.pops,
            "notices" => &mut self.notices,
            "quiet" => &mut self.quiet,
            "auto_hide" => &mut self.auto_hide,
            _ => return None,
        })
    }

    pub fn load() -> Self {
        let mut s: Self = fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // LwkMonitor took the place of the one that was there first.
        s.pinned.iter_mut().filter(|p| *p == "btop").for_each(|p| *p = "lwkmonitor".into());
        s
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

    /// Keeps the look of now under a name, or takes the place of the one that had it.
    fn keep_look(&mut self, name: &str) {
        let look = Look {
            name: name.into(),
            glass: self.glass,
            accent: self.accent.clone(),
            icons: self.icons,
            wallpaper: self.wallpaper.clone(),
            live: self.live,
            stars: self.stars,
            halo: self.halo,
        };
        match self.looks.iter_mut().find(|l| l.name == name) {
            Some(old) => *old = look,
            None => self.looks.push(look),
        }
    }

    /// False if there is none of this name.
    fn wear(&mut self, name: &str) -> bool {
        let Some(l) = self.looks.iter().find(|l| l.name == name).cloned() else { return false };
        (self.glass, self.accent, self.icons) = (l.glass, l.accent, l.icons);
        (self.wallpaper, self.live, self.stars, self.halo) = (l.wallpaper, l.live, l.stars, l.halo);
        true
    }

    /// Hands the glass and the frames of the windows to KWin.
    pub fn apply(&self) {
        theme::pick(&self.accent);
        look::hand_out(&self.accent);
        let set = |group: &str, key: &str, value: &str| {
            quiet(Command::new("kwriteconfig6").args(["--file", "kwinrc", "--group", group, "--key", key, value]));
        };
        // Only when it has changed: this makes KWin read everything again.
        static LAST: Mutex<String> = Mutex::new(String::new());
        let now = format!("{} {} {} {}", self.buttons_left, self.snap, self.pip, self.accent);
        let new = LAST.lock().is_ok_and(|mut last| std::mem::replace(&mut *last, now.clone()) != now);
        if new {
            let [r, g, b] = theme::turned(theme::GOLD);
            quiet(
                Command::new("kwriteconfig6")
                    .args(["--file", "kdeglobals", "--group", "General", "--key", "AccentColor"])
                    .arg(format!("{r},{g},{b}")),
            );
            let snap = if self.snap { "true" } else { "false" };
            set("Plugins", "lwkwindowsEnabled", if self.pip { "true" } else { "false" });
            set("Windows", "ElectricBorderTiling", snap);
            set("Windows", "ElectricBorderMaximize", snap);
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
        self.apply_calm();
        self.apply_night();
        self.apply_lock();
        set("Effect-lwkglass", "Level", &(self.glass as i32).to_string());
        set("Effect-lwkglass", "CursorLight", if self.cursor_light { "true" } else { "false" });
        // The bright line around the dock and the panels.
        let [r, g, b] = theme::turned(theme::AMBER);
        set("Effect-lwkglass", "RimColor", &format!("{r},{g},{b}"));
        let [r, g, b] = theme::inside_glass(theme::turned(theme::GOLD), self.accent.is_empty());
        set("Effect-lwkglass", "TintColor", &format!("{r},{g},{b}"));
        set("Effect-lwkviews", "Corners", if self.corners { "true" } else { "false" });
        set("Effect-lwkviews", "Calm", if self.calm { "true" } else { "false" });
        for (name, color) in [("Gold", theme::GOLD), ("Amber", theme::AMBER), ("Cream", theme::CREAM)] {
            set("Effect-lwkviews", name, &format!("#{}", tint::hex(theme::turned(color))));
        }
        for effect in ["string:lwkglass", "string:lwkviews"] {
            let call =
                ["--session", "--type=method_call", "--dest=org.kde.KWin", "/Effects", "org.kde.kwin.Effects.reconfigureEffect", effect];
            quiet(Command::new("dbus-send").args(call));
        }
    }
}

impl Settings {
    /// The mode that counts now. None is everything the PC has. A PC without a battery has only the mode.
    fn mode(&self, battery: Option<(u8, bool)>) -> Option<Power> {
        if self.full && battery.is_some_and(|(_, plugged)| plugged) { None } else { Some(self.power) }
    }

    /// The same, in a word for the menu.
    pub fn mode_name(&self, battery: Option<(u8, bool)>) -> &'static str {
        match (self.mode(battery), self.power) {
            (Some(mode), _) => mode.name(),
            (None, Power::Quiet) => "full, then quiet",
            (None, Power::Normal) => "full, then normal",
            (None, Power::Fast) => "full, then fast",
        }
    }

    /// Also when the cable comes or goes. In the background, as it asks two others. Only the desktop does
    /// this: `lwk` is gone too soon, and two at once would undo each other.
    pub fn apply_power(&self) {
        static WANTED: Mutex<Option<Option<Power>>> = Mutex::new(None);
        static WORK: Mutex<()> = Mutex::new(());
        let mode = self.mode(status::battery(Path::new("/sys/class/power_supply")));
        let mode = mode.map(|m| if PLAYS.load(Ordering::Relaxed) { Power::Fast } else { m });
        if WANTED.lock().is_ok_and(|mut last| last.replace(mode) == Some(mode)) {
            return;
        }
        std::thread::spawn(|| {
            // One after the other, and only what is wanted by then.
            let _one = WORK.lock();
            let mode = WANTED.lock().ok().and_then(|w| *w);
            if let Some(mode) = mode {
                run_at(mode);
            }
        });
    }
}

/// Whether this runs from a stick.
pub fn live() -> bool {
    Path::new("/run/live").exists()
}

impl Settings {
    /// KWin locks, and looks for all of this in one file.
    fn apply_lock(&self) {
        let picture = match self.wallpaper.as_str() {
            "" | "eclipse" => wallpaper::painted(&reel::stills(), self.stars)
                .or_else(|| icons::wallpapers().into_iter().next())
                .and_then(|p| p.to_str().map(String::from))
                .unwrap_or_default(),
            film if reel::is_film(Path::new(film)) => {
                reel::still(Path::new(film)).and_then(|p| p.to_str().map(String::from)).unwrap_or_default()
            }
            path => path.into(),
        };
        let ink = |color| format!("#{}", tint::hex(theme::turned(color)));
        const LOOK: [&str; 6] = ["--group", "Greeter", "--group", "LnF", "--group", "General"];
        let hint = if live() { "On a stick the password is: live" } else { "" };
        let wanted = [
            (&["--group", "Daemon"][..], "Autolock", (self.lock && self.rest > 0).to_string()),
            (&["--group", "Daemon"], "Timeout", self.rest.max(1).to_string()),
            (&["--group", "Daemon"], "LockOnResume", self.lock.to_string()),
            (&LOOK, "wallpaper", picture),
            (&LOOK, "hint", hint.into()),
            (&LOOK, "gold", ink(theme::GOLD)),
            (&LOOK, "amber", ink(theme::AMBER)),
            (&LOOK, "cream", ink(theme::CREAM)),
            (&LOOK, "deep", ink(theme::DEEP)),
            (&LOOK, "clock", if self.twelve { "h:mm AP" } else { "HH:mm" }.into()),
        ];
        static LAST: Mutex<String> = Mutex::new(String::new());
        let Ok(mut last) = LAST.lock() else { return };
        let now = format!("{wanted:?}");
        if *last == now {
            return;
        }
        for (group, key, value) in &wanted {
            quiet(Command::new("kwriteconfig6").args(["--file", "kscreenlockerrc"]).args(*group).args(["--key", key, value]));
        }
        quiet(Command::new("busctl").args(["--user", "call", "org.kde.screensaver", "/ScreenSaver", "org.kde.screensaver", "configure"]));
        *last = now;
    }

    fn apply_calm(&self) {
        let before = CALM.swap(self.calm, Ordering::Relaxed);
        // Untouched, KWin keeps what it has.
        if before == self.calm {
            return;
        }
        let factor = if self.calm { "0" } else { "1" };
        quiet(Command::new("kwriteconfig6").args(["--file", "kdeglobals", "--group", "KDE", "--key", "AnimationDurationFactor", factor]));
        let key = "AnimationDurationFactor";
        let mut word = Command::new("busctl");
        word.args(["--user", "emit", "/kdeglobals", "org.kde.kconfig.notify", "ConfigChanged", "a{saay}", "1", "KDE", "1"]);
        quiet(word.arg(key.len().to_string()).args(key.bytes().map(|b| b.to_string())));
    }

    fn apply_night(&self) {
        let from = clock(&self.night_from).unwrap_or_else(|| "1900".into());
        let to = clock(&self.night_to).unwrap_or_else(|| "0600".into());
        let wanted = [
            ("NightTemperature", self.night_warmth.clamp(1000, 6500).to_string()),
            ("EveningBeginFixed", from),
            ("MorningBeginFixed", to),
            ("Mode", if self.night == Night::Always { "Constant" } else { "Times" }.into()),
            ("Active", (self.night != Night::Off).to_string()),
        ];
        static LAST: Mutex<String> = Mutex::new(String::new());
        let Ok(mut last) = LAST.lock() else { return };
        let now = format!("{wanted:?}");
        if *last == now {
            return;
        }
        for (key, value) in &wanted {
            quiet(Command::new("kwriteconfig6").args(["--file", "kwinrc", "--group", "NightColor", "--key", key, value]));
        }
        // `kwriteconfig6 --notify` can be gone before its word is out, and then KWin
        // stays warm. So it is told once, by something that waits until it is said.
        let mut word = Command::new("busctl");
        word.args(["--user", "emit", "/kwinrc", "org.kde.kconfig.notify", "ConfigChanged", "a{saay}", "1", "NightColor", "1", "6"]);
        quiet(word.args(b"Active".map(|b| b.to_string())));
        *last = now;
    }
}

fn quiet(command: &mut Command) {
    if let Err(e) = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        eprintln!("could not run {:?}: {e}", command.get_program());
    }
}

/// The time, the way it was chosen.
pub fn time(twelve: bool, seconds: bool) -> String {
    let how = match (twelve, seconds) {
        (false, false) => "%H:%M",
        (false, true) => "%H:%M:%S",
        (true, false) => "%-I:%M %p",
        (true, true) => "%-I:%M:%S %p",
    };
    chrono::Local::now().format(how).to_string()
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

/// A name for a look: short, and a word for people.
fn named(words: &[&str]) -> Option<String> {
    let name = words.join(" ");
    (!name.trim().is_empty() && name.chars().count() <= 30 && !name.chars().any(char::is_control)).then_some(name)
}

/// Tells the desktop. Gives the exit code.
/// Prints the open windows, for scripts and for the buddy.
fn windows() -> i32 {
    let list = crate::windows::list();
    let _ = std::fs::remove_file(&list);
    if said("windows") != 0 {
        return 1;
    }
    for _ in 0..40 {
        if let Ok(text) = std::fs::read_to_string(&list) {
            println!("{text}");
            return 0;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    eprintln!("The desktop does not answer.");
    1
}

/// The links in what you copied. Anything else stays where it is.
fn copied_links() -> String {
    let out = Command::new("wl-paste").args(["-n", "-t", "text"]).stderr(std::process::Stdio::null()).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let is = |w: &&str| ["http://", "https://", "ftp://", "magnet:?"].iter().any(|s| w.to_lowercase().starts_with(s));
    text.split_whitespace().filter(is).take(200).collect::<Vec<_>>().join(" ")
}

/// The phone. What only the desktop knows goes to the desktop, its screen does not need it.
fn phone(s: &Settings, what: &[&str]) -> i32 {
    let list = || std::fs::read_to_string(crate::phone::list()).unwrap_or_else(|_| "[]".into());
    let done = |went: Result<(), String>| match went {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    };
    let tell = |text: &str| println!("{text}");
    match *what {
        [] => said("phone"),
        ["list"] => {
            println!("{}", list());
            0
        }
        // All of it, for LwkSettings.
        ["state"] => {
            let (wire, name) = crate::mirror::state();
            let phones: serde_json::Value = serde_json::from_str(&list()).unwrap_or_default();
            println!("{}", serde_json::json!({ "phones": phones, "wire": wire, "wire_name": name }));
            0
        }
        // From a terminal or another program, with a phone of your choice.
        ["screen", serial] => {
            let wish = crate::mirror::Wish { name: String::new(), sound: s.phone_sound, dark: s.phone_dark };
            done(crate::mirror::open(Some(serial), &wish, tell))
        }
        ["pair", ref code @ ..] => done(crate::mirror::pair(&code.concat())),
        ["free"] => done(crate::mirror::free(tell)),
        ["send", file] => match std::fs::canonicalize(file).ok().and_then(|f| f.to_str().map(String::from)) {
            Some(f) => said(&format!("phone send {f}")),
            None => done(Err(format!("There is no file {file}."))),
        },
        [word @ ("ring" | "paste" | "files" | "screen")] => said(&format!("phone {word}")),
        [word @ ("link" | "unlink"), id] => said(&format!("phone {word} {id}")),
        _ => done(Err(
            "lwk phone ring, paste, files, screen, list, state, send <file>, link <id>, unlink <id>, pair <six numbers> or free".into(),
        )),
    }
}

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
            println!("{:<14} {}, {} to {}, {}", "night", s.night.name(), s.night_from, s.night_to, s.night_warmth);
            println!("{:<14} {}", "power", s.power.name());
            println!("{:<14} {}", "rest", s.rest);
            println!("{:<14} {}", "fps style", s.fps_style.name());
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
        ["color", "moon"] => s.accent.clear(),
        ["color", color] => match tint::read(color) {
            Some(c) => s.accent = format!("#{}", tint::hex(c)),
            None => {
                eprintln!("Say a color like #6fa8ff, or moon for the gold of LwkOS.");
                return 2;
            }
        },
        [what @ ("fps" | "fps_style"), word] => match frames::Style::parse(word) {
            Some(style) => (s.fps, s.fps_style) = (s.fps || what == "fps", style),
            None => {
                eprintln!("FPS can be shown as number, line or all. `lwk off fps` hides it.");
                return 2;
            }
        },
        ["icons", "original"] => s.icons = Icons::Original,
        ["icons", "theme"] => s.icons = Icons::Theme,
        ["look", "save", ref name @ ..] if named(name).is_some() => s.keep_look(&name.join(" ")),
        ["look", "use", ref name @ ..] if s.wear(&name.join(" ")) => {}
        ["look", "forget", ref name @ ..] if !name.is_empty() => {
            let name = name.join(" ");
            s.looks.retain(|l| l.name != name);
        }
        ["look", ..] => {
            eprintln!(
                "lwk look save <name>, use <name> or forget <name>. These are there: {:?}",
                s.looks.iter().map(|l| &l.name).collect::<Vec<_>>()
            );
            return 2;
        }
        ["night", from, to] => match (clock(from), clock(to)) {
            (Some(_), Some(_)) if from != to => (s.night_from, s.night_to) = (from.into(), to.into()),
            _ => {
                eprintln!("Say it like this: lwk night 19:00 06:00");
                return 2;
            }
        },
        ["night", word] => match (Night::parse(word), word.parse()) {
            (Some(n), _) => s.night = n,
            (_, Ok(warmth @ 1000..=6500)) => s.night_warmth = warmth,
            _ => {
                eprintln!("Night light can be off, evening or always, or a number from 1000 (warm) to 6500.");
                return 2;
            }
        },
        ["power", word] => match Power::parse(word) {
            Some(p) => {
                s.power = p;
                run_at(s.mode(status::battery(Path::new("/sys/class/power_supply"))));
            }
            None => {
                eprintln!("Power can be quiet, normal or fast.");
                return 2;
            }
        },
        ["rest", "never"] => s.rest = 0,
        ["rest", minutes] => match minutes.parse() {
            Ok(m @ 0..=240) => s.rest = m,
            _ => {
                eprintln!("Say after how many minutes the screen goes dark, or never.");
                return 2;
            }
        },
        ["weather", "off"] => s.place = None,
        ["weather", ref city @ ..] if !city.is_empty() => match today::find(&city.join(" ")) {
            Some(place) => s.place = Some(place),
            None => {
                eprintln!("No such city, or no internet.");
                return 2;
            }
        },
        ["projects", ref places @ ..] if !places.is_empty() => s.projects = places.iter().map(|p| p.to_string()).collect(),
        ["github", "off"] => s.github.clear(),
        ["github", name] if today::is_name(name) => s.github = name.into(),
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
        ["windows"] => return windows(),
        ["phone", ref what @ ..] => return phone(&s, what),
        ["controllers"] => {
            let all = crate::pads::all();
            for pad in &all {
                println!("{}{}", pad.name, pad.battery().map_or(String::new(), |p| format!(", {p}%")));
            }
            if all.is_empty() {
                println!("No controller. Plug one in, or connect it with Bluetooth.");
            }
            return 0;
        }
        // Everything at once, for LwkSettings.
        ["json"] => {
            let switches: Vec<_> = SWITCHES.iter().map(|(name, label, _)| serde_json::json!({ "name": name, "label": label })).collect();
            let walls = icons::wallpapers();
            // What each of them looks like: for a video that is a picture out of it.
            let stills: Vec<_> = walls.iter().map(|w| if reel::is_film(w) { reel::still(w) } else { Some(w.clone()) }).collect();
            let all = serde_json::json!({ "settings": s, "switches": switches, "wallpapers": walls, "stills": stills, "live": live() });
            println!("{all}");
            return 0;
        }
        ["store", ref what @ ..] => {
            return i32::from(!apps::run(Command::new("lwkstore").arg(what.join(" "))));
        }
        // What to download. Without a word it is what you copied.
        ["get", ref what @ ..] => {
            let audio = what.last() == Some(&"audio");
            let links = what.iter().filter(|w| **w != "audio").copied().collect::<Vec<_>>().join(" ");
            let links = if what.is_empty() { copied_links() } else { links };
            return match links.as_str() {
                l if audio && !l.is_empty() => {
                    i32::from(!Command::new("lwkget").args(["get", "--audio"]).args(l.split(' ')).status().is_ok_and(|s| s.success()))
                }
                l => i32::from(!apps::run(Command::new("lwkget").args(l.split(' ').filter(|w| !w.is_empty())))),
            };
        }
        // Files that become other files, papers and games.
        // "play" is the key that plays your music.
        [app @ ("turn" | "paper" | "games"), ref what @ ..] => {
            let app = if app == "games" { "play" } else { app };
            return i32::from(!apps::run(Command::new(format!("lwk{app}")).args(what)));
        }
        ["guide"] => return i32::from(!apps::run(Command::new("lwkbuddy").arg("guide"))),
        ["settings", ref what @ ..] => {
            return i32::from(!apps::run(Command::new("lwksettings").arg(what.join(" "))));
        }
        // For apps that are opened a second time.
        ["front", id] => return said(&format!("front {id}")),
        // From the buddy. Without a notch he holds up his card himself.
        ["ask"] => return said("ask"),
        ["ask", what] => return if s.notch { said(&format!("ask {}", what.replace(['\n', '\r'], " "))) } else { 1 },
        ["mind", ref what @ ..] => return said(&format!("mind {}", what.join(" "))),
        ["screens"] => return said("screens"),
        ["stage"] => return said("stage"),
        ["screens", way] if Way::parse(way).is_some() => return said(&format!("screens {way}")),
        // How large everything is, in percent. KWin remembers it.
        ["size", ref what @ ..] => {
            let done = match *what {
                [] => screens::size(),
                [percent] => percent.trim_end_matches('%').parse::<u32>().map_err(std::io::Error::other).and_then(screens::enlarge),
                _ => Err(std::io::Error::other("one number is enough, like 125")),
            };
            return match done {
                Ok(percent) => {
                    println!("{percent}");
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            };
        }
        [word] if WORDS.contains(&word) => return said(word),
        ["reset"] => s = Settings::default(),
        _ => {
            eprintln!(
                "lwk list\nlwk json\nlwk on <switch>\nlwk off <switch>\nlwk glass bend|frost|solid\nlwk color <#6fa8ff>|moon\nlwk icons original|theme\nlwk fps number|line|all\nlwk controllers\nlwk look save|use|forget <name>\nlwk night off|evening|always\nlwk night <from> <to>\nlwk night <1000 to 6500>\nlwk power quiet|normal|fast\nlwk rest <minutes>|never\nlwk weather <city>|off\nlwk github <name>|off\nlwk projects <folder> ...\nlwk screens beside|same|other|own\nlwk size <100 to 200>\nlwk store <what to look for>\nlwk settings <what to look for>\nlwk guide\nlwk stage\nlwk wallpaper <picture>|eclipse\nlwk shelf <file>\nlwk phone ring|paste|files|screen|list|state\nlwk phone send <file>\nlwk phone link|unlink <id>\nlwk phone pair <six numbers>\nlwk phone free\nlwk reset\nlwk {}",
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
    fn the_charger_means_full_power() {
        let mut s = Settings { power: Power::Quiet, ..Settings::default() };
        assert!(s.full);
        assert_eq!((s.mode(Some((50, true))), s.mode(Some((50, false))), s.mode(None)), (None, Some(Power::Quiet), Some(Power::Quiet)));
        s.full = false;
        assert_eq!(s.mode(Some((50, true))), Some(Power::Quiet));
    }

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
    fn the_glass_takes_the_color() {
        assert_eq!(theme::inside_glass([0xE9, 0xA2, 0x3D], true), [0x0B, 0x0A, 0x09]);
        let [r, g, b] = theme::inside_glass([0x6F, 0xA8, 0xFF], false);
        assert!(r < g && g < b && b < 40);
    }

    #[test]
    fn looks_with_names() {
        let mut s = Settings { accent: "#6fa8ff".into(), glass: Glass::Solid, ..Settings::default() };
        s.keep_look("Blue hour");
        s.keep_look("Blue hour");
        assert_eq!(s.looks.len(), 1);
        (s.accent, s.glass, s.clock) = (String::new(), Glass::Bend, true);
        assert!(!s.wear("Nothing") && s.wear("Blue hour"));
        assert_eq!((s.accent.as_str(), s.glass, s.clock), ("#6fa8ff", Glass::Solid, true));
        assert!(named(&["a", "b"]).is_some() && named(&[" "]).is_none() && named(&["x\n"]).is_none());
    }

    #[test]
    fn powers() {
        let mut p = Power::default();
        for _ in 0..3 {
            assert_eq!(Power::parse(p.name()), Some(p));
            p = p.next();
        }
        assert_eq!((p, Power::parse("turbo")), (Power::Normal, None));
    }

    #[test]
    fn nights() {
        assert_eq!([clock("19:00"), clock("6:05")], [Some("1900".into()), Some("0605".into())]);
        assert!(["24:00", "7", "a:b", "12:60", ""].iter().all(|t| clock(t).is_none()));
        let mut n = Night::Off;
        for _ in 0..3 {
            assert_eq!(Night::parse(n.name()), Some(n));
            n = n.next();
        }
        assert_eq!(n, Night::Off);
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

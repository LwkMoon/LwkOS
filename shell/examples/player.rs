//! Stands in for apps while the desktop is tested: a player that plays
//! nothing, an app that sends a notification, and one with an icon.
//!
//! player play [cover.png or https://...]
//! player notify
//! player tray

use std::collections::HashMap;
use std::sync::Mutex;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator, connection::Builder};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, Value};

struct App;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl App {
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Test Player"
    }
}

struct Player {
    playing: bool,
    track: usize,
    cover: String,
    at: Mutex<i64>,
}

const TITLES: [&str; 3] = ["Lowkey Until It Ships", "Gold Moon", "Night Shift"];

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    async fn play_pause(&mut self, #[zbus(signal_emitter)] to: SignalEmitter<'_>) -> zbus::fdo::Result<()> {
        self.playing = !self.playing;
        println!("playing {}", self.playing);
        self.playback_status_changed(&to).await?;
        Ok(())
    }
    async fn next(&mut self, #[zbus(signal_emitter)] to: SignalEmitter<'_>) -> zbus::fdo::Result<()> {
        self.track = (self.track + 1) % TITLES.len();
        println!("track {}", self.track);
        self.metadata_changed(&to).await?;
        Ok(())
    }
    fn set_position(&self, _track: ObjectPath<'_>, position: i64) {
        println!("position {}", position / 1_000_000);
        if let Ok(mut at) = self.at.lock() {
            *at = position;
        }
    }
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        if self.playing { "Playing" } else { "Paused" }
    }
    #[zbus(property)]
    fn position(&self) -> i64 {
        self.at.lock().map_or(0, |at| *at)
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, Value<'_>> {
        let mut m = HashMap::new();
        if let Ok(id) = ObjectPath::try_from(format!("/track/{}", self.track)) {
            m.insert("mpris:trackid".to_string(), id.into());
        }
        m.insert("mpris:length".into(), 214_000_000i64.into());
        m.insert("xesam:title".into(), TITLES[self.track].into());
        m.insert("xesam:artist".into(), vec!["LwkMoon"].into());
        if !self.cover.is_empty() {
            let url = if self.cover.starts_with("https://") { self.cover.clone() } else { format!("file://{}", self.cover) };
            m.insert("mpris:artUrl".into(), url.into());
        }
        m
    }
}

struct Icon;

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Icon {
    fn activate(&self, _x: i32, _y: i32) {
        println!("activated");
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        "Test App"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'_> {
        ObjectPath::from_static_str_unchecked("/Menu")
    }
    /// A green disc, so it cannot be mistaken for anything of the desktop.
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        let inside = |i: i32| (i % 32 - 16).pow(2) + (i / 32 - 16).pow(2) < 230;
        vec![(32, 32, (0..1024).flat_map(|i| if inside(i) { [255, 60, 200, 90] } else { [0; 4] }).collect())]
    }
}

struct Menu;

type Facts = HashMap<String, Value<'static>>;

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(&self, parent: i32, _depth: i32, _names: Vec<String>) -> (u32, (i32, Facts, Vec<Value<'static>>)) {
        let entry = |id: i32, about: Vec<(&str, Value<'static>)>| {
            let about: Facts = about.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            Value::new((id, about, Vec::<Value>::new()))
        };
        let list = if parent == 0 {
            vec![
                entry(1, vec![("label", "_Open Test App".into())]),
                entry(2, vec![("label", "Mute".into()), ("toggle-type", "checkmark".into()), ("toggle-state", 1i32.into())]),
                entry(3, vec![("label", "Status".into()), ("children-display", "submenu".into())]),
                entry(4, vec![("type", "separator".into())]),
                entry(5, vec![("label", "Not now".into()), ("enabled", false.into())]),
                entry(6, vec![("label", "Quit".into())]),
            ]
        } else {
            vec![entry(31, vec![("label", "Online".into())]), entry(32, vec![("label", "Away".into())])]
        };
        (1, (parent, Facts::new(), list))
    }
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    fn event(&self, id: i32, what: String, _data: Value<'_>, _time: u32) {
        println!("{what} {id}");
    }
}

fn tray() -> zbus::Result<()> {
    let conn = Builder::session()?.serve_at("/StatusNotifierItem", Icon)?.serve_at("/Menu", Menu)?.build()?;
    let (name, path) = ("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher");
    let own = conn.unique_name().map(|n| n.to_string()).unwrap_or_default();
    conn.call_method(Some(name), path, Some(name), "RegisterStatusNotifierItem", &(own,))?;
    println!("ready");
    loop {
        std::thread::park();
    }
}

fn notify() -> zbus::Result<()> {
    let conn = Connection::session()?;
    let (name, path) = ("org.freedesktop.Notifications", "/org/freedesktop/Notifications");
    let hints: HashMap<&str, Value> = HashMap::new();
    let body = "<b>Your build is ready.</b> All tests passed, and the new version waits for you to try it out on the laptop.";
    let actions = ["default", "Open", "later", "Later"];
    let message = ("Terminal", 0u32, "", "Build finished", body, &actions[..], hints, 20_000i32);
    let rule = format!("type='signal',path='{path}'");
    let signals = MessageIterator::for_match_rule(MatchRule::try_from(rule.as_str())?, &conn, None)?;
    let id: u32 = conn.call_method(Some(name), path, Some(name), "Notify", &message)?.body().deserialize()?;
    println!("sent {id}");
    for signal in signals {
        let signal = signal?;
        match signal.header().member().map(|m| m.as_str()) {
            Some("ActionInvoked") => println!("action {}", signal.body().deserialize::<(u32, String)>()?.1),
            Some("NotificationClosed") => {
                println!("closed {}", signal.body().deserialize::<(u32, u32)>()?.1);
                break;
            }
            _ => {}
        }
    }
    Ok(())
}

fn main() -> zbus::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "notify") {
        return notify();
    }
    if args.get(1).is_some_and(|a| a == "tray") {
        return tray();
    }
    let player = Player { playing: true, track: 0, cover: args.get(2).cloned().unwrap_or_default(), at: Mutex::new(61_000_000) };
    let path = "/org/mpris/MediaPlayer2";
    let _conn = Builder::session()?.serve_at(path, App)?.serve_at(path, player)?.name("org.mpris.MediaPlayer2.lwktest")?.build()?;
    println!("ready");
    loop {
        std::thread::park();
    }
}

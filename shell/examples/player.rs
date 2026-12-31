//! Stands in for apps while the desktop is tested: a player that plays
//! nothing, and an app that sends a notification.
//!
//! player play [cover.png]
//! player notify

use std::collections::HashMap;
use std::sync::Mutex;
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
            m.insert("mpris:artUrl".into(), format!("file://{}", self.cover).into());
        }
        m
    }
}

fn notify() -> zbus::Result<()> {
    let conn = Connection::session()?;
    let (name, path) = ("org.freedesktop.Notifications", "/org/freedesktop/Notifications");
    let hints: HashMap<&str, Value> = HashMap::new();
    let body = "<b>Your build is ready.</b> All tests passed, and the new version waits for you to try it out on the laptop.";
    let actions = ["default", "Open", "later", "Later"];
    let message = ("Terminal", 0u32, "", "Build finished", body, &actions[..], hints, 20_000i32);
    let signals = MessageIterator::for_match_rule(format!("type='signal',path='{path}'").as_str().try_into()?, &conn, None)?;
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
    let player = Player { playing: true, track: 0, cover: args.get(2).cloned().unwrap_or_default(), at: Mutex::new(61_000_000) };
    let path = "/org/mpris/MediaPlayer2";
    let _conn = Builder::session()?.serve_at(path, App)?.serve_at(path, player)?.name("org.mpris.MediaPlayer2.lwktest")?.build()?;
    println!("ready");
    loop {
        std::thread::park();
    }
}

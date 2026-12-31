//! What is playing, from every player that speaks MPRIS: browsers, Spotify, VLC.

use crate::icons;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use zbus::blocking::{Connection, MessageIterator, fdo::DBusProxy};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

const NAMES: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// Players that never answer must not stop the others.
const PATIENCE: Duration = Duration::from_secs(2);

type Facts = HashMap<String, OwnedValue>;

#[derive(Clone, Debug)]
pub struct Track {
    /// The name of the player on the bus.
    pub bus: String,
    /// What people call it.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub art: Option<Arc<Pixmap>>,
    /// Where the cover is. Players on the net only tell an address.
    pub art_url: String,
    id: String,
    pub playing: bool,
    /// Seconds. 0 if nobody knows.
    pub length: f64,
    position: f64,
    at: Instant,
    pub back: bool,
    pub next: bool,
}

impl Track {
    /// Where it is now, in seconds.
    pub fn now(&self) -> f64 {
        let on = if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        let now = (self.position + on).max(0.0);
        if self.length > 0.0 { now.min(self.length) } else { now }
    }

    fn from(bus: &str, app: String, facts: &Facts, before: Option<&Track>) -> Self {
        let about = facts.get("Metadata").and_then(|m| Facts::try_from(m.try_clone().ok()?).ok()).unwrap_or_default();
        let art_url = about.get("mpris:artUrl").map(|v| text(v)).unwrap_or_default();
        let art = match before {
            Some(b) if b.art_url == art_url => b.art.clone(),
            _ => file(&art_url).and_then(|p| icons::load(p.as_ref())).map(Arc::new),
        };
        let yes = |name: &str| matches!(facts.get(name).map(|v| &**v), Some(Value::Bool(true)));
        Self {
            bus: bus.into(),
            app,
            title: about.get("xesam:title").map(|v| text(v)).unwrap_or_default(),
            artist: about.get("xesam:artist").map(|v| text(v)).unwrap_or_default(),
            art,
            art_url,
            id: about.get("mpris:trackid").map(|v| text(v)).unwrap_or_default(),
            playing: facts.get("PlaybackStatus").is_some_and(|v| text(v) == "Playing"),
            length: about.get("mpris:length").map_or(0.0, |v| micros(v)),
            position: facts.get("Position").map_or(0.0, |v| micros(v)),
            at: Instant::now(),
            back: yes("CanGoPrevious"),
            next: yes("CanGoNext"),
        }
    }
}

/// Words, or the first of a list of words.
fn text(v: &Value) -> String {
    match v {
        Value::Str(s) => s.as_str().trim().into(),
        Value::ObjectPath(p) => p.as_str().into(),
        Value::Array(list) => {
            let all: Vec<String> = list.iter().map(text).filter(|t| !t.is_empty()).collect();
            all.join(", ")
        }
        Value::Value(inner) => text(inner),
        _ => String::new(),
    }
}

/// Microseconds as seconds. Not every player uses the right kind of number.
fn micros(v: &Value) -> f64 {
    let n = match v {
        Value::I64(n) => *n as f64,
        Value::U64(n) => *n as f64,
        Value::I32(n) => f64::from(*n),
        Value::U32(n) => f64::from(*n),
        Value::F64(n) => *n,
        Value::Value(inner) => return micros(inner),
        _ => 0.0,
    };
    (n / 1e6).max(0.0)
}

/// `file:///tmp/a%20b.png` as a path. Pictures on the net are left out.
pub fn file(url: &str) -> Option<String> {
    let path = url.strip_prefix("file://")?.as_bytes();
    let mut out = Vec::with_capacity(path.len());
    let mut i = 0;
    while i < path.len() {
        let code = path.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (path[i], code) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok().filter(|p| p.starts_with('/'))
}

/// Fetches a cover. Only from safe addresses, and nothing large.
pub fn fetch(url: &str) -> Option<Pixmap> {
    let safe = url.starts_with("https://") && url.len() < 2000 && !url.contains(|c: char| c.is_whitespace() || c.is_control());
    if !safe {
        return None;
    }
    let limits = ["-sfgL", "--proto", "=https", "--proto-redir", "=https", "--max-time", "10", "--max-filesize", "6000000", "--url", url];
    let got = Command::new("curl").args(limits).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    icons::decoded(&got.stdout).filter(|_| got.status.success())
}

/// The one that plays, or else the one from before, or else any with a title.
fn choose(mut all: Vec<Track>, before: Option<&str>) -> Option<Track> {
    all.retain(|t| !t.title.is_empty());
    let same = |t: &Track| before == Some(t.bus.as_str());
    let at =
        all.iter().position(|t| t.playing && same(t)).or_else(|| all.iter().position(|t| t.playing)).or_else(|| all.iter().position(same));
    (!all.is_empty()).then(|| all.swap_remove(at.unwrap_or(0)))
}

fn read(conn: &Connection, before: Option<&Track>) -> zbus::Result<Option<Track>> {
    let mut all = Vec::new();
    for name in DBusProxy::new(conn)?.list_names()? {
        let name = name.as_str();
        let Some(short) = name.strip_prefix(NAMES) else { continue };
        let ask = |of: &str| -> zbus::Result<Facts> {
            conn.call_method(Some(name), PATH, Some("org.freedesktop.DBus.Properties"), "GetAll", &(of,))?.body().deserialize()
        };
        let Ok(facts) = ask(PLAYER) else { continue };
        let known = before.filter(|b| b.bus == name);
        let app = known.map(|b| b.app.clone()).unwrap_or_else(|| {
            let own = ask("org.mpris.MediaPlayer2").ok().and_then(|f| f.get("Identity").map(|v| text(v))).unwrap_or_default();
            if own.is_empty() { short.split('.').next().unwrap_or(short).into() } else { own }
        });
        all.push(Track::from(name, app, &facts, known));
    }
    Ok(choose(all, before.map(|b| b.bus.as_str())))
}

/// Calls `tell` whenever something changes, for as long as it says true.
pub fn watch(tell: impl Fn(Option<Track>) -> bool) -> zbus::Result<()> {
    // One connection only listens, so answers never get in its way.
    let ears = Connection::session()?;
    let conn = zbus::blocking::connection::Builder::session()?.method_timeout(PATIENCE).build()?;
    let bus = DBusProxy::new(&ears)?;
    bus.add_match_rule(format!("type='signal',path='{PATH}'").as_str().try_into()?)?;
    let names = "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'";
    bus.add_match_rule(names.try_into()?)?;
    let signals = MessageIterator::from(&ears);
    let mut last = read(&conn, None)?;
    if !tell(last.clone()) {
        return Ok(());
    }
    for message in signals {
        let message = message?;
        let from_player = message.header().path().is_some_and(|p| p.as_str() == PATH);
        let new_name = message.header().member().is_some_and(|m| m.as_str() == "NameOwnerChanged");
        if !from_player && !new_name {
            continue;
        }
        let new = read(&conn, last.as_ref())?;
        if (new.is_some() || last.is_some()) && !tell(new.clone()) {
            break;
        }
        last = new;
    }
    Ok(())
}

/// `PlayPause`, `Next` or `Previous`.
pub fn order(track: &Track, what: &'static str) {
    let bus = track.bus.clone();
    thread::spawn(move || {
        let sent = Connection::session().and_then(|c| c.call_method(Some(bus.as_str()), PATH, Some(PLAYER), what, &()));
        if let Err(e) = sent {
            eprintln!("the player does not listen: {e}");
        }
    });
}

/// Jumps to a place, in seconds.
pub fn seek(track: &mut Track, to: f64) {
    let (bus, id, on) = (track.bus.clone(), track.id.clone(), to - track.now());
    (track.position, track.at) = (to, Instant::now());
    thread::spawn(move || -> zbus::Result<()> {
        let conn = Connection::session()?;
        match ObjectPath::try_from(id.as_str()) {
            Ok(id) => conn.call_method(Some(bus.as_str()), PATH, Some(PLAYER), "SetPosition", &(id, (to * 1e6) as i64))?,
            Err(_) => conn.call_method(Some(bus.as_str()), PATH, Some(PLAYER), "Seek", &((on * 1e6) as i64,))?,
        };
        Ok(())
    });
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn track(bus: &str, title: &str, playing: bool) -> Track {
        let mut about: HashMap<String, Value> = HashMap::new();
        about.insert("xesam:title".into(), title.into());
        about.insert("xesam:artist".into(), vec!["One", "Two"].into());
        about.insert("mpris:length".into(), 200_000_000i64.into());
        let mut facts = Facts::new();
        let mut put = |k: &str, v: Value| facts.insert(k.into(), v.try_into().unwrap());
        put("Metadata", about.into());
        put("PlaybackStatus", if playing { "Playing" } else { "Paused" }.into());
        put("Position", 50_000_000i64.into());
        put("CanGoNext", true.into());
        Track::from(bus, "Player".into(), &facts, None)
    }

    #[test]
    fn reads_what_a_player_says() {
        let t = track("a", " Moon ", false);
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.length), ("Moon", "One, Two", 200.0));
        assert_eq!(t.now(), 50.0);
        assert!(t.next && !t.back && !t.playing);
        assert!(track("a", "Moon", true).now() >= 50.0);
    }

    #[test]
    fn the_one_that_plays_wins() {
        let bus = |all, before| choose(all, before).map(|t| t.bus);
        assert_eq!(bus(vec![track("a", "x", false), track("b", "y", true)], Some("a")).as_deref(), Some("b"));
        assert_eq!(bus(vec![track("a", "x", true), track("b", "y", true)], Some("b")).as_deref(), Some("b"));
        assert_eq!(bus(vec![track("a", "x", false), track("b", "y", false)], Some("b")).as_deref(), Some("b"));
        assert_eq!(bus(vec![track("a", "", true)], None), None);
    }

    #[test]
    fn covers_are_files() {
        assert_eq!(file("file:///tmp/a%20b%C3%A9.png").as_deref(), Some("/tmp/a bé.png"));
        assert_eq!(file("file:///tmp/100%").as_deref(), Some("/tmp/100%"));
        assert_eq!(file("https://example.com/a.png"), None);
    }
}

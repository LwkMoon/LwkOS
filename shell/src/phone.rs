//! The phone: its battery, its files, and what is copied. KDE Connect talks to
//! the phone, and this talks to KDE Connect. Without the switch none of it runs.

use crate::parcels::Parcel;
use serde_json::json;
use std::collections::HashMap;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use std::{env, fs, thread};
use zbus::blocking::{Connection, MessageIterator, Proxy, connection::Builder, fdo::DBusProxy};
use zbus::zvariant::{OwnedValue, Value};

const NAME: &str = "org.kde.kdeconnect";
const ROOT: &str = "/modules/kdeconnect";
const DEVICE: &str = "org.kde.kdeconnect.device";
const PATIENCE: Duration = Duration::from_secs(4);
/// How often it looks while it is on.
const LOOKS: Duration = Duration::from_secs(4);

type Facts = HashMap<String, OwnedValue>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phone {
    pub id: String,
    pub name: String,
    /// Both said yes once.
    pub linked: bool,
    /// In the same Wi-Fi, and awake.
    pub here: bool,
    /// The phone wants to be linked, and waits for the yes of this PC.
    pub asks: bool,
    /// This PC asked, and the phone has not answered yet.
    pub waits: bool,
    /// The same on both while they get to know each other.
    pub key: String,
    /// Percent, and whether it is charging.
    pub battery: Option<(u8, bool)>,
}

/// What the phone may do, from the switches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    pub on: bool,
    pub notes: bool,
    pub clip: bool,
    pub files: bool,
    pub pause: bool,
    /// The phone moves the cursor and types.
    pub pad: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Wish(Wish),
    /// Somebody looks at it now.
    Look,
    Ring(String),
    Paste(String),
    Send(String, Vec<PathBuf>),
    /// Asks the phone, or says yes to it.
    Link(String),
    /// No to it, or not any more.
    Unlink(String),
    /// How it goes with what was sent.
    Parcel(Parcel),
}

pub enum Told {
    Phones(Vec<Phone>),
    /// A file came from it.
    Came(PathBuf),
    /// Something about files on their way to it, for its owner.
    Says(String),
}

/// What is on its way to a phone.
#[derive(Default)]
struct Bag {
    id: String,
    files: Vec<PathBuf>,
    since: Option<Instant>,
}

/// "a.pdf", or "3 files".
fn called(files: &[PathBuf]) -> String {
    match files {
        [only] => only.file_name().map_or_else(|| "The file".into(), |n| n.to_string_lossy().into_owned()),
        all => format!("{} files", all.len()),
    }
}

/// The phone did not take them from KDE Connect. Some phones never do, and nobody knows why. First over the line to its
/// screen, if there is one, and otherwise it gets a link to fetch them.
fn another_way(conn: &Connection, id: &str, files: Vec<PathBuf>, tell: &(impl Fn(Told) -> bool + Clone + Send + 'static)) {
    eprintln!("the phone turned down {}", called(&files));
    let (conn, id, tell) = (conn.clone(), id.to_string(), tell.clone());
    thread::spawn(move || {
        let what = called(&files);
        if crate::mirror::push(&files) {
            tell(Told::Says(format!("{what}: in the downloads of your phone")));
            return;
        }
        let (all, say) = (files.len(), tell.clone());
        let over = move |n: usize| {
            let text = match n {
                0 => "Nobody fetched it, so the link is gone".to_string(),
                n if n == all => format!("{what}: on your phone now"),
                n => format!("{n} of {all} files are on your phone. The link is gone"),
            };
            say(Told::Says(text));
        };
        let went =
            crate::door::open(files, over).map_err(|e| e.to_string()).and_then(|url| share(&conn, &id, &url).map_err(|e| e.to_string()));
        tell(Told::Says(match went {
            Ok(()) => "Your phone did not take it. Save it from the page that opens there".into(),
            Err(e) => {
                eprintln!("no other way to the phone: {e}");
                "Your phone did not take it".into()
            }
        }));
    });
}

fn share(conn: &Connection, id: &str, url: &str) -> zbus::Result<()> {
    conn.call_method(Some(NAME), path(id, "/share").as_str(), Some("org.kde.kdeconnect.device.share"), "shareUrl", &(url,)).map(|_| ())
}

impl Wish {
    /// Its parts, as KDE Connect calls them.
    fn parts(self) -> [(&'static str, bool); 6] {
        [
            ("kdeconnect_notifications", self.notes),
            ("kdeconnect_telephony", self.notes),
            ("kdeconnect_clipboard", self.clip),
            ("kdeconnect_share", self.files),
            ("kdeconnect_pausemusic", self.pause),
            ("kdeconnect_mousepad", self.pad),
        ]
    }
}

/// The one that is meant when nobody says which: linked and here.
pub fn main(all: &[Phone]) -> Option<&Phone> {
    all.iter().find(|p| p.linked && p.here)
}

fn path(id: &str, part: &str) -> String {
    format!("{ROOT}/devices/{id}{part}")
}

/// Ids become a part of a path, so they are looked at first.
fn fine(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn facts(conn: &Connection, path: &str, of: &str) -> zbus::Result<Facts> {
    conn.call_method(Some(NAME), path, Some("org.freedesktop.DBus.Properties"), "GetAll", &(of,))?.body().deserialize()
}

fn read(conn: &Connection) -> zbus::Result<Vec<Phone>> {
    let ids: Vec<String> =
        conn.call_method(Some(NAME), ROOT, Some("org.kde.kdeconnect.daemon"), "devices", &(false, false))?.body().deserialize()?;
    let mut all: Vec<Phone> = ids.into_iter().filter(|id| fine(id)).filter_map(|id| one(conn, id)).collect();
    all.sort_by_key(|p| (!p.linked, !p.here, !p.asks, p.name.to_lowercase()));
    Ok(all)
}

fn one(conn: &Connection, id: String) -> Option<Phone> {
    let about = facts(conn, &path(&id, ""), DEVICE).ok()?;
    let yes = |k: &str| matches!(about.get(k).map(|v| &**v), Some(Value::Bool(true)));
    let word = |k: &str| if let Some(Value::Str(s)) = about.get(k).map(|v| &**v) { s.to_string() } else { String::new() };
    let (linked, here) = (yes("isPaired"), yes("isReachable"));
    // Other PCs in the Wi-Fi are none, and a phone that went away without being linked is no news.
    let new = here && ["phone", "smartphone", "tablet"].contains(&word("type").as_str());
    if !(linked || new) {
        return None;
    }
    let (asks, waits) = (yes("isPairRequestedByPeer"), yes("isPairRequested"));
    let key = (asks || waits).then(|| {
        let said = conn.call_method(Some(NAME), path(&id, "").as_str(), Some(DEVICE), "verificationKey", &());
        said.and_then(|m| m.body().deserialize::<String>()).unwrap_or_default()
    });
    let battery = (linked && here).then(|| facts(conn, &path(&id, "/battery"), "org.kde.kdeconnect.device.battery").ok()).flatten();
    let battery = battery.and_then(|b| match (b.get("charge").map(|v| &**v), b.get("isCharging").map(|v| &**v)) {
        // Before the phone has said it, it is -1.
        (Some(Value::I32(n @ 0..=100)), on) => Some((*n as u8, matches!(on, Some(Value::Bool(true))))),
        _ => None,
    });
    let name = word("name").chars().filter(|c| !c.is_control()).take(40).collect();
    Some(Phone { name, linked, here, asks, waits, key: key.unwrap_or_default(), battery, id })
}

/// Where the desktop leaves it for `lwk phone list` and LwkSettings.
pub fn list() -> PathBuf {
    let dir = env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    dir.unwrap_or_else(env::temp_dir).join("lwkos-phones.json")
}

/// Only for the owner of the session.
fn write(all: &[Phone]) -> io::Result<()> {
    let one = |p: &Phone| {
        json!({ "id": p.id, "name": p.name, "linked": p.linked, "here": p.here, "asks": p.asks, "waits": p.waits, "key": p.key,
            "battery": p.battery.map(|b| b.0), "charging": p.battery.is_some_and(|b| b.1) })
    };
    let (to, new) = (list(), list().with_extension("new"));
    let _ = fs::remove_file(&new);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
    file.write_all(json!(all.iter().map(one).collect::<Vec<_>>()).to_string().as_bytes())?;
    fs::rename(new, to)
}

/// Only what is not that way already: each change makes KDE Connect load its parts again.
fn fit(conn: &Connection, id: &str, wish: Wish) -> zbus::Result<()> {
    let at = path(id, "");
    for (part, on) in wish.parts() {
        let is: bool = conn.call_method(Some(NAME), at.as_str(), Some(DEVICE), "isPluginEnabled", &(part,))?.body().deserialize()?;
        if is != on {
            conn.call_method(Some(NAME), at.as_str(), Some(DEVICE), "setPluginEnabled", &(part, on))?;
        }
    }
    Ok(())
}

fn carry_out(conn: &Connection, order: Order, all: &[Phone]) -> zbus::Result<()> {
    let call = |id: &str, part: &str, what: &str| -> zbus::Result<()> {
        let of = format!("{DEVICE}{}", part.replace('/', "."));
        conn.call_method(Some(NAME), path(id, part).as_str(), Some(of.as_str()), what, &()).map(|_| ())
    };
    match order {
        Order::Ring(id) if fine(&id) => call(&id, "/findmyphone", "ring"),
        Order::Paste(id) if fine(&id) => call(&id, "/clipboard", "sendClipboard"),
        Order::Send(id, files) if fine(&id) => files.iter().try_for_each(|file| share(conn, &id, &url(file))),
        Order::Link(id) if fine(&id) => {
            let asks = all.iter().any(|p| p.id == id && p.asks);
            call(&id, "", if asks { "acceptPairing" } else { "requestPairing" })
        }
        Order::Unlink(id) if fine(&id) => {
            let linked = all.iter().any(|p| p.id == id && p.linked);
            call(&id, "", if linked { "unpair" } else { "cancelPairing" })
        }
        _ => Ok(()),
    }
}

/// A file as an address.
fn url(file: &std::path::Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-_.~".contains(&b);
    let mut out = String::from("file://");
    for b in file.as_os_str().as_bytes() {
        if plain(*b) { out.push(*b as char) } else { out.push_str(&format!("%{b:02X}")) }
    }
    out
}

/// Files that arrive, for as long as the desktop runs. It sleeps until there is one.
fn hear_files(tell: impl Fn(PathBuf) -> bool) -> zbus::Result<()> {
    let conn = Connection::session()?;
    let rule = "type='signal',interface='org.kde.kdeconnect.device.share',member='shareReceived'";
    DBusProxy::new(&conn)?.add_match_rule(rule.try_into()?)?;
    for message in MessageIterator::from(&conn) {
        let message = message?;
        if message.header().member().is_none_or(|m| m.as_str() != "shareReceived") {
            continue;
        }
        let came: Option<String> = message.body().deserialize().ok();
        if let Some(file) = came.as_deref().and_then(crate::music::file) {
            if !tell(file.into()) {
                break;
            }
        }
    }
    Ok(())
}

/// Ends the program that talks to the phone, if it runs.
fn quit(conn: &Connection) -> zbus::Result<()> {
    let bus = DBusProxy::new(conn)?;
    if bus.name_has_owner(NAME.try_into()?)? {
        let pid = bus.get_connection_unix_process_id(NAME.try_into()?)?;
        let _ = Command::new("sh").args(["-c", "kill \"$1\"", "sh", &pid.to_string()]).stdin(Stdio::null()).status();
    }
    Ok(())
}

/// Lives as long as the desktop. While the switch is off it does nothing at all.
pub fn watch(orders: &Receiver<Order>, own: &Sender<Order>, tell: impl Fn(Told) -> bool + Clone + Send + 'static) {
    let (mut wish, mut conn, mut last, mut ears) = (Wish::default(), None::<Connection>, Vec::<Phone>::new(), false);
    // Who has been told what it may do.
    let mut fitted: Vec<String> = Vec::new();
    // It has to be there before KDE Connect carries its first file.
    let (mut parcels, mut bag) = (None::<Connection>, Bag::default());
    loop {
        if wish.on && parcels.is_none() {
            parcels = crate::parcels::listen(own.clone(), Order::Parcel).map_err(|e| eprintln!("nobody hears how files fare: {e}")).ok();
        }
        if wish.on && conn.is_none() {
            conn = Builder::session().and_then(|b| b.method_timeout(PATIENCE).build()).map_err(|e| eprintln!("no phone: {e}")).ok();
        }
        if let (true, Some(conn)) = (wish.on, &conn) {
            if !std::mem::replace(&mut ears, true) {
                let tell = tell.clone();
                thread::spawn(move || {
                    if let Err(e) = hear_files(|file| tell(Told::Came(file))) {
                        eprintln!("cannot hear files from the phone: {e}");
                    }
                });
            }
            let now = read(conn).unwrap_or_else(|e| {
                eprintln!("KDE Connect does not answer: {e}");
                Vec::new()
            });
            fitted.retain(|id| now.iter().any(|p| p.id == *id && p.linked));
            for p in now.iter().filter(|p| p.linked && p.here) {
                if !fitted.contains(&p.id) && fit(conn, &p.id, wish).map_err(|e| eprintln!("the phone keeps its own ways: {e}")).is_ok() {
                    fitted.push(p.id.clone());
                }
            }
            if now != last || !list().exists() {
                let _ = write(&now);
                last.clone_from(&now);
                if !tell(Told::Phones(now)) {
                    return;
                }
            }
        }
        let order = match orders.recv_timeout(if wish.on { LOOKS } else { Duration::from_secs(86_400) }) {
            Ok(order) => order,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match order {
            Order::Wish(new) => {
                if wish.on && !new.on {
                    if let Some(Err(e)) = conn.as_ref().map(quit) {
                        eprintln!("KDE Connect stays: {e}");
                    }
                    last.clear();
                    let _ = fs::remove_file(list());
                    if !tell(Told::Phones(Vec::new())) {
                        return;
                    }
                }
                wish = new;
                fitted.clear();
            }
            Order::Look => {}
            Order::Parcel(Parcel::Moves(percent)) => {
                // A small file is there before anybody could read it.
                if bag.since.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
                    tell(Told::Says(format!("{}: {percent}% on your phone", called(&bag.files))));
                }
            }
            Order::Parcel(end) => {
                let (from, done) = (std::mem::take(&mut bag), matches!(end, Parcel::There));
                if done && !from.files.is_empty() {
                    tell(Told::Says(format!("{}: on your phone now", called(&from.files))));
                }
                if let (Parcel::Failed(at), Some(conn)) = (end, &conn) {
                    let left: Vec<PathBuf> = from.files.into_iter().skip(at).collect();
                    if !left.is_empty() {
                        another_way(conn, &from.id, left, &tell);
                    }
                }
            }
            other => {
                if let Order::Send(id, files) = &other {
                    bag.files.extend(files.iter().cloned());
                    (bag.id, bag.since) = (id.clone(), Some(Instant::now()));
                }
                if let Some(Err(e)) = conn.as_ref().filter(|_| wish.on).map(|c| carry_out(c, other, &last)) {
                    eprintln!("the phone did not do it: {e}");
                }
                // What it changed is there a moment later.
                thread::sleep(Duration::from_millis(300));
            }
        }
    }
}

/// The window to pick files, the same one apps in a box get. None if nothing was picked.
pub fn pick_files() -> zbus::Result<Vec<PathBuf>> {
    const DESK: &str = "org.freedesktop.portal.Desktop";
    let conn = Connection::session()?;
    let own = conn.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let word = format!("lwk{}", std::process::id());
    let at = format!("/org/freedesktop/portal/desktop/request/{own}/{word}");
    let request = Proxy::new(&conn, DESK, at, "org.freedesktop.portal.Request")?;
    let mut answers = request.receive_signal("Response")?;
    let how: HashMap<&str, Value> = HashMap::from([("handle_token", word.as_str().into()), ("multiple", true.into())]);
    let path = "/org/freedesktop/portal/desktop";
    conn.call_method(Some(DESK), path, Some("org.freedesktop.portal.FileChooser"), "OpenFile", &("", "Send to your phone", how))?;
    let Some(answer) = answers.next() else { return Ok(Vec::new()) };
    let (_, facts): (u32, Facts) = answer.body().deserialize()?;
    let Some(Value::Array(all)) = facts.get("uris").map(|v| &**v) else { return Ok(Vec::new()) };
    let file = |v: &Value| if let Value::Str(s) = v { crate::music::file(s).map(PathBuf::from) } else { None };
    Ok(all.iter().filter_map(file).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_one_is_meant() {
        let phone = |id: &str, linked, here| Phone { id: id.into(), linked, here, ..Phone::default() };
        let all = [phone("a", false, true), phone("b", true, false), phone("c", true, true)];
        assert_eq!(main(&all).map(|p| p.id.as_str()), Some("c"));
        assert_eq!(main(&all[..2]), None);
    }

    #[test]
    fn only_ids_become_a_path() {
        assert!(fine("a1b2_c3") && !fine("") && !fine("a/../b") && !fine("a b"));
        assert_eq!(path("ab", "/battery"), "/modules/kdeconnect/devices/ab/battery");
        assert_eq!(url("/home/lwk/a b%\u{e9}.png".as_ref()), "file:///home/lwk/a%20b%25%C3%A9.png");
    }

    #[test]
    fn nothing_moves_the_cursor_unasked() {
        let wish = Wish { on: true, notes: true, clip: true, files: true, pause: true, pad: false };
        assert!(wish.parts().iter().all(|(name, on)| *on == (*name != "kdeconnect_mousepad")));
    }
}

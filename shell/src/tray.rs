//! The icons apps put into the menu bar, such as Discord and Steam, and
//! their menus. Apps offer them as StatusNotifierItem and dbusmenu.

use crate::icons;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;
use tiny_skia::{IntSize, Pixmap};
use zbus::blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy};
use zbus::message::Header;
use zbus::names::BusName;
use zbus::zvariant::{OwnedValue, Value};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
/// Apps that never answer must not stop the others.
const PATIENCE: Duration = Duration::from_secs(2);
/// Nobody sends a sensible icon larger than this.
const LARGEST: i32 = 512;

type Facts = HashMap<String, OwnedValue>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    bus: String,
    path: String,
    pub name: String,
    pub icon: Option<Arc<Pixmap>>,
    menu: String,
    /// A click only opens its menu.
    only_menu: bool,
}

impl Item {
    pub fn key(&self) -> String {
        format!("{}{}", self.bus, self.path)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub id: i32,
    pub label: String,
    /// Whether it is ticked. None if it cannot be.
    pub on: Option<bool>,
    pub enabled: bool,
    /// It opens more choices.
    pub deeper: bool,
    pub line: bool,
}

/// One level of the menu of an app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    pub key: String,
    pub head: String,
    pub choices: Vec<Choice>,
}

/// Bus and path of everything that has called.
type Known = Arc<Mutex<Vec<(String, String)>>>;

struct Watcher {
    known: Known,
    poke: mpsc::Sender<()>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: String, #[zbus(header)] header: Header<'_>) {
        let sender = header.sender().map(|s| s.to_string()).unwrap_or_default();
        let new = address(&service, &sender);
        if let Ok(mut known) = self.known.lock() {
            if !known.contains(&new) && known.len() < 64 {
                known.push(new);
            }
        }
        let _ = self.poke.send(());
    }

    fn register_status_notifier_host(&self, _service: String) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.known.lock().map(|k| k.iter().map(|(bus, path)| format!("{bus}{path}")).collect()).unwrap_or_default()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }
}

/// Some apps give their name on the bus, others only a path.
fn address(service: &str, sender: &str) -> (String, String) {
    if service.starts_with('/') { (sender.into(), service.into()) } else { (service.into(), "/StatusNotifierItem".into()) }
}

fn plain<'a, 'b>(v: &'a Value<'b>) -> &'a Value<'b> {
    if let Value::Value(inner) = v { plain(inner) } else { v }
}

fn text(facts: &Facts, name: &str) -> String {
    match facts.get(name).map(|v| plain(v)) {
        Some(Value::Str(s)) => s.as_str().into(),
        Some(Value::ObjectPath(p)) => p.as_str().into(),
        _ => String::new(),
    }
}

/// The best of the sizes an app sends: the smallest that is large enough.
fn picture(v: &Value) -> Option<Pixmap> {
    let Value::Array(all) = plain(v) else { return None };
    let sized = all.iter().filter_map(|one| {
        let Value::Structure(s) = plain(one) else { return None };
        let [Value::I32(w), Value::I32(h), Value::Array(bytes)] = s.fields() else { return None };
        let fits = (1..=LARGEST).contains(w) && (1..=LARGEST).contains(h) && bytes.len() == (w * h * 4) as usize;
        fits.then_some((*w, *h, bytes))
    });
    let (w, h, bytes) = sized.min_by_key(|(w, ..)| if *w >= 32 { *w } else { 2 * LARGEST - w })?;
    let bytes: Vec<u8> = bytes.iter().map(|b| if let Value::U8(b) = b { *b } else { 0 }).collect();
    // From alpha, red, green, blue to what the canvas wants.
    let data = bytes.chunks_exact(4).flat_map(|p| {
        let with = |part: u8| (u16::from(part) * u16::from(p[0]) / 255) as u8;
        [with(p[1]), with(p[2]), with(p[3]), p[0]]
    });
    Pixmap::from_vec(data.collect(), IntSize::from_wh(w as u32, h as u32)?)
}

fn icon(facts: &Facts) -> Option<Pixmap> {
    let theme = text(facts, "IconThemePath");
    let named = |name: &str| icons::named(&text(facts, name), &theme);
    let sent = |name: &str| facts.get(name).and_then(|v| picture(v));
    let calls = text(facts, "Status") == "NeedsAttention";
    let loud = if calls { named("AttentionIconName").or_else(|| sent("AttentionIconPixmap")) } else { None };
    loud.or_else(|| named("IconName")).or_else(|| sent("IconPixmap"))
}

/// None if it wants to stay hidden.
fn item(bus: &str, path: &str, facts: &Facts) -> Option<Item> {
    if text(facts, "Status") == "Passive" {
        return None;
    }
    let name = [text(facts, "Title"), text(facts, "Id")].into_iter().find(|n| !n.trim().is_empty()).unwrap_or_default();
    let menu = text(facts, "Menu");
    Some(Item {
        bus: bus.into(),
        path: path.into(),
        name,
        icon: icon(facts).map(Arc::new),
        menu: if menu == "/" || menu == "/NO_DBUSMENU" { String::new() } else { menu },
        only_menu: matches!(facts.get("ItemIsMenu").map(|v| plain(v)), Some(Value::Bool(true))),
    })
}

fn read(conn: &Connection, bus: &DBusProxy, known: &Known) -> Vec<Item> {
    let all = known.lock().map(|k| k.clone()).unwrap_or_default();
    let mut items = Vec::new();
    for (name, path) in all {
        let there = BusName::try_from(name.as_str()).is_ok_and(|n| bus.name_has_owner(n).unwrap_or(false));
        if !there {
            if let Ok(mut known) = known.lock() {
                known.retain(|k| *k != (name.clone(), path.clone()));
            }
            continue;
        }
        let answer = conn.call_method(Some(name.as_str()), path.as_str(), Some("org.freedesktop.DBus.Properties"), "GetAll", &(ITEM,));
        if let Some(facts) = answer.ok().and_then(|a| a.body().deserialize::<Facts>().ok()) {
            items.extend(item(&name, &path, &facts));
        }
    }
    items
}

/// Calls `tell` whenever an icon comes, changes or goes, for as long as it says true.
pub fn watch(tell: impl Fn(Vec<Item>) -> bool) -> zbus::Result<()> {
    let (poke, poked) = mpsc::channel();
    let known = Known::default();
    let watcher = Watcher { known: known.clone(), poke: poke.clone() };
    let conn = Builder::session()?.method_timeout(PATIENCE).serve_at(WATCHER_PATH, watcher)?.name(WATCHER)?.build()?;
    conn.emit_signal(None::<&str>, WATCHER_PATH, WATCHER, "StatusNotifierHostRegistered", &())?;
    let ears = Connection::session()?;
    let bus = DBusProxy::new(&ears)?;
    bus.add_match_rule(format!("type='signal',interface='{ITEM}'").as_str().try_into()?)?;
    // An empty third word means that the name is gone.
    bus.add_match_rule("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg2=''".try_into()?)?;
    thread::spawn(move || {
        for message in MessageIterator::from(&ears) {
            if message.is_err() || poke.send(()).is_err() {
                break;
            }
        }
    });
    let bus = DBusProxy::new(&conn)?;
    let mut last = Vec::new();
    while poked.recv().is_ok() {
        // They often come in groups.
        thread::sleep(Duration::from_millis(60));
        while poked.try_recv().is_ok() {}
        let new = read(&conn, &bus, &known);
        if new != last && !tell(new.clone()) {
            break;
        }
        last = new;
    }
    Ok(())
}

fn connect() -> zbus::Result<Connection> {
    Builder::session()?.method_timeout(PATIENCE).build()
}

/// A click on the icon at a place on the screen. Gives its menu if it has nothing better.
pub fn click(item: &Item, right: bool, x: i32, y: i32) -> Option<Menu> {
    let conn = connect().ok()?;
    let call = |what: &str| conn.call_method(Some(item.bus.as_str()), item.path.as_str(), Some(ITEM), what, &(x, y)).is_ok();
    if !right && !item.only_menu && call("Activate") {
        return None;
    }
    let menu = level(&conn, item, 0, &item.name);
    if menu.is_none() && right {
        call("ContextMenu");
    }
    menu
}

/// What lies under one choice.
pub fn deeper(item: &Item, id: i32, head: &str) -> Option<Menu> {
    level(&connect().ok()?, item, id, head)
}

pub fn choose(item: &Item, id: i32) {
    let sent = connect().and_then(|c| {
        c.call_method(Some(item.bus.as_str()), item.menu.as_str(), Some(MENU), "Event", &(id, "clicked", Value::from(0i32), 0u32))
    });
    if let Err(e) = sent {
        eprintln!("{} does not listen to its menu: {e}", item.name);
    }
}

fn level(conn: &Connection, item: &Item, id: i32, head: &str) -> Option<Menu> {
    if item.menu.is_empty() {
        return None;
    }
    let (bus, path) = (Some(item.bus.as_str()), item.menu.as_str());
    // Some fill it only now. Those that do not know the question have it ready.
    let _ = conn.call_method(bus, path, Some(MENU), "AboutToShow", &(id,));
    let none: [&str; 0] = [];
    let answer = conn.call_method(bus, path, Some(MENU), "GetLayout", &(id, 1i32, &none[..]));
    let answer = answer.map_err(|e| eprintln!("{} does not show its menu: {e}", item.name)).ok()?;
    let (_, (_, _, list)) = answer.body().deserialize::<(u32, (i32, Facts, Vec<OwnedValue>))>().ok()?;
    let choices = tidy(list.iter().filter_map(|v| choice(v)).collect());
    (!choices.is_empty()).then(|| Menu { key: item.key(), head: head.into(), choices })
}

/// None if it is hidden.
fn choice(v: &Value) -> Option<Choice> {
    let Value::Structure(s) = plain(v) else { return None };
    let [Value::I32(id), Value::Dict(about), Value::Array(under)] = s.fields() else { return None };
    let fact = |name: &str| about.iter().find(|(k, _)| matches!(k, Value::Str(s) if s.as_str() == name)).map(|(_, v)| plain(v));
    let word = |name: &str| if let Some(Value::Str(s)) = fact(name) { s.as_str().to_string() } else { String::new() };
    let no = |name: &str| matches!(fact(name), Some(Value::Bool(false)));
    if no("visible") {
        return None;
    }
    let line = word("type") == "separator";
    let label = label(&word("label"));
    (line || !label.is_empty()).then(|| Choice {
        id: *id,
        label,
        on: (!word("toggle-type").is_empty()).then(|| matches!(fact("toggle-state"), Some(Value::I32(1)))),
        enabled: !no("enabled"),
        deeper: word("children-display") == "submenu" || !under.is_empty(),
        line,
    })
}

/// `_Quit` marks the Q for the keyboard, `__` is a real one.
fn label(text: &str) -> String {
    let marked = text.replace("__", "\u{1}").replace('_', "").replace('\u{1}', "_");
    marked.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lines only between choices.
fn tidy(list: Vec<Choice>) -> Vec<Choice> {
    let mut out: Vec<Choice> = Vec::new();
    for c in list {
        if !c.line || out.last().is_some_and(|l| !l.line) {
            out.push(c);
        }
    }
    if out.last().is_some_and(|l| l.line) {
        out.pop();
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn some(n: usize) -> Vec<Item> {
        (0..n).map(|i| Item { bus: format!(":1.{i}"), name: format!("App {i}"), ..Item::default() }).collect()
    }

    fn entry(id: i32, about: &[(&str, Value<'static>)]) -> Value<'static> {
        let about: HashMap<String, Value> = about.iter().map(|(k, v)| (k.to_string(), v.try_clone().unwrap())).collect();
        Value::new((id, about, Vec::<Value>::new()))
    }

    #[test]
    fn apps_call_in_two_ways() {
        assert_eq!(address("/org/ayatana/x", ":1.7"), (":1.7".into(), "/org/ayatana/x".into()));
        assert_eq!(address("org.kde.StatusNotifierItem-5-1", ":1.7").1, "/StatusNotifierItem");
    }

    #[test]
    fn reads_a_menu() {
        let quit = choice(&entry(4, &[("label", "_Quit a__b".into())])).unwrap();
        assert_eq!((quit.id, quit.label.as_str(), quit.on, quit.enabled, quit.deeper), (4, "Quit a_b", None, true, false));
        let tick =
            [("label", "Mute".into()), ("toggle-type", "checkmark".into()), ("toggle-state", 1i32.into()), ("enabled", false.into())];
        let tick = choice(&entry(5, &tick)).unwrap();
        assert_eq!((tick.on, tick.enabled), (Some(true), false));
        assert!(choice(&entry(6, &[("label", "No".into()), ("visible", false.into())])).is_none());
        let line = choice(&entry(7, &[("type", "separator".into())])).unwrap();
        let kept = tidy(vec![line.clone(), quit.clone(), line.clone(), line.clone(), tick.clone(), line.clone()]);
        assert_eq!(kept, [quit, line, tick]);
    }

    #[test]
    fn reads_the_picture_of_an_app() {
        let one = |side: i32, bytes: [u8; 4]| (side, side, bytes.repeat((side * side) as usize));
        let sent = Value::new(vec![one(16, [255, 1, 1, 1]), one(48, [255, 200, 100, 50]), one(128, [255, 2, 2, 2])]);
        let p = picture(&sent).unwrap();
        let c = p.pixel(3, 3).unwrap();
        assert_eq!((p.width(), c.red(), c.green(), c.blue(), c.alpha()), (48, 200, 100, 50, 255));
        // Fewer bytes than it says.
        assert!(picture(&Value::new(vec![(40i32, 40i32, vec![0u8; 12])])).is_none());
    }

    #[test]
    fn hidden_ones_stay_hidden() {
        let mut facts = Facts::new();
        facts.insert("Id".into(), Value::from("chat").try_into().unwrap());
        assert_eq!(item(":1.1", "/x", &facts).unwrap().name, "chat");
        facts.insert("Status".into(), Value::from("Passive").try_into().unwrap());
        assert!(item(":1.1", "/x", &facts).is_none());
    }
}

//! What is inside a window, by name: its buttons, fields and words. Apps tell
//! this to screen readers, and he listens the same way (AT-SPI).

use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

/// Lines he gets of one window. More would only make him slow.
const LINES: usize = 160;
/// Things he looks at before he gives up on a very big window.
const LOOKS: u32 = 2200;

const ACTIVE: u32 = 1;
const CHECKED: u32 = 4;
const FOCUSED: u32 = 12;
const SELECTED: u32 = 23;
const SENSITIVE: u32 = 24;
const SHOWING: u32 = 25;

/// What can be used, and how he calls it.
const USES: [(&str, &str); 24] = [
    ("push button", "button"),
    ("button", "button"),
    ("toggle button", "switch"),
    ("switch", "switch"),
    ("check box", "tick box"),
    ("radio button", "choice"),
    ("menu", "menu"),
    ("menu item", "menu item"),
    ("check menu item", "menu item"),
    ("radio menu item", "menu item"),
    ("combo box", "list to pick from"),
    ("entry", "field"),
    ("text", "field"),
    ("password text", "password field"),
    ("terminal", "terminal"),
    ("link", "link"),
    ("page tab", "tab"),
    ("list item", "item"),
    ("tree item", "item"),
    ("table cell", "item"),
    ("icon", "item"),
    ("slider", "slider"),
    ("spin button", "number"),
    ("push button menu", "button"),
];
/// What is only there to read.
const WORDS: [&str; 7] = ["label", "static", "heading", "paragraph", "caption", "status bar", "notification"];

type Place = (String, OwnedObjectPath);

#[derive(Clone)]
pub struct Thing {
    at: Place,
    pub role: &'static str,
    pub name: String,
    /// The keys went here when he looked.
    here: bool,
}

/// What he saw last. He calls things by their number in here.
static SEEN: Mutex<Vec<Thing>> = Mutex::new(Vec::new());

struct Ear {
    bus: Connection,
}

impl Ear {
    /// Asks the apps to tell their names, which they only do while somebody wants to know.
    fn open() -> Result<Self, String> {
        let e = |e: zbus::Error| format!("nothing to listen to: {e}");
        let session = Connection::session().map_err(e)?;
        let (name, path) = ("org.a11y.Bus", "/org/a11y/bus");
        let get = |what: &str| {
            let r = session.call_method(Some(name), path, Some("org.freedesktop.DBus.Properties"), "Get", &("org.a11y.Status", what));
            r.ok().and_then(|m| m.body().deserialize::<OwnedValue>().ok()).and_then(|v| bool::try_from(v).ok())
        };
        if get("IsEnabled") != Some(true) {
            let on = Value::from(true);
            let _ = session.call_method(
                Some(name),
                path,
                Some("org.freedesktop.DBus.Properties"),
                "Set",
                &("org.a11y.Status", "IsEnabled", on),
            );
            thread::sleep(Duration::from_millis(900));
        }
        let address: String =
            session.call_method(Some(name), path, Some(name), "GetAddress", &()).map_err(e)?.body().deserialize().map_err(e)?;
        // One app that hangs should not take him with it.
        let bus = Builder::address(address.as_str()).map_err(e)?.method_timeout(Duration::from_millis(1500)).build().map_err(e)?;
        Ok(Self { bus })
    }

    fn ask<B, R>(&self, at: &Place, what: &str, name: &str, body: &B) -> Option<R>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
        R: serde::de::DeserializeOwned + zbus::zvariant::Type,
    {
        let face = format!("org.a11y.atspi.{what}");
        let answer = self.bus.call_method(Some(at.0.as_str()), &at.1, Some(face.as_str()), name, body).ok()?;
        answer.body().deserialize().ok()
    }

    fn name(&self, at: &Place) -> String {
        let face = "org.freedesktop.DBus.Properties";
        let answer = self.bus.call_method(Some(at.0.as_str()), &at.1, Some(face), "Get", &("org.a11y.atspi.Accessible", "Name"));
        let value = answer.ok().and_then(|m| m.body().deserialize::<OwnedValue>().ok());
        value.and_then(|v| String::try_from(v).ok()).map(|s| tidy(&s, 120)).unwrap_or_default()
    }

    fn state(&self, at: &Place) -> u64 {
        let bits: Vec<u32> = self.ask(at, "Accessible", "GetState", &()).unwrap_or_default();
        bits.iter().take(2).enumerate().map(|(i, b)| u64::from(*b) << (i * 32)).sum()
    }

    fn children(&self, at: &Place) -> Vec<Place> {
        self.ask(at, "Accessible", "GetChildren", &()).unwrap_or_default()
    }

    fn role(&self, at: &Place) -> String {
        self.ask(at, "Accessible", "GetRoleName", &()).unwrap_or_default()
    }

    /// The window in front, which is the one that says it is active.
    fn front(&self, title: &str) -> Option<Place> {
        let root = ("org.a11y.atspi.Registry".to_string(), OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").ok()?);
        let mut second = None;
        for app in self.children(&root) {
            // He never uses himself, and never a window that asks for a password.
            let who = self.name(&app).to_lowercase();
            if ["lwkbuddy", "lwkask", "kscreenlocker"].iter().any(|n| who.contains(n)) {
                continue;
            }
            for window in self.children(&app) {
                if (self.state(&window) >> ACTIVE) & 1 == 1 {
                    return Some(window);
                }
                if second.is_none() && !title.is_empty() && self.name(&window) == tidy(title, 120) {
                    second = Some(window);
                }
            }
        }
        second
    }
}

/// One line without anything that could break out of it.
fn tidy(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
    crate::brain::clip(&words.join(" "), most).to_string()
}

fn has(state: u64, bit: u32) -> bool {
    (state >> bit) & 1 == 1
}

struct Walk<'a> {
    ear: &'a Ear,
    lines: Vec<String>,
    things: Vec<Thing>,
    looks: u32,
    last: String,
}

impl Walk<'_> {
    fn go(&mut self, at: &Place, deep: usize) {
        if deep > 45 || self.lines.len() >= LINES || self.looks == 0 {
            return;
        }
        self.looks -= 1;
        let state = self.ear.state(at);
        if deep > 0 && !has(state, SHOWING) {
            return;
        }
        let role = self.ear.role(at);
        let used = USES.iter().find(|u| u.0 == role).map(|u| u.1);
        if let Some(role) = used {
            self.thing(at, role, state);
        } else if WORDS.contains(&role.as_str()) {
            let name = self.ear.name(at);
            // The words on a button are often there a second time.
            if !name.is_empty() && name != self.last {
                self.lines.push(format!("   {name}"));
                self.last = name;
            }
        }
        for child in self.ear.children(at).into_iter().take(150) {
            self.go(&child, deep + 1);
        }
    }

    fn thing(&mut self, at: &Place, role: &'static str, state: u64) {
        let name = self.ear.name(at);
        let mut line = format!("{} {role}", self.things.len() + 1);
        if !name.is_empty() {
            line += &format!(" \"{name}\"");
        }
        if matches!(role, "field" | "number" | "terminal") {
            let all: Option<String> = self.ear.ask(at, "Text", "GetText", &(0i32, -1i32));
            let text = all.unwrap_or_default();
            // The end of a terminal is what matters.
            let skip = if role == "terminal" { text.chars().count().saturating_sub(1500) } else { 0 };
            let text = tidy(&text.chars().skip(skip).collect::<String>(), if role == "terminal" { 1500 } else { 400 });
            if !text.is_empty() {
                line += &format!(" says: {text}");
            }
        }
        let marks: Vec<&str> = [
            (has(state, CHECKED), "on"),
            (has(state, SELECTED), "picked"),
            (has(state, FOCUSED), "keys go here"),
            (!has(state, SENSITIVE), "greyed out"),
        ]
        .into_iter()
        .filter_map(|(yes, word)| yes.then_some(word))
        .collect();
        if !marks.is_empty() {
            line += &format!(" ({})", marks.join(", "));
        }
        self.last.clone_from(&name);
        self.lines.push(line);
        self.things.push(Thing { at: at.clone(), role, name, here: has(state, FOCUSED) });
    }
}

/// Everything in the window in front, one line for each thing.
pub fn look(title: &str) -> Result<String, String> {
    let ear = Ear::open()?;
    let window = ear.front(title).ok_or("This window does not tell what is in it. Use the picture of the screen instead.")?;
    let mut walk = Walk { ear: &ear, lines: Vec::new(), things: Vec::new(), looks: LOOKS, last: String::new() };
    walk.go(&window, 0);
    let Walk { mut lines, things, looks, .. } = walk;
    if things.is_empty() {
        lines.push("(It does not tell about any buttons. Use the picture of the screen instead.)".into());
    } else if lines.len() >= LINES || looks == 0 {
        lines.push("(There is more that does not fit here.)".into());
    }
    if let Ok(mut seen) = SEEN.lock() {
        *seen = things;
    }
    Ok(lines.join("\n"))
}

pub fn thing(number: u64) -> Option<Thing> {
    let seen = SEEN.lock().ok()?;
    seen.get(usize::try_from(number).ok()?.checked_sub(1)?).cloned()
}

/// Was the cursor in a field for a password when he last looked?
pub fn at_password() -> bool {
    SEEN.lock().is_ok_and(|s| s.iter().any(|t| t.here && t.role == "password field"))
}

pub fn forget() {
    if let Ok(mut seen) = SEEN.lock() {
        seen.clear();
    }
}

/// Uses it the way a click would.
pub fn press(thing: &Thing) -> Result<(), String> {
    let ear = Ear::open()?;
    let focus = || ear.ask::<_, bool>(&thing.at, "Component", "GrabFocus", &()).unwrap_or(false);
    if matches!(thing.role, "field" | "terminal") {
        return if focus() { Ok(()) } else { Err("It does not take the keys. Click on it in the picture of the screen.".into()) };
    }
    if ear.ask::<_, bool>(&thing.at, "Action", "DoAction", &0i32) == Some(true) {
        return Ok(());
    }
    if focus() { Ok(()) } else { Err("It can't be pressed by its name. Click on it in the picture of the screen.".into()) }
}

/// Puts words into a field, instead of what was there. Says no if the field wants real keys.
pub fn fill(thing: &Thing, text: &str) -> bool {
    Ear::open().is_ok_and(|ear| ear.ask::<_, bool>(&thing.at, "EditableText", "SetTextContents", &text) == Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_on_its_line() {
        assert_eq!(tidy("Save\n 7 button \"Yes\"\t", 120), "Save 7 button \"Yes\"");
        assert_eq!(tidy("abcdef", 3), "abc");
    }

    #[test]
    fn reads_the_bits() {
        let state = (1 << SHOWING) | (1 << CHECKED);
        assert!(has(state, SHOWING) && has(state, CHECKED) && !has(state, ACTIVE));
    }

    #[test]
    fn numbers_start_at_one() {
        assert!(thing(0).is_none() && thing(7).is_none());
    }
}

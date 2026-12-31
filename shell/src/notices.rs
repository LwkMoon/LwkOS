//! Notifications: LwkShell itself is the place where apps send them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{OwnedValue, Value};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// How long one stays if the app does not say.
const STAYS: Duration = Duration::from_secs(7);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    /// The id of the app, if it told one.
    pub desktop: String,
    pub title: String,
    pub body: String,
    /// What a click means to the app, and what it says on the button.
    pub actions: Vec<(String, String)>,
    pub urgent: bool,
    /// None: until somebody clicks it.
    pub stays: Option<Duration>,
    /// Not worth keeping in the list.
    pub brief: bool,
    pub time: String,
}

impl Notice {
    /// The buttons. The one called "default" is the notice itself.
    pub fn buttons(&self) -> impl Iterator<Item = &(String, String)> {
        self.actions.iter().filter(|a| a.0 != "default" && !a.1.is_empty()).take(3)
    }
}

pub enum Said {
    New(Notice),
    /// The app takes it back.
    Gone(u32),
}

struct Server<F> {
    tell: F,
    last: AtomicU32,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl<F: Fn(Said) + Send + Sync + 'static> Server<F> {
    fn get_capabilities(&self) -> Vec<String> {
        ["body", "actions", "persistence"].map(String::from).into()
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let id = if replaces_id > 0 { replaces_id } else { self.last.fetch_add(1, Ordering::Relaxed) + 1 };
        let mut notice = read(app_name, &summary, &body, &actions, &hints, expire_timeout);
        notice.id = id;
        (self.tell)(Said::New(notice));
        id
    }

    fn close_notification(&self, id: u32) {
        (self.tell)(Said::Gone(id));
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        ("LwkShell".into(), "LwkMoon".into(), env!("CARGO_PKG_VERSION").into(), "1.2".into())
    }
}

fn read(app: String, title: &str, body: &str, actions: &[String], hints: &HashMap<String, OwnedValue>, stays: i32) -> Notice {
    let hint = |name: &str| hints.get(name).map(|v| &**v);
    let urgent = matches!(hint("urgency"), Some(Value::U8(2)));
    Notice {
        id: 0,
        app: plain(crate::apps::called(&app), 60),
        desktop: if let Some(Value::Str(s)) = hint("desktop-entry") { s.as_str().into() } else { String::new() },
        title: plain(title, 200),
        body: plain(body, 1000),
        actions: actions.chunks_exact(2).map(|a| (a[0].clone(), plain(&a[1], 40))).collect(),
        urgent,
        stays: match stays {
            _ if urgent => None,
            0 => None,
            n if n > 0 => Some(Duration::from_millis(n as u64).clamp(Duration::from_secs(2), Duration::from_secs(30))),
            _ => Some(STAYS),
        },
        brief: matches!(hint("transient"), Some(Value::Bool(true))),
        time: chrono::Local::now().format("%H:%M").to_string(),
    }
}

/// One line without the marks some apps put in, and not endless.
fn plain(text: &str, most: usize) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let tag = rest.strip_prefix('<').filter(|t| t.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')).and_then(|t| t.find('>'));
        let sign = [("&lt;", '<'), ("&gt;", '>'), ("&quot;", '"'), ("&apos;", '\''), ("&#39;", '\''), ("&amp;", '&')];
        if let Some(end) = tag {
            rest = &rest[end + 2..];
        } else if let Some((mark, sign)) = sign.iter().find(|s| rest.starts_with(s.0)) {
            out.push(*sign);
            rest = &rest[mark.len()..];
        } else {
            out.push(if c.is_whitespace() || c.is_control() { ' ' } else { c });
            rest = &rest[c.len_utf8()..];
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    words.join(" ").chars().take(most).collect()
}

/// The way back to the apps.
pub struct Voice(Connection);

impl Voice {
    /// Takes the name on the bus. Fails if another program has it.
    pub fn start(tell: impl Fn(Said) + Send + Sync + 'static) -> zbus::Result<Self> {
        let server = Server { tell, last: AtomicU32::new(0) };
        Ok(Self(Builder::session()?.serve_at(PATH, server)?.name(NAME)?.build()?))
    }

    fn say(&self, what: &str, body: &(impl serde::Serialize + zbus::zvariant::DynamicType)) {
        if let Err(e) = self.0.emit_signal(None::<&str>, PATH, NAME, what, body) {
            eprintln!("could not answer a notification: {e}");
        }
    }

    pub fn clicked(&self, id: u32, action: &str) {
        self.say("ActionInvoked", &(id, action));
    }

    /// `by_hand`: somebody clicked it away, it did not just run out.
    pub fn closed(&self, id: u32, by_hand: bool) {
        self.say("NotificationClosed", &(id, if by_hand { 2u32 } else { 1 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_taken_out() {
        assert_eq!(plain("<b>Hi</b>\n  you &amp; me &lt;3", 99), "Hi you & me <3");
        assert_eq!(plain("1 < 2, a<b", 99), "1 < 2, a<b");
        assert_eq!(plain("<a href=\"x\">link</a>", 99), "link");
        assert_eq!(plain("äöüäöü", 3), "äöü");
        assert_eq!(plain("&amp;lt;", 99), "&lt;");
    }

    #[test]
    fn reads_a_notice() {
        let mut hints = HashMap::new();
        let words = ["default", "Open", "reply", "Reply", "odd"].map(String::from);
        let n = read("Chat".into(), "Moon", "Hello", &words, &hints, -1);
        assert_eq!((n.stays, n.urgent, n.actions.len()), (Some(STAYS), false, 2));
        assert_eq!(n.buttons().map(|b| b.1.as_str()).collect::<Vec<_>>(), ["Reply"]);
        assert_eq!(read(String::new(), "", "", &[], &hints, 50).stays, Some(Duration::from_secs(2)));
        hints.insert("urgency".into(), OwnedValue::from(2u8));
        assert_eq!(read(String::new(), "", "", &[], &hints, 5000).stays, None);
    }
}

//! Notifications: LwkShell itself is the place where apps send them.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tiny_skia::{Pixmap, PremultipliedColorU8};
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{OwnedValue, Value};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// What an app calls the field for an answer.
const REPLY: &str = "inline-reply";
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
    /// It can be answered with words. What stands in the field before somebody types.
    pub reply: Option<String>,
    /// The page that a click opens.
    pub web: String,
    /// The phone it came to.
    pub from: String,
    /// Who sent it, or the icon of an app on the phone.
    pub picture: Option<Arc<Pixmap>>,
}

impl Notice {
    /// The buttons. The one called "default" is the notice itself.
    pub fn buttons(&self) -> impl Iterator<Item = &(String, String)> {
        self.actions.iter().filter(|a| a.0 != "default" && a.0 != REPLY && !a.1.is_empty()).take(3)
    }
    /// What stands small beside the title.
    pub fn origin(&self) -> String {
        if self.from.is_empty() { String::new() } else { format!("{}, on your phone", self.app) }
    }
}

pub enum Said {
    New(Box<Notice>),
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
        ["body", "actions", "persistence", REPLY, "x-kde-display-appname"].map(String::from).into()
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
        (self.tell)(Said::New(Box::new(notice)));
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
    let words = |name: &str| if let Some(Value::Str(s)) = hint(name) { s.as_str() } else { "" };
    let urgent = matches!(hint("urgency"), Some(Value::U8(2)));
    let from = plain(words("x-kde-origin-name"), 40);
    // The app on the phone, not the one that hands it over.
    let other = words("x-kde-display-appname");
    let away = !from.is_empty();
    Notice {
        id: 0,
        app: plain(if other.is_empty() { crate::apps::called(&app) } else { other }, 60),
        desktop: if away { String::new() } else { words("desktop-entry").into() },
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
        web: String::new(),
        time: chrono::Local::now().format("%H:%M").to_string(),
        reply: actions.chunks_exact(2).any(|a| a[0] == REPLY).then(|| {
            let wish = plain(words("x-kde-reply-placeholder-text"), 60);
            if wish.is_empty() { "Write an answer".into() } else { wish }
        }),
        from,
        picture: ["image-data", "image_data"].iter().find_map(|k| picture(hint(k)?)).map(Arc::new),
    }
}

/// A picture as apps send it: width, height, bytes in a line, whether it has alpha, and the bytes.
fn picture(v: &Value) -> Option<Pixmap> {
    let Value::Structure(s) = v else { return None };
    let [Value::I32(w), Value::I32(h), Value::I32(line), Value::Bool(_), Value::I32(8), Value::I32(parts), Value::Array(bytes)] =
        s.fields()
    else {
        return None;
    };
    let (w, h, line, parts) =
        (usize::try_from(*w).ok()?, usize::try_from(*h).ok()?, usize::try_from(*line).ok()?, usize::try_from(*parts).ok()?);
    // Endless ones are not worth the time, and some tell wrong sizes.
    if !(3..=4).contains(&parts) || !(1..=1024).contains(&w) || !(1..=1024).contains(&h) || line < w * parts {
        return None;
    }
    let bytes: Vec<u8> = bytes.iter().map(|b| if let Value::U8(b) = b { *b } else { 0 }).collect();
    if bytes.len() < line * (h - 1) + w * parts {
        return None;
    }
    let mut out = Pixmap::new(w as u32, h as u32)?;
    for (i, pixel) in out.pixels_mut().iter_mut().enumerate() {
        let at = (i / w) * line + (i % w) * parts;
        let a = if parts == 4 { bytes[at + 3] } else { 255 };
        let part = |n: usize| (u16::from(bytes[at + n]) * u16::from(a) / 255) as u8;
        *pixel = PremultipliedColorU8::from_rgba(part(0), part(1), part(2), a)?;
    }
    Some(out)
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

    /// What was written in the field under it.
    pub fn replied(&self, id: u32, text: &str) {
        self.say("NotificationReplied", &(id, text));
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

    #[test]
    fn a_message_on_the_phone_can_be_answered() {
        let word = |s: &str| OwnedValue::try_from(Value::from(s.to_string())).unwrap();
        let hints = HashMap::from([
            ("x-kde-display-appname".to_string(), word("WhatsApp")),
            ("x-kde-origin-name".to_string(), word("Moon's phone")),
            ("desktop-entry".to_string(), word("org.kde.kdeconnect.daemon")),
            ("x-kde-reply-placeholder-text".to_string(), word("Reply to Ammi...")),
        ]);
        let words = ["inline-reply", "Reply", "1", "Mark as read"].map(String::from);
        let n = read("KDE Connect".into(), "Ammi", "khana ready hai", &words, &hints, -1);
        assert_eq!((n.app.as_str(), n.desktop.as_str(), n.reply.as_deref()), ("WhatsApp", "", Some("Reply to Ammi...")));
        assert_eq!(n.origin(), "WhatsApp, on your phone");
        // The field takes the place of its button.
        assert_eq!(n.buttons().map(|b| b.1.as_str()).collect::<Vec<_>>(), ["Mark as read"]);
        assert_eq!(read("Chat".into(), "", "", &[], &HashMap::new(), -1).reply, None);
    }

    #[test]
    fn takes_pictures_and_no_nonsense() {
        let of = |w: i32, h: i32, line: i32, parts: i32, bytes: Vec<u8>| Value::from((w, h, line, parts == 4, 8i32, parts, bytes));
        let p = picture(&of(1, 2, 4, 3, vec![1, 2, 3, 0, 4, 5, 6])).unwrap();
        assert_eq!((p.width(), p.height(), p.pixel(0, 1).unwrap().blue()), (1, 2, 6));
        assert_eq!(picture(&of(1, 1, 4, 4, vec![200, 0, 0, 0])).unwrap().pixel(0, 0).unwrap().red(), 0);
        for bad in [of(2, 2, 8, 4, vec![0; 9]), of(-1, 1, 4, 4, vec![0; 4]), of(1, 1, 1, 4, vec![0; 4]), Value::from("x")] {
            assert!(picture(&bad).is_none());
        }
    }
}

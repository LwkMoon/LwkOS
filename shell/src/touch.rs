//! The phone as touchpad and keyboard. KDE Connect asks the desktop for that through the portal
//! for remote desktops, and this is the part of it that answers. It only runs while it is used.
//! Nobody but KDE Connect gets in, and only with your switch on.

use crate::settings::Settings;
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use xkbcommon::xkb;
use zbus::blocking;
use zbus::object_server::ObjectServer;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const NAME: &str = "org.freedesktop.impl.portal.desktop.lwk";
const SHIFT: u32 = 42;
const ALTGR: u32 = 100;
type Facts = HashMap<String, OwnedValue>;

#[derive(Default)]
struct Seat {
    hand: Option<OrgKdeKwinFakeInput>,
    seat: Option<wl_seat::WlSeat>,
    /// Which key writes what: the number of the key, and how far to shift for it.
    map: HashMap<u32, (u32, u32)>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Seat {
    fn event(s: &mut Self, all: &wl_registry::WlRegistry, e: wl_registry::Event, (): &(), _: &Connection, q: &QueueHandle<Self>) {
        let wl_registry::Event::Global { name, interface, version } = e else { return };
        match interface.as_str() {
            "org_kde_kwin_fake_input" if version >= 4 => s.hand = Some(all.bind(name, 4, q, ())),
            "wl_seat" => {
                let seat: wl_seat::WlSeat = all.bind(name, version.min(5), q, ());
                seat.get_keyboard(q, ());
                s.seat = Some(seat);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Seat {
    fn event(s: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, (): &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_keyboard::Event::Keymap { format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1), fd, .. } = e {
            // Read by its name, as others hold the same one.
            let text = std::fs::read(format!("/proc/self/fd/{}", fd.as_raw_fd())).unwrap_or_default();
            let text = String::from_utf8_lossy(&text).trim_end_matches('\0').to_string();
            let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
            if let Some(map) = xkb::Keymap::new_from_string(&context, text, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS) {
                s.map = written(&map);
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Seat {
    fn event(_: &mut Self, _: &wl_seat::WlSeat, _: wl_seat::Event, (): &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<OrgKdeKwinFakeInput, ()> for Seat {
    fn event(
        _: &mut Self,
        _: &OrgKdeKwinFakeInput,
        _: <OrgKdeKwinFakeInput as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Every letter and sign of the first layout. The easiest way to each one counts.
fn written(map: &xkb::Keymap) -> HashMap<u32, (u32, u32)> {
    let mut all = HashMap::new();
    for level in 0..4 {
        for key in map.min_keycode().raw()..=map.max_keycode().raw() {
            for sym in map.key_get_syms_by_level(key.into(), 0, level) {
                // Numbers on the right come last, they need another lock.
                if sym.raw() != 0 && key >= 8 {
                    all.entry(sym.raw()).or_insert((key - 8, level));
                }
            }
        }
    }
    all
}

struct Hand {
    queue: EventQueue<Seat>,
    seat: Seat,
    hand: OrgKdeKwinFakeInput,
    shift: bool,
}

impl Hand {
    fn reach() -> Result<Self, String> {
        let words = |e: &dyn std::fmt::Display| format!("KWin did not answer: {e}");
        let conn = Connection::connect_to_env().map_err(|e| words(&e))?;
        let mut queue = conn.new_event_queue();
        conn.display().get_registry(&queue.handle(), ());
        let mut seat = Seat::default();
        for _ in 0..3 {
            queue.roundtrip(&mut seat).map_err(|e| words(&e))?;
        }
        let hand = seat.hand.clone().ok_or("KWin does not let the phone use the mouse and the keys")?;
        hand.authenticate("LwkOS".into(), "your phone is the touchpad".into());
        Ok(Self { queue, seat, hand, shift: false })
    }

    /// Everything goes out at once. Waiting for an answer would make the pointer lag.
    fn send(&mut self) -> Result<(), String> {
        self.queue.flush().map_err(|e| e.to_string())?;
        self.queue.dispatch_pending(&mut self.seat).map(drop).map_err(|e| e.to_string())
    }

    fn key(&mut self, key: u32, down: bool) {
        if key == SHIFT {
            self.shift = down;
        }
        self.hand.keyboard_key(key, u32::from(down));
    }

    fn sign(&mut self, sym: u32, down: bool) {
        let Some((key, level)) = self.seat.map.get(&sym).copied() else { return };
        let (shift, altgr) = (level % 2 == 1 && !self.shift, level >= 2);
        if down {
            if shift {
                self.hand.keyboard_key(SHIFT, 1);
            }
            if altgr {
                self.hand.keyboard_key(ALTGR, 1);
            }
            self.hand.keyboard_key(key, 1);
        } else {
            self.hand.keyboard_key(key, 0);
            if altgr {
                self.hand.keyboard_key(ALTGR, 0);
            }
            if shift {
                self.hand.keyboard_key(SHIFT, 0);
            }
        }
    }
}

struct Portal {
    hand: Mutex<Option<Hand>>,
    /// The ones that were let in.
    open: Mutex<Vec<String>>,
    /// Whether the switch was on, and when that was looked up.
    on: Mutex<Option<(Instant, bool)>>,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The path of a session says who asked: ".../session/1_50/name" is ":1.50".
fn who(session: &str) -> Option<String> {
    let name = session.strip_prefix("/org/freedesktop/portal/desktop/session/")?.split('/').next()?;
    let fine = !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit() || b == b'_');
    fine.then(|| format!(":{}", name.replace('_', ".")))
}

async fn allowed(conn: &zbus::Connection, session: &str) -> bool {
    if !switched() {
        return false;
    }
    let Some(name) = who(session) else { return false };
    let bus = "org.freedesktop.DBus";
    let pid = conn.call_method(Some(bus), "/org/freedesktop/DBus", Some(bus), "GetConnectionUnixProcessID", &(name,)).await;
    let pid: Option<u32> = pid.ok().and_then(|m| m.body().deserialize().ok());
    let exe = pid.and_then(|p| std::fs::read_link(format!("/proc/{p}/exe")).ok());
    exe.is_some_and(|e| e.ends_with("kdeconnectd") && e.starts_with("/usr"))
}

/// KDE Connect only begins to listen for an answer once its question came back. One that is
/// faster than that is never heard, and then it waits forever.
fn breath() {
    std::thread::sleep(Duration::from_millis(250));
}

fn switched() -> bool {
    let s = Settings::load();
    s.phone && s.phone_pad
}

impl Portal {
    /// The switch counts at once, also for who is in already.
    fn wanted(&self) -> bool {
        let mut on = held(&self.on);
        match *on {
            Some((at, yes)) if at.elapsed() < Duration::from_secs(1) => yes,
            _ => on.insert((Instant::now(), switched())).1,
        }
    }

    fn with(&self, session: &OwnedObjectPath, deed: impl Fn(&mut Hand)) {
        if !held(&self.open).iter().any(|s| s == session.as_str()) || !self.wanted() {
            return;
        }
        let mut hand = held(&self.hand);
        // KWin may have started again in between.
        for _ in 0..2 {
            if hand.is_none() {
                *hand = Hand::reach().map_err(|e| eprintln!("lwkshell touch: {e}")).ok();
            }
            let Some(h) = hand.as_mut() else { return };
            deed(h);
            if h.send().is_ok() {
                return;
            }
            *hand = None;
        }
    }
}

struct Session;

#[zbus::interface(name = "org.freedesktop.impl.portal.Session")]
impl Session {
    async fn close(&self, #[zbus(header)] header: zbus::message::Header<'_>, #[zbus(object_server)] server: &ObjectServer) {
        let Some(path) = header.path() else { return };
        if let Ok(portal) = server.interface::<_, Portal>("/org/freedesktop/portal/desktop").await {
            held(&portal.get().await.open).retain(|s| s != path.as_str());
        }
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        1
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.RemoteDesktop")]
impl Portal {
    async fn create_session(
        &self,
        _handle: OwnedObjectPath,
        session: OwnedObjectPath,
        _app: String,
        _options: Facts,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Facts) {
        let yes = allowed(conn, session.as_str()).await;
        if !yes {
            eprintln!("lwkshell touch: {} was not let in", session.as_str());
            return (2, Facts::new());
        }
        let _ = server.at(&session, Session).await;
        held(&self.open).push(session.to_string());
        breath();
        (0, Facts::new())
    }

    fn select_devices(&self, _handle: OwnedObjectPath, session: OwnedObjectPath, _app: String, _options: Facts) -> (u32, Facts) {
        breath();
        (if held(&self.open).contains(&session.to_string()) { 0 } else { 2 }, Facts::new())
    }

    fn start(&self, _handle: OwnedObjectPath, session: OwnedObjectPath, _app: String, _window: String, _options: Facts) -> (u32, Facts) {
        if !held(&self.open).contains(&session.to_string()) {
            return (2, Facts::new());
        }
        breath();
        eprintln!("lwkshell touch: your phone may use the mouse and the keys");
        // Keyboard and pointer.
        (0, Facts::from([("devices".to_string(), OwnedValue::try_from(Value::U32(3)).expect("a number"))]))
    }

    fn notify_pointer_motion(&self, session: OwnedObjectPath, _options: Facts, dx: f64, dy: f64) {
        self.with(&session, |h| h.hand.pointer_motion(dx, dy));
    }

    fn notify_pointer_button(&self, session: OwnedObjectPath, _options: Facts, button: i32, state: u32) {
        self.with(&session, |h| h.hand.button(button.unsigned_abs(), state.min(1)));
    }

    fn notify_pointer_axis(&self, session: OwnedObjectPath, _options: Facts, dx: f64, dy: f64) {
        self.with(&session, |h| {
            for (axis, by) in [(0, dy), (1, dx)] {
                if by != 0.0 {
                    h.hand.axis(axis, by);
                }
            }
        });
    }

    fn notify_pointer_axis_discrete(&self, session: OwnedObjectPath, _options: Facts, axis: u32, steps: i32) {
        self.with(&session, |h| h.hand.axis(axis.min(1), 15.0 * f64::from(steps)));
    }

    fn notify_keyboard_keycode(&self, session: OwnedObjectPath, _options: Facts, keycode: i32, state: u32) {
        self.with(&session, |h| h.key(keycode.unsigned_abs(), state > 0));
    }

    fn notify_keyboard_keysym(&self, session: OwnedObjectPath, _options: Facts, keysym: i32, state: u32) {
        self.with(&session, |h| h.sign(keysym as u32, state > 0));
    }

    #[zbus(property, name = "AvailableDeviceTypes")]
    fn available_device_types(&self) -> u32 {
        3
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        1
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let portal = Portal { hand: Mutex::default(), open: Mutex::default(), on: Mutex::default() };
    let conn = blocking::connection::Builder::session()?.serve_at("/org/freedesktop/portal/desktop", portal)?.name(NAME)?.build()?;
    // It goes again when the switch is off.
    loop {
        std::thread::sleep(Duration::from_secs(20));
        let portal = conn.object_server().interface::<_, Portal>("/org/freedesktop/portal/desktop")?;
        // Who is in would not ask again, so it stays for them.
        if !switched() && held(&portal.get().open).is_empty() {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sym(c: char) -> u32 {
        smithay_client_toolkit::seat::keyboard::Keysym::from_char(c).raw()
    }

    #[test]
    fn knows_who_asked() {
        assert_eq!(who("/org/freedesktop/portal/desktop/session/1_50/kdeconnect7"), Some(":1.50".into()));
        assert_eq!(who("/org/freedesktop/portal/desktop/session/evil/x"), None);
        assert_eq!(who("/somewhere/1_50/x"), None);
    }

    #[test]
    fn finds_the_key_for_a_sign() {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let map = |layout: &str| xkb::Keymap::new_from_names(&context, "", "", layout, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS);
        // Where no keyboards are installed there is nothing to test.
        let Some(us) = map("us") else { return };
        let us = written(&us);
        assert_eq!((us.get(&sym('a')), us.get(&sym('?')), us.get(&sym('1'))), (Some(&(30, 0)), Some(&(53, 1)), Some(&(2, 0))));
        if let Some(de) = map("de") {
            let de = written(&de);
            assert_eq!((de.get(&sym('z')), de.get(&sym('@'))), (Some(&(21, 0)), Some(&(16, 2))));
        }
    }
}

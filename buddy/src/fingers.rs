//! His fingers: the mouse and the keys, the way KWin lets a helper use them.
//! KWin only listens to programs whose desktop file asks for it.

use std::thread;
use std::time::Duration;
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

/// The keys he knows, and their numbers on every keyboard.
const KEYS: [(&str, u32); 87] = [
    ("esc", 1),
    ("escape", 1),
    ("1", 2),
    ("2", 3),
    ("3", 4),
    ("4", 5),
    ("5", 6),
    ("6", 7),
    ("7", 8),
    ("8", 9),
    ("9", 10),
    ("0", 11),
    ("minus", 12),
    ("-", 12),
    ("equal", 13),
    ("=", 13),
    ("plus", 13),
    ("backspace", 14),
    ("tab", 15),
    ("q", 16),
    ("w", 17),
    ("e", 18),
    ("r", 19),
    ("t", 20),
    ("y", 21),
    ("u", 22),
    ("i", 23),
    ("o", 24),
    ("p", 25),
    ("enter", 28),
    ("return", 28),
    ("ctrl", 29),
    ("control", 29),
    ("a", 30),
    ("s", 31),
    ("d", 32),
    ("f", 33),
    ("g", 34),
    ("h", 35),
    ("j", 36),
    ("k", 37),
    ("l", 38),
    ("shift", 42),
    ("z", 44),
    ("x", 45),
    ("c", 46),
    ("v", 47),
    ("b", 48),
    ("n", 49),
    ("m", 50),
    ("comma", 51),
    (",", 51),
    ("period", 52),
    (".", 52),
    ("slash", 53),
    ("/", 53),
    ("alt", 56),
    ("space", 57),
    ("f1", 59),
    ("f2", 60),
    ("f3", 61),
    ("f4", 62),
    ("f5", 63),
    ("f6", 64),
    ("f7", 65),
    ("f8", 66),
    ("f9", 67),
    ("f10", 68),
    ("f11", 87),
    ("f12", 88),
    ("home", 102),
    ("up", 103),
    ("pageup", 104),
    ("page_up", 104),
    ("left", 105),
    ("right", 106),
    ("end", 107),
    ("down", 108),
    ("pagedown", 109),
    ("page_down", 109),
    ("insert", 110),
    ("delete", 111),
    ("del", 111),
    ("super", 125),
    ("meta", 125),
    ("win", 125),
    ("menu", 127),
];

/// "ctrl+shift+t" as numbers, or nothing if one of them is no key.
pub fn chord(words: &str) -> Option<Vec<u32>> {
    let words = words.trim().to_lowercase().replace(' ', "");
    let keys: Option<Vec<u32>> = words.split('+').map(|w| KEYS.iter().find(|k| k.0 == w).map(|k| k.1)).collect();
    // The last one may be anything. Everything before it is held down.
    keys.filter(|k| k.len() <= 4 && k[..k.len() - 1].iter().all(|n| [29, 42, 56, 125].contains(n)))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Click {
    Left,
    Right,
    Double,
}

struct Seat {
    hand: Option<OrgKdeKwinFakeInput>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Seat {
    fn event(s: &mut Self, all: &wl_registry::WlRegistry, e: wl_registry::Event, (): &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = e {
            if interface == "org_kde_kwin_fake_input" && version >= 4 {
                s.hand = Some(all.bind(name, 4, q, ()));
            }
        }
    }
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

/// Only connected for as long as one movement takes.
struct Hand {
    queue: EventQueue<Seat>,
    seat: Seat,
    hand: OrgKdeKwinFakeInput,
}

impl Hand {
    fn reach() -> Result<Self, String> {
        let words = |e: &dyn std::fmt::Display| format!("KWin did not answer: {e}");
        let conn = Connection::connect_to_env().map_err(|e| words(&e))?;
        let mut queue = conn.new_event_queue();
        conn.display().get_registry(&queue.handle(), ());
        let mut seat = Seat { hand: None };
        queue.roundtrip(&mut seat).map_err(|e| words(&e))?;
        let hand = seat.hand.clone().ok_or("KWin does not let him use the mouse and the keys")?;
        hand.authenticate("Lwk".into(), "does what you asked him to".into());
        let mut it = Self { queue, seat, hand };
        it.pause(20)?;
        Ok(it)
    }

    fn pause(&mut self, millis: u64) -> Result<(), String> {
        self.queue.roundtrip(&mut self.seat).map_err(|e| e.to_string())?;
        thread::sleep(Duration::from_millis(millis));
        Ok(())
    }

    fn go(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.hand.pointer_motion_absolute(f64::from(x), f64::from(y));
        self.pause(60)
    }
}

/// Clicks at this place of the whole desktop.
pub fn click(x: i32, y: i32, how: Click) -> Result<(), String> {
    let mut h = Hand::reach()?;
    h.go(x, y)?;
    let button = if how == Click::Right { RIGHT } else { LEFT };
    for _ in 0..if how == Click::Double { 2 } else { 1 } {
        h.hand.button(button, 1);
        h.pause(40)?;
        h.hand.button(button, 0);
        h.pause(60)?;
    }
    Ok(())
}

/// Turns the wheel. More than nothing goes down.
pub fn scroll(x: i32, y: i32, steps: i32) -> Result<(), String> {
    let mut h = Hand::reach()?;
    h.go(x, y)?;
    for _ in 0..steps.abs().min(30) {
        h.hand.axis(0, 15.0 * f64::from(steps.signum()));
        h.pause(12)?;
    }
    Ok(())
}

pub fn press(keys: &[u32]) -> Result<(), String> {
    let mut h = Hand::reach()?;
    for key in keys {
        h.hand.keyboard_key(*key, 1);
        h.pause(12)?;
    }
    for key in keys.iter().rev() {
        h.hand.keyboard_key(*key, 0);
        h.pause(12)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_his_keys() {
        assert_eq!(chord("Ctrl+Shift+T"), Some(vec![29, 42, 20]));
        assert_eq!(chord("enter"), Some(vec![28]));
        // Nothing that is no key, and no two letters at once.
        assert!(["", "ctrl+", "hello", "a+b", "ctrl+alt+shift+super+a"].iter().all(|w| chord(w).is_none()));
    }
}

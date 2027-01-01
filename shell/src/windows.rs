//! The open windows, as KWin tells them.

use serde_json::{Value, json};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::Instant;
use std::{env, fs};
use wayland_client::backend::ObjectId;
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window::OrgKdePlasmaWindow;

pub const ACTIVE: u32 = 1;
pub const MINIMIZED: u32 = 1 << 1;
const MAXIMIZED: u32 = 1 << 2;
const FULL: u32 = 1 << 3;
/// Panels and menus: they do not belong in a dock.
const HIDDEN: u32 = 1 << 12;

pub struct Window {
    pub handle: OrgKdePlasmaWindow,
    /// What KWin calls it when it tells which one lies on top.
    pub uuid: String,
    /// The window that opened it, if it is a dialog.
    pub parent: Option<ObjectId>,
    pub about: About,
    /// When it appeared.
    pub since: Instant,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub app: String,
    pub title: String,
    pub flags: u32,
    /// Where it is on the screen: x, y, width and height.
    pub at: (i32, i32, i32, i32),
    /// The desktops it is on. None means all.
    pub desks: Vec<String>,
    /// Everything about it has arrived.
    pub known: bool,
}

impl About {
    pub fn shown(&self) -> bool {
        self.known && self.flags & HIDDEN == 0 && !self.app.is_empty()
    }
    /// Whether it lies over a part of the upper edge.
    pub fn covers(&self, from: i32, to: i32, down: i32) -> bool {
        let (x, y, w, _) = self.at;
        self.shown() && self.flags & MINIMIZED == 0 && x < to && x + w > from && y < down
    }
    /// Whether it can be seen on a desktop.
    pub fn on(&self, desk: &str) -> bool {
        self.flags & MINIMIZED == 0 && (self.desks.is_empty() || desk.is_empty() || self.desks.iter().any(|d| d == desk))
    }
    /// It wants all the room there is.
    pub fn wide(&self, desk: &str) -> bool {
        self.shown() && self.flags & MAXIMIZED != 0 && self.on(desk)
    }
    fn told(&self, uuid: &str) -> Value {
        let (x, y, w, h) = self.at;
        let hidden = self.flags & MINIMIZED != 0;
        json!({"id": uuid, "app": self.app, "title": self.title, "x": x, "y": y, "width": w, "height": h, "front": self.active(), "hidden": hidden})
    }
    /// It fills the whole screen, and the keyboard is its own.
    pub fn fills(&self) -> bool {
        self.shown() && self.active() && self.flags & FULL != 0
    }
    pub fn active(&self) -> bool {
        self.flags & ACTIVE != 0 && self.flags & MINIMIZED == 0
    }
}

/// The file in which the desktop leaves the list for `lwk windows`.
pub fn list() -> PathBuf {
    let dir = env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    dir.unwrap_or_else(env::temp_dir).join("lwkos-windows.json")
}

/// Only for the owner of the session: titles can be private.
pub fn write(windows: &[Window]) -> io::Result<()> {
    let all: Vec<_> = windows.iter().filter(|w| w.about.shown()).map(|w| w.about.told(&w.uuid)).collect();
    let (to, new) = (list(), list().with_extension("new"));
    let _ = fs::remove_file(&new);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
    file.write_all(json!(all).to_string().as_bytes())?;
    fs::rename(new, to)
}

#[derive(Debug, PartialEq)]
pub enum Do {
    Start,
    Show(usize),
    Hide(usize),
}

/// What a click on an icon does to its windows: opens the app, shows its
/// window, goes on to the next one, or puts the only one away.
pub fn click(windows: &[(usize, &About)]) -> Do {
    let front = windows.iter().position(|(_, w)| w.active());
    match (windows, front) {
        ([], _) => Do::Start,
        ([(only, _)], Some(_)) => Do::Hide(*only),
        (_, Some(at)) => Do::Show(windows[(at + 1) % windows.len()].0),
        // The newest that is not put away, or else the newest.
        (_, None) => {
            let open = windows.iter().rev().find(|(_, w)| w.flags & MINIMIZED == 0);
            Do::Show(open.unwrap_or(&windows[windows.len() - 1]).0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(flags: u32) -> About {
        About { app: "a".into(), flags, known: true, ..About::default() }
    }

    #[test]
    fn clicks() {
        let (front, away, open) = (window(ACTIVE), window(MINIMIZED), window(0));
        assert_eq!(click(&[]), Do::Start);
        assert_eq!(click(&[(4, &front)]), Do::Hide(4));
        assert_eq!(click(&[(4, &away)]), Do::Show(4));
        assert_eq!(click(&[(4, &open)]), Do::Show(4));
        assert_eq!(click(&[(4, &front), (6, &open)]), Do::Show(6));
        assert_eq!(click(&[(4, &open), (6, &front)]), Do::Show(4));
        assert_eq!(click(&[(4, &open), (6, &away)]), Do::Show(4));
        assert_eq!(click(&[(4, &away), (6, &away)]), Do::Show(6));
    }

    #[test]
    fn large_windows() {
        assert!(window(MAXIMIZED).wide("") && window(MAXIMIZED | ACTIVE).wide("a"));
        assert!(!window(0).wide("") && !window(MAXIMIZED | MINIMIZED).wide("") && !window(MAXIMIZED | HIDDEN).wide(""));
        // One on another desktop does not count.
        assert!(!About { desks: vec!["a".into()], ..window(MAXIMIZED) }.wide("b"));
    }

    #[test]
    fn windows_on_other_desktops() {
        let here = About { desks: vec!["a".into()], ..window(0) };
        assert!(here.on("a") && !here.on("b") && here.on(""));
        assert!(window(0).on("b") && !window(MINIMIZED).on("b"));
    }

    #[test]
    fn panels_are_no_windows() {
        assert!(window(ACTIVE).shown());
        assert!(!window(HIDDEN).shown());
        assert!(!About { known: false, ..window(0) }.shown());
    }
}

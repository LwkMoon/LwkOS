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
    /// It takes the whole screen without having asked for it. Apps with a frame of their own do that, and some end
    /// a few pixels too early. `room`: the part that the dock leaves free, as x, y, width and height.
    pub fn sprawls(&self, desk: &str, room: (i32, i32, i32, i32)) -> bool {
        let (x, y, w, h) = self.at;
        let wide = x <= room.0 + 2 && x + w >= room.0 + room.2 - 2;
        self.shown() && self.on(desk) && wide && y <= room.1 + 2 && y + h >= room.1 + room.3 - 8
    }
    /// It fills the whole screen, over everything else.
    pub fn full(&self, desk: &str) -> bool {
        self.shown() && self.flags & FULL != 0 && self.on(desk)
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

/// The title without the name of the app behind it: who sees the title sees the name as well.
pub fn short(title: &str, app: &str) -> String {
    let title = title.trim();
    let cut = [" - ", " \u{2013} ", " \u{2014} ", " | "].iter().find_map(|line| {
        let (front, back) = title.rsplit_once(line)?;
        (back.trim().eq_ignore_ascii_case(app) && !front.trim().is_empty()).then(|| front.trim().to_string())
    });
    cut.unwrap_or_else(|| if title.eq_ignore_ascii_case(app) { String::new() } else { title.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_needs_no_name_behind_it() {
        assert_eq!(short("Work - LwkExplorer", "LwkExplorer"), "Work");
        assert_eq!(short("main.rs - LwkOS - Visual Studio Code", "Visual Studio Code"), "main.rs - LwkOS");
        assert_eq!(short("New Tab \u{2014} Firefox", "firefox"), "New Tab");
        assert_eq!(short("LwkStore", "LwkStore"), "");
        assert_eq!(short("lwk@lwkos: ~", "Terminal"), "lwk@lwkos: ~");
    }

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
        let room = (0, 30, 1366, 660);
        let at = |at| About { at, ..window(0) };
        // The Claude app on a screen of 768 lines, and the same one between the bar and the dock.
        assert!(at((0, 30, 1366, 732)).sprawls("", room) && at((0, 30, 1366, 654)).sprawls("", room));
        assert!(
            !at((0, 30, 1366, 600)).sprawls("", room)
                && !at((0, 30, 683, 738)).sprawls("", room)
                && !at((0, 90, 1366, 650)).sprawls("", room)
        );
        assert!(!at((1366, 30, 1366, 732)).sprawls("", room));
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

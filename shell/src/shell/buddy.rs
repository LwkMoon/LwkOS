//! The buddy is a program of his own. The shell starts him, and tells him
//! where he can stand.

use super::*;
use std::process::Child;

pub(super) struct Buddy {
    child: Option<Child>,
    since: Instant,
    /// How often he fell over right after the start.
    falls: u8,
    /// He said goodnight, or never wanted to get up.
    resting: bool,
    /// His switch is off.
    off: bool,
    /// He was told to go, so he is not to blame for it.
    sent: bool,
    /// What he knows about the desktop.
    told: String,
}

impl Default for Buddy {
    fn default() -> Self {
        Self { child: None, since: Instant::now(), falls: 0, resting: false, off: true, sent: false, told: String::new() }
    }
}

/// A word for him. He hears it in a moment.
fn tell(word: &'static str) {
    thread::spawn(move || Command::new("lwkbuddy").arg(word).status());
}

impl Shell {
    /// Once a second: he is there exactly when he should be.
    pub(super) fn tick_buddy(&mut self) {
        let buddy = &mut self.buddy;
        if let Some(Ok(Some(code))) = buddy.child.as_mut().map(Child::try_wait) {
            buddy.child = None;
            buddy.resting = code.success() && !std::mem::take(&mut buddy.sent);
            buddy.falls = if buddy.since.elapsed() < Duration::from_secs(20) { buddy.falls + 1 } else { 0 };
            if !code.success() {
                eprintln!("lwkshell: the buddy fell over: {code}");
            }
            if buddy.falls > 3 {
                buddy.resting = true;
            }
        }
        if !self.settings.buddy {
            if !std::mem::replace(&mut buddy.off, true) {
                buddy.sent = buddy.child.is_some();
                tell("quit");
            }
            // Turning him on again is a fresh start.
            (buddy.resting, buddy.falls) = (false, 0);
            return;
        }
        buddy.off = false;
        if buddy.child.is_none() && !buddy.resting && !self.buddy.told.is_empty() {
            self.wake_buddy("start");
        }
    }

    fn wake_buddy(&mut self, word: &str) {
        self.buddy.since = Instant::now();
        match Command::new("lwkbuddy").arg(word).spawn() {
            Ok(child) => self.buddy.child = Some(child),
            Err(e) => {
                eprintln!("lwkshell: no buddy: {e}");
                self.buddy.resting = true;
            }
        }
    }

    /// `lwk buddy`: he comes over, and gets up first if he has to.
    pub(super) fn call_buddy(&mut self) {
        self.buddy.falls = 0;
        if self.buddy.child.is_some() {
            tell("call");
        } else if self.settings.buddy {
            // Perhaps he outlived the last shell. Then he comes over.
            self.wake_buddy("call");
        } else {
            self.settings.buddy = true;
            self.save();
        }
    }

    /// `lwk talk` and its friends. If he is away he only comes back first.
    pub(super) fn ask_buddy(&mut self, word: &'static str) {
        if self.buddy.child.is_some() {
            tell(word);
        } else if self.settings.buddy {
            // Perhaps he outlived the last shell. Then he hears it as well.
            self.buddy.falls = 0;
            self.wake_buddy(word);
        } else {
            self.call_buddy();
        }
    }

    /// Writes down where the dock, the bar and the notch are, if that has changed.
    pub(super) fn tell_buddy(&mut self) {
        // The guide needs it too, also when he is switched off.
        if !self.back.ready() || !self.bar.ready() {
            return;
        }
        let info = self.main.as_ref().and_then(|o| self.outputs.info(o));
        let (x, y) = info.map_or((0, 0), |i| i.logical_position.unwrap_or(i.location));
        let (w, h) = (self.back.size.0 as i32, self.back.size.1 as i32);
        let here = |r: Rect, top: f32| [x + r.x.round() as i32, y + (r.y + top).round() as i32, r.w.round() as i32, r.h.round() as i32];
        // Also while it is only up for a moment: he hops onto it, or he would stand in front of the icons.
        let up = self.sunk.to == 0.0;
        let rest = Rect::new(self.slab.x, BAR as f32 - BELOW - SLAB, self.slab.w, self.slab.h);
        let dock = (self.slab.w > 1.0 && up).then(|| here(rest, (h - BAR as i32) as f32));
        let notch = (self.settings.notch && !self.notch.away && self.island.is_some()).then(|| {
            // Its size at rest or open, not every step in between.
            let size = self.notch.goal(self.track.is_some());
            here(Rect::new((w as f32 - size.0) / 2.0, 0.0, size.0, size.1), 0.0)
        });
        let top = if self.settings.top_bar { top::HEIGHT as i32 } else { 0 };
        // What is open, for the guide: it notices when you did what it asked for.
        let open = match &self.popup {
            _ if self.pick.is_some() => Some("shot"),
            Some(p) => Some(match p.kind {
                Kind::Launcher => "launcher",
                Kind::Moon => "moon",
                Kind::Center | Kind::Nets | Kind::Things => "center",
                _ => "menu",
            }),
            None => None,
        };
        // The window in front, without its title.
        let front = self.windows.iter().find(|w| w.about.shown() && w.about.active()).map(|w| {
            let (x, y, w, h, app) = (w.about.at.0, w.about.at.1, w.about.at.2, w.about.at.3, &w.about.app);
            serde_json::json!({"app": app, "x": x, "y": y, "width": w, "height": h, "front": true})
        });
        let now = serde_json::json!({
            "screen": [x, y, w, h], "top": top, "dock": dock, "notch": notch,
            "open": open, "desk": self.desk, "wide": self.aside, "up": up, "front": front,
        });
        let now = now.to_string();
        if now == self.buddy.told {
            return;
        }
        let path = windows::list().with_file_name("lwkos-desk.json");
        let new = path.with_extension("new");
        match fs::write(&new, &now).and_then(|()| fs::rename(&new, &path)) {
            Ok(()) => self.buddy.told = now,
            Err(e) => eprintln!("cannot tell the buddy: {e}"),
        }
    }
}

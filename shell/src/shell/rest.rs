//! When nobody is there: the screen goes dark, and on battery the PC sleeps.
//! KWin says when. It does not while a video or a game asks for the screen.

use super::*;
use smithay_client_toolkit::reexports::protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum After {
    Dark,
    /// Twice as long.
    Sleep,
}

pub(super) struct Rest {
    manager: Option<ExtIdleNotifierV1>,
    seat: Option<wl_seat::WlSeat>,
    waits: Vec<ExtIdleNotificationV1>,
    minutes: u32,
    dark: bool,
}

impl Rest {
    pub(super) fn new(globals: &GlobalList, qh: &QueueHandle<Shell>) -> Self {
        let manager = globals.bind(qh, 1..=1, ()).ok();
        eprintln!("lwkshell: notices when nobody is there: {}", if manager.is_some() { "yes" } else { "no" });
        Self { manager, seat: None, waits: Vec::new(), minutes: 0, dark: false }
    }

    pub(super) fn dark(&self) -> bool {
        self.dark
    }

    pub(super) fn meet(&mut self, seat: &wl_seat::WlSeat) {
        self.seat.get_or_insert_with(|| seat.clone());
    }
}

fn screens(on: bool) {
    spawn(Command::new("kscreen-doctor").args(["--dpms", if on { "on" } else { "off" }]));
}

impl Shell {
    /// Waits as long as the settings say.
    pub(super) fn fit_rest(&mut self) {
        let minutes = self.settings.rest;
        let (Some(manager), Some(seat)) = (&self.rest.manager, &self.rest.seat) else { return };
        if minutes == self.rest.minutes {
            return;
        }
        self.rest.minutes = minutes;
        self.rest.waits.drain(..).for_each(|w| w.destroy());
        if minutes > 0 {
            let long = minutes.min(240) * 60_000;
            self.rest.waits = vec![
                manager.get_idle_notification(long, seat, &self.qh, After::Dark),
                manager.get_idle_notification(long * 2, seat, &self.qh, After::Sleep),
            ];
        }
    }

    pub(super) fn lock(&mut self) {
        self.close();
        spawn(Command::new("busctl").args([
            "--user",
            "call",
            "org.freedesktop.ScreenSaver",
            "/ScreenSaver",
            "org.freedesktop.ScreenSaver",
            "Lock",
        ]));
    }

    fn nobody_there(&mut self, after: After) {
        // Somebody may be listening, or a recording runs.
        let busy = self.reels.on() || !self.streams.plays.is_empty();
        if crate::settings::PLAYS.load(Ordering::Relaxed) {
            // Somebody is, but with a controller, and KWin does not see that.
            return;
        }
        match after {
            After::Dark => {
                eprintln!("lwkshell: nobody there, the screen goes dark");
                self.rest.dark = true;
                screens(false);
            }
            After::Sleep if !busy && matches!(self.status.battery, Some((_, false))) => {
                eprintln!("lwkshell: nobody there and on battery, going to sleep");
                spawn(Command::new("systemctl").arg("suspend"));
            }
            After::Sleep => {}
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, After> for Shell {
    fn event(
        shell: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        after: &After,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => shell.nobody_there(*after),
            // KWin wakes the screen by itself. This is for when it does not.
            ext_idle_notification_v1::Event::Resumed if std::mem::take(&mut shell.rest.dark) => screens(true),
            _ => {}
        }
    }
}

delegate_noop!(Shell: ExtIdleNotifierV1);

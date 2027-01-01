//! The ring at the cursor for files that are dragged with Ctrl. The window manager says
//! when that happens, and from then on it is a place to drop things like any other.

use super::*;
use crate::files::{self, LIST};
use crate::ring::{self, Spot, Wish};
use smithay_client_toolkit::data_device_manager::data_offer::DragOffer;
use std::os::fd::AsFd;
use wayland_client::protocol::wl_data_device_manager::DndAction;

pub(super) struct Ring {
    pub(super) sheet: Sheet,
    /// None as long as the other app has not said which they are.
    files: Option<Vec<PathBuf>>,
    wishes: Vec<Wish>,
    on: Option<Spot>,
    /// The files hang over it.
    over: bool,
    /// They were let go before anybody knew what they are.
    dropped: bool,
    /// When it goes, if nothing else happens.
    pub(super) ends: Option<Instant>,
}

impl Shell {
    /// "eDP-1 300 200 1366 768": the screen, where on it, and how large that is. "off" is the end.
    pub(super) fn hear_ring(&mut self, word: &str) {
        if word == "off" {
            // Dropping them ends it too, and that takes its own way to us.
            match &mut self.ring {
                Some(r) if r.over => r.ends = Some(Instant::now() + Duration::from_secs(1)),
                other => *other = None,
            }
            return;
        }
        let mut words = word.split(' ');
        let name = words.next().unwrap_or_default();
        let numbers: Vec<f32> = words.filter_map(|w| w.parse().ok()).collect();
        let &[x, y, w, h] = numbers.as_slice() else { return };
        if !self.settings.ring {
            return;
        }
        let (left, top) = ring::place((x, y), (w, h));
        let (output, _) = self.screen_called(name);
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Overlay, Some("lwk-ring"), output.as_ref());
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_margin(top, 0, 0, left);
        layer.set_size(ring::SIZE.0, ring::SIZE.1);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();
        self.ring =
            Some(Ring { sheet: Sheet::new(layer), files: None, wishes: Vec::new(), on: None, over: false, dropped: false, ends: None });
    }

    /// Whether the files are over it now. Then nobody else may have them.
    pub(super) fn ring_enters(&mut self, offer: &DragOffer, surface: &wl_surface::WlSurface, x: f32, y: f32) -> bool {
        let Some(r) = self.ring.as_mut().filter(|r| r.sheet.is(surface)) else { return false };
        if !offer.with_mime_types(|kinds| kinds.iter().any(|k| k == LIST)) {
            // No files but a text or a picture from a page.
            offer.accept_mime_type(offer.serial, None);
            self.ring = None;
            return true;
        }
        offer.accept_mime_type(offer.serial, Some(LIST.into()));
        offer.set_actions(DndAction::Copy, DndAction::Copy);
        (r.over, r.ends) = (true, None);
        self.ring_moves(x, y);
        // What they are decides what is in the ring, so it asks before they are dropped.
        if let Ok((mut ours, theirs)) = UnixStream::pair() {
            offer.inner().receive(LIST.into(), theirs.as_fd());
            let sent = self.conn.flush();
            drop(theirs);
            let to = self.news.clone();
            if sent.is_ok() {
                thread::spawn(move || {
                    let (all, _) = files::receive(&mut ours).unwrap_or_else(|e| {
                        eprintln!("cannot see what is dragged: {e}");
                        Default::default()
                    });
                    to.send(News::Ring(all))
                });
            }
        }
        true
    }

    pub(super) fn ring_moves(&mut self, x: f32, y: f32) {
        let Some(r) = self.ring.as_mut().filter(|r| r.over && !r.dropped) else { return };
        let on = ring::under(r.wishes.len(), x, y);
        r.sheet.dirty |= on != r.on;
        r.on = on;
    }

    pub(super) fn ring_leaves(&mut self) -> bool {
        if self.ring.as_ref().is_some_and(|r| r.over && !r.dropped) {
            self.ring = None;
            return true;
        }
        false
    }

    /// Now it is known which files they are.
    pub(super) fn hear_ring_files(&mut self, all: Vec<PathBuf>) {
        let Some(r) = &mut self.ring else { return };
        if all.is_empty() {
            self.ring = None;
            return;
        }
        r.wishes = ring::wishes(&all, &ring::presets());
        r.files = Some(all);
        r.sheet.dirty = true;
        if r.dropped {
            self.turn_files();
        }
    }

    pub(super) fn ring_drops(&mut self) -> bool {
        let Some(r) = self.ring.as_mut().filter(|r| r.over) else { return false };
        r.dropped = true;
        if r.files.is_some() {
            self.turn_files();
        }
        true
    }

    fn turn_files(&mut self) {
        let Some(r) = self.ring.take() else { return };
        // Otherwise the other app thinks that nobody wanted them.
        if let Some(offer) = self.hands.offer().filter(|o| o.dropped && o.selected_action.contains(DndAction::Copy)) {
            offer.finish();
        }
        let files = r.files.unwrap_or_default();
        let mut c = Command::new("lwkturn");
        match r.on {
            Some(Spot::Window) => {}
            Some(Spot::Wish(i)) => match r.wishes.get(i) {
                Some(w) => {
                    c.args(["to", "--tell"]).args(&w.args).arg("--");
                }
                None => return,
            },
            None => return,
        }
        eprintln!("lwkshell: {} files dropped on the ring", files.len());
        spawn(c.args(files));
    }

    pub(super) fn show_ring(&mut self) -> Fallible<()> {
        let Some(r) = &mut self.ring else { return Ok(()) };
        if !r.sheet.ready() || r.sheet.waiting || !r.sheet.dirty {
            return Ok(());
        }
        r.sheet.dirty = false;
        let mut c = Canvas::new(r.sheet.size.0, r.sheet.size.1, r.sheet.scale).ok_or("no room for the ring")?;
        ring::draw(&mut c, &self.font, r.files.as_ref().map(Vec::len), &r.wishes, r.on);
        let all = Rect::new(0.0, 0.0, r.sheet.size.0 as f32, r.sheet.size.1 as f32);
        put(&self.compositor, &mut self.pool, None, &self.qh, &mut r.sheet, &c, Shape::Strip(all), all, None)
    }
}

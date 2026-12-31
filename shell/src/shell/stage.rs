//! Keeps one app in the middle and puts the others on the left.

use super::*;
use crate::stage::{self as strip, Group};
use std::collections::{HashMap, HashSet};
use tiny_skia::Pixmap;
use wayland_client::backend::ObjectId;

/// KWin keeps these over all others: small videos, for example.
const ABOVE: u32 = 1 << 4;
/// A new window gets the keyboard a moment after it appears. Until then it stays.
const NEW: Duration = Duration::from_millis(700);

#[derive(Default)]
pub(super) struct Stage {
    pub(super) sheet: Option<Sheet>,
    /// The app in the middle.
    front: Option<String>,
    /// Apps by when they were put away, the last one first.
    order: Vec<String>,
    /// Windows this has put away itself, or is about to.
    away: HashSet<String>,
    pictures: HashMap<String, Pixmap>,
    groups: Vec<Group>,
    cursor: Option<(f32, f32)>,
    /// A look at the new windows is planned.
    soon: bool,
}

impl Shell {
    /// The app of a window. A dialog belongs to the window that opened it.
    fn stage_key(&self, window: &Window) -> String {
        let mut window = window;
        for _ in 0..4 {
            let up = |id: &ObjectId| self.windows.iter().find(|w| w.handle.id() == *id);
            match window.parent.as_ref().and_then(up) {
                Some(parent) => window = parent,
                None => break,
            }
        }
        self.key(&window.about)
    }

    pub(super) fn fit_stage(&mut self) {
        if self.settings.stage == self.stage.sheet.is_some() {
            return;
        }
        if self.settings.stage {
            let surface = self.compositor.create_surface(&self.qh);
            let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Bottom, Some("lwk-cards"), self.main.as_ref());
            layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT);
            layer.set_size(strip::WIDTH, 0);
            layer.set_exclusive_zone(strip::WIDTH as i32);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();
            self.stage.sheet = Some(Sheet::new(layer));
            self.change_stage();
        } else {
            // All of them come back to where they were.
            let stage = std::mem::take(&mut self.stage);
            for w in self.windows.iter().filter(|w| stage.away.contains(&w.uuid)) {
                w.handle.set_state(MINIMIZED, 0);
            }
        }
    }

    /// Another window is in front, or there are more or fewer of them.
    pub(super) fn change_stage(&mut self) {
        if self.stage.sheet.is_none() {
            return;
        }
        let active = self.windows.iter().find(|w| w.about.shown() && w.about.active());
        let desks = active.map(|w| w.about.desks.clone()).unwrap_or_default();
        let small = active.is_some_and(|w| w.about.flags & ABOVE != 0);
        if let Some(key) = active.map(|w| self.stage_key(w)).filter(|_| !small) {
            if self.stage.front.as_ref() != Some(&key) {
                if let Some(old) = self.stage.front.replace(key.clone()) {
                    self.stage.order.insert(0, old);
                }
                self.stage.order.retain(|k| *k != key);
            }
            self.clear_stage(&key, &desks);
        }
        // Without a window in front, the last app stays in the middle as long as it is open.
        let front = self.stage.front.clone();
        let open = |w: &&Window| w.about.shown() && w.about.flags & MINIMIZED == 0;
        let front = front.filter(|k| self.windows.iter().filter(open).any(|w| self.stage_key(w) == *k));
        let mut groups: Vec<Group> = Vec::new();
        for w in self.windows.iter().filter(|w| w.about.shown() && w.about.flags & ABOVE == 0) {
            let key = self.stage_key(w);
            if front.as_ref() == Some(&key) {
                continue;
            }
            match groups.iter_mut().find(|g| g.key == key) {
                Some(group) => group.windows.push(w.uuid.clone()),
                None => groups.push(Group { name: self.name(&key), key, windows: vec![w.uuid.clone()] }),
            }
        }
        strip::sort(&mut groups, &self.stage.order);
        let there: HashSet<String> = self.windows.iter().map(|w| w.uuid.clone()).collect();
        self.stage.pictures.retain(|id, _| there.contains(id));
        self.stage.away.retain(|id| there.contains(id));
        if groups != self.stage.groups {
            self.stage.groups = groups;
            self.dirty_stage();
        }
    }

    /// Takes a picture of every other window, and then puts it away.
    fn clear_stage(&mut self, key: &str, desks: &[String]) {
        let near = |w: &Window| desks.is_empty() || w.about.desks.is_empty() || w.about.desks.iter().any(|d| desks.contains(d));
        let (mut go, mut young) = (Vec::new(), false);
        for w in &self.windows {
            let mine = self.stage_key(w) == key;
            if mine {
                // It is here now, so somebody may put it away again.
                self.stage.away.remove(&w.uuid);
            } else if w.about.shown() && w.about.flags & (MINIMIZED | ABOVE) == 0 && near(w) {
                if w.since.elapsed() < NEW {
                    young = true;
                } else if self.stage.away.insert(w.uuid.clone()) {
                    go.push(w.uuid.clone());
                }
            }
        }
        if young && !self.stage.soon {
            let set = self.handle.insert_source(Timer::from_duration(NEW), |_, _, shell: &mut Shell| {
                shell.stage.soon = false;
                shell.change_stage();
                shell.show();
                TimeoutAction::Drop
            });
            self.stage.soon = set.is_ok();
        }
        if go.is_empty() {
            return;
        }
        let to = self.news.clone();
        thread::spawn(move || {
            for id in go {
                let picture = shot::window(&id).map_err(|e| eprintln!("no picture of a window: {e}")).ok();
                let _ = to.send(News::Away(id, picture));
            }
        });
    }

    pub(super) fn put_away(&mut self, id: String, picture: Option<Pixmap>) {
        if let Some(picture) = picture {
            self.stage.pictures.insert(id.clone(), picture);
        }
        if self.stage.away.contains(&id) {
            if let Some(w) = self.windows.iter().find(|w| w.uuid == id) {
                w.handle.set_state(MINIMIZED, MINIMIZED);
            }
        }
        self.dirty_stage();
    }

    pub(super) fn dirty_stage(&mut self) {
        if let Some(sheet) = &mut self.stage.sheet {
            sheet.dirty = true;
        }
    }

    pub(super) fn show_stage(&mut self) -> Fallible<()> {
        let stage = &mut self.stage;
        let Some(sheet) = &mut stage.sheet else { return Ok(()) };
        if !sheet.ready() || sheet.waiting || !sheet.dirty {
            return Ok(());
        }
        sheet.dirty = false;
        let shown =
            strip::Shown { font: &self.font, shelf: &self.shelf, groups: &stage.groups, pictures: &stage.pictures, cursor: stage.cursor };
        let c = strip::draw(&shown, sheet.size.1, sheet.scale).ok_or("no room for the stage")?;
        let all = Rect::new(0.0, 0.0, strip::WIDTH as f32, sheet.size.1 as f32);
        put(&self.compositor, &mut self.pool, None, &self.qh, sheet, &c, Shape::Strip(all), all, None)
    }

    pub(super) fn point_stage(&mut self, at: Option<(f32, f32)>) {
        if self.stage.cursor != at {
            self.stage.cursor = at;
            self.dirty_stage();
        }
    }

    /// The windows of this app come to the middle.
    pub(super) fn click_stage(&mut self, x: f32, y: f32) {
        self.close();
        let Some(sheet) = &self.stage.sheet else { return };
        let spots = strip::lay_out(self.stage.groups.len(), sheet.size.1 as f32);
        let Some(at) = spots.iter().position(|r| r.grow(8.0).has(x, y)) else { return };
        let Some(group) = self.stage.groups.get(at).cloned() else { return };
        let find = |id: &String| self.windows.iter().find(|w| w.uuid == *id);
        for w in group.windows.iter().filter_map(find) {
            w.handle.set_state(MINIMIZED, 0);
        }
        if let Some(w) = group.windows.iter().filter_map(find).max_by_key(|w| self.stack.iter().position(|id| *id == w.uuid)) {
            w.handle.set_state(ACTIVE, ACTIVE);
        }
    }
}

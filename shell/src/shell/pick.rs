//! Choosing what a screenshot shows: a part, a window, or everything.
//! The screen stands still meanwhile, so nothing runs away.

use super::*;
use crate::notch::Pop;
use crate::shot::{self, Seen};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Way {
    Part,
    Window,
    All,
}

/// How the choosing begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Ask {
    /// Not at all: everything is taken.
    Nothing,
    /// Drag right away.
    Part,
    /// With buttons for the ways.
    Buttons,
}

pub(super) struct Pick {
    pub(super) sheet: Sheet,
    bright: Pixmap,
    dark: Pixmap,
    way: Way,
    buttons: bool,
    /// Where the button of the mouse went down.
    from: Option<(f32, f32)>,
    at: Option<(f32, f32)>,
    /// The windows on this desktop, the top one first.
    windows: Vec<Rect>,
    /// None is the button that leaves.
    spots: Vec<(Rect, Option<Way>)>,
}

/// The part between two corners. None if it is too small to be meant.
fn between(a: (f32, f32), b: (f32, f32)) -> Option<Rect> {
    let r = Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
    (r.w >= 4.0 && r.h >= 4.0).then_some(r)
}

/// The part of `r` that is on a screen of this size.
fn within(r: Rect, (w, h): (f32, f32)) -> Rect {
    let (x, y) = (r.x.clamp(0.0, w), r.y.clamp(0.0, h));
    Rect::new(x, y, (r.x + r.w).clamp(0.0, w) - x, (r.y + r.h).clamp(0.0, h) - y)
}

fn darker(picture: &Pixmap) -> Pixmap {
    let mut dark = picture.clone();
    for p in dark.data_mut().chunks_exact_mut(4) {
        for part in &mut p[..3] {
            *part = (*part as u16 * 105 / 255) as u8;
        }
    }
    dark
}

impl Pick {
    fn screen(&self) -> (f32, f32) {
        (self.sheet.size.0 as f32, self.sheet.size.1 as f32)
    }

    fn chosen(&self) -> Option<Rect> {
        let screen = self.screen();
        let r = match self.way {
            Way::All => Some(Rect::new(0.0, 0.0, screen.0, screen.1)),
            Way::Part => between(self.from?, self.at?),
            Way::Window => self.at.and_then(|(x, y)| self.windows.iter().find(|r| r.has(x, y)).copied()),
        };
        r.map(|r| within(r, screen))
    }

    fn part(&self, r: Rect) -> Option<Pixmap> {
        let (w, h) = self.screen();
        let (sx, sy) = (self.bright.width() as f32 / w.max(1.0), self.bright.height() as f32 / h.max(1.0));
        shot::cut(&self.bright, r.x * sx, r.y * sy, r.w * sx, r.h * sy)
    }

    fn draw(&mut self, font: &Type) -> Option<Canvas> {
        let (w, h) = self.screen();
        let scale = self.sheet.scale;
        let mut c = Canvas::new(self.sheet.size.0, self.sheet.size.1, scale)?;
        if (self.bright.width(), self.bright.height()) != (c.map.width(), c.map.height()) {
            c.picture(&self.bright, Rect::new(0.0, 0.0, w, h));
            self.bright = c.map.clone();
            self.dark = darker(&self.bright);
        }
        c.map.data_mut().copy_from_slice(self.dark.data());
        let chosen = self.chosen();
        if let Some(r) = chosen {
            let px = |v: f32| (v * scale as f32).round() as usize;
            let (wide, high) = (c.map.width() as usize, c.map.height() as usize);
            let (left, right) = (px(r.x).min(wide) * 4, px(r.x + r.w).min(wide) * 4);
            for y in px(r.y)..px(r.y + r.h).min(high) {
                let line = y * wide * 4;
                c.map.data_mut()[line + left..line + right].copy_from_slice(&self.bright.data()[line + left..line + right]);
            }
            if self.way == Way::Window {
                c.fill(r, 0.0, rgb(GOLD, 0.14));
            }
            c.outline(r.grow(0.75), 0.0, 1.5, rgb(GOLD, 1.0));
            let size = format!("{} x {}", px(r.w), px(r.h));
            let wide = font.width(&size, 12.5) + 18.0;
            let y = if r.y + r.h + 34.0 < h { r.y + r.h + 8.0 } else { r.y + r.h - 32.0 };
            let tag = Rect::new((r.x + r.w - wide).max(4.0), y, wide, 24.0);
            c.fill(tag, 8.0, rgb(PAGE, 0.92));
            c.text_mid(font, &size, tag.cx(), tag.cy(), 12.5, rgb(CREAM, 1.0));
        }
        // Out of the way while something is being drawn.
        if self.from.is_none() {
            self.foot(&mut c, font, w, h);
        }
        Some(c)
    }

    /// The buttons and what the keys do.
    fn foot(&mut self, c: &mut Canvas, font: &Type, w: f32, h: f32) {
        self.spots.clear();
        let hint = "Drag over a part     Space: a window     Return: everything     Esc: cancel";
        let wide = font.width(hint, 12.5) + 32.0;
        let line = Rect::new((w - wide) / 2.0, h - 52.0, wide, 28.0);
        c.fill(line, 14.0, rgb(PAGE, 0.92));
        c.text_mid(font, hint, line.cx(), line.cy(), 12.5, rgb(DIM, 1.0));
        if !self.buttons {
            return;
        }
        let ways = [("Part", Some(Way::Part)), ("Window", Some(Way::Window)), ("Everything", Some(Way::All)), ("Cancel", None)];
        let slab = Rect::new(w / 2.0 - 220.0, h - 124.0, 440.0, 56.0);
        c.halo(slab, 18.0);
        c.fill(slab, 18.0, rgb(PAGE, 0.95));
        c.outline(slab.grow(-0.5), 18.0, 1.0, rgb(AMBER, 0.7));
        for (i, (name, way)) in ways.into_iter().enumerate() {
            let r = Rect::new(slab.x + 10.0 + i as f32 * 105.0, slab.y + 11.0, 105.0, 34.0);
            let on = way == Some(self.way);
            let hot = self.at.is_some_and(|(x, y)| r.has(x, y));
            if on {
                c.fill(r.grow(-1.0), 11.0, rgb(GOLD, 1.0));
            } else if hot {
                c.fill(r.grow(-1.0), 11.0, rgb(AMBER, 0.14));
            }
            c.text_mid(font, name, r.cx(), r.cy(), 13.5, rgb(if on { ON_ACCENT } else { CREAM }, 1.0));
            self.spots.push((r, way));
        }
    }
}

impl Shell {
    /// Takes a picture of the screen. `after`: something has to leave it first.
    pub(super) fn shoot(&mut self, ask: Ask, after: Duration) {
        if self.pick.take().is_some() {
            return;
        }
        let to = self.news.clone();
        thread::spawn(move || {
            thread::sleep(after);
            to.send(News::Shot(shot::screen().map_err(|e| e.to_string()), ask))
        });
    }

    pub(super) fn hear_shot(&mut self, seen: Result<Seen, String>, ask: Ask) {
        let seen = match seen {
            Ok(seen) => seen,
            Err(e) => return self.shot_done(Err(e)),
        };
        if ask == Ask::Nothing {
            return self.keep_shot(seen.picture);
        }
        self.close();
        let mut windows: Vec<&Window> = self.windows.iter().filter(|w| w.about.shown() && w.about.on(&seen.desk)).collect();
        let place = |w: &Window| self.stack.iter().position(|id| *id == w.uuid);
        windows.sort_by_key(|w| std::cmp::Reverse(place(w)));
        let windows = windows.iter().map(|w| w.about.at).map(|(x, y, w, h)| Rect::new(x as f32, y as f32, w as f32, h as f32)).collect();

        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Overlay, Some("lwk-pick"), None);
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.commit();
        self.pick = Some(Pick {
            sheet: Sheet::new(layer),
            dark: darker(&seen.picture),
            bright: seen.picture,
            way: Way::Part,
            buttons: ask == Ask::Buttons,
            from: None,
            at: None,
            windows,
            spots: Vec::new(),
        });
    }

    fn keep_shot(&mut self, picture: Pixmap) {
        let (to, copy) = (self.news.clone(), self.settings.shot_copy);
        thread::spawn(move || to.send(News::Kept(shot::keep(&picture, copy).map_err(|e| e.to_string()))));
    }

    pub(super) fn shot_done(&mut self, result: Result<Pixmap, String>) {
        if let Err(e) = &result {
            eprintln!("no screenshot: {e}");
        }
        self.pop(Pop::Shot(result.ok(), self.settings.shot_copy));
    }

    /// Takes what is chosen, or everything.
    fn take(&mut self, all: bool) {
        let Some(mut pick) = self.pick.take() else { return };
        if all {
            pick.way = Way::All;
        }
        if let Some(picture) = pick.chosen().and_then(|r| pick.part(r)) {
            self.keep_shot(picture);
        }
    }

    pub(super) fn point_pick(&mut self, x: f32, y: f32, kind: &PointerEventKind) {
        let Some(pick) = &mut self.pick else { return };
        pick.sheet.dirty = true;
        match kind {
            PointerEventKind::Enter { .. } => {
                pick.at = Some((x, y));
                if let Some(Err(e)) = self.pointer.as_ref().map(|p| p.set_cursor(&self.conn, CursorIcon::Crosshair)) {
                    eprintln!("no cursor: {e}");
                }
            }
            PointerEventKind::Motion { .. } => pick.at = Some((x, y)),
            PointerEventKind::Press { button: LEFT_BUTTON, .. } => {
                pick.at = Some((x, y));
                match pick.spots.iter().find(|(r, _)| r.has(x, y)).map(|s| s.1) {
                    Some(Some(Way::All)) => self.take(true),
                    Some(Some(way)) => pick.way = way,
                    Some(None) => self.pick = None,
                    None => pick.from = Some((x, y)),
                }
            }
            PointerEventKind::Press { .. } => self.pick = None,
            PointerEventKind::Release { button: LEFT_BUTTON, .. } if pick.from.is_some() => {
                pick.at = Some((x, y));
                if pick.chosen().is_some() { self.take(false) } else { pick.from = None }
            }
            _ => {}
        }
    }

    pub(super) fn press_pick(&mut self, event: &KeyEvent) {
        let Some(pick) = &mut self.pick else { return };
        match event.keysym {
            Keysym::Escape => self.pick = None,
            Keysym::Return | Keysym::KP_Enter => self.take(true),
            Keysym::space => {
                pick.way = if pick.way == Way::Window { Way::Part } else { Way::Window };
                pick.sheet.dirty = true;
            }
            _ => {}
        }
    }

    pub(super) fn show_pick(&mut self) -> Fallible<()> {
        let Some(pick) = &mut self.pick else { return Ok(()) };
        if !pick.sheet.ready() || pick.sheet.waiting || !pick.sheet.dirty {
            return Ok(());
        }
        pick.sheet.dirty = false;
        let c = pick.draw(&self.font).ok_or("no room for the screenshot")?;
        let all = Rect::new(0.0, 0.0, pick.sheet.size.0 as f32, pick.sheet.size.1 as f32);
        put(&self.compositor, &mut self.pool, None, &self.qh, &mut pick.sheet, &c, Shape::Strip(all), all, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_in_every_direction() {
        let wanted = Some(Rect::new(10.0, 20.0, 30.0, 40.0));
        assert_eq!(between((10.0, 20.0), (40.0, 60.0)), wanted);
        assert_eq!(between((40.0, 60.0), (10.0, 20.0)), wanted);
        assert_eq!(between((10.0, 60.0), (40.0, 20.0)), wanted);
        assert_eq!(between((10.0, 20.0), (12.0, 60.0)), None);
    }

    #[test]
    fn windows_that_hang_over_the_edge() {
        assert_eq!(within(Rect::new(-10.0, 5.0, 50.0, 200.0), (100.0, 80.0)), Rect::new(0.0, 5.0, 40.0, 75.0));
        assert_eq!(within(Rect::new(200.0, 5.0, 50.0, 20.0), (100.0, 80.0)).w, 0.0);
    }

    #[test]
    fn the_rest_gets_darker() {
        let mut p = Pixmap::new(1, 1).unwrap();
        p.fill(rgb(0xFFFFFF, 1.0));
        assert_eq!(darker(&p).data(), [105, 105, 105, 255]);
    }
}

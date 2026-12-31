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
    /// Only the color of one spot.
    Color,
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
    /// A spot, for its color.
    Color,
    /// A part with text to copy.
    Text,
    /// With buttons, for a recording.
    Film,
}

/// What happens with the chosen part.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Picture,
    Text,
    Film,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Button {
    What(What),
    Way(Way),
    /// What the recording hears.
    Sound,
    Mic,
    Leave,
}

pub(super) struct Pick {
    pub(super) sheet: Sheet,
    /// Where its screen begins.
    corner: (f32, f32),
    bright: Pixmap,
    dark: Pixmap,
    way: Way,
    what: What,
    /// Whether a recording has the sound of the apps, and the microphone.
    hears: (bool, bool),
    buttons: bool,
    /// Where the button of the mouse went down.
    from: Option<(f32, f32)>,
    at: Option<(f32, f32)>,
    /// The windows on this desktop, the top one first.
    windows: Vec<Rect>,
    spots: Vec<(Rect, Button)>,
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

/// So many pixels in a line of the magnifier, and how large it shows them.
const CELLS: i32 = 13;
const CELL: f32 = 10.0;

/// Below and right of the cursor, unless the screen ends there.
fn loupe_at((x, y): (f32, f32), (w, h): (f32, f32)) -> Rect {
    let (wide, high) = (CELLS as f32 * CELL + 16.0, CELLS as f32 * CELL + 42.0);
    let left = if x + 24.0 + wide > w { x - 24.0 - wide } else { x + 24.0 };
    let top = if y + 24.0 + high > h { y - 24.0 - high } else { y + 24.0 };
    Rect::new(left.max(0.0), top.max(0.0), wide, high)
}

/// `#E9A23D`, and the color itself.
fn hex([r, g, b]: [u8; 3]) -> (String, tiny_skia::Color) {
    (format!("#{r:02X}{g:02X}{b:02X}"), rgb(u32::from_be_bytes([0, r, g, b]), 1.0))
}

fn hint(c: &mut Canvas, font: &Type, text: &str, w: f32, h: f32) {
    let wide = font.width(text, 12.5) + 32.0;
    let line = Rect::new((w - wide) / 2.0, h - 52.0, wide, 28.0);
    c.fill(line, 14.0, rgb(PAGE, 0.92));
    c.text_mid(font, text, line.cx(), line.cy(), 12.5, rgb(DIM, 1.0));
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
            Way::Color => None,
            Way::Window => self.at.and_then(|(x, y)| self.windows.iter().find(|r| r.has(x, y)).copied()),
        };
        r.map(|r| within(r, screen))
    }

    fn part(&self, r: Rect) -> Option<Pixmap> {
        let (w, h) = self.screen();
        let (sx, sy) = (self.bright.width() as f32 / w.max(1.0), self.bright.height() as f32 / h.max(1.0));
        shot::cut(&self.bright, r.x * sx, r.y * sy, r.w * sx, r.h * sy)
    }

    /// The color under the cursor, as numbers of its red, green and blue.
    fn color(&self) -> Option<[u8; 3]> {
        let (x, y) = self.at?;
        let (w, h) = self.screen();
        let at = |at: f32, all: f32, many: u32| ((at / all.max(1.0) * many as f32) as i64).clamp(0, many as i64 - 1) as u32;
        let p = self.bright.pixel(at(x, w, self.bright.width()), at(y, h, self.bright.height()))?;
        Some([p.red(), p.green(), p.blue()])
    }

    /// A magnifier beside the cursor, with the color in its middle.
    fn loupe(&self, c: &mut Canvas, font: &Type) {
        let (Some((x, y)), Some([red, green, blue])) = (self.at, self.color()) else { return };
        let (w, h) = self.screen();
        let slab = loupe_at((x, y), (w, h));
        c.halo(slab, 18.0);
        c.fill(slab, 18.0, rgb(PAGE, 1.0));
        let eye = Rect::new(slab.x + 8.0, slab.y + 8.0, CELLS as f32 * CELL, CELLS as f32 * CELL);
        let (sx, sy) = (self.bright.width() as f32 / w.max(1.0), self.bright.height() as f32 / h.max(1.0));
        let half = CELLS / 2;
        for row in 0..CELLS {
            for column in 0..CELLS {
                let (px, py) = ((x * sx) as i32 + column - half, (y * sy) as i32 + row - half);
                let p = (px >= 0 && py >= 0).then(|| self.bright.pixel(px as u32, py as u32)).flatten();
                let ink = p.map_or(rgb(LINE, 1.0), |p| hex([p.red(), p.green(), p.blue()]).1);
                c.fill(Rect::new(eye.x + column as f32 * CELL, eye.y + row as f32 * CELL, CELL, CELL), 0.0, ink);
            }
        }
        let middle = Rect::new(eye.x + half as f32 * CELL, eye.y + half as f32 * CELL, CELL, CELL);
        c.outline(middle.grow(1.5), 2.0, 2.5, rgb(PAGE, 1.0));
        c.outline(middle.grow(1.0), 2.0, 1.5, rgb(CREAM, 1.0));
        c.outline(slab.grow(-0.75), 18.0, 1.5, rgb(GOLD, 1.0));
        let (name, ink) = hex([red, green, blue]);
        let y = slab.y + slab.h - 17.0;
        c.dot(slab.x + 20.0, y, 7.0, ink);
        c.ring(slab.x + 20.0, y, 7.5, 1.0, rgb(CREAM, 0.6));
        c.text(font, &name, slab.x + 36.0, y, 14.0, rgb(CREAM, 1.0));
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
        if self.way == Way::Color {
            c.map.data_mut().copy_from_slice(self.bright.data());
            hint(&mut c, font, "Click: copy the color     Esc: cancel", w, h);
            self.loupe(&mut c, font);
            return Some(c);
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
        let does = match self.what {
            What::Picture => "Drag over a part",
            What::Text => "Drag over the text to copy it",
            What::Film => "Drag over the part to record",
        };
        hint(c, font, &format!("{does}     Space: a window     Return: everything     Esc: cancel"), w, h);
        if !self.buttons {
            return;
        }
        let mut all = vec![
            ("Picture", Button::What(What::Picture)),
            ("Text", Button::What(What::Text)),
            ("Record", Button::What(What::Film)),
            ("Part", Button::Way(Way::Part)),
            ("Window", Button::Way(Way::Window)),
            ("Everything", Button::Way(Way::All)),
        ];
        if self.what == What::Film {
            all.extend([("Sound", Button::Sound), ("Microphone", Button::Mic)]);
        }
        all.push(("Cancel", Button::Leave));
        let wide = |name: &str| font.width(name, 13.5) + 30.0;
        // A line before each new kind.
        let parts = |b: &Button| matches!(b, Button::Way(Way::Part) | Button::Sound | Button::Leave);
        let space: f32 = all.iter().map(|(name, b)| wide(name) + if parts(b) { 17.0 } else { 0.0 }).sum();
        let slab = Rect::new((w - space) / 2.0 - 10.0, h - 124.0, space + 20.0, 56.0);
        c.halo(slab, 18.0);
        c.fill(slab, 18.0, rgb(PAGE, 0.95));
        c.outline(slab.grow(-0.5), 18.0, 1.0, rgb(AMBER, 0.7));
        let mut x = slab.x + 10.0;
        for (name, button) in all {
            if parts(&button) {
                c.fill(Rect::new(x + 8.0, slab.y + 16.0, 1.0, 24.0), 0.0, rgb(AMBER, 0.3));
                x += 17.0;
            }
            let r = Rect::new(x, slab.y + 11.0, wide(name), 34.0);
            x += r.w;
            let on = match button {
                Button::What(what) => what == self.what,
                Button::Way(way) => way == self.way,
                Button::Sound => self.hears.0,
                Button::Mic => self.hears.1,
                Button::Leave => false,
            };
            let hot = self.at.is_some_and(|(x, y)| r.has(x, y));
            if on {
                c.fill(r.grow(-1.0), 11.0, rgb(GOLD, 1.0));
            } else if hot {
                c.fill(r.grow(-1.0), 11.0, rgb(AMBER, 0.14));
            }
            c.text_mid(font, name, r.cx(), r.cy(), 13.5, rgb(if on { ON_ACCENT } else { CREAM }, 1.0));
            self.spots.push((r, button));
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
        // Windows and recordings count from the corner of all screens together.
        let (output, (left, top)) = self.screen_called(&seen.output);
        let mut windows: Vec<&Window> = self.windows.iter().filter(|w| w.about.shown() && w.about.on(&seen.desk)).collect();
        let place = |w: &Window| self.stack.iter().position(|id| *id == w.uuid);
        windows.sort_by_key(|w| std::cmp::Reverse(place(w)));
        let windows =
            windows.iter().map(|w| w.about.at).map(|(x, y, w, h)| Rect::new(x as f32 - left, y as f32 - top, w as f32, h as f32)).collect();

        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Overlay, Some("lwk-pick"), output.as_ref());
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.commit();
        self.pick = Some(Pick {
            sheet: Sheet::new(layer),
            corner: (left, top),
            dark: darker(&seen.picture),
            bright: seen.picture,
            way: if ask == Ask::Color { Way::Color } else { Way::Part },
            what: match ask {
                Ask::Text => What::Text,
                Ask::Film => What::Film,
                _ => What::Picture,
            },
            hears: (self.settings.record_sound, self.settings.record_mic),
            buttons: matches!(ask, Ask::Buttons | Ask::Film),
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

    fn take_color(&mut self) {
        let Some(color) = self.pick.take().and_then(|p| p.color()) else { return };
        let name = hex(color).0;
        self.pop(Pop::Color(name.clone(), color));
        thread::spawn(move || {
            if let Err(e) = Clip::Text(name).copy() {
                eprintln!("cannot copy the color: {e}");
            }
        });
    }

    /// Takes what is chosen, or everything.
    fn take(&mut self, all: bool) {
        if self.pick.as_ref().is_some_and(|p| p.way == Way::Color) {
            return self.take_color();
        }
        let Some(mut pick) = self.pick.take() else { return };
        if all {
            pick.way = Way::All;
        }
        let Some(part) = pick.chosen() else { return };
        let Some(picture) = pick.part(part) else { return };
        match pick.what {
            What::Picture => self.keep_shot(picture),
            What::Text => self.read_text(picture),
            What::Film => {
                let part = Rect::new(part.x + pick.corner.0, part.y + pick.corner.1, part.w, part.h);
                self.record(part, shot::small(&picture))
            }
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
                if pick.way == Way::Color {
                    return self.take_color();
                }
                match pick.spots.iter().find(|(r, _)| r.has(x, y)).map(|s| s.1) {
                    Some(Button::Way(Way::All)) => self.take(true),
                    Some(Button::Way(way)) => pick.way = way,
                    Some(Button::What(what)) => pick.what = what,
                    Some(button @ (Button::Sound | Button::Mic)) => {
                        let on = if button == Button::Sound { &mut pick.hears.0 } else { &mut pick.hears.1 };
                        *on = !*on;
                        (self.settings.record_sound, self.settings.record_mic) = pick.hears;
                        self.save();
                    }
                    Some(Button::Leave) => self.pick = None,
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
            Keysym::space if pick.way != Way::Color => {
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
    fn colors_have_names_and_the_magnifier_stays_on_the_screen() {
        assert_eq!(hex([0xE9, 0xA2, 0x0D]).0, "#E9A20D");
        assert_eq!(hex([0xE9, 0xA2, 0x0D]).1, rgb(0xE9A20D, 1.0));
        for at in [(0.0, 0.0), (1365.0, 0.0), (0.0, 767.0), (1365.0, 767.0), (683.0, 384.0)] {
            let r = loupe_at(at, (1366.0, 768.0));
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1366.0 && r.y + r.h <= 768.0 && !r.has(at.0, at.1), "{at:?}");
        }
    }

    #[test]
    fn the_rest_gets_darker() {
        let mut p = Pixmap::new(1, 1).unwrap();
        p.fill(rgb(0xFFFFFF, 1.0));
        assert_eq!(darker(&p).data(), [105, 105, 105, 255]);
    }
}

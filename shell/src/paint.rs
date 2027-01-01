//! Drawing. Everything is given in logical pixels.

use crate::mark;
use crate::theme::*;
use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use std::{env, fs, path::Path};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, LineCap, Mask, Paint, PathBuilder, Pattern, Pixmap, PixmapPaint, SpreadMode, Stroke,
    Transform,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn grow(&self, by: f32) -> Self {
        Self::new(self.x - by, self.y - by, self.w + 2.0 * by, self.h + 2.0 * by)
    }
}

pub struct Canvas {
    pub map: Pixmap,
    scale: f32,
}

fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

fn rounded(r: Rect, radius: f32) -> Option<tiny_skia::Path> {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let k = radius * 0.447_715;
    let (l, t, right, b) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let mut p = PathBuilder::new();
    p.move_to(l + radius, t);
    p.line_to(right - radius, t);
    p.cubic_to(right - k, t, right, t + k, right, t + radius);
    p.line_to(right, b - radius);
    p.cubic_to(right, b - k, right - k, b, right - radius, b);
    p.line_to(l + radius, b);
    p.cubic_to(l + k, b, l, b - k, l, b - radius);
    p.line_to(l, t + radius);
    p.cubic_to(l, t + k, l + k, t, l + radius, t);
    p.close();
    p.finish()
}

impl Canvas {
    pub fn new(width: u32, height: u32, scale: u32) -> Option<Self> {
        Some(Self { map: Pixmap::new(width * scale, height * scale)?, scale: scale as f32 })
    }

    fn at(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    pub fn fill(&mut self, r: Rect, radius: f32, c: Color) {
        if let Some(path) = rounded(r, radius) {
            self.map.fill_path(&path, &paint(c), FillRule::Winding, self.at(), None);
        }
    }

    pub fn outline(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        if let Some(path) = rounded(r, radius) {
            self.map.stroke_path(&path, &paint(c), &Stroke { width, ..Stroke::default() }, self.at(), None);
        }
    }

    pub fn dot(&mut self, x: f32, y: f32, r: f32, c: Color) {
        if let Some(path) = PathBuilder::from_circle(x, y, r) {
            self.map.fill_path(&path, &paint(c), FillRule::Winding, self.at(), None);
        }
    }

    pub fn ring(&mut self, x: f32, y: f32, r: f32, width: f32, c: Color) {
        if let Some(path) = PathBuilder::from_circle(x, y, r) {
            self.map.stroke_path(&path, &paint(c), &Stroke { width, ..Stroke::default() }, self.at(), None);
        }
    }

    /// Part of a circle, in degrees: 0 is on the right, 90 at the bottom.
    pub fn arc(&mut self, (x, y): (f32, f32), r: f32, from: f32, to: f32, width: f32, c: Color) {
        let points: Vec<(f32, f32)> = (0..=16)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / 16.0).to_radians();
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        self.line(&points, width, c);
    }

    pub fn tile(&mut self, r: Rect) {
        let radius = r.w * 0.262;
        self.fill(r, radius, rgb(TILE, 0.82));
        self.outline(r.grow(-0.5), radius, 1.0, rgb(AMBER, 0.38));
    }

    /// The sign of a terminal.
    pub fn prompt(&mut self, r: Rect) {
        let u = r.w / 42.0;
        let (x, y) = (r.cx(), r.cy());
        self.line(&[(x - 9.0 * u, y - 7.0 * u), (x - 2.0 * u, y), (x - 9.0 * u, y + 7.0 * u)], 2.4 * u, rgb(CREAM, 1.0));
        self.line(&[(x + u, y + 7.0 * u), (x + 10.0 * u, y + 7.0 * u)], 2.4 * u, rgb(GOLD, 1.0));
    }

    /// The sign of LwkMonitor.
    pub fn bars(&mut self, r: Rect) {
        let u = r.w / 42.0;
        for (i, (h, ink)) in [(7.0, CREAM), (13.0, AMBER), (19.0, GOLD), (10.0, CREAM)].into_iter().enumerate() {
            let x = r.cx() + (i as f32 * 6.4 - 11.6) * u;
            self.fill(Rect::new(x, r.cy() + (9.5 - h) * u, 4.0 * u, h * u), 1.6 * u, rgb(ink, 1.0));
        }
    }

    /// A picture, stretched to fill `r`.
    pub fn picture(&mut self, picture: &Pixmap, r: Rect) {
        let at = Transform::from_row(r.w / picture.width() as f32, 0.0, 0.0, r.h / picture.height() as f32, r.x, r.y);
        let how = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
        self.map.draw_pixmap(0, 0, picture.as_ref(), &how, at.post_concat(self.at()), None);
    }

    pub fn line(&mut self, points: &[(f32, f32)], width: f32, c: Color) {
        let mut p = PathBuilder::new();
        for (i, &(x, y)) in points.iter().enumerate() {
            if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) }
        }
        if let Some(path) = p.finish() {
            let stroke = Stroke { width, line_cap: LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Stroke::default() };
            self.map.stroke_path(&path, &paint(c), &stroke, self.at(), None);
        }
    }

    pub fn polygon(&mut self, points: &[(f32, f32)], c: Color) {
        let mut p = PathBuilder::new();
        for (i, &(x, y)) in points.iter().enumerate() {
            if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) }
        }
        p.close();
        if let Some(path) = p.finish() {
            self.map.fill_path(&path, &paint(c), FillRule::Winding, self.at(), None);
        }
    }

    /// Puts another picture of the same size on top, but only inside a shape.
    pub fn lay(&mut self, other: &Canvas, opacity: f32, inside: &[(f32, f32)]) {
        let mut p = PathBuilder::new();
        for (i, &(x, y)) in inside.iter().enumerate() {
            if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) }
        }
        p.close();
        let (Some(path), Some(mut mask)) = (p.finish(), Mask::new(self.map.width(), self.map.height())) else { return };
        mask.fill_path(&path, FillRule::Winding, true, self.at());
        let how = PixmapPaint { opacity: opacity.clamp(0.0, 1.0), ..PixmapPaint::default() };
        self.map.draw_pixmap(0, 0, other.map.as_ref(), &how, Transform::identity(), Some(&mask));
    }

    /// A picture with round corners. It fills `r` and what is too much is cut off.
    pub fn cover(&mut self, picture: &Pixmap, r: Rect, radius: f32) {
        let scale = (r.w / picture.width() as f32).max(r.h / picture.height() as f32);
        let (w, h) = (picture.width() as f32 * scale, picture.height() as f32 * scale);
        let at = Transform::from_row(scale, 0.0, 0.0, scale, r.cx() - w / 2.0, r.cy() - h / 2.0);
        let mut p = paint(Color::BLACK);
        p.shader = Pattern::new(picture.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, at);
        if let Some(path) = rounded(r, radius) {
            self.map.fill_path(&path, &p, FillRule::Winding, self.at(), None);
        }
    }

    /// The gold light around a slab of glass. It fades with the distance and
    /// leaves the glass itself free.
    pub fn halo(&mut self, r: Rect, radius: f32) {
        for i in 1..14 {
            let away = i as f32;
            self.outline(r.grow(away), radius + away, 1.2, rgb(GOLD, 0.20 * (-away / 5.0).exp()));
        }
    }

    /// The sign of LwkMoon, with its star. `r` is the radius of the moon.
    pub fn mark(&mut self, x: f32, y: f32, r: f32) {
        let Some(own) = mark::draw(r * self.scale, [AMBER, CREAM, GOLD, DEEP].map(|c| rgb(c, 1.0))) else { return };
        let half = own.width() as f32 / 2.0;
        let (px, py) = ((x * self.scale - half).round() as i32, (y * self.scale - half).round() as i32);
        self.map.draw_pixmap(px, py, own.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }

    /// A plain crescent, for the weather at night.
    pub fn moon(&mut self, x: f32, y: f32, r: f32, light: Color) {
        let side = ((r * 2.0 + 2.0) * self.scale).ceil() as u32;
        let Some(mut own) = Pixmap::new(side, side) else { return };
        let mid = r + 1.0;
        let at = self.at();
        if let Some(path) = PathBuilder::from_circle(mid, mid, r) {
            own.fill_path(&path, &paint(light), FillRule::Winding, at, None);
        }
        if let Some(path) = PathBuilder::from_circle(mid + r * 0.46, mid - r * 0.30, r * 0.86) {
            let mut cut = paint(Color::BLACK);
            cut.blend_mode = BlendMode::DestinationOut;
            own.fill_path(&path, &cut, FillRule::Winding, at, None);
        }
        let (px, py) = (((x - mid) * self.scale).round() as i32, ((y - mid) * self.scale).round() as i32);
        self.map.draw_pixmap(px, py, own.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }

    /// `x` is the left end, `y` the middle of the letters.
    pub fn text(&mut self, font: &Type, text: &str, x: f32, y: f32, size: f32, c: Color) {
        let Some(face) = &font.0 else { return };
        let px = PxScale::from(size * self.scale);
        let face = face.as_scaled(px);
        let base = y * self.scale + (face.ascent() + face.descent()) / 2.0;
        let mut pen = x * self.scale;
        let mut before = None;
        let (w, h) = (self.map.width() as i32, self.map.height() as i32);
        let data = self.map.data_mut();
        for ch in text.chars() {
            let id = face.glyph_id(ch);
            pen += before.map_or(0.0, |b| face.kern(b, id));
            before = Some(id);
            if let Some(shape) = face.outline_glyph(id.with_scale_and_position(px, point(pen, base))) {
                let area = shape.px_bounds();
                shape.draw(|gx, gy, cover| {
                    let (px, py) = (area.min.x as i32 + gx as i32, area.min.y as i32 + gy as i32);
                    if px < 0 || py < 0 || px >= w || py >= h {
                        return;
                    }
                    let a = cover.clamp(0.0, 1.0) * c.alpha();
                    let i = (py * w + px) as usize * 4;
                    for (k, part) in [c.red(), c.green(), c.blue(), 1.0].into_iter().enumerate() {
                        let under = data[i + k] as f32 / 255.0;
                        data[i + k] = ((part * a + under * (1.0 - a)) * 255.0).round() as u8;
                    }
                });
            }
            pen += face.h_advance(id);
        }
    }

    pub fn text_mid(&mut self, font: &Type, text: &str, x: f32, y: f32, size: f32, c: Color) {
        self.text(font, text, x - font.width(text, size) / 2.0, y, size, c);
    }

    /// Wayland wants blue first.
    pub fn copy_to(&self, out: &mut [u8]) {
        for (to, from) in out.chunks_exact_mut(4).zip(self.map.data().chunks_exact(4)) {
            to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
        }
    }
}

/// A font, or nothing if none was found: then there is no text, but still a dock.
pub struct Type(Option<FontVec>);

impl Type {
    pub fn load() -> Self {
        let named = env::var_os("LWK_FONT").map(Into::into);
        let file = named
            .or_else(|| find(Path::new("/usr/share/fonts"), "IBMPlexSans-Medium."))
            .or_else(|| find(Path::new("/usr/share/fonts"), "Sans"));
        let font = file.as_ref().and_then(|f| fs::read(f).ok()).and_then(|data| FontVec::try_from_vec(data).ok());
        if font.is_none() {
            eprintln!("no font found");
        }
        Self(font)
    }

    /// Whether it knows a letter.
    pub fn has(&self, letter: char) -> bool {
        self.0.as_ref().is_some_and(|f| f.glyph_id(letter).0 != 0)
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        let Some(face) = &self.0 else { return 0.0 };
        let face = face.as_scaled(PxScale::from(size));
        text.chars().map(|c| face.h_advance(face.glyph_id(c))).sum()
    }

    /// The beginning of a text, as much as there is room for.
    pub fn head(&self, text: &str, size: f32, room: f32) -> String {
        if self.width(text, size) <= room {
            return text.into();
        }
        let room = room - self.width("...", size);
        let mut used = 0.0;
        let fits = text.chars().take_while(|c| {
            used += self.width(c.encode_utf8(&mut [0; 4]), size);
            used <= room
        });
        format!("{}...", fits.collect::<String>().trim_end())
    }

    /// The end of a text, as much as there is room for.
    pub fn tail<'a>(&self, text: &'a str, size: f32, room: f32) -> &'a str {
        let mut used = 0.0;
        let from = text.char_indices().rev().take_while(|(_, c)| {
            used += self.width(c.encode_utf8(&mut [0; 4]), size);
            used <= room
        });
        from.last().map_or("", |(i, _)| &text[i..])
    }
}

fn find(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
    let mut entries: Vec<_> = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    entries.sort();
    entries.iter().find_map(|p| {
        if p.is_dir() {
            return find(p, name);
        }
        let file = p.file_name()?.to_str()?;
        (file.contains(name) && (file.ends_with(".ttf") || file.ends_with(".otf"))).then(|| p.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_never_leaves_the_picture() {
        let mut c = Canvas::new(60, 40, 2).unwrap();
        c.fill(Rect::new(-20.0, -20.0, 200.0, 200.0), 12.0, rgb(GOLD, 1.0));
        c.halo(Rect::new(10.0, 10.0, 20.0, 10.0), 40.0);
        c.moon(0.0, 0.0, 15.0, rgb(AMBER, 1.0));
        c.mark(59.0, 1.0, 15.0);
        c.text(&Type::load(), "Moon", -10.0, 38.0, 30.0, rgb(CREAM, 1.0));
        assert_eq!(c.map.data().len(), 120 * 80 * 4);
    }

    #[test]
    fn colours_are_turned_round() {
        let mut c = Canvas::new(1, 1, 1).unwrap();
        c.map.fill(rgb(0xFF8000, 1.0));
        let mut out = [0; 4];
        c.copy_to(&mut out);
        assert_eq!(out, [0, 128, 255, 255]);
    }
}

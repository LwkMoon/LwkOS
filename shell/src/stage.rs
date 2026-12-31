//! One app in the middle, all others as small pictures on the left.

use crate::icons::Shelf;
use crate::launcher::icon_on_tile;
use crate::paint::{Canvas, Rect, Type};
use crate::theme::*;
use std::collections::HashMap;
use tiny_skia::Pixmap;

pub const WIDTH: u32 = 156;
const WIDE: f32 = 124.0;
const HIGH: f32 = 78.0;
const STEP: f32 = 108.0;

/// The windows of one app.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub key: String,
    pub name: String,
    /// What KWin calls them. The one used last is at the end.
    pub windows: Vec<String>,
}

/// How many fit under each other.
pub fn most(height: f32) -> usize {
    ((height - 24.0) / STEP).max(1.0) as usize
}

/// Where they lie: in the middle of the left edge.
pub fn lay_out(groups: usize, height: f32) -> Vec<Rect> {
    let n = groups.min(most(height));
    let top = ((height - n as f32 * STEP) / 2.0).round();
    (0..n).map(|i| Rect::new((WIDTH as f32 - WIDE) / 2.0, top + i as f32 * STEP + (STEP - HIGH) / 2.0, WIDE, HIGH)).collect()
}

/// The one put away last comes first, and nobody jumps around.
pub fn sort(groups: &mut [Group], order: &[String]) {
    groups.sort_by_key(|g| order.iter().position(|k| *k == g.key).unwrap_or(usize::MAX));
}

/// As large as possible without being cut.
fn fit(picture: &Pixmap, r: Rect) -> Rect {
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let scale = (r.w / w).min(r.h / h);
    Rect::new(r.cx() - w * scale / 2.0, r.cy() - h * scale / 2.0, w * scale, h * scale)
}

pub struct Shown<'a> {
    pub font: &'a Type,
    pub shelf: &'a Shelf,
    pub groups: &'a [Group],
    pub pictures: &'a HashMap<String, Pixmap>,
    pub cursor: Option<(f32, f32)>,
}

pub fn draw(shown: &Shown, height: u32, scale: u32) -> Option<Canvas> {
    let mut c = Canvas::new(WIDTH, height, scale)?;
    for (group, spot) in shown.groups.iter().zip(lay_out(shown.groups.len(), height as f32)) {
        let near = shown.cursor.is_some_and(|(x, y)| spot.grow(8.0).has(x, y));
        let picture = group.windows.iter().rev().find_map(|id| shown.pictures.get(id));
        let r = picture.map_or(spot, |p| fit(p, spot));
        let r = if near { r.grow(3.0) } else { r };
        let edge = if near { rgb(GOLD, 1.0) } else { rgb(AMBER, 0.45) };
        // More windows lie behind the first.
        for i in (1..group.windows.len().min(3)).rev() {
            let away = i as f32 * 4.0;
            let back = Rect::new(r.x + away, r.y - away, r.w, r.h);
            c.fill(back, 9.0, rgb(TILE, 0.9));
            c.outline(back, 9.0, 1.0, rgb(AMBER, 0.3));
        }
        match picture {
            Some(p) => c.cover(p, r, 9.0),
            None => c.fill(r, 9.0, rgb(TILE, 0.94)),
        }
        c.outline(r, 9.0, if near { 1.6 } else { 1.0 }, edge);
        let tile = Rect::new(spot.x - 6.0, spot.y + spot.h - 22.0, 32.0, 32.0);
        c.tile(tile);
        icon_on_tile(&mut c, shown.font, shown.shelf, &group.key, &group.name, tile);
        if near {
            let name = shown.font.head(&group.name, 12.0, 84.0);
            let r = Rect::new(tile.x + 37.0, tile.y + 7.0, shown.font.width(&name, 12.0) + 14.0, 20.0);
            c.fill(r, 7.0, rgb(PAGE, 0.94));
            c.text(shown.font, &name, r.x + 7.0, r.cy(), 12.0, rgb(CREAM, 1.0));
        }
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(key: &str) -> Group {
        Group { key: key.into(), name: key.into(), windows: vec![key.into()] }
    }

    #[test]
    fn they_stay_on_the_screen_and_apart() {
        for height in [300.0, 610.0, 1000.0] {
            let spots = lay_out(20, height);
            assert!(!spots.is_empty());
            assert!(spots[0].y >= 12.0 && spots.last().is_some_and(|r| r.y + r.h <= height - 12.0), "{height}");
            assert!(spots.windows(2).all(|two| two[0].y + two[0].h + 12.0 < two[1].y));
        }
        assert!(lay_out(0, 600.0).is_empty());
    }

    #[test]
    fn the_last_one_comes_first() {
        let mut all = vec![group("a"), group("b"), group("c")];
        sort(&mut all, &["c".into(), "a".into()]);
        assert_eq!(all.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
    }

    #[test]
    fn a_picture_keeps_its_shape() {
        let Some(p) = Pixmap::new(400, 100) else { return };
        let r = fit(&p, Rect::new(10.0, 10.0, 100.0, 80.0));
        assert_eq!((r.x, r.y, r.w, r.h), (10.0, 37.5, 100.0, 25.0));
    }
}

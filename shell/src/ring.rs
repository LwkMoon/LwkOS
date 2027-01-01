//! The ring that opens at the cursor while files are dragged with Ctrl: what they can
//! become is all around it, and letting go on a part makes it so.

use crate::kinds;
use crate::paint::{Canvas, Rect, Type};
use crate::theme::{AMBER, CREAM, DIM, GOLD, LINE, ON_ACCENT, PAGE, TILE, rgb};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::path::{Path, PathBuf};

/// The hole in the middle, the first ring and the second one.
const HOLE: f32 = 46.0;
const FIRST: (f32, f32) = (51.0, 117.0);
const SECOND: (f32, f32) = (121.0, 171.0);
const MIDDLE: f32 = 178.0;
/// Below the rings is what the chosen one means.
pub const SIZE: (u32, u32) = (356, 400);

#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub name: String,
    pub word: String,
    /// For LwkTurn: a format, or a preset of yours.
    pub args: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// The window, with everything there is to choose.
    Window,
    Wish(usize),
}

/// What these files can become: eight in front, the others and your own behind.
pub fn wishes(files: &[PathBuf], presets: &[(String, String)]) -> Vec<Wish> {
    let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
    let goals = kinds::common(names.iter().map(String::as_str));
    let own = presets.iter().filter(|(_, goal)| goals.iter().any(|g| g.0 == goal)).map(|(name, goal)| Wish {
        name: name.clone(),
        word: format!("Your preset, makes {}", goal.to_uppercase()),
        args: vec!["--preset".into(), name.clone()],
    });
    let all = goals.iter().map(|g| Wish { name: g.1.into(), word: g.2.into(), args: vec![g.0.into()] });
    let mut out: Vec<Wish> = all.clone().take(8).collect();
    out.extend(own.chain(all.skip(8)).take(12));
    out
}

/// The presets of LwkTurn: their names, and what they make.
pub fn presets() -> Vec<(String, String)> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let Some(at) = config.or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config"))) else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(at.join("lwkturn/presets.json")) else { return Vec::new() };
    let Ok(serde_json::Value::Object(all)) = serde_json::from_str(&text) else { return Vec::new() };
    all.iter().filter_map(|(name, p)| Some((name.clone(), p["goal"].as_str()?.to_string()))).collect()
}

/// How many are in each of the two rings.
fn rings(n: usize) -> (usize, usize) {
    (n.min(8), n.saturating_sub(8))
}

/// What is under the cursor. Far outside is as good as the ring itself, in that direction.
pub fn under(n: usize, x: f32, y: f32) -> Option<Spot> {
    let (dx, dy) = (x - MIDDLE, y - MIDDLE);
    let far = dx.hypot(dy);
    if far < HOLE {
        return Some(Spot::Window);
    }
    let (first, second) = rings(n);
    let turn = |many: usize| {
        let part = TAU / many as f32;
        ((dy.atan2(dx) + FRAC_PI_2 + part / 2.0).rem_euclid(TAU) / part) as usize % many
    };
    if far <= (FIRST.1 + SECOND.0) / 2.0 {
        return (first > 0).then(|| Spot::Wish(turn(first)));
    }
    if far > SECOND.1 + 7.0 {
        return None;
    }
    if second > 0 { Some(Spot::Wish(first + turn(second))) } else { None }
}

/// A part of a ring, a little apart from its neighbours.
fn wedge((inner, outer): (f32, f32), i: usize, many: usize) -> Vec<(f32, f32)> {
    let part = TAU / many as f32;
    let (from, to) = (part * (i as f32 - 0.5) - FRAC_PI_2, part * (i as f32 + 0.5) - FRAC_PI_2);
    let steps = (part * 14.0).ceil() as usize;
    let arc = |r: f32| {
        let gap = if many > 1 { 1.8 / r } else { 0.0 };
        (0..=steps).map(move |s| {
            let a = from + gap + (to - from - 2.0 * gap) * s as f32 / steps as f32;
            (MIDDLE + r * a.cos(), MIDDLE + r * a.sin())
        })
    };
    let mut out: Vec<_> = arc(inner).collect();
    out.extend(arc(outer).collect::<Vec<_>>().into_iter().rev());
    out
}

/// `files` is how many there are, and None as long as nobody knows.
pub fn draw(c: &mut Canvas, font: &Type, files: Option<usize>, wishes: &[Wish], on: Option<Spot>) {
    let (first, second) = rings(wishes.len());
    let round = |r: f32| Rect::new(MIDDLE - r, MIDDLE - r, 2.0 * r, 2.0 * r);
    c.halo(round(if second > 0 { SECOND.1 } else { FIRST.1 }), if second > 0 { SECOND.1 } else { FIRST.1 });
    for (i, w) in wishes.iter().enumerate() {
        let (ring, at, many) = if i < first { (FIRST, i, first) } else { (SECOND, i - first, second) };
        let lit = on == Some(Spot::Wish(i));
        let shape = wedge(ring, at, many);
        let ground = if i < first { TILE } else { PAGE };
        c.polygon(&shape, if lit { rgb(GOLD, 1.0) } else { rgb(ground, 0.96) });
        let edge: Vec<_> = shape.iter().copied().chain(shape.first().copied()).collect();
        c.line(&edge, 1.0, if lit { rgb(AMBER, 1.0) } else { rgb(LINE, 1.0) });
        let a = TAU / many as f32 * at as f32 - FRAC_PI_2;
        let r = (ring.0 + ring.1) / 2.0;
        let (size, room) = if i < first { (13.0, 62.0) } else { (11.0, (TAU / many as f32 * r - 10.0).min(70.0)) };
        let ink = if lit { rgb(ON_ACCENT, 1.0) } else { rgb(if i < first { CREAM } else { AMBER }, if i < first { 1.0 } else { 0.85 }) };
        // Long ones get smaller, and only then shorter.
        let size = (size * room / font.width(&w.name, size).max(1.0)).clamp(size - 2.5, size);
        c.text_mid(font, &font.head(&w.name, size, room), MIDDLE + r * a.cos(), MIDDLE + r * a.sin(), size, ink);
    }
    let lit = on == Some(Spot::Window);
    c.dot(MIDDLE, MIDDLE, HOLE, if lit { rgb(GOLD, 1.0) } else { rgb(PAGE, 0.96) });
    c.ring(MIDDLE, MIDDLE, HOLE, 1.0, rgb(if lit { AMBER } else { LINE }, 1.0));
    c.moon(MIDDLE, MIDDLE - 7.0, 13.0, rgb(if lit { ON_ACCENT } else { GOLD }, 1.0));
    let many = files.map_or("...".into(), |n| if n == 1 { "1 file".into() } else { format!("{n} files") });
    c.text_mid(font, &many, MIDDLE, MIDDLE + 20.0, 11.0, rgb(if lit { ON_ACCENT } else { DIM }, 1.0));

    let word = match on {
        Some(Spot::Window) => "Everything there is, in a window".into(),
        Some(Spot::Wish(i)) => wishes.get(i).map_or(String::new(), |w| if w.word.is_empty() { w.name.clone() } else { w.word.clone() }),
        None if files.is_none() => "Looks at your files".into(),
        None => "Let go on what it should be".into(),
    };
    let wide = font.width(&word, 12.5) + 30.0;
    let line = Rect::new(MIDDLE - wide / 2.0, SIZE.1 as f32 - 34.0, wide, 28.0);
    c.fill(line, 14.0, rgb(PAGE, 0.96));
    c.outline(line.grow(-0.5), 14.0, 1.0, rgb(LINE, 1.0));
    c.text_mid(font, &word, line.cx(), line.cy(), 12.5, rgb(CREAM, 1.0));
}

/// Where its sheet goes, so that the cursor is in the middle and nothing is off the screen. Left and top.
pub fn place((x, y): (f32, f32), (w, h): (f32, f32)) -> (i32, i32) {
    let (wide, high) = (SIZE.0 as f32, SIZE.1 as f32);
    ((x - MIDDLE).clamp(0.0, (w - wide).max(0.0)) as i32, (y - MIDDLE).clamp(0.0, (h - high).max(0.0)) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(names: &[&str], presets: &[(&str, &str)]) -> Vec<Wish> {
        let presets: Vec<_> = presets.iter().map(|p| (p.0.to_string(), p.1.to_string())).collect();
        wishes(&names.iter().map(PathBuf::from).collect::<Vec<_>>(), &presets)
    }

    #[test]
    fn finds_what_is_under_the_cursor() {
        let at = |n, a: f32, r: f32| under(n, MIDDLE + r * a.to_radians().cos(), MIDDLE + r * a.to_radians().sin());
        assert_eq!(at(8, 0.0, 10.0), Some(Spot::Window));
        // The first is on top, and the others follow like the hours of a clock.
        assert_eq!(
            [at(8, -90.0, 80.0), at(8, 0.0, 80.0), at(8, 180.0, 80.0), at(8, -111.0, 80.0)],
            [0, 2, 6, 0].map(|i| Some(Spot::Wish(i)))
        );
        assert_eq!((at(8, -90.0, 150.0), at(12, -90.0, 150.0), at(12, 0.0, 150.0)), (None, Some(Spot::Wish(8)), Some(Spot::Wish(9))));
        assert_eq!(
            (at(3, 30.0, 80.0), at(1, 77.0, 80.0), at(0, 77.0, 80.0), at(16, 0.0, 300.0)),
            (Some(Spot::Wish(1)), Some(Spot::Wish(0)), None, None)
        );
    }

    #[test]
    fn your_own_ones_are_in_it_when_they_fit() {
        let all = of(&["/a/b.png"], &[("For the web", "webp"), ("For my car", "mp3")]);
        assert_eq!((all[0].name.as_str(), all[8].name.as_str()), ("JPG", "For the web"));
        assert_eq!(all[8].args, ["--preset", "For the web"]);
        assert!(all.iter().all(|w| w.name != "For my car") && all.len() <= 20);
        assert_eq!(of(&["/a", "/b.zzz"], &[]).len(), 3);
    }

    #[test]
    fn stays_on_the_screen() {
        assert_eq!(place((683.0, 384.0), (1366.0, 768.0)), (505, 206));
        assert_eq!(place((5.0, 760.0), (1366.0, 768.0)), (0, 368));
        assert_eq!(place((5.0, 5.0), (300.0, 300.0)), (0, 0));
    }

    #[test]
    fn can_be_drawn() {
        let font = Type::load();
        for (files, on) in [(vec!["/a.png", "/b.jpg"], Some(Spot::Wish(1))), (vec!["/x"], Some(Spot::Window)), (vec!["/m.mp4"], None)] {
            let mut c = Canvas::new(SIZE.0, SIZE.1, 1).unwrap();
            let all = of(&files, &[("For the web", "webp")]);
            draw(&mut c, &font, Some(files.len()), &all, on);
            assert!(c.map.pixels().iter().any(|p| p.alpha() > 200));
            if let Ok(to) = std::env::var("LWK_RING") {
                c.map.save_png(format!("{to}-{}.png", files.len() * 10 + all.len())).unwrap();
            }
        }
    }
}

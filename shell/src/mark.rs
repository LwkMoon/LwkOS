//! The sign of LwkMoon: a crescent in layers of light, and a star that the moon shines on.
//!
//! `scripts/moon.py` draws the same one for the start of the PC and the installer, and
//! `shell/data/moon.js` for the pages. Everything is given for a moon with a radius of 1.

use tiny_skia::{BlendMode, Color, FillRule, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Transform};

/// What is cut out of the disc.
const CUT: [f32; 3] = [0.46, -0.30, 0.86];
/// The inner edge lies in the shade of this one.
const SHADE: [f32; 3] = [0.36, -0.20, 0.93];
/// Where the light falls, from the upper left.
const LIGHT: [f32; 3] = [0.261, -0.978, 1.348];
/// What the moon lights up of its star.
const GLOW: [f32; 3] = [0.337, -0.435, 0.272];

/// Its middle, and how far it reaches up, to the sides and down.
struct Star {
    at: (f32, f32),
    reach: [f32; 3],
    /// How full it is between its tips.
    full: f32,
}

fn star(big: f32, tiny: bool) -> Star {
    if tiny {
        return Star { at: (0.47, -0.32), reach: [0.44, 0.38, 0.53], full: 0.30 };
    }
    Star { at: (0.457, -0.315), reach: [0.391 * big, 0.304 * big, 0.478 * big], full: 0.26 }
}

fn disc([x, y, r]: [f32; 3]) -> Option<Path> {
    PathBuilder::from_circle(x, y, r)
}

impl Star {
    fn path(&self) -> Option<Path> {
        let (sin, cos) = 12_f32.to_radians().sin_cos();
        let put = |(x, y): (f32, f32)| (self.at.0 + x * cos - y * sin, self.at.1 + x * sin + y * cos);
        let [up, side, down] = self.reach;
        let tips = [(0.0, -up), (side, 0.0), (0.0, down), (-side, 0.0)];
        let mut p = PathBuilder::new();
        let first = put(tips[0]);
        p.move_to(first.0, first.1);
        for (i, a) in tips.iter().enumerate() {
            let b = tips[(i + 1) % 4];
            let (c, to) = (put(((a.0 + b.0) * self.full, (a.1 + b.1) * self.full)), put(b));
            p.quad_to(c.0, c.1, to.0, to.1);
        }
        p.close();
        p.finish()
    }
}

/// How it is drawn when the moon has a radius of so many real pixels: how large the star gets, and
/// whether there is only room for the plain one.
fn way(r: f32) -> (f32, bool) {
    if r < 10.5 { (1.0, true) } else { (1.0 + 0.22 * ((34.0 - r) / 22.0).clamp(0.0, 1.0), false) }
}

/// `r` is the radius in real pixels. The colors are for the body, the light, the shade, and the shade far from the light.
pub fn draw(r: f32, [body, light, shade, deep]: [Color; 4]) -> Option<Pixmap> {
    let side = (r * 2.0 + 2.0).ceil() as u32;
    let at = Transform::from_scale(r, r).post_translate(r + 1.0, r + 1.0);
    let put = |map: &mut Pixmap, path: Option<Path>, color: Color, mode: BlendMode| {
        let mut paint = Paint { anti_alias: true, blend_mode: mode, ..Paint::default() };
        paint.set_color(color);
        if let Some(path) = path {
            map.fill_path(&path, &paint, FillRule::Winding, at, None);
        }
    };
    let (big, tiny) = way(r);
    let mut moon = Pixmap::new(side, side)?;
    put(&mut moon, disc([0.0, 0.0, 1.0]), body, BlendMode::SourceOver);
    put(&mut moon, disc(CUT), Color::BLACK, BlendMode::DestinationOut);
    if !tiny {
        put(&mut moon, disc(LIGHT), light, BlendMode::SourceAtop);
    }
    put(&mut moon, disc(SHADE), if tiny { shade } else { deep }, BlendMode::SourceAtop);
    if !tiny {
        // The inner edge where the light still reaches it.
        let mut lit = Mask::new(side, side)?;
        lit.fill_path(&disc(LIGHT)?, FillRule::Winding, true, at);
        let mut paint = Paint { anti_alias: true, blend_mode: BlendMode::SourceAtop, ..Paint::default() };
        paint.set_color(shade);
        moon.fill_path(&disc(SHADE)?, &paint, FillRule::Winding, at, Some(&lit));
    }
    let mut own = Pixmap::new(side, side)?;
    let star = star(big, tiny);
    put(&mut own, star.path(), if tiny { light } else { shade }, BlendMode::SourceOver);
    if !tiny {
        put(&mut own, disc([GLOW[0], GLOW[1], GLOW[2] * big]), light, BlendMode::SourceAtop);
    }
    moon.draw_pixmap(0, 0, own.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    Some(moon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_lie_where_they_should() {
        let ink = |r, g, b| Color::from_rgba8(r, g, b, 255);
        let (body, light, shade, deep) = (ink(244, 200, 119), ink(255, 227, 176), ink(233, 162, 61), ink(214, 142, 48));
        let map = draw(100.0, [body, light, shade, deep]).unwrap();
        let at = |x: f32, y: f32| {
            let p = map.pixel((101.0 + x * 100.0) as u32, (101.0 + y * 100.0) as u32).unwrap();
            (p.red(), p.green(), p.blue(), p.alpha())
        };
        assert_eq!(at(-0.1, 0.9), (244, 200, 119, 255));
        assert_eq!(at(-0.8, -0.4), (255, 227, 176, 255));
        assert_eq!(at(-0.45, -0.2), (233, 162, 61, 255));
        assert_eq!(at(0.2, 0.58), (214, 142, 48, 255));
        // Its star is light where the moon is near, and nothing is between them.
        assert_eq!((at(0.36, -0.36), at(0.62, -0.28), at(0.0, -0.1).3), ((255, 227, 176, 255), (233, 162, 61, 255), 0));
        // In the menu bar it has two colors and a plain star.
        let map = draw(7.5, [body, light, shade, deep]).unwrap();
        assert_eq!(map.pixel(12, 6).unwrap().alpha(), 255);
        assert_eq!(map.width(), 17);
    }
}

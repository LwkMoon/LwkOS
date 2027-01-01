//! The eclipse, painted and not stored, so it fits every screen.

use crate::{icons, theme, tint};
use std::fs;
use std::path::{Path, PathBuf};
use tiny_skia::{IntSize, Pixmap};

/// The eclipse as a file in `dir`, for the lock screen, which can only show files. There is one at a time.
pub fn painted(dir: &Path, stars: bool) -> Option<PathBuf> {
    let (w, h) = (1920, 1080);
    let file = dir.join(format!("eclipse-{}{}.png", tint::hex(theme::turned(theme::AMBER)), if stars { "-stars" } else { "" }));
    if file.exists() {
        return Some(file);
    }
    fs::create_dir_all(dir).ok()?;
    for old in fs::read_dir(dir).ok()?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("eclipse-")) {
        let _ = fs::remove_file(old.path());
    }
    let mut data = vec![0; w * h * 4];
    eclipse(&mut data, w, h, stars);
    data.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    icons::write(&Pixmap::from_vec(data, IntSize::from_wh(w as u32, h as u32)?)?, &file)?;
    Some(file)
}

/// Fills `out` with blue, green, red and alpha.
pub fn eclipse(out: &mut [u8], width: usize, height: usize, stars: bool) {
    let (w, h) = (width as f32, height as f32);
    let r = h * 0.21;
    let (cx, cy) = (w * 0.5, h * 0.42);
    let [red, green, blue] = theme::turned(theme::AMBER).map(f32::from);
    let light = [blue, green, red];
    // Every pixel gets its distance to the moon and the side it lies on.
    for (i, px) in out.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % width) as f32, (i / width) as f32);
        let (dx, dy) = (x - cx, y - cy);
        let away = (dx * dx + dy * dy).sqrt() - r;
        // The sun comes out at the upper left.
        let side = (0.5 - 0.5 * (dx * 0.62 + dy * 0.78) / (away + r).max(1.0)).powi(2);
        let glow = if away > 0.0 {
            let ring = (-away / (h * 0.006)).exp() * (0.35 + 0.65 * side);
            ring + 0.34 * (-away / (h * 0.055)).exp() * side + 0.11 * (-away / (h * 0.30)).exp()
        } else {
            // The dark side, with a thin edge that softens it.
            (away / (h * 0.0016)).exp() * (0.35 + 0.65 * side)
        };
        let grain = (noise(i as u32) - 0.5) * 0.9;
        let base = if away > 0.0 { [9.0, 10.0, 11.0] } else { [6.0, 6.0, 7.0] };
        for k in 0..3 {
            px[k] = (base[k] + light[k] * glow + grain).clamp(0.0, 255.0) as u8;
        }
        px[3] = 255;
    }
    if !stars {
        return;
    }
    for i in 0..(width * height / 9000) as u32 {
        let (x, y) = ((noise(i * 3 + 1) * (w - 2.0)) as usize, (noise(i * 3 + 2) * (h - 2.0)) as usize);
        let (dx, dy) = (x as f32 - cx, y as f32 - cy);
        if (dx * dx + dy * dy).sqrt() < r * 1.15 {
            continue;
        }
        let bright = noise(i * 3 + 3).powi(3) * 170.0 + 18.0;
        let at = (y * width + x) * 4;
        for (k, tone) in [0.72, 0.88, 1.0].into_iter().enumerate() {
            out[at + k] = out[at + k].saturating_add((bright * tone) as u8);
        }
    }
}

/// 0 to 1, always the same for the same number.
fn noise(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x5BD1_E995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x % 65_536) as f32 / 65_536.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_screen_gets_a_file() {
        let dir = std::env::temp_dir().join(format!("lwk-painted-{}", std::process::id()));
        let first = painted(&dir, true).unwrap();
        let second = painted(&dir, false).unwrap();
        assert!(second.exists() && !first.exists() && painted(&dir, false).as_ref() == Some(&second));
        let map = image::open(&second).unwrap().to_rgb8();
        assert_eq!(map.dimensions(), (1920, 1080));
        // The moon is dark, and its edge at the upper left is not.
        assert!(map.get_pixel(960, 454)[0] < 20 && map.pixels().any(|p| p[0] > 200 && p[0] > p[2]));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dark_moon_with_a_gold_rim() {
        let (w, h) = (640, 360);
        let mut out = vec![0; w * h * 4];
        eclipse(&mut out, w, h, true);
        let mid = ((h * 42 / 100) * w + w / 2) * 4;
        assert!(out[mid..mid + 3].iter().all(|c| *c < 12));
        let gold = out.chunks_exact(4).filter(|p| p[2] > 180 && p[2] > p[0]).count();
        assert!(gold > 200, "{gold}");
        assert!(out.chunks_exact(4).all(|p| p[3] == 255));
    }
}

//! What moves on the wallpaper: stars that twinkle and sometimes fall, the
//! light around the moon, and dust over a picture. Only the spots that change
//! are sent to the screen, a few times in a second.

use std::f32::consts::TAU;

/// x, y, width and height of something that changed.
pub type Spot = (i32, i32, i32, i32);

/// A star falls for so long.
const FALL: f32 = 0.9;
const TAIL: i32 = 52;

struct Star {
    x: f32,
    y: f32,
    speed: f32,
    phase: f32,
}

struct Mote {
    x: f32,
    y: f32,
    go: (f32, f32),
    size: f32,
    light: f32,
    phase: f32,
}

enum Kind {
    Sky { stars: Vec<Star>, glow: Vec<(u32, f32)>, around: Spot, breath: f32, next: f32, falls: u32 },
    Dust(Vec<Mote>),
}

pub struct Scene {
    size: (usize, usize),
    /// The wallpaper as it was painted, and as it is now without what is drawn over it.
    base: Vec<u8>,
    now: Vec<u8>,
    kind: Kind,
    /// Blue, green and red of its light.
    light: [f32; 3],
    /// What the last picture had drawn over it.
    last: Vec<Spot>,
}

impl Scene {
    /// Over the eclipse. `base` is the finished wallpaper, `stars` are the places of its brightest ones.
    pub fn sky(base: Vec<u8>, size: (usize, usize), stars: Vec<(f32, f32)>, light: [f32; 3]) -> Self {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let (cx, cy, r) = (w * 0.5, h * 0.42, h * 0.21);
        let stars = stars
            .into_iter()
            .zip(0..)
            .map(|((x, y), n)| Star { x, y, speed: 0.5 + 1.1 * luck(n * 2 + 1), phase: TAU * luck(n * 2 + 2) })
            .collect();
        // How much of the light lies on each place around the moon. Its dark side stays dark.
        let (reach, wide) = (r * 1.55, h * 0.055);
        let (left, top) = ((cx - reach).max(0.0) as usize, (cy - reach).max(0.0) as usize);
        let (right, low) = (((cx + reach) as usize).min(size.0), ((cy + reach) as usize).min(size.1));
        let mut glow = Vec::new();
        for y in top..low {
            for x in left..right {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let away = dx.hypot(dy) - r;
                let side = (0.5 - 0.5 * (dx * 0.62 + dy * 0.78) / (away + r).max(1.0)).powi(2);
                let much = if away > 0.0 && away < reach - r { 0.20 * (-away / wide).exp() * (0.25 + 0.75 * side) } else { 0.0 };
                if much > 0.006 {
                    glow.push(((y * size.0 + x) as u32, much));
                }
            }
        }
        let around = (left as i32, top as i32, (right - left) as i32, (low - top) as i32);
        let kind = Kind::Sky { stars, glow, around, breath: 0.0, next: 6.0, falls: 0 };
        Self { size, now: base.clone(), base, kind, light, last: Vec::new() }
    }

    /// Over a picture.
    pub fn dust(base: Vec<u8>, size: (usize, usize), light: [f32; 3]) -> Self {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let some = (w * h / 30_000.0).clamp(20.0, 70.0) as u32;
        let motes = (0..some).map(|n| {
            let part = |k: u32| luck(n * 7 + k + 900);
            let near = part(5);
            Mote {
                x: part(1) * w,
                y: part(2) * h,
                go: ((part(3) - 0.35) * h * 0.016, -(0.3 + part(4)) * h * 0.012),
                size: (2.0 + 4.5 * near * near) * h / 800.0,
                light: 0.30 + 0.5 * part(6),
                phase: TAU * part(7),
            }
        });
        Self { size, now: Vec::new(), base, kind: Kind::Dust(motes.collect()), light, last: Vec::new() }
    }

    /// Milliseconds until the next picture is worth it, `t` seconds after it began.
    pub fn wait(&self, t: f32) -> u64 {
        match &self.kind {
            Kind::Sky { next, .. } if (*next..next + FALL).contains(&(t + 0.1)) => 33,
            Kind::Sky { .. } => 100,
            Kind::Dust(_) => 66,
        }
    }

    /// Fills `out` with the picture for this moment, and says where it is not as before.
    pub fn paint(&mut self, t: f32, out: &mut [u8]) -> Vec<Spot> {
        let mut spots = Vec::new();
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let mut dots: Vec<(f32, f32, f32, f32)> = Vec::new();
        let mut whole = None;
        match &mut self.kind {
            Kind::Sky { stars, glow, around, breath, next, falls } => {
                // In and out in nine seconds, in steps too small to see.
                let want = ((0.5 - 0.5 * (t * TAU / 9.0).cos()) * 40.0).round() / 40.0;
                if want != *breath {
                    *breath = want;
                    for (at, much) in glow.iter() {
                        let at = *at as usize * 4;
                        for k in 0..3 {
                            self.now[at + k] = (self.base[at + k] as f32 + self.light[k] * much * want).min(255.0) as u8;
                        }
                    }
                    whole = Some(*around);
                }
                for s in stars.iter() {
                    let on = (t * s.speed + s.phase).sin().max(0.0).powi(3);
                    if on > 0.03 {
                        dots.push((s.x, s.y, 2.8 * h / 800.0, on * 0.85));
                    }
                }
                let since = t - *next;
                if (0.0..FALL).contains(&since) {
                    let part = |k: u32| luck(*falls * 5 + k + 400);
                    // Beside the moon, from the upper right to the lower left.
                    let from = (if part(1) < 0.5 { 0.14 + 0.16 * part(2) } else { 0.80 + 0.18 * part(2) }) * w;
                    let (x, y) = (from - since * w * 0.20, (0.06 + 0.18 * part(3)) * h + since * w * 0.10);
                    let fade = (since / FALL * std::f32::consts::PI).sin();
                    for k in 0..TAIL {
                        let back = k as f32 / TAIL as f32;
                        let step = k as f32 * h * 0.003;
                        dots.push((x + step * 0.894, y - step * 0.447, (2.6 - 1.5 * back) * h / 800.0, fade * (1.0 - back).powi(2)));
                    }
                } else if since >= FALL {
                    *falls += 1;
                    *next = t + 18.0 + 32.0 * luck(*falls + 70);
                }
                out.copy_from_slice(&self.now);
            }
            Kind::Dust(motes) => {
                for m in motes.iter() {
                    let wave = (t * 0.35 + m.phase).sin();
                    let x = (m.x + m.go.0 * t + wave * h * 0.018).rem_euclid(w);
                    let y = (m.y + m.go.1 * t).rem_euclid(h);
                    dots.push((x, y, m.size, m.light * (0.6 + 0.4 * (t * 0.8 + m.phase * 3.0).sin())));
                }
                out.copy_from_slice(&self.base);
            }
        }
        for (x, y, r, a) in dots {
            spots.extend(dot(out, self.size, (x, y), r, a, self.light));
        }
        let before = std::mem::replace(&mut self.last, spots.clone());
        spots.extend(before);
        spots.extend(whole);
        spots
    }
}

/// A soft point of light. Says which part it touched.
fn dot(out: &mut [u8], (w, h): (usize, usize), (x, y): (f32, f32), r: f32, a: f32, light: [f32; 3]) -> Option<Spot> {
    let r = r.max(1.0);
    let (left, top) = ((x - r).floor().max(0.0) as usize, (y - r).floor().max(0.0) as usize);
    let (right, low) = (((x + r).ceil().max(0.0) as usize + 1).min(w), ((y + r).ceil().max(0.0) as usize + 1).min(h));
    if left >= right || top >= low {
        return None;
    }
    for py in top..low {
        for px in left..right {
            let d = ((px as f32 - x).powi(2) + (py as f32 - y).powi(2)) / (r * r);
            if d < 1.0 {
                let much = (1.0 - d).powi(2) * a;
                for (k, l) in light.iter().enumerate() {
                    let p = &mut out[(py * w + px) * 4 + k];
                    *p = (*p as f32 + l * much).min(255.0) as u8;
                }
            }
        }
    }
    Some((left as i32, top as i32, (right - left) as i32, (low - top) as i32))
}

/// 0 to 1, always the same for the same number.
pub fn luck(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x5BD1_E995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x % 65_536) as f32 / 65_536.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (480, 270);
    const LIGHT: [f32; 3] = [119.0, 200.0, 244.0];

    /// Plays it, and makes sure that everything that changed was told.
    fn play(mut scene: Scene, seconds: f32) -> (usize, f32) {
        let long = SIZE.0 * SIZE.1 * 4;
        let (mut screen, mut out) = (scene.base.clone(), vec![0; long]);
        let (mut t, mut most, mut pictures, mut sent) = (0.0, 0, 0, 0);
        while t < seconds {
            let spots = scene.paint(t, &mut out);
            let mut area = 0;
            for (x, y, w, h) in spots {
                assert!(x >= 0 && y >= 0 && x + w <= SIZE.0 as i32 && y + h <= SIZE.1 as i32);
                area += (w * h) as usize;
                for row in y..y + h {
                    let (from, to) = ((row as usize * SIZE.0 + x as usize) * 4, (row as usize * SIZE.0 + (x + w) as usize) * 4);
                    screen[from..to].copy_from_slice(&out[from..to]);
                }
            }
            assert!(screen == out, "something changed at {t} that was not told");
            most = most.max(area);
            sent += area;
            pictures += 1;
            t += scene.wait(t) as f32 / 1000.0;
        }
        (most, sent as f32 / pictures as f32 / (SIZE.0 * SIZE.1) as f32)
    }

    #[test]
    fn only_what_changed_is_sent() {
        let base: Vec<u8> = (0..SIZE.0 * SIZE.1).flat_map(|i| [(i % 30) as u8, 10, 11, 255]).collect();
        let stars = (0..40).map(|n| (luck(n) * 480.0, luck(n + 50) * 270.0)).collect();
        let (_, much) = play(Scene::sky(base.clone(), SIZE, stars, LIGHT), 20.0);
        assert!(much < 0.35, "{much}");
        let (most, much) = play(Scene::dust(base, SIZE, LIGHT), 20.0);
        assert!(most > 0 && much < 0.05, "{much}");
    }

    #[test]
    fn a_star_falls_in_time() {
        let scene = Scene::sky(vec![0; SIZE.0 * SIZE.1 * 4], SIZE, Vec::new(), LIGHT);
        assert_eq!((scene.wait(1.0), scene.wait(6.2)), (100, 33));
    }
}

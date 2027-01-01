//! Springs, and the row of icons that swells under the cursor.

use std::sync::atomic::{AtomicBool, Ordering};

/// Nothing glides, for people who get dizzy from it. Everything is where it belongs at once.
pub static CALM: AtomicBool = AtomicBool::new(false);

/// A value that is pulled towards `to`.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub x: f32,
    pub to: f32,
    v: f32,
    speed: f32,
    damping: f32,
}

impl Spring {
    pub const fn new(x: f32, speed: f32, damping: f32) -> Self {
        Self { x, to: x, v: 0.0, speed, damping }
    }

    pub fn jump(&mut self, to: f32) {
        (self.x, self.to, self.v) = (to, to, 0.0);
    }

    pub fn moving(&self) -> bool {
        self.x != self.to || self.v != 0.0
    }

    /// `rest`: a difference too small to see.
    pub fn step(&mut self, dt: f32, rest: f32) {
        if !self.moving() {
            return;
        }
        if CALM.load(Ordering::Relaxed) {
            return self.jump(self.to);
        }
        // Small steps keep it stable after a slow frame.
        let n = (dt * 240.0).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            let pull = self.speed * self.speed * (self.to - self.x) - 2.0 * self.damping * self.speed * self.v;
            self.v += pull * h;
            self.x += self.v * h;
        }
        if (self.to - self.x).abs() < rest && self.v.abs() < rest * self.speed {
            self.jump(self.to);
        }
    }
}

/// One place in the row. `grow` runs from 0 to 1 while it appears.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub width: f32,
    pub grow: f32,
    pub swells: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub x: f32,
    /// Including the gap.
    pub w: f32,
    pub scale: f32,
}

pub struct Wave {
    pub cursor: f32,
    /// 0 = at rest, 1 = fully swollen.
    pub amount: f32,
    /// How much larger the icon under the cursor gets: 0.5 = one and a half times.
    pub gain: f32,
    pub reach: f32,
}

/// Places the slots around `center`. The point under the cursor stays where it
/// is, so an icon never slips away while you aim at it.
pub fn row(slots: &[Slot], gap: f32, center: f32, wave: &Wave) -> Vec<Placed> {
    let rest: Vec<f32> = slots.iter().map(|s| (s.width + gap) * s.grow).collect();
    let total: f32 = rest.iter().sum();
    let start = center - total / 2.0;
    let cursor = wave.cursor.clamp(start, start + total);

    let mut out = Vec::with_capacity(slots.len());
    // How far the swollen row reaches up to the cursor.
    let mut before = 0.0;
    let (mut x, mut grown) = (start, 0.0);
    for (slot, &w) in slots.iter().zip(&rest) {
        let u = ((x + w / 2.0 - cursor) / wave.reach).abs();
        let bump = if u < 1.0 && slot.swells { (u * std::f32::consts::FRAC_PI_2).cos().powi(2) } else { 0.0 };
        let scale = 1.0 + wave.gain * wave.amount * bump;
        let new = (slot.width * scale + gap) * slot.grow;
        if w > 0.0 {
            before += new * ((cursor - x) / w).clamp(0.0, 1.0);
        }
        out.push(Placed { x: grown, w: new, scale });
        x += w;
        grown += new;
    }
    for p in &mut out {
        p.x += cursor - before;
    }
    out
}

/// Height of a hopping icon, 0 to 1, `t` seconds after it started.
pub fn hop(t: f32) -> f32 {
    if CALM.load(Ordering::Relaxed) {
        return 0.0;
    }
    (t / HOP * std::f32::consts::PI).sin().abs()
}
pub const HOP: f32 = 0.55;

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(n: usize) -> Vec<Slot> {
        vec![Slot { width: 44.0, grow: 1.0, swells: true }; n]
    }

    fn wave(cursor: f32, amount: f32) -> Wave {
        Wave { cursor, amount, gain: 0.6, reach: 130.0 }
    }

    #[test]
    fn rests_in_the_middle() {
        let r = row(&slots(5), 8.0, 500.0, &wave(420.0, 0.0));
        let (l, last) = (r[0].x, r[4]);
        assert!(((l + last.x + last.w) / 2.0 - 500.0).abs() < 0.01);
        assert!(r.iter().all(|p| p.scale == 1.0));
    }

    #[test]
    fn the_icon_under_the_cursor_stays_there() {
        let s = slots(9);
        let rest = row(&s, 8.0, 500.0, &wave(0.0, 0.0));
        for step in 0..460 {
            let cursor = 268.0 + step as f32;
            let at = |r: &[Placed]| r.iter().position(|p| cursor >= p.x && cursor < p.x + p.w);
            for amount in [0.3, 1.0] {
                assert_eq!(at(&rest), at(&row(&s, 8.0, 500.0, &wave(cursor, amount))), "cursor {cursor}");
            }
        }
    }

    #[test]
    fn slots_touch_each_other() {
        let mut s = slots(6);
        s[2].grow = 0.4;
        let r = row(&s, 8.0, 300.0, &wave(310.0, 1.0));
        for p in r.windows(2) {
            assert!((p[0].x + p[0].w - p[1].x).abs() < 0.01);
        }
    }

    #[test]
    fn springs_settle_even_after_a_long_pause() {
        for speed in [12.0, 26.0, 60.0] {
            let mut s = Spring::new(0.0, speed, 0.8);
            s.to = 1.0;
            for _ in 0..240 {
                s.step(0.05, 0.001);
                assert!(s.x.is_finite() && s.x.abs() < 2.0);
            }
            assert!(!s.moving());
        }
    }
}

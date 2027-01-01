//! Small signs, drawn with lines. `x` and `y` are always the middle.

use crate::paint::{Canvas, Rect};
use crate::theme::*;
use crate::today::Sky;
use tiny_skia::Color;

pub fn play(c: &mut Canvas, x: f32, y: f32, u: f32, ink: Color) {
    let points = [(x - 4.5 * u, y - 6.5 * u), (x + 7.0 * u, y), (x - 4.5 * u, y + 6.5 * u)];
    c.polygon(&points, ink);
    c.line(&[points[0], points[1], points[2], points[0]], 1.6 * u, ink);
}

pub fn pause(c: &mut Canvas, x: f32, y: f32, u: f32, ink: Color) {
    for side in [-1.0, 1.0] {
        c.fill(Rect::new(x + side * 4.0 * u - 1.9 * u, y - 7.0 * u, 3.8 * u, 14.0 * u), 1.4 * u, ink);
    }
}

/// `way`: 1 for the next track, -1 for the one before.
pub fn skip(c: &mut Canvas, x: f32, y: f32, way: f32, ink: Color) {
    for from in [-6.5, 0.0] {
        c.polygon(&[(x + way * from, y - 5.5), (x + way * (from + 6.5), y), (x + way * from, y + 5.5)], ink);
    }
    c.line(&[(x + way * 7.6, y - 5.0), (x + way * 7.6, y + 5.0)], 1.8, ink);
}

pub fn note(c: &mut Canvas, x: f32, y: f32, u: f32, ink: Color) {
    c.line(&[(x - 2.6 * u, y + 4.6 * u), (x - 2.6 * u, y - 5.0 * u), (x + 5.0 * u, y - 6.6 * u), (x + 5.0 * u, y + 3.0 * u)], 1.6 * u, ink);
    c.dot(x - 4.4 * u, y + 4.8 * u, 2.2 * u, ink);
    c.dot(x + 3.2 * u, y + 3.2 * u, 2.2 * u, ink);
}

pub fn house(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.line(&[(x - 6.5, y), (x, y - 6.0), (x + 6.5, y)], 1.5, ink);
    c.line(&[(x - 4.6, y - 1.0), (x - 4.6, y + 5.6), (x + 4.6, y + 5.6), (x + 4.6, y - 1.0)], 1.5, ink);
}

pub fn bell(c: &mut Canvas, x: f32, y: f32, off: bool, ink: Color) {
    let mut line = vec![(x - 5.8, y + 3.6), (x - 4.4, y + 1.4), (x - 4.2, y - 1.6)];
    line.extend((0..=8).map(|i| {
        let a = (180.0 + i as f32 * 22.5).to_radians();
        (x + 4.2 * a.cos(), y - 1.8 + 4.2 * a.sin())
    }));
    line.extend([(x + 4.2, y - 1.6), (x + 4.4, y + 1.4), (x + 5.8, y + 3.6), (x - 5.8, y + 3.6)]);
    c.line(&line, 1.4, ink);
    c.line(&[(x - 1.4, y + 6.0), (x + 1.4, y + 6.0)], 1.5, ink);
    if off {
        c.line(&[(x - 6.4, y - 6.4), (x + 6.4, y + 6.4)], 1.5, ink);
    }
}

pub fn clipboard(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.outline(Rect::new(x - 5.0, y - 5.2, 10.0, 11.6), 2.2, 1.4, ink);
    c.fill(Rect::new(x - 2.6, y - 7.0, 5.2, 3.4), 1.4, ink);
    c.line(&[(x - 2.2, y + 0.2), (x + 2.2, y + 0.2)], 1.3, ink);
    c.line(&[(x - 2.2, y + 3.0), (x + 1.0, y + 3.0)], 1.3, ink);
}

/// The phone as the icon of an app.
pub fn handset(c: &mut Canvas, r: Rect, ink: Color) {
    let u = r.w / 42.0;
    c.outline(Rect::new(r.cx() - 7.5 * u, r.cy() - 12.5 * u, 15.0 * u, 25.0 * u), 4.0 * u, 2.2 * u, ink);
    c.line(&[(r.cx() - 2.4 * u, r.cy() + 8.0 * u), (r.cx() + 2.4 * u, r.cy() + 8.0 * u)], 2.0 * u, ink);
}

/// Somebody wrote.
pub fn message(c: &mut Canvas, x: f32, y: f32, u: f32, ink: Color) {
    c.outline(Rect::new(x - 8.0 * u, y - 7.5 * u, 16.0 * u, 12.0 * u), 2.6 * u, 1.5 * u, ink);
    c.line(&[(x - 4.0 * u, y + 4.5 * u), (x - 4.0 * u, y + 8.0 * u), (x, y + 4.5 * u)], 1.5 * u, ink);
}

pub fn phone(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.outline(Rect::new(x - 4.2, y - 7.2, 8.4, 14.4), 2.2, 1.5, ink);
    c.line(&[(x - 1.2, y + 4.4), (x + 1.2, y + 4.4)], 1.4, ink);
}

/// Something that goes out of here.
pub fn send(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.line(&[(x, y + 2.6), (x, y - 7.0)], 1.5, ink);
    c.line(&[(x - 3.6, y - 3.6), (x, y - 7.2), (x + 3.6, y - 3.6)], 1.5, ink);
    c.line(&[(x - 7.0, y + 1.6), (x - 7.0, y + 6.4), (x + 7.0, y + 6.4), (x + 7.0, y + 1.6)], 1.5, ink);
}

pub fn screen(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.outline(Rect::new(x - 8.0, y - 7.0, 16.0, 11.0), 2.2, 1.5, ink);
    c.line(&[(x - 3.4, y + 7.0), (x + 3.4, y + 7.0)], 1.5, ink);
}

/// Something that is laid down, for the shelf.
pub fn shelf(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.line(&[(x - 6.0, y + 1.4), (x - 6.0, y + 5.6), (x + 6.0, y + 5.6), (x + 6.0, y + 1.4)], 1.5, ink);
    c.line(&[(x, y - 6.4), (x, y + 1.8)], 1.5, ink);
    c.line(&[(x - 3.2, y - 1.2), (x, y + 2.0), (x + 3.2, y - 1.2)], 1.5, ink);
}

pub fn folder(c: &mut Canvas, x: f32, y: f32, u: f32, ink: Color) {
    let at = |dx: f32, dy: f32| (x + dx * u, y + dy * u);
    c.line(&[at(-9.0, 7.0), at(-9.0, -7.0), at(-2.5, -7.0), at(0.0, -4.0), at(9.0, -4.0), at(9.0, 7.0), at(-9.0, 7.0)], 1.8 * u, ink);
}

/// The folder with what you have downloaded.
pub fn downloads(c: &mut Canvas, r: Rect, ink: Color) {
    let u = r.w / 40.0;
    let at = |dx: f32, dy: f32| (r.cx() + dx * u, r.cy() + dy * u);
    c.line(&[at(0.0, -10.0), at(0.0, 3.5)], 2.2 * u, ink);
    c.line(&[at(-5.0, -1.5), at(0.0, 3.5), at(5.0, -1.5)], 2.2 * u, ink);
    c.line(&[at(-9.5, 3.0), at(-9.5, 9.0), at(9.5, 9.0), at(9.5, 3.0)], 2.2 * u, ink);
}

/// Many lines that become one, for LwkGet.
pub fn fetch(c: &mut Canvas, r: Rect, ink: Color) {
    let u = r.w / 40.0;
    let at = |dx: f32, dy: f32| (r.cx() + dx * u, r.cy() + dy * u);
    for side in [-1.0, 1.0] {
        c.line(&[at(8.5 * side, -10.0), at(8.5 * side, -6.5), at(0.0, -0.5)], 2.0 * u, ink);
    }
    c.line(&[at(0.0, -10.5), at(0.0, 5.0)], 2.2 * u, ink);
    c.line(&[at(-4.6, 0.9), at(0.0, 5.5), at(4.6, 0.9)], 2.2 * u, ink);
    c.line(&[at(-9.0, 10.0), at(9.0, 10.0)], 2.2 * u, ink);
}

/// Two arrows that run after each other, for LwkTurn.
pub fn turn(c: &mut Canvas, r: Rect, ink: Color) {
    let u = r.w / 40.0;
    for side in [1.0, -1.0] {
        let at = |dx: f32, dy: f32| (r.cx() + dx * side * u, r.cy() + dy * side * u);
        let bow: Vec<(f32, f32)> =
            (0..=12).map(|i| (195.0 + i as f32 * 11.5_f32).to_radians()).map(|a| at(9.5 * a.cos(), 9.5 * a.sin())).collect();
        c.line(&bow, 2.2 * u, ink);
        c.line(&[at(9.6, -10.5), at(9.2, -4.2), at(3.0, -4.6)], 2.2 * u, ink);
    }
}

/// A controller, for LwkPlay.
pub fn games(c: &mut Canvas, r: Rect, ink: Color, signs: Color) {
    let u = r.w / 40.0;
    let at = |dx: f32, dy: f32| (r.cx() + dx * u, r.cy() + dy * u);
    let half =
        [(0.0, -6.5), (6.5, -6.5), (9.0, -5.4), (10.6, -2.8), (12.2, 5.0), (11.6, 7.6), (9.4, 8.2), (7.6, 7.0), (4.6, 3.2), (0.0, 3.2)];
    let round: Vec<(f32, f32)> = half.iter().map(|p| at(p.0, p.1)).chain(half.iter().rev().map(|p| at(-p.0, p.1))).collect();
    c.line(&round, 2.2 * u, ink);
    c.line(&[at(-5.6, -3.9), at(-5.6, 0.5)], 1.9 * u, signs);
    c.line(&[at(-7.8, -1.7), at(-3.4, -1.7)], 1.9 * u, signs);
    c.dot(at(4.4, -0.3).0, at(4.4, -0.3).1, 1.4 * u, signs);
    c.dot(at(6.9, -3.0).0, at(6.9, -3.0).1, 1.4 * u, signs);
}

/// A sheet with a signature on it, for LwkPaper.
pub fn paper(c: &mut Canvas, r: Rect, ink: Color, pen: Color) {
    let u = r.w / 40.0;
    let at = |dx: f32, dy: f32| (r.cx() + dx * u, r.cy() + dy * u);
    c.line(
        &[at(2.0, -11.5), at(-8.5, -11.5), at(-8.5, 11.5), at(8.5, 11.5), at(8.5, -5.0), at(2.0, -11.5), at(2.0, -5.0), at(8.5, -5.0)],
        2.2 * u,
        ink,
    );
    c.line(&[at(-4.5, 5.5), at(-2.6, 1.0), at(-0.8, 0.2), at(-0.6, 4.6), at(1.4, 2.4), at(2.0, 4.8), at(4.5, 4.4)], 1.9 * u, pen);
}

/// What LwkExplorer looks like: a fast folder.
pub fn files(c: &mut Canvas, r: Rect, ink: Color) {
    let u = r.w / 40.0;
    let at = |dx: f32, dy: f32| (r.cx() + dx * u, r.cy() + dy * u);
    c.line(&[at(-11.0, 9.0), at(-11.0, -9.0), at(-3.5, -9.0), at(-0.8, -5.8), at(11.0, -5.8), at(11.0, 9.0), at(-11.0, 9.0)], 2.2 * u, ink);
    c.line(&[at(1.6, -3.0), at(-2.6, 2.2), at(2.6, 1.4), at(-1.6, 6.6)], 2.0 * u, ink);
}

/// What LwkSettings looks like.
pub fn sliders(c: &mut Canvas, r: Rect, ink: Color) {
    let u = r.w / 40.0;
    for (row, at) in [(-7.0, 4.0), (0.0, -4.5), (7.0, 2.0)] {
        let y = r.cy() + row * u;
        c.line(&[(r.cx() - 10.0 * u, y), (r.cx() + 10.0 * u, y)], 2.2 * u, ink);
        c.dot(r.cx() + at * u, y, 3.4 * u, ink);
    }
}

/// What LwkStore looks like.
pub fn bag(c: &mut Canvas, r: Rect, ink: Color) {
    let u = r.w / 40.0;
    let at = |dx: f32, dy: f32| (r.cx() + dx * u, r.cy() + dy * u);
    c.line(&[at(-8.5, -4.0), at(8.5, -4.0), at(9.6, 10.0), at(-9.6, 10.0), at(-8.5, -4.0)], 2.2 * u, ink);
    c.line(&[at(-4.2, -0.5), at(-4.2, -6.5), at(-2.6, -9.6), at(2.6, -9.6), at(4.2, -6.5), at(4.2, -0.5)], 2.2 * u, ink);
}

/// A key, for LwkVault.
pub fn key(c: &mut Canvas, r: Rect, ink: Color) {
    let u = r.w / 40.0;
    let at = |dx: f32, dy: f32| (r.cx() + dx * u, r.cy() + dy * u);
    let (x, y) = at(-5.0, 5.0);
    c.ring(x, y, 5.4 * u, 2.4 * u, ink);
    c.line(&[at(-1.0, 1.0), at(9.5, -9.5)], 2.4 * u, ink);
    c.line(&[at(5.0, -5.0), at(8.6, -1.4)], 2.4 * u, ink);
    c.line(&[at(9.0, -9.0), at(11.4, -6.6)], 2.4 * u, ink);
}

pub fn scissors(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.ring(x - 3.4, y + 4.0, 2.0, 1.4, ink);
    c.ring(x + 3.4, y + 4.0, 2.0, 1.4, ink);
    c.line(&[(x - 2.4, y + 2.2), (x + 3.2, y - 6.0)], 1.4, ink);
    c.line(&[(x + 2.4, y + 2.2), (x - 3.2, y - 6.0)], 1.4, ink);
}

pub fn calendar(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.outline(Rect::new(x - 6.0, y - 5.0, 12.0, 11.0), 2.4, 1.4, ink);
    c.line(&[(x - 5.6, y - 1.6), (x + 5.6, y - 1.6)], 1.4, ink);
    for side in [-3.0, 3.0] {
        c.line(&[(x + side, y - 6.8), (x + side, y - 4.4)], 1.4, ink);
    }
}

pub fn clock(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.ring(x, y, 6.2, 1.4, ink);
    c.line(&[(x, y - 3.4), (x, y), (x + 2.6, y + 1.4)], 1.4, ink);
}

/// Three sliders: the switches.
pub fn gear(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    for (row, at) in [(-4.4, 2.4), (0.0, -2.6), (4.4, 1.0)] {
        c.line(&[(x - 6.0, y + row), (x + 6.0, y + row)], 1.3, ink);
        c.dot(x + at, y + row, 2.0, ink);
    }
}

pub fn blue(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.line(&[(x - 3.8, y - 3.6), (x + 3.6, y + 3.6), (x, y + 7.2), (x, y - 7.2), (x + 3.6, y - 3.6), (x - 3.8, y + 3.6)], 1.5, ink);
}

/// A controller: two grips, a cross and two buttons.
pub fn pad(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    let side = |way: f32| {
        [(0.0, -4.6), (4.6, -5.0), (7.4, -3.0), (8.8, 3.2), (7.6, 5.6), (5.4, 5.0), (3.2, 2.0), (0.0, 2.0)]
            .map(|(dx, dy)| (x + dx * way, y + dy))
    };
    let all: Vec<(f32, f32)> = side(1.0).into_iter().chain(side(-1.0).into_iter().rev()).collect();
    c.line(&all, 1.5, ink);
    c.line(&[(x - 5.8, y - 1.6), (x - 2.4, y - 1.6)], 1.3, ink);
    c.line(&[(x - 4.1, y - 3.3), (x - 4.1, y + 0.1)], 1.3, ink);
    c.dot(x + 3.0, y - 0.8, 1.0, ink);
    c.dot(x + 5.4, y - 2.4, 1.0, ink);
}

pub fn lock(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.fill(Rect::new(x - 3.6, y - 0.6, 7.2, 5.4), 1.4, ink);
    c.arc((x, y - 1.4), 2.3, 180.0, 360.0, 1.3, ink);
}

pub fn microphone(c: &mut Canvas, x: f32, y: f32, off: bool, ink: Color) {
    c.fill(Rect::new(x - 2.4, y - 7.0, 4.8, 8.6), 2.4, ink);
    c.arc((x, y - 0.8), 4.8, 0.0, 180.0, 1.5, ink);
    c.line(&[(x, y + 4.0), (x, y + 6.6)], 1.5, ink);
    if off {
        c.line(&[(x - 6.6, y - 6.6), (x + 6.6, y + 6.6)], 1.6, ink);
    }
}

pub fn screens(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.outline(Rect::new(x - 9.0, y - 7.0, 12.0, 9.0), 2.0, 1.5, ink);
    c.fill(Rect::new(x - 1.0, y - 2.0, 10.0, 8.0), 2.0, ink);
}

/// A recording that runs: a click stops it.
pub fn stop(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.fill(Rect::new(x - 3.6, y - 3.6, 7.2, 7.2), 1.8, ink);
}

pub fn camera(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.fill(Rect::new(x - 7.0, y - 4.4, 9.4, 8.8), 2.2, ink);
    c.polygon(&[(x + 3.4, y - 1.0), (x + 7.0, y - 3.6), (x + 7.0, y + 3.6), (x + 3.4, y + 1.0)], ink);
}

pub fn cloud(c: &mut Canvas, x: f32, y: f32, u: f32, ink: Color) {
    c.dot(x - 3.6 * u, y + 0.8 * u, 3.0 * u, ink);
    c.dot(x + 0.4 * u, y - 1.6 * u, 4.2 * u, ink);
    c.dot(x + 4.4 * u, y + 1.0 * u, 2.8 * u, ink);
    c.fill(Rect::new(x - 3.6 * u, y - 0.4 * u, 8.0 * u, 4.2 * u), 1.0 * u, ink);
}

/// The sky. `u` is its size, 1 for small letters.
pub fn sky(c: &mut Canvas, x: f32, y: f32, u: f32, sky: Sky, day: bool) {
    let (gold, cream) = (rgb(GOLD, 1.0), rgb(CREAM, 1.0));
    let light = |c: &mut Canvas, x: f32, y: f32, u: f32| {
        if !day {
            return c.moon(x, y, 5.6 * u, rgb(AMBER, 1.0));
        }
        c.dot(x, y, 3.7 * u, gold);
        for k in 0..8 {
            let (sin, cos) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            c.line(&[(x + 5.4 * u * cos, y + 5.4 * u * sin), (x + 7.2 * u * cos, y + 7.2 * u * sin)], 1.3 * u, gold);
        }
    };
    let drops = |c: &mut Canvas, slope: f32| {
        for i in [-3.0, 0.4, 3.8] {
            c.line(&[(x + i * u, y + 4.8 * u), (x + (i - slope) * u, y + 7.6 * u)], 1.3 * u, gold);
        }
    };
    match sky {
        Sky::Clear => light(c, x, y, u),
        Sky::Some => {
            light(c, x + 3.4 * u, y - 2.8 * u, 0.78 * u);
            cloud(c, x - 1.0 * u, y + 2.0 * u, 0.9 * u, cream);
        }
        Sky::Cloudy => cloud(c, x, y, 1.15 * u, cream),
        Sky::Fog => {
            for (i, wide) in [(-4.0, 5.0), (0.0, 7.0), (4.0, 5.0)] {
                c.line(&[(x - wide * u, y + i * u), (x + wide * u, y + i * u)], 1.6 * u, cream);
            }
        }
        Sky::Rain => {
            cloud(c, x, y - 1.6 * u, u, cream);
            drops(c, 1.2);
        }
        Sky::Snow => {
            cloud(c, x, y - 1.6 * u, u, cream);
            for i in [-3.2, 0.4, 4.0] {
                c.dot(x + i * u, y + 5.8 * u, 1.1 * u, gold);
            }
        }
        Sky::Storm => {
            cloud(c, x, y - 1.6 * u, u, cream);
            c.line(
                &[(x + 1.4 * u, y + 1.6 * u), (x - 1.0 * u, y + 4.8 * u), (x + 1.4 * u, y + 4.8 * u), (x - 0.8 * u, y + 8.0 * u)],
                1.5 * u,
                gold,
            );
        }
    }
}

pub fn sun(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.ring(x, y, 3.8, 1.7, ink);
    for k in 0..8 {
        let (sin, cos) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        c.line(&[(x + 6.6 * cos, y + 6.6 * sin), (x + 8.2 * cos, y + 8.2 * sin)], 1.5, ink);
    }
}

pub fn cross(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.line(&[(x - 3.4, y - 3.4), (x + 3.4, y + 3.4)], 1.5, ink);
    c.line(&[(x + 3.4, y - 3.4), (x - 3.4, y + 3.4)], 1.5, ink);
}

pub fn tick(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.line(&[(x - 4.4, y + 0.2), (x - 1.2, y + 3.4), (x + 4.6, y - 3.4)], 1.7, ink);
}

/// `way`: 1 points right, -1 left.
pub fn arrow(c: &mut Canvas, x: f32, y: f32, way: f32, ink: Color) {
    c.line(&[(x - 1.8 * way, y - 4.0), (x + 2.2 * way, y), (x - 1.8 * way, y + 4.0)], 1.6, ink);
}

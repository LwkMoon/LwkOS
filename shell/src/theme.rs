//! Gold Moon, the look of LwkDock. Another color can be picked, and all of it turns.

use crate::tint;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use tiny_skia::Color;

const NONE: u32 = u32::MAX;
/// What was picked, or none for the gold below.
static ACCENT: AtomicU32 = AtomicU32::new(NONE);
/// What each shade became. Turning one takes a moment, and there are only a few.
static TURNED: Mutex<Option<HashMap<u32, u32>>> = Mutex::new(None);

pub const GOLD: u32 = 0xE9A23D;
pub const AMBER: u32 = 0xF4C877;
pub const CREAM: u32 = 0xFFE3B0;
/// Gold where no light falls on it.
pub const DEEP: u32 = 0xD68E30;
pub const PAGE: u32 = 0x0B0A09;
pub const TILE: u32 = 0x1B1916;
pub const LINE: u32 = 0x2C2720;
/// Only for warnings.
pub const RED: u32 = 0xFF6B57;
pub const DIM: u32 = 0x9C9CA3;
pub const ON_ACCENT: u32 = 0x241A0B;

fn parts(hex: u32) -> [u8; 3] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

/// From now on everything is drawn with this one. Says whether that is new.
pub fn pick(accent: &str) -> bool {
    let to = tint::read(accent).map_or(NONE, |[r, g, b]| u32::from_be_bytes([0, r, g, b]));
    let new = ACCENT.swap(to, Ordering::Relaxed) != to;
    if new {
        *TURNED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
    new
}

/// One of the colors above, as it looks with what was picked.
pub fn turned(hex: u32) -> [u8; 3] {
    let accent = ACCENT.load(Ordering::Relaxed);
    if accent == NONE {
        return parts(hex);
    }
    let mut all = TURNED.lock().unwrap_or_else(PoisonError::into_inner);
    let now = *all.get_or_insert_default().entry(hex).or_insert_with(|| {
        let [r, g, b] = tint::turn(parts(hex), parts(accent));
        u32::from_be_bytes([0, r, g, b])
    });
    parts(now)
}

/// The dark inside of the glass. With a color of your own it takes on a little of it.
pub fn inside_glass(accent: [u8; 3], moon: bool) -> [u8; 3] {
    let page = PAGE.to_be_bytes();
    let some = if moon { 0.0 } else { 0.09 };
    std::array::from_fn(|i| (f32::from(page[i + 1]) * (1.0 - some) + f32::from(accent[i]) * some).round() as u8)
}

pub fn rgb(hex: u32, a: f32) -> Color {
    let [r, g, b] = turned(hex).map(|v| v as f32 / 255.0);
    Color::from_rgba(r, g, b, a.clamp(0.0, 1.0)).unwrap_or(Color::BLACK)
}

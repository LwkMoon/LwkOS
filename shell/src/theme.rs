//! Gold Moon, the look of LwkDock.

use tiny_skia::Color;

pub fn rgb(hex: u32, a: f32) -> Color {
    let part = |shift: u32| ((hex >> shift) & 255) as f32 / 255.0;
    Color::from_rgba(part(16), part(8), part(0), a.clamp(0.0, 1.0)).unwrap_or(Color::BLACK)
}

pub const GOLD: u32 = 0xE9A23D;
pub const AMBER: u32 = 0xF4C877;
pub const CREAM: u32 = 0xFFE3B0;
pub const PAGE: u32 = 0x0B0A09;
pub const TILE: u32 = 0x1B1916;
pub const LINE: u32 = 0x2C2720;
/// Only for warnings.
pub const RED: u32 = 0xFF6B57;
pub const DIM: u32 = 0x9C9CA3;
pub const ON_ACCENT: u32 = 0x241A0B;

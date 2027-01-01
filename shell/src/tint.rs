//! Gold Moon in another color. Every shade of gold is turned the same way, so
//! light stays light, dark stays dark and words stay readable. All apps of
//! LwkOS share this file.

#![allow(dead_code)]

use std::path::PathBuf;
use std::{env, fs};

pub type Ink = [u8; 3];

/// The gold of LwkOS, which all its shades are measured against.
const GOLD: Ink = [0xE9, 0xA2, 0x3D];

/// Lightness, strength and direction of a color, as eyes see them (OKLCH).
fn seen(c: Ink) -> [f32; 3] {
    let [r, g, b] = c.map(|v| {
        let v = v as f32 / 255.0;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let x = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let y = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, x.hypot(y), y.atan2(x)]
}

/// Back to red, green and blue, which can lie outside of what a screen shows.
fn mixed([light, strong, way]: [f32; 3]) -> [f32; 3] {
    let (x, y) = (strong * way.cos(), strong * way.sin());
    let l = (light + 0.396_337_78 * x + 0.215_803_76 * y).powi(3);
    let m = (light - 0.105_561_346 * x - 0.063_854_17 * y).powi(3);
    let s = (light - 0.089_484_18 * x - 1.291_485_5 * y).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// The nearest color a screen can show: as light as asked, and less strong if need be.
fn shown([light, strong, way]: [f32; 3]) -> Ink {
    let fits = |c: [f32; 3]| c.iter().all(|v| (-0.002..=1.002).contains(v));
    let (mut low, mut high) = (0.0, strong);
    if fits(mixed([light, strong, way])) {
        low = strong;
    } else {
        for _ in 0..12 {
            let half = (low + high) / 2.0;
            if fits(mixed([light, half, way])) { low = half } else { high = half }
        }
    }
    mixed([light, low, way]).map(|v| {
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round() as u8
    })
}

/// A color on which black words can be read, and which can be read on black.
pub fn fit(accent: Ink) -> Ink {
    let [light, strong, way] = seen(accent);
    shown([light.clamp(0.64, 0.88), strong, way])
}

/// One color of LwkOS when `accent` is picked. What is no shade of gold stays.
pub fn turn(c: Ink, accent: Ink) -> Ink {
    let [light, strong, way] = seen(c);
    if strong < 0.003 || !(0.75..=2.0).contains(&way) {
        return c;
    }
    let (gold, to) = (seen(GOLD), seen(fit(accent)));
    let lit = if light >= gold[0] { to[0] + (1.0 - to[0]) * (light - gold[0]) / (1.0 - gold[0]) } else { light * to[0] / gold[0] };
    // The blacks stay as black as they are.
    let much = ((light - 0.35) / 0.25).clamp(0.0, 1.0);
    shown([light + (lit - light) * much, strong * (to[1] / gold[1]).min(1.5), to[2] + way - gold[2]])
}

/// `#e9a23d`, with or without the sign.
pub fn read(text: &str) -> Option<Ink> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

pub fn hex(c: Ink) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// The color that was picked in the settings. None is the gold LwkOS comes with.
pub fn chosen() -> Option<Ink> {
    let home = || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config");
    let dir = env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map_or_else(home, PathBuf::from);
    told(&fs::read_to_string(dir.join("lwkos/settings.json")).ok()?)
}

fn told(file: &str) -> Option<Ink> {
    let rest = file.split_once("\"accent\"")?.1.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    read(rest.split('"').next()?)
}

/// A page, a style or a theme with its colors turned: `#e9a23d` and `rgba(233, 162, 61, .2)`.
pub fn dress(text: &str, accent: Ink) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['#', '(']) {
        let (before, after) = rest.split_at(at + 1);
        out.push_str(before);
        rest = after;
        let bytes = rest.as_bytes();
        if before.ends_with('#') {
            let long = bytes.iter().take_while(|b| b.is_ascii_hexdigit()).count();
            if let Some(c) = (long == 6).then(|| read(&rest[..6])).flatten() {
                out.push_str(&hex(turn(c, accent)));
                rest = &rest[6..];
            }
        } else if before.ends_with("rgb(") || before.ends_with("rgba(") {
            let end = rest.find(')').unwrap_or(0);
            let mut words = rest[..end].splitn(4, ',');
            let mut part = || words.next()?.trim().parse::<u8>().ok();
            if let (Some(r), Some(g), Some(b)) = (part(), part(), part()) {
                let [r, g, b] = turn([r, g, b], accent);
                out.push_str(&format!("{r}, {g}, {b}"));
                if let Some(a) = words.next() {
                    out.push(',');
                    out.push_str(a);
                }
                rest = &rest[end..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLUE: Ink = [0x6F, 0xA8, 0xFF];

    fn near(a: Ink, b: Ink, far: i32) -> bool {
        a.iter().zip(b).all(|(a, b)| (*a as i32 - b as i32).abs() <= far)
    }

    #[test]
    fn gold_stays_gold() {
        for c in ["e9a23d", "f4c877", "ffe3b0", "0b0a09", "1b1916", "2c2720", "ff6b57", "9c9ca3", "241a0b", "3a3226"] {
            let c = read(c).unwrap();
            assert!(near(turn(c, GOLD), c, 1), "{} became {}", hex(c), hex(turn(c, GOLD)));
        }
    }

    #[test]
    fn everything_turns_with_it() {
        assert!(near(turn(GOLD, BLUE), BLUE, 2));
        let [r, _, b] = turn([0xF4, 0xC8, 0x77], BLUE);
        assert!(b > r);
        // Black stays black, white stays white, and warnings stay red.
        let [r, g, b] = turn([0x0B, 0x0A, 0x09], BLUE);
        assert!(r.max(g).max(b) < 16);
        for c in [[0xFF, 0x6B, 0x57], [255, 255, 255], [0x9C, 0x9C, 0xA3], [0, 0, 0], [0xFF, 0x8D, 0x8D]] {
            assert_eq!(turn(c, BLUE), c);
        }
        // Lighter shades are still lighter, whatever is picked.
        for accent in [BLUE, [0xE5, 0x48, 0x4D], [0xC9, 0xCD, 0xD6], [0, 0, 0], [255, 255, 255], [0, 255, 0]] {
            let light = |c: &str| seen(turn(read(c).unwrap(), accent))[0];
            let all = ["0b0a09", "1b1916", "2c2720", "9a6a24", "e9a23d", "f4c877", "ffe3b0"].map(light);
            assert!(all.windows(2).all(|w| w[0] < w[1] + 0.001), "{accent:?} {all:?}");
            assert!(all[4] > 0.6);
        }
    }

    #[test]
    fn pages_in_another_color() {
        let blue = hex(turn(GOLD, BLUE));
        let [r, g, b] = turn(GOLD, BLUE);
        let css =
            ":root { --gold: #e9a23d; --red: #ff6b57 } a { background: rgba(233, 162, 61, .16); width: calc(2px + 1px); color: #fff }";
        let want = format!(
            ":root {{ --gold: #{blue}; --red: #ff6b57 }} a {{ background: rgba({r}, {g}, {b}, .16); width: calc(2px + 1px); color: #fff }}"
        );
        assert_eq!(dress(css, BLUE), want);
        let js = "ctx.fillStyle = `rgba(${x}, 2, 3)`; $('#ask'); f('#e9a23dff'); 'ü#'";
        assert_eq!(dress(js, BLUE), js);
    }

    #[test]
    fn what_was_picked() {
        assert_eq!(told(r##"{ "glass": "bend", "accent": "#6fa8ff", "x": 1 }"##), Some(BLUE));
        assert!([r#"{ "accent": "" }"#, r#"{ "accent": null }"#, "{}", r#"{"accent": "red"}"#].iter().all(|t| told(t).is_none()));
        assert!(read("#12345é").is_none() && read("e9a23d") == Some(GOLD));
    }
}

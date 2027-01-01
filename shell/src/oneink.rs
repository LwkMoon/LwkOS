//! Turns the icon of any app into one of LwkOS: its shape in gold with light
//! from above, and what is drawn on it in black. All of it stays, so nothing
//! looks cut off. The icons of the apps themselves stay as they are.

type Ink = [u8; 3];
/// Left, top, right and bottom of what is left, the last two outside of it.
pub type Spot = (usize, usize, usize, usize);

fn smooth(x: f32, from: f32, to: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
}

/// A plate is one color, or goes evenly from one at the top to one at the bottom.
fn plate(edge: &[(f32, [f32; 3])]) -> impl Fn(f32) -> [f32; 3] + use<> {
    let n = edge.len().max(1) as f32;
    let y0 = edge.iter().map(|e| e.0).sum::<f32>() / n;
    let wide = edge.iter().map(|e| (e.0 - y0).powi(2)).sum::<f32>().max(1.0);
    let mid = [0, 1, 2].map(|k| edge.iter().map(|e| e.1[k]).sum::<f32>() / n);
    let lean = [0, 1, 2].map(|k| edge.iter().map(|e| (e.0 - y0) * (e.1[k] - mid[k])).sum::<f32>() / wide);
    move |y| [0, 1, 2].map(|k| mid[k] + lean[k] * (y - y0))
}

/// `shades`: what is drawn on it, the darkest parts, the lower and the upper end. `data` is premultiplied.
pub fn paint(data: &mut [u8], width: usize, shades: [Ink; 4]) -> Option<Spot> {
    let height = data.len() / 4 / width.max(1);
    let cover: Vec<f32> = data.chunks_exact(4).map(|p| p[3] as f32 / 255.0).collect();
    let bare: Vec<[f32; 3]> =
        data.chunks_exact(4).map(|p| [0, 1, 2].map(|k| (p[k] as f32 * 255.0 / p[3].max(1) as f32).min(255.0))).collect();
    let (left, top, right, low) = bounds(&cover, width, 0.6)?;
    let rim = ((right - left) * 12 / 100).max(3);
    let solid: Vec<usize> = (0..cover.len()).filter(|i| cover[*i] > 0.6).collect();
    let outer = |i: usize| {
        let (x, y) = (i % width, i / width);
        x < left + rim || x + rim >= right || y < top + rim || y + rim >= low
    };
    let edge: Vec<(f32, [f32; 3])> = solid.iter().filter(|i| outer(**i)).map(|i| ((i / width) as f32, bare[*i])).collect();
    let behind = plate(&edge);
    let away = |i: usize| apart(bare[i], behind((i / width) as f32));
    let even = edge.iter().filter(|(y, c)| apart(*c, behind(*y)) < 60.0).count();
    let far = part(solid.iter().map(|i| away(*i)).collect(), 0.98);
    let filled = solid.len() as f32 / ((right - left) * (low - top)) as f32;

    let light = |i: usize| (0.299 * bare[i][0] + 0.587 * bare[i][1] + 0.114 * bare[i][2]) / 255.0;
    let (dark, bright) = (part(solid.iter().map(|i| light(*i)).collect(), 0.03), part(solid.iter().map(|i| light(*i)).collect(), 0.97));
    // How much is there, how light it is, and how much of it is black.
    let drawn: Vec<(f32, f32, f32)> = if filled > 0.74 && far > 60.0 && even * 10 > edge.len() * 7 {
        (0..cover.len()).map(|i| (cover[i], 1.0, smooth(away(i) / far, 0.28, 0.62))).collect()
    } else {
        (0..cover.len())
            .map(|i| {
                let tone =
                    if bright - dark > 0.1 { 0.35 + 0.65 * ((light(i) - dark) / (bright - dark).max(0.3)).clamp(0.0, 1.0) } else { 1.0 };
                // A thin gap where one color meets another, so the parts can be told apart.
                let (x, y) = (i % width, i / width);
                let mut step: f32 = 0.0;
                for s in [1, 2] {
                    for (a, b) in [((x.wrapping_sub(s), y), (x + s, y)), ((x, y.wrapping_sub(s)), (x, y + s))] {
                        if [a, b].iter().all(|(x, y)| *x < width && *y < height && cover[y * width + x] > 0.9) {
                            step = step.max(apart(bare[a.1 * width + a.0], bare[b.1 * width + b.0]));
                        }
                    }
                }
                (cover[i], tone, 0.9 * smooth(step, 60.0, 120.0))
            })
            .collect()
    };
    let here = bounds(&drawn.iter().map(|d| d.0).collect::<Vec<_>>(), width, 0.5)?;
    let [black, deep, lower, upper] = shades.map(|s| s.map(f32::from));
    for (i, p) in data.chunks_exact_mut(4).enumerate() {
        let down = (((i / width) as f32 - here.1 as f32) / (here.3 - here.1) as f32).clamp(0.0, 1.0);
        let (much, tone, dark) = drawn[i];
        for k in 0..3 {
            let full = upper[k] + (lower[k] - upper[k]) * down;
            let gold = deep[k] + (full - deep[k]) * tone;
            p[k] = ((gold + (black[k] - gold) * dark) * much) as u8;
        }
        p[3] = (much * 255.0).round() as u8;
    }
    Some(here)
}

fn bounds(cover: &[f32], width: usize, over: f32) -> Option<Spot> {
    let mut b = (usize::MAX, usize::MAX, 0, 0);
    for i in (0..cover.len()).filter(|i| cover[*i] > over) {
        let (x, y) = (i % width, i / width);
        b = (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1));
    }
    (b.0 < b.2).then_some(b)
}

/// The value that this share of all lies under.
fn part(mut all: Vec<f32>, share: f32) -> f32 {
    if all.is_empty() {
        return 0.0;
    }
    all.sort_by(f32::total_cmp);
    all[((all.len() - 1) as f32 * share) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADES: [Ink; 4] = [[20, 17, 13], [184, 116, 34], [233, 162, 61], [255, 227, 176]];

    type Plate = fn(usize) -> [u8; 4];

    /// 40 by 40: `sign` in the middle, `around` it, and nothing at the edge.
    fn icon(around: impl Fn(usize) -> [u8; 4], sign: [u8; 4]) -> Vec<u8> {
        (0..1600)
            .flat_map(|i| match (i % 40, i / 40) {
                (14..26, 14..26) => sign,
                (4..36, 4..36) => around(i / 40),
                _ => [0; 4],
            })
            .collect()
    }
    fn at(data: &[u8], x: usize, y: usize) -> [u8; 4] {
        data[(y * 40 + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn a_plate_is_gold_and_its_sign_black() {
        // White on blue, black on white, red on a blue that is as light, and a plate that goes from dark to light.
        let all: [(Plate, [u8; 4]); 4] = [
            (|_| [88, 101, 242, 255], [255; 4]),
            (|_| [255; 4], [0, 0, 0, 255]),
            (|_| [0, 90, 255, 255], [255, 30, 20, 255]),
            (|y| [0, 2 * y as u8, 5 * y as u8, 255], [255; 4]),
        ];
        for (plate, sign) in all {
            let mut data = icon(plate, sign);
            assert_eq!(paint(&mut data, 40, SHADES), Some((4, 4, 36, 36)));
            assert_eq!(at(&data, 20, 20), [20, 17, 13, 255]);
            let (up, down) = (at(&data, 8, 6), at(&data, 8, 34));
            assert!(up[3] == 255 && down[3] == 255 && up[2] > down[2] && down[0] >= 232, "{up:?} {down:?}");
            assert_eq!(at(&data, 1, 1), [0; 4]);
        }
    }

    #[test]
    fn a_sign_alone_stays_whole() {
        // A ring: nothing in the middle, half see-through at one place.
        let mut data = icon(|_| [250, 30, 78, 255], [0; 4]);
        data[(8 * 40 + 20) * 4..][..4].copy_from_slice(&[125, 15, 39, 128]);
        assert_eq!(paint(&mut data, 40, SHADES), Some((4, 4, 36, 36)));
        let [r, g, b, a] = at(&data, 8, 8);
        assert!(r > 240 && g > 200 && b > 140 && a == 255);
        let [r, .., a] = at(&data, 20, 8);
        assert!(a == 128 && r <= 128 && r > 110);
        assert!(paint(&mut [], 0, SHADES).is_none() && paint(&mut [0; 16], 2, SHADES).is_none());
    }

    #[test]
    fn parts_of_other_colors_get_a_gap() {
        // Four colors that meet in the middle.
        let mut data: Vec<u8> = (0..1600)
            .flat_map(|i| match (i % 40 < 20, i / 40 < 20) {
                (true, true) => [234, 67, 53, 255],
                (false, true) => [251, 188, 5, 255],
                (true, false) => [52, 168, 83, 255],
                _ => [66, 133, 244, 255],
            })
            .collect();
        paint(&mut data, 40, SHADES);
        assert!(at(&data, 10, 10)[0] > 150 && at(&data, 20, 10)[0] < 60 && at(&data, 10, 20)[0] < 60);
    }
}

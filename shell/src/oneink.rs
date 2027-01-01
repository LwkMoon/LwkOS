//! Turns the icon of any app into one like those of LwkOS: a gold line around
//! it and its sign in cream. All of it stays, so nothing looks cut off. The
//! icons of the apps themselves stay as they are.

type Ink = [u8; 3];
/// Left, top, right and bottom of what is there, the last two outside of it.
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

/// `data` is premultiplied.
pub fn paint(data: &mut [u8], width: usize, [gold, cream]: [Ink; 2]) -> Option<Spot> {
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
    // How much is there, and how much of that is cream.
    let drawn: Vec<(f32, f32)> = if filled > 0.74 && far > 60.0 && even * 10 > edge.len() * 7 {
        let (deep, line) = (depth(&cover, width), (right - left).min(low - top) as f32 * 0.079);
        (0..cover.len())
            .map(|i| {
                let (around, sign) = ((line - deep[i] + 0.5).clamp(0.0, 1.0), smooth(away(i) / far, 0.28, 0.62));
                (cover[i] * around.max(sign), sign * (1.0 - around))
            })
            .collect()
    } else {
        (0..cover.len())
            .map(|i| {
                let tone = if bright - dark > 0.1 { ((light(i) - dark) / (bright - dark).max(0.3)).clamp(0.0, 1.0) } else { 0.0 };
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
                (cover[i] * (1.0 - 0.9 * smooth(step, 60.0, 120.0)), tone)
            })
            .collect()
    };
    for (p, (much, light)) in data.chunks_exact_mut(4).zip(&drawn) {
        for k in 0..3 {
            p[k] = ((gold[k] as f32 + (cream[k] as f32 - gold[k] as f32) * light) * much) as u8;
        }
        p[3] = (much * 255.0).round() as u8;
    }
    Some((left, top, right, low))
}

/// How far each place is from where nothing is, the edge of the picture being nothing too.
fn depth(cover: &[f32], width: usize) -> Vec<f32> {
    const SLANT: f32 = std::f32::consts::SQRT_2;
    let height = cover.len() / width;
    let mut d: Vec<f32> = cover.iter().map(|c| if *c < 0.5 { 0.0 } else { f32::MAX }).collect();
    let mut pass = |order: &mut dyn Iterator<Item = usize>, way: isize| {
        for i in order {
            let (x, y) = ((i % width) as isize, (i / width) as isize);
            for (dx, dy, far) in [(-way, 0, 1.0), (0, -way, 1.0), (-way, -way, SLANT), (way, -way, SLANT)] {
                let (x, y) = (x + dx, y + dy);
                let there = (0..width as isize).contains(&x) && (0..height as isize).contains(&y);
                d[i] = d[i].min(far + if there { d[y as usize * width + x as usize] } else { 0.0 });
            }
        }
    };
    pass(&mut (0..cover.len()), 1);
    pass(&mut (0..cover.len()).rev(), -1);
    d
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

    const SHADES: [Ink; 2] = [[233, 162, 61], [255, 227, 176]];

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
    fn a_plate_becomes_a_line_and_its_sign_cream() {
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
            assert_eq!(at(&data, 20, 20), [255, 227, 176, 255]);
            assert!(at(&data, 4, 20) == [233, 162, 61, 255] && at(&data, 20, 35)[3] == 255 && at(&data, 10, 20)[3] == 0);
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
        assert_eq!([r, g, b, a], [233, 162, 61, 255]);
        let [r, .., a] = at(&data, 20, 8);
        assert!(a == 128 && (115..=118).contains(&r));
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
        assert!(at(&data, 10, 10)[3] == 255 && at(&data, 20, 10)[3] < 60 && at(&data, 10, 20)[3] < 60);
        assert!(at(&data, 30, 10)[2] > at(&data, 10, 10)[2], "the light ones are cream");
    }
}

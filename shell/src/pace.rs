//! How evenly pictures reach the screen, for the test drive.

#[derive(Clone, Debug, Default)]
pub struct Pace {
    /// Milliseconds between pictures.
    gaps: Vec<f32>,
    last: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub fps: f32,
    /// 99 of 100 pictures came within this time.
    pub slow_ms: f32,
    /// Share of pictures that came late.
    pub late: f32,
}

impl Pace {
    /// `time`: the clock of the window manager in milliseconds. It wraps.
    pub fn frame(&mut self, time: u32) {
        if let Some(last) = self.last.replace(time) {
            self.gaps.push(time.wrapping_sub(last) as f32);
        }
    }

    /// `period`: milliseconds between two pictures of the screen, if it is known.
    pub fn report(&self, period: Option<f32>) -> Option<Report> {
        if self.gaps.len() < 10 {
            return None;
        }
        let mut sorted = self.gaps.clone();
        sorted.sort_by(f32::total_cmp);
        let usual = period.unwrap_or(sorted[sorted.len() / 2]).max(1.0);
        let sum: f32 = sorted.iter().sum();
        Some(Report {
            fps: 1000.0 * sorted.len() as f32 / sum.max(1.0),
            slow_ms: sorted[(sorted.len() * 99 / 100).min(sorted.len() - 1)],
            late: sorted.iter().filter(|g| **g > usual * 1.5).count() as f32 / sorted.len() as f32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_pictures_are_never_late() {
        let mut p = Pace::default();
        (0..=100).for_each(|i| p.frame(i * 16));
        assert_eq!(p.report(None), Some(Report { fps: 62.5, slow_ms: 16.0, late: 0.0 }));
    }

    #[test]
    fn counts_late_ones_and_survives_the_wrap() {
        let mut p = Pace::default();
        let mut t = u32::MAX - 300;
        for i in 0..200 {
            p.frame(t);
            t = t.wrapping_add(if i % 20 == 19 { 48 } else { 16 });
        }
        let r = p.report(None).unwrap();
        assert!((r.late - 9.0 / 199.0).abs() < 0.001, "{r:?}");
        assert_eq!(r.slow_ms, 48.0);
        assert!(r.fps > 55.0 && r.fps < 60.0, "{r:?}");
    }

    #[test]
    fn too_few_say_nothing() {
        let mut p = Pace::default();
        (0..5).for_each(|i| p.frame(i * 16));
        assert_eq!(p.report(None), None);
    }

    #[test]
    fn late_is_what_misses_the_screen() {
        // Every other picture early, as on a screen that is not quite even.
        let mut p = Pace::default();
        let mut t = 0;
        for i in 0..100 {
            p.frame(t);
            t += if i % 2 == 0 { 11 } else { 20 };
        }
        assert_eq!(p.report(Some(16.7)).unwrap().late, 0.0);
        // Half as fast as the screen is always late.
        let mut p = Pace::default();
        (0..100).for_each(|i| p.frame(i * 33));
        assert_eq!(p.report(Some(16.7)).unwrap().late, 1.0);
    }
}

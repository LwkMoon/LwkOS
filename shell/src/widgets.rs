//! Cards that lie on the wallpaper, under all windows: the day and its
//! weather, a calendar, the music and the battery.

use crate::music::Track;
use crate::notch::{cover, month};
use crate::paint::{Canvas, Rect, Type};
use crate::signs;
use crate::theme::*;
use crate::today::Weather;
use crate::top::battery;
use chrono::{Datelike, Local};

pub const WIDTH: u32 = 292;
pub const HEIGHT: u32 = 606;
const EDGE: f32 = 8.0;
const GAP: f32 = 12.0;
const ROUND: f32 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Card {
    Day,
    Calendar,
    Music,
    Battery,
}

/// What a click on them does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Day,
    Calendar,
    Battery,
    Back,
    Play,
    Next,
}

pub struct Shown<'a> {
    pub font: &'a Type,
    pub time: &'a str,
    pub track: Option<&'a Track>,
    pub weather: Option<&'a Weather>,
    /// Percent, and whether it is charging.
    pub battery: Option<(u8, bool)>,
    /// The ones that are switched on.
    pub cards: Vec<Card>,
}

#[derive(Default)]
pub struct Widgets {
    spots: Vec<(Rect, Press)>,
    pub cursor: Option<(f32, f32)>,
}

fn height(card: Card, shown: &Shown) -> f32 {
    match card {
        Card::Day if shown.weather.is_some() => 184.0,
        Card::Day => 112.0,
        Card::Calendar => 212.0,
        Card::Music => 92.0,
        Card::Battery => 62.0,
    }
}

impl Widgets {
    /// Where they lie, from the top down. One without anything to show is left out.
    fn lay_out(shown: &Shown) -> Vec<(Card, Rect)> {
        let mut y = EDGE;
        let there = |card: &&Card| match card {
            Card::Music => shown.track.is_some(),
            Card::Battery => shown.battery.is_some(),
            _ => true,
        };
        let place = |card: &Card| {
            let r = Rect::new(EDGE, y, WIDTH as f32 - 2.0 * EDGE, height(*card, shown));
            y += r.h + GAP;
            (*card, r)
        };
        shown.cards.iter().filter(there).map(place).collect()
    }

    /// The part that takes the cursor.
    pub fn touch(shown: &Shown) -> Rect {
        let end = Self::lay_out(shown).last().map_or(0.0, |(_, r)| r.y + r.h);
        Rect::new(EDGE, 0.0, WIDTH as f32 - 2.0 * EDGE, end)
    }

    pub fn under(&self, x: f32, y: f32) -> Option<Press> {
        self.spots.iter().rev().find(|(r, _)| r.has(x, y)).map(|s| s.1)
    }

    pub fn draw(&mut self, shown: &Shown, scale: u32) -> Option<Canvas> {
        let mut c = Canvas::new(WIDTH, HEIGHT, scale)?;
        self.spots.clear();
        for (card, r) in Self::lay_out(shown) {
            c.fill(r, ROUND, rgb(PAGE, 0.66));
            c.outline(r.grow(-0.5), ROUND, 1.0, rgb(AMBER, 0.42));
            match card {
                Card::Day => self.day(&mut c, shown, r),
                Card::Calendar => self.calendar(&mut c, shown, r),
                Card::Music => self.music(&mut c, shown, r),
                Card::Battery => self.battery(&mut c, shown, r),
            }
        }
        Some(c)
    }

    fn day(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        self.spots.push((r, Press::Day));
        c.text(shown.font, shown.time, r.x + 18.0, r.y + 40.0, 46.0, rgb(CREAM, 1.0));
        c.text(shown.font, &Local::now().format("%A, %-d %B").to_string(), r.x + 20.0, r.y + 82.0, 14.0, rgb(AMBER, 1.0));
        let Some(w) = shown.weather else { return };
        let right = r.x + r.w - 18.0;
        let now = format!("{}\u{b0}", w.now);
        let wide = shown.font.width(&now, 26.0);
        c.text(shown.font, &now, right - wide, r.y + 40.0, 26.0, rgb(CREAM, 1.0));
        signs::sky(c, right - wide - 20.0, r.y + 40.0, 1.5, w.sky, w.day);
        c.fill(Rect::new(r.x + 18.0, r.y + 104.0, r.w - 36.0, 1.0), 0.0, rgb(AMBER, 0.24));
        let wide = (r.w - 24.0) / 5.0;
        for (i, part) in w.days.iter().take(5).enumerate() {
            let x = r.x + 12.0 + (i as f32 + 0.5) * wide;
            c.text_mid(shown.font, &part.when, x, r.y + 118.0, 11.0, rgb(DIM, 1.0));
            signs::sky(c, x, r.y + 140.0, 0.95, part.sky, part.day);
            c.text_mid(shown.font, &format!("{}\u{b0}  {}\u{b0}", part.high, part.low), x, r.y + 164.0, 11.0, rgb(CREAM, 0.9));
        }
    }

    fn calendar(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        self.spots.push((r, Press::Calendar));
        let today = Local::now().date_naive();
        let Some((first, days)) = month(today, 0) else { return };
        c.text(shown.font, &first.format("%B %Y").to_string(), r.x + 20.0, r.y + 21.0, 14.0, rgb(GOLD, 1.0));
        let wide = (r.w - 28.0) / 7.0;
        for (i, name) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].into_iter().enumerate() {
            c.text_mid(shown.font, name, r.x + 14.0 + (i as f32 + 0.5) * wide, r.y + 45.0, 11.0, rgb(DIM, 1.0));
        }
        for (i, day) in days.into_iter().enumerate() {
            let (x, y) = (r.x + 14.0 + ((i % 7) as f32 + 0.5) * wide, r.y + 67.0 + (i / 7) as f32 * 25.0);
            let ink = if day == today {
                c.dot(x, y, 11.5, rgb(GOLD, 1.0));
                rgb(ON_ACCENT, 1.0)
            } else if day.month() != first.month() {
                rgb(CREAM, 0.28)
            } else {
                rgb(CREAM, 0.95)
            };
            c.text_mid(shown.font, &day.day().to_string(), x, y, 12.0, ink);
        }
    }

    fn music(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let Some(track) = shown.track else { return };
        let art = Rect::new(r.x + 14.0, r.y + 14.0, 64.0, 64.0);
        cover(c, track, art, 12.0);
        c.outline(art.grow(-0.5), 12.0, 1.0, rgb(AMBER, 0.38));
        let (x, wide) = (art.x + art.w + 14.0, r.w - 64.0 - 44.0);
        c.text(shown.font, &shown.font.head(&track.title, 14.0, wide), x, r.y + 23.0, 14.0, rgb(CREAM, 1.0));
        let by = if track.artist.is_empty() { &track.app } else { &track.artist };
        c.text(shown.font, &shown.font.head(by, 12.0, wide), x, r.y + 41.0, 12.0, rgb(CREAM, 0.62));
        for (i, press) in [Press::Back, Press::Play, Press::Next].into_iter().enumerate() {
            let at = Rect::new(x - 7.0 + i as f32 * 40.0, r.y + 52.0, 32.0, 30.0);
            let hot = self.cursor.is_some_and(|(x, y)| at.has(x, y));
            if hot {
                c.fill(at, 10.0, rgb(GOLD, 0.2));
            }
            let ink = rgb(CREAM, if hot { 1.0 } else { 0.85 });
            match press {
                Press::Back => signs::skip(c, at.cx(), at.cy(), -1.0, ink),
                Press::Next => signs::skip(c, at.cx(), at.cy(), 1.0, ink),
                _ if track.playing => signs::pause(c, at.cx(), at.cy(), 0.85, ink),
                _ => signs::play(c, at.cx(), at.cy(), 0.85, ink),
            }
            self.spots.push((at, press));
        }
    }

    fn battery(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let Some((percent, charging)) = shown.battery else { return };
        self.spots.push((r, Press::Battery));
        let low = percent <= 20 && !charging;
        let ink = if low { rgb(RED, 1.0) } else { rgb(CREAM, 1.0) };
        battery(c, r.x + 20.0, r.cy(), percent, charging, ink);
        c.text(shown.font, &format!("{percent}%"), r.x + 54.0, r.cy(), 18.0, ink);
        let bar = Rect::new(r.x + 112.0, r.cy() - 3.0, r.w - 130.0, 6.0);
        c.fill(bar, 3.0, rgb(LINE, 1.0));
        let part = Rect { w: (bar.w * percent.min(100) as f32 / 100.0).max(6.0), ..bar };
        c.fill(part, 3.0, rgb(if low { RED } else { GOLD }, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::track;
    use crate::today::{Part, Sky};

    #[test]
    fn all_of_them_fit_and_answer() {
        let (font, song) = (Type::load(), track("a", "A long title ".repeat(9).as_str(), true));
        let part = Part { when: "Mon".into(), sky: Sky::Snow, day: true, high: -10, low: -20 };
        let weather =
            Weather { place: "A".into(), now: -12, feels: -20, sky: Sky::Fog, day: false, hours: Vec::new(), days: vec![part; 5] };
        let mut shown = Shown {
            font: &font,
            time: "12:34",
            track: Some(&song),
            weather: Some(&weather),
            battery: Some((100, true)),
            cards: vec![Card::Day, Card::Calendar, Card::Music, Card::Battery],
        };
        let mut w = Widgets::default();
        let touch = Widgets::touch(&shown);
        assert!(touch.h <= HEIGHT as f32 - EDGE);
        let c = w.draw(&shown, 1).unwrap();
        assert!((0..WIDTH).all(|x| c.map.pixel(x, HEIGHT - 1).unwrap().alpha() == 0));
        assert!(w.spots.iter().all(|(r, _)| r.x >= touch.x && r.x + r.w <= touch.x + touch.w && r.y + r.h <= touch.h));
        for press in [Press::Day, Press::Calendar, Press::Battery, Press::Back, Press::Play, Press::Next] {
            let r = w.spots.iter().find(|s| s.1 == press).unwrap().0;
            assert_eq!(w.under(r.cx(), r.cy()), Some(press));
        }
        // Without music and without a battery there is no hole.
        (shown.track, shown.battery) = (None, None);
        w.draw(&shown, 1).unwrap();
        assert_eq!(Widgets::lay_out(&shown).len(), 2);
        shown.cards.clear();
        assert_eq!(Widgets::touch(&shown).h, 0.0);
    }
}

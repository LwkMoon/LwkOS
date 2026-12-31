//! The menu bar: the moon and the app in front on the left, network, sound,
//! battery and time on the right. The middle stays free for LwkNotch.

use crate::paint::{Canvas, Rect, Type};
use crate::signs;
use crate::status::{Network, Status};
use crate::theme::*;
use crate::tray::Item;
use tiny_skia::Color;

pub const HEIGHT: f32 = 30.0;
/// Half of what is left for the notch.
pub const MIDDLE: f32 = 146.0;
/// The width of an icon of an app.
const TRAY: f32 = 27.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Moon,
    /// The icon of an app.
    Tray(usize),
    /// The arrow that opens the control centre.
    Center,
    /// Lights up while an app hears or sees.
    Watch,
    /// A recording runs. A click stops it.
    Film,
    Network,
    Sound,
    Battery,
    Clock,
}

/// What the bar shows.
pub struct Shown<'a> {
    pub app: &'a str,
    pub title: &'a str,
    pub status: &'a Status,
    pub percent: bool,
    pub clock: String,
    pub tray: &'a [Item],
    /// An app hears the microphone, or sees through the camera.
    pub watched: (bool, bool),
    /// How long a recording has been running.
    pub film: Option<String>,
    /// The control centre is open.
    pub open: bool,
}

#[derive(Default)]
pub struct Top {
    spots: Vec<(Spot, Rect)>,
    pub hover: Option<Spot>,
}

/// Where everything lies, from the right end on.
fn lay_out(font: &Type, shown: &Shown, width: f32) -> Vec<(Spot, Rect)> {
    let mut list = vec![(Spot::Moon, Rect::new(6.0, 0.0, 32.0, HEIGHT))];
    let mut x = width - 8.0;
    let mut add = |spot, w: f32| {
        x -= w.round();
        list.push((spot, Rect::new(x, 0.0, w.round(), HEIGHT)));
    };
    add(Spot::Clock, font.width(&shown.clock, 13.0) + 18.0);
    if let Some((percent, _)) = shown.status.battery {
        let text = if shown.percent { font.width(&format!("{percent}%"), 12.5) + 6.0 } else { 0.0 };
        add(Spot::Battery, 38.0 + text);
    }
    if shown.status.sound.is_some() {
        add(Spot::Sound, 32.0);
    }
    add(Spot::Network, 32.0);
    add(Spot::Center, 28.0);
    if shown.watched.0 || shown.watched.1 {
        add(Spot::Watch, if shown.watched.0 && shown.watched.1 { 50.0 } else { 32.0 });
    }
    if let Some(film) = &shown.film {
        add(Spot::Film, font.width(film, 12.5) + 38.0);
    }
    // As many as fit beside the notch.
    let mut left = x;
    for i in 0..shown.tray.len() {
        left -= TRAY;
        if left < width / 2.0 + MIDDLE + 4.0 {
            break;
        }
        list.push((Spot::Tray(i), Rect::new(left, 0.0, TRAY, HEIGHT)));
    }
    list
}

impl Top {
    pub fn under(&self, x: f32, y: f32) -> Option<Spot> {
        self.spots.iter().find(|s| s.1.has(x, y)).map(|s| s.0)
    }

    pub fn find(&self, spot: Spot) -> Option<Rect> {
        self.spots.iter().find(|s| s.0 == spot).map(|s| s.1)
    }

    pub fn draw(&mut self, c: &mut Canvas, font: &Type, shown: &Shown, all: Rect) {
        self.spots = lay_out(font, shown, all.w);
        c.fill(all, 0.0, rgb(PAGE, 0.58));
        c.fill(Rect::new(0.0, all.h - 1.0, all.w, 1.0), 0.0, rgb(AMBER, 0.34));
        let ink = rgb(CREAM, 1.0);
        for (spot, r) in &self.spots {
            if self.hover == Some(*spot) {
                c.fill(Rect::new(r.x + 1.0, 3.0, r.w - 2.0, all.h - 7.0), 7.0, rgb(GOLD, 0.18));
            }
            let (x, y) = (r.cx(), r.cy() - 0.5);
            match spot {
                Spot::Moon => c.moon(x, y, 7.5, rgb(AMBER, 1.0)),
                Spot::Tray(i) => {
                    let Some(item) = shown.tray.get(*i) else { continue };
                    match &item.icon {
                        Some(icon) => c.picture(icon, Rect::new(x - 8.5, y - 8.5, 17.0, 17.0)),
                        None => {
                            c.outline(Rect::new(x - 8.0, y - 8.0, 16.0, 16.0), 5.0, 1.2, rgb(GOLD, 0.8));
                            let first: String = item.name.chars().take(1).flat_map(char::to_uppercase).collect();
                            c.text_mid(font, &first, x, y, 11.0, ink);
                        }
                    }
                }
                Spot::Center => {
                    let up = if shown.open { -1.0 } else { 1.0 };
                    c.line(&[(x - 4.5, y - 2.2 * up), (x, y + 2.3 * up), (x + 4.5, y - 2.2 * up)], 1.7, ink);
                }
                Spot::Watch => {
                    // A gold pill, so nobody misses it.
                    c.fill(Rect::new(r.x + 3.0, y - 9.5, r.w - 6.0, 19.0), 9.5, rgb(GOLD, 1.0));
                    let dark = rgb(ON_ACCENT, 1.0);
                    let apart = if shown.watched.0 && shown.watched.1 { 10.0 } else { 0.0 };
                    if shown.watched.0 {
                        signs::microphone(c, x - apart, y + 0.2, false, dark);
                    }
                    if shown.watched.1 {
                        signs::camera(c, x + apart, y, dark);
                    }
                }
                Spot::Film => {
                    c.fill(Rect::new(r.x + 3.0, y - 9.5, r.w - 6.0, 19.0), 9.5, rgb(GOLD, 1.0));
                    signs::stop(c, r.x + 15.0, y, rgb(ON_ACCENT, 1.0));
                    c.text(font, shown.film.as_deref().unwrap_or_default(), r.x + 25.0, y, 12.5, rgb(ON_ACCENT, 1.0));
                }
                Spot::Network => network(c, x, y, shown.status.network, ink),
                Spot::Sound => {
                    let (level, muted) = shown.status.sound.unwrap_or_default();
                    speaker(c, x, y, if muted { 0.0 } else { level }, ink);
                }
                Spot::Battery => {
                    let Some((percent, charging)) = shown.status.battery else { continue };
                    let ink = if percent <= 20 && !charging { rgb(RED, 1.0) } else { ink };
                    battery(c, r.x + 8.0, y, percent, charging, ink);
                    if shown.percent {
                        c.text(font, &format!("{percent}%"), r.x + 36.0, y, 12.5, ink);
                    }
                }
                Spot::Clock => c.text_mid(font, &shown.clock, x, y, 13.0, ink),
            }
        }
        let left = 44.0;
        let end = self.spots.iter().filter(|s| s.0 != Spot::Moon).map(|s| s.1.x).fold(all.w / 2.0 - MIDDLE, f32::min);
        let y = all.h / 2.0 - 0.5;
        let app = font.head(shown.app, 14.0, (end - left).max(0.0));
        c.text(font, &app, left, y, 14.0, rgb(GOLD, 1.0));
        let used = left + font.width(&app, 14.0) + 14.0;
        if end - used > 60.0 && shown.title != shown.app && !shown.title.is_empty() {
            c.text(font, &font.head(shown.title, 13.0, end - used), used, y, 13.0, rgb(CREAM, 0.66));
        }
    }
}

pub fn network(c: &mut Canvas, x: f32, y: f32, network: Network, ink: Color) {
    let faint = |on: bool| if on { ink } else { rgb(CREAM, 0.28) };
    match network {
        Network::Cable => {
            c.outline(Rect::new(x - 7.0, y - 6.0, 14.0, 9.5), 2.0, 1.6, ink);
            c.line(&[(x, y + 4.0), (x, y + 6.5)], 1.6, ink);
            c.line(&[(x - 4.0, y + 6.5), (x + 4.0, y + 6.5)], 1.6, ink);
        }
        other => {
            let signal = if let Network::Wifi(n) = other { n } else { 0 };
            let on = other != Network::Off;
            let foot = y + 5.5;
            c.dot(x, foot, 1.5, faint(on));
            for (i, r) in [4.6, 8.2, 11.8].into_iter().enumerate() {
                c.arc((x, foot), r, 226.0, 314.0, 1.7, faint(on && signal > [15, 40, 70][i]));
            }
            if !on {
                c.line(&[(x - 6.5, y - 6.0), (x + 6.5, y + 6.5)], 1.6, ink);
            }
        }
    }
}

/// `level` is 0 for a muted speaker.
pub fn speaker(c: &mut Canvas, x: f32, y: f32, level: f32, ink: Color) {
    let x = x - 8.0;
    c.polygon(&[(x, y - 2.6), (x + 3.4, y - 2.6), (x + 7.6, y - 6.2), (x + 7.6, y + 6.2), (x + 3.4, y + 2.6), (x, y + 2.6)], ink);
    if level < 0.005 {
        c.line(&[(x + 10.4, y - 2.6), (x + 15.6, y + 2.6)], 1.6, ink);
        c.line(&[(x + 15.6, y - 2.6), (x + 10.4, y + 2.6)], 1.6, ink);
        return;
    }
    for (i, r) in [3.4, 6.4, 9.4].into_iter().enumerate() {
        if level > [0.0, 0.33, 0.66][i] {
            c.arc((x + 7.4, y), r, -42.0, 42.0, 1.6, ink);
        }
    }
}

pub fn battery(c: &mut Canvas, x: f32, y: f32, percent: u8, charging: bool, ink: Color) {
    c.outline(Rect::new(x, y - 5.5, 20.0, 11.0), 3.0, 1.3, ink);
    c.fill(Rect::new(x + 21.4, y - 2.0, 1.8, 4.0), 0.9, ink);
    c.fill(Rect::new(x + 2.2, y - 3.3, (15.6 * percent as f32 / 100.0).max(1.5), 6.6), 1.5, ink);
    if charging {
        let bolt =
            [(x + 11.4, y - 5.0), (x + 6.6, y + 0.9), (x + 9.7, y + 0.9), (x + 8.6, y + 5.0), (x + 13.4, y - 0.9), (x + 10.3, y - 0.9)];
        c.polygon(&bolt, rgb(ON_ACCENT, 1.0));
        let mut round = bolt.to_vec();
        round.push(bolt[0]);
        c.line(&round, 0.8, rgb(GOLD, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_overlaps_and_the_middle_stays_free() {
        let font = Type::load();
        let status = Status { network: Network::Wifi(60), battery: Some((100, true)), sound: Some((1.0, false)), light: None };
        let tray = crate::tray::tests::some(40);
        for width in [1024.0, 1366.0, 1920.0] {
            let shown = Shown {
                app: "App",
                title: "A window",
                status: &status,
                percent: true,
                clock: "Wed 31 Dec   23:59:59".into(),
                tray: &tray,
                watched: (true, true),
                // On a very small screen a recording runs into the notch.
                film: (width > 1100.0).then(|| "100:59".into()),
                open: false,
            };
            let mut top = Top::default();
            let mut c = Canvas::new(width as u32, HEIGHT as u32, 1).unwrap();
            top.draw(&mut c, &font, &shown, Rect::new(0.0, 0.0, width, HEIGHT));
            let mut spots: Vec<Rect> = top.spots.iter().map(|s| s.1).collect();
            assert!(spots.len() >= 6 && spots.len() < 46);
            spots.sort_by(|a, b| a.x.total_cmp(&b.x));
            assert!(spots.windows(2).all(|p| p[0].x + p[0].w <= p[1].x + 0.01));
            assert!(spots[1].x > width / 2.0 + MIDDLE && spots[0].x + spots[0].w < 44.0);
            assert_eq!(top.under(spots[0].cx(), 10.0), Some(Spot::Moon));
            assert_eq!(top.under(width / 2.0, 10.0), None);
        }
    }

    #[test]
    fn a_long_title_never_reaches_the_notch() {
        let font = Type::load();
        let status = Status::default();
        let title = "A very long title ".repeat(30);
        let shown = Shown {
            app: "App",
            title: &title,
            status: &status,
            percent: true,
            clock: "12:00".into(),
            tray: &[],
            watched: (false, false),
            film: None,
            open: true,
        };
        let mut c = Canvas::new(1366, HEIGHT as u32, 1).unwrap();
        Top::default().draw(&mut c, &font, &shown, Rect::new(0.0, 0.0, 1366.0, HEIGHT));
        // Only the ground is there, the same everywhere.
        let ground = c.map.pixel(683, 15).unwrap();
        assert!((560..800).all(|x| c.map.pixel(x, 15).unwrap() == ground));
    }
}

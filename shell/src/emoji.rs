//! Emoji and symbols: a small window to search and pick one.

use crate::icons;
use crate::launcher::Step;
use crate::paint::{Canvas, Rect, Type};
use crate::settings;
use crate::theme::*;
use rustybuzz::{Face, UnicodeBuffer, ttf_parser::RasterImageFormat};
use std::collections::HashMap;
use std::{env, fs};
use tiny_skia::Pixmap;

pub const WIDTH: f32 = 436.0;
pub const HEIGHT: f32 = 424.0;
const PAD: f32 = 16.0;
const FIELD: f32 = 38.0;
const TABS: f32 = 62.0;
const TOP: f32 = 104.0;
const FOOT: f32 = 36.0;
const COLUMNS: usize = 9;
const CELL: f32 = (WIDTH - 2.0 * PAD) / COLUMNS as f32;
const ROWS: usize = 6;
/// Of the ones that were used lately.
const KEPT: usize = COLUMNS * 2;

/// What each part of the list is called in Unicode, and the emoji on its tab.
const PARTS: [(&str, &str); 9] = [
    ("Smileys & Emotion", "\u{1f600}"),
    ("People & Body", "\u{1f44b}"),
    ("Animals & Nature", "\u{1f43b}"),
    ("Food & Drink", "\u{1f354}"),
    ("Travel & Places", "\u{1f680}"),
    ("Activities", "\u{26bd}"),
    ("Objects", "\u{1f4a1}"),
    ("Symbols", "\u{2764}\u{fe0f}"),
    ("Flags", "\u{1f3c1}"),
];
const RECENT: usize = 0;
const SIGNS: usize = PARTS.len() + 1;

/// Signs from the font for text.
const TEXT_SIGNS: &str = "\u{2190} arrow left|\u{2191} arrow up|\u{2192} arrow right|\u{2193} arrow down|\u{2194} arrow left right|\u{2195} arrow up down|\
\u{2196} arrow up left|\u{2197} arrow up right|\u{2198} arrow down right|\u{2199} arrow down left|\u{21b5} return enter arrow|\u{21d2} arrow double right follows|\
\u{2022} bullet point|\u{b7} middle dot|\u{2026} ellipsis three dots|\u{201c} quote open|\u{201d} quote close|\u{2018} single quote open|\u{2019} apostrophe single quote close|\
\u{ab} quote left angle|\u{bb} quote right angle|\u{a7} section paragraph|\u{b6} paragraph pilcrow|\u{2020} dagger|\u{2021} double dagger|\u{a9} copyright|\
\u{ae} registered|\u{2122} trademark|\u{b0} degree|\u{b1} plus minus|\u{d7} times multiply|\u{f7} divide|\u{2212} minus|\u{2248} about approximately equal|\
\u{2260} not equal|\u{2264} less or equal|\u{2265} greater or equal|\u{221e} infinity|\u{221a} square root|\u{2211} sum|\u{220f} product|\u{222b} integral|\
\u{2202} partial|\u{394} delta|\u{3c0} pi|\u{3a9} omega ohm|\u{b5} micro|\u{bd} half|\u{bc} quarter|\u{be} three quarters|\u{b9} superscript one|\
\u{b2} superscript two squared|\u{b3} superscript three cubed|\u{20ac} euro|\u{a3} pound|\u{a5} yen yuan|\u{a2} cent|\u{20a8} rupee pakistan|\u{20b9} rupee india|\
\u{20bf} bitcoin|\u{20ba} lira|\u{20a9} won|\u{2713} check tick|\u{2717} cross no|\u{2605} star|\u{2606} star empty|\u{2665} heart|\u{25cf} circle dot|\
\u{25cb} circle empty|\u{25a0} square|\u{25a1} square empty|\u{25b2} triangle up|\u{25bc} triangle down|\u{25b6} triangle right|\u{266a} note music|\
\u{2318} command mac|\u{2325} option alt mac|\u{21e7} shift|\u{232b} backspace delete|\u{bf} question upside down|\u{a1} exclamation upside down|\
\u{df} sharp s|\u{e6} ae|\u{f8} o slash|\u{e5} a ring|\u{e9} e acute|\u{f1} n tilde|\u{fc} u umlaut|\u{e7} c cedilla";

#[derive(Clone, Debug, PartialEq)]
pub struct One {
    pub text: String,
    pub name: String,
    /// More words to find it by.
    also: String,
    /// The number of its tab.
    part: usize,
}

pub struct Picker {
    pub query: String,
    chosen: usize,
    /// The first row that is shown.
    row: usize,
    part: usize,
    all: Vec<One>,
    recent: Vec<String>,
    font: Vec<u8>,
    pictures: HashMap<String, Option<Pixmap>>,
    /// The app that gets it.
    pub into: Option<String>,
}

/// Lines like `emoji<Tab>name<Tab>more words`, and `@part`.
fn read(text: &str) -> Vec<One> {
    let mut part = 0;
    let mut all = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix('@') {
            part = PARTS.iter().position(|p| p.0 == name).map_or(SIGNS, |i| i + 1);
            continue;
        }
        let mut words = line.split('\t');
        if let (Some(emoji), Some(name)) = (words.next(), words.next()) {
            all.push(One { text: emoji.into(), name: name.into(), also: words.next().unwrap_or_default().to_lowercase(), part });
        }
    }
    all.extend(TEXT_SIGNS.split('|').filter_map(|s| {
        let (sign, name) = s.trim_start().split_once(' ')?;
        Some(One { text: sign.into(), name: name.into(), also: String::new(), part: SIGNS })
    }));
    all
}

/// How well it fits: 0 is best. None: not at all.
fn fits(one: &One, words: &[&str]) -> Option<usize> {
    let name = one.name.to_lowercase();
    let parts = |text: &str, fits: &dyn Fn(&str) -> bool| text.split(|c: char| !c.is_alphanumeric()).any(fits);
    let starts = |text: &str, word: &str| parts(text, &|w| w.starts_with(word));
    let whole = |text: &str, word: &str| parts(text, &|w| w == word);
    if !words.iter().all(|w| starts(&name, w) || starts(&one.also, w)) {
        return None;
    }
    let all = words.join(" ");
    Some(match () {
        _ if name == all => 0,
        _ if name.starts_with(&format!("{all} ")) => 1,
        _ if words.iter().all(|w| whole(&name, w)) => 2,
        // Somebody who writes "lol" does not mean a lollipop.
        _ if words.iter().all(|w| whole(&name, w) || whole(&one.also, w)) => 3,
        _ if name.starts_with(&all) => 4,
        _ if words.iter().all(|w| starts(&name, w)) => 5,
        _ => 6,
    })
}

impl Picker {
    pub fn open(into: Option<String>, font: &Type) -> Self {
        let list = env::var("LWK_EMOJI").unwrap_or_else(|_| "/usr/share/lwkos/emoji.txt".into());
        let mut all = read(&fs::read_to_string(list).unwrap_or_default());
        all.retain(|o| o.part != SIGNS || o.text.chars().all(|c| font.has(c)));
        let data = fs::read("/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf").unwrap_or_default();
        let recent: Vec<String> = fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self {
            query: String::new(),
            chosen: 0,
            row: 0,
            part: if recent.is_empty() { 1 } else { RECENT },
            all,
            recent,
            font: data,
            pictures: HashMap::new(),
            into,
        }
    }

    /// The numbers of what is shown now.
    fn shown(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        if !query.is_empty() {
            let words: Vec<&str> = query.split_whitespace().collect();
            let mut hits: Vec<(usize, usize)> = (0..self.all.len()).filter_map(|i| Some((fits(&self.all[i], &words)?, i))).collect();
            hits.sort();
            return hits.into_iter().map(|h| h.1).collect();
        }
        if self.part == RECENT {
            return self.recent.iter().filter_map(|r| self.all.iter().position(|o| o.text == *r)).collect();
        }
        (0..self.all.len()).filter(|i| self.all[*i].part == self.part).collect()
    }

    pub fn write(&mut self, query: String) {
        self.query = query;
        (self.chosen, self.row) = (0, 0);
    }

    pub fn step(&mut self, step: Step) {
        let Some(last) = self.shown().len().checked_sub(1) else { return };
        self.chosen = match step {
            Step::Left => self.chosen.saturating_sub(1),
            Step::Right => self.chosen + 1,
            Step::Up => self.chosen.saturating_sub(COLUMNS),
            Step::Down => self.chosen + COLUMNS,
        }
        .min(last);
        let row = self.chosen / COLUMNS;
        self.row = self.row.clamp(row.saturating_sub(ROWS - 1), row);
    }

    /// The next tab, or the one before.
    pub fn next(&mut self, back: bool) {
        let many = SIGNS + 1;
        let first = usize::from(self.recent.is_empty());
        loop {
            self.part = (self.part + if back { many - 1 } else { 1 }) % many;
            if self.part >= first {
                break;
            }
        }
        self.write(String::new());
    }

    pub fn turn(&mut self, down: bool) {
        let most = self.shown().len().div_ceil(COLUMNS).saturating_sub(ROWS);
        self.row = if down { (self.row + 1).min(most) } else { self.row.saturating_sub(1) };
    }

    /// The number of the cell at a place, from the corner of the glass.
    fn cell(&self, x: f32, y: f32) -> Option<usize> {
        let area = Rect::new(PAD, TOP, CELL * COLUMNS as f32, CELL * ROWS as f32);
        let at = ((y - TOP) / CELL) as usize * COLUMNS + ((x - PAD) / CELL) as usize;
        area.has(x, y).then_some(self.row * COLUMNS + at).filter(|at| *at < self.shown().len())
    }

    /// Whether something else is chosen now.
    pub fn point(&mut self, x: f32, y: f32) -> bool {
        let Some(at) = self.cell(x, y).filter(|at| *at != self.chosen) else { return false };
        self.chosen = at;
        true
    }

    /// Opens a tab, or gives what was picked.
    pub fn click(&mut self, x: f32, y: f32) -> Option<String> {
        if let Some((part, _)) = tabs().into_iter().find(|(_, r)| r.has(x, y)) {
            self.part = part;
            self.write(String::new());
            return None;
        }
        self.chosen = self.cell(x, y)?;
        self.take()
    }

    /// What is chosen. It is kept for the next time.
    pub fn take(&mut self) -> Option<String> {
        let one = self.all[*self.shown().get(self.chosen)?].text.clone();
        self.recent.retain(|r| *r != one);
        self.recent.insert(0, one.clone());
        self.recent.truncate(KEPT);
        if let Ok(text) = serde_json::to_string(&self.recent) {
            let _ = fs::create_dir_all(settings::dir());
            let _ = fs::write(file(), text);
        }
        Some(one)
    }

    fn put(&mut self, c: &mut Canvas, font: &Type, text: &str, r: Rect, size: f32) {
        if !self.pictures.contains_key(text) {
            self.pictures.insert(text.into(), picture(&self.font, text));
        }
        match &self.pictures[text] {
            Some(p) => {
                // They are a little wider than high.
                let scale = size / p.width().max(p.height()) as f32;
                let (w, h) = (p.width() as f32 * scale, p.height() as f32 * scale);
                c.picture(p, Rect::new(r.cx() - w / 2.0, r.cy() - h / 2.0, w, h));
            }
            None => c.text_mid(font, text, r.cx(), r.cy(), size * 0.86, rgb(CREAM, 1.0)),
        }
    }

    pub fn draw(&mut self, c: &mut Canvas, font: &Type, slab: Rect) {
        let put = |r: Rect| Rect::new(slab.x + r.x, slab.y + r.y, r.w, r.h);
        let field = put(Rect::new(PAD, 14.0, WIDTH - 2.0 * PAD, FIELD));
        c.fill(field, 12.0, rgb(PAGE, 0.55));
        c.outline(field.grow(-0.5), 12.0, 1.0, rgb(AMBER, 0.38));
        let left = field.x + 16.0;
        let end = if self.query.is_empty() {
            c.text(font, "Search emoji and symbols", left + 5.0, field.cy(), 14.5, rgb(DIM, 0.85));
            left
        } else {
            let shown = font.tail(&self.query, 14.5, field.w - 40.0);
            c.text(font, shown, left, field.cy(), 14.5, rgb(CREAM, 1.0));
            left + font.width(shown, 14.5) + 2.0
        };
        c.fill(Rect::new(end, field.cy() - 9.0, 1.6, 18.0), 0.8, rgb(GOLD, 1.0));

        for (part, r) in tabs() {
            let r = put(r);
            if part == self.part && self.query.trim().is_empty() {
                c.fill(r.grow(-1.5), 10.0, rgb(GOLD, 0.24));
                c.outline(r.grow(-2.0), 10.0, 1.0, rgb(AMBER, 0.55));
            }
            match part {
                RECENT => crate::signs::clock(c, r.cx(), r.cy(), rgb(AMBER, 1.0)),
                SIGNS => c.text_mid(font, "\u{3a9}", r.cx(), r.cy(), 16.0, rgb(AMBER, 1.0)),
                part => self.put(c, font, PARTS[part - 1].1, r, 19.0),
            }
        }

        let shown = self.shown();
        for (i, one) in shown.iter().enumerate().skip(self.row * COLUMNS).take(ROWS * COLUMNS) {
            let at = i - self.row * COLUMNS;
            let r = put(Rect::new(PAD + (at % COLUMNS) as f32 * CELL, TOP + (at / COLUMNS) as f32 * CELL, CELL, CELL));
            if i == self.chosen {
                c.fill(r.grow(-1.5), 11.0, rgb(GOLD, 0.2));
                c.outline(r.grow(-2.0), 11.0, 1.0, rgb(AMBER, 0.6));
            }
            let text = self.all[*one].text.clone();
            self.put(c, font, &text, r, 28.0);
        }
        // How far down it is.
        let rows = shown.len().div_ceil(COLUMNS);
        if rows > ROWS {
            let track = put(Rect::new(WIDTH - 9.0, TOP, 3.0, ROWS as f32 * CELL));
            let part = track.h * ROWS as f32 / rows as f32;
            let y = track.y + (track.h - part) * self.row as f32 / (rows - ROWS) as f32;
            c.fill(Rect::new(track.x, y, track.w, part), 1.5, rgb(AMBER, 0.45));
        }
        let y = slab.y + HEIGHT - FOOT / 2.0 + 2.0;
        match shown.get(self.chosen) {
            Some(one) => {
                let name = &self.all[*one].name;
                let name: String = name.chars().take(1).flat_map(char::to_uppercase).chain(name.chars().skip(1)).collect();
                c.text(font, &font.head(&name, 13.0, 260.0), slab.x + PAD + 4.0, y, 13.0, rgb(AMBER, 1.0));
                let hint = "Return: insert";
                c.text(font, hint, slab.x + WIDTH - PAD - 4.0 - font.width(hint, 12.0), y, 12.0, rgb(DIM, 1.0));
            }
            None => c.text_mid(font, "Nothing found", slab.cx(), slab.y + TOP + 60.0, 14.0, rgb(DIM, 1.0)),
        }
    }
}

fn file() -> std::path::PathBuf {
    settings::dir().join("emoji.json")
}

fn tabs() -> Vec<(usize, Rect)> {
    let wide = (WIDTH - 2.0 * PAD) / (SIGNS + 1) as f32;
    (0..=SIGNS).map(|i| (i, Rect::new(PAD + i as f32 * wide, TABS, wide, 34.0))).collect()
}

/// The picture of an emoji. Some are made of several letters, like flags and families.
fn picture(font: &[u8], text: &str) -> Option<Pixmap> {
    let face = Face::from_slice(font, 0)?;
    let mut letters = UnicodeBuffer::new();
    letters.push_str(text);
    let shaped = rustybuzz::shape(&face, &[], letters);
    // More than one picture means that the font does not know it as a whole.
    let wide = shaped.glyph_infos().iter().zip(shaped.glyph_positions()).filter(|(g, at)| g.glyph_id != 0 && at.x_advance > 0);
    let glyphs: Vec<u32> = wide.map(|(g, _)| g.glyph_id).collect();
    let [glyph] = glyphs[..] else { return None };
    let image = face.glyph_raster_image(rustybuzz::ttf_parser::GlyphId(glyph as u16), 128)?;
    if image.format == RasterImageFormat::PNG { icons::decoded(image.data) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "@Smileys & Emotion\n\u{1f600}\tgrinning face\tface | grin\n\u{1f602}\tface with tears of joy\tface | laugh | lol\n\u{1f36d}\tlollipop\tcandy\n@Flags\n\u{1f1f5}\u{1f1f0}\tflag: Pakistan\tflag\n";

    fn picker() -> Picker {
        let all = read(LIST);
        let query = String::new();
        Picker { query, chosen: 0, row: 0, part: 1, all, recent: Vec::new(), font: Vec::new(), pictures: HashMap::new(), into: None }
    }

    fn found(p: &mut Picker, query: &str) -> Vec<String> {
        p.write(query.into());
        p.shown().iter().map(|i| p.all[*i].text.clone()).collect()
    }

    #[test]
    fn words_find_them() {
        let mut p = picker();
        assert_eq!(found(&mut p, "lol"), ["\u{1f602}", "\u{1f36d}"]);
        assert_eq!(found(&mut p, "loll"), ["\u{1f36d}"]);
        assert_eq!(found(&mut p, "Pakis")[0], "\u{1f1f5}\u{1f1f0}");
        assert_eq!(found(&mut p, "arrow right")[0], "\u{2192}");
        assert_eq!(found(&mut p, "face")[0], "\u{1f602}");
        assert!(found(&mut p, "nothing like this").is_empty());
        assert_eq!(found(&mut p, "").len(), 3);
        assert_eq!(p.click(PAD + CELL * 1.5, TOP + 5.0).as_deref(), Some("\u{1f602}"));
    }

    #[test]
    fn moving_stays_inside() {
        let mut p = picker();
        p.part = SIGNS;
        for step in [Step::Down, Step::Down, Step::Right, Step::Up] {
            (0..40).for_each(|_| p.step(step));
            assert!(p.chosen < p.shown().len() && (p.row..p.row + ROWS).contains(&(p.chosen / COLUMNS)));
        }
        (0..60).for_each(|_| p.turn(true));
        assert!(p.cell(PAD + 1.0, TOP + 1.0).is_some());
        // Nothing was used yet, so that tab is left out.
        for _ in 0..30 {
            p.next(true);
            assert_ne!(p.part, RECENT);
        }
        let mut c = Canvas::new(500, 500, 1).unwrap();
        p.draw(&mut c, &Type::load(), Rect::new(16.0, 16.0, WIDTH, HEIGHT));
        assert!(TOP + CELL * ROWS as f32 <= HEIGHT - FOOT + 2.0);
    }
}

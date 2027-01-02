//! LwkNotch, as a part of the desktop: its shape, its springs and its tabs.
//! The window around it is in `shell/notch.rs`.

use crate::clips::Clip;
use crate::files::Held;
use crate::frames::{Meter, POINTS, Style};
use crate::icons::Shelf;
use crate::launcher::icon_on_tile;
use crate::menu::Wanted;
use crate::motion::Spring;
use crate::music::Track;
use crate::notices::Notice;
use crate::paint::{Canvas, Rect, Type};
use crate::phone::{self, Phone};
use crate::signs;
use crate::status::Network;
use crate::theme::*;
use crate::today::{Day, Part, Sky, Weather, Year};
use crate::top::{battery, network, speaker};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tiny_skia::{Color, Pixmap};

/// The room it may use on the screen.
pub const WIDTH: u32 = 520;
pub const HEIGHT: u32 = 300;
/// The small notch.
pub const SMALL: (f32, f32) = (190.0, 32.0);
/// The height of the menu bar.
const BAR: f32 = crate::top::HEIGHT;
/// What it grows while there is something to show.
const MORE: f32 = 77.0;
const WIDE: f32 = 440.0;
const EAR: f32 = 7.0;
const PAD: f32 = 18.0;
/// Where a tab begins, under the header.
const BODY: f32 = 38.0;
/// How many notices are kept, and how many fit.
const KEPT: usize = 40;
const ROWS: usize = 4;
const ROW: f32 = 48.0;
/// How smooth a game runs: the line, and the room around it and between the parts.
const GRAPH: (f32, f32) = (84.0, 14.0);
const ROOM: f32 = 15.0;
const BETWEEN: f32 = 13.0;
/// The shelf: files in a line, lines, and the room for one.
const COLUMNS: usize = 5;
const LINES: usize = 2;
const CELL: (f32, f32) = (84.0, 76.0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tab {
    Phone,
    #[default]
    Home,
    Notices,
    Calendar,
    Timer,
    Clips,
    Files,
    Today,
}

impl Tab {
    pub const ALL: [Tab; 8] = [Tab::Phone, Tab::Home, Tab::Notices, Tab::Calendar, Tab::Timer, Tab::Clips, Tab::Files, Tab::Today];

    fn label(self) -> &'static str {
        match self {
            Tab::Phone => "Phone",
            Tab::Home => "Home",
            Tab::Notices => "Notifications",
            Tab::Calendar => "Calendar",
            Tab::Timer => "Focus",
            Tab::Clips => "Clipboard",
            Tab::Files => "Shelf",
            Tab::Today => "Today",
        }
    }

    /// Some can be switched off.
    pub fn exists(self, clipboard: bool, files: bool, today: bool, phone: bool) -> bool {
        match self {
            Tab::Clips => clipboard,
            Tab::Files => files,
            Tab::Today => today,
            Tab::Phone => phone,
            _ => true,
        }
    }

    fn height(self) -> f32 {
        match self {
            Tab::Home => 176.0,
            Tab::Notices | Tab::Clips => BODY + ROWS as f32 * ROW + 14.0,
            Tab::Calendar => 254.0,
            Tab::Today => 284.0,
            Tab::Files => BODY + LINES as f32 * CELL.1 + 46.0,
            Tab::Timer => 180.0,
            Tab::Phone => 192.0,
        }
    }
}

/// Something the buddy may only do after a yes. It stays until somebody answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub id: String,
    pub title: String,
    /// All of it, in lines that fit. The wheel moves through them.
    pub lines: Vec<String>,
    from: usize,
    /// Somebody else can ask in their own way instead.
    pub later: bool,
    /// A yes or no out loud counts too.
    pub say: bool,
    pub since: Instant,
}

/// Lines of an [`Ask`] that are seen at once.
const ASKED: usize = 7;
const STEP: f32 = 17.0;

impl Ask {
    pub fn new(font: &Type, id: &str, title: &str, text: &str, later: bool) -> Self {
        let lines = broken(font, text.trim(), 12.5, WIDE - 2.0 * PAD - 24.0);
        Self { id: id.into(), title: title.into(), lines, from: 0, later, say: false, since: Instant::now() }
    }
    fn size(&self) -> (f32, f32) {
        let box_ = if self.lines.is_empty() { 0.0 } else { self.lines.len().min(ASKED) as f32 * STEP + 22.0 };
        (WIDE, 46.0 + box_ + 46.0)
    }
    /// A short pause, so that a click meant for something else can't answer by accident.
    pub fn ready(&self) -> bool {
        self.since.elapsed() >= Ask::PAUSE
    }
    pub const PAUSE: Duration = Duration::from_millis(700);
}

/// What the buddy is doing, for the small notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mind {
    Listens,
    Thinks,
    Works,
    /// He hears everything, and maybe sees it, until it is ended.
    Live,
}

impl Mind {
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "listening" => Mind::Listens,
            "thinking" => Mind::Thinks,
            "working" => Mind::Works,
            "live" => Mind::Live,
            _ => return None,
        })
    }
}

/// Short news that drop out of the notch.
#[derive(Clone, Debug, PartialEq)]
pub enum Pop {
    /// How loud, and whether it is muted.
    Sound(f32, bool),
    Light(f32),
    /// The microphone is muted.
    Mic(bool),
    /// Percent, and whether it is charging.
    Battery(u8, bool),
    /// The network it is on now.
    Wifi(Option<String>),
    Blue(String, bool, Option<u8>),
    /// The same for a controller.
    Pad(String, bool, Option<u8>),
    /// The time is up. True after work, false after a break.
    Timer(bool),
    /// A screenshot, small, and whether it was copied. None if there is none.
    Shot(Option<Pixmap>, bool),
    /// The name of a color that was copied, and the color.
    Color(String, [u8; 3]),
    /// The text that was copied from the screen. Empty if there was none.
    Text(String),
    /// A recording and a small picture of it. None if it went wrong.
    Film(Option<(PathBuf, Option<Pixmap>)>),
    /// How the screens are arranged now.
    Screens(&'static str),
    Notice(Notice),
    Ask(Ask),
    /// What to do on the phone, or why something did not work.
    Phone(String),
    /// A file that came from it.
    Came(PathBuf),
}

impl Pop {
    fn size(&self) -> (f32, f32) {
        match self {
            Pop::Notice(n) if n.reply.is_some() || n.buttons().next().is_some() => (420.0, 112.0),
            Pop::Notice(_) => (420.0, 74.0),
            Pop::Ask(a) => a.size(),
            Pop::Timer(_) => (340.0, 44.0),
            Pop::Shot(Some(_), _) => (340.0, 80.0),
            Pop::Film(Some(_)) => (340.0, 80.0),
            Pop::Text(_) | Pop::Came(_) => (380.0, 44.0),
            Pop::Phone(_) => (WIDE, 44.0),
            _ => (300.0, 44.0),
        }
    }

    /// None: until somebody clicks it.
    pub fn stays(&self) -> Option<Duration> {
        match self {
            Pop::Notice(n) => n.stays,
            Pop::Ask(_) => None,
            Pop::Timer(_) | Pop::Came(_) => Some(Duration::from_secs(10)),
            Pop::Phone(_) => Some(Duration::from_secs(6)),
            Pop::Shot(..) | Pop::Film(_) => Some(Duration::from_secs(4)),
            Pop::Sound(..) | Pop::Light(_) => Some(Duration::from_millis(1600)),
            _ => Some(Duration::from_millis(2600)),
        }
    }

    /// The answer to something you just did. Quiet mode lets it through.
    pub fn own(&self) -> bool {
        matches!(
            self,
            Pop::Sound(..)
                | Pop::Ask(_)
                | Pop::Light(_)
                | Pop::Mic(_)
                | Pop::Timer(_)
                | Pop::Shot(..)
                | Pop::Color(..)
                | Pop::Text(_)
                | Pop::Film(_)
                | Pop::Screens(_)
                | Pop::Phone(_)
        )
    }

    /// Hovering keeps it open instead of opening the notch.
    pub fn clickable(&self) -> bool {
        matches!(self, Pop::Notice(_) | Pop::Ask(_) | Pop::Timer(_) | Pop::Film(Some(_)) | Pop::Came(_))
    }
}

/// What can be done with the phone.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    Ring,
    Paste,
    Files,
    Screen,
    /// The page that says how.
    Setup,
    Link(String),
    Unlink(String),
}

/// What a click in the notch does.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    Tab(Tab),
    Quiet,
    Switches,
    Back,
    Play,
    Next,
    /// A place in the song, 0 to 1.
    Seek(f32),
    /// The notice itself.
    Notice(u32),
    /// One of its buttons.
    Answer(u32, String),
    /// Opens the field for an answer, and sends what is in it.
    Write(u32),
    Send(u32),
    Phone(Deed),
    /// Puts it away.
    Drop(u32),
    Clear,
    Month(i32),
    Today,
    Mode(bool),
    Minutes(i64),
    Go,
    Reset,
    /// Copies something from the list again.
    Copy(usize),
    /// Takes it off the list.
    Forget(usize),
    ForgetAll,
    /// A file on the shelf: a click opens it, and it can be dragged away.
    File(usize),
    Unshelve(usize),
    UnshelveAll,
    /// Takes a picture of a part of the screen.
    Snip,
    /// Asks for the city, or for the name on GitHub.
    Tell(Wanted),
    /// A file that was made.
    Show(PathBuf),
    /// A page in the browser.
    Web(String),
    /// The answer to the buddy. None leaves it to whoever wanted to know.
    Say(Option<bool>),
    /// The rest of the card, which answers nothing.
    Nothing,
}

#[derive(Clone, Copy, Debug)]
pub struct Timer {
    /// Work, or a break.
    pub work: bool,
    ends: Option<Instant>,
    left: Duration,
}

impl Timer {
    fn new(work: bool) -> Self {
        Self { work, ends: None, left: Duration::from_secs(if work { 25 } else { 5 } * 60) }
    }
    pub fn runs(&self) -> bool {
        self.ends.is_some()
    }
    pub fn left(&self) -> Duration {
        self.ends.map_or(self.left, |e| e.saturating_duration_since(Instant::now()))
    }
    fn label(&self) -> String {
        let s = self.left().as_millis().div_ceil(1000);
        format!("{}:{:02}", s / 60, s % 60)
    }
    fn go(&mut self) {
        self.left = self.left();
        self.ends = if self.runs() { None } else { Some(Instant::now() + self.left) };
    }
    fn more(&mut self, minutes: i64) {
        let left = (self.left().as_secs() as i64 + minutes * 60).clamp(60, 180 * 60) as u64;
        self.left = Duration::from_secs(left);
        self.ends = self.ends.map(|_| Instant::now() + self.left);
    }
}

/// What it shows, from the rest of the desktop.
pub struct Shown<'a> {
    pub font: &'a Type,
    pub shelf: &'a Shelf,
    pub track: Option<&'a Track>,
    pub time: &'a str,
    pub quiet: bool,
    /// Moving bars while music plays.
    pub wave: bool,
    pub halo: bool,
    /// Whether the clipboard is remembered, and whether there is a shelf.
    pub clipboard: bool,
    pub files: bool,
    pub today: bool,
    pub weather: Option<&'a Weather>,
    /// Whose year on GitHub, and what is known of it.
    pub github: &'a str,
    pub year: &'a Year,
    /// A city was picked.
    pub city: bool,
    /// None while the phone is switched off.
    pub phones: Option<&'a [Phone]>,
}

pub struct Notch {
    w: Spring,
    h: Spring,
    /// Where its upper edge is. Negative while it is away.
    top: Spring,
    pub tab: Tab,
    pub open: bool,
    /// A window is in the way.
    pub away: bool,
    /// A large window begins right below the menu bar.
    pub tucked: bool,
    pub pop: Option<Pop>,
    /// What the buddy waits for. It comes back when something else was in the notch.
    pub ask: Option<Ask>,
    /// The answer to the message in the pop-up, while somebody types.
    pub typing: Option<String>,
    /// What he is doing, in which app, and when he last said so.
    pub mind: Option<(Mind, String, Instant)>,
    /// How smooth the game in front runs, and how much room that takes.
    pub meter: Option<(Meter, f32)>,
    /// The newest first.
    pub notices: Vec<Notice>,
    /// How many came since somebody looked.
    pub unread: usize,
    /// What was copied, the newest first.
    pub clips: Vec<Clip>,
    /// What lies on the shelf.
    pub files: Vec<Held>,
    scroll: usize,
    pub timer: Timer,
    month: i32,
    pub cursor: Option<(f32, f32)>,
    spots: Vec<(Rect, Press)>,
    born: Instant,
}

impl Default for Notch {
    fn default() -> Self {
        Self {
            // As fast and as soft as LwkNotch.
            w: Spring::new(SMALL.0, 20.5, 0.78),
            h: Spring::new(SMALL.1, 20.5, 0.82),
            top: Spring::new(-SMALL.1 - 20.0, 17.3, 0.9),
            tab: Tab::Home,
            open: false,
            away: false,
            tucked: false,
            pop: None,
            ask: None,
            typing: None,
            mind: None,
            meter: None,
            notices: Vec::new(),
            unread: 0,
            clips: Vec::new(),
            files: Vec::new(),
            scroll: 0,
            timer: Timer::new(true),
            month: 0,
            cursor: None,
            spots: Vec::new(),
            born: Instant::now(),
        }
    }
}

/// A piece of what it shows over a game, with the room it needs.
enum Piece {
    Fps(String, f32, f32),
    Line,
    Word(&'static str, String, f32, f32),
}

impl Piece {
    fn wide(&self) -> f32 {
        match self {
            Piece::Fps(_, number, name) => number + 5.0 + name,
            Piece::Line => GRAPH.0,
            Piece::Word(_, _, name, value) => name + 5.0 + value,
        }
    }
}

fn pieces(font: &Type, meter: &Meter) -> Vec<Piece> {
    // As wide as the widest of its length, so that nothing trembles while it counts.
    let room = |text: &str, size: f32| font.width(&text.replace(|c: char| c.is_ascii_digit(), "0"), size);
    let fps = meter.fps.to_string();
    let mut all = vec![Piece::Fps(fps.clone(), room(&format!("{fps:0>2}"), 15.0), font.width("FPS", 9.5))];
    if meter.style != Style::Number {
        all.push(Piece::Line);
    }
    if let (Style::All, Some((cpu, ram))) = (meter.style, meter.pc) {
        for (name, value) in [("CPU", format!("{cpu}%")), ("RAM", format!("{ram:.1} GB"))] {
            let wide = room(&format!("{value:0>3}"), 12.5);
            all.push(Piece::Word(name, value, font.width(name, 9.5), wide));
        }
    }
    all
}

/// The line, from left to right. It starts at the right end and moves on from there.
fn graph(line: &[f32], r: Rect) -> Vec<(f32, f32)> {
    let high = line.iter().copied().fold(30.0, f32::max);
    // Small changes stay small, and a dip is one.
    let low = line.iter().copied().fold(high * 0.5, f32::min);
    let step = r.w / (POINTS - 1) as f32;
    let from = r.x + r.w - step * line.len().saturating_sub(1) as f32;
    line.iter().enumerate().map(|(i, v)| (from + step * i as f32, r.y + r.h * (1.0 - (v - low) / (high - low)))).collect()
}

/// Flush with the edge of the screen: round at the bottom, with small ears
/// where it meets the edge.
fn outline(cx: f32, top: f32, w: f32, h: f32, r: f32) -> Vec<(f32, f32)> {
    let (l, right, bottom) = (cx - w / 2.0, cx + w / 2.0, top + h);
    let r = r.min(h / 2.0).min(w / 2.0).max(0.0);
    let mut points = Vec::with_capacity(48);
    let mut arc = |x: f32, y: f32, r: f32, from: f32, to: f32| {
        points.extend((0..=10).map(|i| {
            let a = (from + (to - from) * i as f32 / 10.0).to_radians();
            (x + r * a.cos(), y + r * a.sin())
        }));
    };
    arc(l - EAR, top + EAR, EAR, -90.0, 0.0);
    arc(l + r, bottom - r, r, 180.0, 90.0);
    arc(right - r, bottom - r, r, 90.0, 0.0);
    arc(right + EAR, top + EAR, EAR, 180.0, 270.0);
    points
}

/// How a build went.
/// 1505 becomes 1,505.
fn thousands(n: u32) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) }
}

fn clock(seconds: f64) -> String {
    let s = seconds as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

impl Notch {
    pub fn goal(&self, track: bool) -> (f32, f32) {
        match &self.pop {
            _ if self.open => (WIDE, self.tab.height()),
            Some(p) => p.size(),
            None if self.counts() => (self.meter.as_ref().map_or(SMALL.0, |m| m.1), SMALL.1),
            None => (SMALL.0 + if track || self.timer.runs() || self.mind.is_some() { MORE } else { 0.0 }, SMALL.1),
        }
    }

    /// He listens all the time. That has to be seen, whatever else is on the screen.
    pub fn live(&self) -> bool {
        self.mind.as_ref().is_some_and(|m| m.0 == Mind::Live)
    }

    /// It shows a game how smooth it runs, and nothing else.
    fn counts(&self) -> bool {
        self.meter.is_some() && self.mind.is_none() && self.pop.is_none() && !self.open
    }

    pub fn measure(&mut self, font: &Type, meter: Option<Meter>) {
        self.meter = meter.map(|m| {
            let parts = pieces(font, &m);
            let wide = parts.iter().map(Piece::wide).sum::<f32>() + BETWEEN * (parts.len() - 1) as f32 + 2.0 * ROOM;
            (m, wide.ceil())
        });
    }

    /// One step of the springs. True while it moves.
    pub fn step(&mut self, dt: f32, track: bool) -> bool {
        let (w, h) = self.goal(track);
        (self.w.to, self.h.to) = (w, h);
        self.top.to = if self.away {
            -h.max(self.h.x) - EAR - 6.0
        } else if self.tucked && h == SMALL.1 {
            BAR - SMALL.1
        } else {
            0.0
        };
        self.w.step(dt, 0.05);
        self.h.step(dt, 0.05);
        self.top.step(dt, 0.05);
        self.w.moving() || self.h.moving() || self.top.moving()
    }

    /// The part that takes the cursor. While it is away, the edge of the screen.
    pub fn touch(&self) -> Rect {
        let mid = WIDTH as f32 / 2.0;
        if self.away {
            return Rect::new(mid - 150.0, 0.0, 300.0, 2.0);
        }
        // Every click belongs to the game.
        if self.counts() {
            return Rect::default();
        }
        Rect::new(mid - self.w.x / 2.0, 0.0, self.w.x, (self.top.x + self.h.x).max(2.0))
    }

    /// The part of the screen that changes.
    pub fn area(&self) -> Rect {
        let r = Rect::new((WIDTH as f32 - self.w.x) / 2.0, 0.0, self.w.x, (self.top.x + self.h.x).max(0.0));
        Rect::new(r.x - 20.0, 0.0, r.w + 40.0, r.h + 10.0)
    }

    pub fn under(&self, x: f32, y: f32) -> Option<Press> {
        // The last one drawn lies on top.
        let (r, press) = self.spots.iter().rev().find(|(r, _)| r.has(x, y))?;
        Some(if let Press::Seek(_) = press { Press::Seek(((x - r.x) / r.w).clamp(0.0, 1.0)) } else { press.clone() })
    }

    pub fn keep(&mut self, notice: Notice) {
        let known = self.notices.iter().position(|n| n.id == notice.id);
        if let Some(at) = known {
            self.notices.remove(at);
        }
        if !notice.brief {
            self.notices.insert(0, notice);
            self.notices.truncate(KEPT);
            if !(self.open && self.tab == Tab::Notices) {
                self.unread = (self.unread + usize::from(known.is_none())).min(self.notices.len());
            }
        }
    }

    /// Whether a message has a field for an answer.
    pub fn can_answer(&self, id: u32) -> bool {
        let out = if let Some(Pop::Notice(n)) = &self.pop { Some(n) } else { None };
        self.notices.iter().chain(out).any(|n| n.id == id && n.reply.is_some())
    }

    pub fn drop(&mut self, id: u32) {
        self.notices.retain(|n| n.id != id);
        self.unread = self.unread.min(self.notices.len());
        self.scroll = self.scroll.min(self.notices.len().saturating_sub(ROWS));
        if matches!(&self.pop, Some(Pop::Notice(n)) if n.id == id) {
            self.pop = None;
        }
    }

    pub fn show(&mut self, tab: Tab) {
        self.tab = tab;
        (self.month, self.scroll) = (0, 0);
        if tab == Tab::Notices {
            self.unread = 0;
        }
    }

    /// How many lines of the shelf do not fit.
    fn lines_below(&self) -> usize {
        self.files.len().div_ceil(COLUMNS).saturating_sub(LINES)
    }

    /// The parts that need nothing from outside. False if it was none of them.
    pub fn press(&mut self, press: &Press) -> bool {
        match press {
            Press::Tab(tab) => self.show(*tab),
            Press::Clear => (self.notices, self.scroll, self.unread) = (Vec::new(), 0, 0),
            Press::Month(by) => self.month = (self.month + by).clamp(-1200, 1200),
            Press::Today => self.month = 0,
            Press::Mode(work) => self.timer = Timer::new(*work),
            Press::Minutes(more) => self.timer.more(*more),
            Press::Go => {
                self.timer.go();
                if matches!(self.pop, Some(Pop::Timer(_))) {
                    self.pop = None;
                }
            }
            Press::Reset => self.timer = Timer::new(self.timer.work),
            Press::Forget(i) if *i < self.clips.len() => {
                self.clips.remove(*i);
                self.scroll = self.scroll.min(self.clips.len().saturating_sub(ROWS));
            }
            Press::ForgetAll => (self.clips, self.scroll) = (Vec::new(), 0),
            Press::Unshelve(i) if *i < self.files.len() => {
                self.files.remove(*i);
                self.scroll = self.scroll.min(self.lines_below());
            }
            Press::UnshelveAll => (self.files, self.scroll) = (Vec::new(), 0),
            _ => return false,
        }
        true
    }

    /// Down is on.
    pub fn turn(&mut self, down: bool) {
        if let (Some(Pop::Ask(a)), false) = (&mut self.pop, self.open) {
            a.from = if down { (a.from + 1).min(a.lines.len().saturating_sub(ASKED)) } else { a.from.saturating_sub(1) };
            return;
        }
        match self.tab {
            Tab::Notices if down => self.scroll = (self.scroll + 1).min(self.notices.len().saturating_sub(ROWS)),
            Tab::Clips if down => self.scroll = (self.scroll + 1).min(self.clips.len().saturating_sub(ROWS)),
            Tab::Files if down => self.scroll = (self.scroll + 1).min(self.lines_below()),
            Tab::Notices | Tab::Clips | Tab::Files => self.scroll = self.scroll.saturating_sub(1),
            Tab::Calendar => self.month = (self.month + if down { 1 } else { -1 }).clamp(-1200, 1200),
            _ => {}
        }
    }

    /// The timer has run out: gives the pop-up for it, once.
    pub fn time_is_up(&mut self) -> Option<Pop> {
        if !self.timer.runs() || !self.timer.left().is_zero() {
            return None;
        }
        let work = self.timer.work;
        // The other one is ready for a click.
        self.timer = Timer::new(!work);
        Some(Pop::Timer(work))
    }

    pub fn draw(&mut self, shown: &Shown, scale: u32) -> Option<Canvas> {
        let mut c = Canvas::new(WIDTH, HEIGHT, scale)?;
        self.spots.clear();
        let mid = WIDTH as f32 / 2.0;
        let (w, h, top) = (self.w.x, self.h.x, self.top.x);
        if top + h <= 0.0 {
            return Some(c);
        }
        let p = ((h - SMALL.1) / (Tab::Home.height() - SMALL.1)).clamp(0.0, 1.0);
        let shape = outline(mid, top, w, h, 16.0 + 8.0 * p);
        if shown.halo {
            for i in 1..7 {
                c.line(&shape, i as f32 * 2.4, rgb(GOLD, if self.tucked { 0.05 * p } else { 0.05 }));
            }
        }
        c.polygon(&shape, rgb(PAGE, 1.0));
        c.line(&shape, 1.2, rgb(AMBER, 0.62));

        let mut own = Canvas::new(WIDTH, HEIGHT, scale)?;
        let put = |c: &mut Canvas, own: &mut Canvas, alpha: f32| {
            c.lay(own, alpha, &shape);
            own.map.fill(Color::TRANSPARENT);
        };
        if let (Some(pop), false) = (self.pop.clone(), self.open) {
            let (tw, th) = pop.size();
            let near = 1.0 - ((w - tw).abs() + (h - th).abs()) / 60.0;
            self.pop(&mut own, shown, &pop, Rect::new(mid - tw / 2.0, top, tw, th));
            put(&mut c, &mut own, near.clamp(0.0, 1.0).powf(1.5));
            return Some(c);
        }
        let small = (1.0 - p * 2.5).clamp(0.0, 1.0);
        if small > 0.0 {
            self.small(&mut own, shown, Rect::new(mid - w / 2.0, top, w, SMALL.1));
            put(&mut c, &mut own, small);
        }
        let large = ((p - 0.45) / 0.55).clamp(0.0, 1.0);
        if large > 0.0 {
            // Laid out at full size. The shape uncovers it.
            let r = Rect::new(mid - WIDE / 2.0, top, WIDE, self.tab.height());
            self.header(&mut own, shown, r);
            match self.tab {
                Tab::Phone => self.phone(&mut own, shown, r),
                Tab::Home => self.home(&mut own, shown, r),
                Tab::Notices => self.list(&mut own, shown, r),
                Tab::Calendar => self.calendar(&mut own, shown, r),
                Tab::Timer => self.focus(&mut own, shown, r),
                Tab::Clips => self.copied(&mut own, shown, r),
                Tab::Files => self.shelved(&mut own, shown, r),
                Tab::Today => self.today(&mut own, shown, r),
            }
            put(&mut c, &mut own, large);
        }
        Some(c)
    }

    fn meter(&self, c: &mut Canvas, shown: &Shown, meter: &Meter, r: Rect) {
        let y = r.cy();
        let parts = pieces(shown.font, meter);
        let all = parts.iter().map(Piece::wide).sum::<f32>() + BETWEEN * (parts.len() - 1) as f32;
        let mut x = r.cx() - all / 2.0;
        for part in &parts {
            match part {
                Piece::Fps(number, room, _) => {
                    let wide = shown.font.width(number, 15.0);
                    c.text(shown.font, number, x + room - wide, y, 15.0, rgb(CREAM, 1.0));
                    c.text(shown.font, "FPS", x + room + 5.0, y + 1.0, 9.5, rgb(AMBER, 1.0));
                }
                Piece::Line => c.line(&graph(&meter.line, Rect::new(x, y - GRAPH.1 / 2.0, GRAPH.0, GRAPH.1)), 1.6, rgb(GOLD, 1.0)),
                Piece::Word(name, value, room, _) => {
                    c.text(shown.font, name, x, y + 1.0, 9.5, rgb(AMBER, 1.0));
                    c.text(shown.font, value, x + room + 5.0, y, 12.5, rgb(CREAM, 1.0));
                }
            }
            x += part.wide() + BETWEEN;
        }
    }

    fn small(&self, c: &mut Canvas, shown: &Shown, r: Rect) {
        if let (Some((meter, _)), true) = (&self.meter, self.counts()) {
            return self.meter(c, shown, meter, r);
        }
        let mut right = r.x + r.w - 10.0;
        let mut dot = |on: bool, ink: u32| {
            if on {
                right -= 10.0;
                c.dot(right + 3.5, r.cy(), 3.2, rgb(ink, 1.0));
            }
        };
        dot(self.unread > 0, GOLD);
        dot(shown.quiet, DIM);
        let running = self.timer.runs().then(|| self.timer.label());
        let left = r.x + 10.0;
        if let Some((mind, place, _)) = &self.mind {
            return self.thought(c, shown, *mind, place, Rect::new(left, r.y, right - left, r.h));
        }
        let Some(track) = shown.track else {
            if let Some(label) = running {
                signs::clock(c, left + 8.0, r.cy(), rgb(GOLD, 1.0));
                let what = if self.timer.work { "Focus" } else { "Break" };
                c.text_mid(shown.font, &format!("{label}   {what}"), (left + 20.0 + right) / 2.0, r.cy(), 12.5, rgb(CREAM, 0.95));
            }
            return;
        };
        cover(c, track, Rect::new(left, r.y + 6.0, 20.0, 20.0), 5.0);
        let x = right - 21.0;
        let t = self.born.elapsed().as_secs_f32();
        for i in 0..4 {
            let i = i as f32;
            let tall = if track.playing && shown.wave {
                let v = 0.55 + 0.45 * ((t * (5.0 + i * 1.3) + i * 1.7).sin() * (t * 2.3 + i * 0.85).cos());
                4.0 + v * 16.0
            } else {
                3.0
            };
            c.fill(Rect::new(x + i * 5.5, r.cy() - tall / 2.0, 3.0, tall), 1.5, rgb(GOLD, 1.0));
        }
        let (from, to) = (left + 28.0, x - 8.0);
        let label = match (running, track.artist.is_empty()) {
            (Some(label), _) => label,
            (_, true) => track.title.clone(),
            _ => format!("{} \u{b7} {}", track.title, track.artist),
        };
        if to - from > 30.0 {
            c.text_mid(shown.font, &shown.font.head(&label, 12.0, to - from), (from + to) / 2.0, r.cy(), 12.0, rgb(CREAM, 0.85));
        }
    }

    /// What the buddy does right now.
    fn thought(&self, c: &mut Canvas, shown: &Shown, mind: Mind, place: &str, r: Rect) {
        let t = if shown.wave { self.born.elapsed().as_secs_f32() } else { 0.0 };
        let (gold, x, end) = (rgb(GOLD, 1.0), r.x + 9.0, r.x + r.w - 24.0);
        let label = match mind {
            Mind::Listens => {
                signs::microphone(c, x, r.cy(), false, gold);
                for i in 0..5 {
                    let i = i as f32;
                    let tall = 4.0 + 13.0 * (t * (6.0 + i * 0.9) + i * 1.3).sin().abs() * (0.55 + 0.45 * (t * 2.1 + i).cos().abs());
                    c.fill(Rect::new(end + i * 5.0 - 3.0, r.cy() - tall / 2.0, 3.0, tall), 1.5, gold);
                }
                "Listening".to_string()
            }
            Mind::Thinks => {
                c.mark(x, r.cy(), 9.0);
                for i in 0..3 {
                    let up = (t * 4.0 - i as f32 * 0.7).sin().max(0.0);
                    c.dot(end + 2.0 + i as f32 * 8.0, r.cy() - up * 3.0, 2.6, rgb(GOLD, 0.45 + 0.55 * up));
                }
                "Thinking".into()
            }
            Mind::Works => {
                c.mark(x, r.cy(), 9.0);
                let from = (t * 260.0) % 360.0;
                c.arc((end + 11.0, r.cy()), 7.0, from, from + 250.0, 2.0, gold);
                if place.is_empty() { "Working".into() } else { format!("Working in {place}") }
            }
            Mind::Live => {
                // Red, like every light that says somebody is listening.
                let red = 0.55 + 0.45 * (t * 2.6).sin().abs();
                c.dot(x, r.cy(), 5.0, rgb(RED, if shown.wave { red } else { 1.0 }));
                let (mid, half) = ((end + 11.0, r.cy()), 4.0);
                c.line(&[(mid.0 - half, mid.1 - half), (mid.0 + half, mid.1 + half)], 1.8, rgb(CREAM, 0.8));
                c.line(&[(mid.0 - half, mid.1 + half), (mid.0 + half, mid.1 - half)], 1.8, rgb(CREAM, 0.8));
                if place.is_empty() { "Live".into() } else { format!("Live: {place}") }
            }
        };
        let (from, to) = (x + 15.0, end - 8.0);
        c.text_mid(shown.font, &shown.font.head(&label, 12.5, to - from), (from + to) / 2.0, r.cy(), 12.5, rgb(CREAM, 0.95));
    }

    /// The buddy wants to do something. All of it can be read before the yes.
    fn asked(&mut self, c: &mut Canvas, shown: &Shown, a: &Ask, r: Rect) {
        self.spots.push((r, Press::Nothing));
        c.mark(r.x + PAD + 9.0, r.y + 25.0, 10.0);
        c.text(shown.font, &shown.font.head(&a.title, 14.5, r.w - 2.0 * PAD - 30.0), r.x + PAD + 28.0, r.y + 25.0, 14.5, rgb(CREAM, 1.0));
        let (seen, below) = (a.lines.len().min(ASKED), a.lines.len().saturating_sub(ASKED));
        if seen > 0 {
            let field = Rect::new(r.x + PAD, r.y + 46.0, r.w - 2.0 * PAD, seen as f32 * STEP + 14.0);
            c.fill(field, 11.0, rgb(TILE, 1.0));
            for (i, line) in a.lines.iter().skip(a.from).take(ASKED).enumerate() {
                c.text(shown.font, line, field.x + 12.0, field.y + 7.0 + STEP * (i as f32 + 0.5), 12.5, rgb(CREAM, 0.9));
            }
            if below > 0 {
                let bar = Rect::new(field.x + field.w - 7.0, field.y + 7.0, 3.0, field.h - 14.0);
                c.fill(bar, 1.5, rgb(LINE, 1.0));
                let tall = bar.h * ASKED as f32 / a.lines.len() as f32;
                let at = (bar.h - tall) * a.from as f32 / below as f32;
                c.fill(Rect { y: bar.y + at, h: tall, ..bar }, 1.5, rgb(GOLD, 1.0));
            }
        }
        let (y, faint) = (r.y + r.h - 27.0, if a.ready() { 1.0 } else { 0.45 });
        let mut right = r.x + r.w - PAD;
        for (name, press, wide) in [("Yes", Press::Say(Some(true)), 92.0), ("No", Press::Say(Some(false)), 76.0)] {
            let pill = Rect::new(right - wide, y - 15.0, wide, 30.0);
            let yes = press == Press::Say(Some(true));
            let hot = self.cursor.is_some_and(|(x, y)| pill.has(x, y));
            let back = match (yes, hot) {
                (true, true) => AMBER,
                (true, false) => GOLD,
                _ => TILE,
            };
            c.fill(pill, 15.0, rgb(back, faint));
            c.text_mid(shown.font, name, pill.cx(), pill.cy(), 13.5, rgb(if yes { ON_ACCENT } else { CREAM }, faint));
            self.spots.push((pill, press));
            right -= wide + 8.0;
        }
        if a.later {
            let pill = Rect::new(r.x + PAD, y - 13.0, 96.0, 26.0);
            let ink = self.button(c, pill, Press::Say(None), 0.7);
            c.text_mid(shown.font, "Ask me there", pill.cx(), y, 12.5, ink);
        } else if below > 0 {
            c.text(shown.font, "Scroll to read all of it", r.x + PAD, y, 12.0, rgb(DIM, 1.0));
        } else if a.say {
            c.text(shown.font, "You can also just say it", r.x + PAD, y, 12.0, rgb(DIM, 1.0));
        }
    }

    /// A round button. Gives the ink for its sign.
    fn button(&mut self, c: &mut Canvas, r: Rect, press: Press, strong: f32) -> Color {
        let hot = self.cursor.is_some_and(|(x, y)| r.has(x, y));
        if hot {
            c.fill(r, r.h / 2.0, rgb(GOLD, 0.2));
        }
        self.spots.push((r, press));
        rgb(CREAM, if hot { 1.0 } else { strong })
    }

    fn header(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let y = r.y + 19.0;
        let mut x = r.x + PAD - 8.0;
        let all: Vec<Tab> =
            Tab::ALL.into_iter().filter(|t| t.exists(shown.clipboard, shown.files, shown.today, shown.phones.is_some())).collect();
        // All of them only fit a little closer together.
        let wide = if all.len() > 7 { 27.0 } else { 30.0 };
        for tab in all {
            let on = self.tab == tab;
            let label = if on { shown.font.width(tab.label(), 12.5) + 9.0 } else { 0.0 };
            let (pill, mid) = (Rect::new(x, y - 12.0, wide + label, 24.0), x + wide / 2.0);
            let ink = self.button(c, pill, Press::Tab(tab), 0.55);
            let ink = if on { rgb(GOLD, 1.0) } else { ink };
            if on {
                c.fill(pill, 12.0, rgb(GOLD, 0.16));
                c.text(shown.font, tab.label(), x + wide - 2.0, y, 12.5, ink);
            }
            match tab {
                Tab::Phone => signs::phone(c, mid, y, ink),
                Tab::Home => signs::house(c, mid, y, ink),
                Tab::Notices => signs::bell(c, mid, y, false, ink),
                Tab::Calendar => signs::calendar(c, mid, y, ink),
                Tab::Timer => signs::clock(c, mid, y, ink),
                Tab::Clips => signs::clipboard(c, mid, y, ink),
                Tab::Files => signs::shelf(c, mid, y, ink),
                Tab::Today => signs::cloud(c, mid, y, 1.0, ink),
            }
            if tab == Tab::Notices && self.unread > 0 {
                c.dot(mid + 6.0, y - 6.0, 2.8, rgb(GOLD, 1.0));
            }
            x += pill.w + 0.5;
        }
        let end = r.x + r.w - PAD + 6.0;
        let ink = self.button(c, Rect::new(end - 26.0, y - 13.0, 26.0, 26.0), Press::Switches, 0.7);
        signs::gear(c, end - 13.0, y, ink);
        let ink = self.button(c, Rect::new(end - 54.0, y - 13.0, 26.0, 26.0), Press::Quiet, 0.7);
        signs::bell(c, end - 41.0, y, shown.quiet, if shown.quiet { rgb(GOLD, 1.0) } else { ink });
    }

    fn home(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let top = r.y + BODY;
        let Some(track) = shown.track else {
            c.text_mid(shown.font, shown.time, r.cx(), top + 32.0, 46.0, rgb(CREAM, 1.0));
            let mut date = Local::now().format("%A, %-d %B").to_string();
            if let Some(w) = shown.weather {
                date = format!("{date}   {}\u{b0}", w.now);
                let wide = shown.font.width(&date, 14.0);
                signs::sky(c, r.cx() + wide / 2.0 + 14.0, top + 74.0, 0.9, w.sky, w.day);
            }
            c.text_mid(shown.font, &date, r.cx(), top + 74.0, 14.0, rgb(CREAM, 0.62));
            let news = match self.unread {
                0 => return,
                1 => "1 new notification".to_string(),
                n => format!("{n} new notifications"),
            };
            let row = Rect::new(r.cx() - 90.0, top + 94.0, 180.0, 24.0);
            self.button(c, row, Press::Tab(Tab::Notices), 1.0);
            c.text_mid(shown.font, &news, r.cx(), row.cy(), 13.0, rgb(GOLD, 1.0));
            return;
        };
        let art = Rect::new(r.x + PAD, top + 6.0, 112.0, 112.0);
        cover(c, track, art, 14.0);
        c.outline(art.grow(-0.5), 14.0, 1.0, rgb(AMBER, 0.38));
        let (x, wide) = (art.x + art.w + 16.0, r.w - 2.0 * PAD - art.w - 16.0);
        c.text(shown.font, &shown.font.head(&track.title, 16.0, wide), x, top + 16.0, 16.0, rgb(CREAM, 1.0));
        let by = if track.artist.is_empty() { track.app.clone() } else { format!("{}  \u{b7}  {}", track.artist, track.app) };
        c.text(shown.font, &shown.font.head(&by, 13.0, wide), x, top + 37.0, 13.0, rgb(CREAM, 0.62));
        if track.length > 0.5 {
            let now = track.now();
            let near = Rect::new(x, top + 50.0, wide, 16.0);
            let hot = self.cursor.is_some_and(|(cx, cy)| near.has(cx, cy));
            self.spots.push((near, Press::Seek(0.0)));
            let tall = if hot { 6.0 } else { 4.0 };
            let bar = Rect::new(x, top + 58.0 - tall / 2.0, wide, tall);
            c.fill(bar, tall / 2.0, rgb(LINE, 1.0));
            c.fill(Rect { w: (wide * (now / track.length) as f32).max(tall), ..bar }, tall / 2.0, rgb(GOLD, 1.0));
            c.text(shown.font, &clock(now), x, top + 71.0, 11.0, rgb(DIM, 1.0));
            let end = clock(track.length);
            c.text(shown.font, &end, x + wide - shown.font.width(&end, 11.0), top + 71.0, 11.0, rgb(DIM, 1.0));
        }
        let (mid, y) = (x + wide / 2.0, top + 98.0);
        let round = |x: f32| Rect::new(x - 19.0, y - 19.0, 38.0, 38.0);
        let faint = |on: bool, ink: Color| if on { ink } else { rgb(CREAM, 0.3) };
        let ink = self.button(c, round(mid - 52.0), Press::Back, 0.95);
        signs::skip(c, mid - 52.0, y, -1.0, faint(track.back, ink));
        let ink = self.button(c, round(mid), Press::Play, 1.0);
        if track.playing {
            signs::pause(c, mid, y, 1.15, ink)
        } else {
            signs::play(c, mid, y, 1.15, ink)
        }
        let ink = self.button(c, round(mid + 52.0), Press::Next, 0.95);
        signs::skip(c, mid + 52.0, y, 1.0, faint(track.next, ink));
    }

    fn list(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let top = r.y + BODY + 2.0;
        if self.notices.is_empty() {
            signs::bell(c, r.cx(), top + 74.0, false, rgb(AMBER, 0.6));
            c.text_mid(shown.font, "Nothing new", r.cx(), top + 100.0, 14.0, rgb(CREAM, 0.62));
            return;
        }
        let clear = Rect::new(r.x + r.w - PAD - 100.0, r.y + 7.0, 46.0, 24.0);
        let ink = self.button(c, clear, Press::Clear, 0.7);
        c.text_mid(shown.font, "Clear", clear.cx(), clear.cy(), 12.5, ink);
        let list: Vec<Notice> = self.notices.iter().skip(self.scroll).take(ROWS).cloned().collect();
        for (i, n) in list.iter().enumerate() {
            let row = Rect::new(r.x + 10.0, top + i as f32 * ROW, r.w - 20.0, ROW - 2.0);
            let hot = self.cursor.is_some_and(|(x, y)| row.has(x, y));
            c.fill(row, 11.0, if hot { rgb(GOLD, 0.15) } else { rgb(TILE, 0.7) });
            self.spots.push((row, Press::Notice(n.id)));
            sender(c, shown, n, Rect::new(row.x + 8.0, row.cy() - 15.0, 30.0, 30.0));
            let (x, end) = (row.x + 48.0, row.x + row.w - 10.0);
            if hot {
                let ink = self.button(c, Rect::new(end - 22.0, row.cy() - 12.0, 24.0, 24.0), Press::Drop(n.id), 0.8);
                signs::cross(c, end - 10.0, row.cy(), ink);
            } else {
                c.text(shown.font, &n.time, end - shown.font.width(&n.time, 11.5), row.y + 15.0, 11.5, rgb(DIM, 1.0));
            }
            let title = if n.title.is_empty() { &n.app } else { &n.title };
            let y = if n.body.is_empty() { row.cy() } else { row.y + 15.0 };
            c.text(shown.font, &shown.font.head(title, 13.5, end - x - 44.0), x, y, 13.5, rgb(if n.urgent { RED } else { CREAM }, 1.0));
            c.text(shown.font, &shown.font.head(&n.body, 12.5, end - x - 28.0), x, row.y + 32.0, 12.5, rgb(CREAM, 0.62));
        }
        self.how_far(c, r, self.notices.len());
    }

    /// How far down a list is.
    fn how_far(&self, c: &mut Canvas, r: Rect, all: usize) {
        if all > ROWS {
            let track = ROWS as f32 * ROW - 2.0;
            let tall = track * ROWS as f32 / all as f32;
            let y = r.y + BODY + 2.0 + (track - tall) * self.scroll as f32 / (all - ROWS) as f32;
            c.fill(Rect::new(r.x + r.w - 7.0, y, 3.0, tall), 1.5, rgb(GOLD, 0.55));
        }
    }

    /// Files that wait here. They can be dropped on it and dragged away.
    fn shelved(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let top = r.y + BODY + 2.0;
        if self.files.is_empty() {
            signs::shelf(c, r.cx(), top + 58.0, rgb(AMBER, 0.6));
            c.text_mid(shown.font, "Drop files here to keep them close", r.cx(), top + 86.0, 14.0, rgb(CREAM, 0.62));
        } else {
            let clear = Rect::new(r.x + r.w - PAD - 100.0, r.y + 7.0, 46.0, 24.0);
            let ink = self.button(c, clear, Press::UnshelveAll, 0.7);
            c.text_mid(shown.font, "Clear", clear.cx(), clear.cy(), 12.5, ink);
        }
        let from = self.scroll * COLUMNS;
        for (i, held) in self.files.clone().iter().enumerate().skip(from).take(LINES * COLUMNS) {
            let (column, line) = ((i - from) % COLUMNS, (i - from) / COLUMNS);
            let cell = Rect::new(r.x + 10.0 + column as f32 * CELL.0, top + line as f32 * CELL.1, CELL.0 - 2.0, CELL.1 - 2.0);
            let hot = self.cursor.is_some_and(|(x, y)| cell.has(x, y));
            if hot {
                c.fill(cell, 11.0, rgb(GOLD, 0.15));
            }
            self.spots.push((cell, Press::File(i)));
            tile(c, shown.font, held, Rect::new(cell.cx() - 23.0, cell.y + 6.0, 46.0, 46.0));
            c.text_mid(shown.font, &shown.font.head(&held.name(), 11.5, cell.w - 10.0), cell.cx(), cell.y + 63.0, 11.5, rgb(CREAM, 0.85));
            if hot {
                let at = Rect::new(cell.x + cell.w - 21.0, cell.y + 1.0, 20.0, 20.0);
                let ink = self.button(c, at, Press::Unshelve(i), 0.8);
                signs::cross(c, at.cx(), at.cy(), ink);
            }
        }
        let snip = Rect::new(r.cx() - 62.0, r.y + r.h - 36.0, 124.0, 26.0);
        c.fill(snip, 13.0, rgb(TILE, 1.0));
        let ink = self.button(c, snip, Press::Snip, 0.85);
        signs::scissors(c, snip.x + 20.0, snip.cy(), ink);
        c.text(shown.font, "Take a snip", snip.x + 34.0, snip.cy(), 12.5, ink);
    }

    /// What was copied. A click copies it again.
    fn copied(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let top = r.y + BODY + 2.0;
        if self.clips.is_empty() {
            signs::clipboard(c, r.cx(), top + 74.0, rgb(AMBER, 0.6));
            c.text_mid(shown.font, "Nothing copied yet", r.cx(), top + 100.0, 14.0, rgb(CREAM, 0.62));
            return;
        }
        let clear = Rect::new(r.x + r.w - PAD - 100.0, r.y + 7.0, 46.0, 24.0);
        let ink = self.button(c, clear, Press::ForgetAll, 0.7);
        c.text_mid(shown.font, "Clear", clear.cx(), clear.cy(), 12.5, ink);
        for i in 0..ROWS.min(self.clips.len() - self.scroll) {
            let at = self.scroll + i;
            let row = Rect::new(r.x + 10.0, top + i as f32 * ROW, r.w - 20.0, ROW - 2.0);
            let hot = self.cursor.is_some_and(|(x, y)| row.has(x, y));
            c.fill(row, 11.0, if hot { rgb(GOLD, 0.15) } else { rgb(TILE, 0.7) });
            self.spots.push((row, Press::Copy(at)));
            let end = row.x + row.w - 10.0;
            let (head, much) = self.clips[at].about();
            let mut x = row.x + 14.0;
            if let Clip::Picture(_, small) = &self.clips[at] {
                let place = Rect::new(row.x + 8.0, row.y + 6.0, 58.0, row.h - 12.0);
                c.cover(small, place, 6.0);
                c.outline(place.grow(-0.5), 6.0, 1.0, rgb(AMBER, 0.38));
                x = place.x + place.w + 12.0;
            }
            let y = if much.is_empty() { row.cy() } else { row.y + 15.0 };
            c.text(shown.font, &shown.font.head(&head, 13.5, end - x - 32.0), x, y, 13.5, rgb(CREAM, 1.0));
            c.text(shown.font, &much, x, row.y + 32.0, 12.0, rgb(DIM, 1.0));
            if hot {
                let ink = self.button(c, Rect::new(end - 22.0, row.cy() - 12.0, 24.0, 24.0), Press::Forget(at), 0.8);
                signs::cross(c, end - 10.0, row.cy(), ink);
            }
        }
        self.how_far(c, r, self.clips.len());
    }

    fn calendar(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let today = Local::now().date_naive();
        let Some((first, days)) = month(today, self.month) else { return };
        let top = r.y + BODY + 14.0;
        let (left, wide) = (r.x + PAD + 6.0, (r.w - 2.0 * PAD - 12.0) / 7.0);
        c.text(shown.font, &first.format("%B %Y").to_string(), left + 6.0, top, 15.0, rgb(GOLD, 1.0));
        let end = left + 7.0 * wide;
        for (x, way) in [(end - 46.0, -1), (end - 14.0, 1)] {
            let ink = self.button(c, Rect::new(x - 13.0, top - 13.0, 26.0, 26.0), Press::Month(way), 0.8);
            signs::arrow(c, x, top, way as f32, ink);
        }
        if self.month != 0 {
            let pill = Rect::new(end - 128.0, top - 11.0, 56.0, 22.0);
            let ink = self.button(c, pill, Press::Today, 0.8);
            c.text_mid(shown.font, "Today", pill.cx(), top, 12.5, ink);
        }
        for (i, name) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].into_iter().enumerate() {
            c.text_mid(shown.font, name, left + (i as f32 + 0.5) * wide, top + 26.0, 11.5, rgb(DIM, 1.0));
        }
        for (i, day) in days.into_iter().enumerate() {
            let (x, y) = (left + ((i % 7) as f32 + 0.5) * wide, top + 49.0 + (i / 7) as f32 * 25.0);
            let ink = if day == today {
                c.dot(x, y, 12.0, rgb(GOLD, 1.0));
                rgb(ON_ACCENT, 1.0)
            } else if day.month() != first.month() {
                rgb(CREAM, 0.25)
            } else {
                rgb(CREAM, if i % 7 > 4 { 0.66 } else { 1.0 })
            };
            c.text_mid(shown.font, &day.day().to_string(), x, y, 13.0, ink);
        }
    }

    /// The weather, and the year on GitHub under it.
    fn today(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let top = r.y + BODY + 4.0;
        let (l, right) = (r.x + PAD, r.x + r.w - PAD);
        if let Some(w) = shown.weather {
            signs::sky(c, l + 22.0, top + 24.0, 2.1, w.sky, w.day);
            let now = format!("{}\u{b0}", w.now);
            c.text(shown.font, &now, l + 50.0, top + 24.0, 34.0, rgb(CREAM, 1.0));
            let x = l + 62.0 + shown.font.width(&now, 34.0);
            c.text(shown.font, w.sky.name(), x, top + 16.0, 14.0, rgb(GOLD, 1.0));
            c.text(shown.font, &format!("Feels like {}\u{b0}", w.feels), x, top + 34.0, 12.0, rgb(DIM, 1.0));
            let place = shown.font.head(&w.place, 12.5, 130.0);
            let pill = Rect::new(right - shown.font.width(&place, 12.5) - 20.0, top + 4.0, shown.font.width(&place, 12.5) + 20.0, 24.0);
            let ink = self.button(c, pill, Press::Tell(Wanted::City), 0.7);
            c.text_mid(shown.font, &place, pill.cx(), pill.cy(), 12.5, ink);
            let parts: Vec<&Part> = w.hours.iter().take(5).chain(w.days.iter().take(5)).collect();
            let wide = (right - l) / parts.len().max(1) as f32;
            for (i, part) in parts.iter().enumerate() {
                let x = l + (i as f32 + 0.5) * wide;
                if i == w.hours.len().min(5) {
                    c.fill(Rect::new(x - wide / 2.0, top + 62.0, 1.0, 52.0), 0.0, rgb(AMBER, 0.28));
                }
                c.text_mid(shown.font, &part.when, x, top + 62.0, 11.0, rgb(DIM, 1.0));
                signs::sky(c, x, top + 84.0, 0.95, part.sky, part.day);
                c.text_mid(shown.font, &format!("{}\u{b0}", part.high), x, top + 108.0, 12.5, rgb(CREAM, 1.0));
            }
        } else {
            signs::sky(c, r.cx(), top + 34.0, 2.1, Sky::Some, true);
            if shown.city {
                c.text_mid(shown.font, "Asking for the weather", r.cx(), top + 82.0, 13.5, rgb(CREAM, 0.62));
            } else {
                self.wide_button(c, shown, r.cx(), top + 82.0, "Pick your city", Press::Tell(Wanted::City));
            }
        }
        let top = top + 124.0;
        c.fill(Rect::new(l, top, right - l, 1.0), 0.0, rgb(AMBER, 0.28));
        if shown.github.is_empty() {
            return self.wide_button(c, shown, r.cx(), top + 56.0, "Show my year on GitHub", Press::Tell(Wanted::Github));
        }
        let note = match shown.year {
            Year::Asks => "Asking GitHub",
            Year::Silent => "GitHub does not answer",
            Year::Known(days) => return self.year(c, shown, days, Rect::new(l, top, right - l, 118.0)),
        };
        c.text_mid(shown.font, note, r.cx(), top + 42.0, 13.5, rgb(CREAM, 0.62));
        self.wide_button(c, shown, r.cx(), top + 76.0, shown.github, Press::Tell(Wanted::Github));
    }

    /// A square for each day, a column for each week, in the color of the theme.
    fn year(&mut self, c: &mut Canvas, shown: &Shown, days: &[Day], r: Rect) {
        let Some(first) = days.first().map(|d| d.date) else { return };
        // Columns begin on Sunday, also if the page does not.
        let lead = first.weekday().num_days_from_sunday() as usize;
        let weeks = (lead + days.len()).div_ceil(7).max(1);
        let step = r.w / weeks as f32;
        let side = (step - 1.6).max(2.0);
        let (top, square) = (r.y + 41.0, |i: usize| (((lead + i) / 7) as f32 * step, ((lead + i) % 7) as f32 * step));
        let shade = |level: u8| match level {
            0 => rgb(CREAM, 0.07),
            l => rgb(GOLD, [0.3, 0.52, 0.76, 1.0][usize::from(l.min(4)) - 1]),
        };
        let total: u32 = days.iter().map(|d| d.count).sum();
        let (count, name) = (thousands(total), shown.font.head(shown.github, 12.5, 150.0));
        c.text(shown.font, &count, r.x, r.y + 17.0, 13.5, rgb(CREAM, 1.0));
        c.text(shown.font, "contributions in the last year", r.x + shown.font.width(&count, 13.5) + 5.0, r.y + 17.0, 12.5, rgb(DIM, 1.0));
        let wide = shown.font.width(&name, 12.5);
        let ink = self.button(c, Rect::new(r.x + r.w - wide - 9.0, r.y + 6.0, wide + 18.0, 22.0), Press::Tell(Wanted::Github), 0.8);
        c.text(shown.font, &name, r.x + r.w - wide, r.y + 17.0, 12.5, ink);
        let mut free = 0.0;
        for (i, day) in days.iter().enumerate() {
            let (x, y) = square(i);
            c.fill(Rect::new(r.x + x, top + y, side, side), 1.6, shade(day.level));
            // The name of a month over its first whole week.
            if day.date.day() <= 7 && (lead + i) % 7 == 0 {
                let month = day.date.format("%b").to_string();
                let wide = shown.font.width(&month, 9.5);
                if x >= free && x + wide <= r.w {
                    c.text(shown.font, &month, r.x + x, r.y + 33.0, 9.5, rgb(DIM, 0.9));
                    free = x + wide + 6.0;
                }
            }
        }
        let all = Rect::new(r.x, top, r.w, 7.0 * step);
        self.spots.push((all, Press::Web(format!("https://github.com/{}", shown.github))));
        let under = self.cursor.filter(|(x, y)| all.has(*x, *y)).and_then(|(x, y)| {
            let at = ((x - all.x) / step) as usize * 7 + ((y - all.y) / step) as usize;
            at.checked_sub(lead).and_then(|i| days.get(i).map(|d| (i, d)))
        });
        let y = r.y + 106.0;
        if let Some((i, day)) = under {
            let (left, up) = square(i);
            c.outline(Rect::new(r.x + left - 1.0, top + up - 1.0, side + 2.0, side + 2.0), 2.4, 1.2, rgb(CREAM, 1.0));
            let text = format!("{} on {}", thousands(day.count), day.date.format("%A, %-d %B"));
            c.text(shown.font, &text, r.x, y, 11.5, rgb(CREAM, 1.0));
        } else {
            let today = Local::now().date_naive();
            let on = |date: Option<NaiveDate>| days.iter().rev().take(3).find(|d| Some(d.date) == date).map_or(0, |d| d.count);
            let mut x = r.x;
            for (word, n) in [("Today", on(Some(today))), ("Yesterday", on(today.pred_opt()))] {
                let n = thousands(n);
                c.text(shown.font, word, x, y, 11.5, rgb(DIM, 1.0));
                x += shown.font.width(word, 11.5) + 5.0;
                c.text(shown.font, &n, x, y, 11.5, rgb(CREAM, 1.0));
                x += shown.font.width(&n, 11.5) + 14.0;
            }
        }
        let mut x = r.x + r.w - shown.font.width("More", 10.5);
        c.text(shown.font, "More", x, y, 10.5, rgb(DIM, 1.0));
        x -= 5.0;
        for level in (0..5).rev() {
            x -= 8.5;
            c.fill(Rect::new(x, y - 3.0, 6.5, 6.5), 1.6, shade(level));
        }
        c.text(shown.font, "Less", x - 6.0 - shown.font.width("Less", 10.5), y, 10.5, rgb(DIM, 1.0));
    }

    fn wide_button(&mut self, c: &mut Canvas, shown: &Shown, x: f32, y: f32, text: &str, press: Press) {
        let wide = shown.font.width(text, 13.0) + 32.0;
        let r = Rect::new(x - wide / 2.0, y - 14.0, wide, 28.0);
        c.fill(r, 14.0, rgb(TILE, 1.0));
        let ink = self.button(c, r, press, 0.85);
        c.text_mid(shown.font, text, x, y, 13.0, ink);
    }

    fn focus(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let top = r.y + BODY;
        for (i, (work, name)) in [(true, "Focus"), (false, "Break")].into_iter().enumerate() {
            let pill = Rect::new(r.cx() - 74.0 + i as f32 * 76.0, top + 4.0, 72.0, 24.0);
            let ink = self.button(c, pill, Press::Mode(work), 0.7);
            let on = self.timer.work == work;
            if on {
                c.fill(pill, 12.0, rgb(GOLD, 1.0));
            }
            c.text_mid(shown.font, name, pill.cx(), pill.cy(), 12.5, if on { rgb(ON_ACCENT, 1.0) } else { ink });
        }
        c.text_mid(shown.font, &self.timer.label(), r.cx(), top + 60.0, 46.0, rgb(CREAM, 1.0));
        let y = top + 112.0;
        let go = Rect::new(r.cx() - 46.0, y - 15.0, 92.0, 30.0);
        self.spots.push((go, Press::Go));
        let hot = self.cursor.is_some_and(|(x, y)| go.has(x, y));
        c.fill(go, 15.0, rgb(if hot { AMBER } else { GOLD }, 1.0));
        c.text_mid(shown.font, if self.timer.runs() { "Pause" } else { "Start" }, r.cx(), y, 13.5, rgb(ON_ACCENT, 1.0));
        for (x, press, name) in
            [(-128.0, Press::Minutes(-5), "-5 min"), (62.0, Press::Minutes(5), "+5 min"), (130.0, Press::Reset, "Reset")]
        {
            let pill = Rect::new(r.cx() + x, y - 13.0, 64.0, 26.0);
            let ink = self.button(c, pill, press, 0.8);
            c.text_mid(shown.font, name, pill.cx(), y, 12.5, ink);
        }
    }

    fn pop(&mut self, c: &mut Canvas, shown: &Shown, pop: &Pop, r: Rect) {
        let (x, y) = (r.x + 27.0, r.cy());
        let (text, end) = (r.x + 48.0, r.x + r.w - 18.0);
        let white = rgb(CREAM, 1.0);
        let mut words = |left: &str, right: &str, ink: Color| {
            let used = shown.font.width(right, 13.0);
            c.text(shown.font, right, end - used, y, 13.0, rgb(DIM, 1.0));
            c.text(shown.font, &shown.font.head(left, 14.0, end - used - text - 10.0), text, y, 14.0, ink);
        };
        match pop {
            Pop::Sound(level, muted) => {
                let text = if *muted { "Muted".to_string() } else { format!("{:.0}", level * 100.0) };
                meter(c, shown.font, r, if *muted { 0.0 } else { *level }, &text);
                speaker(c, x, y, if *muted { 0.0 } else { *level }, white);
            }
            Pop::Light(level) => {
                meter(c, shown.font, r, *level, &format!("{:.0}", level * 100.0));
                signs::sun(c, x, y, white);
            }
            Pop::Mic(off) => {
                words("Microphone", if *off { "Muted" } else { "On" }, white);
                signs::microphone(c, x, y, *off, if *off { rgb(RED, 1.0) } else { rgb(GOLD, 1.0) });
            }
            Pop::Battery(percent, charging) => {
                let (what, ink) = match (charging, *percent <= 20) {
                    (true, _) => ("Charging", rgb(GOLD, 1.0)),
                    (_, true) => ("Battery low", rgb(RED, 1.0)),
                    _ => ("On battery", white),
                };
                words(what, &format!("{percent}%"), ink);
                battery(c, x - 11.0, y, *percent, *charging, ink);
            }
            Pop::Screens(way) => {
                words("Screens", way, white);
                signs::screens(c, x, y, rgb(GOLD, 1.0));
            }
            Pop::Wifi(name) => {
                words(name.as_deref().unwrap_or("Wi-Fi"), if name.is_some() { "Connected" } else { "Disconnected" }, white);
                network(c, x, y, if name.is_some() { Network::Wifi(100) } else { Network::Off }, rgb(GOLD, 1.0));
            }
            Pop::Blue(name, on, charge) | Pop::Pad(name, on, charge) => {
                let right = match (on, charge) {
                    (true, Some(p)) => format!("{p}%"),
                    (true, None) => "Connected".into(),
                    _ => "Disconnected".into(),
                };
                words(name, &right, white);
                let sign = if matches!(pop, Pop::Pad(..)) { signs::pad } else { signs::blue };
                sign(c, x, y, rgb(GOLD, if *on { 1.0 } else { 0.45 }));
            }
            Pop::Timer(work) => {
                words(if *work { "Time for a break" } else { "Back to work" }, "Click to start", white);
                signs::clock(c, x, y, rgb(GOLD, 1.0));
                self.spots.push((r, Press::Go));
            }
            Pop::Shot(Some(small), copied) => {
                let picture = Rect::new(r.x + 14.0, r.y + 12.0, 100.0, r.h - 24.0);
                c.cover(small, picture, 8.0);
                c.outline(picture.grow(-0.5), 8.0, 1.0, rgb(AMBER, 0.5));
                let x = r.x + 128.0;
                c.text(shown.font, if *copied { "Saved and copied" } else { "Screenshot saved" }, x, r.cy() - 10.0, 14.0, white);
                c.text(shown.font, "Pictures, Screenshots", x, r.cy() + 11.0, 12.5, rgb(DIM, 1.0));
            }
            Pop::Film(Some((path, small))) => {
                let picture = Rect::new(r.x + 14.0, r.y + 12.0, 100.0, r.h - 24.0);
                match small {
                    Some(small) => c.cover(small, picture, 8.0),
                    None => c.fill(picture, 8.0, rgb(TILE, 1.0)),
                }
                c.outline(picture.grow(-0.5), 8.0, 1.0, rgb(AMBER, 0.5));
                c.dot(picture.cx(), picture.cy(), 14.0, rgb(PAGE, 0.8));
                signs::play(c, picture.cx(), picture.cy(), 0.8, rgb(GOLD, 1.0));
                let x = r.x + 128.0;
                c.text(shown.font, "Recording saved", x, r.cy() - 10.0, 14.0, white);
                c.text(shown.font, "Videos, Recordings", x, r.cy() + 11.0, 12.5, rgb(DIM, 1.0));
                self.spots.push((r, Press::Show(path.clone())));
            }
            Pop::Film(None) => {
                words("No recording", "Something went wrong", rgb(RED, 1.0));
                signs::cross(c, x, y, rgb(RED, 1.0));
            }
            Pop::Text(text) if text.is_empty() => {
                words("No text there", "Try a larger part", white);
                signs::cross(c, x, y, rgb(AMBER, 1.0));
            }
            Pop::Text(text) => {
                let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
                words(&shown.font.head(&line, 14.0, 230.0), "Copied", white);
                signs::clipboard(c, x, y, rgb(GOLD, 1.0));
            }
            Pop::Shot(None, _) => {
                words("No screenshot", "Something went wrong", rgb(RED, 1.0));
                signs::cross(c, x, y, rgb(RED, 1.0));
            }
            Pop::Color(name, [red, green, blue]) => {
                words(name, "Copied", white);
                c.dot(x, y, 9.0, rgb(u32::from_be_bytes([0, *red, *green, *blue]), 1.0));
                c.ring(x, y, 9.5, 1.2, rgb(CREAM, 0.7));
            }
            Pop::Phone(text) => {
                words(text, "", white);
                signs::phone(c, x, y, rgb(GOLD, 1.0));
            }
            Pop::Came(file) => {
                words(&file.file_name().unwrap_or_default().to_string_lossy(), "From your phone", white);
                signs::phone(c, x, y, rgb(GOLD, 1.0));
                self.spots.push((r, Press::Show(file.clone())));
            }
            Pop::Notice(n) => self.notice(c, shown, n, r),
            Pop::Ask(a) => self.asked(c, shown, a, r),
        }
    }

    fn notice(&mut self, c: &mut Canvas, shown: &Shown, n: &Notice, r: Rect) {
        self.spots.push((r, Press::Notice(n.id)));
        sender(c, shown, n, Rect::new(r.x + 16.0, r.y + 16.0, 42.0, 42.0));
        let (x, mut end) = (r.x + 70.0, r.x + r.w - 16.0);
        let origin = n.origin();
        // Where it came from makes room for the cross under the cursor.
        if origin.is_empty() || self.cursor.is_some() {
            let ink = self.button(c, Rect::new(end - 18.0, r.y + 10.0, 24.0, 24.0), Press::Drop(n.id), 0.6);
            signs::cross(c, end - 6.0, r.y + 22.0, ink);
        } else {
            let origin = shown.font.head(&origin, 11.5, 180.0);
            let used = shown.font.width(&origin, 11.5);
            c.text(shown.font, &origin, end - used, r.y + 21.0, 11.5, rgb(DIM, 1.0));
            end -= used - 14.0;
        }
        let title = if n.title.is_empty() { &n.app } else { &n.title };
        let ink = rgb(if n.urgent { RED } else { CREAM }, 1.0);
        let wide = end - x - 24.0;
        let end = r.x + r.w - 16.0;
        if n.body.is_empty() {
            c.text(shown.font, &shown.font.head(title, 14.5, wide), x, r.y + 37.0, 14.5, ink);
        } else {
            let (one, two) = halves(shown.font, &n.body, 12.5, end - x);
            let up = if two.is_empty() { 28.0 } else { 20.0 };
            c.text(shown.font, &shown.font.head(title, 14.5, wide), x, r.y + up, 14.5, ink);
            c.text(shown.font, &one, x, r.y + up + 19.0, 12.5, rgb(CREAM, 0.7));
            c.text(shown.font, &two, x, r.y + up + 35.0, 12.5, rgb(CREAM, 0.7));
        }
        if let Some(wish) = &n.reply {
            return self.field(c, shown, n.id, wish, Rect::new(x, r.y + 73.0, end - x, 29.0));
        }
        let mut x = x;
        for (id, name) in n.buttons() {
            let name = shown.font.head(name, 12.5, 90.0);
            let pill = Rect::new(x, r.y + 76.0, shown.font.width(&name, 12.5) + 24.0, 26.0);
            c.fill(pill, 13.0, rgb(GOLD, 0.16));
            let ink = self.button(c, pill, Press::Answer(n.id, id.clone()), 1.0);
            c.text_mid(shown.font, &name, pill.cx(), pill.cy(), 12.5, ink);
            x += pill.w + 8.0;
        }
    }
}

impl Notch {
    /// Where an answer is written, with the button that sends it.
    fn field(&mut self, c: &mut Canvas, shown: &Shown, id: u32, wish: &str, r: Rect) {
        let send = Rect::new(r.x + r.w - 58.0, r.y, 58.0, r.h);
        let field = Rect { w: r.w - 66.0, ..r };
        let y = field.cy();
        let typed = self.typing.as_deref();
        c.fill(field, r.h / 2.0, rgb(TILE, 1.0));
        c.outline(field.grow(-0.5), r.h / 2.0, 1.0, rgb(AMBER, if typed.is_some() { 0.75 } else { 0.38 }));
        self.spots.push((field, Press::Write(id)));
        let (x, room) = (field.x + 14.0, field.w - 30.0);
        match typed {
            Some(text) => {
                // The end of it is where somebody types.
                let seen = shown.font.tail(text, 13.0, room);
                c.text(shown.font, seen, x, y, 13.0, rgb(CREAM, 1.0));
                let at = x + shown.font.width(seen, 13.0) + 1.5;
                c.fill(Rect::new(at, y - 7.5, 1.4, 15.0), 0.7, rgb(GOLD, 1.0));
            }
            None => c.text(shown.font, &shown.font.head(wish, 13.0, room), x, y, 13.0, rgb(DIM, 1.0)),
        }
        let full = typed.is_some_and(|t| !t.trim().is_empty());
        let hot = full && self.cursor.is_some_and(|(x, y)| send.has(x, y));
        c.fill(send, r.h / 2.0, rgb(if hot { AMBER } else { GOLD }, if full { 1.0 } else { 0.35 }));
        c.text_mid(shown.font, "Send", send.cx(), y, 13.0, rgb(ON_ACCENT, 1.0));
        self.spots.push((send, if full { Press::Send(id) } else { Press::Write(id) }));
    }

    /// The phone: how it is, and what can be done with it from here.
    fn phone(&mut self, c: &mut Canvas, shown: &Shown, r: Rect) {
        let phones = shown.phones.unwrap_or_default();
        let top = r.y + BODY + 4.0;
        let (l, right) = (r.x + PAD, r.x + r.w - PAD);
        let Some(p) = phone::main(phones).or_else(|| phones.iter().find(|p| p.linked)) else {
            return self.link(c, shown, phones, r);
        };
        let body = Rect::new(l, top, 32.0, 58.0);
        if let Some((percent, _)) = p.battery {
            let tall = (body.h - 6.0) * f32::from(percent) / 100.0;
            let ink = rgb(if percent <= 15 { RED } else { GOLD }, 1.0);
            c.fill(Rect::new(body.x + 3.0, body.y + body.h - 3.0 - tall, body.w - 6.0, tall), 4.0, ink);
        }
        c.outline(body.grow(-0.7), 7.0, 1.4, rgb(AMBER, if p.here { 0.9 } else { 0.4 }));
        let x = l + 46.0;
        c.text(shown.font, &shown.font.head(&p.name, 16.0, 190.0), x, top + 10.0, 16.0, rgb(CREAM, 1.0));
        let charge = match p.battery {
            Some((percent, true)) => format!("{percent}%, charging"),
            Some((percent, false)) => format!("{percent}%"),
            None if p.here => "Linked".into(),
            None => "Not here right now".into(),
        };
        c.text(shown.font, &charge, x, top + 31.0, 12.5, rgb(CREAM, 0.7));
        let place = if p.here { "Same Wi-Fi, connected" } else { "It has to be awake and in the same Wi-Fi" };
        c.text(shown.font, place, x, top + 48.0, 12.5, rgb(CREAM, 0.7));
        if p.here {
            let pill = Rect::new(right - 136.0, top + 2.0, 136.0, 28.0);
            c.fill(pill, 14.0, rgb(GOLD, 0.16));
            let ink = self.button(c, pill, Press::Phone(Deed::Paste), 1.0);
            signs::clipboard(c, pill.x + 20.0, pill.cy(), ink);
            c.text(shown.font, "Paste to phone", pill.x + 33.0, pill.cy(), 12.5, ink);
        }
        // Its screen can also come over a cable, without the Wi-Fi.
        let tiles = [("Ring it", Deed::Ring, p.here), ("Send files", Deed::Files, p.here), ("Its screen", Deed::Screen, true)];
        let wide = (right - l - 8.0 * (tiles.len() - 1) as f32) / tiles.len() as f32;
        for (i, (name, deed, on)) in tiles.into_iter().enumerate() {
            let tile = Rect::new(l + i as f32 * (wide + 8.0), top + 72.0, wide, 62.0);
            let hot = on && self.cursor.is_some_and(|(x, y)| tile.has(x, y));
            c.fill(tile, 13.0, rgb(if hot { LINE } else { TILE }, 1.0));
            c.outline(tile.grow(-0.5), 13.0, 1.0, rgb(AMBER, if hot { 0.6 } else { 0.22 }));
            let ink = rgb(GOLD, if on { 1.0 } else { 0.35 });
            match deed {
                Deed::Ring => signs::bell(c, tile.cx(), tile.y + 22.0, false, ink),
                Deed::Files => signs::send(c, tile.cx(), tile.y + 22.0, ink),
                _ => signs::screen(c, tile.cx(), tile.y + 22.0, ink),
            }
            c.text_mid(shown.font, name, tile.cx(), tile.y + 46.0, 12.5, rgb(CREAM, if on { 1.0 } else { 0.4 }));
            if on {
                self.spots.push((tile, Press::Phone(deed)));
            }
        }
    }

    /// No phone is linked yet: those that are near, or what to do.
    fn link(&mut self, c: &mut Canvas, shown: &Shown, phones: &[Phone], r: Rect) {
        let top = r.y + BODY + 4.0;
        if phones.is_empty() {
            signs::phone(c, r.cx(), top + 16.0, rgb(AMBER, 0.8));
            c.text_mid(shown.font, "Open KDE Connect on your phone", r.cx(), top + 44.0, 14.5, rgb(CREAM, 1.0));
            c.text_mid(shown.font, "The app is free, and both have to be in the same Wi-Fi", r.cx(), top + 64.0, 12.5, rgb(CREAM, 0.62));
            self.wide_button(c, shown, r.cx() - 92.0, top + 102.0, "Show me how", Press::Phone(Deed::Setup));
            return self.wide_button(c, shown, r.cx() + 66.0, top + 102.0, "Its screen, with a cable", Press::Phone(Deed::Screen));
        }
        for (i, p) in phones.iter().take(3).enumerate() {
            let row = Rect::new(r.x + 10.0, top + i as f32 * ROW, r.w - 20.0, ROW - 2.0);
            c.fill(row, 11.0, rgb(TILE, 0.7));
            signs::phone(c, row.x + 22.0, row.cy(), rgb(GOLD, 1.0));
            let news = match (p.asks, p.waits) {
                (true, _) => format!("Wants to be linked. Both show {}", p.key),
                (_, true) => format!("Tap Accept on it. Both show {}", p.key),
                _ => "In your Wi-Fi".into(),
            };
            let mut end = row.x + row.w - 8.0;
            let yes = (!p.waits).then(|| (if p.asks { "Yes" } else { "Link" }, Deed::Link(p.id.clone()), true));
            let no = (p.asks || p.waits).then(|| (if p.asks { "No" } else { "Stop" }, Deed::Unlink(p.id.clone()), false));
            for (name, deed, strong) in yes.into_iter().chain(no) {
                let wide = shown.font.width(name, 12.5) + 26.0;
                let pill = Rect::new(end - wide, row.cy() - 13.0, wide, 26.0);
                c.fill(pill, 13.0, if strong { rgb(GOLD, 1.0) } else { rgb(LINE, 1.0) });
                let ink = self.button(c, pill, Press::Phone(deed), 0.9);
                c.text_mid(shown.font, name, pill.cx(), pill.cy(), 12.5, if strong { rgb(ON_ACCENT, 1.0) } else { ink });
                end -= wide + 6.0;
            }
            let x = row.x + 40.0;
            c.text(shown.font, &shown.font.head(&p.name, 13.5, end - x - 6.0), x, row.y + 15.0, 13.5, rgb(CREAM, 1.0));
            c.text(shown.font, &shown.font.head(&news, 12.0, end - x - 6.0), x, row.y + 32.0, 12.0, rgb(CREAM, 0.62));
        }
    }
}

/// The cover, or a note if there is none.
pub fn cover(c: &mut Canvas, track: &Track, r: Rect, radius: f32) {
    match &track.art {
        Some(art) => c.cover(art, r, radius),
        None => {
            c.fill(r, radius, rgb(TILE, 1.0));
            signs::note(c, r.cx(), r.cy(), r.w / 34.0, rgb(GOLD, 1.0));
        }
    }
}

/// What a file looks like on the shelf and under the cursor.
pub fn tile(c: &mut Canvas, font: &Type, held: &Held, r: Rect) {
    let radius = r.w * 0.262;
    if let Some(small) = &held.small {
        c.cover(small, r, radius);
        return c.outline(r.grow(-0.5), radius, 1.0, rgb(AMBER, 0.38));
    }
    c.tile(r);
    let ending = held.ending();
    if held.folder {
        signs::folder(c, r.cx(), r.cy(), r.w / 40.0, rgb(GOLD, 1.0));
    } else if ending.is_empty() {
        c.outline(Rect::new(r.cx() - 7.0, r.cy() - 9.0, 14.0, 18.0), 3.0, 1.6, rgb(GOLD, 1.0));
    } else {
        c.text_mid(font, &ending, r.cx(), r.cy(), 13.0, rgb(GOLD, 1.0));
    }
}

/// The icon of the app that sent it.
fn sender(c: &mut Canvas, shown: &Shown, n: &Notice, r: Rect) {
    let app = shown.shelf.apps.iter().find(|a| (!n.desktop.is_empty() && a.owns(&n.desktop)) || a.name.eq_ignore_ascii_case(&n.app));
    if let Some(own) = &n.picture {
        c.cover(own, r, r.w * 0.262);
        c.outline(r.grow(-0.5), r.w * 0.262, 1.0, rgb(AMBER, 0.38));
        return on_the_phone(c, n, r);
    }
    c.tile(r);
    match app {
        // Something that only the phone has gets no letter, but a sign.
        None if !n.from.is_empty() => signs::message(c, r.cx(), r.cy(), r.w / 42.0, rgb(GOLD, 1.0)),
        Some(app) => icon_on_tile(c, shown.font, shown.shelf, &app.id, &app.name, r),
        None if n.app.is_empty() => signs::bell(c, r.cx(), r.cy(), false, rgb(GOLD, 1.0)),
        None => icon_on_tile(c, shown.font, shown.shelf, "", &n.app, r),
    }
    on_the_phone(c, n, r);
}

/// A small phone at the corner of the icon.
fn on_the_phone(c: &mut Canvas, n: &Notice, r: Rect) {
    if !n.from.is_empty() {
        let (x, y) = (r.x + r.w - 2.0, r.y + r.h - 3.0);
        c.fill(Rect::new(x - 6.4, y - 9.4, 12.8, 18.8), 4.0, rgb(PAGE, 1.0));
        signs::phone(c, x, y, rgb(CREAM, 1.0));
    }
}

fn meter(c: &mut Canvas, font: &Type, r: Rect, level: f32, text: &str) {
    let bar = Rect::new(r.x + 50.0, r.cy() - 3.0, r.w - 50.0 - 66.0, 6.0);
    c.fill(bar, 3.0, rgb(LINE, 1.0));
    if level > 0.0 {
        c.fill(Rect { w: (bar.w * level.min(1.0)).max(6.0), ..bar }, 3.0, rgb(GOLD, 1.0));
    }
    c.text(font, text, r.x + r.w - 18.0 - font.width(text, 13.0), r.cy(), 13.0, rgb(CREAM, 1.0));
}

/// As many lines as it takes. Nothing is left out.
fn broken(font: &Type, text: &str, size: f32, wide: f32) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let (mut now, mut used) = (String::new(), 0.0);
        for letter in line.chars().map(|l| if l.is_control() { ' ' } else { l }) {
            let w = font.width(letter.encode_utf8(&mut [0; 4]), size);
            if used + w > wide && !now.is_empty() {
                // Between two words if there is a place, otherwise in the middle of one.
                let rest = now.rfind(' ').map_or(String::new(), |at| now.split_off(at + 1));
                out.push(std::mem::replace(&mut now, rest));
                used = font.width(&now, size);
            }
            now.push(letter);
            used += w;
        }
        out.push(now);
    }
    out
}

/// Two lines, broken between words.
fn halves(font: &Type, text: &str, size: f32, wide: f32) -> (String, String) {
    if font.width(text, size) <= wide {
        return (text.into(), String::new());
    }
    let mut end = 0;
    for (i, _) in text.match_indices(' ') {
        if font.width(&text[..i], size) > wide {
            break;
        }
        end = i;
    }
    // One endless word.
    if end == 0 {
        return (font.head(text, size, wide), String::new());
    }
    (text[..end].into(), font.head(text[end..].trim_start(), size, wide))
}

/// The first day of a month, and the six weeks around it from a Monday on.
pub fn month(today: NaiveDate, by: i32) -> Option<(NaiveDate, Vec<NaiveDate>)> {
    let first = today.with_day(1)?;
    let far = Months::new(by.unsigned_abs());
    let first = if by < 0 { first.checked_sub_months(far)? } else { first.checked_add_months(far)? };
    let start = first.checked_sub_days(Days::new(first.weekday().num_days_from_monday().into()))?;
    Some((first, start.iter_days().take(42).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::track;

    fn settled(n: &mut Notch, track: bool) {
        for _ in 0..600 {
            n.step(1.0 / 60.0, track);
        }
        assert!(!n.step(0.01, track));
    }

    fn notice(id: u32) -> Notice {
        let actions = vec![("default".into(), "Open".into()), ("reply".into(), "Reply".into())];
        Notice { id, app: "Chat".into(), title: "Hello".into(), body: "A few words ".repeat(20), actions, ..Notice::default() }
    }

    fn with<T>(track: Option<&Track>, f: impl FnOnce(&Shown) -> T) -> T {
        let (font, shelf) = (Type::load(), Shelf::default());
        let part = |high| Part { when: "13:00".into(), sky: Sky::Rain, day: true, high, low: 3 };
        let weather = Weather {
            place: "A city with a long name somewhere".into(),
            now: -12,
            feels: -20,
            sky: Sky::Storm,
            day: false,
            hours: (0..6).map(part).collect(),
            days: (0..5).map(part).collect(),
        };
        // A whole year that begins in the middle of a week, up to today.
        let begins = Local::now().date_naive() - Days::new(367);
        let day = |i: u64| Day { date: begins + Days::new(i), level: (i % 5) as u8, count: (i % 5) as u32 * 400 };
        let (year, asks) = (Year::Known((0..368).map(day).collect()), Year::Asks);
        let phone = |name: &str, linked| Phone { id: "a".into(), name: name.into(), linked, here: true, ..Phone::default() };
        let phones = [
            Phone { battery: Some((64, true)), ..phone("A phone with a very long name that goes on", true) },
            Phone { asks: true, key: "AB12CD34".into(), ..phone("Moon's phone with a long name", false) },
            Phone { waits: true, key: "AB12CD34".into(), ..phone("Another", false) },
            phone("Third", false),
            phone("Fourth", false),
        ];
        // With music everything is known, without it nothing yet.
        let known = track.is_some();
        f(&Shown {
            font: &font,
            shelf: &shelf,
            track,
            time: "12:34",
            quiet: true,
            wave: true,
            halo: true,
            clipboard: true,
            files: true,
            today: true,
            weather: known.then_some(&weather),
            github: if known { "LwkMoon" } else { "" },
            year: if known { &year } else { &asks },
            city: known,
            phones: Some(if known { &phones[..1] } else { &phones[1..] }),
        })
    }

    #[test]
    fn everything_fits_and_is_drawn() {
        let song = track("a", "A very long title that does not fit into the notch at all", true);
        for playing in [false, true] {
            with(playing.then_some(&song), |shown| {
                let mut n = Notch::default();
                (1..9).for_each(|i| n.keep(notice(i)));
                let small = Pixmap::new(90, 60).unwrap();
                n.clips = vec![
                    Clip::Text("A long text ".repeat(30)),
                    Clip::Picture(std::sync::Arc::new(Vec::new()), small),
                    Clip::Text("a".into()),
                ];
                n.clips.extend((0..5).map(|i| Clip::Text(i.to_string())));
                let held = |i: usize| Held { path: format!("/tmp/A file with a long name {i}.pdf").into(), folder: i == 1, small: None };
                n.files = (0..13).map(held).collect();
                for tab in Tab::ALL {
                    n.show(tab);
                    n.open = true;
                    settled(&mut n, playing);
                    let c = n.draw(shown, 1).unwrap();
                    // Nothing reaches the end of its window.
                    let last = HEIGHT - 1;
                    assert!((0..WIDTH).all(|x| c.map.pixel(x, last).unwrap().alpha() == 0), "{tab:?}");
                    assert!((0..HEIGHT).all(|y| c.map.pixel(0, y).unwrap().alpha() == 0), "{tab:?}");
                    let touch = n.touch();
                    assert!(
                        n.spots.iter().all(|(r, _)| r.x >= touch.x && r.x + r.w <= touch.x + touch.w && r.y + r.h <= touch.h),
                        "{tab:?}"
                    );
                }
            });
        }
    }

    #[test]
    fn it_grows_shrinks_and_hides() {
        let mut n = Notch::default();
        settled(&mut n, false);
        assert_eq!((n.w.x, n.h.x, n.top.x), (SMALL.0, SMALL.1, 0.0));
        settled(&mut n, true);
        assert!(n.w.x > SMALL.0 && n.w.x / 2.0 + EAR < crate::top::MIDDLE);
        n.away = true;
        settled(&mut n, true);
        assert!(n.top.x + n.h.x < 0.0);
        assert!(n.touch().h <= 2.0);
    }

    #[test]
    fn notices_come_and_go() {
        let mut n = Notch::default();
        (1..=3).for_each(|i| n.keep(notice(i)));
        n.keep(notice(2));
        assert_eq!(n.notices.iter().map(|n| n.id).collect::<Vec<_>>(), [2, 3, 1]);
        assert_eq!(n.unread, 3);
        n.pop = Some(Pop::Notice(notice(3)));
        n.drop(3);
        assert!(n.pop.is_none() && n.notices.len() == 2 && n.unread == 2);
        n.keep(Notice { brief: true, ..notice(9) });
        assert_eq!(n.notices.len(), 2);
        assert!(n.press(&Press::Clear) && n.notices.is_empty() && n.unread == 0);
    }

    #[test]
    fn its_buttons_answer() {
        with(None, |shown| {
            let mut n = Notch { pop: Some(Pop::Notice(notice(5))), ..Notch::default() };
            settled(&mut n, false);
            n.draw(shown, 1).unwrap();
            let find = |n: &Notch, press: &Press| n.spots.iter().find(|s| s.1 == *press).map(|s| (s.0.cx(), s.0.cy())).unwrap();
            for press in [Press::Drop(5), Press::Answer(5, "reply".into())] {
                let (x, y) = find(&n, &press);
                assert_eq!(n.under(x, y), Some(press));
            }
            assert_eq!(n.under(WIDTH as f32 / 2.0, 30.0), Some(Press::Notice(5)));
            (n.open, n.tab) = (true, Tab::Timer);
            settled(&mut n, false);
            n.draw(shown, 1).unwrap();
            let (x, y) = find(&n, &Press::Go);
            assert_eq!(n.under(x, y), Some(Press::Go));
        });
    }

    #[test]
    fn he_gets_his_answer_from_the_notch() {
        with(None, |shown| {
            let text = format!("{}\n{}", "a long line with many words ".repeat(20), "x".repeat(300));
            for (text, later) in [(text.as_str(), false), ("send hello", true), ("", false)] {
                let ask = Ask::new(shown.font, "mine-1", "can i do this? (send)", text, later);
                // Every letter can be read.
                let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
                assert_eq!(bare(&ask.lines.concat()), bare(text));
                let mut n = Notch { pop: Some(Pop::Ask(ask)), ..Notch::default() };
                settled(&mut n, false);
                let c = n.draw(shown, 1).unwrap();
                assert!((0..WIDTH).all(|x| c.map.pixel(x, HEIGHT - 1).unwrap().alpha() == 0));
                let all = n.spots.clone();
                for want in [Some(true), Some(false)] {
                    let r = all.iter().find(|s| s.1 == Press::Say(want)).unwrap().0;
                    assert_eq!(n.under(r.cx(), r.cy()), Some(Press::Say(want)));
                }
                assert_eq!(all.iter().any(|s| s.1 == Press::Say(None)), later);
                assert_eq!(n.under(WIDTH as f32 / 2.0, 20.0), Some(Press::Nothing));
                (0..500).for_each(|_| n.turn(true));
                let Some(Pop::Ask(a)) = &n.pop else { panic!() };
                assert_eq!(a.from, a.lines.len().saturating_sub(ASKED));
            }
        });
    }

    #[test]
    fn a_message_is_answered_in_the_notch() {
        let mine =
            Notice { reply: Some("Reply to Ammi...".into()), from: "Moon's phone".into(), body: "kab tak aaoge?".into(), ..notice(5) };
        with(None, |shown| {
            let mut n = Notch { pop: Some(Pop::Notice(mine.clone())), ..Notch::default() };
            settled(&mut n, false);
            n.draw(shown, 1).unwrap();
            let has = |n: &Notch, press: Press| n.spots.iter().any(|s| s.1 == press);
            assert!(n.can_answer(5) && !n.can_answer(6));
            assert!(has(&n, Press::Write(5)) && !has(&n, Press::Send(5)) && !has(&n, Press::Answer(5, "reply".into())));
            n.typing = Some("10 minute mein, ".repeat(40));
            n.draw(shown, 1).unwrap();
            assert!(has(&n, Press::Send(5)));
            let touch = n.touch();
            assert!(n.spots.iter().all(|(r, _)| r.x >= touch.x && r.x + r.w <= touch.x + touch.w && r.y + r.h <= touch.h));
        });
    }

    #[test]
    fn the_phone_does_what_its_buttons_say() {
        let linked = track("a", "x", true);
        for (track, want) in [
            (Some(&linked), vec![Deed::Ring, Deed::Files, Deed::Screen, Deed::Paste]),
            (None, vec![Deed::Link("a".into()), Deed::Unlink("a".into())]),
        ] {
            with(track, |shown| {
                let mut n = Notch { open: true, tab: Tab::Phone, ..Notch::default() };
                settled(&mut n, false);
                n.draw(shown, 1).unwrap();
                for deed in want {
                    assert!(n.spots.iter().any(|s| s.1 == Press::Phone(deed.clone())), "{deed:?}");
                }
                n.draw(&Shown { phones: Some(&[]), ..copy(shown) }, 1).unwrap();
                assert!(n.spots.iter().any(|s| s.1 == Press::Phone(Deed::Setup)));
                n.draw(&Shown { phones: None, ..copy(shown) }, 1).unwrap();
                assert!(!n.spots.iter().any(|s| s.1 == Press::Tab(Tab::Phone)));
            });
        }
    }

    fn copy<'a>(s: &Shown<'a>) -> Shown<'a> {
        Shown { ..*s }
    }

    #[test]
    fn shows_what_he_does() {
        with(None, |shown| {
            for word in ["listening", "thinking", "working", "live"] {
                let mut n =
                    Notch { mind: Some((Mind::parse(word).unwrap(), "A long name of an app".into(), Instant::now())), ..Notch::default() };
                settled(&mut n, false);
                assert!(n.w.x > SMALL.0 && n.draw(shown, 1).is_some());
                assert_eq!(n.live(), word == "live");
            }
        });
        assert_eq!(Mind::parse("off"), None);
    }

    #[test]
    fn counts_over_a_game() {
        with(None, |shown| {
            let mut wide = Vec::new();
            for style in [Style::Number, Style::Line, Style::All] {
                let mut n = Notch::default();
                let meter = Meter { style, fps: 58, line: vec![58.0, 20.0, 60.0], pc: (style == Style::All).then_some((41, 3.1)) };
                n.measure(shown.font, Some(meter));
                settled(&mut n, true);
                assert!(n.draw(shown, 1).is_some() && !n.touch().has(WIDTH as f32 / 2.0, 1.0));
                wide.push(n.w.x);
                // His question and what he does are more important.
                n.mind = Some((Mind::Thinks, String::new(), Instant::now()));
                settled(&mut n, true);
                assert!(n.touch().has(WIDTH as f32 / 2.0, 1.0));
            }
            assert!(wide[0] < wide[1] && wide[1] < wide[2] && wide[2] < WIDTH as f32, "{wide:?}");
        });
    }

    #[test]
    fn a_stutter_is_a_dip() {
        let r = Rect::new(0.0, 0.0, 84.0, 14.0);
        let line = graph(&[60.0, 58.0, 20.0, 60.0], r);
        assert!(line.iter().all(|p| (0.0..=84.0).contains(&p.0) && (0.0..=14.0).contains(&p.1)));
        assert!(line[1].1 < 2.0 && line[2].1 == 14.0 && line[3] == (84.0, 0.0), "{line:?}");
        assert!(graph(&[], r).is_empty());
    }

    #[test]
    fn the_shelf_scrolls_by_lines() {
        let held = |i: usize| Held { path: format!("/{i}").into(), folder: false, small: None };
        let mut n = Notch { files: (0..11).map(held).collect(), ..Notch::default() };
        n.show(Tab::Files);
        (0..5).for_each(|_| n.turn(true));
        assert_eq!(n.scroll, 1);
        assert!(!n.press(&Press::File(0)) && n.press(&Press::Unshelve(10)) && n.scroll == 0);
        assert!(n.press(&Press::UnshelveAll) && n.files.is_empty());
        assert!(
            !Tab::Files.exists(true, false, true, true)
                && Tab::Files.exists(false, true, false, false)
                && Tab::Home.exists(false, false, false, false)
        );
        assert!(Tab::Phone.exists(false, false, false, true) && !Tab::Phone.exists(true, true, true, false));
    }

    #[test]
    fn what_was_copied_can_be_forgotten() {
        let mut n = Notch { clips: (0..6).map(|i| Clip::Text(i.to_string())).collect(), ..Notch::default() };
        n.show(Tab::Clips);
        (0..9).for_each(|_| n.turn(true));
        assert_eq!(n.scroll, 2);
        assert!(n.press(&Press::Forget(0)) && n.scroll == 1 && n.clips.len() == 5);
        assert!(!n.press(&Press::Forget(9)) && !n.press(&Press::Copy(0)));
        assert!(n.press(&Press::ForgetAll) && n.clips.is_empty() && n.scroll == 0);
    }

    #[test]
    fn the_timer_runs_out_once() {
        let mut n = Notch::default();
        assert_eq!(n.timer.label(), "25:00");
        n.press(&Press::Minutes(5));
        assert_eq!(n.timer.label(), "30:00");
        n.press(&Press::Go);
        assert!(n.timer.runs() && n.time_is_up().is_none());
        n.timer.ends = Some(Instant::now());
        assert_eq!(n.time_is_up(), Some(Pop::Timer(true)));
        assert_eq!(n.time_is_up(), None);
        assert_eq!(n.timer.label(), "5:00");
    }

    #[test]
    fn months_start_on_a_monday() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let (first, days) = month(day(2026, 12, 31), 0).unwrap();
        assert_eq!((first, days[0], days.len()), (day(2026, 12, 1), day(2026, 11, 30), 42));
        assert_eq!(month(day(2026, 12, 31), 2).unwrap().0, day(2027, 2, 1));
        assert_eq!(month(day(2026, 1, 31), -11).unwrap().0, day(2025, 2, 1));
    }

    #[test]
    fn long_words_are_broken_well() {
        let font = Type::load();
        let text = "one two three four five six seven eight nine ten";
        let (a, b) = halves(&font, text, 12.0, 120.0);
        // Without a font every text fits.
        if !b.is_empty() {
            assert!(text.starts_with(&a) && !a.ends_with(' ') && !b.starts_with(' '));
        }
    }
}

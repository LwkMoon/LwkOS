//! The menus: rows with words, switches and sliders. Also `lwk`'s way in.

use crate::air::{Air, Lock, MOST, Net, Thing};
use crate::find::Act;
use crate::paint::{Canvas, Rect, Type};
use crate::screens::Way;
use crate::settings::{PAGES, SWITCHES, Settings};
use crate::signs;
use crate::status::{Network, Status};
use crate::streams::Streams;
use crate::theme::*;
use crate::top;
use crate::tray::{self, Choice};
use std::env;
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

const PAD: f32 = 9.0;
const SIDE: f32 = 18.0;
const ROW: f32 = 34.0;
/// Where the track of a slider begins, and how far it ends from the right.
pub const TRACK: f32 = 52.0;
const TRACK_END: f32 = 62.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slide {
    Sound,
    Light,
    /// An app, by one of its streams.
    App(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Act(Act),
    /// Restarts or shuts down, after the question.
    Leave(Act),
    Launcher,
    Cancel,
    /// Takes the city or the name that was typed.
    Save,
    /// Another window of an app.
    New(String),
    /// Into the dock, or out of it.
    Pin(String),
    Close(String),
    /// One of the windows of an app, by what KWin calls it: to the front, or closed.
    Bring(String),
    Shut(String),
    Join(Net),
    /// Takes the password that was typed.
    Send,
    Link(Thing),
    /// Something in the menu of an app.
    Choose(Choice),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Wifi,
    Blue,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Head(String),
    /// Its level.
    Glass(&'static str),
    Night(&'static str),
    /// How much the PC may use, next to what the battery has.
    Power(String, &'static str),
    /// How several screens are arranged.
    Screens(Way),
    /// The name of the picture.
    Wallpaper(String),
    /// Its name in the settings, what it is called, and whether it is on.
    Switch(&'static str, &'static str, bool),
    /// How far it is, and whether it is muted.
    Slide(Slide, f32, bool),
    /// The same for one app, with its name above.
    App(u32, String, f32, bool),
    Text(&'static str, String),
    Do(Order, String),
    Line,
    /// Nothing, as high as a row.
    Gap,
    /// The pages, and which one is open.
    Pages(usize),
    /// Opens a list. The switch at its end turns it on and off.
    Air(Side, String, bool),
    /// The head of such a list, with the way back.
    Back(Side, bool),
    Net(Net),
    Thing(Thing),
    Note(String),
    /// What is typed, and what belongs there.
    Field(String, &'static str),
    Choice(Choice),
    /// An app with several windows: its key, its name, and how many.
    Windows(String, String, usize),
    /// One of them: what KWin calls it, its title, and whether it is in front.
    Window(String, String, bool),
}

/// The width of the card with the windows of an app.
pub const PEEK: f32 = 274.0;
/// How wide the places at the end of its rows are that close something.
const SHUT: f32 = 40.0;
const SHUT_ALL: f32 = 84.0;

/// What a click on such a row means.
pub fn meant(row: &Row, x: f32, wide: f32) -> Option<Order> {
    match row {
        Row::Windows(key, ..) => (x > wide - SHUT_ALL).then(|| Order::Close(key.clone())),
        Row::Window(id, ..) if x > wide - SHUT => Some(Order::Shut(id.clone())),
        Row::Window(id, ..) => Some(Order::Bring(id.clone())),
        _ => None,
    }
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Row::Line => 11.0,
            Row::App(..) => 46.0,
            _ => ROW,
        }
    }
    fn reacts(&self) -> bool {
        if let Row::Choice(c) = self {
            return c.enabled;
        }
        !matches!(self, Row::Head(_) | Row::Line | Row::Text(..) | Row::Gap | Row::Note(_) | Row::Field(..))
    }
}

/// One page of them. All pages are equally high, so nothing jumps.
pub fn switches(s: &Settings, page: usize) -> Vec<Row> {
    let mut own = s.clone();
    let mut fill = |page: usize| {
        let mut rows = Vec::new();
        if page == 0 {
            rows.extend([
                Row::Glass(s.glass.name()),
                Row::Night(s.night.name()),
                Row::Power("Power".into(), s.power.name()),
                Row::Wallpaper(wallpaper(&s.wallpaper)),
            ]);
        }
        let here = SWITCHES.iter().filter(|s| s.2 == page);
        rows.extend(here.map(|(name, label, _)| Row::Switch(name, label, own.switch(name).is_some_and(|on| *on))));
        if page == 0 {
            rows.push(Row::Do(Order::Act(Act::TestDrive), "Test drive".into()));
        }
        rows
    };
    let most = (0..PAGES.len()).map(|p| fill(p).len()).max().unwrap_or(0);
    let mut rows = vec![Row::Head("LwkOS".into()), Row::Pages(page), Row::Line];
    rows.extend(fill(page));
    rows.resize(most + 3, Row::Gap);
    rows
}

/// The page at a place in their row.
pub fn page(x: f32, wide: f32) -> usize {
    (((x - 10.0) / (wide - 20.0) * PAGES.len() as f32).max(0.0) as usize).min(PAGES.len() - 1)
}

/// Whether a place is on the switch at the end of a row.
pub fn on_switch(x: f32, wide: f32) -> bool {
    x > wide - SIDE - 46.0
}

fn wallpaper(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let name = name.rsplit_once('.').map_or(name, |n| n.0);
    if name.is_empty() { "LwkOS".into() } else { name.into() }
}

pub fn moon() -> Vec<Row> {
    let act = |a: Act| Row::Do(Order::Act(a), a.name().into());
    vec![
        Row::Do(Order::Launcher, "Launcher".into()),
        act(Act::Switches),
        act(Act::Settings),
        act(Act::Wallpaper),
        Row::Line,
        act(Act::Lock),
        act(Act::Sleep),
        Row::Do(Order::Act(Act::Restart), "Restart...".into()),
        Row::Do(Order::Act(Act::Off), "Shut down...".into()),
    ]
}

/// As many apps as have their own slider.
const VOICES: usize = 4;

pub fn center(s: &Status, air: &Air, set: &Settings, streams: &Streams, camera: Option<&str>, way: Option<Way>) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some((level, muted)) = s.sound {
        rows.push(Row::Slide(Slide::Sound, level, muted));
    }
    if s.sound.is_some() {
        rows.extend(streams.plays.iter().take(VOICES).filter_map(|a| Some(Row::App(*a.ids.first()?, a.name.clone(), a.level, a.muted))));
    }
    if let Some(level) = s.light {
        rows.push(Row::Slide(Slide::Light, level, false));
    }
    if !rows.is_empty() {
        rows.push(Row::Line);
    }
    if let Some(on) = air.wifi {
        let name = air.net().map_or(if on { "Not connected" } else { "Off" }, |n| &n.name);
        rows.push(Row::Air(Side::Wifi, name.into(), on));
    }
    if s.network == Network::Cable || air.wifi.is_none() {
        rows.push(Row::Text("Network", if s.network == Network::Cable { "Connected by cable" } else { "Not connected" }.into()));
    }
    if let Some(on) = air.blue {
        let mut names = air.things.iter().filter(|t| t.on).map(|t| t.name.as_str());
        let name = names.next().unwrap_or(if on { "Not connected" } else { "Off" });
        rows.push(Row::Air(Side::Blue, name.into(), on));
    }
    if s.sound.is_none() {
        rows.push(Row::Text("Sound", "No speakers found".into()));
    }
    if !streams.hears.is_empty() {
        rows.push(Row::Text("Microphone", streams.hears.join(", ")));
    }
    if let Some(name) = camera {
        rows.push(Row::Text("Camera", name.into()));
    }
    rows.extend(way.map(Row::Screens));
    let power = s.battery.map(|(percent, charging)| format!("{} {percent}%", if charging { "Plugged in," } else { "Battery" }));
    rows.extend([Row::Power(power.unwrap_or("Power".into()), set.mode_name(s.battery)), Row::Night(set.night.name())]);
    rows.push(Row::Switch("quiet", "Do not disturb", set.quiet));
    rows.extend([Row::Line, Row::Do(Order::Act(Act::Switches), "All switches".into())]);
    rows
}

/// The networks around. `say`: what is going on right now.
pub fn nets(air: &Air, say: Option<&str>) -> Vec<Row> {
    let on = air.wifi.unwrap_or(false);
    let mut rows = vec![Row::Back(Side::Wifi, on), Row::Line];
    rows.extend(air.nets.iter().filter(|_| on).take(MOST).cloned().map(Row::Net));
    let idle = if !on { "Wi-Fi is off" } else { "Looking for networks" };
    if let Some(say) = say.or((rows.len() == 2).then_some(idle)) {
        rows.push(Row::Note(say.into()));
    }
    rows
}

pub fn things(air: &Air, say: Option<&str>) -> Vec<Row> {
    let on = air.blue.unwrap_or(false);
    let mut rows = vec![Row::Back(Side::Blue, on), Row::Line];
    rows.extend(air.things.iter().take(MOST).cloned().map(Row::Thing));
    let idle = if on { "Looking for devices" } else { "Bluetooth is off" };
    if let Some(say) = say.or((rows.len() == 2).then_some(idle)) {
        rows.push(Row::Note(say.into()));
    }
    rows
}

/// Asks for the password of a network.
pub fn key(net: &Net, typed: &str, say: Option<&str>) -> Vec<Row> {
    let mut rows = vec![Row::Head(net.name.clone()), Row::Field(typed.into(), "Password")];
    rows.extend(say.map(|s| Row::Note(s.into())));
    rows.extend([Row::Do(Order::Send, "Connect".into()), Row::Do(Order::Cancel, "Cancel".into())]);
    rows
}

/// Asks where the weather is wanted, or whose year on GitHub.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wanted {
    City,
    Github,
}

pub fn wanted(what: Wanted, typed: &str, say: Option<&str>) -> Vec<Row> {
    let (head, field, note) = match what {
        Wanted::City => ("Weather", "Your city", "Asks open-meteo.com, without a name"),
        Wanted::Github => ("GitHub", "Your name there", "Shows only what is public"),
    };
    vec![
        Row::Head(head.into()),
        Row::Field(typed.into(), field),
        Row::Note(say.unwrap_or(note).into()),
        Row::Do(Order::Save, "Save".into()),
        Row::Do(Order::Cancel, "Cancel".into()),
    ]
}

pub fn app(key: &str, name: &str, windows: usize, installed: bool, pinned: bool) -> Vec<Row> {
    let mut rows = vec![Row::Head(name.into())];
    if installed {
        let text = if windows == 0 { "Open" } else { "New window" };
        rows.push(Row::Do(Order::New(key.into()), text.into()));
        rows.push(Row::Do(Order::Pin(key.into()), if pinned { "Remove from dock" } else { "Keep in dock" }.into()));
    }
    match windows {
        0 => {}
        1 => rows.push(Row::Do(Order::Close(key.into()), "Close".into())),
        n => rows.push(Row::Do(Order::Close(key.into()), format!("Close all {n} windows"))),
    }
    rows
}

/// The windows of an app, over its icon in the dock: what KWin calls them, their titles, and which one is in front.
pub fn peek(key: &str, name: &str, windows: &[(String, String, bool)]) -> Vec<Row> {
    const MOST: usize = 9;
    let mut rows = Vec::new();
    if windows.len() > 1 {
        rows.push(Row::Windows(key.into(), name.into(), windows.len()));
    }
    let titled = |t: &str| if t.trim().is_empty() { name.to_string() } else { t.to_string() };
    rows.extend(windows.iter().take(MOST).map(|(id, title, front)| Row::Window(id.clone(), titled(title), *front)));
    if windows.len() > MOST {
        rows.push(Row::Note(format!("and {} more", windows.len() - MOST)));
    }
    rows
}

/// The menu of an app, as much as fits.
pub fn tray(menu: &tray::Menu) -> Vec<Row> {
    let mut rows = vec![Row::Head(menu.head.clone())];
    rows.extend(menu.choices.iter().map(|c| if c.line { Row::Line } else { Row::Choice(c.clone()) }));
    while height(&rows) > 640.0 {
        rows.pop();
    }
    rows
}

pub fn ask(act: Act) -> Vec<Row> {
    let question = if act == Act::Off { "Shut down now?" } else { "Restart now?" };
    vec![Row::Head(question.into()), Row::Do(Order::Leave(act), act.name().into()), Row::Do(Order::Cancel, "Cancel".into())]
}

pub fn width(wide: bool) -> f32 {
    if wide { 312.0 } else { 214.0 }
}

pub fn height(rows: &[Row]) -> f32 {
    2.0 * PAD + rows.iter().map(Row::height).sum::<f32>()
}

/// The row at a place, from the corner of the glass, if it can be clicked.
pub fn under(rows: &[Row], wide: f32, x: f32, y: f32) -> Option<(&Row, usize)> {
    if !(0.0..wide).contains(&x) {
        return None;
    }
    let mut top = PAD;
    for (i, row) in rows.iter().enumerate() {
        if (top..top + row.height()).contains(&y) {
            return Some((row, i)).filter(|(r, _)| r.reacts());
        }
        top += row.height();
    }
    None
}

/// What a place on a slider stands for.
pub fn level(x: f32, wide: f32) -> f32 {
    ((x - TRACK) / (wide - TRACK - TRACK_END)).clamp(0.0, 1.0)
}

impl Side {
    pub fn name(self) -> &'static str {
        if self == Side::Wifi { "Wi-Fi" } else { "Bluetooth" }
    }
}

fn sign(c: &mut Canvas, side: Side, x: f32, y: f32, on: bool) {
    let ink = rgb(AMBER, if on { 1.0 } else { 0.45 });
    match side {
        Side::Wifi => top::network(c, x, y, Network::Wifi(100), ink),
        Side::Blue => signs::blue(c, x, y, ink),
    }
}

/// `r`: its right end.
fn switch(c: &mut Canvas, r: f32, y: f32, on: bool) {
    let track = Rect::new(r - 38.0, y - 10.5, 38.0, 21.0);
    c.fill(track, 10.5, if on { rgb(GOLD, 1.0) } else { rgb(LINE, 1.0) });
    c.dot(if on { track.x + 27.5 } else { track.x + 10.5 }, y, 7.5, rgb(if on { ON_ACCENT } else { DIM }, 1.0));
}

fn slider(c: &mut Canvas, font: &Type, slab: Rect, y: f32, level: f32, muted: bool) {
    let track = Rect::new(slab.x + TRACK, y - 3.0, slab.w - TRACK - TRACK_END, 6.0);
    let level = level.clamp(0.0, 1.0);
    c.fill(track, 3.0, rgb(LINE, 1.0));
    c.fill(Rect { w: (track.w * level).max(6.0), ..track }, 3.0, rgb(GOLD, if muted { 0.4 } else { 1.0 }));
    c.dot(track.x + track.w * level, y, 7.0, rgb(CREAM, 1.0));
    let text = format!("{:.0}%", level * 100.0);
    c.text(font, &text, slab.x + slab.w - SIDE - font.width(&text, 12.5), y, 12.5, rgb(DIM, 1.0));
}

pub fn draw(c: &mut Canvas, font: &Type, rows: &[Row], slab: Rect, cursor: Option<(f32, f32)>) {
    let (l, r) = (slab.x + SIDE, slab.x + slab.w - SIDE);
    let hover = cursor.and_then(|(x, y)| under(rows, slab.w, x, y)).map(|h| h.1);
    let mut top = slab.y + PAD;
    for (i, row) in rows.iter().enumerate() {
        let y = top + row.height() / 2.0;
        if hover == Some(i) && !matches!(row, Row::Windows(..)) {
            c.fill(Rect::new(slab.x + 7.0, top + 1.0, slab.w - 14.0, row.height() - 2.0), 9.0, rgb(GOLD, 0.15));
        }
        let pill = |c: &mut Canvas, text: &str| {
            // Gold is for what is on.
            let (back, ink) = if text == "off" { (rgb(CREAM, 0.1), rgb(CREAM, 0.8)) } else { (rgb(GOLD, 1.0), rgb(ON_ACCENT, 1.0)) };
            let text = font.head(&large(text), 13.0, 130.0);
            let w = font.width(&text, 13.0) + 22.0;
            c.fill(Rect::new(r - w, y - 11.0, w, 22.0), 11.0, back);
            c.text_mid(font, &text, r - w / 2.0, y, 13.0, ink);
        };
        match row {
            Row::Head(text) => {
                c.mark(l + 7.0, y, 7.5);
                c.text(font, &font.head(text, 15.0, r - l - 24.0), l + 24.0, y, 15.0, rgb(GOLD, 1.0));
            }
            Row::Glass(level) => {
                c.text(font, "Glass", l, y, 14.0, rgb(CREAM, 1.0));
                pill(c, level);
            }
            Row::Power(what, how) => {
                c.text(font, what, l, y, 14.0, rgb(CREAM, 1.0));
                pill(c, how);
            }
            Row::Night(when) => {
                c.text(font, "Night light", l, y, 14.0, rgb(CREAM, 1.0));
                pill(c, when);
            }
            Row::Screens(way) => {
                c.text(font, "Screens", l, y, 14.0, rgb(CREAM, 1.0));
                pill(c, way.name());
            }
            Row::Wallpaper(name) => {
                c.text(font, "Wallpaper", l, y, 14.0, rgb(CREAM, 1.0));
                pill(c, name);
            }
            Row::Switch(_, label, on) => {
                c.text(font, label, l, y, 14.0, rgb(if *on { CREAM } else { DIM }, 1.0));
                switch(c, r, y, *on);
            }
            Row::Pages(open) => {
                let wide = (slab.w - 20.0) / PAGES.len() as f32;
                for (k, name) in PAGES.iter().enumerate() {
                    let pill = Rect::new(slab.x + 10.0 + k as f32 * wide, y - 12.0, wide - 4.0, 24.0);
                    if k == *open {
                        c.fill(pill, 12.0, rgb(GOLD, 1.0));
                    }
                    c.text_mid(font, name, pill.cx(), y, 13.0, if k == *open { rgb(ON_ACCENT, 1.0) } else { rgb(CREAM, 0.8) });
                }
            }
            Row::Air(side, name, on) => {
                sign(c, *side, l + 9.0, y, *on);
                let label = side.name();
                c.text(font, label, l + 28.0, y, 14.0, rgb(CREAM, 1.0));
                let from = l + 38.0 + font.width(label, 14.0);
                let name = font.head(name, 13.0, r - 62.0 - from);
                c.text(font, &name, r - 60.0 - font.width(&name, 13.0), y, 13.0, rgb(DIM, 1.0));
                signs::arrow(c, r - 49.0, y, 1.0, rgb(DIM, 1.0));
                switch(c, r, y, *on);
            }
            Row::Back(side, on) => {
                signs::arrow(c, l + 4.0, y, -1.0, rgb(GOLD, 1.0));
                c.text(font, side.name(), l + 20.0, y, 15.0, rgb(GOLD, 1.0));
                switch(c, r, y, *on);
            }
            Row::Net(net) => {
                top::network(c, l + 9.0, y, Network::Wifi(net.signal.into()), rgb(if net.on { GOLD } else { CREAM }, 1.0));
                c.text(font, &font.head(&net.name, 14.0, r - l - 74.0), l + 28.0, y, 14.0, rgb(if net.on { GOLD } else { CREAM }, 1.0));
                if net.on {
                    signs::tick(c, r - 6.0, y, rgb(GOLD, 1.0));
                } else if net.lock != Lock::Open {
                    signs::lock(c, r - 6.0, y, rgb(DIM, if net.known { 0.5 } else { 1.0 }));
                }
            }
            Row::Thing(thing) => {
                let ink = rgb(if thing.on { GOLD } else { CREAM }, 1.0);
                signs::blue(c, l + 9.0, y, ink);
                let right = match (thing.on, thing.battery) {
                    (true, Some(p)) => format!("{p}%"),
                    (true, None) => "On".into(),
                    _ if thing.paired => String::new(),
                    _ => "New".into(),
                };
                let used = font.width(&right, 13.0);
                c.text(font, &font.head(&thing.name, 14.0, r - l - 38.0 - used), l + 28.0, y, 14.0, ink);
                c.text(font, &right, r - used, y, 13.0, rgb(DIM, 1.0));
            }
            Row::Note(text) => c.text_mid(font, &font.head(text, 13.0, r - l), slab.cx(), y, 13.0, rgb(DIM, 1.0)),
            Row::Field(text, what) => {
                let field = Rect::new(l, y - 14.0, r - l, 28.0);
                c.fill(field, 9.0, rgb(TILE, 0.9));
                c.outline(field.grow(-0.5), 9.0, 1.0, rgb(GOLD, 0.8));
                let end = if text.is_empty() {
                    c.text(font, what, l + 12.0, y, 14.0, rgb(DIM, 1.0));
                    l + 10.0
                } else {
                    let shown = font.tail(text, 14.0, field.w - 26.0);
                    c.text(font, shown, l + 12.0, y, 14.0, rgb(CREAM, 1.0));
                    l + 14.0 + font.width(shown, 14.0)
                };
                c.fill(Rect::new(end, y - 8.0, 1.5, 16.0), 0.7, rgb(GOLD, 1.0));
            }
            Row::Choice(choice) => {
                let end = if choice.deeper || choice.on == Some(true) { r - 16.0 } else { r };
                c.text(font, &font.head(&choice.label, 14.0, end - l), l, y, 14.0, rgb(if choice.enabled { CREAM } else { DIM }, 1.0));
                if choice.deeper {
                    signs::arrow(c, r - 4.0, y, 1.0, rgb(DIM, 1.0));
                } else if choice.on == Some(true) {
                    signs::tick(c, r - 6.0, y, rgb(GOLD, 1.0));
                }
            }
            Row::Gap => {}
            Row::Windows(_, name, n) => {
                let all = "Close all";
                let here = hover == Some(i) && cursor.is_some_and(|(x, _)| x > slab.w - SHUT_ALL);
                c.text(font, all, r - font.width(all, 12.5), y, 12.5, rgb(if here { CREAM } else { GOLD }, 1.0));
                let count = format!(", {n} windows");
                let name = font.head(name, 12.5, r - l - SHUT_ALL - font.width(&count, 12.5));
                c.text(font, &format!("{name}{count}"), l, y, 12.5, rgb(DIM, 1.0));
            }
            Row::Window(_, title, front) => {
                if *front {
                    c.dot(l + 1.0, y, 2.5, rgb(GOLD, 1.0));
                }
                let over = hover == Some(i);
                c.text(font, &font.head(title, 13.5, r - l - 40.0), l + 12.0, y, 13.5, rgb(CREAM, if over || *front { 1.0 } else { 0.8 }));
                let x = slab.x + slab.w - 25.0;
                let here = over && cursor.is_some_and(|(x, _)| x > slab.w - SHUT);
                if here {
                    c.fill(Rect::new(x - 11.5, y - 11.5, 23.0, 23.0), 7.0, rgb(GOLD, 1.0));
                }
                signs::cross(c, x, y, if here { rgb(ON_ACCENT, 1.0) } else { rgb(CREAM, if over { 0.9 } else { 0.5 }) });
            }
            Row::Slide(kind, level, muted) => {
                let ink = rgb(AMBER, if *muted { 0.45 } else { 1.0 });
                if *kind == Slide::Light {
                    signs::sun(c, l + 9.0, y, ink);
                } else {
                    top::speaker(c, l + 9.0, y, if *muted { 0.0 } else { *level }, ink);
                }
                slider(c, font, slab, y, *level, *muted);
            }
            Row::App(_, name, level, muted) => {
                c.text(font, &font.head(name, 12.5, slab.w - TRACK - SIDE), slab.x + TRACK, y - 10.0, 12.5, rgb(CREAM, 0.8));
                let ink = rgb(AMBER, if *muted { 0.45 } else { 0.8 });
                top::speaker(c, l + 9.0, y + 8.0, if *muted { 0.0 } else { *level }, ink);
                slider(c, font, slab, y + 8.0, *level, *muted);
            }
            Row::Text(label, text) => {
                let text = &font.head(text, 13.0, r - l - font.width(label, 14.0) - 14.0);
                c.text(font, label, l, y, 14.0, rgb(CREAM, 1.0));
                c.text(font, text, r - font.width(text, 13.0), y, 13.0, rgb(DIM, 1.0));
            }
            Row::Do(_, text) => c.text(font, text, l, y, 14.0, rgb(CREAM, 1.0)),
            Row::Line => c.fill(Rect::new(l, y, r - l, 1.0), 0.0, rgb(AMBER, 0.28)),
        }
        top += row.height();
    }
}

/// Where the shell listens for `lwk`. The folder belongs to this user alone.
pub fn socket() -> PathBuf {
    let dir = env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    dir.unwrap_or_else(crate::settings::dir).join("lwkshell.sock")
}

/// Tells the running shell a word.
pub fn tell(word: &str) -> io::Result<()> {
    UnixStream::connect(socket())?.write_all(word.as_bytes())
}

/// "normal" becomes "Normal".
fn large(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or_else(String::new, |c| c.to_uppercase().chain(all).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::streams::Stream;

    #[test]
    fn clicks_find_their_row() {
        let rows = moon();
        assert_eq!(under(&rows, 200.0, 50.0, PAD + 1.0).unwrap().0, &rows[0]);
        assert_eq!(under(&rows, 200.0, 50.0, height(&rows) - PAD - 1.0).unwrap().1, rows.len() - 1);
        // The line, the margin, and outside.
        assert!(under(&rows, 200.0, 50.0, PAD + 4.0 * ROW + 5.0).is_none());
        assert!(under(&rows, 200.0, 50.0, 2.0).is_none());
        assert!(under(&rows, 200.0, 201.0, PAD + 1.0).is_none());
    }

    #[test]
    fn a_card_closes_what_is_meant() {
        let one = |n: usize| (format!("id{n}"), if n == 0 { String::new() } else { format!("Window {n}") }, n == 1);
        let all: Vec<_> = (0..12).map(one).collect();
        assert_eq!(peek("foot", "Terminal", &all[..1]), [Row::Window("id0".into(), "Terminal".into(), false)]);
        let rows = peek("foot", "Terminal", &all);
        assert_eq!((rows.len(), &rows[10]), (11, &Row::Note("and 3 more".into())));
        assert!(height(&rows) < 768.0 - 78.0 - 60.0);
        assert_eq!(meant(&rows[0], PEEK - 20.0, PEEK), Some(Order::Close("foot".into())));
        assert_eq!(meant(&rows[0], 40.0, PEEK), None);
        assert_eq!(meant(&rows[2], PEEK - 20.0, PEEK), Some(Order::Shut("id1".into())));
        assert_eq!(meant(&rows[2], 40.0, PEEK), Some(Order::Bring("id1".into())));
    }

    #[test]
    fn sliders_reach_both_ends() {
        let w = width(true);
        assert_eq!((level(TRACK - 20.0, w), level(TRACK, w), level(w, w)), (0.0, 0.0, 1.0));
        assert!((level((TRACK + w - TRACK_END) / 2.0, w) - 0.5).abs() < 0.001);
    }

    #[test]
    fn every_switch_has_a_row_and_all_menus_fit_a_small_screen() {
        let pages: Vec<Vec<Row>> = (0..PAGES.len()).map(|p| switches(&Settings::default(), p)).collect();
        assert_eq!(pages.iter().flatten().filter(|r| matches!(r, Row::Switch(..))).count(), SWITCHES.len());
        assert!(pages.iter().all(|p| height(p) == height(&pages[0]) && height(p) < 768.0 - 78.0 - 32.0));
        assert_eq!([12.0, 90.0, 156.0, 220.0, 300.0].map(|x| page(x, 312.0)), [0, 1, 2, 3, 4]);
        let net = Net { name: "A network with a long name that never ends".into(), signal: 60, lock: Lock::Password, ..Net::default() };
        let thing = Thing { name: "Headphones".into(), on: true, battery: Some(80), ..Thing::default() };
        let mut air = Air { wifi: Some(true), blue: Some(true), nets: vec![net.clone(); 30], things: vec![thing; 30] };
        air.nets[0].on = true;
        let long = nets(&air, Some("Connecting"));
        assert!(height(&long) < 768.0 - 78.0 - 60.0);
        let full = Status { network: Network::Cable, battery: Some((50, true)), sound: Some((0.5, false)), light: Some(1.0) };
        let none = Air::default();
        let set = Settings::default();
        let loud = |id| Stream { ids: vec![id], name: "A browser with a long name that never ends".into(), level: 0.4, muted: id == 1 };
        let streams = Streams { plays: (0..9).map(loud).collect(), hears: vec!["Meeting".into(), "Recorder".into()] };
        let busy = center(&full, &air, &set, &streams, Some("Meeting"), Some(Way::Beside));
        let mut all =
            vec![moon(), center(&Status::default(), &none, &set, &Streams::default(), None, None), busy, app("a", "A", 2, true, true)];
        all.extend([ask(Act::Off), long, nets(&none, None), things(&air, None), things(&none, None), key(&net, "secret", Some("No"))]);
        all.extend(pages);
        all.extend([wanted(Wanted::City, "", None), wanted(Wanted::Github, "LwkMoon", Some("No"))]);
        let one = Choice { id: 1, label: "A choice".into(), on: Some(true), enabled: true, deeper: false, line: false };
        let faint = Choice { enabled: false, deeper: true, on: None, ..one.clone() };
        all.push(tray(&tray::Menu { key: String::new(), head: "App".into(), choices: vec![vec![one, faint]; 30].concat() }));
        assert!(all.iter().all(|rows| height(rows) <= 658.0));
        for rows in all {
            let mut c = Canvas::new(400, 700, 1).unwrap();
            draw(&mut c, &Type::load(), &rows, Rect::new(0.0, 0.0, 312.0, height(&rows)), Some((40.0, 60.0)));
        }
    }

    #[test]
    fn leaving_always_asks_first() {
        let center = center(&Status::default(), &Air::default(), &Settings::default(), &Streams::default(), None, None);
        for rows in [moon(), center, app("a", "A", 1, true, false)] {
            assert!(!rows.iter().any(|r| matches!(r, Row::Do(Order::Leave(_), _))));
        }
        assert_eq!(wallpaper("/usr/share/backgrounds/lwkos/lwkmoon.jpg"), "lwkmoon");
        assert_eq!(wallpaper(""), "LwkOS");
    }
}

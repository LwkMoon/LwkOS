//! What the launcher can find: installed apps, things LwkOS can do, and sums.
//! The search and the sums come from LwkDock.

use crate::apps::App;
use crate::{projects, settings};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::PathBuf;

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// How well a name fits, 0 is best. Both in small letters.
fn fit(name: &str, query: &str) -> Option<u32> {
    if name.starts_with(query) {
        return Some(0);
    }
    if words(name).any(|w| w.starts_with(query)) {
        return Some(1);
    }
    // "vis code" for Visual Studio Code.
    if words(query).count() > 1 && words(query).all(|q| words(name).any(|w| w.starts_with(q))) {
        return Some(1);
    }
    // "vsc" for the same.
    if query.chars().count() > 1 && words(name).filter_map(|w| w.chars().next()).collect::<String>().starts_with(query) {
        return Some(2);
    }
    name.contains(query).then_some(3)
}

/// How often each app was started from the launcher.
#[derive(Default)]
pub struct Used(HashMap<String, u32>);

impl Used {
    fn file() -> std::path::PathBuf {
        settings::dir().join("launcher.json")
    }

    pub fn load() -> Self {
        let text = std::fs::read_to_string(Self::file()).unwrap_or_default();
        Self(serde_json::from_str(&text).unwrap_or_default())
    }

    pub fn count(&mut self, id: &str) {
        let n = self.0.entry(id.into()).or_default();
        *n = n.saturating_add(1);
        if let Ok(text) = serde_json::to_string(&self.0) {
            let _ = std::fs::create_dir_all(settings::dir());
            let _ = std::fs::write(Self::file(), text);
        }
    }

    fn of(&self, id: &str) -> u32 {
        self.0.get(id).copied().unwrap_or(0)
    }
}

/// The apps for the first row: those used most, then those in the dock.
pub fn favourites(list: &[App], used: &Used, pinned: &[String], most: usize) -> Vec<usize> {
    let mut top: Vec<usize> = (0..list.len()).filter(|i| used.of(&list[*i].id) > 0).collect();
    top.sort_by_key(|i| Reverse(used.of(&list[*i].id)));
    for id in pinned {
        if let Some(i) = list.iter().position(|a| a.id == *id).filter(|i| !top.contains(i)) {
            top.push(i);
        }
    }
    top.truncate(most);
    top
}

/// What LwkOS itself can do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Switches,
    Settings,
    Wallpaper,
    TestDrive,
    Lock,
    Sleep,
    Restart,
    Off,
    Shot,
    Color,
    Emoji,
    Record,
    Text,
}

struct Page {
    name: &'static str,
    /// Other words people look for.
    also: &'static str,
    act: Act,
}

const PAGES: [Page; 13] = [
    Page {
        name: "All settings",
        also: "options preferences control panel keyboard language trackpad mouse time zone about",
        act: Act::Settings,
    },
    Page { name: "Switches", also: "glass halo clock stars dock", act: Act::Switches },
    Page { name: "Next wallpaper", also: "background desktop picture", act: Act::Wallpaper },
    Page { name: "Test drive", also: "fps speed smooth benchmark", act: Act::TestDrive },
    Page { name: "Lock", also: "password away screen", act: Act::Lock },
    Page { name: "Sleep", also: "suspend standby", act: Act::Sleep },
    Page { name: "Restart", also: "reboot", act: Act::Restart },
    Page { name: "Shut down", also: "power off poweroff", act: Act::Off },
    Page { name: "Take a screenshot", also: "snip capture picture screen print", act: Act::Shot },
    Page { name: "Pick a color", also: "colour picker hex pipette dropper", act: Act::Color },
    Page { name: "Emoji and symbols", also: "smiley character sign special", act: Act::Emoji },
    Page { name: "Record the screen", also: "film video recording capture screencast", act: Act::Record },
    Page { name: "Copy text from the screen", also: "ocr read picture image recognize", act: Act::Text },
];

impl Act {
    pub fn name(self) -> &'static str {
        PAGES.iter().find(|p| p.act == self).map_or("", |p| p.name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    App(usize),
    Act(Act),
    /// A folder with code, by its place in the list.
    Project(usize),
    /// What a sum comes to.
    Sum(String),
    /// Nothing here is called that. LwkStore may have it.
    Store(String),
}

pub fn search(list: &[App], folders: &[PathBuf], used: &Used, query: &str, most: usize) -> Vec<Hit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (i, a) in list.iter().enumerate() {
        let fits = fit(&a.name.to_lowercase(), &q).into_iter().chain(words(&a.also).any(|w| w.starts_with(&q)).then_some(4));
        if let Some(fit) = fits.min() {
            found.push(((fit * 2, Reverse(used.of(&a.id)), a.name.len()), Hit::App(i)));
        }
    }
    for (i, path) in folders.iter().enumerate() {
        let name = projects::name(path);
        if let Some(fit) = fit(&name.to_lowercase(), &q) {
            found.push(((fit * 2 + 1, Reverse(1), name.len()), Hit::Project(i)));
        }
    }
    for p in &PAGES {
        let fits = fit(&p.name.to_lowercase(), &q).into_iter().chain(words(p.also).any(|w| w.starts_with(&q)).then_some(2));
        if let Some(fit) = fits.min() {
            // After an app that fits as well.
            found.push(((fit * 2 + 1, Reverse(0), p.name.len()), Hit::Act(p.act)));
        }
    }
    let sum = sum(&q);
    if found.is_empty() && sum.is_none() && q.chars().count() > 1 && list.iter().any(|a| a.id == "lwkstore") {
        return vec![Hit::Store(query.trim().into())];
    }
    found.sort_by_key(|f| f.0);
    sum.map(Hit::Sum).into_iter().chain(found.into_iter().map(|f| f.1)).take(most).collect()
}

/// Works out something like "12*(3+4)". None if it is not a sum.
pub fn sum(text: &str) -> Option<String> {
    let text: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).map(|c| if matches!(c, 'x' | '×') { '*' } else { c }).collect();
    if !text.iter().any(char::is_ascii_digit) || !text.iter().skip(1).any(|c| "+-*/^%÷".contains(*c)) {
        return None;
    }
    let mut p = Sum { text: &text, at: 0, deep: 0 };
    let v = p.add()?;
    if p.at != text.len() || !v.is_finite() {
        return None;
    }
    // Enough digits for people, without 0.30000000000000004.
    let shown = if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-6) { format!("{v:e}") } else { format!("{v:.8}") };
    if shown.contains('e') {
        return Some(shown);
    }
    let short = shown.trim_end_matches('0').trim_end_matches('.');
    Some(if short == "-0" { "0" } else { short }.into())
}

struct Sum<'a> {
    text: &'a [char],
    at: usize,
    deep: u32,
}

impl Sum<'_> {
    fn next(&mut self, wanted: &str) -> Option<char> {
        let c = *self.text.get(self.at)?;
        wanted.contains(c).then(|| {
            self.at += 1;
            c
        })
    }

    fn add(&mut self) -> Option<f64> {
        let mut v = self.times()?;
        while let Some(c) = self.next("+-") {
            let w = self.times()?;
            v = if c == '+' { v + w } else { v - w };
        }
        Some(v)
    }

    fn times(&mut self) -> Option<f64> {
        let mut v = self.sign()?;
        while let Some(c) = self.next("*/÷") {
            let w = self.sign()?;
            v = if c == '*' { v * w } else { v / w };
        }
        Some(v)
    }

    fn sign(&mut self) -> Option<f64> {
        // Someone could type a thousand brackets.
        self.deep += 1;
        if self.deep > 100 {
            return None;
        }
        let v = if self.next("-").is_some() { -self.sign()? } else { self.power()? };
        self.deep -= 1;
        Some(v)
    }

    fn power(&mut self) -> Option<f64> {
        let mut v = if self.next("(").is_some() {
            let v = self.add()?;
            self.next(")")?;
            v
        } else {
            let from = self.at;
            while self.next("0123456789.").is_some() {}
            self.text[from..self.at].iter().collect::<String>().parse().ok()?
        };
        while self.next("%").is_some() {
            v /= 100.0;
        }
        Some(if self.next("^").is_some() { v.powf(self.sign()?) } else { v })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &[&str]) -> Vec<App> {
        names.iter().map(|n| App { name: (*n).into(), id: format!("id.{n}"), ..App::default() }).collect()
    }
    fn names(l: &[App], hits: &[Hit]) -> Vec<String> {
        hits.iter()
            .map(|h| match h {
                Hit::App(i) => l[*i].name.clone(),
                Hit::Act(a) => format!("[{}]", a.name()),
                Hit::Project(i) => format!("project {i}"),
                Hit::Sum(s) => format!("={s}"),
                Hit::Store(s) => format!("store {s}"),
            })
            .collect()
    }

    #[test]
    fn the_best_fit_comes_first() {
        let l = list(&["Decode It", "Visual Studio Code", "Codec Pack"]);
        let mut used = Used::default();
        assert_eq!(names(&l, &search(&l, &[], &used, "code", 9)), ["Codec Pack", "Visual Studio Code", "Decode It"]);
        assert_eq!(names(&l, &search(&l, &[], &used, "VSC", 9)), ["Visual Studio Code"]);
        assert_eq!(names(&l, &search(&l, &[], &used, "vis code", 9)), ["Visual Studio Code"]);
        // Among equals, the one used more.
        let l = list(&["Note One", "Notepad"]);
        used.0.insert("id.Note One".into(), 1);
        assert_eq!(names(&l, &search(&l, &[], &used, "note", 9)), ["Note One", "Notepad"]);
        used.0.insert("id.Notepad".into(), 5);
        assert_eq!(names(&l, &search(&l, &[], &used, "note", 9)), ["Notepad", "Note One"]);
        assert!(search(&l, &[], &used, "  ", 9).is_empty());
    }

    #[test]
    fn projects_come_after_apps() {
        let (l, used) = (list(&["Lwk Dock"]), Used::default());
        let folders = ["/home/a/Projects/LwkDock".into(), "/home/a/Projects/Other".into()];
        assert_eq!(search(&l, &folders, &used, "lwk", 9), [Hit::App(0), Hit::Project(0)]);
        assert_eq!(search(&l, &folders, &used, "oth", 9), [Hit::Project(1)]);
    }

    #[test]
    fn lwkos_is_found_by_other_words_too() {
        let (mut l, used) = (list(&["Paper"]), Used::default());
        l[0].also = "wallpaper".into();
        assert_eq!(names(&l, &search(&l, &[], &used, "wallpaper", 9)), ["[Next wallpaper]", "Paper"]);
        assert_eq!(names(&l, &search(&l, &[], &used, "reboot", 9)), ["[Restart]"]);
    }

    #[test]
    fn the_first_row_fills_up_with_what_is_in_the_dock() {
        let l = list(&["A", "B", "C", "D"]);
        let mut used = Used::default();
        used.0.insert("id.C".into(), 3);
        let dock = ["id.D".to_string(), "id.C".into(), "Gone".into(), "id.A".into()];
        assert_eq!(favourites(&l, &used, &dock, 6), [2, 3, 0]);
        assert_eq!(favourites(&l, &used, &dock, 2), [2, 3]);
    }

    #[test]
    fn sums() {
        for (text, is) in [
            ("2+3*4", "14"),
            ("12 x (3 + 4)", "84"),
            ("0.1+0.2", "0.3"),
            ("-2^2", "-4"),
            ("2^3^2", "512"),
            ("200*15%", "30"),
            ("10/4", "2.5"),
            ("5-5", "0"),
            ("2*-3", "-6"),
        ] {
            assert_eq!(sum(text).as_deref(), Some(is), "{text}");
        }
        for text in ["7", "notepad++", "c++", "1/0", "2+", "(2+3", "-5", "3 apps", "", "2..5+1", "x"] {
            assert_eq!(sum(text), None, "{text}");
        }
        assert_eq!(sum(&("(".repeat(500) + "1+1")), None);
        assert_eq!(sum(&("1+".to_string() + &"-".repeat(500) + "1")), None);
    }
}

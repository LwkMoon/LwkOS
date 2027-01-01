//! All apps of Flathub, read from the list on this PC. Searching in it never
//! leaves the PC.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::BufRead;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub maker: String,
    pub license: String,
    pub version: String,
    /// When that came out, in seconds since 1970.
    pub updated: i64,
    pub words: Vec<String>,
    pub kinds: Vec<String>,
    /// Whether it is one point of a list, and what it says.
    pub about: Vec<(bool, String)>,
    pub shots: Vec<String>,
    pub links: Vec<(String, String)>,
    /// Flathub has checked that this comes from the maker.
    pub checked: bool,
}

/// The ones whose text is kept.
const LEAVES: [&str; 14] = [
    "id",
    "name",
    "summary",
    "developer_name",
    "project_license",
    "keyword",
    "category",
    "p",
    "li",
    "image",
    "url",
    "value",
    "bundle",
    "caption",
];

fn word(e: &BytesStart, key: &str) -> String {
    let found = e.try_get_attribute(key).ok().flatten();
    found.and_then(|a| a.unescape_value().ok().map(|v| v.into_owned())).unwrap_or_default()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn read(from: impl BufRead) -> Vec<App> {
    let mut xml = Reader::from_reader(from);
    let (mut list, mut buf) = (Vec::new(), Vec::new());
    let (mut path, mut skip): (Vec<String>, usize) = (Vec::new(), 0);
    let (mut app, mut fits, mut text, mut kind) = (App::default(), false, String::new(), String::new());
    // The best picture of a screenshot so far, and how wide it is.
    let mut shot: (i64, String) = Default::default();
    let mut wide = 0;
    loop {
        buf.clear();
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                // Other languages come after English, and are most of the file.
                if skip > 0 || e.try_get_attribute("xml:lang").ok().flatten().is_some() {
                    skip += 1;
                    continue;
                }
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                match name.as_str() {
                    "component" => {
                        app = App::default();
                        fits = matches!(word(&e, "type").as_str(), "desktop" | "desktop-application" | "console-application");
                    }
                    "screenshot" => shot = Default::default(),
                    "image" => (kind, wide) = (word(&e, "type"), word(&e, "width").parse().unwrap_or(0)),
                    "url" | "bundle" => kind = word(&e, "type"),
                    "value" => kind = word(&e, "key"),
                    "release" => release(&e, &mut app),
                    _ => {}
                }
                if LEAVES.contains(&name.as_str()) {
                    text.clear();
                }
                path.push(name);
            }
            Ok(Event::Empty(e)) if skip == 0 && e.name().as_ref() == b"release" => release(&e, &mut app),
            Ok(Event::Text(t)) if skip == 0 => text.push_str(&t.unescape().unwrap_or_default()),
            Ok(Event::CData(t)) if skip == 0 => text.push_str(&String::from_utf8_lossy(&t)),
            Ok(Event::End(_)) => {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                let name = path.pop().unwrap_or_default();
                let above = path.last().map_or("", String::as_str);
                let said = if LEAVES.contains(&name.as_str()) { one_line(&text) } else { String::new() };
                match (above, name.as_str()) {
                    ("component", "id") if app.id.is_empty() => app.id = said.trim_end_matches(".desktop").into(),
                    // What flatpak calls it, which is what counts.
                    ("component", "bundle") => {
                        if let Some(id) = said.strip_prefix("app/").and_then(|b| b.split('/').next()) {
                            app.id = id.into();
                        } else if kind == "flatpak" {
                            fits = false;
                        }
                    }
                    ("component", "name") => app.name = said,
                    ("component", "summary") => app.summary = said,
                    ("component", "developer_name") | ("developer", "name") => app.maker = said,
                    ("component", "project_license") => app.license = said,
                    ("keywords", "keyword") => app.words.push(said.to_lowercase()),
                    ("categories", "category") => app.kinds.push(said),
                    // The notes of a release look the same, and are not wanted.
                    (_, "p" | "li") if path.get(2).is_some_and(|p| p == "description") && !said.is_empty() => {
                        app.about.push((name == "li", said))
                    }
                    ("screenshot", "image") => {
                        // Big enough to look at, and no bigger.
                        let better = if kind == "source" { shot.1.is_empty() } else { wide <= 1300 && wide > shot.0 };
                        if better && said.starts_with("https://") {
                            shot = (if kind == "source" { 0 } else { wide }, said);
                        }
                    }
                    (_, "screenshot") if !shot.1.is_empty() => app.shots.push(std::mem::take(&mut shot.1)),
                    ("component", "url") if said.starts_with("https://") => app.links.push((kind.clone(), said)),
                    (_, "value") if kind == "flathub::verification::verified" => app.checked = said == "true",
                    (_, "component") if fits && !app.id.is_empty() && !app.name.is_empty() => list.push(std::mem::take(&mut app)),
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                eprintln!("lwkstore: the list ends early: {e}");
                break;
            }
            _ => {}
        }
    }
    list
}

/// The newest one comes first.
fn release(e: &BytesStart, app: &mut App) {
    if app.version.is_empty() {
        app.version = word(e, "version");
        app.updated = word(e, "timestamp").parse().unwrap_or(0);
    }
}

/// How well an app fits what somebody typed. Every word has to be somewhere.
fn fit(app: &App, words: &[String]) -> Option<u32> {
    let name = app.name.to_lowercase();
    let whole = words.join(" ");
    let mut sum = if name == whole {
        400
    } else if name.starts_with(&whole) {
        150
    } else {
        0
    };
    let begins = |text: &str, w: &str| text.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(w));
    for w in words {
        sum += if begins(&name, w) {
            60
        } else if name.contains(w.as_str()) {
            30
        } else if app.words.iter().any(|k| begins(k, w)) {
            20
        } else if begins(&app.summary.to_lowercase(), w) {
            12
        } else if begins(&app.maker.to_lowercase(), w) || app.id.to_lowercase().contains(w.as_str()) {
            8
        } else {
            return None;
        };
    }
    Some(sum + if app.checked { 5 } else { 0 })
}

pub fn search<'a>(list: &'a [App], typed: &str, liked: &[&str]) -> Vec<&'a App> {
    let words: Vec<String> = typed.to_lowercase().split_whitespace().take(8).map(String::from).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u32, &App)> =
        list.iter().filter_map(|a| Some((fit(a, &words)? + if liked.contains(&a.id.as_str()) { 25 } else { 0 }, a))).collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase())));
    found.into_iter().map(|f| f.1).collect()
}

/// Everything of a kind. What the maker brings comes first.
pub fn of_kind<'a>(list: &'a [App], kind: &str, liked: &[&str]) -> Vec<&'a App> {
    let mut found: Vec<&App> = list.iter().filter(|a| a.kinds.iter().any(|k| k == kind)).collect();
    found.sort_by_cached_key(|a| (!liked.contains(&a.id.as_str()), !a.checked, a.name.to_lowercase()));
    found
}

pub fn count(list: &[App]) -> HashMap<&str, usize> {
    let mut all = HashMap::new();
    for kind in list.iter().flat_map(|a| &a.kinds) {
        *all.entry(kind.as_str()).or_insert(0) += 1;
    }
    all
}

/// As much as a card shows.
pub fn card(a: &App) -> Value {
    json!({ "id": a.id, "name": a.name, "summary": a.summary, "maker": a.maker, "checked": a.checked })
}

pub fn page(a: &App) -> Value {
    let mut page = card(a);
    page["license"] = json!(a.license);
    page["version"] = json!(a.version);
    page["updated"] = json!(a.updated);
    page["about"] = json!(a.about);
    page["shots"] = json!(a.shots.iter().take(8).collect::<Vec<_>>());
    page["links"] = json!(a.links);
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"<?xml version="1.0"?><components version="0.8" origin="flatpak">
<component type="runtime"><id>org.freedesktop.Platform</id><name>Runtime</name><bundle type="flatpak">runtime/org.freedesktop.Platform/x86_64/25.08</bundle></component>
<component type="desktop-application"><id>org.moon.Player.desktop</id><name>Moon Player</name><name xml:lang="de">Mondspieler</name>
<summary>Plays   music &amp; more</summary><developer id="org.moon"><name>LwkMoon</name></developer><project_license>MIT</project_license>
<description><p>It <em>plays</em>
 songs.</p><ul><li>Fast</li><li xml:lang="de">Schnell</li></ul></description>
<keywords><keyword>Audio</keyword></keywords><categories><category>AudioVideo</category></categories>
<screenshots><screenshot type="default"><caption>One</caption><image type="source" width="3000">https://x.org/big.png</image><image type="thumbnail" width="624">https://x.org/s.png</image><image type="thumbnail" width="1248">https://x.org/m.png</image></screenshot>
<screenshot><image type="source">https://x.org/only.png</image></screenshot></screenshots>
<releases><release version="2.1" timestamp="1700000000"><description><p>Not this</p></description></release><release version="2.0" timestamp="1600000000"/></releases>
<url type="homepage">https://moon.org</url><url type="bad">javascript:alert(1)</url>
<custom><value key="flathub::verification::verified">true</value></custom><bundle type="flatpak" runtime="x">app/org.moon.Player/x86_64/stable</bundle></component>
<component type="desktop"><id>org.sun.Notes</id><name>Notes</name><summary>Write while music plays</summary><bundle type="flatpak">app/org.sun.Notes/x86_64/stable</bundle></component></components>"#;

    #[test]
    fn reads_the_list() {
        let list = read(LIST.as_bytes());
        assert_eq!(list.len(), 2);
        let a = &list[0];
        assert_eq!(
            (a.id.as_str(), a.name.as_str(), a.summary.as_str(), a.maker.as_str()),
            ("org.moon.Player", "Moon Player", "Plays music & more", "LwkMoon")
        );
        assert_eq!((a.version.as_str(), a.updated, a.checked), ("2.1", 1_700_000_000, true));
        assert_eq!(a.about, [(false, "It plays songs.".into()), (true, "Fast".into())]);
        assert_eq!(a.shots, ["https://x.org/m.png", "https://x.org/only.png"]);
        assert_eq!(a.links, [("homepage".into(), "https://moon.org".into())]);
        assert!(!list[1].checked);
        // Half a file gives half a list.
        assert_eq!(read(&LIST.as_bytes()[..LIST.len() - 60]).len(), 1);
    }

    #[test]
    fn finds_what_is_meant() {
        let list = read(LIST.as_bytes());
        let names = |q: &str| search(&list, q, &[]).iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("music"), ["Moon Player", "Notes"]);
        assert_eq!(names("moon PLAY"), ["Moon Player"]);
        assert_eq!(names("audio"), ["Moon Player"]);
        assert!(names("music zebra").is_empty() && names("  ").is_empty());
        assert_eq!(search(&list, "music", &["org.sun.Notes"])[0].name, "Notes");
        assert_eq!(of_kind(&list, "AudioVideo", &[]).len(), 1);
        assert_eq!(count(&list)["AudioVideo"], 1);
        assert_eq!(page(&list[0])["about"][1][1], "Fast");
    }
}

//! The weather, and the year and the builds on GitHub, for the notch.
//! Nothing is asked for until somebody types a city or a name.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const WEATHER_EVERY: Duration = Duration::from_secs(20 * 60);
/// GitHub lets strangers ask 60 times an hour. A round takes one question, and one more for each project that is busy.
const BUILDS_EVERY: Duration = Duration::from_secs(3 * 60);
const RUNNING_EVERY: Duration = Duration::from_secs(5 * 60);
const REPOS: usize = 3;
/// A build begins a moment after somebody pushed, so it looks this many times.
const LOOKS: u32 = 3;
/// Builds that began by themselves are found in every so many rounds.
const ALL_EVERY: u32 = 6;
const YEAR_EVERY: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sky {
    Clear,
    Some,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    /// From the numbers of the World Meteorological Organization.
    fn from(code: u64) -> Self {
        match code {
            0 | 1 => Sky::Clear,
            2 => Sky::Some,
            45 | 48 => Sky::Fog,
            51..=67 | 80..=82 => Sky::Rain,
            71..=77 | 85 | 86 => Sky::Snow,
            95..=99 => Sky::Storm,
            _ => Sky::Cloudy,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Sky::Clear => "Clear",
            Sky::Some => "Partly cloudy",
            Sky::Cloudy => "Cloudy",
            Sky::Fog => "Fog",
            Sky::Rain => "Rain",
            Sky::Snow => "Snow",
            Sky::Storm => "Thunderstorm",
        }
    }
}

/// An hour, or a whole day.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub when: String,
    pub sky: Sky,
    pub day: bool,
    pub high: i32,
    pub low: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub place: String,
    pub now: i32,
    pub feels: i32,
    pub sky: Sky,
    pub day: bool,
    pub hours: Vec<Part>,
    pub days: Vec<Part>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Runs,
    Good,
    Bad,
    /// Stopped or skipped.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    pub id: u64,
    pub repo: String,
    pub title: String,
    pub state: State,
    pub url: String,
    /// When something last happened to it, in seconds since 1970.
    pub at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    /// From 0 to 4, like GitHub shades it.
    pub level: u8,
    pub count: u32,
}

/// What somebody did on GitHub in the last year, one day after the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Year {
    #[default]
    Asks,
    Silent,
    Known(Vec<Day>),
}

/// What somebody wants to know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    pub place: Option<Place>,
    pub fahrenheit: bool,
    pub github: String,
    /// Whether builds are wanted, and the year.
    pub builds: bool,
    pub year: bool,
}

impl Wish {
    fn asks(&self, what: bool) -> Option<&str> {
        Some(self.github.as_str()).filter(|name| what && is_name(name))
    }
}

pub enum Told {
    Weather(Option<Weather>),
    Year(Year),
    /// A build that is through.
    Over(Build),
}

/// Runs until nobody wants to know any more.
pub fn watch(wishes: &Receiver<Wish>, mut tell: impl FnMut(Told) -> bool) {
    let mut wish = Wish::default();
    let (mut weather_at, mut builds_at, mut year_at): (Option<Instant>, Option<Instant>, Option<Instant>) = (None, None, None);
    let mut watched = Watched::default();
    loop {
        let now = Instant::now();
        if weather_at.is_some_and(|t| t <= now) {
            let weather = wish.place.as_ref().and_then(|p| weather(p, wish.fahrenheit));
            // Without the internet it tries again soon and keeps the old one.
            weather_at = Some(now + if weather.is_some() { WEATHER_EVERY } else { Duration::from_secs(60) });
            if weather.is_some() && !tell(Told::Weather(weather)) {
                return;
            }
        }
        if builds_at.is_some_and(|t| t <= now) {
            let over = watched.look(&wish.github);
            builds_at = Some(now + if watched.runs() > 1 { RUNNING_EVERY } else { BUILDS_EVERY });
            if !over.into_iter().all(|build| tell(Told::Over(build))) {
                return;
            }
        }
        if year_at.is_some_and(|t| t <= now) {
            let days =
                fetch(&format!("https://github.com/users/{}/contributions", wish.github)).map(|page| year(&String::from_utf8_lossy(&page)));
            let days = days.filter(|d| !d.is_empty());
            year_at = Some(now + if days.is_some() { YEAR_EVERY } else { Duration::from_secs(60) });
            if !tell(Told::Year(days.map_or(Year::Silent, Year::Known))) {
                return;
            }
        }
        let next = [weather_at, builds_at, year_at].into_iter().flatten().min();
        let wait = next.map_or(Duration::from_secs(3600), |t| t.saturating_duration_since(Instant::now()));
        match wishes.recv_timeout(wait) {
            Ok(new) => {
                if (&new.place, new.fahrenheit) != (&wish.place, wish.fahrenheit) {
                    weather_at = new.place.is_some().then(Instant::now);
                    if !tell(Told::Weather(None)) {
                        return;
                    }
                }
                if new.asks(new.builds) != wish.asks(wish.builds) {
                    builds_at = new.asks(new.builds).map(|_| Instant::now());
                    watched = Watched::default();
                }
                if new.asks(new.year) != wish.asks(wish.year) {
                    year_at = new.asks(new.year).map(|_| Instant::now());
                    if !tell(Told::Year(Year::Asks)) {
                        return;
                    }
                }
                wish = new;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn get(url: &str) -> Option<Value> {
    serde_json::from_slice(&fetch(url)?).ok()
}

fn fetch(url: &str) -> Option<Vec<u8>> {
    let limits = ["-sfg", "--proto", "=https", "--max-time", "15", "--max-filesize", "3000000", "--url", url];
    let got = Command::new("curl").args(limits).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    got.status.success().then_some(got.stdout)
}

/// For the end of an address.
fn escaped(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Finds a city by its name.
pub fn find(city: &str) -> Option<Place> {
    let answer = get(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={}", escaped(city.trim())))?;
    place(&answer)
}

fn place(answer: &Value) -> Option<Place> {
    let first = answer["results"].get(0)?;
    // About a kilometre is exact enough, and all anybody should know.
    let near = |v: &Value| v.as_f64().map(|x| (x * 100.0).round() / 100.0);
    Some(Place { name: first["name"].as_str()?.into(), lat: near(&first["latitude"])?, lon: near(&first["longitude"])? })
}

fn weather(place: &Place, fahrenheit: bool) -> Option<Weather> {
    let unit = if fahrenheit { "&temperature_unit=fahrenheit" } else { "" };
    let answer = get(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,weather_code,is_day\
         &hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min\
         &timezone=auto&forecast_days=6&forecast_hours=7{unit}",
        place.lat, place.lon
    ))?;
    read_weather(&answer, &place.name)
}

fn read_weather(answer: &Value, name: &str) -> Option<Weather> {
    let whole = |v: &Value| v.as_f64().map(|t| t.round() as i32);
    let now = &answer["current"];
    let (hourly, daily) = (&answer["hourly"], &answer["daily"]);
    let hours = hourly["time"].as_array()?.iter().enumerate().skip(1).take(6).filter_map(|(i, time)| {
        let high = whole(&hourly["temperature_2m"][i])?;
        let when = time.as_str()?.split_once('T')?.1.into();
        let sky = Sky::from(hourly["weather_code"][i].as_u64()?);
        Some(Part { when, sky, day: hourly["is_day"][i].as_u64() != Some(0), high, low: high })
    });
    let days = daily["time"].as_array()?.iter().enumerate().skip(1).take(5).filter_map(|(i, day)| {
        let day = NaiveDate::parse_from_str(day.as_str()?, "%Y-%m-%d").ok()?;
        let sky = Sky::from(daily["weather_code"][i].as_u64()?);
        let (high, low) = (whole(&daily["temperature_2m_max"][i])?, whole(&daily["temperature_2m_min"][i])?);
        Some(Part { when: day.format("%a").to_string(), sky, day: true, high, low })
    });
    Some(Weather {
        place: name.into(),
        now: whole(&now["temperature_2m"])?,
        feels: whole(&now["apparent_temperature"])?,
        sky: Sky::from(now["weather_code"].as_u64()?),
        day: now["is_day"].as_u64() != Some(0),
        hours: hours.collect(),
        days: days.collect(),
    })
}

/// Letters, digits and hyphens, like GitHub allows them.
pub fn is_name(name: &str) -> bool {
    (1..=39).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && !name.starts_with('-')
}

/// The projects somebody worked on lately, and the last build of each.
#[derive(Default)]
struct Watched {
    round: u32,
    all: Vec<Project>,
}

struct Project {
    name: String,
    pushed: String,
    /// How many more times it looks because something was pushed.
    looks: u32,
    last: Option<Build>,
}

impl Watched {
    fn runs(&self) -> usize {
        self.all.iter().filter(|p| p.last.as_ref().is_some_and(|b| b.state == State::Runs)).count()
    }

    /// The builds that are through since the last look. The first look only finds out what there is.
    fn look(&mut self, name: &str) -> Vec<Build> {
        let Some(repos) = get(&format!("https://api.github.com/users/{name}/repos?sort=pushed&per_page={REPOS}")) else {
            return Vec::new();
        };
        let (first, every) = (self.round == 0, self.round % ALL_EVERY == 0);
        self.round += 1;
        let mut over = Vec::new();
        for repo in repos.as_array().into_iter().flatten() {
            let (Some(full), pushed) = (repo["full_name"].as_str(), repo["pushed_at"].as_str().unwrap_or_default()) else { continue };
            let at = self.all.iter().position(|p| p.name == full).unwrap_or_else(|| {
                self.all.push(Project { name: full.into(), pushed: pushed.into(), looks: LOOKS, last: None });
                self.all.len() - 1
            });
            let project = &mut self.all[at];
            if project.pushed != pushed {
                (project.pushed, project.looks) = (pushed.into(), LOOKS);
            }
            let runs = project.last.as_ref().is_some_and(|b| b.state == State::Runs);
            if !(every || runs || project.looks > 0) {
                continue;
            }
            project.looks = project.looks.saturating_sub(1);
            let Some(new) = get(&format!("https://api.github.com/repos/{full}/actions/runs?per_page=1")).and_then(|r| build(&r)) else {
                continue;
            };
            if !first && finished(project.last.as_ref(), &new) {
                over.push(new.clone());
            }
            project.last = Some(new);
        }
        over
    }
}

fn build(answer: &Value) -> Option<Build> {
    let run = answer["workflow_runs"].get(0)?;
    let url = run["html_url"].as_str().filter(|u| u.starts_with("https://github.com/"))?;
    Some(Build {
        id: run["id"].as_u64()?,
        repo: run["repository"]["name"].as_str()?.into(),
        title: run["display_title"].as_str().unwrap_or_default().into(),
        state: match (run["status"].as_str()?, run["conclusion"].as_str()) {
            ("completed", Some("success")) => State::Good,
            ("completed", Some("failure" | "timed_out" | "startup_failure")) => State::Bad,
            ("completed", _) => State::Other,
            _ => State::Runs,
        },
        url: url.into(),
        at: run["updated_at"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map_or(0, |t| t.timestamp()),
    })
}

/// Whether it is through since somebody last looked, also if it began after that. One that is done again keeps its number.
fn finished(old: Option<&Build>, new: &Build) -> bool {
    let news = old.is_none_or(|o| o.id != new.id || o.state == State::Runs || o.at != new.at && o.state != new.state);
    // A project nobody has looked at before may have been built long ago.
    let fresh = old.is_some() || chrono::Utc::now().timestamp() - new.at < 15 * 60;
    matches!(new.state, State::Good | State::Bad) && news && fresh
}

/// What stands in one of the quotes of a tag.
fn part<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let from = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[from..].split('"').next()
}

/// The days on the page that GitHub shows everybody: squares with a shade, and a line of text for each.
fn year(page: &str) -> Vec<Day> {
    let said = |tag: &str| {
        let words = tag.split_once('>')?.1;
        Some((part(tag.split('>').next()?, "for")?.to_string(), words.split_whitespace().next()?.replace(',', "").parse().unwrap_or(0)))
    };
    let counts: HashMap<String, u32> = page.split("<tool-tip").skip(1).filter_map(said).collect();
    let square = |tag: &str| {
        let tag = tag.split('>').next()?;
        let date = NaiveDate::parse_from_str(part(tag, "data-date")?, "%Y-%m-%d").ok()?;
        let count = part(tag, "id").and_then(|id| counts.get(id)).copied().unwrap_or(0);
        Some(Day { date, level: part(tag, "data-level")?.parse().ok().filter(|l| *l <= 4)?, count })
    };
    let mut days: Vec<Day> = page.split("<td").skip(1).filter_map(square).collect();
    days.sort_by_key(|d| d.date);
    days.dedup_by_key(|d| d.date);
    // A little more than a year at most.
    days.drain(..days.len().saturating_sub(371));
    days
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn weather_from_open_meteo() {
        let answer = json!({
            "current": {"temperature_2m": 17.6, "apparent_temperature": -0.4, "weather_code": 2, "is_day": 0},
            "hourly": {"time": ["2027-01-01T02:00", "2027-01-01T03:00"], "temperature_2m": [17.0, 16.5], "weather_code": [0, 61], "is_day": [0, 0]},
            "daily": {"time": ["2027-01-01", "2027-01-02"], "weather_code": [0, 95], "temperature_2m_max": [20, 21.2], "temperature_2m_min": [9, 8.8]}
        });
        let w = read_weather(&answer, "Karachi").unwrap();
        assert_eq!((w.now, w.feels, w.sky, w.day), (18, 0, Sky::Some, false));
        assert_eq!(w.hours, [Part { when: "03:00".into(), sky: Sky::Rain, day: false, high: 17, low: 17 }]);
        assert_eq!(w.days, [Part { when: "Sat".into(), sky: Sky::Storm, day: true, high: 21, low: 9 }]);
        assert!(read_weather(&json!({}), "").is_none());
    }

    #[test]
    fn cities_are_not_exact() {
        let answer = json!({"results": [{"name": "Lahore", "latitude": 31.558, "longitude": 74.35071}]});
        assert_eq!(place(&answer), Some(Place { name: "Lahore".into(), lat: 31.56, lon: 74.35 }));
        assert_eq!(place(&json!({})), None);
        assert_eq!(escaped("New York&x"), "New%20York%26x");
    }

    #[test]
    fn a_year_from_github() {
        let page = r#"<td tabindex="0" style="width: 11px" data-date="2026-12-31" id="contribution-day-component-4-1" data-level="2" role="gridcell"></td>
  <tool-tip id="tooltip-1" for="contribution-day-component-4-1" popover="manual">1,025 contributions on December 31st.</tool-tip>
<td data-date="2026-12-24" id="contribution-day-component-4-0" data-level="0"></td>
<tool-tip id="tooltip-2" for="contribution-day-component-4-0">No contributions on December 24th.</tool-tip><td class="label">Mon</td><td data-date="x" data-level="1">"#;
        let day = |d, level, count| Day { date: NaiveDate::from_ymd_opt(2026, 12, d).unwrap(), level, count };
        assert_eq!(year(page), [day(24, 0, 0), day(31, 2, 1025)]);
        assert!(year("<html>Not found</html>").is_empty());
    }

    #[test]
    fn builds_from_github() {
        let run = |status: &str, end: Value| {
            build(&json!({"workflow_runs": [{"id": 7, "status": status, "conclusion": end, "display_title": "Add a moon",
                "html_url": "https://github.com/a/b/actions/runs/7", "repository": {"name": "b"}}]}))
            .unwrap()
        };
        let (runs, good) = (run("in_progress", Value::Null), run("completed", json!("success")));
        assert_eq!((runs.state, good.state, run("completed", json!("cancelled")).state), (State::Runs, State::Good, State::Other));
        assert!(finished(Some(&runs), &good) && !finished(Some(&good), &good) && !finished(Some(&good), &runs));
        // One that began and ended between two looks, and a project that was not there before.
        assert!(finished(Some(&good), &Build { id: 8, ..good.clone() }));
        assert!(!finished(None, &good) && finished(None, &Build { at: chrono::Utc::now().timestamp(), ..good.clone() }));
        assert!(build(&json!({"workflow_runs": []})).is_none());
        assert!(is_name("LwkMoon") && !is_name("a/b") && !is_name("") && !is_name("-a"));
    }
}

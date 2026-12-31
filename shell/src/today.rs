//! The weather and the builds on GitHub, for the notch.
//! Nothing is asked for until somebody types a city or a name.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const WEATHER_EVERY: Duration = Duration::from_secs(20 * 60);
/// GitHub lets strangers ask 60 times an hour. One round takes up to four.
const BUILDS_EVERY: Duration = Duration::from_secs(10 * 60);
const RUNNING_EVERY: Duration = Duration::from_secs(5 * 60);
const REPOS: usize = 3;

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
}

/// What somebody wants to know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    pub place: Option<Place>,
    pub fahrenheit: bool,
    pub github: String,
}

pub enum Told {
    Weather(Option<Weather>),
    /// None if there was no answer.
    Builds(Option<Vec<Build>>),
}

/// Runs until nobody wants to know any more.
pub fn watch(wishes: &Receiver<Wish>, mut tell: impl FnMut(Told) -> bool) {
    let mut wish = Wish::default();
    let (mut weather_at, mut builds_at): (Option<Instant>, Option<Instant>) = (None, None);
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
            let builds = builds(&wish.github);
            let runs = builds.as_ref().is_some_and(|b| b.iter().any(|b| b.state == State::Runs));
            builds_at = Some(now + if runs { RUNNING_EVERY } else { BUILDS_EVERY });
            if !tell(Told::Builds(builds)) {
                return;
            }
        }
        let next = [weather_at, builds_at].into_iter().flatten().min();
        let wait = next.map_or(Duration::from_secs(3600), |t| t.saturating_duration_since(Instant::now()));
        match wishes.recv_timeout(wait) {
            Ok(new) => {
                if (&new.place, new.fahrenheit) != (&wish.place, wish.fahrenheit) {
                    weather_at = new.place.is_some().then(Instant::now);
                    if !tell(Told::Weather(None)) {
                        return;
                    }
                }
                if new.github != wish.github {
                    builds_at = (!new.github.is_empty()).then(Instant::now);
                    if !tell(Told::Builds(Some(Vec::new()))) {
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
    let limits = ["-sfg", "--proto", "=https", "--max-time", "15", "--max-filesize", "3000000", "--url", url];
    let got = Command::new("curl").args(limits).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    got.status.success().then(|| serde_json::from_slice(&got.stdout).ok())?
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
        let day = chrono::NaiveDate::parse_from_str(day.as_str()?, "%Y-%m-%d").ok()?;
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

/// The last build of each project somebody worked on lately.
fn builds(name: &str) -> Option<Vec<Build>> {
    if !is_name(name) {
        return None;
    }
    let repos = get(&format!("https://api.github.com/users/{name}/repos?sort=pushed&per_page={REPOS}"))?;
    let mut list = Vec::new();
    for repo in repos.as_array()? {
        let Some(full) = repo["full_name"].as_str() else { continue };
        let runs = get(&format!("https://api.github.com/repos/{full}/actions/runs?per_page=1"));
        list.extend(runs.and_then(|r| build(&r)));
    }
    Some(list)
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
    })
}

/// The builds that ran when somebody last looked and are through now.
pub fn finished(old: &[Build], new: &[Build]) -> Option<Build> {
    let through = |b: &&Build| matches!(b.state, State::Good | State::Bad) && old.iter().any(|o| o.id == b.id && o.state == State::Runs);
    new.iter().find(through).cloned()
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
    fn builds_from_github() {
        let run = |status: &str, end: Value| {
            build(&json!({"workflow_runs": [{"id": 7, "status": status, "conclusion": end, "display_title": "Add a moon",
                "html_url": "https://github.com/a/b/actions/runs/7", "repository": {"name": "b"}}]}))
            .unwrap()
        };
        let (runs, good) = (run("in_progress", Value::Null), run("completed", json!("success")));
        assert_eq!((runs.state, good.state, run("completed", json!("cancelled")).state), (State::Runs, State::Good, State::Other));
        assert_eq!(finished(&[runs.clone()], &[good.clone()]), Some(good.clone()));
        assert_eq!(finished(&[good.clone()], &[good]), None);
        assert!(build(&json!({"workflow_runs": []})).is_none());
        assert!(is_name("LwkMoon") && !is_name("a/b") && !is_name("") && !is_name("-a"));
    }
}

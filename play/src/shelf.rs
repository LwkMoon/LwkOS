//! What you told it: your own games, pictures, what is in front and what is hidden, and
//! how long those were played that nobody else counts.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub id: String,
    pub name: String,
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub own: Vec<Own>,
    /// Apps of the launcher that do not say that they are games, such as Windows programs.
    pub added: Vec<String>,
    pub hidden: Vec<String>,
    pub stars: Vec<String>,
    pub covers: BTreeMap<String, PathBuf>,
    /// When it was played last, and how many seconds in all.
    pub times: BTreeMap<String, (u64, u64)>,
}

fn at(config: &Path) -> PathBuf {
    config.join("lwkplay/games.json")
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Shelf {
    pub fn read(config: &Path) -> Self {
        fs::read_to_string(at(config)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// The old file stays until the new one is complete.
    pub fn write(&self, config: &Path) -> Result<(), String> {
        let to = at(config);
        let say = |e: std::io::Error| e.to_string();
        fs::create_dir_all(config.join("lwkplay")).map_err(say)?;
        let new = to.with_extension(format!("{}.new", std::process::id()));
        fs::write(&new, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?).map_err(say)?;
        fs::rename(new, to).map_err(say)
    }

    /// In the list, or not any more.
    pub fn flip(list: &mut Vec<String>, id: &str) {
        match list.iter().position(|i| i == id) {
            Some(i) => drop(list.remove(i)),
            None => list.push(id.into()),
        }
    }

    pub fn add(&mut self, name: &str, file: &str) -> String {
        if let Some(o) = self.own.iter().find(|o| o.file == file) {
            return o.id.clone();
        }
        let id = (1..).map(|n| format!("own:{n}")).find(|id| self.own.iter().all(|o| o.id != *id)).unwrap_or_default();
        self.own.push(Own { id: id.clone(), name: name.into(), file: file.into() });
        id
    }

    /// Nothing of it is left. Its file stays where it is.
    pub fn drop(&mut self, id: &str) {
        self.own.retain(|o| o.id != id);
        for list in [&mut self.added, &mut self.hidden, &mut self.stars] {
            list.retain(|i| i != id);
        }
        self.covers.remove(id);
        self.times.remove(id);
    }

    pub fn played(&mut self, id: &str, began: u64, seconds: u64) {
        let t = self.times.entry(id.into()).or_default();
        *t = (began, t.1 + seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_you_said() {
        let config = std::env::temp_dir().join(format!("lwkplay-shelf-{}", std::process::id()));
        let mut s = Shelf::read(&config);
        assert_eq!(s, Shelf::default());
        assert_eq!((s.add("A", "/a.exe"), s.add("B", "/b"), s.add("A again", "/a.exe")), ("own:1".into(), "own:2".into(), "own:1".into()));
        Shelf::flip(&mut s.stars, "own:1");
        Shelf::flip(&mut s.hidden, "own:2");
        Shelf::flip(&mut s.hidden, "own:2");
        s.played("own:1", 50, 10);
        s.played("own:1", 90, 5);
        s.write(&config).unwrap();
        let mut s = Shelf::read(&config);
        assert_eq!((s.times["own:1"], s.hidden.len(), s.stars.len()), ((90, 15), 0, 1));
        s.drop("own:1");
        assert_eq!((s.own.len(), s.stars.len(), s.times.len()), (1, 0, 0));
        assert_eq!(s.add("C", "/c"), "own:1");
        fs::remove_dir_all(config).unwrap();
    }
}

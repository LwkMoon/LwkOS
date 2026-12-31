//! Folders with code. Their names can be typed into the launcher.

use crate::apps;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const MOST: usize = 400;

/// Every folder in one of these places is a project.
pub fn find(places: &[String]) -> Vec<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let mut all: Vec<PathBuf> = places.iter().flat_map(|p| inside(&whole(p, &home))).collect();
    all.sort_by_key(|p| name(p).to_lowercase());
    all.dedup();
    all.truncate(MOST);
    all
}

fn whole(place: &str, home: &Path) -> PathBuf {
    place.strip_prefix("~/").map_or_else(|| place.into(), |rest| home.join(rest))
}

fn inside(place: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(place).into_iter().flatten().flatten().map(|e| e.path());
    all.filter(|p| !name(p).starts_with('.') && p.is_dir()).collect()
}

pub fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// In VS Code, or in a terminal while it is not installed.
pub fn open(path: &Path) {
    if apps::exists("code") {
        apps::run(Command::new("code").arg(path));
    } else {
        apps::run(Command::new("foot").arg("--working-directory").arg(path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_in_the_places() {
        let place = env::temp_dir().join(format!("lwk-projects-{}", std::process::id()));
        for folder in ["Moon", "app", ".git"] {
            fs::create_dir_all(place.join(folder)).unwrap();
        }
        fs::write(place.join("notes.txt"), "").unwrap();
        let places = [place.to_string_lossy().into_owned(), "/there/is/nothing".into()];
        let names: Vec<String> = find(&places).iter().map(|p| name(p)).collect();
        let _ = fs::remove_dir_all(&place);
        assert_eq!(names, ["app", "Moon"]);
        assert_eq!(whole("~/Code", Path::new("/home/a")), Path::new("/home/a/Code"));
    }
}

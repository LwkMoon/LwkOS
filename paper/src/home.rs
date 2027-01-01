//! What LwkPaper keeps: the last papers, and your signatures. Only you can read them.

use serde_json::{Value, json};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::{env, fs, io::Write, time::SystemTime};

const KEPT: usize = 12;
const START: &str = "data:image/png;base64,";

fn home() -> PathBuf {
    let config = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    config.unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config")).join("lwkpaper")
}

fn write(at: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = at.parent() {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    }
    let part = at.with_extension("part");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&part)?;
    f.write_all(data)?;
    fs::rename(part, at)
}

fn list() -> Vec<String> {
    fs::read_to_string(home().join("recent.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// The last papers that are still there.
pub fn recent() -> Vec<Value> {
    let there = list().into_iter().filter(|f| Path::new(f).is_file());
    there
        .map(|f| {
            let at = Path::new(&f);
            let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
            json!({ "file": f, "name": part(at.file_name()), "folder": part(at.parent().and_then(Path::file_name)) })
        })
        .collect()
}

pub fn remember(file: &str) {
    let mut all = list();
    all.retain(|f| f != file);
    all.insert(0, file.into());
    all.truncate(KEPT);
    save(&all);
}

fn save(all: &[String]) {
    if let Err(e) = write(&home().join("recent.json"), json!(all).to_string().as_bytes()) {
        eprintln!("lwkpaper: {e}");
    }
}

pub fn forget() {
    save(&[]);
}

/// Your signatures, as the page shows them.
pub fn signs() -> Vec<Value> {
    let Ok(all) = fs::read_dir(home().join("signs")) else { return Vec::new() };
    let mut names: Vec<String> =
        all.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".png64")).collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|n| {
            let data = fs::read_to_string(home().join("signs").join(&n)).ok()?;
            Some(json!({ "name": n, "data": format!("{START}{}", data.trim()) }))
        })
        .collect()
}

pub fn sign(data: &str) -> Result<(), String> {
    let kept =
        data.strip_prefix(START).filter(|d| d.len() < 4 << 20 && d.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)));
    let kept = kept.ok_or("This is no signature.")?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
    write(&home().join("signs").join(format!("{now}.png64")), kept.as_bytes()).map_err(|e| format!("It could not be kept: {e}"))
}

pub fn unsign(name: &str) {
    if name.ends_with(".png64") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.') {
        let _ = fs::remove_file(home().join("signs").join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_papers_and_signatures() {
        let at = env::temp_dir().join(format!("lwkpaper-test-{}", std::process::id()));
        // Nothing else in here looks at it.
        unsafe { env::set_var("XDG_CONFIG_HOME", &at) };
        assert!(recent().is_empty() && signs().is_empty());
        let here = env::current_exe().unwrap();
        for f in ["/nowhere.pdf", here.to_str().unwrap(), "/nowhere.pdf"] {
            remember(f);
        }
        assert_eq!((list().len(), recent().len()), (2, 1));
        for i in 0..20 {
            remember(&format!("/{i}"));
        }
        assert_eq!((list().len(), list()[0].as_str()), (KEPT, "/19"));
        forget();
        assert!(list().is_empty());
        sign(&format!("{START}aGk=")).unwrap();
        assert!(sign("data:image/png;base64,../x").is_err() && sign("hello").is_err());
        let all = signs();
        assert_eq!((all.len(), all[0]["data"].as_str().unwrap()), (1, "data:image/png;base64,aGk="));
        unsign("../recent.json");
        unsign(all[0]["name"].as_str().unwrap());
        assert!(signs().is_empty() && at.join("lwkpaper/recent.json").exists());
        fs::remove_dir_all(at).unwrap();
    }
}

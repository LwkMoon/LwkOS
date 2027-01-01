//! The list of apps, and their pictures. LwkOS brings a list with it, so the
//! store opens at once, without the internet too. A newer one is fetched
//! quietly now and then, as one file. Installing is not done from it: flatpak
//! asks Flathub itself, and checks what it gets.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

const FROM: &str = "https://dl.flathub.org/repo/appstream/x86_64";
/// What came with LwkOS.
const OURS: &str = "/usr/share/lwkos/store";
const LIST: &str = "appstream.xml.gz";
const DAYS: u64 = 3;

fn cache() -> Option<PathBuf> {
    let set = std::env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    Some(set.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?.join("lwkstore"))
}

fn age(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).ok().filter(|m| m.len() > 0)?.modified().ok()
}

/// The newest list there is on this PC.
pub fn list() -> Option<(PathBuf, SystemTime)> {
    let all = [cache().map(|c| c.join(LIST)), Some(PathBuf::from(OURS).join(LIST))];
    newest(all.into_iter().flatten())
}

fn newest(files: impl Iterator<Item = PathBuf>) -> Option<(PathBuf, SystemTime)> {
    files.filter_map(|f| age(&f).map(|a| (f, a))).max_by_key(|f| f.1)
}

/// Gives up on a line that stands still, and never waits for longer than that.
fn fetch(url: &str, to: &Path, most: u32, more: &[&str]) -> bool {
    let mut c = Command::new("curl");
    c.args(["-fsSL", "--proto", "=https", "--connect-timeout", "15", "--speed-limit", "500", "--speed-time", "30"]);
    c.args(["--max-filesize", &most.to_string()]).args(more).arg("-o").arg(to).arg(url);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Whether it is time to look for a newer list.
fn due(asked: Option<SystemTime>, now: SystemTime) -> bool {
    asked.is_none_or(|a| now.duration_since(a).map_or(true, |d| d > Duration::from_secs(DAYS * 86_400)))
}

/// Looks for a newer list, if it was not done lately. Says whether there is one.
pub fn refresh(now: bool) -> Result<bool, String> {
    const BAD: &str = "No internet. Try again when it is back.";
    let folder = cache().ok_or("no home")?;
    let asked = folder.join("asked");
    if !now && !due(fs::metadata(&asked).and_then(|m| m.modified()).ok(), SystemTime::now()) {
        return Ok(false);
    }
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let part = folder.join("list.part");
    _ = fs::remove_file(&part);
    let have = list();
    let since = have.as_ref().map(|h| h.0.display().to_string());
    // With the date of the server, and only when it is newer than what is here.
    let mut more = vec!["-R"];
    if let Some(since) = &since {
        more.extend(["-z", since]);
    }
    if !fetch(&format!("{FROM}/{LIST}"), &part, 80 << 20, &more) {
        _ = fs::remove_file(&part);
        return Err(BAD.into());
    }
    _ = File::create(&asked);
    if !part.exists() {
        return Ok(false);
    }
    let whole = Command::new("gzip").arg("-t").arg(&part).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if !whole || fs::metadata(&part).map_or(0, |m| m.len()) < 100_000 {
        _ = fs::remove_file(&part);
        return Err(BAD.into());
    }
    fs::rename(&part, folder.join(LIST)).map_err(|e| e.to_string())?;
    Ok(true)
}

fn png(file: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(file).ok()?.take(2 << 20).read_to_end(&mut bytes).ok()?;
    bytes.starts_with(b"\x89PNG\r\n").then_some(bytes)
}

/// A picture that is on this PC already. Never waits for anything.
pub fn icon(id: &str) -> Option<Vec<u8>> {
    let name = format!("{id}.png");
    let own = cache().map(|c| c.join("icons").join(&name));
    own.and_then(|f| png(&f)).or_else(|| png(&PathBuf::from(OURS).join("icons").join(&name)))
}

/// A few at a time, or a slow line would do nothing but begin.
struct Gate(Mutex<(usize, HashSet<String>)>, Condvar);
static GATE: std::sync::LazyLock<Gate> = std::sync::LazyLock::new(|| Gate(Mutex::new((0, HashSet::new())), Condvar::new()));

/// Gets a picture that is not here yet. Takes a moment, so never on the thread of the window.
pub fn bring(id: &str) -> bool {
    if icon(id).is_some() {
        return true;
    }
    let Some(folder) = cache().map(|c| c.join("icons")).filter(|f| fs::create_dir_all(f).is_ok()) else {
        return false;
    };
    let gate = &*GATE;
    let mut held = gate.0.lock().unwrap_or_else(PoisonError::into_inner);
    while held.0 >= 6 {
        held = gate.1.wait(held).unwrap_or_else(PoisonError::into_inner);
    }
    // Somebody gets it already, or it was not there.
    if !held.1.insert(id.into()) {
        return false;
    }
    held.0 += 1;
    drop(held);
    let (part, to) = (folder.join(format!("{id}.part")), folder.join(format!("{id}.png")));
    let good = ["128x128", "64x64"]
        .iter()
        .any(|size| fetch(&format!("{FROM}/icons/{size}/{id}.png"), &part, 2 << 20, &["-m", "40"]) && png(&part).is_some())
        && fs::rename(&part, to).is_ok();
    _ = fs::remove_file(&part);
    gate.0.lock().unwrap_or_else(PoisonError::into_inner).0 -= 1;
    gate.1.notify_one();
    good
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_now_and_then() {
        let now = SystemTime::now();
        assert!(due(None, now) && due(Some(now - Duration::from_secs(DAYS * 86_400 + 9)), now));
        // A clock that was wrong is no reason to never ask again.
        assert!(!due(Some(now - Duration::from_secs(60)), now) && due(Some(now + Duration::from_secs(9000)), now));
    }

    #[test]
    fn takes_the_newest() {
        let dir = std::env::temp_dir().join(format!("lwk-shelf-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (a, b, c) = (dir.join("a"), dir.join("b"), dir.join("c"));
        fs::write(&a, "old").unwrap();
        fs::write(&b, "new").unwrap();
        fs::write(&c, "").unwrap();
        File::options().write(true).open(&a).unwrap().set_modified(SystemTime::now() - Duration::from_secs(999)).unwrap();
        assert_eq!(newest([a, b.clone(), c.clone(), dir.join("none")].into_iter()).unwrap().0, b);
        assert!(png(&b).is_none() && newest([c].into_iter()).is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}

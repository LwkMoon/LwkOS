//! Programs for Windows and Android that were tried on LwkOS. The file comes from its maker,
//! and it is only opened when its checksum is the one that was tried.

use crate::catalog::App;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

struct Afar {
    name: &'static str,
    called: &'static str,
    by: &'static str,
    summary: &'static str,
    about: &'static str,
    /// What was seen when it was tried.
    tried: &'static str,
    kinds: &'static [&'static str],
    words: &'static [&'static str],
    site: &'static str,
    license: &'static str,
    version: &'static str,
    url: &'static str,
    size: u64,
    sum: &'static str,
    /// The entry it has in the launcher when it is here.
    entry: &'static str,
}

const BEFORE: &str = "lwk.afar.";

const ALL: [Afar; 6] = [
    Afar {
        name: "notepadpp",
        called: "Notepad++",
        by: "Don Ho, for Windows",
        summary: "The editor for text and code",
        about: "Many files in tabs, colors for about eighty languages, and search in whole folders.",
        tried: "",
        kinds: &["Development", "Utility"],
        words: &["editor", "text", "code", "windows", "notepad"],
        site: "https://notepad-plus-plus.org",
        license: "GPL-3.0-or-later",
        version: "8.9.9.1",
        url: "https://github.com/notepad-plus-plus/notepad-plus-plus/releases/download/v8.9.9.1/npp.8.9.9.1.Installer.x64.exe",
        size: 7_048_536,
        sum: "ce3267f5c4e7e42f847e00f4b20234da6150647203033cdde34a69593efc3152",
        entry: "windows-notepad--.desktop",
    },
    Afar {
        name: "7zip",
        called: "7-Zip",
        by: "Igor Pavlov, for Windows",
        summary: "Archives, the way you know them from Windows",
        about: "LwkExplorer and LwkTurn open and make archives by themselves. This is for who misses the real one.",
        tried: "",
        kinds: &["Utility"],
        words: &["zip", "rar", "archive", "7z", "windows"],
        site: "https://www.7-zip.org",
        license: "LGPL-2.1-or-later",
        version: "26.07",
        url: "https://github.com/ip7z/7zip/releases/download/26.07/7z2607-x64.exe",
        size: 1_662_272,
        sum: "8e060d5a418d7f546bfe731676c8eccf7955f529f17b15a33bf4059200c37e49",
        entry: "windows-7-zip-file-manager.desktop",
    },
    Afar {
        name: "winmerge",
        called: "WinMerge",
        by: "The WinMerge team, for Windows",
        summary: "Shows what is different in two files or folders",
        about: "Two versions of a file or a folder next to each other, with every difference marked.",
        tried: "",
        kinds: &["Development", "Utility"],
        words: &["compare", "difference", "diff", "merge", "windows"],
        site: "https://winmerge.org",
        license: "GPL-2.0-or-later",
        version: "2.16.60.2",
        url: "https://github.com/WinMerge/winmerge/releases/download/v2.16.60.2/WinMerge-2.16.60.2-x64-PerUser-Setup.exe",
        size: 18_728_640,
        sum: "a1212fd437684dcada6303834277e3f4ea27de88bda4776448dc1833ae143380",
        entry: "windows-winmerge.desktop",
    },
    Afar {
        name: "putty",
        called: "PuTTY",
        by: "Simon Tatham, for Windows",
        summary: "Talks to servers over SSH",
        about: "For saved sessions and keys from Windows. In the terminal of LwkOS the word ssh does the same.",
        tried: "",
        kinds: &["Network", "Development"],
        words: &["ssh", "server", "terminal", "telnet", "windows"],
        site: "https://www.chiark.greenend.org.uk/~sgtatham/putty/",
        license: "MIT",
        version: "0.85",
        url: "https://the.earth.li/~sgtatham/putty/0.85/w64/putty-64bit-0.85-installer.msi",
        size: 3_846_144,
        sum: "2213ebacf962b709411d654a40087508a694756bc4e41c5a1c24ad86596b2511",
        entry: "windows-putty.desktop",
    },
    Afar {
        name: "fdroid",
        called: "F-Droid",
        by: "F-Droid, for Android",
        summary: "A store with free apps for Android",
        about: "Thousands of open apps for Android. What you get in there runs on this PC, if its maker built it for PCs as well.",
        tried: "",
        kinds: &["Utility"],
        words: &["android", "apk", "store", "phone apps"],
        site: "https://f-droid.org",
        license: "GPL-3.0-or-later",
        version: "2.0.3",
        url: "https://f-droid.org/repo/org.fdroid.fdroid_2000053.apk",
        size: 12_774_751,
        sum: "dac55a0d17b1edf7e7286b48cfbd70c7c52fbb32a00af062c68830a437c47959",
        entry: "waydroid.org.fdroid.fdroid.desktop",
    },
    Afar {
        name: "newpipe",
        called: "NewPipe",
        by: "Team NewPipe, for Android",
        summary: "Videos and music without an account",
        about: "Watches YouTube, SoundCloud and others without signing in, and goes on in a small window.",
        tried: "",
        kinds: &["AudioVideo"],
        words: &["youtube", "android", "video", "music", "apk"],
        site: "https://newpipe.net",
        license: "GPL-3.0-or-later",
        version: "0.29.4",
        url: "https://github.com/TeamNewPipe/NewPipe/releases/download/v0.29.4/NewPipe_v0.29.4.apk",
        size: 17_554_749,
        sum: "def06224f5d0fbd8381e99bf5099dc2d8981fd358c91ea320834abc46538e0c6",
        entry: "waydroid.org.schabi.newpipe.desktop",
    },
];

fn find(id: &str) -> Option<&'static Afar> {
    let name = id.strip_prefix(BEFORE)?;
    ALL.iter().find(|a| a.name == name)
}

pub fn is(id: &str) -> bool {
    find(id).is_some()
}

fn windows(a: &Afar) -> bool {
    a.entry.starts_with("windows-")
}

/// What its page says instead of what flatpak would know.
pub fn cost(id: &str) -> Option<Value> {
    let a = find(id)?;
    let first = if windows(a) { "Wine, about 1 GB, comes with the first one" } else { "Android, about 2 GB, comes with the first one" };
    let load = if a.size > 0 { format!("{:.1} MB", a.size as f64 / 1e6) } else { String::new() };
    let may = [
        if windows(a) { "Runs in Wine, in a box with its own drive C" } else { "Runs inside Android, apart from your files" },
        "Comes straight from its maker, and the file is checked",
        first,
    ];
    Some(json!({ "load": load, "disk": "", "reach": may }))
}

pub fn apps() -> impl Iterator<Item = App> {
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect();
    // Only what was really tried is shown.
    ALL.iter().filter(|a| !a.tried.is_empty()).map(move |a| App {
        id: format!("{BEFORE}{}", a.name),
        name: a.called.into(),
        summary: a.summary.into(),
        maker: a.by.into(),
        license: a.license.into(),
        version: a.version.into(),
        words: words(a.words),
        kinds: words(a.kinds),
        about: [a.about, a.tried].iter().filter(|t| !t.is_empty()).map(|t| (false, t.to_string())).collect(),
        links: vec![("homepage".into(), a.site.into())],
        checked: true,
        ..App::default()
    })
}

fn entries() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    std::env::var_os("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from).join("applications")
}

pub fn installed() -> impl Iterator<Item = Value> {
    let at = entries();
    ALL.iter()
        .filter(move |a| at.join(a.entry).is_file())
        .map(|a| json!({ "id": format!("{BEFORE}{}", a.name), "name": a.called, "version": a.version, "size": "" }))
}

pub fn command(id: &str) -> Option<Command> {
    let mut c = Command::new("gio");
    c.arg("launch").arg(entries().join(find(id)?.entry));
    Some(c)
}

fn sum(file: &Path) -> String {
    let said = Command::new("sha256sum").arg("--").arg(file).output().map(|o| o.stdout).unwrap_or_default();
    String::from_utf8_lossy(&said).split_whitespace().next().unwrap_or("").to_string()
}

/// Gets the file and opens it, as if you had clicked it yourself. `tell` hears how far it is, and what runs.
pub fn get(id: &str, tell: &dyn Fn(f64, Option<u32>) -> bool) -> Result<(), String> {
    let a = find(id).ok_or("no such app")?;
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let folder = std::env::var_os("XDG_CACHE_HOME").map_or_else(|| home.join(".cache"), PathBuf::from).join("lwkstore/files");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = folder.join(a.url.rsplit('/').next().unwrap_or(a.name));
    if sum(&file) != a.sum {
        let part = file.with_extension("part");
        let _ = fs::remove_file(&part);
        let mut c = Command::new("curl");
        c.args(["-fsSL", "--proto", "=https", "--max-filesize", "200M", "--retry", "2", "-o"]).arg(&part).arg(a.url).stdin(Stdio::null());
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        let end = loop {
            let have = fs::metadata(&part).map_or(0, |m| m.len());
            let percent = if a.size > 0 { have as f64 / a.size as f64 * 95.0 } else { 0.0 };
            if !tell(percent.min(95.0), Some(child.id())) {
                let _ = child.kill();
            }
            if let Some(end) = child.try_wait().map_err(|e| e.to_string())? {
                break end;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        };
        if !end.success() {
            return Err("It could not be fetched. Try again when the internet is back.".into());
        }
        if sum(&part) != a.sum {
            let _ = fs::remove_file(&part);
            return Err("The file is not the one that was tried, so it was not opened.".into());
        }
        fs::rename(&part, &file).map_err(|e| e.to_string())?;
    }
    let there = || entries().join(a.entry).is_file();
    open(Command::new("lwkask").arg("open").arg(&file), tell, &there)?;
    if there() { Ok(()) } else { Err("It was not installed.".into()) }
}

/// Takes it off again, in the way of Windows or Android.
pub fn remove(id: &str, tell: &dyn Fn(f64, Option<u32>) -> bool) -> Result<(), String> {
    let a = find(id).ok_or("no such app")?;
    if windows(a) {
        open(Command::new("lwkask").arg("remove"), tell, &|| false)?;
    } else {
        let app = a.entry.trim_start_matches("waydroid.").trim_end_matches(".desktop");
        open(Command::new("waydroid").args(["app", "remove", app]), tell, &|| false)?;
        let _ = fs::remove_file(entries().join(a.entry));
    }
    if entries().join(a.entry).is_file() {
        Err("It is still here. Pick it in the list of Wine, and press Modify/Remove.".into())
    } else {
        Ok(())
    }
}

/// Waits for its end, or until it is `there`: some installers start what they installed.
fn open(c: &mut Command, tell: &dyn Fn(f64, Option<u32>) -> bool, there: &dyn Fn() -> bool) -> Result<(), String> {
    let had = there();
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    tell(99.0, Some(child.id()));
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if !had && there() {
            thread::spawn(move || child.wait());
            break;
        }
        thread::sleep(Duration::from_millis(500));
    }
    tell(99.0, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_one_is_complete() {
        assert!(apps().all(|a| a.about.len() == 2));
        assert!(is("lwk.afar.putty") && !is("lwk.afar.x") && !is("putty") && command("lwk.afar.x").is_none());
        for a in &ALL {
            assert!(a.url.starts_with("https://") && a.site.starts_with("https://"), "{}", a.name);
            assert!(a.sum.len() == 64 && a.sum.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "{}", a.name);
            assert!(crate::work::is_id(&format!("{BEFORE}{}", a.name)), "{}", a.name);
        }
    }
}

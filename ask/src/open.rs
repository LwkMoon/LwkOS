//! Programs that were fetched from somewhere: for Windows, as an AppImage, or as a package of Debian.
//! Nothing runs before you said so. What runs programs for Windows is only fetched when the first one is opened.

use crate::android;
use crate::card::{Card, card};
use crate::links;
use futures_channel::{mpsc, oneshot};
use futures_core::Stream;
use gtk::glib;
use gtk::prelude::*;
use std::collections::HashSet;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Command, Stdio, exit};
use std::rc::Rc;
use std::thread;
use std::{env, fs};

const WINE: &str = "org.winehq.Wine";
const FLATHUB: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Windows,
    AppImage,
    Package,
    Android,
}

/// By the name, and by how the file begins, so that a picture with a wrong name is not taken for a program.
fn kind(name: &str, begins: &[u8]) -> Option<Kind> {
    let end = name.rsplit_once('.').map(|n| n.1.to_lowercase()).unwrap_or_default();
    match end.as_str() {
        "exe" if begins.starts_with(b"MZ") => Some(Kind::Windows),
        "msi" if begins.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) => Some(Kind::Windows),
        // The shortcuts that Windows programs make for themselves.
        "lnk" if begins.starts_with(&[0x4C, 0, 0, 0]) => Some(Kind::Windows),
        "deb" if begins.starts_with(b"!<arch>\ndebian") => Some(Kind::Package),
        "apk" | "xapk" | "apks" if begins.starts_with(b"PK") => Some(Kind::Android),
        _ if begins.starts_with(b"\x7fELF") && begins.get(8..10) == Some(b"AI") => Some(Kind::AppImage),
        _ => None,
    }
}

pub fn run(file: &Path) -> ! {
    let Ok(file) = file.canonicalize() else {
        eprintln!("lwkask: there is no such file");
        exit(2);
    };
    let mut begins = [0; 32];
    let _ = fs::File::open(&file).and_then(|mut f| f.read(&mut begins));
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if gtk::init().is_err() {
        exit(2);
    }
    let Some(kind) = kind(&name, &begins) else {
        tell(&format!("{name} is not a program"), "It may be damaged, or only its name looks like one.")
    };
    match kind {
        Kind::Android => match android::fits(&android::inside(&file)) {
            android::Fit::Yes if android::there() && trusted().contains(&mark(&file)) => android::window(file),
            android::Fit::Yes => {}
            android::Fit::Phones => tell(
                "This app only runs on phones",
                "It was made for the processors in phones, and this PC has another kind. Often the same app exists for x86_64 as well: look on its page, or on F-Droid.",
            ),
            android::Fit::Parts => tell("This app comes in parts", "LwkOS can't put those together yet. Look for a single .apk of it."),
        },
        // You allowed it already, or it belongs to one that you did.
        Kind::AppImage if fs::metadata(&file).is_ok_and(|m| m.permissions().mode() & 0o100 != 0) => appimage(&file),
        Kind::Windows if trusted().contains(&mark(&file)) && has_wine() => wine(&file),
        _ => {}
    }
    let (who, word) = match kind {
        Kind::Windows => ("A program for Windows. Many work here, some do not. Only open it if you trust where it comes from.", "Open"),
        Kind::AppImage => {
            ("It can do everything that you can do, also with your files. Only open it if you trust where it comes from.", "Open")
        }
        Kind::Android => (
            "An Android app. It gets a space of its own and sees none of your files. Only install it if you trust where it comes from.",
            "Install",
        ),
        _ => ("A package for the whole system. Only install it if you trust where it comes from. It takes your password.", "Install"),
    };
    let what = if matches!(kind, Kind::Package | Kind::Android) { format!("Install {name}?") } else { format!("Open {name}?") };
    let card = Rc::new(card(&what, who, "Cancel", word));
    if kind == Kind::Windows && !has_wine() {
        card.say("What runs Windows programs is missing. It is fetched once, about 1 GB, and stays on this PC.", false);
        card.yes.set_label("Fetch and open");
    }
    if kind == Kind::Android && !android::there() {
        card.say("What runs Android apps is missing. It is fetched once, about 1 GB, and stays on this PC. It takes your password.", false);
        card.yes.set_label("Fetch and install");
    }
    let shown = card.clone();
    card.yes.connect_clicked(move |_| {
        shown.yes.set_sensitive(false);
        match kind {
            Kind::Windows if has_wine() => {
                trust(&file);
                wine(&file)
            }
            Kind::Windows => fetch(&shown, file.clone()),
            Kind::Package => package(&shown, file.clone()),
            Kind::Android => android::install(&shown, file.clone()),
            _ => match fs::set_permissions(&file, fs::Permissions::from_mode(0o755)) {
                Ok(()) => appimage(&file),
                Err(e) => shown.say(&e.to_string(), true),
            },
        }
    });
    card.window.show_all();
    card.no.grab_focus();
    gtk::main();
    exit(1)
}

fn tell(what: &str, who: &str) -> ! {
    let card = card(what, who, "Close", "Close");
    card.window.show_all();
    card.yes.hide();
    gtk::main();
    exit(1)
}

/// Becomes the program. Only comes back if that failed.
fn become_it(mut command: Command) -> ! {
    let e = command.stdin(Stdio::null()).exec();
    eprintln!("lwkask: {e}");
    tell("That did not open", &e.to_string())
}

fn appimage(file: &Path) -> ! {
    let mut c = Command::new(file);
    c.current_dir(home());
    become_it(c)
}

// ---- Windows -----------------------------------------------------------------

fn home() -> PathBuf {
    env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from)
}

/// Where Wine keeps its drive C, and the names of what was installed.
fn data() -> PathBuf {
    home().join(".var/app").join(WINE).join("data")
}

fn flatpak(words: &[&str]) -> Command {
    let mut c = Command::new("flatpak");
    c.args(words).stdin(Stdio::null()).env("LC_ALL", "C.UTF-8");
    c
}

fn has_wine() -> bool {
    flatpak(&["info", "--user", WINE]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// A file is known by what is in it, so another one with the same name is asked about again.
fn mark(file: &Path) -> String {
    let out = Command::new("sha256sum").arg("--").arg(file).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim_start_matches('\\').split(' ').next().unwrap_or("").to_string()).unwrap_or_default()
}

fn list() -> PathBuf {
    env::var_os("XDG_STATE_HOME").map_or_else(|| home().join(".local/state"), PathBuf::from).join("lwkos/trusted")
}

fn trusted() -> HashSet<String> {
    let own = fs::read_to_string(list()).unwrap_or_default();
    own.lines().filter(|l| l.len() == 64).map(str::to_string).collect()
}

pub fn trust(file: &Path) {
    let (mark, list) = (mark(file), list());
    let _ = list.parent().map(fs::create_dir_all);
    let old = fs::read_to_string(&list).unwrap_or_default();
    if mark.len() == 64 && !old.lines().any(|l| l == mark) {
        let _ = fs::write(list, format!("{old}{mark}\n"));
    }
}

/// Runs it, and afterwards puts what it installed into the launcher.
fn wine(file: &Path) -> ! {
    let folder = file.parent().unwrap_or(Path::new("/"));
    let own = format!("--filesystem={}", folder.display());
    let mut c = flatpak(&["run", "--user", &own, "--command=sh", WINE, "-c", STAY, "sh"]);
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("msi")) {
        c.args(["msiexec", "/i"]);
    } else {
        c.args(["start", "/wait", "/unix"]);
    }
    // Wine talks a lot about what it does not know. Nobody reads that.
    let end = c.arg(file).env("WINEDEBUG", "-all").spawn().and_then(|mut c| {
        // What was installed is in the launcher as soon as it is there, also if the program goes on.
        loop {
            if let Some(end) = c.try_wait()? {
                return Ok(end);
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
            shortcuts(false);
        }
    });
    shortcuts(true);
    exit(if end.is_ok_and(|e| e.success()) { 0 } else { 3 })
}

/// An installer is often gone before Wine has written down what is new, or it starts the program at
/// its end. All of that would go with the box, so the box stays until nobody is left in it.
const STAY: &str = "wine \"$@\"; end=$?; wineserver -w; exit $end";

/// The list of Windows's own programs, where they are taken off again.
pub fn remove() -> ! {
    let end = flatpak(&["run", "--user", WINE, "uninstaller"]).env("WINEDEBUG", "-all").status();
    shortcuts(true);
    exit(if end.is_ok_and(|e| e.success()) { 0 } else { 3 })
}

/// What an installer puts into the Start menu gets an entry in the launcher. Wine could do that by
/// itself, but the one from Flathub comes without that part. `over` is when nothing more will come.
fn shortcuts(over: bool) {
    let apps = env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from).join("applications");
    let _ = fs::create_dir_all(&apps);
    let drive = data().join("wine/drive_c");
    let mut menus = vec![drive.join("ProgramData")];
    menus.extend(fs::read_dir(drive.join("users")).into_iter().flatten().flatten().map(|e| e.path().join("AppData/Roaming")));
    let mut found = HashSet::new();
    for menu in menus {
        for link in in_menu(&menu.join("Microsoft/Windows/Start Menu"), 0) {
            let goes = fs::read(&link).ok().and_then(|b| links::target(&b));
            let Some(e) = link.strip_prefix(&drive).ok().and_then(|at| entry(at, goes.as_deref())) else { continue };
            let here = apps.join(&e.file);
            let icon = data().join("pictures").join(&e.file).with_extension("png");
            if !icon.exists() && (over || !here.exists()) {
                let program = goes.and_then(|g| on_drive(&drive, &g));
                let _ = program.and_then(|p| draw(&p, &icon));
            }
            let text = e.text(icon.exists().then_some(&icon));
            if fs::read_to_string(&here).ok().as_deref() != Some(&text) {
                let _ = fs::write(&here, text);
            }
            found.insert(e.file);
        }
    }
    // And what was removed in Windows's own way goes.
    for old in fs::read_dir(&apps).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()) {
        if old.starts_with("windows-") && old.ends_with(".desktop") && !found.contains(&old) {
            let _ = fs::remove_file(apps.join(old));
        }
    }
}

/// The shortcuts in a folder and below, but not what starts with Windows by itself.
fn in_menu(folder: &Path, deep: u8) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = e.path();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() && deep < 6 && !e.file_name().eq_ignore_ascii_case("startup") {
            all.extend(in_menu(&path, deep + 1));
        } else if kind.is_file() && path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            all.push(path);
        }
    }
    all.sort();
    all
}

struct Entry {
    file: String,
    name: String,
    /// What Wine is told to run, with the other slash than Windows has.
    runs: String,
    class: String,
}

/// Our entry for a shortcut on drive C that leads to this program.
fn entry(link: &Path, goes: Option<&str>) -> Option<Entry> {
    let (name, at) = (link.file_stem()?.to_str()?.trim(), link.to_str()?);
    let low = name.to_lowercase();
    // Nothing that could mean something else in the line that starts it.
    if name.is_empty() || at.chars().any(|c| c.is_control() || "\"`$\\".contains(c)) {
        return None;
    }
    if ["uninstall", "readme", "read me", "help", "manual", "web site", "website"].iter().any(|w| low.contains(w)) {
        return None;
    }
    // The program itself. Only when the shortcut does not say where that is, Windows has to find out.
    let runs = match goes {
        Some(g) if g.chars().all(|c| !c.is_control() && !"\"`$".contains(c)) => format!("\"{}\"", g.replace('\\', "/")),
        Some(_) => return None,
        None => format!("start \"C:\\\\\\\\{}\"", at.replace('/', "\\\\\\\\")),
    };
    let class = goes.and_then(|g| g.rsplit('\\').next()).unwrap_or("").to_lowercase();
    if goes.is_some() && !class.ends_with(".exe") || class.contains(char::is_control) {
        return None;
    }
    let id: String = low.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    Some(Entry { file: format!("windows-{id}.desktop"), name: name.into(), runs, class })
}

impl Entry {
    fn text(&self, icon: Option<&PathBuf>) -> String {
        let icon = icon.map_or_else(|| "application-x-executable".to_string(), |p| p.display().to_string());
        let (name, runs, class) = (&self.name, self.runs.replace('%', "%%"), &self.class);
        format!(
            "[Desktop Entry]\nType=Application\nName={name}\nComment=A program for Windows\nExec=flatpak run --user {WINE} {runs}\nIcon={icon}\nStartupWMClass={class}\nCategories=Wine;\n"
        )
    }
}

/// Where `C:\Program Files\x.exe` is. Windows does not care about large and small letters.
fn on_drive(drive: &Path, path: &str) -> Option<PathBuf> {
    let rest = path.strip_prefix("C:\\").or_else(|| path.strip_prefix("c:\\"))?;
    let mut at = drive.to_path_buf();
    for part in rest.split('\\').filter(|p| !p.is_empty()) {
        if part == ".." {
            return None;
        }
        let same = at.join(part);
        at = if same.exists() {
            same
        } else {
            fs::read_dir(&at)
                .ok()?
                .flatten()
                .find(|e| e.file_name().to_str().is_some_and(|n| n.to_lowercase() == part.to_lowercase()))?
                .path()
        };
    }
    Some(at)
}

/// The picture of a program, as a file that the launcher can show.
fn draw(program: &Path, to: &Path) -> Option<()> {
    use gtk::gdk_pixbuf::{PixbufLoader, prelude::*};
    // Nobody needs hundreds of megabytes read for a small picture.
    if fs::metadata(program).ok()?.len() > 120_000_000 {
        return None;
    }
    let picture = links::picture(&fs::read(program).ok()?)?;
    let loader = PixbufLoader::new();
    let read = loader.write(&picture);
    loader.close().ok()?;
    read.ok()?;
    fs::create_dir_all(to.parent()?).ok()?;
    loader.pixbuf()?.savev(to, "png", &[]).ok()
}

/// "stable-25.08" is newer than "stable-24.08".
fn newest(list: &str) -> Option<String> {
    let all = list.lines().filter_map(|l| {
        let mut words = l.split_whitespace();
        (words.next()? == WINE).then(|| words.next()).flatten()
    });
    all.filter(|b| b.starts_with("stable-")).max().map(str::to_string)
}

enum Step {
    Part(String, f64),
    Ready,
    Failed(String),
}

/// Fetches Wine, shows how far it is, and then opens the program.
fn fetch(card: &Rc<Card>, file: PathBuf) {
    card.what.set_text("Getting ready for Windows programs");
    card.who.set_text("This happens once. The next one opens at once.");
    card.say("Asking for the newest one", false);
    let shown = card.clone();
    long(card, get, move || {
        trust(&file);
        shown.window.hide();
        while gtk::events_pending() {
            gtk::main_iteration();
        }
        wine(&file)
    });
}

pub type Say<'a> = &'a dyn Fn(String, f64);

/// Something that takes a while, with a bar that shows how far it is.
pub fn long(card: &Rc<Card>, work: impl FnOnce(Say) -> Result<(), String> + Send + 'static, then: impl Fn() + 'static) {
    let bar = gtk::ProgressBar::new();
    bar.set_margin_top(10);
    card.inside.add(&bar);
    bar.show();
    let (to, mut from) = mpsc::unbounded();
    thread::spawn(move || {
        let end = work(&|text, part| drop(to.unbounded_send(Step::Part(text, part))));
        let _ = to.unbounded_send(match end {
            Ok(()) => Step::Ready,
            Err(why) => Step::Failed(why),
        });
    });
    let card = card.clone();
    glib::MainContext::default().spawn_local(async move {
        while let Some(step) = next(&mut from).await {
            match step {
                Step::Part(text, part) => {
                    card.window.show();
                    bar.set_fraction(part);
                    card.say(&text, false);
                }
                Step::Ready => then(),
                Step::Failed(why) => {
                    card.window.show();
                    bar.hide();
                    card.say(&why, true);
                    card.no.set_label("Close");
                }
            }
        }
    });
}

/// The next thing that the other side says. A channel without anybody on the other side is over.
async fn next<T>(from: &mut mpsc::UnboundedReceiver<T>) -> Option<T> {
    std::future::poll_fn(|cx| Pin::new(&mut *from).poll_next(cx)).await
}

/// Megabytes that are free where your files are.
fn room() -> Option<u64> {
    let out = Command::new("df").args(["--output=avail", "-BM", &std::env::var("HOME").ok()?]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().nth(1)?.trim().trim_end_matches('M').parse().ok()
}

fn get(say: Say) -> Result<(), String> {
    // It takes about 1.6 GB, and a disk that is full to the edge brings trouble of its own.
    if let Some(free) = room().filter(|mb| *mb < 2500) {
        return Err(format!("This needs 2.5 GB of room, and {:.1} GB are free.", free as f64 / 1000.0));
    }
    let quiet = |words: &[&str]| -> Result<String, String> {
        let out = flatpak(words).output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            eprintln!("lwkask: {words:?}: {}", String::from_utf8_lossy(&out.stderr).trim());
            Err("It could not be fetched. Is there internet?".into())
        }
    };
    quiet(&["remote-add", "--user", "--if-not-exists", "flathub", FLATHUB])?;
    let list = quiet(&["remote-ls", "--user", "flathub", "--app", "--all", "--columns=application,branch"])?;
    let branch = newest(&list).ok_or("It is not in the store right now.")?;
    let name = format!("{WINE}//{branch}");
    let mut child = flatpak(&["install", "--user", "-y", "--or-update", "flathub", &name])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut text = Vec::new();
    let mut piece = [0; 4096];
    // It paints over its own line, so there are no line ends to wait for.
    while let Some(n) = child.stdout.as_mut().and_then(|o| o.read(&mut piece).ok()).filter(|n| *n > 0) {
        text.extend_from_slice(&piece[..n]);
        let all = String::from_utf8_lossy(&text).into_owned();
        if let Some((part, speed)) = all.rsplit(['\r', '\n']).find_map(progress) {
            say(speed, part);
        }
        let keep = text.len().saturating_sub(2000);
        text.drain(..keep);
    }
    if child.wait().is_ok_and(|e| e.success()) { Ok(()) } else { Err("It could not be fetched. Is there room, and internet?".into()) }
}

/// "Installing 2/4… ████▌   47%  2.3 MB/s", as a part of the whole.
fn progress(line: &str) -> Option<(f64, String)> {
    let (before, after) = line.split_once('%')?;
    let part: f64 = before.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    let steps = before.split_whitespace().find_map(|w| {
        let (now, all) = w.trim_end_matches(['…', '.']).split_once('/')?;
        Some((now.parse::<f64>().ok()?, all.parse::<f64>().ok()?))
    });
    let (now, all) = steps.filter(|s| s.0 >= 1.0 && s.1 >= s.0).unwrap_or((1.0, 1.0));
    let speed = after.split("  ").map(str::trim).find(|w| !w.is_empty()).unwrap_or("").replace('\u{a0}', " ");
    Some((((now - 1.0) + part.min(100.0) / 100.0) / all, if speed.is_empty() { "Fetching".into() } else { format!("Fetching, {speed}") }))
}

// ---- Debian ------------------------------------------------------------------

fn package(card: &Rc<Card>, file: PathBuf) {
    card.say("Installing. This can take a minute.", false);
    // The password window has to be over this one.
    card.window.hide();
    let (done, answer) = oneshot::channel();
    thread::spawn(move || {
        let out = Command::new("pkexec").args(["apt-get", "install", "-y", "--"]).arg(&file).stdin(Stdio::null()).output();
        let _ = done.send(out);
    });
    let card = card.clone();
    glib::MainContext::default().spawn_local(async move {
        let (what, who) = match answer.await {
            Ok(Ok(o)) if o.status.success() => ("It is installed", "You find it in the launcher.".to_string()),
            // Nobody wanted it after all.
            Ok(Ok(o)) if matches!(o.status.code(), Some(126 | 127)) => exit(1),
            Ok(Ok(o)) => ("That could not be installed", why(&String::from_utf8_lossy(&o.stderr))),
            _ => ("That could not be installed", String::new()),
        };
        card.what.set_text(what);
        card.who.set_text(&who);
        card.say("", false);
        card.no.set_label("Close");
        card.window.show();
        card.yes.hide();
    });
}

fn why(text: &str) -> String {
    let line = text.lines().rev().find_map(|l| l.strip_prefix("E: ")).unwrap_or("Debian did not say why.");
    line.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_file_is() {
        let elf = b"\x7fELF\x02\x01\x01\0AI\x02\0\0\0\0\0";
        for (name, begins, is) in [
            ("Setup.EXE", &b"MZ\x90\0"[..], Some(Kind::Windows)),
            ("photo.exe", b"\x89PNG", None),
            ("a.msi", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1], Some(Kind::Windows)),
            ("x.deb", b"!<arch>\ndebian-binary", Some(Kind::Package)),
            ("game.apk", b"PK\x03\x04", Some(Kind::Android)),
            ("Tool.AppImage", elf, Some(Kind::AppImage)),
            ("tool", elf, Some(Kind::AppImage)),
            ("notes.txt", b"MZ", None),
            ("", b"", None),
        ] {
            assert_eq!(kind(name, begins), is, "{name}");
        }
    }

    #[test]
    fn the_newest_wine() {
        let list = "org.winehq.Wine\tstable-24.08\norg.winehq.Wine\tstable-25.08\norg.winehq.Wine\tdevel-25.08\norg.winehq.Wine.DLLs.dxvk\tstable-26.08\n";
        assert_eq!(newest(list).as_deref(), Some("stable-25.08"));
        assert_eq!(newest(""), None);
    }

    #[test]
    fn what_was_installed_gets_an_entry() {
        let at = |name: &str| PathBuf::from(format!("ProgramData/Microsoft/Windows/Start Menu/Programs/7-Zip/{name}.lnk"));
        let goes = Some(r"C:\Program Files\7-Zip\7zFM.exe");
        let e = entry(&at("7-Zip File Manager"), goes).unwrap();
        assert_eq!(e.file, "windows-7-zip-file-manager.desktop");
        let text = e.text(None);
        let line = "Exec=flatpak run --user org.winehq.Wine \"C:/Program Files/7-Zip/7zFM.exe\"\n";
        assert!(text.contains(line) && text.contains("StartupWMClass=7zfm.exe\n"), "{text}");
        assert!(entry(&at("100% x"), None).unwrap().text(None).contains(r#"start "C:\\\\ProgramData\\\\Microsoft"#));
        for (name, goes) in
            [("Uninstall 7-Zip", goes), ("7-Zip", Some(r"C:\Program Files\7-Zip\7-zip.chm")), ("a\nExec=x", goes), ("a$(x)", goes)]
        {
            assert!(entry(&at(name), goes).is_none(), "{name}");
        }
    }

    #[test]
    fn large_and_small_letters_are_the_same() {
        let drive = env::temp_dir().join(format!("lwkask-{}", std::process::id()));
        fs::create_dir_all(drive.join("Program Files/7-Zip")).unwrap();
        fs::write(drive.join("Program Files/7-Zip/7zFM.exe"), "MZ").unwrap();
        assert!(on_drive(&drive, r"C:\PROGRAM FILES\7-zip\7zfm.EXE").is_some_and(|p| p.ends_with("7-Zip/7zFM.exe")));
        assert!(on_drive(&drive, r"C:\..\x").is_none() && on_drive(&drive, r"Z:\x").is_none());
        fs::create_dir_all(drive.join("Start Menu/Programs/StartUp")).unwrap();
        fs::write(drive.join("Start Menu/Programs/StartUp/a.lnk"), "").unwrap();
        fs::write(drive.join("Start Menu/Programs/b.LNK"), "").unwrap();
        assert_eq!(in_menu(&drive.join("Start Menu"), 0), [drive.join("Start Menu/Programs/b.LNK")]);
        fs::remove_dir_all(drive).unwrap();
    }

    #[test]
    fn how_far_it_is() {
        let (part, speed) = progress("Installing 2/4… ████▌   50%  2.3\u{a0}MB/s").unwrap();
        assert!((part - 0.375).abs() < 0.001, "{part}");
        assert_eq!(speed, "Fetching, 2.3 MB/s");
        assert!(progress("Looking for matches…").is_none());
        assert_eq!(why("Reading\nE: Unable to locate package x\n"), "Unable to locate package x");
    }
}

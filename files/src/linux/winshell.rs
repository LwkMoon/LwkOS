//! The clipboard for files, the trash, and names, the Linux way. It has the
//! same functions as the Windows one.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use wl_clipboard_rs::{copy, paste};

use crate::fsx::home;
pub use crate::names::*;

/// What the place for deleted things is called here.
pub const BIN: &str = "Trash";

const LIST: &str = "text/uri-list";
const GNOME: &str = "x-special/gnome-copied-files";
const KDE: &str = "application/x-kde-cutselection";

// ---------------------------------------------------------------------------
// Addresses: file:///home/moon/My%20file

pub fn address(path: &Path) -> String {
    let mut out = "file://".to_owned();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn from_address(address: &str) -> Option<PathBuf> {
    let rest = address.trim().strip_prefix("file://")?;
    // After the slashes there can be the name of this PC.
    let rest = &rest[rest.find('/')?..];
    Some(PathBuf::from(std::ffi::OsString::from_vec(decode(rest))))
}

fn decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    out
}

pub fn addresses(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| address(p) + "\r\n").collect()
}

pub fn from_addresses(text: &str) -> Vec<PathBuf> {
    text.lines().filter(|l| !l.starts_with('#')).filter_map(from_address).collect()
}

// ---------------------------------------------------------------------------
// Clipboard

/// What is on the clipboard lives in a small process of its own, so it can
/// still be pasted after the window is closed.
static HOLDER: Mutex<Option<Child>> = Mutex::new(None);
static SEQUENCE: AtomicU32 = AtomicU32::new(1);
pub const HOLD: &str = "--hold-clipboard";

fn hand_over(kind: &str, content: &[u8]) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let child = Command::new(exe).args([HOLD, kind]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let given = child.stdin.take().is_some_and(|mut pipe| pipe.write_all(content).is_ok());
    let old = HOLDER.lock().unwrap().replace(child);
    SEQUENCE.fetch_add(1, Ordering::Relaxed);
    if let Some(mut old) = old {
        // It goes by itself as soon as the new one has the clipboard.
        std::thread::spawn(move || old.wait());
    }
    given
}

/// That process. It ends when somebody else copies something.
pub fn hold(kind: &str) -> i32 {
    let mut content = Vec::new();
    if std::io::stdin().read_to_end(&mut content).is_err() {
        return 1;
    }
    // Not the signals of the window it came from.
    // SAFETY: a plain call.
    unsafe { libc::setsid() };
    let part = |mime: &str, bytes: Vec<u8>| copy::MimeSource {
        source: copy::Source::Bytes(bytes.into()),
        mime_type: copy::MimeType::Specific(mime.to_owned()),
    };
    let text = |bytes: Vec<u8>| copy::MimeSource { source: copy::Source::Bytes(bytes.into()), mime_type: copy::MimeType::Text };
    let parts = if kind == "text" {
        vec![text(content)]
    } else {
        let paths: Vec<PathBuf> =
            content.split(|&b| b == 0).filter(|p| !p.is_empty()).map(|p| PathBuf::from(OsStr::from_bytes(p))).collect();
        let list: Vec<String> = paths.iter().map(|p| address(p)).collect();
        let plain: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
        vec![
            part(LIST, addresses(&paths).into_bytes()),
            part(GNOME, format!("{}\n{}", if kind == "cut" { "cut" } else { "copy" }, list.join("\n")).into_bytes()),
            part(KDE, if kind == "cut" { b"1" } else { b"0" }.to_vec()),
            text(plain.join("\n").into_bytes()),
        ]
    };
    let mut options = copy::Options::new();
    options.foreground(true);
    match options.copy_multi(parts) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("LwkExplorer: the clipboard does not take it: {e}");
            1
        }
    }
}

pub fn set_files(paths: &[PathBuf], cut: bool) -> bool {
    if paths.is_empty() {
        return false;
    }
    let all: Vec<&[u8]> = paths.iter().map(|p| p.as_os_str().as_bytes()).collect();
    HAS_FILES.store(true, Ordering::Relaxed);
    hand_over(if cut { "cut" } else { "copy" }, &all.join(&0))
}

pub fn set_text(text: &str) -> bool {
    HAS_FILES.store(false, Ordering::Relaxed);
    hand_over("text", text.as_bytes())
}

/// Reads one kind of what was copied. An app that hangs does not take the
/// window with it.
fn read(mime: paste::MimeType<'static>) -> Option<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let got = paste::get_contents(paste::ClipboardType::Regular, paste::Seat::Unspecified, mime);
        let mut bytes = Vec::new();
        let done = got.ok().and_then(|(pipe, _)| pipe.take(16 << 20).read_to_end(&mut bytes).ok());
        let _ = tx.send(done.map(|_| bytes));
    });
    rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
}

pub fn get_text() -> Option<String> {
    read(paste::MimeType::Text).map(|b| String::from_utf8_lossy(&b).into_owned()).filter(|t| !t.is_empty())
}

/// Files on the clipboard, and whether they were cut (move) or copied.
pub fn get_files() -> Option<(Vec<PathBuf>, bool)> {
    if let Some(text) = read(paste::MimeType::Specific(GNOME)) {
        let text = String::from_utf8_lossy(&text).into_owned();
        let paths = from_addresses(&text);
        if !paths.is_empty() {
            return Some((paths, text.starts_with("cut")));
        }
    }
    let paths = from_addresses(&String::from_utf8_lossy(&read(paste::MimeType::Specific(LIST))?));
    let cut = read(paste::MimeType::Specific(KDE)).is_some_and(|b| b.starts_with(b"1"));
    (!paths.is_empty()).then_some((paths, cut))
}

static HAS_FILES: AtomicBool = AtomicBool::new(false);
static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);

/// Asked while a menu is open. The answer is at most half a second old.
pub fn has_files() -> bool {
    let mut looked = LOOKED.lock().unwrap();
    if looked.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
        *looked = Some(Instant::now());
        std::thread::spawn(|| {
            let kinds = paste::get_mime_types(paste::ClipboardType::Regular, paste::Seat::Unspecified).unwrap_or_default();
            HAS_FILES.store(kinds.contains(LIST) || kinds.contains(GNOME), Ordering::Relaxed);
        });
    }
    HAS_FILES.load(Ordering::Relaxed)
}

/// Changes when somebody else has copied something after us.
pub fn sequence() -> u32 {
    let mut holder = HOLDER.lock().unwrap();
    if holder.as_mut().is_some_and(|c| !matches!(c.try_wait(), Ok(None))) {
        *holder = None;
        SEQUENCE.fetch_add(1, Ordering::Relaxed);
    }
    SEQUENCE.load(Ordering::Relaxed)
}

/// Clears the clipboard if it still holds what we put there.
pub fn clear_if(seq: u32) {
    if sequence() != seq {
        return;
    }
    if let Some(mut child) = HOLDER.lock().unwrap().take() {
        let _ = child.kill();
        let _ = child.wait();
        HAS_FILES.store(false, Ordering::Relaxed);
    }
}

// Control and V arrives as a normal key here, see `App::raw_input_hook`.
static PASTE: AtomicBool = AtomicBool::new(false);

pub fn install_paste_hook() {}

pub fn press_paste() {
    PASTE.store(true, Ordering::Relaxed);
}

pub fn take_paste_press() -> bool {
    PASTE.swap(false, Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// Trash, as all desktops on Linux do it: the things in files/, and where each
// one came from in info/.

fn device(path: &Path) -> Option<u64> {
    // For something that is not there yet, the folder it will be in counts.
    // The folder counts: when LwkOS runs from a stick, files name another drive than the folder they are in.
    path.ancestors().find_map(|p| std::fs::symlink_metadata(p).ok().filter(|m| m.is_dir())).map(|m| m.dev())
}

fn user() -> u32 {
    // SAFETY: a plain call that cannot fail.
    unsafe { libc::getuid() }
}

fn own_trash() -> PathBuf {
    let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map_or_else(|| home().join(".local/share"), PathBuf::from);
    data.join("Trash")
}

/// The folder that shows what was deleted.
pub fn bin_folder() -> PathBuf {
    let files = own_trash().join("files");
    let _ = std::fs::create_dir_all(&files);
    files
}

/// The same of every drive that has one.
pub fn bins(roots: &[PathBuf]) -> Vec<PathBuf> {
    let name = format!(".Trash-{}/files", user());
    let others = roots.iter().map(|r| r.join(&name)).filter(|b| b.is_dir());
    std::iter::once(bin_folder()).chain(others).collect()
}

/// A better name than that of the folder.
pub fn place_name(dir: &Path) -> Option<String> {
    match dir {
        _ if dir == Path::new("/") => Some(crate::fsx::system_name()),
        _ if dir == home() => Some("Home".into()),
        _ if is_bin(dir) => Some(BIN.into()),
        _ => None,
    }
}

/// Is this the folder with the deleted things, here or on a stick?
pub fn is_bin(dir: &Path) -> bool {
    dir == own_trash().join("files")
        || (dir.file_name() == Some(OsStr::new("files"))
            && dir.parent().and_then(Path::file_name) == Some(OsStr::new(&format!(".Trash-{}", user()))))
}

/// Is it right inside of that folder?
pub fn in_bin(path: &Path) -> bool {
    path.parent().is_some_and(is_bin)
}

/// The top of the drive a path is on.
fn top_of(path: &Path) -> PathBuf {
    let on = device(path);
    path.ancestors().take_while(|p| device(p) == on).last().unwrap_or(path).to_path_buf()
}

pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    recycle_to(paths, &own_trash())
}

fn recycle_to(paths: &[PathBuf], own: &Path) -> Result<(), String> {
    let mut failed = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if let Err(e) = recycle_one(path, own) {
            failed.push(format!("\"{name}\" {e}"));
        }
    }
    match &failed[..] {
        [] => Ok(()),
        [one] => Err(one.clone()),
        [first, rest @ ..] => Err(format!("{first}, and {} more", rest.len())),
    }
}

fn recycle_one(path: &Path, own: &Path) -> Result<(), String> {
    if in_bin(path) {
        return Err("is in the trash already. Delete permanently removes it for good.".into());
    }
    let _ = std::fs::create_dir_all(own);
    std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    // Nothing is copied for deleting, so every drive has a trash of its own.
    let (trash, written) = if device(own) == device(path) {
        (own.to_path_buf(), path.to_path_buf())
    } else {
        let top = top_of(path);
        let written = path.strip_prefix(&top).unwrap_or(path).to_path_buf();
        (top.join(format!(".Trash-{}", user())), written)
    };
    let (files, info) = (trash.join("files"), trash.join("info"));
    for dir in [&files, &info] {
        std::fs::create_dir_all(dir).map_err(|_| "is on a drive without a trash. Hold Shift to delete it for good.".to_owned())?;
    }
    let name = path.file_name().ok_or("cannot be deleted")?.to_string_lossy().into_owned();
    let when = crate::fsx::format_time(crate::fsx::now()).replace("  ", "T") + ":00";
    let written = address(&written);
    let text = format!("[Trash Info]\nPath={}\nDeletionDate={when}\n", written.trim_start_matches("file://"));
    for n in 1..10_000 {
        let (stem, ext) = split_ext(&name, path.is_dir());
        let name = if n == 1 { name.clone() } else { format!("{stem}.{n}{ext}") };
        let note = info.join(format!("{name}.trashinfo"));
        // Making the note first reserves the name.
        let Ok(mut file) = std::fs::OpenOptions::new().write(true).create_new(true).open(&note) else { continue };
        if std::fs::symlink_metadata(files.join(&name)).is_ok() {
            let _ = std::fs::remove_file(&note);
            continue;
        }
        let done = file.write_all(text.as_bytes()).and_then(|()| std::fs::rename(path, files.join(&name)));
        return done.map_err(|e| {
            let _ = std::fs::remove_file(&note);
            e.to_string()
        });
    }
    Err("cannot be deleted".into())
}

/// The note that belongs to something in the trash.
fn note_of(path: &Path) -> Option<PathBuf> {
    let mut name = path.file_name()?.to_os_string();
    name.push(".trashinfo");
    Some(path.parent()?.parent()?.join("info").join(name))
}

/// Where something in the trash was before.
pub fn came_from(path: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(note_of(path)?).ok()?;
    let was = text.lines().find_map(|l| l.strip_prefix("Path="))?;
    let was = PathBuf::from(std::ffi::OsString::from_vec(decode(was)));
    Some(if was.is_absolute() { was } else { path.parent()?.parent()?.parent()?.join(was) })
}

/// Puts things from the trash back where they were. Gives the new places.
pub fn put_back(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut back = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut to = came_from(path).ok_or_else(|| format!("Nobody knows where \"{name}\" was before. Cut it and paste it somewhere."))?;
        let dir = to.parent().unwrap_or(Path::new("/")).to_path_buf();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if std::fs::symlink_metadata(&to).is_ok() {
            let was = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let (stem, ext) = split_ext(&was, path.is_dir());
            to = dir.join(unique_name(&dir, stem, ext));
        }
        std::fs::rename(path, &to).map_err(|e| format!("\"{name}\" could not be put back: {e}"))?;
        if let Some(note) = note_of(path) {
            let _ = std::fs::remove_file(note);
        }
        back.push(to);
    }
    Ok(back)
}

/// Deletes for good. Links go, what they point to stays.
pub fn delete_permanently(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() {
        if std::fs::remove_dir_all(path).is_err() {
            // Folders nobody may write into, like the ones Go and Nix make.
            let mut stack = vec![path.to_path_buf()];
            while let Some(dir) = stack.pop() {
                let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
                let inside = std::fs::read_dir(&dir).into_iter().flatten().flatten();
                stack.extend(inside.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
            }
            std::fs::remove_dir_all(path)?;
        }
    } else {
        std::fs::remove_file(path)?;
    }
    if let Some(note) = Some(path).filter(|p| in_bin(p)).and_then(note_of) {
        let _ = std::fs::remove_file(note);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Names and places

/// Checks a name typed by the user.
pub fn validate_name(name: &str) -> Result<(), &'static str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("A name can't be empty");
    }
    if trimmed.contains(['/', '\0', '\n']) {
        return Err("A name can't contain /");
    }
    if trimmed == "." || trimmed == ".." {
        return Err("That name means a folder already");
    }
    if trimmed.len() > 255 {
        return Err("That name is too long");
    }
    Ok(())
}

/// Two names of one file, as on a stick that does not know big letters from
/// small ones.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let id = |p: &Path| std::fs::symlink_metadata(p).ok().map(|m| (m.dev(), m.ino()));
    id(a).is_some() && id(a) == id(b)
}

/// True when both are on the same drive, so a move is just a rename.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    matches!((device(a), device(b)), (Some(x), Some(y)) if x == y)
}

/// There is only one file manager here.
pub fn show_in_explorer(_path: &Path) {}

/// LwkTurn makes other files out of them.
pub fn can_turn() -> bool {
    Path::new("/usr/bin/lwkturn").exists()
}

pub fn turn(files: Vec<PathBuf>) {
    super::apps::start(Command::new("lwkturn").args(files));
}

/// A phone that was linked at some time.
pub fn has_phone() -> bool {
    std::fs::read_to_string(home().join(".config/kdeconnect/trusted_devices")).is_ok_and(|t| t.contains('['))
}

pub fn to_phone(files: Vec<PathBuf>) {
    super::apps::start(Command::new("lwk").args(["phone", "send"]).args(files));
}

/// Whether the desktop opens a ring for files that are dragged with Ctrl. It does, unless it was switched off.
pub fn ring() -> bool {
    let dir = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    let said = dir.and_then(|d| std::fs::read_to_string(d.join("lwkos/settings.json")).ok()).unwrap_or_default();
    Path::new("/usr/bin/lwkturn").exists() && !said.split_whitespace().collect::<String>().contains("\"ring\":false")
}

pub fn can_send() -> bool {
    Path::new("/usr/libexec/lwk-near").exists()
}

/// To any device in the same Wi-Fi.
pub fn send(files: Vec<PathBuf>) {
    super::apps::start(Command::new("lwkget").arg("send").args(files));
}

/// LwkOS keeps how your files were, every few hours, if the disk can do that.
pub fn has_older(path: &Path) -> bool {
    path.strip_prefix("/home").is_ok_and(|rest| rest.components().nth(1).is_some())
        && !in_bin(path)
        && Path::new("/.snapshots/home").is_dir()
}

/// A folder with the older versions of a file or a folder.
pub fn older(path: &Path) -> Result<PathBuf, String> {
    let said = std::process::Command::new("/usr/libexec/lwk-history").arg("show").arg(path).output().map_err(|e| e.to_string())?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
    if said.status.success() { Ok(PathBuf::from(text(&said.stdout))) } else { Err(text(&said.stderr)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lwk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn addresses_go_there_and_back() {
        for name in ["/home/moon/My file.txt", "/tmp/100% #1?.png", "/tmp/عید.txt"] {
            assert_eq!(from_address(&address(Path::new(name))).unwrap(), Path::new(name));
        }
        assert_eq!(address(Path::new("/a b")), "file:///a%20b");
        assert_eq!(from_address("file://lwkos/etc/hosts").unwrap(), Path::new("/etc/hosts"));
        assert!(from_address("https://example.org").is_none());
        let text = "copy\nfile:///a\nfile:///b%20c";
        assert_eq!(from_addresses(text), [PathBuf::from("/a"), PathBuf::from("/b c")]);
    }

    #[test]
    fn names_follow_the_rules_of_linux() {
        for good in ["report.pdf", "a:b", "what?", "CON", ".hidden"] {
            assert!(validate_name(good).is_ok(), "{good}");
        }
        for bad in ["  ", "a/b", "..", &"x".repeat(256)] {
            assert!(validate_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_trash_gives_back_what_it_got() {
        let dir = temp("trash");
        // Named like the one of a stick, so it is known as a trash.
        let trash = dir.join(format!(".Trash-{}", user()));
        let file = dir.join("50% off.txt");
        for text in ["first", "second"] {
            std::fs::write(&file, text).unwrap();
            recycle_to(std::slice::from_ref(&file), &trash).unwrap();
            assert!(!file.exists());
        }
        let (one, two) = (trash.join("files/50% off.txt"), trash.join("files/50% off.2.txt"));
        assert!(in_bin(&one) && two.exists());
        assert_eq!(came_from(&one).unwrap(), file);
        assert!(recycle_to(std::slice::from_ref(&one), &trash).is_err(), "deleted twice");

        assert_eq!(put_back(&[one]).unwrap(), std::slice::from_ref(&file));
        assert_eq!(put_back(&[two]).unwrap(), [dir.join("50% off (2).txt")]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "first");
        assert_eq!(std::fs::read_dir(trash.join("info")).unwrap().count(), 0);

        recycle_to(&[file], &trash).unwrap();
        delete_permanently(&trash.join("files/50% off.txt")).unwrap();
        assert_eq!(std::fs::read_dir(trash.join("info")).unwrap().count(), 0, "a note is left");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn deleting_a_link_keeps_what_it_points_to() {
        let dir = temp("links");
        std::fs::create_dir(dir.join("real")).unwrap();
        std::fs::write(dir.join("real/a"), "a").unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
        delete_permanently(&dir.join("link")).unwrap();
        assert!(dir.join("real/a").exists() && !dir.join("link").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

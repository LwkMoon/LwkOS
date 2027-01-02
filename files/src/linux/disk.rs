//! What the file list, the drives and opening things need from Linux.

use std::ffi::CString;
use std::fs::{DirEntry, Metadata};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;

use super::{ATTR_HIDDEN, ATTR_LINK, Drive, DriveKind, Facts, KnownFolder, SysMsg};
use crate::glyph;

/// Seconds between 1601 and 1970: times are kept the way Windows counts them.
const EPOCH: i64 = 11_644_473_600;

/// The last write time, in steps of 100 ns since 1601.
pub fn stamp(meta: &Metadata) -> u64 {
    ((meta.mtime() + EPOCH).max(0) as u64) * 10_000_000 + meta.mtime_nsec() as u64 / 100
}

pub fn is_link(meta: &Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// A link counts as what it points to, so a linked folder opens as a folder.
pub fn facts(item: &DirEntry) -> Option<Facts> {
    let own = item.metadata().ok()?;
    let link = is_link(&own);
    let meta = if link { std::fs::metadata(item.path()).unwrap_or(own) } else { own };
    let is_dir = meta.is_dir();
    let hidden = item.file_name().as_bytes().starts_with(b".");
    Some(Facts {
        is_dir,
        size: if is_dir { 0 } else { meta.len() },
        modified: stamp(&meta),
        attrs: if hidden { ATTR_HIDDEN } else { 0 } | if link { ATTR_LINK } else { 0 },
    })
}

/// "2027-01-31  18:05", on the clock of this PC.
pub fn format_time(time: u64) -> String {
    if time == 0 {
        return String::new();
    }
    let seconds: libc::time_t = (time / 10_000_000) as i64 - EPOCH;
    // SAFETY: tm is plain data, and both pointers are valid for the call.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&seconds, &mut tm).is_null() {
            return String::new();
        }
        tm
    };
    let (year, month) = (tm.tm_year + 1900, tm.tm_mon + 1);
    format!("{year:04}-{month:02}-{:02}  {:02}:{:02}", tm.tm_mday, tm.tm_hour, tm.tm_min)
}

/// Now, in the same steps as `stamp`.
pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (since.as_secs() + EPOCH as u64) * 10_000_000 + u64::from(since.subsec_nanos()) / 100
}

/// Folders a search stays out of: they are made up by the system, and endless. Google Drive is
/// only searched when somebody is in it, because every folder of it comes from the internet.
pub fn no_search(dir: &Path) -> bool {
    ["/proc", "/sys", "/dev"].iter().any(|d| dir == Path::new(d)) || (dir.ends_with("Google Drive") && dir.parent() == Some(&home()))
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map_or_else(|| "/".into(), PathBuf::from)
}

// ---------------------------------------------------------------------------
// Drives and known folders

/// How big the disk under a path is, and how much of it is free.
fn room(path: &Path) -> Option<(u64, u64)> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs is plain data, and the path ends with a zero.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut s) == 0)
            .then(|| (s.f_blocks as u64 * s.f_frsize as u64, s.f_bavail as u64 * s.f_frsize as u64))
    }
}

/// One line of `lsblk -P`: NAME="/dev/sda1" LABEL="My stick" ...
fn pairs(line: &str) -> Vec<(&str, String)> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some((key, after)) = rest.split_once("=\"") {
        let Some((value, next)) = after.split_once('"') else { break };
        out.push((key.trim(), unescape(value)));
        rest = next;
    }
    out
}

/// lsblk writes odd letters as \x20.
fn unescape(text: &str) -> String {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&first, next)) = rest.split_first() {
        let hex = next.strip_prefix(b"x").and_then(|h| h.get(..2)).and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()).filter(|_| first == b'\\') {
            Some(byte) => {
                out.push(byte);
                rest = &next[3..];
            }
            None => {
                out.push(first);
                rest = next;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What `lsblk` lists and a person would call a drive. One that is not in use
/// yet has its /dev name as the folder: opening it makes it ready first.
fn from_lsblk(text: &str) -> Vec<Drive> {
    const INSIDE: [&str; 7] =
        ["swap", "squashfs", "crypto_LUKS", "LVM2_member", "linux_raid_member", "zfs_member", "BitLocker"];
    let mut out = Vec::new();
    for line in text.lines() {
        let all = pairs(line);
        let get = |k: &str| all.iter().find(|(key, _)| *key == k).map_or("", |(_, v)| v.as_str());
        let (name, at, kind) = (get("NAME"), get("MOUNTPOINT"), get("FSTYPE"));
        if kind.is_empty() || INSIDE.contains(&kind) || at == "/" || at.starts_with('[') {
            continue;
        }
        if ["/boot", "/run/live", "/usr/lib/live", "/home", "/var", "/nix", "/snap"].iter().any(|own| Path::new(at).starts_with(own)) {
            continue;
        }
        // What lwk-together keeps open for Windows and LwkOS. The one of Windows is in several places at once.
        let shared = at == "/media/Files";
        let of_windows = at.starts_with("/media/Windows") || at.starts_with("/media/.windows");
        let at = if of_windows { "/media/Windows" } else { at };
        let optical = get("TYPE") == "rom";
        let loose = optical || get("HOTPLUG") == "1" || get("RM") == "1";
        let size = get("SIZE").parse().unwrap_or(0);
        // The disk of Windows can be looked into, and nothing on it can be
        // changed. Its small ones for repairs, and disks of other systems that
        // nobody set up, are left alone.
        let windows = !loose && kind == "ntfs" && size > 16_000_000_000;
        if at.is_empty() && !loose && !windows {
            continue;
        }
        let kind = if optical {
            DriveKind::Optical
        } else if loose {
            DriveKind::Removable
        } else {
            DriveKind::Fixed
        };
        let label = match get("LABEL") {
            _ if shared => "Files".to_owned(),
            _ if of_windows => "Windows".to_owned(),
            "" if windows => "Windows (only reading)".to_owned(),
            label if windows => format!("{label} (only reading)"),
            "" if optical => "Disc".to_owned(),
            "" if loose => format!("USB Drive ({})", crate::fsx::format_size(size)),
            "" => "Disk".to_owned(),
            label => label.to_owned(),
        };
        let (total, free) = if at.is_empty() { (0, 0) } else { room(Path::new(at)).unwrap_or((size, 0)) };
        let root = PathBuf::from(if at.is_empty() { name } else { at });
        out.push(Drive { root, letter: '\0', label, kind, total, free, device: name.to_owned() });
    }
    out
}

/// Folders of other computers.
fn from_mounts(text: &str) -> Vec<Drive> {
    let far = |kind: &str| matches!(kind, "cifs" | "smb3" | "nfs" | "nfs4" | "fuse.sshfs" | "fuse.rclone" | "davfs");
    text.lines()
        .filter_map(|line| {
            let mut part = line.split(' ');
            let (_, at, kind) = (part.next()?, part.next()?, part.next()?);
            let root = PathBuf::from(at.replace("\\040", " "));
            let label = root.file_name()?.to_string_lossy().into_owned();
            far(kind).then(|| {
                let (total, free) = room(&root).unwrap_or((0, 0));
                Drive { root, letter: '\0', label, kind: DriveKind::Network, total, free, device: String::new() }
            })
        })
        .collect()
}

pub fn drives() -> Vec<Drive> {
    let (total, free) = room(Path::new("/")).unwrap_or((0, 0));
    let system = Drive {
        root: "/".into(),
        letter: '\0',
        label: system_name(),
        kind: DriveKind::Fixed,
        total,
        free,
        device: String::new(),
    };
    let asked = Command::new("lsblk")
        .args(["-P", "-p", "-b", "-o", "NAME,LABEL,MOUNTPOINT,FSTYPE,RM,HOTPLUG,SIZE,TYPE"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let mut out = vec![system];
    out.extend(asked.map(|a| from_lsblk(&String::from_utf8_lossy(&a.stdout))).unwrap_or_default());
    out.extend(from_mounts(&std::fs::read_to_string("/proc/mounts").unwrap_or_default()));
    out
}

pub fn system_name() -> String {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = text.lines().find_map(|l| l.strip_prefix("NAME=")).unwrap_or("Linux");
    name.trim_matches('"').to_owned()
}

/// If this is the disk of Windows inside the PC. When in doubt it is.
fn only_reading(line: &str) -> bool {
    let mut words = line.split_whitespace();
    words.next() == Some("ntfs") && !words.any(|w| w == "1")
}

/// Makes a stick ready and says where its files are.
pub fn mount(device: &Path) -> Result<PathBuf, String> {
    let name = device.to_string_lossy();
    let asked = Command::new("lsblk").args(["-n", "-d", "-o", "FSTYPE,HOTPLUG,RM", &name]).stdin(Stdio::null()).output();
    let inside = asked.is_ok_and(|a| only_reading(&String::from_utf8_lossy(&a.stdout)));
    let mut how = vec!["mount", "-b", &name];
    if inside {
        how.extend(["-o", "ro"]);
    }
    let out = udisks(&how)?;
    // Mounted /dev/sdb1 at /media/moon/My stick
    let at = out.split_once(" at ").map(|(_, at)| at.trim().trim_end_matches('.'));
    at.map(PathBuf::from).ok_or_else(|| "The drive did not open".to_owned())
}

/// Writes everything that is still waiting and lets go of a stick.
pub fn eject(device: &str) -> Result<(), String> {
    udisks(&["unmount", "-b", device])?;
    // The whole stick, not only this part of it. Some cannot be switched off.
    let whole = Command::new("lsblk").args(["-n", "-p", "-o", "PKNAME", device]).output();
    let whole = whole.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
    if !whole.is_empty() {
        let _ = udisks(&["power-off", "-b", &whole]);
    }
    Ok(())
}

fn udisks(words: &[&str]) -> Result<String, String> {
    let out = Command::new("udisksctl")
        .args(words)
        // Only the disk of Windows may ask for a password.
        .args((!words.contains(&"ro")).then_some("--no-user-interaction"))
        .stdin(Stdio::null())
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("Drives need udisks2 ({e})"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let why = String::from_utf8_lossy(&out.stderr).into_owned();
    Err(match () {
        () if why.contains("busy") => "Something still uses this drive. Close it and try again.".into(),
        () if why.contains("NotAuthorized") => "This drive needs an administrator".into(),
        () => why.rsplit(": ").next().unwrap_or(&why).trim().to_owned(),
    })
}

/// Tells about the drives again whenever one comes, goes or is opened.
pub fn watch_drives(tx: Sender<SysMsg>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let Ok(mounts) = std::fs::File::open("/proc/self/mountinfo") else { return };
        // SAFETY: a plain call, and the list of files below is valid.
        let notes = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
        let wanted = libc::IN_CREATE | libc::IN_DELETE;
        // SAFETY: the path ends with a zero.
        unsafe { libc::inotify_add_watch(notes, c"/dev".as_ptr(), wanted) };
        loop {
            let mut wait = [
                libc::pollfd { fd: mounts.as_raw_fd(), events: libc::POLLPRI, revents: 0 },
                libc::pollfd { fd: notes, events: libc::POLLIN, revents: 0 },
            ];
            // SAFETY: two entries, as said.
            if unsafe { libc::poll(wait.as_mut_ptr(), if notes < 0 { 1 } else { 2 }, -1) } < 0 {
                std::thread::sleep(Duration::from_secs(5));
            }
            // A new stick comes in several pieces, and its name a moment later.
            std::thread::sleep(Duration::from_millis(900));
            let mut read = [0u8; 4096];
            // SAFETY: reads at most what fits.
            while unsafe { libc::read(notes, read.as_mut_ptr().cast(), read.len()) } > 0 {}
            if tx.send(SysMsg::Drives(drives())).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
}

/// The folder for downloads and the others, under the name it has here.
fn user_folder(list: &str, key: &str, usual: &str) -> PathBuf {
    let line = list.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='));
    match line.map(|v| v.trim().trim_matches('"')) {
        Some(v) => v.strip_prefix("$HOME").map_or_else(|| PathBuf::from(v), |rest| home().join(rest.trim_start_matches('/'))),
        None => home().join(usual),
    }
}

pub fn known_folders() -> Vec<KnownFolder> {
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map_or_else(|| home().join(".config"), PathBuf::from);
    let list = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let mut out = vec![KnownFolder { name: "Home", path: home(), glyph: glyph::HOME }];
    for (name, key, glyph) in [
        ("Desktop", "XDG_DESKTOP_DIR", glyph::DESKTOP),
        ("Downloads", "XDG_DOWNLOAD_DIR", glyph::DOWNLOAD),
        ("Documents", "XDG_DOCUMENTS_DIR", glyph::DOCUMENT),
        ("Pictures", "XDG_PICTURES_DIR", glyph::PICTURE),
        ("Music", "XDG_MUSIC_DIR", glyph::MUSIC),
        ("Videos", "XDG_VIDEOS_DIR", glyph::VIDEO),
    ] {
        let path = user_folder(&list, key, name);
        // Turned off ones point at home itself. The usual ones are made.
        if path == home() || (name == "Desktop" && !path.is_dir()) {
            continue;
        }
        let _ = std::fs::create_dir_all(&path);
        out.push(KnownFolder { name, path, glyph });
    }
    out
}

// ---------------------------------------------------------------------------
// Opening

/// Opens a terminal in a folder.
pub fn open_terminal(dir: &Path) {
    crate::apps::start(Command::new("foot").arg("--working-directory").arg(dir));
}

// ---------------------------------------------------------------------------
// Copying

/// Copies one file with its times and rights. `step` hears how far it is and
/// says whether to go on.
pub fn copy_file(src: &Path, dst: &Path, step: &mut dyn FnMut(u64) -> bool) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind, Write};
    let meta = std::fs::symlink_metadata(src)?;
    if is_link(&meta) {
        if std::fs::symlink_metadata(dst).is_ok() {
            std::fs::remove_file(dst)?;
        }
        return std::os::unix::fs::symlink(std::fs::read_link(src)?, dst);
    }
    if !meta.is_file() {
        return Err(Error::new(ErrorKind::Unsupported, "this is not a file with something in it"));
    }
    let mut from = std::fs::File::open(src)?;
    // Written under another name first: a copy that stops halfway never looks
    // like a whole file, and never ruins the one it was going to replace.
    let name = dst.file_name().unwrap_or_default().to_string_lossy();
    let half = dst.with_file_name(format!(".{}.lwk-part", name.chars().take(60).collect::<String>()));
    let mut to = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&half)?;
    let result = (|| {
        let big = meta.len() > 128 << 20;
        let mut buffer = vec![0u8; 1 << 20];
        let (mut done, mut safe) = (0u64, 0u64);
        loop {
            let n = match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            to.write_all(&buffer[..n])?;
            done += n as u64;
            // Big files are really written as it goes, and not kept in the
            // memory: the speed on the screen is then the true one.
            if big && done - safe >= 64 << 20 {
                to.sync_data()?;
                // SAFETY: plain calls on open files.
                unsafe {
                    libc::posix_fadvise(to.as_raw_fd(), 0, done as i64, libc::POSIX_FADV_DONTNEED);
                    libc::posix_fadvise(from.as_raw_fd(), 0, done as i64, libc::POSIX_FADV_DONTNEED);
                }
                safe = done;
            }
            if !step(done) {
                return Err(Error::new(ErrorKind::Interrupted, "cancelled"));
            }
        }
        // FAT sticks know no rights, so this may fail.
        let _ = to.set_permissions(meta.permissions());
        let times = std::fs::FileTimes::new().set_modified(meta.modified()?);
        let _ = to.set_times(times);
        std::fs::rename(&half, dst)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&half);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_can_be_read_and_not_changed() {
        let line = |name: &str, label: &str, size: &str| {
            format!("NAME=\"{name}\" LABEL=\"{label}\" MOUNTPOINT=\"\" FSTYPE=\"ntfs\" RM=\"0\" HOTPLUG=\"0\" SIZE=\"{size}\" TYPE=\"part\"\n")
        };
        let found = from_lsblk(&(line("/dev/sda3", "", "210000000000") + &line("/dev/sda4", "Recovery", "600000000") + &line("/dev/sdb1", "Games", "500000000000")));
        let names: Vec<&str> = found.iter().map(|d| d.label.as_str()).collect();
        assert_eq!(names, ["Windows (only reading)", "Games (only reading)"]);
        assert!(only_reading("ntfs 0 0\n") && !only_reading("ntfs 1 0\n") && !only_reading("ntfs 0 1") && !only_reading("ext4 0 0"));
    }

    #[test]
    fn drives_are_what_a_person_would_call_one() {
        let text = concat!(
            "NAME=\"/dev/nvme0n1\" LABEL=\"\" MOUNTPOINT=\"\" FSTYPE=\"\" RM=\"0\" HOTPLUG=\"0\" SIZE=\"512110190592\" TYPE=\"disk\"\n",
            "NAME=\"/dev/nvme0n1p1\" LABEL=\"\" MOUNTPOINT=\"/boot/efi\" FSTYPE=\"vfat\" RM=\"0\" HOTPLUG=\"0\" SIZE=\"104857600\" TYPE=\"part\"\n",
            "NAME=\"/dev/nvme0n1p3\" LABEL=\"Windows\" MOUNTPOINT=\"\" FSTYPE=\"ntfs\" RM=\"0\" HOTPLUG=\"0\" SIZE=\"511000000000\" TYPE=\"part\"\n",
            "NAME=\"/dev/sdb1\" LABEL=\"My\\x20stick\" MOUNTPOINT=\"\" FSTYPE=\"exfat\" RM=\"1\" HOTPLUG=\"1\" SIZE=\"30784094208\" TYPE=\"part\"\n",
            "NAME=\"/dev/sdc1\" LABEL=\"\" MOUNTPOINT=\"/run/live/medium\" FSTYPE=\"iso9660\" RM=\"1\" HOTPLUG=\"1\" SIZE=\"3078409420\" TYPE=\"part\"\n",
            "NAME=\"/dev/zram0\" LABEL=\"zram0\" MOUNTPOINT=\"[SWAP]\" FSTYPE=\"swap\" RM=\"0\" HOTPLUG=\"0\" SIZE=\"1503238553\" TYPE=\"disk\"\n",
        );
        let found = from_lsblk(text);
        assert_eq!(found.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(), ["Windows (only reading)", "My stick"]);
        assert_eq!(found[1].root, Path::new("/dev/sdb1"));
        assert!(found[0].kind == DriveKind::Fixed && found[1].kind == DriveKind::Removable);
        // What both systems share. Windows is open in three places, and lsblk says any of them.
        let open = |at: &str| format!("NAME=\"/dev/sda3\" LABEL=\"New Volume\" MOUNTPOINT=\"{at}\" FSTYPE=\"ntfs\" RM=\"0\" HOTPLUG=\"0\" SIZE=\"210000000000\" TYPE=\"part\"\n");
        let found = from_lsblk(&(open("/media/.windows/c") + &open("/media/Windows/Users") + &open("/media/Files")));
        assert_eq!(found.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(), ["Windows", "Windows", "Files"]);
        assert!(found[0].root == Path::new("/media/Windows") && found[1].root == found[0].root && found[2].root == Path::new("/media/Files"));
    }

    #[test]
    fn folders_of_other_computers_are_drives_too() {
        let found = from_mounts("//nas/films /mnt/My\\040films cifs rw 0 0\ntmpfs /tmp tmpfs rw 0 0\n");
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].root.as_path(), found[0].label.as_str()), (Path::new("/mnt/My films"), "My films"));
    }

    #[test]
    fn folders_have_the_names_of_this_pc() {
        let list = "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Laden\"\nXDG_MUSIC_DIR=\"/data/music\"\n";
        assert_eq!(user_folder(list, "XDG_DOWNLOAD_DIR", "Downloads"), home().join("Laden"));
        assert_eq!(user_folder(list, "XDG_MUSIC_DIR", "Music"), Path::new("/data/music"));
        assert_eq!(user_folder(list, "XDG_VIDEOS_DIR", "Videos"), home().join("Videos"));
    }

    #[test]
    fn a_copy_keeps_time_and_rights_and_never_leaves_half_a_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("lwk-disk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("run.sh"), dir.join("copy.sh"));
        std::fs::write(&a, vec![7u8; 3 << 20]).unwrap();
        std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o755)).unwrap();
        let old = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(&a).unwrap().set_modified(old).unwrap();
        copy_file(&a, &b, &mut |_| true).unwrap();
        let m = std::fs::metadata(&b).unwrap();
        assert_eq!((m.len(), m.permissions().mode() & 0o777, m.modified().unwrap()), (3 << 20, 0o755, old));
        assert_eq!(stamp(&m) / 10_000_000, 1_000_000_000 + EPOCH as u64);

        std::fs::write(&b, "the old one").unwrap();
        assert!(copy_file(&a, &b, &mut |done| done < 2 << 20).is_err());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "the old one");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "half a file is left");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

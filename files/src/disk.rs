//! Drives, known folders, times and opening files on Windows. The Linux half
//! is in linux/disk.rs.

use std::ffi::OsStr;
use std::fs::{DirEntry, Metadata};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use eframe::egui;

use super::{ATTR_LINK, Drive, DriveKind, Facts, KnownFolder, SysMsg};

pub fn stamp(meta: &Metadata) -> u64 {
    meta.last_write_time()
}

pub fn is_link(meta: &Metadata) -> bool {
    meta.file_attributes() & ATTR_LINK != 0
}

pub fn facts(item: &DirEntry) -> Option<Facts> {
    let meta = item.metadata().ok()?;
    let is_dir = meta.is_dir();
    Some(Facts {
        is_dir,
        size: if is_dir { 0 } else { meta.file_size() },
        modified: meta.last_write_time(),
        attrs: meta.file_attributes(),
    })
}

pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (since.as_secs() + 11_644_473_600) * 10_000_000
}

/// Folders a search stays out of.
pub fn no_search(_dir: &Path) -> bool {
    false
}

// Drives have a letter as soon as they are there, and Windows tells when it
// should look again.
pub fn watch_drives(_tx: Sender<SysMsg>, _ctx: egui::Context) {}

pub fn mount(_device: &Path) -> Result<PathBuf, String> {
    Err("This drive cannot be opened".into())
}

pub fn eject(_device: &str) -> Result<(), String> {
    Err("This drive cannot be ejected".into())
}

pub fn format_time(filetime: u64) -> String {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    if filetime == 0 {
        return String::new();
    }
    let ft = FILETIME { dwLowDateTime: filetime as u32, dwHighDateTime: (filetime >> 32) as u32 };
    // SAFETY: plain value structs passed by pointer to Win32 time conversion.
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&ft, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0
        {
            return String::new();
        }
        format!(
            "{:04}-{:02}-{:02}  {:02}:{:02}",
            local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute
        )
    }
}

pub fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

pub fn drives() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };
    let mut out = Vec::new();
    // SAFETY: buffers are sized correctly and strings are null terminated.
    unsafe {
        let mask = GetLogicalDrives();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{letter}:\\");
            let wroot = wide(OsStr::new(&root));
            let kind = match GetDriveTypeW(wroot.as_ptr()) {
                2 => DriveKind::Removable,
                3 | 6 => DriveKind::Fixed,
                4 => DriveKind::Network,
                5 => DriveKind::Optical,
                _ => DriveKind::Other,
            };
            let mut label_buf = [0u16; 261];
            let has_media = GetVolumeInformationW(
                wroot.as_ptr(),
                label_buf.as_mut_ptr(),
                label_buf.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            ) != 0;
            if !has_media && kind != DriveKind::Fixed && kind != DriveKind::Network {
                continue; // empty card reader or DVD drive
            }
            let len = label_buf.iter().position(|&c| c == 0).unwrap_or(0);
            let mut label = String::from_utf16_lossy(&label_buf[..len]);
            if label.is_empty() {
                label = match kind {
                    DriveKind::Fixed => "Local Disk",
                    DriveKind::Removable => "USB Drive",
                    DriveKind::Network => "Network Drive",
                    DriveKind::Optical => "CD Drive",
                    DriveKind::Other => "Drive",
                }
                .to_owned();
            }
            let (mut free, mut total) = (0u64, 0u64);
            GetDiskFreeSpaceExW(wroot.as_ptr(), &mut free, &mut total, std::ptr::null_mut());
            out.push(Drive { root: PathBuf::from(root), letter, label, kind, total, free, device: String::new() });
        }
    }
    out
}

pub fn known_folders() -> Vec<KnownFolder> {
    use crate::glyph;
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
        FOLDERID_Profile, FOLDERID_Videos,
    };
    let list = [
        ("Home", &FOLDERID_Profile, glyph::HOME),
        ("Desktop", &FOLDERID_Desktop, glyph::DESKTOP),
        ("Downloads", &FOLDERID_Downloads, glyph::DOWNLOAD),
        ("Documents", &FOLDERID_Documents, glyph::DOCUMENT),
        ("Pictures", &FOLDERID_Pictures, glyph::PICTURE),
        ("Music", &FOLDERID_Music, glyph::MUSIC),
        ("Videos", &FOLDERID_Videos, glyph::VIDEO),
    ];
    list.into_iter()
        .filter_map(|(name, id, glyph)| known_folder_path(id).map(|path| KnownFolder { name, path, glyph }))
        .collect()
}

fn known_folder_path(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;
    // SAFETY: SHGetKnownFolderPath allocates the string, we free it after copying.
    unsafe {
        let mut p: *mut u16 = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p);
        if hr < 0 || p.is_null() {
            return None;
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        let s = std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, len));
        CoTaskMemFree(p as _);
        Some(PathBuf::from(s))
    }
}

// ---------------------------------------------------------------------------
// Shell actions. These can block for a moment, so they run on a thread.

fn with_com(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize};
        // SAFETY: COM is initialized and released on this thread only.
        unsafe {
            CoInitializeEx(std::ptr::null(), 0x2 | 0x4); // apartment threaded, no OLE1 DDE
        }
        f();
        unsafe { CoUninitialize() };
    });
}

/// Opens a file with its default app (or runs a verb such as "openas").
pub fn shell_open(path: &Path, verb: Option<&'static str>) {
    let path = path.to_path_buf();
    with_com(move || {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let file = wide(path.as_os_str());
        let verb_w = verb.map(|v| wide(OsStr::new(v)));
        let dir = path.parent().map(|d| wide(d.as_os_str()));
        // SAFETY: all strings live until the call returns.
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
                file.as_ptr(),
                std::ptr::null(),
                dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
                SW_SHOWNORMAL,
            );
        }
    });
}

/// Shows the Windows properties dialog for a file or folder.
pub fn shell_properties(path: &Path) {
    let path = path.to_path_buf();
    with_com(move || {
        use windows_sys::Win32::UI::Shell::{SHELLEXECUTEINFOW, ShellExecuteExW};
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;
        let file = wide(path.as_os_str());
        let verb = wide(OsStr::new("properties"));
        // SAFETY: the struct is zero initialized and the strings outlive the call.
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = 0x0000_000C; // SEE_MASK_INVOKEIDLIST
            info.lpVerb = verb.as_ptr();
            info.lpFile = file.as_ptr();
            info.nShow = SW_SHOW;
            ShellExecuteExW(&mut info);
        }
    });
}

/// Opens Windows Terminal (or PowerShell if it is missing) in a folder.
pub fn open_terminal(dir: &Path) {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NEW_CONSOLE: u32 = 0x10;
    let ok = Command::new("wt.exe").arg("-d").arg(dir).spawn().is_ok();
    if !ok {
        let _ = Command::new("powershell.exe")
            .arg("-NoExit")
            .current_dir(dir)
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn();
    }
}

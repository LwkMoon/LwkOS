//! Windows integration: the file clipboard (works both ways with Explorer and
//! every other app), the Recycle Bin, and safe new names.

use std::ffi::OsStr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Shell::DragQueryFileW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

use crate::fsx::wide;
pub use crate::names::*;

/// What the place for deleted things is called here.
pub const BIN: &str = "Recycle Bin";

// The Recycle Bin opens in Windows Explorer, which also puts things back. The
// Linux half has a trash of its own, and these are the questions about it.

pub fn bin_folder() -> PathBuf {
    PathBuf::new()
}

pub fn bins(_roots: &[PathBuf]) -> Vec<PathBuf> {
    Vec::new()
}

pub fn is_bin(_dir: &Path) -> bool {
    false
}

pub fn in_bin(_path: &Path) -> bool {
    false
}

pub fn put_back(_paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    Err("Windows Explorer does that".into())
}

/// A better name than that of the folder.
pub fn place_name(_dir: &Path) -> Option<String> {
    None
}

/// These are only in LwkOS.
pub fn can_turn() -> bool {
    false
}

pub fn turn(_files: Vec<PathBuf>) {}

pub fn has_phone() -> bool {
    false
}

pub fn to_phone(_files: Vec<PathBuf>) {}

pub fn ring() -> bool {
    false
}

pub fn can_send() -> bool {
    false
}

pub fn send(_files: Vec<PathBuf>) {}

/// Windows has its own way for this.
pub fn has_older(_path: &Path) -> bool {
    false
}

pub fn older(_path: &Path) -> Result<PathBuf, String> {
    Err("Windows Explorer does that".into())
}

/// Names that differ only in big and small letters are one file here.
pub fn same_file(_a: &Path, _b: &Path) -> bool {
    true
}

const CF_HDROP: u32 = 15;
const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_MOVE: u32 = 2;
const DROPEFFECT_LINK: u32 = 4;

fn drop_effect_format() -> u32 {
    // SAFETY: constant null terminated string.
    unsafe { RegisterClipboardFormatW(wide(OsStr::new("Preferred DropEffect")).as_ptr()) }
}

fn open_clipboard() -> bool {
    // Retry briefly: another app may be holding the clipboard for a moment.
    for _ in 0..10 {
        // SAFETY: plain Win32 call; the window is ours or null.
        if unsafe { OpenClipboard(GetActiveWindow()) } != 0 {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    false
}

/// Puts files on the clipboard the same way Explorer does, so pasting works
/// in Explorer, chat apps, editors and back in LwkExplorer.
pub fn set_files(paths: &[PathBuf], cut: bool) -> bool {
    if paths.is_empty() || !open_clipboard() {
        return false;
    }
    let mut list: Vec<u16> = Vec::new();
    for p in paths {
        list.extend(p.as_os_str().encode_wide());
        list.push(0);
    }
    list.push(0);
    const HEADER: usize = 20; // DROPFILES
    // SAFETY: we own the clipboard between Open and Close; the memory blocks are
    // sized for what we write and ownership passes to the system on success.
    unsafe {
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, HEADER + list.len() * 2);
        if h.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(h) as *mut u8;
        std::ptr::write_bytes(ptr, 0, HEADER);
        *(ptr as *mut u32) = HEADER as u32; // pFiles
        *(ptr.add(16) as *mut i32) = 1; // fWide
        std::ptr::copy_nonoverlapping(list.as_ptr() as *const u8, ptr.add(HEADER), list.len() * 2);
        GlobalUnlock(h);
        SetClipboardData(CF_HDROP, h);

        let h2 = GlobalAlloc(GMEM_MOVEABLE, 4);
        if !h2.is_null() {
            *(GlobalLock(h2) as *mut u32) = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK };
            GlobalUnlock(h2);
            SetClipboardData(drop_effect_format(), h2);
        }
        CloseClipboard();
    }
    true
}

/// Files on the clipboard, and whether they were cut (move) or copied.
pub fn get_files() -> Option<(Vec<PathBuf>, bool)> {
    // SAFETY: clipboard handles are only used between Open and Close.
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP) == 0 || !open_clipboard() {
            return None;
        }
        let h = GetClipboardData(CF_HDROP);
        let mut out = Vec::new();
        if !h.is_null() {
            let count = DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0);
            for i in 0..count {
                let len = DragQueryFileW(h, i, std::ptr::null_mut(), 0) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(h, i, buf.as_mut_ptr(), buf.len() as u32);
                out.push(PathBuf::from(std::ffi::OsString::from_wide(&buf[..len])));
            }
        }
        let mut cut = false;
        let he = GetClipboardData(drop_effect_format());
        if !he.is_null() {
            let p = GlobalLock(he) as *const u32;
            if !p.is_null() {
                cut = *p & DROPEFFECT_MOVE != 0 && *p & DROPEFFECT_COPY == 0;
                GlobalUnlock(he);
            }
        }
        CloseClipboard();
        if out.is_empty() { None } else { Some((out, cut)) }
    }
}

pub fn has_files() -> bool {
    // SAFETY: plain query.
    unsafe { IsClipboardFormatAvailable(CF_HDROP) != 0 }
}

/// Changes whenever anything (any app) changes the clipboard.
pub fn sequence() -> u32 {
    // SAFETY: plain query.
    unsafe { GetClipboardSequenceNumber() }
}

/// Clears the clipboard if it still holds what we put there.
pub fn clear_if(seq: u32) {
    if sequence() == seq && open_clipboard() {
        // SAFETY: clipboard is open.
        unsafe {
            EmptyClipboard();
            CloseClipboard();
        }
    }
}

static PASTE_PRESSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// egui only forwards Ctrl+V when the clipboard holds text, so a paste of
/// files would be lost. This hook sees every key message of the UI thread (and
/// nothing outside this app) and remembers when Ctrl+V was pressed.
pub fn install_paste_hook() {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_KEYBOARD};
    // SAFETY: thread-local hook on the calling (UI) thread; the callback only
    // reads key state and sets an atomic flag.
    unsafe {
        SetWindowsHookExW(WH_KEYBOARD, Some(paste_hook), std::ptr::null_mut(), GetCurrentThreadId());
    }
}

unsafe extern "system" fn paste_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::CallNextHookEx;
    const VK_V: usize = 0x56;
    const VK_CONTROL: i32 = 0x11;
    const VK_SHIFT: i32 = 0x10;
    const VK_MENU: i32 = 0x12;
    // lparam bit 31: key up; bit 30: already down (auto-repeat).
    let down_edge = (lparam as u32) & 0xC000_0000 == 0;
    // SAFETY: plain key state queries inside a hook callback.
    unsafe {
        if code >= 0
            && wparam == VK_V
            && down_edge
            && GetKeyState(VK_CONTROL) < 0
            && GetKeyState(VK_SHIFT) >= 0
            && GetKeyState(VK_MENU) >= 0
        {
            PASTE_PRESSED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }
}

/// True once per Ctrl+V press.
pub fn take_paste_press() -> bool {
    PASTE_PRESSED.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Sends files and folders to the Recycle Bin. Blocks, so call it off the UI
/// thread.
pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{SHFILEOPSTRUCTW, SHFileOperationW};
    if paths.is_empty() {
        return Ok(());
    }
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.as_os_str().encode_wide());
        from.push(0);
    }
    from.push(0);
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x4;
    const FOF_NOCONFIRMATION: u16 = 0x10;
    const FOF_ALLOWUNDO: u16 = 0x40;
    const FOF_NOERRORUI: u16 = 0x400;
    const FOF_WANTNUKEWARNING: u16 = 0x4000;
    // SAFETY: zeroed struct with valid, double null terminated source list.
    unsafe {
        let mut op: SHFILEOPSTRUCTW = std::mem::zeroed();
        op.wFunc = FO_DELETE;
        op.pFrom = from.as_ptr();
        op.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING;
        let r = SHFileOperationW(&mut op);
        if r != 0 {
            return Err(format!("Windows could not delete some items (code {r:#x})"));
        }
        if op.fAnyOperationsAborted != 0 {
            return Err("Delete was cancelled".to_owned());
        }
    }
    Ok(())
}

/// Checks a name typed by the user.
pub fn validate_name(name: &str) -> Result<(), &'static str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("A name can't be empty");
    }
    if trimmed.chars().any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) < 32) {
        return Err("A name can't contain \\ / : * ? \" < > |");
    }
    if trimmed.ends_with('.') {
        return Err("A name can't end with a dot");
    }
    let upper = trimmed.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
        "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&upper.as_str()) {
        return Err("That name is reserved by Windows");
    }
    Ok(())
}

/// True when both paths are on the same drive, so a move is just a rename.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    use std::path::Component;
    let prefix = |p: &Path| match p.components().next() {
        Some(Component::Prefix(pre)) => Some(pre.as_os_str().to_string_lossy().to_ascii_lowercase()),
        _ => None,
    };
    match (prefix(a), prefix(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked_like_windows_does() {
        assert!(validate_name("report.pdf").is_ok());
        assert!(validate_name("  ").is_err());
        assert!(validate_name("a:b").is_err());
        assert!(validate_name("what?").is_err());
        assert!(validate_name("dots.").is_err());
        assert!(validate_name("CON").is_err());
        assert!(validate_name("con.txt").is_err());
        assert!(validate_name("Console.txt").is_ok());
    }

    #[test]
    fn same_drive_detection() {
        assert!(same_volume(Path::new(r"C:\a\b"), Path::new(r"c:\x")));
        assert!(!same_volume(Path::new(r"C:\a"), Path::new(r"D:\a")));
    }
}

/// Opens Windows Explorer with the item selected, for anything we don't do yet.
pub fn show_in_explorer(path: &Path) {
    let mut arg = std::ffi::OsString::from("/select,\"");
    arg.push(path.as_os_str());
    arg.push("\"");
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(arg).spawn();
}

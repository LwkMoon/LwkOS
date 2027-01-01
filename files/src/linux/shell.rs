//! Small pictures of photos, videos and PDFs, and the few things the window
//! asks its desktop for.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime};

use eframe::egui;

#[derive(Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub enum TaskbarState {
    None,
    Progress(u64, u64),
    Paused(u64, u64),
    Busy,
}

/// The dock shows no progress yet.
pub fn set_taskbar(_state: TaskbarState) {}

/// The dock finds the icon by the name of the window.
pub fn apply_window_icon() -> bool {
    true
}

/// Shortcuts of Windows lead nowhere here.
pub fn resolve_shortcut(_lnk: &Path) -> Option<PathBuf> {
    None
}

#[allow(dead_code)]
pub enum MenuRequest {
    Items(Vec<PathBuf>),
    Background(PathBuf),
}

/// There is only one menu here, and it has everything.
pub fn show_menu(_req: MenuRequest, _extended: bool) {}

#[allow(dead_code)]
pub enum DragOut {
    Copied,
    Moved,
    Cancelled,
}

/// Starts it and returns at once: the desktop does the rest.
pub fn drag_out(paths: &[PathBuf]) -> DragOut {
    crate::dnd::drag_out(paths);
    DragOut::Cancelled
}

// ---------------------------------------------------------------------------
// Thumbnails

pub struct Thumb {
    pub path: PathBuf,
    pub size: i32,
    pub image: Option<egui::ColorImage>,
}

/// Newest requests first, on two threads, so a slow video does not hold up
/// the photos.
pub fn spawn_thumbnailer(ctx: egui::Context) -> (Sender<(PathBuf, i32)>, Receiver<Thumb>) {
    let (ask, asked) = channel::<(PathBuf, i32)>();
    let (give, given) = channel();
    std::thread::Builder::new()
        .name("lwk-thumbs".into())
        .spawn(move || {
            std::thread::spawn(tidy_cache);
            let slow = worker(ctx.clone(), give.clone());
            let quick = worker(ctx, give);
            for (path, size) in asked {
                let _ = if is_picture(&path) { quick.send((path, size)) } else { slow.send((path, size)) };
            }
        })
        .expect("spawn thumbnail thread");
    (ask, given)
}

fn worker(ctx: egui::Context, give: Sender<Thumb>) -> Sender<(PathBuf, i32)> {
    let (ask, asked) = channel::<(PathBuf, i32)>();
    std::thread::spawn(move || {
        let mut stack: Vec<(PathBuf, i32)> = Vec::new();
        loop {
            if stack.is_empty() {
                match asked.recv() {
                    Ok(one) => stack.push(one),
                    Err(_) => return,
                }
            }
            stack.extend(asked.try_iter());
            // Only the newest few hundred: the others were scrolled away.
            if stack.len() > 300 {
                stack.drain(..stack.len() - 300);
            }
            let Some((path, size)) = stack.pop() else { continue };
            let image = thumbnail(&path, size);
            if give.send(Thumb { path, size, image }).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    ask
}

fn ext(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn is_picture(path: &Path) -> bool {
    matches!(ext(path).as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "ico")
}

fn cache() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty());
    base.map_or_else(|| crate::fsx::home().join(".cache"), PathBuf::from).join("lwkexplorer")
}

/// Small pictures nobody looked at for a month are thrown away.
fn tidy_cache() {
    let old = SystemTime::now() - Duration::from_secs(30 * 24 * 3600);
    for file in std::fs::read_dir(cache()).into_iter().flatten().flatten() {
        let seen = file.metadata().and_then(|m| m.accessed().or_else(|_| m.modified()));
        if seen.is_ok_and(|t| t < old) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// A new name whenever the file changes.
fn kept(path: &Path, size: i32) -> Option<PathBuf> {
    let meta = std::fs::metadata(path).ok()?;
    let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
    let all = format!("{}\0{}\0{}", path.display(), crate::fsx::stamp(&meta), meta.len());
    for b in all.bytes() {
        sum = (sum ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    Some(cache().join(format!("{sum:016x}-{size}.png")))
}

fn thumbnail(path: &Path, size: i32) -> Option<egui::ColorImage> {
    let kept = kept(path, size)?;
    if let Ok(image) = image::open(&kept) {
        return Some(to_egui(image));
    }
    std::fs::create_dir_all(cache()).ok()?;
    let side = size.max(16) as u32;
    let image = if is_picture(path) {
        // Small ones are as quick as the cache.
        let small = std::fs::metadata(path).is_ok_and(|m| m.len() < 60 << 10);
        let image = open_upright(path)?;
        let image = if image.width() > side || image.height() > side { image.thumbnail(side, side) } else { image };
        if !small {
            let _ = image.save(&kept);
        }
        image
    } else {
        made_by_others(path, side, &kept)?;
        image::open(&kept).ok()?
    };
    Some(to_egui(image))
}

/// Photos from phones say which side is up.
pub fn open_upright(path: &Path) -> Option<image::DynamicImage> {
    use image::ImageDecoder;
    let mut decoder = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let up = decoder.orientation().ok();
    let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(up) = up {
        image.apply_orientation(up);
    }
    Some(image)
}

fn made_by_others(path: &Path, side: u32, to: &Path) -> Option<()> {
    // Written beside it first, so a half one is never shown.
    let half = to.with_extension(format!("{}.half.png", std::process::id()));
    let side = side.to_string();
    let mut ask = Command::new("timeout");
    match ext(path).as_str() {
        "pdf" => {
            // It adds the .png itself.
            ask.args(["12", "pdftoppm", "-png", "-singlefile", "-scale-to", &side]).arg(path).arg(half.with_extension(""));
        }
        "svg" => {
            ask.args(["12", "rsvg-convert", "--keep-aspect-ratio", "-w", &side, "-h", &side, "-o"]).arg(&half).arg(path);
        }
        _ => {
            ask.args(["12", "ffmpegthumbnailer", "-c", "png", "-s", &side, "-i"]).arg(path).arg("-o").arg(&half);
        }
    }
    let fine = ask.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let moved = fine && std::fs::rename(&half, to).is_ok();
    if !moved {
        let _ = std::fs::remove_file(&half);
    }
    moved.then_some(())
}

pub fn to_egui(image: image::DynamicImage) -> egui::ColorImage {
    let rgba = image.to_rgba8();
    egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_pictures_are_made_and_changed_files_get_new_ones() {
        let file = std::env::temp_dir().join(format!("lwk-thumb-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(400, 200, image::Rgba([233, 162, 61, 255])).save(&file).unwrap();
        let small = thumbnail(&file, 96).expect("a small picture");
        assert_eq!(small.resolution(), [96, 48]);
        let before = kept(&file, 96).unwrap();
        image::RgbaImage::from_pixel(10, 10, image::Rgba([0, 0, 0, 255])).save(&file).unwrap();
        assert_ne!(before, kept(&file, 96).unwrap());
        std::fs::remove_file(&file).unwrap();
        assert!(thumbnail(&file, 96).is_none());
    }
}

//! Screenshots: KWin takes the picture, this keeps it.

use crate::icons;
use image::{RgbImage, imageops};
use std::collections::HashMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tiny_skia::{IntSize, Pixmap};
use zbus::Message;
use zbus::blocking::Connection;
use zbus::zvariant::{Fd, OwnedValue, Value};

const KWIN: &str = "org.kde.KWin";
const NAME: &str = "org.kde.KWin.ScreenShot2";
const PATH: &str = "/org/kde/KWin/ScreenShot2";

/// The screen at one moment.
pub struct Seen {
    pub picture: Pixmap,
    /// The desktop that was on it.
    pub desk: String,
    /// What KWin calls this screen.
    pub output: String,
}

/// KWin only does this for programs whose desktop file asks for it.
pub fn screen() -> Result<Seen, Box<dyn Error>> {
    let bus = Connection::session()?;
    let options = HashMap::from([("native-resolution", Value::from(true))]);
    let picture = taken(|pipe| bus.call_method(Some(NAME), PATH, Some(NAME), "CaptureActiveScreen", &(options, pipe)))?;
    let name = bus.call_method(Some(KWIN), "/KWin", Some("org.kde.KWin"), "activeOutputName", &());
    let output = name.ok().and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
    Ok(Seen { picture, desk: desk(&bus).unwrap_or_default(), output })
}

/// A window with its frame, small enough for the left edge.
pub fn window(uuid: &str) -> Result<Pixmap, Box<dyn Error>> {
    let bus = Connection::session()?;
    let options = HashMap::from([("include-decoration", Value::from(true)), ("include-shadow", Value::from(false))]);
    let picture = taken(|pipe| bus.call_method(Some(NAME), PATH, Some(NAME), "CaptureWindow", &(uuid, options, pipe)))?;
    let flat = picture.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let image = RgbImage::from_raw(picture.width(), picture.height(), flat).ok_or("no picture")?;
    // Twice as large as it is shown, for sharp screens.
    let scale = (260.0 / picture.width() as f32).min(164.0 / picture.height() as f32).min(1.0);
    let side = |side: u32| ((side as f32 * scale) as u32).max(1);
    let small = imageops::thumbnail(&image, side(picture.width()), side(picture.height()));
    icons::premultiplied(&small.into()).ok_or_else(|| "no small picture".into())
}

/// Hands KWin a pipe and reads the picture out of it.
fn taken(ask: impl FnOnce(Fd<'_>) -> zbus::Result<Message>) -> Result<Pixmap, Box<dyn Error>> {
    let (mut ours, theirs) = UnixStream::pair()?;
    ours.set_read_timeout(Some(Duration::from_secs(5)))?;
    let answer = ask(Fd::from(theirs.as_fd()))?;
    // KWin has its own copy. With this one open, the picture would never end.
    drop(theirs);
    let facts: HashMap<String, OwnedValue> = answer.body().deserialize()?;
    let number = |name: &str| match facts.get(name).map(|v| &**v) {
        Some(Value::U32(n)) => Ok(*n as usize),
        _ => Err(format!("KWin did not tell the {name}")),
    };
    let (width, height, stride) = (number("width")?, number("height")?, number("stride")?);
    if width == 0 || height == 0 || stride < width * 4 || stride.saturating_mul(height) > 1 << 29 {
        return Err("a picture of a strange size".into());
    }
    let mut data = vec![0; stride * height];
    ours.read_exact(&mut data)?;
    Ok(turned(&data, number("format")?, width, height, stride).ok_or("an unknown kind of picture")?)
}

fn desk(bus: &Connection) -> Option<String> {
    let what = ("org.kde.KWin.VirtualDesktopManager", "current");
    let answer = bus.call_method(Some(KWIN), "/VirtualDesktopManager", Some("org.freedesktop.DBus.Properties"), "Get", &what).ok()?;
    let value: OwnedValue = answer.body().deserialize().ok()?;
    if let Value::Str(id) = &*value { Some(id.to_string()) } else { None }
}

/// Red first, and nothing to see through. `format` is the number Qt gives it.
fn turned(data: &[u8], format: usize, width: usize, height: usize, stride: usize) -> Option<Pixmap> {
    let (red, blue) = match format {
        4..=6 => (2, 0),
        16..=18 => (0, 2),
        _ => return None,
    };
    let mut out = Vec::with_capacity(width * height * 4);
    for line in data.chunks_exact(stride).take(height) {
        for p in line[..width * 4].chunks_exact(4) {
            out.extend([p[red], p[1], p[blue], 255]);
        }
    }
    Pixmap::from_vec(out, IntSize::from_wh(width as u32, height as u32)?)
}

/// A part of a picture, in its own pixels. What lies outside is left out.
pub fn cut(picture: &Pixmap, x: f32, y: f32, w: f32, h: f32) -> Option<Pixmap> {
    let (wide, high) = (picture.width() as usize, picture.height() as usize);
    let inside = |at: f32, most: usize| (at.round().max(0.0) as usize).min(most);
    let (left, right) = (inside(x, wide), inside(x + w, wide));
    let (top, bottom) = (inside(y, high), inside(y + h, high));
    if right <= left || bottom <= top {
        return None;
    }
    let mut out = Vec::with_capacity((right - left) * (bottom - top) * 4);
    for line in picture.data().chunks_exact(wide * 4).take(bottom).skip(top) {
        out.extend_from_slice(&line[left * 4..right * 4]);
    }
    Pixmap::from_vec(out, IntSize::from_wh((right - left) as u32, (bottom - top) as u32)?)
}

/// Saves it, puts it on the clipboard as well, and gives back a small one.
pub fn keep(picture: &Pixmap, copy: bool) -> Result<Pixmap, Box<dyn Error>> {
    let flat = picture.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let image = RgbImage::from_raw(picture.width(), picture.height(), flat).ok_or("no picture")?;
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("no home folder")?);
    let folder = home.join("Pictures/Screenshots");
    fs::create_dir_all(&folder)?;
    let path = free(&folder, &chrono::Local::now().format("Screenshot %Y-%m-%d at %H.%M.%S").to_string());
    image.save(&path)?;
    if copy {
        if let Err(e) = copied(&path) {
            eprintln!("cannot copy the screenshot: {e}");
        }
    }
    small(picture).ok_or_else(|| "no small picture".into())
}

/// Small enough for the notch.
pub fn small(picture: &Pixmap) -> Option<Pixmap> {
    let flat = picture.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let image = RgbImage::from_raw(picture.width(), picture.height(), flat)?;
    let scale = (192.0 / picture.width() as f32).max(108.0 / picture.height() as f32).min(1.0);
    let side = |side: u32| ((side as f32 * scale) as u32).max(1);
    let small = imageops::thumbnail(&image, side(picture.width()), side(picture.height()));
    icons::premultiplied(&small.into())
}

/// It stays in the background and hands the picture out.
fn copied(path: &Path) -> io::Result<()> {
    let mut command = Command::new("wl-copy");
    command.args(["--type", "image/png"]).stdin(File::open(path)?).stdout(Stdio::null()).stderr(Stdio::null());
    if command.status()?.success() { Ok(()) } else { Err(io::Error::other("wl-copy did not take it")) }
}

/// A name nobody uses yet.
fn free(folder: &Path, name: &str) -> PathBuf {
    let more = (2..).map(|n| folder.join(format!("{name} ({n}).png")));
    std::iter::once(folder.join(format!("{name}.png"))).chain(more).find(|p| !p.exists()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_from_kwin() {
        // Two pixels in a line, and four bytes nobody needs.
        let data = [1, 2, 3, 0, 4, 5, 6, 0, 9, 9, 9, 9, 7, 8, 9, 0, 10, 11, 12, 0, 9, 9, 9, 9];
        let blue_first = turned(&data, 6, 2, 2, 12).unwrap();
        assert_eq!(blue_first.data(), [3, 2, 1, 255, 6, 5, 4, 255, 9, 8, 7, 255, 12, 11, 10, 255]);
        assert_eq!(turned(&data, 17, 2, 2, 12).unwrap().data()[..4], [1, 2, 3, 255]);
        assert!(turned(&data, 3, 2, 2, 12).is_none());
    }

    #[test]
    fn a_part_never_leaves_the_picture() {
        let mut all = Pixmap::new(10, 6).unwrap();
        for (i, p) in all.data_mut().chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[i as u8, 0, 0, 255]);
        }
        let part = cut(&all, 8.0, 4.0, 50.0, 50.0).unwrap();
        assert_eq!((part.width(), part.height()), (2, 2));
        assert_eq!([part.data()[0], part.data()[4], part.data()[8]], [48, 49, 58]);
        assert_eq!(cut(&all, -5.0, -5.0, 6.0, 6.0).unwrap().width(), 1);
        assert!(cut(&all, 3.0, 3.0, 0.2, 5.0).is_none());
        assert!(cut(&all, 20.0, 3.0, 5.0, 5.0).is_none());
    }

    #[test]
    fn no_screenshot_takes_the_place_of_another() {
        let folder = std::env::temp_dir().join(format!("lwk-shots-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for wanted in ["a.png", "a (2).png", "a (3).png"] {
            let path = free(&folder, "a");
            assert_eq!(path, folder.join(wanted));
            fs::write(path, "").unwrap();
        }
        fs::remove_dir_all(folder).unwrap();
    }
}

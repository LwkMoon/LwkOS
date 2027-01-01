//! What he takes in his hands: files that are dropped on him, a still of the
//! screen, the pictures he makes. And how loud the music is.

use crate::pc::{folder, listed, run, taste};
use gtk::prelude::*;
use gtk::{DestDefaults, TargetEntry, TargetFlags, gdk, gio, glib};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::HashMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::Duration;
use webkit2gtk::WebView;
use zbus::blocking::Connection;
use zbus::zvariant::{Fd, OwnedValue, Value as Any};

type Answer = Result<Value, String>;

/// Bytes on their way to the page.
fn packed(bytes: &[u8]) -> Value {
    json!(glib::base64_encode(bytes).as_str())
}

/// The bytes of a picture or a PDF he was just handed.
pub fn bite(path: &Path) -> Answer {
    if !matches!(taste(path)?["kind"].as_str(), Some("image" | "pdf")) {
        return Err("not a picture".into());
    }
    fs::read(path).map(|b| packed(&b)).map_err(|e| e.to_string())
}

// ---- Dropping files on him -------------------------------------------------------

pub fn take_drops(view: &WebView) {
    let kind = "text/uri-list";
    view.drag_dest_set(DestDefaults::empty(), &[TargetEntry::new(kind, TargetFlags::empty(), 0)], gdk::DragAction::COPY);
    let (over, falling) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
    let files = move |view: &WebView, drag: &gdk::DragContext| view.drag_dest_find_target(drag, None).filter(|t| t.name() == kind);
    let here = over.clone();
    view.connect_drag_motion(move |view, drag, _, _, time| {
        if files(view, drag).is_none() {
            return false;
        }
        drag.drag_status(gdk::DragAction::COPY, time);
        if !here.replace(true) {
            crate::tell("drag-enter", &Value::Null);
        }
        true
    });
    let here = over.clone();
    view.connect_drag_leave(move |view, _, _| {
        view.stop_signal_emission_by_name("drag-leave");
        if here.replace(false) {
            crate::tell("drag-leave", &Value::Null);
        }
    });
    let drops = falling.clone();
    view.connect_drag_drop(move |view, drag, _, _, time| {
        let Some(target) = files(view, drag) else { return false };
        drops.set(true);
        view.drag_get_data(drag, &target, time);
        true
    });
    view.connect_drag_data_received(move |view, drag, _, _, data, _, time| {
        // The page would open them instead.
        view.stop_signal_emission_by_name("drag-data-received");
        if falling.replace(false) {
            let path = |uri: &glib::GString| gio::File::for_uri(uri).path().map(|p| p.display().to_string());
            let paths: Vec<String> = data.uris().iter().filter_map(path).collect();
            drag.drag_finish(!paths.is_empty(), false, time);
            crate::tell("drag-drop", &json!({ "paths": paths }));
        }
    });
}

// ---- The magnifying glass --------------------------------------------------------

struct Still {
    w: usize,
    h: usize,
    /// Red, green, blue and one more.
    data: Vec<u8>,
}

/// Kept only until a part was picked.
static GLASS: Mutex<Option<Still>> = Mutex::new(None);

/// Something on the thread that owns his window. Waits until it is done.
fn hide(on: bool) {
    let (done, wait) = mpsc::channel();
    glib::idle_add_once(move || {
        crate::fade(on);
        let _ = done.send(());
    });
    let _ = wait.recv_timeout(Duration::from_secs(2));
}

/// Takes one still of the screen, without him in it.
pub fn snap() -> bool {
    hide(true);
    thread::sleep(Duration::from_millis(120));
    let still = capture(Of::Screen);
    hide(false);
    let still = still.map_err(|e| eprintln!("lwkbuddy: cannot look at the screen: {e}")).ok();
    let seen = still.is_some();
    if let Ok(mut glass) = GLASS.lock() {
        *glass = still;
    }
    seen
}

/// A piece of the desktop for his brain: a small jpeg as text, its size, and how much smaller it is.
pub fn picture(area: crate::senses::Rect) -> Result<(String, i32, i32, f64), String> {
    use gtk::gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
    hide(true);
    thread::sleep(Duration::from_millis(120));
    let still = capture(Of::Area(area));
    hide(false);
    let still = still.map_err(|e| format!("The screen can't be seen: {e}"))?;
    let (w, h) = (still.w as i32, still.h as i32);
    let all = Pixbuf::from_bytes(&glib::Bytes::from_owned(still.data), Colorspace::Rgb, true, 8, w, h, w * 4);
    // Large enough to read, small enough to be cheap.
    let small = (1366.0 / f64::from(area.w)).min(1.0);
    let (w, h) = ((f64::from(area.w) * small).round() as i32, (f64::from(area.h) * small).round() as i32);
    let little = all.scale_simple(w.max(1), h.max(1), InterpType::Bilinear).ok_or("no room for a picture")?;
    let bytes = little.save_to_bufferv("jpeg", &[("quality", "82")]).map_err(|e| e.to_string())?;
    Ok((glib::base64_encode(&bytes).to_string(), w, h, small))
}

/// What a picture is taken of.
enum Of<'a> {
    Screen,
    Area(crate::senses::Rect),
    /// Only this window, also when something lies over it.
    Window(&'a str),
}

/// For the live mode: a light jpeg as text, and a tiny gray one to tell whether something changed.
pub fn glimpse(window: Option<&str>, widest: i32) -> Result<(String, Vec<u8>), String> {
    use gtk::gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
    let still = capture(window.map_or(Of::Screen, Of::Window)).map_err(|e| e.to_string())?;
    let (w, h) = (still.w as i32, still.h as i32);
    let all = Pixbuf::from_bytes(&glib::Bytes::from_owned(still.data), Colorspace::Rgb, true, 8, w, h, w * 4);
    let small = (f64::from(widest) / f64::from(w)).min(1.0);
    let size = |v: i32| ((f64::from(v) * small).round() as i32).max(1);
    let little = all.scale_simple(size(w), size(h), InterpType::Bilinear).ok_or("no room for a picture")?;
    let bytes = little.save_to_bufferv("jpeg", &[("quality", "70")]).map_err(|e| e.to_string())?;
    let tiny = little.scale_simple(96, 54, InterpType::Bilinear).ok_or("no room for a picture")?;
    let (row, channels) = (tiny.rowstride() as usize, tiny.n_channels() as usize);
    let data = tiny.read_pixel_bytes();
    let gray = (0..54).flat_map(|y| (0..96).map(move |x| y * row + x * channels)).filter_map(|i| data.get(i + 1).copied()).collect();
    Ok((glib::base64_encode(&bytes).to_string(), gray))
}

/// KWin only does this for programs whose desktop file asks for it.
fn capture(of: Of) -> Result<Still, Box<dyn Error>> {
    const NAME: &str = "org.kde.KWin.ScreenShot2";
    let bus = Connection::session()?;
    let options = HashMap::from([("native-resolution", Any::from(true))]);
    let (mut ours, theirs) = UnixStream::pair()?;
    ours.set_read_timeout(Some(Duration::from_secs(5)))?;
    let pipe = Fd::from(theirs.as_fd());
    let path = "/org/kde/KWin/ScreenShot2";
    let answer = match of {
        Of::Screen => bus.call_method(Some(NAME), path, Some(NAME), "CaptureActiveScreen", &(options, pipe))?,
        Of::Window(id) => bus.call_method(Some(NAME), path, Some(NAME), "CaptureWindow", &(id, options, pipe))?,
        Of::Area(a) => {
            let size = (a.w.unsigned_abs(), a.h.unsigned_abs());
            bus.call_method(Some(NAME), path, Some(NAME), "CaptureArea", &(a.x, a.y, size.0, size.1, options, pipe))?
        }
    };
    drop(theirs);
    let facts: HashMap<String, OwnedValue> = answer.body().deserialize()?;
    let number = |name: &str| match facts.get(name).map(|v| &**v) {
        Some(Any::U32(n)) => Ok(*n as usize),
        _ => Err(format!("KWin did not tell the {name}")),
    };
    let (w, h, stride, format) = (number("width")?, number("height")?, number("stride")?, number("format")?);
    if w == 0 || h == 0 || stride < w * 4 || stride.saturating_mul(h) > 1 << 29 {
        return Err("a picture of a strange size".into());
    }
    let mut raw = vec![0; stride * h];
    ours.read_exact(&mut raw)?;
    // The numbers Qt gives them: blue first, or red first.
    let (red, blue) = match format {
        4..=6 => (2, 0),
        16..=18 => (0, 2),
        _ => return Err("an unknown kind of picture".into()),
    };
    let lines = raw.chunks_exact(stride).flat_map(|line| line[..w * 4].chunks_exact(4));
    Ok(Still { w, h, data: lines.flat_map(|p| [p[red], p[1], p[blue], 255]).collect() })
}

/// The part that was picked. The rest is thrown away.
pub fn crop(args: &Value) -> Answer {
    let still = GLASS.lock().ok().and_then(|mut g| g.take()).ok_or("no picture")?;
    let number = |name: &str| args[name].as_u64().map(|n| n as usize).ok_or("outside the screen");
    let (x, y, w, h) = (number("x")?, number("y")?, number("w")?, number("h")?);
    part(&still, x, y, w, h).map(|p| packed(&p)).ok_or_else(|| "outside the screen".into())
}

fn part(still: &Still, x: usize, y: usize, w: usize, h: usize) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || x.checked_add(w)? > still.w || y.checked_add(h)? > still.h {
        return None;
    }
    let lines = still.data.chunks_exact(still.w * 4).skip(y).take(h);
    Some(lines.flat_map(|line| &line[x * 4..(x + w) * 4]).copied().collect())
}

/// Its size. The page makes a file of it, and that is copied as well.
pub fn size() -> Option<(usize, usize)> {
    GLASS.lock().ok()?.as_ref().map(|s| (s.w, s.h))
}

pub fn forget() {
    if let Ok(mut glass) = GLASS.lock() {
        *glass = None;
    }
}

/// Saves a screenshot or a clip he made in the Pictures folder.
pub fn keep(args: &Value) -> Answer {
    let text = |name: &str| args[name].as_str().unwrap_or_default();
    let bytes = glib::base64_decode(text("data"));
    let (room, ext) = match text("kind") {
        "shot" => ("Screenshots", "png"),
        "card" => ("Lwk", "png"),
        "gif" => ("Lwk", "gif"),
        "mp4" => ("Lwk", "mp4"),
        "webm" => ("Lwk", "webm"),
        _ => return Err("unknown kind".into()),
    };
    if bytes.is_empty() {
        return Err("no picture".into());
    }
    let room = folder().parent().ok_or("no home folder")?.join("Pictures").join(room);
    fs::create_dir_all(&room).map_err(|e| e.to_string())?;
    let stamp: String = text("stamp").chars().filter(|c| c.is_ascii_digit() || *c == '-').take(24).collect();
    let name = |n: u32| room.join(if n == 1 { format!("lwk-{stamp}.{ext}") } else { format!("lwk-{stamp}-{n}.{ext}") });
    let path = (1..1000).map(name).find(|p| !p.exists()).ok_or("too many")?;
    fs::write(&path, bytes).map_err(|e| e.to_string())?;
    if text("kind") == "shot" {
        copy_picture(&path);
    }
    Ok(listed(path))
}

fn copy_picture(path: &Path) {
    let Ok(file) = File::open(path) else { return };
    // It stays in the background and hands the picture out.
    run(Command::new("wl-copy").args(["--type", "image/png"]).stdin(file));
}

// ---- Hearing music ---------------------------------------------------------------

static LISTENS: AtomicBool = AtomicBool::new(false);
static LOUD: AtomicU32 = AtomicU32::new(0);

/// How loud the PC is right now, from 0 to 1. Only this number leaves here, never the sound.
pub fn hear(on: bool) -> f32 {
    if on && !LISTENS.swap(true, Ordering::Relaxed) {
        thread::spawn(|| {
            if let Err(e) = follow() {
                eprintln!("lwkbuddy: cannot hear the music: {e}");
            }
            LISTENS.store(false, Ordering::Relaxed);
            LOUD.store(0, Ordering::Relaxed);
        });
    }
    if !on {
        LISTENS.store(false, Ordering::Relaxed);
    }
    if on { f32::from_bits(LOUD.load(Ordering::Relaxed)) } else { 0.0 }
}

/// Stops the program when this is left, however that happens.
struct Ear(Child);

impl Drop for Ear {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn follow() -> std::io::Result<()> {
    // What the speakers get. It is marked as a meter, so nobody takes it for a microphone.
    let mut child = Command::new("pw-record")
        .args(["--raw", "--rate", "8000", "--channels", "1", "--format", "s16"])
        .args(["-P", "{ stream.capture.sink = true, stream.monitor = true, node.name = \"lwkbuddy\" }", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let out = child.stdout.take();
    let _ear = Ear(child);
    let Some(mut out) = out else { return Ok(()) };
    // A fifth of a second.
    let mut some = [0; 3200];
    while LISTENS.load(Ordering::Relaxed) {
        out.read_exact(&mut some)?;
        LOUD.store(peak(&some).to_bits(), Ordering::Relaxed);
    }
    Ok(())
}

fn peak(sound: &[u8]) -> f32 {
    let most = sound.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs()).max().unwrap_or(0);
    f32::from(most) / 32768.0
}

// ---- Office files ----------------------------------------------------------------

/// They are zips of XML. This reads one part and unpacks nothing.
pub fn office(path: &Path, inside: &str) -> Option<String> {
    let mut child = Command::new("unzip")
        .args(["-p", "--"])
        .arg(path)
        .arg(inside)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    let _done = Ear(child);
    let mut bytes = Vec::new();
    out.take(12 << 20).read_to_end(&mut bytes).ok()?;
    Some(crate::parse::office_words(&String::from_utf8_lossy(&bytes)))
}

/// The folder trash cans are in.
pub fn trash() -> PathBuf {
    folder().parent().map(|h| h.join(".local/share/Trash")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_out_a_part() {
        let still = Still { w: 3, h: 2, data: (0..24).collect() };
        assert_eq!(part(&still, 1, 1, 2, 1), Some((16..24).collect()));
        assert!(part(&still, 2, 0, 2, 1).is_none() && part(&still, 0, 0, 0, 1).is_none() && part(&still, usize::MAX, 0, 2, 1).is_none());
    }

    #[test]
    fn measures_how_loud_it_is() {
        assert_eq!(peak(&[0; 8]), 0.0);
        assert_eq!(peak(&[0, 0, 0, 0x80]), 1.0);
        assert!((peak(&[0, 0x40, 0, 0]) - 0.5).abs() < 0.001);
    }
}

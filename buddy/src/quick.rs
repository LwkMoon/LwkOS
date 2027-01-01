//! His quick ears, `lwk-quick`. They are always there and know what you said in a blink. They are
//! in the memory while somebody talks, and for a moment after that.

use crate::load::Thing;
use crate::pc::folder;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const PROGRAM: &str = "/usr/lib/lwkbuddy/lwk-quick";
const WORDS: &str = "/usr/share/lwkbuddy/ears/en.tzf";
const VOICES: &str = "/usr/share/lwkbuddy/ears/voices.onnx";
/// Urdu and Hindi, for who wants them. It comes packed.
const URDU: Thing = Thing {
    url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/e536ec4abc61625b162a37275b9bdb6b23c1cc5d/models/hi-mr-ur.tzf.gz",
    size: 31_845_582,
    sha: "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed",
};
/// He listens for Urdu and Hindi too.
static WIDE: AtomicBool = AtomicBool::new(false);
/// So long they stay awake when nobody talks.
const AWAKE: Duration = Duration::from_secs(90);
/// Names it would not expect.
const NAMES: &str = "Spotify\nDiscord\nOpera GX\nChrome\nMinecraft\nVS Code\nClaude\nWhatsApp\nYouTube\nLwkStore\nscreenshot\ndo not disturb\nWi-Fi\nBluetooth\n";

/// What somebody said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    pub text: String,
    /// It was Urdu or Hindi, written in the letters people text with.
    pub urdu: bool,
    /// What the English ears made of it. His name is in here when the others spelled it in their way.
    pub english: String,
}

impl Heard {
    fn read(line: &str) -> Option<Self> {
        let mut parts = line.trim_end_matches(['\r', '\n']).split('\t');
        let (lang, text, english) = (parts.next()?, parts.next()?, parts.next()?);
        Some(Self { text: text.trim().into(), urdu: lang == "ur", english: english.trim().into() })
    }
}

fn urdu() -> PathBuf {
    folder().join("ears/urdu.tzf")
}

/// Whether the Urdu ones are on this PC.
pub fn wide() -> bool {
    urdu().is_file()
}

/// Turns Urdu and Hindi on or off.
pub fn widen(on: bool) {
    if WIDE.swap(on, Relaxed) != on {
        *running() = None;
    }
}

/// Fetches them, once, and unpacks them.
pub fn get() -> Result<Value, String> {
    if !there() {
        return Err("the listening program is missing".into());
    }
    if !wide() {
        let (to, pack) = (urdu(), urdu().with_extension("gz"));
        URDU.fetch(&pack, |p| crate::tell_later("ears_urdu", json!(p)))?;
        let part = to.with_extension("new");
        let out = File::create(&part).map_err(|e| e.to_string())?;
        let done = Command::new("gunzip").arg("-c").arg(&pack).stdin(Stdio::null()).stdout(out).status();
        let _ = fs::remove_file(&pack);
        if !done.is_ok_and(|s| s.success()) {
            let _ = fs::remove_file(&part);
            return Err("it could not be unpacked".into());
        }
        fs::rename(&part, &to).map_err(|e| e.to_string())?;
        *running() = None;
    }
    Ok(Value::Null)
}

/// Gives the room back.
pub fn forget() {
    widen(false);
    let _ = fs::remove_file(urdu());
}

struct Running {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    used: Instant,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn running() -> MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn there() -> bool {
    [PROGRAM, WORDS, VOICES].iter().all(|f| Path::new(f).is_file())
}

fn start() -> Option<Running> {
    if !there() {
        return None;
    }
    let more = Some(urdu()).filter(|f| WIDE.load(Relaxed) && f.is_file());
    let mut child = Command::new(PROGRAM)
        .args([WORDS, VOICES])
        .args(more)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (to, from) = (child.stdin.take()?, BufReader::new(child.stdout.take()?));
    thread::spawn(|| {
        loop {
            thread::sleep(AWAKE / 3);
            let mut now = running();
            if now.as_ref().is_none_or(|r| r.used.elapsed() > AWAKE) {
                *now = None;
                return;
            }
        }
    });
    Some(Running { child, to, from, used: Instant::now() })
}

/// Wakes them up while you take a breath.
pub fn warm() {
    thread::spawn(|| {
        let mut now = running();
        if now.is_none() {
            *now = start();
        }
    });
}

/// What was said. `call` are the words that wake him. None when they could not listen at all.
pub fn hear(sound: &[u8], call: &str) -> Option<Heard> {
    let mut now = running();
    if now.is_none() {
        *now = start();
    }
    let said = now.as_mut().and_then(|r| ask(r, sound, &format!("{NAMES}{call}\n")));
    if said.is_none() {
        // The next time it starts fresh.
        *now = None;
    }
    said
}

fn ask(r: &mut Running, sound: &[u8], expect: &str) -> Option<Heard> {
    r.used = Instant::now();
    let size = |n: usize| u32::try_from(n).map(u32::to_le_bytes).ok();
    let mut all = Vec::with_capacity(sound.len() + expect.len() + 8);
    all.extend(size(expect.len())?);
    all.extend(size(sound.len())?);
    all.extend(expect.as_bytes());
    all.extend(sound);
    r.to.write_all(&all).and_then(|()| r.to.flush()).ok()?;
    let mut line = String::new();
    let read = r.from.read_line(&mut line).ok()?;
    r.used = Instant::now();
    if read > 0 { Heard::read(&line) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_ears_say() {
        let h = Heard::read("ur\tSpotify kholo\tSpotify color\n").unwrap();
        assert!(h.urdu && h.text == "Spotify kholo" && h.english == "Spotify color");
        assert_eq!(Heard::read("en\t\t\n"), Some(Heard::default()));
        assert_eq!(Heard::read("something else\n"), None);
    }
}

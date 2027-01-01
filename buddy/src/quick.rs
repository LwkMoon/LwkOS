//! His quick ears, `lwk-quick`. They are always there and know what you said in a blink. They are
//! in the memory while somebody talks, and for a moment after that.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const PROGRAM: &str = "/usr/lib/lwkbuddy/lwk-quick";
const WORDS: &str = "/usr/share/lwkbuddy/ears/en.tzf";
const VOICES: &str = "/usr/share/lwkbuddy/ears/voices.onnx";
/// So long they stay awake when nobody talks.
const AWAKE: Duration = Duration::from_secs(90);
/// Names it would not expect.
const NAMES: &str = "Spotify\nDiscord\nOpera GX\nChrome\nMinecraft\nVS Code\nClaude\nWhatsApp\nYouTube\nLwkStore\nscreenshot\ndo not disturb\nWi-Fi\nBluetooth\n";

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
    let mut child =
        Command::new(PROGRAM).args([WORDS, VOICES]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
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
pub fn hear(sound: &[u8], call: &str) -> Option<String> {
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

fn ask(r: &mut Running, sound: &[u8], expect: &str) -> Option<String> {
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
    (read > 0).then(|| line.trim().to_string())
}

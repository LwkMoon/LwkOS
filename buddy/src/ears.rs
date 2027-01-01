//! His ears. You press the keys, or say the words that wake him, and whisper.cpp
//! turns what you say into words on this PC. The sound only is in the memory for
//! that moment. It is never on a disk and never leaves the computer.
//!
//! For the words that wake him he has to listen all the time. So that is off
//! until you want it, can rest on battery, and the gold light in the menu bar
//! shows it. Only when somebody speaks does he try to understand anything.

use crate::pc::{self, folder, said};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const PROGRAM: &str = "/usr/lib/lwkbuddy/whisper-cli";
const URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin";
const SIZE: u64 = 59_721_011;
const SHA: &str = "4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f";
/// The kind of thing people say to him, so it picks "disk" over "disc".
const HINT: &str = "What is eating my disk? Skip this song, volume to 30. Open Chrome.";

const RATE: usize = 16_000;
/// A tenth of a second.
const BIT: usize = RATE / 5;
const LONGEST: Duration = Duration::from_secs(60);
/// An empty room with a laptop fan stays under this.
const QUIET: f32 = 90.0;

/// He is taking down what you say.
static HELD: AtomicBool = AtomicBool::new(false);
/// Nobody holds anything, so he works out for himself when you are done.
static ALONE: AtomicBool = AtomicBool::new(false);
/// What you say is typed into the app in front.
static TYPES: AtomicBool = AtomicBool::new(false);
/// It was not meant for him. Forget it.
static NEVER: AtomicBool = AtomicBool::new(false);
static LEVEL: AtomicU32 = AtomicU32::new(0);

fn heard(kind: &str, text: &str) {
    crate::tell_later("heard", json!({ "kind": kind, "text": text }));
}

fn model() -> PathBuf {
    folder().join("ears/words.bin")
}

pub fn ready() -> bool {
    Path::new(PROGRAM).is_file() && fs::metadata(model()).is_ok_and(|m| m.len() == SIZE)
}

pub fn level() -> f32 {
    f32::from_bits(LEVEL.load(Relaxed))
}

pub fn close(forget: bool) {
    NEVER.fetch_or(forget, Relaxed);
    HELD.store(false, Relaxed);
}

/// Starts at once. Called again, it ends.
pub fn open(alone: bool, types: bool) {
    if HELD.swap(true, Relaxed) {
        return close(false);
    }
    if !ready() {
        HELD.store(false, Relaxed);
        return heard("deaf", "");
    }
    ALONE.store(alone, Relaxed);
    TYPES.store(types, Relaxed);
    NEVER.store(false, Relaxed);
    crate::tell_later("hold", json!(true));
    thread::spawn(|| {
        // Reads the model once while you are still talking, so a slow disk costs no time afterwards.
        thread::spawn(|| fs::File::open(model()).and_then(|mut f| std::io::copy(&mut f, &mut std::io::sink())));
        let tape = record();
        HELD.store(false, Relaxed);
        LEVEL.store(0, Relaxed);
        crate::tell_later("hold", json!(false));
        match tape {
            _ if NEVER.load(Relaxed) => heard("never", ""),
            Some(tape) if has_voice(&tape) => match understand(&louder(&tape), HINT) {
                Some(text) if text.is_empty() => heard("silence", ""),
                Some(text) if TYPES.load(Relaxed) => {
                    crate::tell_later("typed", json!(pc::put(&text)));
                }
                Some(text) => heard("words", &text),
                None => heard("deaf", ""),
            },
            Some(_) => heard("silence", ""),
            None => heard("nomic", ""),
        }
    });
}

/// Stops the program when this is left, however that happens.
struct Mic(Child, ChildStdout);

impl Drop for Mic {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Mic {
    fn new() -> Option<Self> {
        let mut child = Command::new("pw-record")
            .args(["--raw", "--rate", "16000", "--channels", "1", "--format", "s16", "-P"])
            .args(["{ node.name = \"lwkbuddy\", application.name = \"Lwk, the buddy\", media.role = \"Communication\" }", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        Some(Mic(child, out))
    }

    fn bit(&mut self) -> Option<Vec<u8>> {
        let mut bit = vec![0; BIT];
        self.1.read_exact(&mut bit).ok().map(|()| bit)
    }
}

/// `None`: there is no microphone.
fn record() -> Option<Vec<u8>> {
    // Without a microphone PipeWire waits for one, and it would never end.
    if said("wpctl", &["inspect", "@DEFAULT_AUDIO_SOURCE@"]).is_none_or(|t| t.trim().is_empty()) {
        return None;
    }
    let (mut mic, start, mut tape, mut patience, mut more) = (Mic::new()?, Instant::now(), Vec::new(), Patience::default(), 3);
    // People let go a moment before they finish the last word.
    while more > 0 {
        let bit = mic.bit()?;
        LEVEL.store((volume(&bit) / 32768.0 * 6.0).min(1.0).to_bits(), Relaxed);
        tape.extend_from_slice(&bit);
        if ALONE.load(Relaxed) && patience.over(&bit) {
            break;
        }
        if !HELD.load(Relaxed) || start.elapsed() > LONGEST {
            more -= 1;
        }
    }
    Some(tape)
}

/// Knows when you have finished talking.
#[derive(Default)]
struct Patience {
    awake: bool,
    /// How often nothing at all came.
    mute: u32,
    floor: f32,
    spoke: bool,
    quiet: u32,
    heard: u32,
}

impl Patience {
    /// Whether this tenth of a second is a voice.
    fn voice(&mut self, sound: &[u8]) -> bool {
        let now = volume(sound);
        // Many microphones send nothing while they switch on, which says nothing about the room.
        // One that goes on like that keeps quiet until somebody speaks.
        if self.heard == 0 {
            self.mute = if now == 0.0 { self.mute + 1 } else { 0 };
            if self.mute < 10 && (now == 0.0 || !std::mem::replace(&mut self.awake, true)) {
                return false;
            }
        }
        // The room's own noise: falls at once, rises slowly.
        self.floor = if self.heard == 0 || now < self.floor { now } else { self.floor + (now - self.floor) * 0.02 };
        self.heard += 1;
        now > (self.floor * 2.5).max(QUIET)
    }

    fn over(&mut self, sound: &[u8]) -> bool {
        let voice = self.voice(sound);
        if self.heard == 0 {
            return false;
        }
        self.spoke |= voice;
        self.quiet = if voice { 0 } else { self.quiet + 1 };
        self.quiet >= if self.spoke { 13 } else { 60 }
    }
}

fn samples(sound: &[u8]) -> impl Iterator<Item = i16> {
    sound.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]))
}

fn volume(sound: &[u8]) -> f32 {
    let n = (sound.len() / 2).max(1) as f32;
    (samples(sound).map(|s| f32::from(s).powi(2)).sum::<f32>() / n).sqrt()
}

/// A voice comes and goes. A fan does not, and whisper would make words up out of it.
fn has_voice(sound: &[u8]) -> bool {
    let mut parts: Vec<f32> = sound.chunks_exact(960).map(volume).skip_while(|v| *v == 0.0).skip(1).collect();
    parts.sort_by(f32::total_cmp);
    let Some(floor) = parts.get(parts.len() / 5) else { return false };
    let line = (floor * 2.5).max(QUIET);
    parts.iter().filter(|v| **v > line).count() >= 7
}

/// Brings the loudest moment close to full.
fn louder(sound: &[u8]) -> Vec<u8> {
    let top = samples(sound).map(i16::unsigned_abs).max().unwrap_or(0);
    let gain = if top > 200 { (26_000.0 / f32::from(top)).clamp(1.0, 12.0) } else { 1.0 };
    samples(sound).flat_map(|s| ((f32::from(s) * gain) as i16).to_le_bytes()).collect()
}

/// It always looks at 30 seconds unless told otherwise. A short sentence needs less, but
/// with too little to look at it says the same thing over and over.
fn window(sound: &[u8]) -> usize {
    let seconds = sound.len() as f32 / 32_000.0;
    if seconds > 26.0 { 0 } else { (((seconds * 50.0) as usize + 130).div_ceil(64) * 64).clamp(768, 1500) }
}

fn wav(sound: &[u8]) -> Vec<u8> {
    let n = sound.len() as u32;
    let mut w = Vec::with_capacity(sound.len() + 44);
    w.extend(b"RIFF");
    w.extend((36 + n).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1, 0, 1, 0]);
    w.extend((RATE as u32).to_le_bytes());
    w.extend((RATE as u32 * 2).to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend(n.to_le_bytes());
    w.extend(sound);
    w
}

/// A file in the memory that is gone as soon as it was read.
struct Sheet(PathBuf);

impl Sheet {
    fn new(data: &[u8]) -> Option<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let name = format!("lwkbuddy-{}-{}.wav", std::process::id(), COUNT.fetch_add(1, Relaxed));
        let sheet = Self(crate::senses::runtime().join(name));
        let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&sheet.0).ok()?;
        file.write_all(data).ok().map(|()| sheet)
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// None when it could not run at all. An empty answer means there were no words.
fn understand(sound: &[u8], hint: &str) -> Option<String> {
    // It gives no words for a sound that comes through a pipe. This folder is in the memory, and only ours.
    let sheet = Sheet::new(&wav(sound))?;
    let threads = thread::available_parallelism().map_or(2, |n| n.get()).min(4);
    let mut child = Command::new(PROGRAM)
        .arg("-m")
        .arg(model())
        .arg("-f")
        .arg(&sheet.0)
        .args(["-nt", "-np", "-sns", "-bs", "1", "-bo", "1"])
        .args(["-t", &threads.to_string(), "-ac", &window(sound).to_string(), "--prompt", hint])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let said = thread::spawn(move || {
        let mut s = Vec::new();
        let _ = out.read_to_end(&mut s);
        s
    });
    let start = Instant::now();
    let fine = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if start.elapsed() < Duration::from_secs(45) => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let said = said.join().ok()?;
    fine.then(|| tidy(&String::from_utf8_lossy(&said)))
}

/// `lwkbuddy hears FILE`: says what he makes of a recording, to find out why he does not understand.
pub fn hears(file: &str) {
    let Ok(all) = fs::read(file) else { return println!("no such file") };
    let sound = all.get(44..).unwrap_or_default();
    println!("{:.1} s, a voice: {}", sound.len() as f32 / 32_000.0, has_voice(sound));
    println!("words: {:?}", understand(&louder(sound), HINT));
}

/// Drops notes like [BLANK_AUDIO] or (music), and the words it makes up out of nothing.
fn tidy(text: &str) -> String {
    let (mut out, mut deep) = (String::new(), 0);
    for c in text.chars() {
        match c {
            '[' | '(' => deep += 1,
            ']' | ')' => deep = (deep - 1).max(0),
            '*' | '\u{266a}' => {}
            c if deep == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let out = once(&out);
    let bare = plain(&out);
    if bare.is_empty() || bare == "you" { String::new() } else { out }
}

// ---- The words that wake him ---------------------------------------------------

/// Nobody says the same sentence three times in a row. Then it was stuck, and once is enough.
fn once(text: &str) -> String {
    let all: Vec<&str> = text.split_inclusive(['.', '?', '!']).map(str::trim).collect();
    let mut kept: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let what = plain(all[i]);
        let same = all[i..].iter().take_while(|s| plain(s) == what).count();
        kept.extend(&all[i..i + if same > 2 { 1 } else { same }]);
        i += same;
        // It may have been cut off in the middle of the last one.
        if same > 2 && i + 1 == all.len() && what.starts_with(&plain(all[i])) {
            break;
        }
    }
    kept.join(" ")
}

/// Small letters, digits and single spaces.
fn plain(text: &str) -> String {
    let text: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How many letters are different.
fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut next = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            next.push((next[j] + 1).min(row[j + 1] + 1).min(row[j] + usize::from(x != y)));
        }
        row = next;
    }
    row[b.len()]
}

/// What was said after the words that wake him. `None`: he was not meant.
///
/// Names are written in many ways, so a letter in four may be different. The
/// words have to come first, or he would answer to people talking about him.
fn called(said: &str, wake: &str) -> Option<String> {
    let (wake, all) = (plain(wake), plain(said));
    let words: Vec<&str> = all.split(' ').collect();
    let (long, most) = (wake.split(' ').count(), wake.replace(' ', "").chars().count() / 4);
    let tight = wake.replace(' ', "");
    // "hey lwk" may be heard as one word, or as three.
    let near = (long.saturating_sub(1).max(1)..=(long + 1).min(words.len())).map(|n| (apart(&words[..n].concat(), &tight), n));
    let (off, n) = near.min_by_key(|(off, n)| (*off, n.abs_diff(long)))?;
    if off > most {
        return None;
    }
    // The rest as it was said, not as it was compared.
    let mut left = n;
    let rest: Vec<&str> = said
        .split_whitespace()
        .skip_while(|w| {
            let counts = plain(w).split(' ').filter(|p| !p.is_empty()).count();
            let skip = left > 0;
            left = left.saturating_sub(counts);
            skip
        })
        .collect();
    Some(rest.join(" "))
}

/// Why these words would be a bad idea. Empty: they are fine.
pub fn judge(wake: &str) -> &'static str {
    let wake = plain(wake);
    let letters = wake.replace(' ', "").chars().count();
    let common = ["hello", "hey", "okay", "thank you", "good morning", "come here", "yes", "right", "what"];
    if letters < 5 {
        "short"
    } else if common.contains(&wake.as_str()) {
        "common"
    } else if !wake.contains(' ') && letters < 8 {
        "risky"
    } else {
        ""
    }
}

#[derive(Clone, Default, PartialEq)]
struct Wake {
    on: bool,
    words: String,
    battery: bool,
}

static WAKE: Mutex<Option<Wake>> = Mutex::new(None);
/// The listener that counts. An older one stops.
static ROUND: AtomicU64 = AtomicU64::new(0);

/// Turns it on or off, with the words and whether it goes on without a plug.
pub fn wake(args: &Value) -> Value {
    let words: String = args["words"].as_str().unwrap_or_default().chars().take(40).collect();
    let (why, on) = (judge(&words), args["on"].as_bool().unwrap_or(false));
    let new = Wake { on: on && !matches!(why, "short" | "common") && ready(), words, battery: args["battery"].as_bool().unwrap_or(false) };
    let mut now = WAKE.lock().unwrap_or_else(PoisonError::into_inner);
    if now.as_ref() != Some(&new) {
        let round = ROUND.fetch_add(1, Relaxed) + 1;
        if new.on {
            let wake = new.clone();
            thread::spawn(move || watch(round, &wake));
        }
        *now = Some(new.clone());
    }
    json!({ "why": why, "on": new.on })
}

fn plugged() -> bool {
    let all: Vec<PathBuf> = fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|e| e.path()).collect();
    let is = |p: &PathBuf, name: &str, what: &str| fs::read_to_string(p.join(name)).is_ok_and(|t| t.trim() == what);
    !all.iter().any(|p| is(p, "type", "Battery") && !is(p, "scope", "Device")) || all.iter().any(|p| is(p, "online", "1"))
}

fn watch(round: u64, wake: &Wake) {
    let on = || ROUND.load(Relaxed) == round;
    while on() {
        // While he takes something down, or on battery, the microphone is closed.
        if HELD.load(Relaxed) || !(wake.battery || plugged()) {
            thread::sleep(Duration::from_millis(500));
            continue;
        }
        follow(&wake.words, || on() && !HELD.load(Relaxed));
        thread::sleep(Duration::from_millis(300));
    }
}

/// Listens until something changes. Nothing is kept but the last sentence.
fn follow(words: &str, on: impl Fn() -> bool) {
    let Some(mut mic) = Mic::new() else { return thread::sleep(Duration::from_secs(5)) };
    let (mut patience, mut tape, mut quiet, mut spoke, mut count) = (Patience::default(), Vec::new(), 0, 0, 0u32);
    let hint = format!("{words}, what is playing? {words}. {HINT}");
    while on() {
        let Some(bit) = mic.bit() else { return };
        let voice = patience.voice(&bit);
        tape.extend_from_slice(&bit);
        count += 1;
        if voice {
            (spoke, quiet) = (spoke + 1, 0);
        } else {
            quiet += 1;
        }
        if spoke == 0 {
            // Half a second from before the first word, no more.
            let from = tape.len().saturating_sub(BIT * 5);
            tape.drain(..from);
            // Once a minute he looks whether there is still a plug.
            if count > 600 {
                return;
            }
            continue;
        }
        let long = tape.len() / BIT;
        if quiet < 8 && long < 120 {
            continue;
        }
        // Who talks for twelve seconds without a break is talking to somebody else.
        let sentence = std::mem::take(&mut tape);
        let few = std::mem::take(&mut spoke) < 3;
        quiet = 0;
        if few || long >= 120 || !has_voice(&sentence) {
            continue;
        }
        let Some(rest) = understand(&louder(&sentence), &hint).and_then(|t| called(&t, words)) else { continue };
        if rest.is_empty() {
            drop(mic);
            crate::tell_later("called", json!(""));
            return open(true, false);
        }
        crate::tell_later("called", json!(rest));
    }
}

// ---- Getting the model -----------------------------------------------------------

/// Downloads it once, when it is asked for, and checks it.
pub fn get() -> Result<Value, String> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if ready() {
        return Ok(Value::Null);
    }
    if !Path::new(PROGRAM).is_file() {
        return Err("the listening program is missing".into());
    }
    if BUSY.swap(true, Relaxed) {
        return Err("busy".into());
    }
    let done = fetch();
    BUSY.store(false, Relaxed);
    done.map(|()| Value::Null)
}

fn fetch() -> Result<(), String> {
    let (to, part) = (model(), model().with_extension("part"));
    fs::create_dir_all(to.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
    let mut curl = Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "60"])
        .args(["--max-filesize", &SIZE.to_string(), "-o"])
        .arg(&part)
        .args(["--url", URL])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let fine = loop {
        match curl.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) => {
                let got = fs::metadata(&part).map_or(0, |m| m.len());
                crate::tell_later("ears", json!((got * 100 / SIZE).min(99)));
                thread::sleep(Duration::from_millis(400));
            }
            Err(_) => break false,
        }
    };
    let right = fine && said("sha256sum", &[&part.display().to_string()]).is_some_and(|t| t.starts_with(SHA));
    if !right {
        let _ = fs::remove_file(&part);
        return Err(if fine { "the file is not the one i expected" } else { "download failed" }.into());
    }
    fs::rename(&part, &to).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_to_the_words_you_picked() {
        let of = |said: &str| called(said, "hey lwk");
        assert_eq!(of("Hey, Lwk.").as_deref(), Some(""));
        assert_eq!(of("Hey LWK, open Spotify.").as_deref(), Some("open Spotify."));
        assert_eq!(of("Hey Luke, skip this song").as_deref(), None);
        assert_eq!(of("Heylwk what is playing?").as_deref(), Some("what is playing?"));
        assert_eq!(called("Hey buddy, volume to 30.", "Hey Buddy!").as_deref(), Some("volume to 30."));
        assert_eq!(called("Hey body, volume to 30.", "hey buddy").as_deref(), Some("volume to 30."));
        assert_eq!(called("Wake up, Jarvis", "wake up jarvis").as_deref(), Some(""));
        for not in ["I told him, hey buddy", "Okay.", "", "Hey man, how are you?", "Play the next song"] {
            assert_eq!(called(not, "hey buddy"), None, "{not}");
        }
    }

    #[test]
    fn warns_about_bad_words() {
        assert_eq!((judge("yo"), judge("Hello!"), judge("buddy"), judge("hey buddy")), ("short", "common", "risky", ""));
        assert_eq!(judge(""), "short");
    }

    #[test]
    fn made_up_words_are_dropped() {
        for s in ["[BLANK_AUDIO]", " you ", "You.", ".", "(soft music)", "*", ""] {
            assert_eq!(tidy(s), "", "{s}");
        }
        assert_eq!(tidy(" What is [noise] eating\n my disk? "), "What is eating my disk?");
        assert_eq!(tidy("Open Terminal. Open terminal. Open Terminal. O"), "Open Terminal.");
        assert_eq!(tidy("Hey. Go, go, go! No. No. Stop it."), "Hey. Go, go, go! No. No. Stop it.");
        assert_eq!(tidy("Skip this. Louder. Louder. Louder. Louder. Thanks."), "Skip this. Louder. Thanks.");
    }

    #[test]
    fn looks_only_as_far_as_you_talked() {
        assert_eq!([1, 5, 25, 40].map(|s| window(&vec![0; 32_000 * s])), [768, 768, 1408, 0]);
    }

    fn hiss(loud: i32, tenths: usize) -> Vec<u8> {
        (0..1600 * tenths as i32).flat_map(|i| ((((i.wrapping_mul(7919) % 200) - 100) * loud / 100) as i16).to_le_bytes()).collect()
    }

    #[test]
    fn stops_by_himself_when_you_are_done() {
        let play = |parts: &[(i32, usize)]| {
            let mut p = Patience::default();
            let all: Vec<u8> = parts.iter().flat_map(|(loud, n)| hiss(*loud, *n)).collect();
            all.chunks(BIT).position(|s| p.over(s)).map(|t| t + 1)
        };
        assert_eq!(play(&[(50, 10), (4000, 20), (50, 30)]), Some(43));
        assert_eq!(play(&[(50, 100)]), Some(61));
        // A microphone that sends nothing while nobody speaks. The first word counts.
        assert_eq!(play(&[(0, 12), (4000, 20), (0, 30)]), Some(45));
        // A pause for breath is not the end.
        assert_eq!(play(&[(50, 5), (4000, 10), (50, 9), (4000, 10), (50, 5)]), None);
    }

    #[test]
    fn a_fan_is_not_a_voice() {
        assert!(!has_voice(&hiss(600, 30)) && !has_voice(&hiss(3, 30)) && !has_voice(&[]));
        assert!(has_voice(&[hiss(100, 8), hiss(4000, 6), hiss(100, 8)].concat()));
        let full: Vec<u8> = [i16::MIN, i16::MAX].iter().flat_map(|s| s.to_le_bytes()).collect();
        assert_eq!(louder(&full), full);
    }
}

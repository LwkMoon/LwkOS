//! His ears. You press the keys, or say the words that wake him, and what you say is
//! turned into words on this PC. The sound only is in the memory for that moment. It
//! is never on a disk and never leaves the computer.
//!
//! He has two pairs. The quick ones, in `quick.rs`, are always there. The sharp ones,
//! whisper.cpp, are a download. They take longer and look again at everything that is
//! more than a short wish.
//!
//! He starts to work out what you said at the first short pause. If you go on, he
//! starts over, and if that was all, he already knows.
//!
//! For the words that wake him he has to listen all the time. So that is off
//! until you want it, can rest on battery, and the gold light in the menu bar
//! shows it. Only when somebody speaks does he try to understand anything.

use crate::load::Thing;
use crate::pc::{self, folder, said};
use crate::{mouth, quick, who};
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
const WORDS: Thing = Thing {
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin",
    size: 59_721_011,
    sha: "4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f",
};
/// The kind of thing people say to him, so it picks "disk" over "disc".
const HINT: &str = "What is eating my disk? Skip this song, volume to 30. Open Chrome.";

const RATE: usize = 16_000;
/// A tenth of a second.
const BIT: usize = RATE / 5;
const LONGEST: Duration = Duration::from_secs(60);
/// His name and the words around it fit into this.
const FRONT: usize = BIT * 28;
/// An empty room with a laptop fan stays under this.
const QUIET: f32 = 90.0;

/// He is taking down what you say.
static HELD: AtomicBool = AtomicBool::new(false);
/// Nobody holds anything, so he works out for himself when you are done.
static ALONE: AtomicBool = AtomicBool::new(false);
/// What you say is typed into the app in front.
static TYPES: AtomicBool = AtomicBool::new(false);
/// He learns how your voice sounds.
static LEARNS: AtomicBool = AtomicBool::new(false);
/// He was called, so nobody had to touch the PC. Then the voice has to be yours.
static CALLED: AtomicBool = AtomicBool::new(false);
/// A question is open, and you may say yes or no to it.
static ANSWERS: AtomicU64 = AtomicU64::new(0);
/// It was not meant for him. Forget it.
static NEVER: AtomicBool = AtomicBool::new(false);
static LEVEL: AtomicU32 = AtomicU32::new(0);

fn heard(kind: &str, text: &str) {
    // A lesson is read from his menu, and nobody waits for an answer.
    let who = if LEARNS.load(Relaxed) { "lesson" } else { "heard" };
    crate::tell_later(who, json!({ "kind": kind, "text": text }));
}

fn model() -> PathBuf {
    folder().join("ears/words.bin")
}

pub fn sharp() -> bool {
    Path::new(PROGRAM).is_file() && WORDS.there(&model())
}

pub fn ready() -> bool {
    quick::there() || sharp()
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
    begin(alone, types, false, false, None);
}

/// One sentence, so that he gets to know your voice.
pub fn learn() {
    begin(true, false, true, false, None);
}

/// `mic` is one that is open already, with everything since his name still in it.
fn begin(alone: bool, types: bool, learns: bool, called: bool, mic: Option<Mic>) {
    if HELD.swap(true, Relaxed) {
        return close(false);
    }
    if !ready() && !learns {
        HELD.store(false, Relaxed);
        return heard("deaf", "");
    }
    ALONE.store(alone, Relaxed);
    TYPES.store(types, Relaxed);
    LEARNS.store(learns, Relaxed);
    CALLED.store(called, Relaxed);
    NEVER.store(false, Relaxed);
    mouth::shut();
    if !learns {
        crate::tell_later("hold", json!(true));
    }
    quick::warm();
    thread::spawn(move || {
        // Reads the model once while you are still talking, so a slow disk costs no time afterwards.
        thread::spawn(|| fs::File::open(model()).and_then(|mut f| std::io::copy(&mut f, &mut std::io::sink())));
        let tape = record(mic);
        HELD.store(false, Relaxed);
        LEVEL.store(0, Relaxed);
        if !LEARNS.load(Relaxed) {
            crate::tell_later("hold", json!(false));
        }
        match tape {
            _ if NEVER.load(Relaxed) => heard("never", ""),
            None => heard("nomic", ""),
            Some((tape, _)) if !has_voice(&tape) => heard("silence", ""),
            Some((tape, _)) if LEARNS.load(Relaxed) => {
                let mine = trim(&tape);
                let well = if mine.len() < 32_000 { Err("short") } else { who::learn(mine) };
                heard("learned", &well.map_or_else(str::to_string, |n| n.to_string()));
            }
            Some((tape, _)) if CALLED.load(Relaxed) && who::you(trim(&tape)) == Some(false) => heard("never", ""),
            Some((tape, early)) => match early.or_else(|| understand(&louder(&tape), HINT)) {
                Some(text) if text.is_empty() => heard("silence", ""),
                Some(text) if TYPES.load(Relaxed) => {
                    crate::tell_later("typed", json!(pc::put(&text)));
                }
                Some(text) => heard("words", &text),
                None => heard("deaf", ""),
            },
        }
    });
}

/// What was said so far, worked out while he still listens.
#[derive(Default)]
struct Early(Option<thread::JoinHandle<Option<String>>>);

impl Early {
    /// The same for what may be his name. Most of what is said in a room is not for him, and
    /// then the quick ears are enough.
    fn call(&mut self, tape: &[u8], hint: &str, words: &str) {
        if self.0.is_none() {
            let (tape, hint, words) = (louder(tape), hint.to_string(), words.to_string());
            self.0 = Some(thread::spawn(move || {
                // His name comes first, so the beginning tells whether the rest is for him. In a room where people
                // talk, this is most of what the quick ears have to do.
                if tape.len() > FRONT + FRONT / 3 {
                    let first = quick::hear(&tape[..FRONT], &words);
                    if let Some(first) = first.filter(|f| !maybe(&f.text, &words) && !maybe(&f.english, &words)) {
                        return Some(first.text);
                    }
                }
                let Some(first) = quick::hear(&tape, &words) else { return whisper(&tape, &hint) };
                if first.urdu {
                    return Some(named(&first, &words));
                }
                let text = first.text;
                let sure = called(&text, &words).is_some_and(|rest| rest.is_empty() || whole(&rest));
                if sure || !sharp() || !maybe(&text, &words) {
                    return Some(text);
                }
                whisper(&tape, &hint).or(Some(text))
            }));
        }
    }

    fn begin(&mut self, tape: &[u8], hint: &str) {
        if self.0.is_none() {
            let (tape, hint) = (louder(tape), hint.to_string());
            self.0 = Some(thread::spawn(move || understand(&tape, &hint)));
        }
    }

    fn ready(&self) -> bool {
        self.0.as_ref().is_some_and(thread::JoinHandle::is_finished)
    }

    fn take(&mut self) -> Option<String> {
        self.0.take()?.join().ok()?
    }
}

/// A short wish that can't go on. Then there is nothing to wait for.
fn whole(text: &str) -> bool {
    let text = plain(text);
    let words: Vec<&str> = text.split(' ').collect();
    let (Some(first), Some(last)) = (words.first(), words.last()) else { return false };
    let begins = [
        "open",
        "close",
        "start",
        "play",
        "pause",
        "skip",
        "next",
        "previous",
        "stop",
        "mute",
        "unmute",
        "volume",
        "louder",
        "quieter",
        "brighter",
        "darker",
        "brightness",
        "turn",
        "lock",
        "screenshot",
        "take",
        "yes",
        "no",
        "cancel",
        "send",
        "show",
        "hide",
    ];
    let goes_on = [
        "open",
        "close",
        "start",
        "turn",
        "volume",
        "brightness",
        "on",
        "off",
        "the",
        "a",
        "my",
        "to",
        "and",
        "in",
        "with",
        "for",
        "take",
        "show",
        "hide",
        "at",
        "of",
    ];
    let alone = ["turn on", "turn off", "volume to", "play the"];
    // "turn it off" is whole, "turn off" is not.
    let open = goes_on.contains(last) && !(words.len() > 2 && matches!(*last, "on" | "off"));
    words.len() <= 6 && begins.contains(first) && !open && !alone.contains(&text.as_str())
}

/// Without the silence before and after.
fn trim(sound: &[u8]) -> &[u8] {
    const PART: usize = 960;
    let parts: Vec<f32> = sound.chunks_exact(PART).map(volume).collect();
    let mut sorted = parts.clone();
    sorted.sort_by(f32::total_cmp);
    let Some(floor) = sorted.get(sorted.len() / 5) else { return sound };
    let line = (floor * 2.5).max(QUIET);
    let (Some(a), Some(b)) = (parts.iter().position(|v| *v > line), parts.iter().rposition(|v| *v > line)) else { return sound };
    &sound[a.saturating_sub(2) * PART..((b + 3) * PART).min(sound.len())]
}

// ---- Yes and no ------------------------------------------------------------------

/// What an answer to a question means. Anything else is no answer.
fn answers(text: &str) -> Option<bool> {
    let text = plain(text);
    let text = text.strip_suffix(" please").unwrap_or(&text);
    let yes = [
        "yes",
        "yeah",
        "yep",
        "yup",
        "sure",
        "yes send it",
        "yes do it",
        "send it",
        "do it",
        // What "do it" turns into when it is said quickly.
        "you do it",
        "you send it",
        "go ahead",
        "yes go ahead",
        "okay send it",
        "ok send it",
        "okay do it",
        "ok do it",
        "yes yes",
        "yeah send it",
        "yeah do it",
        "yes sure",
        "yes you can",
        "haan",
        "han",
        "haan haan",
        "haan ji",
        "ji haan",
        "haan bhejo",
        "haan bhej do",
        "haan karo",
        "haan kar do",
        "haan theek hai",
        "bhej do",
        "kar do",
        "theek hai",
        "thik hai",
        "bilkul",
    ];
    let no = [
        "no",
        "nope",
        "nah",
        "no no",
        "don t",
        "no don t",
        "don t send it",
        "don t do it",
        "no don t send it",
        "stop",
        "cancel",
        "cancel it",
        "no thanks",
        "no thank you",
        "no stop",
        "leave it",
        "nahi",
        "nahin",
        "nahi nahi",
        "nahi mat bhejo",
        "nahi mat karo",
        "mat bhejo",
        "mat karo",
        "rehne do",
        "ruko",
        "ruk jao",
        "never mind",
    ];
    // "No, don't do it" is two of them in a row, as long as both mean the same.
    let twice = |all: &[&str]| {
        all.contains(&text)
            || all.iter().any(|a| text.strip_prefix(a).is_some_and(|rest| rest.starts_with(' ') && all.contains(&rest.trim())))
    };
    match (twice(&yes), twice(&no)) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// Listens for a yes or a no for as long as the question is open. Only a voice he knows counts.
pub fn answer(on: bool) {
    let round = if on && ready() && who::knows() { crate::brain::number() } else { 0 };
    ANSWERS.store(round, Relaxed);
    if round == 0 {
        return;
    }
    thread::spawn(move || {
        let still = || ANSWERS.load(Relaxed) == round;
        let until = Instant::now() + Duration::from_secs(120);
        while still() && Instant::now() < until {
            let Some(mut mic) = Mic::new() else { break };
            let (mut patience, mut tape, mut quiet, mut spoke) = (Patience::default(), Vec::new(), 0, 0);
            while still() && Instant::now() < until && !HELD.load(Relaxed) {
                let Some(bit) = mic.bit() else { break };
                // What he says himself is no answer.
                if mouth::talking() {
                    (tape, quiet, spoke) = (Vec::new(), 0, 0);
                    continue;
                }
                let voice = patience.voice(&bit);
                tape.extend_from_slice(&bit);
                (spoke, quiet) = if voice { (spoke + 1, 0) } else { (spoke, quiet + 1) };
                if spoke == 0 {
                    let from = tape.len().saturating_sub(BIT * 4);
                    tape.drain(..from);
                } else if quiet >= 4 {
                    let said = std::mem::take(&mut tape);
                    let long = std::mem::take(&mut spoke);
                    // Answers are short.
                    if !(2..=30).contains(&long) {
                        continue;
                    }
                    let Some(text) = understand(&louder(&said), "Yes. No. Yes, send it. No, don't. Yes, do it.") else { continue };
                    if std::env::var_os("LWK_TALK").is_some() {
                        eprintln!("lwkbuddy: heard the answer {text:?}");
                    }
                    if text.is_empty() || !still() || !who::surely(trim(&said)) {
                        continue;
                    }
                    let what = answers(&text);
                    crate::tell_later("answer", json!({ "yes": what, "text": text }));
                }
            }
            drop(mic);
            thread::sleep(Duration::from_millis(300));
        }
    });
}

/// Stops the program when this is left, however that happens.
pub struct Mic(Child, ChildStdout);

impl Drop for Mic {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The microphone to take, if the usual one is not good. Earphones without a wire can only hear when they stop
/// sounding good, and then they often hear nothing but crackling. The one in the PC is better for both.
fn other_mic(dump: &str) -> Option<String> {
    let all: Value = serde_json::from_str(dump).ok()?;
    let all = all.as_array()?;
    let usual =
        all.iter().filter(|o| o["type"] == "PipeWire:Interface:Metadata").flat_map(|o| o["metadata"].as_array().into_iter().flatten());
    let usual = usual.filter(|m| m["key"] == "default.audio.source").find_map(|m| m["value"]["name"].as_str())?;
    if !usual.starts_with("bluez") {
        // Said by name, it stays when earphones come later.
        return Some(usual.into());
    }
    let props = all.iter().map(|o| &o["info"]["props"]).filter(|p| p["media.class"] == "Audio/Source");
    let own = props.filter(|p| p["node.name"].as_str().is_some_and(|n| n.starts_with("alsa_input")));
    own.max_by_key(|p| p["priority.session"].as_i64().unwrap_or(0)).and_then(|p| p["node.name"].as_str()).map(Into::into)
}

impl Mic {
    pub fn new() -> Option<Self> {
        let dump = Command::new("pw-dump").stdin(Stdio::null()).stderr(Stdio::null()).output().ok();
        let which = dump.and_then(|d| other_mic(&String::from_utf8_lossy(&d.stdout)));
        let mut child = Command::new("pw-record")
            .args(which.iter().flat_map(|name| ["--target", name.as_str()]))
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

    /// A tenth of a second.
    pub fn tenth(&mut self) -> Option<Vec<u8>> {
        self.bit()
    }

    fn bit(&mut self) -> Option<Vec<u8>> {
        let mut bit = vec![0; BIT];
        self.1.read_exact(&mut bit).ok().map(|()| bit)
    }
}

/// What was said, and the words if he knows them already. `None`: there is no microphone.
fn record(open: Option<Mic>) -> Option<(Vec<u8>, Option<String>)> {
    // Without a microphone PipeWire waits for one, and it would never end.
    if said("wpctl", &["inspect", "@DEFAULT_AUDIO_SOURCE@"]).is_none_or(|t| t.trim().is_empty()) {
        return None;
    }
    let (mut mic, start, mut tape, mut patience, mut more) = (open.or_else(Mic::new)?, Instant::now(), Vec::new(), Patience::default(), 3);
    let (mut early, mut known) = (Early::default(), None);
    // People let go a moment before they finish the last word.
    while more > 0 {
        let bit = mic.bit()?;
        LEVEL.store((volume(&bit) / 32768.0 * 6.0).min(1.0).to_bits(), Relaxed);
        tape.extend_from_slice(&bit);
        if ALONE.load(Relaxed) {
            let over = patience.over(&bit);
            if patience.spoke && !LEARNS.load(Relaxed) {
                match patience.quiet {
                    0 => early = Early::default(),
                    4 => early.begin(&tape, HINT),
                    _ => {}
                }
                // "Skip this song" is all there is to it. Writing down for you is different: people think in between.
                if patience.quiet >= 4 && !TYPES.load(Relaxed) && early.ready() {
                    let text = early.take();
                    if text.as_deref().is_some_and(whole) {
                        return Some((tape, text));
                    }
                    known = text;
                }
            }
            if patience.quiet == 0 {
                known = None;
            }
            if over {
                let text = known.or_else(|| early.take());
                return Some((tape, text));
            }
        }
        if !HELD.load(Relaxed) || start.elapsed() > LONGEST {
            more -= 1;
        }
    }
    Some((tape, None))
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
        self.quiet >= if self.spoke { 11 } else { 60 }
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

/// Urdu with his name in front, the way you wrote the name. The Urdu ears spell it as they like, so
/// when only the English ones know it, it takes the place of as many words.
fn named(heard: &quick::Heard, words: &str) -> String {
    if called(&heard.text, words).is_some() || called(&heard.english, words).is_none() {
        return heard.text.clone();
    }
    let rest: Vec<&str> = heard.text.split_whitespace().skip(words.split_whitespace().count()).collect();
    format!("{words}, {}", rest.join(" "))
}

/// None when he could not listen at all. An empty answer means there were no words.
fn understand(sound: &[u8], hint: &str) -> Option<String> {
    let Some(first) = quick::hear(sound, "") else { return whisper(sound, hint) };
    // A short wish that makes sense needs no second look, and the sharp ears only know English.
    if first.urdu || whole(&first.text) || !sharp() {
        return Some(first.text);
    }
    whisper(sound, hint).or(Some(first.text))
}

fn whisper(sound: &[u8], hint: &str) -> Option<String> {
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
    quick::widen(quick::wide());
    let Ok(all) = fs::read(file) else { return println!("no such file") };
    let sound = all.get(44..).unwrap_or_default();
    println!("{:.1} s, a voice: {}", sound.len() as f32 / 32_000.0, has_voice(sound));
    let sound = louder(sound);
    for (name, ears) in [("quick", true), ("sharp", false), ("quick again", true)] {
        let start = Instant::now();
        let words = if ears { quick::hear(&sound, "").map(|h| h.text) } else { whisper(&sound, HINT) };
        println!("{name}: {words:?} in {} ms", start.elapsed().as_millis());
    }
    println!("words: {:?}", understand(&sound, HINT));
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
    call(said, wake, 0)
}

/// Close enough to his name to listen again with the sharp ears.
fn maybe(said: &str, wake: &str) -> bool {
    // "Hey man" may have been "hey buddy": the quick ears get the short first word right, and guess the next one.
    let (said, wake) = (plain(said), plain(wake));
    let first = |t: &str| t.split(' ').next().map(str::to_string);
    call(&said, &wake, 2).is_some() || (wake.contains(' ') && first(&said) == first(&wake))
}

fn call(said: &str, wake: &str, more: usize) -> Option<String> {
    let (wake, all) = (plain(wake), plain(said));
    let words: Vec<&str> = all.split(' ').collect();
    let (long, most) = (wake.split(' ').count(), wake.replace(' ', "").chars().count() / 4);
    let tight = wake.replace(' ', "");
    // "hey lwk" may be heard as one word, or as three.
    let near = (long.saturating_sub(1).max(1)..=(long + 1).min(words.len())).map(|n| (apart(&words[..n].concat(), &tight), n));
    let (off, n) = near.min_by_key(|(off, n)| (*off, n.abs_diff(long)))?;
    if off > most + more {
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
        if HELD.load(Relaxed) || ANSWERS.load(Relaxed) != 0 || !(wake.battery || plugged()) {
            thread::sleep(Duration::from_millis(500));
            continue;
        }
        follow(&wake.words, || on() && !HELD.load(Relaxed) && ANSWERS.load(Relaxed) == 0);
        thread::sleep(Duration::from_millis(300));
    }
}

/// People stop for a moment after his name. What came before the pause stays for a while, because on
/// its own it may have been misheard.
#[derive(Default)]
struct Pieces {
    /// Where the last piece begins.
    start: usize,
    /// 0: all of it is looked at, 1: only the last piece, 2: neither was for him.
    look: u8,
}

impl Pieces {
    /// Somebody goes on after a break of `quiet` tenths of a second. Gives how much from the front is too long ago.
    fn go_on(&mut self, long: usize, quiet: u32) -> usize {
        self.look = 0;
        if quiet < 4 {
            return 0;
        }
        self.start = long.saturating_sub(BIT * 6);
        // His name comes first. What began long ago was not it.
        if self.start > BIT * 25 { std::mem::take(&mut self.start) } else { 0 }
    }

    /// Where to look next.
    fn from(&self) -> usize {
        if self.look == 1 { self.start } else { 0 }
    }

    /// That was nothing for him.
    fn no(&mut self) {
        self.look = if self.look == 0 && self.start > 0 { 1 } else { 2 };
    }
}

/// Listens until something changes. Nothing is kept but the last sentence.
fn follow(words: &str, on: impl Fn() -> bool) {
    let Some(mut mic) = Mic::new() else { return thread::sleep(Duration::from_secs(5)) };
    let (mut patience, mut tape, mut quiet, mut spoke, mut count) = (Patience::default(), Vec::new(), 0, 0, 0u32);
    let hint = format!("{words}, what is playing? {words}. {HINT}");
    let (mut early, mut pieces) = (Early::default(), Pieces::default());
    while on() {
        let Some(bit) = mic.bit() else { return };
        // He does not listen to himself.
        if mouth::talking() {
            (tape, quiet, spoke, early, pieces) = (Vec::new(), 0, 0, Early::default(), Pieces::default());
            continue;
        }
        let voice = patience.voice(&bit);
        tape.extend_from_slice(&bit);
        count += 1;
        if voice {
            if spoke > 0 {
                tape.drain(..pieces.go_on(tape.len(), quiet));
            }
            (spoke, quiet, early) = (spoke + 1, 0, Early::default());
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
        let (long, few) = (tape.len() / BIT, spoke < 3);
        if quiet < 4 && long < 120 {
            continue;
        }
        // Who talks for twelve seconds without a break is talking to somebody else.
        if few || long >= 120 || !has_voice(&tape) {
            if quiet >= 8 || long >= 120 {
                (tape, quiet, spoke, early, pieces) = (Vec::new(), 0, 0, Early::default(), Pieces::default());
            }
            continue;
        }
        if pieces.look == 2 {
            if quiet >= 9 {
                (tape, quiet, spoke, pieces) = (Vec::new(), 0, 0, Pieces::default());
            }
            continue;
        }
        early.call(&tape[pieces.from()..], &hint, words);
        if !early.ready() {
            continue;
        }
        let heard = early.take();
        if std::env::var_os("LWK_TALK").is_some() {
            eprintln!("lwkbuddy: heard {heard:?} after {quiet}, from {}", pieces.from());
        }
        let rest = heard.and_then(|t| called(&t, words));
        // Not for him, or not all of it yet: then he waits whether more comes.
        let Some(rest) = rest else {
            pieces.no();
            continue;
        };
        tape.drain(..pieces.from());
        pieces = Pieces::default();
        if !rest.is_empty() && quiet < 8 && !whole(&rest) {
            // He knows the words already. Silence for a moment longer, and they count.
            let mut more = Vec::new();
            let mut went_on = false;
            for _ in quiet..8 {
                let Some(bit) = mic.bit() else { return };
                went_on |= patience.voice(&bit);
                more.extend_from_slice(&bit);
                if went_on {
                    break;
                }
            }
            tape.extend(more);
            if went_on {
                (quiet, spoke) = (0, spoke + 1);
                continue;
            }
        }
        let mine = who::you(trim(&tape)) != Some(false);
        (tape, quiet, spoke) = (Vec::new(), 0, 0);
        if !mine {
            crate::tell_later("stranger", Value::Null);
            continue;
        }
        if rest.is_empty() {
            crate::tell_later("called", json!(""));
            // People go right on after his name. A microphone that opens only now would miss it.
            return begin(true, false, false, true, Some(mic));
        }
        crate::tell_later("called", json!(rest));
    }
}

// ---- Getting the model -----------------------------------------------------------

/// Downloads it once, when it is asked for, and checks it.
pub fn get() -> Result<Value, String> {
    if !Path::new(PROGRAM).is_file() {
        return Err("the listening program is missing".into());
    }
    WORDS.fetch(&model(), |p| crate::tell_later("ears", json!(p))).map(|()| Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earphones_stay_earphones() {
        let dump = |usual: &str, own: bool| {
            let node = |name: &str, class: &str, first: i64| json!({ "type": "PipeWire:Interface:Node", "info": { "props": { "media.class": class, "node.name": name, "priority.session": first } } });
            let mut all = vec![
                json!({ "type": "PipeWire:Interface:Metadata", "metadata": [{ "key": "default.audio.sink", "value": { "name": "x" } }, { "key": "default.audio.source", "value": { "name": usual } }] }),
                node("bluez_input.AA", "Audio/Source", 2010),
                node("alsa_output.pci", "Audio/Sink", 1000),
            ];
            if own {
                all.extend([node("alsa_input.webcam", "Audio/Source", 1900), node("alsa_input.pci", "Audio/Source", 2000)]);
            }
            json!(all).to_string()
        };
        assert_eq!(other_mic(&dump("bluez_input.AA", true)).as_deref(), Some("alsa_input.pci"));
        assert_eq!(other_mic(&dump("alsa_input.webcam", true)).as_deref(), Some("alsa_input.webcam"));
        // Nothing else is there, or nothing is known.
        assert_eq!((other_mic(&dump("bluez_input.AA", false)), other_mic("")), (None, None));
    }

    #[test]
    fn a_pause_after_his_name() {
        // "hey buddy" was misheard, and the wish comes half a second later.
        let mut p = Pieces::default();
        p.no();
        assert_eq!((p.look, p.from()), (2, 0));
        assert_eq!(p.go_on(BIT * 15, 5), 0);
        assert_eq!((p.look, p.from()), (0, 0), "first all of it");
        p.no();
        assert_eq!((p.look, p.from()), (1, BIT * 9), "then only the new piece");
        p.no();
        assert_eq!(p.look, 2);
        // A break inside a word is none.
        assert_eq!((p.go_on(BIT * 20, 1), p.look, p.start), (0, 0, BIT * 9));
        // After a longer sentence only the new piece stays.
        assert_eq!((p.go_on(BIT * 50, 6), p.start), (BIT * 44, 0));
    }

    #[test]
    fn his_name_counts_in_urdu_too() {
        let heard = |text: &str, english: &str| quick::Heard { text: text.into(), urdu: true, english: english.into() };
        let rest = |text, english| called(&named(&heard(text, english), "hey buddy"), "hey buddy");
        assert_eq!(rest("hey buddy, awaz kam karo.", "Hey buddy, our cam.").as_deref(), Some("awaz kam karo."));
        assert_eq!(rest("he wadi awaz kam karo.", "Hey buddy, our cam.").as_deref(), Some("awaz kam karo."));
        assert_eq!(rest("aaj mausam kaisa hai", "Edge mouse some."), None);
    }

    #[test]
    fn a_name_he_half_heard_is_worth_a_second_look() {
        assert!(maybe("Hey Birdie, skip this song", "hey buddy") && called("Hey Birdie, skip this song", "hey buddy").is_none());
        assert!(!maybe("So I told her about the weather", "hey buddy") && !maybe("", "hey buddy"));
    }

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
        // Worth a second listen, or not.
        assert!(maybe("Hey man, turn on second.", "hey buddy") && maybe("He buddy turn on", "hey buddy"));
        assert!(!maybe("Okay man, turn it on", "hey buddy") && !maybe("They are here", "hey buddy"));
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
        assert_eq!(play(&[(50, 10), (4000, 20), (50, 30)]), Some(41));
        assert_eq!(play(&[(50, 100)]), Some(61));
        // A microphone that sends nothing while nobody speaks. The first word counts.
        assert_eq!(play(&[(0, 12), (4000, 20), (0, 30)]), Some(43));
        // A pause for breath is not the end.
        assert_eq!(play(&[(50, 5), (4000, 10), (50, 9), (4000, 10), (50, 5)]), None);
    }

    #[test]
    fn a_short_wish_needs_no_pause() {
        for s in ["Skip this song.", "Open Spotify.", "Turn the lights off.", "Volume to 30.", "Yes.", "Take a screenshot"] {
            assert!(whole(s), "{s}");
        }
        for s in [
            "Open",
            "Turn on",
            "Turn off the",
            "Volume to",
            "What is eating my disk?",
            "Send Ali a message that I will be there at nine",
            "Open the",
            "and",
        ] {
            assert!(!whole(s), "{s}");
        }
    }

    #[test]
    fn yes_is_yes_and_no_is_no() {
        assert!(
            ["Yes.", "Yes, send it!", "Yeah", "Do it, please.", "Go ahead", "Yes, you do it."].iter().all(|s| answers(s) == Some(true))
        );
        assert!(["Haan.", "Haan, bhej do", "Ji haan", "Theek hai"].iter().all(|s| answers(s) == Some(true)));
        assert!(["Nahi.", "Nahi, mat bhejo", "Ruk jao"].iter().all(|s| answers(s) == Some(false)));
        // Somebody laughs.
        assert!(["Ha", "Ha ha", "Haan to kal chalte hain", "Haan nahi"].iter().all(|s| answers(s).is_none()));
        assert!(["No.", "No, don't.", "Cancel it", "Stop", "Don't send it."].iter().all(|s| answers(s) == Some(false)));
        assert!(
            ["", "Yes and then he said no", "I know", "Yesterday", "You", "Will you do it", "No, you do it", "No, send it to Ali instead"]
                .iter()
                .all(|s| answers(s).is_none())
        );
    }

    #[test]
    fn cuts_the_silence_off() {
        let all = [hiss(50, 10), hiss(4000, 10), hiss(50, 20)].concat();
        let cut = trim(&all).len() / BIT;
        assert!((10..=13).contains(&cut), "{cut}");
        assert!(trim(&[]).is_empty());
    }

    #[test]
    fn a_fan_is_not_a_voice() {
        assert!(!has_voice(&hiss(600, 30)) && !has_voice(&hiss(3, 30)) && !has_voice(&[]));
        assert!(has_voice(&[hiss(100, 8), hiss(4000, 6), hiss(100, 8)].concat()));
        let full: Vec<u8> = [i16::MIN, i16::MAX].iter().flat_map(|s| s.to_le_bytes()).collect();
        assert_eq!(louder(&full), full);
    }
}

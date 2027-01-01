//! His voice. What he says is turned into sounds and then into a voice, all of it on this PC.
//!
//! It is off until you want it. The voice is fetched once, and it sleeps a minute after the last word.

use crate::load::Thing;
use crate::pc::folder;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

pub const PROGRAM: &str = "/usr/lib/lwkbuddy/lwk-voice";
const ASLEEP: Duration = Duration::from_secs(60);
/// More than this nobody wants to hear in one go.
const MOST: usize = 700;

pub struct Voice {
    id: &'static str,
    name: &'static str,
    /// How it is pronounced: the voice of espeak it was taught with.
    way: &'static str,
    how: [&'static str; 2],
    thing: Thing,
}

/// Made by the Piper project out of recordings that anybody may use.
const VOICES: [Voice; 6] = [
    Voice {
        id: "ljspeech",
        name: "LJ",
        way: "en",
        how: ["0.667", "0.333"],
        thing: Thing {
            url: "https://huggingface.co/rhasspy/piper-voices/resolve/8d2c956a41f53fda9e69322732b123196795ab29/en/en_US/ljspeech/medium/en_US-ljspeech-medium.onnx",
            size: 63_531_379,
            sha: "6f52a751e2349abe7a76735eb09dc1875298c77ea2342ffd2fef79ff81b87f22",
        },
    },
    Voice {
        id: "kristin",
        name: "Kristin",
        way: "en",
        how: ["0.667", "0.8"],
        thing: Thing {
            url: "https://huggingface.co/rhasspy/piper-voices/resolve/8d2c956a41f53fda9e69322732b123196795ab29/en/en_US/kristin/medium/en_US-kristin-medium.onnx",
            size: 63_531_379,
            sha: "5849957f929cbf720c258f8458692d6103fff2f0e3d3b19c8259474bb06a18d4",
        },
    },
    Voice {
        id: "alba",
        name: "Alba",
        way: "en-gb-x-rp",
        how: ["0.5", "0.333"],
        thing: Thing {
            url: "https://huggingface.co/rhasspy/piper-voices/resolve/8d2c956a41f53fda9e69322732b123196795ab29/en/en_GB/alba/medium/en_GB-alba-medium.onnx",
            size: 63_221_984,
            sha: "1f9da809b6da1ef4190bb5dd6cce4f4af803274539e9cf9e0693085150bac3d7",
        },
    },
    Voice {
        id: "cori",
        name: "Cori",
        way: "en-gb-x-rp",
        how: ["0.5", "0.333"],
        thing: Thing {
            url: "https://huggingface.co/rhasspy/piper-voices/resolve/8d2c956a41f53fda9e69322732b123196795ab29/en/en_GB/cori/medium/en_GB-cori-medium.onnx",
            size: 63_221_984,
            sha: "2e0a55e140de672aa19b182602b407607bd2e6c35fc6020c0b1516053c02e995",
        },
    },
    Voice {
        id: "jenny_dioco",
        name: "Jenny",
        way: "en-gb-x-rp",
        how: ["0.5", "0.333"],
        thing: Thing {
            url: "https://huggingface.co/rhasspy/piper-voices/resolve/8d2c956a41f53fda9e69322732b123196795ab29/en/en_GB/jenny_dioco/medium/en_GB-jenny_dioco-medium.onnx",
            size: 63_221_984,
            sha: "62ba183a504cfcd8816ec1b50ee856ed318ccc9dd22fd0bedd7d839c95dfa20e",
        },
    },
    Voice {
        id: "joe",
        name: "Joe",
        way: "en-us",
        how: ["0.5", "0.333"],
        thing: Thing {
            url: "https://huggingface.co/rhasspy/piper-voices/resolve/8d2c956a41f53fda9e69322732b123196795ab29/en/en_US/joe/medium/en_US-joe-medium.onnx",
            size: 63_221_984,
            sha: "abf4b998e34045cbd00eaf050de2de620f81ded6eb8b85a24b022a1c2b3f08d2",
        },
    },
];

impl Voice {
    fn at(&self) -> PathBuf {
        folder().join("voice").join(format!("{}.onnx", self.id))
    }

    fn there(&self) -> bool {
        self.thing.there(&self.at())
    }
}

fn of(id: &str) -> &'static Voice {
    VOICES.iter().find(|v| v.id == id).unwrap_or(&VOICES[0])
}

pub fn state() -> Value {
    json!(VOICES.iter().map(|v| json!({ "id": v.id, "name": v.name, "there": v.there() })).collect::<Vec<_>>())
}

pub fn get(id: &str) -> Result<(), String> {
    if !Path::new(PROGRAM).is_file() {
        return Err("the speaking program is missing".into());
    }
    let voice = of(id);
    voice.thing.fetch(&voice.at(), |p| crate::tell_later("voice", json!({ "id": voice.id, "percent": p })))
}

pub fn forget(id: &str) {
    shut();
    *engine() = None;
    let _ = fs::remove_file(of(id).at());
}

/// True while he talks, so that he does not listen to himself.
static TALKING: AtomicBool = AtomicBool::new(false);

pub fn talking() -> bool {
    TALKING.load(Relaxed)
}

// ---- What is said ---------------------------------------------------------------

struct Words {
    round: u64,
    text: String,
    voice: &'static Voice,
    /// 1 is the voice as it is.
    pitch: f32,
    /// Without any sharp sounds.
    soft: bool,
    /// From 0 to 1.
    loud: f32,
}

/// Goes up when he has to stop. Words from before that are not said anymore.
static ROUND: AtomicU64 = AtomicU64::new(1);
static PLAYER: Mutex<Option<Child>> = Mutex::new(None);

fn player() -> MutexGuard<'static, Option<Child>> {
    PLAYER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Says it, after what he is saying already.
pub fn say(args: &Value) -> bool {
    static MOUTH: OnceLock<Mutex<Sender<Words>>> = OnceLock::new();
    let voice = of(args["voice"].as_str().unwrap_or_default());
    if !voice.there() || !Path::new(PROGRAM).is_file() {
        return false;
    }
    let number = |k: &str, or: f64| args[k].as_f64().unwrap_or(or) as f32;
    let words = Words {
        round: ROUND.load(Relaxed),
        text: args["text"].as_str().unwrap_or_default().chars().take(MOST).collect(),
        voice,
        pitch: number("pitch", 1.0).clamp(0.8, 1.4),
        soft: args["soft"] == true,
        loud: number("loud", 0.7).clamp(0.05, 1.0),
    };
    let mouth = MOUTH.get_or_init(|| {
        let (send, hear) = channel::<Words>();
        thread::spawn(move || {
            let mut next = hear.recv();
            while let Ok(first) = next {
                let round = first.round;
                let mut now = Some(first);
                let mut out = None;
                // More of the same answer may still be on its way.
                while let Some(words) = now.take() {
                    if words.round == ROUND.load(Relaxed) {
                        speak(&words, &mut out);
                    }
                    now = match hear.recv_timeout(Duration::from_millis(if out.is_some() { 1200 } else { 0 })) {
                        Ok(w) if w.round == round => Some(w),
                        Ok(w) => {
                            next = Ok(w);
                            break;
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            next = Err(std::sync::mpsc::RecvError);
                            break;
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    };
                }
                drop(out);
                let last = player().take();
                if let Some(mut child) = last {
                    // Until the last word is out. Stopping him does not have to wait for it.
                    while child.try_wait().is_ok_and(|s| s.is_none()) {
                        if ROUND.load(Relaxed) != round {
                            let _ = child.kill();
                        }
                        thread::sleep(Duration::from_millis(30));
                    }
                }
                if TALKING.swap(false, Relaxed) {
                    crate::tell_later("talking", json!(false));
                }
                if next.is_err() {
                    next = hear.recv();
                }
            }
        });
        Mutex::new(send)
    });
    mouth.lock().unwrap_or_else(PoisonError::into_inner).send(words).is_ok()
}

/// Stops in the middle of the word.
pub fn shut() {
    ROUND.fetch_add(1, Relaxed);
    if let Some(mut child) = player().take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn speak(words: &Words, out: &mut Option<ChildStdin>) {
    for sentence in sentences(&words.text) {
        let on = || ROUND.load(Relaxed) == words.round;
        if !on() {
            return;
        }
        let Some(ids) = ids(&sentence, words.voice.way) else { continue };
        let Some(sound) = voiced(words, &ids) else { return };
        if !on() {
            return;
        }
        if out.is_none() {
            let child = Command::new("pw-play")
                .args(["--raw", "--rate", "22050", "--channels", "1", "--format", "s16", "--volume", &format!("{:.2}", words.loud), "-P"])
                .args(["{ node.name = \"lwkbuddy-voice\", application.name = \"Lwk, the buddy\", media.role = \"Communication\" }", "-"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = child else { return };
            *out = child.stdin.take();
            *player() = Some(child);
            TALKING.store(true, Relaxed);
            crate::tell_later("talking", json!(true));
        }
        // A short breath between two sentences.
        let breath = vec![0u8; 22_050 / 5 * 2];
        if let Some(pipe) = out {
            if pipe.write_all(&sound).and_then(|()| pipe.write_all(&breath)).is_err() {
                return;
            }
        }
    }
}

// ---- The voice itself --------------------------------------------------------------

struct Engine {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    key: String,
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
static USED: AtomicU64 = AtomicU64::new(0);

fn engine() -> MutexGuard<'static, Option<Engine>> {
    ENGINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts it before there is anything to say, so that the first word comes sooner.
pub fn warm(args: &Value) {
    let voice = of(args["voice"].as_str().unwrap_or_default());
    let (pitch, soft) = (args["pitch"].as_f64().unwrap_or(1.0) as f32, args["soft"] == true);
    if voice.there() {
        thread::spawn(move || {
            let _ = rise(&mut engine(), voice, pitch, soft);
        });
    }
}

fn rise(engine: &mut Option<Engine>, voice: &Voice, pitch: f32, soft: bool) -> Option<()> {
    let key = format!("{} {pitch:.2} {soft}", voice.id);
    let used = USED.fetch_add(1, Relaxed) + 1;
    if engine.as_ref().is_none_or(|e| e.key != key) {
        *engine = None;
        let mut child = Command::new(PROGRAM)
            .arg("say")
            .arg(voice.at())
            // Spoken slower by as much as it is made higher, so the speed stays the same.
            .args([voice.how[0], &format!("{:.3}", pitch * 1.04), voice.how[1], &format!("{pitch:.3}"), if soft { "6" } else { "3" }])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let (to, from) = (child.stdin.take()?, BufReader::new(child.stdout.take()?));
        *engine = Some(Engine { child, to, from, key });
    }
    // It goes to sleep when nothing was said for a while.
    thread::spawn(move || {
        thread::sleep(ASLEEP);
        if USED.load(Relaxed) == used {
            *self::engine() = None;
        }
    });
    Some(())
}

fn voiced(words: &Words, ids: &str) -> Option<Vec<u8>> {
    let mut engine = engine();
    rise(&mut engine, words.voice, words.pitch, words.soft)?;
    let e = engine.as_mut()?;
    let mut get = || {
        writeln!(e.to, "{ids}")?;
        e.to.flush()?;
        let mut n = [0; 4];
        e.from.read_exact(&mut n)?;
        let mut sound = vec![0; (u32::from_le_bytes(n) as usize).min(22_050 * 120) * 2];
        e.from.read_exact(&mut sound).map(|()| sound)
    };
    let sound: std::io::Result<Vec<u8>> = get();
    if sound.is_err() {
        *engine = None;
    }
    sound.ok()
}

// ---- From letters to sounds ------------------------------------------------------------

/// The number of each sound, the same for all of these voices.
static SOUNDS: LazyLock<HashMap<char, u32>> = LazyLock::new(|| {
    let all: HashMap<String, u32> = serde_json::from_str(include_str!("sounds.json")).unwrap_or_default();
    // Some are written with two signs. Those are said one after the other.
    all.into_iter().filter(|(k, _)| k.chars().count() == 1).filter_map(|(k, v)| Some((k.chars().next()?, v))).collect()
});

/// Written words the way they are said.
fn spoken(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if word.contains("://") || word.starts_with("www.") {
            out += "a link ";
            continue;
        }
        let low = word.to_lowercase();
        let bare = low.trim_matches(|c: char| !c.is_alphanumeric());
        let end = &low[low.rfind(|c: char| c.is_alphanumeric()).map_or(0, |i| i + low[i..].chars().next().map_or(1, char::len_utf8))..];
        // His name is one word, and so is everything that begins with it.
        if let Some(rest) = bare.strip_prefix("lwk") {
            let rest = match rest {
                "os" => " O S",
                "'s" | "s" => "'s",
                "explorer" | "dock" | "store" | "settings" | "monitor" | "vault" | "notch" | "buddy" | "ask" | "shell" | "moon" => {
                    &format!(" {rest}")
                }
                other => other,
            };
            out += &format!("lowkey{rest}{end} ");
            continue;
        }
        let known = match bare {
            "ok" => "okay",
            "pc" => "P C",
            "gb" => "gigabytes",
            "mb" => "megabytes",
            "pls" => "please",
            "btw" => "by the way",
            "idk" => "i don't know",
            "vs" => "versus",
            "etc" => "and so on",
            _ => "",
        };
        out += if known.is_empty() { word } else { known };
        out += if known.is_empty() { " " } else { end };
        if !known.is_empty() {
            out.push(' ');
        }
    }
    // Stars, hooks and little pictures have no sound.
    out.chars().map(|c| if c.is_alphanumeric() || " .,;:!?'%$+-&/\u{20ac}\u{a3}".contains(c) { c } else { ' ' }).collect()
}

/// One sentence at a time, so that the first one is out while the next one is made.
fn sentences(text: &str) -> Vec<String> {
    let said = spoken(text);
    let (mut all, mut now) = (Vec::new(), String::new());
    let letters: Vec<char> = said.chars().collect();
    for (i, c) in letters.iter().enumerate() {
        now.push(*c);
        if ".!?".contains(*c) && letters.get(i + 1).is_none_or(|n| n.is_whitespace()) {
            all.push(std::mem::take(&mut now));
        }
    }
    all.push(now);
    all.iter().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| s.chars().any(char::is_alphanumeric)).collect()
}

/// Parts of a sentence, each with the sign that ends it.
fn parts(sentence: &str) -> Vec<(String, Option<char>)> {
    let (mut all, mut now) = (Vec::new(), String::new());
    let letters: Vec<char> = sentence.chars().collect();
    for (i, c) in letters.iter().enumerate() {
        // A point or comma inside a number belongs to it.
        if ".,;:!?".contains(*c) && letters.get(i + 1).is_none_or(|n| !n.is_alphanumeric()) {
            if now.chars().any(char::is_alphanumeric) {
                all.push((std::mem::take(&mut now).trim().to_string(), Some(*c)));
            }
            now.clear();
        } else {
            now.push(*c);
        }
    }
    if now.chars().any(char::is_alphanumeric) {
        all.push((now.trim().to_string(), None));
    }
    all
}

fn ids(sentence: &str, way: &str) -> Option<String> {
    let mut sounds = String::new();
    for (part, end) in parts(sentence) {
        sounds += &ipa(&part, way)?;
        sounds.extend(end);
        sounds.push(' ');
    }
    Some(numbers(sounds.trim_end()))
}

fn numbers(sounds: &str) -> String {
    let of = |c: char| SOUNDS.get(&c).copied();
    let (begin, gap, end) = (of('^').unwrap_or(1), of('_').unwrap_or(0), of('$').unwrap_or(2));
    let mut all = vec![begin, gap];
    for id in sounds.chars().flat_map(apart).filter_map(of) {
        all.extend([id, gap]);
    }
    all.push(end);
    all.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
}

/// A letter with a sign on it is two sounds for the voice.
fn apart(c: char) -> Vec<char> {
    match c {
        '\u{e7}' => vec!['c', '\u{327}'],
        '\u{e3}' => vec!['a', '\u{303}'],
        '\u{f5}' => vec!['o', '\u{303}'],
        c => vec![c],
    }
}

/// What he says goes in through a pipe, so that it is in no list of programs.
fn ipa(part: &str, way: &str) -> Option<String> {
    let child = Command::new("espeak-ng")
        .args(["-q", "--ipa", "--stdin", "-v", way])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = child.ok()?;
    child.stdin.take()?.write_all(part.as_bytes()).ok()?;
    let out = String::from_utf8_lossy(&child.wait_with_output().ok()?.stdout).into_owned();
    Some(plain(&out))
}

/// It marks words from another language like (en)this(fr).
fn plain(ipa: &str) -> String {
    let (mut out, mut deep) = (String::new(), false);
    for c in ipa.chars() {
        match c {
            '(' => deep = true,
            ')' => deep = false,
            c if !deep => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `lwkbuddy says FILE TEXT`: how he would say it, as a recording to look into.
pub fn says(text: &str, file: &str) {
    let words = Words { round: 0, text: text.into(), voice: &VOICES[0], pitch: 1.17, soft: true, loud: 1.0 };
    let start = std::time::Instant::now();
    let mut all = Vec::new();
    for s in sentences(text) {
        let Some(ids) = ids(&s, words.voice.way) else { return println!("no sounds for {s:?}") };
        let Some(sound) = voiced(&words, &ids) else { return println!("no voice") };
        println!("{:.2} s: {s:?}", start.elapsed().as_secs_f32());
        all.extend(sound);
    }
    println!("{:.1} s of sound, written: {}", all.len() as f32 / 44_100.0, fs::write(file, all).is_ok());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn his_name_is_one_word() {
        assert_eq!(spoken("hey, i'm Lwk!").trim(), "hey, i'm lowkey!");
        assert_eq!(spoken("LwkOS is ok. LwkDock too, and lwk's hoodie").trim(), "lowkey O S is okay. lowkey dock too, and lowkey's hoodie");
        for text in ["lwk", "LWK.", "LwkStore", "(Lwk)", "lwkos,", "ask Lwk?"] {
            assert!(!spoken(text).to_lowercase().contains("lwk"), "{text}");
        }
    }

    #[test]
    fn says_it_the_way_people_do() {
        assert_eq!(spoken("see https://example.com/x *now* \u{1f319}").split_whitespace().collect::<Vec<_>>().join(" "), "see a link now");
        assert_eq!(sentences("one. two 3.5 gb! three"), ["one.", "two 3.5 gigabytes!", "three"]);
        assert!(sentences("... \u{1f319}").is_empty());
        assert_eq!(parts("well, 3.5 then?"), [("well".to_string(), Some(',')), ("3.5 then".to_string(), Some('?'))]);
    }

    #[test]
    fn sounds_have_numbers() {
        assert!(SOUNDS.len() > 120 && SOUNDS.get(&'a') == Some(&14));
        let n = numbers("l\u{2c8}\u{259}\u{28a}ki");
        assert!(n.starts_with("1 0 ") && n.ends_with(" 0 2") && n.split(' ').count() == 2 + 6 * 2 + 1, "{n}");
        assert_eq!(plain("(en)l\u{259}\n  ki(fr)"), "l\u{259} ki");
    }
}

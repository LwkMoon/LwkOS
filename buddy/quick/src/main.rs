//! The quick ears of Lwk. It reads sounds and writes down the words, one line for each, until
//! nothing comes any more: `lwk-quick MODEL VOICES [URDU]`. With the third one it knows Urdu and Hindi
//! too, and works out by itself which one somebody speaks.
//!
//! A line is the language, a tab, the words, a tab, and the words as the English ears heard them.
//!
//! A sound is two numbers of four bytes, how long the words to expect are and how long the sound is,
//! and then both: the words in lines, the sound in 16 bits, 16000 times a second.

mod roman;

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use std::{env, process, thread};
use tinyasr::{DEFAULT_BEAM, Models, Transcription};

/// Nobody talks longer than a minute to him.
const MOST: usize = 16_000 * 2 * 70;

fn block(from: &mut impl Read, size: usize) -> io::Result<Vec<u8>> {
    let mut all = vec![0; size];
    from.read_exact(&mut all).map(|()| all)
}

fn size(from: &mut impl Read) -> io::Result<usize> {
    let mut four = [0; 4];
    from.read_exact(&mut four)?;
    let size = u32::from_le_bytes(four) as usize;
    if size > MOST { Err(io::ErrorKind::InvalidData.into()) } else { Ok(size) }
}

fn words(models: &Models, lang: &str, expect: &str, sound: &[u8]) -> Result<String, String> {
    let mut pcm: Vec<f32> = sound.chunks_exact(2).map(|s| f32::from(i16::from_le_bytes([s[0], s[1]])) / 32_768.0).collect();
    // A moment of silence, so that the last word is over.
    pcm.extend([0.0; 4_800]);
    let mut all = Transcription::new(models, lang, DEFAULT_BEAM)?;
    let expect: Vec<&str> = expect.lines().filter(|l| !l.trim().is_empty()).collect();
    all.set_context_phrases(&expect, 0.0);
    all.push(&pcm);
    all.finish();
    let mut text = String::new();
    for word in all.flatten() {
        if !word.join && !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn main() {
    let files: Vec<String> = env::args().skip(1).collect();
    let [model, voices, urdu @ ..] = &files[..] else {
        eprintln!("lwk-quick MODEL VOICES [URDU]");
        process::exit(2);
    };
    let open = |model: &str| {
        let mut models = Models::load_file(model, voices).unwrap_or_else(|e| {
            eprintln!("{e}");
            process::exit(1);
        });
        models.set_threads(thread::available_parallelism().map_or(1, |n| n.get()).div_ceil(2).min(4));
        models
    };
    let (english, urdu) = (open(model), urdu.first().map(|m| open(m)));

    // Whoever waits for the words should not wait forever.
    static SINCE: AtomicU64 = AtomicU64::new(0);
    let start = Instant::now();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(2));
            let since = SINCE.load(Relaxed);
            if since != 0 && start.elapsed().as_secs() > since + 25 {
                process::exit(3);
            }
        }
    });

    let (mut from, mut to) = (io::stdin().lock(), io::stdout().lock());
    while let Ok(expect) = size(&mut from) {
        let Ok(sound) = size(&mut from) else { break };
        let (Ok(expect), Ok(sound)) = (block(&mut from, expect), block(&mut from, sound)) else { break };
        SINCE.store(start.elapsed().as_secs().max(1), Relaxed);
        let hear = |models: &Models, lang: &str| {
            words(models, lang, &String::from_utf8_lossy(&expect), &sound).unwrap_or_else(|e| {
                eprintln!("{e}");
                String::new()
            })
        };
        let plain = hear(&english, "en");
        // Who talks English gets English letters from both, and then the English ears know better.
        let other = urdu.as_ref().map(|m| hear(m, "hi")).filter(|t| roman::share(t) >= 0.25);
        let (lang, text) = other.map_or(("en", plain.clone()), |t| ("ur", roman::roman(&t)));
        SINCE.store(0, Relaxed);
        if writeln!(to, "{lang}\t{text}\t{plain}").and_then(|()| to.flush()).is_err() {
            break;
        }
    }
}

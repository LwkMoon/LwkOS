//! Whose voice this is. You say a few sentences once, and he keeps how your voice sounds as a row of
//! numbers, never a recording. After that he listens to nobody else.
//!
//! It is good at telling people apart, and no lock: a recording of you, or somebody who sounds just
//! like you, can get through. So paying, deleting and commands always need your hand.

use crate::load::Thing;
use crate::mouth::PROGRAM;
use crate::pc::{folder, write_whole};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const MODEL: Thing = Thing {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_resnet34.onnx",
    size: 26_534_404,
    sha: "6928c40c3b5c695352998c261cb6f2250c4e52a991e324c0f63c2e10fe7c31f8",
};
/// How many sentences he wants to hear.
pub const LESSONS: usize = 5;
/// After this many he knows you already, should you stop there. The rest makes him surer.
const ENOUGH: usize = 3;

fn model() -> PathBuf {
    folder().join("ears/who.onnx")
}

fn me() -> PathBuf {
    folder().join("ears/me.json")
}

pub fn get() -> Result<(), String> {
    if !Path::new(PROGRAM).is_file() {
        return Err("the program for it is missing".into());
    }
    MODEL.fetch(&model(), |p| crate::tell_later("who", json!(p)))
}

/// What he has heard so far while he learns.
static LESSON: Mutex<Vec<Vec<f32>>> = Mutex::new(Vec::new());
/// How sure he was the last time, and whether that was enough.
static LAST: Mutex<Option<(f32, bool)>> = Mutex::new(None);

fn known() -> Option<Vec<f32>> {
    let v: Value = serde_json::from_str(&fs::read_to_string(me()).ok()?).ok()?;
    let all: Vec<f32> = v["voice"].as_array()?.iter().filter_map(|n| n.as_f64().map(|n| n as f32)).collect();
    (all.len() > 50 && MODEL.there(&model())).then_some(all)
}

pub fn knows() -> bool {
    known().is_some()
}

pub fn state() -> Value {
    let last = LAST.lock().ok().and_then(|l| *l).map(|(how, yes)| json!({ "sure": (how.max(0.0) * 100.0).round(), "you": yes }));
    let done = LESSON.lock().map_or(0, |l| l.len());
    json!({ "ready": MODEL.there(&model()), "knows": knows(), "last": last, "done": done, "all": LESSONS })
}

pub fn forget() {
    let _ = fs::remove_file(me());
    begin();
}

pub fn begin() {
    if let Ok(mut l) = LESSON.lock() {
        l.clear();
    }
    if let Ok(mut l) = LAST.lock() {
        *l = None;
    }
}

/// The voice in a recording as a row of numbers of length one.
fn print(sound: &[u8]) -> Option<Vec<f32>> {
    let mut child =
        Command::new(PROGRAM).arg("who").arg(model()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.take()?.write_all(sound).ok()?;
    let out = child.wait_with_output().ok()?;
    let all: Vec<f32> = String::from_utf8_lossy(&out.stdout).split_whitespace().filter_map(|n| n.parse().ok()).collect();
    (out.status.success() && all.len() > 50).then_some(all)
}

fn like(a: &[f32], b: &[f32]) -> f32 {
    if a.len() == b.len() { a.iter().zip(b).map(|(a, b)| a * b).sum() } else { 0.0 }
}

fn middle(all: &[Vec<f32>]) -> Vec<f32> {
    let n = all.first().map_or(0, Vec::len);
    let sum: Vec<f32> = (0..n).map(|i| all.iter().filter_map(|v| v.get(i)).sum()).collect();
    let length = like(&sum, &sum).sqrt().max(1e-6);
    sum.iter().map(|v| v / length).collect()
}

/// One more sentence. Says how many he has, or what was wrong with it.
pub fn learn(sound: &[u8]) -> Result<usize, &'static str> {
    let Some(new) = print(sound) else { return Err("unclear") };
    let Ok(mut all) = LESSON.lock() else { return Err("unclear") };
    // Somebody else, or something loud beside you, would spoil the rest.
    if !all.is_empty() && like(&middle(&all), &new) < 0.45 {
        return Err("other");
    }
    all.push(new);
    let done = all.len();
    if done >= ENOUGH {
        write_whole(&me(), json!({ "voice": middle(&all) }).to_string().as_bytes()).map_err(|_| "unclear")?;
    }
    if done >= LESSONS {
        all.clear();
    }
    Ok(done)
}

/// How alike it has to be. The shorter, the less there is to go by. Measured with forty people,
/// quiet and with noise: at most one stranger in twenty gets through with a single word, and
/// about one in a hundred with a sentence.
fn line(seconds: f32) -> f32 {
    let steps = [(0.4, 0.23), (0.6, 0.25), (0.8, 0.29), (1.2, 0.35), (2.0, 0.38)];
    let i = steps.iter().position(|s| seconds <= s.0);
    match i {
        Some(0) => steps[0].1,
        Some(i) => {
            let (a, b) = (steps[i - 1], steps[i]);
            a.1 + (b.1 - a.1) * (seconds - a.0) / (b.0 - a.0)
        }
        None => steps[steps.len() - 1].1,
    }
}

/// Whether he listens to nobody else.
static ONLY: AtomicBool = AtomicBool::new(true);

pub fn only(on: bool) {
    ONLY.store(on, Relaxed);
}

/// Is it you? `None` when he never learned your voice, or listens to everybody.
pub fn you(sound: &[u8]) -> Option<bool> {
    if ONLY.load(Relaxed) { check(sound) } else { None }
}

/// For a yes: then it has to be you, whatever else is set.
pub fn surely(sound: &[u8]) -> bool {
    check(sound) == Some(true)
}

fn check(sound: &[u8]) -> Option<bool> {
    let known = known()?;
    let sure = print(sound).map_or(0.0, |p| like(&p, &known));
    let yes = sure >= line(sound.len() as f32 / 32_000.0);
    // Never what was said, only how sure he is.
    eprintln!(
        "lwkbuddy: {} ({:.0}% alike, {:.1} s)",
        if yes { "your voice" } else { "not your voice" },
        sure * 100.0,
        sound.len() as f32 / 32_000.0
    );
    if let Ok(mut last) = LAST.lock() {
        *last = Some((sure, yes));
    }
    Some(yes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_word_needs_less() {
        assert!((line(0.2) - 0.23).abs() < 1e-6 && (line(9.0) - 0.38).abs() < 1e-6);
        assert!((line(1.0) - 0.32).abs() < 1e-4);
        assert!((1..40).all(|i| line(i as f32 / 10.0) <= line((i + 1) as f32 / 10.0)));
    }

    #[test]
    fn the_middle_of_a_voice() {
        let m = middle(&[vec![1.0, 0.0], vec![0.0, 1.0]]);
        assert!((m[0] - 0.5f32.sqrt()).abs() < 1e-3 && (like(&m, &m) - 1.0).abs() < 1e-5);
        assert!(like(&[1.0], &[1.0, 2.0]) == 0.0 && middle(&[]).is_empty());
    }
}

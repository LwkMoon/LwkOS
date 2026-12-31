//! The sounds of LwkOS. Nobody else has them: they are worked out here, from
//! a few soft bells, when the desktop starts for the first time.

use std::f32::consts::TAU;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};

const RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    /// The desktop is there.
    Hello,
    Notice,
    /// A tick while the volume changes.
    Tick,
    Shot,
    /// A timer or something else that took a while is over.
    Done,
    /// Something went wrong, or the battery is low.
    Low,
    /// The charger.
    Plug,
}

impl Sound {
    const ALL: [Sound; 7] = [Sound::Hello, Sound::Notice, Sound::Tick, Sound::Shot, Sound::Done, Sound::Low, Sound::Plug];

    fn name(self) -> &'static str {
        match self {
            Sound::Hello => "hello",
            Sound::Notice => "notice",
            Sound::Tick => "tick",
            Sound::Shot => "shot",
            Sound::Done => "done",
            Sound::Low => "low",
            Sound::Plug => "plug",
        }
    }

    /// When each bell begins, its tone, how long it rings, and how loud it is.
    fn bells(self) -> &'static [(f32, f32, f32, f32)] {
        // All from one scale: D, E, G, A and B, so nothing ever clashes.
        match self {
            Sound::Hello => &[
                (0.0, 146.83, 1.9, 0.5),
                (0.0, 293.66, 1.6, 0.4),
                (0.16, 440.0, 1.5, 0.34),
                (0.32, 587.33, 1.6, 0.3),
                (0.52, 987.77, 1.7, 0.2),
            ],
            Sound::Notice => &[(0.0, 587.33, 0.5, 0.36), (0.11, 880.0, 0.7, 0.32)],
            Sound::Tick => &[(0.0, 659.26, 0.07, 0.3)],
            Sound::Shot => &[(0.0, 1174.66, 0.05, 0.16), (0.07, 783.99, 0.09, 0.2)],
            Sound::Done => &[(0.0, 587.33, 0.5, 0.34), (0.13, 783.99, 0.55, 0.32), (0.26, 1174.66, 0.9, 0.28)],
            Sound::Low => &[(0.0, 392.0, 0.4, 0.4), (0.17, 293.66, 0.7, 0.42)],
            Sound::Plug => &[(0.0, 440.0, 0.35, 0.34), (0.09, 659.26, 0.6, 0.3)],
        }
    }

    fn samples(self) -> Vec<i16> {
        let bells = self.bells();
        let long = bells.iter().map(|b| b.0 + b.2).fold(0.0, f32::max) + 0.05;
        let mut out = vec![0.0f32; (long * RATE as f32) as usize];
        for &(from, tone, rings, loud) in bells {
            let start = (from * RATE as f32) as usize;
            for (i, v) in out[start..].iter_mut().enumerate().take((rings * RATE as f32) as usize) {
                let t = i as f32 / RATE as f32;
                let left = 1.0 - t / rings;
                // The higher parts of a bell are gone first.
                let part = |times: f32, much: f32, fast: f32| much * (TAU * tone * times * t).sin() * (-t * fast / rings).exp();
                let wave = part(1.0, 1.0, 4.0) + part(2.0, 0.28, 8.0) + part(3.01, 0.1, 14.0) + part(5.4, 0.04, 22.0);
                *v += wave * loud * (t / 0.004).min(1.0) * left;
            }
        }
        // A soft click of the shutter.
        if self == Sound::Shot {
            let mut seed = 7u32;
            for (at, loud) in [(0usize, 0.12f32), (3400, 0.16)] {
                let mut last = 0.0;
                for (i, v) in out[at..].iter_mut().enumerate().take(900) {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    last += ((seed >> 16) as f32 / 32768.0 - 1.0 - last) * 0.35;
                    *v += last * loud * (-(i as f32) / 160.0).exp();
                }
            }
        }
        out.into_iter().map(|v| (v * 0.6 * i16::MAX as f32).clamp(i16::MIN as f32, i16::MAX as f32) as i16).collect()
    }
}

fn wave(samples: &[i16]) -> Vec<u8> {
    let long = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(long as usize + 44);
    out.extend(b"RIFF");
    out.extend((36 + long).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // Whole numbers, one channel.
    out.extend([1u16, 1].map(u16::to_le_bytes).concat());
    out.extend([RATE, RATE * 2].map(u32::to_le_bytes).concat());
    out.extend([2u16, 16].map(u16::to_le_bytes).concat());
    out.extend(b"data");
    out.extend(long.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

fn folder() -> Option<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("lwkos/sounds"))
}

/// Makes the files. True if they were not there: the first start since the
/// computer was switched on.
pub fn prepare() -> io::Result<bool> {
    let folder = folder().ok_or_else(|| io::Error::other("no place for them"))?;
    let last = folder.join("plug.wav");
    if last.exists() {
        return Ok(false);
    }
    fs::create_dir_all(&folder)?;
    for sound in Sound::ALL {
        fs::write(folder.join(format!("{}.wav", sound.name())), wave(&sound.samples()))?;
    }
    Ok(last.exists())
}

/// Never two at almost the same moment.
pub fn play(sound: Sound) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let Ok(mut last) = LAST.lock() else { return };
    if last.is_some_and(|t| t.elapsed() < Duration::from_millis(90)) {
        return;
    }
    *last = Some(Instant::now());
    let Some(file) = folder().map(|f| f.join(format!("{}.wav", sound.name()))) else { return };
    thread::spawn(move || {
        let mut command = Command::new("pw-play");
        command.args(["--media-role", "Notification", "-P", "{ application.name = \"LwkOS\" }"]).arg(file);
        if let Err(e) = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
            eprintln!("no sound: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_soft_and_end_in_silence() {
        for sound in Sound::ALL {
            let samples = sound.samples();
            let most = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((2000..24000).contains(&most), "{sound:?} {most}");
            assert!(samples[samples.len() - 50..].iter().all(|s| s.unsigned_abs() < 40), "{sound:?}");
            assert!(samples[0].unsigned_abs() < 3000, "{sound:?} begins with a crack");
        }
    }

    #[test]
    fn the_file_says_how_long_it_is() {
        let file = wave(&[1, -1, 2]);
        assert_eq!((file.len(), &file[..4], &file[40..44]), (50, &b"RIFF"[..], &6u32.to_le_bytes()[..]));
        assert_eq!(file[44..48], [1, 0, 255, 255]);
    }
}

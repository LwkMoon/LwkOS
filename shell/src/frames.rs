//! How smooth a game runs. KWin counts the pictures the window in front really shows, see
//! `glass/senses`. The game itself is never touched.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How often the notch looks.
pub const LOOK: Duration = Duration::from_millis(250);
/// Where the counting begins in the sheet: after the cursor and the windows.
const AT: u64 = 28 + 64 * 20;
const GAPS: usize = 256;
/// Ten seconds of it.
pub const POINTS: usize = 40;
const MAGIC: [u8; 4] = 0x314b_574c_u32.to_le_bytes();

/// What the notch shows over a game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    Number,
    #[default]
    Line,
    All,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Number => "number",
            Style::Line => "line",
            Style::All => "all",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        [Style::Number, Style::Line, Style::All].into_iter().find(|s| s.name() == word)
    }
}

/// What fills the screen often, but is no game.
const OTHERS: [&str; 25] = [
    "mpv",
    "vlc",
    "celluloid",
    "totem",
    "kodi",
    "stremio",
    "spotify",
    "firefox",
    "chrom",
    "opera",
    "brave",
    "vivaldi",
    "edge",
    "librewolf",
    "zen",
    "atril",
    "evince",
    "okular",
    "ristretto",
    "libreoffice",
    "mousepad",
    "code",
    "discord",
    "foot",
    "obs",
];

pub fn may_be_game(app: &str) -> bool {
    let app = app.to_lowercase();
    !app.is_empty()
        && !app.starts_with("lwk")
        && !OTHERS.iter().any(|o| app.split(['.', '-', '_', ' ']).any(|part| part == *o || o.len() > 3 && part.starts_with(o)))
}

/// What is known right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meter {
    pub style: Style,
    pub fps: u32,
    /// The slowest moments, from old to new, as pictures a second.
    pub line: Vec<f32>,
    /// The processor in percent, and the memory in GB.
    pub pc: Option<(u32, f32)>,
}

pub struct Frames {
    file: Option<File>,
    seen: Option<u32>,
    /// How many pictures came in the last looks, and when they began.
    counts: VecDeque<(Instant, u32)>,
    line: VecDeque<f32>,
    work: Option<(u64, u64)>,
}

impl Frames {
    pub fn new() -> Self {
        Self { file: None, seen: None, counts: VecDeque::new(), line: VecDeque::new(), work: None }
    }

    pub fn look(&mut self, style: Style) -> Option<Meter> {
        if self.file.is_none() {
            self.file = File::open(sheet()).ok();
        }
        let (count, gaps) = read(self.file.as_ref()?)?;
        let new = self.seen.map_or(0, |seen| count.wrapping_sub(seen));
        // Another window came in front, and it is counted from the start.
        let new = if new > 4_000 { 0 } else { new };
        self.seen = Some(count);
        let now = Instant::now();
        let fps = self.count(now, new);
        self.line.push_back(slowest(count, new, &gaps).min(fps.max(1) as f32 * 1.1));
        if self.line.len() > POINTS {
            self.line.pop_front();
        }
        let pc = (style == Style::All).then(|| self.pc()).flatten();
        Some(Meter { style, fps, line: self.line.iter().copied().collect(), pc })
    }

    /// Pictures a second, over about the last one.
    fn count(&mut self, now: Instant, new: u32) -> u32 {
        self.counts.push_back((now, new));
        while self.counts.len() > 2 && self.counts.get(1).is_some_and(|c| now - c.0 >= Duration::from_millis(980)) {
            self.counts.pop_front();
        }
        let Some(first) = self.counts.front() else { return 0 };
        let span = (now - first.0).as_secs_f32();
        if span < 0.1 {
            return 0;
        }
        // What came with the first look was before it.
        (self.counts.iter().skip(1).map(|c| c.1).sum::<u32>() as f32 / span).round() as u32
    }

    fn pc(&mut self) -> Option<(u32, f32)> {
        let now = work(&fs::read_to_string("/proc/stat").ok()?)?;
        let before = self.work.replace(now).unwrap_or(now);
        let (busy, all) = (now.0.saturating_sub(before.0), now.1.saturating_sub(before.1));
        let percent = if all == 0 { 0 } else { (busy * 100 / all).min(100) as u32 };
        Some((percent, memory(&fs::read_to_string("/proc/meminfo").ok()?)?))
    }
}

fn sheet() -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join("lwkos-senses")
}

fn read(file: &File) -> Option<(u32, Vec<u32>)> {
    let mut magic = [0; 4];
    file.read_exact_at(&mut magic, 0).ok()?;
    let mut all = [0; 4 + GAPS * 4];
    file.read_exact_at(&mut all, AT).ok()?;
    let mut numbers = all.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
    (magic == MAGIC).then(|| (numbers.next().unwrap_or(0), numbers.collect()))
}

/// The longest wait among the last pictures, as pictures a second. One long wait is what
/// feels like a stutter, even when the number stays high.
fn slowest(count: u32, new: u32, gaps: &[u32]) -> f32 {
    let of = |back: u32| gaps[count.wrapping_sub(back) as usize % gaps.len()];
    let longest = (1..=new.min(gaps.len() as u32)).map(of).max().unwrap_or(0);
    if longest == 0 { 0.0 } else { 1e6 / longest as f32 }
}

/// The time the processor was busy, and all of it.
fn work(stat: &str) -> Option<(u64, u64)> {
    let times: Vec<u64> = stat.lines().next()?.split_whitespace().skip(1).take(8).filter_map(|n| n.parse().ok()).collect();
    let all: u64 = times.iter().sum();
    (times.len() == 8).then(|| (all - times[3] - times[4], all))
}

/// The memory in use, in GB.
fn memory(info: &str) -> Option<f32> {
    let of = |name: &str| info.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse::<u64>().ok());
    Some(of("MemTotal:")?.saturating_sub(of("MemAvailable:")?) as f32 / 1_048_576.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_what_came_in_a_second() {
        let (mut f, start) = (Frames::new(), Instant::now());
        let fps: Vec<u32> = (0..12).map(|i| f.count(start + LOOK * i, if i < 8 { 15 } else { 5 })).collect();
        assert_eq!((fps[0], fps[1], fps[7], fps[11]), (0, 60, 60, 20));
    }

    #[test]
    fn one_long_wait_is_a_dip() {
        let mut gaps = vec![16_667; GAPS];
        gaps[99] = 50_000;
        assert_eq!(slowest(105, 5, &gaps).round(), 60.0);
        assert_eq!(slowest(105, 15, &gaps).round(), 20.0);
        // Around the end of the ring, and when nothing came.
        assert_eq!(slowest(2, 5, &gaps).round(), 60.0);
        assert_eq!(slowest(7, 0, &gaps), 0.0);
    }

    #[test]
    fn films_and_browsers_are_no_games() {
        for app in ["mpv", "org.mozilla.firefox", "com.opera.opera-gx", "chromium", "com.discordapp.Discord", "foot", "lwkstore", ""] {
            assert!(!may_be_game(app), "{app}");
        }
        for app in
            ["Minecraft* 1.21", "steam_app_440", "net.lutris.Lutris", "supertuxkart", "roblox.exe", "org.vinegarhq.Sober", "Zenless.exe"]
        {
            assert!(may_be_game(app), "{app}");
        }
    }

    #[test]
    fn reads_the_pc() {
        assert_eq!(work("cpu  10 0 10 70 10 0 0 0 0 0\ncpu0 1"), Some((20, 100)));
        assert_eq!(work("cpu 1 2"), None);
        assert_eq!(memory("MemTotal: 8388608 kB\nMemFree: 1 kB\nMemAvailable: 4194304 kB\n"), Some(4.0));
    }

    #[test]
    fn styles_have_names() {
        assert!(["number", "line", "all"].iter().all(|n| Style::parse(n).is_some_and(|s| s.name() == *n)));
        assert_eq!((Style::parse("big"), Style::default()), (None, Style::Line));
    }
}

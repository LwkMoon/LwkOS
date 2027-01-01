//! What he feels. LwkSenses in KWin leaves the cursor and the edges of the
//! windows in a small file in memory, and LwkShell tells where the dock is.

use serde::Serialize;
use serde_json::Value;
use std::fs::{self, File};
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }

    pub fn times(self, s: i32) -> Self {
        Self { x: self.x * s, y: self.y * s, w: self.w * s, h: self.h * s }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Window {
    pub id: i32,
    #[serde(flatten)]
    pub rect: Rect,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Felt {
    pub x: i32,
    pub y: i32,
    /// A mouse button is held.
    pub down: bool,
    /// Something fills the whole screen.
    pub full: bool,
    /// From the top down.
    pub windows: Vec<Window>,
}

const MAGIC: i32 = 0x314b_574c;
const HEAD: usize = 28;
const MOST: usize = 64;

pub fn runtime() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map_or_else(std::env::temp_dir, PathBuf::from)
}

fn number(from: &[u8], at: usize) -> i32 {
    from.get(at..at + 4).and_then(|b| b.try_into().ok()).map_or(0, i32::from_le_bytes)
}

/// None while KWin is writing, or if it is something else.
fn parse(sheet: &[u8]) -> Option<Felt> {
    if sheet.len() < HEAD || number(sheet, 0) != MAGIC || number(sheet, 4) % 2 != 0 {
        return None;
    }
    let count = (number(sheet, 24).max(0) as usize).min(MOST);
    let window = |i: usize| {
        let at = |n: usize| number(sheet, HEAD + i * 20 + n * 4);
        Window { id: at(0), rect: Rect { x: at(1), y: at(2), w: at(3), h: at(4) } }
    };
    Some(Felt {
        x: number(sheet, 8),
        y: number(sheet, 12),
        down: number(sheet, 16) != 0,
        full: number(sheet, 20) != 0,
        windows: (0..count).map(window).collect(),
    })
}

/// Where things of the desktop are. The shell writes this down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Desk {
    pub screen: Option<Rect>,
    pub top: i32,
    pub dock: Option<Rect>,
    pub notch: Option<Rect>,
}

impl Desk {
    fn parse(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        let rect = |v: &Value| {
            let n = |i: usize| v.get(i)?.as_i64().map(|n| n as i32);
            Some(Rect { x: n(0)?, y: n(1)?, w: n(2)?, h: n(3)? })
        };
        Some(Self {
            screen: rect(&v["screen"]),
            top: v["top"].as_i64().unwrap_or(0) as i32,
            dock: rect(&v["dock"]),
            notch: rect(&v["notch"]),
        })
    }
}

pub struct Senses {
    file: Option<File>,
    felt: Felt,
    /// When the mouse last did something.
    pub moved: Instant,
}

impl Senses {
    pub fn new() -> Self {
        Self { file: None, felt: Felt::default(), moved: Instant::now() }
    }

    pub fn feel(&mut self) -> &Felt {
        if self.file.is_none() {
            self.file = File::open(runtime().join("lwkos-senses")).ok();
        }
        if let Some(new) = self.file.as_ref().and_then(read) {
            if (new.x, new.y, new.down) != (self.felt.x, self.felt.y, self.felt.down) {
                self.moved = Instant::now();
            }
            self.felt = new;
        }
        &self.felt
    }
}

pub fn desk() -> Desk {
    fs::read_to_string(runtime().join("lwkos-desk.json")).ok().and_then(|t| Desk::parse(&t)).unwrap_or_default()
}

fn read(file: &File) -> Option<Felt> {
    let mut sheet = [0; HEAD + MOST * 20];
    for _ in 0..4 {
        let n = file.read_at(&mut sheet, 0).ok()?;
        let mut turn = [0; 4];
        file.read_at(&mut turn, 4).ok()?;
        // Nobody wrote in between.
        if turn == sheet[4..8] {
            if let Some(felt) = parse(&sheet[..n]) {
                return Some(felt);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(numbers: &[i32]) -> Vec<u8> {
        numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    #[test]
    fn reads_what_kwin_wrote() {
        let felt = parse(&sheet(&[MAGIC, 4, 100, 200, 1, 0, 2, 7, 10, 20, 300, 400, 8, -5, 0, 50, 60])).unwrap();
        assert_eq!((felt.x, felt.y, felt.down, felt.full), (100, 200, true, false));
        assert_eq!(felt.windows[0], Window { id: 7, rect: Rect { x: 10, y: 20, w: 300, h: 400 } });
        assert_eq!(felt.windows[1].rect.x, -5);
    }

    #[test]
    fn waits_until_it_is_written() {
        assert!(parse(&sheet(&[MAGIC, 5, 1, 1, 0, 0, 0])).is_none());
        assert!(parse(&sheet(&[1, 4, 1, 1, 0, 0, 0])).is_none());
        assert!(parse(&[]).is_none());
        // A wrong count cannot make it read further than there is.
        assert_eq!(parse(&sheet(&[MAGIC, 4, 1, 1, 0, 0, i32::MAX])).unwrap().windows.len(), MOST);
    }

    #[test]
    fn reads_what_the_shell_wrote() {
        let d = Desk::parse(r#"{"screen":[0,0,1366,768],"top":30,"dock":[500,700,366,56],"notch":null}"#).unwrap();
        assert_eq!((d.top, d.dock.map(|r| r.w), d.notch), (30, Some(366), None));
        assert!(Desk::parse("no").is_none());
    }
}

//! The downloads in the dock, sorted by what they are.

use crate::apps;
use crate::files::Held;
use crate::notch::tile;
use crate::paint::{Canvas, Rect, Type};
use crate::signs;
use crate::theme::*;
use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, thread};

pub const WIDTH: f32 = 452.0;
pub const HEIGHT: f32 = 400.0;
const PAD: f32 = 16.0;
const TOP: f32 = 88.0;
const FOOT: f32 = 46.0;
const COLUMNS: usize = 5;
const ROWS: usize = 3;
const CELL: (f32, f32) = ((WIDTH - 2.0 * PAD) / COLUMNS as f32, (HEIGHT - TOP - FOOT) / ROWS as f32);
/// The newest ones. Older ones are in the folder.
const MOST: usize = 90;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Group {
    All,
    Pictures,
    Films,
    Music,
    Papers,
    Apps,
    Other,
}

impl Group {
    const EVERY: [Group; 7] = [Group::All, Group::Pictures, Group::Films, Group::Music, Group::Papers, Group::Apps, Group::Other];

    fn name(self) -> &'static str {
        match self {
            Group::All => "All",
            Group::Pictures => "Pictures",
            Group::Films => "Videos",
            Group::Music => "Music",
            Group::Papers => "Documents",
            Group::Apps => "Apps",
            Group::Other => "Other",
        }
    }

    fn of(path: &Path) -> Self {
        let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ending.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "avif" | "heic" | "tiff" | "ico" => Group::Pictures,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => Group::Films,
            "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac" => Group::Music,
            "pdf" | "txt" | "md" | "doc" | "docx" | "odt" | "xls" | "xlsx" | "ods" | "csv" | "ppt" | "pptx" | "odp" | "epub" => {
                Group::Papers
            }
            "deb" | "exe" | "msi" | "apk" | "appimage" | "flatpakref" | "iso" | "jar" => Group::Apps,
            _ => Group::Other,
        }
    }
}

/// What a click in it does.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    File(PathBuf),
    Folder,
}

pub struct Stack {
    /// None until somebody looked.
    pub files: Option<Vec<Held>>,
    group: Group,
    row: usize,
    cursor: Option<(f32, f32)>,
}

impl Default for Stack {
    fn default() -> Self {
        Self { files: None, group: Group::All, row: 0, cursor: None }
    }
}

pub fn folder() -> PathBuf {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let named = env::var_os("XDG_DOWNLOAD_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    named.unwrap_or_else(|| home.join("Downloads"))
}

/// The newest first. Takes a moment, because pictures get small ones.
pub fn read(folder: &Path) -> Vec<Held> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = all.filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    // Hidden ones, and what a browser has not finished yet.
    all.retain(|(_, p)| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        !name.starts_with('.') && ![".part", ".crdownload", ".opdownload"].iter().any(|e| name.ends_with(e))
    });
    all.sort_by_key(|f| Reverse(f.0));
    all.truncate(MOST);
    all.into_iter().filter_map(|(_, path)| Held::new(path)).collect()
}

/// Shows a folder in the file manager, or in a terminal while there is none.
pub fn show(folder: PathBuf) {
    thread::spawn(move || {
        let _ = fs::create_dir_all(&folder);
        let asked = Command::new("xdg-mime").args(["query", "default", "inode/directory"]).stderr(Stdio::null()).output();
        if asked.is_ok_and(|a| !a.stdout.trim_ascii().is_empty()) {
            apps::run(Command::new("xdg-open").arg(&folder));
        } else {
            apps::run(Command::new("foot").arg("--working-directory").arg(&folder));
        }
    });
}

impl Stack {
    /// The groups with something in them.
    fn groups(&self) -> Vec<(Group, usize)> {
        let files = self.files.as_deref().unwrap_or_default();
        let count = |g: Group| if g == Group::All { files.len() } else { files.iter().filter(|f| Group::of(&f.path) == g).count() };
        Group::EVERY.into_iter().map(|g| (g, count(g))).filter(|(g, n)| *n > 0 || *g == Group::All).collect()
    }

    fn shown(&self) -> impl Iterator<Item = &Held> {
        let group = self.group;
        self.files.iter().flatten().filter(move |f| group == Group::All || Group::of(&f.path) == group)
    }

    fn most(&self) -> usize {
        self.shown().count().div_ceil(COLUMNS).saturating_sub(ROWS)
    }

    pub fn turn(&mut self, down: bool) {
        self.row = if down { (self.row + 1).min(self.most()) } else { self.row.saturating_sub(1) };
    }

    pub fn point(&mut self, x: f32, y: f32) {
        self.cursor = Some((x, y));
    }

    fn cell(i: usize) -> Rect {
        Rect::new(PAD + (i % COLUMNS) as f32 * CELL.0, TOP + (i / COLUMNS) as f32 * CELL.1, CELL.0, CELL.1)
    }

    fn pills(&self, font: &Type) -> Vec<(Group, Rect)> {
        let mut x = PAD;
        let mut place = |(group, _): (Group, usize)| {
            let wide = font.width(group.name(), 12.5) + 20.0;
            x += wide + 2.0;
            (group, Rect::new(x - wide - 2.0, 48.0, wide, 26.0))
        };
        self.groups().into_iter().map(&mut place).collect()
    }

    fn button() -> Rect {
        Rect::new(WIDTH - PAD - 112.0, 12.0, 112.0, 28.0)
    }

    pub fn click(&mut self, font: &Type, x: f32, y: f32) -> Option<Press> {
        if Self::button().has(x, y) {
            return Some(Press::Folder);
        }
        if let Some((group, _)) = self.pills(font).into_iter().find(|(_, r)| r.has(x, y)) {
            (self.group, self.row) = (group, 0);
            return None;
        }
        let at = (0..ROWS * COLUMNS).find(|i| Self::cell(*i).has(x, y))?;
        self.shown().nth(self.row * COLUMNS + at).map(|f| Press::File(f.path.clone()))
    }

    pub fn draw(&self, c: &mut Canvas, font: &Type, slab: Rect) {
        let put = |r: Rect| Rect::new(slab.x + r.x, slab.y + r.y, r.w, r.h);
        let hot = |r: Rect| self.cursor.is_some_and(|(x, y)| r.has(x, y));
        c.text(font, "Downloads", slab.x + PAD + 4.0, slab.y + 26.0, 16.0, rgb(GOLD, 1.0));
        let open = put(Self::button());
        c.fill(open, 14.0, if hot(Self::button()) { rgb(GOLD, 0.26) } else { rgb(TILE, 0.9) });
        c.text_mid(font, "Open folder", open.cx(), open.cy(), 12.5, rgb(CREAM, 1.0));
        for (group, r) in self.pills(font) {
            let on = group == self.group;
            let place = put(r);
            if on || hot(r) {
                c.fill(place, 13.0, rgb(GOLD, if on { 1.0 } else { 0.18 }));
            }
            c.text_mid(font, group.name(), place.cx(), place.cy(), 12.5, rgb(if on { ON_ACCENT } else { CREAM }, 1.0));
        }
        let many = self.shown().count();
        if many == 0 {
            let text = if self.files.is_none() { "Looking" } else { "Nothing downloaded yet" };
            signs::folder(c, slab.cx(), slab.y + 180.0, 1.6, rgb(AMBER, 0.6));
            c.text_mid(font, text, slab.cx(), slab.y + 214.0, 14.0, rgb(CREAM, 0.62));
        }
        let mut under = None;
        for (i, file) in self.shown().skip(self.row * COLUMNS).take(ROWS * COLUMNS).enumerate() {
            let cell = Self::cell(i);
            let r = put(cell);
            if hot(cell) {
                c.fill(r.grow(-2.0), 12.0, rgb(GOLD, 0.17));
                under = Some(file.name());
            }
            tile(c, font, file, Rect::new(r.cx() - 26.0, r.y + 7.0, 52.0, 52.0));
            c.text_mid(font, &font.head(&file.name(), 11.5, r.w - 12.0), r.cx(), r.y + 73.0, 11.5, rgb(CREAM, 0.9));
        }
        if self.most() > 0 {
            let track = put(Rect::new(WIDTH - 9.0, TOP, 3.0, ROWS as f32 * CELL.1));
            let tall = track.h * ROWS as f32 / (self.most() + ROWS) as f32;
            let y = track.y + (track.h - tall) * self.row as f32 / self.most() as f32;
            c.fill(Rect::new(track.x, y, track.w, tall), 1.5, rgb(AMBER, 0.45));
        }
        // The whole name of the one under the cursor.
        let text = under.unwrap_or_else(|| if many == 1 { "1 file".into() } else { format!("{many} files") });
        c.text_mid(font, &font.head(&text, 12.5, WIDTH - 2.0 * PAD), slab.cx(), slab.y + HEIGHT - FOOT / 2.0, 12.5, rgb(DIM, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(name: &str) -> Held {
        Held { path: format!("/d/{name}").into(), folder: false, small: None }
    }

    #[test]
    fn files_find_their_group() {
        for (name, group) in
            [("a.PNG", Group::Pictures), ("b.mkv", Group::Films), ("c.pdf", Group::Papers), ("d.exe", Group::Apps), ("e", Group::Other)]
        {
            assert_eq!(Group::of(Path::new(name)), group);
        }
    }

    #[test]
    fn groups_scroll_and_open() {
        let font = Type::load();
        let mut files: Vec<Held> = (0..40).map(|i| held(&format!("{i}.png"))).collect();
        files.push(held("last.pdf"));
        let mut s = Stack { files: Some(files), ..Stack::default() };
        assert_eq!(s.groups(), [(Group::All, 41), (Group::Pictures, 40), (Group::Papers, 1)]);
        (0..50).for_each(|_| s.turn(true));
        assert_eq!(s.row, 41usize.div_ceil(COLUMNS) - ROWS);
        let first = Stack::cell(0);
        assert_eq!(s.click(&font, first.cx(), first.cy()), Some(Press::File(format!("/d/{}.png", s.row * COLUMNS).into())));
        let pill = s.pills(&font)[2].1;
        assert_eq!((s.click(&font, pill.cx(), pill.cy()), s.row), (None, 0));
        assert_eq!(s.click(&font, first.cx(), first.cy()), Some(Press::File("/d/last.pdf".into())));
        assert_eq!(s.click(&font, Stack::cell(1).cx(), first.cy()), None);
        let mut c = Canvas::new(WIDTH as u32 + 32, HEIGHT as u32 + 32, 1).unwrap();
        s.draw(&mut c, &font, Rect::new(16.0, 16.0, WIDTH, HEIGHT));
        assert!(Stack::default().shown().next().is_none());
    }

    #[test]
    fn unfinished_ones_are_left_out() {
        let place = env::temp_dir().join(format!("lwk-stack-{}", std::process::id()));
        fs::create_dir_all(&place).unwrap();
        for name in ["one.zip", ".hidden", "two.iso.part"] {
            fs::write(place.join(name), "x").unwrap();
        }
        let names: Vec<String> = read(&place).iter().map(Held::name).collect();
        let _ = fs::remove_dir_all(&place);
        assert_eq!(names, ["one.zip"]);
    }
}

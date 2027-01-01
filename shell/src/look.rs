//! Tells the rest of LwkOS which color was picked: the frames of windows, the
//! pages KWin draws, the terminal and apps that use GTK. What is written for
//! them says so in its first line, and a file of yours is never touched.

use crate::theme::{self, AMBER, CREAM, GOLD, LINE, PAGE};
use crate::tint::{self, hex};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const MINE: &str = "made by LwkOS";

fn text(color: u32) -> String {
    hex(theme::turned(color))
}

/// Written only when it is new, so nobody reads it again for nothing.
fn keep(path: &Path, new: Option<String>) -> io::Result<()> {
    let old = fs::read_to_string(path).ok();
    if old.as_ref().is_some_and(|o| !o.lines().next().unwrap_or("").contains(MINE)) || old == new {
        return Ok(());
    }
    match new {
        Some(new) => {
            path.parent().map_or(Ok(()), fs::create_dir_all)?;
            let half = path.with_extension("lwk-new");
            fs::write(&half, new)?;
            fs::rename(half, path)
        }
        None => old.map_or(Ok(()), |_| fs::remove_file(path)),
    }
}

/// The colors by their names, as the frame of the windows and the pages in KWin read them.
fn names() -> String {
    format!("; {MINE}\n[General]\ngold={}\namber={}\ncream={}\nline={}\n", text(GOLD), text(AMBER), text(CREAM), text(LINE))
}

fn terminal() -> String {
    format!(
        "# {MINE}. Delete this line to keep the file as you like it.\ninclude=/etc/xdg/foot/foot.ini\n[colors]\nbackground={}\nforeground={}\nregular3={}\nbright3={}\n[cursor]\ncolor={} {}\n",
        text(PAGE),
        text(CREAM),
        text(GOLD),
        text(AMBER),
        text(PAGE),
        text(GOLD)
    )
}

/// `accent` is empty for the gold that is already in all of them.
pub fn hand_out(accent: &str) {
    let config = crate::settings::dir().parent().map(PathBuf::from).unwrap_or_default();
    let own = tint::read(accent);
    let gtk = own.and_then(|a| {
        let theme = fs::read_to_string("/usr/share/themes/LwkMoon/gtk-3.0/gtk.css").ok()?;
        Some(format!("/* {MINE} */\n{}", tint::dress(&theme, a)))
    });
    let mut all = vec![(config.join("foot/foot.ini"), own.map(|_| terminal())), (config.join("gtk-3.0/gtk.css"), gtk)];
    if let Some(dir) = env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
        all.push((PathBuf::from(dir).join("lwkos/look.ini"), Some(names())));
    }
    for (path, new) in all {
        if let Err(e) = keep(&path, new) {
            eprintln!("could not write {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_of_yours_stay() {
        let dir = env::temp_dir().join(format!("lwk-look-{}", std::process::id()));
        let file = dir.join("foot/foot.ini");
        keep(&file, None).unwrap();
        keep(&file, Some(terminal())).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains("include=/etc/xdg"));
        keep(&file, None).unwrap();
        assert!(!file.exists());
        fs::write(&file, "font=Comic\n").unwrap();
        keep(&file, Some(terminal())).unwrap();
        keep(&file, None).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "font=Comic\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_for_the_others() {
        let all = names();
        assert!(["gold=", "amber=", "cream=", "line="].iter().all(|n| all.lines().any(|l| l.len() == n.len() + 6 && l.starts_with(n))));
    }
}

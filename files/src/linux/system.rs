//! How it is started, and being the one that opens folders. On Linux a file
//! of the system says that, so there is nothing to switch here.

use std::path::PathBuf;

pub enum Target {
    ThisPc,
    Folder(PathBuf),
    /// A file: open its folder.
    FileIn(PathBuf),
    /// Only Windows has places that we cannot show.
    #[allow(dead_code)]
    Explorer(String),
}

pub fn parse_target(arg: &str) -> Target {
    let a = arg.trim();
    if a.is_empty() || a == "computer:///" {
        return Target::ThisPc;
    }
    if a.starts_with("trash:") {
        return Target::Folder(crate::winshell::bin_folder());
    }
    let path = crate::winshell::from_address(a).unwrap_or_else(|| PathBuf::from(a));
    let path = std::path::absolute(&path).unwrap_or(path);
    if path.is_dir() {
        Target::Folder(path)
    } else if path.exists() {
        Target::FileIn(path)
    } else {
        // Gone, so the closest folder that is still there.
        match path.ancestors().skip(1).find(|p| p.is_dir() && p.parent().is_some()) {
            Some(near) => Target::Folder(near.to_path_buf()),
            None => Target::ThisPc,
        }
    }
}

pub fn open_in_windows_explorer(_arg: &str) {}

pub fn make_default() -> Result<PathBuf, String> {
    Err("LwkExplorer opens folders already".into())
}

pub fn restore_explorer() {}

pub fn is_default() -> bool {
    true
}

pub fn set_start_with_windows(_on: bool) -> Result<(), String> {
    Ok(())
}

pub fn starts_with_windows() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn launch_arguments_are_understood() {
        assert!(matches!(parse_target(""), Target::ThisPc));
        assert!(matches!(parse_target("/usr"), Target::Folder(p) if p == Path::new("/usr")));
        assert!(matches!(parse_target("file:///usr/share"), Target::Folder(p) if p == Path::new("/usr/share")));
        assert!(matches!(parse_target("/etc/passwd"), Target::FileIn(_)));
        assert!(matches!(parse_target("/usr/share/gone/for/good"), Target::Folder(p) if p == Path::new("/usr/share")));
        assert!(matches!(parse_target("/gone/for/good"), Target::ThisPc));
    }
}

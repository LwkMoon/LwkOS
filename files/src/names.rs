//! New names that are not taken yet, and deleting for good.

use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

/// Deletes for good, skipping the Recycle Bin. Clears read-only flags first
/// when needed.
#[cfg(windows)]
pub fn delete_permanently(path: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    let clear_ro = |p: &Path| {
        if let Ok(m) = std::fs::symlink_metadata(p) {
            let mut perm = m.permissions();
            if perm.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = std::fs::set_permissions(p, perm);
            }
        }
    };
    if meta.is_dir() {
        match std::fs::remove_dir_all(path) {
            Ok(()) => Ok(()),
            Err(_) => {
                // Retry after clearing read-only flags inside.
                for entry in walk(path) {
                    clear_ro(&entry);
                }
                std::fs::remove_dir_all(path)
            }
        }
    } else {
        std::fs::remove_file(path).or_else(|_| {
            clear_ro(path);
            std::fs::remove_file(path)
        })
    }
}

#[cfg(windows)]
fn walk(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    stack.push(p.clone());
                }
                out.push(p);
            }
        }
    }
    out
}

/// "New folder", "New folder (2)", ... that does not exist yet in `dir`.
pub fn unique_name(dir: &Path, stem: &str, ext: &str) -> String {
    for n in 1.. {
        let name = if n == 1 { format!("{stem}{ext}") } else { format!("{stem} ({n}){ext}") };
        if std::fs::symlink_metadata(dir.join(&name)).is_err() {
            return name;
        }
    }
    unreachable!()
}

/// Splits "report.final.pdf" into ("report.final", ".pdf"); folders keep it all.
pub fn split_ext(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Name for a copy placed next to the original: "a - Copy.txt", "a - Copy (2).txt".
pub fn copy_name(dir: &Path, name: &str, is_dir: bool) -> String {
    let (stem, ext) = split_ext(name, is_dir);
    unique_name(dir, &format!("{stem} - Copy"), ext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_split_correctly() {
        assert_eq!(split_ext("a.tar.gz", false), ("a.tar", ".gz"));
        assert_eq!(split_ext(".gitignore", false), (".gitignore", ""));
        assert_eq!(split_ext("folder.v2", true), ("folder.v2", ""));
        assert_eq!(split_ext("noext", false), ("noext", ""));
    }

    #[test]
    fn copies_get_explorer_style_names() {
        let dir = std::env::temp_dir().join(format!("lwk-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        assert_eq!(copy_name(&dir, "a.txt", false), "a - Copy.txt");
        std::fs::write(dir.join("a - Copy.txt"), "x").unwrap();
        assert_eq!(copy_name(&dir, "a.txt", false), "a - Copy (2).txt");
        assert_eq!(unique_name(&dir, "New folder", ""), "New folder");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

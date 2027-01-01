//! The open file. KeePassXC's own program reads and writes it, so the
//! encryption is theirs. The password reaches it through a pipe and the rest
//! through memory: nothing secret is in a command line or on the disk.

use crate::book::{Book, Sum};
use crate::tree::Node;
use rustix::fs::{MemfdFlags, memfd_create};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;
use std::{env, fs};

pub struct Chest {
    pub file: PathBuf,
    word: String,
    pub book: Book,
    /// When it was written last and how long it was: another device may have changed it.
    seen: (SystemTime, u64),
}

impl Drop for Chest {
    fn drop(&mut self) {
        wipe(std::mem::take(&mut self.word));
    }
}

fn wipe(word: String) {
    let mut bytes = word.into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

fn cli(args: &[&str], lines: &[&str]) -> Result<Vec<u8>, String> {
    let mut child = Command::new("keepassxc-cli")
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .env("QT_QPA_PLATFORM", "offscreen")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "KeePassXC is missing, which does the encryption.".to_string())?;
    if let Some(mut pipe) = child.stdin.take() {
        // If it does not want to hear it, its answer says why.
        let _ = pipe.write_all((lines.join("\n") + "\n").as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let said = String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    Err(if said.contains("Invalid credentials") || said.contains("HMAC mismatch") {
        "That is not the right password.".into()
    } else {
        said.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("Enter") && !l.starts_with("Repeat"))
            .last()
            .unwrap_or("It did not work.")
            .into()
    })
}

/// Not quiet, or it would not say why it could not.
fn load(file: &Path, word: &str) -> Result<Book, String> {
    let text = cli(&["export", "-f", "xml", name(file)?], &[word])?;
    let text = String::from_utf8(text).map_err(|e| e.to_string())?;
    // Its question may stand before the file.
    Ok(Book(Node::read(&text[text.find("<?xml").unwrap_or(0)..])?))
}

fn name(file: &Path) -> Result<&str, String> {
    file.to_str().filter(|f| f.starts_with('/')).ok_or_else(|| "The name of that file can't be used.".into())
}

fn seen(file: &Path) -> Result<(SystemTime, u64), String> {
    let about = fs::metadata(file).map_err(|_| "The file is not there any more.".to_string())?;
    Ok((about.modified().map_err(|e| e.to_string())?, about.len()))
}

/// A password that can't be guessed by trying.
fn good(word: &str) -> Result<(), String> {
    if word.chars().count() < 8 || word.contains(['\n', '\r']) {
        return Err("It needs at least eight letters. A few words in a row are good, and easy to remember.".into());
    }
    Ok(())
}

impl Chest {
    pub fn open(file: &Path, word: &str) -> Result<Self, String> {
        let file = fs::canonicalize(file).map_err(|_| "That file is not there.".to_string())?;
        let seen = seen(&file)?;
        Ok(Self { book: load(&file, word)?, file, word: word.into(), seen })
    }

    pub fn make(file: &Path, word: &str) -> Result<Self, String> {
        good(word)?;
        if file.exists() {
            return Err("There is a file with that name already.".into());
        }
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        cli(&["db-create", "-q", "-p", "-t", "800", name(file)?], &[word, word])?;
        let _ = fs::set_permissions(file, fs::Permissions::from_mode(0o600));
        Self::open(file, word)
    }

    /// Changes the newest state of the file, writes it, and reads it again before the old one goes.
    pub fn change<T>(&mut self, what: impl FnOnce(&mut Book) -> Result<T, String>) -> Result<T, String> {
        if seen(&self.file)? != self.seen {
            self.book = load(&self.file, &self.word)?;
            self.seen = seen(&self.file)?;
        }
        let mut next = Book(self.book.0.clone());
        let answer = what(&mut next)?;
        self.put(&next, &self.word)?;
        self.book = next;
        self.seen = seen(&self.file)?;
        Ok(answer)
    }

    pub fn change_word(&mut self, old: &str, new: &str) -> Result<(), String> {
        if old != self.word {
            return Err("That is not the right password.".into());
        }
        good(new)?;
        // The newest state first, if another device changed it.
        self.book = load(&self.file, &self.word)?;
        self.put(&self.book, new)?;
        wipe(std::mem::replace(&mut self.word, new.into()));
        self.seen = seen(&self.file)?;
        Ok(())
    }

    fn put(&self, book: &Book, word: &str) -> Result<(), String> {
        let plain = memfd_create("book", MemfdFlags::empty()).map_err(|e| e.to_string())?;
        let mut plain = fs::File::from(plain);
        plain.write_all(&book.0.write()?).map_err(|e| e.to_string())?;
        let called = self.file.file_name().and_then(|n| n.to_str()).unwrap_or("Passwords.kdbx");
        let (half, before) = (self.file.with_file_name(format!(".{called}.half")), self.file.with_file_name(format!(".{called}.before")));
        let _ = fs::remove_file(&half);
        let done = cli(&["import", "-q", "-p", &format!("/proc/self/fd/{}", plain.as_raw_fd()), name(&half)?], &[word, word])
            .and_then(|_| load(&half, word))
            .and_then(|again| {
                let (is, should): (Vec<Sum>, Vec<Sum>) = (again.sums(), book.sums());
                if is == should { Ok(()) } else { Err("It could not be saved without losing something, so nothing was changed.".into()) }
            });
        if let Err(e) = done {
            let _ = fs::remove_file(&half);
            return Err(e);
        }
        let put = || -> std::io::Result<()> {
            fs::set_permissions(&half, fs::Permissions::from_mode(0o600))?;
            fs::File::open(&half)?.sync_all()?;
            // The last one stays beside it, in case.
            fs::copy(&self.file, &before)?;
            fs::rename(&half, &self.file)
        };
        put().map_err(|e| format!("It could not be saved: {e}"))
    }
}

pub fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default())
}

/// Files with this end in the folders of somebody, not deep and not in hidden ones.
/// If each of them is read, the folder that comes from the internet is too `slow`.
pub fn files(ends: &str, from: &Path, deep: u32, slow: bool) -> Vec<PathBuf> {
    let (mut all, mut left) = (Vec::new(), 3000);
    let mut next = vec![(from.to_path_buf(), deep)];
    while let Some((dir, deep)) = next.pop() {
        for one in fs::read_dir(dir).into_iter().flatten().flatten() {
            left -= 1;
            let (path, called) = (one.path(), one.file_name().to_string_lossy().to_lowercase());
            if left < 0 || called.starts_with('.') {
                continue;
            }
            match one.file_type() {
                Ok(t) if t.is_dir() && deep > 0 && !(slow && called == "google drive") => next.insert(0, (path, deep - 1)),
                Ok(t) if !t.is_dir() && called.ends_with(ends) => all.push(path),
                _ => {}
            }
        }
    }
    all.sort();
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::Typed;

    /// With the real program: what goes in comes out, also by its own way of asking.
    #[test]
    fn with_the_real_keepassxc() {
        let dir = env::temp_dir().join(format!("lwkvault-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("a folder/Passwords.kdbx");
        let word = "gold moon \u{e4} \"rises\"";
        assert!(Chest::make(&file, "short").is_err());
        let mut chest = Chest::make(&file, word).unwrap();
        let typed = |title: &str, password: &str| Typed {
            title: Some(title.into()),
            user: Some("moon".into()),
            password: Some(password.into()),
            notes: Some("two\nlines & <more>".into()),
            code: Some("JBSWY3DPEHPK3PXP".into()),
            ..Typed::default()
        };
        let bank = chest.change(|b| b.keep(None, typed("Bank", "p&<\"' \u{fc}\u{1f319}"))).unwrap();
        let shop = chest.change(|b| b.keep(None, typed("Shop", "second"))).unwrap();
        chest.change(|b| b.keep(Some(&shop), typed("Shop", "third"))).unwrap();
        // Theirs reads it, and changes it.
        let show = cli(&["show", "-q", "-s", "-a", "Password", file.to_str().unwrap(), "/Shop"], &[word]).unwrap();
        assert_eq!(String::from_utf8_lossy(&show).trim(), "third");
        let code = cli(&["show", "-q", "-t", file.to_str().unwrap(), "/Shop"], &[word]).unwrap();
        assert_eq!(String::from_utf8_lossy(&code).trim().len(), 6);
        fs::write(dir.join("a.txt"), "a file in it").unwrap();
        cli(&["attachment-import", "-q", file.to_str().unwrap(), "/Shop", "a.txt", dir.join("a.txt").to_str().unwrap()], &[word]).unwrap();
        cli(&["add", "-q", "-u", "x", "-g", file.to_str().unwrap(), "/From elsewhere"], &[word]).unwrap();
        // What another program added meanwhile stays.
        chest.change(|b| b.remove(&bank)).unwrap();
        assert_eq!(chest.book.list().as_array().unwrap().len(), 3);
        let out = dir.join("out.txt");
        cli(&["attachment-export", "-q", file.to_str().unwrap(), "/Shop", "a.txt", out.to_str().unwrap()], &[word]).unwrap();
        assert_eq!(fs::read_to_string(&out).unwrap(), "a file in it");

        assert!(chest.change_word("wrong", "another good one").is_err());
        chest.change_word(word, "another good one").unwrap();
        drop(chest);
        assert_eq!(Chest::open(&file, word).err().as_deref(), Some("That is not the right password."));
        let chest = Chest::open(&file, "another good one").unwrap();
        assert_eq!(chest.book.secret(&shop, "password").as_deref(), Some("third"));
        assert_eq!(chest.book.secret(&bank, "password").as_deref(), Some("p&<\"' \u{fc}\u{1f319}"));
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(files(".kdbx", &dir, 2, false), std::slice::from_ref(&file));
        // Nothing of it lies around in plain.
        for one in fs::read_dir(dir.join("a folder")).unwrap().flatten() {
            let bytes = fs::read(one.path()).unwrap();
            assert!(!bytes.windows(5).any(|w| w == b"third") && !one.path().to_string_lossy().ends_with(".half"));
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}

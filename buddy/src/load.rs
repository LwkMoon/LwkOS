//! Fetches something big from the internet, once, when it is asked for. It goes on where it stopped,
//! and nothing is used before it is exactly the file it should be.

use crate::pc::said;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

pub struct Thing {
    pub url: &'static str,
    pub size: u64,
    pub sha: &'static str,
}

/// What is on its way, so that nothing is fetched twice at once.
static COMING: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

impl Thing {
    pub fn there(&self, at: &Path) -> bool {
        fs::metadata(at).is_ok_and(|m| m.len() == self.size)
    }

    /// `tell` hears how far it is, in percent.
    pub fn fetch(&self, to: &Path, tell: impl Fn(u64)) -> Result<(), String> {
        if self.there(to) {
            return Ok(());
        }
        {
            let mut coming = COMING.lock().map_err(|e| e.to_string())?;
            if coming.contains(&self.url) {
                return Err("busy".into());
            }
            coming.push(self.url);
        }
        let done = self.get(to, tell);
        if let Ok(mut coming) = COMING.lock() {
            coming.retain(|u| *u != self.url);
        }
        done
    }

    fn get(&self, to: &Path, tell: impl Fn(u64)) -> Result<(), String> {
        let (part, home) = (to.with_extension("part"), to.parent().ok_or("no folder")?);
        fs::create_dir_all(home).map_err(|e| e.to_string())?;
        let got = || fs::metadata(&part).map_or(0, |m| m.len());
        if got() > self.size {
            let _ = fs::remove_file(&part);
        }
        // A disk that is full to the last byte makes everything else fall over.
        let room = said("df", &["-B1", "--output=avail", &home.display().to_string()]).and_then(|t| t.lines().last()?.trim().parse().ok());
        if room.is_some_and(|r: u64| r < self.size - got() + 700_000_000) {
            return Err("no room".into());
        }
        if got() < self.size {
            let mut curl = Command::new("curl")
                .args([
                    "-q",
                    "-fsSL",
                    "-C",
                    "-",
                    "--proto",
                    "=https",
                    "--connect-timeout",
                    "20",
                    "--speed-limit",
                    "1000",
                    "--speed-time",
                    "60",
                ])
                .args(["--retry", "3", "--max-filesize", &self.size.to_string(), "-o"])
                .arg(&part)
                .args(["--url", self.url])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
            loop {
                match curl.try_wait() {
                    Ok(Some(s)) if s.success() => break,
                    Ok(None) => {
                        tell((got() * 100 / self.size).min(99));
                        thread::sleep(Duration::from_millis(500));
                    }
                    _ => return Err("download failed".into()),
                }
            }
        }
        if !said("sha256sum", &[&part.display().to_string()]).is_some_and(|t| t.starts_with(self.sha)) {
            let _ = fs::remove_file(&part);
            return Err("the file is not the one i expected".into());
        }
        fs::rename(&part, to).map_err(|e| e.to_string())
    }
}

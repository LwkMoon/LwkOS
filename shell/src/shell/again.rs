//! What was open before the PC was turned off opens again.

use super::*;
use std::{env, fs};

/// The desktop is there before the apps come.
const WAIT: Duration = Duration::from_secs(6);
/// While the PC turns off, the windows go one after the other. That is not worth remembering.
const CALM: Duration = Duration::from_secs(10);

pub(super) struct Again {
    since: Instant,
    open: Vec<String>,
    kept: Vec<String>,
    /// What is opened in a moment.
    waits: Vec<String>,
    over: bool,
}

fn file() -> PathBuf {
    let own = env::var_os("XDG_STATE_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    own.unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/state")).join("lwkos/open-apps")
}

/// Every start of the PC has a number of its own.
fn boot() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default().trim().to_string()
}

/// The start it was written in, and the apps, one on each line.
fn read(text: &str) -> (&str, Vec<String>) {
    let mut lines = text.lines();
    (lines.next().unwrap_or(""), lines.filter(|l| !l.is_empty()).map(String::from).collect())
}

fn write(apps: &[String]) {
    let file = file();
    let _ = file.parent().map(fs::create_dir_all);
    let new = file.with_extension("new");
    if let Err(e) = fs::write(&new, format!("{}\n{}\n", boot(), apps.join("\n"))).and_then(|()| fs::rename(new, file)) {
        eprintln!("cannot remember what is open: {e}");
    }
}

impl Again {
    pub(super) fn new(on: bool) -> Self {
        let text = fs::read_to_string(file()).unwrap_or_default();
        let (then, apps) = read(&text);
        let fresh = then != boot();
        if fresh {
            // If one of them takes everything down, the next start is a quiet one.
            write(&[]);
        }
        let (kept, waits) = if fresh { (Vec::new(), if on { apps } else { Vec::new() }) } else { (apps, Vec::new()) };
        Self { since: Instant::now(), open: Vec::new(), kept, waits, over: false }
    }
}

impl Shell {
    pub(super) fn tick_again(&mut self) {
        if !self.again.waits.is_empty() && self.again.since.elapsed() > WAIT {
            for id in std::mem::take(&mut self.again.waits) {
                // Some start by themselves after you log in.
                if self.windows_of(&id).is_empty() {
                    self.start(&id);
                }
            }
        }
        let now = self.open_apps();
        if now != self.again.open {
            (self.again.open, self.again.since) = (now, Instant::now());
        }
        if self.again.waits.is_empty() && self.again.since.elapsed() > CALM && self.again.open != self.again.kept && !self.again.over {
            write(&self.again.open);
            self.again.kept.clone_from(&self.again.open);
        }
    }

    /// The PC is about to turn off.
    pub(super) fn remember(&mut self) {
        write(&self.open_apps());
        self.again.over = true;
    }

    fn open_apps(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for w in self.windows.iter().filter(|w| w.about.shown()) {
            let id = self.key(&w.about);
            if !all.contains(&id) && self.shelf.apps.iter().any(|a| a.id == id) {
                all.push(id);
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote() {
        assert_eq!(read("abc\nfoot\nlwkstore\n"), ("abc", vec!["foot".to_string(), "lwkstore".to_string()]));
        assert_eq!(read("abc\n\n"), ("abc", vec![]));
        assert_eq!(read(""), ("", vec![]));
    }
}

//! A few apps that come straight from the ones who make them.

use crate::catalog::App;
use serde_json::{Value, json};
use std::process::Command;

struct Maker {
    /// The package.
    name: &'static str,
    called: &'static str,
    by: &'static str,
    summary: &'static str,
    about: &'static [&'static str],
    kinds: &'static [&'static str],
    words: &'static [&'static str],
    site: &'static str,
    /// What starts it.
    run: &'static str,
    /// Who has the same icon on Flathub.
    like: &'static [&'static str],
}

const BEFORE: &str = "lwk.maker.";
/// Many packages at once. This one says whether they are there.
const TOOLS: &str = "build-essential";

const ALL: [Maker; 4] = [
    Maker {
        name: "opera-gx-stable",
        called: "Opera GX",
        by: "Opera",
        summary: "The browser for people who play",
        about: &[
            "A browser with limits for memory, processor and network, so games keep what they need, and with a look that can be changed down to the sounds.",
        ],
        kinds: &["Network"],
        words: &["browser", "web", "internet", "gaming"],
        site: "https://www.opera.com/gx",
        run: "opera-gx",
        like: &["com.opera.opera-gx", "com.opera.OperaGX", "com.opera.gx", "com.opera.Opera"],
    },
    Maker {
        name: "claude-desktop",
        called: "Claude",
        by: "Anthropic",
        summary: "Chat, and get work done with Claude",
        about: &["The official app for Linux, in beta. You sign in with your own account."],
        kinds: &["Office", "Development"],
        words: &["ai", "chat", "assistant", "claude code"],
        site: "https://claude.com/download",
        run: "claude-desktop",
        like: &[],
    },
    Maker {
        name: "code",
        called: "Visual Studio Code",
        by: "Microsoft",
        summary: "Write code, with all your tools at hand",
        about: &[
            "The version from Microsoft itself. It is not in a box like the one on Flathub, so it finds the compilers and tools on this PC.",
        ],
        kinds: &["Development"],
        words: &["editor", "ide", "programming", "vscode"],
        site: "https://code.visualstudio.com",
        run: "code",
        like: &["com.visualstudio.code"],
    },
    Maker {
        name: TOOLS,
        called: "Developer tools",
        by: "Debian",
        summary: "Everything to write software, at once",
        about: &[
            "Git and GitHub's gh, C and C++ with CMake and a debugger, Rust through rustup, Node with npm, and Python with pip, venv and pipx. Open shows a terminal.",
            "It takes about 1.5 GB. Removing it keeps Git, and what Rust keeps in your own folder.",
        ],
        kinds: &["Development"],
        words: &["git", "github", "rust", "cargo", "node", "npm", "python", "pip", "compiler", "gcc", "c++", "programming", "terminal"],
        site: "https://www.debian.org",
        run: "foot",
        like: &[],
    },
];

/// The package behind an id of ours.
pub fn package(id: &str) -> Option<&'static str> {
    let name = id.strip_prefix(BEFORE)?;
    ALL.iter().find(|m| m.name == name).map(|m| m.name)
}

/// Where its icon can be found.
pub fn like(id: &str) -> &'static [&'static str] {
    let name = package(id);
    ALL.iter().find(|m| Some(m.name) == name).map_or(&[], |m| m.like)
}

/// The same app again, packed by Flathub.
pub fn twin(id: &str, name: &str) -> bool {
    ALL.iter().any(|m| m.like.contains(&id) && m.called == name)
}

pub fn command(id: &str) -> Option<Command> {
    let name = package(id)?;
    ALL.iter().find(|m| m.name == name).map(|m| Command::new(m.run))
}

pub fn apps() -> impl Iterator<Item = App> {
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect();
    ALL.iter().map(move |m| App {
        id: format!("{BEFORE}{}", m.name),
        name: m.called.into(),
        summary: m.summary.into(),
        maker: m.by.into(),
        license: if m.name == TOOLS { "GPL-3.0-or-later" } else { "LicenseRef-proprietary" }.into(),
        words: words(m.words),
        kinds: words(m.kinds),
        about: m.about.iter().map(|a| (false, a.to_string())).collect(),
        links: vec![("homepage".into(), m.site.into())],
        checked: true,
        ..App::default()
    })
}

/// Which of them are on this PC.
pub fn installed() -> Vec<Value> {
    let mut ask = Command::new("dpkg-query");
    ask.args(["-W", "-f", "${Package}\t${db:Status-Status}\t${Version}\t${Installed-Size}\n"]).args(ALL.map(|m| m.name));
    // It also complains about those that are not there.
    let said = ask.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    read(&said)
}

fn read(said: &str) -> Vec<Value> {
    let row = |line: &str| {
        let mut part = line.split('\t');
        let (name, state, version) = (part.next()?, part.next()?, part.next()?);
        let size = part.next()?.parse::<f64>().unwrap_or(0.0) * 1024.0 / 1e6;
        let size = if name == TOOLS { String::new() } else { format!("{size:.1} MB") };
        let maker = ALL.iter().find(|m| m.name == name).filter(|_| state == "installed")?;
        Some(json!({ "id": format!("{BEFORE}{name}"), "name": maker.called, "version": version, "size": size }))
    };
    said.lines().filter_map(row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_known_ones() {
        assert_eq!(package("lwk.maker.code"), Some("code"));
        assert!(package("lwk.maker.bash").is_none() && package("code").is_none() && command("lwk.maker.x;y").is_none());
        assert_eq!(apps().count(), 4);
        assert!(apps().all(|a| crate::work::is_id(&a.id)));
        // The script that runs as root knows the same ones.
        let script = include_str!("../data/lwk-maker");
        assert!(ALL.iter().all(|m| script.contains(&format!("\n    {})\n", m.name))));
    }

    #[test]
    fn reads_what_is_installed() {
        let list = read("code\tinstalled\t1.9\t400000\nopera-gx-stable\tconfig-files\t1\t5\nbash\tinstalled\t5\t1\n");
        assert_eq!(list.len(), 1);
        assert_eq!((list[0]["id"].as_str(), list[0]["size"].as_str()), (Some("lwk.maker.code"), Some("409.6 MB")));
    }
}

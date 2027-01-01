//! Which app opens what, after the rules all desktops on Linux share.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::fsx::home;

/// Starts a program that goes on when this window is closed.
pub fn start(command: &mut Command) -> bool {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // SAFETY: setsid is allowed between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let Ok(mut child) = command.spawn() else { return false };
    std::thread::spawn(move || child.wait());
    true
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// The name of its file, like `org.gnome.Evince.desktop`.
    pub id: String,
    pub name: String,
    exec: String,
    terminal: bool,
    kinds: Vec<String>,
    /// It can be given a file at all.
    takes: bool,
}

fn folder(var: &str, usual: &str) -> PathBuf {
    std::env::var_os(var).filter(|d| !d.is_empty()).map_or_else(|| home().join(usual), PathBuf::from)
}

/// Where apps and lists are, the ones of this person first.
fn data_folders() -> Vec<PathBuf> {
    let mut out = vec![folder("XDG_DATA_HOME", ".local/share")];
    let others = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    out.extend(others.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    for usual in ["/usr/local/share", "/usr/share", "/var/lib/flatpak/exports/share"] {
        out.push(usual.into());
    }
    out.push(home().join(".local/share/flatpak/exports/share"));
    let mut seen = HashSet::new();
    out.retain(|d| seen.insert(d.clone()));
    out
}

/// The part under [`section`] of such a file.
fn section<'a>(text: &'a str, name: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let head = format!("[{name}]");
    text.lines()
        .map(str::trim)
        .skip_while(move |l| *l != head)
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
}

fn parse(id: &str, text: &str) -> Option<App> {
    let all: HashMap<&str, &str> = section(text, "Desktop Entry").collect();
    let is = |k: &str| all.get(k).is_some_and(|v| *v == "true");
    if is("Hidden") || all.get("Type").is_some_and(|t| *t != "Application") {
        return None;
    }
    let exec = (*all.get("Exec")?).to_owned();
    let kinds: Vec<String> = all.get("MimeType").unwrap_or(&"").split(';').filter(|k| !k.is_empty()).map(str::to_owned).collect();
    let takes = ["%f", "%F", "%u", "%U"].iter().any(|p| exec.contains(p));
    // Apps that are only there to open something are not in the menu.
    if is("NoDisplay") && kinds.is_empty() {
        return None;
    }
    Some(App { id: id.to_owned(), name: (*all.get("Name")?).to_owned(), exec, terminal: is("Terminal"), kinds, takes })
}

pub fn all() -> Vec<App> {
    let mut found: BTreeMap<String, Option<App>> = BTreeMap::new();
    for dir in data_folders() {
        for file in std::fs::read_dir(dir.join("applications")).into_iter().flatten().flatten() {
            let id = file.file_name().to_string_lossy().into_owned();
            if id.ends_with(".desktop") && !found.contains_key(&id) {
                let app = std::fs::read_to_string(file.path()).ok().and_then(|t| parse(&id, &t));
                found.insert(id, app);
            }
        }
    }
    let mut out: Vec<App> = found.into_values().flatten().collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

// ---------------------------------------------------------------------------
// What a file is

#[derive(Default)]
struct Kinds {
    /// By the end of the name, in small letters: (how sure, kind).
    ends: HashMap<String, (u32, String)>,
    whole: HashMap<String, String>,
    parents: HashMap<String, Vec<String>>,
}

fn read_kinds(globs: &str, parents: &str) -> Kinds {
    let mut out = Kinds::default();
    for line in globs.lines().filter(|l| !l.starts_with('#')) {
        let mut part = line.splitn(4, ':');
        let (Some(sure), Some(kind), Some(glob)) = (part.next(), part.next(), part.next()) else { continue };
        let (sure, glob) = (sure.parse().unwrap_or(50), glob.to_lowercase());
        match glob.strip_prefix('*') {
            Some(end) if !end.contains(['*', '?', '[']) => {
                let old = out.ends.get(end).map_or(0, |o| o.0);
                if sure > old {
                    out.ends.insert(end.to_owned(), (sure, kind.to_owned()));
                }
            }
            None if !glob.contains(['?', '[', '*']) => {
                out.whole.entry(glob).or_insert_with(|| kind.to_owned());
            }
            _ => {}
        }
    }
    for line in parents.lines() {
        if let Some((kind, parent)) = line.split_once(' ') {
            out.parents.entry(kind.to_owned()).or_default().push(parent.to_owned());
        }
    }
    out
}

fn kinds() -> &'static Kinds {
    static KINDS: OnceLock<Kinds> = OnceLock::new();
    KINDS.get_or_init(|| {
        let both = |name: &str| {
            let all = data_folders().into_iter().filter_map(|d| std::fs::read_to_string(d.join("mime").join(name)).ok());
            all.collect::<Vec<_>>().join("\n")
        };
        read_kinds(&both("globs2"), &both("subclasses"))
    })
}

impl Kinds {
    fn by_name(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        if let Some(kind) = self.whole.get(&name) {
            return Some(kind);
        }
        // The longest end wins: .tar.gz and not .gz
        let ends = name.char_indices().filter(|(i, c)| *c == '.' && *i > 0).map(|(i, _)| &name[i..]);
        ends.filter_map(|e| self.ends.get(e)).map(|(_, kind)| kind.as_str()).next()
    }

    /// The kind itself, and then everything it also is.
    fn family(&self, kind: &str) -> Vec<String> {
        let mut out = vec![kind.to_owned()];
        let mut i = 0;
        while i < out.len() && out.len() < 30 {
            let more = self.parents.get(&out[i]).cloned().unwrap_or_default();
            out.extend(more);
            i += 1;
        }
        if kind.starts_with("text/") {
            out.push("text/plain".into());
        }
        let mut seen = HashSet::new();
        // Everything is that, so it says nothing.
        out.retain(|k| k != "application/octet-stream" && seen.insert(k.clone()));
        out
    }
}

pub fn kind_of(path: &Path) -> String {
    if path.is_dir() {
        return "inode/directory".into();
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if let Some(kind) = kinds().by_name(&name) {
        return kind.to_owned();
    }
    let mut start = Vec::new();
    let _ = std::fs::File::open(path).map(|f| f.take(4096).read_to_end(&mut start));
    by_content(&start).into()
}

fn by_content(start: &[u8]) -> &'static str {
    match start {
        [0x7F, b'E', b'L', b'F', ..] => "application/x-executable",
        [b'#', b'!', ..] => "application/x-shellscript",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'%', b'P', b'D', b'F', ..] => "application/pdf",
        [b'P', b'K', 3, 4, ..] => "application/zip",
        _ if start.contains(&0) => "application/octet-stream",
        _ => "text/plain",
    }
}

// ---------------------------------------------------------------------------
// Who opens it

fn own_list() -> PathBuf {
    folder("XDG_CONFIG_HOME", ".config").join("mimeapps.list")
}

fn lists() -> Vec<String> {
    let mut files = vec![own_list(), "/etc/xdg/mimeapps.list".into()];
    files.extend(data_folders().into_iter().map(|d| d.join("applications/mimeapps.list")));
    files.into_iter().filter_map(|f| std::fs::read_to_string(f).ok()).collect()
}

/// Everybody who can open this, the usual one first.
pub fn for_kind(kind: &str) -> Vec<App> {
    pick(&kinds().family(kind), &all(), &lists())
}

fn pick(family: &[String], apps: &[App], lists: &[String]) -> Vec<App> {
    let mut out: Vec<App> = Vec::new();
    let mut add = |app: &App| {
        if !out.contains(app) {
            out.push(app.clone());
        }
    };
    for kind in family {
        for part in ["Default Applications", "Added Associations"] {
            for list in lists {
                let named = section(list, part).filter(|(k, _)| k == kind).flat_map(|(_, v)| v.split(';'));
                named.filter_map(|id| apps.iter().find(|a| a.id == id)).for_each(&mut add);
            }
        }
        apps.iter().filter(|a| a.kinds.contains(kind)).for_each(&mut add);
    }
    out
}

/// Remembers who opens this kind from now on.
pub fn make_usual(kind: &str, app: &App) -> std::io::Result<()> {
    let file = own_list();
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, with_usual(&text, kind, &app.id))
}

fn with_usual(text: &str, kind: &str, id: &str) -> String {
    const HEAD: &str = "[Default Applications]";
    let line = format!("{kind}={id}");
    let (mut out, mut inside, mut done) = (Vec::new(), false, false);
    for old in text.lines() {
        if old.trim().starts_with('[') {
            inside = old.trim() == HEAD;
            out.push(old.to_owned());
            if inside && !done {
                out.push(line.clone());
                done = true;
            }
        } else if !(inside && old.split('=').next().is_some_and(|k| k.trim() == kind)) {
            out.push(old.to_owned());
        }
    }
    if !done {
        out.insert(0, line);
        out.insert(0, HEAD.to_owned());
    }
    out.join("\n") + "\n"
}

/// The words of a start line, without the quotes.
fn words(exec: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    let mut all = exec.chars();
    while let Some(c) = all.next() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            '\\' if quoted => word.extend(all.next()),
            ' ' if !quoted => {
                if any || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                any = false;
            }
            c => word.push(c),
        }
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    out
}

fn line_for(app: &App, files: &[PathBuf]) -> Vec<String> {
    let plain = || files.iter().map(|f| f.to_string_lossy().into_owned());
    let mut out = Vec::new();
    for word in words(&app.exec) {
        match word.as_str() {
            "%f" => out.extend(plain().take(1)),
            "%F" => out.extend(plain()),
            "%u" => out.extend(files.iter().take(1).map(|f| crate::winshell::address(f))),
            "%U" => out.extend(files.iter().map(|f| crate::winshell::address(f))),
            "%c" => out.push(app.name.clone()),
            "%i" | "%k" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
            other => out.push(other.replace("%%", "%")),
        }
    }
    if !app.takes {
        out.extend(plain());
    }
    out
}

pub fn run(app: &App, files: &[PathBuf]) -> bool {
    let mut line = line_for(app, files);
    if app.terminal {
        line.insert(0, "foot".into());
    }
    let Some((program, rest)) = line.split_first() else { return false };
    let mut command = Command::new(program);
    command.args(rest);
    if let Some(dir) = files.first().and_then(|f| f.parent()) {
        command.current_dir(dir);
    }
    start(&mut command)
}

/// Opens a file the usual way. `Ok(false)`: nobody here can.
pub fn open(path: &Path) -> Result<bool, String> {
    let kind = kind_of(path);
    let may_run = std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o100 != 0);
    let program = ["application/x-executable", "application/x-pie-executable", "application/vnd.appimage", "application/x-iso9660-appimage"]
        .contains(&kind.as_str());
    if program && may_run {
        let mut command = Command::new(path);
        command.current_dir(path.parent().unwrap_or(Path::new("/")));
        return if start(&mut command) { Ok(true) } else { Err("This program does not start".into()) };
    }
    // An AppImage without the permission is asked about first.
    if program && for_kind(&kind).is_empty() {
        return Err("This is a program. To allow it, switch on \"May run as a program\" in its Properties.".into());
    }
    let Some(app) = for_kind(&kind).into_iter().next() else { return Ok(false) };
    if run(&app, &[path.to_path_buf()]) { Ok(true) } else { Err(format!("{} does not start", app.name)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWER: &str = "[Desktop Entry]\nType=Application\nName=Viewer\nExec=\"/opt/My Viewer/run\" --open %U\nMimeType=image/png;image/jpeg;\n[Desktop Action new]\nName=Other\nExec=other\n";

    #[test]
    fn files_are_known_by_the_longest_end() {
        let k = read_kinds(
            "50:application/gzip:*.gz\n50:application/x-compressed-tar:*.tar.gz\n50:text/x-makefile:makefile\n50:image/png:*.png\n40:x/other:*.png\n",
            "text/x-makefile text/plain\napplication/x-compressed-tar application/gzip\n",
        );
        assert_eq!(k.by_name("Backup.TAR.GZ"), Some("application/x-compressed-tar"));
        assert_eq!(k.by_name("a.b.gz"), Some("application/gzip"));
        assert_eq!(k.by_name("Makefile"), Some("text/x-makefile"));
        assert_eq!(k.by_name("photo.png"), Some("image/png"));
        assert_eq!(k.by_name(".png"), None);
        assert_eq!(k.family("text/x-makefile"), ["text/x-makefile", "text/plain"]);
        assert_eq!(by_content(b"hello"), "text/plain");
        assert_eq!(by_content(b"\x7fELF\x02"), "application/x-executable");
    }

    #[test]
    fn the_usual_app_comes_first() {
        let app = |id: &str, kinds: &[&str]| App { id: id.into(), name: id.into(), kinds: kinds.iter().map(|k| k.to_string()).collect(), ..App::default() };
        let apps = [app("a.desktop", &["image/png"]), app("b.desktop", &["image/png"]), app("c.desktop", &["text/plain"])];
        let list = with_usual("", "image/png", "b.desktop");
        let ids = |v: Vec<App>| v.into_iter().map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(ids(pick(&["image/png".into()], &apps, &[list])), ["b.desktop", "a.desktop"]);
        assert_eq!(ids(pick(&["text/x-rust".into(), "text/plain".into()], &apps, &[])), ["c.desktop"]);
        let twice = with_usual("[Added Associations]\nx/y=z\n[Default Applications]\nimage/png=a.desktop\na/b=c\n", "image/png", "b.desktop");
        assert_eq!(twice, "[Added Associations]\nx/y=z\n[Default Applications]\nimage/png=b.desktop\na/b=c\n");
    }

    #[test]
    fn start_lines_are_followed() {
        let app = parse("viewer.desktop", VIEWER).unwrap();
        assert_eq!(app.name, "Viewer");
        let files = [PathBuf::from("/tmp/a b.png")];
        assert_eq!(line_for(&app, &files), ["/opt/My Viewer/run", "--open", "file:///tmp/a%20b.png"]);
        let old = App { exec: "old".into(), ..App::default() };
        assert_eq!(line_for(&old, &files), ["old", "/tmp/a b.png"]);
        assert!(parse("x.desktop", "[Desktop Entry]\nName=x\nExec=x\nNoDisplay=true\n").is_none());
    }
}

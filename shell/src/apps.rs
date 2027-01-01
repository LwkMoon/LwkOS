//! The installed apps, read from their .desktop files.

use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, thread};

/// The name of this desktop for `OnlyShowIn` and `NotShowIn`.
const DESKTOP: &str = "LwkOS";
/// Names that say what an app is for.
const NAMES: [(&str, &str); 1] = [("foot", "Terminal")];
/// Helpers that come with an app and would show it twice.
const TWINS: [&str; 2] = ["footclient", "foot-server"];
/// It comes along as the engine of LwkVault. Who gets it from the store sees it.
const ENGINE: &str = "/usr/share/applications/org.keepassxc.KeePassXC.desktop";

/// How we call an app that says who it is by its id.
pub fn called(id: &str) -> &str {
    NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(id)).map_or(id, |n| n.1)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// The name of its file, without `.desktop`.
    pub id: String,
    pub name: String,
    pub icon: String,
    /// Other words people look for, in small letters.
    pub also: String,
    pub exec: Vec<String>,
    /// What its windows call themselves, if that is not the id.
    pub class: String,
    pub terminal: bool,
    pub folder: Option<PathBuf>,
}

impl App {
    /// Does a window with this name belong to it?
    pub fn owns(&self, window: &str) -> bool {
        // "Opera GX" and opera-gx are the same.
        let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let last = |s: &str| bare(s.rsplit('.').next().unwrap_or(s));
        let same = |s: &str| !bare(s).is_empty() && bare(s) == bare(window);
        let ends = !last(window).is_empty() && last(&self.id) == last(window);
        ends || [&*self.id, &*self.class, &*self.name, self.program()].into_iter().any(same)
    }

    /// What really runs, also if it comes in a box.
    fn program(&self) -> &str {
        let boxed = self.exec.iter().find_map(|w| w.strip_prefix("--command="));
        let first = self.exec.first().map_or("", |w| w.rsplit('/').next().unwrap_or(w));
        boxed.unwrap_or(if ["flatpak", "foot", "env", "sh", "bash", "python3"].contains(&first) { "" } else { first })
    }

    pub fn start(&self) -> bool {
        let mut words = self.exec.clone();
        if self.terminal {
            // Under its own name, so the dock shows its icon and not the terminal's.
            words.splice(0..0, ["foot".into(), format!("--app-id={}", self.id), format!("--title={}", self.name), "--".into()]);
        }
        let Some((program, args)) = words.split_first() else {
            return false;
        };
        let mut command = Command::new(program);
        command.args(args);
        if let Some(folder) = self.folder.as_ref().filter(|f| f.is_dir()) {
            command.current_dir(folder);
        }
        run(&mut command)
    }
}

/// Starts a program and forgets it.
pub fn run(command: &mut Command) -> bool {
    match command.stdin(Stdio::null()).spawn() {
        Ok(mut child) => {
            thread::spawn(move || child.wait());
            true
        }
        Err(e) => {
            eprintln!("could not start {:?}: {e}", command.get_program());
            false
        }
    }
}

/// Folders with shared data, the most important first.
pub fn data() -> Vec<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let own = env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map_or_else(|| home.join(".local/share"), PathBuf::from);
    let all = env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut list = vec![own.clone()];
    list.extend(all.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    list.extend([own.join("flatpak/exports/share"), "/var/lib/flatpak/exports/share".into()]);
    let mut seen = HashSet::new();
    list.retain(|d| seen.insert(d.clone()));
    list
}

/// Everything that belongs in the launcher, by name.
pub fn installed() -> Vec<App> {
    let language = env::var("LC_ALL").or_else(|_| env::var("LC_MESSAGES")).or_else(|_| env::var("LANG")).unwrap_or_default();
    let mut found: HashMap<String, Option<App>> = HashMap::new();
    for dir in data() {
        read_folder(&dir.join("applications"), "", &language, &mut found);
    }
    let mut list: Vec<App> = found.into_values().flatten().collect();
    list.sort_by_cached_key(|a| (a.name.to_lowercase(), a.id.clone()));
    list
}

/// Android brings its own clock, camera and calculator. This PC has those already.
fn inner(id: &str) -> bool {
    let own = ["waydroid.com.android.", "waydroid.org.lineageos."];
    own.iter().any(|o| id.starts_with(o)) && !id.ends_with(".settings")
}

/// The first file with an id wins, also if it only hides the app.
fn read_folder(dir: &Path, before: &str, language: &str, found: &mut HashMap<String, Option<App>>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path == Path::new(ENGINE) {
            continue;
        }
        if path.is_dir() {
            // Not deeper than anyone needs, in case of a loop.
            if before.matches('-').count() < 3 {
                read_folder(&path, &format!("{before}{name}-"), language, found);
            }
        } else if let Some(id) = name.strip_suffix(".desktop").map(|n| format!("{before}{n}")) {
            if let (Entry::Vacant(place), Ok(text)) = (found.entry(id.clone()), fs::read_to_string(&path)) {
                place.insert(parse(&id, &text, language).filter(|_| !TWINS.contains(&id.as_str()) && !inner(&id)));
            }
        }
    }
}

/// None if the app should not be shown.
fn parse(id: &str, text: &str, language: &str) -> Option<App> {
    describe(id, text, language, true)
}

/// The same for what starts by itself, which nobody has to see. LwkMonitor needs it.
#[allow(dead_code)]
pub fn starter(id: &str, text: &str) -> Option<App> {
    describe(id, text, &env::var("LANG").unwrap_or_default(), false)
}

fn describe(id: &str, text: &str, language: &str, seen: bool) -> Option<App> {
    let mut keys: HashMap<&str, &str> = HashMap::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        } else if let Some((key, value)) = line.split_once('=').filter(|_| inside && !line.starts_with('#')) {
            keys.entry(key.trim()).or_insert(value.trim());
        }
    }
    let get = |key: &str| keys.get(key).copied().unwrap_or_default();
    let yes = |key: &str| get(key) == "true";
    let lists = |key: &str| get(key).split(';').any(|d| d == DESKTOP);
    if get("Type") != "Application" || (seen && yes("NoDisplay")) || yes("Hidden") || lists("NotShowIn") {
        return None;
    }
    if !get("OnlyShowIn").is_empty() && !lists("OnlyShowIn") {
        return None;
    }
    if !get("TryExec").is_empty() && !exists(get("TryExec")) {
        return None;
    }
    // "de_DE.UTF-8" is looked up as de_DE, then de, then without.
    let place = language.split(['.', '@']).next().unwrap_or_default();
    let short = place.split('_').next().unwrap_or_default();
    let local = |key: &str| {
        let named = |l: &str| keys.get(format!("{key}[{l}]").as_str()).copied().filter(|v| !v.is_empty());
        plain(named(place).or_else(|| named(short)).unwrap_or_else(|| get(key)))
    };
    let exec = split(&plain(get("Exec")), &local("Name"));
    let name = NAMES.iter().find(|n| n.0 == id).map_or_else(|| local("Name"), |n| n.1.into());
    if name.is_empty() || exec.is_empty() {
        return None;
    }
    Some(App {
        id: id.into(),
        name,
        icon: get("Icon").into(),
        also: format!("{} {} {} {}", get("Name"), local("GenericName"), local("Keywords"), get("Keywords")).to_lowercase(),
        exec,
        class: get("StartupWMClass").into(),
        terminal: yes("Terminal"),
        folder: Some(PathBuf::from(plain(get("Path")))).filter(|p| !p.as_os_str().is_empty()),
    })
}

/// Undoes the escapes every value can have.
fn plain(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// Takes a command line apart. No shell is involved, so nothing in it is run.
fn split(line: &str, name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut some, mut quoted) = (false, false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                some = true;
            }
            '\\' if quoted => word.extend(chars.next()),
            ' ' | '\t' if !quoted => {
                if some || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                some = false;
            }
            // There are no files to hand over, so most codes stand for nothing.
            '%' => match chars.next() {
                Some('%') => word.push('%'),
                Some('c') => word.push_str(name),
                _ => {}
            },
            c => word.push(c),
        }
    }
    if some || !word.is_empty() {
        words.push(word);
    }
    words
}

pub fn exists(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    env::var_os("PATH").is_some_and(|p| env::split_paths(&p).any(|d| d.join(program).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# x\n[Desktop Entry]\nType=Application\nName=Files\nName[de]=Dateien\nGenericName=File manager\n\
        Exec=files --new %U\nIcon=folder\nStartupWMClass=LwkFiles\n[Desktop Action a]\nName=Wrong\nExec=wrong\n";

    #[test]
    fn a_file_becomes_an_app() {
        let app = parse("com.lwk.files", FILE, "en_US.UTF-8").unwrap();
        assert_eq!((app.name.as_str(), app.icon.as_str()), ("Files", "folder"));
        assert_eq!(app.exec, ["files", "--new"]);
        assert!(app.also.contains("file manager"));
        assert_eq!(parse("x", FILE, "de_AT.UTF-8").unwrap().name, "Dateien");
        // The terminal has a plain name, and is still found by its own.
        let foot = parse("foot", &FILE.replace("Name=Files", "Name=Foot"), "").unwrap();
        assert!(foot.name == "Terminal" && foot.also.contains("foot"));
        assert_eq!((called("foot"), called("Chat")), ("Terminal", "Chat"));
    }

    #[test]
    fn hidden_apps_stay_hidden() {
        for line in ["NoDisplay=true", "Hidden=true", "OnlyShowIn=KDE;", "NotShowIn=GNOME;LwkOS;", "TryExec=/no/such/file"] {
            let text = FILE.replace("Icon=folder", line);
            assert_eq!(parse("x", &text, ""), None, "{line}");
        }
        assert!(parse("x", &FILE.replace("Icon=folder", "OnlyShowIn=KDE;LwkOS;"), "").is_some());
        assert_eq!(parse("x", "", ""), None);
    }

    #[test]
    fn command_lines() {
        assert_eq!(split("a  b\tc", ""), ["a", "b", "c"]);
        assert_eq!(split(r#""/opt/My App/run" --name=%c %f "a \"b\"" 5%%"#, "Moon"), ["/opt/My App/run", "--name=Moon", r#"a "b""#, "5%"]);
        assert_eq!(split(r#"x "" %"#, ""), ["x", ""]);
        // What looks like shell stays plain text.
        assert_eq!(split("x ; rm $(y)", ""), ["x", ";", "rm", "$(y)"]);
    }

    #[test]
    fn windows_find_their_app() {
        let app = parse("com.lwk.Files", FILE, "").unwrap();
        for name in ["com.lwk.Files", "com.lwk.files", "lwkfiles", "files"] {
            assert!(app.owns(name), "{name}");
        }
        for name in ["", "file", "com.lwk"] {
            assert!(!app.owns(name), "{name}");
        }
        let opera = App { id: "opera-gx".into(), name: "Opera GX".into(), exec: vec!["opera-gx".into()], ..App::default() };
        assert!(opera.owns("Opera GX") && !opera.owns("Opera"));
        let exec = ["/usr/bin/flatpak", "run", "--command=supertux2", "org.supertuxproject.SuperTux"].map(String::from).to_vec();
        let game = App { id: "org.supertuxproject.SuperTux".into(), name: "SuperTux".into(), exec, ..App::default() };
        assert!(game.owns("supertux2") && !game.owns("flatpak"));
    }
}

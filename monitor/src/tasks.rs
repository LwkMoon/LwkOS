//! Everything that runs: which app it belongs to, what it uses, and what can
//! be done with it.

use crate::apps::{self, App};
use crate::pulse::read;
use rustix::process::{
    Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal, setpriority_process,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::OnceLock;

/// What is started by one of these is an app of its own.
const ROOTS: [&str; 15] = [
    "systemd",
    "init",
    "lwkshell",
    "lwk-keep",
    "lwk-session",
    "kwin_wayland",
    "greetd",
    "systemd-cat",
    "dbus-daemon",
    "dbus-broker",
    "sshd",
    "login",
    "agetty",
    "kwin_wayland_wr",
    "lwkmonitor",
];

/// Parts of LwkOS, in normal words. With `true`, stopping it hurts, and `why` says how.
const PARTS: [(&str, &str, &str); 22] = [
    (
        "kwin_wayland",
        "Windows and screen",
        "This draws every window. Ending it closes all your apps and takes you back to the start.",
    ),
    (
        "kwin_wayland_wr",
        "Windows and screen",
        "This draws every window. Ending it closes all your apps and takes you back to the start.",
    ),
    (
        "lwk-session",
        "Your session",
        "Ending this closes everything.",
    ),
    (
        "lwk-keep",
        "Keeps the desktop alive",
        "Without it the dock does not come back if it stops.",
    ),
    (
        "lwkshell",
        "Dock, menu bar and notch",
        "It comes back by itself after a moment. Your apps stay open.",
    ),
    (
        "systemd",
        "The base of the system",
        "Everything stands on this. Ending it logs you out.",
    ),
    (
        "systemd-logind",
        "Sign in and power",
        "Ending this can log you out.",
    ),
    ("greetd", "Sign in", "Ending this logs you out."),
    (
        "dbus-daemon",
        "How apps talk to each other",
        "Without it most apps stop working until you log in again.",
    ),
    (
        "dbus-broker",
        "How apps talk to each other",
        "Without it most apps stop working until you log in again.",
    ),
    ("pipewire", "Sound", "Sound stops for a moment."),
    (
        "pipewire-pulse",
        "Sound for older apps",
        "Sound stops for a moment.",
    ),
    (
        "wireplumber",
        "Which speaker and microphone",
        "Sound stops for a moment.",
    ),
    (
        "NetworkManager",
        "Internet connection",
        "The internet goes away until it is back.",
    ),
    (
        "wpa_supplicant",
        "Wi-Fi",
        "Wi-Fi goes away until it is back.",
    ),
    ("bluetoothd", "Bluetooth", "Bluetooth things disconnect."),
    (
        "keyd.rvaiya",
        "Your Mac keys",
        "The Windows key stops working as Command.",
    ),
    (
        "keyd",
        "Your Mac keys",
        "The Windows key stops working as Command.",
    ),
    (
        "Xwayland",
        "Older apps",
        "Apps that still use the old way of drawing close.",
    ),
    ("lwkbuddy", "Lwk, the buddy", ""),
    ("lwkmonitor", "LwkMonitor", ""),
    ("upowerd", "Battery", ""),
];

fn part(name: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    PARTS.iter().find(|p| p.0 == name)
}

#[derive(Debug, PartialEq)]
struct Stat {
    name: String,
    state: char,
    parent: u32,
    time: u64,
    nice: i64,
    threads: u64,
    start: u64,
}

fn stat(text: &str) -> Option<Stat> {
    // A name can have spaces and brackets of its own.
    let (open, close) = (text.find('(')?, text.rfind(')')?);
    let f: Vec<&str> = text.get(close + 2..)?.split(' ').collect();
    let n = |i: usize| f.get(i).and_then(|n| n.parse::<u64>().ok());
    Some(Stat {
        name: text.get(open + 1..close)?.into(),
        state: f.first()?.chars().next()?,
        parent: n(1)? as u32,
        time: n(11)? + n(12)?,
        nice: f.get(16)?.parse().ok()?,
        threads: n(17)?,
        start: n(19)?,
    })
}

/// What does not change as long as it runs.
struct Known {
    start: u64,
    words: Vec<String>,
    /// The name of its file, which is not cut short like the other one.
    file: String,
    flatpak: Option<String>,
    mine: bool,
}

fn meet(folder: &Path, s: &Stat, me: u32) -> Known {
    let line = fs::read(folder.join("cmdline")).unwrap_or_default();
    let words: Vec<String> = line
        .split(|b| *b == 0)
        .filter(|w| !w.is_empty())
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect();
    let group = read(folder.join("cgroup")).unwrap_or_default();
    Known {
        start: s.start,
        file: file(&words, &s.name),
        words,
        flatpak: flatpak(&group),
        mine: fs::metadata(folder).is_ok_and(|m| m.uid() == me),
    }
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Some rewrite their first word, so it only counts if it goes on where the short name ends.
fn file(words: &[String], short: &str) -> String {
    let long = words
        .first()
        .map(|w| last(w.split(' ').next().unwrap_or(w)));
    long.filter(|l| short.len() == 15 && l.starts_with(short))
        .unwrap_or(short)
        .to_string()
}

fn flatpak(group: &str) -> Option<String> {
    let at = group.find("app-flatpak-")? + 12;
    let id = group.get(at..)?.split(".scope").next()?.rsplit_once('-')?.0;
    Some(id.to_string())
}

/// Which app started with these words?
fn app<'a>(k: &Known, all: &'a [App]) -> Option<&'a App> {
    let by_id = |id: &str| all.iter().find(|a| a.id.eq_ignore_ascii_case(id));
    if let Some(a) = k.flatpak.as_deref().and_then(by_id) {
        return Some(a);
    }
    // A terminal that shows one program carries its name.
    if let Some(a) = k
        .words
        .iter()
        .find_map(|w| w.strip_prefix("--app-id="))
        .and_then(by_id)
    {
        return Some(a);
    }
    let first = k
        .words
        .first()
        .map(|w| last(w))
        .filter(|w| !w.is_empty())
        .unwrap_or(&k.file);
    let runs = |a: &&App| {
        let words = a.exec.iter().skip_while(|w| *w == "env" || w.contains('='));
        words
            .map(|w| last(w))
            .next()
            .is_some_and(|w| w == first || w == k.file)
    };
    let mut fit = all.iter().filter(runs);
    // One program may be several apps. Then the one named like it.
    let one = fit
        .clone()
        .find(|a| a.id.eq_ignore_ascii_case(first) || a.name.eq_ignore_ascii_case(first));
    one.or_else(|| fit.next())
}

/// Goes up until something that starts apps.
fn root(pid: u32, all: &HashMap<u32, Stat>) -> u32 {
    let mut at = pid;
    for _ in 0..64 {
        let Some(s) = all.get(&at) else { break };
        match all.get(&s.parent) {
            Some(p) if !ROOTS.contains(&p.name.as_str()) => at = s.parent,
            _ => break,
        }
    }
    at
}

#[derive(Default)]
pub struct Tasks {
    known: HashMap<u32, Known>,
    /// Time on the processor, bytes read and written.
    before: HashMap<u32, (u64, u64, u64)>,
    apps: Vec<App>,
    looks: u32,
}

pub fn me() -> u32 {
    fs::metadata("/proc/self").map_or(0, |m| m.uid())
}

impl Tasks {
    pub fn look(&mut self, spent: u64, seconds: f64) -> Value {
        let me = me();
        // New apps may have been installed.
        if self.looks % 20 == 0 {
            self.apps = apps::installed();
        }
        self.looks = self.looks.wrapping_add(1);
        let mut all: HashMap<u32, Stat> = HashMap::new();
        for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
                continue;
            };
            // The kernel's own helpers are no programs.
            if let Some(s) = read(e.path().join("stat"))
                .as_deref()
                .and_then(stat)
                .filter(|s| pid != 2 && s.parent != 2)
            {
                all.insert(pid, s);
            }
        }
        self.known
            .retain(|pid, k| all.get(pid).is_some_and(|s| s.start == k.start));
        let page = rustix::param::page_size() as u64;
        let mut rows: Vec<Value> = Vec::new();
        let mut now = HashMap::new();
        for (pid, s) in &all {
            let folder = Path::new("/proc").join(pid.to_string());
            let k = self
                .known
                .entry(*pid)
                .or_insert_with(|| meet(&folder, s, me));
            // Right after its start it may still be the program that started it.
            if s.name != k.file && !k.file.starts_with(&s.name) {
                *k = meet(&folder, s, me);
            }
            // What only this one uses. What is shared would be counted many times.
            let pages: Vec<u64> = read(folder.join("statm"))
                .unwrap_or_default()
                .split(' ')
                .filter_map(|n| n.parse().ok())
                .collect();
            let memory = pages
                .get(1)
                .copied()
                .unwrap_or(0)
                .saturating_sub(pages.get(2).copied().unwrap_or(0))
                * page;
            let io = if k.mine {
                read(folder.join("io")).unwrap_or_default()
            } else {
                String::new()
            };
            let of = |n: &str| {
                io.lines()
                    .find_map(|l| l.strip_prefix(n))
                    .and_then(|l| l.trim().parse::<u64>().ok())
                    .unwrap_or(0)
            };
            let (reads, writes) = (of("read_bytes:"), of("write_bytes:"));
            let was = self
                .before
                .get(pid)
                .copied()
                .unwrap_or((s.time, reads, writes));
            now.insert(*pid, (s.time, reads, writes));
            let share = if spent > 0 {
                s.time.saturating_sub(was.0) as f64 / spent as f64 * 100.0
            } else {
                0.0
            };
            let bytes = if seconds > 0.0 {
                (reads.saturating_sub(was.1) + writes.saturating_sub(was.2)) as f64 / seconds
            } else {
                0.0
            };
            rows.push(json!({
                "pid": pid, "parent": s.parent, "start": s.start, "root": root(*pid, &all), "name": k.file, "mine": k.mine,
                "cpu": (share * 10.0).round() / 10.0, "memory": memory, "disk": bytes.round(), "time": s.time / 100,
                "threads": s.threads, "nice": s.nice, "state": s.state.to_string(),
            }));
        }
        self.before = now;
        let mut roots: Vec<u32> = rows
            .iter()
            .filter_map(|r| r["root"].as_u64())
            .map(|r| r as u32)
            .collect();
        roots.sort_unstable();
        roots.dedup();
        let mut groups = serde_json::Map::new();
        for r in roots {
            let Some(k) = self.known.get(&r) else {
                continue;
            };
            let part = part(&k.file);
            let app = if part.is_some() {
                None
            } else {
                app(k, &self.apps)
            };
            let kind = match (app, part, k.mine) {
                (Some(_), _, true) => "app",
                (_, Some(_), _) => "lwkos",
                (_, _, true) => "mine",
                _ => "system",
            };
            let name = app
                .map(|a| a.name.as_str())
                .or(part.map(|p| p.1))
                .unwrap_or(&k.file);
            groups.insert(r.to_string(), json!({ "name": name, "id": app.map(|a| &a.id), "icon": app.map(|a| &a.icon), "kind": kind, "why": part.map(|p| p.2) }));
        }
        json!({ "tasks": rows, "groups": groups })
    }

    /// Everything there is to know about one.
    pub fn about(&self, pid: u32) -> Result<Value, String> {
        let folder = Path::new("/proc").join(pid.to_string());
        let s = read(folder.join("stat"))
            .as_deref()
            .and_then(stat)
            .ok_or("gone")?;
        let link = |n: &str| {
            fs::read_link(folder.join(n))
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
        };
        let open: Option<Vec<String>> = fs::read_dir(folder.join("fd")).ok().map(|all| {
            all.flatten()
                .filter_map(|e| fs::read_link(e.path()).ok())
                .map(|p| p.to_string_lossy().into_owned())
                .collect()
        });
        let mut files: Vec<&String> = open.iter().flatten().filter(|f| real(f)).collect();
        files.sort();
        files.dedup();
        let sockets: Vec<u64> = open
            .iter()
            .flatten()
            .filter_map(|f| f.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok())
            .collect();
        let mut talks: Vec<Value> = Vec::new();
        for kind in ["tcp", "tcp6", "udp", "udp6"] {
            talks.extend(connections(
                &read(folder.join("net").join(kind)).unwrap_or_default(),
                kind,
                &sockets,
            ));
        }
        let rollup = read(folder.join("smaps_rollup")).unwrap_or_default();
        let fair = rollup
            .lines()
            .find_map(|l| {
                l.strip_prefix("Pss:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
            .map(|kb| kb * 1024);
        let words = fs::read(folder.join("cmdline")).unwrap_or_default();
        let words = String::from_utf8_lossy(&words)
            .trim_end_matches('\0')
            .replace('\0', " ");
        let up = read("/proc/uptime")
            .and_then(|t| t.split(' ').next()?.parse::<f64>().ok())
            .unwrap_or(0.0);
        let by = read(Path::new("/proc").join(s.parent.to_string()).join("comm"));
        Ok(json!({
            "pid": pid, "command": words, "file": link("exe"), "folder": link("cwd"), "open": open.as_ref().map(Vec::len),
            "files": files.iter().take(80).collect::<Vec<_>>(), "talks": talks, "fair": fair, "by": by, "parent": s.parent,
            "since": (up - s.start as f64 / 100.0).max(0.0).round(), "nice": s.nice, "threads": s.threads,
        }))
    }
}

/// A file somebody would know, not a pipe or a part of the system.
fn real(file: &str) -> bool {
    file.starts_with('/')
        && !["/dev/", "/proc/", "/sys/", "/memfd:", "/run/"]
            .iter()
            .any(|p| file.starts_with(p))
        && !file.ends_with(" (deleted)")
}

/// Whom it talks to.
fn connections(table: &str, kind: &str, sockets: &[u64]) -> Vec<Value> {
    let mut all = Vec::new();
    for l in table.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if !f
            .get(9)
            .and_then(|n| n.parse::<u64>().ok())
            .is_some_and(|n| sockets.contains(&n))
        {
            continue;
        }
        let (Some(here), Some(there)) = (
            f.get(1).and_then(|a| address(a)),
            f.get(2).and_then(|a| address(a)),
        ) else {
            continue;
        };
        // 0A is waiting for somebody to call.
        let waits = f.get(3) == Some(&"0A") || there.1 == 0;
        all.push(json!({ "kind": kind.trim_end_matches('6'), "waits": waits, "port": if waits { here.1 } else { there.1 }, "with": if waits { here.0 } else { there.0 } }));
    }
    all
}

/// "0100007F:1F90" is 127.0.0.1 and 8080.
fn address(text: &str) -> Option<(String, u16)> {
    let (host, port) = text.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let part = |at: usize| {
        u32::from_str_radix(host.get(at..at + 8)?, 16)
            .ok()
            .map(u32::to_le_bytes)
    };
    if host.len() == 8 {
        return Some((std::net::Ipv4Addr::from(part(0)?).to_string(), port));
    }
    let mut all = [0u8; 16];
    for i in 0..4 {
        all[i * 4..i * 4 + 4].copy_from_slice(&part(i * 8)?);
    }
    let ip = std::net::Ipv6Addr::from(all);
    Some((
        ip.to_ipv4_mapped()
            .map_or_else(|| ip.to_string(), |v4| v4.to_string()),
        port,
    ))
}

/// Does something with some of them. `who` are pairs of a number and when it
/// started, so nothing else is hit if a number was given away again.
pub fn act(what: &str, who: &Value) -> Result<Value, String> {
    static ME: OnceLock<u32> = OnceLock::new();
    let (me, mut hit, mut wrong) = (*ME.get_or_init(me), 0, None);
    for w in who.as_array().into_iter().flatten() {
        let (Some(pid), Some(start)) = (
            w[0].as_u64().and_then(|p| u32::try_from(p).ok()),
            w[1].as_u64(),
        ) else {
            continue;
        };
        match one(what, pid, start, me) {
            Ok(()) => hit += 1,
            // Gone is as good as ended.
            Err("gone") if ["end", "force"].contains(&what) => hit += 1,
            Err(e) => wrong = Some(e),
        }
    }
    match wrong {
        Some(e) if hit == 0 => Err(e.into()),
        _ => Ok(json!(hit)),
    }
}

fn one(what: &str, pid: u32, start: u64, me: u32) -> Result<(), &'static str> {
    let folder = Path::new("/proc").join(pid.to_string());
    let same = || {
        read(folder.join("stat"))
            .as_deref()
            .and_then(stat)
            .is_some_and(|s| s.start == start)
    };
    let id = i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .filter(|p| p.as_raw_nonzero().get() > 1)
        .ok_or("gone")?;
    // Held on to first, and only then looked at.
    let held = pidfd_open(id, PidfdFlags::empty()).map_err(|_| "gone")?;
    if !same() {
        return Err("gone");
    }
    if fs::metadata(&folder).map_err(|_| "gone")?.uid() != me {
        return Err("notYours");
    }
    let signal = match what {
        "end" => Signal::TERM,
        "force" => Signal::KILL,
        "pause" => Signal::STOP,
        "go" => Signal::CONT,
        "calm" => {
            return setpriority_process(Some(id), 10)
                .map(|_| ())
                .map_err(|_| "failed");
        }
        _ => return Err("failed"),
    };
    pidfd_send_signal(&held, signal).map_err(|_| "failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(name: &str, parent: u32) -> Stat {
        Stat {
            name: name.into(),
            state: 'S',
            parent,
            time: 0,
            nice: 0,
            threads: 1,
            start: 1,
        }
    }

    #[test]
    fn reads_even_strange_names() {
        let line = "812 (a (b) c) S 1 812 812 0 -1 4194304 100 0 0 0 25 5 0 0 20 0 7 0 3456 1000 200 18446744073709551615";
        let read = stat(line).unwrap();
        assert_eq!(
            (
                read.name.as_str(),
                read.parent,
                read.time,
                read.nice,
                read.threads,
                read.start
            ),
            ("a (b) c", 1, 30, 0, 7, 3456)
        );
        assert_eq!(stat("nonsense"), None);
    }

    #[test]
    fn helpers_belong_to_their_app() {
        let all = HashMap::from([
            (1, s("systemd", 0)),
            (5, s("lwkshell", 4)),
            (6, s("code", 5)),
            (7, s("code", 6)),
            (8, s("node", 7)),
            (9, s("foot", 5)),
        ]);
        assert_eq!(
            [
                root(8, &all),
                root(7, &all),
                root(9, &all),
                root(5, &all),
                root(1, &all)
            ],
            [6, 6, 9, 5, 1]
        );
        // Going in a circle must end too.
        let all = HashMap::from([(3, s("a", 4)), (4, s("b", 3))]);
        assert!([3, 4].contains(&root(3, &all)));
    }

    #[test]
    fn finds_the_app() {
        let app_ = |id: &str, name: &str, exec: &[&str]| App {
            id: id.into(),
            name: name.into(),
            exec: exec.iter().map(ToString::to_string).collect(),
            ..App::default()
        };
        let all = [
            app_("foot", "Terminal", &["foot"]),
            app_("btop", "System monitor", &["btop"]),
            app_(
                "code",
                "Visual Studio Code",
                &["/usr/share/code/code", "--new-window"],
            ),
            app_(
                "com.discordapp.Discord",
                "Discord",
                &["/usr/bin/flatpak", "run", "com.discordapp.Discord"],
            ),
            app_(
                "old",
                "Old game",
                &["env", "GDK_BACKEND=x11", "/opt/old/game"],
            ),
        ];
        let name = |words: &[&str], file: &str, group: &str| {
            let k = Known {
                start: 1,
                words: words.iter().map(ToString::to_string).collect(),
                file: file.into(),
                flatpak: flatpak(group),
                mine: true,
            };
            app(&k, &all).map(|a| a.name.clone())
        };
        assert_eq!(
            name(&["/usr/bin/foot"], "foot", "").as_deref(),
            Some("Terminal")
        );
        assert_eq!(
            name(&["foot", "--app-id=btop", "btop"], "foot", "").as_deref(),
            Some("System monitor")
        );
        assert_eq!(
            name(&["/usr/share/code/code", "--type=zygote"], "code", "").as_deref(),
            Some("Visual Studio Code")
        );
        assert_eq!(
            name(&["/opt/old/game"], "game", "").as_deref(),
            Some("Old game")
        );
        let group = "0::/user.slice/user@1000.service/app.slice/app-flatpak-com.discordapp.Discord-4711.scope";
        assert_eq!(
            name(&["bwrap", "--args"], "bwrap", group).as_deref(),
            Some("Discord")
        );
        assert_eq!(name(&["/usr/bin/cat"], "cat", ""), None);
    }

    #[test]
    fn long_names_are_whole() {
        assert_eq!(
            file(
                &["/usr/lib/WebKitWebProcess".into(), "5".into()],
                "WebKitWebProces"
            ),
            "WebKitWebProcess"
        );
        assert_eq!(file(&["renamed to something".into()], "worker"), "worker");
    }

    #[test]
    fn addresses() {
        assert_eq!(address("0100007F:1F90"), Some(("127.0.0.1".into(), 8080)));
        assert_eq!(
            address("0000000000000000FFFF00000100007F:0050"),
            Some(("127.0.0.1".into(), 80))
        );
        assert_eq!(
            address("00000000000000000000000001000000:0050"),
            Some(("::1".into(), 80))
        );
        assert_eq!(address("nonsense"), None);
    }

    #[test]
    fn only_files_somebody_knows() {
        let yes = |f: &str| real(f);
        assert!(
            yes("/home/lwk/notes.txt")
                && !yes("pipe:[5]")
                && !yes("/dev/null")
                && !yes("/home/lwk/x (deleted)")
        );
    }

    #[test]
    fn sees_and_ends_a_real_one() {
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let pid = child.id();
        let start = read(format!("/proc/{pid}/stat"))
            .as_deref()
            .and_then(stat)
            .unwrap()
            .start;
        let mut t = Tasks::default();
        t.look(0, 0.0);
        let look = t.look(100, 0.1);
        assert!(
            look["tasks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["pid"] == pid)
        );
        assert_eq!(t.about(pid).unwrap()["command"], "sleep 60");
        // Another start means it is another program.
        assert_eq!(act("force", &json!([[pid, start + 1]])).unwrap(), json!(1));
        assert!(child.try_wait().unwrap().is_none());
        assert_eq!(act("pause", &json!([[pid, start + 1]])), Err("gone".into()));
        act("end", &json!([[pid, start]])).unwrap();
        assert!(!child.wait().unwrap().success());
        assert_eq!(act("end", &json!([[1, 0]])).ok(), Some(json!(1)));
    }
}

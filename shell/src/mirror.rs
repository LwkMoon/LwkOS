//! The screen of the phone in a window, with the mouse and the keyboard of this PC.
//! scrcpy shows it, and adb finds the phone: on a cable, or in the same Wi-Fi.

use crate::settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// So long somebody may look for the question on the phone.
const ASKS: Duration = Duration::from_secs(40);
/// So long other ways to film the phone are tried. After that it is better to know.
const TRIES: Duration = Duration::from_secs(45);
/// What a phone says about itself in the Wi-Fi: that it can be reached, and that it waits for its six numbers.
const REACHED: &str = "_adb-tls-connect._tcp";
const PAIRS: &str = "_adb-tls-pairing._tcp";
/// Android in LwkOS itself is no phone.
const OURS: &str = "192.168.240.";

pub const NOTHING: &str = "Plug the phone in first, with USB debugging on";
const FILMS: &str = "This phone cannot send its screen: every way it has to film it fails";
pub const LOOK: &str = "Look at your phone and tap Allow";
pub const OTHER: &str = "No picture yet. Trying another way";

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Open,
    /// It asks its owner whether this PC may.
    Asks,
    /// This PC may not use the cable.
    Shut,
}

#[derive(Clone, Debug, PartialEq)]
struct Wire {
    serial: String,
    state: State,
    cable: bool,
    name: String,
}

/// How it is shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    /// What stands on the window. Empty is the name adb knows.
    pub name: String,
    pub sound: bool,
    /// The phone's own screen is dark meanwhile.
    pub dark: bool,
}

fn told(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|_| format!("{program} is missing"))?;
    let text = [&out.stdout[..], &out.stderr[..]].map(|t| String::from_utf8_lossy(t).trim().to_string()).join("\n");
    Ok(text.trim().into())
}

/// What `adb devices -l` prints.
fn read(text: &str) -> Vec<Wire> {
    text.lines().filter_map(one).collect()
}

fn one(line: &str) -> Option<Wire> {
    let (serial, rest) = line.split_once(char::is_whitespace)?;
    let rest = rest.trim();
    let state = match rest.split_whitespace().next()? {
        "device" => State::Open,
        "unauthorized" | "authorizing" | "connecting" => State::Asks,
        "no" if rest.starts_with("no permissions") => State::Shut,
        _ => return None,
    };
    let part = |key: &str| rest.split_whitespace().find_map(|w| w.strip_prefix(key));
    let cable = !serial.contains(':') && !serial.contains("._adb");
    Some(Wire { serial: serial.into(), state, cable, name: part("model:").unwrap_or("Phone").replace('_', " ") })
}

/// The cable is quicker than the air, and one that is ready comes before one that asks.
fn best(mut all: Vec<Wire>) -> Option<Wire> {
    all.retain(|w| !w.serial.starts_with(OURS) && !w.serial.starts_with("emulator-"));
    all.sort_by_key(|w| (w.state != State::Open, !w.cable));
    all.into_iter().next()
}

fn all() -> Result<Vec<Wire>, String> {
    Ok(read(&told("adb", &["devices", "-l"])?))
}

/// `=;wlan0;IPv4;adb-R58-x;_adb-tls-connect._tcp;local;Android.local;192.168.1.7;37099;"..."`
fn places(text: &str) -> Vec<String> {
    let place = |line: &str| {
        let parts: Vec<&str> = line.split(';').collect();
        let (host, port) = (parts.get(7)?, parts.get(8)?.parse::<u16>().ok()?);
        let host: std::net::Ipv4Addr = host.parse().ok()?;
        (parts[0] == "=" && !host.to_string().starts_with(OURS)).then(|| format!("{host}:{port}"))
    };
    let mut all: Vec<String> = text.lines().filter_map(place).collect();
    all.dedup();
    all
}

fn nearby(what: &str) -> Vec<String> {
    told("avahi-browse", &["-rpt", what]).map(|t| places(&t)).unwrap_or_default()
}

/// Where it was without a cable the last time.
fn memory() -> PathBuf {
    settings::dir().join("phone-place")
}

fn connect(place: &str) -> bool {
    told("timeout", &["8", "adb", "connect", place]).is_ok_and(|t| t.starts_with("connected to") || t.starts_with("already connected"))
}

/// Looks around in the Wi-Fi.
fn reach() -> bool {
    let known = fs::read_to_string(memory()).unwrap_or_default().trim().to_string();
    (!known.is_empty() && connect(&known)) || nearby(REACHED).iter().any(|p| connect(p))
}

/// Puts files into the downloads of the phone, over the line that its screen uses. Only if there is one already: it asks
/// nobody for anything.
pub fn push(files: &[PathBuf]) -> bool {
    let open = |all: Vec<Wire>| best(all).filter(|w| w.state == State::Open);
    let wire = all().ok().and_then(open).or_else(|| memory().exists().then(reach).filter(|r| *r).and_then(|_| open(all().ok()?)));
    let Some(wire) = wire else { return false };
    let mut push = Command::new("adb");
    push.args(["-s", &wire.serial, "push"])
        .args(files)
        .arg("/sdcard/Download/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    push.status().is_ok_and(|s| s.success())
}

/// Waits for a phone that can be used. `say` hears what its owner has to do.
fn find(serial: Option<&str>, say: &impl Fn(&str)) -> Result<Wire, String> {
    let until = Instant::now() + ASKS;
    let (mut asked, mut looked) = (false, false);
    loop {
        let now = match serial {
            Some(s) => all()?.into_iter().find(|w| w.serial == s),
            None => best(all()?),
        };
        match now {
            Some(w) if w.state == State::Open => return Ok(w),
            Some(w) if w.state == State::Shut => return Err("This PC may not use the cable. Unplug it and plug it in again".into()),
            Some(_) if !asked => {
                asked = true;
                say(LOOK);
            }
            Some(_) => {}
            None if serial.is_none() && !looked => {
                looked = true;
                reach();
                continue;
            }
            None => return Err(NOTHING.into()),
        }
        if Instant::now() > until {
            return Err("The phone did not allow it. Plug it in again, and it asks once more".into());
        }
        sleep(Duration::from_secs(1));
    }
}

fn words(w: &Wire, wish: &Wish) -> Vec<String> {
    let name = if wish.name.is_empty() { &w.name } else { &wish.name };
    let mut all: Vec<String> = vec![
        format!("--serial={}", w.serial),
        format!("--window-title={name}"),
        // Its own shortcuts would be on Alt and on the Windows key. Here those belong to LwkOS.
        "--shortcut-mod=rctrl".into(),
        // As sharp as a window gets on most screens, and light enough for an old laptop.
        "--max-size=1600".into(),
        "--max-fps=60".into(),
        format!("--video-bit-rate={}", if w.cable { "8M" } else { "5M" }),
        "--disable-screensaver".into(),
    ];
    if !wish.sound {
        all.push("--no-audio".into());
    }
    if wish.dark {
        all.push("--turn-screen-off".into());
    }
    all
}

/// Opens the window. Comes back when it is there, or says why not.
pub fn open(serial: Option<&str>, wish: &Wish, say: impl Fn(&str)) -> Result<(), String> {
    let wire = find(serial, &say)?;
    let log = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from).join("lwk-phone.log");
    match show(&words(&wire, wish), &log) {
        // Some phones cannot send their sound, and then all of it ends. The picture works without.
        Err(_) if wish.sound && fs::read_to_string(&log).is_ok_and(|l| l.contains("audio")) => {
            let mut quiet = words(&wire, wish);
            quiet.push("--no-audio".into());
            show(&quiet, &log)
        }
        // And some say they can make a video of their screen in a way that they can't.
        Err(e) if fs::read_to_string(&log).is_ok_and(|l| l.contains("MediaCodec")) => {
            say(OTHER);
            let until = Instant::now() + TRIES;
            let all = told("scrcpy", &[&format!("--serial={}", wire.serial), "--list-encoders"]).unwrap_or_default();
            for way in ways(&all).iter().take(5) {
                if Instant::now() > until {
                    break;
                }
                let other: Vec<String> = words(&wire, wish).into_iter().chain(way.iter().cloned()).collect();
                if show(&other, &log).is_ok() {
                    return Ok(());
                }
            }
            eprintln!("lwkshell: no way to film the screen of the phone: {e}");
            Err(FILMS.into())
        }
        end => end,
    }
}

/// Every way a phone has to make a video, the plain ones of Android first: they are slower, and always work.
fn ways(list: &str) -> Vec<Vec<String>> {
    let mut all: Vec<Vec<String>> = list
        .lines()
        .filter(|l| l.contains("--video-encoder="))
        .map(|l| l.split_whitespace().filter(|w| w.starts_with("--video-")).map(|w| w.replace('\'', "")).collect())
        .collect();
    let plain = |way: &[String]| way.iter().any(|w| w.contains("=c2.android.") || w.contains("=OMX.google."));
    all.sort_by_key(|way| (!plain(way), !way.iter().any(|w| w.ends_with("=h264"))));
    all
}

fn show(words: &[String], log: &Path) -> Result<(), String> {
    let out = fs::File::create(log).map_err(|e| e.to_string())?;
    let mut child = Command::new("scrcpy")
        .args(words)
        // So it is a window of the desktop, with the name and the icon of LwkOS.
        .envs([("SDL_VIDEODRIVER", "wayland"), ("SDL_VIDEO_WAYLAND_WMCLASS", "lwkphone")])
        .stdin(Stdio::null())
        .stdout(out.try_clone().map_err(|e| e.to_string())?)
        .stderr(out)
        .spawn()
        .map_err(|_| "scrcpy is missing".to_string())?;
    // Until the first picture is there, or it gave up. A phone that films itself badly is tried several times by scrcpy.
    for _ in 0..125 {
        sleep(Duration::from_millis(200));
        let said = fs::read_to_string(log).unwrap_or_default();
        if said.contains("Texture: ") {
            break;
        }
        // The phone gave up, and the window would wait for its picture forever.
        if said.contains("Exception on thread Thread[video") {
            _ = child.kill();
            _ = child.wait();
            return Err(why(&said));
        }
        match child.try_wait() {
            Ok(Some(end)) if !end.success() => return Err(why(&fs::read_to_string(log).unwrap_or_default())),
            Ok(Some(_)) => return Ok(()),
            _ => {}
        }
    }
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The last thing scrcpy complained about, for people.
fn why(log: &str) -> String {
    let last = log.lines().rev().find_map(|l| l.strip_prefix("ERROR: ")).unwrap_or("The phone does not answer");
    last.trim().trim_end_matches('.').chars().take(120).collect()
}

/// The six numbers from the phone, and from then on no cable is needed. Android 11 and newer.
pub fn pair(code: &str) -> Result<(), String> {
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err("It is six numbers, and the phone shows them.".into());
    }
    let places = nearby(PAIRS);
    if places.is_empty() {
        return Err("No phone shows its numbers in this Wi-Fi. Leave them open on the phone, and try again.".into());
    }
    let paired = places.iter().any(|p| told("timeout", &["20", "adb", "pair", p, code]).is_ok_and(|t| t.contains("Successfully paired")));
    if !paired {
        return Err("The phone did not take these numbers. It shows new ones each time.".into());
    }
    // It takes a moment until it says where it is.
    for _ in 0..8 {
        if best(all()?).is_some_and(|w| w.state == State::Open) || reach() {
            return Ok(());
        }
        sleep(Duration::from_secs(1));
    }
    Err("Linked, but the phone cannot be reached yet. Switch Wireless debugging off and on again on the phone.".into())
}

/// For phones without those numbers: the cable once, and then none until the phone restarts.
pub fn free(say: impl Fn(&str)) -> Result<(), String> {
    let wire = find(None, &say)?;
    if !wire.cable {
        return Ok(());
    }
    let to = |words: &[&str]| told("adb", &[&["-s", wire.serial.as_str()], words].concat());
    let route = to(&["shell", "ip", "-4", "route"])?;
    let host = address(&route).ok_or("The phone is in no Wi-Fi.")?;
    to(&["tcpip", "5555"])?;
    let place = format!("{host}:5555");
    for _ in 0..8 {
        sleep(Duration::from_secs(1));
        if connect(&place) {
            fs::create_dir_all(settings::dir()).and_then(|()| fs::write(memory(), &place)).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err("The phone cannot be reached. Both have to be in the same Wi-Fi.".into())
}

/// `192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.7`
fn address(route: &str) -> Option<&str> {
    let line = route.lines().find(|l| l.contains("dev wlan"))?;
    let mut words = line.split_whitespace().skip_while(|w| *w != "src").skip(1);
    words.next().filter(|a| a.parse::<std::net::Ipv4Addr>().is_ok())
}

/// A word for LwkSettings: `cable`, `air`, `asks` or nothing, and the name.
pub fn state() -> (&'static str, String) {
    match all().ok().and_then(best) {
        Some(w) if w.state == State::Open => (if w.cable { "cable" } else { "air" }, w.name),
        Some(w) if w.state == State::Asks => ("asks", w.name),
        _ => ("", String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "List of devices attached
192.168.240.112:5555   device product:lineage_waydroid model:WayDroid device:waydroid transport_id:9
192.168.1.7:5555       device product:x model:SM_A515F device:a51 transport_id:2
R58M1234567            unauthorized usb:1-2 transport_id:3
";

    #[test]
    fn the_best_phone() {
        let all = read(LIST);
        assert_eq!(all.len(), 3);
        let w = best(all).unwrap();
        assert_eq!((w.serial.as_str(), w.name.as_str(), w.cable), ("192.168.1.7:5555", "SM A515F", false));
        let all = read(&format!("{LIST}R58 device usb:1-3 model:Pixel_6\nX offline"));
        assert_eq!(best(all).unwrap().serial, "R58");
        let only = read("R58M1234567\tunauthorized usb:1-2");
        assert_eq!(best(only).unwrap().state, State::Asks);
        assert!(read("List of devices attached\n\n").is_empty());
        assert_eq!(read("R5 no permissions (user in plugdev group?); see [http://x]")[0].state, State::Shut);
        assert_eq!(best(read("192.168.240.112:5555 device")), None);
    }

    #[test]
    fn phones_in_the_air() {
        let text = "+;wlan0;IPv4;adb-R58-x;_adb-tls-connect._tcp;local
=;wlan0;IPv4;adb-R58-x;_adb-tls-connect._tcp;local;Android.local;192.168.1.7;37099;\"v=1\"
=;wlan0;IPv6;adb-R58-x;_adb-tls-connect._tcp;local;Android.local;fe80::1;37099;
";
        assert_eq!(places(text), ["192.168.1.7:37099"]);
        assert_eq!(
            address("10.0.0.0/8 dev rmnet0 src 10.1.1.1\n192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.7 \n"),
            Some("192.168.1.7")
        );
        assert_eq!(address("default via 1.1.1.1 dev wlan0"), None);
    }

    #[test]
    fn never_needs_alt() {
        let w = Wire { serial: "R5".into(), state: State::Open, cable: true, name: "Pixel 6".into() };
        let all = words(&w, &Wish { dark: true, ..Wish::default() });
        for want in ["--serial=R5", "--window-title=Pixel 6", "--shortcut-mod=rctrl", "--no-audio", "--turn-screen-off"] {
            assert!(all.iter().any(|a| a == want), "{want}");
        }
        let all = words(&w, &Wish { name: "Moon's phone".into(), sound: true, dark: false });
        assert!(all.contains(&"--window-title=Moon's phone".to_string()) && !all.iter().any(|a| a == "--no-audio"));
    }

    #[test]
    fn other_ways_to_film() {
        let list = "[server] INFO: List of video encoders:\n    --video-codec=h264 --video-encoder=OMX.qcom.video.encoder.avc (hw) [vendor]\n    \
                    --video-codec=h265 --video-encoder=c2.android.hevc.encoder (sw)\n    --video-codec=h264 --video-encoder='c2.android.avc.encoder' (sw)\n\
                    List of audio encoders:\n    --audio-codec=opus --audio-encoder=c2.android.opus.encoder (sw)";
        let all = ways(list);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0], ["--video-codec=h264", "--video-encoder=c2.android.avc.encoder"]);
        assert!(all[1][1].contains("hevc") && all[2][1].contains("qcom") && ways("").is_empty());
    }

    #[test]
    fn says_why() {
        assert_eq!(why("INFO: x\nERROR: Could not find any ADB device\nWARN: y"), "Could not find any ADB device");
        assert_eq!(why(""), "The phone does not answer");
        assert!(pair("12a456").is_err() && pair("12345").is_err());
    }
}

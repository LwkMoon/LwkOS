//! Wi-Fi through NetworkManager, and Bluetooth through BlueZ.

use std::collections::HashMap;
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const BLUEZ: &str = "org.bluez";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// More would not fit on a small screen.
pub const MOST: usize = 9;

type Facts = HashMap<String, OwnedValue>;
/// Every object of a service, and what its interfaces say.
type Objects = HashMap<OwnedObjectPath, HashMap<String, Facts>>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Lock {
    #[default]
    Open,
    Password,
    /// Wants a name and a certificate. Not possible yet.
    Work,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub name: String,
    pub signal: u8,
    pub lock: Lock,
    /// It has been used before.
    pub known: bool,
    pub on: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    pub path: String,
    pub name: String,
    pub paired: bool,
    pub on: bool,
    pub battery: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Air {
    /// Whether Wi-Fi is on. None without a card.
    pub wifi: Option<bool>,
    /// The strongest first, but the one in use before all.
    pub nets: Vec<Net>,
    pub blue: Option<bool>,
    pub things: Vec<Thing>,
}

impl Air {
    pub fn net(&self) -> Option<&Net> {
        self.nets.iter().find(|n| n.on)
    }
}

fn text(facts: &Facts, name: &str) -> String {
    match facts.get(name).map(|v| &**v) {
        Some(Value::Str(s)) => s.as_str().into(),
        Some(Value::ObjectPath(p)) => p.as_str().into(),
        _ => String::new(),
    }
}

fn yes(facts: &Facts, name: &str) -> Option<bool> {
    if let Some(Value::Bool(b)) = facts.get(name).map(|v| &**v) { Some(*b) } else { None }
}

fn number(facts: &Facts, name: &str) -> u32 {
    match facts.get(name).map(|v| &**v) {
        Some(Value::U32(n)) => *n,
        Some(Value::U8(n)) => u32::from(*n),
        _ => 0,
    }
}

fn bytes(facts: &Facts, name: &str) -> Vec<u8> {
    facts.get(name).and_then(|v| Vec::<u8>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default()
}

fn paths(facts: &Facts, name: &str) -> Vec<OwnedObjectPath> {
    facts.get(name).and_then(|v| Vec::<OwnedObjectPath>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default()
}

/// The way to both services.
pub struct Radio {
    conn: Connection,
    /// The name of a network by the path of its settings: these seldom change.
    saved: HashMap<OwnedObjectPath, Vec<u8>>,
    /// Bluetooth is looking for new things.
    looking: bool,
}

impl Radio {
    pub fn new() -> zbus::Result<Self> {
        let conn = Builder::system()?.method_timeout(Duration::from_secs(25)).build()?;
        Ok(Self { conn, saved: HashMap::new(), looking: false })
    }

    fn objects(&self, service: &str, path: &str) -> Option<Objects> {
        // Asking one that is not running would wait for it to start. Without
        // a Bluetooth card that never happens.
        let bus = "org.freedesktop.DBus";
        let there = self.conn.call_method(Some(bus), "/org/freedesktop/DBus", Some(bus), "NameHasOwner", &(service,));
        if !there.ok()?.body().deserialize::<bool>().ok()? {
            return None;
        }
        let ask = self.conn.call_method(Some(service), path, Some("org.freedesktop.DBus.ObjectManager"), "GetManagedObjects", &());
        ask.ok()?.body().deserialize().ok()
    }

    /// The network that a saved connection is for.
    fn saved(&mut self, path: &OwnedObjectPath) -> Vec<u8> {
        if let Some(name) = self.saved.get(path) {
            return name.clone();
        }
        let ask = self.conn.call_method(Some(NM), path, Some("org.freedesktop.NetworkManager.Settings.Connection"), "GetSettings", &());
        let Some(all) = ask.ok().and_then(|m| m.body().deserialize::<HashMap<String, Facts>>().ok()) else { return Vec::new() };
        let name = all.get("802-11-wireless").map(|w| bytes(w, "ssid")).unwrap_or_default();
        self.saved.insert(path.clone(), name.clone());
        name
    }

    /// `wide`: a list of them is open, so it has to be fresh.
    pub fn read(&mut self, wide: bool) -> Air {
        let mut air = Air::default();
        if let Some(all) = self.objects(NM, "/org/freedesktop") {
            let on = all.values().find_map(|o| yes(o.get(NM)?, "WirelessEnabled")).unwrap_or(false);
            if let Some((path, card)) = card(&all) {
                air.wifi = Some(on);
                let known: Vec<Vec<u8>> = card.1.iter().map(|p| self.saved(p)).collect();
                air.nets = nets(&all, card.0, &known);
                if on && wide {
                    let no: HashMap<&str, Value> = HashMap::new();
                    // It refuses if it has just looked, which is fine.
                    let _ = self.conn.call_method(Some(NM), path, Some(WIRELESS), "RequestScan", &(no,));
                }
            }
        }
        if let Some(all) = self.objects(BLUEZ, "/") {
            if let Some((path, adapter)) = all.iter().find_map(|(p, o)| Some((p, o.get("org.bluez.Adapter1")?))) {
                let on = yes(adapter, "Powered").unwrap_or(false);
                air.blue = Some(on);
                air.things = if on { things(&all) } else { Vec::new() };
                // Looking costs power, so only while somebody waits for it.
                if on && wide != self.looking {
                    let what = if wide { "StartDiscovery" } else { "StopDiscovery" };
                    let _ = self.conn.call_method(Some(BLUEZ), path, Some("org.bluez.Adapter1"), what, &());
                }
                self.looking = on && wide;
            }
        }
        air
    }
}

const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";

/// The Wi-Fi card: its path, what it says, and the saved connections in reach.
#[allow(clippy::type_complexity)]
fn card(all: &Objects) -> Option<(&OwnedObjectPath, (&Facts, Vec<OwnedObjectPath>))> {
    let mut cards: Vec<_> =
        all.iter().filter_map(|(p, o)| Some((p, o.get(WIRELESS)?, o.get("org.freedesktop.NetworkManager.Device")?))).collect();
    // The one that is connected, or else the first. One that makes its own network comes last.
    cards.sort_by_key(|(p, w, d)| (number(w, "Mode") == 3, number(d, "State") != 100, p.as_str().to_string()));
    cards.first().map(|(p, w, d)| (*p, (*w, paths(d, "AvailableConnections"))))
}

fn nets(all: &Objects, card: &Facts, known: &[Vec<u8>]) -> Vec<Net> {
    let used = text(card, "ActiveAccessPoint");
    let mut list: Vec<Net> = Vec::new();
    for path in paths(card, "AccessPoints") {
        let Some(point) = all.get(&path).and_then(|o| o.get("org.freedesktop.NetworkManager.AccessPoint")) else { continue };
        let raw = bytes(point, "Ssid");
        let name = String::from_utf8_lossy(&raw).trim_matches(['\0', ' ']).to_string();
        if name.is_empty() {
            continue;
        }
        let net = Net {
            name,
            signal: number(point, "Strength").min(100) as u8,
            lock: lock(number(point, "Flags"), number(point, "WpaFlags") | number(point, "RsnFlags")),
            known: known.contains(&raw),
            on: path.as_str() == used,
        };
        // A house with three boxes still has one network.
        match list.iter_mut().find(|n| n.name == net.name) {
            Some(same) if net.on || (net.signal > same.signal && !same.on) => *same = net,
            Some(_) => {}
            None => list.push(net),
        }
    }
    list.sort_by(|a, b| (b.on, b.known, b.signal, &a.name).cmp(&(a.on, a.known, a.signal, &b.name)));
    list
}

fn lock(flags: u32, keys: u32) -> Lock {
    match (keys & 0x200 != 0, keys & 0x500 != 0, flags & 1 != 0) {
        (_, true, _) => Lock::Password,
        (true, ..) => Lock::Work,
        (_, _, true) => Lock::Password,
        _ => Lock::Open,
    }
}

fn things(all: &Objects) -> Vec<Thing> {
    let mut list: Vec<Thing> = all
        .iter()
        .filter_map(|(path, o)| {
            let d = o.get("org.bluez.Device1")?;
            // Without a name it only has an address, which tells nobody anything.
            let name = Some(text(d, "Name")).filter(|n| !n.is_empty())?;
            let alias = Some(text(d, "Alias")).filter(|n| !n.is_empty()).unwrap_or(name);
            let battery = o.get("org.bluez.Battery1").and_then(|b| b.contains_key("Percentage").then(|| number(b, "Percentage") as u8));
            Some(Thing {
                path: path.as_str().into(),
                name: alias,
                paired: yes(d, "Paired").unwrap_or(false),
                on: yes(d, "Connected").unwrap_or(false),
                battery,
            })
        })
        .collect();
    list.sort_by(|a, b| (b.on, b.paired, &a.name).cmp(&(a.on, a.paired, &b.name)));
    list
}

fn set(service: &str, path: &str, of: &str, name: &str, on: bool) -> zbus::Result<()> {
    Connection::system()?.call_method(Some(service), path, Some(PROPERTIES), "Set", &(of, name, Value::Bool(on))).map(|_| ())
}

pub fn set_wifi(on: bool) -> Result<(), String> {
    set(NM, NM_PATH, NM, "WirelessEnabled", on).map_err(|e| told("Wi-Fi", &e))
}

pub fn set_blue(on: bool) -> Result<(), String> {
    let radio = Radio::new().map_err(|e| told("Bluetooth", &e))?;
    let all = radio.objects(BLUEZ, "/").ok_or("Bluetooth does not answer")?;
    let path =
        all.iter().find(|(_, o)| o.contains_key("org.bluez.Adapter1")).map(|(p, _)| p.clone()).ok_or("There is no Bluetooth here")?;
    set(BLUEZ, path.as_str(), "org.bluez.Adapter1", "Powered", on).map_err(|e| told("Bluetooth", &e))
}

fn told(what: &str, e: &zbus::Error) -> String {
    eprintln!("lwkshell: {what}: {e}");
    format!("{what} did not do it")
}

/// Joins a network, and only says yes once it really works.
pub fn join(name: &str, lock: Lock, password: Option<&str>) -> Result<(), String> {
    try_to_join(name, lock, password).unwrap_or_else(|e| Err(told("Wi-Fi", &e)))
}

fn try_to_join(name: &str, lock: Lock, password: Option<&str>) -> zbus::Result<Result<(), String>> {
    let mut radio = Radio::new()?;
    let gone = || Ok(Err(format!("{name} is out of reach")));
    let Some(all) = radio.objects(NM, "/org/freedesktop") else { return Ok(Err("NetworkManager does not answer".into())) };
    let Some((device, (card, saved))) = card(&all) else { return gone() };
    let points = paths(card, "AccessPoints").into_iter().filter_map(|p| {
        let facts = all.get(&p)?.get("org.freedesktop.NetworkManager.AccessPoint")?;
        (String::from_utf8_lossy(&bytes(facts, "Ssid")).trim_matches(['\0', ' ']) == name).then(|| (number(facts, "Strength"), p, facts))
    });
    let Some((_, point, facts)) = points.max_by_key(|p| p.0) else { return gone() };
    let ssid = bytes(facts, "Ssid");
    let old: Vec<OwnedObjectPath> = saved.into_iter().filter(|p| radio.saved(p) == ssid).collect();

    let conn = &radio.conn;
    let forget = |path: &OwnedObjectPath| {
        let _ = conn.call_method(Some(NM), path, Some("org.freedesktop.NetworkManager.Settings.Connection"), "Delete", &());
    };
    if let (Some(known), None) = (old.first(), password) {
        let answer = conn.call_method(Some(NM), NM_PATH, Some(NM), "ActivateConnection", &(known, device, &point))?;
        let active: OwnedObjectPath = answer.body().deserialize()?;
        let on = wait(conn, &active);
        return Ok(if on { Ok(()) } else { Err(format!("Could not connect to {name}")) });
    }
    let keys = number(facts, "WpaFlags") | number(facts, "RsnFlags");
    let answer = conn.call_method(
        Some(NM),
        NM_PATH,
        Some(NM),
        "AddAndActivateConnection",
        &(plan(name, &ssid, lock, keys, password), device, &point),
    )?;
    let (new, active): (OwnedObjectPath, OwnedObjectPath) = answer.body().deserialize()?;
    if wait(conn, &active) {
        // The old password is not needed any more.
        old.iter().for_each(forget);
        return Ok(Ok(()));
    }
    forget(&new);
    Ok(Err(if password.is_some() { "That password did not work".into() } else { format!("Could not connect to {name}") }))
}

type Plan<'a> = HashMap<&'a str, HashMap<&'a str, Value<'a>>>;

fn plan<'a>(name: &'a str, ssid: &[u8], lock: Lock, keys: u32, password: Option<&'a str>) -> Plan<'a> {
    let mut plan = Plan::from([
        ("connection", HashMap::from([("type", "802-11-wireless".into()), ("id", name.into())])),
        ("802-11-wireless", HashMap::from([("ssid", ssid.to_vec().into())])),
    ]);
    if let (Lock::Password, Some(password)) = (lock, password) {
        let safe = match keys {
            // Only the new kind of password, WPA3.
            k if k & 0x400 != 0 && k & 0x100 == 0 => HashMap::from([("key-mgmt", "sae".into()), ("psk", password.into())]),
            0 => HashMap::from([("key-mgmt", "none".into()), ("wep-key0", password.into())]),
            _ => HashMap::from([("key-mgmt", "wpa-psk".into()), ("psk", password.into())]),
        };
        plan.insert("802-11-wireless-security", safe);
    }
    plan
}

/// Whether a connection comes up. It vanishes when it fails.
fn wait(conn: &Connection, active: &ObjectPath) -> bool {
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(45) {
        let ask =
            conn.call_method(Some(NM), active, Some(PROPERTIES), "Get", &("org.freedesktop.NetworkManager.Connection.Active", "State"));
        let state = ask.ok().and_then(|m| m.body().deserialize::<OwnedValue>().ok());
        match state.map(|v| u32::try_from(v).unwrap_or(0)) {
            Some(2) => return true,
            Some(3 | 4) | None => return false,
            Some(_) => thread::sleep(Duration::from_millis(250)),
        }
    }
    false
}

pub fn leave() -> Result<(), String> {
    let out = || -> zbus::Result<()> {
        let radio = Radio::new()?;
        let all = radio.objects(NM, "/org/freedesktop").unwrap_or_default();
        let Some((device, _)) = card(&all) else { return Ok(()) };
        radio.conn.call_method(Some(NM), device, Some("org.freedesktop.NetworkManager.Device"), "Disconnect", &()).map(|_| ())
    };
    out().map_err(|e| told("Wi-Fi", &e))
}

/// Connects a Bluetooth thing, or lets it go. A new one is paired first.
pub fn link(thing: &Thing) -> Result<(), String> {
    let work = || -> zbus::Result<()> {
        let conn = Builder::system()?.method_timeout(Duration::from_secs(40)).build()?;
        let ask = |what: &str| conn.call_method(Some(BLUEZ), thing.path.as_str(), Some("org.bluez.Device1"), what, &()).map(|_| ());
        if thing.on {
            return ask("Disconnect");
        }
        if !thing.paired {
            ask("Pair")?;
            let _ = conn.call_method(
                Some(BLUEZ),
                thing.path.as_str(),
                Some(PROPERTIES),
                "Set",
                &("org.bluez.Device1", "Trusted", Value::Bool(true)),
            );
        }
        ask("Connect")
    };
    work().map_err(|e| {
        eprintln!("lwkshell: Bluetooth: {e}");
        format!("{} did not answer", thing.name)
    })
}

/// Notices when the PC has slept, and who was with it before.
pub struct Nap {
    steady: Instant,
    wall: SystemTime,
    /// Who was connected lately, and when that was seen last.
    with: Vec<(Thing, Instant)>,
}

impl Nap {
    /// Some leave a moment before the PC sleeps.
    const LATELY: Duration = Duration::from_secs(25);
    const LONG: Duration = Duration::from_secs(20);

    pub fn new() -> Self {
        Self { steady: Instant::now(), wall: SystemTime::now(), with: Vec::new() }
    }

    /// Called after every look. Gives those that should come back, once after each sleep.
    pub fn look(&mut self, things: &[Thing]) -> Vec<Thing> {
        self.step(things, Instant::now(), SystemTime::now())
    }

    fn step(&mut self, things: &[Thing], steady: Instant, wall: SystemTime) -> Vec<Thing> {
        // One clock stands still while the PC sleeps, and the other one goes on.
        let awake = steady.saturating_duration_since(self.steady);
        let slept = wall.duration_since(self.wall).is_ok_and(|all| all.saturating_sub(awake) > Self::LONG);
        let last = self.steady;
        (self.steady, self.wall) = (steady, wall);
        let gone: Vec<Thing> = if slept {
            let was = self.with.iter().filter(|(_, seen)| last.saturating_duration_since(*seen) < Self::LATELY);
            was.map(|(t, _)| t.clone()).filter(|t| !things.iter().any(|now| now.on && now.path == t.path)).collect()
        } else {
            Vec::new()
        };
        for t in things.iter().filter(|t| t.on) {
            self.with.retain(|(old, _)| old.path != t.path);
            self.with.push((t.clone(), steady));
        }
        if slept {
            self.with.retain(|(_, seen)| *seen == steady);
        }
        gone
    }
}

/// Calls them back after a sleep. Cheap earphones wait for that, and some have forgotten who they belong to.
pub fn call_back(things: Vec<Thing>) {
    thread::spawn(move || {
        let conn = match Builder::system().and_then(|b| b.method_timeout(Duration::from_secs(25)).build()) {
            Ok(conn) => conn,
            Err(e) => return eprintln!("lwkshell cannot reach the radios: {e}"),
        };
        let mut left = things;
        for (i, wait) in [3, 4, 8, 15, 30].into_iter().enumerate() {
            thread::sleep(Duration::from_secs(wait));
            left.retain(|t| {
                let ask = |what: &str| conn.call_method(Some(BLUEZ), t.path.as_str(), Some("org.bluez.Device1"), what, &());
                let went = ask("Connect").or_else(|e| {
                    // Once is enough to be known again.
                    if i == 1 && ask("Pair").is_ok() { ask("Connect") } else { Err(e) }
                });
                eprintln!("lwkshell: {} after the sleep: {}", t.name, went.as_ref().map_or_else(ToString::to_string, |_| "here".into()));
                went.is_err()
            });
            if left.is_empty() {
                return;
            }
        }
    });
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn facts(list: Vec<(&str, Value)>) -> Facts {
        list.into_iter().map(|(k, v)| (k.to_string(), v.try_into().unwrap())).collect()
    }

    fn path(p: &str) -> OwnedObjectPath {
        ObjectPath::try_from(p.to_string()).unwrap().into()
    }

    #[test]
    fn who_comes_back_after_a_sleep() {
        let thing = |name: &str, on| Thing { path: format!("/{name}"), name: name.into(), on, ..Thing::default() };
        let (steady, wall) = (Instant::now(), SystemTime::now());
        let after = |awake: u64, all: u64| (steady + Duration::from_secs(awake), wall + Duration::from_secs(all));
        let mut nap = Nap { steady, wall, with: Vec::new() };
        let mut look = |things: &[Thing], (s, w)| nap.step(things, s, w).iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        assert!(look(&[thing("ears", true), thing("mouse", true)], after(5, 5)).is_empty());
        // They left a moment before the lid was closed.
        assert!(look(&[thing("ears", false), thing("mouse", true)], after(10, 10)).is_empty());
        assert_eq!(look(&[thing("ears", false), thing("mouse", true)], after(15, 3615)), ["ears"]);
        // Only once, and not after the next one either.
        assert!(look(&[thing("ears", false), thing("mouse", true)], after(20, 3620)).is_empty());
        assert!(look(&[thing("ears", false), thing("mouse", true)], after(25, 9000)).is_empty());
    }

    #[test]
    fn one_row_for_every_network() {
        let point = |ssid: &str, strength: u8, rsn: u32| {
            let f = facts(vec![("Ssid", ssid.as_bytes().to_vec().into()), ("Strength", strength.into()), ("RsnFlags", rsn.into())]);
            HashMap::from([("org.freedesktop.NetworkManager.AccessPoint".to_string(), f)])
        };
        let mut all = Objects::new();
        let list = [("Home", 40, 0x100), ("Home", 80, 0x100), ("Cafe", 99, 0), ("", 90, 0), ("Office", 30, 0x200), ("Old", 10, 0)];
        for (i, (ssid, strength, rsn)) in list.into_iter().enumerate() {
            all.insert(path(&format!("/ap/{i}")), point(ssid, strength, rsn));
        }
        let points: Vec<OwnedObjectPath> = (0..list.len()).map(|i| path(&format!("/ap/{i}"))).collect();
        let points: Vec<ObjectPath> = points.into_iter().map(|p| p.into_inner()).collect();
        let card = facts(vec![("AccessPoints", points.into()), ("ActiveAccessPoint", ObjectPath::try_from("/ap/0").unwrap().into())]);
        let nets = nets(&all, &card, &[b"Old".to_vec(), b"Home".to_vec()]);
        let names: Vec<&str> = nets.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Home", "Old", "Cafe", "Office"]);
        assert!(nets[0].on && nets[0].signal == 40 && nets[0].lock == Lock::Password);
        assert!(nets[1].known && nets[2].lock == Lock::Open && nets[3].lock == Lock::Work);
    }

    #[test]
    fn locks() {
        assert_eq!(lock(0, 0), Lock::Open);
        assert_eq!(lock(1, 0), Lock::Password);
        assert_eq!(lock(1, 0x400), Lock::Password);
        assert_eq!(lock(1, 0x300), Lock::Password);
        assert_eq!(lock(1, 0x200), Lock::Work);
    }

    #[test]
    fn plans_fit_the_lock() {
        let key = |keys, password| {
            let plan = plan("Home", b"Home", if keys == 1 { Lock::Open } else { Lock::Password }, keys, password);
            plan.get("802-11-wireless-security").map(|s| format!("{:?}", s["key-mgmt"]))
        };
        assert!(key(0x100, Some("secret12")).unwrap().contains("wpa-psk"));
        assert!(key(0x500, Some("secret12")).unwrap().contains("wpa-psk"));
        assert!(key(0x400, Some("secret12")).unwrap().contains("sae"));
        assert_eq!(key(1, None), None);
    }
}

//! What plays and what listens, as PipeWire tells it, and who uses the camera.

use crate::apps;
use serde_json::{Deserializer, Value};
use std::collections::BTreeMap;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{fs, thread};

/// The sound of one app. It may come in several pieces.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub ids: Vec<u32>,
    pub name: String,
    /// 0 to 1, like the big slider.
    pub level: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Streams {
    pub plays: Vec<Stream>,
    /// The apps that hear the microphone right now.
    pub hears: Vec<String>,
}

/// Tells whenever something changes. Nothing is asked again and again.
pub fn watch(mut tell: impl FnMut(Streams) -> bool) -> io::Result<()> {
    loop {
        let mut dump = Command::new("pw-dump")
            .args(["--monitor", "--no-colors"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut nodes = BTreeMap::new();
        let mut last = None;
        if let Some(out) = dump.stdout.take() {
            for list in Deserializer::from_reader(BufReader::new(out)).into_iter::<Vec<Value>>() {
                let Ok(list) = list else { break };
                list.into_iter().for_each(|thing| learn(&mut nodes, thing));
                let now = Some(sorted(&nodes));
                if now != last {
                    last.clone_from(&now);
                    if !now.is_some_and(&mut tell) {
                        let _ = dump.kill();
                        return Ok(());
                    }
                }
            }
        }
        let _ = dump.kill();
        let _ = dump.wait();
        // PipeWire was started again, or has not started yet.
        thread::sleep(Duration::from_secs(3));
    }
}

fn learn(nodes: &mut BTreeMap<u64, Value>, thing: Value) {
    let Some(id) = thing["id"].as_u64() else { return };
    if thing["info"].is_null() {
        nodes.remove(&id);
    } else if thing["info"]["props"]["media.class"].as_str().is_some_and(|c| c.starts_with("Stream/")) {
        nodes.insert(id, thing);
    }
}

fn sorted(nodes: &BTreeMap<u64, Value>) -> Streams {
    let mut all = Streams::default();
    for (id, node) in nodes {
        let info = &node["info"];
        let props = &info["props"];
        let name = ["application.name", "node.description", "node.name", "media.name"].iter().find_map(|k| props[k].as_str());
        let name = apps::called(name.unwrap_or("An app").trim()).to_string();
        let is = |key: &str| props[key].as_bool() == Some(true) || props[key].as_str() == Some("true");
        match props["media.class"].as_str() {
            // The desktop's own short sounds are not an app.
            Some("Stream/Output/Audio") if name == "LwkOS" => {}
            Some("Stream/Output/Audio") => {
                let Some((level, muted)) = volume(&info["params"]["Props"]) else { continue };
                match all.plays.iter_mut().find(|s| s.name == name) {
                    Some(same) => same.ids.push(*id as u32),
                    None => all.plays.push(Stream { ids: vec![*id as u32], name, level, muted }),
                }
            }
            // Meters listen too, but to the speakers or only to how loud it is.
            Some("Stream/Input/Audio") if info["state"] == "running" && !is("stream.capture.sink") && !is("stream.monitor") => {
                if !all.hears.contains(&name) {
                    all.hears.push(name);
                }
            }
            _ => {}
        }
    }
    all
}

/// PipeWire keeps the power of the sound. People, and wpctl, count in its cube root.
fn volume(params: &Value) -> Option<(f32, bool)> {
    let props = params.as_array()?.iter().find(|p| p["channelVolumes"].is_array())?;
    let most = props["channelVolumes"].as_array()?.iter().filter_map(Value::as_f64).fold(0.0, f64::max);
    Some((most.cbrt() as f32, props["mute"].as_bool().unwrap_or(false)))
}

pub fn set(ids: &[u32], level: f32) {
    for id in ids {
        wpctl(&["set-volume", &id.to_string(), &format!("{:.2}", level.clamp(0.0, 1.0))]);
        wpctl(&["set-mute", &id.to_string(), "0"]);
    }
}

pub fn mute(ids: &[u32], off: bool) {
    ids.iter().for_each(|id| wpctl(&["set-mute", &id.to_string(), if off { "1" } else { "0" }]));
}

fn wpctl(args: &[&str]) {
    let _ = Command::new("wpctl").args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// The app that has the camera open. `None`: nobody.
pub fn camera() -> Option<String> {
    let cameras: Vec<PathBuf> = list(Path::new("/dev"))
        .into_iter()
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("video")))
        .collect();
    if cameras.is_empty() {
        return None;
    }
    list(Path::new("/proc")).into_iter().find_map(|process| {
        let open = list(&process.join("fd")).into_iter().any(|fd| fs::read_link(fd).is_ok_and(|to| cameras.contains(&to)));
        let name = open.then(|| fs::read_to_string(process.join("comm")).unwrap_or_default())?;
        let name = name.trim();
        // They hand the picture on and look at new cameras for a moment.
        Some(if matches!(name, "pipewire" | "wireplumber") { "An app" } else { name }.to_string())
    })
}

fn list(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(id: u32, class: &str, name: &str, state: &str, loud: f64) -> Value {
        json!({"id": id, "info": {"state": state, "props": {"media.class": class, "application.name": name},
            "params": {"Props": [{"channelVolumes": [loud, loud / 2.0], "mute": false}, {"params": []}]}}})
    }

    #[test]
    fn apps_that_play_and_hear() {
        let mut nodes = BTreeMap::new();
        for thing in [
            node(40, "Stream/Output/Audio", "Music", "running", 0.125),
            node(41, "Stream/Output/Audio", "Music", "idle", 1.0),
            node(42, "Stream/Input/Audio", "foot", "running", 1.0),
            node(43, "Stream/Input/Audio", "Meeting", "suspended", 1.0),
            node(44, "Audio/Sink", "Speakers", "running", 1.0),
        ] {
            learn(&mut nodes, thing);
        }
        let mut meter = node(45, "Stream/Input/Audio", "Meter", "running", 1.0);
        meter["info"]["props"]["stream.monitor"] = json!(true);
        learn(&mut nodes, meter);
        let all = sorted(&nodes);
        assert_eq!(all.plays, [Stream { ids: vec![40, 41], name: "Music".into(), level: 0.5, muted: false }]);
        assert_eq!(all.hears, ["Terminal"]);
        learn(&mut nodes, json!({"id": 42, "info": null}));
        assert!(sorted(&nodes).hears.is_empty());
    }

    #[test]
    fn one_list_after_the_other() {
        let text = "[ {\"id\": 1} ]\n[ {\"id\": 1, \"info\": null} ]\n";
        assert_eq!(Deserializer::from_reader(text.as_bytes()).into_iter::<Vec<Value>>().filter(Result::is_ok).count(), 2);
    }
}

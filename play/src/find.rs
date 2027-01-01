//! Where games are on this PC: Steam, the Minecrafts of Prism Launcher, what Heroic
//! fetched from Epic and GOG, and everything that calls itself a game.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    /// "steam:620", "prism:Moon World", "heroic:legendary:Fortnite" or "app:supertux2.desktop".
    pub id: String,
    pub name: String,
    /// Where it is from, in a word.
    pub from: &'static str,
    /// What starts it.
    pub run: Vec<String>,
    pub cover: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    /// Seconds since 1970, and how many seconds it was played in all.
    pub last: u64,
    pub played: u64,
    pub size: u64,
}

fn words<const N: usize>(all: [&str; N]) -> Vec<String> {
    all.iter().map(|w| w.to_string()).collect()
}

/// The pairs of a file of Steam, each with the path of names above it: "apps/620/Playtime" and "134".
pub fn steam_pairs(text: &str) -> Vec<(String, String)> {
    let (mut out, mut path, mut key) = (Vec::new(), Vec::<String>::new(), None::<String>);
    let mut signs = text.chars().peekable();
    while let Some(c) = signs.next() {
        match c {
            '"' => {
                let mut word = String::new();
                while let Some(c) = signs.next() {
                    match c {
                        '"' => break,
                        '\\' => word.extend(signs.next()),
                        c => word.push(c),
                    }
                }
                match key.take() {
                    Some(k) => out.push((path.iter().chain([&k]).cloned().collect::<Vec<_>>().join("/"), word)),
                    None => key = Some(word),
                }
            }
            '{' => path.push(key.take().unwrap_or_default()),
            '}' => drop(path.pop()),
            '/' if signs.peek() == Some(&'/') => drop(signs.by_ref().find(|c| *c == '\n')),
            _ => {}
        }
    }
    out
}

fn list(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort();
    all
}

fn named(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn first_file(all: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    all.into_iter().find(|p| p.is_file())
}

/// The tall picture of a game. Steam changed twice where it keeps them.
fn steam_cover(root: &Path, id: &str) -> Option<PathBuf> {
    let all = root.join("appcache/librarycache");
    let own = all.join(id);
    let names = ["library_600x900.jpg", "library_capsule.jpg"];
    first_file(names.iter().map(|n| own.join(n)))
        .or_else(|| first_file([all.join(format!("{id}_library_600x900.jpg"))]))
        .or_else(|| list(&own).iter().filter(|p| p.is_dir()).find_map(|d| first_file(names.iter().map(|n| d.join(n)))))
}

pub fn steam(root: &Path) -> Vec<Game> {
    let text = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut places: Vec<PathBuf> = steam_pairs(&text).into_iter().filter(|p| p.0.ends_with("/path")).map(|p| p.1.into()).collect();
    places.insert(0, root.to_path_buf());
    // How long each was played is in the file of each account.
    let mut times = HashMap::<String, (u64, u64)>::new();
    for account in list(&root.join("userdata")) {
        let text = fs::read_to_string(account.join("config/localconfig.vdf")).unwrap_or_default();
        for (path, value) in steam_pairs(&text) {
            let mut up = path.rsplit('/');
            let (Some(key), Some(id), Some("apps")) = (up.next(), up.next(), up.next()) else { continue };
            let Ok(n) = value.parse::<u64>() else { continue };
            let t = times.entry(id.to_string()).or_default();
            match key {
                "LastPlayed" => t.0 = t.0.max(n),
                "Playtime" => t.1 = t.1.max(n * 60),
                _ => {}
            }
        }
    }
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for place in places {
        for file in list(&place.join("steamapps")) {
            if !named(&file).starts_with("appmanifest_") {
                continue;
            }
            let pairs: HashMap<String, String> = steam_pairs(&fs::read_to_string(&file).unwrap_or_default()).into_iter().collect();
            let get = |key: &str| pairs.get(&format!("AppState/{key}")).cloned().unwrap_or_default();
            let (id, name) = (get("appid"), get("name"));
            // What Steam needs for itself is no game.
            let tool = ["Proton", "Steam Linux Runtime", "Steamworks", "SteamVR"].iter().any(|t| name.starts_with(t));
            if id.is_empty() || name.is_empty() || tool || !id.bytes().all(|b| b.is_ascii_digit()) || !seen.insert(id.clone()) {
                continue;
            }
            let (last, played) = times.get(&id).copied().unwrap_or_default();
            out.push(Game {
                run: vec!["xdg-open".into(), format!("steam://rungameid/{id}")],
                cover: steam_cover(root, &id),
                last: last.max(get("LastPlayed").parse().unwrap_or(0)),
                size: get("SizeOnDisk").parse().unwrap_or(0),
                id: format!("steam:{id}"),
                from: "Steam",
                name,
                played,
                icon: None,
            });
        }
    }
    out
}

/// Every Minecraft that was set up in Prism Launcher.
pub fn prism(root: &Path, start: &[&str]) -> Vec<Game> {
    let set = |text: &str, key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().to_string()));
    list(&root.join("instances"))
        .into_iter()
        .filter_map(|dir| {
            let text = fs::read_to_string(dir.join("instance.cfg")).ok()?;
            let (folder, number) = (named(&dir), |key| set(&text, key).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0));
            let icon = set(&text, "iconKey").unwrap_or_default();
            Some(Game {
                id: format!("prism:{folder}"),
                name: set(&text, "name").filter(|n| !n.is_empty()).unwrap_or_else(|| folder.clone()),
                from: "Minecraft",
                run: start.iter().map(|w| w.to_string()).chain(["-l".into(), folder]).collect(),
                cover: None,
                icon: first_file(["png", "jpg", "svg"].iter().map(|e| root.join("icons").join(format!("{icon}.{e}")))),
                last: number("lastLaunchTime") / 1000,
                played: number("totalTimePlayed"),
                size: 0,
            })
        })
        .collect()
}

/// What Heroic put on the disk. It keeps one list for each shop.
pub fn heroic(root: &Path) -> Vec<Game> {
    let read = |p: &str| fs::read_to_string(root.join(p)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
    let epic = read("legendaryConfig/legendary/installed.json");
    let gog = read("gog_store/installed.json");
    let here = |shop: &str, id: &str| match shop {
        "legendary" => epic.get(id).is_some(),
        _ => gog["installed"].as_array().is_some_and(|l| l.iter().any(|g| g["appName"] == id)),
    };
    let times = read("store/timestamp.json");
    let mut out = Vec::new();
    for (shop, file, key) in [
        ("legendary", "store_cache/legendary_library.json", "library"),
        ("gog", "store_cache/gog_library.json", "games"),
        ("sideload", "sideload_apps/library.json", "games"),
    ] {
        for g in read(file)[key].as_array().into_iter().flatten() {
            let (Some(id), Some(name)) = (g["app_name"].as_str(), g["title"].as_str()) else { continue };
            if shop != "sideload" && !here(shop, id) {
                continue;
            }
            out.push(Game {
                id: format!("heroic:{shop}:{id}"),
                name: name.into(),
                from: match shop {
                    "legendary" => "Epic",
                    "gog" => "GOG",
                    _ => "Heroic",
                },
                run: vec!["xdg-open".into(), format!("heroic://launch/{shop}/{id}")],
                played: times[id]["totalPlayed"].as_u64().unwrap_or(0) * 60,
                ..Game::default()
            });
        }
    }
    out
}

/// What is in an entry of the launcher, without what belongs to its other actions.
pub fn entry(text: &str) -> HashMap<&str, &str> {
    let main = text.split("\n[").find(|p| p.trim_start_matches('[').starts_with("Desktop Entry]")).unwrap_or("");
    main.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect()
}

/// The words of an Exec line, without the parts for files.
pub fn command(line: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    let mut signs = line.replace("\\\\", "\\").chars().collect::<Vec<_>>().into_iter().peekable();
    while let Some(c) = signs.next() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            '\\' if signs.peek().is_some() => word.extend(signs.next()),
            '%' if !quoted => match signs.next() {
                Some('%') => word.push('%'),
                _ => continue,
            },
            c if c.is_whitespace() && !quoted => {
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

/// A picture for an app, the largest there is.
pub fn icon(name: &str, data: &[PathBuf]) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return first_file([PathBuf::from(name)]);
    }
    for base in data {
        for (size, end) in
            [("512x512", "png"), ("256x256", "png"), ("scalable", "svg"), ("128x128", "png"), ("64x64", "png"), ("48x48", "png")]
        {
            let p = base.join("icons/hicolor").join(size).join("apps").join(format!("{name}.{end}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    data.iter().find_map(|b| first_file([b.join("pixmaps").join(format!("{name}.png"))]))
}

/// The programs games come from. They are no games themselves.
pub const SHOPS: [(&str, &str); 4] = [
    ("com.valvesoftware.Steam", "Steam"),
    ("org.prismlauncher.PrismLauncher", "Prism Launcher"),
    ("com.heroicgameslauncher.hgl", "Heroic"),
    ("net.lutris.Lutris", "Lutris"),
];

/// Everything in the launcher, and whether it says that it is a game.
pub fn apps(data: &[PathBuf]) -> Vec<(Game, bool)> {
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for base in data {
        for file in list(&base.join("applications")) {
            let name = named(&file);
            if !name.ends_with(".desktop") || !seen.insert(name.clone()) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&file) else { continue };
            let e = entry(&text);
            let get = |key: &str| e.get(key).copied().unwrap_or("");
            let run = command(get("Exec"));
            if get("NoDisplay") == "true"
                || get("Hidden") == "true"
                || get("Type") != "Application"
                || run.is_empty()
                || get("Terminal") == "true"
            {
                continue;
            }
            let id = name.trim_end_matches(".desktop");
            let kinds: Vec<&str> = get("Categories").split(';').collect();
            let game = kinds.contains(&"Game") && !SHOPS.iter().any(|s| s.0 == id) && !run.iter().any(|w| w.starts_with("steam://"));
            let g = Game {
                name: get("Name").into(),
                from: if name.starts_with("windows-") { "Windows" } else { "This PC" },
                icon: icon(get("Icon"), data),
                id: format!("app:{name}"),
                run,
                ..Game::default()
            };
            out.push((g, game));
        }
    }
    out.sort_by_key(|(g, _)| g.name.to_lowercase());
    out
}

/// All games. `home` is where everything of a person is.
pub fn all(home: &Path, data: &[PathBuf]) -> Vec<Game> {
    let boxed = home.join(".var/app");
    let mut roots = HashSet::new();
    let mut out = Vec::new();
    for root in [
        boxed.join("com.valvesoftware.Steam/.local/share/Steam"),
        boxed.join("com.valvesoftware.Steam/data/Steam"),
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
    ] {
        // Some are only another way to the same folder.
        if let Ok(root) = root.canonicalize() {
            if roots.insert(root.clone()) {
                out.extend(steam(&root));
            }
        }
    }
    out.extend(prism(
        &boxed.join("org.prismlauncher.PrismLauncher/data/PrismLauncher"),
        &["flatpak", "run", "org.prismlauncher.PrismLauncher"],
    ));
    out.extend(prism(&home.join(".local/share/PrismLauncher"), &["prismlauncher"]));
    out.extend(heroic(&boxed.join("com.heroicgameslauncher.hgl/config/heroic")));
    out.extend(heroic(&home.join(".config/heroic")));
    out.extend(apps(data).into_iter().filter(|a| a.1).map(|a| a.0));
    let mut seen = HashSet::new();
    out.retain(|g| seen.insert(g.id.clone()));
    out
}

/// A program or a page of yours that is not in the launcher.
pub fn own(id: &str, name: &str, file: &str) -> Game {
    let windows = Path::new(file).extension().is_some_and(|e| ["exe", "msi", "bat"].iter().any(|w| e.eq_ignore_ascii_case(w)));
    let run = if windows {
        let folder = Path::new(file).parent().unwrap_or(Path::new("/")).display();
        let own = format!("--filesystem={folder}");
        words(["flatpak", "run", "--user", &own, "org.winehq.Wine", "start", "/wait", "/unix", file])
    } else {
        words([file])
    };
    Game { id: id.into(), name: name.into(), from: if windows { "Windows" } else { "This PC" }, run, ..Game::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lwkplay-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn put(root: &Path, at: &str, text: &str) {
        let p = root.join(at);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn steam_games() {
        let home = place("steam");
        let root = home.join(".local/share/Steam");
        let second = home.join("disk");
        put(
            &root,
            "steamapps/libraryfolders.vdf",
            &format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\" {{ \"path\" \"{}\" }}\n}}\n",
                root.display().to_string().replace('\\', "\\\\"),
                second.display().to_string().replace('\\', "\\\\")
            ),
        );
        put(
            &root,
            "steamapps/appmanifest_620.acf",
            "\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal \\\"2\\\"\"\n\t\"LastPlayed\"\t\"5\"\n\t\"SizeOnDisk\"\t\"1200\"\n}\n",
        );
        put(&root, "steamapps/appmanifest_1.acf", "\"AppState\" { \"appid\" \"1\" \"name\" \"Proton 9.0\" }");
        put(&second, "steamapps/appmanifest_70.acf", "\"AppState\" { \"appid\" \"70\" \"name\" \"Half-Life\" }");
        put(&root, "appcache/librarycache/620/abc/library_capsule.jpg", "x");
        put(
            &root,
            "userdata/99/config/localconfig.vdf",
            "\"UserLocalConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \"620\" { \"LastPlayed\" \"900\" \"Playtime\" \"134\" } } } } } }",
        );
        let all = all(&home, &[]);
        assert_eq!(all.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Portal \"2\"", "Half-Life"]);
        assert_eq!((all[0].last, all[0].played, all[0].size), (900, 134 * 60, 1200));
        assert!(all[0].cover.as_ref().unwrap().ends_with("620/abc/library_capsule.jpg"));
        assert_eq!(all[0].run, ["xdg-open", "steam://rungameid/620"]);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn minecraft_and_heroic() {
        let home = place("others");
        put(
            &home,
            ".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/instances/Moon World/instance.cfg",
            "[General]\nname=Moon World!\niconKey=moon\nlastLaunchTime=7000\ntotalTimePlayed=60\n",
        );
        put(&home, ".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/icons/moon.png", "x");
        let root = ".var/app/com.heroicgameslauncher.hgl/config/heroic";
        put(&home, &format!("{root}/legendaryConfig/legendary/installed.json"), r#"{"Abc":{}}"#);
        put(
            &home,
            &format!("{root}/store_cache/legendary_library.json"),
            r#"{"library":[{"app_name":"Abc","title":"Alan"},{"app_name":"No","title":"Not here"}]}"#,
        );
        let all = all(&home, &[]);
        assert_eq!(all.len(), 2, "{all:?}");
        assert_eq!((all[0].name.as_str(), all[0].last, all[0].played), ("Moon World!", 7, 60));
        assert_eq!(all[0].run.last().unwrap(), "Moon World");
        assert!(all[0].icon.is_some());
        assert_eq!(all[1].run, ["xdg-open", "heroic://launch/legendary/Abc"]);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn what_calls_itself_a_game() {
        let home = place("apps");
        let data = home.join("share");
        put(
            &data,
            "applications/tux.desktop",
            "[Desktop Entry]\nType=Application\nName=SuperTux\nExec=\"/opt/my games/tux\" --full %U\nIcon=tux\nCategories=Game;Arcade;\n\n[Desktop Action x]\nName=Other\nExec=no\n",
        );
        put(
            &data,
            "applications/com.valvesoftware.Steam.desktop",
            "[Desktop Entry]\nType=Application\nName=Steam\nExec=steam\nCategories=Game;\n",
        );
        put(
            &data,
            "applications/windows-pinball.desktop",
            "[Desktop Entry]\nType=Application\nName=Pinball\nExec=flatpak run org.winehq.Wine C:\\\\\\\\Pinball.lnk\nCategories=Wine;\n",
        );
        put(&data, "icons/hicolor/256x256/apps/tux.png", "x");
        let all = apps(&[data]);
        assert_eq!(all.iter().filter(|a| a.1).count(), 1);
        let tux = &all.iter().find(|a| a.1).unwrap().0;
        assert_eq!((tux.name.as_str(), tux.run.as_slice()), ("SuperTux", ["/opt/my games/tux".to_string(), "--full".into()].as_slice()));
        assert!(tux.icon.is_some());
        let pinball = &all.iter().find(|a| a.0.name == "Pinball").unwrap().0;
        assert_eq!((pinball.from, pinball.run.last().unwrap().as_str()), ("Windows", "C:\\Pinball.lnk"));
        fs::remove_dir_all(home).unwrap();
        assert_eq!(own("own:1", "x", "/g/My Game.EXE").run.last().unwrap(), "/g/My Game.EXE");
    }
}

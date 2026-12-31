//! LwkMonitor: what your PC is doing, and what you can do about it. How it
//! looks is a web page. This gives it a window and tells it the numbers.

mod pulse;
mod tasks;

#[path = "../../shell/src/apps.rs"]
#[allow(dead_code)]
mod apps;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::{env, fs, thread};
use webkit2gtk::{
    SecurityManagerExt, SettingsExt, URISchemeRequest, URISchemeRequestExt, UserContentManager,
    UserContentManagerExt, WebContext, WebContextExt, WebView, WebViewExt,
};

const ID: &str = "lwkmonitor";

macro_rules! page {
    ($($name:literal),* $(,)?) => { [$(($name, include_bytes!(concat!("../ui/", $name)).as_slice())),*] };
}

static PAGE: [(&str, &[u8]); 7] = page![
    "detail.js",
    "graph.js",
    "host.js",
    "index.html",
    "main.js",
    "style.css",
    "sums.js"
];

static LOOKS: Mutex<Option<(pulse::Pulse, tasks::Tasks)>> = Mutex::new(None);

fn main() {
    glib::set_prgname(Some(ID));
    let app = gtk::Application::new(
        Some("io.github.lwkmoon.LwkMonitor"),
        gio::ApplicationFlags::empty(),
    );
    // Opened twice, the first one comes to the front.
    app.connect_activate(|app| match app.active_window() {
        Some(window) => window.present(),
        None => build(app),
    });
    app.run();
}

fn build(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::new(app);
    window.set_title("LwkMonitor");
    window.set_icon_name(Some("utilities-system-monitor"));
    window.set_default_size(1000, 640);
    window.set_size_request(560, 420);

    let context = WebContext::new_ephemeral();
    if let Some(security) = context.security_manager() {
        security.register_uri_scheme_as_secure("lwk");
        security.register_uri_scheme_as_cors_enabled("lwk");
    }
    context.register_uri_scheme("lwk", serve);
    let manager = UserContentManager::new();
    let settings = webkit2gtk::Settings::new();
    settings.set_enable_write_console_messages_to_stdout(env::var_os("LWK_TALK").is_some());
    let view = WebView::builder()
        .web_context(&context)
        .user_content_manager(&manager)
        .settings(&settings)
        .build();
    // The same black as the page, so nothing flashes while it opens.
    view.set_background_color(&gdk::RGBA::new(
        11.0 / 255.0,
        10.0 / 255.0,
        9.0 / 255.0,
        1.0,
    ));
    // The menu of a web page has nothing to do here.
    view.connect_context_menu(|_, _, _, _| true);
    let answers = view.downgrade();
    manager.connect_script_message_received(Some("lwk"), move |_, said| {
        let Some(said) = said.js_value().map(|v| v.to_string()) else {
            return;
        };
        let Ok(v) = serde_json::from_str::<Value>(&said) else {
            return;
        };
        let (id, name, args) = (
            v["id"].as_u64().unwrap_or(0),
            v["name"].as_str().unwrap_or("").to_string(),
            v["args"].clone(),
        );
        let answers = answers.clone();
        // Reading what 200 programs do takes a moment, so the window goes on meanwhile.
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || call(&name, &args))
                .await
                .unwrap_or_else(|_| Err("failed".into()));
            let (good, value) = match result {
                Ok(v) => (true, v),
                Err(e) => (false, json!(e)),
            };
            if let Some(view) = answers.upgrade() {
                let script = format!("window.lwk.answer({id},{good},{})", safe(&value));
                view.evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
            }
        });
    });
    manager.register_script_message_handler("lwk");
    window.add(&view);
    view.load_uri("lwk://monitor/index.html");
    window.show_all();
    view.grab_focus();
}

/// JSON is also a value in JavaScript, except that these two end a line there.
fn safe(value: &Value) -> String {
    value
        .to_string()
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Hands out the page and the pictures of the apps. There is nothing else to get here.
fn serve(request: &URISchemeRequest) {
    let path = request.path().unwrap_or_default();
    let name = path.trim_start_matches('/');
    if let Some(icon) = name.strip_prefix("icon/") {
        return match picture(icon) {
            Some((bytes, kind)) => {
                let long = bytes.len() as i64;
                let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
                request.finish(&stream, long, Some(kind));
            }
            None => request.finish_error(&mut glib::Error::new(
                gio::IOErrorEnum::NotFound,
                "no picture",
            )),
        };
    }
    match PAGE.iter().find(|p| p.0 == name) {
        Some((name, bytes)) => {
            let kind = match name.rsplit_once('.').map(|n| n.1) {
                Some("html") => "text/html",
                Some("css") => "text/css",
                _ => "text/javascript",
            };
            let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(bytes));
            request.finish(&stream, bytes.len() as i64, Some(kind));
        }
        None => request.finish_error(&mut glib::Error::new(
            gio::IOErrorEnum::NotFound,
            "not here",
        )),
    }
}

/// The icon of an installed app, by the app's id.
fn picture(id: &str) -> Option<(Vec<u8>, &'static str)> {
    // The desktop made a tile of every app, so it looks the same here.
    let key = id.to_lowercase();
    let tile =
        env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join(format!("lwkos/{key}.png")));
    if let Some(bytes) = tile
        .filter(|_| !key.contains(['/', '.']))
        .and_then(|t| fs::read(t).ok())
    {
        return Some((bytes, "image/png"));
    }
    let icon = apps::installed().into_iter().find(|a| a.id == id)?.icon;
    let file = if icon.starts_with('/') {
        PathBuf::from(icon)
    } else {
        gtk::IconTheme::default()?
            .lookup_icon(&icon, 64, gtk::IconLookupFlags::empty())?
            .filename()?
    };
    let kind = match file.extension()?.to_str()? {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => return None,
    };
    Some((fs::read(file).ok().filter(|b| b.len() < 4_000_000)?, kind))
}

fn settings() -> Option<PathBuf> {
    let home = || Some(PathBuf::from(env::var_os("HOME")?).join(".config"));
    let folder = env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(home)?;
    Some(folder.join("lwkos/monitor.json"))
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let mut held = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    let (pulse, tasks) = held.get_or_insert_with(Default::default);
    match name {
        "look" => {
            let mut look = pulse.look();
            // A first look has nothing to compare with.
            if pulse.seconds == 0.0 {
                tasks.look(0, 0.0);
                thread::sleep(std::time::Duration::from_millis(300));
                look = pulse.look();
            }
            let all = tasks.look(pulse.spent, pulse.seconds);
            look["tasks"] = all["tasks"].clone();
            look["groups"] = all["groups"].clone();
            Ok(look)
        }
        "about" => tasks.about(
            args["pid"]
                .as_u64()
                .and_then(|p| u32::try_from(p).ok())
                .ok_or("gone")?,
        ),
        "act" => tasks::act(args["what"].as_str().unwrap_or(""), &args["who"]),
        "load" => Ok(settings()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)),
        "save" => {
            let path = settings().ok_or("failed")?;
            let _ = path.parent().map(fs::create_dir_all);
            fs::write(path, args["what"].to_string())
                .map(|()| Value::Null)
                .map_err(|e| e.to_string())
        }
        "show" => {
            // Opens the folder something is in.
            let file = PathBuf::from(args["file"].as_str().unwrap_or(""));
            let folder = if file.is_dir() {
                file
            } else {
                file.parent().ok_or("gone")?.to_path_buf()
            };
            Ok(json!(
                folder.is_dir() && apps::run(std::process::Command::new("xdg-open").arg(folder))
            ))
        }
        _ => Err(format!("{name}: unknown")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_complete() {
        for (from, bytes) in PAGE {
            for part in String::from_utf8_lossy(bytes).split("from './").skip(1) {
                let name = part.split('\'').next().unwrap_or_default();
                assert!(PAGE.iter().any(|p| p.0 == name), "{from} needs {name}");
            }
        }
    }

    #[test]
    fn a_whole_look() {
        let look = call("look", &Value::Null).unwrap();
        assert!(look["tasks"].as_array().is_some_and(|t| !t.is_empty()));
        assert!(look["groups"].as_object().is_some_and(|g| !g.is_empty()));
        assert!(call("nonsense", &Value::Null).is_err());
    }
}

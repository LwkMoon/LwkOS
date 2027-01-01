//! The welcome and the guide: one layer over the whole screen, in a process of its own. Only its cards
//! take the mouse. Everything else goes through to the desktop, so what it teaches is tried for real.

use crate::{pc, safe, senses, serve};
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use webkit2gtk::{
    SecurityManagerExt, SettingsExt, UserContentManager, UserContentManagerExt, WebContext, WebContextExt, WebView, WebViewExt,
};

/// The words it may say to `lwk`, and how many there can be after each.
const WORDS: [(&str, usize); 3] = [("color", 1), ("on", 1), ("off", 1)];
/// What it may open.
const APPS: [&str; 3] = ["lwkexplorer", "lwkstore", "lwksettings"];

thread_local! {
    static STAGE: RefCell<Option<(gtk::Window, WebView)>> = const { RefCell::new(None) };
}

fn door() -> PathBuf {
    senses::runtime().join("lwkbuddy-guide.sock")
}

pub fn is(word: &str) -> bool {
    matches!(word, "hello" | "guide")
}

/// For tests, and for whoever builds on LwkOS: `lwk.met` on the command line of the kernel.
fn unwanted() -> bool {
    fs::read_to_string("/proc/cmdline").is_ok_and(|c| c.split_whitespace().any(|w| w == "lwk.met"))
}

/// Shows it, and says on the last line what came of it.
pub fn run(word: &str) {
    if word == "hello" && unwanted() {
        println!("{}", json!({ "skipped": true }));
        return;
    }
    // One at a time.
    if UnixStream::connect(door()).is_ok() {
        return;
    }
    let _ = fs::remove_file(door());
    let _held = UnixListener::bind(door());
    if let Err(e) = gtk::init() {
        eprintln!("lwkbuddy: no desktop for the guide: {e}");
        std::process::exit(1);
    }
    let (window, view) = build();
    view.load_uri(&format!("lwk://buddy/hello.html?{word}"));
    STAGE.with(|s| *s.borrow_mut() = Some((window, view)));
    if word == "hello" {
        // It belongs to the buddy. When he is switched off, nobody waits for it any more.
        let his = std::os::unix::process::parent_id();
        glib::timeout_add_seconds_local(2, move || {
            if std::os::unix::process::parent_id() != his {
                gtk::main_quit();
            }
            glib::ControlFlow::Continue
        });
    }
    gtk::main();
    let _ = fs::remove_file(door());
}

fn build() -> (gtk::Window, WebView) {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.init_layer_shell();
    window.set_namespace("lwk-hello");
    window.set_layer(Layer::Overlay);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_app_paintable(true);
    if let Some(visual) = WidgetExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    window.connect_destroy(|_| std::process::exit(3));

    let context = WebContext::new_ephemeral();
    if let Some(security) = context.security_manager() {
        security.register_uri_scheme_as_secure("lwk");
        security.register_uri_scheme_as_cors_enabled("lwk");
    }
    context.register_uri_scheme("lwk", serve);
    let manager = UserContentManager::new();
    manager.connect_script_message_received(Some("lwk"), |_, said| {
        let Some(said) = said.js_value().map(|v| v.to_string()) else { return };
        if let Ok(v) = serde_json::from_str::<Value>(&said) {
            call(v["id"].as_u64().unwrap_or(0), v["name"].as_str().unwrap_or("").into(), v["args"].clone());
        }
    });
    manager.register_script_message_handler("lwk");
    let settings = webkit2gtk::Settings::new();
    settings.set_enable_write_console_messages_to_stdout(std::env::var_os("LWK_TALK").is_some());
    let view = WebView::builder().web_context(&context).user_content_manager(&manager).settings(&settings).build();
    view.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));
    window.add(&view);
    (window, view)
}

fn with(does: impl FnOnce(&gtk::Window, &WebView)) {
    STAGE.with(|s| {
        if let Some((window, view)) = &*s.borrow() {
            does(window, view);
        }
    });
}

fn answer(id: u64, result: &Result<Value, String>) {
    let (good, value) = match result {
        Ok(v) => (true, safe(v)),
        Err(e) => (false, safe(&json!(e))),
    };
    with(|_, view| {
        view.evaluate_javascript(&format!("window.lwk.answer({id},{good},{value})"), None, None, gio::Cancellable::NONE, |_| {})
    });
}

/// Where clicks belong to it. Everywhere else the desktop gets them.
fn shape(rects: &Value) -> cairo::Region {
    let region = cairo::Region::create();
    for r in rects.as_array().into_iter().flatten().take(16) {
        let n = |i: usize| r[i].as_f64().unwrap_or(0.0).clamp(-20_000.0, 20_000.0) as i32;
        let _ = region.union_rectangle(&cairo::RectangleInt::new(n(0), n(1), n(2).max(0), n(3).max(0)));
    }
    region
}

fn call(id: u64, name: String, args: Value) {
    match name.as_str() {
        "ready" => {
            with(|window, _| window.show_all());
            answer(id, &Ok(Value::Null));
        }
        "shape" => {
            with(|window, _| window.input_shape_combine_region(Some(&shape(&args["rects"]))));
            answer(id, &Ok(Value::Null));
        }
        "keys" => {
            let on = args["on"].as_bool().unwrap_or(false);
            with(|window, _| window.set_keyboard_mode(if on { KeyboardMode::Exclusive } else { KeyboardMode::None }));
            answer(id, &Ok(Value::Null));
        }
        "end" => {
            // The buddy waits for the first kind, and is told about the second.
            println!("{args}");
            let _ = std::io::stdout().flush();
            let seen: Vec<&str> = args["seen"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if let Ok(mut there) = UnixStream::connect(crate::socket()) {
                let _ = there.write_all(format!("seen {}", seen.join(",")).as_bytes());
            }
            gtk::main_quit();
        }
        _ => drop(thread::spawn(move || {
            let result = ask(&name, &args);
            glib::idle_add_once(move || answer(id, &result));
        })),
    }
}

fn ask(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "now" => Ok(now(args["views"].as_bool().unwrap_or(false))),
        "about" => {
            let settings = pc::call("load_settings", &Value::Null)?;
            Ok(json!({ "outfit": settings["outfit"], "seen": settings["tour"]["seen"], "stick": Path::new("/run/live/medium").exists() }))
        }
        "lwk" => {
            let words: Vec<&str> = args["words"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let fine = |w: &str| w.len() < 24 && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#' || b == b'_');
            let good = WORDS.iter().any(|(word, n)| words.first() == Some(word) && words.len() == n + 1) && words.iter().all(|w| fine(w));
            if good { Ok(json!(pc::said("lwk", &words).is_some())) } else { Err("not one of its words".into()) }
        }
        // What it is at, for the tests.
        "note" => {
            if std::env::var_os("LWK_TALK").is_some() {
                eprintln!("{}", args["text"].as_str().unwrap_or(""));
            }
            Ok(Value::Null)
        }
        "open" => match APPS.iter().find(|a| args["app"] == **a) {
            Some(app) => Ok(json!(pc::run(&mut Command::new(app)))),
            None => Err("not one of its apps".into()),
        },
        _ => Err(format!("{name}: unknown")),
    }
}

/// How the desktop looks right now: that is how it notices that you did it.
fn now(views: bool) -> Value {
    let read = |name: &str| {
        let text = fs::read_to_string(senses::runtime().join(name)).unwrap_or_default();
        serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)
    };
    let mut all = read("lwkos-desk.json");
    if !all.is_object() {
        all = json!({});
    }
    let front = all["front"].take();
    all["windows"] = if front.is_object() { json!([front]) } else { json!([]) };
    // Asking KWin costs a moment, so only while it matters.
    all["views"] = json!(views && glance());
    all
}

fn glance() -> bool {
    let words = ["--user", "get-property", "org.kde.KWin", "/Effects", "org.kde.kwin.Effects", "activeEffects"];
    let out = Command::new("busctl").args(words).stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("lwkviews"))
}

/// Started by the buddy. Comes back with what the page said at the end.
pub fn show(word: &str) -> Result<Value, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let out = Command::new(me).arg(word).stdin(Stdio::null()).stderr(Stdio::inherit()).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let last = text.lines().rev().find_map(|l| serde_json::from_str::<Value>(l).ok().filter(Value::is_object));
    last.ok_or_else(|| format!("the {word} ended early: {}", out.status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PAGE;

    #[test]
    fn only_says_what_it_may() {
        assert!(ask("lwk", &json!({ "words": ["quit"] })).is_err());
        assert!(ask("lwk", &json!({ "words": ["on", "x; reboot"] })).is_err());
        assert!(ask("lwk", &json!({ "words": ["color"] })).is_err());
        assert!(ask("open", &json!({ "app": "sh" })).is_err());
        assert!(ask("nonsense", &Value::Null).is_err());
        assert!(is("guide") && is("hello") && !is("call"));
        assert!(PAGE.iter().any(|p| p.0 == "hello.html"));
    }

    #[test]
    fn clicks_go_through_beside_its_cards() {
        let region = shape(&json!([[10, 10, 100, 50], [200, 10, 20, 20]]));
        assert!(region.contains_point(15, 15) && region.contains_point(210, 15) && !region.contains_point(150, 15));
        assert!(shape(&Value::Null).is_empty());
    }
}

//! A window with a page in it, for LwkMonitor and LwkStore. The page asks its
//! program for things by name, and gets an answer. It cannot do anything else.

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::{env, process::Command, thread, time::Duration};
use webkit2gtk::{
    SecurityManagerExt, SettingsExt, URISchemeRequest, URISchemeRequestExt, UserContentManager, UserContentManagerExt, WebContext,
    WebContextExt, WebView, WebViewExt,
};

#[path = "../../shell/src/tint.rs"]
mod tint;

/// The file, and what kind it is.
pub type Picture = (Vec<u8>, &'static str);

pub struct Frame {
    /// The name of its command.
    pub name: &'static str,
    pub title: &'static str,
    pub id: &'static str,
    pub icon: &'static str,
    pub size: (i32, i32),
    pub least: (i32, i32),
    pub page: &'static [(&'static str, &'static [u8])],
    pub call: fn(&str, &Value) -> Result<Value, String>,
    /// A picture by its name.
    pub picture: fn(&str) -> Option<Picture>,
    /// Whether something still has to be finished when the window is closed.
    pub busy: fn() -> bool,
}

/// What it was opened for, until the page asks.
static WORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Where that was said, for names of files without their folder.
static FROM: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Files that were dropped on the page. A web page is not told where they are.
static DROPPED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Something in the page is not saved yet, so it is asked before the window goes.
static ASKS: AtomicBool = AtomicBool::new(false);

#[allow(dead_code)]
pub fn asks(on: bool) {
    ASKS.store(on, Ordering::Relaxed);
}

/// Closes the window without asking again.
#[allow(dead_code)]
pub fn leave() {
    asks(false);
    glib::MainContext::default().invoke(|| {
        let app = gio::Application::default().and_then(|a| a.downcast::<gtk::Application>().ok());
        app.iter().flat_map(|a| a.windows()).for_each(|w| w.close());
    });
}

#[allow(dead_code)]
pub fn word() -> String {
    std::mem::take(&mut *WORDS.lock().unwrap_or_else(PoisonError::into_inner)).join(" ")
}

/// The same, as files.
#[allow(dead_code)]
pub fn files() -> Vec<PathBuf> {
    let words = std::mem::take(&mut *WORDS.lock().unwrap_or_else(PoisonError::into_inner));
    let from = FROM.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_else(|| "/".into());
    words.iter().filter_map(|w| if w.starts_with("file:") { gio::File::for_uri(w).path() } else { Some(from.join(w)) }).collect()
}

#[allow(dead_code)]
pub fn dropped() -> Vec<PathBuf> {
    std::mem::take(&mut *DROPPED.lock().unwrap_or_else(PoisonError::into_inner))
}

pub fn run(frame: &'static Frame) {
    // The page engine would load all of OpenGL for a few lists and buttons. Drawn without it, a
    // window takes about 200 MB less, and nothing in here moves enough to miss it.
    // SAFETY: nothing else runs yet that could read it at the same time.
    unsafe { env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    glib::set_prgname(Some(frame.name));
    let app = gtk::Application::new(Some(frame.id), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    app.connect_command_line(move |app, line| {
        let words = line.arguments().iter().skip(1).map(|w| w.to_string_lossy().into_owned()).collect();
        *FROM.lock().unwrap_or_else(PoisonError::into_inner) = line.cwd();
        *WORDS.lock().unwrap_or_else(PoisonError::into_inner) = words;
        // Opened twice, the first one comes to the front.
        match app.windows().first() {
            Some(window) => {
                window.show_all();
                window.present();
                // The window manager only lets the desktop do that.
                if let Ok(mut lwk) = Command::new("lwk").args(["front", frame.name]).spawn() {
                    thread::spawn(move || lwk.wait());
                }
                if let Some(view) = window.child().and_then(|c| c.downcast::<WebView>().ok()) {
                    view.evaluate_javascript("window.lwk.called?.()", None, None, gio::Cancellable::NONE, |_| {});
                }
            }
            None => build(app, frame),
        }
        0
    });
    app.run();
}

fn build(app: &gtk::Application, frame: &'static Frame) {
    let window = gtk::ApplicationWindow::new(app);
    window.set_title(frame.title);
    window.set_icon_name(Some(frame.icon));
    window.set_default_size(frame.size.0, frame.size.1);
    window.set_size_request(frame.least.0, frame.least.1);

    let context = WebContext::new_ephemeral();
    if let Some(security) = context.security_manager() {
        security.register_uri_scheme_as_secure("lwk");
        security.register_uri_scheme_as_cors_enabled("lwk");
    }
    context.register_uri_scheme("lwk", move |request| serve(request, frame));
    let manager = UserContentManager::new();
    let settings = webkit2gtk::Settings::new();
    settings.set_enable_write_console_messages_to_stdout(env::var_os("LWK_TALK").is_some());
    let view = WebView::builder().web_context(&context).user_content_manager(&manager).settings(&settings).build();
    // The same black as the page, so nothing flashes while it opens.
    view.set_background_color(&gdk::RGBA::new(11.0 / 255.0, 10.0 / 255.0, 9.0 / 255.0, 1.0));
    // The menu of a web page has nothing to do here.
    view.connect_context_menu(|_, _, _, _| true);
    view.connect_drag_data_received(|_, _, _, _, data, _, _| {
        let files: Vec<PathBuf> = data.uris().iter().filter_map(|u| gio::File::for_uri(u).path()).collect();
        if !files.is_empty() {
            *DROPPED.lock().unwrap_or_else(PoisonError::into_inner) = files;
        }
    });
    let answers = view.downgrade();
    manager.connect_script_message_received(Some("lwk"), move |_, said| {
        let Some(said) = said.js_value().map(|v| v.to_string()) else {
            return;
        };
        let Ok(v) = serde_json::from_str::<Value>(&said) else {
            return;
        };
        let (id, name, args) = (v["id"].as_u64().unwrap_or(0), v["name"].as_str().unwrap_or("").to_string(), v["args"].clone());
        let answers = answers.clone();
        // Some of it takes a moment, so the window goes on meanwhile.
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || (frame.call)(&name, &args)).await.unwrap_or_else(|_| Err("failed".into()));
            let (good, value) = match result {
                Ok(v) => (true, v),
                Err(e) => (false, json!(e)),
            };
            if let Some(view) = answers.upgrade() {
                follow(&view);
                let script = format!("window.lwk.answer({id},{good},{})", safe(&value));
                view.evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
            }
        });
    });
    manager.register_script_message_handler("lwk");
    window.add(&view);
    view.load_uri(&format!("lwk://{}/index.html", frame.name));
    let asked = view.downgrade();
    window.connect_delete_event(move |window, _| {
        if let Some(view) = asked.upgrade().filter(|_| ASKS.load(Ordering::Relaxed)) {
            view.evaluate_javascript("window.lwk.leaving?.()", None, None, gio::Cancellable::NONE, |_| {});
            return glib::Propagation::Stop;
        }
        if !(frame.busy)() {
            return glib::Propagation::Proceed;
        }
        // It finishes that without a window, and then goes too.
        window.hide();
        let window = window.clone();
        glib::timeout_add_local(Duration::from_secs(1), move || {
            if window.is_visible() {
                return glib::ControlFlow::Break;
            }
            if (frame.busy)() {
                return glib::ControlFlow::Continue;
            }
            window.close();
            glib::ControlFlow::Break
        });
        glib::Propagation::Stop
    });
    let seen = view.downgrade();
    window.connect_focus_in_event(move |_, _| {
        if let Some(view) = seen.upgrade() {
            follow(&view);
        }
        glib::Propagation::Proceed
    });
    window.show_all();
    view.grab_focus();
}

/// Another color was picked while the window is open: the page reads its styles again.
fn follow(view: &WebView) {
    thread_local!(static WORN: Cell<Option<tint::Ink>> = Cell::new(tint::chosen()));
    let now = tint::chosen();
    if WORN.replace(now) == now {
        return;
    }
    let name = now.map_or_else(|| "moon".into(), tint::hex);
    let script = format!("for (const l of document.querySelectorAll('link[rel=stylesheet]')) l.href = l.href.split('?')[0] + '?{name}'");
    view.evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
}

/// JSON is also a value in JavaScript, except that these two end a line there.
fn safe(value: &Value) -> String {
    value.to_string().replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

/// Hands out the page and the pictures of the apps. There is nothing else to get here.
fn serve(request: &URISchemeRequest, frame: &Frame) {
    let path = request.path().unwrap_or_default();
    let name = path.trim_start_matches('/');
    if let Some(icon) = name.strip_prefix("icon/") {
        return match (frame.picture)(icon) {
            Some((bytes, kind)) => {
                let long = bytes.len() as i64;
                let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
                request.finish(&stream, long, Some(kind));
            }
            None => request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, "no picture")),
        };
    }
    match frame.page.iter().find(|p| p.0 == name) {
        Some((name, bytes)) => {
            let kind = match name.rsplit_once('.').map(|n| n.1) {
                Some("html") => "text/html",
                Some("css") => "text/css",
                _ => "text/javascript",
            };
            let bytes = worn(name, bytes);
            let stream = gio::MemoryInputStream::from_bytes(&bytes);
            request.finish(&stream, bytes.len() as i64, Some(kind));
        }
        None => request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, "not here")),
    }
}

/// A style or a graph in the color that was picked. Other scripts are left alone: in
/// LwkSettings they have the colors to pick from.
fn worn(name: &str, bytes: &'static [u8]) -> glib::Bytes {
    let accent = tint::chosen().filter(|_| !name.ends_with(".js") || name == "graph.js");
    match (accent, std::str::from_utf8(bytes)) {
        (Some(accent), Ok(text)) => glib::Bytes::from_owned(tint::dress(text, accent).into_bytes()),
        _ => glib::Bytes::from_static(bytes),
    }
}

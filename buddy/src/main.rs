//! Lwk, the buddy who lives on the desktop. His looks, moods and games are a
//! web page. This gives it a window without a frame that follows him around,
//! and does what the page cannot do by itself.

mod brain;
mod checkup;
mod claude;
mod disk;
mod ears;
mod fingers;
mod gemini;
mod hands;
mod hello;
mod live;
mod load;
mod mail;
mod mouth;
mod names;
mod others;
mod parse;
mod pc;
mod quick;
mod reach;
mod senses;
mod who;
mod work;

#[path = "../../shell/src/tint.rs"]
mod tint;

#[path = "../../shell/src/apps.rs"]
#[allow(dead_code)]
mod apps;

use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use senses::{Rect, Senses};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use webkit2gtk::{
    SecurityManagerExt, SettingsExt, URISchemeRequest, URISchemeRequestExt, UserContentManager, UserContentManagerExt, WebContext,
    WebContextExt, WebView, WebViewExt,
};

/// The dock is the first thing he can stand on.
const DOCK: i32 = -1;

macro_rules! page {
    ($($name:literal),* $(,)?) => { [$(($name, include_bytes!(concat!("../ui/", $name)).as_slice())),*] };
}

/// He carries his page with him.
static PAGE: [(&str, &[u8]); 54] = page![
    "aloud.js",
    "apps.js",
    "brain.js",
    "brief.js",
    "cards.js",
    "chat.js",
    "checkup.js",
    "clip.js",
    "clock.js",
    "desk.js",
    "draw.js",
    "errands.js",
    "extras.js",
    "fx.js",
    "games.js",
    "gif.js",
    "guide.js",
    "hands.js",
    "hello.css",
    "hello.html",
    "hello.js",
    "host.js",
    "index.html",
    "life.js",
    "lines.js",
    "live.js",
    "main.js",
    "meet.js",
    "menu.css",
    "menu.js",
    "mp4.js",
    "news.js",
    "pace.js",
    "pets.js",
    "postcard.js",
    "roman.js",
    "room.js",
    "scrapbook.js",
    "shortcuts.js",
    "sidekick.js",
    "skills.js",
    "soul.js",
    "speech.js",
    "study.js",
    "talk.js",
    "tell.js",
    "tour.js",
    "translate.js",
    "voice.js",
    "wants.js",
    "weather.js",
    "week.js",
    "work.js",
    "LICENSE",
];

struct Buddy {
    window: gtk::Window,
    view: WebView,
    senses: Senses,
    /// Where his window is.
    at: (i32, i32),
    /// The screen he lives on.
    home: Rect,
    size: (i32, i32),
    /// How much of his window takes the mouse, from the top. None: not told yet.
    solid: Option<i32>,
    /// Behind a game or a film.
    away: bool,
}

thread_local! {
    static BUDDY: RefCell<Option<Buddy>> = const { RefCell::new(None) };
}

fn with<T>(does: impl FnOnce(&mut Buddy) -> T) -> Option<T> {
    BUDDY.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(does)))
}

fn socket() -> PathBuf {
    senses::runtime().join("lwkbuddy.sock")
}

fn main() {
    let word = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if word.starts_with("hook") {
        return work::hook(word == "hook ask");
    }
    if hello::is(&word) {
        return hello::run(&word);
    }
    if word == "mcp" {
        return reach::mcp();
    }
    if let Some(file) = word.strip_prefix("hears ") {
        return ears::hears(file);
    }
    if let Some((file, text)) = word.strip_prefix("says ").and_then(|w| w.split_once(' ')) {
        return mouth::says(text, file);
    }
    // He is here already: tell him, and leave.
    if let Ok(mut there) = UnixStream::connect(socket()) {
        let _ = there.write_all(word.as_bytes());
        return;
    }
    if word == "quit" {
        return;
    }
    // Nobody wakes him by handing him a file.
    if word.starts_with("take ") {
        std::process::exit(3);
    }
    let _ = std::fs::remove_file(socket());
    let door = UnixListener::bind(socket());
    if let Err(e) = gtk::init() {
        eprintln!("lwkbuddy: no desktop: {e}");
        std::process::exit(1);
    }
    let (window, view) = build();
    let buddy =
        Buddy { window, view, senses: Senses::new(), at: (i32::MIN, 0), home: Rect::default(), size: (0, 0), solid: None, away: false };
    BUDDY.with(|b| *b.borrow_mut() = Some(buddy));
    with(|b| b.view.load_uri("lwk://buddy/index.html"));

    match door {
        Ok(door) => drop(thread::spawn(move || {
            for mut visit in door.incoming().flatten() {
                let mut word = String::new();
                let _ = visit.set_read_timeout(Some(Duration::from_secs(1)));
                let _ = Read::by_ref(&mut visit).take(4200).read_to_string(&mut word);
                glib::idle_add_once(move || hear(&word));
            }
        })),
        Err(e) => eprintln!("lwkbuddy: nobody can call me: {e}"),
    }
    work::listen();
    reach::listen();
    work::SEEN.store(true, Ordering::Relaxed);
    glib::timeout_add_local(Duration::from_millis(700), || {
        with(step_aside);
        glib::ControlFlow::Continue
    });
    let _look = follow_look();
    gtk::main();
    let _ = std::fs::remove_file(socket());
}

/// A word from the shell or from `lwkbuddy <word>`.
fn hear(word: &str) {
    match word {
        "" => tell("menu", &json!("call")),
        // Somebody started him twice.
        "start" => {}
        "quit" => goodnight(),
        // The keys to talk to him. Pressed again, he has heard enough.
        "listen" => {
            // Whoever wants to talk to him wants him to listen, not to go on.
            if reach::busy() {
                reach::grabbed();
            }
            ears::open(true, false)
        }
        "dictate" => ears::open(true, true),
        // You answered in the notch: "card yes mine-3".
        word if word.starts_with("card ") => {
            let (how, id) = word[5..].split_once(' ').unwrap_or_default();
            tell("card", &json!({ "how": how, "id": id }));
        }
        // Another app hands him a file, as if you had dropped it on him.
        word if word.starts_with("take /") => tell("drag-drop", &json!({ "paths": [&word[5..]] })),
        // You read on in the guide, which is a program of its own.
        word if word.starts_with("seen ") => tell("seen", &json!(word[5..].split(',').collect::<Vec<_>>())),
        word => tell("menu", &json!(word)),
    }
}

/// Quits after a moment to say goodnight, but he never holds anybody up.
fn goodnight() {
    tell("menu", &json!("quit"));
    glib::timeout_add_local_once(Duration::from_millis(1700), gtk::main_quit);
}

fn build() -> (gtk::Window, WebView) {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.init_layer_shell();
    window.set_namespace("lwk-buddy");
    window.set_layer(Layer::Top);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    // Over the dock and the menu bar as well.
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_app_paintable(true);
    if let Some(visual) = WidgetExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    // His screen is gone. The shell wakes him on another one.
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
        match serde_json::from_str::<Value>(&said) {
            Ok(v) => call(v["id"].as_u64().unwrap_or(0), v["name"].as_str().unwrap_or(""), &v["args"]),
            Err(e) => eprintln!("lwkbuddy: strange words: {e}"),
        }
    });
    manager.register_script_message_handler("lwk");
    let settings = webkit2gtk::Settings::new();
    settings.set_enable_write_console_messages_to_stdout(std::env::var_os("LWK_TALK").is_some());
    let view = WebView::builder().web_context(&context).user_content_manager(&manager).settings(&settings).build();
    view.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));
    hands::take_drops(&view);
    window.add(&view);
    (window, view)
}

/// Hands out his page. There is nothing else to get here.
fn serve(request: &URISchemeRequest) {
    let path = request.path().unwrap_or_default();
    let name = path.trim_start_matches('/');
    match PAGE.iter().find(|p| p.0 == name) {
        Some((name, bytes)) => {
            let kind = match name.rsplit_once('.').map(|n| n.1) {
                Some("html") => "text/html",
                Some("css") => "text/css",
                Some("js") => "text/javascript",
                _ => "text/plain",
            };
            let bytes = worn(name, bytes);
            let stream = gio::MemoryInputStream::from_bytes(&bytes);
            request.finish(&stream, bytes.len() as i64, Some(kind));
        }
        None => request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, "not here")),
    }
}

/// His menu and his bubble are in the color that was picked. He himself stays as he is.
fn worn(name: &str, bytes: &'static [u8]) -> glib::Bytes {
    let accent = tint::chosen().filter(|_| ["menu.css", "index.html", "hello.css"].contains(&name));
    match (accent, std::str::from_utf8(bytes)) {
        (Some(accent), Ok(text)) => glib::Bytes::from_owned(tint::dress(text, accent).into_bytes()),
        _ => glib::Bytes::from_static(bytes),
    }
}

/// Another color was picked: he changes without going away for it.
fn follow_look() -> Option<gio::FileMonitor> {
    let dir = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    let dir = dir.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let watch = gio::File::for_path(dir.join("lwkos/settings.json"))
        .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        .ok()?;
    let worn_now = std::cell::Cell::new(tint::chosen());
    watch.connect_changed(move |_, _, _, _| {
        let now = tint::chosen();
        if worn_now.replace(now) == now {
            return;
        }
        let Some((name, page)) = PAGE.iter().find(|p| p.0 == "index.html") else { return };
        let page = worn(name, page);
        let style = String::from_utf8_lossy(&page);
        let style = style.split_once("<style>").and_then(|s| s.1.split_once("</style>")).map_or("", |s| s.0);
        let name = now.map_or_else(|| "moon".into(), tint::hex);
        run(&format!(
            "{{ const s = document.querySelector('style'); if (s) s.textContent = {}; for (const l of document.querySelectorAll('link[rel=stylesheet]')) l.href = l.href.split('?')[0] + '?{name}'; }}",
            safe(&json!(style))
        ));
    });
    Some(watch)
}

fn run(script: &str) {
    let view = with(|b| b.view.clone());
    if let Some(view) = view {
        view.evaluate_javascript(script, None, None, gio::Cancellable::NONE, |_| {});
    }
}

/// JSON is also a value in JavaScript, except that these two end a line there.
fn safe(value: &Value) -> String {
    value.to_string().replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

pub fn tell(name: &str, payload: &Value) {
    run(&format!("window.lwk?.tell({},{})", json!(name), safe(payload)));
}

/// The same from any thread.
pub fn tell_later(name: &'static str, payload: Value) {
    glib::idle_add_once(move || tell(name, &payload));
}

fn answer(id: u64, result: &Result<Value, String>) {
    let (good, value) = match result {
        Ok(v) => (true, safe(v)),
        Err(e) => (false, safe(&json!(e))),
    };
    run(&format!("window.lwk.answer({id},{good},{value})"));
}

fn call(id: u64, name: &str, args: &Value) {
    let number = |name: &str| args[name].as_f64().unwrap_or(0.0) as i32;
    let solid = args["solid"].as_bool().unwrap_or(false);
    let ride = args["ride"].as_i64().map(|r| r as i32);
    match name {
        "frame" => {
            let seen = with(|b| {
                b.place(number("x"), number("y"));
                b.touch(solid);
                b.look(ride)
            });
            answer(id, &Ok(seen.unwrap_or_default()));
        }
        "rest" => {
            with(|b| b.touch(solid));
            wait(id, ride, u64::from(number("min").max(0).unsigned_abs()), u64::from(number("max").max(0).unsigned_abs()));
        }
        "world" => {
            let world = with(|b| b.world());
            answer(id, &Ok(world.unwrap_or_default()));
        }
        "resize" => {
            with(|b| {
                b.size(number("w"), number("h"));
                b.place(number("x"), number("y"));
            });
            answer(id, &Ok(Value::Null));
        }
        "ready" => {
            let window = with(|b| b.window.clone());
            if let Some(window) = window {
                window.show_all();
            }
            answer(id, &Ok(Value::Null));
        }
        "take_focus" => {
            let on = args["on"].as_bool().unwrap_or(false);
            let round = ROUND.fetch_add(1, Ordering::Relaxed) + 1;
            thread::spawn(move || {
                // The window you were in gets the keyboard back afterwards.
                if on {
                    reach::remember();
                }
                let done = move || answer(id, &Ok(Value::Null));
                if on {
                    glib::idle_add_once(move || keyboard(true, round, done));
                    return;
                }
                glib::idle_add_once(move || keyboard(false, round, || {}));
                // Whoever goes on to something else waits until your window has it back. On another
                // desktop, this would bring you home in the middle of his work.
                reach::give_back(|| ROUND.load(Ordering::Relaxed) == round);
                glib::idle_add_once(done);
            });
        }
        "goodnight" => {
            goodnight();
            answer(id, &Ok(Value::Null));
        }
        _ => {
            // Everything else may take a while.
            let (name, args) = (name.to_string(), args.clone());
            thread::spawn(move || {
                let result = pc::call(&name, &args);
                glib::idle_add_once(move || answer(id, &result));
            });
        }
    }
}

/// While he sits still: answers as soon as there is something to react to, or
/// after `max` milliseconds. The mouse only counts after `min`.
fn wait(id: u64, ride: Option<i32>, min: u64, max: u64) {
    let (start, first) = (Instant::now(), with(|b| b.look(ride)).unwrap_or_default());
    // The less is going on, the less often he looks.
    glib::timeout_add_local(Duration::from_millis((min / 3).clamp(15, 60)), move || {
        let spent = start.elapsed().as_millis() as u64;
        let Some((now, away)) = with(|b| (b.look(ride), b.away)) else { return glib::ControlFlow::Continue };
        // Behind a film there is nothing to do at all.
        if away && spent < 1000 {
            return glib::ControlFlow::Continue;
        }
        let far = |name: &str| (now[name].as_i64().unwrap_or(0) - first[name].as_i64().unwrap_or(0)).abs();
        let moved = far("cx") + far("cy") > 2;
        if spent >= max.min(1000) || now["down"] != first["down"] || now["ride"] != first["ride"] || (moved && spent >= min) {
            answer(id, &Ok(now));
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

/// How much of a window takes the mouse. The last lines of the screen call the dock, also where he stands on them.
fn above_edge(top: i32, high: i32, screen: i32) -> i32 {
    if screen > 0 { high.min(screen - 3 - top).max(0) } else { high }
}

impl Buddy {
    /// The page counts in pixels of the screen, the desktop in larger ones if it is a sharp screen.
    fn scale(&self) -> i32 {
        self.window.scale_factor().max(1)
    }

    fn place(&mut self, x: i32, y: i32) {
        let s = self.scale();
        let to = (x.div_euclid(s) - self.home.x, y.div_euclid(s) - self.home.y);
        if to != self.at {
            self.at = to;
            self.window.set_layer_shell_margin(Edge::Left, to.0);
            self.window.set_layer_shell_margin(Edge::Top, to.1);
            self.tell_body();
        }
    }

    fn tell_body(&self) {
        let body = Rect { x: self.home.x + self.at.0, y: self.home.y + self.at.1, w: self.size.0, h: self.size.1 };
        *BODY.lock().unwrap_or_else(PoisonError::into_inner) = body;
    }

    fn size(&mut self, w: i32, h: i32) {
        let s = self.scale();
        let to = ((w / s).max(1), (h / s).max(1));
        if to != self.size {
            self.size = to;
            self.view.set_size_request(to.0, to.1);
            self.window.resize(to.0, to.1);
            // The new window begins with a new shape.
            self.solid = None;
            self.tell_body();
        }
    }

    /// Clicks pass straight through everywhere except on him.
    fn touch(&mut self, solid: bool) {
        let high = if solid { above_edge(self.at.1, self.size.1, self.home.h) } else { 0 };
        if self.solid == Some(high) {
            return;
        }
        let shape = if high > 0 {
            cairo::Region::create_rectangle(&cairo::RectangleInt::new(0, 0, self.size.0, high))
        } else {
            cairo::Region::create()
        };
        self.window.input_shape_combine_region(Some(&shape));
        // Without a window on the screen it was not heard.
        if self.window.is_mapped() {
            self.solid = Some(high);
        }
    }

    fn look(&mut self, ride: Option<i32>) -> Value {
        let s = self.scale();
        let felt = self.senses.feel();
        let on = match ride {
            Some(DOCK) => senses::desk().dock,
            Some(id) => felt.windows.iter().find(|w| w.id == id).map(|w| w.rect),
            None => None,
        };
        json!({ "cx": felt.x * s, "cy": felt.y * s, "down": felt.down, "ride": on.map(|r| r.times(s)) })
    }

    fn world(&mut self) -> Value {
        let (s, desk) = (self.scale(), senses::desk());
        let screen = desk.screen.unwrap_or_else(|| self.screen());
        self.move_in(screen);
        let work = Rect { y: screen.y + desk.top, h: screen.h - desk.top, ..screen };
        let felt = self.senses.feel().clone();
        let mut windows: Vec<Value> = Vec::new();
        let mut add = |id: i32, r: Rect| {
            let r = r.times(s);
            windows.push(json!({ "id": id, "x": r.x, "y": r.y, "w": r.w, "h": r.h }));
        };
        // Nothing lies over the dock.
        desk.dock.into_iter().for_each(|r| add(DOCK, r));
        felt.windows.iter().for_each(|w| add(w.id, w.rect));
        json!({
            "monitors": [{ "full": screen.times(s), "work": work.times(s) }],
            "windows": windows,
            "idle_ms": self.senses.moved.elapsed().as_millis().min(u128::from(u32::MAX)) as u64,
            "notch": desk.notch.map(|r| r.times(s)),
            "dock": desk.dock.map(|r| r.times(s)),
        })
    }

    /// The desktop may move to another screen.
    fn move_in(&mut self, screen: Rect) {
        if screen == self.home {
            return;
        }
        self.home = screen;
        self.at = (i32::MIN, 0);
        let Some(display) = gdk::Display::default() else { return };
        let here = |m: &gdk::Monitor| (m.geometry().x(), m.geometry().y()) == (screen.x, screen.y);
        if let Some(monitor) = (0..display.n_monitors()).filter_map(|i| display.monitor(i)).find(here) {
            self.window.set_monitor(&monitor);
        }
    }

    /// Until the shell has told.
    fn screen(&self) -> Rect {
        let display = gdk::Display::default();
        let at = display.and_then(|d| d.primary_monitor().or_else(|| d.monitor(0))).map(|m| m.geometry());
        at.map_or(Rect { x: 0, y: 0, w: 1366, h: 768 }, |g| Rect { x: g.x(), y: g.y(), w: g.width(), h: g.height() })
    }
}

/// Out of a picture of the screen.
fn fade(on: bool) {
    with(|b| b.view.set_opacity(if on || b.away { 0.0 } else { 1.0 }));
}

/// Where he is, in the pixels of the desktop.
static BODY: Mutex<Rect> = Mutex::new(Rect { x: 0, y: 0, w: 0, h: 0 });

pub fn body() -> Rect {
    *BODY.lock().unwrap_or_else(PoisonError::into_inner)
}

thread_local! {
    static EDGE: RefCell<Option<gtk::Window>> = const { RefCell::new(None) };
}

/// Counts who wanted the keyboard last. An older wish must not undo a newer one.
static ROUND: AtomicU64 = AtomicU64::new(0);
/// He has asked the desktop for the keyboard. That does not mean he still has it.
static ASKED: AtomicBool = AtomicBool::new(false);

/// Takes the keyboard, or lets it go.
fn keyboard(on: bool, round: u64, done: impl FnOnce() + 'static) {
    let mode = |m| with(|b| b.window.set_keyboard_mode(m));
    if !on {
        ASKED.store(false, Ordering::Relaxed);
        mode(KeyboardMode::None);
        return done();
    }
    // A window that opened meanwhile has taken it, and asking for the same thing twice
    // changes nothing. So he lets go first.
    let lost = ASKED.swap(true, Ordering::Relaxed) && !with(|b| b.window.is_active()).unwrap_or(false);
    if !lost {
        mode(KeyboardMode::Exclusive);
        return done();
    }
    mode(KeyboardMode::None);
    glib::timeout_add_local_once(Duration::from_millis(80), move || {
        if ROUND.load(Ordering::Relaxed) == round {
            with(|b| b.window.set_keyboard_mode(KeyboardMode::Exclusive));
        }
        done();
    });
}

/// Something wants to be done on the thread that owns the windows.
pub fn edge_later(on: bool) {
    glib::idle_add_once(move || edge(on));
}

/// The edge of the screen glows while he uses it. He also lets go of the keyboard,
/// or what he types would end up in his own text box.
fn edge(on: bool) {
    if !on {
        if let Some(window) = EDGE.with(|e| e.borrow_mut().take()) {
            window.close();
        }
        return;
    }
    ASKED.store(false, Ordering::Relaxed);
    with(|b| b.window.set_keyboard_mode(KeyboardMode::None));
    if EDGE.with(|e| e.borrow().is_some()) {
        return;
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.init_layer_shell();
    window.set_namespace("lwk-working");
    window.set_layer(Layer::Overlay);
    for side in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(side, true);
    }
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_app_paintable(true);
    if let Some(visual) = WidgetExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    window.connect_draw(|w, cr| {
        let (wide, high) = (f64::from(w.allocated_width()), f64::from(w.allocated_height()));
        cr.set_operator(cairo::Operator::Source);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        let _ = cr.paint();
        for i in 0..14 {
            let away = f64::from(i);
            cr.set_source_rgba(0.914, 0.635, 0.239, if i < 3 { 0.95 } else { 0.5 * (1.0 - away / 14.0).powi(2) });
            cr.set_line_width(1.0);
            cr.rectangle(away + 0.5, away + 0.5, wide - 2.0 * away - 1.0, high - 2.0 * away - 1.0);
            let _ = cr.stroke();
        }
        glib::Propagation::Stop
    });
    // Every click goes straight through.
    window.input_shape_combine_region(Some(&cairo::Region::create()));
    window.show_all();
    window.input_shape_combine_region(Some(&cairo::Region::create()));
    EDGE.with(|e| *e.borrow_mut() = Some(window));
}

/// Out of the way for a game or a film, and back afterwards.
fn step_aside(b: &mut Buddy) {
    let full = b.senses.feel().full;
    if full != b.away {
        b.away = full;
        work::SEEN.store(!full, Ordering::Relaxed);
        b.view.set_opacity(if full { 0.0 } else { 1.0 });
        b.window.set_layer(if full { Layer::Bottom } else { Layer::Top });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn his_page_is_complete() {
        // Whatever one part asks for has to be with him.
        let has = |name: &str| PAGE.iter().any(|p| p.0 == name);
        for (from, bytes) in PAGE {
            let text = String::from_utf8_lossy(bytes);
            for part in text.split("from './").skip(1) {
                let name = part.split('\'').next().unwrap_or_default();
                assert!(has(name), "{from} needs {name}");
            }
        }
        assert!(has("index.html") && has("host.js"));
    }

    #[test]
    fn the_lower_edge_stays_free() {
        // Standing in the middle, standing on the edge, half below it, and before the screen is known.
        assert_eq!((above_edge(100, 180, 768), above_edge(588, 180, 768)), (180, 177));
        assert_eq!((above_edge(700, 180, 768), above_edge(800, 180, 768), above_edge(588, 180, 0)), (65, 0, 180));
    }

    #[test]
    fn nothing_ends_a_line_early() {
        assert_eq!(safe(&json!("a\u{2028}b\"")), "\"a\\u2028b\\\"\"");
    }
}

//! The dock, the menu bar, the menus and the wallpaper.

mod again;
mod alive;
mod buddy;
mod cards;
mod clips;
mod files;
mod film;
mod notch;
mod phone;
mod pick;
mod rest;
mod ring;
mod stage;
mod walls;

use crate::air::{self, Air, Lock, Net, Radio};
use crate::aloud;
use crate::apps::run as spawn;
use crate::clips::{Clip, keep as keep_clip};
use crate::emoji::{self, Picker};
use crate::files::{self as shelf_files, Held};
use crate::find::{Act, Hit, Used};
use crate::frames::Frames;
use crate::icons::{self, Shelf};
use crate::launcher::leave_tiles;
use crate::launcher::{self, Launcher, Step, icon_on_tile};
use crate::menu::{self, Order, Row, Side, Slide, Wanted};
use crate::motion::{HOP, Placed, Slot, Spring, Wave, hop, row};
use crate::music::{self, Track};
use crate::notch::{Notch, Pop, Tab};
use crate::notices::{Said, Voice};
use crate::pace::Pace;
use crate::pads::Pads;
use crate::paint::{Canvas, Rect, Type};
use crate::projects;
use crate::screens::{self, Way};
use crate::settings::{self, MORE_PAGE, Settings, path};
use crate::shot::{self, Seen};
use crate::signs;
use crate::sounds::{self, Sound};
use crate::stack::{self, Stack};
use crate::status::{self, Network, Status};
use crate::streams::{self, Streams};
use crate::theme::*;
use crate::today::{self, Place, Told, Weather, Wish, Year};
use crate::top::{self, Spot, Top};
use crate::tray;
use crate::wallpaper;
use crate::widgets::Widgets;
use crate::windows::{self, ACTIVE, About, Do, MINIMIZED, Window, click};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer, delegate_registry, delegate_seat,
    delegate_shm,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopHandle, LoopSignal,
            channel::{Event as Sent, Sender, channel},
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use std::error::Error;
use std::io::Read;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, thread};
use tiny_skia::Pixmap;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
    globals::{GlobalList, registry_queue_init},
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};
use wayland_protocols_plasma::{
    blur::client::{org_kde_kwin_blur::OrgKdeKwinBlur, org_kde_kwin_blur_manager::OrgKdeKwinBlurManager},
    plasma_virtual_desktop::client::{
        org_kde_plasma_virtual_desktop::{self, OrgKdePlasmaVirtualDesktop},
        org_kde_plasma_virtual_desktop_management::{self, OrgKdePlasmaVirtualDesktopManagement},
    },
    plasma_window_management::client::{
        org_kde_plasma_window::{self, OrgKdePlasmaWindow},
        org_kde_plasma_window_management::{self, OrgKdePlasmaWindowManagement},
    },
};

const BAR: u32 = 132;
const SLAB: f32 = 58.0;
const BELOW: f32 = 10.0;
/// The room that windows leave for it.
const ROOM: i32 = (SLAB + 2.0 * BELOW) as i32;
/// How far it goes down, with its glow.
const DOWN: f32 = SLAB + BELOW + 34.0;
/// This much beside it still calls it back.
const BESIDE: f32 = 80.0;
/// How much of the lower edge stays free at each end.
const CORNER: f32 = 48.0;
const RADIUS: f32 = 20.0;
const ICON: f32 = 42.0;
const GAP: f32 = 10.0;
const PAD: f32 = 9.0;
/// Around a menu, for its halo.
const EDGE: f32 = 16.0;

const DRIVE: Duration = Duration::from_secs(12);
/// How long a menu stays when the cursor has left it.
const PATIENCE: Duration = Duration::from_secs(1);
/// How long the dock stays after the cursor has left it, over a large window.
/// How long the cursor rests on an icon before the card with its windows opens, and how long the card waits for it.
const REST: Duration = Duration::from_millis(320);
const LETS_GO: Duration = Duration::from_millis(300);
const LINGER: Duration = Duration::from_millis(450);
const LEFT_BUTTON: u32 = 0x110;
const RIGHT_BUTTON: u32 = 0x111;
const MIDDLE_BUTTON: u32 = 0x112;

type Fallible<T> = Result<T, Box<dyn Error>>;

/// What the threads find out.
enum News {
    Shelf(Shelf),
    Status(Status),
    /// A word from `lwk`.
    Word(String),
    Music(Option<Track>),
    Notice(Said),
    Tray(Vec<tray::Item>),
    /// The menu of an app.
    Menu(tray::Menu),
    Air(Air),
    /// How something with the radios went.
    Radio(Result<(), String>),
    /// Whether the microphone is off now.
    Mic(bool),
    /// The screen, for a screenshot, or why there is none.
    Shot(Result<Seen, String>, pick::Ask),
    /// The sound of the apps, and who hears the microphone.
    Streams(Streams),
    /// Who sees through the camera.
    Camera(Option<String>),
    Today(Told),
    /// The screens, and whether somebody just arranged them.
    Screens(Vec<screens::Screen>, bool),
    /// A window goes to the left, and what it looked like.
    Away(String, Option<Pixmap>),
    /// The newest downloads.
    Stack(Vec<Held>),
    /// The city that was typed, if there is one.
    Place(Option<Place>),
    /// The file with the recording and a small picture of it.
    Film(Result<(PathBuf, Option<Pixmap>), String>),
    /// What was read from the screen.
    Read(Result<String, String>),
    /// A small one of what was saved.
    Kept(Result<Pixmap, String>),
    /// Something was copied.
    Clip(Clip),
    /// Files for the shelf in the notch, and whether they were dropped there.
    Files(Vec<Held>, bool),
    Phone(crate::phone::Told),
    /// What to say about its screen, and whether that was all.
    Mirror(Option<String>, bool),
    /// Files that hang over the ring at the cursor.
    Ring(Vec<PathBuf>),
    /// Files that were picked for it.
    ToPhone(Vec<PathBuf>),
    /// A cover from the net, and its address.
    Cover(String, Pixmap),
}

pub fn run(drive: bool) -> Fallible<()> {
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Shell>(&conn)?;
    let qh = queue.handle();
    let mut events: EventLoop<'static, Shell> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), queue).insert(events.handle()).map_err(|e| e.error)?;

    let compositor = CompositorState::bind(&globals, &qh)?;
    let layers = LayerShell::bind(&globals, &qh)?;
    let shm = Shm::bind(&globals, &qh)?;
    let glass: Option<OrgKdeKwinBlurManager> = globals.bind(&qh, 1..=1, ()).ok();
    eprintln!("lwkshell: glass from the window manager: {}", if glass.is_some() { "yes" } else { "no, drawing a plain slab" });
    let _desks: Option<OrgKdePlasmaVirtualDesktopManagement> = globals.bind(&qh, 1..=2, ()).ok();
    let manager: Option<OrgKdePlasmaWindowManagement> = globals.bind(&qh, 13..=16, ()).ok();
    eprintln!("lwkshell: open windows from the window manager: {}", if manager.is_some() { "yes" } else { "no" });

    let back = layers.create_layer_surface(&qh, compositor.create_surface(&qh), Layer::Background, Some("desktop"), None);
    back.set_anchor(Anchor::all());
    back.set_exclusive_zone(-1);
    back.set_keyboard_interactivity(KeyboardInteractivity::None);
    back.commit();

    let bar = layers.create_layer_surface(&qh, compositor.create_surface(&qh), Layer::Top, Some("dock"), None);
    bar.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    bar.set_size(0, BAR);
    bar.set_exclusive_zone(ROOM);
    bar.set_keyboard_interactivity(KeyboardInteractivity::None);
    bar.commit();

    let (news, heard) = channel::<News>();
    events.handle().insert_source(heard, |event, _, shell: &mut Shell| {
        if let Sent::Msg(news) = event {
            shell.hear(news);
        }
    })?;
    let to = news.clone();
    thread::spawn(move || {
        while to.send(News::Status(Status::read())).is_ok() {
            thread::sleep(Duration::from_secs(4));
        }
    });
    thread::spawn(crate::diary::keep);
    let to = news.clone();
    thread::spawn(move || {
        if let Err(e) = listen(&to) {
            eprintln!("lwkshell cannot hear lwk: {e}");
        }
    });

    let to = news.clone();
    thread::spawn(move || {
        if let Err(e) = streams::watch(|streams| to.send(News::Streams(streams)).is_ok()) {
            eprintln!("lwkshell cannot hear what plays: {e}");
        }
    });
    let to = news.clone();
    thread::spawn(move || {
        let mut last = None;
        loop {
            let now = streams::camera();
            if now != last {
                last.clone_from(&now);
                if to.send(News::Camera(now)).is_err() {
                    break;
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
    let to = news.clone();
    thread::spawn(move || {
        if let Err(e) = music::watch(|track| to.send(News::Music(track)).is_ok()) {
            eprintln!("lwkshell cannot hear the players: {e}");
        }
    });
    let to = news.clone();
    let voice = Voice::start(move |said| drop(to.send(News::Notice(said))));
    match &voice {
        Ok(_) => eprintln!("lwkshell: takes notifications"),
        Err(e) => eprintln!("lwkshell cannot take notifications: {e}"),
    }
    let to = news.clone();
    thread::spawn(move || {
        if let Err(e) = tray::watch(|items| to.send(News::Tray(items)).is_ok()) {
            eprintln!("lwkshell cannot take the icons of apps: {e}");
        }
    });
    let (wishes, wished) = mpsc::channel::<Wish>();
    let to = news.clone();
    thread::spawn(move || today::watch(&wished, |told| to.send(News::Today(told)).is_ok()));
    let (wake, woken) = mpsc::channel::<()>();
    let wide = Arc::new(AtomicBool::new(false));
    let (to, list_is_open) = (news.clone(), wide.clone());
    thread::spawn(move || {
        let mut radio = match Radio::new() {
            Ok(radio) => radio,
            Err(e) => return eprintln!("lwkshell cannot reach the radios: {e}"),
        };
        let mut nap = air::Nap::new();
        loop {
            let wide = list_is_open.load(Ordering::Relaxed);
            let air = radio.read(wide);
            let gone = nap.look(&air.things);
            if !gone.is_empty() {
                air::call_back(gone);
            }
            if to.send(News::Air(air)).is_err() {
                break;
            }
            if woken.recv_timeout(Duration::from_secs(if wide { 2 } else { 5 })) == Err(mpsc::RecvTimeoutError::Disconnected) {
                break;
            }
        }
    });

    let pool = SlotPool::new(1920 * 1080 * 4, &shm)?;
    let settings = Settings::load();
    settings.apply();
    settings.apply_power();
    let again = again::Again::new(settings.again);
    let phone = phone::Link::new(&news);
    let mut shell = Shell {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        signal: events.get_signal(),
        handle: events.handle(),
        conn,
        qh: qh.clone(),
        back: Sheet::new(back),
        wall: None,
        alive: alive::Alive::default(),
        tiles: None,
        bar: Sheet::new(bar),
        top: None,
        popup: None,
        pick: None,
        ring: None,
        compositor,
        layers,
        shm,
        pool,
        glass,
        pointer: None,
        keyboard: None,
        modifiers: Modifiers::default(),
        font: Type::load(),
        read_at: changed(),
        settings,
        news,
        shelf: Shelf::default(),
        shelf_at: Instant::now(),
        used: Used::load(),
        windows: Vec::new(),
        stack: Vec::new(),
        front: (String::new(), String::new()),
        status: Status::default(),
        streams: Streams::default(),
        camera: None,
        wishes,
        weather: None,
        year: Year::default(),
        air: Air::default(),
        air_known: false,
        say: None,
        tried: None,
        typed: String::new(),
        wake,
        wide,
        island: None,
        notch: Notch::default(),
        dates: notch::Dates::default(),
        peek: false,
        gliding: false,
        glided: Instant::now(),
        area: Rect::default(),
        waving: false,
        frames: None,
        pads: Pads::default(),
        phone,
        track: None,
        cover: (String::new(), None),
        ears: clips::Ears::new(&globals, &qh),
        reels: film::Reels::new(&globals, &qh),
        rest: rest::Rest::new(&globals, &qh),
        again,
        hands: files::Hands::new(&globals, &qh),
        tray: Vec::new(),
        menu: tray::Menu::default(),
        voice: voice.ok(),
        keys: "",
        launcher: Launcher::default(),
        emoji: None,
        downloads: Stack::default(),
        cards: None,
        stage: stage::Stage::default(),
        buddy: buddy::Buddy::default(),
        main: None,
        walls: Vec::new(),
        way: None,
        cursor: None,
        over: Spring::new(0.0, 22.0, 0.9),
        aside: false,
        above: false,
        rests: None,
        desk: String::new(),
        sunk: Spring::new(0.0, 17.0, 1.0),
        left: Instant::now(),
        slide: 0.0,
        drive: None,
        told: None,
        placed: Vec::new(),
        slab: Rect::default(),
        time: String::new(),
        drawn: Instant::now(),
        hops: None,
        grip: None,
        slid: Instant::now(),
    };
    shell.look_for_apps();
    shell.shelve(false, shelf_files::load);
    shell.fit_top();
    shell.wish();
    shell.fit_phone();
    let on = shell.settings.sounds;
    thread::spawn(move || match sounds::prepare() {
        // Only when the computer was switched on, not after every sign in.
        Ok(first) if first && on => sounds::play(Sound::Hello),
        Ok(_) => {}
        Err(e) => eprintln!("lwkshell has no sounds: {e}"),
    });
    if drive {
        // After the first pictures, which are always slow.
        let start = Timer::from_duration(Duration::from_secs(3));
        events.handle().insert_source(start, |_, _, shell: &mut Shell| {
            shell.start_drive();
            TimeoutAction::Drop
        })?;
    }
    events.handle().insert_source(Timer::immediate(), |_, _, shell: &mut Shell| {
        shell.tick();
        TimeoutAction::ToDuration(Duration::from_secs(1))
    })?;
    events.run(None, &mut shell, |_| {})?;
    Ok(())
}

fn is_terminal(app: &str) -> bool {
    TERMINALS.iter().any(|t| app.to_lowercase().contains(t))
}

/// Words for the keyboard, one after the other. Going from window to window there is a moment without any, which
/// is two words at once: sent side by side, the wrong one could come last, and Command and W did the wrong thing.
fn tell_keys(word: &str) {
    static WORDS: LazyLock<Option<mpsc::Sender<String>>> = LazyLock::new(|| {
        let (to, words) = mpsc::channel::<String>();
        let run = move || {
            while let Ok(mut word) = words.recv() {
                let mut next = None;
                while !word.starts_with("paste") {
                    match words.recv_timeout(Duration::from_millis(25)) {
                        Ok(new) if new.starts_with("paste") => {
                            next = Some(new);
                            break;
                        }
                        Ok(new) => word = new,
                        Err(_) => break,
                    }
                }
                for word in std::iter::once(word).chain(next) {
                    if let Err(e) = send_keys(&word).or_else(|_| send_keys(&word)) {
                        eprintln!("cannot reach the keys: {e}");
                    }
                }
            }
        };
        thread::Builder::new().name("keys".into()).spawn(run).ok().map(|_| to)
    });
    if let Some(to) = &*WORDS {
        let _ = to.send(word.into());
    }
}

/// Comes back when it was done.
fn send_keys(word: &str) -> std::io::Result<()> {
    let mut line = UnixStream::connect("/run/lwk-keys.sock")?;
    line.set_read_timeout(Some(Duration::from_secs(2)))?;
    writeln!(line, "{word}")?;
    line.shutdown(std::net::Shutdown::Write)?;
    // It says nothing, and hangs up at the end.
    let _ = line.read(&mut [0; 8]);
    Ok(())
}

/// Takes single words from `lwk`. Only this user can reach the socket.
fn listen(to: &Sender<News>) -> std::io::Result<()> {
    let path = menu::socket();
    let _ = fs::remove_file(&path);
    for caller in UnixListener::bind(&path)?.incoming().flatten() {
        let mut word = String::new();
        let _ = caller.set_read_timeout(Some(Duration::from_secs(1)));
        if caller.take(20_000).read_to_string(&mut word).is_ok() && to.send(News::Word(word.trim().into())).is_err() {
            break;
        }
    }
    Ok(())
}

/// Where the glass is on a surface.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// Bends at its round edges.
    Slab(Rect),
    /// Only blurs. For the menu bar, which is as wide as the screen.
    Strip(Rect),
}

/// One surface on the screen.
struct Sheet {
    layer: LayerSurface,
    /// The glass on the screen, and where it lies.
    blur: Option<(OrgKdeKwinBlur, Shape)>,
    /// The one before. KWin may still need it until the next picture.
    old: Option<OrgKdeKwinBlur>,
    size: (u32, u32),
    scale: u32,
    /// A picture is on its way to the screen.
    waiting: bool,
    dirty: bool,
    /// Takes the cursor as well: the edge of the screen.
    edge: Option<Rect>,
}

impl Sheet {
    fn new(layer: LayerSurface) -> Self {
        Self { layer, blur: None, old: None, size: (0, 0), scale: 1, waiting: false, dirty: true, edge: None }
    }
    fn is(&self, surface: &wl_surface::WlSurface) -> bool {
        self.layer.wl_surface() == surface
    }
    fn ready(&self) -> bool {
        self.size.0 > 0 && self.size.1 > 0
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        for blur in self.blur.take().map(|b| b.0).into_iter().chain(self.old.take()) {
            blur.release();
        }
    }
}

/// Only one of these is open at a time.
#[derive(Clone, PartialEq)]
enum Kind {
    Launcher,
    Emoji,
    /// The downloads, over their icon in the dock.
    Stack,
    /// One of their pages.
    Switches(usize),
    /// Hangs from the moon in the menu bar.
    Moon,
    /// Hangs from the arrow in the menu bar.
    Center,
    Nets,
    Things,
    /// Hangs from the icon of an app.
    Tray(String),
    /// Asks for the password of a network.
    Key(Net),
    /// Asks for a city or a name.
    Wanted(Wanted),
    /// Stands on an icon in the dock.
    App(String),
    /// The windows of an app, while the cursor is on its icon.
    Peek(String),
    /// Asks before the PC goes down.
    Ask(Act),
}

impl Kind {
    /// Hangs from the right end of the menu bar.
    fn hangs(&self) -> bool {
        matches!(self, Kind::Center | Kind::Nets | Kind::Things | Kind::Key(_))
    }
    /// Stands on the dock.
    fn stands(&self) -> bool {
        !self.hangs() && !matches!(self, Kind::Moon | Kind::Tray(_) | Kind::Wanted(_))
    }
    /// Takes the keyboard.
    fn types(&self) -> bool {
        matches!(self, Kind::Launcher | Kind::Emoji | Kind::Key(_) | Kind::Wanted(_))
    }
}

/// Parts of the names of terminals.
const TERMINALS: [&str; 9] = ["foot", "konsole", "terminal", "kitty", "alacritty", "wezterm", "ghostty", "ptyxis", "xterm"];

struct Popup {
    kind: Kind,
    sheet: Sheet,
    cursor: Option<(f32, f32)>,
    /// The height the window manager was asked for.
    asked: u32,
    /// When it goes away by itself.
    leaves: Option<Instant>,
}

#[derive(Clone, PartialEq)]
enum Item {
    Moon,
    /// An app by its id, or by what its windows call themselves.
    App(String),
    /// The downloads.
    Downloads,
    Clock,
}

struct Drive {
    since: Instant,
    pace: Pace,
}

struct Shell {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    signal: LoopSignal,
    handle: LoopHandle<'static, Shell>,
    conn: Connection,
    qh: QueueHandle<Shell>,
    back: Sheet,
    /// What moves on the wallpaper.
    alive: alive::Alive,
    /// The color and the kind of icons the tiles were drawn with.
    tiles: Option<(String, settings::Icons)>,
    /// What the wallpaper on the screen was made from.
    wall: Option<(u32, u32, String, bool)>,
    bar: Sheet,
    top: Option<(Sheet, Top)>,
    popup: Option<Popup>,
    /// Somebody is choosing what a screenshot shows.
    pick: Option<pick::Pick>,
    /// Opens at the cursor while files are dragged with Ctrl.
    ring: Option<ring::Ring>,
    compositor: CompositorState,
    layers: LayerShell,
    shm: Shm,
    pool: SlotPool,
    glass: Option<OrgKdeKwinBlurManager>,
    pointer: Option<ThemedPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    modifiers: Modifiers,
    font: Type,

    settings: Settings,
    read_at: Option<SystemTime>,
    news: Sender<News>,
    shelf: Shelf,
    shelf_at: Instant,
    used: Used,
    windows: Vec<Window>,
    /// Which window lies on top: the last one.
    stack: Vec<String>,
    /// The app in front, and the title of its window.
    front: (String, String),
    status: Status,
    streams: Streams,
    /// The app that sees through the camera.
    camera: Option<String>,
    /// What the page with the weather should know.
    wishes: mpsc::Sender<Wish>,
    weather: Option<Weather>,
    /// The year on GitHub.
    year: Year,
    air: Air,
    /// The radios have been looked at once.
    air_known: bool,
    /// What the radios are doing right now, or what went wrong.
    say: Option<String>,
    /// The network that is being joined with the password from before.
    tried: Option<Net>,
    /// The password so far.
    typed: String,
    /// Makes the radios look again at once.
    wake: mpsc::Sender<()>,
    /// A list of networks or devices is open.
    wide: Arc<AtomicBool>,
    /// The window of the notch.
    island: Option<Sheet>,
    notch: Notch,
    dates: notch::Dates,
    /// It is out although a window is in the way.
    peek: bool,
    gliding: bool,
    glided: Instant,
    /// What its last picture covered.
    area: Rect,
    waving: bool,
    /// Counts while a game fills the screen.
    frames: Option<Frames>,
    pads: Pads,
    phone: phone::Link,
    track: Option<Track>,
    /// The address of the last cover from the net, and what was there.
    cover: (String, Option<Arc<Pixmap>>),
    ears: clips::Ears,
    /// The recording of the screen.
    reels: film::Reels,
    rest: rest::Rest,
    again: again::Again,
    hands: files::Hands,
    /// The apps with an icon in the menu bar.
    tray: Vec<tray::Item>,
    /// The menu of one of them that is open.
    menu: tray::Menu,
    voice: Option<Voice>,
    /// The layout of the keys that was picked last.
    keys: &'static str,
    launcher: Launcher,
    /// Only while its window is open.
    emoji: Option<Picker>,
    downloads: Stack,
    /// The screen with the dock, and the wallpaper on all others.
    main: Option<wl_output::WlOutput>,
    walls: Vec<walls::Wall>,
    /// How they are arranged, if there is more than one.
    way: Option<Way>,
    /// One app in the middle, the others on the left.
    stage: stage::Stage,
    buddy: buddy::Buddy,
    /// The cards on the desktop, and whether they are on the right.
    cards: Option<(Sheet, Widgets, bool)>,
    /// Where the cursor is on the dock.
    cursor: Option<(f32, f32)>,
    over: Spring,
    /// A window wants the place of the dock.
    aside: bool,
    /// It lies over an app that fills the whole screen.
    above: bool,
    /// The icon under the cursor.
    rests: Option<String>,
    /// The desktop that is on the screen.
    desk: String,
    /// 0 is up, 1 is below the edge of the screen.
    sunk: Spring,
    /// When the cursor left the dock.
    left: Instant,
    slide: f32,
    drive: Option<Drive>,
    /// The result of the last test drive.
    told: Option<String>,
    placed: Vec<(Item, Placed)>,
    slab: Rect,
    time: String,
    drawn: Instant,
    /// The app that was just started: its icon hops.
    hops: Option<(String, Instant)>,
    /// The slider that is held.
    grip: Option<Slide>,
    slid: Instant,
}

fn changed() -> Option<SystemTime> {
    fs::metadata(path()).and_then(|m| m.modified()).ok()
}

impl Shell {
    fn hear(&mut self, news: News) {
        match news {
            News::Shelf(shelf) => {
                eprintln!("lwkshell: {} apps, {} icons", shelf.apps.len(), shelf.icons.len());
                self.shelf = shelf;
                self.front_changed();
                self.redraw_all();
            }
            // What was just set by hand is newer than this.
            News::Status(_) if self.grip.is_some() || self.slid.elapsed() < Duration::from_secs(2) => {}
            News::Status(s) => self.hear_status(s),
            News::Word(word) => match word.as_str() {
                "launcher" => self.toggle(Kind::Launcher),
                "switches" => self.toggle(Kind::Switches(0)),
                "drive" if self.drive.is_none() => self.start_drive(),
                "lock" => self.lock(),
                "notch" => self.toggle_notch(),
                "wifi" => self.toggle(Kind::Nets),
                "quit" => {
                    if let Some(key) = self.front_key() {
                        self.order(Order::Close(key));
                    }
                }
                "hide" => {
                    let all: Vec<usize> = self.front_key().iter().flat_map(|k| self.windows_of(k)).map(|w| w.0).collect();
                    all.into_iter().for_each(|i| self.windows[i].handle.set_state(MINIMIZED, MINIMIZED));
                }
                "louder" => self.nudge(Slide::Sound, 0.05),
                "quieter" => self.nudge(Slide::Sound, -0.05),
                "brighter" => self.nudge(Slide::Light, 0.05),
                "darker" => self.nudge(Slide::Light, -0.05),
                "mute" => self.mute(true),
                "mic" => {
                    let to = self.news.clone();
                    thread::spawn(move || status::mute_mic().map(|off| to.send(News::Mic(off))));
                }
                "play" => self.play("PlayPause"),
                "next" => self.play("Next"),
                "previous" => self.play("Previous"),
                "screenshot" => self.shoot(pick::Ask::Nothing, Duration::ZERO),
                "snip" => self.shoot(pick::Ask::Part, Duration::ZERO),
                // The same keys end a recording.
                "capture" | "record" if self.reels.on() => self.stop_film(),
                "capture" => self.shoot(pick::Ask::Buttons, Duration::ZERO),
                "record" => self.shoot(pick::Ask::Film, Duration::ZERO),
                "text" => self.shoot(pick::Ask::Text, Duration::ZERO),
                "emoji" => self.toggle(Kind::Emoji),
                "buddy" => self.call_buddy(),
                "talk" => self.ask_buddy("listen"),
                "translate" => self.ask_buddy("translate"),
                "dictate" => self.ask_buddy("dictate"),
                "read" => drop(thread::spawn(aloud::toggle)),
                "screens" => self.arrange(None),
                "stage" => {
                    self.settings.stage = !self.settings.stage;
                    self.save();
                }
                w if w.starts_with("front ") => {
                    let id = &w[6..];
                    // One window by its own number, or the newest one of an app.
                    let one = self.windows.iter().position(|w| w.uuid == id && w.about.shown());
                    let window = one.or_else(|| self.windows_of(id).last().map(|w| w.0));
                    window.into_iter().for_each(|i| self.windows[i].handle.set_state(ACTIVE | MINIMIZED, ACTIVE));
                }
                "ask" => self.hear_ask(""),
                w if w.starts_with("ask ") => self.hear_ask(&w[4..]),
                w if w.starts_with("mind ") => self.hear_mind(&w[5..]),
                w if w.starts_with("screens ") => self.arrange(Way::parse(&w[8..])),
                "windows" => {
                    if let Err(e) = windows::write(&self.windows) {
                        eprintln!("cannot tell the windows: {e}");
                    }
                }
                "color" => self.shoot(pick::Ask::Color, Duration::ZERO),
                w if w.starts_with("ring ") => self.hear_ring(&w[5..]),
                "phone" => self.hear_phone_word(""),
                w if w.starts_with("phone ") => self.hear_phone_word(&w[6..]),
                other => {
                    if let Some(file) = other.strip_prefix("shelf ").filter(|_| self.settings.files) {
                        let file = file.into();
                        self.notch.show(Tab::Files);
                        self.shelve(false, move || vec![file]);
                    }
                }
            },
            News::Music(track) => {
                self.track = track;
                self.dress_track();
                self.dirty_notch();
            }
            News::Notice(said) => self.hear_notice(said),
            News::Phone(told) => self.hear_phone(told),
            News::Ring(all) => self.hear_ring_files(all),
            News::Mirror(said, over) => self.hear_mirror(said, over),
            News::ToPhone(files) => self.send_files(files),
            News::Tray(items) => {
                self.tray = items;
                let gone = |key: &String| !self.tray.iter().any(|i| i.key() == *key);
                if self.popup.as_ref().is_some_and(|p| matches!(&p.kind, Kind::Tray(key) if gone(key))) {
                    self.close();
                }
                self.dirty_top();
            }
            News::Menu(menu) => {
                let kind = Kind::Tray(menu.key.clone());
                self.menu = menu;
                self.open(kind);
            }
            News::Air(air) => self.hear_air(air),
            News::Radio(result) => {
                self.say = result.err();
                let tried = self.tried.take().filter(|n| n.lock == Lock::Password);
                match (&self.say, self.popup.as_ref().map(|p| p.kind.clone())) {
                    // It worked, so nobody needs the password any more.
                    (None, Some(Kind::Key(_))) => self.open(Kind::Nets),
                    (Some(_), Some(Kind::Key(_))) => self.typed.clear(),
                    // Perhaps it has a new password.
                    (Some(_), Some(Kind::Nets)) => {
                        if let Some(net) = tried {
                            self.open(Kind::Key(net));
                        }
                    }
                    _ => {}
                }
                let _ = self.wake.send(());
                self.dirty_popup();
            }
            News::Streams(streams) => {
                // While a slider is held, the hand knows better.
                if self.grip.is_none() {
                    self.streams = streams;
                    self.dirty_top();
                    self.dirty_popup();
                }
            }
            News::Camera(name) => {
                self.camera = name;
                self.dirty_top();
                self.dirty_popup();
            }
            News::Today(told) => self.hear_today(told),
            News::Away(id, picture) => self.put_away(id, picture),
            News::Screens(all, changed) => self.hear_screens(&all, changed),
            News::Stack(files) => {
                self.downloads.files = Some(files);
                self.dirty_popup();
            }
            News::Place(Some(place)) => {
                self.settings.place = Some(place);
                self.close();
                self.save();
                self.notch.show(Tab::Today);
                self.toggle_notch();
            }
            News::Place(None) => {
                self.say = Some("No such city, or no internet".into());
                self.dirty_popup();
            }
            News::Mic(off) => self.pop(Pop::Mic(off)),
            News::Shot(seen, ask) => self.hear_shot(seen, ask),
            News::Kept(result) => self.shot_done(result),
            News::Film(result) => self.film_done(result),
            News::Read(result) => self.text_done(result),
            News::Clip(clip) => {
                if let (true, Clip::Text(text)) = (self.settings.offer, &clip) {
                    crate::clips::offer(text);
                }
                if self.settings.clipboard {
                    keep_clip(&mut self.notch.clips, clip);
                    self.dirty_notch();
                }
            }
            News::Files(new, dropped) => self.shelved(new, dropped),
            News::Cover(url, cover) => {
                self.cover = (url, Some(Arc::new(cover)));
                self.dress_track();
                self.dirty_notch();
            }
        }
        self.show();
    }

    /// Gives the track its cover, or fetches it if the player only has an address.
    fn dress_track(&mut self) {
        self.dirty_cards();
        let Some(track) = self.track.as_mut().filter(|t| t.art_url.starts_with("https://")) else { return };
        if !self.settings.covers {
            track.art = None;
        } else if self.cover.0 == track.art_url {
            track.art = self.cover.1.clone();
        } else {
            // Asked for once, even if nothing comes back.
            self.cover = (track.art_url.clone(), None);
            let (to, url) = (self.news.clone(), track.art_url.clone());
            thread::spawn(move || music::fetch(&url).map(|cover| to.send(News::Cover(url, cover))));
        }
    }

    fn look_for_apps(&mut self) {
        self.shelf_at = Instant::now();
        // The tiles that lie around may have been drawn in another color.
        let look = (self.settings.accent.clone(), self.settings.icons);
        let again = self.tiles.as_ref() != Some(&look);
        self.tiles = Some(look);
        let to = self.news.clone();
        thread::spawn(move || {
            let shelf = Shelf::read();
            let _ = to.send(News::Shelf(shelf.clone()));
            leave_tiles(&shelf, again);
        });
    }

    /// Another color, or another kind of icons: everything that was drawn is drawn again.
    fn follow_look(&mut self) {
        if self.tiles.as_ref().is_none_or(|(accent, icons)| *accent == self.settings.accent && *icons == self.settings.icons) {
            return;
        }
        crate::theme::pick(&self.settings.accent);
        self.wall = None;
        self.walls.iter_mut().for_each(|w| w.drawn = None);
        self.look_for_apps();
        self.redraw_all();
    }

    /// What a window belongs to: the id of an app, or its own name.
    fn key(&self, about: &About) -> String {
        self.shelf.apps.iter().find(|a| a.owns(&about.app)).map_or_else(|| about.app.clone(), |a| a.id.clone())
    }

    fn name(&self, key: &str) -> String {
        if let Some(app) = self.shelf.apps.iter().find(|a| a.id == key) {
            return app.name.clone();
        }
        // "org.kde.kate" is better known as Kate, and "winword.exe" as Winword.
        let key = key.strip_suffix(".exe").unwrap_or(key);
        let short = key.rsplit('.').next().unwrap_or(key);
        short.chars().take(1).flat_map(char::to_uppercase).chain(short.chars().skip(1)).collect()
    }

    fn windows_of(&self, key: &str) -> Vec<(usize, &About)> {
        self.windows.iter().enumerate().map(|(i, w)| (i, &w.about)).filter(|(_, w)| w.shown() && self.key(w) == key).collect()
    }

    fn items(&self) -> Vec<Item> {
        let mut items = vec![Item::Moon];
        let known = |id: &&String| self.shelf.apps.iter().any(|a| a.id == **id);
        items.extend(self.settings.pinned.iter().filter(known).cloned().map(Item::App));
        for w in self.windows.iter().filter(|w| w.about.shown()) {
            let item = Item::App(self.key(&w.about));
            if !items.contains(&item) {
                items.push(item);
            }
        }
        if self.settings.downloads {
            items.push(Item::Downloads);
        }
        if self.settings.clock {
            items.push(Item::Clock);
        }
        items
    }

    fn front_changed(&mut self) {
        self.fit_keys();
        self.change_stage();
        // The launcher itself takes the keyboard, but it is no app.
        if self.popup.as_ref().is_none_or(|p| !matches!(p.kind, Kind::Launcher | Kind::Emoji)) {
            let front = self.windows.iter().find(|w| w.about.shown() && w.about.active()).map(|w| w.about.clone());
            self.front = front.map_or_else(
                || ("Desktop".into(), String::new()),
                |w| {
                    let name = self.name(&self.key(&w));
                    let title = windows::short(&w.title, &name);
                    (name, title)
                },
            );
        }
        self.fit_peek();
        self.bar.dirty = true;
        self.dirty_top();
    }

    fn dirty_top(&mut self) {
        if let Some((sheet, _)) = &mut self.top {
            sheet.dirty = true;
        }
    }

    /// The app in front, unless it is the desktop.
    fn front_key(&self) -> Option<String> {
        self.windows.iter().find(|w| w.about.shown() && w.about.active()).map(|w| self.key(&w.about))
    }

    fn in_terminal(&self) -> bool {
        self.front_key().is_some_and(|k| is_terminal(&k))
    }

    /// In a terminal, Command and C must not stop the program. In LwkExplorer, Command and Backspace delete the file.
    fn fit_keys(&mut self) {
        let keys = match self.settings.mac_keys {
            false => "windows",
            true if self.in_terminal() => "terminal",
            true if self.front_key().is_some_and(|k| k.contains("lwkexplorer")) => "files",
            true => "mac",
        };
        if keys != self.keys {
            self.keys = keys;
            tell_keys(keys);
        }
    }

    /// Copies something and lets the keyboard paste it into the window in front.
    fn insert(&mut self, text: String) {
        // No window is in front while this one has the keyboard, so it was looked up before.
        let word = match self.emoji.as_ref().and_then(|e| e.into.as_ref()) {
            Some(app) if is_terminal(app) => Some("paste-terminal"),
            app => app.map(|_| "paste"),
        };
        self.close();
        thread::spawn(move || {
            if let Err(e) = Clip::Text(text).copy() {
                return eprintln!("cannot copy it: {e}");
            }
            // The window has to get the keyboard back first.
            thread::sleep(Duration::from_millis(250));
            if let Some(word) = word {
                tell_keys(word);
            }
        });
    }

    fn dirty_popup(&mut self) {
        if let Some(p) = &mut self.popup {
            p.sheet.dirty = true;
        }
    }

    fn tick(&mut self) {
        let time = settings::time(self.settings.twelve, self.settings.seconds);
        if time != self.time {
            self.time = time;
            self.dirty_cards();
            self.bar.dirty = true;
            self.dirty_top();
            self.dirty_notch();
        }
        self.tick_notch();
        self.tick_film();
        self.tick_buddy();
        self.tick_again();
        self.wake_wall();
        // `lwk` may have changed the file.
        let now = changed();
        if now != self.read_at {
            self.read_at = now;
            self.settings = Settings::load();
            self.settings.apply_power();
            self.follow_look();
            self.fit_rest();
            self.dress_track();
            self.fit_top();
            self.wish();
            self.fit_phone();
            self.redraw_all();
        }
        if self.popup.as_ref().is_some_and(|p| p.leaves.is_some_and(|t| t <= Instant::now())) {
            self.close();
        }
        if self.ring.as_ref().is_some_and(|r| r.ends.is_some_and(|t| t <= Instant::now())) {
            self.ring = None;
        }
        self.show();
    }

    fn sheets(&mut self) -> impl Iterator<Item = &mut Sheet> {
        let top = self.top.as_mut().map(|t| &mut t.0);
        let popup = self.popup.as_mut().map(|p| &mut p.sheet);
        let pick = self.pick.as_mut().map(|p| &mut p.sheet);
        let ring = self.ring.as_mut().map(|r| &mut r.sheet);
        let cards = self.cards.as_mut().map(|c| &mut c.0);
        let walls = self.walls.iter_mut().map(|w| &mut w.sheet).chain(self.stage.sheet.as_mut());
        [Some(&mut self.back), Some(&mut self.bar), cards, top, self.island.as_mut(), popup, pick, ring].into_iter().flatten().chain(walls)
    }

    fn redraw_all(&mut self) {
        self.sheets().for_each(|s| s.dirty = true);
    }

    fn save(&mut self) {
        if let Err(e) = self.settings.save() {
            eprintln!("could not save the settings: {e}");
        }
        self.settings.apply();
        self.settings.apply_power();
        self.follow_look();
        self.fit_keys();
        self.fit_rest();
        self.fit_phone();
        self.dress_track();
        self.read_at = changed();
        self.time.clear();
        self.fit_top();
        self.redraw_all();
        self.tick();
    }

    fn start_drive(&mut self) {
        self.close();
        self.told = None;
        self.drive = Some(Drive { since: Instant::now(), pace: Pace::default() });
        self.bar.dirty = true;
        self.show();
    }

    fn end_drive(&mut self) {
        self.slide = 0.0;
        let hertz = self.hertz();
        let Some(report) = self.drive.take().and_then(|d| d.pace.report(hertz.map(|h| 1000.0 / h))) else { return };
        let glass = self.settings.glass.name();
        let text = format!(
            "{:.1} of {:.0} fps   slowest {:.0} ms   late {:.1}%   {glass}",
            report.fps,
            hertz.unwrap_or(0.0),
            report.slow_ms,
            report.late * 100.0
        );
        eprintln!("test drive: {text}");
        self.told = Some(text);
    }

    /// How many pictures a second the screen shows.
    fn hertz(&self) -> Option<f32> {
        let info = self.outputs.outputs().find_map(|o| self.outputs.info(&o))?;
        info.modes.iter().find(|m| m.current).map(|m| m.refresh_rate as f32 / 1000.0).filter(|h| *h > 1.0)
    }

    /// Makes or removes the menu bar.
    fn fit_top(&mut self) {
        if !self.settings.top_bar {
            self.top = None;
        } else if self.top.is_none() {
            let surface = self.compositor.create_surface(&self.qh);
            let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Top, Some("dock"), self.main.as_ref());
            layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
            layer.set_size(0, top::HEIGHT as u32);
            // The notch has to be made after it.
            self.island = None;
            layer.set_exclusive_zone(top::HEIGHT as i32);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();
            self.top = Some((Sheet::new(layer), Top::default()));
        }
        self.fit_notch();
        self.fit_stage();
        self.fit_cards();
    }

    fn rows(&self, kind: &Kind) -> Vec<Row> {
        match kind {
            Kind::Launcher | Kind::Emoji | Kind::Stack => Vec::new(),
            Kind::Switches(page) => menu::switches(&self.settings, *page),
            Kind::Moon => menu::moon(),
            Kind::Center => menu::center(&self.status, &self.air, &self.settings, &self.streams, self.camera.as_deref(), self.way),
            Kind::Nets => menu::nets(&self.air, self.say.as_deref()),
            Kind::Things => menu::things(&self.air, self.say.as_deref()),
            Kind::Key(net) => menu::key(net, &self.typed, self.say.as_deref()),
            Kind::Wanted(what) => menu::wanted(*what, &self.typed, self.say.as_deref()),
            Kind::App(key) => {
                let windows = self.windows_of(key).len();
                let installed = self.shelf.apps.iter().any(|a| a.id == *key);
                menu::app(key, &self.name(key), windows, installed, self.settings.pinned.contains(key))
            }
            Kind::Peek(key) => {
                let name = self.name(key);
                let known = |(i, w): &(usize, &About)| (self.windows[*i].uuid.clone(), windows::short(&w.title, &name), w.active());
                menu::peek(key, &name, &self.windows_of(key).iter().map(known).collect::<Vec<_>>())
            }
            Kind::Tray(_) => menu::tray(&self.menu),
            Kind::Ask(act) => menu::ask(*act),
        }
    }

    /// The size of the glass.
    fn measure(&self, kind: &Kind) -> (f32, f32) {
        match kind {
            Kind::Launcher => (launcher::WIDTH, launcher::HEIGHT),
            Kind::Emoji => (emoji::WIDTH, emoji::HEIGHT),
            Kind::Stack => (stack::WIDTH, stack::HEIGHT),
            Kind::Peek(_) => (menu::PEEK, menu::height(&self.rows(kind))),
            kind => (menu::width(matches!(kind, Kind::Switches(_)) || kind.hangs()), menu::height(&self.rows(kind))),
        }
    }

    fn toggle(&mut self, kind: Kind) {
        if self.popup.as_ref().is_some_and(|p| p.kind == kind) { self.close() } else { self.open(kind) }
    }

    fn open(&mut self, kind: Kind) {
        self.close();
        if kind == Kind::Emoji {
            self.emoji = Some(Picker::open(self.front_key(), &self.font));
        }
        if kind == Kind::Stack {
            self.look_at_downloads();
        }
        let (w, h) = self.measure(&kind);
        let (w, h) = ((w + 2.0 * EDGE) as u32, (h + 2.0 * EDGE) as u32);
        let screen = self.bar.size.0 as f32;
        // Menus at the top hang from the menu bar, all others stand on the dock.
        let (anchor, left) = match &kind {
            Kind::Moon => (Anchor::TOP | Anchor::LEFT, -6.0),
            kind if kind.hangs() => {
                let x = self.top.as_ref().and_then(|t| t.1.find(Spot::Center)).map_or(screen, |r| r.cx());
                (Anchor::TOP | Anchor::LEFT, (x - w as f32 / 2.0).min(screen - w as f32 + 6.0))
            }
            Kind::Tray(key) => {
                let spot = self.tray.iter().position(|i| i.key() == *key).map(Spot::Tray);
                let x = spot.and_then(|s| self.top.as_ref()?.1.find(s)).map_or(screen, |r| r.cx());
                (Anchor::TOP | Anchor::LEFT, (x - w as f32 / 2.0).min(screen - w as f32 + 6.0))
            }
            Kind::App(key) | Kind::Peek(key) => {
                let at = self.placed.iter().find(|(i, _)| matches!(i, Item::App(k) if k == key)).map(|(_, p)| p.x + p.w / 2.0);
                (Anchor::BOTTOM | Anchor::LEFT, at.map_or(0.0, |x| x - w as f32 / 2.0).min(screen - w as f32).max(0.0))
            }
            Kind::Wanted(_) => (Anchor::TOP, 0.0),
            Kind::Stack => {
                let at = self.placed.iter().find(|(i, _)| *i == Item::Downloads).map(|(_, p)| p.x + p.w / 2.0);
                let left = at.map_or(0.0, |x| x - w as f32 / 2.0).min(screen - w as f32).max(0.0);
                (Anchor::BOTTOM | Anchor::LEFT, left)
            }
            _ => (Anchor::BOTTOM, 0.0),
        };
        let surface = self.compositor.create_surface(&self.qh);
        // Under an app in full screen nobody would see it.
        let level = if self.full_front() { Layer::Overlay } else { Layer::Top };
        let layer = self.layers.create_layer_surface(&self.qh, surface, level, Some("lwk-panel"), self.main.as_ref());
        layer.set_anchor(anchor);
        layer.set_size(w, h);
        // Where windows have the place of the dock, a menu has to leave room for it by itself.
        let low = if self.aside && kind.stands() { ROOM } else { 0 };
        // The card belongs to the icon, so it is closer to it.
        let low = if matches!(kind, Kind::Peek(_)) { low - 8 } else { low };
        layer.set_margin(if anchor.contains(Anchor::TOP) { -8 } else { 0 }, 0, low, left as i32);
        let keys = if kind.types() { KeyboardInteractivity::Exclusive } else { KeyboardInteractivity::None };
        layer.set_keyboard_interactivity(keys);
        layer.commit();
        if kind == Kind::Launcher {
            self.launcher = Launcher::default();
            // Something may have been installed since.
            if self.shelf_at.elapsed() > Duration::from_secs(5) {
                self.look_for_apps();
            }
        }
        if matches!(kind, Kind::Wanted(_)) {
            self.say = None;
        }
        if kind.hangs() {
            let list = matches!(kind, Kind::Nets | Kind::Things);
            if !matches!(kind, Kind::Key(_)) || self.say.as_deref().is_some_and(|s| !s.starts_with("Could not")) {
                self.say = None;
            }
            self.typed.clear();
            self.wide.store(list, Ordering::Relaxed);
            let _ = self.wake.send(());
        }
        self.popup = Some(Popup { kind, sheet: Sheet::new(layer), cursor: None, asked: h, leaves: None });
        self.dirty_top();
    }

    fn close(&mut self) {
        if self.popup.take().is_some() {
            self.left = Instant::now();
            self.bar.dirty = true;
        }
        self.emoji = None;
        self.wide.store(false, Ordering::Relaxed);
        self.typed.clear();
        self.grip = None;
        self.front_changed();
    }

    /// An app that fills the whole screen is in front.
    fn full_front(&self) -> bool {
        let others = || self.windows.iter().any(|w| w.about.shown() && w.about.active() && !w.about.full(&self.desk));
        self.windows.iter().any(|w| w.about.full(&self.desk)) && !others()
    }

    /// The card follows the cursor from icon to icon, and its windows come and go.
    fn fit_peek(&mut self) {
        let Some(Kind::Peek(key)) = self.popup.as_ref().map(|p| p.kind.clone()) else { return };
        if self.windows_of(&key).is_empty() {
            self.close();
        } else {
            self.dirty_popup();
        }
    }

    /// The cursor is on the dock, or has left it.
    fn rest_on(&mut self, at: Option<(f32, f32)>) {
        let under = at.filter(|(x, y)| self.slab.grow(6.0).has(*x, *y)).and_then(|(x, _)| {
            let item = self.placed.iter().find(|(_, p)| x >= p.x && x < p.x + p.w);
            item.and_then(|(i, _)| if let Item::App(key) = i { Some(key.clone()) } else { None })
        });
        if under == self.rests {
            return;
        }
        self.rests.clone_from(&under);
        let open = matches!(self.popup.as_ref().map(|p| &p.kind), Some(Kind::Peek(_)));
        let shows = under.filter(|key| self.settings.peek && !self.windows_of(key).is_empty());
        match shows {
            // From one icon to the next it does not wait again.
            Some(key) if open => self.open(Kind::Peek(key)),
            Some(key) if self.popup.is_none() => {
                let _ = self.handle.insert_source(Timer::from_duration(REST), move |_, _, shell: &mut Shell| {
                    if shell.rests.as_ref() == Some(&key)
                        && shell.popup.is_none()
                        && shell.drive.is_none()
                        && !shell.windows_of(&key).is_empty()
                    {
                        shell.open(Kind::Peek(key.clone()));
                        shell.show();
                    }
                    TimeoutAction::Drop
                });
            }
            None if open && at.is_some() => self.close(),
            _ => {}
        }
    }

    /// The card goes a moment after the cursor, unless that has come back.
    fn let_peek_go(&mut self) {
        let _ = self.handle.insert_source(Timer::from_duration(LETS_GO), |_, _, shell: &mut Shell| {
            let gone =
                shell.popup.as_ref().is_some_and(|p| matches!(p.kind, Kind::Peek(_)) && p.leaves.is_some_and(|t| t <= Instant::now()));
            if gone {
                shell.close();
                shell.show();
            }
            TimeoutAction::Drop
        });
    }

    fn start(&mut self, id: &str) {
        if let Some(app) = self.shelf.apps.iter().find(|a| a.id == id) {
            if app.start() {
                self.used.count(id);
                self.hops = Some((id.into(), Instant::now()));
                self.bar.dirty = true;
            }
        }
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::Switches => self.open(Kind::Switches(0)),
            Act::Settings => {
                self.close();
                spawn(&mut Command::new("lwksettings"));
            }
            Act::Wallpaper => self.next_wallpaper(),
            Act::TestDrive => self.start_drive(),
            Act::Shot => {
                self.close();
                // The menu has to be gone from the screen.
                self.shoot(pick::Ask::Buttons, Duration::from_millis(350));
            }
            Act::Emoji => self.open(Kind::Emoji),
            Act::Record | Act::Text => {
                self.close();
                let ask = if act == Act::Record { pick::Ask::Film } else { pick::Ask::Text };
                self.shoot(ask, Duration::from_millis(350));
            }
            Act::Color => {
                self.close();
                self.shoot(pick::Ask::Color, Duration::from_millis(350));
            }
            Act::Lock => self.lock(),
            Act::Sleep => {
                self.close();
                spawn(Command::new("systemctl").arg("suspend"));
            }
            // These ask first.
            Act::Restart | Act::Off => self.open(Kind::Ask(act)),
        }
    }

    fn next_wallpaper(&mut self) {
        let mut names: Vec<String> = icons::wallpapers().iter().filter_map(|p| p.to_str().map(String::from)).collect();
        names.push("eclipse".into());
        let at = names.iter().position(|n| *n == self.settings.wallpaper).unwrap_or(0);
        self.settings.wallpaper = names[(at + 1) % names.len()].clone();
        self.save();
    }

    fn order(&mut self, order: Order) {
        match order {
            Order::Act(act) => self.act(act),
            Order::Launcher => self.open(Kind::Launcher),
            Order::Cancel => self.close(),
            Order::Leave(act) => {
                self.close();
                self.remember();
                spawn(Command::new("systemctl").arg(if act == Act::Off { "poweroff" } else { "reboot" }));
            }
            Order::New(id) => {
                self.close();
                self.start(&id);
            }
            Order::Pin(id) => {
                self.close();
                let before = self.settings.pinned.len();
                self.settings.pinned.retain(|p| *p != id);
                if self.settings.pinned.len() == before {
                    self.settings.pinned.push(id);
                }
                self.save();
            }
            Order::Join(net) if net.on => self.radio(format!("Leaving {}", net.name), air::leave),
            Order::Join(net) => match net.lock {
                Lock::Work => {
                    self.say = Some("Networks with a user name do not work yet".into());
                    self.dirty_popup();
                }
                Lock::Password if !net.known => self.open(Kind::Key(net)),
                lock => {
                    self.tried = Some(net.clone());
                    self.radio(format!("Connecting to {}", net.name), move || air::join(&net.name, lock, None));
                }
            },
            Order::Save => {
                let Some(Kind::Wanted(what)) = self.popup.as_ref().map(|p| p.kind.clone()) else { return };
                let typed = self.typed.trim().to_string();
                match what {
                    Wanted::City if typed.is_empty() => self.settings.place = None,
                    Wanted::City => {
                        self.say = Some("Looking for it".into());
                        let to = self.news.clone();
                        thread::spawn(move || to.send(News::Place(today::find(&typed))));
                        return self.dirty_popup();
                    }
                    Wanted::Github if typed.is_empty() || today::is_name(&typed) => self.settings.github = typed,
                    Wanted::Github => {
                        self.say = Some("GitHub knows no such names".into());
                        return self.dirty_popup();
                    }
                }
                self.close();
                self.save();
                self.notch.show(Tab::Today);
                self.toggle_notch();
            }
            Order::Send => {
                let Some(Kind::Key(net)) = self.popup.as_ref().map(|p| p.kind.clone()) else { return };
                if self.typed.chars().count() < 5 {
                    self.say = Some("The password is too short".into());
                    return self.dirty_popup();
                }
                let typed = std::mem::take(&mut self.typed);
                self.radio(format!("Connecting to {}", net.name), move || air::join(&net.name, net.lock, Some(&typed)));
            }
            Order::Choose(choice) => {
                let Some(item) = self.tray.iter().find(|i| i.key() == self.menu.key).cloned() else { return self.close() };
                if !choice.deeper {
                    self.close();
                }
                let to = self.news.clone();
                thread::spawn(move || {
                    if choice.deeper {
                        tray::deeper(&item, choice.id, &choice.label).map(|menu| to.send(News::Menu(menu)));
                    } else {
                        tray::choose(&item, choice.id);
                    }
                });
            }
            Order::Link(thing) => {
                let say = format!("{} {}", if thing.on { "Leaving" } else { "Connecting to" }, thing.name);
                self.radio(say, move || air::link(&thing));
            }
            Order::Bring(id) => {
                self.close();
                if let Some(w) = self.windows.iter().find(|w| w.uuid == id) {
                    w.handle.set_state(ACTIVE | MINIMIZED, ACTIVE);
                }
            }
            // The card stays: there may be more to close.
            Order::Shut(id) => {
                if let Some(w) = self.windows.iter().find(|w| w.uuid == id) {
                    w.handle.close();
                }
            }
            Order::Close(key) => {
                let all: Vec<usize> = self.windows_of(&key).iter().map(|w| w.0).collect();
                all.into_iter().for_each(|i| self.windows[i].handle.close());
                self.close();
            }
        }
    }

    fn open_hit(&mut self, hit: Option<Hit>) {
        match hit {
            Some(Hit::App(i)) => {
                let id = self.shelf.apps[i].id.clone();
                self.close();
                self.start(&id);
            }
            Some(Hit::Act(act)) => {
                self.close();
                self.act(act);
            }
            Some(Hit::Project(i)) => {
                let path = self.shelf.projects.get(i).cloned();
                self.close();
                path.iter().for_each(|p| projects::open(p));
            }
            Some(Hit::Sum(sum)) => self.launcher.write(sum),
            Some(Hit::Store(what)) => {
                self.close();
                spawn(Command::new("lwkstore").arg(what));
            }
            None => {}
        }
    }

    fn click_dock(&mut self, x: f32, y: f32, button: u32) {
        if !self.slab.grow(4.0).has(x, y) {
            return;
        }
        let hit = self.placed.iter().find(|(_, p)| x >= p.x && x < p.x + p.w).map(|(item, _)| item.clone());
        match (hit, button) {
            (Some(Item::Moon), LEFT_BUTTON) => self.toggle(Kind::Launcher),
            (Some(Item::Downloads), LEFT_BUTTON) => self.toggle(Kind::Stack),
            (Some(Item::App(key)), RIGHT_BUTTON) => self.toggle(Kind::App(key)),
            (Some(Item::App(key)), MIDDLE_BUTTON) => self.start(&key),
            (Some(Item::App(key)), LEFT_BUTTON) => {
                self.close();
                let what = click(&self.windows_of(&key));
                match what {
                    Do::Start => self.start(&key),
                    Do::Show(i) => self.windows[i].handle.set_state(ACTIVE, ACTIVE),
                    Do::Hide(i) => self.windows[i].handle.set_state(MINIMIZED, MINIMIZED),
                }
            }
            (_, RIGHT_BUTTON) => self.toggle(Kind::Switches(1)),
            _ => {}
        }
        self.bar.dirty = true;
    }

    fn click_top(&mut self, x: f32, y: f32, button: u32) {
        let spot = self.top.as_ref().and_then(|t| t.1.under(x, y));
        match spot {
            Some(Spot::Tray(i)) => self.click_tray(i, x, button == RIGHT_BUTTON),
            _ if button == RIGHT_BUTTON => self.toggle(Kind::Moon),
            Some(Spot::Moon) => self.toggle(Kind::Moon),
            Some(Spot::Film) => self.stop_film(),
            Some(Spot::Network) if self.air.wifi.is_some() => self.toggle(Kind::Nets),
            Some(_) => self.toggle(Kind::Center),
            None => self.close(),
        }
    }

    fn click_tray(&mut self, i: usize, x: f32, right: bool) {
        let Some(item) = self.tray.get(i).cloned() else { return };
        let was_open = self.popup.as_ref().is_some_and(|p| p.kind == Kind::Tray(item.key()));
        self.close();
        if !was_open {
            let to = self.news.clone();
            thread::spawn(move || tray::click(&item, right, x as i32, top::HEIGHT as i32).map(|menu| to.send(News::Menu(menu))));
        }
    }

    fn click_popup(&mut self, x: f32, y: f32) {
        let Some(kind) = self.popup.as_ref().map(|p| p.kind.clone()) else { return };
        let (x, y) = (x - EDGE, y - EDGE);
        if kind == Kind::Stack {
            match self.downloads.click(&self.font, x, y) {
                Some(stack::Press::File(path)) => {
                    self.close();
                    spawn(Command::new("xdg-open").arg(path));
                }
                Some(stack::Press::Folder) => {
                    self.close();
                    stack::show(stack::folder());
                }
                None => self.dirty_popup(),
            }
            return;
        }
        if kind == Kind::Emoji {
            let picked = self.emoji.as_mut().and_then(|e| e.click(x, y));
            self.dirty_popup();
            return picked.into_iter().for_each(|e| self.insert(e));
        }
        if kind == Kind::Launcher {
            if let Some(act) = Launcher::button(x, y) {
                return self.act(act);
            }
            let plan = self.launcher.plan(&self.shelf, &self.used, &self.settings.pinned);
            let hit = self.launcher.at(&plan, x, y).map(|i| plan.spots[i].0.clone());
            return self.open_hit(hit);
        }
        let rows = self.rows(&kind);
        let wide = self.measure(&kind).0;
        let Some((row, _)) = menu::under(&rows, wide, x, y) else { return };
        // Something with a radio is still going on.
        let busy = self.say.as_deref().is_some_and(|s| s.starts_with("Connecting") || s.starts_with("Leaving"));
        if let Row::Windows(..) | Row::Window(..) = row {
            return menu::meant(row, x, wide).into_iter().for_each(|order| self.order(order));
        }
        match row {
            Row::Glass(_) => self.settings.glass = self.settings.glass.next(),
            Row::Screens(way) => return self.arrange(Some(way.next())),
            Row::Night(_) => self.settings.night = self.settings.night.next(),
            Row::Power(..) => self.settings.power = self.settings.power.next(),
            Row::Wallpaper(_) => return self.next_wallpaper(),
            Row::Switch(name, ..) => {
                if let Some(on) = self.settings.switch(name) {
                    *on = !*on;
                }
            }
            Row::Slide(Slide::Sound, ..) if x < menu::TRACK => return self.mute(false),
            Row::App(id, _, _, muted) if x < menu::TRACK => {
                let off = !*muted;
                if let Some(app) = self.streams.plays.iter_mut().find(|a| a.ids.contains(id)) {
                    app.muted = off;
                    let ids = app.ids.clone();
                    thread::spawn(move || streams::mute(&ids, off));
                }
                return self.dirty_popup();
            }
            Row::App(id, ..) => {
                self.grip = Some(Slide::App(*id));
                self.slid = Instant::now() - Duration::from_secs(1);
                return self.drag(x, false);
            }
            Row::Pages(_) => {
                let page = menu::page(x, wide);
                if let Some(p) = &mut self.popup {
                    p.kind = Kind::Switches(page);
                    p.sheet.dirty = true;
                }
                return;
            }
            Row::Air(side, _, on) | Row::Back(side, on) if menu::on_switch(x, wide) => return self.turn_radio(*side, !*on),
            Row::Air(Side::Wifi, ..) => return self.open(Kind::Nets),
            Row::Air(Side::Blue, ..) => return self.open(Kind::Things),
            Row::Back(..) => return self.open(Kind::Center),
            Row::Net(net) if !busy => return self.order(Order::Join(net.clone())),
            Row::Thing(thing) if !busy => return self.order(Order::Link(thing.clone())),
            Row::Slide(slide, ..) => {
                self.grip = Some(*slide);
                self.slid = Instant::now() - Duration::from_secs(1);
                return self.drag(x, false);
            }
            Row::Choice(choice) => return self.order(Order::Choose(choice.clone())),
            Row::Do(order, _) => {
                let order = order.clone();
                return self.order(order);
            }
            _ => return,
        }
        self.save();
    }

    /// Moves the slider that is held. Not every step reaches the hardware.
    fn drag(&mut self, x: f32, last: bool) {
        let Some(slide) = self.grip else { return };
        let level = menu::level(x, menu::width(true));
        self.set_level(slide, level, last || self.slid.elapsed() > Duration::from_millis(70));
    }

    fn set_level(&mut self, slide: Slide, level: f32, now: bool) {
        let mut ids = Vec::new();
        match slide {
            Slide::Sound => self.status.sound = Some((level, false)),
            Slide::Light => self.status.light = Some(level),
            Slide::App(id) => {
                if let Some(app) = self.streams.plays.iter_mut().find(|a| a.ids.contains(&id)) {
                    (app.level, app.muted) = (level, false);
                    ids.clone_from(&app.ids);
                }
            }
        }
        if now {
            self.slid = Instant::now();
            thread::spawn(move || match slide {
                Slide::Sound => status::set_sound(level),
                Slide::Light => status::set_light(level),
                Slide::App(_) => streams::set(&ids, level),
            });
        }
        if let Some(p) = &mut self.popup {
            p.sheet.dirty = true;
        }
        self.dirty_top();
    }

    /// Louder or darker, by a key. The notch shows it.
    fn nudge(&mut self, slide: Slide, by: f32) {
        let now = if slide == Slide::Sound { self.status.sound.map(|s| s.0) } else { self.status.light };
        let Some(now) = now else { return };
        let level = (now + by).clamp(0.0, 1.0);
        self.set_level(slide, level, true);
        self.pop(if slide == Slide::Sound { Pop::Sound(level, false) } else { Pop::Light(level) });
    }

    fn mute(&mut self, tell: bool) {
        let Some((level, muted)) = self.status.sound else { return };
        thread::spawn(status::mute);
        self.status.sound = Some((level, !muted));
        self.slid = Instant::now();
        self.redraw_all();
        if tell {
            self.pop(Pop::Sound(level, !muted));
        }
    }

    /// Types into the field for the password.
    fn press_key_in_field(&mut self, event: &KeyEvent) {
        let wanted = self.popup.as_ref().is_some_and(|p| matches!(p.kind, Kind::Wanted(_)));
        match event.keysym {
            Keysym::Escape if wanted => return self.close(),
            Keysym::Escape => return self.open(Kind::Nets),
            Keysym::Return | Keysym::KP_Enter => return self.order(if wanted { Order::Save } else { Order::Send }),
            Keysym::BackSpace => drop(self.typed.pop()),
            _ if self.modifiers.ctrl || self.modifiers.alt || self.modifiers.logo => return,
            _ if self.typed.len() < 100 => self.typed.extend(event.utf8.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control())),
            _ => return,
        }
        self.dirty_popup();
    }

    fn press_emoji(&mut self, event: &KeyEvent) {
        let Some(picker) = &mut self.emoji else { return };
        match event.keysym {
            Keysym::Escape if picker.query.is_empty() => return self.close(),
            Keysym::Escape => picker.write(String::new()),
            Keysym::Return | Keysym::KP_Enter => {
                if let Some(picked) = picker.take() {
                    self.insert(picked);
                }
                return;
            }
            Keysym::Tab => picker.next(false),
            Keysym::ISO_Left_Tab => picker.next(true),
            Keysym::Left => picker.step(Step::Left),
            Keysym::Right => picker.step(Step::Right),
            Keysym::Up => picker.step(Step::Up),
            Keysym::Down => picker.step(Step::Down),
            Keysym::BackSpace => {
                let mut query = std::mem::take(&mut picker.query);
                query.pop();
                picker.write(query);
            }
            _ if self.modifiers.ctrl || self.modifiers.alt || self.modifiers.logo => return,
            _ => {
                let new: String = event.utf8.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()).collect();
                if new.is_empty() || picker.query.len() > 60 {
                    return;
                }
                let query = format!("{}{new}", picker.query);
                picker.write(query);
            }
        }
        self.dirty_popup();
    }

    fn press(&mut self, event: &KeyEvent) {
        if self.pick.is_some() {
            self.press_pick(event);
            return self.show();
        }
        if self.notch.typing.is_some() && self.popup.is_none() {
            self.press_answer(event);
            return self.show();
        }
        if self.popup.as_ref().is_some_and(|p| matches!(p.kind, Kind::Key(_) | Kind::Wanted(_))) {
            self.press_key_in_field(event);
            return self.show();
        }
        if self.popup.as_ref().is_some_and(|p| p.kind == Kind::Emoji) {
            self.press_emoji(event);
            return self.show();
        }
        if self.popup.as_ref().is_none_or(|p| p.kind != Kind::Launcher) {
            return;
        }
        let plan = self.launcher.plan(&self.shelf, &self.used, &self.settings.pinned);
        match event.keysym {
            Keysym::Escape if self.launcher.query.is_empty() => self.close(),
            Keysym::Escape => self.launcher.write(String::new()),
            Keysym::Return | Keysym::KP_Enter => {
                let hit = plan.spots.get(self.launcher.chosen).map(|s| s.0.clone());
                self.open_hit(hit);
            }
            Keysym::BackSpace => {
                let mut query = std::mem::take(&mut self.launcher.query);
                query.pop();
                self.launcher.write(query);
            }
            Keysym::Left => self.launcher.step(&plan, Step::Left),
            Keysym::Right => self.launcher.step(&plan, Step::Right),
            Keysym::Up => self.launcher.step(&plan, Step::Up),
            Keysym::Down => self.launcher.step(&plan, Step::Down),
            _ if self.modifiers.ctrl || self.modifiers.alt || self.modifiers.logo => return,
            _ => {
                let new: String = event.utf8.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()).collect();
                if new.is_empty() || self.launcher.query.len() > 200 {
                    return;
                }
                let query = format!("{}{new}", self.launcher.query);
                self.launcher.write(query);
            }
        }
        if let Some(p) = &mut self.popup {
            p.sheet.dirty = true;
        }
        self.show();
    }

    /// Draws whatever changed.
    fn show(&mut self) {
        let result = self
            .show_back()
            .and_then(|_| self.show_walls())
            .and_then(|_| self.show_cards())
            .and_then(|_| self.show_stage())
            .and_then(|_| self.show_dock())
            .and_then(|_| self.show_top());
        let result = result
            .and_then(|_| self.show_notch())
            .and_then(|_| self.show_popup())
            .and_then(|_| self.show_pick())
            .and_then(|_| self.show_ring());
        if let Err(e) = result {
            eprintln!("lwkshell could not draw: {e}");
            self.signal.stop();
        }
        self.tell_buddy();
    }

    fn show_back(&mut self) -> Fallible<()> {
        let sheet = &mut self.back;
        if !sheet.ready() || !sheet.dirty {
            return Ok(());
        }
        sheet.dirty = false;
        let (w, h) = (sheet.size.0 * sheet.scale, sheet.size.1 * sheet.scale);
        // Making the picture takes a while, so only if it is another one.
        let wall = Some((w, h, self.settings.wallpaper.clone(), self.settings.stars));
        if wall == self.wall {
            return Ok(());
        }
        self.wall = wall;
        walls::paint_wall(&mut self.pool, &self.back, &self.settings)
    }

    /// Whether a window on this screen fills it.
    fn is_wide(&self) -> bool {
        let info = self.main.as_ref().and_then(|o| self.outputs.info(o));
        let (x, y) = info.map_or((0, 0), |i| i.logical_position.unwrap_or(i.location));
        let here = |w: &&Window| (x..x + self.bar.size.0.max(1) as i32).contains(&(w.about.at.0 + w.about.at.2 / 2));
        let bar = if self.settings.top_bar { top::HEIGHT as i32 } else { 0 };
        let room = (x, y + bar, self.bar.size.0 as i32, self.back.size.1 as i32 - bar - ROOM);
        let large = |w: &Window| w.about.wide(&self.desk) || self.back.ready() && w.about.sprawls(&self.desk, room);
        self.settings.aside && self.windows.iter().filter(here).any(large)
    }

    /// Whether it may come up over an app that fills the whole screen. In a game the lower edge belongs to the game.
    fn may_cover(&self) -> bool {
        let game = || self.windows.iter().any(|w| w.about.full(&self.desk) && crate::frames::may_be_game(&w.about.app));
        self.settings.over_full && self.full_front() && !game()
    }

    /// The place of the dock belongs to a large window, or to the dock again.
    fn fit_dock(&mut self) {
        // While something of it is open, the app behind it is not in front any more. That changes nothing.
        let above = self.may_cover() || self.above && self.popup.is_some();
        if above != std::mem::replace(&mut self.above, above) {
            self.bar.layer.set_layer(if above { Layer::Overlay } else { Layer::Top });
            self.bar.layer.commit();
            self.bar.dirty = true;
        }
        let wide = above || self.is_wide();
        if wide == self.aside {
            return;
        }
        (self.aside, self.notch.tucked) = (wide, wide && self.settings.top_bar);
        self.bar.layer.set_exclusive_zone(if wide { 0 } else { ROOM });
        self.bar.layer.commit();
        self.bar.dirty = true;
        self.dirty_notch();
    }

    fn show_dock(&mut self) -> Fallible<()> {
        if !self.bar.ready() {
            return Ok(());
        }
        self.fit_dock();
        // Somebody needs it, or went away from it only a moment ago.
        let wanted = self.cursor.is_some() || self.drive.is_some() || self.popup.as_ref().is_some_and(|p| p.kind.stands());
        let waits = self.aside && !wanted && self.sunk.to == 0.0;
        let up = !self.aside || wanted || (waits && self.left.elapsed() < LINGER);
        self.sunk.to = if up { 0.0 } else { 1.0 };
        let moves = self.over.moving() || self.sunk.moving() || waits;
        if self.bar.waiting || !(self.bar.dirty || moves || self.drive.is_some() || self.hops.is_some()) {
            return Ok(());
        }
        let dt = self.drawn.elapsed().as_secs_f32().min(0.05);
        self.sunk.step(dt, 0.002);
        self.drawn = Instant::now();
        let near = self.cursor.is_some_and(|(x, y)| self.slab.grow(6.0).has(x, y));
        self.over.to = if near && self.settings.swell { 1.0 } else { 0.0 };
        self.over.step(dt, 0.002);
        self.bar.dirty = false;

        let (width, scale) = (self.bar.size.0, self.bar.scale);
        if let Some(d) = &self.drive {
            let t = d.since.elapsed();
            if t > DRIVE {
                self.end_drive();
            } else {
                self.slide = (t.as_secs_f32() * 1.6).sin() * (width as f32 * 0.5 - 220.0).max(0.0);
            }
        }

        let items = self.items();
        let clock = self.font.width(
            &format!("{}{}", if self.settings.seconds { "00:00:00" } else { "00:00" }, if self.settings.twelve { " PM" } else { "" }),
            15.0,
        ) + 14.0;
        let slots: Vec<Slot> = items
            .iter()
            .map(|i| Slot { width: if *i == Item::Clock { clock } else { ICON }, grow: 1.0, swells: *i != Item::Clock })
            .collect();
        let center = width as f32 / 2.0 + self.slide;
        let wave = Wave { cursor: self.cursor.map_or(center, |c| c.0), amount: self.over.x, gain: 0.5, reach: 120.0 };
        let placed = row(&slots, GAP, center, &wave);
        let (first, last) = (placed[0], placed[placed.len() - 1]);
        let left = (first.x - PAD).round();
        let right = (last.x + last.w + PAD).round();
        let place = BAR as f32 - BELOW - SLAB;
        self.slab = Rect::new(left, place + (self.sunk.x * DOWN).round(), right - left, SLAB);
        self.placed = items.into_iter().zip(placed).collect();

        let mut c = Canvas::new(width, BAR, scale).ok_or("no room for the dock")?;
        if self.settings.halo {
            c.halo(self.slab, RADIUS);
        }
        if self.glass.is_none() {
            plain(&mut c, self.slab);
        }
        // Twice, or until its window is there.
        let hops = self.hops.take().filter(|(_, t)| t.elapsed().as_secs_f32() < 2.0 * HOP);
        let lift = hops.as_ref().map_or(0.0, |(_, t)| 12.0 * hop(t.elapsed().as_secs_f32()));
        let mut label = None;
        for (item, p) in &self.placed {
            let side = ICON * p.scale;
            // Icons grow upwards, out of the glass.
            let up = if matches!((item, &hops), (Item::App(key), Some((id, _))) if key == id) { lift } else { 0.0 };
            let r = Rect::new(p.x + (p.w - side) / 2.0, self.slab.y + (SLAB + ICON) / 2.0 - side - up, side, side);
            let under = near && self.cursor.is_some_and(|(x, _)| x >= p.x && x < p.x + p.w);
            match item {
                Item::Moon => {
                    c.tile(r);
                    c.mark(r.cx(), r.cy(), side * 0.27);
                    if under {
                        label = Some(("Launcher".to_string(), r));
                    }
                }
                Item::App(key) => {
                    let name = self.name(key);
                    c.tile(r);
                    icon_on_tile(&mut c, &self.font, &self.shelf, key, &name, r);
                    let windows = self.windows_of(key);
                    if self.settings.dots && !windows.is_empty() {
                        let y = self.slab.y + SLAB - 5.0;
                        if windows.iter().any(|w| w.1.active()) {
                            c.fill(Rect::new(r.cx() - 6.0, y - 1.5, 12.0, 3.0), 1.5, rgb(GOLD, 1.0));
                        } else {
                            let n = windows.len().min(3);
                            for i in 0..n {
                                c.dot(r.cx() + (i as f32 - (n - 1) as f32 / 2.0) * 6.0, y, 1.6, rgb(AMBER, 0.8));
                            }
                        }
                    }
                    // The card says more.
                    if under && (windows.is_empty() || !self.settings.peek) {
                        let title = if let [(_, only)] = windows[..] { only.title.clone() } else { String::new() };
                        label = Some((if title.is_empty() { name } else { title }, r));
                    }
                }
                Item::Downloads => {
                    c.tile(r);
                    signs::downloads(&mut c, r, rgb(GOLD, 1.0));
                    if under {
                        label = Some(("Downloads".to_string(), r));
                    }
                }
                Item::Clock => {
                    c.fill(Rect::new(p.x + 1.0, self.slab.y + 14.0, 1.0, SLAB - 28.0), 0.0, rgb(AMBER, 0.28));
                    c.text_mid(&self.font, &self.time, p.x + p.w / 2.0 + 3.0, self.slab.cy(), 15.0, rgb(CREAM, 1.0));
                }
            }
        }
        self.hops = hops;
        // One label at most: the result of a drive, or the name under the cursor.
        let label = match (&self.told, label) {
            (_, Some((text, r))) if self.settings.labels && self.popup.is_none() => Some((self.font.head(&text, 13.0, 320.0), r.cx())),
            (Some(told), _) => Some((told.clone(), width as f32 / 2.0)),
            _ => None,
        };
        if let Some((text, x)) = label {
            let w = self.font.width(&text, 13.0) + 26.0;
            let r = Rect::new((x - w / 2.0).clamp(4.0, (width as f32 - w - 4.0).max(4.0)).round(), self.slab.y - 48.0, w, 28.0);
            c.fill(r, 10.0, rgb(0x12100E, 0.96));
            c.outline(r, 10.0, 1.0, rgb(AMBER, 0.45));
            c.text_mid(&self.font, &text, r.cx(), r.cy(), 13.0, rgb(CREAM, 1.0));
        }
        // While it is away, the last two rows of the screen bring it back.
        // The corners stay free, they can call something else.
        let touch = if self.aside {
            let y = if up { place - 6.0 } else { BAR as f32 - 2.0 };
            self.bar.edge = Some(Rect::new(CORNER, BAR as f32 - 2.0, (width as f32 - 2.0 * CORNER).max(0.0), 2.0));
            Rect::new(left - BESIDE, y, right - left + 2.0 * BESIDE, BAR as f32 - y)
        } else {
            self.bar.edge = None;
            self.slab.grow(6.0)
        };
        put(&self.compositor, &mut self.pool, self.glass.as_ref(), &self.qh, &mut self.bar, &c, Shape::Slab(self.slab), touch, None)
    }

    fn show_top(&mut self) -> Fallible<()> {
        let Some((sheet, top)) = &mut self.top else { return Ok(()) };
        if !sheet.ready() || sheet.waiting || !sheet.dirty {
            return Ok(());
        }
        sheet.dirty = false;
        let mut c = Canvas::new(sheet.size.0, sheet.size.1, sheet.scale).ok_or("no room for the menu bar")?;
        let date = chrono::Local::now().format("%a %-d %b").to_string();
        let shown = top::Shown {
            app: &self.front.0,
            title: if self.settings.title { &self.front.1 } else { "" },
            status: &self.status,
            percent: self.settings.percent,
            clock: if self.settings.date { format!("{date}   {}", self.time) } else { self.time.clone() },
            tray: if self.settings.tray { &self.tray } else { &[] },
            watched: (self.settings.watch && !self.streams.hears.is_empty(), self.settings.watch && self.camera.is_some()),
            film: self.reels.length(),
            open: self.popup.as_ref().is_some_and(|p| p.kind == Kind::Center),
        };
        let all = Rect::new(0.0, 0.0, sheet.size.0 as f32, sheet.size.1 as f32);
        top.draw(&mut c, &self.font, &shown, all);
        put(&self.compositor, &mut self.pool, self.glass.as_ref(), &self.qh, sheet, &c, Shape::Strip(all), all, None)
    }

    fn show_popup(&mut self) -> Fallible<()> {
        let Some(mut p) = self.popup.take() else { return Ok(()) };
        let result = self.draw_popup(&mut p);
        self.popup = Some(p);
        result
    }

    fn draw_popup(&mut self, p: &mut Popup) -> Fallible<()> {
        if !p.sheet.ready() || p.sheet.waiting || !p.sheet.dirty {
            return Ok(());
        }
        let (w, h) = self.measure(&p.kind);
        let wanted = (h + 2.0 * EDGE) as u32;
        if wanted != p.asked {
            // A row came or went. It is drawn once there is room for it.
            p.asked = wanted;
            p.sheet.layer.set_size((w + 2.0 * EDGE) as u32, wanted);
            p.sheet.layer.commit();
            return Ok(());
        }
        p.sheet.dirty = false;
        let mut c = Canvas::new(p.sheet.size.0, p.sheet.size.1, p.sheet.scale).ok_or("no room for the menu")?;
        let slab = Rect::new(EDGE, EDGE, w, p.sheet.size.1 as f32 - 2.0 * EDGE);
        if self.settings.halo {
            c.halo(slab, RADIUS);
        }
        if self.glass.is_none() {
            plain(&mut c, slab);
        }
        if p.kind == Kind::Launcher {
            // Small letters need a calm ground.
            c.fill(slab.grow(-1.0), RADIUS - 1.0, rgb(PAGE, 0.35));
            let plan = self.launcher.plan(&self.shelf, &self.used, &self.settings.pinned);
            self.launcher.draw(&mut c, &self.font, &self.shelf, &plan, slab);
        } else if p.kind == Kind::Stack {
            c.fill(slab.grow(-1.0), RADIUS - 1.0, rgb(PAGE, 0.35));
            self.downloads.draw(&mut c, &self.font, slab);
        } else if let (Kind::Emoji, Some(picker)) = (&p.kind, &mut self.emoji) {
            c.fill(slab.grow(-1.0), RADIUS - 1.0, rgb(PAGE, 0.35));
            picker.draw(&mut c, &self.font, slab);
        } else {
            c.fill(slab.grow(-1.0), RADIUS - 1.0, rgb(PAGE, 0.25));
            let cursor = p.cursor.map(|(x, y)| (x - EDGE, y - EDGE));
            menu::draw(&mut c, &self.font, &self.rows(&p.kind), slab, cursor);
        }
        put(&self.compositor, &mut self.pool, self.glass.as_ref(), &self.qh, &mut p.sheet, &c, Shape::Slab(slab), slab, None)
    }
}

/// The slab when the window manager has no glass.
fn plain(c: &mut Canvas, r: Rect) {
    c.fill(r, RADIUS, rgb(PAGE, 0.94));
    c.outline(r.grow(-0.75), RADIUS, 1.5, rgb(AMBER, 0.8));
}

/// Sends a picture, says where the glass is and which part takes the cursor.
#[allow(clippy::too_many_arguments)]
fn put(
    compositor: &CompositorState,
    pool: &mut SlotPool,
    glass: Option<&OrgKdeKwinBlurManager>,
    qh: &QueueHandle<Shell>,
    sheet: &mut Sheet,
    canvas: &Canvas,
    shape: Shape,
    touch: Rect,
    changed: Option<Rect>,
) -> Fallible<()> {
    let surface = sheet.layer.wl_surface();
    let (w, h) = (canvas.map.width() as i32, canvas.map.height() as i32);
    let (buffer, out) = pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)?;
    canvas.copy_to(out);

    if let Some(old) = sheet.old.take() {
        old.release();
    }
    if let Some(manager) = glass.filter(|_| sheet.blur.as_ref().is_none_or(|b| b.1 != shape)) {
        let region = Region::new(compositor)?;
        match shape {
            Shape::Slab(slab) => {
                // LwkGlass knows a slab by this shape: one pixel larger on every
                // side, in three pieces, where the outer two are as high as the radius.
                let (x, y, w, h, r) = (slab.x as i32 - 1, slab.y as i32 - 1, slab.w as i32 + 2, slab.h as i32 + 2, RADIUS as i32);
                region.add(x + 1, y, w - 2, r);
                region.add(x, y + r, w, h - 2 * r);
                region.add(x + 1, y + h - r, w - 2, r);
            }
            Shape::Strip(r) => region.add(r.x as i32, r.y as i32, r.w as i32, r.h as i32),
        }
        // KWin only looks at the shape again when it gets a new object.
        let blur = manager.create(surface, qh, ());
        blur.set_region(Some(region.wl_region()));
        blur.commit();
        sheet.old = sheet.blur.replace((blur, shape)).map(|b| b.0);
    }
    let input = Region::new(compositor)?;
    for r in [Some(touch), sheet.edge].into_iter().flatten() {
        input.add(r.x as i32, r.y as i32, r.w as i32, r.h as i32);
    }
    surface.set_input_region(Some(input.wl_region()));

    surface.set_buffer_scale(sheet.scale as i32);
    let scale = sheet.scale as f32;
    match changed {
        Some(r) => surface.damage_buffer((r.x * scale) as i32, 0, (r.w * scale).ceil() as i32, (r.h * scale).ceil() as i32),
        None => surface.damage_buffer(0, 0, w, h),
    }
    surface.frame(qh, surface.clone());
    buffer.attach_to(surface)?;
    sheet.waiting = true;
    sheet.layer.commit();
    Ok(())
}

impl CompositorHandler for Shell {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        for sheet in self.sheets().filter(|s| s.is(surface)) {
            sheet.scale = factor.max(1) as u32;
            sheet.dirty = true;
        }
        self.show();
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, time: u32) {
        for sheet in self.sheets().filter(|s| s.is(surface)) {
            sheet.waiting = false;
        }
        if self.bar.is(surface) {
            if let Some(d) = &mut self.drive {
                d.pace.frame(time);
            }
        }
        self.show();
    }

    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, output: &wl_output::WlOutput) {
        if self.bar.is(surface) {
            self.settle(output);
        }
    }
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl LayerShellHandler for Shell {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.popup.as_ref().is_some_and(|p| p.sheet.is(layer.wl_surface())) {
            self.close();
        } else if self.pick.as_ref().is_some_and(|p| p.sheet.is(layer.wl_surface())) {
            self.pick = None;
        } else if self.ring.as_ref().is_some_and(|r| r.sheet.is(layer.wl_surface())) {
            self.ring = None;
        } else if self.walls.iter().any(|w| w.sheet.is(layer.wl_surface())) {
            self.walls.retain(|w| !w.sheet.is(layer.wl_surface()));
        } else {
            // The screen is gone. The session starts the shell again.
            self.signal.stop();
        }
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        for sheet in self.sheets().filter(|s| s.is(layer.wl_surface())) {
            sheet.size = c.new_size;
            sheet.dirty = true;
        }
        self.show();
    }
}

impl PointerHandler for Shell {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            let (x, y) = (e.position.0 as f32, e.position.1 as f32);
            if self.pick.as_ref().is_some_and(|p| p.sheet.is(&e.surface)) {
                self.point_pick(x, y, &e.kind);
                continue;
            }
            let dock = self.bar.is(&e.surface);
            let top = self.top.as_ref().is_some_and(|t| t.0.is(&e.surface));
            let popup = self.popup.as_ref().is_some_and(|p| p.sheet.is(&e.surface));
            let notch = self.island.as_ref().is_some_and(|s| s.is(&e.surface));
            let cards = self.cards.as_ref().is_some_and(|c| c.0.is(&e.surface));
            let stage = self.stage.sheet.as_ref().is_some_and(|s| s.is(&e.surface));
            match e.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    if matches!(e.kind, PointerEventKind::Enter { .. }) {
                        if let Some(Err(e)) = self.pointer.as_ref().map(|p| p.set_cursor(&self.conn, CursorIcon::Default)) {
                            eprintln!("no cursor: {e}");
                        }
                    }
                    if dock {
                        self.cursor = Some((x, y));
                        self.told = None;
                        self.bar.dirty = true;
                        if let Some(p) = self.popup.as_mut().filter(|p| matches!(p.kind, Kind::Peek(_))) {
                            p.leaves = None;
                        }
                        self.rest_on(Some((x, y)));
                    }
                    self.point_top(top.then_some((x, y)));
                    self.point_notch(notch.then_some((x, y)));
                    self.point_cards(cards.then_some((x, y)));
                    self.point_stage(stage.then_some((x, y)));
                    if notch {
                        self.carry(x, y);
                    }
                    if popup {
                        self.point_popup(x, y);
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if dock {
                        self.cursor = None;
                        self.left = Instant::now();
                        self.bar.dirty = true;
                        self.rest_on(None);
                    }
                    self.point_top(None);
                    self.point_cards(None);
                    self.point_stage(None);
                    if notch {
                        self.point_notch(None);
                    }
                    // Away from the bar or the dock and never into what opened there: nobody wants it any more.
                    if let Some(p) = self.popup.as_mut().filter(|p| (dock || top) && p.cursor.is_none() && !p.kind.types()) {
                        p.leaves = Some(Instant::now() + 2 * PATIENCE);
                    }
                    if let Some(p) = self.popup.as_mut().filter(|p| (dock || popup) && matches!(p.kind, Kind::Peek(_))) {
                        p.cursor = None;
                        p.leaves = Some(Instant::now() + LETS_GO - Duration::from_millis(20));
                        self.let_peek_go();
                        continue;
                    }
                    if let Some(p) = self.popup.as_mut().filter(|p| popup && !p.kind.types()) {
                        p.cursor = None;
                        p.leaves = Some(Instant::now() + PATIENCE);
                        p.sheet.dirty = true;
                    }
                }
                PointerEventKind::Press { button, serial, .. } => {
                    self.hands.serial = serial;
                    if dock {
                        self.click_dock(x, y, button);
                    } else if top {
                        self.click_top(x, y, button);
                    } else if notch {
                        self.click_notch(x, y, button);
                    } else if popup {
                        if button == LEFT_BUTTON {
                            self.click_popup(x, y);
                        }
                    } else if stage && button == LEFT_BUTTON {
                        self.click_stage(x, y);
                    } else if cards && button == LEFT_BUTTON {
                        self.click_cards(x, y);
                    } else if button == RIGHT_BUTTON {
                        self.open(Kind::Switches(if cards || stage { MORE_PAGE } else { 0 }));
                    } else {
                        self.close();
                    }
                }
                PointerEventKind::Release { button: LEFT_BUTTON, .. } => {
                    self.drag(x - EDGE, true);
                    self.grip = None;
                    self.open_held();
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let turned = if vertical.discrete != 0 { vertical.discrete as f32 } else { vertical.absolute as f32 / 15.0 };
                    if turned != 0.0 {
                        if notch && (self.notch.open || matches!(self.notch.pop, Some(Pop::Ask(_)))) {
                            self.notch.turn(turned > 0.0);
                            self.dirty_notch();
                        } else if notch {
                            self.nudge(Slide::Sound, -turned * 0.04);
                        }
                        self.wheel(turned, top.then_some((x, y)), popup);
                    }
                }
                _ => {}
            }
        }
        self.show();
    }
}

impl Shell {
    fn point_top(&mut self, at: Option<(f32, f32)>) {
        if let Some((sheet, top)) = &mut self.top {
            let hover = at.and_then(|(x, y)| top.under(x, y));
            sheet.dirty |= hover != top.hover;
            top.hover = hover;
        }
    }

    fn point_popup(&mut self, x: f32, y: f32) {
        self.drag(x - EDGE, false);
        let Some(p) = &mut self.popup else { return };
        p.leaves = None;
        p.cursor = Some((x, y));
        if p.kind == Kind::Launcher {
            let plan = self.launcher.plan(&self.shelf, &self.used, &self.settings.pinned);
            let Some(at) = self.launcher.at(&plan, x - EDGE, y - EDGE).filter(|at| *at != self.launcher.chosen) else { return };
            self.launcher.chosen = at;
        }
        if p.kind == Kind::Stack {
            self.downloads.point(x - EDGE, y - EDGE);
        }
        if let Some(picker) = self.emoji.as_mut().filter(|_| p.kind == Kind::Emoji) {
            if !picker.point(x - EDGE, y - EDGE) {
                return;
            }
        }
        p.sheet.dirty = true;
    }

    /// Up is louder, over the speaker. In the launcher it scrolls.
    fn wheel(&mut self, turned: f32, top: Option<(f32, f32)>, popup: bool) {
        let spot = top.and_then(|(x, y)| self.top.as_ref()?.1.under(x, y));
        if let (Some(Spot::Sound), Some((level, _))) = (spot, self.status.sound) {
            self.set_level(Slide::Sound, (level - turned * 0.04).clamp(0.0, 1.0), true);
        }
        if let Some(p) = self.popup.as_mut().filter(|p| popup && p.kind == Kind::Launcher) {
            let plan = self.launcher.plan(&self.shelf, &self.used, &self.settings.pinned);
            self.launcher.turn(&plan, turned > 0.0);
            p.sheet.dirty = true;
        }
        if let Some(p) = self.popup.as_mut().filter(|p| popup && p.kind == Kind::Stack) {
            self.downloads.turn(turned > 0.0);
            p.sheet.dirty = true;
        }
        if let (Some(p), Some(picker), true) = (&mut self.popup, &mut self.emoji, popup) {
            picker.turn(turned > 0.0);
            p.sheet.dirty = true;
        }
    }
}

impl KeyboardHandler for Shell {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, surface: &wl_surface::WlSurface, _: u32) {
        if self.popup.as_ref().is_some_and(|p| p.sheet.is(surface)) {
            self.close();
            self.show();
        }
        if self.pick.as_ref().is_some_and(|p| p.sheet.is(surface)) {
            self.pick = None;
        }
        if self.island.as_ref().is_some_and(|s| s.is(surface)) {
            self.stop_typing();
            self.show();
        }
    }

    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        self.press(&event);
    }

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: u32,
    ) {
        self.modifiers = modifiers;
    }
}

impl SeatHandler for Shell {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        self.ears.listen(&seat, qh);
        self.rest.meet(&seat);
        self.fit_rest();
        self.hands.reach(&seat, qh);
        if capability == Capability::Pointer && self.pointer.is_none() {
            let surface = self.compositor.create_surface(qh);
            match self.seats.get_pointer_with_theme(qh, &seat, self.shm.wl_shm(), surface, ThemeSpec::default()) {
                Ok(p) => self.pointer = Some(p),
                Err(e) => eprintln!("no pointer: {e}"),
            }
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let again = Box::new(|shell: &mut Shell, _: &wl_keyboard::WlKeyboard, event: KeyEvent| shell.press(&event));
            match self.seats.get_keyboard_with_repeat(qh, &seat, None, self.handle.clone(), again) {
                Ok(k) => self.keyboard = Some(k),
                Err(e) => eprintln!("no keyboard: {e}"),
            }
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer {
            self.pointer = None;
            self.cursor = None;
        }
        if capability == Capability::Keyboard {
            if let Some(k) = self.keyboard.take() {
                k.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for Shell {
    fn event(
        shell: &mut Self,
        manager: &OrgKdePlasmaWindowManagement,
        event: org_kde_plasma_window_management::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_window_management::Event;
        match event {
            Event::WindowWithUuid { uuid, .. } => {
                let handle = manager.get_window_by_uuid(uuid.clone(), qh, ());
                shell.windows.push(Window { handle, uuid, parent: None, about: About::default(), since: Instant::now() });
            }
            Event::StackingOrderUuidChanged { uuids } => shell.stack = uuids.split(';').map(String::from).collect(),
            _ => {}
        }
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktopManagement, ()> for Shell {
    fn event(
        _: &mut Self,
        manager: &OrgKdePlasmaVirtualDesktopManagement,
        event: org_kde_plasma_virtual_desktop_management::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let org_kde_plasma_virtual_desktop_management::Event::DesktopCreated { desktop_id, .. } = event {
            manager.get_virtual_desktop(desktop_id.clone(), qh, desktop_id);
        }
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktop, String> for Shell {
    fn event(
        shell: &mut Self,
        _: &OrgKdePlasmaVirtualDesktop,
        event: org_kde_plasma_virtual_desktop::Event,
        id: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let org_kde_plasma_virtual_desktop::Event::Activated = event {
            shell.desk.clone_from(id);
            shell.show();
        }
    }
}

impl Dispatch<OrgKdePlasmaWindow, ()> for Shell {
    fn event(
        shell: &mut Self,
        handle: &OrgKdePlasmaWindow,
        event: org_kde_plasma_window::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_window::Event;
        let Some(at) = shell.windows.iter().position(|w| w.handle.id() == handle.id()) else { return };
        if let Event::ParentWindow { parent } = &event {
            shell.windows[at].parent = parent.as_ref().map(|p| p.id());
        }
        let about = &mut shell.windows[at].about;
        match event {
            Event::TitleChanged { title } => about.title = title,
            Event::AppIdChanged { app_id } => {
                about.app = app_id;
                // Nobody knows it: it may have been installed a moment ago.
                let app = about.app.clone();
                if shell.shelf_at.elapsed() > Duration::from_secs(3) && !shell.shelf.apps.iter().any(|a| a.owns(&app)) {
                    shell.look_for_apps();
                }
            }
            Event::StateChanged { flags } => about.flags = flags,
            Event::Geometry { x, y, width, height } => about.at = (x, y, width as i32, height as i32),
            Event::VirtualDesktopEntered { id } => about.desks.push(id),
            Event::VirtualDesktopLeft { is } => about.desks.retain(|d| *d != is),
            Event::ParentWindow { .. } => {}
            Event::InitialState => about.known = true,
            Event::Unmapped => {
                handle.destroy();
                shell.windows.remove(at);
            }
            _ => return,
        }
        shell.front_changed();
        shell.dirty_notch();
        shell.show();
    }
}

impl OutputHandler for Shell {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.fit_walls();
        self.look_at_screens();
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, gone: wl_output::WlOutput) {
        // It is still in the list while this is told.
        self.walls.retain(|w| !w.on(&gone));
        self.look_at_screens();
    }
}

impl ShmHandler for Shell {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Shell {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(Shell);
delegate_output!(Shell);
delegate_shm!(Shell);
delegate_seat!(Shell);
delegate_pointer!(Shell);
delegate_keyboard!(Shell);
delegate_layer!(Shell);
delegate_registry!(Shell);
delegate_noop!(Shell: OrgKdeKwinBlurManager);
delegate_noop!(Shell: OrgKdeKwinBlur);

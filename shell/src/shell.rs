//! The bar, the panel with the switches, and the wallpaper.

use crate::motion::{HOP, Placed, Slot, Spring, Wave, hop, row};
use crate::pace::Pace;
use crate::paint::{Canvas, Rect, Type};
use crate::settings::{SWITCHES, Settings, path};
use crate::theme::*;
use crate::wallpaper;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry, delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopSignal,
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use std::error::Error;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, thread};
use wayland_client::{
    Connection, QueueHandle, delegate_noop,
    globals::registry_queue_init,
    protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};
use wayland_protocols_plasma::blur::client::{org_kde_kwin_blur::OrgKdeKwinBlur, org_kde_kwin_blur_manager::OrgKdeKwinBlurManager};

const BAR: u32 = 132;
const SLAB: f32 = 58.0;
const BELOW: f32 = 10.0;
const RADIUS: f32 = 20.0;
const ICON: f32 = 42.0;
const GAP: f32 = 10.0;
const PAD: f32 = 9.0;

const EDGE: f32 = 16.0;
const ROW: f32 = 36.0;
const PANEL: f32 = 300.0;

const DRIVE: Duration = Duration::from_secs(12);
const LEFT_BUTTON: u32 = 0x110;

type Fallible<T> = Result<T, Box<dyn Error>>;

pub fn run(drive: bool) -> Fallible<()> {
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Shell>(&conn)?;
    let qh = queue.handle();
    let mut events: EventLoop<Shell> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), queue).insert(events.handle()).map_err(|e| e.error)?;

    let compositor = CompositorState::bind(&globals, &qh)?;
    let layers = LayerShell::bind(&globals, &qh)?;
    let shm = Shm::bind(&globals, &qh)?;
    let glass: Option<OrgKdeKwinBlurManager> = globals.bind(&qh, 1..=1, ()).ok();
    eprintln!("lwkshell: glass from the window manager: {}", if glass.is_some() { "yes" } else { "no, drawing a plain slab" });

    let back = layers.create_layer_surface(&qh, compositor.create_surface(&qh), Layer::Background, Some("desktop"), None);
    back.set_anchor(Anchor::all());
    back.set_exclusive_zone(-1);
    back.set_keyboard_interactivity(KeyboardInteractivity::None);
    back.commit();

    let bar = layers.create_layer_surface(&qh, compositor.create_surface(&qh), Layer::Top, Some("dock"), None);
    bar.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    bar.set_size(0, BAR);
    bar.set_exclusive_zone((SLAB + 2.0 * BELOW) as i32);
    bar.set_keyboard_interactivity(KeyboardInteractivity::None);
    bar.commit();

    let pool = SlotPool::new(1920 * 1080 * 4, &shm)?;
    let settings = Settings::load();
    settings.apply();
    let mut shell = Shell {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        signal: events.get_signal(),
        conn,
        qh: qh.clone(),
        back: Sheet::new(back),
        bar: Sheet::new(bar),
        panel: None,
        compositor,
        layers,
        shm,
        pool,
        glass,
        pointer: None,
        font: Type::load(),
        read_at: changed(),
        settings,
        cursor: None,
        over: Spring::new(0.0, 22.0, 0.9),
        slide: 0.0,
        drive: None,
        told: None,
        placed: Vec::new(),
        slab: Rect::default(),
        time: String::new(),
        drawn: Instant::now(),
        leaves: None,
        hops: None,
    };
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

/// One surface on the screen.
struct Sheet {
    layer: LayerSurface,
    /// The glass on the screen, and where it lies.
    blur: Option<(OrgKdeKwinBlur, Rect)>,
    /// The one before. KWin may still need it until the next picture.
    old: Option<OrgKdeKwinBlur>,
    size: (u32, u32),
    scale: u32,
    /// A picture is on its way to the screen.
    waiting: bool,
    dirty: bool,
}

impl Sheet {
    fn new(layer: LayerSurface) -> Self {
        Self { layer, blur: None, old: None, size: (0, 0), scale: 1, waiting: false, dirty: true }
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

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Moon,
    Terminal,
    Drive,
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
    conn: Connection,
    qh: QueueHandle<Shell>,
    back: Sheet,
    bar: Sheet,
    panel: Option<Sheet>,
    compositor: CompositorState,
    layers: LayerShell,
    shm: Shm,
    pool: SlotPool,
    glass: Option<OrgKdeKwinBlurManager>,
    pointer: Option<ThemedPointer>,
    font: Type,

    settings: Settings,
    read_at: Option<SystemTime>,
    /// Where the cursor is on the bar.
    cursor: Option<(f32, f32)>,
    over: Spring,
    slide: f32,
    drive: Option<Drive>,
    /// The result of the last test drive.
    told: Option<String>,
    placed: Vec<(Item, Placed)>,
    slab: Rect,
    time: String,
    drawn: Instant,
    /// When the panel goes away by itself.
    leaves: Option<Instant>,
    /// When the terminal was started: its icon hops twice.
    hops: Option<Instant>,
}

fn changed() -> Option<SystemTime> {
    fs::metadata(path()).and_then(|m| m.modified()).ok()
}

/// Starts a program and forgets it.
fn start(program: &str, args: &[&str]) {
    match Command::new(program).args(args).stdin(Stdio::null()).spawn() {
        Ok(mut child) => drop(thread::spawn(move || child.wait())),
        Err(e) => eprintln!("could not start {program}: {e}"),
    }
}

impl Shell {
    fn items(&self) -> Vec<Item> {
        let mut items = vec![Item::Moon, Item::Terminal, Item::Drive];
        if self.settings.clock {
            items.push(Item::Clock);
        }
        items
    }

    fn tick(&mut self) {
        let time = chrono::Local::now().format(if self.settings.seconds { "%H:%M:%S" } else { "%H:%M" }).to_string();
        if time != self.time {
            self.time = time;
            self.bar.dirty = true;
        }
        // `lwk` may have changed the file.
        let now = changed();
        if now != self.read_at {
            self.read_at = now;
            self.settings = Settings::load();
            self.redraw_all();
        }
        if self.leaves.is_some_and(|t| t <= Instant::now()) {
            self.close_panel();
        }
        self.show();
    }

    fn redraw_all(&mut self) {
        self.back.dirty = true;
        self.bar.dirty = true;
        if let Some(p) = &mut self.panel {
            p.dirty = true;
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.settings.save() {
            eprintln!("could not save the settings: {e}");
        }
        self.settings.apply();
        self.read_at = changed();
        self.time.clear();
        self.redraw_all();
        self.tick();
    }

    fn start_drive(&mut self) {
        self.close_panel();
        self.told = None;
        self.drive = Some(Drive { since: Instant::now(), pace: Pace::default() });
        self.bar.dirty = true;
        self.show();
    }

    fn end_drive(&mut self) {
        self.slide = 0.0;
        let Some(report) = self.drive.take().and_then(|d| d.pace.report()) else { return };
        let glass = self.settings.glass.name();
        let text = format!("{:.1} fps   slowest {:.0} ms   late {:.1}%   {glass}", report.fps, report.slow_ms, report.late * 100.0);
        eprintln!("test drive: {text}");
        self.told = Some(text);
    }

    fn open_panel(&mut self) {
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Top, Some("lwk-panel"), None);
        let height = PAD * 2.0 + ROW * (SWITCHES.len() + 3) as f32 + 2.0 * EDGE;
        layer.set_anchor(Anchor::BOTTOM);
        layer.set_size((PANEL + 2.0 * EDGE) as u32, height as u32);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();
        self.panel = Some(Sheet::new(layer));
        self.leaves = None;
    }

    fn close_panel(&mut self) {
        self.panel = None;
        self.leaves = None;
    }

    fn click_bar(&mut self, x: f32, y: f32) {
        if !self.slab.grow(4.0).has(x, y) {
            return;
        }
        let hit = self.placed.iter().find(|(_, p)| x >= p.x && x < p.x + p.w).map(|(item, _)| *item);
        match hit {
            Some(Item::Moon) if self.panel.is_some() => self.close_panel(),
            Some(Item::Moon) => self.open_panel(),
            Some(Item::Terminal) => {
                start("foot", &[]);
                self.hops = Some(Instant::now());
            }
            Some(Item::Drive) if self.drive.is_none() => self.start_drive(),
            _ => {}
        }
        self.bar.dirty = true;
        self.show();
    }

    /// Rows: name, glass, the switches, power.
    fn click_panel(&mut self, x: f32, y: f32) {
        if !(EDGE..=EDGE + PANEL).contains(&x) || y < EDGE + PAD {
            return;
        }
        let at = ((y - EDGE - PAD) / ROW) as usize;
        match at {
            0 => return,
            1 => self.settings.glass = self.settings.glass.next(),
            i if i < SWITCHES.len() + 2 => {
                if let Some(on) = self.settings.switch(SWITCHES[i - 2].0) {
                    *on = !*on;
                }
            }
            i if i == SWITCHES.len() + 2 => return start("systemctl", &["poweroff"]),
            _ => return,
        }
        self.save();
    }

    /// Draws whatever changed.
    fn show(&mut self) {
        let result = self.show_back().and_then(|_| self.show_bar()).and_then(|_| self.show_panel());
        if let Err(e) = result {
            eprintln!("lwkshell could not draw: {e}");
            self.signal.stop();
        }
    }

    fn show_back(&mut self) -> Fallible<()> {
        let sheet = &mut self.back;
        if !sheet.ready() || !sheet.dirty {
            return Ok(());
        }
        sheet.dirty = false;
        let (w, h) = (sheet.size.0 * sheet.scale, sheet.size.1 * sheet.scale);
        let (buffer, out) = self.pool.create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888)?;
        wallpaper::eclipse(out, w as usize, h as usize, self.settings.stars);
        let surface = sheet.layer.wl_surface();
        surface.set_buffer_scale(sheet.scale as i32);
        surface.damage_buffer(0, 0, w as i32, h as i32);
        buffer.attach_to(surface)?;
        sheet.layer.commit();
        Ok(())
    }

    fn show_bar(&mut self) -> Fallible<()> {
        if !self.bar.ready() || self.bar.waiting || !(self.bar.dirty || self.over.moving() || self.drive.is_some() || self.hops.is_some()) {
            return Ok(());
        }
        let dt = self.drawn.elapsed().as_secs_f32().min(0.05);
        self.drawn = Instant::now();
        self.over.to = if self.cursor.is_some_and(|(x, y)| self.slab.grow(6.0).has(x, y)) && self.settings.swell { 1.0 } else { 0.0 };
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
        let clock = self.font.width(if self.settings.seconds { "00:00:00" } else { "00:00" }, 15.0) + 14.0;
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
        self.slab = Rect::new(left, BAR as f32 - BELOW - SLAB, right - left, SLAB);
        self.placed = items.into_iter().zip(placed).collect();

        let mut c = Canvas::new(width, BAR, scale).ok_or("no room for the bar")?;
        if self.settings.halo {
            c.halo(self.slab, RADIUS);
        }
        if self.glass.is_none() {
            plain(&mut c, self.slab);
        }
        self.hops = self.hops.filter(|t| t.elapsed().as_secs_f32() < 2.0 * HOP);
        let lift = self.hops.map_or(0.0, |t| 12.0 * hop(t.elapsed().as_secs_f32()));
        for (item, p) in &self.placed {
            let side = ICON * p.scale;
            // Icons grow upwards, out of the glass.
            let up = if *item == Item::Terminal { lift } else { 0.0 };
            let r = Rect::new(p.x + (p.w - side) / 2.0, self.slab.y + (SLAB + ICON) / 2.0 - side - up, side, side);
            match item {
                Item::Moon => {
                    tile(&mut c, r, p.scale);
                    c.moon(r.cx(), r.cy(), side * 0.25, rgb(AMBER, 1.0));
                }
                Item::Terminal => {
                    tile(&mut c, r, p.scale);
                    let u = side / 42.0;
                    let (x, y) = (r.cx(), r.cy());
                    c.line(&[(x - 9.0 * u, y - 7.0 * u), (x - 2.0 * u, y), (x - 9.0 * u, y + 7.0 * u)], 2.4 * u, rgb(CREAM, 1.0));
                    c.line(&[(x + 1.0 * u, y + 7.0 * u), (x + 10.0 * u, y + 7.0 * u)], 2.4 * u, rgb(GOLD, 1.0));
                }
                Item::Drive => {
                    tile(&mut c, r, p.scale);
                    let u = side / 42.0;
                    let (x, y) = (r.cx() + 1.5 * u, r.cy());
                    let tone = if self.drive.is_some() { DIM } else { GOLD };
                    c.polygon(&[(x - 7.0 * u, y - 9.0 * u), (x + 9.0 * u, y), (x - 7.0 * u, y + 9.0 * u)], rgb(tone, 1.0));
                }
                Item::Clock => {
                    c.fill(Rect::new(p.x + 1.0, self.slab.y + 14.0, 1.0, SLAB - 28.0), 0.0, rgb(AMBER, 0.28));
                    c.text_mid(&self.font, &self.time, p.x + p.w / 2.0 + 3.0, self.slab.cy(), 15.0, rgb(CREAM, 1.0));
                }
            }
        }
        if let Some(text) = &self.told {
            let w = self.font.width(text, 14.0) + 28.0;
            let r = Rect::new((width as f32 - w) / 2.0, self.slab.y - 46.0, w, 30.0);
            c.fill(r, 10.0, rgb(0x12100E, 0.96));
            c.outline(r, 10.0, 1.0, rgb(AMBER, 0.45));
            c.text_mid(&self.font, text, r.cx(), r.cy(), 14.0, rgb(CREAM, 1.0));
        }
        put(&self.compositor, &mut self.pool, self.glass.as_ref(), &self.qh, &mut self.bar, &c, self.slab, self.slab.grow(6.0))
    }

    fn show_panel(&mut self) -> Fallible<()> {
        let Some(sheet) = &mut self.panel else { return Ok(()) };
        if !sheet.ready() || sheet.waiting || !sheet.dirty {
            return Ok(());
        }
        sheet.dirty = false;
        let mut c = Canvas::new(sheet.size.0, sheet.size.1, sheet.scale).ok_or("no room for the panel")?;
        let slab = Rect::new(EDGE, EDGE, PANEL, sheet.size.1 as f32 - 2.0 * EDGE);
        if self.settings.halo {
            c.halo(slab, RADIUS);
        }
        if self.glass.is_none() {
            plain(&mut c, slab);
        }
        let (l, r) = (slab.x + 18.0, slab.x + PANEL - 18.0);
        let mid = |row: usize| slab.y + PAD + ROW * (row as f32 + 0.5);
        c.moon(l + 8.0, mid(0), 8.0, rgb(AMBER, 1.0));
        c.text(&self.font, "LwkOS", l + 26.0, mid(0), 16.0, rgb(GOLD, 1.0));
        c.text(&self.font, "Glass", l, mid(1), 14.0, rgb(CREAM, 1.0));
        let level = self.settings.glass.name();
        let w = self.font.width(level, 13.0) + 22.0;
        c.fill(Rect::new(r - w, mid(1) - 11.0, w, 22.0), 11.0, rgb(GOLD, 1.0));
        c.text_mid(&self.font, level, r - w / 2.0, mid(1), 13.0, rgb(ON_ACCENT, 1.0));
        for (i, (name, label)) in SWITCHES.iter().enumerate() {
            let y = mid(i + 2);
            let on = self.settings.switch(name).is_some_and(|on| *on);
            c.text(&self.font, label, l, y, 14.0, rgb(if on { CREAM } else { DIM }, 1.0));
            let track = Rect::new(r - 38.0, y - 10.5, 38.0, 21.0);
            c.fill(track, 10.5, if on { rgb(GOLD, 1.0) } else { rgb(LINE, 1.0) });
            c.dot(if on { track.x + 27.5 } else { track.x + 10.5 }, y, 7.5, rgb(if on { ON_ACCENT } else { DIM }, 1.0));
        }
        let last = SWITCHES.len() + 2;
        c.fill(Rect::new(l, mid(last) - ROW / 2.0, r - l, 1.0), 0.0, rgb(AMBER, 0.28));
        c.text(&self.font, "Shut down", l, mid(last), 14.0, rgb(CREAM, 1.0));
        put(&self.compositor, &mut self.pool, self.glass.as_ref(), &self.qh, sheet, &c, slab, slab)
    }
}

fn tile(c: &mut Canvas, r: Rect, scale: f32) {
    c.fill(r, 11.0 * scale, rgb(TILE, 0.82));
    c.outline(r.grow(-0.5), 11.0 * scale, 1.0, rgb(AMBER, 0.38));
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
    slab: Rect,
    touch: Rect,
) -> Fallible<()> {
    let surface = sheet.layer.wl_surface();
    let (w, h) = (canvas.map.width() as i32, canvas.map.height() as i32);
    let (buffer, out) = pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)?;
    canvas.copy_to(out);

    if let Some(old) = sheet.old.take() {
        old.release();
    }
    if let Some(manager) = glass.filter(|_| sheet.blur.as_ref().is_none_or(|b| b.1 != slab)) {
        // LwkGlass knows a slab by this shape: one pixel larger on every side,
        // in three pieces, where the outer two are as high as the radius.
        let (x, y, w, h, r) = (slab.x as i32 - 1, slab.y as i32 - 1, slab.w as i32 + 2, slab.h as i32 + 2, RADIUS as i32);
        let region = Region::new(compositor)?;
        region.add(x + 1, y, w - 2, r);
        region.add(x, y + r, w, h - 2 * r);
        region.add(x + 1, y + h - r, w - 2, r);
        // KWin only looks at the shape again when it gets a new object.
        let blur = manager.create(surface, qh, ());
        blur.set_region(Some(region.wl_region()));
        blur.commit();
        sheet.old = sheet.blur.replace((blur, slab)).map(|b| b.0);
    }
    let input = Region::new(compositor)?;
    input.add(touch.x as i32, touch.y as i32, touch.w as i32, touch.h as i32);
    surface.set_input_region(Some(input.wl_region()));

    surface.set_buffer_scale(sheet.scale as i32);
    surface.damage_buffer(0, 0, w, h);
    surface.frame(qh, surface.clone());
    buffer.attach_to(surface)?;
    sheet.waiting = true;
    sheet.layer.commit();
    Ok(())
}

impl CompositorHandler for Shell {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        for sheet in [Some(&mut self.back), Some(&mut self.bar), self.panel.as_mut()].into_iter().flatten() {
            if sheet.is(surface) {
                sheet.scale = factor.max(1) as u32;
                sheet.dirty = true;
            }
        }
        self.show();
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, time: u32) {
        if self.bar.is(surface) {
            self.bar.waiting = false;
            if let Some(d) = &mut self.drive {
                d.pace.frame(time);
            }
        } else if let Some(p) = self.panel.as_mut().filter(|p| p.is(surface)) {
            p.waiting = false;
        }
        self.show();
    }

    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl LayerShellHandler for Shell {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.panel.as_ref().is_some_and(|p| p.is(layer.wl_surface())) {
            self.close_panel();
        } else {
            // The screen is gone. The session starts the shell again.
            self.signal.stop();
        }
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        for sheet in [Some(&mut self.back), Some(&mut self.bar), self.panel.as_mut()].into_iter().flatten() {
            if sheet.is(layer.wl_surface()) {
                sheet.size = c.new_size;
                sheet.dirty = true;
            }
        }
        self.show();
    }
}

impl PointerHandler for Shell {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            let (x, y) = (e.position.0 as f32, e.position.1 as f32);
            let bar = self.bar.is(&e.surface);
            let panel = self.panel.as_ref().is_some_and(|p| p.is(&e.surface));
            match e.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    if matches!(e.kind, PointerEventKind::Enter { .. }) {
                        if let Some(Err(e)) = self.pointer.as_ref().map(|p| p.set_cursor(&self.conn, CursorIcon::Default)) {
                            eprintln!("no cursor: {e}");
                        }
                    }
                    if bar {
                        self.cursor = Some((x, y));
                        self.bar.dirty = true;
                    }
                    if panel {
                        self.leaves = None;
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if bar {
                        self.cursor = None;
                        self.bar.dirty = true;
                    }
                    if panel {
                        self.leaves = Some(Instant::now() + Duration::from_secs(1));
                    }
                }
                PointerEventKind::Press { button: LEFT_BUTTON, .. } => {
                    if bar {
                        self.click_bar(x, y);
                    } else if panel {
                        self.click_panel(x, y);
                    }
                }
                _ => {}
            }
        }
        self.show();
    }
}

impl SeatHandler for Shell {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            let surface = self.compositor.create_surface(qh);
            match self.seats.get_pointer_with_theme(qh, &seat, self.shm.wl_shm(), surface, ThemeSpec::default()) {
                Ok(p) => self.pointer = Some(p),
                Err(e) => eprintln!("no pointer: {e}"),
            }
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer {
            self.pointer = None;
            self.cursor = None;
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl OutputHandler for Shell {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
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
delegate_layer!(Shell);
delegate_registry!(Shell);
delegate_noop!(Shell: OrgKdeKwinBlurManager);
delegate_noop!(Shell: OrgKdeKwinBlur);

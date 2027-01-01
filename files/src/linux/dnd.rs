//! Dragging files out of the window and into it. The window library knows
//! nothing about that on Wayland, so this talks to the desktop itself, over
//! the connection the window already has.

use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, pos2};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child};

use crate::winshell::{addresses, from_addresses};

const LIST: &str = "text/uri-list";
const TEXT: [&str; 2] = ["text/plain;charset=utf-8", "text/plain"];
const LEFT_BUTTON: u32 = 0x110;

/// What is needed to start a drag from the window's own thread.
struct Tools {
    connection: Connection,
    queue: QueueHandle<Desk>,
    manager: WlDataDeviceManager,
    device: WlDataDevice,
    surface: WlSurface,
}

static TOOLS: OnceLock<Tools> = OnceLock::new();
/// The number of the last press of the left button. A drag needs it.
static PRESS: AtomicU32 = AtomicU32::new(0);
/// A drag of ours is on its way.
static OWN: AtomicBool = AtomicBool::new(false);

/// Files that hover over the window.
#[derive(Default)]
struct Incoming {
    at: Option<Pos2>,
    /// `None` while they are being read.
    paths: Option<Vec<PathBuf>>,
    own: bool,
    let_go: bool,
    /// For the next frame.
    news: Vec<Event>,
}

static IN: Mutex<Incoming> =
    Mutex::new(Incoming { at: None, paths: None, own: false, let_go: false, news: Vec::new() });

impl Incoming {
    /// Starts anew. What the window has not heard yet stays: without the end of
    /// its last drag it would believe that the button is still down.
    fn anew(&mut self, event: Option<Event>) {
        let mut news = std::mem::take(&mut self.news);
        news.extend(event);
        *self = Incoming { news, ..Default::default() };
    }
}

/// The side that listens.
struct Desk {
    ctx: egui::Context,
    seat: Option<WlSeat>,
    manager: Option<WlDataDeviceManager>,
    device: Option<WlDataDevice>,
    pointer: Option<WlPointer>,
    offer: Option<WlDataOffer>,
}

#[derive(Default)]
struct Offered {
    kinds: Mutex<Vec<String>>,
    action: AtomicU32,
}

pub fn start(cc: &eframe::CreationContext<'_>) {
    let (Ok(display), Ok(window)) = (cc.display_handle(), cc.window_handle()) else { return };
    let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(window)) = (display.as_raw(), window.as_raw()) else {
        return;
    };
    let ctx = cc.egui_ctx.clone();
    // SAFETY: the connection and the window live as long as the program: it
    // ends right after the window is closed.
    let (connection, surface) = unsafe {
        let connection = Connection::from_backend(Backend::from_foreign_display(display.display.as_ptr().cast()));
        let Ok(id) = ObjectId::from_ptr(WlSurface::interface(), window.surface.as_ptr().cast()) else { return };
        let Ok(surface) = WlSurface::from_id(&connection, id) else { return };
        (connection, surface)
    };
    let mut queue = connection.new_event_queue::<Desk>();
    let handle = queue.handle();
    connection.display().get_registry(&handle, ());
    let mut desk = Desk { ctx, seat: None, manager: None, device: None, pointer: None, offer: None };
    if queue.roundtrip(&mut desk).is_err() {
        return;
    }
    let (Some(seat), Some(manager)) = (&desk.seat, &desk.manager) else { return };
    let device = manager.get_data_device(seat, &handle, ());
    desk.device = Some(device.clone());
    let _ = TOOLS.set(Tools { connection, queue: handle, manager: manager.clone(), device, surface });
    std::thread::Builder::new()
        .name("lwk-drag".into())
        .spawn(move || while queue.blocking_dispatch(&mut desk).is_ok() {})
        .expect("spawn drag thread");
}

/// Hands files to the desktop while the button is held. `false`: it does not
/// work here.
pub fn drag_out(paths: &[PathBuf]) -> bool {
    let (Some(tools), press) = (TOOLS.get(), PRESS.load(Ordering::Relaxed)) else { return false };
    if press == 0 || paths.is_empty() || OWN.swap(true, Ordering::Relaxed) {
        return false;
    }
    let source = tools.manager.create_data_source(&tools.queue, paths.to_vec());
    source.offer(LIST.into());
    for kind in TEXT {
        source.offer(kind.into());
    }
    source.set_actions(DndAction::Copy | DndAction::Move);
    tools.device.start_drag(Some(&source), &tools.surface, None, press);
    let _ = tools.connection.flush();
    // From here on the desktop has the button, and the window never hears that
    // it was let go.
    let mut incoming = IN.lock().unwrap();
    incoming.news.push(release(pos2(-1.0, -1.0)));
    incoming.news.push(Event::PointerGone);
    true
}

fn release(pos: Pos2) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }
}

/// Files over the window right now, and whether they came from it.
pub fn hovering() -> Option<(Vec<PathBuf>, bool)> {
    let i = IN.lock().unwrap();
    i.at?;
    i.paths.clone().filter(|p| !p.is_empty()).map(|p| (p, i.own))
}

/// Gives the movements of such a drag to the window. `true`: it was let go in
/// this frame.
pub fn feed(raw: &mut egui::RawInput) -> bool {
    let mut i = IN.lock().unwrap();
    raw.events.append(&mut i.news);
    if i.let_go && i.paths.is_some() {
        let at = i.at.unwrap_or_default();
        raw.events.push(Event::PointerMoved(at));
        raw.events.push(release(at));
        return true;
    }
    false
}

/// After the frame in which they were let go.
pub fn done() {
    IN.lock().unwrap().anew(None);
}

impl Desk {
    fn change(&self, f: impl FnOnce(&mut Incoming)) {
        f(&mut IN.lock().unwrap());
        self.ctx.request_repaint();
    }

    /// Asks for the files as soon as they come over the window, so the window
    /// can show what would happen.
    fn ask(&self, connection: &Connection, offer: &WlDataOffer) {
        let mut ends = [0; 2];
        // SAFETY: two new files, each owned exactly once from here on.
        let (from, to) = unsafe {
            if libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
                return;
            }
            use std::os::fd::FromRawFd;
            (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1]))
        };
        offer.receive(LIST.into(), to.as_fd());
        let _ = connection.flush();
        drop(to);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = std::fs::File::from(from).take(16 << 20).read_to_end(&mut text);
            let paths = from_addresses(&String::from_utf8_lossy(&text));
            IN.lock().unwrap().paths = Some(paths);
            ctx.request_repaint();
        });
    }
}

impl Dispatch<WlRegistry, ()> for Desk {
    fn event(desk: &mut Self, registry: &WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, queue: &QueueHandle<Self>) {
        let wl_registry::Event::Global { name, interface, version } = event else { return };
        if interface == WlSeat::interface().name && desk.seat.is_none() {
            desk.seat = Some(registry.bind(name, version.min(5), queue, ()));
        } else if interface == WlDataDeviceManager::interface().name {
            desk.manager = Some(registry.bind(name, version.min(3), queue, ()));
        }
    }
}

impl Dispatch<WlSeat, ()> for Desk {
    fn event(desk: &mut Self, seat: &WlSeat, event: wl_seat::Event, _: &(), _: &Connection, queue: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(can) } = event {
            if can.contains(wl_seat::Capability::Pointer) && desk.pointer.is_none() {
                desk.pointer = Some(seat.get_pointer(queue, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Desk {
    fn event(_: &mut Self, _: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::Button { serial, button: LEFT_BUTTON, state: WEnum::Value(state), .. } = event {
            PRESS.store(if state == wl_pointer::ButtonState::Pressed { serial } else { 0 }, Ordering::Relaxed);
        }
    }
}

impl Dispatch<WlDataDevice, ()> for Desk {
    fn event(desk: &mut Self, _: &WlDataDevice, event: wl_data_device::Event, _: &(), connection: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_device::Event::Enter { serial, x, y, id: Some(offer), .. } => {
                let fits = offer.data::<Offered>().is_some_and(|o| o.kinds.lock().unwrap().iter().any(|k| k == LIST));
                if !fits {
                    offer.accept(serial, None);
                    offer.destroy();
                    return;
                }
                offer.accept(serial, Some(LIST.into()));
                if offer.version() >= 3 {
                    offer.set_actions(DndAction::Copy | DndAction::Move, DndAction::Copy);
                }
                let at = pos2(x as f32, y as f32);
                let own = OWN.load(Ordering::Relaxed);
                desk.change(|i| {
                    i.anew(Some(Event::PointerMoved(at)));
                    (i.at, i.own) = (Some(at), own);
                });
                desk.ask(connection, &offer);
                desk.offer = Some(offer);
            }
            wl_data_device::Event::Motion { x, y, .. } if desk.offer.is_some() => {
                let at = pos2(x as f32, y as f32);
                desk.change(|i| {
                    i.at = Some(at);
                    i.news.push(Event::PointerMoved(at));
                });
            }
            wl_data_device::Event::Leave => {
                if let Some(offer) = desk.offer.take() {
                    offer.destroy();
                    desk.change(|i| i.anew(Some(Event::PointerGone)));
                }
            }
            wl_data_device::Event::Drop => {
                let Some(offer) = desk.offer.take() else { return };
                desk.change(|i| i.let_go = true);
                let agreed = offer.data::<Offered>().is_some_and(|o| o.action.load(Ordering::Relaxed) != 0);
                let (connection, version) = (connection.clone(), offer.version());
                // Finished means: everything was read.
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        let i = IN.lock().unwrap();
                        if !i.let_go || i.paths.is_some() {
                            break;
                        }
                        drop(i);
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                    IN.lock().unwrap().paths.get_or_insert_default();
                    if agreed && version >= 3 {
                        offer.finish();
                    }
                    offer.destroy();
                    let _ = connection.flush();
                });
            }
            // What others copied. The clipboard has its own way.
            wl_data_device::Event::Selection { id: Some(offer) } => offer.destroy(),
            _ => {}
        }
    }

    event_created_child!(Desk, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, Offered::default()),
    ]);
}

impl Dispatch<WlDataOffer, Offered> for Desk {
    fn event(_: &mut Self, _: &WlDataOffer, event: wl_data_offer::Event, data: &Offered, _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_offer::Event::Offer { mime_type } => data.kinds.lock().unwrap().push(mime_type),
            wl_data_offer::Event::Action { dnd_action } => data.action.store(dnd_action.into(), Ordering::Relaxed),
            _ => {}
        }
    }
}

impl Dispatch<WlDataSource, Vec<PathBuf>> for Desk {
    fn event(desk: &mut Self, source: &WlDataSource, event: wl_data_source::Event, paths: &Vec<PathBuf>, _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                let text = if mime_type == LIST {
                    addresses(paths)
                } else {
                    paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n")
                };
                // Whoever asked may read slowly, or never.
                std::thread::spawn(move || std::fs::File::from(fd).write_all(text.as_bytes()));
            }
            wl_data_source::Event::Cancelled | wl_data_source::Event::DndFinished => {
                OWN.store(false, Ordering::Relaxed);
                source.destroy();
                desk.ctx.request_repaint();
            }
            _ => {}
        }
    }
}

delegate_noop!(Desk: ignore WlDataDeviceManager);
delegate_noop!(Desk: ignore WlSurface);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_drag_is_not_forgotten() {
        let mut i = Incoming { news: vec![release(pos2(-1.0, -1.0)), Event::PointerGone], let_go: true, ..Default::default() };
        // The same drag comes back over the window before its next frame.
        i.anew(Some(Event::PointerMoved(pos2(5.0, 5.0))));
        assert!(!i.let_go && i.news.len() == 3);
        assert!(matches!(i.news[0], Event::PointerButton { pressed: false, .. }));
        i.anew(None);
        assert_eq!(i.news.len(), 3);
    }
}

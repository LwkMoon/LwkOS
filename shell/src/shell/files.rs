//! Files that are dropped on the notch, and dragged out of it again.

use super::*;
use crate::files::{self, Held, LIST};
use smithay_client_toolkit::{
    data_device_manager::{
        DataDeviceManagerState, WritePipe,
        data_device::{DataDevice, DataDeviceHandler},
        data_offer::{DataOfferHandler, DragOffer},
        data_source::{DataSourceHandler, DragSource},
    },
    delegate_data_device,
    shm::slot::Buffer,
};
use std::os::fd::AsFd;
use std::path::PathBuf;
use wayland_client::protocol::{wl_data_device::WlDataDevice, wl_data_device_manager::DndAction, wl_data_source::WlDataSource};

/// How far the cursor moves before a click becomes a drag.
const FAR: f32 = 6.0;
const TILE_SIDE: u32 = 46;

pub(super) struct Hands {
    manager: Option<DataDeviceManagerState>,
    device: Option<DataDevice>,
    /// What is dragged out right now, and the tile under the cursor.
    source: Option<DragSource>,
    tile: Option<(wl_surface::WlSurface, Buffer)>,
    address: String,
    /// The file under the pressed button, and where that was.
    pub(super) held: Option<(usize, f32, f32)>,
    /// The number of the last press. KWin wants it as a proof.
    pub(super) serial: u32,
    /// Something hangs over the notch.
    over: bool,
}

impl Hands {
    pub(super) fn new(globals: &GlobalList, qh: &QueueHandle<Shell>) -> Self {
        let manager = DataDeviceManagerState::bind(globals, qh).ok();
        Self { manager, device: None, source: None, tile: None, address: String::new(), held: None, serial: 0, over: false }
    }

    pub(super) fn reach(&mut self, seat: &wl_seat::WlSeat, qh: &QueueHandle<Shell>) {
        if let (Some(manager), None) = (&self.manager, &self.device) {
            self.device = Some(manager.get_data_device(qh, seat));
        }
    }

    pub(super) fn offer(&self) -> Option<DragOffer> {
        self.device.as_ref().and_then(|d| d.data().drag_offer())
    }

    fn put_down(&mut self) {
        self.source = None;
        if let Some((surface, _)) = self.tile.take() {
            surface.destroy();
        }
    }
}

impl Shell {
    /// Looks at the files on a thread, then lays them on the shelf.
    pub(super) fn shelve(&self, dropped: bool, find: impl FnOnce() -> Vec<PathBuf> + Send + 'static) {
        let to = self.news.clone();
        thread::spawn(move || to.send(News::Files(find().into_iter().filter_map(Held::new).collect(), dropped)));
    }

    pub(super) fn shelved(&mut self, new: Vec<Held>, dropped: bool) {
        if dropped {
            eprintln!("lwkshell: {} files dropped on the notch", new.len());
            // Only then the other app knows that it went well. KWin throws us
            // out if nothing was agreed on.
            if let Some(offer) = self.hands.offer().filter(|o| o.dropped && o.selected_action.contains(DndAction::Copy)) {
                offer.finish();
            }
        }
        // On the page of the phone they go to the phone.
        if dropped && self.notch.tab == Tab::Phone && self.settings.phone && !new.is_empty() {
            return self.send_files(new.into_iter().map(|h| h.path).collect());
        }
        if !new.is_empty() {
            files::keep(&mut self.notch.files, new);
            files::save(&self.notch.files);
        }
        self.dirty_notch();
    }

    /// The cursor moves with the button down.
    pub(super) fn carry(&mut self, x: f32, y: f32) {
        let Some((i, ..)) = self.hands.held.filter(|(_, fx, fy)| (x - fx).hypot(y - fy) > FAR) else { return };
        self.hands.held = None;
        if let Err(e) = self.start_drag(i) {
            eprintln!("cannot drag: {e}");
        }
    }

    fn start_drag(&mut self, i: usize) -> Fallible<()> {
        let (Some(file), Some(island)) = (self.notch.files.get(i), &self.island) else { return Ok(()) };
        let (Some(manager), Some(device)) = (&self.hands.manager, &self.hands.device) else { return Ok(()) };
        let source = manager.create_drag_and_drop_source(&self.qh, [LIST], DndAction::Copy);
        let surface = self.compositor.create_surface(&self.qh);
        source.start_drag(device, island.layer.wl_surface(), Some(&surface), self.hands.serial);

        let mut c = Canvas::new(TILE_SIDE, TILE_SIDE, island.scale).ok_or("no room for the tile")?;
        crate::notch::tile(&mut c, &self.font, file, Rect::new(0.0, 0.0, TILE_SIDE as f32, TILE_SIDE as f32));
        let (w, h) = (c.map.width() as i32, c.map.height() as i32);
        let (buffer, out) = self.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)?;
        c.copy_to(out);
        surface.set_buffer_scale(island.scale as i32);
        buffer.attach_to(&surface)?;
        surface.damage_buffer(0, 0, w, h);
        surface.commit();

        let address = format!("{}\r\n", file.address());
        self.hands.put_down();
        (self.hands.source, self.hands.tile, self.hands.address) = (Some(source), Some((surface, buffer)), address);
        Ok(())
    }

    /// The button is up again. Without a drag it was a click.
    pub(super) fn open_held(&mut self) {
        if let Some(file) = self.hands.held.take().and_then(|(i, ..)| self.notch.files.get(i)) {
            spawn(Command::new("xdg-open").arg(&file.path));
            self.notch.open = false;
            self.dirty_notch();
        }
    }
}

impl DataDeviceHandler for Shell {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64, surface: &wl_surface::WlSurface) {
        let Some(offer) = self.hands.offer() else { return };
        if self.ring_enters(&offer, surface, x as f32, y as f32) {
            return self.show();
        }
        let here = self.settings.files && self.island.as_ref().is_some_and(|s| s.is(surface));
        if !(here && offer.with_mime_types(|kinds| kinds.iter().any(|k| k == LIST))) {
            return offer.accept_mime_type(offer.serial, None);
        }
        offer.accept_mime_type(offer.serial, Some(LIST.into()));
        offer.set_actions(DndAction::Copy, DndAction::Copy);
        self.hands.over = true;
        if !(self.settings.phone && self.notch.tab == Tab::Phone && crate::phone::main(&self.phone.all).is_some()) {
            self.notch.show(Tab::Files);
        }
        self.hold_notch();
        self.show();
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        if self.ring_leaves() {
            self.show();
        }
        if std::mem::take(&mut self.hands.over) {
            self.let_go(Duration::from_millis(350));
            self.show();
        }
    }

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64) {
        self.ring_moves(x as f32, y as f32);
        self.show();
    }

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        if self.ring_drops() {
            return self.show();
        }
        if !std::mem::take(&mut self.hands.over) {
            return;
        }
        self.let_go(Duration::from_secs(3));
        if let (Some(offer), Ok((mut ours, theirs))) = (self.hands.offer(), UnixStream::pair()) {
            offer.inner().receive(LIST.into(), theirs.as_fd());
            // The app gets its own copy of this end, so ours has to go.
            let sent = self.conn.flush();
            drop(theirs);
            if sent.is_ok() {
                self.shelve(true, move || {
                    let (all, links) = files::receive(&mut ours).unwrap_or_else(|e| {
                        eprintln!("cannot take what was dropped: {e}");
                        Default::default()
                    });
                    // A link out of a page: LwkGet opens with it.
                    if let (true, Some(link)) = (all.is_empty(), links.first()) {
                        spawn(Command::new("lwkget").arg(link));
                    }
                    all
                });
            }
        }
        self.show();
    }
}

impl DataOfferHandler for Shell {
    fn source_actions(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
    fn selected_action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
}

impl DataSourceHandler for Shell {
    fn accept_mime(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: Option<String>) {}

    fn send_request(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: String, to: WritePipe) {
        files::give(to, self.hands.address.clone());
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {
        self.hands.put_down();
    }

    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {
        self.hands.put_down();
    }

    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

delegate_data_device!(Shell);

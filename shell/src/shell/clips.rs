//! Hears from KWin when something is copied in any app.

use super::*;
use crate::clips;
use std::os::fd::AsFd;
use wayland_client::event_created_child;
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
};

pub(super) struct Ears {
    manager: Option<ZwlrDataControlManagerV1>,
    device: Option<ZwlrDataControlDeviceV1>,
    /// What apps offer, and the kinds of data they have of it.
    offers: Vec<(ZwlrDataControlOfferV1, Vec<String>)>,
}

impl Ears {
    /// Version 1 does not tell about text that is only marked with the mouse.
    pub(super) fn new(globals: &GlobalList, qh: &QueueHandle<Shell>) -> Self {
        let manager = globals.bind(qh, 1..=1, ()).ok();
        eprintln!("lwkshell: hears what is copied: {}", if manager.is_some() { "yes" } else { "no" });
        Self { manager, device: None, offers: Vec::new() }
    }

    pub(super) fn listen(&mut self, seat: &wl_seat::WlSeat, qh: &QueueHandle<Shell>) {
        if let (Some(manager), None) = (&self.manager, &self.device) {
            self.device = Some(manager.get_data_device(seat, qh, ()));
        }
    }
}

impl Shell {
    fn copied(&mut self, offer: &ZwlrDataControlOfferV1, kinds: &[String]) {
        let Some(kind) = clips::kind(kinds).filter(|_| self.settings.clipboard || self.settings.offer) else { return };
        let Ok((mut ours, theirs)) = UnixStream::pair() else { return };
        offer.receive(kind.into(), theirs.as_fd());
        // The app gets its own copy of this end, so ours has to go.
        let sent = self.conn.flush();
        drop(theirs);
        if sent.is_err() {
            return;
        }
        let to = self.news.clone();
        thread::spawn(move || match clips::receive(&mut ours, kind) {
            Ok(Some(clip)) => drop(to.send(News::Clip(clip))),
            Ok(None) => {}
            Err(e) => eprintln!("cannot read what was copied: {e}"),
        });
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        device: &ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_data_control_device_v1::Event;
        match event {
            Event::DataOffer { id } => shell.ears.offers.push((id, Vec::new())),
            Event::Selection { id } => {
                for (offer, kinds) in std::mem::take(&mut shell.ears.offers) {
                    if id.as_ref() == Some(&offer) {
                        shell.copied(&offer, &kinds);
                    }
                    offer.destroy();
                }
            }
            Event::Finished => {
                device.destroy();
                shell.ears.device = None;
            }
            _ => {}
        }
    }

    event_created_child!(Shell, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ZwlrDataControlOfferV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        offer: &ZwlrDataControlOfferV1,
        event: zwlr_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = event {
            if let Some((_, kinds)) = shell.ears.offers.iter_mut().find(|(o, _)| o == offer) {
                kinds.push(mime_type);
            }
        }
    }
}

delegate_noop!(Shell: ZwlrDataControlManagerV1);

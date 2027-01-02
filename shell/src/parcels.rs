//! What KDE Connect says about the files it carries. It tells that only to a desktop that offers to show it, and
//! without one nobody hears that a phone turned a file down.

use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::mpsc::Sender;
use zbus::blocking::{Connection, connection::Builder};
use zbus::object_server::ObjectServer;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const AT: &str = "/JobViewServer";

/// Something on its way to the phone.
#[derive(Clone, Debug, PartialEq)]
pub enum Parcel {
    /// How far it is, in percent.
    Moves(u32),
    /// Every file has arrived.
    There,
    /// It went wrong at this file, counted from 0.
    Failed(usize),
}

struct Server<T> {
    to: Sender<T>,
    wrap: fn(Parcel) -> T,
    /// How many there were, and the ones that are still on the bus.
    seen: Mutex<(u32, Vec<OwnedObjectPath>)>,
}

/// One errand of KDE Connect.
struct View<T> {
    to: Sender<T>,
    wrap: fn(Parcel) -> T,
    now: Mutex<Now>,
}

#[derive(Default)]
struct Now {
    /// It goes to the phone and does not come from it.
    out: bool,
    /// The number of the file that is on its way, from 1.
    file: u64,
    error: u32,
    percent: u32,
}

impl Now {
    /// How it ended.
    fn end(&self) -> Option<Parcel> {
        let at = usize::try_from(self.file.max(1) - 1).unwrap_or(0);
        self.out.then_some(if self.error == 0 { Parcel::There } else { Parcel::Failed(at) })
    }
}

impl<T> View<T> {
    fn now(&self) -> std::sync::MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[zbus::interface(name = "org.kde.kuiserver")]
impl<T: Send + 'static> Helper<T> {
    /// Whether it should open windows of its own.
    #[zbus(name = "requiresJobTracker")]
    fn requires_job_tracker(&self) -> bool {
        false
    }
}

/// Only says that somebody is here.
struct Helper<T>(std::marker::PhantomData<fn() -> T>);

#[zbus::interface(name = "org.kde.JobViewServer")]
impl<T: Send + 'static> Server<T> {
    #[zbus(name = "requestView")]
    async fn request_view(
        &self,
        _app: String,
        _icon: String,
        _can: i32,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let (path, old) = {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            seen.0 += 1;
            let path =
                OwnedObjectPath::try_from(format!("{AT}/JobView_{}", seen.0)).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
            // The last few may still be busy.
            let old: Vec<_> = if seen.1.len() > 8 { seen.1.drain(..4).collect() } else { Vec::new() };
            seen.1.push(path.clone());
            (path, old)
        };
        for gone in old {
            let _ = server.remove::<View<T>, _>(gone).await;
        }
        server.at(&path, View { to: self.to.clone(), wrap: self.wrap, now: Mutex::default() }).await?;
        Ok(path)
    }
}

#[zbus::interface(name = "org.kde.JobViewV2")]
impl<T: Send + 'static> View<T> {
    #[zbus(name = "terminate")]
    fn terminate(&self, _why: String) {
        if let Some(end) = self.now().end() {
            let _ = self.to.send((self.wrap)(end));
        }
    }
    #[zbus(name = "setError")]
    fn set_error(&self, code: u32) {
        self.now().error = code;
    }
    #[zbus(name = "setInfoMessage")]
    fn set_info_message(&self, text: String) {
        self.now().out = text.starts_with("Sending");
    }
    #[zbus(name = "setProcessedAmount")]
    fn set_processed_amount(&self, amount: u64, unit: String) {
        if unit == "files" {
            self.now().file = amount;
        }
    }
    #[zbus(name = "setPercent")]
    fn set_percent(&self, percent: u32) {
        let mut now = self.now();
        // It says each of them many times, and every tenth is enough to see that it moves.
        if now.out && percent / 10 != now.percent / 10 && percent < 100 {
            let _ = self.to.send((self.wrap)(Parcel::Moves(percent)));
        }
        now.percent = percent;
    }
    #[zbus(name = "setTotalAmount")]
    fn set_total_amount(&self, _amount: u64, _unit: String) {}
    #[zbus(name = "setSuspended")]
    fn set_suspended(&self, _on: bool) {}
    #[zbus(name = "setSpeed")]
    fn set_speed(&self, _bytes: u64) {}
    #[zbus(name = "setDescriptionField")]
    fn set_description_field(&self, _number: u32, _name: String, _value: String) -> bool {
        true
    }
    #[zbus(name = "clearDescriptionField")]
    fn clear_description_field(&self, _number: u32) {}
    #[zbus(name = "setDestUrl")]
    fn set_dest_url(&self, _url: OwnedValue) {}
}

/// Listens for as long as the connection lives.
pub fn listen<T: Send + 'static>(to: Sender<T>, wrap: fn(Parcel) -> T) -> zbus::Result<Connection> {
    Builder::session()?
        .serve_at(AT, Helper::<T>(std::marker::PhantomData))?
        .serve_at(AT, Server { to, wrap, seen: Mutex::default() })?
        .name("org.kde.kuiserver")?
        .name("org.kde.JobViewServer")?
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_it_ends() {
        let now = |out, file, error| Now { out, file, error, percent: 0 }.end();
        assert_eq!(
            (now(true, 1, 0), now(true, 1, 102), now(true, 3, 102)),
            (Some(Parcel::There), Some(Parcel::Failed(0)), Some(Parcel::Failed(2)))
        );
        // From the phone, and one that ended before the first file.
        assert_eq!((now(false, 1, 102), now(true, 0, 102)), (None, Some(Parcel::Failed(0))));
    }
}

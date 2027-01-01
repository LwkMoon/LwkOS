//! LwkAsk: when an app wants to change the system, polkit asks here who is sitting at the PC.
//!
//! What waits in the background is small and knows no passwords. The window is a process of its
//! own, and so is the part that checks: that is polkit's own helper, which alone may say yes.

mod android;
mod card;
mod links;
mod open;
mod window;

#[path = "../../shell/src/tint.rs"]
mod tint;

use futures_channel::oneshot;
use serde_json::json;
use std::collections::HashMap;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;
use zbus::zvariant::{OwnedValue, Value};

const HERE: &str = "/io/github/lwkmoon/LwkAsk";
const POLKIT: &str = "org.freedesktop.PolicyKit1";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    Cancelled(String),
    Failed(String),
}

/// The windows that are open, by the cookie of what they are for.
#[derive(Default)]
struct Agent {
    open: Arc<Mutex<HashMap<String, Child>>>,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    async fn begin_authentication(
        &self,
        _action: String,
        message: String,
        _icon: String,
        details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> Result<(), Error> {
        let ids: Vec<u32> = identities.iter().filter(|i| i.0 == "unix-user").filter_map(|i| u32::try_from(i.1.get("uid")?).ok()).collect();
        let users = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        let me = std::env::var("USER").unwrap_or_default();
        let user = pick(&users, &ids, &me).ok_or_else(|| Error::Failed("nobody here may do that".into()))?;
        let words = json!({ "message": message, "user": user, "app": app(&details), "cookie": cookie }).to_string();
        let mut child = std::env::current_exe()
            .and_then(|me| Command::new(me).arg("window").stdin(Stdio::piped()).stdout(Stdio::null()).spawn())
            .map_err(|e| Error::Failed(e.to_string()))?;
        if let Some(mut to) = child.stdin.take() {
            to.write_all(words.as_bytes()).map_err(|e| Error::Failed(e.to_string()))?;
        }
        self.open.lock().unwrap_or_else(PoisonError::into_inner).insert(cookie.clone(), child);
        let (done, answer) = oneshot::channel();
        let open = self.open.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(60));
                let mut all = open.lock().unwrap_or_else(PoisonError::into_inner);
                let good = match all.get_mut(&cookie).map(Child::try_wait) {
                    Some(Ok(None)) => continue,
                    Some(Ok(Some(code))) => code.success(),
                    _ => false,
                };
                all.remove(&cookie);
                let _ = done.send(good);
                return;
            }
        });
        if answer.await == Ok(true) { Ok(()) } else { Err(Error::Cancelled("not now".into())) }
    }

    async fn cancel_authentication(&self, cookie: String) {
        if let Some(child) = self.open.lock().unwrap_or_else(PoisonError::into_inner).get_mut(&cookie) {
            let _ = child.kill();
        }
    }
}

/// Whose password it takes: yours if it may be yours, or the first one that is allowed.
fn pick(users: &str, ids: &[u32], me: &str) -> Option<String> {
    let people = users.lines().filter_map(|l| {
        let mut parts = l.split(':');
        Some((parts.next()?, parts.nth(1)?.parse::<u32>().ok()?))
    });
    let allowed: Vec<(&str, u32)> = people.filter(|p| ids.contains(&p.1)).collect();
    allowed
        .iter()
        .find(|p| p.0 == me)
        .or_else(|| allowed.iter().min_by_key(|p| ids.iter().position(|i| *i == p.1)))
        .map(|p| p.0.to_string())
}

/// What the program is called that wants it.
fn app(details: &HashMap<String, String>) -> String {
    let id = ["polkit.subject-pid", "polkit.caller-pid"].iter().find_map(|k| details.get(*k)).and_then(|p| p.parse::<u32>().ok());
    id.and_then(|id| std::fs::read_to_string(format!("/proc/{id}/comm")).ok()).unwrap_or_default().trim().to_string()
}

/// Tells polkit that questions for this login come here.
fn register(bus: &zbus::blocking::Connection) -> Result<(), String> {
    let id = std::env::var("XDG_SESSION_ID").map_err(|_| "this is not a login")?;
    let who = ("unix-session", HashMap::from([("session-id", Value::from(id))]));
    let language = std::env::var("LANG").unwrap_or_else(|_| "C".into());
    bus.call_method(
        Some(POLKIT),
        "/org/freedesktop/PolicyKit1/Authority",
        Some("org.freedesktop.PolicyKit1.Authority"),
        "RegisterAuthenticationAgent",
        &(who, language, HERE),
    )
    .map(drop)
    .map_err(|e| e.to_string())
}

fn serve() -> Result<(), String> {
    let bus = zbus::blocking::connection::Builder::system()
        .and_then(|b| b.serve_at(HERE, Agent::default()))
        .and_then(zbus::blocking::connection::Builder::build)
        .map_err(|e| e.to_string())?;
    let names = zbus::blocking::fdo::DBusProxy::new(&bus).map_err(|e| e.to_string())?;
    let changes = names.receive_name_owner_changed_with_args(&[(0, POLKIT)]).map_err(|e| e.to_string())?;
    register(&bus)?;
    println!("asks for passwords here");
    // polkit may restart, for example in an update, and has forgotten everybody then.
    for change in changes {
        if change.args().is_ok_and(|a| a.new_owner().is_some()) {
            if let Err(e) = register(&bus) {
                eprintln!("lwkask: {e}");
            }
        }
    }
    Ok(())
}

fn main() {
    let mut words = std::env::args_os().skip(1);
    match words.next().as_deref().and_then(|w| w.to_str()) {
        Some("window") => window::run(),
        Some("remove") => open::remove(),
        Some("open") => open::run(words.next().unwrap_or_default().as_ref()),
        _ => {}
    }
    if let Err(e) = serve() {
        eprintln!("lwkask: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_password() {
        let users =
            "root:x:0:0:root:/root:/bin/bash\nmoon:x:1000:1000:Moon,,,:/home/moon:/bin/bash\nguest:x:1001:1001::/home/guest:/bin/bash\n";
        assert_eq!(pick(users, &[0, 1000], "moon").as_deref(), Some("moon"));
        assert_eq!(pick(users, &[1000, 0], "guest").as_deref(), Some("moon"));
        assert_eq!(pick(users, &[0], "moon").as_deref(), Some("root"));
        assert_eq!(pick(users, &[7], "moon"), None);
    }

    #[test]
    fn who_wants_it() {
        let me = std::process::id().to_string();
        assert!(!app(&HashMap::from([("polkit.subject-pid".to_string(), me)])).is_empty());
        assert_eq!(app(&HashMap::from([("polkit.subject-pid".to_string(), "../1".to_string())])), "");
        assert_eq!(app(&HashMap::new()), "");
    }
}

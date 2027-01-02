//! What the desktop does with the phone, and answers that are typed into the notch.

use super::*;
use crate::mirror;
use crate::notch::Deed;
use crate::phone::{self, Order as Wanted, Phone, Told};

/// The phone as the desktop knows it.
pub(super) struct Link {
    orders: mpsc::Sender<Wanted>,
    wish: phone::Wish,
    pub(super) all: Vec<Phone>,
    /// Its screen is on the way.
    opens: bool,
    /// The window that had the keyboard before somebody typed here.
    front: Option<String>,
}

impl Link {
    pub(super) fn new(news: &Sender<News>) -> Self {
        let (orders, heard) = mpsc::channel();
        let (to, own) = (news.clone(), orders.clone());
        thread::spawn(move || phone::watch(&heard, &own, move |told| to.send(News::Phone(told)).is_ok()));
        Self { orders, wish: phone::Wish::default(), all: Vec::new(), opens: false, front: None }
    }
    fn say(&self, order: Wanted) {
        let _ = self.orders.send(order);
    }
}

impl Shell {
    /// Hands the switches on, if they changed.
    pub(super) fn fit_phone(&mut self) {
        let s = &self.settings;
        let wish = phone::Wish {
            on: s.phone,
            notes: s.phone_notes,
            clip: s.phone_clip,
            files: s.phone_files,
            pause: s.phone_pause,
            pad: s.phone_pad,
        };
        if wish != std::mem::replace(&mut self.phone.wish, wish) {
            self.phone.say(Wanted::Wish(wish));
        }
    }

    pub(super) fn hear_phone(&mut self, told: Told) {
        match told {
            Told::Phones(all) => self.phone.all = all,
            Told::Came(file) => self.pop(Pop::Came(file)),
            Told::Says(text) => self.pop(Pop::Phone(text)),
        }
        self.dirty_notch();
    }

    /// How it went with its screen. Nothing to say means that the window is there.
    pub(super) fn hear_mirror(&mut self, said: Option<String>, over: bool) {
        self.phone.opens &= !over;
        if let Some(text) = said {
            self.pop(Pop::Phone(text));
        }
    }

    /// From `lwk phone ...`.
    pub(super) fn hear_phone_word(&mut self, word: &str) {
        let (what, rest) = word.split_once(' ').unwrap_or((word, ""));
        let id = || rest.to_string();
        match what {
            "ring" => self.with_phone(Deed::Ring),
            "paste" => self.with_phone(Deed::Paste),
            "files" => self.with_phone(Deed::Files),
            "screen" => self.with_phone(Deed::Screen),
            "link" => self.with_phone(Deed::Link(id())),
            "unlink" => self.with_phone(Deed::Unlink(id())),
            "send" => self.send_files(vec![rest.into()]),
            _ if !self.settings.phone => self.pop(Pop::Phone("Switch your phone on in LwkSettings first".into())),
            _ => {
                self.notch.show(Tab::Phone);
                self.phone.say(Wanted::Look);
                if !self.notch.open {
                    self.toggle_notch();
                }
            }
        }
        self.dirty_notch();
    }

    pub(super) fn send_files(&mut self, files: Vec<PathBuf>) {
        let Some(phone) = phone::main(&self.phone.all) else {
            return self.pop(Pop::Phone("Your phone is not here right now".into()));
        };
        let text =
            if files.len() == 1 { "On its way to your phone".into() } else { format!("{} files on their way to your phone", files.len()) };
        self.phone.say(Wanted::Send(phone.id.clone(), files));
        self.pop(Pop::Phone(text));
    }

    pub(super) fn with_phone(&mut self, deed: Deed) {
        // Linking happens in the notch, everything else answers under it.
        if !matches!(deed, Deed::Link(_) | Deed::Unlink(_)) {
            self.notch.open = false;
        }
        let here = phone::main(&self.phone.all).map(|p| p.id.clone());
        match (deed, here) {
            (Deed::Link(id), _) => self.phone.say(Wanted::Link(id)),
            (Deed::Unlink(id), _) => self.phone.say(Wanted::Unlink(id)),
            (Deed::Setup, _) => drop(spawn(Command::new("lwksettings").arg("phone"))),
            (Deed::Screen, _) => self.show_phone(),
            (_, None) => self.pop(Pop::Phone("Your phone is not here right now".into())),
            (Deed::Ring, Some(id)) => {
                self.phone.say(Wanted::Ring(id));
                self.pop(Pop::Phone("It rings until you tap it".into()));
            }
            (Deed::Paste, Some(id)) => {
                self.phone.say(Wanted::Paste(id));
                self.pop(Pop::Phone("What you copied is on your phone now".into()));
            }
            (Deed::Files, Some(_)) => {
                let to = self.news.clone();
                thread::spawn(move || match phone::pick_files() {
                    Ok(files) if !files.is_empty() => drop(to.send(News::ToPhone(files))),
                    Ok(_) => {}
                    Err(e) => eprintln!("no window to pick files: {e}"),
                });
            }
        }
    }

    /// Opens its screen in a window. That takes a moment, and perhaps a tap on the phone.
    fn show_phone(&mut self) {
        // It is there already, perhaps under others.
        if let Some((i, _)) = self.windows_of("lwkphone").last() {
            return self.windows[*i].handle.set_state(ACTIVE | MINIMIZED, ACTIVE);
        }
        if std::mem::replace(&mut self.phone.opens, true) {
            return;
        }
        let name = phone::main(&self.phone.all).map(|p| p.name.clone()).unwrap_or_default();
        let wish = mirror::Wish { name, sound: self.settings.phone_sound, dark: self.settings.phone_dark };
        let to = self.news.clone();
        thread::spawn(move || {
            let went = mirror::open(None, &wish, |text| drop(to.send(News::Mirror(Some(text.into()), false))));
            let _ = to.send(News::Mirror(went.err(), true));
        });
        self.pop(Pop::Phone("Opening its screen".into()));
    }

    /// The field under a message takes the keyboard.
    pub(super) fn start_typing(&mut self, id: u32) {
        let known = self.notch.notices.iter().find(|n| n.id == id).cloned();
        if let Some(notice) = known {
            self.notch.pop = Some(Pop::Notice(notice));
        }
        if !matches!(&self.notch.pop, Some(Pop::Notice(n)) if n.id == id) || self.notch.typing.is_some() {
            return;
        }
        self.notch.open = false;
        self.notch.typing = Some(String::new());
        self.hold_pop();
        self.phone.front = self.windows.iter().find(|w| w.about.active()).map(|w| w.uuid.clone());
        if let Some(sheet) = &self.island {
            sheet.layer.set_layer(Layer::Overlay);
            sheet.layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            sheet.layer.commit();
        }
        self.dirty_notch();
    }

    /// Gives the keyboard back to where it was.
    pub(super) fn stop_typing(&mut self) {
        if self.notch.typing.take().is_none() {
            return;
        }
        if let Some(sheet) = &self.island {
            sheet.layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            sheet.layer.commit();
        }
        self.level();
        let front = self.phone.front.take();
        // Unless somebody has gone somewhere else by now.
        if let Some(w) =
            self.windows.iter().find(|w| front.as_ref() == Some(&w.uuid)).filter(|_| !self.windows.iter().any(|w| w.about.active()))
        {
            w.handle.set_state(ACTIVE, ACTIVE);
        }
        self.let_pop_go();
        self.dirty_notch();
    }

    pub(super) fn send_answer(&mut self) {
        let Some(Pop::Notice(notice)) = &self.notch.pop else { return };
        let (id, text) = (notice.id, self.notch.typing.as_deref().unwrap_or("").trim().to_string());
        if text.is_empty() {
            return;
        }
        if let Some(voice) = &self.voice {
            voice.replied(id, &text);
        }
        self.stop_typing();
        self.answer(id, None);
    }

    pub(super) fn press_answer(&mut self, event: &KeyEvent) {
        let copied = || self.notch.clips.iter().find_map(|c| if let crate::clips::Clip::Text(t) = c { Some(t.clone()) } else { None });
        let more = match event.keysym {
            Keysym::Escape => return self.stop_typing(),
            Keysym::Return | Keysym::KP_Enter => return self.send_answer(),
            Keysym::BackSpace => {
                if let Some(text) = &mut self.notch.typing {
                    let word = self.modifiers.ctrl || self.modifiers.logo;
                    text.pop();
                    while word && text.chars().last().is_some_and(|c| !c.is_whitespace()) {
                        text.pop();
                    }
                }
                return self.dirty_notch();
            }
            Keysym::v | Keysym::V if self.modifiers.ctrl || self.modifiers.logo => copied().unwrap_or_default(),
            _ if self.modifiers.ctrl || self.modifiers.alt || self.modifiers.logo => return,
            _ => event.utf8.clone().unwrap_or_default(),
        };
        if let Some(text) = &mut self.notch.typing {
            let room = 2000usize.saturating_sub(text.chars().count());
            text.extend(more.chars().map(|c| if c == '\n' { ' ' } else { c }).filter(|c| !c.is_control()).take(room));
        }
        self.dirty_notch();
    }
}

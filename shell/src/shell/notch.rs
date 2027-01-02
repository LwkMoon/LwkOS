//! The notch on the screen: when it opens, hides and drops something down.

use super::*;
use crate::air::{self, Air};
use crate::frames::{Frames, LOOK, may_be_game};
use crate::menu::Side;
use crate::music;
use crate::notch::{Ask, HEIGHT, Mind, Press, Shown, WIDTH};
use crate::notices::{Notice, Said};
use crate::settings::NOTCH_PAGE;
use crate::settings::PLAYS;
use crate::today::{self, Told, Wish};

/// How long the cursor rests on it before it opens.
const HOVER: Duration = Duration::from_millis(120);
/// The same at the edge of the screen while a window is in the way.
const DWELL: Duration = Duration::from_millis(250);
/// How long it stays open when the cursor has left it.
const LEAVE: Duration = Duration::from_millis(350);
const WAVE: Duration = Duration::from_millis(40);
/// The number of the message about the empty battery. No app gets that high.
const EMPTY: u32 = u32::MAX;
/// The last of a thousand numbers for builds. Notices of apps count from 1.
const BUILT: u32 = EMPTY - 1;

/// So long he is believed to be at something without saying so again.
const BUSY: Duration = Duration::from_secs(100);

/// What the notch waits for.
#[derive(Default)]
pub(super) struct Dates {
    opens: Option<Instant>,
    shuts: Option<Instant>,
    /// The pop-up leaves.
    ends: Option<Instant>,
}

impl Shell {
    /// Makes its window. It has to be younger than the menu bar to lie over it.
    pub(super) fn fit_notch(&mut self) {
        if !self.settings.clipboard {
            self.notch.clips.clear();
        }
        if !self.notch.tab.exists(self.settings.clipboard, self.settings.files, self.settings.today, self.settings.phone) {
            self.notch.show(Tab::Home);
        }
        if self.island.is_none() {
            let surface = self.compositor.create_surface(&self.qh);
            let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Top, Some("dock"), self.main.as_ref());
            layer.set_anchor(Anchor::TOP);
            layer.set_size(WIDTH, HEIGHT);
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();
            self.island = Some(Sheet::new(layer));
        }
    }

    pub(super) fn dirty_notch(&mut self) {
        if let Some(sheet) = &mut self.island {
            sheet.dirty = true;
        }
    }

    /// Calls `look_at_dates` when it is time.
    fn at(&mut self, wait: Duration) -> Option<Instant> {
        let timer = Timer::from_duration(wait + Duration::from_millis(2));
        let set = self.handle.insert_source(timer, |_, _, shell: &mut Shell| {
            shell.look_at_dates();
            shell.show();
            TimeoutAction::Drop
        });
        set.ok().map(|_| Instant::now() + wait)
    }

    fn look_at_dates(&mut self) {
        let due = |date: &mut Option<Instant>| date.take_if(|d| *d <= Instant::now()).is_some();
        if due(&mut self.dates.opens) && self.settings.notch {
            if self.notch.away {
                self.peek = true;
                // Resting on it a little longer opens it.
                self.dates.opens = self.at(DWELL);
            } else {
                self.notch.open = true;
                self.notch.pop = None;
                if self.notch.tab == Tab::Notices {
                    self.notch.unread = 0;
                }
            }
        }
        if due(&mut self.dates.shuts) {
            (self.notch.open, self.peek) = (false, false);
        }
        if due(&mut self.dates.ends) {
            self.notch.pop = None;
        }
        self.dirty_notch();
    }

    /// Whether a window is in the way. Under the menu bar there is always room.
    fn covered(&self) -> bool {
        let mid = self.back.size.0 as i32 / 2;
        self.settings.auto_hide && !self.settings.top_bar && self.windows.iter().any(|w| w.about.covers(mid - 150, mid + 150, 28))
    }

    /// Over a game and under a question it lies over everything.
    pub(super) fn level(&self) {
        if let Some(sheet) = &self.island {
            let over = self.notch.ask.is_some() || self.notch.typing.is_some() || self.frames.is_some() || self.notch.live();
            sheet.layer.set_layer(if over { Layer::Overlay } else { Layer::Top });
            sheet.layer.commit();
        }
    }

    fn game(&self) -> bool {
        self.windows.iter().any(|w| w.about.fills() && may_be_game(&w.about.app))
    }

    fn plays(&self) -> bool {
        self.settings.fps && self.game()
    }

    /// Game mode: notifications wait, the screen stays on, and the PC gives what it has.
    fn game_mode(&mut self) {
        let on = self.settings.gaming && self.game();
        if PLAYS.swap(on, Ordering::Relaxed) != on {
            eprintln!("lwkshell: game mode {}", if on { "begins" } else { "ends" });
            self.settings.apply_power();
        }
    }

    /// Starts to count when a game fills the screen, and stops after it.
    fn count(&mut self) {
        if self.frames.is_some() || self.island.is_none() || !self.plays() {
            return;
        }
        let set = self.handle.insert_source(Timer::from_duration(LOOK), |_, _, shell: &mut Shell| {
            let plays = shell.plays();
            let style = shell.settings.fps_style;
            let meter = shell.frames.as_mut().filter(|_| plays).and_then(|f| f.look(style));
            shell.notch.measure(&shell.font, meter);
            if !plays {
                shell.frames = None;
                shell.level();
            }
            shell.dirty_notch();
            shell.show();
            if plays { TimeoutAction::ToDuration(LOOK) } else { TimeoutAction::Drop }
        });
        if set.is_ok() {
            self.frames = Some(Frames::new());
            self.level();
        }
    }

    pub(super) fn show_notch(&mut self) -> Fallible<()> {
        self.game_mode();
        self.count();
        if self.notch.typing.is_some() && !matches!(self.notch.pop, Some(Pop::Notice(_))) {
            self.stop_typing();
        }
        let Some(mut sheet) = self.island.take() else { return Ok(()) };
        let result = self.draw_notch(&mut sheet);
        self.island = Some(sheet);
        result
    }

    fn draw_notch(&mut self, sheet: &mut Sheet) -> Fallible<()> {
        if !sheet.ready() || sheet.waiting {
            return Ok(());
        }
        // His question comes back after whatever was in front of it.
        if let (false, None, Some(ask)) = (self.notch.open, &self.notch.pop, &self.notch.ask) {
            self.notch.pop = Some(Pop::Ask(ask.clone()));
            sheet.dirty = true;
        }
        let busy = self.notch.open || self.notch.pop.is_some() || self.peek || self.notch.meter.is_some() || self.notch.live();
        let away = !busy && (!self.settings.notch || self.covered());
        sheet.dirty |= away != self.notch.away;
        self.notch.away = away;
        let track = self.track.is_some();
        // After a rest the first step is a short one.
        let dt = if self.gliding { self.glided.elapsed().as_secs_f32().min(0.05) } else { 1.0 / 60.0 };
        self.glided = Instant::now();
        let moves = self.notch.step(dt, track);
        if !(sheet.dirty || moves || self.gliding) {
            return Ok(());
        }
        (self.gliding, sheet.dirty) = (moves, false);
        let shown = Shown {
            font: &self.font,
            shelf: &self.shelf,
            track: self.track.as_ref(),
            time: &self.time,
            quiet: self.settings.quiet,
            wave: self.settings.wave,
            halo: self.settings.halo,
            clipboard: self.settings.clipboard,
            files: self.settings.files,
            today: self.settings.today,
            weather: self.weather.as_ref(),
            github: &self.settings.github,
            year: &self.year,
            city: self.settings.place.is_some(),
            phones: self.settings.phone.then_some(&self.phone.all[..]),
        };
        let c = self.notch.draw(&shown, sheet.scale).ok_or("no room for the notch")?;
        // What was there has to go as well.
        let (now, before) = (self.notch.area(), std::mem::replace(&mut self.area, self.notch.area()));
        let left = now.x.min(before.x);
        let changed = Rect::new(left, 0.0, (now.x + now.w).max(before.x + before.w) - left, now.h.max(before.h));
        put(&self.compositor, &mut self.pool, None, &self.qh, sheet, &c, Shape::Strip(now), self.notch.touch(), Some(changed))?;
        self.start_wave();
        Ok(())
    }

    fn waves(&self) -> bool {
        self.settings.wave
            && (self.notch.mind.is_some() || self.track.as_ref().is_some_and(|t| t.playing))
            && !(self.notch.open || self.notch.away || self.notch.pop.is_some())
            && (self.notch.meter.is_none() || self.notch.mind.is_some())
    }

    fn start_wave(&mut self) {
        if self.waving || !self.waves() {
            return;
        }
        let set = self.handle.insert_source(Timer::from_duration(WAVE), |_, _, shell: &mut Shell| {
            shell.waving = shell.waves();
            if !shell.waving {
                return TimeoutAction::Drop;
            }
            shell.dirty_notch();
            shell.show();
            TimeoutAction::ToDuration(WAVE)
        });
        self.waving = set.is_ok();
    }

    /// Once a second.
    pub(super) fn tick_notch(&mut self) {
        let (came, left) = self.pads.news();
        if self.settings.pads {
            for (pad, on) in left.iter().map(|p| (p, false)).chain(came.iter().map(|p| (p, true))) {
                self.pop(Pop::Pad(pad.name.clone(), on, pad.battery().filter(|_| on)));
            }
        }
        if let Some(pop) = self.notch.time_is_up() {
            self.pop(pop);
        }
        if self.notch.mind.as_ref().is_some_and(|m| m.2.elapsed() > BUSY) {
            self.notch.mind = None;
            self.level();
            self.dirty_notch();
        }
        if self.notch.open || self.notch.timer.runs() {
            self.dirty_notch();
        }
    }

    /// The buddy has a question, or none any more. It lies over everything, a film as well.
    pub(super) fn hear_ask(&mut self, told: &str) {
        let v: serde_json::Value = serde_json::from_str(told).unwrap_or_default();
        let text = |k: &str| v[k].as_str().unwrap_or("");
        self.notch.ask =
            (!text("id").is_empty()).then(|| Ask::new(&self.font, text("id"), text("title"), text("text"), v["later"] == true));
        if let Some(ask) = &mut self.notch.ask {
            ask.say = v["say"] == true;
        }
        if matches!(self.notch.pop, Some(Pop::Ask(_))) {
            self.notch.pop = None;
        }
        self.level();
        if self.notch.ask.is_some() {
            (self.notch.open, self.notch.pop, self.dates) = (false, None, Dates::default());
            self.sound(crate::sounds::Sound::Notice);
            // Its buttons wake up a little later.
            self.dates.ends = None;
            self.dates.shuts = self.at(Ask::PAUSE);
        }
        self.dirty_notch();
    }

    /// What he is doing: listening, thinking, or working in an app.
    pub(super) fn hear_mind(&mut self, told: &str) {
        let (word, place) = told.split_once(' ').unwrap_or((told, ""));
        self.notch.mind = Mind::parse(word).map(|m| (m, place.chars().take(40).collect(), Instant::now()));
        self.level();
        self.dirty_notch();
    }

    fn say(&mut self, yes: Option<bool>) {
        if self.notch.ask.as_ref().is_none_or(|a| !a.ready()) {
            return;
        }
        let Some(ask) = self.notch.ask.take() else { return };
        self.notch.pop = None;
        self.level();
        let word = match yes {
            Some(true) => "yes",
            Some(false) => "no",
            None => "later",
        };
        super::spawn(Command::new("lwkbuddy").arg(format!("card {word} {}", ask.id)));
    }

    pub(super) fn pop(&mut self, pop: Pop) {
        // Never while somebody uses the open notch.
        if self.notch.open && self.notch.cursor.is_some() {
            return;
        }
        let quiet = self.settings.quiet || PLAYS.load(Ordering::Relaxed);
        let allowed = match &pop {
            Pop::Notice(n) if n.id == EMPTY => true,
            Pop::Notice(_) => self.settings.notices && !quiet,
            Pop::Battery(percent, false) if *percent <= 20 => self.settings.pops,
            Pop::Timer(_) => true,
            p => self.settings.pops && (p.own() || !quiet),
        };
        // The answer to a key does not push away a message.
        let taken = self.notch.typing.is_some()
            || self.notch.ask.is_some() && !matches!(&pop, Pop::Notice(n) if n.id == EMPTY)
            || matches!(&self.notch.pop, Some(Pop::Notice(n)) if n.urgent) && !matches!(pop, Pop::Notice(_));
        if !allowed || taken {
            return;
        }
        self.sound_of(&pop);
        self.dates.ends = pop.stays().and_then(|d| self.at(d));
        self.notch.open = false;
        self.notch.pop = Some(pop);
        self.dirty_notch();
    }

    pub(super) fn point_notch(&mut self, at: Option<(f32, f32)>) {
        let before = self.notch.cursor;
        if at == before {
            return;
        }
        self.notch.cursor = at;
        let clickable = self.notch.pop.as_ref().is_some_and(Pop::clickable);
        match (at, before) {
            (Some(_), None) => {
                self.dates.shuts = None;
                if clickable {
                    self.dates.ends = None;
                } else if !self.notch.open && !self.notch.live() {
                    self.dates.opens = self.at(if self.notch.away { DWELL } else { HOVER });
                }
            }
            (None, _) => {
                self.dates.opens = None;
                if self.notch.open || self.peek {
                    self.dates.shuts = self.at(LEAVE);
                }
                if clickable && self.notch.typing.is_none() && self.notch.pop.as_ref().is_some_and(|p| p.stays().is_some()) {
                    self.dates.ends = self.at(Duration::from_secs(2));
                }
            }
            _ => {}
        }
        if self.notch.open || clickable || at.is_none() {
            self.dirty_notch();
        }
    }

    /// Opens it for something that hangs over it.
    pub(super) fn hold_notch(&mut self) {
        (self.notch.open, self.notch.pop) = (true, None);
        self.dates = Dates::default();
        self.dirty_notch();
    }

    /// A pop-up stays while somebody is at it, and leaves soon after.
    pub(super) fn hold_pop(&mut self) {
        self.dates = Dates::default();
    }
    pub(super) fn let_pop_go(&mut self) {
        self.dates.ends = self.at(Duration::from_secs(4));
    }

    /// Closes it a little later.
    pub(super) fn let_go(&mut self, after: Duration) {
        self.dates.shuts = self.at(after);
        self.dirty_notch();
    }

    /// From a key or from `lwk`. It closes by itself if nobody goes there.
    pub(super) fn toggle_notch(&mut self) {
        self.notch.open = !self.notch.open;
        self.notch.pop = None;
        self.dates = Dates::default();
        if self.notch.open {
            self.dates.shuts = self.at(Duration::from_secs(8));
        }
        self.dirty_notch();
    }

    pub(super) fn click_notch(&mut self, x: f32, y: f32, button: u32) {
        if button == RIGHT_BUTTON {
            self.notch.open = false;
            return self.toggle(Kind::Switches(NOTCH_PAGE));
        }
        // While he listens all the time, one click is enough to end it.
        if self.notch.live() && !self.notch.open && self.notch.pop.is_none() {
            super::spawn(Command::new("lwkbuddy").arg("live:off"));
            return;
        }
        let Some(press) = self.notch.under(x, y).filter(|_| self.notch.open || self.notch.pop.is_some()) else {
            if !self.notch.open && self.settings.notch {
                (self.notch.open, self.notch.pop) = (true, None);
            }
            return self.dirty_notch();
        };
        self.dirty_notch();
        // Everything that leaves takes its answer with it.
        if press == Press::Clear {
            let ids: Vec<u32> = self.notch.notices.iter().map(|n| n.id).collect();
            ids.into_iter().for_each(|id| self.answer(id, None));
        }
        if press == Press::Tab(Tab::Phone) {
            self.hear_phone_word("");
        }
        if self.notch.press(&press) {
            if matches!(press, Press::Unshelve(_) | Press::UnshelveAll) {
                crate::files::save(&self.notch.files);
            }
            return;
        }
        match press {
            Press::Say(yes) if button == LEFT_BUTTON => self.say(yes),
            Press::Quiet => {
                self.settings.quiet = !self.settings.quiet;
                self.save();
            }
            Press::Switches => {
                self.notch.open = false;
                self.open(Kind::Switches(NOTCH_PAGE));
            }
            Press::Back => self.play("Previous"),
            Press::Play => self.play("PlayPause"),
            Press::Next => self.play("Next"),
            Press::Seek(to) => {
                if let Some(track) = &mut self.track {
                    let to = track.length * f64::from(to);
                    music::seek(track, to);
                }
            }
            Press::Write(id) => self.start_typing(id),
            Press::Send(_) => self.send_answer(),
            Press::Phone(deed) => self.with_phone(deed),
            Press::Notice(id) if self.notch.can_answer(id) => self.start_typing(id),
            Press::Notice(id) if self.page_of(id).is_some() => {
                let page = self.page_of(id).unwrap_or_default();
                self.answer(id, None);
                self.click_web(page);
            }
            Press::Notice(id) => {
                let notice = self.notch.notices.iter().find(|n| n.id == id).cloned();
                let notice = notice.or(if let Some(Pop::Notice(n)) = &self.notch.pop { Some(n.clone()) } else { None });
                let asks = notice.as_ref().is_some_and(|n| n.actions.iter().any(|a| a.0 == "default"));
                self.answer(id, asks.then_some("default"));
                if let Some(n) = notice {
                    self.bring(&n);
                }
                self.notch.open = false;
            }
            Press::Answer(id, action) => self.answer(id, Some(&action)),
            Press::Drop(id) => self.answer(id, None),
            // A click or the start of a drag, that shows when the button is up.
            Press::File(i) if button == LEFT_BUTTON => self.hands.held = Some((i, x, y)),
            Press::Snip => {
                self.notch.open = false;
                // It has to be gone from the picture.
                self.shoot(super::pick::Ask::Part, Duration::from_millis(450));
            }
            Press::Tell(what) => {
                self.notch.open = false;
                self.open(Kind::Wanted(what));
            }
            Press::Show(path) => {
                (self.notch.open, self.notch.pop) = (false, None);
                super::spawn(Command::new("xdg-open").arg(path));
            }
            Press::Web(url) => self.click_web(url),
            Press::Copy(i) => {
                if let Some(clip) = self.notch.clips.get(i).cloned() {
                    thread::spawn(move || clip.copy().unwrap_or_else(|e| eprintln!("cannot copy: {e}")));
                }
                self.notch.open = false;
            }
            _ => {}
        }
    }

    pub(super) fn answer(&mut self, id: u32, action: Option<&str>) {
        if let Some(voice) = &self.voice {
            if let Some(action) = action {
                voice.clicked(id, action);
            }
            voice.closed(id, true);
        }
        self.notch.drop(id);
    }

    fn click_web(&mut self, url: String) {
        (self.notch.open, self.notch.pop) = (false, None);
        super::spawn(Command::new("xdg-open").arg(url));
    }

    /// The page that belongs to a notice, if it has one.
    fn page_of(&self, id: u32) -> Option<String> {
        let shown = if let Some(Pop::Notice(n)) = &self.notch.pop { Some(n) } else { None };
        let notice = self.notch.notices.iter().chain(shown).find(|n| n.id == id)?;
        (!notice.web.is_empty()).then(|| notice.web.clone())
    }

    /// Shows the window of the app that sent it.
    fn bring(&mut self, n: &Notice) {
        let is = |w: &About| {
            let key = self.key(w);
            w.shown() && ((!n.desktop.is_empty() && key.eq_ignore_ascii_case(&n.desktop)) || self.name(&key).eq_ignore_ascii_case(&n.app))
        };
        if let Some(w) = self.windows.iter().rev().find(|w| is(&w.about)) {
            w.handle.set_state(ACTIVE, ACTIVE);
        }
    }

    pub(super) fn play(&mut self, what: &'static str) {
        if let Some(track) = &self.track {
            music::order(track, what);
        }
    }

    pub(super) fn hear_today(&mut self, told: Told) {
        match told {
            Told::Weather(weather) => {
                self.weather = weather;
                self.dirty_cards();
            }
            // Without the internet the old one is still right.
            Told::Year(Year::Silent) if matches!(self.year, Year::Known(_)) => {}
            Told::Year(year) => self.year = year,
            Told::Over(build) => {
                let good = build.state == today::State::Good;
                let notice = Notice {
                    id: BUILT - (build.id % 1000) as u32,
                    app: "GitHub".into(),
                    title: format!("{}: build {}", build.repo, if good { "passed" } else { "failed" }),
                    body: build.title.clone(),
                    web: build.url.clone(),
                    stays: Some(Duration::from_secs(7)),
                    ..Notice::default()
                };
                self.hear_notice(Said::New(Box::new(notice)));
            }
        }
        self.dirty_notch();
    }

    /// Says what the page with the weather should know.
    pub(super) fn wish(&mut self) {
        let s = &self.settings;
        let wish = match s.today && s.notch {
            true => Wish { place: s.place.clone(), fahrenheit: s.fahrenheit, github: s.github.clone(), year: true, builds: s.builds },
            false => Wish { github: s.github.clone(), builds: s.builds && s.notch, ..Wish::default() },
        };
        let _ = self.wishes.send(wish);
    }

    pub(super) fn hear_notice(&mut self, said: Said) {
        match said {
            Said::New(mut notice) => {
                notice.time = settings::time(self.settings.twelve, false);
                self.notch.keep((*notice).clone());
                // One of ours that is in front shows by itself what it has done.
                let seen = notice.app.starts_with("Lwk") && !notice.urgent && self.front.0 == notice.app && !self.full_front();
                if !seen {
                    self.pop(Pop::Notice(*notice));
                }
            }
            Said::Gone(id) => self.notch.drop(id),
        }
        self.dirty_notch();
    }

    /// Tells what has changed since the last look.
    pub(super) fn hear_status(&mut self, mut new: Status) {
        if let (Network::Wifi(_), Some(net)) = (new.network, self.air.net()) {
            new.network = Network::Wifi(net.signal.into());
        }
        if new == self.status {
            return;
        }
        if let (Some((was, plugged)), Some((now, plugs))) = (self.status.battery, new.battery) {
            let low = |p: u8| was > p && now <= p && !plugs;
            if plugged != plugs || low(20) || low(10) || low(5) {
                self.pop(Pop::Battery(now, plugs));
            }
            if low(5) {
                self.pop(Pop::Notice(Notice {
                    id: EMPTY,
                    app: "LwkOS".into(),
                    desktop: String::new(),
                    title: "The battery is almost empty".into(),
                    body: "Save your work, or plug it in. At 2% the PC turns off.".into(),
                    actions: Vec::new(),
                    urgent: true,
                    stays: None,
                    brief: true,
                    time: settings::time(self.settings.twelve, false),
                    ..Notice::default()
                }));
            } else if plugs && matches!(&self.notch.pop, Some(Pop::Notice(n)) if n.id == EMPTY) {
                self.notch.drop(EMPTY);
            }
        }
        self.status = new;
        self.settings.apply_power();
        self.dirty_cards();
        self.dirty_top();
        if let Some(p) = &mut self.popup {
            p.sheet.dirty = true;
        }
    }

    pub(super) fn hear_air(&mut self, new: Air) {
        if new == self.air {
            return;
        }
        let old = std::mem::replace(&mut self.air, new);
        // The first look has nothing to compare with.
        if std::mem::replace(&mut self.air_known, true) {
            let name = |a: &Air| a.net().map(|n| n.name.clone());
            let (was, is) = (name(&old), name(&self.air));
            if was != is {
                self.pop(Pop::Wifi(is));
            }
            let turned = self.air.things.iter().find(|t| old.things.iter().any(|o| o.path == t.path && o.on != t.on)).cloned();
            if let Some(t) = turned {
                self.pop(Pop::Blue(t.name, t.on, t.battery));
            }
        }
        if let Some(p) = &mut self.popup {
            p.sheet.dirty = true;
        }
    }

    /// Does something slow with the radios, and says how it went.
    pub(super) fn radio(&mut self, say: String, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
        self.say = Some(say);
        let to = self.news.clone();
        thread::spawn(move || to.send(News::Radio(work())));
        if let Some(p) = &mut self.popup {
            p.sheet.dirty = true;
        }
    }

    pub(super) fn turn_radio(&mut self, side: Side, on: bool) {
        // Shown at once. The next look tells the truth.
        match side {
            Side::Wifi => self.air.wifi = Some(on),
            Side::Blue => self.air.blue = Some(on),
        }
        let say = format!("Turning {} {}", side.name(), if on { "on" } else { "off" });
        self.radio(say, move || if side == Side::Wifi { air::set_wifi(on) } else { air::set_blue(on) });
    }
}

//! The cards on the desktop, and the stack of downloads.

use super::*;
use crate::sounds::{self, Sound};
use crate::widgets::{Card, HEIGHT, Press, Shown, WIDTH, Widgets};

impl Shell {
    fn cards(&self) -> Vec<Card> {
        let s = &self.settings;
        let all = [(s.day, Card::Day), (s.calendar, Card::Calendar), (s.music, Card::Music), (s.battery, Card::Battery)];
        all.into_iter().filter(|c| c.0).map(|c| c.1).collect()
    }

    /// Makes or removes their window. Other windows lie over it.
    pub(super) fn fit_cards(&mut self) {
        let right = self.settings.cards_right;
        if self.cards().is_empty() {
            self.cards = None;
        } else if self.cards.as_ref().is_none_or(|c| c.2 != right) {
            let surface = self.compositor.create_surface(&self.qh);
            let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Bottom, Some("lwk-cards"), self.main.as_ref());
            layer.set_anchor(Anchor::TOP | if right { Anchor::RIGHT } else { Anchor::LEFT });
            layer.set_size(WIDTH, HEIGHT);
            layer.set_margin(6, 8, 0, 8);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();
            self.cards = Some((Sheet::new(layer), Widgets::default(), right));
        }
        self.dirty_cards();
    }

    pub(super) fn dirty_cards(&mut self) {
        if let Some((sheet, ..)) = &mut self.cards {
            sheet.dirty = true;
        }
    }

    pub(super) fn show_cards(&mut self) -> Fallible<()> {
        let list = self.cards();
        let Some((sheet, widgets, _)) = &mut self.cards else { return Ok(()) };
        if !sheet.ready() || sheet.waiting || !sheet.dirty {
            return Ok(());
        }
        sheet.dirty = false;
        let shown = Shown {
            font: &self.font,
            time: &self.time,
            track: self.track.as_ref(),
            weather: self.weather.as_ref(),
            battery: self.status.battery,
            cards: list,
        };
        let c = widgets.draw(&shown, sheet.scale).ok_or("no room for the cards")?;
        let touch = Widgets::touch(&shown);
        put(&self.compositor, &mut self.pool, None, &self.qh, sheet, &c, Shape::Strip(touch), touch, None)
    }

    pub(super) fn point_cards(&mut self, at: Option<(f32, f32)>) {
        if let Some((sheet, widgets, _)) = &mut self.cards {
            // Only the buttons of the music look different.
            sheet.dirty |= widgets.cursor != at;
            widgets.cursor = at;
        }
    }

    pub(super) fn click_cards(&mut self, x: f32, y: f32) {
        let Some(press) = self.cards.as_ref().and_then(|c| c.1.under(x, y)) else { return self.close() };
        match press {
            Press::Day | Press::Calendar => {
                self.close();
                let today = press == Press::Day && self.settings.today;
                self.notch.show(if today { Tab::Today } else { Tab::Calendar });
                if !self.notch.open {
                    self.toggle_notch();
                }
            }
            Press::Battery => self.toggle(Kind::Center),
            Press::Back => self.play("Previous"),
            Press::Play => self.play("PlayPause"),
            Press::Next => self.play("Next"),
        }
        self.dirty_cards();
    }

    /// Looks into the folder again, because something may be new.
    pub(super) fn look_at_downloads(&mut self) {
        self.downloads = Stack::default();
        let to = self.news.clone();
        thread::spawn(move || to.send(News::Stack(stack::read(&stack::folder()))));
    }

    pub(super) fn sound(&self, sound: Sound) {
        if self.settings.sounds {
            sounds::play(sound);
        }
    }

    /// What is heard with something that drops out of the notch.
    pub(super) fn sound_of(&self, pop: &Pop) {
        let sound = match pop {
            // Not into the music.
            Pop::Sound(_, false) if self.streams.plays.is_empty() => Sound::Tick,
            Pop::Notice(_) => Sound::Notice,
            Pop::Battery(_, true) => Sound::Plug,
            Pop::Battery(percent, false) if *percent <= 20 => Sound::Low,
            Pop::Timer(_) | Pop::Film(Some(_)) => Sound::Done,
            Pop::Shot(Some(_), _) | Pop::Color(..) => Sound::Shot,
            Pop::Text(text) if !text.is_empty() => Sound::Shot,
            Pop::Shot(None, _) | Pop::Film(None) | Pop::Text(_) => Sound::Low,
            Pop::Build(b) => {
                if b.state == State::Good {
                    Sound::Done
                } else {
                    Sound::Low
                }
            }
            _ => return,
        };
        self.sound(sound);
    }
}

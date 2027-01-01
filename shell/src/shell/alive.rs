//! Keeps the wallpaper moving, and knows when nobody would see it.

use super::*;
use crate::alive::{Scene, Spot, luck};
use crate::motion::CALM;
use crate::reel::{self, PACE, Reel};
use crate::theme::{self, AMBER};
use std::sync::atomic::Ordering as Atomic;

/// How often it looks whether it may move again.
const LOOK: Duration = Duration::from_millis(800);

enum Mover {
    Scene(Box<Scene>),
    Reel(Reel),
}

#[derive(Default)]
pub(super) struct Alive {
    mover: Option<Mover>,
    /// What it was made for.
    made: Option<(u32, u32, String, bool)>,
    /// How long it has moved, without the times it stood still.
    moved: Duration,
    last: Option<Instant>,
    running: bool,
}

impl Shell {
    /// Somebody would see it, and it costs nobody the battery.
    fn may_move(&self) -> bool {
        let plugged = self.status.battery.is_none_or(|(_, plugged)| plugged);
        let (w, h) = self.back.size;
        // The window in front hides nearly all of it.
        let hidden = self.windows.iter().any(|win| {
            let (x, y, ww, wh) = win.about.at;
            let wide = (x + ww).min(w as i32) - x.max(0);
            let high = (y + wh).min(h as i32) - y.max(0);
            win.about.active() && i64::from(wide.max(0)) * i64::from(high.max(0)) * 100 > i64::from(w) * i64::from(h) * 80
        });
        plugged && !hidden && !CALM.load(Atomic::Relaxed) && !self.rest.dark() && self.drive.is_none()
    }

    /// Starts the clock of the wallpaper if it is needed. It ends by itself.
    pub(super) fn wake_wall(&mut self) {
        if !self.settings.live {
            self.alive.mover = None;
            self.alive.made = None;
            return;
        }
        if self.alive.running {
            return;
        }
        self.alive.running = self.handle.insert_source(Timer::immediate(), |_, _, shell: &mut Shell| shell.move_wall()).is_ok();
    }

    fn move_wall(&mut self) -> TimeoutAction {
        if !self.settings.live {
            self.alive = Alive::default();
            // As it is without anything over it.
            self.wall = None;
            self.back.dirty = true;
            self.show();
            return TimeoutAction::Drop;
        }
        if !self.back.ready() || self.wall.is_none() || !self.may_move() {
            self.alive.last = None;
            return TimeoutAction::ToDuration(LOOK);
        }
        if self.alive.made != self.wall {
            self.alive.made = self.wall.clone();
            self.alive.moved = Duration::ZERO;
            self.alive.mover = self.mover();
        }
        let now = Instant::now();
        // After a pause it goes on where it was.
        self.alive.moved += self.alive.last.map_or(Duration::ZERO, |l| (now - l).min(Duration::from_millis(500)));
        self.alive.last = Some(now);
        let t = self.alive.moved.as_secs_f32();
        let wait = match &self.alive.mover {
            Some(Mover::Scene(s)) => s.wait(t),
            Some(Mover::Reel(_)) => PACE,
            None => return TimeoutAction::ToDuration(LOOK),
        };
        if let Err(e) = self.draw_wall(t) {
            eprintln!("lwkshell: the wallpaper stands still: {e}");
            return TimeoutAction::ToDuration(LOOK);
        }
        TimeoutAction::ToDuration(Duration::from_millis(wait))
    }

    fn mover(&self) -> Option<Mover> {
        let (w, h, name, stars) = self.wall.clone()?;
        let size = (w as usize, h as usize);
        if reel::is_film(name.as_ref()) {
            return Some(Mover::Reel(Reel::new(name.into(), (w, h))));
        }
        let mut base = vec![0; size.0 * size.1 * 4];
        walls::fill_wall(&mut base, w, h, &self.settings);
        let [r, g, b] = theme::turned(AMBER).map(f32::from);
        let light = [b, g, r];
        Some(Mover::Scene(Box::new(if name == "eclipse" {
            // The same places where the painter of the eclipse put its stars, without the faint ones.
            let (wide, high) = (w as f32, h as f32);
            let moon = (wide * 0.5, high * 0.42, high * 0.21 * 1.15);
            let all = (0..if stars { w * h / 9000 } else { 0 }).filter(|i| luck(i * 3 + 3) > 0.62);
            let places = all.map(|i| ((luck(i * 3 + 1) * (wide - 2.0)).floor(), (luck(i * 3 + 2) * (high - 2.0)).floor()));
            Scene::sky(base, size, places.filter(|(x, y)| (x - moon.0).hypot(y - moon.1) > moon.2).collect(), light)
        } else {
            Scene::dust(base, size, light)
        })))
    }

    fn draw_wall(&mut self, t: f32) -> Fallible<()> {
        let Some((w, h, ..)) = self.alive.made else { return Ok(()) };
        let (wide, high) = (w as i32, h as i32);
        let film = match &self.alive.mover {
            Some(Mover::Reel(r)) => match r.take() {
                Some(picture) => Some(picture),
                None => return Ok(()),
            },
            _ => None,
        };
        let (buffer, out) = self.pool.create_buffer(wide, high, wide * 4, wl_shm::Format::Xrgb8888)?;
        let spots: Vec<Spot> = match (&mut self.alive.mover, film) {
            (_, Some(picture)) => {
                out.copy_from_slice(&picture);
                vec![(0, 0, wide, high)]
            }
            (Some(Mover::Scene(s)), _) => s.paint(t, out),
            _ => return Ok(()),
        };
        let surface = self.back.layer.wl_surface();
        surface.set_buffer_scale(self.back.scale as i32);
        for (x, y, w, h) in spots {
            surface.damage_buffer(x, y, w, h);
        }
        buffer.attach_to(surface)?;
        self.back.layer.commit();
        Ok(())
    }
}

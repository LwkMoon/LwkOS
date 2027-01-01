//! Other screens: each has the wallpaper, and stays in step with the first.

use super::*;
use crate::reel;
use crate::screens::{self, Way};

/// The wallpaper on another screen.
pub(super) struct Wall {
    output: wl_output::WlOutput,
    pub(super) sheet: Sheet,
    /// What is on it.
    pub(super) drawn: Option<(u32, u32, String, bool)>,
}

impl Wall {
    pub(super) fn on(&self, output: &wl_output::WlOutput) -> bool {
        self.output == *output
    }
}

impl Shell {
    /// The dock has reached a screen. Everything else goes there as well.
    pub(super) fn settle(&mut self, output: &wl_output::WlOutput) {
        if self.main.as_ref() != Some(output) {
            self.main = Some(output.clone());
            self.fit_walls();
        }
    }

    pub(super) fn fit_walls(&mut self) {
        let Some(main) = &self.main else { return };
        let all: Vec<_> = self.outputs.outputs().filter(|o| o != main).collect();
        self.walls.retain(|w| all.contains(&w.output));
        for output in all {
            if self.walls.iter().any(|w| w.output == output) {
                continue;
            }
            let surface = self.compositor.create_surface(&self.qh);
            let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Background, Some("desktop"), Some(&output));
            layer.set_anchor(Anchor::all());
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();
            self.walls.push(Wall { output, sheet: Sheet::new(layer), drawn: None });
        }
    }

    pub(super) fn show_walls(&mut self) -> Fallible<()> {
        for wall in &mut self.walls {
            if !wall.sheet.ready() || !wall.sheet.dirty {
                continue;
            }
            wall.sheet.dirty = false;
            let (w, h) = (wall.sheet.size.0 * wall.sheet.scale, wall.sheet.size.1 * wall.sheet.scale);
            let now = Some((w, h, self.settings.wallpaper.clone(), self.settings.stars));
            if now != wall.drawn {
                wall.drawn = now;
                paint_wall(&mut self.pool, &wall.sheet, &self.settings)?;
            }
        }
        Ok(())
    }

    /// The screen that KWin calls by this name, and where it begins.
    pub(super) fn screen_called(&self, name: &str) -> (Option<wl_output::WlOutput>, (f32, f32)) {
        let found = self.outputs.outputs().find_map(|o| self.outputs.info(&o).filter(|i| i.name.as_deref() == Some(name)).map(|i| (o, i)));
        match found {
            Some((output, info)) => {
                let (x, y) = info.logical_position.unwrap_or(info.location);
                (Some(output), (x as f32, y as f32))
            }
            None => (self.main.clone(), (0.0, 0.0)),
        }
    }

    pub(super) fn look_at_screens(&self) {
        let to = self.news.clone();
        thread::spawn(move || match screens::read() {
            Ok(all) => drop(to.send(News::Screens(all, false))),
            Err(e) => eprintln!("cannot see the screens: {e}"),
        });
    }

    /// Arranges them like this, or in the next way.
    pub(super) fn arrange(&mut self, way: Option<Way>) {
        let to = self.news.clone();
        thread::spawn(move || {
            let done = screens::read().and_then(|all| {
                let next = screens::way(&all).map(Way::next).ok_or_else(|| std::io::Error::other("there is only one screen"))?;
                screens::arrange(way.unwrap_or(next))
            });
            match done {
                Ok(all) => drop(to.send(News::Screens(all, true))),
                Err(e) => eprintln!("cannot arrange the screens: {e}"),
            }
        });
    }

    pub(super) fn hear_screens(&mut self, all: &[screens::Screen], changed: bool) {
        self.way = screens::way(all);
        if let Some(way) = self.way.filter(|_| changed) {
            self.pop(Pop::Screens(way.name()));
        }
        self.dirty_popup();
    }
}

/// Paints the wallpaper. Of a video it is one picture.
pub(super) fn fill_wall(out: &mut [u8], w: u32, h: u32, settings: &Settings) {
    let picture = match settings.wallpaper.as_str() {
        "eclipse" => None,
        "" => icons::wallpapers().into_iter().find(|p| !reel::is_film(p)),
        film if reel::is_film(film.as_ref()) => reel::still(film.as_ref()),
        path => Some(path.into()),
    };
    if !picture.is_some_and(|p| icons::cover(&p, out, w, h)) {
        wallpaper::eclipse(out, w as usize, h as usize, settings.stars);
    }
}

/// Draws the wallpaper on the whole of a window.
pub(super) fn paint_wall(pool: &mut SlotPool, sheet: &Sheet, settings: &Settings) -> Fallible<()> {
    let (w, h) = (sheet.size.0 * sheet.scale, sheet.size.1 * sheet.scale);
    let (buffer, out) = pool.create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888)?;
    fill_wall(out, w, h, settings);
    let surface = sheet.layer.wl_surface();
    surface.set_buffer_scale(sheet.scale as i32);
    surface.damage_buffer(0, 0, w as i32, h as i32);
    buffer.attach_to(surface)?;
    sheet.layer.commit();
    Ok(())
}

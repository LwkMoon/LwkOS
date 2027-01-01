//! The launcher: a search field, the apps, and what LwkOS can do.
//! Laid out like the one of LwkDock.

use crate::find::{Act, Hit, Used, favourites, search};
use crate::icons::Shelf;
use crate::paint::{Canvas, Rect, Type};
use crate::theme::*;
use crate::{projects, signs};

pub const WIDTH: f32 = 600.0;
pub const HEIGHT: f32 = 500.0;
const PAD: f32 = 18.0;
const FIELD: f32 = 40.0;
const TOP: f32 = 68.0;
const FOOT: f32 = 48.0;
const COLUMNS: usize = 6;
const CELL: (f32, f32) = ((WIDTH - 2.0 * PAD) / COLUMNS as f32, 88.0);
const LABEL: f32 = 28.0;
const ROW: f32 = 44.0;
const ICON: f32 = 46.0;
const MOST: usize = 8;
/// The buttons at the bottom, from the right.
const BUTTONS: [(Act, f32); 3] = [(Act::Off, 88.0), (Act::Restart, 74.0), (Act::Switches, 80.0)];

#[derive(Default)]
pub struct Launcher {
    pub query: String,
    pub chosen: usize,
    scroll: f32,
}

/// Where everything is, from the corner of the glass.
pub struct Plan {
    pub spots: Vec<(Hit, Rect)>,
    headings: Vec<(&'static str, f32)>,
    grid: bool,
    height: f32,
}

#[derive(Clone, Copy)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
}

impl Launcher {
    pub fn plan(&self, shelf: &Shelf, used: &Used, pinned: &[String]) -> Plan {
        let mut plan = Plan { spots: Vec::new(), headings: Vec::new(), grid: self.query.trim().is_empty(), height: 0.0 };
        let mut y = TOP;
        if !plan.grid {
            for hit in search(&shelf.apps, &shelf.projects, used, &self.query, MOST) {
                plan.spots.push((hit, Rect::new(PAD, y, WIDTH - 2.0 * PAD, ROW)));
                y += ROW;
            }
        } else {
            let top = favourites(&shelf.apps, used, pinned, COLUMNS);
            for (heading, part) in [("Most used", top), ("All apps", (0..shelf.apps.len()).collect())] {
                if part.is_empty() {
                    continue;
                }
                plan.headings.push((heading, y));
                y += LABEL;
                for (i, app) in part.iter().enumerate() {
                    let at = Rect::new(PAD + (i % COLUMNS) as f32 * CELL.0, y + (i / COLUMNS) as f32 * CELL.1, CELL.0, CELL.1);
                    plan.spots.push((Hit::App(*app), at));
                }
                y += part.len().div_ceil(COLUMNS) as f32 * CELL.1;
            }
        }
        plan.height = y - TOP;
        plan
    }

    fn view() -> f32 {
        HEIGHT - FOOT - TOP
    }

    /// Whole rows only, so nothing is cut off.
    pub fn turn(&mut self, plan: &Plan, down: bool) {
        let step = if plan.grid { CELL.1 } else { ROW };
        let most = ((plan.height - Self::view()).max(0.0) / step).ceil() * step;
        self.scroll = (self.scroll + if down { step } else { -step }).clamp(0.0, most);
    }

    pub fn step(&mut self, plan: &Plan, step: Step) {
        let Some(last) = plan.spots.len().checked_sub(1) else { return };
        let row = if plan.grid { COLUMNS } else { 1 };
        self.chosen = match step {
            Step::Left => self.chosen.saturating_sub(1),
            Step::Right => self.chosen + 1,
            Step::Up => self.chosen.saturating_sub(row),
            Step::Down => self.chosen + row,
        }
        .min(last);
        // Follow what is chosen.
        for _ in 0..plan.spots.len() {
            let r = self.moved(plan.spots[self.chosen].1);
            let before = self.scroll;
            if r.y < TOP {
                self.turn(plan, false);
            } else if r.y + r.h > HEIGHT - FOOT {
                self.turn(plan, true);
            }
            if self.scroll == before {
                break;
            }
        }
    }

    pub fn write(&mut self, query: String) {
        self.query = query;
        self.chosen = 0;
        self.scroll = 0.0;
    }

    fn moved(&self, r: Rect) -> Rect {
        Rect::new(r.x, r.y - self.scroll, r.w, r.h)
    }

    fn visible(&self, r: Rect) -> Option<Rect> {
        Some(self.moved(r)).filter(|r| r.y >= TOP - 0.5 && r.y + r.h <= HEIGHT - FOOT + 0.5)
    }

    /// The spot under the cursor.
    pub fn at(&self, plan: &Plan, x: f32, y: f32) -> Option<usize> {
        plan.spots.iter().position(|(_, r)| self.visible(*r).is_some_and(|r| r.has(x, y)))
    }

    pub fn button(x: f32, y: f32) -> Option<Act> {
        buttons().into_iter().find(|(_, r)| r.has(x, y)).map(|(act, _)| act)
    }

    pub fn draw(&self, c: &mut Canvas, font: &Type, shelf: &Shelf, plan: &Plan, slab: Rect) {
        let put = |r: Rect| Rect::new(slab.x + r.x, slab.y + r.y, r.w, r.h);
        let field = put(Rect::new(PAD, 16.0, WIDTH - 2.0 * PAD, FIELD));
        c.fill(field, 12.0, rgb(PAGE, 0.55));
        c.outline(field.grow(-0.5), 12.0, 1.0, rgb(AMBER, 0.38));
        let (gx, gy) = (field.x + 19.0, field.cy() - 1.5);
        c.ring(gx, gy, 5.5, 1.8, rgb(AMBER, 0.9));
        c.line(&[(gx + 4.2, gy + 4.2), (gx + 8.0, gy + 8.0)], 1.8, rgb(AMBER, 0.9));
        let left = field.x + 40.0;
        let end = if self.query.is_empty() {
            c.text(font, "Search apps, or type a sum", left + 5.0, field.cy(), 15.0, rgb(DIM, 0.85));
            left
        } else {
            // The end of a long text is what matters.
            let shown = font.tail(&self.query, 15.0, field.w - 60.0);
            c.text(font, shown, left, field.cy(), 15.0, rgb(CREAM, 1.0));
            left + font.width(shown, 15.0) + 2.0
        };
        c.fill(Rect::new(end, field.cy() - 9.0, 1.6, 18.0), 0.8, rgb(GOLD, 1.0));

        for (heading, y) in &plan.headings {
            if let Some(r) = self.visible(Rect::new(PAD, *y, 100.0, LABEL)) {
                let r = put(r);
                c.text(font, heading, r.x + 8.0, r.cy(), 12.5, rgb(DIM, 1.0));
            }
        }
        for (i, (hit, r)) in plan.spots.iter().enumerate() {
            let Some(r) = self.visible(*r).map(put) else { continue };
            if i == self.chosen {
                c.fill(r.grow(-2.0), 12.0, rgb(GOLD, 0.16));
                c.outline(r.grow(-2.5), 12.0, 1.0, rgb(AMBER, 0.45));
            }
            if plan.grid {
                let Hit::App(app) = hit else { continue };
                let icon = Rect::new(r.cx() - ICON / 2.0, r.y + 9.0, ICON, ICON);
                app_icon(c, font, shelf, *app, icon);
                let name = font.head(&shelf.apps[*app].name, 12.0, r.w - 12.0);
                c.text_mid(font, &name, r.cx(), r.y + 71.0, 12.0, rgb(CREAM, 1.0));
                continue;
            }
            let icon = Rect::new(r.x + 8.0, r.y + 6.0, 32.0, 32.0);
            let (name, note) = match hit {
                Hit::App(app) => {
                    app_icon(c, font, shelf, *app, icon);
                    (shelf.apps[*app].name.clone(), "App")
                }
                Hit::Act(act) => {
                    c.mark(icon.cx(), icon.cy(), 9.0);
                    (act.name().to_string(), "LwkOS")
                }
                Hit::Project(i) => {
                    signs::folder(c, icon.cx(), icon.cy(), 0.9, rgb(GOLD, 1.0));
                    (shelf.projects.get(*i).map(|p| projects::name(p)).unwrap_or_default(), "Project")
                }
                Hit::Sum(sum) => {
                    c.text_mid(font, "=", icon.cx(), icon.cy(), 20.0, rgb(GOLD, 1.0));
                    (sum.clone(), "Result")
                }
                Hit::Store(what) => {
                    signs::bag(c, icon, rgb(GOLD, 1.0));
                    (format!("Look for {what}"), "LwkStore")
                }
            };
            c.text(font, &font.head(&name, 14.5, r.w - 130.0), r.x + 50.0, r.cy(), 14.5, rgb(CREAM, 1.0));
            c.text(font, note, r.x + r.w - 14.0 - font.width(note, 12.0), r.cy(), 12.0, rgb(DIM, 1.0));
        }
        if plan.spots.is_empty() {
            let text = if plan.grid { "Looking for apps" } else { "Nothing found" };
            c.text_mid(font, text, slab.cx(), slab.y + TOP + 60.0, 14.0, rgb(DIM, 1.0));
        }

        let line = Rect::new(PAD, HEIGHT - FOOT, WIDTH - 2.0 * PAD, 1.0);
        c.fill(put(line), 0.0, rgb(AMBER, 0.28));
        c.mark(slab.x + PAD + 12.0, slab.y + HEIGHT - FOOT / 2.0, 7.5);
        c.text(font, "LwkOS", slab.x + PAD + 28.0, slab.y + HEIGHT - FOOT / 2.0, 14.0, rgb(GOLD, 1.0));
        for (act, r) in buttons() {
            let r = put(r);
            c.text_mid(font, act.name(), r.cx(), r.cy(), 13.0, rgb(CREAM, 1.0));
        }
    }
}

fn buttons() -> Vec<(Act, Rect)> {
    let mut right = WIDTH - PAD;
    BUTTONS
        .iter()
        .map(|(act, w)| {
            right -= w;
            (*act, Rect::new(right, HEIGHT - FOOT + 6.0, *w, FOOT - 12.0))
        })
        .collect()
}

/// The icon of an app on a tile, so all of them look like one set.
pub fn app_icon(c: &mut Canvas, font: &Type, shelf: &Shelf, app: usize, r: Rect) {
    let Some(a) = shelf.apps.get(app) else { return };
    c.tile(r);
    icon_on_tile(c, font, shelf, &a.id, &a.name, r);
}

pub fn icon_on_tile(c: &mut Canvas, font: &Type, shelf: &Shelf, id: &str, name: &str, r: Rect) {
    if id == "foot" {
        c.prompt(r);
    } else if id == "lwkmonitor" {
        c.bars(r);
    } else if id == "lwksettings" {
        signs::sliders(c, r, rgb(GOLD, 1.0));
    } else if id == "lwkexplorer" {
        signs::files(c, r, rgb(GOLD, 1.0));
    } else if id == "lwkget" {
        signs::fetch(c, r, rgb(GOLD, 1.0));
    } else if id == "lwkturn" {
        signs::turn(c, r, rgb(GOLD, 1.0));
    } else if id == "lwkpaper" {
        signs::paper(c, r, rgb(GOLD, 1.0), rgb(CREAM, 1.0));
    } else if id == "lwkplay" {
        signs::games(c, r, rgb(GOLD, 1.0), rgb(CREAM, 1.0));
    } else if id == "lwkvault" {
        signs::key(c, r, rgb(GOLD, 1.0));
    } else if id == "lwkphone" {
        signs::handset(c, r, rgb(GOLD, 1.0));
    } else if id == "lwkguide" {
        c.mark(r.cx(), r.cy(), r.w * 0.27);
    } else if id == "lwkstore" {
        signs::bag(c, r, rgb(GOLD, 1.0));
    } else if let Some(icon) = shelf.icons.get(id) {
        c.picture(icon, r.grow(-r.w * 0.12));
    } else {
        let letter: String = name.chars().next().map(|l| l.to_uppercase().collect()).unwrap_or_default();
        c.text_mid(font, &letter, r.cx(), r.cy(), r.w * 0.5, rgb(AMBER, 1.0));
    }
}

/// Leaves the tiles and names of the apps for LwkSwitcher, which is a part of
/// KWin and could not draw them the same way.
pub fn leave_tiles(shelf: &Shelf, again: bool) {
    let Some(folder) = std::env::var_os("XDG_RUNTIME_DIR").map(|d| std::path::PathBuf::from(d).join("lwkos")) else { return };
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let mut font = None;
    for app in &shelf.apps {
        for key in tile_keys(&app.id, &app.class) {
            let tile = folder.join(format!("{key}.png"));
            if tile.exists() && !again {
                continue;
            }
            let font = font.get_or_insert_with(Type::load);
            let all = Rect::new(0.0, 0.0, 72.0, 72.0);
            let wide = font.width(&app.name, 15.0).ceil().clamp(1.0, 600.0) as u32 + 2;
            let (Some(mut c), Some(mut name)) = (Canvas::new(72, 72, 2), Canvas::new(wide, 22, 2)) else { continue };
            c.tile(all);
            icon_on_tile(&mut c, font, shelf, &app.id, &app.name, all);
            name.text(font, &app.name, 1.0, 11.0, 15.0, rgb(CREAM, 1.0));
            // The tile last: it says that both are there.
            let done = crate::icons::write(&name.map, &folder.join(format!("{key}.name.png")));
            if done.and_then(|_| crate::icons::write(&c.map, &tile)).is_none() {
                eprintln!("cannot leave the tile of {key}");
            }
        }
    }
}

/// What the windows of an app may call themselves, in small letters.
fn tile_keys(id: &str, class: &str) -> Vec<String> {
    let mut keys: Vec<String> = [id, class, id.rsplit('.').next().unwrap_or(id)].iter().map(|k| k.to_lowercase()).collect();
    keys.retain(|k| !k.is_empty() && !k.contains('/'));
    keys.sort();
    keys.dedup();
    keys
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::App;

    fn shelf(n: usize) -> Shelf {
        let app = |i| App { id: format!("a{i}"), name: format!("App {i}"), ..App::default() };
        Shelf { apps: (0..n).map(app).collect(), ..Shelf::default() }
    }

    #[test]
    fn names_for_the_tiles() {
        assert_eq!(tile_keys("org.kde.Kate", "kate"), ["kate", "org.kde.kate"]);
        assert_eq!(tile_keys("foot", ""), ["foot"]);
        assert!(tile_keys("../a/b", "").is_empty());
    }

    #[test]
    fn every_app_can_be_reached_with_the_keys() {
        let (s, used) = (shelf(50), Used::default());
        let mut l = Launcher::default();
        let plan = l.plan(&s, &used, &["a3".into()]);
        assert_eq!(plan.spots.len(), 51);
        for _ in 0..60 {
            l.step(&plan, Step::Right);
            let r = l.visible(plan.spots[l.chosen].1).expect("the chosen app is in view");
            assert_eq!(l.at(&plan, r.cx(), r.cy()), Some(l.chosen));
        }
        assert_eq!(l.chosen, 50);
        for _ in 0..20 {
            l.step(&plan, Step::Up);
            assert!(l.visible(plan.spots[l.chosen].1).is_some());
        }
        assert_eq!(l.chosen, 0);
    }

    #[test]
    fn typing_shows_a_list() {
        let (s, used) = (shelf(3), Used::default());
        let mut l = Launcher { chosen: 2, ..Launcher::default() };
        l.write("2*21".into());
        let plan = l.plan(&s, &used, &[]);
        assert_eq!((l.chosen, &plan.spots[0].0), (0, &Hit::Sum("42".into())));
        l.write("app 1".into());
        assert_eq!(l.plan(&s, &used, &[]).spots[0].0, Hit::App(1));
        l.write("nothing like this".into());
        let plan = l.plan(&s, &used, &[]);
        assert!(plan.spots.is_empty());
        l.step(&plan, Step::Down);
        l.turn(&plan, true);
    }

    #[test]
    fn drawing_works_without_anything() {
        let mut c = Canvas::new(WIDTH as u32, HEIGHT as u32, 1).unwrap();
        for (query, n) in [("", 0), ("", 9), ("restart", 9), ("1+1", 0)] {
            let l = Launcher { query: query.into(), ..Launcher::default() };
            let s = shelf(n);
            let plan = l.plan(&s, &Used::default(), &[]);
            l.draw(&mut c, &Type::load(), &s, &plan, Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        }
        let (act, r) = buttons()[0];
        assert_eq!(Launcher::button(r.cx(), r.cy()), Some(act));
    }
}

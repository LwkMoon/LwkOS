//! The look of every small window here: a dark card with the eclipse on it, over the dimmed screen.

use crate::tint;
use gtk::gdk::keys::constants::Escape;
use gtk::prelude::*;
use gtk::{Align, Orientation, cairo, glib};
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::process::exit;

/// The same sign as in `shell/src/mark.rs`, for a moon with a radius of 1.
fn sign(c: &cairo::Context, x: f64, y: f64, r: f64) -> Result<(), cairo::Error> {
    let accent = tint::chosen();
    let ink = |color: tint::Ink| {
        let [r, g, b] = accent.map_or(color, |a| tint::turn(color, a)).map(|v| f64::from(v) / 255.0);
        c.set_source_rgb(r, g, b);
    };
    let (amber, cream, gold, deep) = ([0xF4, 0xC8, 0x77], [0xFF, 0xE3, 0xB0], [0xE9, 0xA2, 0x3D], [0xD6, 0x8E, 0x30]);
    let disc = |(x, y, r): (f64, f64, f64)| {
        c.new_sub_path();
        c.arc(x, y, r, 0.0, std::f64::consts::TAU);
    };
    let (shade, light) = ((0.36, -0.20, 0.93), (0.261, -0.978, 1.348));
    c.save()?;
    c.translate(x, y);
    c.scale(r, r);
    c.save()?;
    disc((0.0, 0.0, 1.0));
    c.clip();
    c.set_fill_rule(cairo::FillRule::EvenOdd);
    c.rectangle(-3.0, -3.0, 6.0, 6.0);
    disc((0.46, -0.30, 0.86));
    c.clip();
    ink(amber);
    c.paint()?;
    for (place, color) in [(light, cream), (shade, deep)] {
        disc(place);
        ink(color);
        c.fill()?;
    }
    disc(shade);
    c.clip();
    disc(light);
    ink(gold);
    c.fill()?;
    c.restore()?;
    // Its star, lit from where the moon is.
    c.move_to(0.538, -0.697);
    let mut from = (0.538, -0.697);
    for (by, to) in [
        ((0.555, -0.398), (0.754, -0.252)),
        ((0.508, -0.177), (0.358, 0.153)),
        ((0.354, -0.210), (0.160, -0.378)),
        ((0.401, -0.431), (0.538, -0.697)),
    ] {
        // Cairo only knows curves with two handles.
        let near = |end: (f64, f64)| (end.0 + (by.0 - end.0) * 2.0 / 3.0, end.1 + (by.1 - end.1) * 2.0 / 3.0);
        let (a, b) = (near(from), near(to));
        c.curve_to(a.0, a.1, b.0, b.1, to.0, to.1);
        from = to;
    }
    ink(gold);
    c.fill_preserve()?;
    c.clip();
    disc((0.337, -0.435, 0.272));
    ink(cream);
    c.fill()?;
    c.restore()
}

const LOOK: &str = "
window { background: rgba(5, 4, 3, .62); }
.card { background: #151311; border: 1px solid #3a3226; border-radius: 22px; padding: 28px 30px 22px; box-shadow: 0 24px 60px rgba(0, 0, 0, .6); }
.card * { font-family: 'IBM Plex Sans'; color: #f2eee6; }
.moon { background: #0b0a09; border-radius: 99px; min-width: 52px; min-height: 52px; box-shadow: 0 0 0 2px #f4c877, 0 0 22px 3px rgba(233, 162, 61, .45); margin-bottom: 20px; }
.what { font-size: 17px; font-weight: 600; }
.who, .hint { color: #9c9ca3; font-size: 13px; }
.hint.bad { color: #f4c877; }
entry { background: #0b0a09; border: 1px solid #3a3226; border-radius: 12px; padding: 9px 14px; box-shadow: none; caret-color: #e9a23d; font-size: 15px; }
entry:focus { border-color: #e9a23d; }
entry selection { background: #e9a23d; color: #0b0a09; }
button { background: #1f1c18; border: 1px solid #3a3226; border-radius: 12px; padding: 8px 20px; box-shadow: none; text-shadow: none; }
button:hover { background: #2a251f; }
button:focus { border-color: #e9a23d; }
button.yes { background: #e9a23d; border-color: #e9a23d; }
button.yes * { color: #0b0a09; font-weight: 600; }
button.yes:hover { background: #f4c877; }
button:disabled { opacity: .5; }
progressbar trough { background: #38332b; border: 0; border-radius: 4px; min-height: 8px; }
progressbar progress { background: #e9a23d; border: 0; border-radius: 4px; min-height: 8px; }
";

pub struct Card {
    pub window: gtk::Window,
    pub inside: gtk::Box,
    pub what: gtk::Label,
    pub who: gtk::Label,
    pub hint: gtk::Label,
    pub no: gtk::Button,
    pub yes: gtk::Button,
}

/// Escape and the left button end the program with 1.
pub fn card(what: &str, who: &str, no: &str, yes: &str) -> Card {
    let css = gtk::CssProvider::new();
    let look = tint::chosen().map_or_else(|| LOOK.to_string(), |accent| tint::dress(LOOK, accent));
    if let (Ok(()), Some(screen)) = (css.load_from_data(look.as_bytes()), gtk::gdk::Screen::default()) {
        gtk::StyleContext::add_provider_for_screen(&screen, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("LwkAsk");
    if let Some(visual) = gtk::prelude::GtkWindowExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    window.init_layer_shell();
    window.set_namespace("lwkask");
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    window.set_exclusive_zone(-1);
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }

    let card = gtk::Box::new(Orientation::Vertical, 10);
    card.style_context().add_class("card");
    card.set_halign(Align::Center);
    card.set_valign(Align::Center);
    card.set_size_request(420, -1);
    let drawn = gtk::DrawingArea::new();
    drawn.set_size_request(52, 52);
    drawn.connect_draw(|area, c| {
        let (w, h) = (f64::from(area.allocated_width()), f64::from(area.allocated_height()));
        let _ = sign(c, w / 2.0, h / 2.0, w * 0.32);
        glib::Propagation::Proceed
    });
    let moon = gtk::Box::new(Orientation::Vertical, 0);
    moon.add(&drawn);
    moon.style_context().add_class("moon");
    moon.set_halign(Align::Center);
    let (what, who, hint) = (label(what, "what"), label(who, "who"), label(" ", "hint"));
    let inside = gtk::Box::new(Orientation::Vertical, 8);
    let (no, yes) = (gtk::Button::with_label(no), gtk::Button::with_label(yes));
    yes.style_context().add_class("yes");
    let row = gtk::Box::new(Orientation::Horizontal, 10);
    row.set_halign(Align::Center);
    row.set_margin_top(6);
    row.add(&no);
    row.add(&yes);
    card.add(&moon);
    card.add(&what);
    card.add(&who);
    card.add(&inside);
    card.add(&hint);
    card.add(&row);
    window.add(&card);

    no.connect_clicked(|_| exit(1));
    window.connect_key_press_event(|_, key| {
        if key.keyval() == Escape {
            exit(1);
        }
        glib::Propagation::Proceed
    });
    window.connect_delete_event(|_, _| exit(1));
    Card { window, inside, what, who, hint, no, yes }
}

impl Card {
    /// A line under the rest, in gold if something went wrong.
    pub fn say(&self, text: &str, bad: bool) {
        self.hint.set_text(text);
        let style = self.hint.style_context();
        if bad { style.add_class("bad") } else { style.remove_class("bad") }
    }
}

fn label(text: &str, kind: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.style_context().add_class(kind);
    l.set_line_wrap(true);
    l.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_max_width_chars(46);
    l.set_justify(gtk::Justification::Center);
    l
}

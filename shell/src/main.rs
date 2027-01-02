//! LwkShell, the desktop of LwkOS.
//!
//! `lwkshell` draws the desktop, `lwk` changes its settings.

mod air;
mod alive;
mod aloud;
mod apps;
mod clips;
mod diary;
mod door;
mod emoji;
mod files;
mod film;
mod find;
mod frames;
mod icons;
#[path = "../../turn/src/kinds.rs"]
mod kinds;
mod launcher;
mod look;
mod mark;
mod menu;
mod mirror;
mod motion;
mod music;
mod notch;
mod notices;
mod oneink;
mod pace;
mod pads;
mod paint;
mod parcels;
mod phone;
mod projects;
mod reel;
mod ring;
mod screens;
mod settings;
mod shell;
mod shot;
mod signs;
mod sounds;
mod stack;
mod stage;
mod status;
mod streams;
mod theme;
mod tint;
mod today;
mod top;
mod touch;
mod tray;
mod wallpaper;
mod widgets;
mod windows;

use std::process::exit;

fn main() {
    let mut args = std::env::args();
    let name = args.next().unwrap_or_default();
    let args: Vec<String> = args.collect();
    if name.rsplit('/').next() == Some("lwk") {
        exit(settings::command(&args));
    }
    if args.first().is_some_and(|a| a == "touch") {
        if let Err(e) = touch::run() {
            eprintln!("lwkshell touch: {e}");
            exit(1);
        }
        return;
    }
    let drive = args.iter().any(|a| a == "--test-drive");
    if let Err(e) = shell::run(drive) {
        eprintln!("lwkshell stopped: {e}");
        exit(1);
    }
}

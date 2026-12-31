//! LwkShell, the desktop of LwkOS.
//!
//! `lwkshell` draws the desktop, `lwk` changes its settings.

mod apps;
mod find;
mod icons;
mod launcher;
mod menu;
mod motion;
mod pace;
mod paint;
mod settings;
mod shell;
mod status;
mod theme;
mod top;
mod wallpaper;
mod windows;

use std::process::exit;

fn main() {
    let mut args = std::env::args();
    let name = args.next().unwrap_or_default();
    let args: Vec<String> = args.collect();
    if name.rsplit('/').next() == Some("lwk") {
        exit(settings::command(&args));
    }
    let drive = args.iter().any(|a| a == "--test-drive");
    if let Err(e) = shell::run(drive) {
        eprintln!("lwkshell stopped: {e}");
        exit(1);
    }
}

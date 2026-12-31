//! LwkShell, the desktop of LwkOS.
//!
//! `lwkshell` draws the desktop, `lwk` changes its settings.

mod motion;
mod pace;
mod paint;
mod settings;
mod shell;
mod theme;
mod wallpaper;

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

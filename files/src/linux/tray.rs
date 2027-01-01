//! There is no tray icon here: it opens fast enough from nothing. Messages go
//! to the desktop like those of every other app.

use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

use eframe::egui;

#[allow(dead_code)]
pub enum Msg {
    Show,
    Quit,
}

pub fn start(_tx: Sender<Msg>, _ctx: egui::Context) {}

pub fn stop() {}

pub fn notify(title: &str, text: &str) {
    let mut ask = Command::new("notify-send");
    ask.args(["--app-name=LwkExplorer", "--icon=lwkexplorer", "--", title, text]);
    crate::apps::start(ask.stdin(Stdio::null()));
}

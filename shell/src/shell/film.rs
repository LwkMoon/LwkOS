//! Recording a part of the screen, from the choice to the finished file,
//! and copying the text from one.

use super::*;
use crate::film::{self, Film};
use wayland_protocols_plasma::screencast::v1::client::{
    zkde_screencast_stream_unstable_v1::{self, ZkdeScreencastStreamUnstableV1},
    zkde_screencast_unstable_v1::{self, ZkdeScreencastUnstableV1},
};

/// The window to choose in has to leave the screen first.
const CLEAR: Duration = Duration::from_millis(350);

/// A recording. The film begins when KWin has the stream ready.
pub(super) struct Tape {
    stream: Option<ZkdeScreencastStreamUnstableV1>,
    film: Option<Film>,
    small: Option<Pixmap>,
}

pub(super) struct Reels {
    manager: Option<ZkdeScreencastUnstableV1>,
    tape: Option<Tape>,
}

impl Reels {
    pub(super) fn new(globals: &GlobalList, qh: &QueueHandle<Shell>) -> Self {
        let manager = globals.bind(qh, 3..=4, ()).ok();
        eprintln!("lwkshell: may record the screen: {}", if manager.is_some() { "yes" } else { "no" });
        Self { manager, tape: None }
    }

    pub(super) fn on(&self) -> bool {
        self.tape.is_some()
    }

    /// How long it has been running.
    pub(super) fn length(&self) -> Option<String> {
        self.tape.as_ref()?.film.as_ref().map(Film::length)
    }
}

impl Shell {
    /// Records this part of the screen until somebody stops it.
    pub(super) fn record(&mut self, part: Rect, small: Option<Pixmap>) {
        if self.reels.on() {
            return;
        }
        self.reels.tape = Some(Tape { stream: None, film: None, small });
        let set = self.handle.insert_source(Timer::from_duration(CLEAR), move |_, _, shell: &mut Shell| {
            shell.roll(part);
            TimeoutAction::Drop
        });
        if set.is_err() {
            self.reels.tape = None;
        }
    }

    fn roll(&mut self, part: Rect) {
        let scale = f64::from(self.bar.scale.max(1));
        let Some(manager) = &self.reels.manager else { return self.film_done(Err("KWin does not hand out the screen".into())) };
        let Some(tape) = &mut self.reels.tape else { return };
        // Films need sides that can be halved.
        let even = |v: f32| (v as u32 / 2 * 2).max(16);
        let cursor = zkde_screencast_unstable_v1::Pointer::Embedded as u32;
        let (x, y) = (part.x.round() as i32, part.y.round() as i32);
        tape.stream = Some(manager.stream_region(x, y, even(part.w), even(part.h), scale, cursor, &self.qh, ()));
    }

    pub(super) fn stop_film(&mut self) {
        let Some(tape) = self.reels.tape.take() else { return };
        self.dirty_top();
        let Some(film) = tape.film else {
            if let Some(stream) = tape.stream {
                stream.close();
            }
            return;
        };
        let to = self.news.clone();
        thread::spawn(move || {
            let path = film.stop().map_err(|e| e.to_string());
            // The stream has to be there until the film is written.
            if let Some(stream) = tape.stream {
                stream.close();
            }
            to.send(News::Film(path.map(|p| (p, tape.small))))
        });
    }

    pub(super) fn film_done(&mut self, result: Result<(PathBuf, Option<Pixmap>), String>) {
        if let Err(e) = &result {
            eprintln!("no recording: {e}");
            if let Some(stream) = self.reels.tape.take().and_then(|t| t.stream) {
                stream.close();
            }
            self.dirty_top();
        }
        self.pop(Pop::Film(result.ok()));
    }

    /// Once a second.
    pub(super) fn tick_film(&mut self) {
        let Some(film) = self.reels.tape.as_mut().and_then(|t| t.film.as_mut()) else { return };
        if film.broke() {
            self.film_done(Err("GStreamer has ended".into()));
        }
        self.dirty_top();
    }

    /// Copies the text from a picture.
    pub(super) fn read_text(&mut self, picture: Pixmap) {
        let to = self.news.clone();
        thread::spawn(move || {
            let text = film::read(&picture).and_then(|text| {
                if !text.is_empty() {
                    Clip::Text(text.clone()).copy()?;
                }
                Ok(text)
            });
            to.send(News::Read(text.map_err(|e| e.to_string())))
        });
    }

    pub(super) fn text_done(&mut self, result: Result<String, String>) {
        if let Err(e) = &result {
            eprintln!("cannot read the text: {e}");
        }
        self.pop(Pop::Text(result.unwrap_or_default()));
    }
}

impl Dispatch<ZkdeScreencastStreamUnstableV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        stream: &ZkdeScreencastStreamUnstableV1,
        event: zkde_screencast_stream_unstable_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zkde_screencast_stream_unstable_v1::Event;
        let Some(tape) = shell.reels.tape.as_mut().filter(|t| t.stream.as_ref() == Some(stream)) else { return };
        match event {
            Event::Created { node } => match Film::start(node, shell.settings.record_sound, shell.settings.record_mic) {
                Ok(film) => tape.film = Some(film),
                Err(e) => shell.film_done(Err(e.to_string())),
            },
            Event::Failed { error } => shell.film_done(Err(error)),
            // The screen is gone. What there is gets kept.
            Event::Closed => shell.stop_film(),
            _ => {}
        }
        shell.dirty_top();
        shell.show();
    }
}

delegate_noop!(Shell: ZkdeScreencastUnstableV1);

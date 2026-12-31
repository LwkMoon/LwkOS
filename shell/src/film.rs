//! Records the screen and reads text from pictures.
//! KWin hands out the screen as a stream, GStreamer makes the film.

use image::{GrayImage, ImageFormat, imageops};
use std::error::Error;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};
use tiny_skia::Pixmap;

/// What GStreamer has to do, word by word.
fn words(node: u32, to: &Path, sound: bool, mic: bool) -> Vec<String> {
    let source = format!("pipewiresrc path={node} do-timestamp=true keepalive-time=500 always-copy=true");
    let picture = "queue ! videoconvert ! videorate ! video/x-raw,framerate=30/1,format=I420 \
                   ! x264enc pass=qual quantizer=21 speed-preset=veryfast key-int-max=120 ! film.";
    let mut line = format!("-e -q mp4mux name=film faststart=true ! filesink name=file {source} ! {picture}");
    let ends = "audioconvert ! audioresample ! audio/x-raw,rate=48000,channels=2 ! avenc_aac bitrate=160000 ! queue ! film.";
    // Both together go through a mixer.
    let (mixer, into) =
        if sound && mic { (format!(" audiomixer name=mix ! {ends}"), "audioconvert ! mix.") } else { (String::new(), ends) };
    line += &mixer;
    if sound {
        line += &format!(" pulsesrc device=@DEFAULT_MONITOR@ client-name=LwkOS ! queue ! {into}");
    }
    if mic {
        line += &format!(" pulsesrc client-name=LwkOS ! queue ! {into}");
    }
    let mut words: Vec<String> = line.split_whitespace().map(String::from).collect();
    // The name of the file has spaces.
    if let Some(at) = words.iter().position(|w| w == "name=file") {
        words.insert(at + 1, format!("location={}", to.display()));
    }
    words
}

pub struct Film {
    child: Child,
    pub path: PathBuf,
    since: Instant,
}

impl Film {
    pub fn start(node: u32, sound: bool, mic: bool) -> io::Result<Self> {
        let home = PathBuf::from(env::var_os("HOME").ok_or_else(|| io::Error::other("no home folder"))?);
        let folder = home.join("Videos/Recordings");
        fs::create_dir_all(&folder)?;
        let path = folder.join(chrono::Local::now().format("Recording %Y-%m-%d at %H.%M.%S.mp4").to_string());
        let child =
            Command::new("gst-launch-1.0").args(words(node, &path, sound, mic)).stdin(Stdio::null()).stdout(Stdio::null()).spawn()?;
        Ok(Self { child, path, since: Instant::now() })
    }

    /// `1:07`
    pub fn length(&self) -> String {
        let s = self.since.elapsed().as_secs();
        format!("{}:{:02}", s / 60, s % 60)
    }

    /// It has ended by itself. That only happens when something is wrong.
    pub fn broke(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// Lets it write the end of the film. This takes a moment.
    pub fn stop(mut self) -> Result<PathBuf, Box<dyn Error>> {
        Command::new("kill").args(["-INT", &self.child.id().to_string()]).status()?;
        for _ in 0..200 {
            if let Some(status) = self.child.try_wait()? {
                let some = fs::metadata(&self.path).is_ok_and(|m| m.len() > 500);
                return if status.success() && some { Ok(self.path) } else { Err(format!("no film: {status}").into()) };
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        Err("the film did not end".into())
    }
}

/// The text in a picture. It never leaves this computer.
pub fn read(picture: &Pixmap) -> Result<String, Box<dyn Error>> {
    let mut data = Cursor::new(Vec::new());
    clearer(picture).ok_or("no picture")?.write_to(&mut data, ImageFormat::Png)?;
    let mut child = Command::new("tesseract")
        .args(["stdin", "stdout", "-l", "eng", "--dpi", "200"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // It reads everything before it says anything.
    child.stdin.take().ok_or("no way in")?.write_all(data.get_ref())?;
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(format!("tesseract: {}", out.status).into());
    }
    Ok(tidy(&String::from_utf8_lossy(&out.stdout)))
}

/// Dark letters on a light ground, and large ones: that is what it learned.
fn clearer(picture: &Pixmap) -> Option<GrayImage> {
    let gray = |p: &[u8]| ((p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) >> 8) as u8;
    let mut data: Vec<u8> = picture.data().chunks_exact(4).map(gray).collect();
    let light = data.iter().map(|v| *v as u64).sum::<u64>() / data.len().max(1) as u64;
    if light < 128 {
        data.iter_mut().for_each(|v| *v = 255 - *v);
    }
    let (w, h) = (picture.width(), picture.height());
    let image = GrayImage::from_raw(w, h, data)?;
    let more = if w.max(h) <= 1600 { 3 } else { 2 };
    Some(imageops::resize(&image, w * more, h * more, imageops::FilterType::CatmullRom))
}

/// Without empty lines at the ends and without more than one in between.
fn tidy(text: &str) -> String {
    let mut lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.join("\n").replace('\u{c}', "").trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_for_gstreamer() {
        let path = Path::new("/home/a/Recording 1 at 2.mp4");
        for (sound, mic) in [(false, false), (true, false), (false, true), (true, true)] {
            let words = words(42, path, sound, mic);
            assert!(words.contains(&"location=/home/a/Recording 1 at 2.mp4".into()) && words.contains(&"path=42".into()));
            let count = |w: &str| words.iter().filter(|x| *x == w).count();
            assert_eq!(count("pulsesrc"), usize::from(sound) + usize::from(mic));
            assert_eq!(count("audiomixer"), usize::from(sound && mic));
            assert_eq!(count("avenc_aac"), usize::from(sound || mic));
            assert_eq!(count("film."), 1 + usize::from(sound || mic));
        }
    }

    #[test]
    fn text_gets_tidy() {
        assert_eq!(tidy("\n\nOne  \n\n\n\ntwo\n\u{c}"), "One\n\ntwo");
        assert_eq!(tidy(" \n\u{c}"), "");
    }

    #[test]
    fn letters_become_dark_and_large() {
        let mut p = Pixmap::new(10, 4).unwrap();
        p.fill(crate::theme::rgb(crate::theme::PAGE, 1.0));
        let image = clearer(&p).unwrap();
        assert_eq!(image.dimensions(), (30, 12));
        assert!(image.pixels().all(|p| p.0[0] > 200));
    }
}

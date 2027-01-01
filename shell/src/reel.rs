//! A video as the wallpaper. GStreamer plays it into a pipe, without sound and
//! in the size of the screen. Nobody takes a picture out of it while it should
//! stand still, and then it waits as well.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

pub const FILMS: [&str; 5] = ["mp4", "webm", "mkv", "mov", "m4v"];
/// Milliseconds between two pictures.
pub const PACE: u64 = 42;

pub fn is_film(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| FILMS.contains(&e.to_lowercase().as_str()))
}

#[derive(Default)]
struct Desk {
    picture: Option<Vec<u8>>,
    child: Option<Child>,
    over: bool,
}

pub struct Reel {
    desk: Arc<(Mutex<Desk>, Condvar)>,
}

fn words(file: &Path, (w, h): (u32, u32)) -> Vec<String> {
    let line = format!(
        "-q filesrc name=file ! decodebin ! videoconvert ! aspectratiocrop aspect-ratio={w}/{h} ! videoscale ! videorate \
         ! video/x-raw,format=BGRx,width={w},height={h},framerate=24/1,pixel-aspect-ratio=1/1 ! fdsink fd=1 sync=false"
    );
    let mut words: Vec<String> = line.split_whitespace().map(String::from).collect();
    // The name of the file may have spaces.
    if let Some(at) = words.iter().position(|w| w == "name=file") {
        words.insert(at + 1, format!("location={}", file.display()));
    }
    words
}

impl Reel {
    pub fn new(file: PathBuf, size: (u32, u32)) -> Self {
        let desk = Arc::new((Mutex::new(Desk::default()), Condvar::new()));
        let mine = desk.clone();
        thread::spawn(move || play(&file, size, &mine));
        Self { desk }
    }

    /// The next picture, if it is there already.
    pub fn take(&self) -> Option<Vec<u8>> {
        let picture = self.desk.0.lock().unwrap_or_else(PoisonError::into_inner).picture.take();
        if picture.is_some() {
            self.desk.1.notify_one();
        }
        picture
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        let mut desk = self.desk.0.lock().unwrap_or_else(PoisonError::into_inner);
        desk.over = true;
        if let Some(child) = &mut desk.child {
            let _ = child.kill();
        }
        self.desk.1.notify_one();
    }
}

/// From the beginning to the end, again and again.
fn play(file: &Path, size: (u32, u32), desk: &(Mutex<Desk>, Condvar)) {
    let long = size.0 as usize * size.1 as usize * 4;
    loop {
        let began = Instant::now();
        let child = Command::new("gst-launch-1.0")
            .args(words(file, size))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => return eprintln!("lwkshell: cannot play the wallpaper: {e}"),
        };
        let Some(mut pipe) = child.stdout.take() else { return };
        {
            let mut d = desk.0.lock().unwrap_or_else(PoisonError::into_inner);
            d.child = Some(child);
            if d.over {
                break;
            }
        }
        let mut pictures = 0;
        loop {
            let mut picture = vec![0; long];
            if pipe.read_exact(&mut picture).is_err() {
                break;
            }
            pictures += 1;
            let mut d = desk.0.lock().unwrap_or_else(PoisonError::into_inner);
            while d.picture.is_some() && !d.over {
                d = desk.1.wait(d).unwrap_or_else(PoisonError::into_inner);
            }
            if d.over {
                break;
            }
            d.picture = Some(picture);
        }
        let mut d = desk.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut child) = d.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if d.over {
            return;
        }
        drop(d);
        if pictures == 0 {
            return eprintln!("lwkshell: {} is no video that can be played", file.display());
        }
        // A very short one does not start a program many times in a second.
        thread::sleep(Duration::from_millis(700).saturating_sub(began.elapsed()));
    }
    let mut d = desk.0.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(mut child) = d.child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Where pictures are kept that LwkOS made itself and can make again.
pub fn stills() -> PathBuf {
    let home = || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".cache");
    env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty()).map_or_else(home, PathBuf::from).join("lwkos/stills")
}

/// A picture of a video, for when it stands still, for the lock screen and for LwkSettings.
pub fn still(file: &Path) -> Option<PathBuf> {
    let dir = stills();
    let about = fs::metadata(file).ok()?;
    let when = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let to = dir.join(format!("{:016x}.png", name(&format!("{} {} {when}", file.display(), about.len()))));
    if to.exists() {
        return Some(to);
    }
    fs::create_dir_all(&dir).ok()?;
    let half = to.with_extension("half.png");
    let done = Command::new("ffmpegthumbnailer")
        .args(["-s", "0", "-t", "1", "-c", "png", "-i"])
        .arg(file)
        .arg("-o")
        .arg(&half)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !done || fs::rename(&half, &to).is_err() {
        return None;
    }
    Some(to)
}

/// The same number for the same words, on every start.
fn name(words: &str) -> u64 {
    words.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn films_by_their_names() {
        assert!(is_film(Path::new("/a/My moon.MP4")) && is_film(Path::new("x.webm")));
        assert!(!is_film(Path::new("x.jpg")) && !is_film(Path::new("mp4")) && !is_film(Path::new("eclipse")));
        assert_eq!(name("a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn a_name_with_spaces_is_one_word() {
        let all = words(Path::new("/home/moon/my film.mp4"), (1366, 768));
        assert!(all.iter().any(|w| w == "location=/home/moon/my film.mp4"));
        assert!(all.iter().any(|w| w == "aspect-ratio=1366/768") && all.iter().any(|w| w.contains("width=1366,height=768")));
    }
}

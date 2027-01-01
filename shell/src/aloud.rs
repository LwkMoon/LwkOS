//! Reads marked text out loud. espeak-ng makes the voice, on this PC. It sounds
//! like a robot, but it knows over a hundred languages and nothing is sent anywhere.

use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Mutex, PoisonError};

/// The program that plays it. Without it there is silence at once.
static PLAYS: Mutex<Option<Child>> = Mutex::new(None);

/// About twenty minutes.
const LONGEST: usize = 20_000;

/// Which voice fits these letters. Most languages use the same ones as English, and then yours counts.
fn voice(text: &str, yours: &str) -> &'static str {
    let count = |from: u32, to: u32| text.chars().filter(|c| (from..=to).contains(&u32::from(*c))).count();
    let all = text.chars().filter(|c| c.is_alphabetic()).count().max(1);
    let most = |n: usize| n * 2 > all;
    if most(count(0x0600, 0x06ff)) {
        // Letters that Urdu has and Arabic does not.
        return if text.contains(['ٹ', 'ڈ', 'ڑ', 'ے', 'ہ', 'ں', 'گ', 'چ', 'پ', 'ک']) { "ur" } else { "ar" };
    }
    for (from, to, name) in [
        (0x0900, 0x097f, "hi"),
        (0x0980, 0x09ff, "bn"),
        (0x0a00, 0x0a7f, "pa"),
        (0x0400, 0x04ff, "ru"),
        (0x0370, 0x03ff, "el"),
        (0xac00, 0xd7a3, "ko"),
    ] {
        if most(count(from, to)) {
            return name;
        }
    }
    if count(0x3040, 0x30ff) > 0 {
        return "ja";
    }
    if most(count(0x4e00, 0x9fff)) {
        return "cmn";
    }
    let yours = yours.split(['_', '.', '@']).next().unwrap_or("");
    ["de", "fr", "es", "it", "nl", "pt", "pl", "tr", "sv", "da", "nb", "fi", "cs", "ro", "hu", "id", "vi"]
        .into_iter()
        .find(|v| *v == yours)
        .unwrap_or("en-us")
}

/// What is marked anywhere, or else what was copied.
fn marked() -> Option<String> {
    let paste = |more: &[&str]| {
        let out = Command::new("wl-paste")
            .args(more)
            .args(["--no-newline", "--type", "text"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let text: String = String::from_utf8_lossy(&out.stdout).chars().take(LONGEST).collect();
        (out.status.success() && !text.trim().is_empty()).then_some(text)
    };
    paste(&["--primary"]).or_else(|| paste(&[]))
}

fn speak(text: &str, out: &mut ChildStdin) -> std::io::Result<()> {
    let yours = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default();
    let mut voice = Command::new("espeak-ng")
        .args(["-v", voice(text, &yours), "-s", "165", "--stdin", "--stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let (mut to, mut from) = (voice.stdin.take().ok_or(std::io::ErrorKind::Other)?, voice.stdout.take().ok_or(std::io::ErrorKind::Other)?);
    let text = text.to_string();
    std::thread::spawn(move || to.write_all(text.as_bytes()));
    // Its first bytes only say what kind of sound follows.
    let said = from.read_exact(&mut [0; 44]).and_then(|()| std::io::copy(&mut from, out));
    let _ = voice.kill();
    let _ = voice.wait();
    said.map(|_| ())
}

/// Starts to read, or stops.
pub fn toggle() {
    let mut plays = PLAYS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(mut old) = plays.take() {
        let busy = matches!(old.try_wait(), Ok(None));
        let _ = old.kill();
        let _ = old.wait();
        if busy {
            return;
        }
    }
    let text = marked().unwrap_or_else(|| "Nothing is marked.".into());
    let player = Command::new("pw-play")
        .args(["--raw", "--rate", "22050", "--channels", "1", "--format", "s16", "-P"])
        .args(["{ node.name = \"lwkshell-aloud\", application.name = \"Reading aloud\", media.role = \"Accessibility\" }", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn();
    let mut player = match player {
        Ok(p) => p,
        Err(e) => {
            eprintln!("cannot read aloud: {e}");
            return;
        }
    };
    let out = player.stdin.take();
    *plays = Some(player);
    drop(plays);
    if let Some(mut out) = out {
        // It breaks off when the keys are pressed again.
        std::thread::spawn(move || speak(&text, &mut out));
    }
}

#[cfg(test)]
mod tests {
    use super::voice;

    #[test]
    fn the_voice_fits_the_letters() {
        let of = |text| voice(text, "en_US.UTF-8");
        assert_eq!((of("Lowkey until it ships."), of("یہ ایک خط ہے"), of("هذا كتاب")), ("en-us", "ur", "ar"));
        assert_eq!((of("यह एक पत्र है"), of("これは手紙です"), of("这是一封信"), of("Это письмо")), ("hi", "ja", "cmn", "ru"));
        assert_eq!((voice("Guten Tag", "de_DE.UTF-8"), voice("12:30", "ur_PK.UTF-8"), voice("", "")), ("de", "en-us", "en-us"));
    }
}

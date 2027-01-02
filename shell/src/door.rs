//! A door for a few files: a page in the same Wi-Fi that only somebody with its address finds. For phones that do
//! not take a file the usual way. It closes when everything was fetched, or after ten minutes.

use crate::theme;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// The firewall lets these in from the same Wi-Fi. KDE Connect takes its own from the other end.
const PORTS: RangeInclusive<u16> = 1755..=1764;
const OPEN: Duration = Duration::from_secs(600);
/// After the last one was fetched. Some browsers ask twice.
const AFTER: Duration = Duration::from_secs(45);
const PATIENCE: Duration = Duration::from_secs(30);
const GUESTS: usize = 8;

struct Files {
    word: String,
    all: Vec<PathBuf>,
    fetched: Mutex<Vec<bool>>,
}

/// The address of this PC where others in the Wi-Fi reach it.
fn here() -> io::Result<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0))?;
    // This sends nothing. It only picks the way.
    socket.connect(("192.0.2.1", 9))?;
    Ok(socket.local_addr()?.ip())
}

fn secret() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Opens it and tells its address. `over` hears at the end how many of them were fetched.
pub fn open(all: Vec<PathBuf>, over: impl FnOnce(usize) + Send + 'static) -> io::Result<String> {
    let ip = here()?;
    let mut ports = PORTS.rev();
    let listener = loop {
        let Some(port) = ports.next() else { return Err(io::ErrorKind::AddrInUse.into()) };
        if let Ok(l) = TcpListener::bind((ip, port)) {
            break l;
        }
    };
    let word = secret()?;
    let url = format!("http://{}/{word}/", listener.local_addr()?);
    listener.set_nonblocking(true)?;
    let files = Arc::new(Files { word, fetched: Mutex::new(vec![false; all.len()]), all });
    thread::spawn(move || {
        let (until, guests) = (Instant::now() + OPEN, Arc::new(AtomicUsize::new(0)));
        let mut closes = None;
        let count = || files.fetched.lock().unwrap_or_else(PoisonError::into_inner).iter().filter(|f| **f).count();
        while Instant::now() < closes.unwrap_or(until) || guests.load(Ordering::Relaxed) > 0 {
            if closes.is_none() && count() == files.all.len() {
                closes = Some(Instant::now() + AFTER);
            }
            match listener.accept() {
                Ok((stream, _)) if guests.load(Ordering::Relaxed) < GUESTS => {
                    guests.fetch_add(1, Ordering::Relaxed);
                    let (files, guests) = (files.clone(), guests.clone());
                    thread::spawn(move || {
                        let _ = answer(&stream, &files);
                        guests.fetch_sub(1, Ordering::Relaxed);
                    });
                }
                Ok(_) => {}
                Err(_) => thread::sleep(Duration::from_millis(150)),
            }
        }
        over(count());
    });
    Ok(url)
}

/// What somebody asks for: the page, one of the files, or something that is not here.
#[derive(Debug, PartialEq)]
enum Asks {
    Page,
    File(usize),
}

fn read(line: &str, word: &str, files: usize) -> Option<(bool, Asks)> {
    let mut parts = line.split_whitespace();
    let body = match parts.next()? {
        "GET" => true,
        "HEAD" => false,
        _ => return None,
    };
    let rest = parts.next()?.strip_prefix('/')?.strip_prefix(word)?;
    if rest == "/" || rest.is_empty() {
        return Some((body, Asks::Page));
    }
    let number: usize = rest.strip_prefix('/')?.split('/').next()?.parse().ok()?;
    (number < files).then_some((body, Asks::File(number)))
}

/// `bytes=5-` or `bytes=5-9`: where it begins, and the last one.
fn part(line: &str, size: u64) -> Option<(u64, u64)> {
    let (from, to) = line.trim().strip_prefix("bytes=")?.split_once('-')?;
    let from: u64 = from.parse().ok()?;
    let to = if to.is_empty() { size.checked_sub(1)? } else { to.parse::<u64>().ok()?.min(size.checked_sub(1)?) };
    (from <= to).then_some((from, to))
}

fn answer(stream: &TcpStream, files: &Files) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    // Nobody needs more than that to ask.
    let mut lines = BufReader::new(stream.take(8192)).lines();
    let first = lines.next().unwrap_or_else(|| Ok(String::new()))?;
    let mut range = None;
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("range") {
                range = Some(value.to_string());
            }
        }
    }
    let mut out = stream;
    let plain = "Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n";
    match read(&first, &files.word, files.all.len()) {
        None => write!(out, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n{plain}\r\n"),
        Some((body, Asks::Page)) => {
            let page = page(&files.all);
            write!(out, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n{plain}\r\n", page.len())?;
            if body { out.write_all(page.as_bytes()) } else { Ok(()) }
        }
        Some((body, Asks::File(i))) => {
            let mut file = File::open(&files.all[i])?;
            let size = file.metadata()?.len();
            let part = range.and_then(|r| part(&r, size));
            let (from, to) = part.unwrap_or((0, size.saturating_sub(1)));
            let length = if size == 0 { 0 } else { to - from + 1 };
            let status = if part.is_some() { "206 Partial Content" } else { "200 OK" };
            write!(
                out,
                "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {length}\r\nAccept-Ranges: bytes\r\n{plain}"
            )?;
            if part.is_some() {
                write!(out, "Content-Range: bytes {from}-{to}/{size}\r\n")?;
            }
            write!(out, "Content-Disposition: attachment; filename*=UTF-8''{}\r\n\r\n", escaped(&name(&files.all[i])))?;
            if !body {
                return Ok(());
            }
            file.seek(SeekFrom::Start(from))?;
            let sent = io::copy(&mut file.take(length), &mut out)?;
            if sent == length && from + length == size {
                files.fetched.lock().unwrap_or_else(PoisonError::into_inner)[i] = true;
            }
            Ok(())
        }
    }
}

fn name(file: &Path) -> String {
    file.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned())
}

fn escaped(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn harmless(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn size(bytes: u64) -> String {
    let b = bytes as f64;
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{:.0} KB", b / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", b / 1e6),
        _ => format!("{:.2} GB", b / 1e9),
    }
}

/// One button for each file. A single one begins by itself.
fn page(all: &[PathBuf]) -> String {
    let one = |(i, file): (usize, &PathBuf)| {
        let name = name(file);
        let bytes = file.metadata().map_or(0, |m| m.len());
        format!("<a href=\"{i}/{}\" download><b>{}</b><span>{}</span></a>", escaped(&name), harmless(&name), size(bytes))
    };
    let start = match all {
        [only] => format!("<meta http-equiv=\"refresh\" content=\"1;url=0/{}\">", escaped(&name(only))),
        _ => String::new(),
    };
    let head = if all.len() == 1 { "A file from your PC".into() } else { format!("{} files from your PC", all.len()) };
    let ink = |color: u32| format!("#{color:06x}");
    format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">{start}<title>LwkOS</title>\
         <style>body{{margin:0;min-height:100vh;box-sizing:border-box;padding:12vh 22px 40px;background:#0b0a09;color:{cream};font:16px/1.5 system-ui,sans-serif}}\
         main{{max-width:420px;margin:auto}}h1{{font-size:24px;margin:0 0 20px}}p{{color:#a7a29a;font-size:14px}}\
         a{{display:flex;gap:12px;align-items:center;justify-content:space-between;padding:16px 18px;margin:10px 0;border:1.5px solid {gold};border-radius:16px;color:{cream};text-decoration:none;background:rgba(233,162,61,.1)}}\
         a:active{{background:rgba(233,162,61,.25)}}b{{overflow-wrap:anywhere;font-weight:600}}span{{color:{gold};white-space:nowrap;font-size:14px}}</style>\
         <main><h1>{head}</h1>{}<p>Tap a file to save it. If your browser asks, keep it: it comes straight from your own PC, through your Wi-Fi only.</p></main></html>",
        all.iter().enumerate().map(one).collect::<String>(),
        cream = ink(theme::CREAM),
        gold = ink(theme::GOLD),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_who_knows_the_word_gets_in() {
        let ask = |line: &str| read(line, "abc", 2);
        assert_eq!(ask("GET /abc/ HTTP/1.1"), Some((true, Asks::Page)));
        assert_eq!(ask("HEAD /abc/1/a%20b.pdf HTTP/1.1"), Some((false, Asks::File(1))));
        for line in
            ["GET / HTTP/1.1", "GET /abd/0/a HTTP/1.1", "GET /abc/2/a HTTP/1.1", "GET /abc/../0 HTTP/1.1", "POST /abc/ HTTP/1.1", ""]
        {
            assert_eq!(ask(line), None, "{line}");
        }
    }

    #[test]
    fn parts_of_a_file() {
        assert_eq!((part(" bytes=5-", 10), part("bytes=0-3", 10), part("bytes=2-99", 10)), (Some((5, 9)), Some((0, 3)), Some((2, 9))));
        assert_eq!((part("bytes=10-", 10), part("bytes=-5", 10), part("bytes=0-", 0), part("x", 10)), (None, None, None, None));
    }

    #[test]
    fn a_file_goes_through_the_door() {
        let file = std::env::temp_dir().join(format!("lwk door <&> {}.txt", std::process::id()));
        std::fs::write(&file, b"0123456789").unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        // A machine without a network has no door.
        let Ok(url) = open(vec![file.clone()], move |n| tell.send(n).unwrap()) else { return };
        let (place, word) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let ask = |line: &str, more: &str| {
            let mut s = TcpStream::connect(place).unwrap();
            write!(s, "GET /{line} HTTP/1.1\r\nHost: x\r\n{more}\r\n").unwrap();
            let mut got = String::new();
            s.read_to_string(&mut got).unwrap();
            got
        };
        let page = ask(word, "");
        assert!(
            page.starts_with("HTTP/1.1 200")
                && page.contains("lwk door &lt;&amp;&gt;")
                && page.contains("10 bytes")
                && page.contains("http-equiv")
        );
        let half = ask(&format!("{word}0/x"), "Range: bytes=5-\r\n");
        assert!(half.starts_with("HTTP/1.1 206") && half.ends_with("\r\n\r\n56789") && half.contains("bytes 5-9/10"));
        assert!(ask("wrong/0/x", "").starts_with("HTTP/1.1 404"));
        assert!(told.try_recv().is_err());
        std::fs::remove_file(file).unwrap();
    }
}

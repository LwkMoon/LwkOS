//! What a file is called, what kind of thing it is, and where it goes.

use std::path::{Path, PathBuf};

/// The folders, if they are wanted, and what belongs there.
const KINDS: [(&str, &str, &str); 6] = [
    ("video", "Videos", "mp4 mkv webm avi mov m4v flv wmv ts m2ts mpg mpeg 3gp ogv"),
    ("music", "Music", "mp3 m4a flac opus ogg oga wav aac wma aiff alac mid"),
    ("picture", "Pictures", "jpg jpeg png gif webp avif svg bmp tif tiff heic heif raw cr2 nef arw dng psd ico jxl"),
    ("paper", "Documents", "pdf doc docx odt rtf txt md epub mobi azw3 djvu xls xlsx ods csv ppt pptx odp tex cbz cbr"),
    ("archive", "Archives", "zip 7z rar tar gz tgz bz2 xz zst lz4 br iso img cab arj z jar torrent"),
    ("program", "Programs", "exe msi apk apks xapk appimage deb rpm flatpak flatpakref run sh bin dmg pkg bat"),
];

pub fn ending(name: &str) -> String {
    name.rsplit_once('.').map(|(rest, e)| if rest.is_empty() { "" } else { e }).unwrap_or("").to_lowercase()
}

pub fn kind(name: &str) -> &'static str {
    let end = ending(name);
    KINDS.iter().find(|k| !end.is_empty() && k.2.split(' ').any(|e| e == end)).map_or("other", |k| k.0)
}

/// Its own folder inside of Downloads.
pub fn room(name: &str) -> Option<&'static str> {
    let is = kind(name);
    KINDS.iter().find(|k| k.0 == is).map(|k| k.1)
}

/// %20 and its friends. What is no proper text stays as it is.
pub fn plain(text: &str) -> String {
    let b = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = |i: usize| b.get(i).and_then(|c| char::from(*c).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(x), Some(y)) => {
                out.push((x * 16 + y) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.into())
}

/// A name that is only a name: no folders, nothing hidden, nothing that other systems choke on.
pub fn clean(name: &str) -> String {
    let swap = |c: char| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c };
    let name: String = name
        .chars()
        .map(swap)
        .filter(|c| !"\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}\u{200e}\u{200f}".contains(*c))
        .collect();
    let name = name.trim().trim_start_matches('.').trim_end_matches(['.', ' ']);
    // 255 bytes is what a disk takes, and the work on it needs a few more.
    if name.len() <= 200 {
        return name.into();
    }
    let end = ending(name);
    let end = if end.is_empty() || end.len() > 10 { String::new() } else { format!(".{end}") };
    let mut cut = 200 - end.len();
    while !name.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}{end}", name[..cut].trim_end())
}

/// The name in a Content-Disposition. The newer form, filename*=UTF-8''..., counts first.
pub fn told(head: &str) -> Option<String> {
    let mut simple = None;
    for part in split(head) {
        let Some((key, value)) = part.split_once('=') else { continue };
        let value = value.trim();
        match key.trim().to_lowercase().as_str() {
            "filename*" => {
                let mut bits = value.trim_matches('"').splitn(3, '\'');
                let (how, _, text) = (bits.next()?, bits.next(), bits.next());
                if let Some(text) = text.filter(|_| how.eq_ignore_ascii_case("utf-8")) {
                    let name = clean(&plain(text));
                    if !name.is_empty() {
                        return Some(name);
                    }
                }
            }
            "filename" => {
                let bare = value.strip_prefix('"').map_or(value, |v| v.strip_suffix('"').unwrap_or(v)).replace("\\\"", "\"");
                simple = Some(clean(&if bare.contains('%') { plain(&bare) } else { bare }));
            }
            _ => {}
        }
    }
    simple.filter(|n| !n.is_empty())
}

/// At each semicolon that is not inside of a name.
fn split(head: &str) -> Vec<&str> {
    let (mut out, mut from, mut inside) = (Vec::new(), 0, false);
    for (i, c) in head.char_indices() {
        match c {
            '"' => inside = !inside,
            ';' if !inside => {
                out.push(&head[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&head[from..]);
    out
}

/// The name in an address, or what the place is called.
pub fn of_url(url: &str) -> String {
    let bare = url.split(['?', '#']).next().unwrap_or(url);
    let rest = bare.split_once("://").map_or(bare, |r| r.1);
    let way = rest.split_once('/').map_or("", |r| r.1);
    let last = way.rsplit('/').find(|p| !p.is_empty()).map(|p| clean(&plain(p))).unwrap_or_default();
    if last.is_empty() { clean(host(url)) } else { last }
}

/// Where it comes from, without the name and the password some addresses carry.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |r| r.1);
    let rest = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let rest = rest.rsplit_once('@').map_or(rest, |r| r.1);
    rest.strip_prefix("www.").unwrap_or(rest)
}

/// Gives a name the ending that belongs to what the server says it is.
pub fn finish(name: String, mime: &str) -> String {
    let mime = mime.split(';').next().unwrap_or("").trim().to_lowercase();
    let end = match mime.as_str() {
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "application/x-7z-compressed" => "7z",
        "application/vnd.android.package-archive" => "apk",
        "application/x-msdownload" | "application/vnd.microsoft.portable-executable" => "exe",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/mpeg" => "mp3",
        "text/html" => "html",
        _ => return name,
    };
    if kind(&name) != "other" || ending(&name) == end || (end == "html" && ending(&name) == "htm") { name } else { format!("{name}.{end}") }
}

/// A name that nobody has yet: "moon.zip", "moon (2).zip", and so on.
pub fn free(folder: &Path, name: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let first = folder.join(name);
    if !taken(&first) {
        return first;
    }
    let double =
        [".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2"].iter().find(|e| name.to_lowercase().ends_with(*e)).map(|e| name.len() - e.len());
    let at = double.or_else(|| name.rfind('.').filter(|i| *i > 0)).unwrap_or(name.len());
    (2..).map(|i| folder.join(format!("{} ({i}){}", &name[..at], &name[at..]))).find(|p| !taken(p)).unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_servers() {
        for (head, name) in [
            ("attachment; filename=\"moon; final.zip\"", "moon; final.zip"),
            ("attachment; filename=moon.zip", "moon.zip"),
            ("attachment; filename=\"x.zip\"; filename*=UTF-8''m%C3%B6nd%20%E2%82%AC.zip", "mönd €.zip"),
            ("inline; filename=\"../../.bashrc\"", "_.._.bashrc"),
            ("attachment; filename=\"a\\b:c.txt\"", "a_b_c.txt"),
            ("attachment; filename=\"evil\u{202e}gpj.exe\"", "evilgpj.exe"),
        ] {
            assert_eq!(told(head).as_deref(), Some(name), "{head}");
        }
        for none in ["inline", "attachment; filename=\"\"", "attachment; filename=\"...\""] {
            assert!(told(none).is_none(), "{none}");
        }
    }

    #[test]
    fn names_from_addresses() {
        for (url, name) in [
            ("https://a.de/files/my%20moon.iso?token=1/2#x", "my moon.iso"),
            ("https://www.a.de/", "a.de"),
            ("https://a.de/download/", "download"),
            ("https://a.de/%2e%2e%2fetc", "_etc"),
            ("ftp://user:secret@a.de", "a.de"),
        ] {
            assert_eq!(of_url(url), name, "{url}");
        }
        assert_eq!(host("https://me:secret@www.a.de:8080/x"), "a.de:8080");
        assert_eq!(finish("view".into(), "application/pdf"), "view.pdf");
        assert_eq!(finish("song.mp3".into(), "video/mp4"), "song.mp3");
        assert_eq!(finish("v1.2".into(), "application/zip; charset=x"), "v1.2.zip");
    }

    #[test]
    fn kinds_and_folders() {
        assert_eq!(
            ["a.MP4", "b.flac", "c.tar.gz", "d.apk", "e", ".pdf", "f.xyz"].map(kind),
            ["video", "music", "archive", "program", "other", "other", "other"]
        );
        assert_eq!(room("a.pdf"), Some("Documents"));
        assert_eq!(room("a"), None);
    }

    #[test]
    fn nothing_is_written_over() {
        let taken = |p: &Path| ["moon.tar.gz", "moon (2).tar.gz", "x", ".y"].iter().any(|n| p.ends_with(n));
        let name = |n: &str| free(Path::new("d"), n, taken).file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(["moon.tar.gz", "x", "new.zip"].map(name), ["moon (3).tar.gz", "x (2)", "new.zip"]);
        let long = clean(&format!("{}.mkv", "ö".repeat(300)));
        assert!(long.len() <= 200 && long.ends_with("ö.mkv"));
    }
}

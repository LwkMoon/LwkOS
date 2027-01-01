//! What a file is, and what it can become. The ring at the cursor is drawn by the
//! desktop, so LwkShell reads this file too, and each needs only a part of it.
#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Drawing,
    Video,
    Sound,
    Pdf,
    Text,
    Sheet,
    Slides,
    Book,
    Archive,
    Data,
    Font,
    Subtitle,
}

/// What it becomes: its short name, how the ring calls it, and a few words about it.
pub type Goal = (&'static str, &'static str, &'static str);

pub const KINDS: [(Kind, &str); 13] = [
    (
        Kind::Picture,
        "jpg jpeg jfif png webp avif heic heif tif tiff bmp gif ico jxl jp2 psd tga pcx ppm pgm pbm pnm qoi exr hdr dds xcf cr2 cr3 nef arw dng raf orf rw2 pef srw",
    ),
    (Kind::Drawing, "svg svgz eps ai wmf emf"),
    (Kind::Video, "mp4 m4v mkv webm mov avi wmv flv mpg mpeg ts m2ts mts 3gp ogv vob mxf asf rm divx f4v"),
    (Kind::Sound, "mp3 m4a aac flac wav opus ogg oga wma aiff aif alac ape amr ac3 dts mka m4b m4r au caf wv mp2 tta"),
    (Kind::Pdf, "pdf"),
    (Kind::Text, "docx doc odt rtf txt md html htm docm dotx ott wps wpd pages fodt"),
    (Kind::Sheet, "xlsx xls ods csv tsv xlsm xlsb numbers fods"),
    (Kind::Slides, "pptx ppt odp pps ppsx pptm key fodp"),
    (Kind::Book, "epub mobi fb2 xps cbz"),
    (Kind::Archive, "zip 7z rar tar tgz gz bz2 xz zst txz tbz2 tzst cab iso lzh arj cpio jar"),
    (Kind::Data, "json yaml yml toml xml ini"),
    (Kind::Font, "ttf otf woff woff2"),
    (Kind::Subtitle, "srt vtt ass ssa sub lrc"),
];

/// The first eight are in the ring.
pub fn goals(kind: Kind) -> &'static [Goal] {
    match kind {
        Kind::Picture => &[
            ("jpg", "JPG", "Opens everywhere"),
            ("png", "PNG", "Every pixel stays"),
            ("webp", "WEBP", "Small, for the web"),
            ("pdf", "PDF", "A page with it"),
            ("small", "SMALL", "To send it"),
            ("clean", "CLEAN", "No place, no camera in it"),
            ("avif", "AVIF", "The smallest"),
            ("ico", "ICO", "For an app or a page"),
            ("one", "ONE PDF", "All in one file"),
            ("gif", "GIF", ""),
            ("heic", "HEIC", "Like an iPhone"),
            ("jxl", "JXL", ""),
            ("tiff", "TIFF", "For printing"),
            ("bmp", "BMP", ""),
            ("svg", "SVG", "Traced, for logos"),
            ("txt", "TEXT", "What is written on it"),
        ],
        Kind::Drawing => &[
            ("png", "PNG", "Every pixel stays"),
            ("jpg", "JPG", "Opens everywhere"),
            ("webp", "WEBP", "Small, for the web"),
            ("pdf", "PDF", "Stays sharp"),
            ("ico", "ICO", "For an app or a page"),
            ("one", "ONE PDF", "All in one file"),
        ],
        Kind::Video => &[
            ("mp4", "MP4", "Plays everywhere"),
            ("small", "SMALL", "720p, to send it"),
            ("mp3", "MP3", "Only the sound"),
            ("gif", "GIF", "Moves, has no sound"),
            ("hevc", "HEVC", "Half as large"),
            ("webm", "WEBM", "For the web"),
            ("mkv", "MKV", "Nothing is lost"),
            ("clean", "CLEAN", "No place, no phone in it"),
            ("mov", "MOV", ""),
            ("av1", "AV1", "The smallest, takes long"),
            ("avi", "AVI", "For old players"),
            ("m4a", "M4A", "Only the sound"),
            ("wav", "WAV", "Only the sound, nothing lost"),
            ("flac", "FLAC", "Only the sound, nothing lost"),
            ("jpg", "FRAMES", "A picture each second"),
            ("srt", "SRT", "The subtitles in it"),
        ],
        Kind::Sound => &[
            ("mp3", "MP3", "Plays everywhere"),
            ("m4a", "M4A", "Better than MP3"),
            ("wav", "WAV", "Nothing lost, large"),
            ("flac", "FLAC", "Nothing lost"),
            ("opus", "OPUS", "The smallest"),
            ("ogg", "OGG", ""),
            ("loud", "EVEN", "As loud as the others"),
            ("clean", "CLEAN", "No names in it"),
            ("aac", "AAC", ""),
            ("aiff", "AIFF", ""),
            ("m4r", "M4R", "A ringtone"),
        ],
        Kind::Pdf => &[
            ("jpg", "JPG", "A picture of each page"),
            ("png", "PNG", "A picture of each page"),
            ("docx", "WORD", "To write in it"),
            ("txt", "TEXT", "Only the words"),
            ("small", "SMALL", "To send it"),
            ("one", "ONE PDF", "All in one file"),
            ("split", "SPLIT", "A file for each page"),
            ("clean", "CLEAN", "No names, nothing hidden"),
            ("html", "HTML", ""),
            ("flat", "FLAT", "Nobody can change it"),
            ("search", "SEARCH", "Reads scanned pages"),
        ],
        Kind::Text => &[
            ("pdf", "PDF", "Looks the same everywhere"),
            ("docx", "WORD", ""),
            ("odt", "ODT", "Open format"),
            ("txt", "TEXT", "Only the words"),
            ("html", "HTML", "For the web"),
            ("epub", "EPUB", "A book for readers"),
            ("rtf", "RTF", ""),
            ("md", "MD", "Markdown"),
        ],
        Kind::Sheet => &[
            ("pdf", "PDF", ""),
            ("xlsx", "EXCEL", ""),
            ("csv", "CSV", "Only the cells"),
            ("ods", "ODS", "Open format"),
            ("html", "HTML", "For the web"),
        ],
        Kind::Slides => &[("pdf", "PDF", ""), ("pptx", "POWERPOINT", ""), ("odp", "ODP", "Open format"), ("html", "HTML", "For the web")],
        Kind::Book => &[
            ("pdf", "PDF", ""),
            ("txt", "TEXT", "Only the words"),
            ("jpg", "JPG", "A picture of each page"),
            ("png", "PNG", "A picture of each page"),
        ],
        Kind::Archive => &[
            ("open", "OPEN", "A folder with what is in it"),
            ("zip", "ZIP", "Opens everywhere"),
            ("7z", "7Z", "The smallest"),
            ("tar.gz", "TAR.GZ", ""),
            ("tar.xz", "TAR.XZ", ""),
            ("tar.zst", "TAR.ZST", "Fast"),
        ],
        Kind::Data => {
            &[("json", "JSON", ""), ("yaml", "YAML", ""), ("toml", "TOML", ""), ("csv", "CSV", "If it is a list"), ("xml", "XML", "")]
        }
        Kind::Font => &[("ttf", "TTF", ""), ("otf", "OTF", ""), ("woff2", "WOFF2", "For the web"), ("woff", "WOFF", "For older browsers")],
        Kind::Subtitle => &[
            ("srt", "SRT", "Plays everywhere"),
            ("vtt", "VTT", "For the web"),
            ("ass", "ASS", "With styles"),
            ("txt", "TEXT", "Only the words"),
        ],
    }
}

/// What makes sense for anything, so that the ring never stays empty.
const ANY: [Goal; 3] = [("zip", "ZIP", "All in one file"), ("7z", "7Z", "The smallest"), ("tar.gz", "TAR.GZ", "")];

pub fn ending(name: &str) -> String {
    name.rsplit_once('.').filter(|n| !n.0.is_empty()).map(|n| n.1.to_lowercase()).unwrap_or_default()
}

pub fn kind(name: &str) -> Option<Kind> {
    let end = ending(name);
    KINDS.iter().find(|k| !end.is_empty() && k.1.split(' ').any(|e| e == end)).map(|k| k.0)
}

/// What all of these files can become. What they are already is no wish, unless it makes them better.
pub fn common<'a>(names: impl Iterator<Item = &'a str> + Clone) -> Vec<Goal> {
    let mut kinds: Vec<Option<Kind>> = names.clone().map(kind).collect();
    kinds.dedup();
    let many = names.clone().count() > 1;
    let Some(Some(first)) = kinds.first().copied() else { return ANY.to_vec() };
    let fits = |g: &Goal| kinds.iter().all(|k| k.is_some_and(|k| goals(k).iter().any(|o| o.0 == g.0)));
    let same = |g: &Goal| {
        let like = |e: &str| {
            matches!(
                (e, g.0),
                ("jpeg" | "jfif", "jpg") | ("tif", "tiff") | ("yml", "yaml") | ("htm", "html") | ("heif", "heic") | ("tgz", "tar.gz")
            ) || e == g.0
        };
        names.clone().all(|n| like(&ending(n)))
    };
    let out: Vec<Goal> = goals(first).iter().filter(|g| fits(g) && !same(g) && (many || g.0 != "one")).copied().collect();
    // For many at once, putting them together is what people want most.
    let (mut front, back): (Vec<Goal>, Vec<Goal>) = out.into_iter().partition(|g| many && g.0 == "one");
    front.extend(back);
    if front.is_empty() { ANY.to_vec() } else { front }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(names: &[&str]) -> String {
        common(names.iter().copied()).iter().take(8).map(|g| g.0).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn the_ring_shows_what_fits() {
        assert_eq!(of(&["moon.HEIC"]), "jpg png webp pdf small clean avif ico");
        assert_eq!(of(&["a.jpeg"]), "png webp pdf small clean avif ico gif");
        assert_eq!(of(&["a.png", "b.jpg"]), "one jpg png webp pdf small clean avif");
        assert_eq!(of(&["a.pdf", "b.pdf"]), "one jpg png docx txt small split clean");
        assert_eq!(of(&["a.png", "b.svg"]), "one jpg png webp pdf ico");
        assert_eq!(of(&["a.mp4", "b.mp3"]), "mp3 clean m4a wav flac");
        assert_eq!(of(&["a.mp4", "b.docx"]), "zip 7z tar.gz");
        assert_eq!(of(&["folder", "b.xyz"]), "zip 7z tar.gz");
        assert_eq!(of(&["x.tar.gz"]), "open zip 7z tar.gz tar.xz tar.zst");
    }

    #[test]
    fn every_ending_is_there_once() {
        let mut all: Vec<&str> = KINDS.iter().flat_map(|k| k.1.split(' ')).collect();
        let many = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), many);
        assert!(many > 120, "{many}");
        assert_eq!((kind(".bashrc"), kind("a"), kind("a.")), (None, None, None));
    }
}

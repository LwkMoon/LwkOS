//! Which programs make the one out of the other. It only says what to do, and does nothing.

use crate::kinds::{Kind, ending, goals, kind};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const HAND: &str = "/usr/libexec/lwk-paper";

/// How you want it. All zero means: like it is best for most.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish {
    /// 1 to 100.
    pub quality: u32,
    /// The longest side of a picture, or the lines of a video. 0 leaves it.
    pub side: u32,
    pub turn: u32,
    pub grey: bool,
    /// Takes out where and with what it was made.
    pub clean: bool,
    /// Dots in an inch, for the pages of a PDF.
    pub dots: u32,
    /// Kilobits in a second, for sound.
    pub rate: u32,
    /// "0:10-1:30"
    pub part: String,
    pub mute: bool,
    /// Pictures in a second.
    pub fps: u32,
    /// Where it goes. Empty is next to the old one.
    pub folder: PathBuf,
    /// Pages like "1-3,7".
    pub pages: String,
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            quality: 0,
            side: 0,
            turn: 0,
            grey: false,
            clean: false,
            dots: 150,
            rate: 0,
            part: String::new(),
            mute: false,
            fps: 0,
            folder: PathBuf::new(),
            pages: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub program: &'static str,
    pub args: Vec<OsString>,
    /// Where what it says goes, for programs that write no file.
    pub says: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Where the last one leaves it, and what it should be called. A folder stays one.
    pub made: PathBuf,
    pub name: String,
}

macro_rules! all {
    ($($a:expr),* $(,)?) => { vec![$(OsString::from($a)),*] };
}

fn step(program: &'static str, args: Vec<OsString>) -> Step {
    Step { program, args, says: None }
}

/// "1:30" in seconds, as ffmpeg likes it.
fn moment(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty() && t.len() < 16 && t.chars().all(|c| c.is_ascii_digit() || ":.".contains(c))).then(|| t.to_string())
}

fn cut(wish: &Wish) -> Vec<OsString> {
    let Some((a, b)) = wish.part.split_once('-') else { return Vec::new() };
    let mut out = Vec::new();
    for (flag, at) in [("-ss", a), ("-to", b)] {
        if let Some(t) = moment(at) {
            out.extend(all![flag, t]);
        }
    }
    out
}

/// What the files become. `temp` is an empty folder of its own. Only "one" and the archives take more than one.
pub fn plan(files: &[PathBuf], goal: &str, wish: &Wish, temp: &Path) -> Result<Plan, String> {
    let first = files.first().ok_or("There is no file.")?;
    let name = first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = stem(&name);
    let (is, from) = (kind(&name), ending(&name));
    let out = |end: &str| temp.join(format!("out.{end}"));
    let call = |end: &str| format!("{stem}.{end}");
    let hand = |what: &str, to: PathBuf, more: Vec<OsString>| {
        let mut args = all![what, first, to];
        args.extend(more);
        step(HAND, args)
    };
    let done = |steps: Vec<Step>, made: PathBuf, name: String| Ok(Plan { steps, made, name });
    let quality = |best: u32| if wish.quality == 0 { best } else { wish.quality.clamp(1, 100) };

    if goal == "one" {
        let mut args = all!["join", out("pdf")];
        args.extend(files.iter().map(OsString::from));
        return done(vec![step(HAND, args)], out("pdf"), format!("{stem} and {} more.pdf", files.len().saturating_sub(1)));
    }
    if ["zip", "7z", "tar.gz", "tar.xz", "tar.zst"].contains(&goal) {
        return pack(files, goal, temp, &stem);
    }
    // A picture has no sound, and the programs would not say so.
    if is.is_some_and(|k| goals(k).iter().all(|g| g.0 != goal)) {
        return no(&from, goal);
    }
    match is {
        Some(Kind::Picture | Kind::Drawing) => picture(first, goal, wish, temp, &stem, &from),
        Some(Kind::Video) => video(first, goal, wish, temp, &stem, &from),
        Some(Kind::Sound) => sound(first, goal, wish, temp, &stem, &from),
        Some(Kind::Pdf | Kind::Book) => match goal {
            "jpg" | "png" => done(
                vec![hand(
                    "pictures",
                    temp.join("out"),
                    all![goal, wish.dots.clamp(36, 600).to_string(), quality(88).to_string(), &wish.pages],
                )],
                temp.join("out"),
                stem,
            ),
            "split" => done(vec![hand("split", temp.join("out"), all![&wish.pages])], temp.join("out"), stem),
            "txt" | "html" => {
                done(vec![hand(if goal == "txt" { "text" } else { "html" }, out(goal), all![&wish.pages])], out(goal), call(goal))
            }
            "small" => done(vec![hand("small", out("pdf"), all![quality(60).to_string()])], out("pdf"), format!("{stem} small.pdf")),
            "clean" | "flat" | "search" | "pdf" => done(
                vec![hand(goal, out("pdf"), Vec::new())],
                out("pdf"),
                if goal == "pdf" { call("pdf") } else { format!("{stem} {goal}.pdf") },
            ),
            "docx" => done(vec![hand("word", out("docx"), Vec::new())], out("docx"), call("docx")),
            _ => no(&from, goal),
        },
        // These need no LibreOffice.
        Some(Kind::Text) if goal == "pdf" && ["txt", "md", "html", "htm"].contains(&from.as_str()) => {
            done(vec![hand("write", out("pdf"), Vec::new())], out("pdf"), call("pdf"))
        }
        Some(Kind::Text) if goal == "html" && from == "md" => {
            done(vec![hand("markdown", out("html"), Vec::new())], out("html"), call("html"))
        }
        Some(Kind::Text | Kind::Sheet | Kind::Slides) => {
            // It names its work after the old file, so the old one gets a simple name first.
            let way = match (goal, is) {
                ("txt", _) => "txt:Text (encoded):UTF8".to_string(),
                ("csv", _) => "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true,false".to_string(),
                ("html", Some(Kind::Text)) => "html:HTML (StarWriter)".to_string(),
                _ => goal.to_string(),
            };
            let plain = temp.join(format!("in.{from}"));
            let steps = vec![step("cp", all!["--", first, &plain]), office_to(&way, temp, &plain)];
            done(steps, temp.join("made").join(format!("in.{goal}")), call(goal))
        }
        Some(Kind::Archive) if goal == "open" => done(
            vec![step("mkdir", all![temp.join("out")]), step("bsdtar", all!["-xf", first, "-C", temp.join("out")])],
            temp.join("out"),
            stem,
        ),
        Some(Kind::Data) => done(vec![hand("data", out(goal), Vec::new())], out(goal), call(goal)),
        Some(Kind::Font) => done(vec![hand("font", out(goal), Vec::new())], out(goal), call(goal)),
        Some(Kind::Subtitle) if goal == "txt" => done(vec![hand("words", out("txt"), Vec::new())], out("txt"), call("txt")),
        Some(Kind::Subtitle) => done(vec![ffmpeg(first, &[], Vec::new(), out(goal))], out(goal), call(goal)),
        _ => no(&from, goal),
    }
}

/// Whether it only works with LibreOffice.
pub fn office(plan: &Plan) -> bool {
    plan.steps.iter().any(|s| s.program == "soffice")
}

/// Each run has a place of its own, so that many can work at once, also while it is open.
fn office_to(way: &str, temp: &Path, file: &Path) -> Step {
    let place = format!("-env:UserInstallation=file://{}/office", temp.display());
    step("soffice", all![place, "--headless", "--norestore", "--convert-to", way, "--outdir", temp.join("made"), file])
}

fn no(from: &str, goal: &str) -> Result<Plan, String> {
    Err(format!("Nobody knows how to make {goal} out of {from}."))
}

/// The name without its ending, and without both of "moon.tar.gz".
pub fn stem(name: &str) -> String {
    let bare = name.rsplit_once('.').filter(|n| !n.0.is_empty()).map_or(name, |n| n.0);
    bare.strip_suffix(".tar").filter(|b| !b.is_empty()).unwrap_or(bare).to_string()
}

fn pack(files: &[PathBuf], goal: &str, temp: &Path, stem: &str) -> Result<Plan, String> {
    let out = temp.join(format!("out.{goal}"));
    let name = if files.len() == 1 { format!("{stem}.{goal}") } else { format!("{stem} and {} more.{goal}", files.len() - 1) };
    // An archive is opened first: nobody wants a zip with one rar in it.
    let one = files.len() == 1 && files[0].file_name().is_some_and(|n| kind(&n.to_string_lossy()) == Some(Kind::Archive));
    let mut steps = Vec::new();
    let mut what: Vec<OsString> = Vec::new();
    if one {
        let inside = temp.join("in");
        steps.extend([step("mkdir", all![&inside]), step("bsdtar", all!["-xf", &files[0], "-C", &inside])]);
        what.extend(all!["-C", inside, "."]);
    } else {
        for f in files {
            what.extend(all![
                "-C",
                f.parent().unwrap_or(Path::new("/")),
                format!("./{}", f.file_name().unwrap_or_default().to_string_lossy())
            ]);
        }
    }
    let how = match goal {
        "zip" => "--format=zip",
        "7z" => "--format=7zip",
        "tar.gz" => "-z",
        "tar.xz" => "-J",
        _ => "--zstd",
    };
    let mut args = all!["-c", how, "-f", &out];
    args.extend(what);
    steps.push(step("bsdtar", args));
    Ok(Plan { steps, made: out, name })
}

fn picture(file: &Path, goal: &str, wish: &Wish, temp: &Path, stem: &str, from: &str) -> Result<Plan, String> {
    let end = match goal {
        "small" => "jpg",
        // It stays what it was. What phones make is the kind this is about.
        "clean" if ["png", "webp", "heic", "tiff", "gif"].contains(&from) => from,
        "clean" => "jpg",
        g => g,
    };
    let out = temp.join(format!("out.{end}"));
    let name = match goal {
        "small" | "clean" => format!("{stem} {goal}.{end}"),
        _ => format!("{stem}.{end}"),
    };
    if goal == "txt" {
        return Ok(Plan { steps: vec![step("tesseract", all![file, temp.join("out"), "-l", "eng+urd"])], made: out, name });
    }
    let old = ["eps", "wmf", "emf"].contains(&from);
    let plain = temp.join(format!("in.{from}"));
    let before = |way| vec![step("cp", all!["--", file, &plain]), office_to(way, temp, &plain)];
    if goal == "pdf" && old {
        return Ok(Plan { steps: before("pdf"), made: temp.join("made/in.pdf"), name });
    }
    if goal == "pdf" {
        return Ok(Plan { steps: vec![step(HAND, all!["join", &out, file])], made: out, name });
    }
    if goal == "svg" {
        let flat = temp.join("flat.pbm");
        let steps = vec![
            step(
                "magick",
                all![
                    format!("{}[0]", file.display()),
                    "-auto-orient",
                    "-background",
                    "white",
                    "-flatten",
                    "-colorspace",
                    "Gray",
                    "-threshold",
                    "50%",
                    &flat
                ],
            ),
            step("potrace", all!["-s", "-o", &out, flat]),
        ];
        return Ok(Plan { steps, made: out, name });
    }
    // What is drawn with lines gets its dots first.
    let drawn = temp.join(if old { "made/in.png" } else { "drawn.png" });
    let mut steps = match from {
        "svg" | "svgz" => vec![step("rsvg-convert", all!["--keep-aspect-ratio", "--width", "2048", "-o", &drawn, file])],
        "ai" => vec![step(HAND, all!["shot", file, &drawn, "300"])],
        _ if old => before("png"),
        _ => Vec::new(),
    };
    let file = if steps.is_empty() { file } else { drawn.as_path() };
    // Only these can move or have pages.
    let still = !(["gif", "webp", "tiff"].contains(&end) && ["gif", "webp", "tiff", "tif"].contains(&from));
    let mut a: Vec<OsString> = Vec::new();
    a.push(if still { format!("{}[0]", file.display()).into() } else { file.into() });
    a.extend(all!["-auto-orient"]);
    if wish.turn % 360 != 0 {
        a.extend(all!["-rotate", (wish.turn % 360).to_string()]);
    }
    let side = if goal == "small" && wish.side == 0 { 1920 } else { wish.side };
    if side > 0 && end != "ico" {
        // Never larger than it was.
        a.extend(all!["-resize", format!("{side}x{side}>")]);
    }
    if wish.grey {
        a.extend(all!["-colorspace", "Gray"]);
    }
    if wish.clean || goal == "clean" || goal == "small" {
        // The colors need their profile, everything else may go.
        a.extend(all!["+profile", "!icc,*"]);
    }
    if end == "jpg" || end == "bmp" {
        a.extend(all!["-background", "white", "-alpha", "remove", "-alpha", "off"]);
    }
    let best = match (goal, end) {
        ("small", _) => 78,
        (_, "avif") => 62,
        (_, "webp") => 85,
        (_, "heic") => 75,
        _ => 92,
    };
    if end != "png" && end != "gif" && end != "bmp" && end != "ico" {
        a.extend(all!["-quality", if wish.quality == 0 { best } else { wish.quality.clamp(1, 100) }.to_string()]);
    }
    if end == "ico" {
        a.extend(all![
            "-background",
            "none",
            "-resize",
            "256x256",
            "-gravity",
            "center",
            "-extent",
            "256x256",
            "-define",
            "icon:auto-resize=256,128,64,48,32,16"
        ]);
    }
    if end == "jxl" {
        // ImageMagick here does not know that one, but ffmpeg does.
        let flat = temp.join("flat.png");
        a.push(flat.clone().into());
        steps.extend([step("magick", a), ffmpeg(&flat, &[], all!["-frames:v", "1", "-c:v", "libjxl"], out.clone())]);
        return Ok(Plan { steps, made: out, name });
    }
    a.push(out.clone().into());
    steps.push(step("magick", a));
    Ok(Plan { steps, made: out, name })
}

fn ffmpeg(file: &Path, before: &[OsString], after: Vec<OsString>, out: PathBuf) -> Step {
    let mut a = all!["-hide_banner", "-nostdin", "-y", "-loglevel", "error", "-progress", "pipe:1"];
    a.extend_from_slice(before);
    a.extend(all!["-i", file]);
    a.extend(after);
    a.push(out.into());
    step("ffmpeg", a)
}

fn video(file: &Path, goal: &str, wish: &Wish, temp: &Path, stem: &str, from: &str) -> Result<Plan, String> {
    let (sound_only, end) = match goal {
        "mp3" | "m4a" | "wav" | "flac" => return sound(file, goal, wish, temp, stem, from),
        "small" | "hevc" | "av1" => (false, "mp4"),
        "clean" => (false, if ["mp4", "mov", "mkv", "webm", "m4v"].contains(&from) { from } else { "mkv" }),
        g => (false, g),
    };
    debug_assert!(!sound_only);
    let out = temp.join(format!("out.{end}"));
    let name = match goal {
        "small" | "hevc" | "av1" | "clean" => format!("{stem} {goal}.{end}"),
        _ => format!("{stem}.{end}"),
    };
    let before = cut(wish);
    if goal == "jpg" {
        let folder = temp.join("out");
        let fps = if wish.fps == 0 { "1".to_string() } else { wish.fps.to_string() };
        let steps = vec![
            step("mkdir", all![&folder]),
            ffmpeg(file, &before, all!["-vf", format!("fps={fps}"), "-q:v", "2"], folder.join("%05d.jpg")),
        ];
        return Ok(Plan { steps, made: folder, name: stem.to_string() });
    }
    if goal == "srt" {
        return Ok(Plan { steps: vec![ffmpeg(file, &before, all!["-map", "0:s:0"], out.clone())], made: out, name });
    }
    if goal == "clean" {
        return Ok(Plan {
            steps: vec![ffmpeg(file, &before, all!["-map", "0", "-c", "copy", "-map_metadata", "-1", "-map_chapters", "-1"], out.clone())],
            made: out,
            name,
        });
    }
    // MKV takes everything as it is.
    if goal == "mkv" && *wish == (Wish { folder: wish.folder.clone(), ..Wish::default() }) {
        return Ok(Plan {
            steps: vec![ffmpeg(file, &[], all!["-map", "0:v", "-map", "0:a?", "-map", "0:s?", "-c", "copy"], out.clone())],
            made: out,
            name,
        });
    }
    let mut look: Vec<String> = Vec::new();
    match wish.turn % 360 {
        90 => look.push("transpose=1".into()),
        180 => look.push("hflip,vflip".into()),
        270 => look.push("transpose=2".into()),
        _ => {}
    }
    let side = match goal {
        "small" if wish.side == 0 => 720,
        "gif" if wish.side == 0 => 480,
        _ => wish.side,
    };
    if side > 0 {
        // The shorter side counts, and both must be even.
        look.push(format!("scale='if(gt(iw,ih),-2,min(iw,{side}))':'if(gt(iw,ih),min(ih,{side}),-2)'"));
    }
    if wish.fps > 0 || goal == "gif" {
        look.push(format!("fps={}", if wish.fps == 0 { 12 } else { wish.fps.min(120) }));
    }
    if wish.grey {
        look.push("hue=s=0".into());
    }
    if goal == "gif" {
        look.push("split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle".into());
        return Ok(Plan {
            steps: vec![ffmpeg(file, &before, all!["-an", "-vf", look.join(","), "-loop", "0"], out.clone())],
            made: out,
            name,
        });
    }
    look.push("format=yuv420p".into());
    // From "looks perfect" at 100 to "tiny" at 1.
    let worse = |best: u32, span: u32| {
        if wish.quality == 0 { best } else { best - 6 + (100 - wish.quality.clamp(1, 100)) * span / 100 }.to_string()
    };
    let mut a = all!["-map", "0:v:0", "-map", "0:a?", "-vf", look.join(",")];
    match goal {
        "hevc" => a.extend(all![
            "-c:v",
            "libx265",
            "-preset",
            "medium",
            "-crf",
            worse(25, 20),
            "-tag:v",
            "hvc1",
            "-x265-params",
            "log-level=error"
        ]),
        "av1" => a.extend(all!["-c:v", "libsvtav1", "-preset", "7", "-crf", worse(32, 24)]),
        "webm" => a.extend(all!["-c:v", "libvpx-vp9", "-crf", worse(32, 24), "-b:v", "0", "-row-mt", "1", "-cpu-used", "3"]),
        "avi" => a.extend(all!["-c:v", "mpeg4", "-q:v", "4"]),
        "small" => a.extend(all!["-c:v", "libx264", "-preset", "medium", "-crf", worse(27, 20)]),
        _ => a.extend(all!["-c:v", "libx264", "-preset", "medium", "-crf", worse(20, 24)]),
    }
    if wish.mute {
        a.push("-an".into());
    } else {
        let rate = format!(
            "{}k",
            if wish.rate > 0 {
                wish.rate.clamp(32, 512)
            } else if goal == "small" {
                128
            } else {
                192
            }
        );
        let (how, rate) = match goal {
            "webm" => ("libopus", rate),
            "avi" => ("libmp3lame", rate),
            _ => ("aac", rate),
        };
        a.extend(all!["-c:a", how, "-b:a", rate]);
    }
    if wish.clean {
        a.extend(all!["-map_metadata", "-1"]);
    }
    if ["mp4", "mov"].contains(&end) {
        // It starts to play before all of it is there.
        a.extend(all!["-movflags", "+faststart"]);
    }
    Ok(Plan { steps: vec![ffmpeg(file, &before, a, out.clone())], made: out, name })
}

fn sound(file: &Path, goal: &str, wish: &Wish, temp: &Path, stem: &str, from: &str) -> Result<Plan, String> {
    let end = match goal {
        "loud" | "clean" if ["mp3", "m4a", "flac", "opus", "ogg", "wav"].contains(&from) => from,
        "loud" | "clean" => "m4a",
        g => g,
    };
    let out = temp.join(format!("out.{end}"));
    let name = match goal {
        "loud" => format!("{stem} even.{end}"),
        "clean" => format!("{stem} clean.{end}"),
        _ => format!("{stem}.{end}"),
    };
    let mut before = cut(wish);
    if goal == "m4r" && before.is_empty() {
        // A phone rings for forty seconds at most.
        before = all!["-t", "40"];
    }
    let cover = ["mp3", "m4a", "flac"].contains(&end) && kind(&format!("x.{from}")) == Some(Kind::Sound) && !wish.clean && goal != "clean";
    let mut a = all!["-map", "0:a:0"];
    if cover {
        a.extend(all!["-map", "0:v?", "-c:v", "copy", "-disposition:v", "attached_pic"]);
    }
    if goal == "clean" {
        a.extend(all!["-c", "copy", "-map_metadata", "-1", "-map_chapters", "-1"]);
        return Ok(Plan { steps: vec![ffmpeg(file, &before, a, out.clone())], made: out, name });
    }
    if goal == "loud" {
        a.extend(all!["-af", "loudnorm=I=-16:TP=-1.5:LRA=11", "-ar", "48000"]);
    }
    let rate = |best: u32| format!("{}k", if wish.rate == 0 { best } else { wish.rate.clamp(16, 512) });
    match end {
        "mp3" if wish.rate == 0 => a.extend(all!["-c:a", "libmp3lame", "-q:a", "0"]),
        "mp3" => a.extend(all!["-c:a", "libmp3lame", "-b:a", rate(320)]),
        "m4a" | "aac" => a.extend(all!["-c:a", "aac", "-b:a", rate(256)]),
        "m4r" => a.extend(all!["-c:a", "aac", "-b:a", rate(256), "-f", "ipod"]),
        "opus" => a.extend(all!["-c:a", "libopus", "-b:a", rate(160)]),
        "ogg" => a.extend(all!["-c:a", "libvorbis", "-q:a", "6"]),
        "flac" => a.extend(all!["-c:a", "flac"]),
        "aiff" => a.extend(all!["-c:a", "pcm_s16be"]),
        _ => a.extend(all!["-c:a", "pcm_s16le"]),
    }
    if wish.clean {
        a.extend(all!["-map_metadata", "-1"]);
    }
    Ok(Plan { steps: vec![ffmpeg(file, &before, a, out.clone())], made: out, name })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::goals;

    fn of(file: &str, goal: &str, wish: &Wish) -> Result<Plan, String> {
        plan(&[PathBuf::from(format!("/d/{file}"))], goal, wish, Path::new("/t"))
    }
    fn text(p: &Plan) -> String {
        p.steps
            .iter()
            .map(|s| format!("{} {}", s.program, s.args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ")))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn everything_in_the_ring_has_a_way() {
        for file in
            ["a.png", "a.svg", "a.mkv", "a.ogg", "a.pdf", "a.docx", "a.xls", "a.ppt", "a.epub", "a.rar", "a.json", "a.ttf", "a.srt", "a.md"]
        {
            for (goal, ..) in goals(kind(file).unwrap()) {
                let p = of(file, goal, &Wish::default()).unwrap_or_else(|e| panic!("{file} to {goal}: {e:?}"));
                assert!(p.made.starts_with("/t") && !p.steps.is_empty() && p.name.starts_with('a'), "{file} {goal} {p:?}");
            }
        }
        assert!(of("a.xyz", "mp3", &Wish::default()).is_err());
        assert!(of("a.png", "mp3", &Wish::default()).is_err() && of("a.mp3", "jpg", &Wish::default()).is_err());
    }

    #[test]
    fn wishes_are_heard() {
        let w = Wish { quality: 50, side: 800, turn: 90, grey: true, clean: true, ..Wish::default() };
        let p = text(&of("a.heic", "jpg", &w).unwrap());
        for part in ["a.heic[0]", "-rotate 90", "800x800>", "-colorspace Gray", "-quality 50", "+profile !icc,*"] {
            assert!(p.contains(part), "{part}: {p}");
        }
        let w = Wish { part: "0:10-1:30".into(), mute: true, ..Wish::default() };
        let p = text(&of("a.mov", "small", &w).unwrap());
        assert!(p.contains("-ss 0:10 -to 1:30 -i /d/a.mov") && p.contains("-an") && p.contains("720"), "{p}");
        let w = Wish { part: "$(rm)-x".into(), ..Wish::default() };
        assert!(!text(&of("a.mov", "mp4", &w).unwrap()).contains("$("));
    }

    #[test]
    fn many_become_one() {
        let files: Vec<PathBuf> = ["/d/a b.png", "/e/c.pdf"].map(PathBuf::from).into();
        let p = plan(&files, "one", &Wish::default(), Path::new("/t")).unwrap();
        assert_eq!((p.name.as_str(), p.steps[0].args.len()), ("a b and 1 more.pdf", 4));
        let p = plan(&files, "zip", &Wish::default(), Path::new("/t")).unwrap();
        assert!(text(&p).contains("-C /d ./a b.png -C /e ./c.pdf"));
        assert!(text(&of("x.rar", "zip", &Wish::default()).unwrap()).contains("bsdtar -xf /d/x.rar -C /t/in"));
        assert_eq!((stem("moon.tar.gz"), stem(".bashrc"), stem("a.b.c")), ("moon".into(), ".bashrc".into(), "a.b".into()));
    }

    #[test]
    fn only_papers_need_the_office() {
        let needs = |f, g| office(&of(f, g, &Wish::default()).unwrap());
        assert!(
            needs("a.docx", "pdf") && needs("a.xlsx", "csv") && !needs("a.md", "pdf") && !needs("a.pdf", "docx") && !needs("a.txt", "pdf")
        );
    }
}

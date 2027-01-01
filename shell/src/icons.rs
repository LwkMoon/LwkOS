//! Pictures from files: app icons and wallpapers.

use crate::apps::{self, App, data};
use crate::oneink;
use crate::projects;
use crate::reel;
use crate::settings::{Icons, Settings};
use crate::theme::{self, CREAM, GOLD};
use image::{DynamicImage, ImageReader, imageops::FilterType};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::{env, fs};
use tiny_skia::{FilterQuality, IntSize, Pixmap, PixmapPaint, Transform};

/// Large enough for a swollen icon on a screen with double scale.
const SIDE: u32 = 128;
/// Folders of the icon theme every app installs into, the best first.
const SIZES: [&str; 8] = ["128x128", "256x256", "scalable", "96x96", "64x64", "512x512", "48x48", "32x32"];

/// The installed apps and their icons.
#[derive(Clone, Default)]
pub struct Shelf {
    pub apps: Vec<App>,
    pub icons: HashMap<String, Pixmap>,
    /// Folders with code.
    pub projects: Vec<PathBuf>,
}

impl Shelf {
    /// Takes a moment, so it runs on a thread of its own.
    pub fn read() -> Self {
        let apps = apps::installed();
        let settings = Settings::load();
        let icon = |a: &App| {
            let theme = || brand(&[&a.id, &a.class, &a.icon]).or_else(|| in_theme(&at_size(&find(&a.icon)?, 2 * SIDE)?));
            let map = if settings.icons == Icons::Theme { theme() } else { None };
            Some((a.id.clone(), map.or_else(|| load(&find(&a.icon)?))?))
        };
        let icons = apps.iter().filter_map(icon).collect();
        let projects = if settings.find_projects { projects::find(&settings.projects) } else { Vec::new() };
        Self { apps, icons, projects }
    }
}

/// The icons of LwkOS's own apps, and of the downloads in the dock.
const OWN: [(&str, &str); 7] = [
    ("lwkexplorer", include_str!("../data/signs/lwkexplorer.svg")),
    ("foot", include_str!("../data/signs/foot.svg")),
    ("lwkmonitor", include_str!("../data/signs/lwkmonitor.svg")),
    ("lwkstore", include_str!("../data/signs/lwkstore.svg")),
    ("lwksettings", include_str!("../data/signs/lwksettings.svg")),
    ("lwkvault", include_str!("../data/signs/lwkvault.svg")),
    ("downloads", include_str!("../data/signs/downloads.svg")),
];
/// Drawn once for each color.
static DRAWN: Mutex<Vec<(&str, [u8; 3], Arc<Pixmap>)>> = Mutex::new(Vec::new());

pub fn own(id: &str) -> Option<Arc<Pixmap>> {
    let (id, text) = OWN.iter().find(|o| o.0 == id)?;
    let gold = theme::turned(GOLD);
    let mut drawn = DRAWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(d) = drawn.iter().find(|d| d.0 == *id && d.1 == gold) {
        return Some(d.2.clone());
    }
    let map = Arc::new(shape(dressed(text).as_bytes(), SIDE)?);
    drawn.retain(|d| d.1 == gold);
    drawn.push((id, gold, map.clone()));
    Some(map)
}

/// A drawing in the color that was picked.
fn dressed(svg: &str) -> String {
    [CREAM, GOLD, 0xD08B2F, 0x8F5A1A].iter().fold(svg.to_string(), |text, shade| {
        let [r, g, b] = theme::turned(*shade);
        text.replace(&format!("#{shade:06x}"), &format!("#{r:02x}{g:02x}{b:02x}"))
    })
}

/// A well known logo in one color, if one of these names is known.
fn brand(names: &[&str]) -> Option<Pixmap> {
    const LOGOS: &str = include_str!("../data/brands.txt");
    let names = names.iter().map(|n| n.to_lowercase()).collect::<Vec<_>>();
    let known = |ids: &str| ids.split(' ').any(|i| names.iter().any(|n| n == i));
    let (_, path) = LOGOS.lines().filter_map(|l| l.split_once('\t')).find(|(ids, _)| known(ids))?;
    // With as much room around as the other ones have.
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-2 -2 28 28\"><defs><linearGradient id=\"g\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\
         <stop stop-color=\"#ffe3b0\"/><stop offset=\"1\" stop-color=\"#e9a23d\"/></linearGradient></defs><path fill=\"url(#g)\" d=\"{path}\"/></svg>"
    );
    shape(dressed(&svg).as_bytes(), SIDE)
}

/// The icon of an app in gold and black, as large as the others.
fn in_theme(map: &Pixmap) -> Option<Pixmap> {
    let mut own = map.clone();
    let (l, t, r, b) = oneink::paint(own.data_mut(), map.width() as usize, [0x14110D, 0xB87422, GOLD, CREAM].map(theme::turned))?;
    let (w, h) = ((r - l) as f32, (b - t) as f32);
    let mut out = Pixmap::new(SIDE, SIDE)?;
    let scale = 0.86 * SIDE as f32 / w.max(h);
    let at = Transform::from_translate(-(l as f32) - w / 2.0, -(t as f32) - h / 2.0).post_scale(scale, scale);
    let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
    out.draw_pixmap(0, 0, own.as_ref(), &paint, at.post_translate(SIDE as f32 / 2.0, SIDE as f32 / 2.0), None);
    Some(out)
}

/// An icon by its name. `extra` is a folder of the app itself, or empty.
pub fn named(name: &str, extra: &str) -> Option<Pixmap> {
    let own = Path::new(extra);
    let tries =
        ["", "hicolor/scalable/status", "hicolor/scalable/apps", "hicolor/48x48/apps", "hicolor/32x32/apps", "hicolor/24x24/status"];
    let near = tries.iter().flat_map(|f| [own.join(f).join(format!("{name}.png")), own.join(f).join(format!("{name}.svg"))]);
    let near = if name.is_empty() || !own.is_absolute() { None } else { near.into_iter().find(|p| p.is_file()) };
    load(&near.or_else(|| find(name))?)
}

fn find(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let name = [".png", ".svg", ".xpm"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name);
    let folders = data().into_iter().flat_map(|d| {
        let theme = d.join("icons/hicolor");
        SIZES
            .iter()
            .flat_map(move |s| [theme.join(s).join("apps"), theme.join(s).join("status")])
            .chain([d.join("pixmaps")])
            .collect::<Vec<_>>()
    });
    folders.flat_map(|f| [f.join(format!("{name}.png")), f.join(format!("{name}.svg"))]).find(|p| p.is_file())
}

pub fn load(path: &Path) -> Option<Pixmap> {
    at_size(path, SIDE)
}

fn at_size(path: &Path, side: u32) -> Option<Pixmap> {
    let icon = if path.extension().is_some_and(|e| e == "svg") { shape(&fs::read(path).ok()?, side) } else { stored(path, side) };
    if icon.is_none() {
        eprintln!("cannot read the icon {}", path.display());
    }
    icon
}

fn shape(svg: &[u8], side: u32) -> Option<Pixmap> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let mut map = Pixmap::new(side, side)?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let scale = side as f32 / w.max(h);
    let at = Transform::from_scale(scale, scale).post_translate((side as f32 - w * scale) / 2.0, (side as f32 - h * scale) / 2.0);
    resvg::render(&tree, at, &mut map.as_mut());
    Some(map)
}

/// A picture that did not come from a file, made small.
pub fn decoded(data: &[u8]) -> Option<Pixmap> {
    let image = ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?.decode().ok()?;
    premultiplied(&image.resize(2 * SIDE, 2 * SIDE, FilterType::Triangle))
}

fn stored(path: &Path, side: u32) -> Option<Pixmap> {
    // Smooth also when a small one is made larger.
    premultiplied(&open(path)?.resize(side, side, FilterType::CatmullRom))
}

pub fn premultiplied(image: &DynamicImage) -> Option<Pixmap> {
    let image = image.to_rgba8();
    let size = IntSize::from_wh(image.width(), image.height())?;
    let mut data = image.into_raw();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u16;
        for part in &mut p[..3] {
            *part = (*part as u16 * a / 255) as u8;
        }
    }
    Pixmap::from_vec(data, size)
}

fn open(path: &Path) -> Option<DynamicImage> {
    ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()
}

/// Saves a drawing. Nobody ever sees half a file.
pub fn write(map: &Pixmap, path: &Path) -> Option<()> {
    let data = map.pixels().iter().map(|p| p.demultiply()).flat_map(|p| [p.red(), p.green(), p.blue(), p.alpha()]).collect();
    let image = image::RgbaImage::from_raw(map.width(), map.height(), data)?;
    let half = path.with_extension("half");
    image.save_with_format(&half, image::ImageFormat::Png).ok()?;
    fs::rename(half, path).ok()
}

/// Fills `out` with a picture that covers it all. False if it cannot be read.
pub fn cover(path: &Path, out: &mut [u8], width: u32, height: u32) -> bool {
    let Some(image) = open(path) else {
        eprintln!("cannot read the wallpaper {}", path.display());
        return false;
    };
    let image = image.resize_to_fill(width, height, FilterType::Triangle).to_rgb8();
    for (to, from) in out.chunks_exact_mut(4).zip(image.as_raw().chunks_exact(3)) {
        to.copy_from_slice(&[from[2], from[1], from[0], 255]);
    }
    true
}

/// The pictures that can be the wallpaper: those of LwkOS, then your own.
pub fn wallpapers() -> Vec<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let mut list = Vec::new();
    for dir in [PathBuf::from("/usr/share/backgrounds/lwkos"), home.join("Pictures/Wallpapers")] {
        let mut here: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        here.retain(|p| {
            let end = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
            ["jpg", "jpeg", "png"].contains(&end.as_str()) || reel::is_film(p)
        });
        here.sort();
        list.extend(here);
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("lwk-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn icons_from_both_kinds_of_files() {
        let dir = folder("icons");
        let svg = dir.join("a.svg");
        fs::write(
            &svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#e9a23d"/></svg>"##,
        )
        .unwrap();
        let icon = load(&svg).unwrap();
        assert_eq!((icon.width(), icon.height()), (SIDE, SIDE));
        assert_eq!(icon.pixel(64, 64).unwrap().red(), 0xE9);
        assert_eq!(icon.pixel(64, 5).unwrap().alpha(), 0);

        let png = dir.join("b.png");
        image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 100, 50, 128])).save(&png).unwrap();
        let icon = load(&png).unwrap();
        let p = icon.pixel(60, 60).unwrap();
        assert_eq!((p.red(), p.alpha()), (100, 128));

        let again = dir.join("c.png");
        write(&icon, &again).unwrap();
        let p = load(&again).unwrap().pixel(60, 60).unwrap();
        assert!((98..=101).contains(&p.red()) && p.alpha() == 128);

        assert_eq!(decoded(&fs::read(&again).unwrap()).unwrap().width(), 2 * SIDE);
        assert!(decoded(b"no picture").is_none());

        fs::write(&png, "no picture").unwrap();
        assert!(load(&png).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn icons_in_gold_and_black() {
        let mut map = Pixmap::new(64, 64).unwrap();
        map.fill(tiny_skia::Color::from_rgba8(88, 101, 242, 255));
        let white = tiny_skia::Rect::from_xywh(24.0, 24.0, 16.0, 16.0).unwrap();
        let mut ink = tiny_skia::Paint::default();
        ink.set_color_rgba8(255, 255, 255, 255);
        map.fill_rect(white, &ink, Transform::identity(), None);
        let out = in_theme(&map).unwrap();
        let (mid, side) = (out.pixel(64, 64).unwrap(), out.pixel(20, 64).unwrap());
        assert!(mid.alpha() == 255 && mid.red() < 40 && side.red() > 200 && side.alpha() == 255);
        assert!(out.pixel(4, 64).unwrap().alpha() == 0 && in_theme(&Pixmap::new(8, 8).unwrap()).is_none());
    }

    #[test]
    fn drawn_ones_are_all_there() {
        for (id, text) in OWN {
            let map = own(id).unwrap();
            assert!(map.pixels().iter().filter(|p| p.alpha() > 200 && p.red() > 150).count() > 1000, "{id}");
            assert!(text.contains("#ffe3b0") && text.contains("#e9a23d"));
        }
        assert!(own("nothing").is_none());
        for id in ["com.discordapp.Discord", "com.valvesoftware.Steam", "com.spotify.Client", "opera-gx"] {
            assert!(brand(&["x", id]).is_some_and(|m| m.pixel(1, 1).unwrap().alpha() == 0), "{id}");
        }
        assert!(brand(&["", "org.example.Nothing"]).is_none());
        // Each of them can be drawn.
        for line in include_str!("../data/brands.txt").lines().filter(|l| !l.starts_with('#')) {
            let first = line.split([' ', '\t']).next().unwrap();
            assert!(brand(&[first]).is_some_and(|m| m.pixels().iter().any(|p| p.alpha() == 255)), "{first}");
        }
    }

    #[test]
    fn a_wallpaper_covers_the_screen() {
        let dir = folder("wall");
        let path = dir.join("w.png");
        image::RgbImage::from_pixel(50, 10, image::Rgb([10, 20, 30])).save(&path).unwrap();
        let mut out = vec![0; 32 * 18 * 4];
        assert!(cover(&path, &mut out, 32, 18));
        assert!(out.chunks_exact(4).all(|p| p == [30, 20, 10, 255]));
        assert!(!cover(&dir.join("none.png"), &mut out, 32, 18));
        fs::remove_dir_all(dir).unwrap();
    }
}

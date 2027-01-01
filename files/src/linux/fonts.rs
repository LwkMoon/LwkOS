//! The fonts of LwkOS: IBM Plex Sans, JetBrains Mono, and the Material icons.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};

use crate::theme::ICON_FAMILY;

static FONTS: Mutex<Option<FontDefinitions>> = Mutex::new(None);

/// Every font file there is. They are looked for by name, as each system has
/// them in other folders.
fn files() -> &'static [PathBuf] {
    static FILES: OnceLock<Vec<PathBuf>> = OnceLock::new();
    FILES.get_or_init(|| {
        let mut out = Vec::new();
        let mut folders = vec![
            PathBuf::from("/usr/share/fonts"),
            "/usr/share/fonts-droid-fallback".into(),
            crate::fsx::home().join(".local/share/fonts"),
        ];
        while let Some(dir) = folders.pop() {
            for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                match file.file_type() {
                    Ok(t) if t.is_dir() => folders.push(file.path()),
                    Ok(_) => out.push(file.path()),
                    Err(_) => {}
                }
            }
        }
        out
    })
}

fn load(names: &[&str]) -> Option<Arc<FontData>> {
    let found = names.iter().find_map(|n| files().iter().find(|f| f.file_name().is_some_and(|f| f == *n)))?;
    Some(Arc::new(FontData::from_owned(std::fs::read(found).ok()?)))
}

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let sets: [(&str, &[&str]); 4] = [
        ("text", &["IBMPlexSans-Regular.ttf", "IBMPlexSans-Regular.otf", "NotoSans-Regular.ttf", "DejaVuSans.ttf"]),
        ("mono", &["JetBrainsMono-Regular.ttf", "IBMPlexMono-Regular.ttf", "DejaVuSansMono.ttf"]),
        ("arabic", &["NotoSansArabic-Regular.ttf", "NotoNaskhArabic-Regular.ttf"]),
        ("icons", &["MaterialIcons-Regular.ttf", "MaterialIcons-Regular.woff"]),
    ];
    let mut have = Vec::new();
    for (name, files) in sets {
        if let Some(font) = load(files) {
            fonts.font_data.insert(name.into(), font);
            have.push(name);
        } else {
            crate::log::write(&format!("no font for {name}"));
        }
    }
    let list = |order: &[&str]| order.iter().filter(|n| have.contains(n)).map(|n| n.to_string()).collect::<Vec<_>>();
    for (family, order) in [
        (FontFamily::Proportional, &["text", "arabic"][..]),
        (FontFamily::Monospace, &["mono", "text", "arabic"]),
        (FontFamily::Name(ICON_FAMILY.into()), &["icons", "text"]),
    ] {
        fonts.families.entry(family).or_default().splice(0..0, list(order));
    }
    ctx.set_fonts(fonts.clone());
    *FONTS.lock().unwrap() = Some(fonts);
}

/// Scripts that IBM Plex cannot draw. Each font is loaded only the first time
/// a file name needs it.
const MORE: [(&str, &[&str], fn(char) -> bool); 5] = [
    ("cjk", &["NotoSansCJK-Regular.ttc", "DroidSansFallbackFull.ttf", "DroidSansFallback.ttf"], |c| {
        matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
    }),
    ("hindi", &["NotoSansDevanagari-Regular.ttf"], |c| matches!(c as u32, 0x0900..=0x097F)),
    ("bengali", &["NotoSansBengali-Regular.ttf"], |c| matches!(c as u32, 0x0980..=0x09FF)),
    ("thai", &["NotoSansThai-Regular.ttf"], |c| matches!(c as u32, 0x0E00..=0x0E7F)),
    ("symbols", &["NotoSansSymbols2-Regular.ttf", "DejaVuSans.ttf"], |c| matches!(c as u32, 0x2190..=0x2BFF | 0x1F000..=0x1FAFF)),
];

pub fn ensure_fonts_for<'a>(ctx: &Context, names: impl Iterator<Item = &'a str>) {
    static TRIED: AtomicU32 = AtomicU32::new(0);
    let tried = TRIED.load(Ordering::Relaxed);
    let mut wanted = 0;
    for c in names.flat_map(str::chars).filter(|&c| c as u32 >= 0x0900) {
        for (i, (_, _, fits)) in MORE.iter().enumerate() {
            if tried & (1 << i) == 0 && fits(c) {
                wanted |= 1 << i;
            }
        }
    }
    if wanted == 0 {
        return;
    }
    // Also if the font is missing, or it would be looked for forever.
    TRIED.fetch_or(wanted, Ordering::Relaxed);
    let mut held = FONTS.lock().unwrap();
    let Some(fonts) = held.as_mut() else { return };
    for (i, (name, files, _)) in MORE.iter().enumerate() {
        if wanted & (1 << i) == 0 {
            continue;
        }
        let Some(font) = load(files) else { continue };
        fonts.font_data.insert((*name).into(), font);
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push((*name).into());
        }
    }
    ctx.set_fonts(fonts.clone());
}

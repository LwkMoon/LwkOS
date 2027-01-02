//! What Windows brings along and Linux does not: the Properties window, the
//! question which app should open a file, and a quick look with Space.

use std::ffi::CStr;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Key, Margin, Rect, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2};

use crate::app::{Act, App, Drag, SizeState, modal};
use crate::apps;
use crate::fsx;
use crate::icons;
use crate::preview::State as Seen;
use crate::theme::*;
use crate::widgets::*;
use crate::winshell;

/// What is open on top of the window.
#[derive(Default)]
pub struct Desk {
    sheet: Option<Sheet>,
    /// Looking at one file after the other.
    look: bool,
    /// Files of somebody else are over the window.
    visiting: bool,
    /// They were let go in this frame.
    pub let_go: bool,
}

enum Sheet {
    Info(Box<Info>),
    OpenWith { path: PathBuf, kind: String, apps: Vec<apps::App>, known: usize, search: String, always: bool, focus: bool },
}

/// The dim word in front of a fact.
fn what(ui: &mut Ui, word: &str) {
    ui.allocate_ui_with_layout(vec2(96.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(96.0);
        ui.label(egui::RichText::new(word).color(TEXT_DIM));
    });
}

struct Info {
    path: PathBuf,
    kind: String,
    is_dir: bool,
    size: u64,
    modified: String,
    leads_to: Option<PathBuf>,
    was: Option<PathBuf>,
    owner: String,
    own: bool,
    mode: u32,
    opener: Option<String>,
    error: Option<String>,
}

fn user_name(id: u32) -> String {
    let (mut room, mut entry, mut found) = (vec![0 as libc::c_char; 4096], unsafe { std::mem::zeroed::<libc::passwd>() }, std::ptr::null_mut());
    // SAFETY: everything the call writes to is ours and as long as it is told.
    unsafe {
        let asked = libc::getpwuid_r(id, &mut entry, room.as_mut_ptr(), room.len(), &mut found);
        if asked == 0 && !found.is_null() { CStr::from_ptr(entry.pw_name).to_string_lossy().into_owned() } else { id.to_string() }
    }
}

impl Info {
    fn of(path: PathBuf) -> Option<Self> {
        let own = std::fs::symlink_metadata(&path).ok()?;
        let meta = std::fs::metadata(&path).unwrap_or_else(|_| own.clone());
        let kind = apps::kind_of(&path);
        let opener = (!meta.is_dir()).then(|| apps::for_kind(&kind)).and_then(|a| a.into_iter().next()).map(|a| a.name);
        Some(Info {
            is_dir: meta.is_dir(),
            size: meta.len(),
            modified: fsx::say_time(fsx::stamp(&meta)),
            leads_to: fsx::is_link(&own).then(|| std::fs::read_link(&path).ok()).flatten(),
            was: winshell::in_bin(&path).then(|| winshell::came_from(&path)).flatten(),
            owner: user_name(meta.uid()),
            // SAFETY: a plain call.
            own: meta.uid() == unsafe { libc::getuid() },
            mode: meta.permissions().mode(),
            kind,
            opener,
            error: None,
            path,
        })
    }

    /// Switches one right on or off.
    fn set(&mut self, bits: u32, on: bool) {
        let mode = (if on { self.mode | bits } else { self.mode & !bits }) & 0o7777;
        match std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(mode)) {
            Ok(()) => (self.mode, self.error) = (mode, None),
            Err(e) => self.error = Some(e.to_string()),
        }
        // A stick with FAT says yes and changes nothing.
        if let Ok(m) = std::fs::metadata(&self.path) {
            if m.permissions().mode() & 0o777 != mode & 0o777 {
                self.mode = m.permissions().mode();
                self.error = Some("This drive does not keep rights".into());
            }
        }
    }
}

/// The kind in words: "PNG image", not image/png.
fn say_kind(kind: &str, path: &Path) -> String {
    let end = path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
    let what = match kind {
        "inode/directory" => return "Folder".into(),
        "application/x-executable" | "application/x-pie-executable" => return "Program".into(),
        "application/vnd.appimage" | "application/x-iso9660-appimage" => return "App in one file (AppImage)".into(),
        k if k.starts_with("image/") => "image",
        k if k.starts_with("video/") => "video",
        k if k.starts_with("audio/") => "sound",
        k if k.starts_with("text/") => "text",
        k if k.starts_with("font/") => "font",
        _ => "file",
    };
    if end.is_empty() || end.len() > 10 { format!("{}{}", what[..1].to_uppercase(), &what[1..]) } else { format!("{end} {what}") }
}

impl App {
    pub fn covered(&self) -> bool {
        self.desk.sheet.is_some() || self.desk.look
    }

    pub fn show_info(&mut self, path: PathBuf) {
        match Info::of(path.clone()) {
            Some(info) => {
                if info.is_dir {
                    self.calc_size(path);
                }
                self.desk.look = false;
                self.desk.sheet = Some(Sheet::Info(Box::new(info)));
            }
            None => self.flash("It is not there any more".to_owned()),
        }
    }

    pub fn ask_opener(&mut self, path: PathBuf) {
        let kind = apps::kind_of(&path);
        let mut list = apps::for_kind(&kind);
        let known = list.len();
        let more: Vec<apps::App> = apps::all().into_iter().filter(|a| !list.contains(a)).collect();
        list.extend(more);
        self.desk.look = false;
        self.desk.sheet =
            Some(Sheet::OpenWith { path, kind, apps: list, known, search: String::new(), always: known == 0, focus: true });
    }

    pub fn toggle_look(&mut self) {
        self.desk.look = !self.desk.look && self.t().cursor.is_some();
    }

    /// Everything of this file that is open. Called once in every frame.
    pub fn desk_windows(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        self.quick_look(ui, acts);
        match self.desk.sheet.take() {
            Some(Sheet::Info(info)) => self.info_window(ui, info),
            Some(Sheet::OpenWith { path, kind, apps, known, search, always, focus }) => {
                self.opener_window(ui, path, kind, apps, known, search, always, focus)
            }
            None => {}
        }
    }

    fn info_window(&mut self, ui: &mut Ui, mut info: Box<Info>) {
        let ctx = ui.ctx().clone();
        let (mut close, mut change) = (ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter)), false);
        let size = match self.sizes.get(&info.path) {
            _ if !info.is_dir && info.size < 1024 => fsx::format_size(info.size),
            _ if !info.is_dir => format!("{}  ({} bytes)", fsx::format_size(info.size), fsx::commas(info.size)),
            Some(SizeState::Done(bytes, files)) => format!("{} in {files} files", fsx::format_size(*bytes)),
            _ => "Counting...".to_owned(),
        };
        modal(&ctx, "lwk_info", |ui| {
            ui.set_width(430.0);
            let name = info.path.file_name().map_or_else(|| "/".into(), |n| n.to_string_lossy().into_owned());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                let end = info.path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
                icons::paint(ui.painter(), r, info.is_dir, &end);
                ui.add(egui::Label::new(egui::RichText::new(&name).size(17.0).color(TEXT)).wrap());
            });
            ui.add_space(10.0);
            let mut row = |k: &str, v: &str| {
                ui.horizontal(|ui| {
                    what(ui, k);
                    ui.add(egui::Label::new(egui::RichText::new(v).color(TEXT)).wrap());
                });
            };
            row("Kind", &say_kind(&info.kind, &info.path));
            row("Size", &size);
            row("Modified", &info.modified);
            row("Where", &info.path.parent().map(|p| p.display().to_string()).unwrap_or_default());
            if let Some(to) = &info.leads_to {
                row("Leads to", &to.display().to_string());
            }
            if let Some(was) = &info.was {
                row("Was in", &was.parent().unwrap_or(was).display().to_string());
            }
            row("Belongs to", &if info.own { format!("{} (you)", info.owner) } else { info.owner.clone() });
            if !info.is_dir {
                // As high as the button, or the words would hang above it.
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    what(ui, "Opens with");
                    ui.label(egui::RichText::new(info.opener.as_deref().unwrap_or("Nothing yet")).color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| change = dialog_btn(ui, "Change", false).clicked());
                });
            }
            if info.own {
                ui.add_space(12.0);
                ui.label(egui::RichText::new("RIGHTS").size(11.0).strong().color(TEXT_DIM));
                ui.add_space(2.0);
                let mut switch = |label: &str, bits: u32, info: &mut Info| {
                    let mut on = info.mode & bits != 0;
                    if check_row(ui, &mut on, label).clicked() {
                        info.set(bits, on);
                    }
                };
                switch("You may change it", 0o200, &mut info);
                if info.is_dir {
                    switch("Others on this PC may look inside", 0o055, &mut info);
                } else {
                    switch("Others on this PC may read it", 0o044, &mut info);
                    switch("May run as a program", 0o111, &mut info);
                }
            }
            if let Some(e) = &info.error {
                ui.label(egui::RichText::new(e).size(12.5).color(DANGER));
            }
            ui.add_space(14.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 32.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close |= dialog_btn(ui, "Done", true).clicked();
            });
        });
        if change {
            self.ask_opener(info.path);
        } else if !close {
            self.desk.sheet = Some(Sheet::Info(info));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn opener_window(
        &mut self,
        ui: &mut Ui,
        path: PathBuf,
        kind: String,
        list: Vec<apps::App>,
        known: usize,
        mut search: String,
        mut always: bool,
        focus: bool,
    ) {
        let ctx = ui.ctx().clone();
        let (mut close, enter) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        let mut with = None;
        modal(&ctx, "lwk_open_with", |ui| {
            ui.set_width(400.0);
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            ui.add(egui::Label::new(egui::RichText::new(format!("Open \"{name}\" with")).size(17.0).color(TEXT)).wrap());
            ui.add_space(8.0);
            let field = ui.add(TextEdit::singleline(&mut search).hint_text("Look for an app").desired_width(400.0));
            if focus {
                field.request_focus();
            }
            ui.add_space(6.0);
            let wanted = search.trim().to_lowercase();
            let shown: Vec<(usize, &apps::App)> =
                list.iter().enumerate().filter(|(_, a)| wanted.is_empty() || a.name.to_lowercase().contains(&wanted)).collect();
            if enter {
                with = shown.first().map(|(_, a)| (*a).clone());
            }
            ScrollArea::vertical().max_height(280.0).auto_shrink([false, true]).show(ui, |ui| {
                for (i, app) in &shown {
                    if *i == known && known > 0 && wanted.is_empty() {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("OTHER APPS").size(11.0).strong().color(TEXT_DIM));
                    }
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                    let t = hover_t(ui, resp.id, resp.hovered());
                    paint_hover(ui.painter(), r, t, 6, resp.is_pointer_button_down_on());
                    let color = lerp_color(TEXT, GOLD_LIGHT, t);
                    ui.painter().text(pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, &app.name, egui::FontId::proportional(13.5), color);
                    if *i == 0 && known > 0 {
                        ui.painter().text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, "the usual one", egui::FontId::proportional(12.0), TEXT_DIM);
                    }
                    if resp.clicked() {
                        with = Some((*app).clone());
                    }
                }
                if shown.is_empty() {
                    ui.label(egui::RichText::new("No app here is called that. LwkStore has more.").color(TEXT_DIM));
                }
            });
            ui.add_space(8.0);
            check_row(ui, &mut always, &format!("Always open a {} with it", say_kind(&kind, &path)));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if dialog_btn(ui, "Look in LwkStore", false).clicked() {
                    apps::start(std::process::Command::new("lwkstore").arg(search.trim()));
                    close = true;
                }
                close |= dialog_btn(ui, "Cancel", false).clicked();
            });
        });
        if let Some(app) = with {
            if always {
                if let Err(e) = apps::make_usual(&kind, &app) {
                    self.flash(format!("It was not remembered: {e}"));
                }
            }
            if !apps::run(&app, &[path]) {
                self.flash(format!("{} does not start", app.name));
            }
        } else if !close {
            self.desk.sheet = Some(Sheet::OpenWith { path, kind, apps: list, known, search, always, focus: false });
        }
    }

    fn quick_look(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        if !self.desk.look {
            return;
        }
        let item = self.t().cursor.and_then(|c| {
            let e = self.t().entries.get(c)?;
            Some((c, self.t().path_of(c)?, e.is_dir, e.ext().to_owned(), e.name.clone(), e.size, e.modified))
        });
        let Some((idx, path, is_dir, end, name, size, modified)) = item else {
            self.desk.look = false;
            return;
        };
        let (close, open, step) = ui.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            let close = i.consume_key(none, Key::Space) || i.consume_key(none, Key::Escape);
            let open = i.consume_key(none, Key::Enter);
            let back = i.consume_key(none, Key::ArrowLeft) || i.consume_key(none, Key::ArrowUp);
            let on = i.consume_key(none, Key::ArrowRight) || i.consume_key(none, Key::ArrowDown);
            (close, open, on as isize - back as isize)
        });
        if close || open {
            self.desk.look = false;
            if open {
                acts.push(Act::Open(idx));
            }
            return;
        }
        if step != 0 {
            self.tm().move_by(step, false, false);
            ui.ctx().request_repaint();
        }
        let ctx = ui.ctx().clone();
        self.preview.request(path.clone(), is_dir, &end, &ctx);
        // Of videos and PDFs the first picture.
        let key = (path.clone(), 1024);
        let drawn = matches!(icons::category(&end), icons::Cat::Video | icons::Cat::Pdf) || end == "svg";
        let thumb = if drawn && !is_dir { self.thumbs.get(&key).cloned() } else { Some(None) };
        if thumb.is_none() {
            self.thumb_wanted.borrow_mut().push(key);
            self.request_thumbs();
        }
        let page = ctx.content_rect();
        let most = page.size() * 0.8;
        let response = egui::Modal::new(Id::unique("lwk_look"))
            .backdrop_color(Color32::from_black_alpha(170))
            .frame(egui::Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(14)))
            .show(&ctx, |ui| {
                ui.set_min_width(360.0);
                let room = vec2(most.x - 28.0, most.y - 70.0);
                let picture = |ui: &mut Ui, tex: &egui::TextureHandle| {
                    let s = tex.resolution_vec2();
                    let scale = (room.x / s.x).min(room.y / s.y).min(1.0);
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Image::new(egui::load::SizedTexture::new(tex.id(), s * scale)).corner_radius(6));
                    });
                };
                match (&self.preview.state, &thumb) {
                    (_, Some(Some(tex))) => picture(ui, tex),
                    (Seen::Image(tex, _), _) => picture(ui, tex),
                    (Seen::Text(text, _), _) => {
                        ui.set_width((room.x).min(820.0));
                        ScrollArea::vertical().max_height(room.y).auto_shrink([false, true]).show(ui, |ui| {
                            ui.label(egui::RichText::new(text.as_str()).monospace().size(12.5).color(TEXT));
                        });
                    }
                    (Seen::Loading, _) | (_, None) => {
                        let (r, _) = ui.allocate_exact_size(vec2(360.0, 200.0), Sense::hover());
                        spinner(ui, r.center(), 12.0);
                    }
                    _ => {
                        let (r, _) = ui.allocate_exact_size(vec2(360.0, 180.0), Sense::hover());
                        icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(130.0, 130.0)), is_dir, &end);
                    }
                }
                ui.add_space(8.0);
                let more = match &self.preview.state {
                    Seen::Image(_, [w, h]) => format!("{w} x {h}   {}", fsx::format_size(size)),
                    Seen::Folder { files, folders } => format!("{files} files, {folders} folders"),
                    _ => fsx::format_size(size),
                };
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(&name).size(15.0).color(TEXT));
                    ui.label(egui::RichText::new(format!("{more}   {}", fsx::say_time(modified))).size(12.0).color(TEXT_DIM));
                });
            });
        if response.should_close() {
            self.desk.look = false;
        }
    }

    // -----------------------------------------------------------------------
    // Files dragged in from somewhere else

    /// Before the frame: such files count as if they were dragged in here.
    pub fn visitors(&mut self) {
        match crate::dnd::hovering() {
            Some((paths, own)) if !self.desk.visiting => {
                let src_dir = paths[0].parent().unwrap_or(Path::new("/")).to_path_buf();
                let label = if paths.len() == 1 {
                    paths[0].file_name().unwrap_or_default().to_string_lossy().into_owned()
                } else {
                    format!("{} items", paths.len())
                };
                self.drag = Some(Drag { paths, src_dir, label, copy: !own });
                self.desk.visiting = true;
            }
            None if self.desk.visiting => {
                self.drag = None;
                self.desk.visiting = false;
            }
            _ => {}
        }
    }

    pub fn has_visitors(&self) -> bool {
        self.desk.visiting && !self.desk.let_go
    }

    /// After the frame. What was let go on no folder goes into the open one.
    pub fn visitors_land(&mut self, ui: &Ui) {
        if !std::mem::take(&mut self.desk.let_go) {
            return;
        }
        if self.desk.visiting && self.drag.is_some() {
            if let Some(dir) = self.t().loc.dir().cloned() {
                let mods = ui.input(|i| i.modifiers);
                self.drop_on(dir, mods.command, mods.shift);
            }
        }
        self.drag = None;
        self.desk.visiting = false;
        crate::dnd::done();
    }
}

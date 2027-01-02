// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// The Open Project window (2.0.0-alpha phase 3b, DEC-136, the author's choice "A" of docs/release/open-project): the recent projects on the left, on
// the right what the chosen one is (board, part, top module, files, last change, bitstream), or why it cannot be opened. The field on top searches
// by name; a folder path typed or pasted there (or chosen with Browse) is looked at in the same way, and a folder that is no project shows the
// projects inside it. In SIMILERA Web the list holds the projects kept in the browser. Folders are read in the background: a USB or network
// drive that does not answer must not stop the window. Nothing is ever deleted here: "Remove from list" only forgets the entry.
use crate::icons::{self, Icon};
use crate::stepstat::{self, Fresh};
use crate::theme::Palette;
use crate::ui_wizard::{button, caps, note};
use crate::web::WEB;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui};
use similera_core::board::BoardPack;
use similera_core::flow::Step;
use similera_core::fsx::{self, PathExt as _};
use similera_core::project::{self, Kind, Project};
use similera_core::timeutil::{self, Tm};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

const TITLE: &str = "Open Project";
/// Entries looked at, and projects listed, inside a folder that is no project itself.
const INNER_LOOK: usize = 400;
const INNER_MAX: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub enum St {
    Project,
    Missing,
    /// readable, but no project: the reason, and the project folders one level below
    Not(String, Vec<PathBuf>),
}

/// What the window says about one folder.
#[derive(Clone, Debug)]
pub struct Info { pub name: String, pub st: St, pub part: String, /** the part is in no pack of this version */ pub part_unknown: bool, pub top: String, /** id and title */ pub board: Option<(String, String)>, pub files: String, pub changed: Option<SystemTime>, pub bit: String }

fn count(n: usize, one: &str, many: &str) -> String { format!("{n} {}", if n == 1 { one } else { many }) }

fn has_design(dir: &Path) -> bool {
    dir.join("similera.proj").fs_is_file() || fsx::read_dir(dir).map_or(false, |rd| rd.filter_map(|e| e.ok()).take(INNER_LOOK).any(|e| matches!(project::classify(&e.file_name().to_string_lossy()), Some((_, Kind::Design | Kind::Schematic)))))
}

/// The project folders directly inside `dir`, by name.
pub fn projects_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fsx::read_dir(dir).map(|rd| rd.filter_map(|e| e.ok()).take(INNER_LOOK).map(|e| e.path()).filter(|p| p.fs_is_dir() && has_design(p)).collect()).unwrap_or_default();
    v.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    v.truncate(INNER_MAX);
    v
}

/// Reads a folder as Open would, without opening it.
pub fn look(dir: &Path) -> Info {
    let folder = dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().to_string());
    let none = |st: St| Info { name: folder.clone(), st, part: String::new(), part_unknown: false, top: String::new(), board: None, files: String::new(), changed: None, bit: String::new() };
    if !dir.fs_exists() { return none(St::Missing); }
    if !dir.fs_is_dir() { return none(St::Not("This is a file. Choose the folder it is in.".into(), vec![])); }
    let p = match Project::load(dir) {
        Ok(p) => p,
        Err(e) => {
            let inner = projects_in(dir);
            let why = if dir.join("similera.proj").fs_is_file() || !e.starts_with("no .v") { format!("This project cannot be opened: {e}.") } else { "This folder is not a project: it holds no Verilog, SystemVerilog, schematic or pin files.".into() };
            return none(St::Not(why, inner));
        }
    };
    let n = |k: Kind| p.docs.iter().filter(|d| d.kind == k).count();
    let mut files = vec![];
    if n(Kind::Design) > 0 { files.push(count(n(Kind::Design), "design file", "design files")); }
    if n(Kind::Schematic) > 0 { files.push(count(n(Kind::Schematic), "schematic", "schematics")); }
    if n(Kind::Sim) > 0 { files.push(count(n(Kind::Sim), "testbench", "testbenches")); }
    if n(Kind::Constraint) > 0 { files.push(count(n(Kind::Constraint), "pin file", "pin files")); }
    let mtime = |f: &Path| fsx::metadata(f).and_then(|m| m.modified()).ok();
    let changed = p.docs.iter().map(|d| d.path.clone()).chain([dir.join("similera.proj")]).filter_map(|f| mtime(&f)).max();
    // the board: the project's own key, else the board of its part when the project file names the part
    let proj_file = dir.join("similera.proj").fs_is_file();
    let board = p.get("board").and_then(similera_core::newproject::board_info).map(|b| (b.id, b.title)).or_else(|| if proj_file { BoardPack::for_part(&p.part).map(|b| (b.id, b.title)) } else { None });
    let part_unknown = similera_core::pack::installed(|r| r.has_packs() && !r.devices().iter().any(|d| d.parts.iter().any(|x| x.name == p.part))).unwrap_or(false);
    let b = &stepstat::status(&p, &[])[2];
    debug_assert_eq!(b.step, Step::Bit);
    let bit = match &b.fresh {
        Fresh::NotBuilt => "not built yet".to_string(),
        f => format!("built {}{}", mtime(&b.output).map_or_else(String::new, |t| when(t, timeutil::now())), match f { Fresh::Stale(n) => format!("; {n} changed since"), _ => ", up to date".into() }),
    };
    Info { name: p.name.clone(), st: St::Project, part: if proj_file { p.part.clone() } else { String::new() }, part_unknown: part_unknown && proj_file, top: p.top.clone(), board, files: if files.is_empty() { "no source files yet".into() } else { files.join(", ") }, changed, bit }
}

/// Seconds of a civil time since 1970 (days-from-civil, Howard Hinnant).
fn civil(t: &Tm) -> i64 {
    let y = t.y as i64 - (t.mo <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((t.mo as i64 + 9) % 12) + 2) / 5 + t.d as i64 - 1;
    (era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468) * 86400 + (t.h * 3600 + t.mi * 60 + t.s) as i64
}

/// A file time in the PC's local time.
fn local(t: SystemTime, now: Tm) -> Tm {
    // the clock through web_time: std's has no "now" in a browser
    let utc = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    timeutil::from_epoch((civil(&now) - (utc - t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))).max(0) as u64)
}

/// `today 19:42`, `yesterday 08:05`, `20 Dec`, `3 Mar 2025`.
fn when_tm(t: Tm, now: Tm) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match civil(&now).div_euclid(86400) - civil(&t).div_euclid(86400) {
        0 => format!("today {:02}:{:02}", t.h, t.mi),
        1 => format!("yesterday {:02}:{:02}", t.h, t.mi),
        _ => format!("{} {}{}", t.d, M[(t.mo as usize).clamp(1, 12) - 1], if t.y == now.y { String::new() } else { format!(" {}", t.y) }),
    }
}
fn when(t: SystemTime, now: Tm) -> String { when_tm(local(t, now), now) }

/// Whether the text of the field is a folder path, not a name to search for.
fn is_path(s: &str) -> bool { s.contains(['/', '\\', ':', '"']) }

pub struct State {
    pub open: bool,
    pub text: String,
    /// the chosen row; `None`: the folder of the field itself
    sel: Option<usize>,
    focus: bool,
    scroll: bool,
    seen: HashMap<PathBuf, Option<Info>>,
    tx: Sender<(PathBuf, Info)>, rx: Receiver<(PathBuf, Info)>,
    /// why the last try to open failed
    pub err: Option<String>,
}
impl Default for State { fn default() -> Self { let (tx, rx) = channel(); State { open: false, text: String::new(), sel: None, focus: false, scroll: false, seen: HashMap::new(), tx, rx, err: None } } }

pub enum Out { None, /** make a new project instead */ New, Open(PathBuf), /** take it off the recent list */ Forget(PathBuf), Zip }

impl State {
    /// Opens the window with the first recent project chosen; everything is read again.
    pub fn open_dialog(&mut self) { *self = State { open: true, focus: true, sel: Some(0), ..Default::default() }; }
    fn set_text(&mut self, t: String) { self.text = t; self.typed(); }
    fn typed(&mut self) { self.sel = if is_path(&self.text) { None } else { Some(0) }; self.err = None; }
    fn info(&mut self, ctx: &egui::Context, dir: &Path) -> Option<Info> {
        while let Ok((d, i)) = self.rx.try_recv() { self.seen.insert(d, Some(i)); }
        if let Some(i) = self.seen.get(dir) { return i.clone(); }
        self.seen.insert(dir.to_path_buf(), None);
        let (tx, d, c) = (self.tx.clone(), dir.to_path_buf(), ctx.clone());
        similera_core::task::spawn(move || { let i = look(&d); let _ = tx.send((d, i)); c.request_repaint(); });
        while let Ok((d, i)) = self.rx.try_recv() { self.seen.insert(d, Some(i)); }
        self.seen.get(dir).cloned().flatten()
    }
    /// The list on the left: its heading and folders.
    fn rows(&mut self, ctx: &egui::Context, recents: &[PathBuf]) -> (String, Vec<PathBuf>) {
        if is_path(&self.text) {
            let d = crate::dlgutil::typed_path(&self.text);
            return match self.info(ctx, &d).map(|i| i.st) {
                Some(St::Not(_, inner)) if !inner.is_empty() => (format!("Projects inside {}", d.file_name().map_or_else(|| d.display().to_string(), |n| n.to_string_lossy().to_string())), inner),
                _ => ("Chosen folder".into(), vec![d]),
            };
        }
        let q = self.text.trim().to_lowercase();
        let v: Vec<PathBuf> = recents.iter().filter(|d| q.is_empty() || d.file_name().map_or(false, |n| n.to_string_lossy().to_lowercase().contains(&q)) || self.seen.get(*d).and_then(|i| i.as_ref()).map_or(false, |i| i.name.to_lowercase().contains(&q))).cloned().collect();
        (if WEB { "Projects in this browser" } else { "Recent projects" }.into(), v)
    }
}

/// One line of text cut at `w` with an ellipsis.
fn line(ui: &Ui, t: &str, size: f32, c: Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    let mut j = egui::text::LayoutJob::simple_singleline(t.into(), FontId::proportional(size), c);
    j.wrap = egui::text::TextWrapping::truncate_at_width(w.max(10.0));
    ui.painter().layout_job(j)
}

/// A small drawing of the project's board (our own simplified shape: chip, digits, switches, LEDs), or a folder.
fn picture(ui: &Ui, p: &Palette, r: Rect, board: Option<&str>, dim: bool) {
    let pt = ui.painter();
    let Some(id) = board else { icons::paint(pt, r.center(), r.height() * 0.36, Icon::Folder, if dim { p.dim } else { p.accent }); return };
    let s = (r.width() / 50.0).min(r.height() / 40.0);
    let o = r.center() - vec2(25.0, 20.0) * s;
    let q = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(o + vec2(x, y) * s, vec2(w, h) * s);
    let c = |r, g, b| Color32::from_rgb(r, g, b);
    pt.rect_filled(q(1.0, 1.0, 48.0, 38.0), CornerRadius::same(2), c(0x24, 0x27, 0x2c));
    pt.rect_stroke(q(1.0, 1.0, 48.0, 38.0), CornerRadius::same(2), Stroke::new(1.0, c(0x6b, 0x74, 0x80)), StrokeKind::Inside);
    pt.rect_filled(q(19.0, 13.0, 12.0, 12.0), CornerRadius::ZERO, c(0x0c, 0x0d, 0x0f));
    pt.rect_stroke(q(19.0, 13.0, 12.0, 12.0), CornerRadius::ZERO, Stroke::new(0.8, c(0x8a, 0x94, 0xa4)), StrokeKind::Inside);
    pt.rect_filled(q(6.0, 0.0, 7.0, 6.0), CornerRadius::ZERO, c(0xa9, 0xb1, 0xbd));
    if !id.starts_with("nexys_a7") { return; }
    pt.rect_filled(q(33.0, 0.0, 9.0, 6.0), CornerRadius::ZERO, c(0x34, 0x66, 0xb0));
    pt.rect_filled(q(5.0, 24.0, 12.0, 6.0), CornerRadius::ZERO, c(0x5a, 0x17, 0x17));
    for i in 0..3 { pt.rect_filled(q(6.0 + 3.0 * i as f32, 25.5, 2.0, 3.0), CornerRadius::ZERO, c(0xe0, 0x50, 0x50)); }
    for i in 0..12 { let x = 5.0 + 3.4 * i as f32; pt.rect_filled(q(x, 33.0, 1.8, 4.0), CornerRadius::ZERO, c(0xd9, 0xdf, 0xe8)); pt.rect_filled(q(x, 31.0, 1.6, 1.0), CornerRadius::ZERO, c(0x58, 0xd5, 0x8a)); }
    for (x, y) in [(41.0, 20.0), (36.5, 24.0), (45.0, 24.0), (41.0, 28.0)] { pt.circle_filled(o + vec2(x, y) * s, 1.8 * s, c(0xd9, 0xdf, 0xe8)); }
}

fn row(ui: &mut Ui, p: &Palette, dir: &Path, i: Option<&Info>, on: bool, now: Tm) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let folder = dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().to_string());
    let name = i.map_or(folder.clone(), |i| i.name.clone());
    crate::a11y::selected(&resp, &format!("Project {name}"), on);
    if on { ui.painter().rect_filled(r, CornerRadius::same(6), p.accent_soft); ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, p.accent), StrokeKind::Inside); }
    else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(6), p.hover); }
    if resp.has_focus() { ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(2.0, p.accent), StrokeKind::Inside); }
    let gone = i.map_or(false, |i| i.st == St::Missing);
    picture(ui, p, Rect::from_min_size(r.min + vec2(8.0, 9.0), vec2(45.0, 36.0)), i.and_then(|i| i.board.as_ref()).map(|b| b.0.as_str()), gone);
    let side = i.and_then(|i| i.changed).map(|t| when(t, now)).unwrap_or_default();
    let g = line(ui, &side, 12.0, p.dim, 130.0);
    let (x, w) = (r.left() + 64.0, r.width() - 64.0 - 10.0);
    ui.painter().galley(pos2(r.right() - 10.0 - g.size().x, r.center().y - g.size().y / 2.0), g.clone(), p.dim);
    let w = w - g.size().x - 8.0;
    let nm = line(ui, &name, 14.5, if gone { p.dim } else { p.text }, w);
    ui.painter().galley(pos2(x, r.top() + 8.0), nm, p.text);
    let (sub, c) = match i {
        None => ("reading...".to_string(), p.dim),
        Some(i) => match &i.st {
            St::Missing => ("folder not found".into(), p.err),
            St::Not(..) => ("not a project".into(), p.warn),
            St::Project => ([i.board.as_ref().map(|b| b.1.clone()).unwrap_or_else(|| "no board chosen".into()), if i.top.is_empty() { String::new() } else { format!("top {}", i.top) }].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "), p.dim),
        },
    };
    let g = line(ui, &sub, 12.3, c, w);
    ui.painter().galley(pos2(x, r.top() + 29.0), g, c);
    resp.on_hover_text(dir.display().to_string())
}

/// The right side: what the chosen folder is. True: "Remove from list"; the second value: "Look for it".
fn preview(ui: &mut Ui, p: &Palette, dir: &Path, i: Option<&Info>, recent: bool, err: Option<&str>, now: Tm) -> (bool, bool) {
    let (mut forget, mut seek) = (false, false);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(90.0, 72.0), Sense::hover());
        picture(ui, p, r, i.and_then(|i| i.board.as_ref()).map(|b| b.0.as_str()), i.map_or(true, |i| i.st != St::Project));
        ui.vertical(|ui| {
            ui.add_space(12.0);
            let name = i.map_or_else(|| dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().to_string()), |i| i.name.clone());
            ui.add(egui::Label::new(RichText::new(name).size(19.0).strong().color(p.text)).truncate());
            if let Some(i) = i.filter(|i| i.st == St::Project) { ui.label(match &i.board { Some(b) => RichText::new(&b.1).size(13.0).color(p.ok), None => RichText::new("no board chosen").size(13.0).color(p.dim) }); }
        });
    });
    ui.add_space(8.0);
    let Some(i) = i else { ui.label(RichText::new("Reading the folder...").color(p.dim)); return (false, false) };
    match &i.st {
        St::Project => {
            egui::Grid::new("open_proj_facts").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                let mut kv = |k: &str, v: &str| { if !v.is_empty() { ui.label(RichText::new(k).size(13.0).color(p.dim)); ui.add(egui::Label::new(RichText::new(v).size(13.0).color(p.text)).wrap()); ui.end_row(); } };
                if WEB { kv("Kept in", "this browser only"); } else { kv("Folder", &dir.display().to_string()); }
                kv("Part", &i.part);
                kv("Top module", &i.top);
                kv("Files", &i.files);
                kv("Last change", &i.changed.map(|t| when(t, now)).unwrap_or_default());
                if !WEB { kv("Bitstream", &i.bit); }
            });
            if i.part_unknown { ui.add_space(8.0); note(ui, p, Some(false), "This version of SIMILERA has no data for this part: the project opens and simulates, but it cannot be built here."); }
            if WEB { ui.add_space(8.0); note(ui, p, Some(false), "Clearing the browser's data deletes these projects. File > Export Project as Zip keeps a copy."); }
        }
        St::Missing => {
            note(ui, p, Some(true), &format!("The folder {} was not found. It may be on a USB drive that is not connected, or it was moved or deleted.", dir.display()));
            ui.add_space(8.0);
            if !WEB && button(ui, p, "Look for it...", false, true, "Choose the folder where the project is now") { seek = true; }
        }
        St::Not(why, inner) => {
            note(ui, p, Some(false), why);
            if !inner.is_empty() { ui.add_space(4.0); ui.label(RichText::new(format!("{} inside it: choose one in the list.", if inner.len() == 1 { "There is one project".into() } else { format!("There are {} projects", inner.len()) })).color(p.text)); }
        }
    }
    if let Some(e) = err { ui.add_space(8.0); note(ui, p, Some(true), e); }
    if recent && !WEB {
        ui.add_space(12.0);
        if ui.link(RichText::new("Remove from list").size(12.5)).on_hover_text("Only the entry in this list goes; nothing on the disk is deleted").clicked() { forget = true; }
    }
    (forget, seek)
}

/// The window; `recents` are the folders of the list, newest first.
pub fn show(ctx: &egui::Context, st: &mut State, p: &Palette, recents: &[PathBuf], pick_folder: &dyn Fn(&str, &str) -> Option<PathBuf>) -> Out {
    if !st.open { return Out::None; }
    let mut out = Out::None;
    let mut open = !crate::esc_top(ctx, TITLE);
    let now = timeutil::now();
    let (head, rows) = st.rows(ctx, recents);
    let infos: Vec<Option<Info>> = rows.iter().map(|d| st.info(ctx, d)).collect();
    // keyboard: arrows choose, Enter opens; only while this window is on top, and Enter not while a button has the focus
    let field = egui::Id::new("open_project_path");
    let top = ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(egui::LayerId::new(egui::Order::Middle, egui::Id::new(TITLE)));
    let mut enter = false;
    if top && !rows.is_empty() {
        let step = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) as i32 - i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) as i32);
        if step != 0 { st.sel = Some(st.sel.map_or(0, |s| (s as i32 + step).clamp(0, rows.len() as i32 - 1) as usize)); st.scroll = true; st.err = None;
            // egui moves the focus with the arrow keys as well: it stays in the field, so that typing and Enter go on working
            ctx.memory_mut(|m| { m.move_focus(egui::FocusDirection::None); m.request_focus(field); });
        }
    }
    if top && ctx.memory(|m| m.focused().map_or(true, |f| f == field)) { enter = ctx.input(|i| i.key_pressed(egui::Key::Enter)); }
    if enter { st.focus = true; } // the field gives the focus up on Enter; when nothing opens, it is wanted again
    if st.sel.map_or(false, |s| s >= rows.len()) { st.sel = if rows.is_empty() { None } else { Some(rows.len() - 1) }; }
    let typed = is_path(&st.text).then(|| crate::dlgutil::typed_path(&st.text));
    let cur: Option<PathBuf> = st.sel.and_then(|s| rows.get(s).cloned()).or(typed);
    let info = cur.as_ref().and_then(|d| st.info(ctx, d));
    let ok = info.as_ref().map_or(false, |i| i.st == St::Project);
    let (mut go, mut browse, mut cancel) = (enter && ok, false, false);
    let area = crate::dlgutil::dialog_area(ctx);
    let size = vec2(800.0f32.min(area.width() - 16.0), 540.0f32.min(area.height() - 48.0));
    let wide = size.x >= 620.0;
    egui::Window::new(TITLE).id(egui::Id::new(TITLE)).open(&mut open).collapsible(false).resizable(false).fixed_size(size).constrain_to(area)
        .anchor(Align2::CENTER_CENTER, area.center() - ctx.content_rect().center()).show(ctx, |ui| {
        // the frame's margins are part of the window: with the full width the title bar would end before the right edge
        let size = size - ui.spacing().window_margin.sum();
        ui.set_max_width(size.x); ui.set_min_size(size);
        ui.horizontal(|ui| {
            let side = if WEB { 110.0 } else { 220.0 };
            let r = ui.add(egui::TextEdit::singleline(&mut st.text).id(field).desired_width((ui.available_width() - side).max(80.0)).margin(egui::Margin::symmetric(8, 5)).hint_text(if WEB { "Search by name" } else { "Search by name, or paste a folder path" }));
            crate::a11y::lazy(&r, true, || "Search, or folder path".into());
            if std::mem::take(&mut st.focus) { r.request_focus(); }
            if r.changed() { st.typed(); }
            if !WEB && button(ui, p, "Browse...", false, true, "Choose a project folder") { browse = true; }
            if button(ui, p, "From zip...", false, true, if WEB { "Choose a .zip written by Archive Project: it is unpacked into this browser and opened" } else { "Choose a .zip written by Archive Project: it is unpacked into the folder for new projects and opened" }) { out = Out::Zip; }
        });
        ui.separator();
        let body = (ui.available_height() - 46.0).max(120.0);
        let list_w = if wide { size.x * 0.49 } else { ui.available_width() };
        let list = |ui: &mut Ui, st: &mut State, out: &mut Out, h: f32| {
            caps(ui, p, &head);
            egui::ScrollArea::vertical().id_salt("open_proj_list").auto_shrink([false, false]).max_height(h).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                if rows.is_empty() {
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(RichText::new(if !st.text.trim().is_empty() { "No project with this name in the list." } else if WEB { "No projects yet." } else { "No recent projects. Browse for a project folder, or make a new one." }).color(p.dim)).wrap());
                    if st.text.trim().is_empty() && button(ui, p, "New Project", true, true, "Close this window and make a new project") { *out = Out::New; }
                }
                for (k, d) in rows.iter().enumerate() {
                    let r = row(ui, p, d, infos[k].as_ref(), st.sel == Some(k), now);
                    if st.scroll && st.sel == Some(k) { r.scroll_to_me(None); st.scroll = false; }
                    if r.clicked() { st.sel = Some(k); st.err = None; }
                    if r.double_clicked() && infos[k].as_ref().map_or(false, |i| i.st == St::Project) { *out = Out::Open(d.clone()); }
                }
            });
        };
        let mut detail = |ui: &mut Ui, st: &mut State, out: &mut Out| {
            egui::ScrollArea::vertical().id_salt("open_proj_detail").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                let Some(d) = &cur else { return };
                let (f, s) = preview(ui, p, d, info.as_ref(), recents.contains(d), st.err.as_deref(), now);
                if f { *out = Out::Forget(d.clone()); }
                browse |= s;
            });
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(list_w, body), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(list_w); list(ui, st, &mut out, body - 22.0); });
                let (r, _) = ui.allocate_exact_size(vec2(12.0, body), Sense::hover());
                ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, p.border));
                ui.allocate_ui_with_layout(vec2(ui.available_width(), body), egui::Layout::top_down(egui::Align::Min), |ui| detail(ui, st, &mut out));
            });
        } else {
            let h = (body * 0.45).max(60.0);
            ui.allocate_ui_with_layout(vec2(list_w, h), egui::Layout::top_down(egui::Align::Min), |ui| list(ui, st, &mut out, h - 22.0));
            ui.separator();
            ui.allocate_ui_with_layout(vec2(ui.available_width(), (body - h - 12.0).max(50.0)), egui::Layout::top_down(egui::Align::Min), |ui| detail(ui, st, &mut out));
        }
        ui.separator();
        ui.horizontal(|ui| {
            if wide { ui.label(RichText::new("Up and Down choose, Enter or a double click opens").size(12.0).color(p.dim)); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, p, "Open", true, ok, if ok { "Open this project (Enter)" } else { "Choose a project first" }) { go = true; }
                if button(ui, p, "Cancel", false, true, "Close without opening anything (Esc)") { cancel = true; }
            });
        });
    });
    if go { if let Some(d) = &cur { out = Out::Open(d.clone()); } }
    if browse {
        let start = cur.as_ref().map(|d| if d.fs_is_dir() { d.parent().unwrap_or(d) } else { d.as_path() }.display().to_string()).unwrap_or_default();
        if let Some(d) = pick_folder("Open project folder", &start) { st.set_text(d.display().to_string()); }
    }
    if !open || cancel { st.open = false; }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("similera-openproj-{tag}-{}", std::process::id())); let _ = fsx::remove_dir_all(&d); fsx::create_dir_all(&d).unwrap(); d }
    fn w(d: &Path, n: &str, t: &str) { fsx::create_dir_all(d).unwrap(); fsx::write(d.join(n), t).unwrap(); }

    /// Shows the window for some frames until every folder was read; `events` go into the last frame.
    fn run(ctx: &egui::Context, st: &mut State, rec: &[PathBuf], size: egui::Vec2, events: Vec<egui::Event>) -> (Out, egui::FullOutput) {
        let (mut last, mut full) = (Out::None, None);
        let mut frame = |st: &mut State, ev: Vec<egui::Event>| {
            let ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), size)), focused: true, events: ev, ..Default::default() };
            let mut o = ctx.run_ui(ri, |ui| { let c = ui.ctx().clone(); last = show(&c, st, &crate::theme::palette(true), rec, &|_, _| None); });
            o.textures_delta.clear();
            full = Some(o);
        };
        for _ in 0..200 { frame(st, vec![]); if st.seen.values().all(|i| i.is_some()) { break; } std::thread::sleep(std::time::Duration::from_millis(5)); }
        for _ in 0..3 { frame(st, vec![]); }
        if !events.is_empty() { frame(st, events); }
        (last, full.unwrap())
    }
    fn key(k: egui::Key) -> Vec<egui::Event> { vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }] }

    #[test]
    fn a_folder_is_described_without_opening_it() {
        let r = dir("look");
        w(&r.join("a"), "similera.proj", "format=1\nname=lab one\ntop=alu\npart=xc7a100tcsg324-1\nboard=nexys_a7_100\n");
        w(&r.join("a"), "alu.v", "module alu;\nendmodule\n"); w(&r.join("a"), "tb_alu.sv", "module tb_alu;\nendmodule\n"); w(&r.join("a"), "pins.xdc", "\n");
        let i = look(&r.join("a"));
        assert_eq!((i.name.as_str(), &i.st, i.top.as_str(), i.bit.as_str()), ("lab one", &St::Project, "alu", "not built yet"));
        assert_eq!(i.files, "1 design file, 1 testbench, 1 pin file");
        assert_eq!(i.board.as_ref().map(|b| b.0.as_str()), Some("nexys_a7_100"));
        assert!(when(i.changed.unwrap(), timeutil::now()).starts_with("today") || when(i.changed.unwrap(), timeutil::now()).starts_with("yesterday"));
        // a folder of sources without a project file opens too; no board is claimed for it
        w(&r.join("b"), "x.v", "module x;\nendmodule\n");
        let i = look(&r.join("b"));
        assert!(i.st == St::Project && i.board.is_none() && i.part.is_empty() && i.top == "x");
        // missing, a file, an empty folder, a folder of projects
        assert_eq!(look(&r.join("none")).st, St::Missing);
        assert!(matches!(look(&r.join("b").join("x.v")).st, St::Not(ref t, _) if t.contains("file")));
        fsx::create_dir_all(r.join("empty")).unwrap();
        assert!(matches!(look(&r.join("empty")).st, St::Not(ref t, ref v) if t.contains("not a project") && v.is_empty()));
        assert!(matches!(look(&r).st, St::Not(_, ref v) if *v == vec![r.join("a"), r.join("b")]));
        let _ = fsx::remove_dir_all(&r);
    }

    #[test]
    fn dates_read_like_a_person_says_them() {
        let t = |y, mo, d, h, mi| Tm { y, mo, d, h, mi, s: 0 };
        let now = t(2027, 1, 1, 0, 30);
        assert_eq!(when_tm(t(2027, 1, 1, 0, 5), now), "today 00:05");
        assert_eq!(when_tm(t(2026, 12, 31, 23, 59), now), "yesterday 23:59");
        assert_eq!(when_tm(t(2026, 12, 20, 8, 0), now), "20 Dec 2026");
        assert_eq!(when_tm(t(2026, 3, 2, 8, 0), t(2026, 12, 29, 8, 0)), "2 Mar");
        for s in [0i64, 951_782_400, 1_798_000_000, 4_102_444_799] { assert_eq!(civil(&timeutil::from_epoch(s as u64)), s); }
    }

    #[test]
    fn keyboard_only_chooses_and_opens() {
        let r = dir("keys");
        for n in ["one", "two", "three"] { w(&r.join(n), "m.v", "module m;\nendmodule\n"); }
        let rec: Vec<PathBuf> = ["one", "gone", "two", "three"].iter().map(|n| r.join(n)).collect();
        let (ctx, size) = (egui::Context::default(), vec2(1280.0, 800.0));
        let mut st = State::default(); st.open_dialog();
        assert!(matches!(run(&ctx, &mut st, &rec, size, key(egui::Key::Enter)).0, Out::Open(d) if d == r.join("one")));
        // the missing one can be chosen, but Enter does not open it
        run(&ctx, &mut st, &rec, size, key(egui::Key::ArrowDown));
        assert!(matches!(run(&ctx, &mut st, &rec, size, key(egui::Key::Enter)).0, Out::None) && st.sel == Some(1));
        run(&ctx, &mut st, &rec, size, key(egui::Key::ArrowDown));
        assert!(matches!(run(&ctx, &mut st, &rec, size, key(egui::Key::Enter)).0, Out::Open(d) if d == r.join("two")));
        // typing searches; the first hit is chosen
        run(&ctx, &mut st, &rec, size, vec![egui::Event::Text("thr".into())]);
        assert_eq!(st.text, "thr", "the field has the focus when the window opens");
        assert!(matches!(run(&ctx, &mut st, &rec, size, key(egui::Key::Enter)).0, Out::Open(d) if d == r.join("three")));
        // a pasted path is looked at; a folder of projects offers them, and Enter on the folder itself does nothing
        st.set_text(format!("\"{}\"", r.display().to_string().replace('\\', "/")));
        assert!(matches!(run(&ctx, &mut st, &rec, size, key(egui::Key::Enter)).0, Out::None));
        run(&ctx, &mut st, &rec, size, key(egui::Key::ArrowDown));
        assert!(matches!(run(&ctx, &mut st, &rec, size, key(egui::Key::Enter)).0, Out::Open(d) if d == r.join("one")));
        run(&ctx, &mut st, &rec, size, key(egui::Key::Escape));
        assert!(!st.open, "Esc closes");
        let _ = fsx::remove_dir_all(&r);
    }

    #[test]
    fn everything_that_can_be_clicked_has_a_name_wide_and_narrow() {
        let r = dir("a11y");
        w(&r.join("one"), "m.v", "module m;\nendmodule\n");
        let rec = vec![r.join("one"), r.join("gone")];
        for size in [vec2(1280.0, 800.0), vec2(390.0, 700.0)] {
            for sel in 0..2 {
                let ctx = egui::Context::default(); ctx.enable_accesskit();
                let mut st = State::default(); st.open_dialog(); st.sel = Some(sel);
                let (_, o) = run(&ctx, &mut st, &rec, size, vec![]);
                let bare: Vec<String> = crate::a11y::testing::unnamed_clickables(&o).into_iter().filter(|x| !x.starts_with("Label") && !x.starts_with("ScrollBar")).collect(); // egui's own
                assert!(bare.is_empty(), "{size:?} {bare:?}");
                let names: Vec<String> = crate::a11y::testing::clickables(&o).into_iter().map(|x| x.1).collect();
                for n in ["Project one", "Project gone", "Browse...", "From zip...", "Cancel", "Remove from list"] { assert!(names.iter().any(|x| x == n), "{size:?} {sel} {n}: {names:?}"); }
                assert_eq!(names.iter().any(|x| x == "Look for it..."), sel == 1);
            }
        }
        let _ = fsx::remove_dir_all(&r);
    }
}

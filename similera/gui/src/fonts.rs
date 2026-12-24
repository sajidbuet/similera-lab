// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-16: the font of the code editor (and of all monospace text) and its size, chosen in Settings > Editor.
//
//   * Family: "" = the default = egui's built-in monospace font (what the app has always shown: the Consolas file that an earlier version looked for is
//     named consola.ttf, not consolas.ttf, so it was never loaded), "builtin" = the same (older settings files), "custom" = the font file in `editor_font_path`,
//     any other text = the family name of an installed font whose file is
//     `editor_font_path` (read from the Windows fonts folder at run time).
//   * No font is ever bundled or copied: only the path is stored. A font that is missing or fails to load gives the built-in font, the
//     Warning FNT-001 and a toast, never a panic. A custom file that is not a usable font is refused (FNT-002) and the old family stays.
//   * The installed fonts are listed by a scan on a worker thread (never on the UI thread). A font counts as fixed-pitch when the advance
//     widths of 'i' and 'W' are equal; the `post` table flag is used only when those glyphs are missing.
//   * `mono(base)` is the font of log and console text; with "follow the editor size" on, those texts scale with the editor size.
#[cfg(test)] use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx (used by the tests)
use crate::config::{Config, EDITOR_PT_MAX, EDITOR_PT_MIN};
use crate::theme::Palette;
use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId, RichText};
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::{FileRef, TableProvider};
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

pub const BUILTIN: &str = "builtin";
pub const CUSTOM: &str = "custom";
/// A custom font file may not be larger than this (FNT-002).
pub const MAX_FONT_BYTES: u64 = 20 * 1024 * 1024;
pub const DEFAULT_PT: f32 = 14.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pitch { Fixed, Proportional, Unknown }

/// One face found in the Windows fonts folder.
#[derive(Clone, Debug)]
pub struct SysFont { pub family: String, pub style: String, pub file: PathBuf, pub pitch: Pitch }

/// The saved font choice (see the module comment for the meaning of `family`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Choice { pub family: String, pub path: String }

impl Choice {
    /// The saved choice ("builtin" of older settings files is the default).
    pub fn of(cfg: &Config) -> Choice { if cfg.editor_font == BUILTIN { return Choice::default(); } Choice { family: cfg.editor_font.clone(), path: cfg.editor_font_path.clone() } }
}

/// The Windows fonts folder.
pub fn fonts_dir() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts")
}

// ---------------------------------------------------------------- reading fonts

/// Runs `f` on the first face of a font file in memory (a `.ttc` collection: its first face).
fn with_face<R>(data: &[u8], f: impl FnOnce(&FontRef) -> R) -> Option<R> {
    match FileRef::new(data).ok()? {
        FileRef::Font(face) => Some(f(&face)),
        FileRef::Collection(c) => c.get(0).ok().map(|face| f(&face)),
    }
}

fn first_name(face: &FontRef, ids: &[StringId]) -> Option<String> {
    for id in ids {
        if let Some(s) = face.localized_strings(*id).english_or_first() {
            let s = s.to_string();
            if !s.trim().is_empty() { return Some(s.trim().to_string()); }
        }
    }
    None
}

pub fn family_name(face: &FontRef) -> Option<String> { first_name(face, &[StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME]) }
fn style_name(face: &FontRef) -> String { first_name(face, &[StringId::TYPOGRAPHIC_SUBFAMILY_NAME, StringId::SUBFAMILY_NAME]).unwrap_or_default() }

/// Fixed-pitch when 'i' and 'W' have the same advance width; when one of them is missing the OpenType `post` table flag decides
/// (and a font without even that is `Unknown`).
pub fn pitch_of(face: &FontRef) -> Pitch {
    let cm = face.charmap();
    let gm = face.glyph_metrics(Size::unscaled(), LocationRef::default());
    let adv = |c: char| cm.map(c).and_then(|g| gm.advance_width(g));
    match (adv('i'), adv('W')) {
        (Some(a), Some(b)) => if (a - b).abs() < 0.5 { Pitch::Fixed } else { Pitch::Proportional },
        _ => match face.post() { Ok(p) if p.is_fixed_pitch() != 0 => Pitch::Fixed, Ok(_) => Pitch::Unknown, Err(_) => Pitch::Unknown },
    }
}

/// Every readable face (`.ttf`, `.otf`, `.ttc` first face) of a folder. Slow (reads every font file): call it on a worker thread.
pub fn scan_dir(dir: &Path) -> Vec<SysFont> {
    let mut out = vec![];
    let Ok(rd) = similera_core::fsx::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let path = e.path();
        let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "ttf" | "otf" | "ttc") { continue; }
        let Ok(md) = e.metadata() else { continue };
        if !md.is_file() || md.len() > MAX_FONT_BYTES { continue; }
        let Ok(bytes) = similera_core::fsx::read(&path) else { continue };
        if let Some(Some((family, style, pitch))) = with_face(&bytes, |f| family_name(f).map(|n| (n, style_name(f), pitch_of(f)))) {
            out.push(SysFont { family, style, file: path, pitch });
        }
    }
    out
}

/// One face per family for the chooser: the Regular face when there is one, else the first by file name; sorted by name.
pub fn family_list(all: &[SysFont]) -> Vec<SysFont> {
    let mut by: std::collections::BTreeMap<String, SysFont> = std::collections::BTreeMap::new();
    for f in all {
        let key = f.family.to_lowercase();
        let better = match by.get(&key) {
            None => true,
            Some(old) => {
                let (r_new, r_old) = (f.style.eq_ignore_ascii_case("regular"), old.style.eq_ignore_ascii_case("regular"));
                if r_new != r_old { r_new } else { f.file < old.file }
            }
        };
        if better { by.insert(key, f.clone()); }
    }
    by.into_values().collect()
}

/// A usable custom font file, read.
pub struct Loaded { pub family: String, pub pitch: Pitch, pub bytes: Vec<u8> }

/// Reads and checks a font file: a file, at most 20 MiB, a font that parses, with a character map that has the plain letters and digits.
/// The error text is the reason shown to the user (FNT-001 when a saved font fails at start, FNT-002 when a picked file is refused).
pub fn load_font(path: &Path) -> Result<Loaded, String> {
    let md = similera_core::fsx::metadata(path).map_err(|e| format!("{}: cannot be read ({e})", path.display()))?;
    if !md.is_file() { return Err(format!("{}: not a file", path.display())); }
    if md.len() > MAX_FONT_BYTES { return Err(format!("{}: larger than 20 MiB ({:.1} MiB)", path.display(), md.len() as f64 / 1048576.0)); }
    let bytes = similera_core::fsx::read(path).map_err(|e| format!("{}: cannot be read ({e})", path.display()))?;
    let info = with_face(&bytes, |f| {
        let cm = f.charmap();
        let usable = ['A', 'a', 'i', 'W', '0', '{'].iter().all(|c| cm.map(*c).is_some());
        (family_name(f), pitch_of(f), usable)
    });
    match info {
        None => Err(format!("{}: not a font file", path.display())),
        Some((_, _, false)) => Err(format!("{}: no usable character map (the letters and digits of plain code are missing)", path.display())),
        Some((fam, pitch, true)) => Ok(Loaded { family: fam.unwrap_or_else(|| path.file_stem().and_then(|s| s.to_str()).unwrap_or("custom").to_string()), pitch, bytes }),
    }
}

// ---------------------------------------------------------------- installing

/// What `build` made: the definitions, a short note, and the reason when the saved choice could not be used.
pub struct Built { pub defs: FontDefinitions, pub note: String, pub fallback: Option<String> }

/// egui's font definitions for a choice. The UI font stays Segoe UI when it is installed (as before); monospace per `choice`.
pub fn build(choice: &Choice) -> Built {
    let mut fonts = FontDefinitions::default();
    let dir = fonts_dir();
    let skip = std::env::var("SIMILERA_NO_SYSFONTS").is_ok();
    let mut note = String::new();
    let mut fallback = None;
    if !skip {
        if let Ok(b) = similera_core::fsx::read(dir.join("segoeui.ttf")) {
            fonts.font_data.insert("segoe".to_owned(), Arc::new(FontData::from_owned(b)));
            fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "segoe".to_owned());
            note.push_str("segoeui.ttf ");
        }
    }
    let put_mono = |fonts: &mut FontDefinitions, key: &str, bytes: Vec<u8>, label: &str, note: &mut String| {
        fonts.font_data.insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, key.to_owned());
        note.push_str(label);
        note.push(' ');
    };
    match choice.family.as_str() {
        "" => {
            // default: egui's built-in monospace font
        }
        BUILTIN => {}
        _ => {
            // an installed font or a custom file: both are read from `choice.path`
            if choice.path.trim().is_empty() {
                fallback = Some(format!("no font file is set for \"{}\"", choice.family));
            } else {
                match load_font(Path::new(choice.path.trim())) {
                    Ok(l) => put_mono(&mut fonts, "user_mono", l.bytes, &format!("{} ({})", l.family, choice.path.trim()), &mut note),
                    Err(e) => fallback = Some(e),
                }
            }
        }
    }
    if note.is_empty() { note = "egui built-in fonts".into(); }
    Built { defs: fonts, note, fallback }
}

/// What `install` reports: the note for the About/status text and the fallback reason (FNT-001 text), if any.
pub struct Applied { pub note: String, pub fallback: Option<String> }

#[derive(Default)]
struct Ui { applied: Option<Choice>, fallback: Option<String>, refused: Option<String>, path_text: Option<String>, scan: Scan, note: String }

#[derive(Default)]
enum Scan { #[default] Idle, Running, Done { fonts: Vec<SysFont>, ms: u128 } }

static STATE: Mutex<Option<Ui>> = Mutex::new(None);
fn st<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Ui::default))
}

/// Installs the fonts of a choice (takes effect at the start of the next pass; it is called again only when the choice changes).
pub fn install(ctx: &egui::Context, choice: &Choice) -> Applied {
    let b = build(choice);
    ctx.set_fonts(b.defs);
    st(|u| { u.applied = Some(choice.clone()); u.fallback = b.fallback.clone(); u.note = b.note.clone(); });
    Applied { note: b.note, fallback: b.fallback }
}

/// True while the saved font could not be used and the built-in one is in use (shown in Settings, in the test state dump).
pub fn fallback_active() -> bool { st(|u| u.fallback.is_some()) }

/// The text of the Warning FNT-001 for a fallback reason.
pub fn fallback_text(reason: &str) -> String { format!("{reason}: the built-in monospace font is used") }

// ---------------------------------------------------------------- log text size

static LOG_SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32
/// Log and console text follows the editor size by this factor when "follow the editor size" is on: editor size / 14, limited so that the
/// fixed row heights of those panes still fit (0.85 to 1.3).
pub fn log_scale_for(cfg: &Config) -> f32 { if cfg.log_follow { (cfg.editor_pt / DEFAULT_PT).clamp(0.85, 1.3) } else { 1.0 } }
pub fn sync_log_scale(cfg: &Config) { LOG_SCALE.store(log_scale_for(cfg).to_bits(), Ordering::Relaxed); }
/// The monospace font of log and console text at `base` points (scaled when the setting is on).
pub fn mono(base: f32) -> FontId { FontId::monospace(base * f32::from_bits(LOG_SCALE.load(Ordering::Relaxed))) }

// ---------------------------------------------------------------- Settings > Editor

#[derive(Default)]
pub struct Outcome {
    /// (message id, text) for the Messages panel: FNT-001 / FNT-002
    pub msgs: Vec<(String, String)>,
    /// a toast: (is_error, text)
    pub toast: Option<(bool, String)>,
    /// the saved settings changed
    pub changed: bool,
}

fn start_scan(ctx: &egui::Context) {
    let go = st(|u| { if matches!(u.scan, Scan::Idle) { u.scan = Scan::Running; true } else { false } });
    if !go { return; }
    let ctx = ctx.clone();
    similera_core::task::spawn(move || {
        let t = web_time::Instant::now();
        let all = scan_dir(&fonts_dir());
        let fonts = family_list(&all);
        st(|u| u.scan = Scan::Done { fonts, ms: t.elapsed().as_millis() });
        ctx.request_repaint();
    });
}

/// The Editor page of the Settings window: family, custom file, size, log text, preview, reset. Every change is applied at once.
pub fn settings_page(ui: &mut egui::Ui, cfg: &mut Config, p: &Palette) -> Outcome {
    let ctx = ui.ctx().clone();
    let mut out = Outcome::default();
    start_scan(&ctx);
    let fonts_now: Option<(Vec<SysFont>, u128)> = st(|u| match &u.scan { Scan::Done { fonts, ms } => Some((fonts.clone(), *ms)), _ => None });
    let lab = |ui: &mut egui::Ui, t: &str| { ui.allocate_ui_with_layout(egui::vec2(150.0, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.label(RichText::new(t).color(p.text)); }); };

    // ---- family
    let current_label = match cfg.editor_font.as_str() {
        "" | BUILTIN => "Built-in monospace (default)".to_string(),
        CUSTOM => format!("Custom file: {}", Path::new(&cfg.editor_font_path).file_name().and_then(|s| s.to_str()).unwrap_or("(none)")),
        n => n.to_string(),
    };
    let mut pick: Option<Choice> = None;
    ui.horizontal(|ui| {
        lab(ui, "Editor font");
        egui::ComboBox::from_id_salt("editor_font_family").selected_text(current_label).width((ui.available_width() - 8.0).clamp(180.0, 380.0)).show_ui(ui, |ui| {
            ui.set_min_width(300.0);
            if ui.selectable_label(cfg.editor_font.is_empty() || cfg.editor_font == BUILTIN, "Built-in monospace (default)").clicked() { pick = Some(Choice::default()); }
            if ui.selectable_label(cfg.editor_font == CUSTOM, "Custom file...").clicked() { pick = Some(Choice { family: CUSTOM.into(), path: cfg.editor_font_path.clone() }); }
            match &fonts_now {
                None => { ui.separator(); ui.label(RichText::new("Looking for installed fonts...").color(p.dim)); }
                Some((list, _)) => {
                    let fixed: Vec<&SysFont> = list.iter().filter(|f| f.pitch == Pitch::Fixed).collect();
                    let other: Vec<&SysFont> = list.iter().filter(|f| f.pitch == Pitch::Unknown).collect();
                    ui.separator();
                    ui.label(RichText::new(format!("Installed fixed-pitch fonts ({})", fixed.len())).size(11.5).color(p.dim));
                    for f in fixed { if ui.selectable_label(cfg.editor_font == f.family, &f.family).clicked() { pick = Some(Choice { family: f.family.clone(), path: f.file.display().to_string() }); } }
                    if !other.is_empty() {
                        ui.separator();
                        ui.label(RichText::new(format!("Other fonts, pitch not readable ({})", other.len())).size(11.5).color(p.dim));
                        for f in other { if ui.selectable_label(cfg.editor_font == f.family, &f.family).clicked() { pick = Some(Choice { family: f.family.clone(), path: f.file.display().to_string() }); } }
                    }
                }
            }
        });
    });
    if let Some(c) = pick {
        if c.family == CUSTOM && c.path.trim().is_empty() {
            // "Custom file..." without a file yet: open the file dialog at once
            if let Some(f) = pick_font_file() { try_custom(&ctx, cfg, &f.display().to_string(), &mut out); }
        } else if c.family == CUSTOM {
            try_custom(&ctx, cfg, &c.path, &mut out);
        } else {
            apply_choice(&ctx, cfg, c, &mut out);
        }
    }

    // ---- custom file
    ui.horizontal(|ui| {
        lab(ui, "Custom font file");
        let mut text = st(|u| u.path_text.clone()).unwrap_or_else(|| if cfg.editor_font == CUSTOM { cfg.editor_font_path.clone() } else { String::new() });
        let w = (ui.available_width() - 160.0).max(120.0);
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(w).hint_text("C:\\path\\to\\font.ttf (.ttf or .otf)"));
        let commit = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        st(|u| u.path_text = Some(text.clone()));
        if ui.button("Browse...").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            if let Some(f) = pick_font_file() { text = f.display().to_string(); st(|u| u.path_text = Some(text.clone())); try_custom(&ctx, cfg, &text, &mut out); }
        } else if commit && !text.trim().is_empty() { try_custom(&ctx, cfg, &text, &mut out); }
        if ui.button("Use").on_hover_text("Check the file and use it").clicked() && !text.trim().is_empty() { try_custom(&ctx, cfg, &text, &mut out); }
    });
    if let Some(e) = st(|u| u.refused.clone()) { ui.label(RichText::new(format!("FNT-002 refused: {e}. The previous font stays.")).size(12.0).color(p.err)); }
    if let Some(e) = st(|u| u.fallback.clone()) { ui.label(RichText::new(format!("FNT-001 using the built-in font: {e}")).size(12.0).color(p.warn)); }
    ui.label(RichText::new("The program never copies or bundles a font: only the path is saved. A font you pick is yours to use under its own licence.").size(12.0).color(p.dim));

    // ---- size
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        lab(ui, "Editor font size");
        let mut pt = cfg.editor_pt;
        let a = ui.add(egui::Slider::new(&mut pt, EDITOR_PT_MIN..=EDITOR_PT_MAX).step_by(0.5).suffix(" pt")).changed();
        if a { cfg.editor_pt = pt.clamp(EDITOR_PT_MIN, EDITOR_PT_MAX); out.changed = true; }
    });
    ui.label(RichText::new("Ctrl + mouse wheel over the editor, Ctrl+plus / Ctrl+minus and Ctrl+0 (reset to 14 pt) change it too, and the size is saved.").size(12.0).color(p.dim));
    ui.horizontal_wrapped(|ui| {
        if ui.checkbox(&mut cfg.log_follow, "Log and console text follows the editor size (scaled by size / 14, between 0.85 and 1.3)").changed() { out.changed = true; }
    });

    // ---- preview (the real editor font and size: the font is applied at once, so this is what the editor shows)
    ui.add_space(6.0);
    ui.label(RichText::new("PREVIEW").size(11.5).color(p.dim));
    egui::Frame::NONE.fill(p.editor).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let f = FontId::monospace(cfg.editor_pt);
        for (t, c) in [
            ("always_ff @(posedge clk) begin", p.kw),
            ("  q <= (a == 8'hFF) ? d : q;  // 0O1lI", p.text),
            ("  {}[]() <= == != && || ;", p.text),
        ] { ui.label(RichText::new(t).font(f.clone()).color(c)); }
        ui.label(RichText::new("ক খ গ   中文   Ελληνικά   абв").font(f.clone()).color(p.dim));
    });
    ui.label(RichText::new("The last line shows glyph coverage: the built-in fonts have no Bangla or CJK letters, so those show as boxes unless the chosen font has them.").size(12.0).color(p.dim));

    // ---- reset and scan facts
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Reset to default").on_hover_text("Default font, 14 pt, log text not following").clicked() {
            cfg.editor_pt = DEFAULT_PT; cfg.log_follow = false; out.changed = true;
            st(|u| { u.refused = None; u.path_text = None; });
            apply_choice(&ctx, cfg, Choice::default(), &mut out);
        }
        match &fonts_now { Some((l, ms)) => { ui.label(RichText::new(format!("{} font families scanned in {} ms", l.len(), ms)).size(12.0).color(p.dim)); } None => { ui.label(RichText::new("scanning installed fonts...").size(12.0).color(p.dim)); } }
    });
    sync_log_scale(cfg);
    out
}

/// Applies a choice that needs no file check (default, built-in, an installed font): the result of a failed load is FNT-001.
fn apply_choice(ctx: &egui::Context, cfg: &mut Config, c: Choice, out: &mut Outcome) {
    cfg.editor_font = c.family.clone();
    cfg.editor_font_path = c.path.clone();
    out.changed = true;
    st(|u| u.refused = None);
    let a = install(ctx, &c);
    if let Some(r) = a.fallback {
        out.msgs.push(("FNT-001".into(), fallback_text(&r)));
        out.toast = Some((true, "The chosen editor font could not be loaded: using the built-in font".into()));
    }
}

/// A picked custom file is checked first: when it is refused the old family stays and FNT-002 is raised.
fn try_custom(ctx: &egui::Context, cfg: &mut Config, path: &str, out: &mut Outcome) {
    let path = path.trim().trim_matches('"').to_string();
    match load_font(Path::new(&path)) {
        Ok(l) => {
            apply_choice(ctx, cfg, Choice { family: CUSTOM.into(), path }, out);
            if l.pitch == Pitch::Proportional && out.toast.is_none() { out.toast = Some((false, format!("{} is a proportional font: columns of code will not line up", l.family))); }
        }
        Err(e) => {
            st(|u| u.refused = Some(e.clone()));
            out.msgs.push(("FNT-002".into(), format!("{e}. The previous font stays.")));
            out.toast = Some((true, "That file is not a usable font".into()));
        }
    }
}

fn pick_font_file() -> Option<PathBuf> {
    crate::dlgutil::FileDialog::new().set_title("Editor font file").add_filter("Fonts (.ttf, .otf)", &["ttf", "otf"]).pick_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win_font(name: &str) -> PathBuf { fonts_dir().join(name) }

    #[test]
    fn missing_custom_path_falls_back_without_a_panic() {
        let b = build(&Choice { family: CUSTOM.into(), path: "C:\\no\\such\\font.ttf".into() });
        let r = b.fallback.expect("FNT-001 reason");
        assert!(r.contains("cannot be read"), "{r}");
        assert!(!b.defs.font_data.contains_key("user_mono"), "no font was installed");
        // an empty path for a named family is a fallback too
        assert!(build(&Choice { family: "Whatever".into(), path: String::new() }).fallback.is_some());
        // default and built-in never fall back
        assert!(build(&Choice::default()).fallback.is_none());
        assert!(build(&Choice { family: BUILTIN.into(), path: String::new() }).fallback.is_none());
    }

    #[test]
    fn a_text_file_named_ttf_is_refused() {
        let d = std::env::temp_dir().join(format!("similera-font-test-{}", std::process::id()));
        let _ = similera_core::fsx::create_dir_all(&d);
        let f = d.join("notes.ttf");
        similera_core::fsx::write(&f, "this is not a font").unwrap();
        let e = load_font(&f).err().expect("refused");
        assert!(e.contains("not a font file"), "{e}");
        // too large (a sparse-ish file just over the cap is not written: the size check is on metadata, tested through a small cap-sized file)
        let big = d.join("big.ttf");
        let h = similera_core::fsx::File::create(&big).unwrap();
        h.set_len(MAX_FONT_BYTES + 1).unwrap();
        let e = load_font(&big).err().expect("refused");
        assert!(e.contains("larger than 20 MiB"), "{e}");
        let e = load_font(&d.join("missing.ttf")).err().expect("refused");
        assert!(e.contains("cannot be read"), "{e}");
        let e = load_font(&d).err().expect("a folder is refused");
        assert!(e.contains("not a file") || e.contains("cannot be read"), "{e}");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn installed_fixed_pitch_fonts_are_found_and_proportional_ones_are_not() {
        let t = web_time::Instant::now();
        let all = scan_dir(&fonts_dir());
        let ms = t.elapsed().as_millis();
        let list = family_list(&all);
        let fixed: Vec<&str> = list.iter().filter(|f| f.pitch == Pitch::Fixed).map(|f| f.family.as_str()).collect();
        let other = list.iter().filter(|f| f.pitch == Pitch::Unknown).count();
        eprintln!("scan: {} faces, {} families, {} fixed-pitch, {} pitch unknown, {} ms; fixed: {:?}", all.len(), list.len(), fixed.len(), other, ms, fixed);
        if win_font("consola.ttf").fs_exists() { assert!(fixed.contains(&"Consolas"), "Consolas not listed: {fixed:?}"); }
        if win_font("cour.ttf").fs_exists() { assert!(fixed.contains(&"Courier New"), "Courier New not listed: {fixed:?}"); }
        if win_font("segoeui.ttf").fs_exists() { assert!(!fixed.contains(&"Segoe UI"), "Segoe UI must not be listed as fixed-pitch"); }
        for f in &list { assert_eq!(list.iter().filter(|g| g.family.eq_ignore_ascii_case(&f.family)).count(), 1, "one face per family"); }
    }

    /// The chosen family reaches the editor on the next pass: the glyph width of the monospace family changes (Consolas against egui's Hack).
    #[test]
    fn changing_the_family_changes_the_monospace_font_on_the_next_frame() {
        let consolas = win_font("consola.ttf");
        if !consolas.fs_exists() { eprintln!("skipped: Consolas is not installed"); return; }
        let ctx = egui::Context::default();
        let run = |ctx: &egui::Context| { let mut w = 0.0f32; let _ = ctx.run_ui(egui::RawInput::default(), |ui| { w = ui.ctx().fonts_mut(|f| f.glyph_width(&FontId::monospace(40.0), 'i')); }); w };
        install(&ctx, &Choice { family: BUILTIN.into(), path: String::new() });
        let _ = run(&ctx);
        let built_in = run(&ctx);
        install(&ctx, &Choice { family: CUSTOM.into(), path: consolas.display().to_string() });
        let custom = run(&ctx);
        assert!((built_in - custom).abs() > 0.5, "glyph width did not change: {built_in} vs {custom}");
        // and back: the built-in font again
        install(&ctx, &Choice { family: BUILTIN.into(), path: String::new() });
        let again = run(&ctx);
        assert!((again - built_in).abs() < 0.01, "{again} vs {built_in}");
        eprintln!("glyph width of 'i' at 40 pt: built-in {built_in:.2}, Consolas {custom:.2}");
    }

    #[test]
    fn a_picked_custom_file_is_checked_and_a_refusal_keeps_the_old_family() {
        let ctx = egui::Context::default();
        let mut cfg = Config::default();
        let mut out = Outcome::default();
        let d = std::env::temp_dir().join(format!("similera-font-test2-{}", std::process::id()));
        let _ = similera_core::fsx::create_dir_all(&d);
        let f = d.join("fake.ttf");
        similera_core::fsx::write(&f, "not a font").unwrap();
        cfg.editor_font = BUILTIN.into();
        try_custom(&ctx, &mut cfg, &f.display().to_string(), &mut out);
        assert_eq!(cfg.editor_font, BUILTIN, "the old family stays");
        assert_eq!(out.msgs.len(), 1);
        assert_eq!(out.msgs[0].0, "FNT-002");
        let consolas = win_font("consola.ttf");
        if consolas.fs_exists() {
            let mut out = Outcome::default();
            try_custom(&ctx, &mut cfg, &format!("\"{}\"", consolas.display()), &mut out);
            assert_eq!(cfg.editor_font, CUSTOM);
            assert!(cfg.editor_font_path.to_lowercase().ends_with("consola.ttf"));
            assert!(out.msgs.is_empty() && out.changed);
            assert!(out.toast.is_none(), "a fixed-pitch font gives no hint");
        }
        let segoe = win_font("segoeui.ttf");
        if segoe.fs_exists() {
            let mut out = Outcome::default();
            try_custom(&ctx, &mut cfg, &segoe.display().to_string(), &mut out);
            assert_eq!(cfg.editor_font, CUSTOM, "a proportional font is allowed");
            assert!(out.toast.as_ref().is_some_and(|t| t.1.contains("proportional")), "{:?}", out.toast);
        }
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn log_scale_follows_the_editor_size_only_when_asked() {
        let mut c = Config::default();
        c.editor_pt = 30.0;
        assert_eq!(log_scale_for(&c), 1.0, "off by default");
        c.log_follow = true;
        assert!((log_scale_for(&c) - 1.3).abs() < 1e-6, "limited to 1.3");
        c.editor_pt = 8.0;
        assert!((log_scale_for(&c) - 0.85).abs() < 1e-6, "limited to 0.85");
        c.editor_pt = 14.0;
        assert!((log_scale_for(&c) - 1.0).abs() < 1e-6);
    }
}

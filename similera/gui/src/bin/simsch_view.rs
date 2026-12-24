// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Stand-alone window of the GS-18 schematic editor (steps S2 and S3, report 56): `simsch-view [file.simsch]` opens a schematic document (or a new one) so that
// the editor can be tried and checked without touching the shell (`main.rs`, step S4). Ctrl+S saves the document in its canonical layout (the
// generated Verilog is written from step S4 on, or with `similera-cli simsch export`). Check hooks: SIMSCH_THEME (theme id), SIMSCH_SCALE (UI scale,
// for example 1.75), SIMSCH_STATS (a file that receives the state line each frame).
#![windows_subsystem = "windows"]
#[path = "../config.rs"]
mod config;
#[path = "../dlgutil.rs"]
mod dlgutil;   // the file dialogs (SIMILERA Web: rfd on the desktop)
#[path = "../fonts.rs"]
mod fonts;
#[path = "../theme.rs"]
mod theme;
#[path = "../icons.rs"]
mod icons;
#[path = "../simsch_symbols.rs"]
mod simsch_symbols;
#[path = "../ui_simsch.rs"]
mod ui_simsch;
use eframe::egui::{self, Margin};
use similera_core::simsch::{self, Doc};
use std::path::PathBuf;

struct App { st: ui_simsch::State, p: theme::Palette, themes: Vec<theme::ThemeInfo>, id: String, path: Option<PathBuf>, saved: u64, msg: String }

impl App {
    fn save(&mut self) {
        let Some(path) = self.path.clone().or_else(|| crate::dlgutil::FileDialog::new().add_filter("SIMILERA schematic", &["simsch"]).set_file_name(format!("{}.simsch", self.st.doc.module)).save_file()) else { return };
        match similera_core::fsx::write(&path, simsch::to_text(&self.st.doc)) {
            Ok(()) => { self.msg = format!("Saved {}", path.display()); self.saved = self.st.edits; self.path = Some(path); }
            Err(e) => self.msg = format!("Cannot write {}: {e}", path.display()),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) { self.save(); }
        egui::Panel::top("bar").frame(egui::Frame::new().fill(self.p.raised).inner_margin(Margin::symmetric(8, 4))).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Save").on_hover_text("Ctrl+S").clicked() { self.save(); }
                ui.label("Theme");
                let cur = self.themes.iter().find(|t| t.id == self.id).map(|t| t.name.clone()).unwrap_or_default();
                let mut pick: Option<&'static str> = None;
                egui::ComboBox::from_id_salt("theme").selected_text(cur).show_ui(ui, |ui| { for t in &self.themes { if ui.selectable_label(t.id == self.id, &t.name).clicked() { pick = Some(t.id); } } });
                if let Some(id) = pick { self.id = id.to_string(); self.p = theme::palette_by_id(id); theme::apply(&ctx, &self.p); }
                let dirty = if self.st.edits != self.saved { " (changed)" } else { "" };
                ui.label(egui::RichText::new(format!("{}{dirty}   {}", self.path.as_ref().map_or("new schematic".to_string(), |p| p.display().to_string()), self.msg)).color(self.p.dim));
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(self.p.window).inner_margin(Margin::same(6))).show(ui, |ui| {
            let out = self.st.ui(ui, &self.p);
            if let Some(t) = out.toast { self.msg = t; }
        });
        if let Ok(f) = std::env::var("SIMSCH_STATS") { let _ = similera_core::fsx::write(f, format!("{}\n{}\n", self.st.debug(), self.msg)); }
    }
}

/// Desktop only: no stand-alone viewer in a browser build.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let path = std::env::args().nth(1).map(PathBuf::from);
    let (doc, msg) = match &path {
        Some(p) => match similera_core::fsx::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| simsch::parse(&t)) {
            Ok(d) => (d, String::new()),
            Err(e) => (Doc::new("untitled"), format!("[SCH-008] {}: {e}", p.display())),
        },
        None => (Doc::new("untitled"), String::new()),
    };
    let id = std::env::var("SIMSCH_THEME").unwrap_or_else(|_| "dark".into());
    let scale: f32 = std::env::var("SIMSCH_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let vp = egui::ViewportBuilder::default().with_title("SIMILERA schematic editor (S3)").with_inner_size([1400.0, 860.0]).with_position([40.0, 30.0]);
    eframe::run_native("SIMILERA schematic editor (S3)", eframe::NativeOptions { viewport: vp, ..Default::default() }, Box::new(move |cc| {
        let _ = theme::install_fonts(&cc.egui_ctx, &fonts::Choice::default());
        if (scale - 1.0).abs() > 1e-3 { cc.egui_ctx.set_zoom_factor(scale); }
        let p = theme::palette_by_id(&id);
        theme::apply(&cc.egui_ctx, &p);
        let ok = msg.is_empty();
        Ok(Box::new(App { st: ui_simsch::State::new(doc), p, themes: theme::all_themes(), id, path: if ok { path } else { None }, saved: 0, msg }))
    }))
}

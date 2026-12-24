// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Stand-alone viewer of the GS-6p schematic prototype: `schem-view <project-dir>` runs the Yosys step on the project and shows the diagram, so the view can be
// tried and verified without touching the shell (`main.rs`, which another session owns). The shell hooks the same `ui_schem::State` into a tab instead
// (docs/research/measurements/gui-specs/gs6p/NOTES.md). A theme picker (all built-in themes) is here to check the palette use.
#![windows_subsystem = "windows"]
#[path = "../config.rs"]
mod config;
#[path = "../dlgutil.rs"]
mod dlgutil;   // the file dialogs (SIMILERA Web: rfd on the desktop)
#[path = "../fonts.rs"]
mod fonts;
#[path = "../theme.rs"]
mod theme;
#[path = "../ui_schem.rs"]
mod ui_schem;
#[path = "../web.rs"]
#[allow(dead_code)]
mod web;       // SIMILERA Web: ui_schem asks whether it runs in a browser
use eframe::egui::{self, Margin};
use similera_core::bundle::{self, Tools};
use std::path::PathBuf;

struct App {
    st: ui_schem::State,
    p: theme::Palette,
    themes: Vec<theme::ThemeInfo>,
    id: String,
    toast: String,
    jump: String,
    started: bool,
    dir: PathBuf,
    detail: String,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.started {
            self.started = true;
            if let Some(b) = bundle::find(None) { self.st.start(&self.dir, Tools::from_bundle(&b)); } else { self.toast = "no tool bundle: set SIMILERA_BUNDLE".into(); }
        }
        egui::Panel::top("bar").frame(egui::Frame::new().fill(self.p.raised).inner_margin(Margin::symmetric(8, 4))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Theme");
                let cur = self.themes.iter().find(|t| t.id == self.id).map(|t| t.name.clone()).unwrap_or_default();
                let mut pick: Option<&'static str> = None;
                egui::ComboBox::from_id_salt("theme").selected_text(cur).show_ui(ui, |ui| { for t in &self.themes { if ui.selectable_label(t.id == self.id, &t.name).clicked() { pick = Some(t.id); } } });
                if let Some(id) = pick { self.id = id.to_string(); self.p = theme::palette_by_id(id); theme::apply(&ctx, &self.p); }
                ui.label(egui::RichText::new(format!("{}   {}   {}   [{}]", self.dir.display(), self.toast, self.jump, self.st.debug())).color(self.p.dim));
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(self.p.window).inner_margin(Margin::same(6))).show(ui, |ui| {
            let out = self.st.ui(ui, &self.p);
            if let Some((f, l)) = out.jump { self.jump = format!("jump: {f}:{l}"); }
            if let Some(t) = out.toast { self.toast = t; }
            if let Some(n) = out.probe { self.toast = format!("probe: {}", n.join(",")); }
        });
        let _ = &self.detail;
        // a measurement hook: the state and the frame times go to a file (SCHEM_STATS) so that a check can read them without a screen capture
        if let Ok(f) = std::env::var("SCHEM_STATS") { let _ = similera_core::fsx::write(f, format!("{}\n{}\n", self.st.debug(), self.toast)); }
    }
}

/// Desktop only: no stand-alone viewer in a browser build.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let dir = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let id = std::env::var("SCHEM_THEME").unwrap_or_else(|_| "dark".into());
    let vp = egui::ViewportBuilder::default().with_title("SIMILERA schematic (gs6v)").with_inner_size([1500.0, 900.0]).with_position([40.0, 30.0]);
    eframe::run_native("SIMILERA schematic (gs6v)", eframe::NativeOptions { viewport: vp, ..Default::default() }, Box::new(move |cc| {
        let _ = theme::install_fonts(&cc.egui_ctx, &fonts::Choice::default());
        let p = theme::palette_by_id(&id);
        theme::apply(&cc.egui_ctx, &p);
        let mut st = ui_schem::State::new();
        if let Ok(f) = std::env::var("SCHEM_FIND") { st.set_find(&f); }
        st.dir = dir.clone();
        let mut started = false;
        // setup hooks of the viewer (checks and captures): SCHEM_JSON loads the JSON of an earlier run instead of running Yosys, SCHEM_MODULE picks the
        // module, SCHEM_DETAIL the level, SCHEM_DEPTH the focus depth, SCHEM_FOCUS the box to focus on
        if let Ok(jf) = std::env::var("SCHEM_JSON") {
            let docs: Vec<String> = similera_core::project::Project::load(&dir).map(|p| p.docs.iter().filter(|d| d.kind == similera_core::project::Kind::Design).map(|d| d.name.clone()).collect()).unwrap_or_default();
            if let Ok(nl) = similera_core::fsx::read_to_string(&jf).map_err(|e| e.to_string()).and_then(|t| similera_core::schem::parse_netlist(&t, &docs)) {
                let hint = similera_core::project::Project::load(&dir).map(|p| p.top).unwrap_or_default();
                let top = nl.top(&hint).map(|m| m.name.clone()).unwrap_or(hint);
                st.load(nl, top, &std::env::var("SCHEM_MODULE").unwrap_or_default(), "read_verilog");
                started = true;
            }
        }
        if let Ok(n) = std::env::var("SCHEM_SELECT") { st.select_net(&n); }
        if let Ok(d) = std::env::var("SCHEM_DETAIL") {
            use similera_core::schem::Detail;
            st.set_detail(match d.as_str() { "modules" => Detail::Modules, "clusters" => Detail::Clusters, "lines" => Detail::Lines, _ => Detail::Auto });
        }
        if let Ok(d) = std::env::var("SCHEM_DEPTH") { if let Ok(n) = d.parse() { st.set_depth(n); } }
        if let Ok(f) = std::env::var("SCHEM_FOCUS") { st.focus_label(&f); }
        Ok(Box::new(App { st, p, themes: theme::all_themes(), id, toast: String::new(), jump: String::new(), started, dir, detail: String::new() }))
    }))
}

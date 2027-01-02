// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Settings > Device packs > New Board Pack... (spec 5.1.8, GS-13): the window of the New board wizard. It reads an XDC file (or a CSV `name,pin,standard`), groups the
// pins by name pattern, asks for the device pack, the part and the licence of the pin data (required), writes the board pack folder with
// `similera_core::boardwiz::create` and shows the same report as `validate-pack`. In version 1 the wizard writes into a folder the instructor
// chooses; the instructor copies it into `<exe>/boards/` when building the bundle (the shipped folders are read-only: DEC-21).
use crate::theme::Palette;
use eframe::egui::{self, Align2, RichText};
use similera_core::boardwiz::{self, BoardSpec};
use similera_core::pack::{self, DevicePack};
use std::path::PathBuf;

#[derive(Default)]
pub struct State {
    pub open: bool,
    xdc_path: String, xdc_text: String, read_err: String,
    device: String, part: String,
    id: String, title: String, vendor: String, licence: String,
    svg_path: String, clock_port: String, clock_mhz: String,
    out: String,
    /// the grouping preview of the file read (group -> count) and its notes
    preview: Vec<(String, usize)>, notes: Vec<String>,
    /// the text of the last create (report or refusal) and whether it was a refusal
    result: String, refused: bool,
}

impl State {
    pub fn open(&mut self) { *self = State { open: true, ..Default::default() }; }

    /// Test hook (`SIMILERA_DEMO=newboard=<xdc>|<id>|<licence>|<out folder>`): opens the window with the fields filled, as if typed.
    pub fn demo_fill(&mut self, a: &[&str]) {
        self.open();
        self.xdc_path = a.first().unwrap_or(&"").to_string();
        self.read();
        if let Some(id) = a.get(1).filter(|s| !s.is_empty()) { self.id = id.to_string(); }
        self.licence = a.get(2).unwrap_or(&"").to_string();
        self.out = a.get(3).unwrap_or(&"").to_string();
    }

    fn devices() -> Vec<DevicePack> { pack::installed(|r| r.device_packs()).unwrap_or_default() }

    fn spec(&self) -> BoardSpec {
        let mut s = BoardSpec::new(PathBuf::from(self.out.trim()), self.id.trim(), &self.device, &self.part, self.licence.trim(), &name_of(&self.xdc_path), &self.xdc_text);
        s.title = if self.title.trim().is_empty() { self.id.trim().replace(['_', '-'], " ") } else { self.title.trim().to_string() };
        s.vendor = self.vendor.trim().to_string();
        s.clock_port = Some(self.clock_port.trim().to_string()).filter(|c| !c.is_empty());
        s.clock_mhz = self.clock_mhz.trim().parse().ok();
        s.svg = similera_core::fsx::read_to_string(self.svg_path.trim()).ok().filter(|_| !self.svg_path.trim().is_empty());
        s
    }

    /// Reads the file the path names and refreshes the grouping preview.
    fn read(&mut self) {
        self.read_err.clear();
        self.preview.clear();
        self.notes.clear();
        let p = self.xdc_path.trim().to_string();
        match similera_core::fsx::read(&p) {
            Err(e) => { self.read_err = format!("cannot read the file: {e}"); self.xdc_text.clear(); }
            Ok(b) => {
                let t = String::from_utf8_lossy(&b).to_string();
                self.xdc_text = if p.to_ascii_lowercase().ends_with(".csv") { boardwiz::csv_to_xdc(&t) } else { t };
                if self.id.is_empty() { self.id = name_of(&p).split('.').next().unwrap_or("board").replace(' ', "_").to_lowercase(); }
                let mut sp = self.spec();
                sp.id = if sp.id.is_empty() { "board".into() } else { sp.id };
                match boardwiz::group(&sp) {
                    Ok(g) => {
                        let mut m: std::collections::BTreeMap<String, usize> = Default::default();
                        for r in &g.resources { *m.entry(r["group"].as_str().unwrap_or("other").to_string()).or_default() += 1; }
                        self.preview = m.into_iter().collect();
                        self.notes = g.notes;
                        if let Some(c) = g.clock { self.notes.push(format!("clock: port {} on pin {} at {} MHz", c["port"].as_str().unwrap_or("?"), c["pin"].as_str().unwrap_or("?"), c["mhz"])); }
                    }
                    Err(e) => self.read_err = format!("{} {}: {}", e.id, e.key, e.text),
                }
            }
        }
    }
}

fn name_of(p: &str) -> String { std::path::Path::new(p.trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) { ui.horizontal(|ui| { ui.allocate_ui_with_layout(egui::vec2(130.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.label(label); }); add(ui); }); }

/// Draws the window when it is open.
pub fn show(ctx: &egui::Context, st: &mut State, p: &Palette) {
    if !st.open { return; }
    let mut open = !crate::esc_top(ctx, "New Board Pack");
    let devices = State::devices();
    if st.device.is_empty() { if let Some(d) = devices.first() { st.device = d.id.clone(); st.part = d.parts.first().map(|x| x.name.clone()).unwrap_or_default(); } }
    egui::Window::new("New Board Pack").id(egui::Id::new("New Board Pack")).open(&mut open).collapsible(false)
        .max_height((ctx.content_rect().height() - 24.0).max(160.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(true).default_width(580.0).anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.add(egui::Label::new(RichText::new("Builds a board pack (pin table, default.xdc, notices) from an XDC file. A pin the file does not give stays absent; what an XDC cannot give is marked `not recorded` or `Could not verify` and makes the pack incomplete. Copy the finished folder into the program's boards folder when you build the bundle.").size(12.5).color(p.dim)).wrap());
        ui.add_space(6.0);
        // the fields scroll; the footer (Create board pack and its report) stays in view: a button below the fold is no button
        let fields_h = (ctx.content_rect().height() - 24.0 - 150.0).clamp(160.0, 560.0);
        egui::ScrollArea::vertical().id_salt("nb_fields").max_height(fields_h).auto_shrink([false, true]).show(ui, |ui| {
        let mut reread = false;
        row(ui, "Pin file (.xdc, .csv)", |ui| {
            let w = (ui.available_width() - 90.0).clamp(140.0, 340.0);
            if ui.add(egui::TextEdit::singleline(&mut st.xdc_path).desired_width(w).hint_text("path of an XDC file or a CSV name,pin,standard")).lost_focus() { reread = true; }
            if ui.button("Browse...").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { if let Some(f) = crate::dlgutil::FileDialog::new().add_filter("Pin files", &["xdc", "csv"]).pick_file() { st.xdc_path = f.display().to_string(); reread = true; } }
        });
        if reread { st.read(); }
        if !st.read_err.is_empty() { ui.label(RichText::new(&st.read_err).color(p.err).size(12.5)); }
        if !st.preview.is_empty() {
            ui.label(RichText::new(st.preview.iter().map(|(g, n)| format!("{g} {n}")).collect::<Vec<_>>().join("   ")).size(12.5).color(p.text));
            for n in &st.notes { ui.add(egui::Label::new(RichText::new(n).size(12.0).color(p.dim)).wrap()); }
        }
        ui.add_space(4.0);
        row(ui, "Device pack", |ui| {
            egui::ComboBox::from_id_salt("nb_dev").selected_text(st.device.clone()).show_ui(ui, |ui| {
                for d in &devices { if ui.selectable_label(st.device == d.id, format!("{}  {}", d.id, d.title)).clicked() && st.device != d.id { st.device = d.id.clone(); st.part = d.parts.first().map(|x| x.name.clone()).unwrap_or_default(); } }
            });
        });
        row(ui, "Part", |ui| {
            let parts: Vec<String> = devices.iter().find(|d| d.id == st.device).map(|d| d.parts.iter().map(|x| x.name.clone()).collect()).unwrap_or_default();
            egui::ComboBox::from_id_salt("nb_part").selected_text(st.part.clone()).show_ui(ui, |ui| { for n in parts { ui.selectable_value(&mut st.part, n.clone(), n); } });
        });
        row(ui, "Board id", |ui| { ui.add(egui::TextEdit::singleline(&mut st.id).desired_width(220.0).hint_text("letters, digits, _ and -")); });
        row(ui, "Title", |ui| { ui.add(egui::TextEdit::singleline(&mut st.title).desired_width(300.0)); });
        row(ui, "Vendor", |ui| { ui.add(egui::TextEdit::singleline(&mut st.vendor).desired_width(220.0)); });
        row(ui, "Pin-data licence", |ui| { ui.add(egui::TextEdit::singleline(&mut st.licence).desired_width(300.0).hint_text("required, e.g. MIT (vendor repository)")); });
        row(ui, "Clock port", |ui| {
            ui.add(egui::TextEdit::singleline(&mut st.clock_port).desired_width(120.0).hint_text("only if no create_clock"));
            ui.label("MHz"); ui.add(egui::TextEdit::singleline(&mut st.clock_mhz).desired_width(70.0));
        });
        row(ui, "Drawing (.svg)", |ui| {
            let w = (ui.available_width() - 90.0).clamp(140.0, 300.0);
            ui.add(egui::TextEdit::singleline(&mut st.svg_path).desired_width(w).hint_text("optional: your own artwork, no photos"));
            if ui.button("Browse...").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { if let Some(f) = crate::dlgutil::FileDialog::new().add_filter("SVG", &["svg"]).pick_file() { st.svg_path = f.display().to_string(); } }
        });
        row(ui, "Output folder", |ui| {
            let w = (ui.available_width() - 90.0).clamp(140.0, 340.0);
            ui.add(egui::TextEdit::singleline(&mut st.out).desired_width(w).hint_text("a new or empty folder"));
            if ui.button("Browse...").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { if let Some(f) = crate::dlgutil::FileDialog::new().pick_folder() { st.out = f.display().to_string(); } }
        });
        });
        ui.separator();
        let missing = st.xdc_text.is_empty() || st.id.trim().is_empty() || st.licence.trim().is_empty() || st.out.trim().is_empty() || st.device.is_empty();
        let why = if st.xdc_text.is_empty() { "choose a pin file" } else if st.id.trim().is_empty() { "enter a board id" } else if st.licence.trim().is_empty() { "the licence of the pin data is required" } else if st.out.trim().is_empty() { "choose an output folder" } else { "" };
        ui.horizontal(|ui| {
            let b = ui.add_enabled(!missing, egui::Button::new("Create board pack")).on_disabled_hover_text(why).on_hover_cursor(egui::CursorIcon::PointingHand);
            if b.clicked() {
                let spec = st.spec();
                match boardwiz::create(&spec, &devices) {
                    Ok(c) => { st.refused = !c.report.ok(); st.result = format!("wrote {} ({})\n{}{}", c.dir.display(), c.files.join(", "), c.notes.iter().map(|n| format!("note: {n}\n")).collect::<String>(), similera_core::packcli::render_report(&c.report, &c.dir, &[])); }
                    Err(e) => { st.refused = true; st.result = format!("{} {}: {}", e.id, e.key, e.text); }
                }
            }
            if missing { ui.label(RichText::new(why).size(12.0).color(p.warn)); }
        });
        if !st.result.is_empty() {
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("nb_result").max_height(120.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(&st.result).monospace().size(12.0).color(if st.refused { p.err } else { p.text })).wrap());
            });
        }
    });
    st.open = open && st.open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_from_the_state_writes_a_valid_pack() {
        let t = std::env::temp_dir().join(format!("similera-ui-nb-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&t);
        similera_core::fsx::create_dir_all(&t).unwrap();
        let xdc = t.join("b.xdc");
        similera_core::fsx::write(&xdc, "set_property PACKAGE_PIN E3 [get_ports clk]\nset_property IOSTANDARD LVCMOS33 [get_ports clk]\ncreate_clock -period 10.000 [get_ports clk]\nset_property PACKAGE_PIN H17 [get_ports {led[0]}]\n").unwrap();
        let mut st = State::default();
        st.open();
        st.xdc_path = xdc.display().to_string();
        st.read();
        assert!(st.read_err.is_empty(), "{}", st.read_err);
        assert!(st.preview.iter().any(|(g, n)| g == "leds" && *n == 1) && st.preview.iter().any(|(g, _)| g == "clock_signal"), "{:?}", st.preview);
        assert_eq!(st.id, "b", "the id comes from the file name");
        let dev = DevicePack::parse(pack::ARTIX7_PACK_JSON).unwrap();
        st.device = dev.id.clone();
        st.part = dev.parts[0].name.clone();
        st.licence = "MIT (test)".into();
        st.out = t.join("out").display().to_string();
        let c = boardwiz::create(&st.spec(), &[dev]).unwrap();
        assert!(c.report.ok(), "{:?}", c.report.errors);
        // the window draws without panicking and Esc closes it
        let ctx = egui::Context::default();
        let pal = crate::theme::palette_by_id("dark");
        let mut s2 = State::default();
        s2.open();
        let frame = |ctx: &egui::Context, s: &mut State, i: usize, events: Vec<egui::Event>| {
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 700.0)));
            raw.time = Some(1.0 + i as f64 * 0.05);
            raw.focused = true;
            raw.events = events;
            let mut o = ctx.run_ui(raw, |ui| { let c = ui.ctx().clone(); show(&c, s, &pal); });
            o.textures_delta.clear();
        };
        for i in 0..2 { frame(&ctx, &mut s2, i, vec![]); }
        assert!(s2.open);
        let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: Some(egui::Key::Escape), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        frame(&ctx, &mut s2, 2, vec![esc]);
        for i in 3..5 { frame(&ctx, &mut s2, i, vec![]); }
        assert!(!s2.open, "Esc closes the window");
    }
}

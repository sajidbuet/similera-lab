// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Error log S23: Add Sources asks for the file's name and type before anything is written (it used to write new_N.v at once). The window only
// decides; the shell writes the file through `add_source_file` (which refuses an existing name and adds a design file to `sources=`).
use crate::theme::Palette;
use eframe::egui::{self, Align2, RichText};

/// The file types offered: label, extension.
pub const TYPES: [(&str, &str); 3] = [("Verilog design (.v)", "v"), ("SystemVerilog design (.sv)", "sv"), ("Constraints (.xdc)", "xdc")];
/// The type's label and ending in a project whose pin file ends in `pins`.
fn type_of(i: usize, pins: &str) -> (String, String) {
    let (l, e) = TYPES[i.min(TYPES.len() - 1)];
    if e == "xdc" { (format!("Constraints (.{pins})"), pins.to_string()) } else { (l.to_string(), e.to_string()) }
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    name: String,
    ty: usize,
    focus: bool,
    /// the module a new testbench is for
    module: String,
}

/// The number of the "Testbench" choice after `TYPES`.
const TB: usize = TYPES.len();

pub enum Out { None, Create { file: String, text: String }, /** a testbench for this module */ Testbench(String), /** pick files to copy into the project */ Existing }

impl State {
    /// Opens the prompt with a free name `new_<n>` (the first `n` for which `taken` is false).
    pub fn open_with(&mut self, taken: &dyn Fn(&str) -> bool) {
        let mut n = 1;
        while TYPES.iter().any(|t| taken(&format!("new_{n}.{}", t.1))) { n += 1; }
        self.name = format!("new_{n}");
        self.open = true;
        self.focus = true;
    }
}

/// Why `name` cannot be used, or `None`. The name is the module name and the file name (without the extension).
pub fn name_problem(name: &str, ext: &str, taken: &dyn Fn(&str) -> bool) -> Option<String> {
    let n = name.trim();
    if n.is_empty() { return Some("type a name".into()); }
    let mut ch = n.chars();
    let first_ok = ch.next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_');
    if !first_ok || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return Some("letters, digits and _ only, starting with a letter or _ (it is also the module name)".into()); }
    let file = format!("{n}.{ext}");
    if taken(&file) { return Some(format!("{file} already exists in the project folder")); }
    None
}

/// The text of a new file of type `ext` for module `name` (the same skeleton Add Sources wrote before, now with the chosen name).
pub fn skeleton(name: &str, ext: &str) -> String {
    match ext {
        "xdc" => format!("# {name}.xdc: constraints (pins and clock); the Pin Assignment pane can write the pin lines\n"),
        "cst" => format!("// {name}.cst: the pins of the board; the Pin Assignment pane can write them\n"),
        "sv" => format!("// {name}.sv\nmodule {name} (\n    input  logic clk,\n    input  logic rst_n\n);\n\nendmodule\n"),
        _ => format!("// {name}.v\nmodule {name} (\n    input  wire clk,\n    input  wire rst_n\n);\n\nendmodule\n"),
    }
}

pub fn show(ctx: &egui::Context, st: &mut State, p: &Palette, pins: &str, modules: &[String], taken: &dyn Fn(&str) -> bool) -> Out {
    if !st.open { return Out::None; }
    let mut out = Out::None;
    let mut open = !crate::esc_top(ctx, "Add Source");
    let area = crate::dlgutil::dialog_area(ctx);
    let ext = type_of(st.ty, pins).1;
    let ext = ext.as_str();
    if modules.is_empty() && st.ty == TB { st.ty = 0; }
    if !modules.contains(&st.module) { st.module = modules.first().cloned().unwrap_or_default(); }
    let tb = st.ty == TB;
    let problem = if tb { None } else { name_problem(&st.name, ext, taken) };
    let mut go = false;
    egui::Window::new("Add Source").id(egui::Id::new("Add Source")).open(&mut open).collapsible(false).resizable(false).default_width(420.0)
        .constrain_to(area).anchor(Align2::CENTER_CENTER, area.center() - ctx.content_rect().center()).show(ctx, |ui| {
        ui.label(RichText::new("A new file in the project folder; it opens in the editor.").color(p.dim));
        ui.add_space(6.0);
        egui::Grid::new("addsrc_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Name");
            let r = ui.add_enabled(!tb, egui::TextEdit::singleline(&mut st.name).desired_width(220.0).font(egui::TextStyle::Monospace).hint_text("module name"));
            if st.focus { r.request_focus(); st.focus = false; }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { go = true; }
            ui.end_row();
            ui.label("Type");
            ui.vertical(|ui| {
                for i in 0..TYPES.len() { ui.radio_value(&mut st.ty, i, type_of(i, pins).0); }
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!modules.is_empty(), |ui| ui.radio_value(&mut st.ty, TB, "Testbench for")).response.on_disabled_hover_text("The project has no design module yet");
                    if modules.len() > 1 { egui::ComboBox::from_id_salt("addsrc_module").selected_text(st.module.clone()).show_ui(ui, |ui| { for m in modules { if ui.selectable_value(&mut st.module, m.clone(), m).clicked() { st.ty = TB; } } }); }
                    else { ui.label(RichText::new(&st.module).monospace()); }
                });
            });
            ui.end_row();
        });
        let file = format!("{}.{ext}", st.name.trim());
        match &problem {
            None if tb => { ui.label(RichText::new(format!("Will create a testbench with the ports, a clock and a reset of {}; it becomes the simulation top", st.module)).color(p.dim)); }
            Some(e) => { ui.label(RichText::new(e).color(p.err)); }
            None => { ui.label(RichText::new(format!("Will create {file}{}", if ext != pins && (st.name.starts_with("tb_") || st.name.ends_with("_tb")) { " (a testbench: the name starts with tb_ or ends with _tb)" } else { "" })).color(p.dim)); }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(problem.is_none(), egui::Button::new("Create")).on_disabled_hover_text(problem.clone().unwrap_or_default()).clicked() { go = true; }
            if ui.button("Cancel").clicked() { st.open = false; }
            ui.add_space(12.0);
            if ui.button("Existing files...").on_hover_text("Copy files from another folder into the project").clicked() { out = Out::Existing; st.open = false; }
        });
    });
    if go {
        if tb { out = Out::Testbench(st.module.clone()); st.open = false; }
        else if problem.is_none() { let n = st.name.trim().to_string(); out = Out::Create { file: format!("{n}.{ext}"), text: skeleton(&n, ext) }; st.open = false; }
        else { st.focus = true; }
    }
    if !open { st.open = false; }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked_before_anything_is_written() {
        let taken = |f: &str| f == "new_1.v" || f == "top.sv";
        assert!(name_problem("", "v", &taken).is_some());
        assert!(name_problem("1abc", "v", &taken).is_some());
        assert!(name_problem("a-b", "v", &taken).is_some());
        assert!(name_problem("new_1", "v", &taken).unwrap().contains("already exists"));
        assert!(name_problem("new_1", "sv", &taken).is_none(), "another extension is another file");
        assert!(name_problem(" half_adder ", "v", &taken).is_none());
        let mut s = State::default();
        s.open_with(&taken);
        assert_eq!(s.name, "new_2", "the first free number");
        assert!(s.open);
    }

    #[test]
    fn a_testbench_and_existing_files_are_offered() {
        let names = |mods: &[String]| {
            let mut st = State { open: true, name: "new_1".into(), ty: TB, ..Default::default() };
            let out = crate::a11y::testing::run_surface(egui::vec2(700.0, 420.0), |ui| { let c = ui.ctx().clone(); show(&c, &mut st, &crate::theme::palette(true), "xdc", mods, &|_| false); });
            (st.ty, st.module.clone(), crate::a11y::testing::clickables(&out).into_iter().map(|x| x.1).collect::<Vec<_>>())
        };
        let (ty, m, n) = names(&["led4".to_string(), "counter".to_string()]);
        assert!(ty == TB && m == "led4" && n.iter().any(|x| x == "Testbench for") && n.iter().any(|x| x == "Existing files..."), "{ty} {m} {n:?}");
        assert_eq!(names(&[]).0, 0, "no design module: back to a Verilog file");
    }

    #[test]
    fn skeletons_declare_the_module() {
        assert!(skeleton("half_adder", "v").contains("module half_adder (") && skeleton("half_adder", "v").contains("wire"));
        assert!(skeleton("half_adder", "sv").contains("logic"));
        assert!(!skeleton("pins", "xdc").contains("module") && !skeleton("pins", "cst").contains("module"));
        assert_eq!(type_of(2, "cst"), ("Constraints (.cst)".to_string(), "cst".to_string()));
        for (_, e) in TYPES { assert!(similera_core::project::classify(&format!("x.{e}")).is_some(), "{e} is a source type of the project"); }
    }
}

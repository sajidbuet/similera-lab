// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The right-click menu of the Sources panel (2.0.0, A2): its items and the small dialogs of Rename, Duplicate, and Remove from Project when the
// file holds the top module. The menu only asks; the shell carries the commands out (`App::src_cmd`) with the file operations of `core::srcops`.
// There is no "delete": a removed file stays in the project folder and comes back through "Put Back Left-out File".
use crate::theme::Palette;
use eframe::egui::{self, Align2, RichText, Ui};
use similera_core::project::{self, Kind, Project};
use std::path::PathBuf;

/// A command of the menu; `usize` is the file's number in `Project::docs`.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd { Save(usize), Rename(usize), Duplicate(usize), Remove(usize), SimTop(String), UseXdc(usize), CopyPath(usize), Show(usize), AddExisting, PutBack(String) }

/// What a dialog decided.
#[derive(Clone, Debug, PartialEq)]
pub enum Out { None, Rename(usize, String), Duplicate(usize, String), Remove(usize, String) }

#[derive(Clone, Copy, PartialEq)]
enum Ask { Rename, Duplicate, Top }

/// The open dialog. The file is kept by its path: the numbers change when the list of files does.
#[derive(Default)]
pub struct State { ask: Option<(Ask, PathBuf)>, pub name: String, pub top: String, focus: bool, select: bool }

impl State {
    #[cfg(test)]
    pub fn is_open(&self) -> bool { self.ask.is_some() }
    pub fn close(&mut self) { self.ask = None; }
    fn open(&mut self, a: Ask, p: &Project, i: usize) { self.ask = Some((a, p.docs[i].path.clone())); self.focus = true; self.select = true; }
    pub fn open_rename(&mut self, p: &Project, i: usize) { self.name = p.docs[i].name.clone(); self.open(Ask::Rename, p, i); }
    /// Proposes `<name>_copy`, or `<name>_copy2` and so on: the first name that can be used.
    pub fn open_duplicate(&mut self, p: &Project, i: usize) {
        let (stem, ext) = p.docs[i].name.rsplit_once('.').map(|(a, b)| (a.to_string(), format!(".{b}"))).unwrap_or((p.docs[i].name.clone(), String::new()));
        let mut n = 1;
        self.name = loop {
            let t = format!("{stem}_copy{}{ext}", if n == 1 { String::new() } else { n.to_string() });
            if n > 99 || p.name_problem(i, &t, true).is_none() { break t; }
            n += 1;
        };
        self.open(Ask::Duplicate, p, i);
    }
    /// `tops`: the modules that can take over.
    pub fn open_top(&mut self, p: &Project, i: usize, tops: &[String]) { self.top = tops.first().cloned().unwrap_or_default(); self.open(Ask::Top, p, i); }
}

/// The items for file `i`, after those the panel had before 2.0.0.
pub fn file_items(ui: &mut Ui, p: &Project, i: usize) -> Option<Cmd> {
    let mut out = None;
    let d = &p.docs[i];
    match d.kind {
        Kind::Sim => {
            let mods = project::module_names(&d.text);
            let used = p.sim_top_used();
            for m in &mods {
                let label = if mods.len() == 1 { "Set as Simulation Top".to_string() } else { format!("Set {m} as Simulation Top") };
                let on = used.as_ref() == Some(m) && p.get("sim_top") == Some(m.as_str());
                if ui.add_enabled(!on, egui::Button::new(label)).on_hover_text(format!("Run Simulation starts {m}")).on_disabled_hover_text(format!("{m} is the simulation top")).clicked() { out = Some(Cmd::SimTop(m.clone())); }
            }
        }
        Kind::Constraint => {
            let on = p.xdc_used().as_ref() == Some(&d.name);
            if ui.add_enabled(!on, egui::Button::new("Use as Constraints File")).on_hover_text("Implementation reads the pins and the clock from this file").on_disabled_hover_text("this is the constraints file in use").clicked() { out = Some(Cmd::UseXdc(i)); }
        }
        _ => {}
    }
    ui.separator();
    if ui.add_enabled(d.text != d.saved, egui::Button::new("Save")).on_disabled_hover_text("no unsaved changes").clicked() { out = Some(Cmd::Save(i)); }
    // the Verilog a schematic writes follows the schematic
    let made = p.schematic_of(i).map(|s| format!("{} is written by the schematic {s}: use this command on the schematic", d.name));
    let mut item = |ui: &mut Ui, label: &str, tip: &str, c: Cmd| {
        let r = ui.add_enabled(made.is_none(), egui::Button::new(label)).on_hover_text(tip).on_disabled_hover_text(made.clone().unwrap_or_default());
        if r.clicked() { out = Some(c); }
    };
    item(ui, "Rename...", "Give the file another name; the module inside keeps its name", Cmd::Rename(i));
    item(ui, "Duplicate...", "Write a copy under another name into the project", Cmd::Duplicate(i));
    item(ui, "Remove from Project", "Leave the file out of the project; it stays in the project folder", Cmd::Remove(i));
    if !crate::web::WEB {
        ui.separator();
        if ui.button("Copy Path").clicked() { out = Some(Cmd::CopyPath(i)); }
        if ui.button("Show in Folder").clicked() { out = Some(Cmd::Show(i)); }
    }
    if out.is_some() { ui.close(); }
    out
}

/// The items of a group title and of the empty area; `true` in the first place: Add Source.
pub fn group_items(ui: &mut Ui, p: &Project) -> (bool, Option<Cmd>) {
    let (mut add, mut out) = (false, None);
    if ui.button("Add Source...").on_hover_text("Write a new file and open it").clicked() { add = true; }
    if ui.button("Add Existing Files...").on_hover_text("Copy files into the project folder").clicked() { out = Some(Cmd::AddExisting); }
    let left = p.left_out();
    if left.is_empty() { ui.add_enabled(false, egui::Button::new("Put Back Left-out File")).on_disabled_hover_text("no file of the project folder is left out"); }
    else { ui.menu_button("Put Back Left-out File", |ui| for (n, _) in left { if ui.button(&n).clicked() { out = Some(Cmd::PutBack(n)); } }); }
    if add || out.is_some() { ui.close(); }
    (add, out)
}

pub fn show(ctx: &egui::Context, st: &mut State, p: &Palette, proj: &Project) -> Out {
    let Some((ask, path)) = st.ask.clone() else { return Out::None };
    let Some(i) = proj.docs.iter().position(|d| d.path == path) else { st.close(); return Out::None };
    let old = &proj.docs[i].name;
    let title = match ask { Ask::Rename => "Rename File", Ask::Duplicate => "Duplicate File", Ask::Top => "Remove from Project" };
    let tops = if ask == Ask::Top { proj.tops_without(i) } else { vec![] };
    let problem = match ask {
        Ask::Rename => proj.name_problem(i, &st.name, false),
        Ask::Duplicate => proj.name_problem(i, &st.name, true),
        Ask::Top => (!tops.contains(&st.top)).then(|| "choose a module".to_string()),
    };
    let (mut open, mut go, mut cancel) = (!crate::esc_top(ctx, title), false, false);
    let area = crate::dlgutil::dialog_area(ctx);
    egui::Window::new(title).id(egui::Id::new(title)).open(&mut open).collapsible(false).resizable(false).default_width(420.0)
        .constrain_to(area).anchor(Align2::CENTER_CENTER, area.center() - ctx.content_rect().center()).show(ctx, |ui| {
        if ask == Ask::Top {
            ui.label(format!("{old} holds the top module {}. Choose the top module of the project without it:", proj.top));
            ui.add_space(6.0);
            egui::ComboBox::from_id_salt("srcmenu_top").width(220.0).selected_text(&st.top).show_ui(ui, |ui| for m in &tops { ui.selectable_value(&mut st.top, m.clone(), m); });
            ui.add_space(6.0);
            ui.label(RichText::new("The file stays in the project folder; Put Back Left-out File brings it back.").color(p.dim));
        } else {
            ui.label(RichText::new(if ask == Ask::Rename { format!("New name of {old}") } else { format!("Name of the copy of {old}") }).color(p.dim));
            ui.add_space(4.0);
            let mut te = egui::TextEdit::singleline(&mut st.name).id(egui::Id::new("srcmenu_name")).desired_width(300.0).font(egui::TextStyle::Monospace).show(ui);
            if st.focus { te.response.request_focus(); st.focus = false; }
            else if st.select {
                // the name without its ending is selected, so that typing keeps the ending
                st.select = false;
                let n = st.name.rsplit_once('.').map_or(st.name.as_str(), |x| x.0).chars().count();
                te.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
                te.state.store(ui.ctx(), te.response.id);
            }
            if te.response.lost_focus() && ui.input(|x| x.key_pressed(egui::Key::Enter)) { go = true; }
            ui.add_space(4.0);
            match &problem {
                Some(e) => { ui.label(RichText::new(e).color(if st.name.trim() == old { p.dim } else { p.err })); }
                None if ask == Ask::Rename => { ui.label(RichText::new("The module inside keeps its name.").color(p.dim)); }
                None => { ui.label(RichText::new("Unsaved changes are in the copy too.").color(p.dim)); }
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let b = match ask { Ask::Rename => "Rename", Ask::Duplicate => "Duplicate", Ask::Top => "Remove" };
            if ui.add_enabled(problem.is_none(), egui::Button::new(b)).on_disabled_hover_text(problem.clone().unwrap_or_default()).clicked() { go = true; }
            if ui.button("Cancel").clicked() { cancel = true; }
        });
    });
    if go && problem.is_some() { go = false; st.focus = true; }
    if go || cancel || !open { st.close(); }
    if !go { return Out::None; }
    let n = st.name.trim().to_string();
    match ask { Ask::Rename => Out::Rename(i, n), Ask::Duplicate => Out::Duplicate(i, n), Ask::Top => Out::Remove(i, st.top.clone()) }
}

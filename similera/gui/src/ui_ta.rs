// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Check Submissions (author 2026-12-13, for TAs; report 76): the window form of `similera-cli lab verify`. The TA picks the folder of the
// downloaded zips, the published lab file, the roster and the sign-off sheet (CSV, or the Excel file Microsoft Forms exports), checks every
// submission at once, reads the flags in a table, exports the CSV, and opens any submission as a project (exactly the submitted files, in a
// fresh folder) to build it and load it into the board with the usual buttons: the spot check. Flags go to a person, never to a mark.
// TA session keys (author 2026-12-16): loaded from a keys file or pasted into a masked field, kept in memory only (`lab verify --keys`).
use crate::theme::Palette;
use eframe::egui::{self, RichText};
use similera_core::labkey::{self, SessionKey};
use similera_core::labverify::{self, Verdict};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub zips: String,
    pub published: String,
    pub roster: String,
    pub signoff: String,
    pub base: String,
    pub results: Vec<Verdict>,
    pub error: String,
    pub only_flagged: bool,
    pub note: String,
    /// the TA session keys of the sessions checked (author 2026-12-16): loaded from a keys file or pasted, kept in memory only
    pub keys: Vec<SessionKey>,
    /// the masked field for one pasted key (`key [label]`), and why the last keys were refused
    pub key_paste: String,
    pub key_err: String,
}

pub enum Out { None, Open(PathBuf) }

fn pick_row(ui: &mut egui::Ui, label: &str, hint: &str, val: &mut String, folder: bool, filter: &[&str]) {
    ui.label(label);
    ui.add_sized([460.0, 22.0], egui::TextEdit::singleline(val).hint_text(hint));
    if ui.button("Browse...").clicked() {
        let d = crate::dlgutil::FileDialog::new().set_title(label);
        let r = if folder { d.pick_folder() } else { d.add_filter(label, filter).pick_file() };
        if let Some(p) = r { *val = p.display().to_string(); }
    }
    ui.end_row();
}

impl State {
    /// Adds the keys of a keys file's text or of a pasted line (one key per line, optional label after whitespace, `#` comments); the same
    /// key twice is kept once. Returns how many were added, or why the text was refused (never the key).
    pub fn add_keys(&mut self, text: &str) -> Result<usize, String> {
        let new = labkey::parse_keys(text)?;
        if new.is_empty() { return Err("[LAB-020] no session key found (one key per line; lines starting with # are comments)".into()); }
        let before = self.keys.len();
        for k in new { if !self.keys.iter().any(|x| x.same(&k)) { self.keys.push(k); } }
        Ok(self.keys.len() - before)
    }
    /// Runs the check with the fields as they are.
    pub fn run(&mut self) {
        self.error.clear(); self.note.clear();
        let mut inp = labverify::Inputs { threshold: 0.8, ..Default::default() };
        if self.zips.trim().is_empty() { self.error = "choose the folder with the submitted zips".into(); return; }
        inp.zips = labverify::expand_inputs(&[PathBuf::from(self.zips.trim())]);
        if inp.zips.is_empty() { self.error = format!("no .zip files in {}", self.zips.trim()); return; }
        if !self.published.trim().is_empty() {
            match similera_core::fsx::read(self.published.trim()) { Ok(b) => inp.published = Some(similera_core::lab::lab_file_hash(&b)), Err(e) => { self.error = format!("the published lab file: {e}"); return; } }
        }
        if !self.roster.trim().is_empty() {
            match labverify::read_table(Path::new(self.roster.trim())) { Ok(r) => inp.roster = labverify::roster_from_rows(&r), Err(e) => { self.error = format!("the roster: {e}"); return; } }
        }
        if !self.signoff.trim().is_empty() {
            match labverify::read_table(Path::new(self.signoff.trim())).and_then(|r| labverify::signoff_from_rows(&r)) { Ok(r) => inp.signoff = Some(r), Err(e) => { self.error = format!("the sign-off sheet: {e}"); return; } }
        }
        if !self.base.trim().is_empty() {
            match labverify::read_sub(Path::new(self.base.trim())) { Ok(s) => inp.base = labverify::design_prints(&s.entries), Err(e) => { self.error = format!("the starter files: {e}"); return; } }
        }
        inp.keys = self.keys.clone();
        self.results = labverify::verify_all(&inp);
        self.results.iter_mut().for_each(|v| if v.from.is_empty() { v.from = "?".into() });
        // keep the zip's full path for Open: `from` holds the file name only
        self.note = format!("{} submissions, {} to check", self.results.len(), self.results.iter().filter(|v| !v.ok()).count());
    }
}

/// The window. `Out::Open(zip)`: the TA asked to open that submission as a project.
pub fn show(ctx: &egui::Context, p: &Palette, st: &mut State) -> Out {
    if !st.open { return Out::None; }
    let mut out = Out::None;
    let mut open = true;
    egui::Window::new("Check Submissions").id(egui::Id::new("ta_check")).open(&mut open).default_size([980.0, 640.0]).resizable(true).show(ctx, |ui| {
        crate::dlgutil::brief(ui, p, "For TAs: checks every submitted zip at once. A flag is for a person to look at, never a mark.", "Each zip is compared with the published lab file, the codes in the sign-off form and, when given, the class roster. Only the folder with the zips is required.");
        egui::Grid::new("ta_inputs").num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
            pick_row(ui, "Submitted zips (folder)", "the folder you downloaded the Teams submissions into", &mut st.zips, true, &[]);
            pick_row(ui, "Published lab file", "the .simlab you gave out", &mut st.published, false, &["simlab"]);
            pick_row(ui, "Sign-off sheet", "the Forms responses (Excel .xlsx or CSV): student id from the e-mail or a Student ID column", &mut st.signoff, false, &["xlsx", "csv"]);
        });
        let unfold = !st.roster.is_empty() || !st.base.is_empty() || !st.keys.is_empty();
        crate::dlgutil::more(ui, "Optional: roster, starter files, session keys", unfold, |ui| { egui::Grid::new("ta_more").num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
            pick_row(ui, "Roster", "CSV or Excel, a column named Student ID", &mut st.roster, false, &["csv", "xlsx"]);
            pick_row(ui, "Starter files", "the starter project, left out of the similarity check", &mut st.base, true, &[]);
            // TA session keys (author 2026-12-16): read into memory; the file's path and the keys are not kept after SIMILERA closes
            ui.label("Session keys");
            ui.add_sized([460.0, 22.0], egui::TextEdit::singleline(&mut st.key_paste).password(true).hint_text("paste one key (and a label after a space), then Add"));
            ui.horizontal(|ui| {
                if ui.add_enabled(!st.key_paste.trim().is_empty(), egui::Button::new("Add")).clicked() {
                    let t = std::mem::take(&mut st.key_paste);
                    match st.add_keys(&t) { Ok(_) => st.key_err.clear(), Err(e) => st.key_err = e }
                }
                if ui.button("Load keys file...").on_hover_text("A text file from the instructor: one session key per line, optionally followed by spaces and a label; lines starting with # are comments. Read into memory only.").clicked() {
                    if let Some(f) = crate::dlgutil::FileDialog::new().set_title("Session keys file").add_filter("Text", &["txt", "keys"]).pick_file() {
                        match similera_core::fsx::read_to_string(&f).map_err(|e| format!("cannot read {}: {e}", f.display())).and_then(|t| st.add_keys(&t)) { Ok(_) => st.key_err.clear(), Err(e) => st.key_err = e }
                    }
                }
                if !st.keys.is_empty() && ui.button("Clear keys").clicked() { st.keys.clear(); st.key_err.clear(); }
            });
            ui.end_row();
        }); });
        if !st.keys.is_empty() { ui.label(RichText::new(format!("{} session key(s) in memory: {}", st.keys.len(), st.keys.iter().map(SessionKey::name).collect::<Vec<_>>().join(", "))).size(12.0).color(p.text)); }
        if !st.key_err.is_empty() { ui.label(RichText::new(&st.key_err).size(12.0).color(p.err)); }
        ui.horizontal(|ui| {
            if ui.button(RichText::new("Check").strong()).clicked() { st.run(); }
            if !st.results.is_empty() && ui.button("Export CSV...").clicked() {
                if let Some(f) = crate::dlgutil::FileDialog::new().set_title("Export results").set_file_name("results.csv").add_filter("CSV", &["csv"]).save_file() {
                    st.note = match similera_core::fsx::write(&f, labverify::results_csv(&st.results)) { Ok(()) => format!("Exported {}", f.display()), Err(e) => format!("Could not write {}: {e}", f.display()) };
                }
            }
            ui.checkbox(&mut st.only_flagged, "Only those to check");
            if !st.note.is_empty() { ui.label(RichText::new(&st.note).color(p.text)); }
        });
        if !st.error.is_empty() { ui.label(RichText::new(&st.error).color(p.err)); }
        ui.separator();
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("ta_results").striped(true).num_columns(9).spacing([12.0, 4.0]).show(ui, |ui| {
                for h in ["", "Student", "Section", "Variant", "Code from the zip", "Code in the form", "Key", "Result", "Flags"] { ui.label(RichText::new(h).strong()); }
                ui.end_row();
                for v in st.results.iter().filter(|v| !st.only_flagged || !v.ok()) {
                    if ui.small_button("Open").on_hover_text("Open exactly the submitted files as a project (a fresh folder): build the bitstream and load it into the board with the usual buttons").clicked() {
                        out = Out::Open(PathBuf::from(st.zips.trim()).join(&v.from));
                    }
                    ui.label(if v.student.is_empty() { &v.from } else { &v.student });
                    ui.label(&v.section);
                    ui.label(&v.variant);
                    ui.label(RichText::new(&v.code).monospace());
                    ui.label(RichText::new(v.recorded.join("\n")).monospace());
                    ui.label(&v.key);
                    ui.label(RichText::new(if v.ok() { "ok" } else { "check" }).strong().color(if v.ok() { p.ok } else { p.warn }));
                    ui.label(RichText::new(v.flags.join("\n")).color(if v.ok() { p.dim } else { p.text }));

                    ui.end_row();
                }
            });
        });
    });
    if !open { st.open = false; }
    out
}

/// Unpacks a submission for the spot check and returns the project folder (`%TEMP%\similera-spotcheck\<student>-<lab>-<time>`).
pub fn unpack(zip: &Path) -> Result<PathBuf, String> {
    let sub = labverify::read_sub(zip)?;
    let v = labverify::verify(&sub, None, &[], None);
    labverify::unpack_for_check(&sub, &v, &similera_core::plat::temp_dir().join("similera-spotcheck"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Session keys in Check Submissions: a keys file's text and a pasted line add keys (the same key once); a short key is refused by line
    /// without repeating it; the window draws with keys loaded and shows key ids only.
    #[test]
    fn session_keys_loaded() {
        let mut st = State::default();
        assert_eq!(st.add_keys("# lab 3\n7K3M-Q9TV-2XHD-8RWN Sec A2\nZZZZ-YYYY-XXXX-WWWW\n"), Ok(2));
        assert_eq!(st.add_keys("7k3m q9tv 2xhd 8rwn"), Err("line 1: [LAB-020] a session key needs at least 10 characters (spaces and - do not count): use the key the instructor made with similera-cli lab key new".into()), "a space starts the label: the key is 7k3m");
        assert_eq!(st.add_keys("7k3m-q9tv-2xhd-8rwn again"), Ok(0), "the same key is kept once");
        assert!(st.add_keys("# nothing\n").is_err());
        assert_eq!(st.keys.len(), 2);
        assert_eq!(st.keys[0].label, "Sec A2");
        st.open = true;
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0))), ..Default::default() }, |ui| { let _ = show(ui.ctx(), &p, &mut st); });
        assert!(!format!("{:?}", st.keys).contains("7K3M"));
    }
}

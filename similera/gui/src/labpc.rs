// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Lab PC mode (author 2026-12-13): lab PCs are shared by two or three students under one Windows account, and students sign in to their own
// OneDrive in a browser. With the setting on (Settings > Flow), SIMILERA asks at launch who is at the PC (individual or group, the student
// ids), offers to delete projects left on the PC by earlier students, and on exit reminds the student to save for later or clear the open
// project. The ids of the session go into the Lab panel (core `lab`), Save for later and Open saved project (core `labsave`).
use crate::theme::Palette;
use eframe::egui::{self, RichText, Ui};
use std::path::PathBuf;

/// The session at this PC.
#[derive(Default)]
pub struct Session {
    /// the id key of the people at the PC (`A`, or `A+B` for a group); empty until the launch dialog is answered
    pub ids: String,
    pub group: bool,
    /// the launch dialog was answered (or Lab PC mode is off)
    pub asked: bool,
    typing: String,
    err: String,
    /// projects of earlier sessions still on the PC, with "delete" ticks
    pub leftovers: Vec<(PathBuf, bool)>,
    /// the exit reminder is open
    pub exit_ask: bool,
    /// the student chose to close without clearing
    pub exit_ok: bool,
    /// the downloaded file the open project was unpacked from (deleted with the project when it is cleared)
    pub opened_from: Option<PathBuf>,
}

pub enum Out { None, Started, DeleteLeftovers(Vec<PathBuf>), ExitSave, ExitAnyway }

/// The launch dialog: who is at this PC, and the projects left by earlier sessions.
pub fn start_dialog(ctx: &egui::Context, p: &Palette, s: &mut Session) -> Out {
    let mut out = Out::None;
    egui::Window::new("Who is working at this PC?").id(egui::Id::new("labpc_start")).collapsible(false).resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui: &mut Ui| {
        ui.set_max_width(520.0);
        ui.label(RichText::new("This PC is in Lab PC mode: it is shared, so SIMILERA asks who is working now. Your student ID goes into your lab, your submission code and your saved work.").size(12.0).color(p.text));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.group, false, "Individual: one student");
            ui.radio_value(&mut s.group, true, "Group: two or three students, one design");
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(if s.group { "Student IDs (separated by spaces)" } else { "Student ID" }).color(p.text));
            let r = ui.add(egui::TextEdit::singleline(&mut s.typing).desired_width(240.0).hint_text(if s.group { "e.g. 2006001 2006002" } else { "e.g. 2006001" }));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Start").clicked() || enter {
                match similera_core::lab::student_norm(&s.typing) {
                    None => s.err = "an ID is 1 to 32 letters, digits, _ or -".into(),
                    Some(k) if !s.group && k.contains('+') => { let _ = k; s.err = "individual: one ID (or choose Group)".into(); }
                    Some(k) if k.split('+').count() > 3 => { let _ = k; s.err = "a group has at most 3 members".into(); }
                    Some(k) => { s.ids = k; s.asked = true; s.err.clear(); out = Out::Started; }
                }
            }
        });
        if !s.err.is_empty() { ui.label(RichText::new(&s.err).color(p.warn)); }
        if !s.leftovers.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("Projects left on this PC by earlier students").strong().color(p.warn));
            ui.label(RichText::new("Tick the ones to delete for good (no Recycle Bin). Leave a project if its owner is still working on it.").size(11.5).color(p.dim));
            for (d, tick) in s.leftovers.iter_mut() { ui.checkbox(tick, d.display().to_string()); }
            let n = s.leftovers.iter().filter(|(_, t)| *t).count();
            if ui.add_enabled(n > 0, egui::Button::new(format!("Delete {n} for good"))).clicked() {
                out = Out::DeleteLeftovers(s.leftovers.iter().filter(|(_, t)| *t).map(|(d, _)| d.clone()).collect());
            }
        }
    });
    out
}

/// The exit reminder: the open project is still on the PC.
pub fn exit_dialog(ctx: &egui::Context, p: &Palette, s: &mut Session, project: &str) -> Out {
    let mut out = Out::None;
    egui::Window::new("Your project is still on this PC").id(egui::Id::new("labpc_exit")).collapsible(false).resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui: &mut Ui| {
        ui.set_max_width(480.0);
        ui.label(RichText::new(format!("{project} stays on this shared PC, where the next student can open it. Save it for later (one file for your OneDrive) and clear the PC, or close anyway.")).size(12.0).color(p.text));
        ui.horizontal(|ui| {
            if ui.button("Save for later and clear...").clicked() { s.exit_ask = false; out = Out::ExitSave; }
            if ui.button("Close anyway").clicked() { s.exit_ask = false; s.exit_ok = true; out = Out::ExitAnyway; }
            if ui.button("Cancel").clicked() { s.exit_ask = false; }
        });
    });
    out
}

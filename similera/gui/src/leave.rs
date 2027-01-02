// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// The question before unsaved edits would be lost: when another project is opened or SIMILERA is closed while files are not saved. Until 1.0.4
// both dropped the edits without a word. The answers are Save and continue, Don't save, and Cancel (also Esc and the window's close button).
use crate::theme::Palette;
use eframe::egui::{self, Align2, RichText};
use std::path::PathBuf;

/// What the student was about to do.
pub enum To {
    /// open this project; `readme`: show its README afterwards (a new sample project); `from`: the downloaded file it was unpacked from (Lab PC mode)
    Open { dir: PathBuf, readme: bool, from: Option<PathBuf> },
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer { Save, Discard, Cancel }

const TITLE: &str = "Save changes?";

/// The question; `files` are the names of the unsaved files.
pub fn show(ctx: &egui::Context, p: &Palette, to: &To, project: &str, files: &[String]) -> Option<Answer> {
    let mut open = !crate::esc_top(ctx, TITLE);
    let mut ans = None;
    let area = crate::dlgutil::dialog_area(ctx);
    let (what, go) = match to { To::Open { .. } => ("before another project is opened", "open the other project"), To::Close => ("before SIMILERA closes", "close SIMILERA") };
    egui::Window::new(TITLE).id(egui::Id::new(TITLE)).open(&mut open).collapsible(false).resizable(false).constrain_to(area)
        .anchor(Align2::CENTER_CENTER, area.center() - ctx.content_rect().center()).show(ctx, |ui| {
        ui.set_max_width(460.0f32.min(area.width() - 24.0));
        ui.label(RichText::new(format!("{} of {project} {} not saved. Save {what}?", if files.len() == 1 { "1 file".into() } else { format!("{} files", files.len()) }, if files.len() == 1 { "is" } else { "are" })).color(p.text));
        ui.add_space(4.0);
        for f in files.iter().take(6) { ui.label(RichText::new(format!("    {f}")).color(p.dim)); }
        if files.len() > 6 { ui.label(RichText::new(format!("    and {} more", files.len() - 6)).color(p.dim)); }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(match to { To::Close => "Save and close", _ => "Save and continue" }).on_hover_text(format!("Save all files, then {go}")).clicked() { ans = Some(Answer::Save); }
            if ui.button("Don't save").on_hover_text(format!("Drop these changes and {go}")).clicked() { ans = Some(Answer::Discard); }
            if ui.button("Cancel").on_hover_text("Stay in this project; nothing is saved or lost (Esc)").clicked() { ans = Some(Answer::Cancel); }
        });
    });
    if ans.is_none() && !open { ans = Some(Answer::Cancel); }
    ans
}

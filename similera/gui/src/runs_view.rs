// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Consoles > Runs (spec 43, GS-11): the run history of the project and the diff of two runs.
//   List:  every run folder (status, step, return code, start, seconds, size, Keep, verbosity level, device pack), sortable; two runs are chosen
//          with the check boxes; Keep, Delete (asks first, and never deletes a Keep run), Open folder and Open log act on the chosen runs.
//   Diff:  the step logs of the two runs, line by line, after masking what changes from run to run (time stamps, run ids, durations, temporary
//          paths); added lines green, removed lines red; per-step tabs; "Only differences" hides the lines around a change; a click on a line
//          opens that line in the Build Log.
// The run list, the masking and the diff are in `similera_core::rundiff`; this file only draws them.
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, RichText, Sense, Ui};
use similera_core::rundiff::{self, DiffLine, Kind, RunDiff, RunInfo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration; use web_time::Instant;

const ROW_H: f32 = 17.0;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Col { #[default] Run, Status, Rc, Secs, Size, Keep }

/// What the Consoles panel has to do after a frame.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// show this run in the Build Log
    OpenLog(String),
    /// show a line of a step log of a run in the Build Log (0-based line)
    ShowLine { run: String, step: u32, line: u32 },
    /// run folders were deleted or changed: rescan
    Changed,
    Toast(String),
}

type Slot = Arc<Mutex<Option<Result<RunDiff, String>>>>;

#[derive(Default)]
pub struct RunsState {
    infos: Vec<RunInfo>,
    sizes: HashMap<String, u64>,
    scanned: Option<(PathBuf, Instant)>,
    keep_n: usize,
    /// chosen runs, in the order they were chosen (at most two)
    pub sel: Vec<String>,
    sort: (Col, bool),
    diff: Option<DiffView>,
    job: Option<Slot>,
    confirm_delete: bool,
}

struct DiffView { d: RunDiff, step: usize, only_changes: bool }

fn mix(a: Color32, b: Color32, t: f32) -> Color32 { let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8; Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b())) }

/// The value of `runs_keep` in `similera.proj` (1 to 1000), else 20; read as text so the panel does not load the whole project.
fn keep_setting_of(dir: &Path) -> usize {
    similera_core::fsx::read_to_string(dir.join("similera.proj")).ok().and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("runs_keep=").and_then(|v| v.trim().parse::<usize>().ok()))).filter(|n| (1..=1000).contains(n)).unwrap_or(20)
}

impl RunsState {
    /// Rescans after a project change or every two seconds (a directory listing and the small run.json files; sizes of finished runs are cached).
    fn rescan(&mut self, dir: &Path, force: bool) {
        let stale = force || self.scanned.as_ref().map_or(true, |(d, t)| d != dir || t.elapsed() > Duration::from_secs(2));
        if !stale { return; }
        if self.scanned.as_ref().map_or(false, |(d, _)| d != dir) { self.sel.clear(); self.diff = None; self.sizes.clear(); }
        self.infos = rundiff::run_infos(dir);
        for r in &self.infos { if r.status == "running" || !self.sizes.contains_key(&r.id) { self.sizes.insert(r.id.clone(), rundiff::dir_size(&r.dir)); } }
        self.sel.retain(|id| self.infos.iter().any(|r| &r.id == id));
        self.keep_n = keep_setting_of(dir);
        self.scanned = Some((dir.to_path_buf(), Instant::now()));
    }

    fn sorted(&self) -> Vec<RunInfo> {
        let mut v = self.infos.clone();
        let (col, asc) = self.sort;
        v.sort_by(|a, b| {
            let o = match col {
                Col::Run => a.id.cmp(&b.id),
                Col::Status => a.status.cmp(&b.status),
                Col::Rc => a.rc.cmp(&b.rc),
                Col::Secs => a.secs.partial_cmp(&b.secs).unwrap_or(std::cmp::Ordering::Equal),
                Col::Size => self.sizes.get(&a.id).cmp(&self.sizes.get(&b.id)),
                Col::Keep => a.keep.cmp(&b.keep),
            };
            if asc { o } else { o.reverse() }
        });
        v
    }

    /// Test hooks (`con:r...` lines of the SIMILERA_INJECT file).
    pub fn test_cmd(&mut self, k: &str, v: &str, dir: &Path) -> Vec<Action> {
        self.rescan(dir, true);
        let mut acts = vec![];
        match k {
            "rsel" => { self.sel = v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).filter(|s| self.infos.iter().any(|r| &r.id == s)).take(2).collect(); }
            "rselnew" => { self.sel = self.infos.iter().take(v.trim().parse::<usize>().unwrap_or(2).min(2)).map(|r| r.id.clone()).collect(); }
            "rdiff" => self.start_diff(dir),
            "rback" => self.diff = None,
            "rstep" => if let Some(d) = &mut self.diff { d.step = v.trim().parse::<usize>().unwrap_or(0).min(d.d.steps.len().saturating_sub(1)); },
            "rall" => if let Some(d) = &mut self.diff { d.only_changes = !d.only_changes; },
            "rkeep" => acts.extend(self.keep_selected(dir)),
            "rdel" => acts.extend(self.delete_selected(dir)),
            _ => {}
        }
        acts
    }

    pub fn state_line(&self) -> String {
        let d = self.diff.as_ref().map(|d| format!("{}..{} step={} steps={} +{} -{} only_changes={}", d.d.a, d.d.b, d.step, d.d.steps.len(), d.d.added(), d.d.removed(), d.only_changes)).unwrap_or_else(|| "none".into());
        format!("rv[infos={} keep_n={} sel={} sort={:?} diff={} pending={}]", self.infos.len(), self.keep_n, self.sel.join(","), self.sort, d, self.job.is_some())
    }

    fn start_diff(&mut self, dir: &Path) {
        if self.sel.len() != 2 { return; }
        let mut ids = self.sel.clone();
        ids.sort(); // A is the older run
        let slot: Slot = Arc::new(Mutex::new(None));
        let (s2, d2) = (slot.clone(), dir.to_path_buf());
        similera_core::task::spawn(move || { let r = rundiff::diff_runs(&d2, &ids[0], &ids[1]).map_err(|e| e.to_string()); *s2.lock().unwrap() = Some(r); });
        self.job = Some(slot);
    }

    fn keep_selected(&mut self, dir: &Path) -> Vec<Action> {
        let all_kept = !self.sel.is_empty() && self.sel.iter().all(|id| self.infos.iter().any(|r| &r.id == id && r.keep));
        let mut acts = vec![];
        for id in self.sel.clone() { if let Err(e) = rundiff::set_keep(dir, &id, !all_kept) { acts.push(Action::Toast(e.to_string())); } }
        self.rescan(dir, true);
        acts.push(Action::Changed);
        acts
    }

    fn delete_selected(&mut self, dir: &Path) -> Vec<Action> {
        let mut acts = vec![];
        let (mut n, mut kept) = (0, 0);
        for id in self.sel.clone() {
            match rundiff::delete_run(dir, &id) {
                Ok(()) => n += 1,
                Err(e @ rundiff::RunError::Keep(_)) => { kept += 1; acts.push(Action::Toast(e.to_string())); }
                Err(e) => acts.push(Action::Toast(e.to_string())),
            }
        }
        self.sel.clear();
        self.diff = None;
        self.confirm_delete = false;
        self.rescan(dir, true);
        if n > 0 { acts.push(Action::Toast(format!("{n} run(s) deleted{}", if kept > 0 { format!(", {kept} marked Keep left" ) } else { String::new() }))); }
        acts.push(Action::Changed);
        acts
    }

    pub fn show(&mut self, ui: &mut Ui, p: &Palette, dir: &Path, running: bool) -> Vec<Action> {
        let mut acts: Vec<Action> = vec![];
        self.rescan(dir, false);
        // a finished diff job
        if let Some(slot) = self.job.clone() {
            let done = slot.lock().unwrap().take();
            match done {
                Some(Ok(d)) => { self.diff = Some(DiffView { step: d.steps.iter().position(|s| s.changed()).unwrap_or(0), d, only_changes: true }); self.job = None; }
                Some(Err(e)) => { acts.push(Action::Toast(e)); self.job = None; }
                None => { ui.ctx().request_repaint_after(Duration::from_millis(100)); }
            }
        }
        if self.infos.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| { ui.label(RichText::new("No runs yet").size(16.0).color(p.dim)); ui.label(RichText::new("Each step run writes a folder runs/<id>/ in the project; they are listed here.").color(p.dim)); });
            return acts;
        }
        if self.diff.is_some() { self.diff_view(ui, p, &mut acts); return acts; }
        self.list_view(ui, p, dir, running, &mut acts);
        acts
    }

    // ---- list ------------------------------------------------------------------------------------------------------------------------

    fn list_view(&mut self, ui: &mut Ui, p: &Palette, dir: &Path, running: bool, acts: &mut Vec<Action>) {
        let n_sel = self.sel.len();
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
            let can_cmp = n_sel == 2 && self.job.is_none();
            if ui.add_enabled(can_cmp, egui::Button::new("Compare")).on_hover_text("Compare the step logs of the two chosen runs line by line (time stamps, run ids and durations are masked)").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.start_diff(dir); }
            let all_kept = n_sel > 0 && self.sel.iter().all(|id| self.infos.iter().any(|r| &r.id == id && r.keep));
            if ui.add_enabled(n_sel > 0, egui::Button::new(if all_kept { "Keep off" } else { "Keep" })).on_hover_text("A Keep run is never deleted: not by Delete and not by the clean-up that keeps the newest runs").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { acts.extend(self.keep_selected(dir)); }
            if self.confirm_delete {
                ui.label(RichText::new(format!("Delete {n_sel} run(s)?")).color(p.err));
                if ui.button("Yes, delete").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { acts.extend(self.delete_selected(dir)); }
                if ui.button("Cancel").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.confirm_delete = false; }
            } else if ui.add_enabled(n_sel > 0 && !running, egui::Button::new("Delete")).on_hover_text("Delete the chosen run folders (runs marked Keep are skipped)").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.confirm_delete = true; }
            if ui.add_enabled(n_sel == 1, egui::Button::new("Open log")).on_hover_text("Show this run in the Build Log").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { acts.push(Action::OpenLog(self.sel[0].clone())); }
            if !crate::web::WEB && ui.add_enabled(n_sel == 1, egui::Button::new("Open folder")).on_hover_text("Open the run folder in Explorer").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                if let Some(r) = self.infos.iter().find(|r| r.id == self.sel[0]) { let _ = std::process::Command::new("explorer.exe").arg(&r.dir).spawn(); }
            }
        });
        ui.horizontal_wrapped(|ui| { ui.add_space(8.0); ui.label(RichText::new(format!("{} runs; the newest {} are kept (key runs_keep in similera.proj). Choose two runs to compare.", self.infos.len(), self.keep_n)).size(12.0).color(p.dim)); });
        if self.job.is_some() { ui.label(RichText::new("comparing ...").color(p.dim)); }
        ui.add_space(2.0);
        let rows = self.sorted();
        let mut toggle: Option<String> = None;
        let mut sort = self.sort;
        egui::ScrollArea::both().id_salt("runs_scroll").auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("runs_grid").striped(true).num_columns(11).spacing([14.0, 3.0]).show(ui, |ui| {
                ui.label("");
                for (c, name) in [(Col::Run, "Run"), (Col::Status, "Status")] { header(ui, p, c, name, &mut sort); }
                ui.label(RichText::new("Step").color(p.dim).size(12.0));
                header(ui, p, Col::Rc, "rc", &mut sort);
                ui.label(RichText::new("Started").color(p.dim).size(12.0));
                header(ui, p, Col::Secs, "Seconds", &mut sort);
                header(ui, p, Col::Size, "Size", &mut sort);
                header(ui, p, Col::Keep, "Keep", &mut sort);
                ui.label(RichText::new("Level").color(p.dim).size(12.0));
                ui.label(RichText::new("Pack").color(p.dim).size(12.0));
                ui.end_row();
                for r in &rows {
                    let mut on = self.sel.contains(&r.id);
                    if ui.checkbox(&mut on, "").on_hover_text("Choose this run (two runs can be compared)").changed() { toggle = Some(r.id.clone()); }
                    ui.label(RichText::new(&r.id).monospace());
                    let c = match r.status.as_str() { "ok" => p.ok, "failed" | "stopped" => p.err, _ => p.warn };
                    ui.label(RichText::new(&r.status).color(c));
                    ui.label(&r.target);
                    ui.label(r.rc.map_or("-".to_string(), |x| x.to_string()));
                    ui.label(RichText::new(r.started.replace('T', " ")).monospace().size(12.0));
                    ui.label(format!("{:.1}", r.secs));
                    ui.label(rundiff::fmt_size(self.sizes.get(&r.id).copied().unwrap_or(0)));
                    ui.label(if r.keep { RichText::new("Keep").color(p.accent) } else { RichText::new("") });
                    ui.label(RichText::new(&r.verbosity).color(if r.verbosity == "normal" { p.dim } else { p.warn }));
                    ui.label(RichText::new(&r.pack).size(12.0).color(p.dim));
                    ui.end_row();
                }
            });
        });
        self.sort = sort;
        if let Some(id) = toggle {
            if let Some(i) = self.sel.iter().position(|x| *x == id) { self.sel.remove(i); } else { if self.sel.len() == 2 { self.sel.remove(0); } self.sel.push(id); }
            self.confirm_delete = false;
        }
    }

    // ---- diff ------------------------------------------------------------------------------------------------------------------------

    fn diff_view(&mut self, ui: &mut Ui, p: &Palette, acts: &mut Vec<Action>) {
        let Some(dv) = self.diff.as_mut() else { return };
        let (a, b) = (dv.d.a.clone(), dv.d.b.clone());
        let mut back = false;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
            if ui.button("< Runs").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { back = true; }
            ui.label(RichText::new(format!("A {a}   against   B {b}")).monospace());
            if dv.d.identical() { ui.label(RichText::new("identical after masking").color(p.ok)); }
            else { ui.label(RichText::new(format!("+{}", dv.d.added())).color(p.ok).strong()); ui.add_space(-4.0); ui.label(RichText::new(format!("-{}", dv.d.removed())).color(p.err).strong()); }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
            ui.checkbox(&mut dv.only_changes, "Only differences").on_hover_text("Off: show two unchanged lines around every change");
            ui.label(RichText::new("time stamps, run ids, durations and temporary paths are masked").size(12.0).color(p.dim));
        });
        // step tabs
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
            for (i, s) in dv.d.steps.iter().enumerate() {
                let side = match (s.n_a, s.n_b) { (Some(_), None) => " (only in A)", (None, Some(_)) => " (only in B)", _ => "" };
                let label = format!("{} {}{}   +{} -{}", s.n_a.or(s.n_b).map_or(0, |n| n), s.tool, side, s.added, s.removed);
                let col = if s.changed() { p.warn } else { p.dim };
                let on = dv.step == i;
                let g = ui.painter().layout_no_wrap(label.clone(), egui::FontId::proportional(12.5), col);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 16.0, 22.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                crate::a11y::selected(&resp, &label, on);
                if on { ui.painter().rect_filled(r, CornerRadius::same(4), p.accent_soft); } else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(4), p.hover); }
                ui.painter().text(r.center(), Align2::CENTER_CENTER, &label, egui::FontId::proportional(12.5), if on { p.text } else { col });
                if resp.clicked() { dv.step = i; }
            }
        });
        let Some(s) = dv.d.steps.get(dv.step).cloned() else { if back { self.diff = None; } return };
        if let Some(t) = &s.skipped { ui.label(RichText::new(t).color(p.warn)); }
        if s.coarse { ui.label(RichText::new("too many differences for an exact diff: the part that differs is shown as all removed, all added").size(12.0).color(p.warn)); }
        if s.n_a.is_none() || s.n_b.is_none() { ui.label(RichText::new(format!("this step exists in run {} only ({} lines)", if s.n_a.is_some() { "A" } else { "B" }, s.lines_a.max(s.lines_b))).color(p.dim)); }
        let lines: Vec<&DiffLine> = s.lines.iter().filter(|l| !dv.only_changes || l.kind != Kind::Same).collect();
        if lines.is_empty() && s.skipped.is_none() && s.n_a.is_some() && s.n_b.is_some() { ui.add_space(8.0); ui.label(RichText::new("no differences in this step").color(p.ok)); }
        let bg = p.editor;
        let (add_bg, del_bg) = (mix(bg, p.ok, if p.dark { 0.22 } else { 0.18 }), mix(bg, p.err, if p.dark { 0.24 } else { 0.18 }));
        let mut jump: Option<(String, u32, u32)> = None;
        egui::ScrollArea::both().id_salt("rundiff_scroll").auto_shrink([false, false]).show_rows(ui, ROW_H, lines.len(), |ui, range| {
            for l in &lines[range] {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(400.0), ROW_H), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open this line in the Build Log");
                crate::a11y::lazy(&resp, true, || format!("Diff line: {}", l.text));
                let fill = match l.kind { Kind::Add => add_bg, Kind::Del => del_bg, Kind::Same => Color32::TRANSPARENT };
                if fill != Color32::TRANSPARENT { ui.painter().rect_filled(r, CornerRadius::ZERO, fill); }
                if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::ZERO, p.hover); }
                let font = crate::fonts::mono(12.5);
                let num = |o: Option<u32>| o.map_or("      ".to_string(), |n| format!("{:>6}", n + 1));
                ui.painter().text(pos2(r.left() + 4.0, r.center().y), Align2::LEFT_CENTER, format!("{} {}", num(l.a), num(l.b)), font.clone(), p.dim);
                let (mark, col) = match l.kind { Kind::Add => ("+", p.ok), Kind::Del => ("-", p.err), Kind::Same => (" ", p.dim) };
                ui.painter().text(pos2(r.left() + 108.0, r.center().y), Align2::LEFT_CENTER, mark, font.clone(), col);
                ui.painter().text(pos2(r.left() + 124.0, r.center().y), Align2::LEFT_CENTER, &l.text, font, if l.kind == Kind::Same { p.dim } else { p.text });
                if resp.clicked() {
                    jump = Some(match l.kind {
                        Kind::Del => (a.clone(), s.n_a.unwrap_or(0), l.a.unwrap_or(0)),
                        _ => (b.clone(), s.n_b.unwrap_or(0), l.b.unwrap_or(0)),
                    });
                }
            }
        });
        if let Some((run, step, line)) = jump { acts.push(Action::ShowLine { run, step, line }); }
        if back { self.diff = None; }
    }
}

fn header(ui: &mut Ui, p: &Palette, c: Col, name: &str, sort: &mut (Col, bool)) {
    let arrow = if sort.0 == c { if sort.1 { " ^" } else { " v" } } else { "" };
    let r = ui.add(egui::Label::new(RichText::new(format!("{name}{arrow}")).color(if sort.0 == c { p.text } else { p.dim }).size(12.0)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Sort by this column");
    if r.clicked() { *sort = if sort.0 == c { (c, !sort.1) } else { (c, false) }; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use similera_core::runlog::Run;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("similera-runsview-{tag}-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        similera_core::fsx::create_dir_all(&d).unwrap();
        d
    }
    fn make(dir: &Path, lines: &[&str]) -> String {
        let mut r = Run::create(dir, "Run Synthesis", "top").unwrap();
        let l = r.begin_step("yosys").unwrap();
        for x in lines { l.push_raw(format!("{x}\n").as_bytes(), false); }
        r.end_step(&l, Some(0), 1.0);
        r.finish("ok", None);
        r.id.clone()
    }
    fn wait_diff(s: &mut RunsState, ctx: &egui::Context, p: &Palette, dir: &Path) {
        for _ in 0..200 {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| { s.show(ui, p, dir, false); });
            if s.diff.is_some() { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the diff job did not finish");
    }

    #[test]
    fn choosing_two_runs_and_comparing_gives_the_injected_line() {
        let d = tmp("cmp");
        let a = make(&d, &["start 10:00:00", "one", "two"]);
        let b = make(&d, &["start 10:09:09", "one", "Warning: new", "two"]);
        let (ctx, p) = (egui::Context::default(), crate::theme::palette(true));
        let mut s = RunsState::default();
        s.test_cmd("rselnew", "2", &d);
        assert_eq!(s.sel.len(), 2);
        s.test_cmd("rdiff", "", &d);
        wait_diff(&mut s, &ctx, &p, &d);
        let dv = s.diff.as_ref().unwrap();
        assert_eq!((dv.d.a.as_str(), dv.d.b.as_str()), (a.as_str(), b.as_str()), "A is the older run whatever the order of choosing");
        assert_eq!((dv.d.added(), dv.d.removed()), (1, 0));
        assert!(s.state_line().contains("+1 -0"));
        s.test_cmd("rback", "", &d);
        assert!(s.diff.is_none());
        let _ = similera_core::fsx::remove_dir_all(d);
    }

    #[test]
    fn keep_and_delete_through_the_panel_rules() {
        let d = tmp("kd");
        let a = make(&d, &["x"]);
        let b = make(&d, &["y"]);
        let mut s = RunsState::default();
        s.test_cmd("rsel", &format!("{a},{b}"), &d);
        assert_eq!(s.sel.len(), 2);
        let acts = s.test_cmd("rkeep", "", &d);
        assert!(acts.contains(&Action::Changed));
        assert!(s.infos.iter().all(|r| r.keep));
        // delete: both are Keep, so nothing is deleted and the panel says so
        let acts = s.test_cmd("rdel", "", &d);
        assert!(acts.iter().any(|x| matches!(x, Action::Toast(t) if t.contains("RUN-003"))));
        assert_eq!(rundiff::run_infos(&d).len(), 2);
        // Keep off on both, then delete
        s.test_cmd("rsel", &format!("{a},{b}"), &d);
        s.test_cmd("rkeep", "", &d);
        assert!(s.infos.iter().all(|r| !r.keep));
        s.test_cmd("rsel", &format!("{a},{b}"), &d);
        s.test_cmd("rdel", "", &d);
        assert!(rundiff::run_infos(&d).is_empty() && s.sel.is_empty());
        let _ = similera_core::fsx::remove_dir_all(d);
    }

    #[test]
    fn sorting_and_the_keep_setting() {
        let d = tmp("sort");
        let _a = make(&d, &["x"]);
        let _b = make(&d, &["y"]);
        similera_core::fsx::write(d.join("similera.proj"), "format=1\nname=p\nruns_keep=7\n").unwrap();
        let mut s = RunsState::default();
        s.rescan(&d, true);
        assert_eq!(s.keep_n, 7);
        s.sort = (Col::Run, true);
        let v = s.sorted();
        assert!(v[0].id < v[1].id);
        s.sort = (Col::Run, false);
        let v = s.sorted();
        assert!(v[0].id > v[1].id);
        assert_eq!(keep_setting_of(&d.join("nope")), 20);
        let _ = similera_core::fsx::remove_dir_all(d);
    }
}

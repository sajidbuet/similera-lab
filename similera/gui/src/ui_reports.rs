// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Reports tab (spec 4.7 GB-R1): a tree (Summary, Synthesis, Implementation, Timing, Bitstream) over the model of `similera_core::report`.
// Bars for cell counts and utilisation, slack highlight (red below zero), the critical-path table with click-to-source-line, export to Markdown
// and CSV. Rule T-1: the stamp `Estimates, not vendor timing.` is the last row of every view that shows a timing number.
use crate::theme::Palette;
use crate::wave;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, RichText, Sense, Stroke, Ui};
use similera_core::report::{self, RunReport, STAMP};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Section { #[default] Summary, Synthesis, Implementation, Timing, Bitstream }

impl Section {
    const ALL: [(Section, &'static str); 5] = [(Section::Summary, "Summary"), (Section::Synthesis, "Synthesis"), (Section::Implementation, "Implementation"), (Section::Timing, "Timing"), (Section::Bitstream, "Bitstream")];
}

#[derive(Default)]
pub struct State {
    pub rep: Option<RunReport>,
    pub sel: Section,
    /// the project folder the report was read for
    pub dir: PathBuf,
    rerun: Option<Receiver<Result<PathBuf, String>>>,
    pub note: String,
}

/// What the Reports tab asks the shell to do.
#[derive(Default)]
pub struct Out { pub jump: Option<(String, usize)>, pub toast: Option<String> }

impl State {
    /// Reads the newest results of the project folder (call when a run has finished, and when the project changes).
    pub fn reload(&mut self, dir: &Path) { self.dir = dir.to_path_buf(); self.rep = Some(report::load(dir)); }
    pub fn clear(&mut self) { self.rep = None; }
    pub fn has_data(&self) -> bool { self.rep.as_ref().map_or(false, |r| r.synth.is_some() || !r.clocks.is_empty() || !r.util.is_empty()) }
}

fn pct_color(p: &Palette, pct: f64) -> Color32 { if pct > 85.0 { p.err } else if pct > 60.0 { p.warn } else { p.accent } }

fn heading(ui: &mut Ui, p: &Palette, t: &str) { ui.label(RichText::new(t).size(11.5).color(p.dim)); ui.add_space(4.0); }

/// One row with a label, a bar of `frac` (0..1) and a text on the right.
fn bar_row(ui: &mut Ui, p: &Palette, label: &str, frac: f64, right: &str, color: Color32, label_w: f32) {
    let (row, _) = ui.allocate_exact_size(vec2(label_w + 330.0, 21.0), Sense::hover());
    ui.painter().text(pos2(row.left(), row.center().y), Align2::LEFT_CENTER, label, crate::fonts::mono(13.0), p.text);
    let bar = egui::Rect::from_min_size(pos2(row.left() + label_w, row.center().y - 4.5), vec2(160.0, 9.0));
    ui.painter().rect_filled(bar, CornerRadius::same(4), p.raised);
    ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, vec2((bar.width() * frac as f32).clamp(3.0, bar.width()), 9.0)), CornerRadius::same(4), color);
    ui.painter().text(pos2(bar.right() + 10.0, row.center().y), Align2::LEFT_CENTER, right, crate::fonts::mono(13.0), p.dim);
}

fn chip(ui: &mut Ui, p: &Palette, text: &str, c: Color32) {
    let g = ui.painter().layout_no_wrap(text.into(), FontId::proportional(12.5), c);
    let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 18.0, 22.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(11), Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 40));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(12.5), c);
    let _ = p;
}

fn stamp(ui: &mut Ui, p: &Palette) {
    ui.add_space(10.0);
    ui.label(RichText::new(STAMP).italics().color(p.dim));
}

pub fn show(ui: &mut Ui, p: &Palette, st: &mut State, dir: &Path, nextpnr: &Path) -> Out {
    let mut out = Out::default();
    // a finished `--report` rerun
    if let Some(rx) = &st.rerun {
        match rx.try_recv() {
            Ok(Ok(f)) => { st.rerun = None; st.note.clear(); st.reload(dir); out.toast = Some(format!("Critical paths written to {}", f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())); }
            Ok(Err(e)) => { st.rerun = None; st.note = e; }
            Err(std::sync::mpsc::TryRecvError::Empty) => { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
            Err(_) => { st.rerun = None; }
        }
    }
    if st.rep.is_none() || st.dir != dir { st.reload(dir); }
    // header: actions
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        if wave::chip_button(ui, p, "Reload") { st.reload(dir); }
        if let Some(r) = &st.rep {
            if wave::chip_button(ui, p, "Export Markdown") { out.toast = Some(export(dir, r, "md")); }
            if wave::chip_button(ui, p, "Export CSV") { out.toast = Some(export(dir, r, "csv")); }
            let no_paths = r.paths.is_empty() && r.clocks.len() > 0;
            if no_paths && st.rerun.is_none() && wave::chip_button(ui, p, "Generate critical paths") {
                let (d, n) = (dir.to_path_buf(), nextpnr.to_path_buf());
                let (tx, rx) = std::sync::mpsc::channel();
                st.rerun = Some(rx);
                let ctx = ui.ctx().clone();
                similera_core::task::spawn(move || { let _ = tx.send(report::rerun_paths(&d, &n)); ctx.request_repaint(); });
            }
        }
        if st.rerun.is_some() { ui.label(RichText::new("running nextpnr with --report ...").color(p.dim)); }
        if !st.note.is_empty() { ui.label(RichText::new(&st.note).color(p.err)); }
    });
    ui.add_space(2.0);
    let Some(r) = st.rep.clone() else { return out };
    if !st.has_data() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("No report yet").size(16.0).color(p.dim));
            ui.label(RichText::new("Run Generate Bitstream (Flow menu or F8) for a full report, or Run Synthesis for the cell counts and Run Implementation for utilization, I/O banks and timing.").color(p.dim));
            ui.label(RichText::new("The report reads the newest results of this project. Reload after a run.").small().color(p.dim));
            for n in &r.notes { ui.label(RichText::new(n).small().color(p.dim)); }
        });
        return out;
    }
    ui.horizontal_top(|ui| {
        // tree
        ui.vertical(|ui| {
            ui.set_width(150.0);
            ui.add_space(6.0);
            egui::ScrollArea::vertical().id_salt("rep_tree").auto_shrink([false, false]).show(ui, |ui| {
            for (s, name) in Section::ALL {
                let sel = st.sel == s;
                let (rect, resp) = ui.allocate_exact_size(vec2(140.0, 26.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                crate::a11y::selected(&resp, name, sel);
                if sel { ui.painter().rect_filled(rect, CornerRadius::same(5), p.accent_soft); ui.painter().rect_filled(egui::Rect::from_min_size(pos2(rect.left(), rect.top() + 5.0), vec2(3.0, 16.0)), CornerRadius::same(1), p.accent); }
                else if resp.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(5), p.hover); }
                let dot = match s {
                    Section::Timing => r.clocks.iter().all(|c| c.pass).then_some(p.ok).or(Some(p.err)).filter(|_| !r.clocks.is_empty()),
                    Section::Synthesis => r.synth.as_ref().map(|y| if y.latches > 0 { p.warn } else { p.ok }),
                    Section::Implementation => (!r.util.is_empty()).then(|| if r.io.as_ref().map_or(false, |io| io.banks.iter().any(|b| b.mixed_voltage())) { p.warn } else { p.ok }),
                    Section::Bitstream => r.bit_bytes.map(|_| p.ok),
                    Section::Summary => None,
                };
                if let Some(c) = dot { ui.painter().circle_filled(pos2(rect.right() - 12.0, rect.center().y), 4.0, c); }
                ui.painter().text(pos2(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, name, FontId::proportional(14.0), if sel { p.text } else { p.dim });
                if resp.clicked() { st.sel = s; }
            }
            });
        });
        let top = ui.min_rect().top();
        ui.painter().vline(ui.min_rect().right() + 4.0, egui::Rangef::new(top, top + 400.0), Stroke::new(1.0, p.border));
        ui.add_space(14.0);
        egui::ScrollArea::both().id_salt("rep_body").auto_shrink([false, false]).show(ui, |ui| {
            // the scroll area takes over the horizontal layout of its parent: the body is stacked vertically on purpose
            ui.vertical(|ui| {
                ui.add_space(8.0);
                match st.sel {
                    Section::Summary => summary(ui, p, &r),
                    Section::Synthesis => synthesis(ui, p, &r),
                    Section::Implementation => implementation(ui, p, &r),
                    Section::Timing => timing(ui, p, &r, &mut out),
                    Section::Bitstream => bitstream(ui, p, &r),
                }
            });
        });
    });
    out
}

/// The result in sentences (review 2026-12-31): does it fit, is it fast enough, is the bitstream there. True: good; None: not known yet.
fn verdict(r: &RunReport) -> Vec<(Option<bool>, String)> {
    let mut v = vec![];
    match r.util.iter().filter(|u| u.available > 0).max_by(|a, b| a.pct().total_cmp(&b.pct())) {
        Some(u) if u.pct() > 100.0 => v.push((Some(false), format!("Does not fit the chip: {} {} needed, {} there", u.used, u.kind, u.available))),
        Some(u) => v.push((Some(true), format!("Fits the chip: the fullest part is {}, {:.1} % used", u.kind, u.pct()))),
        None => v.push((None, if r.synth.is_some() { "Fit not known yet: run Implementation" } else { "Nothing built yet: run Synthesis" }.to_string())),
    }
    if let Some(c) = r.clocks.iter().min_by(|a, b| (a.achieved_mhz / a.target_mhz).total_cmp(&(b.achieved_mhz / b.target_mhz))) {
        let t = format!("{:.1} MHz reached, {:.1} MHz wanted (estimate)", c.achieved_mhz, c.target_mhz);
        v.push(if r.clocks.iter().all(|c| c.pass) { (Some(true), format!("Fast enough: {t}")) } else { (Some(false), format!("Too slow: {t}")) });
    } else if !r.util.is_empty() { v.push((None, "No clock in this design, so no speed to check".into())); }
    if !r.util.is_empty() { v.push(match r.bit_bytes { Some(_) => (Some(true), "Bitstream written: ready for Program Device".into()), None => (None, "No bitstream yet: run Generate Bitstream".into()) }); }
    v
}

fn summary(ui: &mut Ui, p: &Palette, r: &RunReport) {
    for (good, text) in verdict(r) {
        ui.horizontal(|ui| {
            let (q, _) = ui.allocate_exact_size(vec2(16.0, 22.0), Sense::hover());
            let (ic, c) = match good { Some(true) => (crate::icons::Icon::Check, p.ok), Some(false) => (crate::icons::Icon::Close, p.err), None => (crate::icons::Icon::Info, p.dim) };
            crate::icons::paint(ui.painter(), q.center(), 5.5, ic, c);
            ui.label(RichText::new(text).size(15.0).color(p.text));
        });
    }
    ui.add_space(12.0);
    // two columns, one under the other in a narrow pane
    let layout = if ui.available_width() < 840.0 { egui::Layout::top_down(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Min) };
    ui.with_layout(layout, |ui| {
        ui.vertical(|ui| {
            ui.set_width(360.0);
            heading(ui, p, "SYNTHESIS");
            match &r.synth {
                Some(s) => {
                    ui.label(RichText::new(format!("{} cells", s.total)).size(20.0).color(p.text));
                    ui.label(RichText::new(format!("{} latches", s.latches)).color(if s.latches > 0 { p.warn } else { p.dim }));
                }
                None => { ui.label(RichText::new("not run").color(p.dim)); }
            }
            ui.add_space(14.0);
            heading(ui, p, "BITSTREAM");
            ui.label(RichText::new(r.bit_bytes.map_or("not generated".to_string(), |b| format!("{b} bytes"))).color(p.text));
        });
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.set_width(460.0);
            heading(ui, p, "IMPLEMENTATION  (key resources)");
            for u in r.util.iter().filter(|u| similera_core::report::is_key_resource(&u.kind)) {
                bar_row(ui, p, &u.kind, u.pct() / 100.0, &format!("{} / {}   {:.2} %", u.used, u.available, u.pct()), pct_color(p, u.pct()), 120.0);
            }
            ui.add_space(14.0);
            heading(ui, p, "TIMING  (path timing report)");
            for c in &r.clocks {
                ui.horizontal(|ui| {
                    chip(ui, p, if c.pass { "MET" } else { "NOT MET" }, if c.pass { p.ok } else { p.err });
                    ui.label(RichText::new(format!("{}   {:.2} MHz vs {:.2} MHz   slack {:+.3} ns", c.clock, c.achieved_mhz, c.target_mhz, c.slack_ns())).monospace().color(if c.pass { p.text } else { p.err }));
                });
            }
            if r.clocks.is_empty() { ui.label(RichText::new("not run").color(p.dim)); }
            stamp(ui, p);
        });
    });
    ui.add_space(16.0);
    if !r.inputs.is_empty() || !r.notes.is_empty() {
        heading(ui, p, "READ FROM");
        for i in &r.inputs { ui.label(RichText::new(i).small().monospace().color(p.dim)); }
        for n in &r.notes { ui.label(RichText::new(format!("note: {n}")).small().color(p.warn)); }
    }
}

fn synthesis(ui: &mut Ui, p: &Palette, r: &RunReport) {
    let Some(s) = &r.synth else { ui.label(RichText::new("Run Synthesis first.").color(p.dim)); return };
    heading(ui, p, "SYNTHESIS  (cell counts, Yosys stat)");
    let mut cells = s.cells.clone();
    cells.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let max = cells.first().map_or(1, |c| c.1).max(1) as f64;
    for (name, n) in &cells {
        let latch = similera_core::report::is_latch(name);
        bar_row(ui, p, name, *n as f64 / max, &n.to_string(), if latch { p.warn } else { p.kw }, 110.0);
    }
    ui.add_space(6.0);
    ui.label(RichText::new(format!("{} cells in the statistics block, {} latches", s.total, s.latches)).color(if s.latches > 0 { p.warn } else { p.dim }));
    if s.latches > 0 { ui.label(RichText::new("A latch in a design meant to be clocked logic is usually a mistake (an `always_comb` or `case` that does not assign on every path).").small().color(p.warn)); }
}

fn implementation(ui: &mut Ui, p: &Palette, r: &RunReport) {
    if r.util.is_empty() { ui.label(RichText::new("Run Implementation first.").color(p.dim)); return; }
    heading(ui, p, "UTILIZATION  (place and route estimate)");
    for u in r.util.iter().filter(|u| similera_core::report::is_resource(u)) {
        bar_row(ui, p, &u.kind, u.pct() / 100.0, &format!("{} / {}   {:.2} %", u.used, u.available, u.pct()), pct_color(p, u.pct()), 150.0);
    }
    io_banks(ui, p, r);
}

/// The I/O bank table (GS-8): one row per bank that has a constrained pin: pins used of the user I/O pins the package has in that bank, and the
/// I/O standards. A bank whose standards imply more than one supply voltage is marked (a 7-series bank has one VCCO). When the table cannot be
/// made, the reason is the note of the report (no constraints file, no X-Ray package file), shown under the heading.
fn io_banks(ui: &mut Ui, p: &Palette, r: &RunReport) {
    ui.add_space(16.0);
    heading(ui, p, &format!("I/O BANKS  (constraints file and the {} of the part)", r.io.as_ref().map_or("package file", |io| io.source)));
    let Some(io) = &r.io else {
        let notes: Vec<&String> = r.notes.iter().filter(|n| n.starts_with("I/O banks:")).collect();
        ui.label(RichText::new(if notes.is_empty() { "No bank table: the constraints file or the package file of the part was not found." } else { "No bank table:" }).small().color(p.dim));
        for n in notes { ui.label(RichText::new(n.as_str()).small().color(p.dim)); }
        return;
    };
    for b in &io.banks {
        let mixed = b.mixed_voltage();
        let std = if b.stds.is_empty() { "no IOSTANDARD".to_string() } else { b.stds.join(" ") };
        let c = if mixed { p.warn } else { p.accent };
        bar_row(ui, p, &format!("bank {}", b.bank), if b.user_io == 0 { 0.0 } else { b.used as f64 / b.user_io as f64 }, &format!("{} / {}   {}{}", b.used, b.user_io, std, if mixed { "   more than one supply voltage" } else { "" }), c, 150.0);
    }
    let pads = r.pads().map_or(String::new(), |(u, a)| format!("; nextpnr placed {u} of {a} pads (pad sites of the whole device)"));
    ui.label(RichText::new(format!("{} pins assigned{pads}", io.constrained)).small().color(p.dim));
    if io.no_std > 0 { ui.label(RichText::new(format!("{} assigned pins have no IOSTANDARD line", io.no_std)).small().color(p.warn)); }
    // the other notes of the table (pins missing from the package file, a pad count that differs from the constraints)
    for n in r.notes.iter().filter(|n| n.starts_with("I/O banks:")) { ui.label(RichText::new(n.as_str()).small().color(p.warn)); }
}

fn bitstream(ui: &mut Ui, p: &Palette, r: &RunReport) {
    heading(ui, p, "BITSTREAM");
    ui.label(RichText::new(r.bit_bytes.map_or("not generated yet: run Generate Bitstream".to_string(), |b| format!("{b} bytes"))).monospace().color(p.text));
}

/// The timing page without a clock: before an implementation, and after one of a design that has none (a gate).
fn no_clock_text(implemented: bool) -> &'static str {
    if implemented { "This design has no clock, so there is no clock frequency to report." } else { "Run Implementation first." }
}

fn timing(ui: &mut Ui, p: &Palette, r: &RunReport, out: &mut Out) {
    heading(ui, p, "PATH TIMING REPORT  (open tool estimate, not sign-off)");
    if r.clocks.is_empty() { ui.label(RichText::new(no_clock_text(!r.util.is_empty())).color(p.dim)); stamp(ui, p); return; }
    for c in &r.clocks {
        let (row, _) = ui.allocate_exact_size(vec2(560.0, 48.0), Sense::hover());
        ui.painter().text(pos2(row.left(), row.top() + 9.0), Align2::LEFT_CENTER, &c.clock, crate::fonts::mono(12.0), p.dim);
        let col = if c.pass { p.text } else { p.err };
        ui.painter().text(pos2(row.left(), row.top() + 30.0), Align2::LEFT_CENTER, format!("{:.2} MHz  vs  {:.2} MHz target    slack {:+.3} ns", c.achieved_mhz, c.target_mhz, c.slack_ns()), crate::fonts::mono(13.5), col);
        let chip_r = egui::Rect::from_min_size(pos2(row.left() + 470.0, row.top() + 6.0), vec2(72.0, 22.0));
        let cc = if c.pass { p.ok } else { p.err };
        ui.painter().rect_filled(chip_r, CornerRadius::same(11), Color32::from_rgba_unmultiplied(cc.r(), cc.g(), cc.b(), 40));
        ui.painter().text(chip_r.center(), Align2::CENTER_CENTER, if c.pass { "MET" } else { "NOT MET" }, FontId::proportional(12.5), cc);
    }
    // N-07: what the timing rests on: derived clocks, paths between clocks, clocks at the default, constraints not applied, and the limits
    if let Some(t) = &r.timing {
        if !t.derived.is_empty() { ui.label(RichText::new(format!("Derived by an {}: {}", r.pll_name(), t.derived.iter().map(|d| format!("{} ({:.2} MHz)", d.0, d.1)).collect::<Vec<_>>().join(", "))).color(p.text)); }
        if !t.default_clocks.is_empty() { ui.label(RichText::new(format!("No create_clock, timed at the default 100 MHz: {} (TIM-007)", t.default_clocks.join(", "))).color(p.warn)); }
        if !t.crossings.is_empty() {
            ui.label(RichText::new("Paths between clocks (worst per pair; between unrelated clocks a synchroniser is needed, see LNT-011):").color(p.dim));
            for (a, b, ns) in &t.crossings { ui.label(RichText::new(format!("  {a} -> {b}   {ns:.3} ns")).monospace().color(p.text)); }
        }
        if !t.not_applied.is_empty() {
            ui.label(RichText::new("Constraint lines the open flow does not apply in full (Timing Constraints tab):").color(p.warn));
            for (l, c, w) in &t.not_applied { ui.label(RichText::new(format!("  line {l}: {c}: {w}")).small().color(p.dim)); }
        }
        for n in similera_core::report::TIMING_LIMITS { ui.label(RichText::new(format!("Note: {n}")).small().color(p.dim)); }
    }
    if r.paths.is_empty() { ui.add_space(6.0); ui.label(RichText::new("No critical-path data. Use `Generate critical paths` (nextpnr is run again with --report) or let the flow pass --report.").small().color(p.dim)); }
    for (pi, path) in r.paths.iter().enumerate() {
        ui.add_space(12.0);
        heading(ui, p, &format!("CRITICAL PATH {}   {} to {}   {:.3} ns{}", pi + 1, path.from_clock, path.to_clock, path.total_ns, path.slack_ns().map_or(String::new(), |s| format!("   slack {s:+.3} ns"))));
        let maxd = path.segs.iter().map(|s| s.delay_ns).fold(0.0f64, f64::max).max(0.001);
        for (si, s) in path.segs.iter().enumerate() {
            let jump = s.jump();
            let (row, resp) = ui.allocate_exact_size(vec2(860.0, 20.0), Sense::click());
            let resp = if jump.is_some() { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
            // the names in the row are shortened: the tooltip has them in full, with every source position of the step
            let resp = resp.on_hover_ui(|ui| {
                ui.label(RichText::new(format!("{}   {:.3} ns", s.kind, s.delay_ns)).strong());
                if let Some(n) = &s.net { ui.label(RichText::new(format!("net: {n}")).monospace().small()); }
                ui.label(RichText::new(format!("from {}  to {}", s.from_cell, s.to_cell)).monospace().small());
                for x in &s.sources { ui.label(RichText::new(format!("{}:{}{}", x.file, x.line, if x.external { "  (tool library)" } else { "" })).monospace().small()); }
                if jump.is_some() { ui.label(RichText::new("click to open the source line").small().weak()); }
            });
            crate::a11y::lazy(&resp, jump.is_some(), || format!("Critical path step {}: {} {:.3} ns", si + 1, s.kind, s.delay_ns));
            if si % 2 == 1 { ui.painter().rect_filled(row, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(p.text.r(), p.text.g(), p.text.b(), 8)); }
            if resp.hovered() && jump.is_some() { ui.painter().rect_filled(row, CornerRadius::same(3), p.hover); }
            let kc = match s.kind.as_str() { "routing" => p.ty, "logic" => p.kw, "clk-to-q" | "setup" => p.sys, _ => p.dim };
            ui.painter().text(pos2(row.left() + 6.0, row.center().y), Align2::LEFT_CENTER, &s.kind, crate::fonts::mono(12.5), kc);
            let bar = egui::Rect::from_min_size(pos2(row.left() + 92.0, row.center().y - 3.5), vec2(90.0, 7.0));
            ui.painter().rect_filled(bar, CornerRadius::same(3), p.raised);
            ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, vec2((bar.width() * (s.delay_ns / maxd) as f32).max(if s.delay_ns > 0.0 { 2.0 } else { 0.0 }), 7.0)), CornerRadius::same(3), kc);
            ui.painter().text(pos2(bar.right() + 10.0, row.center().y), Align2::LEFT_CENTER, format!("{:.3} ns", s.delay_ns), crate::fonts::mono(12.5), p.text);
            let name = s.net.as_deref().unwrap_or(&s.from_cell);
            let short: String = if name.chars().count() > 46 { name.chars().take(45).collect::<String>() + "…" } else { name.to_string() };
            ui.painter().text(pos2(row.left() + 270.0, row.center().y), Align2::LEFT_CENTER, short, crate::fonts::mono(12.5), p.dim);
            if let Some((f, l)) = &jump { ui.painter().text(pos2(row.right() - 8.0, row.center().y), Align2::RIGHT_CENTER, format!("{f}:{l}"), crate::fonts::mono(12.5), p.accent); }
            if resp.clicked() { if let Some(j) = jump { out.jump = Some(j); } }
        }
    }
    stamp(ui, p);
}

/// Writes `<project>/reports/<top>-report.<ext>` and returns the toast text (no file dialog: the path is shown, and the folder is inside the project).
fn export(dir: &Path, r: &RunReport, ext: &str) -> String {
    let text = if ext == "md" { report::to_markdown(r) } else { report::to_csv(r) };
    let d = dir.join("reports");
    let _ = similera_core::fsx::create_dir_all(&d);
    let name = format!("{}-report.{ext}", if r.top.is_empty() { "project" } else { &r.top });
    match similera_core::fsx::write(d.join(&name), text) { Ok(_) => format!("Exported reports/{name}"), Err(e) => format!("Export failed: {e}") }
}

#[cfg(test)]
mod tests {
    //! Headless frames of the Reports tab on the stored outputs of a real MINI-CPU build (core/tests/fixtures/report): the Implementation page has
    //! the I/O bank table (GS-8), the empty and the missing-data states say what to do. The painted texts are collected from the frame's shapes.
    use super::*;
    use eframe::egui::{epaint::Shape, Rect};

    const STAT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/report/mini-cpu-stat.txt"));
    const JSON: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/report/mini-cpu_report.json"));
    const CSV: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/report/xc7a100tcsg324-1_package_pins.csv"));
    const XDC: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/mini-cpu/mini_cpu.xdc"));

    fn mini() -> RunReport {
        let (c, u, paths) = report::parse_report_json(JSON).unwrap();
        RunReport { top: "mini".into(), synth: Some(report::parse_stat(STAT)), clocks: c, util: u, paths, bit_bytes: Some(3825892),
            io: Some(report::io_use(XDC, &report::parse_package_pins(CSV), "xc7a100tcsg324-1")), ..Default::default() }
    }

    fn collect(s: &Shape, out: &mut String) {
        match s { Shape::Text(t) => { out.push_str(t.galley.text()); out.push('\n'); } Shape::Vec(v) => for x in v { collect(x, out); }, _ => {} }
    }

    /// One frame of the tab with `rep` and `sel`; returns every text that was painted.
    fn frame(rep: Option<RunReport>, sel: Section) -> String {
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let mut st = State { rep, sel, dir: PathBuf::from("C:\\similera-test-project"), ..Default::default() };
        let mut all = String::new();
        for i in 0..2 {
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0)));
            raw.time = Some(0.05 * (i + 1) as f64);
            let dir = st.dir.clone();
            let o = ctx.run_ui(raw, |ui| { let _ = show(ui, &p, &mut st, &dir, Path::new("C:\\no\\nextpnr.exe")); });
            all.clear();
            for cs in &o.shapes { collect(&cs.shape, &mut all); }
        }
        all
    }

    #[test]
    fn the_summary_says_it_in_sentences() {
        let good = |r: &RunReport| verdict(r).iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(good(&RunReport::default()), vec![None]);
        let mut r = mini();
        assert_eq!(good(&r), vec![Some(true); 3], "{:?}", verdict(&r));
        let t = frame(Some(r.clone()), Section::Summary);
        assert!(t.contains("Fits the chip") && t.contains("Fast enough") && t.contains("ready for Program Device") && t.contains(STAMP), "{t}");
        r.clocks[0].achieved_mhz = 80.0; r.clocks[0].target_mhz = 100.0; r.clocks[0].pass = false; r.bit_bytes = None;
        assert_eq!(good(&r), vec![Some(true), Some(false), None]);
        r.clocks.clear();
        assert!(verdict(&r)[1].1.contains("No clock"));
    }

    /// 1.0.2 said "Run Implementation first." after the implementation of a gate, which has no clock.
    #[test]
    fn a_design_without_a_clock_has_its_own_timing_text() {
        assert_eq!(super::no_clock_text(false), "Run Implementation first.");
        assert!(super::no_clock_text(true).contains("no clock"));
    }

    #[test]
    fn implementation_page_has_the_bank_table() {
        let t = frame(Some(mini()), Section::Implementation);
        assert!(t.contains("I/O BANKS"), "{t}");
        assert!(t.contains("bank 14") && t.contains("bank 15") && t.contains("bank 35"), "{t}");
        assert!(t.contains("15 / 50   LVCMOS33") && t.contains("1 / 50   LVCMOS33"), "{t}");
        assert!(t.contains("21 pins assigned; nextpnr placed 21 of 630 pads"), "{t}");
        assert!(!t.contains("more than one supply voltage"));
    }

    #[test]
    fn a_bank_with_two_supply_voltages_is_marked() {
        let mut r = mini();
        r.io.as_mut().unwrap().banks[2].stds = vec!["LVCMOS18".into(), "LVCMOS33".into()];
        let t = frame(Some(r), Section::Implementation);
        assert!(t.contains("more than one supply voltage"), "{t}");
    }

    #[test]
    fn missing_bank_data_says_why() {
        let mut r = mini();
        r.io = None;
        r.notes.push("I/O banks: C:\\x\\package_pins.csv not found (the X-Ray data of part xc7a100tcsg324-1 is not installed)".into());
        let t = frame(Some(r), Section::Implementation);
        assert!(t.contains("No bank table:") && t.contains("not installed"), "{t}");
        assert!(!t.contains("bank 14"));
    }

    #[test]
    fn empty_report_says_what_to_run() {
        let t = frame(Some(RunReport::default()), Section::Summary);
        assert!(t.contains("No report yet") && t.contains("Generate Bitstream") && t.contains("F8"), "{t}");
    }
}

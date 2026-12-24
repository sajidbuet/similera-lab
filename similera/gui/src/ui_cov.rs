// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-08 (report 64, row W9), part A: the Coverage tab. Toggle coverage of the last simulation (similera_core::coverage, read from the VCD of
// the Simulation view): the share of the design's bits that rose and fell, per instance with a bar, and the signals whose bits did not, with
// what they did (stayed 0, stayed 1, only rose, only fell, never 0 or 1). A click on a signal opens its declaration. Line and branch coverage
// (which statements ran) is not here: it needs an instrumenting simulator.
use crate::theme::Palette;
use eframe::egui::{self, vec2, CornerRadius, RichText, Sense, Ui};
use similera_core::coverage::{self, Coverage};
use similera_core::project::{Kind, Project};
use similera_core::vcd::Vcd;
use std::sync::Arc;

#[derive(Default)]
pub struct State {
    cov: Option<Coverage>,
    seen: Option<usize>,
    pub show_all: bool,
    pub filter: String,
    /// part B: the Verilator line-coverage run and its result
    line_job: Option<coverage::LineJob>,
    pub line: Option<Result<coverage::LineCov, String>>,
    line_new: bool,
    /// the page's scroll offset to set at the next frame (a new line result: the top; typing in the filter: the filter row)
    scroll_to: Option<f32>,
    vlt: Option<Result<(), String>>,
}

/// What the tab asks the shell to do: open a file at a line.
#[derive(Default)]
pub struct Out { pub jump: Option<(String, usize)> }

impl State {
    /// Part B: line, branch and expression coverage with Verilator (only when it is installed on this PC: it is not part of the bundle).
    /// The button bar: kept above the scrolling page so that it stays in view.
    fn line_bar(&mut self, ui: &mut Ui, p: &Palette, proj: &Project, tools: &similera_core::bundle::Tools) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("LINE COVERAGE (Verilator)").small().strong().color(p.dim));
            match &self.vlt {
                Some(Ok(())) => {
                    let running = self.line_job.is_some();
                    let b = ui.add_enabled(!running, egui::Button::new("Run line coverage"));
                    crate::a11y::name(&b, "Run line coverage", !running);
                    if b.clicked() { self.line = None; self.line_job = Some(coverage::start_line_run(proj.dir.clone(), tools.clone())); }
                    if running { ui.spinner(); ui.label(RichText::new("building and running the testbench with Verilator (the first build takes about half a minute) ...").color(p.dim)); }
                }
                // SIMILERA Web (EW-4): no Verilator in a browser (the line says so instead of "not installed on this PC")
                Some(Err(_)) if crate::web::WEB => { ui.add(egui::Label::new(RichText::new(crate::web::text(crate::web::Need::LineCov)).small().color(p.dim)).wrap()); }
                Some(Err(e)) => { ui.label(RichText::new(format!("not available: Verilator and g++ are not installed on this PC (they are not part of the tool bundle): {e}")).small().color(p.dim)); }
                None => {}
            }
        });
    }

    /// The result of the last line-coverage run (in the scrolling page).
    fn line_section(&mut self, ui: &mut Ui, p: &Palette, out: &mut Out) {
        match &self.line {
            None => {}
            Some(Err(e)) => { ui.label(RichText::new(format!("Line coverage could not run: {e}")).color(p.err)); }
            Some(Ok(r)) => {
                if let Some(t) = &r.tb_result { ui.label(RichText::new(t).monospace().color(if t.contains("PASS") { p.ok } else { p.err })); }
                for (k, n) in [("line", "Lines (statements and case items)"), ("branch", "Branches (if / else)"), ("expr", "Expression terms")] {
                    let (h, t) = r.of(k);
                    let l = ui.label(RichText::new(format!("{n}: {h} of {t} ran ({:.1} %)", if t == 0 { 100.0 } else { 100.0 * h as f64 / t as f64 })).color(if h == t { p.ok } else { p.warn }));
                    crate::a11y::name(&l, &format!("{n} {h} of {t}"), true);
                }
                let missed: Vec<&coverage::Point> = ["line", "branch", "expr"].iter().flat_map(|k| r.missed(k)).collect();
                if !missed.is_empty() {
                    ui.label(RichText::new("Never run in this testbench:").color(p.dim));
                    for m in missed {
                        ui.horizontal(|ui| {
                            let lk = ui.link(format!("{}:{}", m.file, m.line));
                            crate::a11y::name(&lk, &format!("never run {} line {}", m.file, m.line), true);
                            if lk.clicked() { out.jump = Some((m.file.clone(), m.line)); }
                            ui.label(RichText::new(format!("{} {} in {}", m.kind, m.comment, m.hier)).small().color(p.dim));
                        });
                    }
                }
            }
        }
    }
}

impl State {
    pub fn debug(&self) -> String {
        match &self.cov {
            None => "cov[-]".into(),
            Some(c) => { let (a, b) = c.bits(); let l = match &self.line { None => if self.line_job.is_some() { "running".to_string() } else { "-".to_string() }, Some(Err(_)) => "error".to_string(), Some(Ok(r)) => { let (h, n) = r.of("line"); format!("{h}/{n};missed:{}", r.missed("line").len()) } }; format!("cov[bits={a}/{b} pct={:.1} instances={} gaps={} all={} lines={l}]", c.percent(), c.per_instance().len(), c.signals.iter().filter(|s| s.covered() < s.bits.len()).count(), self.show_all) }
        }
    }

    /// The button bar stays at the top; the rest scrolls as one page (a nested scroll area for the signal rows got only the height left
    /// under the summary, a few pixels in a small window: verify-n08 row 4, 2026-12-10).
    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, proj: &Project, vcd: Option<&Arc<Vcd>>, tools: &similera_core::bundle::Tools) -> Out {
        // part B: a finished Verilator run
        if let Some(j) = &self.line_job {
            match j.rx.try_recv() {
                Ok(r) => { self.line = Some(r); self.line_job = None; self.line_new = true; }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.line = Some(Err("the coverage run stopped without a result".into())); self.line_job = None; }
                Err(_) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        if self.vlt.is_none() { self.vlt = Some(similera_core::vlt::find(&tools.root).map(|_| ())); }
        self.line_bar(ui, p, proj, tools);
        ui.separator();
        // the page's own offset is set; scroll_to_me would also scroll the scroll area egui_dock puts around every tab, bar included
        if std::mem::take(&mut self.line_new) { self.scroll_to = Some(0.0); }
        let mut sa = egui::ScrollArea::vertical().id_salt("cov_page").auto_shrink([false, false]);
        if let Some(y) = self.scroll_to.take() { sa = sa.vertical_scroll_offset(y); }
        sa.show(ui, |ui| self.body(ui, p, proj, vcd)).inner
    }

    fn body(&mut self, ui: &mut Ui, p: &Palette, proj: &Project, vcd: Option<&Arc<Vcd>>) -> Out {
        let mut out = Out::default();
        let origin = ui.min_rect().top();
        if self.line.is_some() {
            self.line_section(ui, p, &mut out);
            ui.separator();
        }
        let Some(vcd) = vcd else {
            ui.add_space(16.0);
            ui.label(RichText::new("Run Simulation (F5): the toggle coverage of the design appears here.").color(p.dim));
            return out;
        };
        let key = Arc::as_ptr(vcd) as usize;
        if self.seen != Some(key) {
            let designs: Vec<(String, String)> = proj.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| (d.name.clone(), d.text.clone())).collect();
            let all: Vec<(String, String)> = proj.docs.iter().map(|d| (d.name.clone(), d.text.clone())).collect();
            let top = vcd.vars.first().map(|v| v.scope.split('.').next().unwrap_or("").to_string()).unwrap_or_default();
            self.cov = Some(coverage::toggle(vcd, &designs, &all, &top));
            self.seen = Some(key);
        }
        let Some(c) = self.cov.as_ref() else { return out };
        if c.signals.is_empty() {
            ui.add_space(16.0);
            ui.label(RichText::new("No signal of the design is in the waveform file (the testbench dumps only its own signals?). Use $dumpvars(0, <testbench>) to dump the whole design.").color(p.dim));
            return out;
        }
        let (cv, t) = c.bits();
        ui.label(RichText::new(format!("Toggle coverage: {cv} of {t} bits of the design rose and fell in the run ({:.1} %)", c.percent())).strong().color(p.text));
        ui.label(RichText::new("A bit that never changed is a part of the design the testbench did not exercise: its checks cannot have tested it. This is toggle coverage, not line or branch coverage.").small().color(p.dim));
        ui.add_space(6.0);
        // per instance
        for (s, a, b) in c.per_instance() {
            let pct = if b == 0 { 100.0 } else { 100.0 * a as f64 / b as f64 };
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{:<18}", if s.is_empty() { "(top of the design)".to_string() } else { s.clone() })).monospace().color(p.text));
                let (r, _) = ui.allocate_exact_size(vec2(160.0, 14.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(3), p.raised);
                let col = if pct >= 90.0 { p.ok } else if pct >= 60.0 { p.warn } else { p.err };
                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(r.width() * (pct / 100.0) as f32, r.height())), CornerRadius::same(3), col);
                let l = ui.label(RichText::new(format!("{a:>4} / {b:<4} {pct:>5.1} %")).monospace().color(p.dim));
                crate::a11y::name(&l, &format!("{} {pct:.1} percent", if s.is_empty() { "top" } else { &s }), true);
            });
        }
        ui.add_space(8.0);
        let row = ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_all, "Show fully toggled signals too");
            let te = ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("filter signals").desired_width(160.0));
            crate::a11y::name(&te, "Filter signals", true);
            te.changed()
        });
        // typing in the filter scrolls the page so that the filter row and the matches below it are in view
        if row.inner { self.scroll_to = Some(row.response.rect.top() - origin); ui.ctx().request_repaint(); }
        let f = self.filter.to_lowercase();
        egui::Grid::new("cov_grid").num_columns(4).striped(true).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
            for h in ["Signal", "Bits toggled", "Not toggled", "Declared"] { ui.label(RichText::new(h).strong().color(p.text)); }
            ui.end_row();
            for s in c.signals.iter().filter(|s| self.show_all || s.covered() < s.bits.len()).filter(|s| f.is_empty() || s.path().to_lowercase().contains(&f)) {
                ui.label(RichText::new(s.path()).monospace().color(p.text));
                let full = s.covered() == s.bits.len();
                ui.label(RichText::new(format!("{} / {}", s.covered(), s.bits.len())).monospace().color(if full { p.ok } else { p.warn }));
                let gaps: Vec<String> = s.gaps().into_iter().map(|(b, r)| format!("{r} {}", b.label())).collect();
                ui.label(RichText::new(if gaps.is_empty() { "-".into() } else { gaps.join("; ") }).color(p.dim));
                if s.line > 0 {
                    let r = ui.link(format!("{}:{}", s.file, s.line));
                    crate::a11y::name(&r, &format!("{} declared at {} line {}", s.path(), s.file, s.line), true);
                    if r.clicked() { out.jump = Some((s.file.clone(), s.line)); }
                } else { ui.label(RichText::new("-").color(p.dim)); }
                ui.end_row();
            }
        });
        out
    }
}

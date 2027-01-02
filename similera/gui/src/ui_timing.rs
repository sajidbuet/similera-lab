// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-07 (report 64, row S5): the Timing Constraints tab. Reads the project's constraints file as the open flow treats it
// (similera_core::timingcons): the clocks with an editable period each (clockcfg::set_period_at rewrites that line only) and "Add clock" for an
// input port without one; every timing command with what the open flow does with it (applied, partly applied, not applied, error) and why;
// the limits every timing report of the open flow has; and, after an implementation, the timing the last run rests on (the clocks an
// MMCM/PLL derived, the paths between clocks, clocks timed at the default). A click on a line number opens the constraints file there.
use crate::theme::Palette;
use eframe::egui::{self, RichText, Ui};
use similera_core::clockcfg;
use similera_core::project::{Kind, Project};
use similera_core::report::{RunReport, TIMING_LIMITS};
use similera_core::timingcons::{self, Status};
use std::collections::HashMap;

#[derive(Default)]
pub struct State {
    /// typed periods per clock line (0-based), and the port and period of "Add clock"
    edits: HashMap<usize, String>,
    add_port: String,
    add_ns: String,
    pub status: Option<(bool, String)>,
    /// for the scripted checks
    pub n_clocks: usize,
    pub n_items: usize,
    pub n_not_applied: usize,
    /// the report of the last run, read again when build/pnr.log changes
    rep: Option<RunReport>,
    rep_time: Option<std::time::SystemTime>,
}

/// What the tab asks the shell to do.
#[derive(Default)]
pub struct Out {
    /// (document, new text): store it and save
    pub new_text: Option<(usize, String)>,
    /// open the constraints file at this line
    pub jump: Option<(String, usize)>,
}

/// The constraints document of a project (the `constraints=` key, else the first constraints file).
pub fn xdc_index(p: &Project) -> Option<usize> {
    p.get("constraints").and_then(|c| p.docs.iter().position(|d| d.name == c)).or_else(|| p.docs.iter().position(|d| d.kind == Kind::Constraint))
}

impl State {
    pub fn debug(&self) -> String {
        format!("timing[clocks={} items={} not_applied={} run={} status={}]", self.n_clocks, self.n_items, self.n_not_applied, self.rep.as_ref().and_then(|r| r.timing.as_ref()).map_or("-".to_string(), |t| format!("derived:{};crossings:{}", t.derived.iter().map(|d| d.0.clone()).collect::<Vec<_>>().join("+"), t.crossings.len())), self.status.as_ref().map_or("-".to_string(), |s| s.1.replace(' ', "_")))
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, proj: &Project) -> Out {
        let mut out = Out::default();
        let Some(xi) = xdc_index(proj) else {
            ui.add_space(16.0);
            ui.label(RichText::new(format!("The project has no constraints file (.{}): add one (Pin Assignment writes it).", proj.pin_file())).color(p.dim));
            return out;
        };
        let mtime = similera_core::fsx::metadata(proj.dir.join("build").join("pnr.log")).and_then(|m| m.modified()).ok();
        if mtime != self.rep_time { self.rep_time = mtime; self.rep = mtime.map(|_| similera_core::report::load(&proj.dir)); }
        let rep = self.rep.as_ref();
        let doc = &proj.docs[xi];
        // the pin file of the Gowin boards holds no timing: the tools aim at the clock of the board
        if similera_core::board::is_cst(&doc.name) {
            ui.label(RichText::new(format!("Constraints file: {}", doc.name)).strong().color(p.text));
            ui.add_space(6.0);
            let t = timingcons::no_timing_text(&proj.part);
            ui.label(RichText::new(format!("{}{}", t[..1].to_uppercase(), &t[1..])).color(p.dim));
            ui.add_space(10.0);
            egui::ScrollArea::vertical().id_salt("timing_tab").show(ui, |ui| last_run(ui, p, rep, pll_name(&proj.part)));
            return out;
        }
        let ports: Vec<String> = proj.top_ports().into_iter().map(|x| x.name).collect();
        let items = timingcons::check(&doc.text, &ports);
        let defs = clockcfg::parse_clocks(&doc.text);
        let clocks: Vec<&timingcons::Item> = items.iter().filter(|i| i.clock.is_some()).collect();
        self.n_clocks = clocks.len();
        self.n_items = items.iter().filter(|i| i.status != Status::Other).count();
        self.n_not_applied = items.iter().filter(|i| !matches!(i.status, Status::Applied | Status::Other)).count();
        let status_col = |s: &Status| match s { Status::Applied => p.ok, Status::Partly(_) => p.warn, Status::NotApplied(_) => p.warn, Status::Error(_) => p.err, Status::Other => p.dim };
        egui::ScrollArea::vertical().id_salt("timing_tab").show(ui, |ui| {
            ui.label(RichText::new(format!("Constraints file: {}", doc.name)).strong().color(p.text));
            ui.add_space(6.0);
            // ---- clocks
            ui.label(RichText::new("CLOCKS").small().strong().color(p.dim));
            if clocks.is_empty() { ui.label(RichText::new("No create_clock line: nextpnr times every clock at its default of 100 MHz.").color(p.warn)); }
            egui::Grid::new("timing_clocks").num_columns(6).spacing(egui::vec2(12.0, 6.0)).show(ui, |ui| {
                for h in ["Line", "Clock", "Period (ns)", "MHz", "", "Status"] { ui.label(RichText::new(h).strong().color(p.text)); }
                ui.end_row();
                for it in &clocks {
                    let c = it.clock.as_ref().unwrap();
                    let l0 = it.line - 1;
                    let r = ui.link(format!("{}", it.line));
                    crate::a11y::name(&r, &format!("{} line {}", doc.name, it.line), true);
                    if r.clicked() { out.jump = Some((doc.name.clone(), it.line)); }
                    ui.label(RichText::new(format!("{} {}", if c.on_net { "net" } else { "port" }, c.target)).monospace().color(p.text));
                    let editable = defs.iter().any(|d| d.line == l0);
                    let buf = self.edits.entry(l0).or_insert_with(|| clockcfg::fmt_num(c.period_ns));
                    let te = ui.add_enabled(editable, egui::TextEdit::singleline(buf).desired_width(70.0));
                    crate::a11y::name(&te, &format!("Period of {}", c.target), true);
                    ui.label(RichText::new(format!("{:.2}", c.mhz())).monospace().color(p.dim));
                    let b = ui.add_enabled(editable, egui::Button::new("Apply"));
                    crate::a11y::name(&b, &format!("Apply period of {}", c.target), true);
                    if b.clicked() {
                        match clockcfg::parse_input(buf, clockcfg::Unit::Ns).and_then(|ns| clockcfg::set_period_at(&doc.text, l0, ns)) {
                            Ok(t) if t != doc.text => { out.new_text = Some((xi, t)); self.status = Some((false, format!("{}: period of {} set to {} ns and saved", doc.name, c.target, buf.trim()))); }
                            Ok(_) => self.status = Some((false, "already set: nothing to change".into())),
                            Err(e) => self.status = Some((true, e.id_text().1)),
                        }
                    }
                    ui.label(RichText::new(it.status.label()).color(status_col(&it.status)));
                    ui.end_row();
                }
            });
            // add a clock for an input port without one
            let have: Vec<String> = clocks.iter().filter_map(|i| i.clock.as_ref().map(|c| c.target.clone())).collect();
            let free: Vec<String> = proj.top_ports().into_iter().filter(|x| x.input && x.width == 1 && !have.contains(&x.name)).map(|x| x.name).collect();
            if !free.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Add clock").color(p.dim));
                    if self.add_port.is_empty() || !free.contains(&self.add_port) { self.add_port = free.iter().find(|n| n.to_lowercase().contains("clk") || n.to_lowercase().contains("clock")).cloned().unwrap_or_else(|| free[0].clone()); }
                    egui::ComboBox::from_id_salt("timing_add_port").selected_text(self.add_port.clone()).show_ui(ui, |ui| { for f in &free { ui.selectable_value(&mut self.add_port, f.clone(), f); } });
                    if self.add_ns.is_empty() { self.add_ns = "10.0".into(); }
                    let te = ui.add(egui::TextEdit::singleline(&mut self.add_ns).desired_width(70.0));
                    crate::a11y::name(&te, "Period of the new clock", true);
                    ui.label(RichText::new("ns").color(p.dim));
                    let b = ui.button("Add");
                    crate::a11y::name(&b, "Add clock", true);
                    if b.clicked() {
                        match clockcfg::parse_input(&self.add_ns, clockcfg::Unit::Ns).and_then(|ns| clockcfg::add_clock(&doc.text, &self.add_port, ns)) {
                            Ok(t) => { out.new_text = Some((xi, t)); self.status = Some((false, format!("{}: create_clock for {} added and saved", doc.name, self.add_port))); }
                            Err(e) => self.status = Some((true, e.id_text().1)),
                        }
                    }
                });
            }
            if let Some((err, s)) = &self.status { ui.label(RichText::new(s).color(if *err { p.err } else { p.ok })); }
            ui.add_space(10.0);
            // ---- every timing command
            ui.label(RichText::new("TIMING COMMANDS AND WHAT THE OPEN-SOURCE FLOW DOES WITH THEM").small().strong().color(p.dim));
            let timing_items: Vec<&timingcons::Item> = items.iter().filter(|i| i.status != Status::Other).collect();
            if timing_items.is_empty() { ui.label(RichText::new("none").color(p.dim)); }
            egui::Grid::new("timing_items").num_columns(4).striped(true).spacing(egui::vec2(12.0, 4.0)).show(ui, |ui| {
                for h in ["Line", "Command", "Status", "Why"] { ui.label(RichText::new(h).strong().color(p.text)); }
                ui.end_row();
                for it in timing_items {
                    let r = ui.link(format!("{}", it.line));
                    crate::a11y::name(&r, &format!("{} line {} {}", doc.name, it.line, it.cmd), true);
                    if r.clicked() { out.jump = Some((doc.name.clone(), it.line)); }
                    ui.label(RichText::new(&it.cmd).monospace().color(p.text));
                    let st = ui.label(RichText::new(it.status.label()).color(status_col(&it.status)));
                    crate::a11y::name(&st, &format!("line {} {}", it.line, it.status.label()), true);
                    let why = match &it.status { Status::Partly(s) | Status::NotApplied(s) | Status::Error(s) => s.clone(), Status::Applied => "used as written".into(), Status::Other => String::new() };
                    ui.label(RichText::new(format!("{}{}", why, it.msg.map_or(String::new(), |m| format!("  ({m})")))).color(p.dim));
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            last_run(ui, p, rep, pll_name(&proj.part));
        });
        out
    }
}

/// What makes derived clocks in a part: Gowin parts have PLLs only.
fn pll_name(part: &str) -> &'static str { if part.to_ascii_uppercase().starts_with("GW") { "an rPLL" } else { "an MMCM/PLL" } }

/// The timing the last implementation rests on.
fn last_run(ui: &mut Ui, p: &Palette, rep: Option<&RunReport>, pll: &str) {
    ui.label(RichText::new("THE LAST IMPLEMENTATION").small().strong().color(p.dim));
    let derived = format!("  derived by {pll}");
    match rep.and_then(|r| r.timing.as_ref().map(|t| (r, t))) {
        None => { ui.label(RichText::new(format!("Run Implementation: the clocks made by {pll} and the paths between clocks appear here.")).color(p.dim)); }
        Some((r, t)) => {
            for c in &r.clocks {
                let tag = if t.derived.iter().any(|d| d.0 == c.clock) { derived.as_str() } else if t.default_clocks.contains(&c.clock) { "  no create_clock: default 100 MHz" } else { "" };
                ui.label(RichText::new(format!("{}: {:.2} MHz achieved, {:.2} MHz target, {}{tag}", c.clock, c.achieved_mhz, c.target_mhz, if c.pass { "met" } else { "NOT met" })).monospace().color(if c.pass { p.text } else { p.err }));
            }
            if !t.crossings.is_empty() {
                ui.label(RichText::new("Paths between clocks (worst per pair; a path between unrelated clocks needs a synchroniser, see lint LNT-011):").color(p.dim));
                for (a, b, ns) in &t.crossings { ui.label(RichText::new(format!("  {a} -> {b}: {ns:.3} ns")).monospace().color(p.text)); }
            }
        }
    }
    ui.add_space(8.0);
    for n in TIMING_LIMITS { ui.label(RichText::new(format!("Note: {n}")).small().color(p.dim)); }
}

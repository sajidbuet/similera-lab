// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// "Compare RTL vs netlist" (spec 43, GS-14 b2): the window side of the post-synthesis functional simulation. The core (`similera_core::simnet`, GS-14 b1)
// runs the testbench on the RTL, writes the mapped netlist with Yosys, runs the same testbench on the netlist and compares both VCD files at the clock
// edges. This file runs that on a worker thread (with progress lines and a cancel flag), turns the two VCD files into a read-only waveform with two
// rows per compared signal (`name (RTL)`, `name (netlist)`), puts a marker at every clock edge where they differ, lists the differences (a click
// moves cursor A there and scrolls to it), and keeps the note N-1 on screen. The note also goes into exports (see `Wave::export_scene`).
// It never shows a delay: the netlist runs without delays, and the note says that real delays belong to the vendor's timing model.
#[cfg(test)] use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx (used by the tests)
use crate::theme::Palette;
use crate::vcd::{self, Vcd};
use crate::wave::Wave;
use eframe::egui::{self, Margin, RichText, Ui};
use similera_core::bundle::Tools;
use similera_core::flow::Sev as Level;
use similera_core::messages::Msg;
use similera_core::project::Project;
use similera_core::simnet::{self, Mismatch, Opts, SimnetResult};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use web_time::Instant;

pub const TITLE: &str = "Compare RTL vs netlist";
/// The project key of the size limit of the netlist VCD (a project key, MiB; default 200, spec DEC-28).
pub const CAP_KEY: &str = "netlist_vcd_cap_mb";

/// What a finished run leaves for the Messages panel and the toasts.
/// `show`: the compare view has traces (the tab should be shown).
pub struct Finished { pub msgs: Vec<Msg>, pub level: Level, pub toast: String, pub show: bool }

/// The numbers and texts of the last run.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub tb: String, pub dut: String,
    pub rtl_result: Option<String>, pub net_result: Option<String>,
    pub line: String, pub skipped: Option<String>, pub x_counts: (usize, usize),
    pub signals: Vec<String>, pub samples: usize, pub n_mismatches: usize, pub mismatches: Vec<Mismatch>,
    pub edges_differ: Option<(usize, usize)>, pub absent: Vec<String>,
    pub times: Vec<(String, f32)>, pub vcd_bytes: (u64, u64), pub run_dir: Option<PathBuf>, pub exit: i32,
    /// the texts of the messages of the run (id and text): the reason when nothing was compared (SIM-001, SIM-003, SIM-004, a tool failure)
    pub notes: Vec<String>,
    pub ok: bool, pub compared: bool,
}

impl Summary {
    fn from(res: &SimnetResult) -> Summary {
        let mut s = Summary { tb: res.tb_module.clone(), dut: res.dut.clone(), rtl_result: res.rtl_result.clone(), net_result: res.net_result.clone(), times: res.times.clone(), vcd_bytes: res.vcd_bytes, run_dir: res.run_dir.clone(), exit: res.exit, ..Default::default() };
        s.notes = res.msgs.iter().filter(|m| m.id.starts_with("SIM-") || m.sev >= similera_core::messages::Sev::Important).map(|m| format!("{}: {}", m.id, m.text)).collect();
        if let Some(c) = &res.compare {
            s.compared = c.absent.is_empty();
            s.line = c.summary_line(); s.skipped = c.skipped_note(); s.x_counts = (c.x_rtl, c.x_net);
            s.signals = c.signals.clone(); s.samples = c.samples; s.n_mismatches = c.n_mismatches; s.mismatches = c.mismatches.clone();
            s.edges_differ = c.edges_differ; s.absent = c.absent.iter().map(|(n, w)| format!("{n} ({w})")).collect();
            s.ok = c.ok() && res.exit == 0;
        }
        s
    }
}

enum Ev { Log(String), Done(Box<Result<(SimnetResult, Option<(Vcd, Vcd)>), String>>) }

struct Job { rx: Receiver<Ev>, cancel: Arc<AtomicBool>, started: Instant }

/// What the tab asks the shell to do.
#[derive(Default)]
pub struct Out { pub run: bool, pub stop: bool, /// requests of the waveform inside the view (exports, a signal shown in the schematic)
    pub reqs: Vec<crate::wave::Req> }

pub struct NetCmp {
    /// the read-only waveform of the compared signals
    pub wave: Wave,
    job: Option<Job>,
    pub log: Vec<String>,
    pub result: Option<Summary>,
    sel: Option<usize>,
}

impl Default for NetCmp { fn default() -> Self { NetCmp::new() } }

fn read_vcd(p: &Path) -> Result<Vcd, String> {
    let b = similera_core::fsx::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
    vcd::parse(&String::from_utf8_lossy(&b)).map_err(|e| format!("{}: {e}", p.display()))
}

/// The options of a run from the project: the size limit of the netlist VCD (project key `netlist_vcd_cap_mb`, MiB).
pub fn opts_for(proj: &Project) -> Opts {
    let mut o = Opts::default();
    if let Some(mb) = proj.get(CAP_KEY).and_then(|v| v.trim().parse::<u64>().ok()).filter(|m| *m > 0) { o.vcd_cap = mb * 1024 * 1024; }
    o
}

/// The size limit in MiB as the project says it (the default when the key is missing or not a number). Tests only since U-4a (Settings > Project
/// reads the key through `ui_projset`).
#[cfg(test)]
pub fn cap_mib(proj: &Project) -> u64 { opts_for(proj).vcd_cap / (1024 * 1024) }

impl NetCmp {
    pub fn new() -> NetCmp { NetCmp { wave: Wave::new(TITLE, false), job: None, log: vec![], result: None, sel: None } }

    pub fn running(&self) -> bool { self.job.is_some() }

    pub fn cancel(&self) { if let Some(j) = &self.job { j.cancel.store(true, Ordering::Relaxed); } }

    /// Starts a run on a worker thread: the testbench on the RTL, the mapped netlist, the testbench on the netlist, the compare, then the two VCD files are
    /// read for the view (also on the worker: a netlist VCD is about nine times the size of the RTL one).
    pub fn start(&mut self, ctx: &egui::Context, dir: PathBuf, tools: Tools, opts: Opts) { self.spawn(ctx, dir, tools, opts, None); }

    /// For checks only: runs once to get the mapped netlist, flips the INIT of the LUT cell `cell` in a copy outside the project folder and runs again
    /// with that netlist, so that the compare has something to find (the acceptance of spec 5.2 uses `_087_`).
    pub fn start_mutated(&mut self, ctx: &egui::Context, dir: PathBuf, tools: Tools, opts: Opts, cell: String) { self.spawn(ctx, dir, tools, opts, Some(cell)); }

    fn spawn(&mut self, ctx: &egui::Context, dir: PathBuf, tools: Tools, opts: Opts, mutate: Option<String>) {
        if self.job.is_some() { return; }
        // SIMILERA Web (EW-4): Yosys and the desktop simulator are not in a browser; the log says why (the shell's action gives WEB-001)
        if crate::web::WEB { self.log = vec![crate::web::text(crate::web::Need::SimNet)]; return; }
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        let ctx2 = ctx.clone();
        self.log.clear();
        self.sel = None;
        similera_core::task::spawn(move || {
            let txl = tx.clone();
            let ctxl = ctx2.clone();
            let mut log = move |l: &str| { let _ = txl.send(Ev::Log(l.to_string())); ctxl.request_repaint(); };
            let mut r = simnet::run(&dir, &tools, &opts, Some(&c2), &mut log);
            if let (Some(cell), Ok(first)) = (&mutate, &r) {
                // the second run uses the flipped netlist; its files are kept outside the project folder (every .v of the folder is a design source)
                let flipped = similera_core::fsx::read_to_string(&first.mapped).ok().and_then(|src| simnet::invert_lut_init(&src, cell));
                match flipped {
                    Some(text) => {
                        let aux = similera_core::plat::temp_dir().join(format!("similera-netcmp-mut-{}", similera_core::plat::pid()));
                        let _ = similera_core::fsx::create_dir_all(&aux);
                        let mp = aux.join("mapped_mut.v");
                        if similera_core::fsx::write(&mp, text).is_ok() {
                            log(&format!("the INIT of LUT cell {cell} is flipped in a copy of the netlist; running again with it"));
                            let o2 = Opts { mapped_override: Some(mp), record: false, ..opts.clone() };
                            r = simnet::run(&dir, &tools, &o2, Some(&c2), &mut log);
                        }
                    }
                    None => log(&format!("no LUT cell {cell} in the netlist: nothing flipped")),
                }
            }
            let r = r.map(|res| {
                let vcds = match &res.compare { Some(c) if c.absent.is_empty() => read_vcd(&res.rtl_vcd).and_then(|a| read_vcd(&res.net_vcd).map(|b| (a, b))).ok(), _ => None };
                (res, vcds)
            });
            let _ = tx.send(Ev::Done(Box::new(r)));
            ctx2.request_repaint();
        });
        self.job = Some(Job { rx, cancel, started: Instant::now() });
    }

    /// Takes what the worker produced since the last frame; a finished run is returned once.
    pub fn poll(&mut self) -> Option<Finished> {
        let mut done: Option<Result<(SimnetResult, Option<(Vcd, Vcd)>), String>> = None;
        if let Some(j) = &self.job { while let Ok(e) = j.rx.try_recv() { match e { Ev::Log(l) => self.log.push(l), Ev::Done(r) => done = Some(*r) } } }
        let r = done?;
        let cancelled = self.job.as_ref().map_or(false, |j| j.cancel.load(Ordering::Relaxed));
        self.job = None;
        match r {
            Err(e) => {
                self.result = Some(Summary { notes: vec![e.clone()], exit: 1, ..Default::default() });
                Some(Finished { msgs: vec![], level: Level::Error, toast: if cancelled { "Simulate mapped netlist: stopped".into() } else { format!("Simulate mapped netlist: {e}") }, show: false })
            }
            Ok((res, vcds)) => {
                let s = Summary::from(&res);
                let mut show = false;
                if let (Some(c), Some((rtl, net))) = (&res.compare, &vcds) { let m = self.wave.load_compare(rtl, net, c); self.log.push(m); show = !self.wave.sigs.is_empty(); }
                let (level, toast) = if cancelled { (Level::Warning, "Simulate mapped netlist: stopped".to_string()) }
                    else if s.ok { (Level::Info, format!("RTL and mapped netlist agree: {} samples, {} signals, no difference", s.samples, s.signals.len())) }
                    else if s.compared { (Level::Warning, format!("RTL and mapped netlist differ: {} difference(s), the first on {}", s.n_mismatches, s.mismatches.first().map_or("?".to_string(), |m| format!("{} at {} ps", m.signal, simnet::grp(m.t_ps))))) }
                    else { (Level::Warning, s.notes.first().cloned().unwrap_or_else(|| "Simulate mapped netlist: nothing was compared".to_string())) };
                let msgs = res.msgs.clone();
                self.result = Some(s);
                Some(Finished { msgs, level, toast, show })
            }
        }
    }

    /// One line for the test state dump.
    pub fn state_line(&self) -> String {
        match &self.result {
            None => format!("net[run={} none]", self.running()),
            Some(s) => format!("net[run={} samples={} signals={} mism={} first={} marks={} rows={} note={} ok={} compared={} exit={} a={} sel={}]", self.running(), s.samples, s.signals.len(), s.n_mismatches,
                s.mismatches.first().map_or("-".to_string(), |m| format!("{}@{}", m.signal, m.t_ps)), self.wave.marks.len(), self.wave.sigs.len(), self.wave.note.is_some(), s.ok, s.compared, s.exit,
                self.wave.cur_a.map_or("-".to_string(), |a| format!("{a:.3}")), self.wave.sel_row.and_then(|r| self.wave.rows().get(r).copied()).map_or("-".to_string(), |r| match r { crate::wave::RowRef::Sig(i) | crate::wave::RowRef::Bit(i, _) => self.wave.sigs[i].name.replace(' ', "_"), _ => "-".to_string() })),
        }
    }

    /// The tab: a strip with the action and the summary, the list of differences (or the reason nothing was compared) at the bottom, the waveform in between.
    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, can_run: bool) -> Out {
        let mut out = Out::default();
        let running = self.running();
        egui::Panel::top("netcmp_top").exact_size(36.0).frame(egui::Frame::new().fill(p.raised).inner_margin(Margin::symmetric(8, 5))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(TITLE).strong().color(p.text));
                ui.add_space(8.0);
                if running {
                    ui.spinner();
                    let step = self.log.last().cloned().unwrap_or_default();
                    ui.label(RichText::new(format!("{:.0} s  {}", self.job.as_ref().map_or(0.0, |j| j.started.elapsed().as_secs_f32()), step)).color(p.dim));
                    if ui.button("Stop").on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Stop the simulation").clicked() { out.stop = true; }
                } else {
                    let b = egui::Button::new(RichText::new("Simulate mapped netlist").color(egui::Color32::WHITE).strong()).fill(p.accent).min_size(egui::vec2(180.0, 24.0));
                    if ui.add_enabled(can_run, b).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Run the testbench on the RTL and on the mapped netlist (Yosys) and compare both at the clock edges").clicked() { out.run = true; }
                    if let Some(s) = &self.result {
                        ui.add_space(8.0);
                        if s.compared {
                            let col = if s.ok { p.ok } else { p.err };
                            ui.label(RichText::new(if s.ok { format!("no difference: {} samples, {} signals", s.samples, s.signals.len()) } else { format!("{} difference(s) in {} samples, {} signals", s.n_mismatches, s.samples, s.signals.len()) }).strong().color(col));
                        } else { ui.label(RichText::new("not compared").strong().color(p.warn)); }
                    }
                }
            });
        });
        let has_view = !self.wave.sigs.is_empty();
        egui::Panel::bottom("netcmp_bottom").resizable(true).default_size(if has_view { 120.0 } else { 110.0 }).size_range(56.0..=360.0).frame(egui::Frame::new().fill(p.panel).inner_margin(Margin::symmetric(10, 6))).show(ui, |ui| {
            // rule N-1: permanent, no setting hides it
            ui.label(RichText::new(simnet::NOTE_N1).italics().color(p.dim));
            ui.add_space(2.0);
            match self.result.clone() {
                None => { ui.label(RichText::new("Nothing to compare yet: press Simulate mapped netlist. It needs a testbench that uses only the ports of the design (a file named <top>_ports.sv is picked first).").color(p.dim)); }
                Some(s) => self.list(ui, p, &s),
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            if has_view { out.reqs = self.wave.ui(ui, p); }
            else { ui.add_space(24.0); ui.vertical_centered(|ui| { ui.label(RichText::new("No traces to show").size(16.0).color(p.dim)); ui.label(RichText::new("Run Simulate mapped netlist: the two traces of every compared signal appear here.").color(p.dim)); }); }
        });
        out
    }

    fn list(&mut self, ui: &mut Ui, p: &Palette, s: &Summary) {
        if !s.compared {
            if s.notes.is_empty() { ui.label(RichText::new("Nothing was compared.").color(p.warn)); }
            for n in &s.notes { ui.add(egui::Label::new(RichText::new(n).color(p.warn)).wrap()); }
            if !s.absent.is_empty() { ui.label(RichText::new(format!("missing from a VCD file: {}", s.absent.join(", "))).color(p.warn)); }
            return;
        }
        let mut head = vec![s.line.clone()];
        if let Some(n) = &s.skipped { head.push(n.clone()); }
        head.push(format!("x/z samples: RTL {}, netlist {}", s.x_counts.0, s.x_counts.1));
        if let Some((r, n)) = s.edges_differ { head.push(format!("rising clock edges: RTL {r}, netlist {n}")); }
        if let Some((a, b)) = s.rtl_result.as_ref().zip(s.net_result.as_ref()) { head.push(format!("testbench: RTL {a}; netlist {b}")); }
        ui.add(egui::Label::new(RichText::new(head.join("   |   ")).size(12.5).color(p.text)).wrap());
        if s.mismatches.is_empty() { ui.label(RichText::new("The compared signals are equal at every sampled clock edge.").color(p.ok)); return; }
        ui.label(RichText::new(format!("Differences ({} in all, the first {} listed): click one to move cursor A to that clock edge", s.n_mismatches, s.mismatches.len())).size(12.0).color(p.dim));
        egui::ScrollArea::vertical().id_salt("netcmp_list").auto_shrink([false, false]).show(ui, |ui| {
            for (i, m) in s.mismatches.iter().enumerate() {
                let t = (m.t_ps + 1) as f32 / 1000.0;
                let text = format!("{:>12}   {:<14} RTL {:<12} netlist {}", crate::wave::fmt_time(t), m.signal, m.rtl, m.net);
                let r = ui.selectable_label(self.sel == Some(i), RichText::new(text).monospace().color(p.text)).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Move cursor A to this clock edge and scroll to it");
                if r.clicked() {
                    self.sel = Some(i);
                    self.wave.cur_a = Some(t);
                    self.wave.select_signal(&format!("{}{}", m.signal, crate::wave::SUFFIX_NET));
                    self.wave.scroll_to(t);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vcd_of(rows: &[(&str, u32, &[(u64, &str)])], end: u64) -> Vcd {
        let mut t = String::from("$timescale 1ps $end\n$scope module tb $end\n");
        let ids = ["!", "\"", "#", "$", "%"];
        for (i, (n, w, _)) in rows.iter().enumerate() { t.push_str(&format!("$var wire {} {} {} $end\n", w, ids[i], n)); }
        t.push_str("$upscope $end\n$enddefinitions $end\n");
        let mut all: Vec<(u64, usize, &str)> = vec![];
        for (i, (_, _, ch)) in rows.iter().enumerate() { for (tm, v) in ch.iter() { all.push((*tm, i, v)); } }
        all.sort_by_key(|x| x.0);
        let mut last = u64::MAX;
        for (tm, i, v) in all {
            if tm != last { t.push_str(&format!("#{tm}\n")); last = tm; }
            let w = rows[i].1;
            if w == 1 { t.push_str(&format!("{}{}\n", v, ids[i])); } else { t.push_str(&format!("b{} {}\n", v, ids[i])); }
        }
        t.push_str(&format!("#{end}\n"));
        vcd::parse(&t).expect("a test VCD parses")
    }

    fn pair() -> (Vcd, Vcd) {
        // a clock with a 10 ns period (rising edges at 10, 20, 30, 40 ns), one 1-bit signal `q` and one bus `pc`
        let clk: Vec<(u64, &str)> = vec![(0, "0"), (5_000, "1"), (10_000, "0"), (15_000, "1"), (20_000, "0"), (25_000, "1"), (30_000, "0"), (35_000, "1"), (40_000, "0")];
        let rtl = vcd_of(&[("clk", 1, &clk), ("q", 1, &[(0, "0"), (12_000, "1")]), ("pc", 4, &[(0, "0000"), (22_000, "0001")])], 45_000);
        // the netlist is late on `pc`: it changes only at 32 ns, so the edge at 25 ns differs
        let net = vcd_of(&[("clk", 1, &clk), ("q", 1, &[(0, "0"), (12_000, "1")]), ("pc", 4, &[(0, "0000"), (32_000, "0001")])], 45_000);
        (rtl, net)
    }

    #[test]
    fn the_compare_view_has_two_rows_per_signal_a_marker_at_the_first_difference_and_the_note() {
        let (rtl, net) = pair();
        let c = simnet::compare_vcds(&rtl, &net, &simnet::CompareOpts { clock: "clk".into(), signals: vec!["q".into(), "pc".into()], skip_edges: 0 });
        assert!(!c.ok() && c.n_mismatches >= 1, "{c:?}");
        let mut w = Wave::new(TITLE, false);
        let line = w.load_compare(&rtl, &net, &c);
        assert!(line.contains("2 signals"), "{line}");
        let names: Vec<&str> = w.sigs.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["q (RTL)", "q (netlist)", "pc (RTL)", "pc (netlist)"]);
        let first = c.first().unwrap();
        assert_eq!(first.signal, "pc");
        assert_eq!(w.marks.first().map(|m| m.t_ns), Some((first.t_ps + 1) as f32 / 1000.0));
        assert!(w.marks[0].text.contains("pc: RTL") && w.marks[0].text.contains("netlist"), "{:?}", w.marks[0]);
        assert_eq!(w.note.as_deref(), Some(simnet::NOTE_N1));
    }

    #[test]
    fn equal_traces_have_no_marker_but_keep_the_note() {
        let (rtl, _) = pair();
        let c = simnet::compare_vcds(&rtl, &rtl, &simnet::CompareOpts { clock: "clk".into(), signals: vec!["q".into(), "pc".into()], skip_edges: 0 });
        assert!(c.ok(), "{c:?}");
        let mut w = Wave::new(TITLE, false);
        w.load_compare(&rtl, &rtl, &c);
        assert!(w.marks.is_empty() && w.note.is_some());
    }

    #[test]
    fn the_export_of_a_compare_view_has_the_marker_and_a_footer_band_with_the_exact_note() {
        let (rtl, net) = pair();
        let c = simnet::compare_vcds(&rtl, &net, &simnet::CompareOpts { clock: "clk".into(), signals: vec!["q".into(), "pc".into()], skip_edges: 0 });
        let mut w = Wave::new(TITLE, false);
        w.load_compare(&rtl, &net, &c);
        let p = crate::theme::palette(true);
        let o = crate::export::ExportOpts { names: true, whole: true, light: false, scale: 1 };
        let sc = w.export_scene(&o, &p);
        let plain = { let mut w2 = Wave::new(TITLE, false); w2.load_compare(&rtl, &net, &c); w2.note = None; w2.export_scene(&o, &p) };
        assert!((sc.h - plain.h - crate::wave::FOOTER_H).abs() < 0.01, "the band is {} high", crate::wave::FOOTER_H);
        let svg = crate::export::to_svg(&sc);
        assert!(svg.contains(&crate::export::xml_escape(simnet::NOTE_N1)), "the SVG has the exact note as a <text> element");
        assert!(sc.w >= 16.0 + simnet::NOTE_N1.chars().count() as f32 * 6.0 - 0.01, "the picture is wide enough for the note");
        // the picture of the view without the note has no such text
        assert!(!crate::export::to_svg(&plain).contains("Real delays belong"));
        // the marker of the difference is in the picture: a dashed line in the colour of an error (plain has none because it keeps the marks too: compare counts of dashed lines)
        let dashed = |s: &crate::export::Scene| s.items.iter().filter(|i| matches!(&i.prim, crate::export::Prim::Line { dash: Some((a, _)), .. } if (*a - 5.0).abs() < 0.01)).count();
        assert!(dashed(&sc) >= 1, "a dashed marker line");
    }

    #[test]
    fn the_error_colour_of_every_theme_is_visible_on_the_waveform_background() {
        for t in crate::theme::all_themes() {
            let p = crate::theme::palette_by_id(t.id);
            let c = crate::theme::contrast(p.err, p.wave.bg);
            assert!(c >= 3.0, "{}: the marker colour has contrast {c:.2} on the waveform background", t.name);
        }
    }

    #[test]
    fn the_cap_comes_from_the_project_key() {
        let mut proj = Project { name: "x".into(), dir: std::env::temp_dir(), part: "xc7a100tcsg324-1".into(), top: String::new(), format: 0, extra: vec![], docs: vec![] };
        assert_eq!(cap_mib(&proj), 200);
        proj.set(CAP_KEY, "64");
        assert_eq!(cap_mib(&proj), 64);
        assert_eq!(opts_for(&proj).vcd_cap, 64 * 1024 * 1024);
        proj.set(CAP_KEY, "not a number");
        assert_eq!(cap_mib(&proj), 200, "a bad value falls back to the default");
    }

    /// Spec 5.2 acceptance (6): the footer band of a PNG export at 1x, 2x and 4x is not empty (its mean colour differs from the plot background).
    #[test]
    fn the_footer_band_of_the_png_export_is_not_empty_at_1x_2x_and_4x() {
        let (rtl, net) = pair();
        let c = simnet::compare_vcds(&rtl, &net, &simnet::CompareOpts { clock: "clk".into(), signals: vec!["q".into(), "pc".into()], skip_edges: 0 });
        let mut w = Wave::new(TITLE, false);
        w.load_compare(&rtl, &net, &c);
        let p = crate::theme::palette(false);
        let o = crate::export::ExportOpts { names: true, whole: true, light: true, scale: 1 };
        let sc = w.export_scene(&o, &p);
        let fonts = crate::export::builtin_fonts();
        for scale in [1.0f32, 2.0, 4.0] {
            let (pw, ph, rgba) = crate::export::rasterize(&sc, scale, &fonts).expect("rasterises");
            let band_h = (crate::wave::FOOTER_H * scale) as u32;
            assert!(ph > band_h && pw > 0);
            // the rows of the band, without its top border line
            let (mut sum, mut n) = ([0f64; 3], 0f64);
            for y in (ph - band_h + (2.0 * scale) as u32)..ph { for x in 0..pw { let i = ((y * pw + x) * 4) as usize; for k in 0..3 { sum[k] += rgba[i + k] as f64; } n += 1.0; } }
            let mean = [sum[0] / n, sum[1] / n, sum[2] / n];
            let bg = sc.bg;
            let dist: f64 = (0..3).map(|k| (mean[k] - bg[k] as f64).abs()).sum();
            assert!(dist > 0.5, "scale {scale}: the footer band has the mean colour of the background ({mean:?} against {bg:?}): the note text is missing");
        }
    }

    /// The window side of GS-14 b2 with the real tools on the MINI-CPU fixture: a run through the worker thread gives two rows per output port, no marker, the note and the
    /// message-free summary `no difference`; a run with the INIT of LUT cell `_087_` flipped puts a marker on the first differing clock edge (`pc` at 44,999 ps, spec 5.2).
    /// Needs SIMILERA_BUNDLE (it prints `skipped` and passes without).
    #[test]
    fn mini_cpu_through_the_worker_thread_matches_and_a_flipped_lut_is_marked() {
        let Some(b) = std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").fs_exists()) else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
        let tools = Tools::from_bundle(Path::new(&b));
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("core").join("tests").join("fixtures").join("mini-cpu");
        let d = std::env::temp_dir().join(format!("similera-netcmp-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        similera_core::fsx::create_dir_all(&d).unwrap();
        for e in similera_core::fsx::read_dir(&src).unwrap() { let e = e.unwrap(); if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), d.join(e.file_name())).unwrap(); } }
        let ctx = egui::Context::default();
        let wait = |n: &mut NetCmp| -> Finished {
            let t0 = Instant::now();
            loop { if let Some(f) = n.poll() { return f; } assert!(t0.elapsed().as_secs() < 180, "the run did not finish"); std::thread::sleep(std::time::Duration::from_millis(50)); }
        };
        // 1. as it is
        let mut n = NetCmp::new();
        n.start(&ctx, d.clone(), tools.clone(), Opts::default());
        assert!(n.running());
        let f = wait(&mut n);
        let s = n.result.clone().unwrap();
        eprintln!("{} | {}", n.state_line(), f.toast);
        assert!(s.ok && s.compared && s.n_mismatches == 0 && s.samples > 400, "{s:?}");
        assert_eq!(s.signals.len() * 2, n.wave.sigs.len(), "two rows per compared signal");
        assert!(n.wave.marks.is_empty() && n.wave.note.as_deref() == Some(simnet::NOTE_N1) && f.show);
        assert!(f.toast.starts_with("RTL and mapped netlist agree"), "{}", f.toast);
        assert!(s.rtl_result.as_deref().unwrap_or("").contains("PASS (30 checks)"));
        // 2. a flipped LUT
        let mut m = NetCmp::new();
        m.start_mutated(&ctx, d.clone(), tools.clone(), Opts::default(), "_087_".to_string());
        let f2 = wait(&mut m);
        let s2 = m.result.clone().unwrap();
        eprintln!("{} | {}", m.state_line(), f2.toast);
        assert!(!s2.ok && s2.compared && s2.n_mismatches > 0, "{s2:?}");
        let first = s2.mismatches.first().unwrap();
        assert_eq!((first.signal.as_str(), first.t_ps), ("pc", 44_999), "the probe's first mismatch");
        assert_eq!(m.wave.marks.first().map(|k| k.t_ns), Some(45.0), "the marker is on the clock edge one picosecond after the sample");
        assert!(m.wave.marks[0].text.starts_with("pc: RTL"), "{:?}", m.wave.marks[0]);
        assert!(f2.toast.contains("differ") && f2.toast.contains("pc at 44"), "{}", f2.toast);
        assert!(f2.msgs.iter().any(|x| x.id == "SIM-002"), "the Messages panel gets SIM-002: {:?}", f2.msgs.iter().map(|x| x.id.clone()).collect::<Vec<_>>());
        // 3. the testbench that reaches into the design by hierarchical name is refused before any tool runs: SIM-001, nothing compared, no traces in the view
        let mut h = NetCmp::new();
        h.start(&ctx, d.clone(), tools.clone(), Opts { tb: Some(d.join("tb_mini_cpu.sv")), ..Opts::default() });
        let f3 = wait(&mut h);
        let s3 = h.result.clone().unwrap();
        eprintln!("{} | {}", h.state_line(), f3.toast);
        assert!(!s3.compared && !s3.ok && !f3.show && h.wave.sigs.is_empty() && h.wave.marks.is_empty(), "{s3:?}");
        assert!(f3.msgs.iter().any(|x| x.id == "SIM-001"), "{:?}", f3.msgs.iter().map(|x| x.id.clone()).collect::<Vec<_>>());
        assert!(s3.notes.iter().any(|n| n.starts_with("SIM-001") && n.contains("69")), "{:?}", s3.notes);
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn the_view_draws_headlessly_and_the_row_helpers_select_and_scroll() {
        let (rtl, net) = pair();
        let c = simnet::compare_vcds(&rtl, &net, &simnet::CompareOpts { clock: "clk".into(), signals: vec!["q".into(), "pc".into()], skip_edges: 0 });
        let mut n = NetCmp::new();
        n.wave.load_compare(&rtl, &net, &c);
        n.result = Some(Summary { compared: true, signals: c.signals.clone(), samples: c.samples, n_mismatches: c.n_mismatches, mismatches: c.mismatches.clone(), line: c.summary_line(), ..Default::default() });
        let ctx = egui::Context::default();
        let p = crate::theme::palette(true);
        for _ in 0..3 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1100.0, 760.0)));
            let _ = ctx.run_ui(input, |ui| { let o = n.ui(ui, &p, true); assert!(!o.run && !o.stop); });
        }
        assert!(n.wave.select_signal("pc (netlist)"));
        assert_eq!(n.wave.sel_row.map(|r| n.wave.rows()[r]), Some(crate::wave::RowRef::Sig(3)));
        assert!(!n.wave.select_signal("no such signal"));
        let line = n.state_line();
        assert!(line.contains("rows=4") && line.contains("note=true") && line.contains("compared=true"), "{line}");
    }
}

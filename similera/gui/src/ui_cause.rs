// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-01 (report 64 W7; probe and the author's answers in docs/research/measurements/v2-next/n01-probe.md): the Cause panel. A right-click on a
// signal of the Simulation view, "Why this value?", asks at cursor A why the signal has its value (similera_core::trace, one step). The panel
// shows the line that set it (a link; the editor shows the line), the conditions on the way there, and the right-hand-side signals with their
// values; "Why?" on one of them asks the next step (one step per click, author 2026-12-10). Back and Forward move between the steps asked so far.
// The netlist and the walk run on a thread; the netlist is made once per change of the design files (build/debug-<module>.json).
use crate::theme::Palette;
use eframe::egui::{self, RichText, Ui};
use similera_core::trace::{self, End, Step};
use similera_core::value4::{fmt_val, Radix, V4};
use similera_core::vcd::Vcd;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// What the trace needs from the project: (file name, text, is a design file) of every source.
pub type Docs = Vec<(String, String, bool)>;

#[derive(Default)]
pub struct State {
    hist: Vec<Step>,
    pos: usize,
    job: Option<Receiver<Result<Step, String>>>,
    /// a new step replaces the steps after the current one (true) or starts a new history (false: asked from the waveform)
    job_follow: bool,
    pub error: Option<String>,
    /// the VCD the steps were read from: a new simulation makes them stale
    vcd: Option<usize>,
}

/// What the panel asks the shell to do.
#[derive(Default)]
pub struct Out {
    /// open a file at a line (the editor shows the line)
    pub jump: Option<(String, usize)>,
    /// ask the next step: (VCD variable, time in ns)
    pub ask: Option<(usize, f64)>,
}

fn val(v: V4, w: usize) -> String {
    if w == 1 { return fmt_val(v, 1, Radix::Bin); }
    let w8 = w.min(64) as u8;
    if v.is_known() { format!("{w}'h{}  ({})", fmt_val(v, w8, Radix::Hex), fmt_val(v, w8, Radix::Dec)) } else { format!("{w}'h{}", fmt_val(v, w8, Radix::Hex)) }
}

fn ns(t: f64) -> String { let s = format!("{t:.3}"); let s = s.trim_end_matches('0').trim_end_matches('.'); format!("{s} ns") }

impl State {
    pub fn running(&self) -> bool { self.job.is_some() }
    pub fn current(&self) -> Option<&Step> { self.hist.get(self.pos) }

    /// One line for the state file of the window checks.
    pub fn debug(&self) -> String {
        match self.current() {
            None => format!("cause[steps=0 running={}{}]", self.running(), if self.error.is_some() { " error=1" } else { "" }),
            Some(s) => {
                let end = match &s.end { End::Statement => "line", End::Testbench => "testbench", End::Constant => "constant", End::Undriven => "undriven", End::Unknown(_) => "unknown" };
                format!("cause[steps={} pos={} running={} path={} end={} at={}:{} inputs={} decisions={}]", self.hist.len(), self.pos + 1, self.running(), s.path, end, s.file, s.line, s.inputs.iter().map(|i| i.label.replace(' ', "")).collect::<Vec<_>>().join(";"), s.decisions.len())
            }
        }
    }

    /// Starts one step on a thread. `follow`: asked from the panel (the steps after the current one are dropped); else a new history.
    pub fn ask(&mut self, dir: PathBuf, tools: similera_core::bundle::Tools, vcd: Arc<Vcd>, var: usize, t_ns: f64, docs: Docs, follow: bool) {
        let (tx, rx) = channel();
        self.job = Some(rx);
        self.job_follow = follow;
        self.error = None;
        self.vcd = Some(Arc::as_ptr(&vcd) as usize);
        similera_core::task::spawn(move || { let _ = tx.send(compute(&dir, &tools, &vcd, var, t_ns, &docs)); });
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, vcd: Option<&Arc<Vcd>>) -> Out {
        let mut out = Out::default();
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(r) => {
                    self.job = None;
                    match r {
                        Ok(st) => {
                            if self.job_follow && !self.hist.is_empty() { self.hist.truncate(self.pos + 1); } else { self.hist.clear(); }
                            if st.end == End::Statement && st.line > 0 { out.jump = Some((st.file.clone(), st.line as usize)); }
                            self.hist.push(st);
                            self.pos = self.hist.len() - 1;
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Err(TryRecvError::Disconnected) => { self.job = None; self.error = Some("the trace stopped without a result".into()); }
                Err(TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        let stale = match (self.vcd, vcd) { (Some(a), Some(b)) => a != Arc::as_ptr(b) as usize, _ => false };
        ui.horizontal(|ui| {
            let back = ui.add_enabled(self.pos > 0 && !self.hist.is_empty(), egui::Button::new("< Back"));
            crate::a11y::name(&back, "Back", self.pos > 0);
            if back.clicked() { self.pos -= 1; if let Some(s) = self.current() { if s.line > 0 { out.jump = Some((s.file.clone(), s.line as usize)); } } }
            let fwd = ui.add_enabled(self.pos + 1 < self.hist.len(), egui::Button::new("Forward >"));
            crate::a11y::name(&fwd, "Forward", self.pos + 1 < self.hist.len());
            if fwd.clicked() { self.pos += 1; if let Some(s) = self.current() { if s.line > 0 { out.jump = Some((s.file.clone(), s.line as usize)); } } }
            if !self.hist.is_empty() { ui.label(RichText::new(format!("step {} of {}", self.pos + 1, self.hist.len())).color(p.dim)); }
            if self.running() { ui.spinner(); ui.label(RichText::new("tracing (the first time Yosys reads the design) ...").color(p.dim)); }
        });
        ui.separator();
        if let Some(e) = &self.error { ui.label(RichText::new(format!("The trace could not run: {e}")).color(p.err)); }
        if stale { ui.label(RichText::new("A new simulation ran since these steps: they describe the previous run. Ask again from the Simulation view.").color(p.warn)); }
        let Some(st) = self.hist.get(self.pos).cloned() else {
            ui.add_space(12.0);
            ui.label(RichText::new("Right-click a signal in the Simulation view and choose \"Why this value?\": this panel shows the line that gave the signal its value at cursor A, the conditions that led there, and the values it used. \"Why?\" next to a value goes one step further back.").color(p.dim));
            return out;
        };
        egui::ScrollArea::vertical().id_salt("cause_page").auto_shrink([false, false]).show(ui, |ui| { self.step_ui(ui, p, &st, &mut out); });
        out
    }

    fn step_ui(&mut self, ui: &mut Ui, p: &Palette, st: &Step, out: &mut Out) {
        let w = st.width as usize;
        ui.label(RichText::new(format!("Why is {} = {} at {}?", st.path, val(st.value, w), ns(st.t_ns))).strong().color(p.text));
        match st.changed_ns {
            Some(c) if (c - st.t_ns).abs() > 1e-9 => { ui.label(RichText::new(format!("It got this value at {} and kept it.", ns(c))).color(p.dim)); }
            Some(_) => {}
            None => { ui.label(RichText::new("It has not been given a value yet at that time.").color(p.dim)); }
        }
        if let Some((f, l)) = &st.register {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("A register, written in the clocked block at").color(p.dim));
                let lk = ui.link(format!("{f}:{l}"));
                crate::a11y::name(&lk, &format!("register block {f} line {l}"), true);
                if lk.clicked() { out.jump = Some((f.clone(), *l as usize)); }
                ui.label(RichText::new(format!(": the values below are the ones just before the clock edge, at {}.", ns(st.read_ns))).color(p.dim));
            });
        }
        if !st.decisions.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("CONDITIONS ON THE WAY").small().strong().color(p.dim));
            egui::Grid::new("cause_dec").num_columns(3).spacing(egui::vec2(10.0, 3.0)).show(ui, |ui| {
                for d in &st.decisions {
                    let lk = ui.link(format!("{}:{}", d.file, d.line));
                    crate::a11y::name(&lk, &format!("condition {} line {}", d.file, d.line), true);
                    if lk.clicked() { out.jump = Some((d.file.clone(), d.line as usize)); }
                    ui.label(RichText::new(&d.text).monospace().color(p.text));
                    ui.label(RichText::new(format!("-> {}", d.outcome)).color(if d.outcome.starts_with("false") { p.dim } else { p.ok }));
                    ui.end_row();
                }
            });
        }
        ui.add_space(6.0);
        match &st.end {
            End::Statement => {
                ui.label(RichText::new("SET BY").small().strong().color(p.dim));
                ui.horizontal_wrapped(|ui| {
                    let lk = ui.link(format!("{}:{}", st.file, st.line));
                    crate::a11y::name(&lk, &format!("set by {} line {}", st.file, st.line), true);
                    if lk.clicked() { out.jump = Some((st.file.clone(), st.line as usize)); }
                    ui.label(RichText::new(&st.text).monospace().strong().color(p.text));
                });
            }
            End::Testbench => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Set by the testbench.").strong().color(p.text));
                    if !st.file.is_empty() {
                        let lk = ui.link(format!("open {}", st.file));
                        crate::a11y::name(&lk, &format!("open testbench {}", st.file), true);
                        if lk.clicked() { out.jump = Some((st.file.clone(), 1)); }
                    }
                });
            }
            End::Constant => { ui.label(RichText::new("A constant: no statement changes it.").color(p.text)); }
            End::Undriven => { ui.label(RichText::new("Nothing in the design drives it.").color(p.warn)); }
            End::Unknown(why) => { ui.label(RichText::new(format!("The trace cannot go further: {why}.")).color(p.warn)); }
        }
        if !st.inputs.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("VALUES IT USED (at {})", ns(st.read_ns))).small().strong().color(p.dim));
            egui::Grid::new("cause_in").num_columns(3).spacing(egui::vec2(12.0, 3.0)).show(ui, |ui| {
                for i in &st.inputs {
                    ui.label(RichText::new(&i.label).monospace().color(p.text));
                    ui.label(RichText::new(val(i.value, i.width)).monospace().color(p.text));
                    match i.var {
                        Some(v) => {
                            let b = ui.add_enabled(!self.running(), egui::Button::new("Why?"));
                            crate::a11y::name(&b, &format!("Why {}", i.label), !self.running());
                            if b.clicked() { out.ask = Some((v, st.read_ns)); }
                        }
                        None => { ui.label(RichText::new("-").color(p.dim)); }
                    }
                    ui.end_row();
                }
            });
        }
        for n in &st.notes { ui.label(RichText::new(n).small().color(p.dim)); }
    }
}

/// One step on the worker thread: the design module the testbench instantiates, its debug netlist (cached on disk), the walk.
fn compute(dir: &std::path::Path, tools: &similera_core::bundle::Tools, vcd: &Vcd, var: usize, t_ns: f64, docs: &Docs) -> Result<Step, String> {
    if var >= vcd.vars.len() { return Err("no such signal in the waveform".into()); }
    let designs: Vec<(String, String)> = docs.iter().filter(|d| d.2).map(|d| (d.0.clone(), d.1.clone())).collect();
    if designs.is_empty() { return Err("the project has no design file".into()); }
    let all: Vec<&str> = docs.iter().map(|d| d.1.as_str()).collect();
    let tb = vcd.vars.first().map(|v| v.scope.split('.').next().unwrap_or("").to_string()).unwrap_or_default();
    let tb_doc = docs.iter().find(|d| similera_core::project::module_names(&d.1).contains(&tb));
    let (tb_file, tb_text) = (tb_doc.map(|d| d.0.clone()), tb_doc.map(|d| d.1.clone()));
    let mods: Vec<String> = designs.iter().flat_map(|d| similera_core::project::module_names(&d.1)).collect();
    let ds = trace::duts(&all, &mods, &tb);
    let (scope, module) = ds.iter().find(|(s, _)| trace::net_in(&vcd.vars[var], s).is_some()).or_else(|| ds.first()).cloned().ok_or_else(|| format!("the testbench {tb} instantiates no design module"))?;
    let dn = trace::load(dir, tools, &module, None, &mut |_| {})?;
    let cx = trace::Ctx::new(&dn, vcd, &scope, &designs, tb_file).with_tb_text(tb_text);
    Ok(trace::why(&cx, var, t_ns))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_shown_in_hex_and_decimal() {
        assert_eq!(val(V4::known(15, 8), 8), "8'h0F  (15)");
        assert_eq!(val(V4::known(1, 1), 1), "1");
        assert_eq!(ns(1374.999), "1374.999 ns");
        assert_eq!(ns(1400.0), "1400 ns");
    }
}

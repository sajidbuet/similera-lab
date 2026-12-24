// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Hardware Manager window (spec 43, 4.1, GB-P1, GUI side): Detect and Program Device for the connected board. The logic is in
// `similera_core::hw` (classifier, part guard, SRAM-only load command, run-folder records); this file runs it on a worker thread and draws
// the answer. Flash programming is version 2 and is not offered. No driver is changed here: a wrong or missing USB driver is only reported.
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
use crate::theme::Palette;
use eframe::egui::{self, RichText, Ui};
use similera_core::backend::{self, BackendLoader, Choice};
use similera_core::bundle::Tools;
use similera_core::hw::{self, BoardState, Detect, Guard, Outcome, ProgramResult};
use similera_core::messages::{self, Msg, Sev};
use similera_core::runlog::Run;
use similera_core::verbosity::Level;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use web_time::Instant;

/// A job of the Hardware pane; U-3b: also started from the ribbon (`Hardware::request`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job { Detect, Program }

#[derive(Default)]
struct Shared {
    busy: Option<(Job, Instant)>,
    detect: Option<Detect>,
    program: Option<ProgramResult>,
    run_id: Option<String>,
    /// the loader the last job used and why (Selection::status_line; the D2XX loader carries the "not yet verified" note)
    backend: Option<String>,
    /// messages produced by a finished job, taken by `Hardware::poll`
    msgs: Vec<Msg>,
}

pub struct Hardware {
    sh: Arc<Mutex<Shared>>,
    /// bitstream path as typed; empty = the last built one (`build/<top>.bit`)
    bit: String,
    allow_unverified: bool,
    /// verbosity level of the load (Settings > Flow; GS-12); the shell sets it every frame
    pub level: Level,
    /// Settings > Tools and paths > Loader backend; the shell sets it every frame
    pub choice: Choice,
}

impl Default for Hardware { fn default() -> Self { Hardware { sh: Arc::new(Mutex::new(Shared::default())), bit: String::new(), allow_unverified: false, level: Level::Normal, choice: Choice::Auto } } }

fn stamp() -> String { similera_core::timeutil::now().hms() }

/// Messages for the Messages panel from a detect result.
fn detect_msgs(d: &Detect) -> Vec<Msg> {
    let t = stamp();
    match &d.state {
        BoardState::Ready { .. } => vec![Msg::status(Sev::Info, "ofl", d.state.hint(), &t)],
        BoardState::NoFpgaOnChain => vec![messages::from_code("HW-006", "ofl", d.state.hint(), &t)],
        s => vec![Msg { id: s.id().into(), key: s.name().to_lowercase(), sev: Sev::Error, tool: "ofl".into(), text: s.hint(), t, loc: None, col: None, log_ref: None }],
    }
}

fn program_msgs(r: &ProgramResult) -> Vec<Msg> {
    let t = stamp();
    match &r.outcome {
        Outcome::Loaded { done } => vec![Msg::status(Sev::Info, "ofl", format!("Loaded into the FPGA's SRAM{}", if *done { " (the loader reported DONE)" } else { " (DONE was not reported: check the board)" }), &t)],
        Outcome::Refused { id, why } => {
            if id.starts_with("HW-") { vec![messages::from_code(id, "ofl", why.clone(), &t)] }
            else { vec![Msg { id: (*id).into(), key: "refused".into(), sev: Sev::Error, tool: "ofl".into(), text: why.clone(), t, loc: None, col: None, log_ref: None }] }
        }
        Outcome::LoadFailed { rc, state } => vec![Msg { id: "HW-004".into(), key: "load-failed".into(), sev: Sev::Error, tool: "ofl".into(), text: format!("The loader failed (exit {}). {}", rc.map_or("-".to_string(), |c| c.to_string()), state.hint()), t, loc: None, col: None, log_ref: None }],
    }
}

impl Hardware {
    /// The path the Program button would load: the typed one, else `build/<top>.bit`.
    pub fn bit_path(&self, proj_dir: &Path, top: &str) -> PathBuf {
        if self.bit.trim().is_empty() { proj_dir.join("build").join(format!("{top}.bit")) } else { PathBuf::from(self.bit.trim()) }
    }

    /// Messages of a job that finished since the last call (the shell puts them into the Messages panel).
    pub fn poll(&mut self) -> Vec<Msg> { std::mem::take(&mut self.sh.lock().unwrap().msgs) }

    pub fn busy(&self) -> bool { self.sh.lock().unwrap().busy.is_some() }

    /// U-3b: whether `job` can start now, else the reason (the ribbon greys the button out and shows it). The same checks as the pane's
    /// buttons: a job is running, no openFPGALoader in the tool bundle when that backend is chosen (the D2XX loader needs no bundle tool,
    /// DEC-103), no bitstream file for Program.
    pub fn can(&self, job: Job, tools: &Tools, proj_dir: &Path, top: &str) -> Result<(), String> {
        if self.busy() { return Err("The Hardware pane is busy: wait for the detect or load to finish.".into()); }
        if self.choice == Choice::Ofl && !tools.loader.fs_exists() { return Err(format!("openFPGALoader.exe not found at {}: set the tool folder in Settings, or choose another Loader backend.", tools.loader.display())); }
        if job == Job::Program && !self.bit_path(proj_dir, top).fs_is_file() { return Err(format!("No bitstream at {}: run Generate Bitstream first.", self.bit_path(proj_dir, top).display())); }
        Ok(())
    }

    /// U-3b: starts `job` as the pane's button would (Program loads the pane's bitstream into SRAM after the part guard). Err: why it did not start.
    pub fn request(&mut self, job: Job, tools: &Tools, proj_dir: &Path, top: &str, part: &str) -> Result<(), String> {
        self.can(job, tools, proj_dir, top)?;
        let bit = self.bit_path(proj_dir, top);
        self.start(job, Some(tools), proj_dir, top, part, bit);
        Ok(())
    }

    fn start(&mut self, job: Job, tools: Option<&Tools>, proj_dir: &Path, top: &str, part: &str, bit: PathBuf) {
        if self.busy() { return; }
        {
            let mut g = self.sh.lock().unwrap();
            g.busy = Some((job, Instant::now()));
            if job == Job::Detect { g.detect = None; } else { g.program = None; }
        }
        let (sh, t, dir, top, part, allow, level) = (self.sh.clone(), tools.cloned(), proj_dir.to_path_buf(), top.to_string(), part.to_string(), self.allow_unverified, self.level);
        let choice = self.choice;
        similera_core::task::spawn(move || {
            let mut run = Run::create(&dir, if job == Job::Detect { "Detect Board" } else { "Program Device" }, &top).ok();
            if let Some(r) = run.as_mut() { r.verbosity = level.as_str().to_string(); let _ = r.write_now(); }
            // the openFPGALoader side exists only when the bundle has it; the D2XX side needs no bundle (DEC-103)
            let ofl: Option<Box<dyn hw::Loader>> = t.as_ref().filter(|t| t.loader.fs_exists()).map(|t| Box::new(hw::real_loader(t, &dir)) as Box<dyn hw::Loader>);
            let mut loader = BackendLoader::new(choice, Box::new(similera_core::d2xx_backend::D2xxLoader::hardware()), ofl, backend::dll_present());
            let id = run.as_ref().map(|r| r.id.clone());
            let (detect, program, msgs, status) = match job {
                Job::Detect => { let d = hw::detect(&mut loader, &mut run); let m = detect_msgs(&d); let ok = matches!(d.state, BoardState::Ready { .. }); (Some(d), None, m, if ok { "ok" } else { "failed" }) }
                Job::Program => {
                    let r = hw::program_at(&mut loader, &mut run, &bit, &part, allow, level);
                    let m = program_msgs(&r);
                    let ok = matches!(r.outcome, Outcome::Loaded { .. });
                    (r.detect.clone(), Some(r), m, if ok { "ok" } else { "failed" })
                }
            };
            if let Some(r) = run.as_ref() { r.finish(status, None); }
            let used = loader.chosen().map(|s| s.status_line());
            let mut g = sh.lock().unwrap();
            g.busy = None; g.run_id = id; g.msgs = msgs; g.backend = used;
            if let Some(d) = detect { g.detect = Some(d); }
            if let Some(p) = program { g.program = Some(p); }
        });
    }

    /// The panel (a tab of the right-hand dock pane). `tools` is `None` when no bundle was found (then nothing can run and the panel says so).
    pub fn panel(&mut self, ui: &mut Ui, p: &Palette, tools: Option<&Tools>, proj_dir: &Path, top: &str, part: &str) {
        let mut want: Option<Job> = None;
        let busy = self.sh.lock().unwrap().busy;
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().id_salt("hw_panel").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            // SIMILERA Web (EW-4): no USB loader in a browser; the pane says so instead of offering Detect and Program
            if crate::web::WEB { ui.add(egui::Label::new(RichText::new(crate::web::text(crate::web::Need::Program)).color(p.warn)).wrap()); return; }
            // the bundle is needed only for the openFPGALoader backend; the FTDI driver loader (D2XX) has no tool to find
            let ofl_ok = tools.map_or(false, |t| t.loader.fs_exists());
            if self.choice == Choice::Ofl {
                let Some(t) = tools else {
                    ui.colored_label(p.err, "No tool bundle found: the loader (openFPGALoader) is part of it. Set the tool folder in Settings, or choose another Loader backend.");
                    return;
                };
                if !t.loader.fs_exists() { ui.colored_label(p.err, format!("openFPGALoader.exe not found at {}. Set the tool folder in Settings, or choose another Loader backend.", t.loader.display())); return; }
            }
            ui.label(RichText::new(format!("Project part: {part}")).color(p.dim));
            ui.label(RichText::new(format!("Loader backend: {} (Settings > Tools and paths > Loader backend){}", self.choice.title(), if self.choice == Choice::Auto && !ofl_ok { "; openFPGALoader not found, only the FTDI driver loader is available" } else { "" })).color(p.dim).size(12.0));
            if self.choice != Choice::Ofl && !backend::D2XX_UNVERIFIED.is_empty() { ui.label(RichText::new(backend::D2XX_UNVERIFIED).color(p.warn).size(12.0)); }
            ui.add_space(4.0);
            // ---- detect
            ui.horizontal(|ui| {
                if ui.add_enabled(busy.is_none(), egui::Button::new("Detect board")).on_hover_text("Scans USB and reads the JTAG chain (writes nothing to the board)").clicked() { want = Some(Job::Detect); }
                if let Some((j, at)) = busy {
                    ui.spinner();
                    ui.label(RichText::new(format!("{} ... {:.0} s", if j == Job::Detect { "detecting" } else { "programming" }, at.elapsed().as_secs_f32())).color(p.dim));
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                }
            });
            let det = self.sh.lock().unwrap().detect.clone();
            if let Some(d) = &det { state_card(ui, p, d, part); } else if busy.is_none() { ui.label(RichText::new("Not detected yet. Press Detect board, or Program Device (it detects first).").color(p.dim)); }
            ui.separator();
            // ---- bitstream and program
            let bit = self.bit_path(proj_dir, top);
            ui.horizontal_wrapped(|ui| {
                ui.label("Bitstream");
                let mut s = if self.bit.is_empty() { bit.display().to_string() } else { self.bit.clone() };
                if ui.add(egui::TextEdit::singleline(&mut s).desired_width((ui.available_width() - 150.0).clamp(120.0, 340.0))).changed() { self.bit = s; }
                if ui.button("Browse...").clicked() {
                    let start = bit.parent().map(|d| d.to_path_buf()).unwrap_or_default();
                    if let Some(f) = crate::dlgutil::FileDialog::new().add_filter("Bitstream", &["bit"]).set_directory(start).pick_file() { self.bit = f.display().to_string(); }
                }
                if ui.small_button("Last built").clicked() { self.bit.clear(); }
            });
            match similera_core::fsx::metadata(&bit) {
                Ok(m) if m.is_file() => { ui.label(RichText::new(format!("{} bytes  {}", m.len(), bit.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())).color(p.dim).size(12.0)); }
                _ => { ui.colored_label(p.warn, "This file does not exist yet: run Generate Bitstream first."); }
            }
            let cannot = matches!(self.sh.lock().unwrap().program.as_ref().and_then(|r| r.guard.clone()), Some(Guard::CannotCheck { .. }))
                || matches!(det.as_ref().map(|d| hw::guard(&d.state, part)), Some(Guard::CannotCheck { .. })) && matches!(det.as_ref().map(|d| &d.state), Some(BoardState::Ready { .. }));
            if cannot { ui.checkbox(&mut self.allow_unverified, "I know this is the right board (its part cannot be verified)"); }
            ui.horizontal(|ui| {
                let enabled = busy.is_none() && bit.fs_is_file();
                if ui.add_enabled(enabled, egui::Button::new("Program Device")).on_hover_text("Loads the bitstream into the FPGA's SRAM (lost at power-off). Flash is not offered.").clicked() { want = Some(Job::Program); }
                ui.label(RichText::new("SRAM only").color(p.dim).size(12.0));
            });
            let prog = self.sh.lock().unwrap().program.clone();
            if let Some(r) = &prog { program_card(ui, p, r); }
            if let Some(b) = &self.sh.lock().unwrap().backend { ui.add_space(4.0); ui.add(egui::Label::new(RichText::new(b.as_str()).color(p.dim).size(12.0)).wrap()); }
            if let Some(id) = &self.sh.lock().unwrap().run_id { ui.add_space(4.0); ui.label(RichText::new(format!("Run folder: runs/{id} (every command line is in Consoles > Tools)")).color(p.dim).size(12.0)); }
        });
        if let Some(j) = want { self.start(j, tools, proj_dir, top, part, bit_for(self, proj_dir, top)); }
    }
}

fn bit_for(h: &Hardware, dir: &Path, top: &str) -> PathBuf { h.bit_path(dir, top) }

fn state_card(ui: &mut Ui, p: &Palette, d: &Detect, part: &str) {
    let (col, head) = match &d.state { BoardState::Ready { .. } => (p.ok, "Board ready"), BoardState::NoBoard => (p.warn, "No board"), BoardState::WrongDriver => (p.err, "Wrong USB driver"), BoardState::CannotOpen => (p.err, "Cannot open the board"), BoardState::NoFpgaOnChain => (p.warn, "No FPGA answers on the JTAG chain"), BoardState::Unknown(_) => (p.err, "Unknown answer") };
    egui::Frame::new().stroke(egui::Stroke::new(1.0, col)).corner_radius(6).inner_margin(8.0).show(ui, |ui| {
        ui.label(RichText::new(head).strong().color(col));
        ui.label(d.state.hint());
        if let BoardState::Ready { .. } = &d.state {
            match hw::guard(&d.state, part) {
                Guard::Match { part } => { ui.colored_label(p.ok, format!("The board's FPGA ({part}) matches the project.")); }
                Guard::Mismatch { detected, project } => { ui.colored_label(p.err, format!("The board holds an {detected}; the project is for {project}. Programming is refused (HW-001).")); }
                Guard::CannotCheck { reason } => { ui.colored_label(p.warn, format!("Cannot check the board against the project: {reason}")); }
            }
        }
        for dev in &d.devices { ui.label(RichText::new(format!("USB {}  {}  {}", dev.vid_pid, dev.manufacturer, dev.product)).monospace().size(11.5).color(p.dim)); }
    });
}

fn program_card(ui: &mut Ui, p: &Palette, r: &ProgramResult) {
    ui.add_space(4.0);
    match &r.outcome {
        Outcome::Loaded { done } => {
            ui.colored_label(p.ok, if *done { "Loaded into the SRAM. The loader reported DONE." } else { "The loader returned success, but DONE was not reported: check the board." });
            if let Some(l) = &r.load { ui.label(RichText::new(format!("{:.1} s", l.secs)).color(p.dim).size(12.0)); }
        }
        Outcome::Refused { id, why } => { ui.colored_label(p.err, format!("Not loaded ({id}): {why}")); }
        Outcome::LoadFailed { rc, state } => { ui.colored_label(p.err, format!("The load failed (exit {}). {}", rc.map_or("-".to_string(), |c| c.to_string()), state.hint())); }
    }
    if let Some(c) = &r.command { ui.label(RichText::new(c).monospace().size(11.5).color(p.dim)); }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// SIMILERA GUI polish prototype (egui). Throw-away research code, not the application: it shows how far egui + egui_dock go toward a
// Vivado-convention shell (names, panel roles and flow order only; own glyphs, own palette, own text).
// SIMILERA Web (report 78): this file is the root of the GUI *library* `similera_gui` (it keeps its old name so that parallel branches merge
// cleanly); the desktop program is `desktop.rs` (`run_desktop`), the browser entry is the `similera-web` crate (`create_app`).
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
mod a11y;
mod ui_projset;
mod ui_editproj;
mod audio;
mod config;
mod docks;
mod docviews;
mod cmdsearch;
mod edit_tools;
mod editor;
mod export;
mod fonts;
mod grid;
mod icons;
mod logo;
mod logo_scene;
mod consoles;
mod hardware;
mod stepstat;
mod lab1;
mod guide;
mod labpc;
mod helpwin; // 2.0.0 phase 9f: the Help window
mod pin_picture; // 2.0.0 phase 9f: the board's picture in Pin Assignment
mod ui_truth; // 2.0.0 phase 9f: truth table and Karnaugh map of a module
mod leave;
mod ui_ta;
mod lint_gate;
mod ui_device;
mod ui_fsm;
mod ui_mem;
mod ui_timing;
mod ui_cov;
mod ui_cause;
mod live_check;
mod clock_card;
mod ui_data;
mod modes; // 2.0.0 phase 9c: the switch Write | Simulate | Board | Build
mod msgview;
mod runs_view;
mod syntax;
mod theme;
mod ui_doctor;
mod ui_board;
mod ui_sensors;
mod ui_vga;
mod ui_boardwiz;
mod ui_bread; // 2.0.0 phase 9: the virtual breadboard
mod ui_netcmp;
mod ui_openproj; // 2.0.0 phase 3b: the Open Project window
mod ui_packs;
mod ui_pins;
mod ui_reports;
mod ui_schem;
mod simsch_symbols;
mod ui_simsch;
mod ui_templates;
mod ui_wizard;
mod wave;
pub mod dlgutil;   // SIMILERA Web: also used by the web crate (storage notices, explicit saves); S13, S20, S28: dialogs inside the work area, owned file dialogs, typed paths
mod diskwatch; // S11: files changed on disk
mod ui_addsrc; // S23: Add Sources asks for a name and a type
mod ui_srcmenu; // 2.0.0 A2: the right-click menu of the Sources panel
mod web;       // SIMILERA Web (report 78, EW-4): actions that need a desktop program explain themselves (WEB-001)

use similera_core::{flow, messages, project, vcd};
pub use similera_core::value4;
use config::Config;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui};
use egui_dock::{DockArea, DockState, TabViewer};
#[cfg(test)] use egui_dock::NodeIndex;
use flow::{Event, Job, Report, Sev, Step};
use icons::Icon;
use project::{Doc, Kind, Project};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use web_time::Instant;
use syntax::Lang;
use theme::Palette;

/// `EditorView(doc, n)` (GS-15) is the n-th view (n >= 1) of a document that is shown in two panes at once; the first view of a document is `Editor(doc)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum Tab { Welcome, Flow, Sources, Properties, Editor(usize), Waveform, SimView, Output, Pins, Hardware, EditorView(usize, u8), Schematic, NetCompare, Board, Serial, Device, Fsm, Mem, Timing, Cov, Cause, /** U-6: the project's README.md, read-only */ Readme, /** G-05: Lab 1, guided (right-hand pane) */ Lab, /** G-05: Lab 1 as a page (central area) */ LabPage, /** 2.0.0 phase 9: the virtual breadboard */ Bread }

use messages::Msg;


enum Act {
    /** events for the next frame, as if they came from the keyboard (the editor's right-click menu) */ Keys(Vec<egui::Event>),
    Split(Tab, bool), MoveToOther(Tab), CloseTab(Tab), ToggleSplit, /** U-8a: maximize this tab's pane (None: the focused pane); when a pane is maximized, restore the panes */ MaxPane(Option<Tab>),
    /** 9f: the Truth Table window */ Truth, /** 9c: arrange the window */ Mode(modes::Mode), Run(Step), RunNoLint(Step), Lint, Device, Fsm, Mem, Timing, Cov, /** 2.0.0 phase 9: the Breadboard tab */ Bread, /** N-01: a step back for (VCD variable, time in ns); true: asked from the Cause panel */ Why(usize, f64, bool), Open(usize), Hardware, /** U-4a: a page of Settings; None: Application (its last page) */ Settings(Option<Section>), /** U-5: the Edit Project wizard */ EditProject, AddSource, Templates, Pins, Board, BoardDemo, SerialMonitor, ShowReports, ResetLayout, Save, SaveAll, Archive(bool, Option<PathBuf>), ExportVivado(Option<PathBuf>), NewTestbench(String), About, ToggleTheme, Stop, Find(bool),
    /** R2: Find with the list of all files; the Go to line bar; a key of the editor given by the menu */ FindAll, GoTo, EditKey(egui::Key), /** W7: the command search */ Commands, NewProject, /** U-6: the New Project wizard at this example (a Welcome card) */ NewFromExample(String), NewBoardPack, OpenProjectDlg, OpenProject(PathBuf), Welcome, /** G-05: Lab 1, the guided panel; the page */ Lab, LabPage, /** Make Submission after Save All (true: replace the zip) */ LabSubmit(bool), /** Finish and clear, Save for later and clear: delete the project and these files for good */ LabClear(Vec<PathBuf>), /** Lab PC mode: open a saved project (.simlock or .zip) */ OpenSaved, SetTop(usize), Jump(String, usize), JumpKeep(String, usize), ShowSim, ShowWave,
    WaveOpenVcd(bool), WaveSaveVcd(bool), WaveCompareVcd(bool), WavePorts, WaveCursors(u8), ToggleFull, ToggleRibbon, FontReset, FontStep(f32), SetTheme(String), TogglePin, ToggleDock(docks::Side), Help(helpwin::Topic),
    CheckEnv, Schematic, SchemProbe(Vec<String>), SchemSelect(String), SimNet(Option<String>),
    NewSchematic, SimSchematic(usize), /** 2.0.0 A2: a command of the Sources panel's menu */ Src(ui_srcmenu::Cmd),
    /// U-2 + U-3a: a Board Simulation command (the ribbon's Board Sim tab); show the Cause panel; show a sub-tab of Output
    BoardCmd(ui_board::BoardCmd), Cause, ShowOutput(OutTab),
    /// U-3b: Detect or Program from the ribbon; the deep links of a build step: its log and its command lines in the last run, a section of
    /// Reports, the run history, the last two runs compared (nothing runs), Explain this step
    Hw(hardware::Job), StepLog(Step), StepScript(Step), StepReport(ui_reports::Section), RunHistory, CompareRuns(Step), ExplainStep(Step),
    /// GS-18b: a schematic made from the module the RTL viewer draws; a viewer box shown in its drawing (generated file, line, label); a part
    /// of schematic `usize` shown in the RTL viewer
    SeedSchematic(String), ShowInDrawing(String, u32, String), ViewerPart(usize, String),
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum OutTab { #[default] Messages, Consoles, Reports }

struct Find { open: bool, replace: bool, text: String, repl: String, idx: usize, focus: bool,
    /// R2: also list the matches of all files; the "Go to line" bar, its text, and the column a jump goes to
    all: bool, goto: bool, goto_text: String, goto_col: Option<usize> }
/// R2: the open list of word completions (Ctrl+Space): its view, the names, the chosen one, and where it was drawn.
struct Compl { view: (usize, u8), items: Vec<String>, sel: usize, rect: Rect }

struct Toast { text: String, sev: Sev, /** since when it is shown (while it waits: when it came) */ at: Instant, shown: bool }

/// W6: one notice at a time. Errors go first; a notice stays 4.5 s (an error 7 s), shorter while others wait. The first of `v` is the one to draw; returns the
/// seconds it still has.
fn toast_turn(v: &mut Vec<Toast>, now: Instant) -> Option<f32> {
    loop {
        v.sort_by_key(|t| t.sev != Sev::Error);
        while v.len() > 4 { let k = v.iter().skip(1).position(|t| t.sev != Sev::Error).map_or(1, |k| k + 1); v.remove(k); }
        let waiting = v.len() > 1;
        let t = v.first_mut()?;
        if !t.shown { t.shown = true; t.at = now; }
        let life = match (t.sev == Sev::Error, waiting) { (true, false) => 7.0, (true, true) => 4.0, (false, false) => 4.5, (false, true) => 2.0 };
        let left = life - now.saturating_duration_since(t.at).as_secs_f32();
        if left > 0.0 { return Some(left); }
        v.remove(0);
    }
}

#[cfg(test)]
mod toast_tests {
    use super::*;
    #[test]
    fn notices_come_one_at_a_time_and_errors_first() {
        let t0 = Instant::now(); let at = |s: f32| t0 + std::time::Duration::from_secs_f32(s);
        let t = |s: &str, sev| Toast { text: s.into(), sev, at: t0, shown: false };
        let mut v = vec![t("a", Sev::Info), t("b", Sev::Info), t("e", Sev::Error)];
        assert!(toast_turn(&mut v, at(0.0)).is_some()); assert_eq!(v[0].text, "e");
        toast_turn(&mut v, at(4.1)); assert_eq!(v[0].text, "a");
        toast_turn(&mut v, at(6.2)); assert_eq!((v[0].text.as_str(), v.len()), ("b", 1));
        assert!(toast_turn(&mut v, at(10.0)).is_some(), "the last one has its full time");
        assert!(toast_turn(&mut v, at(11.0)).is_none() && v.is_empty());
        let mut many: Vec<Toast> = (0..9).map(|i| t(&i.to_string(), Sev::Info)).collect();
        toast_turn(&mut many, at(0.0)); assert_eq!((many.len(), many[0].text.as_str(), many[3].text.as_str()), (4, "0", "8"));
    }
}

struct Shell {
    cfg: Config,
    p: Palette,
    proj: Project,
    sel_src: usize,
    msgs: Vec<Msg>,
    con: consoles::Consoles,
    hw: hardware::Hardware,
    run_marks: Vec<(usize, Option<String>)>,
    msg_step: Vec<Option<Step>>,   // the build or simulation step that was running when each message arrived (same length as msgs; `sync_msg_steps`)
    mark_pending: bool,
    mark_prev: Option<String>,
    mv: msgview::MsgView,
    jump_focus: bool,
    out_tab: OutTab,
    report: Option<Report>,
    cells: Vec<(String, u32)>,
    rep: ui_reports::State,
    pins: ui_pins::State,
    board: ui_board::State, // GS-20: the Board pane (Tab::Board)
    bread: ui_bread::State, // 2.0.0 phase 9: the Breadboard tab (Tab::Bread)
    /// the Serial Monitor (Simulation) was closed by the user: it does not come back with Board Simulation until the Serial button or the View menu opens it
    serial_closed: bool,
    schem: ui_schem::State, // GS-6p: the schematic of the RTL design (Tab::Schematic)
    // GS-18 S4: the editor of each `.simsch` document (by document index; made when its tab is first drawn), shown in the document's editor tab
    sch: std::collections::HashMap<usize, ui_simsch::State>,
    // rule-check messages of a schematic point at a part: (file, message number) -> the part, port or label to select on a click
    sch_refs: std::collections::HashMap<(String, usize), similera_core::simsch::Ref>,
    sch_seq: usize,
    sch_posted: std::collections::HashMap<usize, String>, // the findings last posted per schematic (not posted again while unchanged)
    // the generated `.v` of document .0 was edited by hand (path, never generated by SIMILERA): ask Overwrite or Keep (author's answer A4)
    sch_conflict: Option<(usize, PathBuf, bool)>,
    // GS-19 S5: the module Waveform Simulation drives when it is not the top module (a schematic's module after Simulate schematic)
    vwf_dut: Option<String>,
    net: ui_netcmp::NetCmp, // GS-14 b2: post-synthesis functional simulation, RTL against the mapped netlist (Tab::NetCompare)
    clock: clock_card::ClockCard, // GS-7: the clock-period field of Settings > Flow
    data: ui_data::DataPage, // GS-17: Settings > Device data (import of data packs)
    wave: wave::Wave,
    simwave: wave::Wave,
    /// R3: the last step that ran to its end and whether it was a success (the result line of Messages)
    outcome: Option<(Step, bool)>,
    sec_open: [bool; 6],
    /// 9c: the Flow Navigator row marked "next"
    next: Option<&'static str>,
    /// 9c: the arrangement chosen last in the title bar
    mode: modes::Mode,
    /// Board Simulation was opened in this project (the mark moves on to the build)
    board_seen: bool,
    src_open: [bool; 3],
    job: Option<Job>,
    lint_job: Option<similera_core::lint::LintJob>, // a lint run (Check Design (Lint), or the automatic one before synthesis)
    lint_pending: Option<Step>,                      // the flow run waiting for the automatic lint (it is never blocked by it)
    dev: ui_device::State,                           // N-05: the Device view (floorplan of the implemented design)
    fsm: ui_fsm::State,                              // N-04: the State Machines tab (read from the sources)
    mem: ui_mem::State,                              // N-09: the Memory tab (memory words of the last simulation)
    timing: ui_timing::State,                        // N-07: the Timing Constraints tab
    cov: ui_cov::State,                              // N-08: the Coverage tab (toggle coverage of the last simulation)
    cause: ui_cause::State,                          // N-01: the Cause panel (debug backwards from the Simulation view)
    live: live_check::LiveCheck,                     // N-06: the check while typing (findings drawn in the editor, not in Messages)
    running: Option<Step>,
    run_started: Instant,
    steps_done: usize,
    /// A4: when the running step started, its usual time (the last good run), the usual time of the steps after it, and nextpnr's phase
    step_t0: Instant, step_est: Option<f32>, rest_est: Option<f32>, run_plan: Vec<Step>, phase: &'static str,
    cancelled: bool,
    state: [Option<bool>; 5],
    acts: Vec<Act>,
    /// U-3b: the state of Synthesis, Implementation and Bitstream read from the runs folder and the file times (`stepstat`), read again every 2 s
    stepst: Vec<stepstat::StepStat>,
    stepst_at: Option<Instant>,
    find: Find,
    compl: Option<Compl>,
    cmds: cmdsearch::State,
    cur: (usize, usize),
    active_doc: usize,
    start: Instant,
    win_settings: bool,
    win_about: bool,
    truth: ui_truth::State,
    help: helpwin::State,          // the Help window with its topics
    /// what waits for the answer to "Save changes?", and the unsaved texts (`unsaved_mark`) the student chose to drop
    leave: Option<leave::To>,
    leave_ok: u64,
    tpl: ui_templates::State,      // Language Templates dialog (GB-T1)
    wiz: ui_wizard::State,         // New Project wizard (GB-W1)
    readme: Option<(PathBuf, String)>, // U-6: the README.md shown in the read-only tab (path, text), read again when the project changes
    lab: lab1::State,              // G-05: the Lab 1 walkthrough's progress
    labpc: labpc::Session,         // Lab PC mode: who is at this shared PC
    ta: ui_ta::State,              // Check Submissions (TAs)
    ep: ui_editproj::State,        // Edit Project wizard (U-5)
    one_pane: bool,                // SIMILERA Web on a phone: one pane at a time, the others behind the bar at the bottom
    as_phone: bool,                // tests: a narrow window is treated as a phone also on the desktop
    maxed: Option<Tab>,            // U-8a: the maximized tab (the central panel draws it alone; the dock tree is untouched)
    tab_rects: Vec<Rect>,          // U-8a: the tabs drawn this frame (a double-click on a tab maximizes; on the rest of a side pane's bar it folds the pane)
    packs: ui_packs::State,        // discovered device packs and boards (GS-13); installed for the wizard's board chooser
    nbw: ui_boardwiz::State,       // Settings > Device packs > New Board Pack... (GS-13)
    doc: ui_doctor::State,         // Check Environment window (GS-1)
    renderer: Option<String>,      // name of the graphics adapter, read once from the GL context (shown by Check Environment)
    step_help: Option<String>,     // key of the flow step whose "Explain this step" popover is open (GS-12)
    insert: Option<String>,        // text a template wants inserted at the caret of the active editor (applied by editor_panel)
    cur_chars: (usize, usize, usize), // (document, anchor, caret): selection of the last focused editor as character indices, kept by editor_panel
    undo: docviews::UndoShare,     // GS-15: one undo history per document, held by the view the user works in
    ed_path: std::collections::HashMap<egui::Id, PathBuf>, // the file each editor view showed last: its undo history is dropped when the view shows another file
    active_view: (usize, u8),      // GS-15: the editor view the user works in (document, view number; 0 = the first view): the target of Find, templates, Save
    drawn_views: Vec<(usize, u8)>, // GS-15: the editor views drawn in the current frame (collected by editor_panel, cleared by the frame loop)
    jump_view: Option<(usize, u8)>, // GS-15: the view a pending jump (click on a message) is meant for; None = the first view that is drawn
    last_central: Option<Tab>,     // GS-15 rule R-1: the active tab of the central pane that had the focus last
    central_w: f32,                // GS-15: width of the central area in points as drawn in the last frame (NaN before the first frame)
    central_n: usize,              // GS-15: number of central panes in the last frame
    sync_y: Option<f32>,           // GS-15 sync scrolling: vertical offset of the pane that leads (the one under the pointer, else the one the user works in)
    sync_hover: Option<(usize, u8)>, // the editor view under the pointer in the last frame
    hover_cur: Option<(usize, u8)>,  // the editor view under the pointer in this frame
    /// the Open Project window, and the projects opened in this run (Lab PC mode lists only these)
    op: ui_openproj::State,
    opened: Vec<String>,
    fonts_note: String,
    toasts: Vec<Toast>,
    markers: Vec<(String, usize, Sev)>,
    jump: Option<(usize, usize)>,
    settings_dirty: bool,
    ppp: f32,
    dbg_dbl: u32,
    dbg_in: [u32; 5],
    dbg_pos: String,
    hwnd: isize, // native window handle (Windows), 0 if unknown
    logo_full: Option<[egui::TextureHandle; 2]>, // full static logo, same order
    logo_wm: Option<[egui::TextureHandle; 2]>, // wordmark on the full logo canvas (the emblem is drawn natively on top), [dark, light]
    logo_anim: logo::LogoAnim,
    logo: Option<[egui::TextureHandle; 2]>, // [dark theme (light wordmark), light theme (navy wordmark)]
    ribbon_tab: usize,
    ribbon_overlay: bool,     // ribbon collapsed: body shown temporarily under the tab strip
    ribbon_strip: Rect,
    ribbon_h: f32,
    dock_h: f32,
    addsrc: ui_addsrc::State,      // S23: the Add Source prompt (name and type)
    srcmenu: ui_srcmenu::State,    // 2.0.0 A2: the dialogs of the Sources panel's menu
    disk: diskwatch::DiskWatch,    // S11: open files changed on disk
}

fn step_ix(s: Step) -> usize { match s { Step::Sim => 0, Step::Synth => 1, Step::Impl => 2, Step::Bit => 3, Step::Vwf => 4 } }

fn short_path(p: &str) -> String {
    let n = p.chars().count();
    if n <= 52 { p.to_string() } else { let tail: String = p.chars().skip(n - 49).collect(); format!("...{tail}") }
}

/// The folder of the example project shown at the first start. It is listed under the recent projects only once it was used, so that the list
/// does not show two projects named led4 of which one is not the student's.
fn start_dir() -> PathBuf { config::dir().join("start") }

/// Whether something was done in the first start's example: a run, a build, or a changed file.
fn start_used(dir: &Path) -> bool {
    use similera_core::newproject as np;
    if dir.join("runs").fs_is_dir() || dir.join("build").fs_is_dir() { return true; }
    let Ok(pl) = np::plan(&np::NewSpec::new(dir.join("none"), "led4")) else { return true };
    pl.files.iter().filter(|f| f.0 != "similera.proj" && !f.0.starts_with('.')).any(|(n, b)| similera_core::fsx::read(dir.join(n)).map_or(true, |x| x != *b))
}

impl Shell {
    /// The testbench's verdict of the run that just ended: its summary message (ICV-004).
    fn tb_summary(&self) -> Option<&Msg> { self.msgs.iter().rev().take_while(|m| !(m.id == "FLW-000" && m.text.ends_with(" started"))).find(|m| m.id == "ICV-004") }
    /// The mark of Run Simulation: a check only when the testbench passed, a cross when it failed, no mark when it checked nothing (1.0.2 showed
    /// a check whenever the simulator itself ran).
    fn sim_mark(&self, ok: bool) -> Option<bool> {
        if !ok { return Some(false); }
        match self.tb_summary().map(|m| m.key.as_str()) { Some("tb-summary-fail") => Some(false), Some("tb-summary-none") => None, _ => Some(true) }
    }
    /// R2: the names that complete the word before character `caret` of document `i`: this file's, the other files', the keywords.
    fn completions(&self, i: usize, caret: usize) -> Vec<String> {
        let d = &self.proj.docs[i];
        if d.lang != Lang::Verilog { return vec![]; }
        let (_, w) = edit_tools::word_before(&d.text, caret);
        let mut t = vec![d.text.as_str()];
        t.extend(self.proj.docs.iter().enumerate().filter(|(j, x)| *j != i && x.lang == Lang::Verilog && x.kind != Kind::Schematic).map(|(_, x)| x.text.as_str()));
        edit_tools::complete(&w, &t, 10)
    }
    /// R3: the result line on top of Messages: good or not, what happened, and the button for what to do next (its text, its act).
    fn result_line(&self) -> Option<(Option<bool>, String, Option<(&'static str, Act)>)> {
        let (step, ok) = self.outcome?;
        // the first error or failed check of this run with a place in a file
        let from = self.run_marks.last().map_or(0, |m| m.0.min(self.msgs.len()));
        let place = |worst: bool| self.msgs[from..].iter().find(|m| m.loc.is_some() && (m.sev == messages::Sev::Error || (!worst && m.sev != messages::Sev::Info))).and_then(|m| m.loc.clone());
        if !ok {
            let next = match place(true) { Some((f, l)) => ("Go to the first error", Act::JumpKeep(f, l)), None => ("Show the log", Act::ShowOutput(OutTab::Consoles)) };
            return Some((Some(false), format!("{} failed", step.title()), Some(next)));
        }
        let web = web::WEB;
        Some(match step {
            Step::Sim => match self.tb_summary() {
                Some(m) if m.key == "tb-summary-fail" => (Some(false), m.text.clone(), Some(match place(false) { Some((f, l)) => ("Go to the first failed check", Act::JumpKeep(f, l)), None => ("Show the waveform", Act::ShowSim) })),
                Some(m) if m.key == "tb-summary-none" => (None, m.text.clone(), Some(("Show the waveform", Act::ShowSim))),
                Some(m) => (Some(true), m.text.clone(), Some(("Next: Board Simulation", Act::Board))),
                None => (Some(true), format!("{} completed", step.title()), Some(("Show the waveform", Act::ShowSim))),
            },
            Step::Vwf => (Some(true), "Waveform Simulation completed: the output traces are filled".into(), Some(("Show the waveform", Act::ShowWave))),
            Step::Synth => (Some(true), "Run Synthesis completed".into(), (!web).then_some(("Next: Run Implementation", Act::Run(Step::Impl)))),
            Step::Impl => (Some(true), "Run Implementation completed".into(), (!web).then_some(("Next: Generate Bitstream", Act::Run(Step::Bit)))),
            Step::Bit => (Some(true), "Generate Bitstream completed".into(), no_load_tip(&self.proj.part).is_none().then_some(("Next: Program Device", Act::Hardware))),
        })
    }
    /// Editor font size in points, 8 to 40; persisted with the other settings; a small indicator toast shows the size.
    fn set_editor_pt(&mut self, pt: f32) {
        let pt = pt.clamp(config::EDITOR_PT_MIN, config::EDITOR_PT_MAX);
        if (pt - self.cfg.editor_pt).abs() < 1e-4 { return; }
        self.cfg.editor_pt = pt; self.settings_dirty = true;
        let text = format!("Editor font {:.1} pt", pt);
        if let Some(t) = self.toasts.iter_mut().find(|t| t.text.starts_with("Editor font")) { t.text = text; t.at = Instant::now(); }
        else { self.toast(Sev::Info, text); }
    }

    fn new(cfg: Config, p: Palette, fonts_note: String) -> Self {
        let root = config::dir().join("projects");
        // the packs first: they say which files belong to the project that is opened next
        if similera_core::pack::installed(|_| ()).is_none() { similera_core::pack::install_registry(similera_core::pack::default_registry(&similera_core::bundle::Tools::from_bundle(&cfg.bundle_dir()))); }
        // last project if it still exists, else the example project (created on first run)
        let mut proj = None;
        if !cfg.last.is_empty() && Path::new(&cfg.last).join("similera.proj").fs_exists() && !cfg.lab_pc_mode { proj = Project::load(Path::new(&cfg.last)).ok(); }
        let mut note = None;
        let proj = match proj {
            Some(p) => p,
            // Lab PC mode: a shared PC starts with no project open (the last one is another student's)
            None if cfg.lab_pc_mode => Project { name: "empty".into(), dir: root.clone(), part: project::PARTS[0].into(), top: String::new(), format: 0, extra: vec![], docs: vec![] },
            None => {
                // the example shown at the first start has a folder of its own: in the projects folder it took the place of the student's led4
                // (New Project > Four LEDs then said "already holds a project"); a led4 that is there is opened as before
                let _ = similera_core::fsx::create_dir_all(&root);
                let start = start_dir();
                match Project::load(&root.join("led4")).or_else(|_| Project::load(&start.join("led4"))).or_else(|_| { let _ = similera_core::fsx::create_dir_all(&start); Project::create(&start, "led4") }) {
                    Ok(p) => p,
                    Err(e) => { note = Some(e); Project { name: "empty".into(), dir: root.clone(), part: project::PARTS[0].into(), top: String::new(), format: 0, extra: vec![], docs: vec![] } }
                }
            }
        };
        let mut cfg = cfg;
        if cfg.recent.is_empty() && !proj.dir.starts_with(start_dir()) { cfg.add_recent(&proj.dir); cfg.save(); }
        let mut s = Shell {
            cfg, p, proj, sel_src: 0, msgs: vec![], con: consoles::Consoles::default(), hw: hardware::Hardware::default(), run_marks: vec![], msg_step: vec![], mark_pending: false, mark_prev: None, mv: msgview::MsgView::default(), jump_focus: true, out_tab: OutTab::Messages, report: None, cells: vec![], rep: Default::default(), pins: Default::default(), bread: Default::default(), board: Default::default(), serial_closed: false, schem: ui_schem::State::new(), net: ui_netcmp::NetCmp::new(), clock: Default::default(), data: Default::default(),
            sch: Default::default(), sch_refs: Default::default(), sch_seq: 0, sch_posted: Default::default(), sch_conflict: None, vwf_dut: None,
            wave: wave::Wave::new("Waveform", true), simwave: wave::Wave::new("Simulation", false), outcome: None, sec_open: [true, true, true, true, false, false], next: None, mode: modes::Mode::Write, board_seen: false, src_open: [true; 3], job: None, lint_job: None, lint_pending: None, dev: Default::default(), fsm: ui_fsm::State::new(), mem: Default::default(), timing: Default::default(), cov: Default::default(), cause: Default::default(), live: Default::default(), running: None,
            run_started: Instant::now(), steps_done: 0, step_t0: Instant::now(), step_est: None, rest_est: None, run_plan: vec![], phase: "", cancelled: false, state: [None; 5], acts: vec![], stepst: vec![], stepst_at: None, compl: None, cmds: Default::default(), find: Find { all: false, goto: false, goto_text: String::new(), goto_col: None, open: false, replace: false, text: String::new(), repl: String::new(), idx: 0, focus: false },
            cur: (1, 1), active_doc: 0, start: Instant::now(), win_settings: false, win_about: false, help: Default::default(), truth: Default::default(), leave: None, leave_ok: 0,
            tpl: Default::default(), wiz: ui_wizard::State::new(&root.display().to_string()), readme: None, lab: lab1::State::default(), labpc: labpc::Session::default(), ta: ui_ta::State::default(), ep: Default::default(), one_pane: false, as_phone: false, maxed: None, tab_rects: vec![], packs: Default::default(), nbw: Default::default(), doc: Default::default(), renderer: None, step_help: None, insert: None, cur_chars: (usize::MAX, 0, 0), undo: Default::default(), ed_path: Default::default(), active_view: (0, 0), drawn_views: vec![], jump_view: None, last_central: None, central_w: f32::NAN, central_n: 1, sync_y: None, sync_hover: None, hover_cur: None, op: Default::default(), opened: vec![], fonts_note, toasts: vec![], markers: vec![], jump: None, settings_dirty: false, ppp: 1.0, dbg_dbl: 0, dbg_in: [0; 5], dbg_pos: String::new(), hwnd: 0, logo: None, logo_full: None, logo_wm: None, logo_anim: logo::LogoAnim::new(),ribbon_tab: 0, ribbon_overlay: false, ribbon_strip: Rect::ZERO, ribbon_h: 0.0, dock_h: 0.0,
            addsrc: Default::default(), srcmenu: Default::default(), disk: Default::default(),
        };
        s.apply_schem_cfg();
        s.apply_board_cfg();
        if let Some(e) = note { s.say(Sev::Error, "flow", format!("Could not open the example project: {e}")); }
        s.after_open();
        s
    }

    fn after_open(&mut self) {
        self.board_seen = false;
        // N-06: the findings of the last project go; the new one is checked once after the pause
        self.live.clear(); self.live.touch(Instant::now());
        // S27: the status bar counts from the latest mark; a mark without a run here keeps the last project's errors off it
        self.run_marks.push((self.msgs.len(), None));
        self.dev = Default::default();
        self.fsm = ui_fsm::State::new();
        self.mem = Default::default();
        self.timing = Default::default();
        self.cov = Default::default();
        let ports = self.proj.top_ports();
        self.wave = wave::Wave::new("Waveform", true);
        self.simwave = wave::Wave::new("Simulation", false);
        if !self.cfg.wave_grid.is_empty() { self.wave.apply_grid_text(&self.cfg.wave_grid); }
        self.wave.apply_hidden_cursors_text(&self.cfg.wave_cursors); self.simwave.apply_hidden_cursors_text(&self.cfg.wave_cursors); self.simwave.apply_style_text(&self.wave.style_text());
        if !ports.is_empty() { self.wave.set_ports(&ports); }
        if self.proj.top_doc().map_or(false, |i| self.proj.docs[i].text.contains("parameter W")) { self.wave.dut_params = "W=5".into(); }
        self.sel_src = self.proj.top_doc().unwrap_or(0);
        self.active_doc = self.sel_src;
        self.undo.forget_all(); self.active_view = (self.sel_src, 0); self.jump_view = None; self.last_central = None;
        self.sch.clear(); self.sch_refs.clear(); self.sch_posted.clear(); self.sch_conflict = None; self.vwf_dut = None;
        self.disk.forget_all(); // S11: the stamps of the new project's files are read again
        self.state = [None; 5]; self.outcome = None;
        self.markers.clear();
        self.report = None; self.cells.clear();
        self.mv = msgview::MsgView::default();
        self.mv.f.suppressed = self.proj.get("suppress").map(messages::parse_suppressed).unwrap_or_default();
        // G-16: severity rules; an entry that is not pattern:severity is reported and not applied
        let (rules, bad) = self.proj.get("severity").map(messages::parse_sev_rules).unwrap_or_default();
        self.mv.rules = rules;
        if !bad.is_empty() { self.say(Sev::Warning, "flow", format!("similera.proj: severity= entries not understood (pattern:error|important|warning|info): {}", bad.join(", "))); }
        let (n, b) = (self.proj.docs.len(), self.proj.dir.display().to_string());
        self.say(Sev::Info, "flow", format!("Project {} opened: part {}, top module {}, {} sources ({})", self.proj.name, self.proj.part, if self.proj.top.is_empty() { "(none)" } else { &self.proj.top }, n, b));
        self.check_tools();
    }

    fn check_tools(&mut self) {
        // SIMILERA Web: no tool bundle in a browser; one line says what runs here instead of "Tools not found ... set the folder"
        if web::WEB { self.say(Sev::Info, "web", format!("SIMILERA Web: editing, waveforms, the schematic editor and the lab notebook work in the browser; synthesis, implementation, the bitstream and the board need the desktop SIMILERA ({})", web::TAKE_IT)); return; }
        let missing: Vec<String> = config::TOOLS.iter().filter(|t| **t != "openFPGALoader" && !self.cfg.tool(t).fs_exists()).map(|t| t.to_string()).collect();
        if missing.is_empty() { let b = self.cfg.bundle_dir().display().to_string(); self.say(Sev::Info, "flow", format!("Tool bundle found: {b}")); }
        else { let b = self.cfg.bundle_dir().display().to_string(); self.say(Sev::Warning, "flow", format!("Tools not found ({}) in {b}. Set the folder or the programs in Tools > Settings; the Run buttons will report the missing program.", missing.join(", "))); }
    }

    fn stamp(&self) -> String { similera_core::timeutil::now().hms() }
    fn say(&mut self, sev: Sev, tool: &str, text: String) { let t = self.stamp(); self.msgs.push(Msg::status(sev.into(), tool, text, &t)); }
    fn toast(&mut self, sev: Sev, text: impl Into<String>) {
        let text = text.into();
        if let Some(t) = self.toasts.iter_mut().find(|t| t.text == text) { t.at = Instant::now(); return; }
        self.toasts.push(Toast { text, sev, at: Instant::now(), shown: false });
    }
    /// SIMILERA Web: the answer to a click on an action that needs a desktop program: WEB-001 in Messages and a short toast.
    fn web_off(&mut self, n: web::Need) {
        let t = self.stamp(); self.msgs.push(web::msg(n, &t)); self.out_tab = OutTab::Messages;
        self.toast(Sev::Warning, format!("{}: desktop SIMILERA only (see Messages)", n.what()));
    }
    /// Messages of a class that are not suppressed (status bar and the state dump): Warning counts Important warnings too.
    fn count(&self, s: Sev) -> usize {
        let c = self.mv.f.counts(&self.msgs);
        match s { Sev::Error => c[0], Sev::Warning => c[1] + c[2], Sev::Info => c[3] }
    }
    /// S27: the status bar's count: only the messages since the start of the latest run (its run mark), so an error of an earlier run or of
    /// another project (the "run stopped" line belongs to no step and is never dropped) does not stay on the status bar.
    fn count_run(&self, s: Sev) -> usize {
        let from = self.run_marks.last().map_or(0, |m| m.0.min(self.msgs.len()));
        let c = self.mv.f.counts(&self.msgs[from..]);
        match s { Sev::Error => c[0], Sev::Warning => c[1] + c[2], Sev::Info => c[3] }
    }
    fn suppress_add(&mut self, key: String) { self.mv.f.suppressed.insert(key); self.mv.sel = None; self.save_suppressed(); }
    /// G-16: a severity rule from the row's context menu replaces an earlier rule of the same pattern and goes first
    fn rule_add(&mut self, r: messages::SevRule) { let mut v = self.mv.rules.clone(); v.retain(|x| x.pattern != r.pattern); v.insert(0, r); self.rules_set(v); }
    fn rules_set(&mut self, v: Vec<messages::SevRule>) {
        self.mv.rules = v;
        messages::apply_sev_rules(&self.mv.rules, &mut self.msgs);
        self.proj.set("severity", &messages::format_sev_rules(&self.mv.rules));
        if let Err(e) = self.proj.save_proj_file() { self.say(Sev::Error, "flow", format!("cannot save the project file: {e}")); }
    }
    fn suppress_restore(&mut self, key: &str) { self.mv.f.suppressed.remove(key); self.save_suppressed(); }
    /// The suppression list lives in similera.proj (`suppress=ID/key,...`), so it follows the project.
    fn save_suppressed(&mut self) {
        let v = messages::format_suppressed(&self.mv.f.suppressed);
        self.proj.set("suppress", &v);
        if let Err(e) = self.proj.save_proj_file() { self.say(Sev::Error, "flow", format!("cannot save the project file: {e}")); }
    }
    fn modified(&self, i: usize) -> bool { i < self.proj.docs.len() && self.proj.docs[i].text != self.proj.docs[i].saved }
    /// The recent projects every list shows (Open Project, File > Open Recent, Welcome). In Lab PC mode only those of this run: the others belong
    /// to the students who were at the PC before.
    fn recents(&self) -> Vec<String> { self.cfg.recent.iter().filter(|r| !self.cfg.lab_pc_mode || self.opened.contains(r)).cloned().collect() }
    /// The folder where new projects go: the setting, else the projects folder.
    fn new_location(&self) -> PathBuf { if self.cfg.np.location.trim().is_empty() { config::dir().join("projects") } else { PathBuf::from(self.cfg.np.location.trim()) } }
    /// The names of the files with unsaved edits.
    fn unsaved(&self) -> Vec<String> { (0..self.proj.docs.len()).filter(|&i| self.modified(i)).map(|i| self.proj.docs[i].name.clone()).collect() }
    /// A mark of the unsaved texts, 0 when everything is saved: "Don't save" holds for exactly these texts, so a later edit is asked about again.
    fn unsaved_mark(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut any = false;
        for d in self.proj.docs.iter().filter(|d| d.text != d.saved) { any = true; d.path.hash(&mut h); d.text.hash(&mut h); }
        if any { h.finish().max(1) } else { 0 }
    }

    /// S11: open files changed on disk by another program. Every 2 s (and when the window gets the focus back) the stamps are read; a changed
    /// file without unsaved edits here is reloaded, one with unsaved edits is queued for the "Reload from disk / Keep mine" question.
    /// Schematic documents are left alone (their editor keeps its own state; not handled yet).
    fn disk_tick(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused { ctx.request_repaint_after(diskwatch::PERIOD); } // egui runs a frame only on events: wake up for the next check
        if !self.disk.due(Instant::now(), focused) { return; }
        for i in 0..self.proj.docs.len() {
            if self.proj.docs[i].kind == Kind::Schematic { continue; }
            let path = self.proj.docs[i].path.clone();
            if !self.disk.changed(&path) { continue; }
            let Ok(disk) = similera_core::fsx::read_to_string(&path) else { continue };
            let d = &mut self.proj.docs[i];
            match diskwatch::decide(&d.text, &d.saved, &disk) {
                diskwatch::Decision::Same => {}
                diskwatch::Decision::Adopt => d.saved = disk,
                diskwatch::Decision::Reload => {
                    d.text = disk.clone(); d.saved = disk;
                    let n = d.name.clone();
                    self.say(Sev::Info, "flow", format!("Reloaded {n}: it was changed outside SIMILERA"));
                    self.live.touch(Instant::now()); self.invalidate();
                }
                diskwatch::Decision::Ask => if !self.disk.ask.contains(&path) { self.disk.ask.push(path) },
            }
        }
    }

    /// S11: the question for the first file in `disk.ask`; "Reload from disk" replaces the unsaved edits, "Keep mine" (or Esc) keeps them
    /// (a later Save writes them over the file).
    fn disk_ask_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.disk.ask.first().cloned() else { return };
        let Some(i) = self.proj.docs.iter().position(|d| d.path == path) else { self.disk.ask.remove(0); return };
        let name = self.proj.docs[i].name.clone();
        let p = self.p;
        let area = dlgutil::dialog_area(ctx);
        let mut pick: Option<bool> = None;
        if crate::esc_top(ctx, "File changed on disk") { pick = Some(false); }
        egui::Window::new("File changed on disk").id(egui::Id::new("File changed on disk")).collapsible(false).resizable(false).max_width(520.0)
            .constrain_to(area).anchor(Align2::CENTER_CENTER, area.center() - ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(format!("{name} was changed outside SIMILERA, and it has unsaved edits here."));
            ui.label(RichText::new(path.display().to_string()).monospace().small().color(p.dim));
            ui.label(RichText::new("Reload from disk replaces your unsaved edits with the file. Keep mine keeps them; Save then writes them over the file.").color(p.dim));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Reload from disk").clicked() { pick = Some(true); }
                if ui.button("Keep mine").clicked() { pick = Some(false); }
            });
        });
        match pick {
            Some(true) => {
                self.disk.ask.remove(0);
                match similera_core::fsx::read_to_string(&path) {
                    Ok(t) => { let d = &mut self.proj.docs[i]; d.text = t.clone(); d.saved = t; self.say(Sev::Info, "flow", format!("Reloaded {name} from disk; the unsaved edits were dropped")); self.live.touch(Instant::now()); self.invalidate(); }
                    Err(e) => { self.say(Sev::Error, "flow", format!("Cannot reload {name}: {e}")); self.toast(Sev::Error, format!("Cannot reload {name}")); }
                }
                self.disk.note(&path);
            }
            Some(false) => { self.disk.ask.remove(0); self.say(Sev::Warning, "flow", format!("{name} was changed on disk; your unsaved edits were kept (Save writes them over the file)")); }
            None => {}
        }
    }

    // ---- GS-18 S4: schematic documents and their generated Verilog

    /// Saves every modified file and the project file (as `Project::save_all`), then brings the generated `.v` of every schematic up to date
    /// (author's answer A1: the `.v` is rewritten on every save). Every save path of the shell goes through here, so a run never reads a stale `.v`.
    fn save_all_files(&mut self) -> Result<usize, String> {
        let n = self.proj.save_all()?;
        dlgutil::mark_saved(); // SIMILERA Web: an explicit save writes browser storage at once
        for i in 0..self.proj.docs.len() { if self.proj.docs[i].kind == Kind::Schematic { self.regen(i, false); } }
        Ok(n)
    }

    /// U-5: the one write path of the constraints file (the Timing Constraints tab, the `clock:` hook; the Edit Project wizard writes through the
    /// same `Project::save_doc`): stores `text` in document `i` and saves that file only, so other open files keep their unsaved changes.
    /// Implementation and the bitstream are out of date afterwards. False (and an Error in Messages) when the file could not be written.
    fn save_xdc(&mut self, i: usize, text: String) -> bool {
        if i >= self.proj.docs.len() { return false; }
        self.proj.docs[i].text = text;
        match self.proj.save_doc(i) {
            Ok(()) => { self.state[2] = None; self.state[3] = None; true }
            Err(e) => { self.say(Sev::Error, "flow", e.clone()); self.toast(Sev::Error, e); false }
        }
    }

    /// Adds the file at `path` to the project, or replaces the text of its document (both `text` and `saved`: the file on disk now holds it).
    fn upsert_doc(&mut self, path: &Path, text: &str) -> Option<usize> {
        if let Some(j) = self.proj.docs.iter().position(|d| d.path == path) { self.proj.docs[j].text = text.into(); self.proj.docs[j].saved = text.into(); return Some(j); }
        let name = path.file_name()?.to_string_lossy().to_string();
        let (lang, kind) = self.proj.classify_text(&name, text)?;
        self.proj.docs.push(Doc { name, path: path.to_path_buf(), lang, kind, text: text.into(), saved: text.into() });
        Some(self.proj.docs.len() - 1)
    }

    /// Save File: writes document `i`; a schematic's Verilog follows.
    fn save_one(&mut self, i: usize) {
        if i >= self.proj.docs.len() { return; }
        let d = &mut self.proj.docs[i];
        match similera_core::fsx::write(&d.path, &d.text) {
            Ok(_) => {
                dlgutil::mark_saved();
                d.saved = d.text.clone(); let n = d.name.clone(); let sch = d.kind == Kind::Schematic;
                self.say(Sev::Info, "flow", format!("Saved {n}")); self.toast(Sev::Info, format!("Saved {n}"));
                if sch { self.regen(i, false); self.regen_children(i); }
            }
            Err(e) => { let n = d.name.clone(); self.say(Sev::Error, "flow", format!("cannot save {n}: {e}")); self.toast(Sev::Error, format!("cannot save {n}")); }
        }
    }

    /// The rule check of schematic `i` into the Messages panel; each finding gets a number that a click maps back to the part (`sch_refs`).
    /// Findings identical to the last ones posted for this schematic are not posted again (every save of any file re-checks every schematic);
    /// returns false then.
    fn post_erc(&mut self, i: usize, erc: &[similera_core::simsch::Erc]) -> bool {
        let sig: String = erc.iter().map(|e| format!("{}:{}\n", e.id, e.text)).collect();
        if self.sch_posted.get(&i) == Some(&sig) { return false; }
        self.sch_posted.insert(i, sig);
        let name = self.proj.docs[i].name.clone();
        let t = self.stamp();
        for e in erc {
            self.sch_seq += 1;
            // the names the finding's own text does not already give
            let extra: Vec<String> = e.refs.iter().map(similera_core::simsch::ref_text).filter(|r| !e.text.contains(r.as_str())).collect();
            let refs = if extra.is_empty() { String::new() } else { format!(" ({})", extra.join(", ")) };
            let mut m = Msg::generic(e.sev, "schematic", format!("{name}: {}{refs}", e.text), &t, Some((name.clone(), self.sch_seq)), None);
            m.id = e.id.into(); m.key = e.key.into();
            self.msgs.push(m);
            if let Some(r) = e.refs.first() { self.sch_refs.insert((name.clone(), self.sch_seq), r.clone()); }
        }
        true
    }

    /// Writes the generated `.v` of schematic `i` from its saved text and adds it to the project (a design source of the flow). A `.v` that was
    /// changed by hand (on disk, or unsaved in its editor) is kept and the Overwrite/Keep question is asked (answer A4); `overwrite` is the answer.
    fn regen(&mut self, i: usize, overwrite: bool) {
        use similera_core::simsch::{self as ss, Gen};
        let (path, text, name) = { let d = &self.proj.docs[i]; (d.path.clone(), d.saved.clone(), d.name.clone()) };
        if !overwrite {
            if let Ok(d) = ss::parse(&text) {
                let vp = ss::gen_path(&path, &d);
                if let Some(j) = self.proj.docs.iter().position(|x| x.path == vp) { if self.modified(j) { self.sch_conflict = Some((i, vp, false)); return; } }
            }
        }
        match ss::generate(&path, &text, overwrite) {
            Gen::Written(p, v) => {
                self.upsert_doc(&p, &v);
                self.invalidate();
                let warn: Vec<ss::Erc> = ss::parse(&text).map(|d| ss::analyse(&d).erc).unwrap_or_default();
                self.post_erc(i, &warn);
                let vn = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                self.say(Sev::Info, "schematic", format!("Generated {vn} from {name}{}", if warn.is_empty() { String::new() } else { format!(" ({} rule-check warning(s))", warn.len()) }));
            }
            Gen::Same(p) => { if !self.proj.docs.iter().any(|d| d.path == p) { if let Ok(v) = similera_core::fsx::read_to_string(&p) { self.upsert_doc(&p, &v); } } }
            Gen::Refused(errs) => {
                if self.post_erc(i, &errs) {
                    self.say(Sev::Warning, "schematic", format!("{name}: Verilog not generated: {} rule-check error(s); an older generated file stays as it was", errs.len()));
                    self.toast(Sev::Warning, format!("{name}: fix the rule-check errors to generate its Verilog"));
                }
            }
            Gen::HandEdited { path: p, foreign } => {
                let vn = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                self.say(Sev::Warning, "schematic", format!("{vn} {}; it was not overwritten", if foreign { "was not written by SIMILERA" } else { "was changed by hand since it was generated" }));
                self.sch_conflict = Some((i, p, foreign));
            }
            Gen::Failed(e) => self.say(Sev::Error, "schematic", e),
        }
    }

    /// After Save File on schematic `i`: the generated `.v` of every schematic it places as a block, directly or through others, from their saved
    /// text (unchanged files are not rewritten), so the saved module's instances name modules that have a file.
    fn regen_children(&mut self, i: usize) {
        use similera_core::simsch as ss;
        let sheets: Vec<(usize, ss::Doc)> = (0..self.proj.docs.len()).filter(|&j| self.proj.docs[j].kind == Kind::Schematic).filter_map(|j| ss::parse(&self.proj.docs[j].saved).ok().map(|d| (j, d))).collect();
        let Some(top) = sheets.iter().find(|(j, _)| *j == i).map(|(_, d)| d.module.clone()) else { return };
        let mut todo = vec![top.clone()];
        let mut done: std::collections::HashSet<String> = std::collections::HashSet::from([top]);
        while let Some(m) = todo.pop() {
            let Some((_, d)) = sheets.iter().find(|(_, d)| d.module == m) else { continue };
            for c in ss::schematic_uses(d) {
                if !done.insert(c.clone()) { continue; }
                if let Some((j, _)) = sheets.iter().find(|(_, x)| x.module == c) { self.regen(*j, false); }
                todo.push(c);
            }
        }
    }

    /// A click on a schematic's rule-check message: true when it was one (the part is then selected in the schematic).
    fn sch_select(&mut self, file: &str, n: usize) -> Option<usize> {
        let i = self.proj.docs.iter().position(|d| d.name == file && d.kind == Kind::Schematic)?;
        if let Some(r) = self.sch_refs.get(&(file.to_string(), n)).cloned() {
            let found = self.sch_state(i).map_or(false, |st| st.select_ref(&r));
            if !found { self.toast(Sev::Warning, format!("{} is no longer in the schematic", similera_core::simsch::ref_text(&r))); }
        }
        Some(i)
    }

    /// The editor of schematic document `i`, made from its text the first time (None when the text cannot be read: SCH-008).
    fn sch_state(&mut self, i: usize) -> Option<&mut ui_simsch::State> {
        if !self.sch.contains_key(&i) {
            let d = similera_core::simsch::parse(&self.proj.docs.get(i)?.text).ok()?;
            self.sch.insert(i, ui_simsch::State::new(d));
        }
        self.sch.get_mut(&i)
    }

    /// GS-19b: after a Waveform Simulation of a schematic's module, the schematic shows the run's values. The run belongs to the saved drawing whose
    /// generated `.v` is current (the flow saved and generated before it ran); every other schematic drops values of an earlier run.
    fn sch_attach_run(&mut self, v: similera_core::vcd::Vcd) {
        use similera_core::simsch as ss;
        let v = std::sync::Arc::new(v);
        let module = self.vwf_dut.clone();
        let idx: Vec<usize> = (0..self.proj.docs.len()).filter(|&i| self.proj.docs[i].kind == Kind::Schematic).collect();
        for i in idx {
            let Ok(d) = ss::parse(&self.proj.docs[i].saved) else { continue };
            let sha = similera_core::pack::sha256_hex(self.proj.docs[i].saved.as_bytes());
            let current = module.as_deref() == Some(d.module.as_str())
                && similera_core::fsx::read_to_string(ss::gen_path(&self.proj.docs[i].path, &d)).map(|t| ss::generated_state(&t) == ss::GenState::Clean { source_sha: sha }).unwrap_or(false);
            if current { if let Some(st) = self.sch_state(i) { st.set_sim(d, v.clone()); } }
            else if let Some(st) = self.sch.get_mut(&i) { st.sim = None; }
        }
    }

    /// U-3b: reads the state of the build steps again when it is older than 2 s (`force`: now).
    fn refresh_steps(&mut self, force: bool) {
        if force || self.stepst_at.map_or(true, |t| t.elapsed().as_secs_f32() > 2.0) {
            self.stepst = stepstat::status(&self.proj, &similera_core::runlog::list_runs(&self.proj.dir)).to_vec();
            self.stepst_at = Some(Instant::now());
        }
    }
    /// A4: a step of the run starts: its usual time and that of the steps after it, from the project's earlier runs.
    fn begin_step(&mut self, s: Step) {
        self.step_t0 = Instant::now(); self.phase = "";
        let runs = similera_core::runlog::list_runs(&self.proj.dir);
        self.step_est = stepstat::usual_secs(&self.proj, &runs, s);
        let rest: Vec<Step> = self.run_plan.iter().skip_while(|x| **x != s).skip(1).copied().collect();
        self.rest_est = rest.iter().map(|x| stepstat::usual_secs(&self.proj, &runs, *x)).sum();
    }
    fn step_stat(&self, s: Step) -> Option<&stepstat::StepStat> { self.stepst.iter().find(|x| x.step == s) }
    /// G-05: what the Lab 1 checks read: the project, its runs, the constraints file in use, whether the bitstream is up to date.
    fn lab_facts(&mut self) -> similera_core::lab::Facts {
        self.refresh_steps(true);
        let bit_fresh = self.step_stat(Step::Bit).map_or(false, |x| x.fresh == stepstat::Fresh::UpToDate);
        let p = &self.proj;
        let constraints = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == similera_core::project::Kind::Constraint)).map(|d| d.path.clone());
        similera_core::lab::Facts { dir: p.dir.clone(), top: p.top.clone(), constraints, runs: similera_core::runlog::list_runs(&p.dir), bit_fresh, practice: similera_core::labrun::practice_results(&p.dir) }
    }
    /// The Flow Navigator's mark of a build step: this session's result, else the last run's while its output is up to date (U-3b).
    /// 9c: the row of the Flow Navigator to do next: the first step of the lab that has no good result yet (none while something runs).
    fn next_step(&mut self) -> Option<&'static str> {
        if self.busy() || self.proj.docs.is_empty() || project_disabled_reason(&self.proj).is_some() { return None; }
        let build = |after: &'static str| if web::WEB { None } else { Some(after) };
        match (self.nav_state(3, Step::Bit), self.nav_state(2, Step::Impl), self.nav_state(1, Step::Synth)) {
            (Some(true), ..) => return if no_load_tip(&self.proj.part).is_none() { build("Program Device") } else { None },
            (Some(false), ..) | (None, Some(true), _) => return build("Generate Bitstream"),
            (None, Some(false), _) | (None, None, Some(true)) => return build("Run Implementation"),
            (None, None, Some(false)) => return build("Run Synthesis"),
            _ => {}
        }
        if self.state[0] != Some(true) && self.proj.docs.iter().any(|d| d.kind == Kind::Sim) { return Some("Run Simulation"); }
        if !self.board_seen && self.board.map_of(&self.proj).is_some() { return Some("Board Simulation"); }
        build("Run Synthesis")
    }
    fn nav_state(&self, ix: usize, s: Step) -> Option<bool> { self.state[ix].or_else(|| self.step_stat(s).and_then(|x| x.nav_state())) }
    /// The navigator's tooltip of a build step with its status line (U-3b).
    fn nav_tip(&self, tip: &str, s: Step) -> String { match self.step_stat(s) { Some(x) => format!("{tip}\n\n{}", x.line()), None => tip.to_string() } }

    /// Tags the messages added since the last call with the step running now (None between runs); a cleared list clears the tags.
    fn sync_msg_steps(&mut self) {
        if self.msg_step.len() > self.msgs.len() { self.msg_step.clear(); }
        while self.msg_step.len() < self.msgs.len() { self.msg_step.push(self.running); }
    }
    /// Removes the earlier messages of these steps (a new run replaces them; Settings > Flow can keep them), and moves the run marks so that
    /// each still starts at its first kept message.
    fn drop_step_msgs(&mut self, steps: &[Step]) {
        self.sync_msg_steps();
        if drop_tagged(&mut self.msgs, &mut self.msg_step, &mut self.run_marks, steps) { self.mv.sel = None; }
    }

    fn invalidate(&mut self) { self.state[1] = None; self.state[2] = None; self.state[3] = None; }
    /// Hands the schematic its Settings entries (start level, wheel, wires, cluster cap).
    /// The live options of Board Simulation from the settings.
    fn apply_board_cfg(&mut self) { self.board.sim.live_refresh = self.cfg.live_refresh; self.board.sim.live_low_prio = self.cfg.live_low_prio; self.board.sim.wave_coarse = self.cfg.board_wave_coarse; self.board.sim.fast = self.cfg.board_fast; self.board.sim.keys = self.cfg.board_keys; self.board.sim.all_parts = self.cfg.board_all_parts; self.board.sim.strip = self.cfg.board_strip; self.board.sim.arrows_ps2 = self.cfg.board_arrows_ps2; self.board.sim.engine = similera_core::boardsim::Engine::from_key(&self.cfg.board_engine); }
    fn apply_schem_cfg(&mut self) { let c = &self.cfg; self.schem.apply_settings(&c.schem_detail, c.schem_wheel_scroll, c.schem_all_wires, c.schem_cluster_cap); }

    /// Tool paths: the bundle layout of the core, with the per-tool overrides of Settings applied on top.
    fn tools(&self) -> similera_core::bundle::Tools {
        let mut t = similera_core::bundle::Tools::from_bundle(&self.cfg.bundle_dir());
        t.yosys = self.cfg.tool("yosys"); t.iverilog = self.cfg.tool("iverilog"); t.vvp = self.cfg.tool("vvp");
        t.nextpnr = self.cfg.tool("nextpnr"); t.fpga_as = self.cfg.tool("fpga-as"); t.loader = self.cfg.tool("openFPGALoader");
        t
    }

    /// The flow settings come from the core (`Cfg::from_project`); only the generated waveform testbench is a GUI matter.
    fn flow_cfg(&self, step: Step) -> flow::Cfg {
        let mut c = flow::Cfg::from_project_at(&self.proj, &self.tools(), self.cfg.level());
        c.sim_limits = similera_core::simcheck::Limits::from_project(&self.proj, self.cfg.sim_timeout_s);
        if step == Step::Vwf {
            let _ = similera_core::fsx::create_dir_all(&c.build);
            let f = c.build.join("vwf_tb.sv");
            let dut = self.vwf_dut.clone().unwrap_or_else(|| self.proj.top.clone());
            let _ = similera_core::fsx::write(&f, self.wave.to_testbench(&dut, &c.build.join("vwf.vcd").display().to_string().replace('\\', "/")));
            c.vwf_tb = Some(f);
        }
        c
    }
    /// A flow run or a lint run is going on.
    fn busy(&self) -> bool { self.job.is_some() || self.lint_job.is_some() || self.net.running() }

    /// Options of a Check Environment run: the tool paths with the Settings overrides, the open project and the renderer name; the board is asked too.
    fn doctor_opts(&self) -> similera_core::doctor::Opts {
        similera_core::doctor::Opts { bundle: None, tools: Some(self.tools()), project: Some(self.proj.dir.clone()), probe_board: !self.hw.busy(), renderer: self.renderer.clone(), loader_backend: self.cfg.backend() }
    }

    /// What a click on a flow step does: with "Run lint automatically before synthesis" on and synthesis in the run, lint goes first and the run follows when it
    /// has finished (never blocked by it); otherwise the run starts at once.
    fn request_run(&mut self, ctx: &egui::Context, target: Step) {
        if self.busy() { return; }
        if lint_gate::lint_first(self.cfg.lint_auto, &lint_gate::plan_steps(target, &self.state)) {
            if self.start_lint("Lint before synthesis started (Settings > Flow)") { self.lint_pending = Some(target); return; }
        }
        self.start_run(ctx, target);
    }

    /// Saves the open files (lint reads the files on disk, like the flow) and starts the lint job. False when saving failed.
    fn start_lint(&mut self, note: &str) -> bool {
        if self.lint_job.is_some() { return false; }
        match self.save_all_files() { Ok(n) if n > 0 => self.say(Sev::Info, "lint", format!("Saved {n} modified file(s) before the check")), Ok(_) => {}, Err(e) => { self.say(Sev::Error, "lint", e); return false; } }
        self.out_tab = OutTab::Messages;
        self.say(Sev::Info, "lint", note.to_string());
        self.lint_job = Some(similera_core::lint::start(self.proj.dir.clone(), self.tools()));
        true
    }

    fn start_run(&mut self, ctx: &egui::Context, target: Step) {
        if self.job.is_some() { return; }
        match self.save_all_files() { Ok(n) if n > 0 => self.say(Sev::Info, "flow", format!("Saved {n} modified file(s) before the run")), Ok(_) => {}, Err(e) => { self.say(Sev::Error, "flow", e); return; } }
        // GS-17 (DAT-005): the part's X-Ray data and chip database must be installed before any tool starts
        if matches!(target, Step::Impl | Step::Bit) {
            if let Err(e) = similera_core::datapack::part_gate(&self.tools(), &self.proj.part) {
                let t = self.stamp(); self.msgs.push(e.to_msg(&t)); self.out_tab = OutTab::Messages;
                self.toast(Sev::Error, format!("{}: part data not installed (Settings > Device data)", e.id)); return;
            }
        }
        let steps = lint_gate::plan_steps(target, &self.state);
        let cfg = self.flow_cfg(target);
        self.markers.clear();
        if !self.cfg.msgs_keep { self.drop_step_msgs(&steps); }
        let t = self.stamp();
        self.run_marks.push((self.msgs.len(), None)); self.mark_pending = true; self.mark_prev = consoles::Consoles::latest_run_id(&self.proj.dir);
        // a pin table that was changed but not written is not in this run
        if self.pins.dirty && steps.iter().any(|s| matches!(s, Step::Synth | Step::Impl | Step::Bit)) {
            self.say(Sev::Warning, "flow", "Pin Assignment has changes that are not written yet: this run uses the pin file as it is (Write constraints in Pin Assignment saves them)".into());
        }
        self.steps_done = 0; self.cancelled = false; self.run_plan = steps.clone(); self.phase = "";
        let notify: flow::Notify = { let c = ctx.clone(); std::sync::Arc::new(move || c.request_repaint()) };
        // SIMILERA Web: the run goes to the simulation Worker (core::webclient); the page never runs a tool (web_need lets only Sim and Vwf through)
        #[cfg(target_arch = "wasm32")]
        {
            // the Worker sends its events when the run ends: the status bar and the navigator show the step from now on
            self.sync_msg_steps();
            self.running = steps.first().copied();
            if let Some(st) = self.running { self.begin_step(st); }
            self.job = Some(similera_core::webclient::start(notify, steps, cfg));
        }
        #[cfg(not(target_arch = "wasm32"))]
        { self.job = Some(flow::start(notify, steps, cfg)); }
        self.run_started = Instant::now();
    }

    /// N-06: starts the check while typing after a pause (on a copy with the editor's text; nothing is saved) and takes its result.
    /// N-05: loads the Device view (the placed design of the last implementation and the part's tile grid) on a thread.
    fn start_device(&mut self, ctx: &egui::Context) {
        let t = self.tools();
        self.dev.start(ctx, self.proj.dir.clone(), self.proj.top.clone(), self.proj.part.clone(), t.prjxray.clone(), t.nextpnr.clone());
    }

    fn live_tick(&mut self, ctx: &egui::Context) {
        match self.live.tick(Instant::now(), self.cfg.live_check && !web::WEB) {   // SIMILERA Web: the check while typing needs Yosys
            live_check::Tick::Idle => {}
            live_check::Tick::Wait(d) => ctx.request_repaint_after(d),
            live_check::Tick::Start => {
                let docs: Vec<(String, String)> = self.proj.docs.iter().map(|d| (d.name.clone(), d.text.clone())).collect();
                self.live.begin(similera_core::lint::start_live(self.proj.dir.clone(), docs, self.proj.proj_text(), self.tools()));
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
    }

    fn poll(&mut self) {
        // G-16: the project's severity rules on every message (idempotent; cheap next to drawing the list)
        messages::apply_sev_rules(&self.mv.rules, &mut self.msgs);
        for m in self.hw.poll() { self.msgs.push(m); }
        if let Some((ok, note)) = self.dev.poll() { self.say(if ok { Sev::Info } else { Sev::Warning }, "device", note); }
        // a finished post-synthesis functional simulation: its messages (SIM-nnn) go to the Messages list, a toast says what it found
        if let Some(f) = self.net.poll() { for m in f.msgs { self.msgs.push(m); } self.toast(f.level, f.toast); }
        // a finished lint run: its findings go to the Messages list; the flow run that waited for it starts next, whatever the findings or a lint failure
        if let Some(res) = self.lint_job.as_ref().and_then(lint_gate::try_take) {
            let cancelled = self.lint_job.as_ref().map_or(false, |j| j.cancel.load(std::sync::atomic::Ordering::Relaxed));
            self.lint_job = None;
            let d = lint_gate::finish(&mut self.msgs, res, self.lint_pending.take(), cancelled);
            self.mv.f.only_tool = None;
            for (sev, text) in d.notes { self.say(sev, "lint", text); }
            if let Some((sev, text)) = d.toast { self.toast(sev, text); }
            if let Some(step) = d.continue_with { self.acts.push(Act::RunNoLint(step)); }
        }
        let mut done = None;
        let mut evs = vec![];
        if let Some(j) = &self.job { while let Ok(e) = j.rx.try_recv() { evs.push(e); } }
        if self.mark_pending && !evs.is_empty() {
            if let Some(id) = consoles::Consoles::latest_run_id(&self.proj.dir) { if Some(&id) != self.mark_prev.as_ref() { if let Some(l) = self.run_marks.last_mut() { l.1 = Some(id); } self.mark_pending = false; } }
        }
        for e in evs {
            match e {
                Event::Line { tool, sev, text, promote, loc } => {
                    if let Some(ph) = stepstat::phase_of(&tool, &text) { self.phase = ph; }
                    let t = self.stamp();
                    if let (Some((f, l)), true) = (&loc, sev != Sev::Info) { self.markers.push((f.clone(), *l, sev)); }
                    if promote || sev != Sev::Info {
                        // the project folder is noise in a message: show file names relative to it
                        let d = self.proj.dir.display().to_string();
                        let text = text.replace(&format!("{d}\\"), "").replace(&format!("{}/", d.replace('\\', "/")), "");
                        // a message whose text the core rewrote for students keeps the tool's line at its end (YOS-009 "... (Yosys said: <line>)")
                        let dup = self.msgs.last().map_or(false, |l| l.tool == tool && (l.text == text.trim() || l.text.ends_with(&format!("(Yosys said: {})", text.trim()))));
                        // a line the pattern table did not claim (Event::Msg came first if it had): Warning and Error lines still reach the panel, as GEN-001
                        if !dup && sev != Sev::Info { self.msgs.push(Msg::generic(sev.into(), &tool, text.trim().to_string(), &t, loc, None)); }
                    }
                }
                Event::Started(s) => { self.outcome = None; self.sync_msg_steps(); self.running = Some(s); self.begin_step(s); self.state[step_ix(s)] = None; self.say(Sev::Info, "flow", format!("{} started", s.title())); }
                Event::Finished { step, ok, secs } => {
                    self.sync_msg_steps();
                    self.state[step_ix(step)] = if step == Step::Sim { self.sim_mark(ok) } else { Some(ok) };
                    self.stepst_at = None;
                    self.lab.poke();
                    self.steps_done += 1;
                    let word = if ok { "completed" } else if self.cancelled { "stopped" } else { "failed" };
                    self.say(if ok { Sev::Info } else if self.cancelled { Sev::Warning } else { Sev::Error }, "flow", format!("{} {} in {:.1} s", step.title(), word, secs));
                    if ok { self.after_step(step); }
                }
                Event::Msg(mut m) => {
                    // the project folder is noise in a message: show file names relative to it
                    let d = self.proj.dir.display().to_string();
                    m.text = m.text.replace(&format!("{d}\\"), "").replace(&format!("{}/", d.replace('\\', "/")), "");
                    self.msgs.push(m);
                }
                Event::Report(r) => { self.report = Some(r); }
                Event::Cells(c) => { self.cells = c; }
                Event::Done { ok } => { done = Some(ok); }
            }
        }
        if let Some(ok) = done {
            let last = self.running;
            self.outcome = last.filter(|_| !self.cancelled).map(|s| (s, ok));
            self.sync_msg_steps(); self.job = None; self.running = None;
            self.rep.reload(&self.proj.dir);
            if self.cancelled { self.say(Sev::Warning, "flow", "Run cancelled".into()); self.toast(Sev::Warning, "Run cancelled"); }
            else if !ok { self.say(Sev::Error, "flow", "The run stopped at the first failing step".into()); self.toast(Sev::Error, format!("{} failed: see Messages", last.map_or("Run", |s| s.title()))); }
            else if let Some(m) = self.tb_summary().cloned() {
                // G-02: Run Simulation ends with the testbench's verdict, not only "completed"
                let (sev, word) = match m.key.as_str() { "tb-summary-fail" => (Sev::Warning, "testbench FAILED"), "tb-summary-pass" => (Sev::Info, "testbench PASSED"), _ => (Sev::Info, "testbench made no checks") };
                self.toast(sev, format!("{} completed: {word} (see Messages)", last.map_or("Run", |s| s.title())));
            }
            else { self.toast(Sev::Info, format!("{} completed", last.map_or("Run", |s| s.title()))); }
            if test_hook("SIMILERA_DEMO").map_or(false, |v| v.contains("log")) { self.out_tab = OutTab::Consoles; }
        }
    }

    fn after_step(&mut self, step: Step) {
        let build = self.proj.dir.join("build");
        match step {
            Step::Sim => {
                // the newest .vcd of the build folder (the testbench may write its own dump file)
                let newest = [build.clone(), self.proj.dir.clone()].iter().filter_map(|d| similera_core::fsx::read_dir(d).ok()).flatten().filter_map(|e| e.ok()).filter(|e| e.path().extension().map_or(false, |x| x == "vcd")).max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
                if let Some(f) = newest {
                    match similera_core::fsx::read_to_string(f.path()).map_err(|e| e.to_string()).and_then(|t| vcd::parse(&t)) {
                        Ok(v) => {
                            let m = self.simwave.load_vcd(&v); self.say(Sev::Info, "sim", format!("{} ({})", m, f.file_name().to_string_lossy()));
                            // G-04: enum-typed signals show their names; the design's enum signals (an FSM state inside the dut) are added as rows
                            let texts: Vec<&str> = self.proj.docs.iter().filter(|d| d.path.extension().map_or(false, |e| ["v", "sv", "svh", "vh"].iter().any(|x| e.eq_ignore_ascii_case(x)))).map(|d| d.text.as_str()).collect();
                            let info = similera_core::enums::scan(&texts);
                            if !info.is_empty() {
                                let (named, added) = self.simwave.apply_enums(&info, 8);
                                if named + added.len() > 0 { self.say(Sev::Info, "sim", format!("Enum names shown for {} signal(s){}", named + added.len(), if added.is_empty() { String::new() } else { format!("; added from inside the design: {}", added.join(", ")) })); }
                            }
                            self.acts.push(Act::ShowSim);
                        }
                        Err(e) => self.say(Sev::Warning, "sim", format!("simulation ran but its dump could not be read: {e}")),
                    }
                } else { self.say(Sev::Info, "sim", "No .vcd file was produced; the testbench has no $dumpvars".into()); }
            }
            Step::Vwf => {
                match similera_core::fsx::read_to_string(build.join("vwf.vcd")).map_err(|e| e.to_string()).and_then(|t| vcd::parse(&t)) {
                    Ok(v) => { let n = self.wave.apply_outputs(&v); self.say(Sev::Info, "sim", format!("Waveform simulation: {n} output trace(s) filled")); self.sch_attach_run(v); self.acts.push(Act::ShowWave); }
                    Err(e) => self.say(Sev::Error, "sim", format!("no results: {e}")),
                }
            }
            _ => {}
        }
    }

    /// Rule R-1 (GS-15): where a request to show document `i` opens (a click on a message, a Build Log link, a Lint or Reports jump, a double-click in Sources, Open
    /// Project, a new file). (1) If a view of the document is open in some pane, that view is focused: the one in the focused pane first, then the one the user works
    /// in, then the first. (2) Otherwise the document opens as `Editor(i)` in the last-active central pane (the pane that held the focus last; the first central pane if
    /// that one is gone). (3) A request never creates a pane. Returns the view that now shows the document (document, view number; 0 = the first view).
    fn open_doc(&mut self, dock: &mut DockState<Tab>, i: usize) -> (usize, u8) {
        self.sel_src = i;
        self.active_doc = i;
        let at = docviews::open_target(dock, i, self.active_view, self.last_central);
        let tab = docviews::apply_open(dock, i, at);
        self.active_view = (i, if let Tab::EditorView(_, n) = tab { n } else { 0 });
        self.last_central = Some(tab);
        self.active_view
    }

    fn state_text(&self, dock: &DockState<Tab>) -> String {
        let docs: Vec<String> = self.proj.docs.iter().map(|d| format!("{}{}:{}", d.name, if d.text != d.saved { "*" } else { "" }, d.text.len())).collect();
        let tabs: Vec<String> = dock.iter_all_tabs().map(|(_, t)| match t { Tab::Welcome => "Welcome".into(), Tab::Flow => "Flow".into(), Tab::Sources => "Sources".into(), Tab::Properties => "Properties".into(), Tab::Editor(i) => format!("Editor{i}"), Tab::EditorView(i, n) => format!("EditorView{i}.{n}"), Tab::Waveform => "Waveform".into(), Tab::SimView => "SimView".into(), Tab::Output => "Output".into(), Tab::Pins => "Pins".into(), Tab::Hardware => "Hardware".into(), Tab::Schematic => "Schematic".into(), Tab::NetCompare => "NetCompare".into(), Tab::Board => "Board".into(), Tab::Serial => "Serial".into(), Tab::Device => "Device".into(), Tab::Fsm => "Fsm".into(), Tab::Mem => "Mem".into(), Tab::Timing => "Timing".into(), Tab::Cov => "Cov".into(), Tab::Cause => "Cause".into(), Tab::Readme => "Readme".into(), Tab::Lab => "Lab".into(), Tab::LabPage => "LabPage".into(), Tab::Bread => "Bread".into() }).collect();
        // GS-15 state for the scripted checks: the central panes with their rectangles in points (F = the pane with the focus), the view the user works in, the last toast, the theme
        let rects: Vec<String> = dock.iter_leaves().filter(|(_, l)| l.tabs.iter().any(docviews::is_central) && l.rect.is_finite())
            .map(|(p, l)| format!("{}:{:.0}:{:.0}:{:.0}:{:.0}", if dock.focused_leaf() == Some(p) { "F" } else { "-" }, l.rect.min.x, l.rect.min.y, l.rect.max.x, l.rect.max.y)).collect();
        let toast = self.toasts.last().map_or("-".to_string(), |t| t.text.replace(' ', "_"));
        let a = self.p.accent;
        // GS-18 S4: the schematic document the user works in, the pending Overwrite/Keep question, the SCH-* message ids
        let simsch = self.sch.get(&self.active_doc).map_or("-".to_string(), |st| st.debug().replace(' ', ";"));
        let sch = format!("vwf_dut={} simsch={simsch} sch_conflict={} sch_msgs={}", self.vwf_dut.as_deref().unwrap_or("-"),self.sch_conflict.as_ref().map_or("-".to_string(), |c| c.1.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()), self.msgs.iter().filter(|m| m.id.starts_with("SCH-")).map(|m| m.id.clone()).collect::<Vec<_>>().join(","));
        let split = format!("{} {} {} {} {} {} {} {sch} schem={} central_panes={}central_w={:.0} central_rects=[{}] active_view={}.{} last_central={:?} undo_owner={} toast={} theme={} accent=#{:02x}{:02x}{:02x} split_view={} sim_msgs={}", self.live.state(), self.dev.debug(), self.fsm.debug(), self.mem.debug(), self.timing.debug(), self.cov.debug(), self.cause.debug(), self.schem.debug().replace(' ', ";"), docviews::central_leaves(dock), docviews::central_width(dock), rects.join(","), self.active_view.0, self.active_view.1, self.last_central, self.undo.owner_of(self.active_view.0).map_or("-".to_string(), |_| "set".to_string()), toast, self.p.id, a.r(), a.g(), a.b(), self.cfg.split_view, self.msgs.iter().filter(|m| m.id.starts_with("SIM-") || m.id.starts_with("ICV-")).map(|m| if m.id == "ICV-004" { format!("{}:{}", m.id, m.key) } else { m.id.clone() }).collect::<Vec<_>>().join(","));
        format!("{split} dbl={} in={:?} ptr={} project={} top={} docs=[{}] active_doc={} cur={:?} find={}/{} theme_dark={} scale={} ppp={} msgs={} errors={} job={} markers={} tabs=[{}] ribbon_h={:.1} dock_h={:.1} ribbon_collapsed={} ribbon_overlay={} editor_pt={:.2} doc_open={} doc_rows={} doc_running={} step_help={} verbosity={} editor_font={} font_fallback={} log_scale={:.2}\n{}\n{}\n",
            self.dbg_dbl, self.dbg_in, self.dbg_pos, self.proj.name, self.proj.top, docs.join(" "), self.active_doc, self.cur, self.find.open, self.find.text, self.p.dark, self.cfg.ui_scale, self.ppp, self.msgs.len(), self.count(Sev::Error), self.job.is_some(), self.markers.len(), tabs.join(","), self.ribbon_h, self.dock_h, self.cfg.ribbon_collapsed, self.ribbon_overlay, self.cfg.editor_pt,
            self.doc.open, self.doc.checks.len(), self.doc.running, self.step_help.as_deref().unwrap_or("-"), self.cfg.verbosity,
            if self.cfg.editor_font.is_empty() { "default".to_string() } else { self.cfg.editor_font.replace(' ', "_") }, fonts::fallback_active(), fonts::log_scale_for(&self.cfg),
            self.wave.state_line() + "\n" + &self.con.state_line() + " " + &self.clock.state_line() + " " + &self.ep.debug() + " " + &self.truth.state_line() + " " + &format!("maxed={}", self.maxed.as_ref().map_or("-".to_string(), tab_title)) + " " + &self.net.state_line() + " " + &self.data.state_line() + " " + &self.board.state_line() + " " + &self.bread.state_line(), self.simwave.state_line())
    }
}
/// GS-13 item 7: the wave style is one setting for the waveform editor and the simulation view (`wave::share_style`); a change made in either one is
/// copied to the other and saved with the settings (`wave_grid`).
fn share_wave_style(ctx: &egui::Context, s: &mut Shell, from_sim: bool) {
    let id = egui::Id::new("wave_style_last");
    let mut last: String = ctx.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| s.wave.style_text());
    let mut changed = if from_sim { wave::share_style(&mut last, &s.simwave, &mut s.wave) } else { wave::share_style(&mut last, &s.wave, &mut s.simwave) };
    // U-7: the netlist compare view has the same style. Its text is copied back only when it differs from what this function last gave it (its
    // own Style... dialog changed it); its first, default style never overrides the shared one (the style from gui.cfg).
    let nid = egui::Id::new("wave_style_last_net");
    let given: Option<String> = ctx.data(|d| d.get_temp::<String>(nid));
    let nt = s.net.wave.style_text();
    if !changed && given.as_ref().map_or(false, |g| *g != nt) && nt != last { s.wave.apply_style_text(&nt); s.simwave.apply_style_text(&nt); last = nt; changed = true; }
    if s.net.wave.style_text() != last { s.net.wave.apply_style_text(&last); }
    ctx.data_mut(|d| d.insert_temp(nid, last.clone()));
    ctx.data_mut(|d| d.insert_temp(id, last));
    if changed { s.cfg.wave_grid = s.wave.grid_text(); s.settings_dirty = true; }
}

/// G-11 (W1): cursor A of the waveform views with Link on follows the one that was moved (`wave::link_cursors`); the other views are drawn
/// again so that they show it at once.
fn link_wave_cursors(ctx: &egui::Context, s: &mut Shell) {
    let id = egui::Id::new("wave_link_last");
    let mut last: Option<f32> = ctx.data(|d| d.get_temp::<Option<f32>>(id)).flatten();
    if wave::link_cursors(&mut [&mut s.wave, &mut s.simwave, &mut s.net.wave], &mut last) { ctx.request_repaint(); }
    ctx.data_mut(|d| d.insert_temp(id, last));
}

/// Esc closes the topmost floating window (each window starts its frame with `let mut open = !esc_top(ctx, "<title>")`): true when Escape was
/// pressed this frame, no popup or menu is open, and the window titled `title` is the topmost window layer.
pub fn esc_top(ctx: &egui::Context, title: &str) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Escape))
        && ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(egui::LayerId::new(egui::Order::Middle, egui::Id::new(title)))
}

// ------------------------------------------------------------------------------------------------------------- tab contents

struct View<'a> { s: &'a mut Shell }

impl<'a> TabViewer for View<'a> {
    type Tab = Tab;
    fn id(&mut self, t: &mut Tab) -> egui::Id {
        if let Tab::EditorView(i, n) = t { return egui::Id::new(("tabv", *i, *n)); }
        egui::Id::new(("tab", match t { Tab::Flow => 100, Tab::Sources => 101, Tab::Properties => 102, Tab::Waveform => 103, Tab::Output => 104, Tab::Welcome => 105, Tab::SimView => 106, Tab::Pins => 107, Tab::Hardware => 108, Tab::Schematic => 109, Tab::NetCompare => 110, Tab::Board => 111, Tab::Serial => 112, Tab::Device => 113, Tab::Fsm => 114, Tab::Mem => 115, Tab::Timing => 116, Tab::Cov => 117, Tab::Cause => 118, Tab::Readme => 119, Tab::Lab => 120, Tab::LabPage => 121, Tab::Bread => 122, Tab::Editor(i) => 200 + *i, Tab::EditorView(..) => 0 }))
    }
    fn title(&mut self, t: &mut Tab) -> egui::WidgetText {
        match t {
            Tab::Flow => "Flow Navigator".into(), Tab::Sources => "Sources".into(), Tab::Properties => "Properties".into(), Tab::Waveform => "Waveform".into(), Tab::Output => "Output".into(),
            Tab::Welcome => "Welcome".into(), Tab::SimView => "Simulation".into(), Tab::Pins => "Pin Assignment".into(), Tab::Hardware => "Hardware".into(), Tab::Schematic => "Schematic".into(), Tab::NetCompare => "Compare RTL vs netlist".into(), Tab::Board => "Board Simulation".into(), Tab::Serial => "Serial Monitor (Simulation)".into(), Tab::Device => "Device".into(), Tab::Fsm => "State Machines".into(), Tab::Mem => "Memory".into(), Tab::Timing => "Timing Constraints".into(), Tab::Cov => "Coverage".into(), Tab::Cause => "Cause".into(), Tab::Readme => "README.md (read-only)".into(), Tab::Lab => "Lab 1".into(), Tab::LabPage => "Lab 1 (page)".into(), Tab::Bread => "Breadboard".into(),
            Tab::Editor(i) => { let n = self.s.proj.docs.get(*i).map_or("?", |d| d.name.as_str()); format!("{}{}", n, if self.s.modified(*i) { "  \u{2022}" } else { "" }).into() }
            // the second and later views of a document: the same name with the view number, and the same unsaved marker (the marker belongs to the document)
            Tab::EditorView(i, v) => { let n = self.s.proj.docs.get(*i).map_or("?", |d| d.name.as_str()); format!("{} [{}]{}", n, *v as usize + 1, if self.s.modified(*i) { "  \u{2022}" } else { "" }).into() }
        }
    }
    fn is_closeable(&self, t: &Tab) -> bool { matches!(t, Tab::Editor(_) | Tab::EditorView(..) | Tab::Welcome | Tab::SimView | Tab::Pins | Tab::Hardware | Tab::Schematic | Tab::NetCompare | Tab::Board | Tab::Serial | Tab::Device | Tab::Fsm | Tab::Mem | Tab::Timing | Tab::Cov | Tab::Cause | Tab::Readme | Tab::Lab | Tab::LabPage | Tab::Bread) }
    /// A close request (the x of a tab) goes through the shell, which removes the tab by rebuilding the tree (docviews::close_tab): egui_dock's own removal can corrupt the tree.
    fn on_close(&mut self, t: &mut Tab) -> egui_dock::tab_viewer::OnCloseResponse { self.s.acts.push(Act::CloseTab(*t)); egui_dock::tab_viewer::OnCloseResponse::Ignore }
    /// Right-click on a tab (GS-15): Split right, Split down, Move to other pane, Close. Only for the kinds that can be split; the side-pane kinds and Welcome have no menu.
    fn context_menu(&mut self, ui: &mut Ui, t: &mut Tab, _path: egui_dock::NodePath) {
        let tab = *t;
        // U-8a: every tab can maximize its pane
        if ui.add(egui::Button::new("Maximize Pane").shortcut_text("Ctrl+Shift+M")).on_hover_text("Show this tab alone in the main area; Restore Panes (or Ctrl+Shift+M) brings the panes back").clicked() { self.s.acts.push(Act::MaxPane(Some(tab))); ui.close(); }
        if !self.s.cfg.split_view || !docviews::can_split(&tab) { return; }
        ui.separator();
        if ui.add(egui::Button::new("Split right").shortcut_text("Ctrl+\\")).on_hover_text("Show this tab beside the current pane: a second view of the same file, or the waveform next to the source").clicked() { self.s.acts.push(Act::Split(tab, true)); ui.close(); }
        if ui.button("Split down").on_hover_text("Show this tab below the current pane").clicked() { self.s.acts.push(Act::Split(tab, false)); ui.close(); }
        if ui.add_enabled(self.s.central_n >= 2, egui::Button::new("Move to other pane")).on_hover_text("Move this tab to the other central pane").clicked() { self.s.acts.push(Act::MoveToOther(tab)); ui.close(); }
        // egui_dock adds its own "Close" (through on_close above) after these items; its "Eject" (a floating window) is switched off by allowed_in_windows
    }
    /// U-8a: a double-click on a tab maximizes its pane.
    fn on_tab_button(&mut self, t: &mut Tab, r: &egui::Response) {
        if r.double_clicked() { self.s.acts.push(Act::MaxPane(Some(*t))); }
        self.s.tab_rects.push(r.interact_rect);
        guide::anchor(&r.ctx, || format!("tab:{}", tab_title(t)), r.interact_rect);
    }
    /// No floating windows: the layout code (docks.rs, docviews.rs) works on the main surface only, so a tab can neither be ejected nor dropped outside as a window.
    fn allowed_in_windows(&self, _t: &mut Tab) -> bool { false }
    fn clear_background(&self, _t: &Tab) -> bool { false }
    fn scroll_bars(&self, _t: &Tab) -> [bool; 2] { [false, false] }
    fn ui(&mut self, ui: &mut Ui, t: &mut Tab) {
        let tab = *t;
        let s = &mut *self.s;
        let p = s.p;
        ui.visuals_mut().override_text_color = Some(p.text);
        let rect = ui.available_rect_before_wrap();
        let bg = match tab { Tab::Editor(_) | Tab::EditorView(..) | Tab::Waveform | Tab::Output | Tab::SimView | Tab::Welcome | Tab::Schematic | Tab::NetCompare | Tab::Board | Tab::Serial | Tab::Device | Tab::Fsm | Tab::Mem | Tab::Timing | Tab::Cov | Tab::Readme | Tab::LabPage | Tab::Bread => p.editor, _ => p.panel };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        // review F8: panes of text and tables do not touch the edge
        let pad = matches!(tab, Tab::Cov | Tab::Mem | Tab::Fsm | Tab::Timing | Tab::Pins | Tab::Hardware | Tab::Board | Tab::Cause);
        let inner = if pad { Rect::from_min_max(rect.min + vec2(8.0, 4.0), pos2(rect.right() - 4.0, rect.bottom())) } else { rect };
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(inner).id_salt("pane"));
        match tab {
            Tab::Welcome => welcome(ui, s),
            Tab::Readme => readme_panel(ui, s),
            // G-05: the checks read the project every 2 s (and at once after a step), not every frame
            Tab::Lab => {
                if s.lab.due(&s.proj.dir) { let f = s.lab_facts(); s.lab.refresh(&f); }
                // report 76 fix c: no code while files are unsaved
                let unsaved = (0..s.proj.docs.len()).any(|i| s.modified(i));
                if unsaved && !s.lab.sub.code.is_empty() { s.lab.update_code(true, Some(true)); }
                if !unsaved && s.lab.sub.why_no_code.starts_with("no code: save") { s.lab.poke(); }
                if let Some(replace) = s.lab.sub.save_then.take() { s.acts.push(Act::SaveAll); s.acts.push(Act::LabSubmit(replace)); }
                if let Some(files) = s.lab.sub.clear.take() { s.acts.push(Act::LabClear(files)); }
                let top = (!s.proj.dir.as_os_str().is_empty()).then(|| s.proj.top.clone());
                let instr = s.cfg.lab_instructor;
                s.lab.session = if s.cfg.lab_pc_mode { s.labpc.ids.clone() } else { String::new() };
                // Check Lab runs the bundled Icarus (or the tools of Settings)
                { let t = s.tools(); s.lab.sim_tools = Some((t.iverilog, t.vvp)); }
                s.lab.unsaved = unsaved;
                if s.lab.checklab_save { s.lab.checklab_save = false; s.acts.push(Act::SaveAll); }
                let lab_pc = s.cfg.lab_pc_mode;
                match lab1::panel(ui, &p, &mut s.lab, top.as_deref(), instr, lab_pc) {
                    lab1::Out::ShowPage => s.acts.push(Act::LabPage),
                    lab1::Out::Info(t) => s.toast(Sev::Info, &t), lab1::Out::None => {}
                    lab1::Out::OpenFile(f) => match s.proj.docs.iter().position(|d| d.name.eq_ignore_ascii_case(&f)) { Some(i) => s.acts.push(Act::Open(i)), None => s.toast(Sev::Warning, format!("{f} is not a source of the project (Project > Add Sources)")) },
                }
            }
            Tab::LabPage => { if s.lab.due(&s.proj.dir) && !s.proj.dir.as_os_str().is_empty() { let f = s.lab_facts(); s.lab.refresh(&f); } let l = s.lab.lab.clone(); lab1::page(ui, &p, &l) }
            Tab::Flow => flow_nav(ui, s),
            Tab::Sources => sources_panel(ui, s),
            Tab::Properties => properties_panel(ui, s),
            Tab::Editor(i) => { if i < s.proj.docs.len() { if s.proj.docs[i].kind == Kind::Schematic { simsch_panel(ui, s, i) } else { editor_panel(ui, s, i, 0) } } }
            Tab::EditorView(i, n) => { if i < s.proj.docs.len() { if s.proj.docs[i].kind == Kind::Schematic { ui.label(RichText::new("A schematic has one view: use its first tab.").color(p.dim)); } else { editor_panel(ui, s, i, n) } } }
            Tab::Waveform => { s.wave.big = s.maxed == Some(Tab::Waveform); let r = s.wave.ui(ui, &p); wave_reqs(s, r, false); let gt = s.wave.grid_text(); if gt != s.cfg.wave_grid { s.cfg.wave_grid = gt; s.settings_dirty = true; } let ct = s.wave.hidden_cursors_text(); if ct != s.cfg.wave_cursors { s.cfg.wave_cursors = ct; s.settings_dirty = true; } share_wave_style(ui.ctx(), s, false); link_wave_cursors(ui.ctx(), s); }
            Tab::SimView => { s.simwave.big = s.maxed == Some(Tab::SimView); let r = s.simwave.ui(ui, &p); wave_reqs(s, r, true); share_wave_style(ui.ctx(), s, true); link_wave_cursors(ui.ctx(), s); }
            Tab::NetCompare => { s.net.wave.big = s.maxed == Some(Tab::NetCompare); let can = !s.busy(); let o = s.net.ui(ui, &p, can); if o.run { s.acts.push(Act::SimNet(None)); } if o.stop { s.net.cancel(); } net_reqs(s, o.reqs); share_wave_style(ui.ctx(), s, true); link_wave_cursors(ui.ctx(), s); }
            Tab::Cause => { let o = s.cause.ui(ui, &p, s.simwave.vcd_src.as_ref()); if let Some((f, l)) = o.jump { s.acts.push(Act::Jump(f, l)); } if let Some((v, t)) = o.ask { s.acts.push(Act::Why(v, t, true)); } }
            Tab::Cov => { let tools = s.tools(); let o = s.cov.ui(ui, &p, &s.proj, s.simwave.vcd_src.as_ref(), &tools); if let Some((f, l)) = o.jump { s.acts.push(Act::Jump(f, l)); } }
            Tab::Timing => { let o = s.timing.ui(ui, &p, &s.proj); if let Some((f, l)) = o.jump { s.acts.push(Act::Jump(f, l)); } if let Some((i, text)) = o.new_text { if s.save_xdc(i, text) { s.toast(Sev::Info, "Constraints file rewritten and saved"); } } }
            Tab::Mem => { let o = s.mem.ui(ui, &p, s.simwave.vcd_src.as_ref(), s.simwave.cur_a); if let Some(t) = o.set_cursor { s.simwave.cur_a = Some(t as f32); s.simwave.show_a = true; } }
            Tab::Fsm => { let docs = similera_core::fsmview::project_docs(&s.proj); s.fsm.refresh(&docs); let o = s.fsm.ui(ui, &p); if let Some((f, l)) = o.jump { s.acts.push(Act::Jump(f, l)); } }
            Tab::Device => { let can = !s.busy(); let o = s.dev.ui(ui, &p, can); if o.reload { s.start_device(ui.ctx()); } }
            Tab::Output => output_panel(ui, s),
            Tab::Pins => {
                let o = ui_pins::panel(ui, &p, &mut s.pins, &mut s.proj, &mut s.board.probe); if let Some(t) = o.toast { s.toast(Sev::Info, t); } if o.wrote { s.invalidate(); }
                // S7/S10: the pin checks replace the earlier PIN- rows of Messages; Assign by name says what it could not match
                if let Some(m) = o.msgs { let t = s.stamp(); s.msgs.retain(|x| !(x.tool == "pins" && x.id.starts_with("PIN-"))); s.msgs.extend(m.into_iter().map(|mut x| { x.t = t.clone(); x })); }
                if let Some(i) = o.info { s.say(Sev::Info, "pins", i); }
            }
            Tab::Board if s.board.bread_shown() => bread_tab(ui, &p, s, true),
            Tab::Board => { if s.board.sim.vlt_check_due() { let t = s.tools(); ui_board::vlt_check(&mut s.board, &s.proj, &t); } let o = ui_board::panel(ui, &p, &mut s.board, &s.proj); board_out(s, ui.ctx(), o); }
            Tab::Bread => bread_tab(ui, &p, s, false),
            Tab::Serial => { let o = ui_board::serial_monitor(ui, &p, &mut s.board, &s.proj); board_out(s, ui.ctx(), o); }
            Tab::Schematic => {
                // GS-18b: the boxes of a schematic's generated Verilog offer Show in drawing
                s.schem.drawn = s.proj.docs.iter().filter(|d| d.kind == Kind::Schematic).filter_map(|d| similera_core::simsch::parse(&d.text).ok().map(|x| similera_core::simsch::gen_path(&d.path, &x))).filter_map(|p| p.file_name().map(|f| f.to_string_lossy().to_string())).collect();
                // N-03: the technology map is `build/<top>.json`; the schematic's folder is the project's even before the first Generate
                s.schem.top_hint = s.proj.top.clone(); if s.schem.dir.as_os_str().is_empty() { s.schem.dir = s.proj.dir.clone(); }
                let o = s.schem.ui(ui, &p); let (a, m) = schem_requests(o); s.acts.extend(a); if let Some(m) = m { s.toast(Sev::Info, m); }
            }
            Tab::Hardware => { let tools = s.tools(); let (dir, top, part) = (s.proj.dir.clone(), s.proj.top.clone(), s.proj.part.clone()); s.hw.panel(ui, &p, Some(&tools), &dir, &top, &part); }
        }
    }
}

/// GS-6p: what the schematic view asks of the shell: a jump to a source line (shown by rule R-1 through Act::JumpKeep, like a click in Messages) and an optional toast.
/// What the Board Simulation pane and the Serial Monitor (Simulation) ask for: messages and a toast of a finished run, a new run, the Serial Monitor.
/// The breadboard: in its own tab, or (`inside`) in Board Simulation.
fn bread_tab(ui: &mut Ui, p: &Palette, s: &mut Shell, inside: bool) {
    if s.board.sim.vlt_check_due() { let t = s.tools(); ui_board::vlt_check(&mut s.board, &s.proj, &t); }
    let o = ui_bread::panel(ui, p, &mut s.bread, &mut s.board, &s.proj, inside);
    board_out(s, ui.ctx(), o.board);
    if !o.pins.is_empty() { let k = s.board.parts().0.cloned(); if let Some(k) = k { match ui_bread::write_pins(&mut s.proj, &k, &o.pins) { Ok(n) => { s.invalidate(); s.toast(Sev::Info, format!("Wrote {n}")); } Err(e) => s.toast(Sev::Error, format!("The pin file was not written: {e}")) } } }
    if o.compare { match s.proj.save_all() { Ok(_) => { let t = s.tools(); s.bread.start_compare(ui.ctx(), t); } Err(e) => s.toast(Sev::Error, e) } }
    if let Some(t) = o.toast { s.toast(Sev::Info, t); }
    if o.help { s.help.show(helpwin::Topic::Breadboard); }
    if o.own_tab || o.join { s.acts.push(Act::Bread); }
}
fn board_out(s: &mut Shell, ctx: &egui::Context, o: ui_board::Out) {
    s.msgs.extend(o.msgs);
    if let Some(t) = o.toast { s.toast(Sev::Info, t); }
    if o.open_serial { s.acts.push(Act::SerialMonitor); }
    if o.bread { s.acts.push(Act::BoardCmd(ui_board::BoardCmd::Breadboard)); }
    // U-1: a click on a check-row item goes to its cause
    match o.jump {
        Some(ui_board::Jump::DevicePacks) => s.acts.push(Act::Settings(Some(Section::DevicePacks))),
        Some(ui_board::Jump::Pins) => s.acts.push(Act::Pins),
        Some(ui_board::Jump::AddSource) => s.acts.push(Act::AddSource),
        Some(ui_board::Jump::Constraints) => s.acts.push(match s.proj.docs.iter().position(|d| d.kind == Kind::Constraint) { Some(i) => Act::Open(i), None => Act::AddSource }),
        Some(ui_board::Jump::RunSettings) | None => {}
    }
    // report 63: Open in Waveform loads a window of the board run into the Waveform tab
    if let Some((text, what, grid)) = o.open_wave { match similera_core::vcd::parse(&text) { Ok(v) => { let m = s.simwave.load_vcd_with(&v, grid); s.say(Sev::Info, "sim", format!("{m} ({what})")); s.board.sim.status = format!("Waveform: {what}"); s.acts.push(Act::ShowSim); } Err(e) => s.toast(Sev::Error, format!("Open in Waveform: {e}")) } }
    // SIMILERA Web (author 2026-12-23): Simulate and Live run in the simulation Worker (Icarus, the basic parts); Build (Verilator) needs the
    // desktop: WEB-001 instead. Live needs a cross-origin isolated page (shared memory): WEB-003 when it is not
    if o.run && web::WEB && s.board.sim.want_build { s.board.sim.want_live = false; s.board.sim.want_build = false; s.web_off(web::Need::BoardSim); return; }
    if o.run && s.board.sim.want_live {
        if let Some(why) = web::live_blocked() {
            s.board.sim.want_live = false;
            let t = s.stamp(); s.msgs.push(web::live_msg(&why, &t)); s.out_tab = OutTab::Messages;
            s.toast(Sev::Warning, format!("[{}] Live cannot run in this page (see Messages); Simulate works", web::LIVE_CODE));
            return;
        }
    }
    if o.run { let t = s.tools(); if let Err(e) = ui_board::start_run(&mut s.board, ctx, &mut s.proj, t) { s.toast(Sev::Error, e); } }
}
fn schem_requests(o: ui_schem::Out) -> (Vec<Act>, Option<String>) {
    let mut acts = vec![];
    if let Some((f, l)) = o.jump { acts.push(Act::JumpKeep(f, l)); }
    if let Some(n) = o.probe { acts.push(Act::SchemProbe(n)); }
    if let Some(m) = o.seed { acts.push(Act::SeedSchematic(m)); }
    if let Some((f, l, n)) = o.drawing { acts.push(Act::ShowInDrawing(f, l, n)); }
    (acts, o.toast)
}

/// Image export of the waveform (kind 1 clipboard, 2 PNG file, 3 SVG file). The file name is `<project>-wave-<time>.<ext>`; for tests the environment variable
/// SIMILERA_EXPORT_DIR replaces the file dialog (the file is written there).
fn export_wave(s: &mut Shell, kind: u8, sim: bool) { export_wave_of(s, kind, if sim { 1 } else { 0 }) }
/// `which`: 0 the waveform editor, 1 the simulation results, 2 the compare view of the mapped netlist (GS-14 b2: its picture carries the footer band of note N-1).
fn export_wave_of(s: &mut Shell, kind: u8, which: u8) {
    let wv = match which { 0 => &s.wave, 1 => &s.simwave, _ => &s.net.wave };
    let o = wv.export_opts;
    let pal = if o.light { theme::palette(false) } else { theme::wave_palette(&s.p, wv.style.theme) };
    let scene = wv.export_scene(&o, &pal);
    let ext = if kind == 3 { "svg" } else { "png" };
    let name = export::export_file_name(&s.proj.name, ext, export::local_time());
    let pick = |s: &Shell| -> Option<PathBuf> {
        if let Some(d) = test_hook("SIMILERA_EXPORT_DIR") { return Some(PathBuf::from(d).join(&name)); }
        let mut dlg = crate::dlgutil::FileDialog::new().set_title(if kind == 3 { "Save waveform as SVG" } else { "Save waveform as PNG" }).set_file_name(&name).add_filter(if kind == 3 { "SVG image" } else { "PNG image" }, &[ext]);
        if s.proj.dir.fs_exists() { dlg = dlg.set_directory(&s.proj.dir); }
        dlg.save_download() // SIMILERA Web: a browser download
    };
    let result: Result<String, String> = (|| {
        if kind == 3 {
            let Some(f) = pick(s) else { return Ok(String::new()) };
            dlgutil::write_file(&f, export::to_svg(&scene)).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
            return Ok(format!("Saved {} ({:.0} x {:.0} pt)", f.display(), scene.w, scene.h));
        }
        let scale = o.scale.max(1) as f32;
        let fonts = export::builtin_fonts();
        let (w, h, rgba) = export::rasterize(&scene, scale, &fonts)?;
        let png = export::encode_png(w, h, &rgba)?;
        if kind == 1 {
            export::copy_image_to_clipboard(w, h, &rgba, &png)?;
            return Ok(format!("Copied the waveform image to the clipboard ({w} x {h} px)"));
        }
        let Some(f) = pick(s) else { return Ok(String::new()) };
        dlgutil::write_file(&f, &png).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
        Ok(format!("Saved {} ({w} x {h} px)", f.display()))
    })();
    match result {
        Ok(m) if m.is_empty() => {}
        Ok(m) => { s.say(Sev::Info, "sim", m.clone()); s.toast(Sev::Info, m); }
        Err(e) => { s.say(Sev::Error, "sim", format!("Export failed: {e}")); s.toast(Sev::Error, format!("Export failed: {e}")); }
    }
}
/// Export figure (core `wavefig`): a figure for a document, SVG or TikZ, from the exact VCD changes of the rows of view `which` (as `export_wave_of`)
/// in the look of the chosen style file. The file name is `<project>-wave-<time>.svg|.tex`; SIMILERA_EXPORT_DIR replaces the file dialog for tests
/// (not in the Lab edition, which has no test hooks). The notes of the drawing (glitches widened, busy bands) go to Messages.
fn export_figure_of(s: &mut Shell, which: u8) {
    let wv = match which { 0 => &s.wave, 1 => &s.simwave, _ => &s.net.wave };
    let fmt = wv.fig.format();
    let style_path = wv.fig.style_path.clone();
    let input = wv.figure_input(wv.export_opts.whole);
    let result: Result<String, String> = (|| {
        let (vcd, o) = input?;
        let style = match &style_path {
            None => similera_core::wavefig::Style::default(),
            Some(p) => similera_core::wavefig::Style::from_json(&similera_core::fsx::read_to_string(p).map_err(|e| format!("cannot read the style file {}: {e}", p.display()))?).map_err(|e| format!("{}: {e}", p.display()))?,
        };
        let fig = similera_core::wavefig::render(&vcd, &o, &style)?;
        let ext = if fmt == similera_core::wavefig::Format::Svg { "svg" } else { "tex" };
        let name = export::export_file_name(&s.proj.name, ext, export::local_time());
        let f = if let Some(d) = test_hook("SIMILERA_EXPORT_DIR") { PathBuf::from(d).join(&name) } else {
            let mut dlg = crate::dlgutil::FileDialog::new().set_title("Save waveform figure").set_file_name(&name).add_filter(if ext == "svg" { "SVG figure" } else { "LaTeX (TikZ) figure" }, &[ext]);
            if s.proj.dir.fs_exists() { dlg = dlg.set_directory(&s.proj.dir); }
            let Some(f) = dlg.save_download() else { return Ok(String::new()) }; // SIMILERA Web: a browser download
            f
        };
        dlgutil::write_file(&f, fig.text.as_bytes()).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
        for n in &fig.notes { s.say(Sev::Info, "sim", format!("Figure: {n}")); }
        Ok(format!("Saved figure {} ({}, {} signal rows)", f.display(), fmt.key(), o.signals.len()))
    })();
    match result {
        Ok(m) if m.is_empty() => {}
        Ok(m) => { s.say(Sev::Info, "sim", m.clone()); s.toast(Sev::Info, m); }
        Err(e) => { s.say(Sev::Error, "sim", format!("Figure export failed: {e}")); s.toast(Sev::Error, format!("Figure export failed: {e}")); }
    }
}
/// Export figure > Style > Choose...: a JSON style file, checked when chosen (an error names the key and keeps the style that was set).
fn pick_figure_style(s: &mut Shell, which: u8) {
    let mut dlg = crate::dlgutil::FileDialog::new().set_title("Choose a figure style file").add_filter("Figure style (JSON)", &["json"]);
    if s.proj.dir.fs_exists() { dlg = dlg.set_directory(&s.proj.dir); }
    let Some(p) = dlg.pick_file() else { return };
    match similera_core::fsx::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| similera_core::wavefig::Style::from_json(&t)) {
        Ok(_) => {
            let wv = match which { 0 => &mut s.wave, 1 => &mut s.simwave, _ => &mut s.net.wave };
            wv.fig.style_path = Some(p.clone());
            s.toast(Sev::Info, format!("Figure style: {}", p.display()));
        }
        Err(e) => { s.say(Sev::Error, "sim", format!("Figure style {}: {e}", p.display())); s.toast(Sev::Error, format!("Figure style not used: {e}")); }
    }
}
/// The requests of the waveform inside the compare view (GS-14 b2): its exports use the compare picture with the footer band; a file of VCD data is not opened or
/// saved from here (the view is made from the two VCD files of the last run).
fn net_reqs(s: &mut Shell, reqs: Vec<wave::Req>) {
    for r in reqs {
        match r {
            wave::Req::ExportPng => export_wave_of(s, 2, 2),
            wave::Req::ExportSvg => export_wave_of(s, 3, 2),
            wave::Req::ExportClipboard => export_wave_of(s, 1, 2),
            wave::Req::ExportFigure => export_figure_of(s, 2),
            wave::Req::PickFigureStyle => pick_figure_style(s, 2),
            wave::Req::ShowInSchematic(n) => s.acts.push(Act::SchemSelect(n)),
            wave::Req::Why(..) => s.toast(Sev::Info, "Why this value? works in the Simulation view"),
            wave::Req::SimulateNetlist | wave::Req::Simulate => s.acts.push(Act::SimNet(None)),
            wave::Req::Note(m) => { s.say(Sev::Info, "simnet", m.clone()); s.toast(Sev::Warning, m); }
            wave::Req::Ports | wave::Req::OpenVcd | wave::Req::SaveVcd | wave::Req::CompareVcd => s.toast(Sev::Info, "This view is made from the two VCD files of the last run: use the Waveform or Simulation tab to open or save VCD files"),
        }
    }
}
fn wave_reqs(s: &mut Shell, reqs: Vec<wave::Req>, sim: bool) {
    for r in reqs {
        match r {
            wave::Req::Simulate => s.acts.push(Act::Run(Step::Vwf)),
            wave::Req::SimulateNetlist => s.acts.push(Act::SimNet(None)),
            wave::Req::Ports => s.acts.push(Act::WavePorts),
            wave::Req::OpenVcd => s.acts.push(Act::WaveOpenVcd(sim)),
            wave::Req::SaveVcd => s.acts.push(Act::WaveSaveVcd(sim)),
            wave::Req::CompareVcd => s.acts.push(Act::WaveCompareVcd(sim)),
            wave::Req::Note(m) => { s.say(Sev::Info, "sim", m.clone()); s.toast(Sev::Warning, m); }
            wave::Req::ExportPng => export_wave(s, 2, sim),
            wave::Req::ExportSvg => export_wave(s, 3, sim),
            wave::Req::ExportClipboard => export_wave(s, 1, sim),
            wave::Req::ExportFigure => export_figure_of(s, if sim { 1 } else { 0 }),
            wave::Req::PickFigureStyle => pick_figure_style(s, if sim { 1 } else { 0 }),
            wave::Req::ShowInSchematic(n) => s.acts.push(Act::SchemSelect(n)),
            wave::Req::Why(v, t) => if sim { s.acts.push(Act::Why(v, t, false)) } else { s.toast(Sev::Info, "Why this value? works in the Simulation view: run Simulation (F5)") },
        }
    }
}

/// Credit line: plain text plus a link to the fixed constant `logo::URL` (opened through `logo::open_url`, never built from user data).
/// Link colour: the accent in the dark theme (5.2:1 or more on the panels used), a darker blue in the light theme
/// (accent #1b7bbf is only 3.9:1 on the About window fill; #17689f gives 5.1:1 there and 6.0:1 on white).
fn credit_line(ui: &mut Ui, p: &theme::Palette) {
    let link = if p.dark { p.accent } else { Color32::from_rgb(0x17, 0x68, 0x9f) };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(RichText::new("Developed by Sajid Muhaimin Choudhury using Claude \u{b7} ").color(p.dim));
        let resp = ui.add(egui::Label::new(RichText::new("sajidlab.org").color(link)).sense(Sense::click()));
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(logo::URL);
        if resp.hovered() {
            let r = resp.rect;
            ui.painter().line_segment([pos2(r.left(), r.bottom() - 1.0), pos2(r.right(), r.bottom() - 1.0)], Stroke::new(1.0, link));
        }
        if resp.clicked() { logo::open_url(); }
    });
}

/// "1 error", "2 errors", "0 errors" (the counters of the status bar).
fn count_of(n: usize, what: &str) -> String { format!("{n} {what}{}", if n == 1 { "" } else { "s" }) }

fn welcome(ui: &mut Ui, s: &mut Shell) {
    let p = s.p;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(32.0);
            ui.vertical(|ui| {
                if let Some(w) = &s.logo_wm { logo::show(ui, &mut s.logo_anim, [&w[0], &w[1]], &p.logo, p.editor, 78.0, s.cfg.animate_logo, true); } else if let Some(l) = &s.logo { let r = ui.allocate_exact_size(vec2(40.0 * 901.0 / 120.0, 40.0), Sense::hover()).0; logo::paint_wordmark(ui.painter(), [&l[0], &l[1]], r, &p.logo); } else { ui.label(RichText::new("SIMILERA").size(34.0).strong().color(p.text)); }
                ui.label(RichText::new("SIMulation and Implementation Lab for Education on Reconfigurable Arrays").size(15.0).color(p.dim));
                ui.add_space(4.0);
                credit_line(ui, &p);
                ui.add_space(14.0);
                // wraps to a second line when the central area is narrow (three cards of 200 pt do not fit beside the side panes of a small window)
                ui.horizontal_wrapped(|ui| {
                    if big_button(ui, &p, Icon::New, "New Project...", "Create a project folder with a starter design (Ctrl+N)") { s.acts.push(Act::NewProject); }
                    if big_button(ui, &p, Icon::Folder, "Open Project...", "Open a folder of Verilog/SystemVerilog sources (Ctrl+O)") { s.acts.push(Act::OpenProjectDlg); }
                    if s.cfg.lab_pc_mode && big_button(ui, &p, Icon::Folder, "Open Saved Project...", "Open a project you saved for later (.simlock) or a project zip: it is unpacked next to the file") { s.acts.push(Act::OpenSaved); }
                    if s.cfg.lab_instructor && big_button(ui, &p, Icon::Check, "Check Submissions...", "For TAs: check every submitted zip against the published lab file, the roster and the codes recorded at the demo (Settings > Flow > Instructor tools)") { s.ta.open = true; }
                    if big_button(ui, &p, Icon::Check, "Check Environment", &match web_need(&Act::CheckEnv) { Some(n) => web::tip("Check the tools, the chip databases and the board: what is missing and what to do (Tools menu)", n), None => "Check the tools, the chip databases and the board: what is missing and what to do (Tools menu)".to_string() }) { s.acts.push(Act::CheckEnv); }
                });
                ui.add_space(16.0);
                // B2-07 (author 2026-12-19): the recent projects are folded by default; a click on the header opens the list
                let rec = s.recents();
                if rec.is_empty() { ui.label(RichText::new("RECENT PROJECTS").size(11.5).color(p.dim)); ui.add_space(4.0); ui.label(RichText::new("None yet").color(p.dim)); }
                else { egui::CollapsingHeader::new(RichText::new(format!("RECENT PROJECTS ({})", rec.len())).size(11.5).color(p.dim)).id_salt("welcome_recent").default_open(false).show(ui, |ui| {
                for r in rec {
                    let name = Path::new(&r).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(r.clone());
                    let (rect, resp) = ui.allocate_exact_size(vec2(520.0, 40.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    a11y::name(&resp, &format!("Open project {name}"), true);
                    if resp.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(6), p.hover); }
                    icons::paint(ui.painter(), pos2(rect.left() + 18.0, rect.center().y), 7.0, Icon::Folder, p.accent);
                    ui.painter().text(pos2(rect.left() + 40.0, rect.top() + 12.0), Align2::LEFT_CENTER, &name, FontId::proportional(14.5), p.text);
                    ui.painter().text(pos2(rect.left() + 40.0, rect.top() + 29.0), Align2::LEFT_CENTER, short_path(&r), FontId::proportional(11.5), p.dim);
                    if resp.on_hover_text("Open this project").clicked() { s.acts.push(Act::OpenProject(PathBuf::from(&r))); }
                }
                }); }
                // U-6: one card per example; a card opens the New Project wizard at it, so the example is copied into a folder of the author's
                // choice (the New project defaults' location) and the shipped copy is never opened or changed
                ui.add_space(22.0);
                ui.label(RichText::new("SAMPLE PROJECTS").size(11.5).color(p.dim));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for ex in similera_core::newproject::EXAMPLES { if sample_card(ui, &p, ex) { s.acts.push(Act::NewFromExample(ex.id.into())); } }
                });
                ui.add_space(22.0);
                ui.label(RichText::new("SHORTCUTS").size(11.5).color(p.dim));
                ui.add_space(4.0);
                egui::Grid::new("keys").num_columns(2).spacing([22.0, 4.0]).show(ui, |ui| {
                    for (k, v) in [("Ctrl+S / Ctrl+Shift+S", "Save file / save all"), ("Ctrl+F / Ctrl+H", "Find / find and replace"), ("F5  F6  F7  F8", "Simulation, Synthesis, Implementation, Bitstream"),
                        ("Tab / Shift+Tab", "Indent / outdent the selected lines"), ("Ctrl+/", "Comment / uncomment the selected lines"), ("Ctrl+Space", "Complete the word before the cursor"), ("Ctrl+G", "Go to a line"), ("Ctrl+Shift+F", "Find in all files"), ("Ctrl+Shift+P", "Find a command"), ("Ctrl+Z / Ctrl+Y", "Undo / redo in the editor or the waveform"), ("Ctrl+Shift+M", "Maximize the focused pane / restore the panes (or double-click a tab)"), ("Right-click on a trace", "Place waveform cursor B (also Shift+click)"), ("Ctrl + wheel", "Zoom the waveform")] {
                        ui.label(RichText::new(k).monospace().color(p.accent)); ui.label(RichText::new(v).color(p.text)); ui.end_row();
                    }
                });
            });
        });
    });
}

/// A Welcome card of an example (U-6): its name, language and what it does. A click asks for a new project folder (the wizard); it never opens
/// the shipped copy.
fn sample_card(ui: &mut Ui, p: &Palette, ex: &similera_core::newproject::Example) -> bool {
    let (name, sub) = ex.title.split_once(": ").unwrap_or((ex.title, ""));
    let sub = sub.trim_end_matches(&format!(" ({})", ex.lang));
    let (r, resp) = ui.allocate_exact_size(vec2(250.0, 92.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    a11y::name(&resp, &format!("Sample project {name}"), true);
    ui.painter().rect_filled(r, CornerRadius::same(8), if resp.hovered() { p.accent_soft } else { p.raised });
    ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, if resp.hovered() { p.accent } else { p.border }), StrokeKind::Inside);
    ui.painter().text(pos2(r.left() + 14.0, r.top() + 18.0), Align2::LEFT_CENTER, name, FontId::proportional(15.0), p.text);
    ui.painter().text(pos2(r.right() - 12.0, r.top() + 18.0), Align2::RIGHT_CENTER, ex.lang, FontId::proportional(11.5), p.accent);
    let g = ui.painter().layout(sub.to_string(), FontId::proportional(12.0), p.dim, r.width() - 28.0);
    ui.painter().galley(pos2(r.left() + 14.0, r.top() + 34.0), g, p.dim);
    resp.on_hover_text(format!("{}\n\nCreates a new project from this example in a folder you choose; the shipped example stays unchanged.", ex.text)).clicked()
}

/// U-6: the project's README.md as read-only text (a sample's guide for students). Read from disk when the project changes; edit it in another editor.
fn readme_panel(ui: &mut Ui, s: &mut Shell) {
    let p = s.p;
    let path = s.proj.dir.join("README.md");
    if s.readme.as_ref().map_or(true, |r| r.0 != path) { s.readme = Some((path.clone(), similera_core::fsx::read_to_string(&path).unwrap_or_default())); }
    let Some((_, text)) = &s.readme else { return };
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            if text.is_empty() { ui.label(RichText::new("This project has no README.md.").color(p.dim)); return; }
            ui.label(RichText::new("Read-only view of README.md").size(11.5).color(p.dim));
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(text.as_str()).monospace().size(13.0).color(p.text)).selectable(true).extend());
        });
    });
}

fn big_button(ui: &mut Ui, p: &Palette, ic: Icon, label: &str, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(200.0, 48.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    a11y::name(&resp, label, true);
    ui.painter().rect_filled(r, CornerRadius::same(8), if resp.hovered() { p.accent_soft } else { p.raised });
    ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, if resp.hovered() { p.accent } else { p.border }), StrokeKind::Inside);
    icons::paint(ui.painter(), pos2(r.left() + 26.0, r.center().y), 8.0, ic, p.accent);
    ui.painter().text(pos2(r.left() + 48.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(15.0), p.text);
    resp.on_hover_text(tip).clicked()
}

fn section_header(ui: &mut Ui, p: &Palette, open: &mut bool, title: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    a11y::name(&resp, &format!("{title}: {}", if *open { "open" } else { "closed" }), true);
    if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::ZERO, p.hover); }
    icons::paint(ui.painter(), pos2(r.left() + 14.0, r.center().y), 4.5, if *open { Icon::ChevDown } else { Icon::ChevRight }, p.dim);
    ui.painter().text(pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, title, FontId::proportional(11.5), p.dim);
    if resp.clicked() { *open = !*open; }
    resp
}

fn flow_item(ui: &mut Ui, s: &Shell, ic: Icon, label: &str, state: Option<Option<bool>>, running: bool, enabled: bool, tip: &str) -> bool {
    flow_row(ui, s, ic, label, state, running, enabled, tip) && enabled
}

/// A row of the Flow Navigator that starts `act`. SIMILERA Web: when the action needs a desktop program the row is greyed out with the
/// explanation in its tooltip, and a click still gives the act (the shell answers it with WEB-001).
fn flow_act(ui: &mut Ui, s: &Shell, ic: Icon, label: &str, state: Option<Option<bool>>, running: bool, enabled: bool, tip: &str, act: Act) -> Option<Act> {
    match web_need(&act) {
        Some(n) => flow_row(ui, s, ic, label, state, false, false, &web::tip(tip, n)).then_some(act),
        None => flow_item(ui, s, ic, label, state, running, enabled, tip).then_some(act),
    }
}

/// The row itself: true when it was clicked (enabled or not).
fn flow_row(ui: &mut Ui, s: &Shell, ic: Icon, label: &str, state: Option<Option<bool>>, running: bool, enabled: bool, tip: &str) -> bool {
    let p = &s.p;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    guide::anchor(ui.ctx(), || format!("nav:{label}"), r);
    // an accessible name (the row is painted by hand): screen readers and the scripted audit find the row by its label
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let next = s.next == Some(label) && enabled;
    if next {
        ui.ctx().accesskit_node_builder(resp.id, |b| b.set_description("next step"));
        ui.painter().rect_filled(r, CornerRadius::ZERO, p.ok.gamma_multiply(0.16)); ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), CornerRadius::ZERO, p.ok);
    }
    let hov = resp.hovered() && enabled;
    if hov { ui.painter().rect_filled(r.shrink2(vec2(6.0, 1.0)), CornerRadius::same(5), p.hover); }
    let col = if enabled { p.text } else { p.dim };
    icons::paint(ui.painter(), pos2(r.left() + 30.0, r.center().y), 6.5, ic, if enabled { p.accent } else { p.dim });
    // the stages that have an "Explain this step" icon keep their state mark (check, cross, spinner) a little further left, so the two do not overlap
    let help = step_key_of_label(label).is_some();
    let c = pos2(r.right() - if help { 36.0 } else { 16.0 }, r.center().y);
    // review F2: in a narrow pane the name ends with an ellipsis before the marks; the tooltip then starts with the full name
    let marked = running || matches!(state, Some(Some(_)));
    let next = next && !marked;
    let end = if marked { c.x - 9.0 } else if next { c.x - 26.0 } else if help { r.right() - 26.0 } else { r.right() - 6.0 };
    let (g, cut) = one_line(ui, label, 14.0, col, end - r.left() - 48.0);
    ui.painter().galley(pos2(r.left() + 48.0, r.center().y - g.size().y * 0.5), g, col);
    if next { ui.painter().text(pos2(c.x + 7.0, c.y), Align2::RIGHT_CENTER, "next", FontId::proportional(11.5), p.ok); }
    if running { egui::Spinner::new().size(14.0).color(p.accent).paint_at(ui, Rect::from_center_size(c, vec2(14.0, 14.0))); }
    else if let Some(st) = state { match st { Some(true) => icons::paint(ui.painter(), c, 5.0, Icon::Check, p.ok), Some(false) => icons::paint(ui.painter(), c, 5.0, Icon::Close, p.err), None => {} } }
    // "Explain this step" (GS-12): a small info icon on the stages of the flow; its own hit area lies on top of the row, so a click on it does not run the step
    if let Some(key) = step_key_of_label(label) {
        let ir = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(20.0, 20.0));
        let hr = ui.interact(ir, resp.id.with("step_help"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Explain this step: what it does, which tool, what it reads and writes");
        a11y::name(&hr, "Explain this step", true);
        icons::paint(ui.painter(), ir.center(), 5.5, Icon::Info, if hr.hovered() { p.accent } else { p.dim });
        if hr.clicked() { ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(STEP_HELP_ID), key.to_string())); ui.ctx().request_repaint(); return false; }
    }
    let resp = if cut { resp.on_hover_text(format!("{label}\n{tip}")) } else { resp.on_hover_text(tip) };
    resp.clicked()
}

/// `text` in one line of at most `w` points, with an ellipsis when it is longer (then the second value is true).
fn one_line(ui: &Ui, text: &str, size: f32, col: Color32, w: f32) -> (std::sync::Arc<egui::Galley>, bool) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(size), col);
    job.wrap = egui::text::TextWrapping { max_width: w.max(12.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    let g = ui.painter().layout_job(job);
    let cut = g.elided;
    (g, cut)
}

/// SIMILERA Web: the steps that need a program of the desktop version, in one folded section at the end of the Flow Navigator.
fn web_only_rows(ui: &mut Ui, s: &mut Shell) {
    let rows: [(Icon, &str, &str, Act); 8] = [
        (Icon::Check, "Check Design (Lint)", "Pre-synthesis checks: latches, logic loops, multiple drivers, width and case warnings", Act::Lint),
        (Icon::Schem, "Show Schematic", "Block diagram of the RTL design from Yosys", Act::Schematic),
        (Icon::Gate, "Run Synthesis", "Synthesize the design for the project's part", Act::Run(Step::Synth)),
        (Icon::Play, "Simulate Mapped Netlist", "The testbench on the RTL and on the netlist Yosys makes from it", Act::SimNet(None)),
        (Icon::Route, "Run Implementation", "Place and route", Act::Run(Step::Impl)),
        (Icon::Chip, "Device View", "Where the implemented design sits on the device", Act::Device),
        (Icon::Bits, "Generate Bitstream", "Write the file that is loaded into the FPGA", Act::Run(Step::Bit)),
        (Icon::Plug, "Program Device", "Load the bitstream into the board", Act::Hw(hardware::Job::Program)),
    ];
    for (ic, label, tip, act) in rows { if let Some(a) = flow_act(ui, s, ic, label, None, false, true, tip, act) { s.acts.push(a); } }
}

/// The Flow Navigator (2.0.0 phase 9c): the steps of a lab in their order, everything else under More; the step to do next is marked.
fn flow_nav(ui: &mut Ui, s: &mut Shell) {
    let p = s.p;
    let busy = s.busy();
    s.next = s.next_step();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(2.0);
        let titles = ["PROJECT", "SIMULATE", "BUILD", "LOAD", "MORE", "DESKTOP VERSION ONLY"];
        for k in 0..titles.len() {
            // in a browser the steps without a tool are together in the last section, folded at first; on the desktop there is no such section
            if web::WEB { if k == 2 || k == 3 { continue; } } else if k == 5 { continue; }
            let mut open = s.sec_open[k];
            section_header(ui, &p, &mut open, titles[k]);
            s.sec_open[k] = open;
            if !open { continue; }
            match k {
                0 => {
                    if flow_item(ui, s, Icon::Pencil, "Edit Project", None, false, true, "The project's files, top modules, board, part, pack and constraints; nothing is written until Save") { s.acts.push(Act::EditProject); }
                    if flow_item(ui, s, Icon::Plus, "Add Sources", None, false, true, "Create a new design source in the project folder") { s.acts.push(Act::AddSource); }
                    if flow_item(ui, s, Icon::Pin, "Pin Assignment", None, false, true, "Assign the ports of the top module to the pins of the board and write the constraints file") { s.acts.push(Act::Pins); }
                }
                1 => {
                    let r = s.running == Some(Step::Sim); if flow_item(ui, s, Icon::Play, "Run Simulation", Some(s.state[0]), r, !busy, "Compile and run the testbench with the bundled simulator (F5)") { s.acts.push(Act::Run(Step::Sim)); }
                    let r = s.running == Some(Step::Vwf); if flow_item(ui, s, Icon::Wave, "Waveform Simulation", Some(s.state[4]), r, !busy, "Drive the design from the drawn waveform and fill the output traces") { s.acts.push(Act::Run(Step::Vwf)); }
                    if flow_item(ui, s, Icon::Board, "Board Simulation", None, false, true, "Drawing of the project's board: hover a part for its pin and I/O standard") { s.acts.push(Act::Board); }
                    if flow_item(ui, s, Icon::Holes, "Breadboard", None, false, true, "Parts and coloured wires on a breadboard, beside your board or alone with 74-series chips: checked, simulated, and turned into the pin file") { s.acts.push(Act::Bread); }
                }
                2 => {
                    if let Some(a) = flow_act(ui, s, Icon::Check, "Check Design (Lint)", None, false, !busy, "Pre-synthesis checks: latches, logic loops, multiple drivers, width and case warnings; the findings appear in Messages", Act::Lint) { s.acts.push(a); }
                    let r = s.running == Some(Step::Synth); if let Some(a) = flow_act(ui, s, Icon::Gate, "Run Synthesis", Some(s.nav_state(1, Step::Synth)), r, !busy, &s.nav_tip("Synthesize the design for the project's part (F6)", Step::Synth), Act::Run(Step::Synth)) { s.acts.push(a); }
                    let r = s.running == Some(Step::Impl); if let Some(a) = flow_act(ui, s, Icon::Route, "Run Implementation", Some(s.nav_state(2, Step::Impl)), r, !busy, &s.nav_tip("Place and route; runs synthesis first if needed (F7)", Step::Impl), Act::Run(Step::Impl)) { s.acts.push(a); }
                    let r = s.running == Some(Step::Bit); if let Some(a) = flow_act(ui, s, Icon::Bits, "Generate Bitstream", Some(s.nav_state(3, Step::Bit)), r, !busy, &s.nav_tip("Write the bitstream; runs earlier steps first if needed (F8)", Step::Bit), Act::Run(Step::Bit)) { s.acts.push(a); }
                }
                3 => {
                    let off = no_load_tip(&s.proj.part);
                    if flow_item(ui, s, Icon::Plug, "Program Device", None, false, off.is_none(), off.as_deref().unwrap_or("Detect the board and load the bitstream into its SRAM (Hardware Manager)")) { s.acts.push(Act::Hardware); }
                }
                4 => {
                    if flow_item(ui, s, Icon::Sliders, "Project Settings", None, false, true, "This project's limits, saved in similera.proj: VCD sizes, simulation time, run retention (the structure is in Edit Project)") { s.acts.push(Act::Settings(Some(Section::Project))); }
                    if flow_item(ui, s, Icon::Braces, "Language Templates", None, false, true, "Insert a code template into the open file") { s.acts.push(Act::Templates); }
                    if flow_item(ui, s, Icon::Mem, "Memory", None, false, true, "The words of the design's memories in the last simulation, at the time of the Simulation view's cursor") { s.acts.push(Act::Mem); }
                    if flow_item(ui, s, Icon::Cover, "Coverage", None, false, true, "Toggle coverage of the last simulation: which bits of the design the testbench never moved") { s.acts.push(Act::Cov); }
                    if flow_item(ui, s, Icon::Table, "Truth Table", None, false, true, "The truth table of a module without memory, the Karnaugh map of each output and a simplified formula") { s.acts.push(Act::Truth); }
                    if flow_item(ui, s, Icon::Schem, "State Machines", None, false, true, "The state machines of the design read from its sources: states, transitions and their conditions, as a diagram and a table") { s.acts.push(Act::Fsm); }
                    if !web::WEB {
                        if let Some(a) = flow_act(ui, s, Icon::Schem, "Show Schematic", None, false, !busy, "Block diagram of the RTL design from Yosys: modules and the connections between them; click a box for its source line", Act::Schematic) { s.acts.push(a); }
                        if let Some(a) = flow_act(ui, s, Icon::Play, "Simulate Mapped Netlist", None, false, !busy, "Post-synthesis functional simulation: the testbench on the RTL and on the netlist Yosys makes from it, compared at the clock edges (no delays)", Act::SimNet(None)) { s.acts.push(a); }
                    }
                    if flow_item(ui, s, Icon::Doc, "Reports", None, false, true, "Utilization and timing of the last implementation") { s.acts.push(Act::ShowReports); }
                    if flow_item(ui, s, Icon::Clock, "Timing Constraints", None, false, true, "The clocks of the constraints file with their periods, every timing command and what the open-source flow does with it, and what the last run's timing rests on") { s.acts.push(Act::Timing); }
                    let nd = no_device_view(&s.proj.part);
                    if !web::WEB { if let Some(a) = flow_act(ui, s, Icon::Chip, "Device View", None, false, nd.is_none(), nd.unwrap_or("Where the implemented design sits on the device: the tiles it uses, coloured by resource type or by design file"), Act::Device) { s.acts.push(a); } }
                }
                _ => web_only_rows(ui, s),
            }
            ui.add_space(2.0);
        }
    });
}

fn tree_row(ui: &mut Ui, p: &Palette, indent: f32, ic: Icon, icol: Color32, label: &str, selected: bool, extra: Option<(&str, Color32)>) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    a11y::name(&resp, label, true);
    if selected { ui.painter().rect_filled(r, CornerRadius::ZERO, p.accent_soft); ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(2.0, r.height())), CornerRadius::ZERO, p.accent); }
    else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::ZERO, p.hover); }
    icons::paint(ui.painter(), pos2(r.left() + indent + 8.0, r.center().y), 6.0, ic, icol);
    let g = ui.painter().text(pos2(r.left() + indent + 24.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(14.0), p.text);
    if let Some((t, c)) = extra { ui.painter().text(pos2(g.right() + 8.0, r.center().y), Align2::LEFT_CENTER, t, FontId::proportional(12.0), c); }
    resp
}

/// The findings of the last run or check in file `name`: (errors, warnings), the line to go to and a text for the tooltip. A line counts once.
fn file_findings(s: &Shell, name: &str) -> Option<(usize, usize, usize, String)> {
    let mut lines: std::collections::BTreeMap<usize, (bool, String)> = Default::default();
    let mut add = |l: usize, error: bool, t: String| { let e = lines.entry(l).or_default(); e.0 |= error; if e.1.is_empty() { e.1 = t; } };
    if s.cfg.live_check { for m in s.live.marks.iter().filter(|m| m.file == name && m.sev != similera_core::messages::Sev::Info) { add(m.line, m.sev == similera_core::messages::Sev::Error, m.text.clone()); } }
    for m in s.markers.iter().filter(|m| m.0 == name && m.2 != Sev::Info) { add(m.1, m.2 == Sev::Error, String::new()); }
    let e = lines.values().filter(|x| x.0).count();
    let first = lines.iter().find(|x| x.1.0 || e == 0)?;
    let list: Vec<String> = lines.iter().filter(|x| x.1.0 || e == 0).take(4).map(|(l, x)| if x.1.is_empty() { format!("line {l}") } else { format!("line {l}: {}", x.1) }).collect();
    Some((e, lines.len() - e, *first.0, list.join("\n")))
}

fn sources_panel(ui: &mut Ui, s: &mut Shell) {
    let p = s.p;
    let (xdc_used, sim_used) = (s.proj.xdc_used(), s.proj.sim_top_used());
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(4.0);
        for (k, (title, kind)) in [("Design Sources", Kind::Design), ("Constraints", Kind::Constraint), ("Simulation Sources", Kind::Sim)].iter().enumerate() {
            // schematics (GS-18) are listed with the design sources, as the modules they generate are
            let in_group = |k: Kind| k == *kind || (*kind == Kind::Design && k == Kind::Schematic);
            let n = s.proj.docs.iter().filter(|d| in_group(d.kind)).count();
            let mut open = s.src_open[k];
            section_header(ui, &p, &mut open, &format!("{}  ({})", title.to_uppercase(), n)).context_menu(|ui| src_group_menu(ui, s));
            s.src_open[k] = open;
            if !open { continue; }
            for i in 0..s.proj.docs.len() {
                if !in_group(s.proj.docs[i].kind) { continue; }
                let (ic, col) = match s.proj.docs[i].kind { Kind::Design => (Icon::Doc, p.info), Kind::Constraint => (Icon::Doc, p.warn), Kind::Sim => (Icon::Doc, p.ok), Kind::Schematic => (Icon::Doc, p.accent) };
                let is_top = s.proj.is_top_doc(i);
                // the testbench and the constraints file in use are marked when there is a choice
                let mark = match s.proj.docs[i].kind {
                    Kind::Constraint if n > 1 && xdc_used.as_ref() == Some(&s.proj.docs[i].name) => Some("in use"),
                    Kind::Sim if n > 1 && sim_used.as_ref().is_some_and(|m| project::module_names(&s.proj.docs[i].text).contains(m)) => Some("simulation top"),
                    _ => None,
                };
                let extra = if is_top { Some(("top", p.accent)) } else { mark.map(|m| (m, p.dim)) };
                let name = format!("{}{}", s.proj.docs[i].name, if s.modified(i) { " \u{2022}" } else { "" });
                let r = tree_row(ui, &p, 14.0, ic, col, &name, s.sel_src == i, extra);
            guide::anchor(ui.ctx(), || format!("src:{}", s.proj.docs[i].name), r.rect);
                if is_top { icons::paint(ui.painter(), pos2(r.rect.right() - 16.0, r.rect.center().y), 5.5, Icon::Top, p.accent); }
                if let Some((e, w, line, tip)) = file_findings(s, &s.proj.docs[i].name) {
                    let (n, what, ic, col) = if e > 0 { (e, "error", Icon::Error, p.err) } else { (w, "warning", Icon::Warn, p.warn) };
                    let b = Rect::from_center_size(pos2(r.rect.right() - 46.0, r.rect.center().y), vec2(34.0, 21.0));
                    let m = ui.interact(b, r.id.with("findings"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    let words = format!("{n} {what}{} in {}", if n == 1 { "" } else { "s" }, s.proj.docs[i].name);
                    a11y::name(&m, &words, true);
                    ui.painter().rect_filled(b, CornerRadius::same(4), if m.hovered() { p.hover } else if s.sel_src == i { p.accent_soft } else { p.panel });
                    icons::paint(ui.painter(), pos2(b.left() + 10.0, b.center().y), 5.5, ic, col);
                    ui.painter().text(pos2(b.left() + 19.0, b.center().y), Align2::LEFT_CENTER, n.to_string(), FontId::proportional(12.5), col);
                    if m.on_hover_text(format!("{words}\n{tip}\n\nClick: go to line {line}")).clicked() { s.acts.push(Act::JumpKeep(s.proj.docs[i].name.clone(), line)); }
                }
                if r.clicked() { s.sel_src = i; if s.one_pane { s.acts.push(Act::Open(i)); } }
                if r.double_clicked() { s.dbg_dbl += 1; s.acts.push(Act::Open(i)); }
                r.context_menu(|ui| {
                    if ui.button("Open").clicked() { s.acts.push(Act::Open(i)); ui.close(); }
                    if s.proj.docs[i].kind == Kind::Design && ui.button("Set as Top").clicked() { s.acts.push(Act::SetTop(i)); ui.close(); }
                    // G-07: a testbench skeleton for each module of a design file
                    if s.proj.docs[i].kind == Kind::Design {
                        for m in project::module_names(&s.proj.docs[i].text) {
                            if ui.button(format!("New Testbench for {m}")).on_hover_text("Write tb_<module>.sv: the module's inputs and outputs, the instance, a clock and reset if it has them, a place for stimulus and checks, and $finish. It becomes the simulation top.").clicked() { s.acts.push(Act::NewTestbench(m.clone())); ui.close(); }
                        }
                    }
                    if s.proj.docs[i].kind == Kind::Schematic && ui.button("Simulate Schematic").on_hover_text("check it, write its Verilog and simulate it in the waveform editor").clicked() { s.acts.push(Act::SimSchematic(i)); ui.close(); }
                    if let Some(c) = ui_srcmenu::file_items(ui, &s.proj, i) { s.acts.push(Act::Src(c)); }
                });
            }
            ui.add_space(4.0);
        }
        // the empty area under the files has the menu of the group titles
        let (_, r) = ui.allocate_exact_size(vec2(ui.available_width(), ui.available_height().max(40.0)), Sense::click());
        r.context_menu(|ui| src_group_menu(ui, s));
    });
}

fn src_group_menu(ui: &mut Ui, s: &mut Shell) {
    if project_disabled_reason(&s.proj).is_some() { ui.label("No project is open"); return; }
    let (add, c) = ui_srcmenu::group_items(ui, &s.proj);
    if add { s.acts.push(Act::AddSource); }
    if let Some(c) = c { s.acts.push(Act::Src(c)); }
}

fn properties_panel(ui: &mut Ui, s: &mut Shell) {
    let p = s.p;
    if s.proj.docs.is_empty() { return; }
    let i = s.sel_src.min(s.proj.docs.len() - 1);
    let d = &s.proj.docs[i];
    let lines = d.text.lines().count();
    let rows: Vec<(&str, String)> = vec![
        ("Name", d.name.clone()),
        ("Type", match d.kind { Kind::Design => "Design source".into(), Kind::Constraint => "Constraints".into(), Kind::Sim => "Simulation source".into(), Kind::Schematic => "Schematic".into() }),
        ("Language", match (d.lang, d.name.ends_with(".sv")) { (Lang::Xdc, _) if !d.name.to_ascii_lowercase().ends_with(".xdc") => format!("Pin file (.{})", d.name.rsplit('.').next().unwrap_or("")), (Lang::Xdc, _) => "XDC (constraints)".into(), (Lang::Schematic, _) => "SIMILERA schematic (.simsch)".into(), (_, true) => "SystemVerilog".into(), _ => "Verilog".into() }),
        ("Location", d.path.display().to_string()),
        ("Size", format!("{} lines, {} bytes", lines, d.text.len())),
        ("Modules", if d.kind == Kind::Schematic { similera_core::simsch::parse(&d.text).map(|x| x.module).unwrap_or_else(|_| "-".into()) } else { let m = project::module_names(&d.text); if m.is_empty() { "-".into() } else { m.join(", ") } }),
        ("Used in", match d.kind { Kind::Design => "Synthesis, Implementation, Simulation".into(), Kind::Constraint => "Implementation".into(), Kind::Sim => "Simulation".into(), Kind::Schematic => similera_core::simsch::parse(&d.text).map(|x| format!("generates {}.v (saved with the schematic)", x.module)).unwrap_or_else(|_| "-".into()) }),
        ("Status", if s.modified(i) { "Modified, not saved".into() } else { "Saved".into() }),
    ];
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(8.0);
        for (k, v) in rows {
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(k.to_uppercase()).size(11.0).color(p.dim));
                    ui.add(egui::Label::new(RichText::new(v).color(p.text)).wrap());
                    ui.add_space(5.0);
                });
            });
        }
    });
}

/// A text change made outside the TextEdit widget (a template, Enter, Tab) is not in the widget's undo history: this records the state before the
/// change as an undo point, so that Ctrl+Z restores it in one step (checked with real input: GB-T1).
fn push_undo(ctx: &egui::Context, id: egui::Id, old_text: &str, old_sel: (usize, usize)) {
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let mut u = st.undoer();
    u.add_undo(&(egui::text::CCursorRange::two(egui::text::CCursor::new(old_sel.0), egui::text::CCursor::new(old_sel.1)), old_text.to_string()));
    st.set_undoer(u);
    st.store(ctx, id);
}

/// Enter, Tab and Shift+Tab of the code editor (auto-indent, indent and outdent). Returns true if the text changed.
fn editor_keys(ctx: &egui::Context, id: egui::Id, text: &mut String) -> bool {
    if !ctx.memory(|m| m.has_focus(id)) { return false; }
    let (enter, tab, stab) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Tab), i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab)));
    if !(enter || tab || stab) { return false; }
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let len = text.chars().count();
    let (a, b) = st.cursor.char_range().map_or((len, len), |r| (r.secondary.index.0, r.primary.index.0));
    let old_text = text.clone();
    let (na, nb) = if enter { let c = editor::enter(text, a.min(b), a.max(b)); (c, c) } else { editor::tab(text, a, b, stab) };
    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(na), egui::text::CCursor::new(nb))));
    st.store(ctx, id);
    push_undo(ctx, id, &old_text, (a, b));
    true
}

/// R2: Ctrl+/ (comment) and Ctrl+Space (complete the word), and the keys of the open list of completions. Before `editor_keys`, so that Enter and
/// Tab take the chosen name while the list is open. Returns true if the text changed.
fn editor_tool_keys(ctx: &egui::Context, id: egui::Id, s: &mut Shell, i: usize, view: u8) -> bool {
    let here = s.compl.as_ref().map_or(false, |c| c.view == (i, view));
    if !ctx.memory(|m| m.has_focus(id)) {
        if here {
            // Esc closes the list and leaves the keyboard with the text; a click on the list is handled where it is drawn
            let esc = ctx.input(|x| x.key_pressed(egui::Key::Escape));
            let over = ctx.input(|x| x.pointer.interact_pos()).map_or(false, |q| s.compl.as_ref().unwrap().rect.contains(q));
            if esc { ctx.memory_mut(|m| m.request_focus(id)); }
            if esc || !over { s.compl = None; }
        }
        return false;
    }
    let none = egui::Modifiers::NONE;
    let (slash, space) = ctx.input_mut(|x| (x.consume_key(egui::Modifiers::COMMAND, egui::Key::Slash), x.consume_key(egui::Modifiers::COMMAND, egui::Key::Space)));
    if !(slash || space || here) { return false; }
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let len = s.proj.docs[i].text.chars().count();
    let (a, b) = st.cursor.char_range().map_or((len, len), |r| (r.secondary.index.0, r.primary.index.0));
    if slash {
        s.compl = None;
        let mark = edit_tools::mark_of(&s.proj.docs[i].name);
        let text = &mut s.proj.docs[i].text;
        let old = text.clone();
        let (na, nb) = edit_tools::toggle_comment(text, a, b, mark);
        if *text == old { return false; }
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(na), egui::text::CCursor::new(nb))));
        st.store(ctx, id);
        push_undo(ctx, id, &old, (a, b));
        return true;
    }
    if space {
        let items = s.completions(i, b);
        match items.len() {
            0 => { s.compl = None; s.toast(Sev::Info, "No name or keyword begins like this word"); }
            1 => { s.compl = None; complete_with(ctx, id, &mut s.proj.docs[i].text, b, &items[0]); return true; }
            _ => s.compl = Some(Compl { view: (i, view), items, sel: 0, rect: Rect::NOTHING }),
        }
        return false;
    }
    let (up, down, take) = ctx.input_mut(|x| (x.consume_key(none, egui::Key::ArrowUp), x.consume_key(none, egui::Key::ArrowDown), x.consume_key(none, egui::Key::Enter) | x.consume_key(none, egui::Key::Tab)));
    let Some(c) = &mut s.compl else { return false };
    let n = c.items.len().max(1);
    if down { c.sel = (c.sel + 1) % n; }
    if up { c.sel = (c.sel + n - 1) % n; }
    if !take { return false; }
    let item = c.items.get(c.sel).cloned();
    s.compl = None;
    match item { Some(t) => { complete_with(ctx, id, &mut s.proj.docs[i].text, b, &t); true } None => false }
}

/// Puts `item` in the place of the word that ends at `caret`; one step of Undo; the keyboard stays in the text.
fn complete_with(ctx: &egui::Context, id: egui::Id, text: &mut String, caret: usize, item: &str) {
    let (at, _) = edit_tools::word_before(text, caret);
    let old = text.clone();
    let c: Vec<char> = old.chars().collect();
    let end = caret.min(c.len());
    *text = c[..at].iter().collect::<String>() + item + &c[end..].iter().collect::<String>();
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at + item.chars().count()))));
    st.store(ctx, id);
    push_undo(ctx, id, &old, (caret, caret));
    ctx.memory_mut(|m| m.request_focus(id));
}

/// The editor tab of a schematic document (GS-18 S4): the schematic editor of `ui_simsch`. After each finished edit the document's text becomes the
/// editor's canonical `.simsch` text, so the tab's modified mark, Save, Save All and the save before a run work as for any source file; the generated
/// `.v` is written on save (`Shell::regen`). Undo is the schematic's own (Ctrl+Z in the sheet), not the text editor's.
fn simsch_panel(ui: &mut Ui, s: &mut Shell, i: usize) {
    let p = s.p;
    let ctx = ui.ctx().clone();
    if ctx.input(|x| x.pointer.any_pressed() && x.pointer.interact_pos().map_or(false, |q| ui.max_rect().contains(q))) { s.active_doc = i; s.sel_src = i; s.active_view = (i, 0); }
    if s.sch_state(i).is_none() {
        let e = similera_core::simsch::parse(&s.proj.docs[i].text).err().unwrap_or_default();
        ui.label(RichText::new(format!("[SCH-008] {} cannot be read: {e}", s.proj.docs[i].name)).color(p.err));
        return;
    }
    // the project's modules as blocks: read again when a design source changed (a hash of their texts)
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        // not this sheet's own text: an edit here must not rebuild the list (that would end the Block tool after each placed block)
        for (j, d) in s.proj.docs.iter().enumerate().filter(|(j, d)| (d.kind == Kind::Design && d.lang == Lang::Verilog) || (d.kind == Kind::Schematic && *j != i)) { j.hash(&mut h); d.name.hash(&mut h); d.text.hash(&mut h); }
        if let Some(st) = s.sch.get(&i) { st.doc.module.hash(&mut h); }
        h.finish() | 1
    };
    let st = s.sch.get_mut(&i).expect("made above");
    if st.modules_key != key {
        let srcs: Vec<(String, &str)> = s.proj.docs.iter().filter(|d| d.kind == Kind::Design && d.lang == Lang::Verilog).map(|d| (d.name.clone(), d.text.as_str())).collect();
        // the other schematics from their current text (an unsaved drawing counts: its ports are the pins)
        let docs: Vec<(String, similera_core::simsch::Doc)> = s.proj.docs.iter().filter(|d| d.kind == Kind::Schematic).filter_map(|d| similera_core::simsch::parse(&d.text).ok().map(|x| (d.name.clone(), x))).collect();
        let sheets: Vec<(String, &similera_core::simsch::Doc)> = docs.iter().map(|(n, d)| (n.clone(), d)).collect();
        st.modules = ui_simsch::module_entries(&srcs, &sheets, &st.doc.module);
        st.modules_key = key;
        // the list may have new order: a block being placed would change its module
        if matches!(st.tool, ui_simsch::Tool::Block(_)) { st.set_tool(ui_simsch::Tool::Select); }
    }
    st.show_simulate = true;
    st.clip_read = Some(export::clipboard_text);
    // GS-19b: the waveform's cursor A and selected signal drive the values and the highlight on the drawing
    if let Some(sv) = st.sim.as_mut() { sv.t_ns = s.wave.va(); sv.hi = s.wave.selected_name(); }
    let out = st.ui(ui, &p);
    let text = if out.changed { Some(similera_core::simsch::to_text(&st.doc)) } else { None };
    // SIMILERA Web: egui's own copy (made by the schematic) has already put the text on the browser's clipboard
    if let (Some(t), false) = (&out.copied, web::WEB) { if let Err(e) = export::copy_text_to_clipboard(t) { s.toast(Sev::Warning, format!("Copied in the schematic only: {e}")); } }
    if out.simulate { s.acts.push(Act::SimSchematic(i)); }
    if let Some(k) = out.cursor_step { s.wave.step_cursor_a(k); ctx.request_repaint(); }
    if let Some(n) = out.probe {
        let pr = s.wave.probe(&[n.clone()]);
        if !pr.added.is_empty() { s.toast(Sev::Info, format!("`{n}` added to the Waveform")); }
        else if !pr.shown.is_empty() { s.toast(Sev::Info, format!("`{n}` is selected in the Waveform")); }
        else { s.toast(Sev::Warning, format!("`{n}` is not in the last run's dump")); }
    }
    if let Some(t) = text { s.proj.docs[i].text = t; s.invalidate(); }
    if let Some(t) = out.toast { s.toast(Sev::Info, t); }
    if let Some(id) = out.viewer_part { s.acts.push(Act::ViewerPart(i, id)); }
    if let Some(m) = out.open_module {
        // the schematic that draws the module, else the Verilog source that defines it (a schematic's generated .v only when it has no drawing)
        let sheet = s.proj.docs.iter().position(|d| d.kind == Kind::Schematic && similera_core::simsch::parse(&d.text).map_or(false, |x| x.module == m));
        let src = || s.proj.docs.iter().position(|d| d.kind == Kind::Design && d.lang == Lang::Verilog && project::module_names(&d.text).contains(&m));
        match sheet.or_else(src) { Some(j) => s.acts.push(Act::Open(j)), None => s.toast(Sev::Warning, format!("module {m} is not in the project")) }
    }
}

/// The widget id of view `view` of document `i`; egui keeps the cursor and the undo history under it.
fn ed_id(i: usize, view: u8) -> egui::Id { if view == 0 { egui::Id::new(("ed", i)) } else { egui::Id::new(("ed", i, view)) } }

/// One view of document `i` (`view` 0 is the first view, `Tab::Editor(i)`; 1 and up are `Tab::EditorView(i, view)`, GS-15). All views of a document edit the same
/// text (`Project.docs[i].text`); each has its own scroll position and cursor (its own widget id) and, through `UndoShare`, the document's one undo history.
fn editor_panel(ui: &mut Ui, s: &mut Shell, i: usize, view: u8) {
    let p = s.p;
    let lang = s.proj.docs[i].lang;
    let name = s.proj.docs[i].name.clone();
    let id = ed_id(i, view);
    let ctx = ui.ctx().clone();
    // The views are numbered by document, and the numbers mean other files after another project was opened or the list of files changed. egui keeps
    // the undo history with the view: without this, Ctrl+Z put the text of the earlier file into this one.
    if s.ed_path.get(&id) != Some(&s.proj.docs[i].path) {
        if s.ed_path.insert(id, s.proj.docs[i].path.clone()).is_some() { egui::text_edit::TextEditState::default().store(&ctx, id); }
    }
    // the view the user works in: the one with the keyboard focus, or the one just clicked; Find, templates and Save act on its document. It takes over the undo history.
    s.drawn_views.push((i, view));
    let pressed_here = ctx.input(|x| x.pointer.any_pressed() && x.pointer.interact_pos().map_or(false, |q| ui.max_rect().contains(q)));
    if pressed_here || ctx.memory(|m| m.has_focus(id)) { s.active_view = (i, view); }
    let mine = s.active_view == (i, view);
    if mine { s.active_doc = i; s.undo.claim(&ctx, i, id); }
    // find (and replace) bar: drawn in the view the user works in
    let mut jump: Option<(usize, usize)> = None;
    if s.find.open && mine {
        egui::Frame::new().fill(p.raised).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                icons::paint(ui.painter(), pos2(ui.cursor().left() + 7.0, ui.cursor().center().y), 6.0, Icon::Search, p.dim);
                ui.add_space(18.0);
                let r = ui.add(egui::TextEdit::singleline(&mut s.find.text).id(egui::Id::new("find_text")).desired_width(220.0).hint_text("Find"));
                if s.find.focus { r.request_focus(); s.find.focus = false; }
                let m = syntax::find_all(&s.proj.docs[i].text, &s.find.text);
                ui.label(RichText::new(if s.find.text.is_empty() { String::new() } else if m.is_empty() { "no matches".into() } else { format!("{} of {}", (s.find.idx % m.len()) + 1, m.len()) }).color(p.dim));
                let enter = r.lost_focus() && ui.input(|x| x.key_pressed(egui::Key::Enter));
                if (wave::tool_button(ui, &p, Icon::Down, false, "Next match (Enter)") || enter) && !m.is_empty() { s.find.idx = (s.find.idx + 1) % m.len(); jump = Some(m[s.find.idx]); }
                if wave::tool_button(ui, &p, Icon::Up, false, "Previous match") && !m.is_empty() { s.find.idx = (s.find.idx + m.len() - 1) % m.len(); jump = Some(m[s.find.idx]); }
                if wave::tool_toggle(ui, &p, "Replace", s.find.replace, "Show the replace field (Ctrl+H)") { s.find.replace = !s.find.replace; }
                if wave::tool_toggle(ui, &p, "All files", s.find.all, "List the matches in all files of the project (Ctrl+Shift+F)") { s.find.all = !s.find.all; }
                if wave::tool_button(ui, &p, Icon::Close, false, "Close (Esc)") { s.find.open = false; }
            });
            if s.find.replace {
                ui.horizontal(|ui| {
                    ui.add_space(25.0);
                    ui.add(egui::TextEdit::singleline(&mut s.find.repl).id(egui::Id::new("repl_text")).desired_width(220.0).hint_text("Replace with"));
                    let m = syntax::find_all(&s.proj.docs[i].text, &s.find.text);
                    if wave::chip_button(ui, &p, "Replace") && !m.is_empty() {
                        let (a, b) = m[s.find.idx % m.len()];
                        s.proj.docs[i].text.replace_range(a..b, &s.find.repl.clone()); s.invalidate();
                    }
                    if wave::chip_button(ui, &p, "Replace all") && !m.is_empty() {
                        let n = m.len(); let mut t = s.proj.docs[i].text.clone();
                        for (a, b) in m.iter().rev() { t.replace_range(*a..*b, &s.find.repl); }
                        s.proj.docs[i].text = t; s.invalidate(); s.toast(Sev::Info, format!("Replaced {n} occurrence(s)"));
                    }
                });
            }
            if s.find.all && !s.find.text.is_empty() {
                const MAX: usize = 200;
                let docs: Vec<(String, &str)> = s.proj.docs.iter().filter(|d| d.kind != Kind::Schematic).map(|d| (d.name.clone(), d.text.as_str())).collect();
                let hits = edit_tools::find_in(&docs.iter().map(|d| d.1).collect::<Vec<_>>(), &s.find.text, MAX);
                let files = hits.iter().map(|h| h.doc).collect::<std::collections::BTreeSet<_>>().len();
                ui.label(RichText::new(if hits.is_empty() { "No match in any file".to_string() } else { format!("{}{} in {}", if hits.len() >= MAX { "first " } else { "" }, count_of(hits.len(), "line"), count_of(files, "file")) }).size(12.5).color(p.dim));
                let mut go = None;
                egui::ScrollArea::vertical().id_salt("find_all").max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for h in &hits {
                        let mut job = egui::text::LayoutJob::default();
                        job.append(&format!("{}:{}  ", docs[h.doc].0, h.line), 0.0, egui::TextFormat { font_id: fonts::mono(12.5), color: p.accent, ..Default::default() });
                        job.append(h.text.trim(), 0.0, egui::TextFormat { font_id: fonts::mono(12.5), color: p.text, ..Default::default() });
                        if ui.add(egui::Button::new(job).frame(false).truncate()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { go = Some((docs[h.doc].0.clone(), h.line, h.col + 1)); }
                    }
                });
                if let Some((f, l, c)) = go { s.find.goto_col = Some(c); s.acts.push(Act::Jump(f, l)); }
            }
        });
        ui.painter().hline(ui.min_rect().x_range(), ui.min_rect().bottom(), Stroke::new(1.0, p.border));
    }
    // the "Go to line" bar (Ctrl+G)
    if s.find.goto && mine {
        egui::Frame::new().fill(p.raised).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let n = s.proj.docs[i].text.split('\n').count();
                let l = ui.label("Go to line");
                let r = ui.add(egui::TextEdit::singleline(&mut s.find.goto_text).id(egui::Id::new("goto_text")).desired_width(90.0).hint_text(format!("1 to {n}"))).labelled_by(l.id);
                let (enter, esc) = ui.input(|x| (x.key_pressed(egui::Key::Enter), x.key_pressed(egui::Key::Escape)));
                if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                let to = edit_tools::parse_goto(&s.find.goto_text, n);
                if (wave::chip_button(ui, &p, "Go") || (r.lost_focus() && enter)) && to.is_some() {
                    let (line, col) = to.unwrap();
                    // the text gets the keyboard in this frame: it must not see the Enter as a new line
                    ui.input_mut(|x| x.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                    s.find.goto = false; s.find.goto_col = Some(col); s.jump_view = Some((i, view)); s.jump_focus = true; s.jump = Some((i, line));
                }
                if to.is_none() && !s.find.goto_text.trim().is_empty() { ui.label(RichText::new("a line number, for example 12").color(p.warn)); }
                if wave::tool_button(ui, &p, Icon::Close, false, "Close (Esc)") || esc { s.find.goto = false; ctx.memory_mut(|m| m.request_focus(id)); }
            });
        });
    }
    let matches = if s.find.open { syntax::find_all(&s.proj.docs[i].text, &s.find.text) } else { vec![] };
    let cur_match = if matches.is_empty() { None } else { Some(s.find.idx % matches.len()) };
    if let Some((a, b)) = jump {
        let ca = s.proj.docs[i].text[..a].chars().count(); let cb = s.proj.docs[i].text[..b].chars().count();
        if let Some(mut st) = egui::TextEdit::load_state(&ctx, id) { st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(ca), egui::text::CCursor::new(cb)))); st.store(&ctx, id); }
    }
    // jump from a message: put the caret at the start of the line and scroll to it
    let mut scroll_line: Option<usize> = None;
    if let Some((di, line)) = s.jump { if di == i && s.jump_view.map_or(true, |v| v == (i, view)) {
        s.jump_view = None;
        s.active_view = (i, view);
        let text = &s.proj.docs[i].text;
        let col = s.find.goto_col.take().map_or(0, |c| (c - 1).min(text.split('\n').nth(line.saturating_sub(1)).map_or(0, |l| l.chars().count())));
        let idx: usize = text.split('\n').take(line.saturating_sub(1)).map(|l| l.chars().count() + 1).sum::<usize>() + col;
        let mut st = egui::TextEdit::load_state(&ctx, id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(idx))));
        st.store(&ctx, id);
        if s.jump_focus { ctx.memory_mut(|m| m.request_focus(id)); }
        s.jump_focus = true;
        scroll_line = Some(line);
        s.jump = None;
    } }
    let mut changed = editor_tool_keys(&ctx, id, s, i, view);
    changed |= editor_keys(&ctx, id, &mut s.proj.docs[i].text);
    let mut caret_at: Option<egui::Pos2> = None;
    // a template to insert at the caret (Language Templates dialog): one change of the text, the caret ends after it, the editor gets the focus; the view the user works in takes it
    if let Some(snip) = if s.active_view == (i, view) { s.insert.take() } else { None } {
        if s.proj.docs[i].lang == Lang::Verilog {
            let doc = &mut s.proj.docs[i];
            let len = doc.text.chars().count();
            // the caret of another file (or none yet) means: append at the end
            let (a, b) = if s.cur_chars.0 == i { (s.cur_chars.1, s.cur_chars.2) } else { (len, len) };
            let old_text = doc.text.clone();
            let caret = editor::insert_snippet(&mut doc.text, a.min(len), b.min(len), &snip);
            push_undo(&ctx, id, &old_text, (a.min(len), b.min(len)));
            let mut st = egui::TextEdit::load_state(&ctx, id).unwrap_or_default();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(caret))));
            st.store(&ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
            s.cur_chars = (i, caret, caret);
            changed = true;
        }
    }
    // Ctrl+wheel over the editor: smooth font size (0.5 pt per wheel notch, scaled by the wheel delta); Ctrl+plus/minus/0 are handled globally
    if ui.rect_contains_pointer(ui.max_rect()) {
        let notches: f32 = ctx.input(|x| x.events.iter().map(|e| match e {
            egui::Event::MouseWheel { unit, delta, modifiers, .. } if modifiers.command || modifiers.ctrl => {
                (match unit { egui::MouseWheelUnit::Point => delta.y / 120.0, egui::MouseWheelUnit::Line => delta.y, egui::MouseWheelUnit::Page => delta.y * 5.0 })
            }
            _ => 0.0,
        }).sum());
        if notches != 0.0 { s.set_editor_pt(s.cfg.editor_pt + 0.5 * notches); }
    }
    let font = FontId::monospace(s.cfg.editor_pt);
    let row_h = ui.fonts_mut(|f| f.row_height(&font));
    let cw = ui.fonts_mut(|f| f.glyph_width(&font, ' '));
    let lines = s.proj.docs[i].text.split('\n').count().max(1);
    let digits = lines.to_string().len().max(2);
    let gutter_w = digits as f32 * (cw + 0.6) + 34.0;
    let avail = ui.available_size();
    let mut caret: Option<(usize, usize)> = None;
    let mut chars: Option<(usize, usize)> = None;
    let marks: Vec<(usize, Sev)> = s.markers.iter().filter(|m| m.0 == name).map(|m| (m.1, m.2)).collect();
    // N-06: findings of the check while typing for this file: (line, is an error, tooltip text)
    let lmarks: Vec<(usize, bool, String)> = if s.cfg.live_check { s.live.marks.iter().filter(|m| m.file == name).map(|m| (m.line, m.sev == similera_core::messages::Sev::Error, format!("{}: {}", m.id, m.text))).collect() } else { vec![] };
    let hover_at = ctx.input(|x| x.pointer.hover_pos());
    // sync scrolling (GS-15, optional, off by default): the pane under the pointer leads (else the one the user works in); the other pane takes its vertical offset
    let hovered = ctx.input(|x| x.pointer.hover_pos()).map_or(false, |q| ui.max_rect().contains(q));
    if hovered { s.hover_cur = Some((i, view)); }
    let syncing = s.cfg.sync_scroll && s.central_n >= 2;
    let lead = if s.sync_hover.is_some() { s.sync_hover == Some((i, view)) } else { mine };
    let mut sa = egui::ScrollArea::both().id_salt(("ed_scroll", i, view)).auto_shrink([false, false]);
    if syncing && !lead { if let Some(y) = s.sync_y { sa = sa.vertical_scroll_offset(y); } }
    // the right-click menu: a right press keeps the selection it is made for (the text field would drop it), and its items act as the keys do
    let right_press = ctx.input(|x| x.pointer.button_pressed(egui::PointerButton::Secondary));
    let before = if right_press { egui::text_edit::TextEditState::load(&ctx, id).and_then(|t| t.cursor.char_range()).filter(|r| !r.is_empty()) } else { None };
    let mut menu: Option<Vec<egui::Event>> = None;
    let sout = sa.show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (gr, gp) = ui.allocate_painter(vec2(gutter_w, (lines as f32 * row_h + 8.0).max(avail.y)), Sense::hover());
            gp.rect_filled(gr.rect, CornerRadius::ZERO, p.editor);
            let doc = &mut s.proj.docs[i];
            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _w: f32| {
                let job = syntax::job(text.as_str(), lang, &p, &font, &matches, cur_match);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let out = egui::TextEdit::multiline(&mut doc.text).id(id).font(egui::TextStyle::Monospace).frame(egui::Frame::NONE).margin(Margin::symmetric(8, 4))
                .desired_width(f32::INFINITY).desired_rows(((avail.y / row_h) as usize).max(4)).code_editor().lock_focus(true).layouter(&mut layouter).show(ui);
            changed |= out.response.changed();
            if let (Some(r), true) = (before, out.response.contains_pointer()) {
                let mut st = out.state.clone(); st.cursor.set_char_range(Some(r)); st.store(&ctx, id);
                ctx.data_mut(|d| d.insert_temp(id.with("menu_sel"), r));
            } else if right_press { ctx.data_mut(|d| d.remove::<egui::text::CCursorRange>(id.with("menu_sel"))); }
            out.response.context_menu(|ui| { if let Some(v) = edit_menu(ui) { menu = Some(v); ui.close(); } });
            let cur_idx = out.cursor_range.map(|c| c.primary.index.0);
            if let Some(cr) = out.cursor_range { chars = Some((cr.secondary.index.0, cr.primary.index.0)); caret_at = Some(out.galley_pos + out.galley.pos_from_cursor(cr.primary).left_bottom().to_vec2()); }
            let cur_rc = cur_idx.map(|ix| row_col(&doc.text, ix)); let cur_row = cur_rc.map(|x| x.0 - 1);
            if let Some(rc) = cur_rc { caret = Some(rc); }
            let lp = out.response.ctx.layer_painter(out.response.layer_id);
            for (k, row) in out.galley.rows.iter().enumerate() {
                let y = out.galley_pos.y + row.pos.y;
                let hi = Some(k) == cur_row;
                if hi { gp.rect_filled(Rect::from_min_size(pos2(gr.rect.left(), y), vec2(gutter_w, row.height())), CornerRadius::ZERO, p.cur_line); lp.rect_filled(Rect::from_min_size(pos2(out.response.rect.left(), y), vec2(out.response.rect.width().max(avail.x), row.height())), CornerRadius::ZERO, p.cur_line); }
                gp.text(pos2(gr.rect.right() - 10.0, y + row.height() * 0.5), Align2::RIGHT_CENTER, (k + 1).to_string(), FontId::monospace((s.cfg.editor_pt - 1.0).max(8.0)), if hi { p.text } else { p.gutter });
                if let Some((_, sev)) = marks.iter().filter(|m| m.0 == k + 1).max_by_key(|m| (m.1 == Sev::Error) as u8) {
                    let c = if *sev == Sev::Error { p.err } else { p.warn };
                    gp.circle_filled(pos2(gr.rect.left() + 11.0, y + row.height() * 0.5), 4.0, c);
                    lp.rect_filled(Rect::from_min_size(pos2(out.response.rect.left(), y), vec2(out.response.rect.width().max(avail.x), row.height())), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 22));
                }
                // N-06: a wavy underline under the text of a line with a finding, a square in the gutter, the findings as a tooltip
                let lm: Vec<&(usize, bool, String)> = lmarks.iter().filter(|m| m.0 == k + 1).collect();
                if !lm.is_empty() {
                    let c = if lm.iter().any(|m| m.1) { p.err } else { p.warn };
                    let line_txt = doc.text.split('\n').nth(k).unwrap_or("");
                    let lead = line_txt.chars().take_while(|ch| ch.is_whitespace()).count();
                    let n = line_txt.chars().count().max(lead + 3);
                    let (x0, x1) = (out.galley_pos.x + row.pos.x + lead as f32 * cw, out.galley_pos.x + row.pos.x + n as f32 * cw);
                    let yb = y + row.height() - 2.0;
                    let mut pts = vec![]; let mut x = x0; let mut up = true;
                    while x <= x1 { pts.push(pos2(x, if up { yb - 1.5 } else { yb + 0.5 })); x += 2.5; up = !up; }
                    lp.add(egui::Shape::line(pts, Stroke::new(1.2, c)));
                    if !marks.iter().any(|m| m.0 == k + 1) { gp.rect_filled(Rect::from_center_size(pos2(gr.rect.left() + 11.0, y + row.height() * 0.5), vec2(7.0, 7.0)), CornerRadius::same(1), c); }
                    let in_row = hover_at.map_or(false, |q| q.y >= y && q.y < y + row.height() && q.x >= gr.rect.left() && q.x <= x1.max(x0 + 3.0 * cw));
                    if in_row { let _ = egui::Response::clone(&out.response).on_hover_text_at_pointer(lm.iter().map(|m| m.2.as_str()).collect::<Vec<_>>().join("\n")); }
                }
            }
            gp.vline(gr.rect.right() - 0.5, gr.rect.y_range(), Stroke::new(1.0, p.border));
            // bracket matching
            if let Some(ix) = cur_idx {
                if let Some((a, b)) = editor::match_bracket(&doc.text, ix) {
                    for q in [a, b] {
                        let r = out.galley.pos_from_cursor(egui::text::CCursor::new(q));
                        let rr = Rect::from_min_size(out.galley_pos + r.min.to_vec2(), vec2(cw, r.height()));
                        lp.rect_filled(rr, CornerRadius::same(2), Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 60));
                        lp.rect_stroke(rr, CornerRadius::same(2), Stroke::new(1.0, p.accent), StrokeKind::Inside);
                    }
                }
            }
            if let Some(line) = scroll_line {
                if let Some(row) = out.galley.rows.get(line.saturating_sub(1)) { ui.scroll_to_rect(Rect::from_min_size(pos2(out.galley_pos.x, out.galley_pos.y + row.pos.y - 2.0 * row_h), vec2(10.0, row.height() + 4.0 * row_h)), Some(egui::Align::Center)); }
            }
        });
    });
    // the list of completions under the caret; it follows the typing and closes when nothing fits
    if s.compl.as_ref().map_or(false, |c| c.view == (i, view)) {
        let at = chars.map(|c| c.1).unwrap_or(s.cur_chars.2);
        let items = s.completions(i, at);
        let mut take = None;
        if items.is_empty() { s.compl = None; }
        if let Some(c) = &mut s.compl {
            c.items = items; c.sel = c.sel.min(c.items.len() - 1);
            let pos = caret_at.or(ctx.data(|d| d.get_temp(id.with("compl_at")))).unwrap_or(ui.max_rect().center());
            ctx.data_mut(|d| d.insert_temp(id.with("compl_at"), pos));
            let r = egui::Area::new(id.with("compl")).order(egui::Order::Foreground).fixed_pos(pos).constrain(true).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    for (k, t) in c.items.iter().enumerate() { if ui.selectable_label(k == c.sel, RichText::new(t).monospace()).clicked() { take = Some(t.clone()); } }
                });
            });
            c.rect = r.response.rect;
        }
        if let Some(t) = take { s.compl = None; complete_with(&ctx, id, &mut s.proj.docs[i].text, at, &t); changed = true; }
    }
    if let Some(v) = menu {
        // the click on the menu took the keyboard from the text field, which drops its selection then: both are given back
        if let (Some(r), Some(mut st)) = (ctx.data(|d| d.get_temp::<egui::text::CCursorRange>(id.with("menu_sel"))), egui::text_edit::TextEditState::load(&ctx, id)) { st.cursor.set_char_range(Some(r)); st.store(&ctx, id); }
        ctx.memory_mut(|m| m.request_focus(id));
        s.acts.push(Act::Keys(v));
    }
    if syncing && lead { s.sync_y = Some(sout.state.offset().y); }
    if changed { s.invalidate(); s.live.touch(Instant::now()); }
    if s.active_view == (i, view) {
        if let Some(c) = caret { s.cur = c; }
        if let Some((a, b)) = chars { s.cur_chars = (i, a, b); }
    }
    if s.find.open && mine && ui.input(|x| x.key_pressed(egui::Key::Escape)) { s.find.open = false; }
}

/// The editor's right-click menu: the events of the chosen item, the ones its keys give.
fn edit_menu(ui: &mut Ui) -> Option<Vec<egui::Event>> {
    let mut v = None;
    if ui.add(egui::Button::new("Cut").shortcut_text("Ctrl+X")).clicked() { v = Some(vec![egui::Event::Cut]); }
    if ui.add(egui::Button::new("Copy").shortcut_text("Ctrl+C")).clicked() { v = Some(vec![egui::Event::Copy]); }
    if ui.add(egui::Button::new("Paste").shortcut_text("Ctrl+V")).clicked() { v = Some(export::paste_events(ui.ctx())); }
    ui.separator();
    if ui.add(egui::Button::new("Select All").shortcut_text("Ctrl+A")).clicked() {
        v = Some(vec![egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
    }
    ui.separator();
    for (t, k, key) in [("Comment or Uncomment", "Ctrl+/", egui::Key::Slash), ("Complete Word", "Ctrl+Space", egui::Key::Space)] {
        if ui.add(egui::Button::new(t).shortcut_text(k)).clicked() { v = Some(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]); }
    }
    v
}

fn row_col(text: &str, char_idx: usize) -> (usize, usize) {
    let mut row = 1; let mut col = 1;
    for (k, ch) in text.chars().enumerate() { if k >= char_idx { break; } if ch == '\n' { row += 1; col = 1; } else { col += 1; } }
    (row, col)
}

fn sev_color(p: &Palette, s: Sev) -> Color32 { match s { Sev::Error => p.err, Sev::Warning => p.warn, Sev::Info => p.info } }
fn tool_color(p: &Palette, t: &str) -> Color32 {
    match t { "yosys" => p.kw, "nextpnr" => p.ty, "fpga-as" => p.sys, "iverilog" | "vvp" | "sim" => p.ok, "openFPGALoader" => p.warn, _ => p.dim }
}

fn output_panel(ui: &mut Ui, s: &mut Shell) {
    let p = s.p;
    egui::Frame::new().fill(p.raised).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        // the row wraps: one that is wider than the pane widened the lists below it too, and their right end (times, buttons) was out of sight
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (t, name) in [(OutTab::Messages, "Messages"), (OutTab::Consoles, "Consoles"), (OutTab::Reports, "Reports")] {
                let sel = s.out_tab == t;
                let g = ui.painter().layout_no_wrap(name.into(), FontId::proportional(14.0), p.text);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 22.0, 26.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                a11y::selected(&resp, &name.to_string(), sel);
                if sel { ui.painter().rect_filled(r, CornerRadius::same(5), p.accent_soft); ui.painter().rect_filled(Rect::from_min_max(pos2(r.left() + 6.0, r.bottom() - 2.0), pos2(r.right() - 6.0, r.bottom())), CornerRadius::same(1), p.accent); }
                else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(5), p.hover); }
                ui.painter().text(r.center(), Align2::CENTER_CENTER, name, FontId::proportional(14.0), if sel { p.text } else { p.dim });
                if resp.clicked() { s.out_tab = t; }
            }
            ui.add_space(10.0);
            if s.out_tab == OutTab::Messages { msgview::header(ui, &p, &mut s.mv, &s.msgs); }
            ui.add_space(6.0);
            if wave::chip_button(ui, &p, "Clear") { match s.out_tab { OutTab::Messages => { s.msgs.clear(); s.markers.clear(); s.mv.sel = None; s.run_marks.clear(); } OutTab::Consoles => s.con.clear_view(), OutTab::Reports => { s.report = None; s.cells.clear(); s.rep.clear(); } } }
        });
    });
    ui.painter().hline(ui.min_rect().x_range(), ui.min_rect().bottom(), Stroke::new(1.0, p.border));
    match s.out_tab {
        OutTab::Messages => {
            if let Some((good, text, next)) = s.result_line() {
                if msgview::result(ui, &p, good, &text, next.as_ref().map(|n| n.0)) { if let Some((_, a)) = next { s.acts.push(a); } }
            }
            let out = msgview::list(ui, &p, &mut s.mv, &s.msgs, "");
            if let Some((f, l)) = out.jump { s.acts.push(Act::JumpKeep(f, l)); }
            if let Some(k) = out.suppress { s.suppress_add(k); }
            if let Some(r) = out.rule { s.rule_add(r); }
            if let Some(i) = out.show_log { if let Some((st, ln)) = s.msgs[i].log_ref { let run = consoles::run_of(&s.run_marks, i); s.con.show_line(run, st, ln); s.out_tab = OutTab::Consoles; } }
        }
        OutTab::Consoles => {
            let tools = similera_core::bundle::find(None).map(|b| similera_core::bundle::Tools::from_bundle(&b));
            let env = consoles::Env { proj_dir: &s.proj.dir, tools: tools.as_ref(), running: s.job.is_some(), msgs: &s.msgs, marks: &s.run_marks };
            let o = s.con.show(ui, &p, &env, &mut s.mv);
            if let Some((f, l)) = o.jump { s.acts.push(Act::JumpKeep(f, l)); }
            if let Some(k) = o.suppress { s.suppress_add(k); }
            if let Some(i) = o.select_msg { s.mv.sel = Some(i); s.mv.scroll_to = Some(i); }
            if let Some(m) = o.toast { s.toast(Sev::Info, m); }
        }
        OutTab::Reports => {
            let o = ui_reports::show(ui, &p, &mut s.rep, &s.proj.dir, &s.cfg.tool("nextpnr"));
            if let Some((f, l)) = o.jump { s.acts.push(Act::JumpKeep(f, l)); }
            if let Some(t) = o.toast { s.toast(Sev::Info, t); }
        }    }
}

// -------------------------------------------------------------------------------------------------------- application shell

struct App { pin_applied: Option<bool>, hold_mods: Option<egui::Modifiers>, raw_pending: Vec<egui::Event>, was_max: bool, timer: Option<(Instant, u8)>, hwnd: isize, dock: DockState<Tab>, s: Shell, demo: String, frames: u32, last_layout: String, last_save: Instant, last_state: String, last_state_at: Instant, state_file: Option<String>, inject: Option<String>, docks: docks::Docks<Tab>, phone_folded: Vec<docks::Side>, overlay: Option<(docks::Side, usize)>, dock_rect: Rect, dock_dirty: u8, step_help_frame: u64, first_run_checked: bool }

/// Key of the context data that carries the step whose "Explain this step" popover should open (set by the info icons, taken by `App::step_help_window`).
pub const STEP_HELP_ID: &str = "similera_step_help";

/// The flow step key of a Flow Navigator row, by its label (`similera_core::steps::KEYS`).
fn step_key_of_label(label: &str) -> Option<&'static str> {
    Some(match label {
        "Run Simulation" => "simulate", "Waveform Simulation" => "waveform", "Check Design (Lint)" => "lint", "Run Synthesis" => "synthesize",
        "Run Implementation" => "implement", "Generate Bitstream" => "bitstream", "Program Device" => "program", _ => return None,
    })
}

/// The step explained after `key`, in the order of a lab.
fn step_after(key: &str) -> Option<&'static str> { let k = similera_core::steps::KEYS; k.iter().position(|x| *x == key).and_then(|i| k.get(i + 1)).copied() }

/// Name of the graphics adapter and its OpenGL version, from the GL context of the window (Check Environment shows it).
fn gl_renderer(frame: &eframe::Frame) -> String {
    use eframe::glow::HasContext;
    match frame.gl() {
        Some(gl) => unsafe { format!("{} (OpenGL {})", gl.get_parameter_string(eframe::glow::RENDERER), gl.get_parameter_string(eframe::glow::VERSION)) },
        None => "unknown".to_string(),
    }
}

#[cfg(test)]
fn layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Welcome, Tab::Waveform, Tab::SimView]);
    let surf = dock.main_surface_mut();
    let [center, flow] = surf.split_left(NodeIndex::root(), modes::LEFT, vec![Tab::Flow]);
    surf.split_below(flow, modes::NAV, vec![Tab::Sources]);
    // right-hand pane: Properties | Pin Assignment | Hardware (the last two are closable and re-opened from the menus)
    // (the Serial Monitor (Simulation) is not in the default layout: it comes with Board Simulation, sync_serial_tab)
    let [center, _right] = surf.split_right(center, 0.6, vec![Tab::Properties, Tab::Pins, Tab::Hardware]);
    surf.split_below(center, 0.58, vec![Tab::Output]);
    dock
}

/// The layout a project opens with (2.0.0 phase 9c, DEC-141): the mode Write without a document; the right pane is folded into its strip.
fn fresh_layout() -> (DockState<Tab>, docks::Docks<Tab>) {
    modes::arrange(&DockState::new(vec![Tab::Welcome, Tab::Waveform, Tab::SimView]), &docks::Docks::default(), modes::Mode::Write, modes::Need::default())
}

/// Which collapsible pane a tab belongs to.
fn slot_of(t: &Tab) -> Option<docks::Side> {
    match t { Tab::Flow | Tab::Sources => Some(docks::Side::Left), Tab::Properties | Tab::Pins | Tab::Hardware | Tab::Serial => Some(docks::Side::Right), Tab::Output => Some(docks::Side::Bottom), _ => None }
}

/// Tab titles (also used on the strips of collapsed panes).
/// U-8a: width of the Maximize Pane button kept free at the right end of each tab bar, and the height of the maximized tab's header.
const MAX_BTN_W: f32 = 26.0;
const MAX_HEAD_H: f32 = 30.0;

/// Width of a side pane's fold chevron at the right end of its tab bar (`dock_controls`).
const FOLD_W: f32 = 24.0;

/// Where the Maximize Pane button of a pane (its full rectangle, `LeafNode::rect`) is drawn: the right end of its tab bar, or left of the
/// fold chevron when the pane has one.
fn max_button_rect(leaf: Rect, bar_h: f32, fold: bool) -> Rect { let right = leaf.right() - if fold { FOLD_W } else { 0.0 }; Rect::from_min_size(pos2(right - MAX_BTN_W, leaf.top()), vec2(MAX_BTN_W, bar_h)) }

/// Whether the fold chevron of a side goes on pane `r` rather than on pane `b`: the rightmost one, of a column the uppermost.
fn fold_here(r: Rect, b: Rect) -> bool { if (r.right() - b.right()).abs() <= 1.0 { r.top() < b.top() } else { r.right() > b.right() } }

fn tab_title(t: &Tab) -> String {
    match t {
        Tab::Flow => "Flow Navigator".into(), Tab::Sources => "Sources".into(), Tab::Properties => "Properties".into(), Tab::Waveform => "Waveform".into(), Tab::Output => "Output".into(),
        Tab::Welcome => "Welcome".into(), Tab::SimView => "Simulation".into(), Tab::Pins => "Pin Assignment".into(), Tab::Hardware => "Hardware".into(), Tab::Schematic => "Schematic".into(), Tab::NetCompare => "Compare RTL vs netlist".into(), Tab::Board => "Board Simulation".into(), Tab::Serial => "Serial Monitor (Simulation)".into(), Tab::Device => "Device".into(), Tab::Fsm => "State Machines".into(), Tab::Mem => "Memory".into(), Tab::Timing => "Timing Constraints".into(), Tab::Cov => "Coverage".into(), Tab::Cause => "Cause".into(), Tab::Readme => "README.md".into(), Tab::Lab => "Lab 1".into(), Tab::LabPage => "Lab 1 (page)".into(), Tab::Bread => "Breadboard".into(), Tab::Editor(i) => format!("Editor {i}"), Tab::EditorView(i, n) => format!("Editor {i} [{}]", *n as usize + 1),
    }
}
fn load_layout(ndocs: usize, project: &str) -> Option<(DockState<Tab>, docks::Docks<Tab>)> {
    // layout3.json: the layout with one left column (2.0.0); layout2.json belongs to 1.0.x and is left as it is
    let text = similera_core::fsx::read_to_string(config::dir().join("layout3.json")).ok()?;
    parse_layout(&text, ndocs, project)
}

/// The mode the saved layout was arranged for (Write when the file has none).
fn saved_mode() -> modes::Mode {
    let text = similera_core::fsx::read_to_string(config::dir().join("layout3.json")).unwrap_or_default();
    serde_json::from_str::<docks::Saved<Tab>>(&text).map(|x| x.mode).unwrap_or_default()
}

/// The layout of a saved file (GS-15): a layout saved for another project keeps neither its editor tabs nor the split of the central area (document numbers of another
/// project mean nothing here); a file without a `project` key (older) loads as before. Corrupt or invalid layouts give `None` (the default layout); nothing panics.
fn parse_layout(text: &str, ndocs: usize, project: &str) -> Option<(DockState<Tab>, docks::Docks<Tab>)> {
    // the current file holds the dock tree and the collapsed panes (docks::Saved); an older one holds the bare dock tree
    let (mut d, k, saved_for): (DockState<Tab>, docks::Docks<Tab>, String) = match serde_json::from_str::<docks::Saved<Tab>>(text) { Ok(s) => (s.dock, s.docks, s.project), Err(_) => (serde_json::from_str::<DockState<Tab>>(text).ok()?, docks::Docks::default(), String::new()) };
    if !saved_for.is_empty() && saved_for != project {
        docks::remove_tabs(&mut d, &|t| matches!(t, Tab::Editor(_) | Tab::EditorView(..)));
        if docviews::central_leaves(&d) > 1 { docviews::merge(&mut d, None); }
    }
    docviews::repair(&mut d, ndocs);
    for need in [Tab::Flow, Tab::Sources, Tab::Output] { if d.find_tab(&need).is_none() && k.holder(&need).is_none() { return None; } }
    if docviews::validate(&d, &k, ndocs).is_err() { return None; }
    Some((d, k))
}

/// A status-bar text cut to `n` characters: up to the first " (" when that is short enough, else the first `n - 1` and an ellipsis.
fn status_short(t: &str, n: usize) -> String {
    if t.chars().count() <= n { return t.to_string(); }
    if let Some(i) = t.find(" (") { if t[..i].chars().count() <= n { return t[..i].to_string(); } }
    format!("{}\u{2026}", t.chars().take(n.saturating_sub(1)).collect::<String>())
}

#[cfg(test)]
mod status_short_tests {
    /// The live-check reason with a folder path is cut before the bracket; short texts stay; long texts get an ellipsis.
    #[test]
    fn status_text_fits() {
        assert_eq!(super::status_short("Live check: not run (no .v, .sv, .simsch or .xdc files in C:\\Users\\x\\similera-live\\1)", 44), "Live check: not run");
        assert_eq!(super::status_short("Live check: 0 errors, 1 warning", 44), "Live check: 0 errors, 1 warning");
        assert_eq!(super::status_short(&"x".repeat(60), 10).chars().count(), 10);
    }
}

/// Why there is no Device View for the project's part, `None` when there is one.
fn no_device_view(part: &str) -> Option<&'static str> { similera_core::floorplan::no_device_view(part) }

/// Why Program Device is off for the project's part, `None` when it is not.
fn no_load_tip(part: &str) -> Option<String> { if web::WEB { return None; } similera_core::hw::no_load(part).map(|w| format!("Program Device is off: {w}. The bitstream is in the project's build folder.")) }

fn toolbar_btn(ui: &mut Ui, p: &Palette, ic: Icon, icol: Color32, label: &str, enabled: bool, tip: &str) -> bool {
    let g = ui.painter().layout_no_wrap(label.into(), FontId::proportional(13.5), p.text);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 40.0, 30.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    guide::anchor(ui.ctx(), || format!("tool:{label}"), r);
    a11y::name(&resp, label, enabled);
    if resp.hovered() && enabled { ui.painter().rect_filled(r, CornerRadius::same(6), p.hover); }
    icons::paint(ui.painter(), pos2(r.left() + 17.0, r.center().y), 6.5, ic, if enabled { icol } else { p.dim });
    ui.painter().text(pos2(r.left() + 30.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.5), if enabled { p.text } else { p.dim });
    resp.on_hover_text(tip).clicked() && enabled
}

fn vsep(ui: &mut Ui, p: &Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(10.0, 26.0), Sense::hover());
    ui.painter().vline(r.center().x, r.shrink2(vec2(0.0, 4.0)).y_range(), Stroke::new(1.0, p.border));
}

/// SIMILERA Web: files chosen in the browser's file picker arrive here a few frames after the dialog was opened. They are announced; opening them
/// in the project needs the browser's file store (report 78, `fsx`), which is not part of this step.
/// SIMILERA Web: the title of the picker of File > Open Project from Zip (its files arrive in `App::web_picked`).
const OPEN_ZIP_TITLE: &str = "Open Project from Zip";

impl App {
    /// Unpacks a project zip into a new folder under `parent` and opens it (Open Project > From zip; File > Open Project from Zip in SIMILERA
    /// Web). True when it was unpacked; a failure is shown in the Open Project window too.
    fn open_zip(&mut self, z: &Path, parent: &Path) -> bool {
        match similera_core::projzip::unpack(z, parent) {
            Ok(d) => { self.s.say(Sev::Info, "flow", format!("{} unpacked to {}", z.display(), d.display())); self.open_project(&d); true }
            Err(e) => { self.s.say(Sev::Error, "flow", format!("Open Project from Zip: {e}")); self.s.toast(Sev::Error, e.clone()); self.s.op.err = Some(e); false }
        }
    }

    /// SIMILERA Web: files chosen in the browser's picker are written into the virtual file system where the dialog wanted them: a project zip
    /// is unpacked into the projects folder and opened; files for Add existing files / Add source files go to the uploads folder and into the
    /// wizard's list (copied into the project on Apply, as on the desktop); anything else is kept in the uploads folder. Never called on the desktop.
    fn web_picked(&mut self, p: dlgutil::Picked) {
        let up = config::dir().join("uploads");
        let mut paths = vec![];
        for (name, bytes) in &p.files {
            let n: String = name.chars().map(|c| if c == '/' || c == '\\' || c == ':' { '_' } else { c }).collect();
            let dst = up.join(if n.is_empty() { "upload".to_string() } else { n });
            match similera_core::fsx::create_dir_all(&up).and_then(|_| similera_core::fsx::write(&dst, bytes)) {
                Ok(()) => paths.push(dst),
                Err(e) => { self.s.say(Sev::Error, "web", format!("cannot store {name}: {e}")); }
            }
        }
        match p.title.as_str() {
            OPEN_ZIP_TITLE => for z in paths { if self.open_zip(&z, &config::dir().join("projects")) { let _ = similera_core::fsx::remove_file(&z); } },
            ADD_FILES_TITLE => self.src_add(&paths),
            DROP_TITLE => self.dropped(&paths),
            "Add existing files" => for x in paths { if !self.s.ep.cur.add.contains(&x) { self.s.ep.cur.add.push(x); } },
            "Add source files" => for x in paths { if !self.s.wiz.files.contains(&x) { self.s.wiz.files.push(x); } },
            t => {
                let names: Vec<String> = paths.iter().map(|x| x.display().to_string()).collect();
                let what = if t.is_empty() { String::new() } else { format!(" for \"{t}\"") };
                if !names.is_empty() {
                    self.s.say(Sev::Info, "web", format!("Received{what}: {} (this dialog cannot use a browser file yet; the files are kept there)", names.join(", ")));
                    self.s.toast(Sev::Info, format!("Received {}{what}", names.join(", ")));
                }
            }
        }
    }
}

fn pick_folder(title: &str, start: &str) -> Option<PathBuf> {
    let mut d = dlgutil::file_dialog().set_title(title); // S20: owned by the main window
    if !start.is_empty() && Path::new(start).fs_exists() { d = d.set_directory(start); }
    d.pick_folder()
}

impl App {
    fn menu(&mut self, ui: &mut Ui) {
        let busy = self.s.busy();
        let tx = self.s.p.text;
        egui::MenuBar::new().ui(ui, |ui| self.menu_items_in(ui, busy, tx));
    }

    fn menu_items_in(&mut self, ui: &mut Ui, busy: bool, tx: Color32) {
        {
            ui.menu_button(RichText::new("File").color(tx), |ui| {
                if ui.add(egui::Button::new("New Project...").shortcut_text("Ctrl+N")).clicked() { self.s.acts.push(Act::NewProject); ui.close(); }
                if ui.add(egui::Button::new("New Schematic")).on_hover_text("Draw a module from gates and flip-flops; saving it writes its Verilog into the project").clicked() { self.s.acts.push(Act::NewSchematic); ui.close(); }
                if ui.add(egui::Button::new("Open Project...").shortcut_text("Ctrl+O")).clicked() { self.s.acts.push(Act::OpenProjectDlg); ui.close(); }
                if self.s.cfg.lab_pc_mode && ui.button("Open Saved Project...").clicked() { self.s.acts.push(Act::OpenSaved); ui.close(); }
                if self.s.cfg.lab_instructor && ui.button("Check Submissions (TA)...").clicked() { self.s.ta.open = true; ui.close(); }
                ui.add_enabled_ui(!self.s.recents().is_empty(), |ui| {
                    ui.menu_button("Open Recent", |ui| {
                        for r in self.s.recents() { if ui.button(short_path(&r)).clicked() { self.s.acts.push(Act::OpenProject(PathBuf::from(&r))); ui.close(); } }
                    });
                });
                ui.separator();
                if ui.add(egui::Button::new("Save File").shortcut_text("Ctrl+S")).clicked() { self.s.acts.push(Act::Save); ui.close(); }
                if ui.add(egui::Button::new("Save All").shortcut_text("Ctrl+Shift+S")).clicked() { self.s.acts.push(Act::SaveAll); ui.close(); }
                ui.separator();
                // G-06: one zip of the project for submission (sources, constraints, memory files, the project file; build/ and waveform dumps left out)
                if ui.button("Archive Project...").on_hover_text("Save all files, then write one .zip of the project with a list of its files and their SHA-256 sums: for handing in a lab or moving the project. Build output and waveform files are left out.").clicked() { self.s.acts.push(Act::Archive(false, None)); ui.close(); }
                // SIMILERA Web: projects in and out of the browser as zip files (the Archive Project format)
                if cfg!(target_arch = "wasm32") {
                    if ui.button("Open Project from Zip...").on_hover_text("Choose a .zip written by Archive Project (or any zip holding one project folder): it is unpacked into the browser's projects folder and opened.").clicked() { dlgutil::FileDialog::new().set_title(OPEN_ZIP_TITLE).add_filter("Zip archive", &["zip"]).pick_file(); ui.close(); }
                    if ui.button("Export Project as Zip...").on_hover_text("Save all files, then download one .zip of the project (the Archive Project format).").clicked() { self.s.acts.push(Act::Archive(false, None)); ui.close(); }
                }
                if ui.button("Archive Project with Run Folders...").on_hover_text("As Archive Project, and also the run folders (logs and reports of each run, without waveform files).").clicked() { self.s.acts.push(Act::Archive(true, None)); ui.close(); }
                    if ui.button("Export Project for Vivado...").on_hover_text("Save all files, then copy the sources, constraints and memory files to a folder with create_project.tcl: running that script in Vivado (Tools > Run Tcl Script) makes a Vivado project with the same part, top module and testbench.").clicked() { self.s.acts.push(Act::ExportVivado(None)); ui.close(); }
                ui.separator();
                if ui.button("Open Waveform VCD...").clicked() { self.s.acts.push(Act::WaveOpenVcd(false)); ui.close(); }
                if ui.button("Save Waveform VCD...").clicked() { self.s.acts.push(Act::WaveSaveVcd(false)); ui.close(); }
                // SIMILERA Web: a page is closed with the browser's own tab, so there is no Exit
                if !web::WEB { ui.separator(); if ui.button("Exit").clicked() { ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close); } }
            });
            ui.menu_button(RichText::new("Edit").color(tx), |ui| {
                if ui.add(egui::Button::new("Find").shortcut_text("Ctrl+F")).clicked() { self.s.acts.push(Act::Find(false)); ui.close(); }
                if ui.add(egui::Button::new("Find and Replace").shortcut_text("Ctrl+H")).clicked() { self.s.acts.push(Act::Find(true)); ui.close(); }
                if ui.add(egui::Button::new("Find in All Files").shortcut_text("Ctrl+Shift+F")).clicked() { self.s.acts.push(Act::FindAll); ui.close(); }
                if ui.add(egui::Button::new("Go to Line...").shortcut_text("Ctrl+G")).clicked() { self.s.acts.push(Act::GoTo); ui.close(); }
                ui.separator();
                if ui.add(egui::Button::new("Comment or Uncomment").shortcut_text("Ctrl+/")).on_hover_text("Turns the selected lines into comments, or back").clicked() { self.s.acts.push(Act::EditKey(egui::Key::Slash)); ui.close(); }
                if ui.add(egui::Button::new("Complete Word").shortcut_text("Ctrl+Space")).on_hover_text("Offers the names and keywords that begin like the word before the cursor").clicked() { self.s.acts.push(Act::EditKey(egui::Key::Space)); ui.close(); }
                ui.separator();
                if ui.add(egui::Button::new("Insert Template...").shortcut_text("Ctrl+T")).clicked() { self.s.acts.push(Act::Templates); ui.close(); }
            });
            ui.menu_button(RichText::new("Flow").color(tx), |ui| {
                for (st, name, key) in [(Step::Sim, "Run Simulation", "F5"), (Step::Vwf, "Waveform Simulation", ""), (Step::Synth, "Run Synthesis", "F6"), (Step::Impl, "Run Implementation", "F7"), (Step::Bit, "Generate Bitstream", "F8")] {
                    let r = ui.add_enabled(!busy, egui::Button::new(name).shortcut_text(key));
                    // SIMILERA Web: the build steps say why they do not run here; a click gives WEB-001
                    let r = match web_need(&Act::Run(st)) { Some(n) => r.on_hover_text(web::text(n)), None => r };
                    if r.clicked() { self.s.acts.push(Act::Run(st)); ui.close(); }
                }
                ui.separator();
                if ui.add_enabled(busy, egui::Button::new("Stop")).clicked() { self.s.acts.push(Act::Stop); ui.close(); }
                let web_tip = |r: egui::Response, a: &Act, own: &str| match web_need(a) { Some(n) => r.on_hover_text(web::tip(own, n)), None => r.on_hover_text(own) };
                if web_tip(ui.add_enabled(!busy, egui::Button::new("Check Design (Lint)")), &Act::Lint, "Pre-synthesis checks: latches, logic loops, multiple drivers, width and case warnings; findings appear in Messages").clicked() { self.s.acts.push(Act::Lint); ui.close(); }
                if web_tip(ui.add_enabled(!busy, egui::Button::new("Show Schematic")), &Act::Schematic, "Block diagram of the RTL design from Yosys (modules and connections); click a box for its source line").clicked() { self.s.acts.push(Act::Schematic); ui.close(); }
                if web_tip(ui.add_enabled(!busy, egui::Button::new("Simulate Mapped Netlist")), &Act::SimNet(None), "Post-synthesis functional simulation: the testbench on the RTL and on the mapped netlist from Yosys, compared at the clock edges (no delays)").clicked() { self.s.acts.push(Act::SimNet(None)); ui.close(); }
                let off = no_load_tip(&self.s.proj.part);
                if ui.add_enabled(off.is_none(), egui::Button::new("Program Device / Hardware Manager")).on_disabled_hover_text(off.unwrap_or_default()).clicked() { self.s.acts.push(Act::Hardware); ui.close(); }
            });
            ui.menu_button(RichText::new("Tools").color(tx), |ui| {
                if ui.button("Settings...").on_hover_text("Application settings, saved for every project on this PC (gui.cfg)").clicked() { self.s.acts.push(Act::Settings(None)); ui.close(); }
                if ui.button("Edit Project...").on_hover_text("The project's files, top modules, board, part, pack and constraints (nothing is written until Save)").clicked() { self.s.acts.push(Act::EditProject); ui.close(); }
                if ui.button("Project Settings...").on_hover_text("This project's limits, saved in similera.proj").clicked() { self.s.acts.push(Act::Settings(Some(Section::Project))); ui.close(); }
                if ui.add(egui::Button::new("Language Templates").shortcut_text("Ctrl+T")).clicked() { self.s.acts.push(Act::Templates); ui.close(); }
                let own = "Tools, chip databases, folders and the board: what is missing and what to do";
                if ui.button("Check Environment...").on_hover_text(match web_need(&Act::CheckEnv) { Some(n) => web::tip(own, n), None => own.to_string() }).clicked() { self.s.acts.push(Act::CheckEnv); ui.close(); }
                ui.menu_button("Color theme", |ui| {
                    for t in theme::all_themes() { if ui.selectable_label(self.s.p.id == t.id, &t.name).clicked() { self.s.acts.push(Act::SetTheme(t.id.to_string())); ui.close(); } }
                });
                if ui.button(if self.s.p.dark { "Light theme" } else { "Dark theme" }).clicked() { self.s.acts.push(Act::ToggleTheme); ui.close(); }
            });
            ui.menu_button(RichText::new("Window").color(tx), |ui| {
                for m in modes::Mode::ALL { if ui.selectable_label(self.s.mode == m, format!("Layout: {}", m.name())).on_hover_text(m.tip()).clicked() { self.s.acts.push(Act::Mode(m)); ui.close(); } }
                if ui.button("Reset Layout").clicked() { self.s.acts.push(Act::ResetLayout); ui.close(); }
                let mx = self.s.maxed.is_some();
                if ui.add(egui::Button::new(if mx { "Restore Panes" } else { "Maximize Pane" }).shortcut_text("Ctrl+Shift+M")).on_hover_text(if mx { "Show all panes again" } else { "Show the active tab of the focused pane alone in the main area (also: the button at the right end of a tab bar, or a double-click on a tab)" }).clicked() { self.s.acts.push(Act::MaxPane(None)); ui.close(); }
                if self.s.cfg.split_view {
                    let on = self.s.central_n >= 2;
                    if ui.add(egui::Button::new(if on { "Split view: merge the panes" } else { "Split view" }).shortcut_text("Ctrl+\\")).on_hover_text(if on { "Merge the editor panes into one" } else { "Show two source files, or a source and the waveform, side by side" }).clicked() { self.s.acts.push(Act::ToggleSplit); ui.close(); }
                    if ui.checkbox(&mut self.s.cfg.sync_scroll, "Sync scrolling of the editor panes").on_hover_text("Two editor panes scroll together (vertical); off by default").changed() { self.s.settings_dirty = true; }
                }
                if ui.add(egui::Button::new("Fold or unfold the left pane").shortcut_text("Ctrl+B")).clicked() { self.s.acts.push(Act::ToggleDock(docks::Side::Left)); ui.close(); }
                if ui.add(egui::Button::new("Fold or unfold the right pane").shortcut_text("Ctrl+Alt+B")).clicked() { self.s.acts.push(Act::ToggleDock(docks::Side::Right)); ui.close(); }
                if ui.add(egui::Button::new("Fold or unfold the Output pane").shortcut_text("Ctrl+J")).clicked() { self.s.acts.push(Act::ToggleDock(docks::Side::Bottom)); ui.close(); }
                if ui.button("Reports").clicked() { self.s.acts.push(Act::ShowReports); ui.close(); }
                if ui.button("Simulation results").clicked() { self.s.acts.push(Act::ShowSim); ui.close(); }
                if ui.button("Waveform").clicked() { self.s.acts.push(Act::ShowWave); ui.close(); }
                if ui.button("Board Simulation").on_hover_text("Show the Board Simulation pane: the drawing of the project's board (hover a part for its pin). Simulate in the pane runs the design on it; nothing is sent to a board.").clicked() { self.s.acts.push(Act::Board); ui.close(); }
                if ui.button("Breadboard").on_hover_text("Parts and coloured wires on a breadboard, beside your board or alone with 74-series chips").clicked() { self.s.acts.push(Act::Bread); ui.close(); }
                if ui.button("Serial Monitor (Simulation)").on_hover_text("Text sent to and received from the design on the board's USB-UART pins, in the board simulation").clicked() { self.s.acts.push(Act::SerialMonitor); ui.close(); }
                ui.menu_button("Waveform cursors", |ui| {
                    if ui.add(egui::Button::new("Show or hide both").shortcut_text("K")).on_hover_text("Cursors A and B of the waveform views: the positions are kept").clicked() { self.s.acts.push(Act::WaveCursors(2)); ui.close(); }
                    if ui.add(egui::Button::new(if self.s.wave.show_a { "Hide cursor A" } else { "Show cursor A" })).clicked() { self.s.acts.push(Act::WaveCursors(0)); ui.close(); }
                    if ui.add(egui::Button::new(if self.s.wave.show_b { "Hide cursor B" } else { "Show cursor B" })).clicked() { self.s.acts.push(Act::WaveCursors(1)); ui.close(); }
                });
            });
            ui.menu_button(RichText::new("Help").color(tx), |ui| {
                if ui.add(egui::Button::new("Find a Command...").shortcut_text("Ctrl+Shift+P")).on_hover_text("Type a few letters of what you want to do").clicked() { self.s.acts.push(Act::Commands); ui.close(); }
                if ui.button("Welcome").clicked() { self.s.acts.push(Act::Welcome); ui.close(); }
                if ui.button("Lab 1 walkthrough (guided)").on_hover_text("Steps with buttons and ticks, from the led4 example to the board").clicked() { self.s.acts.push(Act::Lab); ui.close(); }
                if ui.button("Lab 1 walkthrough (page)").on_hover_text("The same steps as text to read").clicked() { self.s.acts.push(Act::LabPage); ui.close(); }
                if ui.button("Help Topics...").on_hover_text("The window, the shortcuts, each step, live board runs, the breadboard and the USB driver, with a search").clicked() { self.s.acts.push(Act::Help(self.s.help.topic)); ui.close(); }
                if ui.button(format!("About {}", similera_core::PRODUCT)).clicked() { self.s.acts.push(Act::About); ui.close(); }
            });
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let p = self.s.p;
        let busy = self.s.busy();
        // SIMILERA Web: the tip of a step that needs a desktop program has the explanation (a click gives WEB-001)
        let web_tip = |own: &str, a: &Act| match web_need(a) { Some(n) => web::tip(own, n), None => own.to_string() };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if toolbar_btn(ui, &p, Icon::Save, p.dim, "Save", true, "Save the open file (Ctrl+S)") { self.s.acts.push(Act::Save); }
            vsep(ui, &p);
            if toolbar_btn(ui, &p, Icon::Play, p.ok, "Run Simulation", !busy, "Compile and run the testbench (F5)") { self.s.acts.push(Act::Run(Step::Sim)); }
            if toolbar_btn(ui, &p, Icon::Board, p.ok, "Board Simulation", true, "Show Board Simulation: the project's board, drawn, run in the simulator; nothing is sent to a board") { self.s.acts.push(Act::Board); }
            vsep(ui, &p);
            if toolbar_btn(ui, &p, Icon::Gate, p.accent, "Run Synthesis", !busy, &web_tip("Yosys: synthesize for the project's part (F6)", &Act::Run(Step::Synth))) { self.s.acts.push(Act::Run(Step::Synth)); }
            if toolbar_btn(ui, &p, Icon::Route, p.accent, "Run Implementation", !busy, &web_tip("nextpnr: place and route (F7)", &Act::Run(Step::Impl))) { self.s.acts.push(Act::Run(Step::Impl)); }
            if toolbar_btn(ui, &p, Icon::Bits, p.accent, "Generate Bitstream", !busy, &web_tip("Write the bitstream (F8)", &Act::Run(Step::Bit))) { self.s.acts.push(Act::Run(Step::Bit)); }
            vsep(ui, &p);
            let off = no_load_tip(&self.s.proj.part);
            if toolbar_btn(ui, &p, Icon::Plug, p.warn, "Program Device", off.is_none(), off.as_deref().unwrap_or("Detect the board and load the bitstream into SRAM (Hardware Manager)")) { self.s.acts.push(Act::Hardware); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if wave::tool_button(ui, &p, if p.dark { Icon::Sun } else { Icon::Moon }, false, "Switch between the dark and the light theme") { self.s.acts.push(Act::ToggleTheme); }
                if self.s.cfg.split_view && wave::tool_button(ui, &p, Icon::Split, self.s.central_n >= 2, "Split view: two files, or a file and the waveform, side by side; again to merge (Ctrl+\\)") { self.s.acts.push(Act::ToggleSplit); }
                if busy && toolbar_btn(ui, &p, Icon::Stop, p.err, "Stop", true, "Stop the running step") { self.s.acts.push(Act::Stop); }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let p = self.s.p;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.add_space(8.0);
            if let Some(st) = self.s.running {
                ui.add(egui::Spinner::new().size(13.0).color(p.accent));
                let now = self.s.step_t0.elapsed().as_secs_f32();
                let phase = if self.s.phase.is_empty() { String::new() } else { format!(" ({})", self.s.phase) };
                ui.label(RichText::new(format!("{}{phase} ... {}", st.title(), stepstat::clock_text(now, self.s.step_est))).color(p.text)).on_hover_text(stepstat::estimate_tip(self.s.step_est, self.s.rest_est));
                let total = self.s.job.as_ref().map_or(1, |j| j.total).max(1);
                let frac = (self.s.steps_done as f32 + stepstat::part_done(now, self.s.step_est)) / total as f32;
                ui.add(egui::ProgressBar::new(frac.min(1.0)).desired_width(130.0).desired_height(8.0).fill(p.accent));
                ui.label(RichText::new(format!("step {} of {}", (self.s.steps_done + 1).min(total), total)).color(p.dim));
                if wave::chip_button(ui, &p, "Cancel") { self.s.acts.push(Act::Stop); }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            } else if self.s.board.sim.running() {
                // a board simulation is no flow step: the program is busy all the same
                ui.add(egui::Spinner::new().size(13.0).color(p.accent));
                let sim = &self.s.board.sim;
                ui.label(RichText::new(if sim.building() { "Preparing the board simulation ..." } else if sim.live() { "Board simulation: live" } else { "Board simulation ..." }).color(p.text));
            } else {
                icons::paint(ui.painter(), pos2(ui.cursor().left() + 7.0, ui.cursor().center().y), 4.5, Icon::Check, p.ok);
                ui.add_space(18.0);
                ui.label(RichText::new("Ready").color(p.dim));
            }
            // SIMILERA Web on a narrow page (phones): project and part are in the title bar; here they would run under the right-hand side
            if !(web::WEB && ui.ctx().content_rect().width() < web::NARROW_W) {
                ui.separator();
                ui.label(RichText::new(format!("Project: {}", self.s.proj.name)).color(p.dim));
                ui.label(RichText::new(format!("Part: {}", self.s.proj.part)).color(p.dim));
                ui.label(RichText::new(format!("Top: {}", if self.s.proj.top.is_empty() { "-" } else { &self.s.proj.top })).color(p.dim));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Ln {}, Col {}", self.s.cur.0, self.s.cur.1)).monospace().color(p.dim));
                ui.separator();
                if self.s.cfg.live_check && !web::WEB {
                    let (t, lv) = self.s.live.summary();
                    let c = match lv { Some(similera_core::messages::Sev::Error) => p.err, Some(_) => p.warn, None => p.dim };
                    // a long reason (a folder path) would run over the project's name and part on the left: shortened, in full on hover
                    let short = status_short(&t, 44);
                    let r = ui.label(RichText::new(short).color(c));
                    if t.chars().count() > 44 { r.on_hover_text(t.as_str()); }
                    ui.separator();
                }
                let (e, w) = (self.s.count_run(Sev::Error), self.s.count_run(Sev::Warning));
                let tip = "Messages of the latest run (all messages: Messages panel)";
                ui.label(RichText::new(count_of(w, "warning")).color(if w > 0 { p.warn } else { p.dim })).on_hover_text(tip);
                ui.label(RichText::new(count_of(e, "error")).color(if e > 0 { p.err } else { p.dim })).on_hover_text(tip);
                // review F3: says which count this is, beside the live check of the open files
                if ui.ctx().content_rect().width() >= 700.0 { ui.label(RichText::new("Messages:").color(p.dim)).on_hover_text(tip); }
            });
        });
    }

    fn set_theme(&mut self, ctx: &egui::Context, id: &str) {
        let p = theme::palette_by_id(id);
        self.s.cfg.theme = p.id.to_string(); self.s.cfg.dark = p.dark; self.s.p = p;
        theme::apply(ctx, &self.s.p); self.s.cfg.save();
    }

    fn show_tab(&mut self, t: Tab) {
        self.restore_panes();
        if let Some(side) = self.docks.holder(&t) { self.expand_dock(side); }
        if self.dock.find_tab(&t).is_none() { self.dock.push_to_focused_leaf(t); }
        if let Some(path) = self.dock.find_tab(&t) { let _ = self.dock.set_active_tab(path); }
    }

    /// Shows a tab that belongs in the central area (the schematic): when it is closed it opens in the last-active central pane, not in the pane that has the focus now (a click on a Flow Navigator row has put the focus on the left pane, which is far too narrow for a diagram).
    fn show_central_tab(&mut self, t: Tab) {
        if self.s.maxed == Some(t) && self.dock.find_tab(&t).is_some() { return; }   // shown already, alone: it stays maximized
        self.restore_panes();
        if self.dock.find_tab(&t).is_none() {
            let anchor = self.s.last_central.and_then(|a| self.dock.find_tab(&a)).or_else(|| [Tab::Waveform, Tab::Welcome, Tab::SimView].into_iter().find_map(|a| self.dock.find_tab(&a)));
            if let Some(path) = anchor { self.dock.set_focused_node_and_surface(path.node_path()); }
            self.dock.push_to_focused_leaf(t);
        }
        if let Some(path) = self.dock.find_tab(&t) { let _ = self.dock.set_active_tab(path); }
    }

    /// The breadboard of a project whose board can stand beside one is shown in Board Simulation (`on`; None: the other way round); any other, for
    /// example 74-series chips with a 5 V supply, in its own tab. True: it is the one in Board Simulation.
    fn show_bread(&mut self, on: Option<bool>) -> bool {
        if !self.bread_inside() { self.s.board.bread = false; self.show_central_tab(Tab::Bread); return false; }
        self.s.board.bread = on.unwrap_or(!self.s.board.bread);
        if self.s.maxed == Some(Tab::Bread) { self.restore_panes(); }
        self.s.board_seen = true;
        self.show_central_tab(Tab::Board);
        // one drawing at a time
        if self.dock.find_tab(&Tab::Bread).is_some() { docks::remove_tabs(&mut self.dock, &|t| *t == Tab::Bread); self.dock_dirty = 2; }
        true
    }
    /// A project with a breadboard opens Board Simulation with it, also the project that is open when the program starts.
    fn bread_at_open(&mut self) { self.s.board.bread = self.s.proj.dir.join(similera_core::breadboard::FILE).fs_is_file() && self.bread_inside(); }
    /// Does the project's breadboard belong beside its board? Reads both.
    fn bread_inside(&mut self) -> bool {
        self.s.board.load_for_part(&self.s.proj.part);
        let pack = self.s.board.parts().0.cloned();
        self.s.bread.open(&self.s.proj, pack.as_ref());
        self.s.board.takes_bread() && !self.s.bread.doc.board.is_empty()
    }

    /// Shows the Serial Monitor (Simulation): when it is closed it opens in its own leaf under the right-hand pane's tabs (Properties, Pin Assignment,
    /// Hardware), so the board and its serial text are seen together.
    fn show_serial_tab(&mut self) {
        self.restore_panes();
        let t = Tab::Serial;
        if [Tab::Properties, Tab::Pins, Tab::Hardware, Tab::Serial].iter().any(|a| self.docks.holder(a).is_some()) { self.expand_dock(docks::Side::Right); }
        if self.dock.find_tab(&t).is_none() {
            match [Tab::Hardware, Tab::Pins, Tab::Properties].into_iter().find_map(|a| self.dock.find_tab(&a)).filter(|p| p.surface == egui_dock::SurfaceIndex::main()) {
                Some(path) => { self.dock.main_surface_mut().split_below(path.node, 0.62, vec![t]); }
                None => { self.show_tab_in_right(t); return; }
            }
            self.dock_dirty = 2;
        }
        if let Some(path) = self.dock.find_tab(&t) { let _ = self.dock.set_active_tab(path); }
    }

    /// The Serial Monitor (Simulation) follows Board Simulation: it is shown under the right-hand pane while the Board Simulation tab is visible (the
    /// active tab of a pane) and the design has a port on the USB-UART pins, and hidden when that tab is not visible. Closed by the user, it stays
    /// closed until the Serial button or the View menu opens it. A folded right-hand pane is left as it is.
    fn sync_serial_tab(&mut self) {
        if self.s.maxed.is_some() || self.docks.slot(docks::Side::Right).collapsed || self.docks.holder(&Tab::Serial).is_some() { return; }
        let board_shown = self.dock.iter_leaves().any(|(_, l)| l.tabs.get(l.active.0) == Some(&Tab::Board));
        let open = self.dock.find_tab(&Tab::Serial).is_some();
        if board_shown && !open && !self.s.serial_closed {
            let uart = self.s.board.map_of(&self.s.proj).map_or(false, |m| similera_core::boardsim::parts::has(&m, "uart"));
            if uart { self.show_serial_tab(); }
        } else if !board_shown && open {
            docks::remove_tabs(&mut self.dock, &|t| *t == Tab::Serial);
            self.dock_dirty = 2;
        }
    }

    /// Shows a tab of the right-hand pane (Pin Assignment, Hardware): when it was closed it comes back next to Properties (or next to any right-pane tab).
    fn show_tab_in_right(&mut self, t: Tab) {
        self.restore_panes();
        if self.docks.holder(&Tab::Properties).or(self.docks.holder(&Tab::Pins)).or(self.docks.holder(&Tab::Hardware)).is_some() { self.expand_dock(docks::Side::Right); }
        if self.dock.find_tab(&t).is_none() {
            let anchor = [Tab::Properties, Tab::Pins, Tab::Hardware].into_iter().find_map(|a| self.dock.find_tab(&a));
            match anchor { Some(path) => { self.dock.set_focused_node_and_surface(path.node_path()); self.dock.push_to_focused_leaf(t); } None => self.dock.push_to_focused_leaf(t) }
        }
        if let Some(path) = self.dock.find_tab(&t) { let _ = self.dock.set_active_tab(path); }
    }

    // ---- U-8a: maximize one pane. The dock tree, `Docks` and layout3.json are never changed: while a pane is maximized the central panel skips
    // DockArea and draws SIMILERA's header (title, Restore Panes) and that tab alone (`dock_ui`).

    /// Maximize the pane of `t` (None: the active tab of the focused pane), or restore the panes when one is maximized.
    fn toggle_max(&mut self, t: Option<Tab>) {
        if self.s.maxed.is_some() { self.restore_panes(); return; }
        let t = t.or_else(|| { let l = self.dock.focused_leaf().and_then(|np| self.dock.leaf(np).ok()); l.and_then(|l| l.tabs.get(l.active.0).copied()) }).or(self.s.last_central);
        if let Some(t) = t.filter(|t| self.dock.find_tab(t).is_some()) { self.s.maxed = Some(t); self.overlay = None; }
    }

    fn restore_panes(&mut self) { self.s.maxed = None; }

    /// The active tab of every pane (a change while a pane is maximized restores the panes: the user asked to see another tab).
    fn active_tabs(&self) -> Vec<Tab> { self.dock.iter_leaves().filter_map(|(_, l)| l.tabs.get(l.active.0).copied()).collect() }

    /// The saved form of the layout (layout3.json).
    fn layout_json(&self) -> Option<String> { serde_json::to_string(&docks::Saved { dock: self.dock.clone(), docks: self.docks.clone(), project: self.s.proj.dir.display().to_string(), mode: self.s.mode }).ok() }

    fn save_layout(&mut self) {
        if let Some(j) = self.layout_json() { if j != self.last_layout { let _ = similera_core::fsx::create_dir_all(config::dir()); let _ = similera_core::fsx::write(config::dir().join("layout3.json"), &j); self.last_layout = j; } }
    }

    /// The central area: the dock tree with a Maximize Pane button at the right end of each tab bar, or the maximized tab under its header.
    fn dock_ui(&mut self, ui: &mut Ui) {
        self.dock_rect = ui.max_rect();
        self.s.dock_h = ui.available_height();
        if let Some(t) = self.s.maxed { if self.dock.find_tab(&t).is_none() { self.s.maxed = None; } }
        self.s.tab_rects.clear();
        if let Some(t) = self.s.maxed { self.maxed_ui(ui, t); return; }
        let p = self.s.p;
        let mut style = theme::dock_style(ui.style(), &p);
        // the button, and left of a side pane's fold chevron when the pane has one (the same space on every bar, so the tabs line up)
        style.tab_bar.inner_margin.right = (MAX_BTN_W + FOLD_W) as i8;
        let bar_h = style.tab_bar.height;
        DockArea::new(&mut self.dock).style(style).show_add_buttons(false).show_close_buttons(true).draggable_tabs(true).show_leaf_collapse_buttons(false).show_leaf_close_all_buttons(false)
            .show_inside(ui, &mut View { s: &mut self.s });
        let folds = self.fold_leaves();
        let leaves: Vec<(Rect, Tab)> = self.dock.iter_leaves().filter(|(np, _)| np.surface.is_main())
            .filter_map(|(_, l)| l.tabs.get(l.active.0).map(|t| (l.rect, *t))).filter(|(r, _)| r.is_finite() && r.width() > 4.0 * MAX_BTN_W).collect();
        for (r, mut t) in leaves {
            let b = max_button_rect(r, bar_h, folds.contains(&r));
            let resp = ui.interact(b, egui::Id::new(("max_pane", b.min.x as i32, b.min.y as i32)), Sense::click());
            let title = View { s: &mut self.s }.title(&mut t).text().trim_end_matches(|c| c == ' ' || c == '\u{2022}').to_string();
            crate::a11y::name(&resp, &format!("Maximize Pane: {title}"), true);
            if resp.hovered() { ui.painter().rect_filled(b.shrink2(vec2(3.0, 5.0)), CornerRadius::same(4), p.hover); }
            icons::paint(ui.painter(), b.center(), 6.0, Icon::Maximize, if resp.hovered() { p.text } else { p.dim });
            if resp.on_hover_text(format!("Maximize Pane: show {title} alone in the main area (Ctrl+Shift+M; a double-click on a tab does the same)")).clicked() { self.s.acts.push(Act::MaxPane(Some(t))); }
        }
    }

    /// The panes that carry a fold chevron (`dock_controls`): for each side pane that is open, its rightmost pane, of a column the uppermost.
    fn fold_leaves(&self) -> Vec<Rect> {
        docks::Side::ALL.into_iter().filter(|s| !self.docks.slot(*s).collapsed).filter_map(|side| {
            self.dock.iter_leaves().filter(|(_, l)| l.rect.is_finite() && l.tabs.iter().any(|t| slot_of(t) == Some(side))).map(|(_, l)| l.rect).reduce(|b, r| if fold_here(r, b) { r } else { b })
        }).collect()
    }

    /// The maximized tab: SIMILERA's header (the tab's title, Restore Panes) and the tab's content under it.
    fn maxed_ui(&mut self, ui: &mut Ui, t: Tab) {
        let p = self.s.p;
        let full = ui.max_rect();
        let head = Rect::from_min_size(full.min, vec2(full.width(), MAX_HEAD_H));
        ui.painter().rect_filled(head, CornerRadius::ZERO, p.raised);
        ui.painter().line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0, p.border));
        let mut tab = t;
        let (title, id) = { let mut v = View { s: &mut self.s }; (v.title(&mut tab).text().to_string(), v.id(&mut tab)) };
        let mut hui = ui.new_child(egui::UiBuilder::new().max_rect(head.shrink2(vec2(10.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let tr = hui.add(egui::Label::new(RichText::new(&title).color(p.text)).sense(Sense::click())).on_hover_text("Double-click to restore the panes");
        hui.painter().line_segment([pos2(tr.rect.left(), head.bottom() - 1.5), pos2(tr.rect.right(), head.bottom() - 1.5)], Stroke::new(2.0, p.accent));
        if tr.double_clicked() { self.s.acts.push(Act::MaxPane(None)); }
        hui.add_space(10.0);
        hui.label(RichText::new("maximized").size(11.5).color(p.dim));
        hui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = "Restore Panes";
            let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(13.0), p.text);
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 34.0, 24.0), Sense::click());
            crate::a11y::name(&resp, text, true);
            if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(4), p.hover); }
            icons::paint(ui.painter(), pos2(r.left() + 14.0, r.center().y), 6.0, Icon::Restore, if resp.hovered() { p.text } else { p.dim });
            ui.painter().galley(pos2(r.left() + 26.0, r.center().y - g.size().y / 2.0), g, p.text);
            if resp.on_hover_text("Show all panes again (Ctrl+Shift+M)").clicked() { self.s.acts.push(Act::MaxPane(None)); }
        });
        let body = Rect::from_min_max(pos2(full.min.x, head.max.y), full.max);
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt(id).layout(egui::Layout::top_down(egui::Align::Min)));
        bui.set_clip_rect(body.intersect(ui.clip_rect()));
        View { s: &mut self.s }.ui(&mut bui, &mut tab);
    }

    // ---- collapsible docks (docks.rs): the left pane (Flow Navigator, Sources), the right pane (Properties, Pin Assignment, Hardware) and the Output pane fold into strips
    fn toggle_dock(&mut self, side: docks::Side) { if self.docks.slot(side).collapsed { self.expand_dock(side); } else { self.collapse_dock(side); } }

    fn collapse_dock(&mut self, side: docks::Side) {
        let measure = |l: &egui_dock::LeafNode<Tab>| match side { docks::Side::Bottom => (l.rect.min.y, l.rect.height()), docks::Side::Right => (l.rect.min.y, l.rect.width()), docks::Side::Left => (l.rect.min.x + l.rect.min.y * 0.001, l.rect.width()) };
        self.docks.collapse(&mut self.dock, side, &|t| slot_of(t) == Some(side), &measure);
        self.overlay = None; self.dock_dirty = 2; // the rebuilt tree has no drawn rectangles yet: do not save it before the next frames
    }

    fn expand_dock(&mut self, side: docks::Side) {
        self.restore_panes();
        // GS-15: the central area is the union of all central panes (a pane docked at the right or the bottom sits next to the whole area, not next to its first pane)
        let central = (docviews::central_width(&self.dock), docviews::central_height(&self.dock));
        self.docks.expand(&mut self.dock, side, &docviews::is_central, self.dock_rect.width(), central);
        self.overlay = None; self.dock_dirty = 2;
    }

    // ---- split view (GS-15; docviews.rs holds the operations on the tree)

    /// The active tab of the central pane that has the focus (the pane the user last clicked).
    fn focused_central_tab(&self) -> Option<Tab> {
        let np = self.dock.focused_leaf()?;
        let l = self.dock.leaf(np).ok()?;
        if !l.tabs.iter().any(docviews::is_central) { return None; }
        l.tabs.get(l.active.0).copied()
    }

    /// Makes `tab` the active tab of its pane, focuses that pane, and (for a source) makes it the view the user works in.
    fn focus_tab(&mut self, tab: Tab) {
        if let Some(path) = self.dock.find_tab(&tab) { let _ = self.dock.set_active_tab(path); self.dock.set_focused_node_and_surface(path.node_path()); }
        if let Some(i) = docviews::doc_of(&tab) { self.s.active_view = (i, if let Tab::EditorView(_, n) = tab { n } else { 0 }); self.s.active_doc = i; self.s.sel_src = i; }
        if docviews::is_central(&tab) { self.s.last_central = Some(tab); }
    }

    /// Split right (`horizontal`) or down: a second view of the source, or the waveform moved into a new pane. Refused with a toast when the central area is too narrow
    /// (right only), when there is no source file to leave behind, or when the tab cannot be split.
    fn split_tab(&mut self, tab: Tab, horizontal: bool) {
        if !self.s.cfg.split_view { return; }
        if docviews::doc_of(&tab).map_or(false, |i| self.s.proj.docs.get(i).map_or(false, |d| d.kind == Kind::Schematic)) { self.s.toast(Sev::Warning, "A schematic has one view"); return; }
        let w = docviews::central_width(&self.dock);
        let fallback = Some(self.s.active_doc).filter(|i| *i < self.s.proj.docs.len());
        match docviews::split(&mut self.dock, tab, horizontal, w, fallback) {
            Ok(new) => { self.dock_dirty = 2; self.overlay = None; self.focus_tab(new); }
            Err(e) => self.s.toast(Sev::Warning, e.message()),
        }
    }

    fn move_tab_to_other(&mut self, tab: Tab) {
        if docviews::move_to_other(&mut self.dock, tab) { self.dock_dirty = 2; self.focus_tab(tab); }
        else { self.s.toast(Sev::Warning, "There is no other editor pane"); }
    }

    fn close_tab_act(&mut self, tab: Tab) {
        if tab == Tab::Serial { self.s.serial_closed = true; }
        if docviews::close_tab(&mut self.dock, tab) {
            self.dock_dirty = 2;
            if let Tab::EditorView(i, n) = tab { if self.s.active_view == (i, n) { self.s.active_view = (i, 0); } }
        }
    }

    /// Window > Split view, the toolbar and ribbon button, and Ctrl+\: one central pane becomes two (the focused pane's tab is split right), two or more are merged.
    fn toggle_split(&mut self) {
        if !self.s.cfg.split_view { return; }
        if docviews::central_leaves(&self.dock) >= 2 {
            let act = self.focused_central_tab();
            if docviews::merge(&mut self.dock, act) { self.dock_dirty = 2; if let Some(t) = act { if self.dock.find_tab(&t).is_some() { self.focus_tab(t); } } }
            return;
        }
        let pick = self.focused_central_tab().filter(docviews::can_split)
            .or_else(|| self.dock.find_tab(&Tab::Editor(self.s.active_doc)).map(|_| Tab::Editor(self.s.active_doc)))
            .or_else(|| self.dock.iter_all_tabs().find(|(_, t)| matches!(t, Tab::Editor(_))).map(|(_, t)| *t))
            .or_else(|| self.dock.find_tab(&Tab::Waveform).map(|_| Tab::Waveform));
        match pick { Some(t) => self.split_tab(t, true), None => self.s.toast(Sev::Warning, "Open a source file first") }
    }

    /// After the dock area drew: bookkeeping of the central panes (count, width, the pane with the focus), the view the user works in, the minimum pane width, a validity
    /// check of the tree (a drag of a tab can change its shape; egui_dock's own removal can corrupt it) and the accent border around the focused pane when there are two or more.
    fn after_dock_frame(&mut self, ctx: &egui::Context) {
        let p = self.s.p;
        self.s.central_n = docviews::central_leaves(&self.dock);
        self.s.central_w = docviews::central_width(&self.dock);
        if let Some(t) = self.focused_central_tab() {
            self.s.last_central = Some(t);
            // a click in a pane (its tab bar included) makes its source the view the user works in
            if ctx.input(|i| i.pointer.any_pressed()) { if let Some(i) = docviews::doc_of(&t) { self.s.active_view = (i, if let Tab::EditorView(_, n) = t { n } else { 0 }); self.s.active_doc = i; } }
        }
        // the view the user works in must be one that is drawn
        if !self.s.drawn_views.is_empty() && !self.s.drawn_views.contains(&self.s.active_view) { self.s.active_view = self.s.drawn_views[0]; self.s.active_doc = self.s.active_view.0; }
        self.s.drawn_views.clear();
        self.s.sync_hover = self.s.hover_cur.take();
        if self.dock_dirty == 0 {
            let nd = self.s.proj.docs.len();
            if let Err(why) = docviews::validate(&self.dock, &self.docks, nd) {
                let fixed = docviews::repair(&mut self.dock, nd) && docviews::validate(&self.dock, &self.docks, nd).is_ok();
                if !fixed {
                    self.s.say(Sev::Warning, "flow", format!("The window layout was not valid ({why}); the default layout was restored"));
                    self.default_layout();
                    let i = self.s.sel_src; if i < nd { let (dock, s) = (&mut self.dock, &mut self.s); s.open_doc(dock, i); }
                }
                self.dock_dirty = 2; ctx.request_repaint();
            }
            if docviews::clamp_central_fractions(&mut self.dock) { ctx.request_repaint(); }
        }
        // the accent border of the focused central pane (only when there is more than one pane)
        if self.s.central_n >= 2 {
            if let Some(np) = self.dock.focused_leaf() {
                if let Ok(l) = self.dock.leaf(np) {
                    if l.tabs.iter().any(docviews::is_central) && l.rect.is_finite() {
                        ctx.layer_painter(egui::LayerId::background()).rect_stroke(l.rect.shrink(0.75), CornerRadius::ZERO, Stroke::new(1.5, p.accent), StrokeKind::Inside);
                    }
                }
            }
        }
    }

    /// Strip clicks, the chevron on the header of each open pane, a double-click on a pane header, and the overlay of a collapsed pane.
    fn dock_controls(&mut self, ctx: &egui::Context, strip_acts: Vec<(docks::Side, docks::StripAct)>) {
        let p = self.s.p;
        let mut toggle: Option<docks::Side> = None;
        for (side, a) in strip_acts {
            match a {
                docks::StripAct::Expand => toggle = Some(side),
                docks::StripAct::Overlay(i) => {
                    if self.overlay == Some((side, i)) { self.overlay = None; } else {
                        self.overlay = Some((side, i));
                        ctx.animate_value_with_time(egui::Id::new(("dock_overlay_slide", side.name())), 0.0, 0.0); // seeds the slide at 0
                    }
                }
                docks::StripAct::None => {}
            }
        }
        // chevron on the header of the open panes, and double-click on a header
        // U-8a: a double-click on a tab maximizes its pane, so only the rest of the bar folds; nothing of the hidden panes is drawn or hit while one is maximized
        let dbl = ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)).then(|| ctx.input(|i| i.pointer.interact_pos())).flatten().filter(|q| !self.s.tab_rects.iter().any(|r| r.contains(*q)));
        for side in docks::Side::ALL {
            if self.docks.slot(side).collapsed || self.s.maxed.is_some() { continue; }
            let mut best: Option<Rect> = None;
            for (_, l) in self.dock.iter_leaves() {
                if !l.tabs.iter().any(|t| slot_of(t) == Some(side)) || !l.rect.is_finite() { continue; }
                if best.map_or(true, |b| fold_here(l.rect, b)) { best = Some(l.rect); }
                if let Some(pos) = dbl { if Rect::from_min_size(l.rect.min, vec2(l.rect.width(), 26.0)).contains(pos) { toggle = Some(side); } }
            }
            let Some(r) = best else { continue };
            let size = vec2(20.0, 20.0);
            let at = pos2(r.right() - 24.0, r.top() + 3.0);
            // Background, not Foreground: the chevrons stay below the floating windows (Middle); over a dialog they looked like part of it
            egui::Area::new(egui::Id::new(("dock_chevron", side.name()))).order(egui::Order::Background).fixed_pos(at).show(ctx, |ui| {
                let (br, resp) = ui.allocate_exact_size(size, Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(match side { docks::Side::Left => "Fold the left pane (Ctrl+B)", docks::Side::Right => "Fold the right pane (Ctrl+Alt+B)", docks::Side::Bottom => "Fold the Output pane (Ctrl+J)" });
                a11y::name(&resp, match side { docks::Side::Left => "Fold the left pane", docks::Side::Right => "Fold the right pane", docks::Side::Bottom => "Fold the bottom pane" }, true);
                if resp.hovered() { ui.painter().rect_filled(br, CornerRadius::same(4), p.hover); }
                docks::chevron(ui.painter(), br.center(), match side { docks::Side::Left => 0, docks::Side::Right => 1, docks::Side::Bottom => 3 }, p.dim);
                if resp.clicked() { toggle = Some(side); }
            });
        }
        if let Some(side) = toggle { self.toggle_dock(side); }
        self.dock_overlay(ctx);
    }

    /// The pane of a collapsed slot, shown on top of the central area until a click elsewhere or Esc; "Dock" folds it back into the layout.
    fn dock_overlay(&mut self, ctx: &egui::Context) {
        let Some((side, idx)) = self.overlay else { return };
        let tabs = self.docks.tabs(side);
        let Some(tab) = tabs.get(idx).cloned() else { self.overlay = None; return };
        if !self.docks.slot(side).collapsed { self.overlay = None; return; }
        let p = self.s.p;
        let r = self.dock_rect;
        if !r.is_finite() || r.width() < 100.0 { return; }
        let phone = self.s.one_pane;
        let size = if phone { if side == docks::Side::Bottom { r.height() } else { r.width() } } else { self.docks.size(side).clamp(180.0, match side { docks::Side::Bottom => r.height() * 0.85, _ => r.width() * 0.85 }) };
        let (pos, sz) = match side {
            docks::Side::Left => (r.left_top(), vec2(size, r.height())),
            docks::Side::Right => (pos2(r.right() - size, r.top()), vec2(size, r.height())),
            docks::Side::Bottom => (pos2(r.left(), r.bottom() - size), vec2(r.width(), size)),
        };
        let k = if self.s.cfg.animations { ctx.animate_value_with_time(egui::Id::new(("dock_overlay_slide", side.name())), 1.0, 0.12) } else { 1.0 };
        let off = (1.0 - k) * size;
        let shift = match side { docks::Side::Left => vec2(-off, 0.0), docks::Side::Right => vec2(off, 0.0), docks::Side::Bottom => vec2(0.0, off) };
        let mut dock_back = false; let mut close = false;
        let acts = self.s.acts.len();
        let mut tab_mut = tab;
        let area = egui::Area::new(egui::Id::new("dock_overlay")).order(egui::Order::Foreground).fixed_pos(pos + shift).show(ctx, |ui| {
            egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.border)).shadow(egui::epaint::Shadow { offset: [0, 4], blur: 18, spread: 0, color: Color32::from_black_alpha(90) }).show(ui, |ui| {
                ui.set_min_size(sz - vec2(2.0, 2.0)); ui.set_max_size(sz - vec2(2.0, 2.0));
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(tab_title(&tab_mut)).strong().color(p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("x")).on_hover_text("Close the overlay (Esc)").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { close = true; }
                        if !phone && ui.add(egui::Button::new("Dock")).on_hover_text("Fold the pane back into the layout").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { dock_back = true; }
                    });
                });
                ui.separator();
                let mut v = View { s: &mut self.s };
                v.ui(ui, &mut tab_mut);
            });
        });
        let clicked_outside = ctx.input(|i| i.pointer.any_pressed()) && ctx.input(|i| i.pointer.interact_pos()).map_or(false, |q| {
            let strip = match side { docks::Side::Left => Rect::from_min_max(r.left_top() - vec2(docks::STRIP, 0.0), pos2(r.left(), r.bottom())), docks::Side::Right => Rect::from_min_max(pos2(r.right(), r.top()), r.right_bottom() + vec2(docks::STRIP, 0.0)), docks::Side::Bottom => Rect::from_min_max(pos2(r.left(), r.bottom()), r.right_bottom() + vec2(0.0, docks::STRIP)) };
            !phone && !area.response.rect.contains(q) && !strip.contains(q)
        });
        // on a phone a command chosen in the pane (a file, a step) shows its result in the main area
        if phone && self.s.acts.len() > acts { close = true; }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || close || clicked_outside { self.overlay = None; }
        if dock_back { self.expand_dock(side); }
        if k < 1.0 { ctx.request_repaint(); }
    }

    /// Finish and clear (author 2026-12-13: shared lab PCs): closes the project, deletes its folder and the submission zip for good (no
    /// Recycle Bin), forgets the project's lab progress and its place in the recent list, and shows Welcome. Refuses a folder that is not a
    /// SIMILERA project, a drive root, or SIMILERA's own projects folder.
    fn finish_and_clear(&mut self, files: &[PathBuf]) {
        let dir = self.s.proj.dir.clone();
        let root = config::dir().join("projects");
        let unsafe_dir = !dir.join("similera.proj").fs_is_file() || dir.parent().map_or(true, |p| p.parent().is_none()) || dir == root;
        if unsafe_dir { self.s.toast(Sev::Error, format!("Not cleared: {} is not a project folder that can be deleted", dir.display())); return; }
        // close the project first, so no editor holds its files
        self.s.proj = Project { name: "empty".into(), dir: root.clone(), part: project::PARTS[0].into(), top: String::new(), format: 0, extra: vec![], docs: vec![] };
        self.default_layout();
        self.s.after_open();
        // the TA session key stays for the next student at this PC (author 2026-12-16: entered once per PC per session)
        let key = self.s.lab.key.take();
        self.s.lab = lab1::State::default();
        self.s.lab.key = key;
        let r_dir = similera_core::fsx::remove_dir_all(&dir);
        // the files made from the project (zip, saved file) and the downloaded file it was opened from
        let mut gone: Vec<PathBuf> = files.to_vec();
        if let Some(f) = self.s.labpc.opened_from.take() { gone.push(f); }
        let r_zip = gone.iter().filter(|f| f.fs_is_file()).map(similera_core::fsx::remove_file).find(|r| r.is_err()).unwrap_or(Ok(()));
        lab1::forget(&dir);
        let d = dir.display().to_string();
        self.s.cfg.recent.retain(|r| !r.eq_ignore_ascii_case(&d));
        if self.s.cfg.last.eq_ignore_ascii_case(&d) { self.s.cfg.last.clear(); }
        self.s.cfg.save();
        self.show_tab(Tab::Welcome);
        match (r_dir, r_zip) {
            (Ok(()), Ok(())) => { self.s.say(Sev::Info, "lab", format!("Cleared: deleted {} and {}", d, gone.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join(", "))); self.s.toast(Sev::Info, "Cleared: the project and its files are deleted"); }
            (a, b) => { let e = [a.err(), b.err()].into_iter().flatten().map(|e| e.to_string()).collect::<Vec<_>>().join("; "); self.s.say(Sev::Error, "lab", format!("Finish and clear: not everything was deleted: {e}")); self.s.toast(Sev::Error, "Not everything was deleted: see Messages"); }
        }
    }

    /// Lab PC mode: Open Saved Project: a `.simlock` (Save for later) or a project `.zip`, unpacked next to the file and opened; a file of
    /// other students is refused (`.simlock`) or noted in the project's history (`.zip`).
    fn open_saved(&mut self, file: Option<PathBuf>) {
        let Some(f) = file.or_else(|| crate::dlgutil::FileDialog::new().set_title("Open Saved Project").add_filter("SIMILERA saved project", &["simlock", "zip"]).pick_file()) else { return };
        let dest = f.parent().map(Path::to_path_buf).unwrap_or_else(|| config::dir().join("projects"));
        match similera_core::labsave::open_saved(&f, &self.s.labpc.ids, &dest) {
            Ok(o) => {
                if self.open_project(&o.dir) { self.s.labpc.opened_from = Some(f.clone()); }
                else if let Some(leave::To::Open { from, .. }) = &mut self.s.leave { *from = Some(f.clone()); }
                if o.foreign { self.s.say(Sev::Warning, "lab", format!("{} was saved by {}; opening it is noted in the project's history and in SUBMISSION.txt", f.display(), o.owners)); }
            }
            Err(e) => { self.s.say(Sev::Error, "lab", format!("Open Saved Project: {e}")); self.s.toast(Sev::Error, e); }
        }
    }

    /// Check Submissions' Open: the submission unpacked into a fresh folder and opened as a project (the spot check).
    fn ta_open(&mut self, zip: &Path) {
        match ui_ta::unpack(zip) {
            Ok(d) => { self.open_project(&d); self.s.say(Sev::Info, "lab", format!("Spot check: {} unpacked to {} (build and program it with the usual buttons)", zip.display(), d.display())); }
            Err(e) => { self.s.say(Sev::Error, "lab", format!("Spot check: {e}")); self.s.toast(Sev::Error, e); }
        }
    }

    /// Deletes project folders left on the PC by earlier sessions (the launch dialog's ticks), with Finish and clear's safety rules.
    fn delete_leftovers(&mut self, dirs: &[PathBuf]) {
        let root = config::dir().join("projects");
        let mut done = vec![];
        for d in dirs {
            if !d.join("similera.proj").fs_is_file() || d.parent().map_or(true, |p| p.parent().is_none()) || *d == root { continue; }
            if *d == self.s.proj.dir { continue; }
            if similera_core::fsx::remove_dir_all(d).is_ok() { lab1::forget(d); done.push(d.display().to_string()); }
        }
        self.s.cfg.recent.retain(|r| !done.iter().any(|x| x.eq_ignore_ascii_case(r)));
        self.s.cfg.save();
        self.s.labpc.leftovers.retain(|(d, _)| !done.iter().any(|x| x.eq_ignore_ascii_case(&d.display().to_string())));
        self.s.say(Sev::Info, "lab", format!("Deleted {} project(s) left on this PC: {}", done.len(), done.join(", ")));
    }

    /// Opens the project in `path`; false when it cannot be read, or when files of the open project are not saved: then "Save changes?" is
    /// asked first and the answer opens it (`leave_window`).
    fn open_project(&mut self, path: &Path) -> bool {
        match Project::load(path) {
            Ok(pr) => {
                let mark = self.s.unsaved_mark();
                if mark != 0 && mark != self.s.leave_ok { self.s.leave = Some(leave::To::Open { dir: path.to_path_buf(), readme: false, from: None }); self.s.op.open = false; return false; }
                self.s.leave_ok = 0;
                let k = path.display().to_string(); if !self.s.opened.contains(&k) { self.s.opened.push(k); }
                let old = std::mem::replace(&mut self.s.proj, pr).dir;
                if old != path && old.starts_with(start_dir()) && start_used(&old) { self.s.cfg.add_recent(&old); }
                self.s.cfg.add_recent(path); self.s.cfg.save();
                self.default_layout();
                self.s.after_open();
                self.bread_at_open();
                let top = self.s.proj.top_doc().unwrap_or(0);
                let mut d = std::mem::replace(&mut self.dock, DockState::new(vec![]));
                self.s.open_doc(&mut d, top);
                self.dock = d;
                self.s.toast(Sev::Info, format!("Opened project {}", self.s.proj.name));
                self.s.op.open = false;
                true
            }
            Err(e) => { self.s.say(Sev::Error, "flow", format!("Cannot open project: {e}")); self.s.toast(Sev::Error, format!("Cannot open project: {e}")); false }
        }
    }

    /// The window is being closed: with unsaved edits the closing is stopped and "Save changes?" asked (true).
    fn ask_before_close(&mut self, ctx: &egui::Context) -> bool {
        let mark = self.s.unsaved_mark();
        if mark == 0 || mark == self.s.leave_ok { return false; }
        vcmd(ctx, egui::ViewportCommand::CancelClose);
        if ctx.input(|i| i.viewport().minimized == Some(true)) { vcmd(ctx, egui::ViewportCommand::Minimized(false)); }
        self.s.leave = Some(leave::To::Close);
        true
    }

    /// The question "Save changes?" while something waits for its answer.
    fn leave_window(&mut self, ctx: &egui::Context) {
        let Some(to) = &self.s.leave else { return };
        let files = self.s.unsaved();
        let ans = if files.is_empty() { Some(leave::Answer::Discard) } else { leave::show(ctx, &self.s.p, to, &self.s.proj.name, &files) };
        if let Some(a) = ans { self.leave_answer(ctx, a); }
    }

    fn leave_answer(&mut self, ctx: &egui::Context, a: leave::Answer) {
        let Some(to) = self.s.leave.take() else { return };
        match a {
            leave::Answer::Cancel => return,
            leave::Answer::Save => if let Err(e) = self.s.save_all_files() {
                self.s.say(Sev::Error, "flow", format!("Not saved, so the project stays open: {e}")); self.s.toast(Sev::Error, format!("Not saved: {e}"));
                return;
            },
            leave::Answer::Discard => self.s.leave_ok = self.s.unsaved_mark(),
        }
        match to {
            leave::To::Close => vcmd(ctx, egui::ViewportCommand::Close),
            leave::To::Open { dir, readme, from } => if self.open_project(&dir) {
                if from.is_some() { self.s.labpc.opened_from = from; }
                if readme && self.s.proj.dir.join("README.md").fs_is_file() { self.s.readme = None; self.show_central_tab(Tab::Readme); }
            },
        }
    }

    /// U-5: Edit Project's Apply. Writes the plan, reads the project again (`reload_project`), marks the steps the change made out of date and
    /// reports what was written; opens Pin Assignment when the wizard asked for it.
    fn apply_project_edit(&mut self, pl: ui_editproj::Plan, open_pins: bool) {
        match ui_editproj::apply(&mut self.s.proj, &pl) {
            Ok(written) => {
                self.reload_project();
                for (st, ix) in [("Simulation", 0), ("Synthesis", 1), ("Implementation", 2), ("Bitstream", 3)] { if pl.stale.contains(&st) { self.s.state[ix] = None; } }
                self.s.say(Sev::Info, "flow", format!("Project edited: wrote {}{}", written.join(", "), if pl.stale.is_empty() { String::new() } else { format!("; out of date: {}", pl.stale.join(", ")) }));
                for n in &pl.notes { self.s.say(Sev::Warning, "flow", n.clone()); }
                self.s.toast(Sev::Info, "Project edited");
                if open_pins { self.s.acts.push(Act::Pins); }
            }
            Err(e) => { self.s.say(Sev::Error, "flow", format!("Edit Project: {e}")); self.s.toast(Sev::Error, format!("Edit Project: {e}")); self.reload_project(); }
        }
    }

    /// U-5: reads the project folder again after Edit Project. Unsaved changes of files still in the project are kept. When the list of files is
    /// the same, the open tabs stay; when it changed, the editor tabs close and the top module's file opens (document numbers changed).
    fn reload_project(&mut self) {
        let mut np = match Project::load(&self.s.proj.dir) { Ok(x) => x, Err(e) => { self.s.say(Sev::Error, "flow", format!("Cannot read the project again: {e}")); return } };
        for d in np.docs.iter_mut() { if let Some(o) = self.s.proj.docs.iter().find(|o| o.path == d.path) { if o.text != o.saved { d.text = o.text.clone(); } } }
        let same = np.docs.iter().map(|d| &d.path).eq(self.s.proj.docs.iter().map(|d| &d.path));
        let top_changed = np.top != self.s.proj.top;
        self.s.proj = np;
        if same {
            if top_changed { let ports = self.s.proj.top_ports(); if !ports.is_empty() { self.s.wave.set_ports(&ports); } }
        } else {
            docks::remove_tabs(&mut self.dock, &|t| matches!(t, Tab::Editor(_) | Tab::EditorView(..)));
            if docviews::central_leaves(&self.dock) > 1 { docviews::merge(&mut self.dock, None); }
            self.s.after_open();
            let top = self.s.proj.top_doc().unwrap_or(0);
            let mut d = std::mem::replace(&mut self.dock, DockState::new(vec![]));
            if !self.s.proj.docs.is_empty() { self.s.open_doc(&mut d, top); }
            self.dock = d;
        }
    }

    /// The steps a change of a file of this kind makes out of date.
    fn src_changed(&mut self, k: Kind) {
        match k { Kind::Constraint => { self.s.state[2] = None; self.s.state[3] = None; } Kind::Sim => self.s.state[0] = None, _ => { self.s.state[0] = None; self.s.invalidate(); } }
        self.s.live.clear(); self.s.live.touch(Instant::now());
    }

    /// The end of a command of the Sources menu: what happened (and the notes) in Messages, a toast; or the reason why nothing was done.
    fn src_done(&mut self, what: &str, r: Result<(String, Vec<String>), String>) -> bool {
        match r {
            Ok((done, notes)) => {
                dlgutil::mark_saved(); // SIMILERA Web: files and similera.proj were written
                self.s.say(Sev::Info, "flow", if notes.is_empty() { done.clone() } else { format!("{done}; {}", notes.join("; ")) });
                self.s.toast(Sev::Info, done); true
            }
            Err(e) => { self.s.say(Sev::Error, "flow", format!("{what}: {e}")); self.s.toast(Sev::Error, format!("{what}: {e}")); false }
        }
    }

    /// 2.0.0 A2: a command of the Sources panel's right-click menu.
    fn src_cmd(&mut self, ctx: &egui::Context, c: ui_srcmenu::Cmd) {
        use ui_srcmenu::Cmd as C;
        if let C::Save(i) | C::Rename(i) | C::Duplicate(i) | C::Remove(i) | C::UseXdc(i) | C::CopyPath(i) | C::Show(i) = &c { if *i >= self.s.proj.docs.len() { return; } }
        if self.s.busy() && matches!(c, C::Rename(_) | C::Remove(_)) { self.s.toast(Sev::Warning, "A run is using the files: wait until it ends"); return; }
        match c {
            C::Save(i) => self.s.save_one(i),
            C::Rename(i) => { let s = &mut self.s; s.srcmenu.open_rename(&s.proj, i); }
            C::Duplicate(i) => { let s = &mut self.s; s.srcmenu.open_duplicate(&s.proj, i); }
            C::Remove(i) => {
                let tops = self.s.proj.tops_without(i);
                if self.s.proj.is_top_doc(i) && !tops.is_empty() && !tops.contains(&self.s.proj.top) { let s = &mut self.s; s.srcmenu.open_top(&s.proj, i, &tops); } else { self.src_remove(ctx, i, None); }
            }
            C::SimTop(m) => { let r = self.s.proj.choose("sim_top", &m).map(|_| (format!("Simulation top set to {m}"), vec![])); if self.src_done("Set as Simulation Top", r) { self.src_changed(Kind::Sim); } }
            C::UseXdc(i) => {
                let n = self.s.proj.docs[i].name.clone();
                let r = self.s.proj.choose("constraints", &n).map(|_| (format!("{n} is the constraints file"), vec![]));
                if self.src_done("Use as Constraints File", r) { self.src_changed(Kind::Constraint); }
            }
            C::CopyPath(i) => {
                let t = self.s.proj.docs[i].path.display().to_string();
                match export::copy_text_to_clipboard(&t) { Ok(()) => self.s.toast(Sev::Info, "Path copied"), Err(e) => self.s.toast(Sev::Error, format!("Copy Path: {e}")) }
            }
            C::Show(i) => show_in_folder(&self.s.proj.docs[i].path),
            C::AddExisting => {
                // in a browser the files arrive later, through `web_picked`
                if let Some(f) = dlgutil::file_dialog().add_filter("HDL and constraints", &["v", "sv", "vh", "svh", self.s.proj.pin_file().as_str(), "simsch"]).set_title(ADD_FILES_TITLE).pick_files() { self.src_add(&f); }
            }
            C::PutBack(n) => {
                let r = self.s.proj.put_back(&n).map(|_| (format!("{n} is back in the project"), vec![]));
                if self.src_done("Put Back Left-out File", r) { let i = self.s.proj.docs.len() - 1; let k = self.s.proj.docs[i].kind; self.src_changed(k); self.s.sel_src = i; }
            }
        }
    }

    fn src_add(&mut self, files: &[PathBuf]) {
        for f in files {
            let r = self.s.proj.add_file(f).map(|(n, notes)| (format!("Added {n} to the project"), notes));
            if self.src_done("Add Existing Files", r) { let i = self.s.proj.docs.len() - 1; let k = self.s.proj.docs[i].kind; self.src_changed(k); self.s.sel_src = i; }
        }
    }

    /// Why files cannot be dropped on the window now.
    fn no_drop(&self) -> Option<&'static str> {
        if project_disabled_reason(&self.s.proj).is_some() { Some("Open a project first, then drop its files here") }
        else if self.s.wiz.open || self.s.ep.open { Some("Close the open window first, then drop the files") }
        else { None }
    }

    /// Files dropped on the window are copied into the project, as Add Existing Files does.
    fn dropped(&mut self, files: &[PathBuf]) {
        if let Some(why) = self.no_drop() { self.s.toast(Sev::Warning, why); return; }
        self.src_add(files);
    }

    /// Files held over the window: what a drop does; files dropped: taken (in a browser they arrive a moment later, through `web_picked`).
    fn file_drop(&mut self, ctx: &egui::Context) {
        let files = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        if !files.is_empty() {
            #[cfg(not(target_arch = "wasm32"))]
            { let v: Vec<PathBuf> = files.iter().map(|f| f.path().to_path_buf()).collect(); self.dropped(&v); }
            #[cfg(target_arch = "wasm32")]
            dlgutil::read_dropped(DROP_TITLE, files);
            ctx.request_repaint();
        }
        if ctx.input(|i| i.raw.hovered_files.is_empty()) { return; }
        let p = self.s.p;
        let why = self.no_drop();
        let all = ctx.content_rect().shrink(6.0);
        let pt = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("file_drop")));
        pt.rect_filled(all, CornerRadius::same(8), p.window.gamma_multiply(0.72));
        pt.rect_stroke(all, CornerRadius::same(8), Stroke::new(3.0, if why.is_some() { p.warn } else { p.accent }), StrokeKind::Inside);
        let t = why.map_or_else(|| format!("Drop to copy the files into the project {}", self.s.proj.name), str::to_string);
        let g = pt.layout(t, FontId::proportional(18.0), p.text, all.width() - 60.0);
        let b = Rect::from_center_size(all.center(), g.size() + vec2(40.0, 28.0));
        pt.rect(b, CornerRadius::same(8), p.raised, Stroke::new(1.0, p.border), StrokeKind::Inside);
        pt.galley(b.center() - g.size() * 0.5, g, p.text);
    }

    fn src_rename(&mut self, i: usize, new: &str) {
        let (old, from) = (self.s.proj.docs[i].name.clone(), self.s.proj.docs[i].path.clone());
        let r = self.s.proj.rename_doc(i, new).map(|n| (format!("Renamed {old} to {new}"), n));
        if !self.src_done("Rename", r) { return; }
        // what is kept under the file's name follows it: undo, the marks in the editor, a schematic's messages
        let to = self.s.proj.docs[i].path.clone();
        for p in self.s.ed_path.values_mut() { if *p == from { *p = to.clone(); } }
        for m in self.s.markers.iter_mut() { if m.0 == old { m.0 = new.to_string(); } }
        self.s.sch_refs = self.s.sch_refs.drain().map(|((n, k), r)| ((if n == old { new.to_string() } else { n }, k), r)).collect();
        self.s.disk.note(&to);
        let k = self.s.proj.docs[i].kind;
        self.src_changed(k);
        if k == Kind::Schematic { self.s.sch_posted.remove(&i); self.s.regen(i, false); } // the generated Verilog names its schematic
    }

    fn src_duplicate(&mut self, i: usize, new: &str) {
        let old = self.s.proj.docs[i].name.clone();
        let r = self.s.proj.duplicate_doc(i, new).map(|n| (format!("Copied {old} to {new}"), n));
        if !self.src_done("Duplicate", r) { return; }
        let j = self.s.proj.docs.len() - 1;
        let k = self.s.proj.docs[j].kind;
        self.src_changed(k);
        if k == Kind::Schematic { self.s.regen(j, false); }
        let (dock, s) = (&mut self.dock, &mut self.s); s.open_doc(dock, j);
    }

    fn src_remove(&mut self, ctx: &egui::Context, i: usize, new_top: Option<&str>) {
        // a schematic with unsaved changes is saved as Save File does it, with its Verilog, which stays in the project
        if self.s.proj.docs[i].kind == Kind::Schematic && self.s.modified(i) { self.s.save_one(i); if self.s.modified(i) || self.s.sch_conflict.is_some() { return; } }
        let (name, k, old_top) = (self.s.proj.docs[i].name.clone(), self.s.proj.docs[i].kind, self.s.proj.top.clone());
        let r = self.s.proj.leave_out(i, new_top).map(|n| (format!("{name} is out of the project; the file stays in the folder"), n));
        if !self.src_done("Remove from Project", r) { return; }
        self.doc_removed(ctx, i);
        self.src_changed(k);
        self.s.vwf_dut = None;
        if self.s.proj.top != old_top { let ports = self.s.proj.top_ports(); if !ports.is_empty() { self.s.wave.set_ports(&ports); } }
    }

    /// Document `gone` left `proj.docs`: its tabs close, and everything that counts documents moves down by one for those after it.
    fn doc_removed(&mut self, ctx: &egui::Context, gone: usize) {
        let down = |j: usize| if j > gone { j - 1 } else { j };
        docks::remove_tabs(&mut self.dock, &|t| docviews::doc_of(t) == Some(gone));
        let shift = |t: Tab| match t { Tab::Editor(j) => Tab::Editor(down(j)), Tab::EditorView(j, n) => Tab::EditorView(down(j), n), t => t };
        for (_, t) in self.dock.iter_all_tabs_mut() { *t = shift(*t); }
        let s = &mut self.s;
        let keep = |t: Option<Tab>| t.filter(|t| docviews::doc_of(t) != Some(gone)).map(shift);
        s.maxed = keep(s.maxed); s.last_central = keep(s.last_central);
        // the editors' cursors and undo histories move with their files
        let n = s.proj.docs.len();
        let mut moved = std::collections::HashMap::new();
        for j in gone..=n { for v in 0..=u8::MAX {
            let id = ed_id(j, v);
            let Some(path) = s.ed_path.remove(&id) else { continue };
            let Some(st) = egui::text_edit::TextEditState::load(ctx, id) else { continue };
            egui::text_edit::TextEditState::default().store(ctx, id);
            if j > gone { let to = ed_id(j - 1, v); st.store(ctx, to); s.ed_path.insert(to, path); moved.insert(id, to); }
        } }
        s.undo.doc_removed(gone, &|id| moved.get(&id).copied().unwrap_or(id));
        s.sch = s.sch.drain().filter(|x| x.0 != gone).map(|(j, x)| (down(j), x)).collect();
        s.sch_posted = s.sch_posted.drain().filter(|x| x.0 != gone).map(|(j, x)| (down(j), x)).collect();
        s.sch_conflict = s.sch_conflict.take().filter(|x| x.0 != gone).map(|(j, a, b)| (down(j), a, b));
        s.jump = s.jump.filter(|x| x.0 != gone).map(|(j, l)| (down(j), l));
        let view = |v: Option<(usize, u8)>| v.filter(|x| x.0 != gone).map(|(j, n)| (down(j), n));
        s.jump_view = view(s.jump_view); s.sync_hover = view(s.sync_hover); s.hover_cur = view(s.hover_cur);
        s.drawn_views.clear();
        s.cur_chars = if s.cur_chars.0 == gone { (usize::MAX, 0, 0) } else { (down(s.cur_chars.0), s.cur_chars.1, s.cur_chars.2) };
        let was = s.active_doc == gone || s.active_view.0 == gone;
        let top = s.proj.top_doc().unwrap_or(0);
        s.sel_src = if s.sel_src == gone { top } else { down(s.sel_src) };
        if was {
            // the user worked in the file that left: the top module's file, or another open one, takes its place
            let open: Vec<usize> = self.dock.iter_all_tabs().filter_map(|(_, t)| docviews::doc_of(t)).collect();
            let next = if open.contains(&top) { top } else { open.first().copied().unwrap_or(top) };
            s.active_doc = next; s.active_view = (next, 0);
            if !s.proj.docs.is_empty() { s.open_doc(&mut self.dock, next); }
        } else { s.active_doc = down(s.active_doc); s.active_view = (down(s.active_view.0), s.active_view.1); }
    }

    /// Writes a new source file of the project (a template as a file), adds it to the project (`sources=` in similera.proj) and opens it. Never overwrites.
    fn add_source_file(&mut self, name: &str, text: &str) {
        let Some((lang, kind)) = self.s.proj.classify_text(name, text) else { self.s.toast(Sev::Error, format!("{name} is not a source file")); return };
        if self.s.proj.dir.join(name).fs_exists() || self.s.proj.docs.iter().any(|d| d.name == name) {
            self.s.toast(Sev::Error, format!("{name} already exists: change the module name in the form"));
            self.s.say(Sev::Error, "flow", format!("PRJ-005: {name} already exists in the project; nothing was written"));
            return;
        }
        let path = self.s.proj.dir.join(name);
        if let Err(e) = similera_core::fsx::write(&path, text) { self.s.say(Sev::Error, "flow", format!("PRJ-003: cannot write {name}: {e}")); self.s.toast(Sev::Error, format!("cannot write {name}")); return; }
        self.s.proj.docs.push(Doc { name: name.to_string(), path, lang, kind, text: text.to_string(), saved: text.to_string() });
        let i = self.s.proj.docs.len() - 1;
        if kind == Kind::Design {
            let mut src: Vec<String> = self.s.proj.get("sources").map(|v| v.split(',').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default();
            src.push(name.to_string());
            self.s.proj.set("sources", &src.join(","));
            if self.s.proj.top.is_empty() { if let Some(m) = project::module_names(text).first() { self.s.proj.top = m.clone(); } }
            if let Err(e) = self.s.proj.save_proj_file() { self.s.say(Sev::Error, "flow", format!("cannot save the project file: {e}")); }
        }
        self.s.invalidate();
        self.s.say(Sev::Info, "flow", format!("Added {name} to the project"));
        self.s.toast(Sev::Info, format!("Created {name}"));
        let (dock, s) = (&mut self.dock, &mut self.s); s.open_doc(dock, i);
    }

    fn handle(&mut self, ctx: &egui::Context) {
        let acts: Vec<Act> = self.s.acts.drain(..).collect();
        for a in acts {
            // SIMILERA Web: an action that needs a desktop program is answered with WEB-001 instead (never on the desktop)
            if let Some(n) = web_need(&a) { self.s.web_off(n); self.show_tab(Tab::Output); continue; }
            match a {
                Act::Run(st) => { self.s.out_tab = OutTab::Messages; self.s.request_run(ctx, st); }
                Act::RunNoLint(st) => { self.s.out_tab = OutTab::Messages; self.s.start_run(ctx, st); }
                Act::Lint => { if !self.s.busy() { self.s.start_lint("Check design started"); } }
                // N-05: the Device view; loads the placed design the first time (Reload in its toolbar loads it again)
                Act::Fsm => self.show_central_tab(Tab::Fsm),
                Act::Truth => self.s.truth.show(&self.s.proj),
                Act::Mem => self.show_central_tab(Tab::Mem),
                Act::Timing => self.show_central_tab(Tab::Timing),
                Act::Cov => self.show_central_tab(Tab::Cov),
                // N-01: one step back on a thread; the Cause panel opens on the right, so the editor in the centre can show the line
                Act::Why(v, t, follow) => match self.s.simwave.vcd_src.clone() {
                    Some(vcd) => {
                        let docs: ui_cause::Docs = self.s.proj.docs.iter().map(|d| (d.name.clone(), d.text.clone(), d.kind == similera_core::project::Kind::Design)).collect();
                        let tools = self.s.tools();
                        self.s.cause.ask(self.s.proj.dir.clone(), tools, vcd, v, t, docs, follow);
                        self.show_tab_in_right(Tab::Cause);
                    }
                    None => self.s.toast(Sev::Info, "Run Simulation (F5) first: the trace reads its waveform"),
                },
                Act::Device if no_device_view(&self.s.proj.part).is_some() => { if let Some(w) = no_device_view(&self.s.proj.part) { self.s.say(Sev::Info, "flow", w.into()); self.s.toast(Sev::Info, w.to_string()); } }
                Act::Device => { self.show_central_tab(Tab::Device); if self.s.dev.data.is_none() && !self.s.dev.running() { self.s.start_device(ctx); } }
                // GS-14 b2: the post-synthesis functional simulation (RTL against the mapped netlist); `Some(cell)` is for checks: flips that LUT cell first
                Act::SimNet(cell) => {
                    if !self.s.busy() {
                        match self.s.save_all_files() {
                            Err(e) => self.s.say(Sev::Error, "simnet", e),
                            Ok(n) => {
                                if n > 0 { self.s.say(Sev::Info, "simnet", format!("Saved {n} modified file(s) before the simulation")); }
                                let (dir, tools, opts) = (self.s.proj.dir.clone(), self.s.tools(), ui_netcmp::opts_for(&self.s.proj));
                                self.show_central_tab(Tab::NetCompare);
                                self.s.say(Sev::Info, "simnet", "Simulate mapped netlist started: testbench on the RTL, the netlist from Yosys, the same testbench on the netlist, compare".to_string());
                                match cell { Some(c) => self.s.net.start_mutated(ctx, dir, tools, opts, c), None => self.s.net.start(ctx, dir, tools, opts) }
                            }
                        }
                    }
                }
                Act::Schematic => { self.s.apply_schem_cfg(); match self.s.save_all_files() { Err(e) => self.s.say(Sev::Error, "schematic", e), Ok(n) => { if n > 0 { self.s.say(Sev::Info, "schematic", format!("Saved {n} modified file(s) before the schematic")); } let (dir, tools) = (self.s.proj.dir.clone(), self.s.tools()); self.show_central_tab(Tab::Schematic); self.s.schem.start(&dir, tools); } } }
                // GS-6v cross-probing: a signal of the waveform is selected in the schematic (made first when there is none yet) ...
                Act::SchemSelect(name) => {
                    self.show_central_tab(Tab::Schematic);
                    if self.s.schem.has_graph() {
                        if self.s.schem.select_net(&name) { self.s.toast(Sev::Info, format!("`{name}` is selected in the schematic")); }
                        else { self.s.toast(Sev::Warning, format!("`{name}` is not in the module that the schematic draws (open the module that has it, or press Generate again)")); }
                    } else { self.s.schem.select_later(&name); self.s.acts.push(Act::Schematic); }
                }
                // GS-18b: a schematic drawing made from the module the RTL viewer draws
                Act::SeedSchematic(m) => {
                    use similera_core::simsch as ss;
                    let Some(md) = self.s.schem.drawn_module().cloned() else { self.s.toast(Sev::Warning, "Generate the RTL viewer first"); continue };
                    let mut blocks: Vec<ss::Block> = vec![];
                    for d in self.s.proj.docs.iter() {
                        let found: Vec<ss::Block> = match d.kind {
                            Kind::Schematic => ss::parse(&d.text).ok().and_then(|x| ss::schematic_block(&x).ok()).into_iter().collect(),
                            Kind::Design if d.lang == Lang::Verilog => ss::source_blocks(&d.text).into_iter().filter_map(|(_, b)| b.ok()).collect(),
                            _ => vec![],
                        };
                        for b in found { if !blocks.iter().any(|x| x.module == b.module) { blocks.push(b); } }
                    }
                    // the drawing's module: <module>_sch, not a name the project has
                    let base = m.split('$').next().unwrap_or(&m).to_string();
                    let taken = |n: &str| self.s.proj.docs.iter().any(|d| project::module_names(&d.text).iter().any(|x| x == n) || ss::parse(&d.text).map_or(false, |x| x.module == n) || d.path.file_stem().map_or(false, |s| s.to_string_lossy() == n));
                    let mut name = format!("{base}_sch");
                    let mut k = 2;
                    while taken(&name) { name = format!("{base}_sch{k}"); k += 1; }
                    let seed = ss::seed_from_netlist(&md, &blocks, &name);
                    let path = self.s.proj.dir.join(format!("{name}.simsch"));
                    let text = ss::to_text(&seed.doc);
                    match similera_core::fsx::write(&path, &text) {
                        Err(e) => self.s.say(Sev::Error, "schematic", format!("cannot write {}: {e}", path.display())),
                        Ok(_) => {
                            if let Some(j) = self.s.upsert_doc(&path, &text) {
                                self.s.invalidate();
                                self.s.say(Sev::Info, "schematic", format!("{name}.simsch made from the RTL viewer's {m}: {} part(s), {} port(s){}", seed.doc.parts.len(), seed.doc.ports.len(), if seed.skipped.is_empty() { String::new() } else { format!("; {} item(s) not drawn, listed in a note on the sheet", seed.skipped.len()) }));
                                for t in &seed.skipped { self.s.say(Sev::Info, "schematic", format!("{name}: not drawn: {t}")); }
                                self.s.toast(Sev::Info, format!("{name}.simsch made from {m}"));
                                self.s.acts.push(Act::Open(j));
                            }
                        }
                    }
                }
                // GS-18b: a box of the RTL viewer that comes from a schematic's generated Verilog is selected in the drawing
                Act::ShowInDrawing(file, line, label) => {
                    use similera_core::simsch as ss;
                    let sheet = self.s.proj.docs.iter().position(|d| d.kind == Kind::Schematic && ss::parse(&d.text).map_or(false, |x| ss::gen_path(&d.path, &x).file_name().map_or(false, |f| f.to_string_lossy() == file)));
                    let Some(j) = sheet else { self.s.toast(Sev::Warning, format!("{file} was not generated by a schematic of this project")); continue };
                    let vtext = self.s.proj.docs.iter().find(|d| d.name == file).map(|d| d.text.clone()).or_else(|| similera_core::fsx::read_to_string(self.s.proj.dir.join(&file)).ok()).unwrap_or_default();
                    let id = vtext.lines().nth(line.saturating_sub(1) as usize).and_then(ss::part_of_line).or_else(|| Some(label.clone()).filter(|l| ss::is_ident(l)));
                    let found = id.as_ref().map_or(false, |id| self.s.sch_state(j).map_or(false, |st| st.select_ref(&ss::Ref::Part(id.clone()))));
                    self.s.acts.push(Act::Open(j));
                    if found { self.s.toast(Sev::Info, format!("{} is selected in {}", id.unwrap_or_default(), self.s.proj.docs[j].name)); }
                    else { self.s.toast(Sev::Warning, format!("line {line} of {file} draws no part of {} (save the drawing and Generate again)", self.s.proj.docs[j].name)); }
                }
                // GS-18b: a part of a schematic is selected in the RTL viewer through its line of the generated Verilog
                Act::ViewerPart(i, id) => {
                    use similera_core::simsch as ss;
                    if i >= self.s.proj.docs.len() { continue; }
                    let Ok(d) = ss::parse(&self.s.proj.docs[i].saved) else { continue };
                    let vp = ss::gen_path(&self.s.proj.docs[i].path, &d);
                    let file = vp.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                    let line = similera_core::fsx::read_to_string(&vp).ok().and_then(|t| ss::part_line(&t, &id));
                    let Some(line) = line else { self.s.toast(Sev::Warning, format!("{id} is not in {file} yet: save the drawing (Ctrl+S) first")); continue };
                    self.show_central_tab(Tab::Schematic);
                    if !self.s.schem.has_graph() { self.s.schem.select_later(&id); self.s.acts.push(Act::Schematic); self.s.toast(Sev::Info, "Making the RTL view first ..."); continue; }
                    if !self.s.schem.show_module(&d.module) { self.s.toast(Sev::Warning, format!("the RTL viewer has no module {}: make it the top, or an instance of the top, and Generate again", d.module)); continue; }
                    if self.s.schem.select_source(&file, line) { self.s.toast(Sev::Info, format!("{id} ({file}:{line}) is selected in the RTL viewer")); }
                    else { self.s.toast(Sev::Warning, format!("no box of {file}:{line} in the RTL viewer: Generate it again after saving")); }
                }
                // ... and the signals of a box or a net of the schematic are shown in the waveform (the rows of the VCD that was loaded or simulated)
                Act::SchemProbe(names) => {
                    if names.is_empty() { self.s.toast(Sev::Warning, "This box has no named signal to show in a waveform"); }
                    else {
                        let (a, b) = (self.s.simwave.probe(&names), self.s.wave.probe(&names));
                        let n_of = |p: &wave::Probe| p.shown.len() + p.added.len();
                        if n_of(&a) + n_of(&b) == 0 { self.s.toast(Sev::Warning, format!("None of {} is in a waveform: run a simulation first (the waveform's Simulate button) or open a VCD that has the signal", names.join(", "))); }
                        else {
                            let in_editor = n_of(&b) > 0;
                            let p = if in_editor { b } else { a };
                            self.s.toast(Sev::Info, format!("Waveform: {} added, {} selected{}", p.added.len(), p.shown.len(), if p.missing.is_empty() { String::new() } else { format!("; not found: {}", p.missing.join(", ")) }));
                            self.s.acts.push(if in_editor { Act::ShowWave } else { Act::ShowSim });
                        }
                    }
                }
                Act::Open(i) => { let (dock, s) = (&mut self.dock, &mut self.s); s.open_doc(dock, i); }
                Act::ToggleDock(side) => self.toggle_dock(side),
                Act::ToggleSplit => self.toggle_split(),
                Act::MaxPane(t) => self.toggle_max(t),
                Act::Split(tab, horizontal) => self.split_tab(tab, horizontal),
                Act::MoveToOther(tab) => self.move_tab_to_other(tab),
                Act::CloseTab(tab) => self.close_tab_act(tab),
                Act::Hardware => self.show_tab_in_right(Tab::Hardware),
                Act::Hw(j) => {
                    self.show_tab_in_right(Tab::Hardware);
                    let tools = self.s.tools();
                    let (dir, top, part) = (self.s.proj.dir.clone(), self.s.proj.top.clone(), self.s.proj.part.clone());
                    if let Err(e) = self.s.hw.request(j, &tools, &dir, &top, &part) { self.s.say(Sev::Warning, "ofl", e); }
                }
                Act::StepLog(st) | Act::StepScript(st) => {
                    let script = matches!(a, Act::StepScript(_));
                    self.s.refresh_steps(true);
                    match self.s.step_stat(st).and_then(|x| x.last.clone()) {
                        Some(l) => {
                            if script { self.s.con.show_tools(l.run); } else { self.s.con.show_step(l.run, l.step_n); }
                            self.s.out_tab = OutTab::Consoles; self.show_tab(Tab::Output);
                        }
                        None => self.s.say(Sev::Info, "flow", format!("No {} run in this project yet: nothing to show.", stepstat::name_of(st))),
                    }
                }
                Act::StepReport(sec) => { let d = self.s.proj.dir.clone(); self.s.rep.reload(&d); self.s.rep.sel = sec; self.s.out_tab = OutTab::Reports; self.show_tab(Tab::Output); }
                Act::RunHistory => { self.s.con.show_runs(); self.s.out_tab = OutTab::Consoles; self.show_tab(Tab::Output); }
                Act::CompareRuns(st) => {
                    self.s.refresh_steps(true);
                    match self.s.step_stat(st).and_then(|x| Some((x.prev.clone()?, x.last.as_ref()?.run.clone()))) {
                        Some((a0, b0)) => { let d = self.s.proj.dir.clone(); self.s.con.compare_runs(&a0, &b0, &d); self.s.out_tab = OutTab::Consoles; self.show_tab(Tab::Output); }
                        None => self.s.say(Sev::Info, "flow", format!("Fewer than two {} runs in this project: nothing to compare.", stepstat::name_of(st))),
                    }
                }
                Act::ExplainStep(st) => { let k = match st { Step::Synth => "synthesize", Step::Impl => "implement", _ => "bitstream" }; ctx.data_mut(|d| d.insert_temp(egui::Id::new(STEP_HELP_ID), k.to_string())); }
                // author 2027-01-02: with the pane come its commands, the ribbon's Board Sim tab
                Act::Board => { self.s.board_seen = true; self.s.board.opened(); self.s.ribbon_tab = RIBBON_BOARD; self.show_central_tab(Tab::Board) }
                Act::SerialMonitor => { self.s.serial_closed = false; self.show_central_tab(Tab::Board); self.show_serial_tab(); }
                Act::Bread => if self.show_bread(Some(true)) { self.s.ribbon_tab = RIBBON_BOARD; },
                Act::BoardDemo => { self.s.board.demo = true; self.show_central_tab(Tab::Board); }
                Act::Settings(req) => {
                    let id = egui::Id::new("settings_category");
                    let cur = ctx.data(|d| d.get_temp::<usize>(id)).map_or(Section::General, Section::from_index);
                    ctx.data_mut(|d| d.insert_temp(id, settings_target(req, cur).index()));
                    self.s.win_settings = true;
                }
                Act::EditProject => match project_disabled_reason(&self.s.proj) {
                    Some(r) => self.s.toast(Sev::Warning, format!("Edit Project: {r}")),
                    None => { let tl = self.s.tools(); self.s.packs.ensure(&tl); self.s.ep.open_for(&self.s.proj); }
                },
                Act::Templates => self.s.tpl.open_dialog(),
                Act::CheckEnv => { let o = self.s.doctor_opts(); self.s.doc.open_and_check(ctx, o); }
                Act::Pins => self.show_tab_in_right(Tab::Pins),
                Act::About => self.s.win_about = true,
                Act::Help(t) => self.s.help.show(t),
                Act::FontReset => self.s.set_editor_pt(14.0),
                Act::FontStep(d) => { let v = self.s.cfg.editor_pt + d; self.s.set_editor_pt(v); }
                Act::ToggleRibbon => { self.s.cfg.ribbon_collapsed = !self.s.cfg.ribbon_collapsed; self.s.ribbon_overlay = false; self.s.cfg.save(); }
                Act::ToggleFull if web::WEB => {}   // SIMILERA Web: full screen is the browser's own (F11)
                Act::TogglePin if web::WEB => {}    // and a page cannot stay on top of other windows
                Act::ToggleFull => {
                    // Entering full screen from a maximized window left the window stuck (Windows keeps the maximized state and the exit does nothing), so a
                    // maximized window is restored first, full screen is entered a moment later, and leaving full screen maximizes it again.
                    let fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                    if fs {
                        vcmd(&ctx, egui::ViewportCommand::Fullscreen(false));
                        if self.was_max { self.timer = Some((Instant::now() + std::time::Duration::from_millis(350), 2)); }
                        self.was_max = false;
                    } else if win_is_zoomed(self.hwnd) == Some(true) {
                        self.was_max = true; toggle_max(&ctx, self.hwnd, true);
                        self.timer = Some((Instant::now() + std::time::Duration::from_millis(350), 1));
                    } else { self.was_max = false; vcmd(&ctx, egui::ViewportCommand::Fullscreen(true)); }
                }
                Act::NewProject => { let b = self.s.cfg.bundle_dir(); let d = self.s.cfg.np.clone(); self.s.wiz.open_with(Some(&b), &d); }
                Act::NewFromExample(id) => { let b = self.s.cfg.bundle_dir(); let d = self.s.cfg.np.clone(); self.s.wiz.open_example(Some(&b), &d, &id); }
                Act::NewBoardPack => { let tl = self.s.tools(); self.s.packs.ensure(&tl); self.s.nbw.open(); }
                Act::OpenProjectDlg => self.s.op.open_dialog(),
                Act::OpenProject(p) => { self.open_project(&p); }
                Act::Welcome => self.show_tab(Tab::Welcome),
                Act::Lab => { self.s.lab.poke(); self.show_tab_in_right(Tab::Lab) }
                Act::LabPage => self.show_central_tab(Tab::LabPage),
                Act::LabSubmit(replace) => self.s.lab.submit(replace),
                Act::LabClear(files) => self.finish_and_clear(&files),
                Act::OpenSaved => self.open_saved(None),
                Act::ShowSim => self.show_tab(Tab::SimView),
                Act::Keys(v) => { self.raw_pending.extend(v); ctx.request_repaint(); }
                Act::ShowWave => self.show_tab(Tab::Waveform),
                Act::SetTop(i) => {
                    if let Some(m) = project::module_names(&self.s.proj.docs[i].text).first().cloned() {
                        self.s.proj.top = m.clone(); let _ = self.s.proj.save_proj_file(); self.s.invalidate();
                        let ports = self.s.proj.top_ports(); if !ports.is_empty() { self.s.wave.set_ports(&ports); }
                        self.s.vwf_dut = None; // Waveform Simulation drives the top module again
                        self.s.say(Sev::Info, "flow", format!("Top module set to {m}"));
                    } else { self.s.toast(Sev::Warning, "No module found in this file"); }
                }
                Act::WavePorts => {
                    let ports = self.s.proj.top_ports();
                    if ports.is_empty() { self.s.toast(Sev::Warning, "The top module has no ports I could read"); } else { self.s.wave.set_ports(&ports); self.s.vwf_dut = None; self.s.toast(Sev::Info, format!("{} ports of {}", ports.len(), self.s.proj.top)); }
                }
                // GS-19 S5, Simulate schematic: save (which writes the Verilog), refuse on a rule-check error with the message list (acceptance 4),
                // make the schematic's module the one Waveform Simulation drives, its ports the rows (drawn inputs kept when the ports are the same),
                // and run the existing Icarus flow; no new simulator
                Act::SimSchematic(i) => {
                    use similera_core::simsch as ss;
                    if self.s.busy() { self.s.toast(Sev::Warning, "A run is going on"); continue; }
                    if i >= self.s.proj.docs.len() || self.s.proj.docs[i].kind != Kind::Schematic { continue; }
                    let name = self.s.proj.docs[i].name.clone();
                    self.s.sch_posted.remove(&i); // the list is shown again on every Simulate
                    if let Err(e) = self.s.save_all_files() { self.s.say(Sev::Error, "schematic", e); continue; }
                    let Ok(d) = ss::parse(&self.s.proj.docs[i].saved) else { self.s.say(Sev::Error, "schematic", format!("[SCH-008] {name} cannot be read")); continue };
                    let a = ss::analyse(&d);
                    if a.errors() > 0 {
                        self.s.say(Sev::Error, "schematic", format!("{name} not simulated: {} rule-check error(s), listed above; click one to see the part", a.errors()));
                        self.s.toast(Sev::Error, format!("{name}: fix the rule-check errors first"));
                        self.s.out_tab = OutTab::Messages;
                        continue;
                    }
                    // the generated file must be the schematic's own (not kept after a hand edit)
                    let vp = ss::gen_path(&self.s.proj.docs[i].path, &d);
                    let src_sha = similera_core::pack::sha256_hex(self.s.proj.docs[i].saved.as_bytes());
                    let current = similera_core::fsx::read_to_string(&vp).map(|t| ss::generated_state(&t) == ss::GenState::Clean { source_sha: src_sha }).unwrap_or(false);
                    if !current {
                        self.s.say(Sev::Error, "schematic", format!("{name} not simulated: {} is not the Verilog of the schematic (answer Overwrite to write it)", vp.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()));
                        continue;
                    }
                    let ports: Vec<project::Port> = a.netlist.ports.iter().map(|p| project::Port { name: p.name.clone(), width: p.width.clamp(1, 64) as u8, input: !p.out, inout: false, lsb: 0, asc: false }).collect();
                    if ports.is_empty() { self.s.toast(Sev::Warning, format!("{name} has no ports to simulate")); continue; }
                    if !self.s.wave.same_ports(&ports) { self.s.wave.set_ports(&ports); }
                    self.s.wave.dut_params.clear();
                    self.s.vwf_dut = Some(d.module.clone());
                    self.s.say(Sev::Info, "schematic", format!("Simulate schematic: {name} (module {}) with the waveform editor's input rows; draw the inputs and press Simulate there to run again", d.module));
                    self.s.acts.push(Act::Run(Step::Vwf));
                }
                Act::AddSource => {
                    // S23: ask for the name and the type first (the file is written by add_source_file on Create)
                    if self.s.wiz.open { self.s.toast(Sev::Warning, "Finish or cancel New Project first"); continue; }
                    let (dir, docs) = (self.s.proj.dir.clone(), self.s.proj.docs.iter().map(|d| d.name.to_ascii_lowercase()).collect::<Vec<_>>());
                    self.s.addsrc.open_with(&|f: &str| dir.join(f).fs_exists() || docs.contains(&f.to_ascii_lowercase()));
                }
                Act::NewSchematic => {
                    // schematic_<n>.simsch with module schematic_<n> (its generated file is schematic_<n>.v); neither file may exist yet
                    let dir = self.s.proj.dir.clone();
                    let mut n = 1;
                    while dir.join(format!("schematic_{n}.simsch")).fs_exists() || dir.join(format!("schematic_{n}.v")).fs_exists() || self.s.proj.docs.iter().any(|d| d.name == format!("schematic_{n}.simsch")) { n += 1; }
                    let (name, module) = (format!("schematic_{n}.simsch"), format!("schematic_{n}"));
                    let text = similera_core::simsch::to_text(&similera_core::simsch::Doc::new(&module));
                    let path = dir.join(&name);
                    match similera_core::fsx::write(&path, &text) {
                        Err(e) => { self.s.say(Sev::Error, "schematic", format!("PRJ-003: cannot write {name}: {e}")); self.s.toast(Sev::Error, format!("cannot write {name}")); }
                        Ok(()) => {
                            if let Some(i) = self.s.upsert_doc(&path, &text) {
                                self.s.say(Sev::Info, "schematic", format!("Created {name} (module {module}); saving it writes {module}.v, a design source of the project"));
                                self.s.toast(Sev::Info, format!("Created {name}"));
                                let (dock, s) = (&mut self.dock, &mut self.s); s.open_doc(dock, i);
                            }
                        }
                    }
                }
                Act::NewTestbench(module) => {
                    let dir = self.s.proj.dir.clone();
                    let src = self.s.proj.docs.iter().find(|d| d.kind == Kind::Design && project::module_names(&d.text).iter().any(|m| *m == module)).map(|d| d.text.clone());
                    let docs: Vec<String> = self.s.proj.docs.iter().map(|d| d.name.to_ascii_lowercase()).collect();
                    let name = similera_core::tbgen::file_name(&module, &|n| dir.join(n).fs_exists() || docs.contains(&n.to_ascii_lowercase()));
                    let stem = name.trim_end_matches(".sv").to_string();
                    // the clock period of the project's constraints (create_clock), 10 ns when there is none
                    let period = similera_core::flow::Cfg::base(&self.s.proj, &self.s.tools()).freq;
                    let period = if period > 0.0 { 1000.0 / period as f64 } else { 10.0 };
                    match src.ok_or_else(|| format!("no design source defines module {module}")).and_then(|t| similera_core::tbgen::skeleton(&t, &module, &stem, period)) {
                        Err(e) => { self.s.say(Sev::Error, "flow", format!("New Testbench: {e}")); self.s.toast(Sev::Error, "New Testbench: see Messages"); }
                        Ok(text) => {
                            let path = dir.join(&name);
                            match similera_core::fsx::write(&path, &text) {
                                Err(e) => { self.s.say(Sev::Error, "flow", format!("PRJ-003: cannot write {name}: {e}")); self.s.toast(Sev::Error, format!("cannot write {name}")); }
                                Ok(()) => {
                                    self.s.proj.set("sim_top", &stem);
                                    if let Err(e) = self.s.proj.save_proj_file() { self.s.say(Sev::Error, "flow", format!("cannot save the project file: {e}")); }
                                    if let Some(i) = self.s.upsert_doc(&path, &text) {
                                        self.s.say(Sev::Info, "flow", format!("Created {name}, a testbench of {module}; it is now the simulation top (Run Simulation runs it). Add the stimulus and the checks below its TODO line."));
                                        self.s.toast(Sev::Info, format!("Created {name}"));
                                        let (dock, s) = (&mut self.dock, &mut self.s); s.open_doc(dock, i);
                                    }
                                }
                            }
                        }
                    }
                }
                Act::ShowReports => { self.s.out_tab = OutTab::Reports; self.show_tab(Tab::Output); }
                Act::ShowOutput(o) => { self.s.out_tab = o; self.show_tab(Tab::Output); }
                Act::Cause => {
                    if self.s.simwave.vcd_src.is_none() { self.s.toast(Sev::Info, "Run Simulation (F5) first, then right-click a signal in the Simulation view: Why this value?"); }
                    self.show_tab_in_right(Tab::Cause);
                }
                // U-2: the ribbon's Board Sim tab shows the pane (the Serial Monitor its own tab) and carries the command out as the pane would
                Act::BoardCmd(ui_board::BoardCmd::Breadboard) => { self.show_bread(None); }
                Act::BoardCmd(c) => {
                    if board_cmd_shows(c).is_none() { self.s.acts.push(Act::SerialMonitor); }
                    else {
                        self.s.board_seen = true;
                        if matches!(c, ui_board::BoardCmd::ShowBoard | ui_board::BoardCmd::Checks) { self.s.board.opened(); }
                        // the Breadboard in front shows the same run
                        if !(ui_board::acts_on_the_run(c) && self.s.bread.with_fpga() && self.active_tabs().contains(&Tab::Bread)) { self.show_central_tab(Tab::Board); }
                        let o = ui_board::board_cmd(&mut self.s.board, c);
                        board_out(&mut self.s, ctx, o);
                    }
                }
                Act::Mode(m) => self.set_mode(ctx, m),
                Act::ResetLayout => { self.default_layout(); let i = self.s.sel_src; let (dock, s) = (&mut self.dock, &mut self.s); if i < s.proj.docs.len() { s.open_doc(dock, i); } }
                Act::Save => { let i = self.s.active_doc; self.s.save_one(i); }
                Act::Src(c) => self.src_cmd(ctx, c),
                Act::Archive(runs, to) => {
                    if let Err(e) = self.s.save_all_files() { self.s.say(Sev::Error, "flow", e); }
                    let dir = self.s.proj.dir.clone();
                    let start = dir.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| dir.clone());
                    let dest = to.or_else(|| crate::dlgutil::FileDialog::new().set_title("Archive Project").set_directory(&start).set_file_name(similera_core::archive::default_name(&dir)).add_filter("Zip archive", &["zip"]).save_download());
                    if let Some(d) = dest {
                        match similera_core::archive::write(&dir, &d, similera_core::archive::Opts { with_runs: runs }) {
                            Ok(s) => { if let Err(e) = dlgutil::finish_download(&d) { self.s.say(Sev::Error, "flow", format!("Archive Project: {e}")); } self.s.say(Sev::Info, "flow", similera_core::archive::describe(&s)); self.s.toast(Sev::Info, format!("Project archived: {} ({} files)", d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), s.files)); }
                            Err(e) => { self.s.say(Sev::Error, "flow", format!("Archive Project: {e}")); self.s.toast(Sev::Error, format!("Archive Project failed: {e}")); }
                        }
                    }
                }
                Act::ExportVivado(to) => {
                    if let Err(e) = self.s.save_all_files() { self.s.say(Sev::Error, "flow", e); }
                    let dir = self.s.proj.dir.clone();
                    let start = dir.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| dir.clone());
                    // the folder picked is used when it is empty or an earlier export; otherwise the export goes into <picked>/<project>-vivado
                    let dest = to.or_else(|| crate::dlgutil::FileDialog::new().set_title("Export Project for Vivado: choose a folder").set_directory(&start).pick_folder()).map(|d| {
                        let usable = similera_core::fsx::read_dir(&d).map(|mut r| r.next().is_none()).unwrap_or(true) || d.join(similera_core::vexport::README).fs_is_file();
                        if usable { d } else { d.join(similera_core::vexport::default_dir(&dir).file_name().unwrap_or_default()) }
                    });
                    if let Some(d) = dest {
                        match similera_core::vexport::write(&self.s.proj, &d) {
                            Ok(s) => { self.s.say(Sev::Info, "flow", similera_core::vexport::describe(&s)); self.s.toast(Sev::Info, format!("Exported for Vivado: {} ({} files); run {} there", d.display(), s.files, similera_core::vexport::SCRIPT)); }
                            Err(e) => { self.s.say(Sev::Error, "flow", format!("Export for Vivado: {e}")); self.s.toast(Sev::Error, format!("Export for Vivado failed: {e}")); }
                        }
                    }
                }
                Act::SaveAll => match self.s.save_all_files() { Ok(n) => { self.s.say(Sev::Info, "flow", format!("Saved {n} file(s) and the project file")); self.s.toast(Sev::Info, format!("Saved {n} file(s)")); } Err(e) => self.s.say(Sev::Error, "flow", e) },
                Act::ToggleTheme => { let id = if self.s.p.dark { "light" } else { "dark" }; self.set_theme(ctx, id); }
                Act::SetTheme(id) => self.set_theme(ctx, &id),
                Act::WaveCursors(which) => {
                    // one setting for the waveform editor, the simulation results and the compare view
                    let (mut a, mut b) = (self.s.wave.show_a, self.s.wave.show_b);
                    match which { 0 => a = !a, 1 => b = !b, _ => { let on = !(a || b); a = on; b = on; } }
                    for w in [&mut self.s.wave, &mut self.s.simwave, &mut self.s.net.wave] { w.show_a = a; w.show_b = b; }
                    self.s.cfg.wave_cursors = self.s.wave.hidden_cursors_text(); self.s.settings_dirty = true;
                    self.s.toast(Sev::Info, format!("Cursor A {}, cursor B {}", if a { "shown" } else { "hidden" }, if b { "shown" } else { "hidden" }));
                }
                Act::TogglePin => { let on = !self.s.cfg.pin_top; self.s.cfg.pin_top = on; ctx.request_repaint(); self.s.toast(Sev::Info, if on { "Window kept on top until SIMILERA closes; not while it is maximized or full screen" } else { "Window no longer kept on top" }.to_string()); }
                Act::Stop => {
                    if let Some(j) = &self.s.job { j.cancel.store(true, std::sync::atomic::Ordering::Relaxed); self.s.cancelled = true; }
                    // SIMILERA Web: the Worker does not watch job.cancel; this ends it and the job with Done { ok: false }
                    #[cfg(target_arch = "wasm32")]
                    if self.s.job.is_some() { similera_core::webclient::cancel(); }
                    if let Some(j) = &self.s.lint_job { j.cancel.store(true, std::sync::atomic::Ordering::Relaxed); }
                    self.s.net.cancel();
                }
                Act::FindAll => { self.s.find.open = true; self.s.find.focus = true; self.s.find.all = true; }
                Act::Commands => { self.s.cmds = cmdsearch::State { open: true, focus: true, ..Default::default() }; }
                Act::GoTo => { self.s.find.goto = true; self.s.find.goto_text.clear(); }
                Act::EditKey(key) => {
                    // the menu took the keyboard and with it the selection of the text: both are given back, then the key is pressed
                    let (i, view) = self.s.active_view; let id = ed_id(i, view);
                    let (d, a, b) = self.s.cur_chars;
                    if let (true, Some(mut st)) = (d == i, egui::TextEdit::load_state(&ctx, id)) { st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b)))); st.store(&ctx, id); }
                    ctx.memory_mut(|m| m.request_focus(id));
                    self.raw_pending.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }); ctx.request_repaint();
                }
                Act::Find(rep) => { self.s.find.open = true; self.s.find.focus = true; if rep { self.s.find.replace = true; } }
                Act::JumpKeep(f, line) => { self.s.jump_focus = false; self.s.acts.push(Act::Jump(f, line)); }
                Act::Jump(f, line) => {
                    self.s.dbg_in[2] = 1000 + line as u32;
                    // a schematic's rule-check message: open the schematic and select the part (`line` is the message number, see `post_erc`)
                    if let Some(i) = self.s.sch_select(&f, line) {
                        let (dock, s) = (&mut self.dock, &mut self.s); s.open_doc(dock, i);
                        ctx.request_repaint();
                    } else if let Some(i) = self.s.proj.docs.iter().position(|d| d.name == f) {
                        let (dock, s) = (&mut self.dock, &mut self.s); let v = s.open_doc(dock, i); s.jump = Some((i, line)); s.jump_view = Some(v);
                        ctx.request_repaint();
                    } else { self.s.toast(Sev::Warning, format!("{f} is not part of the project")); }
                }
                Act::WaveOpenVcd(sim) => {
                    let Some(f) = test_hook("SIMILERA_VCD").map(PathBuf::from).or_else(|| crate::dlgutil::FileDialog::new().add_filter("Value change dump", &["vcd"]).set_title("Open VCD").pick_file()) else { continue };
                    match similera_core::fsx::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| vcd::parse(&t)) {
                        Ok(v) => {
                            let m = if sim { self.s.simwave.load_vcd(&v) } else { self.s.wave.load_vcd(&v) }; self.s.say(Sev::Info, "sim", m);
                            // view state (bus radix, expanded buses, cursors, zoom) saved beside the VCD as <name>.simwave
                            if let Ok(t) = similera_core::fsx::read_to_string(f.with_extension("simwave")) {
                                let w = if sim { &mut self.s.simwave } else { &mut self.s.wave };
                                match w.apply_view(&t) { Ok(n) => self.s.say(Sev::Info, "sim", format!("View settings restored for {n} signal(s) from {}", f.with_extension("simwave").display())), Err(e) => self.s.say(Sev::Warning, "sim", format!("Ignored {}: {e}", f.with_extension("simwave").display())) }
                            }
                            if sim { self.show_tab(Tab::SimView) } else { self.show_tab(Tab::Waveform) }
                        }
                        Err(e) => { self.s.say(Sev::Error, "sim", format!("{}: {e}", f.display())); self.s.toast(Sev::Error, "Could not read the VCD file"); }
                    }
                }
                // G-11 (W3): another VCD file compared with this waveform (SIMILERA_CMP_VCD names the file for the checks)
                Act::WaveCompareVcd(sim) => {
                    let Some(f) = test_hook("SIMILERA_CMP_VCD").map(PathBuf::from).or_else(|| crate::dlgutil::FileDialog::new().add_filter("Value change dump", &["vcd"]).set_title("Compare with VCD").pick_file()) else { continue };
                    match similera_core::fsx::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| vcd::parse(&t)) {
                        Ok(v) => {
                            let label = f.file_name().map_or("the other file".to_string(), |n| n.to_string_lossy().to_string());
                            let m = if sim { self.s.simwave.compare_with(&v, &label) } else { self.s.wave.compare_with(&v, &label) };
                            self.s.say(Sev::Info, "sim", m);
                        }
                        Err(e) => { self.s.say(Sev::Error, "sim", format!("{}: {e}", f.display())); self.s.toast(Sev::Error, "Could not read the VCD file"); }
                    }
                }
                Act::WaveSaveVcd(sim) => {
                    let Some(f) = test_hook("SIMILERA_VCD").map(PathBuf::from).or_else(|| crate::dlgutil::FileDialog::new().add_filter("Value change dump", &["vcd"]).set_file_name("waveform.vcd").set_title("Save VCD").save_file()) else { continue };
                    let text = if sim { self.s.simwave.to_vcd() } else { self.s.wave.to_vcd() };
                    match similera_core::fsx::write(&f, text) {
                        Ok(_) => {
                            let view = if sim { self.s.simwave.view_json() } else { self.s.wave.view_json() };
                            let _ = similera_core::fsx::write(f.with_extension("simwave"), view);
                            self.s.toast(Sev::Info, format!("Saved {} (and its .simwave view settings)", f.display()))
                        }
                        Err(e) => self.s.toast(Sev::Error, format!("cannot save: {e}")),
                    }
                }
            }
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        let p = self.s.p;
        // GS-17: the data folder is known from the start (a staging folder left by a killed import is removed); a finished import or remove reports here
        if !self.s.data.ready() { let d = ui_data::data_dir_of(&self.s.cfg.bundle_dir()); self.s.data.set_data_dir(d); }
        { let t = self.s.stamp(); for n in self.s.data.tick(ctx, &p, &t) { use similera_core::messages::Sev as MSev; let fs = match n.msg.sev { MSev::Error => Sev::Error, MSev::Warning | MSev::Important => Sev::Warning, MSev::Info => Sev::Info }; self.s.msgs.push(n.msg); self.s.toast(fs, n.toast); } }
        if self.s.win_settings { self.settings_window(ctx); }
        if self.s.win_about {
            let mut open = !crate::esc_top(ctx, "About SIMILERA");
            let ppp = ctx.pixels_per_point();
            egui::Window::new(format!("About {}", similera_core::PRODUCT)).id(egui::Id::new("About SIMILERA")).open(&mut open).collapsible(false).max_width(web::fit_w(ctx)).vscroll(true).max_height((ctx.content_rect().height() - 24.0).max(120.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                if let Some(w) = &self.s.logo_wm { let bg = ui.visuals().window_fill; logo::show(ui, &mut self.s.logo_anim, [&w[0], &w[1]], &p.logo, bg, 120.0, self.s.cfg.animate_logo, false); } else if let Some(l) = &self.s.logo { let r = ui.allocate_exact_size(vec2(150.0 * 2.0, 40.0), Sense::hover()).0; logo::paint_wordmark(ui.painter(), [&l[0], &l[1]], r, &p.logo); } else { ui.label(RichText::new("SIMILERA").size(22.0).strong()); }
                if similera_core::EDITION == "lab" { ui.label(RichText::new(similera_core::PRODUCT).size(18.0).strong().color(p.accent)); }
                ui.label("SIMulation and Implementation Lab for Education on Reconfigurable Arrays");
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{} version {} ({}; built on egui 0.38 + egui_dock 0.23)", similera_core::PRODUCT, similera_core::SHOWN_VERSION, if cfg!(feature = "web") { "runs in the browser" } else if similera_core::EDITION == "lab" { "lab edition: no command line" } else { "full edition" })).color(p.dim));
                if ui.small_button("Copy version").on_hover_text("For a message about a fault").clicked() { crate::export::copy_text(ctx, format!("{} {}, {}", similera_core::PRODUCT, similera_core::SHOWN_VERSION, std::env::consts::OS)); }
                ui.label(RichText::new("Copyright (c) 2026 Sajid Muhaimin Choudhury.").color(p.dim));
                ui.label(RichText::new("Licensed under the Apache License, Version 2.0 (LICENSE and NOTICES.md in the program folder).").color(p.dim));
                credit_line(ui, &p);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Cite as: Choudhury, S. M. (2026). SIMILERA. Zenodo.").color(p.dim));
                    ui.hyperlink_to("doi:10.5281/zenodo.25610456", "https://doi.org/10.5281/zenodo.25610456");
                });
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Display scale {:.2} pixels per point, UI scale setting {:.2}", ppp, self.s.cfg.ui_scale)).color(p.dim).small());
                ui.label(RichText::new(format!("Fonts: {}", if self.s.fonts_note.is_empty() { "egui built-in" } else { &self.s.fonts_note })).color(p.dim).small());
                ui.add_space(8.0);
                egui::CollapsingHeader::new("Libraries, fonts and tools, with their licences").show(ui, |ui| {
                ui.label(RichText::new("Rust libraries (licence fields from cargo metadata; full list in THIRD_PARTY.md)").strong());
                for (n, l) in [("eframe, egui, egui_dock 0.23, accesskit", "MIT OR Apache-2.0 (egui_dock: MIT; accesskit_winit: Apache-2.0)"), ("rfd (file dialogs)", "MIT"), ("png, skrifa, raw-window-handle", "MIT OR Apache-2.0 (raw-window-handle: also Zlib)"), ("serde, serde_json", "MIT OR Apache-2.0")] {
                    ui.horizontal(|ui| { ui.label(RichText::new(n).monospace()); ui.label(RichText::new(l).color(p.dim)); });
                }
                ui.label(RichText::new("Fonts embedded by egui: Hack (MIT), Ubuntu-Light (Ubuntu Font Licence 1.0), Noto Emoji (SIL OFL 1.1), emoji-icon-font (MIT).").color(p.dim).small());
                ui.label(RichText::new("Tools in the bundle (Yosys, nextpnr, fpga-as, Project Apicula, Icarus Verilog, openFPGALoader) keep their own licences: see NOTICES.md and LICENSES/ in the bundle.").color(p.dim).small());
                });
                ui.label(RichText::new("Board names (such as Nexys A7-100T, Digilent) are used only to say which board a pack is for. SIMILERA is not affiliated with or endorsed by Digilent. The board drawings are SIMILERA's own; pin data from Digilent's digilent-xdc files (MIT).").color(p.dim).small());
            });
            self.s.win_about = open;
        }
        // GS-18 S4, author's answer A4: a generated `.v` changed by hand is never merged: Overwrite it from the schematic, or Keep it
        if let Some((i, path, foreign)) = self.s.sch_conflict.clone() {
            let vn = path.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            let sn = self.s.proj.docs.get(i).map(|d| d.name.clone()).unwrap_or_default();
            let mut pick: Option<bool> = None;
            egui::Window::new("Generated Verilog was changed").id(egui::Id::new("sch_conflict")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label(if foreign { format!("{vn} exists but was not written by SIMILERA from {sn}.") } else { format!("{vn} was changed by hand (or has unsaved edits) since it was generated from {sn}.") });
                ui.label(RichText::new("Overwrite replaces it with the Verilog of the schematic; Keep leaves it, and then the schematic and the file differ. Nothing is merged.").color(p.dim));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Overwrite").clicked() { pick = Some(true); }
                    if ui.button("Keep").clicked() { pick = Some(false); }
                });
            });
            match pick {
                Some(true) => { self.s.sch_conflict = None; if i < self.s.proj.docs.len() { self.s.regen(i, true); } }
                Some(false) => { self.s.sch_conflict = None; self.s.say(Sev::Warning, "schematic", format!("{vn} kept as edited; it does not match {sn} (save the schematic again to be asked again)")); }
                None => {}
            }
        }
        self.command_search(ctx);
        helpwin::show(ctx, &p, &mut self.s.help);
        if ui_truth::show(ctx, &p, &mut self.s.truth, &self.s.proj) {
            match self.s.proj.save_all() { Ok(_) => { let (d, t) = (self.s.proj.dir.clone(), self.s.tools()); self.s.truth.start(ctx, &d, t); } Err(e) => self.s.toast(Sev::Error, e) }
        }
        { let o = self.s.doctor_opts(); ui_doctor::show(ctx, &mut self.s.doc, &p, &|| o.clone()); }
        if let ui_ta::Out::Open(zip) = ui_ta::show(ctx, &p, &mut self.s.ta) { self.ta_open(&zip); }
        self.step_help_window(ctx);
        ui_boardwiz::show(ctx, &mut self.s.nbw, &p);
        match ui_wizard::show(ctx, &mut self.s.wiz, &p, self.s.logo.as_ref(), &|t, s| pick_folder(t, s)) {
            ui_wizard::Out::Created(dir, notes) => {
                let opened = self.open_project(&dir);
                for n in notes { self.s.say(Sev::Warning, "flow", n); }
                self.s.toast(Sev::Info, "Project created");
                // U-6: a sample brings a student README; it opens read-only beside the top module
                if !opened { if let Some(leave::To::Open { readme, .. }) = &mut self.s.leave { *readme = true; } }
                else if self.s.proj.dir.join("README.md").fs_is_file() { self.s.readme = None; self.show_central_tab(Tab::Readme); }
                else if self.s.proj.dir.join(similera_core::breadboard::FILE).fs_is_file() { self.show_bread(Some(true)); }
            }
            // S22: Create did not proceed: say why in Messages too (the wizard shows it beside its buttons)
            ui_wizard::Out::Failed(why) => { self.s.say(Sev::Error, "flow", format!("New Project: the project was not created: {why}")); self.s.toast(Sev::Error, "New Project: not created (see Messages)"); }
            ui_wizard::Out::None => {}
        }
        {
            // S23: the Add Source prompt
            let (dir, docs) = (self.s.proj.dir.clone(), self.s.proj.docs.iter().map(|d| d.name.to_ascii_lowercase()).collect::<Vec<_>>());
            // the modules a testbench can be for: the top module first
            let mut mods: Vec<String> = if self.s.addsrc.open { self.s.proj.docs.iter().filter(|d| d.kind == Kind::Design).flat_map(|d| project::module_names(&d.text)).collect() } else { vec![] };
            mods.sort_by_key(|m| *m != self.s.proj.top);
            match ui_addsrc::show(ctx, &mut self.s.addsrc, &p, &self.s.proj.pin_file(), &mods, &|f: &str| dir.join(f).fs_exists() || docs.contains(&f.to_ascii_lowercase())) {
                ui_addsrc::Out::Create { file, text } => self.add_source_file(&file, &text),
                ui_addsrc::Out::Testbench(m) => self.s.acts.push(Act::NewTestbench(m)),
                ui_addsrc::Out::Existing => self.s.acts.push(Act::Src(ui_srcmenu::Cmd::AddExisting)),
                ui_addsrc::Out::None => {}
            }
        }
        match { let s = &mut self.s; ui_srcmenu::show(ctx, &mut s.srcmenu, &p, &s.proj) } {
            ui_srcmenu::Out::None => {}
            _ if self.s.busy() => self.s.toast(Sev::Warning, "A run is using the files: wait until it ends"),
            ui_srcmenu::Out::Rename(i, n) => self.src_rename(i, &n),
            ui_srcmenu::Out::Duplicate(i, n) => self.src_duplicate(i, &n),
            ui_srcmenu::Out::Remove(i, t) => self.src_remove(ctx, i, Some(&t)),
        }
        self.s.disk_ask_window(ctx); // S11
        self.leave_window(ctx);
        match ui_editproj::show(ctx, &mut self.s.ep, &p, &self.s.proj, self.s.packs.registry()) {
            ui_editproj::Out::Apply(pl, pins) => self.apply_project_edit(pl, pins),
            ui_editproj::Out::AddSource => self.s.acts.push(Act::AddSource),
            ui_editproj::Out::Timing => self.s.acts.push(Act::Timing),
            ui_editproj::Out::None => {}
        }
        if self.s.op.open {
            let mut rec: Vec<PathBuf> = self.s.recents().into_iter().map(PathBuf::from).collect();
            // SIMILERA Web: every project kept in the browser, the recent ones first
            if web::WEB { for d in ui_openproj::projects_in(&config::dir().join("projects")) { if !rec.contains(&d) { rec.push(d); } } }
            match ui_openproj::show(ctx, &mut self.s.op, &p, &rec, &|t, s| pick_folder(t, s)) {
                ui_openproj::Out::Open(d) => if !self.open_project(&d) && self.s.leave.is_none() { self.s.op.err = Some(match Project::load(&d) { Err(e) => format!("Not opened: {e}"), Ok(_) => "Not opened: see Messages.".into() }); },
                ui_openproj::Out::Forget(d) => { let k = d.display().to_string(); self.s.cfg.recent.retain(|r| *r != k); self.s.cfg.save(); }
                ui_openproj::Out::Zip => if let Some(z) = dlgutil::file_dialog().set_title(OPEN_ZIP_TITLE).add_filter("Zip archive", &["zip"]).pick_file() { self.open_zip(&z, &self.s.new_location()); },
                ui_openproj::Out::New => { self.s.op.open = false; self.s.acts.push(Act::NewProject); }
                ui_openproj::Out::None => {}
            }
        }
        {
            let can_insert = self.s.active_doc < self.s.proj.docs.len() && self.s.proj.docs[self.s.active_doc].lang == Lang::Verilog;
            let target = if can_insert { self.s.proj.docs[self.s.active_doc].name.clone() } else { String::new() };
            let b = self.s.cfg.bundle_dir();
            match ui_templates::show(ctx, &mut self.s.tpl, &p, Some(&b), can_insert, &target) {
                ui_templates::Out::Insert(text) => { self.s.insert = Some(text); ctx.request_repaint(); }
                ui_templates::Out::NewFile { name, text } => self.add_source_file(&name, &text),
                ui_templates::Out::None => {}
            }
        }
        // W6: one notice at a time, in the middle just above the status bar
        if let Some(left) = toast_turn(&mut self.s.toasts, Instant::now()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            egui::Area::new(egui::Id::new("toasts")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -32.0)).order(egui::Order::Tooltip).interactable(false).show(ctx, |ui| {
                for t in self.s.toasts.iter().take(1) {
                    let a = (left / 0.5).clamp(0.0, 1.0);
                    let c = sev_color(&p, t.sev);
                    egui::Frame::new().fill(p.raised.gamma_multiply(a)).stroke(Stroke::new(1.0, c.gamma_multiply(a))).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            icons::paint(ui.painter(), r.center(), 5.5, match t.sev { Sev::Error => Icon::Error, Sev::Warning => Icon::Warn, Sev::Info => Icon::Check }, c.gamma_multiply(a));
                            ui.label(RichText::new(&t.text).color(p.text.gamma_multiply(a)));
                        });
                    });
                }
            });
        }
    }

    /// "Explain this step" (GS-12): the popover of a flow stage. A click on the info icon of a stage (Flow Navigator) or of the Build Log header leaves the step key in
    /// the context's temporary data (`STEP_HELP_ID`); this window shows its text from `similera_core::steps`, bounded to the window, closes with Esc, Close or a click outside.
    fn step_help_window(&mut self, ctx: &egui::Context) {
        let p = self.s.p;
        if let Some(k) = ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::new(STEP_HELP_ID))) {
            self.s.step_help = Some(k);
            self.step_help_frame = ctx.cumulative_frame_nr();
        }
        let Some(key) = self.s.step_help.clone() else { return };
        let Some(e) = similera_core::steps::info(&key) else { self.s.step_help = None; return };
        let mut open = true;
        let avail = ctx.content_rect().shrink(12.0);
        let level = self.s.cfg.level();
        // the text scrolls inside the window and the Copy / Close row stays in view below it, so nothing is cut off in a small window
        let body_max = (avail.height() - 170.0).max(90.0);
        let shown = egui::Window::new("Explain this step").open(&mut open).collapsible(false).max_width(web::fit_w(ctx)).resizable(true).vscroll(false)
            .default_width(440.0f32.min(avail.width())).max_size(avail.size()).constrain_to(avail).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.label(RichText::new(&e.title).size(17.0).strong().color(p.text));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("step_help_scroll").max_height(body_max).auto_shrink([false, true]).show(ui, |ui| {
                let sec = |ui: &mut Ui, head: &str, body: &str| {
                    ui.add_space(5.0);
                    ui.label(RichText::new(head).size(11.5).color(p.dim));
                    ui.add(egui::Label::new(RichText::new(body).size(13.5).color(p.text)).wrap());
                };
                sec(ui, "WHAT IT DOES", &e.what);
                sec(ui, "TOOL", &e.tools);
                sec(ui, "READS", &e.reads);
                sec(ui, "WRITES", &e.writes);
                sec(ui, "TYPICAL TIME", &e.time);
                sec(ui, "TIP", &e.tip);
                ui.add_space(5.0);
                ui.label(RichText::new(format!("Verbosity: {}. Settings > Flow changes how much each tool prints.", level.title())).size(12.0).color(p.dim));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Copy").on_hover_text("Copy the text").clicked() { crate::export::copy_text(ui.ctx(), similera_core::steps::render(e)); }
                if ui.button("Close").clicked() { self.s.step_help = None; }
                if let Some(n) = step_after(&key).and_then(similera_core::steps::info) { if ui.button(format!("Next: {}", n.title)).on_hover_text("Explain the step after this one").clicked() { self.s.step_help = step_after(&key).map(str::to_string); } }
            });
        });
        if let Some(r) = shown {
            let top = ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(r.response.layer_id);
            if top && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { open = false; }
            let rect = r.response.rect;
            let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().map_or(false, |pp| !rect.contains(pp)));
            if outside && ctx.cumulative_frame_nr() > self.step_help_frame + 1 { open = false; }
        }
        if !open { self.s.step_help = None; }
    }

    /// Settings: a window that sizes itself to the screen (default size and maximum = the work area minus a margin), resizable, kept inside the screen (also when moved or
    /// resized), a category list on the left, scrolling content on the right and a button row pinned at the bottom, so nothing runs out of bounds at any scale.
    fn settings_window(&mut self, ctx: &egui::Context) {
        let p = self.s.p;
        let mut open = !crate::esc_top(ctx, "Settings");
        let mut new_theme: Option<String> = None;
        let mut font_out: Option<fonts::Outcome> = None;
        let screen = ctx.content_rect();
        let avail = screen.shrink(16.0);
        let size = vec2(820.0f32.min(avail.width()), 600.0f32.min(avail.height()));
        let cat_id = egui::Id::new("settings_category");
        let h_id = egui::Id::new("settings_height");
        let x0_id = egui::Id::new("settings_overhead");
        let last_h: f32 = ctx.data(|d| d.get_temp::<f32>(h_id)).unwrap_or(size.y);
        // height of the window around the scrolling body (title bar, margins, button row), measured at the first frame and then kept: the body follows the window's height when the user resizes it
        let overhead: f32 = ctx.data(|d| d.get_temp::<f32>(x0_id)).unwrap_or(109.0);
        let mut sec = Section::from_index(ctx.data_mut(|d| *d.get_temp_mut_or(cat_id, Section::General.index())));
        let proj_reason = project_disabled_reason(&self.s.proj);
        let proj_name = self.s.proj.name.clone();
        let win = egui::Window::new("Settings").id(egui::Id::new("Settings")).open(&mut open).collapsible(false).vscroll(true).max_height((ctx.content_rect().height() - 24.0).max(120.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(true).default_size(size).min_size(vec2(360.0f32.min(size.x), 240.0f32.min(size.y))).max_size(avail.size())
            .constrain_to(avail).default_pos(avail.center() - size * 0.5).show(ctx, |ui| {
            ui.spacing_mut().slider_width = 220.0f32.min(ui.available_width() * 0.5);
            let lab = |ui: &mut Ui, t: &str| { ui.allocate_ui_with_layout(vec2(150.0, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.label(RichText::new(t).color(p.text)); }); };
            let body_h = (last_h.min(avail.height()) - overhead).max(60.0);
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("settings_body_used"), body_h));
            ui.horizontal_top(|ui| {
                // category list
                ui.allocate_ui_with_layout(vec2(SETTINGS_ITEM_W + 10.0, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::ScrollArea::vertical().id_salt("settings_cats").auto_shrink([false, false]).show(ui, |ui| { settings_cats(ui, &p, &mut sec, &proj_name, proj_reason); });
                });
                { let (r, _) = ui.allocate_exact_size(vec2(10.0, body_h), Sense::hover()); ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, p.border)); }
                ui.allocate_ui(vec2(ui.available_width(), body_h), |ui| { egui::ScrollArea::vertical().id_salt("settings_scroll").auto_shrink([false, false]).show(ui, |ui| { ui.vertical(|ui| {
                    ui.set_min_width(ui.available_width());
                    let head = if sec == Section::Project { format!("PROJECT: {}", proj_name.to_uppercase()) } else { sec.title().to_uppercase() };
                    ui.label(RichText::new(head).size(11.5).color(p.dim));
                    ui.add(egui::Label::new(RichText::new(sec.saved_in()).size(12.0).color(p.accent)).wrap());
                    ui.add_space(6.0);
                    match sec {
                        Section::Project => {
                            if let Some(why) = proj_reason { ui.add(egui::Label::new(RichText::new(why).color(p.err)).wrap()); }
                            ui.add_enabled_ui(proj_reason.is_none(), |ui| self.project_page(ui, &p));
                        }
                        Section::General => {
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.full_menu, "Show the full menu bar (File, Edit, Flow ...) under the title bar; the three-bar button always works").changed() { self.s.settings_dirty = true; }
                            });
                            ui.horizontal(|ui| {
                                lab(ui, "Toolbar / ribbon");
                                for (i, n) in ["Off", "Toolbar", "Ribbon"].iter().enumerate() { if ui.selectable_label(self.s.cfg.bar as usize == i, *n).clicked() { self.s.cfg.bar = i as u8; self.s.settings_dirty = true; } }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.animations, "Short slide animation when a folded pane opens as an overlay").changed() { self.s.settings_dirty = true; }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.split_view, "Split view: the tab menu (Split right, Split down, Move to other pane) and Window > Split view (Ctrl+\\) show two source files, or a source and the waveform, side by side").changed() { self.s.settings_dirty = true; }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.animate_logo, "Animate the logo (loops on the Welcome page, runs once on mouse over in the About box; a click opens sajidlab.org); off shows the still logo").changed() { self.s.settings_dirty = true; if !self.s.cfg.animate_logo { self.s.logo_anim.t = None; } }
                            });
                        }
                        Section::Appearance => {
                            lab(ui, "Theme");
                            let cur = self.s.p.id;
                            let all = theme::all_themes();
                            ui.horizontal_wrapped(|ui| {
                                for t in &all {
                                    let pal = theme::palette_by_id(t.id);
                                    let (r, resp) = ui.allocate_exact_size(vec2(150.0, 54.0), Sense::click());
                                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}{}", t.name, if t.dark { "" } else { "  (light)" }));
                                    a11y::selected(&resp, &t.name, cur == t.id);
                                    ui.painter().rect_filled(r, CornerRadius::same(6), pal.panel);
                                    ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(if cur == t.id { 2.0 } else { 1.0 }, if cur == t.id { p.accent } else { p.border }), StrokeKind::Inside);
                                    for (k, c) in [pal.window, pal.panel, pal.editor, pal.accent, pal.text].into_iter().enumerate() {
                                        let sr = Rect::from_min_size(pos2(r.left() + 8.0 + k as f32 * 22.0, r.top() + 8.0), vec2(18.0, 14.0));
                                        ui.painter().rect_filled(sr, CornerRadius::same(3), c);
                                        ui.painter().rect_stroke(sr, CornerRadius::same(3), Stroke::new(1.0, pal.border), StrokeKind::Inside);
                                    }
                                    ui.painter().text(pos2(r.left() + 8.0, r.bottom() - 9.0), Align2::LEFT_CENTER, &t.name, FontId::proportional(12.5), pal.text);
                                    if resp.clicked() { new_theme = Some(t.id.to_string()); }
                                }
                            });
                            ui.label(RichText::new("SIMILERA, the MAVILERA family, and your own colour files in the settings folder (themes\\*.json).").size(12.0).color(p.dim));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                lab(ui, "Interface size");
                                if ui.add(egui::Slider::new(&mut self.s.cfg.ui_scale, 0.8..=1.6).step_by(0.05).fixed_decimals(2)).drag_stopped() { ctx.set_zoom_factor(self.s.cfg.ui_scale); self.s.settings_dirty = true; }
                            });
                        }
                        Section::Editor => {
                            // GS-16: font family, custom file, size, log text, preview and reset (fonts.rs); its messages (FNT-001/002) are posted below
                            let o = fonts::settings_page(ui, &mut self.s.cfg, &p);
                            if o.changed { self.s.settings_dirty = true; }
                            font_out = Some(o);
                        }
                        Section::Waveform => {
                            ui.label(RichText::new("Grid, snap, edge style and image export are set in the controls of the waveform (the ... button: Display for Grid and Style, File for Export image) and are saved with the waveform and in gui.cfg.").color(p.dim));
                        }
                        Section::Tools => {
                            // DEC-103/105: which loader talks to the board; changes no driver (core backend.rs)
                            ui.horizontal(|ui| {
                                lab(ui, "Loader backend");
                                for c in similera_core::backend::Choice::ALL {
                                    let r = ui.selectable_label(self.s.cfg.backend() == c, c.title()).on_hover_text(c.blurb());
                                    a11y::selected(&r, c.title(), self.s.cfg.backend() == c);
                                    if r.clicked() { self.s.cfg.loader_backend = c.as_str().to_string(); self.s.settings_dirty = true; }
                                }
                            });
                            ui.add(egui::Label::new(RichText::new(self.s.cfg.backend().blurb()).size(12.5).color(p.dim)).wrap());
                            if !similera_core::backend::D2XX_UNVERIFIED.is_empty() && self.s.cfg.backend() != similera_core::backend::Choice::Ofl {
                                ui.label(RichText::new(similera_core::backend::D2XX_UNVERIFIED).size(12.5).color(p.warn));
                            }
                            ui.horizontal(|ui| { if ui.small_button("USB driver for the board...").clicked() { self.s.help.show(helpwin::Topic::Usb); } });
                            ui.separator();
                            ui.label(RichText::new("empty field = default inside the tool folder").size(12.0).color(p.dim));
                            ui.horizontal(|ui| {
                                lab(ui, "Tool folder");
                                let shown = if self.s.cfg.bundle.is_empty() { self.s.cfg.bundle_dir().display().to_string() } else { self.s.cfg.bundle.clone() };
                                let mut tmp = shown.clone();
                                let w = (ui.available_width() - 90.0).max(120.0);
                                if ui.add(egui::TextEdit::singleline(&mut tmp).desired_width(w)).changed() { self.s.cfg.bundle = tmp; self.s.settings_dirty = true; }
                                if ui.button("Browse...").clicked() { if let Some(d) = pick_folder("Tool bundle folder", &shown) { self.s.cfg.bundle = d.display().to_string(); self.s.settings_dirty = true; } }
                            });
                            for (i, t) in config::TOOLS.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    lab(ui, t);
                                    let def = self.s.cfg.default_tool(t).display().to_string();
                                    let found = self.s.cfg.tool(t).fs_exists();
                                    let w = (ui.available_width() - 72.0).max(120.0);
                                    if ui.add(egui::TextEdit::singleline(&mut self.s.cfg.tools[i]).desired_width(w).hint_text(def)).changed() { self.s.settings_dirty = true; }
                                    ui.label(RichText::new(if found { "found" } else { "not found" }).color(if found { p.ok } else { p.err }));
                                });
                            }
                        }
                        Section::Flow => {
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.live_check, "Check the design while typing: after a short pause the lint runs on a copy of the open files (nothing is saved) and marks problems in the editor with a wavy underline; the status bar counts them.").changed() { self.s.settings_dirty = true; if self.s.cfg.live_check { self.s.live.touch(Instant::now()); } }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.lab_pc_mode, "Lab PC mode (shared lab PCs): ask at launch who is working (individual or group, student IDs), offer to delete projects left by earlier students, remind on exit to save for later or clear. Off by default.").changed() { self.s.settings_dirty = true; }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.lab_instructor, "Instructor tools in the Lab panel: Edit a copy (writes the built-in Lab 1 into the project to edit). Off by default, so students do not see them.").changed() { self.s.settings_dirty = true; }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.msgs_keep, "Keep the messages of earlier runs. Off (the default): running a step again replaces that step's earlier messages, so the counts show the latest run; Clear in Messages empties the list either way.").changed() { self.s.settings_dirty = true; }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.lint_auto, "Run lint automatically before synthesis (also before Run Implementation and Generate Bitstream when they run synthesis). Lint is advisory: its findings appear in Messages and never block the flow; Check Design (Lint) in the Flow menu always runs it by hand.").changed() { self.s.settings_dirty = true; }
                            });
                            // G-01: a testbench without $finish is stopped after this many seconds (a project's own sim_timeout_s key wins)
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                lab(ui, "Simulation time limit");
                                if ui.add(egui::DragValue::new(&mut self.s.cfg.sim_timeout_s).range(0..=86_400).suffix(" s")).on_hover_text("Run Simulation stops after this many seconds if the testbench has not reached $finish (0 = no limit). This is the default for every project; a project can set its own limit in Settings > Project (key sim_timeout_s in similera.proj).").changed() { self.s.settings_dirty = true; }
                                ui.label(RichText::new(if self.s.cfg.sim_timeout_s == 0 { "no limit" } else { "0 = no limit" }).color(p.dim));
                            });
                            // GS-12: how much each tool prints; the level is recorded in run.json and shown in the Tools view
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                lab(ui, "Verbosity");
                                for l in similera_core::verbosity::LEVELS {
                                    if ui.selectable_label(self.s.cfg.level() == l, l.title()).on_hover_text(l.blurb()).clicked() { self.s.cfg.verbosity = l.as_str().to_string(); self.s.settings_dirty = true; }
                                }
                            });
                            ui.add(egui::Label::new(RichText::new(self.s.cfg.level().blurb()).size(12.5).color(p.dim)).wrap());
                            ui.collapsing("What each level adds to each tool", |ui| {
                                egui::Grid::new("verb_table").num_columns(4).spacing([14.0, 4.0]).show(ui, |ui| {
                                    for h in ["Tool", "Normal", "Verbose", "Debug"] { ui.label(RichText::new(h).size(11.5).color(p.dim)); }
                                    ui.end_row();
                                    for (t, c) in similera_core::verbosity::table() {
                                        ui.label(RichText::new(t).monospace().size(12.0));
                                        for x in c { ui.label(RichText::new(x).monospace().size(12.0).color(p.dim)); }
                                        ui.end_row();
                                    }
                                });
                            });
                            // GS-6v: how a schematic starts; its own toolbar changes level and wires for the session
                            ui.add_space(6.0);
                            ui.horizontal(|ui| { lab(ui, "Schematic"); ui.label(RichText::new("how a schematic starts (its toolbar changes level and wires for the session)").size(12.5).color(p.dim)); });
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Start at level");
                                for (id, name) in [("auto", "Auto"), ("modules", "Modules"), ("clusters", "Clusters"), ("lines", "Lines")] {
                                    if ui.selectable_label(self.s.cfg.schem_detail == id, name).on_hover_text("the level of a new schematic: Modules is one box per file, Clusters one box per always block or case, Lines one box per source line").clicked() { self.s.cfg.schem_detail = id.to_string(); self.s.settings_dirty = true; self.s.apply_schem_cfg(); }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.checkbox(&mut self.s.cfg.schem_wheel_scroll, "The wheel scrolls the schematic (Ctrl+wheel zooms)").changed() { self.s.settings_dirty = true; self.s.apply_schem_cfg(); }
                                if ui.checkbox(&mut self.s.cfg.schem_all_wires, "Draw long wires in full (no stubs with net names)").changed() { self.s.settings_dirty = true; self.s.apply_schem_cfg(); }
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Auto shows clusters up to");
                                if ui.add(egui::DragValue::new(&mut self.s.cfg.schem_cluster_cap).range(10..=300).suffix(" boxes")).on_hover_text("Auto shows the clusters level when it has at most this many boxes, else one box per file (default 60; more boxes are harder to read)").changed() { self.s.settings_dirty = true; self.s.apply_schem_cfg(); }
                            });
                        }
                        Section::NewProject => {
                            // U-4b: what the New Project wizard starts from (the design templates are read once per tool folder)
                            let bdir = self.s.cfg.bundle_dir();
                            let tid = egui::Id::new(("np_tpls", bdir.display().to_string()));
                            let tpls: Vec<(String, String)> = match ui.ctx().data(|d| d.get_temp::<Vec<(String, String)>>(tid)) {
                                Some(v) => v,
                                None => { let v: Vec<(String, String)> = similera_core::templates::all(Some(&bdir), similera_core::templates::user_dir().as_deref()).into_iter().filter(|t| t.test == "elab").map(|t| (t.id, t.name)).collect(); ui.ctx().data_mut(|d| d.insert_temp(tid, v.clone())); v }
                            };
                            let boards: Vec<(String, String)> = similera_core::newproject::boards().into_iter().map(|b| (b.id, format!("{}  ({})", b.name, b.part))).collect();
                            let t = self.s.cfg.sim_timeout_s;
                            if ui_projset::new_defaults_page(ui, &p, &mut self.s.cfg.np, &boards, &tpls, t) { self.s.cfg.save(); }
                        }
                        Section::DevicePacks => {
                            // 9f: a tool for instructors: here instead of in the File menu
                            if ui.button("New Board Pack...").on_hover_text("Build a board pack from an XDC file (instructors)").clicked() { self.s.acts.push(Act::NewBoardPack); }
                            ui.add_space(6.0);
                            // GS-13: the discovered device packs and boards, and Rescan
                            let tl = self.s.tools();
                            ui_packs::settings_page(ui, &mut self.s.packs, &p, &tl);
                        }
                        Section::DeviceData => {
                            // GS-17: the data folder of the bundle; the page imports data packs (no download) and keeps a record of the decisions
                            let d = ui_data::data_dir_of(&self.s.cfg.bundle_dir()); self.s.data.set_data_dir(d);
                            self.s.data.page(ui, ctx, &p);
                        }
                        Section::Advanced => {
                            ui.horizontal_wrapped(|ui| { lab(ui, "Fonts"); ui.label(RichText::new(if self.s.fonts_note.is_empty() { "egui built-in".into() } else { self.s.fonts_note.clone() }).color(p.dim)); });
                            ui.horizontal_wrapped(|ui| { lab(ui, "Settings folder"); ui.label(RichText::new(config::dir().display().to_string()).monospace().color(p.dim)); });
                            if ui.button("Copy the settings folder path").clicked() { crate::export::copy_text(ui.ctx(), config::dir().display().to_string()); }
                        }
                    }
                }); }); });
            });
            ui.separator();
            // button row pinned at the bottom of the window (the content above scrolls)
            ui.horizontal(|ui| {
                ui.label(RichText::new("Changes apply at once and are saved.").size(12.0).color(p.dim));
                ui.add_space((ui.available_width() - 64.0).max(8.0));
                if ui.button("Close").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.s.win_settings = false; }
            });
        });
        if let Some(r) = &win { let h = r.response.rect.height(); ctx.data_mut(|d| d.insert_temp(h_id, h)); if ctx.data(|d| d.get_temp::<f32>(x0_id)).is_none() { let used: f32 = ctx.data(|d| d.get_temp::<f32>(egui::Id::new("settings_body_used"))).unwrap_or(h - 109.0); ctx.data_mut(|d| d.insert_temp(x0_id, (h - used).clamp(60.0, 200.0))); } }
        ctx.data_mut(|d| d.insert_temp(cat_id, sec.index()));
        if let Some(id) = new_theme { self.set_theme(ctx, &id); }
        if let Some(o) = font_out { for (id, text) in o.msgs { let t = self.s.stamp(); self.s.msgs.push(messages::from_code(&id, "font", text, &t)); } if let Some((err, text)) = o.toast { self.s.toast(if err { Sev::Error } else { Sev::Info }, text); } }
        if self.s.settings_dirty { self.s.cfg.save(); self.s.settings_dirty = false; }
        if !self.s.win_settings { open = false; }
        self.s.win_settings = open;
    }
}

// ---- U-4a: Settings in two sections, Project (similera.proj) and Application (gui.cfg) ----
/// A page of Settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Section { Project, General, Appearance, Editor, Waveform, Tools, Flow, NewProject, DevicePacks, DeviceData, Advanced }

impl Section {
    const ALL: [Section; 11] = [Section::Project, Section::General, Section::Appearance, Section::Editor, Section::Waveform, Section::Tools, Section::Flow, Section::NewProject, Section::DevicePacks, Section::DeviceData, Section::Advanced];
    fn index(self) -> usize { Section::ALL.iter().position(|s| *s == self).unwrap_or(1) }
    fn from_index(i: usize) -> Section { *Section::ALL.get(i).unwrap_or(&Section::General) }
    fn is_app(self) -> bool { self != Section::Project }
    fn title(self) -> &'static str {
        match self { Section::Project => "Project", Section::General => "General", Section::Appearance => "Appearance", Section::Editor => "Editor", Section::Waveform => "Waveform", Section::Tools => "Tools and paths", Section::Flow => "Flow", Section::NewProject => "New project", Section::DevicePacks => "Device packs", Section::DeviceData => "Device data", Section::Advanced => "Advanced" }
    }
    /// Where the page's values are saved (shown under its title).
    fn saved_in(self) -> &'static str {
        match self {
            Section::Project => "Saved in this project (similera.proj); the clock in its constraints file.",
            Section::NewProject => "Saved for every new project on this PC (gui.cfg); the limits ticked here are written into each new project's similera.proj.",
            Section::DevicePacks => "Nothing is saved here: the packs ship read-only with the program. A project's pack and board are set in Edit Project.",
            Section::DeviceData => "Saved in the tool bundle's data folder.",
            Section::Advanced => "Nothing is saved here: information only.",
            _ => "Saved for every project on this PC (gui.cfg).",
        }
    }
    /// A page by name (its title, case and spaces ignored, or "packs", "data", "tools"), or by the numbers the inject line `settings_cat=` had
    /// before U-4a (0 General ... 5 Flow, 6 Advanced, 7 Device packs, 8 Device data), which older window-check scripts use.
    fn parse(s: &str) -> Option<Section> {
        let k = s.trim().to_ascii_lowercase().replace([' ', '_', '-'], "");
        if let Ok(n) = k.parse::<usize>() { return [Section::General, Section::Appearance, Section::Editor, Section::Waveform, Section::Tools, Section::Flow, Section::Advanced, Section::DevicePacks, Section::DeviceData].get(n).copied(); }
        Section::ALL.iter().copied().find(|x| x.title().to_ascii_lowercase().replace(' ', "") == k)
            .or(match k.as_str() { "packs" => Some(Section::DevicePacks), "data" => Some(Section::DeviceData), "tools" => Some(Section::Tools), _ => None })
    }
    /// U-4a1: the icon beside the page in the category list (the app's own vector icons).
    fn icon(self) -> Icon {
        match self { Section::Project => Icon::Chip, Section::General => Icon::Gear, Section::Appearance => Icon::Sun, Section::Editor => Icon::Braces, Section::Waveform => Icon::Wave, Section::Tools => Icon::Folder, Section::Flow => Icon::Play, Section::NewProject => Icon::Plus, Section::DevicePacks => Icon::Plug, Section::DeviceData => Icon::Bars, Section::Advanced => Icon::Info }
    }
    const APP: [Section; 10] = [Section::General, Section::Appearance, Section::Editor, Section::Waveform, Section::Tools, Section::Flow, Section::NewProject, Section::DevicePacks, Section::DeviceData, Section::Advanced];
}

/// The page that `Act::Settings(req)` opens: the requested one, or for None (the menu, ribbon and toolbar Settings) the last Application page.
fn settings_target(req: Option<Section>, last: Section) -> Section { req.unwrap_or(if last.is_app() { last } else { Section::General }) }

/// Why the Project page is greyed out: no project file (the program could not open or create a project and works on a placeholder).
/// The title of the file dialog of Add Existing Files in the Sources menu; in a browser the picked files come back under it.
const ADD_FILES_TITLE: &str = "Add files to the project";
/// The bar at the bottom of a phone: the main area and the folded panes, one button each.
const PHONE_BAR_H: f32 = 48.0;
/// Returns what was tapped: `Some(None)` the main area, `Some(Some(i))` pane `i`. `open`: the pane shown now.
fn phone_bar(ui: &mut Ui, p: &Palette, panes: &[Tab], open: Option<usize>) -> Option<Option<usize>> {
    let r = ui.max_rect();
    ui.painter().rect_filled(r, CornerRadius::ZERO, p.panel);
    ui.painter().hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, p.border));
    let w = r.width() / (panes.len() + 1) as f32;
    let mut hit = None;
    for k in 0..=panes.len() {
        let on = open.map_or(k == 0, |o| o + 1 == k);
        let (name, short, ic) = match k { 0 => ("Main area".to_string(), "Main", Icon::Pencil), _ => { let t = &panes[k - 1]; let (s, i) = match t { Tab::Flow => ("Steps", Icon::Play), Tab::Sources => ("Sources", Icon::Doc), Tab::Output => ("Output", Icon::Info), Tab::Properties => ("Properties", Icon::Sliders), Tab::Pins => ("Pins", Icon::Pin), Tab::Hardware => ("Hardware", Icon::Plug), Tab::Lab => ("Lab", Icon::Check), _ => ("Pane", Icon::Block) }; (tab_title(t), s, i) } };
        let b = Rect::from_min_size(pos2(r.left() + k as f32 * w, r.top()), vec2(w, r.height()));
        let resp = ui.interact(b, ui.id().with(("phone_bar", k)), Sense::click());
        a11y::selected(&resp, &name, on);
        let c = if on { p.accent } else { p.dim };
        if on { ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(w, 2.0)), CornerRadius::ZERO, p.accent); }
        icons::paint(ui.painter(), pos2(b.center().x, b.top() + 17.0), 7.0, ic, c);
        ui.painter().with_clip_rect(b.intersect(ui.clip_rect())).text(pos2(b.center().x, b.top() + 37.0), Align2::CENTER_CENTER, short, FontId::proportional(11.0), if on { p.text } else { p.dim });
        if resp.on_hover_text(name).clicked() { hit = Some(if k == 0 { None } else { Some(k - 1) }); }
    }
    hit
}

/// Files dropped on the page of SIMILERA Web arrive like those of the file picker, under this title.
const DROP_TITLE: &str = "Files dropped on the window";

/// Opens Windows Explorer with the file selected.
fn show_in_folder(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // Explorer reads its command line itself: only the path is quoted, and it knows no forward slashes
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display().to_string().replace('/', "\\"))).spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}

fn project_disabled_reason(proj: &Project) -> Option<&'static str> {
    if proj.dir.join("similera.proj").fs_is_file() { None } else { Some("No project is open: open or create one (Home > Open or New); its settings are saved in its similera.proj.") }
}

/// Width of an item of the Settings category list (icon, then the name; "Tools and paths" is the longest).
const SETTINGS_ITEM_W: f32 = 146.0;

/// The category list of Settings: PROJECT (the project's page, named after it) and APPLICATION. `reason`: why the project page is greyed out.
fn settings_cats(ui: &mut Ui, p: &Palette, sec: &mut Section, proj_name: &str, reason: Option<&str>) {
    let head = |ui: &mut Ui, t: &str| { ui.add_space(2.0); ui.label(RichText::new(t).size(10.5).color(p.dim)); };
    let item = |ui: &mut Ui, sec: &mut Section, s: Section, label: &str, tip: &str| {
        let on = *sec == s;
        let enabled = s.is_app() || reason.is_none();
        // U-4a1: the page's icon, then its name left-aligned (one width for every item, so the names line up)
        let r = ui.add_enabled_ui(enabled, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(SETTINGS_ITEM_W, 28.0), Sense::click());
            a11y::name(&resp, label, enabled);
            if on { ui.painter().rect_filled(rect, CornerRadius::same(5), p.accent_soft); } else if resp.hovered() && enabled { ui.painter().rect_filled(rect, CornerRadius::same(5), p.hover); }
            let ink = if !enabled { p.dim.gamma_multiply(0.6) } else if on { p.text } else { p.dim };
            icons::paint(ui.painter(), pos2(rect.left() + 15.0, rect.center().y), 6.5, s.icon(), if enabled && on { p.accent } else { ink });
            ui.painter().text(pos2(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.5), ink);
            resp
        }).inner;
        #[cfg(test)] ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<(String, bool)>>(egui::Id::new("settings_cats")).push((label.to_string(), enabled)));
        let r = r.on_hover_text(tip).on_disabled_hover_text(reason.unwrap_or(""));
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && enabled { *sec = s; }
    };
    head(ui, "PROJECT");
    let short = if proj_name.chars().count() > 13 { format!("{}...", proj_name.chars().take(12).collect::<String>()) } else { proj_name.to_string() };
    item(ui, sec, Section::Project, &short, &format!("Settings of the project {proj_name}, saved in its similera.proj"));
    ui.add_space(8.0);
    head(ui, "APPLICATION");
    for s in Section::APP { item(ui, sec, s, s.title(), "Saved for every project on this PC"); }
}

impl App {
    /// Settings > Project (U-4a end state): the project's structure as read-only lines with Edit Project... (U-5, the wizard changes it), and the
    /// limits of similera.proj (the tuning values).
    fn project_page(&mut self, ui: &mut Ui, p: &Palette) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Edit Project...").on_hover_text("The project's files, top modules, board, part, pack and constraints").clicked() { self.s.acts.push(Act::EditProject); }
            ui.add(egui::Label::new(RichText::new(short_path(&self.s.proj.dir.display().to_string())).color(p.dim)).truncate());
        });
        ui.add_space(6.0);
        let pr = &self.s.proj;
        let xdc = clock_card::xdc_index(pr);
        let of_board = xdc.filter(|i| similera_core::board::is_cst(&pr.docs[*i].name)).and_then(|_| similera_core::board::BoardPack::for_part(&pr.part)).and_then(|b| Some(b.clock.mhz));
        let clock = if let Some(f) = of_board { format!("{f} MHz (the clock of the board)") } else { xdc.and_then(|i| similera_core::clockcfg::single_period(&pr.docs[i].text)).map_or("no single create_clock line".to_string(), |ns| format!("{:.2} MHz ({} ns)", similera_core::clockcfg::mhz_of(ns), similera_core::clockcfg::fmt_num(ns))) };
        let n_out = pr.excluded().len();
        egui::Grid::new("set_proj").num_columns(2).spacing([16.0, 6.0]).min_col_width(120.0).show(ui, |ui| {
            for (k, v) in [
                ("Top module", pr.top.clone()),
                ("Part", pr.part.clone()),
                ("Board", pr.get("board").filter(|b| !b.is_empty()).unwrap_or("none").to_string()),
                ("Device pack", pr.get("pack").filter(|b| !b.is_empty()).unwrap_or("automatic").to_string()),
                ("Constraints", xdc.map_or("none".to_string(), |i| pr.docs[i].name.clone())),
                ("Clock", clock),
                ("Files", format!("{} in the project{}", pr.docs.len(), if n_out > 0 { format!(", {n_out} left out") } else { String::new() })),
            ] { ui.label(RichText::new(k).color(p.dim)); ui.label(RichText::new(v).color(p.text)); ui.end_row(); }
        });
        ui.add(egui::Label::new(RichText::new("Change these in Edit Project.").size(12.0).color(p.dim)).wrap());
        ui.add_space(8.0);
        ui.label(RichText::new("LIMITS").size(11.5).color(p.dim));
        ui_projset::limits_grid(ui, p, &mut self.s.proj, self.s.cfg.sim_timeout_s);
        ui.add_space(8.0);
        ui.label(RichText::new("TIMING").size(11.5).color(p.dim));
        ui_projset::timing_toggle(ui, p, &mut self.s.proj);
        ui.add_space(8.0);
        ui.label(RichText::new("PLACE AND ROUTE").size(11.5).color(p.dim));
        ui_projset::pnr_fast_toggle(ui, p, &mut self.s.proj);
        ui.add_space(8.0);
        ui.label(RichText::new("SIMULATION").size(11.5).color(p.dim));
        ui_projset::wall_toggle(ui, p, &mut self.s.proj);
        ui.add_space(8.0);
        // U-10 (author 2026-12-12): the same project key as Board Simulation's Live options checkbox; both show the project's value
        ui.label(RichText::new("BOARD SIMULATION").size(11.5).color(p.dim));
        let sim = &mut self.s.board.sim;
        if ui.checkbox(&mut sim.pgo, PGO_LABEL).on_hover_text("Saved in the project (board_pgo). The same choice as Board Simulation > Live options.").changed() { sim.pgo_changed = true; }
        ui.add(egui::Label::new(RichText::new(PGO_NOTE).size(12.0).color(p.dim)).wrap());
    }
}

/// U-10: Settings > Project > Board Simulation, the profile-guided build (the text the author asked for, UPDATES U-10)
const PGO_LABEL: &str = "Profile-guided build (Verilator)";
const PGO_NOTE: &str = "Builds the simulation three times: plainly, once to measure where it spends its time, and once using that measurement. The first build takes about 45 s longer; the simulation then runs about 10 to 19 % faster. Results are the same.";

// ---- custom title bar: three-bar menu button, SIMILERA logo, project name, window buttons (the Windows title bar is switched off) ----
#[derive(Clone, Copy, PartialEq)]
enum Glyph { Min, Max, Restore, Full, FullExit, Close, Pin, PinOn }

fn win_button(ui: &mut Ui, p: &Palette, g: Glyph, w: f32, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(w, ui.available_height()), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    a11y::name(&resp, tip, true);
    let close = g == Glyph::Close;
    if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::ZERO, if close { Color32::from_rgb(196, 43, 28) } else { p.hover }); }
    let col = if close && resp.hovered() { Color32::WHITE } else if g == Glyph::PinOn { p.accent } else { p.text };
    let c = r.center(); let st = Stroke::new(1.4, col); let pa = ui.painter();
    match g {
        Glyph::Pin | Glyph::PinOn => {
            // a drawing pin (own artwork): cap, body and needle; filled when the window is kept on top, outline when not
            let on = g == Glyph::PinOn;
            let cap = Rect::from_center_size(pos2(c.x, c.y - 5.5), vec2(10.0, 2.6));
            let body = Rect::from_center_size(pos2(c.x, c.y - 1.2), vec2(6.0, 6.5));
            if on { pa.rect_filled(cap, CornerRadius::same(1), col); pa.rect_filled(body, CornerRadius::same(1), col); } else { pa.rect_stroke(cap, CornerRadius::same(1), st, StrokeKind::Middle); pa.rect_stroke(body, CornerRadius::same(1), st, StrokeKind::Middle); }
            pa.line_segment([pos2(c.x, c.y + 2.0), pos2(c.x, c.y + 7.0)], Stroke::new(1.6, col));
        }
        Glyph::Min => { pa.hline(c.x - 5.5..=c.x + 5.5, c.y + 3.0, st); }
        Glyph::Max => { pa.rect_stroke(Rect::from_center_size(c, vec2(11.0, 10.0)), CornerRadius::ZERO, st, StrokeKind::Middle); }
        Glyph::Restore => {
            pa.rect_stroke(Rect::from_min_size(pos2(c.x - 5.5, c.y - 2.0), vec2(9.0, 8.0)), CornerRadius::ZERO, st, StrokeKind::Middle);
            pa.line_segment([pos2(c.x - 2.5, c.y - 2.0), pos2(c.x - 2.5, c.y - 5.0)], st); pa.line_segment([pos2(c.x - 2.5, c.y - 5.0), pos2(c.x + 5.5, c.y - 5.0)], st);
            pa.line_segment([pos2(c.x + 5.5, c.y - 5.0), pos2(c.x + 5.5, c.y + 3.0)], st); pa.line_segment([pos2(c.x + 5.5, c.y + 3.0), pos2(c.x + 3.5, c.y + 3.0)], st);
        }
        Glyph::Full | Glyph::FullExit => {
            let (a, b, k) = (6.0f32, 5.5f32, 3.5f32);
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let o = pos2(c.x + sx * a, c.y + sy * b);
                let dir = if g == Glyph::Full { 1.0 } else { -1.0 }; // expand: corner brackets open outwards; leave: inwards
                pa.line_segment([o, pos2(o.x - sx * k * dir, o.y)], st); pa.line_segment([o, pos2(o.x, o.y - sy * k * dir)], st);
            }
        }
        Glyph::Close => { pa.line_segment([c - vec2(5.0, 5.0), c + vec2(5.0, 5.0)], st); pa.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st); }
    }
    resp.clicked()
}

// ---- U-2 + U-3a: the ribbon's tabs, groups and commands. One table (`ribbon_groups`) holds every button; `rc_act` gives each command its Act.
// Rule: a command appears at most in its step's tab and in Home (View holds the panels; Reports serves Synthesis and Implementation, Pin
// Assignment Implementation and Board Sim).
/// The ribbon tab of Board Simulation.
const RIBBON_BOARD: usize = 2;
const RIBBON_TABS: [&str; 8] = ["Home", "Simulation", "Board Sim", "RTL Analysis", "Synthesis", "Implementation", "Program and Debug", "View"];

/// A ribbon command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rc {
    New, Open, Save, SaveAll, Welcome, Archive, ExportVivado, Find, Replace, Settings, CheckEnv, Theme,
    Sim, /** the Board Simulation tab (Home) */ BoardSim, NewTb, Vwf, WaveEditor, Results, VcdOpen, VcdSave, VcdPorts, VcdCompare, Mem,
    Lint, Schematic, Fsm, Truth, Cov, Cause, Templates,
    Synth, SimNet, Reports, Impl, Pins, Timing, Device, Bit, Hardware, Messages, Consoles, Stop,
    ResetLayout, Split, About, /** G-05 */ Lab,
    Board(ui_board::BoardCmd),
    /// U-3b: Detect Board and Program Device in the ribbon; a section of Reports; the last-run links of a build step
    Detect, Program, ReportAt(Step), TimingReport, Status(Step), Log(Step), CmdLine(Step), History(Step), Compare(Step), Explain(Step),
}

#[derive(Clone, Copy)]
enum Tint { Ok, Accent, Dim, Warn, Err }
fn tint(p: &Palette, t: Tint) -> Color32 { match t { Tint::Ok => p.ok, Tint::Accent => p.accent, Tint::Dim => p.dim, Tint::Warn => p.warn, Tint::Err => p.err } }

/// A button of the ribbon: big (icon over the label) or small (icon beside the label, three to a column).
#[derive(Clone, Copy)]
struct RItem { cmd: Rc, ic: Icon, tint: Tint, label: &'static str, tip: &'static str, big: bool }
/// A group of the ribbon; `keep`: how long it stays open when the window is narrow (higher folds later).
struct RGroup { title: &'static str, items: Vec<RItem>, keep: u8 }

fn big(cmd: Rc, ic: Icon, tint: Tint, label: &'static str, tip: &'static str) -> RItem { RItem { cmd, ic, tint, label, tip, big: true } }
fn small(cmd: Rc, ic: Icon, tint: Tint, label: &'static str, tip: &'static str) -> RItem { RItem { cmd, ic, tint, label, tip, big: false } }
/// A group; the run groups (Run, and Home's Build) fold last.
fn group(title: &'static str, items: Vec<RItem>) -> RGroup { let keep = if title == "Run" || title == "Build" { 3 } else { 1 }; RGroup { title, items, keep } }

/// U-3b: the "Last run" group of a build step's tab: its status (the label follows the state), its log and command lines in the last run, the
/// run history, the last two runs compared, and Explain this step. Six small buttons, two columns.
fn step_links(s: Step) -> RGroup {
    use Tint::*;
    group("Last run", vec![
        small(Rc::Status(s), Icon::Info, Dim, "Status", "The state of this step: its last run and whether its output is up to date"),
        small(Rc::Log(s), Icon::Doc, Accent, "Log", "Open this step's log of the last run (Consoles > Build Log)"),
        small(Rc::CmdLine(s), Icon::Braces, Accent, "Command Line", "The command lines of the last run (Consoles > Tools)"),
        small(Rc::History(s), Icon::Clock, Accent, "Run History", "Every run of this project, newest first (Consoles > Runs)"),
        small(Rc::Compare(s), Icon::Split, Accent, "Compare Last Two", "Compare the logs of the last two runs of this step, without running anything (Consoles > Runs)"),
        small(Rc::Explain(s), Icon::Info, Accent, "Explain Step", "Explain this step: what it does, which tool, what it reads and writes"),
    ])
}

/// The groups of ribbon tab `tab` (an index into `RIBBON_TABS`).
/// The icon of the command named `name` in the ribbon (the Lab page draws the button a step means).
pub fn command_icon(name: &str) -> Option<Icon> { (0..RIBBON_TABS.len()).flat_map(ribbon_groups).flat_map(|g| g.items).find(|i| i.label.replace('\n', " ") == name).map(|i| i.ic) }

fn ribbon_groups(tab: usize) -> Vec<RGroup> {
    use ui_board::BoardCmd as B;
    use Tint::*;
    match tab {
        0 => vec![
            group("Project", vec![
                big(Rc::New, Icon::New, Accent, "New", "Create a project folder with a starter design (Ctrl+N)"),
                big(Rc::Open, Icon::Folder, Accent, "Open", "Open a project folder (Ctrl+O)"),
                small(Rc::Save, Icon::Save, Dim, "Save", "Save the open file (Ctrl+S)"),
                small(Rc::SaveAll, Icon::Save, Dim, "Save All", "Save every modified file (Ctrl+Shift+S)"),
                small(Rc::Welcome, Icon::Home, Dim, "Welcome", "Show the start page"),
            ]),
            group("Build", vec![
                big(Rc::Sim, Icon::Play, Ok, "Run Simulation", "Compile and run the testbench (F5)"),
                big(Rc::BoardSim, Icon::Board, Ok, "Board Simulation", "Show the project's board on the screen and run the design on it"),
                big(Rc::Synth, Icon::Gate, Accent, "Run Synthesis", "Yosys turns the design into the cells of the project's part (F6)"),
                big(Rc::Impl, Icon::Route, Accent, "Run Implementation", "Place and route; runs synthesis first if needed (F7)"),
                big(Rc::Bit, Icon::Bits, Accent, "Generate Bitstream", "Write the file that is loaded into the FPGA; runs the earlier steps first if needed (F8)"),
                big(Rc::Program, Icon::Plug, Warn, "Program Device", "Load the last built bitstream into the FPGA's SRAM (lost at power-off) after checking the board's part. The result is in the Hardware tab"),
                big(Rc::Stop, Icon::Stop, Err, "Stop", "Stop the running step"),
            ]),
            group("Edit", vec![
                small(Rc::Find, Icon::Search, Accent, "Find", "Find in the open file (Ctrl+F)"),
                small(Rc::Replace, Icon::Search, Accent, "Replace", "Find and replace (Ctrl+H)"),
            ]),
            group("Tools", vec![
                big(Rc::Settings, Icon::Gear, Dim, "Settings", "Application settings (appearance, editor, tools, flow), saved for every project on this PC; the project's own settings are under More > Project Settings in the Flow Navigator"),
                small(Rc::CheckEnv, Icon::Check, Accent, "Check Environment", "Check the tools, the chip databases and the board: what is missing and what to do"),
                small(Rc::Theme, Icon::Moon, Warn, "Theme", "Switch between the dark and the light theme"),
            ]),
            group("Hand in", vec![
                small(Rc::Archive, Icon::Folder, Dim, "Archive", "Archive Project: one .zip of the project for handing in (build output and waveform files left out)"),
                small(Rc::ExportVivado, Icon::Arrow, Dim, "Export for Vivado", "Save all files, then copy the sources, constraints and memory files to a folder with create_project.tcl for Vivado"),
            ]),
        ],
        1 => vec![
            group("Run", vec![
                big(Rc::Sim, Icon::Play, Ok, "Run Simulation", "Compile and run the testbench (F5)"),
                big(Rc::Vwf, Icon::Wave, Accent, "Waveform Simulation", "Drive the design from the drawn input waveform and fill the output traces"),
                small(Rc::NewTb, Icon::Plus, Accent, "New Testbench", "Write tb_<top>.sv for the top module: its ports, the instance, a clock and reset if it has them, and a place for stimulus and checks"),
            ]),
            group("Views", vec![
                big(Rc::WaveEditor, Icon::Wave, Accent, "Waveform", "Show the Waveform tab: draw the inputs of the design"),
                big(Rc::Results, Icon::Bars, Accent, "Simulation Results", "Show the Simulation tab: the waveform of the last Run Simulation"),
                big(Rc::Mem, Icon::Mem, Accent, "Memory", "The words of the design's memories in the last simulation, at the time of the Simulation view's cursor"),
            ]),
            group("VCD files", vec![
                small(Rc::VcdOpen, Icon::Folder, Accent, "Open VCD", "Load a waveform file into the waveform editor"),
                small(Rc::VcdSave, Icon::Save, Accent, "Save VCD", "Write the drawn waveform"),
                small(Rc::VcdPorts, Icon::Plus, Accent, "Ports", "Load the top module's ports as traces"),
                small(Rc::VcdCompare, Icon::Split, Accent, "Compare VCD", "Compare with VCD: compare the waveform editor's traces with a second VCD file"),
            ]),
        ],
        2 => vec![
            group("Run", vec![
                big(Rc::Board(B::Simulate), Icon::Play, Ok, "Simulate", ""),
                big(Rc::Board(B::Live), Icon::Live, Ok, "Live", ""),
                big(Rc::Board(B::Stop), Icon::Stop, Err, "Stop Board Run", ""),
                big(Rc::Board(B::Replay), Icon::Play, Accent, "Replay", ""),
                small(Rc::Board(B::NetlistCmp), Icon::Check, Accent, "Compare with netlist", ""),
            ]),
            group("Engine", vec![
                big(Rc::Board(B::Build), Icon::Gear, Accent, "Build", ""),
                small(Rc::Board(B::Icarus), Icon::Play, Accent, "Icarus", ""),
                small(Rc::Board(B::Celox), Icon::Live, Accent, web::CELOX, ""),
                small(Rc::Board(B::Verilator), Icon::Gear, Accent, "Verilator", ""),
                small(Rc::Board(B::RunSettings), Icon::Clock, Accent, "Run length", ""),
            ]),
            group("Board", vec![
                big(Rc::Board(B::ShowBoard), Icon::Board, Ok, "Show Board", ""),
                big(Rc::Board(B::Breadboard), Icon::Holes, Accent, "Breadboard", ""),
                small(Rc::Board(B::Demo), Icon::Sun, Accent, "Demo", ""),
                small(Rc::Pins, Icon::Pin, Accent, "Pin Assignment", "Assign the ports of the top module to the pins of the board and write the constraints file"),
            ]),
            group("Results", vec![
                big(Rc::Board(B::OpenWave), Icon::Wave, Accent, "Open in Waveform", ""),
                small(Rc::Board(B::Checks), Icon::Check, Ok, "Checks", ""),
            ]),
            group("Inputs", vec![
                small(Rc::Board(B::Keyboard), Icon::Braces, Accent, "Keyboard", ""),
                small(Rc::Board(B::ClearInputs), Icon::Close, Accent, "Clear Inputs", ""),
                small(Rc::Board(B::Force), Icon::Arrow, Accent, "Force", ""),
                small(Rc::Board(B::Serial), Icon::Doc, Accent, "Serial Monitor", ""),
            ]),
        ],
        3 => vec![
            group("Check", vec![big(Rc::Lint, Icon::Check, Ok, "Check Design", "Check Design (Lint): latches, logic loops, multiple drivers, width and case warnings; the findings appear in Messages")]),
            group("Views", vec![
                big(Rc::Schematic, Icon::Schem, Accent, "Schematic", "Show Schematic: block diagram of the RTL design from Yosys; click a box for its source line"),
                big(Rc::Fsm, Icon::Schem, Accent, "State Machines", "The state machines of the design read from its sources: states, transitions and their conditions"),
                big(Rc::Truth, Icon::Table, Accent, "Truth Table", "The truth table of a module without memory, the Karnaugh map of each output and a simplified formula"),
            ]),
            group("Coverage", vec![
                big(Rc::Cov, Icon::Cover, Accent, "Coverage", "Toggle coverage of the last simulation: which bits of the design the testbench never moved"),
                big(Rc::Cause, Icon::Search, Accent, "Cause", "Show the Cause panel (Why this value?): right-click a signal in the Simulation view to ask; it shows the line that gave the signal its value at cursor A and the conditions that led there"),
            ]),
            group("Code", vec![big(Rc::Templates, Icon::Braces, Accent, "Templates", "Language Templates: insert a code template into the open file")]),
        ],
        4 => vec![
            group("Run", vec![big(Rc::Synth, Icon::Gate, Accent, "Run Synthesis", "Synthesize the design for the project's part with Yosys (F6)")]),
            group("Verify", vec![big(Rc::SimNet, Icon::Play, Accent, "Simulate Netlist", "Simulate Mapped Netlist: the testbench on the RTL and on the netlist Yosys makes from it, compared at the clock edges (no delays)")]),
            group("Results", vec![big(Rc::ReportAt(Step::Synth), Icon::Doc, Accent, "Reports", "The cell counts of the last synthesis (Reports > Synthesis)")]),
            step_links(Step::Synth),
        ],
        5 => vec![
            group("Run", vec![big(Rc::Impl, Icon::Route, Accent, "Run Implementation", "Place and route with nextpnr; runs synthesis first if needed (F7)")]),
            group("Constraints", vec![
                big(Rc::Pins, Icon::Pin, Accent, "Pin Assignment", "Assign the ports of the top module to the pins of the board and write the constraints file"),
                big(Rc::Timing, Icon::Clock, Accent, "Timing Constraints", "The clocks of the constraints file with their periods, every timing command and what the open-source flow does with it"),
            ]),
            group("Results", vec![
                big(Rc::Device, Icon::Chip, Accent, "Device View", "Where the implemented design sits on the device: the tiles it uses"),
                big(Rc::ReportAt(Step::Impl), Icon::Doc, Accent, "Reports", "Utilization and I/O banks of the last implementation (Reports > Implementation)"),
                small(Rc::TimingReport, Icon::Clock, Accent, "Timing Report", "The clocks' reached frequency and the critical paths of the last implementation (Reports > Timing)"),
            ]),
            step_links(Step::Impl),
        ],
        6 => vec![
            group("Bitstream", vec![big(Rc::Bit, Icon::Bits, Ok, "Generate Bitstream", "Write the bitstream; runs the earlier steps first if needed (F8)")]),
            group("Hardware", vec![
                big(Rc::Detect, Icon::Search, Accent, "Detect Board", "Scan USB and read the JTAG chain (writes nothing to the board); the answer is in the Hardware tab"),
                big(Rc::Program, Icon::Plug, Warn, "Program Device", "Load the last built bitstream into the FPGA's SRAM (lost at power-off) after checking the board's part; flash is not offered. The result is in the Hardware tab"),
                small(Rc::Hardware, Icon::Plug, Accent, "Hardware", "Open the Hardware tab: the board's state, another bitstream file, the last result"),
            ]),
            group("Output", vec![
                big(Rc::Messages, Icon::Info, Accent, "Messages", "Show the messages of the runs"),
                big(Rc::Consoles, Icon::Doc, Accent, "Consoles", "Show the tools' console output"),
            ]),
            step_links(Step::Bit),
        ],
        _ => vec![
            group("Panels", vec![
                big(Rc::Reports, Icon::Doc, Accent, "Reports", "Show the reports"),
                big(Rc::WaveEditor, Icon::Wave, Accent, "Waveform", "Show the waveform editor"),
                big(Rc::ResetLayout, Icon::Top, Accent, "Reset", "Restore the default panel layout"),
                big(Rc::Split, Icon::Split, Accent, "Split view", "Show two source files, or a source and the waveform, side by side; again to merge (Ctrl+\\)"),
            ]),
            group("Help", vec![
                big(Rc::Welcome, Icon::Home, Accent, "Welcome", "Start page"),
                big(Rc::Lab, Icon::Doc, Accent, "Lab 1", "Lab 1 walkthrough: guided steps from the led4 example to the board (Help menu: also as a page)"),
                big(Rc::About, Icon::Info, Accent, "About", "About SIMILERA"),
            ]),
        ],
    }
}

/// Removes the items tagged with one of `steps` from a list and its parallel tags, and moves the run marks (index of a run's first item)
/// to the same items' new places; true when something was removed (author 2026-12-13: a new run replaces the step's earlier messages).
fn drop_tagged<T>(items: &mut Vec<T>, tags: &mut Vec<Option<Step>>, marks: &mut [(usize, Option<String>)], steps: &[Step]) -> bool {
    let keep: Vec<bool> = (0..items.len()).map(|i| !tags.get(i).copied().flatten().map_or(false, |s| steps.contains(&s))).collect();
    if keep.iter().all(|k| *k) { return false; }
    let kept = keep.iter().filter(|k| **k).count();
    let before: Vec<usize> = keep.iter().scan(0usize, |n, k| { let v = *n; if *k { *n += 1; } Some(v) }).collect();
    for m in marks.iter_mut() { m.0 = before.get(m.0).copied().unwrap_or(kept); }
    let mut it = keep.iter();
    items.retain(|_| *it.next().unwrap_or(&true));
    let mut it = keep.iter();
    tags.retain(|_| *it.next().unwrap_or(&true));
    true
}

#[cfg(test)]
mod msg_replace_tests {
    use super::*;

    #[test]
    fn one_warning_is_not_one_warnings() {
        assert_eq!([count_of(0, "warning"), count_of(1, "warning"), count_of(2, "error")], ["0 warnings", "1 warning", "2 errors"]);
    }

    /// A new run of a step drops that step's earlier messages, keeps the others (other steps, untagged ones), and the run marks still
    /// point at the first kept message of their run.
    #[test]
    fn a_new_run_replaces_the_steps_earlier_messages() {
        let mut items = vec!["open", "sim1", "sim2", "lint", "synth", "sim3"];
        let mut tags = vec![None, Some(Step::Sim), Some(Step::Sim), None, Some(Step::Synth), Some(Step::Sim)];
        let mut marks = vec![(1usize, Some("r1".to_string())), (4, Some("r2".to_string())), (5, Some("r3".to_string()))];
        assert!(drop_tagged(&mut items, &mut tags, &mut marks, &[Step::Sim]));
        assert_eq!(items, vec!["open", "lint", "synth"]);
        assert_eq!(tags, vec![None, None, Some(Step::Synth)]);
        assert_eq!(marks.iter().map(|m| m.0).collect::<Vec<_>>(), vec![1, 2, 3], "r1 starts at lint, r2 at synth, r3 at the end");
        assert!(!drop_tagged(&mut items, &mut tags, &mut marks, &[Step::Impl]), "nothing of Impl: unchanged");
        assert!(drop_tagged(&mut items, &mut tags, &mut marks, &[Step::Synth, Step::Impl, Step::Bit]));
        assert_eq!(items, vec!["open", "lint"]);
    }
}
/// The Act of a ribbon command; `top`: the project's top module (New Testbench).
fn rc_act(c: Rc, top: &str) -> Act {
    match c {
        Rc::New => Act::NewProject, Rc::Open => Act::OpenProjectDlg, Rc::Save => Act::Save, Rc::SaveAll => Act::SaveAll, Rc::Welcome => Act::Welcome,
        Rc::Archive => Act::Archive(false, None), Rc::ExportVivado => Act::ExportVivado(None), Rc::Find => Act::Find(false), Rc::Replace => Act::Find(true),
        Rc::Settings => Act::Settings(None), Rc::CheckEnv => Act::CheckEnv, Rc::Theme => Act::ToggleTheme,
        Rc::Sim => Act::Run(Step::Sim), Rc::NewTb => Act::NewTestbench(top.to_string()), Rc::Vwf => Act::Run(Step::Vwf), Rc::WaveEditor => Act::ShowWave,
        Rc::Results => Act::ShowSim, Rc::BoardSim => Act::Board, Rc::VcdOpen => Act::WaveOpenVcd(false), Rc::VcdSave => Act::WaveSaveVcd(false), Rc::VcdPorts => Act::WavePorts,
        Rc::VcdCompare => Act::WaveCompareVcd(false), Rc::Mem => Act::Mem,
        Rc::Lint => Act::Lint, Rc::Schematic => Act::Schematic, Rc::Fsm => Act::Fsm, Rc::Truth => Act::Truth, Rc::Cov => Act::Cov, Rc::Cause => Act::Cause, Rc::Templates => Act::Templates,
        Rc::Synth => Act::Run(Step::Synth), Rc::SimNet => Act::SimNet(None), Rc::Reports => Act::ShowReports, Rc::Impl => Act::Run(Step::Impl), Rc::Pins => Act::Pins,
        Rc::Timing => Act::Timing, Rc::Device => Act::Device, Rc::Bit => Act::Run(Step::Bit), Rc::Hardware => Act::Hardware,
        Rc::Messages => Act::ShowOutput(OutTab::Messages), Rc::Consoles => Act::ShowOutput(OutTab::Consoles), Rc::Stop => Act::Stop,
        Rc::ResetLayout => Act::ResetLayout, Rc::Split => Act::ToggleSplit, Rc::About => Act::About, Rc::Lab => Act::Lab,
        Rc::Board(b) => Act::BoardCmd(b),
        Rc::Detect => Act::Hw(hardware::Job::Detect), Rc::Program => Act::Hw(hardware::Job::Program),
        Rc::ReportAt(s) => Act::StepReport(match s { Step::Synth => ui_reports::Section::Synthesis, Step::Impl => ui_reports::Section::Implementation, _ => ui_reports::Section::Bitstream }),
        Rc::TimingReport => Act::StepReport(ui_reports::Section::Timing),
        Rc::Status(s) | Rc::Log(s) => Act::StepLog(s), Rc::CmdLine(s) => Act::StepScript(s), Rc::History(_) => Act::RunHistory,
        Rc::Compare(s) => Act::CompareRuns(s), Rc::Explain(s) => Act::ExplainStep(s),
    }
}

/// W7: the commands of the menus that no ribbon tab has: name, menu, explanation.
fn menu_commands() -> Vec<(&'static str, &'static str, &'static str, Act)> {
    vec![
        ("New Schematic", "File", "Draw a module from gates and flip-flops", Act::NewSchematic),
        ("Edit Project", "Project", "Name, sources, board and constraints of this project", Act::EditProject),
        ("Project Settings", "Project", "Limits and settings of this project", Act::Settings(Some(Section::Project))),
        ("New Board Pack", "Settings", "Build a board pack from an XDC file (instructors)", Act::NewBoardPack),
        ("Add Sources", "Project", "A new design file, testbench or constraints file, or existing files", Act::AddSource),
        ("Layout: Write", "Window", modes::Mode::Write.tip(), Act::Mode(modes::Mode::Write)),
        ("Layout: Simulate", "Window", modes::Mode::Simulate.tip(), Act::Mode(modes::Mode::Simulate)),
        ("Layout: Board", "Window", modes::Mode::Board.tip(), Act::Mode(modes::Mode::Board)),
        ("Layout: Build", "Window", modes::Mode::Build.tip(), Act::Mode(modes::Mode::Build)),
        ("Go to Line", "Edit", "Ctrl+G", Act::GoTo),
        ("Find in All Files", "Edit", "Ctrl+Shift+F", Act::FindAll),
        ("Comment or Uncomment", "Edit", "The selected lines, Ctrl+/", Act::EditKey(egui::Key::Slash)),
        ("Truth Table", "Simulation", "Truth table, Karnaugh map and formula of a module", Act::Truth),
        ("Breadboard", "Simulation", "Wire chips, LEDs and buttons on a virtual breadboard", Act::Bread),
        ("Serial Monitor", "Window", "Text to and from the board's serial port", Act::SerialMonitor),
        ("Full Screen", "View", "F11", Act::ToggleFull),
        ("Maximize Pane", "View", "Ctrl+Shift+M", Act::MaxPane(None)),
        ("Lab 1 walkthrough (guided)", "Help", "Steps with buttons and ticks", Act::Lab),
        ("Help Topics", "Help", "Every help text, with a search", Act::Help(helpwin::Topic::Window)),
        ("Keyboard Shortcuts", "Help", "All shortcuts in one list", Act::Help(helpwin::Topic::Keys)),
        (similera_core::livehelp::LIVE_HELP_TITLE, "Help", "How the live board simulation works", Act::Help(helpwin::Topic::Live)),
        (similera_core::livehelp::BREADBOARD_HELP_TITLE, "Help", "Parts, wires and checks of the breadboard", Act::Help(helpwin::Topic::Breadboard)),
        (similera_core::drivers::USB_HELP_TITLE, "Help", "The board is not found, drivers", Act::Help(helpwin::Topic::Usb)),
    ]
}

/// SIMILERA Web (EW-4): the desktop program an action needs, in the browser build only (None on the desktop and for every action that works
/// in a browser). Simulation (Run Simulation, Waveform Simulation, Simulate schematic) is not listed: it comes to the browser through Icarus
/// in a Web Worker (report 78, S-1).
fn web_need(a: &Act) -> Option<web::Need> {
    use ui_board::BoardCmd as B;
    use web::Need as N;
    if !web::WEB { return None; }
    match a {
        Act::Run(s) | Act::RunNoLint(s) => match s { Step::Synth => Some(N::Synth), Step::Impl => Some(N::Impl), Step::Bit => Some(N::Bit), Step::Sim | Step::Vwf => None },
        Act::Lint => Some(N::Lint),
        Act::Schematic => Some(N::Schematic),
        Act::SimNet(_) => Some(N::SimNet),
        Act::Device => Some(N::Device),
        Act::Why(..) => Some(N::Cause),
        Act::Hw(_) => Some(N::Program),
        Act::CheckEnv => Some(N::CheckEnv),
        // Simulate and Live run in the simulation Worker (Icarus) since the board simulation came to the browser; only Build needs Verilator
        // (ew9: the ribbon's Simulate and Live answered WEB-001 although the pane's run them)
        Act::BoardCmd(B::Build) => Some(N::BoardSim),
        _ => None,
    }
}

/// Where the shell shows a Board Simulation command of the ribbon before carrying it out: the pane; None for the Serial Monitor (its own tab,
/// through Act::SerialMonitor).
fn board_cmd_shows(c: ui_board::BoardCmd) -> Option<Tab> { if c == ui_board::BoardCmd::Serial { None } else { Some(Tab::Board) } }

/// The state of a button this frame: enabled, on (a toggle), and the label, tip and icon when they differ from the table.
/// `web_off` (SIMILERA Web): drawn greyed out, but a click still reaches the shell, which answers with WEB-001.
struct RcState { enabled: bool, on: bool, label: Option<String>, tip: Option<String>, ic: Option<Icon>, col: Option<Color32>, web_off: bool }

/// Which groups collapse to a drop-down (U-2 width rule): the least kept first (`keep`), the rightmost of equals first, until the rest fits
/// in `avail`; then the folded ones that fit again open, the last folded first.
fn collapse_plan(full: &[f32], folded: &[f32], keep: &[u8], avail: f32) -> Vec<bool> {
    let mut order: Vec<usize> = (0..full.len()).collect();
    order.sort_by_key(|&i| (keep[i], std::cmp::Reverse(i)));
    let mut total: f32 = full.iter().sum();
    let mut out = vec![false; full.len()];
    let mut done = vec![];
    for &i in &order {
        if total <= avail { break; }
        total -= full[i] - folded[i];
        out[i] = true;
        done.push(i);
    }
    for &i in done.iter().rev() { if total + full[i] - folded[i] <= avail { total += full[i] - folded[i]; out[i] = false; } }
    out
}

const BIG_FONT: f32 = 12.0;
const SMALL_FONT: f32 = 12.5;
fn big_w(ui: &Ui, label: &str) -> f32 {
    let w = |t: &str| ui.painter().layout_no_wrap(t.into(), FontId::proportional(BIG_FONT), Color32::WHITE).size().x;
    let (a, b) = two_lines(label);
    (w(a).max(w(b)) + 14.0).max(58.0)
}
/// The label of a big button on one or two lines: a name of more than ten letters is divided at the space nearest its middle.
fn two_lines(label: &str) -> (&str, &str) {
    if label.len() <= 10 { return (label, ""); }
    match label.match_indices(' ').min_by_key(|(i, _)| i.max(&(label.len() - 1 - i)).to_owned()) { Some((i, _)) => (&label[..i], &label[i + 1..]), None => (label, "") }
}
fn small_w(ui: &Ui, label: &str) -> f32 { (ui.painter().layout_no_wrap(label.into(), FontId::proportional(SMALL_FONT), Color32::WHITE).size().x + 34.0).max(110.0) }

/// The end of the column of small buttons that starts at `i`: up to three that follow each other in the table.
fn column_end(items: &[RItem], i: usize) -> usize { let mut j = i; while j < items.len() && !items[j].big && j - i < 3 { j += 1; } j }

/// A big ribbon button (icon over the label); `on`: a toggle that is on; `drop`: the button of a collapsed group (a chevron after the label).
fn ribbon_big(ui: &mut Ui, p: &Palette, ic: Icon, icol: Color32, label: &str, enabled: bool, on: bool, drop: bool, tip: &str) -> egui::Response {
    let w = big_w(ui, label) + if drop { 10.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 62.0), Sense::click());
    if !drop { guide::anchor(ui.ctx(), || format!("rib:{label}"), r); }
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    a11y::name(&resp, label, enabled);
    if on { ui.painter().rect_filled(r, CornerRadius::same(6), p.accent_soft); } else if resp.hovered() && enabled { ui.painter().rect_filled(r, CornerRadius::same(6), p.hover); }
    icons::paint(ui.painter(), pos2(r.center().x, r.top() + 17.0), 10.5, ic, if enabled { icol } else { p.dim });
    let col = if enabled { p.text } else { p.dim };
    let (a, b) = two_lines(label);
    let lx = if drop { r.center().x - 5.0 } else { r.center().x };
    let line = |t: &str, y: f32| ui.painter().text(pos2(lx, r.top() + y), Align2::CENTER_CENTER, t, FontId::proportional(BIG_FONT), col);
    let mut g = line(a, 39.0);
    if !b.is_empty() { g = line(b, 53.0); }
    if drop { icons::paint(ui.painter(), pos2(g.right() + 6.0, g.center().y), 3.5, Icon::ChevDown, col); }
    resp.on_hover_text(tip)
}

/// How a small button shows its state: a plain command, a checkbox (an option on or off) or a radio dot (one of a choice).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mark { None, Check, Radio }
fn mark_of(c: Rc) -> Mark {
    use ui_board::BoardCmd as B;
    match c { Rc::Board(B::NetlistCmp | B::Keyboard | B::Force | B::Demo | B::RunSettings) => Mark::Check, Rc::Board(B::Icarus | B::Celox | B::Verilator) => Mark::Radio, _ => Mark::None }
}

/// A small ribbon button (icon beside the label), three to a column; `on`: its option is on (`mark` a checkbox or a radio dot), or for a
/// plain command a highlight.
fn ribbon_small(ui: &mut Ui, p: &Palette, ic: Icon, icol: Color32, label: &str, enabled: bool, on: bool, mark: Mark, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(small_w(ui, label), 20.0), Sense::click());
    guide::anchor(ui.ctx(), || format!("rib:{label}"), r);
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    if mark == Mark::None { a11y::name(&resp, label, enabled); } else { a11y::selected(&resp, label, on); }
    if on && mark == Mark::None { ui.painter().rect_filled(r, CornerRadius::same(4), p.accent_soft); } else if resp.hovered() && enabled { ui.painter().rect_filled(r, CornerRadius::same(4), p.hover); }
    let c = pos2(r.left() + 13.0, r.center().y);
    let edge = if enabled { p.text } else { p.dim };
    match mark {
        Mark::None => icons::paint(ui.painter(), c, 6.0, ic, if enabled { icol } else { p.dim }),
        Mark::Check => {
            let b = Rect::from_center_size(c, vec2(11.0, 11.0));
            if on { ui.painter().rect_filled(b, CornerRadius::same(2), if enabled { p.accent } else { p.dim }); icons::paint(ui.painter(), c, 4.0, Icon::Check, Color32::WHITE); }
            else { ui.painter().rect_stroke(b, CornerRadius::same(2), Stroke::new(1.2, edge), StrokeKind::Inside); }
        }
        Mark::Radio => {
            ui.painter().circle_stroke(c, 5.5, Stroke::new(1.2, edge));
            if on { ui.painter().circle_filled(c, 3.0, if enabled { p.accent } else { p.dim }); }
        }
    }
    ui.painter().text(pos2(r.left() + 27.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(SMALL_FONT), if enabled { p.text } else { p.dim });
    resp.on_hover_text(tip)
}
fn ribbon_group(ui: &mut Ui, p: &Palette, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        ui.allocate_ui_with_layout(vec2(0.0, 64.0), egui::Layout::left_to_right(egui::Align::TOP), |ui| body(ui));
        ui.label(RichText::new(title).size(10.5).color(p.dim));
    });
    let (r, _) = ui.allocate_exact_size(vec2(9.0, 78.0), Sense::hover());
    ui.painter().vline(r.center().x, r.shrink2(vec2(0.0, 2.0)).y_range(), Stroke::new(1.0, p.border));
}

impl App {
    fn top_bar(&mut self, ui: &mut Ui) {
        let p = self.s.p;
        let ctx = ui.ctx().clone();
        let maximized = win_is_zoomed(self.hwnd).unwrap_or_else(|| ctx.input(|i| i.viewport().maximized.unwrap_or(false)));
        let hwnd = self.hwnd;
        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        let (rect, bar) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click_and_drag());
        a11y::name(&bar, "Title bar: drag to move the window, double-click to maximize", true);
        // SIMILERA Web: a page has no window to move or maximize, and no window buttons (the browser has its own)
        if bar.drag_started_by(egui::PointerButton::Primary) && !fullscreen && !web::WEB { vcmd(&ctx, egui::ViewportCommand::StartDrag); }
        if bar.double_clicked() && !fullscreen && !web::WEB { toggle_max(&ctx, hwnd, maximized); }
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add_space(4.0);
            // three-bar menu button with all menus as sub-menus
            let (hr, hresp) = ui.allocate_exact_size(vec2(42.0, 32.0), Sense::click());
            let hresp = hresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Menu");
            a11y::name(&hresp, "Main menu", true);
            if hresp.hovered() { ui.painter().rect_filled(hr, CornerRadius::same(6), p.hover); }
            let c = hr.center(); let st = Stroke::new(1.8, p.text);
            for dy in [-5.0f32, 0.0, 5.0] { ui.painter().line_segment([pos2(c.x - 8.0, c.y + dy), pos2(c.x + 8.0, c.y + dy)], st); }
            let busy = self.s.busy(); let tx = p.text;
            egui::Popup::menu(&hresp).show(|ui| { ui.set_min_width(190.0); self.menu_items_in(ui, busy, tx); });
            ui.add_space(10.0);
            if let Some(l) = &self.s.logo {
                let h = 21.0; let w = h * l[0].size()[0] as f32 / l[0].size()[1] as f32;
                let (lr, lresp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                a11y::name(&lresp, &format!("About {}", similera_core::PRODUCT), true);
                logo::paint_wordmark(ui.painter(), [&l[0], &l[1]], lr, &p.logo);
                if lresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("About {}", similera_core::PRODUCT)).clicked() { self.s.acts.push(Act::About); }
            } else { ui.label(RichText::new("SIMILERA").strong().size(17.0).color(p.text)); }
            // the program's version beside the logo (author 2026-12-14), read from the crate so it cannot drift from the build
            // on a phone there is only room for the switch; About shows the version
            if ui.available_width() > 280.0 {
                ui.add_space(8.0);
                ui.label(RichText::new(version_label()).size(12.0).color(p.dim)).on_hover_text(format!("{} {}", similera_core::PRODUCT, similera_core::VERSION));
            }
            // the switch and the window buttons are at the right; the project's name gets the rest
            let buttons = if web::WEB { 6.0 } else { 220.0 };
            let words = ui.available_width() - buttons >= 330.0;
            let left = ui.available_width() - buttons - if words { 290.0 } else { 150.0 };
            if left > 90.0 {
                ui.add_space(16.0);
                let (g, _) = one_line(ui, &format!("{}  \u{2013}  {}", self.s.proj.name, self.s.proj.part), 13.0, p.dim, left - 32.0);
                ui.label(g);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
              if web::WEB { ui.add_space(6.0); } else {
                if win_button(ui, &p, Glyph::Close, 48.0, "Close") { vcmd(&ctx, egui::ViewportCommand::Close); }
                if win_button(ui, &p, if fullscreen { Glyph::FullExit } else { Glyph::Full }, 44.0, if fullscreen { "Leave full screen (F11)" } else { "Full screen (F11)" }) { self.s.acts.push(Act::ToggleFull); }
                let pinned = self.s.cfg.pin_top;
                if win_button(ui, &p, if pinned { Glyph::PinOn } else { Glyph::Pin }, 40.0, if pinned && (maximized || fullscreen) { "Keep window on top: on (paused while the window is maximized or full screen)" } else if pinned { "Keep window on top: on" } else { "Keep window on top: off" }) { self.s.acts.push(Act::TogglePin); }
                if win_button(ui, &p, if maximized { Glyph::Restore } else { Glyph::Max }, 44.0, if maximized { "Restore" } else { "Maximize" }) { if fullscreen { self.s.acts.push(Act::ToggleFull); } else { toggle_max(&ctx, hwnd, maximized); } }
                if win_button(ui, &p, Glyph::Min, 44.0, "Minimize") { vcmd(&ctx, egui::ViewportCommand::Minimized(true)); }
                ui.add_space(12.0);
              }
              self.mode_switch(ui, words);
            });
        });
    }

    /// 9c: the switch Write | Simulate | Board | Build of the title bar; without room for the words it shows icons. Drawn from the right.
    fn mode_switch(&mut self, ui: &mut Ui, words: bool) {
        let p = self.s.p;
        let open = !self.s.proj.docs.is_empty();
        let mut all: Option<Rect> = None;
        for m in modes::Mode::ALL.into_iter().rev() {
            let on = self.s.mode == m && open;
            let g = ui.painter().layout_no_wrap(m.name().into(), FontId::proportional(13.0), if on { p.text } else { p.dim });
            let (r, resp) = ui.allocate_exact_size(vec2(if words { g.size().x + 26.0 } else { 34.0 }, 26.0), if open { Sense::click() } else { Sense::hover() });
            guide::anchor(ui.ctx(), || format!("mode:{}", m.name()), r);
            a11y::selected(&resp, &format!("{} layout", m.name()), on);
            if on { ui.painter().rect_filled(r, CornerRadius::same(5), p.accent_soft); } else if resp.hovered() && open { ui.painter().rect_filled(r, CornerRadius::same(5), p.hover); }
            if words { ui.painter().galley(r.center() - g.size() * 0.5, g, p.dim); } else { icons::paint(ui.painter(), r.center(), 7.0, m.icon(), if on { p.accent } else { p.dim }); }
            if resp.on_hover_text(if open { m.tip() } else { "Open a project first" }).clicked() { self.s.acts.push(Act::Mode(m)); }
            all = Some(all.map_or(r, |a| a.union(r)));
        }
        if let Some(r) = all { ui.painter().rect_stroke(r.expand(2.0), CornerRadius::same(6), Stroke::new(1.0, p.border), StrokeKind::Outside); }
    }

    /// 9c: the panes arranged for `m`; every open tab stays open.
    fn set_mode(&mut self, ctx: &egui::Context, m: modes::Mode) {
        self.restore_panes();
        let bench = self.s.proj.sim_top_used().and_then(|t| self.s.proj.docs.iter().position(|d| d.kind == Kind::Sim && project::module_names(&d.text).contains(&t)));
        let bench = bench.or_else(|| self.s.proj.docs.iter().position(|d| d.kind == Kind::Sim));
        let n = self.s.proj.docs.len();
        let doc = Some(self.s.active_doc).filter(|i| *i < n).or((n > 0).then_some(0));
        if m == modes::Mode::Board { self.s.board.opened(); self.s.board_seen = true; }
        let uart = m == modes::Mode::Board && !self.s.serial_closed && self.s.board.map_of(&self.s.proj).is_some_and(|x| similera_core::boardsim::parts::has(&x, "uart"));
        let (d, k) = modes::arrange(&self.dock, &self.docks, m, modes::Need { doc, bench, width: ctx.content_rect().width(), right_open: uart });
        self.dock = d; self.docks = k; self.overlay = None; self.dock_dirty = 2; self.s.mode = m;
        self.fold_for_phone();
        // what the user works in now: the document of the chosen pane
        self.s.last_central = Some(match m { modes::Mode::Board => Tab::Board, modes::Mode::Simulate => Tab::SimView, _ => doc.map_or(Tab::Welcome, Tab::Editor) });
    }

    /// The layout a project opens with.
    fn default_layout(&mut self) {
        (self.dock, self.docks) = fresh_layout();
        self.overlay = None; self.s.mode = modes::Mode::Write;
        self.fold_for_phone();
    }

    /// SIMILERA Web on a narrow page (a phone): one pane at a time. The panes around the main area are folded; the bar at the bottom shows one
    /// of them in the place of the main area.
    fn fold_for_phone(&mut self) {
        self.phone_folded.clear();
        if !self.s.one_pane { return; }
        for side in docks::Side::ALL { if !self.docks.slot(side).collapsed { self.collapse_dock(side); self.phone_folded.push(side); } }
    }

    /// The page became narrow or wide (a phone turned round): the panes are folded, or those folded for it come back.
    fn phone_changed(&mut self) {
        self.overlay = None;
        if self.s.one_pane { self.fold_for_phone(); } else { for side in std::mem::take(&mut self.phone_folded) { if self.docks.slot(side).collapsed { self.expand_dock(side); } } }
    }

    /// The state of ribbon button `it` this frame; `bc`: the Board Simulation commands (`ui_board::board_commands`), only for the Board Sim tab.
    /// W7: the command search (Ctrl+Shift+P): type a few letters, Enter runs the marked command. A command that is off now is shown dim.
    fn command_search(&mut self, ctx: &egui::Context) {
        if !self.s.cmds.open { return; }
        let p = self.s.p;
        let bc = { let m = self.s.board.map_of(&self.s.proj); ui_board::board_commands(&self.s.board, &self.s.proj, m.as_ref()) };
        let top = self.s.proj.top.clone();
        let mut seen: Vec<Rc> = vec![];
        let mut all: Vec<cmdsearch::Entry> = vec![]; let mut on: Vec<bool> = vec![]; let mut acts: Vec<Option<Act>> = vec![];
        for (t, tab) in RIBBON_TABS.iter().enumerate() {
            for it in ribbon_groups(t).into_iter().flat_map(|g| g.items) {
                if seen.contains(&it.cmd) { continue; }
                seen.push(it.cmd);
                let st = self.rc_state(&it, &bc);
                all.push(cmdsearch::Entry { name: it.label.replace('\n', " "), place: tab.to_string(), tip: st.tip.clone().unwrap_or_else(|| it.tip.to_string()) });
                on.push(st.enabled || st.web_off); acts.push(Some(rc_act(it.cmd, &top)));
            }
        }
        for (n, place, tip, a) in menu_commands() { all.push(cmdsearch::Entry { name: n.into(), place: place.into(), tip: tip.into() }); on.push(true); acts.push(Some(a)); }
        let none = egui::Modifiers::NONE;
        let (up, down, enter, esc) = ctx.input_mut(|x| (x.consume_key(none, egui::Key::ArrowUp), x.consume_key(none, egui::Key::ArrowDown), x.consume_key(none, egui::Key::Enter), x.key_pressed(egui::Key::Escape)));
        let mut run = None;
        let w = (ctx.content_rect().width() - 40.0).min(520.0);
        let r = egui::Area::new(egui::Id::new("cmd_search")).order(egui::Order::Foreground).anchor(Align2::CENTER_TOP, vec2(0.0, 90.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(10.0).show(ui, |ui| {
                ui.set_width(w);
                let r = ui.add(egui::TextEdit::singleline(&mut self.s.cmds.text).id(egui::Id::new("cmd_text")).desired_width(f32::INFINITY).font(FontId::proportional(16.0)).hint_text("Find a command: type a few letters"));
                if self.s.cmds.focus { r.request_focus(); self.s.cmds.focus = false; }
                if r.changed() { self.s.cmds.sel = 0; }
                ui.add_space(4.0);
                let hits = cmdsearch::find(&all, &self.s.cmds.text);
                let n = hits.len().max(1);
                if down { self.s.cmds.sel = (self.s.cmds.sel + 1) % n; }
                if up { self.s.cmds.sel = (self.s.cmds.sel + n - 1) % n; }
                self.s.cmds.sel = self.s.cmds.sel.min(n - 1);
                if hits.is_empty() { ui.label(RichText::new("No command fits").color(p.dim)); }
                egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (k, &i) in hits.iter().enumerate() {
                        let e = &all[i];
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
                        a11y::name(&resp, &e.name, on[i]);
                        if k == self.s.cmds.sel { ui.painter().rect_filled(r, CornerRadius::same(4), p.accent_soft); if up || down { ui.scroll_to_rect(r, None); } }
                        else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(4), p.hover); }
                        ui.painter().text(pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, &e.name, FontId::proportional(14.0), if on[i] { p.text } else { p.dim });
                        ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, &e.place, FontId::proportional(12.0), p.dim);
                        let resp = resp.on_hover_text(&e.tip);
                        if resp.clicked() || (enter && k == self.s.cmds.sel) { run = Some(i); }
                    }
                });
            });
        }).response.rect;
        let outside = ctx.input(|x| x.pointer.any_pressed() && x.pointer.interact_pos().map_or(false, |q| !r.contains(q)));
        if esc || outside { self.s.cmds.open = false; }
        if let Some(i) = run {
            if on[i] { self.s.cmds.open = false; if let Some(a) = acts[i].take() { self.s.acts.push(a); } }
            else { let t = format!("{} cannot be used now", all[i].name); self.s.toast(Sev::Info, t); }
        }
    }

    fn rc_state(&self, it: &RItem, bc: &[ui_board::CmdState]) -> RcState {
        let busy = self.s.busy();
        let p = &self.s.p;
        let mut st = RcState { enabled: true, on: false, label: None, tip: None, ic: None, col: None, web_off: false };
        match it.cmd {
            Rc::Sim | Rc::Vwf | Rc::Synth | Rc::Impl | Rc::Bit | Rc::Lint | Rc::Schematic | Rc::SimNet => { st.enabled = !busy; if busy { st.tip = Some(format!("{}\n\nA step is running: wait for it or Stop it.", it.tip)); } }
            Rc::Stop => { st.enabled = busy; if !busy { st.tip = Some("Nothing is running.".into()); } }
            Rc::NewTb => { st.enabled = !self.s.proj.top.is_empty(); if !st.enabled { st.tip = Some("The project has no top module: set one in Sources first.".into()); } }
            Rc::Theme => { st.label = Some(if p.dark { "Light theme" } else { "Dark theme" }.into()); st.ic = Some(if p.dark { Icon::Sun } else { Icon::Moon }); }
            Rc::Split => {
                st.enabled = self.s.cfg.split_view;
                if self.s.central_n >= 2 { st.label = Some("Merge".into()); }
                if !st.enabled { st.tip = Some("Split view is switched off in Settings.".into()); }
            }
            Rc::Device => { if let Some(w) = no_device_view(&self.s.proj.part) { st.enabled = false; st.tip = Some(format!("{}\n\n{w}", it.tip)); } }
            Rc::Detect | Rc::Program => {
                let job = if it.cmd == Rc::Detect { hardware::Job::Detect } else { hardware::Job::Program };
                if let Err(e) = self.s.hw.can(job, &self.s.tools(), &self.s.proj.dir, &self.s.proj.top, &self.s.proj.part) { st.enabled = false; st.tip = Some(format!("{}\n\n{e}", it.tip)); }
            }
            Rc::Status(s) => match self.s.step_stat(s) {
                Some(x) => {
                    let lab = x.label();
                    let (ic, col) = match lab { "Up to date" => (Icon::Check, p.ok), "Last run failed" => (Icon::Error, p.err), "Out of date" => (Icon::Warn, p.warn), _ => (Icon::Info, p.dim) };
                    st.label = Some(lab.into()); st.ic = Some(ic); st.col = Some(col);
                    st.tip = Some(format!("{}{}", x.line(), if x.last.is_some() { "\n\nClick: this step's log of the last run." } else { "" }));
                    st.enabled = x.last.is_some();
                }
                None => st.enabled = false,
            },
            Rc::Log(s) | Rc::CmdLine(s) => { if self.s.step_stat(s).map_or(true, |x| x.last.is_none()) { st.enabled = false; st.tip = Some(format!("No {} run in this project yet.", stepstat::name_of(s))); } }
            Rc::Compare(s) => { if self.s.step_stat(s).map_or(true, |x| x.prev.is_none()) { st.enabled = false; st.tip = Some(format!("{}\n\nFewer than two {} runs in this project.", it.tip, stepstat::name_of(s))); } }
            Rc::Board(b) => {
                let c = ui_board::cmd_of(bc, b);
                st.enabled = c.enabled; st.on = c.on; st.tip = Some(c.tip);
                if b == ui_board::BoardCmd::Replay && c.on { st.label = Some("Pause".into()); st.ic = Some(Icon::Pause); }
                if b == ui_board::BoardCmd::Checks {
                    let (ic, col) = if c.label.contains("error") { (Icon::Error, p.err) } else if c.label.contains("warning") { (Icon::Warn, p.warn) } else { (Icon::Check, p.ok) };
                    st.label = Some(c.label); st.ic = Some(ic); st.col = Some(col);
                }
            }
            _ => {}
        }
        // SIMILERA Web: a command that needs a desktop program is greyed out with the explanation; a click gives WEB-001
        if let Some(n) = web_need(&rc_act(it.cmd, "")) {
            let own = st.tip.take().unwrap_or_else(|| it.tip.to_string());
            st.enabled = false; st.web_off = true; st.tip = Some(web::tip(&own, n));
        }
        st
    }

    fn ribbon(&mut self, ui: &mut Ui) {
        let p = self.s.p;
        let collapsed = self.s.cfg.ribbon_collapsed;
        let mut toggle = false;
        let strip = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            // U-2: the tab strip scrolls when the window is too narrow for the eight tabs (the wheel or the floating bar)
            let w = (ui.available_width() - 34.0).max(80.0);
            ui.allocate_ui_with_layout(vec2(w, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.style_mut().always_scroll_the_only_direction = true;
                egui::ScrollArea::horizontal().id_salt("ribbon_tabs").auto_shrink([false, true]).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (i, n) in RIBBON_TABS.iter().enumerate() {
                            let on = self.s.ribbon_tab == i && (!collapsed || self.s.ribbon_overlay);
                            let g = ui.painter().layout_no_wrap(n.to_string(), FontId::proportional(13.5), p.text);
                            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 26.0), Sense::click());
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            guide::anchor(ui.ctx(), || format!("ribtab:{n}"), r);
                            a11y::selected(&resp, &n.to_string(), on);
                            if on { ui.painter().rect_filled(r, CornerRadius::same(5), p.accent_soft); } else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(5), p.hover); }
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, n, FontId::proportional(13.5), if on { p.text } else { p.dim });
                            if on { ui.painter().hline(r.x_range().shrink(6.0), r.bottom() - 1.0, Stroke::new(2.0, p.accent)); }
                            let resp = resp.on_hover_text(if collapsed { "Click to show the ribbon, double-click to keep it open (Ctrl+F1)" } else { "Double-click to collapse the ribbon (Ctrl+F1)" });
                            if resp.clicked() || resp.double_clicked() { resp.scroll_to_me(None); }
                            if resp.double_clicked() { self.s.ribbon_tab = i; toggle = true; }
                            else if resp.clicked() {
                                if collapsed && self.s.ribbon_overlay && self.s.ribbon_tab == i { self.s.ribbon_overlay = false; }
                                else { self.s.ribbon_tab = i; if collapsed { self.s.ribbon_overlay = true; } }
                            }
                        }
                    });
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (r, resp) = ui.allocate_exact_size(vec2(28.0, 24.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if collapsed { "Pin the ribbon open (Ctrl+F1)" } else { "Collapse the ribbon (Ctrl+F1)" });
                a11y::name(&resp, if collapsed { "Pin the ribbon open" } else { "Collapse the ribbon" }, true);
                if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(5), p.hover); }
                let c = r.center(); let st = Stroke::new(1.6, p.dim); let k = 5.0; let s = if collapsed { 1.0 } else { -1.0 };
                ui.painter().line_segment([pos2(c.x - k, c.y - s * 2.5), pos2(c.x, c.y + s * 2.5)], st);
                ui.painter().line_segment([pos2(c.x, c.y + s * 2.5), pos2(c.x + k, c.y - s * 2.5)], st);
                if resp.clicked() { toggle = true; }
            });
        });
        self.s.ribbon_strip = strip.response.rect;
        if toggle { self.s.acts.push(Act::ToggleRibbon); }
        if !collapsed { ui.add_space(2.0); let w = ui.available_width(); self.ribbon_body(ui, w); }
    }

    /// Collapsed ribbon: the body of the chosen tab floats under the tab strip until the user clicks elsewhere or picks a command.
    fn ribbon_overlay(&mut self, ctx: &egui::Context) {
        if self.s.cfg.bar != 2 || !self.s.cfg.ribbon_collapsed || !self.s.ribbon_overlay { return; }
        let p = self.s.p;
        let strip = self.s.ribbon_strip;
        let n0 = self.s.acts.len();
        let avail = (ctx.content_rect().right() - strip.left() - 24.0).max(200.0);
        let area = egui::Area::new(egui::Id::new("ribbon_overlay")).order(egui::Order::Foreground).fixed_pos(pos2(strip.left() - 8.0, strip.bottom() + 3.0)).show(ctx, |ui| {
            egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.set_min_width((strip.width()).max(300.0).min(avail));
                ui.set_max_width(avail);
                self.ribbon_body(ui, avail);
            });
        });
        let rect = area.response.rect;
        let (pressed, pos) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos()));
        // a drop-down of a collapsed group is its own layer: a click in it is not "outside"
        let in_popup = pos.map_or(false, |q| ctx.layer_id_at(q).map_or(false, |l| l.order == egui::Order::Foreground && l.id != egui::Id::new("ribbon_overlay")));
        let outside = pos.map_or(false, |q| !rect.contains(q) && !strip.contains(q)) && !in_popup;
        if (pressed && outside) || self.s.acts.len() > n0 { self.s.ribbon_overlay = false; }
    }

    /// The groups of the chosen ribbon tab. `avail`: the width they may use; groups that do not fit collapse to one drop-down each, the
    /// rightmost first (U-2), and if even that is too wide the body scrolls.
    fn ribbon_body(&mut self, ui: &mut Ui, avail: f32) {
        const SP: f32 = 2.0;
        let p = self.s.p;
        let tab = self.s.ribbon_tab.min(RIBBON_TABS.len() - 1);
        let groups = ribbon_groups(tab);
        let bc = if tab == RIBBON_BOARD { let m = self.s.board.map_of(&self.s.proj); ui_board::board_commands(&self.s.board, &self.s.proj, m.as_ref()) } else { vec![] };
        let states: Vec<Vec<RcState>> = groups.iter().map(|g| g.items.iter().map(|it| self.rc_state(it, &bc)).collect()).collect();
        fn label_of(it: &RItem, st: &RcState) -> String { st.label.clone().unwrap_or_else(|| it.label.to_string()) }
        let mut full = vec![]; let mut folded = vec![];
        for (g, sts) in groups.iter().zip(&states) {
            let mut w = 0.0; let mut i = 0;
            while i < g.items.len() {
                if g.items[i].big { w += big_w(ui, &label_of(&g.items[i], &sts[i])) + SP; i += 1; }
                else { let j = column_end(&g.items, i); w += (i..j).map(|k| small_w(ui, &label_of(&g.items[k], &sts[k]))).fold(0.0, f32::max) + SP; i = j; }
            }
            let title = ui.painter().layout_no_wrap(g.title.into(), FontId::proportional(10.5), p.dim).size().x;
            full.push(w.max(title) + 9.0 + SP);
            folded.push(big_w(ui, g.title) + 10.0 + SP + 9.0 + SP);
        }
        let keep: Vec<u8> = groups.iter().map(|g| g.keep).collect();
        let fold = collapse_plan(&full, &folded, &keep, avail - 4.0);
        let top = self.s.proj.top.clone();
        let mut acts: Vec<Act> = vec![];
        ui.style_mut().always_scroll_the_only_direction = true;
        egui::ScrollArea::horizontal().id_salt(("ribbon_body", tab)).auto_shrink([true, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(SP, SP);
                for (gi, g) in groups.iter().enumerate() {
                    let sts = &states[gi];
                    ribbon_group(ui, &p, g.title, |ui| {
                        if fold[gi] {
                            let any = sts.iter().any(|s| s.enabled);
                            let names = g.items.iter().zip(sts).map(|(it, st)| label_of(it, st)).collect::<Vec<_>>().join(", ");
                            let first = &g.items[0];
                            let resp = ribbon_big(ui, &p, first.ic, tint(&p, first.tint), g.title, any, false, true, &format!("{}: {names}", g.title));
                            for (it, st) in g.items.iter().zip(sts) { guide::anchor(ui.ctx(), || format!("ribfold:{}", label_of(it, st)), resp.rect); }
                            egui::Popup::from_toggle_button_response(&resp).id(egui::Id::new(("ribbon_drop", tab, gi))).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                                for (it, st) in g.items.iter().zip(sts) {
                                    let r = ribbon_small(ui, &p, st.ic.unwrap_or(it.ic), st.col.unwrap_or(tint(&p, it.tint)), &label_of(it, st), st.enabled, st.on, mark_of(it.cmd), st.tip.as_deref().unwrap_or(it.tip));
                                    if r.clicked() && (st.enabled || st.web_off) { acts.push(rc_act(it.cmd, &top)); ui.close(); }
                                }
                            });
                        } else {
                            let mut i = 0;
                            while i < g.items.len() {
                                let it = &g.items[i];
                                if it.big {
                                    let st = &sts[i];
                                    let r = ribbon_big(ui, &p, st.ic.unwrap_or(it.ic), st.col.unwrap_or(tint(&p, it.tint)), &label_of(it, st), st.enabled, st.on, false, st.tip.as_deref().unwrap_or(it.tip));
                                    if r.clicked() && (st.enabled || st.web_off) { acts.push(rc_act(it.cmd, &top)); }
                                    i += 1;
                                } else {
                                    let j = column_end(&g.items, i);
                                    ui.vertical(|ui| {
                                        for k in i..j {
                                            let (it, st) = (&g.items[k], &sts[k]);
                                            let r = ribbon_small(ui, &p, st.ic.unwrap_or(it.ic), st.col.unwrap_or(tint(&p, it.tint)), &label_of(it, st), st.enabled, st.on, mark_of(it.cmd), st.tip.as_deref().unwrap_or(it.tip));
                                            if r.clicked() && (st.enabled || st.web_off) { acts.push(rc_act(it.cmd, &top)); }
                                        }
                                    });
                                    i = j;
                                }
                            }
                        }
                    });
                }
            });
        });
        self.s.acts.extend(acts);
    }
}

// ---- window state straight from Windows ----
// egui''s copy of the maximized flag is refreshed only when a frame runs, so a toggle decided from it can be wrong (the click then asks for the state the window is
// already in and nothing happens). On Windows the state is read with IsZoomed and changed with ShowWindow, which is what the system title bar does.
#[cfg(not(target_arch = "wasm32"))]
fn native_hwnd(frame: &eframe::Frame) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(), _ => 0 }
}
/// SIMILERA Web: a browser canvas has no native window handle.
#[cfg(target_arch = "wasm32")]
fn native_hwnd(_frame: &eframe::Frame) -> isize { 0 }
#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    extern "system" {
        pub fn IsZoomed(h: *mut c_void) -> i32; pub fn ShowWindow(h: *mut c_void, cmd: i32) -> i32;
        pub fn SetWindowPos(h: *mut c_void, after: *mut c_void, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
}
/// Whether the window should be above all others now: pinned, and neither maximized nor full screen (it would cover every other window).
fn pin_wanted(pinned: bool, maximized: bool, fullscreen: bool) -> bool { pinned && !maximized && !fullscreen }
/// Keeps the window above other windows (HWND_TOPMOST) or puts it back among them (HWND_NOTOPMOST); position, size and focus are not changed.
fn set_topmost(hwnd: isize, on: bool) {
    #[cfg(windows)] { if hwnd != 0 { unsafe { win32::SetWindowPos(hwnd as *mut std::ffi::c_void, (if on { -1isize } else { -2isize }) as *mut std::ffi::c_void, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010); } } }
    let _ = (hwnd, on);
}
fn win_is_zoomed(hwnd: isize) -> Option<bool> {
    #[cfg(windows)] { if hwnd != 0 { return Some(unsafe { win32::IsZoomed(hwnd as *mut std::ffi::c_void) } != 0); } }
    let _ = hwnd; None
}
fn toggle_max(ctx: &egui::Context, hwnd: isize, maximized: bool) {
    #[cfg(windows)] { if hwnd != 0 { unsafe { win32::ShowWindow(hwnd as *mut std::ffi::c_void, if maximized { 9 } else { 3 }); } ctx.request_repaint(); return; } }
    let _ = hwnd; vcmd(ctx, egui::ViewportCommand::Maximized(!maximized));
}
/// The window has no Windows frame (decorations are off), so resizing from the edges is done here: a 6-point zone at each edge and corner
/// shows the resize cursor and starts the operating system's own resize loop (so snapping and the usual behaviour are kept).
fn edge_resize(ctx: &egui::Context, hwnd: isize) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    if web::WEB { return; }   // SIMILERA Web: the browser sizes the page
    let maxi = win_is_zoomed(hwnd).unwrap_or(false);
    let (full, has) = ctx.input(|i| (i.viewport().fullscreen.unwrap_or(false), i.pointer.has_pointer()));
    if maxi || full || !has { return; }
    let r = ctx.content_rect();
    let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) else { return };
    let m = 6.0;
    let (l, rt, t, b) = (pos.x - r.left() < m, r.right() - pos.x < m, pos.y - r.top() < m, r.bottom() - pos.y < m);
    let (dir, cur) = match (l, rt, t, b) {
        (true, _, true, _) => (D::NorthWest, C::ResizeNwSe), (_, true, true, _) => (D::NorthEast, C::ResizeNeSw),
        (true, _, _, true) => (D::SouthWest, C::ResizeNeSw), (_, true, _, true) => (D::SouthEast, C::ResizeNwSe),
        (true, ..) => (D::West, C::ResizeHorizontal), (_, true, ..) => (D::East, C::ResizeHorizontal),
        (_, _, true, _) => (D::North, C::ResizeVertical), (_, _, _, true) => (D::South, C::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cur);
    if ctx.input(|i| i.pointer.primary_pressed()) { vcmd(ctx, egui::ViewportCommand::BeginResize(dir)); }
}

/// Viewport command plus a repaint: egui only runs a frame on events, so without it the command waits for the next mouse move.
/// Test hooks: how often (ms) the injection file is read and the state file written while they are set (SIMILERA_HOOK_MS, default 150; a
/// larger value keeps the hooks from adding frames when the frame rate itself is measured).
/// DEC-120: a test hook's environment variable; always None in the lab edition, so no script can drive or read the window there.
fn test_hook(name: &str) -> Option<String> { if cfg!(feature = "lab") { None } else { std::env::var(name).ok() } }
/// The version beside the logo (DEC-118, DEC-119): the crate version, and "Lab" in the lab edition.
// beside the wordmark: "1.0.0 Lab" (lab), "Web 1.0.0" (browser: reads "SIMILERA Web 1.0.0"), "1.0.0" (full); names from similera_core
fn version_label() -> String {
    let (v, e) = (env!("CARGO_PKG_VERSION"), similera_core::EDITION_NAME);
    if cfg!(feature = "web") { format!("{e} {v}") } else if e.is_empty() { v.to_string() } else { format!("{v} {e}") }
}
fn hook_ms() -> u64 { static M: std::sync::OnceLock<u64> = std::sync::OnceLock::new(); *M.get_or_init(|| std::env::var("SIMILERA_HOOK_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(150)) }
fn vcmd(ctx: &egui::Context, c: egui::ViewportCommand) { ctx.send_viewport_cmd(c); ctx.request_repaint(); ctx.request_repaint_after(std::time::Duration::from_millis(60)); }

/// Full static logo (emblem above the wordmark), [dark theme, light theme]; rendered from assets/logo/similera-logo-full*.svg.
fn load_logo_full(ctx: &egui::Context) -> Option<[egui::TextureHandle; 2]> {
    fn dec(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
        let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
        d.set_transformations(png::Transformations::EXPAND);
        let mut rd = d.read_info().ok()?;
        let mut buf = vec![0; rd.output_buffer_size()?];
        let info = rd.next_frame(&mut buf).ok()?;
        if info.color_type != png::ColorType::Rgba { return None; }
        let img = egui::ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &buf[..info.buffer_size()]);
        Some(ctx.load_texture(name, img, egui::TextureOptions { magnification: egui::TextureFilter::Linear, minification: egui::TextureFilter::Linear, ..Default::default() }))
    }
    Some([dec(ctx, "logo-full-dark", include_bytes!("../assets/similera-logo-full-dark.png"))?, dec(ctx, "logo-full-light", include_bytes!("../assets/similera-logo-full-light.png"))?])
}

/// Wordmark alone on the full logo's canvas, [dark theme, light theme]; the emblem above it is drawn natively (logo.rs).
fn load_logo_wm(ctx: &egui::Context) -> Option<[egui::TextureHandle; 2]> {
    fn dec(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
        let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
        d.set_transformations(png::Transformations::EXPAND);
        let mut rd = d.read_info().ok()?;
        let mut buf = vec![0; rd.output_buffer_size()?];
        let info = rd.next_frame(&mut buf).ok()?;
        if info.color_type != png::ColorType::Rgba { return None; }
        let img = egui::ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &buf[..info.buffer_size()]);
        Some(ctx.load_texture(name, img, egui::TextureOptions::LINEAR))
    }
    Some([dec(ctx, "wm-structure", include_bytes!("../assets/similera-wordmark-canvas-structure.png"))?, dec(ctx, "wm-accent", include_bytes!("../assets/similera-wordmark-canvas-accent.png"))?])
}

fn load_logo(ctx: &egui::Context) -> Option<[egui::TextureHandle; 2]> {
    fn dec(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
        let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
        d.set_transformations(png::Transformations::EXPAND);
        let mut rd = d.read_info().ok()?;
        let mut buf = vec![0; rd.output_buffer_size()?];
        let info = rd.next_frame(&mut buf).ok()?;
        if info.color_type != png::ColorType::Rgba { return None; }
        let img = egui::ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &buf[..info.buffer_size()]);
        Some(ctx.load_texture(name, img, egui::TextureOptions::LINEAR))
    }
    Some([dec(ctx, "logo-structure", include_bytes!("../assets/similera-logo-structure.png"))?, dec(ctx, "logo-accent", include_bytes!("../assets/similera-logo-accent.png"))?])
}

#[cfg(all(test, not(feature = "web")))]
mod icon_tests {
    #[test]
    fn the_window_icon_is_drawn_for_the_size_asked_for() {
        for (px, pre) in [(32, 32), (40, 48), (48, 48), (64, 64), (96, 64)] {
            let rd = png::Decoder::new(std::io::Cursor::new(super::icon_for(px))).read_info().unwrap();
            let want = if similera_core::datapack::PRERELEASE { pre } else { 64 };
            assert_eq!((rd.info().width, rd.info().height), (want, want), "icon for {px} px");
        }
        assert!(super::app_icon().width >= 32);
    }
}

/// Window and taskbar icon: the folded L, "tuned fold" (assets/similera-icon-64.png, made by assets/logo/tools/build_app_icons.py); falls back to the old drawn mark.
/// The Lab edition shows the same mark with a yellow "Lab", fold and foot tile (assets/similera-lab-icon-64.png, same script; S-01).
/// The browser build uses the Web edition's icon (assets/similera-web-icon-64.png, same script).
/// A pre-release shows ALPHA or BETA; those letters are drawn for 32, 48 and 64 px, so the picture is chosen for the size that Windows asks for.
#[cfg(not(feature = "web"))]
const APP_ICONS: [&[u8]; 3] = [include_bytes!(concat!("../assets/", env!("SIMILERA_ICON_32"))), include_bytes!(concat!("../assets/", env!("SIMILERA_ICON_48"))), include_bytes!(concat!("../assets/", env!("SIMILERA_ICON_64")))];
#[cfg(feature = "web")]
const APP_ICONS: [&[u8]; 3] = [include_bytes!("../assets/similera-web-icon-64.png"); 3];
/// The size of a window's large icon in pixels (32 at 100 %).
#[cfg(windows)]
fn big_icon_px() -> i32 {
    #[link(name = "user32")]
    extern "system" { fn GetSystemMetrics(index: i32) -> i32; }
    unsafe { GetSystemMetrics(11) } // SM_CXICON
}
#[cfg(not(windows))]
fn big_icon_px() -> i32 { 64 }
fn icon_for(px: i32) -> &'static [u8] { APP_ICONS[if px <= 32 { 0 } else if px <= 48 { 1 } else { 2 }] }
fn app_icon() -> egui::IconData {
    let mut d = png::Decoder::new(std::io::Cursor::new(icon_for(big_icon_px())));
    d.set_transformations(png::Transformations::EXPAND);
    if let Ok(mut rd) = d.read_info() {
        if let Some(sz) = rd.output_buffer_size() {
            let mut buf = vec![0; sz];
            if let Ok(info) = rd.next_frame(&mut buf) {
                if info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight {
                    buf.truncate(info.buffer_size());
                    return egui::IconData { rgba: buf, width: info.width, height: info.height };
                }
            }
        }
    }
    fallback_icon()
}

fn fallback_icon() -> egui::IconData {
    // own mark: a rounded square with a square-wave trace
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    let wave: [(f32, f32); 7] = [(10.0, 44.0), (10.0, 20.0), (26.0, 20.0), (26.0, 44.0), (42.0, 44.0), (42.0, 20.0), (54.0, 20.0)];
    let dist_seg = |px: f32, py: f32, a: (f32, f32), b: (f32, f32)| { let (dx, dy) = (b.0 - a.0, b.1 - a.1); let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0); ((px - a.0 - t * dx).powi(2) + (py - a.1 - t * dy).powi(2)).sqrt() };
    for y in 0..n { for x in 0..n {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let (cx, cy) = ((fx - 32.0).abs() - 24.0, (fy - 32.0).abs() - 24.0);
        let d = (cx.max(0.0).powi(2) + cy.max(0.0).powi(2)).sqrt() + cx.max(cy).min(0.0) - 8.0;
        let a = (0.5 - d).clamp(0.0, 1.0);
        let line = (0..6).map(|k| dist_seg(fx, fy, wave[k], wave[k + 1])).fold(f32::MAX, f32::min);
        let l = (2.2 - line).clamp(0.0, 1.0);
        let (br, bg, bb) = (0x1b as f32, 0x4f as f32, 0x7a as f32);
        let (r, g, b) = (br + (255.0 - br) * l, bg + (255.0 - bg) * l, bb + (255.0 - bb) * l);
        let i = (y * n + x) * 4; rgba[i] = r as u8; rgba[i + 1] = g as u8; rgba[i + 2] = b as u8; rgba[i + 3] = (a * 255.0) as u8;
    } }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}

impl eframe::App for App {
    /// Test hook: wheel events from the injection file enter here, before egui processes the frame input (a wheel event pushed later in the frame would be ignored).
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) { raw_input.events.append(&mut self.raw_pending); export::fill_paste(&mut raw_input.events); if let Some(m) = self.hold_mods { raw_input.events.push(egui::Event::ModifiersChanged(m)); } }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let _prof = logo::Prof::new();
        let ctx = ui.ctx().clone();
        // "Show me" of the lab walkthrough: the controls registered their rectangles last frame; the guide draws on the tooltip layer
        {
            let anchors = guide::take(&ctx);
            let accent = self.s.p.accent;
            if let Some(g) = self.s.lab.guide.as_mut() { if !guide::frame(&ctx, g, &anchors, accent) { self.s.lab.guide = None; } }
            guide::begin(&ctx, self.s.lab.guide.is_some());
        }
        { let tl = self.s.tools(); self.s.packs.ensure(&tl); }   // GS-13: the packs are read once per tool folder (and by Rescan)
        if self.hwnd == 0 {
            self.hwnd = native_hwnd(frame);
            dlgutil::fit_to_screen(self.hwnd);   // still hidden: it is shown after the first frame
        }
        // Windows leaves a new window behind the active one when the user types or clicks elsewhere while it starts: raise it once, without the focus
        if self.frames < 3 { ctx.request_repaint(); }
        if self.frames == 2 && self.demo.is_empty() && !dlgutil::is_foreground(self.hwnd) {
            set_topmost(self.hwnd, true); set_topmost(self.hwnd, false); self.pin_applied = None;
        }
        // Board Simulation: the smoothed CPU time of a frame (Auto refresh of a live run); its changed live options are saved
        if let Some(c) = frame.info().cpu_usage { let (ms, e) = (c * 1000.0, &mut self.s.board.sim.frame_cpu_ms); *e = if *e == 0.0 { ms } else { *e * 0.9 + ms * 0.1 }; }
        // report 74: the profile-guided build is a project key (it changes the build); the checkbox shows the project's value
        if std::mem::take(&mut self.s.board.sim.pgo_changed) {
            self.s.proj.set(similera_core::boardsim::PGO_KEY, if self.s.board.sim.pgo { "1" } else { "0" });
            if let Err(e) = self.s.proj.save_proj_file() { self.s.say(Sev::Error, "flow", format!("cannot save the project file: {e}")); }
        }
        self.s.board.sim.pgo = similera_core::boardsim::pgo_of(&self.s.proj);
        if self.s.board.sim.celox_check_due() { let t = self.s.tools(); self.s.board.sim.celox_check(&t.root); }
        if web::WEB && web::celox(false).loading.is_some() { ctx.request_repaint_after(std::time::Duration::from_millis(500)); }   // how much of Celox has been loaded
        self.s.refresh_steps(false);   // U-3b: the build steps' state for the navigator and the ribbon (read again every 2 s)
        if std::mem::take(&mut self.s.board.sim.live_cfg_changed) { self.s.cfg.live_refresh = self.s.board.sim.live_refresh; self.s.cfg.live_low_prio = self.s.board.sim.live_low_prio; self.s.cfg.board_wave_coarse = self.s.board.sim.wave_coarse; self.s.cfg.board_fast = self.s.board.sim.fast; self.s.cfg.board_keys = self.s.board.sim.keys; self.s.cfg.board_all_parts = self.s.board.sim.all_parts; self.s.cfg.board_strip = self.s.board.sim.strip; self.s.cfg.board_arrows_ps2 = self.s.board.sim.arrows_ps2; self.s.cfg.board_engine = self.s.board.sim.engine.key().into(); self.s.settings_dirty = true; }
        // 'keep on top' (default off, for this run only): applied when the wanted state changes, so a window that is not pinned is explicitly put
        // back among the others, and a maximized or full-screen window never hides the windows the user opens from the taskbar
        if self.hwnd != 0 {
            let want = pin_wanted(self.s.cfg.pin_top, win_is_zoomed(self.hwnd).unwrap_or(false), ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)));
            if self.pin_applied != Some(want) { self.pin_applied = Some(want); set_topmost(self.hwnd, want); }
        }
        self.s.hwnd = self.hwnd;
        dlgutil::set_owner(self.hwnd); dlgutil::update_work_area(&ctx, self.hwnd); // S13, S20, S28
        // SIMILERA Web: files from the browser's picker and notices of dialogs a browser does not have (both always empty on the desktop)
        dlgutil::set_repaint_ctx(&ctx);
        // SIMILERA Web: a notice (storage not available, a dialog the browser cannot show) also stays in Messages: a toast goes after a few
        // seconds, and "not saved in this browser" must still be readable later (ew9)
        for n in dlgutil::take_notices() { self.s.say(Sev::Warning, "web", n.clone()); self.s.toast(Sev::Warning, n); }
        for p in dlgutil::take_picked() { self.web_picked(p); }
        self.file_drop(&ctx);
        if self.s.renderer.is_none() { self.s.renderer = Some(gl_renderer(frame)); }
        self.s.hw.level = self.s.cfg.level();
        self.s.hw.choice = self.s.cfg.backend();
        fonts::sync_log_scale(&self.s.cfg); // GS-16: log and console text follows the editor size when the setting is on
        // GS-1: the first start shows Check Environment once (never blocks: it is an ordinary window); later it is in Tools > Check Environment.
        // Not while a screenshot/demo hook is active (SIMILERA_DEMO), so the scripted tests keep their windows.
        if !self.first_run_checked && self.frames >= 2 {
            self.first_run_checked = true;
            // SIMILERA Web: not in a browser, which has none of the desktop tools the check looks for (the Welcome page is shown instead)
            if !self.s.cfg.first_run_done && self.demo.is_empty() && std::env::var("SIMILERA_NO_FIRST_RUN").is_err() && !cfg!(target_arch = "wasm32") {
                let o = self.s.doctor_opts();
                self.s.doc.open_and_check(&ctx, o);
                self.s.cfg.first_run_done = true;
                self.s.cfg.save();
            }
        }
        if let Some((at, what)) = self.timer {
            if Instant::now() >= at { self.timer = None; if what == 1 { vcmd(&ctx, egui::ViewportCommand::Fullscreen(true)); } else { toggle_max(&ctx, self.hwnd, false); } }
            else { ctx.request_repaint_after(std::time::Duration::from_millis(60)); }
        }
        self.s.ppp = ctx.pixels_per_point();
        ctx.input(|i| { let p = &i.pointer; if p.primary_pressed() { self.s.dbg_in[0] += 1; } if p.primary_clicked() { self.s.dbg_in[1] += 1; } if p.secondary_clicked() { self.s.dbg_in[2] += 1; } if p.button_double_clicked(egui::PointerButton::Primary) { self.s.dbg_in[3] += 1; } if p.is_decidedly_dragging() { self.s.dbg_in[4] += 1; } self.s.dbg_pos = format!("{:?}", p.latest_pos().map(|q| (q.x as i32, q.y as i32))); });
        self.s.poll();
        self.s.live_tick(&ctx);
        self.s.board.keep_live(&ctx);
        self.s.disk_tick(&ctx); // S11
        // S22, S23: while the New Project wizard is open nothing behind it takes a click; the pane overlays (on the foreground layer) are closed
        if self.s.wiz.open { self.overlay = None; self.s.ribbon_overlay = false; }
        // Messages panel keyboard: a click outside the message rows gives the keyboard back; Up/Down walk the rows while the panel owns it
        if ctx.input(|i| i.pointer.any_pressed()) {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) { if !self.s.mv.rect.contains(pos) { self.s.mv.focus = false; } }
        }
        if self.s.out_tab == OutTab::Messages {
            if let Some((f, l)) = msgview::keys(&ctx, &mut self.s.mv, &self.s.msgs) { self.s.acts.push(Act::JumpKeep(f, l)); }
        } else { self.s.mv.focus = false; }
        { let w = msgview::suppressed_window(&ctx, &self.s.p, &mut self.s.mv, &self.s.msgs); if let Some(k) = w.restore { self.s.suppress_restore(&k); } if let Some(k) = w.hide { self.s.suppress_add(k); } if let Some(r) = w.rules { self.s.rules_set(r); } }
        self.frames += 1;
        // SIMILERA Web, narrow screens (W-6, phones: view and learn): when the page becomes narrower than web::NARROW_W (at the start or on a
        // rotation) the side panes fold into their strips, so the central area keeps the width; they open again from the strip. The tree has
        // drawn rectangles from the second frame on (collapse measures them).
        if self.frames >= 3 {
            let narrow = (web::WEB || self.s.as_phone) && ctx.content_rect().width() < web::NARROW_W;
            if self.s.one_pane != narrow { self.s.one_pane = narrow; self.phone_changed(); }
        }
        if self.frames == 3 {
            // debug hooks for screenshots (environment variable SIMILERA_DEMO, comma separated): wave, sim, run, light, find, hw, sources, reports, vwf
            for d in self.demo.clone().split(',') {
                match d.trim() {
                    "welcome" => { if let Some(pth) = self.dock.find_tab(&Tab::Welcome) { let _ = self.dock.set_active_tab(pth); } }
                    "wave" => { if let Some(pth) = self.dock.find_tab(&Tab::Waveform) { let _ = self.dock.set_active_tab(pth); } }
                    "run" => self.s.acts.push(Act::Run(Step::Bit)),
                    "light" => self.s.acts.push(Act::ToggleTheme),
                    "find" => { self.s.find.open = true; self.s.find.text = "cnt".into(); }
                    "hw" => self.s.acts.push(Act::Hardware),
                    "pins" => self.s.acts.push(Act::Pins),
                    "board" => self.s.acts.push(Act::Board), "bread" => self.s.acts.push(Act::Bread), "serial" => self.s.acts.push(Act::SerialMonitor), "board_demo" => self.s.acts.push(Act::BoardDemo),
                    "pin" => self.s.acts.push(Act::TogglePin),
                    "sources" => self.s.acts.push(Act::Open(self.s.proj.docs.len().saturating_sub(1))),
                    "reports" => self.s.acts.push(Act::ShowReports), "schematic" => self.s.acts.push(Act::Schematic), "simnet" => self.s.acts.push(Act::SimNet(None)), "device" => self.s.acts.push(Act::Device), "fsm" => self.s.acts.push(Act::Fsm), "mem" => self.s.acts.push(Act::Mem), "timing" => self.s.acts.push(Act::Timing), "cov" => self.s.acts.push(Act::Cov),
                    "reports_impl" => { self.s.acts.push(Act::ShowReports); self.s.rep.sel = ui_reports::Section::Implementation; }
                    "log" => self.s.out_tab = OutTab::Consoles,
                    "sim_run" => self.s.acts.push(Act::Run(Step::Sim)),
                    "vwf" => self.s.acts.push(Act::Run(Step::Vwf)),
                    "settings" => self.s.acts.push(Act::Settings(None)),
                    "edit_project" => self.s.acts.push(Act::EditProject),
                    "templates" => self.s.acts.push(Act::Templates),
                    "wizard" => self.s.acts.push(Act::NewProject),
                    "newboard" => self.s.acts.push(Act::NewBoardPack),
                    x if x.starts_with("newboard=") => { let a: Vec<&str> = x["newboard=".len()..].split('|').collect(); let tl = self.s.tools(); self.s.packs.ensure(&tl); self.s.nbw.demo_fill(&a); }
                    "about" => self.s.win_about = true,
                    "usbhelp" => self.s.help.show(helpwin::Topic::Usb),
                    "livehelp" => self.s.help.show(helpwin::Topic::Live), "breadhelp" => self.s.help.show(helpwin::Topic::Breadboard),
                    "doctor" => self.s.acts.push(Act::CheckEnv),
                    x if x.starts_with("stephelp=") => { ctx.data_mut(|d| d.insert_temp(egui::Id::new(STEP_HELP_ID), x["stephelp=".len()..].to_string())); }
                    x if x.starts_with("simnet_mut=") => self.s.acts.push(Act::SimNet(Some(x["simnet_mut=".len()..].to_string()))),
                    x => { if let Some(id) = x.strip_prefix("theme=") { self.s.acts.push(Act::SetTheme(id.to_string())); } else if let Some(c) = x.strip_prefix("settings_cat=") { if let Some(sec) = Section::parse(c) { self.s.acts.push(Act::Settings(Some(sec))); } } }
                }
            }
        }
        // test hook (SIMILERA_INJECT=file): lines such as "ctrl+shift+s" or "f5" become egui key events; needed because the OS-level
        // modifier state cannot be driven without keyboard focus. Plain keys and the mouse are tested as real window messages instead.
        if let Some(f) = &self.inject {
            if let Ok(txt) = similera_core::fsx::read_to_string(f) {
                let _ = similera_core::fsx::remove_file(f);
                for l in txt.lines() {
                    if let Some(w) = l.strip_prefix("wheel:") {
                        // "wheel:ctrl,120" / "wheel:shift,-120" / "wheel:none,120": a wheel event with the modifier state of the key held (Windows keeps keyboard focus on the terminal in tests)
                        let mut it = w.split(','); let md = it.next().unwrap_or("none"); let dy: f32 = it.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0.0);
                        let m = match md { "ctrl" => egui::Modifiers::COMMAND | egui::Modifiers::CTRL, "shift" => egui::Modifiers::SHIFT, _ => egui::Modifiers::NONE };
                        self.raw_pending.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: m }); ctx.request_repaint();
                        continue;
                    }
                    // "pointer:x,y": the pointer moves there (points), so that a following "wheel:" scrolls the pane under it (window checks)
                    if let Some(v) = l.strip_prefix("pointer:") { let mut it = v.split(',').map(|x| x.trim().parse::<f32>().unwrap_or(0.0)); let (x, y) = (it.next().unwrap_or(0.0), it.next().unwrap_or(0.0)); self.raw_pending.push(egui::Event::PointerMoved(pos2(x, y))); ctx.request_repaint(); continue; }
                    // "click:x,y": a click there (points), without the mouse of the person at the PC (window checks)
                    if let Some((x, y)) = l.strip_prefix("click:").and_then(|v| v.split_once(',')).and_then(|(x, y)| Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))) {
                        let pos = egui::pos2(x, y);
                        self.raw_pending.push(egui::Event::PointerMoved(pos));
                        for pressed in [true, false] { self.raw_pending.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }); }
                        ctx.request_repaint(); continue;
                    }
                    // G-05: "lab=guided" or "lab=page" opens the Lab 1 walkthrough
                    if let Some(v) = l.strip_prefix("lab=") { self.s.acts.push(if v.trim() == "page" { Act::LabPage } else { Act::Lab }); ctx.request_repaint(); continue; }
                    // "run=sim": Run Simulation, as the toolbar button does (window checks of the Messages setting)
                    if l.trim() == "run=sim" { self.s.acts.push(Act::Run(Step::Sim)); ctx.request_repaint(); continue; }
                    // "lab_submit": the Lab panel's Make Submission
                    if l.trim() == "lab_submit" { self.s.lab.submit(true); ctx.request_repaint(); continue; }
                    // "lab_qr": the Lab panel's sign-off QR window
                    if l.trim() == "lab_qr" { self.s.lab.sub.show_qr = true; ctx.request_repaint(); continue; }
                    // "lab_check": Check Lab on the first groups check of the lab, its step opened (window checks)
                    if l.trim() == "lab_check" {
                        let hit = self.s.lab.lab.steps().find_map(|st| st.check.iter().find_map(|c| if let similera_core::lab::Check::Groups { tb, groups } = c { Some((st.id.clone(), tb.clone(), groups.keys().cloned().collect::<Vec<_>>())) } else { None }));
                        if let Some((id, tb, g)) = hit { self.s.lab.open = Some(id); self.s.lab.check_lab(&tb, g); }
                        ctx.request_repaint(); continue;
                    }
                    // "lab_form": the Open the form confirmation window (the browser is not started by the hook)
                    if l.trim() == "lab_form" { self.s.lab.sub.show_form = true; self.s.lab.sub.form_me = false; ctx.request_repaint(); continue; }
                    // "lab_answer=<cell id>|<text>": types an answer into the notebook (\n in the text is a line break; window checks); "lab_report": Make Report
                    if let Some(v) = l.strip_prefix("lab_answer=") { if let Some((id, t)) = v.split_once('|') { *self.s.lab.answer_text(id.trim()) = t.replace("\\n", "\n"); self.s.lab.nb.dirty = Some(Instant::now()); } ctx.request_repaint(); continue; }
                    if l.trim() == "lab_report" { self.s.lab.make_report(); ctx.request_repaint(); continue; }
                    // "lab_open=<file>": Open Saved Project with this file (window checks)
                    if let Some(f) = l.strip_prefix("lab_open=") { self.open_saved(Some(PathBuf::from(f.trim()))); ctx.request_repaint(); continue; }
                    // "ta_check=<zips>|<published>|<roster>|<signoff>": Check Submissions filled in and run (window checks)
                    if let Some(v) = l.strip_prefix("ta_check=") { let f: Vec<&str> = v.split('|').collect(); let g = |i: usize| f.get(i).map(|s| s.trim().to_string()).unwrap_or_default(); self.s.ta.zips = g(0); self.s.ta.published = g(1); self.s.ta.roster = g(2); self.s.ta.signoff = g(3); self.s.ta.open = true; self.s.ta.run(); ctx.request_repaint(); continue; }
                    // "ta_open=<zip>": Check Submissions' Open
                    if let Some(z) = l.strip_prefix("ta_open=") { self.ta_open(&PathBuf::from(z.trim())); ctx.request_repaint(); continue; }
                    // "lab_save": Save for later in the Lab panel
                    if l.trim() == "lab_save" { let owners = if self.s.lab.sub.student.is_empty() { self.s.labpc.ids.clone() } else { self.s.lab.sub.student.clone() }; let out = self.s.proj.dir.parent().map(Path::to_path_buf).unwrap_or_default(); self.s.lab.sub.saved = Some(similera_core::labsave::save_for_later(&self.s.proj.dir, &owners, &out)); ctx.request_repaint(); continue; }
                    // "lab_clear": Finish and clear of the last zip made (window checks on scratch projects only)
                    if l.trim() == "lab_clear" { if let Some(Ok((z, _, _))) = self.s.lab.sub.last.clone() { self.s.acts.push(Act::LabClear(vec![z])); } else if let Some(Ok(f)) = self.s.lab.sub.saved.clone() { self.s.acts.push(Act::LabClear(vec![f])); } ctx.request_repaint(); continue; }
                    // "lab_show=<step id>": the step's Show me, with the arrow starting at the right-hand pane
                    if let Some(v) = l.strip_prefix("lab_show=") {
                        if let Some(st) = self.s.lab.lab.steps().find(|x| x.id == v.trim()).cloned() {
                            let sr = ctx.content_rect();
                            self.s.lab.guide = Some(guide::Guide::new(&st.id, lab1::routes_of(&st), Rect::from_min_size(pos2(sr.right() - 420.0, sr.center().y), vec2(80.0, 24.0))));
                        }
                        ctx.request_repaint(); continue;
                    }
                    // U-3b: "ribbon_tab=N" opens ribbon tab N (0 = Home ... 7 = View)
                    if let Some(n) = l.strip_prefix("ribbon_tab=") { if let Ok(i) = n.trim().parse::<usize>() { self.s.ribbon_tab = i.min(RIBBON_TABS.len() - 1); } ctx.request_repaint(); continue; }
                    if let Some(sd) = l.strip_prefix("dock:") { match sd.trim() { "bottom" => self.toggle_dock(docks::Side::Bottom), "left" => self.toggle_dock(docks::Side::Left), "right" => self.toggle_dock(docks::Side::Right), _ => {} } ctx.request_repaint(); continue; }
                    if let Some(pth) = l.strip_prefix("shot:") {
                        // "shot:<png path>": egui's own screenshot of the window (works when the desktop cannot be captured, e.g. a locked screen)
                        let pth = pth.trim().to_string();
                        ctx.request_screenshot(move |img| {
                            let rgba: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                            let r = export::encode_png(img.width() as u32, img.height() as u32, &rgba).and_then(|b| similera_core::fsx::write(&pth, b).map_err(|e| e.to_string()));
                            if let Err(e) = r { let _ = similera_core::fsx::write(format!("{pth}.error.txt"), e); }
                        });
                        ctx.request_repaint(); continue;
                    }
                    if let Some(h) = l.strip_prefix("hold:") {
                        // "hold:alt" / "hold:shift" / "hold:ctrl" / "hold:none": modifier keys held for the real mouse messages that follow (keyboard focus stays in the terminal in tests)
                        self.hold_mods = match h.trim() { "alt" => Some(egui::Modifiers::ALT), "shift" => Some(egui::Modifiers::SHIFT), "ctrl" => Some(egui::Modifiers::COMMAND | egui::Modifiers::CTRL), _ => None };
                        if self.hold_mods.is_none() { self.raw_pending.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE)); }
                        ctx.request_repaint(); continue;
                    }
                    // GS-6v cross-probing, as the buttons do it: "schem-probe-sel" (the selected box to the waveform), "schem-probe:a,b", "schem-select:name" (a waveform signal to the schematic)
                    if l.trim() == "schem-probe-sel" { let n = self.s.schem.selected_probe(); self.s.acts.push(Act::SchemProbe(n)); ctx.request_repaint(); continue; }
                    if let Some(n) = l.strip_prefix("schem-probe:") { self.s.acts.push(Act::SchemProbe(n.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())); ctx.request_repaint(); continue; }
                    if let Some(n) = l.strip_prefix("schem-select:") { self.s.acts.push(Act::SchemSelect(n.trim().to_string())); ctx.request_repaint(); continue; }
                    // GS-18 S4: "simsch-new" (File > New Schematic), "simsch-answer:overwrite|keep" (the Overwrite/Keep window), "simsch-jump:<file>,<n>" (a click on rule-check message n)
                    if l.trim() == "simsch-new" { self.s.acts.push(Act::NewSchematic); ctx.request_repaint(); continue; }
                    // GS-19 S5: "simsch-sim:<file>" (the Simulate button), "wave-pattern:<row>,<period ns>,<0/1 pattern>" (drawing a one-bit input row)
                    if let Some(f) = l.strip_prefix("simsch-sim:") { if let Some(i) = self.s.proj.docs.iter().position(|d| d.name == f.trim()) { self.s.acts.push(Act::SimSchematic(i)); } ctx.request_repaint(); continue; }
                    if let Some(w) = l.strip_prefix("wave-pattern:") {
                        let v: Vec<&str> = w.split(',').map(|x| x.trim()).collect();
                        let ok = v.len() == 3 && self.s.wave.set_pattern(v[0], v[1].parse().unwrap_or(0), v[2]);
                        if !ok { self.s.toast(Sev::Warning, format!("wave-pattern: no one-bit input row `{}`", v.first().unwrap_or(&""))); }
                        ctx.request_repaint(); continue;
                    }
                    // GS-18 bus check: "wave-bus:<row>,<period ns>,<hex>/<hex>/..." (drawing a bus input row)
                    if let Some(w) = l.strip_prefix("wave-bus:") {
                        let v: Vec<&str> = w.split(',').map(|x| x.trim()).collect();
                        let vals: Vec<u64> = v.get(2).map(|s| s.split('/').filter_map(|h| u64::from_str_radix(h.trim(), 16).ok()).collect()).unwrap_or_default();
                        let ok = v.len() == 3 && self.s.wave.set_bus_pattern(v[0], v[1].parse().unwrap_or(0), &vals);
                        if !ok { self.s.toast(Sev::Warning, format!("wave-bus: no bus input row `{}`", v.first().unwrap_or(&""))); }
                        ctx.request_repaint(); continue;
                    }
                    // GS-19 S7: "wave-cursor:<ns>" (cursor A, as a drag in the waveform), "wave-select:<signal>" (a click on a row name)
                    if let Some(t) = l.strip_prefix("wave-cursor:") { if let Ok(t) = t.trim().parse::<f32>() { self.s.wave.cur_a = Some(t); self.s.wave.show_a = true; } ctx.request_repaint(); continue; }
                    if let Some(n) = l.strip_prefix("wave-select:") { if !self.s.wave.select_signal(n.trim()) { self.s.toast(Sev::Warning, format!("wave-select: no row `{}`", n.trim())); } ctx.request_repaint(); continue; }
                    if let Some(a) = l.strip_prefix("simsch-answer:") {
                        if let Some((i, p, _)) = self.s.sch_conflict.take() {
                            if a.trim() == "overwrite" { self.s.regen(i, true); } else { self.s.say(Sev::Warning, "schematic", format!("{} kept as edited", p.display())); }
                        }
                        ctx.request_repaint(); continue;
                    }
                    // G-06: "archive:<zip>" / "archive-runs:<zip>" = File > Archive Project with the dialog answered by <zip>
                    // G-07: "new-tb:<module>" = Sources > right-click > New Testbench for <module>
                    if let Some(m) = l.strip_prefix("new-tb:") { self.s.acts.push(Act::NewTestbench(m.trim().to_string())); ctx.request_repaint(); continue; }
                    if let Some(z) = l.strip_prefix("archive-runs:") { self.s.acts.push(Act::Archive(true, Some(PathBuf::from(z.trim())))); ctx.request_repaint(); continue; }
                    // G-09: "export-vivado:<folder>" = File > Export Project for Vivado with the dialog answered by <folder>
                    if let Some(z) = l.strip_prefix("export-vivado:") { self.s.acts.push(Act::ExportVivado(Some(PathBuf::from(z.trim())))); ctx.request_repaint(); continue; }
                    if let Some(z) = l.strip_prefix("archive:") { self.s.acts.push(Act::Archive(false, Some(PathBuf::from(z.trim())))); ctx.request_repaint(); continue; }
                    if let Some(j) = l.strip_prefix("simsch-jump:") { if let Some((f, n)) = j.rsplit_once(',') { self.s.acts.push(Act::Jump(f.trim().to_string(), n.trim().parse().unwrap_or(0))); } ctx.request_repaint(); continue; }
                    if let Some(cm) = l.strip_prefix("con:") { self.s.con.test_cmd(cm); ctx.request_repaint(); continue; }
                    // U-5: a page of the open Edit Project wizard (0 Name .. 4 Summary)
                    if let Some(v) = l.strip_prefix("ep_page=") { if let Ok(n) = v.trim().parse::<usize>() { self.s.ep.page = n.min(ui_editproj::PAGES.len() - 1); } ctx.request_repaint(); continue; }
                    if let Some(v) = l.strip_prefix("clock:") {
                        // GS-7 hook: set the clock period as if typed (the field is now in Edit Project; the hook writes at once, through save_xdc)
                        self.s.clock.test_cmd(v);
                        if let Ok((i, t)) = self.s.clock.apply(&self.s.proj) { if t != self.s.proj.docs[i].text { self.s.save_xdc(i, t); } }
                        ctx.request_repaint(); continue;
                    }
                    if let Some(v) = l.strip_prefix("bb:") { self.s.bread.test_cmd(v); ctx.request_repaint(); continue; }
                    if let Some(v) = l.strip_prefix("board:") { let m = self.s.board.map_of(&self.s.proj); if self.s.board.test_cmd(v, m.as_ref()) { let t = self.s.tools(); if let Err(e) = ui_board::start_run(&mut self.s.board, &ctx, &mut self.s.proj, t) { self.s.toast(Sev::Error, e); } } ctx.request_repaint(); continue; }
                    // tab:<board|welcome|waveform> makes that tab the active one of its pane (to check that the Serial Monitor follows Board Simulation)
            if let Some(t) = l.strip_prefix("tab:") { let tab = match t.trim() { "board" => Some(Tab::Board), "welcome" => Some(Tab::Welcome), "waveform" => Some(Tab::Waveform), _ => None }; if let Some(p) = tab.and_then(|x| self.dock.find_tab(&x)) { let _ = self.dock.set_active_tab(p); } ctx.request_repaint(); continue; }
            if let Some(t) = l.strip_prefix("theme:") { self.s.acts.push(Act::SetTheme(t.trim().to_string())); ctx.request_repaint(); continue; }
                    if let Some(t) = l.strip_prefix("text:") { let t = t.to_string(); ctx.input_mut(|i| i.events.push(egui::Event::Text(t))); continue; }
                    let mut m = egui::Modifiers::NONE; let mut key = None;
                    for part in l.trim().split('+') { match part.to_ascii_lowercase().as_str() { "ctrl" => m = m | egui::Modifiers::COMMAND, "shift" => m = m | egui::Modifiers::SHIFT, "alt" => m = m | egui::Modifiers::ALT, k => { let n = if k.len() <= 3 { k.to_ascii_uppercase() } else { let mut c = k.chars(); c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default() }; key = egui::Key::from_name(&n) } } }
                    if let Some(k) = key { ctx.input_mut(|i| { for pressed in [true, false] { i.events.push(egui::Event::Key { key: k, physical_key: Some(k), pressed, repeat: false, modifiers: m }); } }); }
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(hook_ms()));
        }
        // global shortcuts
        let con_find = self.s.out_tab == OutTab::Consoles && self.s.con.wants_find(ctx.input(|i| i.pointer.hover_pos()));
        let m = ctx.input_mut(|i| {
            let mut v: Vec<Act> = vec![];
            if i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::S) { v.push(Act::SaveAll); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::S) { v.push(Act::Save); }
            if i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::F) { v.push(Act::FindAll); }
            if i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::P) { v.push(Act::Commands); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::G) { v.push(Act::GoTo); }
            if !con_find && i.consume_key(egui::Modifiers::COMMAND, egui::Key::F) { v.push(Act::Find(false)); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::H) { v.push(Act::Find(true)); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::N) { v.push(Act::NewProject); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::T) { v.push(Act::Templates); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::O) { v.push(Act::OpenProjectDlg); }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::F5) { v.push(Act::Run(Step::Sim)); }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::F6) { v.push(Act::Run(Step::Synth)); }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::F7) { v.push(Act::Run(Step::Impl)); }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::F8) { v.push(Act::Run(Step::Bit)); }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::F11) { v.push(Act::ToggleFull); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::F1) { v.push(Act::ToggleRibbon); }
            if i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::M) { v.push(Act::MaxPane(None)); }
            if i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::ALT, egui::Key::B) { v.push(Act::ToggleDock(docks::Side::Right)); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::B) { v.push(Act::ToggleDock(docks::Side::Left)); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::J) { v.push(Act::ToggleDock(docks::Side::Bottom)); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Backslash) { v.push(Act::ToggleSplit); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Num0) { v.push(Act::FontReset); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Plus) || i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Plus) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Equals) { v.push(Act::FontStep(1.0)); }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Minus) { v.push(Act::FontStep(-1.0)); }
            v
        });
        self.s.acts.extend(m);
        let p = self.s.p;
        let frame = |fill: Color32, m: Margin| egui::Frame::new().fill(fill).inner_margin(m);
        egui::Panel::top("titlebar").frame(frame(p.raised, Margin::ZERO).stroke(Stroke::new(1.0, p.border))).show(ui, |ui| self.top_bar(ui));
        if self.s.cfg.full_menu { egui::Panel::top("menu").frame(frame(p.raised, Margin::symmetric(8, 2))).show(ui, |ui| self.menu(ui)); }
        match self.s.cfg.bar {
            1 => { egui::Panel::top("tools").frame(frame(p.raised, Margin::symmetric(8, 3)).stroke(Stroke::new(1.0, p.border))).show(ui, |ui| self.toolbar(ui)); }
            2 => { let r = egui::Panel::top("ribbon").frame(frame(p.raised, Margin::symmetric(8, 3)).stroke(Stroke::new(1.0, p.border))).show(ui, |ui| self.ribbon(ui)); self.s.ribbon_h = r.response.rect.height(); }
            _ => {}
        }
        egui::Panel::bottom("status").exact_size(26.0).frame(frame(p.raised, Margin::symmetric(0, 0)).stroke(Stroke::new(1.0, p.border))).show(ui, |ui| self.status_bar(ui));
        // collapsed panes: a slim strip at their edge (titles rotated on the side strips)
        let mut strip_acts: Vec<(docks::Side, docks::StripAct)> = vec![];
        {
            let sc = docks::StripColors { bg: p.panel, border: p.border, text: p.text, dim: p.dim, hover: p.hover, accent: p.accent };
            if self.s.one_pane {
                let all: Vec<(docks::Side, usize, Tab)> = [docks::Side::Left, docks::Side::Bottom, docks::Side::Right].into_iter().filter(|s| self.docks.slot(*s).collapsed).flat_map(|s| self.docks.tabs(s).into_iter().enumerate().map(move |(i, t)| (s, i, t))).collect();
                egui::Panel::bottom("phone_bar").exact_size(PHONE_BAR_H).frame(egui::Frame::new()).show(ui, |ui| {
                    if let Some(a) = phone_bar(ui, &p, &all.iter().map(|x| x.2).collect::<Vec<_>>(), self.overlay.and_then(|o| all.iter().position(|x| (x.0, x.1) == o))) {
                        match a { Some(k) => strip_acts.push((all[k].0, docks::StripAct::Overlay(all[k].1))), None => self.overlay = None }
                    }
                });
            }
            for side in docks::Side::ALL {
                if !self.docks.slot(side).collapsed || self.s.one_pane { continue; }
                let titles: Vec<String> = self.docks.tabs(side).iter().map(tab_title).collect();
                let open = match self.overlay { Some((s, i)) if s == side => Some(i), _ => None };
                let panel = match side { docks::Side::Left => egui::Panel::left("strip_left"), docks::Side::Right => egui::Panel::right("strip_right"), docks::Side::Bottom => egui::Panel::bottom("strip_bottom") };
                panel.exact_size(docks::STRIP).frame(egui::Frame::new()).show(ui, |ui| { let a = docks::strip(ui, side, &titles, &sc, open); if a != docks::StripAct::None { strip_acts.push((side, a)); } });
            }
        }
        egui::CentralPanel::default().frame(frame(p.window, Margin::ZERO)).show(ui, |ui| self.dock_ui(ui));
        // egui_dock shows an open-hand cursor over every tab (they are draggable); show the normal pointing hand instead, keep the closed hand while dragging
        ctx.output_mut(|o| if o.cursor_icon == egui::CursorIcon::Grab { o.cursor_icon = egui::CursorIcon::PointingHand; });
        self.sync_serial_tab();
        self.after_dock_frame(&ctx);
        self.dock_controls(&ctx, strip_acts);
        self.ribbon_overlay(&ctx);
        if self.s.settings_dirty && !self.s.win_settings && self.last_save.elapsed().as_secs_f32() > 0.8 { self.s.cfg.save(); self.s.settings_dirty = false; }
        edge_resize(&ctx, self.hwnd);
        // U-8a: an action that shows another tab (a jump to a source line, Show in editor, ...) restores the panes first
        let shown = self.s.maxed.map(|_| self.active_tabs());
        self.handle(&ctx);
        if let Some(b) = shown { if self.s.maxed.is_some() && self.active_tabs() != b { self.restore_panes(); } }
        self.windows(&ctx);
        // closing with unsaved edits: "Save changes?" first (before the Lab PC reminder); a minimized window is shown again, else the question is not seen
        let closing_now = ctx.input(|i| i.viewport().close_requested()) && !self.ask_before_close(&ctx);
        // Lab PC mode: who is at the PC (at launch), and the reminder when the window is closed with a project still on the PC
        if self.s.cfg.lab_pc_mode {
            if !self.s.labpc.asked && self.frames >= 2 {
                if let Some(ids) = test_hook("SIMILERA_LABPC_IDS") { self.s.labpc.ids = similera_core::lab::student_norm(&ids).unwrap_or_default(); self.s.labpc.asked = true; }
                else {
                    if self.s.labpc.leftovers.is_empty() && self.frames == 2 {
                        self.s.labpc.leftovers = self.s.cfg.recent.iter().map(PathBuf::from).filter(|d| d.join("similera.proj").fs_is_file()).map(|d| (d, false)).collect();
                    }
                    let p = self.s.p;
                    match labpc::start_dialog(&ctx, &p, &mut self.s.labpc) {
                        labpc::Out::DeleteLeftovers(v) => self.delete_leftovers(&v),
                        labpc::Out::Started => { self.s.lab.poke(); self.s.acts.push(Act::Lab); }
                        _ => {}
                    }
                }
            }
            let project_open = self.s.proj.dir.join("similera.proj").fs_is_file();
            if closing_now && project_open && !self.s.labpc.exit_ok { vcmd(&ctx, egui::ViewportCommand::CancelClose); self.s.labpc.exit_ask = true; }
            if self.s.labpc.exit_ask {
                let (p, name) = (self.s.p, self.s.proj.name.clone());
                match labpc::exit_dialog(&ctx, &p, &mut self.s.labpc, &name) {
                    labpc::Out::ExitSave => { self.s.acts.push(Act::Lab); self.s.toast(Sev::Info, "Save for later is at the end of the Lab panel"); }
                    labpc::Out::ExitAnyway => vcmd(&ctx, egui::ViewportCommand::Close),
                    _ => {}
                }
            }
        }
        // persist the dock layout (when it changes, at most every 2 s, and when the window closes) and, for tests, a state dump
        let closing = ctx.input(|i| i.viewport().close_requested());
        if self.dock_dirty > 0 { self.dock_dirty -= 1; ctx.request_repaint(); }
        if self.dock_dirty == 0 && (closing || self.last_save.elapsed().as_secs_f32() > 2.0) {
            self.save_layout();
            if closing { self.s.cfg.save(); }
            self.last_save = Instant::now();
        }
        if let Some(f) = &self.state_file {
            if self.last_state_at.elapsed().as_millis() > 100 {
                let t = self.s.state_text(&self.dock);
                if t != self.last_state { let _ = similera_core::fsx::write(f, &t); self.last_state = t; }
                self.last_state_at = Instant::now();
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(hook_ms()));
        }
    }
}

/// The desktop program (`desktop.rs` calls it): the window, the panic record and the app.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_desktop() -> eframe::Result {
    // B2-09 (author 2026-12-19): no Windows error box from SIMILERA or the tools it starts; errors are shown in Messages
    similera_core::winerr::quiet_system_errors();
    // B2-09: an internal error (a panic) is written to the settings folder and shown in Messages at the next start (APP-001), since a GUI
    // program has no console that would show it
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
        let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "an internal error".into());
        // only the window's thread ends the program; a worker thread's panic ends just that job
        if std::thread::current().name() == Some("main") { crash_record(&format!("internal error{place}: {what}")); }
        prev(info);
    }));
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_decorations(false).with_title(match test_hook("SIMILERA_TITLE_SUFFIX") { Some(s) => format!("{} {} {}", similera_core::PRODUCT, env!("CARGO_PKG_VERSION"), s), None => format!("{} {}", similera_core::PRODUCT, env!("CARGO_PKG_VERSION")) }).with_position([24.0, 12.0]).with_inner_size([1280.0, 740.0]).with_min_inner_size([640.0, 420.0]).with_icon(app_icon()),
        ..Default::default()
    };
    let r = eframe::run_native("SIMILERA", opts, Box::new(|cc| Ok(create_app(cc))));
    // the window could not be opened (no OpenGL 2.0, ...): recorded, shown at the next start that opens a window
    if let Err(e) = &r { crash_record(&format!("the window could not be opened: {e}")); }
    r
}

/// The app as the desktop window and the browser canvas (SIMILERA Web, `similera-web`) both start it: settings, fonts, theme, layout.
pub fn create_app(cc: &eframe::CreationContext<'_>) -> Box<dyn eframe::App> {
        let cfg = Config::load();
        let fonts_applied = theme::install_fonts(&cc.egui_ctx, &fonts::Choice::of(&cfg));
        let note = fonts_applied.note.clone();
        fonts::sync_log_scale(&cfg);
        let p = theme::palette_by_id(&cfg.theme);
        theme::apply(&cc.egui_ctx, &p);
        export::link_clipboard(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        lab1::install_image_decoder(&cc.egui_ctx);
        cc.egui_ctx.set_zoom_factor(cfg.ui_scale);
        let mut s = Shell::new(cfg, p, note);
        // GS-16: a saved editor font that cannot be loaded gives the built-in font, the Warning FNT-001 and a toast (never a panic)
        if let Some(r) = fonts_applied.fallback { let t = s.stamp(); s.msgs.push(messages::from_code("FNT-001", "font", fonts::fallback_text(&r), &t)); s.toast(Sev::Warning, "The chosen editor font could not be loaded: using the built-in font"); }
        s.logo = load_logo(&cc.egui_ctx);
        s.logo_full = load_logo_full(&cc.egui_ctx);
        s.logo_wm = load_logo_wm(&cc.egui_ctx);
        let loaded = if test_hook("SIMILERA_DEMO").is_some() { None } else { load_layout(s.proj.docs.len(), &s.proj.dir.display().to_string()) };
        let first_run = loaded.is_none();
        if !first_run { s.mode = saved_mode(); }
        let (mut dock, docks0) = loaded.unwrap_or_else(fresh_layout);
        let mut app = App { pin_applied: None, hold_mods: None, raw_pending: vec![], was_max: false, timer: None, hwnd: 0, dock: DockState::new(vec![]), s, demo: test_hook("SIMILERA_DEMO").unwrap_or_default(), frames: 0, last_layout: String::new(), last_save: Instant::now(), last_state: String::new(), last_state_at: Instant::now(), state_file: test_hook("SIMILERA_STATE"), inject: test_hook("SIMILERA_INJECT"), docks: docks0, phone_folded: vec![], overlay: None, dock_rect: Rect::ZERO, dock_dirty: 0, step_help_frame: 0, first_run_checked: false };
        if first_run { let top = app.s.proj.top_doc().unwrap_or(0); if !app.s.proj.docs.is_empty() { app.s.open_doc(&mut dock, top); } }
        app.dock = dock;
        app.bread_at_open();
        // B2-09: what the last run recorded before it closed unexpectedly (APP-001)
        if let Some(text) = crash_take() { let t = app.s.stamp(); app.s.msgs.push(messages::from_code("APP-001", "similera", text, &t)); app.s.toast(Sev::Warning, "SIMILERA closed unexpectedly last time: see Messages"); }
        Box::new(app)
}

/// B2-09: the file a crash or a failed start is written to (settings folder); read and renamed at the next start.
fn crash_file() -> PathBuf { config::dir().join("last-crash.txt") }

/// Appends one record (time, version, text) to `last-crash.txt`; never fails loudly.
fn crash_record(text: &str) {
    let _ = similera_core::fsx::create_dir_all(config::dir());
    let line = format!("{} {} {}: {text}\n", similera_core::timeutil::now().iso(), similera_core::PRODUCT, similera_core::VERSION);
    if let Ok(mut f) = similera_core::fsx::OpenOptions::new().create(true).append(true).open(crash_file()) { use std::io::Write; let _ = f.write_all(line.as_bytes()); }
}

/// The text of the last crash record, if any; the file is kept as `crash-<time>.txt` so it is shown once.
fn crash_take() -> Option<String> {
    let f = crash_file();
    let text = similera_core::fsx::read_to_string(&f).ok().filter(|t| !t.trim().is_empty())?;
    let keep = config::dir().join(format!("crash-{}.txt", similera_core::timeutil::now().iso().replace([':', '-'], "").replace('T', "-")));
    if similera_core::fsx::rename(&f, &keep).is_err() { let _ = similera_core::fsx::remove_file(&f); }
    let last = text.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("").to_string();
    Some(format!("{last} (record kept as {})", keep.display()))
}

#[cfg(test)]
mod ribbon_tests {
    //! U-2 + U-3a: the ribbon's tabs follow the flow, every button maps to an Act, and Board Sim's Simulate shows the pane and starts a run.
    use super::*;
    use std::mem::discriminant;
    use ui_board::BoardCmd as B;

    fn all() -> Vec<(usize, &'static str, RItem)> {
        (0..RIBBON_TABS.len()).flat_map(|t| ribbon_groups(t).into_iter().flat_map(move |g| { let title = g.title; g.items.into_iter().map(move |it| (t, title, it)) })).collect()
    }
    fn led4() -> Project { Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/led4")).expect("led4 fixture loads") }

    /// A pinned window that covers the whole screen would hide every window opened from the taskbar (2026-12-26).
    #[test]
    fn a_maximized_or_full_screen_window_is_never_kept_on_top() {
        assert!(pin_wanted(true, false, false));
        assert!(!pin_wanted(true, true, false) && !pin_wanted(true, false, true) && !pin_wanted(false, false, false));
    }

    #[test]
    fn u3_ribbon_tabs_are_in_flow_order() {
        assert_eq!(RIBBON_TABS, ["Home", "Simulation", "Board Sim", "RTL Analysis", "Synthesis", "Implementation", "Program and Debug", "View"]);
        // each step tab starts with its step's run command
        let first = |t: usize| ribbon_groups(t)[0].items[0].cmd;
        assert_eq!([first(1), first(2), first(3), first(4), first(5), first(6)], [Rc::Sim, Rc::Board(B::Simulate), Rc::Lint, Rc::Synth, Rc::Impl, Rc::Bit]);
        // Home's Build group: the whole flow in order, then Stop (the Flow tab is gone)
        let home = ribbon_groups(0);
        let build = home.iter().find(|g| g.title == "Build").expect("Home has a Build group");
        assert_eq!(build.items.iter().map(|i| i.cmd).collect::<Vec<_>>(), vec![Rc::Sim, Rc::BoardSim, Rc::Synth, Rc::Impl, Rc::Bit, Rc::Program, Rc::Stop]);
        // review W2: a command has the same name in every tab
        for (_, _, a) in all() { for (_, _, b) in all() { if a.cmd == b.cmd && a.cmd != Rc::Reports { assert_eq!(a.label, b.label); } } }
        // Coverage and Cause under RTL Analysis, Memory under Simulation (the author's placement, 2026-12-10)
        let tab_of = |c: Rc| all().into_iter().filter(|x| x.2.cmd == c).map(|x| x.0).collect::<Vec<_>>();
        assert_eq!((tab_of(Rc::Cov), tab_of(Rc::Cause), tab_of(Rc::Mem)), (vec![3], vec![3], vec![1]));
        // the rule: a command is at most in its step's tab and in Home. View holds the panels; Reports serves Synthesis and Implementation,
        // Pin Assignment Implementation and Board Sim.
        let mut seen: Vec<(Rc, usize)> = vec![];
        for (t, _, it) in all() { if t != 0 && t != 7 && !seen.contains(&(it.cmd, t)) { seen.push((it.cmd, t)); } }
        for (c, _) in &seen {
            let tabs: Vec<usize> = seen.iter().filter(|s| s.0 == *c).map(|s| s.1).collect();
            if tabs.len() > 1 { assert!((*c == Rc::Reports && tabs == vec![4, 5]) || (*c == Rc::Pins && tabs == vec![2, 5]), "{c:?} is in tabs {tabs:?}"); }
        }
        // no label twice in a tab
        for t in 0..RIBBON_TABS.len() {
            let l: Vec<&str> = all().into_iter().filter(|x| x.0 == t).map(|x| x.2.label).collect();
            for (i, a) in l.iter().enumerate() { assert!(!l[i + 1..].contains(a), "{a} twice in {}", RIBBON_TABS[t]); }
        }
    }

    #[test]
    fn u3_every_ribbon_button_maps_to_an_act() {
        let acts: Vec<(Rc, Act)> = all().into_iter().map(|(_, _, it)| (it.cmd, rc_act(it.cmd, "led4"))).collect();
        let has = |a: &Act| acts.iter().any(|(_, b)| discriminant(b) == discriminant(a));
        // every action the merge added has a ribbon place (U-3a)
        let merged = [Act::Fsm, Act::Mem, Act::Timing, Act::Cov, Act::Cause, Act::Device, Act::Archive(false, None), Act::ExportVivado(None), Act::WaveCompareVcd(false), Act::CheckEnv, Act::NewTestbench(String::new())];
        for (i, a) in merged.iter().enumerate() { assert!(has(a), "merged action {i} has no ribbon button"); }
        for a in [Act::Lint, Act::Schematic, Act::SimNet(None), Act::Pins, Act::Hardware, Act::ShowReports, Act::ShowOutput(OutTab::Messages), Act::Templates, Act::Stop] { assert!(has(&a)); }
        for s in [Step::Sim, Step::Vwf, Step::Synth, Step::Impl, Step::Bit] { assert!(acts.iter().any(|(_, a)| matches!(a, Act::Run(x) if *x == s)), "{}", s.title()); }
        assert!(acts.iter().any(|(_, a)| matches!(a, Act::ShowOutput(OutTab::Consoles))));
        assert!(matches!(rc_act(Rc::NewTb, "led4"), Act::NewTestbench(m) if m == "led4"), "New Testbench is for the top module");
        // the Board Sim buttons go through Act::BoardCmd unchanged, and no other button does
        for (c, a) in &acts { match c { Rc::Board(b) => assert!(matches!(a, Act::BoardCmd(x) if x == b)), _ => assert!(!matches!(a, Act::BoardCmd(_)), "{c:?}") } }
        // every command of the shared list has a button
        let p = led4();
        let mut st = ui_board::State::default();
        let m = st.map_of(&p);
        for c in ui_board::board_commands(&st, &p, m.as_ref()) { assert!(acts.iter().any(|(r, _)| *r == Rc::Board(c.cmd)), "{:?} has no button", c.cmd); }
        // labels and tips (the Board Sim tips come from the shared list); the F keys in the run tips
        for (_, _, it) in all() { assert!(!it.label.is_empty()); assert!(matches!(it.cmd, Rc::Board(_)) || !it.tip.is_empty(), "{}", it.label); }
        for (c, k) in [(Rc::Sim, "(F5)"), (Rc::Synth, "(F6)"), (Rc::Impl, "(F7)"), (Rc::Bit, "(F8)")] {
            for (_, _, it) in all().into_iter().filter(|x| x.2.cmd == c) { assert!(it.tip.contains(k), "{}: {}", it.label, it.tip); }
        }
    }

    #[test]
    fn u2_simulate_from_ribbon_opens_pane_and_starts_run() {
        let it = ribbon_groups(2)[0].items[0];
        assert_eq!((it.cmd, it.label), (Rc::Board(B::Simulate), "Simulate"));
        assert!(matches!(rc_act(it.cmd, ""), Act::BoardCmd(B::Simulate)));
        // the shell shows the pane first (only the Serial Monitor has its own tab) ...
        assert!(board_cmd_shows(B::Simulate) == Some(Tab::Board) && board_cmd_shows(B::Live) == Some(Tab::Board) && board_cmd_shows(B::Serial).is_none());
        // ... and gives Out::run to start_run (board_out)
        let mut st = ui_board::State::default();
        assert!(ui_board::board_cmd(&mut st, B::Simulate).run && !st.sim.want_live && !st.sim.want_build);
        assert!(ui_board::board_cmd(&mut st, B::Live).run && st.sim.want_live);
        st.sim.want_live = false;
        assert!(ui_board::board_cmd(&mut st, B::Build).run && st.sim.want_build);
        st.sim.want_build = false;
        assert!(!ui_board::board_cmd(&mut st, B::Keyboard).run && st.sim.keys != ui_board::State::default().sim.keys, "a toggle, no run");
        assert!(ui_board::board_cmd(&mut st, B::Serial).open_serial);
        // with the bundle: the run starts on a copy of led4
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped the run: SIMILERA_BUNDLE not set"); return };
        let work = std::env::temp_dir().join(format!("similera-u2-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&work); similera_core::fsx::create_dir_all(&work).unwrap();
        let from = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/led4");
        for e in similera_core::fsx::read_dir(&from).unwrap().flatten() { if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), work.join(e.file_name())).unwrap(); } }
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = ui_board::State::default();
        st.load_for_part(&proj.part);
        let o = ui_board::board_cmd(&mut st, B::Simulate);
        assert!(o.run);
        ui_board::start_run(&mut st, &ctx, &mut proj, similera_core::bundle::Tools::from_bundle(Path::new(&b))).expect("the run starts");
        assert!(st.sim.running(), "running");
        st.sim.stop();
        std::thread::sleep(std::time::Duration::from_secs(2));   // the cancelled job ends; its folder is removed after
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    #[test]
    fn long_names_of_big_buttons_take_two_lines() {
        assert_eq!([two_lines("Run Implementation"), two_lines("Stop"), two_lines("Replay"), two_lines("Open in Waveform"), two_lines("Implementation")],
            [("Run", "Implementation"), ("Stop", ""), ("Replay", ""), ("Open in", "Waveform"), ("Implementation", "")]);
    }

    #[test]
    fn u2_narrow_ribbon_folds_groups_to_drop_downs_run_groups_last() {
        let (f, d, k) = ([100.0, 100.0, 100.0], [60.0, 60.0, 60.0], [1, 1, 1]);
        assert_eq!(collapse_plan(&f, &d, &k, 400.0), vec![false, false, false]);
        assert_eq!(collapse_plan(&f, &d, &k, 260.0), vec![false, false, true]);
        assert_eq!(collapse_plan(&f, &d, &k, 220.0), vec![false, true, true]);
        assert_eq!(collapse_plan(&f, &d, &k, 219.0), vec![true, true, true]);
        assert_eq!(collapse_plan(&f, &d, &k, 10.0), vec![true, true, true], "all folded; the body then scrolls");
        // a run group folds last
        assert_eq!(collapse_plan(&f, &d, &[1, 3, 1], 220.0), vec![true, false, true]);
        // a wide group folds, and then a narrow one that fits again opens (Home at 1024 px and 125 %: Project folds, Build, Edit and Tools stay)
        assert_eq!(collapse_plan(&[400.0, 300.0, 110.0, 200.0], &[80.0, 80.0, 70.0, 80.0], &[1, 3, 1, 1], 800.0), vec![true, false, false, false]);
        // Home and Board Sim keep their run groups longest
        for t in [0, 2] { assert!(ribbon_groups(t).iter().any(|g| g.keep == 3), "{}", RIBBON_TABS[t]); }
    }
}

#[cfg(test)]
mod settings_tests {
    //! U-4a: Settings has a Project page (similera.proj) and Application pages (gui.cfg); each opener reaches its page.
    use super::*;

    #[test]
    fn u4_settings_opens_requested_section() {
        // the Flow Navigator's Edit Project and Project Settings, the menu's Project Settings, the U-1 jump to Device packs
        assert_eq!(settings_target(Some(Section::Project), Section::Editor), Section::Project);
        assert_eq!(settings_target(Some(Section::DevicePacks), Section::Project), Section::DevicePacks);
        // the menu, ribbon and toolbar Settings: Application, at its last page (General after the Project page)
        assert!(matches!(rc_act(Rc::Settings, ""), Act::Settings(None)));
        assert_eq!(settings_target(None, Section::Editor), Section::Editor);
        assert_eq!(settings_target(None, Section::Project), Section::General);
        // the page kept in egui's memory as an index
        for s in Section::ALL { assert_eq!(Section::from_index(s.index()), s); }
        assert_eq!(Section::from_index(99), Section::General);
        assert_eq!(Section::APP.to_vec(), Section::ALL[1..].to_vec(), "Application: every page but Project, in order");
        // the inject line settings_cat=: names, and the numbers older window-check scripts use (5 Flow, 7 Device packs, 8 Device data)
        let parsed: Vec<Option<Section>> = ["project", "Device packs", "tools", "flow", "5", "7", "8", "2", "x"].iter().map(|s| Section::parse(s)).collect();
        assert_eq!(parsed, vec![Some(Section::Project), Some(Section::DevicePacks), Some(Section::Tools), Some(Section::Flow), Some(Section::Flow), Some(Section::DevicePacks), Some(Section::DeviceData), Some(Section::Editor), None]);
        // each page says where it saves
        assert!(Section::Project.saved_in().contains("similera.proj"));
        for s in [Section::General, Section::Appearance, Section::Editor, Section::Waveform, Section::Tools, Section::Flow] { assert!(s.saved_in().contains("gui.cfg"), "{s:?}"); }
        assert!(Section::DeviceData.saved_in().contains("data folder"));
    }

    /// U-4a1: every item of the category list has an icon, no two the same, and the list draws one icon shape per item before its name.
    #[test]
    fn u4a1_every_settings_item_has_an_icon_and_they_differ() {
        let icons: Vec<Icon> = Section::ALL.iter().map(|s| s.icon()).collect();
        for (i, a) in icons.iter().enumerate() { assert!(!icons[i + 1..].contains(a), "{:?} shares its icon", Section::ALL[i]); }
        // drawn: each name starts right of its icon, and the longest name fits in the item
        let ctx = egui::Context::default();
        let p = theme::palette(true);
        let mut sec = Section::Flow;
        let mut o = ctx.run_ui(egui::RawInput::default(), |ui| settings_cats(ui, &p, &mut sec, "led4", None));
        o.textures_delta.clear();
        // (the text's position, and its visual width: the visual left edge moves with each first glyph's side bearing)
        let texts: Vec<(String, egui::Rect)> = o.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some((t.galley.text().to_string(), egui::Rect::from_min_size(t.pos, t.visual_bounding_rect().size()))) } else { None }).collect();
        for s in Section::APP {
            let (_, r) = texts.iter().find(|(t, _)| t == s.title()).unwrap_or_else(|| panic!("{} drawn", s.title()));
            assert!(r.width() + 30.0 <= SETTINGS_ITEM_W, "{} ({:.0} px) fits", s.title(), r.width());
        }
        let xs: Vec<f32> = Section::APP.iter().map(|s| texts.iter().find(|(t, _)| t == s.title()).unwrap().1.left()).collect();
        assert!(xs.iter().all(|x| (x - xs[0]).abs() < 0.5), "the names line up: {xs:?}");
    }

    #[test]
    fn u4_project_section_greyed_without_project() {
        let led4 = Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/led4")).unwrap();
        assert_eq!(project_disabled_reason(&led4), None);
        // the placeholder of Shell::new when no project could be opened or created: no similera.proj
        let none = Project { name: "empty".into(), dir: std::env::temp_dir().join(format!("similera-u4-none-{}", std::process::id())), part: project::PARTS[0].into(), top: String::new(), format: 0, extra: vec![], docs: vec![] };
        let why = project_disabled_reason(&none).expect("greyed out");
        assert!(why.starts_with("No project is open"), "{why}");
        // the category list: the project's item is disabled, every Application item enabled; with a project, all enabled
        let draw = |reason: Option<&str>| {
            let ctx = egui::Context::default();
            let p = theme::palette(true);
            let mut sec = Section::General;
            let mut o = ctx.run_ui(egui::RawInput::default(), |ui| settings_cats(ui, &p, &mut sec, "led4", reason));
            o.textures_delta.clear();
            ctx.data(|d| d.get_temp::<Vec<(String, bool)>>(egui::Id::new("settings_cats"))).unwrap_or_default()
        };
        let off = draw(Some(why));
        assert_eq!(off.len(), Section::ALL.len(), "{off:?}");
        assert_eq!(off[0], ("led4".to_string(), false));
        assert!(off[1..].iter().all(|(_, e)| *e), "{off:?}");
        let on = draw(None);
        assert!(on.iter().all(|(_, e)| *e), "{on:?}");
        assert_eq!(on.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), vec!["led4", "General", "Appearance", "Editor", "Waveform", "Tools and paths", "Flow", "New project", "Device packs", "Device data", "Advanced"]);
    }
}

#[cfg(test)]
mod step_help_tests {
    //! GS-12: every stage row of the Flow Navigator has an "Explain this step" text, and every text belongs to a row.
    use super::*;

    #[test]
    fn every_stage_label_maps_to_an_entry_and_every_entry_to_a_label() {
        let labels = ["Run Simulation", "Waveform Simulation", "Check Design (Lint)", "Run Synthesis", "Run Implementation", "Generate Bitstream", "Program Device"];
        let keys: Vec<&str> = labels.iter().map(|l| step_key_of_label(l).unwrap_or_else(|| panic!("no key for {l}"))).collect();
        for k in similera_core::steps::KEYS { assert!(keys.contains(&k), "entry {k} has no Flow Navigator row"); }
        for k in &keys { assert!(similera_core::steps::info(k).is_some(), "row key {k} has no text"); }
        // the flow's own step titles are the row labels, so a renamed step cannot lose its text silently
        for s in [Step::Sim, Step::Vwf, Step::Synth, Step::Impl, Step::Bit] { assert!(labels.contains(&s.title()), "{}", s.title()); }
        assert_eq!(step_key_of_label("Reports"), None);
    }
}

#[cfg(test)]
mod esc_window_tests {
    //! Esc closes the floating windows that start their frame with `esc_top(ctx, title)`. egui 0.38 gives `Window::new(title)` a unique id, so
    //! the title-based layer id of `esc_top` matches only when the window is given `.id(egui::Id::new(title))` (all eight windows are).
    use super::*;

    fn run(with_id: bool) -> bool {
        // returns true when the window was still open after an Escape key press
        let ctx = egui::Context::default();
        let mut open_state = true;
        let mut t = 0.0f64;
        for i in 0..8 {
            t += 0.05;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 500.0)));
            raw.time = Some(t);
            raw.focused = true;
            if i == 5 { raw.events.push(egui::Event::Key { key: egui::Key::Escape, physical_key: Some(egui::Key::Escape), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }); }
            let mut o = ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                if open_state {
                    let mut open = !crate::esc_top(&ctx, "Test window");
                    let mut w = egui::Window::new("Test window");
                    if with_id { w = w.id(egui::Id::new("Test window")); }
                    w.open(&mut open).show(&ctx, |ui| { ui.label("x"); });
                    open_state = open;
                }
            });
            o.textures_delta.clear();
        }
        open_state
    }

    #[test]
    fn esc_closes_a_window_with_a_fixed_id() { assert!(!run(true), "the window did not close on Escape"); }

    #[test]
    fn esc_top_does_not_match_a_window_without_a_fixed_id() { assert!(run(false), "if this fails, esc_top works without .id() and the fixed ids are no longer needed"); }
}

#[cfg(test)]
mod split_layout_tests {
    //! GS-15: loading saved layouts (old files, other projects, corrupt files) and the persisted split.
    use super::*;

    // egui_dock leaves hold infinite rectangles before the first frame; JSON writes them as null (the application saves only after a frame has drawn)
    fn finite(v: &mut serde_json::Value) { match v { serde_json::Value::Array(a) => for x in a { if x.is_null() { *x = serde_json::json!(0.0); } else { finite(x); } }, serde_json::Value::Object(o) => for (k, x) in o { if x.is_null() && (k == "x" || k == "y") { *x = serde_json::json!(0.0); } else { finite(x); } }, _ => {} } }
    fn json<T: Serialize>(t: &T) -> String { let mut v: serde_json::Value = serde_json::to_value(t).unwrap(); finite(&mut v); v.to_string() }
    fn with_editors(n: usize) -> DockState<Tab> { let mut d = layout(); let p = d.find_tab(&Tab::Welcome).unwrap(); d.set_focused_node_and_surface(p.node_path()); for i in 0..n { d.push_to_focused_leaf(Tab::Editor(i)); } d }

    #[test]
    fn a_layout_with_a_split_survives_save_and_load() {
        let mut d = with_editors(1);
        docviews::split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        let saved = json(&docks::Saved { dock: d.clone(), docks: docks::Docks::default(), project: "C:/work/p".into(), mode: Default::default() });
        let (back, _) = parse_layout(&saved, 1, "C:/work/p").expect("loads");
        assert_eq!(docviews::central_leaves(&back), 2);
        assert!(back.find_tab(&Tab::EditorView(0, 1)).is_some() && back.find_tab(&Tab::Editor(0)).is_some());
    }

    #[test]
    fn old_layout_files_load_unchanged() {
        // a bare dock tree (before the collapsible panes), a Saved without the project key, a file with Editor(99) for a project of 3 documents
        let bare = json(&with_editors(1));
        assert!(parse_layout(&bare, 3, "C:/p").is_some());
        let no_project = format!("{{\"dock\":{}}}", bare);
        let (d, _) = parse_layout(&no_project, 3, "C:/p").expect("a Saved without a project key");
        assert!(d.find_tab(&Tab::Editor(0)).is_some());
        let mut e99 = with_editors(1); { let p = e99.find_tab(&Tab::Welcome).unwrap(); e99.set_focused_node_and_surface(p.node_path()); e99.push_to_focused_leaf(Tab::Editor(99)); }
        let (d, _) = parse_layout(&format!("{{\"dock\":{}}}", json(&e99)), 3, "C:/p").expect("loads");
        assert!(d.find_tab(&Tab::Editor(99)).is_none() && d.find_tab(&Tab::Editor(0)).is_some(), "the editor of a missing document is dropped, the others stay");
    }

    #[test]
    fn corrupt_and_invalid_layouts_give_the_default_and_never_panic() {
        assert!(parse_layout("{\"dock\": [", 1, "p").is_none(), "corrupt JSON");
        assert!(parse_layout("", 1, "p").is_none());
        assert!(parse_layout("null", 1, "p").is_none());
        // a tree with an empty leaf
        let mut d = with_editors(1);
        for (_, l) in d.iter_leaves_mut() { if l.tabs.contains(&Tab::Editor(0)) { l.tabs.clear(); } }
        assert!(parse_layout(&json(&d), 1, "p").is_none(), "an empty pane is invalid");
        // a layout without Output
        let mut d = with_editors(1); docks::remove_tabs(&mut d, &|t| *t == Tab::Output);
        assert!(parse_layout(&json(&d), 1, "p").is_none(), "a required pane is missing");
    }

    #[test]
    fn a_layout_saved_for_another_project_drops_its_editors_and_its_split() {
        let mut d = with_editors(2);
        docviews::split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        let saved = json(&docks::Saved { dock: d, docks: docks::Docks::default(), project: "C:/work/other".into(), mode: Default::default() });
        let (back, _) = parse_layout(&saved, 2, "C:/work/this").expect("loads");
        assert!(back.find_tab(&Tab::Editor(0)).is_none() && back.find_tab(&Tab::Editor(1)).is_none() && back.find_tab(&Tab::EditorView(0, 1)).is_none());
        assert_eq!(docviews::central_leaves(&back), 1, "one central pane");
        assert!(back.find_tab(&Tab::Welcome).is_some() && back.find_tab(&Tab::Waveform).is_some(), "the central tabs that are not editors stay");
    }
}

#[cfg(test)]
mod schem_tab_tests {
    //! GS-6p: the schematic is a central, splittable tab; it survives saved layouts and a split; its jump request reaches the editor through Act::JumpKeep.
    use super::*;

    // egui_dock leaves hold infinite rectangles before the first frame; JSON writes them as null (only the x and y of a rectangle: other nulls, e.g. an unset option, stay)
    fn finite(v: &mut serde_json::Value) { match v { serde_json::Value::Array(a) => for x in a { finite(x); }, serde_json::Value::Object(o) => for (k, x) in o { if x.is_null() && (k == "x" || k == "y") { *x = serde_json::json!(0.0); } else { finite(x); } }, _ => {} } }
    fn json<T: Serialize>(t: &T) -> String { let mut v: serde_json::Value = serde_json::to_value(t).unwrap(); finite(&mut v); v.to_string() }
    fn with_tabs(editors: usize) -> DockState<Tab> {
        let mut d = layout(); let p = d.find_tab(&Tab::Welcome).unwrap(); d.set_focused_node_and_surface(p.node_path());
        for i in 0..editors { d.push_to_focused_leaf(Tab::Editor(i)); }
        d.push_to_focused_leaf(Tab::Schematic); d
    }

    #[test]
    fn the_schematic_is_a_central_splittable_tab_as_wide_as_the_waveform() {
        assert!(docviews::is_central(&Tab::Schematic) && docviews::can_split(&Tab::Schematic));
        assert_eq!(docviews::min_width(&Tab::Schematic), docviews::min_width(&Tab::Waveform));
        assert!(slot_of(&Tab::Schematic).is_none(), "not a side pane tab");
    }

    #[test]
    fn a_split_with_the_schematic_beside_a_source_survives_save_and_load() {
        let mut d = with_tabs(1);
        docviews::split(&mut d, Tab::Schematic, true, f32::NAN, None).expect("the schematic can be split off");
        assert_eq!(docviews::central_leaves(&d), 2);
        let saved = json(&docks::Saved { dock: d, docks: docks::Docks::default(), project: "C:/work/p".into(), mode: Default::default() });
        let (back, _) = parse_layout(&saved, 1, "C:/work/p").expect("loads");
        assert_eq!(docviews::central_leaves(&back), 2);
        assert!(back.find_tab(&Tab::Schematic).is_some() && back.find_tab(&Tab::Editor(0)).is_some());
    }

    #[test]
    fn the_schematic_tab_stays_when_a_layout_of_another_project_drops_its_editors() {
        let d = with_tabs(2);
        let saved = json(&docks::Saved { dock: d, docks: docks::Docks::default(), project: "C:/work/other".into(), mode: Default::default() });
        let (back, _) = parse_layout(&saved, 2, "C:/work/this").expect("loads");
        assert!(back.find_tab(&Tab::Editor(0)).is_none(), "editors of the other project are dropped");
        assert!(back.find_tab(&Tab::Schematic).is_some(), "a tab that is not an editor stays");
    }

    #[test]
    fn closing_the_schematic_keeps_the_tree_valid_and_a_layout_without_it_loads() {
        let mut d = with_tabs(1);
        docviews::split(&mut d, Tab::Schematic, true, f32::NAN, None).unwrap();
        assert!(docviews::close_tab(&mut d, Tab::Schematic));
        assert!(d.find_tab(&Tab::Schematic).is_none());
        assert_eq!(docviews::central_leaves(&d), 1, "the emptied pane is gone");
        let saved = json(&docks::Saved { dock: d, docks: docks::Docks::default(), project: "p".into(), mode: Default::default() });
        assert!(parse_layout(&saved, 1, "p").is_some());
    }

    #[test]
    fn a_jump_of_the_schematic_becomes_the_same_act_as_a_click_in_messages() {
        let (acts, toast) = schem_requests(ui_schem::Out { jump: Some(("mini_alu.sv".to_string(), 14)), toast: Some("expanded".into()), probe: None, ..Default::default() });
        assert!(matches!(acts.as_slice(), [Act::JumpKeep(f, 14)] if f == "mini_alu.sv"));
        assert_eq!(toast.as_deref(), Some("expanded"));
        let (acts, toast) = schem_requests(ui_schem::Out::default());
        assert!(acts.is_empty() && toast.is_none());
    }

    #[test]
    fn a_probe_of_the_schematic_becomes_one_act_with_the_names_and_a_jump_keeps_its_own() {
        let (acts, _) = schem_requests(ui_schem::Out { jump: Some(("a.sv".to_string(), 3)), toast: None, probe: Some(vec!["acc".to_string(), "u_alu.result".to_string()]), ..Default::default() });
        assert_eq!(acts.len(), 2);
        assert!(matches!(&acts[0], Act::JumpKeep(f, 3) if f == "a.sv"));
        assert!(matches!(&acts[1], Act::SchemProbe(n) if n == &vec!["acc".to_string(), "u_alu.result".to_string()]));
    }
}

#[cfg(test)]
mod netcmp_tab_tests {
    //! GS-14 b2: the compare view of the post-synthesis functional simulation is a central, splittable tab that survives saved layouts.
    use super::*;

    fn finite(v: &mut serde_json::Value) { match v { serde_json::Value::Array(a) => for x in a { finite(x); }, serde_json::Value::Object(o) => for (k, x) in o { if x.is_null() && (k == "x" || k == "y") { *x = serde_json::json!(0.0); } else { finite(x); } }, _ => {} } }
    fn json<T: Serialize>(t: &T) -> String { let mut v: serde_json::Value = serde_json::to_value(t).unwrap(); finite(&mut v); v.to_string() }

    #[test]
    fn the_compare_tab_is_central_splittable_closeable_and_as_wide_as_the_waveform() {
        assert!(docviews::is_central(&Tab::NetCompare) && docviews::can_split(&Tab::NetCompare));
        assert_eq!(docviews::min_width(&Tab::NetCompare), docviews::min_width(&Tab::Waveform));
        assert!(slot_of(&Tab::NetCompare).is_none(), "not a side pane tab");
        assert_eq!(tab_title(&Tab::NetCompare), "Compare RTL vs netlist");
    }

    #[test]
    fn a_split_with_the_compare_tab_beside_a_source_survives_save_and_load() {
        let mut d = layout();
        let p = d.find_tab(&Tab::Welcome).unwrap(); d.set_focused_node_and_surface(p.node_path());
        d.push_to_focused_leaf(Tab::Editor(0));
        d.push_to_focused_leaf(Tab::NetCompare);
        docviews::split(&mut d, Tab::NetCompare, true, f32::NAN, None).expect("the compare tab can be split off");
        assert_eq!(docviews::central_leaves(&d), 2);
        let saved = json(&docks::Saved { dock: d, docks: docks::Docks::default(), project: "C:/work/p".into(), mode: Default::default() });
        let (back, _) = parse_layout(&saved, 1, "C:/work/p").expect("loads");
        assert_eq!(docviews::central_leaves(&back), 2);
        assert!(back.find_tab(&Tab::NetCompare).is_some() && back.find_tab(&Tab::Editor(0)).is_some());
    }
}

#[cfg(test)]
mod max_pane_tests {
    //! U-8a: maximize and restore a pane. The tests build the real shell on a copy of led4, with SIMILERA_CONFIG_DIR in a temporary folder.
    use super::*;

    const W: f32 = 1280.0;
    const H: f32 = 800.0;

    fn test_app(tag: &str, w: f32) -> (std::sync::MutexGuard<'static, ()>, App, egui::Context, PathBuf, f32) {
        let g = crate::config::tests::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("similera-u8-{tag}-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&root);
        let proj = root.join("p"); similera_core::fsx::create_dir_all(&proj).unwrap();
        for e in similera_core::fsx::read_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/led4")).unwrap().flatten() { if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), proj.join(e.file_name())).unwrap(); } }
        std::env::set_var("SIMILERA_CONFIG_DIR", root.join("cfg"));
        let mut cfg = config::Config::default(); cfg.last = proj.display().to_string();
        let s = Shell::new(cfg, theme::palette(false), String::new());
        let mut app = App { pin_applied: None, hold_mods: None, raw_pending: vec![], was_max: false, timer: None, hwnd: 0, dock: DockState::new(vec![]), s, demo: String::new(), frames: 0, last_layout: String::new(), last_save: Instant::now(), last_state: String::new(), last_state_at: Instant::now(), state_file: None, inject: None, docks: docks::Docks::default(), phone_folded: vec![], overlay: None, dock_rect: Rect::ZERO, dock_dirty: 0, step_help_frame: 0, first_run_checked: false };
        let mut dock = layout(); let top = app.s.proj.top_doc().unwrap_or(0); if !app.s.proj.docs.is_empty() { app.s.open_doc(&mut dock, top); }
        app.dock = dock;
        (g, app, egui::Context::default(), root, w)
    }

    fn frame(ctx: &egui::Context, app: &mut App, w: f32, time: f64, events: Vec<egui::Event>) {
        let ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, H))), time: Some(time), events, ..Default::default() };
        let mut o = ctx.run_ui(ri, |ui| app.dock_ui(ui));
        o.textures_delta.clear();
    }

    fn frames(ctx: &egui::Context, app: &mut App, w: f32, t0: f64, n: usize) { for k in 0..n { frame(ctx, app, w, t0 + k as f64 * 0.1, vec![]); } }

    /// Opening another project keeps unsaved edits until the student has answered (1.0.4 dropped them without a question).
    #[test]
    fn opening_another_project_does_not_drop_unsaved_edits() {
        let (_g, mut app, ctx, root, _w) = test_app("unsaved", W);
        let first = app.s.proj.dir.clone();
        let q = root.join("q"); similera_core::fsx::create_dir_all(&q).unwrap();
        similera_core::fsx::write(q.join("zz.v"), "module zz;\nendmodule\n").unwrap();
        let i = app.s.proj.top_doc().unwrap();
        app.s.proj.docs[i].text.push_str("// not saved\n");
        assert!(!app.open_project(&q));
        assert_eq!(app.s.proj.dir, first, "the project with unsaved edits stays open");
        assert!(app.s.proj.docs[i].text.ends_with("// not saved\n"));
        // the question names the file; Cancel keeps everything
        let show = |app: &mut App, events: Vec<egui::Event>| {
            let ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(W, H))), focused: true, events, ..Default::default() };
            let mut o = ctx.run_ui(ri, |ui| { let c = ui.ctx().clone(); app.leave_window(&c); });
            o.textures_delta.clear();
        };
        for _ in 0..4 { show(&mut app, vec![]); }
        assert!(app.s.leave.is_some(), "the question waits");
        show(&mut app, vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
        assert!(app.s.leave.is_none() && app.s.modified(i) && app.s.proj.dir == first, "Esc stays in the project and loses nothing");
        // Don't save: the other project opens, the file on the disk is as it was
        app.open_project(&q);
        app.leave_answer(&ctx, leave::Answer::Discard);
        assert_eq!(app.s.proj.dir, q);
        assert!(!std::fs::read_to_string(first.join("led4.v")).unwrap().contains("// not saved"));
        // Save and continue: written, then opened
        app.s.proj.docs[0].text.push_str("// keep\n");
        app.open_project(&first);
        app.leave_answer(&ctx, leave::Answer::Save);
        assert_eq!(app.s.proj.dir, first);
        assert!(std::fs::read_to_string(q.join("zz.v")).unwrap().ends_with("// keep\n"));
        // nothing unsaved: no question; a folder that cannot be opened is reported and asks nothing
        assert!(app.open_project(&q) && app.s.leave.is_none());
        app.s.proj.docs[0].text.push_str("// more\n");
        assert!(!app.open_project(&root.join("none")) && app.s.leave.is_none() && app.s.modified(0));
        // "Don't save" holds only for the texts it was given for
        app.s.leave = Some(leave::To::Close); app.leave_answer(&ctx, leave::Answer::Discard);
        assert_eq!(app.s.leave_ok, app.s.unsaved_mark());
        app.s.proj.docs[0].text.push_str("// later\n");
        assert_ne!(app.s.leave_ok, app.s.unsaved_mark());
        drop(app); let _ = std::fs::remove_dir_all(&root);
    }

    /// Sources: a line with an error counts once, errors go before warnings, notes do not count.
    #[test]
    fn a_file_with_findings_is_marked() {
        let (_g, mut app, _ctx, root, _w) = test_app("marks", W);
        app.s.live.marks.clear();
        app.s.markers = vec![("led4.v".into(), 9, Sev::Warning), ("led4.v".into(), 4, Sev::Error), ("led4.v".into(), 4, Sev::Error), ("led4.v".into(), 2, Sev::Info), ("tb.v".into(), 3, Sev::Warning)];
        let (e, w, line, tip) = file_findings(&app.s, "led4.v").unwrap();
        assert_eq!((e, w, line, tip.as_str()), (1, 1, 4, "line 4"));
        assert_eq!(file_findings(&app.s, "tb.v").map(|x| (x.0, x.1, x.2)), Some((0, 1, 3)));
        assert!(file_findings(&app.s, "other.v").is_none());
        drop(app); let _ = std::fs::remove_dir_all(&root);
    }

    /// Files dropped on the window are copied into the open project; without a project, or behind another window, nothing is copied.
    #[test]
    fn files_dropped_on_the_window_are_added() {
        #[derive(Debug)] struct F(PathBuf);
        impl egui::DroppedFile for F { fn path(&self) -> &Path { &self.0 } fn bytes(&self) -> Result<Vec<u8>, String> { std::fs::read(&self.0).map_err(|e| e.to_string()) } }
        let (_g, mut app, ctx, root, _w) = test_app("drop", W);
        let f = root.join("dropped_unit.v");
        similera_core::fsx::write(&f, "module dropped_unit;\nendmodule\n").unwrap();
        let give = |app: &mut App, files: Vec<PathBuf>| {
            let ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(W, H))), dropped_files: files.into_iter().map(|p| std::sync::Arc::new(F(p)) as _).collect(), ..Default::default() };
            let mut o = ctx.run_ui(ri, |ui| { let c = ui.ctx().clone(); app.file_drop(&c); });
            o.textures_delta.clear();
        };
        app.s.wiz.open = true;
        give(&mut app, vec![f.clone()]);
        assert!(!app.s.proj.docs.iter().any(|d| d.name == "dropped_unit.v"));
        app.s.wiz.open = false;
        give(&mut app, vec![f.clone()]);
        assert!(app.s.proj.docs.iter().any(|d| d.name == "dropped_unit.v") && app.s.proj.dir.join("dropped_unit.v").is_file() && f.is_file());
        drop(app); let _ = std::fs::remove_dir_all(&root);
    }

    /// A phone: one pane at a time. The bar opens a pane over the whole area, a chosen file closes it, and a wide page gets the panes back.
    #[test]
    fn a_phone_shows_one_pane_at_a_time() {
        let (_g, mut app, ctx, root, _w) = test_app("phone", W);
        frames(&ctx, &mut app, W, 0.0, 4);
        let open: Vec<docks::Side> = docks::Side::ALL.into_iter().filter(|s| !app.docks.slot(*s).collapsed).collect();
        assert!(!open.is_empty());
        app.s.one_pane = true; app.phone_changed();
        assert!(docks::Side::ALL.into_iter().all(|s| app.docks.slot(s).collapsed));
        frames(&ctx, &mut app, 390.0, 1.0, 4);
        let i = app.docks.tabs(docks::Side::Left).iter().position(|t| *t == Tab::Sources).unwrap();
        let over = |app: &mut App, t: f64, strip: Vec<(docks::Side, docks::StripAct)>| {
            let ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(390.0, H))), time: Some(t), ..Default::default() };
            let mut o = ctx.run_ui(ri, |ui| { app.dock_ui(ui); let c = ui.ctx().clone(); app.dock_controls(&c, strip.clone()); });
            o.textures_delta.clear();
        };
        over(&mut app, 2.0, vec![(docks::Side::Left, docks::StripAct::Overlay(i))]);
        for k in 0..4 { over(&mut app, 2.1 + k as f64 * 0.1, vec![]); }
        assert_eq!(app.overlay, Some((docks::Side::Left, i)));
        let r = ctx.memory(|m| m.area_rect(egui::Id::new("dock_overlay"))).unwrap();
        assert!(r.width() >= 385.0 && r.height() >= app.dock_rect.height() - 5.0, "{r:?}");
        // another arrangement of the window stays folded
        app.set_mode(&ctx, modes::Mode::Build);
        assert!(docks::Side::ALL.into_iter().all(|s| app.docks.slot(s).collapsed || app.docks.tabs(s).is_empty()));
        app.s.one_pane = false; app.phone_changed();
        assert!(!app.docks.slot(docks::Side::Left).collapsed);
        drop(app); let _ = std::fs::remove_dir_all(&root);
    }

    /// Open Project: a project from a zip on the desktop, the recent list of Lab PC mode, and the reason of a failure in the window.
    #[test]
    fn open_project_from_a_zip_and_the_recent_list_of_a_shared_pc() {
        let (_g, mut app, _ctx, root, _w) = test_app("openwin", W);
        let first = app.s.proj.dir.clone();
        let z = root.join("led4.zip");
        similera_core::archive::write(&first, &z, similera_core::archive::Opts { with_runs: false }).unwrap();
        app.s.cfg.np.location = root.join("new projects").display().to_string();
        assert!(app.open_zip(&z, &app.s.new_location()));
        assert!(app.s.proj.dir.starts_with(root.join("new projects")) && app.s.proj.dir.join("led4.v").is_file() && z.is_file(), "unpacked beside the student's other projects; the zip stays");
        similera_core::fsx::write(root.join("bad.zip"), "no zip").unwrap();
        app.s.op.open_dialog();
        assert!(!app.open_zip(&root.join("bad.zip"), &app.s.new_location()) && app.s.op.open && app.s.op.err.is_some(), "the reason is shown in the window, which stays open");
        // a shared PC: the project opened in this run is listed, the one another student left is not
        let other = root.join("someone else").display().to_string();
        app.s.cfg.recent.push(other.clone());
        assert!(app.s.recents().contains(&other));
        app.s.cfg.lab_pc_mode = true;
        assert_eq!(app.s.recents(), vec![app.s.proj.dir.display().to_string()]);
        drop(app); let _ = std::fs::remove_dir_all(&root);
    }

    /// Closing: with unsaved edits the window stays and asks; after Save, or after Don't save, it closes.
    #[test]
    fn closing_with_unsaved_edits_asks_first() {
        let (_g, mut app, ctx, root, _w) = test_app("close", W);
        // one frame with a close request, as eframe handles it; gives the commands sent to the window
        let close = |app: &mut App, answer: Option<leave::Answer>| -> Vec<egui::ViewportCommand> {
            let mut ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(W, H))), ..Default::default() };
            if answer.is_none() { ri.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close); }
            let mut o = ctx.run_ui(ri, |ui| {
                let c = ui.ctx().clone();
                if let Some(a) = answer { app.leave_answer(&c, a); } else { assert!(c.input(|i| i.viewport().close_requested())); app.ask_before_close(&c); }
            });
            o.textures_delta.clear();
            o.viewport_output.remove(&egui::ViewportId::ROOT).map(|v| v.commands).unwrap_or_default()
        };
        let has = |v: &[egui::ViewportCommand], c: egui::ViewportCommand| v.contains(&c);
        use egui::ViewportCommand as V;
        assert!(!has(&close(&mut app, None), V::CancelClose), "nothing unsaved: it just closes");
        let i = app.s.proj.top_doc().unwrap();
        app.s.proj.docs[i].text.push_str("// a\n");
        assert!(has(&close(&mut app, None), V::CancelClose) && matches!(app.s.leave, Some(leave::To::Close)));
        assert!(close(&mut app, Some(leave::Answer::Cancel)).is_empty(), "Cancel: the window stays");
        assert!(has(&close(&mut app, None), V::CancelClose), "asked again at the next try");
        assert!(has(&close(&mut app, Some(leave::Answer::Discard)), V::Close));
        assert!(!has(&close(&mut app, None), V::CancelClose), "Don't save: the second request goes through");
        app.s.proj.docs[i].text.push_str("// b\n");
        assert!(has(&close(&mut app, None), V::CancelClose), "a later edit is asked about again");
        assert!(has(&close(&mut app, Some(leave::Answer::Save)), V::Close));
        assert!(std::fs::read_to_string(&app.s.proj.docs[i].path).unwrap().ends_with("// a\n// b\n"));
        assert!(!has(&close(&mut app, None), V::CancelClose));
        drop(app); let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn every_button_of_the_save_question_has_a_name() {
        let to = leave::To::Close;
        let out = a11y::testing::run_surface(vec2(700.0, 420.0), |ui| { let c = ui.ctx().clone(); leave::show(&c, &theme::palette(true), &to, "led4", &["led4.v".into(), "led4.xdc".into()]); });
        // egui gives plain text a click action too (selecting it); everything else that can be clicked must have a name
        let bare: Vec<String> = a11y::testing::unnamed_clickables(&out).into_iter().filter(|x| !x.starts_with("Label")).collect();
        assert!(bare.is_empty(), "{bare:?}");
        let names: Vec<String> = a11y::testing::clickables(&out).into_iter().map(|x| x.1).collect();
        for n in ["Save and close", "Don't save", "Cancel"] { assert!(names.iter().any(|x| x == n), "{n}: {names:?}"); }
    }

    /// Review F2: a name that does not fit in the Flow Navigator ends with an ellipsis and stays inside its width; a short one is unchanged.
    #[test]
    fn a_long_row_name_is_shortened_before_the_marks() {
        let mut got = vec![];
        a11y::testing::run_surface(vec2(300.0, 100.0), |ui| { got = [("Waveform Simulation", 60.0), ("Reports", 90.0)].into_iter().map(|(t, w)| { let (g, cut) = one_line(ui, t, 14.0, Color32::WHITE, w); (cut, g.size().x <= w + 0.5) }).collect(); });
        assert_eq!(got, vec![(true, true), (false, true)]);
    }

    /// Run Simulation's mark: a check only for a passing testbench (1.0.2 also gave one to a failing testbench and to one without checks).
    #[test]
    fn the_simulation_mark_follows_the_testbench() {
        let (_g, mut app, _ctx, root, _w) = test_app("simmark", W);
        for (ok, key, want) in [(true, "tb-summary-pass", Some(true)), (true, "tb-summary-fail", Some(false)), (true, "tb-summary-none", None), (false, "", Some(false)), (true, "", Some(true))] {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Event::Started(Step::Sim)).unwrap();
            if !key.is_empty() { tx.send(Event::Msg(Msg { id: "ICV-004".into(), key: key.into(), sev: similera_core::messages::Sev::Info, tool: "vvp".into(), text: "summary".into(), t: String::new(), loc: None, col: None, log_ref: None })).unwrap(); }
            tx.send(Event::Finished { step: Step::Sim, ok, secs: 0.1 }).unwrap();
            app.s.job = Some(similera_core::flow::Job { rx, cancel: Default::default(), total: 1 });
            app.s.poll();
            assert_eq!(app.s.state[0], want, "{key} {ok}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Review R3: the result line above Messages names the outcome and offers the next step; a failure leads to its first place in a file;
    /// a run the user stopped has no line.
    #[test]
    fn the_result_line_offers_the_next_step() {
        let (_g, mut app, _ctx, root, _w) = test_app("result", W);
        let run = |app: &mut App, step: Step, ok: bool, key: &str, at: Option<(String, usize)>, stop: bool| {
            let (tx, rx) = std::sync::mpsc::channel();
            let msg = |id: &str, key: &str, sev, loc| Event::Msg(Msg { id: id.into(), key: key.into(), sev, tool: "vvp".into(), text: "summary".into(), t: String::new(), loc, col: None, log_ref: None });
            tx.send(Event::Started(step)).unwrap();
            if at.is_some() { tx.send(msg("ICV-003", "check-failed", similera_core::messages::Sev::Error, at)).unwrap(); }
            if !key.is_empty() { tx.send(msg("ICV-004", key, similera_core::messages::Sev::Info, None)).unwrap(); }
            tx.send(Event::Finished { step, ok, secs: 0.1 }).unwrap();
            tx.send(Event::Done { ok }).unwrap();
            app.s.cancelled = stop;
            app.s.job = Some(similera_core::flow::Job { rx, cancel: Default::default(), total: 1 });
            app.s.poll();
            app.s.cancelled = false;
            app.s.result_line().map(|(g, _, n)| (g, n.map(|n| n.0)))
        };
        let at = Some(("tb.sv".to_string(), 7));
        assert_eq!(run(&mut app, Step::Sim, true, "tb-summary-pass", None, false), Some((Some(true), Some("Next: Board Simulation"))));
        assert_eq!(run(&mut app, Step::Sim, true, "tb-summary-fail", at.clone(), false), Some((Some(false), Some("Go to the first failed check"))));
        assert_eq!(run(&mut app, Step::Sim, true, "tb-summary-none", None, false), Some((None, Some("Show the waveform"))));
        assert_eq!(run(&mut app, Step::Synth, false, "", at, false), Some((Some(false), Some("Go to the first error"))));
        assert_eq!(run(&mut app, Step::Synth, false, "", None, true), None, "stopped by the user");
        let ok = |s| (s, true);
        for ((s, _), n) in [(ok(Step::Synth), "Next: Run Implementation"), (ok(Step::Impl), "Next: Generate Bitstream")] { assert_eq!(run(&mut app, s, true, "", None, false), Some((Some(true), Some(n)))); }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A project with several files of each kind, open in the window (2.0.0 A2, the Sources menu).
    fn src_app(tag: &str) -> (std::sync::MutexGuard<'static, ()>, App, egui::Context, PathBuf, f32) {
        let (g, mut app, ctx, root, w) = test_app(tag, W);
        let q = root.join("q"); similera_core::fsx::create_dir_all(&q).unwrap();
        for (n, t) in [("alu.v", "module alu (input wire a, output wire y);\n  assign y = a;\nendmodule\n"), ("reg8.v", "module reg8 (input wire d, output wire q);\n  assign q = d;\nendmodule\n"), ("zz.v", "module zz;\nendmodule\n"),
            ("pins.xdc", "# pins\n"), ("pins2.xdc", "# pins2\n"), ("tb_a.sv", "module tb_a;\nendmodule\n"), ("tb_b.sv", "module tb_b;\nendmodule\n"), ("similera.proj", "format=1\nname=q\ntop=alu\npart=xc7a100tcsg324-1\nsources=alu.v,reg8.v,zz.v\n")] {
            similera_core::fsx::write(q.join(n), t).unwrap();
        }
        app.open_project(&q);
        app.s.toasts.clear(); app.s.msgs.clear();
        (g, app, ctx, root, w)
    }
    fn doc(app: &App, n: &str) -> usize { app.s.proj.docs.iter().position(|d| d.name == n).unwrap_or_else(|| panic!("{n} is not in the project")) }
    fn tabs(app: &App) -> Vec<String> { let mut v: Vec<String> = app.dock.iter_all_tabs().filter_map(|(_, t)| docviews::doc_of(t)).map(|i| app.s.proj.docs[i].name.clone()).collect(); v.sort(); v }
    fn open_file(app: &mut App, n: &str) { let i = doc(app, n); let (d, s) = (&mut app.dock, &mut app.s); s.open_doc(d, i); }

    #[test]
    fn the_sources_menu_removes_a_file_and_the_other_tabs_keep_their_files() {
        use ui_srcmenu::Cmd as C;
        let (_g, mut app, ctx, root, w) = src_app("srcrm");
        for n in ["reg8.v", "zz.v", "tb_a.sv"] { open_file(&mut app, n); }
        frames(&ctx, &mut app, w, 0.0, 4);
        let zz = doc(&app, "zz.v");
        app.s.proj.docs[zz].text.push_str("// not saved\n");
        let before = std::fs::read_to_string(app.s.proj.dir.join("similera.proj")).unwrap();
        let i = doc(&app, "reg8.v");
        app.src_cmd(&ctx, C::Remove(i));
        assert_eq!(tabs(&app), vec!["alu.v", "tb_a.sv", "zz.v"]);
        assert_eq!((app.s.proj.docs[app.s.active_doc].name.as_str(), app.s.modified(doc(&app, "zz.v"))), ("tb_a.sv", true), "the file worked in stays the active one, unsaved text stays");
        assert!(app.s.proj.dir.join("reg8.v").is_file());
        frames(&ctx, &mut app, w, 1.0, 4);
        app.src_cmd(&ctx, C::PutBack("reg8.v".into()));
        assert_eq!(std::fs::read_to_string(app.s.proj.dir.join("similera.proj")).unwrap(), before);
        // the active file leaves: another open one takes its place
        open_file(&mut app, "tb_a.sv");
        let i = doc(&app, "tb_a.sv");
        app.src_cmd(&ctx, C::Remove(i));
        assert_eq!((app.s.proj.docs[app.s.active_doc].name.as_str(), app.s.active_view.0), ("alu.v", app.s.active_doc));
        assert!(docviews::validate(&app.dock, &app.docks, app.s.proj.docs.len()).is_ok());
        frames(&ctx, &mut app, w, 2.0, 4);
        done(&root);
    }

    #[test]
    fn removing_the_top_file_asks_first() {
        use ui_srcmenu::Cmd as C;
        let (_g, mut app, ctx, root, _w) = src_app("srctop");
        let i = doc(&app, "alu.v");
        app.src_cmd(&ctx, C::Remove(i));
        assert!(app.s.srcmenu.is_open() && app.s.proj.docs.iter().any(|d| d.name == "alu.v"), "nothing happens before the answer");
        assert_eq!(app.s.srcmenu.top, "reg8");
        app.s.srcmenu.close();
        app.src_remove(&ctx, i, Some("zz"));
        assert_eq!((app.s.proj.top.as_str(), app.s.proj.docs.iter().any(|d| d.name == "alu.v")), ("zz", false));
        done(&root);
    }

    #[test]
    fn undo_moves_with_the_files_behind_a_removed_one() {
        let (_g, mut app, ctx, root, w) = src_app("srcundo");
        open_file(&mut app, "zz.v");
        let i = doc(&app, "zz.v");
        frames(&ctx, &mut app, w, 0.0, 4);
        ctx.memory_mut(|m| m.request_focus(ed_id(i, 0)));
        frames(&ctx, &mut app, w, 1.0, 20);
        let old = app.s.proj.docs[i].text.clone();
        frame(&ctx, &mut app, w, 4.0, vec![egui::Event::Text("x".into())]);
        frames(&ctx, &mut app, w, 4.1, 20);
        assert_ne!(app.s.proj.docs[i].text, old, "the letter was typed");
        let r = doc(&app, "reg8.v");
        app.src_remove(&ctx, r, None);
        let i = doc(&app, "zz.v");
        frames(&ctx, &mut app, w, 7.0, 3);
        ctx.memory_mut(|m| m.request_focus(ed_id(i, 0)));
        frames(&ctx, &mut app, w, 8.0, 3);
        frame(&ctx, &mut app, w, 9.0, vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
        frames(&ctx, &mut app, w, 9.1, 3);
        assert_eq!(app.s.proj.docs[i].text, old, "undo still works in the file that moved up the list");
        done(&root);
    }

    #[test]
    fn the_sources_menu_renames_copies_and_saves() {
        use ui_srcmenu::Cmd as C;
        let (_g, mut app, ctx, root, w) = src_app("srcren");
        open_file(&mut app, "reg8.v");
        let i = doc(&app, "reg8.v");
        app.s.proj.docs[i].text.push_str("// not saved\n");
        app.src_cmd(&ctx, C::Rename(i));
        assert!(app.s.srcmenu.is_open() && app.s.srcmenu.name == "reg8.v");
        app.s.srcmenu.close();
        app.src_rename(i, "register8.v");
        assert_eq!((tabs(&app), app.s.modified(i)), (vec!["alu.v".to_string(), "register8.v".into()], true));
        app.src_cmd(&ctx, C::Save(i));
        assert!(std::fs::read_to_string(app.s.proj.dir.join("register8.v")).unwrap().ends_with("// not saved\n") && !app.s.modified(i));
        app.src_cmd(&ctx, C::Duplicate(i));
        assert_eq!(app.s.srcmenu.name, "register8_copy.v");
        app.s.srcmenu.close();
        app.src_duplicate(i, "register8_copy.v");
        assert_eq!(app.s.proj.docs[app.s.active_doc].name, "register8_copy.v", "the copy opens");
        assert_eq!(app.s.count(Sev::Error), 0);
        // a refused name leaves everything as it is and says why
        app.src_rename(i, "alu.v");
        assert_eq!((app.s.proj.docs[i].name.as_str(), app.s.count(Sev::Error)), ("register8.v", 1));
        frames(&ctx, &mut app, w, 0.0, 4);
        done(&root);
    }

    #[test]
    fn the_sources_menu_chooses_the_testbench_and_the_constraints() {
        use ui_srcmenu::Cmd as C;
        let (_g, mut app, ctx, root, _w) = src_app("srcuse");
        app.src_cmd(&ctx, C::SimTop("tb_b".into()));
        let i = doc(&app, "pins2.xdc");
        app.src_cmd(&ctx, C::UseXdc(i));
        let q = Project::load(&app.s.proj.dir).unwrap();
        assert_eq!((q.sim_top_used().as_deref(), q.xdc_used().as_deref()), (Some("tb_b"), Some("pins2.xdc")));
        let from = root.join("extra.v");
        std::fs::write(&from, "module extra;\nendmodule\n").unwrap();
        app.src_add(&[from.clone(), from]);
        assert_eq!((app.s.proj.get("sources"), app.s.count(Sev::Error)), (Some("alu.v,reg8.v,zz.v,extra.v"), 1), "the second time the file is there already");
        done(&root);
    }

    /// The menus as a student opens them, with the right mouse button: on a file, on a group title and on the empty area.
    #[test]
    fn a_right_click_in_sources_shows_the_menus() {
        let (_g, mut app, ctx, root, _w) = src_app("srcclick");
        fn walk(s: &egui::Shape, v: &mut Vec<(String, egui::Pos2)>) { match s { egui::Shape::Text(t) => v.push((t.galley.text().to_string(), t.pos + t.galley.size() * 0.5)), egui::Shape::Vec(x) => for y in x { walk(y, v); }, _ => {} } }
        let mut t = 0.0;
        let mut step = |app: &mut App, ev: Vec<egui::Event>| {
            t += 0.1;
            let ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(420.0, 700.0))), time: Some(t), events: ev, focused: true, ..Default::default() };
            let mut o = ctx.run_ui(ri, |ui| sources_panel(ui, &mut app.s)); o.textures_delta.clear();
            let mut v = vec![]; for c in &o.shapes { walk(&c.shape, &mut v); } v
        };
        let btn = |p, b, d| egui::Event::PointerButton { pos: p, button: b, pressed: d, modifiers: egui::Modifiers::NONE };
        step(&mut app, vec![]);
        let first = step(&mut app, vec![]);
        let at = |v: &[(String, egui::Pos2)], n: &str| v.iter().find(|x| x.0 == n).unwrap_or_else(|| panic!("{n} is not shown: {:?}", v.iter().map(|x| &x.0).collect::<Vec<_>>())).1;
        let file: &[&str] = &["Open", "Save", "Rename...", "Duplicate...", "Remove from Project", "Copy Path", "Show in Folder"];
        let group: &[&str] = &["Add Source...", "Add Existing Files...", "Put Back Left-out File"];
        for (pos, want) in [(at(&first, "alu.v"), file), (at(&first, "DESIGN SOURCES  (3)"), group), (pos2(200.0, 600.0), group), (at(&first, "pins2.xdc"), &["Use as Constraints File", "Rename..."][..]), (at(&first, "tb_a.sv"), &["Set as Simulation Top", "Rename..."][..])] {
            for e in [vec![egui::Event::PointerMoved(pos)], vec![btn(pos, egui::PointerButton::Secondary, true)], vec![btn(pos, egui::PointerButton::Secondary, false)], vec![], vec![]] { step(&mut app, e); }
            let v = step(&mut app, vec![]);
            for n in want { at(&v, n); }
            let away = pos2(400.0, 690.0);
            for e in [vec![egui::Event::PointerMoved(away)], vec![btn(away, egui::PointerButton::Primary, true)], vec![btn(away, egui::PointerButton::Primary, false)], vec![], vec![]] { step(&mut app, e); }
        }
        // a click on an item asks for the command
        let pos = at(&first, "zz.v");
        for e in [vec![egui::Event::PointerMoved(pos)], vec![btn(pos, egui::PointerButton::Secondary, true)], vec![btn(pos, egui::PointerButton::Secondary, false)], vec![], vec![]] { step(&mut app, e); }
        let q = at(&step(&mut app, vec![]), "Remove from Project");
        for e in [vec![egui::Event::PointerMoved(q)], vec![btn(q, egui::PointerButton::Primary, true)], vec![btn(q, egui::PointerButton::Primary, false)]] { step(&mut app, e); }
        let i = doc(&app, "zz.v");
        assert!(app.s.acts.iter().any(|a| matches!(a, Act::Src(ui_srcmenu::Cmd::Remove(j)) if *j == i)));
        done(&root);
    }

    /// Ctrl+Z in a project opened after another one never brings back text of the other project (the editors are numbered, and the numbers start again).
    #[test]
    fn undo_does_not_cross_projects() {
        let (_g, mut app, ctx, root, w) = test_app("undoproj", W);
        let q = root.join("q"); similera_core::fsx::create_dir_all(&q).unwrap();
        similera_core::fsx::write(q.join("led4.v"), "module other (input wire a, output wire y);\n  assign y = a;\nendmodule\n").unwrap();
        similera_core::fsx::write(q.join("similera.proj"), "format=1\nname=q\ntop=other\npart=xc7a100tcsg324-1\n").unwrap();
        let i = app.s.proj.top_doc().unwrap();
        frames(&ctx, &mut app, w, 0.0, 6);
        let id = egui::Id::new(("ed", i));
        ctx.memory_mut(|m| m.request_focus(id));
        frames(&ctx, &mut app, w, 1.0, 20);
        app.open_project(&q);
        let j = app.s.proj.top_doc().unwrap();
        let text = app.s.proj.docs[j].text.clone();
        frames(&ctx, &mut app, w, 4.0, 20);
        let id = egui::Id::new(("ed", j));
        ctx.memory_mut(|m| m.request_focus(id));
        frames(&ctx, &mut app, w, 7.0, 20);
        for t in 0..3 {
            frame(&ctx, &mut app, w, 10.0 + t as f64, vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
            frames(&ctx, &mut app, w, 10.1 + t as f64, 3);
        }
        assert_eq!(app.s.proj.docs[j].text, text, "undo brought back text of the project that was open before");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The first start's example has a folder of its own and is no recent project until it was used; an older led4 in the projects folder is
    /// opened as before.
    #[test]
    fn the_first_start_leaves_the_projects_folder_free() {
        let g = crate::config::tests::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("similera-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::env::set_var("SIMILERA_CONFIG_DIR", &root);
        let s = Shell::new(config::Config::default(), theme::palette(false), String::new());
        assert_eq!((s.proj.dir.clone(), s.proj.top.as_str()), (root.join("start").join("led4"), "led4"));
        assert!(s.cfg.recent.is_empty() && !root.join("projects").join("led4").exists());
        assert!(!start_used(&s.proj.dir));
        let v = s.proj.dir.join("led4.v");
        std::fs::write(&v, std::fs::read_to_string(&v).unwrap() + "// mine\n").unwrap();
        assert!(start_used(&s.proj.dir));
        let s = Shell::new(config::Config::default(), theme::palette(false), String::new());
        assert!(s.proj.docs.iter().any(|d| d.text.contains("// mine")), "the second start opens the same project");
        Project::create(&root.join("projects"), "led4").unwrap();
        let s = Shell::new(config::Config::default(), theme::palette(false), String::new());
        assert_eq!((s.proj.dir.clone(), s.cfg.recent.len()), (root.join("projects").join("led4"), 1));
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = std::fs::remove_dir_all(&root);
        drop(g);
    }

    /// W7: the command search finds a command by its name, runs the marked one with Enter, and leaves a command alone that is off.
    #[test]
    fn the_command_search_runs_what_is_marked() {
        let (_g, mut app, ctx, root, w) = test_app("cmds", W);
        let mut t = 0.0;
        let mut step = |app: &mut App, ev: Vec<egui::Event>| {
            t += 0.1;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, 700.0))), time: Some(t), events: ev, focused: true, ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| { let c = ui.ctx().clone(); app.command_search(&c); });
        };
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        let open = |app: &mut App| { app.s.cmds = cmdsearch::State { open: true, focus: true, ..Default::default() }; app.s.acts.clear(); };
        open(&mut app); step(&mut app, vec![]); step(&mut app, vec![egui::Event::Text("go to line".into())]); step(&mut app, key(egui::Key::Enter));
        assert!(!app.s.cmds.open && matches!(app.s.acts.as_slice(), [Act::GoTo]));
        open(&mut app); step(&mut app, vec![]); step(&mut app, vec![egui::Event::Text("run sim".into())]); step(&mut app, key(egui::Key::Enter));
        assert!(matches!(app.s.acts.as_slice(), [Act::Run(Step::Sim)]));
        // Stop is off while nothing runs
        open(&mut app); step(&mut app, vec![]); step(&mut app, vec![egui::Event::Text("stop".into())]); step(&mut app, key(egui::Key::Enter));
        assert!(app.s.cmds.open && app.s.acts.is_empty());
        step(&mut app, key(egui::Key::Escape)); assert!(!app.s.cmds.open);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// R2: Ctrl+/ comments and uncomments, Ctrl+Space completes (one name at once, several through a list), a jump goes to its column.
    #[test]
    fn the_editor_comments_completes_and_jumps() {
        let (_g, mut app, ctx, root, w) = test_app("edtools", W);
        let i = app.s.proj.top_doc().unwrap();
        for (j, d) in app.s.proj.docs.iter_mut().enumerate() { d.text = if j == i { "wire count_en;\nwire counter;\nassign x = coun\n".into() } else { String::new() }; }
        let id = ed_id(i, 0);
        let mut t = 0.0;
        let mut step = |app: &mut App, ev: Vec<egui::Event>| {
            t += 0.1;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, 500.0))), time: Some(t), events: ev, ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| { let p = app.s.p; egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.panel)).show_inside(ui, |ui| editor_panel(ui, &mut app.s, i, 0)); });
        };
        let key = |key, modifiers| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
        let (cmd, none) = (egui::Modifiers::COMMAND, egui::Modifiers::NONE);
        let caret = |n: usize| { let mut st = egui::TextEdit::load_state(&ctx, id).unwrap_or_default(); st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(n)))); st.store(&ctx, id); ctx.memory_mut(|m| m.request_focus(id)); };
        step(&mut app, vec![]); caret(3); step(&mut app, vec![]);
        step(&mut app, key(egui::Key::Slash, cmd));
        assert!(app.s.proj.docs[i].text.starts_with("// wire count_en;"), "{}", app.s.proj.docs[i].text);
        step(&mut app, key(egui::Key::Slash, cmd));
        assert!(app.s.proj.docs[i].text.starts_with("wire count_en;"), "{}", app.s.proj.docs[i].text);
        // two names fit: the list, the second one with Down and Enter
        let end = app.s.proj.docs[i].text.chars().count() - 1;
        caret(end); step(&mut app, key(egui::Key::Space, cmd));
        assert_eq!(app.s.compl.as_ref().map(|c| c.items.clone()), Some(vec!["counter".to_string(), "count_en".to_string()]));
        step(&mut app, key(egui::Key::ArrowDown, none)); step(&mut app, key(egui::Key::Enter, none));
        assert!(app.s.compl.is_none() && app.s.proj.docs[i].text.ends_with("assign x = count_en\n"), "{}", app.s.proj.docs[i].text);
        // typing narrows the list; one name left is taken with Tab
        app.s.proj.docs[i].text = "wire count_en;\nwire counter;\nassign x = coun\n".into();
        caret(end); step(&mut app, key(egui::Key::Space, cmd));
        step(&mut app, vec![egui::Event::Text("t_".into())]);
        assert_eq!(app.s.compl.as_ref().map(|c| c.items.len()), Some(1));
        step(&mut app, key(egui::Key::Tab, none));
        assert!(app.s.proj.docs[i].text.ends_with("assign x = count_en\n"), "{}", app.s.proj.docs[i].text);
        // Esc closes the list and the text keeps the keyboard
        caret(8); step(&mut app, key(egui::Key::Space, cmd)); assert!(app.s.compl.is_some());
        step(&mut app, key(egui::Key::Escape, none)); assert!(app.s.compl.is_none());
        step(&mut app, vec![]); assert!(ctx.memory(|m| m.has_focus(id)));
        // a jump with a column
        app.s.find.goto_col = Some(6); app.s.jump = Some((i, 2)); app.s.jump_view = Some((i, 0)); step(&mut app, vec![]); step(&mut app, vec![]);
        assert_eq!(app.s.cur, (2, 6));
        // Go to line: Enter moves the caret and adds nothing to the text
        let text = app.s.proj.docs[i].text.clone();
        app.s.find.goto = true; step(&mut app, vec![]); step(&mut app, vec![]);
        step(&mut app, vec![egui::Event::Text("3".into())]);
        step(&mut app, key(egui::Key::Enter, none)); step(&mut app, vec![]); step(&mut app, vec![]);
        assert_eq!((app.s.cur.0, app.s.find.goto), (3, false));
        assert_eq!(app.s.proj.docs[i].text, text);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The editor's right-click menu: the selection stays when it opens, and Copy and Paste work with it.
    #[cfg(windows)]
    #[test]
    fn the_editor_menu_copies_and_pastes_the_selection() {
        let _c = export::tests::CLIPBOARD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let old = export::clipboard_text();
        let (_g, mut app, ctx, root, w) = test_app("edmenu", W);
        export::link_clipboard(&ctx);
        let i = app.s.proj.top_doc().unwrap();
        app.s.proj.docs[i].text = "alpha beta\n".into();
        // one frame as eframe runs it: the menu's events of the last frame come first
        let mut t = 0.0;
        let mut step = |app: &mut App, ev: Vec<egui::Event>| {
            t += 0.1;
            let mut keys = vec![];
            app.s.acts.retain(|a| if let Act::Keys(v) = a { keys.extend(v.clone()); false } else { true });
            keys.extend(ev); export::fill_paste(&mut keys);
            let ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, H))), time: Some(t), events: keys, focused: true, ..Default::default() };
            let mut o = ctx.run_ui(ri, |ui| app.dock_ui(ui)); o.textures_delta.clear(); o
        };
        for _ in 0..4 { step(&mut app, vec![]); }
        let id = egui::Id::new(("ed", i));
        let r = ctx.read_response(id).expect("the editor is drawn").rect;
        let at = pos2(r.left() + 30.0, r.top() + 12.0);
        let sel = |a, b| egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b));
        let set = |x| { let mut s = egui::text_edit::TextEditState::load(&ctx, id).unwrap_or_default(); s.cursor.set_char_range(Some(x)); s.store(&ctx, id); };
        ctx.memory_mut(|m| m.request_focus(id));
        set(sel(0, 5));
        let btn = |p, b, d| egui::Event::PointerButton { pos: p, button: b, pressed: d, modifiers: egui::Modifiers::NONE };
        for (item, before) in [("Copy", "x"), ("Paste", "typed elsewhere")] {
            export::copy_text_to_clipboard(before).unwrap();
            for e in [vec![egui::Event::PointerMoved(at)], vec![btn(at, egui::PointerButton::Secondary, true)], vec![btn(at, egui::PointerButton::Secondary, false)], vec![], vec![]] { step(&mut app, e); }
            let o = step(&mut app, vec![]);
            let mut q = None;
            fn walk(s: &egui::Shape, name: &str, q: &mut Option<egui::Pos2>) { match s { egui::Shape::Text(t) if t.galley.text() == name => *q = Some(t.pos + t.galley.size() * 0.5), egui::Shape::Vec(v) => for x in v { walk(x, name, q); }, _ => {} } }
            for c in &o.shapes { walk(&c.shape, item, &mut q); }
            let q = q.unwrap_or_else(|| panic!("{item} is in the menu"));
            for e in [vec![egui::Event::PointerMoved(q)], vec![btn(q, egui::PointerButton::Primary, true)], vec![btn(q, egui::PointerButton::Primary, false)], vec![], vec![]] { step(&mut app, e); }
            if item == "Copy" { assert_eq!(export::clipboard_text().as_deref(), Some("alpha"), "the selection is copied"); }
        }
        assert_eq!(app.s.proj.docs[i].text, "typed elsewhere beta\n", "the selection is replaced by the text of the Windows clipboard");
        if let Some(o) = old { let _ = export::copy_text_to_clipboard(&o); }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// B2-09: a crash record is read once at the next start (APP-001) and kept as crash-<time>.txt.
    #[test]
    fn crash_record_is_shown_once() {
        let g = crate::config::tests::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-crash-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        assert!(crash_take().is_none());
        crash_record("internal error at src/x.rs:1: boom");
        let t = crash_take().expect("a record");
        assert!(t.contains("internal error at src/x.rs:1: boom") && t.contains("crash-"), "{t}");
        assert!(crash_take().is_none(), "shown once");
        assert_eq!(similera_core::fsx::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("crash-")).count(), 1);
        let m = messages::from_code("APP-001", "similera", t, "00:00:00");
        assert_eq!((m.id.as_str(), m.key.as_str()), ("APP-001", "crash-last-run"));
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
        drop(g);
    }

    /// B2-07 (author 2026-12-19): Welcome shows "RECENT PROJECTS (n)" folded; no project row is there until the header is clicked.
    #[test]
    fn welcome_recent_projects_are_folded() {
        let (_g, mut app, _ctx, root, _w) = test_app("recent", W);
        app.s.cfg.recent = vec![root.join("alpha").display().to_string(), root.join("beta").display().to_string()];
        let out = crate::a11y::testing::run_surface(vec2(W, H), |ui| { egui::ScrollArea::vertical().show(ui, |ui| welcome(ui, &mut app.s)); });
        let names: Vec<String> = out.platform_output.accesskit_update.as_ref().map(|u| u.nodes.iter().filter_map(|(_, n)| n.label().map(|s| s.to_string())).collect()).unwrap_or_default();
        assert!(names.iter().any(|n| n.contains("RECENT PROJECTS (2)")), "{names:?}");
        assert!(!names.iter().any(|n| n.starts_with("Open project alpha") || n.starts_with("Open project beta")), "{names:?}");
        let _ = similera_core::fsx::remove_dir_all(&root);
    }

    /// A double-click at `at` (press, release, press, release; one event per frame).
    fn double_click(ctx: &egui::Context, app: &mut App, w: f32, t0: f64, at: egui::Pos2) {
        let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(ctx, app, w, t0, vec![egui::Event::PointerMoved(at)]);
        for (k, e) in [b(true), b(false), b(true), b(false)].into_iter().enumerate() { frame(ctx, app, w, t0 + 0.03 * (k + 1) as f64, vec![e]); }
        frame(ctx, app, w, t0 + 0.2, vec![]);
    }

    fn done(root: &Path) { std::env::remove_var("SIMILERA_CONFIG_DIR"); let _ = similera_core::fsx::remove_dir_all(root); }

    #[test]
    fn u8_maximize_does_not_change_tree_or_docks() {
        let (_g, mut app, ctx, root, w) = test_app("tree", W);
        frames(&ctx, &mut app, w, 1.0, 3);
        let before = app.layout_json().unwrap();
        app.toggle_max(Some(Tab::Waveform));
        assert_eq!(app.s.maxed, Some(Tab::Waveform));
        frames(&ctx, &mut app, w, 2.0, 3);
        assert_eq!(app.layout_json().unwrap(), before, "maximized: the tree and Docks are untouched");
        app.toggle_max(None);
        assert_eq!(app.s.maxed, None, "the same action restores");
        frames(&ctx, &mut app, w, 3.0, 3);
        assert_eq!(app.layout_json().unwrap(), before, "restored: the same layout");
        // a maximized tab that leaves the tree (closed) gives the panes back at the next frame
        app.toggle_max(Some(Tab::Waveform));
        docks::remove_tabs(&mut app.dock, &|t| *t == Tab::Waveform);
        frames(&ctx, &mut app, w, 4.0, 1);
        assert_eq!(app.s.maxed, None);
        done(&root);
    }

    /// Author 2026-12-29: with the board maximized, a command of the ribbon that is shown in the board's pane (the choice of the simulator, Live,
    /// Stop, ...) keeps it maximized; with another tab maximized the panes come back and the board is shown, and so they do for the Serial Monitor.
    #[test]
    fn u8_board_stays_maximized_for_the_ribbons_board_commands() {
        use ui_board::BoardCmd as B;
        let (_g, mut app, ctx, root, w) = test_app("boardmax", W);
        // the command carried out, then what the frame does after its commands (App::ui)
        let run = |app: &mut App, c: B, t: f64| {
            app.s.acts.push(Act::BoardCmd(c));
            let before = app.active_tabs();
            app.handle(&ctx);
            assert!(!app.s.acts.iter().any(|a| matches!(a, Act::BoardCmd(_))), "{c:?} was carried out");
            if app.s.maxed.is_some() && app.active_tabs() != before { app.restore_panes(); }
            frames(&ctx, app, w, t, 3);
        };
        app.show_central_tab(Tab::Board);
        frames(&ctx, &mut app, w, 1.0, 3);
        app.toggle_max(Some(Tab::Board));
        for (i, c) in [B::Verilator, B::Icarus, B::Celox, B::Icarus, B::RunSettings, B::Demo, B::Keyboard, B::ShowBoard, B::Live, B::Stop].into_iter().enumerate() {
            run(&mut app, c, 2.0 + i as f64);
            assert_eq!(app.s.maxed, Some(Tab::Board), "after {c:?}");
        }
        assert!(app.s.board.sim.fast == false && app.s.board.sim.show_settings, "the commands had their effect");
        run(&mut app, B::Serial, 20.0);
        app.handle(&ctx);   // the Serial Monitor is a command of its own
        assert_eq!(app.s.maxed, None, "the Serial Monitor is another pane");
        app.toggle_max(Some(Tab::Waveform));
        run(&mut app, B::Icarus, 30.0);
        assert!(app.s.maxed.is_none() && app.active_tabs().contains(&Tab::Board), "the board is shown");
        // a breadboard without an FPGA board has no run of its own: the ribbon's commands show the board
        app.show_central_tab(Tab::Bread);
        frames(&ctx, &mut app, w, 40.0, 3);
        app.s.bread.edit(similera_core::breadboard::Doc::new(""));
        frames(&ctx, &mut app, w, 40.5, 3);
        assert!(app.active_tabs().contains(&Tab::Bread) && !app.s.bread.with_fpga());
        run(&mut app, B::Icarus, 41.0);
        assert!(app.active_tabs().contains(&Tab::Board));
        done(&root);
    }

    /// 9c: the switch arranges the window, keeps the tabs, and the layout comes back with its mode; the mark follows the lab's steps.
    #[test]
    fn the_layout_switch_and_the_mark_on_the_next_step() {
        let (_g, mut app, ctx, root, w) = test_app("modes", W);
        let mut s = similera_core::newproject::NewSpec::new(root.join("led4"), "led4");
        s.starter = similera_core::newproject::Starter::Example("led4".into());
        let dir = similera_core::newproject::create(&s).unwrap().project.dir;
        assert!(app.open_project(&dir));
        frames(&ctx, &mut app, w, 1.0, 3);
        assert!(app.docks.right.collapsed && app.dock.find_tab(&Tab::Sources).is_some() && app.s.mode == modes::Mode::Write);
        assert_eq!(app.s.next_step(), Some("Run Simulation"));
        app.show_central_tab(Tab::Fsm);
        for (i, m) in modes::Mode::ALL.into_iter().chain([modes::Mode::Write]).enumerate() {
            app.s.acts.push(Act::Mode(m)); app.handle(&ctx);
            frames(&ctx, &mut app, w, 2.0 + i as f64, 4);
            assert_eq!(app.s.mode, m);
            assert!(app.dock.find_tab(&Tab::Fsm).is_some(), "{m:?} keeps the open tabs");
            let shown = match m { modes::Mode::Board => Tab::Board, modes::Mode::Simulate => Tab::SimView, modes::Mode::Build => Tab::Hardware, modes::Mode::Write => Tab::Flow };
            assert!(app.active_tabs().contains(&shown), "{m:?} shows {shown:?}");
        }
        // the maximize button of each pane leaves room for the fold chevron, also in the left column
        let folds = app.fold_leaves();
        let flow = app.dock.iter_leaves().find(|(_, l)| l.tabs.contains(&Tab::Flow)).unwrap().1.rect;
        assert!(folds.contains(&flow) && folds.len() == 2, "{folds:?}");
        app.s.state[0] = Some(true);
        assert_eq!(app.s.next_step(), Some("Run Synthesis"), "the board was opened");
        app.s.state[1] = Some(true); assert_eq!(app.s.next_step(), Some("Run Implementation"));
        app.s.state[2] = Some(true); assert_eq!(app.s.next_step(), Some("Generate Bitstream"));
        app.s.state[3] = Some(true); assert_eq!(app.s.next_step(), Some("Program Device"));
        app.s.state[2] = Some(false); app.s.state[3] = None; assert_eq!(app.s.next_step(), Some("Run Implementation"), "a failed step is the next one");
        app.set_mode(&ctx, modes::Mode::Simulate);
        frames(&ctx, &mut app, w, 20.0, 4);
        app.save_layout();
        assert_eq!(saved_mode(), modes::Mode::Simulate);
        done(&root);
    }

    /// Author 2027-01-02: Board Simulation brings its ribbon tab, and beside a Tang Nano the breadboard is shown and hidden in the same pane; a
    /// breadboard without an FPGA board keeps its own tab.
    #[test]
    fn the_breadboard_is_shown_in_board_simulation() {
        use ui_board::BoardCmd as B;
        let (_g, mut app, ctx, root, w) = test_app("breadin", W);
        let mut t = 1.0;
        let mut go = |app: &mut App, a: Act| { app.s.acts.push(a); app.handle(&ctx); app.handle(&ctx); t += 1.0; frames(&ctx, app, w, t, 3); };
        let new = |id: &str, board: &str| {
            let mut s = similera_core::newproject::NewSpec::new(root.join(id), id);
            s.starter = similera_core::newproject::Starter::Example(id.into()); s.board = board.into();
            similera_core::newproject::create(&s).unwrap().project.dir
        };
        // a Tang Nano project without a breadboard: the board alone, then an empty breadboard beside it, then the board alone
        let d = new("led6", "tang_nano_9k");
        assert!(app.open_project(&d));
        app.s.ribbon_tab = 0;
        go(&mut app, Act::Board);
        assert!(app.s.ribbon_tab == RIBBON_BOARD && RIBBON_TABS[RIBBON_BOARD] == "Board Sim" && app.active_tabs().contains(&Tab::Board));
        assert!(app.s.board.takes_bread() && !app.s.board.bread_shown());
        go(&mut app, Act::BoardCmd(B::Breadboard));
        assert!(app.s.board.bread_shown() && app.s.bread.with_fpga() && app.active_tabs().contains(&Tab::Board) && app.dock.find_tab(&Tab::Bread).is_none());
        app.toggle_max(Some(Tab::Board));
        go(&mut app, Act::BoardCmd(B::Breadboard));
        assert!(!app.s.board.bread_shown() && app.s.maxed == Some(Tab::Board), "hidden again, and the pane stays maximized");
        assert!(!d.join(similera_core::breadboard::FILE).is_file(), "looking at it writes nothing");
        app.restore_panes();
        // the Flow Navigator shows it there too; an open Breadboard tab goes, so that there is one drawing
        app.show_central_tab(Tab::Bread);
        app.s.ribbon_tab = 0;
        go(&mut app, Act::Bread);
        assert!(app.s.board.bread_shown() && app.s.ribbon_tab == RIBBON_BOARD && app.dock.find_tab(&Tab::Bread).is_none());
        // a project that has one opens Board Simulation with it
        let d = new("count3", "tang_nano_4k");
        assert!(app.open_project(&d));
        go(&mut app, Act::Board);
        assert!(app.s.board.bread_shown() && app.s.bread.with_fpga());
        // so does the project that is open when the program starts
        app.s.board.bread = false; app.s.bread = Default::default();
        app.bread_at_open();
        assert!(app.s.board.bread_shown());
        // without the FPGA board it goes to its own tab
        let mut doc = app.s.bread.doc.clone(); doc.board = String::new(); app.s.bread.edit(doc);
        frames(&ctx, &mut app, w, 50.0, 3);
        app.handle(&ctx); frames(&ctx, &mut app, w, 51.0, 3);
        assert!(!app.s.board.bread && app.active_tabs().contains(&Tab::Bread));
        // 74-series chips in a Nexys project
        let d = new("fulladder", "nexys_a7_100");
        assert!(app.open_project(&d));
        go(&mut app, Act::BoardCmd(B::Breadboard));
        assert!(app.active_tabs().contains(&Tab::Bread) && !app.s.board.bread && !app.s.bread.with_fpga());
        // the Nexys too: an empty breadboard at its Pmod connectors, in Board Simulation
        let d = new("led4", "nexys_a7_100");
        assert!(app.open_project(&d));
        go(&mut app, Act::Board);
        assert!(app.s.board.takes_bread() && !app.s.board.bread_shown(), "the board alone, as before");
        go(&mut app, Act::BoardCmd(B::Breadboard));
        assert!(app.s.board.bread_shown() && app.s.bread.with_fpga() && app.s.bread.doc.board == "nexys_a7_100" && app.active_tabs().contains(&Tab::Board));
        go(&mut app, Act::BoardCmd(B::Breadboard));
        assert!(!app.s.board.bread_shown() && !d.join(similera_core::breadboard::FILE).is_file());
        done(&root);
    }

    /// Phase 9: beside a Tang Nano board the Breadboard shows the run, so the ribbon's run commands leave it in front, also maximized.
    #[test]
    fn the_breadboard_stays_in_front_for_the_ribbons_run_commands() {
        use ui_board::BoardCmd as B;
        let (_g, mut app, ctx, root, w) = test_app("breadmax", W);
        let mut s = similera_core::newproject::NewSpec::new(root.join("c3"), "c3");
        s.starter = similera_core::newproject::Starter::Example("count3".into());
        let dir = similera_core::newproject::create(&s).unwrap().project.dir;
        assert!(app.open_project(&dir));
        app.show_central_tab(Tab::Bread);
        frames(&ctx, &mut app, w, 1.0, 3);
        assert!(app.s.bread.with_fpga());
        app.toggle_max(Some(Tab::Bread));
        for (i, c) in [B::Celox, B::Icarus, B::ClearInputs, B::Replay].into_iter().enumerate() {
            app.s.acts.push(Act::BoardCmd(c));
            app.handle(&ctx);
            frames(&ctx, &mut app, w, 2.0 + i as f64, 3);
            assert!(app.s.maxed == Some(Tab::Bread) && app.active_tabs().contains(&Tab::Bread), "after {c:?}");
        }
        app.s.acts.push(Act::BoardCmd(B::RunSettings));
        app.handle(&ctx);
        assert!(app.active_tabs().contains(&Tab::Board), "the settings are in the board's pane");
        done(&root);
    }

    #[test]
    fn u8_layout_file_written_while_maximized_is_unchanged() {
        let (_g, mut app, ctx, root, w) = test_app("file", W);
        frames(&ctx, &mut app, w, 1.0, 3);
        app.save_layout();
        let f = config::dir().join("layout3.json");
        let f0 = similera_core::fsx::read_to_string(&f).expect("layout3.json written");
        app.toggle_max(Some(Tab::Output));
        frames(&ctx, &mut app, w, 2.0, 3);
        app.last_layout.clear();
        app.save_layout();
        assert_eq!(similera_core::fsx::read_to_string(&f).unwrap(), f0, "the file written while a pane is maximized is the layout of the panes");
        done(&root);
    }

    #[test]
    fn u8_show_central_tab_restores_first() {
        let (_g, mut app, ctx, root, w) = test_app("show", W);
        frames(&ctx, &mut app, w, 1.0, 2);
        for k in 0..5 {
            app.toggle_max(Some(Tab::Waveform));
            assert!(app.s.maxed.is_some());
            match k { 0 => app.show_central_tab(Tab::Mem), 1 => app.show_tab_in_right(Tab::Hardware), 2 => app.show_serial_tab(), 3 => app.expand_dock(docks::Side::Bottom), _ => app.show_tab(Tab::Properties) }
            assert_eq!(app.s.maxed, None, "case {k}: the panes are restored first");
        }
        let p = app.dock.find_tab(&Tab::Mem).expect("Memory shown");
        let l = app.dock.leaf(p.node_path()).unwrap();
        assert_eq!(l.tabs.get(l.active.0), Some(&Tab::Mem), "and the tab is the active one");
        done(&root);
    }

    #[test]
    fn u8_double_click_toggles() {
        let (_g, mut app, ctx, root, w) = test_app("dbl", W);
        frames(&ctx, &mut app, w, 1.0, 3);
        let (r, first) = app.dock.iter_leaves().find(|(_, l)| l.tabs.contains(&Tab::Waveform)).map(|(_, l)| (l.rect, l.tabs[0])).unwrap();
        app.s.acts.clear();
        double_click(&ctx, &mut app, w, 2.0, pos2(r.left() + 20.0, r.top() + 15.0));
        assert!(app.s.acts.iter().any(|a| matches!(a, Act::MaxPane(Some(t)) if *t == first)), "a double-click on a tab asks to maximize its pane");
        app.handle(&ctx);
        assert_eq!(app.s.maxed, Some(first));
        // the header: a double-click on the title restores
        double_click(&ctx, &mut app, w, 3.0, pos2(22.0, MAX_HEAD_H / 2.0));
        app.handle(&ctx);
        assert_eq!(app.s.maxed, None);
        done(&root);
    }

    #[test]
    fn u8_tab_bar_button_does_not_cover_the_last_tab() {
        // a narrow window, so that the tabs of the central pane fill its tab bar
        let (_g, mut app, ctx, root, w) = test_app("btn", 760.0);
        frames(&ctx, &mut app, w, 1.0, 3);
        frame(&ctx, &mut app, w, 2.0, vec![]);
        let tabs = app.s.tab_rects.clone();
        assert!(!tabs.is_empty());
        let leaves: Vec<Rect> = app.dock.iter_leaves().map(|(_, l)| l.rect).collect();
        let folds = app.fold_leaves();
        assert!(!folds.is_empty(), "the side panes carry their fold chevron");
        let mut reaching = 0;
        for t in tabs.iter().filter(|t| t.width() > 0.5) {
            let leaf = leaves.iter().find(|l| l.contains(t.center())).expect("a tab inside a pane");
            let fold = folds.contains(leaf);
            let b = max_button_rect(*leaf, 30.0, fold);
            assert!(t.right() <= b.left() + 0.5, "tab {t:?} reaches under the button {b:?}");
            if fold { assert!(b.right() <= leaf.right() - FOLD_W + 0.5, "the button stays left of the chevron"); }
            assert!(leaf.contains_rect(b), "the button is inside its pane");
            if t.right() > b.left() - 40.0 { reaching += 1; }
        }
        assert!(reaching > 0, "some pane's tabs fill its bar up to the button (the case under test)");
        done(&root);
    }

    #[test]
    fn u8_shortcut_is_unique() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut uses = vec![];
        for e in similera_core::fsx::read_dir(&src).unwrap().flatten() {
            let p = e.path(); if p.extension().map_or(true, |x| x != "rs") { continue; }
            let text = similera_core::fsx::read_to_string(&p).unwrap();
            let code = text.split("mod max_pane_tests").next().unwrap();
            for l in code.lines() {
                if l.contains("Key::M)") || l.contains("Key::M,") { uses.push(l.trim().to_string()); }
                if l.contains("Ctrl+Shift+M") { assert!(l.contains("Maximize") || l.contains("Restore") || l.contains("MaxPane"), "Ctrl+Shift+M names another action: {l}"); }
            }
        }
        assert_eq!(uses.len(), 1, "{uses:?}");
        assert!(uses[0].contains("Modifiers::COMMAND | egui::Modifiers::SHIFT") && uses[0].contains("Act::MaxPane(None)"), "{}", uses[0]);
    }
}

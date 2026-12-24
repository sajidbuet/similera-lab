// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Consoles (spec 43, 4.10, GB-N1b and GB-N1c): the bottom dock group Messages | Consoles | Reports. Consoles has the sub-tabs
//   Build Log: the raw per-step log files of a run folder (runs/<id>/NN-tool.log), read from disk through the core line index (the view
//              never holds the log in memory), search, stream and problem filters, follow-tail, selection, copy, save, a Messages side pane
//              and the link between a log line and its parsed message (Msg.log_ref);
//   Tools:     the programs in use with version, path, licence field and last run, Copy command, Run in terminal, the generated inputs
//              and a plain-language note on each block of our Yosys script;
//   Runs:      the run folders of the project (GS-11 in the spec; the plain list is cheap and is shown here).
// The run folder, the line index and the parsers are in `similera-core`; this file only draws them.
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
use crate::msgview::{self, MsgView};
use crate::runs_view::{self, RunsState};
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, Ui};
use similera_core::bundle::Tools;
use similera_core::flow::{self, Sev as FSev};
use similera_core::messages::Msg;
use similera_core::runlog::{self, LogReader, RunSummary};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration; use web_time::Instant;

const ROW_H: f32 = 17.0;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Sub { #[default] BuildLog, Tools, Runs }

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Stream { #[default] All, Out, Err }

/// What the caller has to do after a frame.
#[derive(Default)]
pub struct Out {
    pub jump: Option<(String, usize)>,
    pub suppress: Option<String>,
    /// a click on a log line that has a parsed message: select this message in the Messages panel
    pub select_msg: Option<usize>,
    pub toast: Option<String>,
}

pub struct Env<'a> {
    pub proj_dir: &'a Path,
    pub tools: Option<&'a Tools>,
    pub running: bool,
    pub msgs: &'a [Msg],
    /// `(msgs.len() at the start of a run, id of that run)`: the run a message belongs to
    pub marks: &'a [(usize, Option<String>)],
}

/// Run that produced message `i`.
pub fn run_of(marks: &[(usize, Option<String>)], i: usize) -> Option<String> {
    marks.iter().rev().find(|(start, _)| *start <= i).and_then(|(_, id)| id.clone())
}

struct Opened {
    path: PathBuf,
    rd: LogReader,
    file_len: u64,
    opened_at: Instant,
    /// 0-based line numbers whose text is an error or a warning
    problems: Vec<u32>,
    /// the view: line numbers after the filters (None = every line)
    view: Option<Vec<u32>>,
    view_key: (Stream, bool, usize),
}

pub struct Consoles {
    pub sub: Sub,
    runs: Vec<RunSummary>,
    scanned_at: Option<Instant>,
    scanned_for: PathBuf,
    pub sel_run: Option<String>,
    pub sel_step: u32,
    opened: Option<Opened>,
    stream: Stream,
    problems_only: bool,
    search_open: bool,
    search: String,
    case: bool,
    hits: Vec<u32>,
    hit_ix: usize,
    search_for: (String, bool, usize),
    search_focus: bool,
    follow: bool,
    follow_click: bool,
    pub side: bool,
    sel: Option<(u32, u32)>,
    anchor: Option<u32>,
    scroll_to: Option<u32>,
    flash: Option<(u32, Instant)>,
    pub rect: Rect,
    tools: ToolsState,
    inputs_shown: Option<(String, String)>,
    force_reopen: bool,
    /// Runs sub-tab: the run history and the diff of two runs (GS-11)
    rstate: RunsState,
}

impl Default for Consoles {
    fn default() -> Self {
        Consoles {
            sub: Sub::BuildLog, runs: vec![], scanned_at: None, scanned_for: PathBuf::new(), sel_run: None, sel_step: 0, opened: None, stream: Stream::All,
            problems_only: false, search_open: false, search: String::new(), case: false, hits: vec![], hit_ix: 0, search_for: (String::new(), false, 0), search_focus: false,
            follow: true, follow_click: false, side: false, sel: None, anchor: None, scroll_to: None, flash: None, rect: Rect::NOTHING, tools: ToolsState::default(), inputs_shown: None, force_reopen: false, rstate: RunsState::default(),
        }
    }
}

/// `+1.234 s` from a millisecond count.
pub fn fmt_ms(ms: u32) -> String { format!("+{}.{:03}s", ms / 1000, ms % 1000) }

fn sev_col(p: &Palette, s: FSev) -> Color32 { match s { FSev::Error => p.err, FSev::Warning => p.warn, FSev::Info => p.text } }

/// Does the line contain the text? (case-insensitive unless `case`)
pub fn line_matches(line: &str, needle: &str, case: bool) -> bool {
    if needle.is_empty() { return false; }
    if case { line.contains(needle) } else { line.to_lowercase().contains(&needle.to_lowercase()) }
}

impl Consoles {
    /// Rescans the runs folder (cheap: a directory listing and the small run.json files).
    pub fn rescan(&mut self, proj_dir: &Path) {
        self.runs = runlog::list_runs(proj_dir);
        self.scanned_at = Some(Instant::now());
        self.scanned_for = proj_dir.to_path_buf();
    }

    pub fn latest_run_id(proj_dir: &Path) -> Option<String> { runlog::list_runs(proj_dir).first().map(|r| r.id.clone()) }

    /// Shows one line of a step log (the link from a message, `Msg.log_ref`), switching to the Build Log.
    pub fn show_line(&mut self, run: Option<String>, step: u32, line: u32) {
        self.sub = Sub::BuildLog;
        if run.is_some() { self.sel_run = run; }
        self.sel_step = step;
        self.force_reopen = true;
        self.scroll_to = Some(line);
        self.flash = Some((line, Instant::now()));
        self.sel = Some((line, line));
        self.follow = false;
    }

    /// U-3b: a step's log of a run (the ribbon's Log button), from its first line.
    pub fn show_step(&mut self, run: String, step: u32) {
        self.sub = Sub::BuildLog;
        self.sel_run = Some(run);
        self.sel_step = step;
        self.force_reopen = true;
        self.sel = None;
        self.follow = false;
        self.scroll_to = Some(0);
    }
    /// U-3b: the command lines of a run (Consoles > Tools; the ribbon's Command Line button).
    pub fn show_tools(&mut self, run: String) { self.sub = Sub::Tools; self.sel_run = Some(run); self.force_reopen = true; }
    /// U-3b: the run history (Consoles > Runs).
    pub fn show_runs(&mut self) { self.sub = Sub::Runs; }
    /// U-3b: the diff of two runs (Consoles > Runs), without running anything.
    pub fn compare_runs(&mut self, a: &str, b: &str, dir: &Path) {
        self.sub = Sub::Runs;
        let mut acts = self.rstate.test_cmd("rsel", &format!("{a},{b}"), dir);
        acts.extend(self.rstate.test_cmd("rdiff", "", dir));
        self.apply_runs_actions(acts, None, dir);
    }

    fn cur_run(&self) -> Option<&RunSummary> {
        match &self.sel_run { Some(id) => self.runs.iter().find(|r| &r.id == id).or_else(|| self.runs.first()), None => self.runs.first() }
    }

    fn open_step(&mut self) {
        let Some(run) = self.cur_run() else { self.opened = None; return };
        let step = if self.sel_step == 0 { run.steps.last().map(|s| s.n).unwrap_or(0) } else { self.sel_step };
        let Some(st) = run.steps.iter().find(|s| s.n == step).cloned() else { self.opened = None; return };
        let path = run.dir.join(&st.log);
        let file_len = similera_core::fsx::metadata(&path).map(|m| m.len()).unwrap_or(0);
        match LogReader::open(&path) {
            Ok(mut rd) => {
                let mut problems = vec![];
                for i in 0..rd.len().min(400_000) {
                    if let Ok(t) = rd.text(i) { if flow::classify(&st.tool, &t).0 != FSev::Info { problems.push(i as u32); } }
                }
                self.opened = Some(Opened { path, rd, file_len, opened_at: Instant::now(), problems, view: None, view_key: (Stream::All, false, usize::MAX) });
            }
            Err(_) => self.opened = None,
        }
    }

    /// Test hooks (`con:...` lines of the SIMILERA_INJECT file): drive the controls that need the real mouse otherwise.
    pub fn test_cmd(&mut self, c: &str) {
        let (k, v) = c.split_once('=').unwrap_or((c, ""));
        match k.trim() {
            "build" => self.sub = Sub::BuildLog,
            "tools" => self.sub = Sub::Tools,
            "runs" => self.sub = Sub::Runs,
            "step" => { self.sub = Sub::BuildLog; self.sel_step = v.trim().parse().unwrap_or(0); self.force_reopen = true; self.sel = None; }
            "run" => { self.sub = Sub::BuildLog; self.sel_run = if v.trim().is_empty() { None } else { Some(v.trim().to_string()) }; self.sel_step = 0; self.force_reopen = true; }
            "find" => { self.sub = Sub::BuildLog; self.search_open = true; self.search = v.to_string(); self.search_focus = false; }
            "case" => self.case = !self.case,
            "side" => self.side = !self.side,
            "problems" => self.problems_only = !self.problems_only,
            "stream" => self.stream = match v.trim() { "out" => Stream::Out, "err" => Stream::Err, _ => Stream::All },
            "line" => { let n: u32 = v.trim().parse().unwrap_or(0); self.sub = Sub::BuildLog; self.scroll_to = Some(n); self.sel = Some((n, n)); self.anchor = Some(n); self.follow = false; }
            "follow" => self.follow = !self.follow,
            "rsel" | "rselnew" | "rdiff" | "rback" | "rstep" | "rall" | "rkeep" | "rdel" => { self.sub = Sub::Runs; let dir = if self.scanned_for.as_os_str().is_empty() { PathBuf::from(".") } else { self.scanned_for.clone() }; let acts = self.rstate.test_cmd(k.trim(), v, &dir); self.apply_runs_actions(acts, None, &dir); }
            _ => {}
        }
    }

    /// One line for the state file of the test harness.
    pub fn state_line(&self) -> String {
        let (lines, view, problems) = self.opened.as_ref().map_or((0, 0, 0), |o| (o.rd.len(), o.view.as_ref().map_or(o.rd.len(), |v| v.len()), o.problems.len()));
        format!("con[sub={} run={} step={} lines={} view={} problems={} search={:?}/{} hits={} hit_ix={} follow={} side={} sel={:?} runs={}] {}",
            match self.sub { Sub::BuildLog => "build", Sub::Tools => "tools", Sub::Runs => "runs" }, self.sel_run.as_deref().unwrap_or("latest"), self.sel_step, lines, view, problems,
            self.search, self.search_open, self.hits.len(), self.hit_ix, self.follow, self.side, self.sel, self.runs.len(), self.rstate.state_line())
    }

    /// Should the global Ctrl+F go to the Build Log search (the pointer is over the Consoles panel and the Build Log is the visible sub-tab)?
    pub fn wants_find(&self, pointer: Option<egui::Pos2>) -> bool { self.sub == Sub::BuildLog && pointer.map_or(false, |p| self.rect.contains(p)) }

    pub fn clear_view(&mut self) { self.sel = None; self.anchor = None; self.search.clear(); self.hits.clear(); self.search_open = false; self.inputs_shown = None; }

    pub fn show(&mut self, ui: &mut Ui, p: &Palette, env: &Env, mv: &mut MsgView) -> Out {
        let mut out = Out::default();
        // refresh the run list: after a project change, and twice a second while a run is going
        let stale = self.scanned_for != env.proj_dir || self.scanned_at.map_or(true, |t| t.elapsed() > Duration::from_millis(if env.running { 400 } else { 4000 }));
        if stale {
            let prev_len = self.runs.len();
            self.rescan(env.proj_dir);
            if self.scanned_for != env.proj_dir { self.opened = None; }
            if env.running || self.runs.len() != prev_len { if self.sel_run.is_none() || env.running { self.sel_run = None; self.sel_step = 0; } }
        }
        self.rect = ui.max_rect();
        // sub-tab bar
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            for (s, name) in [(Sub::BuildLog, "Build Log"), (Sub::Tools, "Tools"), (Sub::Runs, "Runs")] {
                let sel = self.sub == s;
                let g = ui.painter().layout_no_wrap(name.into(), FontId::proportional(13.0), p.text);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 18.0, 22.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                crate::a11y::selected(&resp, name, sel);
                if sel { ui.painter().rect_filled(r, CornerRadius::same(4), p.accent_soft); } else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(4), p.hover); }
                ui.painter().text(r.center(), Align2::CENTER_CENTER, name, FontId::proportional(13.0), if sel { p.text } else { p.dim });
                if resp.clicked() { self.sub = s; }
            }
        });
        match self.sub {
            Sub::BuildLog => self.build_log(ui, p, env, mv, &mut out),
            Sub::Tools => self.tools_view(ui, p, env, &mut out),
            Sub::Runs => {
                let acts = self.rstate.show(ui, p, env.proj_dir, env.running);
                self.apply_runs_actions(acts, Some(&mut out), env.proj_dir);
            }
        }
        out
    }

    // ---- Build Log -----------------------------------------------------------------------------------------------------------------

    fn build_log(&mut self, ui: &mut Ui, p: &Palette, env: &Env, mv: &mut MsgView, out: &mut Out) {
        if self.runs.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("No run yet").size(16.0).color(p.dim));
                ui.label(RichText::new("Every step writes its complete raw output to runs/<id>/ in the project folder. Run a step from the Flow Navigator.").color(p.dim));
            });
            return;
        }
        // (re)open the selected step: after a selection change, and while its file grows during a run
        let want_step = { let r = self.cur_run(); r.map(|r| if self.sel_step == 0 { r.steps.last().map(|s| s.n).unwrap_or(0) } else { self.sel_step }).unwrap_or(0) };
        let cur_path = self.cur_run().and_then(|r| r.steps.iter().find(|s| s.n == want_step).map(|s| r.dir.join(&s.log)));
        let need_open = self.force_reopen || match (&self.opened, &cur_path) {
            (None, Some(_)) => true,
            (Some(o), Some(pth)) => &o.path != pth || (env.running && o.opened_at.elapsed() > Duration::from_millis(350) && similera_core::fsx::metadata(&o.path).map(|m| m.len()).unwrap_or(0) != o.file_len),
            (Some(_), None) => true,
            _ => false,
        };
        if need_open { self.force_reopen = false; self.open_step(); }
        if self.opened.is_some() == false && cur_path.is_none() {
            ui.label(RichText::new("This run has no step log.").color(p.dim));
            return;
        }
        let (run_id, step_list, status): (String, Vec<(u32, String, Option<i32>, u64, u64)>, String) = match self.cur_run() {
            Some(r) => (r.id.clone(), r.steps.iter().map(|s| (s.n, s.tool.clone(), s.rc, s.lines, s.dropped)).collect(), r.status.clone()),
            None => return,
        };
        let cur_tool = step_list.iter().find(|s| s.0 == want_step).map(|s| s.1.clone()).unwrap_or_default();
        // GS-12: the stage the selected step belongs to ("Explain this step") and the verbosity the run used
        let (run_target, run_verb) = self.cur_run().map(|r| (r.target.clone(), r.verbosity.clone())).unwrap_or_default();
        let step_key = similera_core::steps::key_of_run(&run_target, &cur_tool);
        // controls
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);

            egui::ComboBox::from_id_salt("bl_run").width(150.0).selected_text(format!("{run_id} {status}")).show_ui(ui, |ui| {
                for r in self.runs.clone() { if ui.selectable_label(r.id == run_id, format!("{}  {}  {}", r.id, r.target, r.status)).clicked() { self.sel_run = Some(r.id.clone()); self.sel_step = 0; self.opened = None; } }
            });

            egui::ComboBox::from_id_salt("bl_step").width(150.0).selected_text(format!("{:02} {}", want_step, cur_tool)).show_ui(ui, |ui| {
                for (n, tool, rc, lines, dropped) in &step_list {
                    let rc_s = match rc { Some(0) => "ok".to_string(), Some(c) => format!("exit {c}"), None => "-".into() };
                    if ui.selectable_label(*n == want_step, format!("{:02} {}   {} lines   {}{}", n, tool, lines, rc_s, if *dropped > 0 { "   truncated" } else { "" })).clicked() { self.sel_step = *n; self.opened = None; self.sel = None; }
                }
            });

            if let Some(k) = step_key {
                if crate::wave::chip_button(ui, p, "Explain step") { ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(crate::STEP_HELP_ID), k.to_string())); ui.ctx().request_repaint(); }
            }
            if run_verb != "normal" { ui.label(RichText::new(format!("verbosity: {run_verb}")).size(11.5).color(p.warn)).on_hover_text("This run used a verbosity level above normal (Settings > Flow), so the log holds more lines than a normal run"); }
            egui::ComboBox::from_id_salt("bl_stream").width(62.0).selected_text(match self.stream { Stream::All => "all", Stream::Out => "out", Stream::Err => "err" }).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.stream, Stream::All, "all streams"); ui.selectable_value(&mut self.stream, Stream::Out, "stdout only"); ui.selectable_value(&mut self.stream, Stream::Err, "stderr only");
            });
            let np = self.opened.as_ref().map_or(0, |o| o.problems.len());
            ui.checkbox(&mut self.problems_only, format!("Problems ({np})")).on_hover_text("Show only lines that are errors or warnings");
            if ui.checkbox(&mut self.follow, "Follow").on_hover_text("Stay at the end while the step runs; scrolling up turns this off").changed() { self.follow_click = true; }
            ui.checkbox(&mut self.side, "Msgs").on_hover_text("Show the Messages list beside the log");
            if crate::wave::chip_button(ui, p, "Find") { self.search_open = true; self.search_focus = true; }
            if crate::wave::chip_button(ui, p, "Copy") { self.copy_selection(ui); out.toast = Some("Copied".into()); }
            if crate::wave::chip_button(ui, p, "Save") { if let Some(o) = &self.opened { if let Some(dst) = crate::dlgutil::FileDialog::new().set_file_name(o.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or("log.log".into())).save_file() { let _ = similera_core::fsx::copy(&o.path, dst); out.toast = Some("Log saved".into()); } } }
            if !crate::web::WEB && crate::wave::chip_button(ui, p, "Raw") { if let Some(o) = &self.opened { let _ = std::process::Command::new("explorer.exe").arg(&o.path).spawn(); } }
            if self.search_open { self.search_inline(ui, p); }
        });
        // keyboard: Ctrl+F opens the search here when the pointer is over the Consoles panel
        let over = ui.rect_contains_pointer(self.rect);
        if over && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) { self.search_open = true; self.search_focus = true; }
        if over && ui.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::C)) { self.copy_selection(ui); out.toast = Some("Copied".into()); }
        let Some(mut o) = self.opened.take() else { return };
        // truncation banner
        if let Some(s) = step_list.iter().find(|s| s.0 == want_step) { if s.4 > 0 { ui.colored_label(p.warn, format!("log truncated: {} lines not stored (the cap per step is 64 MB)", s.4)); } }
        if o.rd.rebuilt { ui.label(RichText::new("The line index was rebuilt from the log (time and stream are not available for lines of this step).").color(p.dim).size(12.0)); }
        // filter view
        let key = (self.stream, self.problems_only, o.rd.len());
        if o.view_key != key {
            o.view_key = key;
            o.view = if self.stream == Stream::All && !self.problems_only { None } else {
                let v: Vec<u32> = (0..o.rd.len() as u32).filter(|&i| {
                    let e = o.rd.entries[i as usize];
                    let s_ok = match self.stream { Stream::All => true, Stream::Out => !e.stderr, Stream::Err => e.stderr };
                    s_ok && (!self.problems_only || o.problems.binary_search(&i).is_ok())
                }).collect();
                Some(v)
            };
        }
        let total = o.view.as_ref().map_or(o.rd.len(), |v| v.len());
        // search hits
        if self.search_open && !self.search.is_empty() {
            let k = (self.search.clone(), self.case, o.rd.len() * 7 + o.view.as_ref().map_or(0, |v| v.len()));
            if self.search_for != k {
                self.search_for = k;
                self.hits.clear();
                for pos in 0..total {
                    let line = o.view.as_ref().map_or(pos as u32, |v| v[pos]);
                    if let Ok(t) = o.rd.text(line as usize) { if line_matches(&t, &self.search, self.case) { self.hits.push(line); } }
                }
                self.hit_ix = self.hit_ix.min(self.hits.len().saturating_sub(1));
            }
        } else { self.hits.clear(); }
        let msg_for = |line: u32| -> Option<usize> {
            env.msgs.iter().position(|m| m.log_ref == Some((want_step, line)) && run_of(env.marks, env.msgs.iter().position(|x| std::ptr::eq(x, m)).unwrap_or(0)).as_deref().map_or(true, |r| r == run_id))
        };
        let side_w = if self.side { (ui.available_width() * 0.4).clamp(280.0, 520.0) } else { 0.0 };
        let mut clicked_line: Option<(u32, bool)> = None;
        let scroll_target = self.scroll_to.take();
        ui.horizontal_top(|ui| {
            let log_w = ui.available_width() - side_w - if self.side { 8.0 } else { 0.0 };
            // top-down: the rows go one below the other (allocate_ui would inherit the row's left-to-right layout and put every line after
            // the first to the right of it, out of view: ew9)
            ui.allocate_ui_with_layout(vec2(log_w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(log_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut sa = egui::ScrollArea::vertical().id_salt("buildlog").auto_shrink([false, false]).stick_to_bottom(self.follow && scroll_target.is_none());
                if let Some(line) = scroll_target {
                    let pos = match &o.view { None => line as usize, Some(v) => v.binary_search(&line).unwrap_or_else(|e| e.min(v.len().saturating_sub(1))) };
                    sa = sa.vertical_scroll_offset((pos as f32 * ROW_H - ui.available_height() / 3.0).max(0.0));
                }
                let res = sa.show_rows(ui, ROW_H, total, |ui, range| {
                    for pos in range {
                        let line = o.view.as_ref().map_or(pos as u32, |v| v[pos]);
                        let e = o.rd.entries[line as usize];
                        let text = o.rd.text(line as usize).unwrap_or_default();
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                        crate::a11y::lazy(&resp, true, || format!("Log line {}: {}", line + 1, text.trim()));
                        let selected = self.sel.map_or(false, |(a, b)| line >= a.min(b) && line <= a.max(b));
                        let is_hit = self.hits.binary_search(&line).is_ok();
                        if selected { ui.painter().rect_filled(r, CornerRadius::ZERO, p.accent_soft); }
                        if let Some((fl, at)) = self.flash { if fl == line && at.elapsed() < Duration::from_millis(1800) { ui.painter().rect_filled(r, CornerRadius::ZERO, p.warn.gamma_multiply(0.30)); ui.ctx().request_repaint_after(Duration::from_millis(100)); } }
                        if is_hit { ui.painter().rect_filled(r, CornerRadius::ZERO, p.sel.gamma_multiply(0.55)); }
                        if self.hits.get(self.hit_ix) == Some(&line) { ui.painter().rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, p.accent), egui::StrokeKind::Inside); }
                        let has_msg = msg_for(line).is_some();
                        ui.painter().text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, format!("{:>6}", line + 1), crate::fonts::mono(11.5), p.dim);
                        if has_msg { ui.painter().circle_filled(pos2(r.left() + 62.0, r.center().y), 3.0, p.accent); }
                        ui.painter().text(pos2(r.left() + 72.0, r.center().y), Align2::LEFT_CENTER, fmt_ms(e.t_ms), crate::fonts::mono(11.5), p.dim);
                        ui.painter().text(pos2(r.left() + 136.0, r.center().y), Align2::LEFT_CENTER, if e.stderr { "err" } else { "out" }, crate::fonts::mono(11.5), if e.stderr { p.warn } else { p.dim });
                        let (sev, _) = flow::classify(&cur_tool, &text);
                        let col = sev_col(p, sev);
                        ui.painter().with_clip_rect(Rect::from_min_max(pos2(r.left() + 168.0, r.top()), r.right_bottom())).text(pos2(r.left() + 168.0, r.center().y), Align2::LEFT_CENTER, text.replace('\t', "    "), crate::fonts::mono(12.5), col);
                        if resp.clicked() { clicked_line = Some((line, ui.input(|i| i.modifiers.shift))); }
                        resp.context_menu(|ui| {
                            if ui.button("Copy line").clicked() { crate::export::copy_text(ui.ctx(), text.clone()); ui.close(); }
                            if ui.button("Copy selection (Ctrl+Shift+C)").clicked() { clicked_line = Some((line, false)); crate::export::copy_text(ui.ctx(), text.clone()); ui.close(); }
                        });
                    }
                });
                // follow-tail: on while at the end; a scroll up turns it off (unless the user just clicked the checkbox)
                if self.follow_click { self.follow_click = false; }
                else if scroll_target.is_none() {
                    let max = (res.content_size.y - res.inner_rect.height()).max(0.0);
                    let at_end = res.state.offset().y >= max - 2.0;
                    if self.follow && !at_end && ui.input(|i| i.smooth_scroll_delta.y > 0.0) { self.follow = false; }
                    if !self.follow && at_end && env.running { self.follow = true; }
                }
            });
            if self.side {
                ui.add_space(4.0);
                ui.allocate_ui_with_layout(vec2(side_w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(side_w);
                    egui::Frame::new().stroke(Stroke::new(1.0, p.border)).show(ui, |ui| {
                        ui.set_min_height(ui.available_height());
                        let o2 = msgview::list(ui, p, mv, env.msgs, "");
                        if let Some(j) = o2.jump { out.jump = Some(j); }
                        if let Some(s) = o2.suppress { out.suppress = Some(s); }
                        if let Some(i) = o2.show_log {
                            if let Some((st, ln)) = env.msgs[i].log_ref { let run = run_of(env.marks, i); self.show_line(run, st, ln); }
                        }
                    });
                });
            }
        });
        if let Some((line, shift)) = clicked_line {
            if shift { let a = self.anchor.unwrap_or(line); self.sel = Some((a, line)); } else { self.anchor = Some(line); self.sel = Some((line, line)); }
            // log line -> its parsed message
            if let Some(mi) = msg_for(line) { out.select_msg = Some(mi); }
        }
        self.opened = Some(o);
    }

    fn copy_selection(&mut self, ui: &Ui) {
        let (Some(o), Some((a, b))) = (self.opened.as_mut(), self.sel) else { return };
        let (lo, hi) = (a.min(b) as usize, (a.max(b) as usize).min(o.rd.len().saturating_sub(1)));
        let text: Vec<String> = (lo..=hi).filter_map(|i| o.rd.text(i).ok()).collect();
        crate::export::copy_text(ui.ctx(), text.join("\n"));
    }

    fn search_inline(&mut self, ui: &mut Ui, p: &Palette) {
        {
            ui.separator();
            let r = ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(200.0).hint_text("find in this step log"));
            if self.search_focus { r.request_focus(); self.search_focus = false; }
            ui.checkbox(&mut self.case, "Aa").on_hover_text("Match case");
            let n = self.hits.len();
            ui.label(RichText::new(if self.search.is_empty() { String::new() } else if n == 0 { "no match".into() } else { format!("{} of {}", self.hit_ix + 1, n) }).color(p.dim));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let shift = ui.input(|i| i.modifiers.shift);
            let f3 = ui.input(|i| i.key_pressed(egui::Key::F3));
            let next = (ui.small_button("Next").clicked() || ((enter || f3) && !shift)) && n > 0;
            let prev = (ui.small_button("Prev").clicked() || ((enter || f3) && shift)) && n > 0;
            if next { self.hit_ix = (self.hit_ix + 1) % n; self.scroll_to = Some(self.hits[self.hit_ix]); self.follow = false; }
            if prev { self.hit_ix = (self.hit_ix + n - 1) % n; self.scroll_to = Some(self.hits[self.hit_ix]); self.follow = false; }
            if ui.small_button("x").on_hover_text("Close (Esc)").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) { self.search_open = false; }
        }
    }

    // ---- Runs ----------------------------------------------------------------------------------------------------------------------

    /// What the Runs sub-tab asked for: open a run or a line in the Build Log, rescan after a delete or a Keep change, a toast.
    fn apply_runs_actions(&mut self, acts: Vec<runs_view::Action>, out: Option<&mut Out>, proj_dir: &Path) {
        let mut out = out;
        for a in acts {
            match a {
                runs_view::Action::OpenLog(id) => { self.sel_run = Some(id); self.sel_step = 0; self.opened = None; self.sub = Sub::BuildLog; }
                runs_view::Action::ShowLine { run, step, line } => self.show_line(Some(run), step, line),
                runs_view::Action::Changed => { self.rescan(proj_dir); self.opened = None; if let Some(id) = &self.sel_run { if !self.runs.iter().any(|r| &r.id == id) { self.sel_run = None; self.sel_step = 0; } } }
                runs_view::Action::Toast(t) => { if let Some(o) = out.as_deref_mut() { o.toast = Some(t); } }
            }
        }
    }
    // ---- Tools ---------------------------------------------------------------------------------------------------------------------

    fn tools_view(&mut self, ui: &mut Ui, p: &Palette, env: &Env, out: &mut Out) {
        let Some(t) = env.tools else {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| { ui.colored_label(p.err, "No tool bundle found."); ui.label(RichText::new("Set the tool folder in Tools > Settings or the SIMILERA_BUNDLE environment variable.").color(p.dim)); });
            return;
        };
        self.tools.ensure(t);
        let rows = tool_rows(t);
        let versions = self.tools.versions.lock().unwrap().clone();
        let latest = self.runs.first().cloned();
        let cmd_ok = Path::new(&std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("cmd.exe").fs_exists();
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            egui::Grid::new("tools_grid").striped(true).num_columns(6).spacing([16.0, 6.0]).show(ui, |ui| {
                for h in ["Tool", "Role", "Version", "Path", "Licence (THIRD_PARTY.md)", "Last run"] { ui.label(RichText::new(h).color(p.dim).size(12.0)); }
                ui.end_row();
                for r in &rows {
                    let exists = r.path.fs_exists();
                    ui.label(RichText::new(r.name).strong().color(if exists { p.text } else { p.err }));
                    cell(ui, 300.0, egui::Label::new(RichText::new(r.role).size(12.5)).truncate()).on_hover_text(r.role);
                    let v = versions.iter().find(|(n, _)| *n == r.name).map(|(_, v)| v.clone());
                    let vt = match (&v, exists) { (_, false) => RichText::new("missing").color(p.err), (Some(v), _) => RichText::new(v.clone()), (None, _) => RichText::new("checking...").color(p.dim) };
                    let full = v.clone().unwrap_or_default();
                    cell(ui, 250.0, egui::Label::new(vt).truncate()).on_hover_text(full);
                    let shown = r.path.display().to_string();
                    cell(ui, 320.0, egui::Label::new(RichText::new(if exists { shown.clone() } else { format!("{shown}  (not found: set the tool folder in Settings)") }).monospace().size(11.5).color(if exists { p.dim } else { p.err })).truncate()).on_hover_text(shown.clone());
                    ui.label(RichText::new(r.licence).size(12.0));
                    let last = latest.as_ref().and_then(|run| run.steps.iter().rev().find(|s| s.tool == r.step).map(|s| (run.id.clone(), s.clone())));
                    ui.label(match &last { Some((id, s)) => format!("{}  exit {}  {:.1} s", id, s.rc.map_or("-".into(), |c| c.to_string()), s.secs), None => "-".into() });
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(match &latest { Some(r) => format!("Commands of the latest run  (verbosity: {})", r.verbosity), None => "Commands of the latest run".to_string() }).color(p.dim).size(12.0));
            match &latest {
                None => { ui.label(RichText::new("No run yet.").color(p.dim)); }
                Some(run) => {
                    let cmds = read_commands(&run.dir);
                    for (k, c) in cmds.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new(format!("{:02} {}", k + 1, c.tool)).monospace().color(p.accent));
                            ui.label(RichText::new(format!("exit {}  {:.1} s", c.rc.map_or("-".into(), |x| x.to_string()), c.secs)).color(p.dim).size(12.0));
                            if ui.small_button("Copy command").clicked() { crate::export::copy_text(ui.ctx(), c.line.clone()); out.toast = Some("Command copied".into()); }
                            let script = run.dir.join("steps").join(format!("{:02}-{}.cmd", k + 1, runlog::file_stem(&c.tool)));
                            let script_text = similera_core::fsx::read_to_string(&script).ok();
                            let usable = script_text.as_deref().map_or(false, |t| !t.contains("Step script not generated"));
                            if ui.small_button("Show the script").clicked() { if let Some(t) = &script_text { self.inputs_shown = Some((script.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), t.clone())); } }
                            if cmd_ok && usable && ui.small_button("Run in terminal").on_hover_text("Opens a console window that runs this step by hand, with the IDE's minimal environment").clicked() {
                                if let Err(e) = run_in_terminal(&script) { out.toast = Some(format!("Could not open a terminal: {e}")); }
                            } else if cmd_ok && !usable && script_text.is_some() { ui.label(RichText::new("no script (FLW-002)").color(p.warn).size(12.0)); }
                        });
                        cell(ui, ui.available_width().max(200.0) - 12.0, egui::Label::new(RichText::new(&c.line).monospace().size(11.0).color(p.dim)).truncate()).on_hover_text(c.line.clone());
                    }
                    // generated inputs
                    ui.add_space(6.0);
                    ui.label(RichText::new("Generated inputs of the latest run (read-only)").color(p.dim).size(12.0));
                    let mut files: Vec<PathBuf> = similera_core::fsx::read_dir(run.dir.join("inputs")).into_iter().flatten().flatten().map(|e| e.path()).collect();
                    files.sort();
                    ui.horizontal_wrapped(|ui| {
                        for f in files {
                            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            if ui.small_button(&name).clicked() { self.inputs_shown = Some((name.clone(), read_head(&f, 400))); }
                        }
                    });
                }
            }
            if let Some((title, text)) = &self.inputs_shown {
                ui.add_space(4.0);
                ui.label(RichText::new(title).monospace().color(p.accent));
                egui::Frame::new().fill(p.editor).stroke(Stroke::new(1.0, p.border)).inner_margin(6.0).show(ui, |ui| {
                    egui::ScrollArea::both().id_salt("inputs_view").max_height(220.0).show(ui, |ui| { ui.add(egui::Label::new(RichText::new(text).monospace().size(12.0)).selectable(true)); });
                });
            }
            ui.add_space(10.0);
            ui.collapsing("What each block of our Yosys script does", |ui| {
                for (head, body) in YOSYS_NOTES { ui.label(RichText::new(*head).monospace().color(p.accent)); ui.label(RichText::new(*body).size(12.5)); ui.add_space(4.0); }
            });
        });
    }
}

/// A left-aligned label of a fixed width (long text is cut with an ellipsis; the full text is the hover text).
fn cell(ui: &mut Ui, w: f32, label: egui::Label) -> egui::Response {
    ui.allocate_ui_with_layout(vec2(w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(label)).inner
}

// ---- tools table data ----------------------------------------------------------------------------------------------------------------

struct ToolRow { name: &'static str, step: &'static str, role: &'static str, path: PathBuf, licence: &'static str, version_args: Option<&'static [&'static str]> }

fn tool_rows(t: &Tools) -> Vec<ToolRow> {
    vec![
        ToolRow { name: "yosys", step: "yosys", role: "synthesis: HDL to LUTs and flip-flops (SystemVerilog through the slang front end)", path: t.yosys.clone(), licence: "ISC", version_args: Some(&["-V"]) },
        ToolRow { name: "nextpnr-himbaechel", step: "nextpnr-himbaechel", role: "place and route for Artix-7 with the chip database", path: t.nextpnr.clone(), licence: "ISC (Windows build modified)", version_args: Some(&["-V"]) },
        ToolRow { name: "fpga-as", step: "fpga-as", role: "turns the routed design (FASM) into the bitstream", path: t.fpga_as.clone(), licence: "Apache-2.0", version_args: None },
        ToolRow { name: "iverilog", step: "iverilog", role: "compiles testbench and design for simulation", path: t.iverilog.clone(), licence: "GPL-2.0", version_args: Some(&["-V"]) },
        ToolRow { name: "vvp", step: "vvp", role: "runs the compiled simulation", path: t.vvp.clone(), licence: "GPL-2.0", version_args: Some(&["-V"]) },
        ToolRow { name: "openFPGALoader", step: "ofl", role: "detects the board and loads the bitstream", path: t.loader.clone(), licence: "Apache-2.0", version_args: Some(&["-V"]) },
    ]
}

#[derive(Default)]
struct ToolsState { root: PathBuf, versions: Arc<Mutex<Vec<(&'static str, String)>>> }

impl ToolsState {
    /// Starts the version probes once per bundle on a worker thread (each is killed after 5 s: `version probe failed`).
    fn ensure(&mut self, t: &Tools) {
        if self.root == t.root { return; }
        self.root = t.root.clone();
        self.versions.lock().unwrap().clear();
        let rows = tool_rows(t);
        let store = self.versions.clone();
        similera_core::task::spawn(move || {
            for r in rows {
                let v = match (r.path.fs_exists(), r.version_args) {
                    (false, _) => "missing".to_string(),
                    (true, None) => "not reported (the tool has no version flag)".to_string(),
                    (true, Some(args)) => probe_version(&r.path, args),
                };
                store.lock().unwrap().push((r.name, v));
            }
        });
    }
}

/// Version text of a tool (one implementation, shared with Check Environment: `doctor::probe_version`, killed after 5 s).
fn probe_version(exe: &Path, args: &[&str]) -> String { similera_core::doctor::probe_version(exe, args) }

struct CmdLine { tool: String, rc: Option<i64>, secs: f64, line: String }

/// The commands of a run folder (`commands.jsonl`), each as a line that works in a new terminal.
fn read_commands(run_dir: &Path) -> Vec<CmdLine> {
    let Ok(text) = similera_core::fsx::read_to_string(run_dir.join("commands.jsonl")) else { return vec![] };
    text.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).map(|v| {
        let args: Vec<String> = v["args"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        let exe = v["exe"].as_str().unwrap_or("").to_string();
        CmdLine { tool: v["tool"].as_str().unwrap_or("").to_string(), rc: v["rc"].as_i64(), secs: v["secs"].as_f64().unwrap_or(0.0), line: format!("cd /d \"{}\" && {}", v["cwd"].as_str().unwrap_or("."), similera_core::cmdlog::command_line(&exe, &args)) }
    }).collect()
}

fn read_head(path: &Path, max_lines: usize) -> String {
    match similera_core::fsx::read(path) { Ok(b) => String::from_utf8_lossy(&b).lines().take(max_lines).collect::<Vec<_>>().join("\n"), Err(e) => format!("cannot read {}: {e}", path.display()) }
}

/// Opens a console window on a generated step script and nothing else (user-initiated).
#[cfg(not(windows))]
fn run_in_terminal(script: &Path) -> std::io::Result<()> {
    // SIMILERA Web (report 78): no console window outside Windows (the browser has none)
    let _ = script;
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "a console window is only available in the Windows desktop program"))
}
/// Opens a console window on a generated step script and nothing else (user-initiated).
#[cfg(windows)]
fn run_in_terminal(script: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let sys = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    std::process::Command::new(format!("{sys}\\System32\\cmd.exe")).raw_arg(format!("/s /k \"\"{}\"\"", script.display())).creation_flags(0x0000_0010).spawn().map(|_| ())
}

/// Own plain-language notes (spec 4.10); the one measured fact is in `docs/research/measurements/k2/results.md`.
const YOSYS_NOTES: &[(&str, &str)] = &[
    ("read_slang / read_verilog", "Reads your design. SystemVerilog goes through the slang front end, which also checks the code and reports problems such as delays that hardware cannot do."),
    ("synth_xilinx -flatten -run :prepare, proc, flatten, tribuf -logic", "Reads the cell library, turns always blocks into registers and logic, merges the module hierarchy into one flat design, and turns tri-state buses inside the chip into plain multiplexers (the FPGA has no internal tri-state wires). Doing this before the design check means a correct tri-state bus is not reported as \"conflicting drivers\"."),
    ("synth_xilinx -flatten -run prepare:map_luts", "Turns the design into simple logic: it works out registers, memories and arithmetic so it can be optimised as a whole."),
    ("opt_expr -mux_undef -noclkinv, abc -luts 2:2,3,6:5,10,20", "ABC is the logic optimiser. It rewrites the logic into look-up tables (LUTs), the small truth tables an FPGA is made of, with up to six inputs. Our script uses this plain ABC step because the standard Xilinx script's ABC9 variant fails in the Windows build (measured: it ends with return code 3), at the cost of roughly 6% more LUTs and about 10% lower maximum clock on the Hazard3 test design."),
    ("clean, xilinx_srl -fixed -minlen 3", "Removes leftover unused cells and turns delay chains of flip-flops into the FPGA's shift-register cells."),
    ("techmap -map +/xilinx/lut_map.v -map +/xilinx/cells_map.v", "Replaces the generic LUT and register cells with the exact cell types of the Xilinx 7-series library, so the next tool knows the real parts."),
    ("xilinx_dffopt, opt_lut_ins -tech xilinx", "Small clean-ups: merges flip-flop controls into the cells that support them and trims LUT inputs that never matter."),
    ("synth_xilinx -run finalize:", "Final tidy-up and checks of the mapped design."),
    ("write_json", "Writes the result as a netlist file (JSON) that nextpnr reads for place and route."),
];

#[cfg(test)]
mod tests {
    use super::*;
    /// The Build Log draws one row per line, one below the other (ew9: the rows were laid out left to right, because the log column inherited
    /// the `horizontal_top` layout of the log-and-messages row, so only line 1 was visible; on the desktop and in the browser alike).
    #[test]
    fn build_log_rows_stack_vertically() {
        let d = std::env::temp_dir().join(format!("similera-con-rows-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d); similera_core::fsx::create_dir_all(&d).unwrap();
        let mut run = runlog::Run::create(&d, "sim", "tb").unwrap();
        let l = run.begin_step("vvp").unwrap();
        for i in 0..5 { l.push_raw(format!("line {i}\n").as_bytes(), false); }
        run.end_step(&l, Some(0), 0.1);
        run.finish("ok", None);
        let mut c = Consoles::default();
        let (p, mut mv) = (crate::theme::palette(true), MsgView::default());
        let env = Env { proj_dir: &d, tools: None, running: false, msgs: &[], marks: &[] };
        for side in [false, true] {
            c.side = side;
            let out = crate::a11y::testing::run_surface(vec2(1200.0, 600.0), |ui| { let _ = c.show(ui, &p, &env, &mut mv); });
            let u = out.platform_output.accesskit_update.expect("accesskit tree");
            let mut rows: Vec<(String, f64, f64)> = u.nodes.iter().filter_map(|(_, n)| {
                let lab = n.label()?.to_string();
                if !lab.starts_with("Log line ") { return None; }
                let b = n.bounds()?; Some((lab, b.y0, b.x0))
            }).collect();
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(rows.len(), 5, "side={side}: {rows:?}");
            for w in rows.windows(2) { assert!(w[1].1 > w[0].1 && (w[1].2 - w[0].2).abs() < 0.5, "side={side}: rows not one below the other: {rows:?}"); }
        }
        let _ = similera_core::fsx::remove_dir_all(&d);
    }
    #[test]
    fn time_format() { assert_eq!(fmt_ms(0), "+0.000s"); assert_eq!(fmt_ms(61_234), "+61.234s"); }
    #[test]
    fn search_matching() {
        assert!(line_matches("Executing ABC pass (technology mapping using ABC).", "executing abc pass", false));
        assert!(!line_matches("Executing ABC pass", "executing abc pass", true));
        assert!(!line_matches("x", "", false));
    }
    #[test]
    fn run_of_picks_the_run_that_was_current_at_that_message() {
        let marks = vec![(0, Some("a".to_string())), (5, Some("b".to_string())), (9, None)];
        assert_eq!(run_of(&marks, 2).as_deref(), Some("a"));
        assert_eq!(run_of(&marks, 5).as_deref(), Some("b"));
        assert_eq!(run_of(&marks, 7).as_deref(), Some("b"));
        assert_eq!(run_of(&marks, 20), None);
    }
    #[test]
    fn commands_read_back_from_a_run_folder() {
        let d = std::env::temp_dir().join(format!("similera-con-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d); similera_core::fsx::create_dir_all(&d).unwrap();
        similera_core::fsx::write(d.join("commands.jsonl"), "{\"format\":1,\"tool\":\"yosys\",\"exe\":\"yosys.exe\",\"args\":[\"-q\",\"a b.ys\"],\"cwd\":\"C:/p\",\"rc\":0,\"secs\":1.5}\n").unwrap();
        let v = read_commands(&d);
        assert_eq!(v.len(), 1);
        assert!(v[0].line.contains("yosys.exe") && v[0].line.contains("a b.ys") && v[0].line.starts_with("cd /d"));
        let _ = similera_core::fsx::remove_dir_all(&d);
    }
}

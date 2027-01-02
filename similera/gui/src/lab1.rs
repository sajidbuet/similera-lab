// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// G-05 (report 64 section 9; author's choices 2026-12-12): the Lab 1 walkthrough inside the app, in two forms from one text:
// - the guided panel (`Tab::Lab`, right-hand pane): the steps, a "Do it" button per step that starts the action, and a tick that is set
//   from the project on disk (files, run folders, the bitstream's state) or, for the reading steps, by the student;
// - the page (`Tab::LabPage`, central area, Help menu): the same steps as read-only text.
// Report 75 stage P1 (author's go 2026-12-13): the lab is data. The text and the checks are read from a lab file (core `lab.rs`, strict
// JSON): the project's own `lab.simlab` when it has one, else the built-in Lab 1 (`core/labs/lab1.simlab`). A TA edits the file and the
// panel reads it again within a few seconds; no rebuild. Ticks are kept per lab id and project folder (`lab-progress.txt` in the settings
// folder), by step id; the G-05 file `lab1-progress.txt` (bits by step order) is read once for Lab 1.
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
use crate::icons::{self, Icon};
use crate::theme::Palette;
use eframe::egui::{self, vec2, Align2, CornerRadius, FontId, RichText, Sense, Stroke, Ui};
use similera_core::lab::{self, Cell, Check, Do, Facts, Lab, LabError};
use similera_core::labkey::SessionKey;
use similera_core::labrun::Practice;
use similera_core::notebook::{self, Answers};
use std::path::{Path, PathBuf};
use std::time::SystemTime; use web_time::Instant;

/// Where the shown lab came from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source { Builtin, Project(PathBuf, Option<SystemTime>) }

impl Source {
    /// The file's name for the panel.
    pub fn name(&self) -> String { match self { Source::Builtin => "built-in Lab 1".into(), Source::Project(p, _) => p.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string()) } }
}

/// The walkthrough's state: the lab, its source, a reading error, the steps done (they stay done once found, so later changes, such as
/// part B's edits, do not untick part A), and the step the student opened.
/// The walkthrough's state. `hash`: the SHA-256 of the shown file's bytes; `files`: the lab files of the project folder; `chosen`: the one
/// the student picked when there are several.
/// Make Submission: the student id (kept in the project folder, `STUDENT_FILE`), the text box while it is typed, the submission code of
/// the project as it is now (computed with the checks), and the last zip made (path, SHA-256, code) or the error.
/// `why_no_code`: why the code is not shown now (unsaved files, a bitstream older than the files, a lab file that does not read); `confirm`:
/// the zip exists and the next click replaces it; `published`: the SHA-256 the student pasted to compare (report 76 fixes c, h, k).
#[derive(Default)]
pub struct Submit { pub student: String, pub typing: String, pub editing: bool, pub code: String, pub why_no_code: String, pub confirm: bool, pub published: String, pub last: Option<Result<(PathBuf, String, String), String>>, /** Make Submission asked: the shell saves all files, then submits (true: replace) */ pub save_then: Option<bool>, /** the sign-off QR window is open */ pub show_qr: bool, /** Open the form: the confirmation window is open, the student ticked "I am ...", the result of the last launch */ pub show_form: bool, pub form_me: bool, pub form_note: String, /** scroll the panel to Submit at the next frame */ pub jump: bool, /** Finish and clear: the zip is on Teams, the id typed to confirm */ pub uploaded: bool, pub clear_typed: String, /** Delete permanently asked: the shell deletes these files and the project */ pub clear: Option<Vec<PathBuf>>, /** Save for later: the file written, or the error */ pub saved: Option<Result<PathBuf, String>>, pub saved_uploaded: bool, pub saved_typed: String }

use lab::STUDENT_FILE;
/// The project's chosen lab file (a dot file: Archive Project leaves it out).
const CHOICE_FILE: &str = ".lab-choice";

/// `session`: the ids of the people at the PC in Lab PC mode (set by the shell every frame; empty when the mode is off).
pub struct State { pub session: String, /** the TA session key (author 2026-12-16, option 1): in memory only, kept across projects until SIMILERA closes; never written, logged or dumped */ pub key: Option<SessionKey>, /** the masked field while the TA types the key (cleared at Set), and why the key was refused */ key_typing: String, key_err: String, /** the lab as read (`lab` is it with the student's variant applied) */ pub base: Lab, pub lab: Lab, pub source: Source, pub error: Option<LabError>, /** progress was cleared because the file changed */ pub reset_note: Option<String>, pub sub: Submit, pub done: Vec<String>, pub open: Option<String>, /** "Show me" running */ pub guide: Option<crate::guide::Guide>, pub hash: String, pub files: Vec<PathBuf>, pub chosen: Option<PathBuf>, dir: PathBuf, at: Option<Instant>, loaded: bool, /** Check Lab: iverilog and vvp (set by the shell each frame), files unsaved (the shell), the shell is asked to save all files, the run waiting or running, the saved results, the fingerprint of the files now, the last error */ pub sim_tools: Option<(PathBuf, PathBuf)>, pub unsaved: bool, pub checklab_save: bool, pub checklab: Option<CheckLab>, pub practice: Vec<Practice>, fp_now: String, pub checklab_err: Option<String>, /** the notebook (P3): the answers as read or typed, why they cannot be read, typed but not yet written (written 1 s after the last key), the answer cell being edited, the Markdown cache, the project images (generation, signature, a scan is due), a link waiting for the student's yes, the last Make Report, the files of `file` cells as read */ pub nb: Notebook }

/// The notebook's state in the panel (report 75 P3).
#[derive(Default)]
pub struct Notebook { pub answers: Option<Answers>, pub err: Option<String>, pub dirty: Option<Instant>, pub editing: Option<String>, md: egui_commonmark::CommonMarkCache, img_gen: u64, img_sig: String, img_due: bool, pub link_ask: Option<String>, pub report: Option<Result<PathBuf, String>>, files: std::collections::HashMap<String, Option<(String, usize)>> }

/// A Check Lab run: the testbench and groups, waiting for the files to be saved (`rx` None) or running.
pub struct CheckLab { pub tb: String, pub groups: Vec<String>, rx: Option<std::sync::mpsc::Receiver<Result<Practice, String>>> }

impl Default for State {
    fn default() -> Self { State { session: String::new(), key: None, key_typing: String::new(), key_err: String::new(), base: builtin(), lab: builtin(), source: Source::Builtin, error: None, reset_note: None, sub: Submit::default(), done: vec![], open: None, guide: None, hash: lab::lab_file_hash(lab::LAB1.as_bytes()), files: vec![], chosen: None, dir: PathBuf::new(), at: None, loaded: false, sim_tools: None, unsaved: false, checklab_save: false, checklab: None, practice: vec![], fp_now: String::new(), checklab_err: None, nb: Notebook::default() } }
}

pub fn builtin() -> Lab { lab::parse(lab::LAB1).expect("the built-in Lab 1 reads (tested)") }

fn mtime(p: &Path) -> Option<SystemTime> { similera_core::fsx::metadata(p).and_then(|m| m.modified()).ok() }
fn read(p: &Path) -> String { similera_core::fsx::read_to_string(p).unwrap_or_default() }

/// The lab of a project folder: the chosen lab file if it is still there, else the first (`lab::project_labs`: lab.simlab first), else the
/// built-in Lab 1; with the SHA-256 of the shown file's bytes. A file that cannot be read falls back to the built-in Lab 1 (the error is
/// returned; the hash is still the file's, so a TA can see which copy is broken).
pub fn load_lab(dir: &Path, chosen: Option<&Path>) -> (Lab, Source, Option<LabError>, String) {
    let files = lab::project_labs(dir);
    let f = chosen.filter(|c| files.iter().any(|x| x == c)).map(Path::to_path_buf).or_else(|| files.first().cloned());
    let Some(f) = f else { return (builtin(), Source::Builtin, None, lab::lab_file_hash(lab::LAB1.as_bytes())) };
    let bytes = similera_core::fsx::read(&f).unwrap_or_default();
    let hash = lab::lab_file_hash(&bytes);
    let src = Source::Project(f.clone(), mtime(&f));
    match lab::parse(&String::from_utf8_lossy(&bytes)) { Ok(l) => (l, src, None, hash), Err(e) => (builtin(), src, Some(e), hash) }
}

fn progress_file() -> PathBuf { crate::config::dir().join("lab-progress.txt") }
/// Forgets every lab's progress of a project folder (Finish and clear).
pub fn forget(dir: &Path) {
    let k = key(dir);
    let f = progress_file();
    let lines: Vec<String> = read(&f).lines().filter(|x| x.split('\t').nth(1) != Some(k.as_str())).map(String::from).collect();
    if f.fs_is_file() { let _ = similera_core::fsx::write(&f, lines.join("\n") + "\n"); }
}
fn old_progress_file() -> PathBuf { crate::config::dir().join("lab1-progress.txt") }
fn key(dir: &Path) -> String { dir.to_string_lossy().to_lowercase() }

/// The saved steps done of this lab in this project folder (lines "<lab id>\t<folder>\t<file SHA-256>\t<id,id,...>"). Progress belongs to
/// one exact lab file (author 2026-12-13): when the file's SHA-256 differs from the one saved with the progress (the file was edited,
/// swapped, or edited and put back), every tick of this lab in this folder is cleared and the note says so; ticks earned under another
/// copy never come back. For the built-in Lab 1 without a line, the G-05 file (lines "<bits>\t<folder>") is read once.
pub fn load(file: &Path, old: &Path, l: &Lab, dir: &Path, hash: &str) -> (Vec<String>, Option<String>) {
    let k = key(dir);
    let line = read(file).lines().map(String::from).find(|x| { let mut it = x.splitn(4, '\t'); it.next() == Some(l.id.as_str()) && it.next() == Some(k.as_str()) });
    if let Some(x) = line {
        let mut it = x.splitn(4, '\t').skip(2);
        let (h, ids) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
        let ids_of = |s: &str| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>();
        if h == hash { return (ids_of(ids), None); }
        // the built-in Lab 1 of an earlier SIMILERA: same steps and checks, only the wording changed
        if l.id == "lab1" && hash == lab::lab_file_hash(lab::LAB1.as_bytes()) && lab::LAB1_EARLIER.contains(&h) { return (ids_of(ids), None); }
        // a line written before progress carried the hash (third field: the ids): kept once, then saved with the hash
        if !(h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())) { return (ids_of(h), None); }
        let short = |s: &str| s.get(..12).unwrap_or(s).to_string();
        return (vec![], Some(format!("The lab file is not the one this progress was made with (SHA-256 {} before, {} now): every tick of {} in this project was cleared. Use the file your TA gave out, unchanged.", short(h), short(hash), l.id)));
    }
    if l.id != "lab1" || hash != lab::lab_file_hash(lab::LAB1.as_bytes()) { return (vec![], None); }
    let bits: u64 = read(old).lines().filter_map(|x| x.split_once('\t')).find(|(_, d)| *d == k).and_then(|(b, _)| b.parse().ok()).unwrap_or(0);
    (l.steps().enumerate().filter(|(i, _)| *i < 64 && bits & (1 << i) != 0).map(|(_, s)| s.id.clone()).collect(), None)
}

/// Writes the steps done of this lab in this folder with the lab file's SHA-256, keeping the other lines (the line stays even with no
/// step done, so that a later change of the file is seen).
pub fn save(file: &Path, lab_id: &str, dir: &Path, hash: &str, ids: &[String]) {
    let k = key(dir);
    let mut lines: Vec<String> = read(file).lines().filter(|x| { let mut it = x.splitn(4, '\t'); !(it.next() == Some(lab_id) && it.next() == Some(k.as_str())) }).map(String::from).collect();
    lines.push(format!("{lab_id}\t{k}\t{hash}\t{}", ids.join(",")));
    if let Some(p) = file.parent() { let _ = similera_core::fsx::create_dir_all(p); }
    let _ = similera_core::fsx::write(file, lines.join("\n") + "\n");
}

impl State {
    /// Whether the checks are due: every 2 s, at once after `poke`, or when the project changes.
    pub fn due(&self, dir: &Path) -> bool { !self.loaded || self.dir != dir || self.at.map_or(true, |t| t.elapsed().as_secs_f32() >= 2.0) }
    /// Check again at the next frame (a step finished).
    pub fn poke(&mut self) { self.at = None; }
    /// The lab files of the folder changed (one added or removed), or the shown file was saved.
    fn file_changed(&self, dir: &Path) -> bool {
        if lab::project_labs(dir) != self.files { return true; }
        match &self.source { Source::Builtin => false, Source::Project(p, t) => !p.fs_is_file() || mtime(p) != *t }
    }
    /// Reads the lab again when the project or its lab file changed, then sets the steps found done.
    pub fn refresh(&mut self, f: &Facts) {
        if !self.loaded || self.dir != f.dir || self.file_changed(&f.dir) {
            if self.dir != f.dir {
                let c = read(&f.dir.join(CHOICE_FILE)).trim().to_string();
                self.chosen = (!c.is_empty()).then(|| f.dir.join(c)).filter(|p| p.fs_is_file());
                self.sub = Submit { student: lab::student_norm(&read(&f.dir.join(STUDENT_FILE))).unwrap_or_default(), ..Submit::default() };
                self.reset_note = None;
            }
            let (l, src, err, hash) = load_lab(&f.dir, self.chosen.as_deref());
            let same = self.loaded && self.dir == f.dir && l.id == self.lab.id && hash == self.hash;
            self.files = lab::project_labs(&f.dir);
            self.base = l.clone(); self.lab = l; self.source = src; self.error = err; self.hash = hash; self.dir = f.dir.clone(); self.loaded = true;
            if !same {
                let (ids, note) = load(&progress_file(), &old_progress_file(), &self.lab, &f.dir, &self.hash);
                self.done = ids; self.open = None; self.guide = None;
                if note.is_some() { self.reset_note = note; }
                save(&progress_file(), &self.lab.id, &self.dir, &self.hash, &self.done);
            }
        }
        self.at = Some(Instant::now());
        self.refresh_notebook();
        self.practice = f.practice.clone();
        self.fp_now = if self.practice.is_empty() { String::new() } else { lab::practice_fingerprint(&f.dir).unwrap_or_default() };
        // the student's variant in the text and the checks (report 75 section 3.6)
        if !self.base.variants.is_empty() {
            self.lab = if self.sub.student.is_empty() { self.base.clone() } else { lab::with_variant(&self.base, &lab::variant_of(&self.base, &self.sub.student)) };
        }
        self.update_code(f.bit_fresh, None);
        let before = self.done.len();
        // a required step counts once it is done; repeat so that a chain found in one check is ticked at once
        loop {
            let done = self.done.clone();
            let new: Vec<String> = self.lab.steps().filter(|s| !done.contains(&s.id)).filter(|s| lab::step_met(&self.lab, s, f, &|id: &str| done.iter().any(|d| d == id))).map(|s| s.id.clone()).collect();
            if new.is_empty() { break; }
            self.done.extend(new);
        }
        if self.done.len() != before { save(&progress_file(), &self.lab.id, &self.dir, &self.hash, &self.done); }
    }
    /// The submission code of the project as it is on disk, or why it is not shown (report 76 fix c): the TA must see a code only for the
    /// design that is on the board, so not while the lab file does not read, while files are unsaved, or while the bitstream is older than
    /// the files. `unsaved`: given by the shell each frame (None: keep the last value).
    pub fn update_code(&mut self, bit_fresh: bool, unsaved: Option<bool>) {
        self.sub.code.clear(); self.sub.why_no_code.clear();
        if self.sub.student.is_empty() { return; }
        if self.error.is_some() { self.sub.why_no_code = "no code: the lab file does not read".into(); return; }
        if unsaved == Some(true) { self.sub.why_no_code = "no code: save your files first".into(); return; }
        if !bit_fresh { self.sub.why_no_code = "no code: the bitstream is older than your files (Generate Bitstream, then program the board)".into(); return; }
        match lab::project_files(&self.dir) {
            Ok(fs) => self.sub.code = lab::submission_code_keyed(self.key.as_ref(), &self.sub.student, &self.lab.id, &self.hash, &lab::design_fingerprint(&fs), similera_core::EDITION),
            Err(e) => self.sub.why_no_code = format!("no code: {e}"),
        }
    }
    /// The TA sets the session key (typed into the masked field): refused when too short; the typed text is cleared either way, and the
    /// code is computed again at the next check.
    pub fn set_key(&mut self, typed: &str) {
        match SessionKey::new(typed, "") { Ok(k) => { self.key = Some(k); self.key_err.clear(); } Err(e) => self.key_err = e }
        self.key_typing.clear();
        self.poke();
    }
    /// Clear key: back to the unkeyed code.
    pub fn clear_key(&mut self) { self.key = None; self.key_typing.clear(); self.key_err.clear(); self.poke(); }
    /// The notebook part of a check: the answers read again (unless typed ones are waiting), the files of `file` cells, the image scan.
    fn refresh_notebook(&mut self) {
        if self.nb.dirty.is_none() {
            match notebook::load(&self.dir) { Ok(a) => { self.nb.answers = a; self.nb.err = None; } Err(e) => { self.nb.answers = None; self.nb.err = Some(e); } }
        }
        self.nb.files.clear();
        for c in &self.lab.cells {
            if let Cell::File(fc) = c {
                let t = similera_core::datapack::check_rel_path(&fc.file).ok().and_then(|_| similera_core::fsx::read(self.dir.join(&fc.file)).ok()).map(|b| { let t = String::from_utf8_lossy(&b).to_string(); let n = t.lines().count(); (t, n) });
                self.nb.files.insert(fc.file.clone(), t);
            }
        }
        self.nb.img_due = true;
    }
    /// Whether the answers file belongs to another lab (then the answers are shown, not edited).
    pub fn answers_foreign(&self) -> Option<String> { self.nb.answers.as_ref().filter(|a| a.lab != self.lab.id).map(|a| a.lab.clone()) }
    /// The answer of a cell for the shell's test hook `lab_answer`.
    pub fn answer_text(&mut self, id: &str) -> &mut String { self.answer_mut(id) }
    /// The answer of a cell, made when first typed.
    fn answer_mut(&mut self, id: &str) -> &mut String {
        let a = self.nb.answers.get_or_insert_with(|| Answers::new(&self.lab.id, &self.hash));
        a.answers.entry(id.to_string()).or_default()
    }
    /// Writes typed answers now (empty answers are left out of the file).
    pub fn flush_answers(&mut self) {
        if self.nb.dirty.take().is_none() || self.answers_foreign().is_some() { return; }
        let Some(a) = self.nb.answers.as_mut() else { return };
        a.answers.retain(|_, v| !v.is_empty());
        a.lab_sha256 = self.hash.clone();
        a.format = notebook::ANSWERS_FORMAT;
        if let Err(e) = notebook::save(&self.dir, a) { self.nb.err = Some(e); }
    }
    /// Make Report: the answers written, then `lab-report.html` in the project folder.
    pub fn make_report(&mut self) {
        self.flush_answers();
        let made = similera_core::timeutil::from_epoch(web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)).iso() + "Z";
        let file = self.source.name();
        self.nb.report = Some(notebook::write_report(&notebook::ReportIn { dir: &self.dir, lab: &self.lab, lab_file: &file, lab_hash: &self.hash, student: &self.sub.student, ticked: &self.done, made_utc: &made }));
    }
    /// Make Submission (the button; also the inject hook `lab_submit`); `replace`: the zip may be replaced.
    pub fn submit(&mut self, replace: bool) {
        self.flush_answers();
        if self.error.is_some() { self.sub.last = Some(Err("the lab file does not read: ask your TA for the file again".into())); return; }
        let file = self.source.name();
        let info = lab::SubmissionInfo { student: &self.sub.student, lab: &self.lab, lab_file: &file, lab_hash: &self.hash, progress: &self.done, key: self.key.as_ref() };
        self.sub.last = Some(lab::make_submission(&self.dir, &info, replace));
        self.sub.confirm = false;
        self.poke();
    }
    /// Remembers the student's choice of lab file in the project folder.
    fn choose(&mut self, f: PathBuf) {
        if let Some(n) = f.file_name() { let _ = similera_core::fsx::write(self.dir.join(CHOICE_FILE), format!("{}\n", n.to_string_lossy())); }
        self.chosen = Some(f); self.loaded = false; self.poke();
    }
    /// Check Lab asked for this testbench and groups: the files are saved first (the shell), then the run starts (`poll_checklab`).
    pub fn check_lab(&mut self, tb: &str, groups: Vec<String>) {
        if self.checklab.is_some() { return; }
        // SIMILERA Web: the practice run needs the simulator outside the simulation worker: the WEB-001 words instead of "simulator not found" (ew9)
        if crate::web::WEB { self.checklab_err = Some(crate::web::text(crate::web::Need::CheckLab)); return; }
        self.checklab_err = None;
        if self.unsaved { self.checklab_save = true; }
        self.checklab = Some(CheckLab { tb: tb.to_string(), groups, rx: None });
    }
    /// Starts the waiting run once the files are saved; takes a finished run's result.
    pub fn poll_checklab(&mut self, ctx: &egui::Context) {
        let Some(c) = self.checklab.as_mut() else { return };
        if c.rx.is_none() {
            if self.unsaved || self.checklab_save { ctx.request_repaint_after(std::time::Duration::from_millis(100)); return; }
            let Some((iv, vvp)) = self.sim_tools.clone() else { self.checklab = None; self.checklab_err = Some("no simulator found: see Settings > Tools".into()); return };
            let (tx, rx) = std::sync::mpsc::channel();
            let (dir, l, student, tb, groups, ctx2) = (self.dir.clone(), self.base.clone(), self.sub.student.clone(), c.tb.clone(), c.groups.clone(), ctx.clone());
            similera_core::task::spawn(move || { let _ = tx.send(similera_core::labrun::practice(&dir, &l, &student, &tb, &groups, &iv, &vvp)); ctx2.request_repaint(); });
            c.rx = Some(rx);
            return;
        }
        match c.rx.as_ref().map(|r| r.try_recv()) {
            Some(Ok(r)) => { if let Err(e) = r { self.checklab_err = Some(e); } self.checklab = None; self.poke(); }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => { self.checklab = None; self.checklab_err = Some("the check stopped without a result".into()); }
            _ => ctx.request_repaint_after(std::time::Duration::from_millis(250)),
        }
    }
    pub fn is_done(&self, id: &str) -> bool { self.done.iter().any(|d| d == id) }
    /// The first step not done (None: all done).
    pub fn current(&self) -> Option<String> { self.lab.steps().find(|s| !self.is_done(&s.id)).map(|s| s.id.clone()) }
    fn set(&mut self, id: &str, on: bool) {
        self.done.retain(|d| d != id);
        if on { self.done.push(id.to_string()); }
        save(&progress_file(), &self.lab.id, &self.dir, &self.hash, &self.done);
    }
    fn reset(&mut self) { self.done.clear(); self.open = None; save(&progress_file(), &self.lab.id, &self.dir, &self.hash, &[]); self.at = None; }
}

/// What the guided panel asks of the shell this frame.
pub enum Out { None, ShowPage, Info(String), /** open this project file (a `file` cell) in the editor */ OpenFile(String) }

/// The guided panel; `top`: the open project's top module (None: no project); `instructor`: show the instructor's tools (Settings > Flow);
/// `lab_pc`: Lab PC mode (Save for later and clear).
pub fn panel(ui: &mut Ui, p: &Palette, st: &mut State, top: Option<&str>, instructor: bool, lab_pc: bool) -> Out {
    let mut out = Out::None;
    let is_lab = top == Some(st.lab.project.top.as_str());
    let cur = st.current();
    let ids: Vec<String> = st.lab.steps().map(|s| s.id.clone()).collect();
    st.poll_checklab(ui.ctx());
    // typed answers are written 1 s after the last key
    if let Some(t) = st.nb.dirty { if t.elapsed().as_secs_f32() >= 1.0 { st.flush_answers(); } else { ui.ctx().request_repaint_after(std::time::Duration::from_millis(300)); } }
    if std::mem::take(&mut st.nb.img_due) { register_images(ui.ctx(), st); }
    if st.nb.link_ask.is_some() { link_window(ui.ctx(), p, st); }
    let (n_ans, n_q) = notebook::answered(&st.lab, st.nb.answers.as_ref().filter(|a| a.lab == st.lab.id));
    egui::ScrollArea::vertical().id_salt("lab1_panel").auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.label(RichText::new(&st.lab.title).size(15.0).strong().color(p.text));
            let n = ids.iter().filter(|i| st.is_done(i)).count();
            // the file and its fingerprint, on top: the TA publishes the SHA-256 with the file, so a changed copy shows at once
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("File: {}", st.source.name())).size(11.5).color(p.dim));
                let short = format!("SHA-256 {}\u{2026}{}", &st.hash[..12.min(st.hash.len())], &st.hash[st.hash.len().saturating_sub(4)..]);
                ui.add(egui::Label::new(RichText::new(short).monospace().size(11.5).color(p.text)).selectable(true)).on_hover_text(format!("SHA-256 of the file's bytes:\n{}\nCompare it with the one your TA published. similera-cli lab validate prints it too.", st.hash));
                if ui.small_button("Copy").on_hover_text("Copy the full SHA-256").clicked() { crate::export::copy_text(ui.ctx(), st.hash.clone()); }
            });
            student_row(ui, p, st, top.is_some());
            if top.is_some() { key_row(ui, p, st); }
            if st.files.len() > 1 {
                let cur = match &st.source { Source::Project(f, _) => Some(f.clone()), Source::Builtin => None };
                egui::ComboBox::from_id_salt("lab_file").selected_text(st.source.name()).show_ui(ui, |ui| {
                    for f in st.files.clone() {
                        let n = f.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
                        if ui.selectable_label(cur.as_ref() == Some(&f), n).clicked() { st.choose(f); }
                    }
                });
            }
            let answered = if n_q > 0 { format!("  \u{00b7}  {n_ans} of {n_q} answered") } else { String::new() };
            ui.label(RichText::new(format!("{n} of {} steps done{answered}  \u{00b7}  {} {}", ids.len(), st.lab.id, st.lab.version)).size(11.5).color(p.dim));
            if let Some(e) = &st.nb.err { ui.label(RichText::new(format!("Your answers: {e}")).size(11.5).color(p.err)); }
            if let Some(other) = st.answers_foreign() { ui.label(RichText::new(format!("{} holds answers for the lab \"{other}\", not this one: they are not shown or changed. Ask your TA.", notebook::ANSWERS_FILE)).size(11.5).color(p.err)); }
            if let Some(n) = st.reset_note.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(n).size(11.5).color(p.warn));
                    if ui.small_button("OK").clicked() { st.reset_note = None; }
                });
            }
            if let Some(e) = &st.error {
                ui.label(RichText::new(format!("{e}\nShowing the built-in Lab 1 until {} is fixed.", st.source.name())).size(11.5).color(p.err));
            }
            if !is_lab { ui.label(RichText::new(format!("The open project is not this lab's ({}): start with the first step.", st.lab.project.top)).size(11.5).color(p.warn)); }
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Read as a page").on_hover_text("The whole walkthrough as text in the main area").clicked() { out = Out::ShowPage; }
                if ui.small_button("Start again").on_hover_text("Clear every tick of this lab in this project; the ticks set from the project come back at the next check").clicked() { st.reset(); }
                if instructor && top.is_some() && st.source == Source::Builtin && ui.small_button("Edit a copy").on_hover_text(format!("Write the built-in Lab 1 into this project as {}: edit it in any text editor and this panel reads it again (check it with similera-cli lab validate)", lab::PROJECT_LAB)).clicked() {
                    let f = st.dir.join(lab::PROJECT_LAB);
                    out = Out::Info(match similera_core::fsx::write(&f, lab::LAB1) { Ok(()) => { st.poke(); format!("Wrote {}: edit it in a text editor; the Lab panel reads it again", f.display()) } Err(e) => format!("Could not write {}: {e}", f.display()) });
                }
            });
            for part in st.lab.parts.clone() {
                ui.add_space(8.0);
                ui.label(RichText::new(&part.title).size(13.0).strong().color(p.accent));
                if !part.intro.is_empty() { ui.label(RichText::new(&part.intro).size(11.5).color(p.dim)); }
                let cells: Vec<Cell> = st.lab.cells.iter().filter(|c| c.part() == Some(part.id.as_str())).cloned().collect();
                for c in &cells {
                    match c {
                        Cell::Step(s) => step_row(ui, p, st, s, cur.as_deref() == Some(s.id.as_str())),
                        Cell::Text(t) => { ui.add_space(4.0); md(ui, st, &t.body); }
                        Cell::Answer(a) => answer_row(ui, p, st, a),
                        Cell::Question(q) => question_row(ui, p, st, c, q),
                        Cell::File(f) => if let Some(o) = file_row(ui, p, st, f) { out = o; },
                        Cell::Other { .. } => {}
                    }
                }
            }
            for c in &st.lab.cells {
                if let Cell::Other { kind, id } = c { ui.label(RichText::new(format!("Cell {id} ({kind}) is not shown by this SIMILERA.")).size(11.0).color(p.dim)); }
            }
            if cur.is_none() { ui.add_space(8.0); ui.label(RichText::new(format!("{} done.", st.lab.title)).strong().color(p.ok)); }
            if top.is_some() { ui.add_space(10.0); report_row(ui, p, st); }
            if top.is_some() { ui.add_space(10.0); submit_row(ui, p, st); }
            if top.is_some() && lab_pc { ui.add_space(10.0); save_later_row(ui, p, st); }
        });
    });
    out
}

/// The student id and the submission code, on top of the panel: the TA reads the code at the board sign-off and writes it down; marking
/// recomputes it from the submitted zip (`similera-cli lab code`), so a design changed after the demo shows (author 2026-12-13).
fn student_row(ui: &mut Ui, p: &Palette, st: &mut State, project: bool) {
    if !project { return; }
    // Lab PC mode: the session's ids become the project's when it has none; a project of other students is named
    if !st.session.is_empty() && st.sub.student.is_empty() && !st.dir.as_os_str().is_empty() {
        if lab::ids_for(&st.lab, &st.session).is_ok() { let _ = similera_core::fsx::write(st.dir.join(STUDENT_FILE), format!("{}\n", st.session)); st.sub.student = st.session.clone(); st.poke(); }
    }
    if !st.session.is_empty() && !st.sub.student.is_empty() && !similera_core::labsave::shares_member(&st.session, &st.sub.student) {
        ui.label(RichText::new(format!("This project belongs to {}; the people at this PC are {}.", st.sub.student.replace('+', ", "), st.session.replace('+', ", "))).size(11.5).color(p.err));
    }
    if !st.session.is_empty() && st.session.contains('+') && !lab::is_team(&st.lab) {
        ui.label(RichText::new("This lab is individual work, but a group is signed in at this PC: each student needs their own project.").size(11.5).color(p.warn));
    }
    if st.sub.student.is_empty() || st.sub.editing {
        ui.horizontal_wrapped(|ui| {
            let team = lab::is_team(&st.lab);
            ui.label(RichText::new(if team { "Team members (student IDs, separated by spaces)" } else { "Student ID" }).size(11.5).color(p.text));
            let r = ui.add(egui::TextEdit::singleline(&mut st.sub.typing).desired_width(if team { 220.0 } else { 140.0 }).hint_text(if team { "e.g. 2006001 2006002" } else { "e.g. 2006001" }));
            let checked = lab::ids_for(&st.lab, &st.sub.typing);
            let ok = checked.is_ok();
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.add_enabled(ok, egui::Button::new("Save").small()).clicked() || (enter && ok)) && !st.dir.as_os_str().is_empty() {
                let s = lab::student_norm(&st.sub.typing).unwrap_or_default();
                let _ = similera_core::fsx::write(st.dir.join(STUDENT_FILE), format!("{s}\n"));
                st.sub.student = s; st.sub.editing = false; st.poke();
            }
            if let (Err(e), false) = (&checked, st.sub.typing.trim().is_empty()) { ui.label(RichText::new(e.as_str()).size(11.0).color(p.warn)); }
        });
        return;
    }
    ui.horizontal_wrapped(|ui| {
        let label = if st.sub.student.contains('+') { format!("Team: {}", st.sub.student.replace('+', ", ")) } else { format!("Student ID: {}", st.sub.student) };
        ui.label(RichText::new(label).size(11.5).color(p.text));
        if ui.small_button("Change").clicked() { st.sub.typing = st.sub.student.clone(); st.sub.editing = true; }
    });
    if !st.base.variants.is_empty() {
        ui.label(RichText::new(format!("Your variant: {}", lab::variant_line(&lab::variant_of(&st.base, &st.sub.student)))).size(11.5).strong().color(p.accent))
            .on_hover_text("Each student (or team) has its own variant of this lab, fixed by the student ID. The steps below use your values; the TA marks your design with them.");
    }
    if !st.sub.why_no_code.is_empty() { ui.label(RichText::new(&st.sub.why_no_code).size(11.5).color(p.warn)); }
    if !st.sub.code.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(if st.key.is_some() { "Submission code" } else { "Submission code (unkeyed)" }).size(11.5).color(p.dim))
                .on_hover_text(if st.key.is_some() { "Made with the TA's session key for this session." } else { "No TA session key is set on this PC: anyone with the project files can compute this code. Your TA can set the session key below." });
            ui.add(egui::Label::new(RichText::new(&st.sub.code).monospace().size(14.0).strong().color(p.accent)).selectable(true))
                .on_hover_text("Show this code to your TA when you demonstrate the design on the board. It changes when any project file, the lab file or the student ID changes, so the zip you submit must be made from the design you showed. The last character is a check character: a mistyped character is found at once.");
            if ui.small_button("Copy").clicked() { ui.ctx().copy_text(st.sub.code.clone()); }
            if ui.small_button("Submit \u{2193}").on_hover_text("Go to Make Submission at the end of this panel").clicked() { st.sub.jump = true; }
            if st.lab.signoff_form.is_some() && ui.small_button("QR for the form").on_hover_text("Shows the sign-off form link as a large QR code: scan it with your phone (signed in with your university account), choose your lab section, check the code and submit, with the TA watching").clicked() { st.sub.show_qr = true; }
            if st.lab.signoff_form.is_some() && ui.small_button("Open the form...").on_hover_text("No phone needed: opens the sign-off form on this PC in a private browser window, with the code filled in. You confirm your student ID first, then sign in with your own university account").clicked() { st.sub.show_form = true; st.sub.form_me = false; st.sub.form_note.clear(); }
        });
    }
    if st.sub.show_qr { qr_window(ui.ctx(), p, st); }
    if st.sub.show_form { form_window(ui.ctx(), p, st); }
    if !st.sub.form_note.is_empty() && !st.sub.show_form { ui.label(RichText::new(&st.sub.form_note).size(11.0).color(p.dim)); }
    // report 76 fix k: compare the lab file with the SHA-256 the TA published
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Published SHA-256").size(11.0).color(p.dim));
        ui.add(egui::TextEdit::singleline(&mut st.sub.published).desired_width(170.0).hint_text("paste it from Teams"));
        let pasted = st.sub.published.trim().to_ascii_lowercase();
        if !pasted.is_empty() {
            let ok = pasted == st.hash;
            ui.label(RichText::new(if ok { "matches this lab file" } else { "does NOT match this lab file: ask your TA" }).size(11.0).color(if ok { p.ok } else { p.err }));
        }
    });
}

/// Session key (TA) (author 2026-12-16, option 1): the TA types the session key once per PC per session into a masked field. It stays in
/// memory until SIMILERA closes (or Clear key); the panel shows only that a key is set and its key id, never the key.
fn key_row(ui: &mut Ui, p: &Palette, st: &mut State) {
    // review: students do not need this field, so it opens with a click; the TA uses it on the student's screen at the demo
    let id = egui::Id::new("lab_key_open");
    if st.key.is_none() && st.key_err.is_empty() && !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        if ui.small_button("For the TA: session key...").on_hover_text("The TA of the lab types the session key here at the demo. Students do not need it.").clicked() { ui.data_mut(|d| d.insert_temp(id, true)); }
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Session key (TA)").size(11.0).color(p.dim));
        if let Some(id) = st.key.as_ref().map(|k| k.id().to_string()) {
            ui.label(RichText::new(format!("set, key id {id}")).size(11.0).strong().color(p.ok))
                .on_hover_text("The submission code is made with the TA's session key. The key is kept in memory only, until SIMILERA closes; it is not written to SUBMISSION.txt or any other file (SUBMISSION.txt names only the key id).");
            if ui.small_button("Clear key").on_hover_text("Forget the session key on this PC: the code goes back to the unkeyed one").clicked() { st.clear_key(); }
        } else {
            let r = ui.add(egui::TextEdit::singleline(&mut st.key_typing).password(true).desired_width(150.0).hint_text("for the TA only"))
                .on_hover_text("The TA types the session key for this lab session once on this PC. It is kept in memory only, until SIMILERA closes.");
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(!st.key_typing.trim().is_empty(), egui::Button::new("Set").small()).clicked() || (enter && !st.key_typing.trim().is_empty()) {
                let t = std::mem::take(&mut st.key_typing);
                st.set_key(&t);
            }
        }
    });
    if !st.key_err.is_empty() { ui.label(RichText::new(&st.key_err).size(11.0).color(p.err)); }
}

/// The sign-off QR code (report 76 section 10, route b1): the lab's Microsoft Forms pre-filled link with the student and the code, drawn
/// black on white whatever the theme, with a quiet zone of four modules, large enough for a phone camera.
fn qr_window(ctx: &egui::Context, p: &Palette, st: &mut State) {
    let Some(url) = lab::signoff_url(&st.lab, &st.sub.student, &st.sub.code) else { st.sub.show_qr = false; return };
    let mut open = true;
    egui::Window::new("Sign-off QR code").id(egui::Id::new("lab_signoff_qr")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).open(&mut open).show(ctx, |ui| {
        match qrcodegen::QrCode::encode_text(&url, qrcodegen::QrCodeEcc::Medium) {
            Ok(q) => {
                let n = q.size();
                let m = ((ui.ctx().content_rect().height() * 0.55) / (n + 8) as f32).clamp(3.0, 10.0).floor();
                let side = (n + 8) as f32 * m;
                let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                let pa = ui.painter();
                pa.rect_filled(r, CornerRadius::ZERO, egui::Color32::WHITE);
                for y in 0..n { for x in 0..n { if q.get_module(x, y) {
                    let o = r.min + vec2((x + 4) as f32 * m, (y + 4) as f32 * m);
                    pa.rect_filled(egui::Rect::from_min_size(o, vec2(m, m)), CornerRadius::ZERO, egui::Color32::BLACK);
                } } }
                ui.label(RichText::new(format!("{}  \u{00b7}  {}  \u{00b7}  {}", st.sub.student, st.lab.id, st.sub.code)).monospace().size(13.0).color(p.text));
                ui.label(RichText::new("Scan this with your phone (signed in with your university account), choose your lab section, check that the code matches this screen, and submit while the TA watches.").size(11.5).color(p.dim));
            }
            Err(_) => { ui.label(RichText::new("The sign-off link is too long for a QR code: ask your TA.").color(p.err)); }
        }
    });
    if !open { st.sub.show_qr = false; }
}

/// Opens a link in a private browser window: Microsoft Edge InPrivate when Edge is installed (standard on Windows), so the student's sign-in
/// is not kept on a shared lab PC once the window is closed; otherwise the default browser (not private: the note says so). Returns the note
/// for the panel. The link is passed as one argument, without a shell.
pub fn open_private(url: &str) -> Result<String, String> {
    // SIMILERA Web (EW-4): the form opens in a new tab of this browser (a page cannot start Edge InPrivate)
    if crate::web::WEB {
        if crate::web::open_tab(url) { return Ok("The form opened in a new tab of this browser (not a private window): after submitting, sign out of your account if this is a shared computer.".into()); }
        return Err("the browser did not open a new tab (allow pop-ups for this page)".into());
    }
    let edge = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].iter().filter_map(|v| std::env::var(v).ok())
        .map(|d| PathBuf::from(d).join("Microsoft").join("Edge").join("Application").join("msedge.exe")).find(|p| p.fs_is_file());
    if let Some(e) = edge {
        std::process::Command::new(&e).arg("--inprivate").arg(url).spawn().map_err(|x| format!("could not start Edge: {x}"))?;
        return Ok("The form opened in an Edge InPrivate window. Sign in with your own account, choose your section, check the code, submit, then close the window.".into());
    }
    std::process::Command::new("explorer.exe").arg(url).spawn().map_err(|x| format!("could not open the browser: {x}"))?;
    Ok("The form opened in the default browser (Edge was not found, so the window is not private): after submitting, sign out of your account in that browser.".into())
}

/// Open the form: the student ID large, and the student confirms that they are this student before the form opens (author 2026-12-13: the
/// form records the account that submits; a student must not submit for someone else).
fn form_window(ctx: &egui::Context, p: &Palette, st: &mut State) {
    let Some(url) = lab::signoff_url(&st.lab, &st.sub.student, &st.sub.code) else { st.sub.show_form = false; return };
    let mut open = true;
    let team = st.sub.student.contains('+');
    let ids = st.sub.student.replace('+', ", ");
    egui::Window::new("Open the sign-off form").id(egui::Id::new("lab_signoff_form")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).open(&mut open).show(ctx, |ui| {
        ui.set_max_width(520.0);
        ui.label(RichText::new(if team { "This work is submitted for the team" } else { "This work is submitted for student" }).size(12.5).color(p.dim));
        egui::Frame::new().fill(p.panel).stroke(egui::Stroke::new(2.0, p.accent)).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::symmetric(18, 12)).show(ui, |ui| {
            ui.label(RichText::new(&ids).size(30.0).strong().monospace().color(p.text));
            ui.label(RichText::new(format!("{}  \u{00b7}  code {}", st.lab.id, st.sub.code)).monospace().size(12.5).color(p.dim));
        });
        ui.add_space(6.0);
        ui.label(RichText::new(if team { "The form records the account that submits it. One member signs in with their own university account and submits for the team." } else { "The form records the account that submits it: sign in with this student's own university account." }).size(12.0).color(p.text));
        let me = if team { format!("I am one of {ids}, and this is our work.") } else { format!("I am {ids}, and this is my work.") };
        ui.checkbox(&mut st.sub.form_me, RichText::new(me).strong());
        ui.horizontal(|ui| {
            if ui.add_enabled(st.sub.form_me, egui::Button::new(RichText::new("Open the form").strong())).clicked() {
                st.sub.form_note = match open_private(&url) { Ok(n) => n, Err(e) => format!("{e}. Use QR for the form, or type the code into the form.") };
                st.sub.show_form = false;
            }
            if ui.button("Not me: change the student ID").clicked() { st.sub.typing.clear(); st.sub.editing = true; st.sub.show_form = false; }
            if ui.button("Cancel").clicked() { st.sub.show_form = false; }
        });
    });
    if !open { st.sub.show_form = false; }
}

/// Save for later and clear (Lab PC mode): the project as one soft-locked file for the student's own OneDrive, then the project deleted for
/// good. The file opens again only in SIMILERA, only when one of its owners is at the PC (Open Saved Project); the soft lock is not security.
fn save_later_row(ui: &mut Ui, p: &Palette, st: &mut State) {
    ui.label(RichText::new("Save for later and clear").size(13.0).strong().color(p.accent));
    ui.label(RichText::new("Not finished? Save the project as one file, upload it to your own OneDrive in a private browser window, then clear this PC. Next time: Open Saved Project on the Welcome page.").size(11.5).color(p.dim));
    let owners = if st.sub.student.is_empty() { st.session.clone() } else { st.sub.student.clone() };
    if ui.add_enabled(!owners.is_empty(), egui::Button::new("Save for later")).on_disabled_hover_text("Enter your student ID first").clicked() {
        let out = st.dir.parent().map(|q| q.to_path_buf()).unwrap_or_else(|| st.dir.clone());
        st.sub.saved = Some(similera_core::labsave::save_for_later(&st.dir, &owners, &out));
    }
    match st.sub.saved.clone() {
        Some(Ok(f)) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Saved: {}", f.display())).size(11.5).color(p.ok));
                if !crate::web::WEB && ui.small_button("Show in folder").clicked() { let _ = std::process::Command::new("explorer").arg(format!("/select,{}", f.display())).spawn(); }
            });
            ui.checkbox(&mut st.sub.saved_uploaded, "I uploaded this file to my own OneDrive");
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Type your student ID to confirm").size(11.5).color(p.text));
                ui.add(egui::TextEdit::singleline(&mut st.sub.saved_typed).desired_width(140.0));
            });
            let typed = lab::student_norm(&st.sub.saved_typed).unwrap_or_default();
            let ok = st.sub.saved_uploaded && owners.split('+').any(|m| m == typed);
            if ui.add_enabled(ok, egui::Button::new(RichText::new("Delete project for good").color(egui::Color32::WHITE)).fill(p.err)).clicked() { st.sub.clear = Some(vec![f]); }
        }
        Some(Err(e)) => { ui.label(RichText::new(format!("Could not save: {e}")).size(11.5).color(p.err)); }
        None => {}
    }
}

/// Make Submission, at the end of the panel: the zip `<student>-<lab id>.zip` beside the project folder, with SUBMISSION.txt.
fn submit_row(ui: &mut Ui, p: &Palette, st: &mut State) {
    let h = ui.label(RichText::new("Submit").size(13.0).strong().color(p.accent));
    if std::mem::take(&mut st.sub.jump) { h.scroll_to_me(Some(egui::Align::TOP)); }
    ui.label(RichText::new("Make Submission saves your files, writes SUBMISSION.txt into the project and the zip next to the project folder; hand the zip in on Teams.").size(11.5).color(p.dim));
    let can = !st.sub.student.is_empty() && st.error.is_none();
    let zip = lab::submission_zip(&st.dir, &st.sub.student, &st.lab.id);
    let label = if st.sub.confirm { format!("Replace {}", zip.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string())) } else { "Make Submission".to_string() };
    let b = ui.add_enabled(can, egui::Button::new(label)).on_disabled_hover_text("Enter your student ID at the top of this panel first (and use a lab file that reads)");
    if b.clicked() {
        if zip.fs_exists() && !st.sub.confirm { st.sub.confirm = true; } else { st.sub.save_then = Some(st.sub.confirm); }
    }
    if st.sub.confirm {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{} exists: click Replace to make it again.", zip.display())).size(11.5).color(p.warn));
            if ui.small_button("Cancel").clicked() { st.sub.confirm = false; }
        });
    }
    match &st.sub.last {
        Some(Ok((zip, h, code))) => {
            ui.label(RichText::new(format!("Written: {}", zip.display())).size(11.5).color(p.ok));
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Submission code {code}")).monospace().size(12.0).color(p.text));
                ui.label(RichText::new(format!("zip SHA-256 {}\u{2026}", &h[..12.min(h.len())])).monospace().size(11.0).color(p.dim)).on_hover_text(h.as_str());
            });
            if *code != st.sub.code && !st.sub.code.is_empty() { ui.label(RichText::new("A file changed after this zip was made: make it again.").size(11.5).color(p.warn)); }
            // Finish and clear (author 2026-12-13: lab PCs are shared, often by 2-3 students under one Windows account): once the zip is
            // turned in on Teams, the project and the zip are deleted for good, so the next student at this PC does not find them
            let zip = zip.clone();
            ui.add_space(8.0);
            ui.label(RichText::new("Finish and clear this PC").size(13.0).strong().color(p.warn));
            ui.label(RichText::new(format!("Only after your zip shows as Turned in on Teams. This deletes for good, with no Recycle Bin: the project folder {}, the zip {}, and this project's saved ID and progress. It does not erase traces a determined person could recover.", st.dir.display(), zip.display())).size(11.5).color(p.text));
            ui.checkbox(&mut st.sub.uploaded, "My zip shows as Turned in on Teams");
            let first = st.sub.student.split('+').next().unwrap_or("").to_string();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Type {} to confirm", if st.sub.student.contains('+') { "one team member's ID" } else { "your student ID" })).size(11.5).color(p.text));
                ui.add(egui::TextEdit::singleline(&mut st.sub.clear_typed).desired_width(140.0));
            });
            let typed = lab::student_norm(&st.sub.clear_typed).unwrap_or_default();
            let ok = st.sub.uploaded && !first.is_empty() && st.sub.student.split('+').any(|m| m == typed);
            if ui.add_enabled(ok, egui::Button::new(RichText::new("Delete permanently").color(egui::Color32::WHITE)).fill(p.err)).clicked() { st.sub.clear = Some(vec![zip]); }
        }
        Some(Err(e)) => { ui.label(RichText::new(format!("Could not make the submission: {e}")).size(11.5).color(p.err)); }
        None => {}
    }
}

// ---- the notebook cells (report 75 P3; settings of section 3.5)

/// Markdown in the panel: egui_commonmark with raw HTML shown as text (its default); images only through `bytes://simlab/<generation>/`,
/// which `register_images` fills with files checked inside the project (no `file://` or `http://` loader is installed); a link the text
/// opens is taken back from egui's output and asked for first (`link_window`).
fn md(ui: &mut Ui, st: &mut State, text: &str) {
    let before = ui.ctx().output(|o| o.commands.len());
    let w = ui.available_width().max(100.0) as usize;
    egui_commonmark::CommonMarkViewer::new().default_implicit_uri_scheme(format!("bytes://simlab/{}/", st.nb.img_gen)).max_image_width(Some(w)).show(ui, &mut st.nb.md, text);
    let urls: Vec<String> = ui.ctx().output_mut(|o| {
        let mut taken = vec![];
        let mut i = before.min(o.commands.len());
        while i < o.commands.len() { if let egui::OutputCommand::OpenUrl(u) = &o.commands[i] { taken.push(u.url.clone()); o.commands.remove(i); } else { i += 1; } }
        taken
    });
    if let Some(u) = urls.into_iter().next() { st.nb.link_ask = Some(u); }
}

/// The image decoder for the notebook (installed once by the shell): egui_extras' decoder only; bytes come from `register_images`.
pub fn install_image_decoder(ctx: &egui::Context) {
    use egui_extras::loaders::image_loader::ImageCrateLoader;
    if !ctx.is_loader_installed(ImageCrateLoader::ID) { ctx.add_image_loader(std::sync::Arc::new(ImageCrateLoader::default())); }
}

/// Gives egui the bytes of every project image the notebook's Markdown names (cells and answers), under a new generation when any changed.
fn register_images(ctx: &egui::Context, st: &mut State) {
    let mut texts: Vec<String> = vec![];
    for c in &st.lab.cells {
        match c { Cell::Text(t) => texts.push(t.body.clone()), Cell::Answer(a) => texts.push(a.prompt.clone()), Cell::Question(q) => texts.push(q.prompt.clone()), Cell::File(f) => texts.push(f.body.clone()), _ => {} }
    }
    if let Some(a) = st.nb.answers.as_ref() { texts.extend(a.answers.values().cloned()); }
    let mut found: Vec<(String, PathBuf)> = texts.iter().flat_map(|t| notebook::image_refs(t)).filter_map(|r| notebook::project_image(&st.dir, &r).map(|(_, p)| (r, p))).collect();
    found.sort(); found.dedup();
    let sig: String = found.iter().map(|(r, p)| { let m = similera_core::fsx::metadata(p).ok(); format!("{r}|{:?}|{:?};", m.as_ref().map(|m| m.len()), m.and_then(|m| m.modified().ok())) }).collect::<String>() + &st.dir.to_string_lossy();
    if sig == st.nb.img_sig { return; }
    st.nb.img_sig = sig;
    st.nb.img_gen += 1;
    for (r, p) in found { if let Ok(b) = similera_core::fsx::read(&p) { ctx.include_bytes(format!("bytes://simlab/{}/{r}", st.nb.img_gen), b); } }
}

/// A link in the notebook's text: shown, and opened only on the student's yes; http, https and mailto only.
fn link_window(ctx: &egui::Context, p: &Palette, st: &mut State) {
    let Some(url) = st.nb.link_ask.clone() else { return };
    let ok = { let l = url.trim().to_ascii_lowercase(); l.starts_with("https://") || l.starts_with("http://") || l.starts_with("mailto:") };
    let mut open = true;
    egui::Window::new("Open a link").id(egui::Id::new("lab_link_ask")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).open(&mut open).show(ctx, |ui| {
        ui.set_max_width(480.0);
        ui.label(RichText::new("The lab text links to:").size(12.0).color(p.dim));
        ui.add(egui::Label::new(RichText::new(&url).monospace().size(12.5).color(p.text)).selectable(true).wrap());
        if !ok { ui.label(RichText::new("SIMILERA opens only http, https and mailto links.").size(11.5).color(p.warn)); }
        ui.horizontal(|ui| {
            if ui.add_enabled(ok, egui::Button::new("Open in the browser")).clicked() { ctx.open_url(egui::OpenUrl::new_tab(url.clone())); st.nb.link_ask = None; }
            if ui.button("Copy").clicked() { ctx.copy_text(url.clone()); }
            if ui.button("Cancel").clicked() { st.nb.link_ask = None; }
        });
    });
    if !open { st.nb.link_ask = None; }
}

/// A frame around a notebook cell.
fn cell_frame(ui: &mut Ui, p: &Palette, f: impl FnOnce(&mut Ui)) {
    ui.add_space(4.0);
    egui::Frame::new().stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(4)).inner_margin(egui::Margin::same(8)).show(ui, |ui| { ui.set_width(ui.available_width()); f(ui) });
}

/// A written answer: the prompt, then the answer shown as Markdown; Edit opens the text (written 1 s after the last key, and at Done).
fn answer_row(ui: &mut Ui, p: &Palette, st: &mut State, a: &lab::AnswerCell) {
    let foreign = st.answers_foreign().is_some();
    cell_frame(ui, p, |ui| {
        ui.label(RichText::new(if a.title.is_empty() { "Your answer" } else { a.title.as_str() }).size(13.0).strong().color(p.text));
        md(ui, st, &a.prompt);
        let max = a.max_chars.unwrap_or(lab::ANSWER_MAX) as usize;
        if st.nb.editing.as_deref() == Some(a.id.as_str()) && !foreign {
            let t = st.answer_mut(&a.id);
            let r = ui.add(egui::TextEdit::multiline(t).desired_rows(6).desired_width(f32::INFINITY).char_limit(max).hint_text("Write your answer here. Markdown works: **bold**, lists with -, tables, `code`, images of project files ![](photo.png)."));
            let n = t.chars().count();
            if r.changed() { st.nb.dirty = Some(Instant::now()); }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Done").clicked() { st.nb.editing = None; st.flush_answers(); }
                ui.label(RichText::new(format!("{n} of {max} characters")).size(11.0).color(if n >= max { p.warn } else { p.dim }));
            });
            let v = st.nb.answers.as_ref().map_or(String::new(), |x| x.get(&a.id).to_string());
            if !v.trim().is_empty() { ui.label(RichText::new("Preview").size(11.0).color(p.dim)); md(ui, st, &v); }
        } else {
            let v = st.nb.answers.as_ref().filter(|_| !foreign).map_or(String::new(), |x| x.get(&a.id).to_string());
            if v.trim().is_empty() { ui.label(RichText::new("(no answer yet)").size(11.5).italics().color(p.dim)); } else {
                egui::Frame::new().fill(p.accent_soft).corner_radius(CornerRadius::same(3)).inner_margin(egui::Margin::same(6)).show(ui, |ui| { ui.set_width(ui.available_width()); md(ui, st, &v); });
            }
            if !foreign && ui.small_button(if v.trim().is_empty() { "Write answer" } else { "Edit" }).clicked() { st.flush_answers(); st.nb.editing = Some(a.id.clone()); }
        }
    });
}

/// A question: choices as radio buttons, a number with its unit, or one line of text; the answer is written 1 s after the change.
fn question_row(ui: &mut Ui, p: &Palette, st: &mut State, c: &Cell, q: &lab::QuestionCell) {
    let foreign = st.answers_foreign().is_some();
    cell_frame(ui, p, |ui| {
        md(ui, st, &q.prompt);
        let cur = st.nb.answers.as_ref().filter(|_| !foreign).map_or(String::new(), |x| x.get(&q.id).to_string());
        ui.add_enabled_ui(!foreign, |ui| {
            match q.form.as_str() {
                "choice" => {
                    for ch in &q.choices {
                        if ui.radio(cur == *ch, ch.as_str()).clicked() { *st.answer_mut(&q.id) = ch.clone(); st.nb.dirty = Some(Instant::now()); }
                    }
                    if !cur.is_empty() && ui.small_button("Clear").clicked() { st.answer_mut(&q.id).clear(); st.nb.dirty = Some(Instant::now()); }
                }
                _ => {
                    ui.horizontal(|ui| {
                        let width = if q.form == "number" { 140.0 } else { 320.0 };
                        let t = st.answer_mut(&q.id);
                        let r = ui.add(egui::TextEdit::singleline(t).desired_width(width).char_limit(lab::SHORT_MAX).hint_text(if q.form == "number" { "a number" } else { "your answer" }));
                        if r.changed() { st.nb.dirty = Some(Instant::now()); }
                        if !q.unit.is_empty() { ui.label(RichText::new(&q.unit).color(p.text)); }
                    });
                    let v = st.nb.answers.as_ref().map_or(String::new(), |x| x.get(&q.id).to_string());
                    if let Err(e) = notebook::check_answer(c, &v) { ui.label(RichText::new(e).size(11.0).color(p.warn)); }
                }
            }
        });
    });
}

/// A project file: its name, the instructor's note, Open (in the editor) and the first lines as saved.
fn file_row(ui: &mut Ui, p: &Palette, st: &mut State, f: &lab::FileCell) -> Option<Out> {
    let mut out = None;
    cell_frame(ui, p, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&f.file).monospace().size(13.0).strong().color(p.text));
            if ui.small_button("Open").on_hover_text("Open the file in the editor").clicked() { out = Some(Out::OpenFile(f.file.clone())); }
        });
        if !f.body.is_empty() { md(ui, st, &f.body); }
        match st.nb.files.get(&f.file).cloned().flatten() {
            None => { ui.label(RichText::new("The file is not in the project.").size(11.5).color(p.warn)); }
            Some((t, n)) => {
                egui::CollapsingHeader::new(RichText::new(format!("{n} lines, as saved")).size(11.5).color(p.dim)).id_salt(("lab_file_cell", &f.id)).show(ui, |ui| {
                    let shown: String = t.lines().take(60).collect::<Vec<_>>().join("\n");
                    egui::Frame::new().fill(p.editor).inner_margin(egui::Margin::same(6)).show(ui, |ui| { ui.add(egui::Label::new(RichText::new(shown).monospace().size(11.5).color(p.text)).selectable(true)); });
                    if n > 60 { ui.label(RichText::new(format!("first 60 of {n} lines: Open shows the whole file")).size(11.0).color(p.dim)); }
                });
            }
        }
    });
    out
}

/// Make Report: the answers, the steps and the Check Lab results as one HTML page in the project folder (Make Submission makes it again).
fn report_row(ui: &mut Ui, p: &Palette, st: &mut State) {
    ui.label(RichText::new("Report").size(13.0).strong().color(p.accent));
    ui.label(RichText::new(format!("Make Report writes {} into the project: your answers, the steps done and your last Check Lab results. Make Submission puts a fresh copy into the zip.", notebook::REPORT_FILE)).size(11.5).color(p.dim));
    ui.horizontal_wrapped(|ui| {
        if ui.button("Make Report").clicked() { st.make_report(); }
        if let Some(Ok(f)) = &st.nb.report {
            if !crate::web::WEB && ui.small_button("Open").on_hover_text("Open the report in your web browser").clicked() { let _ = std::process::Command::new("explorer.exe").arg(f).spawn(); }
        }
    });
    match &st.nb.report {
        Some(Ok(f)) => { ui.label(RichText::new(format!("Written: {}", f.display())).size(11.5).color(p.ok)); }
        Some(Err(e)) => { ui.label(RichText::new(format!("Could not write the report: {e}")).size(11.5).color(p.err)); }
        None => {}
    }
}

/// The routes "Show me" follows for a step: the lab file's own, else the default route of its action.
pub fn routes_of(s: &lab::Step) -> Vec<Vec<String>> {
    if !s.show.is_empty() { return s.show.clone(); }
    s.act.as_deref().and_then(Do::parse).map(|d| crate::guide::routes_for(&d)).unwrap_or_default()
}

/// Where a step's control is, in words, and its name: `Home tab`, `Flow Navigator`, `Sources`.
fn control_of(route: &[String]) -> Option<(String, String)> {
    let (kind, name) = route.last()?.split_once(':')?;
    let tab = route.iter().find_map(|k| k.strip_prefix("ribtab:"));
    let place = match kind { "nav" => "Flow Navigator".to_string(), "src" => "Sources".into(), "tab" => "Tab".into(), "tool" => "Toolbar".into(), "mode" => "Title bar".into(), "rib" | "ribfold" => tab.map_or("Ribbon".to_string(), |t| format!("{t} tab")), _ => return None };
    Some((place, name.to_string()))
}

/// A picture of the button a step means, with the icon it has in the window, behind the place where it is. It is not a button itself.
fn control_picture(ui: &mut Ui, p: &Palette, route: &[String]) {
    let Some((place, name)) = control_of(route) else { return };
    let ic = match place.as_str() { "Sources" => Some(Icon::Doc), "Tab" => Some(Icon::Wave), _ => crate::command_icon(&name) };
    let (f, g) = (FontId::proportional(12.0), FontId::proportional(12.5));
    let a = ui.painter().layout_no_wrap(place.clone(), f, p.dim);
    let b = ui.painter().layout_no_wrap(name.clone(), g, p.text);
    let chip = b.size().x + if ic.is_some() { 32.0 } else { 16.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(a.size().x + 16.0 + chip, 24.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, format!("The button {name}, in: {place}")));
    let pt = ui.painter();
    let x = r.left() + a.size().x;
    pt.galley(egui::pos2(r.left(), r.center().y - a.size().y * 0.5), a, p.dim);
    icons::paint(pt, egui::pos2(x + 8.0, r.center().y), 3.5, Icon::ChevRight, p.dim);
    let c = egui::Rect::from_min_size(egui::pos2(x + 16.0, r.top() + 1.0), vec2(chip, 22.0));
    pt.rect(c, CornerRadius::same(5), p.raised, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    if let Some(ic) = ic { icons::paint(pt, egui::pos2(c.left() + 14.0, c.center().y), 6.0, ic, p.accent); }
    pt.galley(egui::pos2(c.right() - 8.0 - b.size().x, c.center().y - b.size().y * 0.5), b, p.text);
}

/// One step: a row with its tick, label and title (a click opens or closes it); open (or the current step), its text, code, "Show me"
/// (the real control pulses; the student clicks it: author 2026-12-13) and the tick.
fn step_row(ui: &mut Ui, p: &Palette, st: &mut State, s: &lab::Step, current: bool) {
    let done = st.is_done(&s.id);
    let open = st.open.as_ref().map_or(current, |o| *o == s.id);
    let label = st.lab.label(s);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::name(&resp, &format!("{label} {}: {}", s.title, if done { "done" } else { "not done" }), true);
    if resp.hovered() || current { ui.painter().rect_filled(r, CornerRadius::same(4), if current { p.accent_soft } else { p.hover }); }
    let c = egui::pos2(r.left() + 12.0, r.center().y);
    if done { icons::paint(ui.painter(), c, 6.0, Icon::Check, p.ok); } else { ui.painter().circle_stroke(c, 5.5, Stroke::new(1.2, if current { p.accent } else { p.dim })); }
    ui.painter().text(egui::pos2(r.left() + 26.0, r.center().y), Align2::LEFT_CENTER, format!("{label}  {}", s.title), FontId::proportional(13.0), if done { p.dim } else { p.text });
    if resp.clicked() { st.open = Some(if open { String::new() } else { s.id.clone() }); }
    if !open { return; }
    egui::Frame::new().inner_margin(egui::Margin { left: 26, right: 4, top: 2, bottom: 6 }).show(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(&s.body).size(12.5).color(p.text)).wrap());
        if !s.code.is_empty() {
            egui::Frame::new().fill(p.editor).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(4)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(&s.code).monospace().size(12.0).color(p.text)).selectable(true));
            });
        }
        ui.horizontal_wrapped(|ui| {
            let routes = routes_of(s);
            if let Some(r) = routes.first() { control_picture(ui, p, r); }
            if !routes.is_empty() {
                let b = ui.button("Show me").on_hover_text("Shows where the control for this step is: it pulses for a few seconds; then click it yourself");
                if b.clicked() { st.guide = Some(crate::guide::Guide::new(&s.id, routes, b.rect)); }
            }
            if lab::is_manual(s) {
                let mut on = done;
                if ui.checkbox(&mut on, "Done").on_hover_text("Tick this step when you have done it").changed() { st.set(&s.id, on); }
            } else if done {
                ui.label(RichText::new("done (checked from the project)").size(11.0).color(p.ok));
            } else {
                let mut w: Vec<String> = s.requires.iter().filter(|r| !st.is_done(r)).map(|r| st.lab.steps().find(|x| x.id == *r).map_or(r.clone(), |x| st.lab.label(x))).map(|l| format!("step {l} is done")).collect();
                w.extend(s.check.iter().map(lab::hint).filter(|h| !h.is_empty()));
                ui.label(RichText::new(format!("ticks when {}", w.join(", and "))).size(11.0).color(p.dim));
            }
        });
        for c in &s.check { if let Check::Groups { tb, groups } = c { checklab_row(ui, p, st, tb, groups.keys().cloned().collect()); } }
        if let Some(g) = st.guide.as_ref().filter(|g| g.step == s.id && g.missing) {
            ui.label(RichText::new(format!("\"{}\" is not on screen now: a pane may be folded or closed (View > Reset restores the layout).", g.target_name())).size(11.0).color(p.warn));
        }
    });
}

/// Check Lab (report 75 P2): the button, and the last result of this testbench with each group's PASS or FAIL.
fn checklab_row(ui: &mut Ui, p: &Palette, st: &mut State, tb: &str, groups: Vec<String>) {
    let running = st.checklab.as_ref().map_or(false, |c| c.tb == tb);
    ui.horizontal_wrapped(|ui| {
        let label = if st.unsaved { "Save and Check Lab" } else { "Check Lab" };
        let b = ui.add_enabled(st.checklab.is_none(), egui::Button::new(label)).on_hover_text(format!("Runs the lab's practice testbench {tb} on your saved files and shows which groups pass. Practice only: your TA marks with another testbench."));
        if b.clicked() { st.check_lab(tb, groups.clone()); }
        if running { ui.spinner(); ui.label(RichText::new(format!("running {tb}\u{2026}")).size(11.0).color(p.dim)); }
    });
    if let Some(e) = st.checklab_err.clone() { ui.label(RichText::new(e).size(11.0).color(p.err)); }
    let Some(r) = st.practice.iter().find(|x| x.tb == tb).cloned() else { return };
    let stale = !st.fp_now.is_empty() && st.fp_now != r.fingerprint;
    ui.label(RichText::new(format!("Last check: {}{}", r.when.replace('T', " "), if stale { "  (your files changed since: check again)" } else { "" })).size(11.0).color(if stale { p.warn } else { p.dim }));
    match r.status.as_str() {
        "ok" => {}
        "compile_error" => { ui.label(RichText::new("The design did not compile with the testbench:").size(11.0).color(p.err)); for e in r.compile_errors.iter().take(6) { ui.label(RichText::new(e).monospace().size(10.5).color(p.text)); } }
        "time_limit" => { ui.label(RichText::new(format!("The run did not finish in {} s (a loop that never ends?).", similera_core::labrun::PRACTICE_LIMIT.as_secs())).size(11.0).color(p.err)); }
        "no_design_files" => { ui.label(RichText::new("No design files were found in the project folder.").size(11.0).color(p.err)); }
        "tools_missing" => { ui.label(RichText::new("The simulator was not found: see Settings > Tools.").size(11.0).color(p.err)); }
        x => { ui.label(RichText::new(x).size(11.0).color(p.err)); }
    }
    for (g, o) in &r.groups {
        let col = if o == "PASS" { p.ok } else if o.starts_with("FAIL") { p.err } else { p.warn };
        ui.label(RichText::new(format!("  {g}: {o}")).size(11.5).color(col));
    }
    if !r.flags.is_empty() { ui.label(RichText::new(format!("Flags (your TA sees these too): {}", r.flags.join(" "))).size(11.0).color(p.warn)); }
}

/// The page form: every step as read-only text.
pub fn page(ui: &mut Ui, p: &Palette, l: &Lab) {
    egui::ScrollArea::vertical().id_salt("lab1_page").auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(760.0));
            ui.label(RichText::new(&l.title).size(18.0).strong().color(p.text));
            ui.label(RichText::new("The same steps, with buttons and ticks, are in Help > Lab 1 walkthrough (guided).").size(11.5).color(p.dim));
            for part in &l.parts {
                ui.add_space(12.0);
                ui.label(RichText::new(&part.title).size(15.0).strong().color(p.accent));
                if !part.intro.is_empty() { ui.label(RichText::new(&part.intro).size(12.5).color(p.text)); }
                // the notebook cells as their text (the Markdown source; the guided panel shows it formatted and takes the answers)
                let plain = |ui: &mut Ui, t: &str| { ui.add(egui::Label::new(RichText::new(t).size(12.5).color(p.text)).wrap()); };
                for c in l.cells.iter().filter(|c| c.part() == Some(part.id.as_str())) {
                    ui.add_space(6.0);
                    match c {
                        Cell::Step(s) => {
                            ui.label(RichText::new(format!("{}  {}", l.label(s), s.title)).size(13.5).strong().color(p.text));
                            plain(ui, &s.body);
                            if let Some(r) = routes_of(s).first() { control_picture(ui, p, r); }
                            if !s.code.is_empty() { ui.add(egui::Label::new(RichText::new(&s.code).monospace().size(12.0).color(p.text)).selectable(true)); }
                        }
                        Cell::Text(t) => plain(ui, &t.body),
                        Cell::Answer(a) => { ui.label(RichText::new(if a.title.is_empty() { "Answer" } else { a.title.as_str() }).size(13.5).strong().color(p.text)); plain(ui, &a.prompt); ui.label(RichText::new("(written in the guided panel)").size(11.0).color(p.dim)); }
                        Cell::Question(q) => { plain(ui, &q.prompt); for ch in &q.choices { plain(ui, &format!("  \u{25cb} {ch}")); } if !q.unit.is_empty() { ui.label(RichText::new(format!("(a number, in {})", q.unit)).size(11.0).color(p.dim)); } }
                        Cell::File(f) => { ui.label(RichText::new(&f.file).monospace().size(13.0).strong().color(p.text)); if !f.body.is_empty() { plain(ui, &f.body); } }
                        Cell::Other { .. } => {}
                    }
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("similera-lab1-{name}-{}", std::process::id())); let _ = similera_core::fsx::remove_dir_all(&d); similera_core::fsx::create_dir_all(&d).unwrap(); d }

    /// 1.0.3 changed the wording of three steps of Lab 1: ticks earned with the file of 1.0.0 to 1.0.2 stay, those of any other file go.
    #[test]
    fn ticks_of_the_earlier_lab_1_stay() {
        let base = tmp("earlier");
        let f = base.join("p.txt");
        let l = lab::parse(lab::LAB1).unwrap();
        let h = lab::lab_file_hash(lab::LAB1.as_bytes());
        assert!(!lab::LAB1_EARLIER.contains(&h.as_str()), "the current file is not in the list of earlier ones");
        for old in lab::LAB1_EARLIER {
            save(&f, "lab1", &base, old, &["a1".into(), "a7".into()]);
            assert_eq!(load(&f, &base.join("none"), &l, &base, &h), (vec!["a1".to_string(), "a7".to_string()], None));
        }
        save(&f, "lab1", &base, &"e".repeat(64), &["a1".into()]);
        let (ids, note) = load(&f, &base.join("none"), &l, &base, &h);
        assert!(ids.is_empty() && note.is_some(), "another file still clears them");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// P1: the progress file keeps one line per lab and folder, by step id; saving one keeps the others; nothing done removes the line;
    /// for Lab 1 the G-05 bits file is read once (bit i = the i-th step).
    #[test]
    fn p1_progress_by_step_id_and_g05_migration() {
        let d = tmp("prog");
        let (f, old) = (d.join("lab-progress.txt"), d.join("lab1-progress.txt"));
        let l = builtin();
        let h = lab::lab_file_hash(lab::LAB1.as_bytes());
        let (a, b) = (d.join("A"), d.join("B"));
        assert!(load(&f, &old, &l, &a, &h).0.is_empty());
        similera_core::fsx::write(&old, format!("{}\t{}\n", 1u64 | (1 << 9), key(&a))).unwrap();
        assert_eq!(load(&f, &old, &l, &a, &h).0, vec!["a1".to_string(), "b1".to_string()], "G-05 bits 0 and 9");
        assert!(load(&f, &old, &l, &a, "other-hash").0.is_empty(), "the G-05 file is only for the built-in Lab 1");
        save(&f, "lab1", &a, &h, &["a1".into(), "a2".into()]); save(&f, "lab1", &b, &h, &["a1".into()]); save(&f, "other", &a, "x", &["x".into()]);
        assert_eq!(load(&f, &old, &l, &a, &h), (vec!["a1".to_string(), "a2".to_string()], None), "the new file wins over the old one");
        assert_eq!(load(&f, &old, &l, &b, &h).0, vec!["a1".to_string()]);
        assert!(read(&f).contains("other\t"), "other labs' lines are kept");
        // the file changed: progress cleared with a note; putting the old file back does not bring the ticks back
        let (ids, note) = load(&f, &old, &l, &b, "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee");
        assert!(ids.is_empty() && note.unwrap().contains("cleared"));
        save(&f, "lab1", &b, "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", &["a1".into(), "a2".into(), "a3".into()]);
        let (ids, note) = load(&f, &old, &l, &b, &h);
        assert!(ids.is_empty() && note.is_some(), "edited, ticked, put back: nothing carries over");
        save(&f, "lab1", &b, &h, &[]);
        assert_eq!(load(&f, &old, &l, &b, &h), (vec![], None), "an empty line keeps the hash");
        // a line from before the hash (lab id, folder, ids) keeps its ticks once
        similera_core::fsx::write(&f, format!("lab1\t{}\ta1,a2\n", key(&a))).unwrap();
        assert_eq!(load(&f, &old, &l, &a, &h), (vec!["a1".to_string(), "a2".to_string()], None));
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// P1: a project's own lab.simlab is shown; a broken one falls back to the built-in Lab 1 with its message id.
    #[test]
    fn p1_project_lab_overrides_and_errors_fall_back() {
        let d = tmp("proj");
        let (l, s, e, h) = load_lab(&d, None);
        assert_eq!((l.id.as_str(), s, e), ("lab1", Source::Builtin, None));
        assert_eq!(h, lab::lab_file_hash(lab::LAB1.as_bytes()));
        let ta = lab::LAB1.replace("\"Lab 1: from source to board\"", "\"Lab 3 (TA edition)\"");
        similera_core::fsx::write(d.join("lab3.simlab"), &ta).unwrap();
        let (l, s, e, h) = load_lab(&d, None);
        assert_eq!(l.title, "Lab 3 (TA edition)"); assert_eq!(s.name(), "lab3.simlab"); assert!(e.is_none());
        assert_eq!(h, lab::lab_file_hash(ta.as_bytes()), "the hash of the file's bytes");
        similera_core::fsx::write(d.join("lab4.simlab"), lab::LAB1.replace("\"Lab 1: from source to board\"", "\"Lab 4\"")).unwrap();
        assert_eq!(load_lab(&d, None).0.title, "Lab 3 (TA edition)", "several: the first by name");
        assert_eq!(load_lab(&d, Some(&d.join("lab4.simlab"))).0.title, "Lab 4", "the student's choice");
        similera_core::fsx::write(d.join(lab::PROJECT_LAB), "{ \"format\": 1, ").unwrap();
        let (l, s, e, _) = load_lab(&d, None);
        assert_eq!(l.title, "Lab 1: from source to board"); assert_eq!(s.name(), lab::PROJECT_LAB); assert_eq!(e.map(|e| e.id), Some("LAB-010"));
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// G-05/P1: the panel and the page draw every step (the panel's open step its text) in a plain context.
    #[test]
    fn g05_panel_and_page_draw() {
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let mut st = State::default();
        let mut out_page = false;
        let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(420.0, 2400.0))), ..Default::default() }, |ui| {
            if let Out::ShowPage = panel(ui, &p, &mut st, None, false, false) { out_page = true; }
        });
        assert_eq!(st.current().as_deref(), Some("a1"));
        let l = st.lab.clone();
        let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 4000.0))), ..Default::default() }, |ui| page(ui, &p, &l));
        assert!(!out_page);
    }

    /// Every step of the built-in lab that names a control has a picture of it, with the icon the window uses.
    #[test]
    fn the_steps_show_the_button_they_mean() {
        let l = builtin();
        let mut n = 0;
        for s in l.steps() {
            let Some(r) = routes_of(s).first().cloned() else { continue };
            let (place, name) = control_of(&r).unwrap_or_else(|| panic!("{}: {r:?}", s.id));
            assert!(matches!(place.as_str(), "Sources" | "Tab") || crate::command_icon(&name).is_some(), "{}: no icon for {name} ({place})", s.id);
            n += 1;
        }
        assert!(n >= 10, "{n}");
        assert_eq!(control_of(&["ribtab:Home".into(), "rib:New".into()]), Some(("Home tab".into(), "New".into())));
    }

    /// TA session key (author 2026-12-16): a short key is refused; with a key the panel's code is the keyed one and the panel draws "set,
    /// key id"; Make Submission writes the key id, not the key; Clear key goes back to the unkeyed code; the key survives a project change.
    #[test]
    fn session_key_in_panel() {
        let base = tmp("key");
        let d = base.join("led4");
        similera_core::fsx::create_dir_all(&d).unwrap();
        similera_core::fsx::write(d.join("similera.proj"), "format=1\nname=led4\ntop=led4\n").unwrap();
        similera_core::fsx::write(d.join("led4.v"), "module led4; endmodule\n").unwrap();
        similera_core::fsx::write(d.join(STUDENT_FILE), "2006001\n").unwrap();
        let f = Facts { dir: d.clone(), top: "led4".into(), constraints: None, runs: vec![], bit_fresh: true, practice: vec![] };
        let mut st = State::default();
        st.refresh(&f);
        let fp = lab::design_fingerprint(&lab::project_files(&d).unwrap());
        let unkeyed = lab::submission_code("2006001", "lab1", &st.hash, &fp, similera_core::EDITION);
        assert_eq!(st.sub.code, unkeyed);
        st.set_key("too-short");
        assert!(st.key.is_none() && st.key_err.contains("LAB-020") && st.key_typing.is_empty());
        st.set_key("7k3m-q9tv-2xhd-8rwn");
        assert!(st.key.is_some() && st.key_err.is_empty());
        st.refresh(&f);
        let k = SessionKey::new("7K3MQ9TV2XHD8RWN", "").unwrap();
        assert_eq!(st.sub.code, lab::submission_code_keyed(Some(&k), "2006001", "lab1", &st.hash, &fp, similera_core::EDITION));
        assert_ne!(st.sub.code, unkeyed);
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(420.0, 3000.0))), ..Default::default() }, |ui| { let _ = panel(ui, &p, &mut st, Some("led4"), false, false); });
        st.submit(true);
        let (zip, _, code) = st.sub.last.clone().unwrap().unwrap();
        assert_eq!(code, st.sub.code);
        let txt = similera_core::fsx::read_to_string(d.join(lab::SUBMISSION_TXT)).unwrap();
        assert!(txt.contains(&format!("key_id: {} ", k.id())) && !txt.to_uppercase().contains("7K3M"), "{txt}");
        // a project change keeps the key (the shell keeps it across Finish and clear as well)
        let d2 = tmp("key2");
        similera_core::fsx::write(d2.join("similera.proj"), "format=1\nname=led4\ntop=led4\n").unwrap();
        st.refresh(&Facts { dir: d2.clone(), ..f.clone() });
        assert!(st.key.is_some());
        st.clear_key();
        st.refresh(&f);
        assert_eq!(st.sub.code, unkeyed);
        assert!(zip.starts_with(&base));
        let _ = similera_core::fsx::remove_dir_all(&base); let _ = similera_core::fsx::remove_dir_all(&d2);
    }

    /// P3: a notebook lab draws (text, answer, question, file and check cells); a typed answer is written to the answers file with the lab's
    /// id and hash; Make Report writes the page with the answer; a link the text opens waits for the student's yes.
    #[test]
    fn p3_notebook_panel() {
        let d = tmp("nb");
        similera_core::fsx::write(d.join("similera.proj"), "format=1\nname=led4\ntop=led4\n").unwrap();
        similera_core::fsx::write(d.join("led4.v"), "module led4; endmodule\n").unwrap();
        let lab_text = r#"{ "format": 1, "id": "nb", "version": "1", "title": "Notebook", "project": { "top": "led4", "files": ["led4.v"] },
          "parts": [ { "id": "a", "title": "Part A" } ],
          "cells": [
            { "kind": "text", "id": "t1", "part": "a", "body": "Read **this** and see [the guide](https://example.org)." },
            { "kind": "answer", "id": "w1", "part": "a", "prompt": "Explain the counter." },
            { "kind": "question", "id": "q1", "part": "a", "prompt": "Which edge?", "form": "choice", "choices": ["rising", "falling"] },
            { "kind": "question", "id": "q2", "part": "a", "prompt": "Period?", "form": "number", "unit": "ns" },
            { "kind": "file", "id": "f1", "part": "a", "file": "led4.v" },
            { "kind": "check", "id": "c1", "part": "a", "title": "Check", "tb": "tb_p.sv", "groups": { "count": 10 } }
          ] }"#;
        similera_core::fsx::write(d.join(lab::PROJECT_LAB), lab_text).unwrap();
        let f = Facts { dir: d.clone(), top: "led4".into(), constraints: None, runs: vec![], bit_fresh: false, practice: vec![] };
        let mut st = State::default();
        st.refresh(&f);
        assert_eq!(st.lab.id, "nb");
        assert!(st.nb.files.get("led4.v").cloned().flatten().is_some(), "the file cell's file is read");
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let mut frame = |st: &mut State| { let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(420.0, 3000.0))), ..Default::default() }, |ui| { let _ = panel(ui, &p, st, Some("led4"), false, false); }); };
        frame(&mut st);
        st.nb.editing = Some("w1".into());
        *st.answer_mut("w1") = "It counts **up**.".into();
        *st.answer_mut("q1") = "rising".into();
        st.nb.dirty = Some(Instant::now());
        frame(&mut st);
        st.flush_answers();
        let a = notebook::load(&d).unwrap().unwrap();
        assert_eq!((a.lab.as_str(), a.lab_sha256.as_str(), a.get("w1"), a.get("q1")), ("nb", st.hash.as_str(), "It counts **up**.", "rising"));
        assert!(!a.answers.contains_key("q2"), "empty answers are left out");
        st.make_report();
        let r = similera_core::fsx::read_to_string(d.join(notebook::REPORT_FILE)).unwrap();
        assert!(r.contains("<strong>up</strong>") && r.contains("&#9745; rising"));
        st.nb.link_ask = Some("javascript:alert(1)".into());
        frame(&mut st);
        assert!(st.nb.link_ask.is_some(), "the link waits for a yes");
        let opened = ctx.output(|o| o.commands.iter().any(|c| matches!(c, egui::OutputCommand::OpenUrl(_))));
        assert!(!opened, "nothing opened without the student's yes");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }
}

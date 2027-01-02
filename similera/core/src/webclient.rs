// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! SIMILERA Web (report 78): the page's side of a flow run in the simulation Worker. The page's main thread must not wait for a tool, so a
//! run goes to the Worker (web/js/flow-worker.js) through the JavaScript client web/js/flow-client.js, which installs
//! `globalThis.simileraFlow = { start(id, reqJson, filesPack, liveJson), cancel(), liveSupport(), fastStatus() }`. [`start`] returns a `flow::Job` like
//! `flow::start`; its events arrive in `job.rx` when the Worker answers: the client calls the export [`similera_flow_reply`], which first
//! writes the files the run created or changed into the page's file system (VCD, sim.vvp, the run folder), removes the ones it removed,
//! prunes the run folders, and then sends every event in order and calls `notify` (the GUI's repaint).
//!
//! [`start_board`] sends a batch board simulation (`webproto::BoardReq`, author 2026-12-23) the same way; its answer (`webproto::BoardResult`)
//! goes to the caller's `done` after the files are written, so the page reads the run's VCD from its own file system.
//!
//! A live board run (`BoardReq::live`, [`LiveIo`]) needs a cross-origin isolated page ([`live_support`]): the page and the Worker share a
//! SharedArrayBuffer (web/js/live.js). The client asks [`similera_live_inputs`] every few milliseconds for the input files the board pane
//! writes into the page's file system (the control line, the Force line; the desktop format) and puts them into the buffer, which the
//! Worker's host reads when vvp opens them; the VCD pieces the Worker sends while vvp runs are appended to the page's copy of the VCD by
//! [`similera_live_chunk`], so the board pane reads the growing file as on the desktop. Stop sets the buffer's stop flag: vvp stops at its
//! next WASI call and the Worker answers as for any run (stopped, with what was simulated); a Worker that does not answer in time is ended
//! by the client, which then calls [`similera_flow_stopped`].
//!
//! The project folder is sent without its `runs/` folder (the Worker writes one new run folder). Cancel: [`cancel`] stops the Worker
//! (the JavaScript client starts a new one at the next run); every pending job ends with a "stopped" warning and `Done { ok: false }` (a board
//! run with the error "stopped"). `job.cancel` is not watched: call [`cancel`] where the desktop sets it.

use crate::flow::{Cfg, Event, Job, Notify, Sev, Step};
use crate::webproto::{self, BoardReq, BoardResult, FlowReq, FlowResp};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = simileraFlow, js_name = start)]
    fn js_start(id: u32, req: &str, files: &[u8], live: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_namespace = simileraFlow, js_name = cancel)]
    fn js_cancel() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_namespace = simileraFlow, js_name = liveSupport)]
    fn js_live_support() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_namespace = simileraFlow, js_name = fastStatus)]
    fn js_fast_status() -> Result<JsValue, JsValue>;
}

/// What the answer of a comparison goes to (called once, on the page's thread).
pub type TruthDone = Box<dyn FnOnce(Result<crate::truth::Truth, String>)>;
pub type CompareDone = Box<dyn FnOnce(Result<crate::breadboard::compare::Compared, String>)>;
/// What a board run's answer goes to (called once, on the page's thread).
pub type BoardDone = Box<dyn FnOnce(Result<BoardResult, String>)>;

/// The files of a live board run in the page's file system: the input files the testbench reads (in order: the control file, then the Force
/// file), and the VCD the Worker's pieces are appended to.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct LiveIo {
    pub inputs: Vec<String>, pub vcd: String,
    /// the folder of the VGA pictures: each finished one arrives while the run goes on (`similera_live_file`)
    pub frames: String,
    /// run it in the fast engine (web/js/fast) when the design is in its checked set; otherwise Icarus runs it as always
    pub fast: bool,
}

/// What the Worker said about the fast engine for the live run going on (or the last one).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum FastState {
    /// not asked for, or no answer yet
    #[default] None,
    /// the design runs in the fast engine
    On,
    /// Icarus runs the design, for this reason
    Off(String),
}

impl FastState {
    /// The Worker's line: `on|<ms>` or `off|<reason>`.
    pub fn of_line(s: &str) -> FastState {
        match s.split_once('|') { Some(("on", _)) => FastState::On, Some(("off", why)) => FastState::Off(why.trim().to_string()), _ => FastState::None }
    }
}

enum To { Flow(Sender<Event>), Board(BoardDone), Compare(CompareDone), Truth(TruthDone) }
struct Pending { to: To, notify: Notify, dir: PathBuf, keep: usize }

thread_local! {
    static PENDING: RefCell<HashMap<u32, Pending>> = RefCell::new(HashMap::new());
    static LIVE: RefCell<HashMap<u32, LiveIo>> = RefCell::new(HashMap::new());
    static FAST: RefCell<FastState> = const { RefCell::new(FastState::None) };
    static NEXT: Cell<u32> = const { Cell::new(1) };
}

fn line(tx: &Sender<Event>, sev: Sev, text: String) {
    let _ = tx.send(Event::Line { tool: "flow".into(), sev, text, promote: true, loc: None });
}

/// Ends a pending job with an error (a flow run: an Error line and `Done { ok: false }`; a board run: `Err`).
fn fail(p: Pending, sev: Sev, text: String) {
    match p.to {
        To::Flow(tx) => { line(&tx, sev, text); let _ = tx.send(Event::Done { ok: false }); }
        To::Board(done) => done(Err(text)),
        To::Compare(done) => done(Err(text)),
        To::Truth(done) => done(Err(text)),
    }
    (p.notify)();
}

/// The files of the project folder to send (everything but `runs/`), as a pack.
pub fn project_pack(dir: &Path) -> Vec<u8> {
    let runs = format!("{}/runs/", dir.display().to_string().replace('\\', "/").trim_end_matches('/'));
    let files: Vec<(String, Vec<u8>)> = webproto::tree(dir).into_iter().filter(|(p, _)| !p.starts_with(&runs)).collect();
    webproto::pack(&files)
}

fn send(req: &FlowReq, dir: &Path, p: Pending, live: Option<LiveIo>) {
    let id = NEXT.with(|n| { let v = n.get(); n.set(v + 1); v });
    let json = serde_json::to_string(req).unwrap_or_default();
    let files = project_pack(dir);
    let live_json = live.as_ref().map_or(String::new(), |l| serde_json::to_string(l).unwrap_or_default());
    PENDING.with(|x| x.borrow_mut().insert(id, p));
    if let Some(l) = live { FAST.with(|x| *x.borrow_mut() = FastState::None); LIVE.with(|x| x.borrow_mut().insert(id, l)); }
    if let Err(e) = js_start(id, &json, &files, &live_json) {
        LIVE.with(|x| x.borrow_mut().remove(&id));
        if let Some(p) = PENDING.with(|x| x.borrow_mut().remove(&id)) {
            fail(p, Sev::Error, format!("the simulation worker could not be started: {}", e.as_string().unwrap_or_else(|| format!("{e:?}"))));
        }
    }
}

/// Starts `steps` of the project `c` in the simulation Worker (only `Sim` and `Vwf` can succeed in a browser).
pub fn start(notify: Notify, steps: Vec<Step>, c: Cfg) -> Job {
    let (tx, rx) = std::sync::mpsc::channel();
    let total = steps.len();
    let req = FlowReq {
        dir: c.dir.display().to_string().replace('\\', "/"), steps, verbosity: Some(c.verbosity.as_str().to_string()),
        vwf_tb: c.vwf_tb.as_ref().map(|p| p.display().to_string().replace('\\', "/")), record: Some(c.record),
        sim_timeout_s: Some(c.sim_limits.timeout.map_or(0, |d| d.as_secs())), board: None, breadboard: false, truth: None,
    };
    send(&req, &c.dir, Pending { to: To::Flow(tx), notify, dir: c.dir.clone(), keep: c.keep_runs }, None);
    Job { rx, cancel: Arc::new(AtomicBool::new(false)), total }
}

/// Starts a board simulation of the project in `dir` in the simulation Worker; `done` gets its answer after the run's files (the VCD,
/// the testbench, the run folder) are in the page's file system. `live`: the files of a live run (`req.live` is set), see the module notes.
pub fn start_board(notify: Notify, dir: &Path, keep_runs: usize, req: BoardReq, live: Option<LiveIo>, done: BoardDone) {
    let r = FlowReq { dir: dir.display().to_string().replace('\\', "/"), board: Some(req), ..Default::default() };
    send(&r, dir, Pending { to: To::Board(done), notify, dir: dir.to_path_buf(), keep: keep_runs }, live);
}

/// Compares the truth table of the breadboard of the project in `dir` with its Verilog, in the simulation Worker.
pub fn start_compare(notify: Notify, dir: &Path, done: CompareDone) {
    let r = FlowReq { dir: dir.display().to_string().replace('\\', "/"), breadboard: true, ..Default::default() };
    send(&r, dir, Pending { to: To::Compare(done), notify, dir: dir.to_path_buf(), keep: usize::MAX }, None);
}

/// Makes the truth table of `module` of the project in `dir`, in the simulation Worker.
pub fn start_truth(notify: Notify, dir: &Path, module: &str, done: TruthDone) {
    let r = FlowReq { dir: dir.display().to_string().replace('\\', "/"), truth: Some(module.into()), ..Default::default() };
    send(&r, dir, Pending { to: To::Truth(done), notify, dir: dir.to_path_buf(), keep: usize::MAX }, None);
}

/// Whether a live board run can start in this page: `Err` with the reason when it cannot (no SharedArrayBuffer: the page is not cross-origin
/// isolated; or the simulation worker's client is not loaded).
pub fn live_support() -> Result<(), String> {
    match js_live_support() {
        Ok(v) => match v.as_string() { Some(s) if !s.is_empty() => Err(s), _ => Ok(()) },
        Err(_) => Err("the simulation worker is not loaded in this page".into()),
    }
}

/// Stop. A live run is asked to stop (its answer comes as for any run, with what was simulated). Otherwise the Worker is ended and every
/// pending job ends with a "stopped" warning and `Done { ok: false }` (a board run: `Err("simulation stopped")`).
pub fn cancel() {
    let graceful = js_cancel().ok().and_then(|v| v.as_bool()).unwrap_or(false);
    if graceful { return; }
    LIVE.with(|x| x.borrow_mut().clear());
    let all: Vec<Pending> = PENDING.with(|p| p.borrow_mut().drain().map(|(_, v)| v).collect());
    for p in all { fail(p, Sev::Warning, "simulation stopped".into()); }
}

/// Called by web/js/flow-client.js with the Worker's answer to job `id`: `resp_json` is a `webproto::FlowResp`, `files` the pack of
/// created or changed files. An unknown id (a cancelled job) is ignored.
#[wasm_bindgen]
pub fn similera_flow_reply(id: u32, resp_json: &str, files: &[u8]) {
    LIVE.with(|x| x.borrow_mut().remove(&id));
    let Some(p) = PENDING.with(|x| x.borrow_mut().remove(&id)) else { return };
    let resp = match serde_json::from_str::<FlowResp>(resp_json) {
        Ok(r) => r,
        Err(e) => return fail(p, Sev::Error, format!("the simulation worker's answer cannot be read: {e}")),
    };
    let written = webproto::unpack(files).map_err(|e| e.to_string()).and_then(|f| webproto::write_files(&f).map_err(|e| e.to_string()));
    webproto::remove_files(&resp.removed);
    let ran = resp.ok || resp.board.as_ref().map_or(false, |b| b.error.is_none());
    if ran { crate::runlog::prune(&p.dir, p.keep); }
    match p.to {
        To::Flow(tx) => {
            if let Err(e) = written { line(&tx, Sev::Error, format!("the simulation results could not be stored: {e}")); }
            for e in resp.events { let _ = tx.send(e); }
        }
        To::Board(done) => done(match (written, resp.board) {
            (Err(e), _) => Err(format!("the simulation results could not be stored: {e}")),
            (Ok(()), Some(b)) => Ok(b),
            (Ok(()), None) => Err("the simulation worker answered without a board simulation result".into()),
        }),
        To::Truth(done) => done(resp.truth.unwrap_or_else(|| Err("the simulation worker answered without a truth table".into()))),
        To::Compare(done) => done(resp.breadboard.unwrap_or_else(|| Err("the simulation worker answered without a comparison".into()))),
    }
    (p.notify)();
}

/// Called by web/js/flow-client.js when the Worker failed (a load error, a crash): the job ends with that error.
#[wasm_bindgen]
pub fn similera_flow_failed(id: u32, error: &str) {
    LIVE.with(|x| x.borrow_mut().remove(&id));
    let Some(p) = PENDING.with(|x| x.borrow_mut().remove(&id)) else { return };
    fail(p, Sev::Error, format!("the simulation worker failed: {error}"));
}

/// Called by web/js/flow-client.js when it ended the Worker after Stop (a live run that did not answer in time): the job ends "stopped".
#[wasm_bindgen]
pub fn similera_flow_stopped(id: u32) {
    LIVE.with(|x| x.borrow_mut().remove(&id));
    let Some(p) = PENDING.with(|x| x.borrow_mut().remove(&id)) else { return };
    fail(p, Sev::Warning, "simulation stopped".into());
}

/// Called by web/js/flow-client.js during live run `id`: the input files as they are now in the page's file system (a pack, in the order
/// of `LiveIo::inputs`; a missing file is empty). An unknown id gives an empty pack.
#[wasm_bindgen]
pub fn similera_live_inputs(id: u32) -> Vec<u8> {
    let files: Vec<(String, Vec<u8>)> = LIVE.with(|x| x.borrow().get(&id).map_or(vec![], |l| l.inputs.iter().map(|p| (p.clone(), crate::fsx::read(p).unwrap_or_default())).collect()));
    webproto::pack(&files)
}

/// Whether the engine of Celox has arrived in this page; it is loaded in the background after the window has started.
#[derive(Clone, Debug, PartialEq)]
pub enum FastLoad { /** this build has none */ Absent, /** percent */ Loading(u8), Ready, Failed(String) }

pub fn fast_load() -> FastLoad {
    let s = js_fast_status().ok().and_then(|v| v.as_string()).unwrap_or_default();
    match s.split_once('|') {
        Some(("failed", why)) => FastLoad::Failed(why.to_string()),
        Some((_, n)) => FastLoad::Loading(n.parse().unwrap_or(0)),
        None => match s.as_str() { "ready" => FastLoad::Ready, "absent" => FastLoad::Absent, _ => FastLoad::Loading(0) },
    }
}

/// The fast engine's state for the shown live run.
pub fn fast_state() -> FastState { FAST.with(|x| x.borrow().clone()) }

/// Called by web/js/flow-client.js when the Worker says whether live run `id` goes in the fast engine.
#[wasm_bindgen]
pub fn similera_live_info(id: u32, text: &str) {
    if LIVE.with(|x| x.borrow().contains_key(&id)) { FAST.with(|x| *x.borrow_mut() = FastState::of_line(text)); }
}

/// Called by web/js/flow-client.js with a finished VGA picture of live run `id`, or the index of them, for the VGA monitor of the board pane.
#[wasm_bindgen]
pub fn similera_live_file(id: u32, path: &str, bytes: &[u8]) {
    let Some(dir) = LIVE.with(|x| x.borrow().get(&id).map(|l| l.frames.clone())) else { return };
    if dir.is_empty() || !path.strip_prefix(&dir).is_some_and(|r| r.starts_with('/') && !r[1..].contains('/')) { return; }
    let _ = crate::fsx::create_dir_all(&dir);
    let _ = crate::fsx::write(path, bytes);
    // a browser tab in the background draws nothing, so the window does not delete the old ones then
    crate::boardsim::sweep_pictures(Path::new(&dir), crate::boardsim::LIVE_PICTURE_BYTES);
}

/// Called by web/js/flow-client.js with a piece of live run `id`'s VCD: appended to the page's copy of the VCD (the board pane reads it at its
/// own refresh rate, so no repaint is asked here).
#[wasm_bindgen]
pub fn similera_live_chunk(id: u32, chunk: &[u8]) {
    use std::io::Write;
    let Some(vcd) = LIVE.with(|x| x.borrow().get(&id).map(|l| l.vcd.clone())) else { return };
    if let Some(parent) = Path::new(&vcd).parent() { let _ = crate::fsx::create_dir_all(parent); }
    // a failed append shows as a picture that stops growing; the Worker's answer brings the whole VCD at the end
    if let Ok(mut f) = crate::fsx::OpenOptions::new().append(true).create(true).open(&vcd) { let _ = f.write_all(chunk); }
}

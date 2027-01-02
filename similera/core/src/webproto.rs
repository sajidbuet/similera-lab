// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! SIMILERA Web (report 78): what the page, the simulation Worker and the Worker's tool host exchange. Plain data and pure functions, so
//! they compile and are tested on the desktop too; the browser-only parts are `webhost.rs` (exec::run in the Worker) and `webclient.rs`
//! (the page's side).
//!
//! Two calls cross the JavaScript boundary:
//! 1. Page -> Worker, a flow run: a [`FlowReq`] (JSON) and the project folder's files as one [`pack`]. The Worker restores the files into
//!    its own in-memory file system (`fsx::mem`), runs `flow::start` there ([`run_flow`]) and answers with a [`FlowResp`] (JSON: every
//!    `flow::Event` in order) and a pack of the files the run created or changed (VCD, sim.vvp, the run folder).
//! 2. Rust -> JavaScript inside the Worker, one tool call: `exec::run` sends a [`ToolReq`] (JSON) to `globalThis.simileraHost.runTool`
//!    and gets a [`ToolResp`]. The host runs Icarus Verilog (ivlpp, ivl, vvp as WASI programs) synchronously and reads and writes the
//!    same in-memory file system through the Worker module's `vfs_*` exports, so no file list is copied around a tool call.

use crate::flow::{self, Event, Step};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The words every "tool not in the browser" line holds (message FLW-004 matches them).
pub const NOT_IN_BROWSER: &str = "not available in the browser";

/// The tools the browser build runs (registry ids, as `exec::Exec::tool`).
pub const BROWSER_TOOLS: &[&str] = &["iverilog", "vvp"];

/// The bundle folder the browser build pretends to have: tool paths are only names there (the host runs the tools by their id).
pub const WEB_BUNDLE: &str = "/similera-bundle";

/// The line for a tool that the browser build cannot run.
pub fn not_in_browser_text(tool: &str) -> String {
    format!("{tool}: {NOT_IN_BROWSER} (SIMILERA Web runs only the simulator, Icarus Verilog); use the desktop SIMILERA for this step")
}

/// One tool call (`exec::run` in the browser). Paths use `/`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ToolReq {
    pub tool: String,
    pub exe: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub stdin: Option<String>,
    pub stdout_file: Option<String>,
    /// stop the program after this many milliseconds (the simulation time limit)
    pub timeout_ms: Option<u64>,
    /// stop the program when this file grows beyond the byte count (the dump-size cap of a simulation)
    pub watch: Option<(String, u64)>,
}

/// The answer to a [`ToolReq`].
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ToolResp {
    /// exit code (None: the program was stopped)
    pub rc: Option<i32>,
    /// the output in the order it was written: (1 stdout or 2 stderr, text)
    pub out: Vec<(u8, String)>,
    #[serde(default)]
    pub timed_out: bool,
    /// stopped because the watched file passed its cap
    #[serde(default)]
    pub capped: bool,
    /// stopped by the page's stop flag (Stop of a live board run, web/js/live.js)
    #[serde(default)]
    pub stopped: bool,
    /// the program could not be run at all (in words for the user)
    #[serde(default)]
    pub error: Option<String>,
}

/// A flow run asked of the Worker.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FlowReq {
    /// the project folder in the file system (as in the page, e.g. `/home/mini-cpu`)
    pub dir: String,
    /// the steps; only `Sim` and `Vwf` can succeed in a browser
    pub steps: Vec<Step>,
    /// `normal`, `verbose` or `debug` (None: normal)
    #[serde(default)]
    pub verbosity: Option<String>,
    /// the waveform testbench of a `Vwf` step
    #[serde(default)]
    pub vwf_tb: Option<String>,
    /// write the run folder `runs/<id>/` (None: yes, as on the desktop)
    #[serde(default)]
    pub record: Option<bool>,
    /// overrides the project's simulation time limit (0: none)
    #[serde(default)]
    pub sim_timeout_s: Option<u64>,
    /// a board simulation run instead of the steps (author 2026-12-23: batch runs of the basic parts, `boardsim::basic`)
    #[serde(default)]
    pub board: Option<BoardReq>,
    /// compare the truth table of the project's breadboard with its Verilog instead of the steps (`breadboard::compare`)
    #[serde(default)]
    pub breadboard: bool,
    /// make the truth table of this module instead of the steps (`truth::run`)
    #[serde(default)]
    pub truth: Option<String>,
}

/// A batch board simulation in the Worker (`boardsim::run` with `RunOpts::basic`, Icarus): the stimulus of the switches and buttons, the run
/// length and the simulation-only parameter overrides. What the other parts' inputs would need is not sent: `basic` leaves those parts out.
/// A live run (`live`) has no end: the testbench reads the control file (and the Force file) while it runs; in the browser the Worker's host
/// answers those reads from the page (web/js/live.js) and streams the VCD to it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BoardReq {
    /// the board pack id (None: the project's part decides, as `BoardPack::for_part`)
    #[serde(default)]
    pub board: Option<String>,
    pub run_ns: u64,
    #[serde(default)]
    pub overrides: Vec<(String, String)>,
    /// initial input levels by port bit (`SimSpec::initial`)
    #[serde(default)]
    pub initial: Vec<(String, bool)>,
    /// input changes (time ns, port bit, level), as `Timeline::changes`
    #[serde(default)]
    pub changes: Vec<(u64, String, bool)>,
    /// the VCD cap in bytes (None: the project's, `RunOpts::for_project`)
    #[serde(default)]
    pub vcd_cap: Option<u64>,
    /// the time limit of vvp in seconds (None or 0: none)
    #[serde(default)]
    pub timeout_s: Option<u64>,
    /// a live run (`SimSpec::live`, `forces`, `force_file`)
    #[serde(default)]
    pub live: Option<BoardLive>,
}

/// The live part of a [`BoardReq`]: the control file and its polling period, the forced signals and their control file (G-12).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BoardLive {
    pub ctl: String,
    pub poll_ns: u64,
    #[serde(default)]
    pub forces: Vec<String>,
    #[serde(default)]
    pub force_file: String,
}

impl BoardReq {
    /// The request for `spec` (only its run length, overrides, initial levels, timeline changes and live part are used).
    pub fn of_spec(spec: &crate::boardsim::SimSpec, board: Option<&str>) -> BoardReq {
        BoardReq {
            board: board.map(str::to_string), run_ns: spec.run_ns, overrides: spec.overrides.clone(),
            initial: spec.initial.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            changes: spec.timeline.changes.iter().map(|c| (c.t_ns, c.bit.clone(), c.value)).collect(), vcd_cap: None, timeout_s: None,
            live: spec.live.as_ref().map(|l| BoardLive { ctl: l.ctl.clone(), poll_ns: l.poll_ns, forces: spec.forces.clone(), force_file: spec.force_file.clone() }),
        }
    }
    /// The simulation spec of the request (Icarus).
    pub fn spec(&self) -> crate::boardsim::SimSpec {
        let mut s = crate::boardsim::SimSpec { run_ns: self.run_ns, overrides: self.overrides.clone(), ..Default::default() };
        s.initial = self.initial.iter().cloned().collect();
        s.timeline.changes = self.changes.iter().map(|(t, b, v)| crate::boardsim::Change { t_ns: *t, bit: b.clone(), value: *v }).collect();
        if let Some(l) = &self.live {
            s.live = Some(crate::boardsim::Live { ctl: l.ctl.clone(), poll_ns: l.poll_ns });
            s.forces = l.forces.clone();
            s.force_file = l.force_file.clone();
        }
        s
    }
}

/// The Worker's answer to a [`BoardReq`]: what the page needs of `boardsim::BoardRun` (it builds the map itself, `boardsim::basic`, and reads
/// the VCD from the files that come back), the log lines in order and, for checks, the last value of each mapped output (`final_outputs`).
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct BoardResult {
    /// the run could not start (`boardsim::run` returned an error)
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub log: Vec<String>,
    #[serde(default)]
    pub tb: String,
    #[serde(default)]
    pub vcd: String,
    #[serde(default)]
    pub vcd_bytes: u64,
    #[serde(default)]
    pub compile_s: f32,
    #[serde(default)]
    pub sim_s: f32,
    #[serde(default)]
    pub cycles: u64,
    #[serde(default)]
    pub rate: Option<f64>,
    /// `cap`, `cancelled` or `timeout` (`boardsim::Stopped`)
    #[serde(default)]
    pub stopped: Option<String>,
    #[serde(default)]
    pub msgs: Vec<crate::messages::Msg>,
    #[serde(default)]
    pub run_dir: Option<String>,
    #[serde(default)]
    pub exit: i32,
    #[serde(default)]
    pub end_values: Vec<(String, String)>,
}

impl BoardResult {
    fn of_run(r: &crate::boardsim::BoardRun, log: Vec<String>) -> BoardResult {
        use crate::boardsim::Stopped;
        BoardResult {
            error: None, log, tb: slash(&r.tb), vcd: slash(&r.vcd), vcd_bytes: r.vcd_bytes, compile_s: r.compile_s, sim_s: r.sim_s, cycles: r.cycles, rate: r.rate,
            stopped: r.stopped.as_ref().map(|s| match s { Stopped::Cap => "cap", Stopped::Cancelled => "cancelled", Stopped::Timeout => "timeout" }.to_string()),
            msgs: r.msgs.clone(), run_dir: r.run_dir.as_deref().map(slash), exit: r.exit,
            end_values: if r.stopped.is_none() && r.exit == 0 { crate::boardsim::final_outputs(r) } else { vec![] },
        }
    }
    /// The run as `boardsim::run` returned it in the Worker, on the map `map` (the page's `boardsim::basic` map of the same project).
    pub fn into_run(self, map: crate::boardsim::BoardMap) -> Result<crate::boardsim::BoardRun, String> {
        use crate::boardsim::Stopped;
        if let Some(e) = self.error { return Err(e); }
        Ok(crate::boardsim::BoardRun {
            map, tb: PathBuf::from(self.tb), vcd: PathBuf::from(self.vcd), vcd_bytes: self.vcd_bytes, compile_s: self.compile_s, sim_s: self.sim_s, cycles: self.cycles, rate: self.rate,
            stopped: self.stopped.as_deref().map(|s| match s { "cap" => Stopped::Cap, "timeout" => Stopped::Timeout, _ => Stopped::Cancelled }),
            msgs: self.msgs, run_dir: self.run_dir.map(PathBuf::from), exit: self.exit, sd: None, qspi: None, eth: None,
        })
    }
}

/// Runs the board simulation of `req` over the project folder `dir` that is already in the file system, with `tools` (see [`run_flow`]).
pub fn run_board(dir: &str, req: &BoardReq, tools: &crate::bundle::Tools) -> BoardResult {
    let fail = |e: String| BoardResult { error: Some(e), exit: 1, ..Default::default() };
    let p = match crate::project::Project::load(Path::new(dir)) { Ok(p) => p, Err(e) => return fail(format!("cannot open the project {dir}: {e}")) };
    let pack = match &req.board {
        Some(id) => crate::board::BoardPack::builtin(id).ok_or_else(|| format!("no board `{id}`")),
        None => crate::board::BoardPack::for_part(&p.part).ok_or_else(|| format!("no board pack for the part {}", p.part)),
    };
    let pack = match pack { Ok(b) => b, Err(e) => return fail(e) };
    let mut o = crate::boardsim::RunOpts::for_project(&p);
    o.basic = true;
    if let Some(c) = req.vcd_cap { o.vcd_cap = c; }
    o.timeout = req.timeout_s.filter(|s| *s > 0).map(std::time::Duration::from_secs);
    let mut log = vec![];
    match crate::boardsim::run(&p, &pack, &req.spec(), tools, &o, None, &mut |l| log.push(l.to_string())) {
        Ok(r) => BoardResult::of_run(&r, log),
        Err(e) => BoardResult { log, ..fail(e) },
    }
}

/// The Worker's answer: every event of the run in order, and the files it removed (the changed files come in a pack beside it).
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FlowResp {
    pub ok: bool,
    pub events: Vec<Event>,
    #[serde(default)]
    pub removed: Vec<String>,
    /// the answer to a board simulation (`FlowReq::board`)
    #[serde(default)]
    pub board: Option<BoardResult>,
    /// the answer to a comparison (`FlowReq::breadboard`)
    #[serde(default)]
    pub breadboard: Option<Result<crate::breadboard::compare::Compared, String>>,
    /// the answer to a truth table (`FlowReq::truth`)
    #[serde(default)]
    pub truth: Option<Result<crate::truth::Truth, String>>,
}

const MAGIC: &[u8; 8] = b"SIMFILE1";

/// Several files as one byte string: `SIMFILE1`, a u32 count, then per file a u32 path length, the UTF-8 path, a u32 data length and the
/// data (little-endian). A path that ends with `/` is a folder (no data). The same format is read and written by `web/js/pack.js`.
pub fn pack(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut b = Vec::with_capacity(16 + files.iter().map(|(p, d)| 8 + p.len() + d.len()).sum::<usize>());
    b.extend_from_slice(MAGIC);
    b.extend_from_slice(&(files.len() as u32).to_le_bytes());
    for (p, d) in files {
        b.extend_from_slice(&(p.len() as u32).to_le_bytes());
        b.extend_from_slice(p.as_bytes());
        b.extend_from_slice(&(d.len() as u32).to_le_bytes());
        b.extend_from_slice(d);
    }
    b
}

/// Reads a [`pack`]; an empty input is an empty list.
pub fn unpack(b: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if b.is_empty() { return Ok(vec![]); }
    if b.len() < 12 || &b[..8] != MAGIC { return Err("not a SIMILERA file pack".into()); }
    let mut i = 8;
    let u32_at =|i: &mut usize| -> Result<usize, String> {
        let s = b.get(*i..*i + 4).ok_or("file pack cut short")?;
        *i += 4;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
    };
    let n = u32_at(&mut i)?;
    let mut out = Vec::with_capacity(n.min(1 << 16));
    for _ in 0..n {
        let pl = u32_at(&mut i)?;
        let p = std::str::from_utf8(b.get(i..i + pl).ok_or("file pack cut short")?).map_err(|_| "file pack: a path is not UTF-8")?.to_string();
        i += pl;
        let dl = u32_at(&mut i)?;
        let d = b.get(i..i + dl).ok_or("file pack cut short")?.to_vec();
        i += dl;
        out.push((p, d));
    }
    Ok(out)
}

fn slash(p: &Path) -> String { p.display().to_string().replace('\\', "/") }

/// Every file under `dir` (recursively, through `fsx`), by path with `/`; folders are listed with a trailing `/` and no data.
pub fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = crate::fsx::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if crate::fsx::is_dir(&p) { out.insert(format!("{}/", slash(&p)), vec![]); walk(&p, out); }
            else if let Ok(b) = crate::fsx::read(&p) { out.insert(slash(&p), b); }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, &mut out);
    out
}

/// The files of `after` that are new or differ from `before` (folders included), and the paths of `before` that are gone.
pub fn changes(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    let changed = after.iter().filter(|(p, d)| before.get(*p) != Some(*d)).map(|(p, d)| (p.clone(), d.clone())).collect();
    let removed = before.keys().filter(|p| !after.contains_key(*p)).cloned().collect();
    (changed, removed)
}

/// Writes the files of a pack (folders end with `/`), creating parent folders.
pub fn write_files(files: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    for (p, d) in files {
        if let Some(dir) = p.strip_suffix('/') { crate::fsx::create_dir_all(dir)?; continue; }
        if let Some(parent) = Path::new(p).parent() { crate::fsx::create_dir_all(parent)?; }
        crate::fsx::write(p, d)?;
    }
    Ok(())
}

/// Removes files and folders (missing ones are not an error).
pub fn remove_files(paths: &[String]) {
    for p in paths {
        if let Some(d) = p.strip_suffix('/') { let _ = crate::fsx::remove_dir_all(d); } else { let _ = crate::fsx::remove_file(p); }
    }
}

/// Runs the flow over the project folder `req.dir` that is already in the file system, with `tools` (in the browser: paths under
/// [`WEB_BUNDLE`]; on the desktop a real bundle, which the tests use). Returns every event in order; the last is `Done`.
pub fn run_flow(req: &FlowReq, tools: &crate::bundle::Tools) -> Vec<Event> {
    let dir = PathBuf::from(&req.dir);
    let level = req.verbosity.as_deref().and_then(crate::verbosity::Level::parse).unwrap_or(crate::verbosity::Level::Normal);
    let p = match crate::project::Project::load(&dir) {
        Ok(p) => p,
        Err(e) => {
            return vec![
                Event::Line { tool: "flow".into(), sev: flow::Sev::Error, text: format!("cannot open the project {}: {e}", req.dir), promote: true, loc: None },
                Event::Done { ok: false },
            ];
        }
    };
    let mut c = flow::Cfg::from_project_at(&p, tools, level);
    if let Some(tb) = &req.vwf_tb { c.vwf_tb = Some(PathBuf::from(tb)); }
    if let Some(r) = req.record { c.record = r; }
    match req.sim_timeout_s { Some(0) => c.sim_limits.timeout = None, Some(n) => c.sim_limits.timeout = Some(std::time::Duration::from_secs(n)), None => {} }
    let job = flow::start(std::sync::Arc::new(|| {}), req.steps.clone(), c);
    let mut events = vec![];
    // in the browser `flow::start` has run to its end already (task::spawn runs inline); on the desktop this waits for the thread
    while let Ok(e) = job.rx.recv() {
        let done = matches!(e, Event::Done { .. });
        events.push(e);
        if done { break; }
    }
    events
}

/// The whole Worker side of one request: replaces the project folder with the files of `files`, runs the flow, and returns the answer
/// and the pack of created or changed files.
pub fn serve(req: &FlowReq, files: &[(String, Vec<u8>)], tools: &crate::bundle::Tools) -> (FlowResp, Vec<u8>) {
    let _ = crate::fsx::remove_dir_all(&req.dir);
    let _ = crate::fsx::create_dir_all(&req.dir);
    if let Err(e) = write_files(files) {
        let events = vec![
            Event::Line { tool: "flow".into(), sev: flow::Sev::Error, text: format!("cannot store the project files in the simulation worker: {e}"), promote: true, loc: None },
            Event::Done { ok: false },
        ];
        return (FlowResp { ok: false, events, removed: vec![], board: None, breadboard: None, truth: None }, pack(&[]));
    }
    let before = tree(Path::new(&req.dir));
    let mut breadboard = None;
    let mut truth = None;
    let (events, board) = match &req.board {
        None if req.truth.is_some() => {
            let r = crate::project::Project::load(Path::new(&req.dir)).and_then(|p| crate::truth::run(&p, req.truth.as_deref().unwrap_or(""), tools));
            let ok = r.is_ok();
            truth = Some(r);
            (vec![Event::Done { ok }], None)
        }
        None if req.breadboard => {
            let dir = Path::new(&req.dir);
            let r = crate::project::Project::load(dir).and_then(|p| match crate::breadboard::Doc::load(dir) { Some(d) => crate::breadboard::compare::compare(&d?, &p, tools), None => Err("the project has no breadboard".into()) });
            let ok = r.is_ok();
            breadboard = Some(r);
            (vec![Event::Done { ok }], None)
        }
        Some(b) => {
            let r = run_board(&req.dir, b, tools);
            (vec![Event::Done { ok: r.error.is_none() && r.exit == 0 }], Some(r))
        }
        None => (run_flow(req, tools), None),
    };
    let ok = matches!(events.last(), Some(Event::Done { ok: true }));
    let after = tree(Path::new(&req.dir));
    let (changed, removed) = changes(&before, &after);
    (FlowResp { ok, events, removed, board, breadboard, truth }, pack(&changed))
}

thread_local! {
    static WATCH: std::cell::RefCell<Option<(String, u64)>> = const { std::cell::RefCell::new(None) };
}

/// The dump-size cap of the next tool call in the browser (`flow::run_cmd_x` sets it, `webhost::run` takes it). Unused on the desktop,
/// where a watcher thread checks the file.
pub fn set_watch(w: Option<(String, u64)>) { WATCH.with(|x| *x.borrow_mut() = w); }
/// Takes the cap set by [`set_watch`].
pub fn take_watch() -> Option<(String, u64)> { WATCH.with(|x| x.borrow_mut().take()) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_round_trip() {
        let f = vec![("/home/p/a.sv".to_string(), b"module a; endmodule\n".to_vec()), ("/home/p/sub/".to_string(), vec![]), ("/home/p/\u{e4}.hex".to_string(), vec![0, 255, 7])];
        let b = pack(&f);
        assert_eq!(&b[..8], b"SIMFILE1");
        assert_eq!(unpack(&b).unwrap(), f);
        assert_eq!(unpack(&[]).unwrap(), vec![]);
        assert!(unpack(b"nonsense-bytes").is_err());
        assert!(unpack(&b[..b.len() - 1]).is_err(), "a cut pack is refused");
    }

    #[test]
    fn changes_lists_new_changed_and_removed() {
        let mut a = BTreeMap::new();
        a.insert("/p/x".to_string(), b"1".to_vec());
        a.insert("/p/y".to_string(), b"2".to_vec());
        let mut b = a.clone();
        b.insert("/p/y".to_string(), b"3".to_vec());
        b.insert("/p/z".to_string(), b"4".to_vec());
        b.remove("/p/x");
        let (c, r) = changes(&a, &b);
        assert_eq!(c, vec![("/p/y".to_string(), b"3".to_vec()), ("/p/z".to_string(), b"4".to_vec())]);
        assert_eq!(r, vec!["/p/x".to_string()]);
    }

    #[test]
    fn requests_are_json() {
        let r = FlowReq { dir: "/home/mini-cpu".into(), steps: vec![Step::Sim], ..Default::default() };
        let j = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<FlowReq>(&j).unwrap(), r);
        assert_eq!(serde_json::from_str::<FlowReq>(r#"{"dir":"/home/x","steps":["Sim"]}"#).unwrap().steps, vec![Step::Sim]);
        let t: ToolResp = serde_json::from_str(r#"{"rc":0,"out":[[1,"hello\n"],[2,"oops\n"]]}"#).unwrap();
        assert_eq!(t.out[1], (2, "oops\n".to_string()));
        assert!(!t.timed_out && !t.capped && t.error.is_none());
    }

    #[test]
    fn events_are_json() {
        let e = vec![Event::Started(Step::Sim), Event::Line { tool: "vvp".into(), sev: flow::Sev::Info, text: "TB RESULT: PASS (1 checks)".into(), promote: true, loc: Some(("tb.sv".into(), 3)) },
                     Event::Msg(crate::messages::Msg::generic(crate::messages::Sev::Info, "vvp", "x".into(), "10:00:00", None, None)), Event::Done { ok: true }];
        let j = serde_json::to_string(&e).unwrap();
        let back: Vec<Event> = serde_json::from_str(&j).unwrap();
        assert!(matches!(back[0], Event::Started(Step::Sim)));
        assert!(matches!(&back[1], Event::Line { loc: Some((f, 3)), .. } if f == "tb.sv"));
        assert!(matches!(back[3], Event::Done { ok: true }));
    }

    /// A live board request carries the control file, its period and the forced signals there and back (report 78 section 12); a tool
    /// answer stopped by the page's flag reads back as stopped, and an older answer without the field as not stopped.
    #[test]
    fn live_board_requests_and_stopped_answers_are_json() {
        use crate::boardsim::{Live, SimSpec};
        let s = SimSpec { live: Some(Live { ctl: "/home/p/build/board_live.txt".into(), poll_ns: 200_000 }), forces: vec!["count".into()], force_file: "/home/p/build/board_force.txt".into(), ..Default::default() };
        let b = BoardReq::of_spec(&s, None);
        assert_eq!(b.live.as_ref().map(|l| (l.ctl.as_str(), l.poll_ns, l.forces.len())), Some(("/home/p/build/board_live.txt", 200_000, 1)));
        let back: BoardReq = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        let s2 = back.spec();
        assert_eq!((s2.live, s2.forces, s2.force_file), (s.live.clone(), s.forces.clone(), s.force_file.clone()));
        assert!(BoardReq::of_spec(&SimSpec::default(), None).live.is_none() && serde_json::from_str::<BoardReq>(r#"{"run_ns":5}"#).unwrap().live.is_none());
        let r: ToolResp = serde_json::from_str(r#"{"rc":null,"out":[],"stopped":true}"#).unwrap();
        assert!(r.stopped && !r.capped && !r.timed_out);
        assert!(!serde_json::from_str::<ToolResp>(r#"{"rc":0,"out":[]}"#).unwrap().stopped);
    }

    #[test]
    fn the_not_in_browser_line_is_a_message() {
        let m = crate::messages::Parser::new("yosys").feed(&not_in_browser_text("yosys"), "10:00:00", None).expect("FLW-004");
        assert_eq!((m.id.as_str(), m.key.as_str()), ("FLW-004", "tool-not-in-browser"));
    }

    /// A board request carries the stimulus of `SimSpec` there and back; a result becomes a `BoardRun` on the page's map (author 2026-12-23).
    #[test]
    fn board_requests_and_results_are_json() {
        use crate::boardsim::{Change, SimSpec};
        let mut s = SimSpec { run_ns: 2_000_000, overrides: vec![("SCAN_BITS".into(), "10".into())], ..Default::default() };
        s.initial.insert("sw[3]".into(), true);
        s.timeline.changes = vec![Change { t_ns: 200_000, bit: "btnc".into(), value: true }, Change { t_ns: 250_000, bit: "btnc".into(), value: false }];
        let b = BoardReq::of_spec(&s, Some("nexys_a7_100"));
        let r = FlowReq { dir: "/home/p".into(), board: Some(b.clone()), ..Default::default() };
        let back: FlowReq = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back.board.as_ref(), Some(&b));
        let s2 = back.board.unwrap().spec();
        assert_eq!((s2.run_ns, s2.overrides.clone(), s2.initial.clone(), s2.timeline.changes.clone()), (s.run_ns, s.overrides.clone(), s.initial.clone(), s.timeline.changes.clone()));
        assert!(serde_json::from_str::<FlowReq>(r#"{"dir":"/home/x","steps":["Sim"]}"#).unwrap().board.is_none(), "a flow request has no board run");
        let res = BoardResult { vcd: "/home/p/build/board.vcd".into(), stopped: Some("cap".into()), exit: 1, ..Default::default() };
        let res: BoardResult = serde_json::from_str(&serde_json::to_string(&res).unwrap()).unwrap();
        let run = res.into_run(Default::default()).unwrap();
        assert_eq!((run.vcd, run.stopped, run.exit), (PathBuf::from("/home/p/build/board.vcd"), Some(crate::boardsim::Stopped::Cap), 1));
        assert_eq!(BoardResult { error: Some("no board".into()), ..Default::default() }.into_run(Default::default()).unwrap_err(), "no board");
    }

    /// The Worker's whole board path on the desktop (`serve` with a board request, the bundle's Icarus; skipped without SIMILERA_BUNDLE): the
    /// web-board fixture with two switches and three presses ends with the LEDs at the switches XOR the counter, and the VCD comes back.
    #[test]
    fn serve_runs_a_board_simulation() {
        let Ok(bd) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let tools = crate::bundle::Tools::from_bundle(Path::new(&bd));
        if !crate::fsx::is_file(&tools.iverilog) { println!("skipped: no iverilog in {bd}"); return; }
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/web-board");
        let work = crate::plat::temp_dir().join(format!("similera-webproto-board-{}", std::process::id()));
        let files: Vec<(String, Vec<u8>)> = tree(&src).into_iter().map(|(p, d)| (p.replacen(&slash(&src), &slash(&work), 1), d)).collect();
        let req = BoardReq { run_ns: 2_000_000, overrides: vec![("SCAN_BITS".into(), "10".into())],
            changes: vec![(0, "sw[3]".into(), true), (100_000, "sw[12]".into(), true), (200_000, "btnc".into(), true), (250_000, "btnc".into(), false),
                          (400_000, "btnc".into(), true), (450_000, "btnc".into(), false), (600_000, "btnu".into(), true), (650_000, "btnu".into(), false)], ..Default::default() };
        let (resp, pk) = serve(&FlowReq { dir: slash(&work), board: Some(req), ..Default::default() }, &files, &tools);
        let b = resp.board.expect("a board result");
        assert!(resp.ok && b.error.is_none() && b.exit == 0, "{:?}\n{:?}", b.error, b.log);
        assert!(b.end_values.contains(&("led".to_string(), "1000000011010".to_string())), "{:?}", b.end_values);
        assert!(unpack(&pk).unwrap().iter().any(|(p, _)| p.ends_with("/build/board.vcd")), "the VCD comes back");
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// The Worker side of the comparison of a breadboard with the Verilog, and its answer as JSON.
    #[test]
    fn a_breadboard_is_compared() {
        let Ok(bd) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let tools = crate::bundle::Tools::from_bundle(Path::new(&bd));
        if !crate::fsx::is_file(&tools.iverilog) { println!("skipped: no iverilog in {bd}"); return; }
        let work = crate::plat::temp_dir().join(format!("similera-webproto-bb-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&work);
        let mut s = crate::newproject::NewSpec::new(work.clone(), "adder");
        s.starter = crate::newproject::Starter::Example("fulladder".into());
        crate::newproject::create(&s).unwrap();
        let files: Vec<(String, Vec<u8>)> = tree(&work).into_iter().collect();
        let req = FlowReq { dir: slash(&work), breadboard: true, ..Default::default() };
        let (resp, _) = serve(&req, &files, &tools);
        assert!(resp.ok, "{:?}", resp.breadboard);
        let resp: FlowResp = serde_json::from_str(&serde_json::to_string(&resp).unwrap()).unwrap();
        let c = resp.breadboard.unwrap().unwrap();
        assert_eq!((c.table.rows.len(), c.wrong()), (8, vec![]));
        // the truth table of the same module, as JSON and back
        let (resp, _) = serve(&FlowReq { dir: slash(&work), truth: Some(c.module.clone()), ..Default::default() }, &files, &tools);
        let resp: FlowResp = serde_json::from_str(&serde_json::to_string(&resp).unwrap()).unwrap();
        assert_eq!(resp.truth.unwrap().unwrap().rows.len(), 8);
        let (resp, _) = serve(&req, &files.iter().filter(|f| !f.0.ends_with("breadboard.json")).cloned().collect::<Vec<_>>(), &tools);
        assert!(!resp.ok && resp.breadboard.unwrap().unwrap_err().contains("no breadboard"));
        let _ = crate::fsx::remove_dir_all(&work);
    }

    #[test]
    fn watch_is_taken_once() {
        set_watch(Some(("/p/build/sim.vcd".into(), 10)));
        assert_eq!(take_watch(), Some(("/p/build/sim.vcd".into(), 10)));
        assert_eq!(take_watch(), None);
    }
}

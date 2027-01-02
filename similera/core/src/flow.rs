// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Flow runner: runs the bundle's tools as separate programs on a background thread, streams tagged lines and parsed messages back, and
// (when `Cfg::record` is set) writes the run folder runs/<id>/ (spec 9.8): raw per-step logs, command records, inputs, step scripts.
// Commands are the ones measured in docs/research/measurements/bundle (clean-run.ps1). Program Device is not run from here.
// The core has no GUI types: the caller passes a `Notify` callback (the GUI passes `request_repaint`, the CLI a no-op).
use crate::bundle::Tools;
use crate::exec;
use crate::fsx::PathExt as _;
use crate::messages::{self, find_loc, Msg, Parser};
use crate::pack::{DefaultResolver, PackError, PackResolver, ResolvedFlow, ToolCall};
use crate::project::{Kind, Project};
use crate::runlog::{self, Run};
use crate::simcheck;
use crate::timeutil;
use crate::verbosity::{self, Level};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use web_time::Instant;

pub type Notify = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Step { Sim, Vwf, Synth, Impl, Bit }

impl Step {
    pub fn title(self) -> &'static str {
        match self { Step::Sim => "Run Simulation", Step::Vwf => "Waveform Simulation", Step::Synth => "Run Synthesis", Step::Impl => "Run Implementation", Step::Bit => "Generate Bitstream" }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Sev { Error, Warning, Info }

impl From<Sev> for messages::Sev {
    fn from(s: Sev) -> messages::Sev { match s { Sev::Error => messages::Sev::Error, Sev::Warning => messages::Sev::Warning, Sev::Info => messages::Sev::Info } }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Util { pub kind: String, pub used: u32, pub total: u32 }
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Timing { pub clock: String, pub mhz: f32, pub target: f32, pub pass: bool }
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Report { pub util: Vec<Util>, pub timing: Vec<Timing>, pub bit_bytes: Option<u64> }

/// SIMILERA Web: serialised as JSON between the Worker that runs the flow and the page (webflow.rs, webclient.rs).
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Event {
    Line { tool: String, sev: Sev, text: String, promote: bool, loc: Option<(String, usize)> },
    /// A message parsed from a tool line (spec 4.2); `log_ref` points at the Build Log line.
    Msg(Msg),
    Started(Step),
    Finished { step: Step, ok: bool, secs: f32 },
    Report(Report),
    Cells(Vec<(String, u32)>),
    Done { ok: bool },
}

pub struct Job {
    pub rx: std::sync::mpsc::Receiver<Event>,
    pub cancel: Arc<AtomicBool>,
    pub total: usize,
}

#[derive(Clone)]
pub struct Cfg {
    pub dir: PathBuf,
    pub build: PathBuf,
    pub top: String,
    pub part: String,
    pub designs: Vec<PathBuf>,
    pub sims: Vec<PathBuf>,
    pub sim_top: Option<String>,
    pub xdc: Option<PathBuf>,
    pub yosys: PathBuf, pub iverilog: PathBuf, pub vvp: PathBuf, pub nextpnr: PathBuf, pub fpga_as: PathBuf,
    pub chipdb: PathBuf, pub prjxray: PathBuf,
    pub freq: f32,
    pub vwf_tb: Option<PathBuf>,
    /// write the run folder `runs/<id>/` (spec 9.8)
    pub record: bool,
    /// keep the newest N run folders (spec: 20)
    pub keep_runs: usize,
    /// verbosity level of this run (GS-12); `normal` leaves every command line as it was before the setting existed
    pub verbosity: Level,
    /// everything pack-specific (chip database, tool arguments, the Yosys script), from the pack resolver (spec 5.1.5); `None` when the part has
    /// no pack, and then `pack_err` says why (PCK-016, ...) and the steps that need the pack refuse before any tool starts
    pub pack: Option<ResolvedFlow>,
    pub pack_err: Option<PackError>,
    /// time limit and dump-file cap of a simulation run (G-01; project keys `sim_timeout_s`, `sim_vcd_cap_mb`)
    pub sim_limits: simcheck::Limits,
    /// S29: a clock with a create_clock that fails timing writes the bitstream with a warning instead of stopping (project key `timing_allow_fail`)
    pub timing_allow_fail: bool,
    /// the project asks for the quicker placement (`pnr_fast=1`, `pnr_fast()`); Artix-7 only
    pub pnr_fast: bool,
    /// B2-06 (author 2026-12-19): Run Simulation compiles with `-Wall` (project key `sim_wall=1`; off by default)
    pub sim_wall: bool,
}

impl Cfg {
    /// Settings for a loaded project and a bundle at the `normal` level, with the pack resolved by the built-in resolver.
    pub fn from_project(p: &Project, t: &Tools) -> Cfg { Cfg::from_project_at(p, t, Level::Normal) }

    /// As `from_project`, at a verbosity level. The pack comes from `BuiltinArtix7Resolver` (release 1 ships one device pack).
    pub fn from_project_at(p: &Project, t: &Tools, level: Level) -> Cfg {
        Cfg::with_resolver(p, t, level, &DefaultResolver::new(t))
    }

    /// As `from_project_at` with another resolver (the disk resolver of GS-13, a test double).
    pub fn with_resolver(p: &Project, t: &Tools, level: Level, r: &dyn PackResolver) -> Cfg {
        let mut c = Cfg::base(p, t);
        c.verbosity = level;
        match r.resolve_at(p, level) {
            Ok(rf) => { c.chipdb = rf.chipdb.clone(); c.freq = rf.freq_mhz; c.pack = Some(rf); }
            Err(e) => c.pack_err = Some(e),
        }
        c
    }

    /// The part of the settings that does not depend on the pack (also what the pack resolver builds its placeholder values from).
    pub fn base(p: &Project, t: &Tools) -> Cfg {
        let ok_ext = |d: &&crate::project::Doc| d.path.extension().map_or(false, |e| e.eq_ignore_ascii_case("v") || e.eq_ignore_ascii_case("sv"));
        let designs: Vec<PathBuf> = p.docs.iter().filter(|d| d.kind == Kind::Design).filter(ok_ext).map(|d| d.path.clone()).collect();
        let sim_docs: Vec<&crate::project::Doc> = p.docs.iter().filter(|d| d.kind == Kind::Sim).filter(ok_ext).collect();
        let sims: Vec<PathBuf> = sim_docs.iter().map(|d| d.path.clone()).collect();
        let sim_top = p.get("sim_top").filter(|s| !s.is_empty()).map(|s| s.to_string())
            .or_else(|| sim_docs.first().and_then(|d| { let m = crate::project::module_names(&d.text); m.iter().find(|x| x.starts_with("tb")).or(m.first()).cloned() }))
            // S24: no simulation file: a testbench written in a design file, found by its content (no ports, initial or $finish, not instantiated)
            .or_else(|| { let d: Vec<&crate::project::Doc> = p.docs.iter().filter(|d| d.kind == Kind::Design).filter(ok_ext).collect(); crate::project::testbench_modules(&d).into_iter().next() });
        let xdc_doc = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == Kind::Constraint));
        let freq = pin_file_mhz(p).unwrap_or(100.0);
        // `xc7a100tcsg324-1` -> `xc7a100t`, `xc7a50tcsg324-1` -> `xc7a50t` (the name of the chip database; the first 8 characters were only right for the 100T)
        let dev: String = { let end = p.part.char_indices().skip(4).find(|(_, c)| *c == 't').map_or(p.part.len().min(8), |(i, _)| i + 1); p.part[..end].to_string() };
        // the tools cannot open a path with a non-ASCII letter (src/ascii_path.rs): they reach such a project through an ASCII directory junction
        let alias = crate::ascii_path::alias_for(&p.dir);
        let rebase = |x: &Path| -> PathBuf { match &alias { Some(a) => x.strip_prefix(&p.dir).map(|r| a.join(r)).unwrap_or_else(|_| x.to_path_buf()), None => x.to_path_buf() } };
        let (designs, sims): (Vec<PathBuf>, Vec<PathBuf>) = (designs.iter().map(|x| rebase(x)).collect(), sims.iter().map(|x| rebase(x)).collect());
        let dir = alias.clone().unwrap_or_else(|| p.dir.clone());
        Cfg {
            dir: dir.clone(), build: dir.join("build"), top: p.top.clone(), part: p.part.clone(), designs, sims, sim_top, xdc: xdc_doc.map(|d| rebase(&d.path)),
            yosys: t.yosys.clone(), iverilog: t.iverilog.clone(), vvp: t.vvp.clone(), nextpnr: t.nextpnr.clone(), fpga_as: t.fpga_as.clone(),
            chipdb: t.chipdb(&dev), prjxray: t.prjxray.clone(), freq, vwf_tb: None, record: true, keep_runs: crate::rundiff::keep_setting(p),
            verbosity: Level::Normal, pack: None, pack_err: None, sim_limits: simcheck::Limits::from_project(p, simcheck::DEFAULT_SIM_TIMEOUT_S),
            timing_allow_fail: crate::timingcons::allow_fail(p),
            pnr_fast: pnr_fast(p),
            sim_wall: sim_wall(p),
        }
    }
}

/// The clock the project's constraints file names (the first `-period`, in MHz).
pub fn pin_file_mhz(p: &Project) -> Option<f32> {
    let d = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == Kind::Constraint))?;
    let n: String = d.text.split("-period").nth(1)?.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    n.parse::<f32>().ok().filter(|x| *x > 0.0).map(|x| 1000.0 / x)
}

impl Cfg {
    /// The program of a pack's step: the one the pack names, else the path the program settings give for the tool.
    pub fn program(&self, t: &ToolCall) -> PathBuf {
        if let Some(p) = &t.program { return p.clone(); }
        match t.tool_id.as_str() { "yosys" => self.yosys.clone(), "nextpnr-himbaechel" => self.nextpnr.clone(), "fpga-as" => self.fpga_as.clone(), other => PathBuf::from(other) }
    }

    /// The file Generate Bitstream writes: the pack names it.
    pub fn bit_file(&self) -> PathBuf { self.pack.as_ref().map_or_else(|| self.build.join(format!("{}.bit", self.top)), |p| p.bit.clone()) }
}

/// The messages of a `.cst` pin file against the project's board and the ports of the synthesised design. Without a board for the part only the lines
/// of the file are checked.
fn cst_messages(c: &Cfg, file: &Path) -> Vec<Msg> {
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let text = match crate::fsx::read_to_string(file) { Ok(t) => t, Err(e) => return vec![Msg { id: "PIN-007".into(), key: "pin-file-line".into(), sev: messages::Sev::Error, tool: "pins".into(), text: format!("cannot read {name}: {e}"), t: timeutil::now().hms(), loc: None, col: None, log_ref: None }] };
    let board = crate::project::Project::load(&c.dir).ok().and_then(|p| p.get("board").filter(|b| !b.is_empty()).and_then(|b| crate::pack::installed(|r| r.board_pack(b)).flatten().or_else(|| crate::board::BoardPack::builtin(b))))
        .or_else(|| crate::board::BoardPack::for_part(&c.part));
    let bits = crate::fsx::read_to_string(c.build.join(format!("{}.json", c.top))).ok().and_then(|j| crate::board::netlist_bits(&j, &c.top));
    let mut v = match (board, bits) { (Some(b), Some(bits)) => crate::cst::check(&text, &name, bits, &b), _ => crate::cst::lines(&text, &name) };
    for m in v.iter_mut() { m.t = timeutil::now().hms(); }
    v
}

/// The name a tool has in the build log and the run records.
fn log_name(tool_id: &str) -> &str { if tool_id.starts_with("nextpnr-") { "nextpnr" } else { tool_id } }

fn is_sv(p: &Path) -> bool { p.extension().map_or(false, |e| e.eq_ignore_ascii_case("sv")) }
fn fwd(p: &Path) -> String { p.display().to_string().replace('\\', "/") }

/// Path for a Yosys script line: forward slashes; quoted only if it contains a space (bare paths are what was measured to work).
fn qp(p: &Path) -> String { let f = fwd(p); if f.contains(' ') { format!("\"{f}\"") } else { f } }

/// The Yosys script of the synthesis step: filled in from the pack's template (the same text `legacy_synth_script` builds in code; the tests
/// `golden_command_lines_equal_pack_derived` and `legacy_script_equals_the_pack_script` keep the two equal).
pub fn synth_script(c: &Cfg) -> String {
    match &c.pack { Some(rf) => rf.synth_script.clone(), None => legacy_synth_script(c) }
}

/// The script as flow.rs wrote it before the pack resolver (Artix-7 only); kept as the reference the pack's template is tested against.
pub fn legacy_synth_script(c: &Cfg) -> String {
    let mut s = String::new();
    if c.designs.iter().any(|p| is_sv(p)) {
        s.push_str(&format!("read_slang --top {}", c.top));
        for p in &c.designs { s.push_str(&format!(" {}", qp(p))); }
        s.push('\n');
    } else {
        for p in &c.designs { s.push_str(&format!("read_verilog {}\n", qp(p))); }
    }
    // S31: synth_xilinx's `prepare` runs CHECK before TRIBUF, which reports every internal tri-state bus as "multiple conflicting drivers";
    // proc, flatten and tribuf -logic run first here, so that CHECK sees the bus after it became logic (the netlist is the same)
    s.push_str(&format!("synth_xilinx -flatten -top {} -run :prepare\nproc\nflatten\ntribuf -logic\nsynth_xilinx -flatten -top {} -run prepare:map_luts\n", c.top, c.top));
    s.push_str("opt_expr -mux_undef -noclkinv\nabc -luts 2:2,3,6:5,10,20\nclean\nxilinx_srl -fixed -minlen 3\ntechmap -map +/xilinx/lut_map.v -map +/xilinx/cells_map.v -D LUT_WIDTH=6\nxilinx_dffopt\nopt_lut_ins -tech xilinx\nsynth_xilinx -run finalize:\n");
    s.push_str(&format!("tee -q -o {} stat\n", qp(&c.build.join("stat.txt"))));
    s.push_str(&format!("write_json {}\n", qp(&c.build.join(format!("{}.json", c.top)))));
    s
}

/// `file.sv:1:      : 'y' is declared here as a wire.`: after `file:line:` only spaces and a colon.
fn icarus_note(l: &str) -> bool {
    let Some((f, n)) = find_loc(l) else { return false };
    let pat = format!("{f}:{n}:");
    l.find(&pat).map_or(false, |i| l[i + pat.len()..].trim_start().starts_with(':'))
}

pub fn classify(tool: &str, line: &str) -> (Sev, bool) {
    let l = line.trim_start();
    // Icarus Verilog reports syntax and elaboration errors as "file.sv:12: message" without the word "error" in front
    // a note that follows an Icarus error points at a second place ("file:line:      : 'y' is declared here as a wire."): context, not another error
    if tool == "iverilog" && icarus_note(l) { return (Sev::Info, true); }
    if tool == "iverilog" && find_loc(l).is_some() && !l.contains("warning") { return (Sev::Error, true); }
    // vvp reports a run-time problem as "file:line: Error: ..." (capital E)
    if tool == "vvp" && l.contains(": Error:") { return (Sev::Error, true); }
    // N-09: naming the words of a memory for the Memory tab makes vvp say "VCD warning: array word tb.dut.u_ram.mem[3] will conflict with an escaped
    // identifier." once per word; the words are read under that escaped name (memview::in_vcd), so it is not a problem of the design: not shown
    if tool == "vvp" && l.starts_with("VCD warning: array word") && l.contains("will conflict with an escaped identifier") { return (Sev::Info, false); }
    if l.starts_with("ERROR") || l.starts_with("Error") || l.contains("FATAL") || l.contains(": error") || l.contains("error:") { (Sev::Error, true) }
    // S30: Yosys's front end writes `file.v:9: Warning: ...` (capital W after the location)
    else if l.starts_with("Warning") || l.starts_with("WARNING") || l.contains(": warning") || l.contains("warning:") || messages::yosys_source_warning(l) { (Sev::Warning, true) }
    else if l.contains("Max frequency") || l.contains("TB RESULT") || l.starts_with("Number of cells") || l.contains("Program finished") { (Sev::Info, true) }
    else { (Sev::Info, false) }
}

fn say(tx: &Sender<Event>, tool: &str, sev: Sev, text: String, promote: bool) {
    let loc = find_loc(&text);
    if let Some(m) = Parser::new(tool).feed(&text, &timeutil::now().hms(), None) { let _ = tx.send(Event::Msg(m)); }
    let _ = tx.send(Event::Line { tool: tool.into(), sev, text, promote, loc });
}

/// Models of the 7-series primitives (MMCM, PLL, clock and I/O buffers) the sources use and do not define, written to
/// `build/similera_prims.v` for Icarus (see `xprims`); None when no model is needed or the file cannot be written.
/// Err: the XADC's SIM_MONITOR_FILE cannot be used (said as an error; the step stops).
fn prim_models(c: &Cfg, tx: &Sender<Event>, with_sims: bool) -> Result<Option<std::path::PathBuf>, ()> {
    use crate::xprims::{XadcCfg, XadcSrc};
    let texts: Vec<String> = c.designs.iter().chain(c.sims.iter().filter(|_| with_sims)).filter_map(|p| crate::fsx::read_to_string(p).ok()).collect();
    let srcs: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
    let prims = crate::xprims::needed(&srcs);
    if prims.is_empty() { return Ok(None); }
    let f = c.build.join("similera_prims.v");
    if crate::fsx::create_dir_all(&c.build).is_err() { return Ok(None); }
    // report 66 section 3.4: the XADC reads its SIM_MONITOR_FILE, converted here (errors stop the run before Icarus)
    // report 67 section 3.7: STARTUPE2 writes no CCLK in plain runs (no root); CFGMCLK is made when the sources connect it
    let mut x = XadcCfg { src: XadcSrc::Defaults, log: fwd(&c.build.join(crate::xprims::XADC_LOG_SIM)),
                          startup: crate::xprims::StartupCfg { mclk: crate::xprims::cfgmclk_used(&srcs), ..Default::default() } };
    let _ = crate::fsx::remove_file(c.build.join(crate::xprims::XADC_LOG_SIM));
    if prims.contains(&"XADC") {
        let files = crate::xprims::monitor_files(&srcs);
        if files.len() > 1 { say(tx, "flow", Sev::Warning, format!("more than one SIM_MONITOR_FILE: the first ({}) is used", files[0]), false); }
        if let Some(name) = files.first() {
            let path = c.dir.join(name);
            let text = match crate::fsx::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => { say(tx, "flow", Sev::Error, format!("SIM_MONITOR_FILE {}: cannot read it ({e})", path.display()), true); return Err(()); }
            };
            match crate::xprims::convert_monitor(&text) {
                Ok((conv, warns)) => {
                    for w in warns { say(tx, "flow", Sev::Warning, format!("SIM_MONITOR_FILE {name}: {w}"), false); }
                    let mon = c.build.join(crate::xprims::XADC_MON);
                    if crate::fsx::write(&mon, conv).is_err() { return Ok(None); }
                    say(tx, "flow", Sev::Info, crate::xprims::MONITOR_UNITS_NOTE.to_string(), false);
                    x.src = XadcSrc::Monitor(fwd(&mon));
                }
                Err(e) => { say(tx, "flow", Sev::Error, format!("SIM_MONITOR_FILE {}: {e}", path.display()), true); return Err(()); }
            }
        }
    }
    if crate::fsx::write(&f, crate::xprims::models_cfg(&prims, &x)).is_err() { return Ok(None); }
    say(tx, "flow", Sev::Info, format!("simulation models added for {} (SIMILERA's behavioural models, not the silicon; their notes are the SIMILERA lines of the simulator output)", prims.join(", ")), false);
    Ok(Some(f))
}

/// Report 66 section 3.1: the bundled place-and-route (openXC7 nextpnr e3000d0, rc.4 bundle) places the XADC, but stops when one of its
/// analog inputs is driven by a pin ("... is not supported (dedicated analog routing)"); this line says what that means.
pub const XADC_ANALOG_TEXT: &str = "The XADC's analog inputs (VP/VN, VAUXP/VAUXN) can only be tied to 0 with the open place-and-route: it cannot route them from the pins yet. The temperature and supply sensors work with the inputs tied off. See report 66.";

/// A step whose program ended without an error must have written its file.
fn wrote(tx: &Sender<Event>, t: &ToolCall, f: &Path) -> bool {
    let ok = f.fs_is_file();
    if !ok { say(tx, "flow", Sev::Error, format!("{} ended without an error but did not write {}", t.tool_id, f.display()), true); }
    ok
}

/// The part has no usable pack: the step is refused before any tool starts, with the pack's own message (PCK-016, PCK-015, PCK-004, ...).
fn say_pack_missing(tx: &Sender<Event>, c: &Cfg) {
    let e = c.pack_err.clone().unwrap_or_else(|| PackError::new("PCK-016", "part", format!("no installed pack lists the part {}", c.part)));
    let _ = tx.send(Event::Msg(e.to_msg(&timeutil::now().hms())));
    let _ = tx.send(Event::Line { tool: "flow".into(), sev: Sev::Error, text: e.to_string(), promote: true, loc: None });
}

pub use crate::exec::RunInfo;

struct Cx<'a> { tx: &'a Sender<Event>, cancel: &'a AtomicBool, notify: &'a Notify, run: &'a mut Option<Run> }

/// Runs one step through the shared runner (`exec::run`): the flow only adds its event stream (tagged lines, classification, parsed messages).
fn run_cmd(cx: &mut Cx, tool: &str, exe: &Path, args: &[String], cwd: &Path, stdin: Option<&Path>, stdout_file: Option<&Path>) -> RunInfo {
    run_cmd_x(cx, tool, exe, args, cwd, stdin, stdout_file, None).info
}

/// What a simulation run (`run_cmd_x` with limits) returns besides the usual result: the program's own stop (time or dump size) and the output lines.
struct SimOut { info: RunInfo, stopped: Option<simcheck::Stopped>, lines: Vec<String>, rc: Option<i32> }

/// `run_cmd` with, for a simulation run, a time limit, a cap on the dump file `vcd` and the output lines kept (G-01, G-02). The limits stop the
/// program through its own cancel flag, so a user's Cancel and a limit are told apart.
#[allow(clippy::too_many_arguments)]
fn run_cmd_x(cx: &mut Cx, tool: &str, exe: &Path, args: &[String], cwd: &Path, stdin: Option<&Path>, stdout_file: Option<&Path>, sim: Option<(simcheck::Limits, &Path)>) -> SimOut {
    let name = exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tx = cx.tx;
    say(tx, "flow", Sev::Info, format!("{} {}", name, args.join(" ")), false);
    let kept: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(vec![]));
    // also kept for a program the message table does not know: its last line is the only reason it gives when it fails
    let (txc, notify, tool_s, keep) = (tx.clone(), cx.notify.clone(), tool.to_string(), sim.is_some() || !messages::knows_tool(tool));
    let kept_c = kept.clone();
    let make = move |_stderr: bool| -> exec::LineSink {
        let (tx, notify, tool, kept) = (txc.clone(), notify.clone(), tool_s.clone(), kept_c.clone());
        let mut parser = Parser::new(&tool);
        Box::new(move |text: &str, n: Option<(u32, u32)>| {
            let (sev, promote) = classify(&tool, text);
            let loc = find_loc(text);
            if keep { if let Ok(mut k) = kept.lock() { k.push(text.to_string()); } }
            if let Some(m) = parser.feed(text, &timeutil::now().hms(), n) { let _ = tx.send(Event::Msg(m)); }
            let _ = tx.send(Event::Line { tool: tool.clone(), sev, text: text.to_string(), promote, loc });
            notify();
        })
    };
    // the user's Cancel and the dump-size watcher both stop the program through `local`; `timeout` is exec's own
    let local = AtomicBool::new(false);
    let done = AtomicBool::new(false);
    let capped = AtomicBool::new(false);
    let user = cx.cancel;
    let len = |f: &Path| crate::fsx::metadata(f).map_or(0, |m| m.len());
    let r = std::thread::scope(|sc| {
        // SIMILERA Web: no threads in a browser; there the host stops the program at the cap (webproto::set_watch) and the size is checked after
        if crate::task::THREADS { sc.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                if user.load(Ordering::Relaxed) { local.store(true, Ordering::Relaxed); }
                if let Some((l, f)) = sim { if len(f) > l.vcd_cap { capped.store(true, Ordering::Relaxed); local.store(true, Ordering::Relaxed); } }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }); } else if let Some((l, f)) = sim { crate::webproto::set_watch(Some((fwd(f), l.vcd_cap))); }
        let x = exec::Exec { tool, exe, args, cwd, stdin, stdout_file, timeout: sim.and_then(|(l, _)| l.timeout), cancel: Some(&local), low_priority: false, env: &[] };
        let r = exec::run(&mut *cx.run, &x, &make);
        if !crate::task::THREADS { if let Some((l, f)) = sim { if len(f) > l.vcd_cap { capped.store(true, Ordering::Relaxed); } } }
        done.store(true, Ordering::Relaxed);
        r
    });
    let stopped = match sim {
        Some((l, _)) if capped.load(Ordering::Relaxed) => Some(simcheck::Stopped::Size(l.vcd_cap)),
        Some((l, _)) if r.timed_out => Some(simcheck::Stopped::Time(l.timeout.map_or(0, |d| d.as_secs()))),
        _ => None,
    };
    // a program only a pack names is not in the message table: that it is missing or cannot start is said by the flow
    if let Some(e) = &r.error { say(tx, if messages::knows_tool(tool) { tool } else { "flow" }, Sev::Error, e.clone(), true); }
    else if let Some(s) = stopped { let _ = tx.send(Event::Msg(simcheck::stopped_msg(s, &timeutil::now().hms()))); say(tx, "flow", Sev::Warning, format!("{name} stopped by the simulation limit"), true); }
    else if r.cancelled || user.load(Ordering::Relaxed) { say(tx, "flow", Sev::Warning, format!("{name} stopped"), true); }
    else if r.started && !r.info.ok && r.info.rc.is_some() { 
        let last = kept.lock().ok().filter(|_| !messages::knows_tool(tool)).and_then(|k| k.iter().rev().find(|l| !l.trim().is_empty()).map(|l| format!(": {}", l.trim()))).unwrap_or_default();
        say(tx, if messages::knows_tool(tool) { tool } else { "flow" }, Sev::Error, format!("{name} exited with code {}{last}", r.info.rc.unwrap()), true);
    }
    let lines = kept.lock().map(|k| k.clone()).unwrap_or_default();
    SimOut { info: r.info, stopped, lines, rc: r.info.rc }
}

/// The simulator run of a testbench (Run Simulation): limits, the pass/fail summary (ICV-004), and a `$fatal` counted as a finished run so the
/// waveform up to that time is still shown (vvp exits with code 1 after `$fatal`).
fn run_vvp(cx: &mut Cx, c: &Cfg, args: &[String], vcd: &Path, summary: bool) -> bool {
    let so = run_cmd_x(cx, "vvp", &c.vvp, args, &c.dir, None, None, Some((c.sim_limits, vcd)));
    if so.stopped.is_some() || cx.cancel.load(Ordering::Relaxed) { return false; }
    let s = simcheck::summarize(&so.lines);
    if summary { let _ = cx.tx.send(Event::Msg(simcheck::summary_msg(&s, &timeutil::now().hms()))); }
    so.info.ok || (so.rc == Some(1) && s.fatal.is_some())
}


/// S24: Run Simulation found no testbench: neither a simulation source nor a testbench in a design file (by content, `project::testbench_modules`).
pub const NO_TESTBENCH: &str = "No simulation source: no testbench was found. Add one with Language Templates > Testbench (a file named tb_<module>.sv), or write a module with no ports that instantiates your design and ends with $finish.";

/// (file name, text) of each readable file.
fn named_texts<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> Vec<(String, String)> {
    paths.filter_map(|p| crate::fsx::read_to_string(p).ok().map(|t| (p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), t))).collect()
}

/// A5: the project key and the option of "Faster place and route (experimental)" (nextpnr calls the option a prototype). Measured on the two big
/// samples: 211 -> 117 s and 337 -> 98 s, with a clock 4 % and 12 % slower (docs/research/measurements/pnr-options). Off by default.
pub const PNR_FAST_KEY: &str = "pnr_fast";
pub const PNR_FAST_ARG: &str = "--placer-heap-congestion-spread";
pub fn pnr_fast(p: &Project) -> bool { p.get(PNR_FAST_KEY).map_or(false, |v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")) }
/// The option is offered for chips whose pin file is an XDC (Artix-7): on the Tang Nano 9K a full build takes seconds.
pub fn pnr_fast_offered(part: &str) -> bool { crate::pack::pin_file(part, None) == crate::pack::XDC }
/// The project key `sim_wall`: `1`, `true`, `yes` or `on` turn `-Wall` on for Run Simulation (B2-06).
pub fn sim_wall(p: &Project) -> bool { p.get("sim_wall").map_or(false, |v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")) }

/// The `timescale line of SIMILERA's helper modules: the common `1ns/1ps` when any project file sets a timescale, else none (with -Wall, Icarus
/// warns when some modules have a timescale and others do not).
pub fn helper_timescale(texts: &[String]) -> &'static str {
    if texts.iter().any(|t| crate::simnet::strip_comments(t).contains("`timescale")) { "`timescale 1ns/1ps\n" } else { "" }
}

fn send_all(tx: &Sender<Event>, msgs: Vec<Msg>) { for m in msgs { let _ = tx.send(Event::Msg(m)); } }

/// The tail of the simulation compile command after `-o <vvp>`: first `-s <module>` for each of SIMILERA's helper top modules, then the
/// helper files, then the project's files. S1 (book dual run 2026-12-18): Icarus on Windows reads an option after a file name as a file, so
/// no option may follow a file. Packages are moved first (S4, `crate::project::compile_order`).
pub fn sim_files_args(extra_tops: &[&str], extra_files: Vec<String>, files: impl Iterator<Item = String>) -> Vec<String> {
    let mut a: Vec<String> = vec![];
    for t in extra_tops { a.push("-s".into()); a.push((*t).to_string()); }
    a.extend(extra_files);
    a.extend(crate::project::compile_order(files.collect()));
    a
}

/// The file name of a testbench's own `$dumpfile("name")` (the first one, outside comments).
pub(crate) fn dumpfile_name(text: &str) -> Option<String> {
    let t = crate::simnet::strip_comments(text);
    let i = t.find("$dumpfile")?;
    let r = t[i + "$dumpfile".len()..].trim_start().strip_prefix('(')?.trim_start().strip_prefix('"')?;
    Some(r[..r.find('"')?].to_string())
}

pub fn parse_pnr(log: &str, freq_target: f32) -> Report {
    let mut rep = Report::default();
    // per clock: the frequency, and nextpnr's own verdict and target when the line has one ("(PASS at 100.00 MHz)"): with several create_clock
    // periods `freq_target` (the first period of the file) is not every clock's target
    let mut last: std::collections::BTreeMap<String, (f32, Option<(bool, f32)>)> = Default::default();
    let mut util: Vec<Util> = Vec::new();
    for l in log.lines() {
        let t = l.trim();
        // a clock that misses its target is reported as "ERROR: Max frequency ..." (or "Warning: ..." with --timing-allow-fail), not as Info (S29)
        let fmax_line = t.contains("Max frequency for clock") && (t.starts_with("Warning:") || t.starts_with("ERROR:"));
        if let Some(rest) = t.strip_prefix("Info:").or_else(|| if fmax_line { t.split_once(':').map(|x| x.1) } else { None }) {
            let r = rest.trim();
            if let Some(i) = r.find("Max frequency for clock") {
                let q = &r[i + "Max frequency for clock".len()..];
                if let (Some(a), Some(b)) = (q.find('\''), q.rfind('\'')) {
                    if b > a {
                        let clock = q[a + 1..b].to_string();
                        if let Some(c) = q[b..].find(':') {
                            let num: String = q[b + c + 1..].trim().chars().take_while(|ch| ch.is_ascii_digit() || *ch == '.').collect();
                            let verdict = ["(PASS at ", "(FAIL at "].iter().find_map(|k| q.find(k).map(|i| (k.starts_with("(PASS"), &q[i + k.len()..])))
                                .and_then(|(p, r)| r.chars().take_while(|ch| ch.is_ascii_digit() || *ch == '.').collect::<String>().parse::<f32>().ok().map(|t| (p, t)));
                            if let Ok(v) = num.parse::<f32>() { last.insert(clock, (v, verdict)); }
                        }
                    }
                }
            } else if let Some(c) = r.find(':') {
                let (k, v) = (r[..c].trim(), r[c + 1..].trim());
                if let Some(sl) = v.find('/') {
                    let used: String = v[..sl].trim().chars().filter(|ch| ch.is_ascii_digit()).collect();
                    let total: String = v[sl + 1..].split_whitespace().next().unwrap_or("").chars().filter(|ch| ch.is_ascii_digit()).collect();
                    if let (Ok(u), Ok(tt)) = (used.parse::<u32>(), total.parse::<u32>()) {
                        if k.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') && !k.is_empty() { util.retain(|x| x.kind != k); util.push(Util { kind: k.to_string(), used: u, total: tt }); }
                    }
                }
            }
        }
    }
    util.retain(|u| u.used > 0);
    rep.util = util;
    for (clock, (mhz, verdict)) in last {
        let (pass, target) = verdict.unwrap_or((mhz >= freq_target, freq_target));
        rep.timing.push(Timing { clock, mhz, target, pass });
    }
    rep
}

/// Cell counts from the `stat` output of Yosys ("   595   FDCE" lines below the line that ends with "cells").
pub fn parse_stat(text: &str) -> Vec<(String, u32)> {
    let mut out = vec![];
    let mut on = false;
    for l in text.lines() {
        let t = l.trim();
        if !on { if t.ends_with(" cells") && t.split_whitespace().next().map_or(false, |x| x.parse::<u32>().is_ok()) { on = true; } continue; }
        if t.is_empty() { break; }
        let mut it = t.split_whitespace();
        if let (Some(n), Some(name)) = (it.next(), it.next()) { if let Ok(n) = n.parse::<u32>() { if !name.starts_with('$') { out.push((name.to_string(), n)); } } }
    }
    out
}

/// `steps` run in order; stops at the first failure. `notify` is called after output arrives (the GUI repaints; the CLI passes a no-op).
pub fn start(notify: Notify, steps: Vec<Step>, c: Cfg) -> Job {
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let total = steps.len();
    crate::task::spawn(move || {
        let _ = crate::fsx::create_dir_all(&c.build);
        let mut all_ok = true;
        let mut rep = Report::default();
        let s = |p: &Path| p.display().to_string();
        let target = steps.last().map_or("run", |t| t.title());
        let mut run: Option<Run> = if c.record { Run::create(&c.dir, target, &c.top).ok() } else { None };
        if let Some(r) = run.as_mut() {
            r.verbosity = c.verbosity.as_str().to_string();
            r.pack = c.pack.as_ref().map(|p| (p.pack.id.clone(), p.pack.pack_json_sha256.clone()));
            r.pack_rev = c.pack.as_ref().map_or(0, |p| p.pack.revision);
            if let Some(p) = &c.pack { r.save_pack_snapshot(&p.snapshot); }
            let _ = r.write_now();
        }
        // the chip database is hashed at each run start (spec 5.1.5, no cache): a wrong file refuses the run before any tool starts
        let needs_data = steps.iter().any(|s| matches!(s, Step::Impl | Step::Bit));
        // GS-17: a build holds the data lock for its whole run, so `data remove` / an import of the same data is refused meanwhile (DAT-011)
        let _data_lock = crate::datapack::data_dir_of_prjxray(&c.prjxray).and_then(|d| crate::datapack::BuildGuard::acquire(&d, "build").ok());
        // GS-17 (DAT-005) on the path the flow is going to use (the resolved chip database: the GS-13 resolver may place it in the pack's own folder)
        let data_err = if !needs_data { None } else if c.pack.as_ref().is_some_and(|p| !p.needs_xray) { crate::datapack::chipdb_gate(&c.chipdb, &c.part).err() } else { crate::datapack::part_gate_with(&c.prjxray, &c.chipdb, &c.part).err() };
        let chipdb_err: Option<(Msg, String)> = if let Some(e) = &data_err { Some((e.to_msg(&timeutil::now().hms()), format!("[{}] {}: {}", e.id, e.key, e.text))) }
            else if needs_data { c.pack.as_ref().and_then(|p| crate::pack::verify_chipdb(p).err()).map(|e| (e.to_msg(&timeutil::now().hms()), e.to_string())) } else { None };
        let mut failed_step: Option<u32> = None;
        for step in steps {
            let _ = tx.send(Event::Started(step));
            (notify)();
            if let (Some((m, text)), Step::Impl | Step::Bit) = (&chipdb_err, step) {
                let _ = tx.send(Event::Msg(m.clone()));
                let _ = tx.send(Event::Line { tool: "flow".into(), sev: Sev::Error, text: text.clone(), promote: true, loc: None });
                let _ = tx.send(Event::Finished { step, ok: false, secs: 0.0 });
                all_ok = false;
                break;
            }
            let t0 = Instant::now();
            let mut cx = Cx { tx: &tx, cancel: &c2, notify: &notify, run: &mut run };
            let ok = match step {
                Step::Sim => 'a: {
                    let Some(top) = c.sim_top.clone() else { say(&tx, "flow", Sev::Error, NO_TESTBENCH.into(), true); break 'a false };
                    let dump = c.build.join("similera_dump.v");
                    // the files that may hold the testbench: the simulation sources, and the design files (S24: a testbench found by its content)
                    let bench_texts: Vec<String> = c.sims.iter().chain(c.designs.iter()).filter_map(|p| crate::fsx::read_to_string(p).ok()).collect();
                    // a testbench that already dumps its own VCD would clash with ours (two $dumpvars calls), so ours is added only otherwise
                    let tb_dumps = bench_texts.iter().any(|t| crate::simnet::strip_comments(t).contains("$dumpvars"));
                    // B2-06: the helper modules carry a `timescale only when the project's files do, so they add no timescale warning of their own
                    let ts = helper_timescale(&bench_texts);
                    let _ = crate::fsx::write(&dump, format!("{ts}module similera_dump;\n    initial begin $dumpfile(\"{}\"); $dumpvars(0, {top}); end\nendmodule\n", fwd(&c.build.join("sim.vcd"))));
                    let _ = crate::fsx::remove_file(c.build.join("sim.vcd"));
                    // G-03: memory files named in the sources that the simulator (run in the project folder) will not find
                    let srcs: Vec<PathBuf> = c.sims.iter().chain(c.designs.iter()).cloned().collect();
                    for m in simcheck::readmem_precheck(&c.dir, &srcs, &timeutil::now().hms()) { let _ = tx.send(Event::Msg(m)); }
                    // the dump file the size cap watches: ours, or the testbench's own `$dumpfile("...")` (relative to the project folder)
                    // S5: a testbench with $dumpvars and no $dumpfile writes Icarus's default `dump.vcd` in the project folder (measured 2026-12-16)
                    let own = bench_texts.iter().find_map(|t| dumpfile_name(t)).map(|n| c.dir.join(n));
                    let vcd = if tb_dumps { own.unwrap_or_else(|| c.dir.join("dump.vcd")) } else { c.build.join("sim.vcd") };
                    let mut a: Vec<String> = verbosity::args("iverilog", c.verbosity);
                    a.push("-g2012".into());
                    if c.sim_wall { a.push("-Wall".into()); }
                    a.extend(["-s".to_string(), top.clone(), "-o".into(), s(&c.build.join("sim.vvp"))]);
                    // S1 (book dual run 2026-12-18): SIMILERA's helper top modules and their files are collected here, so every `-s` goes before the
                    // first file name (Icarus on Windows reads an option after a file as a file name)
                    let mut extra_tops: Vec<&str> = vec![]; let mut extra_files: Vec<String> = vec![];
                    if !tb_dumps { extra_tops.push("similera_dump"); extra_files.push(s(&dump)); }
                    // N-09: the words of the design's memories in the same VCD (Memory tab), by a second top-level module; not when the testbench opens its
                    // dump after a delay (the extra $dumpvars would open a file of its own first)
                    {
                        let named = |p: &PathBuf| crate::fsx::read_to_string(p).ok().map(|t| (p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), t));
                        let designs: Vec<(String, String)> = c.designs.iter().filter_map(named).collect();
                        let docs: Vec<(String, String)> = c.designs.iter().chain(c.sims.iter()).filter_map(named).collect();
                        let mems = crate::memview::placed(&designs, &docs, &top);
                        if !mems.is_empty() {
                            let late = tb_dumps && bench_texts.iter().any(|t| t.contains("$dumpfile") && !crate::memview::dumpfile_at_time_zero(t));
                            if late {
                                say(&tx, "flow", Sev::Info, "Memory tab: the memories are not in the waveform file, because the testbench opens its dump after a delay".into(), true);
                            } else {
                                let (text, n, left) = crate::memview::dump_module(&mems, crate::memview::MAX_WORDS);
                                let mf = c.build.join("similera_memdump.v");
                                let text = if ts.is_empty() { text.replace("`timescale 1ns/1ps\n", "") } else { text };
                                if n > 0 && crate::fsx::write(&mf, text).is_ok() {
                                    extra_tops.push("similera_memdump"); extra_files.push(s(&mf));
                                    say(&tx, "flow", Sev::Info, format!("Memory tab: {n} word(s) of {} memory(ies) are written to the waveform file", mems.len() - left.len()), true);
                                }
                                for l in left { say(&tx, "flow", Sev::Info, format!("Memory tab: {l} left out (more than {} words in all)", crate::memview::MAX_WORDS), true); }
                            }
                        }
                    }
                    a.extend(sim_files_args(&extra_tops, extra_files, c.sims.iter().chain(c.designs.iter()).map(|p| s(p))));
                    match prim_models(&c, &tx, true) { Ok(Some(f)) => a.push(s(&f)), Ok(None) => {}, Err(()) => break 'a false }
                    let mut va = verbosity::args("vvp", c.verbosity); va.push(s(&c.build.join("sim.vvp")));
                    let files = named_texts(c.sims.iter().chain(c.designs.iter()));
                    // S14: a compile error caused by a SystemVerilog keyword used as a name (the .v files are compiled with -g2012 too)
                    if !run_cmd(&mut cx, "iverilog", &c.iverilog, &a, &c.dir, None, None).ok { send_all(&tx, simcheck::sv_keyword_msgs(&files, &timeutil::now().hms())); break 'a false; }
                    let ok = run_vvp(&mut cx, &c, &va, &vcd, true);
                    // S6: outputs that may read x from 0 ns because declaration initialisers make no event
                    if ok { send_all(&tx, simcheck::init_no_event_msg(&files, &timeutil::now().hms()).into_iter().collect()); }
                    ok
                }
                Step::Vwf => 'a: {
                    let Some(tb) = c.vwf_tb.clone() else { say(&tx, "flow", Sev::Error, "No waveform testbench was generated.".into(), true); break 'a false };
                    if let Some(r) = cx.run.as_ref() { r.save_input(&tb, None); }
                    let _ = crate::fsx::remove_file(c.build.join("vwf.vcd"));
                    let mut a: Vec<String> = verbosity::args("iverilog", c.verbosity);
                    a.extend(["-g2012".to_string(), "-s".into(), "vwf_tb".into(), "-o".into(), s(&c.build.join("vwf.vvp")), s(&tb)]);
                    a.extend(c.designs.iter().map(|p| s(p)));
                    match prim_models(&c, &tx, false) { Ok(Some(f)) => a.push(s(&f)), Ok(None) => {}, Err(()) => break 'a false }
                    let mut va = verbosity::args("vvp", c.verbosity); va.push(s(&c.build.join("vwf.vvp")));
                    if !run_cmd(&mut cx, "iverilog", &c.iverilog, &a, &c.dir, None, None).ok { send_all(&tx, simcheck::sv_keyword_msgs(&named_texts(c.designs.iter()), &timeutil::now().hms())); break 'a false; }
                    run_vvp(&mut cx, &c, &va, &c.build.join("vwf.vcd"), false)
                }
                Step::Synth => 'a: {
                    if c.designs.is_empty() || c.top.is_empty() { say(&tx, "flow", Sev::Error, "No design source or no top module: choose one with Set as Top.".into(), true); break 'a false; }
                    let Some(rf) = c.pack.clone() else { say_pack_missing(&tx, &c); break 'a false };
                    let _ = crate::fsx::write(c.build.join("synth.ys"), &rf.synth_script);
                    // N-07: a Xilinx primitive instantiated in a .sv file stops the SystemVerilog reader ("unknown module"): the reason and the way out at its line
                    if c.designs.iter().any(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("sv"))) {
                        for p in c.designs.iter().filter(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("sv"))) {
                            let Ok(text) = crate::fsx::read_to_string(p) else { continue };
                            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            for (line, prim) in crate::timingcons::primitives_in(&text) {
                                let (key, sev) = crate::timingcons::TIM_ROWS.iter().find(|r| r.0 == "TIM-008").map(|r| (r.1, r.2)).unwrap_or(("primitive-in-sv", messages::Sev::Error));
                                let _ = tx.send(Event::Msg(Msg { id: "TIM-008".into(), key: key.into(), sev, tool: "timing".into(), text: format!("{prim} is instantiated in the SystemVerilog file {name}: the SystemVerilog reader cannot take the FPGA maker's primitives; put it in a Verilog (.v) wrapper module and instantiate the wrapper"), t: timeutil::now().hms(), loc: Some((name.clone(), line)), col: None, log_ref: None }));
                            }
                        }
                    }
                    if let Some(r) = cx.run.as_ref() { r.save_input(&c.build.join("synth.ys"), None); }
                    let ok = run_cmd(&mut cx, log_name(&rf.synth.tool_id), &c.program(&rf.synth), &rf.synth.args, &c.dir, rf.synth.stdin.as_deref(), rf.synth.stdout.as_deref()).ok;
                    if let Ok(t) = crate::fsx::read_to_string(c.build.join("stat.txt")) { let _ = tx.send(Event::Cells(parse_stat(&t))); }
                    ok
                }
                Step::Impl => 'a: {
                    let ending = c.pack.as_ref().map_or(crate::pack::XDC, |p| p.pin_file.as_str());
                    let Some(xdc) = c.xdc.clone() else { say(&tx, "flow", Sev::Error, format!("No constraints file (.{ending}) in the project: implementation needs pin assignments."), true); break 'a false };
                    let Some(rf) = c.pack.clone() else { say_pack_missing(&tx, &c); break 'a false };
                    // the checks and the rewritten copy below read XDC: another family's pin file goes to its tool as it is
                    let is_xdc = rf.pin_file == crate::pack::XDC;
                    if let Some(r) = cx.run.as_ref() { r.save_input(&xdc, None); }
                    // the tools of the Gowin family pass over a wrong pin file in silence, or stop with words of their own (cst.rs)
                    if rf.pin_file == crate::cst::CST {
                        let msgs = cst_messages(&c, &xdc);
                        let stop = msgs.iter().any(|m| m.sev == messages::Sev::Error);
                        send_all(&tx, msgs);
                        if stop { say(&tx, "flow", Sev::Error, "Implementation was not started: the pin file has errors (see the PIN messages)".into(), true); break 'a false; }
                    }
                    // N-07: what the open flow does with each timing command of the constraints file, at its line; a command that would stop nextpnr
                    // (create_clock on get_pins, no period) stops the step here with the reason instead
                    if let Some(text) = crate::fsx::read_to_string(&xdc).ok().filter(|_| is_xdc) {
                        let ports: Vec<String> = crate::project::Project::load(&c.dir).map(|p| p.top_ports().into_iter().map(|x| x.name).collect()).unwrap_or_default();
                        let items = crate::timingcons::check(&text, &ports);
                        let file = xdc.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let msgs = crate::timingcons::messages(&items, &file, &timeutil::now().hms());
                        let stop = msgs.iter().any(|m| m.sev == messages::Sev::Error);
                        for m in msgs { let _ = tx.send(Event::Msg(m)); }
                        if stop { say(&tx, "flow", Sev::Error, "Implementation was not started: a create_clock line of the constraints file would stop the place-and-route tool (see the TIM message)".into(), true); break 'a false; }
                    }
                    // nextpnr reads a pull only as PULLTYPE (report 67 section 7.1): `PULLUP true` and the like go to it rewritten, in a copy;
                    // S15: create_clock's -add, -name and -waveform (checked above) are left out of that copy, so nextpnr does not warn about them
                    let mut args = rf.place_route.args.clone();
                    if c.pnr_fast && is_xdc {
                        args.push(PNR_FAST_ARG.into());
                        say(&tx, "flow", Sev::Info, "Faster place and route (experimental) is on in this project: the clock reached can be lower".into(), false);
                    }
                    let own_text = crate::fsx::read_to_string(&xdc).ok().filter(|_| is_xdc);
                    // `[get_ports {d[*]}]` and `[get_ports d]`: one line per port of the top module
                    let bits: Vec<String> = crate::project::Project::load(&c.dir).map(|p| crate::board::port_bits(&p.top_ports()).into_iter().map(|b| b.name).collect()).unwrap_or_default();
                    let wide = own_text.as_deref().and_then(|t| crate::board::xdc_expand_ports(t, &bits));
                    let xdc_text = wide.as_ref().map(|(t, _)| t.clone()).or(own_text);
                    let pulls = xdc_text.as_deref().and_then(crate::board::xdc_for_nextpnr);
                    let base = pulls.as_ref().map(|(t, _)| t.clone()).or_else(|| xdc_text.clone());
                    let clocks = base.as_deref().and_then(crate::timingcons::xdc_for_nextpnr);
                    if let Some(t) = clocks.as_ref().map(|(t, _)| t.clone()).or_else(|| pulls.as_ref().map(|(t, _)| t.clone())).or_else(|| wide.as_ref().map(|(t, _)| t.clone())) {
                        let name = xdc.file_name().map_or_else(|| "constraints.xdc".into(), |x| x.to_string_lossy().to_string());
                        let copy = c.build.join(format!("{}.pnr.xdc", xdc.file_stem().map_or_else(|| "constraints".into(), |x| x.to_string_lossy().to_string())));
                        let from = xdc.to_string_lossy().to_string();
                        if crate::fsx::create_dir_all(&c.build).and_then(|_| crate::fsx::write(&copy, t)).is_ok() && args.iter().any(|a| a.contains(&from)) {
                            for a in args.iter_mut() { *a = a.replace(&from, &copy.to_string_lossy()); }
                            if let Some((_, n)) = wide { say(&tx, "flow", Sev::Info, format!("{n} line(s) of {name} name several ports at once (`*` or a whole bus): they go to nextpnr as one line per port (in {})", copy.display()), false); }
                            if let Some((_, n)) = pulls { say(&tx, "flow", Sev::Warning, format!("{n} line(s) of {name} set a pull as PULLUP/PULLDOWN/KEEPER true, which nextpnr ignores: they go to it as PULLTYPE in {} (write `set_property PULLTYPE PULLUP [get_ports ...]` to avoid the copy)", copy.display()), false); }
                            if let Some((_, n)) = clocks { say(&tx, "flow", Sev::Info, format!("{n} create_clock line(s) of {name} go to nextpnr without -add, -name and -waveform, which it does not read (in {})", copy.display()), false); }
                        }
                    }
                    // Gowin: the place and route derives no clock through a PLL; SIMILERA works the clocks out from the netlist (gowinclk.rs)
                    if rf.pin_file == crate::cst::CST {
                        let sdc = c.build.join(format!("{}.sdc", c.top));
                        let _ = crate::fsx::remove_file(&sdc);
                        let clocks = crate::fsx::read_to_string(c.build.join(format!("{}.json", c.top))).ok().and_then(|j| crate::gowinclk::read(&j, rf.freq_mhz as f64)).unwrap_or_default();
                        for (cell, why) in &clocks.unknown { say(&tx, "flow", Sev::Warning, format!("PLL {cell}: {why}, so the speed of its clocks is not known: they are checked against {} MHz", rf.freq_mhz), false); }
                        if let Some(text) = clocks.sdc() {
                            if crate::fsx::write(&sdc, text).is_ok() {
                                args.extend(["--sdc".to_string(), sdc.to_string_lossy().to_string()]);
                                if let Some(r) = cx.run.as_ref() { r.save_input(&sdc, None); }
                                say(&tx, "flow", Sev::Info, format!("Clocks made in the design: {}", clocks.made.iter().map(|m| format!("{} {:.2} MHz ({})", m.net, m.mhz, m.from)).collect::<Vec<_>>().join(", ")), false);
                            }
                        }
                    }
                    // S29: nextpnr runs with --timing-allow-fail (pack.json), so a clock that misses its target no longer ends it with exit code 1
                    // ("Program finished normally." and no bitstream); what a failing clock means is decided here
                    let mut ok = run_cmd(&mut cx, log_name(&rf.place_route.tool_id), &c.program(&rf.place_route), &args, &c.dir, rf.place_route.stdin.as_deref(), rf.place_route.stdout.as_deref()).ok;
                    if let Ok(log) = crate::fsx::read_to_string(c.build.join("pnr.log")) {
                        rep = parse_pnr(&log, c.freq);
                        if !ok && log.contains("dedicated analog routing") { say(&tx, "flow", Sev::Error, XADC_ANALOG_TEXT.into(), true); }
                        // N-07: clocks that had no create_clock were timed at nextpnr's default
                        let defaults = crate::timingcons::default_clocks(&log);
                        for clk in &defaults {
                            let (key, sev) = crate::timingcons::TIM_ROWS.iter().find(|r| r.0 == "TIM-007").map(|r| (r.1, r.2)).unwrap_or(("default-clock", messages::Sev::Warning));
                            let _ = tx.send(Event::Msg(Msg { id: "TIM-007".into(), key: key.into(), sev, tool: "timing".into(), text: format!("clock {clk} has no create_clock: it was timed at the default {:.0} MHz", c.freq), t: timeutil::now().hms(), loc: None, col: None, log_ref: None }));
                        }
                        if ok {
                            let names = xdc_text.as_deref().map(|t| crate::timingcons::clock_names(&crate::timingcons::check(t, &[]))).unwrap_or_default();
                            for tm in rep.timing.iter().filter(|t| !t.pass) {
                                let (m, stop) = crate::timingcons::failed_clock_msg(&tm.clock, tm.mhz, tm.target, &defaults, &names, c.timing_allow_fail, rf.pin_file == crate::cst::CST, &timeutil::now().hms());
                                let _ = tx.send(Event::Msg(m));
                                if stop { ok = false; }
                            }
                        }
                    }
                    ok && wrote(&tx, &rf.place_route, &rf.routed)
                }
                Step::Bit => 'a: {
                    let Some(rf) = c.pack.clone() else { say_pack_missing(&tx, &c); break 'a false };
                    if let Some(r) = cx.run.as_ref() { r.save_input(&rf.routed, Some(40)); }
                    // a program that opens the file itself leaves the one of an earlier build when it fails: that must not pass for a new one
                    if rf.bitstream.stdout.is_none() { let _ = crate::fsx::remove_file(&rf.bit); }
                    let ok = run_cmd(&mut cx, log_name(&rf.bitstream.tool_id), &c.program(&rf.bitstream), &rf.bitstream.args, &c.dir, rf.bitstream.stdin.as_deref(), rf.bitstream.stdout.as_deref()).ok;
                    rep.bit_bytes = crate::fsx::metadata(&rf.bit).ok().map(|m| m.len());
                    ok && wrote(&tx, &rf.bitstream, &rf.bit)
                }
            };
            let _ = tx.send(Event::Finished { step, ok, secs: t0.elapsed().as_secs_f32() });
            if step == Step::Impl || step == Step::Bit { let _ = tx.send(Event::Report(rep.clone())); }
            (notify)();
            if !ok { all_ok = false; failed_step = run.as_ref().map(|r| r.steps.len() as u32).filter(|n| *n > 0); break; }
        }
        let cancelled = c2.load(Ordering::Relaxed);
        if let Some(r) = run.as_ref() {
            r.finish(if all_ok { "ok" } else if cancelled { "cancelled" } else { "failed" }, if all_ok { None } else { failed_step });
            if all_ok { runlog::prune(&c.dir, c.keep_runs); }
        }
        let _ = tx.send(Event::Done { ok: all_ok });
        (notify)();
    });
    Job { rx, cancel, total }
}

/// Parses a stored log of a tool into messages (re-export for the CLI and tests).
pub fn messages_of(tool: &str, text: &str) -> Vec<Msg> { messages::parse_log(tool, text) }

#[cfg(test)]
mod tests_sim_args {
    #[test]
    fn no_option_after_a_file() {
        // S1: both helper modules, then the project's files: every -s comes before the first file
        let a = super::sim_files_args(&["similera_dump", "similera_memdump"], vec!["b/similera_dump.v".into(), "b/similera_memdump.v".into()], vec!["no-such-dir/tb_x.sv".to_string(), "no-such-dir/x.sv".to_string()].into_iter());
        assert_eq!(a, vec!["-s", "similera_dump", "-s", "similera_memdump", "b/similera_dump.v", "b/similera_memdump.v", "no-such-dir/tb_x.sv", "no-such-dir/x.sv"]);
        let first_file = a.iter().position(|x| x.ends_with(".v") || x.ends_with(".sv")).unwrap();
        assert!(a[first_file..].iter().all(|x| !x.starts_with('-')), "{a:?}");
    }
}

#[cfg(test)]
mod tests_wall {
    #[test]
    fn helper_timescale_follows_the_project() {
        assert_eq!(super::helper_timescale(&["module a; endmodule".into()]), "");
        assert_eq!(super::helper_timescale(&["// `timescale 1ns/1ps\nmodule a; endmodule".into()]), "", "a timescale in a comment does not count");
        assert_eq!(super::helper_timescale(&["module a; endmodule".into(), "`timescale 1ns/1ps\nmodule b; endmodule".into()]), "`timescale 1ns/1ps\n");
    }
}

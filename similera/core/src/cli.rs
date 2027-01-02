// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Headless entry (spec 2.1). Exit codes: 0 ok; 1 a flow step failed; 2 usage error or command not implemented yet; 3 a tool is missing (FLW-001); 4 detect found a state other than Ready, or `program` refused before loading (state, part mismatch, unverifiable board).
use crate::fsx::PathExt as _;
use crate::bundle::{self, Tools};
use crate::flow::{self, Cfg, Event, Step};
use crate::hw::{self, BoardState, FakeLoader, Guard, Loader, Outcome};
use crate::runlog::Run;
use crate::messages::{self, Sev};
use crate::project::Project;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const USAGE: &str = "usage:\n  similera-cli --version   (also: similera-cli version)\n  similera-cli new <name> --dir <parent-dir> [--board nexys_a7_100|nexys_a7_50|tang_nano_9k|tang_nano_20k|tang_nano_4k|tang_nano_1k] [--example led4|led6|blink|fulladder|count3|rgb3|mini-cpu|logo-breaker|lab-station | --template <id> [--set key=value]... | --source <file>...] [--constraints example|board-clock|none|<pin file>] [--top <module>]\n  similera-cli new <folder> --name <name> [same options]\n  similera-cli build <project-dir> [--to synth|impl|bit] [--bundle <dir>] [--verbosity normal|verbose|debug]\n  similera-cli simulate <project-dir> [--bundle <dir>] [--verbosity normal|verbose|debug] [--sim-timeout <s>]   (exit 1 when the testbench reports a failure or the run hits its time or dump-size limit)\n  similera-cli doctor [--bundle <dir>] [--project <dir>] [--json] [--no-board]   (environment check: tools, TEMP/TMP, chip databases, board; exit 0 / 1 / 2)\n  similera-cli detect [--fake <detect.txt> [--fake-scan <scan.txt>]] [--bundle <dir>] [--project <dir>]\n  similera-cli program <bitstream.bit> [--project <dir> | --part <part>] [--bundle <dir>] [--allow-unverified] [--fake-detect <detect.txt> [--fake-scan <scan.txt>]]\n  similera-cli load (--detect | --bit <file.bit> [--project <dir> | --part <part>] [--allow-unverified]) [--backend d2xx|d2xx-sim|ofl]   (D2XX loader: no driver change; d2xx-sim = model, nothing is loaded)\n  similera-cli messages <log-file> --tool <yosys|nextpnr|iverilog|vvp|ofl>\n  similera-cli explain <ID|ID/key|key> | --list   (plain-language explanation of a message; exit 1 if there is none)\n  similera-cli report <project-dir|run-dir> [--format text|md|csv] [--out <file>]\n  similera-cli pins <check|write|import> ... (see `similera-cli pins`)\n  similera-cli board-sim <project-dir> [--run <time>] [--set <res>=<0|1>@<time>]... [--press <res>@<time>[+<width>]]... [--param N=V]... [--send <text>@<time>]... [--baud <n>] [--key <name>@<time>[+<hold>]]... [--type <text>@<time>]... [--ps2 on|off|fast] [--out <tb.v>] [--engine icarus|verilator] [--run-sim [--bundle <dir>] [--vcd-cap-mb <n>] [--timeout-s <n>] [--wave full|coarse] [--pgo]]   (board-level simulator: map, generated testbench, run in Icarus or Verilator)\n  similera-cli breadboard <check|list|table|pins|svg> <project-dir> [--write] [--out <file.svg>] [--bundle <dir>]   (virtual breadboard: checks of the wiring, the list for the desk, the truth table with the Verilog beside it, the ports for the wired pins, the drawing)\n  similera-cli vlt-prebuild <project-dir> [--bundle <dir>]   (make-bundle: build the Verilator program into <project>/prebuilt for shipping)\n  similera-cli eth-frames <out.bin> [--eth-pc <mac>,<ip>] [--eth-board <mac>,<ip>] <time>,<kind>[,<args>]...   (an RX file of frames for similera_lan8720a in your own testbench)\n  similera-cli lint <project-dir> [--bundle <dir>] [--json]   (pre-synthesis checks; exit 0 / 1 / 2 / 3)\n  similera-cli fsm <project-dir> [--json]   (the state machines read from the design sources)\n  similera-cli timing <project-dir>   (the timing commands of the constraints file and what the open flow does with them)\n  similera-cli coverage <project-dir> [--all | --lines]   (toggle coverage of the newest simulation; --lines: line, branch and expression coverage with Verilator, when it is installed)\n  similera-cli why <project-dir> <signal> <time-ns>   (debug backwards: the line that set the signal's value at that time, and its inputs)\n  similera-cli simulate-netlist <project-dir> [--bundle <dir>] [--tb <file>] [--no-scan] [--vcd-cap-mb <n>] [--signals a,b,c] [--clock <name>]\n  similera-cli paths <report.json>   (path table with slack; the last line is the stamp)\n  similera-cli schem <project-dir> [--svg <file>] [--detail auto|modules|lines] [--max-boxes <n>] [--expand <file>]   (GS-6p schematic of the RTL design)\n  similera-cli simsch erc|export|fmt <file.simsch> [--out <file.v>]   (GS-18 schematic document: rule check, Verilog export, canonical layout)\n  similera-cli testbench <project-dir> [--module <name>]   (G-07: writes tb_<module>.sv, a testbench skeleton of the top module or the named one)\n  similera-cli archive <project-dir> [--out <file.zip>] [--with-runs]   (G-06: one zip of the project for submission, with a manifest of SHA-256 sums; build/ and waveform dumps are left out)\n  similera-cli lab validate <file.simlab> | lab builtin lab1   (report 75 P1: check a lab file as the program reads it; print the built-in Lab 1 as a starting point)\n  similera-cli lab code|submit|variant|verify|spotcheck|scan|run|key new ...   (lab key new [--label <text>]: a TA session key for the keyed submission code, verified with lab verify --keys <file> and lab code --key <key>; report 76: submission code, Make Submission, per-student variant, the TA's checks of submissions, a spot-check build (and --program) from a submitted zip; report 75 10.1: the file-access scan; N-02 stage 1: one submission run with a testbench, keyed CHECK lines)\n  similera-cli wave-figure <file.vcd> -o <out.svg|out.tex> [--format svg|tikz|tikz-body] --signals <sig>[,<sig>...] [--from <time>] [--to <time>] [--style <style.json>] [--clock <sig>] [--marker <time>[:<label>]]... [--width <units>] [--names short|full]   (a waveform figure for a document, SVG or TikZ, from the exact VCD changes; `similera-cli help wave-figure` for details)\n  similera-cli help [<command>]   (this text; `help wave-figure` prints that command's own usage)\n  similera-cli export-vivado <project-dir> [--out <folder>]   (G-09: copies the sources, constraints and memory files and writes create_project.tcl, which makes a Vivado project of them)\n  similera-cli runs list|diff <a> <b>|keep <id>|rm <id> [--project <dir>]   (GS-11 run history and log diff; `runs` alone prints its usage)\n  similera-cli validate-pack <folder> [--allow-missing-chipdb] [--bundle <dir>] [--packs <dir>]   (GS-13: check a device or board pack; exit 0 valid, 5 invalid)\n  similera-cli packs list [--packs <dir>] [--boards <dir>] [--bundle <dir>]   (the shipped device and board packs with their state)\n  similera-cli new-board (--xdc <file> | --csv <file>) --device-pack <id> --part <part> --licence <text> --out <dir> [--id <id>] [--title <t>] [--vendor <v>] [--svg <file>] [--clock <port> --clock-mhz <n>]   (GS-13: board pack from an XDC; exit 0 / 5 / 2)\n  similera-cli data list|import <zip|folder> [--trust <hex>]|remove <id>|verify|build ...   (GS-17 device data packs; `data` alone prints its usage)";

fn opt(args: &[String], name: &str) -> Option<String> { args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned() }

/// Exit code when the reader of our stdout/stderr went away (`similera-cli runs list | Select-Object -First 1`): 141 = 128 + SIGPIPE (13),
/// the convention of Unix tools; 0 would hide that the output was cut short. (OQ-43)
pub const BROKEN_PIPE_EXIT: i32 = 141;

/// True when a panic message is Rust's "failed printing to stdout/stderr" (what `println!`/`eprintln!` panic with when the pipe is closed:
/// `The pipe is being closed. (os error 232)` / `Broken pipe (os error 32)` / `The pipe has been ended. (os error 109)`).
pub fn is_closed_pipe_panic(msg: &str) -> bool {
    msg.contains("failed printing to stdout") || msg.contains("failed printing to stderr")
}

/// Call once at the start of `main`: a panic caused by a closed output pipe ends the process quietly with [`BROKEN_PIPE_EXIT`] (no panic text,
/// no exit 101); every other panic keeps the default report. Covers every command at once, because they all print with `println!`/`eprintln!`.
pub fn install_pipe_guard() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<String>() { s.as_str() } else if let Some(s) = info.payload().downcast_ref::<&str>() { s } else { "" };
        if is_closed_pipe_panic(msg) { std::process::exit(BROKEN_PIPE_EXIT); }
        default(info);
    }));
}

/// `similera-cli --version`: the program, its version (with `+lab` in the lab edition) and its edition.
pub fn version_line() -> String { format!("similera-cli {} ({} edition)", crate::VERSION, crate::EDITION) }

pub fn run(args: Vec<String>) -> i32 {
    let Some(cmd) = args.first().map(|s| s.as_str()) else { eprintln!("{USAGE}"); return 2 };
    let rest = &args[1..];
    match cmd {
        "new" => cmd_new(rest),
        "build" => cmd_flow(rest, true),
        "simulate" => cmd_flow(rest, false),
        "messages" => cmd_messages(rest),
        "detect" => cmd_detect(rest),
        "program" => cmd_program(rest),
        "load" => cmd_load(rest),
        "explain" => crate::explain::cli(rest),
        "doctor" => crate::doctor::cli(rest),
        "report" => crate::report::cli(rest),
        "simulate-netlist" => crate::simnet::cli(rest),
        "paths" => crate::simnet::paths_cli(rest),
        "lint" => crate::lint::cli(rest),
        "fsm" => crate::fsmview::cli(rest),
        "timing" => crate::timingcons::cli(rest),
        "coverage" => crate::coverage::cli(rest),
        "why" => crate::trace::cli(rest),
        "schem" => crate::schem::cli(rest),
        "simsch" => crate::simsch::cli(rest),
        "runs" => crate::rundiff::cli(rest),
        "data" => crate::datapack::cli(rest),
        "pins" => crate::board::cli(rest),
        "board-sim" => crate::boardsim::cli(rest),
        "breadboard" => crate::breadboard::cli::cli(rest),
        "vlt-prebuild" => crate::boardsim::prebuild_cli(rest),
        "eth-frames" => crate::boardsim::eth_frames_cli(rest),
        "validate-pack" => crate::packcli::validate_cli(rest),
        "packs" => crate::packcli::packs_cli(rest),
        "new-board" => crate::packcli::new_board_cli(rest),
        "archive" => crate::archive::cli(rest),
        "lab" => crate::lab::lab_cli(rest),
        "testbench" => crate::tbgen::cli(rest),
        "export-vivado" => crate::vexport::cli(rest),
        "wave-figure" => crate::wavefig::cli(rest),
        // B2-05 (beta.2): the version without a bundle (doctor needs one)
        "version" | "--version" | "-V" => { println!("{}", version_line()); 0 }
        "help" | "--help" | "-h" => { if rest.first().map(|s| s.as_str()) == Some("wave-figure") { println!("{}", crate::wavefig::USAGE); } else { println!("{USAGE}"); } 0 }
        _ => { eprintln!("unknown command `{cmd}`\n{USAGE}"); 2 }
    }
}

/// Every value after `name` in `args` (a flag that can be repeated).
fn opts(args: &[String], name: &str) -> Vec<String> { args.iter().enumerate().filter(|(_, a)| *a == name).filter_map(|(i, _)| args.get(i + 1).cloned()).collect() }

/// Called once by the command-line program: the packs of the bundle (`--bundle`, else the one that is found) become the ones the project loader and
/// the data check know. Without this a project of a family that only a pack folder describes would be read as a Xilinx one.
pub fn install_packs(args: &[String]) {
    let b = bundle::find(opt(args, "--bundle").map(PathBuf::from).as_deref()).unwrap_or_else(|| PathBuf::from("."));
    crate::pack::install_registry(crate::pack::default_registry(&Tools::from_bundle(&b)));
}

/// `new <name> --dir <parent>` creates `<parent>/<name>`; `new <folder> --name <name>` creates that folder. Starter: `--example led4|mini-cpu|logo-breaker|lab-station`
/// or `--template <id> [--set key=value]...` (a template id; `led4` and `mini-cpu` are accepted here too) or `--source <file>`...; `--board` (default
/// nexys_a7_100); `--constraints example|board-clock|none|<file.xdc>`; `--top <module>`. Exit codes: 0 created, 1 refused (PRJ-/TPL- message), 2 usage.
fn cmd_new(a: &[String]) -> i32 {
    use crate::newproject::{self as np, Constraints, NewSpec, Starter};
    // the boards the wizard knows are the installed board packs (the shipped folders), else the built-in ones
    let found = bundle::find(None);
    { let t = Tools::from_bundle(&found.clone().unwrap_or_else(|| PathBuf::from("."))); crate::pack::install_registry(crate::pack::default_registry(&t)); }
    let Some(first) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("{USAGE}"); return 2 };
    let (dir, name) = match (opt(a, "--name"), opt(a, "--dir")) {
        (Some(n), _) => (PathBuf::from(first), n),
        (None, Some(parent)) => (Path::new(&parent).join(first), first.to_string()),
        (None, None) => { eprintln!("new needs --dir <parent-folder> (name given) or --name <name> (folder given)\n{USAGE}"); return 2 }
    };
    let mut spec = NewSpec::new(dir, &name);
    // the sample folders (logo-breaker, lab-station) ship in the bundle's samples folder (D2)
    spec.samples = found.map(|b| b.join("samples"));
    if let Some(b) = opt(a, "--board") { spec.board = b; }
    let sources: Vec<PathBuf> = opts(a, "--source").into_iter().map(PathBuf::from).collect();
    let mut values = std::collections::BTreeMap::new();
    for kv in opts(a, "--set") { match kv.split_once('=') { Some((k, v)) => { values.insert(k.trim().to_string(), v.trim().to_string()); } None => { eprintln!("--set needs key=value, got `{kv}`"); return 2 } } }
    spec.starter = match (opt(a, "--example"), opt(a, "--template"), sources.is_empty()) {
        (Some(e), None, true) => Starter::Example(e),
        (None, Some(t), true) if np::EXAMPLES.iter().any(|e| e.id == t) => Starter::Example(t),
        (None, Some(t), true) => Starter::Template { id: t, values },
        (None, None, false) => Starter::Sources(sources),
        (None, None, true) => Starter::Example("led4".into()),
        _ => { eprintln!("choose one starter: --example, --template or --source\n{USAGE}"); return 2 }
    };
    spec.constraints = match opt(a, "--constraints").as_deref() {
        None => if matches!(spec.starter, Starter::Example(_)) { Constraints::Example } else { Constraints::BoardClock },
        Some("example") => Constraints::Example, Some("board-clock") => Constraints::BoardClock, Some("none") => Constraints::None,
        Some(f) => Constraints::Import(PathBuf::from(f)),
    };
    spec.top = opt(a, "--top");
    match np::create(&spec) {
        Ok(c) => {
            println!("created {}", c.project.dir.display());
            println!("board {} ({}), top {}", c.project.get("board").unwrap_or(&spec.board), c.project.part, c.project.top);
            for n in &c.notes { println!("note: {n}"); }
            0
        }
        Err(e) => { eprintln!("{e}"); 1 }
    }
}

fn newest_run(dir: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = crate::fsx::read_dir(dir.join("runs")).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.fs_is_dir()).collect();
    v.sort();
    v.pop()
}

pub(crate) fn cmd_flow(a: &[String], build: bool) -> i32 {
    let Some(dir) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("{USAGE}"); return 2 };
    let dir = PathBuf::from(dir);
    let steps = if !build { vec![Step::Sim] } else {
        match opt(a, "--to").as_deref().unwrap_or("bit") {
            "synth" => vec![Step::Synth], "impl" => vec![Step::Synth, Step::Impl], "bit" => vec![Step::Synth, Step::Impl, Step::Bit],
            other => { eprintln!("unknown --to `{other}` (synth, impl, bit)"); return 2 }
        }
    };
    let level = match opt(a, "--verbosity") {
        None => crate::verbosity::Level::Normal,
        Some(s) => match crate::verbosity::Level::parse(&s) { Some(l) => l, None => { eprintln!("unknown --verbosity `{s}` (normal, verbose, debug)"); return 2 } },
    };
    let explicit = opt(a, "--bundle").map(PathBuf::from);
    let Some(b) = bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
    let proj = match Project::load(&dir) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 1 } };
    // GS-17 (DAT-005): the part's X-Ray data and chip database must be installed; stops before any tool starts
    if steps.iter().any(|s| matches!(s, Step::Impl | Step::Bit)) { if let Err(e) = crate::datapack::part_gate(&Tools::from_bundle(&b), &proj.part) { eprintln!("{}: [{}] {}: {}", e.sev().label(), e.id, e.key, e.text); return 1; } }
    let mut cfg = Cfg::from_project_at(&proj, &Tools::from_bundle(&b), level);
    // G-01: `--sim-timeout <s>` (0 = no limit) wins over the project key sim_timeout_s
    if let Some(v) = opt(a, "--sim-timeout") { match v.parse::<u64>() { Ok(0) => cfg.sim_limits.timeout = None, Ok(n) => cfg.sim_limits.timeout = Some(std::time::Duration::from_secs(n)), Err(_) => { eprintln!("--sim-timeout needs a number of seconds (0 = no limit)"); return 2 } } }
    let bit = cfg.bit_file();
    let rules = crate::messages::project_rules(&proj); // G-16
    let wall = cfg.sim_wall; // B2-06: with -Wall on, the compiler's warnings are printed too
    let job = flow::start(Arc::new(|| {}), steps, cfg);
    let (mut ok, mut missing, mut tb_fail, mut pack_refused, mut promoted) = (true, false, false, false, false);
    let mut last_msg = String::new();
    while let Ok(e) = job.rx.recv() {
        match e {
            Event::Started(s) => println!("{} ...", s.title()),
            Event::Finished { step, ok: o, secs } => println!("{} {} in {:.1} s", step.title(), if o { "ok" } else { "FAILED" }, secs),
            Event::Msg(mut m) => {
                let before = m.sev;
                crate::messages::apply_sev_rules(&rules, std::slice::from_mut(&mut m));
                if m.sev == Sev::Error && before != Sev::Error { promoted = true; }
                if m.id == "FLW-001" { missing = true; }
                if m.id.starts_with("PCK-") && m.sev == Sev::Error { pack_refused = true; }
                if m.key == "tb-fail" || m.key == "tb-summary-fail" || m.id == "ICV-003" { tb_fail = true; }
                if m.sev >= Sev::Important || m.key == "tb-pass" || m.id == "ICV-004" || m.id == "ICV-023" {
                    println!("{}: [{}] {}", m.sev.label(), m.id, m.text);
                    if let Some(h) = crate::explain::hint_of(&m) { println!("    hint: {h}"); }
                    last_msg = m.text.clone();
                }
            }
            // the flow's own errors (no top module, no constraints, the XADC gate) come as promoted lines that no parser turns into a
            // message: print them, unless the message just printed already said it
            Event::Line { tool, sev: flow::Sev::Error, text, promote: true, .. } if tool == "flow" => {
                if last_msg.is_empty() || !text.contains(last_msg.as_str()) { println!("error: {text}"); }
            }
            // an error line of a tool that no pattern claimed ("ERROR: Unable to place cell ..."): the window shows it as GEN-001; without it a
            // failed step would give no reason here
            Event::Line { sev: flow::Sev::Error, text, promote: true, .. } => {
                if last_msg.is_empty() || !(text.contains(last_msg.as_str()) || last_msg.contains(text.trim())) { println!("error: {}", text.trim()); }
            }
            // the flow's own warnings (the pull lines rewritten for nextpnr, report 67 section 7.1)
            Event::Line { tool, sev: flow::Sev::Warning, text, .. } if tool == "flow" => println!("warning: {text}"),
            Event::Line { tool, sev: flow::Sev::Warning, text, .. } if wall && tool == "iverilog" => println!("{}", text.trim()),
            Event::Done { ok: o } => { ok = o; break; }
            _ => {}
        }
    }
    if let Some(r) = newest_run(&dir) { println!("run folder: {}", r.display()); }
    if build && ok { if let Ok(m) = crate::fsx::metadata(&bit) { println!("bitstream: {} ({} bytes)", bit.display(), m.len()); } }
    // a PCK error refused the run before any tool started: exit 5 (spec 5.1.6); a message a severity rule made an Error fails the command (G-16)
    if missing { 3 } else if pack_refused { 5 } else if !ok || tb_fail || promoted { 1 } else { 0 }
}

/// Loader for `detect` and `program`: stored texts with `--fake*` (no hardware, no bundle needed), else the bundle's openFPGALoader.
/// `Err(code)` when no bundle is found (exit 3).
fn make_loader(a: &[String], fake_flag: &str, cwd: &Path) -> Result<Box<dyn Loader>, i32> {
    if let Some(f) = opt(a, fake_flag) {
        let read = |p: &str| match crate::fsx::read(p) { Ok(b) => Ok(String::from_utf8_lossy(&b).to_string()), Err(e) => { eprintln!("cannot read {p}: {e}"); Err(2) } };
        let det = read(&f)?;
        let scan = match opt(a, "--fake-scan") { Some(s) => read(&s)?, None => String::new() };
        return Ok(Box::new(FakeLoader::new(&scan, &det)));
    }
    match opt(a, "--backend").as_deref() {
        // DEC-103: the D2XX loader needs no bundle tool and no driver change
        Some("d2xx") => return Ok(Box::new(crate::d2xx_backend::D2xxLoader::hardware())),
        Some("d2xx-sim") => { eprintln!("backend d2xx-sim: SIMULATED chip, nothing is loaded on any board"); return Ok(Box::new(crate::d2xx_backend::D2xxLoader::model(similera_loader::sim::SimCfg::default()))); }
        // Settings > Loader backend as a flag: `auto` decides per board (D2XX on FTDI's driver, openFPGALoader on a libusb-type driver); a bundle is optional
        Some("auto") => {
            let explicit = opt(a, "--bundle").map(PathBuf::from);
            let ofl: Option<Box<dyn Loader>> = bundle::find(explicit.as_deref()).map(|b| Tools::from_bundle(&b)).filter(|t| t.loader.fs_exists()).map(|t| Box::new(hw::real_loader(&t, cwd)) as Box<dyn Loader>);
            return Ok(Box::new(crate::backend::BackendLoader::new(crate::backend::Choice::Auto, Box::new(crate::d2xx_backend::D2xxLoader::hardware()), ofl, crate::backend::dll_present())));
        }
        Some("ofl") | None => {}
        Some(other) => { eprintln!("unknown --backend `{other}` (auto, ofl, d2xx, d2xx-sim)"); return Err(2); }
    }
    let explicit = opt(a, "--bundle").map(PathBuf::from);
    let Some(b) = bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE (FLW-001)"); return Err(3) };
    let t = Tools::from_bundle(&b);
    if !t.loader.fs_exists() { eprintln!("FLW-001: openFPGALoader.exe not found at {}. Set the tool folder in Tools > Settings.", t.loader.display()); return Err(3); }
    Ok(Box::new(hw::real_loader(&t, cwd)))
}

fn part_name(idcode: u32) -> &'static str { hw::part_of_idcode(idcode).unwrap_or("unknown-part") }

/// `load --detect` and `load --bit <file>`: the D2XX loader (DEC-103), a front for `detect` and `program` with `--backend d2xx` as the default.
/// `load --backend ofl ...` runs the openFPGALoader route. Exit codes are those of `detect` (0 ready, 4 not ready) and `program`.
fn cmd_load(a: &[String]) -> i32 {
    let mut rest: Vec<String> = a.to_vec();
    if !rest.iter().any(|x| x == "--backend") { rest.push("--backend".into()); rest.push("d2xx".into()); }
    if let Some(i) = rest.iter().position(|x| x == "--detect") { rest.remove(i); return cmd_detect(&rest); }
    if let Some(i) = rest.iter().position(|x| x == "--bit") {
        let Some(f) = rest.get(i + 1).cloned() else { eprintln!("--bit needs a file\n{USAGE}"); return 2 };
        rest.drain(i..=i + 1);
        rest.insert(0, f);
        return cmd_program(&rest);
    }
    eprintln!("load needs --detect or --bit <file.bit or file.fs>\n{USAGE}");
    2
}
fn cmd_detect(a: &[String]) -> i32 {
    let project_dir = opt(a, "--project").map(PathBuf::from);
    let cwd = project_dir.clone().unwrap_or_else(|| crate::fsx::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let mut loader = match make_loader(a, "--fake", &cwd) { Ok(l) => l, Err(c) => return c };
    let mut run = project_dir.as_ref().and_then(|d| Run::create(d, "detect", "-").ok());
    let part = opt(a, "--part").or_else(|| project_dir.as_ref().and_then(|d| Project::load(d).ok()).map(|p| p.part));
    let d = match &part { Some(p) => hw::detect_for(loader.as_mut(), &mut run, p), None => hw::detect(loader.as_mut(), &mut run) };
    let code = if matches!(d.state, BoardState::Ready { .. }) { 0 } else { 4 };
    if let Some(r) = run.as_ref() { r.finish(if code == 0 { "ok" } else { "failed" }, None); println!("run folder: {}", r.dir.display()); }
    match &d.state {
        BoardState::Ready { idcode, family, cable } => println!("Ready {} (idcode 0x{idcode:07x}, family {family}, cable {cable})", part_name(*idcode)),
        s => { println!("{}", s.name()); eprintln!("{}: {}", s.id(), s.hint()); }
    }
    for u in &d.devices { println!("usb: {} {} {} {}", u.vid_pid, u.probe, u.manufacturer, u.product); }
    code
}

pub(crate) fn cmd_program(a: &[String]) -> i32 {
    let Some(bit) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("{USAGE}"); return 2 };
    let bit = PathBuf::from(bit);
    let project_dir = opt(a, "--project").map(PathBuf::from).or_else(|| bit.parent().and_then(|p| p.parent()).filter(|d| d.join("similera.proj").fs_exists()).map(|d| d.to_path_buf()));
    let proj = match &project_dir { Some(d) => match Project::load(d) { Ok(p) => Some(p), Err(e) => { eprintln!("{e}"); return 1 } }, None => None };
    let Some(part) = opt(a, "--part").or_else(|| proj.as_ref().map(|p| p.part.clone())) else { eprintln!("program needs the project's part: pass --project <dir> or --part <part>\n{USAGE}"); return 2 };
    let cwd = project_dir.clone().unwrap_or_else(|| crate::fsx::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let mut loader = match make_loader(a, "--fake-detect", &cwd) { Ok(l) => l, Err(c) => return c };
    let mut run = project_dir.as_ref().and_then(|d| Run::create(d, "program", proj.as_ref().map_or("-", |p| p.top.as_str())).ok());
    let allow = a.iter().any(|x| x == "--allow-unverified");
    let r = hw::program(loader.as_mut(), &mut run, &bit, &part, allow);
    if let Some(g) = &r.guard { match g {
        Guard::Match { part } => println!("guard: board is {part}, matches the project"),
        Guard::Mismatch { detected, project } => println!("guard: board is {detected}, project is {project}: refused"),
        Guard::CannotCheck { reason } => println!("guard: cannot check ({reason})"),
    } }
    let code = match &r.outcome {
        Outcome::Loaded { done } => {
            println!("loaded {} to SRAM (loader rc 0, done flag {})", bit.display(), if *done { 1 } else { 0 });
            if let Some(c) = &r.command { println!("command: {c}"); }
            0
        }
        Outcome::Refused { id, why } => { println!("refused [{id}]: {why}"); if *id == "HW-003" { 2 } else { 4 } }
        Outcome::LoadFailed { rc, state } => {
            println!("load FAILED (rc {}) [{}]: {}", rc.map_or("none".to_string(), |c| c.to_string()), if state.id().is_empty() { "HW-004" } else { state.id() }, state.hint());
            if let Some(l) = &r.load { if let Some(line) = l.text.lines().map(|x| x.trim()).find(|x| !x.is_empty() && (x.starts_with("Error") || x.contains("rror"))) { println!("loader said: {line}"); } }
            1
        }
    };
    if let Some(run) = run.as_ref() { run.finish(if code == 0 { "ok" } else { "failed" }, None); println!("run folder: {}", run.dir.display()); }
    code
}

fn cmd_messages(a: &[String]) -> i32 {
    let (Some(file), Some(tool)) = (a.first().filter(|n| !n.starts_with("--")), opt(a, "--tool")) else { eprintln!("{USAGE}"); return 2 };
    let text = match crate::fsx::read(file) { Ok(b) => String::from_utf8_lossy(&b).to_string(), Err(e) => { eprintln!("cannot read {file}: {e}"); return 1 } };
    for m in messages::parse_log(&tool, &text) {
        println!("{} {} {} {}", m.id, m.key, m.sev.label().replace(' ', "-"), m.loc.as_ref().map_or("-".to_string(), |l| l.1.to_string()));
    }
    0
}

#[cfg(test)]
mod tests_version {
    #[test]
    fn version_flag_prints_the_crate_version() {
        assert!(super::version_line().starts_with(&format!("similera-cli {}", env!("CARGO_PKG_VERSION"))), "{}", super::version_line());
        assert_eq!(super::run(vec!["--version".into()]), 0);
        assert_eq!(super::run(vec!["version".into()]), 0);
        assert!(super::USAGE.contains("--version"));
    }
}


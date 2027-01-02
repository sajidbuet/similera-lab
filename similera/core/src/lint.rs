// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-4 Lint panel (spec 43, section 5 and DEC-32): checks that run BEFORE synthesis, on the project's design files, and feed the Messages panel
// with `LNT-nnn` ids. Only rules that were probed on this PC are here (evidence: docs/research/measurements/gui-specs/probes P1, P3 and
// gs4-lint/): the tool's own diagnostics (`read_slang -Weverything`, `proc` and `check` of Yosys) are turned into findings with a location, and
// one rule is a source scan (DEC-32: `#` delays in design `.v` files, which `read_verilog` ignores without a word). What no tool reports is listed
// as "not checked" and never faked: blocking assignment in `always_ff` and unused signals.
// No GUI types: the GUI calls `run` on a thread and sends the messages to the Messages panel.
use crate::fsx::PathExt as _;
use crate::bundle::Tools;
use crate::exec::{self, Exec, LineSink};
use crate::flow::Cfg;
use crate::messages::{find_loc, Msg, Parser, Sev};
use crate::pack;
use crate::project::{Kind, Project};
use crate::runlog::{self, Run};
use crate::timeutil;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The `LNT` rows (id, key, severity, short title). Spec 9.4 needs the same rows.
pub const LNT_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("LNT-000", "not-checked", Sev::Info, "lint finished; these checks are not available and were not made"),
    ("LNT-001", "logic-loop", Sev::Important, "a signal depends on its own value (an always_comb that does not assign it on every path)"),
    ("LNT-002", "multi-driver", Sev::Important, "a signal is driven from more than one place"),
    ("LNT-003", "width-expand", Sev::Warning, "a narrower value is silently widened"),
    ("LNT-004", "case-default", Sev::Warning, "a case statement has no default branch"),
    ("LNT-005", "latch-inferred", Sev::Warning, "a latch was inferred (Verilog always @* that does not assign on every path)"),
    ("LNT-006", "delay-ignored", Sev::Important, "a # delay in a design .v file: the simulation uses it, the hardware does not"),
    ("LNT-007", "slang-warning", Sev::Warning, "another warning of the SystemVerilog reader"),
    ("LNT-008", "clock-unconstrained", Sev::Important, "a clock input has no create_clock in the constraint file"),
    ("LNT-009", "clock-from-logic", Sev::Important, "flip-flops are clocked by a divided or gated clock made by logic"),
    ("LNT-010", "input-unsynchronised", Sev::Warning, "a top input reaches clocked logic without two flip-flops first"),
    ("LNT-011", "clock-crossing", Sev::Warning, "a signal passes from one clock to an unrelated clock without a synchroniser"),
    ("LNT-012", "wide-register", Sev::Info, "a register wider than 64 bits: slow in Board Simulation (report 74)"),
];

/// The netlist the lint script writes after `check`, for the clock and input rules (G-10, lintclk.rs); relative to the build folder.
pub const NETLIST: &str = "lint_netlist.json";

/// The checks that no tool of the bundle reports (probes P1 and P3): shown in the `LNT-000` row, never faked.
pub const NOT_CHECKED: &[&str] = &["blocking assignment (=) in an always_ff block", "unused signals"];

/// The most findings one run reports (the rest is in the log).
pub const MAX_FINDINGS: usize = 200;

fn row(id: &str) -> (&'static str, Sev) { LNT_ROWS.iter().find(|r| r.0 == id).map_or(("lint", Sev::Warning), |r| (r.1, r.2)) }

fn lnt(id: &str, text: String, loc: Option<(String, usize)>, log_ref: Option<(u32, u32)>) -> Msg {
    let (key, sev) = row(id);
    Msg { id: id.into(), key: key.into(), sev, tool: "lint".into(), text, t: timeutil::now().hms(), loc, col: None, log_ref }
}

// ------------------------------------------------------------------------------------------------------------------ source scanning

fn is_id(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '$' }

/// Source text with comments and string literals replaced by spaces (line breaks kept, so line numbers stay).
fn blank(t: &str) -> String {
    let b: Vec<char> = t.chars().collect();
    let mut o = String::with_capacity(t.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == '/' && b.get(i + 1) == Some(&'/') { while i < b.len() && b[i] != '\n' { o.push(' '); i += 1; } }
        else if b[i] == '/' && b.get(i + 1) == Some(&'*') {
            o.push_str("  "); i += 2;
            while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) { o.push(if b[i] == '\n' { '\n' } else { ' ' }); i += 1; }
            if i < b.len() { o.push_str("  "); i += 2; }
        } else if b[i] == '"' {
            o.push(' '); i += 1;
            while i < b.len() && b[i] != '"' && b[i] != '\n' { if b[i] == '\\' && i + 1 < b.len() && b[i + 1] != '\n' { o.push(' '); i += 1; } o.push(' '); i += 1; }
            if i < b.len() && b[i] == '"' { o.push(' '); i += 1; }
        } else { o.push(b[i]); i += 1; }
    }
    o
}

/// The token in front of position `i`: an identifier, or one punctuation character (`<=` counts as one).
fn prev_token(s: &[char], i: usize) -> String {
    let mut j = i;
    while j > 0 && s[j - 1].is_whitespace() { j -= 1; }
    if j == 0 { return String::new(); }
    if is_id(s[j - 1]) {
        let e = j;
        while j > 0 && is_id(s[j - 1]) { j -= 1; }
        return s[j..e].iter().collect();
    }
    if s[j - 1] == '=' && j >= 2 && s[j - 2] == '<' { return "<=".into(); }
    s[j - 1].to_string()
}

/// `#(` starts a delay (and not a parameter list `module m #(...)` or `type #(...) inst`) after one of these tokens.
fn delay_context(prev: &str) -> bool {
    matches!(prev, "=" | "<=" | ";" | ")" | "assign" | "always" | "begin" | "else" | "initial" | "forever")
}

/// `(line, text)` of every `#` delay control of a Verilog source: `#5`, `#1.5`, `#10ns`, and `#(expr)` after `assign`, `=`, `<=`, `;`, `)`,
/// `always`, `begin`, `else`, `initial` or `forever`. Comments and strings are skipped. Limits (a conservative scan, not a parser): code
/// that is switched off by an `ifdef` is still scanned; a delay on a gate primitive (`and #(5) g (...)`) and a delay that is a macro
/// (`#`DELAY`) are not reported; `##` cycle delays are not reported (they are SystemVerilog, which the other reader rejects).
pub fn scan_delays(text: &str) -> Vec<(usize, String)> {
    let s: Vec<char> = blank(text).chars().collect();
    let mut out = vec![];
    let mut line = 1usize;
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            '\n' => { line += 1; i += 1; }
            '#' => {
                if s.get(i + 1) == Some(&'#') { i += 2; continue; }
                let mut j = i + 1;
                while j < s.len() && (s[j] == ' ' || s[j] == '\t') { j += 1; }
                if s.get(j).map_or(false, |c| c.is_ascii_digit()) {
                    let mut k = j;
                    while k < s.len() && (s[k].is_ascii_alphanumeric() || s[k] == '.' || s[k] == '_') { k += 1; }
                    out.push((line, s[i..k].iter().collect()));
                    i = k;
                } else if s.get(j) == Some(&'(') && delay_context(&prev_token(&s, i)) {
                    let (mut d, mut k) = (0i32, j);
                    while k < s.len() { if s[k] == '(' { d += 1; } if s[k] == ')' { d -= 1; if d == 0 { break; } } if s[k] == '\n' { break; } k += 1; }
                    let e = if k < s.len() && s[k] == ')' { k + 1 } else { j + 1 };
                    out.push((line, s[i..e].iter().collect()));
                    i = e;
                } else { i += 1; }
            }
            _ => i += 1,
        }
    }
    out
}

/// Lines (1-based) that assign `sig`: `assign sig = ...`, `sig = ...` or `sig <= ...` at the start of a statement line (a text search, not a
/// parser: an assignment in the middle of a line is not found).
pub fn assignment_lines(text: &str, sig: &str) -> Vec<usize> {
    let mut out = vec![];
    for (i, l) in blank(text).lines().enumerate() {
        let t = l.trim_start();
        let rest = match t.strip_prefix("assign") { Some(r) if r.starts_with(char::is_whitespace) => r.trim_start(), _ => t };
        let id: String = rest.chars().take_while(|c| is_id(*c)).collect();
        if id != sig { continue; }
        let mut after = rest[id.len()..].trim_start();
        if after.starts_with('[') { if let Some(p) = after.find(']') { after = after[p + 1..].trim_start(); } }
        if after.starts_with("<=") || (after.starts_with('=') && !after.starts_with("==")) { out.push(i + 1); }
    }
    out
}

// ------------------------------------------------------------------------------------------------------------------ Yosys output

/// A design file of the project (name as shown, text as read).
#[derive(Clone, Debug)]
pub struct Design { pub name: String, pub text: String }

type Line = (String, Option<(u32, u32)>);

/// `\q` or `\cs [1]` (the name Yosys prints) -> (`cs`, `[1]`)
fn split_wire(w: &str) -> (String, String) {
    let w = w.trim().trim_start_matches('\\');
    match w.split_once(" [") { Some((n, b)) => (n.to_string(), format!("[{b}")), None => match w.split_once('[') { Some((n, b)) => (n.to_string(), format!("[{b}")), None => (w.to_string(), String::new()) } }
}

/// Turns the output of the lint script (`read_slang -Weverything` or `read_verilog`, then `proc` and `check`) into findings. One message per
/// finding, in the order of the log. A `found logic loop` warning is reported once per signal (one warning per bit is merged); its location
/// is the `source:` of the first cell of the loop. The multi-driver warning has no location in the tool's output: the lines that assign the
/// signal are found by a text search of the design files and named as such. Errors of the readers pass through with their own `YOS` ids.
pub fn parse_yosys(lines: &[Line], designs: &[Design]) -> Vec<Msg> {
    let mut msgs: Vec<Msg> = vec![];
    // (message index, module, signal base, location line) -> bits
    let mut loops: Vec<(usize, String, String, Option<usize>, Vec<String>)> = vec![];
    let mut errs = Parser::new("yosys");
    let mut i = 0;
    while i < lines.len() {
        let raw = lines[i].0.trim_end();
        let lr = lines[i].1;
        let t = raw.trim_start();
        let block = |from: usize| -> (Vec<String>, usize) {
            let mut j = from;
            let mut body = vec![];
            while j < lines.len() && lines[j].0.starts_with(' ') && !lines[j].0.trim().is_empty() { body.push(lines[j].0.trim().to_string()); j += 1; }
            (body, j)
        };
        if let Some(rest) = t.strip_prefix("Warning: found logic loop in module ") {
            let (body, next) = block(i + 1);
            let module = rest.trim().trim_end_matches(':').to_string();
            let loc = body.iter().find(|l| l.contains("source:")).and_then(|l| find_loc(l));
            let wire = body.iter().rev().find_map(|l| l.strip_prefix("wire ")).map(|w| split_wire(w)).unwrap_or_default();
            let (base, bit) = wire;
            let key_line = loc.as_ref().map(|l| l.1);
            if let Some(k) = loops.iter_mut().find(|k| k.1 == module && k.2 == base && k.3 == key_line) {
                if !bit.is_empty() && !k.4.contains(&bit) { k.4.push(bit); }
            } else {
                loops.push((msgs.len(), module.clone(), base.clone(), key_line, if bit.is_empty() { vec![] } else { vec![bit] }));
                msgs.push(lnt("LNT-001", String::new(), loc, lr));
            }
            i = next;
            continue;
        }
        if let Some(rest) = t.strip_prefix("Warning: multiple conflicting drivers for ") {
            let (_, next) = block(i + 1);
            let name = rest.trim().trim_end_matches(':');
            let sig = name.split_once(".\\").map_or(name, |x| x.1).trim_start_matches('\\').to_string();
            let mut found: Vec<(String, Vec<usize>)> = vec![];
            for d in designs { let l = assignment_lines(&d.text, &sig); if !l.is_empty() { found.push((d.name.clone(), l)); } }
            let (loc, extra) = match found.first() {
                Some((f, l)) => (Some((f.clone(), l[0])), format!(" It is assigned at {} {} of {} (found by a text search of the sources).", if l.len() > 1 { "lines" } else { "line" }, l.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", "), f)),
                None => (None, String::new()),
            };
            msgs.push(lnt("LNT-002", format!("signal {sig} is driven from more than one place, so its value is a conflict.{extra}"), loc, lr));
            i = next;
            continue;
        }
        if t.starts_with("Warning: Latch inferred for signal ") {
            let sig = t.split_once('`').and_then(|x| x.1.split_once('\'')).map(|x| x.0).unwrap_or("?");
            let sig = sig.rsplit_once(".\\").map_or(sig, |x| x.1).trim_start_matches('\\').to_string();
            msgs.push(lnt("LNT-005", format!("a latch was inferred for signal {sig}: the process does not assign it on every path, so it has to remember its old value"), find_loc(t), lr));
            i += 1;
            continue;
        }
        if t.contains("Warning:") && t.contains("[-W") {
            let flag = t.split_once("[-W").and_then(|x| x.1.split_once(']')).map(|x| x.0).unwrap_or("");
            let text = t.split_once("Warning: ").map_or(t, |x| x.1).to_string();
            let id = match flag { "width-expand" => "LNT-003", "case-default" => "LNT-004", _ => "LNT-007" };
            msgs.push(lnt(id, text, find_loc(t), lr));
            i += 1;
            continue;
        }
        // errors of the readers keep their own ids (YOS-001, YOS-007); everything else in the log is not a finding
        if let Some(m) = errs.feed(raw, &timeutil::now().hms(), lr) { if m.sev == Sev::Error { msgs.push(m); } }
        i += 1;
    }
    for (idx, module, base, _line, bits) in loops {
        let sig = if bits.is_empty() { base.clone() } else { bits.iter().map(|b| format!("{base}{b}")).collect::<Vec<_>>().join(", ") };
        let verb = if bits.len() > 1 { "depend on their own values" } else { "depends on its own value" };
        msgs[idx].text = format!("found a logic loop in module {module}: {sig} {verb}. This is what an always_comb or always @* looks like when it does not assign the signal on every path");
    }
    // the same finding twice (a file read twice) is shown once
    let mut seen: Vec<(String, String, Option<(String, usize)>)> = vec![];
    msgs.retain(|m| { let k = (m.id.clone(), m.text.clone(), m.loc.clone()); if seen.contains(&k) { false } else { seen.push(k); true } });
    msgs
}

/// The DEC-32 rule: `#` delays in the design `.v` files, which `read_verilog` accepts and ignores (spec 43, DEC-32). Only when the flow reads
/// the designs with `read_verilog`, that is when no design file is `.sv` (otherwise the SystemVerilog reader reads the `.v` files too and
/// rejects the delay with YOS-007). Testbenches are not design files and are not scanned.
pub fn delay_findings(designs: &[Design], flow_uses_slang: bool) -> Vec<Msg> {
    if flow_uses_slang { return vec![]; }
    let mut out = vec![];
    for d in designs.iter().filter(|d| d.name.to_ascii_lowercase().ends_with(".v")) {
        for (line, snip) in scan_delays(&d.text) {
            out.push(lnt("LNT-006", format!("the delay `{snip}` in {} is ignored when the design is built: the simulation waits, the FPGA does not. Express the timing with a clock, an enable or a counter", d.name), Some((d.name.clone(), line)), None));
        }
    }
    out
}

/// S14: SystemVerilog keywords used as names in the design `.v` files (`ICV-022`, the simulator's message). The simulation compiles every file
/// with `-g2012` and stops at them, so the live check says so before Run Simulation. `.sv` files are left out: they are SystemVerilog, and the
/// SystemVerilog reader reports such a name itself.
pub fn sv_keyword_findings(designs: &[Design]) -> Vec<Msg> {
    let files: Vec<(String, String)> = designs.iter().filter(|d| d.name.to_ascii_lowercase().ends_with(".v")).map(|d| (d.name.clone(), d.text.clone())).collect();
    crate::simcheck::sv_keyword_msgs(&files, &timeutil::now().hms()).into_iter().map(|mut m| { m.tool = "lint".into(); m }).collect()
}

/// The final info row: the checks that were not made.
pub fn not_checked_row(n_findings: usize) -> Msg {
    lnt("LNT-000", format!("lint finished with {n_findings} finding(s). Not checked, because no tool of the bundle reports them: {}", NOT_CHECKED.join("; ")), None, None)
}

// ------------------------------------------------------------------------------------------------------------------ the run

/// The Yosys script of the lint step: the same read lines as the flow (`pack::read_sources`: `read_slang` when any design is `.sv`, else
/// `read_verilog`), with `-Weverything` for the slang reader, then `proc` and `check`. Not `opt`: after `opt` the multi-driver warning names
/// the inputs instead of the signal (probe, gs4-lint/).
pub fn lint_script(c: &Cfg) -> String {
    let src = pack::read_sources(&c.dir, &c.designs, &c.top);
    let head = format!("read_slang --top {}", c.top);
    // the read_slang line may follow read_verilog lines (N-07: Verilog files with primitives are read first)
    let src = if src.contains(&head) { src.replacen(&head, &format!("{head} -Weverything"), 1) } else { src };
    // G-10: after `check` (so its warnings are unchanged), the flattened netlist with enables and synchronous resets folded into the flip-flops
    let j = c.build.join(NETLIST).display().to_string().replace('\\', "/");
    let j = if j.contains(' ') { format!("\"{j}\"") } else { j };
    format!("{src}\nproc\ncheck\nhierarchy -top {}\nproc\nflatten\nopt_clean\nopt_dff\nopt_clean\nwrite_json {j}\n", c.top)
}

#[derive(Clone, Debug, Default)]
pub struct LintOpts { pub record: bool }

#[derive(Clone, Debug, Default)]
pub struct LintResult {
    /// findings (and the final `LNT-000` row), in order
    pub msgs: Vec<Msg>,
    /// 0 no finding of severity Error, 1 at least one Error (a reader error or a tool failure)
    pub exit: i32,
    pub run_dir: Option<PathBuf>,
    pub secs: f32,
    /// `read_slang` or `read_verilog`
    pub reader: &'static str,
}

impl LintResult {
    /// Findings by severity `(errors, important, warnings)` (the `LNT-000` row is not counted).
    pub fn counts(&self) -> (usize, usize, usize) {
        let f = || self.msgs.iter().filter(|m| m.id != "LNT-000");
        (f().filter(|m| m.sev == Sev::Error).count(), f().filter(|m| m.sev == Sev::Important).count(), f().filter(|m| m.sev == Sev::Warning).count())
    }
}

type Lines = Arc<Mutex<Vec<Line>>>;

/// Runs the lint of a project: one Yosys step (`lint`, a normal step of a run folder with its raw log and `commands.jsonl` record) and the
/// source scan. `log` receives one progress line.
pub fn run(dir: &Path, tools: &Tools, o: &LintOpts, cancel: Option<&AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<LintResult, String> {
    let proj = Project::load(dir)?;
    let cfg = Cfg::from_project(&proj, tools);
    if cfg.designs.is_empty() { return Err("the project has no design file (.v or .sv) to check".into()); }
    if cfg.top.trim().is_empty() { return Err("the project has no top module: set top=<module> in similera.proj".into()); }
    let designs: Vec<Design> = proj.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| Design { name: d.name.clone(), text: d.text.clone() }).collect();
    let uses_slang = cfg.designs.iter().any(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("sv")));
    let mut res = LintResult { reader: if uses_slang { "read_slang" } else { "read_verilog" }, ..Default::default() };
    let _ = crate::fsx::create_dir_all(&cfg.build);
    let _ = crate::fsx::remove_file(cfg.build.join(NETLIST)); // never read the netlist of an earlier run
    let ys = cfg.build.join("lint.ys");
    crate::fsx::write(&ys, lint_script(&cfg)).map_err(|e| format!("cannot write {}: {e}", ys.display()))?;
    let mut run: Option<Run> = if o.record { Run::create(dir, "Lint", &cfg.top).ok() } else { None };
    res.run_dir = run.as_ref().map(|r| r.dir.clone());
    if let Some(r) = run.as_ref() { r.save_input(&ys, None); }
    log(&format!("Lint: {} reads {} design file(s), then proc and check ...", res.reader, cfg.designs.len()));
    let buf: Lines = Arc::new(Mutex::new(vec![]));
    let make = { let b = buf.clone(); move |_e: bool| -> LineSink { let b = b.clone(); Box::new(move |t: &str, n: Option<(u32, u32)>| b.lock().unwrap().push((t.trim_end().to_string(), n))) } };
    let args = vec![ys.display().to_string()];
    let x = Exec { tool: "yosys", exe: &tools.yosys, args: &args, cwd: &cfg.dir, stdin: None, stdout_file: None, timeout: Some(Duration::from_secs(180)), cancel, low_priority: false, env: &[] };
    let r = exec::run(&mut run, &x, &make);
    res.secs = r.info.secs;
    if !r.started { if let Some(rr) = run.as_ref() { rr.finish("failed", None); } return Err(r.error.unwrap_or_else(|| "yosys did not start".into())); }
    let lines = buf.lock().unwrap().clone();
    let mut msgs = parse_yosys(&lines, &designs);
    msgs.extend(delay_findings(&designs, uses_slang));
    msgs.extend(sv_keyword_findings(&designs));
    // G-10: clock and input rules from the netlist (none when the script stopped before write_json)
    let nl = cfg.build.join(NETLIST);
    if r.info.ok {
        if let Ok(j) = crate::fsx::read_to_string(&nl) {
            let xdc = proj.get("constraints").and_then(|c| proj.docs.iter().find(|d| d.name == c)).or_else(|| proj.docs.iter().find(|d| d.kind == Kind::Constraint));
            // a .cst names no clocks: the board's clock is the target, so a missing create_clock is not a finding there
            msgs.extend(crate::lintclk::analyse(&j, &cfg.top, xdc.filter(|d| !crate::board::is_cst(&d.name)).map(|d| (d.name.as_str(), d.text.as_str()))));
        }
    }
    // a tool failure without a message of its own is still an Error
    let has_err = msgs.iter().any(|m| m.sev == Sev::Error);
    if !r.info.ok && !has_err {
        let why = if r.timed_out { "it took too long and was stopped".to_string() } else if r.cancelled { "it was cancelled".to_string() } else { format!("it exited with code {}", r.info.rc.map_or("none".to_string(), |c| c.to_string())) };
        msgs.push(Msg::generic(Sev::Error, "yosys", format!("the lint step failed: {why}"), &timeutil::now().hms(), None, None));
    }
    // G-16: the project's severity rules (severity= in similera.proj), before the exit code is decided
    crate::messages::apply_sev_rules(&crate::messages::project_rules(&proj), &mut msgs);
    if msgs.len() > MAX_FINDINGS { msgs.truncate(MAX_FINDINGS); }
    let n = msgs.len();
    msgs.push(not_checked_row(n));
    res.exit = if msgs.iter().any(|m| m.sev == Sev::Error) { 1 } else { 0 };
    res.msgs = msgs;
    if let Some(rr) = run.as_ref() { rr.finish(if res.exit == 0 { "ok" } else { "failed" }, if res.exit == 0 { None } else { rr.steps.last().map(|s| s.n) }); }
    if res.exit == 0 { runlog::prune(dir, cfg.keep_runs); }
    Ok(res)
}

// ------------------------------------------------------------------------------------------------------------------ for the GUI

/// A lint run on its own thread (the GUI's "Check Design (Lint)" action): `rx` delivers the result once, `cancel` stops the Yosys step.
pub struct LintJob { pub rx: std::sync::mpsc::Receiver<Result<LintResult, String>>, pub cancel: Arc<AtomicBool> }

pub fn start(dir: PathBuf, tools: Tools) -> LintJob {
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    crate::task::spawn(move || { let r = run(&dir, &tools, &LintOpts { record: true }, Some(&c2), &mut |_| {}); let _ = tx.send(r); });
    LintJob { rx, cancel }
}

// ------------------------------------------------------------------------------------------------------------------ N-06: check while typing

/// The folder (under the system temp folder) of the live check's copies, one subfolder per process.
pub const LIVE_DIR: &str = "similera-live";
/// Files of the project folder that are not open documents (include files, memory images) are copied up to this size.
pub const LIVE_MAX_FILE: u64 = 1 << 20;

/// The live check's own folder for this process.
pub fn live_scratch() -> PathBuf { crate::fsx::temp_dir().join(LIVE_DIR).join(crate::plat::pid().to_string()) }

/// N-06 (report 64, row E1): the lint of the text as it is in the editor, unsaved changes included. The open documents (`docs`: name,
/// text) and the project file (`proj_text`) are written to `scratch`, with the other top-level files of `proj_dir` as they are on disk;
/// the lint then runs there without a run record, so the project folder and its run history are never touched (DEC-39: only an explicit
/// action saves files). Locations stay file names (the copy has the same names); a path of the copy in a text is shown as the project's.
/// Returns the findings without the `LNT-000` row, and the seconds the run took.
pub fn run_live(proj_dir: &Path, docs: &[(String, String)], proj_text: &str, scratch: &Path, tools: &Tools, cancel: Option<&AtomicBool>) -> Result<(Vec<Msg>, f32), String> {
    let t0 = web_time::Instant::now();
    crate::fsx::create_dir_all(scratch).map_err(|e| format!("cannot create {}: {e}", scratch.display()))?;
    if let Ok(rd) = crate::fsx::read_dir(scratch) { for e in rd.flatten() { if e.path().fs_is_file() { let _ = crate::fsx::remove_file(e.path()); } } }
    if let Ok(rd) = crate::fsx::read_dir(proj_dir) {
        for e in rd.flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().to_string();
            if !p.fs_is_file() || n == "similera.proj" || docs.iter().any(|d| d.0 == n) || e.metadata().map_or(true, |m| m.len() > LIVE_MAX_FILE) { continue; }
            let _ = crate::fsx::copy(&p, scratch.join(&n));
        }
    }
    for (n, t) in docs { crate::fsx::write(scratch.join(n), t).map_err(|e| format!("cannot write the copy of {n}: {e}"))?; }
    crate::fsx::write(scratch.join("similera.proj"), proj_text).map_err(|e| format!("cannot write the copy of similera.proj: {e}"))?;
    let r = run(scratch, tools, &LintOpts { record: false }, cancel, &mut |_| {})?;
    let (sd, pd) = (scratch.display().to_string(), proj_dir.display().to_string());
    let msgs = r.msgs.into_iter().filter(|m| m.id != "LNT-000").map(|mut m| {
        m.text = m.text.replace(&sd, &pd).replace(&sd.replace('\\', "/"), &pd.replace('\\', "/"));
        m
    }).collect();
    Ok((msgs, t0.elapsed().as_secs_f32()))
}

/// A live check on its own thread: `rx` delivers the findings once.
pub struct LiveJob { pub rx: std::sync::mpsc::Receiver<Result<(Vec<Msg>, f32), String>> }

pub fn start_live(proj_dir: PathBuf, docs: Vec<(String, String)>, proj_text: String, tools: Tools) -> LiveJob {
    let (tx, rx) = std::sync::mpsc::channel();
    crate::task::spawn(move || { let r = run_live(&proj_dir, &docs, &proj_text, &live_scratch(), &tools, None); let _ = tx.send(r); });
    LiveJob { rx }
}

/// Puts the findings of a finished run into the Messages list: the findings of an earlier lint run are removed first (a new run replaces
/// them; messages of the flow steps stay). Returns how many findings (without the `LNT-000` row) were added.
pub fn replace_in(msgs: &mut Vec<Msg>, res: &LintResult) -> usize {
    msgs.retain(|m| m.tool != "lint");
    msgs.extend(res.msgs.iter().cloned());
    res.msgs.iter().filter(|m| m.id != "LNT-000").count()
}

// ------------------------------------------------------------------------------------------------------------------ command line

pub const USAGE: &str = "usage: similera-cli lint <project-dir> [--bundle <dir>] [--json]";

/// The `--json` form (format 1): the findings with id, key, severity, text, file, line and the one-line hint, and the exit code.
pub fn to_json(res: &LintResult) -> serde_json::Value {
    let v: Vec<serde_json::Value> = res.msgs.iter().map(|m| serde_json::json!({
        "id": m.id, "key": m.key, "severity": m.sev.label(), "text": m.text,
        "file": m.loc.as_ref().map(|l| l.0.clone()), "line": m.loc.as_ref().map(|l| l.1),
        "hint": crate::explain::hint_of(m),
    })).collect();
    serde_json::json!({ "format": 1, "reader": res.reader, "exit": res.exit, "findings": v })
}

/// `similera-cli lint <project-dir>`: exit 0 if no finding has severity Error (warnings only: still 0, with the summary), 1 if one has (a reader
/// error, or the tool failed), 2 usage, 3 no tool bundle.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("{USAGE}"); return 2 };
    let explicit = a.iter().position(|x| x == "--bundle").and_then(|i| a.get(i + 1)).map(PathBuf::from);
    let json = a.iter().any(|x| x == "--json");
    let Some(b) = crate::bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
    let res = match run(Path::new(dir), &Tools::from_bundle(&b), &LintOpts { record: true }, None, &mut |l| if !json { println!("{l}") }) { Ok(r) => r, Err(e) => { eprintln!("{e}"); return 1 } };
    if json {
        println!("{}", serde_json::to_string_pretty(&to_json(&res)).unwrap_or_default());
        return res.exit;
    }
    for m in &res.msgs {
        let at = m.loc.as_ref().map(|l| format!(" ({}:{})", l.0, l.1)).unwrap_or_default();
        println!("{}: [{}] {}{}", m.sev.label(), m.id, m.text, at);
        if m.id != "LNT-000" { if let Some(h) = crate::explain::hint_of(m) { println!("    hint: {h}"); } }
    }
    let (e, i, w) = res.counts();
    println!("lint: {e} error(s), {i} important, {w} warning(s) in {:.1} s ({}); not checked: {}", res.secs, res.reader, NOT_CHECKED.join("; "));
    if let Some(d) = &res.run_dir { println!("run folder: {}", d.display()); }
    res.exit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(t: &str) -> Vec<Line> { t.lines().enumerate().map(|(i, l)| (l.to_string(), Some((1u32, i as u32)))).collect() }
    fn d(name: &str, text: &str) -> Design { Design { name: name.into(), text: text.into() } }

    #[test]
    fn delay_scan_finds_numbers_and_paren_delays_not_parameter_lists() {
        let src = "module m #(parameter W = 4) (input clk, input d, output y, output reg q);\n  assign #5 y = d;\n  always @(posedge clk) q <= #1 d;\n  sub #(.W(8)) u (.a(d));\n  initial begin #10; q = 0; end\n  always @(posedge clk) #(2) q <= d;\n  // #99 comment\n  initial $display(\"#7 in a string\");\n  assign #1.5 y = d;\nendmodule\n";
        let v = scan_delays(src);
        let got: Vec<(usize, &str)> = v.iter().map(|x| (x.0, x.1.as_str())).collect();
        assert_eq!(got, vec![(2, "#5"), (3, "#1"), (5, "#10"), (6, "#(2)"), (9, "#1.5")], "{got:?}");
    }

    #[test]
    fn delay_scan_ignores_cycle_delay_and_clean_code() {
        assert!(scan_delays("module m; always @(posedge clk) a <= b; // #5\n/* #7 */ endmodule\n").is_empty());
        assert!(scan_delays("a ##2 b; m #(.X(1)) u(); module n #(parameter P=1)();\n").is_empty());
    }

    #[test]
    fn assignment_lines_find_assign_and_blocking_forms() {
        let src = "  assign q = a;\n  assign q = b;\n  assign qq = a;\n  q <= 1;\n  if (q == 1) x = 1;\n  q[1] = 0;\n";
        assert_eq!(assignment_lines(src, "q"), vec![1, 2, 4, 6]);
        assert!(assignment_lines("// assign q = a;\n", "q").is_empty());
    }

    #[test]
    fn real_outputs_become_findings_with_locations() {
        // stored real outputs of this PC (core/tests/fixtures/lint, Yosys 0.69+212): the script of `lint_script`
        let lp = parse_yosys(&lines(include_str!("../tests/fixtures/lint/lint_loop.yosys.log")), &[]);
        assert_eq!(lp.len(), 1, "{lp:?}");
        assert_eq!((lp[0].id.as_str(), lp[0].sev, lp[0].loc.clone()), ("LNT-001", Sev::Important, Some(("lint_loop.sv".into(), 5))));
        assert!(lp[0].text.contains("q depends on its own value"), "{}", lp[0].text);
        // one warning per bit is one finding
        let cs = parse_yosys(&lines(include_str!("../tests/fixtures/lint/lint_case.yosys.log")), &[]);
        let ids: Vec<&str> = cs.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["LNT-004", "LNT-001"], "{cs:?}");
        assert!(cs[1].text.contains("cs[0], cs[1]"), "{}", cs[1].text);
        assert_eq!(cs[0].loc, Some(("lint_case.sv".into(), 5)));
        let w = parse_yosys(&lines(include_str!("../tests/fixtures/lint/lint_width.yosys.log")), &[]);
        assert_eq!(w.len(), 1);
        assert_eq!((w[0].id.as_str(), w[0].loc.clone()), ("LNT-003", Some(("lint_width.sv".into(), 4))));
        let l = parse_yosys(&lines(include_str!("../tests/fixtures/lint/lint_latch.yosys.log")), &[]);
        assert_eq!(l.len(), 1, "{l:?}");
        assert_eq!((l[0].id.as_str(), l[0].loc.clone()), ("LNT-005", Some(("lint_latch.v".into(), 4))));
        assert!(l[0].text.contains("signal q"), "{}", l[0].text);
    }

    #[test]
    fn multi_driver_gets_lines_from_a_text_search() {
        let src = "module lint_multi (input logic a, input logic b, output logic q);\n  assign q = a;\n  assign q = b;\nendmodule\n";
        let m = parse_yosys(&lines(include_str!("../tests/fixtures/lint/lint_multi.yosys.log")), &[d("lint_multi.sv", src)]);
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!((m[0].id.as_str(), m[0].loc.clone()), ("LNT-002", Some(("lint_multi.sv".into(), 2))));
        assert!(m[0].text.contains("signal q") && m[0].text.contains("2, 3"), "{}", m[0].text);
        // without the sources the finding is still there, without a location
        let n = parse_yosys(&lines(include_str!("../tests/fixtures/lint/lint_multi.yosys.log")), &[]);
        assert_eq!((n.len(), n[0].loc.clone()), (1, None));
    }

    #[test]
    fn clean_design_and_mini_cpu_have_no_error_finding() {
        assert!(parse_yosys(&lines(include_str!("../tests/fixtures/lint/lint_clean.yosys.log")), &[]).is_empty());
        // MINI-CPU produces one slang warning (sign-compare), nothing of severity Error
        let m = parse_yosys(&lines(include_str!("../tests/fixtures/lint/mini_cpu.yosys.log")), &[]);
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!((m[0].id.as_str(), m[0].sev, m[0].loc.clone()), ("LNT-007", Sev::Warning, Some(("mini_debounce.sv".into(), 18))));
        assert!(m[0].text.contains("sign-compare"), "{}", m[0].text);
    }

    #[test]
    fn reader_errors_pass_through_with_their_own_ids() {
        let m = parse_yosys(&lines("delay.sv:5: ERROR: unsynthesizable timing control (ignore with '--ignore-timing')\nERROR: Design elaboration failed\n"), &[]);
        let ids: Vec<&str> = m.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, vec!["YOS-007", "YOS-001"]);
        assert!(m.iter().all(|x| x.sev == Sev::Error));
    }

    #[test]
    fn delay_rule_applies_only_when_the_flow_reads_verilog() {
        let v = d("a.v", "module a(input d, output y);\n  assign #5 y = d;\nendmodule\n");
        let tb = d("tb_a.v", "module tb_a;\n  initial #10 $finish;\nendmodule\n");
        let f = delay_findings(&[v.clone()], false);
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].id.as_str(), f[0].sev, f[0].loc.clone()), ("LNT-006", Sev::Important, Some(("a.v".into(), 2))));
        // a SystemVerilog design in the project: the slang reader reads the .v files too and rejects the delay itself (YOS-007)
        assert!(delay_findings(&[v], true).is_empty());
        // `.sv` files are not scanned by this rule
        assert!(delay_findings(&[d("b.sv", "module b; assign #5 y = d; endmodule\n")], false).is_empty());
        let _ = tb;
    }

    #[test]
    fn script_inserts_weverything_for_slang_only() {
        let mk = |files: &[&str]| Cfg { designs: files.iter().map(PathBuf::from).collect(), top: "top".into(), ..cfg_stub() };
        let tail = "hierarchy -top top\nproc\nflatten\nopt_clean\nopt_dff\nopt_clean\nwrite_json lint_netlist.json\n";
        assert_eq!(lint_script(&mk(&["a.sv", "b.v"])), format!("read_slang --top top -Weverything a.sv b.v\nproc\ncheck\n{tail}"));
        assert_eq!(lint_script(&mk(&["a.v", "b.v"])), format!("read_verilog a.v\nread_verilog b.v\nproc\ncheck\n{tail}"));
    }

    fn cfg_stub() -> Cfg {
        let p = PathBuf::new();
        Cfg { dir: p.clone(), build: p.clone(), top: String::new(), part: String::new(), designs: vec![], sims: vec![], sim_top: None, xdc: None, yosys: p.clone(), iverilog: p.clone(), vvp: p.clone(), nextpnr: p.clone(), fpga_as: p.clone(), chipdb: p.clone(), prjxray: p, freq: 100.0, vwf_tb: None, record: false, keep_runs: 20, verbosity: crate::verbosity::Level::Normal, pack: None, pack_err: None, sim_limits: Default::default(), timing_allow_fail: false, pnr_fast: false, sim_wall: false}
    }

    #[test]
    fn a_new_lint_run_replaces_the_old_findings_and_keeps_flow_messages() {
        let flow = Msg::status(Sev::Info, "flow", "Run Synthesis started".into(), "t");
        let old = lnt("LNT-003", "old".into(), None, None);
        let mut v = vec![flow.clone(), old, lnt("LNT-000", "old row".into(), None, None)];
        let res = LintResult { msgs: vec![lnt("LNT-004", "new".into(), None, None), not_checked_row(1)], ..Default::default() };
        assert_eq!(replace_in(&mut v, &res), 1);
        let ids: Vec<&str> = v.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["FLW-000", "LNT-004", "LNT-000"]);
        assert_eq!(v[1].text, "new");
    }

    #[test]
    fn json_form_has_the_fields_of_a_finding() {
        let mut m = lnt("LNT-001", "x".into(), Some(("a.sv".into(), 5)), None);
        m.sev = Sev::Important;
        let r = LintResult { msgs: vec![m, not_checked_row(1)], exit: 0, reader: "read_slang", ..Default::default() };
        let j = to_json(&r);
        assert_eq!((j["format"].as_u64(), j["reader"].as_str(), j["exit"].as_i64()), (Some(1), Some("read_slang"), Some(0)));
        let f = &j["findings"][0];
        assert_eq!((f["id"].as_str(), f["severity"].as_str(), f["file"].as_str(), f["line"].as_u64()), (Some("LNT-001"), Some("Important warning"), Some("a.sv"), Some(5)));
        assert!(f["hint"].as_str().unwrap().contains("default"), "{f}");
        assert!(j["findings"][1]["file"].is_null() && j["findings"][1]["id"] == "LNT-000");
        assert_eq!(r.counts(), (0, 1, 0));
    }

    #[test]
    fn every_row_has_a_unique_id_and_the_not_checked_row_names_the_gaps() {
        let mut ids: Vec<&str> = LNT_ROWS.iter().map(|r| r.0).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), LNT_ROWS.len());
        let m = not_checked_row(3);
        assert!(m.text.contains("always_ff") && m.text.contains("unused signals") && m.text.contains("3 finding"));
        assert_eq!(m.sev, Sev::Info);
    }
}

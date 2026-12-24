// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Testbench run checks (report 64, G-01..G-03): the time and size limit of a simulation run, the pass/fail summary of a testbench run, and the
// check of `$readmemh` / `$readmemb` file names before the run.
//
// Icarus Verilog / vvp output this module reads, measured with the bundled vvp (rc3 bundle, 2026-12-08, fixture
// core/tests/fixtures/simcheck/vvp-runtime.txt):
//   ERROR: t1.sv:5: $readmemh: Unable to open nofile.hex for reading.
//   ERROR: t1.sv:7: value was 2, expected 3          ($error; the next line is "       Time: 5  Scope: t1")
//   ERROR: t1.sv:9:                                  (a failed `assert` without an else branch)
//   WARNING: t1.sv:10: just a warning                ($warning)
//   FATAL: t2.sv:1: fatal here                       ($fatal; vvp exits with code 1)
//   t1.sv:12: $finish called at 10 (1s)              ($finish: ticks of the simulation precision shown in brackets)
// A run with stdin closed treats `$stop` as a pause and continues; a run that never calls `$finish` and keeps an event scheduled (a free
// running clock) never ends by itself, and its dump file grows (a 1-counter design wrote 144 MB of VCD in 10 s, measured).
use crate::fsx::PathExt as _;
use crate::messages::{find_loc, Msg, Sev};
use crate::project::Project;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Default time limit of one simulation run (project key `sim_timeout_s`, 0 = no limit; `similera-cli simulate --sim-timeout <s>`).
pub const DEFAULT_SIM_TIMEOUT_S: u64 = 60;
/// Default cap of the simulation dump file (project key `sim_vcd_cap_mb`): 1 GiB since beta.2 (author 2026-12-19; S3 of the book HDL dual run:
/// a legitimate long testbench writes 647 MB). The netlist and board simulations keep their 200 MiB (DEC-28).
pub const DEFAULT_SIM_VCD_CAP: u64 = 1024 * 1024 * 1024;

/// The limits of a simulation run: wall-clock time (None = no limit) and dump-file size in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits { pub timeout: Option<Duration>, pub vcd_cap: u64 }

impl Default for Limits { fn default() -> Limits { Limits { timeout: Some(Duration::from_secs(DEFAULT_SIM_TIMEOUT_S)), vcd_cap: DEFAULT_SIM_VCD_CAP } } }

impl Limits {
    /// The project's limits: `sim_timeout_s` (seconds, 0 = none) and `sim_vcd_cap_mb` (MiB, 0 = none); `fallback_s` is the time limit when the project
    /// has no key (the GUI's Settings > Flow value, or the default).
    pub fn from_project(p: &Project, fallback_s: u64) -> Limits {
        let secs = p.get("sim_timeout_s").and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(fallback_s);
        let cap_mb = p.get("sim_vcd_cap_mb").and_then(|v| v.trim().parse::<u64>().ok());
        Limits { timeout: if secs == 0 { None } else { Some(Duration::from_secs(secs)) }, vcd_cap: match cap_mb { Some(0) => u64::MAX, Some(mb) => mb * 1024 * 1024, None => DEFAULT_SIM_VCD_CAP } }
    }
}

/// Why a simulation run was stopped by the program (not by the user).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stopped { Time(u64), Size(u64) }

/// `ICV-003`: the run was stopped by the time or size limit. `sim_time` is the simulated time of the last `Time:` line seen, if any.
pub fn stopped_msg(why: Stopped, t: &str) -> Msg {
    let text = match why {
        Stopped::Time(s) => format!("the simulation was stopped after {s} s without reaching $finish: the testbench probably has no $finish, or a clock keeps it running. Add $finish at the end of the stimulus (or raise the limit: project key sim_timeout_s, 0 = no limit)"),
        Stopped::Size(b) => format!("the simulation was stopped because its dump file passed {} MB without reaching $finish: the testbench probably has no $finish. Add $finish at the end of the stimulus (or raise the cap: project key sim_vcd_cap_mb)", b / (1024 * 1024)),
    };
    let key = match why { Stopped::Time(_) => "sim-timeout", Stopped::Size(_) => "sim-dump-cap" };
    Msg { id: "ICV-003".into(), key: key.into(), sev: Sev::Error, tool: "vvp".into(), text, t: t.into(), loc: None, col: None, log_ref: None }
}

/// One failure the testbench reported: file, line and text (from `ERROR:` / `FATAL:` lines, or a `FAIL` line without a location).
#[derive(Clone, Debug, PartialEq)]
pub struct Failure { pub loc: Option<(String, usize)>, pub text: String, pub time: Option<String> }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// `$error` and failed `assert` lines (runtime `ERROR:` lines other than file-open errors)
    pub errors: Vec<Failure>,
    /// a `$fatal` line
    pub fatal: Option<Failure>,
    /// `$readmemh` / `$readmemb` could not open its file
    pub readmem: Vec<Failure>,
    pub warnings: usize,
    /// lines the testbench printed that start with FAIL, FAILED, MISMATCH or ERROR (its own words, not the simulator's)
    pub fail_lines: Vec<Failure>,
    /// lines that start with PASS, PASSED or OK
    pub pass_lines: usize,
    /// `TB RESULT: PASS` / `FAIL` (the convention of SIMILERA's examples), with the text after it
    pub tb_result: Option<(bool, String)>,
    /// the simulated time of `$finish` (for example `10 ns`); None if the run ended without `$finish`
    pub finish: Option<String>,
    /// the simulation precision in femtoseconds, from the `$finish` line (`(1ps)`): the unit of the `Time:` lines
    pub unit_fs: Option<u128>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict { Pass, Fail, NoChecks }

impl Summary {
    pub fn verdict(&self) -> Verdict {
        let failed = !self.errors.is_empty() || self.fatal.is_some() || !self.readmem.is_empty() || !self.fail_lines.is_empty() || self.tb_result.as_ref().map_or(false, |r| !r.0);
        if failed { Verdict::Fail } else if self.pass_lines > 0 || self.tb_result.as_ref().map_or(false, |r| r.0) { Verdict::Pass } else { Verdict::NoChecks }
    }
    /// The first failure to open when the summary is clicked (a located one first).
    pub fn first_failure(&self) -> Option<&Failure> {
        let all = self.fatal.iter().chain(self.readmem.iter()).chain(self.errors.iter()).chain(self.fail_lines.iter());
        let v: Vec<&Failure> = all.collect();
        v.iter().copied().find(|f| f.loc.is_some()).or(v.first().copied())
    }
}

/// The word at the start of a line, up to the first character that is not a letter, digit or `_` (`PASS: 10` -> `PASS`; `fail_count=0` -> `FAIL_COUNT`).
fn lead_word(l: &str) -> String { l.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>().to_ascii_uppercase() }

/// `$finish called at 10 (1ps)` -> `10 ps`; `at 5000 (1ps)` -> `5 ns`; `at 3 (10ns)` -> `30 ns`.
/// The precision in femtoseconds named in a `$finish called at N (unit)` line.
pub fn finish_unit_fs(line: &str) -> Option<u128> {
    let i = line.find("$finish called at ")?;
    let unit = line[i..].split('(').nth(1)?.split(')').next()?.trim();
    let digits: String = unit.chars().take_while(|c| c.is_ascii_digit()).collect();
    let mult: u128 = digits.parse().ok()?;
    let fs_per: u128 = match &unit[digits.len()..] { "s" => 1_000_000_000_000_000, "ms" => 1_000_000_000_000, "us" => 1_000_000_000, "ns" => 1_000_000, "ps" => 1_000, "fs" => 1, _ => return None };
    Some(mult * fs_per)
}

pub fn finish_time(line: &str) -> Option<String> {
    let i = line.find("$finish called at ")?;
    let rest = &line[i + "$finish called at ".len()..];
    let ticks: u128 = rest.split_whitespace().next()?.parse().ok()?;
    let unit = rest.split('(').nth(1)?.split(')').next()?.trim();
    let digits: String = unit.chars().take_while(|c| c.is_ascii_digit()).collect();
    let mult: u128 = digits.parse().ok()?;
    let fs_per: u128 = match &unit[digits.len()..] { "s" => 1_000_000_000_000_000, "ms" => 1_000_000_000_000, "us" => 1_000_000_000, "ns" => 1_000_000, "ps" => 1_000, "fs" => 1, _ => return None };
    Some(fmt_fs(ticks * mult * fs_per))
}

fn fmt_fs(fs: u128) -> String {
    for (div, name) in [(1_000_000_000_000_000u128, "s"), (1_000_000_000_000, "ms"), (1_000_000_000, "us"), (1_000_000, "ns"), (1_000, "ps")] {
        if fs >= div {
            let whole = fs / div; let frac = fs % div;
            if frac == 0 { return format!("{whole} {name}"); }
            let f = format!("{:.3}", fs as f64 / div as f64);
            return format!("{} {name}", f.trim_end_matches('0').trim_end_matches('.'));
        }
    }
    format!("{fs} fs")
}

/// Reads the output lines of one vvp run (stdout and stderr in order).
pub fn summarize(lines: &[String]) -> Summary {
    let mut s = Summary::default();
    let mut pending_time: Option<usize> = None; // index into `order` of the failure the next "Time:" line belongs to
    let mut order: Vec<(u8, usize)> = vec![];
    for raw in lines {
        let l = raw.trim();
        if l.is_empty() { continue; }
        // "       Time: 5  Scope: t1" follows an ERROR/WARNING/FATAL line
        if let Some(rest) = l.strip_prefix("Time:") {
            if let Some(k) = pending_time.take() {
                let tm = rest.split_whitespace().next().map(|x| x.to_string());
                let (kind, i) = order[k];
                match kind { 0 => s.errors[i].time = tm, 1 => { if let Some(f) = s.fatal.as_mut() { f.time = tm } }, _ => {} }
            }
            continue;
        }
        pending_time = None;
        if let Some(rest) = l.strip_prefix("ERROR:") {
            let text = rest.trim().to_string();
            let f = Failure { loc: find_loc(rest), text: strip_loc(&text), time: None };
            if text.contains("$readmem") && text.contains("Unable to open") { s.readmem.push(f); }
            else { s.errors.push(f); order.push((0, s.errors.len() - 1)); pending_time = Some(order.len() - 1); }
            continue;
        }
        if let Some(rest) = l.strip_prefix("FATAL:") {
            let text = rest.trim().to_string();
            s.fatal = Some(Failure { loc: find_loc(rest), text: strip_loc(&text), time: None });
            order.push((1, 0)); pending_time = Some(order.len() - 1);
            continue;
        }
        if l.starts_with("WARNING:") { s.warnings += 1; continue; }
        if let Some(t) = finish_time(l) { s.finish = Some(t); s.unit_fs = finish_unit_fs(l); continue; }
        if let Some(i) = l.find("TB RESULT:") {
            let r = l[i + "TB RESULT:".len()..].trim();
            if r.starts_with("PASS") { s.tb_result = Some((true, r.to_string())); } else if r.starts_with("FAIL") { s.tb_result = Some((false, r.to_string())); }
            continue;
        }
        match lead_word(l).as_str() {
            "FAIL" | "FAILED" | "MISMATCH" | "ERROR" => s.fail_lines.push(Failure { loc: find_loc(l), text: l.to_string(), time: None }),
            "PASS" | "PASSED" | "OK" => s.pass_lines += 1,
            _ => {}
        }
    }
    s
}

/// `t1.sv:7: value was 2` -> `value was 2` (the location is kept apart in `Failure.loc`).
fn strip_loc(text: &str) -> String {
    match find_loc(text) {
        Some((f, n)) => {
            let pat = format!("{f}:{n}:");
            match text.find(&pat) { Some(i) => { let t = text[i + pat.len()..].trim(); if t.is_empty() { "assertion failed".into() } else { t.to_string() } } None => text.to_string() }
        }
        None => text.to_string(),
    }
}

/// `ICV-004`: the one-line summary of a testbench run (keys `tb-summary-pass`, `tb-summary-fail`, `tb-summary-none`). Its location is the first
/// failure's, so a click opens it.
pub fn summary_msg(s: &Summary, t: &str) -> Msg {
    let end = match &s.finish { Some(x) => format!("$finish at {x}"), None => "ended without $finish".to_string() };
    let (key, sev, text) = match s.verdict() {
        Verdict::Pass => {
            let what = match &s.tb_result { Some((true, r)) => format!("TB RESULT {r}"), _ => format!("{} PASS line(s), no failures", s.pass_lines) };
            ("tb-summary-pass", Sev::Info, format!("Testbench PASSED: {what}; {end}"))
        }
        Verdict::Fail => {
            let mut parts = vec![];
            if s.fatal.is_some() { parts.push("$fatal".to_string()); }
            if !s.errors.is_empty() { parts.push(format!("{} $error/assert", s.errors.len())); }
            if !s.readmem.is_empty() { parts.push(format!("{} memory file(s) not found", s.readmem.len())); }
            if !s.fail_lines.is_empty() { parts.push(format!("{} FAIL line(s)", s.fail_lines.len())); }
            if let Some((false, r)) = &s.tb_result { parts.push(format!("TB RESULT {r}")); }
            let first = s.first_failure().map(|f| {
                let at = f.loc.as_ref().map_or(String::new(), |(file, n)| format!("{file}:{n}: "));
                let tm = f.time.as_ref().map_or(String::new(), |x| match (x.parse::<u128>().ok(), s.unit_fs) { (Some(n), Some(u)) => format!(" (at {})", fmt_fs(n * u)), _ => format!(" (time {x})") });
                format!("; first: {at}{}{tm}", f.text.trim_end_matches('.'))
            }).unwrap_or_default();
            ("tb-summary-fail", Sev::Important, format!("Testbench FAILED: {}{first}; {end}", parts.join(", ")))
        }
        Verdict::NoChecks => ("tb-summary-none", Sev::Info, format!("Testbench ran with no checks: no $error, assert, PASS/FAIL line or TB RESULT: PASS/FAIL was printed; {end}")),
    };
    let loc = s.first_failure().and_then(|f| f.loc.clone());
    Msg { id: "ICV-004".into(), key: key.into(), sev, tool: "vvp".into(), text, t: t.into(), loc, col: None, log_ref: None }
}

/// `$readmemh("name", ...)` / `$readmemb("name", ...)` with a literal file name: (1-based line, name). Comments are skipped.
pub fn readmem_refs(text: &str) -> Vec<(usize, String)> {
    let clean = crate::simnet::strip_comments(text);
    let mut out = vec![];
    for (i, l) in clean.lines().enumerate() {
        let mut from = 0;
        while let Some(p) = l[from..].find("$readmem") {
            let at = from + p + "$readmem".len();
            let rest = &l[at..];
            if rest.starts_with('h') || rest.starts_with('b') {
                let r = rest[1..].trim_start();
                if let Some(r) = r.strip_prefix('(') { let r = r.trim_start(); if let Some(r) = r.strip_prefix('"') { if let Some(e) = r.find('"') { out.push((i + 1, r[..e].to_string())); } } }
            }
            from = at;
        }
    }
    out
}

/// Files under `root` named `name` (case-insensitive), skipping `build`, `runs` and hidden folders, at most 4 levels deep; paths relative to `root`.
fn find_named(root: &Path, name: &str) -> Vec<PathBuf> {
    fn walk(root: &Path, d: &Path, name: &str, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = crate::fsx::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let fname = e.file_name().to_string_lossy().to_string();
            if p.fs_is_dir() {
                if depth < 4 && !fname.starts_with('.') && !["build", "runs"].iter().any(|x| fname.eq_ignore_ascii_case(x)) { walk(root, &p, name, depth + 1, out); }
            } else if fname.eq_ignore_ascii_case(name) {
                if let Ok(r) = p.strip_prefix(root) { out.push(r.to_path_buf()); }
            }
        }
    }
    let mut out = vec![];
    walk(root, root, name, 0, &mut out);
    out.sort();
    out
}

/// `ICV-006`: each literal `$readmemh`/`$readmemb` file name of `sources` that the simulator will not find. vvp runs in the project folder `dir`,
/// so a relative name is looked up from there. The message says where a file of that name is, if one is in the project.
pub fn readmem_precheck(dir: &Path, sources: &[PathBuf], t: &str) -> Vec<Msg> {
    let mut out = vec![];
    for src in sources {
        let Ok(text) = crate::fsx::read_to_string(src) else { continue };
        let sname = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        for (line, name) in readmem_refs(&text) {
            let p = Path::new(&name);
            let full = if p.is_absolute() { p.to_path_buf() } else { dir.join(p) };
            if full.fs_is_file() { continue; }
            let base = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| name.clone());
            let found = find_named(dir, &base);
            let fwd = |x: &Path| x.display().to_string().replace('\\', "/");
            let hint = match found.as_slice() {
                [] => format!("no file named {base} is in the project folder: add it, or check the spelling"),
                [one] => format!("a file of that name is at {}: write \"{}\" in the source, or move the file to the project folder", fwd(one), fwd(one)),
                many => format!("files of that name are at {}: write the path of the one you mean", many.iter().map(|x| fwd(x)).collect::<Vec<_>>().join(", ")),
            };
            let text = format!("{sname}:{line}: memory file \"{name}\" will not be found: the simulator looks for it relative to the project folder; {hint}");
            out.push(Msg { id: "ICV-006".into(), key: "readmem-missing".into(), sev: Sev::Error, tool: "flow".into(), text, t: t.into(), loc: Some((sname.clone(), line)), col: None, log_ref: None });
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ S14: SystemVerilog keywords used as names

/// SystemVerilog keywords that are not Verilog-2005 keywords. Each one, written as `module t; wire <word>; endmodule` in a `.v` file, fails with
/// the bundled iverilog `-g2012` (exit 2) and, except `logic`, compiles with `-g2005` (measured 2026-12-16, Icarus Verilog 14.0 (devel)
/// s20260301-531-g633cc63a1 of the 2026-12-13b bundle; `logic` fails with both). The program compiles `.v` files with `-g2012` too, because
/// instructor `.v` files use SystemVerilog syntax, so a Verilog-2001 name such as `sequence` is a syntax error.
pub const SV_KEYWORDS: &[&str] = &[
    "accept_on", "alias", "always_comb", "always_ff", "always_latch", "assert", "assume", "before", "bind", "bins", "binsof", "bit", "break", "byte",
    "chandle", "checker", "class", "clocking", "const", "constraint", "context", "continue", "cover", "covergroup", "coverpoint", "cross", "dist", "do",
    "endchecker", "endclass", "endclocking", "endgroup", "endinterface", "endpackage", "endprogram", "endproperty", "endsequence", "enum", "eventually",
    "expect", "export", "extends", "extern", "final", "first_match", "foreach", "forkjoin", "global", "iff", "ignore_bins", "illegal_bins", "implements",
    "implies", "import", "inside", "int", "interconnect", "interface", "intersect", "join_any", "join_none", "let", "local", "logic", "longint",
    "matches", "modport", "nettype", "new", "nexttime", "null", "package", "packed", "priority", "program", "property", "protected", "pure", "rand",
    "randc", "randcase", "randsequence", "ref", "reject_on", "restrict", "return", "s_always", "s_eventually", "s_nexttime", "s_until",
    "s_until_with", "sequence", "shortint", "shortreal", "soft", "solve", "static", "string", "strong", "struct", "super", "sync_accept_on",
    "sync_reject_on", "tagged", "this", "throughout", "timeprecision", "timeunit", "type", "typedef", "union", "unique", "unique0", "until",
    "until_with", "untyped", "var", "virtual", "void", "wait_order", "weak", "wildcard", "with", "within",
];

/// Keywords that name a type: followed by `[` they are the type of a declaration (`output logic [3:0] q`), not a name.
const SV_TYPE_WORDS: &[&str] = &["logic", "bit", "byte", "int", "shortint", "longint", "var", "string", "chandle", "shortreal", "void", "enum", "struct", "union", "type", "const", "static"];

/// Tokens of comment-free Verilog with their lines: identifiers (with `$`) and single punctuation characters; string literals are skipped.
fn tokens(text: &str) -> Vec<(usize, String)> {
    let c: Vec<char> = crate::simnet::strip_comments(text).chars().collect();
    let (mut out, mut line, mut i) = (vec![], 1usize, 0usize);
    while i < c.len() {
        let ch = c[i];
        if ch == '\n' { line += 1; i += 1; }
        else if ch.is_whitespace() { i += 1; }
        else if ch == '"' { i += 1; while i < c.len() && c[i] != '"' && c[i] != '\n' { if c[i] == '\\' { i += 1; } i += 1; } i += 1; }
        else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
            let st = i;
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_' || c[i] == '$') { i += 1; }
            out.push((line, c[st..i].iter().collect()));
        } else { out.push((line, ch.to_string())); i += 1; }
    }
    out
}

/// (line, word) of each SystemVerilog keyword of `text` that is used as a name: a module, port, signal or parameter name, or a named port
/// connection (`.final(x)`). The word must stand where a name stands: after `module`, a direction, a net or variable keyword, `,`, `]`, `.` or
/// `(`, and before `;`, `,`, `=`, `)`, `(`, `#` or `[` (a type keyword before `[` is a type: `output logic [3:0] q`).
pub fn sv_keyword_names(text: &str) -> Vec<(usize, String)> {
    const PREV: &[&str] = &["module", "macromodule", "input", "output", "inout", "wire", "reg", "integer", "real", "time", "parameter", "localparam", "genvar", "event", "tri", "supply0", "supply1", ",", "]", ".", "("];
    const NEXT: &[&str] = &[";", ",", "=", ")", "(", "#", "["];
    let t = tokens(text);
    let mut out: Vec<(usize, String)> = vec![];
    for k in 1..t.len() {
        let w = t[k].1.as_str();
        if !SV_KEYWORDS.contains(&w) || !PREV.contains(&t[k - 1].1.as_str()) { continue; }
        let next = t.get(k + 1).map_or(";", |x| x.1.as_str());
        if !NEXT.contains(&next) || (next == "[" && SV_TYPE_WORDS.contains(&w)) { continue; }
        if !out.iter().any(|o| o.0 == t[k].0 && o.1 == w) { out.push((t[k].0, w.to_string())); }
    }
    out
}

/// `ICV-022`: after a failed compile, each SystemVerilog keyword used as a name in the compiled files (`files`: name, text), at most 8.
pub fn sv_keyword_msgs(files: &[(String, String)], t: &str) -> Vec<Msg> {
    let mut out = vec![];
    for (name, text) in files {
        for (line, w) in sv_keyword_names(text) {
            let msg = format!("`{w}` is a SystemVerilog keyword; rename it here and wherever it is used. SIMILERA compiles .v and .sv files as SystemVerilog (iverilog -g2012), so `{w}` cannot be the name of a module, port or signal");
            out.push(Msg { id: "ICV-022".into(), key: "sv-keyword-name".into(), sev: Sev::Important, tool: "iverilog".into(), text: msg, t: t.into(), loc: Some((name.clone(), line)), col: None, log_ref: None });
        }
    }
    out.truncate(8);
    out
}

// --------------------------------------------------------------------------------------- S6: declaration initialisers make no event at time 0

/// (line, name) of each variable given a value in its declaration (`reg rst = 1;`, `logic [3:0] bcd = 0, x;`) at the start of a statement.
/// Names that toggle themselves (`clk = ~clk`, a clock) are left out: a clock changes, so it is not the reason for an x.
pub fn decl_initialisers(text: &str) -> Vec<(usize, String)> {
    let t = tokens(text);
    let mut out = vec![];
    let mut k = 0;
    let stmt_start = |k: usize| k == 0 || matches!(t[k - 1].1.as_str(), ";" | "begin" | "end");
    while k < t.len() {
        if matches!(t[k].1.as_str(), "reg" | "logic" | "bit" | "integer" | "int" | "byte") && stmt_start(k) {
            // the declaration up to `;`: names followed by `=` at bracket depth 0
            let mut d = 0i32; let mut j = k + 1;
            while j < t.len() && !(t[j].1 == ";" && d == 0) {
                match t[j].1.as_str() { "[" | "(" | "{" => d += 1, "]" | ")" | "}" => d -= 1, "=" if d == 0 => { let n = &t[j - 1]; if n.1.chars().next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_') { out.push((n.0, n.1.clone())); } } _ => {} }
                j += 1;
            }
            k = j;
        }
        k += 1;
    }
    // a name assigned its own inverse is a clock
    let toggles = |n: &str| t.windows(4).any(|w| w[0].1 == n && (w[1].1 == "=" || w[1].1 == "<") && (w[2].1 == "~" || w[2].1 == "!") && w[3].1 == n)
        || t.windows(5).any(|w| w[0].1 == n && w[1].1 == "<" && w[2].1 == "=" && (w[3].1 == "~" || w[3].1 == "!") && w[4].1 == n);
    out.retain(|(_, n)| !toggles(n));
    out
}

/// Lines of `always @(*)`, `always @*` and `always @(a or b)` / `always @(a, b)` (level-sensitive: no `posedge`/`negedge`). `always_comb` is not
/// one: SystemVerilog runs it once at time 0.
pub fn level_sensitive_always(text: &str) -> Vec<usize> {
    let t = tokens(text);
    let mut out = vec![];
    for k in 0..t.len() {
        if t[k].1 != "always" || t.get(k + 1).map_or(true, |x| x.1 != "@") { continue; }
        match t.get(k + 2).map(|x| x.1.as_str()) {
            Some("*") => out.push(t[k].0),
            Some("(") => {
                let mut j = k + 3; let mut d = 1; let mut edge = false;
                while j < t.len() && d > 0 { match t[j].1.as_str() { "(" => d += 1, ")" => d -= 1, "posedge" | "negedge" => edge = true, _ => {} } j += 1; }
                if !edge { out.push(t[k].0); }
            }
            _ => {}
        }
    }
    out
}

/// `ICV-023` (Info, after a simulation run): when the simulated files give a variable its value in its declaration and also hold a
/// level-sensitive `always` block, the block's outputs may read x from 0 ns: with `-g2012` such an initial value is set before the simulation
/// starts and is no value change, so the block first runs when one of its inputs changes (error log S6, measured on Exp04/Exp05 benches).
pub fn init_no_event_msg(files: &[(String, String)], t: &str) -> Option<Msg> {
    let inits: Vec<(String, usize, String)> = files.iter().flat_map(|(f, x)| decl_initialisers(x).into_iter().map(move |(l, n)| (f.clone(), l, n))).collect();
    let (f, l, n) = inits.first()?.clone();
    let (af, al) = files.iter().find_map(|(f, x)| level_sensitive_always(x).first().map(|l| (f.clone(), *l)))?;
    let more = if inits.len() > 1 { format!(" (and {} more)", inits.len() - 1) } else { String::new() };
    let text = format!("`{n}`{more} gets its value in its declaration ({f}:{l}). That sets the value before the simulation starts and is no change at 0 ns, so an always @(*) block (first at {af}:{al}) runs only when one of its inputs first changes: its outputs may show x from 0 ns until then. This is how the simulator works, not a fault of the design; to see values from the start, change the inputs in an initial block after a delay (for example #1)");
    Some(Msg { id: "ICV-023".into(), key: "init-no-event".into(), sev: Sev::Info, tool: "flow".into(), text, t: t.into(), loc: Some((f, l)), col: None, log_ref: None })
}

/// Every (id, key) this module raises outside the pattern table (`messages::known_keys` adds these for the explanation check).
pub const KEYS: &[(&str, &str)] = &[
    ("ICV-003", "sim-timeout"), ("ICV-003", "sim-dump-cap"),
    ("ICV-004", "tb-summary-pass"), ("ICV-004", "tb-summary-fail"), ("ICV-004", "tb-summary-none"),
    ("ICV-006", "readmem-missing"),
    ("ICV-022", "sv-keyword-name"), ("ICV-023", "init-no-event"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> { s.lines().map(|l| l.to_string()).collect() }

    /// The measured vvp output (fixture) of a testbench with two missing memory files, an $error, an assert with and one without a message,
    /// a $warning, a FAIL line and $finish.
    fn measured() -> Vec<String> { lines(include_str!("../tests/fixtures/simcheck/vvp-runtime.txt")) }

    #[test]
    fn the_measured_icarus_output_gives_a_fail_with_every_kind_counted() {
        let s = summarize(&measured());
        assert_eq!(s.readmem.len(), 2, "{s:?}");
        assert_eq!(s.errors.len(), 3, "$error, assert with message, assert without: {s:?}");
        assert_eq!(s.errors[0].loc, Some(("t1.sv".into(), 7)));
        assert_eq!(s.errors[0].text, "value was 2, expected 3");
        assert_eq!(s.errors[0].time.as_deref(), Some("5"));
        assert_eq!(s.errors[2].text, "assertion failed", "an assert without a message");
        assert_eq!(s.warnings, 1);
        assert_eq!(s.fail_lines.len(), 1);
        assert_eq!(s.finish.as_deref(), Some("10 s"), "`$finish called at 10 (1s)`");
        assert_eq!(s.verdict(), Verdict::Fail);
        let m = summary_msg(&s, "00:00:00");
        assert_eq!((m.id.as_str(), m.key.as_str(), m.sev), ("ICV-004", "tb-summary-fail", Sev::Important));
        assert!(m.text.contains("3 $error/assert") && m.text.contains("2 memory file(s) not found") && m.text.contains("1 FAIL line(s)"), "{}", m.text);
        assert_eq!(m.loc, Some(("t1.sv".into(), 5)), "the click opens the first located failure (the missing memory file)");
    }

    #[test]
    fn fatal_is_a_fail_and_keeps_its_time() {
        let s = summarize(&lines("FATAL: t2.sv:1: fatal here\n       Time: 3  Scope: t2\n"));
        assert_eq!(s.fatal.as_ref().map(|f| (f.text.as_str(), f.time.as_deref())), Some(("fatal here", Some("3"))));
        assert_eq!(s.verdict(), Verdict::Fail);
        assert!(summary_msg(&s, "").text.contains("ended without $finish"));
    }

    #[test]
    fn pass_needs_an_explicit_pass_and_no_failure() {
        let pass = summarize(&lines("TB RESULT: PASS (653 checks)\ntb.sv:40: $finish called at 5000 (1ps)\n"));
        assert_eq!(pass.verdict(), Verdict::Pass);
        let m = summary_msg(&pass, "");
        assert_eq!((m.key.as_str(), m.sev), ("tb-summary-pass", Sev::Info));
        assert!(m.text.contains("TB RESULT PASS (653 checks)") && m.text.contains("$finish at 5 ns"), "{}", m.text);
        assert_eq!(summarize(&lines("PASS: test 1\nPassed test 2\n")).verdict(), Verdict::Pass);
        // a PASS line next to a FAIL line is a fail
        assert_eq!(summarize(&lines("PASS: test 1\nFAIL: test 2\n")).verdict(), Verdict::Fail);
        assert_eq!(summarize(&lines("TB RESULT: FAIL (3 errors)\n")).verdict(), Verdict::Fail);
    }

    #[test]
    fn a_run_with_no_check_says_so_and_words_inside_a_line_do_not_count() {
        let s = summarize(&lines("count = 3\nno failures here, all passed\nfail_count=0\ntb.sv:9: $finish called at 3 (10ns)\n"));
        assert_eq!(s.verdict(), Verdict::NoChecks, "{s:?}");
        let m = summary_msg(&s, "");
        assert_eq!(m.key, "tb-summary-none");
        assert!(m.text.contains("$finish at 30 ns"), "{}", m.text);
        assert!(m.loc.is_none());
    }

    #[test]
    fn finish_times_are_shown_in_a_readable_unit() {
        assert_eq!(finish_time("t.sv:1: $finish called at 10 (1ps)").as_deref(), Some("10 ps"));
        assert_eq!(finish_time("t.sv:1: $finish called at 12500 (1ps)").as_deref(), Some("12.5 ns"));
        assert_eq!(finish_time("t.sv:1: $finish called at 3 (100ns)").as_deref(), Some("300 ns"));
        assert_eq!(finish_time("t.sv:1: $finish called at 2000000 (1ns)").as_deref(), Some("2 ms"));
        assert_eq!(finish_time("no finish here"), None);
        // a failure's Time: is in the precision unit of the $finish line
        let s = summarize(&["ERROR: tb.sv:29: s is 1, expected 0".to_string(), "       Time: 10000  Scope: tb".to_string(), "tb.sv:40: $finish called at 110000 (1ps)".to_string()]);
        assert!(summary_msg(&s, "").text.contains("first: tb.sv:29: s is 1, expected 0 (at 10 ns); $finish at 110 ns"), "{}", summary_msg(&s, "").text);
    }

    #[test]
    fn readmem_names_are_found_outside_comments() {
        let t = "module m;\n  initial $readmemh(\"prog.hex\", rom); // $readmemh(\"not_this.hex\", x)\n  /* $readmemb(\"nor_this.mem\", y); */\n  initial $readmemb ( \"data/ram.mem\" , ram);\n  initial $readmemh(fname, rom2);\nendmodule\n";
        assert_eq!(readmem_refs(t), vec![(2, "prog.hex".to_string()), (4, "data/ram.mem".to_string())]);
    }

    #[test]
    fn the_precheck_names_the_missing_file_and_where_a_file_of_that_name_is() {
        let d = crate::fsx::temp_dir().join(format!("simcheck_pre_{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(d.join("src").join("mem")).unwrap();
        crate::fsx::create_dir_all(d.join("build")).unwrap();
        crate::fsx::write(d.join("src").join("mem").join("prog.hex"), "00\n").unwrap();
        crate::fsx::write(d.join("build").join("ram.mem"), "00\n").unwrap();
        crate::fsx::write(d.join("ok.hex"), "00\n").unwrap();
        let src = d.join("src").join("cpu.sv");
        crate::fsx::write(&src, "module cpu;\n initial $readmemh(\"prog.hex\", rom);\n initial $readmemh(\"ok.hex\", rom2);\n initial $readmemb(\"ram.mem\", ram);\nendmodule\n").unwrap();
        let m = readmem_precheck(&d, &[src], "00:00:00");
        assert_eq!(m.len(), 2, "ok.hex is in the project folder: {m:?}");
        assert_eq!((m[0].id.as_str(), m[0].key.as_str(), m[0].sev), ("ICV-006", "readmem-missing", Sev::Error));
        assert_eq!(m[0].loc, Some(("cpu.sv".into(), 2)));
        assert!(m[0].text.contains("\"prog.hex\"") && m[0].text.contains("src/mem/prog.hex"), "{}", m[0].text);
        assert!(m[1].text.contains("no file named ram.mem"), "build/ is not searched: {}", m[1].text);
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn limits_come_from_the_project_keys() {
        let d = crate::fsx::temp_dir().join(format!("simcheck_lim_{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        crate::fsx::write(d.join("x.v"), "module x; endmodule\n").unwrap();
        crate::fsx::write(d.join("similera.proj"), "format=1\nname=x\ntop=x\npart=xc7a100tcsg324-1\n").unwrap();
        let p = Project::load(&d).unwrap();
        assert_eq!(Limits::from_project(&p, DEFAULT_SIM_TIMEOUT_S), Limits::default());
        assert_eq!(Limits::from_project(&p, 15).timeout, Some(Duration::from_secs(15)), "the GUI setting when the project has no key");
        crate::fsx::write(d.join("similera.proj"), "format=1\nname=x\ntop=x\npart=xc7a100tcsg324-1\nsim_timeout_s=0\nsim_vcd_cap_mb=10\n").unwrap();
        let p = Project::load(&d).unwrap();
        let l = Limits::from_project(&p, 15);
        assert_eq!((l.timeout, l.vcd_cap), (None, 10 * 1024 * 1024), "0 = no time limit; the project key wins over the setting");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn stop_messages_tell_the_student_to_add_finish() {
        let m = stopped_msg(Stopped::Time(60), "");
        assert_eq!((m.id.as_str(), m.key.as_str(), m.sev), ("ICV-003", "sim-timeout", Sev::Error));
        assert!(m.text.contains("after 60 s") && m.text.contains("$finish"));
        assert_eq!(stopped_msg(Stopped::Size(200 * 1024 * 1024), "").key, "sim-dump-cap");
    }

    /// S14: a Verilog-2001 name that is a SystemVerilog keyword gets the hint at its line; SystemVerilog code that uses the keywords as keywords
    /// gets none.
    #[test]
    fn sv_keywords_used_as_names_are_found() {
        let v = "// sequence detector (the word in a comment is fine)\nmodule sequence(clk, w, z);\n  input clk, w;\n  output reg z;\n  reg [1:0] final;\n  wire logic;\n  initial $display(\"final = %d\", z);\n  sub u (.bit(w));\nendmodule\n";
        let got = sv_keyword_names(v);
        assert_eq!(got, vec![(2, "sequence".to_string()), (5, "final".to_string()), (6, "logic".to_string()), (8, "bit".to_string())], "{got:?}");
        let sv = "module m (input logic clk, output logic [3:0] q, input bit b);\n  typedef enum logic [1:0] {A, B} st_t;\n  int i;\n  always_ff @(posedge clk) begin for (int j = 0; j < 2; j++) q <= q + 1; end\n  always_comb begin unique case (q) 0: i = 1; default: i = 0; endcase end\n  logic [3:0] t = 0;\nendmodule\n";
        assert!(sv_keyword_names(sv).is_empty(), "{:?}", sv_keyword_names(sv));
        let m = sv_keyword_msgs(&[("seq.v".into(), v.into())], "t");
        assert_eq!(m.len(), 4);
        assert_eq!((m[0].id.as_str(), m[0].key.as_str(), m[0].loc.clone()), ("ICV-022", "sv-keyword-name", Some(("seq.v".to_string(), 2))));
        assert!(m[0].text.starts_with("`sequence` is a SystemVerilog keyword; rename it"), "{}", m[0].text);
        assert!(crate::explain::explain("ICV-022/sv-keyword-name").is_some());
    }

    /// S6: declaration initialisers plus a level-sensitive always give one Info hint; a clock initialiser, edge-triggered blocks and always_comb
    /// do not.
    #[test]
    fn declaration_initialisers_with_combinational_always_give_the_x_hint() {
        let tb = "module tb;\n  reg clk = 0;\n  reg [3:0] bcd = 0, other;\n  wire [6:0] seg;\n  always #5 clk = ~clk;\n  dec u(.bcd(bcd), .seg(seg));\n  initial begin #100 $finish; end\nendmodule\n";
        let dec = "module dec(input [3:0] bcd, output reg [6:0] seg);\n  always @(bcd) case (bcd) 0: seg = 7'h3f; default: seg = 0; endcase\nendmodule\n";
        assert_eq!(decl_initialisers(tb), vec![(3, "bcd".to_string())], "the clock is left out");
        assert_eq!(level_sensitive_always(dec), vec![2]);
        assert_eq!(level_sensitive_always("always @* y = a; always @(*) z = b; always @(posedge clk or negedge rn) q <= d; always_comb w = c;"), vec![1, 1]);
        let m = init_no_event_msg(&[("tb.v".into(), tb.into()), ("dec.v".into(), dec.into())], "t").unwrap();
        assert_eq!((m.id.as_str(), m.key.as_str(), m.sev, m.loc.clone()), ("ICV-023", "init-no-event", Sev::Info, Some(("tb.v".to_string(), 3))));
        assert!(m.text.contains("`bcd`") && m.text.contains("dec.v:2") && m.text.contains("x from 0 ns"), "{}", m.text);
        // no level-sensitive block, or no initialiser: no hint
        assert!(init_no_event_msg(&[("tb.v".into(), tb.into())], "t").is_none());
        assert!(init_no_event_msg(&[("tb.v".into(), tb.replace(" = 0, other", "")), ("dec.v".into(), dec.into())], "t").is_none());
        assert!(crate::explain::explain("ICV-023/init-no-event").is_some());
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-14 (b): post-synthesis functional simulation (spec 43, 5.2; UI name "Post-synthesis functional simulation", step "Simulate mapped netlist").
// The same testbench runs against the RTL and against the netlist that Yosys wrote after mapping (`write_verilog -noattr`) with the cell models
// of the suite (`share/yosys/xilinx/cells_sim.v`, simulation models written for Yosys, not the vendor's); a compare tool then checks the DUT's
// top-level outputs 1 ps before each rising clock edge. Scope: functional equivalence at clock edges on the compared signals only; there are no
// delays (rule N-1). Nothing here is a timing result.
// No GUI types: the GUI overlay (b2) reads `SimnetResult` and the two VCD files.
use crate::fsx::PathExt as _;
use crate::bundle::Tools;
use crate::exec::{self, Exec, LineSink};
use crate::flow::Cfg;
use crate::messages::{find_loc, Msg, Parser, Sev};
use crate::pack::{self, Ctx, ARTIX7_NETLIST_TPL};
use crate::project::{self, Kind, Project};
use crate::runlog::{self, Run};
use crate::timeutil;
use crate::value4::V4;
use crate::vcd::{self, Vcd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Rule N-1 (spec 5.2): the permanent note of the functional-simulation views and of the command-line output.
pub const NOTE_N1: &str = "Functional behaviour of the mapped design, without delays. Real delays belong to the vendor's timing model.";

/// Default cap of a simulation VCD (OQ-17, DEC-28: 200 MB; here 200 MiB). Project key `netlist_vcd_cap_mb`, option `--vcd-cap-mb`.
pub const DEFAULT_VCD_CAP: u64 = 200 * 1024 * 1024;

/// The `SIM` rows of spec 9.4 (id, key, severity, short title).
pub const SIM_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("SIM-001", "tb-hierarchical", Sev::Warning, "the testbench reaches into the RTL by hierarchical reference; the mapped netlist has no such names"),
    ("SIM-002", "netlist-mismatch", Sev::Important, "RTL and netlist differ at a clock edge"),
    ("SIM-003", "signal-absent", Sev::Error, "a compared signal is missing from a VCD"),
    ("SIM-004", "vcd-too-large", Sev::Error, "the simulation's VCD passed the size cap"),
];

fn sim_msg(id: &str, text: String, loc: Option<(String, usize)>) -> Msg {
    let row = SIM_ROWS.iter().find(|r| r.0 == id);
    Msg { id: id.into(), key: row.map_or("sim", |r| r.1).into(), sev: row.map_or(Sev::Error, |r| r.2), tool: "simnet".into(), text, t: timeutil::now().hms(), loc, col: None, log_ref: None }
}

/// 44999 -> "44,999"
pub fn grp(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(','); } o.push(c); }
    o
}

// ------------------------------------------------------------------------------------------------------------------ source scanning

/// Source text with `//` and `/* */` comments replaced by spaces (line breaks kept, so line numbers stay).
pub(crate) fn strip_comments(t: &str) -> String {
    let b: Vec<char> = t.chars().collect();
    let mut o = String::with_capacity(t.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == '/' && b.get(i + 1) == Some(&'/') { while i < b.len() && b[i] != '\n' { o.push(' '); i += 1; } }
        else if b[i] == '/' && b.get(i + 1) == Some(&'*') {
            o.push_str("  "); i += 2;
            while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) { o.push(if b[i] == '\n' { '\n' } else { ' ' }); i += 1; }
            if i < b.len() { o.push_str("  "); i += 2; }
        } else { o.push(b[i]); i += 1; }
    }
    o
}

fn is_id(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '$' }

/// `(module, instance)` pairs of a testbench: `<design module> [#(...)] <instance> (`. Comments are skipped.
pub fn instances_of(tb: &str, modules: &[String]) -> Vec<(String, String)> {
    let s: Vec<char> = strip_comments(tb).chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        if !is_id(s[i]) { i += 1; continue; }
        let st = i;
        while i < s.len() && is_id(s[i]) { i += 1; }
        let tok: String = s[st..i].iter().collect();
        if st > 0 && (s[st - 1] == '.' || s[st - 1] == '`') { continue; }
        if !modules.iter().any(|m| *m == tok) { continue; }
        let mut j = i;
        while j < s.len() && s[j].is_whitespace() { j += 1; }
        if s.get(j) == Some(&'#') {
            j += 1;
            while j < s.len() && s[j].is_whitespace() { j += 1; }
            if s.get(j) == Some(&'(') { let mut d = 0; while j < s.len() { if s[j] == '(' { d += 1; } if s[j] == ')' { d -= 1; if d == 0 { j += 1; break; } } j += 1; } }
            while j < s.len() && s[j].is_whitespace() { j += 1; }
        }
        let st2 = j;
        while j < s.len() && is_id(s[j]) { j += 1; }
        if j == st2 { continue; }
        let inst: String = s[st2..j].iter().collect();
        while j < s.len() && s[j].is_whitespace() { j += 1; }
        if s.get(j) == Some(&'(') { out.push((tok, inst)); }
    }
    out
}

/// The parameter values the testbench gives to its first instance of `module` (`#(.W(8))` or `#(8)`), as numbers or plain literals; `params` are the
/// module's parameters in order. The mapped netlist has no parameters, so it must be built with these values. An error names a value that is not known
/// before the run, or instances with different values (one netlist cannot stand for all of them).
pub fn testbench_params(tb: &str, module: &str, params: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    let s = strip_comments(tb);
    let mut at = 0;
    let mut lists: Vec<String> = vec![];
    loop {
        let Some(i) = s[at..].find(module).map(|i| at + i) else { break };
        at = i + module.len();
        if s[..i].chars().next_back().map_or(false, |c| is_id(c) || c == '.' || c == '`') || s[at..].starts_with(is_id) { continue; }
        let Some(r) = s[at..].trim_start().strip_prefix('#') else { if s[at..].trim_start().starts_with(is_id) { lists.push(String::new()); } continue };
        let Some(r) = r.trim_start().strip_prefix('(') else { continue };
        let mut d = 1;
        let Some(end) = r.char_indices().find(|(_, c)| { if *c == '(' { d += 1; } if *c == ')' { d -= 1; } d == 0 }).map(|x| x.0) else { break };
        lists.push(r[..end].split_whitespace().collect::<Vec<_>>().join(" "));
    }
    let Some(list) = lists.first().cloned() else { return Ok(vec![]) };
    if let Some(other) = lists.iter().find(|l| **l != list) {
        let show = |l: &str| if l.is_empty() { "no values".to_string() } else { format!("#({l})") };
        return Err(format!("the testbench uses {module} several times with different parameter values ({} and {}), and one netlist cannot stand for all of them. Use a testbench with one instance of {module}, or name another module with netlist_top=<module> in similera.proj", show(&list), show(other)));
    }
    // constants of the testbench: `localparam W = 8;`
    let mut known: Vec<(String, i64)> = vec![];
    for part in s.split("param").skip(1) {
        let part = part.strip_prefix("eter").unwrap_or(part);
        for item in part.split([';', ')']).next().unwrap_or("").split(',') {
            let Some((l, r)) = item.split_once('=') else { continue };
            if let (Some(n), Some(v)) = (l.split_whitespace().last(), project::eval_expr(r.trim(), &known)) { known.push((n.to_string(), v)); }
        }
    }
    let (mut items, mut cur, mut depth) = (vec![], String::new(), 0);
    for c in list.chars() { match c { '(' | '[' | '{' => { depth += 1; cur.push(c); } ')' | ']' | '}' => { depth -= 1; cur.push(c); } ',' if depth == 0 => items.push(std::mem::take(&mut cur)), _ => cur.push(c) } }
    items.push(cur);
    let mut out = vec![];
    for (i, it) in items.iter().map(|x| x.trim()).enumerate().filter(|x| !x.1.is_empty()) {
        let (name, val) = match it.strip_prefix('.') {
            Some(r) => match r.split_once('(') { Some((n, v)) => (n.trim().to_string(), v.trim_end().trim_end_matches(')').trim().to_string()), None => continue },
            None => match params.get(i) { Some(p) => (p.0.clone(), it.to_string()), None => continue },
        };
        // `.W(f(x))`: the last bracket closed the value, not the list
        let val = if val.matches('(').count() > val.matches(')').count() { format!("{val})") } else { val };
        if val.is_empty() { continue; }
        let literal = val.starts_with(|c: char| c.is_ascii_digit() || c == '\'') && val.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '\'');
        match project::eval_expr(&val, &known) {
            Some(v) => out.push((name, v.to_string())),
            None if literal => out.push((name, val)),
            None => return Err(format!("the testbench sets the parameter {name} of {module} to `{val}`, whose value is not known before the run, so the netlist cannot be built for it. Write a number there")),
        }
    }
    Ok(out)
}

/// The mapped netlist has its parameters built in; the testbench still names them (`#(.W(8))`), so they are declared again, without effect.
pub fn declare_params(mapped: &str, top: &str, params: &[(String, String)]) -> String {
    let head = format!("module {top}(");
    let Some(end) = mapped.find(&head).and_then(|i| mapped[i..].find(";").map(|e| i + e + 1)) else { return mapped.to_string() };
    let decl: String = params.iter().map(|(n, v)| format!("\n  parameter {n} = {v};  // built in; declared for the testbench")).collect();
    format!("{}{decl}{}", &mapped[..end], &mapped[end..])
}

/// Lines of a testbench that reach into a DUT instance by a hierarchical name that is not one of the DUT's ports (`dut.u_ram.mem[0]`). The
/// netlist is flattened, so such names do not exist in it. A heuristic: the authority is the elaboration error of Icarus (SIM-001).
pub fn hierarchical_refs(tb: &str, inst: &str, ports: &[String]) -> Vec<usize> {
    let s: Vec<char> = strip_comments(tb).chars().collect();
    let pat: Vec<char> = format!("{inst}.").chars().collect();
    let mut lines = vec![];
    let mut i = 0;
    while i + pat.len() < s.len() {
        if s[i..i + pat.len()] == pat[..] && (i == 0 || !(is_id(s[i - 1]) || s[i - 1] == '.')) {
            let mut j = i + pat.len();
            let st = j;
            while j < s.len() && is_id(s[j]) { j += 1; }
            let first: String = s[st..j].iter().collect();
            let deeper = s.get(j) == Some(&'.');
            if !first.is_empty() && (deeper || (!ports.is_empty() && !ports.contains(&first))) {
                let line = s[..i].iter().filter(|c| **c == '\n').count() + 1;
                if !lines.contains(&line) { lines.push(line); }
            }
            i = j;
        } else { i += 1; }
    }
    lines
}

/// The testbench for the netlist run: an explicit file, else the project key `netlist_tb`, else `<sim_top>_ports.sv` (or `.v`) if it exists,
/// else the file of `sim_top`. Returns (path, text, testbench module).
pub fn pick_testbench(p: &Project, explicit: Option<&Path>) -> Result<(PathBuf, String, String), String> {
    let (path, text) = if let Some(f) = explicit {
        let t = crate::fsx::read(f).map_err(|e| format!("cannot read the testbench {}: {e}", f.display()))?;
        (f.to_path_buf(), String::from_utf8_lossy(&t).to_string())
    } else {
        // without `sim_top` (files added to an empty project): the testbench Run Simulation takes
        let sim_top = p.get("sim_top").filter(|t| !t.is_empty()).map(String::from)
            .or_else(|| p.docs.iter().find(|d| d.kind == Kind::Sim).and_then(|d| { let m = project::module_names(&d.text); m.iter().find(|x| x.starts_with("tb")).or(m.first()).cloned() })).unwrap_or_default();
        let doc = if let Some(n) = p.get("netlist_tb") {
            p.docs.iter().find(|d| d.name == n).ok_or_else(|| format!("netlist_tb={n} is not a file of the project"))?
        } else {
            p.docs.iter().find(|d| d.name == format!("{sim_top}_ports.sv") || d.name == format!("{sim_top}_ports.v"))
                .or_else(|| p.docs.iter().find(|d| d.kind == Kind::Sim && project::module_names(&d.text).iter().any(|m| *m == sim_top)))
                .ok_or_else(|| "no testbench: add a file named tb_*.sv to the Simulation Sources (and set sim_top, or netlist_tb, in similera.proj)".to_string())?
        };
        (doc.path.clone(), doc.text.clone())
    };
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mods = project::module_names(&text);
    let m = mods.iter().find(|m| **m == stem).or(mods.first()).cloned().ok_or_else(|| format!("{} holds no module", path.display()))?;
    Ok((path, text, m))
}

/// The design module under test: the project key `netlist_top`, else the first design module that the testbench instantiates.
pub fn pick_dut(p: &Project, tb_text: &str) -> Result<(String, Option<String>), String> {
    if let Some(t) = p.get("netlist_top").filter(|t| !t.is_empty()) { return Ok((t.to_string(), None)); }
    let mods: Vec<String> = p.docs.iter().filter(|d| d.kind == Kind::Design).flat_map(|d| project::module_names(&d.text)).collect();
    let inst = instances_of(tb_text, &mods);
    // a testbench with several design modules: the project's top module, else the first
    inst.iter().find(|x| x.0 == p.top).or(inst.first()).cloned().map(|(m, i)| (m, Some(i))).ok_or_else(|| "cannot tell which design module the testbench instantiates: set netlist_top=<module> in similera.proj".to_string())
}

// ------------------------------------------------------------------------------------------------------------------ compare tool

#[derive(Clone, Debug, PartialEq)]
pub struct Mismatch { pub edge: usize, pub t_ps: u64, pub signal: String, pub rtl: String, pub net: String }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compare {
    /// rising clock edges sampled
    pub samples: usize,
    pub signals: Vec<String>,
    /// leading clock edges that were not compared (the power-up state before the first reset edge can be x in the netlist only)
    pub skipped: usize,
    pub n_mismatches: usize,
    /// the first mismatches (at most 100), in time order
    pub mismatches: Vec<Mismatch>,
    /// samples of each side that hold an x or z bit (counted per signal and edge, matches included)
    pub x_rtl: usize,
    pub x_net: usize,
    /// `(signal, "RTL" or "netlist")`: a compared signal that is missing from a VCD (the probe's script skipped these silently)
    pub absent: Vec<(String, &'static str)>,
    /// `(RTL, netlist)` numbers of rising clock edges when they differ (a design that behaves differently can make the testbench run longer or
    /// shorter); the values are still compared at the edges of the RTL run, so the first value mismatch is reported as such
    pub edges_differ: Option<(usize, usize)>,
    /// G-13: the first mismatch (in time) where neither side has an x or z bit
    pub first_known: Option<Mismatch>,
}

impl Compare {
    pub fn ok(&self) -> bool { self.absent.is_empty() && self.n_mismatches == 0 && self.samples > 0 && self.edges_differ.is_none() }
    pub fn summary_line(&self) -> String { format!("compare: {} samples, {} signals, {} mismatches", self.samples, self.signals.len(), self.n_mismatches) }
    /// The note under the summary when leading edges were skipped.
    pub fn skipped_note(&self) -> Option<String> { if self.skipped == 0 { None } else { Some(format!("the first {} clock edge(s) were not compared: the power-up state can be unknown (x) in the netlist only", self.skipped)) } }
    pub fn first(&self) -> Option<&Mismatch> { self.mismatches.first() }
}

#[derive(Clone, Debug, Default)]
pub struct CompareOpts {
    /// the clock whose rising edges are sampled
    pub clock: String,
    /// compared signals (names at the testbench level of the VCDs)
    pub signals: Vec<String>,
    /// leading rising edges that are not sampled (0 samples every edge, the probe's setting)
    pub skip_edges: usize,
}

fn ps(t: u64, per: f64) -> u64 { (t as f64 * per).round() as u64 }

fn root_scope(v: &Vcd) -> String { v.vars.first().map(|x| x.scope.split('.').next().unwrap_or("").to_string()).unwrap_or_default() }

/// Variable `name` at the testbench level (the first scope) of a VCD.
fn find_top(v: &Vcd, name: &str) -> Option<usize> { let r = root_scope(v); v.vars.iter().position(|x| x.name == name && x.scope == r) }

fn rising_edges_ps(v: &Vcd, idx: usize) -> Vec<u64> {
    let mut prev: Option<bool> = None;
    let mut out = vec![];
    for &(t, val) in &v.ch[idx] {
        let b = if val.x == 0 && val.z == 0 { Some(val.v & 1 == 1) } else { None };
        if prev == Some(false) && b == Some(true) { out.push(ps(t, v.ps_per_unit)); }
        prev = b;
    }
    out
}

fn sample_at(v: &Vcd, idx: usize, times: &[u64]) -> Vec<V4> {
    let ch = &v.ch[idx];
    let w = v.vars[idx].width.clamp(1, 64) as u8;
    let (mut k, mut cur) = (0usize, V4::all_x(w));
    let mut out = Vec::with_capacity(times.len());
    for &t in times {
        while k < ch.len() && ps(ch[k].0, v.ps_per_unit) <= t { cur = ch[k].1; k += 1; }
        out.push(cur);
    }
    out
}

fn has_xz(v: V4, w: u8) -> bool { let t = v.to_bin(w); t.contains('X') || t.contains('Z') }

/// Compares two VCDs at the rising edges of `o.clock` (taken from the RTL VCD; edges at or before 1 ps are skipped), 1 ps before each edge.
/// Values are equal only if every bit is equal: `x` matches only `x` and `z` only `z`. A signal missing from either VCD is reported in
/// `absent` (SIM-003) and nothing else is compared. The VCD headers, dates and timescales are ignored.
pub fn compare_vcds(rtl: &Vcd, net: &Vcd, o: &CompareOpts) -> Compare {
    let mut c = Compare { signals: o.signals.clone(), ..Default::default() };
    let mut names: Vec<&String> = vec![&o.clock];
    names.extend(o.signals.iter().filter(|s| **s != o.clock));
    for n in &names {
        if find_top(rtl, n).is_none() { c.absent.push(((*n).clone(), "RTL")); }
        if find_top(net, n).is_none() { c.absent.push(((*n).clone(), "netlist")); }
    }
    if !c.absent.is_empty() { return c; }
    let (rc, nc) = (find_top(rtl, &o.clock).unwrap(), find_top(net, &o.clock).unwrap());
    let edges: Vec<u64> = rising_edges_ps(rtl, rc).into_iter().filter(|t| *t > 1).collect();
    let net_edges: Vec<u64> = rising_edges_ps(net, nc).into_iter().filter(|t| *t > 1).collect();
    let skip = o.skip_edges.min(edges.len());
    c.skipped = skip;
    c.samples = edges.len() - skip;
    if edges.len() != net_edges.len() { c.edges_differ = Some((edges.len(), net_edges.len())); }
    let times: Vec<u64> = edges.iter().skip(skip).map(|t| t - 1).collect();
    compare_into(rtl, net, &o.signals, &times, skip, &mut c);
    c
}

/// G-13: compares `signals` of two VCDs at the given times (ps), for runs whose clock is not in the VCD (the board simulation never dumps its
/// clock); the times are 1 ps before each rising edge of the known board clock. Edge numbers count from `skip` + 1.
pub fn compare_at(rtl: &Vcd, net: &Vcd, signals: &[String], times: &[u64], skip: usize) -> Compare {
    let mut c = Compare { signals: signals.to_vec(), skipped: skip, samples: times.len(), ..Default::default() };
    for n in signals {
        if find_top(rtl, n).is_none() { c.absent.push((n.clone(), "RTL")); }
        if find_top(net, n).is_none() { c.absent.push((n.clone(), "netlist")); }
    }
    if !c.absent.is_empty() { return c; }
    compare_into(rtl, net, signals, times, skip, &mut c);
    c
}

/// The comparison times of a design without a clock (gates, an adder, a decoder): 1 ps before each change of a testbench signal that is not compared, when
/// the outputs have settled on the values before it, and 1 ps before the end of the shorter run (at the end itself an input may just have changed).
fn settled_times(rtl: &Vcd, net: &Vcd, outputs: &[String]) -> Vec<u64> {
    let root = root_scope(rtl);
    let mut t: Vec<u64> = rtl.vars.iter().enumerate().filter(|(_, v)| v.scope == root && !outputs.contains(&v.name))
        .flat_map(|(i, _)| rtl.ch[i].iter().map(|c| ps(c.0, rtl.ps_per_unit))).filter(|t| *t > 1).map(|t| t - 1).collect();
    t.push(ps(rtl.end_units, rtl.ps_per_unit).min(ps(net.end_units, net.ps_per_unit)).saturating_sub(1));
    t.sort_unstable(); t.dedup();
    t
}

fn compare_into(rtl: &Vcd, net: &Vcd, signals: &[String], times: &[u64], skip: usize, c: &mut Compare) {
    let mut found: Vec<Mismatch> = vec![];
    for n in signals {
        let (ri, ni) = (find_top(rtl, n).unwrap(), find_top(net, n).unwrap());
        let (sr, sn) = (sample_at(rtl, ri, &times), sample_at(net, ni, &times));
        let w = rtl.vars[ri].width.max(net.vars[ni].width).clamp(1, 64) as u8;
        for k in 0..times.len() {
            if has_xz(sr[k], w) { c.x_rtl += 1; }
            if has_xz(sn[k], w) { c.x_net += 1; }
            if sr[k].to_bin(w) != sn[k].to_bin(w) {
                c.n_mismatches += 1;
                found.push(Mismatch { edge: k + 1 + skip, t_ps: times[k], signal: n.clone(), rtl: vcd::vec_text(sr[k], w), net: vcd::vec_text(sn[k], w) });
            }
        }
    }
    found.sort_by(|a, b| (a.t_ps, &a.signal).cmp(&(b.t_ps, &b.signal)));
    let known = |s: &str| !s.chars().any(|ch| matches!(ch, 'x' | 'X' | 'z' | 'Z'));
    c.first_known = found.iter().find(|m| known(&m.rtl) && known(&m.net)).cloned();
    c.mismatches.extend(found.into_iter().take(100));
}

pub fn read_vcd(p: &Path) -> Result<Vcd, String> {
    let b = crate::fsx::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
    vcd::parse(&String::from_utf8_lossy(&b)).map_err(|e| format!("{}: {e}", p.display()))
}

// ------------------------------------------------------------------------------------------------------------------ mutation helper

/// Names of the LUT cells of a mapped netlist, in file order (`LUT6 #(.INIT(...)) _087_ (`).
pub fn lut_cells(src: &str) -> Vec<String> {
    let mut v = vec![];
    let mut at = 0;
    while let Some(i) = src[at..].find(".INIT(") {
        let pos = at + i;
        at = pos + 6;
        // the cell type is the word in front of `#(`, on this line or the one before it
        let t = src[..pos].trim_end().trim_end_matches('(').trim_end().trim_end_matches('#').trim_end();
        if !t.rsplit(|c: char| c.is_whitespace()).next().unwrap_or("").starts_with("LUT") { continue; }
        // `) NAME (` follows the parameter block
        if let Some(close) = src[pos..].find(')') {
            let rest = &src[pos + close + 1..];
            if let Some(p2) = rest.find(')') {
                let name = rest[p2 + 1..].trim_start().split_whitespace().next().unwrap_or("");
                if !name.is_empty() { v.push(name.to_string()); }
            }
        }
    }
    v
}

/// The netlist with every bit of the INIT of LUT cell `cell` inverted (the probe's mutation); `None` if there is no such LUT cell.
pub fn invert_lut_init(src: &str, cell: &str) -> Option<String> {
    let needle = format!(") {cell} (");
    let at = src.find(&needle)?;
    let init_at = src[..at].rfind(".INIT(")? + 6;
    let end = init_at + src[init_at..].find(')')?;
    let lit = &src[init_at..end];
    let (n, hex) = lit.split_once("'h")?;
    let bits: u32 = n.trim().parse().ok()?;
    let init = u128::from_str_radix(hex.trim(), 16).ok()?;
    let mask = if bits >= 128 { u128::MAX } else { (1u128 << bits) - 1 };
    let inv = !init & mask;
    let digits = ((bits + 3) / 4) as usize;
    Some(format!("{}{}'h{:0width$X}{}", &src[..init_at], bits, inv, &src[end..], width = digits))
}

// ------------------------------------------------------------------------------------------------------------------ the run

#[derive(Clone, Debug)]
pub struct Opts {
    pub vcd_cap: u64,
    /// look for hierarchical references in the testbench before the run (a heuristic; turn off to let Icarus decide)
    pub prescan: bool,
    pub tb: Option<PathBuf>,
    pub signals: Option<Vec<String>>,
    pub clock: Option<String>,
    /// use this mapped netlist instead of running Yosys (the mutation tests)
    pub mapped_override: Option<PathBuf>,
    pub record: bool,
    /// leading clock edges that are not compared (default 1: the sample before the first reset edge shows the power-up state)
    pub skip_edges: usize,
}

impl Default for Opts { fn default() -> Opts { Opts { vcd_cap: DEFAULT_VCD_CAP, prescan: true, tb: None, signals: None, clock: None, mapped_override: None, record: true, skip_edges: 1 } } }

#[derive(Clone, Debug, Default)]
pub struct SimnetResult {
    pub msgs: Vec<Msg>,
    pub tb: PathBuf,
    pub tb_module: String,
    pub dut: String,
    pub rtl_result: Option<String>,
    pub net_result: Option<String>,
    pub compare: Option<Compare>,
    /// `(step, seconds)`: the run time of each tool step
    pub times: Vec<(String, f32)>,
    /// sizes of the RTL and netlist VCD files
    pub vcd_bytes: (u64, u64),
    pub rtl_vcd: PathBuf,
    pub net_vcd: PathBuf,
    pub mapped: PathBuf,
    pub run_dir: Option<PathBuf>,
    pub exit: i32,
}

type Lines = Arc<Mutex<Vec<(String, Option<(u32, u32)>)>>>;

fn collector(buf: Lines) -> impl Fn(bool) -> LineSink {
    move |_e: bool| { let b = buf.clone(); Box::new(move |t: &str, n: Option<(u32, u32)>| b.lock().unwrap().push((t.trim_end().to_string(), n))) }
}

fn file_len(p: &Path) -> u64 { crate::fsx::metadata(p).map(|m| m.len()).unwrap_or(0) }

/// Everything `run` needs from one tool step.
struct StepOut { r: exec::ExecResult, lines: Vec<(String, Option<(u32, u32)>)>, capped: bool }

fn tb_result(lines: &[(String, Option<(u32, u32)>)]) -> Option<String> { lines.iter().rev().map(|l| l.0.trim()).find(|l| l.contains("TB RESULT")).map(|l| l.to_string()) }
fn tb_passed(r: &Option<String>) -> bool { r.as_deref().map_or(false, |l| l.contains("PASS")) }
/// Lines in which a testbench without a `TB RESULT` line reports a fault (`FAIL 3`, `ERROR t=20 ...`).
fn fault_lines(lines: &[(String, Option<(u32, u32)>)]) -> usize { lines.iter().filter(|l| { let u = l.0.trim().to_ascii_uppercase(); u.starts_with("FAIL") || u.starts_with("ERROR") }).count() }

/// The design modules beside the one under test, for a testbench that uses several (two versions of one circuit side by side): the text of the design files
/// without the modules of the netlist. None when the testbench uses no other design module.
fn other_modules(p: &Project, tb_text: &str, mapped: &str) -> Option<(Vec<String>, String)> {
    let have = project::module_names(mapped);
    let docs: Vec<&project::Doc> = p.docs.iter().filter(|d| d.kind == Kind::Design && (d.name.to_ascii_lowercase().ends_with(".v") || d.name.to_ascii_lowercase().ends_with(".sv"))).collect();
    let mods: Vec<String> = docs.iter().flat_map(|d| project::module_names(&d.text)).filter(|m| !have.contains(m)).collect();
    let mut used: Vec<String> = instances_of(tb_text, &mods).into_iter().map(|x| x.0).collect();
    used.dedup();
    if used.is_empty() { return None; }
    let text = docs.iter().map(|d| have.iter().fold(strip_comments(&d.text), |t, m| without_module(&t, m))).collect::<Vec<_>>().join("\n");
    Some((used, text))
}

/// `text` (without comments) without the module `name`.
fn without_module(text: &str, name: &str) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let mut at = 0;
    while let Some(i) = text[at..].find("module").map(|i| i + at) {
        at = i + 6;
        if text[..i].chars().next_back().is_some_and(word) || !text[at..].starts_with(|c: char| c.is_whitespace()) { continue; }
        let rest = text[at..].trim_start();
        if &rest[..rest.find(|c| !word(c)).unwrap_or(rest.len())] != name { continue; }
        let Some(e) = text[at..].find("endmodule").map(|e| e + at + 9) else { return text[..i].to_string() };
        return format!("{}{}", &text[..i], &text[e..]);
    }
    text.to_string()
}

/// RTL simulation, Yosys netlist, netlist simulation and compare (spec 5.2 (b)). `log` receives one progress line per step.
pub fn run(dir: &Path, tools: &Tools, o: &Opts, cancel: Option<&AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<SimnetResult, String> {
    let proj = Project::load(dir).map_err(|e| e.to_string())?;
    let cfg = Cfg::from_project(&proj, tools);
    let mut res = SimnetResult::default();
    let (tb_path, tb_text, tb_mod) = pick_testbench(&proj, o.tb.as_deref())?;
    let (dut, inst) = pick_dut(&proj, &tb_text)?;
    res.tb = tb_path.clone(); res.tb_module = tb_mod.clone(); res.dut = dut.clone();
    let dut_doc = proj.docs.iter().find(|d| d.kind == Kind::Design && project::module_names(&d.text).iter().any(|m| *m == dut)).ok_or_else(|| format!("no design file of the project holds the module `{dut}"))?;
    let ports = project::parse_ports(&dut_doc.text, &dut);
    let port_names: Vec<String> = ports.iter().map(|p| p.name.clone()).collect();
    let tb_name = tb_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    log(&format!("testbench: {tb_name} (module {tb_mod}); design under test: {dut}"));

    // the cell library has the chip's PLL and MMCM as empty boxes: their clocks would never run in the netlist
    let designs: Vec<&str> = proj.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| d.text.as_str()).collect();
    let pll: Vec<&str> = crate::xprims::needed(&designs).into_iter().filter(|p| crate::xprims::has_clock_core(&[*p])).collect();
    if !pll.is_empty() { return Err(format!("the design uses {}, which has no model at the level of the mapped netlist, so its clock would stand still: the netlist simulation is not offered. Run Simulation runs the design with SIMILERA's model of it.", pll.join(", "))); }

    // before the run: hierarchical references into the DUT cannot elaborate on the flattened netlist
    if o.prescan {
        if let Some(i) = &inst {
            let hits = hierarchical_refs(&tb_text, i, &port_names);
            if !hits.is_empty() {
                let lines = hits.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(", ");
                let alt = ports_variant_hint(&proj, &tb_name);
                res.msgs.push(sim_msg("SIM-001", format!("{tb_name} reaches into the design under test by hierarchical name (lines {lines}); the mapped netlist has no such names, so it was not run. {alt}"), Some((tb_name.clone(), hits[0]))));
                res.exit = 1;
                return Ok(res);
            }
        }
    }

    let params = testbench_params(&tb_text, &dut, &crate::boardsim::top_params(&dut_doc.text, &dut))?;
    if !params.is_empty() { log(&format!("the testbench sets {}: the netlist is built with these values", params.iter().map(|(n, v)| format!("{n} = {v}")).collect::<Vec<_>>().join(", "))); }

    // where the waveform of a run comes from: `+vcd=<file>` when the testbench reads it; the testbench's own $dumpfile, copied after the run; or a dump
    // module of ours beside a testbench that writes none
    let plain = strip_comments(&tb_text);
    let own_dump = if plain.contains("vcd=") { None } else if plain.contains("$dumpvars") { Some(cfg.dir.join(crate::flow::dumpfile_name(&tb_text).unwrap_or_else(|| "dump.vcd".into()))) } else { None };
    let add_dump = !plain.contains("vcd=") && own_dump.is_none();
    let dump_args = |a: &mut Vec<String>, vcd: &Path, name: &str| {
        if !add_dump { return; }
        let f = cfg.build.join(name);
        let _ = crate::fsx::write(&f, format!("module similera_net_dump;\n  initial begin $dumpfile(\"{}\"); $dumpvars(0, {tb_mod}); end\nendmodule\n", vcd.display().to_string().replace('\\', "/")));
        a.splice(1..1, ["-s".to_string(), "similera_net_dump".to_string()]);  // options stand before the file names
        a.push(f.display().to_string());
    };
    let take_dump = |vcd: &Path| if let Some(f) = &own_dump { let _ = crate::fsx::copy(f, vcd); };

    let build = cfg.build.clone();
    let _ = crate::fsx::create_dir_all(&build);
    let (rtl_vvp, net_vvp) = (build.join("netlist_rtl.vvp"), build.join("netlist_net.vvp"));
    res.rtl_vcd = build.join("netlist_rtl.vcd");
    res.net_vcd = build.join("netlist_net.vcd");
    let s = |p: &Path| p.display().to_string();
    let mut run: Option<Run> = if o.record { Run::create(dir, "Post-synthesis functional simulation", &dut).ok() } else { None };
    res.run_dir = run.as_ref().map(|r| r.dir.clone());
    let mut parsers: Vec<(String, Parser)> = vec![];
    let mut push_msgs = |res: &mut SimnetResult, tool: &str, lines: &[(String, Option<(u32, u32)>)]| {
        let idx = match parsers.iter().position(|x| x.0 == tool) { Some(i) => i, None => { parsers.push((tool.to_string(), Parser::new(tool))); parsers.len() - 1 } };
        for (t, n) in lines { if let Some(m) = parsers[idx].1.feed(t, &timeutil::now().hms(), *n) { res.msgs.push(m); } }
    };
    let finish = |run: &mut Option<Run>, _res: &SimnetResult, status: &str| {
        if let Some(r) = run.as_ref() { r.finish(status, if status == "ok" { None } else { r.steps.iter().rev().find(|x| x.rc != Some(0)).map(|x| x.n) }); }
    };
    let designs: Vec<String> = cfg.designs.iter().map(|p| s(p)).collect();
    let cwd = cfg.dir.clone();
    let to = |secs: u64| Some(Duration::from_secs(secs));
    let step = |run: &mut Option<Run>, tool: &str, exe: &Path, args: &[String], stdout: Option<&Path>, timeout: Option<Duration>, watch: Option<(&Path, u64)>| -> StepOut {
        let buf: Lines = Arc::new(Mutex::new(vec![]));
        let make = collector(buf.clone());
        let local = AtomicBool::new(false);
        let done = AtomicBool::new(false);
        let capped = AtomicBool::new(false);
        let r = std::thread::scope(|sc| {
            sc.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    if cancel.map_or(false, |c| c.load(Ordering::Relaxed)) { local.store(true, Ordering::Relaxed); }
                    if let Some((f, cap)) = watch { if file_len(f) > cap { capped.store(true, Ordering::Relaxed); local.store(true, Ordering::Relaxed); } }
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
            let x = Exec { tool, exe, args, cwd: &cwd, stdin: None, stdout_file: stdout, timeout, cancel: Some(&local), low_priority: false, env: &[] };
            let r = exec::run(run, &x, &make);
            done.store(true, Ordering::Relaxed);
            r
        });
        let lines = buf.lock().unwrap().clone();
        // a short run can end before the watcher has looked: check the size once more
        let over = watch.map_or(false, |(f, cap)| file_len(f) > cap);
        StepOut { r, lines, capped: capped.load(Ordering::Relaxed) || over }
    };
    let fail_step = |res: &mut SimnetResult, name: &str, so: &StepOut, tool: &str| {
        let why = so.r.error.clone().unwrap_or_else(|| if so.r.timed_out { "it took too long and was stopped".into() } else if so.r.cancelled { "it was cancelled".into() } else { format!("it exited with code {}", so.r.info.rc.map_or("none".to_string(), |c| c.to_string())) });
        res.msgs.push(Msg::generic(Sev::Error, tool, format!("{name}: {why}"), &timeutil::now().hms(), None, None));
    };

    // 1. RTL simulation of the same testbench
    log("RTL simulation ...");
    let mut a: Vec<String> = vec!["-g2012".into(), "-s".into(), tb_mod.clone(), "-o".into(), s(&rtl_vvp), s(&tb_path)];
    a.extend(designs.iter().cloned());
    dump_args(&mut a, &res.rtl_vcd, "netlist_rtl_dump.v");
    let _ = crate::fsx::remove_file(&res.rtl_vcd);
    if let Some(f) = &own_dump { let _ = crate::fsx::remove_file(f); }
    let so = step(&mut run, "iverilog", &tools.iverilog, &a, None, to(120), None);
    push_msgs(&mut res, "iverilog", &so.lines);
    res.times.push(("iverilog (RTL)".into(), so.r.info.secs));
    if !so.r.info.ok { fail_step(&mut res, "iverilog (RTL)", &so, "iverilog"); finish(&mut run, &res, "failed"); res.exit = 1; return Ok(res); }
    let so = step(&mut run, "vvp", &tools.vvp, &[s(&rtl_vvp), format!("+vcd={}", s(&res.rtl_vcd))], None, to(300), Some((own_dump.as_deref().unwrap_or(&res.rtl_vcd), o.vcd_cap)));
    take_dump(&res.rtl_vcd);
    push_msgs(&mut res, "vvp", &so.lines);
    res.times.push(("vvp (RTL)".into(), so.r.info.secs));
    res.rtl_result = tb_result(&so.lines);
    let rtl_faults = fault_lines(&so.lines);
    res.vcd_bytes.0 = file_len(&res.rtl_vcd);
    if so.capped { res.msgs.push(cap_msg("RTL", res.vcd_bytes.0, o.vcd_cap)); finish(&mut run, &res, "failed"); res.exit = 1; return Ok(res); }
    if !so.r.info.ok { fail_step(&mut res, "vvp (RTL)", &so, "vvp"); finish(&mut run, &res, "failed"); res.exit = 1; return Ok(res); }
    log(&format!("  {} ({:.1} s)", res.rtl_result.as_deref().unwrap_or("no TB RESULT line"), res.times.iter().map(|t| t.1).sum::<f32>()));

    // 2. the mapped netlist
    res.mapped = match &o.mapped_override { Some(p) => p.clone(), None => build.join(format!("{dut}_mapped.v")) };
    let resolved = pack::default_registry(tools).resolve(&proj).map_err(|e| e.to_string())?;
    let sim_models = resolved.sim_models.clone().ok_or_else(|| "the pack has no netlist step (PCK-010)".to_string())?;
    if o.mapped_override.is_none() {
        log("Yosys: writing the mapped netlist ...");
        let (ys, args) = netlist_script(&proj, tools, &cfg, &dut, &params, run.as_ref().map(|r| r.dir.as_path()))?;
        if let Some(r) = run.as_ref() { r.save_input(&ys, None); r.save_input(&tb_path, None); }
        let _ = crate::fsx::remove_file(&res.mapped);
        let so = step(&mut run, "yosys", &tools.yosys, &args, None, to(600), None);
        push_msgs(&mut res, "yosys", &so.lines);
        res.times.push(("yosys (netlist)".into(), so.r.info.secs));
        if !so.r.info.ok || !res.mapped.fs_is_file() { fail_step(&mut res, "yosys (netlist)", &so, "yosys"); finish(&mut run, &res, "failed"); res.exit = 1; return Ok(res); }
        let blocks = blocks_without_model(&res.mapped);
        if !blocks.is_empty() {
            log(&blocks_note(&blocks));
            without_blocks(&ys)?;
            if let Some(r) = run.as_ref() { r.save_input(&ys, None); }
            let _ = crate::fsx::remove_file(&res.mapped);
            let so = step(&mut run, "yosys", &tools.yosys, &args, None, to(600), None);
            res.times.push(("yosys (netlist, memory as logic)".into(), so.r.info.secs));
            if !so.r.info.ok || !res.mapped.fs_is_file() { push_msgs(&mut res, "yosys", &so.lines); fail_step(&mut res, "yosys (netlist)", &so, "yosys"); finish(&mut run, &res, "failed"); res.exit = 1; return Ok(res); }
            let left = blocks_without_model(&res.mapped);
            if !left.is_empty() { finish(&mut run, &res, "failed"); return Err(blocks_refusal(&left)); }
        }
        write_params(&res.mapped, &dut, &params)?;
    }

    // 3. netlist simulation with the same testbench
    log("netlist simulation ...");
    let mut a: Vec<String> = vec!["-g2012".into(), "-s".into(), tb_mod.clone(), "-o".into(), s(&net_vvp), s(&tb_path), s(&res.mapped), s(&sim_models)];
    if let Some((used, text)) = crate::fsx::read_to_string(&res.mapped).ok().and_then(|m| other_modules(&proj, &tb_text, &m)) {
        log(&format!("the testbench also uses {}: only {dut} is replaced by its netlist, the other modules run as they are written", used.join(", ")));
        let f = build.join("netlist_other.sv");
        crate::fsx::write(&f, text).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
        a.push(s(&f));
    }
    dump_args(&mut a, &res.net_vcd, "netlist_net_dump.v");
    let _ = crate::fsx::remove_file(&res.net_vcd);
    if let Some(f) = &own_dump { let _ = crate::fsx::remove_file(f); }
    let so = step(&mut run, "iverilog", &tools.iverilog, &a, None, to(120), None);
    push_msgs(&mut res, "iverilog", &so.lines);
    res.times.push(("iverilog (netlist)".into(), so.r.info.secs));
    if !so.r.info.ok {
        // the authority on a testbench that cannot run on the netlist: Icarus's own elaboration error
        let bind: Vec<&(String, Option<(u32, u32)>)> = so.lines.iter().filter(|l| l.0.contains("Unable to bind wire/reg/memory")).collect();
        if !bind.is_empty() {
            let mut nums: Vec<usize> = bind.iter().filter_map(|l| find_loc(&l.0).map(|x| x.1)).collect();
            nums.sort_unstable(); nums.dedup();
            let list = nums.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
            let alt = ports_variant_hint(&proj, &tb_name);
            let loc = nums.first().map(|n| (tb_name.clone(), *n));
            res.msgs.retain(|m| !(m.tool == "iverilog" && m.text.contains("Unable to bind")));
            res.msgs.push(sim_msg("SIM-001", format!("{tb_name} reaches into the design under test (lines {list}), and the mapped netlist has no such names. A testbench that is to run on the netlist can only use the ports. {alt}"), loc));
        } else { fail_step(&mut res, "iverilog (netlist)", &so, "iverilog"); }
        finish(&mut run, &res, "failed"); res.exit = 1; return Ok(res);
    }
    let so = step(&mut run, "vvp", &tools.vvp, &[s(&net_vvp), format!("+vcd={}", s(&res.net_vcd))], None, to(600), Some((own_dump.as_deref().unwrap_or(&res.net_vcd), o.vcd_cap)));
    take_dump(&res.net_vcd);
    push_msgs(&mut res, "vvp", &so.lines);
    res.times.push(("vvp (netlist)".into(), so.r.info.secs));
    res.net_result = tb_result(&so.lines);
    let net_faults = fault_lines(&so.lines);
    res.vcd_bytes.1 = file_len(&res.net_vcd);
    if so.capped { res.msgs.push(cap_msg("netlist", res.vcd_bytes.1, o.vcd_cap)); finish(&mut run, &res, "failed"); res.exit = 1; return Ok(res); }
    if !so.r.info.ok { fail_step(&mut res, "vvp (netlist)", &so, "vvp"); finish(&mut run, &res, "failed"); res.exit = 1; return Ok(res); }

    // 4. compare
    let (rv, nv) = (read_vcd(&res.rtl_vcd)?, read_vcd(&res.net_vcd)?);
    let rscope = root_scope(&rv);
    let top_names: Vec<String> = rv.vars.iter().filter(|v| v.scope == rscope).map(|v| v.name.clone()).collect();
    let named = o.clock.clone().or_else(|| ports.iter().find(|p| p.input && p.name.to_ascii_lowercase().contains("clk")).map(|p| p.name.clone()).filter(|n| top_names.contains(n)))
        .or_else(|| top_names.iter().find(|n| n.to_ascii_lowercase().contains("clk")).cloned());
    let clock = named.clone().unwrap_or_default();
    let signals: Vec<String> = o.signals.clone().unwrap_or_else(|| {
        let outs: Vec<String> = ports.iter().filter(|p| !p.input).map(|p| p.name.clone()).filter(|n| top_names.contains(n)).collect();
        if outs.is_empty() { top_names.iter().filter(|n| **n != clock).cloned().collect() } else { outs }
    });
    let c = match named {
        Some(clock) => compare_vcds(&rv, &nv, &CompareOpts { clock, signals, skip_edges: o.skip_edges }),
        None => { log("no clock in the testbench: the outputs are compared just before each change of the inputs"); compare_at(&rv, &nv, &signals, &settled_times(&rv, &nv, &signals), 0) }
    };
    for (sig, which) in &c.absent { res.msgs.push(sim_msg("SIM-003", format!("signal `{sig}` is missing from the {which} VCD; nothing was compared"), None)); }
    if c.absent.is_empty() && (c.n_mismatches > 0 || c.edges_differ.is_some()) {
        let mut txt = match c.first() {
            Some(f) => format!("{} differs at {} ps ({} {} of {}): netlist {}, RTL {}; {} differing samples in all", f.signal, grp(f.t_ps), if clock.is_empty() { "check" } else { "clock edge" }, f.edge, c.samples + c.skipped, f.net, f.rtl, c.n_mismatches),
            None => String::new(),
        };
        if let Some((r, n)) = c.edges_differ {
            let e = format!("the number of rising clock edges differs: RTL {r}, netlist {n}");
            if txt.is_empty() { txt = e; } else { txt.push_str(&format!(". Also: {e}")); }
        }
        res.msgs.push(sim_msg("SIM-002", txt, None));
    }
    if res.net_result.is_some() && !tb_passed(&res.net_result) {
        res.msgs.push(Msg::generic(Sev::Error, "vvp", format!("the testbench reports a failure on the netlist: {}", res.net_result.as_deref().unwrap_or("")), &timeutil::now().hms(), None, None));
    }
    // a testbench that prints no `TB RESULT` line at all is judged by the comparison, and by faults it reports for the netlist only
    let silent = res.rtl_result.is_none() && res.net_result.is_none();
    if silent && net_faults > rtl_faults {
        res.msgs.push(Msg::generic(Sev::Error, "vvp", format!("the testbench reports a failure on the netlist: {net_faults} line(s) with FAIL or ERROR, in the RTL run {rtl_faults}"), &timeutil::now().hms(), None, None));
    }
    let good = c.ok() && if silent { net_faults <= rtl_faults } else { tb_passed(&res.rtl_result) && tb_passed(&res.net_result) };
    res.exit = if good { 0 } else { 1 };
    res.compare = Some(c);
    finish(&mut run, &res, if good { "ok" } else { "failed" });
    if good { runlog::prune(dir, cfg.keep_runs); }
    Ok(res)
}

/// The Yosys step that writes the mapped netlist `<build>/<top>_mapped.v` (the pack's netlist template, else the Artix-7 one): writes
/// `<build>/netlist.ys` and returns it with the arguments of the Yosys call. Also used by the board simulator's netlist mode (G-13). `params`: values of
/// the top's parameters that replace the ones of the source.
pub fn netlist_script(proj: &Project, tools: &Tools, cfg: &Cfg, top: &str, params: &[(String, String)], run_dir: Option<&Path>) -> Result<(PathBuf, Vec<String>), String> {
    let resolved = pack::default_registry(tools).resolve(proj).map_err(|e| e.to_string())?;
    let tpl = resolved.netlist_template.as_ref().filter(|p| p.fs_is_file()).and_then(|p| crate::fsx::read_to_string(p).ok());
    let tpl = match tpl { Some(t) => t, None if resolved.needs_xray => ARTIX7_NETLIST_TPL.to_string(), None => return Err(format!("the pack `{}` has no netlist step (PCK-010)", resolved.pack.id)) };
    let mut ctx = Ctx::new(proj, tools, None, run_dir);
    (ctx.files, ctx.settings) = (resolved.files.clone(), resolved.settings.clone());
    ctx.top = top.to_string();
    ctx.read_sources = pack::read_sources(&cfg.dir, &cfg.designs, top);
    if !params.is_empty() {
        let slang = format!("read_slang --top {top}");
        if ctx.read_sources.contains(&slang) {
            let g: String = params.iter().map(|(n, v)| format!(" -G {n}={v}")).collect();
            ctx.read_sources = ctx.read_sources.replace(&slang, &format!("{slang}{g}"));
        } else {
            for (n, v) in params { ctx.read_sources.push_str(&format!("\nchparam -set {n} {v} {top}")); }
        }
    }
    let script = ctx.fill_script(&tpl).map_err(|e| e.to_string())?;
    let ys = cfg.build.join("netlist.ys");
    crate::fsx::write(&ys, script).map_err(|e| format!("cannot write {}: {e}", ys.display()))?;
    let args = resolved.netlist.as_ref().map(|c| c.args.clone()).unwrap_or_else(|| vec![ys.display().to_string()]);
    Ok((ys, args))
}

/// Blocks of the chip that the cell models of Yosys have as empty boxes: a netlist with one of them reads x or z where the design reads its memory, which
/// was reported as a fault of the design (1.0.0 to 1.0.4). Returns the kinds found in the written netlist, each once.
pub fn blocks_without_model(mapped: &Path) -> Vec<String> {
    const EMPTY: &[&str] = &["RAMB18E1", "RAMB36E1", "FIFO18E1", "FIFO36E1",
        "SP", "SPX9", "SDP", "SDPX9", "SDPB", "SDPX9B", "DP", "DPX9", "DPB", "DPX9B", "pROM", "pROMX9", "MULT9X9", "MULT18X18", "MULT36X36", "MULTALU18X18", "MULTALU36X18", "MULTADDALU18X18", "ALU54D"];
    let t = crate::fsx::read_to_string(mapped).unwrap_or_default();
    let mut v: Vec<String> = vec![];
    for l in t.lines() {
        let w: String = l.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let rest = l.trim_start()[w.len()..].trim_start();
        // an instance: the type, then `#(` or the instance's name; not a net or a port of that name
        if EMPTY.contains(&w.as_str()) && !rest.is_empty() && !rest.starts_with(['=', ',', ';', ')']) && !v.contains(&w) { v.push(w); }
    }
    v
}

/// Changes the written Yosys script so that memories and multipliers are made of logic, which has models.
pub fn without_blocks(ys: &Path) -> Result<(), String> {
    let t = crate::fsx::read_to_string(ys).map_err(|e| format!("cannot read {}: {e}", ys.display()))?;
    crate::fsx::write(ys, t.replace("synth_xilinx ", "synth_xilinx -nobram ").replace("synth_gowin ", "synth_gowin -nobram -nodsp ")).map_err(|e| format!("cannot write {}: {e}", ys.display()))
}

pub fn blocks_note(blocks: &[String]) -> String { format!("  {} has no simulation model: for this simulation only, the netlist is made again with logic in its place", blocks.join(", ")) }
pub fn blocks_refusal(blocks: &[String]) -> String { format!("the design places {} by name, which has no simulation model: the netlist simulation is not offered for it. Run Simulation is not affected.", blocks.join(", ")) }

/// `declare_params` on the written netlist.
pub fn write_params(mapped: &Path, top: &str, params: &[(String, String)]) -> Result<(), String> {
    if params.is_empty() { return Ok(()); }
    let t = crate::fsx::read_to_string(mapped).map_err(|e| format!("cannot read {}: {e}", mapped.display()))?;
    crate::fsx::write(mapped, declare_params(&t, top, params)).map_err(|e| format!("cannot write {}: {e}", mapped.display()))
}

/// The cell models the netlist simulation needs (the pack's `sim_models`).
pub fn sim_models(proj: &Project, tools: &Tools) -> Result<PathBuf, String> {
    let resolved = pack::default_registry(tools).resolve(proj).map_err(|e| e.to_string())?;
    resolved.sim_models.clone().ok_or_else(|| "the pack has no netlist step (PCK-010)".to_string())
}

fn cap_msg(which: &str, bytes: u64, cap: u64) -> Msg {
    let cap_txt = if cap >= 1024 * 1024 { format!("{} MiB", cap / (1024 * 1024)) } else { format!("{} bytes", grp(cap)) };
    sim_msg("SIM-004", format!("the {which} VCD passed the cap of {cap_txt} ({} bytes written) and the simulation was stopped. Raise the cap with the project key netlist_vcd_cap_mb or the option --vcd-cap-mb, or shorten the testbench.", grp(bytes)), None)
}

/// The sentence that tells which testbench to use instead.
fn ports_variant_hint(p: &Project, current: &str) -> String {
    let sim_top = p.get("sim_top").unwrap_or("");
    let ports = p.docs.iter().find(|d| d.name == format!("{sim_top}_ports.sv") || d.name == format!("{sim_top}_ports.v")).map(|d| d.name.clone());
    match ports {
        Some(n) if n != current => format!("Use {n} (a testbench that checks the ports only) or set netlist_tb=<file> in similera.proj."),
        _ => "Write a copy of the testbench that checks the ports only (for example <name>_ports.sv) and set netlist_tb=<file> in similera.proj.".into(),
    }
}

// ------------------------------------------------------------------------------------------------------------------ command line

fn opt(a: &[String], name: &str) -> Option<String> { a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).cloned() }

pub const USAGE: &str = "usage: similera-cli simulate-netlist <project-dir> [--bundle <dir>] [--tb <file>] [--no-scan] [--vcd-cap-mb <n>] [--signals a,b,c] [--clock <name>] [--skip-edges <n>]";

/// `similera-cli simulate-netlist <project-dir>`: exit 0 if the testbench passes on the RTL and on the netlist and the compare has no mismatch; 1 for a
/// mismatch, a missing signal, a refused testbench (SIM-001), a VCD over the cap (SIM-004) or a tool failure; 2 usage; 3 no tool bundle.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("{USAGE}"); return 2 };
    let explicit = opt(a, "--bundle").map(PathBuf::from);
    let Some(b) = crate::bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
    let proj_cap = Project::load(Path::new(dir)).ok().and_then(|p| p.get("netlist_vcd_cap_mb").and_then(|v| v.trim().parse::<u64>().ok()));
    let mut o = Opts::default();
    if let Some(mb) = opt(a, "--vcd-cap-mb").and_then(|v| v.parse::<u64>().ok()).or(proj_cap) { o.vcd_cap = mb * 1024 * 1024; }
    if a.iter().any(|x| x == "--no-scan") { o.prescan = false; }
    if let Some(n) = opt(a, "--skip-edges").and_then(|v| v.parse::<usize>().ok()) { o.skip_edges = n; }
    o.tb = opt(a, "--tb").map(PathBuf::from);
    o.clock = opt(a, "--clock");
    o.signals = opt(a, "--signals").map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect());
    println!("Simulate mapped netlist (post-synthesis functional simulation)");
    let res = match run(Path::new(dir), &Tools::from_bundle(&b), &o, None, &mut |l| println!("{l}")) { Ok(r) => r, Err(e) => { eprintln!("{e}"); return if e.contains("PCK-") { 5 } else { 1 } } };
    for m in &res.msgs {
        if m.sev >= Sev::Important || m.id.starts_with("SIM-") {
            println!("{}: [{}] {}", m.sev.label(), m.id, m.text);
            if let Some(h) = crate::explain::hint_of(m) { println!("    hint: {h}"); }
        }
    }
    for (n, secs) in &res.times { println!("  {n}: {secs:.1} s"); }
    if let Some(r) = &res.rtl_result { println!("RTL: {r}"); }
    if let Some(r) = &res.net_result { println!("netlist: {r}"); }
    if res.vcd_bytes.0 > 0 || res.vcd_bytes.1 > 0 { println!("VCD files: RTL {} bytes, netlist {} bytes", grp(res.vcd_bytes.0), grp(res.vcd_bytes.1)); }
    if let Some(c) = &res.compare {
        println!("{}", c.summary_line());
        if let Some(n) = c.skipped_note() { println!("{n}"); }
        println!("x/z samples: RTL {}, netlist {}", c.x_rtl, c.x_net);
        println!("compared: {}", c.signals.join(", "));
        if let Some(f) = c.first() { println!("first mismatch: {} at {} ps, netlist {}, RTL {}", f.signal, grp(f.t_ps), f.net, f.rtl); }
        if let Some((r, n)) = c.edges_differ { println!("rising clock edges: RTL {r}, netlist {n}"); }
    }
    if let Some(d) = &res.run_dir { println!("run folder: {}", d.display()); }
    println!("{NOTE_N1}");
    res.exit
}

/// `similera-cli paths <report.json>`: the path table of a nextpnr `--report` JSON (type, delay, net or cell, source) with the slack of each path,
/// and the stamp as the last line (spec 5.2 (a); `similera-cli report --paths` re-runs nextpnr to make the JSON, this reads one that exists).
pub fn paths_cli(a: &[String]) -> i32 {
    let Some(f) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("usage: similera-cli paths <report.json>"); return 2 };
    let text = match crate::fsx::read(f) { Ok(b) => String::from_utf8_lossy(&b).to_string(), Err(e) => { eprintln!("cannot read {f}: {e}"); return 1 } };
    match paths_text(&text) { Ok(t) => { print!("{t}"); 0 } Err(e) => { eprintln!("{e}"); 1 } }
}

pub fn paths_text(json: &str) -> Result<String, String> {
    let (clocks, _, paths) = crate::report::parse_report_json(json)?;
    let mut o = String::new();
    for c in &clocks { o.push_str(&format!("clock {}: {:.2} MHz achieved, {:.2} MHz target\n", c.clock, c.achieved_mhz, c.target_mhz)); }
    if paths.is_empty() { o.push_str("no critical paths in this report (run nextpnr with --report)\n"); }
    for (i, p) in paths.iter().enumerate() {
        o.push_str(&format!("path {}: {} -> {}  {:.3} ns{}\n", i + 1, p.from_clock, p.to_clock, p.total_ns, p.slack_ns().map_or(String::new(), |s| format!("  slack {s:+.3} ns"))));
        for s in &p.segs { o.push_str(&format!("  {:<9} {:>7.3} ns  {}\n", s.kind, s.delay_ns, s.net.as_deref().unwrap_or(&s.from_cell))); }
    }
    o.push_str(crate::report::STAMP); o.push('\n');
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value4::V4;

    fn k(v: u64, w: u8) -> V4 { V4::known(v, w) }

    #[test]
    fn the_testbench_s_parameters_are_read_and_declared_in_the_netlist() {
        let ps = vec![("W".to_string(), "24".to_string()), ("N".to_string(), "4".to_string())];
        let f = |tb: &str| testbench_params(tb, "led4", &ps).map(|v| v.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(" "));
        assert_eq!(f("module tb; led4 dut (.clk(clk)); endmodule").unwrap(), "");
        assert_eq!(f("module tb_led4; // led4 #(.W(3))\n led4 #(.W(6)) dut (.clk(clk)); endmodule").unwrap(), "W=6");
        assert_eq!(f("module tb; localparam BITS = 5; led4 #(.N(2*(BITS-1)), .W(BITS+1)) dut (.clk(clk)); endmodule").unwrap(), "N=8 W=6");
        assert_eq!(f("module tb; led4 #(7, 2) dut (clk); endmodule").unwrap(), "W=7 N=2");
        assert!(f("module tb; led4 #(.W($clog2(X))) dut (clk); endmodule").unwrap_err().contains("parameter W of led4"));
        let n = declare_params("module led4(clk, led);\n  input clk;\nendmodule\n", "led4", &[("W".into(), "6".into())]);
        assert!(n.starts_with("module led4(clk, led);\n  parameter W = 6;") && n.contains("\n  input clk;"), "{n}");
    }
    /// A VCD with a clock (period 20 ns) and the given signals, one value per 10 ns step.
    fn make(sigs: Vec<(&str, u8, Vec<V4>)>) -> String {
        let n = sigs.iter().map(|s| s.2.len()).max().unwrap_or(0);
        let clk: Vec<V4> = (0..n).map(|i| k((i % 2) as u64, 1)).collect();
        let mut all = vec![("clk".to_string(), 1u8, clk)];
        for (name, w, v) in sigs { all.push((name.to_string(), w, v)); }
        vcd::write(&all, 10, (n as u32) * 10)
    }
    fn cmp(a: &str, b: &str, sigs: &[&str]) -> Compare {
        compare_vcds(&vcd::parse(a).unwrap(), &vcd::parse(b).unwrap(), &CompareOpts { clock: "clk".into(), signals: sigs.iter().map(|s| s.to_string()).collect(), skip_edges: 0 })
    }
    fn series(vals: &[u64], w: u8) -> Vec<V4> { vals.iter().map(|v| k(*v, w)).collect() }

    #[test]
    fn equal_traces_have_no_mismatch() {
        let a = make(vec![("q", 4, series(&[0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6], 4))]);
        let c = cmp(&a, &a, &["q"]);
        assert!(c.ok(), "{c:?}");
        assert_eq!(c.samples, 6); // the clock rises at 10, 30, 50, 70, 90 and 110 ns
        assert_eq!(c.summary_line(), format!("compare: {} samples, 1 signals, 0 mismatches", c.samples));
    }

    #[test]
    fn a_differing_value_is_reported_at_the_sample_time() {
        let a = make(vec![("q", 4, series(&[0, 1, 1, 2, 2, 3, 3, 4], 4))]);
        let b = make(vec![("q", 4, series(&[0, 1, 1, 2, 9, 3, 3, 4], 4))]);
        let c = cmp(&a, &b, &["q"]);
        assert_eq!(c.n_mismatches, 1, "{c:?}");
        let f = c.first().unwrap();
        // step 4 (40 ns) differs (the value changed at 40 ns) and is sampled 1 ps before the edge at 50 ns
        assert_eq!((f.signal.as_str(), f.rtl.as_str(), f.net.as_str()), ("q", "10", "1001"));
        assert_eq!((f.t_ps, f.edge), (49_999, 3));
        assert!(!c.ok());
    }

    #[test]
    fn a_signal_missing_from_either_vcd_fails() {
        let a = make(vec![("q", 4, series(&[0, 1, 2, 3], 4)), ("r", 1, series(&[0, 1, 0, 1], 1))]);
        let b = make(vec![("q", 4, series(&[0, 1, 2, 3], 4))]);
        let c = cmp(&a, &b, &["q", "r"]);
        assert_eq!(c.absent, vec![("r".to_string(), "netlist")]);
        assert!(!c.ok());
        let c2 = cmp(&b, &a, &["q", "r"]);
        assert_eq!(c2.absent, vec![("r".to_string(), "RTL")]);
        // the clock too
        let nocl = "$timescale 1ns $end\n$scope module t $end\n$var wire 4 ! q $end\n$upscope $end\n$enddefinitions $end\n#0\nb0 !\n";
        let c3 = cmp(&a, nocl, &["q"]);
        assert!(c3.absent.iter().any(|x| x.0 == "clk"));
    }

    #[test]
    fn x_matches_only_x_and_is_counted() {
        let ax = vec![V4::all_x(4), k(1, 4), k(1, 4), k(2, 4), k(2, 4), k(3, 4), k(3, 4), k(4, 4)];
        let a = make(vec![("q", 4, ax.clone())]);
        let zero = vec![k(0, 4), k(1, 4), k(1, 4), k(2, 4), k(2, 4), k(3, 4), k(3, 4), k(4, 4)];
        let b = make(vec![("q", 4, zero)]);
        // the first sample (before the edge at 10 ns... = step 0) is x in one trace and 0 in the other
        let c = cmp(&a, &b, &["q"]);
        assert_eq!(c.n_mismatches, 1, "{c:?}");
        assert_eq!(c.x_rtl, 1);
        assert_eq!(c.x_net, 0);
        // x against x matches, and is counted on both sides
        let c = cmp(&a, &a, &["q"]);
        assert!(c.ok());
        assert_eq!((c.x_rtl, c.x_net), (1, 1));
        // z is not x
        let az = vec![V4::all_z(4), k(1, 4), k(1, 4), k(2, 4), k(2, 4), k(3, 4), k(3, 4), k(4, 4)];
        let z = make(vec![("q", 4, az)]);
        let c = cmp(&a, &z, &["q"]);
        assert_eq!(c.n_mismatches, 1, "x and z differ: {c:?}");
        assert_eq!(c.x_rtl, 1);
        assert_eq!(c.x_net, 1, "z counts as unknown on its own side");
    }

    #[test]
    fn headers_dates_and_timescales_are_ignored() {
        let a = make(vec![("q", 4, series(&[0, 1, 1, 2, 2, 3, 3, 4], 4))]);
        // the same data in picoseconds with another header
        let mut b = String::new();
        for l in a.lines() {
            if l.starts_with("$timescale") { b.push_str("$timescale 1ps $end\n"); }
            else if l.starts_with("$date") { b.push_str("$date Mon Jan 1 2001 $end\n"); }
            else if l.starts_with("$version") { b.push_str("$version some other simulator $end\n"); }
            else if let Some(t) = l.strip_prefix('#') { b.push_str(&format!("#{}\n", t.parse::<u64>().unwrap() * 1000)); }
            else { b.push_str(l); b.push('\n'); }
        }
        let c = cmp(&a, &b, &["q"]);
        assert!(c.ok(), "{c:?}");
    }

    #[test]
    fn leading_edges_can_be_skipped() {
        let ax = vec![V4::all_x(4), k(1, 4), k(1, 4), k(2, 4), k(2, 4), k(3, 4), k(3, 4), k(4, 4)];
        let a = vcd::parse(&make(vec![("q", 4, ax)])).unwrap();
        let b = vcd::parse(&make(vec![("q", 4, series(&[0, 1, 1, 2, 2, 3, 3, 4], 4))])).unwrap();
        let o = |skip| CompareOpts { clock: "clk".into(), signals: vec!["q".into()], skip_edges: skip };
        let c0 = compare_vcds(&a, &b, &o(0));
        assert_eq!((c0.samples, c0.n_mismatches, c0.skipped), (4, 1, 0));
        let c1 = compare_vcds(&a, &b, &o(1));
        assert_eq!((c1.samples, c1.n_mismatches, c1.skipped), (3, 0, 1));
        assert!(c1.ok() && c1.skipped_note().unwrap().contains("first 1 clock edge"));
        assert_eq!(c1.x_rtl, 0, "the skipped sample is not counted");
        // later mismatches keep their absolute edge number
        let bad = vcd::parse(&make(vec![("q", 4, series(&[0, 1, 1, 2, 9, 3, 3, 4], 4))])).unwrap();
        let ok = vcd::parse(&make(vec![("q", 4, series(&[0, 1, 1, 2, 2, 3, 3, 4], 4))])).unwrap();
        assert_eq!(compare_vcds(&ok, &bad, &o(1)).first().map(|m| m.edge), Some(3));
    }

    #[test]
    fn a_different_number_of_clock_edges_is_a_mismatch() {
        let a = make(vec![("q", 4, series(&[0, 1, 2, 3, 4, 5, 6, 7], 4))]);
        let b = make(vec![("q", 4, series(&[0, 1, 2, 3, 4, 5], 4))]);
        let c = cmp(&a, &b, &["q"]);
        assert_eq!(c.edges_differ, Some((4, 3)));
        assert!(!c.ok(), "{c:?}");
        // the values are still compared at the RTL edges, so a value mismatch stays visible as such
        let b2 = make(vec![("q", 4, series(&[0, 1, 1, 2, 9, 3], 4))]);
        let a2 = make(vec![("q", 4, series(&[0, 1, 1, 2, 2, 3, 3, 4], 4))]);
        let c2 = cmp(&a2, &b2, &["q"]);
        assert_eq!(c2.edges_differ, Some((4, 3)));
        assert_eq!(c2.first().map(|m| (m.signal.as_str(), m.t_ps)), Some(("q", 49_999)), "{c2:?}");
    }

    #[test]
    fn grouping() { assert_eq!((grp(44999), grp(7), grp(1234567), grp(200)), ("44,999".into(), "7".into(), "1,234,567".into(), "200".into())); }

    const TB_FULL: &str = include_str!("../tests/fixtures/mini-cpu/tb_mini_cpu.sv");
    const TB_PORTS: &str = include_str!("../tests/fixtures/mini-cpu/tb_mini_cpu_ports.sv");
    const MINI_CPU: &str = include_str!("../tests/fixtures/mini-cpu/mini_cpu.sv");

    #[test]
    fn the_hierarchical_testbench_is_found_and_the_ports_one_is_clean() {
        let mods = vec!["mini_cpu".to_string(), "mini_ram".to_string()];
        let inst = instances_of(TB_FULL, &mods);
        assert_eq!(inst, vec![("mini_cpu".to_string(), "dut".to_string())]);
        assert_eq!(instances_of(TB_PORTS, &mods), vec![("mini_cpu".to_string(), "dut".to_string())]);
        let ports: Vec<String> = project::parse_ports(MINI_CPU, "mini_cpu").iter().map(|p| p.name.clone()).collect();
        assert!(ports.contains(&"out_reg".to_string()) && ports.contains(&"clk".to_string()), "{ports:?}");
        // the lines named by Icarus's three errors [M probe TS]
        assert_eq!(hierarchical_refs(TB_FULL, "dut", &ports), vec![69, 70, 102]);
        assert!(hierarchical_refs(TB_PORTS, "dut", &ports).is_empty());
    }

    #[test]
    fn comments_do_not_count_and_ports_are_fine() {
        let tb = "module t; mini_cpu #(.W(4)) dut (.clk(c));\n// dut.u_ram.mem[0] is in a comment\n/* dut.a.b */ wire x = dut.out_reg;\nwire y = dut.u_ram.mem;\nendmodule\n";
        let inst = instances_of(tb, &["mini_cpu".to_string()]);
        assert_eq!(inst, vec![("mini_cpu".to_string(), "dut".to_string())]);
        assert_eq!(hierarchical_refs(tb, "dut", &["clk".into(), "out_reg".into()]), vec![4]);
        assert_eq!(hierarchical_refs(tb, "dut", &[]), vec![4], "without a port list only two-level names count");
    }

    #[test]
    fn lut_cells_and_the_mutation_helper() {
        let src = "module m();\n  LUT6 #(\n    .INIT(64'h0003000500000000)\n  ) _087_ (\n    .I0(a)\n  );\n  LUT1 #(\n    .INIT(2'h1)\n  ) _114_ (\n    .I0(a)\n  );\n  FDRE #(\n    .INIT(1'h0)\n  ) q (\n  );\nendmodule\n";
        assert_eq!(lut_cells(src), vec!["_087_".to_string(), "_114_".to_string()]);
        let m = invert_lut_init(src, "_087_").unwrap();
        assert!(m.contains("64'hFFFCFFFAFFFFFFFF"), "{m}");
        assert!(m.contains("2'h1"), "the other LUT is untouched");
        let m1 = invert_lut_init(src, "_114_").unwrap();
        assert!(m1.contains("2'h2"), "{m1}");
        assert!(invert_lut_init(src, "nope").is_none());
    }

    #[test]
    fn paths_table_of_the_stored_report_ends_with_the_stamp() {
        const REPORT: &str = include_str!("../tests/fixtures/logs/n_F_report.json");
        let t = paths_text(REPORT).unwrap();
        assert_eq!(t.lines().last(), Some("Estimates, not vendor timing."));
        let (_, _, p) = crate::report::parse_report_json(REPORT).unwrap();
        let segs: usize = p.iter().map(|x| x.segs.len()).sum();
        assert_eq!(segs, 19, "the stored led4 report has 19 path segments [M]");
        let seg_lines = t.lines().filter(|l| l.starts_with("  ") && l.contains(" ns ")).count();
        assert_eq!(seg_lines, 19);
        for path in &p { if let Some(s) = path.slack_ns() { assert!((s - (1000.0 / path.target_mhz - path.segs.iter().map(|x| x.delay_ns).sum::<f64>())).abs() < 0.01); } }
        assert!(t.contains("slack"));
    }

    #[test]
    fn the_sim_rows_follow_the_spec_table() {
        let ids: Vec<&str> = SIM_ROWS.iter().map(|r| r.0).collect();
        assert_eq!(ids, vec!["SIM-001", "SIM-002", "SIM-003", "SIM-004"]);
        assert_eq!(SIM_ROWS[0].2, Sev::Warning);
        assert_eq!(SIM_ROWS[1].2, Sev::Important);
        assert_eq!(SIM_ROWS[3].1, "vcd-too-large");
    }
}

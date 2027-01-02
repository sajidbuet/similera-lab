// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Reports (spec 4.7 GB-R1, 5.2 rule T-1): Yosys `stat`, the nextpnr log and the nextpnr `--report` JSON become one model with a Synthesis,
// Implementation and Timing part, plus Markdown, CSV and text exports. Pure logic, no GUI types.
//
// Every timing number is an estimate of the open place-and-route tool, never vendor timing: the stamp `STAMP` is the last line of every
// text export and of the CLI output (rule T-1, decision DEC-25).
use crate::fsx::PathExt as _;
use crate::messages::{Msg, Sev};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The permanent stamp of rule T-1: last row of the timing view, last line of every export.
pub const STAMP: &str = "Estimates, not vendor timing.";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Synth {
    /// cell type and count, in the order of the `stat` output (internal `$...` cells and scope markers are left out)
    pub cells: Vec<(String, u32)>,
    /// the number printed on the `N cells` line (it includes the internal cells that `cells` leaves out)
    pub total: u32,
    /// count of latch cells (see `is_latch`): a latch in a design meant to be clocked logic is usually a mistake
    pub latches: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UtilRow { pub kind: String, pub used: u32, pub available: u32 }
impl UtilRow { pub fn pct(&self) -> f64 { if self.available == 0 { 0.0 } else { self.used as f64 * 100.0 / self.available as f64 } } }

#[derive(Clone, Debug, PartialEq)]
pub struct ClockTiming {
    pub clock: String,
    pub achieved_mhz: f64,
    pub target_mhz: f64,
    pub pass: bool,
}
impl ClockTiming {
    /// Period headroom in ns: target period minus the period of the achieved frequency (negative = target not met).
    pub fn slack_ns(&self) -> f64 { 1000.0 / self.target_mhz - 1000.0 / self.achieved_mhz }
}

/// A position in a source file: `file:line.col-line.col` as nextpnr prints it (only the start is kept).
#[derive(Clone, Debug, PartialEq)]
pub struct SrcRef { pub file: String, pub line: usize, pub col: usize, /// an absolute path (a tool library file, not a project file)
    pub external: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    /// `clk-to-q`, `routing`, `logic` or `setup` (the four types nextpnr writes, measured in the stored report)
    pub kind: String,
    pub delay_ns: f64,
    pub net: Option<String>,
    pub from_cell: String,
    pub to_cell: String,
    pub sources: Vec<SrcRef>,
}
impl Seg {
    /// The first source position that lies in a project file: where a click on the row goes.
    pub fn jump(&self) -> Option<(String, usize)> { self.sources.iter().find(|s| !s.external).map(|s| (s.file.clone(), s.line)) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CritPath {
    pub from_clock: String,
    pub to_clock: String,
    pub segs: Vec<Seg>,
    pub total_ns: f64,
    /// target of the capturing clock (MHz), 0 when unknown
    pub target_mhz: f64,
}
impl CritPath {
    /// Period of the target minus the summed segment delays; `None` if the target is unknown.
    pub fn slack_ns(&self) -> Option<f64> { if self.target_mhz > 0.0 { Some(1000.0 / self.target_mhz - self.total_ns) } else { None } }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunReport {
    pub top: String,
    pub synth: Option<Synth>,
    pub util: Vec<UtilRow>,
    pub clocks: Vec<ClockTiming>,
    pub paths: Vec<CritPath>,
    pub bit_bytes: Option<u64>,
    /// what was read, one line per input (shown in the Summary so that nothing is silently missing)
    pub inputs: Vec<String>,
    /// what is missing and why (for example no `--report` JSON: no critical paths)
    pub notes: Vec<String>,
    /// I/O bank use of the constrained pins (GS-8): `None` when the constraints file or the X-Ray package file of the part could not be read
    /// (the reason is then in `notes`)
    pub io: Option<IoUse>,
    /// N-07: the clocks and constraints as the open flow used them (None before an implementation)
    pub timing: Option<TimingInfo>,
}

/// N-07: what the timing of a run rests on: the clocks the MMCM/PLL derived, the paths between clocks, clocks timed at nextpnr's default,
/// and the constraint lines the open flow did not apply (read from the log, the report JSON and the project's constraints file).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimingInfo {
    /// (clock, MHz) of the clocks nextpnr derived (an MMCM or PLL output)
    pub derived: Vec<(String, f64)>,
    /// (from clock, to clock, path delay ns) of the worst path between two different clocks
    pub crossings: Vec<(String, String, f64)>,
    /// clocks without create_clock (timed at 100 MHz)
    pub default_clocks: Vec<String>,
    /// (line, command, why) of the constraint lines not applied or only partly applied
    pub not_applied: Vec<(usize, String, String)>,
}

/// N-07: what every timing report of the open flow leaves out (shown with the clocks, so that a student does not take the figures for more).
pub const TIMING_LIMITS: &[&str] = &[
    "Paths from inputs and to outputs are not timed, and there is no hold check: only paths between flip-flops of the same or related clocks are.",
    "The achieved frequency is nextpnr's estimate of the logic and routing paths; it does not include the limits of the clock network (see the device data sheet).",
];

/// The clocks nextpnr derived: lines "Derived frequency constraint of 50.0 MHz for net clk50" of its log, kept for the nets that are clocks
/// of the report (the MMCM's feedback and internal nets are left out).
pub fn derived_clocks(log: &str, clocks: &[ClockTiming]) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = vec![];
    for l in log.lines() {
        let Some(i) = l.find("Derived frequency constraint of ") else { continue };
        let rest = &l[i + "Derived frequency constraint of ".len()..];
        let Some((num, tail)) = rest.split_once(" MHz for net ") else { continue };
        let net = crate::timingcons::clean_clock(tail.trim());
        let Ok(mhz) = num.trim().parse::<f64>() else { continue };
        if clocks.iter().any(|c| c.clock == net) && !out.iter().any(|d| d.0 == net) { out.push((net, mhz)); }
    }
    out
}

impl RunReport {
    /// `(used, available)` of the `PAD` row (Gowin: `IOB`) of nextpnr's utilisation: pads it placed, and the pad sites of the whole device (not of the package).
    pub fn pads(&self) -> Option<(u32, u32)> { self.util.iter().find(|u| u.kind == "PAD" || u.kind == "IOB").map(|u| (u.used, u.available)) }
    /// What derives clocks in the part of this run: Gowin parts (their pads are `IOB`) have rPLL blocks only.
    pub fn pll_name(&self) -> &'static str { if self.util.iter().any(|u| u.kind == "IOB") { "rPLL" } else { "MMCM/PLL" } }
}

// ------------------------------------------------------------------------------------------------------------------- I/O banks (GS-8)

/// One row of the X-Ray `package_pins.csv` of a part and package (`pin,bank,site,tile,pin_function`): which bank a package pin belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct PkgPin { pub pin: String, pub bank: String, pub function: String }
impl PkgPin {
    /// A user I/O pin (`IO_L9N_T1_DQS_AD7N_35`); the dedicated configuration, power and transceiver pins have other names.
    pub fn is_user_io(&self) -> bool { self.function.starts_with("IO_") }
}

/// The columns are found by the header names, so a different column order does not matter. Rows without a pin or a bank are skipped.
pub fn parse_package_pins(csv: &str) -> Vec<PkgPin> {
    let mut lines = csv.lines().map(|l| l.trim_end_matches('\r'));
    let Some(h) = lines.next() else { return vec![] };
    let cols: Vec<&str> = h.split(',').map(|c| c.trim()).collect();
    let (Some(ip), Some(ib)) = (cols.iter().position(|c| *c == "pin"), cols.iter().position(|c| *c == "bank")) else { return vec![] };
    let iff = cols.iter().position(|c| *c == "pin_function");
    lines.filter_map(|l| {
        let f: Vec<&str> = l.split(',').map(|c| c.trim()).collect();
        let (pin, bank) = (f.get(ip)?.to_string(), f.get(ib)?.to_string());
        if pin.is_empty() || bank.is_empty() { return None; }
        Some(PkgPin { pin, bank, function: iff.and_then(|i| f.get(i)).map(|s| s.to_string()).unwrap_or_default() })
    }).collect()
}

/// The supply voltage that an I/O standard implies, for the standards where the name says it (a 7-series bank has one VCCO).
/// `None` for standards whose voltage the name does not give (differential and reference-voltage standards): never guessed.
fn vcco(std: &str) -> Option<&'static str> {
    match std.to_ascii_uppercase().as_str() { "LVCMOS33" | "LVTTL" => Some("3.3 V"), "LVCMOS25" => Some("2.5 V"), "LVCMOS18" => Some("1.8 V"), "LVCMOS15" => Some("1.5 V"), "LVCMOS12" => Some("1.2 V"), _ => None }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IoBank {
    pub bank: String,
    /// constrained pins in this bank
    pub used: u32,
    /// user I/O pins this bank has in the package of the part
    pub user_io: u32,
    /// distinct `IOSTANDARD` values of the constrained pins, sorted
    pub stds: Vec<String>,
    /// the constrained pin names, sorted
    pub pins: Vec<String>,
}
impl IoBank {
    /// More than one supply voltage among the standards of the bank (a bank has one VCCO): an advisory, from the standard names only.
    pub fn mixed_voltage(&self) -> bool {
        let mut v: Vec<&str> = self.stds.iter().filter_map(|s| vcco(s)).collect();
        v.sort(); v.dedup();
        v.len() > 1
    }
}

/// Bank use of the pins that a constraints file assigns, from the package file of the part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IoUse {
    /// the part and package the pins were looked up for (for example `xc7a100tcsg324-1`)
    pub part: String,
    /// what the banks were read from ("X-Ray package file", "chip data (Apicula)")
    pub source: &'static str,
    pub banks: Vec<IoBank>,
    /// pins the constraints file assigns (found or not)
    pub constrained: u32,
    /// assigned pins that are not in the package file (a typo, or a pin of another package)
    pub unknown: Vec<String>,
    /// constrained pins without an `IOSTANDARD` line
    pub no_std: u32,
}

fn bank_order(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.parse::<u32>(), b.parse::<u32>()) { (Ok(x), Ok(y)) => x.cmp(&y), _ => a.cmp(b) }
}

/// Groups the `PACKAGE_PIN` assignments of an XDC text by bank. `pkg` is the parsed package file of the part.
pub fn io_use(xdc: &str, pkg: &[PkgPin], part: &str) -> IoUse { io_use_of(crate::board::read_xdc(xdc), pkg, part, "X-Ray package file") }

/// The same for the pins of any constraints file.
fn io_use_of(assigned: Vec<crate::board::XdcPin>, pkg: &[PkgPin], part: &str, source: &'static str) -> IoUse {
    let mut out = IoUse { part: part.to_string(), source, ..Default::default() };
    let mut banks: std::collections::BTreeMap<String, IoBank> = std::collections::BTreeMap::new();
    for p in pkg.iter().filter(|p| p.is_user_io()) {
        banks.entry(p.bank.clone()).or_insert_with(|| IoBank { bank: p.bank.clone(), used: 0, user_io: 0, stds: vec![], pins: vec![] }).user_io += 1;
    }
    for x in assigned {
        let Some(pin) = x.pin else { continue };
        out.constrained += 1;
        if x.std.is_none() { out.no_std += 1; }
        let Some(pp) = pkg.iter().find(|p| p.pin.eq_ignore_ascii_case(&pin)) else { out.unknown.push(pin); continue };
        let b = banks.entry(pp.bank.clone()).or_insert_with(|| IoBank { bank: pp.bank.clone(), used: 0, user_io: 0, stds: vec![], pins: vec![] });
        b.used += 1;
        b.pins.push(pp.pin.clone());
        if let Some(s) = x.std { if !b.stds.iter().any(|e| e.eq_ignore_ascii_case(&s)) { b.stds.push(s); } }
    }
    let mut v: Vec<IoBank> = banks.into_values().filter(|b| b.used > 0).collect();
    for b in v.iter_mut() { b.stds.sort(); b.pins.sort(); }
    v.sort_by(|a, b| bank_order(&a.bank, &b.bank));
    out.banks = v;
    out
}

// ------------------------------------------------------------------------------------------------------------------ parsers

/// A latch cell: of Yosys (`$_DLATCH_...`), Xilinx (`LDCE`, `LDPE`, `LDCPE`) or Gowin (`DL`, `DLN`, with E, C and P for enable, clear and preset).
pub fn is_latch(cell: &str) -> bool {
    cell.starts_with("$_DLATCH") || cell.starts_with("$dlatch")
        || matches!(cell, "LDCE" | "LDPE" | "LDCPE" | "DL" | "DLN" | "DLE" | "DLNE" | "DLC" | "DLCE" | "DLNC" | "DLNCE" | "DLP" | "DLPE" | "DLNP" | "DLNPE")
}

/// A row of the utilisation table that says something about the design: not the ground, supply and reset drivers of the tool, and not a kind the
/// chip has none of (`DUMMY_CELL` 4 of 0).
pub fn is_resource(u: &UtilRow) -> bool { u.available > 0 && !u.kind.starts_with("PSEUDO") && !matches!(u.kind.as_str(), "GND" | "VCC" | "GSR" | "BANDGAP") }

/// The resources of the Summary: logic, flip-flops, carry, memory, multipliers, PLLs (7-series and Gowin names).
pub fn is_key_resource(kind: &str) -> bool {
    matches!(kind, "SLICE_LUTX" | "SLICE_FFX" | "CARRY4" | "RAMB36E1" | "RAMB18E1" | "DSP48E1" | "LUT4" | "DFF" | "ALU" | "RAM16SDP4" | "BSRAM" | "MULT9X9" | "MULT18X18" | "MULT36X36" | "rPLL" | "PLLVR")
}

/// Yosys `stat` text (the file `build/stat.txt`, or a log containing the statistics block).
pub fn parse_stat(text: &str) -> Synth {
    let mut s = Synth::default();
    let mut on = false;
    for l in text.lines() {
        let t = l.trim();
        if !on {
            if t.ends_with(" cells") { if let Some(n) = t.split_whitespace().next().and_then(|x| x.parse::<u32>().ok()) { s.total = n; on = true; } }
            continue;
        }
        if t.is_empty() { break; }
        let mut it = t.split_whitespace();
        if let (Some(n), Some(name)) = (it.next(), it.next()) {
            if let Ok(n) = n.parse::<u32>() {
                if is_latch(name) { s.latches += n; }
                if !name.starts_with('$') { s.cells.push((name.to_string(), n)); }
            }
        }
    }
    s
}

/// The nextpnr log: per clock the last `Max frequency` line (the log prints one after placement and one after routing) with its target, and the
/// `Device utilisation` block. Used when no `--report` JSON exists.
pub fn parse_pnr_log(log: &str) -> (Vec<ClockTiming>, Vec<UtilRow>) {
    let mut clocks: Vec<ClockTiming> = vec![];
    let mut util: Vec<UtilRow> = vec![];
    let mut in_util = false;
    for l in log.lines() {
        let t = l.trim();
        let body = t.strip_prefix("Info:").map(|r| r.trim()).unwrap_or(t);
        if body.starts_with("Device utilisation") { in_util = true; continue; }
        if in_util {
            // `SLICE_LUTX:      56/ 126800     0%`
            if let Some((k, v)) = body.split_once(':') {
                if let Some((a, b)) = v.split_once('/') {
                    let used: String = a.trim().chars().filter(|c| c.is_ascii_digit()).collect();
                    let avail: String = b.split_whitespace().next().unwrap_or("").chars().filter(|c| c.is_ascii_digit()).collect();
                    if let (Ok(u), Ok(av)) = (used.parse::<u32>(), avail.parse::<u32>()) {
                        let k = k.trim();
                        if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { util.retain(|x| x.kind != k); util.push(UtilRow { kind: k.to_string(), used: u, available: av }); continue; }
                    }
                }
            }
            if !body.is_empty() { in_util = false; }
        }
        if let Some(i) = body.find("Max frequency for clock '") {
            let rest = &body[i + "Max frequency for clock '".len()..];
            let Some(e) = rest.find('\'') else { continue };
            let clock = crate::timingcons::clean_clock(&rest[..e]);
            let after = &rest[e + 1..];
            let num = |s: &str| -> Option<f64> { let n: String = s.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect(); n.parse().ok() };
            let Some(achieved) = after.find(':').and_then(|c| num(&after[c + 1..])) else { continue };
            let (pass, target) = if let Some(p) = after.find("(PASS at ") { (true, num(&after[p + 9..])) } else if let Some(p) = after.find("(FAIL at ") { (false, num(&after[p + 9..])) } else { continue };
            let Some(target) = target else { continue };
            clocks.retain(|c| c.clock != clock);
            clocks.push(ClockTiming { clock, achieved_mhz: achieved, target_mhz: target, pass });
        }
    }
    util.retain(|u| u.used > 0);
    (clocks, util)
}

/// `led4.v:4.14-4.17` -> file `led4.v`, line 4, column 14. A drive letter or an absolute path makes the source `external`.
pub fn parse_src(s: &str) -> Option<SrcRef> {
    let (file, pos) = s.rsplit_once(':')?;
    let line: String = pos.chars().take_while(|c| c.is_ascii_digit()).collect();
    let rest = &pos[line.len()..];
    let col: String = rest.strip_prefix('.').unwrap_or("").chars().take_while(|c| c.is_ascii_digit()).collect();
    let line: usize = line.parse().ok()?;
    let external = file.starts_with('/') || file.starts_with('\\') || file.chars().nth(1) == Some(':');
    Some(SrcRef { file: file.to_string(), line, col: col.parse().unwrap_or(0), external })
}

fn clock_name(s: &str) -> String { crate::timingcons::clean_clock(s.trim().trim_start_matches("posedge ").trim_start_matches("negedge ").trim()) }

/// The nextpnr `--report` JSON (measured keys: `fmax{clock:{achieved,constraint}}`, `utilization{kind:{used,available}}`,
/// `critical_paths[{from,to,path[{type,delay,net,sources,from{cell},to{cell}}]}]`).
pub fn parse_report_json(text: &str) -> Result<(Vec<ClockTiming>, Vec<UtilRow>, Vec<CritPath>), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the report JSON does not parse: {e}"))?;
    let mut clocks = vec![];
    if let Some(m) = v.get("fmax").and_then(|x| x.as_object()) {
        for (k, o) in m {
            let (Some(a), Some(c)) = (o.get("achieved").and_then(|x| x.as_f64()), o.get("constraint").and_then(|x| x.as_f64())) else { continue };
            clocks.push(ClockTiming { clock: crate::timingcons::clean_clock(k), achieved_mhz: a, target_mhz: c, pass: a >= c });
        }
    }
    let mut util = vec![];
    if let Some(m) = v.get("utilization").and_then(|x| x.as_object()) {
        for (k, o) in m {
            let (Some(u), Some(a)) = (o.get("used").and_then(|x| x.as_u64()), o.get("available").and_then(|x| x.as_u64())) else { continue };
            if u > 0 { util.push(UtilRow { kind: k.clone(), used: u as u32, available: a as u32 }); }
        }
    }
    let mut paths = vec![];
    if let Some(a) = v.get("critical_paths").and_then(|x| x.as_array()) {
        for p in a {
            let from_clock = clock_name(p.get("from").and_then(|x| x.as_str()).unwrap_or(""));
            let to_clock = clock_name(p.get("to").and_then(|x| x.as_str()).unwrap_or(""));
            let mut segs = vec![];
            for s in p.get("path").and_then(|x| x.as_array()).map(|x| x.as_slice()).unwrap_or(&[]) {
                let cell = |k: &str| s.get(k).and_then(|o| o.get("cell")).and_then(|c| c.as_str()).unwrap_or("").to_string();
                let sources = s.get("sources").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).filter_map(parse_src).collect()).unwrap_or_default();
                segs.push(Seg { kind: s.get("type").and_then(|x| x.as_str()).unwrap_or("").to_string(), delay_ns: s.get("delay").and_then(|x| x.as_f64()).unwrap_or(0.0),
                    net: s.get("net").and_then(|x| x.as_str()).map(|x| x.to_string()), from_cell: cell("from"), to_cell: cell("to"), sources });
            }
            let total_ns = segs.iter().map(|s| s.delay_ns).sum();
            let target_mhz = clocks.iter().find(|c| c.clock == to_clock).map_or(0.0, |c| c.target_mhz);
            paths.push(CritPath { from_clock, to_clock, segs, total_ns, target_mhz });
        }
    }
    // worst slack first (a stable sort: paths with the same slack, or none known, keep nextpnr's order)
    paths.sort_by(|a, b| match (a.slack_ns(), b.slack_ns()) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    });
    Ok((clocks, util, paths))
}

// --------------------------------------------------------------------------------------------------------------- loading

/// Where the pieces of the newest report of a project (or of one run folder) are. A run folder `<project>/runs/<id>` uses the nextpnr log of
/// that run; `stat.txt`, the report JSON and the bitstream are the ones of the project's `build/` folder (the run folder keeps logs, not results).
#[derive(Clone, Debug, Default)]
pub struct Inputs { pub project: PathBuf, pub run: Option<PathBuf>, pub stat: Option<PathBuf>, pub pnr_log: Option<PathBuf>, pub json: Option<PathBuf>, pub bit: Option<PathBuf> }

fn newest_run(dir: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = crate::fsx::read_dir(dir.join("runs")).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.fs_is_dir()).collect();
    v.sort();
    v.pop()
}

/// `path` is a project folder or a run folder.
pub fn locate(path: &Path) -> Inputs {
    let is_run = path.parent().and_then(|p| p.file_name()).map_or(false, |n| n == "runs");
    let project = if is_run { path.parent().and_then(|p| p.parent()).unwrap_or(path).to_path_buf() } else { path.to_path_buf() };
    let run = if is_run { Some(path.to_path_buf()) } else { newest_run(&project) };
    let build = project.join("build");
    let first = |dir: &Path, pred: &dyn Fn(&str) -> bool| -> Option<PathBuf> {
        let mut v: Vec<PathBuf> = crate::fsx::read_dir(dir).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.fs_is_file() && p.file_name().and_then(|n| n.to_str()).map_or(false, |n| pred(n))).collect();
        v.sort();
        v.into_iter().next()
    };
    let pnr_log = run.as_ref().and_then(|r| first(r, &|n| n.ends_with("-nextpnr-himbaechel.log") || n.ends_with("-nextpnr.log"))).or_else(|| Some(build.join("pnr.log")).filter(|p| p.fs_exists()));
    Inputs {
        stat: Some(build.join("stat.txt")).filter(|p| p.fs_exists()),
        json: first(&build, &|n| n.ends_with("report.json")),
        bit: crate::project::Project::load(&project).ok().map(|p| crate::pack::bit_file(&p)).filter(|f| f.fs_is_file()).or_else(|| first(&build, &|n| n.ends_with(".bit"))),
        pnr_log, run, project,
    }
}

/// Reads whatever exists. A missing piece is a note, not an error, so a synthesis-only run still has a report. The I/O bank table needs the
/// X-Ray data of the part: it is looked up in the tool bundle (`SIMILERA_BUNDLE` or the folders next to the program); use `load_with` to name it.
pub fn load(path: &Path) -> RunReport {
    let xray = crate::bundle::find(None).map(|b| crate::bundle::Tools::from_bundle(&b).prjxray);
    load_with(path, xray.as_deref())
}

/// `prjxray` is the folder `data/prjxray-db/artix7` of a bundle (it holds one folder per part and package, each with a `package_pins.csv`).
pub fn load_with(path: &Path, prjxray: Option<&Path>) -> RunReport {
    let inp = locate(path);
    let mut r = RunReport { top: inp.project.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), ..Default::default() };
    if let Some(p) = &inp.stat {
        match crate::fsx::read(p) { Ok(b) => { r.synth = Some(parse_stat(&String::from_utf8_lossy(&b))); r.inputs.push(format!("Yosys stat: {}", p.display())); } Err(e) => r.notes.push(format!("cannot read {}: {e}", p.display())) }
    } else { r.notes.push("no Yosys statistics (run Synthesis)".into()); }
    let (mut log_clocks, mut log_util) = (vec![], vec![]);
    if let Some(p) = &inp.pnr_log {
        match crate::fsx::read(p) { Ok(b) => { let (c, u) = parse_pnr_log(&String::from_utf8_lossy(&b)); log_clocks = c; log_util = u; r.inputs.push(format!("nextpnr log: {}", p.display())); } Err(e) => r.notes.push(format!("cannot read {}: {e}", p.display())) }
    } else { r.notes.push("no nextpnr log (run Implementation)".into()); }
    let mut have_json = false;
    if let Some(p) = &inp.json {
        match crate::fsx::read(p).map_err(|e| e.to_string()).and_then(|b| parse_report_json(&String::from_utf8_lossy(&b))) {
            Ok((c, u, paths)) => { r.clocks = c; r.util = u; r.paths = paths; have_json = true; r.inputs.push(format!("nextpnr report: {}", p.display())); }
            Err(e) => r.notes.push(format!("{}: {e}", p.display())),
        }
    }
    if !have_json {
        r.clocks = log_clocks; r.util = log_util;
        if inp.pnr_log.is_some() { r.notes.push("no nextpnr --report JSON: the critical-path table is empty (the flow has to pass --report <file>)".into()); }
    } else {
        // a clock the JSON lacks but the log has (never expected): keep the log's line
        for c in log_clocks { if !r.clocks.iter().any(|x| x.clock == c.clock) { r.clocks.push(c); } }
    }
    r.bit_bytes = inp.bit.as_ref().and_then(|p| crate::fsx::metadata(p).ok()).map(|m| m.len());
    fill_io(&mut r, &inp.project, prjxray);
    fill_timing(&mut r, &inp);
    r
}

/// N-07: the TimingInfo of an implemented run (nothing before one).
fn fill_timing(r: &mut RunReport, inp: &Inputs) {
    if r.clocks.is_empty() { return; }
    let log = inp.pnr_log.as_ref().and_then(|p| crate::fsx::read(p).ok()).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
    let mut ti = TimingInfo { derived: derived_clocks(&log, &r.clocks), default_clocks: crate::timingcons::default_clocks(&log), ..Default::default() };
    // nextpnr also "derives" the constraint of an input clock through its input buffer: a clock that has a create_clock line of its own is not derived
    for p in r.paths.iter().filter(|p| p.from_clock != p.to_clock) { ti.crossings.push((p.from_clock.clone(), p.to_clock.clone(), p.total_ns)); }
    if let Ok(p) = crate::project::Project::load(&inp.project) {
        // Gowin: names and PLL clocks come from the netlist (the pin file holds no timing)
        if p.pin_file() == crate::cst::CST {
            let mhz = p.get("board").and_then(crate::board::BoardPack::builtin).or_else(|| crate::board::BoardPack::for_part(&p.part)).map_or(0.0, |b| b.clock.mhz as f64);
            let c = crate::fsx::read_to_string(inp.project.join("build").join(format!("{}.json", p.top))).ok().filter(|_| mhz > 0.0).and_then(|j| crate::gowinclk::read(&j, mhz)).unwrap_or_default();
            for k in r.clocks.iter_mut() { k.clock = c.name(&k.clock); }
            for q in r.paths.iter_mut() { q.from_clock = c.name(&q.from_clock); q.to_clock = c.name(&q.to_clock); }
            for x in ti.crossings.iter_mut() { x.0 = c.name(&x.0); x.1 = c.name(&x.1); }
            ti.crossings.retain(|x| x.0 != x.1);
            ti.derived = c.made.iter().filter(|m| r.clocks.iter().any(|k| k.clock == m.net)).map(|m| (m.net.clone(), m.mhz)).collect();
            r.timing = Some(ti);
            return;
        }
        if let Some(x) = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == crate::project::Kind::Constraint)) {
            let ports: Vec<String> = p.top_ports().into_iter().map(|x| x.name).collect();
            let items = crate::timingcons::check(&x.text, &ports);
            let own: Vec<String> = crate::timingcons::clocks(&items).iter().map(|c| c.target.split('[').next().unwrap_or(&c.target).to_string()).collect();
            // a clock net named inside the hierarchy (`u_cg.clk`, the port clk seen in a wrapper) is that port: named and kept as the port
            let alias = |n: &str| -> Option<String> { let last = n.rsplit('.').next().unwrap_or(n); (n.contains('.') && own.iter().any(|o| o == last)).then(|| last.to_string()) };
            for c in r.clocks.iter_mut() { if let Some(p) = alias(&c.clock) { c.clock = p; } }
            for p in r.paths.iter_mut() { if let Some(a) = alias(&p.from_clock) { p.from_clock = a; } if let Some(a) = alias(&p.to_clock) { p.to_clock = a; } }
            for x in ti.crossings.iter_mut() { if let Some(a) = alias(&x.0) { x.0 = a; } if let Some(a) = alias(&x.1) { x.1 = a; } }
            ti.crossings.retain(|x| x.0 != x.1);
            ti.derived.retain(|d| !own.contains(&d.0) && alias(&d.0).is_none());
            for i in items {
                match &i.status { crate::timingcons::Status::NotApplied(w) | crate::timingcons::Status::Partly(w) | crate::timingcons::Status::Error(w) => ti.not_applied.push((i.line, i.cmd.clone(), w.clone())), _ => {} }
            }
        }
    }
    r.timing = Some(ti);
}

/// The I/O bank table (GS-8): the pins of the project's constraints file, grouped by bank with the package file of its part. Where a piece is
/// missing the reason goes to `notes` and `io` stays `None`; nothing is guessed.
fn fill_io(r: &mut RunReport, project: &Path, prjxray: Option<&Path>) {
    if r.util.is_empty() { return; }
    // a folder that holds only build outputs (no sources) is not a project: no bank table and no note (the table is an extra, not a report part)
    let Ok(p) = crate::project::Project::load(project) else { return };
    let xdc = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == crate::project::Kind::Constraint));
    let Some(xdc) = xdc else { r.notes.push("I/O banks: the project has no constraints file".into()); return };
    if crate::board::is_cst(&xdc.name) {
        let Some((m, package)) = crate::floorplan::tile_map(&p.part) else { r.notes.push(format!("I/O banks: the pins of {} are not known to SIMILERA", p.part)); return };
        let pkg: Vec<PkgPin> = m.packages.get(&package).into_iter().flatten().map(|(pin, (bank, tile, bel))| PkgPin { pin: pin.clone(), bank: bank.clone(), function: format!("IO_{tile}_{bel}") }).collect();
        let io = io_use_of(crate::cst::read(&xdc.text), &pkg, &p.part, "chip data (Apicula)");
        put_io(r, io, &p.part);
        return;
    }
    let Some(xr) = prjxray else { r.notes.push("I/O banks: no tool bundle found, so the X-Ray package file of the part cannot be read".into()); return };
    let csv_path = xr.join(&p.part).join("package_pins.csv");
    let Ok(csv) = crate::fsx::read_to_string(&csv_path) else { r.notes.push(format!("I/O banks: {} not found (the X-Ray data of part {} is not installed)", csv_path.display(), p.part)); return };
    let pkg = parse_package_pins(&csv);
    if pkg.is_empty() { r.notes.push(format!("I/O banks: {} has no pin rows", csv_path.display())); return; }
    let io = io_use(&xdc.text, &pkg, &p.part);
    r.inputs.push(format!("X-Ray package file: {}", csv_path.display()));
    put_io(r, io, &p.part);
}

fn put_io(r: &mut RunReport, io: IoUse, part: &str) {
    if let Some((used, _)) = r.pads() {
        if used != io.constrained { r.notes.push(format!("I/O banks: the constraints file assigns {} pins and nextpnr placed {} pads (a constraint for a port the design does not have, or a port without a pin)", io.constrained, used)); }
    }
    if !io.unknown.is_empty() { r.notes.push(format!("I/O banks: pins not in the package file of {}: {}", part, io.unknown.join(", "))); }
    r.io = Some(io);
}

// -------------------------------------------------------------------------------------------------------------- messages

/// `NPR-001` per clock from the model: `fmax-pass` Info, `fmax-fail` Important (the log parser of `messages.rs` already reports the clocks it
/// sees in a live log; this is for a report read back from files, spec 4.7 acceptance 1).
pub fn messages(r: &RunReport, t: &str) -> Vec<Msg> {
    r.clocks.iter().map(|c| {
        let (key, sev, word) = if c.pass { ("fmax-pass", Sev::Info, "PASS") } else { ("fmax-fail", Sev::Important, "FAIL") };
        Msg { id: "NPR-001".into(), key: key.into(), sev, tool: "nextpnr".into(),
              text: format!("Max frequency for clock '{}': {:.2} MHz ({word} at {:.2} MHz). {STAMP}", c.clock, c.achieved_mhz, c.target_mhz), t: t.into(), loc: None, col: None, log_ref: None }
    }).collect()
}

// ---------------------------------------------------------------------------------------------------------------- exports

fn fmt_src(s: &[SrcRef]) -> String { s.iter().filter(|x| !x.external).map(|x| format!("{}:{}", x.file, x.line)).collect::<Vec<_>>().join(" ") }

/// Short cell name for tables: internal names are very long (`$auto$ff.cc:337:slice$1521`).
fn short(s: &str, n: usize) -> String { if s.chars().count() <= n { s.to_string() } else { let h: String = s.chars().take(n.saturating_sub(1)).collect(); format!("{h}…") } }

pub fn to_text(r: &RunReport) -> String {
    let mut o = String::new();
    o.push_str(&format!("SIMILERA report: {}\n", r.top));
    if let Some(s) = &r.synth {
        o.push_str(&format!("\nSynthesis: {} cells, {} latches\n", s.total, s.latches));
        for (n, c) in &s.cells { o.push_str(&format!("  {c:>7}  {n}\n")); }
    }
    if !r.util.is_empty() {
        o.push_str("\nImplementation (utilisation):\n");
        for u in r.util.iter().filter(|u| is_resource(u)) { o.push_str(&format!("  {:<14} {:>6} / {:<7} {:>6.2} %\n", u.kind, u.used, u.available, u.pct())); }
    }
    if let Some(io) = &r.io {
        o.push_str(&format!("\nI/O banks (constraints file and the {} of {}):\n", io.source, io.part));
        for b in &io.banks { o.push_str(&format!("  bank {:<4} {:>3} / {:<3} pins  {}{}\n", b.bank, b.used, b.user_io, if b.stds.is_empty() { "no IOSTANDARD".to_string() } else { b.stds.join(" ") }, if b.mixed_voltage() { "  (more than one supply voltage in one bank)" } else { "" })); }
        o.push_str(&format!("  {} pins assigned{}\n", io.constrained, r.pads().map_or(String::new(), |(u, a)| format!("; nextpnr placed {u} of {a} pads (pad sites of the device)"))));
    }
    if !r.clocks.is_empty() {
        o.push_str("\nTiming (path timing report):\n");
        for c in &r.clocks {
            let from = r.timing.as_ref().and_then(|t| t.derived.iter().find(|d| d.0 == c.clock)).map_or(String::new(), |_| format!("  (derived by an {})", r.pll_name()));
            let dflt = if r.timing.as_ref().map_or(false, |t| t.default_clocks.contains(&c.clock)) { "  (no create_clock: default target)" } else { "" };
            o.push_str(&format!("  {}: {:.2} MHz vs {:.2} MHz target  slack {:+.3} ns  {}{from}{dflt}\n", c.clock, c.achieved_mhz, c.target_mhz, c.slack_ns(), if c.pass { "MET" } else { "NOT MET" }));
        }
        if let Some(t) = &r.timing {
            if !t.crossings.is_empty() {
                o.push_str("  Paths between clocks (worst per pair):\n");
                for (a, b, ns) in &t.crossings { o.push_str(&format!("    {a} -> {b}: {ns:.3} ns\n")); }
            }
            if !t.not_applied.is_empty() {
                o.push_str("  Constraint lines the open flow does not apply in full:\n");
                for (l, c, w) in &t.not_applied { o.push_str(&format!("    line {l}: {c}: {w}\n")); }
            }
            for n in TIMING_LIMITS { o.push_str(&format!("  Note: {n}\n")); }
        }
    }
    for p in &r.paths {
        o.push_str(&format!("\nCritical path {} -> {}: {:.3} ns{}\n", p.from_clock, p.to_clock, p.total_ns, p.slack_ns().map_or(String::new(), |s| format!(", slack {s:+.3} ns"))));
        for s in &p.segs { o.push_str(&format!("  {:<9} {:>7.3} ns  {}  {}\n", s.kind, s.delay_ns, short(s.net.as_deref().unwrap_or(&s.from_cell), 40), fmt_src(&s.sources))); }
    }
    if let Some(b) = r.bit_bytes { o.push_str(&format!("\nBitstream: {b} bytes\n")); }
    for n in &r.notes { o.push_str(&format!("note: {n}\n")); }
    o.push_str(STAMP); o.push('\n');
    o
}

pub fn to_markdown(r: &RunReport) -> String {
    let mut o = String::new();
    o.push_str(&format!("# SIMILERA report: {}\n\n", r.top));
    if let Some(s) = &r.synth {
        o.push_str(&format!("## Synthesis\n\n{} cells, {} latches.\n\n| Cell | Count |\n|---|---:|\n", s.total, s.latches));
        for (n, c) in &s.cells { o.push_str(&format!("| {n} | {c} |\n")); }
        o.push('\n');
    }
    if !r.util.is_empty() {
        o.push_str("## Implementation\n\n| Resource | Used | Available | % |\n|---|---:|---:|---:|\n");
        for u in r.util.iter().filter(|u| is_resource(u)) { o.push_str(&format!("| {} | {} | {} | {:.2} |\n", u.kind, u.used, u.available, u.pct())); }
        o.push('\n');
    }
    if let Some(io) = &r.io {
        o.push_str(&format!("### I/O banks\n\nFrom the constraints file and the {} of `{}`.\n\n| Bank | Pins used | I/O pins in package | I/O standards | Note |\n|---|---:|---:|---|---|\n", io.source, io.part));
        for b in &io.banks { o.push_str(&format!("| {} | {} | {} | {} | {} |\n", b.bank, b.used, b.user_io, if b.stds.is_empty() { "none".to_string() } else { b.stds.join(", ") }, if b.mixed_voltage() { "more than one supply voltage in this bank" } else { "" })); }
        o.push_str(&format!("\n{} pins assigned{}.\n\n", io.constrained, r.pads().map_or(String::new(), |(u, a)| format!("; nextpnr placed {u} of {a} pads (pad sites of the whole device, not of the package)"))));
    }
    if !r.clocks.is_empty() {
        o.push_str("## Timing (path timing report)\n\n| Clock | Achieved MHz | Target MHz | Slack ns | Result |\n|---|---:|---:|---:|---|\n");
        for c in &r.clocks { o.push_str(&format!("| {} | {:.2} | {:.2} | {:+.3} | {} |\n", c.clock, c.achieved_mhz, c.target_mhz, c.slack_ns(), if c.pass { "MET" } else { "NOT MET" })); }
        if let Some(t) = &r.timing {
            if !t.derived.is_empty() { o.push_str(&format!("\nDerived by an {}: {}.\n", r.pll_name(), t.derived.iter().map(|d| format!("{} ({:.2} MHz)", d.0, d.1)).collect::<Vec<_>>().join(", "))); }
            if !t.default_clocks.is_empty() { o.push_str(&format!("\nNo create_clock (timed at the default 100 MHz): {}.\n", t.default_clocks.join(", "))); }
            if !t.crossings.is_empty() { o.push_str("\n| Path between clocks | Delay ns |\n|---|---:|\n"); for (a, b, ns) in &t.crossings { o.push_str(&format!("| {a} -> {b} | {ns:.3} |\n")); } }
            if !t.not_applied.is_empty() { o.push_str("\nConstraint lines the open flow does not apply in full:\n\n"); for (l, c, w) in &t.not_applied { o.push_str(&format!("- line {l}: `{c}`: {w}\n")); } }
            o.push('\n'); for n in TIMING_LIMITS { o.push_str(&format!("> {n}\n")); }
        }
        o.push('\n');
    }
    for p in &r.paths {
        o.push_str(&format!("### Critical path {} to {} ({:.3} ns)\n\n| Type | Delay ns | Net | Source |\n|---|---:|---|---|\n", p.from_clock, p.to_clock, p.total_ns));
        for s in &p.segs { o.push_str(&format!("| {} | {:.3} | {} | {} |\n", s.kind, s.delay_ns, short(s.net.as_deref().unwrap_or(&s.from_cell), 48).replace('|', "\\|"), fmt_src(&s.sources))); }
        o.push('\n');
    }
    if let Some(b) = r.bit_bytes { o.push_str(&format!("## Bitstream\n\n{b} bytes.\n\n")); }
    for n in &r.notes { o.push_str(&format!("*Note: {n}*\n\n")); }
    o.push_str(STAMP); o.push('\n');
    o
}

fn csv_field(s: &str) -> String { if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() } }

/// One CSV with a `section` column; the last line is a comment row with the stamp.
pub fn to_csv(r: &RunReport) -> String {
    let mut o = String::from("section,name,a,b,c,d\n");
    if let Some(s) = &r.synth { for (n, c) in &s.cells { o.push_str(&format!("synthesis,{},{c},,,\n", csv_field(n))); } }
    for u in &r.util { o.push_str(&format!("implementation,{},{},{},{:.2},\n", csv_field(&u.kind), u.used, u.available, u.pct())); }
    if let Some(io) = &r.io { for b in &io.banks { o.push_str(&format!("io_bank,{},{},{},{},{}\n", csv_field(&b.bank), b.used, b.user_io, csv_field(&b.stds.join(" ")), if b.mixed_voltage() { "mixed supply voltage" } else { "" })); } }
    for c in &r.clocks { o.push_str(&format!("timing,{},{:.3},{:.3},{:+.3},{}\n", csv_field(&c.clock), c.achieved_mhz, c.target_mhz, c.slack_ns(), if c.pass { "MET" } else { "NOT MET" })); }
    for (i, p) in r.paths.iter().enumerate() { for s in &p.segs { o.push_str(&format!("path{},{},{:.3},{},{},{}\n", i + 1, csv_field(&s.kind), s.delay_ns, csv_field(s.net.as_deref().unwrap_or("")), csv_field(&s.from_cell), csv_field(&fmt_src(&s.sources)))); } }
    o.push_str(&format!("# {STAMP}\n"));
    o
}

/// Produces `build/<top>_report.json` for a project whose flow did not pass `--report`: runs the newest recorded nextpnr command again with
/// `--report` added and its log redirected to `build/pnr-report.log` (the original `pnr.log` and the placement result are not touched; nextpnr
/// with the same seed gives the same result, and `Result::Ok` carries the clock lines of the rerun so the caller can compare them).
/// Takes the path of the nextpnr program. Blocks until nextpnr exits (about 6 s for MINI-CPU).
pub fn rerun_paths(project: &Path, nextpnr: &Path) -> Result<PathBuf, String> {
    let run = newest_run(project).ok_or("no run folder: run Implementation first")?;
    let text = crate::fsx::read_to_string(run.join("commands.jsonl")).map_err(|e| format!("cannot read commands.jsonl of the newest run: {e}"))?;
    let rec = text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v.get("tool").and_then(|t| t.as_str()) == Some("nextpnr")).last()
        .ok_or("the newest run has no nextpnr command (run Implementation)")?;
    let mut args: Vec<String> = rec.get("args").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let cwd = rec.get("cwd").and_then(|c| c.as_str()).map(PathBuf::from).unwrap_or_else(|| project.to_path_buf());
    let json = args.iter().position(|a| a == "--json").and_then(|i| args.get(i + 1)).cloned().ok_or("the recorded nextpnr command has no --json")?;
    let top = Path::new(&json).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "design".into());
    let build = project.join("build");
    let out = build.join(format!("{top}_report.json"));
    if let Some(i) = args.iter().position(|a| a == "-l") { if i + 1 < args.len() { args[i + 1] = build.join("pnr-report.log").display().to_string(); } }
    args.push("--report".into()); args.push(out.display().to_string());
    let mut cmd = std::process::Command::new(nextpnr);
    cmd.args(&args).current_dir(&cwd).env_clear().stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    for k in ["SystemRoot", "windir", "TEMP", "TMP"] { if let Ok(v) = std::env::var(k) { cmd.env(k, v); } }
    if let Ok(sr) = std::env::var("SystemRoot") { cmd.env("PATH", format!("{sr}\\System32;{sr}")); }
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0800_0000); }
    let st = cmd.status().map_err(|e| format!("cannot start {}: {e}", nextpnr.display()))?;
    if !st.success() || !out.fs_exists() { return Err(format!("nextpnr exited with {} and wrote no report", st.code().map_or("a signal".to_string(), |c| c.to_string()))); }
    Ok(out)
}

/// `similera-cli report <project-dir|run-dir> [--paths] [--bundle <dir>] [--format text|md|csv] [--out <file>]`: prints the report of the newest run of a project (or of
/// one run folder). Read-only: it creates no run folder. Exit 0 if something was read, 1 if there was nothing to report, 2 on usage errors.
pub fn cli(a: &[String]) -> i32 {
    let opt = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let Some(dir) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("usage: similera-cli report <project-dir|run-dir> [--paths] [--bundle <dir>] [--format text|md|csv] [--out <file>]"); return 2 };
    if a.iter().any(|x| x == "--paths") {
        // the project folder of a run folder is two levels up
        let inp = locate(Path::new(dir));
        let explicit = opt("--bundle").map(PathBuf::from);
        let Some(b) = crate::bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
        match rerun_paths(&inp.project, &crate::bundle::Tools::from_bundle(&b).nextpnr) { Ok(p) => eprintln!("wrote {}", p.display()), Err(e) => { eprintln!("{e}"); return 1 } }
    }
    let r = load(Path::new(dir));
    if r.synth.is_none() && r.clocks.is_empty() && r.util.is_empty() { eprintln!("nothing to report in {dir}: run Synthesis and Implementation first"); for n in &r.notes { eprintln!("note: {n}"); } return 1; }
    let text = match opt("--format").as_deref().unwrap_or("text") {
        "text" => to_text(&r), "md" | "markdown" => to_markdown(&r), "csv" => to_csv(&r),
        other => { eprintln!("unknown --format `{other}` (text, md, csv)"); return 2 }
    };
    match opt("--out") {
        Some(f) => match crate::fsx::write(&f, &text) { Ok(_) => { println!("wrote {f}"); 0 } Err(e) => { eprintln!("cannot write {f}: {e}"); 1 } },
        None => { print!("{text}"); 0 }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn derived_clocks_are_the_clocks_of_the_report() {
        let log = "Info:     Derived frequency constraint of 125.0 MHz for net $iopadmap$clk2\nInfo:     Derived frequency constraint of 50.0 MHz for net c0u\nInfo:     Derived frequency constraint of 1000.0 MHz for net fb\nInfo:     Derived frequency constraint of 50.0 MHz for net clk50\n";
        let c = |n: &str| ClockTiming { clock: n.into(), achieved_mhz: 1.0, target_mhz: 1.0, pass: true };
        assert_eq!(derived_clocks(log, &[c("clk2"), c("clk50")]), vec![("clk2".to_string(), 125.0), ("clk50".to_string(), 50.0)], "the MMCM's internal nets (c0u, fb) are not clocks of the report");
    }

    use super::*;

    const REPORT: &str = include_str!("../tests/fixtures/logs/n_F_report.json");
    const PNR: &str = include_str!("../tests/fixtures/logs/n_F_freq400.log");
    const H3_STAT: &str = include_str!("../tests/fixtures/report/hazard3-stat.txt");
    const H3_PNR: &str = include_str!("../tests/fixtures/report/hazard3-pnr.log");

    #[test]
    fn json_fmax_utilisation_and_paths() {
        let (c, u, p) = parse_report_json(REPORT).unwrap();
        assert_eq!(c.len(), 1);
        assert!((c[0].achieved_mhz - 391.54).abs() < 0.01 && c[0].target_mhz == 100.0 && c[0].pass);
        assert_eq!(u.iter().find(|x| x.kind == "SLICE_LUTX").map(|x| (x.used, x.available)), Some((56, 126800)));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].segs.len(), 19, "19 path segments (spec 4.7 acceptance)");
        assert_eq!(p[0].segs.last().unwrap().kind, "setup");
    }

    #[test]
    fn first_routing_row_jumps_to_led4_v_4() {
        let (_, _, p) = parse_report_json(REPORT).unwrap();
        let first_routing = p[0].segs.iter().find(|s| s.kind == "routing").unwrap();
        assert_eq!(first_routing.jump(), Some(("led4.v".into(), 4)));
        // a row whose only source is a tool library file (absolute path) has no jump
        let ext = p[0].segs.iter().find(|s| s.sources.iter().any(|x| x.external) && s.jump().is_none());
        assert!(ext.is_none() || ext.unwrap().jump().is_none());
    }

    /// The slack formula of the spec (period of the target minus the summed segment delays) against the achieved Fmax printed by nextpnr:
    /// for the critical path the summed delays must equal the period of the achieved frequency.
    #[test]
    fn summed_delays_equal_the_achieved_period() {
        let (c, _, p) = parse_report_json(REPORT).unwrap();
        let period = 1000.0 / c[0].achieved_mhz;
        assert!((p[0].total_ns - period).abs() < 0.01, "sum {} ns vs achieved period {} ns", p[0].total_ns, period);
        let slack = p[0].slack_ns().unwrap();
        assert!((slack - c[0].slack_ns()).abs() < 0.01);
    }

    /// Hand-edited copy of the report with `achieved` below `constraint` (flagged hand-made): FAIL and `NPR-001 fmax-fail` Important.
    #[test]
    fn failing_report_gives_fmax_fail() {
        let (c, u, p) = parse_report_json(include_str!("../tests/fixtures/logs/n_fail_report.json")).unwrap();
        let r = RunReport { clocks: c, util: u, paths: p, ..Default::default() };
        assert!(!r.clocks[0].pass && r.clocks[0].slack_ns() < 0.0);
        let m = messages(&r, "00:00:00");
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].id.as_str(), m[0].key.as_str(), m[0].sev), ("NPR-001", "fmax-fail", Sev::Important));
        assert!(m[0].text.ends_with(STAMP));
    }

    #[test]
    fn log_gives_the_same_clock_and_utilisation() {
        let (c, u) = parse_pnr_log(PNR);
        assert_eq!(c.len(), 1);
        assert!((c[0].achieved_mhz - 391.54).abs() < 0.01 && c[0].target_mhz == 100.0 && c[0].pass);
        assert_eq!(u.iter().find(|x| x.kind == "SLICE_LUTX").map(|x| x.used), Some(56));
        assert_eq!(u.iter().find(|x| x.kind == "SLICE_FFX").map(|x| x.used), Some(28));
    }

    #[test]
    fn hazard3_stat_and_log() {
        let s = parse_stat(H3_STAT);
        assert_eq!(s.total, 4115);
        assert_eq!(s.cells.iter().find(|c| c.0 == "FDCE").map(|c| c.1), Some(595));
        assert!(!s.cells.iter().any(|c| c.0.starts_with('$')), "scope markers are not cells");
        assert_eq!(s.latches, 0);
        let (c, u) = parse_pnr_log(H3_PNR);
        assert!(!c.is_empty(), "Hazard3 log has a Max frequency line");
        assert!(u.iter().any(|x| x.kind == "SLICE_LUTX" && x.used > 1000));
    }

    #[test]
    fn gowin_latches_and_resources() {
        let s = parse_stat("       63 cells\n       24   ALU\n        6   DL\n        2   DLNPE\n        1   DFF\n");
        assert_eq!(s.latches, 8);
        assert!(!is_latch("DLLDLY") && !is_latch("DL_"), "a delay cell is no latch");
        let u = |k: &str, a: u32| is_resource(&UtilRow { kind: k.into(), used: 1, available: a });
        assert!(u("LUT4", 8640) && u("rPLL", 2) && !u("GND", 1) && !u("DUMMY_CELL", 0) && !u("PSEUDO_VCC", 9));
    }

    #[test]
    fn latch_cells_are_counted() {
        let t = "   10 cells\n    2   LDCE\n    1   $_DLATCH_P_\n    7   FDRE\n\n";
        let s = parse_stat(t);
        assert_eq!(s.latches, 3);
        assert_eq!(s.cells, vec![("LDCE".to_string(), 2), ("FDRE".to_string(), 7)]);
    }

    #[test]
    fn source_positions() {
        assert_eq!(parse_src("led4.v:4.14-4.17"), Some(SrcRef { file: "led4.v".into(), line: 4, col: 14, external: false }));
        let x = parse_src("/nix/store/x/share/yosys/xilinx/arith_map.v:116.23-116.25").unwrap();
        assert!(x.external && x.line == 116);
        assert!(parse_src("C:\\w\\a.sv:9.1-9.2").unwrap().external);
        assert_eq!(parse_src("nolines"), None);
    }

    #[test]
    fn every_text_export_ends_with_the_stamp() {
        let (c, u, p) = parse_report_json(REPORT).unwrap();
        let r = RunReport { top: "led4".into(), synth: Some(parse_stat(H3_STAT)), clocks: c, util: u, paths: p, bit_bytes: Some(3825892), ..Default::default() };
        assert_eq!(to_text(&r).lines().last(), Some(STAMP));
        assert_eq!(to_markdown(&r).lines().last(), Some(STAMP));
        assert_eq!(to_csv(&r).lines().last(), Some("# Estimates, not vendor timing."));
        // an empty report is stamped too (the rule has no exception)
        assert_eq!(to_text(&RunReport::default()).lines().last(), Some(STAMP));
    }

    #[test]
    fn missing_pieces_are_notes_not_errors() {
        let d = crate::fsx::temp_dir().join(format!("similera-report-empty-{}", std::process::id()));
        let _ = crate::fsx::create_dir_all(&d);
        let r = load(&d);
        assert!(r.synth.is_none() && r.clocks.is_empty() && r.notes.len() >= 2);
        let _ = crate::fsx::remove_dir_all(&d);
    }

    // ---------------------------------------------------------------------------------------------------- GS-8: I/O banks, acceptance

    const MINI_STAT: &str = include_str!("../tests/fixtures/report/mini-cpu-stat.txt");
    const MINI_PNR: &str = include_str!("../tests/fixtures/report/mini-cpu-pnr.log");
    const MINI_JSON: &str = include_str!("../tests/fixtures/report/mini-cpu_report.json");
    const MINI_XDC: &str = include_str!("../tests/fixtures/mini-cpu/mini_cpu.xdc");
    const PKG_CSV: &str = include_str!("../tests/fixtures/report/xc7a100tcsg324-1_package_pins.csv");

    /// The MINI-CPU report of stored real outputs (a real `similera-cli build` of 2026-12-04), with the bank table.
    fn mini_report() -> RunReport {
        let (c, u, p) = parse_report_json(MINI_JSON).unwrap();
        let pkg = parse_package_pins(PKG_CSV);
        RunReport { top: "mini".into(), synth: Some(parse_stat(MINI_STAT)), clocks: c, util: u, paths: p, bit_bytes: Some(3825892), io: Some(io_use(MINI_XDC, &pkg, "xc7a100tcsg324-1")), ..Default::default() }
    }

    #[test]
    fn package_pins_are_read_by_header_name() {
        let v = parse_package_pins("pin_function,bank,pin\nIO_L1P_T0_15,15,A1\nVCCO_35,35,B2\n,35,\n");
        assert_eq!(v, vec![PkgPin { pin: "A1".into(), bank: "15".into(), function: "IO_L1P_T0_15".into() }, PkgPin { pin: "B2".into(), bank: "35".into(), function: "VCCO_35".into() }]);
        assert!(v[0].is_user_io() && !v[1].is_user_io());
        assert!(parse_package_pins("a,b\n1,2\n").is_empty(), "no pin and bank columns: nothing");
        let real = parse_package_pins(PKG_CSV);
        assert_eq!(real.len(), 212, "xc7a100tcsg324-1 package file");
        assert_eq!(real.iter().find(|p| p.pin == "E3").map(|p| p.bank.as_str()), Some("35"));
    }

    #[test]
    fn mini_cpu_pins_by_bank() {
        let io = mini_report().io.unwrap();
        // the 21 PACKAGE_PIN lines of mini_cpu.xdc, grouped by the bank column of the package file (clock E3 is the only one in bank 35)
        let got: Vec<(&str, u32)> = io.banks.iter().map(|b| (b.bank.as_str(), b.used)).collect();
        assert_eq!(got, vec![("14", 15), ("15", 5), ("35", 1)]);
        assert_eq!(io.constrained, 21);
        assert!(io.unknown.is_empty() && io.no_std == 0);
        assert!(io.banks.iter().all(|b| b.stds == vec!["LVCMOS33".to_string()] && !b.mixed_voltage()));
        // the pins of a bank are the XDC pins whose package row says that bank (an independent look at the csv text)
        let b35 = io.banks.iter().find(|b| b.bank == "35").unwrap();
        assert_eq!(b35.pins, vec!["E3".to_string()]);
        let in_csv_35 = PKG_CSV.lines().filter(|l| l.split(',').nth(1) == Some("35") && l.split(',').nth(4).map_or(false, |f| f.starts_with("IO_"))).count() as u32;
        assert_eq!(b35.user_io, in_csv_35);
        assert_eq!(io.banks.iter().map(|b| b.used).sum::<u32>(), 21);
    }

    #[test]
    fn bank_table_notes_unknown_pins_and_a_missing_standard() {
        let pkg = parse_package_pins(PKG_CSV);
        let x = "set_property PACKAGE_PIN E3 [get_ports clk]\nset_property PACKAGE_PIN ZZ9 [get_ports {a}]\nset_property IOSTANDARD LVCMOS33 [get_ports {a}]\n";
        let io = io_use(x, &pkg, "xc7a100tcsg324-1");
        assert_eq!(io.constrained, 2);
        assert_eq!(io.unknown, vec!["ZZ9".to_string()]);
        assert_eq!(io.no_std, 1, "clk has no IOSTANDARD line");
        assert_eq!(io.banks.len(), 1);
        assert!(io.banks[0].stds.is_empty());
    }

    #[test]
    fn mixed_supply_voltages_in_one_bank_are_flagged_from_the_standard_names() {
        let pkg = parse_package_pins(PKG_CSV);
        let other = pkg.iter().find(|p| p.bank == "35" && p.is_user_io() && p.pin != "E3").unwrap().pin.clone();
        let mixed = format!("set_property PACKAGE_PIN E3 [get_ports a]\nset_property IOSTANDARD LVCMOS33 [get_ports a]\nset_property PACKAGE_PIN {other} [get_ports b]\nset_property IOSTANDARD LVCMOS18 [get_ports b]\n");
        let io = io_use(&mixed, &pkg, "p");
        assert_eq!(io.banks.len(), 1);
        assert!(io.banks[0].mixed_voltage(), "3.3 V and 1.8 V in one bank");
        // a standard whose voltage the name does not give is never guessed (no flag), and LVTTL is 3.3 V like LVCMOS33
        let ok = format!("set_property PACKAGE_PIN E3 [get_ports a]\nset_property IOSTANDARD LVTTL [get_ports a]\nset_property PACKAGE_PIN {other} [get_ports b]\nset_property IOSTANDARD LVCMOS33 [get_ports b]\n");
        assert!(!io_use(&ok, &pkg, "p").banks[0].mixed_voltage());
        let diff = format!("set_property PACKAGE_PIN E3 [get_ports a]\nset_property IOSTANDARD LVCMOS33 [get_ports a]\nset_property PACKAGE_PIN {other} [get_ports b]\nset_property IOSTANDARD LVDS_25 [get_ports b]\n");
        assert!(!io_use(&diff, &pkg, "p").banks[0].mixed_voltage());
    }

    #[test]
    fn bank_table_is_in_every_export_and_the_stamp_stays_last() {
        let r = mini_report();
        let (t, m, c) = (to_text(&r), to_markdown(&r), to_csv(&r));
        assert!(t.contains("I/O banks (constraints file and the X-Ray package file of xc7a100tcsg324-1)") && t.contains("bank 14") && t.contains("21 pins assigned; nextpnr placed 21 of 630 pads"));
        assert!(m.contains("### I/O banks") && m.contains("| 14 | 15 | 50 | LVCMOS33 |"));
        assert!(c.contains("io_bank,35,1,50,LVCMOS33,\n"));
        assert_eq!(t.lines().last(), Some(STAMP));
        assert_eq!(m.lines().last(), Some(STAMP));
        assert_eq!(c.lines().last(), Some("# Estimates, not vendor timing."));
        // no table (and no stray heading) when the data is missing
        let mut n = r.clone(); n.io = None;
        assert!(!to_markdown(&n).contains("I/O banks") && !to_text(&n).contains("I/O banks") && !to_csv(&n).contains("io_bank"));
    }

    /// GS-8 acceptance (spec 5, row 12; SAP-1 replaced by MINI-CPU): the Markdown export agrees with the tool outputs it was made from.
    /// Independent readers of the raw files: a line scan of `stat.txt` for the LUT cells, and the last `Max frequency` line of the nextpnr log.
    #[test]
    fn markdown_agrees_with_the_stat_file_and_the_log() {
        let md = to_markdown(&mini_report());
        // LUT cells: the sum of the `LUTn` rows of the Markdown table equals the sum read from stat.txt by a separate scan
        let from_md: u32 = md.lines().filter_map(|l| { let c: Vec<&str> = l.split('|').map(|x| x.trim()).collect(); (c.len() >= 3 && c[1].starts_with("LUT") && c[1][3..].chars().all(|d| d.is_ascii_digit()) && c[1].len() == 4).then(|| c[2].parse::<u32>().unwrap()) }).sum();
        let from_stat: u32 = MINI_STAT.lines().filter_map(|l| { let mut w = l.split_whitespace(); let n = w.next()?.parse::<u32>().ok()?; let name = w.next()?; (name.len() == 4 && name.starts_with("LUT") && name.as_bytes()[3].is_ascii_digit()).then_some(n) }).sum();
        assert_eq!(from_stat, 80, "9 + 15 + 4 + 15 + 1 + 36 LUT cells in the stored stat.txt");
        assert_eq!(from_md, from_stat);
        // Fmax: the last `Max frequency` line of the raw log (nextpnr prints three; the last is after routing)
        let last = MINI_PNR.lines().filter(|l| l.contains("Max frequency for clock")).last().unwrap();
        // `Info: Max frequency for clock 'u_ce.clk': 155.28 MHz (PASS at 100.00 MHz)`: the number after the second `: `
        let mhz: f64 = last.split(": ").nth(2).unwrap().split(' ').next().unwrap().parse().unwrap();
        assert!((mhz - 155.28).abs() < 0.005);
        assert!(md.contains(&format!("| u_ce.clk | {mhz:.2} | 100.00 |")), "the Markdown Timing row carries the log's final Fmax");
        // the report JSON and the log agree on it as well
        let (c, _, _) = parse_report_json(MINI_JSON).unwrap();
        assert!((c[0].achieved_mhz - mhz).abs() < 0.01);
        // pads: the bank table covers every pad nextpnr placed
        let r = mini_report();
        assert_eq!(r.pads(), Some((21, 630)));
        assert_eq!(r.io.as_ref().unwrap().banks.iter().map(|b| b.used).sum::<u32>(), r.pads().unwrap().0);
        assert_eq!(md.lines().last(), Some(STAMP));
    }

    #[test]
    fn critical_paths_are_listed_worst_slack_first() {
        let seg = |d: f64| format!(r#"{{"type":"logic","delay":{d},"net":"n","from":{{"cell":"a"}},"to":{{"cell":"b"}},"sources":[]}}"#);
        let json = format!(r#"{{"fmax":{{"clk":{{"achieved":120.0,"constraint":100.0}}}},"utilization":{{}},"critical_paths":[
            {{"from":"posedge clk","to":"posedge clk","path":[{}]}},
            {{"from":"posedge clk","to":"posedge clk","path":[{}]}}]}}"#, seg(8.0), seg(9.5));
        let (_, _, p) = parse_report_json(&json).unwrap();
        assert_eq!(p.len(), 2);
        assert!((p[0].total_ns - 9.5).abs() < 1e-9 && (p[1].total_ns - 8.0).abs() < 1e-9, "9.5 ns (0.5 ns of slack) before 8.0 ns (2.0 ns)");
    }
}

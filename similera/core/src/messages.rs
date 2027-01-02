// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Messages (spec 4.2, 9.4): our own ids and four severities, parsed from tool output with an ordered pattern table (first match wins).
// Patterns are plain string matchers (no regex dependency, CR7); texts marked [M] in the spec were seen in stored probe output.
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Sev { Info, Warning, Important, Error }

impl Sev {
    pub fn label(self) -> &'static str { match self { Sev::Info => "Info", Sev::Warning => "Warning", Sev::Important => "Important warning", Sev::Error => "Error" } }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Msg {
    pub id: String,
    pub key: String,
    pub sev: Sev,
    pub tool: String,
    pub text: String,
    /// `HH:MM:SS` (local time when parsed)
    pub t: String,
    pub loc: Option<(String, usize)>,
    pub col: Option<usize>,
    /// (step number, 0-based line in that step's log): link to the Build Log
    pub log_ref: Option<(u32, u32)>,
}

impl Sev {
    /// Display order of the severities in the Messages panel (Error first).
    pub const ALL: [Sev; 4] = [Sev::Error, Sev::Important, Sev::Warning, Sev::Info];
    pub fn rank(self) -> usize { match self { Sev::Error => 0, Sev::Important => 1, Sev::Warning => 2, Sev::Info => 3 } }
}

impl Msg {
    /// A status line made by the program itself (flow progress, project events): `FLW-000`.
    pub fn status(sev: Sev, tool: &str, text: String, t: &str) -> Msg {
        Msg { id: "FLW-000".into(), key: "status".into(), sev, tool: tool.into(), text, t: t.into(), loc: None, col: None, log_ref: None }
    }
    /// A tool line classed Warning or Error that matches no pattern of the table. Spec 4.2 says such lines stay in the log only; the GUI shows
    /// them as `GEN-001` so that an unknown tool error never vanishes from the Messages panel (documented deviation, DEC-21).
    pub fn generic(sev: Sev, tool: &str, text: String, t: &str, loc: Option<(String, usize)>, log_ref: Option<(u32, u32)>) -> Msg {
        Msg { id: "GEN-001".into(), key: "tool-line".into(), sev, tool: tool.into(), text, t: t.into(), loc, col: None, log_ref }
    }
    /// The key stored in the project's suppression list: `ID/key` (ICV-002 has two keys, pass and fail, and only the pass is suppressed
    /// by `ICV-002/tb-pass`).
    pub fn suppress_key(&self) -> String { format!("{}/{}", self.id, self.key) }
}

/// What the Messages panel shows: severity chips, text filter, suppression list (pure logic, no GUI types).
#[derive(Clone, Debug)]
pub struct Filter {
    /// indexed by `Sev::rank()`
    pub show: [bool; 4],
    /// case-insensitive substring of the text, the id, the tool or the file name; empty = everything
    pub text: String,
    pub suppressed: HashSet<String>,
    /// show only the messages of this source (`Msg.tool`, for example `lint`: the "Lint" chip of the Messages panel, GS-4); `None` = all sources
    pub only_tool: Option<String>,
}

impl Default for Filter { fn default() -> Self { Filter { show: [true; 4], text: String::new(), suppressed: HashSet::new(), only_tool: None } } }

impl Filter {
    /// G-16: an entry of the list hides `m` when it equals its `ID/key`, or is a pattern (`*` for any text; an entry without `/` names the id
    /// only, so `LNT-010` = `LNT-010/*`).
    pub fn is_suppressed(&self, m: &Msg) -> bool {
        let k = m.suppress_key();
        self.suppressed.contains(&k) || self.suppressed.iter().any(|e| (e.contains('*') || !e.contains('/')) && pattern_matches(e, &k))
    }
    pub fn passes(&self, m: &Msg) -> bool {
        if !self.show[m.sev.rank()] || self.is_suppressed(m) { return false; }
        if self.only_tool.as_deref().map_or(false, |t| t != m.tool) { return false; }
        let q = self.text.trim().to_lowercase();
        q.is_empty() || m.text.to_lowercase().contains(&q) || m.id.to_lowercase().contains(&q) || m.tool.to_lowercase().contains(&q)
            || m.loc.as_ref().map_or(false, |(f, _)| f.to_lowercase().contains(&q))
    }
    /// Indexes into `msgs` of the rows to show, in order.
    pub fn visible(&self, msgs: &[Msg]) -> Vec<usize> { msgs.iter().enumerate().filter(|(_, m)| self.passes(m)).map(|(i, _)| i).collect() }
    /// Counts per severity (`Sev::rank()` order) of the messages that are not suppressed (chips show these; the text filter does not change them).
    pub fn counts(&self, msgs: &[Msg]) -> [usize; 4] {
        let mut c = [0usize; 4];
        for m in msgs { if !self.is_suppressed(m) { c[m.sev.rank()] += 1; } }
        c
    }
    pub fn suppressed_count(&self, msgs: &[Msg]) -> usize { msgs.iter().filter(|m| self.is_suppressed(m)).count() }
    /// Messages one entry of the list hides (the Suppressed window).
    pub fn entry_count(entry: &str, msgs: &[Msg]) -> usize {
        msgs.iter().filter(|m| { let k = m.suppress_key(); k == entry || ((entry.contains('*') || !entry.contains('/')) && pattern_matches(entry, &k)) }).count()
    }
    /// Show only `sev`, or (if it is already the only one shown) show everything again. Returns true if the view is now isolated.
    pub fn isolate(&mut self, sev: Sev) -> bool {
        let only = self.show.iter().enumerate().all(|(i, on)| *on == (i == sev.rank()));
        if only { self.show = [true; 4]; false } else { self.show = [false; 4]; self.show[sev.rank()] = true; true }
    }
}

/// Suppression list as stored in `similera.proj` (`suppress=ID/key,ID/key`).
pub fn parse_suppressed(v: &str) -> HashSet<String> { v.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect() }
pub fn format_suppressed(set: &HashSet<String>) -> String { let mut v: Vec<&String> = set.iter().collect(); v.sort(); v.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",") }

/// G-16: does the pattern match `ID/key`? `*` stands for any text (also none); matching ignores case. A pattern without `/` is matched
/// against the id only (`LNT-01*` matches LNT-010/input-unsynchronised).
pub fn pattern_matches(pat: &str, id_key: &str) -> bool {
    let (pat, subject) = if pat.contains('/') { (pat.to_ascii_lowercase(), id_key.to_ascii_lowercase()) } else { (pat.to_ascii_lowercase(), id_key.split('/').next().unwrap_or("").to_ascii_lowercase()) };
    fn glob(p: &[u8], s: &[u8]) -> bool {
        match p.split_first() {
            None => s.is_empty(),
            Some((b'*', rest)) => (0..=s.len()).any(|i| glob(rest, &s[i..])),
            Some((c, rest)) => s.split_first().map_or(false, |(d, srest)| c == d && glob(rest, srest)),
        }
    }
    glob(pat.as_bytes(), subject.as_bytes())
}

/// G-16: a severity rule of the project, `pattern:severity` (stored as `severity=LNT-010/*:error,ICV-004/tb-summary-none:important`).
#[derive(Clone, Debug, PartialEq)]
pub struct SevRule { pub pattern: String, pub sev: Sev }

/// Severity names of the rules (`error`, `important`, `warning`, `info`).
pub fn sev_name(s: Sev) -> &'static str { match s { Sev::Error => "error", Sev::Important => "important", Sev::Warning => "warning", Sev::Info => "info" } }

/// The rules of `severity=`, and the entries that are not `pattern:error|important|warning|info` (reported, not applied).
pub fn parse_sev_rules(v: &str) -> (Vec<SevRule>, Vec<String>) {
    let (mut ok, mut bad) = (vec![], vec![]);
    for e in v.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let parsed = e.rsplit_once(':').and_then(|(p, s)| {
            let sev = match s.trim().to_ascii_lowercase().as_str() { "error" => Sev::Error, "important" => Sev::Important, "warning" => Sev::Warning, "info" => Sev::Info, _ => return None };
            let p = p.trim();
            if p.is_empty() { None } else { Some(SevRule { pattern: p.to_string(), sev }) }
        });
        match parsed { Some(r) => ok.push(r), None => bad.push(e.to_string()) }
    }
    (ok, bad)
}
pub fn format_sev_rules(r: &[SevRule]) -> String { r.iter().map(|r| format!("{}:{}", r.pattern, sev_name(r.sev))).collect::<Vec<_>>().join(",") }

/// The severity the rules give `m` (the first rule that matches wins), or `None`. An Error is never lowered: a rule can raise any message
/// and lower warnings and notes, but a failed step stays visible as an Error.
pub fn rule_sev(rules: &[SevRule], m: &Msg) -> Option<Sev> {
    let k = m.suppress_key();
    let r = rules.iter().find(|r| pattern_matches(&r.pattern, &k))?;
    if m.sev == Sev::Error && r.sev != Sev::Error { return None; }
    Some(r.sev)
}

/// Applies the rules to every message (idempotent: a rule sets a severity, it does not step it).
pub fn apply_sev_rules(rules: &[SevRule], msgs: &mut [Msg]) {
    if rules.is_empty() { return; }
    for m in msgs.iter_mut() { if let Some(s) = rule_sev(rules, m) { m.sev = s; } }
}

/// The rules of a project (`severity=` in similera.proj).
pub fn project_rules(p: &crate::project::Project) -> Vec<SevRule> { p.get("severity").map(|v| parse_sev_rules(v).0).unwrap_or_default() }

/// `name.v:12` or `C:\dir\name.sv:12:5` -> ("name.sv", 12)
pub fn find_loc(line: &str) -> Option<(String, usize)> {
    for ext in [".sv:", ".v:", ".xdc:", ".vh:", ".svh:"] {
        let mut from = 0;
        while let Some(p) = line[from..].find(ext) {
            let at = from + p;
            let start = line[..at].rfind(|c: char| c.is_whitespace() || c == '\'' || c == '"' || c == '(' || c == '/' || c == '\\' || c == '[').map_or(0, |i| i + 1);
            let file = &line[start..at + ext.len() - 1];
            let digits: String = line[at + ext.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !file.is_empty() && !digits.is_empty() { if let Ok(n) = digits.parse::<usize>() { return Some((file.to_string(), n)); } }
            from = at + ext.len();
        }
    }
    None
}

struct Pat { tool: &'static [&'static str], id: &'static str, key: &'static str, sev: Sev, m: fn(&str) -> bool }

/// `ERROR:` at the start, optionally after `file:line: ` (the specific rules above this one win).
fn yosys_error(l: &str) -> bool {
    let l = l.trim_start();
    if l.starts_with("ERROR:") { return true; }
    match l.find(": ERROR:") {
        Some(p) => { let pre = &l[..p]; !pre.contains(char::is_whitespace) && pre.rsplit_once(':').map_or(false, |(_, d)| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit())) }
        None => false,
    }
}

/// S30: `<file>:<line>: Warning: ...` (Yosys's Verilog front end); the file part ends in a source extension, the line part is digits.
/// Yosys's general note on every `z` assignment ("only limited support for tri-state logic") is left out: the flow turns internal tri-state
/// buses into logic (S31) and maps tri-state pins to IOBUFs, so the note would only add one warning row per tri-state buffer.
pub fn yosys_source_warning(l: &str) -> bool {
    let l = l.trim_start();
    if l.contains("only limited support for tri-state logic") { return false; }
    match l.find(": Warning:") {
        // the file may be a full path with spaces (a project folder); it must end in a source extension
        Some(p) => { let pre = &l[..p]; pre.rsplit_once(':').map_or(false, |(f, d)| { let f = f.to_ascii_lowercase(); [".v", ".sv", ".vh", ".svh"].iter().any(|e| f.ends_with(e)) && !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()) }) }
        None => false,
    }
}

/// S2: `ERROR: Cell <c1> Y port signal \DUT.acc.in [3:0] already driven by <c2>` in words a student can act on.
pub fn already_driven_text(l: &str) -> String {
    let t = l.trim().trim_start_matches("ERROR:").trim();
    let after = |k: &str| t.find(k).map(|i| &t[i + k.len()..]);
    let cell1 = t.strip_prefix("Cell ").and_then(|r| r.split_whitespace().next()).unwrap_or("?");
    let sig = after(" port signal ").map(|r| r[..r.find(" already driven by ").unwrap_or(r.len())].trim()).unwrap_or("?");
    let cell2 = after(" already driven by ").map(|r| r.trim()).unwrap_or("?");
    let (net, bits) = match sig.find(" [") { Some(i) => (&sig[..i], sig[i + 1..].trim()), None => (sig, "") };
    let net = net.trim_start_matches('\\');
    let who = |c: &str| if c.starts_with("$auto$tribuf") { format!("a tri-state driver ({c})") } else { format!("{} ", c.trim_start_matches('\\')).trim_end().to_string() };
    let bits = if bits.is_empty() { String::new() } else { format!(" bits {bits}") };
    format!("Net {net}{bits} has two drivers at once after the tri-state buffers were turned into logic: {} and {}. \
        This happens when tri-state drivers of different widths share one bus (for example a 4-bit buffer on bus[3:0] and an 8-bit buffer on the whole bus). \
        Make every tri-state driver of the bus drive all of its bits (pad a narrow value with zeros, for example {{4'b0000, value}}). \
        The simulator accepts the design; synthesis cannot build it. (Yosys said: {})", who(cell1), who(cell2), l.trim())
}

fn iverilog_syntax(l: &str) -> bool {
    let l = l.trim_start();
    let Some((file, rest)) = l.split_once(':') else { return false };
    // `file:line: syntax error` / `file:line: error: ...` (a drive letter makes the first colon part of the path: handled below)
    let (file, rest) = if file.len() == 1 && rest.starts_with(['\\', '/']) { match rest.split_once(':') { Some((a, b)) => (a, b), None => return false } } else { (file, rest) };
    let _ = file;
    let Some((num, tail)) = rest.split_once(':') else { return false };
    let tail = tail.trim_start();
    num.chars().all(|c| c.is_ascii_digit()) && !num.is_empty() && (tail.starts_with("syntax error") || tail.starts_with("error:"))
}

const PATS: &[Pat] = &[
    Pat { tool: &["yosys"], id: "YOS-007", key: "timing-control", sev: Sev::Error, m: |l| l.contains("unsynthesizable timing control") },
    Pat { tool: &["yosys"], id: "YOS-003", key: "logic-loop", sev: Sev::Important, m: |l| l.contains("found logic loop in module") },
    Pat { tool: &["yosys"], id: "YOS-004", key: "multi-driver", sev: Sev::Important, m: |l| l.contains("multiple conflicting drivers for") },
    Pat { tool: &["yosys"], id: "YOS-002", key: "latch-inferred", sev: Sev::Warning, m: |l| l.contains("Latch inferred for signal") },
    Pat { tool: &["yosys"], id: "YOS-005", key: "width-expand", sev: Sev::Warning, m: |l| l.contains("[-Wwidth-expand]") },
    Pat { tool: &["yosys"], id: "YOS-006", key: "case-default", sev: Sev::Warning, m: |l| l.contains("[-Wcase-default]") },
    // S2: two drivers of one net after TRIBUF (tri-state drivers of different widths on one bus); the text is rewritten by `already_driven_text`
    Pat { tool: &["yosys"], id: "YOS-009", key: "bus-drivers", sev: Sev::Error, m: |l| l.contains(" port signal ") && l.contains(" already driven by ") },
    // S30: a front end's own warning at a source line (`segment7.v:9: Warning: non-edge sensitivity ...`); the specific rules above win
    Pat { tool: &["yosys"], id: "YOS-008", key: "source-warning", sev: Sev::Warning, m: yosys_source_warning },
    Pat { tool: &["yosys"], id: "YOS-000", key: "summary", sev: Sev::Info, m: |l| { let l = l.trim_start(); l.starts_with("Build succeeded: ") || l.starts_with("Build failed: ") || (l.contains("Found and reported") && l.contains("problem")) } },
    Pat { tool: &["yosys"], id: "YOS-001", key: "slang-error", sev: Sev::Error, m: yosys_error },
    Pat { tool: &["iverilog", "vvp"], id: "ICV-002", key: "tb-fail", sev: Sev::Important, m: |l| l.contains("TB RESULT: FAIL") },
    Pat { tool: &["iverilog", "vvp"], id: "ICV-002", key: "tb-pass", sev: Sev::Info, m: |l| l.contains("TB RESULT: PASS") },
    // G-08: the Icarus messages students meet most, each with its own explanation (measured with the bundled iverilog/vvp, fixture
    // core/tests/fixtures/simcheck/iverilog-common.txt); they come before the general ICV-001, which still catches every other `file:line: error`
    Pat { tool: &["iverilog"], id: "ICV-010", key: "unknown-module", sev: Sev::Error, m: |l| l.contains("Unknown module type:") },
    Pat { tool: &["iverilog"], id: "ICV-011", key: "unbound-name", sev: Sev::Error, m: |l| l.contains("Unable to bind wire/reg/memory") || l.contains("Unable to bind parameter") },
    Pat { tool: &["iverilog"], id: "ICV-012", key: "not-a-port", sev: Sev::Error, m: |l| l.contains("is not a port of") },
    Pat { tool: &["iverilog"], id: "ICV-013", key: "not-an-lvalue", sev: Sev::Error, m: |l| l.contains("is not a valid l-value") },
    Pat { tool: &["iverilog"], id: "ICV-014", key: "declared-twice", sev: Sev::Error, m: |l| l.contains("has already been declared in this scope") },
    Pat { tool: &["iverilog"], id: "ICV-015", key: "multiple-drivers", sev: Sev::Error, m: |l| l.contains("cannot have multiple drivers") },
    Pat { tool: &["iverilog"], id: "ICV-016", key: "include-missing", sev: Sev::Error, m: |l| l.contains("Include file") && l.contains("not found") },
    Pat { tool: &["iverilog"], id: "ICV-017", key: "port-count", sev: Sev::Error, m: |l| l.contains("Wrong number of ports") },
    Pat { tool: &["iverilog"], id: "ICV-018", key: "top-missing", sev: Sev::Error, m: |l| l.contains("Unable to find the root module") },
    Pat { tool: &["iverilog"], id: "ICV-019", key: "port-width", sev: Sev::Warning, m: |l| l.contains(" expects ") && l.contains("bit(s), given") },
    Pat { tool: &["iverilog"], id: "ICV-020", key: "syntax-error", sev: Sev::Error, m: |l| { let t = l.trim_end(); t.ends_with(": syntax error") || t.ends_with("Syntax error in variable list.") } },
    Pat { tool: &["vvp"], id: "ICV-021", key: "unknown-system-task", sev: Sev::Error, m: |l| l.contains("is not defined by any module") },
    Pat { tool: &["iverilog"], id: "ICV-001", key: "iverilog-syntax", sev: Sev::Error, m: iverilog_syntax },
    // runtime lines of vvp (measured, see simcheck.rs): a memory file that cannot be opened, then $error / failed assert, then $fatal
    Pat { tool: &["vvp"], id: "ICV-006", key: "readmem-missing", sev: Sev::Error, m: |l| l.trim_start().starts_with("ERROR:") && l.contains("$readmem") && l.contains("Unable to open") },
    Pat { tool: &["vvp"], id: "ICV-005", key: "tb-error", sev: Sev::Error, m: |l| l.trim_start().starts_with("ERROR:") },
    Pat { tool: &["vvp"], id: "ICV-005", key: "tb-fatal", sev: Sev::Error, m: |l| l.trim_start().starts_with("FATAL:") },
    Pat { tool: &["nextpnr"], id: "NPR-010", key: "latch-not-possible", sev: Sev::Error, m: |l| l.contains("Unable to place cell") && (l.contains("'LDCE'") || l.contains("'LDPE'") || l.contains("'LDCPE'")) },
    Pat { tool: &["nextpnr"], id: "NPR-011", key: "logic-loop", sev: Sev::Error, m: |l| l.contains("failed due to combinational loops") },
    Pat { tool: &["nextpnr"], id: "NPR-002", key: "clock-conflict", sev: Sev::Error, m: |l| l.contains("found multiple clock constraints on net") },
    // the design does not fit: the placer names the first cell it has no place for, or gives up on the carry chains (measured on the GW1NR-9)
    Pat { tool: &["nextpnr"], id: "NPR-003", key: "device-full", sev: Sev::Error, m: |l| (l.contains("Unable to place cell") && l.contains("no BELs remaining")) || l.contains("Failed to expand region") },
    Pat { tool: &["ofl"], id: "OFL-001", key: "no-board", sev: Sev::Error, m: |l| l.contains("unable to open ftdi device: -3") },
    Pat { tool: &["ofl"], id: "OFL-002", key: "wrong-driver", sev: Sev::Error, m: |l| l.contains("Entity not found") || l.contains("usb_open() failed -4") || l.contains("unable to open ftdi device: -4") },
    // B2-09: a tool that Windows could not start or ended (winerr::exit_text: "... (Windows code 0xC0000135); ...")
    Pat { tool: &["flow", "yosys", "iverilog", "vvp", "nextpnr", "fpga-as", "ofl", "verilator", "g++", "yosys-abc"], id: "FLW-003", key: "tool-could-not-start", sev: Sev::Error, m: |l| l.contains("(Windows code 0xC") },
    Pat { tool: &["flow", "yosys", "iverilog", "vvp", "nextpnr", "fpga-as", "ofl"], id: "FLW-001", key: "tool-missing", sev: Sev::Error, m: |l| l.contains(" not found at ") },
    // SIMILERA Web (report 78): a tool the browser build does not have (webhost.rs; only Icarus Verilog runs in the browser)
    Pat { tool: &["flow", "yosys", "iverilog", "vvp", "nextpnr", "fpga-as", "ofl", "verilator", "g++", "yosys-abc", "openfpgaloader"], id: "FLW-004", key: "tool-not-in-browser", sev: Sev::Error, m: |l| l.contains(crate::webproto::NOT_IN_BROWSER) },
];

/// Does the message table have rules for this tool?
pub fn knows_tool(tool: &str) -> bool { PATS.iter().any(|p| p.tool.contains(&tool)) }

/// Stateful parser for one stream of one tool (state: clocks already reported once, spec 4.2).
pub struct Parser { tool: String, seen: HashSet<String>, routed: bool }

impl Parser {
    pub fn new(tool: &str) -> Parser { Parser { tool: tool.to_string(), seen: HashSet::new(), routed: false } }

    /// At most one message per line. `t` is the time stamp to put in the message.
    pub fn feed(&mut self, line: &str, t: &str, log_ref: Option<(u32, u32)>) -> Option<Msg> {
        let text = line.trim().to_string();
        if text.is_empty() { return None; }
        let tool_ok = |p: &Pat| p.tool.iter().any(|x| *x == self.tool);
        // nextpnr frequency report: one message per clock
        if self.tool == "nextpnr" {
            // nextpnr prints the clock table after placement (an estimate) and again after routing: only the routed figures are reported,
            // so NPR-001 agrees with the timing report and TIM-009/TIM-010 (error log, 2026-12-16)
            if text.contains("Routing complete") { self.routed = true; }
            if !self.routed && text.contains("Max frequency for clock '") { return None; }
            if let Some(i) = text.find("Max frequency for clock '") {
                let rest = &text[i + "Max frequency for clock '".len()..];
                if let Some(e) = rest.find('\'') {
                    let clock = rest[..e].to_string();
                    let (key, sev) = if rest.contains("(PASS at") { ("fmax-pass", Sev::Info) } else if rest.contains("(FAIL at") { ("fmax-fail", Sev::Important) } else { ("", Sev::Info) };
                    if !key.is_empty() {
                        if !self.seen.insert(format!("{clock}/{key}")) { return None; }
                        // N-07: the clock as the student named it ($iopadmap$clk -> clk), as in the report
                        let shown = crate::timingcons::clean_clock(&clock);
                        let text = if shown != clock { text.replacen(&format!("'{clock}'"), &format!("'{shown}'"), 1) } else { text };
                        return Some(Msg { id: "NPR-001".into(), key: key.into(), sev, tool: self.tool.clone(), text, t: t.into(), loc: None, col: None, log_ref });
                    }
                }
            }
        }
        // Yosys's general tri-state note comes once per tri-state buffer: one Info row per run (author's choice, 2026-12-16)
        if self.tool == "yosys" && text.contains("only limited support for tri-state logic") {
            if !self.seen.insert("yosys/tristate-note".into()) { return None; }
            return Some(Msg { id: "YOS-008".into(), key: "tristate-note".into(), sev: Sev::Info, tool: self.tool.clone(),
                text: format!("{text} (shown once; internal tri-state buses are turned into logic before the design check, and tri-state pins use IOBUFs)"),
                t: t.into(), loc: find_loc(&text), col: None, log_ref });
        }
        for p in PATS {
            if tool_ok(p) && (p.m)(&text) {
                // Icarus prints some errors twice in a row (measured: "port ``q'' is not a port of u." twice): one message is enough
                if self.tool == "iverilog" && !self.seen.insert(format!("line:{text}")) { return None; }
                let loc = find_loc(&text);
                let text = if p.id == "YOS-009" { already_driven_text(&text) } else { text };
                return Some(Msg { id: p.id.into(), key: p.key.into(), sev: p.sev, tool: self.tool.clone(), text, t: t.into(), loc, col: None, log_ref });
            }
        }
        None
    }
}

/// Rows of the id table for messages the program raises itself (not matched from tool text): the programmer's refusals (spec 43, GB-P1).
/// Spec 9.4 needs the same rows (HW-001..HW-006), and the text below is the short title shown in the Messages panel.
pub const CODE_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("APP-001", "crash-last-run", Sev::Important, "SIMILERA closed unexpectedly the last time it ran; the reason is shown here"),
    ("HW-001", "part-mismatch", Sev::Error, "the board's FPGA is not the project's part: nothing was loaded"),
    ("HW-002", "board-unverifiable", Sev::Important, "the board's part cannot be verified: loading needs confirmation"),
    ("HW-003", "bitstream-missing", Sev::Error, "the bitstream file does not exist or is not a file"),
    ("HW-004", "load-failed", Sev::Error, "the loader reported a failure"),
    ("HW-005", "flash-refused", Sev::Error, "a flash option was refused: flash programming is version 2"),
    ("HW-006", "no-fpga-on-chain", Sev::Important, "the board's USB chip answers, but no FPGA answers on the JTAG chain: check the board's power (switch, power light, power-source jumper)"),
    ("HW-007", "loading-not-available", Sev::Important, "this version builds the bitstream for the board but cannot load it yet"),
    // LDR-002..LDR-010: the D2XX loader (docs/research/54-d2xx-loader.md, DEC-103). No row asks for a driver change. LDR-001 (library missing) was
    // replaced by LDR-010 on 2026-12-06 (DEC-105: three steps and the help topic); the id LDR-001 is not reused.
    ("LDR-010", "ftd2xx-missing", Sev::Error, "FTDI's driver library (ftd2xx.dll) was not found"),
    ("LDR-002", "no-ftdi-channel", Sev::Error, "the FTDI driver lists no board with a programming channel: check cable, power and port"),
    ("LDR-003", "ftdi-open-failed", Sev::Error, "the board's programming channel could not be opened: another program may hold it"),
    ("LDR-004", "mpsse-sync", Sev::Error, "the board's USB chip did not answer the programmer's self-test"),
    ("LDR-005", "no-fpga-on-chain", Sev::Important, "the USB chip answers, but no FPGA answers on the JTAG chain: check the board's power (switch, power light, power-source jumper)"),
    ("LDR-006", "config-not-done", Sev::Error, "the bitstream was sent but the FPGA did not report DONE"),
    ("LDR-007", "bitfile-invalid", Sev::Error, "the bitstream file cannot be used (Nexys A7: a .bit file, Tang Nano: a .fs file)"),
    ("LDR-008", "load-cancelled", Sev::Important, "the load was stopped before it finished"),
    ("LDR-009", "ftdi-io", Sev::Error, "the USB connection to the board failed during the transfer"),
    // New project wizard and `similera-cli new` (GB-W1) and templates (GB-T1): spec 9.4 needs the same rows
    ("PRJ-001", "name-invalid", Sev::Error, "the project name is not allowed"),
    ("PRJ-002", "destination-not-empty", Sev::Error, "the destination folder already holds files or a project"),
    ("PRJ-003", "write-failed", Sev::Error, "a project file could not be written (nothing is left behind)"),
    ("PRJ-004", "unknown-choice", Sev::Error, "unknown board, example or template"),
    ("PRJ-005", "source-refused", Sev::Error, "a source file was refused (type, name or a duplicate)"),
    ("PRJ-006", "no-clock-port", Sev::Warning, "no clock port was found in the top module: no board constraints were written"),
    ("TPL-001", "value-invalid", Sev::Error, "a template value is not valid"),
    // environment check (GS-1, doctor.rs): spec 9.4 needs the same rows
    ("DOC-001", "tool-missing", Sev::Error, "a program of the tool bundle was not found"),
    ("DOC-002", "tool-not-starting", Sev::Error, "a program of the tool bundle is there but does not start"),
    ("DOC-003", "temp-missing", Sev::Warning, "TEMP or TMP is not set"),
    ("DOC-004", "chipdb-problem", Sev::Error, "the chip database is missing or differs from the recorded SHA-256"),
    ("DOC-005", "xray-missing", Sev::Error, "the X-Ray data folder of the part is missing"),
    ("DOC-006", "not-writable", Sev::Error, "a folder the program writes to does not accept files"),
    ("DOC-007", "board-state", Sev::Warning, "the board is not ready for loading"),
    ("DOC-008", "path-non-ascii", Sev::Warning, "a folder name holds non-ASCII letters"),
    // editor font setting (GS-16, gui/src/fonts.rs): spec 9.4 needs the same rows
    ("FNT-001", "font-fallback", Sev::Warning, "the chosen editor font could not be loaded: the built-in monospace font is used"),
    ("FNT-002", "font-refused", Sev::Error, "a custom font file was refused: not a font, too large, or no usable character map"),
    // lab files (report 75 P1, core/src/lab.rs); N-02 keeps LAB-001..LAB-009 for its lab packs
    ("LAB-010", "lab-file-invalid", Sev::Error, "the lab file cannot be read: not valid JSON, an unknown key, a missing field, a newer format, or a path outside the project"),
    ("LAB-011", "lab-duplicate-id", Sev::Error, "the lab file uses an id twice"),
    ("LAB-017", "lab-unknown-step", Sev::Error, "a step of the lab file requires a step that the file does not have"),
    // TA session key for the submission code (core/src/labkey.rs, author 2026-12-16)
    ("LAB-020", "lab-session-key-invalid", Sev::Error, "a TA session key is too short, or a line of a keys file holds one"),
    // SIMILERA Web (report 78, EW-4): an action that needs a desktop program (gui/src/web.rs)
    ("WEB-001", "not-in-browser", Sev::Warning, "this action needs a program of the desktop SIMILERA, which the browser version does not have"),
    // SIMILERA Web (author 2026-12-23): the board simulation in the browser has only the LEDs, the seven-segment display, the buttons and the switches
    ("WEB-002", "board-part-not-in-browser", Sev::Info, "a part of the board that the design uses is not simulated in the browser"),
    // SIMILERA Web (report 78 section 12): Live needs SharedArrayBuffer, which only a cross-origin isolated page has (gui/src/web.rs)
    ("WEB-003", "live-not-in-this-page", Sev::Warning, "a live board simulation cannot run in this page: the browser gives it no shared memory"),
];

/// Every `(id, key)` this module can raise: the pattern table, the nextpnr frequency report, the status and generic lines, the unknown
/// loader state and the `CODE_ROWS`. `explain.rs` checks that each has an explanation (GS-2). Ids raised in other modules (PIN-, PCK-,
/// FLW-002) are listed in `explain::OTHER_KEYS` and `pack::PCK_ROWS`.
pub fn known_keys() -> Vec<(&'static str, &'static str)> {
    let mut v: Vec<(&'static str, &'static str)> = PATS.iter().map(|p| (p.id, p.key)).collect();
    v.extend([("YOS-008", "tristate-note"), ("NPR-001", "fmax-pass"), ("NPR-001", "fmax-fail"), ("FLW-000", "status"), ("GEN-001", "tool-line"), ("OFL-003", "unknown")]);
    v.extend(CODE_ROWS.iter().map(|r| (r.0, r.1)));
    v.extend(crate::simcheck::KEYS.iter().copied());
    v.sort();
    v.dedup();
    v
}

/// A message for one of the `CODE_ROWS` ids (an unknown id becomes a generic one, never a panic).
pub fn from_code(id: &str, tool: &str, text: String, t: &str) -> Msg {
    match CODE_ROWS.iter().find(|r| r.0 == id) {
        Some(r) => Msg { id: id.into(), key: r.1.into(), sev: r.2, tool: tool.into(), text, t: t.into(), loc: None, col: None, log_ref: None },
        None => Msg::generic(Sev::Error, tool, text, t, None, None),
    }
}
/// Parses a whole stored log (used by `similera-cli messages` and the tests). `log_ref.0` is 0 (no step).
pub fn parse_log(tool: &str, text: &str) -> Vec<Msg> {
    let mut p = Parser::new(tool);
    text.lines().enumerate().filter_map(|(i, l)| p.feed(l, "", Some((0, i as u32)))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// G-08: every measured Icarus line of the common mistakes gets its own id (the error lines) or none (notes and "I give up."), and the flow
    /// classes the notes that follow an error as context, not as errors.
    #[test]
    fn common_icarus_mistakes_get_their_own_ids_and_notes_are_not_errors() {
        let text = include_str!("../tests/fixtures/simcheck/iverilog-common.txt");
        let mut n = 0;
        for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let mut it = l.splitn(3, '\t');
            let (tool, want, line) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
            let got = Parser::new(tool).feed(line, "00:00:00", None).map(|m| format!("{}/{}", m.id, m.key)).unwrap_or_else(|| "-".into());
            assert_eq!(got, want, "{line}");
            if want == "-" && line.contains(": ") && find_loc(line).is_some() { assert_eq!(crate::flow::classify(tool, line).0, crate::flow::Sev::Info, "a note is context: {line}"); }
            if want.starts_with("ICV-021") { assert_eq!(crate::flow::classify(tool, line).0, crate::flow::Sev::Error, "vvp's capital-E Error is an error"); }
            n += 1;
        }
        assert!(n >= 18, "{n} lines");
    }

    #[test]
    fn yosys_error_forms() {
        assert!(yosys_error("ERROR: Design elaboration failed; see full log for details"));
        assert!(yosys_error("delay.sv:5: ERROR: unsynthesizable timing control (ignore with '--ignore-timing')"));
        assert!(!yosys_error("Warning: something ERROR: later"));
        assert!(!yosys_error("some text: ERROR: not a location"));
    }

    #[test]
    fn iverilog_forms() {
        assert!(iverilog_syntax("tb.sv:12: syntax error"));
        assert!(iverilog_syntax("tb.sv:12: error: Unknown module type: foo"));
        assert!(iverilog_syntax("C:\\w\\tb.sv:12: syntax error"));
        assert!(!iverilog_syntax("tb.sv:12: warning: implicit definition"));
        assert!(!iverilog_syntax("1 error(s) during elaboration."));
    }

    #[test]
    fn specific_rule_beats_generic_error() {
        let m = parse_log("yosys", "delay.sv:5: ERROR: unsynthesizable timing control (x)\n");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].id, "YOS-007");
        assert_eq!(m[0].loc, Some(("delay.sv".into(), 5)));
    }

    #[test]
    fn nextpnr_clock_reported_once() {
        // nextpnr prints the routed table twice (measured, fixtures/logs/n_F_freq400.log); the estimate after placement is not reported
        let l = "Info: Max frequency for clock 'clk': 469.48 MHz (PASS at 100.00 MHz)\nInfo: Routing complete.\nInfo: Max frequency for clock 'clk': 391.54 MHz (PASS at 100.00 MHz)\nInfo: Max frequency for clock 'clk': 391.54 MHz (PASS at 100.00 MHz)\n";
        let m = parse_log("nextpnr", l);
        assert_eq!(m.len(), 1);
        assert!(m[0].text.contains("391.54"));
    }

    fn sample() -> Vec<Msg> {
        let mut v = parse_log("yosys", "delay.sv:5: ERROR: unsynthesizable timing control (x)\nWarning: found logic loop in module m\nBuild succeeded: 0 errors, 0 warnings\n");
        v.extend(parse_log("iverilog", "TB RESULT: PASS (3 checks)\n"));
        v.push(Msg::status(Sev::Info, "flow", "Run Synthesis started".into(), "00:01"));
        v
    }

    #[test]
    fn filter_counts_text_and_isolate() {
        let m = sample();
        let mut f = Filter::default();
        // Error 1 (YOS-007), Important 1 (YOS-003), Warning 0, Info 3 (YOS-000, ICV-002 pass, FLW-000)
        assert_eq!(f.counts(&m), [1, 1, 0, 3]);
        assert_eq!(f.visible(&m).len(), 5);
        f.text = "timing".into();
        assert_eq!(f.visible(&m), vec![0]);
        f.text = "ICV-002".into();
        assert_eq!(f.visible(&m).len(), 1);
        f.text = "DELAY.SV".into(); // file name, case-insensitive
        assert_eq!(f.visible(&m), vec![0]);
        f.text.clear();
        assert!(f.isolate(Sev::Error));
        assert_eq!(f.visible(&m), vec![0]);
        assert!(!f.isolate(Sev::Error)); // second time restores everything
        assert_eq!(f.visible(&m).len(), 5);
        assert!(f.isolate(Sev::Info) && f.isolate(Sev::Error)); // switching to another severity stays isolated
        assert_eq!(f.visible(&m), vec![0]);
    }

    fn lmsg(id: &str, key: &str, sev: Sev) -> Msg { Msg { id: id.into(), key: key.into(), sev, tool: "lint".into(), text: "x".into(), t: String::new(), loc: None, col: None, log_ref: None } }

    #[test]
    fn g16_patterns_hide_by_id_prefix_key_or_wildcard() {
        let m = vec![lmsg("LNT-010", "input-unsynchronised", Sev::Warning), lmsg("LNT-009", "clock-from-logic", Sev::Important), lmsg("ICV-012", "port-unknown", Sev::Error), lmsg("LNT-007", "slang-warning", Sev::Warning)];
        assert!(pattern_matches("LNT-01*", "LNT-010/input-unsynchronised") && pattern_matches("lnt-010", "LNT-010/x") && pattern_matches("*/slang-*", "LNT-007/slang-warning"));
        assert!(!pattern_matches("LNT-01", "LNT-010/x") && !pattern_matches("LNT-010/clock*", "LNT-010/input-unsynchronised"));
        let mut f = Filter::default();
        f.suppressed.insert("LNT-01*".into());
        f.suppressed.insert("*/slang-warning".into());
        assert_eq!(f.visible(&m), vec![1, 2]);
        assert_eq!((f.suppressed_count(&m), Filter::entry_count("LNT-01*", &m), Filter::entry_count("*/slang-warning", &m)), (2, 1, 1));
        assert_eq!(f.counts(&m), [1, 1, 0, 0]);
    }

    #[test]
    fn g16_severity_rules_raise_and_lower_but_never_lower_an_error() {
        let (r, bad) = parse_sev_rules(" LNT-010/*:error , LNT-*:info, ICV-*:warning, oops, X:loud ");
        assert_eq!(bad, vec!["oops".to_string(), "X:loud".to_string()]);
        assert_eq!(format_sev_rules(&r), "LNT-010/*:error,LNT-*:info,ICV-*:warning");
        let mut m = vec![lmsg("LNT-010", "input-unsynchronised", Sev::Warning), lmsg("LNT-009", "clock-from-logic", Sev::Important), lmsg("ICV-012", "port-unknown", Sev::Error), lmsg("FLW-000", "status", Sev::Info)];
        apply_sev_rules(&r, &mut m);
        assert_eq!(m.iter().map(|x| x.sev).collect::<Vec<_>>(), vec![Sev::Error, Sev::Info, Sev::Error, Sev::Info], "first rule wins; the Error stays");
        apply_sev_rules(&r, &mut m);
        assert_eq!(m[0].sev, Sev::Error, "applying twice changes nothing");
    }

    #[test]
    fn suppression_is_by_id_and_key_and_round_trips() {
        let m = sample();
        let mut f = Filter::default();
        f.suppressed.insert("ICV-002/tb-pass".into());
        assert_eq!(f.suppressed_count(&m), 1);
        assert_eq!(f.counts(&m)[3], 2);
        assert_eq!(f.visible(&m).len(), 4);
        // the failing form of the same id is not suppressed
        let fail = parse_log("vvp", "TB RESULT: FAIL (2 errors)\n");
        assert!(f.passes(&fail[0]));
        let text = format_suppressed(&f.suppressed);
        assert_eq!(text, "ICV-002/tb-pass");
        assert_eq!(parse_suppressed(&format!(" {text} , ,YOS-000/summary")).len(), 2);
    }

    #[test]
    fn source_filter_shows_only_the_chosen_tool() {
        let mut m = sample();
        m.push(Msg { id: "LNT-003".into(), key: "width-expand".into(), sev: Sev::Warning, tool: "lint".into(), text: "w".into(), t: "".into(), loc: None, col: None, log_ref: None });
        let mut f = Filter::default();
        assert_eq!(f.visible(&m).len(), 6);
        f.only_tool = Some("lint".into());
        assert_eq!(f.visible(&m), vec![5]);
        // chips keep counting every source; the source filter only narrows the rows
        assert_eq!(f.counts(&m)[2], 1);
        f.only_tool = None;
        assert_eq!(f.visible(&m).len(), 6);
    }

    #[test]
    fn missing_tool_message() {
        let m = parse_log("yosys", "yosys.exe not found at C:\\x\\yosys.exe. Set the tool folder in Tools > Settings.\n");
        assert_eq!(m[0].id, "FLW-001");
    }
    #[test]
    fn real_ftdi_busy_text_is_ofl_002() {
        let t = include_str!("../tests/fixtures/hw/load_busy_2026-12-03.txt");
        let v = parse_log("ofl", t);
        assert_eq!(v.iter().filter(|m| m.id == "OFL-002").count(), 1, "{v:?}");
    }
    #[test]
    fn hw_code_rows_make_messages() {
        for id in ["HW-001", "HW-002", "HW-003", "HW-004", "HW-005", "HW-006", "HW-007"] { let m = from_code(id, "ofl", "x".into(), "t"); assert_eq!(m.id, id); assert_ne!(m.key, "tool-line"); }
        assert_eq!(from_code("HW-099", "ofl", "x".into(), "t").id, "GEN-001");
        assert_eq!(CODE_ROWS.iter().find(|r| r.0 == "HW-002").unwrap().2, Sev::Important);
    }}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-07 (report 64, row S5): the timing constraints of a project's constraints file, as the open flow uses them. No GUI types.
// What nextpnr-himbaechel (xilinx uarch, the rc.3 bundle) does with each command was measured (docs/research/measurements/v2-next/n07-probe.md):
// - `create_clock -period P [get_ports X]` / `[get_nets X]`: applied, one constraint per clock; several clocks are fine;
// - `-name` is only a name; `-waveform` and `-add` are ignored with a warning (the duty cycle and the phase are not used);
// - `create_clock ... [get_pins ...]`: nextpnr stops (exit 125);
// - `create_generated_clock`, `set_clock_groups`, `set_false_path`, `set_multicycle_path`, `set_max_delay`, `set_min_delay`, `set_input_delay`,
//   `set_output_delay` (and the other SDC timing commands): read, NOT applied (the report is the same with or without them);
// - a clock that the MMCM/PLL makes from a constrained input clock gets its constraint by itself.
// So each command is classified Applied / Partly / NotApplied / Error and the student is told, at the line, what the open flow does with it.
use crate::messages::{Msg, Sev};

pub const TIM_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("TIM-001", "not-applied", Sev::Warning, "a timing constraint that the open-source flow reads but does not apply"),
    ("TIM-002", "option-ignored", Sev::Warning, "an option of create_clock that the open-source flow ignores (a -waveform with another duty cycle or phase than 50 % from 0)"),
    ("TIM-003", "pins-target", Sev::Error, "create_clock on get_pins: the place-and-route tool stops on it"),
    ("TIM-004", "not-a-port", Sev::Important, "create_clock names a port the top module does not have"),
    ("TIM-005", "period-invalid", Sev::Error, "create_clock without a usable -period"),
    ("TIM-006", "same-port-twice", Sev::Error, "two create_clock lines for the same port: the place-and-route tool stops on it"),
    ("TIM-007", "default-clock", Sev::Important, "a clock without create_clock was timed at the default 100 MHz"),
    ("TIM-008", "primitive-in-sv", Sev::Error, "a Xilinx primitive (an MMCM, a PLL, a clock buffer ...) is instantiated in a SystemVerilog file: put it in a Verilog (.v) wrapper module"),
    // S29 (error log 2026-12-16): nextpnr runs with --timing-allow-fail; the flow decides what a failing clock means
    ("TIM-009", "default-clock-slow", Sev::Important, "a clock without create_clock (made by logic, or an input with no constraint) does not reach the default 100 MHz it was timed at: the bitstream is still written"),
    ("TIM-010", "clock-fails-timing", Sev::Error, "a clock with a create_clock does not reach its period: Implementation stops unless the project allows timing failures (Settings > Project)"),
];

/// The project key that lets a build go on when a clock with a create_clock fails timing (S29): `timing_allow_fail=1` in similera.proj.
pub const ALLOW_FAIL_KEY: &str = "timing_allow_fail";

/// The project's choice for a constrained clock that fails timing: true (`1`, `true`, `yes`, `on`) = an Important warning and the bitstream is
/// written; false (absent or anything else) = Implementation stops with TIM-010.
pub fn allow_fail(p: &crate::project::Project) -> bool {
    p.get(ALLOW_FAIL_KEY).map_or(false, |v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

/// What one clock that failed timing means for the build (S29). `default_clocks`: the clocks nextpnr timed at its default (`default_clocks`),
/// `names`: create_clock `-name`s by target (`clock_names`). `board_clock`: the pin file holds no timing, the target is the clock of the board or of
/// its PLL (Gowin). Returns the message and whether Implementation must stop.
pub fn failed_clock_msg(clock: &str, mhz: f32, target: f32, default_clocks: &[String], names: &[(String, String)], allow: bool, board_clock: bool, t: &str) -> (Msg, bool) {
    let shown = clean_clock(clock);
    let row = |id: &str| TIM_ROWS.iter().find(|r| r.0 == id).map_or(("", Sev::Warning), |r| (r.1, r.2));
    if default_clocks.iter().any(|d| *d == shown) {
        let (key, sev) = row("TIM-009");
        let text = format!("clock {shown} has no create_clock (a clock made by logic, or an input with no constraint), so it was timed at the default {target:.2} MHz; \
            it reaches {mhz:.2} MHz. This is a warning, not a failure: the bitstream is written. If this clock is a slow one (a button, a divided clock), the result is fine; \
            if it really runs at {target:.2} MHz or faster, the design may misbehave: give it a create_clock with its real period, or clock the logic from the board clock with a clock enable");
        return (Msg { id: "TIM-009".into(), key: key.into(), sev, tool: "timing".into(), text, t: t.into(), loc: None, col: None, log_ref: None }, false);
    }
    let name = names.iter().find(|(tg, _)| *tg == shown).map_or(shown.clone(), |(_, n)| format!("{n} (port {shown})"));
    let (key, sev) = row("TIM-010");
    let what = if board_clock { "target" } else { "create_clock target" };
    let slower = if board_clock { "run the design slower (a clock enable, or a PLL with a lower output)" } else { "lower the clock (a larger -period)" };
    let (sev, text, stop) = if allow {
        (Sev::Important, format!("clock {name} reaches {mhz:.2} MHz, below its {what} of {target:.2} MHz: the bitstream is still written because the project allows timing failures ({ALLOW_FAIL_KEY}=1); the design may misbehave on the board"), false)
    } else {
        (sev, format!("clock {name} reaches {mhz:.2} MHz, below its {what} of {target:.2} MHz: Implementation stops here. Make the slowest path shorter (see the timing report), \
            {slower}, or, to test on the board anyway, tick \"Write the bitstream even when a constrained clock fails timing\" in Settings > Project ({ALLOW_FAIL_KEY}=1)"), true)
    };
    (Msg { id: "TIM-010".into(), key: key.into(), sev, tool: "timing".into(), text, t: t.into(), loc: None, col: None, log_ref: None }, stop)
}

/// The `-name` of each applied create_clock, by its target: (target, name).
pub fn clock_names(items: &[Item]) -> Vec<(String, String)> {
    clocks(items).into_iter().filter_map(|c| c.name.clone().map(|n| (c.target.clone(), n))).collect()
}

/// S15: the constraints text as the bundle's nextpnr reads it without warnings: on create_clock lines `-add`, `-name <n>` and
/// `-waveform {...}` are removed (nextpnr ignores each with "ignoring unsupported XDC option"; SIMILERA has already checked them: `check`).
/// Line numbers do not change. `None` when nothing changes, else the text and the number of lines changed.
pub fn xdc_for_nextpnr(text: &str) -> Option<(String, usize)> {
    let mut n = 0;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if !t.starts_with("create_clock") { out.push_str(line); continue; }
        let (body, nl) = match line.strip_suffix("\r\n") { Some(b) => (b, "\r\n"), None => match line.strip_suffix('\n') { Some(b) => (b, "\n"), None => (line, "") } };
        let indent = &body[..body.len() - body.trim_start().len()];
        // the command up to a `;` or `#` comment tail, which is kept as written
        let cut = body.find(';').or_else(|| body.find('#')).unwrap_or(body.len());
        let (cmd, tail) = body.split_at(cut);
        let mut words: Vec<String> = vec![];
        let mut changed = false;
        let mut it = cmd.trim().split_whitespace().peekable();
        while let Some(w) = it.next() {
            match w {
                "-add" => changed = true,
                "-name" => { changed = true; it.next(); }
                "-waveform" => {
                    changed = true;
                    // `{0 5}` may be one word or several: skip up to the closing brace
                    if let Some(v) = it.next() { if v.starts_with('{') && !v.contains('}') { for x in it.by_ref() { if x.contains('}') { break; } } } }
                }
                _ => words.push(w.to_string()),
            }
        }
        if !changed { out.push_str(line); continue; }
        n += 1;
        out.push_str(indent);
        out.push_str(&words.join(" "));
        if !tail.is_empty() { out.push(' '); out.push_str(tail.trim_start()); }
        out.push_str(nl);
    }
    if n == 0 { None } else { Some((out, n)) }
}

/// The timing commands the open flow reads without applying them (measured or, for the rarer ones, by the upstream parser that ignores every
/// command but `create_clock` and `set_property` [D]).
pub const NOT_APPLIED: &[&str] = &[
    "create_generated_clock", "set_clock_groups", "set_false_path", "set_multicycle_path", "set_max_delay", "set_min_delay", "set_input_delay",
    "set_output_delay", "set_clock_uncertainty", "set_clock_latency", "set_input_jitter", "set_system_jitter", "set_disable_timing",
    "set_case_analysis", "set_max_skew", "set_bus_skew", "set_data_check", "set_clock_sense", "group_path",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// used as written
    Applied,
    /// used, but part of it is ignored (the reason)
    Partly(String),
    /// read and ignored by the open flow (the reason)
    NotApplied(String),
    /// the place-and-route step would stop, or the command cannot work
    Error(String),
    /// not a timing command (`set_property` ...)
    Other,
}

impl Status {
    pub fn label(&self) -> &'static str { match self { Status::Applied => "applied", Status::Partly(_) => "partly applied", Status::NotApplied(_) => "not applied", Status::Error(_) => "error", Status::Other => "-" } }
}

/// A clock defined by `create_clock`.
#[derive(Clone, Debug, PartialEq)]
pub struct Clock { pub target: String, pub on_net: bool, pub period_ns: f64, pub name: Option<String> }

impl Clock { pub fn mhz(&self) -> f64 { 1000.0 / self.period_ns } }

/// One command of the constraints file.
#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub line: usize, pub cmd: String, pub text: String, pub status: Status, pub clock: Option<Clock>, pub msg: Option<&'static str> }

/// The commands of a constraints file: comment lines skipped, `; # note` tails cut, backslash continuations joined (the first line counts).
fn commands(xdc: &str) -> Vec<(usize, String)> {
    let mut out = vec![];
    let mut cur: Option<(usize, String)> = None;
    for (i, raw) in xdc.split('\n').enumerate() {
        let l = raw.trim_end_matches('\r');
        let t = l.trim();
        let body = match &cur { Some(_) => t.to_string(), None => { if t.is_empty() || t.starts_with('#') { continue; } t.to_string() } };
        let body = match body.find(";") { Some(p) if body[p + 1..].trim_start().starts_with('#') || body[p + 1..].trim().is_empty() => body[..p].trim_end().to_string(), _ => body };
        let (part, cont) = match body.strip_suffix('\\') { Some(b) => (b.trim_end().to_string(), true), None => (body, false) };
        match cur.as_mut() { Some((_, s)) => { s.push(' '); s.push_str(&part); } None => cur = Some((i + 1, part)) }
        if !cont { if let Some(c) = cur.take() { out.push(c); } }
    }
    if let Some(c) = cur { out.push(c); }
    out
}

/// The word after a flag.
fn flag_value<'a>(words: &[&'a str], flag: &str) -> Option<&'a str> { words.iter().position(|w| *w == flag).and_then(|i| words.get(i + 1).copied()) }

/// `{a b}` after a flag as numbers.
fn braces_after(cmd: &str, flag: &str) -> Option<Vec<f64>> {
    let i = cmd.find(flag)?;
    let rest = &cmd[i + flag.len()..];
    let o = rest.find('{')?;
    let c = rest[o..].find('}')?;
    Some(rest[o + 1..o + c].split_whitespace().filter_map(|s| s.parse().ok()).collect())
}

/// `[get_ports X]` / `[get_ports {X}]` -> ("get_ports", "X").
fn target_of(cmd: &str) -> Option<(&'static str, String)> {
    for kind in ["get_ports", "get_nets", "get_pins", "get_cells", "get_clocks"] {
        if let Some(i) = cmd.find(kind) {
            let rest = &cmd[i + kind.len()..];
            let end = rest.find(']').unwrap_or(rest.len());
            let inner = rest[..end].trim().trim_start_matches('{').trim_end_matches('}').trim();
            let name = inner.split_whitespace().find(|w| !w.starts_with('-')).unwrap_or("").to_string();
            let k: &'static str = match kind { "get_ports" => "get_ports", "get_nets" => "get_nets", "get_pins" => "get_pins", "get_cells" => "get_cells", _ => "get_clocks" };
            return Some((k, name));
        }
    }
    None
}

/// Classifies every command of `xdc`. `ports`: the top module's port names (empty: not checked).
pub fn check(xdc: &str, ports: &[String]) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    for (line, text) in commands(xdc) {
        let words: Vec<&str> = text.split_whitespace().collect();
        let Some(cmd) = words.first().map(|w| w.to_string()) else { continue };
        let mut it = Item { line, cmd: cmd.clone(), text: text.clone(), status: Status::Other, clock: None, msg: None };
        if cmd == "create_clock" {
            let period = flag_value(&words, "-period").and_then(|p| p.parse::<f64>().ok()).filter(|p| p.is_finite() && *p > 0.0);
            match (period, target_of(&text)) {
                (_, Some(("get_pins", t))) => { it.status = Status::Error(format!("create_clock on get_pins ({t}): the place-and-route tool stops on it; name the clock port with get_ports")); it.msg = Some("TIM-003"); }
                (None, _) => { it.status = Status::Error("no usable -period (a number of ns above 0)".into()); it.msg = Some("TIM-005"); }
                (Some(p), Some((kind, t))) if kind == "get_ports" || kind == "get_nets" => {
                    let mut notes: Vec<String> = vec![];
                    if let Some(w) = braces_after(&text, "-waveform") {
                        let plain = w.len() == 2 && w[0].abs() < 1e-9 && (w[1] - p / 2.0).abs() < 1e-6;
                        if !plain { notes.push(format!("-waveform {{{}}} is ignored: the open flow times every clock with a 50 % duty cycle from 0", w.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" "))); }
                    }
                    // S15: `-add` (Digilent's master XDC) only says "a further clock on this target"; with one clock per port it changes nothing
                    // and is accepted silently, like `-name` (kept as the clock's name) and the plain 50 % `-waveform`
                    let base = t.split('[').next().unwrap_or(&t).to_string();
                    let clock = Clock { target: t.clone(), on_net: kind == "get_nets", period_ns: p, name: flag_value(&words, "-name").map(|s| s.to_string()) };
                    if kind == "get_ports" && !ports.is_empty() && !ports.iter().any(|x| *x == base) {
                        it.status = Status::NotApplied(format!("the top module has no port {t}: this clock does nothing"));
                        it.msg = Some("TIM-004");
                    } else if let Some(prev) = out.iter().find(|o| o.clock.as_ref().map_or(false, |c| c.target == t)) {
                        it.status = Status::Error(format!("{t} already has a clock at line {}: the place-and-route tool stops on two clocks for one port", prev.line));
                        it.msg = Some("TIM-006");
                    } else if !notes.is_empty() {
                        it.status = Status::Partly(notes.join("; "));
                        it.msg = Some("TIM-002");
                    } else { it.status = Status::Applied; }
                    it.clock = Some(clock);
                }
                (Some(_), other) => { it.status = Status::NotApplied(format!("the clock target {} is not read: use [get_ports <port>]", other.map_or("(none)".to_string(), |o| format!("[{} {}]", o.0, o.1)))); it.msg = Some("TIM-004"); }
            }
        } else if NOT_APPLIED.contains(&cmd.as_str()) {
            let why = match cmd.as_str() {
                "set_false_path" | "set_clock_groups" => "the open flow still times these paths; the report shows them like any other",
                "set_input_delay" | "set_output_delay" => "the open flow does not time the paths from inputs and to outputs at all",
                "create_generated_clock" => "a clock made by an MMCM or PLL gets its constraint by itself; a clock made by logic (a counter) is not timed as such",
                "set_multicycle_path" | "set_max_delay" | "set_min_delay" => "every path is timed for one clock cycle",
                _ => "the open flow reads only create_clock among the timing commands",
            };
            it.status = Status::NotApplied(why.into());
            it.msg = Some("TIM-001");
        }
        out.push(it);
    }
    out
}

/// The clocks of the file that the open flow uses (applied or partly applied).
pub fn clocks(items: &[Item]) -> Vec<&Clock> { items.iter().filter(|i| matches!(i.status, Status::Applied | Status::Partly(_))).filter_map(|i| i.clock.as_ref()).collect() }

/// The findings as messages, at their line of `file`.
pub fn messages(items: &[Item], file: &str, t: &str) -> Vec<Msg> {
    items.iter().filter_map(|i| {
        let id = i.msg?;
        let (key, sev) = TIM_ROWS.iter().find(|r| r.0 == id).map_or(("", Sev::Warning), |r| (r.1, r.2));
        let why = match &i.status { Status::Partly(s) | Status::NotApplied(s) | Status::Error(s) => s.clone(), _ => String::new() };
        let text = if id == "TIM-001" { format!("{} is not applied by the open-source flow: {why}", i.cmd) } else { format!("{}: {why}", i.cmd) };
        Some(Msg { id: id.into(), key: key.into(), sev, tool: "timing".into(), text, t: t.into(), loc: Some((file.to_string(), i.line)), col: None, log_ref: None })
    }).collect()
}

/// The primitives of the Xilinx 7-series and of Gowin a student design may instantiate by name (clocking, I/O, memory, DSP and the slice cells).
pub const PRIMITIVES: &[&str] = &[
    "MMCME2_ADV", "MMCME2_BASE", "PLLE2_ADV", "PLLE2_BASE", "BUFG", "BUFGCE", "BUFGCTRL", "BUFGMUX", "BUFH", "BUFR", "BUFIO", "BUFMR",
    "IBUF", "IBUFG", "IBUFDS", "IBUFGDS", "OBUF", "OBUFDS", "OBUFT", "IOBUF", "IOBUFDS", "IDDR", "ODDR", "IDELAYE2", "ODELAYE2", "IDELAYCTRL",
    "ISERDESE2", "OSERDESE2", "XADC", "STARTUPE2", "DNA_PORT", "RAMB18E1", "RAMB36E1", "DSP48E1", "SRL16E", "SRLC32E", "CARRY4", "MUXF7", "MUXF8",
    "LUT1", "LUT2", "LUT3", "LUT4", "LUT5", "LUT6", "FDRE", "FDSE", "FDCE", "FDPE", "LDCE", "LDPE",
    // Gowin (names of Yosys' cell library for the family)
    "rPLL", "PLLVR", "CLKDIV", "CLKDIV2", "DQCE", "DCS", "OSC", "TLVDS_IBUF", "TLVDS_OBUF", "ELVDS_IBUF", "ELVDS_OBUF", "IDES8", "OSER8", "OSER10", "IODELAY",
    "RAM16SDP4", "SDPB", "SPX9", "DPB", "DPX9B", "SDPX9B", "pROM", "pROMX9", "MULT9X9", "MULT18X18", "MULT36X36",
];

/// The primitives a source text instantiates: (line, primitive), a scan of the first word of each line (comments skipped).
pub fn primitives_in(text: &str) -> Vec<(usize, &'static str)> {
    let t = crate::simnet::strip_comments(text);
    let mut out = vec![];
    for (i, l) in t.lines().enumerate() {
        let first = l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).find(|w| !w.is_empty());
        if let Some(p) = PRIMITIVES.iter().find(|p| first == Some(**p)) {
            // `NAME #(` or `NAME inst (`: an instance, not a word in an expression
            let rest = l.trim_start()[p.len()..].trim_start();
            if rest.starts_with('#') || rest.chars().next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_') { out.push((i + 1, *p)); }
        }
    }
    out
}

/// TIM-008: the primitives a `.sv` design file instantiates (the SystemVerilog reader of the open flow does not know them, and cannot pass
/// real-valued parameters such as an MMCM's CLKIN1_PERIOD to a blackbox [M, n07-probe.md part C]): (line, primitive).
pub fn real_param_primitives_in_sv(text: &str) -> Vec<(usize, &'static str)> {
    const P: &[&str] = &["MMCME2_ADV", "MMCME2_BASE", "PLLE2_ADV", "PLLE2_BASE", "rPLL", "PLLVR"];
    let t = crate::simnet::strip_comments(text);
    let mut out = vec![];
    for (i, l) in t.lines().enumerate() {
        let first = l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).find(|w| !w.is_empty());
        if let Some(p) = P.iter().find(|p| first == Some(**p)) { out.push((i + 1, *p)); }
    }
    out
}

/// TIM-007: the clocks nextpnr timed at its default (lines of its log: "... timed at the default 100.00 MHz" name the net).
pub fn default_clocks(pnr_log: &str) -> Vec<String> {
    pnr_log.lines().filter(|l| l.contains("timed at the default")).filter_map(|l| {
        let a = l.find('\'')?; let b = l[a + 1..].find('\'')?;
        Some(clean_clock(&l[a + 1..a + 1 + b]))
    }).collect()
}

/// A clock name as nextpnr writes it, as the student wrote it: `$iopadmap$clk` -> `clk`, `$auto$clkbufmap.cc:262:execute$2231` stays.
pub fn clean_clock(n: &str) -> String { n.strip_prefix("$iopadmap$").unwrap_or(n).trim_start_matches('\\').to_string() }

/// What stands in for timing constraints on a board whose pin file has none (Gowin).
pub fn no_timing_text(part: &str) -> String {
    let mhz = crate::board::BoardPack::for_part(part).map_or(String::new(), |b| format!(", {} MHz", b.clock.mhz));
    format!("the pin file of this board holds no timing constraints. The target is the clock of the board{mhz}; a clock that a PLL makes gets its own target from the PLL's settings.")
}

/// `similera-cli timing <project-dir>`: what the open flow does with each command of the constraints file, and the clocks it uses. Exit 0, 1 when a
/// command would stop the place-and-route tool, 2 usage or no constraints file.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("usage: similera-cli timing <project-dir>"); return 2 };
    let p = match crate::project::Project::load(std::path::Path::new(dir)) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 2 } };
    let Some(x) = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == crate::project::Kind::Constraint)) else { eprintln!("the project has no constraints file"); return 2 };
    if crate::board::is_cst(&x.name) {
        println!("{}: {}", x.name, no_timing_text(&p.part));
        return 0;
    }
    let ports: Vec<String> = p.top_ports().into_iter().map(|x| x.name).collect();
    let items = check(&x.text, &ports);
    println!("{}: timing commands and what the open-source flow does with them", x.name);
    for i in items.iter().filter(|i| i.status != Status::Other) {
        let why = match &i.status { Status::Partly(s) | Status::NotApplied(s) | Status::Error(s) => format!(": {s}"), _ => String::new() };
        println!("  line {:>3}  {:<15} {}{why}", i.line, i.status.label(), i.cmd);
    }
    let c = clocks(&items);
    if c.is_empty() { println!("no clock is constrained: nextpnr times every clock at its default of 100 MHz"); }
    for k in &c { println!("  clock {}{} {}: {} ns ({:.2} MHz)", k.name.as_ref().map_or(String::new(), |n| format!("{n} on ")), if k.on_net { "net" } else { "port" }, k.target, crate::clockcfg::fmt_num(k.period_ns), k.mhz()); }
    if items.iter().any(|i| matches!(i.status, Status::Error(_))) { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XDC: &str = "## Clock\n\
        create_clock -add -name sys_clk_pin -period 10.00 -waveform {0 5} [get_ports {CLK100MHZ}];\n\
        create_clock -period 8 -waveform {0 2} [get_ports clk2] ; # 25 % duty\n\
        create_clock -period 20 [get_pins u_mmcm/CLKOUT0]\n\
        create_clock [get_ports clk3]\n\
        create_clock -period 5 [get_ports nope]\n\
        create_clock -period 9 [get_ports clk2]\n\
        set_false_path -from [get_clocks a] -to [get_clocks b]\n\
        set_input_delay -clock sys_clk_pin 2.0 \\\n   [get_ports {sw[0]}]\n\
        set_property PACKAGE_PIN E3 [get_ports CLK100MHZ]\n\
        create_clock -period 12.5 -name n1 [get_nets slow_clk]\n";

    #[test]
    fn every_command_is_classified_at_its_line() {
        let ports: Vec<String> = ["CLK100MHZ", "clk2", "clk3", "sw"].iter().map(|s| s.to_string()).collect();
        let v = check(XDC, &ports);
        let s: Vec<(usize, &str, Option<&str>)> = v.iter().map(|i| (i.line, i.status.label(), i.msg)).collect();
        assert_eq!(s, vec![
            (2, "applied", None),                     // S15: -add, -name and the plain 0 5 waveform (Digilent's master XDC line) are accepted
            (3, "partly applied", Some("TIM-002")),   // 25 % duty
            (4, "error", Some("TIM-003")),
            (5, "error", Some("TIM-005")),
            (6, "not applied", Some("TIM-004")),
            (7, "error", Some("TIM-006")),
            (8, "not applied", Some("TIM-001")),
            (9, "not applied", Some("TIM-001")),      // continued on line 10
            (11, "-", None),
            (12, "applied", None),
        ], "{v:#?}");
        let c = clocks(&v);
        assert_eq!(c.iter().map(|c| (c.target.as_str(), c.period_ns)).collect::<Vec<_>>(), vec![("CLK100MHZ", 10.0), ("clk2", 8.0), ("slow_clk", 12.5)]);
        assert!(c[2].on_net);
        let m = messages(&v, "a.xdc", "t");
        assert_eq!(m.len(), 7, "one per line with a finding (lines 3 to 9)");
        assert_eq!(clock_names(&v), vec![("CLK100MHZ".to_string(), "sys_clk_pin".to_string()), ("slow_clk".to_string(), "n1".to_string())]);
        assert!(m.iter().any(|x| x.id == "TIM-001" && x.text.starts_with("set_false_path is not applied") && x.loc == Some(("a.xdc".into(), 8))));
        assert!(m.iter().any(|x| x.id == "TIM-003" && x.sev == Sev::Error));
    }

    #[test]
    fn the_board_files_and_the_fixtures_have_only_applied_clocks() {
        let fx = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures");
        for (dir, file, n) in [("mini-cpu", "mini_cpu.xdc", 1), ("twoclk", "twoclk.xdc", 2), ("led4", "led4.xdc", 1)] {
            let Ok(t) = crate::fsx::read_to_string(fx.join(dir).join(file)) else { continue };
            let v = check(&t, &[]);
            assert!(v.iter().all(|i| i.msg.is_none()), "{dir}: {:?}", v.iter().filter(|i| i.msg.is_some()).collect::<Vec<_>>());
            assert_eq!(clocks(&v).len(), n, "{dir}");
        }
    }

    #[test]
    fn primitives_in_sv_and_default_clocks() {
        assert_eq!(real_param_primitives_in_sv("module t;\n  // MMCME2_ADV in a comment\n  MMCME2_ADV #(.CLKIN1_PERIOD(10.0)) u (.CLKIN1(c));\n  BUFG b (.I(x), .O(y));\nendmodule\n"), vec![(3, "MMCME2_ADV")]);
        assert_eq!(primitives_in("module t;\n  // BUFG in a comment\n  MMCME2_ADV #(.CLKIN1_PERIOD(10.0)) u (.CLKIN1(c));\n  BUFG b (.I(x), .O(y));\n  assign LUT4 = 1;\nendmodule\n"), vec![(3, "MMCME2_ADV"), (4, "BUFG")]);
        assert_eq!(default_clocks("Warning: Clock net 'u_ce.clk' has no timing constraint and will be timed at the default 100.00 MHz.\nWarning: Clock net '$iopadmap$clk2' has no timing constraint and will be timed at the default 100.00 MHz.\n"), vec!["u_ce.clk".to_string(), "clk2".to_string()]);
        assert_eq!(clean_clock("$iopadmap$clk"), "clk");
    }

    /// S15: Digilent's master XDC line goes to nextpnr without the options it would warn about; other lines and the line count stay.
    #[test]
    fn create_clock_options_are_removed_for_nextpnr() {
        let x = "## Clock signal\r\nset_property -dict { PACKAGE_PIN E3 IOSTANDARD LVCMOS33 } [get_ports { CLK100MHZ }];\r\ncreate_clock -add -name sys_clk_pin -period 10.00 -waveform {0 5} [get_ports {CLK100MHZ}];\r\n  create_clock -period 20 -waveform { 0 10 } [get_nets slow] ; # slow\ncreate_clock -period 8 [get_ports c2]\n";
        let (t, n) = xdc_for_nextpnr(x).unwrap();
        assert_eq!(n, 2);
        assert_eq!(t, "## Clock signal\r\nset_property -dict { PACKAGE_PIN E3 IOSTANDARD LVCMOS33 } [get_ports { CLK100MHZ }];\r\ncreate_clock -period 10.00 [get_ports {CLK100MHZ}] ;\r\n  create_clock -period 20 [get_nets slow] ; # slow\ncreate_clock -period 8 [get_ports c2]\n");
        assert_eq!(t.lines().count(), x.lines().count());
        assert!(xdc_for_nextpnr("create_clock -period 8 [get_ports c2]\n# create_clock -add -name x\n").is_none());
        // the stripped line is still read the same by SIMILERA's own check
        let v = check(&t, &[]);
        assert_eq!(clocks(&v).iter().map(|c| (c.target.as_str(), c.period_ns)).collect::<Vec<_>>(), vec![("CLK100MHZ", 10.0), ("slow", 20.0), ("c2", 8.0)]);
    }

    /// S29: a failing clock without create_clock is a warning and the build goes on; a failing constrained clock stops unless allowed.
    #[test]
    fn failed_clocks_warn_or_stop() {
        let defaults = vec!["BTN_MIDDLE".to_string()];
        let names = vec![("CLK100MHZ".to_string(), "sys_clk_pin".to_string())];
        let (m, stop) = failed_clock_msg("BTN_MIDDLE", 85.4, 100.0, &defaults, &names, false, false, "t");
        assert!(!stop);
        assert_eq!((m.id.as_str(), m.sev), ("TIM-009", Sev::Important));
        assert!(m.text.contains("no create_clock") && m.text.contains("made by logic") && m.text.contains("100.00 MHz") && m.text.contains("85.40 MHz") && m.text.contains("bitstream is written"), "{}", m.text);
        let (m, stop) = failed_clock_msg("$iopadmap$CLK100MHZ", 90.0, 100.0, &defaults, &names, false, false, "t");
        assert!(stop);
        assert_eq!((m.id.as_str(), m.sev), ("TIM-010", Sev::Error));
        assert!(m.text.contains("sys_clk_pin (port CLK100MHZ)") && m.text.contains(ALLOW_FAIL_KEY), "{}", m.text);
        let (m, stop) = failed_clock_msg("CLK100MHZ", 90.0, 100.0, &defaults, &names, true, false, "t");
        assert!(!stop);
        assert_eq!((m.id.as_str(), m.sev), ("TIM-010", Sev::Important));
        let mk = |v: Option<&str>| crate::project::Project { name: "p".into(), dir: Default::default(), part: String::new(), top: String::new(), docs: vec![], format: 1, extra: v.map(|x| vec![(ALLOW_FAIL_KEY.to_string(), x.to_string())]).unwrap_or_default() };
        assert!(!allow_fail(&mk(None)) && !allow_fail(&mk(Some("0"))) && !allow_fail(&mk(Some(""))));
        assert!(allow_fail(&mk(Some("1"))) && allow_fail(&mk(Some(" TRUE "))));
    }
}

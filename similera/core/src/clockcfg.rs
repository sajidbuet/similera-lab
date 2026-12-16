// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The clock-period field (spec 43, GS-7): one value, a period in ns or a frequency in MHz, bound to the `create_clock` line of the project's
// constraints file. Editing the value rewrites the period of that line (and scales a `-waveform` with it), leaves every other line and the
// end-of-line style as they are, adds a line for the clock port when the file has none, and refuses, listing them, when the file defines
// several clocks (it does not guess which one is meant).
// Measured (probe P5): nextpnr takes the target from the XDC `create_clock`, and that value wins over `--freq`; `--sdc` together with an XDC
// clock errors out. So the field only edits the XDC line; the target that will be used is `1000 / period` MHz.
use crate::messages::Sev;
use crate::project::Project;

/// Messages of this module: the same rows must be in spec 9.4; explanations are in `explanations.md`.
pub const CLK_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("CLK-001", "several-clocks", Sev::Error, "the constraints file defines more than one clock: the Clock field does not guess which one to change"),
    ("CLK-002", "value-invalid", Sev::Error, "the clock period or frequency is not a number in the range 1 ns to 10,000 ns"),
    ("CLK-003", "no-clock-found", Sev::Error, "the constraints file has no create_clock line and no clock port is known: there is nothing to change"),
];

/// Smallest and largest period the field accepts, in ns (1000 MHz to 0.1 MHz).
pub const MIN_NS: f64 = 1.0;
pub const MAX_NS: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit { Ns, Mhz }

/// Period in ns of a value typed in the field.
pub fn to_ns(value: f64, unit: Unit) -> f64 { match unit { Unit::Ns => value, Unit::Mhz => 1000.0 / value } }
pub fn mhz_of(ns: f64) -> f64 { 1000.0 / ns }

#[derive(Clone, Debug, PartialEq)]
pub enum ClockError {
    /// the clocks found, one description each (`line 3: sys_clk_pin 10.000 ns on clk`)
    Several(Vec<String>),
    Invalid(String),
    NoClock,
}

impl ClockError {
    pub fn id_text(&self) -> (&'static str, String) {
        match self {
            ClockError::Several(v) => ("CLK-001", format!("the constraints file defines {} clocks: {}", v.len(), v.join("; "))),
            ClockError::Invalid(t) => ("CLK-002", t.clone()),
            ClockError::NoClock => ("CLK-003", "no create_clock line and no clock port to add one for".to_string()),
        }
    }
}

impl std::fmt::Display for ClockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { let (id, t) = self.id_text(); write!(f, "{id}: {t}") }
}

impl ClockError {
    /// The Messages-panel message for this error (`t` is the time stamp text).
    pub fn to_msg(&self, t: &str) -> crate::messages::Msg {
        let (id, text) = self.id_text();
        let (key, sev) = CLK_ROWS.iter().find(|r| r.0 == id).map_or(("", Sev::Error), |r| (r.1, r.2));
        crate::messages::Msg { id: id.into(), key: key.into(), sev, tool: "clock".into(), text, t: t.into(), loc: None, col: None, log_ref: None }
    }
}

/// The period (ns) of the project's one clock, for filling the field: `None` when there are none or several, or the period is missing.
pub fn single_period(xdc: &str) -> Option<f64> {
    match parse_clocks(xdc).as_slice() { [d] => d.period_ns.filter(|p| *p > 0.0), _ => None }
}

/// A `create_clock` command of the constraints file.
#[derive(Clone, Debug, PartialEq)]
pub struct ClockDef {
    /// 0-based line of the file
    pub line: usize,
    pub name: Option<String>,
    pub period_ns: Option<f64>,
    pub port: Option<String>,
}

impl ClockDef {
    pub fn describe(&self) -> String {
        format!("line {}: {} {} on {}", self.line + 1, self.name.as_deref().unwrap_or("(unnamed)"), self.period_ns.map_or("no period".into(), |p| format!("{} ns", fmt_num(p))), self.port.as_deref().unwrap_or("?"))
    }
}

/// `5.0`, `10.0`, `3.125`: up to three decimals, trailing zeros dropped, at least one decimal left.
pub fn fmt_num(x: f64) -> String {
    let s = format!("{:.3}", x);
    let t = s.trim_end_matches('0');
    if t.ends_with('.') { format!("{t}0") } else { t.to_string() }
}

/// The command part of a line: nothing for a comment line, and the text before the first `;` (a `; # note` tail is not part of the command).
fn command_of(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if t.starts_with('#') { return None; }
    let c = match t.find(';') { Some(i) => &t[..i], None => t };
    let rest = c.strip_prefix("create_clock")?;
    if rest.is_empty() || rest.starts_with(char::is_whitespace) { Some(c) } else { None }
}

/// The text after `flag` (a whole word) up to the next whitespace.
fn value_after<'a>(cmd: &'a str, flag: &str) -> Option<&'a str> {
    let mut it = cmd.split_whitespace();
    while let Some(w) = it.next() { if w == flag { return it.next(); } }
    None
}

fn port_of(cmd: &str) -> Option<String> {
    let i = cmd.find("get_ports")?;
    let t: String = cmd[i + "get_ports".len()..].chars().take_while(|c| *c != ']').collect();
    t.split(|c: char| c.is_whitespace() || c == '{' || c == '}').find(|s| !s.is_empty()).map(|s| s.to_string())
}

/// The `create_clock` commands of a constraints file (comment lines are skipped), in file order.
pub fn parse_clocks(xdc: &str) -> Vec<ClockDef> {
    xdc.split('\n').enumerate().filter_map(|(i, raw)| {
        let cmd = command_of(raw.trim_end_matches('\r'))?;
        Some(ClockDef { line: i, name: value_after(cmd, "-name").map(|s| s.to_string()), period_ns: value_after(cmd, "-period").and_then(|s| s.parse::<f64>().ok()), port: port_of(cmd) })
    }).collect()
}

/// Checks a period in ns: a finite number from `MIN_NS` to `MAX_NS`.
pub fn validate_ns(ns: f64) -> Result<f64, ClockError> {
    if ns.is_finite() && (MIN_NS..=MAX_NS).contains(&ns) { Ok(ns) } else {
        Err(ClockError::Invalid(format!("{} is not usable: use a period from {} to {} ns (a frequency from {} to {} MHz)", if ns.is_finite() { fmt_num(ns) } else { "that value".into() }, MIN_NS, MAX_NS, 1000.0 / MAX_NS, 1000.0 / MIN_NS)))
    }
}

/// Parses what was typed in the field (`10`, `10.5`, with a comma as decimal separator accepted) and converts it to a period in ns.
pub fn parse_input(text: &str, unit: Unit) -> Result<f64, ClockError> {
    let v: f64 = text.trim().replace(',', ".").parse().map_err(|_| ClockError::Invalid(format!("`{}` is not a number", text.trim())))?;
    if unit == Unit::Mhz && v <= 0.0 { return validate_ns(f64::NAN); }
    validate_ns(to_ns(v, unit))
}

/// Rewrites the period of one `create_clock` line; a `-waveform {a b}` is scaled by the same factor (the duty cycle and the phase stay), and
/// a line without `-period` gets one after the command name. Everything else on the line (flags, the port, a `; # note` tail) is kept.
fn rewrite_line(line: &str, new_ns: f64) -> Result<String, ClockError> {
    let (body, cr) = match line.strip_suffix('\r') { Some(b) => (b, "\r"), None => (line, "") };
    if body.trim_end().ends_with('\\') && !body.contains("-period") {
        return Err(ClockError::Invalid("the create_clock line continues on the next line (a backslash at its end): edit it by hand".into()));
    }
    let mut out = body.to_string();
    let old = value_after(command_of(body).unwrap_or(body), "-period").and_then(|s| s.parse::<f64>().ok());
    // period
    match out.find("-period") {
        Some(i) => {
            let after = &out[i + 7..];
            let ws = after.len() - after.trim_start().len();
            let num_end = after[ws..].find(|c: char| c.is_whitespace() || c == ';' || c == ']').unwrap_or(after.len() - ws);
            let (a, b) = (i + 7 + ws, i + 7 + ws + num_end);
            out.replace_range(a..b, &fmt_num(new_ns));
        }
        None => {
            let i = out.find("create_clock").map(|i| i + "create_clock".len()).unwrap_or(0);
            out.insert_str(i, &format!(" -period {}", fmt_num(new_ns)));
        }
    }
    // waveform
    if let (Some(i), Some(old)) = (out.find("-waveform"), old) {
        if let Some(o) = out[i..].find('{') {
            if let Some(c) = out[i + o..].find('}') {
                let (a, b) = (i + o + 1, i + o + c);
                let nums: Vec<f64> = out[a..b].split_whitespace().filter_map(|s| s.parse::<f64>().ok()).collect();
                if nums.len() == 2 && old > 0.0 {
                    let k = new_ns / old;
                    let w = |v: f64| if v == 0.0 { "0".to_string() } else { fmt_num(v) };
                    out.replace_range(a..b, &format!("{} {}", w(nums[0] * k), w(nums[1] * k)));
                }
            }
        }
    }
    Ok(format!("{out}{cr}"))
}

/// The constraints text with the period of its one `create_clock` set to `new_ns`. With no clock in the file and a port given, a line
/// `create_clock -period P -name sys_clk -waveform {0 P/2} [get_ports <port>]` is appended; with several clocks nothing is changed
/// (`Several`, with one description each); the end-of-line style of the file (LF or CRLF) is kept.
pub fn set_period(xdc: &str, new_ns: f64, add_port: Option<&str>) -> Result<String, ClockError> {
    let ns = validate_ns(new_ns)?;
    let defs = parse_clocks(xdc);
    match defs.len() {
        0 => {
            let Some(port) = add_port.filter(|p| !p.is_empty()) else { return Err(ClockError::NoClock) };
            let eol = if xdc.contains("\r\n") { "\r\n" } else { "\n" };
            let mut s = xdc.to_string();
            if !s.is_empty() && !s.ends_with('\n') { s.push_str(eol); }
            s.push_str(&format!("create_clock -period {} -name sys_clk -waveform {{0 {}}} [get_ports {}]{eol}", fmt_num(ns), fmt_num(ns / 2.0), port));
            Ok(s)
        }
        1 => {
            // the value it already has: nothing to rewrite (`10.000` is not turned into `10.0`)
            if defs[0].period_ns.map_or(false, |p| (p - ns).abs() < 1e-9) { return Ok(xdc.to_string()); }
            let mut lines: Vec<String> = xdc.split('\n').map(|s| s.to_string()).collect();
            let i = defs[0].line;
            lines[i] = rewrite_line(&lines[i], ns)?;
            Ok(lines.join("\n"))
        }
        _ => Err(ClockError::Several(defs.iter().map(|d| d.describe()).collect())),
    }
}

/// N-07: the constraints text with the period of the `create_clock` at `line` (0-based, as `ClockDef::line`) set to `new_ns`, for a file with
/// several clocks (the Timing Constraints tab edits each clock on its own line). The rest of the file is kept as it is.
pub fn set_period_at(xdc: &str, line: usize, new_ns: f64) -> Result<String, ClockError> {
    let ns = validate_ns(new_ns)?;
    let defs = parse_clocks(xdc);
    let Some(d) = defs.iter().find(|d| d.line == line) else { return Err(ClockError::NoClock) };
    if d.period_ns.map_or(false, |p| (p - ns).abs() < 1e-9) { return Ok(xdc.to_string()); }
    let mut lines: Vec<String> = xdc.split('\n').map(|s| s.to_string()).collect();
    lines[line] = rewrite_line(&lines[line], ns)?;
    Ok(lines.join("\n"))
}

/// N-07: a `create_clock` line for `port` appended to the constraints text (the Timing Constraints tab's "Add clock"); refused when the port
/// already has a clock.
pub fn add_clock(xdc: &str, port: &str, ns: f64) -> Result<String, ClockError> {
    let ns = validate_ns(ns)?;
    if parse_clocks(xdc).iter().any(|d| d.port.as_deref() == Some(port)) { return Err(ClockError::Invalid(format!("{port} already has a create_clock line"))); }
    let eol = if xdc.contains("\r\n") { "\r\n" } else { "\n" };
    let mut s = xdc.to_string();
    if !s.is_empty() && !s.ends_with('\n') { s.push_str(eol); }
    s.push_str(&format!("create_clock -period {} [get_ports {}]{eol}", fmt_num(ns), port));
    Ok(s)
}

/// The clock port of a project's top module by the usual names (`clk`, `clock`, `clk100mhz`, ...), for a file that has no `create_clock` yet.
pub fn guess_clock_port(p: &Project) -> Option<String> {
    crate::board::PinTable::ports_of(p).into_iter().find(|b| b.index.is_none() && crate::board::CLOCK_ALIASES.contains(&b.name.to_lowercase().as_str())).map(|b| b.name)
}

/// What the field shows under the value: the target nextpnr will use for the file as it is now.
pub fn target_line(xdc: &str) -> String {
    let defs = parse_clocks(xdc);
    match defs.as_slice() {
        [] => "no create_clock line: nextpnr uses its default target (the --freq of the flow)".to_string(),
        [d] => match d.period_ns.filter(|p| *p > 0.0) {
            Some(p) => format!("nextpnr target: {:.2} MHz (period {} ns; the XDC create_clock wins over --freq)", mhz_of(p), fmt_num(p)),
            None => "the create_clock line has no -period".to_string(),
        },
        v => format!("{} clocks in the file: {}", v.len(), v.iter().map(|d| d.describe()).collect::<Vec<_>>().join("; ")),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_clock_of_several_and_adding_a_clock() {
        let x = "create_clock -period 10.000 [get_ports clk]\r\nset_property PACKAGE_PIN E3 [get_ports clk]\r\ncreate_clock -period 8.000 -waveform {0 4} [get_ports clk2]\r\n";
        assert!(matches!(set_period(x, 5.0, None), Err(ClockError::Several(_))));
        let y = set_period_at(x, 2, 16.0).unwrap();
        assert_eq!(y, "create_clock -period 10.000 [get_ports clk]\r\nset_property PACKAGE_PIN E3 [get_ports clk]\r\ncreate_clock -period 16.0 -waveform {0 8.0} [get_ports clk2]\r\n");
        assert!(set_period_at(x, 1, 5.0).is_err(), "not a clock line");
        let z = add_clock(x, "clk3", 20.0).unwrap();
        assert!(z.ends_with("create_clock -period 20.0 [get_ports clk3]\r\n"));
        assert!(add_clock(x, "clk2", 20.0).is_err());
    }

    use super::*;

    #[test]
    fn simple_line_keeps_everything_else() {
        let x = "# clock\nset_property PACKAGE_PIN E3 [get_ports clk]\ncreate_clock -period 10.000 [get_ports clk]\nset_property IOSTANDARD LVCMOS33 [get_ports clk]\n";
        let y = set_period(x, 5.0, None).unwrap();
        assert_eq!(y, "# clock\nset_property PACKAGE_PIN E3 [get_ports clk]\ncreate_clock -period 5.0 [get_ports clk]\nset_property IOSTANDARD LVCMOS33 [get_ports clk]\n");
        // other lines are byte for byte the same
        assert_eq!(x.lines().filter(|l| !l.starts_with("create_clock")).collect::<Vec<_>>(), y.lines().filter(|l| !l.starts_with("create_clock")).collect::<Vec<_>>());
    }

    #[test]
    fn digilent_form_with_name_add_waveform_and_a_comment_tail() {
        let x = "set_property -dict { PACKAGE_PIN E3 IOSTANDARD LVCMOS33 } [get_ports { CLK100MHZ }]; #IO_L12P_T1_MRCC_35 Sch=clk100mhz\ncreate_clock -add -name sys_clk_pin -period 10.00 -waveform {0 5} [get_ports { CLK100MHZ }];  #the clock\n";
        let c = parse_clocks(x);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].name.as_deref(), c[0].period_ns, c[0].port.as_deref(), c[0].line), (Some("sys_clk_pin"), Some(10.0), Some("CLK100MHZ"), 1));
        let y = set_period(x, 20.0, None).unwrap();
        assert_eq!(y.lines().nth(1).unwrap(), "create_clock -add -name sys_clk_pin -period 20.0 -waveform {0 10.0} [get_ports { CLK100MHZ }];  #the clock");
        assert_eq!(y.lines().next(), x.lines().next());
        // 200 MHz
        assert!(set_period(x, to_ns(200.0, Unit::Mhz), None).unwrap().contains("-period 5.0 -waveform {0 2.5}"));
    }

    #[test]
    fn a_duty_cycle_other_than_half_is_kept() {
        let x = "create_clock -name c -period 10 -waveform {0 3} [get_ports clk]\n";
        assert_eq!(set_period(x, 20.0, None).unwrap(), "create_clock -name c -period 20.0 -waveform {0 6.0} [get_ports clk]\n");
        let y = "create_clock -name c -period 10 -waveform {1 6} [get_ports clk]\n";
        assert!(set_period(y, 5.0, None).unwrap().contains("-waveform {0.5 3.0}"));
    }

    #[test]
    fn commented_clock_lines_do_not_count() {
        let x = "#create_clock -period 99 [get_ports old]\n   # create_clock -period 98 [get_ports older]\ncreate_clock -period 10 [get_ports clk]\n";
        assert_eq!(parse_clocks(x).len(), 1);
        let y = set_period(x, 8.0, None).unwrap();
        assert!(y.starts_with("#create_clock -period 99 [get_ports old]\n") && y.contains("\ncreate_clock -period 8.0 [get_ports clk]\n"));
        // a word that only starts with the command name is not a clock
        assert!(parse_clocks("create_clock_group -asynchronous -group a\n").is_empty());
    }

    #[test]
    fn several_clocks_are_listed_and_nothing_is_changed() {
        let x = "create_clock -name a -period 10 [get_ports clk]\ncreate_clock -name b -period 20 [get_ports {clk2}]\n";
        match set_period(x, 5.0, None) {
            Err(ClockError::Several(v)) => { assert_eq!(v.len(), 2); assert!(v[0].contains("line 1") && v[0].contains("a 10.0 ns on clk") && v[1].contains("line 2") && v[1].contains("on clk2"), "{v:?}"); }
            other => panic!("{other:?}"),
        }
        assert_eq!(ClockError::Several(vec!["x".into(), "y".into()]).id_text().0, "CLK-001");
    }

    #[test]
    fn a_line_is_added_when_there_is_none_and_a_port_is_known() {
        let x = "set_property PACKAGE_PIN E3 [get_ports clk]";
        let y = set_period(x, 10.0, Some("clk")).unwrap();
        assert_eq!(y, "set_property PACKAGE_PIN E3 [get_ports clk]\ncreate_clock -period 10.0 -name sys_clk -waveform {0 5.0} [get_ports clk]\n");
        assert_eq!(set_period(x, 10.0, None), Err(ClockError::NoClock));
        assert_eq!(set_period("", 10.0, Some("")), Err(ClockError::NoClock));
        assert_eq!(ClockError::NoClock.id_text().0, "CLK-003");
    }

    #[test]
    fn crlf_files_stay_crlf() {
        let x = "set_property PACKAGE_PIN E3 [get_ports clk]\r\ncreate_clock -period 10.000 [get_ports clk]\r\n";
        let y = set_period(x, 4.0, None).unwrap();
        assert_eq!(y, "set_property PACKAGE_PIN E3 [get_ports clk]\r\ncreate_clock -period 4.0 [get_ports clk]\r\n");
        let z = set_period("set_property A B [get_ports clk]\r\n", 4.0, Some("clk")).unwrap();
        assert!(z.ends_with("[get_ports clk]\r\n") && !z.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn a_clock_line_without_period_gets_one_and_a_continued_line_is_refused() {
        let x = "create_clock -name x [get_ports clk]\n";
        assert_eq!(set_period(x, 10.0, None).unwrap(), "create_clock -period 10.0 -name x [get_ports clk]\n");
        let c = "create_clock -name x \\\n   -period 10 [get_ports clk]\n";
        assert!(matches!(set_period(c, 5.0, None), Err(ClockError::Invalid(_))));
    }

    #[test]
    fn values_are_checked_and_units_converted() {
        for bad in [0.0, -3.0, f64::NAN, f64::INFINITY, 0.5, 20_000.0] { assert!(matches!(set_period("create_clock -period 10 [get_ports c]\n", bad, None), Err(ClockError::Invalid(_))), "{bad}"); }
        assert_eq!(parse_input("200", Unit::Mhz).unwrap(), 5.0);
        assert_eq!(parse_input(" 10,5 ", Unit::Ns).unwrap(), 10.5);
        assert!(parse_input("abc", Unit::Ns).is_err() && parse_input("0", Unit::Mhz).is_err() && parse_input("-5", Unit::Mhz).is_err() && parse_input("5000", Unit::Mhz).is_err());
        assert_eq!(ClockError::Invalid("x".into()).id_text().0, "CLK-002");
        assert_eq!((mhz_of(10.0), to_ns(100.0, Unit::Mhz)), (100.0, 10.0));
    }

    #[test]
    fn number_format_and_target_line() {
        assert_eq!((fmt_num(5.0).as_str(), fmt_num(10.0).as_str(), fmt_num(3.125).as_str(), fmt_num(0.5).as_str(), fmt_num(2.5000001).as_str()), ("5.0", "10.0", "3.125", "0.5", "2.5"));
        assert!(target_line("create_clock -period 5 [get_ports clk]").contains("200.00 MHz"));
        assert!(target_line("").contains("no create_clock"));
        assert!(target_line("create_clock -period 5 [get_ports a]\ncreate_clock -period 6 [get_ports b]").contains("2 clocks"));
    }
}

//! Reads the live testbench that `core/src/boardsim.rs` generates, and the ports of the design. Port of `readTestbench`, `portsOf` and `comb` of
//! `web/js/fast/board.js` and of `readMonitor` of `vga.js`. It is strict: a line it does not know (another part's model, a forced signal) is a
//! reason to leave the run to Icarus.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use crate::accept::{js, re};
use crate::vga::Mode;

const TB: &str = "similera_board_tb";

/// The live testbench. The lists keep the order of the text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Testbench {
    /// The VGA monitor, when the testbench has one.
    pub monitor: Option<MonitorText>,
    /// The design's module and its parameters as written (`.W(14)`, empty without any).
    pub top: String, pub params: String,
    /// The board clock's input, its half period and the time between two looks at the control line.
    pub clk: String, pub half_ns: f64, pub poll_ns: f64,
    /// The control line's file and the VCD file.
    pub ctl: String, pub vcd: String,
    /// The bits the control line sets, in its order: port and bit.
    pub fields: Vec<(String, usize)>,
    /// The inputs with their levels at the start, bit 0 first; at least as many bits as the port has.
    pub init: Vec<(String, Vec<bool>)>,
    /// The recorded ports, without `similera_live_t`.
    pub dump: Vec<String>,
    pub width: Vec<(String, u32)>,
    /// The outputs (wires of the testbench).
    pub wires: Vec<String>,
}
impl Testbench {
    /// The width of a port, 1 when it is not declared.
    pub fn width_of(&self, port: &str) -> u32 { self.width.iter().find(|q| q.0 == port).map_or(1, |q| q.1) }
}

fn set<T>(list: &mut Vec<(String, T)>, name: &str, v: T) { match list.iter_mut().find(|q| q.0 == name) { Some(q) => q.1 = v, None => list.push((name.to_string(), v)) } }

/// The loop's fixed lines (`live_block` of boardsim.rs).
fn is_fixed(l: &str) -> bool {
    matches!(l, "`timescale 1ns/1ps" | "module similera_board_tb;" | "reg similera_live_t = 1'b0;" | "integer similera_fd, similera_n, similera_seq, similera_seq2, similera_last = -1;"
        | "initial forever begin" | "similera_live_t = ~similera_live_t;" | "if (similera_fd != 0) begin" | "$fclose(similera_fd);" | "similera_last = similera_seq;" | "end" | "$dumpflush;" | "initial begin" | "endmodule")
        || re!(r"^integer similera_v\d+;$").is_match(l) || re!(r#"^similera_n = \$fscanf\(similera_fd, "[%d ]+", [\w, ]+\);$"#).is_match(l)
        || re!(r"^if \(similera_n == \d+ && similera_seq == similera_seq2 && similera_seq != similera_last\) begin$").is_match(l)
}

/// Reads the generated live testbench; every line must be known. Err: the reason to leave the run to Icarus.
pub fn read_testbench(text: &str) -> Result<Testbench, String> {
    let monitor = read_monitor(text); let rest = monitor.as_ref().map(|m| m.rest.clone()); let text = rest.as_deref().unwrap_or(text);
    let mut p = Testbench { monitor, ..Testbench::default() };
    let bits = |high: Option<regex::Match>| high.map_or(Ok(1), |m| m.as_str().parse::<u32>().ok().and_then(|n| n.checked_add(1)).ok_or("a port of the testbench is too wide"));
    for raw in js::lines(text) {
        let l = js::trim(&re!(r"\s*\/\/.*$").replace(raw, "")).to_string(); let l = l.as_str(); if l.is_empty() { continue; }
        if let Some(m) = re!(r"^reg\s+(?:\[(\d+):0\]\s+)?(\w+) = (\d+)'b([01]+);$").captures(l).filter(|m| &m[2] != "similera_live_t") {
            let w = bits(m.get(1))?; set(&mut p.width, &m[2], w);
            // the value as a number: without leading zeros, then filled up to the port's width
            let mut v: Vec<bool> = m[4].trim_start_matches('0').bytes().rev().map(|c| c == b'1').collect(); if v.len() < w as usize { v.resize(w.min(1 << 20) as usize, false); }
            set(&mut p.init, &m[2], v); continue;
        }
        if let Some(m) = re!(r"^wire\s+(?:\[(\d+):0\]\s+)?(\w+);$").captures(l) { set(&mut p.width, &m[2], bits(m.get(1))?); if !p.wires.iter().any(|w| *w == m[2]) { p.wires.push(m[2].to_string()); } continue; }
        if p.top.is_empty() { if let Some(m) = re!(r"^(\w+)(?: #\((.*)\))? dut \((.*)\);$").captures(l) { p.top = m[1].to_string(); p.params = m.get(2).map_or("", |q| q.as_str()).to_string(); continue; } }
        if p.clk.is_empty() { if let Some(m) = re!(r"^always #([\d.]+) (\w+) = ~(\w+);$").captures(l).filter(|m| m[2] == m[3]) { p.half_ns = js::num(Some(&m[1])); p.clk = m[2].to_string(); continue; } }
        if p.poll_ns == 0.0 { if let Some(m) = re!(r"^#(\d+);$").captures(l) { p.poll_ns = js::num(Some(&m[1])); continue; } }
        if p.ctl.is_empty() { if let Some(m) = re!(r#"^similera_fd = \$fopen\("([^"]+)", "r"\);$"#).captures(l) { p.ctl = m[1].to_string(); continue; } }
        if let Some(m) = re!(r"^(\w+)(?:\[(\d+)\])? = similera_v(\d+);$").captures(l).filter(|m| js::num(Some(&m[3])) == p.fields.len() as f64) {
            let bit = m.get(2).map_or(Ok(0), |b| b.as_str().parse()).map_err(|_| "a port of the testbench is too wide")?; p.fields.push((m[1].to_string(), bit)); continue;
        }
        if let Some(m) = re!(r#"^\$dumpfile\("([^"]+)"\);$"#).captures(l) { p.vcd = m[1].to_string(); continue; }
        if let Some(m) = re!(r"^\$dumpvars\(0, (.*)\);$").captures(l) {
            let names = m[1].split(", ").map(|x| x.strip_prefix(TB).and_then(|x| x.strip_prefix('.')).map(str::to_string).ok_or_else(|| format!("the testbench records {x}"))).collect::<Result<Vec<_>, _>>()?;
            p.dump = names.into_iter().filter(|x| x != "similera_live_t").collect(); continue;
        }
        if re!(r"\bsimilera_ffd\b").is_match(l) { return Err("a signal is held with Force, which Icarus does".into()); }
        if !is_fixed(l) { return Err("the board parts of this design are simulated by Icarus only".into()); }
    }
    if p.clk.is_empty() { return Err("the design has no board clock".into()); }
    if p.top.is_empty() || p.poll_ns == 0.0 || p.ctl.is_empty() || p.vcd.is_empty() { return Err("the testbench is not a live one".into()); }
    if let Some((n, _)) = p.fields.iter().find(|f| !p.init.iter().any(|q| q.0 == f.0)) { return Err(format!("the input {n} is not a plain input")); }
    Ok(p)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir { Input, Output, Inout }
#[derive(Clone, Debug, PartialEq)]
pub struct Port { pub dir: Dir, pub width: u32, pub name: String }

/// The ports of the design's instance, from Icarus' compiled file.
pub fn ports_of(vvp: &str) -> Result<Vec<Port>, String> {
    let at = vvp.find(".scope module, \"dut\"").ok_or("the design is not found in the compiled file")?; let mut o: Vec<Port> = vec![];
    for l in js::lines(&vvp[at..]).skip(1) {
        if let Some(m) = re!(r#"\.port_info \d+ \/(INPUT|OUTPUT|INOUT) (\d+) "([^"]+)""#).captures(l) {
            let dir = match &m[1] { "INPUT" => Dir::Input, "OUTPUT" => Dir::Output, _ => Dir::Inout };
            o.push(Port { dir, width: m[2].parse().map_err(|_| "a port of the design is too wide")?, name: m[3].to_string() });
        } else if !o.is_empty() || l.contains(".scope") { break; }
    }
    Ok(o)
}

/// `always @*` waits for a first change in Verilog, so its result is x until then; the board has no such wait.
pub fn comb(text: &str) -> String { re!(r"\balways\s*@\s*(\*|\(\s*\*\s*\))").replace_all(text, "always_comb").into_owned() }

/// The VGA monitor of the testbench: the folder of its files, the names of the 12 colour bits (red first, highest bit first; None: not
/// connected) and of the sync lines, the modes it knows, the tolerance of the line rate, and the testbench without the monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct MonitorText { pub dir: String, pub rgb: Vec<Option<String>>, pub hs: String, pub vs: String, pub modes: Vec<Mode>, pub tol: f64, pub rest: String }

/// The monitor of the testbench text, if it has one of the form this program writes.
pub fn read_monitor(text: &str) -> Option<MonitorText> {
    // the line end before an item belongs to the pattern (group 1 is the item itself)
    let i = re!(&format!(r#"{}( *similera_vga #\(\.DIR\("([^"]*)"\)\) \w+ \(\.rgb\(\{{([^}}]*)\}}\), \.hs\((\S+)\), \.vs\((\S+)\)\);\r?\n)"#, js::LINE)).captures(text)?;
    let m = re!(&format!(r"{0}(module similera_vga #[\s\S]*?{0}endmodule\r?\n?)", js::LINE)).captures(text)?;
    let rgb: Vec<Option<String>> = i[3].split(',').map(js::trim).map(|x| (x != "1'b0").then(|| x.to_string())).collect();
    let pick = re!(&format!(r"{}( *pick\((\d+), (\d+), (\d+), (\d+), (\d+), (\d+), (\d+), ([\d.]+)\);)", js::LINE));
    let modes: Vec<Mode> = pick.captures_iter(&m[1]).map(|q| std::array::from_fn(|k| js::num(Some(&q[k + 2])))).collect();
    let tol = re!(r"khz > \(1\.0 - ([\d.]+)\) \* f && khz < \(1\.0 \+ ([\d.]+)\) \* f && \(vframes < 2 \|\| vt == vtt\)").captures(&m[1])?;
    if rgb.len() != 12 || modes.is_empty() || tol[1] != tol[2] { return None; }
    Some(MonitorText { dir: i[2].to_string(), rgb, hs: i[4].to_string(), vs: i[5].to_string(), modes, tol: js::num(Some(&tol[1])), rest: text.replacen(&i[1], "", 1).replacen(&m[1], "", 1) })
}

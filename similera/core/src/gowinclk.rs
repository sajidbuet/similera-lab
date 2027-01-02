// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The clocks of a synthesised Gowin design (the JSON netlist Yosys writes).
//
// The Gowin place and route times every clock against one target, the clock of the board (`--freq`). It derives nothing through a PLL [M, 2026-12-31:
// an rPLL that makes 81 MHz from 27 MHz was judged at 27 MHz], so a design too slow for its PLL clock passed. SIMILERA reads the PLLs from the netlist
// and gives the tool a create_clock line for each clock they make (`--sdc`); a design without a PLL is built exactly as before.
//
// Formulas: CLKOUT = CLKIN * (FBDIV_SEL + 1) / (IDIV_SEL + 1), the same for the shifted CLKOUTP (Apicula 0.34, gowin_pll.py); CLKOUTD = CLKOUT /
// DYN_SDIV_SEL (github.com/juj/gowin_fpga_code_generators, the calculator gowin_pll.py names as its source, read 2026-12-31); CLKOUTD3 = CLKOUT / 3.
// A PLL whose dividers are inputs, or with a bypass or an outside feedback, is not worked out: its clocks keep the target of the board.
use serde_json::{Map, Value};
use std::collections::HashMap;

/// A clock made inside the design.
#[derive(Clone, Debug, PartialEq)]
pub struct Made { pub net: String, pub mhz: f64, /* the cell and its output, for messages */ pub from: String }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clocks {
    pub made: Vec<Made>,
    /// PLLs whose output clocks are not worked out: (cell, why)
    pub unknown: Vec<(String, &'static str)>,
    /// every name of a net -> how it is shown: the port behind an input buffer, or the name used in `made`
    pub shown: HashMap<String, String>,
}

impl Clocks {
    /// The name to show for a clock as nextpnr calls it.
    pub fn name(&self, n: &str) -> String { self.shown.get(n).cloned().unwrap_or_else(|| n.to_string()) }
    /// The constraints for `--sdc`, `None` when there is nothing to say.
    pub fn sdc(&self) -> Option<String> {
        if self.made.is_empty() { return None; }
        Some(self.made.iter().map(|m| format!("create_clock -period {:.4} [get_nets {{{}}}]\n", 1000.0 / m.mhz, m.net)).collect())
    }
}

/// A parameter as a number: Yosys writes integers as 32 binary digits, strings as they are.
fn number(p: &Map<String, Value>, k: &str, default: f64) -> Option<f64> {
    let Some(s) = p.get(k).and_then(|v| v.as_str()).map(str::trim) else { return Some(default) };
    if s.len() == 32 && s.bytes().all(|c| c == b'0' || c == b'1') { return u32::from_str_radix(s, 2).ok().map(f64::from); }
    s.parse().ok()
}
fn is(p: &Map<String, Value>, k: &str, v: &str) -> bool { p.get(k).and_then(|x| x.as_str()).is_some_and(|x| x.trim().eq_ignore_ascii_case(v)) }

/// The one net bit of a port of a cell (`None`: open, a constant or a bus).
fn bit(c: &Value, port: &str) -> Option<u64> { c["connections"][port].as_array().filter(|a| a.len() == 1)?[0].as_u64() }

/// Reads the netlist. `board_mhz`: the clock on the input pins.
pub fn read(netlist: &str, board_mhz: f64) -> Option<Clocks> {
    let j: Value = serde_json::from_str(netlist).ok()?;
    let m = j["modules"].as_object()?.values().find(|m| m["attributes"].get("top").is_some())?;
    let cells = m["cells"].as_object()?;
    let mut names: HashMap<u64, Vec<&str>> = HashMap::new();
    for (n, v) in m["netnames"].as_object()? { if let Some([b]) = v["bits"].as_array().map(|a| a.as_slice()) { if let Some(b) = b.as_u64() { names.entry(b).or_default().push(n); } } }
    let ports: HashMap<u64, &str> = m["ports"].as_object()?.iter().filter_map(|(n, v)| match v["bits"].as_array()?.as_slice() { [b] => Some((b.as_u64()?, n.as_str())), _ => None }).collect();
    // the name a reader knows best: without generated parts, highest in the hierarchy, then the shortest
    let best = |b: u64| names.get(&b).and_then(|v| v.iter().min_by_key(|n| (n.contains('$'), n.matches('.').count(), n.len(), **n)).map(|n| n.to_string()));
    let mut out = Clocks::default();
    let mut show = |b: u64, as_: &str| for n in names.get(&b).into_iter().flatten() { out.shown.insert(n.to_string(), as_.to_string()); };
    // frequency per net bit; the inputs run at the board's clock
    let mut mhz: HashMap<u64, f64> = HashMap::new();
    let ty = |c: &Value| c["type"].as_str().unwrap_or("").to_string();
    for c in cells.values().filter(|c| ty(c) == "IBUF") {
        if let (Some(i), Some(o)) = (bit(c, "I"), bit(c, "O")) { mhz.insert(o, board_mhz); if let Some(p) = ports.get(&i) { show(o, p); } }
    }
    let mut made: Vec<(u64, f64, String)> = vec![];
    let mut unknown: Vec<(String, &'static str)> = vec![];
    // in rounds: a PLL may stand behind a buffer or another PLL
    let mut open: Vec<(&String, &Value)> = cells.iter().filter(|(_, c)| matches!(ty(c).as_str(), "rPLL" | "PLLVR" | "BUFG" | "DQCE" | "CLKDIV")).collect();
    loop {
        let before = open.len();
        open.retain(|(name, c)| {
            let t = ty(c);
            let input = match t.as_str() { "BUFG" => "I", "CLKDIV" => "HCLKIN", _ => "CLKIN" };
            let Some(f) = bit(c, input).and_then(|b| mhz.get(&b).copied()) else { return true };
            let empty = Map::new();
            let p = c["parameters"].as_object().unwrap_or(&empty);
            let outs: Vec<(&str, f64)> = match t.as_str() {
                "BUFG" => vec![("O", f)],
                "DQCE" => vec![("CLKOUT", f)],
                "CLKDIV" => match p.get("DIV_MODE").and_then(|x| x.as_str()).unwrap_or("2").trim().parse::<f64>() { Ok(d) if d > 0.0 => vec![("CLKOUT", f / d)], _ => vec![] },
                _ => {
                    let why = if ["DYN_IDIV_SEL", "DYN_FBDIV_SEL"].iter().any(|k| is(p, k, "true")) { Some("its dividers are inputs") }
                        else if ["CLKOUT_BYPASS", "CLKOUTP_BYPASS", "CLKOUTD_BYPASS"].iter().any(|k| is(p, k, "true")) { Some("it has a bypass") }
                        else if is(p, "CLKFB_SEL", "external") { Some("its feedback comes from outside") } else { None };
                    let n = (number(p, "FBDIV_SEL", 0.0), number(p, "IDIV_SEL", 0.0), number(p, "DYN_SDIV_SEL", 2.0));
                    match (why, n) {
                        (None, (Some(fb), Some(id), Some(sd))) if sd > 0.0 => { let o = f * (fb + 1.0) / (id + 1.0); vec![("CLKOUT", o), ("CLKOUTP", o), ("CLKOUTD", o / sd), ("CLKOUTD3", o / 3.0)] }
                        _ => { unknown.push((name.to_string(), why.unwrap_or("its dividers cannot be read"))); vec![] }
                    }
                }
            };
            for (port, f) in outs { if let Some(b) = bit(c, port) { mhz.insert(b, f); if (f - board_mhz).abs() > 1e-6 { made.push((b, f, format!("{name}.{port}"))); } } }
            false
        });
        if open.len() == before { break; }
    }
    // only nets that something uses: an output left open has no net for the tool
    let used: std::collections::HashSet<u64> = cells.values().flat_map(|c| {
        c["connections"].as_object().into_iter().flatten().filter(|(p, _)| c["port_directions"][p.as_str()] == "input").flat_map(|(_, b)| b.as_array().into_iter().flatten().filter_map(|b| b.as_u64())).collect::<Vec<_>>()
    }).collect();
    for (b, f, from) in made { if !used.contains(&b) { continue; } if let Some(net) = best(b) { show(b, &net); out.made.push(Made { net, mhz: f, from }); } }
    out.made.sort_by(|a, b| a.net.cmp(&b.net));
    out.unknown = unknown;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn netlist(params: &str, extra: &str) -> String {
        format!(r#"{{"modules":{{"BUFG":{{}},"t":{{"attributes":{{"top":"1"}},"ports":{{"clk":{{"direction":"input","bits":[2]}}}},"cells":{{
            "b":{{"type":"IBUF","parameters":{{}},"port_directions":{{"I":"input","O":"output"}},"connections":{{"I":[2],"O":[3]}}}},
            "u.pll":{{"type":"rPLL","parameters":{{{params}}},"port_directions":{{"CLKIN":"input","CLKOUT":"output","CLKOUTD":"output","CLKOUTD3":"output"}},"connections":{{"CLKIN":[3],"CLKOUT":[4],"CLKOUTD":[5],"CLKOUTD3":[6]}}}},
            {extra}
            "f":{{"type":"DFF","parameters":{{}},"port_directions":{{"CLK":"input","D":"input"}},"connections":{{"CLK":[4],"D":[5]}}}}}},
            "netnames":{{"clk":{{"bits":[2]}},"clk_IBUF_I_O":{{"bits":[3]}},"u.i":{{"bits":[3]}},"u.fast":{{"bits":[4]}},"fast":{{"bits":[4]}},"slow":{{"bits":[5]}},"open":{{"bits":[6]}},"g":{{"bits":[7]}}}}}}}}}}"#)
    }
    const THREE: &str = r#""FBDIV_SEL":"00000000000000000000000000000010","IDIV_SEL":"00000000000000000000000000000000","DYN_SDIV_SEL":"00000000000000000000000000000100""#;

    #[test]
    fn pll_clocks_get_their_frequency_and_a_line_each() {
        let c = read(&netlist(THREE, ""), 27.0).unwrap();
        assert_eq!(c.made, vec![Made { net: "fast".into(), mhz: 81.0, from: "u.pll.CLKOUT".into() }, Made { net: "slow".into(), mhz: 20.25, from: "u.pll.CLKOUTD".into() }], "CLKOUTD3 drives nothing");
        assert_eq!(c.sdc().unwrap(), "create_clock -period 12.3457 [get_nets {fast}]\ncreate_clock -period 49.3827 [get_nets {slow}]\n");
        assert_eq!((c.name("clk_IBUF_I_O"), c.name("u.i"), c.name("u.fast"), c.name("other")), ("clk".into(), "clk".into(), "fast".into(), "other".into()));
    }

    #[test]
    fn a_buffer_behind_the_pll_keeps_the_frequency() {
        let g = r#""g":{"type":"BUFG","parameters":{},"port_directions":{"I":"input","O":"output"},"connections":{"I":[4],"O":[7]}},"h":{"type":"DFF","parameters":{},"port_directions":{"CLK":"input"},"connections":{"CLK":[7]}},"#;
        assert_eq!(read(&netlist(THREE, g), 27.0).unwrap().made.iter().find(|m| m.net == "g").map(|m| m.mhz), Some(81.0));
    }

    #[test]
    fn nothing_is_guessed() {
        let c = read(&netlist(r#""DYN_FBDIV_SEL":"true""#, ""), 27.0).unwrap();
        assert!(c.made.is_empty() && c.sdc().is_none());
        assert_eq!(c.unknown, vec![("u.pll".to_string(), "its dividers are inputs")]);
        let same = read(&netlist("", ""), 27.0).unwrap();
        assert!(!same.made.iter().any(|m| m.net == "fast"), "1:1 is the board's clock: the target is right already");
        assert!(read("{}", 27.0).is_none());
    }
}

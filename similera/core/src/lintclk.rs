// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// G-10 (report 64, S7): clock and input rules of the lint step, read from the flattened netlist that the lint script writes after `check`
// (`hierarchy -top; flatten; opt_clean; opt_dff; opt_clean; write_json`, probe designs in core/tests/fixtures/lint-clk). `opt_dff` folds enables
// and synchronous resets into the flip-flops, so a synchroniser with a reset is still two flip-flops in a row.
//   LNT-008 clock-unconstrained  a clock input of the top module without `create_clock` in the constraint file (none without a constraint file)
//   LNT-009 clock-from-logic     flip-flops clocked by a net that a flip-flop (a divided clock) or a gate (a gated clock) makes
//   LNT-010 input-unsynchronised a top input that reaches clocked logic without two flip-flops in a row first
//   LNT-011 clock-crossing       (N-07) a signal from a flip-flop of one clock into logic of an UNRELATED clock (another root input; clocks an
//                                MMCM/PLL makes from the same input are related and timed) without a two-flip-flop synchroniser
//   LNT-012 wide-register        (report 74) a register (one flip-flop cell after opt_dff) wider than WIDE_BITS: a simulator such as Verilator
//                                works on 64 bits at a time and handles all its words each time the register is read or written, so Board
//                                Simulation slows down; an array of narrower words (a memory) is handled one word at a time
// Reset pins (synchronous and asynchronous) are not followed: a reset button is not reported.
use crate::messages::{Msg, Sev};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};

fn lnt(id: &str, key: &str, sev: Sev, text: String, loc: Option<(String, usize)>) -> Msg {
    Msg { id: id.into(), key: key.into(), sev, tool: "lint".into(), text, t: crate::timeutil::now().hms(), loc, col: None, log_ref: None }
}

/// `file.sv:12.5-12.40` (or several joined by `|`, or a full path) -> (file name, 12)
pub fn src_loc(src: &str) -> Option<(String, usize)> {
    let first = src.split('|').next()?.trim();
    let (file, pos) = first.rsplit_once(':')?;
    let line: usize = pos.split(['.', '-']).next()?.parse().ok()?;
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file).to_string();
    if name.is_empty() || line == 0 { return None; }
    Some((name, line))
}

/// Ports named by `create_clock ... [get_ports X]` / `[get_ports {X}]` in an XDC text.
pub fn constrained_clocks(xdc: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for l in xdc.lines() {
        let l = l.split('#').next().unwrap_or("");
        if !l.trim_start().starts_with("create_clock") { continue; }
        let mut rest = l;
        while let Some(p) = rest.find("get_ports") {
            let r = rest[p + 9..].trim_start();
            let r = r.trim_start_matches('{').trim_start();
            // the port name without a bit index (`clk`, `{clk}`, `clk_p[0]`)
            let base: String = r.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if !base.is_empty() { out.insert(base); }
            rest = &rest[p + 9..];
        }
    }
    out
}

fn is_ff(t: &str) -> bool {
    ["$dff", "$adff", "$sdff", "$aldff", "$dffsr", "$_DFF", "$_SDFF", "$_DFFE"].iter().any(|p| t.starts_with(p))
}

/// Pins of a flip-flop that are resets (not followed by LNT-010).
fn is_reset_pin(p: &str) -> bool { matches!(p, "ARST" | "SRST" | "SET" | "CLR" | "ALOAD" | "AD" | "R" | "S") }

/// A synchronous memory port (a clocked read or write).
fn is_sync_mem(t: &str, params: &Value) -> bool {
    (t.starts_with("$memwr") || t.starts_with("$memrd")) && params.get("CLK_ENABLE").and_then(|v| v.as_str()).map_or(false, |s| s.contains('1'))
}

struct Cell { ty: String, conns: Vec<(String, Vec<Option<u64>>, bool)>, src: String, sync_mem: bool }

fn bits(v: &Value) -> Vec<Option<u64>> { v.as_array().map(|a| a.iter().map(|b| b.as_u64()).collect()).unwrap_or_default() }

/// LNT-012: registers wider than this (bits) are reported.
pub const WIDE_BITS: usize = 64;

/// The findings of the netlist `json` (Yosys `write_json`) of module `top`. `xdc` is (file name, text) of the project's constraint file.
pub fn analyse(json: &str, top: &str, xdc: Option<(&str, &str)>) -> Vec<Msg> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return vec![] };
    let Some(mods) = v.get("modules").and_then(|m| m.as_object()) else { return vec![] };
    let Some(m) = mods.get(top).or_else(|| mods.values().find(|m| m.pointer("/attributes/top").and_then(|t| t.as_str()).map_or(false, |s| s.contains('1')))) else { return vec![] };
    // top input ports: bit -> (port, src)
    let mut in_bit: HashMap<u64, String> = HashMap::new();
    let mut port_order: Vec<String> = vec![];
    if let Some(ps) = m.get("ports").and_then(|p| p.as_object()) {
        for (name, p) in ps {
            if p.get("direction").and_then(|d| d.as_str()) != Some("input") { continue; }
            port_order.push(name.clone());
            for b in bits(p.get("bits").unwrap_or(&Value::Null)).into_iter().flatten() { in_bit.insert(b, name.clone()); }
        }
    }
    // net names: bit -> visible name and its src
    let mut net_name: HashMap<u64, (String, String)> = HashMap::new();
    if let Some(ns) = m.get("netnames").and_then(|n| n.as_object()) {
        for (name, n) in ns {
            let hidden = n.get("hide_name").and_then(|h| h.as_u64()).unwrap_or(0) == 1 || name.starts_with('$');
            if hidden { continue; }
            let src = n.pointer("/attributes/src").and_then(|s| s.as_str()).unwrap_or("").to_string();
            let bs = bits(n.get("bits").unwrap_or(&Value::Null));
            let w = bs.len();
            for (i, b) in bs.into_iter().enumerate() {
                if let Some(b) = b {
                    let shown = if w > 1 { format!("{name}[{i}]") } else { name.clone() };
                    let better = net_name.get(&b).map_or(true, |(old, _)| shown.len() < old.len());
                    if better { net_name.insert(b, (shown, src.clone())); }
                }
            }
        }
    }
    let mut cells: Vec<Cell> = vec![];
    if let Some(cs) = m.get("cells").and_then(|c| c.as_object()) {
        for (_, c) in cs {
            let ty = c.get("type").and_then(|t| t.as_str()).unwrap_or("").to_string();
            let dirs = c.get("port_directions").and_then(|d| d.as_object());
            let mut conns = vec![];
            if let Some(cn) = c.get("connections").and_then(|x| x.as_object()) {
                for (p, b) in cn {
                    let out = dirs.and_then(|d| d.get(p)).and_then(|d| d.as_str()) == Some("output");
                    conns.push((p.clone(), bits(b), out));
                }
            }
            let src = c.pointer("/attributes/src").and_then(|s| s.as_str()).unwrap_or("").to_string();
            let sync_mem = is_sync_mem(&ty, c.get("parameters").unwrap_or(&Value::Null));
            cells.push(Cell { ty, conns, src, sync_mem });
        }
    }
    let mut driver: HashMap<u64, usize> = HashMap::new();
    let mut sinks: HashMap<u64, Vec<(usize, String, usize)>> = HashMap::new();
    for (ci, c) in cells.iter().enumerate() {
        for (p, bs, out) in &c.conns {
            for (k, b) in bs.iter().enumerate() {
                let Some(b) = b else { continue };
                if *out { driver.insert(*b, ci); } else { sinks.entry(*b).or_default().push((ci, p.clone(), k)); }
            }
        }
    }
    let clocked = |c: &Cell| is_ff(&c.ty) || c.sync_mem;
    let mut out = vec![];

    // ---- clocks
    let mut clock_ports: Vec<String> = vec![];
    let mut clock_bits: HashSet<u64> = HashSet::new();
    let mut derived: Vec<(u64, usize, Vec<usize>)> = vec![]; // (clock bit, driver cell, clocked cells)
    for (ci, c) in cells.iter().enumerate() {
        if !clocked(c) { continue; }
        let Some((_, bs, _)) = c.conns.iter().find(|x| x.0 == "CLK") else { continue };
        let Some(Some(b)) = bs.first() else { continue };
        clock_bits.insert(*b);
        if let Some(p) = in_bit.get(b) { if !clock_ports.contains(p) { clock_ports.push(p.clone()); } continue; }
        if let Some(&d) = driver.get(b) {
            match derived.iter_mut().find(|x| x.0 == *b) { Some(x) => x.2.push(ci), None => derived.push((*b, d, vec![ci])) }
        }
    }
    let constrained = xdc.map(|(_, t)| constrained_clocks(t)).unwrap_or_default();
    let port_src = |p: &str| m.pointer(&format!("/netnames/{p}/attributes/src")).and_then(|s| s.as_str()).and_then(src_loc);
    // only with a constraint file: a project without one is a simulation-only project and cannot be built for the board anyway
    for p in port_order.iter().filter(|p| clock_ports.contains(p) && xdc.is_some()) {
        if constrained.contains(p) { continue; }
        let where_ = format!("{} has no create_clock for it", xdc.map(|x| x.0).unwrap_or(""));
        out.push(lnt("LNT-008", "clock-unconstrained", Sev::Important,
            format!("clock input {p} has no clock constraint ({where_}): the build cannot check that the design is fast enough for this clock. Add a line such as: create_clock -period 10.000 [get_ports {p}]"),
            port_src(p)));
    }
    for (b, d, users) in &derived {
        let dc = &cells[*d];
        let name = net_name.get(b).map(|x| x.0.clone()).unwrap_or_else(|| "an internal net".into());
        let (kind, made) = if is_ff(&dc.ty) { ("a divided clock", "a flip-flop") } else { ("a gated clock", "a logic gate") };
        let user_loc = src_loc(&cells[users[0]].src);
        let used = user_loc.as_ref().map(|(f, l)| format!(" (used at {f} line {l})")).unwrap_or_default();
        out.push(lnt("LNT-009", "clock-from-logic", Sev::Important,
            format!("{} flip-flop(s) are clocked by {name}, {kind}: it is made by {made}, not by a clock input{used}. Its edges arrive late and are not timed, so the design can work in simulation and fail on the board. Clock everything with the board clock and use {name} as an enable instead (if (tick) ...)", users.len()),
            src_loc(&dc.src).or(user_loc)));
    }

    // ---- N-07, LNT-011: signals that pass from one clock to an UNRELATED clock without a synchroniser
    out.extend(crossings(&cells, &in_bit, &net_name, &sinks, &driver));

    // ---- inputs: two flip-flops in a row before any logic
    let mut reported: HashSet<String> = HashSet::new();
    for p in &port_order {
        if clock_ports.contains(p) || reported.contains(p) { continue; }
        let my_bits: Vec<u64> = in_bit.iter().filter(|(_, n)| *n == p).map(|(b, _)| *b).filter(|b| !clock_bits.contains(b)).collect();
        let mut hit: Option<(usize, &'static str)> = None;
        'bits: for b0 in my_bits {
            let mut seen: HashSet<u64> = HashSet::new();
            let mut q: VecDeque<(u64, bool)> = VecDeque::from([(b0, true)]); // (bit, still the input itself)
            while let Some((b, direct)) = q.pop_front() {
                if !seen.insert(b) || seen.len() > 20000 { continue; }
                for (ci, pin, k) in sinks.get(&b).cloned().unwrap_or_default() {
                    let c = &cells[ci];
                    if clocked(c) {
                        if pin == "CLK" || is_reset_pin(&pin) { continue; }
                        if direct && pin == "D" && is_ff(&c.ty) {
                            // first stage: its output bit must go only into the D pins of other flip-flops
                            let q_bit = c.conns.iter().find(|x| x.0 == "Q").and_then(|x| x.1.get(k).copied().flatten());
                            let ok = q_bit.map_or(true, |qb| sinks.get(&qb).map_or(true, |v| v.iter().all(|(c2, p2, _)| (is_ff(&cells[*c2].ty) && p2 == "D") || is_reset_pin(p2))));
                            if !ok { hit = Some((ci, "one")); break 'bits; }
                            continue;
                        }
                        hit = Some((ci, if direct { "direct" } else { "logic" }));
                        break 'bits;
                    }
                    // an inverter alone (a button that reads 0 while pressed) makes no glitches: the signal is still the input itself
                    if direct && matches!(c.ty.as_str(), "$not" | "$_NOT_") {
                        if let Some(nb) = c.conns.iter().find(|x| x.2).and_then(|x| x.1.get(k).copied().flatten()) { q.push_back((nb, true)); }
                        continue;
                    }
                    for (_, bs, o) in c.conns.iter().filter(|x| x.2) { if *o { for nb in bs.iter().flatten() { q.push_back((*nb, false)); } } }
                }
            }
        }
        if let Some((ci, how)) = hit {
            reported.insert(p.clone());
            let loc = src_loc(&cells[ci].src);
            let at = loc.as_ref().map(|(f, l)| format!(" at {f} line {l}")).unwrap_or_default();
            let what = match how {
                "one" => format!("input {p} passes through only one flip-flop before it is used{at}"),
                "direct" => format!("input {p} is used directly in clocked logic{at}"),
                _ => format!("input {p} reaches clocked logic through gates{at}"),
            };
            out.push(lnt("LNT-010", "input-unsynchronised", Sev::Warning,
                format!("{what}, without a synchroniser. A button or switch changes at any time, so a flip-flop can catch it half-way (metastability) and parts of the design can see different values. Pass it through two flip-flops in a row first (sync1 <= {p}; sync2 <= sync1;) and use sync2"),
                loc));
        }
    }
    // ---- LNT-012: wide registers (the name of the register from its output bits)
    let mut wide: Vec<(String, usize, Option<(String, usize)>)> = vec![];
    for c in cells.iter().filter(|c| is_ff(&c.ty)) {
        let Some((_, q, _)) = c.conns.iter().find(|x| x.0 == "Q") else { continue };
        if q.len() <= WIDE_BITS { continue; }
        let name = q.iter().flatten().find_map(|b| net_name.get(b)).map(|(n, _)| n.split('[').next().unwrap_or(n).to_string()).unwrap_or_else(|| "(unnamed)".into());
        if wide.iter().any(|w| w.0 == name) { continue; }
        wide.push((name, q.len(), src_loc(&c.src)));
    }
    for (name, w, loc) in wide {
        let words = w.div_ceil(64);
        out.push(lnt("LNT-012", "wide-register", Sev::Info,
            format!("register {name} is {w} bits wide. Board Simulation (Verilator) handles it as {words} words of 64 bits each time it is read or written, which slows the simulation; the board does not mind. If the design uses a part of it at a time, an array of narrower words (reg [39:0] m [0:15]) is faster to simulate"),
            loc));
    }
    out
}

/// The output pins of a clock primitive and its clock input pin: a buffer passes `I` to `O`; an MMCM or PLL makes `CLKOUT0..6` and `CLKFBOUT`
/// from `CLKIN1`. The lint netlist reads the primitives as unknown cells (no port directions), so they are known by name here.
fn clock_prim(ty: &str) -> Option<(&'static [&'static str], &'static str)> {
    let t = ty.trim_start_matches('\\');
    if t.starts_with("MMCME2") || t.starts_with("PLLE2") { return Some((&["CLKOUT0", "CLKOUT1", "CLKOUT2", "CLKOUT3", "CLKOUT4", "CLKOUT5", "CLKOUT6", "CLKFBOUT", "CLKOUT0B", "CLKOUT1B", "CLKOUT2B", "CLKOUT3B"], "CLKIN1")); }
    // Gowin: the PLL and the clock divider and gate
    match t {
        "rPLL" | "PLLVR" => return Some((&["CLKOUT", "CLKOUTP", "CLKOUTD", "CLKOUTD3"], "CLKIN")),
        "CLKDIV" | "CLKDIV2" => return Some((&["CLKOUT"], "HCLKIN")),
        "DQCE" => return Some((&["CLKOUT"], "CLKIN")),
        _ => {}
    }
    if matches!(t, "BUFG" | "BUFGCE" | "BUFH" | "BUFR" | "BUFIO" | "IBUF" | "IBUFG" | "BUFGCTRL" | "BUFGMUX") { return Some((&["O"], if t == "BUFGCTRL" || t == "BUFGMUX" { "I0" } else { "I" })); }
    None
}

/// The clock a clock net comes from: through clock buffers and MMCM/PLLs back to a top input (`clk`), else the net itself. Two clock nets with
/// the same root are related (the MMCM keeps their phase, the timer checks the paths between them); different roots are unrelated.
fn clock_root(b: u64, cells: &[Cell], in_bit: &HashMap<u64, String>, net_name: &HashMap<u64, (String, String)>) -> String {
    let mut cur = b;
    for _ in 0..8 {
        if let Some(p) = in_bit.get(&cur) { return p.clone(); }
        let next = cells.iter().find_map(|c| {
            let (outs, inp) = clock_prim(&c.ty)?;
            let drives = c.conns.iter().any(|(p, bs, _)| outs.contains(&p.as_str()) && bs.iter().flatten().any(|x| *x == cur));
            if !drives { return None; }
            c.conns.iter().find(|(p, _, _)| p == inp).and_then(|(_, bs, _)| bs.first().copied().flatten())
        });
        match next { Some(n) => cur = n, None => break }
    }
    net_name.get(&cur).map(|x| x.0.clone()).unwrap_or_else(|| format!("net {cur}"))
}

/// LNT-011. For every flip-flop, the flip-flops its D input comes from (through gates, not through other flip-flops); a source clocked by an
/// unrelated clock is a crossing. It is safe only as the first stage of a synchroniser: the source's Q straight into this D (no gate between),
/// and this flip-flop's Q going only into flip-flops of its own clock. One finding per destination signal and pair of clocks.
fn crossings(cells: &[Cell], in_bit: &HashMap<u64, String>, net_name: &HashMap<u64, (String, String)>, sinks: &HashMap<u64, Vec<(usize, String, usize)>>, driver: &HashMap<u64, usize>) -> Vec<Msg> {
    let clk_of = |c: &Cell| -> Option<u64> { if !is_ff(&c.ty) { return None; } c.conns.iter().find(|x| x.0 == "CLK").and_then(|x| x.1.first().copied().flatten()) };
    let mut roots: HashMap<u64, String> = HashMap::new();
    let mut root = |b: u64| -> String { roots.entry(b).or_insert_with(|| clock_root(b, cells, in_bit, net_name)).clone() };
    let mut seen_pairs: HashSet<(String, String, String)> = HashSet::new();
    let mut out = vec![];
    for (di, d) in cells.iter().enumerate() {
        let Some(dclk) = clk_of(d) else { continue };
        let Some((_, dbits, _)) = d.conns.iter().find(|x| x.0 == "D") else { continue };
        let droot = root(dclk);
        for (k, db) in dbits.iter().enumerate() {
            let Some(db) = db else { continue };
            // backwards through gates to flip-flops: (source cell, reached directly)
            let mut srcs: Vec<(usize, bool)> = vec![];
            let mut seen: HashSet<u64> = HashSet::new();
            let mut q: VecDeque<(u64, bool)> = VecDeque::from([(*db, true)]);
            while let Some((b, direct)) = q.pop_front() {
                if !seen.insert(b) || seen.len() > 4000 { continue; }
                let Some(&ci) = driver.get(&b) else { continue };
                let c = &cells[ci];
                if is_ff(&c.ty) { srcs.push((ci, direct)); continue; }
                if c.sync_mem || clock_prim(&c.ty).is_some() { continue; }
                for (_, bs, o) in &c.conns { if !*o { for nb in bs.iter().flatten() { q.push_back((*nb, false)); } } }
            }
            for (si, direct) in srcs {
                let Some(sclk) = clk_of(&cells[si]) else { continue };
                if sclk == dclk { continue; }
                let sroot = root(sclk);
                if sroot == droot { continue; } // related clocks: timed by the place-and-route tool
                // first stage of a synchroniser: straight in, and this stage's Q feeds only flip-flops of the same clock
                let q_bit = d.conns.iter().find(|x| x.0 == "Q").and_then(|x| x.1.get(k).copied().flatten());
                let only_ffs_same_clock = q_bit.map_or(false, |qb| sinks.get(&qb).map_or(false, |v| !v.is_empty() && v.iter().all(|(c2, p2, _)| p2 == "D" && clk_of(&cells[*c2]) == Some(dclk))));
                if direct && only_ffs_same_clock { continue; }
                let dname = q_bit.and_then(|qb| net_name.get(&qb)).map(|x| x.0.split('[').next().unwrap_or(&x.0).to_string()).unwrap_or_else(|| "a register".into());
                if !seen_pairs.insert((dname.clone(), sroot.clone(), droot.clone())) { continue; }
                let sname = cells[si].conns.iter().find(|x| x.0 == "Q").and_then(|x| x.1.first().copied().flatten()).and_then(|b| net_name.get(&b)).map(|x| x.0.split('[').next().unwrap_or(&x.0).to_string()).unwrap_or_else(|| "a register".into());
                let how = if direct { "into one flip-flop whose output is used by logic" } else { "through logic" };
                out.push(lnt("LNT-011", "clock-crossing", Sev::Warning,
                    format!("{dname} (clock {droot}) takes {sname} from the unrelated clock {sroot} {how}, without a synchroniser. The two clocks have no fixed phase, so {dname} can catch a value while it changes (metastability), and the bits of a bus can arrive in different cycles. For one bit, use two flip-flops in a row clocked by {droot}; for data, a handshake or a FIFO"),
                    src_loc(&d.src)));
            }
        }
        let _ = di;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, top: &str, xdc: Option<&str>) -> Vec<Msg> {
        let j = crate::fsx::read_to_string(format!("{}/tests/fixtures/lint-clk/{name}.json", env!("CARGO_MANIFEST_DIR"))).unwrap();
        analyse(&j, top, xdc.map(|x| ("pins.xdc", x)))
    }
    fn ids(v: &[Msg]) -> Vec<(String, Option<(String, usize)>)> { v.iter().map(|m| (m.id.clone(), m.loc.clone())).collect() }
    const CLK_XDC: &str = "create_clock -period 10.000 -name sys [get_ports {clk}]\n";

    #[test]
    fn crossing_to_an_unrelated_clock_without_a_synchroniser() {
        // N-07 fixture twoclk: clk -> clk50 (MMCM, related) through logic, clk -> clk2 (unrelated) through a synchroniser (s1, s2) and through logic (d2)
        let x = "create_clock -period 10.000 [get_ports clk]\ncreate_clock -period 8.000 [get_ports clk2]\n";
        let m = run("twoclk", "twoclk_top", Some(x));
        let c: Vec<&Msg> = m.iter().filter(|m| m.id == "LNT-011").collect();
        assert_eq!(c.len(), 1, "{:?}", m.iter().map(|m| &m.text).collect::<Vec<_>>());
        assert!(c[0].text.starts_with("d2 (clock clk2) takes a from the unrelated clock clk through logic"), "{}", c[0].text);
        assert_eq!(c[0].loc.as_ref().map(|l| l.0.as_str()), Some("twoclk_top.v"));
        assert!(!m.iter().any(|m| m.id == "LNT-009"), "clk50 comes from a BUFG, not from logic");
        assert!(!m.iter().any(|m| m.id == "LNT-008"), "both clocks are constrained");
    }

    #[test]
    fn a_divided_clock_and_a_gated_clock_are_reported_where_they_are_made() {
        let d = run("clk_div", "clk_div", Some(CLK_XDC));
        assert_eq!(ids(&d), vec![("LNT-009".into(), Some(("clk_div.v".into(), 5)))], "{:?}", d.iter().map(|m| &m.text).collect::<Vec<_>>());
        assert!(d[0].text.contains("by slow, a divided clock") && d[0].text.contains("used at clk_div.v line 6"), "{}", d[0].text);
        let g = run("clk_gate", "clk_gate", Some(CLK_XDC));
        assert_eq!(g.len(), 1);
        assert!(g[0].id == "LNT-009" && g[0].text.contains("by gclk, a gated clock") && g[0].loc == Some(("clk_gate.v".into(), 3)), "{:?} {:?}", g[0].text, g[0].loc);
    }

    #[test]
    fn a_clock_input_without_create_clock_is_reported_at_its_port() {
        // (only a port that clocks flip-flops itself counts: in clk_gate no flip-flop is clocked by clk directly)
        let n = run("clk_div", "clk_div", Some("set_property PACKAGE_PIN E3 [get_ports clk]\n"));
        let c: Vec<&Msg> = n.iter().filter(|m| m.id == "LNT-008").collect();
        assert_eq!(c.len(), 1);
        assert!(c[0].text.starts_with("clock input clk has no clock constraint (pins.xdc has no create_clock") && c[0].loc == Some(("clk_div.v".into(), 2)), "{} {:?}", c[0].text, c[0].loc);
        assert!(!run("clk_div", "clk_div", None).iter().any(|m| m.id == "LNT-008"), "no constraint file: a simulation-only project");
        assert!(constrained_clocks("create_clock -period 8 [get_ports clk100]  # x\n#create_clock [get_ports other]\n").into_iter().collect::<Vec<_>>() == vec!["clk100".to_string()]);
    }

    #[test]
    fn inputs_used_directly_or_through_one_flip_flop_are_reported_and_two_flip_flops_are_not() {
        let a = run("in_async", "in_async", Some(CLK_XDC));
        let t: Vec<(&str, &str)> = a.iter().map(|m| (m.id.as_str(), m.text.split(',').next().unwrap_or(""))).collect();
        assert_eq!(t, vec![("LNT-010", "input btnc is used directly in clocked logic at in_async.v line 5"), ("LNT-010", "input sw passes through only one flip-flop before it is used at in_async.v line 6")], "{a:?}");
        // a synchroniser in a sub-module with a synchronous reset; the reset input is not reported
        assert!(run("sync_top", "sync_top", Some(CLK_XDC)).is_empty());
    }

    /// A button that reads 0 while pressed: an inverter before the two flip-flops is no fault; an inverter before one flip-flop still is.
    #[test]
    fn an_inverter_before_the_synchroniser_is_no_fault() {
        let cell = |ty: &str, dirs: &str, conns: &str| format!(r#"{{"type":"{ty}","parameters":{{}},"attributes":{{"src":"t.v:4.3-4.9"}},"port_directions":{{{dirs}}},"connections":{{{conns}}}}}"#);
        let ff = |d: u32, q: u32| cell("$dff", r#""CLK":"input","D":"input","Q":"output""#, &format!(r#""CLK":[2],"D":[{d}],"Q":[{q}]"#));
        let json = |cells: &str| format!(r#"{{"modules":{{"t":{{"attributes":{{"top":"00000000000000000000000000000001"}},"ports":{{"clk":{{"direction":"input","bits":[2]}},"btn":{{"direction":"input","bits":[3]}},"q":{{"direction":"output","bits":[6]}}}},"netnames":{{}},"cells":{{{cells}}}}}}}}}"#);
        let inv = cell("$not", r#""A":"input","Y":"output""#, r#""A":[3],"Y":[4]"#);
        let n = |j: &str| analyse(j, "t", None).into_iter().filter(|m| m.id == "LNT-010").count();
        assert_eq!(n(&json(&format!(r#""i":{inv},"a":{},"b":{},"c":{}"#, ff(4, 5), ff(5, 6), ff(6, 7)))), 0);
        let and = cell("$and", r#""A":"input","B":"input","Y":"output""#, r#""A":[5],"B":[6],"Y":[8]"#);
        assert_eq!(n(&json(&format!(r#""i":{inv},"a":{},"g":{and},"b":{}"#, ff(4, 5), ff(8, 6)))), 1);
    }

    /// LNT-012: a 640-bit register is reported once, with its name and place; a 64-bit one and a memory are not.
    #[test]
    fn a_register_wider_than_64_bits_is_reported() {
        let bits = |a: u64, n: u64| (a..a + n).map(|b| b.to_string()).collect::<Vec<_>>().join(",");
        let j = format!(r#"{{"modules":{{"t":{{"attributes":{{"top":"00000000000000000000000000000001"}},"ports":{{"clk":{{"direction":"input","bits":[2]}}}},
            "netnames":{{"clk":{{"hide_name":0,"bits":[2],"attributes":{{}}}},"alive":{{"hide_name":0,"bits":[{}],"attributes":{{"src":"t.v:4.3-4.20"}}}},"q":{{"hide_name":0,"bits":[{}],"attributes":{{}}}}}},
            "cells":{{"$a":{{"type":"$dff","parameters":{{}},"attributes":{{"src":"t.v:9.3-9.30"}},"port_directions":{{"CLK":"input","D":"input","Q":"output"}},"connections":{{"CLK":[2],"D":[{}],"Q":[{}]}}}},
                      "$b":{{"type":"$dff","parameters":{{}},"attributes":{{"src":"t.v:10.3-10.30"}},"port_directions":{{"CLK":"input","D":"input","Q":"output"}},"connections":{{"CLK":[2],"D":[{}],"Q":[{}]}}}}}}}}}}}}"#,
            bits(10, 640), bits(700, 64), bits(1000, 640), bits(10, 640), bits(2000, 64), bits(700, 64));
        let m: Vec<Msg> = analyse(&j, "t", None).into_iter().filter(|m| m.id == "LNT-012").collect();
        assert_eq!(m.len(), 1, "{:?}", m.iter().map(|m| &m.text).collect::<Vec<_>>());
        assert!(m[0].text.starts_with("register alive is 640 bits wide") && m[0].text.contains("10 words") && m[0].loc == Some(("t.v".into(), 9)), "{} {:?}", m[0].text, m[0].loc);
        assert_eq!(m[0].sev, Sev::Info);
    }

    #[test]
    fn src_attributes_give_file_and_line() {
        assert_eq!(src_loc("C:/p/x/mini_ctrl.sv:12.5-12.40|other.sv:3.1"), Some(("mini_ctrl.sv".into(), 12)));
        assert_eq!(src_loc("sync_top.sv:4.5"), Some(("sync_top.sv".into(), 4)));
        assert_eq!(src_loc(""), None);
    }
}

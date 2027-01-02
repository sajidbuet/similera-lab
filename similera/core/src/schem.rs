// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-6p Schematic prototype (spec 43, rows GS-6p and GS-6v, DEC-8): a read-only block diagram of the RTL design, drawn from the JSON that Yosys
// writes after `proc` and `opt_clean` (the design as written, not the mapped netlist). Three parts, none of them needs a window:
//   1. `parse_netlist`: the Yosys JSON -> `Netlist` (modules, ports, cells with their `src` attribute, visible net names);
//   2. `build`: a `Netlist` module -> `Graph` of boxes and bus edges. `read_slang` FLATTENS the design (probe P2), so a cell only knows its source
//      statement (`file:line.col-line.col`): the boxes group cells of one source line (DEC-8); a coarse level groups them by source file (one
//      box per module file) and a file can be expanded to its lines. `read_verilog` keeps the hierarchy: instances are boxes, `descend` opens one;
//   3. `layout`: our own layered left-to-right layout (Graphviz is not in the bundle): cycle breaking, longest-path layers, dummy nodes for long
//      edges, barycenter ordering, a pool-adjacent-violators y placement, and orthogonal edge routes. `to_svg` writes the result as SVG.
// A net that reaches more than `global_fanout` boxes (clock, reset) is not drawn as edges: it becomes a tag in each box that uses it.
// No GUI types: `similera_core::schem` is used by the GUI view (`gui/src/ui_schem.rs`) and by `similera-cli schem`.
use crate::bundle::Tools;
use crate::exec::{self, Exec, LineSink};
use crate::flow::Cfg;
use crate::pack;
use crate::project::{Kind, Project};
use crate::runlog::{self, Run};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration; use web_time::Instant;

// ------------------------------------------------------------------------------------------------------------------ the netlist

/// A bit of a net: `>= 0` is a net id of the Yosys JSON; the constants are below zero.
pub type Bit = i64;
pub const C0: Bit = -1;
pub const C1: Bit = -2;
pub const CX: Bit = -3;
pub const CZ: Bit = -4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir { In, Out, InOut }

#[derive(Clone, Debug)]
pub struct Port { pub name: String, pub dir: Dir, pub bits: Vec<Bit> }

#[derive(Clone, Debug)]
pub struct Conn { pub port: String, pub dir: Dir, pub bits: Vec<Bit> }

/// The first source range of a cell: file as the project names it, first and last line. `outer_line..=outer_end` is the widest range of the same
/// file in the cell's `src` list that contains the first one: Yosys lists the innermost range first and the enclosing process (an `always` block,
/// a `case`) after it, so this is the construct that the cell belongs to (GS-6v clustering). Without an enclosing range it is the first range.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Src { pub file: String, pub line: u32, pub end_line: u32, pub outer_line: u32, pub outer_end: u32 }

#[derive(Clone, Debug)]
pub struct Cell { pub name: String, pub ty: String, pub src: Option<Src>, pub conns: Vec<Conn>, /** the cell's parameters as Yosys writes them (bit strings for numbers) */ pub params: BTreeMap<String, String> }

#[derive(Clone, Debug, Default)]
pub struct Module {
    pub name: String,
    pub top: bool,
    pub ports: Vec<Port>,
    pub cells: Vec<Cell>,
    /// visible (not `hide_name`) net names: name -> bits (LSB first)
    pub netnames: BTreeMap<String, Vec<Bit>>,
}

#[derive(Clone, Debug, Default)]
pub struct Netlist { pub modules: Vec<Module> }

impl Netlist {
    pub fn module(&self, name: &str) -> Option<&Module> { self.modules.iter().find(|m| m.name == name) }
    /// The top module: the one with the `top` attribute, else the one named `hint`, else the only module.
    pub fn top(&self, hint: &str) -> Option<&Module> {
        self.modules.iter().find(|m| m.top).or_else(|| self.module(hint)).or_else(|| if self.modules.len() == 1 { self.modules.first() } else { None })
    }
}

fn bits_of(v: &Value) -> Vec<Bit> {
    v.as_array().map(|a| a.iter().map(|b| match b {
        Value::Number(n) => n.as_i64().unwrap_or(CX),
        Value::String(s) => match s.as_str() { "0" => C0, "1" => C1, "z" => CZ, _ => CX },
        _ => CX,
    }).collect()).unwrap_or_default()
}

fn dir_of(s: &str) -> Dir { match s { "input" => Dir::In, "output" => Dir::Out, _ => Dir::InOut } }

fn truthy(v: &Value) -> bool {
    match v { Value::Number(n) => n.as_i64().unwrap_or(0) != 0, Value::String(s) => s.contains('1'), Value::Bool(b) => *b, _ => false }
}

/// `file:line.col-line.col` (the first of several `|`-separated ranges: the innermost); `file:line.col` for a single point. The file part may hold
/// a drive letter (`C:/...`), so the range is split at the LAST colon. `docs` are the project's design names: the file is named like the
/// project names it (longest path suffix), else by its base name.
pub fn parse_src(s: &str, docs: &[String]) -> Option<Src> {
    // one range: (file as written, first line, last line)
    fn one(part: &str) -> Option<(&str, u32, u32)> {
        let (file, range) = part.trim().rsplit_once(':')?;
        let (a, b) = match range.split_once('-') { Some((a, b)) => (a, b), None => (range, range) };
        let line: u32 = a.split('.').next()?.parse().ok()?;
        let end: u32 = b.split('.').next().and_then(|x| x.parse().ok()).unwrap_or(line);
        Some((file, line, end.max(line)))
    }
    let mut parts = s.split('|');
    let (file, line, end_line) = one(parts.next()?)?;
    let mut outer = (line, end_line);
    for p in parts {
        if let Some((f, a, b)) = one(p) {
            if f == file && a <= line && b >= end_line && b - a >= outer.1 - outer.0 { outer = (a, b); }
        }
    }
    Some(Src { file: resolve_name(file, docs), line, end_line, outer_line: outer.0, outer_end: outer.1 })
}

/// The project's name of a source file (see `parse_src`).
pub fn resolve_name(file: &str, docs: &[String]) -> String {
    let f = file.replace('\\', "/");
    let base = f.rsplit('/').next().unwrap_or(&f).to_string();
    let mut best: Option<&String> = None;
    for d in docs {
        let dn = d.replace('\\', "/");
        let hit = f == dn || f.ends_with(&format!("/{dn}"));
        if hit && best.map_or(true, |b| dn.len() > b.len()) { best = Some(d); }
    }
    if let Some(b) = best { return b.clone(); }
    if let Some(d) = docs.iter().find(|d| d.replace('\\', "/").rsplit('/').next() == Some(base.as_str())) { return d.clone(); }
    base
}

/// Reads the JSON of Yosys `write_json`. `docs` are the project's design file names (they decide how `src` files are named).
pub fn parse_netlist(text: &str, docs: &[String]) -> Result<Netlist, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the Yosys JSON cannot be read: {e}"))?;
    let mods = v.get("modules").and_then(|m| m.as_object()).ok_or("the Yosys JSON has no `modules`")?;
    let mut out = Netlist::default();
    for (name, m) in mods {
        let mut md = Module { name: name.trim_start_matches('\\').to_string(), top: m["attributes"].get("top").map_or(false, truthy), ..Default::default() };
        if let Some(ps) = m.get("ports").and_then(|p| p.as_object()) {
            for (pn, p) in ps { md.ports.push(Port { name: pn.clone(), dir: dir_of(p["direction"].as_str().unwrap_or("")), bits: bits_of(&p["bits"]) }); }
        }
        if let Some(cs) = m.get("cells").and_then(|c| c.as_object()) {
            for (cn, c) in cs {
                let ty = c["type"].as_str().unwrap_or("").trim_start_matches('\\').to_string();
                let src = c["attributes"].get("src").and_then(|s| s.as_str()).and_then(|s| parse_src(s, docs));
                let dirs = c.get("port_directions").and_then(|d| d.as_object());
                let mut conns = vec![];
                if let Some(co) = c.get("connections").and_then(|x| x.as_object()) {
                    for (pn, b) in co {
                        let d = dirs.and_then(|d| d.get(pn)).and_then(|d| d.as_str()).map(dir_of).unwrap_or_else(|| guess_dir(&ty, pn));
                        conns.push(Conn { port: pn.clone(), dir: d, bits: bits_of(b) });
                    }
                }
                let params = c.get("parameters").and_then(|p| p.as_object()).map(|p| p.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect()).unwrap_or_default();
                md.cells.push(Cell { name: cn.clone(), ty, src, conns, params });
            }
        }
        if let Some(ns) = m.get("netnames").and_then(|n| n.as_object()) {
            for (nn, n) in ns {
                if n.get("hide_name").map_or(false, truthy) { continue; }
                md.netnames.insert(nn.trim_start_matches('\\').to_string(), bits_of(&n["bits"]));
            }
        }
        out.modules.push(md);
    }
    if out.modules.is_empty() { return Err("the Yosys JSON holds no module".into()); }
    Ok(out)
}

/// Direction of a port of a cell whose JSON has no `port_directions` (an instance of a user module).
fn guess_dir(_ty: &str, port: &str) -> Dir {
    match port { "Y" | "Q" | "S" | "O" | "q" | "y" | "out" | "result" => Dir::Out, _ => Dir::In }
}

// ------------------------------------------------------------------------------------------------------------------ names of nets

/// Best visible name of every net bit: the name with the fewest dots (the top-level alias of a flattened `u_cpu.acc`), then the shortest.
struct Names { by_bit: HashMap<Bit, (String, usize, usize)> }

impl Names {
    fn new(m: &Module) -> Names {
        let mut v: Vec<(&String, &Vec<Bit>)> = m.netnames.iter().collect();
        v.sort_by_key(|(n, _)| (n.matches('.').count(), n.len(), (*n).clone()));
        let mut by_bit = HashMap::new();
        for (n, bits) in v { for (i, b) in bits.iter().enumerate() { if *b >= 0 { by_bit.entry(*b).or_insert((n.clone(), i, bits.len())); } } }
        Names { by_bit }
    }
    fn of(&self, b: Bit) -> Option<&(String, usize, usize)> { self.by_bit.get(&b) }
    /// Label of a set of bits of one edge: `acc`, `acc[3:0]`, `acc[2]`, or the first name with `+` when the bits come from several nets.
    fn label(&self, bits: &BTreeSet<Bit>) -> String {
        let mut by_name: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
        for b in bits { if let Some((n, i, w)) = self.of(*b) { by_name.entry(n.as_str()).or_default().push((*i, *w)); } }
        let Some((name, idx)) = by_name.iter().max_by_key(|(_, v)| v.len()) else { return String::new() };
        let w = idx[0].1;
        let mut ix: Vec<usize> = idx.iter().map(|x| x.0).collect();
        ix.sort_unstable();
        let one = by_name.len() == 1;
        let s = if ix.len() == w && w > 1 { (*name).to_string() }
            else if w == 1 { (*name).to_string() }
            else if ix.len() == 1 { format!("{name}[{}]", ix[0]) }
            else if ix.windows(2).all(|p| p[1] == p[0] + 1) { format!("{name}[{}:{}]", ix[ix.len() - 1], ix[0]) }
            else { format!("{name}[..]") };
        if one { s } else { format!("{s}+") }
    }
}

// ------------------------------------------------------------------------------------------------------------------ the graph

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind { Group, Gate(String), Mux, Reg, Mem, Instance(String), PortIn, PortOut }

#[derive(Clone, Debug)]
pub struct Node {
    pub id: usize,
    pub kind: NodeKind,
    /// first line: `file:line`, the file of a module box, the instance name, or the port name
    pub label: String,
    /// further lines: what the box holds (`mux x3`, `eq x2`)
    pub sub: Vec<String>,
    pub file: String,
    pub line: u32,
    pub cells: usize,
    pub has_reg: bool,
    /// global nets (clock, reset) that this box uses, drawn as tags instead of edges
    pub tags: Vec<String>,
    /// a module-level box: its file can be expanded to its clusters (the file name)
    pub expandable: Option<String>,
    /// a cluster box that holds several source lines: it can be expanded to those lines (the cluster id `file:first-last`)
    pub expand_cluster: Option<String>,
    /// an instance of a module that is in the netlist (the module name): it can be opened
    pub descend: Option<String>,
    /// last source line of a cluster box (0 for the other boxes)
    pub end: u32,
    /// what the cluster is, read from the source text (`always_ff @(posedge clk)`, `case (opcode)`, `assign y`); empty when the source was not available
    pub construct: String,
    pub x: f32, pub y: f32, pub w: f32, pub h: f32,
}

/// A bus edge. `span`: how many layers the edge crosses; `long`: the edge is long enough to be drawn as two stubs with the net name at both ends
/// (GS-6v net labels), see `LONG_SPAN` and `LONG_LEN`.
#[derive(Clone, Debug)]
pub struct Edge { pub from: usize, pub to: usize, pub name: String, pub bits: usize, pub pts: Vec<(f32, f32)>, pub rev: bool, pub span: usize, pub long: bool }

/// An edge that crosses at least this many layers, or whose route is longer than `LONG_LEN`, is `long`.
pub const LONG_SPAN: usize = 4;
pub const LONG_LEN: f32 = 700.0;

#[derive(Clone, Debug, Default)]
pub struct Stats { pub cells: usize, pub boxes: usize, pub ports: usize, pub edges: usize, pub layers: usize, pub crossings: usize, pub dummies: usize, pub global_nets: usize, pub back_edges: usize, pub layout_ms: f32, pub long_edges: usize }

#[derive(Clone, Debug, Default)]
pub struct Graph { pub module: String, pub nodes: Vec<Node>, pub edges: Vec<Edge>, pub width: f32, pub height: f32, pub stats: Stats, pub detail: Detail }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Detail { /// lines when the design is small, else clusters when there are few enough, else files
    #[default] Auto, /// one box per source file (per instance when the flat design's instances are recovered)
    Modules, /// one box per source construct: an `always` block, a `case`, a run of neighbouring statements (GS-6v clustering)
    Clusters, /// one box per source line
    Lines }

#[derive(Clone, Debug)]
pub struct Opts {
    pub detail: Detail,
    /// files that are shown as clusters (or lines) although the level is `Modules`
    pub expanded: BTreeSet<String>,
    /// clusters (ids `file:first-last`) that are shown as lines
    pub expanded_clusters: BTreeSet<String>,
    /// a net that reaches more than this many boxes becomes a tag
    pub global_fanout: usize,
    /// refuse a graph with more boxes than this (legibility: more cannot be read on one screen)
    pub max_boxes: usize,
    /// `Auto` shows lines up to this many boxes
    pub auto_lines: usize,
    /// `Auto` shows clusters when there are at most this many boxes (and fewer than lines), else files
    pub cluster_cap: usize,
    /// split the cells of a FLAT design (`read_slang` without `--keep-hierarchy`) into recovered instances by the hierarchical net names (`u_cpu.acc`)
    pub split_instances: bool,
    /// ports with a common name prefix (`bus_`, `dbg_`) and the same direction become one node when there are at least this many (0 = never)
    pub group_ports: usize,
    /// the project's source files: cluster boxes are then named by their construct (`always_ff @(posedge clk)`), read from the source text (GS-6v item 4)
    pub sources: Option<Arc<crate::schem_ext::SrcCache>>,
    /// N-03: the netlist is the technology map of Run Synthesis (Xilinx primitives): boxes are primitives (Lines) or recovered instances (Modules:
    /// the first level, Clusters: the full path), not source lines
    pub techmap: bool,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts { detail: Detail::Auto, expanded: BTreeSet::new(), expanded_clusters: BTreeSet::new(), global_fanout: 8, max_boxes: 600, auto_lines: 40, cluster_cap: 60, split_instances: true, group_ports: 4, sources: None, techmap: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cat { Logic, Compare, Arith, Mux, Reg, Mem, Shift, Reduce, Inst, Skip, Other }

/// Short name of a Yosys cell type for the box text, its symbol and its class.
fn kind_of(ty: &str) -> (&'static str, Cat) {
    match ty {
        "$and" | "$logic_and" => ("&", Cat::Logic), "$or" | "$logic_or" => ("|", Cat::Logic), "$xor" => ("^", Cat::Logic), "$xnor" => ("~^", Cat::Logic),
        "$not" | "$logic_not" => ("!", Cat::Logic),
        "$eq" | "$eqx" => ("==", Cat::Compare), "$ne" | "$nex" => ("!=", Cat::Compare), "$lt" => ("<", Cat::Compare), "$le" => ("<=", Cat::Compare),
        "$gt" => (">", Cat::Compare), "$ge" => (">=", Cat::Compare),
        "$add" => ("+", Cat::Arith), "$sub" => ("-", Cat::Arith), "$mul" => ("*", Cat::Arith), "$div" => ("/", Cat::Arith), "$mod" => ("%", Cat::Arith),
        "$neg" => ("-x", Cat::Arith), "$pos" => ("+x", Cat::Arith), "$alu" => ("alu", Cat::Arith),
        "$shl" | "$sshl" => ("<<", Cat::Shift), "$shr" | "$sshr" => (">>", Cat::Shift), "$shift" | "$shiftx" => ("shift", Cat::Shift),
        "$reduce_and" => ("&..", Cat::Reduce), "$reduce_or" | "$reduce_bool" => ("|..", Cat::Reduce), "$reduce_xor" => ("^..", Cat::Reduce), "$reduce_xnor" => ("~^..", Cat::Reduce),
        "$mux" | "$pmux" | "$bmux" | "$demux" => ("mux", Cat::Mux),
        "$meminit" | "$meminit_v2" | "$scopeinfo" => ("", Cat::Skip),
        t if t.starts_with("$memrd") || t.starts_with("$memwr") || t.starts_with("$mem") => ("mem", Cat::Mem),
        t if t.starts_with("$dff") || t.starts_with("$adff") || t.starts_with("$sdff") || t.starts_with("$aldff") || t.starts_with("$dlatch") || t.starts_with("$adlatch") => ("reg", Cat::Reg),
        // a parameterised instance of a user module (`$paramod$<hash>\name`; `$abstract\name` before elaboration) is an instance
        t if t.starts_with("$paramod") || t.starts_with("$abstract") => ("inst", Cat::Inst),
        t if t.starts_with('$') => ("cell", Cat::Other),
        _ => ("inst", Cat::Inst),
    }
}

/// N-03: the class of a mapped primitive (what synth_xilinx or synth_gowin writes), None for any other type.
pub fn prim_of(ty: &str) -> Option<(&'static str, bool)> {
    // (type, symbol class): the bool is true for the primitives that are drawn as a plain box with their type name
    const T: &[&str] = &["LUT1", "LUT2", "LUT3", "LUT4", "LUT5", "LUT6", "INV", "CARRY4", "DSP48E1", "IBUF", "OBUF", "IOBUF", "OBUFT", "IBUFG", "BUFG", "BUFGCTRL", "BUFH", "BUFR", "BUFGCE", "BUFGMUX",
        "MMCME2_ADV", "MMCME2_BASE", "PLLE2_ADV", "PLLE2_BASE", "FDRE", "FDSE", "FDCE", "FDPE", "LDCE", "LDPE", "MUXF7", "MUXF8", "RAM32M", "RAM64M", "RAM32X1D", "RAM64X1D", "RAM128X1D",
        "RAM256X1S", "RAM32X1S", "RAM64X1S", "RAM128X1S", "RAMB18E1", "RAMB36E1", "SRL16E", "SRLC32E", "XADC", "STARTUPE2", "VCC", "GND",
        // Gowin
        "ALU", "DFF", "DFFE", "DFFS", "DFFSE", "DFFR", "DFFRE", "DFFP", "DFFPE", "DFFC", "DFFCE", "DFFN", "DFFNE", "DFFNS", "DFFNSE", "DFFNR", "DFFNRE", "DFFNP", "DFFNPE", "DFFNC", "DFFNCE",
        "DL", "DLN", "DLE", "DLNE", "DLC", "DLCE", "DLNC", "DLNCE", "DLP", "DLPE", "DLNP", "DLNPE", "MUX2_LUT5", "MUX2_LUT6", "MUX2_LUT7", "MUX2_LUT8", "TBUF",
        "RAM16S1", "RAM16S2", "RAM16S4", "RAM16SDP1", "RAM16SDP2", "RAM16SDP4", "SP", "SPX9", "DP", "DPX9", "DPB", "DPX9B", "SDP", "SDPX9", "SDPB", "SDPX9B", "pROM", "pROMX9",
        "MULT9X9", "MULT18X18", "MULT36X36", "MULTALU18X18", "MULTALU36X18", "MULTADDALU18X18", "ALU54D", "rPLL", "PLLVR", "CLKDIV", "CLKDIV2", "DQCE", "DCS", "OSC", "GSR"];
    T.iter().find(|t| **t == ty).map(|t| (*t, true))
}

/// The class of a cell in technology-map mode: primitives by their kind, everything else as before.
fn kind_tm(ty: &str, tm: bool) -> (&'static str, Cat) {
    if tm {
        if let Some((name, _)) = prim_of(ty) {
            let cat = if name.starts_with("FD") || name.starts_with("LD") || name.starts_with("DFF") || crate::report::is_latch(name) { Cat::Reg }
                else if name.starts_with("MUXF") || name.starts_with("MUX2_LUT") { Cat::Mux }
                else if ["RAM", "SRL", "SP", "SDP", "DP", "pROM"].iter().any(|p| name.starts_with(p)) { Cat::Mem }
                else if name == "CARRY4" || name == "DSP48E1" || name.starts_with("ALU") || name.starts_with("MULT") { Cat::Arith }
                else if matches!(name, "VCC" | "GND" | "GSR" | "BANDGAP") { Cat::Skip }
                else { Cat::Logic };
            return (name, cat);
        }
    }
    kind_of(ty)
}

/// N-03: the function of a LUT from its INIT parameter (Yosys writes it as a bit string, most significant bit first; bit i is the output for the
/// input pattern i, I0 the least significant input). Constant, a buffer or inverter of one input, and AND / OR / XOR / XNOR of all inputs (each
/// possibly inverted, for AND and OR) are named; anything else is given as the hexadecimal INIT.
pub fn lut_function(k: usize, init: &str) -> String {
    let n = 1usize << k;
    let bits: Vec<bool> = init.chars().rev().take(n).map(|c| c == '1').chain(std::iter::repeat(false)).take(n).collect();
    let hex = || { let mut v = 0u64; for (i, b) in bits.iter().enumerate() { if *b && i < 64 { v |= 1 << i; } } format!("INIT={}'h{:0w$X}", n, v, w = (n + 3) / 4) };
    if init.chars().any(|c| c != '0' && c != '1') || k == 0 || k > 6 { return format!("INIT={init}"); }
    let ones = bits.iter().filter(|b| **b).count();
    if ones == 0 { return "0".into(); }
    if ones == n { return "1".into(); }
    let input = |i: usize| format!("I{i}");
    // depends on one input only
    for i in 0..k {
        if (0..n).all(|p| bits[p] == (p >> i & 1 == 1)) { return input(i); }
        if (0..n).all(|p| bits[p] == (p >> i & 1 == 0)) { return format!("!{}", input(i)); }
    }
    let lit = |i: usize, neg: bool| if neg { format!("!{}", input(i)) } else { input(i) };
    // AND of all inputs (one true pattern), OR of all (one false pattern)
    if ones == 1 { let p = bits.iter().position(|b| *b).unwrap(); return (0..k).map(|i| lit(i, p >> i & 1 == 0)).collect::<Vec<_>>().join(" & "); }
    if ones == n - 1 { let p = bits.iter().position(|b| !*b).unwrap(); return (0..k).map(|i| lit(i, p >> i & 1 == 1)).collect::<Vec<_>>().join(" | "); }
    let par = |p: usize| (p.count_ones() & 1) == 1;
    if (0..n).all(|p| bits[p] == par(p)) { return (0..k).map(input).collect::<Vec<_>>().join(" ^ "); }
    if (0..n).all(|p| bits[p] == !par(p)) { return format!("!({})", (0..k).map(input).collect::<Vec<_>>().join(" ^ ")); }
    hex()
}

/// The readable name of a module type: `$paramod$<hash>\hazard3_alu` -> `hazard3_alu`.
pub fn short_type(ty: &str) -> String {
    if ty.starts_with("$paramod") || ty.starts_with("$abstract") { ty.rsplit('\\').next().unwrap_or(ty).to_string() }
    // `read_slang --keep-hierarchy` names the module of one instance `<module>$<instance path>` (`mini_cpu$mini_board_top.u_cpu`)
    else if let Some((m, _)) = ty.split_once('$').filter(|(m, _)| !m.is_empty()) { m.trim_start_matches('\\').to_string() }
    else { ty.trim_start_matches('\\').to_string() }
}

fn base(f: &str) -> &str { f.rsplit('/').next().unwrap_or(f) }

/// What decides the box of a cell: the source file, the line (a line box), the first and last line of a cluster, a unique number for the cells that
/// are always their own box, and the recovered instance of a flat design (empty: the module itself).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct GKey { file: String, line: u32, end: u32, uniq: usize, inst: String }

impl GKey {
    fn file_level(&self) -> bool { self.line == 0 && self.uniq == 0 && !self.file.is_empty() }
    fn cluster_level(&self) -> bool { self.end > 0 && self.uniq == 0 }
}

struct Group { key: GKey, cells: Vec<usize>, kinds: BTreeMap<&'static str, usize>, has_reg: bool }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lvl { Files, Clusters, Lines }

/// A source construct is ONE box when neighbouring small ranges are within this many lines of each other and the whole stays below `CLUSTER_MAXSPAN`.
const CLUSTER_GAP: u32 = 2;
const CLUSTER_MAXSPAN: u32 = 12;
/// A range of at most this many lines beyond its first (up to three lines) is "small": a statement, not a block.
const CLUSTER_SMALL: u32 = 2;

/// The cluster (first and last line) of every drawn cell with a source range. The rule (GS-6v, measured in `gs6v/NOTES.md`):
/// (1) a cell belongs to its OUTER range (`Src::outer_*`: the `always` block or `case` that encloses its statement);
/// (2) a range inside a bigger range of the same file joins the bigger one (nesting);
/// (3) neighbouring statements of up to three lines each, at most `CLUSTER_GAP` lines apart, join one cluster up to `CLUSTER_MAXSPAN` lines wide.
fn cluster_ranges(m: &Module, drawn: &[usize]) -> HashMap<usize, (u32, u32)> {
    let mut per_file: BTreeMap<&str, BTreeSet<(u32, u32)>> = BTreeMap::new();
    for &i in drawn { if let Some(s) = &m.cells[i].src { per_file.entry(s.file.as_str()).or_default().insert((s.outer_line, s.outer_end)); } }
    let mut to_cluster: HashMap<(&str, (u32, u32)), (u32, u32)> = HashMap::new();
    for (file, set) in &per_file {
        let mut v: Vec<(u32, u32)> = set.iter().copied().collect();
        v.sort_by_key(|&(a, b)| (a, std::cmp::Reverse(b)));
        let mut roots: Vec<(u32, u32)> = vec![];
        let mut root_of: Vec<usize> = Vec::with_capacity(v.len());
        for &(a, b) in &v {
            if !matches!(roots.last(), Some(&(ra, rb)) if ra <= a && rb >= b) { roots.push((a, b)); }
            root_of.push(roots.len() - 1);
        }
        let mut merged: Vec<(u32, u32)> = vec![];
        let mut small: Vec<bool> = vec![];
        let mut merged_of_root: Vec<usize> = Vec::with_capacity(roots.len());
        for &(a, b) in &roots {
            let is_small = b - a <= CLUSTER_SMALL;
            if let (Some(last), Some(&was_small)) = (merged.last_mut(), small.last()) {
                if is_small && was_small && a <= last.1 + 1 + CLUSTER_GAP && b.max(last.1) - last.0 <= CLUSTER_MAXSPAN {
                    last.1 = last.1.max(b);
                    merged_of_root.push(merged.len() - 1);
                    continue;
                }
            }
            merged.push((a, b));
            small.push(is_small);
            merged_of_root.push(merged.len() - 1);
        }
        for (k, &rg) in v.iter().enumerate() { to_cluster.insert((*file, rg), merged[merged_of_root[root_of[k]]]); }
    }
    let mut out = HashMap::new();
    for &i in drawn {
        if let Some(s) = &m.cells[i].src { if let Some(c) = to_cluster.get(&(s.file.as_str(), (s.outer_line, s.outer_end))) { out.insert(i, *c); } }
    }
    out
}

/// The recovered instance path of every drawn cell of a FLAT module (empty for the module itself), from the hierarchical net names that survive
/// flattening (`u_cpu.acc`, `u_cpu.u_ctrl.state`). Steps: (1) a cell whose output nets are all named in ONE instance gets it; (2) a cell whose nets
/// are named in several scopes (a signal that crosses a boundary has a plain and a dotted name) takes the candidate whose cells came from the same
/// source file; (3) a cell on hidden nets (`$12`) takes the instance of a neighbour through a shared net that has the same source file.
/// Limits: two instances of one module are told apart only through the names of nets, so a cell between two instances on hidden nets only can
/// land in the wrong one; generate blocks (`gen[0].x`) count as instances.
fn recover_instances(m: &Module, drawn: &[usize]) -> HashMap<usize, String> {
    let mut scopes: HashMap<Bit, BTreeSet<&str>> = HashMap::new();
    for (n, bits) in &m.netnames {
        let scope = n.rsplit_once('.').map_or("", |x| x.0);
        for &b in bits { if b >= 0 { scopes.entry(b).or_default().insert(scope); } }
    }
    if !m.netnames.keys().any(|n| n.contains('.')) { return HashMap::new(); }
    let depth = |p: &str| if p.is_empty() { 0 } else { p.matches('.').count() + 1 };
    let mut label: HashMap<usize, String> = HashMap::new();
    let mut file_of_scope: HashMap<String, BTreeMap<String, usize>> = HashMap::new();
    let mut ambiguous: Vec<(usize, BTreeSet<&str>)> = vec![];
    for &i in drawn {
        let c = &m.cells[i];
        // the register of a flattened `always_ff` is named after the signal it drives (`$driver$u_cpu.acc`): the strongest hint there is
        if let Some((p, _)) = c.name.strip_prefix("$driver$").and_then(|r| r.rsplit_once('.')) {
            if let Some(s) = &c.src { *file_of_scope.entry(p.to_string()).or_default().entry(s.file.clone()).or_default() += 1; }
            label.insert(i, p.to_string());
            continue;
        }
        let mut cand: BTreeSet<&str> = BTreeSet::new();
        let mut first = true;
        for cn in c.conns.iter().filter(|x| x.dir == Dir::Out) {
            for &b in &cn.bits {
                let Some(s) = scopes.get(&b) else { continue };
                if first { cand = s.clone(); first = false; } else { cand = cand.intersection(s).copied().collect::<BTreeSet<_>>(); if cand.is_empty() { cand = s.clone(); } }
            }
        }
        if cand.is_empty() { continue; }
        if cand.len() == 1 {
            let p = cand.iter().next().unwrap().to_string();
            if let Some(s) = &c.src { *file_of_scope.entry(p.clone()).or_default().entry(s.file.clone()).or_default() += 1; }
            label.insert(i, p);
        } else { ambiguous.push((i, cand)); }
    }
    for (i, cand) in ambiguous {
        let file = m.cells[i].src.as_ref().map(|s| s.file.as_str());
        let same_file = cand.iter().copied().filter(|p| file.map_or(false, |f| file_of_scope.get(*p).map_or(false, |fs| fs.contains_key(f)))).max_by_key(|p| depth(p));
        let pick = same_file.or_else(|| cand.iter().copied().max_by_key(|p| depth(p))).unwrap_or("");
        label.insert(i, pick.to_string());
    }
    // (3) through shared nets, same source file
    let mut by_bit: HashMap<Bit, Vec<usize>> = HashMap::new();
    for &i in drawn { for cn in &m.cells[i].conns { for &b in &cn.bits { if b >= 0 { by_bit.entry(b).or_default().push(i); } } } }
    for _ in 0..4 {
        let mut changed = false;
        for &i in drawn {
            if label.contains_key(&i) { continue; }
            let file = m.cells[i].src.as_ref().map(|s| s.file.as_str());
            let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
            for cn in &m.cells[i].conns { for &b in &cn.bits {
                if let Some(ns) = by_bit.get(&b) { for &j in ns { if j != i && m.cells[j].src.as_ref().map(|s| s.file.as_str()) == file { if let Some(l) = label.get(&j) { *votes.entry(l.as_str()).or_default() += 1; } } } }
            } }
            if let Some((l, _)) = votes.iter().max_by_key(|(l, n)| (**n, depth(l))) { let l = l.to_string(); label.insert(i, l); changed = true; }
        }
        if !changed { break; }
    }
    label
}

/// Builds the boxes and bus edges of one module. `Err` when the box count exceeds `max_boxes` (the message says how to reduce it).
pub fn build(nl: &Netlist, module: &str, o: &Opts) -> Result<Graph, String> {
    // the full module name, or its readable name (`hazard3_alu` for `$paramod$<hash>\hazard3_alu`)
    let m = nl.module(module).or_else(|| nl.modules.iter().find(|x| short_type(&x.name) == module)).ok_or_else(|| {
        let names: Vec<&str> = nl.modules.iter().map(|m| m.name.as_str()).take(12).collect();
        format!("the netlist has no module `{module}` (modules: {}{})", names.join(", "), if nl.modules.len() > 12 { ", ..." } else { "" })
    })?;
    let names = Names::new(m);
    // 1. the cells that are drawn
    let tm = o.techmap;
    let drawn: Vec<usize> = (0..m.cells.len()).filter(|&i| kind_tm(&m.cells[i].ty, tm).1 != Cat::Skip).collect();
    let clusters = cluster_ranges(m, &drawn);
    // instances are recovered only in a FLAT module: one with instance cells of its own (plain Verilog, or `--keep-hierarchy`) already shows them,
    // and its few dotted net names (generate blocks, functions) are not instances [M: Hazard3's core got four wrong boxes without this rule]
    let flat = !drawn.iter().any(|&i| kind_tm(&m.cells[i].ty, tm).1 == Cat::Inst);
    let inst_of = if o.split_instances && flat { recover_instances(m, &drawn) } else { HashMap::new() };
    // a cell's box at a level; `lvl_of` decides the level of a cell (the base level, refined where the user expanded a file or a cluster)
    let key_at = |i: usize, lvl: Lvl| if tm { tm_key(i, lvl, inst_of.get(&i).map(|s| s.as_str()).unwrap_or("")) } else { group_key(&m.cells[i], i, lvl, clusters.get(&i).copied(), inst_of.get(&i).map(|s| s.as_str()).unwrap_or("")) };
    // box counts per level decide `Auto`
    let count = |lvl_of: &dyn Fn(usize) -> Lvl| -> usize {
        let mut s: HashSet<GKey> = HashSet::new();
        for &i in &drawn { s.insert(key_at(i, lvl_of(i))); }
        s.len()
    };
    let n_lines = count(&|_| Lvl::Lines);
    let n_clusters = count(&|_| Lvl::Clusters);
    let detail = match o.detail {
        Detail::Auto => if n_lines <= o.auto_lines { Detail::Lines } else if n_clusters <= o.cluster_cap && n_clusters < n_lines { Detail::Clusters } else { Detail::Modules },
        d => d,
    };
    let base_lvl = match detail { Detail::Lines => Lvl::Lines, Detail::Clusters => Lvl::Clusters, _ => Lvl::Files };
    let lvl_of = |i: usize| -> Lvl {
        let Some(s) = &m.cells[i].src else { return base_lvl };
        let mut lvl = base_lvl;
        if lvl == Lvl::Files && o.expanded.contains(&s.file) { lvl = Lvl::Clusters; }
        if lvl == Lvl::Clusters {
            if let Some(&(a, b)) = clusters.get(&i) { if o.expanded_clusters.contains(&cluster_id(&s.file, a, b)) { lvl = Lvl::Lines; } }
        }
        lvl
    };
    let nboxes = count(&lvl_of);
    if nboxes > o.max_boxes {
        return Err(format!("{nboxes} boxes are more than the limit of {}: show files (module level) and expand one file at a time, or raise the limit", o.max_boxes));
    }
    // 2. groups
    let mut gi: HashMap<GKey, usize> = HashMap::new();
    let mut groups: Vec<Group> = vec![];
    for &i in &drawn {
        let c = &m.cells[i];
        let k = key_at(i, lvl_of(i));
        let id = *gi.entry(k.clone()).or_insert_with(|| { groups.push(Group { key: k.clone(), cells: vec![], kinds: BTreeMap::new(), has_reg: false }); groups.len() - 1 });
        let g = &mut groups[id];
        g.cells.push(i);
        let (nm, cat) = kind_tm(&c.ty, tm);
        let label = if cat == Cat::Inst { "inst" } else { nm };
        *g.kinds.entry(label).or_default() += 1;
        if cat == Cat::Reg { g.has_reg = true; }
    }
    groups.sort_by(|a, b| a.key.cmp(&b.key));
    let mut cell_group: HashMap<usize, usize> = HashMap::new();
    for (gid, g) in groups.iter().enumerate() { for &c in &g.cells { cell_group.insert(c, gid); } }
    // 3. nodes: boxes first, then the ports
    let mut nodes: Vec<Node> = vec![];
    for g in &groups {
        let first = &m.cells[g.cells[0]];
        let single = g.cells.len() == 1;
        let (nm, cat) = kind_tm(&first.ty, tm);
        let (file, line) = (&g.key.file, g.key.line);
        let module_level = g.key.file_level();
        let cluster_level = g.key.cluster_level();
        let mut kind = NodeKind::Group;
        // a cell without a source attribute (Yosys made it, e.g. a memory read port) is named by its kind
        let mut label = if file.is_empty() { format!("{} (no source line)", if nm.is_empty() { "cell" } else { nm }) }
            else if module_level { base(file).to_string() }
            else if cluster_level && g.key.end > line { format!("{}:{line}-{}", base(file), g.key.end) }
            else { format!("{}:{line}", base(file)) };
        // a box of a recovered instance of a flat design names the instance first
        if !g.key.inst.is_empty() && !file.is_empty() { label = format!("{}: {label}", g.key.inst); }
        // N-03: a group of primitives is named by its instance; a single primitive by its type
        if tm { label = if single && detail == Detail::Lines { nm.to_string() } else if g.key.inst.is_empty() { format!("{} (top level)", short_type(&m.name)) } else { g.key.inst.clone() }; }
        let expand_cluster = if cluster_level {
            let distinct: BTreeSet<u32> = g.cells.iter().filter_map(|&c| m.cells[c].src.as_ref().map(|s| s.line)).collect();
            if distinct.len() > 1 { Some(cluster_id(file, line, g.key.end)) } else { None }
        } else { None };
        let mut descend = None;
        if single && !module_level && !(tm && detail != Detail::Lines) {
            kind = match cat {
                Cat::Mux => NodeKind::Mux, Cat::Reg => NodeKind::Reg, Cat::Mem => NodeKind::Mem,
                Cat::Inst => { label = first.name.trim_start_matches('\\').to_string(); descend = nl.module(&first.ty).map(|x| x.name.clone()); NodeKind::Instance(short_type(&first.ty)) }
                Cat::Other => NodeKind::Gate("?".into()),
                _ => NodeKind::Gate(nm.to_string()),
            };
        }
        let mut sub: Vec<String> = vec![];
        if let NodeKind::Instance(t) = &kind { sub.push(t.clone()); }
        else if tm && matches!(kind, NodeKind::Gate(_) | NodeKind::Mux | NodeKind::Reg | NodeKind::Mem) {
            // a primitive: a LUT's function, then the cell's instance (or its name when synthesis made it)
            if let Some(k) = first.ty.strip_prefix("LUT").and_then(|d| d.parse::<usize>().ok()) {
                if let Some(init) = first.params.get("INIT") { sub.push(lut_function(k, init)); }
            }
            if !g.key.inst.is_empty() { sub.push(g.key.inst.clone()); }
        }
        else if !matches!(kind, NodeKind::Gate(_) | NodeKind::Mux | NodeKind::Reg | NodeKind::Mem) {
            if module_level || cluster_level || tm { sub.push(format!("{} cells", g.cells.len())); }
            let mut line_txt = String::new();
            for (k, n) in &g.kinds {
                let item = if *n > 1 { format!("{k} x{n}") } else { (*k).to_string() };
                if !line_txt.is_empty() && line_txt.len() + item.len() > 24 { sub.push(std::mem::take(&mut line_txt)); }
                if !line_txt.is_empty() { line_txt.push_str(", "); }
                line_txt.push_str(&item);
            }
            if !line_txt.is_empty() { sub.push(line_txt); }
            if sub.len() > 4 { sub.truncate(4); if let Some(l) = sub.last_mut() { l.push_str(" ..."); } }
        }
        // GS-6v item 4: a cluster box is named by the construct its source range starts with (read from the source text); the range becomes the first sub line
        let mut construct = String::new();
        if cluster_level && g.key.end >= line && line > 0 {
            if let Some(lines) = o.sources.as_ref().and_then(|s| s.lines(file)) {
                if let Some(c) = crate::schem_ext::construct_name(&lines, line, g.key.end) {
                    let range = if g.key.end > line { format!("{}:{line}-{}", base(file), g.key.end) } else { format!("{}:{line}", base(file)) };
                    label = if g.key.inst.is_empty() { c.clone() } else { format!("{}: {c}", g.key.inst) };
                    sub.insert(0, range);
                    construct = c;
                }
            }
        }
        let (file, line) = if tm && single { first.src.as_ref().filter(|s| !s.file.contains("share/yosys")).map_or((file.clone(), line), |s| (s.file.clone(), s.line)) } else { (file.clone(), line) };
        let file = &file;
        nodes.push(Node {
            id: nodes.len(), kind, label, sub, file: file.clone(), line, cells: g.cells.len(), has_reg: g.has_reg, tags: vec![],
            expandable: if module_level { Some(file.clone()) } else { None }, expand_cluster, descend,
            end: if cluster_level { g.key.end } else { 0 }, construct,
            x: 0.0, y: 0.0, w: 0.0, h: 0.0,
        });
    }
    let nbox = nodes.len();
    let mut port_node: HashMap<usize, usize> = HashMap::new();
    // ports with a common prefix (`bus_aph_req`, `bus_aph_addr`, ...) and the same direction are one node when there are enough of them
    let mut pgroups: BTreeMap<(String, bool), Vec<usize>> = BTreeMap::new();
    if o.group_ports > 0 {
        for (pi, p) in m.ports.iter().enumerate() {
            if let Some((pre, _)) = p.name.split_once('_') { if !pre.is_empty() { pgroups.entry((pre.to_string(), p.dir == Dir::Out)).or_default().push(pi); } }
        }
        pgroups.retain(|_, v| v.len() >= o.group_ports);
    }
    let mut grouped: HashSet<usize> = HashSet::new();
    for ((pre, is_out), members) in &pgroups {
        let id = nodes.len();
        let total: usize = members.iter().map(|&pi| m.ports[pi].bits.len()).sum();
        let names: Vec<String> = members.iter().map(|&pi| m.ports[pi].name.clone()).collect();
        let shown: Vec<String> = names.iter().take(6).cloned().collect();
        let mut sub = vec![format!("{} ports, {} bits", members.len(), total)];
        sub.push(format!("{}{}", shown.join(", "), if names.len() > shown.len() { ", ..." } else { "" }));
        let kind = if *is_out { NodeKind::PortOut } else { NodeKind::PortIn };
        nodes.push(Node { id, kind, label: format!("{pre}_*"), sub, file: String::new(), line: 0, cells: 0, has_reg: false, tags: vec![], expandable: None, expand_cluster: None, descend: None, end: 0, construct: String::new(), x: 0.0, y: 0.0, w: 0.0, h: 0.0 });
        for &pi in members { port_node.insert(pi, id); grouped.insert(pi); }
    }
    for (pi, p) in m.ports.iter().enumerate() {
        if grouped.contains(&pi) { continue; }
        let w = p.bits.len();
        let label = if w > 1 { format!("{}[{}]", p.name, w) } else { p.name.clone() };
        let kind = if p.dir == Dir::Out { NodeKind::PortOut } else { NodeKind::PortIn };
        let id = nodes.len();
        nodes.push(Node { id, kind, label, sub: vec![], file: String::new(), line: 0, cells: 0, has_reg: false, tags: vec![], expandable: None, expand_cluster: None, descend: None, end: 0, construct: String::new(), x: 0.0, y: 0.0, w: 0.0, h: 0.0 });
        port_node.insert(pi, id);
    }
    // 4. who drives and who reads every net bit
    let mut drivers: HashMap<Bit, Vec<usize>> = HashMap::new();
    let mut sinks: HashMap<Bit, Vec<usize>> = HashMap::new();
    let add = |map: &mut HashMap<Bit, Vec<usize>>, b: Bit, n: usize| { if b >= 0 { let v = map.entry(b).or_default(); if !v.contains(&n) { v.push(n); } } };
    for (pi, p) in m.ports.iter().enumerate() {
        let n = port_node[&pi];
        for &b in &p.bits {
            match p.dir { Dir::In => add(&mut drivers, b, n), Dir::Out => add(&mut sinks, b, n), Dir::InOut => { add(&mut drivers, b, n); add(&mut sinks, b, n); } }
        }
    }
    for &ci in &drawn {
        let g = cell_group[&ci];
        for cn in &m.cells[ci].conns {
            for &b in &cn.bits {
                match cn.dir { Dir::Out => add(&mut drivers, b, g), Dir::In => add(&mut sinks, b, g), Dir::InOut => { add(&mut drivers, b, g); add(&mut sinks, b, g); } }
            }
        }
    }
    // 5. edges between boxes; a net that reaches many boxes is a tag
    let mut acc: BTreeMap<(usize, usize), BTreeSet<Bit>> = BTreeMap::new();
    let mut global: BTreeSet<String> = BTreeSet::new();
    // name -> bit indices, per box; a bus whose bits are all global is one tag `name[hi:lo]`
    let mut tagset: Vec<BTreeMap<String, BTreeSet<usize>>> = vec![BTreeMap::new(); nodes.len()];
    let mut tagw: HashMap<String, usize> = HashMap::new();
    // at module level a box is a whole file: fewer boxes read a net, so the limit is lower
    let fanout = match detail { Detail::Modules => o.global_fanout.min(4), Detail::Clusters => o.global_fanout.min(6), _ => o.global_fanout };
    let mut bits: Vec<Bit> = drivers.keys().copied().collect();
    bits.sort_unstable();
    for b in bits {
        let ds = &drivers[&b];
        let Some(ss) = sinks.get(&b) else { continue };
        let reach: Vec<usize> = ss.iter().copied().filter(|s| !ds.contains(s)).collect();
        if reach.len() > fanout {
            let (nm, idx, w) = names.of(b).map(|x| (x.0.clone(), x.1, x.2)).unwrap_or_else(|| (format!("n{b}"), 0, 1));
            global.insert(nm.clone());
            tagw.insert(nm.clone(), w);
            for s in reach { if s < nbox { tagset[s].entry(nm.clone()).or_default().insert(idx); } }
            continue;
        }
        for &d in ds { for &s in &reach { if d != s { acc.entry((d, s)).or_default().insert(b); } } }
    }
    for (i, t) in tagset.into_iter().enumerate() {
        let mut tags = vec![];
        for (nm, idxs) in t {
            if tagw.get(&nm).copied().unwrap_or(1) <= 1 { tags.push(nm); continue; }
            let v: Vec<usize> = idxs.into_iter().collect();
            let mut k = 0;
            while k < v.len() {
                let mut e = k;
                while e + 1 < v.len() && v[e + 1] == v[e] + 1 { e += 1; }
                tags.push(if e == k { format!("{nm}[{}]", v[k]) } else { format!("{nm}[{}:{}]", v[e], v[k]) });
                k = e + 1;
            }
        }
        nodes[i].tags = tags;
        // a symbol box has no room for tags: it becomes a plain box that names its kind
        if !nodes[i].tags.is_empty() && matches!(nodes[i].kind, NodeKind::Gate(_) | NodeKind::Mux | NodeKind::Reg | NodeKind::Mem) {
            let k = match &nodes[i].kind { NodeKind::Gate(s) => s.clone(), NodeKind::Mux => "mux".into(), NodeKind::Reg => "reg".into(), _ => "mem".into() };
            // N-03: a primitive keeps its lines (its type is the label, a LUT's function is the first line)
            if !tm { nodes[i].sub = vec![k]; }
            nodes[i].kind = NodeKind::Group;
        }
    }
    let mut edges: Vec<Edge> = acc.into_iter().map(|((f, t), bs)| Edge { from: f, to: t, name: names.label(&bs), bits: bs.len(), pts: vec![], rev: false, span: 0, long: false }).collect();
    edges.sort_by_key(|e| (e.from, e.to));
    let stats = Stats { cells: drawn.len(), boxes: nbox, ports: nodes.len() - nbox, edges: edges.len(), global_nets: global.len(), ..Default::default() };
    let mut g = Graph { module: m.name.clone(), nodes, edges, width: 0.0, height: 0.0, stats, detail };
    layout(&mut g);
    Ok(g)
}

/// The id of a cluster: `file:first-last`.
pub fn cluster_id(file: &str, first: u32, last: u32) -> String { format!("{file}:{first}-{last}") }

/// N-03: the box of a primitive in technology-map mode: itself (Lines), its full recovered instance path (Clusters) or the first level of it (Files).
fn tm_key(i: usize, lvl: Lvl, inst: &str) -> GKey {
    match lvl {
        Lvl::Lines => GKey { file: String::new(), line: 0, end: 0, uniq: i + 1, inst: inst.to_string() },
        Lvl::Clusters => GKey { file: String::new(), line: 0, end: 0, uniq: 0, inst: inst.to_string() },
        Lvl::Files => GKey { file: String::new(), line: 0, end: 0, uniq: 0, inst: inst.split('.').next().unwrap_or("").to_string() },
    }
}

fn group_key(c: &Cell, i: usize, lvl: Lvl, cluster: Option<(u32, u32)>, inst: &str) -> GKey {
    // an instance of a user module is always its own box, whatever the level: the hierarchy must stay visible
    if kind_of(&c.ty).1 == Cat::Inst {
        return GKey { file: c.src.as_ref().map_or(String::new(), |s| s.file.clone()), line: c.src.as_ref().map_or(0, |s| s.line), end: 0, uniq: i + 1, inst: String::new() };
    }
    match &c.src {
        Some(s) => match lvl {
            Lvl::Lines => GKey { file: s.file.clone(), line: s.line, end: 0, uniq: 0, inst: inst.to_string() },
            Lvl::Clusters => { let (a, b) = cluster.unwrap_or((s.outer_line, s.outer_end)); GKey { file: s.file.clone(), line: a, end: b, uniq: 0, inst: inst.to_string() } }
            Lvl::Files => GKey { file: s.file.clone(), line: 0, end: 0, uniq: 0, inst: inst.to_string() },
        },
        None => GKey { file: String::new(), line: 0, end: 0, uniq: i + 1, inst: String::new() },
    }
}

// ------------------------------------------------------------------------------------------------------------------ focus (GS-6v item 2)

/// The fan-in and fan-out cone of `seeds` up to `depth` edges: the seeds, everything that feeds them within `depth` edges, and everything they feed
/// within `depth` edges (a node reached only through a path that turns around is not part of the cone). Returns the sub graph, laid out again, and for
/// every node of it the id of the node in `g`. Tags of global nets (clock, reset) stay with their boxes.
pub fn focus(g: &Graph, seeds: &[usize], depth: usize) -> (Graph, Vec<usize>) {
    let n = g.nodes.len();
    let seeds: Vec<usize> = seeds.iter().copied().filter(|&s| s < n).collect();
    let mut fwd: Vec<Vec<usize>> = vec![vec![]; n];
    let mut bwd: Vec<Vec<usize>> = vec![vec![]; n];
    for (ei, e) in g.edges.iter().enumerate() { fwd[e.from].push(ei); bwd[e.to].push(ei); }
    let mut keep: BTreeSet<usize> = seeds.iter().copied().collect();
    let mut keep_edges: BTreeSet<usize> = BTreeSet::new();
    for forward in [true, false] {
        let mut frontier = seeds.clone();
        let mut seen: HashSet<usize> = seeds.iter().copied().collect();
        for _ in 0..depth {
            let mut next = vec![];
            for &u in &frontier {
                for &ei in if forward { &fwd[u] } else { &bwd[u] } {
                    keep_edges.insert(ei);
                    let v = if forward { g.edges[ei].to } else { g.edges[ei].from };
                    keep.insert(v);
                    if seen.insert(v) { next.push(v); }
                }
            }
            frontier = next;
        }
    }
    let map: Vec<usize> = keep.iter().copied().collect();
    let new_id: HashMap<usize, usize> = map.iter().enumerate().map(|(i, &o)| (o, i)).collect();
    let nodes: Vec<Node> = map.iter().enumerate().map(|(i, &o)| { let mut nd = g.nodes[o].clone(); nd.id = i; nd.x = 0.0; nd.y = 0.0; nd.w = 0.0; nd.h = 0.0; nd }).collect();
    let edges: Vec<Edge> = keep_edges.iter().map(|&ei| { let e = &g.edges[ei]; Edge { from: new_id[&e.from], to: new_id[&e.to], name: e.name.clone(), bits: e.bits, pts: vec![], rev: false, span: 0, long: false } }).collect();
    let is_port = |nd: &Node| matches!(nd.kind, NodeKind::PortIn | NodeKind::PortOut);
    let stats = Stats {
        cells: nodes.iter().map(|x| x.cells).sum(), boxes: nodes.iter().filter(|x| !is_port(x)).count(), ports: nodes.iter().filter(|x| is_port(x)).count(),
        edges: edges.len(), global_nets: g.stats.global_nets, ..Default::default()
    };
    let mut sub = Graph { module: g.module.clone(), nodes, edges, width: 0.0, height: 0.0, stats, detail: g.detail };
    layout(&mut sub);
    (sub, map)
}

// ------------------------------------------------------------------------------------------------------------------ box sizes

/// Width of a text of `n` characters at font size 12 (the view scales everything).
fn tw(s: &str) -> f32 { s.chars().count() as f32 * 7.0 }

fn size_of(n: &Node) -> (f32, f32) {
    match &n.kind {
        NodeKind::PortIn | NodeKind::PortOut => (tw(&n.label) + 34.0, 24.0),
        NodeKind::Gate(_) => ((tw(&n.label) + 12.0).max(52.0), 52.0),
        NodeKind::Mux => ((tw(&n.label) + 12.0).max(52.0), 62.0),
        NodeKind::Reg => ((tw(&n.label) + 12.0).max(76.0), 66.0),
        NodeKind::Mem => ((tw(&n.label) + 12.0).max(96.0), 70.0),
        NodeKind::Instance(_) => ((tw(&n.label).max(n.sub.first().map_or(0.0, |s| tw(s))) + 24.0).max(120.0), 54.0),
        NodeKind::Group => {
            let tag_line = if n.tags.is_empty() { 0.0 } else { 17.0 };
            let w = std::iter::once(tw(&n.label)).chain(n.sub.iter().map(|s| tw(s))).fold(0.0, f32::max) + 24.0;
            let tags_w = n.tags.iter().map(|t| tw(t) + 12.0).sum::<f32>() + 16.0;
            (w.max(tags_w.min(240.0)).clamp(110.0, 260.0), 28.0 + 15.0 * n.sub.len() as f32 + tag_line + 6.0)
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------ the layout

const LAYER_GAP: f32 = 96.0;
const NODE_GAP: f32 = 22.0;
const DUMMY_H: f32 = 8.0;
const DUMMY_GAP: f32 = 6.0;
const MARGIN: f32 = 24.0;

/// The ordered layers of `layout_nodes`: node ids per layer, from the first to the last layer.
struct Lay {
    /// layer of every node (real nodes first, then dummies)
    layer: Vec<usize>,
    h: Vec<f32>,
    w: Vec<f32>,
    ord: Vec<Vec<usize>>,
    /// edges between neighbouring layers (lower layer first)
    adj: Vec<(usize, usize)>,
    pos: Vec<usize>,
}

/// Lays the graph out: fills `x, y, w, h` of the nodes, the route `pts` of the edges, `width`, `height` and the layout statistics.
pub fn layout(g: &mut Graph) {
    let t0 = Instant::now();
    let n = g.nodes.len();
    for nd in g.nodes.iter_mut() { let (w, h) = size_of(nd); nd.w = w; nd.h = h; }
    // cycle breaking: a depth-first search over the edges; an edge into a node on the stack closes a cycle and is turned around for the layering
    let mut out: Vec<Vec<usize>> = vec![vec![]; n];
    for (ei, e) in g.edges.iter().enumerate() { out[e.from].push(ei); }
    let mut state = vec![0u8; n];
    let mut rev = vec![false; g.edges.len()];
    let mut starts: Vec<usize> = (0..n).filter(|&i| g.nodes[i].kind == NodeKind::PortIn).collect();
    let has_in: HashSet<usize> = g.edges.iter().map(|e| e.to).collect();
    starts.extend((0..n).filter(|&i| !has_in.contains(&i) && g.nodes[i].kind != NodeKind::PortIn));
    starts.extend(0..n);
    for s in starts {
        if state[s] != 0 { continue; }
        let mut stack: Vec<(usize, usize)> = vec![(s, 0)];
        state[s] = 1;
        while let Some(&mut (u, ref mut k)) = stack.last_mut() {
            if *k < out[u].len() {
                let ei = out[u][*k];
                *k += 1;
                let v = g.edges[ei].to;
                match state[v] { 0 => { state[v] = 1; stack.push((v, 0)); } 1 => rev[ei] = true, _ => {} }
            } else { state[u] = 2; stack.pop(); }
        }
    }
    // longest-path layers over the turned edges (Kahn)
    let dag: Vec<(usize, usize, usize)> = g.edges.iter().enumerate().map(|(i, e)| if rev[i] { (e.to, e.from, i) } else { (e.from, e.to, i) }).collect();
    let mut indeg = vec![0usize; n];
    let mut dout: Vec<Vec<usize>> = vec![vec![]; n];
    for &(a, b, _) in &dag { indeg[b] += 1; dout[a].push(b); }
    let mut layer = vec![0usize; n];
    let mut q: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut qi = 0;
    while qi < q.len() {
        let u = q[qi]; qi += 1;
        for &v in &dout[u] { layer[v] = layer[v].max(layer[u] + 1); indeg[v] -= 1; if indeg[v] == 0 { q.push(v); } }
    }
    // sources that are not input ports sit next to their first reader
    for u in 0..n {
        if g.nodes[u].kind != NodeKind::PortIn && !dag.iter().any(|d| d.1 == u) && !dout[u].is_empty() {
            let m = dout[u].iter().map(|&v| layer[v]).min().unwrap_or(1);
            layer[u] = m.saturating_sub(1);
        }
    }
    let maxl = layer.iter().copied().max().unwrap_or(0);
    for u in 0..n { if g.nodes[u].kind == NodeKind::PortOut { layer[u] = maxl.max(1); } }
    let maxl = layer.iter().copied().max().unwrap_or(0);
    // dummy nodes for the edges that span more than one layer (the route passes between the boxes, not through them)
    let mut lay = Lay { layer: layer.clone(), h: g.nodes.iter().map(|x| x.h).collect(), w: g.nodes.iter().map(|x| x.w).collect(), ord: vec![vec![]; maxl + 1], adj: vec![], pos: vec![] };
    let mut chain: Vec<Vec<usize>> = vec![vec![]; g.edges.len()];
    for &(a, b, ei) in &dag {
        let (la, lb) = (lay.layer[a], lay.layer[b]);
        let mut prev = a;
        if lb > la { for l in la + 1..lb { let d = lay.layer.len(); lay.layer.push(l); lay.h.push(DUMMY_H); lay.w.push(0.0); chain[ei].push(d); lay.adj.push((prev, d)); prev = d; } lay.adj.push((prev, b)); }
        else { lay.adj.push((a, b)); }
    }
    let total = lay.layer.len();
    for v in 0..total { let l = lay.layer[v]; lay.ord[l].push(v); }
    let mut preds: Vec<Vec<usize>> = vec![vec![]; total];
    let mut succs: Vec<Vec<usize>> = vec![vec![]; total];
    for &(a, b) in &lay.adj { succs[a].push(b); preds[b].push(a); }
    lay.pos = vec![0; total];
    for l in 0..lay.ord.len() { for (i, &v) in lay.ord[l].iter().enumerate() { lay.pos[v] = i; } }
    // ordering: barycenter sweeps down and up
    for it in 0..10 {
        let down = it % 2 == 0;
        let range: Vec<usize> = if down { (1..lay.ord.len()).collect() } else { (0..lay.ord.len().saturating_sub(1)).rev().collect() };
        for l in range {
            let nb = if down { &preds } else { &succs };
            let mut key: Vec<(f32, usize, usize)> = lay.ord[l].iter().enumerate().map(|(i, &v)| {
                let ns = &nb[v];
                let bc = if ns.is_empty() { i as f32 } else { ns.iter().map(|&u| lay.pos[u] as f32).sum::<f32>() / ns.len() as f32 };
                (bc, i, v)
            }).collect();
            key.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
            lay.ord[l] = key.iter().map(|k| k.2).collect();
            for (i, &v) in lay.ord[l].iter().enumerate() { lay.pos[v] = i; }
        }
    }
    let crossings = count_crossings(&lay);
    // x: one column per layer; y: pool-adjacent-violators toward the mean of the neighbours, a few sweeps
    let nl = lay.ord.len();
    let mut lw = vec![0f32; nl];
    for v in 0..total { lw[lay.layer[v]] = lw[lay.layer[v]].max(lay.w[v]); }
    let mut lx = vec![MARGIN; nl];
    for l in 1..nl { lx[l] = lx[l - 1] + lw[l - 1] + LAYER_GAP; }
    let mut cy = vec![0f32; total];
    for l in 0..nl {
        let mut y = MARGIN;
        for &v in &lay.ord[l] { cy[v] = y + lay.h[v] / 2.0; y += lay.h[v] + gap_of(&lay, v); }
    }
    for sweep in 0..6 {
        let down = sweep % 2 == 0;
        let range: Vec<usize> = if down { (1..nl).collect() } else { (0..nl.saturating_sub(1)).rev().collect() };
        for l in range {
            let nb = if down { &preds } else { &succs };
            let desired: Vec<f32> = lay.ord[l].iter().map(|&v| if nb[v].is_empty() { cy[v] } else { nb[v].iter().map(|&u| cy[u]).sum::<f32>() / nb[v].len() as f32 }).collect();
            let ids = lay.ord[l].clone();
            place(&mut cy, &lay, &ids, &desired);
        }
    }
    let miny = (0..total).map(|v| cy[v] - lay.h[v] / 2.0).fold(f32::MAX, f32::min);
    let shift = MARGIN - if miny.is_finite() { miny } else { 0.0 };
    for v in 0..total { cy[v] += shift; }
    let maxy = (0..total).map(|v| cy[v] + lay.h[v] / 2.0).fold(0.0, f32::max);
    for v in 0..n {
        let l = lay.layer[v];
        g.nodes[v].x = lx[l] + (lw[l] - lay.w[v]) / 2.0;
        g.nodes[v].y = cy[v] - lay.h[v] / 2.0;
    }
    g.width = lx[nl - 1] + lw[nl - 1] + MARGIN;
    g.height = maxy + MARGIN;
    // edge routes: leave the right side of the lower-layer end, pass the dummies, enter the left side of the higher-layer end
    let mut right: Vec<Vec<(f32, usize)>> = vec![vec![]; n];
    let mut left: Vec<Vec<(f32, usize)>> = vec![vec![]; n];
    for &(a, b, ei) in &dag {
        let first = chain[ei].first().copied().unwrap_or(b);
        let last = chain[ei].last().copied().unwrap_or(a);
        right[a].push((cy[first], ei));
        left[b].push((cy[last], ei));
    }
    let attach = |v: usize, list: &mut Vec<(f32, usize)>| -> HashMap<usize, f32> {
        list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
        let k = list.len();
        let nd = &g.nodes[v];
        let span = (nd.h - 10.0).max(4.0);
        list.iter().enumerate().map(|(i, (_, ei))| (*ei, if k == 1 { nd.y + nd.h / 2.0 } else { nd.y + 5.0 + span * (i as f32 + 0.5) / k as f32 })).collect()
    };
    let mut ay_out: Vec<HashMap<usize, f32>> = vec![];
    let mut ay_in: Vec<HashMap<usize, f32>> = vec![];
    for v in 0..n { ay_out.push(attach(v, &mut right[v])); ay_in.push(attach(v, &mut left[v])); }
    let mut gap_use: HashMap<usize, usize> = HashMap::new();
    for &(a, b, ei) in &dag {
        let mut pts: Vec<(f32, f32)> = vec![];
        let (na, nb) = (&g.nodes[a], &g.nodes[b]);
        let start = (na.x + na.w, *ay_out[a].get(&ei).unwrap_or(&(na.y + na.h / 2.0)));
        let end = (nb.x, *ay_in[b].get(&ei).unwrap_or(&(nb.y + nb.h / 2.0)));
        let mut seq: Vec<(f32, f32)> = vec![start];
        for &d in &chain[ei] { let l = lay.layer[d]; seq.push((lx[l], cy[d])); seq.push((lx[l] + lw[l], cy[d])); }
        seq.push(end);
        // between two points: horizontal, a vertical jog in the gap (offset per edge so that jogs do not lie on each other), horizontal
        for (i, w) in seq.windows(2).enumerate() {
            let (p, q) = (w[0], w[1]);
            if i == 0 { pts.push(p); }
            if (p.1 - q.1).abs() < 0.5 { pts.push(q); continue; }
            let gl = lay.layer[a] + (i + 1) / 2;
            let k = { let e = gap_use.entry(gl).or_default(); *e += 1; *e - 1 };
            let mx = (p.0 + q.0) / 2.0 + ((k % 9) as f32 - 4.0) * 3.0;
            let mx = mx.clamp(p.0 + 4.0, (q.0 - 4.0).max(p.0 + 4.0));
            pts.push((mx, p.1)); pts.push((mx, q.1)); pts.push(q);
        }
        let e = &mut g.edges[ei];
        if rev[ei] { pts.reverse(); }
        e.pts = pts;
        e.rev = rev[ei];
        e.span = lay.layer[a].abs_diff(lay.layer[b]);
        e.long = e.span >= LONG_SPAN || path_len(&e.pts) > LONG_LEN;
    }
    g.stats.long_edges = g.edges.iter().filter(|e| e.long).count();
    g.stats.layers = nl;
    g.stats.crossings = crossings;
    g.stats.dummies = total - n;
    g.stats.back_edges = rev.iter().filter(|r| **r).count();
    g.stats.layout_ms = t0.elapsed().as_secs_f32() * 1000.0;
}

fn gap_of(l: &Lay, v: usize) -> f32 { if l.h[v] <= DUMMY_H { DUMMY_GAP } else { NODE_GAP } }

/// Length of a polyline.
pub fn path_len(pts: &[(f32, f32)]) -> f32 { pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum() }

/// The two stubs of a long wire (GS-6v net labels): the first piece of a route (from its start, `len` long) and the last piece (up to its end).
/// Callers draw only routes of `Edge::long` this way; a route shorter than `len` gives the whole route as both pieces.
pub fn stub_pts(pts: &[(f32, f32)], len: f32) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    fn take(pts: &[(f32, f32)], len: f32) -> Vec<(f32, f32)> {
        let mut out = vec![];
        let mut left = len;
        for (i, w) in pts.windows(2).enumerate() {
            if i == 0 { out.push(w[0]); }
            let d = ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt();
            if d >= left && d > 0.0 { let t = left / d; out.push((w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t)); return out; }
            out.push(w[1]);
            left -= d;
        }
        out
    }
    if pts.len() < 2 { return (pts.to_vec(), vec![]); }
    let head = take(pts, len);
    let mut rev: Vec<(f32, f32)> = pts.to_vec();
    rev.reverse();
    let mut tail = take(&rev, len);
    tail.reverse();
    (head, tail)
}

/// Centres of the nodes `ids` of one layer (in order) as close as possible to `desired` without overlapping: pool adjacent violators.
fn place(cy: &mut [f32], l: &Lay, ids: &[usize], desired: &[f32]) {
    let k = ids.len();
    if k == 0 { return; }
    // offset[i]: minimal distance of centre i from centre 0
    let mut off = vec![0f32; k];
    for i in 1..k { off[i] = off[i - 1] + l.h[ids[i - 1]] / 2.0 + l.h[ids[i]] / 2.0 + gap_of(l, ids[i]).min(gap_of(l, ids[i - 1])); }
    // minimise sum (c_i - d_i)^2 with c_i - off_i non-decreasing: PAV on d_i - off_i
    let mut blocks: Vec<(f32, usize, usize)> = vec![]; // (mean, count, start)
    for i in 0..k {
        blocks.push((desired[i] - off[i], 1, i));
        while blocks.len() > 1 {
            let n = blocks.len();
            if blocks[n - 2].0 <= blocks[n - 1].0 { break; }
            let (m2, c2, _) = blocks.pop().unwrap();
            let (m1, c1, s1) = blocks.pop().unwrap();
            blocks.push(((m1 * c1 as f32 + m2 * c2 as f32) / (c1 + c2) as f32, c1 + c2, s1));
        }
    }
    for (m, c, s) in blocks { for i in s..s + c { cy[ids[i]] = m + off[i]; } }
}

/// Crossings between neighbouring layers: two edges cross when their ends are in opposite order.
fn count_crossings(l: &Lay) -> usize {
    let mut by_layer: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for &(a, b) in &l.adj { by_layer.entry(l.layer[a]).or_default().push((l.pos[a], l.pos[b])); }
    let mut n = 0;
    for (_, v) in by_layer {
        for i in 0..v.len() { for j in i + 1..v.len() { if (v[i].0 < v[j].0 && v[i].1 > v[j].1) || (v[i].0 > v[j].0 && v[i].1 < v[j].1) { n += 1; } } }
    }
    n
}

// ------------------------------------------------------------------------------------------------------------------ SVG

/// Colours of the SVG export (any CSS colour text).
#[derive(Clone, Debug)]
pub struct SvgStyle { pub bg: String, pub fill: String, pub stroke: String, pub text: String, pub dim: String, pub accent: String, pub edge: String, pub port: String }

impl Default for SvgStyle {
    fn default() -> SvgStyle {
        SvgStyle { bg: "#ffffff".into(), fill: "#eef3fa".into(), stroke: "#2b4a7a".into(), text: "#0d1a33".into(), dim: "#55637a".into(), accent: "#1a6fb5".into(), edge: "#3d4f6b".into(), port: "#dbe8f7".into() }
    }
}

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// What the view shows besides the boxes: `show_all_wires` false draws a long edge (`Edge::long`) as two stubs with the net name at both ends.
#[derive(Clone, Copy, Debug, Default)]
pub struct ViewOpts { pub show_all_wires: bool }

/// Length of a stub of a long wire.
pub const STUB_LEN: f32 = 46.0;

/// The graph as SVG with every wire drawn in full (the `schem --svg` output).
pub fn to_svg(g: &Graph, st: &SvgStyle) -> String { to_svg_view(g, st, &ViewOpts { show_all_wires: true }) }

fn svg_arrow(s: &mut String, pts: &[(f32, f32)], col: &str) {
    if let Some(&(x, y)) = pts.last() {
        let (px, py) = if pts.len() > 1 { pts[pts.len() - 2] } else { (x - 6.0, y) };
        let dir = if (x - px).abs() >= (y - py).abs() { ((x - px).signum(), 0.0) } else { (0.0, (y - py).signum()) };
        let (ax, ay) = (x - dir.0 * 7.0, y - dir.1 * 7.0);
        let (nx, ny) = (-dir.1 * 3.5, dir.0 * 3.5);
        s.push_str(&format!("<path d=\"M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Z\" fill=\"{}\" stroke=\"none\"/>\n", x, y, ax + nx, ay + ny, ax - nx, ay - ny, col));
    }
}

fn svg_path(pts: &[(f32, f32)]) -> String { pts.iter().enumerate().map(|(i, p)| format!("{}{:.1} {:.1}", if i == 0 { "M" } else { " L" }, p.0, p.1)).collect() }

/// The graph as SVG, as the view shows it: boxes with their text, bus edges with a width badge, tags; one `<title>` per box and edge with the details.
/// With `show_all_wires` false a long edge is two stubs with the net name at both ends (the same rule as the screen).
pub fn to_svg_view(g: &Graph, st: &SvgStyle, vo: &ViewOpts) -> String {
    let mut s = String::new();
    s.push_str(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}\" height=\"{:.0}\" viewBox=\"0 0 {:.0} {:.0}\" font-family=\"Segoe UI, Arial, sans-serif\" font-size=\"12\">\n", g.width, g.height, g.width, g.height));
    s.push_str(&format!("<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>\n", st.bg));
    s.push_str(&format!("<g fill=\"none\" stroke=\"{}\" stroke-width=\"1.4\" stroke-linejoin=\"round\">\n", st.edge));
    let stubbed = |e: &Edge| e.long && !vo.show_all_wires && e.pts.len() >= 2;
    let mut chips = String::new();
    for e in &g.edges {
        let w = if e.bits > 1 { 2.6 } else { 1.4 };
        let tip = format!("{} ({} bit{})", esc(&e.name), e.bits, if e.bits == 1 { "" } else { "s" });
        if stubbed(e) {
            let (head, tail) = stub_pts(&e.pts, STUB_LEN);
            s.push_str(&format!("<path d=\"{}\" stroke-width=\"{}\"><title>{}</title></path>\n<path d=\"{}\" stroke-width=\"{}\"><title>{}</title></path>\n", svg_path(&head), w, tip, svg_path(&tail), w, tip));
            svg_arrow(&mut s, &tail, &st.edge);
            let name = if e.name.is_empty() { "net" } else { e.name.as_str() };
            if let (Some(&(hx, hy)), Some(&(tx, ty))) = (head.last(), tail.first()) {
                chips.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" fill=\"{}\">{} &#8594;</text>\n", hx + 4.0, hy - 3.0, st.accent, esc(name)));
                chips.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" text-anchor=\"end\" fill=\"{}\">&#8594; {}</text>\n", tx - 4.0, ty - 3.0, st.accent, esc(name)));
            }
            continue;
        }
        s.push_str(&format!("<path d=\"{}\" stroke-width=\"{}\"><title>{}</title></path>\n", svg_path(&e.pts), w, tip));
        svg_arrow(&mut s, &e.pts, &st.edge);
    }
    s.push_str("</g>\n");
    s.push_str(&chips);
    for e in &g.edges {
        if e.bits > 1 && e.pts.len() >= 2 && !stubbed(e) {
            // the width badge on the longest horizontal piece
            let mut best = (0.0f32, e.pts[0], e.pts[1]);
            for w in e.pts.windows(2) { let l = (w[1].0 - w[0].0).abs(); if (w[1].1 - w[0].1).abs() < 0.5 && l > best.0 { best = (l, w[0], w[1]); } }
            let (mx, my) = ((best.1 .0 + best.2 .0) / 2.0, best.1 .1);
            s.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"{}\">{}</text>\n", mx, my - 4.0, st.dim, e.bits));
        }
    }
    for n in &g.nodes {
        let (x, y, w, h) = (n.x, n.y, n.w, n.h);
        let tip = format!("{} ({} cell{})", n.label, n.cells, if n.cells == 1 { "" } else { "s" });
        match &n.kind {
            NodeKind::PortIn | NodeKind::PortOut => {
                let pts = if n.kind == NodeKind::PortIn { format!("{x:.1},{y:.1} {:.1},{y:.1} {:.1},{:.1} {:.1},{:.1} {x:.1},{:.1}", x + w - 10.0, x + w, y + h / 2.0, x + w - 10.0, y + h, y + h) }
                          else { format!("{:.1},{y:.1} {:.1},{y:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}", x + 10.0, x + w, x + w, y + h, x + 10.0, y + h, x, y + h / 2.0) };
                s.push_str(&format!("<polygon points=\"{pts}\" fill=\"{}\" stroke=\"{}\"/>\n<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n", st.port, st.stroke, x + w / 2.0, y + h / 2.0 + 4.0, st.text, esc(&n.label)));
            }
            NodeKind::Mux => {
                s.push_str(&format!("<polygon points=\"{x:.1},{y:.1} {:.1},{:.1} {:.1},{:.1} {x:.1},{:.1}\" fill=\"{}\" stroke=\"{}\"><title>{}</title></polygon>\n", x + w, y + 10.0, x + w, y + h - 10.0, y + h, st.fill, st.stroke, esc(&tip)));
                s.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{}\">mux</text>\n<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"{}\">{}</text>\n", x + w / 2.0, y + h / 2.0 + 4.0, st.text, x + w / 2.0, y + h + 11.0, st.dim, esc(&n.label)));
            }
            _ => {
                let round = matches!(n.kind, NodeKind::Group | NodeKind::Instance(_));
                s.push_str(&format!("<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.4\"><title>{}</title></rect>\n", if round { 8 } else { 3 }, st.fill, st.stroke, esc(&tip)));
                let (sym, lab_y) = match &n.kind {
                    NodeKind::Gate(o) => (o.clone(), y + h + 11.0),
                    NodeKind::Reg => ("reg".to_string(), y + h + 11.0),
                    NodeKind::Mem => ("mem".to_string(), y + h + 11.0),
                    _ => (String::new(), y + 16.0),
                };
                if !sym.is_empty() {
                    s.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"15\" font-weight=\"bold\" fill=\"{}\">{}</text>\n", x + w / 2.0, y + h / 2.0 + 5.0, st.text, esc(&sym)));
                    s.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"{}\">{}</text>\n", x + w / 2.0, lab_y, st.dim, esc(&n.label)));
                    if n.kind == NodeKind::Reg { s.push_str(&format!("<path d=\"M{:.1} {:.1} l8 -5 l0 10 z\" fill=\"{}\"/>\n", x, y + h - 10.0, st.stroke)); }
                } else {
                    s.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-weight=\"bold\" fill=\"{}\">{}</text>\n", x + 10.0, lab_y, st.text, esc(&n.label)));
                    for (i, l) in n.sub.iter().enumerate() { s.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" fill=\"{}\">{}</text>\n", x + 10.0, lab_y + 15.0 * (i as f32 + 1.0), st.dim, esc(l))); }
                    if n.has_reg { s.push_str(&format!("<path d=\"M{:.1} {:.1} l8 -5 l0 10 z\" fill=\"{}\"/>\n", x, y + h - 10.0, st.stroke)); }
                }
                if !n.tags.is_empty() {
                    let mut tx = x + 8.0;
                    for t in &n.tags {
                        let tw_ = tw(t) * 0.85 + 10.0;
                        s.push_str(&format!("<rect x=\"{tx:.1}\" y=\"{:.1}\" width=\"{tw_:.1}\" height=\"14\" rx=\"7\" fill=\"{}\" opacity=\"0.25\"/><text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n", y + h - 19.0, st.accent, tx + tw_ / 2.0, y + h - 9.0, st.text, esc(t)));
                        tx += tw_ + 4.0;
                    }
                }
            }
        }
    }
    s.push_str("</svg>\n");
    s
}

// ------------------------------------------------------------------------------------------------------------------ the Yosys step

/// `keep_hierarchy`: ask `read_slang` for `--keep-hierarchy` (GS-6v item 3: one module per instance, so two instances of one module are two boxes).
/// The option is documented as experimental ("may crash"): when the step fails with it, it is run again without it (`SchemResult::hier_note` says so).
#[derive(Clone, Debug)]
/// `max_json_mib`: the Yosys JSON is not read when it is larger (a message tells; default `schem_ext::MAX_JSON_MIB`).
pub struct SchemOpts { pub record: bool, pub keep_hierarchy: bool, pub max_json_mib: u64 }

impl Default for SchemOpts { fn default() -> SchemOpts { SchemOpts { record: false, keep_hierarchy: true, max_json_mib: crate::schem_ext::MAX_JSON_MIB } } }

#[derive(Clone, Debug, Default)]
pub struct SchemResult {
    pub netlist: Netlist,
    pub top: String,
    pub run_dir: Option<PathBuf>,
    pub json: PathBuf,
    pub secs: f32,
    /// `read_slang` or `read_verilog` (plain Verilog keeps the hierarchy by itself)
    pub reader: &'static str,
    /// the hierarchy of a SystemVerilog design was kept (`read_slang --keep-hierarchy`); false: flat, instances are recovered from net names
    pub keep_hierarchy: bool,
    /// set when `--keep-hierarchy` failed and the flat reader was used instead: the first error of the failed attempt
    pub hier_note: Option<String>,
    pub exit: i32,
}

fn qp(p: &Path) -> String { let s = exec::fwd(p); if s.contains(' ') { format!("\"{s}\"") } else { s } }

/// The Yosys script of the step: the same read lines as the flow (with `--keep-hierarchy` for `read_slang` when asked), the hierarchy check, `proc`,
/// `opt_clean`, `write_json`.
pub fn script(c: &Cfg, json: &Path, keep_hierarchy: bool) -> String {
    let mut rs = pack::read_sources(&c.dir, &c.designs, &c.top);
    if keep_hierarchy && rs.starts_with("read_slang") { rs = rs.replacen("read_slang", "read_slang --keep-hierarchy", 1); }
    format!("{}\nhierarchy -top {}\nproc\nopt_clean\nwrite_json {}\n", rs, c.top, qp(json))
}

type Lines = Arc<Mutex<Vec<(String, Option<(u32, u32)>)>>>;

/// Runs the step `schem` of a project: Yosys writes `build/schem.json`, which is parsed. A normal step of a run folder (raw log, step script,
/// record in `commands.jsonl`). `log` receives one progress line.
pub fn run(dir: &Path, tools: &Tools, o: &SchemOpts, cancel: Option<&AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<SchemResult, String> {
    let proj = Project::load(dir)?;
    let cfg = Cfg::from_project(&proj, tools);
    if cfg.designs.is_empty() { return Err("the project has no design file (.v or .sv) to draw".into()); }
    if cfg.top.trim().is_empty() { return Err("the project has no top module: set top=<module> in similera.proj".into()); }
    let docs: Vec<String> = proj.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| d.name.clone()).collect();
    let uses_slang = cfg.designs.iter().any(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("sv")));
    let _ = crate::fsx::create_dir_all(&cfg.build);
    let json = cfg.build.join("schem.json");
    let _ = crate::fsx::remove_file(&json);
    let ys = cfg.build.join("schem.ys");
    let mut run: Option<Run> = if o.record { Run::create(dir, "Schematic", &cfg.top).ok() } else { None };
    // SystemVerilog: first with `--keep-hierarchy` (experimental in yosys-slang), then, if that fails, flat
    let attempts: Vec<bool> = if uses_slang && o.keep_hierarchy { vec![true, false] } else { vec![false] };
    let mut hier_note: Option<String> = None;
    let mut res = SchemResult::default();
    let mut done = false;
    for (n, &keep) in attempts.iter().enumerate() {
        crate::fsx::write(&ys, script(&cfg, &json, keep)).map_err(|e| format!("cannot write {}: {e}", ys.display()))?;
        if let Some(r) = run.as_ref() { r.save_input(&ys, None); }
        log(&format!("Schematic: {}{} reads {} design file(s), then proc and opt_clean ...", if uses_slang { "read_slang" } else { "read_verilog" }, if keep { " --keep-hierarchy" } else { "" }, cfg.designs.len()));
        let buf: Lines = Arc::new(Mutex::new(vec![]));
        let make = { let b = buf.clone(); move |_e: bool| -> LineSink { let b = b.clone(); Box::new(move |t: &str, n: Option<(u32, u32)>| b.lock().unwrap().push((t.trim_end().to_string(), n))) } };
        let args = vec![ys.display().to_string()];
        let x = Exec { tool: "yosys", exe: &tools.yosys, args: &args, cwd: &cfg.dir, stdin: None, stdout_file: None, timeout: Some(Duration::from_secs(180)), cancel, low_priority: false, env: &[] };
        let r = exec::run(&mut run, &x, &make);
        if !r.started { if let Some(rr) = run.as_ref() { rr.finish("failed", None); } return Err(r.error.unwrap_or_else(|| "yosys did not start".into())); }
        res = SchemResult { reader: if uses_slang { "read_slang" } else { "read_verilog" }, secs: r.info.secs, run_dir: run.as_ref().map(|r| r.dir.clone()), json: json.clone(), keep_hierarchy: keep, hier_note: hier_note.clone(), ..Default::default() };
        if r.info.ok { done = true; break; }
        let first_err = buf.lock().unwrap().iter().find(|l| l.0.contains("ERROR")).map(|l| l.0.clone()).unwrap_or_else(|| format!("yosys exited with code {}", r.info.rc.map_or("none".to_string(), |c| c.to_string())));
        let cancelled = cancel.map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed));
        if n + 1 < attempts.len() && !cancelled {
            hier_note = Some(format!("`read_slang --keep-hierarchy` failed ({first_err}); the flat reader was used"));
            let _ = crate::fsx::remove_file(&json);
            continue;
        }
        if let Some(rr) = run.as_ref() { rr.finish("failed", rr.steps.last().map(|s| s.n)); }
        res.exit = 1;
        return Err(format!("the schematic step failed: {first_err}"));
    }
    debug_assert!(done);
    let text = crate::schem_ext::read_json_capped(&json, o.max_json_mib)?;
    res.netlist = parse_netlist(&text, &docs)?;
    res.top = res.netlist.top(&cfg.top).map(|m| m.name.clone()).ok_or("no top module in the Yosys JSON")?;
    if let Some(rr) = run.as_ref() { rr.finish("ok", None); }
    runlog::prune(dir, cfg.keep_runs);
    Ok(res)
}

/// A schematic step on its own thread (the GUI view): `rx` delivers the result once, `cancel` stops the Yosys step.
pub struct SchemJob { pub rx: std::sync::mpsc::Receiver<Result<SchemResult, String>>, pub cancel: Arc<AtomicBool> }

pub fn start(dir: PathBuf, tools: Tools) -> SchemJob {
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    crate::task::spawn(move || { let r = run(&dir, &tools, &SchemOpts { record: true, ..Default::default() }, Some(&c2), &mut |_| {}); let _ = tx.send(r); });
    SchemJob { rx, cancel }
}

// ------------------------------------------------------------------------------------------------------------------ command line

pub const USAGE: &str = "usage: similera-cli schem <project-dir> [--svg <file>] [--bundle <dir>] [--module <name>] [--json <schem.json of an earlier run>] [--detail auto|modules|clusters|lines] [--max-boxes <n>] [--expand <file>]... [--expand-cluster <file:first-last>]... [--focus <text of a box label> [--depth <1..5>]] [--no-keep-hierarchy] [--no-split-instances] [--no-group-ports] [--no-construct-names] [--stubs] [--max-json-mb <n>]";

/// `similera-cli schem <project-dir>`: runs the Yosys step, builds and lays out the graph, prints the numbers, writes the SVG when asked.
/// Exit 0 ok, 1 a step failed or the graph is over the box limit, 2 usage, 3 no bundle.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("{USAGE}"); return 2 };
    let opt = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let flag = |n: &str| a.iter().any(|x| x == n);
    let mut o = Opts::default();
    match opt("--detail").as_deref() { None | Some("auto") => {}, Some("modules") => o.detail = Detail::Modules, Some("clusters") => o.detail = Detail::Clusters, Some("lines") => o.detail = Detail::Lines, Some(x) => { eprintln!("unknown --detail `{x}`\n{USAGE}"); return 2 } }
    if let Some(n) = opt("--max-boxes") { match n.parse() { Ok(v) => o.max_boxes = v, Err(_) => { eprintln!("--max-boxes needs a number\n{USAGE}"); return 2 } } }
    let depth: usize = match opt("--depth") { None => 2, Some(n) => match n.parse::<usize>() { Ok(v) if (1..=5).contains(&v) => v, _ => { eprintln!("--depth needs a number from 1 to 5\n{USAGE}"); return 2 } } };
    for (i, x) in a.iter().enumerate() {
        if x == "--expand" { if let Some(f) = a.get(i + 1) { o.expanded.insert(f.clone()); } }
        if x == "--expand-cluster" { if let Some(f) = a.get(i + 1) { o.expanded_clusters.insert(f.clone()); } }
    }
    if flag("--no-split-instances") { o.split_instances = false; }
    if flag("--no-group-ports") { o.group_ports = 0; }
    // cluster boxes are named by their construct, read from the project's source files (GS-6v)
    if !flag("--no-construct-names") { o.sources = Some(Arc::new(crate::schem_ext::SrcCache::new(Path::new(dir)))); }
    let explicit = opt("--bundle").map(PathBuf::from);
    // `--json <file>`: use the JSON of an earlier run (build/schem.json) instead of running Yosys again (a big design takes a minute)
    let res = if let Some(jf) = opt("--json") {
        let proj = match Project::load(Path::new(dir)) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 1 } };
        let docs: Vec<String> = proj.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| d.name.clone()).collect();
        let cap: u64 = opt("--max-json-mb").and_then(|n| n.parse().ok()).unwrap_or(crate::schem_ext::MAX_JSON_MIB);
        let text = match crate::schem_ext::read_json_capped(Path::new(&jf), cap) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1 } };
        let nl = match parse_netlist(&text, &docs) { Ok(n) => n, Err(e) => { eprintln!("{e}"); return 1 } };
        let top = nl.top(&proj.top).map(|m| m.name.clone()).unwrap_or_else(|| proj.top.clone());
        let slang = proj.docs.iter().any(|d| d.kind == Kind::Design && d.name.to_lowercase().ends_with(".sv"));
        SchemResult { netlist: nl, top, reader: if slang { "read_slang" } else { "read_verilog" }, json: PathBuf::from(&jf), ..Default::default() }
    } else {
        let Some(b) = crate::bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
        match run(Path::new(dir), &Tools::from_bundle(&b), &SchemOpts { record: true, keep_hierarchy: !flag("--no-keep-hierarchy"), max_json_mib: opt("--max-json-mb").and_then(|n| n.parse().ok()).unwrap_or(crate::schem_ext::MAX_JSON_MIB) }, None, &mut |l| println!("{l}")) { Ok(r) => r, Err(e) => { eprintln!("{e}"); return 1 } }
    };
    if let Some(n) = &res.hier_note { println!("note: {n}"); }
    let t = Instant::now();
    let module = opt("--module").unwrap_or_else(|| res.top.clone());
    let mut g = match build(&res.netlist, &module, &o) { Ok(g) => g, Err(e) => { eprintln!("{e}"); return 1 } };
    let build_ms = t.elapsed().as_secs_f32() * 1000.0;
    let s = &g.stats;
    println!("schematic of `{}` ({}{}, {:?} level): {} cells -> {} boxes + {} ports, {} bus edges, {} global net(s) as tags", short_type(&g.module), res.reader, if res.keep_hierarchy { " --keep-hierarchy" } else { "" }, g.detail, s.cells, s.boxes, s.ports, s.edges, s.global_nets);
    println!("layout: {} layers, {} crossings, {} back edge(s), {} dummy nodes, {} long wire(s), {:.1} ms (build + layout {:.1} ms); Yosys {:.2} s; size {:.0} x {:.0}", s.layers, s.crossings, s.back_edges, s.dummies, s.long_edges, s.layout_ms, build_ms, res.secs, g.width, g.height);
    if let Some(text) = opt("--focus") {
        let Some(seed) = g.nodes.iter().position(|n| !matches!(n.kind, NodeKind::PortIn | NodeKind::PortOut) && n.label.contains(&text)).or_else(|| g.nodes.iter().position(|n| n.label.contains(&text))) else { eprintln!("no box or port with `{text}` in its label"); return 1 };
        let t = Instant::now();
        let (sub, _) = focus(&g, &[seed], depth);
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        let q = &sub.stats;
        println!("focus on `{}`, depth {depth}: {} of {} boxes, {} of {} ports, {} of {} edges; {} crossings; {:.1} ms (cone + layout)", g.nodes[seed].label, q.boxes, g.stats.boxes, q.ports, g.stats.ports, q.edges, g.stats.edges, q.crossings, ms);
        g = sub;
    }
    if let Some(f) = opt("--svg") {
        // `--stubs`: long wires as two stubs with the net name at both ends (what the view shows by default); without it every wire is whole
        let svg = to_svg_view(&g, &SvgStyle::default(), &ViewOpts { show_all_wires: !flag("--stubs") });
        if let Err(e) = crate::fsx::write(&f, &svg) { eprintln!("cannot write {f}: {e}"); return 1; }
        println!("SVG: {} ({} bytes)", f, svg.len());
    }
    if let Some(d) = &res.run_dir { println!("run folder: {}", d.display()); }
    0
}

// ------------------------------------------------------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    #[test]
    fn lut_init_becomes_a_function() {
        // INIT bit i = output for input pattern i (I0 least significant); Yosys writes the bits most significant first
        let bits = |k: usize, f: &dyn Fn(usize) -> bool| -> String { (0..(1usize << k)).rev().map(|p| if f(p) { '1' } else { '0' }).collect() };
        assert_eq!(lut_function(2, &bits(2, &|p| p == 3)), "I0 & I1");
        assert_eq!(lut_function(2, &bits(2, &|p| p != 0)), "I0 | I1");
        assert_eq!(lut_function(3, &bits(3, &|p| p.count_ones() % 2 == 1)), "I0 ^ I1 ^ I2");
        assert_eq!(lut_function(3, &bits(3, &|p| p.count_ones() % 2 == 0)), "!(I0 ^ I1 ^ I2)");
        assert_eq!(lut_function(1, "01"), "!I0");
        assert_eq!(lut_function(4, &bits(4, &|p| p & 4 != 0)), "I2", "a buffer of one input");
        assert_eq!(lut_function(2, &bits(2, &|p| p == 1)), "I0 & !I1", "an inverted input of an AND");
        assert_eq!(lut_function(2, "0000"), "0");
        assert_eq!(lut_function(3, &bits(3, &|p| p == 1 || p == 6)), "INIT=8'h42");
        assert_eq!(prim_of("LUT4").map(|x| x.0), Some("LUT4"));
        assert!(prim_of("$and").is_none() && prim_of("mini_alu").is_none());
    }
    use super::*;

    const LED4: &str = include_str!("../tests/fixtures/schem/led4.json");
    const MINI: &str = include_str!("../tests/fixtures/schem/mini-cpu.json");
    const HIER: &str = include_str!("../tests/fixtures/schem/hier.json");

    fn mini_docs() -> Vec<String> { ["mini_alu.sv", "mini_board_top.sv", "mini_ce_gen.sv", "mini_cpu.sv", "mini_ctrl.sv", "mini_debounce.sv", "mini_ram.sv", "mini_rom.sv", "mini_sync.sv"].iter().map(|s| s.to_string()).collect() }

    #[test]
    fn src_parsing_handles_drive_letters_ranges_alternatives_and_points() {
        let d = vec!["src/a.sv".to_string(), "b.v".to_string()];
        let s = parse_src("C:/proj/src/a.sv:5.3-7.10", &d).unwrap();
        assert_eq!((s.file.as_str(), s.line, s.end_line), ("src/a.sv", 5, 7));
        let s = parse_src("..\\x\\b.v:40.18-42.12|..\\x\\b.v:40.9-50.12", &d).unwrap();
        assert_eq!((s.file.as_str(), s.line, s.end_line), ("b.v", 40, 42), "the first (innermost) range counts");
        let s = parse_src("other.sv:12.8", &d).unwrap();
        assert_eq!((s.file.as_str(), s.line, s.end_line), ("other.sv", 12, 12), "a point; a file that is not a project design keeps its base name");
        assert!(parse_src("no colon here", &d).is_none());
    }

    #[test]
    fn led4_parses_and_groups_into_one_line_box() {
        let nl = parse_netlist(LED4, &["led4.v".to_string()]).unwrap();
        let m = nl.top("led4").unwrap();
        assert_eq!((m.name.as_str(), m.cells.len(), m.ports.len()), ("led4", 2, 2));
        assert!(m.cells.iter().any(|c| c.ty == "$add") && m.cells.iter().any(|c| c.ty == "$dff"));
        let g = build(&nl, "led4", &Opts::default()).unwrap();
        // the adder and the register are statements of line 5: one box; plus the two ports
        assert_eq!((g.stats.boxes, g.stats.ports), (1, 2), "{:?}", g.nodes.iter().map(|n| &n.label).collect::<Vec<_>>());
        assert_eq!(g.nodes[0].label, "led4.v:5");
        assert!(g.nodes[0].has_reg && g.nodes[0].sub.join(" ").contains("reg") && g.nodes[0].sub.join(" ").contains('+'), "{:?}", g.nodes[0].sub);
        // clk -> box (one bit), box -> led (4 bits of the counter); the feedback inside the box is not an edge
        let e: Vec<(String, usize)> = g.edges.iter().map(|e| (e.name.clone(), e.bits)).collect();
        assert!(e.contains(&("clk".into(), 1)) && e.iter().any(|x| x.0.starts_with("cnt") && x.1 == 4), "{e:?}");
    }

    #[test]
    fn mini_cpu_is_flat_with_one_module_and_groups_by_line_and_by_file() {
        let nl = parse_netlist(MINI, &mini_docs()).unwrap();
        assert_eq!(nl.modules.len(), 1, "read_slang flattens");
        let m = nl.top("mini_board_top").unwrap();
        assert_eq!(m.cells.len(), 175);
        // instance recovery is off here: this test is about the file and line levels of a flat design (GS-6p); recovery has its own test
        let lines = build(&nl, "mini_board_top", &Opts { detail: Detail::Lines, split_instances: false, ..Default::default() }).unwrap();
        let files = build(&nl, "mini_board_top", &Opts { detail: Detail::Modules, split_instances: false, ..Default::default() }).unwrap();
        // the cells without a source line and the meminit cells aside, every statement line is a box
        // 9 design files, plus the two cells that carry no source attribute (each is its own box)
        assert!(lines.stats.boxes > files.stats.boxes && files.stats.boxes <= 11, "lines {} files {}", lines.stats.boxes, files.stats.boxes);
        assert!(files.nodes.iter().filter(|n| n.expandable.is_some()).all(|n| mini_docs().contains(&n.file)), "file names are the project's names");
        // a net that reaches many boxes is a tag, not edges: the opcode bits of the instruction register as ONE tag `name[7:4]`, and at the module
        // level (fewer, bigger boxes: a lower limit) the clock
        assert!(lines.nodes.iter().any(|n| n.tags.iter().any(|t| t == "u_cpu.ir[7:4]")), "{:?}", lines.nodes.iter().map(|n| &n.tags).collect::<Vec<_>>());
        assert!(files.nodes.iter().any(|n| n.tags.iter().any(|t| t == "clk")) && !files.edges.iter().any(|e| e.name == "clk"));
        assert!(lines.stats.global_nets >= 2);
        // every edge has a route that starts and ends at its boxes' sides
        for e in &lines.edges { assert!(e.pts.len() >= 2, "{e:?}"); }
        assert!(lines.stats.layers >= 3 && lines.stats.edges > 10);
    }

    #[test]
    fn expanding_one_file_shows_its_lines_and_the_cap_refuses_a_big_graph() {
        let nl = parse_netlist(MINI, &mini_docs()).unwrap();
        let base = Opts { detail: Detail::Modules, split_instances: false, ..Default::default() };
        let a = build(&nl, "mini_board_top", &base).unwrap();
        let mut ex = base.clone();
        ex.expanded.insert("mini_ctrl.sv".into());
        let b = build(&nl, "mini_board_top", &ex).unwrap();
        assert!(b.stats.boxes > a.stats.boxes);
        // a file opens to its clusters (GS-6v); the file box is gone
        assert!(b.nodes.iter().any(|n| n.label.starts_with("mini_ctrl.sv:")) && !b.nodes.iter().any(|n| n.label == "mini_ctrl.sv"));
        let err = build(&nl, "mini_board_top", &Opts { detail: Detail::Lines, max_boxes: 5, ..Default::default() }).unwrap_err();
        assert!(err.contains("more than the limit of 5"), "{err}");
    }

    #[test]
    fn hierarchy_of_plain_verilog_gives_instances_that_can_be_opened() {
        let nl = parse_netlist(HIER, &["hier.v".to_string()]).unwrap();
        assert_eq!(nl.modules.len(), 3);
        assert_eq!(nl.top("x").unwrap().name, "hier_top");
        let g = build(&nl, "hier_top", &Opts::default()).unwrap();
        let inst: Vec<(&str, Option<&str>)> = g.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Instance(_))).map(|n| (n.label.as_str(), n.descend.as_deref())).collect();
        assert!(inst.contains(&("u_add", Some("adder4"))) && inst.contains(&("u_reg", Some("reg4"))), "{inst:?}");
        // an instance box names its module type on the second line, and a parameterised type (`$paramod$<hash>\x`) is shown as `x`
        assert!(g.nodes.iter().any(|n| n.label == "u_add" && n.sub == vec!["adder4".to_string()]));
        assert_eq!(short_type("$paramod$b2cc\\hazard3_alu"), "hazard3_alu");
        assert_eq!(short_type("\\plain"), "plain");
        assert_eq!(kind_of("$paramod$b2cc\\hazard3_alu").1, Cat::Inst);
        // the adder feeds the register (4-bit bus) and the register feeds the output port and the compare
        assert!(g.edges.iter().any(|e| e.bits == 4), "{:?}", g.edges);
        let sub = build(&nl, "adder4", &Opts::default()).unwrap();
        assert_eq!(sub.stats.ports, 3);
    }

    fn mk(nodes: usize, edges: &[(usize, usize)]) -> Graph {
        let mut g = Graph::default();
        for i in 0..nodes {
            g.nodes.push(Node { id: i, kind: NodeKind::Group, label: format!("n{i}"), sub: vec![], file: "f.sv".into(), line: i as u32 + 1, cells: 1, has_reg: false, tags: vec![], expandable: None, expand_cluster: None, descend: None, end: 0, construct: String::new(), x: 0.0, y: 0.0, w: 0.0, h: 0.0 });
        }
        for &(a, b) in edges { g.edges.push(Edge { from: a, to: b, name: "n".into(), bits: 1, pts: vec![], rev: false, span: 0, long: false }); }
        g
    }

    #[test]
    fn layers_follow_the_edges_and_a_cycle_is_broken_once() {
        // a -> b -> c -> a (a cycle) and c -> d
        let mut g = mk(4, &[(0, 1), (1, 2), (2, 0), (2, 3)]);
        layout(&mut g);
        assert_eq!(g.stats.back_edges, 1, "one edge of the cycle is turned around");
        let l = |i: usize| g.nodes[i].x;
        assert!(l(0) < l(1) && l(1) < l(2) && l(2) < l(3), "x grows along the forward edges: {:?}", g.nodes.iter().map(|n| n.x).collect::<Vec<_>>());
        assert_eq!(g.edges.iter().filter(|e| e.rev).count(), 1);
        for e in &g.edges { assert!(e.pts.len() >= 2); }
    }

    #[test]
    fn long_edges_get_dummy_nodes_and_no_box_overlaps() {
        // 0 -> 1 -> 2 -> 3 and a long edge 0 -> 3
        let mut g = mk(4, &[(0, 1), (1, 2), (2, 3), (0, 3)]);
        layout(&mut g);
        assert_eq!(g.stats.dummies, 2, "the long edge spans three layers");
        for i in 0..4 { for j in i + 1..4 {
            let (a, b) = (&g.nodes[i], &g.nodes[j]);
            let overlap = a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
            assert!(!overlap, "boxes {i} and {j} overlap");
        } }
    }

    #[test]
    fn an_edge_over_many_layers_is_long_and_a_short_one_is_not() {
        // a chain of 7 boxes and a wire from the first to the last (6 layers): long; the chain edges: not
        let chain: Vec<(usize, usize)> = (0..6).map(|i| (i, i + 1)).collect();
        let mut edges = chain.clone();
        edges.push((0, 6));
        let mut g = mk(7, &edges);
        layout(&mut g);
        let long: Vec<&Edge> = g.edges.iter().filter(|e| e.long).collect();
        assert_eq!(long.len(), 1, "{:?}", g.edges.iter().map(|e| (e.from, e.to, e.span, e.long)).collect::<Vec<_>>());
        assert_eq!((long[0].from, long[0].to, long[0].span), (0, 6, 6));
        assert_eq!(g.stats.long_edges, 1);
        assert!(g.edges.iter().filter(|e| !e.long).all(|e| e.span == 1));
        // a graph with fewer layers than LONG_SPAN has no long edge unless the route is long
        let mut s = mk(3, &[(0, 1), (1, 2), (0, 2)]);
        layout(&mut s);
        assert_eq!(s.stats.long_edges, 0);
    }

    #[test]
    fn stubs_are_the_first_and_the_last_piece_of_a_route() {
        let pts = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (300.0, 50.0)];
        assert!((path_len(&pts) - 350.0).abs() < 1e-3);
        let (head, tail) = stub_pts(&pts, 46.0);
        assert_eq!(head.first().copied(), Some((0.0, 0.0)));
        assert_eq!(head.last().copied(), Some((46.0, 0.0)), "46 along the first segment");
        assert_eq!(tail.last().copied(), Some((300.0, 50.0)));
        assert_eq!(tail.first().copied(), Some((254.0, 50.0)), "46 before the end");
        // a stub that turns a corner follows the route
        let (h2, _) = stub_pts(&pts, 120.0);
        assert_eq!(h2.last().copied(), Some((100.0, 20.0)));
        assert!((path_len(&h2) - 120.0).abs() < 1e-3);
        // a route shorter than the stub is whole
        let (h3, t3) = stub_pts(&[(0.0, 0.0), (10.0, 0.0)], 46.0);
        assert_eq!((h3.len(), t3.len()), (2, 2));
    }

    #[test]
    fn a_long_wire_is_two_stubs_with_the_net_name_in_the_svg_and_a_whole_wire_with_show_all() {
        let mut edges: Vec<(usize, usize)> = (0..6).map(|i| (i, i + 1)).collect();
        edges.push((0, 6));
        let mut g = mk(7, &edges);
        for e in g.edges.iter_mut() { e.name = "bus_x".into(); e.bits = 8; }
        layout(&mut g);
        let all = to_svg(&g, &SvgStyle::default());
        let stubbed = to_svg_view(&g, &SvgStyle::default(), &ViewOpts { show_all_wires: false });
        let paths = |s: &str| s.matches("<path d=\"M").count();
        assert!(paths(&stubbed) > paths(&all), "the long wire is two paths (and an arrowhead) instead of one: {} vs {}", paths(&stubbed), paths(&all));
        assert!(stubbed.matches("&#8594;").count() == 2 && stubbed.contains("bus_x &#8594;"), "a chip at each end names the net");
        assert!(!all.contains("&#8594;"), "with every wire shown there are no chips");
        assert_eq!(to_svg_view(&g, &SvgStyle::default(), &ViewOpts { show_all_wires: true }), all, "show_all_wires is the old output");
        for svg in [&all, &stubbed] { assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>")); }
    }

    #[test]
    fn ordering_removes_a_crossing_that_the_first_order_has() {
        // two sources, two sinks, wired crosswise: the barycenter order makes it crossing-free
        let mut g = mk(4, &[(0, 3), (1, 2)]);
        layout(&mut g);
        assert_eq!(g.stats.crossings, 0);
        // a real crossing stays: K2,2
        let mut k = mk(4, &[(0, 2), (0, 3), (1, 2), (1, 3)]);
        layout(&mut k);
        assert_eq!(k.stats.crossings, 1);
    }

    #[test]
    fn edges_between_the_same_two_boxes_are_one_bus() {
        let nl = parse_netlist(HIER, &["hier.v".to_string()]).unwrap();
        let g = build(&nl, "hier_top", &Opts::default()).unwrap();
        // u_add -> u_reg carries `s`, 4 bits, as one edge
        let add = g.nodes.iter().find(|n| n.label == "u_add").unwrap().id;
        let reg = g.nodes.iter().find(|n| n.label == "u_reg").unwrap().id;
        let e: Vec<&Edge> = g.edges.iter().filter(|e| e.from == add && e.to == reg).collect();
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].bits, e[0].name.as_str()), (4, "s"));
    }

    #[test]
    fn svg_is_well_formed_and_escapes_names() {
        let nl = parse_netlist(MINI, &mini_docs()).unwrap();
        let g = build(&nl, "mini_board_top", &Opts::default()).unwrap();
        let svg = to_svg(&g, &SvgStyle::default());
        assert!(svg.starts_with("<svg ") && svg.trim_end().ends_with("</svg>"));
        // every opened tag with content is closed: count <text> against </text>, <title> against </title>
        for (o, c) in [("<text", "</text>"), ("<title>", "</title>")] { assert_eq!(svg.matches(o).count(), svg.matches(c).count(), "{o}"); }
        assert!(!svg.contains("NaN") && !svg.contains("inf"), "no non-finite coordinate");
        let mut h = mk(1, &[]);
        h.nodes[0].label = "a<b>&\"c\"".into();
        layout(&mut h);
        let s = to_svg(&h, &SvgStyle::default());
        assert!(s.contains("a&lt;b&gt;&amp;&quot;c&quot;") && !s.contains("a<b>"));
    }

    const MINI_HIER: &str = include_str!("../tests/fixtures/schem/mini-cpu-hier.json");
    const TWO_HIER: &str = include_str!("../tests/fixtures/schem/twoinst-hier.json");
    const TWO_FLAT: &str = include_str!("../tests/fixtures/schem/twoinst-flat.json");

    fn mkcell(name: &str, ty: &str, src: &str) -> Cell { Cell { name: name.into(), ty: ty.into(), src: parse_src(src, &[]), conns: vec![], params: Default::default() } }

    #[test]
    fn src_keeps_the_enclosing_range_of_the_same_file() {
        let s = parse_src("f.v:10.3-10.9|f.v:5.2-30.9|g.v:1.1-99.9", &[]).unwrap();
        assert_eq!((s.line, s.end_line, s.outer_line, s.outer_end), (10, 10, 5, 30), "the widest range of the same file that contains the first; another file's range does not count");
        let t = parse_src("f.v:10.3-12.9", &[]).unwrap();
        assert_eq!((t.outer_line, t.outer_end), (10, 12), "no enclosing range: the first range itself");
        let u = parse_src("f.v:10.3-10.9|f.v:20.1-40.1", &[]).unwrap();
        assert_eq!((u.outer_line, u.outer_end), (10, 10), "a range that does not contain the first is not its construct");
    }

    #[test]
    fn clusters_follow_the_enclosing_construct_and_merge_close_statements() {
        let mut m = Module::default();
        m.cells = vec![
            mkcell("a", "$mux", "f.v:10.1-10.9|f.v:5.2-30.9"),   // a statement in an always block 5-30
            mkcell("b", "$eq", "f.v:20.1-20.5|f.v:5.2-30.9"),    // another statement of the same block
            mkcell("c", "$add", "f.v:40.1-40.9"),                // two assigns, one line apart
            mkcell("d", "$and", "f.v:42.1-42.9"),
            mkcell("e", "$or", "f.v:60.1-60.9"),                 // far away: its own cluster
            mkcell("f", "$or", "g.v:1.1-1.5"),                   // other file
            mkcell("g", "$adff", "f.v:8.1-9.4|f.v:5.2-30.9"),    // nested range: joins the block
        ];
        let drawn: Vec<usize> = (0..m.cells.len()).collect();
        let c = cluster_ranges(&m, &drawn);
        assert_eq!((c[&0], c[&1], c[&6]), ((5, 30), (5, 30), (5, 30)));
        assert_eq!((c[&2], c[&3]), ((40, 42), (40, 42)), "neighbouring small statements are one cluster");
        assert_eq!(c[&4], (60, 60));
        assert_eq!(c[&5], (1, 1));
        // the merged cluster never grows beyond CLUSTER_MAXSPAN lines
        let mut far = Module::default();
        for k in 0..10u32 { far.cells.push(mkcell(&format!("x{k}"), "$and", &format!("f.v:{}.1-{}.5", 100 + k * 2, 100 + k * 2))); }
        let drawn: Vec<usize> = (0..far.cells.len()).collect();
        let c = cluster_ranges(&far, &drawn);
        let spans: BTreeSet<(u32, u32)> = c.values().copied().collect();
        assert!(spans.len() >= 2 && spans.iter().all(|s| s.1 - s.0 <= CLUSTER_MAXSPAN), "{spans:?}");
    }

    #[test]
    fn cluster_level_is_between_files_and_lines_and_opens_to_lines() {
        let nl = parse_netlist(MINI, &mini_docs()).unwrap();
        let o = |d: Detail| Opts { detail: d, split_instances: false, ..Default::default() };
        let lines = build(&nl, "mini_board_top", &o(Detail::Lines)).unwrap();
        let clus = build(&nl, "mini_board_top", &o(Detail::Clusters)).unwrap();
        let files = build(&nl, "mini_board_top", &o(Detail::Modules)).unwrap();
        eprintln!("MINI-CPU flat: lines {} clusters {} files {}", lines.stats.boxes, clus.stats.boxes, files.stats.boxes);
        assert!(clus.stats.boxes < lines.stats.boxes && clus.stats.boxes >= files.stats.boxes, "lines {} clusters {} files {}", lines.stats.boxes, clus.stats.boxes, files.stats.boxes);
        // Auto: more than 40 line boxes, few enough clusters: clusters
        assert_eq!(build(&nl, "mini_board_top", &Opts { split_instances: false, ..Default::default() }).unwrap().detail, Detail::Clusters);
        // the controller's big block is one cluster that can be opened to its lines
        let big = clus.nodes.iter().filter(|n| n.expand_cluster.is_some()).max_by_key(|n| n.cells).expect("a cluster with several lines");
        assert!(big.label.starts_with("mini_ctrl.sv:") || big.label.starts_with("mini_cpu.sv:"), "{}", big.label);
        let mut ex = o(Detail::Clusters);
        ex.expanded_clusters.insert(big.expand_cluster.clone().unwrap());
        let opened = build(&nl, "mini_board_top", &ex).unwrap();
        assert!(opened.stats.boxes > clus.stats.boxes && opened.stats.boxes < lines.stats.boxes + 1);
        assert!(!opened.nodes.iter().any(|n| n.label == big.label));
        // a file opened from the module level shows clusters, and a cluster of it shows lines
        let mut f = o(Detail::Modules);
        f.expanded.insert("mini_ctrl.sv".into());
        let fc = build(&nl, "mini_board_top", &f).unwrap();
        let first = fc.nodes.iter().find(|n| n.expand_cluster.is_some() && n.label.starts_with("mini_ctrl.sv:")).expect("a cluster of the file");
        f.expanded_clusters.insert(first.expand_cluster.clone().unwrap());
        assert!(build(&nl, "mini_board_top", &f).unwrap().stats.boxes > fc.stats.boxes);
    }

    /// The structure measured in the Hazard3 decoder (GS-6v notes): thousands of `$eq` cells of ONE `case` (first range: the case item, second: the
    /// block 376-521) and a few statements around it: the cluster level makes tens of boxes of 149 line boxes.
    #[test]
    fn a_big_case_block_is_one_cluster_not_a_hundred_line_boxes() {
        let mut m = Module { name: "dec".into(), top: true, ..Default::default() };
        for k in 0..3000u32 { m.cells.push(mkcell(&format!("$procmux$1_CMP{k}"), "$eq", &format!("d.v:{}.5-{}.5|d.v:376.2-521.9", 380 + (k % 120), 380 + (k % 120)))); }
        for k in 0..40u32 { m.cells.push(mkcell(&format!("$logic_and$d.v:{}${k}", 100 + k * 3), "$logic_and", &format!("d.v:{}.1-{}.9", 100 + k * 3, 100 + k * 3))); }
        m.cells.push(mkcell("$procdff$9", "$adff", "d.v:206.1-227.4"));
        let nl = Netlist { modules: vec![m] };
        let o = |d: Detail| Opts { detail: d, ..Default::default() };
        let lines = build(&nl, "dec", &o(Detail::Lines)).unwrap();
        let clus = build(&nl, "dec", &o(Detail::Clusters)).unwrap();
        eprintln!("decode-like: lines {} clusters {}", lines.stats.boxes, clus.stats.boxes);
        assert!(lines.stats.boxes > 150 && clus.stats.boxes <= 60, "lines {} clusters {}", lines.stats.boxes, clus.stats.boxes);
        let block = clus.nodes.iter().find(|n| n.label == "d.v:376-521").expect("the case block");
        assert_eq!(block.cells, 3000);
        assert!(block.expand_cluster.is_some());
    }

    #[test]
    fn focus_keeps_the_cone_of_a_box_to_the_chosen_depth() {
        // 0 -> 1 -> 2 -> 3 -> 4, a side feeder 5 -> 3, and a side reader 1 -> 6
        let mut g = mk(7, &[(0, 1), (1, 2), (2, 3), (3, 4), (5, 3), (1, 6)]);
        layout(&mut g);
        let (a, map) = focus(&g, &[2], 1);
        assert_eq!(map, vec![1, 2, 3], "one level in and out of box 2");
        assert_eq!((a.stats.boxes, a.stats.edges), (3, 2));
        let (b, map) = focus(&g, &[2], 2);
        assert_eq!(map, vec![0, 1, 2, 3, 4], "two levels: 5 feeds 3 and 6 is read by 1, neither is on a path through box 2");
        assert_eq!(b.stats.edges, 4);
        for nd in &b.nodes { assert!(nd.w > 0.0 && nd.h > 0.0, "the sub graph is laid out again"); }
        assert!(b.edges.iter().all(|e| e.pts.len() >= 2 && e.from < b.nodes.len() && e.to < b.nodes.len()));
        // from the two ends of a net: both boxes are seeds
        let (c, map) = focus(&g, &[1, 2], 1);
        assert_eq!(map, vec![0, 1, 2, 3, 6]);
        assert_eq!(c.nodes.iter().map(|x| x.id).collect::<Vec<_>>(), (0..5).collect::<Vec<_>>(), "ids are renumbered");
        // a cycle does not loop forever, a seed outside the graph is ignored, depth 0 is the seed alone
        let mut cy = mk(3, &[(0, 1), (1, 2), (2, 0)]);
        layout(&mut cy);
        assert_eq!(focus(&cy, &[0], 5).1, vec![0, 1, 2]);
        assert_eq!(focus(&g, &[99], 2).1.len(), 0);
        assert_eq!(focus(&g, &[2], 0).1, vec![2]);
    }

    #[test]
    fn kept_hierarchy_gives_one_module_per_instance_and_one_box_per_instance() {
        // `read_slang --keep-hierarchy` [M gs6v/NOTES.md]: the four synchronisers are four modules and four instance boxes
        let nl = parse_netlist(MINI_HIER, &mini_docs()).unwrap();
        assert_eq!(nl.modules.len(), 12);
        let top = nl.top("mini_board_top").unwrap().name.clone();
        let g = build(&nl, &top, &Opts::default()).unwrap();
        let inst: Vec<(&str, &str)> = g.nodes.iter().filter_map(|n| match &n.kind { NodeKind::Instance(t) => Some((n.label.as_str(), t.as_str())), _ => None }).collect();
        eprintln!("hierarchical MINI-CPU top: {} boxes {:?}", g.stats.boxes, inst);
        let syncs: Vec<&&str> = inst.iter().filter(|x| x.1 == "mini_sync").map(|x| &x.0).collect();
        assert_eq!(syncs.len(), 4, "{inst:?}");
        assert!(inst.contains(&("u_cpu", "mini_cpu")) && inst.contains(&("u_deb", "mini_debounce")) && inst.contains(&("u_ce", "mini_ce_gen")), "{inst:?}");
        assert!(g.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Instance(_))).all(|n| n.descend.is_some()), "every instance can be opened");
        assert_eq!(g.detail, Detail::Lines, "a small top module: lines (which are the instances)");
        // opening the CPU shows its own instances
        let cpu = g.nodes.iter().find(|n| n.label == "u_cpu").and_then(|n| n.descend.clone()).unwrap();
        let sub = build(&nl, &cpu, &Opts::default()).unwrap();
        assert!(sub.nodes.iter().any(|n| n.label == "u_alu") && sub.nodes.iter().any(|n| n.label == "u_ctrl"));
        assert_eq!(short_type("mini_cpu$mini_board_top.u_cpu"), "mini_cpu");
        // two instances of ONE module are two boxes
        let t = parse_netlist(TWO_HIER, &["twoinst.sv".to_string()]).unwrap();
        let tg = build(&t, "twoinst", &Opts::default()).unwrap();
        assert_eq!(tg.nodes.iter().filter(|n| n.sub == vec!["counter".to_string()]).count(), 2);
    }

    #[test]
    fn instances_are_recovered_from_net_names_of_a_flat_design() {
        // flat read_slang output: the two counters have the same source lines, only the net names (`u_a.q`, `u_b.q`) tell them apart
        let t = parse_netlist(TWO_FLAT, &["twoinst.sv".to_string()]).unwrap();
        let m = t.top("twoinst").unwrap();
        let drawn: Vec<usize> = (0..m.cells.len()).collect();
        let rec = recover_instances(m, &drawn);
        let insts: BTreeSet<&str> = rec.values().map(|s| s.as_str()).collect();
        eprintln!("recovered: {insts:?}");
        assert!(insts.contains("u_a") && insts.contains("u_b"), "{insts:?}");
        let on = build(&t, "twoinst", &Opts { detail: Detail::Lines, ..Default::default() }).unwrap();
        let off = build(&t, "twoinst", &Opts { detail: Detail::Lines, split_instances: false, ..Default::default() }).unwrap();
        assert!(on.nodes.iter().any(|n| n.label.starts_with("u_a: ")) && on.nodes.iter().any(|n| n.label.starts_with("u_b: ")), "{:?}", on.nodes.iter().map(|n| &n.label).collect::<Vec<_>>());
        assert!(on.stats.boxes > off.stats.boxes, "{} against {}", on.stats.boxes, off.stats.boxes);
        // the flat MINI-CPU: instances of the hierarchy come back (the four synchronisers apart)
        let nl = parse_netlist(MINI, &mini_docs()).unwrap();
        let fm = nl.top("mini_board_top").unwrap();
        let drawn: Vec<usize> = (0..fm.cells.len()).filter(|&i| kind_of(&fm.cells[i].ty).1 != Cat::Skip).collect();
        let r = recover_instances(fm, &drawn);
        let set: BTreeSet<&str> = r.values().map(|s| s.as_str()).collect();
        eprintln!("MINI-CPU flat: {} of {} cells labelled, instances {set:?}", r.len(), drawn.len());
        for want in ["u_cpu", "u_ce", "u_deb"] { assert!(set.contains(want), "{want} in {set:?}"); }
        assert!(set.iter().filter(|s| s.starts_with("u_s_")).count() >= 3, "{set:?}");
    }

    #[test]
    fn ports_with_a_common_prefix_become_one_node() {
        let mut m = Module { name: "p".into(), top: true, ..Default::default() };
        for (i, n) in ["bus_a", "bus_b", "bus_c", "bus_d", "clk", "rst_n", "dbg_x"].iter().enumerate() {
            m.ports.push(Port { name: n.to_string(), dir: if i % 2 == 0 { Dir::In } else { Dir::Out }, bits: vec![i as Bit + 10] });
        }
        // directions: bus_a In, bus_b Out, bus_c In, bus_d Out: two per direction, below 4: nothing is grouped at the default threshold
        let nl = Netlist { modules: vec![m.clone()] };
        assert_eq!(build(&nl, "p", &Opts::default()).unwrap().stats.ports, 7);
        let mut m2 = m;
        for p in m2.ports.iter_mut().filter(|p| p.name.starts_with("bus_")) { p.dir = Dir::In; }
        let nl2 = Netlist { modules: vec![m2] };
        let g = build(&nl2, "p", &Opts::default()).unwrap();
        assert_eq!(g.stats.ports, 4, "bus_* is one node: {:?}", g.nodes.iter().map(|n| &n.label).collect::<Vec<_>>());
        let grp = g.nodes.iter().find(|n| n.label == "bus_*").unwrap();
        assert!(grp.sub[0].starts_with("4 ports, 4 bits") && grp.sub[1].contains("bus_a"));
        assert_eq!(build(&nl2, "p", &Opts { group_ports: 0, ..Default::default() }).unwrap().stats.ports, 7);
    }

    #[test]
    fn net_labels_name_buses_slices_and_single_bits() {
        let mut m = Module::default();
        m.netnames.insert("acc".into(), vec![10, 11, 12, 13]);
        m.netnames.insert("u_cpu.acc".into(), vec![10, 11, 12, 13]);
        m.netnames.insert("clk".into(), vec![2]);
        let n = Names::new(&m);
        assert_eq!(n.label(&[10, 11, 12, 13].into_iter().collect()), "acc");
        assert_eq!(n.label(&[10, 11].into_iter().collect()), "acc[1:0]");
        assert_eq!(n.label(&[12].into_iter().collect()), "acc[2]");
        assert_eq!(n.label(&[2].into_iter().collect()), "clk");
    }
}

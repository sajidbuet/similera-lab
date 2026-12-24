// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-18 slice a, step S1 (spec 43 section 7.1; report 56): the schematic document `.simsch` (own JSON, format 1), the primitive library with its pin
// geometry, connectivity derived from the drawing, the electrical rule check (ERC, ids SCH-001 to SCH-008), the structural Verilog-2005 export and
// a reader of exactly that export, so that `read_export(export(doc))` gives back `analyse(doc).netlist` (the round-trip check of report 56 3.1).
// No GUI types. The GUI draws its own symbols from the pin table here; nothing is taken from any vendor library or file format (report 56 section 5).
//
// Connectivity rules: a pin, a port, a wire vertex and a label anchor are points on an integer grid. Items on the same point connect. A wire
// segment connects every such point that lies on it (ends included), so a wire end or corner on another wire is a T junction, while two segments
// that only cross do not connect. Labels and ports with the same name connect wherever they are. Names: `x` (one bit), `d[3:0]` (a bus, ranges
// end at bit 0), `d[2]` (a tap: bit 2 of bus `d`).
use crate::fsx::PathExt as _;
use crate::messages::Sev;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const FORMAT: u64 = 1;
pub const KIND: &str = "similera-schematic";
pub const EXT: &str = "simsch";

/// The ERC ids (explanations in `explanations.md`).
pub const SCH_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("SCH-001", "unconnected", Sev::Warning, "a part output or an input port is connected to nothing"),
    ("SCH-002", "multi-driver", Sev::Error, "a net is driven by more than one output, input port or constant"),
    ("SCH-003", "input-floating", Sev::Error, "an input pin or an output port is on a net that nothing drives"),
    ("SCH-004", "width-mismatch", Sev::Error, "bus widths do not agree (a bus on a one-bit pin, a tap outside its bus, two widths for one bus)"),
    ("SCH-005", "name-invalid", Sev::Error, "a name or id is not a legal Verilog identifier, is a keyword, or is used twice"),
    ("SCH-006", "net-two-names", Sev::Error, "one net carries two different names"),
    ("SCH-007", "label-unattached", Sev::Warning, "a net label does not sit on a wire or a pin"),
    ("SCH-008", "file-invalid", Sev::Error, "the schematic file cannot be read"),
];

// ------------------------------------------------------------------------------------------------------------------ primitives

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Prim { And, Or, Nand, Nor, Xor, Xnor, Not, Buf, Dff, Mux2, Vcc, Gnd, Mux4, Tff, Tbuf, Inst }

impl Prim {
    pub const ALL: [Prim; 15] = [Prim::And, Prim::Or, Prim::Nand, Prim::Nor, Prim::Xor, Prim::Xnor, Prim::Not, Prim::Buf, Prim::Tbuf, Prim::Dff, Prim::Tff, Prim::Mux2, Prim::Mux4, Prim::Vcc, Prim::Gnd];
    /// Name in the file and, for the gates, the Verilog gate primitive (the tristate buffer is `bufif1`).
    pub fn name(self) -> &'static str {
        match self { Prim::And => "and", Prim::Or => "or", Prim::Nand => "nand", Prim::Nor => "nor", Prim::Xor => "xor", Prim::Xnor => "xnor", Prim::Not => "not", Prim::Buf => "buf", Prim::Tbuf => "bufif1", Prim::Dff => "dff", Prim::Tff => "tff", Prim::Mux2 => "mux2", Prim::Mux4 => "mux4", Prim::Vcc => "vcc", Prim::Gnd => "gnd", Prim::Inst => "inst" }
    }
    /// A primitive by its file name; `inst` (a module block, not in the fixed library) included.
    pub fn parse(s: &str) -> Option<Prim> { Prim::ALL.iter().copied().chain([Prim::Inst]).find(|p| p.name() == s) }
    /// Library title (own wording).
    pub fn title(self) -> &'static str {
        match self { Prim::And => "AND gate", Prim::Or => "OR gate", Prim::Nand => "NAND gate", Prim::Nor => "NOR gate", Prim::Xor => "XOR gate", Prim::Xnor => "XNOR gate", Prim::Not => "Inverter", Prim::Buf => "Buffer", Prim::Tbuf => "Tristate buffer (enable high)", Prim::Dff => "D flip-flop (enable, synchronous reset)", Prim::Tff => "T flip-flop (synchronous reset)", Prim::Mux2 => "2:1 multiplexer", Prim::Mux4 => "4:1 multiplexer", Prim::Vcc => "Logic 1 (VCC)", Prim::Gnd => "Logic 0 (GND)", Prim::Inst => "Module block" }
    }
    pub fn multi_input(self) -> bool { matches!(self, Prim::And | Prim::Or | Prim::Nand | Prim::Nor | Prim::Xor | Prim::Xnor) }
    /// Exported as a Verilog gate primitive instance (`and U1 (y, a, b);`).
    pub fn is_gate(self) -> bool { self.multi_input() || matches!(self, Prim::Not | Prim::Buf | Prim::Tbuf) }
    /// A flip-flop: its output is a `reg` with a start value (`init`).
    pub fn is_ff(self) -> bool { matches!(self, Prim::Dff | Prim::Tff) }
}

/// A pin: name, direction, whether it may stay unconnected, place in the part's own coordinates, and width (more than 1 only on a module block).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinDef { pub name: String, pub out: bool, pub optional: bool, pub dx: i32, pub dy: i32, pub width: u32 }

/// One port of a module used as a block (GS-18 polish): its name, direction and width, copied from the module's source when the block is placed and
/// kept in the `.simsch`, so the drawing does not change when the source does (the editor offers to update it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockPin { pub name: String, pub out: bool, pub width: u32 }

/// A module of the project drawn as a box: inputs on the left, outputs on the right, in source order.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Block { pub module: String, pub pins: Vec<BlockPin> }

impl BlockPin {
    /// The pin's text on the box: `a`, or `d[3:0]` for a bus.
    pub fn label(&self) -> String { if self.width > 1 { format!("{}[{}:0]", self.name, self.width - 1) } else { self.name.clone() } }
}

impl Block {
    /// Width and height in grid units: one row of 2 units per pin on the longer side; wide enough for the longest input and output text side by side
    /// (about 0.6 grid units a character at the drawing's text size).
    pub fn size(&self) -> (i32, i32) {
        let side = |out: bool| self.pins.iter().filter(move |p| p.out == out);
        let rows = side(false).count().max(side(true).count()).max(1) as i32;
        let li = side(false).map(|p| p.label().len()).max().unwrap_or(0);
        let lo = side(true).map(|p| p.label().len()).max().unwrap_or(0);
        let text = ((li + lo) as f32 * 0.6).ceil() as i32 + 2;
        (text.max(self.module.len() as i32 * 6 / 10 + 1).max(4) + 2, 2 * rows)
    }
    /// The pins in their places: inputs at x = 0, outputs at the right edge, on the odd rows from the top. An unconnected output is allowed (an unused
    /// carry out); an unconnected input is not (it would float).
    pub fn pin_defs(&self) -> Vec<PinDef> {
        let (w, _) = self.size();
        let (mut ki, mut ko) = (0, 0);
        self.pins.iter().map(|p| {
            let k = if p.out { ko += 1; ko - 1 } else { ki += 1; ki - 1 };
            PinDef { name: p.name.clone(), out: p.out, optional: p.out, dx: if p.out { w } else { 0 }, dy: 2 * k + 1, width: p.width.max(1) }
        }).collect()
    }
}

pub const MIN_INPUTS: u8 = 2;
pub const MAX_INPUTS: u8 = 4;
const GATE_IN: [&str; 4] = ["a", "b", "c", "d"];

/// Pins of a primitive in its own coordinates (grid units, y down), output first (the order of a Verilog gate's terminals). Optional pins (the
/// flip-flop's `en` and `rst`) may stay unconnected: `en` then counts as 1 and `rst` as 0.
pub fn pin_defs(p: Prim, inputs: u8) -> Vec<PinDef> {
    let pd = |name: &str, out, optional, dx, dy| PinDef { name: name.into(), out, optional, dx, dy, width: 1 };
    match p {
        _ if p.multi_input() => {
            let n = inputs.clamp(MIN_INPUTS, MAX_INPUTS) as i32;
            let mut v = vec![pd("y", true, false, 6, n)];
            for i in 0..n { v.push(pd(GATE_IN[i as usize], false, false, 0, 2 * i + 1)); }
            v
        }
        Prim::Not | Prim::Buf => vec![pd("y", true, false, 4, 1), pd("a", false, false, 0, 1)],
        Prim::Dff => vec![pd("q", true, false, 6, 1), pd("d", false, false, 0, 1), pd("en", false, true, 0, 3), pd("clk", false, false, 0, 5), pd("rst", false, true, 0, 7)],
        Prim::Tbuf => vec![pd("y", true, false, 4, 1), pd("a", false, false, 0, 1), pd("en", false, false, 2, 3)],
        Prim::Tff => vec![pd("q", true, false, 6, 1), pd("t", false, false, 0, 1), pd("clk", false, false, 0, 3), pd("rst", false, true, 0, 5)],
        Prim::Mux2 => vec![pd("y", true, false, 4, 2), pd("i0", false, false, 0, 1), pd("i1", false, false, 0, 3), pd("s", false, false, 2, 5)],
        // 4:1: data in on the left (i0 at the top), select bits on the bottom edge (s1 the high bit, left of s0)
        Prim::Mux4 => vec![pd("y", true, false, 5, 4), pd("i0", false, false, 0, 1), pd("i1", false, false, 0, 3), pd("i2", false, false, 0, 5), pd("i3", false, false, 0, 7), pd("s0", false, false, 3, 9), pd("s1", false, false, 2, 9)],
        _ => vec![pd("y", true, false, 0, 0)],
    }
}

/// Body rectangle `(x0, y0, x1, y1)` of a primitive in its own coordinates (for hit testing and drawing).
pub fn body(p: Prim, inputs: u8) -> (i32, i32, i32, i32) {
    match p {
        _ if p.multi_input() => (0, 0, 6, 2 * inputs.clamp(MIN_INPUTS, MAX_INPUTS) as i32),
        Prim::Not | Prim::Buf => (0, 0, 4, 2),
        Prim::Dff => (0, 0, 6, 8),
        Prim::Tff => (0, 0, 6, 6),
        Prim::Tbuf => (0, 0, 4, 3),
        Prim::Mux2 => (0, 0, 4, 5),
        Prim::Mux4 => (0, 0, 5, 9),
        Prim::Vcc => (-1, -2, 1, 0),
        _ => (-1, 0, 1, 2),
    }
}

/// A local point after flip (mirror in x) and `rot` quarter turns clockwise on screen (y down).
pub fn xform(dx: i32, dy: i32, rot: u8, flip: bool) -> (i32, i32) {
    let (mut x, mut y) = (if flip { -dx } else { dx }, dy);
    for _ in 0..(rot % 4) { let t = x; x = -y; y = t; }
    (x, y)
}

// ------------------------------------------------------------------------------------------------------------------ the document

/// Keys of an object that this version does not interpret: kept in file order of the reader (sorted) and written back.
pub type Extra = Vec<(String, Value)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Part { pub id: String, pub prim: Prim, pub inputs: u8, pub init: u8, pub x: i32, pub y: i32, pub rot: u8, pub flip: bool, pub block: Option<Block>, pub extra: Extra }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir { Input, Output }

#[derive(Clone, Debug, PartialEq)]
pub struct Port { pub id: String, pub name: String, pub dir: Dir, pub width: u32, pub x: i32, pub y: i32, pub rot: u8, pub extra: Extra }

#[derive(Clone, Debug, PartialEq)]
/// A wire or (`bus`) a bus line. A plain wire that ends on a bus does not join it: its own label says which lines of the bus it carries.
pub struct Wire { pub pts: Vec<(i32, i32)>, pub bus: bool, pub extra: Extra }

#[derive(Clone, Debug, PartialEq)]
pub struct Label { pub net: String, pub x: i32, pub y: i32, pub extra: Extra }

#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub text: String, pub x: i32, pub y: i32, pub extra: Extra }

#[derive(Clone, Debug, PartialEq)]
pub struct Doc { pub module: String, pub grid: u32, pub parts: Vec<Part>, pub ports: Vec<Port>, pub wires: Vec<Wire>, pub labels: Vec<Label>, pub notes: Vec<Note>, pub extra: Extra }

impl Part {
    pub fn new(id: &str, prim: Prim, x: i32, y: i32) -> Part { Part { id: id.into(), prim, inputs: 2, init: 0, x, y, rot: 0, flip: false, block: None, extra: vec![] } }
    /// A block of a module of the project.
    pub fn new_block(id: &str, b: Block, x: i32, y: i32) -> Part { Part { block: Some(b), ..Part::new(id, Prim::Inst, x, y) } }
    pub fn pin_defs(&self) -> Vec<PinDef> {
        match (&self.block, self.prim) { (Some(b), Prim::Inst) => b.pin_defs(), (None, Prim::Inst) => vec![], _ => pin_defs(self.prim, self.inputs) }
    }
    /// Body rectangle in the part's own coordinates.
    pub fn body(&self) -> (i32, i32, i32, i32) {
        match (&self.block, self.prim) { (Some(b), Prim::Inst) => { let (w, h) = b.size(); (0, 0, w, h) } _ => body(self.prim, self.inputs) }
    }
    /// Absolute grid position of each pin.
    pub fn pins(&self) -> Vec<(PinDef, (i32, i32))> {
        self.pin_defs().into_iter().map(|p| { let (x, y) = xform(p.dx, p.dy, self.rot, self.flip); (p, (self.x + x, self.y + y)) }).collect()
    }
}

impl Port {
    pub fn new(id: &str, name: &str, dir: Dir, x: i32, y: i32) -> Port { Port { id: id.into(), name: name.into(), dir, width: 1, x, y, rot: 0, extra: vec![] } }
    /// The connection point: the tip of an input flag (3 units right of its place), the back of an output flag (its place).
    pub fn pin(&self) -> (i32, i32) {
        let (x, y) = xform(if self.dir == Dir::Input { 3 } else { 0 }, 0, self.rot, false);
        (self.x + x, self.y + y)
    }
}

impl Doc {
    pub fn new(module: &str) -> Doc { Doc { module: module.into(), grid: 10, parts: vec![], ports: vec![], wires: vec![], labels: vec![], notes: vec![], extra: vec![] } }
    pub fn wire(&mut self, pts: &[(i32, i32)]) { self.wires.push(Wire { pts: pts.to_vec(), bus: false, extra: vec![] }); }
    pub fn bus(&mut self, pts: &[(i32, i32)]) { self.wires.push(Wire { pts: pts.to_vec(), bus: true, extra: vec![] }); }
    pub fn label(&mut self, net: &str, x: i32, y: i32) { self.labels.push(Label { net: net.into(), x, y, extra: vec![] }); }
}

/// Sort key that puts `U2` before `U10`.
pub fn nat_key(s: &str) -> (String, u64, String) {
    let stem = s.trim_end_matches(|c: char| c.is_ascii_digit());
    (stem.to_string(), s[stem.len()..].parse().unwrap_or(0), s.to_string())
}

// ---- reading

fn obj<'a>(v: &'a Value, what: &str) -> Result<&'a Map<String, Value>, String> { v.as_object().ok_or_else(|| format!("{what}: not a JSON object")) }

fn req_i32(o: &Map<String, Value>, k: &str, what: &str) -> Result<i32, String> {
    let v = o.get(k).ok_or_else(|| format!("{what}: `{k}` is missing"))?;
    v.as_i64().filter(|x| i32::try_from(*x).is_ok()).map(|x| x as i32).ok_or_else(|| format!("{what}: `{k}` is not a whole number"))
}

fn opt_i64(o: &Map<String, Value>, k: &str, default: i64, what: &str) -> Result<i64, String> {
    match o.get(k) { None => Ok(default), Some(v) => v.as_i64().ok_or_else(|| format!("{what}: `{k}` is not a whole number")) }
}

fn req_str(o: &Map<String, Value>, k: &str, what: &str) -> Result<String, String> {
    o.get(k).and_then(|v| v.as_str()).map(|s| s.to_string()).ok_or_else(|| format!("{what}: `{k}` is missing or not text"))
}

fn extra_of(o: &Map<String, Value>, known: &[&str]) -> Extra { o.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect() }

fn list<'a>(o: &'a Map<String, Value>, k: &str) -> Result<&'a [Value], String> {
    match o.get(k) { None => Ok(&[]), Some(v) => v.as_array().map(|a| a.as_slice()).ok_or_else(|| format!("`{k}` is not a list")) }
}

fn point(v: &Value, what: &str) -> Result<(i32, i32), String> {
    let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| format!("{what}: a point is [x, y]"))?;
    let c = |x: &Value| x.as_i64().filter(|x| i32::try_from(*x).is_ok()).map(|x| x as i32).ok_or_else(|| format!("{what}: a coordinate is not a whole number"));
    Ok((c(&a[0])?, c(&a[1])?))
}

/// Reads a `.simsch` text. Errors are one line, for SCH-008.
pub fn parse(text: &str) -> Result<Doc, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let o = obj(&v, "file")?;
    match o.get("format").and_then(|f| f.as_u64()) {
        None => return Err("`format` is missing".into()),
        Some(f) if f > FORMAT => return Err(format!("format {f} was written by a newer version (this version reads format {FORMAT})")),
        Some(f) if f != FORMAT => return Err(format!("unknown format {f}")),
        _ => {}
    }
    if o.get("kind").and_then(|k| k.as_str()) != Some(KIND) { return Err(format!("`kind` is not \"{KIND}\"")); }
    let mut d = Doc::new(&req_str(o, "module", "file")?);
    d.grid = opt_i64(o, "grid", 10, "file")?.clamp(1, 1000) as u32;
    for (i, p) in list(o, "parts")?.iter().enumerate() {
        let w = format!("parts[{i}]");
        let po = obj(p, &w)?;
        let ps = req_str(po, "prim", &w)?;
        let prim = Prim::parse(&ps).ok_or_else(|| format!("{w}: unknown primitive `{ps}`"))?;
        let block = if prim == Prim::Inst {
            let mut b = Block { module: req_str(po, "module", &w)?, pins: vec![] };
            for (k, q) in list(po, "pins")?.iter().enumerate() {
                let wk = format!("{w}.pins[{k}]");
                let qo = obj(q, &wk)?;
                let out = match req_str(qo, "dir", &wk)?.as_str() { "input" => false, "output" => true, x => return Err(format!("{wk}: `dir` is `{x}` (input or output)")) };
                b.pins.push(BlockPin { name: req_str(qo, "name", &wk)?, out, width: opt_i64(qo, "width", 1, &wk)?.clamp(1, 1 << 16) as u32 });
            }
            Some(b)
        } else { None };
        d.parts.push(Part {
            block,
            id: req_str(po, "id", &w)?, prim,
            inputs: opt_i64(po, "inputs", 2, &w)?.clamp(MIN_INPUTS as i64, MAX_INPUTS as i64) as u8,
            init: if opt_i64(po, "init", 0, &w)? != 0 { 1 } else { 0 },
            x: req_i32(po, "x", &w)?, y: req_i32(po, "y", &w)?,
            rot: opt_i64(po, "rot", 0, &w)?.rem_euclid(4) as u8,
            flip: po.get("flip").and_then(|f| f.as_bool()).unwrap_or(false),
            extra: extra_of(po, if prim == Prim::Inst { &["id", "prim", "module", "pins", "x", "y", "rot", "flip"] } else { &["id", "prim", "inputs", "init", "x", "y", "rot", "flip"] }),
        });
    }
    for (i, p) in list(o, "ports")?.iter().enumerate() {
        let w = format!("ports[{i}]");
        let po = obj(p, &w)?;
        let dir = match req_str(po, "dir", &w)?.as_str() { "input" => Dir::Input, "output" => Dir::Output, x => return Err(format!("{w}: `dir` is `{x}` (input or output)")) };
        d.ports.push(Port {
            id: req_str(po, "id", &w)?, name: req_str(po, "name", &w)?, dir,
            width: opt_i64(po, "width", 1, &w)?.clamp(0, 1 << 16) as u32,
            x: req_i32(po, "x", &w)?, y: req_i32(po, "y", &w)?,
            rot: opt_i64(po, "rot", 0, &w)?.rem_euclid(4) as u8,
            extra: extra_of(po, &["id", "name", "dir", "width", "x", "y", "rot"]),
        });
    }
    for (i, p) in list(o, "wires")?.iter().enumerate() {
        let w = format!("wires[{i}]");
        let po = obj(p, &w)?;
        let pts: Vec<(i32, i32)> = po.get("pts").and_then(|v| v.as_array()).ok_or_else(|| format!("{w}: `pts` is missing"))?.iter().map(|q| point(q, &w)).collect::<Result<_, _>>()?;
        if pts.len() < 2 { return Err(format!("{w}: a wire needs two points or more")); }
        d.wires.push(Wire { pts, bus: po.get("bus").and_then(|b| b.as_bool()).unwrap_or(false), extra: extra_of(po, &["pts", "bus"]) });
    }
    for (i, p) in list(o, "labels")?.iter().enumerate() {
        let w = format!("labels[{i}]");
        let po = obj(p, &w)?;
        d.labels.push(Label { net: req_str(po, "net", &w)?, x: req_i32(po, "x", &w)?, y: req_i32(po, "y", &w)?, extra: extra_of(po, &["net", "x", "y"]) });
    }
    for (i, p) in list(o, "notes")?.iter().enumerate() {
        let w = format!("notes[{i}]");
        let po = obj(p, &w)?;
        d.notes.push(Note { text: req_str(po, "text", &w)?, x: req_i32(po, "x", &w)?, y: req_i32(po, "y", &w)?, extra: extra_of(po, &["text", "x", "y"]) });
    }
    d.extra = extra_of(o, &["format", "kind", "module", "grid", "parts", "ports", "wires", "labels", "notes"]);
    Ok(d)
}

// ---- writing (one fixed layout: one item per line, parts and ports in id order, so a load and save without an edit is byte-identical)

fn js(s: &str) -> String { serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()) }

fn extra_text(e: &Extra) -> String { e.iter().map(|(k, v)| format!(", {}: {}", js(k), serde_json::to_string(v).unwrap_or_else(|_| "null".into()))).collect() }

fn list_text(name: &str, items: Vec<String>) -> String {
    if items.is_empty() { return format!("  \"{name}\": []"); }
    format!("  \"{name}\": [\n{}\n  ]", items.iter().map(|i| format!("    {i}")).collect::<Vec<_>>().join(",\n"))
}

pub fn to_text(d: &Doc) -> String {
    let mut parts: Vec<&Part> = d.parts.iter().collect();
    parts.sort_by_key(|p| nat_key(&p.id));
    let mut ports: Vec<&Port> = d.ports.iter().collect();
    ports.sort_by_key(|p| nat_key(&p.id));
    let mut top = vec![
        format!("  \"format\": {FORMAT}"), format!("  \"kind\": {}", js(KIND)), format!("  \"module\": {}", js(&d.module)), format!("  \"grid\": {}", d.grid),
    ];
    top.push(list_text("parts", parts.iter().map(|p| {
        let mut s = format!("{{\"id\": {}, \"prim\": {}", js(&p.id), js(p.prim.name()));
        if p.prim.multi_input() { s.push_str(&format!(", \"inputs\": {}", p.inputs)); }
        if p.prim.is_ff() { s.push_str(&format!(", \"init\": {}", p.init)); }
        if let Some(b) = &p.block {
            let pins: Vec<String> = b.pins.iter().map(|q| format!("{{\"name\": {}, \"dir\": \"{}\", \"width\": {}}}", js(&q.name), if q.out { "output" } else { "input" }, q.width)).collect();
            s.push_str(&format!(", \"module\": {}, \"pins\": [{}]", js(&b.module), pins.join(", ")));
        }
        s.push_str(&format!(", \"x\": {}, \"y\": {}, \"rot\": {}, \"flip\": {}{}}}", p.x, p.y, p.rot, p.flip, extra_text(&p.extra)));
        s
    }).collect()));
    top.push(list_text("ports", ports.iter().map(|p| format!("{{\"id\": {}, \"name\": {}, \"dir\": \"{}\", \"width\": {}, \"x\": {}, \"y\": {}, \"rot\": {}{}}}",
        js(&p.id), js(&p.name), if p.dir == Dir::Input { "input" } else { "output" }, p.width, p.x, p.y, p.rot, extra_text(&p.extra))).collect()));
    top.push(list_text("wires", d.wires.iter().map(|w| format!("{{\"pts\": [{}]{}{}}}", w.pts.iter().map(|(x, y)| format!("[{x}, {y}]")).collect::<Vec<_>>().join(", "), if w.bus { ", \"bus\": true" } else { "" }, extra_text(&w.extra))).collect()));
    top.push(list_text("labels", d.labels.iter().map(|l| format!("{{\"net\": {}, \"x\": {}, \"y\": {}{}}}", js(&l.net), l.x, l.y, extra_text(&l.extra))).collect()));
    top.push(list_text("notes", d.notes.iter().map(|n| format!("{{\"text\": {}, \"x\": {}, \"y\": {}{}}}", js(&n.text), n.x, n.y, extra_text(&n.extra))).collect()));
    for (k, v) in &d.extra { top.push(format!("  {}: {}", js(k), serde_json::to_string(v).unwrap_or_else(|_| "null".into()))); }
    format!("{{\n{}\n}}\n", top.join(",\n"))
}

// ------------------------------------------------------------------------------------------------------------------ names

const KEYWORDS: &[&str] = &[
    // Verilog-2005
    "always", "and", "assign", "automatic", "begin", "buf", "bufif0", "bufif1", "case", "casex", "casez", "cell", "cmos", "config", "deassign", "default",
    "defparam", "design", "disable", "edge", "else", "end", "endcase", "endconfig", "endfunction", "endgenerate", "endmodule", "endprimitive", "endspecify",
    "endtable", "endtask", "event", "for", "force", "forever", "fork", "function", "generate", "genvar", "highz0", "highz1", "if", "ifnone", "incdir",
    "include", "initial", "inout", "input", "instance", "integer", "join", "large", "liblist", "library", "localparam", "macromodule", "medium", "module",
    "nand", "negedge", "nmos", "nor", "noshowcancelled", "not", "notif0", "notif1", "or", "output", "parameter", "pmos", "posedge", "primitive", "pull0",
    "pull1", "pulldown", "pullup", "pulsestyle_ondetect", "pulsestyle_onevent", "rcmos", "real", "realtime", "reg", "release", "repeat", "rnmos", "rpmos",
    "rtran", "rtranif0", "rtranif1", "scalared", "showcancelled", "signed", "small", "specify", "specparam", "strong0", "strong1", "supply0", "supply1",
    "table", "task", "time", "tran", "tranif0", "tranif1", "tri", "tri0", "tri1", "triand", "trior", "trireg", "unsigned", "use", "uwire", "vectored",
    "wait", "wand", "weak0", "weak1", "while", "wire", "wor", "xnor", "xor",
    // SystemVerilog words a project read by `read_slang` must not use as names
    "always_comb", "always_ff", "always_latch", "assert", "assume", "bind", "bit", "break", "byte", "chandle", "class", "clocking", "const", "constraint",
    "context", "continue", "cover", "do", "endclass", "endclocking", "endinterface", "endpackage", "endprogram", "endproperty", "endsequence", "enum",
    "export", "extends", "extern", "final", "foreach", "import", "inside", "int", "interface", "let", "local", "logic", "longint", "modport", "new", "null",
    "package", "packed", "priority", "program", "property", "protected", "pure", "rand", "return", "sequence", "shortint", "static", "string", "struct",
    "super", "this", "type", "typedef", "union", "unique", "var", "virtual", "void", "with",
];

/// A legal simple Verilog identifier that is not a keyword (escaped identifiers are not offered).
pub fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_ascii_alphabetic() || f == '_') && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '$') && !KEYWORDS.contains(&s)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetName {
    Scalar(String),
    /// one line of a bus: `d[2]`
    Tap(String, u32),
    /// a whole bus: `d[w-1:0]`
    Bus(String, u32),
    /// some lines of a bus (a sub-bus): `d[hi:lo]` with hi > lo; written `d[3:2]` or `d[2:3]`, the same lines
    Slice(String, u32, u32),
}

impl NetName {
    /// What connects by name: the bus or one-bit name, `d[2]` for a tap, `d[3:2]` for a sub-bus (high bit first, whatever order was written).
    pub fn key(&self) -> String { match self { NetName::Scalar(b) | NetName::Bus(b, _) => b.clone(), NetName::Tap(b, k) => format!("{b}[{k}]"), NetName::Slice(b, h, l) => format!("{b}[{h}:{l}]") } }
    pub fn base(&self) -> &str { match self { NetName::Scalar(b) | NetName::Bus(b, _) | NetName::Tap(b, _) | NetName::Slice(b, _, _) => b } }
    /// Number of lines.
    pub fn width(&self) -> u32 { match self { NetName::Scalar(_) | NetName::Tap(..) => 1, NetName::Bus(_, w) => *w, NetName::Slice(_, h, l) => h - l + 1 } }
    /// The lines (lowest, highest) of a bus name; None for a one-bit name.
    pub fn bits(&self) -> Option<(u32, u32)> { match self { NetName::Scalar(_) => None, NetName::Tap(_, k) => Some((*k, *k)), NetName::Bus(_, w) => Some((0, w - 1)), NetName::Slice(_, h, l) => Some((*l, *h)) } }
}

/// The width of each bus of the drawing: a port's width when a port has the name, else the widest range written on a label (`d[7:0]`, `d[7:4]`: 8),
/// else one past the highest tap. A range narrower than its bus is a sub-bus of it.
pub fn bus_widths(d: &Doc) -> HashMap<String, u32> {
    let mut port: HashMap<String, u32> = HashMap::new();
    for p in &d.ports { let e = port.entry(p.name.trim().to_string()).or_insert(0); *e = (*e).max(p.width); }
    let (mut range, mut tap): (HashMap<String, u32>, HashMap<String, u32>) = (HashMap::new(), HashMap::new());
    for l in &d.labels {
        match parse_name(&l.net) {
            Ok(n @ (NetName::Bus(..) | NetName::Slice(..))) => { let e = range.entry(n.base().to_string()).or_insert(0); *e = (*e).max(n.bits().map_or(1, |b| b.1 + 1)); }
            Ok(NetName::Tap(b, k)) => { let e = tap.entry(b).or_insert(0); *e = (*e).max(k + 1); }
            _ => {}
        }
    }
    let mut w = tap;
    for (b, x) in range { w.insert(b, x); }
    for (b, x) in port { w.insert(b, x); }
    w
}

/// A name read against the widths of the drawing: `d[3:0]` on an 8-bit `d` is the sub-bus `d[3:0]`, `d[7:0]` the whole bus.
pub fn norm_name(n: NetName, widths: &HashMap<String, u32>) -> NetName {
    let w = widths.get(n.base()).copied();
    match n {
        NetName::Bus(b, x) if w.is_some_and(|w| x < w) => NetName::Slice(b, x - 1, 0),
        NetName::Slice(b, h, 0) if w == Some(h + 1) => NetName::Bus(b, h + 1),
        x => x,
    }
}

/// `x`, `d[2]`, `d[3:0]` (a bus), `d[3:2]` or `d[2:3]` (the same two lines of `d`).
pub fn parse_name(s: &str) -> Result<NetName, String> {
    let s = s.trim();
    let Some(open) = s.find('[') else { return if is_ident(s) { Ok(NetName::Scalar(s.into())) } else { Err(format!("`{s}` is not a legal name")) } };
    let base = &s[..open];
    if !is_ident(base) { return Err(format!("`{base}` is not a legal name")); }
    let inner = s[open + 1..].strip_suffix(']').ok_or_else(|| format!("`{s}`: missing `]`"))?;
    let num = |t: &str| t.trim().parse::<u32>().map_err(|_| format!("`{s}`: `{t}` is not a bit number"));
    match inner.split_once(':') {
        None => Ok(NetName::Tap(base.into(), num(inner)?)),
        Some((h, l)) => {
            let (a, b) = (num(h)?, num(l)?);
            let (hi, lo) = (a.max(b), a.min(b));
            if hi >= 1 << 16 { return Err(format!("`{s}`: bit {hi} is too high")); }
            Ok(if hi == lo { NetName::Tap(base.into(), hi) } else if lo == 0 { NetName::Bus(base.into(), hi + 1) } else { NetName::Slice(base.into(), hi, lo) })
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------ connectivity

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Member { Pin(usize, usize), Port(usize), Label(usize) }

/// Where to look for an ERC finding.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ref { Part(String), Port(String), Label(usize) }

#[derive(Clone, Debug, Default)]
pub struct Conn {
    /// Each group is a net seen from the drawing (after name merging), in reading order (top to bottom, then left to right).
    pub groups: Vec<Vec<Member>>,
    /// Labels that sit on no wire and no pin (not part of any group).
    pub unattached: Vec<usize>,
    pub group_of: HashMap<Member, usize>,
    /// The group each wire belongs to (None: a wire that touches no pin, port or attached label), for colouring wires by value (GS-19b).
    pub wire_group: Vec<Option<usize>>,
}

struct Uf(Vec<usize>);
impl Uf {
    fn find(&mut self, mut a: usize) -> usize { while self.0[a] != a { self.0[a] = self.0[self.0[a]]; a = self.0[a]; } a }
    fn union(&mut self, a: usize, b: usize) { let (a, b) = (self.find(a), self.find(b)); if a != b { self.0[a.max(b)] = a.min(b); } }
}

fn on_seg(p: (i32, i32), a: (i32, i32), b: (i32, i32)) -> bool {
    let cross = (b.0 - a.0) as i64 * (p.1 - a.1) as i64 - (b.1 - a.1) as i64 * (p.0 - a.0) as i64;
    cross == 0 && p.0 >= a.0.min(b.0) && p.0 <= a.0.max(b.0) && p.1 >= a.1.min(b.1) && p.1 <= a.1.max(b.1)
}

pub fn connect(d: &Doc) -> Conn {
    let mut idx: HashMap<(i32, i32), usize> = HashMap::new();
    let mut pts: Vec<(i32, i32)> = vec![];
    let mut node = |p: (i32, i32), idx: &mut HashMap<(i32, i32), usize>| *idx.entry(p).or_insert_with(|| { pts.push(p); pts.len() - 1 });
    let mut members: Vec<(Member, usize)> = vec![];
    for (i, part) in d.parts.iter().enumerate() { for (k, (_, p)) in part.pins().into_iter().enumerate() { members.push((Member::Pin(i, k), node(p, &mut idx))); } }
    for (i, port) in d.ports.iter().enumerate() { members.push((Member::Port(i), node(port.pin(), &mut idx))); }
    for w in &d.wires { for p in &w.pts { node(*p, &mut idx); } }
    let label_nodes: Vec<usize> = d.labels.iter().map(|l| node((l.x, l.y), &mut idx)).collect();
    let n = idx.len();
    let mut uf = Uf((0..n).collect());
    let mut on_wire = vec![false; n];
    // what is at each point: 1 a vertex of a plain wire, 4 a pin, port or label. A plain wire joins plain-wire points and member points on it (a T
    // junction); a bus joins only its own corners and member points: a wire or a bus that ends on a bus is a tap or a branch, named by its own
    // label, and two buses join only where they share an end or corner point
    let mut kind = vec![0u8; n];
    for w in d.wires.iter().filter(|w| !w.bus) { for p in &w.pts { kind[idx[p]] |= 1; } }
    for (_, nd) in &members { kind[*nd] |= 4; }
    for &ln in &label_nodes { kind[ln] |= 4; }
    for w in &d.wires {
        let own: BTreeSet<usize> = w.pts.iter().map(|p| idx[p]).collect();
        for s in w.pts.windows(2) {
            let a = idx[&s[0]];
            for (p, &k) in idx.iter() {
                let joins = if w.bus { kind[k] & 4 != 0 || own.contains(&k) } else { kind[k] & 5 != 0 };
                if joins && on_seg(*p, s[0], s[1]) { uf.union(a, k); on_wire[k] = true; }
            }
        }
    }
    let pin_nodes: BTreeSet<usize> = members.iter().map(|m| m.1).collect();
    let mut unattached = vec![];
    for (i, &ln) in label_nodes.iter().enumerate() {
        if on_wire[ln] || pin_nodes.contains(&ln) { members.push((Member::Label(i), ln)); } else { unattached.push(i); }
    }
    // name merging: ports and attached labels with the same key are one net (`d[1:0]` and `d[0:1]` are one key; `d[3:0]` of an 8-bit d is a sub-bus)
    let widths = bus_widths(d);
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for (m, nd) in &members {
        let key = match m { Member::Port(i) => d.ports[*i].name.trim().to_string(), Member::Label(i) => parse_name(&d.labels[*i].net).map(|x| norm_name(x, &widths).key()).unwrap_or_else(|_| d.labels[*i].net.trim().to_string()), Member::Pin(..) => continue };
        if key.is_empty() { continue; }
        match by_key.get(&key) { Some(&o) => uf.union(o, *nd), None => { by_key.insert(key, *nd); } }
    }
    let mut by_root: BTreeMap<usize, Vec<(Member, usize)>> = BTreeMap::new();
    for (m, nd) in &members { let r = uf.find(*nd); by_root.entry(r).or_default().push((*m, *nd)); }
    let wire_root: Vec<Option<usize>> = d.wires.iter().map(|w| w.pts.first().map(|p| uf.find(idx[p]))).collect();
    let root_first: Vec<(usize, Member)> = by_root.iter().map(|(r, v)| (*r, v.iter().map(|x| x.0).min().expect("a root has members"))).collect();
    let mut groups: Vec<((i32, i32), Vec<Member>)> = by_root.into_values().map(|v| {
        let at = v.iter().map(|(_, nd)| (pts[*nd].1, pts[*nd].0)).min().unwrap_or((0, 0));
        let mut ms: Vec<Member> = v.into_iter().map(|x| x.0).collect();
        ms.sort();
        (at, ms)
    }).collect();
    groups.sort();
    let groups: Vec<Vec<Member>> = groups.into_iter().map(|g| g.1).collect();
    let mut group_of = HashMap::new();
    for (gi, g) in groups.iter().enumerate() { for m in g { group_of.insert(*m, gi); } }
    let wire_group = wire_root.iter().map(|r| r.and_then(|r| root_first.iter().find(|x| x.0 == r).map(|x| group_of[&x.1]))).collect();
    Conn { groups, unattached, group_of, wire_group }
}

// ------------------------------------------------------------------------------------------------------------------ netlist and ERC

#[derive(Clone, Debug, PartialEq)]
pub struct Erc { pub id: &'static str, pub key: &'static str, pub sev: Sev, pub text: String, pub refs: Vec<Ref> }

fn erc(id: &'static str, text: String, refs: Vec<Ref>) -> Erc {
    let r = SCH_ROWS.iter().find(|r| r.0 == id).expect("SCH id in SCH_ROWS");
    Erc { id, key: r.1, sev: r.2, text, refs }
}

/// The structural content of the exported module; the exporter renders it and `read_export` reads it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NPort { pub name: String, pub out: bool, pub width: u32, pub init: Option<u8> }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NWire { pub name: String, pub width: u32, pub init: Option<u8> }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NCell { pub id: String, pub prim: Prim, pub conns: Vec<(String, String)>, /** the module of a block (`Prim::Inst`), else empty */ pub module: String }
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Netlist { pub module: String, pub ports: Vec<NPort>, pub wires: Vec<NWire>, pub cells: Vec<NCell>, pub assigns: Vec<(String, String)> }

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub conn: Conn,
    /// Verilog expression of each group (`a`, `d[2]`, `d`, or a generated `n1`).
    pub net_expr: Vec<String>,
    /// Number of lines of each group (1 for a one-bit net; a bus or sub-bus its width; an unnamed net on bus pins their width).
    pub net_width: Vec<u32>,
    pub netlist: Netlist,
    pub erc: Vec<Erc>,
}

impl Analysis {
    pub fn errors(&self) -> usize { self.erc.iter().filter(|e| e.sev == Sev::Error).count() }
}

#[derive(Default)]
struct BusUse { width: Option<u32>, scalar: bool, whole_drivers: usize, whole_loads: Vec<Ref>, taps: BTreeMap<u32, (usize, Vec<Ref>)>, port_refs: Vec<Ref> }

fn bits_text(v: &[u32]) -> String { v.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(", ") }

/// Connectivity, ERC and the netlist in one pass (cheap enough to run after every edit).
pub fn analyse(d: &Doc) -> Analysis {
    let conn = connect(d);
    let mut out: Vec<Erc> = vec![];
    // ---- names and ids
    if !is_ident(&d.module) { out.push(erc("SCH-005", format!("the module name `{}` is not a legal Verilog name", d.module), vec![])); }
    let mut seen: HashMap<String, Ref> = HashMap::new();
    for p in &d.parts {
        if !is_ident(&p.id) { out.push(erc("SCH-005", format!("the part id `{}` is not a legal Verilog name", p.id), vec![Ref::Part(p.id.clone())])); }
        if seen.insert(p.id.clone(), Ref::Part(p.id.clone())).is_some() { out.push(erc("SCH-005", format!("the part id `{}` is used twice", p.id), vec![Ref::Part(p.id.clone())])); }
    }
    let mut port_names: HashMap<String, usize> = HashMap::new();
    for (i, p) in d.ports.iter().enumerate() {
        let r = Ref::Port(p.id.clone());
        if !is_ident(&p.name) { out.push(erc("SCH-005", format!("the port name `{}` is not a legal Verilog name", p.name), vec![r.clone()])); }
        if p.width == 0 { out.push(erc("SCH-004", format!("the port `{}` has width 0", p.name), vec![r.clone()])); }
        if port_names.insert(p.name.clone(), i).is_some() { out.push(erc("SCH-005", format!("the port name `{}` is used twice", p.name), vec![r.clone()])); }
        if matches!(seen.get(&p.name), Some(Ref::Part(_))) { out.push(erc("SCH-005", format!("`{}` is both a part id and a port name", p.name), vec![r.clone(), Ref::Part(p.name.clone())])); }
    }
    let widths = bus_widths(d);
    let label_names: Vec<Option<NetName>> = d.labels.iter().enumerate().map(|(i, l)| match parse_name(&l.net) {
        Ok(n) => {
            if matches!(seen.get(n.base()), Some(Ref::Part(_))) { out.push(erc("SCH-005", format!("`{}` is both a part id and a net name", n.base()), vec![Ref::Label(i)])); }
            Some(norm_name(n, &widths))
        }
        Err(e) => { out.push(erc("SCH-005", format!("label {e}"), vec![Ref::Label(i)])); None }
    }).collect();
    for &i in &conn.unattached { out.push(erc("SCH-007", format!("the label `{}` sits on no wire and no pin: it names nothing", d.labels[i].net), vec![Ref::Label(i)])); }

    // ---- per group: names, primary name, drivers and loads
    let pins: Vec<Vec<(PinDef, (i32, i32))>> = d.parts.iter().map(|p| p.pins()).collect();
    let port_ref = |i: usize| Ref::Port(d.ports[i].id.clone());
    let part_ref = |i: usize| Ref::Part(d.parts[i].id.clone());
    let mut primary: Vec<Option<NetName>> = vec![None; conn.groups.len()];
    let mut aliases: Vec<Vec<usize>> = vec![vec![]; conn.groups.len()];
    let mut buses: BTreeMap<String, BusUse> = BTreeMap::new();
    let mut connected = vec![false; conn.groups.len()];
    // width of the generated wire of an unnamed net (more than 1 when it joins bus pins of module blocks)
    let mut gen_width = vec![1u32; conn.groups.len()];
    // a block of this module itself, or of a module with an illegal name, cannot be exported
    for p in d.parts.iter().filter(|p| p.prim == Prim::Inst) {
        let r = vec![Ref::Part(p.id.clone())];
        match &p.block {
            None => out.push(erc("SCH-008", format!("{} is a module block without its module", p.id), r)),
            Some(b) if b.module == d.module => out.push(erc("SCH-005", format!("{} is a block of `{}`, the module this schematic defines: a module cannot contain itself", p.id, b.module), r)),
            Some(b) if !is_ident(&b.module) => out.push(erc("SCH-005", format!("the module name `{}` of {} is not a legal Verilog name", b.module, p.id), r)),
            Some(b) => {
                let mut names = BTreeSet::new();
                for q in &b.pins { if !is_ident(&q.name) || !names.insert(q.name.as_str()) { out.push(erc("SCH-005", format!("pin `{}` of {} is not a legal or unique name", q.name, p.id), r.clone())); } }
            }
        }
    }
    for (gi, g) in conn.groups.iter().enumerate() {
        connected[gi] = g.len() > 1;
        // names of the group by key; a port's name wins over a label's for the same key
        let mut names: BTreeMap<String, (NetName, Vec<usize>, Vec<usize>)> = BTreeMap::new(); // key -> (name, ports, labels)
        for m in g {
            match m {
                Member::Port(i) => {
                    let p = &d.ports[*i];
                    let n = if p.width > 1 { NetName::Bus(p.name.clone(), p.width) } else { NetName::Scalar(p.name.clone()) };
                    let e = names.entry(n.key()).or_insert((n.clone(), vec![], vec![]));
                    e.0 = n; e.1.push(*i);
                }
                Member::Label(i) => if let Some(n) = &label_names[*i] {
                    let e = names.entry(n.key()).or_insert((n.clone(), vec![], vec![]));
                    if e.1.is_empty() && matches!(n, NetName::Bus(..)) { e.0 = n.clone(); }
                    e.2.push(*i);
                },
                _ => {}
            }
        }
        let out_only = |e: &(NetName, Vec<usize>, Vec<usize>)| e.2.is_empty() && !e.1.is_empty() && e.1.iter().all(|&i| d.ports[i].dir == Dir::Output);
        let non_out: Vec<&String> = names.iter().filter(|(_, e)| !out_only(e)).map(|(k, _)| k).collect();
        if non_out.len() > 1 {
            let mut refs: Vec<Ref> = vec![];
            for k in &non_out { let e = &names[*k]; refs.extend(e.1.iter().map(|&i| port_ref(i))); refs.extend(e.2.iter().map(|&i| Ref::Label(i))); }
            out.push(erc("SCH-006", format!("one net is named {}", non_out.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(" and ")), refs));
        }
        let mut outs: Vec<(&String, usize)> = names.iter().filter(|(_, e)| out_only(e)).map(|(k, e)| (k, e.1[0])).collect();
        outs.sort_by_key(|(_, i)| nat_key(&d.ports[*i].id));
        let prim_key: Option<String> = non_out.first().map(|k| (*k).clone()).or_else(|| outs.first().map(|(k, _)| (*k).clone()));
        if let Some(k) = &prim_key {
            primary[gi] = Some(names[k].0.clone());
            for (ok, pi) in &outs { if *ok != k { aliases[gi].push(*pi); } }
        }
        // drivers and loads
        let (mut drivers, mut loads, mut has_pin) = (vec![], vec![], false);
        let mut req_loads = false;
        let mut tri = 0usize;
        // the bus pins of module blocks on this net: (width, part, pin name); `has_pin` counts one-bit pins only
        let mut wide: Vec<(u32, usize, String)> = vec![];
        for m in g {
            match m {
                Member::Pin(i, k) => {
                    let pd = &pins[*i][*k].0;
                    if pd.width > 1 { wide.push((pd.width, *i, pd.name.clone())); } else { has_pin = true; }
                    if pd.out && d.parts[*i].prim == Prim::Tbuf { tri += 1; }
                    if pd.out { drivers.push(part_ref(*i)); } else { loads.push(part_ref(*i)); if !pd.optional || g.len() > 1 { req_loads = true; } }
                }
                Member::Port(i) => if d.ports[*i].dir == Dir::Input { drivers.push(port_ref(*i)); } else { loads.push(port_ref(*i)); req_loads = true; },
                Member::Label(_) => {}
            }
        }
        // a shared (bus) net: every driver is a tristate buffer, so more than one is allowed (only one should be enabled at a time)
        let clash = drivers.len() > 1 && tri < drivers.len();
        // drivers counted per line of a bus: a tristate-only net is one source
        let dn = if tri > 0 && tri == drivers.len() { 1 } else { drivers.len() };
        if g.len() == 1 {
            match g[0] {
                Member::Pin(i, k) if pins[i][k].0.out && !pins[i][k].0.optional => out.push(erc("SCH-001", format!("output `{}` of {} is not connected", pins[i][k].0.name, d.parts[i].id), vec![part_ref(i)])),
                // an input bus whose lines are used by taps or sub-buses elsewhere is connected through their names
                Member::Port(i) if d.ports[i].dir == Dir::Input && !label_names.iter().flatten().any(|n| matches!(n, NetName::Tap(..) | NetName::Slice(..)) && n.base() == d.ports[i].name) => out.push(erc("SCH-001", format!("input port `{}` is not connected", d.ports[i].name), vec![port_ref(i)])),
                _ => {}
            }
        }
        // widths of block bus pins against the net: a bus name of the same width, or no name at all (the net then gets the pins' width)
        let pin_txt = |(w, i, n): &(u32, usize, String)| format!("pin `{n}` of {} is {w} bits", d.parts[*i].id);
        match &primary[gi] {
            Some(n) if n.width() > 1 => { let w = n.width(); for x in wide.iter().filter(|x| x.0 != w) { out.push(erc("SCH-004", format!("{}, its net `{}` is {w} bits", pin_txt(x), n.key()), vec![part_ref(x.1)])); } },
            Some(n) => for x in &wide { out.push(erc("SCH-004", format!("{}, its net `{}` is one bit", pin_txt(x), n.key()), vec![part_ref(x.1)])); },
            None => if let Some(f) = wide.first() {
                if let Some(x) = wide.iter().find(|x| x.0 != f.0) { out.push(erc("SCH-004", format!("{} and {}: one net cannot be both", pin_txt(f), pin_txt(x)), vec![part_ref(f.1), part_ref(x.1)])); }
                else if has_pin { out.push(erc("SCH-004", format!("{}, and its net also reaches a one-bit pin: use a tap", pin_txt(f)), loads.iter().chain(drivers.iter()).cloned().collect())); }
                else { gen_width[gi] = f.0; }
            },
        }
        match &primary[gi] {
            Some(NetName::Tap(b, k)) => {
                let bu = buses.entry(b.clone()).or_default();
                let t = bu.taps.entry(*k).or_default();
                t.0 += dn;
                if req_loads { t.1.extend(loads.iter().cloned()); }
                if clash { out.push(erc("SCH-002", format!("`{b}[{k}]` has {} drivers", drivers.len()), drivers.clone())); }
            }
            Some(NetName::Slice(b, h, l)) => {
                // a sub-bus: each of its lines counts like a tap of the bus
                if has_pin { out.push(erc("SCH-004", format!("the sub-bus `{b}[{h}:{l}]` ({} bits) is wired to a one-bit pin: use a tap such as {b}[{l}]", h - l + 1), loads.iter().chain(drivers.iter()).cloned().collect())); }
                let bu = buses.entry(b.clone()).or_default();
                for k in *l..=*h { let t = bu.taps.entry(k).or_default(); t.0 += dn; if req_loads { t.1.extend(loads.iter().cloned()); } }
                if clash { out.push(erc("SCH-002", format!("`{b}[{h}:{l}]` has {} drivers", drivers.len()), drivers.clone())); }
            }
            Some(NetName::Bus(b, w)) => {
                if has_pin { out.push(erc("SCH-004", format!("the bus `{b}` ({w} bits) is wired to a one-bit pin: use a tap such as {b}[0]"), loads.iter().chain(drivers.iter()).cloned().collect())); }
                let bu = buses.entry(b.clone()).or_default();
                match bu.width { Some(x) if x != *w => out.push(erc("SCH-004", format!("the bus `{b}` is {x} bits in one place and {w} bits in another"), vec![])), _ => bu.width = Some(*w) }
                for m in g { if let Member::Port(i) = m { let pw = d.ports[*i].width; if pw != *w { out.push(erc("SCH-004", format!("the port `{}` is {pw} bits, its net `{b}` is {w} bits", d.ports[*i].name), vec![port_ref(*i)])); } bu.port_refs.push(port_ref(*i)); } }
                bu.whole_drivers += dn;
                if req_loads { bu.whole_loads.extend(loads.iter().cloned()); }
                if clash { out.push(erc("SCH-002", format!("the bus `{b}` has {} drivers", drivers.len()), drivers.clone())); }
            }
            other => {
                if let Some(NetName::Scalar(b)) = other { buses.entry(b.clone()).or_default().scalar = true; }
                for &pi in &aliases[gi] { if d.ports[pi].width != 1 { out.push(erc("SCH-004", format!("the port `{}` is {} bits on a one-bit net", d.ports[pi].name, d.ports[pi].width), vec![port_ref(pi)])); } }
                let name = other.as_ref().map(|n| format!("`{}`", n.key())).unwrap_or_else(|| "a net".into());
                if clash { out.push(erc("SCH-002", format!("{name} has {} drivers", drivers.len()), drivers.clone())); }
                if drivers.is_empty() && req_loads { out.push(erc("SCH-003", format!("{name} has no driver: {}", loads.iter().map(ref_text).collect::<Vec<_>>().join(", ")), loads.clone())); }
            }
        }
    }
    // ---- buses: widths, taps, bit drivers
    for (b, bu) in &buses {
        if bu.taps.is_empty() { continue; }
        let width = match (bu.width, bu.scalar) {
            (Some(w), _) => w,
            (None, true) => { out.push(erc("SCH-004", format!("`{b}` is one bit wide, so `{b}[k]` is not allowed"), bu.taps.values().flat_map(|t| t.1.clone()).collect())); continue }
            (None, false) => bu.taps.keys().max().map(|k| k + 1).unwrap_or(1),
        };
        let outside: Vec<u32> = bu.taps.keys().copied().filter(|k| *k >= width).collect();
        if !outside.is_empty() { out.push(erc("SCH-004", format!("bit {} of `{b}` is outside the bus (bits {}..0)", bits_text(&outside), width - 1), bu.port_refs.clone())); }
        let multi: Vec<u32> = bu.taps.iter().filter(|(_, t)| t.0 > 0 && t.0 + bu.whole_drivers > 1).map(|(k, _)| *k).collect();
        if !multi.is_empty() && bu.whole_drivers > 0 { out.push(erc("SCH-002", format!("bit {} of `{b}` is driven by the bus and by a tap", bits_text(&multi)), bu.port_refs.clone())); }
        // one line driven from two taps or sub-buses (each tap or sub-bus alone has one driver: two on one name are reported above)
        let twice: Vec<u32> = bu.taps.iter().filter(|(_, t)| t.0 > 1).map(|(k, _)| *k).collect();
        if bu.whole_drivers == 0 && !twice.is_empty() { out.push(erc("SCH-002", format!("bit {} of `{b}` is driven from two taps or sub-buses", bits_text(&twice)), bu.port_refs.clone())); }
        if bu.whole_drivers == 0 {
            let floating: Vec<u32> = bu.taps.iter().filter(|(_, t)| t.0 == 0 && !t.1.is_empty()).map(|(k, _)| *k).collect();
            if !floating.is_empty() { out.push(erc("SCH-003", format!("bit {} of `{b}` has no driver", bits_text(&floating)), bu.taps.iter().filter(|(k, _)| floating.contains(k)).flat_map(|(_, t)| t.1.clone()).collect())); }
            if !bu.whole_loads.is_empty() {
                let undriven: Vec<u32> = (0..width).filter(|k| bu.taps.get(k).map(|t| t.0).unwrap_or(0) == 0).collect();
                if !undriven.is_empty() { out.push(erc("SCH-003", format!("bit {} of `{b}` has no driver", bits_text(&undriven)), bu.whole_loads.clone())); }
            }
        }
    }
    for (b, bu) in &buses { if bu.taps.is_empty() && bu.whole_drivers == 0 && !bu.whole_loads.is_empty() { out.push(erc("SCH-003", format!("the bus `{b}` has no driver"), bu.whole_loads.clone())); } }

    // ---- expressions, generated names
    let mut used: BTreeSet<String> = d.parts.iter().map(|p| p.id.clone()).chain(d.ports.iter().map(|p| p.name.clone())).collect();
    used.extend(label_names.iter().flatten().map(|n| n.base().to_string()));
    let mut next = 1usize;
    let mut fresh = |used: &mut BTreeSet<String>, stem: &str| -> String {
        loop { let n = format!("{stem}{next}"); next += 1; if !used.contains(&n) && !KEYWORDS.contains(&n.as_str()) { used.insert(n.clone()); return n; } }
    };
    // a lone optional pin (the flip-flop's open enable or reset) is no net: no name, no declaration
    let lone_optional: Vec<bool> = conn.groups.iter().map(|g| g.len() == 1 && matches!(g[0], Member::Pin(i, k) if pins[i][k].0.optional)).collect();
    let net_expr: Vec<String> = primary.iter().enumerate().map(|(gi, p)| match p {
        Some(n @ (NetName::Tap(..) | NetName::Slice(..))) => n.key(),
        Some(n) => n.base().to_string(),
        None if lone_optional[gi] => String::new(),
        None => fresh(&mut used, "n"),
    }).collect();

    // ---- netlist
    let mut ports: Vec<(usize, &Port)> = d.ports.iter().enumerate().collect();
    ports.sort_by_key(|(_, p)| (p.dir == Dir::Output, nat_key(&p.id)));
    let mut nports: Vec<NPort> = vec![];
    for (_, p) in &ports { if !nports.iter().any(|q| q.name == p.name) { nports.push(NPort { name: p.name.clone(), out: p.dir == Dir::Output, width: p.width.max(1), init: None }); } }
    let mut wires: BTreeMap<String, NWire> = BTreeMap::new();
    let is_port = |n: &str| d.ports.iter().any(|p| p.name == n);
    for (gi, p) in primary.iter().enumerate() {
        match p {
            Some(NetName::Scalar(b)) if !is_port(b) => { wires.insert(b.clone(), NWire { name: b.clone(), width: 1, init: None }); }
            Some(NetName::Bus(b, w)) if !is_port(b) => { wires.insert(b.clone(), NWire { name: b.clone(), width: *w, init: None }); }
            None if !lone_optional[gi] => { wires.insert(net_expr[gi].clone(), NWire { name: net_expr[gi].clone(), width: gen_width[gi], init: None }); }
            _ => {}
        }
    }
    for (b, bu) in &buses {
        if bu.taps.is_empty() || bu.width.is_some() || bu.scalar || is_port(b) { continue; }
        let w = bu.taps.keys().max().map(|k| k + 1).unwrap_or(1);
        wires.insert(b.clone(), NWire { name: b.clone(), width: w, init: None });
    }
    let mut assigns: Vec<(String, String)> = vec![];
    for (gi, al) in aliases.iter().enumerate() { for &pi in al { assigns.push((d.ports[pi].name.clone(), net_expr[gi].clone())); } }
    let mut order: Vec<usize> = (0..d.parts.len()).collect();
    order.sort_by_key(|&i| nat_key(&d.parts[i].id));
    let mut cells = vec![];
    for i in order {
        let part = &d.parts[i];
        let mut conns = vec![];
        for (k, (pd, _)) in pins[i].iter().enumerate() {
            let gi = conn.group_of[&Member::Pin(i, k)];
            if pd.optional && !connected[gi] { continue; }
            let mut e = net_expr[gi].clone();
            if part.prim.is_ff() && pd.out {
                // the flip-flop output is a `reg`: the net itself when it is a one-bit name, else an own reg and an assign (a bus bit)
                if matches!(primary[gi], Some(NetName::Tap(..))) {
                    let r = fresh_named(&mut used, &format!("{}_q", part.id));
                    wires.insert(r.clone(), NWire { name: r.clone(), width: 1, init: Some(part.init) });
                    assigns.push((e.clone(), r.clone()));
                    e = r;
                } else if let Some(np) = nports.iter_mut().find(|q| q.name == e) { np.init = Some(part.init); } else if let Some(w) = wires.get_mut(&e) { w.init = Some(part.init); }
            }
            conns.push((pd.name.to_string(), e));
        }
        cells.push(NCell { id: part.id.clone(), prim: part.prim, module: part.block.as_ref().map(|b| b.module.clone()).unwrap_or_default(), conns });
    }
    assigns.sort();
    out.sort_by(|a, b| b.sev.cmp(&a.sev).then(a.id.cmp(b.id)).then(a.text.cmp(&b.text)));
    let net_width = primary.iter().enumerate().map(|(gi, p)| match p { Some(n) => n.width(), None => gen_width[gi] }).collect();
    Analysis { netlist: Netlist { module: d.module.clone(), ports: nports, wires: wires.into_values().collect(), cells, assigns }, conn, net_expr, net_width, erc: out }
}

fn fresh_named(used: &mut BTreeSet<String>, want: &str) -> String {
    let mut n = want.to_string();
    while used.contains(&n) { n.push('_'); }
    used.insert(n.clone());
    n
}

// ------------------------------------------------------------------------------------------------------------------ simulated values (GS-19b)

/// Where the value of a drawn net is in a simulation dump: the variable, the bit for a tap (`d[2]`), and the width shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetVar { pub var: usize, pub bit: Option<u32>, pub width: u8 }

/// The dump variable of each net of `a` (by group), looked up by the net's Verilog name (`net_expr`, the exporter's name map) in the scope `scope` of
/// the dump (the testbench's instance of the module, e.g. `vwf_tb.dut`). None for a net without a name or not in the dump.
pub fn net_vars(a: &Analysis, vcd: &crate::vcd::Vcd, scope: &str) -> Vec<Option<NetVar>> {
    a.net_expr.iter().map(|e| {
        if e.is_empty() { return None; }
        // a tap `d[2]` or a sub-bus `d[5:2]` is read out of the dump variable `d`: its lowest line and its width
        // any indexed name (`d[2]`, `d[5:2]`, and `d[3:0]` of a wider d) is lines of the variable `d`
        let (base, bit, w) = match parse_name(e) { Ok(n) if e.contains('[') => { let (l, h) = n.bits().unwrap_or((0, 0)); (n.base().to_string(), Some(l), h - l + 1) } _ => (e.clone(), None, 0) };
        let var = vcd.vars.iter().position(|v| v.scope == scope && v.name == base)?;
        let vw = vcd.vars[var].width.max(1);
        if let Some(k) = bit { if k + w > vw || k + w > 64 { return None; } }
        Some(NetVar { var, bit, width: if bit.is_some() { w.min(63) as u8 } else { vw.min(63) as u8 } })
    }).collect()
}

/// The value of a net at `t_ns` (all X before its first change in the dump).
pub fn net_value(vcd: &crate::vcd::Vcd, nv: NetVar, t_ns: f64) -> crate::value4::V4 {
    let v = vcd.value_at(nv.var, t_ns);
    match nv.bit {
        Some(k) if nv.width <= 1 => crate::value4::V4::from_bit(v.bit(k.min(63) as u8)),
        Some(k) => { let m = crate::value4::mask_of(nv.width); crate::value4::V4 { v: (v.v >> k) & m, x: (v.x >> k) & m, z: (v.z >> k) & m } }
        None => v,
    }
}

// ------------------------------------------------------------------------------------------------------------------ module blocks

/// The modules of a Verilog source as blocks (ANSI port lists, as `project::parse_ports` reads them; widths from numbers and parameter defaults).
/// A module that cannot be a block says why: no ANSI port list, or an `inout` port (not supported by the schematic's rule check).
pub fn source_blocks(text: &str) -> Vec<(String, Result<Block, String>)> {
    let clean: String = text.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    crate::project::module_names(text).into_iter().map(|m| {
        // the header: from `module <m>` to the first `;` after its port list
        let head = clean.find(&format!("module {m}")).map(|i| { let r = &clean[i..]; let close = r.find(");").map(|j| j + 2).unwrap_or(r.len()); &r[..close] }).unwrap_or("");
        let has_word = |w: &str| head.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|t| t == w);
        let r = if has_word("inout") { Err("has an inout port (not supported in a schematic)".to_string()) } else {
            let ports = crate::project::parse_ports(text, &m);
            if ports.is_empty() { Err("no ANSI port list found (write `module m (input a, output y);`)".to_string()) }
            else { Ok(Block { module: m.clone(), pins: ports.into_iter().map(|p| BlockPin { name: p.name, out: !p.input, width: p.width.max(1) as u32 }).collect() }) }
        };
        (m, r)
    }).collect()
}

/// The block of another schematic of the project: its ports become the pins (in the order the generated module lists them), so a schematic can be
/// placed in another one before its Verilog has been generated.
pub fn schematic_block(d: &Doc) -> Result<Block, String> {
    if d.ports.is_empty() { return Err("has no ports".into()); }
    if !d.ports.iter().any(|p| p.dir == Dir::Input) { return Err("has no input port".into()); }
    Ok(Block { module: d.module.clone(), pins: d.ports.iter().map(|p| BlockPin { name: p.name.clone(), out: p.dir == Dir::Output, width: p.width.max(1) }).collect() })
}

/// The modules each module of a Verilog text instantiates, among `known` (comments skipped).
pub fn verilog_uses(text: &str, known: &[String]) -> Vec<(String, Vec<String>)> {
    let clean = crate::simnet::strip_comments(text);
    crate::project::module_names(text).into_iter().map(|m| {
        let body = clean.find(&format!("module {m}")).map(|i| { let r = &clean[i..]; &r[..r.find("endmodule").unwrap_or(r.len())] }).unwrap_or("");
        let mut u: Vec<String> = crate::simnet::instances_of(body, known).into_iter().map(|(t, _)| t).collect();
        u.sort(); u.dedup();
        (m, u)
    }).collect()
}

/// The modules a schematic places as blocks.
pub fn schematic_uses(d: &Doc) -> Vec<String> {
    let mut u: Vec<String> = d.parts.iter().filter_map(|p| p.block.as_ref().map(|b| b.module.clone())).collect();
    u.sort(); u.dedup();
    u
}

/// The chain of modules by which `from` contains `target` (`[from, .., target]`), if it does; `uses` gives each module's direct children.
pub fn containment(uses: &std::collections::HashMap<String, Vec<String>>, from: &str, target: &str) -> Option<Vec<String>> {
    let mut prev: std::collections::HashMap<String, String> = Default::default();
    let mut todo = std::collections::VecDeque::from([from.to_string()]);
    let mut seen = std::collections::HashSet::from([from.to_string()]);
    while let Some(m) = todo.pop_front() {
        for c in uses.get(&m).into_iter().flatten() {
            if c == target {
                let mut chain = vec![target.to_string(), m.clone()];
                let mut k = m.clone();
                while let Some(p) = prev.get(&k) { chain.push(p.clone()); k = p.clone(); }
                chain.reverse();
                return Some(chain);
            }
            if seen.insert(c.clone()) { prev.insert(c.clone(), m.clone()); todo.push_back(c.clone()); }
        }
    }
    None
}

// ------------------------------------------------------------------------------------------------------------------ cross-probe with the RTL viewer

/// The part a line of generated Verilog draws: `not U1 (...)`, `add4 U2 (...)`, `always ... begin : U3 ...`, `assign y = ...; // U4`.
pub fn part_of_line(l: &str) -> Option<String> {
    let t = l.trim();
    if let Some(i) = t.find("begin : ") { return t[i + 8..].split_whitespace().next().filter(|s| is_ident(s)).map(str::to_string); }
    if t.starts_with("assign") { return t.rfind("// ").and_then(|i| t[i + 3..].split_whitespace().next()).filter(|s| is_ident(s)).map(str::to_string); }
    let mut w = t.split_whitespace();
    let (a, b) = (w.next()?, w.next()?);
    if matches!(a, "module" | "input" | "output" | "wire" | "reg" | "always" | "endmodule") || a.starts_with("//") || a.starts_with('`') || a.starts_with(')') { return None; }
    let rest = w.next().unwrap_or("");
    (rest.starts_with('(') && is_ident(b)).then(|| b.to_string())
}

/// The line (from 1) of the generated Verilog `v` that draws part `id`.
pub fn part_line(v: &str, id: &str) -> Option<u32> { v.lines().position(|l| part_of_line(l).as_deref() == Some(id)).map(|i| i as u32 + 1) }

// ------------------------------------------------------------------------------------------------------------------ seed from the RTL viewer

/// A first drawing made from a module of the RTL viewer's netlist (GS-18b "New schematic from the RTL viewer"), and what it could not draw.
#[derive(Debug, Clone)]
pub struct Seed { pub doc: Doc, pub skipped: Vec<String> }

/// The module a viewer cell instantiates, from its type: `m`, `$paramod\m\P=...` (read_verilog with parameters), `m$top.u1` (read_slang).
pub fn cell_module(ty: &str) -> Option<String> {
    if let Some(r) = ty.strip_prefix("$paramod") { return r.trim_start_matches('\\').split('\\').next().filter(|s| !s.is_empty()).map(str::to_string); }
    if ty.starts_with('$') { return None; }
    Some(ty.split('$').next().unwrap_or(ty).to_string())
}

/// Names the bits of a viewer net as the drawing will: a port, a slice of a port, another named net or a slice of it (ports first, so that
/// `out_reg` driving `led[7:0]` is drawn as `led[7:0]`), a constant, or a new name `n_<bit>` for bits no name covers.
struct Namer<'a> { names: Vec<(&'a str, &'a [crate::schem::Bit])>, fresh: Vec<(Vec<crate::schem::Bit>, String)>, c0: bool, c1: bool }

impl<'a> Namer<'a> {
    fn new(m: &'a crate::schem::Module) -> Namer<'a> {
        let mut names: Vec<(&str, &[crate::schem::Bit])> = m.ports.iter().map(|p| (p.name.as_str(), p.bits.as_slice())).collect();
        let mut rest: Vec<(&str, &[crate::schem::Bit])> = m.netnames.iter().filter(|(n, _)| !m.ports.iter().any(|p| &p.name == *n) && is_ident(n)).map(|(n, b)| (n.as_str(), b.as_slice())).collect();
        rest.sort_by_key(|(n, _)| (n.len(), n.to_string()));
        names.extend(rest);
        Namer { names, fresh: vec![], c0: false, c1: false }
    }
    fn name(&mut self, bits: &[crate::schem::Bit]) -> Result<String, String> {
        use crate::schem::{C0, C1};
        if bits.is_empty() { return Err("no bits".into()); }
        if bits.iter().any(|b| *b < 0) {
            return match bits { [C0] => { self.c0 = true; Ok("const_0".into()) } [C1] => { self.c1 = true; Ok("const_1".into()) } _ => Err("a constant of more than one bit, or x/z".into()) };
        }
        for (n, nb) in &self.names {
            if *nb == bits { return Ok(n.to_string()); }
            if nb.len() > bits.len() {
                if let Some(o) = nb.windows(bits.len()).position(|w| w == bits) {
                    return Ok(if bits.len() == 1 { format!("{n}[{o}]") } else { format!("{n}[{}:{o}]", o + bits.len() - 1) });
                }
            }
        }
        if let Some((_, n)) = self.fresh.iter().find(|(b, _)| b == bits) { return Ok(n.clone()); }
        if bits.iter().any(|b| self.names.iter().any(|(_, nb)| nb.contains(b)) || self.fresh.iter().any(|(fb, _)| fb.contains(b))) {
            return Err("its bits belong to several nets (a concatenation)".into());
        }
        let n = format!("n_{}", bits[0]);
        self.fresh.push((bits.to_vec(), n.clone()));
        Ok(n)
    }
}

/// Makes a first drawing of module `m` of the viewer's netlist, named `name`: its ports; its instances of the project's modules as blocks
/// (`blocks`: the project's modules that can be blocks); one-bit-per-line gates, 2:1 multiplexers and flip-flops (`$dff`, `$dffe`, `$sdff`,
/// `$sdffe` with a rising clock and active-high enable and reset; a bus-wide cell becomes one part per line); constants as VCC and GND. Every
/// pin gets a short stub with the label of its net, so the drawing is connected by names; parts stand in columns by their distance from the
/// inputs. Everything else (arithmetic, comparisons, memories, wide multiplexers, assignments that make no cell) is listed in `skipped` and in a
/// note on the sheet: the drawing is a start, not a translation.
pub fn seed_from_netlist(m: &crate::schem::Module, blocks: &[Block], name: &str) -> Seed {
    use crate::schem::Dir as SD;
    let mut skipped: Vec<String> = vec![];
    let mut namer = Namer::new(m);
    let mut d = Doc::new(name);
    let mut ids: HashSet<String> = HashSet::new();
    let mut next_u = 0usize;
    let mut fresh_id = |want: &str, ids: &mut HashSet<String>| -> String {
        if is_ident(want) && !want.starts_with('$') && ids.insert(want.to_string()) { return want.to_string(); }
        loop { next_u += 1; let id = format!("U{next_u}"); if ids.insert(id.clone()) { return id; } }
    };
    let param = |c: &crate::schem::Cell, k: &str| -> Option<u64> { c.params.get(k).and_then(|v| u64::from_str_radix(v.trim(), 2).ok().or_else(|| v.trim().parse().ok())) };
    let conn = |c: &crate::schem::Cell, p: &str| -> Option<Vec<crate::schem::Bit>> { c.conns.iter().find(|x| x.port == p).map(|x| x.bits.clone()) };
    // (part, [(pin, net)])
    let mut plan: Vec<(Part, Vec<(String, String)>)> = vec![];
    for c in &m.cells {
        let what = format!("{} ({})", c.name.trim_start_matches('\\'), c.ty);
        let gate = match c.ty.as_str() { "$not" | "$logic_not" => Some(Prim::Not), "$and" | "$logic_and" => Some(Prim::And), "$or" | "$logic_or" => Some(Prim::Or), "$xor" => Some(Prim::Xor), "$xnor" => Some(Prim::Xnor), _ => None };
        if let Some(prim) = gate {
            let y = conn(c, "Y").unwrap_or_default();
            let a = conn(c, "A").unwrap_or_default();
            let b = conn(c, "B");
            let logic = c.ty.starts_with("$logic");
            if y.is_empty() || a.len() != y.len() || b.as_ref().map_or(false, |b| b.len() != y.len()) || (logic && y.len() != 1) { skipped.push(format!("{what}: inputs and output of different widths")); continue; }
            let base = fresh_id(c.name.trim_start_matches('\\'), &mut ids);
            for k in 0..y.len() {
                let id = if y.len() == 1 { base.clone() } else { fresh_id(&format!("{base}_{k}"), &mut ids) };
                let mut nets = vec![("y".to_string(), namer.name(&y[k..=k])), ("a".to_string(), namer.name(&a[k..=k]))];
                if let Some(b) = &b { nets.push(("b".to_string(), namer.name(&b[k..=k]))); }
                match nets.iter().find_map(|(_, r)| r.as_ref().err().cloned()) {
                    Some(e) => skipped.push(format!("{what}: {e}")),
                    None => plan.push((Part::new(&id, prim, 0, 0), nets.into_iter().map(|(p, r)| (p, r.unwrap())).collect())),
                }
            }
            continue;
        }
        if c.ty == "$mux" {
            let (y, a, b, s) = (conn(c, "Y").unwrap_or_default(), conn(c, "A").unwrap_or_default(), conn(c, "B").unwrap_or_default(), conn(c, "S").unwrap_or_default());
            if s.len() != 1 || y.is_empty() || a.len() != y.len() || b.len() != y.len() { skipped.push(format!("{what}: not a 2:1 multiplexer of equal widths")); continue; }
            let base = fresh_id(c.name.trim_start_matches('\\'), &mut ids);
            for k in 0..y.len() {
                let id = if y.len() == 1 { base.clone() } else { fresh_id(&format!("{base}_{k}"), &mut ids) };
                let nets = vec![("y".to_string(), namer.name(&y[k..=k])), ("i0".to_string(), namer.name(&a[k..=k])), ("i1".to_string(), namer.name(&b[k..=k])), ("s".to_string(), namer.name(&s))];
                match nets.iter().find_map(|(_, r)| r.as_ref().err().cloned()) {
                    Some(e) => skipped.push(format!("{what}: {e}")),
                    None => plan.push((Part::new(&id, Prim::Mux2, 0, 0), nets.into_iter().map(|(p, r)| (p, r.unwrap())).collect())),
                }
            }
            continue;
        }
        if matches!(c.ty.as_str(), "$dff" | "$dffe" | "$sdff" | "$sdffe") {
            let (q, dd, clk) = (conn(c, "Q").unwrap_or_default(), conn(c, "D").unwrap_or_default(), conn(c, "CLK").unwrap_or_default());
            let en = conn(c, "EN");
            let srst = conn(c, "SRST");
            let rising = param(c, "CLK_POLARITY").unwrap_or(1) == 1 && param(c, "EN_POLARITY").unwrap_or(1) == 1 && param(c, "SRST_POLARITY").unwrap_or(1) == 1;
            if !rising || q.is_empty() || dd.len() != q.len() || clk.len() != 1 { skipped.push(format!("{what}: a falling clock or an active-low enable or reset")); continue; }
            let rv = c.params.get("SRST_VALUE").map(|v| v.trim().chars().rev().collect::<Vec<char>>()).unwrap_or_default();
            let base = fresh_id(c.name.trim_start_matches('\\'), &mut ids);
            for k in 0..q.len() {
                let id = if q.len() == 1 { base.clone() } else { fresh_id(&format!("{base}_{k}"), &mut ids) };
                let mut nets = vec![("q".to_string(), namer.name(&q[k..=k])), ("d".to_string(), namer.name(&dd[k..=k])), ("clk".to_string(), namer.name(&clk))];
                if let Some(e) = &en { nets.push(("en".to_string(), namer.name(e))); }
                if let Some(r) = &srst { nets.push(("rst".to_string(), namer.name(r))); }
                match nets.iter().find_map(|(_, r)| r.as_ref().err().cloned()) {
                    Some(e) => skipped.push(format!("{what}: {e}")),
                    None => {
                        let mut p = Part::new(&id, Prim::Dff, 0, 0);
                        p.init = (rv.get(k) == Some(&'1')) as u8;
                        plan.push((p, nets.into_iter().map(|(p, r)| (p, r.unwrap())).collect()));
                    }
                }
            }
            continue;
        }
        let Some(mname) = cell_module(&c.ty) else { skipped.push(format!("{what}: no schematic symbol for this kind of cell")); continue };
        let Some(b) = blocks.iter().find(|b| b.module == mname) else { skipped.push(format!("{what}: module {mname} is not a module of the project that can be a block")); continue };
        let mut nets = vec![];
        let mut bad = None;
        for x in &c.conns {
            let Some(pin) = b.pins.iter().find(|p| p.name == x.port) else { bad = Some(format!("{mname} has no pin `{}`", x.port)); break };
            if pin.width as usize != x.bits.len() { bad = Some(format!("pin `{}` is {} bits in the source, {} in the netlist (parameters?)", x.port, pin.width, x.bits.len())); break; }
            // an open output of an instance has fresh bits that nothing reads: leave the pin open
            let unread = x.dir == SD::Out && !m.cells.iter().any(|o| o.conns.iter().any(|oc| oc.dir != SD::Out && oc.bits.iter().any(|bb| x.bits.contains(bb)))) && !m.ports.iter().any(|p| p.bits.iter().any(|bb| x.bits.contains(bb)));
            if unread { continue; }
            match namer.name(&x.bits) { Ok(n) => nets.push((x.port.clone(), n)), Err(e) => { bad = Some(format!("pin `{}`: {e}", x.port)); break; } }
        }
        if let Some(e) = bad { skipped.push(format!("{what}: {e}")); continue; }
        if c.ty.starts_with("$paramod") { skipped.push(format!("{what}: placed with the module's default parameters; the source sets others, check them")); }
        plan.push((Part::new_block(&fresh_id(c.name.trim_start_matches('\\'), &mut ids), b.clone(), 0, 0), nets));
    }
    if namer.c0 { plan.push((Part::new(&fresh_id("gnd0", &mut ids), Prim::Gnd, 0, 0), vec![("y".into(), "const_0".into())])); }
    if namer.c1 { plan.push((Part::new(&fresh_id("vcc1", &mut ids), Prim::Vcc, 0, 0), vec![("y".into(), "const_1".into())])); }
    // output port lines that no drawn part drives (an assignment that made no cell)
    let driven: HashSet<crate::schem::Bit> = m.cells.iter().flat_map(|c| c.conns.iter().filter(|x| x.dir == SD::Out).flat_map(|x| x.bits.iter().copied())).collect();
    for p in m.ports.iter().filter(|p| p.dir == SD::Out) {
        let open: Vec<usize> = (0..p.bits.len()).filter(|k| !driven.contains(&p.bits[*k])).collect();
        if !open.is_empty() { skipped.push(format!("output {}: {} line(s) are not driven by a cell (an assign from an input or a constant): draw them", p.name, open.len())); }
    }
    for p in m.ports.iter().filter(|p| p.dir == SD::InOut) { skipped.push(format!("port {}: inout ports are not drawn", p.name)); }

    // ---- columns: distance from the inputs (a flip-flop starts a new path), at most one column per part
    let n = plan.len();
    let outs: Vec<HashSet<String>> = plan.iter().map(|(p, nets)| nets.iter().filter(|(pin, _)| p.pin_defs().iter().any(|q| q.name == *pin && q.out)).map(|(_, n)| n.clone()).collect()).collect();
    let ins: Vec<Vec<String>> = plan.iter().map(|(p, nets)| nets.iter().filter(|(pin, _)| p.pin_defs().iter().any(|q| q.name == *pin && !q.out)).map(|(_, n)| n.clone()).collect()).collect();
    let base_of = |s: &str| parse_name(s).map(|x| x.base().to_string()).unwrap_or_else(|_| s.to_string());
    let mut depth = vec![0usize; n];
    for _ in 0..n {
        let mut changed = false;
        for i in 0..n {
            for j in 0..n {
                if i == j || plan[j].0.prim.is_ff() { continue; }
                if ins[i].iter().any(|a| outs[j].iter().any(|o| o == a || base_of(o) == base_of(a))) && depth[i] < (depth[j] + 1).min(n) { depth[i] = (depth[j] + 1).min(n); changed = true; }
            }
        }
        if !changed { break; }
    }
    let mut cols: Vec<usize> = depth.clone(); cols.sort(); cols.dedup();
    let mut x = 0;
    for &c in &cols {
        let members: Vec<usize> = (0..n).filter(|&i| depth[i] == c).collect();
        let w = members.iter().map(|&i| { let (x0, _, x1, _) = plan[i].0.body(); x1 - x0 }).max().unwrap_or(4);
        let mut y = 0;
        for &i in &members {
            let (_, y0, _, y1) = plan[i].0.body();
            plan[i].0.x = x; plan[i].0.y = y - y0;
            y += (y1 - y0) + 4;
        }
        x += w + 16;
    }
    let right = x;
    // ---- parts with their stubs and labels
    for (p, nets) in plan {
        for (def, (px, py)) in p.pins() {
            let Some((_, net)) = nets.iter().find(|(n, _)| *n == def.name) else { continue };
            let (dx, dy) = { let (ox, oy) = xform(if def.out { 1 } else { -1 }, 0, p.rot, p.flip); (ox, oy) };
            // pins on the top or bottom edge (a multiplexer's select) get a vertical stub
            let vertical = def.dx != 0 && !def.out && !(p.prim == Prim::Inst);
            let (ex, ey) = if vertical { (px, py + 2) } else { (px + 2 * dx, py + 2 * dy) };
            let w = def.width.max(1);
            if w > 1 { d.bus(&[(px, py), (ex, ey)]); } else { d.wire(&[(px, py), (ex, ey)]); }
            d.label(net, ex, ey);
        }
        d.parts.push(p);
    }
    // ---- ports: inputs left, outputs right, each with a stub (a port names its net)
    let (mut yi, mut yo) = (0, 0);
    let mut k = 0;
    for p in &m.ports {
        if p.dir == SD::InOut { continue; }
        k += 1;
        let mut port = if p.dir == SD::In { let q = Port::new(&format!("P{k}"), &p.name, Dir::Input, -16, yi); yi += 4; q } else { let q = Port::new(&format!("P{k}"), &p.name, Dir::Output, right + 4, yo); yo += 4; q };
        port.width = p.bits.len().max(1) as u32;
        let (a, b) = if port.dir == Dir::Input { ((port.x + 3, port.y), (port.x + 5, port.y)) } else { ((port.x - 2, port.y), (port.x, port.y)) };
        if port.width > 1 { d.bus(&[a, b]); } else { d.wire(&[a, b]); }
        d.ports.push(port);
    }
    if !skipped.is_empty() {
        let text = format!("Made from the RTL viewer's netlist of {}. Not drawn ({}): {}", m.name, skipped.len(), skipped.join("; "));
        d.notes.push(Note { text, x: -16, y: -6, extra: vec![] });
    }
    Seed { doc: d, skipped }
}

pub fn ref_text(r: &Ref) -> String { match r { Ref::Part(id) => id.clone(), Ref::Port(id) => format!("port {id}"), Ref::Label(i) => format!("label {}", i + 1) } }

// ------------------------------------------------------------------------------------------------------------------ Verilog export

fn range(w: u32) -> String { if w > 1 { format!("[{}:0] ", w - 1) } else { String::new() } }
fn bit(v: u8) -> &'static str { if v != 0 { "1'b1" } else { "1'b0" } }

/// The module text (no header). Deterministic: the same netlist gives the same bytes.
pub fn render(n: &Netlist) -> String {
    let mut s = String::from("`default_nettype none\n");
    if n.ports.is_empty() { s.push_str(&format!("module {};\n", n.module)); } else {
        s.push_str(&format!("module {} (\n", n.module));
        let lines: Vec<String> = n.ports.iter().map(|p| {
            let kind = if p.init.is_some() { "reg " } else { "wire" };
            let init = p.init.map(|v| format!(" = {}", bit(v))).unwrap_or_default();
            format!("    {} {} {}{}{}", if p.out { "output" } else { "input " }, kind, range(p.width), p.name, init)
        }).collect();
        s.push_str(&lines.join(",\n"));
        s.push_str("\n);\n");
    }
    for w in &n.wires {
        match w.init { Some(v) => s.push_str(&format!("    reg {}{} = {};\n", range(w.width), w.name, bit(v))), None => s.push_str(&format!("    wire {}{};\n", range(w.width), w.name)) }
    }
    let init_of = |name: &str| n.ports.iter().find(|p| p.name == name).and_then(|p| p.init).or_else(|| n.wires.iter().find(|w| w.name == name).and_then(|w| w.init)).unwrap_or(0);
    for c in &n.cells {
        let get = |k: &str| c.conns.iter().find(|x| x.0 == k).map(|x| x.1.as_str());
        let g = |k: &str| get(k).unwrap_or("1'bx");
        match c.prim {
            p if p.is_gate() => s.push_str(&format!("    {} {} ({});\n", p.name(), c.id, c.conns.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join(", "))),
            Prim::Dff => {
                let (q, dd) = (g("q"), g("d"));
                let iv = bit(init_of(q));
                let body = match (get("rst"), get("en")) {
                    (Some(r), Some(e)) => format!("if ({r}) {q} <= {iv}; else if ({e}) {q} <= {dd};"),
                    (Some(r), None) => format!("if ({r}) {q} <= {iv}; else {q} <= {dd};"),
                    (None, Some(e)) => format!("if ({e}) {q} <= {dd};"),
                    (None, None) => format!("{q} <= {dd};"),
                };
                s.push_str(&format!("    always @(posedge {}) begin : {} {} end\n", g("clk"), c.id, body));
            }
            Prim::Tff => {
                let (q, t) = (g("q"), g("t"));
                let iv = bit(init_of(q));
                let body = match get("rst") { Some(r) => format!("if ({r}) {q} <= {iv}; else {q} <= {q} ^ {t};"), None => format!("{q} <= {q} ^ {t};") };
                s.push_str(&format!("    always @(posedge {}) begin : {} {} end\n", g("clk"), c.id, body));
            }
            Prim::Mux2 => s.push_str(&format!("    assign {} = {} ? {} : {}; // {}\n", g("y"), g("s"), g("i1"), g("i0"), c.id)),
            Prim::Mux4 => s.push_str(&format!("    assign {} = {} ? ({} ? {} : {}) : ({} ? {} : {}); // {}\n", g("y"), g("s1"), g("s0"), g("i3"), g("i2"), g("s0"), g("i1"), g("i0"), c.id)),
            Prim::Vcc | Prim::Gnd => s.push_str(&format!("    assign {} = {}; // {}\n", g("y"), if c.prim == Prim::Vcc { "1'b1" } else { "1'b0" }, c.id)),
            // a module block: named connections, so the source's port order does not matter; an unconnected output is left out
            Prim::Inst => s.push_str(&format!("    {} {} ({});\n", c.module, c.id, c.conns.iter().map(|(k, v)| format!(".{k}({v})")).collect::<Vec<_>>().join(", "))),
            _ => {}
        }
    }
    for (l, r) in &n.assigns { s.push_str(&format!("    assign {l} = {r};\n")); }
    s.push_str("endmodule\n`default_nettype wire\n");
    s
}

pub const HEADER_LINES: usize = 3;

/// The generated `.v`: a three-line header (source name, SHA-256 of the `.simsch` text, SHA-256 of the module text below) and the module.
/// Refused with the ERC list when the drawing has an error.
pub fn export(d: &Doc, src_name: &str, src_text: &str) -> Result<String, Vec<Erc>> {
    let a = analyse(d);
    if a.errors() > 0 { return Err(a.erc.into_iter().filter(|e| e.sev == Sev::Error).collect()); }
    let body = render(&a.netlist);
    Ok(format!("// {}.v -- generated by SIMILERA from {src_name}; edits are overwritten when the schematic is saved.\n// source-sha256: {}\n// body-sha256: {}\n{body}",
        d.module, crate::pack::sha256_hex(src_text.as_bytes()), crate::pack::sha256_hex(body.as_bytes())))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenState { NotGenerated, Clean { source_sha: String }, Edited }

/// Whether a `.v` text is an unedited export (the body hash matches) or was changed by hand.
pub fn generated_state(v_text: &str) -> GenState {
    let v = v_text.replace("\r\n", "\n");
    let mut it = v.splitn(HEADER_LINES + 1, '\n');
    let (Some(h1), Some(h2), Some(h3)) = (it.next(), it.next(), it.next()) else { return GenState::NotGenerated };
    if !h1.contains("generated by SIMILERA from") { return GenState::NotGenerated; }
    let (Some(src), Some(body_sha)) = (h2.strip_prefix("// source-sha256: "), h3.strip_prefix("// body-sha256: ")) else { return GenState::Edited };
    if crate::pack::sha256_hex(it.next().unwrap_or("").as_bytes()) == body_sha.trim() { GenState::Clean { source_sha: src.trim().into() } } else { GenState::Edited }
}

// ---- the generated `.v` beside the schematic (step S4; author's answers A1 and A4 of report 56)

/// What `generate` did.
#[derive(Clone, Debug, PartialEq)]
pub enum Gen {
    /// The `.v` was written (new or changed); its path and text.
    Written(std::path::PathBuf, String),
    /// The `.v` already holds exactly this export; nothing written.
    Same(std::path::PathBuf),
    /// ERC errors: nothing written (an older `.v` stays as it was).
    Refused(Vec<Erc>),
    /// The `.v` exists and was changed by hand (`foreign`: it was never generated by SIMILERA); nothing written unless `overwrite`.
    HandEdited { path: std::path::PathBuf, foreign: bool },
    /// The `.simsch` text cannot be read (SCH-008), or the `.v` cannot be read or written.
    Failed(String),
}

/// Where the generated Verilog of a schematic goes: `<module>.v` in the schematic's folder (the same rule as `similera-cli simsch export`).
pub fn gen_path(simsch_path: &std::path::Path, d: &Doc) -> std::path::PathBuf { simsch_path.with_file_name(format!("{}.v", d.module)) }

/// Writes the generated `.v` of the schematic text `text` (saved at `simsch_path`). Never overwrites a `.v` that was edited by hand or that SIMILERA did
/// not write, unless `overwrite` is set (the Overwrite answer of A4); never merges. The export is checked to read back as the same netlist first.
pub fn generate(simsch_path: &std::path::Path, text: &str, overwrite: bool) -> Gen {
    let d = match parse(text) { Ok(d) => d, Err(e) => return Gen::Failed(format!("[SCH-008] {}: {e}", simsch_path.display())) };
    let name = simsch_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let v = match export(&d, &name, text) { Ok(v) => v, Err(errs) => return Gen::Refused(errs) };
    match read_export(&v) {
        Ok(n) if n == analyse(&d).netlist => {}
        Ok(_) => return Gen::Failed("internal error: the export does not read back as the same netlist".into()),
        Err(e) => return Gen::Failed(format!("internal error: the export does not read back: {e}")),
    }
    let out = gen_path(simsch_path, &d);
    if out.fs_exists() {
        let old = match crate::fsx::read_to_string(&out) { Ok(t) => t, Err(e) => return Gen::Failed(format!("cannot read {}: {e}", out.display())) };
        if old.replace("\r\n", "\n") == v { return Gen::Same(out); }
        if !overwrite {
            match generated_state(&old) {
                GenState::Clean { .. } => {}
                GenState::Edited => return Gen::HandEdited { path: out, foreign: false },
                GenState::NotGenerated => return Gen::HandEdited { path: out, foreign: true },
            }
        }
    }
    match crate::fsx::write(&out, &v) { Ok(()) => Gen::Written(out, v), Err(e) => Gen::Failed(format!("cannot write {}: {e}", out.display())) }
}

// ---- reader of exactly the exporter's grammar (the round-trip check)

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> { let i = s.find(a)? + a.len(); let j = s[i..].find(b)? + i; Some(&s[i..j]) }

fn split_decl(t: &str) -> (u32, &str) {
    let t = t.trim();
    if let Some(r) = t.strip_prefix('[') { if let Some((rng, rest)) = r.split_once(']') { let w = rng.split(':').next().and_then(|h| h.trim().parse::<u32>().ok()).map(|h| h + 1).unwrap_or(1); return (w, rest.trim()); } }
    (1, t)
}

fn parse_init(t: &str) -> (String, Option<u8>) {
    match t.split_once('=') { Some((n, v)) => (n.trim().to_string(), Some(if v.trim() == "1'b1" { 1 } else { 0 })), None => (t.trim().to_string(), None) }
}

/// Reads a text written by `export` or `render` back into a `Netlist`. Not a Verilog parser: anything else is refused.
pub fn read_export(text: &str) -> Result<Netlist, String> {
    let text = text.replace("\r\n", "\n");
    let mut n = Netlist::default();
    let mut lines = text.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with("//") && !l.starts_with('`')).peekable();
    let head = lines.next().ok_or("empty text")?;
    let rest = head.strip_prefix("module ").ok_or_else(|| format!("expected `module`, found `{head}`"))?;
    if let Some(m) = rest.strip_suffix(';') { n.module = m.trim().into(); } else {
        n.module = rest.trim_end_matches('(').trim().into();
        for l in lines.by_ref() {
            if l == ");" { break; }
            let l = l.trim_end_matches(',');
            let (dir, r) = l.split_once(' ').ok_or_else(|| format!("bad port line `{l}`"))?;
            let r = r.trim();
            let (kind, r) = r.split_once(' ').ok_or_else(|| format!("bad port line `{l}`"))?;
            let (w, r) = split_decl(r);
            let (name, init) = parse_init(r);
            if (kind == "reg") != init.is_some() { return Err(format!("bad port line `{l}`")); }
            n.ports.push(NPort { name, out: dir == "output", width: w, init });
        }
    }
    let mut cells = vec![];
    for l in lines {
        if l == "endmodule" { break; }
        if let Some(r) = l.strip_prefix("wire ") { let (w, r) = split_decl(r.trim_end_matches(';')); n.wires.push(NWire { name: r.trim().into(), width: w, init: None }); continue; }
        if let Some(r) = l.strip_prefix("reg ") { let (w, r) = split_decl(r.trim_end_matches(';')); let (name, init) = parse_init(r); n.wires.push(NWire { name, width: w, init: Some(init.unwrap_or(0)) }); continue; }
        if l.starts_with("always ") {
            let clk = between(l, "posedge ", ")").ok_or("bad always line")?.to_string();
            let after = l.split_once("begin : ").ok_or("bad always line")?.1;
            let (id, body) = after.split_once(' ').ok_or("bad always line")?;
            let body = body.strip_suffix(" end").ok_or("bad always line")?.trim();
            let assign = |t: &str| -> Result<(String, String), String> { let (q, v) = t.trim().trim_end_matches(';').split_once("<=").ok_or("bad assignment")?; Ok((q.trim().to_string(), v.trim().to_string())) };
            let (q, dd): (String, String);
            let (mut en, mut rst) = (None, None);
            if let Some(r) = body.strip_prefix("if (") {
                let (c1, r) = r.split_once(") ").ok_or("bad always body")?;
                match r.split_once(" else ") {
                    Some((_, e)) => {
                        rst = Some(c1.to_string());
                        if let Some(e2) = e.strip_prefix("if (") { let (c2, a) = e2.split_once(") ").ok_or("bad always body")?; en = Some(c2.to_string()); (q, dd) = assign(a)?; } else { (q, dd) = assign(e)?; }
                    }
                    None => { en = Some(c1.to_string()); (q, dd) = assign(r)?; }
                }
            } else { (q, dd) = assign(body)?; }
            // the T form: `q <= q ^ t` (a D input is one net name, never an expression)
            if let Some(t) = dd.strip_prefix(&format!("{q} ^ ")) {
                if en.is_some() { return Err(format!("bad T flip-flop `{l}`")); }
                let mut conns = vec![("q".to_string(), q.clone()), ("t".to_string(), t.to_string()), ("clk".into(), clk)];
                if let Some(r) = rst { conns.push(("rst".into(), r)); }
                cells.push(NCell { id: id.into(), prim: Prim::Tff, conns, module: String::new() });
                continue;
            }
            let mut conns = vec![("q".to_string(), q), ("d".to_string(), dd)];
            if let Some(e) = en { conns.push(("en".into(), e)); }
            conns.push(("clk".into(), clk));
            if let Some(r) = rst { conns.push(("rst".into(), r)); }
            cells.push(NCell { id: id.into(), prim: Prim::Dff, conns, module: String::new() });
            continue;
        }
        if let Some(r) = l.strip_prefix("assign ") {
            let (stmt, id) = match r.split_once("; // ") { Some((s, id)) => (s, Some(id.trim())), None => (r.trim_end_matches(';'), None) };
            let (lhs, rhs) = stmt.split_once(" = ").ok_or_else(|| format!("bad assign `{l}`"))?;
            match id {
                Some(id) if rhs.contains(" ? (") => {
                    // the 4:1 form: s1 ? (s0 ? i3 : i2) : (s0 ? i1 : i0)
                    let (s1, r2) = rhs.split_once(" ? (").ok_or("bad mux4")?;
                    let (hi, lo) = r2.split_once(") : (").ok_or("bad mux4")?;
                    let lo = lo.strip_suffix(')').ok_or("bad mux4")?;
                    let half = |t: &str| -> Result<(String, String, String), String> { let (s, r) = t.split_once(" ? ").ok_or("bad mux4")?; let (a, b) = r.split_once(" : ").ok_or("bad mux4")?; Ok((s.into(), a.into(), b.into())) };
                    let ((s0, i3, i2), (s0b, i1, i0)) = (half(hi)?, half(lo)?);
                    if s0 != s0b { return Err(format!("bad mux4 `{l}`")); }
                    cells.push(NCell { id: id.into(), prim: Prim::Mux4, module: String::new(), conns: vec![("y".into(), lhs.into()), ("i0".into(), i0), ("i1".into(), i1), ("i2".into(), i2), ("i3".into(), i3), ("s0".into(), s0), ("s1".into(), s1.into())] });
                }
                Some(id) if rhs.contains(" ? ") => {
                    let (s, r2) = rhs.split_once(" ? ").ok_or("bad mux")?;
                    let (i1, i0) = r2.split_once(" : ").ok_or("bad mux")?;
                    cells.push(NCell { id: id.into(), prim: Prim::Mux2, module: String::new(), conns: vec![("y".into(), lhs.into()), ("i0".into(), i0.into()), ("i1".into(), i1.into()), ("s".into(), s.into())] });
                }
                Some(id) => cells.push(NCell { id: id.into(), prim: if rhs == "1'b1" { Prim::Vcc } else { Prim::Gnd }, module: String::new(), conns: vec![("y".into(), lhs.into())] }),
                None => n.assigns.push((lhs.into(), rhs.into())),
            }
            continue;
        }
        let (kw, r) = l.split_once(' ').ok_or_else(|| format!("unknown line `{l}`"))?;
        let (id, args) = r.split_once(" (").ok_or_else(|| format!("bad instance `{l}`"))?;
        if !Prim::parse(kw).is_some_and(|p| p.is_gate()) {
            // a module block: `adder4 U3 (.a(x), .s(s[3:0]));` (named connections only)
            if !is_ident(kw) || !is_ident(id) { return Err(format!("unknown line `{l}`")); }
            let args = args.strip_suffix(");").ok_or_else(|| format!("bad instance `{l}`"))?;
            let mut conns = vec![];
            for a in args.split(", ").filter(|a| !a.is_empty()) {
                let (pn, e) = a.strip_prefix('.').and_then(|a| a.split_once('(')).ok_or_else(|| format!("bad connection `{a}` in `{l}`"))?;
                conns.push((pn.to_string(), e.strip_suffix(')').ok_or_else(|| format!("bad connection `{a}` in `{l}`"))?.to_string()));
            }
            cells.push(NCell { id: id.into(), prim: Prim::Inst, conns, module: kw.into() });
            continue;
        }
        let prim = Prim::parse(kw).expect("a gate");
        let args: Vec<String> = args.trim_end_matches(';').trim_end_matches(')').split(", ").map(|a| a.trim().to_string()).collect();
        let defs = pin_defs(prim, (args.len().saturating_sub(1)) as u8);
        if defs.len() != args.len() { return Err(format!("wrong number of terminals in `{l}`")); }
        cells.push(NCell { id: id.into(), prim, module: String::new(), conns: defs.iter().map(|p| p.name.to_string()).zip(args).collect() });
    }
    n.cells = cells;
    Ok(n)
}

// ------------------------------------------------------------------------------------------------------------------ command line

pub const USAGE: &str = "usage: similera-cli simsch erc <file.simsch>   (exit 0 no error, 1 errors, 2 usage or unreadable file)\n       similera-cli simsch export <file.simsch> [--out <file.v>]   (default: <module>.v beside the file; exit 0 written, 1 ERC errors, 2)\n       similera-cli simsch fmt <file.simsch>   (rewrite in the canonical layout)";

fn load(path: &str) -> Result<(Doc, String), i32> {
    let text = match crate::fsx::read_to_string(path) { Ok(t) => t, Err(e) => { eprintln!("Error: [SCH-008] cannot read {path}: {e}"); return Err(2) } };
    match parse(&text) { Ok(d) => Ok((d, text)), Err(e) => { eprintln!("Error: [SCH-008] {path}: {e}"); Err(2) } }
}

fn print_erc(v: &[Erc]) {
    for e in v {
        let refs = if e.refs.is_empty() { String::new() } else { format!(" ({})", e.refs.iter().map(ref_text).collect::<Vec<_>>().join(", ")) };
        println!("{}: [{}] {}{}", e.sev.label(), e.id, e.text, refs);
    }
}

pub fn cli(a: &[String]) -> i32 {
    let (Some(sub), Some(file)) = (a.first(), a.get(1).filter(|f| !f.starts_with("--"))) else { eprintln!("{USAGE}"); return 2 };
    let (d, text) = match load(file) { Ok(x) => x, Err(c) => return c };
    match sub.as_str() {
        "erc" => {
            let an = analyse(&d);
            print_erc(&an.erc);
            println!("{} error(s), {} warning(s)", an.errors(), an.erc.len() - an.errors());
            if an.errors() > 0 { 1 } else { 0 }
        }
        "export" => {
            let src = std::path::Path::new(file);
            let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let out = a.iter().position(|x| x == "--out").and_then(|i| a.get(i + 1)).map(std::path::PathBuf::from)
                .unwrap_or_else(|| src.with_file_name(format!("{}.v", d.module)));
            match export(&d, &name, &text) {
                Ok(v) => {
                    // the round-trip guard: the written text must read back as the same netlist
                    match read_export(&v) { Ok(n) if n == analyse(&d).netlist => {}, Ok(_) => { eprintln!("internal error: the export does not read back as the same netlist"); return 1 } Err(e) => { eprintln!("internal error: the export does not read back: {e}"); return 1 } }
                    if let Err(e) = crate::fsx::write(&out, v) { eprintln!("cannot write {}: {e}", out.display()); return 2; }
                    println!("wrote {}", out.display());
                    0
                }
                Err(errs) => { print_erc(&errs); println!("not exported: {} error(s)", errs.len()); 1 }
            }
        }
        "fmt" => match crate::fsx::write(file, to_text(&d)) { Ok(()) => { println!("wrote {file}"); 0 } Err(e) => { eprintln!("cannot write {file}: {e}"); 2 } },
        _ => { eprintln!("{USAGE}"); 2 }
    }
}

// ------------------------------------------------------------------------------------------------------------------ tests

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The half adder of GS-18 acceptance 1 (five primitives counted as in the spec: two gates, two inputs, two outputs).
    pub(crate) fn half_adder() -> Doc {
        let mut d = Doc::new("half_adder");
        d.ports = vec![Port::new("P1", "a", Dir::Input, 0, 2), Port::new("P2", "b", Dir::Input, 0, 6), Port::new("P3", "s", Dir::Output, 20, 2), Port::new("P4", "c", Dir::Output, 20, 10)];
        d.parts = vec![Part::new("U1", Prim::Xor, 10, 0), Part::new("U2", Prim::And, 10, 8)];
        d.wire(&[(3, 2), (6, 2), (6, 1), (10, 1)]);
        d.wire(&[(6, 2), (6, 9), (10, 9)]);
        d.wire(&[(3, 6), (8, 6), (8, 3), (10, 3)]);
        d.wire(&[(8, 6), (8, 11), (10, 11)]);
        d.wire(&[(16, 2), (20, 2)]);
        d.wire(&[(16, 10), (20, 10)]);
        d
    }

    /// A D flip-flop and an inverter: divide by two (GS-18 acceptance 2). The inverter is turned 180 degrees in the feedback path.
    pub(crate) fn div2() -> Doc {
        let mut d = Doc::new("div2");
        d.ports = vec![Port::new("P1", "clk", Dir::Input, 0, 10), Port::new("P2", "q", Dir::Output, 28, 5)];
        let mut inv = Part::new("U2", Prim::Not, 24, 2);
        inv.rot = 2;
        d.parts = vec![Part::new("U1", Prim::Dff, 10, 4), inv];
        d.wire(&[(16, 5), (28, 5)]);
        d.wire(&[(26, 5), (26, 1), (24, 1)]);
        d.wire(&[(20, 1), (8, 1), (8, 5), (10, 5)]);
        d.wire(&[(3, 10), (6, 10), (6, 9), (10, 9)]);
        d
    }

    #[test]
    fn pins_follow_rotation_and_flip() {
        assert_eq!(xform(4, 1, 0, false), (4, 1));
        assert_eq!(xform(4, 1, 1, false), (-1, 4));
        assert_eq!(xform(4, 1, 2, false), (-4, -1));
        assert_eq!(xform(4, 1, 3, false), (1, -4));
        assert_eq!(xform(4, 1, 0, true), (-4, 1));
        let mut p = Part::new("U1", Prim::Not, 24, 2);
        p.rot = 2;
        let pins = p.pins();
        assert_eq!((pins[0].0.name.as_str(), pins[0].1), ("y", (20, 1)));
        assert_eq!((pins[1].0.name.as_str(), pins[1].1), ("a", (24, 1)));
        assert_eq!(pin_defs(Prim::Nand, 4).len(), 5);
        assert_eq!(pin_defs(Prim::Nand, 9).len(), 5, "clamped to four inputs");
    }

    #[test]
    fn half_adder_exports_two_gate_primitives_and_is_clean() {
        let d = half_adder();
        let a = analyse(&d);
        assert!(a.erc.is_empty(), "{:?}", a.erc);
        assert_eq!(render(&a.netlist), "`default_nettype none\nmodule half_adder (\n    input  wire a,\n    input  wire b,\n    output wire s,\n    output wire c\n);\n    xor U1 (s, a, b);\n    and U2 (c, a, b);\nendmodule\n`default_nettype wire\n");
    }

    /// A 4:1 multiplexer whose pins touch ports directly (a port's pin is at the tip of an input flag, at the back of an output flag).
    pub(crate) fn mux4() -> Doc {
        let mut d = Doc::new("mux4_demo");
        d.parts.push(Part::new("U1", Prim::Mux4, 0, 0));
        for (k, y) in [1, 3, 5, 7].iter().enumerate() { d.ports.push(Port::new(&format!("P{}", k + 1), &format!("i{k}"), Dir::Input, -3, *y)); }
        d.ports.push(Port::new("P5", "s0", Dir::Input, 0, 9));
        d.ports.push(Port::new("P6", "s1", Dir::Input, -1, 9));
        d.ports.push(Port::new("P7", "y", Dir::Output, 5, 4));
        d
    }

    #[test]
    fn mux4_exports_one_assign_and_reads_back() {
        let d = mux4();
        let a = analyse(&d);
        assert_eq!(a.errors(), 0, "{:?}", a.erc);
        let v = render(&a.netlist);
        assert!(v.contains("    assign y = s1 ? (s0 ? i3 : i2) : (s0 ? i1 : i0); // U1\n"), "{v}");
        assert_eq!(read_export(&v).unwrap(), a.netlist);
        assert_eq!(Prim::parse("mux4"), Some(Prim::Mux4));
        // an open select is an error like any required input
        let mut open = mux4(); open.ports.remove(5);
        assert!(analyse(&open).erc.iter().any(|e| e.id == "SCH-003"), "{:?}", analyse(&open).erc);
    }

    pub(crate) fn tff() -> Doc {
        let mut d = Doc::new("tff_demo");
        let mut ff = Part::new("U1", Prim::Tff, 0, 0); ff.init = 1;
        d.parts.push(ff);
        for (k, (n, y)) in [("t", 1), ("clk", 3), ("rst", 5)].iter().enumerate() { d.ports.push(Port::new(&format!("P{}", k + 1), n, Dir::Input, -3, *y)); }
        d.ports.push(Port::new("P4", "q", Dir::Output, 6, 1));
        d
    }

    /// Two tristate buffers drive one output: a shared net, so no multi-driver error.
    pub(crate) fn tbuf2() -> Doc {
        let mut d = Doc::new("tbuf_demo");
        d.parts.push(Part::new("U1", Prim::Tbuf, 0, 0));
        d.parts.push(Part::new("U2", Prim::Tbuf, 0, 10));
        d.ports.push(Port::new("P1", "a", Dir::Input, -3, 1));
        d.ports.push(Port::new("P2", "b", Dir::Input, -3, 11));
        d.ports.push(Port::new("P3", "ea", Dir::Input, -3, 4));
        d.ports.push(Port::new("P4", "eb", Dir::Input, -3, 14));
        d.ports.push(Port::new("P5", "y", Dir::Output, 4, 1));
        d.wire(&[(4, 1), (4, 11)]);
        d.wire(&[(0, 4), (2, 4), (2, 3)]);
        d.wire(&[(0, 14), (2, 14), (2, 13)]);
        d
    }

    #[test]
    fn t_flip_flop_and_tristate_buffers_export_and_read_back() {
        let d = tff();
        let a = analyse(&d);
        assert_eq!(a.errors(), 0, "{:?}", a.erc);
        let v = render(&a.netlist);
        assert!(v.contains("output reg  q = 1'b1"), "{v}");
        assert!(v.contains("    always @(posedge clk) begin : U1 if (rst) q <= 1'b1; else q <= q ^ t; end\n"), "{v}");
        assert_eq!(read_export(&v).unwrap(), a.netlist);
        let mut no_rst = tff(); no_rst.ports.remove(2);
        let a2 = analyse(&no_rst);
        assert_eq!(a2.errors(), 0, "reset is optional: {:?}", a2.erc);
        assert_eq!(read_export(&render(&a2.netlist)).unwrap(), a2.netlist);
        assert!(to_text(&d).contains("\"prim\": \"tff\", \"init\": 1"), "{}", to_text(&d));
        assert_eq!(parse(&to_text(&d)).unwrap(), d);

        let d = tbuf2();
        let a = analyse(&d);
        assert_eq!(a.errors(), 0, "tristate drivers may share a net: {:?}", a.erc);
        let v = render(&a.netlist);
        assert!(v.contains("    bufif1 U1 (y, a, ea);\n") && v.contains("    bufif1 U2 (y, b, eb);\n"), "{v}");
        assert_eq!(read_export(&v).unwrap(), a.netlist);
        // a tristate buffer and an ordinary driver on one net is still a clash
        let mut mixed = tbuf2(); mixed.parts[1].prim = Prim::Buf;
        assert!(analyse(&mixed).erc.iter().any(|e| e.id == "SCH-002"), "{:?}", analyse(&mixed).erc);
    }

    pub(crate) const ADD4_V: &str = "// a 4-bit adder\nmodule add4 #(parameter W = 4) (\n    input  wire [W-1:0] a, b,\n    input  wire cin,\n    output wire [W-1:0] s,\n    output wire cout\n);\n    assign {cout, s} = a + b + cin;\nendmodule\nmodule pad (inout x);\nendmodule\n";

    /// Two adder blocks: U1's sum feeds U2's `a` over an unnamed 4-bit net; U1's carry out stays open.
    pub(crate) fn add_chain() -> Doc {
        let b = source_blocks(ADD4_V).into_iter().next().unwrap().1.unwrap();
        let mut d = Doc::new("chain");
        d.parts.push(Part::new_block("U1", b.clone(), 0, 0));
        d.parts.push(Part::new_block("U2", b, 20, 0));
        let mut pa = Port::new("P1", "A", Dir::Input, -3, 1); pa.width = 4;
        let mut pb = Port::new("P2", "B", Dir::Input, -3, 3); pb.width = 4;
        let mut ps = Port::new("P4", "S", Dir::Output, 32, 1); ps.width = 4;
        d.ports.extend([pa, pb, Port::new("P3", "cin", Dir::Input, -3, 5), ps]);
        d.wire(&[(12, 1), (20, 1)]);
        d.label("B[3:0]", 20, 3);
        d.label("cin", 20, 5);
        d
    }

    #[test]
    fn module_blocks_read_from_source_export_named_connections_and_read_back() {
        let found = source_blocks(ADD4_V);
        assert_eq!(found.len(), 2);
        let b = found[0].1.as_ref().unwrap();
        assert_eq!(b.pins.iter().map(|p| (p.label(), p.out)).collect::<Vec<_>>(), vec![("a[3:0]".into(), false), ("b[3:0]".into(), false), ("cin".into(), false), ("s[3:0]".into(), true), ("cout".into(), true)]);
        assert_eq!(b.size(), (12, 6));
        assert!(found[1].1.as_ref().unwrap_err().contains("inout"));

        let d = add_chain();
        let a = analyse(&d);
        assert_eq!(a.erc, vec![], "an open block output is allowed");
        let v = render(&a.netlist);
        assert!(v.contains("    wire [3:0] n1;\n"), "the unnamed net takes the pins' width: {v}");
        assert!(v.contains("    add4 U1 (.a(A), .b(B), .cin(cin), .s(n1));\n    add4 U2 (.a(n1), .b(B), .cin(cin), .s(S));\n"), "{v}");
        assert_eq!(read_export(&v).unwrap(), a.netlist);
        let t = to_text(&d);
        assert!(t.contains("\"prim\": \"inst\", \"module\": \"add4\", \"pins\": [{\"name\": \"a\", \"dir\": \"input\", \"width\": 4}"), "{t}");
        assert_eq!(parse(&t).unwrap(), d);
        assert_eq!(to_text(&parse(&t).unwrap()), t);

        // a required block input left open floats; a one-bit net on a bus pin and a block of the module itself are errors
        let mut open = add_chain(); open.ports.retain(|p| p.name != "cin"); open.labels.pop();
        assert!(analyse(&open).erc.iter().any(|e| e.id == "SCH-003" && e.text.contains("U1")), "{:?}", analyse(&open).erc);
        let mut narrow = add_chain(); narrow.ports[0].width = 1;
        assert!(analyse(&narrow).erc.iter().any(|e| e.id == "SCH-004" && e.text.contains("pin `a` of U1 is 4 bits")), "{:?}", analyse(&narrow).erc);
        let mut selfish = add_chain(); selfish.module = "add4".into();
        assert!(analyse(&selfish).erc.iter().any(|e| e.id == "SCH-005" && e.text.contains("cannot contain itself")), "{:?}", analyse(&selfish).erc);
    }

    /// GS-18 acceptance 7 (2026-12-08): the MINI-CPU board top (`mini_board_top.sv`) drawn as a schematic, `mini_sch_top`: the project's
    /// SystemVerilog modules as blocks (their parameter defaults are the board top's values), an inverter for the reset, and the CPU's buses on the
    /// 16-bit `led` port through sub-bus labels. Every block pin has a short stub with its net's label; ports name their nets. The fixture
    /// `tests/fixtures/simsch/mini_sch_top.simsch` is this drawing (written again with `SIMILERA_WRITE_FIXTURE=1`).
    pub(crate) fn mini_sch_top() -> Doc {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-cpu");
        let blk = |f: &str| { let t = crate::fsx::read_to_string(dir.join(f)).unwrap(); source_blocks(&t).into_iter().next().unwrap().1.unwrap() };
        let mut d = Doc::new("mini_sch_top");
        let (sync, deb, ce, cpu) = (blk("mini_sync.sv"), blk("mini_debounce.sv"), blk("mini_ce_gen.sv"), blk("mini_cpu.sv"));
        // (part, [(pin, net)]): as the instances of mini_board_top.sv
        let plan: Vec<(Part, Vec<(&str, &str)>)> = vec![
            (Part::new_block("u_s_rst", sync.clone(), 0, 0), vec![("clk", "clk"), ("d", "cpu_resetn"), ("q", "rstn_s")]),
            (Part::new_block("u_s_fast", sync.clone(), 0, 8), vec![("clk", "clk"), ("d", "sw[0]"), ("q", "fast_s")]),
            (Part::new_block("u_s_manual", sync.clone(), 0, 16), vec![("clk", "clk"), ("d", "sw[1]"), ("q", "manual_s")]),
            (Part::new_block("u_s_btn", sync, 0, 24), vec![("clk", "clk"), ("d", "btnc"), ("q", "btn_s")]),
            (Part::new_block("u_deb", deb, 22, 24), vec![("clk", "clk"), ("d", "btn_s"), ("press", "btn_press")]),
            (Part::new_block("u_ce", ce, 44, 8), vec![("clk", "clk"), ("fast", "fast_s"), ("manual", "manual_s"), ("step", "btn_press"), ("ce", "ce")]),
            (Part::new("u_inv", Prim::Not, 24, 0), vec![("a", "rstn_s"), ("y", "rst")]),
            (Part::new_block("u_cpu", cpu, 66, 0), vec![("clk", "clk"), ("rst", "rst"), ("ce", "ce"), ("out_reg", "led[7:0]"), ("pc", "led[11:8]"), ("state", "led[15:14]"), ("halted", "led[12]"), ("zero_flag", "led[13]")]),
        ];
        for (p, nets) in plan {
            for (def, (x, y)) in p.pins() {
                let Some((_, net)) = nets.iter().find(|(n, _)| *n == def.name) else { continue };
                let ex = if def.out { x + 2 } else { x - 2 };
                if def.width > 1 { d.bus(&[(x, y), (ex, y)]); } else { d.wire(&[(x, y), (ex, y)]); }
                d.label(net, ex, y);
            }
            d.parts.push(p);
        }
        // the board's ports, away from the blocks, each with a stub (an input port's pin is 3 units right of it)
        let mut sw = Port::new("P3", "sw", Dir::Input, -16, 12); sw.width = 2;
        let mut led = Port::new("P5", "led", Dir::Output, 100, 0); led.width = 16;
        d.ports.extend([Port::new("P1", "clk", Dir::Input, -16, 0), Port::new("P2", "cpu_resetn", Dir::Input, -16, 6), sw, Port::new("P4", "btnc", Dir::Input, -16, 18), led]);
        for p in d.ports.clone() {
            let (a, b) = if p.dir == Dir::Input { ((p.x + 3, p.y), (p.x + 5, p.y)) } else { ((p.x - 2, p.y), (p.x, p.y)) };
            if p.width > 1 { d.bus(&[a, b]); } else { d.wire(&[a, b]); }
        }
        d
    }

    #[test]
    fn mini_cpu_board_top_drawn_as_a_schematic_passes_the_rule_check_and_exports_its_instances() {
        let d = mini_sch_top();
        let a = analyse(&d);
        assert_eq!(a.erc, vec![], "the drawing is clean");
        let v = render(&a.netlist);
        for want in ["    mini_sync u_s_fast (.clk(clk), .d(sw[0]), .q(fast_s));\n", "    not u_inv (rst, rstn_s);\n",
                     "    mini_cpu u_cpu (.clk(clk), .rst(rst), .ce(ce), .out_reg(led[7:0]), .pc(led[11:8]), .state(led[15:14]), .halted(led[12]), .zero_flag(led[13]));\n"] {
            assert!(v.contains(want), "missing {want:?} in\n{v}");
        }
        assert_eq!(read_export(&v).unwrap(), a.netlist);
        let t = to_text(&d);
        let fx = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/simsch/mini_sch_top.simsch");
        if std::env::var("SIMILERA_WRITE_FIXTURE").is_ok() { crate::fsx::write(&fx, &t).unwrap(); }
        assert_eq!(crate::fsx::read_to_string(&fx).unwrap().replace("\r\n", "\n"), t, "the fixture is this drawing");
    }

    /// GS-18b: the RTL viewer's netlist of `mini_board_top` (Yosys JSON, read_slang --keep-hierarchy, trimmed to the top module) seeds a drawing:
    /// eight parts, the CPU's buses on slices of `led` (not on `out_reg`, which has the same bits), the `$not` as an inverter, nothing skipped,
    /// clean rule check. The Icarus comparison of its Verilog with the hand-written top is in the measurement file of this step.
    #[test]
    fn a_drawing_seeded_from_the_rtl_viewers_netlist_has_the_instances_and_bus_slices() {
        let nl = crate::schem::parse_netlist(include_str!("../tests/fixtures/simsch/mini_board_top.schem.json"), &[]).unwrap();
        let m = nl.module("mini_board_top").unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-cpu");
        let blocks: Vec<Block> = ["mini_sync.sv", "mini_debounce.sv", "mini_ce_gen.sv", "mini_cpu.sv"].iter()
            .flat_map(|f| source_blocks(&crate::fsx::read_to_string(dir.join(f)).unwrap())).filter_map(|(_, b)| b.ok()).collect();
        let s = seed_from_netlist(m, &blocks, "mini_board_top_sch");
        assert_eq!(s.skipped, Vec::<String>::new());
        assert!(s.doc.notes.is_empty());
        let a = analyse(&s.doc);
        assert_eq!(a.erc, vec![], "the seeded drawing is clean");
        let v = render(&a.netlist);
        for want in ["    mini_cpu u_cpu (.clk(clk), .rst(rst), .ce(ce), .out_reg(led[7:0]), .pc(led[11:8]), .state(led[15:14]), .halted(led[12]), .zero_flag(led[13]));\n",
                     "    mini_sync u_s_fast (.clk(clk), .d(sw[0]), .q(fast_s));\n", "    mini_debounce u_deb (.clk(clk), .d(btn_s), .press(btn_press));\n", "    not U1 (rst, rstn_s);\n"] {
            assert!(v.contains(want), "missing {want:?} in\n{v}");
        }
        if let Ok(p) = std::env::var("SIMILERA_SEED_OUT") { crate::fsx::write(p, to_text(&s.doc)).unwrap(); }
        assert_eq!(s.doc.parts.len(), 8);
        assert_eq!(s.doc.ports.iter().map(|p| (p.name.as_str(), p.width)).collect::<Vec<_>>(), vec![("btnc", 1), ("clk", 1), ("cpu_resetn", 1), ("led", 16), ("sw", 2)]);
        // the text round-trips; no two parts overlap
        assert_eq!(parse(&to_text(&s.doc)).unwrap(), s.doc);
        let rects: Vec<(i32, i32, i32, i32)> = s.doc.parts.iter().map(|p| { let (x0, y0, x1, y1) = p.body(); (p.x + x0, p.y + y0, p.x + x1, p.y + y1) }).collect();
        for i in 0..rects.len() { for j in i + 1..rects.len() { let (a, b) = (rects[i], rects[j]); assert!(a.2 < b.0 || b.2 < a.0 || a.3 < b.1 || b.3 < a.1, "parts {i} and {j} overlap: {a:?} {b:?}"); } }
    }

    #[test]
    fn every_part_has_its_line_in_the_generated_verilog_and_every_line_names_its_part() {
        let mut checked = 0;
        for d in [mini_sch_top(), bus_rips(), parse(include_str!("../tests/fixtures/simsch/mix.simsch")).unwrap(), parse(include_str!("../tests/fixtures/simsch/div2.simsch")).unwrap()] {
            let v = render(&analyse(&d).netlist);
            for p in &d.parts {
                let l = part_line(&v, &p.id).unwrap_or_else(|| panic!("no line for {} in\n{v}", p.id));
                assert_eq!(part_of_line(v.lines().nth(l as usize - 1).unwrap()).as_deref(), Some(p.id.as_str()));
                checked += 1;
            }
            // no other line names a part
            assert_eq!(v.lines().filter_map(part_of_line).count(), d.parts.len(), "{v}");
        }
        assert!(checked > 15);
    }

    #[test]
    fn seeding_draws_registers_gates_and_muxes_per_line_and_lists_what_it_cannot_draw() {
        use crate::schem::{Cell, Conn, Dir as SD, Module, Port as SP};
        let cell = |name: &str, ty: &str, conns: Vec<(&str, SD, Vec<i64>)>, params: Vec<(&str, &str)>| Cell { name: name.into(), ty: ty.into(), src: None, conns: conns.into_iter().map(|(p, d, b)| Conn { port: p.into(), dir: d, bits: b }).collect(), params: params.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
        let mut m = Module { name: "t".into(), ..Default::default() };
        m.ports = vec![SP { name: "clk".into(), dir: SD::In, bits: vec![2] }, SP { name: "a".into(), dir: SD::In, bits: vec![3, 4] }, SP { name: "s".into(), dir: SD::In, bits: vec![5] }, SP { name: "q".into(), dir: SD::Out, bits: vec![6, 7] }, SP { name: "z".into(), dir: SD::Out, bits: vec![8] }, SP { name: "w".into(), dir: SD::Out, bits: vec![3] }];
        for p in &m.ports { m.netnames.insert(p.name.clone(), p.bits.clone()); }
        m.cells = vec![
            cell("$1", "$xor", vec![("A", SD::In, vec![3, 4]), ("B", SD::In, vec![4, 3]), ("Y", SD::Out, vec![10, 11])], vec![]),
            cell("$2", "$mux", vec![("A", SD::In, vec![10, 11]), ("B", SD::In, vec![3, 4]), ("S", SD::In, vec![5]), ("Y", SD::Out, vec![12, 13])], vec![]),
            cell("$3", "$sdff", vec![("CLK", SD::In, vec![2]), ("SRST", SD::In, vec![5]), ("D", SD::In, vec![12, 13]), ("Q", SD::Out, vec![6, 7])], vec![("SRST_VALUE", "10"), ("CLK_POLARITY", "1")]),
            cell("$4", "$add", vec![("A", SD::In, vec![3, 4]), ("B", SD::In, vec![3, 4]), ("Y", SD::Out, vec![8])], vec![]),
        ];
        let s = seed_from_netlist(&m, &[], "t_sch");
        // two xors, two muxes, two flip-flops (reset values 0 and 1, bit 0 is the last character); the $add (it drives z) and w (assign w = a[0],
        // no cell) are listed
        let kinds: Vec<(Prim, u8)> = s.doc.parts.iter().map(|p| (p.prim, p.init)).collect();
        assert_eq!(kinds.iter().filter(|k| k.0 == Prim::Xor).count(), 2);
        assert_eq!(kinds.iter().filter(|k| k.0 == Prim::Mux2).count(), 2);
        assert_eq!(kinds.iter().filter(|k| k.0 == Prim::Dff).map(|k| k.1).collect::<Vec<_>>(), vec![0, 1]);
        assert!(s.skipped.iter().any(|t| t.contains("$add")), "{:?}", s.skipped);
        assert!(s.skipped.iter().any(|t| t.contains("output w")), "{:?}", s.skipped);
        assert_eq!(s.doc.notes.len(), 1);
        let a = analyse(&s.doc);
        assert!(a.erc.iter().filter(|e| e.sev == Sev::Error).all(|e| e.text.contains('z') || e.text.contains('w')), "only z and w have no driver: {:?}", a.erc);
        let v = render(&a.netlist);
        assert!(v.contains("xor ") && v.contains("a[1]") && v.contains("q[1]"), "{v}");
    }

    /// An 8-bit input bus D drawn as a bus line, with a one-bit tap D[1] to an inverter, and two sub-buses D[0:3] (written low bit first) and D[7:4]
    /// to an adder block; the adder's carry in is D[1] again, by name.
    pub(crate) fn bus_rips() -> Doc {
        let b = source_blocks(ADD4_V).into_iter().next().unwrap().1.unwrap();
        let mut d = Doc::new("rips");
        let mut pd = Port::new("P1", "D", Dir::Input, -3, 0); pd.width = 8;
        let mut ps = Port::new("P3", "S", Dir::Output, 20, 10); ps.width = 4;
        d.ports.extend([pd, Port::new("P2", "y", Dir::Output, 10, 4), ps]);
        d.bus(&[(0, 0), (0, 20)]);
        d.parts.push(Part::new("U1", Prim::Not, 6, 3)); // a (6,4), y (10,4)
        d.wire(&[(0, 4), (6, 4)]); d.label("D[1]", 2, 4);
        d.parts.push(Part::new_block("U2", b, 8, 9)); // a (8,10), b (8,12), cin (8,14), s (20,10)
        d.bus(&[(0, 10), (8, 10)]); d.label("D[0:3]", 4, 10);
        d.bus(&[(0, 12), (8, 12)]); d.label("D[7:4]", 4, 12);
        d.wire(&[(0, 14), (8, 14)]); d.label("D[1]", 4, 14);
        d
    }

    /// Two adder blocks write the two halves of an 8-bit output Q through sub-bus labels on their sum pins.
    pub(crate) fn halves() -> Doc {
        let b = source_blocks(ADD4_V).into_iter().next().unwrap().1.unwrap();
        let mut h = Doc::new("halves");
        let mut pa = Port::new("P1", "A", Dir::Input, -3, 1); pa.width = 4;
        let mut pq = Port::new("P3", "Q", Dir::Output, 30, 0); pq.width = 8;
        h.ports.extend([pa, Port::new("P2", "cin", Dir::Input, -3, 5), pq]);
        h.parts.push(Part::new_block("U1", b.clone(), 0, 0)); // a (0,1) b (0,3) cin (0,5) s (12,1)
        h.parts.push(Part::new_block("U2", b, 0, 10)); // a (0,11) b (0,13) cin (0,15) s (12,11)
        for (net, x, y) in [("A[3:0]", 0, 3), ("A[3:0]", 0, 11), ("A[3:0]", 0, 13), ("cin", 0, 15), ("Q[3:0]", 12, 1), ("Q[7:4]", 12, 11)] { h.label(net, x, y); }
        h
    }

    #[test]
    fn taps_and_sub_buses_of_a_bus_connect_by_their_labels_not_by_touching() {
        let d = bus_rips();
        let a = analyse(&d);
        assert_eq!(a.erc, vec![]);
        let v = render(&a.netlist);
        assert!(v.contains("    not U1 (y, D[1]);\n"), "{v}");
        assert!(v.contains("    add4 U2 (.a(D[3:0]), .b(D[7:4]), .cin(D[1]), .s(S));\n"), "D[0:3] is written high bit first: {v}");
        assert!(!v.contains("    wire"), "no extra declarations: {v}");
        assert_eq!(read_export(&v).unwrap(), a.netlist);
        // the bus and the taps are separate nets; both D[1] labels are one net; the two sub-buses are two nets
        let g = |m: Member| a.conn.group_of[&m];
        assert_ne!(g(Member::Port(0)), g(Member::Label(0)));
        assert_eq!(g(Member::Label(0)), g(Member::Label(3)));
        assert_ne!(g(Member::Label(1)), g(Member::Label(2)));
        // the file keeps the bus kind
        let t = to_text(&d);
        assert!(t.contains("{\"pts\": [[0, 0], [0, 20]], \"bus\": true}") && t.contains("{\"pts\": [[0, 4], [6, 4]]}"), "{t}");
        assert_eq!(parse(&t).unwrap(), d);

        // without its label a tap is not on the bus: the inverter's input floats
        let mut bare = bus_rips(); bare.labels.remove(0);
        assert!(analyse(&bare).erc.iter().any(|e| e.id == "SCH-003" && e.text.contains("U1")), "{:?}", analyse(&bare).erc);
        // a sub-bus on a pin of another width, and lines outside the bus, are errors
        let mut w = bus_rips(); w.labels[1].net = "D[2:0]".into();
        assert!(analyse(&w).erc.iter().any(|e| e.id == "SCH-004" && e.text.contains("pin `a` of U2 is 4 bits, its net `D[2:0]` is 3 bits")), "{:?}", analyse(&w).erc);
        let mut o = bus_rips(); o.labels[2].net = "D[9:6]".into();
        assert!(analyse(&o).erc.iter().any(|e| e.id == "SCH-004" && e.text.contains("outside the bus")), "{:?}", analyse(&o).erc);

        // two blocks write the halves of Q: no error, Q declared once (the port)
        let h = halves();
        let ah = analyse(&h);
        assert_eq!(ah.erc, vec![], "{}", render(&ah.netlist));
        let vh = render(&ah.netlist);
        assert!(vh.contains("add4 U1 (.a(A), .b(A), .cin(cin), .s(Q[3:0]));") && vh.contains("add4 U2 (.a(A), .b(A), .cin(cin), .s(Q[7:4]));"), "{vh}");
        assert_eq!(read_export(&vh).unwrap(), ah.netlist);
        // overlapping halves drive lines 2 and 3 twice and leave 6 and 7 undriven
        let mut clash = halves(); clash.labels.last_mut().unwrap().net = "Q[5:2]".into();
        let e = analyse(&clash).erc;
        assert!(e.iter().any(|e| e.id == "SCH-002" && e.text.contains("bit 2, 3 of `Q`")), "{e:?}");
        assert!(e.iter().any(|e| e.id == "SCH-003" && e.text.contains("bit 6, 7 of `Q`")), "{e:?}");
    }

    #[test]
    fn drawn_nets_find_their_values_in_the_dump_of_the_testbench_instance() {
        use crate::value4::{Bit4, V4};
        let d = div2();
        let a = analyse(&d);
        // every wire knows its net; the wire from the inverter to D is the generated net n1
        assert_eq!(a.conn.wire_group.len(), d.wires.len());
        let g_n1 = a.conn.wire_group[2].expect("wire 3 is on a net");
        assert_eq!(a.net_expr[g_n1], "n1");
        assert_eq!(a.conn.wire_group[0], Some(a.conn.group_of[&Member::Port(1)]), "wire 1 is on q");
        let vcd = crate::vcd::parse("$timescale 1ps $end\n$scope module vwf_tb $end\n$var reg 1 ! clk $end\n$var wire 1 \" q $end\n$scope module dut $end\n$var wire 1 # clk $end\n$var wire 1 $ q $end\n$var wire 1 % n1 $end\n$var wire 4 & d [3:0] $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n0#\nx$\nx%\nb101 &\n#10000\n1#\n0$\n1%\n#20000\n0#\n").unwrap();
        let nv = net_vars(&a, &vcd, "vwf_tb.dut");
        let q = nv[a.conn.group_of[&Member::Port(1)]].expect("q is in the dump");
        assert_eq!(vcd.vars[q.var].scope, "vwf_tb.dut", "the instance's variable, not the testbench's");
        let n1 = nv[g_n1].expect("n1 is in the dump");
        let one = V4::from_bit(Bit4::H);
        assert_eq!(net_value(&vcd, n1, 5.0), V4::all_x(1));
        assert_eq!(net_value(&vcd, n1, 10.0), one, "a change at the cursor time counts");
        assert_eq!(net_value(&vcd, n1, 99.0), one, "the last value holds after the last change");
        assert_eq!(net_value(&vcd, q, 15.0), V4::ZERO);
        assert_eq!(net_value(&vcd, q, -1.0), V4::all_x(1), "before time 0: unknown");
        // a tap reads one bit of the bus variable
        let dv = vcd.vars.iter().position(|v| v.name == "d").unwrap();
        assert_eq!(net_value(&vcd, NetVar { var: dv, bit: Some(2), width: 1 }, 0.0), one);
        assert_eq!(net_value(&vcd, NetVar { var: dv, bit: Some(1), width: 1 }, 0.0), V4::ZERO);
        // a dump of another module finds nothing
        assert!(net_vars(&a, &vcd, "vwf_tb.other").iter().all(|x| x.is_none()));

        // the bus drawing: the tap D[1] and the sub-buses D[3:0] (written D[0:3]) and D[7:4] read lines of the variable D (the real-window check
        // found D[3:0] without a value: a name from bit 0 was looked up as a variable of its own)
        let r = bus_rips();
        let ar = analyse(&r);
        let vr = crate::vcd::parse("$timescale 1ps $end\n$scope module vwf_tb $end\n$scope module dut $end\n$var wire 8 ! D [7:0] $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\nb110111 !\n").unwrap();
        let nr = net_vars(&ar, &vr, "vwf_tb.dut");
        let at = |lab: usize| { let g = ar.conn.group_of[&Member::Label(lab)]; (ar.net_expr[g].clone(), nr[g].map(|v| (net_value(&vr, v, 1.0).v, v.width))) };
        assert_eq!(at(0), ("D[1]".into(), Some((1, 1))));
        assert_eq!(at(1), ("D[3:0]".into(), Some((0x7, 4))));
        assert_eq!(at(2), ("D[7:4]".into(), Some((0x3, 4))));
    }

    #[test]
    fn crossing_wires_do_not_connect_but_t_junctions_do() {
        // in the half adder the wire from `a` down to U2 crosses the wire from `b` at (6, 6): two nets, not one
        let c = connect(&half_adder());
        let a = c.group_of[&Member::Port(0)];
        let b = c.group_of[&Member::Port(1)];
        assert_ne!(a, b);
        assert_eq!(c.groups[a].len(), 3, "port a, U1.a and U2.a (the T at (6, 2))");
    }

    #[test]
    fn divider_uses_the_output_port_as_the_flip_flop_reg() {
        let a = analyse(&div2());
        assert!(a.erc.is_empty(), "{:?}", a.erc);
        assert_eq!(render(&a.netlist), "`default_nettype none\nmodule div2 (\n    input  wire clk,\n    output reg  q = 1'b0\n);\n    wire n1;\n    always @(posedge clk) begin : U1 q <= n1; end\n    not U2 (n1, q);\nendmodule\n`default_nettype wire\n");
    }

    #[test]
    fn file_round_trip_is_byte_identical_and_keeps_unknown_keys() {
        for d in [half_adder(), div2()] {
            let t = to_text(&d);
            let back = parse(&t).unwrap();
            assert_eq!(back, d);
            assert_eq!(to_text(&back), t);
        }
        let mut t = to_text(&half_adder());
        t = t.replacen("\"grid\": 10", "\"grid\": 10,\n  \"later\": {\"x\": [1, 2]}", 1).replacen("\"rot\": 0, \"flip\": false}", "\"rot\": 0, \"flip\": false, \"zz\": true}", 1);
        let d = parse(&t).unwrap();
        assert_eq!(d.extra.len(), 1);
        assert_eq!(d.parts[0].extra, vec![("zz".to_string(), Value::Bool(true))]);
        let t2 = to_text(&d);
        assert_eq!(to_text(&parse(&t2).unwrap()), t2);
        assert!(t2.contains("\"later\": {\"x\":[1,2]}") && t2.contains("\"zz\": true"));
    }

    #[test]
    fn bad_files_are_refused_with_one_line() {
        assert!(parse("{").unwrap_err().starts_with("not valid JSON"));
        assert!(parse("{\"kind\": \"similera-schematic\"}").unwrap_err().contains("format"));
        assert!(parse("{\"format\": 2, \"kind\": \"similera-schematic\", \"module\": \"m\"}").unwrap_err().contains("newer version"));
        assert!(parse("{\"format\": 1, \"kind\": \"x\", \"module\": \"m\"}").unwrap_err().contains("kind"));
        let e = parse("{\"format\": 1, \"kind\": \"similera-schematic\", \"module\": \"m\", \"parts\": [{\"id\": \"U1\", \"prim\": \"flux\", \"x\": 0, \"y\": 0}]}").unwrap_err();
        assert!(e.contains("parts[0]") && e.contains("flux"), "{e}");
    }

    #[test]
    fn export_reads_back_as_the_same_netlist_and_is_deterministic() {
        for d in [half_adder(), div2(), with_everything()] {
            let t = to_text(&d);
            let v1 = export(&d, "x.simsch", &t).unwrap_or_else(|e| panic!("{e:?}"));
            let v2 = export(&parse(&t).unwrap(), "x.simsch", &t).unwrap();
            assert_eq!(v1, v2, "byte-identical on two runs");
            assert_eq!(read_export(&v1).unwrap(), analyse(&d).netlist);
            assert!(matches!(generated_state(&v1), GenState::Clean { .. }));
            assert_eq!(generated_state(&v1.replace("U1", "U9")), GenState::Edited);
            assert_eq!(generated_state("module m; endmodule\n"), GenState::NotGenerated);
        }
    }

    /// Every primitive, a bus port with taps, an alias, a reset and enable flip-flop that drives a bus bit, constants.
    pub(crate) fn with_everything() -> Doc {
        let mut d = Doc::new("mix");
        let mut sw = Port::new("P1", "sw", Dir::Input, 0, 0); sw.width = 2;
        let mut led = Port::new("P2", "led", Dir::Output, 60, 0); led.width = 2;
        d.ports = vec![sw, led, Port::new("P3", "clk", Dir::Input, 0, 40), Port::new("P4", "thru", Dir::Output, 60, 30), Port::new("P5", "en", Dir::Input, 0, 50)];
        d.wire(&[(3, 0), (5, 0)]); d.label("sw", 5, 0);
        // a 3-input NOR of sw[0], sw[1] and logic 0 drives led[0]
        let mut g = Part::new("U1", Prim::Nor, 20, 0); g.inputs = 3;
        d.parts.push(g);
        d.wire(&[(16, 1), (20, 1)]); d.label("sw[0]", 16, 1);
        d.wire(&[(16, 3), (20, 3)]); d.label("sw[1]", 16, 3);
        d.parts.push(Part::new("U2", Prim::Gnd, 18, 5));
        d.wire(&[(18, 5), (20, 5)]);
        d.wire(&[(26, 3), (30, 3)]); d.label("led[0]", 30, 3);
        // a multiplexer chooses sw[0] or logic 1 by `en`, through a buffer and an XNOR with itself (a constant 1), an inverter to `thru`
        d.parts.push(Part::new("U3", Prim::Mux2, 20, 20));
        d.wire(&[(16, 21), (20, 21)]); d.label("sw[0]", 16, 21);
        d.parts.push(Part::new("U4", Prim::Vcc, 18, 23));
        d.wire(&[(18, 23), (20, 23)]);
        d.wire(&[(3, 50), (22, 50), (22, 25)]);
        d.parts.push(Part::new("U5", Prim::Buf, 30, 21));
        d.wire(&[(24, 22), (28, 22), (28, 22), (30, 22)]);
        d.parts.push(Part::new("U6", Prim::Not, 40, 21));
        d.wire(&[(34, 22), (40, 22)]);
        d.wire(&[(44, 22), (50, 22), (50, 30), (60, 30)]);
        // the flip-flop: d = mux output (label), en = en, clk, rst = sw[1]; q drives led[1]
        let mut ff = Part::new("U7", Prim::Dff, 40, 40); ff.init = 1;
        d.parts.push(ff);
        d.wire(&[(36, 41), (40, 41)]); d.label("m", 36, 41);
        d.wire(&[(24, 22), (24, 30)]); d.label("m", 24, 30);
        d.wire(&[(38, 43), (40, 43)]); d.label("en", 38, 43);
        d.wire(&[(3, 40), (30, 40), (30, 45), (40, 45)]);
        d.wire(&[(36, 47), (40, 47)]); d.label("sw[1]", 36, 47);
        d.wire(&[(46, 41), (50, 41)]); d.label("led[1]", 50, 41);
        d.wire(&[(55, 0), (60, 0)]); d.label("led", 55, 0);
        d
    }

    #[test]
    fn everything_fixture_is_clean_and_exports_buses_taps_and_constants() {
        let d = with_everything();
        let a = analyse(&d);
        assert!(a.erc.is_empty(), "{:?}", a.erc);
        let v = render(&a.netlist);
        for want in ["input  wire [1:0] sw,", "output wire [1:0] led,", "output wire thru", "nor U1 (led[0], sw[0], sw[1], n", "reg U7_q = 1'b1;",
            "always @(posedge clk) begin : U7 if (sw[1]) U7_q <= 1'b1; else if (en) U7_q <= m; end", "assign m = en ? n", ": sw[0]; // U3", "// U4", "// U2",
            "assign led[1] = U7_q;", "buf U5 (", "not U6 (thru, "] {
            assert!(v.contains(want), "missing `{want}` in\n{v}");
        }
    }

    fn ids(a: &Analysis) -> Vec<&'static str> { a.erc.iter().map(|e| e.id).collect() }

    #[test]
    fn erc_reports_each_defect_and_nothing_on_the_clean_fixtures() {
        for d in [half_adder(), div2(), with_everything()] { assert!(analyse(&d).erc.is_empty()); }
        // unconnected output (SCH-001) and a floating input (SCH-003): cut the wire from U2's output to `c`
        let mut d = half_adder(); d.wires.pop();
        let a = analyse(&d);
        assert!(ids(&a).contains(&"SCH-001") && ids(&a).contains(&"SCH-003"), "{:?}", a.erc);
        assert!(a.erc.iter().any(|e| e.id == "SCH-003" && e.refs == vec![Ref::Port("P4".into())]));
        // two drivers (SCH-002): U1's output also wired to U2's output
        let mut d = half_adder(); d.wire(&[(16, 2), (16, 10)]);
        let a = analyse(&d);
        assert_eq!(ids(&a), vec!["SCH-002"], "two output ports on one net are allowed (an assign), two drivers are not: {:?}", a.erc);
        // two names (SCH-006): a label `x` on the wire from `a`
        let mut d = half_adder(); d.label("x", 6, 5);
        assert_eq!(ids(&analyse(&d)), vec!["SCH-006"], "{:?}", analyse(&d).erc);
        // floating gate input (SCH-003): remove the wire to U2.b
        let mut d = half_adder(); d.wires.remove(3);
        let a = analyse(&d);
        assert_eq!(a.erc.iter().filter(|e| e.id == "SCH-003").count(), 1, "{:?}", a.erc);
        assert!(a.erc.iter().any(|e| e.id == "SCH-003" && e.refs == vec![Ref::Part("U2".into())]));
        // width mismatch (SCH-004): `a` becomes a 2-bit port on one-bit pins
        let mut d = half_adder(); d.ports[0].width = 2;
        assert!(ids(&analyse(&d)).contains(&"SCH-004"));
        // a tap outside its bus
        let mut d = with_everything(); d.labels.iter_mut().find(|l| l.net == "led[1]").unwrap().net = "led[2]".into();
        assert!(analyse(&d).erc.iter().any(|e| e.id == "SCH-004" && e.text.contains("bit 2")), "{:?}", analyse(&d).erc);
        // an undriven bus bit: drop the flip-flop's output label, led[1] has no driver
        let mut d = with_everything(); d.labels.retain(|l| l.net != "led[1]");
        assert!(analyse(&d).erc.iter().any(|e| e.id == "SCH-003" && e.text.contains("bit 1 of `led`")), "{:?}", analyse(&d).erc);
        // names (SCH-005): a keyword port, a duplicate part id
        let mut d = half_adder(); d.ports[0].name = "wire".into(); d.parts[1].id = "U1".into();
        assert_eq!(analyse(&d).erc.iter().filter(|e| e.id == "SCH-005").count(), 2);
        // unattached label (SCH-007)
        let mut d = half_adder(); d.label("lost", 100, 100);
        assert_eq!(ids(&analyse(&d)), vec!["SCH-007"]);
        // an error blocks the export
        let mut d = half_adder(); d.wires.remove(3);
        assert!(export(&d, "x", "").is_err());
    }

    #[test]
    fn optional_flip_flop_pins_may_stay_open_but_not_dangle_on_an_undriven_net() {
        let mut d = div2();
        d.wire(&[(10, 7), (8, 7)]); // en wired to a stub with nothing on it
        d.label("hang", 8, 7);
        let a = analyse(&d);
        assert!(a.erc.iter().any(|e| e.id == "SCH-003" && e.text.contains("hang")), "{:?}", a.erc);
    }

    #[test]
    fn generated_net_names_avoid_user_names() {
        let mut d = div2();
        d.label("n1", 100, 100); // unattached, but its name is taken
        let a = analyse(&d);
        assert!(render(&a.netlist).contains("wire n2;"));
    }

    #[test]
    fn names_and_keywords() {
        assert!(is_ident("a_1$") && is_ident("_x") && !is_ident("1a") && !is_ident("logic") && !is_ident("") && !is_ident("a-b"));
        assert_eq!(parse_name("d[3:0]"), Ok(NetName::Bus("d".into(), 4)));
        assert_eq!(parse_name(" d[2] "), Ok(NetName::Tap("d".into(), 2)));
        // a sub-bus, in either order; one line written as a range is a tap
        assert_eq!(parse_name("d[4:1]"), Ok(NetName::Slice("d".into(), 4, 1)));
        assert_eq!(parse_name("d[1:4]"), Ok(NetName::Slice("d".into(), 4, 1)));
        assert_eq!(parse_name("d[0:1]"), Ok(NetName::Bus("d".into(), 2)));
        assert_eq!(parse_name("d[3:3]"), Ok(NetName::Tap("d".into(), 3)));
        assert_eq!(parse_name("d[4:1]").unwrap().key(), "d[4:1]");
        assert!(parse_name("d[70000:0]").is_err());
        assert!(parse_name("d[x]").is_err());
        let mut v = vec!["U10", "U2", "U1"]; v.sort_by_key(|s| nat_key(s));
        assert_eq!(v, ["U1", "U2", "U10"]);
    }

    /// The fixture files used by `tests/simsch_sim.rs` are these documents in the canonical layout. `SIMSCH_WRITE_FIXTURES=1` rewrites them.
    #[test]
    fn fixture_files_match_the_documents() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("simsch");
        let mut bad = half_adder(); bad.wires.remove(3); bad.module = "half_adder_bad".into();
        for (name, d) in [("half_adder", half_adder()), ("div2", div2()), ("mix", with_everything()), ("half_adder_bad", bad)] {
            let p = dir.join(format!("{name}.simsch"));
            if std::env::var("SIMSCH_WRITE_FIXTURES").is_ok() { crate::fsx::create_dir_all(&dir).unwrap(); crate::fsx::write(&p, to_text(&d)).unwrap(); }
            let t = crate::fsx::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).replace("\r\n", "\n");
            assert_eq!(t, to_text(&d), "{name}");
        }
    }

    #[test]
    fn fifty_edits_then_save_and_load_give_the_same_document() {
        let mut d = Doc::new("m");
        for i in 0..50 { d.parts.push(Part::new(&format!("U{}", i + 1), Prim::ALL[i % 12], i as i32 * 8, (i as i32 % 5) * 10)); }
        let t = to_text(&d);
        assert_eq!(to_text(&parse(&t).unwrap()), t);
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = crate::fsx::temp_dir().join(format!("similera-simsch-gen-{name}-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn generate_writes_beside_then_keeps_a_hand_edit_until_overwrite() {
        let dir = scratch("edit");
        let src = dir.join("ha.simsch");
        let text = to_text(&half_adder());
        let v = match generate(&src, &text, false) { Gen::Written(p, v) => { assert_eq!(p, dir.join("half_adder.v")); v } g => panic!("{g:?}") };
        assert_eq!(crate::fsx::read_to_string(dir.join("half_adder.v")).unwrap(), v);
        assert_eq!(generate(&src, &text, false), Gen::Same(dir.join("half_adder.v")));
        // a changed drawing rewrites a clean file
        let mut d2 = half_adder();
        d2.notes.push(Note { text: "half adder".into(), x: 0, y: -4, extra: vec![] }); // the netlist and the body stay, the source hash changes
        assert!(matches!(generate(&src, &to_text(&d2), false), Gen::Written(..)));
        // a hand edit is kept until the Overwrite answer
        let edited = crate::fsx::read_to_string(dir.join("half_adder.v")).unwrap().replace("xor U1", "xnor U1");
        crate::fsx::write(dir.join("half_adder.v"), &edited).unwrap();
        assert_eq!(generate(&src, &text, false), Gen::HandEdited { path: dir.join("half_adder.v"), foreign: false });
        assert_eq!(crate::fsx::read_to_string(dir.join("half_adder.v")).unwrap(), edited, "nothing written");
        assert!(matches!(generate(&src, &text, true), Gen::Written(..)));
        assert_eq!(generated_state(&crate::fsx::read_to_string(dir.join("half_adder.v")).unwrap()), GenState::Clean { source_sha: crate::pack::sha256_hex(text.as_bytes()) });
        let _ = crate::fsx::remove_dir_all(&dir);
    }

    #[test]
    fn generate_never_touches_a_foreign_file_and_refuses_erc_errors() {
        let dir = scratch("foreign");
        let src = dir.join("ha.simsch");
        crate::fsx::write(dir.join("half_adder.v"), "module half_adder(input a); endmodule\n").unwrap();
        assert_eq!(generate(&src, &to_text(&half_adder()), false), Gen::HandEdited { path: dir.join("half_adder.v"), foreign: true });
        let mut bad = half_adder();
        bad.wires.remove(0); // input a of U1 floats
        bad.module = "bad_ha".into();
        match generate(&src, &to_text(&bad), false) { Gen::Refused(e) => assert!(e.iter().any(|x| x.id == "SCH-003")), g => panic!("{g:?}") }
        assert!(!dir.join("bad_ha.v").fs_exists());
        assert!(matches!(generate(&src, "{ not json", false), Gen::Failed(m) if m.contains("SCH-008")));
        let _ = crate::fsx::remove_dir_all(&dir);
    }

    #[test]
    fn a_schematic_is_its_own_kind_and_not_a_flow_source() {
        use crate::project::{classify, Kind};
        assert!(classify("ha.simsch").map(|x| x.1) == Some(Kind::Schematic));
        assert!(classify("HA.SIMSCH").map(|x| x.1) == Some(Kind::Schematic));
    }
}

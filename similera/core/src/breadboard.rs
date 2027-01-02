// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The virtual breadboard (docs/release/breadboard-plan.md, DEC-132 to DEC-134): parts and coloured wires on a solderless breadboard, beside a small
// FPGA board or alone with a 5 V supply. One drawing, `breadboard.json` in the project folder, gives the wiring list, the checks, the simulation
// and the pin file. This file: the document, the nets and the logic levels; `chips.rs`: the 74-series; `verilog.rs`: the same circuit around the
// student's design for the board simulation.
//
// Logic levels only, no currents or voltages in between. A net is driven at one of three strengths, and the strongest one decides: an output, a
// supply or a closed switch; a resistor below 2 kOhm; a larger resistor or a pin's own pull-up. Opposite drives of the same strength give an
// unknown level. An LED lights when its long leg is high and its short leg is low.
use crate::board::{BoardPack, PinTable};
use crate::boardlayout::Layout;
use crate::messages::Sev;
use crate::project::Project;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub mod art;
pub mod checks;
pub mod chips;
pub mod cli;
pub mod compare;
pub mod edit;
pub mod pins;
pub mod verilog;
pub use chips::L;

pub const FILE: &str = "breadboard.json";
/// The wire colours (author 2026-12-29, DEC-134; the choice of ten is SIMILERA's).
pub const COLOURS: &[(&str, [u8; 3])] = &[("red", [206, 44, 44]), ("black", [38, 38, 42]), ("blue", [40, 96, 200]), ("green", [36, 146, 70]), ("yellow", [236, 200, 40]),
    ("orange", [232, 124, 32]), ("white", [240, 240, 236]), ("brown", [124, 78, 44]), ("purple", [130, 64, 170]), ("grey", [140, 144, 150])];
pub const LED_COLOURS: &[&str] = &["red", "green", "yellow", "blue", "white"];
/// The distance between two holes, in drawing units (20 a millimetre, as the board drawings).
pub const PITCH: f32 = 50.8;
/// The lowest supply voltage of a 74LS chip (Texas Instruments SN74LS00, SDLS025D, recommended operating conditions).
pub const LS_MIN_V: f32 = 4.75;
/// A resistor from here on only pulls gently (a pull-up); a smaller one carries a signal or an LED's current.
pub const WEAK_OHM: u32 = 2000;

// ------------------------------------------------------------------------------------------------------------------------- document
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub format: u32,
    /// the FPGA board beside the breadboard (`tang_nano_4k`); empty: a 5 V supply
    #[serde(default)] pub board: String,
    /// columns of the breadboard: 63 or 30
    #[serde(default = "full")] pub columns: u8,
    #[serde(default)] pub parts: Vec<Part>,
    #[serde(default)] pub wires: Vec<Wire>,
    /// keys of later versions
    #[serde(flatten)] pub extra: BTreeMap<String, serde_json::Value>,
}
fn full() -> u8 { 63 }
fn is_default<T: Default + PartialEq>(v: &T) -> bool { *v == T::default() }

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Part {
    /// `LED1`, `U2`: unique in the document
    pub id: String,
    /// an id of `KINDS`, or a chip (`7400`)
    pub kind: String,
    /// where pin 1 is; an LED (long leg first) and a resistor name both ends; a module beside the breadboard names none
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub pins: Vec<String>,
    #[serde(default, skip_serializing_if = "is_default")] pub label: String,
    #[serde(default, skip_serializing_if = "is_default")] pub color: String,
    #[serde(default, skip_serializing_if = "is_default")] pub ohm: u32,
    /// a chip's family: `74LS` (5 V; when empty) or `74HC` (2 to 6 V)
    #[serde(default, skip_serializing_if = "is_default")] pub family: String,
    /// a display with a common anode
    #[serde(default, skip_serializing_if = "is_default")] pub anode: bool,
    /// a push button whose contact bounces
    #[serde(default, skip_serializing_if = "is_default")] pub bounce: bool,
    /// the switches that are on at the start, bit by bit
    #[serde(default, skip_serializing_if = "is_default")] pub on: u32,
    #[serde(flatten)] pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Wire { pub from: String, pub to: String, #[serde(default)] pub color: String, #[serde(flatten)] pub extra: BTreeMap<String, serde_json::Value> }

impl Doc {
    pub fn new(board: &str) -> Doc { Doc { format: 1, board: board.into(), columns: if board.is_empty() { 63 } else { 30 }, parts: vec![], wires: vec![], extra: BTreeMap::new() } }
    pub fn parse(text: &str) -> Result<Doc, String> {
        let d: Doc = serde_json::from_str(text).map_err(|e| format!("{FILE} does not parse: {e}"))?;
        if d.format != 1 { return Err(format!("{FILE}: format {} is not supported (1 is)", d.format)); }
        if ![30, 63].contains(&d.columns) { return Err(format!("{FILE}: a breadboard has 30 or 63 columns, not {}", d.columns)); }
        Ok(d)
    }
    pub fn text(&self) -> String { serde_json::to_string_pretty(self).unwrap_or_default() + "\n" }
    /// The project's breadboard; `None`: it has none.
    pub fn load(dir: &Path) -> Option<Result<Doc, String>> {
        let f = dir.join(FILE);
        use crate::fsx::PathExt as _;
        if !f.fs_is_file() { return None; }
        Some(crate::fsx::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display())).and_then(|t| Doc::parse(&t)))
    }
    pub fn part(&self, id: &str) -> Option<&Part> { self.parts.iter().find(|p| p.id == id) }
    /// The first free name for a part of this kind: `R1`, `R2`, ...
    pub fn free_id(&self, kind: &str) -> String {
        let pre = kind_of(kind).map_or("U", |k| k.prefix);
        (1..).map(|n| format!("{pre}{n}")).find(|id| self.part(id).is_none()).unwrap_or_default()
    }
}

/// A place a wire or a leg can be put in.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place {
    /// `c12`: row a to j, column 1 to 63
    Hole(char, u8),
    /// `T+12`, `B-3`: a rail, (top, plus, column)
    Rail(bool, bool, u8),
    /// `board.27`, `board.GND/2` (the second pin of that name)
    Board(String),
    /// `supply.5V`, `supply.GND`: the supply that stands in for a board
    Supply(bool),
    /// `TM1.CLK`: a pin of a module beside the breadboard
    Lead(String, String),
}
impl Place {
    pub fn parse(s: &str) -> Result<Place, String> {
        let bad = || format!("`{s}` is no place on the breadboard");
        if let Some(n) = s.strip_prefix("board.") { return if n.is_empty() { Err(bad()) } else { Ok(Place::Board(n.into())) }; }
        if let Some(n) = s.strip_prefix("supply.") { return match n { "5V" => Ok(Place::Supply(true)), "GND" => Ok(Place::Supply(false)), _ => Err(bad()) }; }
        if let Some((a, b)) = s.split_once('.') { return if a.is_empty() || b.is_empty() { Err(bad()) } else { Ok(Place::Lead(a.into(), b.into())) }; }
        let num = |t: &str| t.parse::<u8>().ok().filter(|n| (1..=63).contains(n)).ok_or_else(bad);
        for (pre, top, plus) in [("T+", true, true), ("T-", true, false), ("B+", false, true), ("B-", false, false)] {
            if let Some(n) = s.strip_prefix(pre) { return Ok(Place::Rail(top, plus, num(n)?)); }
        }
        match s.chars().next() { Some(c @ 'a'..='j') => Ok(Place::Hole(c, num(&s[1..])?)), _ => Err(bad()) }
    }
    pub fn text(&self) -> String {
        match self {
            Place::Hole(r, c) => format!("{r}{c}"),
            Place::Rail(t, p, c) => format!("{}{}{c}", if *t { 'T' } else { 'B' }, if *p { '+' } else { '-' }),
            Place::Board(n) => format!("board.{n}"),
            Place::Supply(p) => format!("supply.{}", if *p { "5V" } else { "GND" }),
            Place::Lead(p, n) => format!("{p}.{n}"),
        }
    }
    /// For the wiring list and the messages.
    pub fn words(&self) -> String {
        match self {
            Place::Hole(r, c) => format!("hole {r}{c}"),
            Place::Rail(t, p, c) => format!("{} {} rail, hole {c}", if *t { "top" } else { "bottom" }, if *p { "+" } else { "-" }),
            Place::Board(n) if pmod_pin(n).is_some() => { let (j, k) = pmod_pin(n).unwrap_or_default(); format!("Pmod {j} pin {k}{}", match k { 5 | 11 => " (GND)", 6 | 12 => " (3.3 V)", _ => "" }) }
            Place::Board(n) => match n.split_once('/') { Some((n, k)) => format!("board pin {n} (no. {k})"), None => format!("board pin {n}") },
            Place::Supply(p) => format!("supply {}", if *p { "+5 V" } else { "GND" }),
            Place::Lead(p, n) => format!("{p} pin {n}"),
        }
    }
    fn node(&self) -> Node {
        match self { Place::Hole(r, c) => Node::Strip(*r >= 'f', *c), Place::Rail(t, p, _) => Node::Rail(*t, *p), o => Node::At(o.clone()) }
    }
}
/// `JA3`: pin 3 of the Pmod connector JA (1 to 6 in the row at the board's edge side, 7 to 12 in the other; 5 and 11 are GND, 6 and 12 are 3.3 V).
pub fn pmod_pin(key: &str) -> Option<(&str, u8)> {
    let i = key.find(|c: char| c.is_ascii_digit())?;
    let k = key[i..].parse::<u8>().ok().filter(|k| (1..=12).contains(k))?;
    (i == 2 && key.starts_with('J')).then_some((&key[..i], k))
}
/// What is one piece of metal: five holes of a column, a rail, a pin.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Node { Strip(bool, u8), Rail(bool, bool), At(Place) }

// ------------------------------------------------------------------------------------------------------------------------- parts
pub struct Kind { pub id: &'static str, pub title: &'static str, pub prefix: &'static str }
/// The parts but the chips (`chips::CHIPS`).
pub const KINDS: &[Kind] = &[
    Kind { id: "led", title: "LED", prefix: "LED" }, Kind { id: "resistor", title: "Resistor", prefix: "R" },
    Kind { id: "button", title: "Push button", prefix: "S" }, Kind { id: "slide", title: "Slide switch", prefix: "SW" },
    Kind { id: "dip4", title: "DIP switch, 4-way", prefix: "SW" }, Kind { id: "dip8", title: "DIP switch, 8-way", prefix: "SW" },
    Kind { id: "digit1", title: "7-segment display", prefix: "D" }, Kind { id: "digit4", title: "7-segment display, 4 digits", prefix: "D" },
    Kind { id: "tm1638", title: "TM1638 module: 8 digits, 8 LEDs, 8 buttons", prefix: "TM" },
];
pub fn kind_of(id: &str) -> Option<&'static Kind> { KINDS.iter().find(|k| k.id == id) }
/// The part's kind in words.
pub fn title_of(kind: &str) -> String { kind_of(kind).map(|k| k.title.to_string()).or_else(|| chips::def(kind).map(|c| format!("{} {}", c.name, c.title))).unwrap_or_else(|| kind.to_string()) }

/// Segments a to g and the point: the pin numbers of the one-digit display (XLITX 5161AS and 5161BS, 0.56 inch) and of the four-digit one (5641AS
/// and 5641BS), from the maker's sheets https://www.xlitx.com/datasheet/<name>.pdf, read 2026-12-31; the common pins of digit 1 to 4 (one digit: 3 and 8).
const SEG1: [usize; 8] = [7, 6, 4, 2, 1, 9, 10, 5];
const COM1: [usize; 2] = [3, 8];
const SEG4: [usize; 8] = [11, 7, 4, 2, 1, 10, 5, 3];
const COM4: [usize; 4] = [12, 9, 8, 6];
pub const TM_PINS: [&str; 5] = ["VCC", "GND", "STB", "CLK", "DIO"];

impl Part {
    fn place(&self, i: usize) -> Result<Place, String> { self.pins.get(i).ok_or(format!("{}: its place is missing", self.id)).and_then(|s| Place::parse(s).map_err(|e| format!("{}: {e}", self.id))) }
    /// The legs in pin order: (name, place). Err: the part does not fit there.
    pub fn legs(&self, columns: u8) -> Result<Vec<(String, Place)>, String> {
        let at = |row: char, col: i32| if (1..=columns as i32).contains(&col) { Ok(Place::Hole(row, col as u8)) } else { Err(format!("{} does not fit: it reaches over the end of the breadboard", self.id)) };
        let first = || match self.place(0)? { Place::Hole(r, c) => Ok((r, c as i32)), _ => Err(format!("{}: pin 1 belongs in a hole of rows a to j", self.id)) };
        // n legs a side: 1 to n along the lower row from the left, n+1 to 2n back along the upper row
        let dual = |n: i32, low: char, high: char, c: i32| (1..=2 * n).map(|k| Ok((k.to_string(), if k <= n { at(low, c + k - 1)? } else { at(high, c + 2 * n - k)? }))).collect::<Result<Vec<_>, String>>();
        let gap = |n: i32| { let (r, c) = first()?; if r != 'e' { return Err(format!("{} belongs across the middle gap: pin 1 in row e", self.id)); } dual(n, 'e', 'f', c) };
        match self.kind.as_str() {
            "led" => Ok(vec![("long leg".into(), self.place(0)?), ("short leg".into(), self.place(1)?)]),
            "resistor" => Ok(vec![("1".into(), self.place(0)?), ("2".into(), self.place(1)?)]),
            // Omron B3F (en-b3f.pdf, read 2026-12-31): legs 4.5 mm and 6.5 mm apart; the two over the gap are one contact
            "button" => { let (r, c) = first()?; if r != 'e' { return Err(format!("{} belongs across the middle gap: first leg in row e", self.id)); }
                Ok(vec![("1".into(), at('e', c)?), ("2".into(), at('f', c)?), ("3".into(), at('e', c + 2)?), ("4".into(), at('f', c + 2)?)]) }
            "slide" => { let (r, c) = first()?; (0..3).map(|k| Ok(((k + 1).to_string(), at(r, c + k)?))).collect() }
            "dip4" => gap(4), "dip8" => gap(8),
            "digit1" | "digit4" => { let (r, c) = first()?;
                // the two rows of legs are 15.24 mm apart: six holes
                let up = match r { 'e' => 'i', 'd' => 'h', 'c' => 'g', 'b' => 'f', _ => return Err(format!("{} belongs across the middle gap: pin 1 in row b, c, d or e", self.id)) };
                dual(if self.kind == "digit1" { 5 } else { 6 }, r, up, c) }
            "tm1638" => Ok(TM_PINS.iter().map(|n| (n.to_string(), Place::Lead(self.id.clone(), n.to_string()))).collect()),
            k => match chips::logic(k) { Some(l) => gap(l.pins.len() as i32 / 2), None => Err(format!("{}: `{k}` is no part this version knows", self.id)) },
        }
    }
    /// The name shown beside the part: the student's, else the id.
    pub fn name(&self) -> &str { if self.label.is_empty() { &self.id } else { &self.label } }
    pub fn family(&self) -> &str { if self.family.is_empty() { "74LS" } else { &self.family } }
    /// Switches the part has: what the simulation can press.
    pub fn switches(&self) -> usize { match self.kind.as_str() { "button" | "slide" => 1, "dip4" => 4, "dip8" => 8, "tm1638" => 8, _ => 0 } }
    /// Lamps the part has, in the order of `Circuit::lamps` and of the simulation's output vector.
    pub fn lamps(&self) -> usize { match self.kind.as_str() { "led" => 1, "digit1" => 8, "digit4" => 32, "tm1638" => 72, _ => 0 } }
}

// ------------------------------------------------------------------------------------------------------------------------- FPGA board
/// A design port bit on a pin of the board, as the pin file says.
#[derive(Clone, Debug, PartialEq)]
pub struct PortUse { /** `led[2]` */ pub bit: String, pub port: String, /** place above the port's lowest bit */ pub off: usize, pub input: bool, pub inout: bool, pub pull_up: bool }
#[derive(Clone, Debug)]
pub struct BoardPin {
    /// `27`, `GND`, `GND/2`: what follows `board.` in a place
    pub key: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    /// in the upper pin row of the drawing
    pub up: bool,
    /// a supply pin's voltage, 0 for ground
    pub volts: Option<f32>,
    /// a signal pin's voltage
    pub io: Option<f32>,
    /// its resource in `board.json`, and what the board itself has on it (`LED`, `Button S1`)
    pub res: Option<String>,
    pub on_board: Option<String>,
    /// why a design must not use it
    pub reserved: Option<String>,
    pub port: Option<PortUse>,
}
#[derive(Clone, Debug, Default)]
pub struct BoardPins {
    pub id: String, pub title: String, pub size: [f32; 2], pub mhz: f64, pub pins: Vec<BoardPin>,
    /// the board's drawing is enlarged by this, so that its connectors have the breadboard's hole distance
    pub scale: f32,
    /// a large board with Pmod connectors at its sides: the breadboard is on its right, not below it
    pub beside: bool,
}

fn volts(std: &str) -> Option<f32> { match std { "LVCMOS33" | "LVTTL33" => Some(3.3), "LVCMOS25" => Some(2.5), "LVCMOS18" => Some(1.8), "LVCMOS15" => Some(1.5), "LVCMOS12" => Some(1.2), _ => None } }
impl BoardPins {
    /// The pin rows of a board from its drawing and data; with a project, the design's ports on them.
    pub fn of(b: &BoardPack, l: &Layout, p: Option<&Project>) -> BoardPins {
        let mut o = BoardPins { id: b.id.clone(), title: b.title.clone(), size: l.size, mhz: b.clock.mhz, pins: vec![], scale: 1.0, beside: false };
        let table = p.map(|p| (PinTable::from_project(p, b), p));
        let pulls = table.as_ref().map(|(_, p)| pin_text(p).map(|(n, t)| crate::board::pullups(n, t)).unwrap_or_default()).unwrap_or_default();
        for s in l.shapes.iter().filter(|s| s.kind == "pinrow") {
            let names: Vec<&str> = s.extra.get("names").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
            for (i, n) in names.iter().enumerate().filter(|x| !["", "-"].contains(x.1)) {
                let k = o.pins.iter().filter(|q| q.name == *n).count();
                let r = b.by_pin(n);
                let port = table.as_ref().zip(r).and_then(|((t, _), r)| t.bits.iter().find(|x| t.assign.get(&x.name) == Some(&r.id)))
                    .map(|x| PortUse { bit: x.name.clone(), port: x.base.clone(), off: x.off.unwrap_or(0), input: x.input, inout: x.inout, pull_up: pulls.contains(&x.name) });
                o.pins.push(BoardPin {
                    key: if k == 0 { n.to_string() } else { format!("{n}/{}", k + 1) }, name: n.to_string(), x: s.x + i as f32 * s.num_field("pitch").unwrap_or(PITCH as f64) as f32, y: s.y,
                    up: s.y < l.size[1] / 2.0,
                    volts: match *n { "GND" => Some(0.0), "5V" => Some(5.0), "3V3" => Some(3.3), "2V5" => Some(2.5), "1V8" => Some(1.8), _ => None },
                    io: r.and_then(|r| volts(&r.std)), res: r.map(|r| r.id.clone()), on_board: r.filter(|r| r.group != "pins").map(|r| if r.label.is_empty() { r.id.clone() } else { r.label.clone() }),
                    reserved: b.reserved(n).map(String::from), port,
                });
            }
        }
        o.pmods(b, l, |r| table.as_ref().and_then(|(t, _)| t.bits.iter().find(|x| t.assign.get(&x.name).map(String::as_str) == Some(r)))
            .map(|x| PortUse { bit: x.name.clone(), port: x.base.clone(), off: x.off.unwrap_or(0), input: x.input, inout: x.inout, pull_up: pulls.contains(&x.name) }));
        o
    }
    /// The Pmod connectors of a board without pin rows (Nexys A7): two rows of six holes, 29 drawing units apart. An analog connector (JXADC) is left out.
    fn pmods(&mut self, b: &BoardPack, l: &Layout, port: impl Fn(&str) -> Option<PortUse>) {
        const STEP: f32 = 29.0;
        if !self.pins.is_empty() { return; }
        for d in b.parts.iter().filter(|d| d.model == "pmod") {
            let Some(s) = l.shapes.iter().find(|s| s.kind == "pmod" && s.label == d.label && !s.extra.contains_key("xadc")) else { continue };
            let left = s.str_field("side") == Some("left");
            for n in 1..=12u8 {
                let (row, inner) = ((n - 1) % 6, n > 6);
                let x = if left { s.x + 127.0 + if inner { 34.0 } else { 0.0 } } else { s.x - 22.0 - if inner { 34.0 } else { 0.0 } };
                let y = s.y + 20.0 + STEP * if left { 5 - row } else { row } as f32;
                // from the board's data, not from the drawing: the web version's drawing has no pins there
                let r = d.roles.get(&n.to_string()).and_then(|r| r.list().first().copied()).and_then(|id| b.by_id(id));
                let volts = match row { 4 => Some(0.0), 5 => Some(3.3), _ => None };
                if volts.is_none() && r.is_none() { continue; }
                let key = format!("{}{n}", d.label);
                self.pins.push(BoardPin { name: key.clone(), key, x: x * PITCH / STEP, y: y * PITCH / STEP, up: false, volts, io: r.and_then(|r| crate::breadboard::volts(&r.std)), res: r.map(|r| r.id.clone()), on_board: None,
                    reserved: r.and_then(|r| b.reserved(&r.pin)).map(String::from), port: r.and_then(|r| port(&r.id)) });
            }
        }
        if !self.pins.is_empty() { self.scale = PITCH / STEP; self.beside = true; self.size = [l.size[0] * self.scale, l.size[1] * self.scale]; }
    }
    pub fn pin(&self, key: &str) -> Option<&BoardPin> { self.pins.iter().find(|p| p.key == key) }
}
/// The project's pin file: (name, text).
pub(crate) fn pin_text(p: &Project) -> Option<(&str, &str)> {
    p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == crate::project::Kind::Constraint)).map(|d| (d.name.as_str(), d.text.as_str()))
}

/// The drawing beside board `to`, or with the 5 V supply (`None`): the supply wires go to the other one's supply pins. The wires on signal pins have
/// no place there and go; their number is returned.
pub fn with_board(d: &Doc, to: Option<&BoardPins>, from: Option<&BoardPins>) -> (Doc, usize) {
    let mut o = d.clone();
    o.board = to.map(|b| b.id.clone()).unwrap_or_default();
    if d.parts.is_empty() && d.wires.is_empty() { o.columns = Doc::new(&o.board).columns; return (o, 0); }
    let mut used: Vec<String> = vec![];
    let high = to.and_then(|b| b.pins.iter().filter_map(|p| p.volts).max_by(f32::total_cmp));
    let mut gone = 0;
    o.wires.retain_mut(|w| {
        for e in [&mut w.from, &mut w.to] {
            let ground = match Place::parse(e) {
                Ok(Place::Supply(plus)) => !plus,
                Ok(Place::Board(k)) => match from.and_then(|b| b.pin(&k)).and_then(|p| p.volts) { Some(v) => v == 0.0, None => { gone += 1; return false; } },
                _ => continue,
            };
            *e = match to {
                None => Place::Supply(!ground).text(),
                Some(b) => {
                    let fit = |p: &&BoardPin| p.volts == if ground { Some(0.0) } else { high };
                    let Some(q) = b.pins.iter().filter(fit).find(|p| !used.contains(&p.key)).or_else(|| b.pins.iter().find(fit)) else { gone += 1; return false };
                    used.push(q.key.clone());
                    Place::Board(q.key.clone()).text()
                }
            };
        }
        true
    });
    (o, gone)
}

// ------------------------------------------------------------------------------------------------------------------------- circuit
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link { /** control `ctl` joins the nets while it is `on` */ Switch { ctl: usize, on: bool }, Mid, Weak }
#[derive(Clone, Debug)]
pub struct Control { pub part: usize, /** which switch of the part */ pub bit: usize, /** the net that carries its signal: not a supply */ pub net: Option<usize> }
#[derive(Clone, Debug)]
pub struct Lamp { pub part: usize, pub bit: usize, pub anode: usize, pub cathode: usize }
#[derive(Clone, Debug)]
pub struct Chip { pub part: usize, pub nets: Vec<usize>, pub powered: bool }
/// A design port bit on a net: index into `BoardPins::pins`.
#[derive(Clone, Debug)]
pub struct Tap { pub net: usize, pub pin: usize, pub port: PortUse }

/// The drawing as a circuit.
#[derive(Clone, Debug, Default)]
pub struct Circuit {
    /// the places on each net
    pub nets: Vec<Vec<Place>>,
    net_of: BTreeMap<Node, usize>,
    /// a net's supply voltage, 0 for ground
    pub supply: Vec<Option<f32>>,
    pub links: Vec<(usize, usize, Link)>,
    /// nets a pin itself pulls high (an FPGA pin's pull-up, an input that reads high when open)
    pub pulls: BTreeSet<usize>,
    pub controls: Vec<Control>,
    pub lamps: Vec<Lamp>,
    pub chips: Vec<Chip>,
    pub taps: Vec<Tap>,
    /// TM1638 modules: (part, nets of `TM_PINS`)
    pub modules: Vec<(usize, [usize; 5])>,
    /// what the drawing names wrongly (a place that does not exist, a part that does not fit)
    pub errors: Vec<Note>,
    /// legs and wire ends by hole, for the checks
    used: BTreeMap<Place, Vec<String>>,
    /// net -> legs on it: (part, leg name)
    legs: Vec<Vec<(usize, String)>>,
}

/// One finding about the wiring.
#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub id: &'static str, pub sev: Sev, pub text: String, /** what to point at: places and part ids */ pub at: Vec<String> }
fn note(id: &'static str, sev: Sev, text: String, at: Vec<String>) -> Note { Note { id, sev, text, at } }

struct Find(Vec<usize>);
impl Find {
    fn new_id(&mut self) -> usize { self.0.push(self.0.len()); self.0.len() - 1 }
    fn root(&mut self, mut i: usize) -> usize { while self.0[i] != i { self.0[i] = self.0[self.0[i]]; i = self.0[i]; } i }
    fn join(&mut self, a: usize, b: usize) { let (a, b) = (self.root(a), self.root(b)); self.0[a.max(b)] = a.min(b); }
}

impl Circuit {
    pub fn new(d: &Doc, b: Option<&BoardPins>) -> Circuit {
        let mut c = Circuit::default();
        let mut uf = Find(vec![]);
        let mut ids: BTreeMap<Node, usize> = BTreeMap::new();
        let mut places: Vec<(usize, Place)> = vec![];
        let on_sheet = |p: &Place| match p {
            Place::Hole(_, col) => *col <= d.columns,
            // the rails have groups of five holes
            Place::Rail(_, _, col) => *col <= d.columns && col % 6 != 0,
            Place::Board(k) => b.map_or(false, |b| b.pin(k).is_some()),
            Place::Supply(_) => b.is_none(),
            Place::Lead(id, n) => d.part(id).map_or(false, |q| q.kind == "tm1638" && TM_PINS.contains(&n.as_str())),
        };
        let mut put = |uf: &mut Find, p: &Place| -> usize { let i = *ids.entry(p.node()).or_insert_with(|| uf.new_id()); places.push((i, p.clone())); i };
        // every supply counts, used or not: a net of its own costs nothing
        let mut supplies: Vec<(usize, f32)> = vec![];
        match b {
            Some(b) => for q in &b.pins { if let Some(v) = q.volts { supplies.push((put(&mut uf, &Place::Board(q.key.clone())), v)); } },
            None => for (p, v) in [(true, 5.0), (false, 0.0)] { supplies.push((put(&mut uf, &Place::Supply(p)), v)); },
        }
        for w in &d.wires {
            match (Place::parse(&w.from), Place::parse(&w.to)) {
                (Ok(x), Ok(y)) if on_sheet(&x) && on_sheet(&y) => {
                    let (i, j) = (put(&mut uf, &x), put(&mut uf, &y));
                    uf.join(i, j);
                    for p in [x, y] { c.used.entry(p).or_default().push(format!("a {} wire", w.color)); }
                }
                (x, y) => { let bad = [(&w.from, x), (&w.to, y)].into_iter().find(|(_, r)| !matches!(r, Ok(p) if on_sheet(p))).map(|x| x.0.clone()).unwrap_or_default();
                    c.errors.push(note("BB-001", Sev::Error, format!("a wire ends at `{bad}`, which is not there"), vec![])); }
            }
        }
        // the legs of every part: nets by leg
        let mut legs: Vec<Vec<usize>> = vec![];
        for q in &d.parts {
            let l = q.legs(d.columns).and_then(|l| match l.iter().find(|x| !on_sheet(&x.1)) { Some(x) => Err(format!("{} has a leg at `{}`, which is not there", q.id, x.1.text())), None => Ok(l) });
            match l {
                Ok(l) => {
                    legs.push(l.iter().map(|(_, p)| put(&mut uf, p)).collect());
                    for (n, p) in l { if !matches!(p, Place::Lead(..)) { c.used.entry(p).or_default().push(format!("{} {n}", q.id)); } }
                }
                Err(e) => { c.errors.push(note("BB-001", Sev::Error, e, vec![q.id.clone()])); legs.push(vec![]); }
            }
        }
        for (q, l) in d.parts.iter().zip(&legs) { if q.kind == "button" && l.len() == 4 { uf.join(l[0], l[1]); uf.join(l[2], l[3]); } if q.kind == "digit1" && l.len() == 10 { uf.join(l[2], l[7]); } }
        // FPGA pins that carry a port of the design
        let mut taps = vec![];
        if let Some(b) = b { for (i, q) in b.pins.iter().enumerate() { let n = Node::At(Place::Board(q.key.clone())); if let (Some(u), Some(&k)) = (&q.port, ids.get(&n)) { taps.push((k, i, u.clone())); } } }
        // number the nets
        let mut num: BTreeMap<usize, usize> = BTreeMap::new();
        for i in 0..uf.0.len() { let r = uf.root(i); let n = num.len(); num.entry(r).or_insert(n); }
        let mut net = |i: usize| num[&uf.root(i)];
        c.nets = vec![vec![]; num.len()];
        for (i, p) in places { let n = net(i); if !c.nets[n].contains(&p) { c.nets[n].push(p); } }
        c.net_of = ids.into_iter().map(|(k, i)| (k, net(i))).collect();
        c.supply = vec![None; c.nets.len()];
        let mut volt_of: BTreeMap<usize, Vec<f32>> = BTreeMap::new();
        for (i, v) in supplies { let e = volt_of.entry(net(i)).or_default(); if !e.contains(&v) { e.push(v); } }
        for (n, v) in volt_of {
            c.supply[n] = Some(v[0]);
            if v.len() > 1 {
                let t = v.iter().map(|x| if *x == 0.0 { "GND".to_string() } else { format!("{x} V") }).collect::<Vec<_>>().join(" and ");
                c.errors.push(note("BB-002", Sev::Error, format!("short circuit: {t} are joined by wires"), c.nets[n].iter().map(Place::text).collect()));
            }
        }
        c.taps = taps.into_iter().map(|(i, pin, port)| Tap { net: net(i), pin, port }).collect();
        for t in &c.taps { if t.port.pull_up && (t.port.input || t.port.inout) { c.pulls.insert(t.net); } }
        // the parts
        c.legs = vec![vec![]; c.nets.len()];
        for (k, (q, l)) in d.parts.iter().zip(&legs).enumerate() {
            if l.is_empty() { continue; }
            let l: Vec<usize> = l.iter().map(|i| net(*i)).collect();
            if let Ok(names) = q.legs(d.columns) { for (n, (name, _)) in l.iter().zip(names) { c.legs[*n].push((k, name)); } }
            match q.kind.as_str() {
                "led" => c.lamps.push(Lamp { part: k, bit: 0, anode: l[0], cathode: l[1] }),
                "resistor" => c.links.push((l[0], l[1], if q.ohm < WEAK_OHM { Link::Mid } else { Link::Weak })),
                "button" => c.switch(k, 0, &[(l[0], l[2], true)]),
                "slide" => c.switch(k, 0, &[(l[1], l[0], false), (l[1], l[2], true)]),
                "dip4" | "dip8" => { let n = l.len() / 2; for i in 0..n { c.switch(k, i, &[(l[i], l[2 * n - 1 - i], true)]); } }
                "digit1" | "digit4" => {
                    let (seg, com): (&[usize; 8], &[usize]) = if q.kind == "digit1" { (&SEG1, &COM1[..1]) } else { (&SEG4, &COM4) };
                    for (d, cp) in com.iter().enumerate() { for (s, sp) in seg.iter().enumerate() {
                        let (a, b) = (l[sp - 1], l[cp - 1]);
                        c.lamps.push(Lamp { part: k, bit: d * 8 + s, anode: if q.anode { b } else { a }, cathode: if q.anode { a } else { b } });
                    } }
                }
                "tm1638" => c.modules.push((k, [l[0], l[1], l[2], l[3], l[4]])),
                kind => if let Some(g) = chips::logic(kind) {
                    // a 74LS chip does not work below 4.75 V, so not on the 3.3 V of a Pmod connector (author, 2027-01-02)
                    let ok = c.supply[l[g.vcc]].map_or(false, |v| v >= if q.family() == "74LS" { LS_MIN_V } else { 2.0 }) && c.supply[l[g.gnd]] == Some(0.0);
                    for h in &g.high { c.pulls.insert(l[*h]); }
                    c.chips.push(Chip { part: k, nets: l, powered: ok });
                },
            }
        }
        c
    }
    fn switch(&mut self, part: usize, bit: usize, paths: &[(usize, usize, bool)]) {
        let ctl = self.controls.len();
        for &(a, b, on) in paths { self.links.push((a, b, Link::Switch { ctl, on })); }
        let (a, b, _) = paths[0];
        self.controls.push(Control { part, bit, net: [a, b].into_iter().find(|n| self.supply[*n].is_none()) });
    }
    pub fn net_at(&self, p: &Place) -> Option<usize> { self.net_of.get(&p.node()).copied() }
    /// The legs on a net: (part index, leg name).
    pub fn legs_on(&self, net: usize) -> &[(usize, String)] { &self.legs[net] }
    /// Has this net a level, 0 or 1, for every position of the switches and every level of the design's outputs on it? A net a chip, a module or a
    /// two-way pin drives, and one with many switches, is not looked into: false.
    pub fn always_known(&self, net: usize, d: &Doc) -> bool {
        const MOST: usize = 8;
        let mut on = BTreeSet::from([net]);
        // nothing reaches a supply line through a switch or a resistor
        while self.supply[net].is_none() {
            let more: Vec<usize> = self.links.iter().flat_map(|l| [(l.0, l.1), (l.1, l.0)]).filter(|(a, b)| on.contains(a) && !on.contains(b) && self.supply[*b].is_none()).map(|x| x.1).collect();
            if more.is_empty() { break; }
            on.extend(more);
        }
        let chip_out = |c: &Chip| chips::logic(&d.parts[c.part].kind).map_or(true, |g| g.outs.iter().any(|o| on.contains(&c.nets[o.0])));
        if self.chips.iter().any(chip_out) || self.modules.iter().any(|m| on.contains(&m.1[4])) || self.taps.iter().any(|t| t.port.inout && on.contains(&t.net)) { return false; }
        let mut ctls: Vec<usize> = self.links.iter().filter(|l| on.contains(&l.0) || on.contains(&l.1)).filter_map(|l| if let Link::Switch { ctl, .. } = l.2 { Some(ctl) } else { None }).collect();
        ctls.sort(); ctls.dedup();
        let outs: Vec<usize> = (0..self.taps.len()).filter(|k| !self.taps[*k].port.input && on.contains(&self.taps[*k].net)).collect();
        if ctls.len() + outs.len() > MOST { return false; }
        (0..1usize << (ctls.len() + outs.len())).all(|v| {
            let mut ctl = vec![false; self.controls.len()];
            for (i, c) in ctls.iter().enumerate() { ctl[*c] = v >> i & 1 == 1; }
            let out = |k: usize| outs.iter().position(|o| *o == k).map_or(L::X, |i| L::of(v >> (ctls.len() + i) & 1 == 1));
            self.settle(&ctl, &out, d, None).net[net] != L::X
        })
    }
    /// The switches as the drawing has them at the start.
    pub fn start(&self, d: &Doc) -> Vec<bool> { self.controls.iter().map(|c| d.parts[c.part].on >> c.bit & 1 == 1).collect() }
}

// ------------------------------------------------------------------------------------------------------------------------- levels
/// What pulls on a net at one strength: something high, something low, something unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pull { h: bool, l: bool, x: bool }
impl Pull {
    fn any(self) -> bool { self.h || self.l || self.x }
    fn add(&mut self, o: Pull) { self.h |= o.h; self.l |= o.l; self.x |= o.x; }
    fn level(self) -> L { if self.x || self.h == self.l { L::X } else { L::of(self.h) } }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Levels {
    pub net: Vec<L>,
    /// nothing drives the net
    pub open: Vec<bool>,
    pub lamp: Vec<L>,
    /// nets where a high and a low drive meet at full strength
    pub fight: Vec<usize>,
    /// false: the circuit does not come to rest
    pub steady: bool,
}

impl Circuit {
    /// The levels of all nets for switch positions `ctl` and the levels the design gives its output pins (`fpga`, by index in `taps`); `prev` is
    /// where the circuit was before, so that a latch made of gates keeps its state.
    pub fn settle(&self, ctl: &[bool], fpga: &dyn Fn(usize) -> L, d: &Doc, prev: Option<&Levels>) -> Levels {
        let mut lv: Vec<L> = prev.filter(|p| p.net.len() == self.nets.len()).map(|p| p.net.clone()).unwrap_or_else(|| vec![L::X; self.nets.len()]);
        let mut moved = vec![false; self.nets.len()];
        let limit = 4 * self.nets.len() + 40;
        let mut out = Levels { steady: true, ..Default::default() };
        for round in 0..=limit {
            let (new, open, fight) = self.pass(ctl, fpga, d, &lv);
            let same = new == lv;
            if !same && round > limit / 2 { for i in 0..lv.len() { moved[i] |= new[i] != lv[i]; } }
            lv = new;
            (out.open, out.fight) = (open, fight);
            if same { break; }
            // still changing: what moves has no level
            if round == limit { out.steady = false; for i in 0..lv.len() { if moved[i] { lv[i] = L::X; } } }
        }
        out.lamp = self.lamps.iter().map(|l| lv[l.anode].and(lv[l.cathode].not())).map(|v| v).collect();
        out.net = lv;
        out
    }
    fn pass(&self, ctl: &[bool], fpga: &dyn Fn(usize) -> L, d: &Doc, lv: &[L]) -> (Vec<L>, Vec<bool>, Vec<usize>) {
        let n = self.nets.len();
        let (mut s, mut m, mut w) = (vec![Pull::default(); n], vec![Pull::default(); n], vec![Pull::default(); n]);
        let one = |v: L| Pull { h: v == L::Hi, l: v == L::Lo, x: v == L::X };
        for (i, v) in self.supply.iter().enumerate() { if let Some(v) = v { s[i] = one(L::of(*v > 0.0)); } }
        for i in &self.pulls { w[*i].h = true; }
        for (k, t) in self.taps.iter().enumerate() { if !t.port.input { s[t.net].add(one(fpga(k))); } }
        for c in &self.chips {
            let g = chips::logic(&d.parts[c.part].kind).expect("a chip of the circuit is in the table");
            for (i, v, open) in g.outputs(&|i| lv[c.nets[i]]) { s[c.nets[i]].add(match (c.powered, v, open) { (false, ..) => Pull { x: true, ..Default::default() }, (_, L::Hi, true) => Pull::default(), _ => one(v) }); }
        }
        let closed = |l: &Link| matches!(l, Link::Switch { ctl: c, on } if ctl.get(*c).copied().unwrap_or(false) == *on);
        // each strength spreads through closed switches, then through the resistors into the next strength
        let spread = |v: &mut Vec<Pull>, through: &dyn Fn(&Link, usize, &[Pull]) -> Pull| loop {
            let mut change = false;
            for (a, b, l) in &self.links { for (to, from) in [(*a, *b), (*b, *a)] {
                if self.supply[to].is_some() { continue; }
                let mut x = v[to];
                x.add(through(l, from, v));
                if x != v[to] { v[to] = x; change = true; }
            } }
            if !change { break; }
        };
        let mut fight: Vec<usize> = vec![];
        spread(&mut s, &|l, f, v| if closed(l) { v[f] } else { Pull::default() });
        spread(&mut m, &|l, f, v| if closed(l) { v[f] } else if *l == Link::Mid { if s[f].any() { s[f] } else { v[f] } } else { Pull::default() });
        spread(&mut w, &|l, f, v| if closed(l) { v[f] } else { match l {
            Link::Weak => if s[f].any() { s[f] } else if m[f].any() { m[f] } else { v[f] },
            Link::Mid if !s[f].any() && !m[f].any() => v[f],
            _ => Pull::default(),
        } });
        for (a, b, l) in &self.links { if closed(l) { if let (Some(x), Some(y)) = (self.supply[*a], self.supply[*b]) { if (x > 0.0) != (y > 0.0) { fight.push(*a); } } } }
        fight.extend((0..n).filter(|i| s[*i].h && s[*i].l));
        let lv = (0..n).map(|i| if self.supply[i].is_some() { s[i] } else if s[i].any() { s[i] } else if m[i].any() { m[i] } else { w[i] }).map(Pull::level).collect();
        (lv, (0..n).map(|i| !s[i].any() && !m[i].any() && !w[i].any()).collect(), fight)
    }
}

// ------------------------------------------------------------------------------------------------------------------------- truth table
/// What the LEDs show for every position of the switches; the inputs are the levels on the switches' signal nets.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Table { pub inputs: Vec<String>, pub outputs: Vec<String>, pub rows: Vec<(Vec<L>, Vec<L>)> }
pub const MAX_INPUTS: usize = 10;

/// The name of a switch: the part's, with the number of the switch for a DIP switch (`SW1.3`); labels separated by blanks name each switch.
pub fn control_name(d: &Doc, c: &Control) -> String {
    let p = &d.parts[c.part];
    let n: Vec<&str> = p.label.split_whitespace().collect();
    if p.switches() == 1 { p.name().to_string() } else if n.len() == p.switches() { n[c.bit].to_string() } else { format!("{}.{}", p.name(), c.bit + 1) }
}
pub fn truth_table(d: &Doc) -> Result<Table, String> {
    let c = Circuit::new(d, None);
    if let Some(e) = c.errors.first() { return Err(e.text.clone()); }
    let used: Vec<usize> = (0..c.controls.len()).filter(|i| c.controls[*i].net.map_or(false, |n| c.legs_on(n).iter().any(|l| l.0 != c.controls[*i].part))).collect();
    if used.is_empty() { return Err("no switch is wired to the circuit".into()); }
    if used.len() > MAX_INPUTS { return Err(format!("{} switches: a truth table is made for up to {MAX_INPUTS}", used.len())); }
    let leds: Vec<usize> = (0..c.lamps.len()).filter(|i| d.parts[c.lamps[*i].part].kind == "led").collect();
    if leds.is_empty() { return Err("the breadboard has no LED to read the result from".into()); }
    let mut t = Table { inputs: used.iter().map(|i| control_name(d, &c.controls[*i])).collect(), outputs: leds.iter().map(|i| d.parts[c.lamps[*i].part].name().to_string()).collect(), rows: vec![] };
    for v in 0..1usize << used.len() {
        let mut ctl = c.start(d);
        for (k, i) in used.iter().enumerate() { ctl[*i] = v >> (used.len() - 1 - k) & 1 == 1; }
        let s = c.settle(&ctl, &|_| L::X, d, None);
        t.rows.push((used.iter().map(|i| s.net[c.controls[*i].net.unwrap_or(0)]).collect(), leds.iter().map(|i| s.lamp[*i]).collect()));
    }
    t.rows.sort_by_key(|r| r.0.iter().map(|l| *l as u8).collect::<Vec<_>>());
    Ok(t)
}
pub fn level_char(l: L) -> char { match l { L::Hi => '1', L::Lo => '0', L::X => 'x' } }
impl Table {
    pub fn text(&self) -> String {
        let row = |a: Vec<String>, b: Vec<String>| { let f = |v: Vec<String>, h: &[String]| v.iter().zip(h).map(|(x, h)| format!("{x:>w$}", w = h.chars().count())).collect::<Vec<_>>().join(" "); format!("{} | {}\n", f(a, &self.inputs), f(b, &self.outputs)) };
        let c = |v: &[L]| v.iter().map(|l| level_char(*l).to_string()).collect::<Vec<_>>();
        row(self.inputs.clone(), self.outputs.clone()) + &self.rows.iter().map(|(a, b)| row(c(a), c(b))).collect::<String>()
    }
}

// ------------------------------------------------------------------------------------------------------------------------- wiring list
/// What to do at the desk, in order: the parts, then the wires.
pub fn wiring_list(d: &Doc) -> Vec<String> {
    let mut o = vec![];
    for p in &d.parts {
        let what = match p.kind.as_str() {
            "resistor" => format!("{} resistor", ohm_text(p.ohm)),
            "led" => format!("{} LED", if p.color.is_empty() { "red" } else { &p.color }),
            "digit1" | "digit4" => format!("{}, common {}", title_of(&p.kind), if p.anode { "anode" } else { "cathode" }),
            k if chips::def(k).is_some() => format!("{}{}: {}", p.family(), &k[2..], chips::def(k).map_or("", |c| c.title)),
            k => title_of(k),
        };
        let name = if p.label.is_empty() { p.id.clone() } else { format!("{} ({})", p.id, p.label) };
        let at = match (p.kind.as_str(), p.pins.as_slice()) {
            ("led", [a, b]) => format!("long leg in {}, short leg in {}", words(a), words(b)),
            ("resistor", [a, b]) => format!("from {} to {}", words(a), words(b)),
            ("tm1638", _) => "beside the breadboard".into(),
            ("button" | "slide", [a, ..]) => format!("first leg in {}", words(a)),
            (_, [a, ..]) => format!("pin 1 in {}", words(a)),
            _ => String::new(),
        };
        o.push(format!("{name}: {what}, {at}"));
    }
    for w in &d.wires { o.push(format!("{} wire: {} to {}", w.color, words(&w.from), words(&w.to))); }
    o
}
fn words(s: &str) -> String { Place::parse(s).map_or_else(|_| s.to_string(), |p| p.words()) }
pub fn ohm_text(o: u32) -> String { if o >= 1_000_000 && o % 100_000 == 0 { format!("{} MOhm", o as f32 / 1e6) } else if o >= 1000 { format!("{} kOhm", o as f32 / 1e3) } else { format!("{o} Ohm") } }

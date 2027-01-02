// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The 74-series chips of the virtual breadboard: pin names and logic, one entry a chip. The same entry is calculated here (`Logic`, no FPGA
// needed) and written as Verilog (`verilog.rs`), so both follow one table. Pin numbers and function tables: the makers' datasheets, DIP package,
// read 2026-12-31: https://www.ti.com/lit/ds/symlink/<sn74ls00, 02, 04, 08, 32, 86a, 85, 47, 138, 151, 153, 283>.pdf; the 7483 is no longer on
// TI's site: Fairchild DM74LS83A, DS006378, March 2000 (the copy at sfkaplan.people.amherst.edu).
// Logic only: no delays, no currents.

/// A signal as a chip sees it: known high, known low, or neither (open, or two outputs against each other).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum L { #[default] X, Lo, Hi }
impl L {
    pub fn of(b: bool) -> L { if b { L::Hi } else { L::Lo } }
    pub fn not(self) -> L { match self { L::Hi => L::Lo, L::Lo => L::Hi, L::X => L::X } }
    pub fn and(self, o: L) -> L { if self == L::Lo || o == L::Lo { L::Lo } else if self == L::Hi && o == L::Hi { L::Hi } else { L::X } }
    pub fn or(self, o: L) -> L { self.not().and(o.not()).not() }
    pub fn xor(self, o: L) -> L { if self == L::X || o == L::X { L::X } else { L::of(self != o) } }
}

pub struct ChipDef {
    /// `7400`: the number of the function; the family (74LS, 74HC) is a setting of the placed chip
    pub name: &'static str,
    pub title: &'static str,
    /// pin names from pin 1; a leading `/` marks a pin that is active low
    pub pins: &'static str,
    /// `name=expression;...` over pin names and names defined before; `! & ^ |` and `@(D C B A:0 2 3)` = "the number DCBA is one of these"
    pub logic: &'static str,
    /// outputs that only pull low (open collector)
    pub open: &'static str,
    /// inputs the datasheet allows to be left open, which then read high
    pub high: &'static str,
}

macro_rules! quad { ($n:literal, $t:literal, $op:literal, $inv:literal) => { ChipDef { name: $n, title: $t, pins: "1A 1B 1Y 2A 2B 2Y GND 3Y 3A 3B 4Y 4A 4B VCC",
    logic: concat!("1Y=", $inv, "(1A", $op, "1B);2Y=", $inv, "(2A", $op, "2B);3Y=", $inv, "(3A", $op, "3B);4Y=", $inv, "(4A", $op, "4B)"), open: "", high: "" } } }
const ADD: &str = "c1=A1&B1|C0&(A1|B1);c2=A2&B2|c1&(A2|B2);c3=A3&B3|c2&(A3|B3);S1=A1^B1^C0;S2=A2^B2^c1;S3=A3^B3^c2;S4=A4^B4^c3;C4=A4&B4|c3&(A4|B4)";

pub const CHIPS: &[ChipDef] = &[
    quad!("7400", "4 NAND gates", "&", "!"),
    ChipDef { name: "7402", title: "4 NOR gates", pins: "1Y 1A 1B 2Y 2A 2B GND 3A 3B 3Y 4A 4B 4Y VCC", logic: "1Y=!(1A|1B);2Y=!(2A|2B);3Y=!(3A|3B);4Y=!(4A|4B)", open: "", high: "" },
    ChipDef { name: "7404", title: "6 inverters", pins: "1A 1Y 2A 2Y 3A 3Y GND 4Y 4A 5Y 5A 6Y 6A VCC", logic: "1Y=!1A;2Y=!2A;3Y=!3A;4Y=!4A;5Y=!5A;6Y=!6A", open: "", high: "" },
    quad!("7408", "4 AND gates", "&", ""),
    quad!("7432", "4 OR gates", "|", ""),
    quad!("7486", "4 XOR gates", "^", ""),
    ChipDef { name: "7483", title: "4-bit adder", pins: "A4 S3 A3 B3 VCC S2 B2 A2 S1 A1 B1 GND C0 C4 S4 B4", logic: ADD, open: "", high: "" },
    ChipDef { name: "74283", title: "4-bit adder (other pins than the 7483)", pins: "S2 B2 A2 S1 A1 B1 C0 GND C4 S4 B4 A4 S3 A3 B3 VCC", logic: ADD, open: "", high: "" },
    ChipDef { name: "7485", title: "4-bit comparator", pins: "B3 A<Bin A=Bin A>Bin A>B A=B A<B GND B0 A0 B1 A1 A2 B2 A3 VCC",
        logic: "e3=!(A3^B3);e2=!(A2^B2);e1=!(A1^B1);e0=!(A0^B0);eq=e3&e2&e1&e0;gt=A3&!B3|e3&A2&!B2|e3&e2&A1&!B1|e3&e2&e1&A0&!B0;lt=B3&!A3|e3&B2&!A2|e3&e2&B1&!A1|e3&e2&e1&B0&!A0;\
                A>B=gt|eq&!A<Bin&!A=Bin;A<B=lt|eq&!A>Bin&!A=Bin;A=B=eq&A=Bin", open: "", high: "" },
    ChipDef { name: "74138", title: "3 to 8 decoder", pins: "A B C /G2A /G2B G1 /Y7 GND /Y6 /Y5 /Y4 /Y3 /Y2 /Y1 /Y0 VCC",
        logic: "en=G1&!/G2A&!/G2B;/Y0=!(en&@(C B A:0));/Y1=!(en&@(C B A:1));/Y2=!(en&@(C B A:2));/Y3=!(en&@(C B A:3));/Y4=!(en&@(C B A:4));/Y5=!(en&@(C B A:5));/Y6=!(en&@(C B A:6));/Y7=!(en&@(C B A:7))", open: "", high: "" },
    ChipDef { name: "74151", title: "8 to 1 multiplexer", pins: "D3 D2 D1 D0 Y W /G GND C B A D7 D6 D5 D4 VCC",
        logic: "y=!/G&(D0&@(C B A:0)|D1&@(C B A:1)|D2&@(C B A:2)|D3&@(C B A:3)|D4&@(C B A:4)|D5&@(C B A:5)|D6&@(C B A:6)|D7&@(C B A:7));Y=y;W=!y", open: "", high: "" },
    ChipDef { name: "74153", title: "2 multiplexers, 4 to 1", pins: "/1G B 1C3 1C2 1C1 1C0 1Y GND 2Y 2C0 2C1 2C2 2C3 A /2G VCC",
        logic: "1Y=!/1G&(1C0&@(B A:0)|1C1&@(B A:1)|1C2&@(B A:2)|1C3&@(B A:3));2Y=!/2G&(2C0&@(B A:0)|2C1&@(B A:1)|2C2&@(B A:2)|2C3&@(B A:3))", open: "", high: "" },
    // T1 of the datasheet: the lamp test works while BI is high; a zero with RBI low is blanked and RBO goes low. The outputs only pull low, for a
    // common-anode display; BI/RBO has its own pull-up, RBI may be left open (notes 1 and 3)
    ChipDef { name: "7447", title: "7-segment decoder (common anode)", pins: "B C /LT /BI/RBO /RBI D A GND /e /d /c /b /a /g /f VCC",
        logic: "z=/LT&!/RBI&@(D C B A:0);/BI/RBO=!z;on=/BI/RBO&!z;lt=!/LT;\
                /a=!(on&(lt|@(D C B A:0 2 3 5 7 8 9 13)));/b=!(on&(lt|@(D C B A:0 1 2 3 4 7 8 9 12)));/c=!(on&(lt|@(D C B A:0 1 3 4 5 6 7 8 9 11)));\
                /d=!(on&(lt|@(D C B A:0 2 3 5 6 8 10 11 13 14)));/e=!(on&(lt|@(D C B A:0 2 6 8 10 14)));/f=!(on&(lt|@(D C B A:0 4 5 6 8 9 12 13 14)));\
                /g=!(on&(lt|@(D C B A:2 3 4 5 6 8 9 10 11 12 13 14)))",
        open: "/BI/RBO /a /b /c /d /e /f /g", high: "/BI/RBO /RBI" },
];

#[derive(Clone, Debug, PartialEq)]
pub enum Expr { /** the net at pin index i (0 = pin 1) */ Pin(usize), /** local value i */ Local(usize), Not(Box<Expr>), And(Vec<Expr>), Or(Vec<Expr>), Xor(Box<Expr>, Box<Expr>) }

/// A chip's logic, ready to use.
#[derive(Clone, Debug)]
pub struct Logic {
    pub pins: Vec<String>,
    pub vcc: usize,
    pub gnd: usize,
    /// (name, expression) in order; an expression uses locals before it
    pub locals: Vec<(String, Expr)>,
    /// (pin index, expression, only pulls low)
    pub outs: Vec<(usize, Expr, bool)>,
    /// the pins the logic reads
    pub ins: Vec<usize>,
    /// of these, the ones that read high when open
    pub high: Vec<usize>,
}

pub fn def(name: &str) -> Option<&'static ChipDef> { CHIPS.iter().find(|c| c.name == name) }
/// The logic of chip `name`; worked out once.
pub fn logic(name: &str) -> Option<&'static Logic> {
    static ALL: std::sync::OnceLock<Vec<Logic>> = std::sync::OnceLock::new();
    let i = CHIPS.iter().position(|c| c.name == name)?;
    Some(&ALL.get_or_init(|| CHIPS.iter().map(|c| compile(c).expect("the chip table is checked by a test")).collect())[i])
}

/// The names an expression may use, longest first (`A>Bin` before `A>B`).
struct Scope { names: Vec<(String, Expr)> }
struct Rd<'a> { s: &'a str, scope: &'a Scope }
impl Rd<'_> {
    fn eat(&mut self, c: char) -> bool { self.s = self.s.trim_start(); if self.s.starts_with(c) { self.s = &self.s[c.len_utf8()..]; true } else { false } }
    fn or(&mut self) -> Result<Expr, String> { let mut v = vec![self.xor()?]; while self.eat('|') { v.push(self.xor()?); } Ok(if v.len() == 1 { v.remove(0) } else { Expr::Or(v) }) }
    fn xor(&mut self) -> Result<Expr, String> { let mut a = self.and()?; while self.eat('^') { a = Expr::Xor(Box::new(a), Box::new(self.and()?)); } Ok(a) }
    fn and(&mut self) -> Result<Expr, String> { let mut v = vec![self.one()?]; while self.eat('&') { v.push(self.one()?); } Ok(if v.len() == 1 { v.remove(0) } else { Expr::And(v) }) }
    fn one(&mut self) -> Result<Expr, String> {
        if self.eat('!') { return Ok(Expr::Not(Box::new(self.one()?))); }
        if self.eat('(') { let e = self.or()?; return if self.eat(')') { Ok(e) } else { Err(format!("`)` expected at `{}`", self.s)) }; }
        if self.eat('@') {
            let (body, rest) = self.s.strip_prefix('(').and_then(|t| t.split_once(')')).ok_or("`@(names:numbers)` expected")?;
            self.s = rest;
            let (names, nums) = body.split_once(':').ok_or("`:` expected in `@(...)`")?;
            let v = names.split(' ').map(|n| self.scope.names.iter().find(|x| x.0 == n).map(|x| x.1.clone()).ok_or(format!("unknown name `{n}`"))).collect::<Result<Vec<_>, _>>()?;
            let term = |k: usize| Expr::And(v.iter().enumerate().map(|(i, e)| if k >> (v.len() - 1 - i) & 1 == 1 { e.clone() } else { Expr::Not(Box::new(e.clone())) }).collect());
            let ks = nums.split(' ').map(|n| n.parse::<usize>().map_err(|e| format!("`{n}`: {e}"))).collect::<Result<Vec<_>, _>>()?;
            return Ok(if ks.len() == 1 { term(ks[0]) } else { Expr::Or(ks.into_iter().map(term).collect()) });
        }
        self.s = self.s.trim_start();
        let (n, e) = self.scope.names.iter().find(|(n, _)| self.s.starts_with(n.as_str())).ok_or(format!("a name expected at `{}`", self.s))?;
        self.s = &self.s[n.len()..];
        Ok(e.clone())
    }
}

fn compile(c: &ChipDef) -> Result<Logic, String> {
    let pins: Vec<String> = c.pins.split(' ').map(String::from).collect();
    let at = |n: &str| pins.iter().position(|p| p == n);
    let list = |t: &str| t.split(' ').filter(|x| !x.is_empty()).map(|n| at(n).ok_or(format!("{}: no pin `{n}`", c.name))).collect::<Result<Vec<_>, _>>();
    let (open, high) = (list(c.open)?, list(c.high)?);
    let mut l = Logic { vcc: at("VCC").ok_or("no VCC")?, gnd: at("GND").ok_or("no GND")?, locals: vec![], outs: vec![], ins: vec![], high, pins: pins.clone() };
    let mut scope = Scope { names: pins.iter().enumerate().map(|(i, p)| (p.clone(), Expr::Pin(i))).collect() };
    for st in c.logic.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        // the name is the longest known pin before an `=`, else what stands before the first `=` (`A=B=eq&...` sets the pin `A=B`)
        let name = pins.iter().filter(|p| st.strip_prefix(p.as_str()).map_or(false, |r| r.starts_with('='))).max_by_key(|p| p.len()).cloned().or_else(|| st.split_once('=').map(|x| x.0.to_string())).ok_or(format!("{}: `{st}`", c.name))?;
        scope.names.sort_by_key(|x| std::cmp::Reverse(x.0.len()));
        let mut rd = Rd { s: &st[name.len() + 1..], scope: &scope };
        let e = rd.or().map_err(|e| format!("{} `{st}`: {e}", c.name))?;
        if !rd.s.trim().is_empty() { return Err(format!("{} `{st}`: `{}` is left over", c.name, rd.s)); }
        match at(&name) {
            Some(i) => l.outs.push((i, e, open.contains(&i))),
            None => { scope.names.push((name.clone(), Expr::Local(l.locals.len()))); l.locals.push((name, e)); }
        }
    }
    fn walk(e: &Expr, v: &mut Vec<usize>) { match e { Expr::Pin(i) => if !v.contains(i) { v.push(*i) }, Expr::Local(_) => {}, Expr::Not(a) => walk(a, v), Expr::And(a) | Expr::Or(a) => a.iter().for_each(|x| walk(x, v)), Expr::Xor(a, b) => { walk(a, v); walk(b, v) } } }
    let mut ins = vec![];
    l.locals.iter().map(|x| &x.1).chain(l.outs.iter().map(|x| &x.1)).for_each(|e| walk(e, &mut ins));
    ins.sort();
    l.ins = ins;
    Ok(l)
}

impl Expr {
    pub fn eval(&self, pin: &dyn Fn(usize) -> L, loc: &[L]) -> L {
        match self {
            Expr::Pin(i) => pin(*i), Expr::Local(i) => loc[*i], Expr::Not(e) => e.eval(pin, loc).not(),
            Expr::And(v) => v.iter().fold(L::Hi, |a, e| a.and(e.eval(pin, loc))), Expr::Or(v) => v.iter().fold(L::Lo, |a, e| a.or(e.eval(pin, loc))),
            Expr::Xor(a, b) => a.eval(pin, loc).xor(b.eval(pin, loc)),
        }
    }
    /// (is known high, is known low) as Verilog over the pairs `pin(i)` and `loc(i)` give.
    pub fn verilog(&self, pin: &dyn Fn(usize) -> (String, String), loc: &dyn Fn(usize) -> (String, String)) -> (String, String) {
        let join = |v: Vec<String>, op: &str| format!("({})", v.join(op));
        match self {
            Expr::Pin(i) => pin(*i), Expr::Local(i) => loc(*i), Expr::Not(e) => { let (h, l) = e.verilog(pin, loc); (l, h) }
            Expr::And(v) => { let (h, l) = v.iter().map(|e| e.verilog(pin, loc)).unzip(); (join(h, " & "), join(l, " | ")) }
            Expr::Or(v) => { let (h, l) = v.iter().map(|e| e.verilog(pin, loc)).unzip(); (join(h, " | "), join(l, " & ")) }
            Expr::Xor(a, b) => { let ((ah, al), (bh, bl)) = (a.verilog(pin, loc), b.verilog(pin, loc)); (format!("({ah} & {bl} | {al} & {bh})"), format!("({ah} & {bh} | {al} & {bl})")) }
        }
    }
}

impl Logic {
    /// What the chip puts on its output pins for the levels `pin`: (pin index, level, only pulls low).
    pub fn outputs(&self, pin: &dyn Fn(usize) -> L) -> Vec<(usize, L, bool)> {
        let mut loc = vec![];
        for (_, e) in &self.locals { let v = e.eval(pin, &loc); loc.push(v); }
        self.outs.iter().map(|(i, e, oc)| (*i, e.eval(pin, &loc), *oc)).collect()
    }
    /// Is pin index `i` one the chip drives?
    pub fn drives(&self, i: usize) -> bool { self.outs.iter().any(|o| o.0 == i) }
    /// The outputs that depend on input pin `i`.
    pub fn feeds(&self, i: usize) -> Vec<usize> {
        fn has(g: &Logic, e: &Expr, i: usize) -> bool { match e { Expr::Pin(k) => *k == i, Expr::Local(k) => has(g, &g.locals[*k].1, i), Expr::Not(a) => has(g, a, i), Expr::And(v) | Expr::Or(v) => v.iter().any(|a| has(g, a, i)), Expr::Xor(a, b) => has(g, a, i) || has(g, b, i) } }
        self.outs.iter().filter(|o| has(self, &o.1, i)).map(|o| o.0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The outputs of `chip` as text (`H`, `L`, `x`) in the order of `outs`, for inputs given by name.
    fn run(chip: &str, ins: &[(&str, bool)], outs: &str) -> String {
        let l = logic(chip).unwrap();
        let mut lv = vec![L::X; l.pins.len()];
        for (n, v) in ins { lv[l.pins.iter().position(|p| p == n).unwrap_or_else(|| panic!("{chip} has no {n}"))] = L::of(*v); }
        for &h in &l.high { if lv[h] == L::X { lv[h] = L::Hi; } }
        // a wired pin such as BI/RBO reads what the chip itself pulls low
        let o = l.outputs(&|i| lv[i]);
        for (i, v, _) in &o { if l.high.contains(i) && *v == L::Lo { lv[*i] = L::Lo; } }
        let o = l.outputs(&|i| lv[i]);
        outs.split(' ').map(|n| match o.iter().find(|x| l.pins[x.0] == n).unwrap_or_else(|| panic!("{chip} has no output {n}")).1 { L::Hi => 'H', L::Lo => 'L', L::X => 'x' }).collect()
    }
    fn bits<'a>(names: &[&'a str], v: usize) -> Vec<(&'a str, bool)> { names.iter().enumerate().map(|(i, n)| (*n, v >> i & 1 == 1)).collect() }

    #[test]
    fn every_chip_has_its_supply_and_every_other_pin_is_used() {
        for c in CHIPS {
            let l = compile(c).unwrap();
            assert!([14, 16].contains(&l.pins.len()), "{}", c.name);
            for i in 0..l.pins.len() { assert_eq!((i == l.vcc) as u8 + (i == l.gnd) as u8 + (l.ins.contains(&i) || l.drives(i)) as u8, 1, "{} pin {} {}", c.name, i + 1, l.pins[i]); }
        }
        // the corner supply pins, but the 7483
        for c in CHIPS { let l = logic(c.name).unwrap(); assert_eq!((l.vcc + 1, l.gnd + 1), if c.name == "7483" { (5, 12) } else { (l.pins.len(), l.pins.len() / 2) }, "{}", c.name); }
    }

    #[test]
    fn gates_follow_their_tables() {
        for (chip, want) in [("7400", "HHHL"), ("7402", "HLLL"), ("7408", "LLLH"), ("7432", "LHHH"), ("7486", "LHHL")] {
            for g in ["1", "2", "3", "4"] {
                let (a, b, y) = (format!("{g}A"), format!("{g}B"), format!("{g}Y"));
                let got: String = (0..4).map(|v| run(chip, &bits(&[&a, &b], v), &y)).collect();
                assert_eq!(got, want, "{chip} gate {g}");
            }
        }
        assert_eq!(run("7404", &[("6A", true), ("1A", false)], "6Y 1Y 2Y"), "LHx");
        // one known input decides when it can
        assert_eq!(run("7400", &[("1A", false)], "1Y"), "H");
        assert_eq!(run("7486", &[("1A", false)], "1Y"), "x");
    }

    #[test]
    fn adders_add_and_the_comparator_compares() {
        for chip in ["7483", "74283"] { for v in 0..512usize {
            let (a, b, c) = (v & 15, v >> 4 & 15, v >> 8);
            let s = a + b + c;
            let want: String = (0..5).map(|i| if s >> i & 1 == 1 { 'H' } else { 'L' }).collect();
            assert_eq!(run(chip, &bits(&["A1", "A2", "A3", "A4", "B1", "B2", "B3", "B4", "C0"], v), "S1 S2 S3 S4 C4"), want, "{chip} {a}+{b}+{c}");
        } }
        for v in 0..2048usize {
            let (a, b, k) = (v & 15, v >> 4 & 15, v >> 8);
            // the last five rows of the function table: A = B, the cascade inputs decide (k: bit 0 A>B, bit 1 A<B, bit 2 A=B)
            let want = if a > b { "HLL" } else if a < b { "LHL" } else if k & 4 != 0 { "LLH" } else { ["HHL", "HLL", "LHL", "LLL"][k & 3] };
            assert_eq!(run("7485", &bits(&["A0", "A1", "A2", "A3", "B0", "B1", "B2", "B3", "A>Bin", "A<Bin", "A=Bin"], v), "A>B A<B A=B"), want, "{a} {b} {k}");
        }
    }

    #[test]
    fn decoder_and_multiplexers_select() {
        let y: Vec<String> = (0..8).map(|i| format!("/Y{i}")).collect();
        for v in 0..64usize {
            let on = v >> 3 == 1;
            let want: String = (0..8).map(|i| if on && i == v & 7 { 'L' } else { 'H' }).collect();
            assert_eq!(run("74138", &bits(&["A", "B", "C", "G1", "/G2A", "/G2B"], v), &y.join(" ")), want);
        }
        for v in 0..4096usize {
            let y = v >> 11 == 0 && v >> (v >> 8 & 7) & 1 == 1;
            assert_eq!(run("74151", &bits(&["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "A", "B", "C", "/G"], v), "Y W"), if y { "HL" } else { "LH" });
        }
        for v in 0..128usize {
            let y = v >> 6 == 0 && v >> (v >> 4 & 3) & 1 == 1;
            for g in ["1", "2"] {
                let n: Vec<String> = [format!("{g}C0"), format!("{g}C1"), format!("{g}C2"), format!("{g}C3"), "A".into(), "B".into(), format!("/{g}G")].to_vec();
                assert_eq!(run("74153", &bits(&n.iter().map(|s| s.as_str()).collect::<Vec<_>>(), v), &format!("{g}Y")), if y { "H" } else { "L" });
            }
        }
    }

    #[test]
    fn the_7447_draws_the_datasheets_figures() {
        // table T1, segments a to g, 1 = ON
        let t1 = ["1111110", "0110000", "1101101", "1111001", "0110011", "1011011", "0011111", "1110000", "1111111", "1110011", "0001101", "0011001", "0100011", "1001011", "0001111", "0000000"];
        let seg = "/a /b /c /d /e /f /g";
        for (n, want) in t1.iter().enumerate() {
            let mut i = bits(&["A", "B", "C", "D"], n);
            i.push(("/LT", true));
            let got: String = run("7447", &i, seg).chars().map(|c| if c == 'L' { '1' } else { '0' }).collect();
            assert_eq!(got, *want, "{n}");
        }
        let zero = |x: (&'static str, bool), y: (&'static str, bool)| { let mut i = bits(&["A", "B", "C", "D"], 0); i.push(x); i.push(y); run("7447", &i, &format!("{seg} /BI/RBO")) };
        assert_eq!(zero(("/LT", true), ("/RBI", false)), "HHHHHHHL", "a blanked zero, and RBO tells the next digit");
        assert_eq!(zero(("/LT", false), ("/RBI", true)), "LLLLLLLH", "lamp test");
        assert_eq!(&zero(("/LT", false), ("/BI/RBO", false))[..7], "HHHHHHH", "blanking wins");
    }
}

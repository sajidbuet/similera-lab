// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// G-11 (report 64 row W2): expressions over waveform signals, for virtual buses ({a, b, c}) and derived rows (count == 5, a & ~b, bus[7:4]).
// A small Verilog-like expression language, evaluated sample by sample on four-state values. Plain data and logic, unit tested without a window.
//
// Grammar, lowest precedence first (as in Verilog):
//   or := and ('||' and)* ; and := bor ('&&' bor)* ; bor := bxor ('|' bxor)* ; bxor := band ('^' band)* ; band := eq ('&' eq)*
//   eq := rel (('=='|'!=') rel)* ; rel := sh (('<'|'<='|'>'|'>=') sh)* ; sh := add (('<<'|'>>') add)* ; add := un (('+'|'-') un)*
//   un := ('~'|'!'|'-') un | post ; post := prim ('[' n (':' n)? ']')* ; prim := '(' or ')' | '{' or (',' or)* '}' | literal | name
// Names: letters, digits, `_`, `$` and `.` (a signal inside the design: `dut.u_ctrl.state`). Literals: `5`, `8'hFF`, `4'b10x1`, `'d12`.
//
// Widths: a name its signal's width; `5` the bits it needs; a sized literal its size, an unsized one 32; `~`, unary `-`, `<<`, `>>` the operand's;
// `&`, `|`, `^`, `+`, `-` the wider operand's; comparisons, `!`, `&&`, `||` 1; `{...}` the sum; `[h:l]` h-l+1. At most 63 bits.
// Unknown bits: `&`, `|`, `^`, `~`, selects and concatenation work bit by bit (0 & x is 0, 1 | x is 1); every other operator gives all X when an
// operand has an unknown bit.
use crate::value4::{mask_of, parse_val, Radix, V4};

#[derive(Clone, Debug, PartialEq)]
pub enum Ex {
    Name(String),
    Num(V4, u8),
    Un(char, Box<Ex>),
    Bin(&'static str, Box<Ex>, Box<Ex>),
    Cat(Vec<Ex>),
    Sel(Box<Ex>, u8, u8),
}

/// The most bits an expression can have (the waveform keeps up to 63 bits a signal).
pub const MAX_W: u8 = 63;

struct P<'a> { s: &'a [u8], i: usize }

impl<'a> P<'a> {
    fn ws(&mut self) { while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() { self.i += 1; } }
    fn peek(&mut self, t: &str) -> bool { self.ws(); self.s[self.i..].starts_with(t.as_bytes()) }
    fn eat(&mut self, t: &str) -> bool { if self.peek(t) { self.i += t.len(); true } else { false } }
    /// eats `t` unless it is the start of a longer operator in `not` (so `&` does not eat `&&`, `<` not `<<` or `<=`)
    fn eat_op(&mut self, t: &str, not: &[&str]) -> bool { if not.iter().any(|n| self.peek(n)) { return false; } self.eat(t) }
    fn err<T>(&self, what: &str) -> Result<T, String> { Err(format!("{what} at column {}", self.i + 1)) }

    fn left(&mut self, ops: &[(&'static str, &[&'static str])], next: fn(&mut Self) -> Result<Ex, String>) -> Result<Ex, String> {
        let mut a = next(self)?;
        'outer: loop {
            for (op, not) in ops {
                if self.eat_op(op, not) { let b = next(self)?; a = Ex::Bin(*op, Box::new(a), Box::new(b)); continue 'outer; }
            }
            return Ok(a);
        }
    }
    fn or(&mut self) -> Result<Ex, String> { self.left(&[("||", &[])], Self::and) }
    fn and(&mut self) -> Result<Ex, String> { self.left(&[("&&", &[])], Self::bor) }
    fn bor(&mut self) -> Result<Ex, String> { self.left(&[("|", &["||"])], Self::bxor) }
    fn bxor(&mut self) -> Result<Ex, String> { self.left(&[("^", &[])], Self::band) }
    fn band(&mut self) -> Result<Ex, String> { self.left(&[("&", &["&&"])], Self::eq) }
    fn eq(&mut self) -> Result<Ex, String> { self.left(&[("==", &[]), ("!=", &[])], Self::rel) }
    fn rel(&mut self) -> Result<Ex, String> { self.left(&[("<=", &[]), (">=", &[]), ("<", &["<<"]), (">", &[">>"])], Self::sh) }
    fn sh(&mut self) -> Result<Ex, String> { self.left(&[("<<", &[]), (">>", &[])], Self::add) }
    fn add(&mut self) -> Result<Ex, String> { self.left(&[("+", &[]), ("-", &[])], Self::un) }
    fn un(&mut self) -> Result<Ex, String> {
        for c in ['~', '!', '-'] {
            if self.peek(&c.to_string()) && !(c == '!' && self.peek("!=")) { self.i += 1; return Ok(Ex::Un(c, Box::new(self.un()?))); }
        }
        self.post()
    }
    fn num(&mut self) -> Result<u8, String> {
        self.ws();
        let st = self.i;
        while self.i < self.s.len() && self.s[self.i].is_ascii_digit() { self.i += 1; }
        std::str::from_utf8(&self.s[st..self.i]).ok().and_then(|t| t.parse::<u8>().ok()).map_or_else(|| self.err("a bit number"), Ok)
    }
    fn post(&mut self) -> Result<Ex, String> {
        let mut e = self.prim()?;
        while self.eat("[") {
            let h = self.num()?;
            let l = if self.eat(":") { self.num()? } else { h };
            if !self.eat("]") { return self.err("`]` expected"); }
            if l > h { return self.err("a select is written [high:low]"); }
            e = Ex::Sel(Box::new(e), h, l);
        }
        Ok(e)
    }
    fn prim(&mut self) -> Result<Ex, String> {
        self.ws();
        if self.eat("(") { let e = self.or()?; if !self.eat(")") { return self.err("`)` expected"); } return Ok(e); }
        if self.eat("{") {
            let mut v = vec![self.or()?];
            while self.eat(",") { v.push(self.or()?); }
            if !self.eat("}") { return self.err("`}` or `,` expected"); }
            return Ok(Ex::Cat(v));
        }
        let st = self.i;
        let Some(&c) = self.s.get(self.i) else { return self.err("a name or a number expected") };
        if c.is_ascii_digit() || c == b'\'' {
            // a literal: digits, an optional 'base and its digits (x, z and _ allowed)
            while self.i < self.s.len() && self.s[self.i].is_ascii_digit() { self.i += 1; }
            let sized = self.s.get(self.i) == Some(&b'\'');
            if sized {
                self.i += 1;
                if matches!(self.s.get(self.i), Some(b's' | b'S')) { self.i += 1; }
                if !matches!(self.s.get(self.i), Some(b'b' | b'B' | b'o' | b'O' | b'h' | b'H' | b'd' | b'D')) { return self.err("a base b, o, d or h expected after '"); }
                self.i += 1;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_' || self.s[self.i] == b'?') { self.i += 1; }
            }
            let t = std::str::from_utf8(&self.s[st..self.i]).unwrap_or("");
            let w: u8 = if sized { match t.split('\'').next().filter(|x| !x.is_empty()) { Some(n) => n.parse::<u32>().ok().filter(|n| *n >= 1 && *n <= MAX_W as u32).map(|n| n as u8).map_or_else(|| self.err("a size from 1 to 63"), Ok)?, None => 32 } }
                           else { let n: u64 = t.parse().map_err(|_| format!("`{t}` is not a number"))?; (64 - n.leading_zeros()).max(1).min(MAX_W as u32) as u8 };
            let v = parse_val(t, Radix::Dec, w).ok_or_else(|| format!("`{t}` is not a number"))?;
            return Ok(Ex::Num(v, w));
        }
        if c.is_ascii_alphabetic() || c == b'_' || c == b'$' {
            while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || matches!(self.s[self.i], b'_' | b'$' | b'.')) { self.i += 1; }
            let n = std::str::from_utf8(&self.s[st..self.i]).unwrap_or("").trim_end_matches('.').to_string();
            self.i = st + n.len();
            return Ok(Ex::Name(n));
        }
        self.err("a name or a number expected")
    }
}

/// Parses an expression; the error names the column.
pub fn parse(text: &str) -> Result<Ex, String> {
    let mut p = P { s: text.as_bytes(), i: 0 };
    p.ws();
    if p.i >= p.s.len() { return Err("the expression is empty".into()); }
    let e = p.or()?;
    p.ws();
    if p.i < p.s.len() { return p.err("an operator expected"); }
    Ok(e)
}

/// The signal names an expression reads, in order, once each.
pub fn names(e: &Ex) -> Vec<String> {
    fn go(e: &Ex, o: &mut Vec<String>) {
        match e {
            Ex::Name(n) => { if !o.contains(n) { o.push(n.clone()); } }
            Ex::Num(..) => {}
            Ex::Un(_, a) | Ex::Sel(a, ..) => go(a, o),
            Ex::Bin(_, a, b) => { go(a, o); go(b, o); }
            Ex::Cat(v) => for x in v { go(x, o) },
        }
    }
    let mut o = vec![];
    go(e, &mut o);
    o
}

/// The width of an expression, given the widths of the names (`width_of` returns None for a name that is not a signal).
pub fn width(e: &Ex, width_of: &dyn Fn(&str) -> Option<u8>) -> Result<u8, String> {
    Ok(match e {
        Ex::Name(n) => width_of(n).ok_or_else(|| format!("`{n}` is not a signal of this waveform"))?,
        Ex::Num(_, w) => *w,
        Ex::Un('!', a) => { width(a, width_of)?; 1 }
        Ex::Un(_, a) => width(a, width_of)?,
        Ex::Bin(op, a, b) => {
            let (wa, wb) = (width(a, width_of)?, width(b, width_of)?);
            match *op { "&" | "|" | "^" | "+" | "-" => wa.max(wb), "<<" | ">>" => wa, _ => 1 }
        }
        Ex::Cat(v) => {
            let mut s = 0u32;
            for x in v { s += width(x, width_of)? as u32; }
            if s > MAX_W as u32 { return Err(format!("the concatenation has {s} bits; at most {MAX_W}")); }
            s as u8
        }
        Ex::Sel(a, h, l) => {
            let w = width(a, width_of)?;
            if *h >= w { return Err(format!("bit {h} is outside a value of {w} bit{}", if w == 1 { "" } else { "s" })); }
            h - l + 1
        }
    })
}

/// The value of `e` at one sample (`val` gives a name's sample; every name was checked by `width`).
pub fn eval(e: &Ex, val: &dyn Fn(&str) -> V4, width_of: &dyn Fn(&str) -> Option<u8>) -> V4 {
    let w = width(e, width_of).unwrap_or(1);
    let m = mask_of(w);
    let known = |a: V4| a.is_known();
    match e {
        Ex::Name(n) => val(n),
        Ex::Num(v, _) => *v,
        Ex::Un(op, a) => {
            let wa = width(a, width_of).unwrap_or(1);
            let x = eval(a, val, width_of);
            match op {
                '~' => x.invert(wa),
                '!' => if known(x) { V4::known((x.v == 0) as u64, 1) } else { V4::all_x(1) },
                _ => if known(x) { V4::known(x.v.wrapping_neg(), wa) } else { V4::all_x(wa) },
            }
        }
        Ex::Bin(op, a, b) => {
            let (x, y) = (eval(a, val, width_of), eval(b, val, width_of));
            // per bit: known 0 and known 1 of each side
            let z0 = |p: V4| !p.v & !p.x & !p.z; let o1 = |p: V4| p.v & !p.x & !p.z;
            match *op {
                "&" => { let (r1, r0) = (o1(x) & o1(y), z0(x) | z0(y)); V4 { v: r1 & m, x: m & !(r1 | r0), z: 0 } }
                "|" => { let (r1, r0) = (o1(x) | o1(y), z0(x) & z0(y)); V4 { v: r1 & m, x: m & !(r1 | r0), z: 0 } }
                "^" => { let unk = (x.x | x.z | y.x | y.z) & m; V4 { v: (x.v ^ y.v) & m & !unk, x: unk, z: 0 } }
                _ if !(known(x) && known(y)) => V4::all_x(w),
                "+" => V4::known(x.v.wrapping_add(y.v), w),
                "-" => V4::known(x.v.wrapping_sub(y.v), w),
                "<<" => V4::known(if y.v >= 64 { 0 } else { x.v << y.v }, w),
                ">>" => V4::known(if y.v >= 64 { 0 } else { x.v >> y.v }, w),
                "==" => V4::known((x.v == y.v) as u64, 1),
                "!=" => V4::known((x.v != y.v) as u64, 1),
                "<" => V4::known((x.v < y.v) as u64, 1),
                "<=" => V4::known((x.v <= y.v) as u64, 1),
                ">" => V4::known((x.v > y.v) as u64, 1),
                ">=" => V4::known((x.v >= y.v) as u64, 1),
                "&&" => V4::known((x.v != 0 && y.v != 0) as u64, 1),
                _ => V4::known((x.v != 0 || y.v != 0) as u64, 1),
            }
        }
        Ex::Cat(v) => {
            let mut r = V4::ZERO;
            for p in v {
                let wp = width(p, width_of).unwrap_or(1) as u32;
                let x = eval(p, val, width_of);
                r = V4 { v: (r.v << wp) | x.v, x: (r.x << wp) | x.x, z: (r.z << wp) | x.z };
            }
            r
        }
        Ex::Sel(a, _, l) => { let x = eval(a, val, width_of); V4 { v: (x.v >> l) & m, x: (x.x >> l) & m, z: (x.z >> l) & m } }
    }
}

/// A name for a new derived row: `stem1`, `stem2`, ... that `taken` does not have.
pub fn free_name(stem: &str, taken: &dyn Fn(&str) -> bool) -> String { (1..).map(|i| format!("{stem}{i}")).find(|n| !taken(n)).unwrap_or_default() }

#[cfg(test)]
mod tests {
    use super::*;
    fn w(n: &str) -> Option<u8> { match n { "a" | "b" => Some(1), "bus" => Some(8), "dut.u.s" => Some(2), _ => None } }
    fn run(text: &str, a: V4, b: V4, bus: V4) -> (u8, V4) {
        let e = parse(text).unwrap();
        let val = |n: &str| match n { "a" => a, "b" => b, "dut.u.s" => V4::known(2, 2), _ => bus };
        (width(&e, &w).unwrap(), eval(&e, &val, &w))
    }
    const K0: V4 = V4 { v: 0, x: 0, z: 0 };
    const K1: V4 = V4 { v: 1, x: 0, z: 0 };
    const X: V4 = V4 { v: 0, x: 1, z: 0 };

    #[test]
    fn concatenation_is_a_virtual_bus_first_operand_highest() {
        assert_eq!(run("{a, b, bus[1:0]}", K1, K0, V4::known(0b10, 8)), (4, V4::known(0b1010, 4)));
        // an unknown bit keeps its place
        assert_eq!(run("{a, b}", X, K1, K0), (2, V4 { v: 0b01, x: 0b10, z: 0 }));
        assert_eq!(run("{dut.u.s, a}", K1, K0, K0), (3, V4::known(0b101, 3)), "a dotted name inside the design");
    }

    #[test]
    fn operators_widths_and_unknown_bits() {
        let bus = V4::known(0x5A, 8);
        assert_eq!(run("bus == 8'h5a", K0, K0, bus), (1, K1));
        assert_eq!(run("bus != 90", K0, K0, bus).1, K0, "90 is 0x5A");
        assert_eq!(run("bus[7:4]", K0, K0, bus), (4, V4::known(5, 4)));
        assert_eq!(run("bus[0]", K0, K0, bus), (1, K0));
        assert_eq!(run("bus + 1", K0, K0, bus), (8, V4::known(0x5B, 8)));
        assert_eq!(run("bus - 8'd91", K0, K0, bus), (8, V4::known(0xFF, 8)), "wraps at the width");
        assert_eq!(run("bus >> 4", K0, K0, bus).1, V4::known(5, 8));
        assert_eq!(run("~bus", K0, K0, bus).1, V4::known(0xA5, 8));
        assert_eq!(run("a & ~b | !a", K1, K0, bus), (1, K1));
        assert_eq!(run("bus > 3 && a", K1, K0, bus).1, K1);
        assert_eq!(run("-a", K1, K0, bus).1, K1, "one bit: -1 is 1");
        // 0 & x is 0, 1 | x is 1, 1 & x is x; comparisons with x give x
        assert_eq!(run("a & b", K0, X, bus).1, K0);
        assert_eq!(run("a | b", K1, X, bus).1, K1);
        assert_eq!(run("a & b", K1, X, bus).1, X);
        assert_eq!(run("a ^ b", K1, X, bus).1, X);
        assert_eq!(run("a == b", K1, X, bus).1, X);
        assert_eq!(run("bus + a", X, K0, bus).1, V4::all_x(8));
        // precedence: & before |, + before ==, == before &&
        assert_eq!(run("a | b & 0", K1, K1, bus).1, K1);
        assert_eq!(run("bus == 89 + 1", K0, K0, bus).1, K1);
    }

    #[test]
    fn errors_name_the_problem() {
        for (t, want) in [("", "empty"), ("a +", "a name or a number expected"), ("(a", "`)` expected"), ("{a b}", "`}` or `,` expected"),
                          ("a b", "an operator expected"), ("bus[2:5]", "[high:low]"), ("4'q1", "a base")] {
            let r = parse(t);
            assert!(r.as_ref().err().map_or(false, |e| e.contains(want)), "{t}: {r:?}");
        }
        let e = parse("nope & a").unwrap();
        assert!(width(&e, &w).unwrap_err().contains("`nope` is not a signal"));
        assert!(width(&parse("bus[8]").unwrap(), &w).unwrap_err().contains("bit 8 is outside a value of 8 bits"));
        assert!(width(&parse("{bus, bus, bus, bus, bus, bus, bus, bus}").unwrap(), &w).unwrap_err().contains("64 bits; at most 63"));
        assert_eq!(names(&parse("{a, bus[3:0], a} == dut.u.s").unwrap()), ["a", "bus", "dut.u.s"]);
        assert_eq!(free_name("vbus", &|n| n == "vbus1"), "vbus2");
    }
}

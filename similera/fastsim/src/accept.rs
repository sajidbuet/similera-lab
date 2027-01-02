//! The design check of the live runs with Celox: it reads the file Icarus compiles anyway (vvp code, the elaborated design) and answers whether
//! the engine may run the design. Everything it does not know is a reason to refuse. Port of `web/js/fast/accept.js` (rules: reports 81 and 82);
//! both give the same answers, reasons and names in the same order.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

/// JavaScript's regular expressions for the `regex` crate: `\s`, `\S`, `\w`, `\d`, `\b` and `.` mean here what they mean in JavaScript.
pub(crate) mod js {
    use regex::Regex;
    const SPACE: &str = r"\t-\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
    /// The start of a line (`^` with the flag m); it takes the line end before it, so use a group for the text itself.
    pub const LINE: &str = r"(?:\A|[\n\r\u{2028}\u{2029}])";

    /// Rewrites the classes of a pattern; `space` is the inside of the class for `\s`, `dot` stands for `.`.
    pub fn pattern(p: &str, space: &str, dot: &str) -> String {
        let (mut o, mut it, mut class) = (String::with_capacity(p.len() * 2), p.chars(), false);
        while let Some(c) = it.next() {
            let set = match c {
                '\\' => match it.next() {
                    Some('s') => space, Some('w') => "0-9A-Za-z_", Some('d') => "0-9",
                    Some('S') => { o += &format!("[^{space}]"); continue; }
                    Some('b') => { o += r"(?-u:\b)"; continue; }
                    Some(e) => { o.push('\\'); o.push(e); continue; }
                    None => "",
                },
                '.' if !class => { o += dot; continue; }
                _ => { if c == '[' { class = true; } else if c == ']' { class = false; } o.push(c); continue; }
            };
            if class { o += set; } else { o.push('['); o += set; o.push(']'); }
        }
        o
    }
    pub fn text(p: &str) -> String { pattern(p, SPACE, r"[^\n\r\u{2028}\u{2029}]") }
    pub fn regex(p: &str) -> Regex { Regex::new(&text(p)).expect("a pattern of the program") }
    pub fn is_space(c: char) -> bool {
        matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
    }
    pub fn trim(s: &str) -> &str { s.trim_matches(is_space) }
    /// `Number(text)` for the plain numbers of a vvp file; None is `undefined`.
    pub fn num(s: Option<&str>) -> f64 {
        match s.map(trim) { None => f64::NAN, Some("") => 0.0, Some(t) if t.bytes().all(|c| matches!(c, b'0'..=b'9' | b'.' | b'-' | b'+')) => t.parse().unwrap_or(f64::NAN), _ => f64::NAN }
    }
    /// The lines of a text (`split(/\r?\n/)`).
    pub fn lines(text: &str) -> impl Iterator<Item = &str> {
        let mut rest = Some(text);
        std::iter::from_fn(move || {
            let t = rest?;
            match t.find('\n') {
                Some(i) => { rest = Some(&t[i + 1..]); Some(t[..i].strip_suffix('\r').unwrap_or(&t[..i])) }
                None => { rest = None; Some(t) }
            }
        })
    }
}
/// A regular expression (in JavaScript's meaning) that is built once.
macro_rules! re {
    ($p:expr) => {{ static R: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| $crate::accept::js::regex($p)); &*R }};
}
pub(crate) use re;

/// The answer. `reasons`: why the design is refused; `x_run`: how an unknown value can appear while the design runs (then it is refused too, by
/// the caller); `x_init`: why values are unknown at the start; `shared`: (module, variable) of loop counters that several blocks use (for
/// `prep::prepare`); `computed`: names of the clocks that pass through logic; `state`: the registers that carry a value from one clock to the
/// next; `clk_read`: logic other than the clocked blocks reads the main clock; `clocks`: the clocks, `in:` before the input ports.
#[derive(Clone, Debug, PartialEq)]
pub struct Accept {
    pub ok: bool, pub reasons: Vec<String>, pub shared: Vec<(String, String)>, pub computed: Vec<String>, pub x_init: Vec<String>, pub x_run: Vec<String>,
    pub state: Vec<String>, pub clk_read: bool, pub clocks: Vec<String>,
}
impl Accept {
    fn refuse(why: &str) -> Accept {
        Accept { ok: false, reasons: vec![why.to_string()], shared: vec![], computed: vec![], x_init: vec![], x_run: vec![], state: vec![], clk_read: true, clocks: vec![] }
    }
}

/// The longest delay of `<= #n`, in ns; half of the board's clock period is 5.
pub const MAX_DELAY: f64 = 4.0;
/// How deep wires and calls may be nested before the check gives up; the check runs in a thread with room for it.
const MAX_DEPTH: usize = 20_000;
/// The most values on vvp's stack; more means a loop that never takes its values off, which Icarus does not write.
const MAX_STACK: usize = 2000;
const STACK: usize = 256 << 20;

/// Icarus leaves its results unknown, while a synthesised design has them: the runs would differ.
const NEVER: &str = "an always @* block that reads no signal of another block: in Verilog it never runs";

/// May the design `dut` with the board clock `clk` run in the engine? `vvp`: the text of Icarus' compiled file.
pub fn accept(vvp: &str, dut: &str, clk: &str) -> Accept {
    let work = || { let text = one_form(vvp); Design::parse(&text).and_then(|d| Check::run(&d, dut, clk)).unwrap_or_else(|e| Accept::refuse(e.0)) };
    std::thread::scope(|s| match std::thread::Builder::new().name("design check".into()).stack_size(STACK).spawn_scoped(s, work) {
        Ok(h) => h.join().unwrap_or_else(|_| Accept::refuse("the design check stopped with an internal error")),
        Err(_) => Accept::refuse("the design check could not start"),
    })
}

/// The compiled file has a form the check cannot read (the JavaScript stops with an exception there).
struct Odd(&'static str);
type Res<T> = Result<T, Odd>;
const UNREADABLE: Odd = Odd("the compiled file has a form the check cannot read");
const LOPSIDED: Odd = Odd("the compiled file leaves values on the stack in a loop");
const TOO_DEEP: Odd = Odd("the design is nested too deeply for the check");

// ---- small tools ----------------------------------------------------------------------------------------------------------------------------

/// Names of variables, wires and ports as numbers.
type Key = u32;
/// The place of a function's result in `flow`, beside the variables.
const RET: Key = 0;
#[derive(Default)]
struct Names { ids: HashMap<String, Key>, text: Vec<String> }
impl Names {
    fn key(&mut self, s: &str) -> Key {
        if let Some(&k) = self.ids.get(s) { return k; }
        let k = self.text.len() as Key; self.ids.insert(s.to_string(), k); self.text.push(s.to_string()); k
    }
}

#[derive(Default, Clone)]
struct KeyHash(u64);
impl Hasher for KeyHash {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, b: &[u8]) { for &c in b { self.write_u32(c as u32); } }
    fn write_u32(&mut self, n: u32) { self.0 = (self.0.rotate_left(5) ^ n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15); }
}
/// A map that keeps the order in which its keys came, as JavaScript's Map does: the first reason named depends on it.
#[derive(Clone)]
struct Map<V> { list: Vec<(Key, V)>, at: HashMap<Key, u32, BuildHasherDefault<KeyHash>> }
impl<V> Default for Map<V> { fn default() -> Self { Map { list: vec![], at: HashMap::default() } } }
impl<V> Map<V> {
    fn set(&mut self, k: Key, v: V) {
        match self.at.get(&k) { Some(&i) => self.list[i as usize].1 = v, None => { self.at.insert(k, self.list.len() as u32); self.list.push((k, v)); } }
    }
    fn get(&self, k: Key) -> Option<&V> { self.at.get(&k).map(|&i| &self.list[i as usize].1) }
    fn has(&self, k: Key) -> bool { self.at.contains_key(&k) }
    fn len(&self) -> usize { self.list.len() }
    fn is_empty(&self) -> bool { self.list.is_empty() }
    fn iter(&self) -> impl Iterator<Item = (Key, &V)> { self.list.iter().map(|(k, v)| (*k, v)) }
    fn keys(&self) -> impl Iterator<Item = Key> + '_ { self.list.iter().map(|q| q.0) }
}
impl<V: Clone> Map<V> { fn add_all(&mut self, o: &Map<V>) { for (k, v) in o.iter() { self.set(k, v.clone()); } } }
type Set = Map<()>;
impl Set { fn add(&mut self, k: Key) { if !self.has(k) { self.set(k, ()); } } }
/// Adds a text that is not there yet.
fn note(list: &mut Vec<String>, s: impl Into<String>) { let s = s.into(); if !list.contains(&s) { list.push(s); } }

/// A handful of values by number: index registers, flags, the variables followed along one path.
#[derive(Clone)]
struct Few<T>(Vec<(u32, T)>);
impl<T> Default for Few<T> { fn default() -> Self { Few(vec![]) } }
impl<T> Few<T> {
    fn get(&self, k: u32) -> Option<&T> { self.0.iter().find(|q| q.0 == k).map(|q| &q.1) }
    fn set(&mut self, k: u32, v: T) { match self.0.iter_mut().find(|q| q.0 == k) { Some(q) => q.1 = v, None => self.0.push((k, v)) } }
    fn put(&mut self, k: u32, v: Option<T>) { match v { Some(v) => self.set(k, v), None => self.0.retain(|q| q.0 != k) } }
    fn clear(&mut self) { self.0.clear(); }
}

/// A set of bits; `neg`: every bit above the stored ones is set as well (a variable too large to follow has all bits, without an end).
#[derive(Clone, PartialEq, Default)]
struct Mask { neg: bool, lo: u64, hi: Vec<u64> }
impl Mask {
    fn all() -> Mask { Mask { neg: true, lo: !0, hi: vec![] } }
    fn range(from: usize, to: usize) -> Mask {
        let word = |i: usize| { let (a, b) = (from.max(i * 64), to.min(i * 64 + 64)); if a >= b { 0 } else { (!0u64 >> (64 - (b - a))) << (a - i * 64) } };
        let mut m = Mask { neg: false, lo: word(0), hi: if from < to { (1..to.div_ceil(64)).map(word).collect() } else { vec![] } }; m.trim(); m
    }
    fn fill(&self) -> u64 { if self.neg { !0 } else { 0 } }
    fn trim(&mut self) { let f = self.fill(); while self.hi.last() == Some(&f) { self.hi.pop(); } }
    fn with(&self, o: &Mask, f: impl Fn(u64, u64) -> u64) -> Mask {
        let hi = (0..self.hi.len().max(o.hi.len())).map(|i| f(*self.hi.get(i).unwrap_or(&self.fill()), *o.hi.get(i).unwrap_or(&o.fill()))).collect();
        let mut m = Mask { neg: f(self.fill(), o.fill()) != 0, lo: f(self.lo, o.lo), hi }; m.trim(); m
    }
    fn and(&self, o: &Mask) -> Mask { self.with(o, |a, b| a & b) }
    fn or(&self, o: &Mask) -> Mask { self.with(o, |a, b| a | b) }
    fn minus(&self, o: &Mask) -> Mask { self.with(o, |a, b| a & !b) }
    fn is_empty(&self) -> bool { !self.neg && self.lo == 0 && self.hi.is_empty() }
}

fn starts(s: &str, any: &[&str]) -> bool { any.iter().any(|p| s.starts_with(p)) }
/// Text without the number after the last `mark` (`v00_3` -> `v00`), when it ends with one.
fn untail(s: &str, mark: char) -> &str {
    let t = s.trim_end_matches(|c: char| c.is_ascii_digit());
    if t.len() < s.len() { t.strip_suffix(mark).unwrap_or(s) } else { s }
}
fn tail_digits(s: &str) -> &str { &s[s.trim_end_matches(|c: char| c.is_ascii_digit()).len()..] }
/// 2 to the power of `n`, exact.
fn pow2(n: f64) -> f64 { if n >= 1024.0 { f64::INFINITY } else if n < -1080.0 { 0.0 } else if n.is_nan() { n } else { 2f64.powi(n as i32) } }
/// Math.min, which gives NaN when one side is NaN.
fn min(a: f64, b: f64) -> f64 { if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) } }
/// The binary digits as a number, rounded as `Number(BigInt(..))` rounds.
pub(crate) fn binary(s: &str) -> f64 {
    let s = s.trim_start_matches('0'); let n = s.len();
    let v = s.bytes().take(64).fold(0u64, |v, c| v << 1 | (c == b'1') as u64);
    if n <= 64 { v as f64 } else { (v | s.bytes().skip(64).any(|c| c == b'1') as u64) as f64 * pow2((n - 64) as f64) }
}
/// `v` as an unsigned number of `w` bits; `v` is a whole number.
fn wrap(v: f64, w: f64) -> f64 {
    if !(w > 0.0) { return 0.0; }
    let top = pow2(w); let r = if top.is_infinite() { v.abs() } else { v.abs() % top };
    if v >= 0.0 || r == 0.0 { r } else { top - r }
}
/// `v` (not negative) as a signed number of `w` bits.
fn signed(v: f64, w: f64) -> f64 { let r = wrap(v, w); if r >= pow2(w - 1.0) { r - pow2(w) } else { r } }

// ---- the compiled file ----------------------------------------------------------------------------------------------------------------------

type SymId = usize;
#[derive(Clone, Copy)]
struct Ref<'a> { text: &'a str, sym: Option<SymId> }
struct Scope<'a> { kind: &'a str, name: &'a str, typ: &'a str, up: Option<&'a str>, parent: Option<usize>, ports: Vec<(&'a str, &'a str)> }
#[derive(Clone, Copy, Default)]
struct Size { w: f64, n: f64 }
/// A wire, variable, event or logic part. `key`: one name for all words of a variable; `array`: the memory a port reads; `words`: the wires
/// that make up an array of wires.
struct Sym<'a> { id: &'a str, op: &'a str, arg: &'a str, name: &'a str, scope: Option<usize>, refs: Vec<Ref<'a>>, key: Key, id_key: Key, size: Size, array: Option<SymId>, words: Vec<SymId> }
impl Sym<'_> {
    fn is_net(&self) -> bool { self.op.starts_with(".net") }
    fn is_var(&self) -> bool { self.op.starts_with(".var") || self.op.starts_with(".array") && !self.op.starts_with(".array/port") && self.refs.is_empty() }
    fn shown(&self) -> &str { if self.name.is_empty() { self.id } else { self.name } }
    /// All bits, or without an end when the size is not known or too large to follow.
    fn whole(&self) -> Mask { let n = self.size.w * self.size.n; if n > 0.0 && n <= 65536.0 { Mask::range(0, n as usize) } else { Mask::all() } }
}
/// One instruction; `a`: its arguments, `to`: where a jump goes.
struct Instr<'a> { op: &'a str, arg: &'a str, a: Vec<&'a str>, refs: Vec<Ref<'a>>, to: Option<usize> }
impl<'a> Instr<'a> {
    fn new(op: &'a str, arg: &'a str) -> Self { Instr { op, arg, a: arg.split(',').map(js::trim).collect(), refs: refs(arg), to: None } }
    fn a(&self, i: usize) -> Option<&'a str> { self.a.get(i).copied() }
    fn num(&self, i: usize) -> f64 { js::num(self.a(i)) }
    fn is(&self, i: usize, s: &str) -> bool { self.a(i) == Some(s) }
    /// Index registers and flags are numbers; anything else is one register that nothing sets.
    fn reg(&self, i: usize) -> u32 { self.a(i).and_then(|s| s.parse().ok()).unwrap_or(u32::MAX) }
    fn syms(&self) -> impl Iterator<Item = SymId> + '_ { self.refs.iter().filter_map(|r| r.sym) }
    fn first(&self) -> Res<Option<SymId>> { self.refs.first().map(|r| r.sym).ok_or(UNREADABLE) }
}
struct Body<'a> { id: &'a str, scope_id: Option<&'a str>, scope: Option<usize>, code: Vec<Instr<'a>>, labels: HashMap<&'a str, usize> }
struct Design<'a> {
    scopes: Vec<Scope<'a>>, syms: Vec<Sym<'a>>, by_id: HashMap<&'a str, SymId>, threads: Vec<&'a str>, bodies: Vec<Body<'a>>, body_of: HashMap<&'a str, usize>,
    prec: f64, names: RefCell<Names>, forks: bool,
}

/// The names of wires, variables and events in a text.
fn refs(s: &str) -> Vec<Ref<'_>> { re!(r"\b[vLE]_?[0-9a-f]{6,}(?:_\d+)*(?:\/\d+)?").find_iter(s).map(|m| Ref { text: m.as_str(), sym: None }).collect() }

/// The desktop build of Icarus writes `v0000012ab34cd_0`, the WebAssembly build `v0x8e8fb0_0`: the second form as the first.
fn one_form(vvp: &str) -> String {
    let (b, mut o, mut done, mut from) = (vvp.as_bytes(), String::with_capacity(vvp.len() + vvp.len() / 4), 0, 0);
    while let Some(i) = vvp[from..].find("0x").map(|i| i + from) {
        from = i + 2;
        let at = if i > 0 && b[i - 1] == b'_' { i - 1 } else { i };
        if at <= done { continue; }
        let k = at - 1;
        if !matches!(b[k], b'v' | b'L' | b'E' | b'S' | b'o') || k > 0 && (b[k - 1].is_ascii_alphanumeric() || matches!(b[k - 1], b'_' | b'"')) { continue; }
        let hex = b[from..].iter().take_while(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')).count();
        if hex == 0 { continue; }
        o += &vvp[done..i]; for _ in hex..16 { o.push('0'); }
        o += &vvp[from..from + hex]; from += hex; done = from;
    }
    o += &vvp[done..]; o
}


impl<'a> Design<'a> {
    fn parse(vvp: &'a str) -> Res<Design<'a>> {
        let prec = re!(&format!(r"{}:vpi_time_precision ([+-]) (\d+)", js::LINE)).captures(vvp).map_or(0.0, |m| js::num(Some(&format!("{}{}", &m[1], &m[2]))));
        let mut names = Names::default(); names.key(" result");   // RET
        let mut d = Design { scopes: vec![], syms: vec![], by_id: HashMap::new(), threads: vec![], bodies: vec![], body_of: HashMap::new(), prec, names: RefCell::new(names), forks: false };
        let (mut scope_of, mut words): (HashMap<&str, usize>, HashMap<&str, Vec<&str>>) = Default::default();
        let mut waits: Vec<(&str, Option<&str>)> = vec![];
        // the scope of the symbols, the scope of the code; the body being read, how many blocks with their own variables are open in it, and whether
        // the jump that follows such a block's start is still to come
        let (mut scope, mut code_scope): (Option<usize>, Option<&str>) = (None, None);
        let (mut cur, mut open, mut want_jump): (Option<usize>, u32, bool) = (None, 0, false);
        for l in js::lines(vvp) {
            let inner = l.trim_start_matches(js::is_space);
            let first = if inner.len() < l.len() { b' ' } else { l.bytes().next().unwrap_or(0) };
            match first {
                b'S' => if let Some(m) = re!(r#"^(S_\w+) \.scope (\S+), "([^"]*)" "([^"]*)"[^;]*?(?:, (S_\w+))?;"#).captures(l) {
                    let g = |i| m.get(i).map_or("", |q| q.as_str()); let id = g(1);
                    let new = Scope { kind: g(2), name: g(3), typ: g(4), up: m.get(5).map(|q| q.as_str()), parent: None, ports: vec![] };
                    let at = *scope_of.entry(id).or_insert(d.scopes.len()); if at < d.scopes.len() { d.scopes[at] = new; } else { d.scopes.push(new); }
                    scope = Some(at); continue;
                },
                b' ' if inner.starts_with('.') => {
                    if let Some(m) = re!(r#"^\.port_info \d+ \/(\w+) (\d+) "([^"]*)""#).captures(inner) {
                        d.scopes[scope.ok_or(UNREADABLE)?].ports.push((m.get(1).unwrap().as_str(), m.get(3).unwrap().as_str())); continue;
                    }
                    if let Some(m) = re!(r"^\.scope (S_\w+);").captures(inner) { code_scope = m.get(1).map(|q| q.as_str()); continue; }
                    if let Some(m) = re!(r"^\.thread (T_\d+)(?:, \$(\w+))?;").captures(inner) { d.threads.push(m.get(1).unwrap().as_str()); cur = None; continue; }
                }
                b'T' => {
                    if let Some(m) = re!(r"^(T_\d+|TD_\S+) ;").captures(l) {
                        let id = m.get(1).unwrap().as_str(); let at = *d.body_of.entry(id).or_insert(d.bodies.len());
                        let new = Body { id, scope_id: code_scope, scope: None, code: vec![], labels: HashMap::new() };
                        if at < d.bodies.len() { d.bodies[at] = new; } else { d.bodies.push(new); }
                        cur = Some(at); open = 0; want_jump = false; continue;
                    }
                    if let Some(m) = re!(r"^(T_\d+\.\d+)\s*;").captures(l) {
                        if let Some(c) = cur { let b = &mut d.bodies[c]; b.labels.insert(m.get(1).unwrap().as_str(), b.code.len()); }
                        continue;
                    }
                }
                b'E' => if let Some(m) = re!(r"^(Ewait_\d+) (\.event\/or) (.*?);").captures(l) {
                    let g = |i| m.get(i).unwrap().as_str(); d.add_sym(g(1), g(2), g(3), "", None); waits.push((g(1), code_scope)); continue;
                },
                _ => {}
            }
            // a block with its own variables: a thread started and joined at once; its code is read in line
            if let Some(c) = cur {
                let code = first == b' ' && inner.starts_with('%');
                if code && re!(r"^%fork t_\d+, ").is_match(inner) { open += 1; want_jump = true; continue; }
                if want_jump { want_jump = false; if code && re!(r"^%jmp t_\d+;").is_match(inner) { continue; } d.forks = true; }
                if open > 0 && code && inner.starts_with("%end;") { open -= 1; continue; }
                if code { if let Some((op, arg)) = instruction(inner) { d.bodies[c].code.push(Instr::new(op, arg)); continue; } }
            }
            if !matches!(first, b'v' | b'L' | b'E') { continue; }
            if let Some(m) = re!(r"^([vLE]_?\w+(?:\/\d+)?) (\.\S+)\s+(.*?);").captures(l) {
                let g = |i| m.get(i).unwrap().as_str(); let (id, op, mut arg) = (g(1), g(2), g(3));
                let name = re!(r#""([^"]*)""#).captures(arg).map_or("", |q| q.get(1).unwrap().as_str());
                // a word of an array of wires
                if op.starts_with(".net") { if let Some(q) = re!(r"^(v\w+) (\d+), ").captures(arg) { words.entry(q.get(1).unwrap().as_str()).or_default().push(id); arg = &arg[q[0].len()..]; } }
                d.add_sym(id, op, arg, name, scope);
            }
        }
        for (id, s) in waits { if let Some(&i) = d.by_id.get(id) { d.syms[i].scope = s.and_then(|s| scope_of.get(s).copied()); } }
        d.resolve(&scope_of, &words); Ok(d)
    }

    fn add_sym(&mut self, id: &'a str, op: &'a str, arg: &'a str, name: &'a str, scope: Option<usize>) {
        // without the texts in quotes; a quote that is not closed starts none
        let parts: Vec<&str> = arg.split('"').collect(); let last = parts.len() - 1;
        let refs = parts.iter().enumerate().filter(|(i, _)| i % 2 == 0 || *i == last).flat_map(|(_, t)| refs(t)).collect();
        let new = Sym { id, op, arg, name, scope, refs, key: 0, id_key: 0, size: Size::default(), array: None, words: vec![] };
        let at = *self.by_id.entry(id).or_insert(self.syms.len()); if at < self.syms.len() { self.syms[at] = new; } else { self.syms.push(new); }
    }

    /// Names become places: scopes, symbols, jump targets.
    fn resolve(&mut self, scope_of: &HashMap<&str, usize>, words: &HashMap<&str, Vec<&str>>) {
        for i in 0..self.scopes.len() { self.scopes[i].parent = self.scopes[i].up.and_then(|u| scope_of.get(u).copied()); }
        let mut syms = std::mem::take(&mut self.syms); let n = Names::default(); let mut names = std::mem::replace(&mut *self.names.borrow_mut(), n);
        let ops: Vec<&str> = syms.iter().map(|s| s.op).collect(); let ids: Vec<&str> = syms.iter().map(|s| s.id).collect();
        for s in &mut syms {
            for r in &mut s.refs { r.sym = self.find(r.text); }
            if s.op.starts_with(".array/port") { s.array = self.find(untail(js::trim(s.arg.split(',').next().unwrap_or("")), '_')); }
            s.key = names.key(match s.array { Some(a) if ops[a] == ".array" => ids[a], _ if s.op.starts_with(".var") || s.op == ".array" => untail(s.id, '_'), _ => s.id });
            s.id_key = names.key(s.id);
            if let Some(w) = words.get(s.id) { s.words = w.iter().filter_map(|q| self.by_id.get(q).copied()).collect(); }
            // the declared size: `7 0` for a variable, `0 15, 7 0` for a memory
            let arg = re!(r#""[^"]*",?"#).replace(s.arg, "");
            let mut dims = re!(r"(-?\d+) (-?\d+)").captures_iter(&arg).map(|m| (js::num(Some(&m[1])) - js::num(Some(&m[2]))).abs() + 1.0);
            s.size = if s.op.starts_with(".array") { let v: Vec<f64> = dims.collect(); v.split_last().map_or(Size { w: 0.0, n: 1.0 }, |(w, n)| Size { w: *w, n: n.iter().product() }) } else { Size { w: dims.next().unwrap_or(0.0), n: 1.0 } };
        }
        let mut bodies = std::mem::take(&mut self.bodies);
        for b in &mut bodies {
            b.scope = b.scope_id.and_then(|s| scope_of.get(s).copied());
            for c in &mut b.code {
                for r in &mut c.refs { r.sym = self.find(r.text); }
                if c.op.starts_with("%jmp") { c.to = re!(r"T_\d+\.\d+").find(c.arg).and_then(|m| b.labels.get(m.as_str()).copied()); }
            }
        }
        self.syms = syms; self.bodies = bodies; *self.names.borrow_mut() = names;
    }

    /// The symbol of a name; the parts of a signal (`v00_0/1`) and the words of an array (`v00_3`) lead to the whole one.
    fn find(&self, r: &str) -> Option<SymId> {
        let get = |k: &str| self.by_id.get(k).copied();
        get(r).or_else(|| get(untail(r, '/'))).or_else(|| { let b = untail(r, '_'); if b.len() == r.len() { None } else { get(&format!("{b}_0")).or_else(|| get(b)) } })
    }
    fn key(&self, s: &str) -> Key { self.names.borrow_mut().key(s) }
    fn text(&self, k: Key) -> String { self.names.borrow().text[k as usize].clone() }
    /// The symbol a key stands for.
    fn sym_of(&self, k: Key) -> Option<SymId> { let t = self.text(k); self.find(&t).or_else(|| self.find(&(t + "_0"))) }
    fn in_function(&self, scope: Option<usize>) -> bool { scope.is_some_and(|s| starts_any(self.scopes[s].kind, &["function", "task"])) }
    fn inside(&self, scope: Option<usize>, root: usize) -> bool {
        let mut s = scope; for _ in 0..=self.scopes.len() { match s { Some(q) if q == root => return true, Some(q) => s = self.scopes[q].parent, None => return false } } false
    }
}
fn starts_any(s: &str, any: &[&str]) -> bool { any.iter().any(|p| s.contains(p)) }

/// `%op arg;` of a line that starts with `%`.
fn instruction(l: &str) -> Option<(&str, &str)> {
    let end = l.find(js::is_space).unwrap_or(l.len()); let op = &l[..end];
    if let Some(i) = op.find(';') { if i + 1 == op.len() && !l[end..].contains(';') { return Some((&op[..i], "")); } }
    else if let Some(j) = l[end..].find(';') { let arg = l[end..end + j].trim_start_matches(js::is_space); if !arg.contains(['\r', '\u{2028}', '\u{2029}']) { return Some((op, arg)); } }
    re!(r"^(%\S+)\s*(.*?);").captures(l).map(|m| (m.get(1).unwrap().as_str(), m.get(2).unwrap().as_str()))
}

// ---- one path after the other through a piece of code -----------------------------------------------------------------------------------------

/// A value on the stack of vvp: the value when it is known, its width (0: not known), and the largest value it can have.
#[derive(Clone, Copy)]
struct Val { v: Option<f64>, w: f64, m: f64 }
const UNKNOWN: Val = Val { v: None, w: 0.0, m: f64::INFINITY };
/// The largest value of `w` bits.
fn top(w: f64) -> f64 { if w == 0.0 || w.is_nan() { f64::INFINITY } else { pow2(w) - 1.0 } }

/// The largest value with as many bits as `m`.
fn all_ones(m: f64) -> f64 { let n = m + 1.0; if n > 0.0 { (n as u64).next_power_of_two() as f64 - 1.0 } else if n == 0.0 { -1.0 } else { f64::NAN } }

/// One path: the place, the bits assigned so far, the loop counters, the value stack, index registers (value and largest value) and flags.
#[derive(Clone, Default)]
struct Path { p: usize, set: Few<Mask>, env: Few<f64>, st: Vec<Val>, ix: Few<f64>, im: Few<f64>, fl: Few<bool> }
impl Path {
    fn pop(&mut self) -> Val { self.st.pop().unwrap_or(UNKNOWN) }
    fn put(&mut self, v: Option<f64>, w: f64, m: f64) {
        self.st.push(match v {
            Some(v) if !v.is_nan() => { let q = wrap(v, w); Val { v: Some(q), w, m: q } }
            _ => Val { v: None, w, m: if m <= top(w) { m } else { top(w) } },
        });
    }
    fn unknown(&mut self, w: f64) { self.put(None, w, f64::INFINITY); }
    fn forget(&mut self) { self.ix.clear(); self.im.clear(); self.fl.clear(); }
    fn assign(&mut self, k: Key, m: &Mask) { let n = self.set.get(k).map_or_else(|| m.clone(), |o| o.or(m)); self.set.set(k, n); }
}
/// What `flow` tells on the way: a write to a variable (its bits, or None when they are not constant; what is written), or a way to an unknown value.
enum Seen { Write(Key, Option<Mask>, Put), Risk(&'static str), /** there are too many paths: not all were followed */ Cut }
/// A value written at instruction `at`: the number when the whole variable gets a known one, the variable when it gets a copy of one, and whether it
/// is a constant with x or z.
struct Put { at: usize, v: Option<f64>, copy: Option<Key>, x: bool }
const X_CONST: &str = "an x or z constant";

impl Design<'_> {
    /// The bits a store or load touches; None when they are not constant. `width`: of the value stored.
    fn bits_of(&self, code: &[Instr], p: usize, s: SymId, ix: &Few<f64>, width: f64) -> Option<Mask> {
        let (c, s) = (&code[p], &self.syms[s]); let all = s.whole(); if all.neg { return None; }
        let (word, total) = (s.size.w, s.size.w * s.size.n);
        let cut = |from: Option<f64>, w: f64| { let o = from?; if !(o >= 0.0) { return None; } Some(Mask::range(o.min(total) as usize, (o + w).min(total) as usize)) };
        let reg = |i: usize| ix.get(c.reg(i)).copied();
        match c.op {
            "%store/vec4" => cut(if c.is(1, "0") { Some(0.0) } else { reg(1) }, c.num(2)),
            "%store/vec4a" => { let w = reg(1)?; if !c.is(2, "0") && reg(2) != Some(0.0) { None } else { cut(Some(w * word), word) } }
            "%assign/vec4" | "%assign/vec4/d" => Some(all),
            "%assign/vec4/off/d" => if width > 0.0 { cut(reg(1), width) } else { None },
            "%assign/vec4/a/d" => { let w = ix.get(3).copied()?; if c.is(1, "0") { cut(Some(w * word), word) } else { None } }
            "%load/vec4" => match code.get(p + 1) { Some(q) if matches!(q.op, "%parti/u" | "%parti/s") && !(q.num(1) < 0.0) => cut(Some(q.num(1)), q.num(0)), _ => Some(all) },
            "%load/vec4a" => reg(1).map_or(Some(all), |w| cut(Some(w * word), word)),
            _ => None,
        }
    }

    /// Follows every path of a body. For the variables in `own` (with the bits that matter): which are read before they are assigned, which are not
    /// assigned at the end. Loops with constant bounds are followed turn by turn: their counters, the value stack, index registers and flags are
    /// tracked as far as they are constant.
    fn flow(&self, body: &Body, own: &Map<Mask>, tell: &mut dyn FnMut(Seen)) -> Res<(Set, Set)> { self.flow_from(body, own, &[], tell) }
    /// The same with known values of some variables at the start.
    fn flow_from(&self, body: &Body, own: &Map<Mask>, env: &[(Key, f64)], tell: &mut dyn FnMut(Seen)) -> Res<(Set, Set)> {
        let code = &body.code[..]; let (mut early, mut miss) = (Set::default(), Set::default());
        let dead = dead_ends(code); let is_label: HashSet<usize> = body.labels.values().copied().collect();
        let mut at: HashMap<(usize, Vec<(u32, u64)>), Few<Mask>> = HashMap::new();
        // the loop counters: small variables read between a loop's head and its first jump
        let mut counters = HashSet::new();
        for (p, c) in code.iter().enumerate() {
            let Some(to) = c.to.filter(|&to| c.op == "%jmp" && to <= p) else { continue };
            for q in code[to..p].iter().take_while(|q| !q.op.starts_with("%jmp")) {
                if q.op == "%load/vec4" { if let Some(v) = q.first()? { if self.syms[v].size.w <= 32.0 { counters.insert(self.syms[v].key); } } }
            }
        }
        // the bits of `k` (of those in `m`) that are still not assigned
        let left = |set: &Few<Mask>, k: Key, own: &Mask, m: Option<&Mask>| { let w = m.map_or_else(|| own.clone(), |m| m.and(own)); !set.get(k).map_or(w.clone(), |s| w.minus(s)).is_empty() };
        let end = |set: &Few<Mask>, miss: &mut Set| for (k, m) in own.iter() { if left(set, k, m, None) { miss.add(k); } };
        let mut steps = 0; let mut work = vec![Path { env: Few(env.to_vec()), ..Default::default() }];
        while let Some(mut x) = work.pop() {
            loop {
                if steps > 200_000 { for k in own.keys() { early.add(k); miss.add(k); } tell(Seen::Cut); return Ok((early, miss)); }
                steps += 1; let p = x.p;
                if dead.contains(&p) { break; }
                if p >= code.len() { end(&x.set, &mut miss); break; }
                if is_label.contains(&p) {
                    // paths meet here: only the counters are kept, and a path that has assigned no less than an earlier one adds nothing
                    for t in &mut x.st { *t = Val { v: None, w: t.w, m: top(t.w) }; } x.forget();
                    let mut env: Vec<(u32, u64)> = x.env.0.iter().map(|(k, v)| (*k, v.to_bits())).collect(); env.sort_unstable();
                    let key = (p, env);
                    if let Some(o) = at.get_mut(&key) {
                        let mut less = false;
                        for (k, m) in &mut o.0 { let n = x.set.get(*k).map_or_else(Mask::default, |s| m.and(s)); if n != *m { less = true; *m = n; } }
                        if !less { break; } x.set = o.clone();
                    } else { at.insert(key, x.set.clone()); }
                }
                let c = &code[p]; let op = c.op;
                if op == "%wait" && p > 0 || op == "%end" { end(&x.set, &mut miss); break; }
                if op == "%jmp" { match c.to { Some(to) => { x.p = to; continue; } None => { end(&x.set, &mut miss); break; } } }
                // what is written, then what is read
                let first = c.syms().next(); let k0 = first.map(|s| self.syms[s].key); let mut skip = 0;
                if starts(op, &["%store", "%assign"]) { if let (Some(s), Some(k)) = (first, k0) {
                    let m = self.bits_of(code, p, s, &x.ix, x.st.last().map_or(0.0, |t| t.w));
                    if let (Some(m), true) = (&m, own.has(k)) { x.assign(k, m); }
                    let top = x.st.last().copied(); let w = self.syms[s].size.w; let last = if p > 0 && !is_label.contains(&p) { Some(&code[p - 1]) } else { None };
                    let whole = matches!(op, "%assign/vec4" | "%assign/vec4/d") || op == "%store/vec4" && c.is(1, "0") && c.num(2) == w;
                    let copy = match last { Some(q) if whole && q.op == "%load/vec4" => q.first()?.filter(|&q| self.syms[q].size.w == w).map(|q| self.syms[q].key), _ => None };
                    tell(Seen::Write(k, m, Put { at: p, v: top.and_then(|t| t.v).filter(|_| whole).map(|v| wrap(v, w)), copy, x: last.is_some_and(|q| q.op == "%pushi/vec4" && !q.is(1, "0")) })); skip = 1;
                } }
                if !own.is_empty() && !starts(op, &["%alloc", "%free", "%wait", "%callf", "%fork", "%join"]) { for (i, r) in c.syms().skip(skip).enumerate() {
                    let k = self.syms[r].key; let Some(o) = own.get(k) else { continue };
                    let m = if i == 0 && op.starts_with("%load") { self.bits_of(code, p, r, &x.ix, 0.0) } else { None };
                    if left(&x.set, k, o, m.as_ref()) { early.add(k); }
                } }
                if op.starts_with("%jmp/") {
                    let flag = x.fl.get(c.reg(1)).copied(); let on_false = op.contains("/0");
                    match (c.to, flag) {
                        (None, _) => end(&x.set, &mut miss),
                        (Some(to), None) => { let mut y = x.clone(); y.p = to; work.push(y); }
                        (Some(to), Some(f)) => if f != on_false { x.p = to; continue; },
                    }
                } else { self.step(code, p, &mut x, own, &counters, k0, tell)?; if x.st.len() > MAX_STACK { return Err(LOPSIDED); } }
                x.p += 1;
            }
        }
        Ok((early, miss))
    }

    /// The effect of one instruction (not a jump) on the stack, the registers and the counters.
    #[allow(clippy::too_many_arguments)]
    fn step(&self, code: &[Instr], p: usize, x: &mut Path, own: &Map<Mask>, counters: &HashSet<Key>, k0: Option<Key>, tell: &mut dyn FnMut(Seen)) -> Res<()> {
        const INF: f64 = f64::INFINITY;
        let c = &code[p]; let op = c.op; let size = |c: &Instr| -> Res<Size> { Ok(c.first()?.map_or(Size { w: 0.0, n: 1.0 }, |s| self.syms[s].size)) };
        // the signed forms keep a value only when its sign bit is 0
        let plus = |t: Val, limit: f64| limit < pow2(t.w - 1.0);
        match op {
            "%ret/vec4" => {
                let t = x.pop();
                if own.has(RET) {
                    let ones = |from: f64, w: f64| { let q = |v: f64| v.clamp(0.0, 1048576.0) as usize; Mask::range(q(from), q(from + w)) };
                    if c.is(1, "0") { x.assign(RET, &ones(0.0, c.num(2))); } else if let Some(&i) = x.ix.get(c.reg(1)) { x.assign(RET, &ones(i, t.w)); }
                }
            }
            "%pushi/vec4" => {
                let known = c.is(1, "0"); if !known && !code.get(p + 1).is_some_and(|q| matches!(q.op, "%cmp/z" | "%cmp/x")) { tell(Seen::Risk(X_CONST)); }
                x.put(if known && c.num(2) <= 32.0 { Some(c.num(0)) } else { None }, c.num(2), INF);
            }
            "%load/vec4" => { let w = size(c)?.w; x.put(k0.and_then(|k| x.env.get(k)).copied(), w, INF); }
            "%load/vec4a" => {
                let (z, r) = (size(c)?, c.reg(1));
                if !(x.ix.get(r).or(x.im.get(r)).copied().unwrap_or(INF) < z.n) { tell(Seen::Risk("a memory address that can be out of range")); }
                x.unknown(z.w);
            }
            "%addi" | "%subi" | "%muli" => {
                let (t, n, plain) = (x.pop(), c.num(0), c.is(1, "0"));
                let v = t.v.filter(|_| plain).map(|v| match op { "%addi" => v + n, "%subi" => v - n, _ => v * n });
                x.put(v, c.num(2), if !plain { INF } else { match op { "%addi" => t.m + n, "%muli" => t.m * n, _ => INF } });
            }
            "%add" | "%sub" | "%mul" => {
                let (r, l) = (x.pop(), x.pop());
                let v = l.v.zip(r.v).map(|(l, r)| match op { "%add" => l + r, "%sub" => l - r, _ => l * r });
                x.put(v, if l.w != 0.0 { l.w } else { r.w }, match op { "%add" => l.m + r.m, "%mul" => l.m * r.m, _ => INF });
            }
            "%and" | "%or" | "%xor" | "%nand" | "%nor" | "%xnor" | "%div" | "%div/s" | "%mod" | "%mod/s" => {
                let (r, l) = (x.pop(), x.pop());
                if starts(op, &["%div", "%mod"]) && !r.v.is_some_and(|v| v != 0.0) { tell(Seen::Risk("a division by a value that can be 0")); }
                let m = match (op, r.v) {
                    ("%and", _) => l.m.min(r.m), ("%div", Some(v)) if v != 0.0 => (l.m / v).floor(), ("%mod", Some(v)) => l.m.min(v - 1.0),
                    ("%or" | "%xor", _) if l.m.max(r.m) < pow2(40.0) => all_ones(l.m.max(r.m)),
                    _ => INF,
                };
                x.put(None, if l.w != 0.0 && r.w != 0.0 { l.w } else { 0.0 }, m);
            }
            "%concat/vec4" => { let (r, l) = (x.pop(), x.pop()); x.put(None, if l.w != 0.0 && r.w != 0.0 { l.w + r.w } else { 0.0 }, if r.w != 0.0 { l.m * pow2(r.w) + r.m } else { INF }); }
            "%part/s" | "%part/u" => {
                let (i, b) = (x.pop(), x.pop());
                if !(b.w != 0.0 && i.m + c.num(0) <= b.w && (op == "%part/u" || plus(i, i.m))) { tell(Seen::Risk("a bit select that can be out of range")); }
                x.unknown(c.num(0));
            }
            "%parti/s" | "%parti/u" => {
                let (b, w, from) = (x.pop(), c.num(0), c.num(1)); if !(b.w != 0.0 && from >= 0.0 && from + w <= b.w) { tell(Seen::Risk("a bit select out of range")); }
                x.put(None, w, if from == 0.0 { b.m } else { INF });
            }
            "%split/vec4" => { let t = x.pop(); x.unknown(if t.w != 0.0 { t.w - c.num(0) } else { 0.0 }); x.unknown(c.num(0)); }
            "%blend" => { let (r, l) = (x.pop(), x.pop()); x.unknown(if l.w != 0.0 { l.w } else { r.w }); }
            "%cast2" => { let t = x.pop(); x.put(None, t.w, t.m); }
            "%nor/r" | "%and/r" | "%or/r" | "%xor/r" | "%nand/r" | "%xnor/r" => { x.pop(); x.unknown(1.0); }
            "%shiftl" | "%shiftr" | "%shiftr/s" | "%inv" => { let t = x.pop(); x.put(None, t.w, if op == "%shiftr" { t.m } else { INF }); }
            "%concati/vec4" => { let t = x.pop(); x.unknown(if t.w != 0.0 { t.w + c.num(2) } else { 0.0 }); }
            "%replicate" => { let t = x.pop(); x.unknown(t.w * c.num(0)); }
            "%pad/u" | "%pad/s" => { let (t, u) = (x.pop(), op == "%pad/u"); x.put(t.v.filter(|&v| u || plus(t, v)), c.num(0), if u || plus(t, t.m) { t.m } else { INF }); }
            "%dup/vec4" => { let t = x.st.last().copied().unwrap_or(UNKNOWN); x.st.push(t); }
            "%pop/vec4" => { let n = c.num(0); let keep = x.st.len().saturating_sub(if n > 0.0 { n.ceil() as usize } else { 0 }); x.st.truncate(keep); }
            "%cmp/u" | "%cmp/s" | "%cmp/e" | "%cmp/ne" | "%cmpi/u" | "%cmpi/s" | "%cmpi/e" | "%cmpi/ne" => {
                let (l, r, w);
                if op.starts_with("%cmpi") { l = x.pop().v; r = Some(c.num(0)).filter(|_| c.is(1, "0")); w = c.num(2); }
                else { let (b, a) = (x.pop(), x.pop()); r = b.v; l = a.v; w = if a.w != 0.0 { a.w } else { b.w }; }
                x.fl.clear();
                if let (Some(l), Some(r), true) = (l, r, w > 0.0) {
                    let q = |v: f64| if op.ends_with("/s") { signed(v, w) } else { wrap(v, w) };
                    let e = (q(l) == q(r)) != op.ends_with("ne"); x.fl.set(4, e); if !op.ends_with("ne") { x.fl.set(6, e); } if op.ends_with("/u") || op.ends_with("/s") { x.fl.set(5, q(l) < q(r)); }
                }
            }
            "%flag_or" => {
                let (m, n) = (x.fl.get(c.reg(0)).copied(), x.fl.get(c.reg(1)).copied());
                x.fl.put(c.reg(0), if m == Some(true) || n == Some(true) { Some(true) } else if m.is_some() && n.is_some() { Some(false) } else { None });
            }
            "%flag_inv" => if let Some(&f) = x.fl.get(c.reg(0)) { x.fl.set(c.reg(0), !f); },
            "%flag_mov" => { let f = x.fl.get(c.reg(1)).copied(); x.fl.put(c.reg(0), f); }
            "%flag_set/vec4" => { let t = x.pop(); x.fl.put(c.reg(0), t.v.map(|v| v % 2.0 == 1.0)); }
            "%flag_set/imm" => x.fl.put(c.reg(0), None),
            "%flag_get/vec4" => x.unknown(1.0),
            "%ix/load" => { x.ix.set(c.reg(0), c.num(1)); x.im.set(c.reg(0), c.num(1)); }
            "%ix/getv" | "%ix/getv/s" => { let v = k0.and_then(|k| x.env.get(k)).copied(); let w = size(c)?.w; x.ix.put(c.reg(0), v); x.im.set(c.reg(0), v.unwrap_or(top(w))); }
            "%ix/vec4" | "%ix/vec4/s" => {
                let (t, u) = (x.pop(), op == "%ix/vec4");
                x.ix.put(c.reg(0), t.v.filter(|&v| u || plus(t, v))); x.im.set(c.reg(0), if u || plus(t, t.m) { t.m } else { INF });
            }
            "%ix/add" | "%ix/sub" | "%ix/mul" => {
                let (r, n) = (c.reg(0), c.num(1)); let m = x.im.get(r).copied().unwrap_or(INF);
                x.im.set(r, match op { "%ix/add" => m + n, "%ix/mul" => m * n, _ => INF });
                if let Some(&v) = x.ix.get(r) { x.ix.set(r, match op { "%ix/add" => v + n, "%ix/sub" => v - n, _ => v * n }); }
            }
            "%store/vec4" => {
                let t = x.pop();
                if let Some(k) = k0.filter(|k| counters.contains(k) || x.env.get(*k).is_some()) {
                    let full = c.is(1, "0") && c.num(2) == size(c)?.w; x.env.put(k, t.v.filter(|_| full).map(|v| wrap(v, c.num(2))));
                }
            }
            _ if starts(op, &["%assign/vec4", "%store/vec4a"]) => { x.pop(); }
            _ if op.starts_with("%wait") => {}
            _ => { x.st.clear(); x.forget(); if starts(op, &["%callf", "%fork"]) { x.env.clear(); } }
        }
        Ok(())
    }
}

/// The places no path reaches: after the last branch of a case that names every value of its selector.
fn dead_ends(code: &[Instr]) -> HashSet<usize> {
    let (mut dead, mut i) = (HashSet::new(), 0); let op = |i: usize| code.get(i).map_or("", |c| c.op);
    while i < code.len() {
        let (mut q, mut w, mut plain, mut vals) = (i, 0.0, true, HashSet::new());
        while op(q) == "%dup/vec4" && op(q + 1) == "%pushi/vec4" && matches!(op(q + 2), "%cmp/u" | "%cmp/e") && op(q + 3) == "%jmp/1" {
            let c = &code[q + 1]; let x = c.num(1); if x != 0.0 && !x.is_nan() { plain = false; } vals.insert(c.num(0).to_bits()); w = c.num(2); q += 4;
        }
        if plain && w > 0.0 && w <= 12.0 && vals.len() as f64 == pow2(w) { dead.insert(q); }
        i = q.max(i + 1);
    }
    dead
}

// ---- the check ------------------------------------------------------------------------------------------------------------------------------

/// Where the value of a wire comes from: the variables (each with a symbol of it) and the input ports. `pure`: only names on the way (Icarus passes
/// the value on at once); `plain`: also copies and bit picks; `inv`: also inverted copies.
#[derive(Clone, Default)]
struct Cone { regs: Map<SymId>, ins: Set, plain: bool, pure: bool, inv: bool }

/// The delays of the `<=` to one variable; a task and the blocks that call it share the list.
type Delays = Rc<RefCell<Vec<f64>>>;
/// What a piece of code reads and writes (`nba`: with `<=`, `blk`: with `=`), with the functions and tasks it calls.
#[derive(Clone, Default)]
struct Summary<'a> { reads: Map<SymId>, nba: Map<SymId>, blk: Map<SymId>, waits: Vec<&'a str>, late: Map<Delays> }

#[derive(Clone, Copy, PartialEq)]
enum Kind { Init, Ff, Comb }
#[derive(Clone, Copy, PartialEq)]
enum How { Nba, Blk }
#[derive(Clone)]
struct Event<'a> { kind: &'a str, refs: Vec<Ref<'a>> }
/// An initial, clocked or combinational block; `masks`: the bits it may write in each variable (None: not constant).
struct Block<'a> { sum: Summary<'a>, body: usize, kind: Kind, ev: Vec<Event<'a>>, masks: Map<Option<Mask>> }
impl Block<'_> {
    fn delayed(&self, k: Key) -> bool { self.sum.late.get(k).is_some_and(|d| d.borrow().iter().any(|&x| x > 0.0)) }
}

/// The clock of a clocked block. `clk`: every clock and asynchronous reset (a variable, or `in:` and the input ports), `main`: without the resets
/// (None: all of them are); `edge`: the edge used of a variable that is the clock itself (None: both edges); `rest`: the constants the resets
/// set; `regs`, `logic`, `logic_ins`: what the block's values depend on, and through logic; `at_main`, `at_all`: when it runs.
#[derive(Default)]
struct Clock<'a> { clk: Vec<Key>, main: Option<Vec<Key>>, edge: Map<Option<&'a str>>, rest: Map<Option<f64>>, deps: Deps, at_main: Vec<Level>, at_all: Vec<Level> }
#[derive(Default)]
struct Deps { regs: Map<SymId>, logic: Set, logic_ins: Set }
/// An input port, and the round after its change in which a block runs: in Icarus, and in the engine.
type Level = (Key, i32, i32);
impl Clock<'_> { fn main(&self) -> &[Key] { self.main.as_ref().unwrap_or(&self.clk) } }

struct Check<'d> {
    d: &'d Design<'d>, root: usize, in_ports: HashSet<&'d str>, inside: Vec<bool>, outer: HashMap<&'d str, &'d str>, reasons: Vec<String>, depth: usize,
    cones: Vec<Rc<Cone>>, cone_of: Vec<Option<usize>>, ways_of: Vec<Option<Rc<Map<u32>>>>, sums: HashMap<&'d str, Rc<Summary<'d>>>,
    blocks: Rc<Vec<Block<'d>>>, writes: Map<Vec<(usize, How)>>, scratch: Set, net_read: Set, latches: Set, edges: Set, unknown: Key,
}

impl<'d> Check<'d> {
    fn run(d: &'d Design<'d>, dut: &str, clk: &str) -> Res<Accept> {
        let Some(root) = d.scopes.iter().position(|s| s.name == dut) else { return Ok(Accept::refuse("design not found in the compiled file")) };
        let in_ports = d.scopes[root].ports.iter().filter(|p| p.0 == "INPUT").map(|p| p.1).collect();
        let mut c = Check {
            d, root, in_ports, inside: (0..d.scopes.len()).map(|s| d.inside(Some(s), root)).collect(), outer: HashMap::new(), reasons: vec![], depth: 0,
            cones: vec![Rc::default()], cone_of: vec![None; d.syms.len()], ways_of: vec![None; d.syms.len()], sums: HashMap::new(),
            blocks: Rc::default(), writes: Map::default(), scratch: Set::default(), net_read: Set::default(), latches: Set::default(), edges: Set::default(), unknown: d.key("?"),
        };
        if d.forks { c.no("fork"); }
        if d.scopes[root].ports.iter().any(|p| p.0 == "INOUT") { c.no("an inout port"); }
        for s in &d.syms { if c.is_input(s) { for r in &s.refs { c.outer.insert(r.text, s.name); } } }
        c.unknown_parts();
        c.read_blocks()?;
        c.engine_faults()?;
        c.functions_keep_nothing()?;
        c.who_writes()?;
        for t in 0..c.blocks.len() { if c.blocks[t].kind == Kind::Comb { c.comb_block(t)?; } }
        let (clocks, computed) = c.clocks()?;
        c.delays(&clocks);
        let clk_read = c.reads_clock(d.key(clk))?;
        let (x_init, x_run, state) = c.unknown_values()?;
        let shared = c.scratch.keys().filter_map(|k| d.sym_of(k)).map(|s| &d.syms[s]).map(|s| (s.scope.map_or("undefined", |q| d.scopes[q].typ).to_string(), s.name.to_string())).collect();
        let mut names = vec![]; for k in clocks.iter().flat_map(|q| &q.1.clk) { note(&mut names, d.text(*k)); }
        Ok(Accept { ok: c.reasons.is_empty(), reasons: c.reasons, shared, computed, x_init, x_run, state, clk_read, clocks: names })
    }

    fn no(&mut self, why: impl Into<String>) { note(&mut self.reasons, why); }
    fn is_inside(&self, scope: Option<usize>) -> bool { scope.is_some_and(|s| self.inside[s]) }
    /// Is this wire an input port of the design?
    fn is_input(&self, s: &Sym) -> bool { s.is_net() && s.scope == Some(self.root) && self.in_ports.contains(s.name) }
    fn sym(&self, s: SymId) -> &'d Sym<'d> { &self.d.syms[s] }
    fn shown(&self, k: Key) -> Res<&'d str> { Ok(self.sym(self.d.sym_of(k).ok_or(UNREADABLE)?).shown()) }
    fn deeper(&mut self) -> Res<()> { self.depth += 1; if self.depth > MAX_DEPTH { Err(TOO_DEEP) } else { Ok(()) } }
    /// The blocks that write a variable while the design runs.
    fn live(&self, k: Key) -> impl Iterator<Item = (usize, How)> + '_ { self.writes.get(k).into_iter().flatten().copied().filter(|q| self.blocks[q.0].kind != Kind::Init) }
    /// The port outside the design that drives a signal: `r` is the name used, `s` its symbol.
    fn port_of(&self, r: &str, s: &Sym<'d>) -> &'d str { [self.outer.get(r), self.outer.get(s.id)].into_iter().flatten().find(|q| !q.is_empty()).copied().unwrap_or(s.name) }

    /// One name for a wire, however many ports it passes.
    fn canon(&self, r: &Ref) -> Key {
        let Some(mut s) = r.sym else { return self.d.key(r.text) };
        for _ in 0..100 {
            let q = self.sym(s); if !q.is_net() || q.refs.len() != 1 || self.is_input(q) { break; }
            match q.refs[0].sym { Some(n) => s = n, None => return self.d.key(q.refs[0].text) }
        }
        self.sym(s).key
    }
    fn itself(&self, s: SymId) -> Ref<'d> { Ref { text: self.sym(s).id, sym: Some(s) } }

    fn cone(&mut self, r: &Ref<'d>) -> Res<Rc<Cone>> {
        let Some(i) = r.sym else { self.no(format!("a construct the check does not know ({})", r.text)); return Ok(self.cones[0].clone()) };
        if let Some(c) = self.cone_of[i] { return Ok(self.cones[c].clone()); }
        // the entry is there before the parts are read: a loop of wires sees what is known so far
        let (s, at) = (self.sym(i), self.cones.len()); self.cone_of[i] = Some(at); self.cones.push(Rc::new(Cone { plain: true, pure: true, inv: true, ..Cone::default() }));
        let d = self.d; macro_rules! me { () => { Rc::make_mut(&mut self.cones[at]) } }
        if self.is_input(s) { me!().ins.add(d.key(s.name)); return Ok(self.cones[at].clone()); }
        if !self.is_inside(s.scope) && s.id.starts_with('v') { let p = d.key(self.port_of(r.text, s)); me!().ins.add(p); return Ok(self.cones[at].clone()); }
        if s.words.is_empty() && s.is_var() { me!().regs.set(s.key, i); return Ok(self.cones[at].clone()); }
        self.deeper()?;
        let merge = |me: &mut Cone, c: &Cone| { me.regs.add_all(&c.regs); me.ins.add_all(&c.ins); };
        if !s.words.is_empty() {
            for &q in &s.words { let c = self.cone(&self.itself(q))?; merge(me!(), &c); }
            let me = me!(); me.plain = false; me.pure = false; me.inv = false;
        } else {
            let copy = s.is_net() || matches!(s.op, ".part" | ".concat" | ".concat8") || s.op == ".functor" && starts(s.arg, &["BUF ", "BUFZ ", "BUFT "]);
            { let me = me!(); me.plain = copy; me.pure = s.is_net(); me.inv = copy || s.op == ".functor" && s.arg.starts_with("NOT "); }
            // the inputs of a function are named before its parenthesis
            let list = if s.op.starts_with(".ufunc") { let mut l = refs(s.arg.split('(').next().unwrap_or("")); for r in &mut l { r.sym = d.find(r.text); } l } else { s.refs.clone() };
            for q in &list { let c = self.cone(q)?; let me = me!(); merge(me, &c); me.plain &= c.plain; me.pure &= c.pure; me.inv &= c.inv; }
            if s.is_net() && list.len() > 1 { self.no("a wire with more than one driver"); }
            if s.op.starts_with(".array/port") { if let Some(a) = d.find(js::trim(s.arg.split(',').next().unwrap_or(""))) { let k = self.sym(a).key; me!().regs.set(k, a); } }
        }
        self.depth -= 1; Ok(self.cones[at].clone())
    }

    fn unknown_parts(&mut self) {
        for s in &self.d.syms {
            if !self.is_inside(s.scope) { continue; }
            if s.op.contains("real") { self.no("real numbers"); }
            if s.op.starts_with(".delay") { self.no("a # delay"); }
            if starts(s.op, &[".resolv", ".tran", ".island", ".udp", ".ufunc/e", ".sfunc", ".alias", ".modpath", ".port_assign", ".latch", ".dff"]) { self.no(format!("a construct the check does not know ({})", s.op)); }
            if starts_any(s.op, &["string", ".var/queue", ".var/darray", ".var/cobj"]) { self.no("strings or dynamic data"); }
        }
    }

    fn summary(&mut self, id: &str, seen: &mut HashSet<&'d str>) -> Res<Rc<Summary<'d>>> {
        if let Some(o) = self.sums.get(id) { return Ok(o.clone()); }
        let mut o = Summary::default(); let d = self.d;
        let Some(b) = d.body_of.get(id).map(|&b| &d.bodies[b]) else { return Ok(Rc::new(o)) }; if !seen.insert(b.id) { return Ok(Rc::new(o)); }
        self.deeper()?;
        let mut ix: HashMap<&str, &str> = HashMap::new();   // index register -> its constant, or `?`
        for c in &b.code {
            let (op, arg) = (c.op, c.arg); let first = c.syms().next();
            if op == "%ix/load" { ix.insert(c.a[0], c.a(1).ok_or(UNREADABLE)?); } else if op.starts_with("%ix/") { ix.insert(&arg[..arg.bytes().take_while(u8::is_ascii_digit).count()], "?"); }
            if starts(op, &["%fork", "%callf"]) {
                let Some(m) = re!(r"(TD_\S+?),").captures(arg) else { self.no("fork"); continue };
                let q = self.summary(&m[1], seen)?; o.reads.add_all(&q.reads); o.nba.add_all(&q.nba); o.blk.add_all(&q.blk); o.late.add_all(&q.late);
                if !q.waits.is_empty() { self.no("a task that waits"); }
            } else if op.starts_with("%delay") { self.no("a # delay"); }
            else if op.starts_with("%wait") { o.waits.push(js::trim(arg)); }
            else if starts(op, &["%force", "%cassign", "%deassign", "%release", "%evctl", "%event", "%disable", "%cast/", "%new", "%delete", "%queue", "%putc", "%substr", "%pushv/str"]) { self.no(format!("a statement the check does not know ({op})")); }
            else if starts(op, &["%vpi_func", "%vpi_call"]) {
                let f = re!(r#""(\$\w+)""#).captures(arg).map_or("?", |m| m.get(1).unwrap().as_str());
                if !matches!(f, "$display" | "$write" | "$monitor" | "$strobe" | "$readmemh" | "$readmemb" | "$dumpfile" | "$dumpvars" | "$timeformat" | "$clog2" | "$signed" | "$unsigned") { self.no(format!("the system task {f}")); }
                if f.starts_with("$readmem") { for r in c.syms() { o.blk.set(self.sym(r).key, r); } }
            } else if op.starts_with("%assign") {
                let k = first.map(|f| self.sym(f).key); if let (Some(k), Some(f)) = (k, first) { o.nba.set(k, f); }
                if op.ends_with("/e") { self.no("a delay inside an assignment (<= #n)"); continue; }
                // the delay, in units of the file's precision: the last argument, or (`/d`) the index register it names
                let n = tail_digits(js::trim(arg));
                let delay = if op.ends_with("/d") { if n.is_empty() { return Err(UNREADABLE); } ix.get(n).copied() } else { Some(n).filter(|n| !n.is_empty() && js::trim(arg)[..js::trim(arg).len() - n.len()].ends_with(", ")) };
                let ns = delay.map_or(f64::NAN, |t| js::num(Some(t)) * format!("1e{}", d.prec + 9.0).parse().unwrap_or(f64::NAN));
                if !(ns <= MAX_DELAY) { self.no("a long or computed delay inside an assignment (<= #n)"); }
                else if let Some(k) = k { if !o.late.has(k) { o.late.set(k, Delays::default()); } let mut l = o.late.get(k).unwrap().borrow_mut(); if !l.contains(&ns) { l.push(ns); } }
            } else if op.starts_with("%store") { if let Some(f) = first { o.blk.set(self.sym(f).key, f); } }
            else if !starts(op, &["%alloc", "%free"]) { for r in c.syms() { o.reads.set(self.sym(r).key, r); } }
        }
        self.depth -= 1; let o = Rc::new(o); self.sums.insert(b.id, o.clone()); Ok(o)
    }

    /// The events a thread waits for.
    fn events(&mut self, id: &str) -> Res<Vec<Event<'d>>> {
        let d = self.d; let Some(s) = d.by_id.get(id).map(|&s| &d.syms[s]) else { return Ok(vec![]) };
        if !s.op.starts_with(".event/or") { return Ok(vec![Event { kind: js::trim(s.arg.split(',').next().unwrap_or("")), refs: s.refs.clone() }]); }
        self.deeper()?; let mut o = vec![]; for r in &s.refs { o.extend(self.events(r.text)?); } self.depth -= 1; Ok(o)
    }

    /// The initial, clocked and combinational blocks of the design.
    fn read_blocks(&mut self) -> Res<()> {
        let d = self.d;
        for s in &d.syms {
            if !self.is_inside(s.scope) || !s.op.starts_with(".ufunc") { continue; }
            let f = re!(r"(TD_\S+?),").captures(s.arg).ok_or(UNREADABLE)?; let f = self.summary(&f[1], &mut HashSet::new())?;
            if f.reads.iter().any(|(_, &v)| !d.in_function(self.sym(v).scope)) { self.no("a function that reads signals which are not its inputs"); }
        }
        let mut blocks = vec![];
        for &id in &d.threads {
            let Some(&body) = d.body_of.get(id) else { continue }; let b = &d.bodies[body]; if !self.is_inside(b.scope) { continue; }
            let sum = (*self.summary(id, &mut HashSet::new())?).clone(); let loops = b.code.last().is_some_and(|c| c.op == "%jmp");
            if sum.waits.is_empty() {
                if loops { self.no("a block that never waits"); }
                blocks.push(Block { sum, body, kind: Kind::Init, ev: vec![], masks: Map::default() }); continue;
            }
            if sum.waits.len() > 1 { self.no("a block with more than one @ or wait"); continue; }
            let Some(w) = re!(r"Ewait_\d+").find(sum.waits[0]).map(|m| m.as_str()).or_else(|| refs(sum.waits[0]).first().map(|r| r.text)) else { self.no("a wait the check does not know"); continue };
            let ev = self.events(w)?; let edges = ev.iter().filter(|e| e.kind != "anyedge").count();
            if ev.len() == 1 && ev[0].kind.starts_with('"') { self.no(NEVER); continue; }
            if ev.iter().any(|e| !matches!(e.kind, "anyedge" | "posedge" | "negedge")) { self.no("a clock on both edges"); }
            if edges > 0 && edges < ev.len() { self.no("a block with a clock and a plain signal in its @( )"); }
            if !loops { self.no("a block that runs only once after an edge"); }
            let mut masks: Map<Option<Mask>> = Map::default();
            d.flow(b, &Map::default(), &mut |q| if let Seen::Write(k, m, _) = q {
                let all = match (masks.get(k), m) { (Some(Some(a)), Some(m)) => Some(a.or(&m)), (None, m) => m, _ => None }; masks.set(k, all);
            })?;
            blocks.push(Block { sum, body, kind: if edges > 0 { Kind::Ff } else { Kind::Comb }, ev, masks });
        }
        self.blocks = Rc::new(blocks); Ok(())
    }

    /// Two faults of Celox 0.19.0 found by the random test: a reduction (^ & |) of a signed >>>, and `r[2] = r[11]` with = in a clocked block.
    fn engine_faults(&mut self) -> Res<()> {
        let d = self.d; const WHY: &str = "a reduction of a signed >>> shift";
        for b in &d.bodies { if self.is_inside(b.scope) { for (i, c) in b.code.iter().enumerate() {
            if c.op == "%shiftr/s" && b.code[i + 1..].iter().take(5).any(|q| matches!(q.op, "%and/r" | "%or/r" | "%xor/r" | "%nand/r" | "%nor/r" | "%xnor/r")) { self.no(WHY); }
        } } }
        let input = |s: &Sym| s.refs.first().and_then(|r| r.sym);
        for q in &d.syms { if self.is_inside(q.scope) && q.op.starts_with(".reduce") {
            let mut z = input(q); for _ in 0..4 { match z { Some(s) if starts(self.sym(s).op, &[".part", ".functor", ".concat"]) => z = input(self.sym(s)), _ => break } }
            if z.is_some_and(|z| starts(self.sym(z).op, &[".shift/rs", ".extend/s"])) { self.no(WHY); }
        } }
        for t in self.blocks.clone().iter().filter(|t| t.kind == Kind::Ff) { for c in &d.bodies[t.body].code { if c.op == "%store/vec4" {
            let v = self.sym(c.first()?.ok_or(UNREADABLE)?);
            if c.is(1, "0") && v.size.w == 0.0 { return Err(UNREADABLE); }
            if !(c.is(1, "0") && c.num(2) == v.size.w) && t.sum.reads.has(v.key) { self.no(format!("part of `{}` is written with = in a clocked block that also reads it", v.shown())); }
        } } }
        Ok(())
    }

    /// Functions keep their variables between calls: each must be set before it is read.
    fn functions_keep_nothing(&mut self) -> Res<()> {
        let d = self.d;
        for b in d.bodies.iter().filter(|b| b.id.starts_with("TD_")) { if self.is_inside(b.scope) {
            let args: HashSet<&str> = b.scope.iter().flat_map(|&s| &d.scopes[s].ports).map(|p| p.1).collect(); let mut own = Map::default();
            for c in &b.code { if c.op.starts_with("%store") { if let Some(v) = c.refs.first().and_then(|r| r.sym).map(|v| self.sym(v)) { if v.scope == b.scope && !args.contains(v.name) { own.set(v.key, v.whole()); } } } }
            if !own.is_empty() && !d.flow(b, &own, &mut |_| {})?.0.is_empty() { self.no("a function or task that keeps a value between calls"); }
        } }
        Ok(())
    }

    /// Where each variable is written. `scratch`: variables that only carry values inside one run of a block (loop counters, helpers), such as one
    /// `integer i` for many blocks.
    fn who_writes(&mut self) -> Res<()> {
        let (d, blocks) = (self.d, self.blocks.clone());
        for (i, t) in blocks.iter().enumerate() { for (m, how) in [(&t.sum.nba, How::Nba), (&t.sum.blk, How::Blk)] { for k in m.keys() {
            if !self.writes.has(k) { self.writes.set(k, vec![]); } let at = self.writes.at[&k]; self.writes.list[at as usize].1.push((i, how));
        } } }
        for s in &d.syms { if !s.is_var() || s.op.starts_with(".event") { for q in s.refs.iter().filter_map(|r| r.sym) { self.net_read.add(self.sym(q).key); } } }
        let keys: Vec<Key> = self.writes.keys().collect();
        for &v in &keys {
            let Some(s) = d.sym_of(v).map(|s| self.sym(s)) else { continue }; let w: Vec<_> = self.live(v).collect();
            if d.in_function(s.scope) || self.net_read.has(v) || w.is_empty() || w.iter().any(|q| q.1 != How::Blk) { continue; }
            let users: Vec<&Block> = blocks.iter().enumerate().filter(|(i, t)| t.kind != Kind::Init && (t.sum.reads.has(v) || w.iter().any(|q| q.0 == *i))).map(|q| q.1).collect();
            if users.len() < 2 { continue; }
            let mut own = Map::default(); own.set(v, s.whole()); let mut kept = false;
            for t in users { if !d.flow(&d.bodies[t.body], &own, &mut |_| {})?.0.is_empty() { kept = true; break; } }
            if !kept { self.scratch.add(v); }
        }
        for &v in &keys {
            let w: Vec<_> = self.live(v).collect(); let mut ts: Vec<usize> = vec![]; for q in &w { if !ts.contains(&q.0) { ts.push(q.0); } }
            if ts.len() < 2 || self.scratch.has(v) || d.sym_of(v).is_some_and(|s| d.in_function(self.sym(s).scope)) { continue; }
            // several blocks may each write their own bits
            let mut used = Mask::default(); let apart = ts.iter().all(|&t| match blocks[t].masks.get(v) { Some(Some(m)) if !m.neg && used.and(m).is_empty() => { used = used.or(m); true } _ => false });
            if !apart || w.iter().any(|q| q.1 != How::Nba) && ts.iter().any(|&t| blocks[t].kind != Kind::Comb) { let n = self.shown(v)?; self.no(format!("`{n}` is written in more than one block")); }
        }
        Ok(())
    }

    /// The registers and inputs a set of values depends on, through wires and combinational blocks; `logic`: not only names are on the way.
    fn deep(&mut self, reads: &Map<SymId>) -> Res<Deps> {
        let (mut o, mut seen) = (Deps::default(), HashSet::new()); for (_, &s) in reads.iter() { self.deep_from(s, false, &mut o, &mut seen)?; } Ok(o)
    }
    fn deep_from(&mut self, s: SymId, logic: bool, o: &mut Deps, seen: &mut HashSet<(Key, bool)>) -> Res<()> {
        self.deeper()?;
        let n = self.cone(&self.itself(s))?; let logic = logic || !n.pure; if logic { o.logic_ins.add_all(&n.ins); }
        for (k, &s) in n.regs.iter() {
            if self.scratch.has(k) { continue; }
            if logic { o.logic.add(k); } if !seen.insert((k, logic)) { continue; }
            let comb: Vec<usize> = self.live(k).map(|q| q.0).filter(|&t| self.blocks[t].kind == Kind::Comb).collect();
            if comb.is_empty() { o.regs.set(k, s); }
            let blocks = self.blocks.clone(); for t in comb { for (_, &x) in blocks[t].sum.reads.iter() { self.deep_from(x, true, o, seen)?; } }
        }
        self.depth -= 1; Ok(())
    }

    /// A combinational block: complete sensitivity list, every result assigned on every path before it is read.
    fn comb_block(&mut self, at: usize) -> Res<()> {
        let (d, blocks) = (self.d, self.blocks.clone()); let t = &blocks[at]; let body = &d.bodies[t.body]; let (nba, blk) = (&t.sum.nba, &t.sum.blk);
        let (mut sens, mut words): (Set, HashMap<SymId, HashSet<SymId>>) = Default::default();
        for r in t.ev.iter().flat_map(|e| &e.refs) {
            sens.add(r.sym.map_or_else(|| d.key(r.text), |s| self.sym(s).key)); sens.add(self.canon(r));
            if let Some((s, a)) = r.sym.and_then(|s| Some((s, self.sym(s).array?))) { words.entry(a).or_default().insert(s); }
        }
        let mut own = Map::default();
        for (k, &s) in blk.iter().chain(nba.iter()) { if !d.in_function(self.sym(s).scope) && !self.scratch.has(k) { own.set(k, t.masks.get(k).cloned().flatten().unwrap_or_else(|| self.sym(s).whole())); } }
        if t.ev.iter().any(|e| !e.refs.is_empty()) && t.ev.iter().flat_map(|e| &e.refs).all(|r| r.sym.is_some_and(|s| { let k = self.sym(s).key; blk.has(k) || nba.has(k) })) { self.no(NEVER); }
        let mut srcs = HashSet::new(); for r in t.ev.iter().flat_map(|e| &e.refs) { let c = self.cone(r)?; if c.plain { srcs.extend(c.regs.keys().chain(c.ins.keys())); } }
        for (k, &i) in t.sum.reads.iter() {
            let s = self.sym(i); if blk.has(k) || d.find(&d.text(k)).is_some_and(|q| d.in_function(self.sym(q).scope)) || d.in_function(s.scope) { continue; }
            let heard = |r: &Ref| sens.has(self.canon(r));
            if s.op.starts_with(".array") && !s.op.contains("port") {
                if if s.words.is_empty() { words.get(&i).map_or(0, |w| w.len()) as f64 == s.size.n } else { s.words.iter().all(|&q| heard(&self.itself(q)) || sens.has(self.sym(q).id_key)) } { continue; }
            } else if sens.has(k) || heard(&self.itself(i)) { continue; }
            let c = self.cone(&self.itself(i))?; let mut src = c.regs.keys().chain(c.ins.keys()).peekable();
            if src.peek().is_none() || c.plain && src.all(|q| srcs.contains(&q)) { continue; }
            if self.live(k).next().is_some() || !s.is_var() { self.no(format!("the sensitivity list leaves out `{}`", s.shown())); }
        }
        // with <= the result comes at the end of the time step: the same value, as long as the block does not read it back and it makes no clock
        // (checked with the clocks). Reading it back is fine when every write comes before every read: the block then runs once more and settles
        // on the same values
        let back = body.code.iter().enumerate().any(|(p, c)| c.op == "%jmp" && c.to.is_some_and(|to| to <= p));
        for (k, &s) in nba.iter() {
            let places = |write: bool| body.code.iter().enumerate().filter(move |(_, c)| if write { c.op.starts_with("%assign") } else { !starts(c.op, &["%assign", "%wait", "%alloc", "%free"]) })
                .filter(move |(_, c)| c.syms().any(|r| d.syms[r].key == k)).map(|q| q.0);
            let (last_write, first_read) = (places(true).max(), places(false).min());
            if blk.has(k) || first_read.is_some_and(|r| back || last_write.is_some_and(|w| w > r) || !(sens.has(k) || sens.has(self.canon(&self.itself(s))))) { self.no("a combinational block that reads what it writes with <="); }
        }
        if t.sum.late.keys().any(|k| t.delayed(k)) { self.no("a delay in a combinational block"); }
        // a helper that only this block uses may stay unset; a real latch is safe when all its inputs come straight from registers written with <= or
        // from ports, which all change before the block runs
        let (early, miss) = d.flow(body, &own, &mut |_| {})?;
        let latch = miss.keys().find(|&k| self.net_read.has(k) || blocks.iter().enumerate().any(|(i, q)| i != at && q.kind != Kind::Init && q.sum.reads.has(k)));
        self.latches.add_all(&miss);
        if let Some(k) = early.keys().next() { let n = self.shown(k)?; self.no(format!("`{n}` is read in a combinational block before it is set")); }
        let Some(latch) = latch else { return Ok(()) };
        let mut safe = nba.is_empty();
        for (k, &q) in t.sum.reads.iter() {
            if !safe { break; } if blk.has(k) || d.in_function(self.sym(q).scope) || self.scratch.has(k) { continue; }
            let c = self.cone(&self.itself(q))?;
            safe = c.pure && self.sym(q).words.is_empty() && c.regs.keys().all(|r| self.live(r).all(|(z, how)| blocks[z].kind == Kind::Ff && how == How::Nba && !blocks[z].delayed(r)));
        }
        if !safe { let n = self.shown(latch)?; self.no(format!("`{n}` keeps its old value in a combinational block (a latch)")); }
        Ok(())
    }

    // Clocks and asynchronous resets.

    /// How many paths lead from each register or input to a clock wire (at most 9; `?`: a way the check cannot follow). With one path from each, and
    /// changes at different times, no short pulse can arise.
    fn ways(&mut self, r: &Ref<'d>) -> Res<Rc<Map<u32>>> {
        let unknown = { let mut m = Map::default(); m.set(self.unknown, 9); m };
        let Some(i) = r.sym else { return Ok(Rc::new(unknown)) }; if let Some(o) = &self.ways_of[i] { return Ok(o.clone()); }
        self.ways_of[i] = Some(Rc::new(unknown)); let (d, s) = (self.d, self.sym(i)); let mut o = Map::default();
        if self.is_input(s) { o.set(d.key(&format!("in:{}", s.name)), 1); }
        else if !self.is_inside(s.scope) && s.id.starts_with('v') { o.set(d.key(&format!("in:{}", self.port_of(r.text, s))), 1); }
        else if !s.words.is_empty() || starts(s.op, &[".ufunc", ".array/port"]) { o.set(self.unknown, 9); }
        else if s.is_var() { o.set(s.key, 1); }
        else { self.deeper()?; for q in &s.refs { for (k, &n) in self.ways(q)?.iter() { let sum = o.get(k).unwrap_or(&0) + n; o.set(k, sum.min(9)); } } self.depth -= 1; }
        let o = Rc::new(o); self.ways_of[i] = Some(o.clone()); Ok(o)
    }

    /// The constant level of a wire (`0`, `1`, `x`, `z`: also when nothing drives it), if it has one.
    fn constant(&self, r: &Ref, k: u32) -> Option<char> {
        if re!(r"^o_?[0-9a-f]+").is_match(r.text) { return Some('z'); }
        let s = self.sym(r.sym?); if k > 50 { return None; }
        if s.is_net() { return match &s.refs[..] { [q] => self.constant(q, k + 1), [] if undriven(s.arg) => Some('z'), _ => None }; }
        if s.op != ".functor" { return None; }
        let m = re!(r"^(BUF[TZ]?|NOT) 1, (?:C[48]<(\w+)>|(\w+))").captures(s.arg)?;
        let v = match m.get(2) { Some(q) => q.as_str().chars().last()?, None => { let text = m.get(3)?.as_str(); self.constant(&Ref { text, sym: self.d.find(text) }, k + 1)? } };
        Some(match (&m[1], v) { ("NOT", '0') => '1', ("NOT", '1') => '0', _ => v })
    }

    /// `if (reset) constants; else ...` at the top of a block: an edge of this signal only sets constants, whatever else changes in the same moment.
    /// The value each register gets goes to `rest` (None: not one plain constant).
    fn sets_only(&self, t: &Block, r: &Ref, kind: &str, rest: &mut Map<Option<f64>>) -> Res<bool> {
        let b = &self.d.bodies[t.body]; let c = &b.code; let op = |i: usize| c.get(i).map_or("", |c| c.op);
        if op(1) != "%load/vec4" || self.canon(c[1].refs.first().unwrap_or(&Ref { text: "", sym: None })) != self.canon(r) { return Ok(false); }
        let neg = matches!(op(2), "%nor/r" | "%inv"); let p = if neg { 3 } else { 2 };
        if neg != (kind == "negedge") || op(p) != "%flag_set/vec4" || op(p + 1) != "%jmp/0xz" { return Ok(false); }
        let Some(to) = c[p + 1].to.filter(|&to| to > 0) else { return Ok(false) }; let branch = p + 2..to.max(p + 2);
        for c in &c[branch.clone()] {
            if starts(c.op, &["%callf", "%fork", "%vpi"]) { return Ok(false); }
            if !starts(c.op, &["%store", "%assign"]) && c.syms().any(|q| !t.sum.blk.has(self.sym(q).key)) { return Ok(false); }
        }
        for i in branch {
            if !starts(c[i].op, &["%store", "%assign"]) { continue; } let k = self.sym(c[i].first()?.ok_or(UNREADABLE)?).key;
            let v = if op(i - 1) == "%pushi/vec4" && matches!(c[i].op, "%store/vec4" | "%assign/vec4") { re!(r"^(\d+), 0, \d+").captures(c[i - 1].arg).map(|m| js::num(Some(&m[1]))) } else { None };
            let v = match rest.get(k) { Some(old) if *old != v => None, _ => v }; rest.set(k, v);
        }
        Ok(true)
    }

    /// Reads the clocks and resets of every clocked block and checks what passes from one clock to another. Gives the clocks by block, and the names
    /// of the clocks that pass through logic.
    fn clocks(&mut self) -> Res<(Vec<(usize, Clock<'d>)>, Vec<String>)> {
        let (d, blocks) = (self.d, self.blocks.clone()); let (mut computed, mut used_as_edge) = (vec![], Set::default());
        let nets: Vec<&Sym> = d.syms.iter().filter(|s| s.is_net()).collect(); let mut net_names: Vec<Key> = vec![];
        let mut all: Vec<(usize, Clock<'d>)> = vec![];
        for (at, t) in blocks.iter().enumerate().filter(|q| q.1.kind == Kind::Ff) {
            let mut q = Clock::default(); let mut main = vec![]; let signals: usize = t.ev.iter().map(|e| e.refs.len()).sum();
            for (e, r) in t.ev.iter().flat_map(|e| e.refs.iter().map(move |r| (e, r))) {
                let posedge = e.kind == "posedge";
                if let Some(v) = self.constant(r, 0) { if v == (if posedge { '1' } else { '0' }) || v == 'x' { self.no("a constant as a clock"); } continue; }
                let (c, ways) = (self.cone(r)?, self.ways(r)?); let is_in = |k: Key| d.text(k).starts_with("in:");
                let regs: Vec<Key> = ways.keys().filter(|&k| k != self.unknown && !is_in(k)).collect();
                if !c.inv {
                    if net_names.is_empty() { net_names = nets.iter().map(|s| self.canon(&Ref { text: s.id, sym: d.by_id.get(s.id).copied() })).collect(); }
                    let id = self.canon(r); for (s, &n) in nets.iter().zip(&net_names) { if n == id { note(&mut computed, s.name); } }
                }
                if regs.len() == 1 && if posedge { c.plain } else { c.pure } { let same = q.edge.get(regs[0]).is_none_or(|o| *o == Some(e.kind)); q.edge.set(regs[0], if same { Some(e.kind) } else { None }); }
                for k in regs.iter().copied().chain(c.regs.keys()) { used_as_edge.add(k); }
                let why = if ways.len() == 0 { "a constant as a clock" } else if ways.has(self.unknown) { "a clock made with a function or a memory" }
                    else if regs.iter().any(|&k| self.live(k).any(|w| blocks[w.0].kind == Kind::Comb)) { "a clock or reset made in a combinational block" }
                    else if regs.len() > 1 { "a clock or reset computed from several registers" } else if ways.iter().any(|w| *w.1 > 1) { "a clock or reset that uses one signal twice" } else { "" };
                if !why.is_empty() { self.no(why); continue; }
                let mut ins: Vec<String> = ways.keys().filter(|&k| is_in(k)).map(|k| d.text(k)[3..].to_string()).collect(); ins.sort();
                let mut ks = regs; if !ins.is_empty() { ks.push(d.key(&format!("in:{}", ins.join("+")))); }
                q.clk.extend(&ks); if !(signals > 1 && self.sets_only(t, r, e.kind, &mut q.rest)?) { main.extend(&ks); }
            }
            if !main.is_empty() { q.main = Some(main); } all.push((at, q));
        }
        // the ports behind an input clock
        let ports = |k: Key| -> Vec<Key> { d.text(k).strip_prefix("in:").map_or(vec![], |s| s.split('+').map(|n| d.key(n)).collect()) };
        let ports: HashMap<Key, Vec<Key>> = all.iter().flat_map(|q| &q.1.clk).map(|&k| (k, ports(k))).filter(|q| !q.1.is_empty()).collect();
        let mut run = Levels { c: self, all: &all, at: all.iter().enumerate().map(|(i, q)| (q.0, i)).collect(), ports: &ports, known: HashMap::new(), looped: false };
        let mut levels = vec![]; for i in 0..all.len() { let m = run.of(i, all[i].1.main(), &mut vec![]); levels.push((m, run.of(i, &all[i].1.clk, &mut vec![]))); }
        let looped = run.looped;
        for (i, (m, a)) in levels.into_iter().enumerate() { let deps = self.deep(&blocks[all[i].0].sum.reads)?; let q = &mut all[i].1; q.deps = deps; q.at_main = m; q.at_all = a; }
        if looped { self.no("a clock that depends on itself"); }
        self.crossings(&all, &ports)?;
        self.edges = used_as_edge; Ok((all, computed))
    }

    /// Values that pass from one clocked block to another must arrive in the same round in Icarus and in the engine.
    fn crossings(&mut self, all: &[(usize, Clock)], ports: &HashMap<Key, Vec<Key>>) -> Res<()> {
        let (d, blocks) = (self.d, self.blocks.clone()); let clock: HashMap<usize, &Clock> = all.iter().map(|q| (q.0, &q.1)).collect();
        let sorted = |q: &Clock| { let mut v = q.clk.clone(); v.sort_unstable(); v }; let late_comb = blocks.iter().any(|t| t.kind == Kind::Comb && !t.sum.nba.is_empty());
        for (at, t) in all {
            for i in t.main().iter().filter_map(|k| ports.get(k)).flatten() { if t.deps.logic_ins.has(*i) { self.no(format!("the input `{}` is the clock and part of the logic of one block", d.text(*i))); } }
            for (k, &s) in t.deps.regs.iter() {
                let n = self.sym(s).shown(); let (logic, writers) = (t.deps.logic.has(k), self.live(k).collect::<Vec<_>>());
                for (w, how) in writers {
                    if w == *at { continue; } let Some(x) = clock.get(&w) else { continue }; let late = blocks[w].delayed(k); let with_eq = format!("`{n}` is written with = and read in another clocked block");
                    if sorted(x) == sorted(t) { if how != How::Nba { self.no(with_eq); } continue; }
                    for &(p, i, e) in &t.at_main { for &(p2, i2, e2) in &x.at_all {
                        if p != p2 { continue; } let seen = e2 < e;   // the engine's block sees the new value
                        if how == How::Blk { if i == i2 || e == e2 || (i2 < i) != seen { self.no(with_eq.clone()); } }
                        else if late { if seen { self.no(format!("a delayed `{n}` read on a clock made from its own clock")); } }
                        else if logic && (i2 + 1 == i || late_comb && i2 + 1 < i) { self.no(format!("logic on `{n}` crosses from one clock to another")); }
                        else if (i2 < i) != seen { self.no(format!("a clock made with = and `{n}` from another clock")); }
                    } }
                }
            }
        }
        Ok(())
    }

    /// `<= #1`: the value comes shortly after the edge, long before the next one.
    fn delays(&mut self, clocks: &[(usize, Clock)]) {
        let (d, blocks) = (self.d, self.blocks.clone());
        for (i, t) in blocks.iter().enumerate() {
            let derived = clocks.iter().find(|q| q.0 == i).is_some_and(|q| q.1.clk.iter().any(|&k| !d.text(k).starts_with("in:")));
            for (k, l) in t.sum.late.iter() {
                if !t.delayed(k) { continue; }
                if t.kind != Kind::Ff || derived { self.no("a delay inside an assignment (<= #n) outside the main clock"); }
                if l.borrow().len() > 1 { self.no("different delays on one register"); }
                if self.edges.has(k) { self.no("a clock with a delay (<= #n)"); }
            }
        }
    }

    /// Does logic other than the edges read the main clock?
    fn reads_clock(&mut self, clk: Key) -> Res<bool> {
        let (d, blocks) = (self.d, self.blocks.clone());
        for s in &d.syms { if self.is_inside(s.scope) && !starts(s.op, &[".event", ".net"]) { for r in &s.refs { if self.cone(r)?.ins.has(clk) { return Ok(true); } } } }
        for t in blocks.iter() { for (_, &s) in t.sum.reads.iter() { if self.cone(&self.itself(s))?.ins.has(clk) { return Ok(true); } } }
        for (i, s) in d.syms.iter().enumerate() { if s.scope == Some(self.root) && s.is_net() && !self.in_ports.contains(s.name) && self.cone(&self.itself(i))?.ins.has(clk) { return Ok(true); } }
        Ok(false)
    }

    // Can an unknown value (x or z) occur?

    /// `init`: a register starts without a value; `run`: a known state can lead to an unknown value (a select out of range, a division by zero, an
    /// undriven wire). Third: the registers that carry a value from one clock to the next, by their names seen from the top module.
    #[allow(clippy::type_complexity)]
    fn unknown_values(&mut self) -> Res<(Vec<String>, Vec<String>, Vec<String>)> {
        let (d, blocks) = (self.d, self.blocks.clone()); let (mut init, mut run, mut state, mut set) = (vec![], vec![], vec![], Set::default());
        for t in blocks.iter().filter(|t| t.kind == Kind::Init) {
            let mut own = Map::default(); for (k, &s) in t.sum.blk.iter().chain(t.sum.nba.iter()) { own.set(k, self.sym(s).whole()); } if own.is_empty() { continue; }
            let (early, miss) = d.flow(&d.bodies[t.body], &own, &mut |q| if let Seen::Risk(r) = q { note(&mut init, r); })?;
            for k in own.keys() { if !early.has(k) && !miss.has(k) { set.add(k); } }
            if t.sum.reads.iter().any(|(k, &s)| !own.has(k) && !d.in_function(self.sym(s).scope)) { note(&mut init, "a starting value taken from another signal"); }
        }
        let mut states = HashMap::new();
        for t in blocks.iter().filter(|t| t.kind != Kind::Init) {
            let mut x = false; d.flow(&d.bodies[t.body], &Map::default(), &mut |q| if let Seen::Risk(r) = q { if r == X_CONST { x = true; } else { note(&mut run, r); } })?;
            if x && !self.x_out_of_reach(t, &mut states)? { note(&mut run, X_CONST); }
        }
        let mut risk = |q: Seen| if let Seen::Risk(r) = q { note(&mut run, r); };
        for b in d.bodies.iter().filter(|b| b.id.starts_with("TD_") && self.is_inside(b.scope)) {
            // the result of a function is followed like a variable
            let w = b.code.iter().filter(|c| c.op == "%ret/vec4" && c.num(1) == 0.0).fold(0.0, |w: f64, c| w.max(c.num(2)));
            let mut own = Map::default(); if b.code.iter().any(|c| c.op.starts_with("%ret")) { own.set(RET, if w > 0.0 { Mask::range(0, w.min(1048576.0) as usize) } else { Mask::all() }); }
            if !d.flow(b, &own, &mut risk)?.1.is_empty() { risk(Seen::Risk("a function that can end without a result")); }
            if b.code.iter().any(|c| starts(c.op, &["%fork", "%callf"])) { risk(Seen::Risk("a function that calls another")); }
        }
        let mut used = self.net_read.clone(); for t in blocks.iter().filter(|t| t.kind != Kind::Init) { for k in t.sum.reads.keys() { used.add(k); } }
        for k in used.keys() {
            let Some(s) = d.sym_of(k).map(|s| self.sym(s)) else { continue };
            if !s.is_var() || d.in_function(s.scope) || self.scratch.has(k) || !self.is_inside(s.scope) { continue; }
            // a variable that combinational blocks set as a whole is no register
            let mut writers: Vec<usize> = self.live(k).map(|q| q.0).collect(); writers.dedup();
            if !writers.is_empty() && writers.iter().all(|&t| blocks[t].kind == Kind::Comb) && !self.latches.has(k) {
                let bits = writers.iter().fold(Mask::default(), |u, &t| u.or(&blocks[t].masks.get(k).cloned().flatten().unwrap_or_else(|| s.whole()))); if bits == s.whole() { continue; }
            }
            let (mut path, mut up) = (s.name.to_string(), s.scope);
            while let Some(c) = up.filter(|&c| c != self.root) { path = format!("{}.{path}", d.scopes[c].name); up = d.scopes[c].parent; }
            note(&mut state, path);
            if s.words.is_empty() && !set.has(k) { note(&mut init, format!("`{}` has no starting value", s.shown())); }
        }
        let mut max = HashMap::new(); let mut risk = |r: &str| note(&mut run, r);
        for s in &d.syms {
            if !self.is_inside(s.scope) || s.is_var() || s.op.starts_with(".event") { continue; } let input = |i: usize| s.refs.get(i).and_then(|r| r.sym);
            let open = undriven(s.arg) || s.is_net() && s.refs.is_empty() && !self.is_input(s) && !s.arg.contains("C4<") && !s.arg.contains("C8<");
            if open && (!s.is_net() || used.has(s.id_key)) { risk("an undriven wire"); }
            if re!(r"C4<[01]*[xz]|C8<[^>]*[xz]").is_match(s.arg) { risk("an x or z constant"); }
            if starts(s.op, &[".arith/div", ".arith/mod"]) && !input(1).and_then(|r| self.net_const(r, 0)).is_some_and(|v| v != 0.0) { risk("a division by a value that can be 0"); }
            if s.op.starts_with(".part/v") { let w = last_number(s.arg); if !(self.net_max(input(1), 0, &mut max) + w <= self.net_width(input(0))) { risk("a bit select that can be out of range"); } }
            if s.op == ".part" {
                let q = re!(r", (-?\d+), (\d+)$").captures(s.arg).map(|m| (js::num(Some(&m[1])), js::num(Some(&m[2]))));
                if !q.is_some_and(|(from, w)| from >= 0.0 && from + w <= self.net_width(input(0))) { risk("a bit select out of range"); }
            }
            if starts(s.op, &[".part/pv", ".ufunc", ".cast", ".shift"]) && s.op.contains("pv") { risk("a wire driven in parts"); }
            if s.op.starts_with(".array/port") {
                let at = s.arg.split(',').nth(1).map(js::trim); let fits = s.array.is_some_and(|a| {
                    let last = match at { Some(q) if !q.is_empty() && q.bytes().all(|c| c.is_ascii_digit()) => js::num(at), _ => self.net_max(at.and_then(|q| d.find(q)), 0, &mut max) }; last < self.sym(a).size.n });
                if !fits { risk("a memory address that can be out of range"); }
            }
        }
        Ok((init, run, state))
    }

    /// Is every x constant of this block behind a value that a state register never has (`default: next = 3'bxxx` of a state machine)?
    fn x_out_of_reach(&self, t: &Block<'d>, states: &mut HashMap<Key, Option<Vec<f64>>>) -> Res<bool> {
        for k in t.sum.reads.keys() {
            if !states.contains_key(&k) { let v = self.values_of(k)?; states.insert(k, v); }
            let Some(all) = &states[&k] else { continue }; let mut x = false;
            for &v in all { self.d.flow_from(&self.d.bodies[t.body], &Map::default(), &[(k, v)], &mut |q| if matches!(q, Seen::Risk(X_CONST) | Seen::Cut) { x = true; })?; if x { break; } }
            if !x { return Ok(true); }
        }
        Ok(false)
    }

    /// Every value a state register can have once it has one: a register of at most 6 bits that one clocked block sets with <= to constants, to values
    /// that follow from its own, or to a variable that one combinational block sets that way. None: this cannot be told.
    fn values_of(&self, k: Key) -> Res<Option<Vec<f64>>> {
        let (d, blocks) = (self.d, &self.blocks); let none = Map::default();
        let Some(s) = d.sym_of(k).map(|s| self.sym(s)) else { return Ok(None) };
        if !s.is_var() || !s.words.is_empty() || s.size.n != 1.0 || !(s.size.w >= 1.0 && s.size.w <= 6.0) || d.in_function(s.scope) || self.scratch.has(k) || self.latches.has(k) { return Ok(None); }
        let only = |k: Key| { let mut w = self.live(k); let (t, how) = w.next()?; if w.all(|q| q.0 == t && q.1 == how) { Some((t, how)) } else { None } };
        let Some((f, How::Nba)) = only(k) else { return Ok(None) }; if blocks[f].kind != Kind::Ff || blocks[f].delayed(k) { return Ok(None); }
        let (mut all, mut ok): (Vec<f64>, bool) = (vec![], true); let add = |all: &mut Vec<f64>, v: f64| if !all.contains(&v) { all.push(v); };
        for &(t, _) in self.writes.get(k).into_iter().flatten().filter(|q| blocks[q.0].kind == Kind::Init) {
            d.flow(&d.bodies[blocks[t].body], &none, &mut |q| if let Seen::Cut = q { ok = false; } else if let Seen::Write(w, _, p) = q { if w == k { match p.v { Some(v) => add(&mut all, v), None => ok = false } } })?;
        }
        // the variable with the next value, and the block that sets it
        let (mut next, mut blind) = (None::<(Key, usize)>, vec![]);
        d.flow(&d.bodies[blocks[f].body], &none, &mut |q| if let Seen::Cut = q { ok = false; } else if let Seen::Write(w, _, p) = q { if w == k { match (p.v, p.copy) {
            (Some(v), _) => add(&mut all, v), (None, Some(c)) if c == k => {}
            (None, Some(c)) => match only(c) { Some((t, _)) if blocks[t].kind == Kind::Comb && !self.latches.has(c) && next.is_none_or(|n| n.0 == c) => next = Some((c, t)), _ => ok = false },
            _ => if !p.x { blind.push((f, p.at)); },
        } } })?;
        if let Some((n, t)) = next { d.flow(&d.bodies[blocks[t].body], &none, &mut |q| if let Seen::Cut = q { ok = false; } else if let Seen::Write(w, _, p) = q { if w == n { match (p.v, p.copy) {
            (Some(v), _) => add(&mut all, v), (None, Some(c)) if c == k => {}, _ => if !p.x { blind.push((t, p.at)); },
        } } })?; }
        // a task or function that sets one of the two is not followed here
        let set_in_call = |b: &&Body| b.id.starts_with("TD_") && b.code.iter().filter(|c| starts(c.op, &["%store", "%assign"])).any(|c| match c.first() { Ok(Some(s)) => { let q = d.syms[s].key; q == k || next.is_some_and(|n| n.0 == q) } _ => true });
        if d.bodies.iter().any(|b| set_in_call(&b)) { return Ok(None); }
        // from each value to the next ones; `seen`: the writes whose value follows from the register alone
        let (mut i, mut seen) = (0, HashSet::new());
        while ok && i < all.len() {
            let v = all[i]; i += 1;
            for (t, to) in [Some((f, k)), next.map(|(n, t)| (t, n))].into_iter().flatten() {
                d.flow_from(&d.bodies[blocks[t].body], &none, &[(k, v)], &mut |q| if let Seen::Cut = q { ok = false; } else if let Seen::Write(w, _, p) = q { if w == to { match (p.v, p.copy) {
                    (Some(v), _) => { seen.insert((t, p.at)); add(&mut all, v); } (None, Some(c)) if c == k || t == f && next.is_some_and(|n| n.0 == c) => {}, _ => ok = false,
                } } })?;
            }
        }
        // a value that only an unknown state leads to, and that is not known here, could be any
        Ok(if ok && !all.is_empty() && blind.iter().all(|b| seen.contains(b)) { Some(all) } else { None })
    }

    /// The width of a wire; 0: not known.
    fn net_width(&self, r: Option<SymId>) -> f64 {
        let Some(s) = r.map(|r| self.sym(r)) else { return 0.0 };
        let number = |t: &str, end: &[char]| { let n = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len(); if n > 0 && t[n..].starts_with(end) { js::num(Some(&t[..n])) } else { 0.0 } };
        if s.is_net() || s.op.starts_with(".var") || s.op == ".array" { return s.size.w; }
        if s.op.starts_with(".array/port") { return s.array.map_or(0.0, |a| self.sym(a).size.w); }
        if matches!(s.op, ".part" | ".part/v" | ".part.s" | ".part/v.s") { let w = last_number(s.arg); return if w.is_nan() { 0.0 } else { w }; }
        if matches!(s.op, ".concat" | ".concat8") { return widths(s.arg).iter().sum(); }
        if starts(s.op, &[".functor", ".arith", ".shift"]) { let w = number(&re!(r"^[A-Z]\S* ").replace(s.arg, ""), &[',']); return if w != 0.0 { w } else { number(s.arg, &[' ', ',']) }; }
        if starts(s.op, &[".cmp", ".reduce"]) { return 1.0; }
        if s.op.starts_with(".extend") { return number(s.arg, &[' ', ',']); }
        if s.op.starts_with(".repeat") { let mut q = re!(r"\d+").find_iter(s.arg).map(|m| js::num(Some(m.as_str()))); return q.next().unwrap_or(f64::NAN) * q.next().unwrap_or(f64::NAN); }
        0.0
    }
    /// The constant a wire carries.
    fn net_const(&self, r: SymId, k: u32) -> Option<f64> {
        let s = self.sym(r); if k > 40 { return None; }
        if s.is_net() { return if let [q] = &s.refs[..] { self.net_const(q.sym?, k + 1) } else { None }; }
        if s.op != ".functor" { return None; } re!(r"^BUF[TZ]? \d+, C4<([01]+)>").captures(s.arg).map(|m| binary(&m[1]))
    }
    /// The largest value a wire can have.
    fn net_max(&self, r: Option<SymId>, k: u32, known: &mut HashMap<(SymId, u32), f64>) -> f64 {
        let w = self.net_width(r); let top = top(w); let Some(i) = r else { return top }; if k > 40 { return top; }
        if let Some(v) = self.net_const(i, 0) { return v; } if let Some(&v) = known.get(&(i, k)) { return v; }
        let s = self.sym(i);
        let v = if s.is_net() && s.refs.len() == 1 { min(top, self.net_max(s.refs[0].sym, k + 1, known)) }
            else if matches!(s.op, ".concat" | ".concat8") {
                // the parts, lowest first: constants, wires, or anything of its width
                let parts: Vec<&str> = s.arg.rfind("],").map_or(s.arg, |i| &s.arg[i + 2..]).split(',').map(js::trim).collect(); let (mut at, mut m) = (0.0, 0.0);
                for (i, &w) in widths(s.arg).iter().enumerate() {
                    if w == 0.0 { continue; } let p = parts.get(i).copied().unwrap_or("");
                    let z = match re!(r"^C4<([01]+)>$").captures(p) { Some(c) => binary(&c[1]), None => match self.d.find(p) { Some(q) => min(pow2(w) - 1.0, self.net_max(Some(q), k + 1, known)), None => pow2(w) - 1.0 } };
                    m += z * pow2(at); at += w;
                }
                min(top, m)
            } else if matches!(s.op, ".arith/mul" | ".arith/mult") { let m = s.refs.iter().fold(1.0, |a, q| a * self.net_max(q.sym, k + 1, known)); min(top, m) }
            else if s.op == ".arith/sum" { let m = s.refs.iter().fold(0.0, |a, q| a + self.net_max(q.sym, k + 1, known)); min(top, m) } else { top };
        known.insert((i, k), v); v
    }
}

/// `[4 4 0 0]` of a concatenation.
fn widths(arg: &str) -> Vec<f64> { re!(r"\[([^\]]*)\]").captures(arg).map_or(vec![], |m| re!(r"\d+").find_iter(&m[1]).map(|q| js::num(Some(q.as_str()))).collect()) }
/// The number after the last `, `.
fn last_number(arg: &str) -> f64 { let n = tail_digits(arg); if !n.is_empty() && arg[..arg.len() - n.len()].ends_with(", ") { js::num(Some(n)) } else { f64::NAN } }
/// Does the argument name an input that nothing drives (`o0000012ab34cd`)?
fn undriven(arg: &str) -> bool { re!(r"\bo_?(0x)?[0-9a-f]{6,}").is_match(arg) }

/// The order inside one moment. A block that runs on an input port runs in round 0; what it writes with <= changes before round 1, and blocks on a
/// clock made that way run in round 1, and so on. A clock made with = starts its blocks in the same round in Icarus, but one round later in the
/// engine.
struct Levels<'x, 'd> { c: &'x Check<'d>, all: &'x [(usize, Clock<'d>)], at: HashMap<usize, usize>, ports: &'x HashMap<Key, Vec<Key>>, known: HashMap<usize, Vec<Level>>, looped: bool }
impl Levels<'_, '_> {
    /// The levels of block `t` for some of its clocks; `seen`: the blocks on the way here.
    fn of(&mut self, t: usize, clocks: &[Key], seen: &mut Vec<usize>) -> Vec<Level> {
        let (all, mut o) = (self.all, vec![]); let mut add = |z: Level| if !o.contains(&z) { o.push(z); };
        for &c in clocks {
            if let Some(p) = self.ports.get(&c) { for &n in p { add((n, 0, 0)); } continue; }
            for (w, how) in self.c.live(c).collect::<Vec<_>>() {
                let Some(&w) = self.at.get(&w) else { continue }; if seen.contains(&w) || seen.len() > 12 { self.looped = true; continue; }
                // a reset that puts a clock at its resting level makes no active edge
                let rest = match all[t].1.edge.get(c) { Some(Some("posedge")) => Some(0.0), Some(Some("negedge")) => Some(1.0), _ => None }; let q = &all[w].1;
                seen.push(t);
                let from = if let (Some(main), true) = (&q.main, rest.is_some() && q.rest.get(c).copied().flatten() == rest) { self.of(w, main, seen) }
                    else if let Some(l) = self.known.get(&w) { l.clone() } else { let l = self.of(w, &q.clk, seen); if seen.len() == 1 { self.known.insert(w, l.clone()); } l };
                seen.pop(); for (n, i, e) in from { add((n, i + (how == How::Nba) as i32, e + 1)); }
            }
        }
        o
    }
}

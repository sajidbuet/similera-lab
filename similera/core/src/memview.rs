// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-09 (report 64, row W6): memories (unpacked arrays) in the simulation, for the Memory tab. No GUI types.
// Icarus does not write arrays to the VCD by `$dumpvars(0, tb)` [M: MINI-CPU's `mem` is absent, its scope `u_ram` is there], but it does write
// one word when it is named, `$dumpvars(0, tb.dut.u_ram.mem[3])`, into the same file as the testbench's own dump [M: the words appear as
// `$var reg 8 <id> \mem[3] [7:0] $end` in scope `tb_mini_cpu.dut.u_ram`, and their changes match the program]. So Run Simulation adds a module of
// its own (`similera_memdump`, a second top level) that names every word of every memory below the testbench at time 0 (after `#0`, so the
// testbench's `$dumpfile` comes first). The student's files are not changed.
// What is found: declarations `<type> [msb:lsb] name [N];` / `[lo:hi]` in the design files, with sizes from numbers or the module's parameters
// (+ - * / ** << >> and parentheses); the instance paths come from enums.rs (the instance names in the sources). A scan, not a parser:
// memories inside generate blocks or with sizes from functions are not found. Parameters overridden at an instance (`#(.N(8))` or positional) are\n// followed from the top down (S2, beta.2); a memory under an override whose value cannot be worked out is left out of the dump.
use std::collections::HashMap;

/// The most words named in one run (each word is one VCD variable).
pub const MAX_WORDS: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct Memory { pub module: String, pub name: String, pub width: u32, pub lo: i64, pub hi: i64, pub file: String, pub line: usize,
    /// the tokens inside the unpacked range (`1 : NREG - 1`), so an instance with overridden parameters gets its own bounds (S2, beta.2)
    pub range: Vec<String> }

impl Memory { pub fn words(&self) -> usize { (self.hi - self.lo).unsigned_abs() as usize + 1 } }

#[derive(Clone, Debug, PartialEq)]
struct Tok { s: String, line: usize }

fn tokens(t: &str) -> Vec<Tok> {
    let cs: Vec<char> = crate::simnet::strip_comments(t).chars().collect();
    let (mut i, mut line, mut out) = (0, 1, vec![]);
    while i < cs.len() {
        let c = cs[i];
        if c == '\n' { line += 1; i += 1; continue; }
        if c.is_whitespace() { i += 1; continue; }
        let s = i;
        if c.is_ascii_alphabetic() || c == '_' || c == '`' || c == '$' { i += 1; while i < cs.len() && (cs[i].is_ascii_alphanumeric() || cs[i] == '_' || cs[i] == '$') { i += 1; } }
        else if c.is_ascii_digit() || c == '\'' { i += 1; while i < cs.len() && (cs[i].is_ascii_alphanumeric() || cs[i] == '\'' || cs[i] == '_') { i += 1; } }
        else if c == '"' { i += 1; while i < cs.len() && cs[i] != '"' && cs[i] != '\n' { i += 1; } i = (i + 1).min(cs.len()); }
        else { let two: String = cs[i..(i + 2).min(cs.len())].iter().collect(); i += if ["**", "<<", ">>", "::"].contains(&two.as_str()) { 2 } else { 1 }; }
        out.push(Tok { s: cs[s..i].iter().collect(), line });
    }
    out
}

fn number(s: &str) -> Option<i64> {
    let s = s.replace('_', "");
    match s.find('\'') {
        None => s.parse().ok(),
        Some(p) => {
            let r = s[p + 1..].trim_start_matches(['s', 'S']);
            let (radix, d) = match r.chars().next()? { 'd' | 'D' => (10, &r[1..]), 'h' | 'H' => (16, &r[1..]), 'b' | 'B' => (2, &r[1..]), 'o' | 'O' => (8, &r[1..]), _ => (10, r) };
            i64::from_str_radix(d, radix).ok()
        }
    }
}

/// A small integer expression of numbers and parameters.
fn eval(t: &[Tok], params: &HashMap<String, i64>) -> Option<i64> {
    fn prec(op: &str) -> u8 { match op { "<<" | ">>" => 1, "+" | "-" => 2, "*" | "/" | "%" => 3, "**" => 4, _ => 0 } }
    fn apply(a: i64, op: &str, b: i64) -> Option<i64> { Some(match op { "+" => a + b, "-" => a - b, "*" => a * b, "/" => if b == 0 { return None } else { a / b }, "%" => if b == 0 { return None } else { a % b }, "**" => a.checked_pow(u32::try_from(b).ok()?)?, "<<" => a.checked_shl(u32::try_from(b).ok()?)?, ">>" => a >> b.clamp(0, 63), _ => return None }) }
    // shunting-yard
    let (mut vals, mut ops): (Vec<i64>, Vec<String>) = (vec![], vec![]);
    let reduce = |vals: &mut Vec<i64>, ops: &mut Vec<String>| -> Option<()> { let op = ops.pop()?; let b = vals.pop()?; let a = vals.pop()?; vals.push(apply(a, &op, b)?); Some(()) };
    let mut expect_val = true;
    for x in t {
        let s = x.s.as_str();
        if expect_val {
            if s == "(" { ops.push("(".into()); continue; }
            if s == "-" { vals.push(0); ops.push("-".into()); continue; }
            let v = number(s).or_else(|| params.get(s.trim_start_matches('`')).copied())?;
            vals.push(v); expect_val = false;
        } else if s == ")" {
            while ops.last().map_or(false, |o| o != "(") { reduce(&mut vals, &mut ops)?; }
            ops.pop()?;
        } else if prec(s) > 0 {
            while ops.last().map_or(false, |o| o != "(" && (prec(o) > prec(s) || (prec(o) == prec(s) && s != "**"))) { reduce(&mut vals, &mut ops)?; }
            ops.push(s.into()); expect_val = true;
        } else { return None; }
    }
    while !ops.is_empty() { reduce(&mut vals, &mut ops)?; }
    if vals.len() == 1 { vals.pop() } else { None }
}

/// The bracket at `i` and the index after its partner.
fn close(t: &[Tok], i: usize) -> usize { let mut d = 0; for k in i..t.len() { if t[k].s == "[" || t[k].s == "(" { d += 1; } if t[k].s == "]" || t[k].s == ")" { d -= 1; if d == 0 { return k + 1; } } } t.len() }

/// `[a:b]` or `[N]` at `i` -> (first, second) bounds; `[N]` is `[0:N-1]`.
fn range(t: &[Tok], i: usize, params: &HashMap<String, i64>) -> Option<(i64, i64, usize)> {
    if t.get(i).map(|x| x.s.as_str()) != Some("[") { return None; }
    let e = close(t, i);
    let inner = &t[i + 1..e - 1];
    let mut d = 0;
    let colon = inner.iter().position(|x| { if x.s == "(" || x.s == "[" { d += 1; } if x.s == ")" || x.s == "]" { d -= 1; } d == 0 && x.s == ":" });
    match colon {
        Some(c) => Some((eval(&inner[..c], params)?, eval(&inner[c + 1..], params)?, e)),
        None => { let n = eval(inner, params)?; if n < 1 { return None; } Some((0, n - 1, e)) }
    }
}

const TYPES: &[&str] = &["logic", "reg", "bit", "byte", "int", "integer", "wire", "shortint", "longint"];

/// Words that cannot be the name of a memory: after the comma of `output reg [6:0] seg, output [7:0] an` a new declaration starts.
const NOT_A_NAME: &[&str] = &["input", "output", "inout", "ref", "const", "var", "signed", "unsigned", "parameter", "localparam", "tri", "supply0", "supply1", "integer", "real", "time", "realtime", "genvar", "string", "event"];

/// The memories declared in the design files (`docs`: file name, text).
pub fn find(docs: &[(String, String)]) -> Vec<Memory> {
    let mut out = vec![];
    for (file, text) in docs {
        let t = tokens(text);
        let mut i = 0;
        while i < t.len() {
            if t[i].s != "module" { i += 1; continue; }
            let Some(module) = t.get(i + 1).map(|x| x.s.clone()) else { break };
            let end = (i..t.len()).find(|&k| t[k].s == "endmodule").unwrap_or(t.len());
            // parameters with their default values (in order, so a later one can use an earlier one)
            let mut params: HashMap<String, i64> = HashMap::new();
            let mut k = i;
            while k < end {
                if t[k].s == "parameter" || t[k].s == "localparam" {
                    let mut j = k + 1;
                    while j < end && t[j].s != ";" && t[j].s != ")" {
                        if t.get(j + 1).map_or(false, |x| x.s == "=") && t[j].s.chars().next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_') {
                            let mut e = j + 2; let mut d = 0;
                            while e < end { let s = t[e].s.as_str(); if s == "(" || s == "[" { d += 1; } if s == ")" || s == "]" { if d == 0 { break; } d -= 1; } if (s == "," || s == ";") && d == 0 { break; } e += 1; }
                            if let Some(v) = eval(&t[j + 2..e], &params) { params.insert(t[j].s.clone(), v); }
                            j = e;
                        } else { j += 1; }
                    }
                    k = j;
                } else { k += 1; }
            }
            // declarations: TYPE [signed] [packed]? name [unpacked] (, name [unpacked])* ;
            let mut k = i;
            while k < end {
                if !TYPES.contains(&t[k].s.as_str()) { k += 1; continue; }
                let mut j = k + 1;
                if t.get(j).map_or(false, |x| x.s == "signed" || x.s == "unsigned") { j += 1; }
                let mut width: i64 = match t[k].s.as_str() { "byte" => 8, "shortint" => 16, "int" | "integer" => 32, "longint" => 64, _ => 1 };
                if let Some((a, b, e)) = range(&t, j, &params) { width = (a - b).abs() + 1; j = e; }
                loop {
                    let Some(name) = t.get(j).filter(|x| x.s.chars().next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_') && !NOT_A_NAME.contains(&x.s.as_str()) && !TYPES.contains(&x.s.as_str())) else { break };
                    let (name, line) = (name.s.clone(), name.line);
                    j += 1;
                    if let Some((a, b, e)) = range(&t, j, &params) {
                        // a second unpacked dimension (`mem [4][16]`) is not a plain memory: skipped
                        let range_toks: Vec<String> = t[j + 1..e - 1].iter().map(|x| x.s.clone()).collect();
                        if t.get(e).map_or(true, |x| x.s != "[") && width <= 64 { out.push(Memory { module: module.clone(), name, width: width as u32, lo: a.min(b), hi: a.max(b), file: file.clone(), line, range: range_toks }); }
                        j = close(&t, j);
                    }
                    // skip an initial value
                    let mut d = 0;
                    while j < end { let s = t[j].s.as_str(); if s == "(" || s == "[" || s == "{" { d += 1; } if s == ")" || s == "]" || s == "}" { if d == 0 { break; } d -= 1; } if (s == "," || s == ";") && d == 0 { break; } j += 1; }
                    if t.get(j).map_or(false, |x| x.s == ",") { j += 1; continue; }
                    break;
                }
                k = j.max(k + 1);
            }
            i = end + 1;
        }
    }
    out
}

/// A memory at a place in the simulation: the instance path from the testbench (`tb_mini_cpu.dut.u_ram`) and the memory.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed { pub path: String, pub mem: Memory }

/// The memories of the design files (`designs`) below the simulation top `top`, found through the instance names of all sources (`texts`: every
/// design and simulation file). The testbench's own arrays (expected values) are not design memories and are left out.
pub fn placed(designs: &[(String, String)], texts: &[(String, String)], top: &str) -> Vec<Placed> {
    let mems = find(designs);
    if mems.is_empty() { return vec![]; }
    let all: Vec<&str> = texts.iter().map(|d| d.1.as_str()).collect();
    let info = crate::enums::scan(&all);
    let mods = modules(texts);
    let mut out = vec![];
    for (path, module) in info.instance_paths(top, 2000) {
        let here: Vec<&Memory> = mems.iter().filter(|m| m.module == module).collect();
        if here.is_empty() { continue; }
        // S2 (beta.2): the parameters of this instance, with the overrides `#(...)` along the path from the top; a memory whose bounds then
        // cannot be worked out is left out (naming words that do not exist stops the simulation: "$dumpvars cannot dump a vpiConstant")
        match walk(&mods, &path, top) {
            // the path could not be followed in the sources (no override was read): the defaults, as before beta.2
            None => for m in here { out.push(Placed { path: path.clone(), mem: m.clone() }); },
            // an override is there but its value is not known: left out
            Some(None) => {}
            Some(Some(p)) => for m in here {
                if let Some((a, b)) = bounds(&m.range, &p) { let mut mm = m.clone(); mm.lo = a.min(b); mm.hi = a.max(b); out.push(Placed { path: path.clone(), mem: mm }); }
            },
        }
    }
    out
}

/// A module's parameters in order: name, default-value tokens, and whether it can be overridden (`parameter`, not `localparam`).
struct ModInfo { params: Vec<(String, Vec<Tok>, bool)>, body: Vec<Tok> }

fn modules(texts: &[(String, String)]) -> HashMap<String, ModInfo> {
    let mut out = HashMap::new();
    for (_, text) in texts {
        let t = tokens(text);
        let mut i = 0;
        while i < t.len() {
            if t[i].s != "module" { i += 1; continue; }
            let Some(module) = t.get(i + 1).map(|x| x.s.clone()) else { break };
            let end = (i..t.len()).find(|&k| t[k].s == "endmodule").unwrap_or(t.len());
            let mut params = vec![];
            let mut k = i;
            while k < end {
                if t[k].s == "parameter" || t[k].s == "localparam" {
                    let local = t[k].s == "localparam";
                    let mut j = k + 1;
                    while j < end && t[j].s != ";" && t[j].s != ")" {
                        if t.get(j + 1).map_or(false, |x| x.s == "=") && t[j].s.chars().next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_') {
                            let mut e = j + 2; let mut d = 0;
                            while e < end { let s = t[e].s.as_str(); if s == "(" || s == "[" { d += 1; } if s == ")" || s == "]" { if d == 0 { break; } d -= 1; } if (s == "," || s == ";") && d == 0 { break; } e += 1; }
                            params.push((t[j].s.clone(), t[j + 2..e].to_vec(), !local));
                            j = e;
                        } else { j += 1; }
                    }
                    k = j;
                } else { k += 1; }
            }
            out.insert(module, ModInfo { params, body: t[i..end].to_vec() });
            i = end + 1;
        }
    }
    out
}

/// The values of a module's parameters given the overrides (by name; positional overrides are already named).
fn resolve(m: &ModInfo, over: &HashMap<String, i64>) -> HashMap<String, i64> {
    let mut p = HashMap::new();
    for (n, def, can) in &m.params {
        if *can { if let Some(v) = over.get(n) { p.insert(n.clone(), *v); continue; } }
        if let Some(v) = eval(def, &p) { p.insert(n.clone(), v); }
    }
    p
}

/// The overrides written at the instantiation `child #( ... ) inst` inside `parent`, evaluated with the parent's values. `None` when an
/// override is there but cannot be evaluated.
fn overrides(parent: &ModInfo, parent_vals: &HashMap<String, i64>, child: &str, child_info: &ModInfo, inst: &str) -> Option<HashMap<String, i64>> {
    let t = &parent.body;
    let mut out = HashMap::new();
    for k in 0..t.len() {
        if t[k].s != child || t.get(k + 1).map(|x| x.s.as_str()) != Some("#") || t.get(k + 2).map(|x| x.s.as_str()) != Some("(") { continue; }
        let e = close(t, k + 2);
        if t.get(e).map(|x| x.s.as_str()) != Some(inst) { continue; }
        let inner = &t[k + 3..e - 1];
        // split at top-level commas
        let mut items: Vec<&[Tok]> = vec![]; let (mut d, mut s0) = (0, 0);
        for (q, x) in inner.iter().enumerate() { if x.s == "(" || x.s == "[" || x.s == "{" { d += 1; } if x.s == ")" || x.s == "]" || x.s == "}" { d -= 1; } if x.s == "," && d == 0 { items.push(&inner[s0..q]); s0 = q + 1; } }
        if s0 < inner.len() { items.push(&inner[s0..]); }
        let names: Vec<&String> = child_info.params.iter().filter(|p| p.2).map(|p| &p.0).collect();
        for (n, it) in items.iter().enumerate() {
            if it.first().map(|x| x.s.as_str()) == Some(".") {
                let name = it.get(1)?.s.clone();
                if it.len() <= 4 { continue; } // `.N()`: the default stays
                out.insert(name, eval(&it[3..it.len() - 1], parent_vals)?);
            } else {
                out.insert(names.get(n)?.to_string(), eval(it, parent_vals)?);
            }
        }
        return Some(out);
    }
    Some(out)
}

/// The parameter values of the instance at `path` (`tb.dut.u_ram`), from the top down. `None`: the path could not be followed in the
/// sources; `Some(None)`: an override is written but could not be evaluated.
fn walk(mods: &HashMap<String, ModInfo>, path: &str, top: &str) -> Option<Option<HashMap<String, i64>>> {
    let info = mods.get(top)?;
    let mut vals = resolve(info, &HashMap::new());
    let mut cur = top.to_string();
    for inst in path.split('.').skip(1) {
        let parent = mods.get(&cur)?;
        // the module of this instance: the word before `#(` or before the instance name in the parent
        let t = &parent.body;
        let child = (1..t.len()).find_map(|k| {
            if t[k].s != inst { return None; }
            let c = if t[k - 1].s == ")" { let mut d = 0; let mut q = k - 1; loop { if t[q].s == ")" { d += 1; } if t[q].s == "(" { d -= 1; if d == 0 { break; } } if q == 0 { return None; } q -= 1; } if q >= 2 && t[q - 1].s == "#" { t[q - 2].s.clone() } else { return None } } else { t[k - 1].s.clone() };
            mods.contains_key(&c).then_some(c)
        })?;
        let ci = mods.get(&child)?;
        let Some(over) = overrides(parent, &vals, &child, ci, inst) else { return Some(None) };
        vals = resolve(ci, &over);
        cur = child;
    }
    Some(Some(vals))
}

/// The bounds of a memory's unpacked range with the given parameter values.
fn bounds(range: &[String], params: &HashMap<String, i64>) -> Option<(i64, i64)> {
    let mut toks = vec![Tok { s: "[".into(), line: 1 }];
    toks.extend(range.iter().map(|s| Tok { s: s.clone(), line: 1 }));
    toks.push(Tok { s: "]".into(), line: 1 });
    range_of(&toks, params)
}

fn range_of(t: &[Tok], params: &HashMap<String, i64>) -> Option<(i64, i64)> { range(t, 0, params).map(|(a, b, _)| (a, b)) }

/// Is it safe to add `$dumpvars` at time 0 next to the testbench's own dump? Only when its `$dumpfile` is reached without waiting: no `#`, `@` or
/// `wait` between the start of its `initial` block and the call (otherwise the extra `$dumpvars` would open a file of its own first).
pub fn dumpfile_at_time_zero(tb_text: &str) -> bool {
    let t = crate::simnet::strip_comments(tb_text);
    let Some(p) = t.find("$dumpfile") else { return true };
    let Some(ini) = t[..p].rfind("initial") else { return false };
    let between = &t[ini + "initial".len()..p];
    !(between.contains('#') || between.contains('@') || between.contains("wait"))
}

/// The module Run Simulation adds: every word of every memory (up to `cap` words in all) named at time 0. Returns the text, the words named and
/// the memories left out (over the cap).
pub fn dump_module(mems: &[Placed], cap: usize) -> (String, usize, Vec<String>) {
    let mut body = String::new();
    let (mut n, mut left) = (0usize, vec![]);
    for p in mems {
        if n + p.mem.words() > cap { left.push(format!("{}.{} ({} words)", p.path, p.mem.name, p.mem.words())); continue; }
        for a in p.mem.lo..=p.mem.hi { body.push_str(&format!("        $dumpvars(0, {}.{}[{a}]);\n", p.path, p.mem.name)); }
        n += p.mem.words();
    }
    (format!("// written by SIMILERA (N-09, Memory tab): the words of the design's memories in the simulation's VCD\n// a timescale of its own, as similera_dump has: without one Icarus warns that default and explicit timescales are mixed (its #0)\n`timescale 1ns/1ps\nmodule similera_memdump;\n    initial begin\n        #0;\n{body}    end\nendmodule\n"), n, left)
}

/// A memory in a VCD: its scope, its name and, per word address, the variable index (`\mem[3]` in scope `tb.dut.u_ram`).
#[derive(Clone, Debug, PartialEq)]
pub struct InVcd { pub scope: String, pub name: String, pub width: u32, pub words: Vec<(i64, usize)> }

/// The memories whose words are in a VCD (variables named `name[index]`, Icarus writes them with a leading backslash).
pub fn in_vcd(v: &crate::vcd::Vcd) -> Vec<InVcd> {
    let mut map: Vec<InVcd> = vec![];
    for (i, var) in v.vars.iter().enumerate() {
        let n = var.name.trim_start_matches('\\');
        let Some(open) = n.rfind('[') else { continue };
        if !n.ends_with(']') { continue; }
        let Ok(a) = n[open + 1..n.len() - 1].parse::<i64>() else { continue };
        let base = &n[..open];
        if base.is_empty() || base.contains('[') { continue; }
        match map.iter_mut().find(|m| m.scope == var.scope && m.name == base) {
            Some(m) => m.words.push((a, i)),
            None => map.push(InVcd { scope: var.scope.clone(), name: base.to_string(), width: var.width, words: vec![(a, i)] }),
        }
    }
    for m in map.iter_mut() { m.words.sort(); }
    map.retain(|m| m.words.len() >= 2);
    map
}

impl InVcd {
    /// Times (ns) at which a word changed, after time 0, sorted and without repeats.
    pub fn write_times(&self, v: &crate::vcd::Vcd) -> Vec<f64> {
        let mut t: Vec<u64> = self.words.iter().flat_map(|&(_, i)| v.ch[i].iter().map(|c| c.0)).filter(|&u| u > 0).collect();
        t.sort_unstable(); t.dedup();
        t.into_iter().map(|u| u as f64 * v.ps_per_unit / 1000.0).collect()
    }
    /// The words that changed exactly at `t_ns` (after time 0).
    pub fn written_at(&self, v: &crate::vcd::Vcd, t_ns: f64) -> Vec<i64> {
        let u = (t_ns * 1000.0 / v.ps_per_unit + 1e-6).floor() as u64;
        if u == 0 { return vec![]; }
        self.words.iter().filter(|&&(_, i)| v.ch[i].iter().any(|c| c.0 == u)).map(|&(a, _)| a).collect()
    }
    /// How many times a word changed after time 0.
    pub fn writes(&self, v: &crate::vcd::Vcd, var: usize) -> usize { v.ch[var].iter().filter(|c| c.0 > 0).count() }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(n: &str, t: &str) -> (String, String) { (n.into(), t.into()) }

    /// 1.0.5: a port list with a range before a new `output` was read as a memory named `output`, and Run Simulation stopped with a syntax error in a file
    /// of SIMILERA's own.
    #[test]
    fn a_port_list_is_no_memory() {
        let f = |s: &str| find(&[("x.v".to_string(), s.to_string())]).into_iter().map(|m| (m.name, m.lo, m.hi, m.width)).collect::<Vec<_>>();
        for s in ["module d(input [3:0] sw, output reg [6:0] seg, output [7:0] an); endmodule", "module d(output reg [6:0] seg, input [3:0] sw, output reg [7:0] an, inout [1:0] b); endmodule",
            "module d(input logic [3:0] a, logic [3:0] b, output logic [7:0] q, output signed [3:0] s); endmodule", "module d(output wire [3:0] a, output reg signed [7:0] q, input wire [1:0] c); reg [3:0] x, y; endmodule"] {
            assert!(f(s).is_empty(), "{s}: {:?}", f(s));
        }
        assert_eq!(f("module d(output reg [6:0] seg, output [7:0] an);\n reg [7:0] m [0:15], n [3:0];\n wire [3:0] w; endmodule"), [("m".to_string(), 0, 15, 8), ("n".to_string(), 0, 3, 8)]);
        assert_eq!(f("module d(input logic [7:0] t [0:3], input [1:0] a); endmodule"), [("t".to_string(), 0, 3, 8)]);
    }

    #[test]
    fn declarations_with_numbers_ranges_and_parameters() {
        let src = "module m #(parameter AW = 4, parameter DW = 8) (input clk);\n\
            localparam DEPTH = 1 << AW;\n\
            logic [7:0] mem [16];\n\
            reg [DW-1:0] ram [0:DEPTH-1], ram2 [DEPTH];\n\
            logic [3:0] small [2:5] = '{default: 0};\n\
            logic [7:0] not_a_mem;\n\
            logic [7:0] two_d [4][16];\n\
            integer table_i [8];\n\
            endmodule\n";
        let v = find(&[d("m.sv", src)]);
        let got: Vec<(&str, u32, i64, i64)> = v.iter().map(|m| (m.name.as_str(), m.width, m.lo, m.hi)).collect();
        assert_eq!(got, vec![("mem", 8, 0, 15), ("ram", 8, 0, 15), ("ram2", 8, 0, 15), ("small", 4, 2, 5), ("table_i", 32, 0, 7)], "{v:?}");
        assert_eq!(v[0].line, 3);
    }

    #[test]
    fn mini_cpu_ram_is_placed_below_the_testbench() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu");
        let docs: Vec<(String, String)> = crate::fsx::read_dir(&dir).unwrap().flatten().filter(|e| { let n = e.file_name().to_string_lossy().to_string(); n.ends_with(".sv") || n.ends_with(".svh") })
            .map(|e| (e.file_name().to_string_lossy().to_string(), crate::fsx::read_to_string(e.path()).unwrap())).collect();
        let designs: Vec<(String, String)> = docs.iter().filter(|x| !x.0.starts_with("tb_")).cloned().collect();
        let p = placed(&designs, &docs, "tb_mini_cpu");
        assert_eq!(p.iter().map(|x| format!("{}.{}", x.path, x.mem.name)).collect::<Vec<_>>(), vec!["tb_mini_cpu.dut.u_ram.mem"], "{p:?}");
        let (text, n, left) = dump_module(&p, MAX_WORDS);
        assert_eq!((n, left.len()), (16, 0));
        assert!(text.contains("`timescale 1ns/1ps") && text.contains("module similera_memdump;") && text.contains("#0;") && text.contains("$dumpvars(0, tb_mini_cpu.dut.u_ram.mem[15]);"));
        let (_, n2, left2) = dump_module(&p, 10);
        assert_eq!((n2, left2.len()), (0, 1), "over the cap: left out and named");
        // MINI-CPU's testbench opens its dump at time 0
        let tb = docs.iter().find(|x| x.0 == "tb_mini_cpu.sv").unwrap();
        assert!(dumpfile_at_time_zero(&tb.1));
        assert!(!dumpfile_at_time_zero("module t; initial begin #10; $dumpfile(\"a.vcd\"); end endmodule"));
        assert!(dumpfile_at_time_zero("module t; initial begin $dumpfile(\"a.vcd\"); #10; end endmodule"));
    }

    #[test]
    fn the_vvp_note_about_named_words_is_not_a_warning() {
        let l = "VCD warning: array word tb_mini_cpu.dut.u_ram.mem[13] will conflict with an escaped identifier.";
        assert_eq!(crate::flow::classify("vvp", l), (crate::flow::Sev::Info, false));
        assert_eq!(crate::flow::classify("vvp", "VCD warning: something else").0, crate::flow::Sev::Warning, "other VCD warnings stay warnings");
    }

    #[test]
    fn words_in_a_vcd_are_grouped_per_memory() {
        let vcd = "$timescale 1ps $end\n$scope module tb $end\n$scope module u_ram $end\n$var reg 8 ! \\mem[0] [7:0] $end\n$var reg 8 \" \\mem[1] [7:0] $end\n$var wire 1 # we $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\nb0 !\nb0 \"\n#5000\nb101 !\n#9000\nb11 \"\nb110 !\n";
        let v = crate::vcd::parse(vcd).unwrap();
        let m = in_vcd(&v);
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].scope.as_str(), m[0].name.as_str(), m[0].width, m[0].words.len()), ("tb.u_ram", "mem", 8, 2));
        assert_eq!(m[0].write_times(&v), vec![5.0, 9.0]);
        assert_eq!(m[0].written_at(&v, 9.0), vec![0, 1]);
        assert_eq!(m[0].written_at(&v, 5.0), vec![0]);
        assert_eq!(m[0].writes(&v, m[0].words[0].1), 2);
    }
}

#[cfg(test)]
mod tests_overrides {
    use super::*;
    fn d(n: &str, t: &str) -> (String, String) { (n.to_string(), t.to_string()) }

    #[test]
    fn instance_overrides_set_the_bounds() {
        // S2 (book week08/regfile): one module, two instances; the small one has NREG = 8, so its words are 1..7, not 1..31
        let rf = d("regfile.sv", "module regfile #(parameter int XLEN = 32,\n parameter int NREG = 32,\n parameter int AW = $clog2(NREG)) (input logic clk);\n logic [XLEN-1:0] regs [1:NREG-1];\nendmodule\n");
        let tb = d("tb_rf.sv", "module tb_rf;\n logic clk;\n regfile #(.XLEN(32), .NREG(32)) u32 (.clk(clk));\n regfile #(.XLEN(8), .NREG(8)) u8 (.clk(clk));\n initial $display(u8.regs[1]);\nendmodule\n");
        let p = placed(&[rf.clone()], &[rf, tb], "tb_rf");
        let get = |path: &str| p.iter().find(|x| x.path == path).map(|x| (x.mem.lo, x.mem.hi, x.mem.width));
        assert_eq!(get("tb_rf.u32"), Some((1, 31, 32)));
        assert_eq!(get("tb_rf.u8").map(|x| (x.0, x.1)), Some((1, 7)));
        let (text, n, _) = dump_module(&p, MAX_WORDS);
        assert!(!text.contains("u8.regs[8]") && text.contains("u8.regs[7]"), "{text}");
        assert_eq!(n, 31 + 7);
    }

    #[test]
    fn positional_nested_and_unevaluable_overrides() {
        let ram = d("ram.v", "module ram #(parameter AW = 4, parameter DW = 8) (input clk);\n reg [DW-1:0] mem [0:(1<<AW)-1];\nendmodule\n");
        let top = d("top.v", "module top #(parameter A = 3) (input clk);\n ram #(A, 16) u_ram (.clk(clk));\nendmodule\n");
        let tb = d("tb.v", "module tb; reg clk; top #(.A(2)) dut (.clk(clk)); endmodule\nmodule tb2; reg clk; top #(.A(f(1))) dut (.clk(clk)); endmodule\nmodule tb3; reg clk; top dut (.clk(clk)); endmodule\n");
        let docs = [ram.clone(), top.clone(), tb];
        let p = placed(&[ram.clone(), top.clone()], &docs, "tb");
        assert_eq!(p.iter().map(|x| (x.path.as_str(), x.mem.lo, x.mem.hi)).collect::<Vec<_>>(), vec![("tb.dut.u_ram", 0, 3)]);
        assert!(placed(&[ram.clone(), top.clone()], &docs, "tb2").is_empty(), "an override that cannot be evaluated leaves the memory out");
        assert_eq!(placed(&[ram, top], &docs, "tb3").iter().map(|x| x.mem.hi).collect::<Vec<_>>(), vec![7], "top's default A = 3");
    }
}

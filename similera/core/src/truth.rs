// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! The truth table of a Verilog module without memory (review of 2026-12-31, R4): the module is simulated (Icarus Verilog) for every input, in
//! three orders. When an output depends on the order the module remembers something, and there is no truth table. From the table: a simplified sum
//! of products of each output (Quine and McCluskey) and the groups of its Karnaugh map.
use crate::board::{port_bits, PortBit};
use crate::project::{module_names, Kind, Project};

/// Input bits a table is made for (256 rows), a formula (64 rows) and a map (4 x 4).
pub const MAX_INPUTS: usize = 8;
pub const MAX_FORMULA: usize = 6;
pub const MAX_MAP: usize = 4;

/// `rows[i][k]`: output `k` ('0', '1' or 'x') for the inputs with the number `i`; the first input is its highest bit.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Truth { pub module: String, pub inputs: Vec<String>, pub outputs: Vec<String>, pub rows: Vec<Vec<char>> }

/// The project's design modules, the top module first.
pub fn modules(p: &Project) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for d in p.docs.iter().filter(|d| d.kind == Kind::Design) { for m in module_names(&d.text) { if !v.contains(&m) { v.push(m); } } }
    v.sort_by_key(|m| *m != p.top);
    v
}

/// Vectors with their highest bit first, as they are written in a table.
fn high_first(v: Vec<PortBit>) -> Vec<PortBit> {
    let mut out: Vec<PortBit> = vec![];
    let mut from = 0;
    for b in v {
        if out.last().map_or(true, |l| l.base != b.base) { from = out.len(); }
        out.insert(from, b);
    }
    out
}

/// The input and output bits of a module, or why it has no truth table.
pub fn bits(p: &Project, module: &str) -> Result<(Vec<PortBit>, Vec<PortBit>), String> {
    let q = Project { top: module.into(), ..p.clone() };
    if !p.docs.iter().any(|d| d.kind == Kind::Design && module_names(&d.text).iter().any(|m| m == module)) { return Err(format!("the project has no module `{module}`")); }
    let (ins, outs): (Vec<PortBit>, Vec<PortBit>) = port_bits(&crate::boardsim::top_ports(&q)).into_iter().partition(|b| b.input);
    if outs.iter().any(|b| b.inout) || ins.iter().any(|b| b.inout) { return Err(format!("`{module}` has an inout port: a truth table needs inputs and outputs")); }
    if ins.is_empty() || outs.is_empty() { return Err(format!("`{module}` has no {}", if ins.is_empty() { "inputs" } else { "outputs" })); }
    if ins.len() > MAX_INPUTS { return Err(format!("`{module}` has {} input bits ({} rows): a truth table is made for up to {MAX_INPUTS}", ins.len(), if ins.len() < 20 { (1u32 << ins.len()).to_string() } else { "very many".into() })); }
    Ok((high_first(ins), high_first(outs)))
}

/// Simulates the testbench module `name` with the project's design files and returns what it printed.
pub(crate) fn simulate(p: &Project, tools: &crate::bundle::Tools, name: &str, tb: &str) -> Result<String, String> {
    let cfg = crate::flow::Cfg::from_project(p, tools);
    crate::fsx::create_dir_all(&cfg.build).map_err(|e| format!("cannot create {}: {e}", cfg.build.display()))?;
    let (f, o) = (cfg.build.join(format!("{name}.v")), cfg.build.join(format!("{name}.vvp")));
    crate::fsx::write(&f, tb).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
    let mut args: Vec<String> = vec!["-g2012".into(), "-s".into(), format!("similera_{name}"), "-I".into(), crate::exec::fwd(&p.dir), "-o".into(), crate::exec::fwd(&o), crate::exec::fwd(&f)];
    args.extend(cfg.designs.iter().map(|x| crate::exec::fwd(x)));
    let mut text = String::new();
    // the browser knows its tools by these names (`webproto::BROWSER_TOOLS`)
    for (tool, exe, args) in [("iverilog", &tools.iverilog, args), ("vvp", &tools.vvp, vec!["-n".to_string(), crate::exec::fwd(&o)])] {
        let (r, lines, _) = crate::boardsim::watched(&mut None, tool, exe, &args, &p.dir, Some(std::time::Duration::from_secs(30)), None, None, false);
        if let Some(e) = r.error { return Err(e); }
        text = lines.into_iter().map(|l| l.0 + "\n").collect();
        if r.info.rc != Some(0) { return Err(format!("the module could not be simulated:\n{}", text.lines().take(8).collect::<Vec<_>>().join("\n"))); }
    }
    Ok(text)
}

/// The rows of the table in the three orders the module sees them: up, down, and in steps of an odd number.
fn orders(n: usize) -> [Vec<usize>; 3] { [(0..n).collect(), (0..n).rev().collect(), (0..n).map(|i| (i * 5 + 3) % n).collect()] }

pub fn run(p: &Project, module: &str, tools: &crate::bundle::Tools) -> Result<Truth, String> {
    let (ins, outs) = bits(p, module)?;
    let q = Project { top: module.into(), ..p.clone() };
    let range = |q: &crate::project::Port| if q.width > 1 || q.offset_range() { format!("[{}:{}] ", q.index_of(q.width as usize - 1), q.index_of(0)) } else { String::new() };
    let all = crate::boardsim::top_ports(&q);
    let list = |v: &[PortBit]| v.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
    let mut tb = format!("// Generated by SIMILERA: `{module}` for every input, in three orders.\n`timescale 1ns/1ps\nmodule similera_truth_table;\n");
    for q in &all { tb += &format!("  {} {}{};\n", if q.input { "reg" } else { "wire" }, range(q), q.name); }
    tb += &format!("  {module} dut ({});\n  initial begin\n", all.iter().map(|q| format!(".{0}({0})", q.name)).collect::<Vec<_>>().join(", "));
    let n = 1usize << ins.len();
    for i in orders(n).iter().flatten() {
        tb += &format!("    {{{}}} = {}'d{i}; #100 $display(\"ROW {i} %b\", {{{}}});\n", list(&ins).join(", "), ins.len(), list(&outs).join(", "));
    }
    tb += "    $finish;\n  end\nendmodule\n";
    let text = simulate(&q, tools, "truth_table", &tb)?;
    let mut rows: Vec<Option<Vec<char>>> = vec![None; n];
    let mut seen = 0;
    for l in text.lines().filter_map(|l| l.trim().strip_prefix("ROW ")) {
        let Some((i, v)) = l.split_once(' ') else { continue };
        let Some(slot) = i.parse::<usize>().ok().and_then(|i| rows.get_mut(i)) else { continue };
        let v: Vec<char> = v.trim().chars().map(|c| if c == '0' || c == '1' { c } else { 'x' }).collect();
        if v.len() != outs.len() { return Err(format!("the module gave {} of {} outputs", v.len(), outs.len())); }
        if slot.as_ref().is_some_and(|o| *o != v) {
            return Err(format!("`{module}` remembers: the same inputs gave different outputs, depending on what came before. It has a flip-flop or a latch inside; a truth table is for a module without memory."));
        }
        *slot = Some(v); seen += 1;
    }
    if seen != 3 * n { return Err(format!("the module gave {seen} of {} rows", 3 * n)); }
    Ok(Truth { module: module.into(), inputs: list(&ins), outputs: list(&outs), rows: rows.into_iter().flatten().collect() })
}

/// A product term: the inputs of `free` do not matter, the others have the value of `value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Term { pub value: usize, pub free: usize }
impl Term {
    pub fn covers(&self, i: usize) -> bool { i & !self.free == self.value }
    fn literals(&self, n: usize) -> u32 { n as u32 - self.free.count_ones() }
}

/// A sum of products with few terms for one output: `on` must be 1, `any` ('x' in the table) may be either.
pub fn simplify(n: usize, on: &[usize], any: &[usize]) -> Vec<Term> {
    use std::collections::BTreeSet;
    let mut level: BTreeSet<Term> = on.iter().chain(any).map(|v| Term { value: *v, free: 0 }).collect();
    let mut primes: Vec<Term> = vec![];
    while !level.is_empty() {
        let (mut next, mut used) = (BTreeSet::new(), BTreeSet::new());
        for t in &level {
            for b in (0..n).map(|b| 1usize << b).filter(|b| t.free & b == 0 && t.value & b == 0) {
                let o = Term { value: t.value | b, free: t.free };
                if level.contains(&o) { next.insert(Term { value: t.value, free: t.free | b }); used.insert(*t); used.insert(o); }
            }
        }
        primes.extend(level.iter().filter(|t| !used.contains(t)));
        level = next;
    }
    primes.sort_by_key(|t| (t.literals(n), t.value));
    // the fewest terms, then the fewest literals; the search stops after a number of tries and keeps the best answer found
    struct Search<'a> { n: usize, primes: &'a [Term], best: Option<Vec<Term>>, left: u32 }
    let cost = |n: usize, v: &[Term]| (v.len(), v.iter().map(|t| t.literals(n)).sum::<u32>());
    impl Search<'_> {
        fn go(&mut self, open: &[usize], chosen: &mut Vec<Term>, cost: &dyn Fn(usize, &[Term]) -> (usize, u32)) {
            if open.is_empty() { if self.best.as_ref().map_or(true, |b| cost(self.n, chosen) < cost(self.n, b)) { self.best = Some(chosen.clone()); } return; }
            if self.left == 0 && self.best.is_some() { return; }
            self.left = self.left.saturating_sub(1);
            if self.best.as_ref().is_some_and(|b| chosen.len() + 1 > b.len()) { return; }
            // the row with the fewest terms to choose from (one: the term is essential)
            let row = *open.iter().min_by_key(|r| self.primes.iter().filter(|t| t.covers(**r)).count()).unwrap();
            let mut c: Vec<Term> = self.primes.iter().copied().filter(|t| t.covers(row)).collect();
            c.sort_by_key(|t| (std::cmp::Reverse(open.iter().filter(|r| t.covers(**r)).count()), t.literals(self.n)));
            for t in c {
                let rest: Vec<usize> = open.iter().copied().filter(|r| !t.covers(*r)).collect();
                chosen.push(t); self.go(&rest, chosen, cost); chosen.pop();
            }
        }
    }
    let mut s = Search { n, primes: &primes, best: None, left: 20_000 };
    s.go(on, &mut vec![], &cost);
    let mut v = s.best.unwrap_or_default();
    v.sort_by_key(|t| (t.literals(n), std::cmp::Reverse(t.value)));
    v
}

impl Truth {
    /// The terms of output `k`; `None` when the module has too many inputs for a formula.
    pub fn terms(&self, k: usize) -> Option<Vec<Term>> {
        if self.inputs.len() > MAX_FORMULA { return None; }
        let of = |c: char| (0..self.rows.len()).filter(|i| self.rows[*i][k] == c).collect::<Vec<_>>();
        Some(simplify(self.inputs.len(), &of('1'), &of('x')))
    }
    /// The terms as a Verilog expression, `(a & ~b) | c`.
    pub fn formula(&self, t: &[Term]) -> String {
        let n = self.inputs.len();
        if t.is_empty() { return "1'b0".into(); }
        let one = |t: &Term| {
            let l: Vec<String> = (0..n).filter(|i| t.free >> (n - 1 - i) & 1 == 0).map(|i| format!("{}{}", if t.value >> (n - 1 - i) & 1 == 1 { "" } else { "~" }, self.inputs[i])).collect();
            (l.len(), if l.is_empty() { "1'b1".to_string() } else { l.join(" & ") })
        };
        t.iter().map(one).map(|(k, s)| if k > 1 && t.len() > 1 { format!("({s})") } else { s }).collect::<Vec<_>>().join(" | ")
    }
    /// The table as text, for a report.
    pub fn text(&self) -> String {
        let row = |a: Vec<String>, b: Vec<String>| {
            let f = |v: Vec<String>, h: &[String]| v.iter().zip(h).map(|(x, h)| format!("{x:>w$}", w = h.chars().count())).collect::<Vec<_>>().join(" ");
            format!("{} | {}\n", f(a, &self.inputs), f(b, &self.outputs))
        };
        let n = self.inputs.len();
        row(self.inputs.clone(), self.outputs.clone()) + &self.rows.iter().enumerate().map(|(i, r)| row((0..n).map(|b| (i >> (n - 1 - b) & 1).to_string()).collect(), r.iter().map(|c| c.to_string()).collect())).collect::<String>()
    }
    /// The map's inputs at its side and on its top (2 to 4 inputs).
    pub fn map_split(&self) -> Option<(usize, usize)> { let n = self.inputs.len(); (2..=MAX_MAP).contains(&n).then_some((n / 2, n - n / 2)) }
}
/// Gray code: the numbers of a map's rows or columns in their order (0 1 3 2).
pub fn gray(bits: usize) -> Vec<usize> { (0..1usize << bits).map(|i| i ^ i >> 1).collect() }

#[cfg(test)]
mod tests {
    use super::*;

    /// Every function of three inputs, and many of four: the formula is right, and each term is needed.
    #[test]
    fn formulas_are_right_and_no_term_is_spare() {
        for (n, step) in [(1usize, 1usize), (2, 1), (3, 1), (4, 7)] {
            let rows = 1usize << n;
            for f in (0..1usize << rows).step_by(step) {
                let on: Vec<usize> = (0..rows).filter(|i| f >> i & 1 == 1).collect();
                let t = simplify(n, &on, &[]);
                for i in 0..rows { assert_eq!(t.iter().any(|t| t.covers(i)), f >> i & 1 == 1, "n {n} f {f:b} row {i}: {t:?}"); }
                for k in 0..t.len() { assert!(on.iter().any(|i| t.iter().enumerate().all(|(j, t)| j == k || !t.covers(*i))), "n {n} f {f:b}: {t:?}"); }
            }
        }
    }

    #[test]
    fn formulas_and_maps_as_in_a_text_book() {
        let mk = |ins: &[&str], f: &dyn Fn(usize) -> char| Truth { module: "m".into(), inputs: ins.iter().map(|s| s.to_string()).collect(), outputs: vec!["y".into()], rows: (0..1 << ins.len()).map(|i| vec![f(i)]).collect() };
        let show = |t: &Truth| t.formula(&t.terms(0).unwrap());
        let maj = mk(&["a", "b", "c"], &|i| if i.count_ones() > 1 { '1' } else { '0' });
        assert_eq!(show(&maj), "(a & b) | (a & c) | (b & c)");
        assert_eq!(show(&mk(&["a", "b"], &|i| if i == 1 || i == 2 { '1' } else { '0' })), "(a & ~b) | (~a & b)");
        assert_eq!((show(&mk(&["a"], &|_| '1')), show(&mk(&["a"], &|_| '0'))), ("1'b1".into(), "1'b0".into()));
        // the codes 10 to 15 of a decimal digit never come: they make the formula shorter
        assert_eq!(show(&mk(&["d", "c", "b", "a"], &|i| if i > 9 { 'x' } else if i > 7 { '1' } else { '0' })), "d");
        assert_eq!((maj.map_split(), gray(2)), (Some((1, 2)), vec![0, 1, 3, 2]));
        assert!(maj.text().starts_with("a b c | y\n0 0 0 | 0\n") && maj.text().ends_with("1 1 1 | 1\n"), "{}", maj.text());
        // six inputs, the hardest kind of function (parity): quick, 32 terms
        let par = mk(&["a", "b", "c", "d", "e", "f"], &|i| if i.count_ones() % 2 == 1 { '1' } else { '0' });
        assert_eq!(par.terms(0).unwrap().len(), 32);
    }

    /// With the simulator: a module with a vector, one inside another, a flip-flop, a latch, and one that is too wide.
    #[test]
    fn modules_are_simulated() {
        let Ok(bd) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let tools = crate::bundle::Tools::from_bundle(std::path::Path::new(&bd));
        if !crate::fsx::is_file(&tools.iverilog) { println!("skipped: no iverilog in {bd}"); return; }
        let work = crate::plat::temp_dir().join(format!("similera-truth-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&work);
        crate::fsx::create_dir_all(&work).unwrap();
        let v = "module ha(input a, input b, output s, output c); assign s = a ^ b; assign c = a & b; endmodule\n\
                 module fa(input [1:0] x, input ci, output [1:0] y);\n  wire s, c, d;\n  ha h1(.a(x[1]), .b(x[0]), .s(s), .c(c));\n  ha h2(.a(s), .b(ci), .s(y[0]), .c(d));\n  assign y[1] = c | d;\nendmodule\n\
                 module ff(input clk, input d, output reg q); initial q = 0; always @(posedge clk) q <= d; endmodule\n\
                 module la(input en, input d, output reg q); always @* if (en) q = d; endmodule\n\
                 module wide(input [8:0] a, output y); assign y = ^a; endmodule\n\
                 module dec(input [1:0] s, output reg [2:0] y); always @* case (s) 2'd0: y = 1; 2'd1: y = 2; 2'd2: y = 4; default: y = 3'bx; endcase endmodule\n";
        crate::fsx::write(work.join("m.v"), v).unwrap();
        crate::fsx::write(work.join("similera.proj"), "name=m\npart=xc7a100tcsg324-1\ntop=fa\n").unwrap();
        let p = Project::load(&work).unwrap();
        assert_eq!(modules(&p), ["fa", "ha", "ff", "la", "wide", "dec"]);
        let t = run(&p, "fa", &tools).unwrap();
        assert_eq!((t.inputs.join(" "), t.outputs.join(" ")), ("x[1] x[0] ci".into(), "y[1] y[0]".into()));
        for (i, r) in t.rows.iter().enumerate() { assert_eq!(r.iter().collect::<String>(), format!("{:02b}", i.count_ones()), "row {i}"); }
        for m in ["ff", "la"] { let e = run(&p, m, &tools).unwrap_err(); assert!(e.contains("remembers"), "{m}: {e}"); }
        let e = run(&p, "wide", &tools).unwrap_err(); assert!(e.contains("9 input bits (512 rows)"), "{e}");
        assert!(run(&p, "nothing", &tools).unwrap_err().contains("no module"));
        let t = run(&p, "dec", &tools).unwrap();
        assert_eq!((t.rows[3].iter().collect::<String>(), t.formula(&t.terms(0).unwrap())), ("xxx".into(), "s[1]".into()));
        let _ = crate::fsx::remove_dir_all(&work);
    }
}

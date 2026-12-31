// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-08 (report 64, row W9), part A: toggle coverage of a simulation, read from its VCD. No GUI types, no new tool.
// A bit is covered when the run saw it rise (0 -> 1) and fall (1 -> 0); a bit that only rose or only fell, kept one value, or stayed x is not.
// Only the design is counted: the scopes below the testbench whose module is a design module (instance names from the sources, enums.rs),
// not the testbench's own signals, its begin blocks, Icarus' loop scopes (`$ivl_for_loop0`) or the memory words the Memory tab adds.
// What it is not: line or branch coverage (which statements ran) needs an instrumenting simulator (Verilator --coverage, part B); toggle
// coverage shows the signals a testbench never moved, which is where its checks cannot have looked.
use crate::vcd::Vcd;
use crate::value4::V4;
use std::collections::HashMap;

/// How a bit behaved in the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bit { Toggled, OnlyRose, OnlyFell, Stuck0, Stuck1, NeverKnown }

impl Bit {
    pub fn covered(self) -> bool { self == Bit::Toggled }
    pub fn label(self) -> &'static str {
        match self { Bit::Toggled => "toggled", Bit::OnlyRose => "only rose (0 -> 1)", Bit::OnlyFell => "only fell (1 -> 0)", Bit::Stuck0 => "stayed 0", Bit::Stuck1 => "stayed 1", Bit::NeverKnown => "never 0 or 1 (x or z)" }
    }
}

/// One signal of the design: its instance scope (below the testbench: `dut.u_alu`), name, bits (index 0 = least significant).
#[derive(Clone, Debug, PartialEq)]
pub struct Signal { pub scope: String, pub name: String, pub bits: Vec<Bit>, pub module: String, pub line: usize, pub file: String }

impl Signal {
    pub fn covered(&self) -> usize { self.bits.iter().filter(|b| b.covered()).count() }
    pub fn path(&self) -> String { if self.scope.is_empty() { self.name.clone() } else { format!("{}.{}", self.scope, self.name) } }
    /// `y[7], y[3:0]`-style list of the bits that are not covered, grouped by what they did.
    pub fn gaps(&self) -> Vec<(Bit, String)> {
        let mut out: Vec<(Bit, String)> = vec![];
        let w = self.bits.len();
        let mut i = 0;
        while i < w {
            let b = self.bits[i];
            if b.covered() { i += 1; continue; }
            let mut j = i;
            while j + 1 < w && self.bits[j + 1] == b { j += 1; }
            let r = if w == 1 { self.name.clone() } else if i == j { format!("{}[{i}]", self.name) } else { format!("{}[{j}:{i}]", self.name) };
            match out.iter_mut().find(|o| o.0 == b) { Some(o) => { o.1.push_str(", "); o.1.push_str(&r); } None => out.push((b, r)) }
            i = j + 1;
        }
        out
    }
}

/// The coverage of one run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coverage { pub top: String, pub signals: Vec<Signal> }

impl Coverage {
    pub fn bits(&self) -> (usize, usize) { (self.signals.iter().map(|s| s.covered()).sum(), self.signals.iter().map(|s| s.bits.len()).sum()) }
    pub fn percent(&self) -> f64 { let (c, t) = self.bits(); if t == 0 { 100.0 } else { 100.0 * c as f64 / t as f64 } }
    /// (instance scope, covered bits, bits), in scope order.
    pub fn per_instance(&self) -> Vec<(String, usize, usize)> {
        let mut m: Vec<(String, usize, usize)> = vec![];
        for s in &self.signals {
            match m.iter_mut().find(|x| x.0 == s.scope) { Some(x) => { x.1 += s.covered(); x.2 += s.bits.len(); } None => m.push((s.scope.clone(), s.covered(), s.bits.len())) }
        }
        m.sort_by(|a, b| a.0.cmp(&b.0));
        m
    }
}

/// What one bit did over the changes of a variable.
fn bit_of(ch: &[(u64, V4)], i: u8) -> Bit {
    let (mut rose, mut fell, mut seen0, mut seen1) = (false, false, false, false);
    let mut last: Option<bool> = None;
    for (_, v) in ch {
        let b = v.bit(i);
        let now = match b { crate::value4::Bit4::L => Some(false), crate::value4::Bit4::H => Some(true), _ => None };
        if let Some(n) = now {
            if n { seen1 = true } else { seen0 = true }
            if let Some(l) = last { if !l && n { rose = true; } if l && !n { fell = true; } }
            last = Some(n);
        }
    }
    match (rose, fell, seen0, seen1) {
        (true, true, _, _) => Bit::Toggled,
        (true, false, _, _) => Bit::OnlyRose,
        (false, true, _, _) => Bit::OnlyFell,
        (false, false, true, false) => Bit::Stuck0,
        (false, false, false, true) => Bit::Stuck1,
        _ => Bit::NeverKnown,
    }
}

/// The line that declares `name` in module `module` (a text search of the design files: the first line of the module that has the name as a
/// whole word after a type or direction word).
fn decl_line(texts: &[(String, String)], module: &str, name: &str) -> Option<(String, usize)> {
    let words = ["input", "output", "inout", "logic", "reg", "wire", "bit", "integer", "int"];
    for (file, text) in texts {
        let t = crate::simnet::strip_comments(text);
        let mut inside = false;
        for (i, l) in t.lines().enumerate() {
            let w: Vec<&str> = l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')).filter(|s| !s.is_empty()).collect();
            // the module line itself can declare ports (`module m(input clk, output logic [3:0] q);`)
            if w.first() == Some(&"module") { inside = w.get(1) == Some(&module); if !inside { continue; } }
            if !inside { continue; }
            if w.contains(&"endmodule") { inside = false; continue; }
            if w.iter().any(|x| words.contains(x) || x.ends_with("_t")) && w.contains(&name) { return Some((file.clone(), i + 1)); }
        }
    }
    None
}

/// The toggle coverage of `vcd`: `designs` are the design files (file name, text), `all` every source (for the instance names), `top` the
/// testbench module (the VCD's top scope).
pub fn toggle(vcd: &Vcd, designs: &[(String, String)], all: &[(String, String)], top: &str) -> Coverage {
    let texts: Vec<&str> = all.iter().map(|d| d.1.as_str()).collect();
    let info = crate::enums::scan(&texts);
    // design modules: declared in a design file
    let mut design_mods: Vec<String> = vec![];
    for (_, t) in designs {
        for l in crate::simnet::strip_comments(t).lines() {
            let w: Vec<&str> = l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|s| !s.is_empty()).collect();
            if w.first() == Some(&"module") { if let Some(m) = w.get(1) { design_mods.push(m.to_string()); } }
        }
    }
    let paths: HashMap<String, String> = info.instance_paths(top, 5000).into_iter().filter(|(_, m)| design_mods.contains(m)).collect();
    let mut cov = Coverage { top: top.to_string(), signals: vec![] };
    for (vi, v) in vcd.vars.iter().enumerate() {
        let Some(module) = paths.get(&v.scope) else { continue };
        let name = v.name.trim_start_matches('\\');
        if name.contains('[') && name.ends_with(']') && name.split('[').count() == 2 && v.name.starts_with('\\') { continue; } // a memory word
        if v.width == 0 || v.width > 64 { continue; }
        let bits: Vec<Bit> = (0..v.width.min(64) as u8).map(|i| bit_of(&vcd.ch[vi], i)).collect();
        let (file, line) = decl_line(designs, module, name).unwrap_or_default();
        let scope = v.scope.strip_prefix(top).map(|s| s.trim_start_matches('.').to_string()).unwrap_or_else(|| v.scope.clone());
        cov.signals.push(Signal { scope, name: name.to_string(), bits, module: module.clone(), line, file });
    }
    cov.signals.sort_by(|a, b| (&a.scope, &a.name).cmp(&(&b.scope, &b.name)));
    cov
}

// ------------------------------------------------------------------------------------------------------------ part B: Verilator line coverage

/// One point of Verilator's `coverage.dat`: where, what kind (`line`, `branch`, `expr`, `toggle`), Verilator's note, the instance, the count.
#[derive(Clone, Debug, PartialEq)]
pub struct Point { pub file: String, pub line: usize, pub kind: String, pub comment: String, pub hier: String, pub count: u64 }

/// Reads `coverage.dat` (format `SystemC::Coverage-3`: lines `C '<fields>' <count>`, each field a one-letter key and its value, the fields
/// separated by the bytes 0x01 and the key from the value by 0x02 [M: Verilator 5.053]). No Perl, no verilator_coverage.
pub fn parse_dat(text: &str) -> Vec<Point> {
    let mut out = vec![];
    for l in text.lines() {
        let Some(rest) = l.strip_prefix("C '") else { continue };
        let Some(q) = rest.rfind('\'') else { continue };
        let (body, count) = (&rest[..q], rest[q + 1..].trim());
        let Ok(count) = count.parse::<u64>() else { continue };
        let mut p = Point { file: String::new(), line: 0, kind: String::new(), comment: String::new(), hier: String::new(), count };
        for field in body.split('\u{1}').filter(|f| !f.is_empty()) {
            let Some((k, v)) = field.split_once('\u{2}') else { continue };
            match k {
                "f" => p.file = v.rsplit(['/', '\\']).next().unwrap_or(v).to_string(),
                "l" => p.line = v.parse().unwrap_or(0),
                "t" => p.kind = v.to_string(),
                "o" => p.comment = v.to_string(),
                "h" => p.hier = v.to_string(),
                _ => {}
            }
        }
        out.push(p);
    }
    out
}

/// The result of a line-coverage run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineCov {
    /// the points of the design (the testbench's own points left out)
    pub points: Vec<Point>,
    /// the testbench's result line, if it printed one
    pub tb_result: Option<String>,
    pub secs: f32,
    pub cached: bool,
}

impl LineCov {
    /// (hit, total) of one kind of point.
    pub fn of(&self, kind: &str) -> (usize, usize) {
        let v: Vec<&Point> = self.points.iter().filter(|p| p.kind == kind).collect();
        (v.iter().filter(|p| p.count > 0).count(), v.len())
    }
    /// The points of a kind that never ran, in file and line order.
    pub fn missed(&self, kind: &str) -> Vec<&Point> {
        let mut v: Vec<&Point> = self.points.iter().filter(|p| p.kind == kind && p.count == 0).collect();
        v.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        v
    }
}

/// N-08 part B: line, branch and expression coverage of the project's testbench with Verilator (`--timing --coverage`), when Verilator and
/// g++ are found on this PC (vlt.rs: not part of the bundle). The testbench is built once per change of the sources (cached), run in
/// `build/coverage`, and its `coverage.dat` is read; only the points of the design files are kept.
pub fn line_run(dir: &std::path::Path, tools: &crate::bundle::Tools, cancel: Option<&std::sync::atomic::AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<LineCov, String> {
    // Verilator runs in its build folder: a relative project folder would name the sources and the include folder from there
    let abs = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    let dir = abs.as_path();
    let p = crate::project::Project::load(dir)?;
    let cfg = crate::flow::Cfg::from_project(&p, tools);
    let top = cfg.sim_top.clone().ok_or("no simulation source: add a testbench")?;
    let vt = crate::vlt::find(&tools.root)?;
    let tb = cfg.sims.iter().find(|s| crate::fsx::read_to_string(s).map_or(false, |t| crate::project::module_names(&t).contains(&top))).cloned().ok_or_else(|| format!("no file declares the testbench module {top}"))?;
    let mut sources: Vec<(std::path::PathBuf, String)> = vec![];
    for s in cfg.designs.iter().chain(cfg.sims.iter()).filter(|s| **s != tb) { sources.push((s.clone(), crate::fsx::read_to_string(s).unwrap_or_default())); }
    let cache = std::env::var("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(|_| crate::fsx::temp_dir()).join("SIMILERA").join("verilator-cov");
    let b = crate::vlt::build(&vt, crate::vlt::Kind::Coverage, &cache, &tb, &top, None, &sources, dir, &mut None, cancel, log)?;
    let run_dir = cfg.build.join("coverage");
    let _ = crate::fsx::create_dir_all(&run_dir);
    let _ = crate::fsx::remove_file(run_dir.join("coverage.dat"));
    log("  Verilator: running the testbench with coverage ...");
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let l2 = lines.clone();
    let make = move |_e: bool| -> crate::exec::LineSink { let l = l2.clone(); Box::new(move |s: &str, _| l.lock().unwrap().push(s.trim_end().to_string())) };
    let env = vt.env();
    let x = crate::exec::Exec { tool: "verilator-cov", exe: &b.exe, args: &[], cwd: &run_dir, stdin: None, stdout_file: None, timeout: Some(cfg.sim_limits.timeout.unwrap_or(std::time::Duration::from_secs(600)).max(std::time::Duration::from_secs(30))), cancel, low_priority: false, env: &env };
    let r = crate::exec::run(&mut None, &x, &make);
    let dat = crate::fsx::read_to_string(run_dir.join("coverage.dat")).map_err(|_| format!("the testbench wrote no coverage.dat{}", if r.timed_out { " (it took too long and was stopped)" } else { "" }))?;
    let design_files: Vec<String> = cfg.designs.iter().filter_map(|d| d.file_name().map(|n| n.to_string_lossy().to_string())).collect();
    let points: Vec<Point> = parse_dat(&dat).into_iter().filter(|p| design_files.contains(&p.file)).collect();
    let tb_result = lines.lock().unwrap().iter().find(|l| l.contains("TB RESULT")).cloned();
    Ok(LineCov { points, tb_result, secs: b.secs, cached: b.cached })
}

/// A line-coverage run on its own thread.
pub struct LineJob { pub rx: std::sync::mpsc::Receiver<Result<LineCov, String>>, pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool> }

pub fn start_line_run(dir: std::path::PathBuf, tools: crate::bundle::Tools) -> LineJob {
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let c2 = cancel.clone();
    crate::task::spawn(move || { let r = line_run(&dir, &tools, Some(&c2), &mut |_| {}); let _ = tx.send(r); });
    LineJob { rx, cancel }
}

/// `similera-cli coverage <project-dir> [--all]`: toggle coverage of the newest simulation (the newest .vcd of the project or its build folder).
/// Exit 0, 1 when there is no simulation to read, 2 usage.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("usage: similera-cli coverage <project-dir> [--all | --lines]"); return 2 };
    let p = match crate::project::Project::load(std::path::Path::new(dir)) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 2 } };
    let dirp = std::path::Path::new(dir);
    if a.iter().any(|x| x == "--lines") {
        let Some(bundle) = crate::bundle::find(None) else { eprintln!("no tool bundle found: set SIMILERA_BUNDLE"); return 2 };
        let tools = crate::bundle::Tools::from_bundle(&bundle);
        let r = match line_run(dirp, &tools, None, &mut |l| println!("{l}")) { Ok(r) => r, Err(e) => { eprintln!("line coverage: {e}"); return 1 } };
        if let Some(t) = &r.tb_result { println!("{t}"); }
        for k in ["line", "branch", "expr"] { let (h, n) = r.of(k); println!("{k:<7} coverage: {h} of {n} points ({:.1} %)", if n == 0 { 100.0 } else { 100.0 * h as f64 / n as f64 }); }
        for k in ["line", "branch", "expr"] { for p in r.missed(k) { println!("  never {}: {}:{}  {}  ({})", if k == "line" { "run" } else { "taken" }, p.file, p.line, p.comment, p.hier); } }
        return 0;
    }
    let mut found: Vec<_> = [dirp.join("build"), dirp.to_path_buf()].iter().filter_map(|d| crate::fsx::read_dir(d).ok()).flatten().filter_map(|e| e.ok())
        // the waveform of the mapped netlist (Simulate Mapped Netlist) has the names of gates, not of the source
        .filter(|e| e.file_name() != "netlist_net.vcd" && e.file_name() != "board_net.vcd").filter(|e| e.path().extension().map_or(false, |x| x == "vcd")).collect();
    found.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    let designs: Vec<(String, String)> = p.docs.iter().filter(|d| d.kind == crate::project::Kind::Design).map(|d| (d.name.clone(), d.text.clone())).collect();
    let all: Vec<(String, String)> = p.docs.iter().map(|d| (d.name.clone(), d.text.clone())).collect();
    // the newest one that has signals of the design in it (a board run may have recorded the pins only)
    let mut pick = None;
    for f in found {
        let vcd = match crate::fsx::read_to_string(f.path()).map_err(|e| e.to_string()).and_then(|t| crate::vcd::parse(&t)) { Ok(v) => v, Err(e) => { eprintln!("{}: {e}", f.path().display()); return 1 } };
        let top = vcd.vars.iter().map(|v| v.scope.split('.').next().unwrap_or("").to_string()).next().unwrap_or_default();
        let c = toggle(&vcd, &designs, &all, &top);
        if c.bits().1 > 0 { pick = Some((f, top, c)); break; }
    }
    let Some((f, top, c)) = pick else { eprintln!("no simulation result (.vcd) with signals of the design: run Simulation first"); return 1 };
    let (cv, t) = c.bits();
    println!("toggle coverage of {} ({}): {cv} of {t} bits ({:.1} %)", top, f.file_name().to_string_lossy(), c.percent());
    for (s, a, b) in c.per_instance() { println!("  {:<28} {a:>5} / {b:<5} {:>5.1} %", if s.is_empty() { "(top of the design)" } else { &s }, if b == 0 { 100.0 } else { 100.0 * a as f64 / b as f64 }); }
    let all_rows = a.iter().any(|x| x == "--all");
    for s in c.signals.iter().filter(|s| all_rows || s.covered() < s.bits.len()) {
        let at = if s.line > 0 { format!("  ({}:{})", s.file, s.line) } else { String::new() };
        let gaps: Vec<String> = s.gaps().into_iter().map(|(b, r)| format!("{r} {}", b.label())).collect();
        println!("  {}: {}/{} bits{}{at}", s.path(), s.covered(), s.bits.len(), if gaps.is_empty() { String::new() } else { format!(": {}", gaps.join("; ")) });
    }
    0
}

#[cfg(test)]
mod tests {
    #[test]
    fn coverage_dat_points_are_read_without_perl() {
        // two points as Verilator 5.053 writes them (fields separated by 0x01, key and value by 0x02)
        let line = |f: &str, l: u32, t: &str, o: &str, h: &str, n: u64| format!("C '\u{1}f\u{2}{f}\u{1}l\u{2}{l}\u{1}n\u{2}5\u{1}t\u{2}{t}\u{1}page\u{2}v_{t}/m\u{1}o\u{2}{o}\u{1}h\u{2}{h}' {n}");
        let text = format!("# SystemC::Coverage-3\n{}\n{}\n{}\n", line("C:\\p\\mini_alu.sv", 13, "line", "case", "tb.dut.u_alu", 0), line("C:\\p\\mini_alu.sv", 12, "line", "case", "tb.dut.u_alu", 34), line("C:\\p\\mini_ctrl.sv", 36, "branch", "if", "tb.dut.u_ctrl", 3));
        let v = parse_dat(&text);
        assert_eq!(v.len(), 3);
        assert_eq!((v[0].file.as_str(), v[0].line, v[0].kind.as_str(), v[0].comment.as_str(), v[0].hier.as_str(), v[0].count), ("mini_alu.sv", 13, "line", "case", "tb.dut.u_alu", 0));
        let r = LineCov { points: v, ..Default::default() };
        assert_eq!(r.of("line"), (1, 2));
        assert_eq!(r.missed("line").iter().map(|p| p.line).collect::<Vec<_>>(), vec![13]);
        assert_eq!(r.of("branch"), (1, 1));
    }

    use super::*;

    const VCD: &str = "$timescale 1ns $end\n$scope module tb $end\n$var wire 1 ! clk $end\n$scope module dut $end\n$var reg 4 \" q [3:0] $end\n$var wire 1 # en $end\n$var reg 1 $ s $end\n$scope begin blk $end\n$var integer 32 % i $end\n$upscope $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\nb0000 \"\nx#\n0$\n#5\n1!\nb0001 \"\n1#\n#10\n0!\nb0010 \"\n#15\nb0000 \"\n";
    const DUT: &str = "module m(input clk, input en, output logic [3:0] q);\n  logic s;\n  always_ff @(posedge clk) q <= q + 1;\nendmodule\n";
    const TB: &str = "module tb; logic clk; m dut(.clk(clk), .en(1'b1), .q()); endmodule\n";

    #[test]
    fn bits_that_rose_and_fell_are_covered_and_the_rest_named() {
        let v = crate::vcd::parse(VCD).unwrap();
        let d = vec![("m.sv".to_string(), DUT.to_string())];
        let all = vec![("m.sv".to_string(), DUT.to_string()), ("tb.sv".to_string(), TB.to_string())];
        let c = toggle(&v, &d, &all, "tb");
        assert_eq!(c.signals.iter().map(|s| s.path()).collect::<Vec<_>>(), vec!["dut.en", "dut.q", "dut.s"], "the testbench's clk and the begin block's i are not counted");
        let q = c.signals.iter().find(|s| s.name == "q").unwrap();
        assert_eq!(q.bits, vec![Bit::Toggled, Bit::Toggled, Bit::Stuck0, Bit::Stuck0]);
        assert_eq!(q.gaps(), vec![(Bit::Stuck0, "q[3:2]".to_string())]);
        assert_eq!((q.file.as_str(), q.line), ("m.sv", 1));
        let en = c.signals.iter().find(|s| s.name == "en").unwrap();
        assert_eq!(en.bits, vec![Bit::Stuck1], "x then 1: it never fell or rose from a known value");
        let s = c.signals.iter().find(|s| s.name == "s").unwrap();
        assert_eq!((s.bits[0], s.line), (Bit::Stuck0, 2));
        assert_eq!(c.bits(), (2, 6));
        assert_eq!(c.per_instance(), vec![("dut".to_string(), 2, 6)]);
    }
}

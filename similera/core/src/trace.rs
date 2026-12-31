// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-01 (report 64 section 9, row W7 and section 6; probe and the author's answers in docs/research/measurements/v2-next/n01-probe.md): "debug
// backwards" from the recorded waveform. Asked why a design signal has its value at a time, it answers with ONE step (author 2026-12-10): the
// source line whose assignment set the value, the decisions (if conditions, case items) that led there, and the right-hand-side signals with their
// values at that time. The student then asks about one of those signals.
// How: the RTL netlist of the simulated module (Yosys: the flow's read lines, `hierarchy`, `proc`, `flatten`, `opt_clean`, with the testbench's
// design module as top; the Schematic step's script otherwise) gives the driver of every net bit and the source range of every cell. From the
// driver the walk goes back through `$mux` and `$pmux` cells, taking the input their select had at that time (an internal select is computed
// from the VCD's signals by a small 4-state evaluator), to the first cell that is not a multiplexer (an operator: its own line) or to a named
// signal or a constant (then the line is the assignment to the target inside the chosen branch, found in the source text: approximate). A
// register is followed through its D input with the values just before its clock edge. Signals the testbench drives end the trace with "set by
// the testbench": Yosys cannot read a testbench (probe section 3a), and no line is guessed (author 2026-12-10).
// No GUI types: used by the GUI's Cause panel and by `similera-cli why`.
use crate::fsx::PathExt as _;
use crate::schem::{self, Bit, Dir, Module, C0, C1, CZ};
use crate::value4::{Bit4, V4};
use crate::vcd::Vcd;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ------------------------------------------------------------------------------------------------------------------ the debug netlist

/// The flat RTL netlist of one design module, indexed for the walk.
pub struct DebugNet {
    pub module: String,
    pub m: Module,
    /// bit -> (cell, output connection, offset in it)
    drv: HashMap<Bit, (usize, usize, usize)>,
    /// bit -> every visible name that holds it, (name, index), the best first (fewest dots, then shortest)
    names: HashMap<Bit, Vec<(String, usize)>>,
    /// bits of the module's input ports: the testbench drives them
    inputs: HashSet<Bit>,
    /// the raw `src` attribute of each cell (by cell index): `read_verilog` marks a case item's comparison with a single position (`4.23-4.23`)
    raw_src: Vec<String>,
}

impl DebugNet {
    /// `raw`: cell name -> its `src` attribute as Yosys wrote it (empty when not known).
    pub fn with_raw(module: &str, m: Module, raw: &HashMap<String, String>) -> DebugNet {
        let mut d = DebugNet::new(module, m);
        d.raw_src = d.m.cells.iter().map(|c| raw.get(&c.name).cloned().unwrap_or_default()).collect();
        d
    }

    pub fn new(module: &str, m: Module) -> DebugNet {
        let mut drv = HashMap::new();
        for (ci, c) in m.cells.iter().enumerate() {
            for (pi, p) in c.conns.iter().enumerate() {
                if p.dir == Dir::Out { for (o, b) in p.bits.iter().enumerate() { if *b >= 0 { drv.insert(*b, (ci, pi, o)); } } }
            }
        }
        let mut names: HashMap<Bit, Vec<(String, usize)>> = HashMap::new();
        for (n, bits) in &m.netnames { for (i, b) in bits.iter().enumerate() { if *b >= 0 { names.entry(*b).or_default().push((n.clone(), i)); } } }
        for v in names.values_mut() { v.sort_by_key(|(n, _)| (n.matches('.').count(), n.len(), n.clone())); }
        let inputs = m.ports.iter().filter(|p| p.dir != Dir::Out).flat_map(|p| p.bits.iter().copied()).filter(|b| *b >= 0).collect();
        let raw_src = vec![String::new(); m.cells.len()];
        DebugNet { module: module.to_string(), m, drv, names, inputs, raw_src }
    }

    /// Is the first source range of cell `ci` a single position (`file:4.23-4.23` or `file:4.23`)?
    fn src_is_point(&self, ci: usize) -> bool {
        let Some(first) = self.raw_src.get(ci).and_then(|s| s.split('|').next()) else { return false };
        let Some((_, range)) = first.rsplit_once(':') else { return false };
        match range.split_once('-') { Some((a, b)) => a == b, None => !range.is_empty() }
    }
}

/// Cell name -> `src` of module `module` in a Yosys JSON.
fn raw_srcs(text: &str, module: &str) -> HashMap<String, String> {
    let v: serde_json::Value = serde_json::from_str(text).unwrap_or(serde_json::Value::Null);
    let mods = v.get("modules").and_then(|m| m.as_object());
    let m = mods.and_then(|ms| ms.get(module).or_else(|| ms.get(&format!("\\{module}"))));
    m.and_then(|m| m.get("cells")).and_then(|c| c.as_object()).map(|cs| cs.iter().filter_map(|(n, c)| c.pointer("/attributes/src").and_then(|s| s.as_str()).map(|s| (n.clone(), s.to_string()))).collect()).unwrap_or_default()
}

fn qp(p: &Path) -> String { let s = crate::exec::fwd(p); if s.contains(' ') { format!("\"{s}\"") } else { s } }

/// The Yosys script of the debug netlist: the flow's read lines with `module` as top; `flatten` makes a plain-Verilog design (read_verilog keeps
/// the hierarchy) as flat as `read_slang` makes it.
pub fn script(dir: &Path, designs: &[PathBuf], module: &str, json: &Path) -> String {
    format!("{}\nhierarchy -top {module}\nproc\nflatten\nopt_clean\nwrite_json {}\n", crate::pack::read_sources(dir, designs, module), qp(json))
}

fn cache_key(designs: &[PathBuf], module: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    module.hash(&mut h);
    for d in designs { d.hash(&mut h); crate::fsx::read(d).unwrap_or_default().hash(&mut h); }
    format!("{:016x}", h.finish())
}

/// The debug netlist of `module` of the project in `dir`: `build/debug-<module>.json`, made again only when a design file changed.
pub fn load(dir: &Path, tools: &crate::bundle::Tools, module: &str, cancel: Option<&AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<DebugNet, String> {
    let proj = crate::project::Project::load(dir)?;
    let cfg = crate::flow::Cfg::from_project(&proj, tools);
    if cfg.designs.is_empty() { return Err("the project has no design file".into()); }
    let docs: Vec<String> = proj.docs.iter().filter(|d| d.kind == crate::project::Kind::Design).map(|d| d.name.clone()).collect();
    let _ = crate::fsx::create_dir_all(&cfg.build);
    let safe: String = module.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    let json = cfg.build.join(format!("debug-{safe}.json"));
    let keyf = cfg.build.join(format!("debug-{safe}.key"));
    let k = cache_key(&cfg.designs, module);
    let fresh = json.fs_is_file() && crate::fsx::read_to_string(&keyf).map_or(false, |s| s.trim() == k);
    if !fresh {
        let ys = cfg.build.join(format!("debug-{safe}.ys"));
        let _ = crate::fsx::remove_file(&json);
        let _ = crate::fsx::remove_file(&keyf);
        crate::fsx::write(&ys, script(&cfg.dir, &cfg.designs, module, &json)).map_err(|e| format!("cannot write {}: {e}", ys.display()))?;
        log(&format!("Debug netlist: Yosys reads {} design file(s) with {module} as top ...", cfg.designs.len()));
        let buf: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec![]));
        let make = { let b = buf.clone(); move |_e: bool| -> crate::exec::LineSink { let b = b.clone(); Box::new(move |t: &str, _| b.lock().unwrap().push(t.trim_end().to_string())) } };
        let args = vec![ys.display().to_string()];
        let x = crate::exec::Exec { tool: "yosys", exe: &tools.yosys, args: &args, cwd: &cfg.dir, stdin: None, stdout_file: None, timeout: Some(Duration::from_secs(180)), cancel, low_priority: false, env: &[] };
        let r = crate::exec::run(&mut None, &x, &make);
        if !r.started { return Err(r.error.unwrap_or_else(|| "yosys did not start".into())); }
        if !r.info.ok {
            let first = buf.lock().unwrap().iter().find(|l| l.contains("ERROR")).cloned().unwrap_or_else(|| "yosys stopped with an error".into());
            return Err(format!("the debug netlist could not be made: {first}"));
        }
        let _ = crate::fsx::write(&keyf, &k);
    }
    let text = crate::fsx::read_to_string(&json).map_err(|e| format!("{}: {e}", json.display()))?;
    let nl = schem::parse_netlist(&text, &docs)?;
    let m = nl.module(module).or_else(|| nl.top(module)).cloned().ok_or_else(|| format!("the debug netlist has no module {module}"))?;
    let raw = raw_srcs(&text, &m.name);
    Ok(DebugNet::with_raw(module, m, &raw))
}

// ------------------------------------------------------------------------------------------------------------------ VCD scopes and nets

/// The instances of design modules directly below the testbench `tb`: (VCD scope, module). `all` are the texts of every source, `design_mods` the
/// modules declared in design files.
pub fn duts(all: &[&str], design_mods: &[String], tb: &str) -> Vec<(String, String)> {
    let info = crate::enums::scan(all);
    let depth = tb.matches('.').count() + 1;
    info.instance_paths(tb, 5000).into_iter().filter(|(p, m)| p.matches('.').count() == depth && design_mods.contains(m)).collect()
}

/// The net of a VCD variable below the instance scope `dut`: `acc`, `u_alu.y`; None when the variable is not below it.
pub fn net_in(var: &crate::vcd::Var, dut: &str) -> Option<String> {
    let name = var.name.trim_start_matches('\\');
    if var.scope == dut { return Some(name.to_string()); }
    var.scope.strip_prefix(&format!("{dut}.")).map(|rest| format!("{rest}.{name}"))
}

/// What a trace needs besides the netlist: the VCD, the instance scope of the module, the design sources.
pub struct Ctx<'a> {
    pub dn: &'a DebugNet,
    pub vcd: &'a Vcd,
    /// VCD scope of the instance the netlist describes (`tb_mini_cpu.dut`)
    pub dut: String,
    /// the testbench file (as the project names it), for "set by the testbench"
    pub tb_file: Option<String>,
    /// design file name (as the project names it) -> text
    texts: HashMap<String, String>,
    /// net name -> VCD variable
    vars: HashMap<String, usize>,
    /// instance prefix relative to the netlist's top (`""`, `u_alu`) -> module
    inst_mods: HashMap<String, String>,
    /// module -> design file
    mod_file: HashMap<String, String>,
    /// the testbench's text: a testbench signal connected to an output of the design is traced into the design
    tb_text: Option<String>,
}

impl<'a> Ctx<'a> {
    /// `designs`: (file name as the project names it, text) of the design files.
    pub fn new(dn: &'a DebugNet, vcd: &'a Vcd, dut: &str, designs: &[(String, String)], tb_file: Option<String>) -> Ctx<'a> {
        let mut vars = HashMap::new();
        for (i, v) in vcd.vars.iter().enumerate() { if let Some(n) = net_in(v, dut) { vars.entry(n).or_insert(i); } }
        let texts: HashMap<String, String> = designs.iter().cloned().collect();
        let mut mod_file = HashMap::new();
        for (f, t) in designs { for m in crate::project::module_names(t) { mod_file.entry(m).or_insert_with(|| f.clone()); } }
        let all: Vec<&str> = designs.iter().map(|d| d.1.as_str()).collect();
        let mut inst_mods = HashMap::new();
        for (p, m) in crate::enums::scan(&all).instance_paths(&dn.module, 5000) {
            let rel = if p == dn.module { String::new() } else { p.strip_prefix(&format!("{}.", dn.module)).unwrap_or(&p).to_string() };
            inst_mods.insert(rel, m);
        }
        Ctx { dn, vcd, dut: dut.to_string(), tb_file, texts, vars, inst_mods, mod_file, tb_text: None }
    }

    /// The testbench's source text (see `tb_port`).
    pub fn with_tb_text(mut self, text: Option<String>) -> Self { self.tb_text = text; self }

    /// The port of the design instance that testbench signal `name` is connected to: `.acc(acc)` in `mini_cpu dut (...)` gives `acc`.
    fn tb_port(&self, name: &str) -> Option<String> {
        let t = crate::simnet::strip_comments(self.tb_text.as_ref()?);
        let inst = self.dut.rsplit('.').next()?;
        let b = t.as_bytes();
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'$';
        let mut from = 0;
        while let Some(p) = t[from..].find(inst) {
            let s = from + p;
            let e = s + inst.len();
            from = e;
            if (s > 0 && word(b[s - 1])) || (e < b.len() && word(b[e])) { continue; }
            let rest = t[e..].trim_start();
            if !rest.starts_with('(') { continue; }
            // the connection list, up to its matching parenthesis
            let open = t.len() - rest.len();
            let mut depth = 0i32;
            let mut close = None;
            for (i, c) in t[open..].char_indices() { match c { '(' => depth += 1, ')' => { depth -= 1; if depth == 0 { close = Some(open + i); break; } } _ => {} } }
            let list = &t[open + 1..close?];
            for part in list.split(',') {
                let part = part.trim();
                let Some(r) = part.strip_prefix('.') else { continue };
                let Some((port, conn)) = r.split_once('(') else { continue };
                if conn.trim_end_matches(')').trim() == name { return Some(port.trim().to_string()); }
            }
            return None;
        }
        None
    }

    fn ns(&self, u: u64) -> f64 { u as f64 * self.vcd.ps_per_unit / 1000.0 }

    /// The design file of the module that holds net `net` (`u_alu.y` -> the file of mini_alu).
    fn file_of_net(&self, net: &str) -> Option<&String> {
        let inst = net.rsplit_once('.').map(|(a, _)| a).unwrap_or("");
        self.inst_mods.get(inst).and_then(|m| self.mod_file.get(m))
    }

    fn line_text(&self, file: &str, line: u32) -> String {
        self.texts.get(file).and_then(|t| t.lines().nth(line.saturating_sub(1) as usize)).map(|l| l.trim().to_string()).unwrap_or_default()
    }

    /// The first line in `a..=z` of `file` that assigns one of `locals` (`x <= …`, `x = …`, `x[3] <= …`), comments left out.
    fn find_assign(&self, file: &str, a: u32, z: u32, locals: &[String]) -> Option<u32> {
        let t = self.texts.get(file)?;
        for (i, l) in t.lines().enumerate().skip(a.saturating_sub(1) as usize).take((z.max(a) - a.max(1) + 1) as usize) {
            let l = l.split("//").next().unwrap_or("");
            if locals.iter().any(|n| assigns(l, n)) { return Some(i as u32 + 1); }
        }
        None
    }

    fn find_word(&self, file: &str, a: u32, z: u32, word: &str) -> Option<u32> {
        let t = self.texts.get(file)?;
        for (i, l) in t.lines().enumerate().skip(a.saturating_sub(1) as usize).take((z.max(a) - a.max(1) + 1) as usize) {
            let l = l.split("//").next().unwrap_or("");
            if words(l).any(|w| w == word) { return Some(i as u32 + 1); }
        }
        None
    }

    /// The first line after `line` of `file` with code on it (not blank, not only a comment).
    fn next_code_line(&self, file: &str, line: u32) -> Option<u32> {
        let t = self.texts.get(file)?;
        t.lines().enumerate().skip(line as usize).find(|(_, l)| !l.split("//").next().unwrap_or("").trim().is_empty()).map(|(i, _)| i as u32 + 1)
    }

    /// `assign <local> =` in `file`: its line.
    fn continuous_assign(&self, file: &str, local: &str) -> Option<u32> {
        let t = self.texts.get(file)?;
        t.lines().position(|l| { let l = l.split("//").next().unwrap_or(""); let w: Vec<&str> = words(l).collect(); w.windows(2).any(|p| p[0] == "assign" && p[1] == local) && assigns(l, local) }).map(|i| i as u32 + 1)
    }
}

fn words(l: &str) -> impl Iterator<Item = &str> { l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')).filter(|s| !s.is_empty()) }

/// Does line `l` assign `name` (`name <=`, `name =`, `name[..] <=`; not `==`, not a part of a longer name)?
fn assigns(l: &str, name: &str) -> bool {
    let b = l.as_bytes();
    let mut from = 0;
    while let Some(p) = l[from..].find(name) {
        let s = from + p;
        let e = s + name.len();
        from = e;
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c == b'.';
        if (s > 0 && word(b[s - 1])) || (e < b.len() && word(b[e])) { continue; }
        let mut r = l[e..].trim_start();
        if r.starts_with('[') { if let Some(c) = r.find(']') { r = r[c + 1..].trim_start(); } }
        if (r.starts_with("<=") || r.starts_with('=')) && !r.starts_with("==") { return true; }
    }
    false
}

// ------------------------------------------------------------------------------------------------------------------ 4-state evaluation

fn inv(b: Bit4) -> Bit4 { match b { Bit4::L => Bit4::H, Bit4::H => Bit4::L, _ => Bit4::X } }
fn and(p: Bit4, q: Bit4) -> Bit4 { if p == Bit4::L || q == Bit4::L { Bit4::L } else if p == Bit4::H && q == Bit4::H { Bit4::H } else { Bit4::X } }
fn or(p: Bit4, q: Bit4) -> Bit4 { if p == Bit4::H || q == Bit4::H { Bit4::H } else if p == Bit4::L && q == Bit4::L { Bit4::L } else { Bit4::X } }
fn known(b: Bit4) -> bool { matches!(b, Bit4::L | Bit4::H) }
fn xor(p: Bit4, q: Bit4) -> Bit4 { if known(p) && known(q) { if p != q { Bit4::H } else { Bit4::L } } else { Bit4::X } }
fn red_or(v: &[Bit4]) -> Bit4 { v.iter().fold(Bit4::L, |a, b| or(a, *b)) }
fn red_and(v: &[Bit4]) -> Bit4 { v.iter().fold(Bit4::H, |a, b| and(a, *b)) }
fn red_xor(v: &[Bit4]) -> Bit4 { v.iter().fold(Bit4::L, |a, b| xor(a, *b)) }
fn bool_bits(b: Bit4, w: usize) -> Vec<Bit4> { let mut v = vec![Bit4::L; w.max(1)]; v[0] = b; v.truncate(w.max(1)); v }

/// `v` cut or extended to `w` bits (sign or zero extension).
fn fit(mut v: Vec<Bit4>, w: usize, signed: bool) -> Vec<Bit4> {
    let fill = if signed { v.last().copied().unwrap_or(Bit4::L) } else { Bit4::L };
    v.resize(w, fill);
    v
}

fn num(v: &[Bit4], signed: bool) -> Option<i128> {
    if v.len() > 64 || v.iter().any(|b| !known(*b)) { return None; }
    let mut n: i128 = 0;
    for (i, b) in v.iter().enumerate() { if *b == Bit4::H { n |= 1i128 << i; } }
    if signed && v.last() == Some(&Bit4::H) { n -= 1i128 << v.len(); }
    Some(n)
}

fn from_num(n: i128, w: usize) -> Vec<Bit4> { (0..w).map(|i| if i < 127 && (n >> i) & 1 == 1 { Bit4::H } else if i >= 127 && n < 0 { Bit4::H } else { Bit4::L }).collect() }

struct Ev<'c, 'a> {
    cx: &'c Ctx<'a>,
    t_ns: f64,
    memo: HashMap<Bit, Bit4>,
    cells: HashMap<(usize, usize), Vec<Bit4>>,
    busy: HashSet<usize>,
}

impl<'c, 'a> Ev<'c, 'a> {
    fn new(cx: &'c Ctx<'a>, t_ns: f64) -> Self { Ev { cx, t_ns, memo: HashMap::new(), cells: HashMap::new(), busy: HashSet::new() } }

    fn bit(&mut self, b: Bit) -> Bit4 {
        match b { C0 => return Bit4::L, C1 => return Bit4::H, CZ => return Bit4::Z, x if x < 0 => return Bit4::X, _ => {} }
        if let Some(v) = self.memo.get(&b) { return *v; }
        let dn = self.cx.dn;
        let mut out = None;
        if let Some(ns) = dn.names.get(&b) {
            for (n, i) in ns { if let Some(&vi) = self.cx.vars.get(n) { if *i < 64 { out = Some(self.cx.vcd.value_at(vi, self.t_ns).bit(*i as u8)); break; } } }
        }
        let v = match out {
            Some(v) => v,
            None => match dn.drv.get(&b).copied() { Some((ci, pi, o)) => self.cell(ci, pi).get(o).copied().unwrap_or(Bit4::X), None => Bit4::X },
        };
        self.memo.insert(b, v);
        v
    }

    fn bits(&mut self, bits: &[Bit]) -> Vec<Bit4> { bits.iter().map(|b| self.bit(*b)).collect() }

    fn port(&mut self, ci: usize, name: &str) -> Vec<Bit4> {
        let dn: &'a DebugNet = self.cx.dn;
        let bits: &[Bit] = dn.m.cells[ci].conns.iter().find(|c| c.port == name).map(|c| c.bits.as_slice()).unwrap_or(&[]);
        self.bits(bits)
    }

    fn cell(&mut self, ci: usize, pi: usize) -> Vec<Bit4> {
        if let Some(v) = self.cells.get(&(ci, pi)) { return v.clone(); }
        let w = self.cx.dn.m.cells[ci].conns[pi].bits.len();
        if !self.busy.insert(ci) { return vec![Bit4::X; w]; } // a combinational loop
        let v = self.eval(ci, pi, w);
        self.busy.remove(&ci);
        self.cells.insert((ci, pi), v.clone());
        v
    }

    /// The value of output connection `pi` of cell `ci` (width `w`); X for a cell type it does not know (registers, memories).
    fn eval(&mut self, ci: usize, pi: usize, w: usize) -> Vec<Bit4> {
        let dn: &'a DebugNet = self.cx.dn;
        let c = &dn.m.cells[ci];
        let x = vec![Bit4::X; w];
        if c.conns[pi].port != "Y" { return x; }
        let signed = |k: &str| c.params.get(k).map_or(false, |s| s.contains('1'));
        let (sa, sb) = (signed("A_SIGNED"), signed("B_SIGNED"));
        let ty = c.ty.as_str();
        let a = self.port(ci, "A");
        match ty {
            "$mux" => {
                let b = self.port(ci, "B");
                match self.port(ci, "S").first() {
                    Some(Bit4::L) => fit(a, w, false),
                    Some(Bit4::H) => fit(b, w, false),
                    _ => a.iter().zip(b.iter()).map(|(p, q)| if p == q && known(*p) { *p } else { Bit4::X }).collect(),
                }
            }
            "$pmux" => {
                let (b, s) = (self.port(ci, "B"), self.port(ci, "S"));
                if s.iter().any(|v| !known(*v)) { return x; }
                let ones: Vec<usize> = s.iter().enumerate().filter(|(_, v)| **v == Bit4::H).map(|(i, _)| i).collect();
                match ones.len() { 0 => fit(a, w, false), 1 => b.get(ones[0] * w..(ones[0] + 1) * w).map(|s| s.to_vec()).unwrap_or(x), _ => x }
            }
            "$not" => fit(a, w, sa).into_iter().map(inv).collect(),
            "$pos" => fit(a, w, sa),
            "$and" | "$or" | "$xor" | "$xnor" => {
                let b = fit(self.port(ci, "B"), w, sb);
                fit(a, w, sa).into_iter().zip(b).map(|(p, q)| match ty { "$and" => and(p, q), "$or" => or(p, q), "$xor" => xor(p, q), _ => inv(xor(p, q)) }).collect()
            }
            "$reduce_and" => bool_bits(red_and(&a), w),
            "$reduce_or" | "$reduce_bool" => bool_bits(red_or(&a), w),
            "$reduce_xor" => bool_bits(red_xor(&a), w),
            "$reduce_xnor" => bool_bits(inv(red_xor(&a)), w),
            "$logic_not" => bool_bits(inv(red_or(&a)), w),
            "$logic_and" | "$logic_or" => {
                let b = self.port(ci, "B");
                bool_bits(if ty == "$logic_and" { and(red_or(&a), red_or(&b)) } else { or(red_or(&a), red_or(&b)) }, w)
            }
            "$eq" | "$ne" | "$eqx" | "$nex" => {
                let b = self.port(ci, "B");
                let n = a.len().max(b.len());
                let (a, b) = (fit(a, n, sa && sb), fit(b, n, sa && sb));
                let r = if ty == "$eqx" || ty == "$nex" {
                    if a == b { Bit4::H } else { Bit4::L }
                } else if a.iter().zip(b.iter()).any(|(p, q)| known(*p) && known(*q) && p != q) { Bit4::L }
                else if a.iter().chain(b.iter()).any(|p| !known(*p)) { Bit4::X } else { Bit4::H };
                bool_bits(if ty == "$ne" || ty == "$nex" { if known(r) { inv(r) } else { r } } else { r }, w)
            }
            "$lt" | "$le" | "$gt" | "$ge" | "$add" | "$sub" | "$mul" | "$div" | "$mod" | "$neg" | "$shl" | "$shr" | "$sshl" | "$sshr" => {
                let both = sa && sb;
                let b = self.port(ci, "B");
                let Some(na) = num(&a, if ty == "$neg" { sa } else if matches!(ty, "$shl" | "$shr" | "$sshl" | "$sshr") { sa } else { both }) else { return x };
                let nb = if ty == "$neg" { Some(0) } else if matches!(ty, "$shl" | "$shr" | "$sshl" | "$sshr") { num(&b, false) } else { num(&b, both) };
                let Some(nb) = nb else { return x };
                let ua = num(&a, false).unwrap_or(0);
                let r: Option<i128> = match ty {
                    "$lt" => Some((na < nb) as i128), "$le" => Some((na <= nb) as i128), "$gt" => Some((na > nb) as i128), "$ge" => Some((na >= nb) as i128),
                    "$add" => na.checked_add(nb), "$sub" => na.checked_sub(nb), "$mul" => na.checked_mul(nb),
                    "$div" => if nb == 0 { None } else { Some(na / nb) }, "$mod" => if nb == 0 { None } else { Some(na % nb) },
                    "$neg" => Some(-na),
                    "$shl" | "$sshl" => if nb >= 120 { Some(0) } else { Some(na << nb) },
                    "$shr" => if nb >= 120 { Some(0) } else { Some(ua >> nb) },
                    _ /* $sshr */ => if nb >= 120 { Some(if na < 0 { -1 } else { 0 }) } else { Some(if sa { na >> nb } else { ua >> nb }) },
                };
                r.map(|r| from_num(r, w)).unwrap_or(x)
            }
            _ => x,
        }
    }
}

fn v4_of(bits: &[Bit4]) -> V4 { V4::from_bits(&bits[..bits.len().min(64)]) }

fn is_ff(ty: &str) -> bool { ty.starts_with('$') && (ty.contains("dff") || ty.contains("dlatch")) }

// ------------------------------------------------------------------------------------------------------------------ labels of bit vectors

/// `acc`, `acc[6:0]`, `{4'b0000, ir[3:0]}`: the bits (LSB first) named by the best name of each bit that is not in `exclude`.
fn label(dn: &DebugNet, bits: &[Bit], exclude: &[String]) -> (String, Option<String>) {
    #[derive(PartialEq)]
    enum P { N(String, usize), K(char) }
    let piece = |b: Bit| -> P {
        match b { C0 => P::K('0'), C1 => P::K('1'), CZ => P::K('z'), x if x < 0 => P::K('x'), _ => {
            match dn.names.get(&b).and_then(|v| v.iter().find(|(n, _)| !exclude.contains(n))) { Some((n, i)) => P::N(n.clone(), *i), None => P::K('?') }
        } }
    };
    let ps: Vec<P> = bits.iter().map(|b| piece(*b)).collect();
    let mut groups: Vec<String> = vec![];
    let mut whole: Option<String> = None;
    let mut i = ps.len();
    while i > 0 {
        let j = i - 1;
        match &ps[j] {
            P::K(_) => {
                let mut k = j;
                while k > 0 && matches!(ps[k - 1], P::K(_)) { k -= 1; }
                let s: String = (k..=j).rev().map(|t| if let P::K(c) = ps[t] { c } else { '?' }).collect();
                groups.push(format!("{}'b{s}", j - k + 1));
                i = k;
            }
            P::N(n, hi) => {
                let mut k = j;
                while k > 0 && matches!(&ps[k - 1], P::N(m, x) if m == n && x + 1 == match &ps[k] { P::N(_, y) => *y, _ => 0 }) { k -= 1; }
                let lo = if let P::N(_, x) = &ps[k] { *x } else { 0 };
                let w = dn.m.netnames.get(n).map_or(0, |v| v.len());
                if *hi + 1 == w && lo == 0 && j - k + 1 == w {
                    groups.push(n.clone());
                    if ps.len() == w { whole = Some(n.clone()); }
                } else if *hi == lo { groups.push(format!("{n}[{hi}]")); } else { groups.push(format!("{n}[{hi}:{lo}]")); }
                i = k;
            }
        }
    }
    if groups.len() == 1 { (groups.remove(0), whole) } else { (format!("{{{}}}", groups.join(", ")), None) }
}

// ------------------------------------------------------------------------------------------------------------------ one step back

#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// an assignment in the design: `file` and `line` of the step hold it
    Statement,
    /// a value the testbench sets (a signal of the testbench, or an input of the design)
    Testbench,
    /// a constant that no statement sets
    Constant,
    /// nothing drives the signal
    Undriven,
    /// the walk could not go on: why
    Unknown(String),
}

/// A condition the walk passed: the line of an `if` or a case item, and what it decided.
#[derive(Clone, Debug, PartialEq)]
pub struct Decision { pub file: String, pub line: u32, pub text: String, pub outcome: String }

/// A right-hand-side signal of the statement, with its value at the time the statement used it.
#[derive(Clone, Debug, PartialEq)]
pub struct Input { pub label: String, pub width: usize, pub value: V4, /** the VCD variable of the whole signal: the next "why?" starts there */ pub var: Option<usize> }

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// the asked VCD variable and its full path
    pub var: usize,
    pub path: String,
    pub t_ns: f64,
    /// the value at `t_ns` and the time it was set (the last change at or before `t_ns`; None: no change yet)
    pub value: V4,
    pub width: u32,
    pub changed_ns: Option<f64>,
    /// the time the inputs and conditions are read at (just before the clock edge for a register)
    pub read_ns: f64,
    /// the bit that was followed (the lowest bit that changed)
    pub bit: usize,
    /// the `always` block of the register (file, line), when the signal is a register
    pub register: Option<(String, u32)>,
    pub end: End,
    pub file: String,
    pub line: u32,
    pub text: String,
    pub decisions: Vec<Decision>,
    pub inputs: Vec<Input>,
    pub notes: Vec<String>,
}

/// Why VCD variable `var` has its value at `t_ns`: one step back.
pub fn why(cx: &Ctx, var: usize, t_ns: f64) -> Step {
    let v = &cx.vcd.vars[var];
    let ch = &cx.vcd.ch[var];
    let units = ((t_ns * 1000.0 / cx.vcd.ps_per_unit) + 1e-6).floor().max(0.0) as u64;
    let k = ch.partition_point(|c| c.0 <= units);
    let changed = if k > 0 { Some(ch[k - 1].0) } else { None };
    let mut st = Step {
        var, path: if v.scope.is_empty() { v.name.clone() } else { format!("{}.{}", v.scope, v.name) }, t_ns, value: cx.vcd.value_at(var, t_ns), width: v.width,
        changed_ns: changed.map(|u| cx.ns(u)), read_ns: changed.map(|u| cx.ns(u)).unwrap_or(t_ns), bit: 0, register: None,
        end: End::Unknown(String::new()), file: String::new(), line: 0, text: String::new(), decisions: vec![], inputs: vec![], notes: vec![],
    };
    if k >= 2 { let (p, q) = (ch[k - 2].1, ch[k - 1].1); if let Some(i) = (0..v.width.min(64) as u8).find(|i| p.bit(*i) != q.bit(*i)) { st.bit = i as usize; } }
    // a testbench signal connected to an output of the design (`.acc(acc)`) is the design's port
    let tb_scope = cx.dut.rsplit_once('.').map(|(a, _)| a).unwrap_or("");
    let via_port = if net_in(v, &cx.dut).is_none() && v.scope == tb_scope {
        cx.tb_port(&v.name).filter(|p| cx.dn.m.ports.iter().any(|q| q.name == *p && q.dir != Dir::In))
    } else { None };
    if let Some(p) = &via_port { st.notes.push(format!("`{}` of the testbench is connected to the output `{p}` of {}: the design sets it.", v.name, cx.dut.rsplit('.').next().unwrap_or(""))); }
    let Some(net) = net_in(v, &cx.dut).or(via_port) else {
        st.end = End::Testbench;
        st.file = cx.tb_file.clone().unwrap_or_default();
        st.notes.push("This signal belongs to the testbench, not to the design: the testbench sets it.".into());
        return st;
    };
    let Some(bits) = cx.dn.m.netnames.get(&net) else {
        st.end = End::Unknown(format!("`{net}` is not in the design netlist (Yosys removed it, or it is declared inside a named block)"));
        return st;
    };
    let Some(&start) = bits.get(st.bit) else { st.end = End::Unknown("the bit is outside the signal".into()); return st };
    walk(cx, &mut st, &net, bits, start, changed);
    st
}

fn input(cx: &Ctx, ev: &mut Ev, bits: &[Bit], exclude: &[String]) -> Input {
    let (label, whole) = label(cx.dn, bits, exclude);
    let vals = ev.bits(bits);
    Input { label, width: bits.len(), value: v4_of(&vals), var: whole.and_then(|n| cx.vars.get(&n).copied()) }
}

/// The case expression and its value (`alu_op = 1`), read from the comparison that drives select bit `sel` of a `$pmux`.
fn case_expr(dn: &DebugNet, ev: &mut Ev, sel: Bit) -> String {
    match dn.drv.get(&sel).map(|(ci, _, _)| &dn.m.cells[*ci]) {
        Some(e) if e.ty == "$eq" || e.ty == "$logic_not" => {
            let ab = e.conns.iter().find(|x| x.port == "A").map(|x| x.bits.clone()).unwrap_or_default();
            let (l, _) = label(dn, &ab, &[]);
            let v = ev.bits(&ab);
            format!("{l} = {}", crate::value4::fmt_val(v4_of(&v), ab.len().min(64) as u8, crate::value4::Radix::Dec))
        }
        _ => String::new(),
    }
}

/// Adds the decision of a `$mux`, leaving out what is noise to a student: `proc` makes one multiplexer per nesting level for each assignment, so
/// one `if` is passed several times (kept once; a line with `?` keeps its repeats: those are several conditions of one expression), and a
/// multiplexer of a `case` statement itself (the case items say what was chosen).
fn push_decision(st: &mut Step, d: Decision) {
    let first = d.text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).find(|w| !w.is_empty()).unwrap_or("");
    if matches!(first, "case" | "casez" | "casex" | "unique" | "unique0" | "priority") { return; }
    if !d.text.contains('?') && st.decisions.iter().any(|e| e.file == d.file && e.line == d.line && e.outcome == d.outcome) { return; }
    st.decisions.push(d);
}

fn walk(cx: &Ctx, st: &mut Step, net: &str, net_bits: &[Bit], start: Bit, changed: Option<u64>) {
    let dn = cx.dn;
    // the names that hold the target bit (port connections make `alu_y` and `u_alu.y` one net) and their local names for the text search
    let target: Vec<String> = dn.names.get(&start).map(|v| v.iter().map(|x| x.0.clone()).collect()).unwrap_or_else(|| vec![net.to_string()]);
    let local = |n: &str| n.rsplit('.').next().unwrap_or(n).to_string();
    // a continuous assignment that only renames bits (`assign imm_zx = {4'h0, ir[3:0]}`): the bits belong to another signal
    if let Some(f) = cx.file_of_net(net).cloned() {
        if let Some(al) = cx.continuous_assign(&f, &local(net)) {
            let drv_line = dn.drv.get(&start).and_then(|(ci, _, _)| dn.m.cells[*ci].src.as_ref()).map(|s| (s.file.clone(), s.line));
            if drv_line != Some((f.clone(), al)) && !matches!(&drv_line, Some((df, dl)) if *df == f && *dl == al) {
                let other: Vec<String> = dn.m.netnames.iter().filter(|(_, b)| b.as_slice() == net_bits).map(|(n, _)| n.clone()).collect();
                let mut ev = Ev::new(cx, st.read_ns);
                st.end = End::Statement;
                st.text = cx.line_text(&f, al);
                st.file = f;
                st.line = al;
                st.inputs.push(input(cx, &mut ev, net_bits, &other));
                st.notes.push("A continuous assignment that only connects bits: the value is the right-hand side's at the same time.".into());
                return;
            }
        }
    }
    let mut locals: Vec<String> = target.iter().map(|n| local(n)).collect();
    locals.sort();
    locals.dedup();
    let mut ev = Ev::new(cx, st.read_ns);
    let mut b = start;
    let mut off_slice: Option<Vec<Bit>> = None; // the chosen input of the last multiplexer (its whole width)
    let mut range: Option<(String, u32, u32)> = None; // the branch the walk is in
    let mut first = true;
    for _ in 0..400 {
        let named_other = b >= 0 && !first && dn.names.get(&b).map_or(false, |v| !v.iter().any(|(n, _)| target.contains(n)));
        if b < 0 || named_other {
            // the right-hand side is a signal or a constant: the line is the assignment to the target inside the branch
            let slice = off_slice.clone().unwrap_or_else(|| vec![b]);
            match &range {
                Some((f, a, z)) => {
                    let l = cx.find_assign(f, *a, *z, &locals).unwrap_or(*a);
                    st.end = End::Statement;
                    st.file = f.clone();
                    st.line = l;
                    st.text = cx.line_text(f, l);
                }
                None => { st.end = if b < 0 { End::Constant } else { End::Statement }; }
            }
            st.inputs.push(input(cx, &mut ev, &slice, &target));
            return;
        }
        first = false;
        let Some(&(ci, _pi, off)) = dn.drv.get(&b) else {
            if dn.inputs.contains(&b) {
                st.end = End::Testbench;
                st.file = cx.tb_file.clone().unwrap_or_default();
                st.notes.push(format!("`{}` is an input of the design: the testbench drives it.", label(dn, &[b], &[]).0.split('[').next().unwrap_or("")));
            } else { st.end = End::Undriven; st.notes.push("Nothing in the design drives this bit.".into()); }
            return;
        };
        let c = &dn.m.cells[ci];
        let conn = |p: &str| -> Vec<Bit> { c.conns.iter().find(|x| x.port == p).map(|x| x.bits.clone()).unwrap_or_default() };
        let src = c.src.clone();
        if is_ff(&c.ty) {
            if st.register.is_some() { st.end = End::Unknown("the walk reached a second register without a name".into()); return; }
            let (f, l) = src.as_ref().map(|s| (s.file.clone(), s.line)).unwrap_or_default();
            st.register = Some((f.clone(), l));
            let read_u = changed.map(|u| u.saturating_sub(1)).unwrap_or(0);
            st.read_ns = cx.ns(read_u);
            ev = Ev::new(cx, st.read_ns);
            // the always block: assignments are searched from its line on
            if l > 0 { range = Some((f.clone(), l, l + 400)); }
            // a reset inside the cell ($adff: ARST at the edge; $sdff: SRST before it)
            for (rp, pk, at) in [("ARST", "ARST_POLARITY", changed.unwrap_or(0)), ("SRST", "SRST_POLARITY", read_u)] {
                let r = conn(rp);
                if r.is_empty() { continue; }
                let pol = c.params.get(pk).map_or(true, |s| s.contains('1'));
                let mut e2 = Ev::new(cx, cx.ns(at));
                let rv = e2.bit(r[0]);
                let active = if pol { Bit4::H } else { Bit4::L };
                if rv == active {
                    let (rl, _) = label(dn, &r, &[]);
                    st.decisions.push(Decision { file: f.clone(), line: l, text: cx.line_text(&f, l), outcome: format!("reset {rl} is active") });
                    let rline = cx.find_assign(&f, l, l + 400, &locals).unwrap_or(l);
                    st.end = End::Statement;
                    st.file = f.clone();
                    st.line = rline;
                    st.text = cx.line_text(&f, rline);
                    let val_key = if rp == "ARST" { "ARST_VALUE" } else { "SRST_VALUE" };
                    if let Some(vs) = c.params.get(val_key) { st.notes.push(format!("The reset value is {}'b{}.", vs.len(), vs)); }
                    return;
                }
            }
            let d = conn("D");
            let Some(&nb) = d.get(off) else { st.end = End::Unknown("the register has no D input".into()); return };
            off_slice = Some(d);
            b = nb;
            continue;
        }
        let w = c.conns.iter().find(|x| x.port == "Y").map_or(1, |x| x.bits.len());
        match c.ty.as_str() {
            "$mux" => {
                let s = conn("S");
                let sv = s.first().map(|x| ev.bit(*x)).unwrap_or(Bit4::X);
                let Some(sr) = src.as_ref() else { st.end = End::Unknown("a multiplexer without a source line".into()); return };
                let dl = sr.outer_line;
                push_decision(st, Decision { file: sr.file.clone(), line: dl, text: cx.line_text(&sr.file, dl), outcome: match sv { Bit4::H => "true".into(), Bit4::L => "false".into(), _ => "x".into() } });
                match sv {
                    // the then branch: the first assignment after the start of the first range (the then block, or the condition)
                    Bit4::H => { range = Some((sr.file.clone(), sr.line, sr.outer_end.max(sr.end_line))); let bb = conn("B"); b = bb.get(off).copied().unwrap_or(crate::schem::CX); off_slice = Some(bb); }
                    Bit4::L => {
                        // the else branch: from the `else` after the first range (read_slang: the then block; read_verilog: the condition) to the
                        // end of the enclosing statement; a ternary has no `else` and keeps its own line. With nested ifs on the read_verilog side
                        // the first `else` may be the inner one's: approximate.
                        let z = sr.outer_end.max(sr.end_line);
                        let a = cx.find_word(&sr.file, sr.end_line, z, "else").unwrap_or(if sr.outer_end > sr.end_line { sr.end_line } else { sr.line });
                        range = Some((sr.file.clone(), a, z));
                        let aa = conn("A");
                        b = aa.get(off).copied().unwrap_or(crate::schem::CX);
                        off_slice = Some(aa);
                    }
                    _ => { st.end = End::Unknown(format!("the condition at {}:{} is x at that time, so either branch could have run", sr.file, dl)); return; }
                }
            }
            "$pmux" => {
                let s = conn("S");
                let sv = ev.bits(&s);
                let Some(sr) = src.as_ref() else { st.end = End::Unknown("a case without a source line".into()); return };
                if sv.iter().any(|x| !known(*x)) { st.end = End::Unknown(format!("the case at {}:{} compares an x value at that time", sr.file, sr.outer_line)); return; }
                let ones: Vec<usize> = sv.iter().enumerate().filter(|(_, x)| **x == Bit4::H).map(|(i, _)| i).collect();
                if ones.len() == 1 {
                    let k = ones[0];
                    // the item's line: read_slang marks the comparison with the item's own range; read_verilog with a single position at the end of
                    // the previous item (or of the `case (...)` line), so the item starts at the next line with code [M: n01-check.md]
                    let il = match dn.drv.get(&s[k]) {
                        Some((ci, _, _)) => match dn.m.cells[*ci].src.as_ref().filter(|x| x.file == sr.file) {
                            Some(x) if dn.src_is_point(*ci) => cx.next_code_line(&sr.file, x.line).unwrap_or(x.line),
                            Some(x) => x.line,
                            None => sr.line,
                        },
                        None => sr.line,
                    };
                    let ce = case_expr(dn, &mut ev, s[k]);
                    st.decisions.push(Decision { file: sr.file.clone(), line: il, text: cx.line_text(&sr.file, il), outcome: if ce.is_empty() { "this case item".into() } else { format!("this case item ({ce})") } });
                    range = Some((sr.file.clone(), il, sr.outer_end));
                    let bb = conn("B");
                    let slice: Vec<Bit> = bb.get(k * w..(k + 1) * w).map(|x| x.to_vec()).unwrap_or_default();
                    b = slice.get(off).copied().unwrap_or(crate::schem::CX);
                    off_slice = Some(slice);
                } else if ones.is_empty() {
                    let dl = cx.find_word(&sr.file, sr.outer_line, sr.outer_end, "default").unwrap_or(sr.outer_line);
                    let ce = s.first().map(|x| case_expr(dn, &mut ev, *x)).unwrap_or_default();
                    st.decisions.push(Decision { file: sr.file.clone(), line: dl, text: cx.line_text(&sr.file, dl), outcome: if ce.is_empty() { "no case item matched: default".into() } else { format!("no case item matched ({ce}): default") } });
                    range = Some((sr.file.clone(), dl, sr.outer_end));
                    let aa = conn("A");
                    b = aa.get(off).copied().unwrap_or(crate::schem::CX);
                    off_slice = Some(aa);
                } else { st.end = End::Unknown(format!("more than one case item at {}:{} matches", sr.file, sr.outer_line)); return; }
            }
            _ => {
                // an operator (or a memory read): its own line, its inputs
                if let Some(sr) = &src { st.file = sr.file.clone(); st.line = sr.line; st.text = cx.line_text(&sr.file, sr.line); }
                else if let Some((f, a, _)) = &range { st.file = f.clone(); st.line = *a; st.text = cx.line_text(f, *a); }
                st.end = End::Statement;
                for p in c.conns.iter().filter(|p| p.dir == Dir::In && !matches!(p.port.as_str(), "CLK" | "EN" | "ARST" | "SRST")) {
                    if p.bits.is_empty() || p.bits.iter().all(|b| *b < 0) && c.ty.starts_with("$mem") { continue; }
                    st.inputs.push(input(cx, &mut ev, &p.bits, &target));
                }
                if c.ty.starts_with("$memrd") {
                    let id = c.params.get("MEMID").map(|s| s.trim_start_matches('\\').to_string()).unwrap_or_default();
                    st.notes.push(format!("A read of memory {id}: its words are in the Memory tab."));
                }
                return;
            }
        }
    }
    st.end = End::Unknown("the walk did not end".into());
}

// ------------------------------------------------------------------------------------------------------------------ text of a step

/// The step as text lines (the CLI prints them; the GUI shows the same parts in its own layout).
pub fn describe(cx: &Ctx, st: &Step) -> Vec<String> {
    let f = |v: V4, w: usize| -> String { if w == 1 { crate::value4::fmt_val(v, 1, crate::value4::Radix::Bin) } else { format!("{w}'h{}", crate::value4::fmt_val(v, w.min(64) as u8, crate::value4::Radix::Hex)) } };
    let mut out = vec![format!("why {} = {} at {} ns", st.path, f(st.value, st.width as usize), st.t_ns)];
    match st.changed_ns { Some(c) => out.push(format!("  set at {c} ns (bit {} followed)", st.bit)), None => out.push("  not set yet at that time".into()) }
    if let Some((rf, rl)) = &st.register { out.push(format!("  a register (always block at {rf}:{rl}): its inputs are read just before the clock edge, at {} ns", st.read_ns)); }
    for d in &st.decisions { out.push(format!("  decision {}:{}  {}  -> {}", d.file, d.line, d.text, d.outcome)); }
    match &st.end {
        End::Statement => out.push(format!("  line {}:{}  {}", st.file, st.line, st.text)),
        End::Testbench => out.push(format!("  set by the testbench{}", if st.file.is_empty() { String::new() } else { format!(" ({})", st.file) })),
        End::Constant => out.push("  a constant".into()),
        End::Undriven => out.push("  not driven".into()),
        End::Unknown(why) => out.push(format!("  cannot go further: {why}")),
    }
    for i in &st.inputs { out.push(format!("  input {} = {}{}", i.label, f(i.value, i.width), if i.var.is_some() { "  (can be traced)" } else { "" })); }
    for n in &st.notes { out.push(format!("  note: {n}")); }
    let _ = cx;
    out
}

// ------------------------------------------------------------------------------------------------------------------ command line

pub const USAGE: &str = "usage: similera-cli why <project-dir> <signal> <time-ns> [--bundle <dir>]   (signal: its VCD path, or a unique end of it such as dut.acc)";

/// `similera-cli why <project-dir> <signal> <time-ns>`: one step back from a signal of the newest simulation. Exit 0, 1 (no simulation, no
/// such signal, the netlist failed), 2 usage, 3 no bundle.
pub fn cli(a: &[String]) -> i32 {
    let pos: Vec<&String> = { let mut v = vec![]; let mut i = 0; while i < a.len() { if a[i] == "--bundle" { i += 2; continue; } v.push(&a[i]); i += 1; } v };
    let (Some(dir), Some(sig), Some(t)) = (pos.first(), pos.get(1), pos.get(2)) else { eprintln!("{USAGE}"); return 2 };
    let Ok(t_ns) = t.parse::<f64>() else { eprintln!("the time must be a number of ns\n{USAGE}"); return 2 };
    let dirp = Path::new(dir.as_str());
    let p = match crate::project::Project::load(dirp) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 2 } };
    let explicit = a.iter().position(|x| x == "--bundle").and_then(|i| a.get(i + 1)).map(PathBuf::from);
    let Some(bundle) = crate::bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
    let tools = crate::bundle::Tools::from_bundle(&bundle);
    let newest = [dirp.join("build"), dirp.to_path_buf()].iter().filter_map(|d| crate::fsx::read_dir(d).ok()).flatten().filter_map(|e| e.ok()).filter(|e| e.path().extension().map_or(false, |x| x == "vcd")).max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
    let Some(f) = newest else { eprintln!("no simulation result (.vcd): run Simulation first"); return 1 };
    let vcd = match crate::fsx::read_to_string(f.path()).map_err(|e| e.to_string()).and_then(|t| crate::vcd::parse(&t)) { Ok(v) => v, Err(e) => { eprintln!("{}: {e}", f.path().display()); return 1 } };
    let designs: Vec<(String, String)> = p.docs.iter().filter(|d| d.kind == crate::project::Kind::Design).map(|d| (d.name.clone(), d.text.clone())).collect();
    let all: Vec<&str> = p.docs.iter().map(|d| d.text.as_str()).collect();
    let tb = vcd.vars.first().map(|v| v.scope.split('.').next().unwrap_or("").to_string()).unwrap_or_default();
    let tb_doc = p.docs.iter().find(|d| crate::project::module_names(&d.text).contains(&tb));
    let (tb_file, tb_text) = (tb_doc.map(|d| d.name.clone()), tb_doc.map(|d| d.text.clone()));
    let mods: Vec<String> = designs.iter().flat_map(|d| crate::project::module_names(&d.1)).collect();
    let ds = duts(&all, &mods, &tb);
    let full = |v: &crate::vcd::Var| format!("{}.{}", v.scope, v.name);
    let hits: Vec<usize> = { let exact: Vec<usize> = (0..vcd.vars.len()).filter(|i| full(&vcd.vars[*i]) == **sig).collect(); if !exact.is_empty() { exact } else { (0..vcd.vars.len()).filter(|i| full(&vcd.vars[*i]).ends_with(&format!(".{sig}"))).collect() } };
    let var = match hits.as_slice() { [v] => *v, [] => { eprintln!("no signal `{sig}` in {}", f.file_name().to_string_lossy()); return 1 } , many => { eprintln!("`{sig}` is ambiguous: {}", many.iter().map(|i| full(&vcd.vars[*i])).collect::<Vec<_>>().join(", ")); return 1 } };
    let dut = ds.iter().find(|(s, _)| net_in(&vcd.vars[var], s).is_some()).cloned();
    let Some((scope, module)) = dut.or_else(|| ds.first().cloned()) else { eprintln!("the testbench {tb} instantiates no design module"); return 1 };
    let dn = match load(dirp, &tools, &module, None, &mut |l| println!("{l}")) { Ok(d) => d, Err(e) => { eprintln!("{e}"); return 1 } };
    let cx = Ctx::new(&dn, &vcd, &scope, &designs, tb_file).with_tb_text(tb_text);
    let st = why(&cx, var, t_ns);
    for l in describe(&cx, &st) { println!("{l}"); }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_assignment_is_found_and_a_comparison_is_not() {
        assert!(assigns("    if (acc_ld) acc <= alu_y;", "acc"));
        assert!(assigns("2'd1:    y = a - b;", "y"));
        assert!(assigns("q[3] <= d;", "q"));
        assert!(!assigns("if (acc == 8'h00) x <= 1;", "acc"));
        assert!(!assigns("acc_ld <= 1;", "acc"), "a longer name");
        assert!(!assigns("u.acc <= 1;", "acc"), "a member of another instance");
    }

    #[test]
    fn the_evaluator_follows_muxes_and_case_selects() {
        // y = sel ? (a + b) : (a == 3), from a hand-written netlist; a, b, sel come from a VCD
        let json = r#"{"modules": {"m": {"attributes": {"top": "1"}, "ports": {"a": {"direction": "input", "bits": [2, 3]}, "b": {"direction": "input", "bits": [4, 5]}, "sel": {"direction": "input", "bits": [6]}, "y": {"direction": "output", "bits": [7, 8]}},
          "cells": {
            "add": {"type": "$add", "attributes": {"src": "m.v:3.10-3.15"}, "parameters": {"A_SIGNED": "0", "B_SIGNED": "0"}, "port_directions": {"A": "input", "B": "input", "Y": "output"}, "connections": {"A": [2, 3], "B": [4, 5], "Y": [10, 11]}},
            "eq": {"type": "$eq", "attributes": {"src": "m.v:3.20-3.26"}, "parameters": {}, "port_directions": {"A": "input", "B": "input", "Y": "output"}, "connections": {"A": [2, 3], "B": ["1", "1"], "Y": [12]}},
            "mux": {"type": "$mux", "attributes": {"src": "m.v:3.5-3.30"}, "parameters": {}, "port_directions": {"A": "input", "B": "input", "S": "input", "Y": "output"}, "connections": {"A": [12, "0"], "B": [10, 11], "S": [6], "Y": [7, 8]}}
          },
          "netnames": {"a": {"bits": [2, 3]}, "b": {"bits": [4, 5]}, "sel": {"bits": [6]}, "y": {"bits": [7, 8]}}}}}"#;
        let nl = schem::parse_netlist(json, &["m.v".to_string()]).unwrap();
        let dn = DebugNet::new("m", nl.modules[0].clone());
        let vcd = crate::vcd::parse("$timescale 1ns $end\n$scope module tb $end\n$scope module u $end\n$var wire 2 ! a $end\n$var wire 2 \" b $end\n$var wire 1 # sel $end\n$var wire 2 $ y $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\nb11 !\nb01 \"\n1#\nb00 $\n#10\n0#\nb01 $\n").unwrap();
        let text = "module m(input [1:0] a, b, input sel, output [1:0] y);\n  // y\n  assign y = sel ? a + b : (a == 2'd3);\nendmodule\n";
        let cx = Ctx::new(&dn, &vcd, "tb.u", &[("m.v".to_string(), text.to_string())], Some("tb.v".into()));
        // the internal nets (no name, not in the VCD) are computed from a and b
        let mut ev = Ev::new(&cx, 5.0);
        assert_eq!(ev.bits(&[10, 11]), vec![Bit4::L, Bit4::L], "3 + 1 = 0 in two bits");
        assert_eq!(ev.bits(&[12]), vec![Bit4::H], "a == 3");
        let mut ev = Ev::new(&cx, 15.0);
        assert_eq!(ev.bits(&[12]), vec![Bit4::H]);
        // y at 15 ns: the mux took A (sel = 0), which is the comparison on line 3
        let y = vcd.vars.iter().position(|v| v.name == "y").unwrap();
        let st = why(&cx, y, 15.0);
        assert_eq!(st.end, End::Statement);
        assert_eq!((st.file.as_str(), st.line), ("m.v", 3));
        assert_eq!(st.decisions.len(), 1);
        assert_eq!(st.decisions[0].outcome, "false");
        assert_eq!(st.inputs.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), vec!["a", "2'b11"]);
        // sel is an input: the testbench sets it
        let s = vcd.vars.iter().position(|v| v.name == "sel").unwrap();
        assert_eq!(why(&cx, s, 15.0).end, End::Testbench);
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The breadboard in the board simulation: a generated top module that holds the student's design and the circuit on the breadboard. Its ports are
// the design's own (but the inputs the breadboard drives), one input vector for each part with switches and one output vector for each part with
// lamps. To the simulators, the pin map and the window it is a design like any other; the student's files are not touched.
//
// Every net is a pair of wires, `_h` (known high) and `_l` (known low), so that an open or contested net stays unknown in two-state simulators too.
// The generator follows `Circuit::pass` step by step; `core/tests/breadboard.rs` compares both.
use super::*;
use crate::board::Resource;
use crate::lang::Lang;
use crate::project::{Kind as DocKind, Port};

pub const TOP: &str = "similera_breadboard_top";
/// The generated file, in the project's build folder.
pub const TOP_FILE: &str = "breadboard_top.v";
/// The group of the added resources in the derived board pack.
pub const GROUP: &str = "breadboard";
const O: &str = "1'b0";
const I: &str = "1'b1";

/// The project and the board as the board simulation sees them.
pub struct Applied { pub project: Project, pub pack: BoardPack, /** design port bits that now end on the breadboard */ pub inside: Vec<String>, pub notes: Vec<String> }

/// The resource id of switch `bit` or lamp `bit` of a part.
pub fn res_id(part: &str, bit: usize) -> String { format!("bb:{part}.{bit}") }
pub fn port_name(part: &str) -> String { format!("bb_{part}") }
/// The output ports of a part's lamps: (name, first lamp, lamps). A port of the board simulation has 63 bits at most, so the 72 lamps of a TM1638
/// module come out in three.
fn lamp_ports(q: &Part) -> Vec<(String, usize, usize)> {
    let n = q.lamps();
    if n <= 32 { return if n == 0 { vec![] } else { vec![(port_name(&q.id), 0, n)] }; }
    (0..n).step_by(32).map(|i| (if i == 0 { port_name(&q.id) } else { format!("{}_l{}", port_name(&q.id), i / 32 + 1) }, i, (n - i).min(32))).collect()
}

/// `None`: the project has no breadboard for this board, or it is applied already. The text of the top module is in the last document.
pub fn applied(p: &Project, b: &BoardPack) -> Option<Result<Applied, String>> {
    if !b.breadboard || p.top == TOP { return None; }
    let d = match Doc::load(&p.dir)? { Ok(d) => d, Err(e) => return Some(Err(e)) };
    if d.board != b.id || d.parts.is_empty() { return None; }
    Some(apply(p, b, &d))
}

pub fn apply(p: &Project, b: &BoardPack, d: &Doc) -> Result<Applied, String> {
    let l = Layout::for_board(b)?.ok_or(format!("there is no drawing of {} to take its pin rows from", b.title))?;
    let pins = BoardPins::of(b, &l, Some(p));
    let c = Circuit::new(d, Some(&pins));
    if let Some(e) = c.errors.first() { return Err(format!("breadboard: {}", e.text)); }
    if let Some(q) = d.parts.iter().find(|q| !q.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) { return Err(format!("breadboard: `{}` is no name for a part (letters and digits only)", q.id)); }
    let table = PinTable::from_project(p, b);
    let ports = crate::boardsim::top_ports(p);
    if ports.is_empty() { return Err(format!("no ports found for the top module `{}`", p.top)); }
    let clock = table.bits.iter().find(|x| x.input && table.assign.get(&x.name) == Some(&b.clock.resource)).map(|x| x.name.clone());
    let src = p.docs.iter().find(|x| x.kind == DocKind::Design && crate::project::module_names(&x.text).iter().any(|m| *m == p.top)).map(|x| x.text.as_str()).unwrap_or("");
    let mut g = Gen { d, c: &c, o: String::new(), n: 0 };
    let text = g.module(&p.top, &ports, &crate::boardsim::top_params(src, &p.top), clock.as_deref(), b.clock.mhz);
    // the derived project: the new top module, and a pin file for it
    let gone = |bit: &str| c.taps.iter().any(|t| t.port.bit == bit && (t.port.input || t.port.inout));
    let mut q = p.clone();
    let mut pack = b.clone();
    let (mut cst, mut inside) = (String::new(), vec![]);
    for x in &table.bits {
        if gone(&x.name) { inside.push(x.name.clone()); continue; }
        if let Some(r) = table.assign.get(&x.name).and_then(|id| b.by_id(id)) { cst += &format!("IO_LOC \"{}\" {};\n", x.name, r.pin); }
    }
    if let Some((n, t)) = pin_text(p) { for u in crate::board::pullups(n, t) { if !gone(&u) { cst += &format!("IO_PORT \"{u}\" PULL_MODE=UP;\n"); } } }
    for part in &d.parts {
        let (sw, lamps) = (part.switches(), part.lamps());
        let ports = std::iter::once((format!("{}_sw", port_name(&part.id)), 0, sw, "in")).chain(lamp_ports(part).into_iter().map(|(p, i, n)| (p, i, n, "out")));
        for (name, first, n, dir) in ports {
            let many = if dir == "in" { sw } else { lamps } > 1;
            for i in 0..n {
                let pin = format!("BB{}", pack.resources.len());
                cst += &format!("IO_LOC \"{name}{}\" {pin};\n", if n > 1 { format!("[{i}]") } else { String::new() });
                pack.resources.push(Resource { id: res_id(&if dir == "in" { format!("{}_sw", part.id) } else { part.id.clone() }, first + i), port: name.clone(), base: name.clone(), pin, group: GROUP.into(), index: if n > 1 { Some(i as u32) } else { None }, dir: dir.into(),
                    std: String::new(), label: if many { format!("{} {}", part.name(), first + i + 1) } else { part.name().into() }, active: if dir == "in" && part.on >> i & 1 == 1 { "low".into() } else { String::new() }, bank: None, pull: String::new(), drive: None });
            }
        }
    }
    // the project's own pin file is replaced in this copy only
    q.docs.retain(|x| x.kind != DocKind::Constraint);
    q.docs.push(crate::project::Doc { name: "breadboard_top.cst".into(), path: p.dir.join("build").join("breadboard_top.cst"), lang: Lang::Xdc, kind: DocKind::Constraint, text: cst, saved: String::new() });
    q.set("constraints", "breadboard_top.cst");
    q.docs.push(crate::project::Doc { name: TOP_FILE.into(), path: p.dir.join("build").join(TOP_FILE), lang: Lang::Verilog, kind: DocKind::Design, text, saved: String::new() });
    q.top = TOP.into();
    let mut notes: Vec<String> = checks::check(d, &c, Some(&pins)).into_iter().filter(|n| n.sev == Sev::Error).map(|n| format!("breadboard: {}", n.text)).collect();
    if clock.is_none() && d.parts.iter().any(|q| q.bounce) { notes.push("breadboard: contact bounce needs the board's clock; the design has no port on it, so the buttons do not bounce".into()); }
    Ok(Applied { project: q, pack, inside, notes })
}
/// The generated top module's file, written where the simulators read it.
pub fn write(a: &Applied) -> Result<(), String> {
    let Some(x) = a.project.docs.last() else { return Ok(()) };
    if let Some(dir) = x.path.parent() { crate::fsx::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?; }
    crate::fsx::write(&x.path, &x.text).map_err(|e| format!("cannot write {}: {e}", x.path.display()))
}

// ---- expressions with the constants worked out
fn or(a: &str, b: &str) -> String { if a == I || b == I { I.into() } else if a == O || a == b { b.into() } else if b == O { a.into() } else { format!("({a} | {b})") } }
fn and(a: &str, b: &str) -> String { if a == O || b == O { O.into() } else if a == I || a == b { b.into() } else if b == I { a.into() } else { format!("({a} & {b})") } }
fn not(a: &str) -> String { if a == O { I.into() } else if a == I { O.into() } else if let Some(x) = a.strip_prefix('~') { x.into() } else { format!("~{a}") } }
/// `Pull` as Verilog.
#[derive(Clone, PartialEq)]
struct P3 { h: String, l: String, x: String }
impl P3 {
    fn none() -> P3 { P3 { h: O.into(), l: O.into(), x: O.into() } }
    fn any(&self) -> String { or(&or(&self.h, &self.l), &self.x) }
    fn add(&self, o: &P3) -> P3 { P3 { h: or(&self.h, &o.h), l: or(&self.l, &o.l), x: or(&self.x, &o.x) } }
    fn when(&self, c: &str) -> P3 { P3 { h: and(c, &self.h), l: and(c, &self.l), x: and(c, &self.x) } }
    /// (known high, known low)
    fn level(&self) -> (String, String) { (and(&self.h, &not(&or(&self.l, &self.x))), and(&self.l, &not(&or(&self.h, &self.x)))) }
}

struct Gen<'a> { d: &'a Doc, c: &'a Circuit, o: String, n: usize }
impl Gen<'_> {
    /// A name for a longer expression.
    fn wire(&mut self, e: String) -> String {
        if !e.contains(' ') { return e; }
        self.n += 1;
        self.o += &format!("  wire bbw{} = {e};\n", self.n);
        format!("bbw{}", self.n)
    }
    fn hold(&mut self, p: P3) -> P3 { P3 { h: self.wire(p.h), l: self.wire(p.l), x: self.wire(p.x) } }

    fn module(&mut self, design: &str, ports: &[Port], params: &[(String, String)], clock: Option<&str>, mhz: f64) -> String {
        let (d, c) = (self.d, self.c);
        let range = |p: &Port| if p.width > 1 || p.offset_range() { format!("[{}:{}] ", p.index_of(p.width as usize - 1), p.index_of(0)) } else { String::new() };
        let bit = |p: &Port, i: usize| if p.width > 1 || p.offset_range() { format!("{}[{}]", p.name, p.index_of(i)) } else { p.name.clone() };
        let tap = |p: &Port, i: usize| c.taps.iter().position(|t| t.port.port == p.name && t.port.off == i);
        // an output stays a port of the new top module; an input or inout goes when the breadboard has all its bits
        let stays = |p: &Port| !(p.input || p.inout) || (0..p.width as usize).any(|i| tap(p, i).is_none());
        let mut head: Vec<String> = ports.iter().filter(|p| stays(p)).map(|p| format!("  {} wire {}{}", if p.inout { "inout" } else if p.input { "input" } else { "output" }, range(p), p.name)).collect();
        for q in &d.parts {
            let of = |n: usize| if n > 1 { format!("[{}:0] ", n - 1) } else { String::new() };
            if q.switches() > 0 { head.push(format!("  input wire {}{}_sw", of(q.switches()), port_name(&q.id))); }
            for (p, _, n) in lamp_ports(q) { head.push(format!("  output wire {}{p}", of(n))); }
        }
        // ---- the levels every reader uses; assigned below
        for i in 0..c.nets.len() { self.o += &format!("  wire bbn{i}_h, bbn{i}_l;  // {}\n", c.nets[i].iter().take(4).map(Place::text).collect::<Vec<_>>().join(" ")); }
        let lv = |i: usize| (format!("bbn{i}_h"), format!("bbn{i}_l"));
        // ---- the switches, with bounce where asked
        let mut ctl: Vec<String> = vec![];
        for k in &c.controls {
            let q = &d.parts[k.part];
            let raw = format!("{}_sw{}", port_name(&q.id), if q.switches() > 1 { format!("[{}]", k.bit) } else { String::new() });
            match clock { Some(clk) if q.bounce => {
                self.o += &format!("  wire bbc_{0};\n  similera_bb_bounce #({1}) bbb_{0} ({clk}, {raw}, bbc_{0});\n", q.id, ((mhz * 1000.0 * BOUNCE_MS) as u64).max(16));
                ctl.push(format!("bbc_{}", q.id));
            } _ => ctl.push(raw) }
        }
        // ---- what drives each net at full strength
        let mut s: Vec<P3> = c.supply.iter().map(|v| match v { Some(v) if *v > 0.0 => P3 { h: I.into(), ..P3::none() }, Some(_) => P3 { l: I.into(), ..P3::none() }, None => P3::none() }).collect();
        for t in c.taps.iter().filter(|t| !t.port.input && !t.port.inout) {
            let Some(p) = ports.iter().find(|p| p.name == t.port.port) else { continue };
            let n = bit(p, t.port.off);
            s[t.net] = s[t.net].add(&P3 { l: not(&n), h: n, x: O.into() });
        }
        for (k, q) in c.chips.iter().enumerate() {
            let g = chips::logic(&d.parts[q.part].kind).expect("a chip of the circuit is in the table");
            if !q.powered { for (i, ..) in &g.outs { s[q.nets[*i]].x = I.into(); } continue; }
            let pin = |i: usize| lv(q.nets[i]);
            let loc = |i: usize| (format!("bbu{k}_{i}_h"), format!("bbu{k}_{i}_l"));
            for (i, (name, e)) in g.locals.iter().enumerate() { let ((h, l), (hn, ln)) = (e.verilog(&pin, &loc), loc(i)); self.o += &format!("  wire {hn} = {h};  // {} {name}\n  wire {ln} = {l};\n", d.parts[q.part].id); }
            for (i, e, open) in &g.outs {
                let (h, l) = e.verilog(&pin, &loc);
                let (h, l) = (self.wire(h), self.wire(l));
                let x = self.wire(not(&or(&h, &l)));
                let net = q.nets[*i];
                s[net] = s[net].add(&P3 { h: if *open { O.into() } else { h }, l, x });
            }
        }
        // ---- TM1638 modules
        for (k, n) in &c.modules {
            let q = &d.parts[*k];
            let on = c.supply[n[0]].map_or(false, |v| v > 0.0) && c.supply[n[1]] == Some(0.0);
            self.o += &format!("  wire bbt_{0};\n  similera_bb_tm1638 bbm_{0} ({1}, bbn{2}_h, bbn{3}_h, bbn{4}_h, {5}_sw, bbt_{0}, {{{6}}});\n", q.id, if on { I } else { O }, n[2], n[3], n[4], port_name(&q.id), lamp_ports(q).iter().rev().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", "));
            s[n[4]].l = or(&s[n[4]].l, &format!("bbt_{}", q.id));
        }
        // ---- a line both sides drive is one real net
        for t in c.taps.iter().filter(|t| t.port.inout) {
            let (i, q) = (t.net, s[t.net].clone());
            self.o += &format!("  wire bbio{i};\n");
            if q.any() != O { self.o += &format!("  assign bbio{i} = {} ? 1'b0 : {} ? 1'b1 : 1'bz;\n", q.l, q.h); }
            let up = c.pulls.contains(&i) || c.links.iter().any(|x| !matches!(x.2, Link::Switch { .. }) && (x.0 == i && c.supply[x.1].map_or(false, |v| v > 0.0) || x.1 == i && c.supply[x.0].map_or(false, |v| v > 0.0)));
            if up { self.o += &format!("  pullup (bbio{i});\n"); }
            s[i] = P3 { h: format!("bbio{i}_h"), l: format!("bbio{i}_l"), x: O.into() };
            self.o += &format!("  wire bbio{i}_h = (bbio{i} === 1'b1);\n  wire bbio{i}_l = (bbio{i} === 1'b0);\n");
        }
        // ---- through switches and resistors, as `Circuit::pass`: as many steps as nets hang together
        let n = c.nets.len();
        let mut uf = Find((0..n).collect());
        for (a, b, _) in &c.links { if c.supply[*a].is_none() && c.supply[*b].is_none() { uf.join(*a, *b); } }
        let root: Vec<usize> = (0..n).map(|i| uf.root(i)).collect();
        let size = |i: usize| root.iter().filter(|r| **r == root[i]).count();
        let steps = c.links.iter().flat_map(|x| [x.0, x.1]).filter(|i| c.supply[*i].is_none()).map(size).max().unwrap_or(0);
        let on = |l: &Link| match l { Link::Switch { ctl: k, on } => if *on { ctl[*k].clone() } else { not(&ctl[*k]) }, _ => O.into() };
        let spread = |me: &mut Self, v: &mut Vec<P3>, through: &dyn Fn(&Link, usize, &[P3]) -> P3| for k in 0..steps {
            let old = v.clone();
            for i in 0..n {
                if c.supply[i].is_some() || k >= size(i) { continue; }
                let mut x = old[i].clone();
                for (a, b, l) in &c.links { for (to, from) in [(*a, *b), (*b, *a)] { if to == i { x = x.add(&through(l, from, &old)); } } }
                if x != old[i] { v[i] = me.hold(x); }
            }
        };
        spread(self, &mut s, &|l, f, v| v[f].when(&on(l)));
        let (mut m, mut w) = (vec![P3::none(); n], vec![P3::none(); n]);
        for i in &c.pulls { w[*i].h = I.into(); }
        let two = |a: &P3, b: &P3| { let q = not(&a.any()); a.add(&b.when(&q)) };
        spread(self, &mut m, &|l, f, v| match l { Link::Switch { .. } => v[f].when(&on(l)), Link::Mid => two(&s[f], &v[f]), Link::Weak => P3::none() });
        spread(self, &mut w, &|l, f, v| match l { Link::Switch { .. } => v[f].when(&on(l)), Link::Weak => two(&s[f], &two(&m[f], &v[f])), Link::Mid => v[f].when(&not(&or(&s[f].any(), &m[f].any()))) });
        for i in 0..n {
            let ((sh, sl), (mh, ml), (wh, wl)) = (s[i].level(), m[i].level(), w[i].level());
            let (ns, nm) = (not(&s[i].any()), not(&m[i].any()));
            let pick = |a: &str, b: &str, c: &str| or(a, &and(&ns, &or(b, &and(&nm, c))));
            self.o += &format!("  assign bbn{i}_h = {};\n  assign bbn{i}_l = {};\n", pick(&sh, &mh, &wh), pick(&sl, &ml, &wl));
        }
        // ---- the lamps
        for (k, q) in d.parts.iter().enumerate().filter(|x| x.1.lamps() > 0 && x.1.kind != "tm1638") {
            let v: Vec<String> = c.lamps.iter().filter(|l| l.part == k).map(|l| format!("(bbn{}_h & bbn{}_l)", l.anode, l.cathode)).rev().collect();
            self.o += &format!("  assign {} = {{{}}};\n", port_name(&q.id), v.join(", "));
        }
        // ---- the design
        for (k, t) in c.taps.iter().enumerate().filter(|x| x.1.port.input && !x.1.port.inout) {
            // the open case only where it can occur: the fast simulator takes no design with a value that is not known
            if c.always_known(t.net, d) { self.o += &format!("  wire bbi{k} = bbn{}_h;\n", t.net); continue; }
            self.o += &format!("  wire bbi{k};\n`ifdef __ICARUS__\n  assign bbi{k} = bbn{0}_h ? 1'b1 : bbn{0}_l ? 1'b0 : 1'bx;\n`else\n  assign bbi{k} = bbn{0}_h;\n`endif\n", t.net);
        }
        let conn: Vec<String> = ports.iter().map(|p| {
            let w = p.width as usize;
            if !(p.input || p.inout) || (0..w).all(|i| tap(p, i).is_none()) { return format!(".{0}({0})", p.name); }
            let v: Vec<String> = (0..w).rev().map(|i| tap(p, i).map_or_else(|| bit(p, i), |k| if p.inout { format!("bbio{}", c.taps[k].net) } else { format!("bbi{k}") })).collect();
            format!(".{}({})", p.name, if w == 1 { v[0].clone() } else { format!("{{{}}}", v.join(", ")) })
        }).collect();
        let (ph, pc) = if params.is_empty() { (String::new(), String::new()) } else {
            (format!(" #(\n{}\n)", params.iter().map(|(n, v)| format!("  parameter {n} = {v}")).collect::<Vec<_>>().join(",\n")), format!(" #({})", params.iter().map(|(n, _)| format!(".{n}({n})")).collect::<Vec<_>>().join(", ")))
        };
        let mut t = format!("// Generated by SIMILERA from {FILE} for the board simulation: the design `{design}` and the circuit on the breadboard.\n// Not for the FPGA. Written again before each run.\nmodule {TOP}{ph} (\n{}\n);\n{}  {design}{pc} u_design ({});\nendmodule\n",
            head.join(",\n"), self.o, conn.join(", "));
        if t.contains("similera_bb_bounce") { t += BOUNCE; }
        if !c.modules.is_empty() { t += TM1638; }
        t
    }
}

/// How long a contact bounces in the model. The B3F's datasheet gives 5 ms at most (en-b3f.pdf); 2 ms is SIMILERA's choice.
pub const BOUNCE_MS: f64 = 2.0;
/// The contact opens and closes in an irregular pattern for N clocks after each change.
const BOUNCE: &str = "
module similera_bb_bounce #(parameter N = 54000) (input wire clk, input wire raw, output wire out);
  reg [31:0] left = 0;
  reg [15:0] mix = 16'hACE1;
  reg [31:0] tick = 0;
  reg last = 1'b0;
  assign out = (left != 0) ? (mix[0] ^ raw) : raw;
  always @(posedge clk) begin
    last <= raw;
    if (raw != last) begin left <= N; tick <= 0; end
    else if (left != 0) begin
      left <= left - 1;
      if (tick == N / 16) begin tick <= 0; mix <= {mix[14:0], mix[15] ^ mix[13] ^ mix[12] ^ mix[10]}; end
      else tick <= tick + 1;
    end
  end
endmodule
";
/// The TM1638 on the common module with 8 digits, 8 LEDs and 8 buttons: write data, fixed and automatic address, display on and off, read keys
/// (Titan Micro TM1638 datasheet, sections 5 to 8, read 2026-12-31 at cdn.shopify.com/s/files/1/2386/9605/files/tm1638.pdf). The brightness steps are
/// accepted and not shown. How the module is wired to the chip (digit i on address 2i, LED i on bit 0 of address 2i+1, buttons on bits 0 and 4 of the
/// four key bytes) follows from how published drivers for it address it; not checked on a module.
const TM1638: &str = "
module similera_bb_tm1638 (input wire on, input wire stb, input wire clk, input wire dio, input wire [7:0] key, output wire low, output wire [71:0] lit);
  reg [63:0] seg = 64'd0;
  reg [7:0] led = 8'd0;
  reg show = 1'b0;
  reg fixed = 1'b0;
  reg [3:0] addr = 4'd0;
  reg [6:0] sh = 7'd0;
  reg [2:0] n = 3'd0;
  reg first = 1'b1;
  reg rd = 1'b0;
  reg [5:0] r = 6'd0;
  wire [7:0] b = {dio, sh};
  wire [31:0] scan = {3'b000, key[7], 3'b000, key[3], 3'b000, key[6], 3'b000, key[2], 3'b000, key[5], 3'b000, key[1], 3'b000, key[4], 3'b000, key[0]};
  // the first byte after STB falls is a command
  always @(posedge clk or posedge stb)
    if (stb) begin n <= 3'd0; first <= 1'b1; rd <= 1'b0; end
    else begin
      sh <= b[7:1];
      n <= n + 3'd1;
      if (n == 3'd7) begin
        first <= 1'b0;
        if (first && b[7:6] == 2'b01 && b[1:0] == 2'b10) rd <= 1'b1;
      end
    end
  wire take = !stb && (n == 3'd7);
  always @(posedge clk)
    if (take) begin
      if (first) begin
        if (b[7:6] == 2'b01 && b[1:0] == 2'b00) fixed <= b[2];
        if (b[7:6] == 2'b10) show <= b[3];
        if (b[7:6] == 2'b11) addr <= b[3:0];
      end else if (!rd) begin
        if (addr[0]) led[addr[3:1]] <= b[0]; else seg[{addr[3:1], 3'b000} +: 8] <= b;
        if (!fixed) addr <= addr + 4'd1;
      end
    end
  // the keys go out on the falling edges, lowest bit first; the chip only pulls the line low
  always @(negedge clk or posedge stb)
    if (stb) r <= 6'd0; else if (rd && r != 6'd33) r <= r + 6'd1;
  wire [32:0] out = {scan, 1'b1};
  assign low = on && rd && (r != 6'd0) && (r != 6'd33) && !out[r];
  assign lit = (on && show) ? {led, seg} : 72'd0;
endmodule
";

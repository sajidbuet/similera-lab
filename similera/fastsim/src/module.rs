//! The loop that drives a design's kernels, as one WebAssembly module: it finds every clock edge itself, so clocks made inside the design, gated clocks and
//! inputs used as clocks all run. Port of `start` in `web/js/fast/engine.js` up to the bytes of the module; it writes the same bytes. Nothing runs here: where
//! the JS runs a kernel, the caller's `probe` does it.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use crate::fuse::{fused_run, Clock, Fused, Join};
use crate::skip::{self, rule_type, rules, Host, NAMES, TYPES};
use crate::wasm::{self, op::*, run_type, uleb, Asm, Ins, I32, I64};
use std::collections::HashMap;

/// Bytes of the change list.
pub const RING: u32 = 1 << 20;
pub const MAX_KERNELS: usize = 30;
/// Bytes of kernels: a larger design keeps the simple loop (the optimiser would take too long).
pub const MAX_JOIN: usize = 130_000;
/// Pages of 64 KiB behind the change list, for the table of the jump over idle clocks.
const TABLE_PAGES: u32 = 5;
const PAGE: u32 = 65536;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge { Pos, Neg, Any }
impl Edge { pub fn parse(s: &str) -> Edge { match s { "posedge" => Edge::Pos, "negedge" => Edge::Neg, _ => Edge::Any } } }

/// The blocks of one clock: `tr` runs them as a whole; `sa` samples, `pu` publishes (needed only when there is more than one kernel).
#[derive(Clone, Debug)]
pub struct Kernel { pub name: String, pub off: u32, pub four: bool, pub edge: Edge, pub tr: Vec<u8>, pub sa: Vec<u8>, pub pu: Vec<u8> }
/// Where a signal is: address, bits, bytes of one plane, the filler bits, four-state, and for a memory [bits of a word, bytes from word to word, words].
#[derive(Clone, Debug)]
pub struct Signal { pub offset: u32, pub width: u32, pub bytes: u32, pub fill: u64, pub four: bool, pub array: Option<[u32; 3]> }
/// What `build` gives: the kernels, the memory at the start and the layout. `planes`: address, bytes, bits and staging (0 or 1) of the unknown planes.
#[derive(Clone, Debug)]
pub struct Built {
    pub comb: Vec<u8>, pub kernels: Vec<Kernel>, pub image: Vec<u8>, pub total: u32, pub sig: HashMap<String, Signal>, pub regions: Option<Vec<u32>>,
    pub planes: Option<Vec<[u32; 4]>>, pub four: bool,
}

#[derive(Clone, Debug)]
pub struct Opts {
    /// name of the design's clock; logic other than edges reads it
    pub clk: String, pub clk_read: bool,
    /// the last part of the names of computed clocks; the names of the watched signals; the names of the inputs (only for `Loop::start_check`)
    pub computed: Vec<String>, pub watch: Vec<String>, pub inputs: Vec<String>,
    /// two states, with the change list of four; join the kernels; jump over idle clocks; run the optimiser; a copy of the loop for a design without unknown
    /// bits
    pub pair: bool, pub fuse: bool, pub skip: bool, pub opt: bool, pub fast: bool,
    /// the shortest jump that counts as long, and the longest wait between two tries, in clocks
    pub least: u64, pub most: i32,
    /// note why there was no jump (`Loop::stops`)
    pub debug: bool,
}
impl Default for Opts {
    fn default() -> Self {
        Opts {
            clk: "clk".into(), clk_read: true, computed: vec![], watch: vec![], inputs: vec![], pair: false, fuse: true, skip: true, opt: true, fast: true,
            least: 64, most: 1024, debug: false
        }
    }
}

/// Which kernel a function import "k"."0", "1", ... is; the number is the index in `Built::kernels`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part { Comb, Whole(usize), Sample(usize), Publish(usize) }
/// The module and what its user must know. Imports: memory "e"."m" (`pages` pages of 64 KiB, `Built::image` at address 0) and the functions `funcs`, in this
/// order, with their result types. Exports: functions half, run, init, poke, note; globals fast, where, jumps, err, ptr.
#[derive(Clone, Debug)]
pub struct Loop {
    pub bytes: Vec<u8>, pub funcs: Vec<(Part, Option<u8>)>,
    /// the change list: its address, the bytes of a record, the items in it
    pub ring_at: u32, pub rec: u32, pub items: usize, pub pages: u32,
    /// only the rising edge of the clock does anything
    pub simple: bool,
    /// the joined loop; when not, `why` has the reason, if there is one
    pub joined: bool, pub why: String,
    /// To look at after `init`: these kernels have a computed clock, and none may be active then (bit 0 at `off` is 1 for a rising edge, else 0, and with
    /// `four` bit 0 at `off + 1` is 0): "a computed clock that is active from the start".
    pub start_check: Vec<usize>,
    /// The texts for the global "where" (counted from 1; only with `Opts::debug`).
    pub stops: Vec<String>,
    /// numbers of the joined loop: unknown planes looked at, slots, accesses left in memory, instructions; of the probe: instructions, slots that can move
    pub stats: [usize; 6],
}

/// Runs the logic kernel on paper: sets the bytes [(address, value)] in the memory, runs the kernel, and returns the memory's bytes at the addresses of the
/// second list. The memory starts as `Built::image` and stays as it is between two calls; afterwards the caller needs a fresh one.
pub type RunLogic<'a> = dyn FnMut(&[(u32, u8)], &[u32]) -> Result<Vec<u8>, String> + 'a;

/// The module of the loop. An error means: this design cannot run in the engine. (When the runtime refuses the joined loop, for example because it has too many
/// variables, call this again with `fuse: false`, as `instantiate` in engine.js does.)
pub fn module(b: &Built, o: &Opts, probe: &mut RunLogic) -> Result<Loop, String> {
    let find = |n: &str| b.sig.get(n).ok_or_else(|| format!("no signal {n}"));
    if b.kernels.len() > MAX_KERNELS { return Err(format!("too many clocks ({})", b.kernels.len())); }
    let ring_at = b.total.checked_add(64 + PAGE - 1).filter(|e| *e < 1 << 30).ok_or("the design needs too much memory")? & !(PAGE - 1);
    let pages = (ring_at + RING) / PAGE + TABLE_PAGES;
    // the kernels in the order of the imports
    let many = b.kernels.len() > 1; let mut funcs = vec![(Part::Comb, run_type(&b.comb)?)]; let mut at = vec![[0u32; 3]; b.kernels.len()];
    for (i, k) in b.kernels.iter().enumerate() {
        for (n, (part, code)) in [(Part::Whole(i), &k.tr), (Part::Sample(i), &k.sa), (Part::Publish(i), &k.pu)].into_iter().enumerate()
            .take(if many { 3 } else { 1 }) { at[i][n] = funcs.len() as u32; funcs.push((part, run_type(code)?)); }
    }
    let clk = b.sig.get(&o.clk).map(|s| s.offset); let on_clk = |k: &Kernel| Some(k.off) == clk;
    let mut clocks: Vec<Clock> = vec![];
    for k in &b.kernels {
        match clocks.iter_mut().find(|c| c.off == k.off) { Some(c) => c.four = k.four, None => clocks.push(Clock { off: k.off, four: k.four }) }
    }
    // a clock that reaches a block through a submodule's port is a copy: the logic must run after each clock edge then
    let mut clk_read = o.clk_read;
    if let (Some(c), false) = (clk, clk_read) {
        let others: Vec<u32> = b.kernels.iter().filter(|k| k.off != c).map(|k| k.off).collect();
        let filler = b.image.get(c as usize + 1).copied().unwrap_or(0) & 254;
        let mut levels = |v: u8| -> Result<Vec<u8>, String> {
            let mut set = vec![(c, v)]; if b.four { set.push((c + 1, filler)); } Ok(probe(&set, &others)?.into_iter().map(|q| q & 1).collect())
        };
        clk_read = levels(0)? != levels(1)?;
    }
    let own = b.kernels.iter().position(|k| on_clk(k) && k.edge == Edge::Pos);
    let simple = !clk_read && own.is_some() && !b.kernels.iter().any(|k| on_clk(k) && k.edge != Edge::Pos);

    // the watched items: value planes, and the unknown planes in four-state mode (an empty one for `pair`)
    let mut items: Vec<(u32, u64)> = vec![];
    for n in &o.watch {
        let s = find(n)?; if s.width > 64 { return Err(format!("signal wider than 64 bits: {n}")); }
        let m = if s.width == 64 { u64::MAX } else { (1 << s.width) - 1 };
        items.push((s.offset, m)); if b.four { items.push((s.offset + s.width.div_ceil(8), m)); } else if o.pair { items.push((s.offset, 0)); }
    }
    let rec = 8 + 8 * items.len() as u32; let ring_end = (ring_at + RING).checked_sub(rec).ok_or("too many watched signals")?;
    // the globals: the last level of each clock, the error flag, the end of the change list, the last value of each item, the limit of the jump, and three
    // counters
    let g_err = clocks.len() as u32; let (g_ptr, g_w) = (g_err + 1, g_err + 2); let g_n = g_w + items.len() as u32;
    let (g_jumps, g_why, g_fast) = (g_n + 1, g_n + 2, g_n + 3); let f = Funcs { first: funcs.len() as u32 };

    let size = b.comb.len() + b.kernels.iter().map(|k| k.tr.len()).sum::<usize>();
    let mut why = if o.fuse && size > MAX_JOIN { format!("fuse: too large, {size} bytes") } else { String::new() }; let mut fused: Option<Fused> = None;
    if let (true, true, Some(regions), Some(clk_off)) = (o.fuse, why.is_empty(), &b.regions, clk) {
        let host = Host { f0: f.rules(), g_n, g_why: if o.debug { g_why } else { 0 } };
        let j = Join { kernels: &b.kernels, comb: &b.comb, clocks: &clocks, image: &b.image, regions, planes: b.planes.as_deref().filter(|_| o.fast && b.four),
            clk_off, own: own.unwrap_or(0), rise: simple, clk_read, items: &items, rec, ring_at, ring_end,
            g_err, g_ptr, g_w, g_jumps, g_fast, skip: o.skip, table: ring_at + RING, table_end: ring_at + RING + TABLE_PAGES * PAGE, least: o.least, most: o
                .most, host, opt: o.opt };
        match deep(|| fused_run(&j)) { Ok(r) => fused = Some(r), Err(e) if e.starts_with("fuse: ") => why = e, Err(e) => return Err(e) }
    }

    let s = Simple { b, at: &at, funcs: &funcs, clocks: &clocks, items: &items, f, rec, ring_end, g_err, g_ptr, g_w };
    let mut bodies: Vec<(u32, Vec<u8>)> = vec![(5, s.detect()), (3, s.settle()), (3, s.half(clk, clk_read)),
        (4, match &fused { Some(r) => r.bytes.clone(), None => s.run(own.filter(|_| simple)) }), (0, s.init()), (0, s.poke()), (4, s.note())];
    let probe_code = fused.as_ref().and_then(|r| r.probe.as_ref());
    if let Some(p) = probe_code {
        for (n, c) in NAMES.iter().zip(rules(f.rules(), g_n)) { bodies.push((SHAPES.len() as u32 + rule_type(n), c)); }
        bodies.push((SHAPES.len() as u32 + skip::PROBE_TYPE, p.bytes.clone()));
    }

    let mut m = b"\0asm\x01\0\0\0".to_vec(); section(&mut m, 1, SHAPES.iter().chain(&TYPES).map(|t| t.to_vec()));
    let import = |i: usize, t: Option<u8>| {
        let mut o = text("k"); o.extend(text(&i.to_string())); o.extend([0, match t { None => 0, Some(I32) => 1, _ => 2 }]); o
    };
    section(&mut m, 2, std::iter::once({ let mut o = text("e"); o.extend(text("m")); o.extend([2, 0, 1]); o })
        .chain(funcs.iter().enumerate().map(|(i, q)| import(i, q.1))));
    section(&mut m, 3, bodies.iter().map(|q| number(q.0)));
    let global = |t: u8, v: i64| { let mut o = vec![t, 1]; if t == I64 { Ins::I64(v) } else { Ins::I32(v as i32) }.emit(&mut o); o.push(END); o };
    let values = clocks.iter().map(|_| (I32, 0)).chain([(I32, 0), (I32, ring_at as i64)]).chain(items.iter().map(|_| (I64, -1)))
        .chain([(I64, 0), (I32, 0), (I32, 0), (I32, 0)]);
    section(&mut m, 6, values.map(|(t, v)| global(t, v)));
    let export = |n: &str, kind: u8, i: u32| { let mut o = text(n); o.push(kind); o.extend(number(i)); o };
    section(&mut m, 7, [("half", 0, f.half()), ("run", 0, f.run()), ("init", 0, f.init()), ("poke", 0, f.poke()), ("note", 0, f.note()), ("fast", 3, g_fast),
        ("where", 3, g_why), ("jumps", 3, g_jumps), ("err", 3, g_err), ("ptr", 3, g_ptr)].into_iter().map(|(n, k, i)| export(n, k, i)));
    section(&mut m, 10, bodies.iter().map(|(_, c)| { let mut o = number(c.len() as u32); o.extend(c); o }));

    let (stops, stats) = match &fused {
        Some(r) => {
            let p = r.probe.as_ref(); (p.map_or(vec![], |p| p.why.clone()), [r.masks, r.slots, r.kept, r.ins, p.map_or(0, |p| p.ins), p.map_or(0, |p| p.hot)])
        }
        None => (vec![], [0; 6])
    };
    Ok(Loop {
        bytes: m, funcs, ring_at, rec, items: items.len(), pages, simple, joined: fused.is_some(), why, start_check: start_check(b, o, clk), stops, stats
    })
}

/// The kernels whose computed clock must not be active after `init`: the ones the design check named, or, if none of them has a kernel, all but the clock and
/// the inputs.
fn start_check(b: &Built, o: &Opts, clk: Option<u32>) -> Vec<usize> {
    if o.computed.is_empty() { return vec![]; }
    let named = |off: u32| b.sig.iter().any(|(n, s)| s.offset == off && o.computed.iter().any(|c| n.rsplit('.').next() == Some(c)));
    let input = |off: u32| o.inputs.iter().any(|n| b.sig.get(n).is_some_and(|s| s.offset == off));
    let all = !b.kernels.iter().any(|k| named(k.off));
    b.kernels.iter().enumerate().filter(|(_, k)| Some(k.off) != clk && !input(k.off) && (all || named(k.off))).map(|(i, _)| i).collect()
}

/// Runs `f` where deep recursion is no problem: the expressions of a large design are nested deeply, and a full stack would end the program.
fn deep<T: Send>(f: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    if cfg!(target_family = "wasm") { return f(); }
    std::thread::scope(|s| match std::thread::Builder::new().stack_size(512 << 20).spawn_scoped(s, f) {
        Ok(h) => h.join().unwrap_or_else(|_| Err("fuse: the optimiser stopped".into())), Err(e) => Err(format!("fuse: {e}"))
    })
}

/// The function types 0 to 5; those of `skip::TYPES` follow. (5 is the same as 1: `detect` has its own.)
const SHAPES: [&[u8]; 6] = [&[96, 0, 0], &[96, 0, 1, I32], &[96, 0, 1, I64], &[96, 1, I32, 0], &[96, 1, I32, 1, I32], &[96, 0, 1, I32]];
fn number(n: u32) -> Vec<u8> { let mut o = vec![]; uleb(&mut o, n as u64); o }
fn text(s: &str) -> Vec<u8> { let mut o = number(s.len() as u32); o.extend(s.as_bytes()); o }
/// A section with a list of entries.
fn section(m: &mut Vec<u8>, id: u8, list: impl Iterator<Item = Vec<u8>>) {
    let (mut n, mut c) = (0, vec![]); for q in list { n += 1; c.extend(q); } let n = number(n); m.push(id); uleb(m, (n.len() + c.len()) as u64); m.extend(n);
    m.extend(c);
}

/// The numbers of the module's own functions; the imports come first.
#[derive(Clone, Copy)]
struct Funcs { first: u32 }
impl Funcs {
    fn detect(self) -> u32 { self.first } fn settle(self) -> u32 { self.first + 1 } fn half(self) -> u32 { self.first + 2 }
    fn run(self) -> u32 { self.first + 3 }
    fn init(self) -> u32 { self.first + 4 } fn poke(self) -> u32 { self.first + 5 } fn note(self) -> u32 { self.first + 6 }
    fn rules(self) -> u32 { self.first + 7 }
}

/// The plain functions, which call the kernels.
struct Simple<'a> {
    b: &'a Built, at: &'a [[u32; 3]], funcs: &'a [(Part, Option<u8>)], clocks: &'a [Clock], items: &'a [(u32, u64)], f: Funcs, rec: u32, ring_end: u32,
    g_err: u32, g_ptr: u32, g_w: u32
}
fn body(locals: &[u8], c: &mut Asm) -> Vec<u8> { c.end(); let mut o = vec![]; wasm::locals(&mut o, locals); c.emit(&mut o); o }
impl Simple<'_> {
    fn kernel(&self, c: &mut Asm, f: u32) { c.call(f); if self.funcs[f as usize].1.is_some() { c.op(DROP); } }
    /// detect(): bit mask of the kernels whose clock moved to its active edge (IEEE 1800-2023 table 9-2 for x and z).
    fn detect(&self) -> Vec<u8> {
        let mut c = Asm::new(); const NOW: u32 = 0; const MASK: u32 = 1;
        for (i, s) in self.clocks.iter().enumerate() {
            let i = i as u32; c.c32(0).mem(I32_LOAD8_U, s.off).c32(1).op(I32_AND);
            if s.four { c.c32(0).mem(I32_LOAD8_U, s.off + 1).c32(1).op(I32_AND).c32(1).ops(&[I32_SHL, I32_OR]); } c.tee(NOW).gget(i).op(I32_NE).iff();
            for (j, k) in self.b.kernels.iter().enumerate().filter(|(_, k)| k.off == s.off) {
                match k.edge {
                    Edge::Pos => c.gget(i).c32(1).op(I32_NE).get(NOW).c32(0).ops(&[I32_NE, I32_AND]),
                    Edge::Neg => c.gget(i).c32(0).op(I32_NE).get(NOW).c32(1).ops(&[I32_NE, I32_AND]), Edge::Any => c.c32(1)
                };
                c.gget(i).get(NOW).op(I32_AND).c32(2).ops(&[I32_AND, I32_EQZ, I32_AND]).iff().get(MASK).c32(1 << j).op(I32_OR).set(MASK).end();
            }
            c.get(NOW).gset(i).end();
        }
        c.get(MASK); body(&[I32, I32], &mut c)
    }
    /// settle(mask): sample every fired block, then publish all, settle the logic, look again.
    fn settle(&self) -> Vec<u8> {
        let mut c = Asm::new(); const MASK: u32 = 0; const COUNT: u32 = 1; c.block().lop().get(MASK).op(I32_EQZ).br_if(1);
        match self.at {
            [] => {}
            [k] => self.kernel(&mut c, k[0]),
            _ => {
                c.get(MASK).get(MASK).c32(1).ops(&[I32_SUB, I32_AND, I32_EQZ]).iff();
                for (j, k) in self.at.iter().enumerate() { c.get(MASK).c32(1 << j).op(I32_EQ).iff(); self.kernel(&mut c, k[0]); c.end(); }
                c.els();
                for part in [1, 2] {
                    for (j, k) in self.at.iter().enumerate() { c.get(MASK).c32(1 << j).op(I32_AND).iff(); self.kernel(&mut c, k[part]); c.end(); }
                }
                c.end();
            }
        }
        self.kernel(&mut c, 0);
        c.call(self.f.detect()).set(MASK).get(COUNT).c32(1).op(I32_ADD).tee(COUNT).c32(1000).op(I32_GT_S).iff().c32(1).gset(self.g_err).br(2).end();
        c.br(0).end().end();
        body(&[I32], &mut c)
    }
    /// half(level): one edge of the clock.
    fn half(&self, clk: Option<u32>, clk_read: bool) -> Vec<u8> {
        let mut c = Asm::new();
        if let Some(off) = clk {
            c.c32(0).get(0).mem(I32_STORE8, off); if self.at.is_empty() || clk_read { self.kernel(&mut c, 0); } c.call(self.f.detect()).call(self.f.settle());
        }
        body(&[], &mut c)
    }
    /// note(when): writes a record when a watched signal changed; returns 1 when the list is full.
    fn note(&self) -> Vec<u8> {
        let mut c = Asm::new(); const WHEN: u32 = 0; const V: u32 = 1;
        let item = |c: &mut Asm, (o, m): (u32, u64)| { c.c32(0).mem(I64_LOAD, o).c64(m).op(I64_AND); };
        if !self.items.is_empty() {
            for (i, q) in self.items.iter().enumerate() { item(&mut c, *q); c.gget(self.g_w + i as u32).op(I64_XOR); if i > 0 { c.op(I64_OR); } }
            c.ops(&[I64_EQZ, I32_EQZ]).iff().gget(self.g_ptr).get(WHEN).mem(I32_STORE, 0);
            for (i, q) in self.items.iter().enumerate() {
                let i = i as u32; c.gget(self.g_ptr); item(&mut c, *q); c.tee(V).mem(I64_STORE, 8 + 8 * i).get(V).gset(self.g_w + i);
            }
            c.gget(self.g_ptr).c32(self.rec as i32).op(I32_ADD).gset(self.g_ptr).end();
        }
        c.gget(self.g_ptr).c32(self.ring_end as i32).op(I32_GT_S); body(&[I64], &mut c)
    }
    /// run(n): n clocks or until the list is full; returns the clocks done. A record's time is 2 * clock + (0 rising, 1 falling edge). `own`: the only kernel
    /// that runs, if there is one.
    fn run(&self, own: Option<usize>) -> Vec<u8> {
        let mut c = Asm::new(); const LIMIT: u32 = 0; const DONE: u32 = 1; c.block().lop().get(DONE).get(LIMIT).op(I32_GE_S).br_if(1);
        match own {
            Some(k) => { c.c32(1 << k).call(self.f.settle()).get(DONE).c32(1).op(I32_SHL).call(self.f.note()); }
            None => {
                c.c32(1).call(self.f.half()).get(DONE).c32(1).op(I32_SHL).call(self.f.note());
                c.c32(0).call(self.f.half()).get(DONE).c32(1).op(I32_SHL).c32(1).op(I32_OR).call(self.f.note()).op(I32_OR);
            }
        }
        c.get(DONE).c32(1).op(I32_ADD).set(DONE).br_if(1).gget(self.g_err).br_if(1).br(0).end().end().get(DONE); body(&[I32], &mut c)
    }
    /// init(): settle at time 0 without edges.
    fn init(&self) -> Vec<u8> { let mut c = Asm::new(); self.kernel(&mut c, 0); c.call(self.f.detect()).op(DROP); body(&[], &mut c) }
    /// poke(): settle after inputs changed.
    fn poke(&self) -> Vec<u8> { let mut c = Asm::new(); self.kernel(&mut c, 0); c.call(self.f.detect()).call(self.f.settle()); body(&[], &mut c) }
}

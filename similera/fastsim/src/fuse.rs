//! Joins the kernels of a design into one function. Celox writes a kernel as a loop around a jump table (one entry per basic block) and keeps all
//! state in memory. Here each kernel becomes a control flow graph; jumps through the table become direct ones; the graph is written again as
//! plain blocks, loops and ifs (N. Ramsey, "Beyond Relooper", ICFP 2022, doi 10.1145/3547621); state with a constant address moves into locals.
//! Port of `web/js/fast/fuse.js`; it writes the same bytes. An error that starts with "fuse: " means: this design keeps the simple loop.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use crate::module::{Edge, Kernel};
use crate::simplify::{full, needs, simplify, Known};
use crate::skip::{probe, Host, Probe, NAMES};
use crate::wasm::{self, op, op::*, parse, Asm, Ins, I32, I64, VOID};
use std::collections::{HashMap, HashSet};

fn fail<T>(why: &str) -> Result<T, String> { Err(why.into()) }

/// A set of small numbers that keeps the order in which they came: that order decides the order of the code.
#[derive(Clone, Default)]
pub struct Set { pub list: Vec<u32>, bits: Vec<u64> }
impl Set {
    pub fn new(size: usize) -> Self { Set { list: vec![], bits: vec![0; size.div_ceil(64)] } }
    pub fn has(&self, v: u32) -> bool { self.bits.get(v as usize / 64).is_some_and(|b| b >> (v % 64) & 1 != 0) }
    pub fn add(&mut self, v: u32) -> bool {
        if self.has(v) { return false; } let w = v as usize / 64; if w >= self.bits.len() { self.bits.resize(w + 1, 0); } self.bits[w] |= 1 << (v % 64);
        self.list.push(v); true
    }
    pub fn len(&self) -> usize { self.list.len() }
    pub fn is_empty(&self) -> bool { self.list.is_empty() }
}

/// Bytes read by a load, and whether it extends the sign.
fn load_size(q: u8) -> Option<(u32, bool)> {
    Some(match q { I32_LOAD => (4, false), I64_LOAD => (8, false), I32_LOAD8_S | I64_LOAD8_S => (1, true), I32_LOAD8_U | I64_LOAD8_U => (1, false),
        I32_LOAD16_S | I64_LOAD16_S => (2, true),
        I32_LOAD16_U | I64_LOAD16_U => (2, false), I64_LOAD32_S => (4, true), I64_LOAD32_U => (4, false), _ => return None })
}
fn store_size(q: u8) -> Option<u32> {
    Some(match q { I32_STORE | I64_STORE32 => 4, I64_STORE => 8, I32_STORE8 | I64_STORE8 => 1, I32_STORE16 | I64_STORE16 => 2, _ => return None })
}

/// How many values an instruction inside a basic block takes from the stack and puts there.
pub fn effect(i: &Ins) -> Result<(usize, usize), String> {
    let q = i.op();
    Ok(match i {
        Ins::Typed(..) => (0, 1), Ins::Pre(op::PREFIX_FC, MEMORY_COPY | MEMORY_FILL, _) => (3, 0),
        Ins::Pre(_, s, _) => return Err(format!("fuse: opcode {q} {s}")),
        _ => match q {
            LOCAL_GET | GLOBAL_GET | I32_CONST..=F64_CONST => (0, 1), LOCAL_SET | GLOBAL_SET | DROP => (1, 0), NOP => (0, 0), SELECT => (3, 1),
            LOCAL_TEE | I32_EQZ | I64_EQZ | I32_CLZ..=I32_POPCNT | I64_CLZ..=I64_POPCNT | I32_WRAP_I64 | I64_EXTEND_I32_S | I64_EXTEND_I32_U
                | I32_EXTEND8_S..=I64_EXTEND32_S => (1, 1),
            _ if load_size(q).is_some() => (1, 1), _ if store_size(q).is_some() => (2, 0), I32_EQ..=I64_ROTR => (2, 1),
            _ => return Err(format!("fuse: opcode {q}")),
        },
    })
}
/// The type of the value an instruction gives; `st`: the types on the stack before it.
fn type_of(i: &Ins, st: &[u8], locals: &[u8]) -> Result<u8, String> {
    Ok(match i {
        Ins::Idx(LOCAL_GET | LOCAL_TEE, l) => *locals.get(*l as usize).ok_or("a local without a type")?, Ins::Typed(_, _, t) => *t,
        Ins::Idx(GLOBAL_GET, _) => I32,
        _ => match i.op() {
            SELECT => st[st.len() - 3],
            I32_CONST | I32_LOAD | I32_LOAD8_S..=I32_LOAD16_U | I32_EQZ..=I32_ROTR | I32_WRAP_I64 | I32_EXTEND8_S | I32_EXTEND16_S => I32, _ => I64
        },
    })
}

/// How a basic block ends: a jump, a jump that looks at the value on top of the stack, a jump through a table (and where it goes for any other value), the end.
#[derive(Clone, Debug, PartialEq)]
pub enum Term { Br(usize), If(usize, usize), Sw(Vec<usize>, usize), Ret }
impl Term {
    pub fn succ(&self) -> Vec<usize> {
        match self { Term::Br(a) => vec![*a], Term::If(a, b) => vec![*a, *b], Term::Sw(l, d) => l.iter().copied().chain([*d]).collect(), Term::Ret => vec![] }
    }
    fn map(&self, f: impl Fn(usize) -> usize) -> Term {
        match self {
            Term::Br(a) => Term::Br(f(*a)), Term::If(a, b) => Term::If(f(*a), f(*b)), Term::Sw(l, d) => Term::Sw(l.iter().map(|a| f(*a)).collect(), f(*d)),
            Term::Ret => Term::Ret
        }
    }
}
/// The control flow graph of a function: the instructions and the end of every basic block. The stack is empty on every edge.
pub struct Graph { pub locals: Vec<u8>, pub ins: Vec<Vec<Ins>>, pub term: Vec<Term>, pub entry: usize }

/// An open block, loop or if while the graph is built.
struct Open {
    kind: Kind,
    /// where a jump to its label goes, and where the code after it goes on
    to: usize, end: usize,
    /// the else branch, until it is reached
    no: Option<usize>,
    /// the local with the value it gives
    res: Option<(u32, u8)>,
    /// the values that wait below it: the locals that keep them, and their types
    under: Vec<(u32, u8)>,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind { Fn, Block, Loop, If, Dead }

/// `cur`: the block being filled, none after a jump; `st`: the types on the stack.
struct Builder { locals: Vec<u8>, ins: Vec<Vec<Ins>>, term: Vec<Option<Term>>, cur: Option<usize>, st: Vec<u8>, open: Vec<Open> }
impl Builder {
    fn block(&mut self) -> usize { self.ins.push(vec![]); self.term.push(None); self.ins.len() - 1 }
    fn fresh(&mut self, t: u8) -> u32 { self.locals.push(t); self.locals.len() as u32 - 1 }
    fn put(&mut self, i: Ins) { if let Some(c) = self.cur { self.ins[c].push(i); } }
    fn end(&mut self, t: Term) { if let Some(c) = self.cur { self.term[c] = Some(t); } }
    fn dead(&mut self) { self.cur = None; self.st.clear(); }
    /// Leaves with the value of the block at `level` on top (if it has one); what lies under it is dropped.
    fn leave(&mut self, level: usize, to_start: bool) -> Result<(), String> {
        let c = &self.open[level]; let mut n = self.st.len();
        if let (true, Some((l, _))) = (c.kind != Kind::Fn && !to_start, c.res) {
            if n == 0 { return fail("fuse: stack"); } self.put(Ins::Idx(LOCAL_SET, l)); n -= 1;
        }
        for _ in 0..n { self.put(Ins::Op(DROP)); } Ok(())
    }
    fn level(&self, l: u32) -> Result<usize, String> { self.open.len().checked_sub(1 + l as usize).ok_or("fuse: label".into()) }
    /// Values that wait on the stack while a block runs, and the value a block gives, go through locals, so every edge of the graph has an empty stack.
    fn enter(&mut self, mut c: Open, i: &Ins) -> Result<(), String> {
        let Ins::Block(_, t) = i else { return fail("fuse: block type") };
        if *t != VOID { if c.kind == Kind::Loop { return fail("fuse: loop with a value"); } c.res = Some((self.fresh(*t), *t)); }
        for t in std::mem::take(&mut self.st) { let l = self.fresh(t); c.under.push((l, t)); }
        for (l, _) in c.under.iter().rev() { self.put(Ins::Idx(LOCAL_SET, *l)); } self.open.push(c); Ok(())
    }
    fn close(&mut self, c: Open) {
        if c.kind != Kind::Loop { self.cur = Some(c.end); } if self.cur.is_none() { return; }
        self.st = c.under.iter().map(|q| q.1).collect(); for (l, _) in &c.under { self.put(Ins::Idx(LOCAL_GET, *l)); }
        if let Some((l, t)) = c.res { self.put(Ins::Idx(LOCAL_GET, l)); self.st.push(t); }
    }
    fn code(&mut self, code: &[Ins], exit: usize) -> Result<(), String> {
        let new = |kind, to, end| Open { kind, to, end, no: None, res: None, under: vec![] };
        for i in code {
            let q = i.op();
            if self.cur.is_none() && q != END && q != ELSE { if matches!(q, BLOCK | LOOP | IF) { self.open.push(new(Kind::Dead, exit, exit)); } continue; }
            match q {
                BLOCK => { let e = self.block(); self.enter(new(Kind::Block, e, e), i)?; }
                LOOP => { let s = self.block(); self.enter(new(Kind::Loop, s, s), i)?; self.end(Term::Br(s)); self.cur = Some(s); }
                IF => {
                    self.st.pop(); let (no, e) = (self.block(), self.block()); let mut c = new(Kind::If, e, e); c.no = Some(no);
                    let cond = if self.st.is_empty() { None } else { Some(self.fresh(I32)) }; // the condition lies on top of the waiting values
                    if let Some(l) = cond { self.put(Ins::Idx(LOCAL_SET, l)); } self.enter(c, i)?; if let Some(l) = cond { self.put(Ins::Idx(LOCAL_GET, l)); }
                    let yes = self.block(); self.end(Term::If(yes, no)); self.cur = Some(yes);
                }
                ELSE => {
                    let at = self.level(0)?; let c = &mut self.open[at]; if c.kind == Kind::Dead { continue; }
                    let (no, e) = (c.no.take().ok_or("fuse: else without if")?, c.end);
                    if self.cur.is_some() { self.leave(at, false)?; self.end(Term::Br(e)); } self.cur = Some(no); self.st.clear();
                }
                END => {
                    let at = self.level(0)?; let kind = self.open[at].kind; if kind == Kind::Dead { self.open.pop(); continue; }
                    if kind == Kind::Loop { if self.cur.is_some() && !self.st.is_empty() { return fail("fuse: loop with a value"); } }
                    else if self.cur.is_some() { self.leave(at, false)?; let e = self.open[at].end; self.end(Term::Br(e)); }
                    let Some(c) = self.open.pop() else { break }; if kind == Kind::Fn { return Ok(()); }
                    if let Some(no) = c.no { if c.res.is_some() { return fail("fuse: if without else"); } self.term[no] = Some(Term::Br(c.end)); }
                    self.close(c);
                }
                BR => {
                    let Ins::Idx(_, l) = i else { continue }; let at = self.level(*l)?; self.leave(at, self.open[at].kind == Kind::Loop)?;
                    self.end(Term::Br(self.open[at].to)); self.dead();
                }
                BR_IF => {
                    let Ins::Idx(_, l) = i else { continue }; self.st.pop(); let to = self.open[self.level(*l)?].to; let n = self.block();
                    if !self.st.is_empty() { return fail("fuse: br_if with values"); } self.end(Term::If(to, n)); self.cur = Some(n);
                }
                BR_TABLE => {
                    let Ins::Table(l, d) = i else { continue }; self.st.pop(); if !self.st.is_empty() { return fail("fuse: br_table with values"); }
                    let to = |l: &u32| self.level(*l).map(|at| self.open[at].to); let t = Term::Sw(l.iter().map(to).collect::<Result<_, _>>()?, to(d)?);
                    self.end(t); self.dead();
                }
                RETURN => { self.leave(0, false)?; self.end(Term::Br(exit)); self.dead(); }
                UNREACHABLE => { self.end(Term::Ret); self.dead(); }
                _ => {
                    let (a, b) = effect(i)?; if self.st.len() < a { return fail("fuse: stack"); }
                    if i.local().is_some_and(|l| l as usize >= self.locals.len()) { return fail("a local without a type"); }
                    let t = if b > 0 { Some(type_of(i, &self.st, &self.locals)?) } else { None };
                    self.st.truncate(self.st.len() - a); self.st.extend(t); self.put(i.clone());
                }
            }
        }
        if self.cur.is_some() && self.open.len() == 1 { self.leave(0, false)?; self.end(Term::Br(exit)); } Ok(())
    }
}
/// The graph of a kernel.
fn graph(bytes: &[u8]) -> Result<Graph, String> {
    let mut m = parse(bytes)?; if m.codes.len() != 1 || !m.imports.is_empty() || !m.other.is_empty() { return fail("fuse: more than one function"); }
    let c = m.codes.remove(0); graph_of(&c.code, c.locals)
}
pub fn graph_of(code: &[Ins], locals: Vec<u8>) -> Result<Graph, String> {
    let mut b = Builder { locals, ins: vec![], term: vec![], cur: None, st: vec![], open: vec![] }; let entry = b.block(); let exit = b.block();
    b.cur = Some(entry); b.term[exit] = Some(Term::Ret);
    b.open.push(Open { kind: Kind::Fn, to: exit, end: exit, no: None, res: None, under: vec![] }); b.code(code, exit)?;
    let mut g = Graph { locals: b.locals, ins: b.ins, term: b.term.into_iter().map(|t| t.unwrap_or(Term::Br(exit))).collect(), entry }; thread(&mut g); Ok(g)
}

/// The number of the jump table's entry that block `ins` leaves in local `v`: `None` when it does not set it, `Some(None)` when that is no constant.
fn last_value(ins: &[Ins], v: u32) -> Option<Option<i64>> {
    let k = ins.iter().rposition(|i| matches!(i, Ins::Idx(LOCAL_SET | LOCAL_TEE, l) if *l == v))?;
    Some(match (&ins[k], k.checked_sub(1).map(|p| &ins[p])) { (Ins::Idx(LOCAL_SET, _), Some(Ins::I64(c))) => Some(*c), _ => None })
}
/// Jumps through a table with a known index become direct jumps; empty blocks go.
fn thread(g: &mut Graph) {
    for _ in 0..50 {
        let mut moved = false;
        for b in 0..g.term.len() {
            let hop = |mut t: usize| { for _ in 0..1000 { match g.term[t] { Term::Br(n) if g.ins[t].is_empty() && n != t => t = n, _ => break } } t };
            let t = g.term[b].map(hop); if t != g.term[b] { g.term[b] = t; moved = true; }
        }
        let live = reach(g); let mut pre: Vec<Vec<usize>> = vec![vec![]; g.term.len()];
        for &k in &live { let mut s = g.term[k].succ(); s.sort_unstable(); s.dedup(); for s in s { pre[s].push(k); } }
        for &k in &live {
            let Term::Br(t) = g.term[k] else { continue }; let Term::Sw(list, other) = &g.term[t] else { continue };
            let [Ins::Idx(LOCAL_GET, v), Ins::Op(I32_WRAP_I64)] = g.ins[t][..] else { continue };
            // the table's variable at the end of the block; followed back through single predecessors when the block does not set it
            let (mut c, mut q) = (None, k);
            for _ in 0..200 { c = last_value(&g.ins[q], v); if c.is_some() { break; } let [p] = pre[q][..] else { break }; q = p; }
            if let Some(Some(c)) = c { let to = *usize::try_from(c).ok().and_then(|c| list.get(c)).unwrap_or(other); g.term[k] = Term::Br(to); moved = true; }
        }
        if !moved { break; }
    }
}
/// The blocks that can be reached, in the order they are found.
pub fn reach(g: &Graph) -> Vec<usize> {
    let mut seen = vec![false; g.term.len()]; seen[g.entry] = true; let (mut o, mut st) = (vec![g.entry], vec![g.entry]);
    while let Some(k) = st.pop() { for s in g.term[k].succ() { if !seen[s] { seen[s] = true; o.push(s); st.push(s); } } } o
}

/// The graph as structured code. Blocks have the numbers of a reverse postorder here; `kids`: the dominator tree; `cx`: the open labels.
struct Structure<'a> {
    g: &'a Graph, order: Vec<usize>, num: Vec<usize>, head: Vec<bool>, merge: Vec<bool>, kids: Vec<Vec<usize>>, cx: Vec<Label>, out: Vec<Ins>
}
#[derive(Clone, Copy, PartialEq)]
enum Label { Loop(usize), Block(usize), If }
impl Structure<'_> {
    fn label(&self, l: Label) -> Result<u32, String> { self.cx.iter().rev().position(|q| *q == l).map(|n| n as u32).ok_or("fuse: no label".into()) }
    fn jump(&mut self, from: usize, to: usize) -> Result<(), String> {
        let l = if to <= from { Label::Loop(to) } else if self.merge[to] { Label::Block(to) } else { return self.tree(to); }; let l = self.label(l)?;
        self.out.push(Ins::Idx(BR, l)); Ok(())
    }
    fn tree(&mut self, x: usize) -> Result<(), String> {
        let mut ys: Vec<usize> = self.kids[x].iter().copied().filter(|k| self.merge[*k]).collect(); ys.sort_unstable();
        if !self.head[x] { return self.within(x, &ys); }
        self.out.push(Ins::Block(LOOP, VOID)); self.cx.push(Label::Loop(x)); self.within(x, &ys)?; self.cx.pop(); self.out.push(Ins::Op(END)); Ok(())
    }
    fn within(&mut self, x: usize, ys: &[usize]) -> Result<(), String> {
        if let Some((y, rest)) = ys.split_last() {
            self.out.push(Ins::Block(BLOCK, VOID)); self.cx.push(Label::Block(*y)); self.within(x, rest)?; self.cx.pop(); self.out.push(Ins::Op(END));
            return self.tree(*y);
        }
        let g = self.g; let b = self.order[x]; self.out.extend_from_slice(&g.ins[b]);
        match &g.term[b] {
            Term::Br(t) => self.jump(x, self.num[*t]),
            Term::If(yes, no) => {
                self.out.push(Ins::Block(IF, VOID)); self.cx.push(Label::If); self.jump(x, self.num[*yes])?; self.out.push(Ins::Op(ELSE));
                self.jump(x, self.num[*no])?; self.cx.pop(); self.out.push(Ins::Op(END)); Ok(())
            }
            Term::Sw(l, d) => {
                let to = |s: &usize| { let n = self.num[*s]; self.label(if n <= x { Label::Loop(n) } else { Label::Block(n) }) };
                let t = Ins::Table(l.iter().map(to).collect::<Result<_, _>>()?, to(d)?); self.out.push(t); Ok(())
            }
            Term::Ret => { self.out.push(Ins::Idx(BR, self.cx.len() as u32)); Ok(()) }
        }
    }
}
/// The graph as structured code; the end of the function falls out at the end.
pub fn structured(g: &Graph) -> Result<Vec<Ins>, String> {
    let n = g.term.len(); let (mut order, mut seen) = (vec![], vec![false; n]); let mut st = vec![(g.entry, g.term[g.entry].succ(), 0)]; seen[g.entry] = true;
    while let Some((b, ss, i)) = st.last_mut() {
        if *i < ss.len() { let s = ss[*i]; *i += 1; if !seen[s] { seen[s] = true; st.push((s, g.term[s].succ(), 0)); } } else { order.push(*b); st.pop(); }
    }
    order.reverse(); let len = order.len(); let mut num = vec![usize::MAX; n]; for (i, b) in order.iter().enumerate() { num[*b] = i; }
    let mut preds: Vec<Vec<usize>> = vec![vec![]; len];
    for (i, b) in order.iter().enumerate() { let mut s = g.term[*b].succ(); s.sort_unstable(); s.dedup(); for s in s { preds[num[s]].push(i); } }
    // immediate dominators
    const NO: usize = usize::MAX; let mut idom = vec![NO; len]; idom[0] = 0;
    loop {
        let mut changed = false;
        for i in 1..len {
            let mut d = NO;
            for &p in &preds[i] {
                if idom[p] == NO { continue; } if d == NO { d = p; continue; } let (mut a, mut b) = (p, d);
                while a != b { while a > b { a = idom[a]; } while b > a { b = idom[b]; } } d = a;
            }
            if idom[i] != d { idom[i] = d; changed = true; }
        }
        if !changed { break; }
    }
    let dominates = |a: usize, mut b: usize| { while b > a { b = idom[b]; } a == b };
    let (mut head, mut merge, mut kids) = (vec![false; len], vec![false; len], vec![vec![]; len]);
    for i in 0..len {
        if i > 0 { kids[idom[i]].push(i); } let mut forward = 0;
        for &p in &preds[i] { if p >= i { if !dominates(i, p) { return fail("fuse: a jump into a loop"); } head[i] = true; } else { forward += 1; } }
        if forward > 1 { merge[i] = true; }
    }
    for (i, b) in order.iter().enumerate() { if let t @ Term::Sw(..) = &g.term[*b] { for s in t.succ() { if num[s] > i { merge[num[s]] = true; } } } }
    let mut s = Structure { g, order, num, head, merge, kids, cx: vec![], out: vec![Ins::Block(BLOCK, VOID)] }; s.tree(0)?; s.out.push(Ins::Op(END)); Ok(s.out)
}
/// Drops `br 0` right before the end of a block (not of a loop), and else branches with nothing in them.
pub fn tidy(c: Vec<Ins>) -> Vec<Ins> {
    let mut o: Vec<Ins> = Vec::with_capacity(c.len());
    for i in c {
        let q = i.op();
        if q == END || q == ELSE {
            while let Some(Ins::Idx(BR, 0)) = o.last() {
                let mut depth = 0;
                let start = o[..o.len() - 1].iter().rev().map(Ins::op).find(|q| match *q {
                    END => { depth += 1; false } BLOCK | LOOP | IF => { depth -= 1; depth < 0 } _ => false
                });
                if start == Some(LOOP) { break; } o.pop();
            }
            if q == END && matches!(o.last(), Some(Ins::Op(ELSE))) { o.pop(); }
        }
        o.push(i);
    }
    o
}
/// One kernel as code for a function whose first free local is `base`, and the types of its locals; those read before they are written start at 0, as in a
/// fresh call.
fn inline(bytes: &[u8], base: u32) -> Result<(Vec<Ins>, Vec<u8>), String> {
    let g = graph(bytes)?; let live = reach(&g); let n = g.locals.len(); let mut def = vec![Set::default(); g.term.len()]; let mut used = def.clone();
    for &k in &live {
        let (mut u, mut d) = (Set::new(n), Set::new(n));
        for i in &g.ins[k] { match i { Ins::Idx(LOCAL_GET, l) => if !d.has(*l) { u.add(*l); }, Ins::Idx(LOCAL_SET | LOCAL_TEE, l) => { d.add(*l); } _ => {} } }
        def[k] = d; used[k] = u;
    }
    loop {
        let mut changed = false;
        for &k in live.iter().rev() {
            for t in g.term[k].succ() {
                if t == k { continue; } let next = std::mem::take(&mut used[t]); for v in &next.list { if !def[k].has(*v) { changed |= used[k].add(*v); } }
                used[t] = next;
            }
        }
        if !changed { break; }
    }
    let mut c = Asm::new(); for l in &used[g.entry].list { if g.locals.get(*l as usize) == Some(&I64) { c.c64(0) } else { c.c32(0) }.set(*l); }
    c.0.extend(structured(&g)?);
    let mut code = tidy(c.0); for i in &mut code { if let Ins::Idx(LOCAL_GET..=LOCAL_TEE, l) = i { *l += base; } } Ok((code, g.locals))
}

/// The lowest n bits.
fn ones(n: u32) -> u64 { if n >= 64 { u64::MAX } else { (1 << n) - 1 } }
/// The number of bits of a mask that is a run of ones from bit 0; 0 for any other number.
fn low(v: i64) -> u32 { let v = v as u64; if v & v.wrapping_add(1) == 0 { 64 - v.leading_zeros() } else { 0 } }
/// Address constant, load of 8 bytes, shift right by s, set t, get t, mask: the load starts s / 8 bytes later.
fn shorten(c: &mut [Ins]) {
    for k in 1..c.len().saturating_sub(6) {
        let [Ins::I32(a), Ins::Mem(I64_LOAD, ..), Ins::I64(s), Ins::Op(I64_SHR_U), Ins::Idx(LOCAL_SET, t), Ins::Idx(LOCAL_GET, u), Ins::I64(_),
            Ins::Op(I64_AND)] = &c[k - 1..k + 7] else { continue };
        if t != u || !(0..64).contains(s) || !matches!(c.get(k + 7), Some(Ins::Idx(LOCAL_SET, v)) if v == t) { continue; }
        let (a, s) = (*a, *s); c[k - 1] = Ins::I32(a.wrapping_add((s >> 3) as i32)); c[k + 1] = Ins::I64(s & 7);
    }
}
/// Clean-up after promotion: wrap and extend is a mask, a mask of a mask is one mask, a shift by 0 is nothing.
fn neat(c: impl Iterator<Item = Ins>) -> Vec<Ins> {
    let mut o: Vec<Ins> = vec![];
    for i in c {
        match (&i, &o[..]) {
            (Ins::Op(I64_EXTEND_I32_U), [.., Ins::Op(I32_WRAP_I64)]) => { o.pop(); o.extend([Ins::I64(0xffff_ffff), Ins::Op(I64_AND)]); }
            (Ins::Op(I64_AND), [.., Ins::I64(a), Ins::Op(I64_AND), Ins::I64(b)]) => { let v = a & b; o.truncate(o.len() - 3); o.extend([Ins::I64(v), i]); }
            (Ins::Op(I64_SHR_U), [.., Ins::I64(0)]) => { o.pop(); }
            _ => o.push(i),
        }
    }
    o
}

/// A memory access with a constant address: where in the code, the address, the bytes that count, and where its address constant is.
struct Fixed { at: usize, a: i64, n: i64, full: bool, op: u8, store: bool, pop: usize }
/// Any other one: the constant its address starts from, and the length of a copy, if it is known.
struct Loose { base: Option<i64>, len: Option<i64> }
/// What is known of a value on the stack: an i32 constant and where it is written, an i64 constant, or the constant an address was made from.
#[derive(Clone, Copy, Default)]
struct Val { c32: Option<(i64, usize)>, c64: Option<i64>, base: Option<i64> }

/// Every memory access of flat code. Stores to the change list are left out.
fn accesses(code: &[Ins]) -> Result<(Vec<Fixed>, Vec<Loose>), String> {
    let mut st: Vec<Val> = vec![]; let mut tag: HashMap<u32, Option<i64>> = HashMap::new(); let (mut fixed, mut loose) = (vec![], vec![]);
    for (at, i) in code.iter().enumerate() {
        match i {
            Ins::Block(..) | Ins::BlockT(..) | Ins::Op(ELSE | END) | Ins::Idx(BR | BR_IF, _) | Ins::Table(..) => st.clear(),
            Ins::Mem(q, _, off) | Ins::List(q, _, off) => {
                if let Some(n) = store_size(*q) {
                    st.pop(); let p = st.pop().unwrap_or_default();
                    match p.c32 {
                        Some((a, pop)) => fixed.push(Fixed { at, a: a + *off as i64, n: n as i64, full: false, op: *q, store: true, pop }),
                        None => if matches!(i, Ins::Mem(..)) { loose.push(Loose { base: p.base, len: None }); }
                    }
                } else {
                    let p = st.pop().unwrap_or_default(); let n = load_size(*q).ok_or_else(|| format!("fuse: opcode {q}"))?.0 as i64;
                    let m = if *q == I64_LOAD { used_bytes(&code[at + 1..]) } else { n };
                    match p.c32 {
                        Some((a, pop)) => fixed.push(Fixed { at, a: a + *off as i64, n: m, full: m == n, op: *q, store: false, pop }),
                        None => loose.push(Loose { base: p.base, len: None })
                    }
                    st.push(Val::default());
                }
            }
            Ins::Pre(PREFIX_FC, s, _) => {
                let mut arg = || st.pop().unwrap_or_default(); let (n, src, dst) = (arg(), arg(), arg());
                let mut add = |x: Val| loose.push(Loose { base: x.c32.map(|c| c.0).or(x.base), len: n.c32.map(|c| c.0) });
                add(dst); if *s == MEMORY_COPY { add(src); }
            }
            Ins::I32(v) => st.push(Val { c32: Some((*v as i64, at)), ..Val::default() }),
            Ins::I64(v) => st.push(Val { c64: Some(*v), ..Val::default() }),
            Ins::Idx(LOCAL_GET, l) => st.push(Val { base: tag.get(l).copied().flatten(), ..Val::default() }),
            Ins::Idx(LOCAL_SET, l) => { tag.insert(*l, st.pop().and_then(|v| v.base)); }
            Ins::Idx(LOCAL_TEE, l) => { tag.insert(*l, st.last().and_then(|v| v.base)); }
            Ins::Op(I64_ADD | I32_ADD) => {
                let mut arg = || st.pop().unwrap_or_default(); let (r, l) = (arg(), arg()); let c = |v: Val| v.c32.map(|c| c.0);
                st.push(Val { base: l.c64.or(c(l)).or(l.base).or(r.base).or(r.c64).or(c(r)), ..Val::default() });
            }
            Ins::Op(I32_WRAP_I64) => { let v = st.pop().unwrap_or_default(); st.push(Val { base: v.base.or(v.c64), ..Val::default() }); }
            _ => { let (p, q) = effect(i)?; st.truncate(st.len().saturating_sub(p)); st.resize(st.len() + q, Val::default()); }
        }
    }
    Ok((fixed, loose))
}
/// How many of the 8 bytes of an i64.load count, from the code after it: load, (shift right by s,) set t, get t, mask, and, set t.
fn used_bytes(next: &[Ins]) -> i64 {
    let bytes = |bits: i64| (bits + 7).div_euclid(8);
    match next {
        [Ins::Idx(LOCAL_SET, t), Ins::Idx(LOCAL_GET, u), Ins::I64(m), Ins::Op(I64_AND), Ins::Idx(LOCAL_SET, v), ..] if t == u && t == v
            && low(*m) > 0 => bytes(low(*m) as i64),
        [Ins::I64(s), Ins::Op(I64_SHR_U), Ins::Idx(LOCAL_SET, t), Ins::Idx(LOCAL_GET, u), Ins::I64(m), Ins::Op(I64_AND), Ins::Idx(LOCAL_SET, v), ..] if t == u
            && t == v && low(*m) > 0 => bytes(s.saturating_add(low(*m) as i64).min(64)),
        _ => 8,
    }
}

/// A piece of state (up to 8 bytes at address `a`) that lives in local `l` while the loop runs.
#[derive(Clone, Debug)]
pub struct Slot { pub a: i64, pub n: u32, pub l: u32, pub dirty: bool }
struct Promoted { code: Vec<Ins>, locals: Vec<u8>, enter: Vec<Ins>, leave: Vec<Ins>, slots: Vec<Slot>, kept: usize }

/// The slot with address `a`.
fn slot_at(w: &[Slot], a: i64) -> Option<usize> { w.partition_point(|w| w.a <= a).checked_sub(1).filter(|i| a < w[*i].a + w[*i].n as i64) }
/// 8, 4, 2 and 1 bytes that make up n: (offset, size).
fn pieces(n: u32) -> Vec<(u32, u32)> {
    let (mut o, mut k) = (vec![], 0); while k < n { let z = [8, 4, 2, 1].into_iter().find(|z| *z <= n - k).unwrap_or(1); o.push((k, z)); k += z; } o
}

/// Moves state with a constant address into locals. `code`: flat code of one function; `regions`: where the objects of the memory start; `first`: the first
/// free local. `enter` and `leave` copy the state in and out.
fn promote(mut code: Vec<Ins>, regions: &[i64], first: u32) -> Result<Promoted, String> {
    shorten(&mut code); let (fixed, loose) = accesses(&code)?; let total = *regions.last().ok_or("fuse: no regions")?;
    // the memory in use as intervals (start, end, must stay in memory); those that overlap become one
    let mut iv: Vec<(i64, i64, bool)> = fixed.iter().map(|s| (s.a, s.a + s.n, false)).collect();
    for d in &loose {
        let b = d.base.filter(|b| (0..total).contains(b)).ok_or("fuse: an address without a base")?;
        let i = regions.partition_point(|r| *r <= b).saturating_sub(1);
        iv.push((regions[i], regions.get(i + 1).copied().unwrap_or(i64::MAX).max(d.len.map_or(0, |n| b + n)), true));
    }
    iv.sort_by_key(|q| (q.0, q.1)); let mut parts: Vec<(i64, i64, bool)> = vec![];
    for (a, e, x) in iv { match parts.last_mut() { Some(l) if a < l.1 => { l.1 = l.1.max(e); l.2 |= x; } _ => parts.push((a, e, x)) } }
    for s in &fixed {
        if load_size(s.op).is_some_and(|q| q.1) { parts.iter_mut().find(|r| s.a >= r.0 && s.a < r.1).ok_or("an access without a place")?.2 = true; }
    }
    let mut locals = vec![I64]; let tmp = first; let mut w: Vec<Slot> = vec![];
    for r in parts.iter().filter(|r| !r.2) {
        let mut a = r.0;
        while a < r.1 { w.push(Slot { a, n: (r.1 - a).min(8) as u32, l: first + locals.len() as u32, dirty: false }); locals.push(I64); a += 8; }
    }
    let mut out: Vec<Option<Vec<Ins>>> = vec![None; code.len()]; let mut kept = loose.len();
    for s in &fixed {
        let Some(i) = slot_at(&w, s.a) else { kept += 1; continue }; let sh = (s.a - w[i].a) as u32 * 8; let got = w[i].n * 8 - sh;
        let need = s.n.max(0) as u32 * 8;
        let next = if need > got { Some(slot_at(&w, w[i].a + 8).ok_or("fuse: slot")?) } else { None }; out[s.pop] = Some(vec![]); let mut c = Asm::new();
        if !s.store {
            c.get(w[i].l); if sh > 0 { c.c64(sh as u64).op(I64_SHR_U); } if let Some(j) = next { c.get(w[j].l).c64(got as u64).ops(&[I64_SHL, I64_OR]); }
            if s.full && (next.is_some() || need < got) && need < 64 { c.c64(ones(need)).op(I64_AND); }
            if matches!(s.op, I32_LOAD | I32_LOAD8_U | I32_LOAD16_U) { c.op(I32_WRAP_I64); }
        } else {
            // the value on the stack goes to `bits` bits of slot q from bit sh on; it is shifted right by `from` before
            let mut part = |c: &mut Asm, q: usize, sh: u32, bits: u32, from: u32| {
                w[q].dirty = true; if from > 0 { c.c64(from as u64).op(I64_SHR_U); } if bits < 64 { c.c64(ones(bits)).op(I64_AND); }
                if sh == 0 && bits == w[q].n * 8 { c.set(w[q].l); return; }
                if sh > 0 { c.c64(sh as u64).op(I64_SHL); } c.get(w[q].l).c64(!(ones(bits) << sh)).ops(&[I64_AND, I64_OR]).set(w[q].l);
            };
            if matches!(s.op, I32_STORE | I32_STORE8 | I32_STORE16) { c.op(I64_EXTEND_I32_U); }
            if let Some(j) = next {
                c.set(tmp).get(tmp); part(&mut c, i, sh, got, 0); c.get(tmp); part(&mut c, j, 0, need - got, got);
            } else {
                part(&mut c, i, sh, need, 0);
            }
        }
        out[s.at] = Some(c.0);
    }
    let (mut enter, mut leave) = (Asm::new(), Asm::new());
    for w in &w {
        for (k, z) in pieces(w.n) {
            let (load, store) = match z {
                8 => (I64_LOAD, I64_STORE), 4 => (I64_LOAD32_U, I64_STORE32), 2 => (I64_LOAD16_U, I64_STORE16), _ => (I64_LOAD8_U, I64_STORE8)
            };
            let a = (w.a + k as i64) as i32;
            enter.c32(a).mem(load, 0); if k > 0 { enter.c64(8 * k as u64).ops(&[I64_SHL, I64_OR]); }
            if w.dirty { leave.c32(a).get(w.l); if k > 0 { leave.c64(8 * k as u64).op(I64_SHR_U); } leave.mem(store, 0); }
        }
        enter.set(w.l);
    }
    let code = neat(code.into_iter().zip(out).flat_map(|(i, o)| o.unwrap_or_else(|| vec![i])));
    Ok(Promoted { code, locals, enter: enter.0, leave: leave.0, slots: w, kept })
}

/// A clock signal: its address, and whether it can be unknown.
#[derive(Clone, Copy, Debug)]
pub struct Clock { pub off: u32, pub four: bool }
/// Everything `run` is made of. The names of the globals start with `g_`.
pub struct Join<'a> {
    pub kernels: &'a [Kernel], pub comb: &'a [u8], pub clocks: &'a [Clock], pub image: &'a [u8], pub regions: &'a [u32], pub planes: Option<&'a [[u32; 4]]>,
    /// address of the design's clock, and the kernel of its rising edge
    pub clk_off: u32, pub own: usize,
    /// only the rising edge does anything; logic other than edges reads the clock
    pub rise: bool, pub clk_read: bool,
    /// the watched items: address and mask; the bytes of a record; where the list starts, and where it is full
    pub items: &'a [(u32, u64)], pub rec: u32, pub ring_at: u32, pub ring_end: u32,
    pub g_err: u32, pub g_ptr: u32, pub g_w: u32, pub g_jumps: u32, pub g_fast: u32,
    /// the table of the jump over idle clocks, and the end of its memory; the shortest jump that counts as long; the longest wait between two tries
    pub skip: bool, pub table: u32, pub table_end: u32, pub least: u64, pub most: i32, pub host: Host, pub opt: bool,
}
pub struct Fused { pub bytes: Vec<u8>, pub probe: Option<Probe>, pub masks: usize, pub slots: usize, pub kept: usize, pub ins: usize }

/// The types of the function's locals; local 0 is the argument.
struct Locals(Vec<u8>);
impl Locals {
    fn add(&mut self, t: u8) -> u32 { self.0.push(t); self.0.len() as u32 - 1 }
    fn list(&mut self, n: usize, t: u8) -> Vec<u32> { (0..n).map(|_| self.add(t)).collect() }
    /// A kernel in place of a call.
    fn body(&mut self, bytes: &[u8]) -> Result<Vec<Ins>, String> { let (c, t) = inline(bytes, self.0.len() as u32)?; self.0.extend(t); Ok(c) }
}
fn at_mark(c: &[Ins], name: &str) -> Result<usize, String> { c.iter().position(|i| i.is_mark(name)).ok_or_else(|| format!("no mark {name}")) }
/// The jumps out of a piece of code lead `n` levels further out.
fn deeper(c: &[Ins], n: u32) -> Vec<Ins> { c.iter().map(|i| match i { Ins::Idx(BR_IF, l) => Ins::Idx(BR_IF, l + n), i => i.clone() }).collect() }

/// Sets `mask` to the kernels whose clock moved to its active edge, and `lev` to the new levels (IEEE 1800-2023 table 9-2 for x and z).
fn detect(d: &Join, clocks: &[(usize, Clock)], mask: u32, now: u32, lev: &[u32]) -> Vec<Ins> {
    let mut c = Asm::new(); c.c32(0).set(mask);
    for (i, s) in clocks {
        let was = lev[*i]; c.c32(s.off as i32).mem(I32_LOAD8_U, 0).c32(1).op(I32_AND);
        if s.four { c.c32(s.off as i32 + 1).mem(I32_LOAD8_U, 0).c32(1).op(I32_AND).c32(1).ops(&[I32_SHL, I32_OR]); }
        c.set(now).get(now).get(was).op(I32_NE).iff();
        for (j, k) in d.kernels.iter().enumerate().filter(|(_, k)| k.off == s.off) {
            // from not 1 to not 0 (rising), from not 0 to not 1 (falling); between two unknown levels there is no edge
            match k.edge {
                Edge::Pos => c.get(was).c32(1).op(I32_NE).get(now).c32(0).ops(&[I32_NE, I32_AND]),
                Edge::Neg => c.get(was).c32(0).op(I32_NE).get(now).c32(1).ops(&[I32_NE, I32_AND]), Edge::Any => c.c32(1)
            };
            c.get(was).get(now).op(I32_AND).c32(2).ops(&[I32_AND, I32_EQZ, I32_AND]).iff();
            c.get(mask).c32(1i32.wrapping_shl(j as u32)).op(I32_OR).set(mask).end();
        }
        c.get(now).set(was).end();
    }
    c.0
}

/// `run(n)` as one function.
pub fn fused_run(d: &Join) -> Result<Fused, String> {
    let mut lo = Locals(vec![I32]); const LIMIT: u32 = 0;
    let (done, mask, count, phase, ptr) = (lo.add(I32), lo.add(I32), lo.add(I32), lo.add(I32), lo.add(I32));
    let lev = lo.list(d.clocks.len(), I32); let now = lo.add(I32); let last = lo.list(d.items.len(), I64); let val = lo.list(d.items.len(), I64);
    let clocks: Vec<(usize, Clock)> = d.clocks.iter().copied().enumerate().filter(|(_, s)| !d.rise || s.off != d.clk_off).collect();
    let edges = detect(d, &clocks, mask, now, &lev);
    // locals up to this one belong to the loop, not to the design
    let own_end = lo.0.len() as u32 - 1; let k = d.kernels; let comb = lo.body(d.comb)?;
    // the blocks that fire: one alone runs as a whole; several sample first, then publish
    let clocked = if let [k] = k { lo.body(&k.tr)? } else {
        let mut c = Asm::new(); c.get(mask).get(mask).c32(1).ops(&[I32_SUB, I32_AND, I32_EQZ]).iff();
        for (j, k) in k.iter().enumerate() { let b = lo.body(&k.tr)?; c.get(mask).c32(1i32.wrapping_shl(j as u32)).op(I32_EQ).iff().add(&b).end(); } c.els();
        for sample in [true, false] {
            for (j, k) in k.iter().enumerate() {
                let b = lo.body(if sample { &k.sa } else { &k.pu })?; c.get(mask).c32(1i32.wrapping_shl(j as u32)).op(I32_AND).iff().add(&b).end();
            }
        }
        c.end(); c.0
    };
    // settle: until no clock moves any more; after 1000 rounds the design never comes to rest
    let mut settle = Asm::new(); settle.c32(0).set(count).block().lop().get(mask).op(I32_EQZ).br_if(1).add(&clocked).add(&comb);
    if clocks.is_empty() { settle.c32(0).set(mask); } else { settle.add(&edges); }
    settle.get(count).c32(1).op(I32_ADD).set(count).get(count).c32(1000).op(I32_GT_S).iff().c32(1).gset(d.g_err).br(2).end().br(0).end().end();
    // writes a record when a watched item changed; `when`: its time
    let note = |when: &[Ins]| {
        let mut c = Asm::new(); if d.items.is_empty() { return c.0; }
        for ((o, m), v) in d.items.iter().zip(&val) { c.c32(*o as i32).mem(I64_LOAD, 0).set(*v).get(*v).c64(*m).op(I64_AND).set(*v); } c.mark("cmp");
        for (i, (v, l)) in val.iter().zip(&last).enumerate() { c.get(*v).get(*l).op(I64_XOR); if i > 0 { c.op(I64_OR); } }
        c.ops(&[I64_EQZ, I32_EQZ]).iff().get(ptr).add(when).ins(Ins::List(I32_STORE, 0, 0));
        for (i, (v, l)) in val.iter().zip(&last).enumerate() { c.get(ptr).get(*v).ins(Ins::List(I64_STORE, 0, 8 + 8 * i as u32)).get(*v).set(*l); }
        c.get(ptr).c32(d.rec as i32).op(I32_ADD).set(ptr).end().mark("endcmp"); c.0
    };
    // one clock; the time of a record is 2 * clock + (0 rising, 1 falling edge)
    let mut time = Asm::new(); time.get(done).c32(1).op(I32_SHL); let mut one = Asm::new();
    if d.rise {
        if k.len() == 1 && clocks.is_empty() { one.add(&clocked).add(&comb); } else { one.c32(1i32.wrapping_shl(d.own as u32)).set(mask).add(&settle.0); }
        one.add(&note(&time.0));
    } else {
        one.c32(1).set(phase).lop().c32(d.clk_off as i32).get(phase).mem(I32_STORE8, 0);
        if k.is_empty() || d.clk_read { let b = lo.body(d.comb)?; one.add(&b); }
        time.get(phase).c32(1).ops(&[I32_XOR, I32_OR]); one.add(&edges).add(&settle.0).add(&note(&time.0)).get(phase).iff().c32(0).set(phase).br(1).end().end();
    }
    let mut c = Asm::new();
    c.block().lop().get(done).get(LIMIT).op(I32_GE_S).br_if(1).mark("pre").add(&one.0).mark("post").get(done).c32(1).op(I32_ADD).set(done).mark("jump");
    c.get(ptr).c32(d.ring_end as i32).op(I32_GT_S).br_if(1);
    if !d.rise || !clocks.is_empty() { c.gget(d.g_err).br_if(1); } c.br(0).end().end();
    // the change list is written through `ptr`: it lies behind the last object
    let regions: Vec<i64> = d.regions.iter().chain([&d.ring_at]).map(|a| *a as i64).collect(); let p = promote(c.0, &regions, lo.0.len() as u32)?;
    lo.0.extend(&p.locals);
    let (mut enter, mut leave) = (Asm::new(), Asm::new()); enter.gget(d.g_ptr).set(ptr); leave.get(ptr).gset(d.g_ptr);
    for (i, l) in lev.iter().enumerate() { enter.gget(i as u32).set(*l); leave.get(*l).gset(i as u32); }
    for (i, l) in last.iter().enumerate() { enter.ins(Ins::Typed(GLOBAL_GET, d.g_w + i as u32, I64)).set(*l); leave.get(*l).gset(d.g_w + i as u32); }

    let masks = clean_planes(d, &p, &lo.0)?; let mut fast = Fast { d, p: &p, masks: &masks, own_end, done, ptr, count: None, map: HashMap::new() };
    if masks.iter().any(|m| !m.staging) { fast.count = Some(lo.add(I32)); }
    let mut main = p.code.clone(); let mut found = None; let (x, y, z) = (at_mark(&main, "pre")?, at_mark(&main, "post")?, at_mark(&main, "jump")?);
    let (clock, tail) = (&p.code[x + 1..y], deeper(&p.code[z + 1..p.code.len() - 3], 2));
    if d.skip {
        let n = p.slots.len() as u32; let (levels, lasts) = (d.table + 16 * n, d.table + 16 * n + 8 * lev.len() as u32);
        if lasts + 8 * last.len() as u32 <= d.table_end {
            let step = match (clock.iter().position(|i| i.is_mark("cmp")), clock.iter().position(|i| i.is_mark("endcmp"))) {
                (Some(a), Some(b)) => {
                    let mut c = clock[..a].to_vec(); c.push(Ins::Mark("check", val.clone().into())); c.extend_from_slice(&clock[b + 1..]); c
                }
                _ => clock.to_vec()
            };
            let (code, types) = if d.opt {
                let of: HashMap<usize, Known> = p.slots.iter().map(|w| (w.l as usize, Known::bits(ones(8 * w.n)))).collect();
                let out: Vec<u32> = p.slots.iter().map(|w| w.l).chain(lev.iter().copied()).chain(val.iter().copied()).collect();
                simplify(&step, &lo.0, |l| of.get(&l).copied().unwrap_or(Known::bits(lo.0.get(l).map_or(full(I32), |t| full(*t)))), &out)?
            } else { (step, lo.0.clone()) };
            found = Some(probe(&code, types, &p.slots, &lev, &val, d.table, d.host)?);
            main = jumps(d, &p, &mut lo, &mut fast, clock, &tail, Table { at: d.table, levels, lasts, lev: &lev, last: &last })?;
        }
    }
    if found.is_none() && fast.count.is_some() {
        let mut c = Asm::new(); c.block().lop().get(done).get(LIMIT).op(I32_GE_S).br_if(1); fast.both(&mut c, &mut lo, LIMIT, clock, &tail)?;
        c.br(0).end().end(); main = c.0;
    }

    let mut c = enter; c.add(&p.enter); c.0.extend(main.into_iter().filter(|i| i.op() != NOP)); c.add(&p.leave).add(&leave.0);
    if let Some(n) = fast.count { c.gget(d.g_fast).get(n).op(I32_ADD).gset(d.g_fast); }
    let (mut code, mut types) = (c, lo.0);
    if d.opt { let r = simplify(&code.0, &types, |l| if l == 0 { Known::bits(full(I32)) } else { Known::ZERO }, &[done])?; (code.0, types) = r; }
    code.get(done).end(); let mut bytes = vec![]; wasm::locals(&mut bytes, &types[1..]); code.emit(&mut bytes);
    Ok(Fused { bytes, probe: found, masks: masks.len(), slots: p.slots.len(), kept: p.kept, ins: code.0.len() })
}

/// An unknown plane that matters: its local, its value while nothing is unknown, and whether it is a staging copy.
struct Plane { l: u32, c: u64, staging: bool }
/// The unknown planes that the next clock reads and that are whole slots. The staging copies carry nothing from one clock to the next: no need to look at them.
fn clean_planes(d: &Join, p: &Promoted, types: &[u8]) -> Result<Vec<Plane>, String> {
    let Some(planes) = d.planes else { return Ok(vec![]) }; let (x, y) = (at_mark(&p.code, "pre")?, at_mark(&p.code, "post")?);
    let mut c = Asm::new(); c.block().lop(); c.0.extend(p.code[x + 1..y].iter().filter(|i| i.op() != NOP).cloned()); c.br(0).end().end();
    let read = needs(&c.0, types)?;
    // the bits of every byte of the planes that exist; the rest is filled as in the image
    let (mut bits, mut staging) = (HashMap::new(), HashSet::new());
    for [a, bytes, width, s] in planes {
        for k in 0..*bytes { let at = *a as i64 + k as i64; if *s != 0 { staging.insert(at); } bits.insert(at, width.saturating_sub(8 * k).min(8)); }
    }
    let mut o = vec![];
    for w in p.slots.iter().filter(|w| read.has(w.l)) {
        let mut c = 0u64;
        let whole = (0..w.n).all(|k| {
            let a = w.a + k as i64; let Some(b) = bits.get(&a) else { return false };
            let v = usize::try_from(a).ok().and_then(|a| d.image.get(a)).copied().unwrap_or(0) as u64; c |= (v & !ones(*b)) << (8 * k); true
        });
        if whole { o.push(Plane { l: w.l, c, staging: staging.contains(&w.a) }); }
    }
    Ok(o)
}

/// The unknown planes: while every one that matters is 0, a second copy of the loop runs in which they are written as constants (the optimiser then drops most
/// of the four-state logic). It checks them after each clock and leaves when one is not 0 any more, so nothing is assumed that has not been looked at.
struct Fast<'a> {
    d: &'a Join<'a>, p: &'a Promoted, masks: &'a [Plane], own_end: u32, done: u32, ptr: u32,
    /// the local that counts the clocks of the copy; none: there is no copy
    count: Option<u32>,
    /// the locals of the copy
    map: HashMap<u32, u32>,
}
impl Fast<'_> {
    fn mine(&mut self, lo: &mut Locals, l: u32) -> u32 {
        if l <= self.own_end { return l; } if let Some(m) = self.map.get(&l) { return *m; } let m = lo.add(lo.0[l as usize]); self.map.insert(l, m); m
    }
    fn renamed(&mut self, lo: &mut Locals, c: &[Ins]) -> Vec<Ins> {
        let mut one = |i: &Ins| match i {
            Ins::Idx(q @ LOCAL_GET..=LOCAL_TEE, l) => Ins::Idx(*q, self.mine(lo, *l)),
            Ins::Mark(n, l) => Ins::Mark(n, l.iter().map(|l| self.mine(lo, *l)).collect()),
            i => i.clone(),
        };
        c.iter().map(&mut one).collect()
    }
    /// The inner loop up to clock `stop`: the plain one, or the choice between it and the copy. `tail`: the checks after each clock; its jumps lead two levels
    /// out.
    fn both(&mut self, c: &mut Asm, lo: &mut Locals, stop: u32, one: &[Ins], tail: &[Ins]) -> Result<(), String> {
        let (d, p, done) = (self.d, self.p, self.done);
        let plain = |c: &mut Asm, tail: &[Ins]| {
            c.block().lop().get(done).get(stop).op(I32_GE_S).br_if(1).add(one).get(done).c32(1).op(I32_ADD).set(done).add(tail).br(0).end().end();
        };
        let Some(count) = self.count else { plain(c, tail); return Ok(()); };
        let (mut clean, mut assume) = (Asm::new(), Asm::new());
        for (i, m) in self.masks.iter().filter(|m| !m.staging).enumerate() { clean.get(m.l).c64(m.c).op(I64_XOR); if i > 0 { clean.op(I64_OR); } }
        for m in self.masks { assume.c64(m.c).set(m.l); }
        // the copy has its own variables; the state goes over at the start and back at the end. One label more around both: the ends of `tail` lead one level
        // further out.
        let is: HashSet<u32> = self.masks.iter().map(|m| m.l).collect(); let used: HashSet<u32> = one.iter().filter_map(Ins::local).collect();
        let (mut go, mut back) = (Asm::new(), Asm::new());
        for w in p.slots.iter().filter(|w| used.contains(&w.l) && !is.contains(&w.l)) { let m = self.mine(lo, w.l); go.get(w.l).set(m); }
        for w in p.slots.iter().filter(|w| used.contains(&w.l) || is.contains(&w.l)) { let m = self.mine(lo, w.l); back.get(m).set(w.l); }
        let assume = self.renamed(lo, &assume.0); let copy = self.renamed(lo, one); let still = self.renamed(lo, &clean.0);
        c.add(&clean.0).op(I64_EQZ).iff().add(&go.0).add(&assume).get(count).get(done).op(I32_SUB).set(count);
        c.block().lop().get(done).get(stop).op(I32_GE_S).br_if(1).add(&assume).add(&copy).get(done).c32(1).op(I32_ADD).set(done);
        c.add(&still).ops(&[I64_EQZ, I32_EQZ]).br_if(1);
        for i in tail { c.ins(if let Ins::Idx(BR_IF, _) = i { Ins::Idx(BR_IF, 1) } else { i.clone() }); } c.br(0).end().end();
        c.add(&back.0).get(count).get(done).op(I32_ADD).set(count).els(); plain(c, &deeper(tail, 1));
        c.end().get(self.ptr).c32(d.ring_end as i32).op(I32_GT_S).br_if(1).gget(d.g_err).br_if(1); Ok(())
    }
}

/// The shadow table of the jump: per slot its value and what one clock added; then the levels of the clocks; then the last outputs.
struct Table<'a> { at: u32, levels: u32, lasts: u32, lev: &'a [u32], last: &'a [u32] }
/// The loop with the jump over idle clocks: now and then the state before and after a clock goes to the table, and the probe says how many equal clocks follow.
/// The inner loop runs plain clocks up to `stop`; between two inner loops comes the table (then one clock more) or the probe.
fn jumps(d: &Join, p: &Promoted, lo: &mut Locals, fast: &mut Fast, clock: &[Ins], tail: &[Ins], t: Table) -> Result<Vec<Ins>, String> {
    const LIMIT: u32 = 0; let (done, ptr) = (fast.done, fast.ptr);
    let (wait, gap, was, stop, second, r) = (lo.add(I32), lo.add(I32), lo.add(I32), lo.add(I32), lo.add(I32), lo.add(I64));
    let slots = || p.slots.iter().zip((t.at..).step_by(16).map(|a| a as i32)); let mut c = Asm::new();
    c.c32(2).set(gap).c32(2).set(wait).c32(0).set(second).block().lop();
    c.get(done).get(wait).op(I32_ADD).get(LIMIT).get(wait).get(LIMIT).get(done).ops(&[I32_SUB, I32_LT_S, SELECT]).set(stop);
    fast.both(&mut c, lo, stop, clock, tail)?;
    c.get(done).get(LIMIT).op(I32_GE_S).br_if(1).get(second).op(I32_EQZ).iff();
    // the state before the clock
    for (w, a) in slots() { c.c32(a).get(w.l).mem(I64_STORE, 0); } c.get(ptr).set(was).c32(1).set(second).c32(1).set(wait).els();
    // after it, when no output moved: what it added, and the probe
    c.c64(0).set(r).get(ptr).get(was).op(I32_EQ).iff();
    for (w, a) in slots() { c.c32(a).get(w.l).c32(a).mem(I64_LOAD, 0).op(I64_SUB).mem(I64_STORE, 8).c32(a).get(w.l).mem(I64_STORE, 0); }
    for (l, a) in t.lev.iter().zip((t.levels..).step_by(8)) { c.c32(a as i32).get(*l).mem(I32_STORE, 0); }
    for (l, a) in t.last.iter().zip((t.lasts..).step_by(8)) { c.c32(a as i32).get(*l).mem(I64_STORE, 0); }
    c.ins(Ins::Typed(CALL, d.host.f0 + NAMES.len() as u32, I64)).set(r).end();
    // a long jump: try again right after the next event; a short one or none: wait twice as long
    c.get(r).c64(d.least).op(I64_LT_U).iff().get(gap).c32(1).op(I32_SHL).set(gap).get(gap).c32(d.most).op(I32_GT_S).iff().c32(d.most).set(gap).end();
    c.els().c32(2).set(gap).end().get(gap).set(wait);
    let rest = |c: &mut Asm| { c.get(LIMIT).get(done).ops(&[I32_SUB, I64_EXTEND_I32_U]); };
    c.get(r).c64(0).op(I64_NE).iff().get(r); rest(&mut c); c.op(I64_GT_U).iff(); rest(&mut c); c.set(r).end();
    for (w, a) in slots().filter(|(w, _)| w.dirty) { c.get(w.l).c32(a).mem(I64_LOAD, 8).get(r).ops(&[I64_MUL, I64_ADD]).set(w.l); }
    c.get(done).get(r).ops(&[I32_WRAP_I64, I32_ADD]).set(done).gget(d.g_jumps).c32(1).op(I32_ADD).gset(d.g_jumps).end().c32(0).set(second).end();
    c.br(0).end().end(); Ok(c.0)
}

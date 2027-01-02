//! Jumps over clocks in which only counters move. A probe runs one clock on paper: every 64-bit value is a + b*k (mod 2^64), where k is the number of clocks
//! from now. b of a register is what the last real clock added to it. Adding, subtracting, multiplying by a steady value and shifting left keep that form
//! exactly. Every other operation (compare, mask, shift right, ...) gives the same answer, or the same form, only up to some k: the probe keeps the smallest
//! such k. When the clock ends with every register at a + b, and no watched output has moved, the design makes the same step k times: the registers can be set
//! to a + b*(k+1). Nothing is guessed: if a rule does not cover an operation, the limit becomes 0 and no clock is skipped. Port of `web/js/fast/skip.js`; it
//! writes the same bytes.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use crate::fuse::{effect, Set, Slot};
use crate::wasm::{self, op::*, Asm, Ins, I32, I64};
use std::collections::HashMap;
use std::fmt::Arguments;

/// Where the probe finds things in the module: the first of the rules' functions, the global with the limit, and (when debugging, else 0) the global that tells
/// why there was no jump.
#[derive(Clone, Copy, Debug)]
pub struct Host { pub f0: u32, pub g_n: u32, pub g_why: u32 }

/// The functions with the rules, in the order in which they are in the module.
pub const NAMES: [&str; 17] = ["lim", "cross", "and", "or", "xor", "mul", "shl", "shru", "divu", "remu", "eq", "ltu", "gtu", "lts", "gts", "none", "sext"];
/// The function types of the rules and the probe, encoded: (a), (a1, b1, a2, b2) -> b, the probe () -> clocks, (a, b, D).
pub const TYPES: [&[u8]; 4] = [&[96, 1, I64, 0], &[96, 4, I64, I64, I64, I64, 1, I64], &[96, 0, 1, I64], &[96, 3, I64, I64, I64, 0]];
pub const PROBE_TYPE: u32 = 2;
fn rule_index(name: &str) -> u32 { NAMES.iter().position(|n| *n == name).unwrap_or(NAMES.len()) as u32 }

/// Code for the rules: the parameters are locals 0 to 3, `X` and `Y` two more.
struct Code { a: Asm, f0: u32 }
const A1: u32 = 0; const B1: u32 = 1; const A2: u32 = 2; const B2: u32 = 3; const X: u32 = 4; const Y: u32 = 5;
const MIN: u64 = 1 << 63;
impl Code {
    fn get(&mut self, l: u32) -> &mut Self { self.a.get(l); self }
    fn set(&mut self, l: u32) -> &mut Self { self.a.set(l); self }
    fn c(&mut self, v: i64) -> &mut Self { self.a.c64(v as u64); self }
    fn op(&mut self, q: &[u8]) -> &mut Self { self.a.ops(q); self }
    fn rule(&mut self, name: &str) -> &mut Self { self.a.call(self.f0 + rule_index(name)); self }
    fn iff(&mut self) -> &mut Self { self.a.iff(); self }
    fn end(&mut self) -> &mut Self { self.a.end(); self }
    fn els(&mut self) -> &mut Self { self.a.els(); self }
    fn ret(&mut self) -> &mut Self { self.a.ret(); self }
    /// No rule for this: limit 0, slope 0.
    fn none(&mut self) -> &mut Self { self.c(0).rule("lim").c(0).ret() }
    fn zero(&mut self, l: u32) -> &mut Self { self.get(l).op(&[I64_EQZ]) }
    fn moves(&mut self, l: u32) -> &mut Self { self.zero(l).op(&[I32_EQZ]) }
    /// Afterwards: 0 and 1 are the moving value, 2 the steady one. Two moving values: no rule.
    fn swap(&mut self) -> &mut Self { self.moves(B2).iff().moves(B1).iff().none().end().get(A1).set(X).get(A2).set(A1).get(X).set(A2).get(B2).set(B1).end() }
    /// The bits under bit X.
    fn below(&mut self) -> &mut Self { self.c(1).get(X).op(&[I64_SHL]).c(1).op(&[I64_SUB]) }
    /// The first 0 in a number: how many ones it ends with.
    fn ones_at_end(&mut self) -> &mut Self { self.c(-1).op(&[I64_XOR, I64_CTZ]) }
    /// The value stays in the same group of 2^n numbers, where n is local `l`.
    fn cross_at(&mut self, l: u32) -> &mut Self { self.get(A1).get(B1).c(1).get(l).op(&[I64_SHL]).rule("cross") }
    /// or, xor: steady ones only above the moving part (from bit t > u) leave it as it is; a run of ones from u to y covers it (or: steady, xor: turned round).
    fn cover(&mut self) -> &mut Self {
        self.get(B1).op(&[I64_CTZ]).set(X).get(A2).get(X).op(&[I64_SHR_U]).get(X).op(&[I64_SHL]).set(Y).zero(Y).iff().get(B1).ret().end();
        self.get(Y).op(&[I64_CTZ]).get(X).op(&[I64_GT_U]).iff().get(A1).get(B1).c(1).get(Y).op(&[I64_CTZ, I64_SHL]).rule("cross").get(B1).ret().end();
        self.get(A2).below().op(&[I64_OR]).ones_at_end().set(Y).get(Y).c(64).op(&[I64_NE]).iff().cross_at(Y).end()
    }
}
/// Which of `TYPES` a rule's function has.
pub fn rule_type(name: &str) -> u32 { match name { "lim" => 0, "cross" => 3, _ => 1 } }
/// The rules, as functions (a1, b1, a2, b2) -> b of the result, encoded. Called only when b1 or b2 is not 0.
/// lim(v): the limit is at most v. cross(a, b, D): a + b*k stays in the same group of D numbers (D = 0: all of 0..2^64-1).
pub fn rules(f0: u32, g_n: u32) -> Vec<Vec<u8>> { NAMES.iter().map(|n| rule(n, f0, g_n)).collect() }
fn rule(name: &str, f0: u32, g_n: u32) -> Vec<u8> {
    let mut code = Code { a: Asm::new(), f0 }; let c = &mut code; let mut extra = 2;
    match name {
        "lim" => { extra = 0; c.get(0).a.gget(g_n).op(I64_LT_U).iff().get(0).gset(g_n).end(); }
        // r = a mod D; b > 0: (D - 1 - r) / b, b < 0: r / -b
        "cross" => {
            extra = 1; const D: u32 = 2; const R: u32 = 3;
            c.zero(B1).iff().ret().end().zero(D).iff().get(A1).set(R).els().get(A1).get(D).op(&[I64_REM_U]).set(R);
            // D is no power of 2: the wrap at 2^64 counts too
            c.get(D).get(D).c(1).op(&[I64_SUB, I64_AND, I64_EQZ, I32_EQZ]).iff().get(A1).get(B1).c(0).rule("cross").end().end();
            c.get(B1).c(0).op(&[I64_GT_S]).iff().get(D).c(1).op(&[I64_SUB]).get(R).op(&[I64_SUB]).get(B1).op(&[I64_DIV_U]).rule("lim");
            c.els().get(R).c(0).get(B1).op(&[I64_SUB, I64_DIV_U]).rule("lim").end();
        }
        // u = lowest set bit of b: the bits below it never change. A run of ones in the mask from u to y lets the moving part through; zeros from u to t stop
        // it.
        "and" => {
            c.swap().zero(A2).iff().c(0).ret().end().get(B1).op(&[I64_CTZ]).set(X).get(A2).below().op(&[I64_OR]).ones_at_end().set(Y).get(Y).c(64).op(&[I64_EQ])
                .iff().get(B1).ret().end();
            c.get(Y).get(X).op(&[I64_GT_U]).iff().cross_at(Y).get(B1).ret().end().get(A2).get(X).op(&[I64_SHR_U, I64_EQZ]).iff().c(0).ret().end();
            c.get(A1).get(B1).c(1).get(A2).get(X).op(&[I64_SHR_U, I64_CTZ]).get(X).op(&[I64_ADD, I64_SHL]).rule("cross").c(0);
        }
        "or" => { c.swap().cover().c(0); }
        "xor" => { c.swap().cover().c(0).get(B1).op(&[I64_SUB]); }
        "mul" => { c.swap().get(B1).get(A2).op(&[I64_MUL]); }
        "shl" => { c.moves(B2).iff().none().end().get(B1).get(A2).op(&[I64_SHL]); }
        "shru" => { c.moves(B2).iff().none().end().get(A2).c(63).op(&[I64_AND, I64_EQZ]).iff().get(B1).ret().end().cross_at(A2).c(0); }
        "divu" | "remu" => {
            c.moves(B2).zero(A2).op(&[I32_OR]).iff().none().end().get(A1).get(B1).get(A2).rule("cross").get(A1).get(B1).c(0).rule("cross");
            if name == "divu" { c.c(0); } else { c.get(B1); }
        }
        // equal: the difference reaches 0 after |difference| / |b| clocks at the earliest
        "eq" => {
            c.get(A1).get(A2).op(&[I64_SUB]).set(X).get(B1).get(B2).op(&[I64_SUB]).set(Y).zero(Y).iff().c(0).ret().end().zero(X).iff().none().end();
            c.get(Y).c(0).op(&[I64_LT_S]).iff().get(X).c(1).op(&[I64_SUB]).c(0).get(Y).op(&[I64_SUB, I64_DIV_U]).rule("lim");
            c.els().c(-1).get(X).op(&[I64_SUB]).get(Y).op(&[I64_DIV_U]).rule("lim").end().c(0);
        }
        // less: no side wraps, and the difference keeps its sign
        "ltu" => {
            c.get(A1).get(B1).c(0).rule("cross").get(A2).get(B2).c(0).rule("cross").get(B1).get(B2).op(&[I64_SUB]).set(Y);
            c.get(B1).get(B2).op(&[I64_XOR]).get(B1).get(Y).op(&[I64_XOR, I64_AND]).c(0).op(&[I64_LT_S]).iff().none().end().get(A1).get(A2).op(&[I64_LT_U])
                .iff();
            c.get(Y).c(0).op(&[I64_GT_S]).iff().get(A2).c(1).op(&[I64_SUB]).get(A1).op(&[I64_SUB]).get(Y).op(&[I64_DIV_U]).rule("lim").end().els();
            c.get(Y).c(0).op(&[I64_LT_S]).iff().get(A1).get(A2).op(&[I64_SUB]).c(0).get(Y).op(&[I64_SUB, I64_DIV_U]).rule("lim").end().end().c(0);
        }
        "gtu" | "gts" => { extra = 0; c.get(A2).get(B2).get(A1).get(B1).rule(if name == "gtu" { "ltu" } else { "lts" }); }
        "lts" => { extra = 0; c.get(A1).c(MIN as i64).op(&[I64_ADD]).get(B1).get(A2).c(MIN as i64).op(&[I64_ADD]).get(B2).rule("ltu"); }
        "none" => { extra = 0; c.c(0).rule("lim").c(0); }
        _ => { extra = 0; c.get(A1).get(B1).get(A2).rule("cross").get(B1); } // sext
    }
    c.end(); let mut o = vec![]; wasm::locals(&mut o, &vec![I64; extra]); code.a.emit(&mut o); o
}
/// The rule for an operation with two operands.
fn rule_of(q: u8) -> Option<&'static str> {
    Some(match q { I64_AND => "and", I64_OR => "or", I64_XOR => "xor", I64_MUL => "mul", I64_SHL => "shl", I64_SHR_U | I64_SHR_S => "shru", I64_DIV_U => "divu",
        I64_REM_U => "remu", I64_EQ | I64_NE => "eq",
        I64_LT_S | I64_GE_S => "lts", I64_GT_S | I64_LE_S => "gts", I64_LT_U | I64_GE_U => "ltu", I64_GT_U | I64_LE_U => "gtu", _ => return None })
}
/// The load that reads back what a store wrote, the type, and the bits.
fn reads_back(q: u8) -> Option<(u8, u8, u32)> {
    Some(match q { I32_STORE => (I32_LOAD, I32, 32), I64_STORE => (I64_LOAD, I64, 64), I32_STORE8 => (I32_LOAD8_U, I32, 8),
        I32_STORE16 => (I32_LOAD16_U, I32, 16), I64_STORE8 => (I64_LOAD8_U, I64, 8),
        I64_STORE16 => (I64_LOAD16_U, I64, 16), I64_STORE32 => (I64_LOAD32_U, I64, 32), _ => return None })
}

/// The probe as a function without parameters that returns the number of clocks. `why`: the reasons that the debugging global counts from 1; `hot`: how many
/// slots can move.
pub struct Probe { pub bytes: Vec<u8>, pub why: Vec<String>, pub ins: usize, pub hot: usize }

/// A value on the stack while the code is walked through: its type, and whether it can move (then its slope lies above it).
#[derive(Clone, Copy)]
struct Val { t: u8, moves: bool }
struct Walk<'a> {
    code: &'a [Ins], host: Host, types: Vec<u8>, o: Asm, why: Vec<String>,
    /// the locals that can move, and the locals with their slopes
    hot: Set, slope: HashMap<u32, u32>,
    /// the outputs, and where their last values are
    out: &'a [u32], lasts: u32,
    /// scratch: two values with their slopes, an i64, two i32
    a1: u32, b1: u32, a2: u32, b2: u32, r: u32, j: u32, v: u32,
}
impl Walk<'_> {
    fn fresh(&mut self, t: u8) -> u32 { self.types.push(t); self.types.len() as u32 - 1 }
    fn slope(&mut self, l: u32) -> u32 { if let Some(s) = self.slope.get(&l) { return *s; } let s = self.fresh(I64); self.slope.insert(l, s); s }
    /// Leaves the probe: no clock can be skipped.
    fn stop(&mut self, why: Arguments) {
        if self.host.g_why != 0 { self.why.push(why.to_string()); self.o.c32(self.why.len() as i32).gset(self.host.g_why); } self.o.c64(0).ret();
    }
    fn stop_if(&mut self, why: Arguments) { self.o.iff(); self.stop(why); self.o.end(); }
    /// Leaves the probe when the limit is 0 already.
    fn stop_at_limit(&mut self, why: Arguments) { self.o.gget(self.host.g_n).op(I64_EQZ); self.stop_if(why); }
    fn limit_note(&mut self, why: Arguments) { if self.host.g_why != 0 { self.why.push(why.to_string()); self.stop_at_limit(why); } }
    fn rule(&mut self, name: &str) { self.o.call(self.host.f0 + rule_index(name)); }
    /// The value on top goes to local `a`, its slope to `b`.
    fn take(&mut self, v: Val, a: u32, b: u32) { if v.moves { self.o.set(b); } self.o.set(a); }
    fn slope_or_0(&mut self, v: Val, b: u32) { if v.moves { self.o.get(b); } else { self.o.c64(0); } }
    /// The watched outputs must be what they were, now and later.
    fn check(&mut self) {
        for (i, v) in self.out.iter().enumerate() {
            self.o.get(*v).c32((self.lasts + 8 * i as u32) as i32).mem(I64_LOAD, 0).op(I64_NE);
            if self.hot.has(*v) { let s = self.slope(*v); self.o.get(s).ops(&[I64_EQZ, I32_EQZ, I32_OR]); }
            self.stop_if(format_args!("output {i}"));
        }
    }

    /// Goes through the clock once. Without `write` it only finds more locals that can move, and returns whether it did.
    fn walk(&mut self, write: bool) -> Result<bool, String> {
        let mut st: Vec<Val> = vec![]; let mut grew = false; let code = self.code;
        for (n, i) in code.iter().enumerate() {
            let q = i.op(); let mut pop = || st.pop().unwrap_or(Val { t: I64, moves: false });
            match i {
                Ins::Mark(m, _) => if write && *m == "check" { self.check(); },
                Ins::Op(NOP) => {}
                Ins::Block(IF, _) => {
                    pop();
                    if write {
                        let j = self.j; self.o.set(j); self.stop_at_limit(format_args!("limit 0 before instruction {n}")); self.o.get(j).ins(i.clone());
                    }
                }
                Ins::Idx(BR_IF, _) | Ins::Table(..) => { pop(); if write { self.o.ins(i.clone()); } }
                Ins::Block(..) | Ins::Op(ELSE | END) | Ins::Idx(BR, _) => if write { self.o.ins(i.clone()); },
                Ins::Idx(LOCAL_GET, l) => {
                    let moves = self.hot.has(*l); st.push(Val { t: self.types[*l as usize], moves });
                    if write { self.o.get(*l); if moves { let s = self.slope(*l); self.o.get(s); } }
                }
                Ins::Idx(LOCAL_SET | LOCAL_TEE, l) => {
                    let v = pop(); if v.moves && self.types[*l as usize] == I64 { grew |= self.hot.add(*l); } let moves = self.hot.has(*l);
                    if write {
                        if moves { if !v.moves { self.o.c64(0); } let s = self.slope(*l); self.o.set(s); } self.o.set(*l);
                        if q == LOCAL_TEE { self.o.get(*l); if moves { let s = self.slope(*l); self.o.get(s); } }
                    }
                    if q == LOCAL_TEE { st.push(Val { t: v.t, moves }); }
                }
                Ins::Op(DROP) => { let v = pop(); if write { if v.moves { self.o.op(DROP); } self.o.op(DROP); } }
                Ins::Idx(GLOBAL_SET, _) => { pop(); if write { self.stop(format_args!("global")); self.o.ins(i.clone()); } }
                Ins::Op(SELECT) => {
                    pop(); let (y, x) = (pop(), pop()); let moves = x.moves || y.moves; st.push(Val { t: x.t, moves }); if !write { continue; }
                    let j = self.j; self.o.set(j); if !moves { self.o.get(j).op(SELECT); continue; }
                    self.take(y, self.a2, self.b2); self.take(x, self.a1, self.b1); self.o.get(self.a1).get(self.a2).get(j).op(SELECT);
                    self.slope_or_0(x, self.b1); self.slope_or_0(y, self.b2); self.o.get(j).op(SELECT);
                }
                // state in memory must keep its value
                Ins::Mem(_, _, off) | Ins::List(_, _, off) if reads_back(q).is_some() => {
                    let v = pop(); pop(); let Some((load, t, bits)) = reads_back(q).filter(|_| write) else { continue };
                    let (j, r, s) = (self.j, self.r, self.v);
                    if v.moves { self.o.op(I64_EQZ).iff().els(); self.stop(format_args!("a moving value goes to memory")); self.o.end(); }
                    if t == I64 {
                        self.o.set(r).set(j).get(j).mem(load, *off).get(r); if bits < 64 { self.o.c64((1 << bits) - 1).op(I64_AND); } self.o.op(I64_NE);
                    }
                    else { self.o.set(s).set(j).get(j).mem(load, *off).get(s); if bits < 32 { self.o.c32((1 << bits) - 1).op(I32_AND); } self.o.op(I32_NE); }
                    self.stop_if(format_args!("memory changes at {n}"));
                }
                Ins::Pre(PREFIX_FC, ..) => {
                    pop(); pop(); pop(); if write { self.o.ops(&[DROP, DROP, DROP]); self.stop(format_args!("memory copy")); self.o.op(UNREACHABLE); }
                }
                _ => match effect(i)? {
                    (2, _) => {
                        let (y, x) = (pop(), pop()); let t = result_of(q);
                        if !x.moves && !y.moves { if write { self.o.ins(i.clone()); } st.push(Val { t, moves: false }); continue; }
                        let rule = rule_of(q); let ring = matches!(q, I64_ADD | I64_SUB);
                        let keep = ring || rule.is_some() && !matches!(q, I64_SHR_U | I64_SHR_S | I64_DIV_U) && t == I64; st.push(Val { t, moves: keep });
                        if !write { continue; }
                        let (a1, b1, a2, b2) = (self.a1, self.b1, self.a2, self.b2); self.take(y, a2, b2); self.take(x, a1, b1);
                        self.o.get(a1).get(a2).ins(i.clone());
                        if ring {
                            if !y.moves {
                                self.o.get(b1); } else if !x.moves && q == I64_ADD { self.o.get(b2);
                            } else {
                                self.slope_or_0(x, b1); self.slope_or_0(y, b2); self.o.ins(i.clone());
                            }
                        } else {
                            if x.moves && y.moves { self.o.get(b1).get(b2).op(I64_OR); } else { self.o.get(if x.moves { b1 } else { b2 }); }
                            self.o.op(I64_EQZ).ins(Ins::Block(IF, I64)).c64(0).els().get(a1); self.slope_or_0(x, b1); self.o.get(a2); self.slope_or_0(y, b2);
                            self.rule(rule.unwrap_or("none")); self.o.end(); if !keep { self.o.op(DROP); }
                            self.limit_note(format_args!("rule {} at {n}", rule.unwrap_or("none")));
                        }
                    }
                    (1, _) => {
                        let v = pop(); if !v.moves { if write { self.o.ins(i.clone()); } st.push(Val { t: result_of(q), moves: false }); continue; }
                        // a sign extension keeps the slope while the value stays in the same half; any other one-value operation is only good for this clock
                        let sign = match q { I64_EXTEND8_S => Some(7), I64_EXTEND16_S => Some(15), I64_EXTEND32_S => Some(31), _ => None };
                        st.push(if sign.is_some() { Val { t: I64, moves: true } } else { Val { t: result_of(q), moves: false } }); if !write { continue; }
                        let (a1, b1) = (self.a1, self.b1); self.o.set(b1).set(a1).get(a1).ins(i.clone()).get(b1).op(I64_EQZ);
                        if let Some(d) = sign {
                            self.o.ins(Ins::Block(IF, I64)).c64(0).els().get(a1).get(b1).c64(1 << d).get(b1); self.rule("sext"); self.o.end(); continue;
                        }
                        self.o.iff().els();
                        if q == I64_EQZ { self.o.get(a1).get(b1).c64(0).c64(0); self.rule("eq"); self.o.op(DROP); } else { self.o.c64(0); self.rule("lim"); }
                        self.o.end();
                        self.limit_note(format_args!("one-value rule at {n}"));
                    }
                    (_, given) => { if write { self.o.ins(i.clone()); } if given > 0 { st.push(Val { t: result_of(q), moves: false }); } }
                },
            }
        }
        Ok(grew)
    }
}
/// The type an operation gives.
fn result_of(q: u8) -> u8 {
    if matches!(q, I32_CONST | I32_LOAD | I32_LOAD8_S..=I32_LOAD16_U | I32_EQZ..=I32_ROTR | I32_WRAP_I64 | GLOBAL_GET) { I32 } else { I64 }
}

/// `code`: one clock without the change list, state in locals; `types`: the locals' types; `levels`: the i32 locals with the clocks' levels; `out`: the locals
/// with the watched outputs (the mark "check" in the code is where they are compared); `at`: address of the shadow table (a and b of every slot; then the
/// levels; then the last outputs).
pub fn probe(code: &[Ins], types: Vec<u8>, slots: &[Slot], levels: &[u32], out: &[u32], at: u32, host: Host) -> Result<Probe, String> {
    let level_at = at + 16 * slots.len() as u32;
    let mut w = Walk {
        code, host, types, o: Asm::new(), why: vec![], hot: Set::default(), slope: HashMap::new(), out, lasts: level_at + 8 * levels.len() as u32, a1: 0, b1: 0,
        a2: 0, b2: 0, r: 0, j: 0, v: 0
    };
    // (one stays unused, as in the JS)
    w.a1 = w.fresh(I64); w.b1 = w.fresh(I64); w.a2 = w.fresh(I64); w.b2 = w.fresh(I64); w.r = w.fresh(I64); w.fresh(I64); w.j = w.fresh(I32);
    w.v = w.fresh(I32);
    for s in slots.iter().filter(|s| s.dirty) { w.hot.add(s.l); }
    while w.walk(false)? {} w.walk(true)?; let clock = std::mem::take(&mut w.o);
    // the start: every register at a, with the slope b that the last clock gave it; the limit is 2^62 clocks
    w.o.c64(1 << 62).gset(host.g_n); let place = |i: usize| (at + 16 * i as u32) as i32;
    for (i, s) in slots.iter().enumerate() {
        w.o.c32(place(i)).mem(I64_LOAD, 0).set(s.l).c32(place(i)).mem(I64_LOAD, 8);
        if w.hot.has(s.l) {
            let b = w.slope(s.l); w.o.set(b);
        } else {
            w.o.op(I64_EQZ).iff().els(); w.stop(format_args!("register that must not move {}", s.a)); w.o.end();
        }
    }
    for (i, l) in levels.iter().enumerate() { w.o.c32((level_at + 8 * i as u32) as i32).mem(I32_LOAD, 0).set(*l); } w.o.0.extend(clock.0);
    // the end: every register at a + b with the same slope, every clock at its level
    for (i, s) in slots.iter().enumerate() {
        let hot = w.hot.has(s.l); w.o.get(s.l).c32(place(i)).mem(I64_LOAD, 0); if hot { w.o.c32(place(i)).mem(I64_LOAD, 8).op(I64_ADD); } w.o.op(I64_NE);
        if hot { let b = w.slope(s.l); w.o.get(b).c32(place(i)).mem(I64_LOAD, 8).ops(&[I64_NE, I32_OR]); }
        w.stop_if(format_args!("register {} not at a + b", s.a));
    }
    for (i, l) in levels.iter().enumerate() { w.o.get(*l).c32((level_at + 8 * i as u32) as i32).mem(I32_LOAD, 0).op(I32_NE); w.stop_if(format_args!("level")); }
    w.o.gget(host.g_n).c64(1).op(I64_ADD).end();
    let mut bytes = vec![]; wasm::locals(&mut bytes, &w.types); w.o.emit(&mut bytes);
    Ok(Probe { bytes, hot: slots.iter().filter(|s| w.hot.has(s.l)).count(), why: w.why, ins: w.o.0.len() })
}

//! A small optimiser for the joined loop: works on the control flow graph of `fuse.rs`. For every local it finds a constant or the bits that can be 1
//! (over all its assignments), then writes each basic block again as expressions: constants folded, masks that change nothing dropped, equal
//! expressions computed once, values nobody reads left out. Port of `web/js/fast/simplify.js`; it writes the same instructions in the same order.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use crate::fuse::{effect, graph_of, reach, structured, tidy, Graph, Set, Term};
use crate::wasm::{op, op::*, Ins, I32, I64};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

const ALL: u64 = u64::MAX;
const M32: u64 = 0xffff_ffff;
/// All bits a value of this type can have.
pub fn full(t: u8) -> u64 { if t == I64 { ALL } else { M32 } }
/// Every bit up to the highest one of `p`.
fn spread(p: u64) -> u64 { if p == 0 { 0 } else { ALL >> p.leading_zeros() } }
fn spread_wide(p: u128) -> u64 { if p > ALL as u128 { ALL } else { spread(p as u64) } }

/// What is known of a local: a constant, or the bits that can be 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known { pub c: Option<u64>, pub p: u64 }
impl Known {
    pub const ZERO: Known = Known { c: Some(0), p: 0 };
    pub fn bits(p: u64) -> Known { Known { c: None, p } }
    /// Takes one more assignment into account; true when that says something new.
    fn widen(&mut self, c: Option<u64>, p: u64) -> bool {
        if self.c.is_some() && self.c == c { return false; }
        let new = Known::bits(self.p | p); let changed = new != *self; *self = new; changed
    }
}

/// The result for two constants, for the operations that are folded.
fn fold(q: u8, x: u64, y: u64) -> Option<u64> {
    let (sx, sy, n) = (x as i64, y as i64, y as u32 & 63);
    Some(match q {
        I64_EQ | I32_EQ => (x == y) as u64, I64_NE | I32_NE => (x != y) as u64, I64_LT_S => (sx < sy) as u64, I64_LT_U => (x < y) as u64,
        I64_GT_S => (sx > sy) as u64,
        I64_GT_U => (x > y) as u64, I64_LE_S => (sx <= sy) as u64, I64_LE_U => (x <= y) as u64, I64_GE_S => (sx >= sy) as u64, I64_GE_U => (x >= y) as u64,
        I64_ADD => x.wrapping_add(y), I64_SUB => x.wrapping_sub(y), I64_MUL => x.wrapping_mul(y), I64_DIV_U => x.checked_div(y)?,
        I64_REM_U => x.checked_rem(y)?,
        I64_AND | I32_AND => x & y, I64_OR | I32_OR => x | y, I64_XOR | I32_XOR => x ^ y, I64_SHL => x << n, I64_SHR_S => (sx >> n) as u64, I64_SHR_U => x >> n,
        I32_ADD => x.wrapping_add(y) & M32, I32_SUB => x.wrapping_sub(y) & M32, I32_SHL => (x << (y & 31)) & M32, I32_SHR_U => x >> (y & 31),
        _ => return None,
    })
}
/// The comparison with the opposite answer.
fn opposite(q: u8) -> Option<u8> {
    Some(match q { I64_EQ => I64_NE, I64_NE => I64_EQ, I64_LT_S => I64_GE_S, I64_LT_U => I64_GE_U, I64_GT_S => I64_LE_S, I64_GT_U => I64_LE_U,
        I64_LE_S => I64_GT_S, I64_LE_U => I64_GT_U,
        I64_GE_S => I64_LT_S, I64_GE_U => I64_LT_U, I32_EQ => I32_NE, I32_NE => I32_EQ, _ => return None })
}
fn commutes(q: u8) -> bool {
    matches!(q, I64_EQ | I64_NE | I64_ADD | I64_MUL | I64_AND | I64_OR | I64_XOR | I32_EQ | I32_NE | I32_ADD | I32_AND | I32_OR | I32_XOR)
}

/// Index of a value in `Run::n`.
type Id = u32;
const NONE: Id = u32::MAX;
/// Two kinds of values that are no operation of their own: a local as it was at the start of the block (`x` is its number) ...
const LOCAL: u8 = op::LOCAL_GET;
/// ... and what a load, a global or a call gave (`a` is the address of a load).
const GIVEN: u8 = op::NOP;
/// One value. `k`: its number if it is a constant; `p`: the bits that can be 1; `a`, `b`, `c`: the operands (`c` is the condition of a select).
#[derive(Clone, Copy)]
struct Node { op: u8, t: u8, p: u64, k: Option<u64>, a: Id, b: Id, c: Id, x: u64 }

/// Something that must happen, in this order.
enum Fx<'a> { Given(Id, &'a Ins), Do(&'a Ins, Vec<Id>) }

#[derive(Default)]
struct Quick(u64);
impl Hasher for Quick {
    fn finish(&self) -> u64 { self.0 ^ self.0 >> 29 }
    fn write(&mut self, b: &[u8]) { for q in b { self.write_u64(*q as u64); } }
    fn write_u8(&mut self, v: u8) { self.write_u64(v as u64); }
    fn write_u32(&mut self, v: u32) { self.write_u64(v as u64); }
    fn write_u64(&mut self, v: u64) { self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95); }
}
type Map<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

/// One basic block worked through on paper: `loc` holds the value of every local it touched, `fx` the effects, `end` the value its last jump looks at.
struct Run<'a> { types: &'a [u8], info: &'a [Known], n: Vec<Node>, same: Map<(u8, Id, Id, Id, u64), Id>, loc: Map<u32, Id>, fx: Vec<Fx<'a>>, end: Option<Id> }

impl<'a> Run<'a> {
    fn of(types: &'a [u8], info: &'a [Known], ins: &'a [Ins], term: &Term) -> Result<Self, String> {
        let mut r = Run { types, info, n: vec![], same: Map::default(), loc: Map::default(), fx: vec![], end: None }; r.block(ins, term)?; Ok(r)
    }
    fn at(&self, q: Id) -> Node { self.n[q as usize] }
    fn k(&self, q: Id) -> Option<u64> { self.n[q as usize].k }
    fn p(&self, q: Id) -> u64 { self.n[q as usize].p }

    // ---- values: equal ones are the same node ----
    fn put(&mut self, q: Node) -> Id { self.n.push(q); self.n.len() as Id - 1 }
    fn mk(&mut self, op: u8, t: u8, p: u64, a: Id, b: Id, c: Id, x: u64, k: Option<u64>) -> Id {
        let key = (op, a, b, c, x); if let Some(q) = self.same.get(&key) { return *q; }
        let id = self.put(Node { op, t, p, k, a, b, c, x }); self.same.insert(key, id); id
    }
    fn two(&mut self, op: u8, t: u8, p: u64, a: Id, b: Id) -> Id { self.mk(op, t, p, a, b, NONE, 0, None) }
    fn one(&mut self, op: u8, t: u8, p: u64, a: Id) -> Id { self.mk(op, t, p, a, NONE, NONE, 0, None) }
    fn c64(&mut self, v: u64) -> Id { self.mk(I64_CONST, I64, v, NONE, NONE, NONE, v, Some(v)) }
    fn c32(&mut self, v: u64) -> Id { let v = v & M32; self.mk(I32_CONST, I32, v, NONE, NONE, NONE, v, Some(v)) }
    fn constant(&mut self, v: u64, t: u8) -> Id { if t == I64 { self.c64(v) } else { self.c32(v) } }
    fn truth(&mut self, v: bool) -> Id { self.c32(v as u64) }
    fn get(&mut self, l: u32) -> Result<Id, String> {
        if let Some(q) = self.loc.get(&l) { return Ok(*q); }
        let (i, t) = (*self.info.get(l as usize).ok_or("a local without a type")?, self.types[l as usize]);
        let q = match i.c { Some(c) => self.constant(c, t), None => self.mk(LOCAL, t, i.p, NONE, NONE, NONE, l as u64, None) }; self.loc.insert(l, q); Ok(q)
    }

    /// An operation with two operands.
    fn bin(&mut self, q: u8, mut a: Id, mut b: Id) -> Id {
        let i32_op = matches!(q, I32_EQ..=I32_GE_U | I32_ADD..=I32_ROTR); let t = if i32_op || q <= I64_GE_U { I32 } else { I64 };
        if let (Some(x), Some(y)) = (self.k(a), self.k(b)) { if let Some(v) = fold(q, x, y) { return self.constant(v, t); } }
        if commutes(q) && self.k(a).is_some() { (a, b) = (b, a); }
        let (na, k) = (self.at(a), self.k(b)); let (pa, pb) = (na.p, self.p(b));
        if i32_op { return self.bin32(q, a, b); }
        match q {
            I64_AND => {
                if k == Some(0) { return b; } if a == b { return a; }
                if let Some(m) = k { if let Some(r) = self.masked(a, b, m) { return r; } }
                self.two(q, t, pa & pb, a, b)
            }
            I64_OR => {
                if k == Some(0) { return a; } if k.is_some_and(|k| pa & !k == 0) { return b; } if a == b { return a; }
                if let Some(r) = self.pick(a, b) { return r; }
                self.two(q, t, pa | pb, a, b)
            }
            I64_XOR => {
                if k == Some(0) { return a; } if a == b { return self.c64(0); }
                if let (Some(k), I64_XOR, Some(m)) = (k, na.op, self.kb(&na)) { let v = self.c64(m ^ k); return self.bin(q, na.a, v); }
                self.two(q, t, pa | pb, a, b)
            }
            I64_ADD => {
                if k == Some(0) { return a; }
                if let (Some(k), I64_ADD, Some(m)) = (k, na.op, self.kb(&na)) { let v = self.c64(m.wrapping_add(k)); return self.bin(q, na.a, v); }
                self.two(q, t, spread_wide(pa as u128 + pb as u128), a, b)
            }
            I64_SUB => { if k == Some(0) { return a; } if a == b { return self.c64(0); } self.two(q, t, ALL, a, b) }
            I64_MUL => { if k == Some(0) { return b; } if k == Some(1) { return a; } self.two(q, t, spread_wide(pa as u128 * pb as u128), a, b) }
            I64_DIV_U => { if k == Some(1) { return a; } self.two(q, t, spread(pa), a, b) }
            I64_REM_U => { let p = match k { Some(k) if k != 0 => spread(k - 1) & spread(pa), _ => spread(pa) }; self.two(q, t, p, a, b) }
            I64_SHL => match k {
                Some(k) => { let n = k & 63; if n == 0 { return a; } let p = pa << n; if p == 0 { return self.c64(0); } self.two(q, t, p, a, b) }
                None => self.two(q, t, ALL, a, b),
            },
            I64_SHR_U => match k {
                Some(k) => {
                    let n = k & 63; if n == 0 { return a; } if pa >> n == 0 { return self.c64(0); }
                    if let (I64_SHR_U, Some(m)) = (na.op, self.kb(&na)) {
                        if (m & 63) + n < 64 { let v = self.c64((m & 63) + n); return self.bin(q, na.a, v); }
                    }
                    if na.op == I64_OR { if self.p(na.a) >> n == 0 { return self.bin(q, na.b, b); } if self.p(na.b) >> n == 0 { return self.bin(q, na.a, b); } }
                    if na.op == I64_SHL && self.kb(&na) == Some(k) { let p = self.p(na.a); if (p << n) >> n == p { return na.a; } }
                    self.two(q, t, pa >> n, a, b)
                }
                None => self.two(q, t, spread(pa), a, b),
            },
            I64_SHR_S => { if k.is_some() && pa >> 63 == 0 { return self.bin(I64_SHR_U, a, b); } self.two(q, t, ALL, a, b) }
            I64_NE | I64_EQ => {
                if a == b { return self.truth(q == I64_EQ); }
                if let Some(k) = k {
                    if k & !pa != 0 { return self.truth(q == I64_NE); }
                    if k == 0 { return if q == I64_EQ { self.un(I64_EQZ, a) } else { self.nz(a) }; }
                    if pa == 1 { return if q == I64_EQ { self.nz(a) } else { self.un(I64_EQZ, a) }; }
                    if let Some(m) = self.kb(&na) {
                        if na.op == I64_ADD && pa == ALL { let v = self.c64(k.wrapping_sub(m)); return self.bin(q, na.a, v); }
                        if na.op == I64_XOR { let v = self.c64(m ^ k); return self.bin(q, na.a, v); }
                    }
                }
                self.two(q, t, 1, a, b)
            }
            I64_LT_U => {
                if k.is_some_and(|k| pa < k) { return self.truth(true); } if k == Some(0) { return self.truth(false); }
                if k == Some(1) { return self.un(I64_EQZ, a); }
                self.two(q, t, 1, a, b)
            }
            I64_GT_U => { if k.is_some_and(|k| pa <= k) { return self.truth(false); } if k == Some(0) { return self.nz(a); } self.two(q, t, 1, a, b) }
            I64_LE_U => { if k.is_some_and(|k| pa <= k) { return self.truth(true); } self.two(q, t, 1, a, b) }
            I64_GE_U => { if k.is_some_and(|k| pa < k) { return self.truth(false); } if k == Some(0) { return self.truth(true); } self.two(q, t, 1, a, b) }
            _ => self.two(q, t, if t == I32 { 1 } else { ALL }, a, b),
        }
    }
    /// The second operand of `q`, if it is a constant.
    fn kb(&self, q: &Node) -> Option<u64> { if q.b == NONE { None } else { self.k(q.b) } }
    fn bin32(&mut self, q: u8, a: Id, b: Id) -> Id {
        let (k, pa, pb) = (self.k(b), self.p(a), self.p(b));
        match q {
            I32_AND => { if k == Some(0) { return b; } if k.is_some_and(|k| pa & !k == 0) || a == b { return a; } return self.two(q, I32, pa & pb, a, b); }
            I32_OR | I32_XOR => {
                if k == Some(0) { return a; } if q == I32_XOR && k == Some(1) && pa == 1 { return self.not(a); } return self.two(q, I32, pa | pb, a, b);
            }
            I32_NE | I32_EQ if pa <= 1 && matches!(k, Some(0 | 1)) => return if (q == I32_NE) == (k == Some(0)) { a } else { self.not(a) },
            I32_ADD | I32_SUB | I32_SHL if k == Some(0) => return a,
            _ => {}
        }
        self.two(q, I32, if q <= I32_GE_U { 1 } else { M32 }, a, b)
    }
    /// a & m, where `b` is the constant m: a shorter form, if there is one.
    fn masked(&mut self, a: Id, b: Id, m: u64) -> Option<Id> {
        let n = self.at(a); if n.p & !m == 0 { return Some(a); } if n.p & m == 0 { return Some(self.c64(0)); }
        let kb = self.kb(&n);
        match (n.op, kb) {
            (I64_AND, Some(k)) => { let v = self.c64(k & m); return Some(self.bin(I64_AND, n.a, v)); }
            (I64_OR, _) => {
                let (x, y) = (self.p(n.a), self.p(n.b));
                if y & m == 0 { return Some(self.bin(I64_AND, n.a, b)); } if x & m == 0 { return Some(self.bin(I64_AND, n.b, b)); }
                if let Some(k) = kb { let l = self.bin(I64_AND, n.a, b); let r = self.c64(k & m); return Some(self.bin(I64_OR, l, r)); }
                if x & !m == 0 { let r = self.bin(I64_AND, n.b, b); return Some(self.bin(I64_OR, n.a, r)); }
                if y & !m == 0 { let l = self.bin(I64_AND, n.a, b); return Some(self.bin(I64_OR, l, n.b)); }
            }
            (I64_XOR, Some(k)) if self.p(n.a) & !m == 0 => { let v = self.c64(k & m); return Some(self.bin(I64_XOR, n.a, v)); }
            (SELECT, _) => {
                let (x, y) = (self.bin(I64_AND, n.a, b), self.bin(I64_AND, n.b, b));
                if self.k(x).is_some() || self.k(y).is_some() || x == n.a && y == n.b { return Some(self.sel(x, y, n.c)); }
            }
            // the low bits of a sum, difference or product need only the low bits of its operands
            (I64_ADD | I64_SUB | I64_MUL, _) if m & m.wrapping_add(1) == 0 => {
                let low = |q: Id| { let n = self.at(q); if n.op == I64_AND && self.kb(&n).is_some_and(|k| k & m == m) { n.a } else { q } };
                let (x, y) = (low(n.a), low(n.b));
                if x != n.a || y != n.b { let s = self.bin(n.op, x, y); return Some(self.bin(I64_AND, s, b)); }
            }
            _ => {}
        }
        None
    }
    /// (m & x) | (~m & y) with m = 0 - (a bit) is a choice.
    fn pick(&mut self, a: Id, b: Id) -> Option<Id> {
        // the bit c of m = 0 - c
        let bit = |q: Id| { let n = self.at(q); (n.op == I64_SUB && self.k(n.a) == Some(0) && self.p(n.b) <= 1).then_some(n.b) };
        // m & y -> (c, y, true); ~m & y -> (c, y, false)
        let half = |q: Id| {
            let n = self.at(q); if n.op != I64_AND { return None; }
            for (x, y) in [(n.a, n.b), (n.b, n.a)] {
                if let Some(c) = bit(x) { return Some((c, y, true)); }
                let m = self.at(x); if m.op == I64_XOR && self.kb(&m) == Some(ALL) { if let Some(c) = bit(m.a) { return Some((c, y, false)); } }
            }
            None
        };
        let (p, q) = (half(a)?, half(b)?); if p.0 != q.0 || p.2 == q.2 { return None; }
        let (yes, no) = if p.2 { (p.1, q.1) } else { (q.1, p.1) }; let c = self.nz(p.0); Some(self.sel(yes, no, c))
    }
    /// Is the i64 `a` not 0, as an i32 condition.
    fn nz(&mut self, a: Id) -> Id {
        let n = self.at(a); if let Some(k) = n.k { return self.truth(k != 0); }
        if n.op == I64_EXTEND_I32_U && self.p(n.a) <= 1 { return n.a; }
        if n.op == I64_XOR && self.kb(&n) == Some(1) && n.p == 1 { return self.un(I64_EQZ, n.a); }
        if n.op == SELECT && (self.k(n.a).is_some() || self.k(n.b).is_some()) {
            let (x, y) = (self.nz(n.a), self.nz(n.b));
            match (self.k(x), self.k(y)) { (Some(1), Some(0)) => return self.bool(n.c), (Some(0), Some(1)) => return self.not(n.c), _ => {} }
        }
        if n.p == 1 { return self.un(I32_WRAP_I64, a); }
        let z = self.c64(0); self.two(I64_NE, I32, 1, a, z)
    }
    /// An i32 condition as 0 or 1.
    fn bool(&mut self, c: Id) -> Id { if self.p(c) <= 1 { c } else { let z = self.c32(0); self.two(I32_NE, I32, 1, c, z) } }
    fn not(&mut self, c: Id) -> Id {
        let n = self.at(c); if let Some(k) = n.k { return self.truth(k == 0); }
        if let Some(q) = opposite(n.op) { return self.bin(q, n.a, n.b); }
        match n.op { I64_EQZ => self.nz(n.a), I32_EQZ => self.bool(n.a), _ => self.one(I32_EQZ, I32, 1, c) }
    }
    /// An operation with one operand.
    fn un(&mut self, q: u8, a: Id) -> Id {
        if q == I32_EQZ { return self.not(a); }
        let n = self.at(a);
        if let Some(v) = n.k {
            match q {
                I64_EQZ => return self.truth(v == 0), I32_WRAP_I64 => return self.c32(v), I64_EXTEND_I32_U => return self.c64(v),
                I64_CTZ => return self.c64(v.trailing_zeros() as u64), I64_CLZ => return self.c64(v.leading_zeros() as u64),
                I64_EXTEND_I32_S => return self.c64(v as i32 as i64 as u64), _ => {}
            }
        }
        match q {
            I64_EQZ => {
                if n.op == I64_EXTEND_I32_U { return self.not(n.a); } if n.op == I64_XOR && self.kb(&n) == Some(1) && n.p == 1 { return self.nz(n.a); }
                self.one(q, I32, 1, a)
            }
            I32_WRAP_I64 => {
                if n.op == I64_EXTEND_I32_U { return n.a; } if n.op == I64_AND && self.kb(&n).is_some_and(|k| k & M32 == M32) { return self.un(q, n.a); }
                self.one(q, I32, n.p & M32, a)
            }
            I64_EXTEND_I32_U => { if n.op == I32_WRAP_I64 { let m = self.c64(M32); return self.bin(I64_AND, n.a, m); } self.one(q, I64, n.p, a) }
            _ if q <= I32_POPCNT => self.one(q, I32, M32, a),
            I64_CLZ..=I64_POPCNT => self.one(q, I64, 127, a),
            _ => self.one(q, I64, ALL, a),
        }
    }
    /// `c` ? `a` : `b`
    fn sel(&mut self, a: Id, b: Id, mut c: Id) -> Id {
        let n = self.at(c); if let Some(k) = n.k { return if k != 0 { a } else { b }; } if a == b { return a; }
        if n.op == I32_EQZ { return self.sel(b, a, n.a); } if n.op == I32_NE && self.kb(&n) == Some(0) { c = n.a; }
        let t = self.at(a).t;
        if t == I64 {
            match (self.k(a), self.k(b)) {
                (Some(1), Some(0)) => { let c = self.bool(c); return self.un(I64_EXTEND_I32_U, c); }
                (Some(0), Some(1)) => { let c = self.not(c); return self.un(I64_EXTEND_I32_U, c); } _ => {}
            }
        }
        self.mk(SELECT, t, self.p(a) | self.p(b), a, b, c, 0, None)
    }

    /// What a load, a global or a call gives.
    fn given(&mut self, i: &'a Ins, t: u8, p: u64, a: Id) -> Id {
        let q = self.put(Node { op: GIVEN, t, p, k: None, a, b: NONE, c: NONE, x: 0 }); self.fx.push(Fx::Given(q, i)); q
    }
    fn block(&mut self, ins: &'a [Ins], term: &Term) -> Result<(), String> {
        const EMPTY: &str = "fuse: stack"; let mut st: Vec<Id> = vec![];
        for i in ins {
            macro_rules! pop { () => { st.pop().ok_or(EMPTY)? } }
            match i {
                Ins::Idx(op::LOCAL_GET, l) => { let q = self.get(*l)?; st.push(q); }
                Ins::Idx(op::LOCAL_SET, l) => { let q = pop!(); self.loc.insert(*l, q); }
                Ins::Idx(op::LOCAL_TEE, l) => { let q = *st.last().ok_or(EMPTY)?; self.loc.insert(*l, q); }
                Ins::I32(v) => { let q = self.c32(*v as u32 as u64); st.push(q); }
                Ins::I64(v) => { let q = self.c64(*v as u64); st.push(q); }
                Ins::Op(op::DROP) => { pop!(); }
                Ins::Mark(_, l) => { let v = l.iter().map(|l| self.get(*l)).collect::<Result<_, _>>()?; self.fx.push(Fx::Do(i, v)); }
                Ins::Op(op::NOP) => self.fx.push(Fx::Do(i, vec![])),
                Ins::Idx(op::GLOBAL_GET, _) => { let q = self.given(i, I32, M32, NONE); st.push(q); }
                Ins::Typed(q, _, t) => { let p = if *q == op::GLOBAL_GET { full(*t) } else { ALL }; let q = self.given(i, *t, p, NONE); st.push(q); }
                Ins::Idx(op::GLOBAL_SET, _) => { let v = pop!(); self.fx.push(Fx::Do(i, vec![v])); }
                Ins::Mem(q @ op::I32_LOAD..=op::I64_LOAD32_U, ..) => {
                    let a = pop!(); let t = if matches!(*q, I32_LOAD | I32_LOAD8_S..=I32_LOAD16_U) { I32 } else { I64 };
                    let p = match *q { I32_LOAD | I64_LOAD32_U => M32, I32_LOAD8_U | I64_LOAD8_U => 255, I32_LOAD16_U | I64_LOAD16_U => 65535, _ => ALL };
                    let q = self.given(i, t, p & full(t), a); st.push(q);
                }
                Ins::Mem(..) | Ins::List(..) => { let v = pop!(); let a = pop!(); self.fx.push(Fx::Do(i, vec![a, v])); }
                Ins::Pre(op::PREFIX_FC, ..) => { let c = pop!(); let y = pop!(); let x = pop!(); self.fx.push(Fx::Do(i, vec![x, y, c])); }
                Ins::Op(op::SELECT) => { let c = pop!(); let y = pop!(); let x = pop!(); let q = self.sel(x, y, c); st.push(q); }
                _ => {
                    let q = if effect(i)?.0 == 2 { let y = pop!(); let x = pop!(); self.bin(i.op(), x, y) } else { let x = pop!(); self.un(i.op(), x) };
                    st.push(q);
                }
            }
        }
        if matches!(term, Term::If(..) | Term::Sw(..)) { self.end = Some(st.pop().ok_or(EMPTY)?); }
        if st.is_empty() { Ok(()) } else { Err("fuse: values left on the stack".into()) }
    }

    /// The locals (as they were at the start of the block) that a value is made of, in the order they are met, added to `o`.
    fn leaves(&self, q: Id, o: &mut Set) { let mut seen = Set::new(self.n.len()); self.walk(q, &mut seen, o); }
    fn walk(&self, q: Id, seen: &mut Set, o: &mut Set) {
        let n = self.at(q); if n.k.is_some() || !seen.add(q) { return; } if n.op == LOCAL { o.add(n.x as u32); }
        for c in [n.a, n.b, n.c] { if c != NONE { self.walk(c, seen, o); } }
    }
    /// The locals that the effects and the last jump of the block need.
    fn needed(&self, locals: usize) -> Set {
        let mut o = Set::new(locals); let mut seen = Set::new(self.n.len());
        for f in &self.fx {
            match f {
                Fx::Do(_, v) => for v in v { self.walk(*v, &mut seen, &mut o); },
                Fx::Given(q, _) => { let a = self.at(*q).a; if a != NONE { self.walk(a, &mut seen, &mut o); } }
            }
        }
        if let Some(e) = self.end { self.walk(e, &mut seen, &mut o); } o
    }
}

/// For every block the locals whose value it (or what follows) needs from before; `out`: what is needed after the last block. The order in each set is the
/// order of the JS.
struct Needs { need: Vec<Set>, locals: usize }
impl Needs {
    fn find(g: &Graph, live: &[usize], runs: &[Option<Run>], out: &[u32], locals: usize) -> Self {
        let mut s = Needs { need: (0..g.term.len()).map(|_| Set::new(0)).collect(), locals };
        for &k in live { if let Some(r) = &runs[k] { s.need[k] = r.needed(locals); } }
        // what a value needs is looked up again and again; the sets only grow, so a block whose followers are as they were at the last visit has nothing new
        let mut memo: Vec<Map<u32, Vec<u32>>> = vec![]; memo.resize_with(g.term.len(), Map::default); let mut last = vec![usize::MAX; g.term.len()];
        loop {
            let mut changed = false;
            for &k in live.iter().rev() {
                let Some(r) = &runs[k] else { continue }; let size = g.term[k].succ().iter().map(|n| s.need[*n].len()).sum(); if last[k] == size { continue; }
                last[k] = size;
                let was = s.need[k].len();
                for l in s.after(g, k, out).list {
                    match r.loc.get(&l) {
                        None => { s.need[k].add(l); }
                        Some(q) => for x in memo[k].entry(*q).or_insert_with(|| { let mut o = Set::new(locals); r.leaves(*q, &mut o); o.list }) {
                            s.need[k].add(*x);
                        }
                    }
                }
                changed |= s.need[k].len() != was;
            }
            if !changed { return s; }
        }
    }
    /// The locals that are needed after block `k`.
    fn after(&self, g: &Graph, k: usize, out: &[u32]) -> Set {
        let mut o = Set::new(self.locals); let next = g.term[k].succ(); for n in &next { for l in &self.need[*n].list { o.add(*l); } }
        if next.is_empty() { for l in out { o.add(*l); } } o
    }
}

/// Writes the values of one block as instructions. A value that is used more than once goes to a temporary local.
struct Writer<'r, 'a> { r: &'r Run<'a>, uses: Vec<u32>, at: Vec<Option<u32>>, o: Vec<Ins>, temps: &'r mut Temps, used: [usize; 2] }
/// The temporaries (i32, i64), used again from block to block.
struct Temps { types: Vec<u8>, pool: [Vec<u32>; 2] }
impl Writer<'_, '_> {
    fn temp(&mut self, t: u8) -> u32 {
        let j = (t == I64) as usize; let n = self.used[j];
        if n == self.temps.pool[j].len() { self.temps.pool[j].push(self.temps.types.len() as u32); self.temps.types.push(t); } self.used[j] += 1;
        self.temps.pool[j][n]
    }
    fn count(&mut self, q: Id) {
        self.uses[q as usize] += 1; let n = self.r.at(q);
        if self.uses[q as usize] == 1 && n.op != GIVEN { for c in [n.a, n.b, n.c] { if c != NONE { self.count(c); } } }
    }
    fn value(&mut self, q: Id) -> Result<(), String> {
        let n = self.r.at(q);
        if let Some(k) = n.k { self.o.push(if n.t == I64 { Ins::I64(k as i64) } else { Ins::I32(k as i32) }); return Ok(()); }
        if n.op == LOCAL { self.o.push(Ins::Idx(op::LOCAL_GET, n.x as u32)); return Ok(()); }
        if let Some(l) = self.at[q as usize] { self.o.push(Ins::Idx(op::LOCAL_GET, l)); return Ok(()); }
        if n.op == GIVEN { return Err("fuse: order".into()); }
        for c in [n.a, n.b, n.c] { if c != NONE { self.value(c)?; } } self.o.push(Ins::Op(n.op));
        if self.uses[q as usize] > 1 { let l = self.temp(n.t); self.at[q as usize] = Some(l); self.o.push(Ins::Idx(op::LOCAL_TEE, l)); } Ok(())
    }
    /// The whole block; `set`: the locals that must have their new value at its end.
    fn block(mut self, set: &[u32]) -> Result<Vec<Ins>, String> {
        let r = self.r; for f in &r.fx { if let Fx::Do(_, v) = f { for v in v { self.count(*v); } } } if let Some(e) = r.end { self.count(e); }
        for l in set { self.count(r.loc[l]); }
        let mut fx = vec![]; // from the back: the addresses of the loads that are used count as uses
        for f in r.fx.iter().rev() {
            if let Fx::Given(q, _) = f { if self.uses[*q as usize] == 0 { continue; } let a = r.at(*q).a; if a != NONE { self.count(a); } } fx.push(f);
        }
        for f in fx.into_iter().rev() {
            match f {
                Fx::Given(q, i) => {
                    let n = r.at(*q); if n.a != NONE { self.value(n.a)?; } self.o.push(match i { Ins::Typed(q, x, _) => Ins::Idx(*q, *x), i => (*i).clone() });
                    let l = self.temp(n.t); self.at[*q as usize] = Some(l); self.o.push(Ins::Idx(op::LOCAL_SET, l));
                }
                Fx::Do(i @ Ins::Mark(_, l), v) => {
                    for (l, v) in l.iter().zip(v) { self.value(*v)?; self.o.push(Ins::Idx(op::LOCAL_SET, *l)); } self.o.push((*i).clone());
                }
                Fx::Do(i, v) => { for v in v { self.value(*v)?; } self.o.push((*i).clone()); }
            }
        }
        if let Some(e) = r.end { self.value(e)?; } for l in set { self.value(r.loc[l])?; } self.o.extend(set.iter().rev().map(|l| Ins::Idx(op::LOCAL_SET, *l)));
        Ok(self.o)
    }
}

/// A block that is the only way into the next one takes it over.
fn chains(g: &mut Graph) {
    let live = reach(g); let n = g.term.len(); let (mut pre, mut gone) = (vec![0; n], vec![false; n]);
    for &k in &live { for t in g.term[k].succ() { pre[t] += 1; } }
    for k in live {
        if gone[k] { continue; }
        while let Term::Br(t) = g.term[k] {
            if t == k || pre[t] != 1 || t == g.entry { break; } let more = std::mem::take(&mut g.ins[t]); g.ins[k].extend(more);
            g.term[k] = std::mem::replace(&mut g.term[t], Term::Ret); gone[t] = true;
        }
    }
}

/// `code`: flat instructions of one function without a result; `types`: of all its locals; `entry`: what is known at the start; `out`: the locals read
/// afterwards. Returns the new code and the types of all locals.
pub fn simplify(code: &[Ins], types: &[u8], entry: impl Fn(usize) -> Known, out: &[u32]) -> Result<(Vec<Ins>, Vec<u8>), String> {
    let mut g = graph_of(code, types.to_vec())?; chains(&mut g); let types = std::mem::take(&mut g.locals); let mut live = reach(&g);
    let mut info: Vec<Known> = (0..types.len()).map(&entry).collect();
    // what each local can be, over all its assignments
    for round in 0.. {
        if round > 40 { return Err("fuse: no fixed point".into()); } let mut changed = false;
        for &k in &live {
            let r = Run::of(&types, &info, &g.ins[k], &g.term[k])?;
            let new: Vec<_> = r.loc.iter().filter_map(|(l, q)| { let n = r.at(*q); (n.op != LOCAL || n.x != *l as u64).then_some((*l as usize, n.k, n.p)) })
                .collect();
            for (l, c, p) in new {
                let p = if round > 6 && c.is_none() { spread(p) | if round > 10 { full(types[l]) } else { 0 } } else { p }; changed |= info[l].widen(c, p);
            }
        }
        if !changed { break; }
    }
    // the final form; a condition with a known answer goes away
    let mut runs: Vec<Option<Run>> = vec![]; runs.resize_with(g.term.len(), || None); let mut cut = false;
    for &k in &live {
        let mut r = Run::of(&types, &info, &g.ins[k], &g.term[k])?;
        if let (Some(e), Term::If(yes, no)) = (r.end, &g.term[k]) {
            let (yes, no, n) = (*yes, *no, r.at(e));
            if let Some(v) = n.k {
                g.term[k] = Term::Br(if v != 0 { yes } else { no }); r.end = None; cut = true;
            } else if n.op == I32_EQZ {
                r.end = Some(n.a); g.term[k] = Term::If(no, yes);
            } else if n.op == I32_NE && r.kb(&n) == Some(0) {
                r.end = Some(n.a);
            }
        }
        runs[k] = Some(r);
    }
    if cut { live = reach(&g); }
    let needs = Needs::find(&g, &live, &runs, out, types.len()); let mut temps = Temps { types: types.clone(), pool: [vec![], vec![]] };
    let mut done: Vec<(usize, Vec<Ins>)> = vec![];
    for &k in &live {
        let Some(r) = &runs[k] else { continue };
        let set: Vec<u32> = needs.after(&g, k, out).list.into_iter()
            .filter(|l| r.loc.get(l).is_some_and(|q| { let n = r.at(*q); n.op != LOCAL || n.x != *l as u64 })).collect();
        done.push((k, Writer { r, uses: vec![0; r.n.len()], at: vec![None; r.n.len()], o: vec![], temps: &mut temps, used: [0, 0] }.block(&set)?));
    }
    drop(runs); for (k, c) in done { g.ins[k] = c; }
    Ok((tidy(structured(&g)?), temps.types))
}

/// The locals whose value at the start of `code` can matter for what it does (not only for their own next value).
pub fn needs(code: &[Ins], types: &[u8]) -> Result<Set, String> {
    let g = graph_of(code, types.to_vec())?; let live = reach(&g); let info: Vec<Known> = g.locals.iter().map(|t| Known::bits(full(*t))).collect();
    let mut runs: Vec<Option<Run>> = vec![]; runs.resize_with(g.term.len(), || None);
    for &k in &live { runs[k] = Some(Run::of(&g.locals, &info, &g.ins[k], &g.term[k])?); }
    let mut n = Needs::find(&g, &live, &runs, &[], g.locals.len()); Ok(n.need.swap_remove(g.entry))
}

//! Brute-force test of the rules of the jump over idle clocks (`skip.rs`): for random a and b the prediction must hold for every k up to the limit.
//! Port of `docs/research/measurements/web-sim-g0/rules-test.mjs`; a small interpreter for the few instructions of the rules stands in for the runtime.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use similera_fastsim::skip::{rules, NAMES};
use similera_fastsim::wasm::{op::*, parse, uleb, Ins};

/// The rules' functions and the global with the limit.
struct Rules { code: Vec<Vec<Ins>>, limit: u64 }
impl Rules {
    fn new() -> Self {
        let mut c = vec![]; uleb(&mut c, NAMES.len() as u64); for r in rules(0, 0) { uleb(&mut c, r.len() as u64); c.extend(r); }
        let mut m = b"\0asm\x01\0\0\0\x0a".to_vec(); uleb(&mut m, c.len() as u64); m.extend(c);
        Rules { code: parse(&m).unwrap().codes.into_iter().map(|c| c.code).collect(), limit: 0 }
    }
    fn call(&mut self, name: &str, args: &[u64]) -> u64 {
        self.limit = 1 << 62; let mut st = args.to_vec(); self.run(NAMES.iter().position(|n| *n == name).unwrap(), &mut st); st.pop().unwrap_or(0)
    }
    /// Runs one function; its arguments are on the stack.
    fn run(&mut self, f: usize, st: &mut Vec<u64>) {
        let n = match NAMES[f] { "lim" => 1, "cross" => 3, _ => 4 }; let mut l = st.split_off(st.len() - n); l.resize(8, 0); let code = self.code[f].clone();
        let mut at = 0;
        // the end of the branch that starts after `at`: at its else (if `other`) or its end
        let skip = |mut at: usize, other: bool| {
            let mut d = 0;
            loop { at += 1; match code[at].op() { IF => d += 1, ELSE if d == 0 && other => return at, END if d == 0 => return at, END => d -= 1, _ => {} } }
        };
        while at < code.len() {
            match &code[at] {
                Ins::I64(v) => st.push(*v as u64), Ins::Idx(LOCAL_GET, i) => st.push(l[*i as usize]), Ins::Idx(LOCAL_SET, i) => l[*i as usize] = st.pop()
                    .unwrap(),
                Ins::Idx(GLOBAL_GET, _) => st.push(self.limit), Ins::Idx(GLOBAL_SET, _) => self.limit = st.pop().unwrap(), Ins::Idx(CALL, f) => self
                    .run(*f as usize, st),
                Ins::Block(IF, _) => if st.pop().unwrap() == 0 { at = skip(at, true); }, Ins::Op(ELSE) => at = skip(at, false), Ins::Op(END) => {}
                Ins::Op(RETURN) => return,
                Ins::Op(q @ (I64_EQZ | I32_EQZ)) => { let v = st.pop().unwrap(); let _ = q; st.push((v == 0) as u64); }
                Ins::Op(I64_CTZ) => { let v = st.pop().unwrap(); st.push(v.trailing_zeros() as u64); }
                Ins::Op(q) => { let y = st.pop().unwrap(); let x = st.pop().unwrap(); st.push(apply(*q, x, y)); }
                i => panic!("{i:?} in a rule"),
            }
            at += 1;
        }
    }
}
fn apply(q: u8, x: u64, y: u64) -> u64 {
    let (sx, sy, n) = (x as i64, y as i64, y as u32 & 63);
    match q {
        I64_EQ => (x == y) as u64, I64_NE => (x != y) as u64, I64_LT_S => (sx < sy) as u64, I64_LT_U => (x < y) as u64, I64_GT_S => (sx > sy) as u64,
        I64_GT_U => (x > y) as u64,
        I64_ADD => x.wrapping_add(y), I64_SUB => x.wrapping_sub(y), I64_MUL => x.wrapping_mul(y), I64_DIV_U => x / y, I64_REM_U => x % y, I64_AND => x & y,
        I64_OR | I32_OR => x | y,
        I64_XOR => x ^ y, I64_SHL => x << n, I64_SHR_S => (sx >> n) as u64, I64_SHR_U => x >> n, _ => panic!("opcode {q} in a rule"),
    }
}

/// The random numbers of the JS test.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); self.0 >> 11 }
    fn pick<T: Copy>(&mut self, a: &[T]) -> T { a[(self.next() % a.len() as u64) as usize] }
    fn value(&mut self) -> u64 {
        let w = self.pick(&[2, 4, 8, 16, 27, 32, 63, 64]); let m = u64::MAX >> (64 - w); let v = self.next().wrapping_mul(self.next() | 1) & m;
        let bit = 1u64 << (v % w);
        self.pick(&[v, v, 0, 1, m, m.wrapping_sub(v & 7), bit, bit.wrapping_neg(), u64::MAX - (v & 15), (1 << 63) + (v & 7)])
    }
    fn slope(&mut self) -> u64 { let v = self.value(); self.pick(&[1, 1, -1i64 as u64, -1i64 as u64, 2, -2i64 as u64, 3, 16, -256i64 as u64, 1000, v]) }
}

#[test]
fn the_rules_hold_up_to_the_limit() {
    let ops = [("and", I64_AND), ("or", I64_OR), ("xor", I64_XOR), ("mul", I64_MUL), ("shl", I64_SHL), ("shru", I64_SHR_U), ("shru", I64_SHR_S),
        ("divu", I64_DIV_U), ("remu", I64_REM_U), ("eq", I64_EQ),
        ("ltu", I64_LT_U), ("gtu", I64_GT_U), ("lts", I64_LT_S), ("gts", I64_GT_S)];
    let (mut r, mut q) = (Rules::new(), Random(12345)); const TRIES: usize = 60000; let at = |a: u64, b: u64, k: u64| a.wrapping_add(b.wrapping_mul(k));
    for (name, op) in ops {
        let mut above = 0;
        for _ in 0..TRIES {
            let a1 = q.value(); let a2 = [q.value(), q.value(), a1.wrapping_add(q.next() % 40).wrapping_sub(20)][(q.next() % 3) as usize];
            let (mut b1, mut b2) = (q.slope(), 0);
            match q.next() % 8 { 0 => b2 = q.slope(), 1..=3 => { b2 = b1; b1 = 0; } _ => {} } let divides = matches!(op, I64_DIV_U | I64_REM_U);
            if divides && a2 == 0 || b1 == 0 && b2 == 0 { continue; }
            let b = r.call(name, &[a1, b1, a2, b2]); let n = r.limit; above += (n > 0) as usize; let v0 = apply(op, a1, a2);
            // comparisons, divisions and shifts to the right keep their value (the probe drops the slope); a shift by 0 keeps the slope
            let flat = matches!(op, I64_DIV_U | I64_SHR_U | I64_SHR_S | I64_EQ | I64_LT_U | I64_GT_U | I64_LT_S | I64_GT_S)
                && !(name == "shru" && a2 & 63 == 0);
            let b = if flat { 0 } else { b };
            for k in [0, 1, 2, 3, n.saturating_sub(1), n, n / 2, n / 3, n.saturating_sub(2), q.next() % (n + 1)] {
                if k > n || divides && at(a2, b2, k) == 0 { continue; }
                assert_eq!(apply(op, at(a1, b1, k), at(a2, b2, k)), at(v0, b, k), "{name} a1 {a1} b1 {b1} a2 {a2} b2 {b2} k {k} limit {n}");
            }
        }
        assert!(above > TRIES / 50, "{name}: the limit is almost always 0 ({above})");
    }
    for _ in 0..TRIES {
        for d in [7u32, 15, 31] {
            let (a, b1) = (q.value(), q.slope()); if b1 == 0 { continue; } let f = |v: u64| ((v << (63 - d)) as i64 >> (63 - d)) as u64;
            let b = r.call("sext", &[a, b1, 1 << d, b1]); let n = r.limit;
            for k in [0, 1, 2, n, n / 2] { if k <= n { assert_eq!(f(at(a, b1, k)), at(f(a), b, k), "sext a {a} b {b1} d {d} k {k}"); } }
        }
    }
}

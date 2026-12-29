// Jumps over clocks in which only counters move. A probe runs one clock on paper: every 64-bit value is a + b*k (mod 2^64), where k is the number of clocks from now.
// b of a register is what the last real clock added to it. Adding, subtracting, multiplying by a steady value and shifting left keep that form exactly.
// Every other operation (compare, mask, shift right, ...) gives the same answer, or the same form, only up to some k: the probe keeps the smallest such k.
// When the clock ends with every register at a + b, and no watched output has moved, the design makes the same step k times: the registers can be set to a + b*(k+1).
// Nothing is guessed: if a rule does not cover an operation, the limit becomes 0 and no clock is skipped.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import { effect } from './fuse.js';
import { emit, uleb } from './wasm.js';
const VOID = 64, I32 = 127, I64 = 126, G = i => [32, i], P = i => [33, i], c64 = v => [66, BigInt.asIntN(64, BigInt(v))], c32 = v => [65, v], MIN = -(1n << 63n);
const op = { eq: 81, ne: 82, lts: 83, ltu: 84, gts: 85, gtu: 86, les: 87, leu: 88, ges: 89, geu: 90, clz: 121, ctz: 122, add: 124, sub: 125, mul: 126, divu: 128, remu: 130, and: 131, or: 132, xor: 133, shl: 134, shrs: 135, shru: 136 };
const eqz = [80], add = [op.add], sub = [op.sub], and = [op.and], If = (c, a, b) => [...c, [4, VOID], ...a, ...(b ? [[5], ...b] : []), [11]];
const body = (locals, code) => { const o = locals ? [1, ...uleb(locals), I64] : [0]; for (const i of [...code, [11]]) for (const q of emit(i)) o.push(q); return o; };
// The rules, as functions (a1, b1, a2, b2) -> b of the result; `f0` is the index of the first one, `gN` the global with the limit. Called only when b1 or b2 is not 0.
// lim(v): the limit is at most v. cross(a, b, D): a + b*k stays in the same group of D numbers (D = 0: all of 0..2^64-1).
export const NAMES = ['lim', 'cross', 'and', 'or', 'xor', 'mul', 'shl', 'shru', 'divu', 'remu', 'eq', 'ltu', 'gtu', 'lts', 'gts', 'none', 'sext'];
export function rules(f0, gN) { const F = n => [16, f0 + NAMES.indexOf(n)], a1 = G(0), b1 = G(1), a2 = G(2), b2 = G(3), none = [c64(0), F('lim'), c64(0), [15]], call = (n, ...q) => [...q.flat(), F(n)], x = 4, y = 5;
  const swap = [...If([b2, eqz, [69]], [...If([b1, eqz, [69]], none), a1, P(x), a2, P(0), G(x), P(2), b2, P(1)])]; // afterwards: 0/1 the moving value, 2 the steady one
  const below = [c64(1), G(x), [op.shl], c64(1), sub]; // the bits under u
  // or, xor: steady ones only above the moving part (from bit t > u) leave it as it is; a run of ones from u to y covers it (or: steady, xor: turned round)
  const above = [b1, [op.ctz], P(x), a2, G(x), [op.shru], G(x), [op.shl], P(y), ...If([G(y), eqz], [b1, [15]]), ...If([G(y), [op.ctz], G(x), [op.gtu]], [a1, b1, c64(1), G(y), [op.ctz], [op.shl], F('cross'), b1, [15]])];
  const ones = [a2, ...below, [op.or], c64(-1), [op.xor], [op.ctz], P(y), ...If([G(y), c64(64), [op.ne]], [a1, b1, c64(1), G(y), [op.shl], F('cross')])];
  return {
    lim: [1, 0, body(0, If([G(0), [35, gN], [op.ltu]], [G(0), [36, gN]]))],
    // r = a mod D; b > 0: (D - 1 - r) / b, b < 0: r / -b
    cross: [3, 0, body(1, [...If([b1, eqz], [[15]]), ...If([a2, eqz], [a1, P(3)], [a1, a2, [op.remu], P(3), ...If([a2, a2, c64(1), sub, and, eqz, [69]], call('cross', [a1], [b1], [c64(0)]))]), ...If([b1, c64(0), [op.gts]], [a2, c64(1), sub, G(3), sub, b1, [op.divu], F('lim')], [G(3), c64(0), b1, sub, [op.divu], F('lim')])])],
    // u = lowest set bit of b: the bits below it never change. A run of ones in the mask from u to y lets the moving part through; zeros from u to t stop it.
    and: [4, 1, body(2, [...swap, ...If([a2, eqz], [c64(0), [15]]), b1, [op.ctz], P(x), a2, ...below, [op.or], c64(-1), [op.xor], [op.ctz], P(y), ...If([G(y), c64(64), [op.eq]], [b1, [15]]), ...If([G(y), G(x), [op.gtu]], [a1, b1, c64(1), G(y), [op.shl], F('cross'), b1, [15]]),
      ...If([a2, G(x), [op.shru], eqz], [c64(0), [15]]), a1, b1, c64(1), a2, G(x), [op.shru], [op.ctz], G(x), add, [op.shl], F('cross'), c64(0)])],
    or: [4, 1, body(2, [...swap, ...above, ...ones, c64(0)])], xor: [4, 1, body(2, [...swap, ...above, ...ones, c64(0), b1, sub])],
    mul: [4, 1, body(2, [...swap, b1, a2, [op.mul]])], shl: [4, 1, body(2, [...If([b2, eqz, [69]], none), b1, a2, [op.shl]])],
    shru: [4, 1, body(2, [...If([b2, eqz, [69]], none), ...If([a2, c64(63), and, eqz], [b1, [15]]), a1, b1, c64(1), a2, [op.shl], F('cross'), c64(0)])],
    divu: [4, 1, body(2, [...If([b2, eqz, [69], a2, eqz, [114]], none), a1, b1, a2, F('cross'), a1, b1, c64(0), F('cross'), c64(0)])], remu: [4, 1, body(2, [...If([b2, eqz, [69], a2, eqz, [114]], none), a1, b1, a2, F('cross'), a1, b1, c64(0), F('cross'), b1])],
    // equal: the difference reaches 0 after |difference| / |b| clocks at the earliest
    eq: [4, 1, body(2, [a1, a2, sub, P(x), b1, b2, sub, P(y), ...If([G(y), eqz], [c64(0), [15]]), ...If([G(x), eqz], none), ...If([G(y), c64(0), [op.lts]], [G(x), c64(1), sub, c64(0), G(y), sub, [op.divu], F('lim')], [c64(-1), G(x), sub, G(y), [op.divu], F('lim')]), c64(0)])],
    ltu: [4, 1, body(2, [a1, b1, c64(0), F('cross'), a2, b2, c64(0), F('cross'), b1, b2, sub, P(y), ...If([b1, b2, [op.xor], b1, G(y), [op.xor], and, c64(0), [op.lts]], none), ...If([a1, a2, [op.ltu]], If([G(y), c64(0), [op.gts]], [a2, c64(1), sub, a1, sub, G(y), [op.divu], F('lim')]), If([G(y), c64(0), [op.lts]], [a1, a2, sub, c64(0), G(y), sub, [op.divu], F('lim')])), c64(0)])],
    gtu: [4, 1, body(0, [a2, b2, a1, b1, F('ltu')])], lts: [4, 1, body(0, [a1, c64(MIN), add, b1, a2, c64(MIN), add, b2, F('ltu')])], gts: [4, 1, body(0, [a2, b2, a1, b1, F('lts')])], none: [4, 1, body(0, [c64(0), F('lim'), c64(0)])],
    sext: [4, 1, body(0, [a1, b1, a2, F('cross'), b1])] }; }
export const TYPES = [[96, 1, I64, 0], [96, 4, I64, I64, I64, I64, 1, I64], [96, 0, 1, I64], [96, 3, I64, I64, I64, 0]]; // the kinds 0, 1, 2 (the probe) and 3
const RULE = { [op.and]: 'and', [op.or]: 'or', [op.xor]: 'xor', [op.mul]: 'mul', [op.shl]: 'shl', [op.shru]: 'shru', [op.shrs]: 'shru', [op.divu]: 'divu', [op.remu]: 'remu', [op.eq]: 'eq', [op.ne]: 'eq', [op.lts]: 'lts', [op.ges]: 'lts', [op.gts]: 'gts', [op.les]: 'gts', [op.ltu]: 'ltu', [op.geu]: 'ltu', [op.gtu]: 'gtu', [op.leu]: 'gtu' };
const FIXED = new Set([op.shru, op.shrs, op.divu]), LD = { 54: [40, I32, 32], 55: [41, I64, 64], 58: [45, I32, 8], 59: [47, I32, 16], 60: [49, I64, 8], 61: [51, I64, 16], 62: [53, I64, 32] };
// code: one clock without the change list, state in locals; types: the locals' types (index 0 first); slots: [{ l, n }]; levels: the i32 locals with the clocks' levels;
// out: the locals with the watched outputs; [1, 'check'] in the code marks where they are compared; at: address of the shadow table (a, b per slot; then the levels; then the last outputs). Returns the body of the probe.
export function probe(code, types, slots, levels, out, at, { f0, gN, moving, where }) {
  const T = types.slice(), fresh = t => (T.push(t), T.length - 1), F = n => [16, f0 + NAMES.indexOf(n)], A1 = fresh(I64), B1 = fresh(I64), A2 = fresh(I64), B2 = fresh(I64), R = fresh(I64), RB = fresh(I64), J = fresh(I32), V = fresh(I32);
  const mark = (o, q) => { if (!where) return; why.push(q); o.push([35, gN], eqz, [4, VOID], ...stopAt(q), [11]); };
  const slope = new Map(), sl = l => { if (!slope.has(l)) slope.set(l, fresh(I64)); return slope.get(l); }, hot = new Set(slots.filter(s => moving(s)).map(s => s.l)), why = [], stopAt = q => { if (!where) return [c64(0), [15]]; why.push(q); return [c32(why.length), [36, where], c64(0), [15]]; };
  const lv = at + 16 * slots.length, lo = lv + 8 * levels.length, check = o => out.forEach((v, i) => { o.push(G(v), c32(lo + 8 * i), [41, 0, 0], [op.ne]); if (hot.has(v)) o.push(G(sl(v)), eqz, [69], [114]); o.push([4, VOID], ...stopAt('output ' + i), [11]); });
  // which locals can move at all
  const walk = emitTo => { const st = []; let grew = false, n = -1; const o = emitTo, heat = l => { if (!hot.has(l)) { hot.add(l); grew = true; } };
    const push = (t, m) => st.push({ t, m }), pop = () => st.pop() || { t: I64, m: false }, take = (v, a, b) => { if (!o) return; if (v.m) o.push(P(b)); o.push(P(a)); }, B = (v, b) => v.m ? G(b) : c64(0);
    for (const i of code) { const k = i[0]; n++; if (k === 1) { if (o && i[1] === 'check') check(o); continue; }
      if (k === 4 || k === 13 || k === 14) { pop(); if (o && k === 4) { o.push(P(J), [35, gN], eqz, [4, VOID], ...stopAt('limit 0 before instruction ' + n), [11], G(J)); } o?.push(i); continue; } if (k === 2 || k === 3 || k === 5 || k === 11 || k === 12) { o?.push(i); continue; }
      if (k === 32) { const m = hot.has(i[1]); push(T[i[1]], m); o?.push(i); if (m) o?.push(G(sl(i[1]))); continue; }
      if (k === 33 || k === 34) { const v = pop(); if (v.m && T[i[1]] === I64) heat(i[1]); const m = hot.has(i[1]); if (o) { if (m) { if (!v.m) o.push(c64(0)); o.push(P(sl(i[1])), P(i[1])); } else o.push(P(i[1])); if (k === 34) { o.push(G(i[1])); if (m) o.push(G(sl(i[1]))); } } if (k === 34) push(v.t, m); continue; }
      if (k === 26) { const v = pop(); if (v.m) o?.push([26]); o?.push([26]); continue; } if (k === 36) { pop(); o?.push(...stopAt('global')); o?.push(i); continue; }
      if (k === 27) { pop(); const y = pop(), x = pop(), m = x.m || y.m; if (o) { o.push(P(J)); if (m) { take(y, A2, B2); take(x, A1, B1); o.push(G(A1), G(A2), G(J), [27], B(x, B1), B(y, B2), G(J), [27]); } else o.push(G(J), [27]); } push(x.t, m); continue; }
      if (k in LD) { const v = pop(); pop(); if (o) { const [ld, t, w] = LD[k]; if (v.m) o.push(eqz, [4, VOID], [5], ...stopAt('a moving value goes to memory'), [11]); if (t === I64) o.push(P(R), P(J), G(J), [ld, 0, i[2]], G(R), ...(w < 64 ? [c64((1n << BigInt(w)) - 1n), and] : []), [op.ne]); else o.push(P(V), P(J), G(J), [ld, 0, i[2]], G(V), ...(w < 32 ? [c32(2 ** w - 1), [113]] : []), [71]); o.push([4, VOID], ...stopAt('memory changes at ' + n), [11]); } continue; }
      if (k === 0xfc) { pop(); pop(); pop(); o?.push([26], [26], [26], ...stopAt('memory copy')); if (o) o.push([0]); continue; }
      const [np, ns] = effect(i), t = resultOf(i);
      if (np === 2) { const y = pop(), x = pop(), m = x.m || y.m; if (!m) { o?.push(i); push(t, false); continue; }
        const r = RULE[k], ring = k === op.add || k === op.sub, keep = ring || r && !FIXED.has(k) && t === I64; if (o) { take(y, A2, B2); take(x, A1, B1); o.push(G(A1), G(A2), i); if (ring) o.push(...(!y.m ? [G(B1)] : !x.m && k === op.add ? [G(B2)] : [B(x, B1), B(y, B2), i])); else { o.push(...(x.m && y.m ? [G(B1), G(B2), [op.or]] : [x.m ? G(B1) : G(B2)]), eqz, [4, I64], c64(0), [5], G(A1), B(x, B1), G(A2), B(y, B2), F(r || 'none'), [11]); if (!keep) o.push([26]); mark(o, `rule ${r} at ${n}`); } } push(t, keep); continue; }
      if (np === 1) { const v = pop(); if (!v.m) { o?.push(i); push(t, false); continue; } if (o) o.push(P(B1), P(A1)); const D = { 194: 7, 195: 15, 196: 31 }[k];
        if (D) { if (o) o.push(G(A1), i, G(B1), eqz, [4, I64], c64(0), [5], G(A1), G(B1), c64(1n << BigInt(D)), G(B1), F('sext'), [11]); push(I64, true); } else { if (o) { o.push(G(A1), i, ...(k === 80 ? [G(B1), eqz, [4, VOID], [5], G(A1), G(B1), c64(0), c64(0), F('eq'), [26], [11]] : [G(B1), eqz, [4, VOID], [5], c64(0), F('lim'), [11]])); mark(o, `one-value rule at ${n}`); } push(t, false); } continue; }
      o?.push(i); if (ns) push(t, false); }
    return grew; };
  const w = []; { let g = true; while (g) g = walk(null); walk(w); }
  const o = [c64(1n << 62n), [36, gN]]; slots.forEach((s, i) => { o.push(c32(at + 16 * i), [41, 0, 0], P(s.l)); if (hot.has(s.l)) o.push(c32(at + 16 * i), [41, 0, 8], P(sl(s.l))); else o.push(c32(at + 16 * i), [41, 0, 8], eqz, [4, VOID], [5], ...stopAt('register that must not move ' + s.a), [11]); });
  levels.forEach((l, i) => o.push(c32(lv + 8 * i), [40, 0, 0], P(l))); for (const i of w) o.push(i);
  slots.forEach((s, i) => { o.push(G(s.l), c32(at + 16 * i), [41, 0, 0]); if (hot.has(s.l)) o.push(c32(at + 16 * i), [41, 0, 8], add); o.push([op.ne]); if (hot.has(s.l)) o.push(G(sl(s.l)), c32(at + 16 * i), [41, 0, 8], [op.ne], [114]); o.push([4, VOID], ...stopAt('register ' + s.a + ' not at a + b'), [11]); });
  levels.forEach((l, i) => o.push(G(l), c32(lv + 8 * i), [40, 0, 0], [71], [4, VOID], ...stopAt('level'), [11])); 
  o.push([35, gN], c64(1), add, [11]); void RB;
  const runs = [], L = T; for (const t of L) { const r = runs[runs.length - 1]; if (r && r[1] === t) r[0]++; else runs.push([1, t]); } const bytes = uleb(runs.length); for (const [n, t] of runs) bytes.push(...uleb(n), t); for (const i of o) for (const q of emit(i)) bytes.push(q); return { bytes, why, ins: o.length, hot: slots.filter(s => hot.has(s.l)).length }; }
const resultOf = i => { const o = i[0]; return o === 65 || o === 40 || o >= 44 && o <= 47 || o >= 69 && o <= 120 || o === 167 || o === 35 ? I32 : I64; };

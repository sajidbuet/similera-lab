// Proof G0 of report 80: the fast engine's host. Celox compiles the design to kernels (one per clock edge plus one for the combinational logic);
// this file generates the loop that drives them, as WebAssembly: it finds every edge itself, so clocks made inside the design, gated clocks and
// inputs used as clocks all run. Works in a Worker and in Node.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import { fusedRun } from './fuse.js';
import { rules, NAMES, TYPES } from './skip.js';
const enc = new TextEncoder(), dec = new TextDecoder();
const VOID = 64, I32 = 127, I64 = 126;
const uleb = n => { const o = []; n = BigInt(n); do { let b = Number(n & 127n); n >>= 7n; if (n) b |= 128; o.push(b); } while (n); return o; };
const sleb = n => { const o = []; n = BigInt(n); for (;;) { const b = Number(n & 127n); n >>= 7n; if ((n === 0n && !(b & 64)) || (n === -1n && (b & 64))) { o.push(b); return o; } o.push(b | 128); } };
const i32 = n => [65, ...sleb(n | 0)], i64 = n => [66, ...sleb(BigInt.asIntN(64, BigInt(n)))];
const get = i => [32, ...uleb(i)], set = i => [33, ...uleb(i)], gget = i => [35, ...uleb(i)], gset = i => [36, ...uleb(i)], call = i => [16, ...uleb(i)];
const ld8 = o => [...i32(0), 45, 0, ...uleb(o)], ld64 = o => [...i32(0), 41, 0, ...uleb(o)];
const vec = a => uleb(a.length).concat(...a), sec = (id, a) => [id].concat(uleb(a.length), a), str = s => { const b = [...enc.encode(s)]; return [...uleb(b.length), ...b]; };

export const RING = 1 << 20;                                   // bytes of the change list
export const MAX_KERNELS = 30;
export const MAX_JOIN = 130000;                                 // bytes of kernels: a larger design keeps the simple loop (the optimiser would take too long)

// One compile. `mod`: the compiled Celox module; files: [[path, text]...]. Throws an Error with the reason when Celox refuses.
export function build(mod, top, files, four, opt = 0) {
  const stub = new Proxy({}, { get: () => () => { throw new Error('bindgen'); } });
  const x = new WebAssembly.Instance(mod, { __wbindgen_placeholder__: stub, __wbindgen_externref_xform__: { __wbindgen_externref_table_grow: () => 0, __wbindgen_externref_table_set_null() {} } }).exports;
  const give = s => { const b = enc.encode(s), p = x.alloc(b.length); new Uint8Array(x.memory.buffer).set(b, p); return [p, b.length]; };
  const took = n => new Uint8Array(x.memory.buffer, x.out(), n).slice(), text = n => dec.decode(took(n));
  const guard = f => { try { return f(); } catch (e) { const m = text(x.out_len()); throw new Error('Celox stopped: ' + (m.length < 2000 ? m : e.message)); } };
  x.init(); x.set_four(four ? 1 : 0); x.set_opt?.(opt);
  const r = guard(() => x.compile(...give([top, ...files.flat()].join('\0')))); if (r < 0) throw new Error('Celox: ' + text(-r));
  const L = JSON.parse(text(r)), [groups, procs] = text(x.groups()).split(' | processes: ');
  if (+procs) throw new Error('the design needs the timed runtime (' + procs + ' processes)');
  const plans = JSON.parse(text(x.plans())).events, dom = {};
  for (const [k, p] of Object.entries(plans)) { dom[k] = p; for (const d of [...p.domains, ...p.gated]) dom[d.event] ??= d; }
  const names = groups ? groups.split(', ') : []; if (names.length > MAX_KERNELS) throw new Error('too many clocks (' + names.length + ')');
  const kernels = names.map(n => { const d = dom[n]; if (!d) throw new Error('no plan for the clock ' + n);
    return { name: n, off: d.signal.offset, four: d.signal.fourState, edge: d.edge, tr: took(guard(() => x.event(...give(n)))), sa: guard(() => x.phase(...give(n), 0)) >= 0 && took(x.out_len()), pu: x.phase(...give(n), 1) >= 0 && took(x.out_len()) }; });
  if (kernels.length > 1 && kernels.some(k => !k.sa || !k.pu)) throw new Error('a clock without split kernels');
  const regions = x.regions ? JSON.parse(text(x.regions())) : null; const planes = x.planes && four ? JSON.parse(text(x.planes())) : null; return { regions, planes, layout: L, comb: took(guard(() => x.comb())), image: took(x.image()), kernels, four, warnings: text(x.warn()) };
}

// opts: clk (name of the clock), clkRead (logic other than edges reads the clock), watch (names of the watched signals)
// If the joined loop does not compile (for example too many variables for the browser), the simple loop takes over; `why` says so.
export function instantiate(b, o) { try { return start(b, o); } catch (e) { if (o.fuse === false || !(e instanceof WebAssembly.CompileError)) throw e; const r = start(b, { ...o, fuse: false }); r.why = 'fuse: ' + e.message; return r; } }
function start(b, { clk, clkRead = true, computed = [], watch = [], fuse = true, skip = true, least, most, debug, pair, opt = true, fast = true }) {
  const L = b.layout, S = L.sig, ringAt = (L.total + 64 + 65535) & ~65535, mem = new WebAssembly.Memory({ initial: (ringAt + RING) / 65536 + 5 });
  new Uint8Array(mem.buffer).set(b.image);
  const env = { env: { memory: mem, celox_extern_4294967295() { throw new Error('extern'); }, celox_extern_4294967294() { throw new Error('extern'); } } };
  const fns = [], typeOf = f => { for (const t of [0, I32, I64]) try { new WebAssembly.Instance(new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, ...sec(1, vec([[96, 0, ...(t ? [1, t] : [0])]])), ...sec(2, vec([[...str('m'), ...str('f'), 0, 0]]))])), { m: { f } }); return t; } catch (e) { if (!(e instanceof WebAssembly.LinkError)) throw e; } throw new Error('kernel type'); };
  const add = bytes => { const f = new WebAssembly.Instance(new WebAssembly.Module(bytes), env).exports.run; fns.push([f, typeOf(f)]); return fns.length - 1; };
  const comb = add(b.comb), K = b.kernels.map(k => ({ ...k, tr: add(k.tr), sa: b.kernels.length > 1 ? add(k.sa) : 0, pu: b.kernels.length > 1 ? add(k.pu) : 0 }));
  const hasClk = !!S[clk], sigs = [...new Map(K.map(k => [k.off, { off: k.off, four: k.four }])).values()], clkOff = hasClk ? S[clk][0] : -1;
  // a clock that reaches a block through a submodule's port is a copy: the logic must run after each clock edge then
  if (hasClk && !clkRead) { const u = new Uint8Array(mem.buffer), lv = v => { u[clkOff] = v; if (b.four) u[clkOff + 1] = b.image[clkOff + 1] & 254; fns[comb][0](); return K.filter(k => k.off !== clkOff).map(k => u[k.off] & 1).join(); }; clkRead = lv(0) !== lv(1); u.fill(0); u.set(b.image); }
  const own = K.findIndex(k => k.off === clkOff && k.edge === 'posedge'), simple = !clkRead && own >= 0 && !K.some(k => k.off === clkOff && k.edge !== 'posedge');
  // watched items: value planes, then the unknown planes in four-state mode
  const items = watch.flatMap(n => { const [o, w] = S[n], by = Math.ceil(w / 8); if (w > 64) throw new Error('signal wider than 64 bits: ' + n); const m = w === 64 ? ~0n : (1n << BigInt(w)) - 1n; return b.four ? [[o, m], [o + by, m]] : pair ? [[o, m], [o, 0n]] : [[o, m]]; });
  const rec = 8 + 8 * items.length, ringEnd = ringAt + RING - rec;
  // globals: 0..n-1 last level of each clock signal, then error flag, then the ring pointer, the last value of each watched item
  const G = sigs.length, gErr = G, gPtr = G + 1, gW = G + 2, N = fns.length;
  const ty = [[96, 0, 0], [96, 0, 1, I32], [96, 0, 1, I64], [96, 1, I32, 0], [96, 1, I32, 1, I32], [96, 0, 1, I32]];
  const c = i => [...call(i), ...(fns[i][1] ? [26] : [])], fDetect = N, fSettle = N + 1, fHalf = N + 2, fRun = N + 3, fInit = N + 4, fPoke = N + 5, fNote = N + 6;
  const level = s => [...ld8(s.off), ...i32(1), 113, ...(s.four ? [...ld8(s.off + 1), ...i32(1), 113, ...i32(1), 116, 114] : [])];
  // detect(): bit mask of the kernels whose clock moved to its active edge (IEEE 1800-2023 table 9-2 for x and z)
  const detect = [1, 2, I32, ...[].concat(...sigs.map((s, i) => [...level(s), 34, 0, ...gget(i), 71, 4, VOID,
    ...K.flatMap((k, j) => { if (k.off !== s.off) return []; const act = k.edge === 'posedge' ? [...gget(i), ...i32(1), 71, ...get(0), ...i32(0), 71, 113] : k.edge === 'negedge' ? [...gget(i), ...i32(0), 71, ...get(0), ...i32(1), 71, 113] : i32(1);
      return [...act, ...gget(i), ...get(0), 113, ...i32(2), 113, 69, 113, 4, VOID, ...get(1), ...i32(1 << j), 114, ...set(1), 11]; }),
    ...get(0), ...gset(i), 11])), ...get(1), 11];
  // settle(mask): sample every fired block, then publish all, settle the logic, look again
  const settle = [1, 1, I32, 2, VOID, 3, VOID, ...get(0), 69, 13, 1,
    ...(K.length === 1 ? c(K[0].tr) : K.length ? [...get(0), ...get(0), ...i32(1), 107, 113, 69, 4, VOID,
      ...K.flatMap((k, j) => [...get(0), ...i32(1 << j), 70, 4, VOID, ...c(k.tr), 11]), 5,
      ...K.flatMap((k, j) => [...get(0), ...i32(1 << j), 113, 4, VOID, ...c(k.sa), 11]), ...K.flatMap((k, j) => [...get(0), ...i32(1 << j), 113, 4, VOID, ...c(k.pu), 11]), 11] : []),
    ...c(comb), ...call(fDetect), ...set(0), ...get(1), ...i32(1), 106, 34, 1, ...i32(1000), 74, 4, VOID, ...i32(1), ...gset(gErr), 12, 2, 11, 12, 0, 11, 11, 11];
  // half(level): one edge of the clock
  const half = [0, ...(hasClk ? [...i32(0), ...get(0), 58, 0, ...uleb(clkOff), ...(K.length === 0 || clkRead ? c(comb) : []), ...call(fDetect), ...call(fSettle)] : []), 11];
  // note(when): writes a record when a watched signal changed; returns 1 when the list is full
  const note = [1, 1, I64, ...(items.length ? [...items.flatMap(([o, m], i) => [...ld64(o), ...i64(m), 131, ...gget(gW + i), 133, ...(i ? [132] : [])]), 80, 69, 4, VOID,
    ...gget(gPtr), ...get(0), 54, 0, 0, ...items.flatMap(([o, m], i) => [...gget(gPtr), ...ld64(o), ...i64(m), 131, 34, 1, 55, 0, ...uleb(8 + 8 * i), ...get(1), ...gset(gW + i)]),
    ...gget(gPtr), ...i32(rec), 106, ...gset(gPtr), 11] : []), ...gget(gPtr), ...i32(ringEnd), 74, 11];
  // run(n): n clocks or until the list is full; returns the clocks done. A record's time is 2 * clock + (0 rising, 1 falling edge)
  const rise = !clkRead && own >= 0 && !K.some(k => k.off === clkOff && k.edge !== 'posedge'); const size = b.comb.length + b.kernels.reduce((n, k) => n + k.tr.length, 0); let fused = null, why = fuse && size > MAX_JOIN ? 'fuse: too large, ' + size + ' bytes' : ''; if (fuse && !why && b.regions && hasClk) try { fused = fusedRun({ K: b.kernels, comb: b.comb, sigs, clkOff, own, rise, clkRead, four: b.four, items, rec, ringEnd, ringAt, g: { err: gErr, ptr: gPtr, w: gW }, regions: b.regions, skip, least, most, opt, planes: fast && b.four ? b.planes : null, image: b.image, gFast: gW + items.length + 3, table: ringAt + RING, tableEnd: ringAt + RING + 5 * 65536, f0: N + 7, gN: gW + items.length, gJumps: gW + items.length + 1, where: debug ? gW + items.length + 2 : 0 }); } catch (e) { why = e.message; if (!/^fuse: /.test(why)) throw e; }
  const step = simple ? [...i32(1 << own), ...call(fSettle), ...get(1), ...i32(1), 116, ...call(fNote)]
    : [...i32(1), ...call(fHalf), ...get(1), ...i32(1), 116, ...call(fNote), ...i32(0), ...call(fHalf), ...get(1), ...i32(1), 116, ...i32(1), 114, ...call(fNote), 114];
  const run = [1, 1, I32, 2, VOID, 3, VOID, ...get(1), ...get(0), 78, 13, 1, ...step, ...get(1), ...i32(1), 106, ...set(1), 13, 1, ...gget(gErr), 13, 1, 12, 0, 11, 11, ...get(1), 11];
  // init(): settle at time 0 without edges; poke(): settle after inputs changed
  const init = [0, ...c(comb), ...call(fDetect), 26, 11], poke = [0, ...c(comb), ...call(fDetect), ...call(fSettle), 11];
  const bodies = [detect, settle, half, run, init, poke, note], T = [5, 3, 3, 4, 0, 0, 4];
  const extra = fused?.probe ? rules(N + 7, gW + items.length) : null, more = extra ? [...NAMES.map(n => [extra[n][0] === 1 ? 0 : extra[n][0] === 3 ? 3 : 1, extra[n][2]]), [2, fused.probe.bytes]] : [];
  const code = vec([...bodies.map((b, i) => { if (fused && i === 3) return [...uleb(fused.bytes.length), ...fused.bytes]; const d = b[0] === 0 ? [0, ...b.slice(1)] : b; return [...uleb(d.length), ...d]; }), ...more.map(([, d]) => uleb(d.length).concat(d))]);
  const bin = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, ...sec(1, vec([...ty, ...TYPES])),
    ...sec(2, vec([[...str('e'), ...str('m'), 2, 0, 1], ...fns.map(([, t], i) => [...str('k'), ...str('' + i), 0, t === 0 ? 0 : t === I32 ? 1 : 2])])), ...sec(3, vec([...T.map(t => [t]), ...more.map(([k]) => [ty.length + k])])),
    ...sec(6, vec([...sigs.map(() => [I32, 1, ...i32(0), 11]), [I32, 1, ...i32(0), 11], [I32, 1, ...i32(ringAt), 11], ...items.map(() => [I64, 1, ...i64(-1), 11]), [I64, 1, ...i64(0), 11], [I32, 1, ...i32(0), 11], [I32, 1, ...i32(0), 11], [I32, 1, ...i32(0), 11]])),
    ...sec(7, vec([['half', fHalf], ['run', fRun], ['init', fInit], ['poke', fPoke], ['note', fNote]].map(([n, i]) => [...str(n), 0, ...uleb(i)]).concat([[...str('fast'), 3, ...uleb(gW + items.length + 3)], [...str('where'), 3, ...uleb(gW + items.length + 2)], [...str('jumps'), 3, ...uleb(gW + items.length + 1)], [...str('err'), 3, ...uleb(gErr)], [...str('ptr'), 3, ...uleb(gPtr)]]))),
    ...sec(10, code)]);
  // the ring pointer must be writable from here: exported mutable globals need the mutable flag, set above (1)
  const e = new WebAssembly.Instance(new WebAssembly.Module(bin), { e: { m: mem }, k: Object.fromEntries(fns.map(([f], i) => [i, f])) }).exports;
  const tops = new Set((b.inputs || []).map(n => S[n]?.[0])), u8 = new Uint8Array(mem.buffer), dv = new DataView(mem.buffer), nb = n => Math.ceil(S[n][1] / 8);
  const read = (n, plane = 0) => { let v = 0n; const o = S[n][0] + plane * nb(n); for (let i = nb(n) - 1; i >= 0; i--) v = v << 8n | BigInt(u8[o + i]); return v & ((1n << BigInt(S[n][1])) - 1n); };
  const write = (n, v) => { const o = S[n][0], k = nb(n); v = BigInt(v); for (let i = 0; i < k; i++) { u8[o + i] = Number(v >> BigInt(8 * i) & 255n); if (b.four) u8[o + k + i] = b.image[o + k + i] & (8 * i + 8 > S[n][1] ? 255 << S[n][1] % 8 & 255 : 0); } }; // the filler bits above the width keep what the engine put there
  const bits = n => { const v = read(n).toString(2).padStart(S[n][1], '0'); if (!b.four) return v; const m = read(n, 1).toString(2).padStart(S[n][1], '0'); return [...v].map((c, i) => m[i] === '1' ? (c === '1' ? 'x' : 'z') : c).join(''); };
  return { half: e.half, run: e.run, settleOnly() { e.init(); }, init() { e.init(); const at = new Set(Object.keys(S).filter(n => computed.includes(n.split('.').at(-1))).map(n => S[n][0])), all = computed.length && !K.some(k => at.has(k.off)); if (computed.length) for (const k of K) { if (k.off === clkOff || tops.has(k.off) || !(all || at.has(k.off))) continue; const v = u8[k.off] & 1, x = b.four && k.four ? u8[k.off + 1] & 1 : 0; if (!x && (k.edge === 'posedge' ? v : !v)) throw new Error('a computed clock that is active from the start'); } }, poke: e.poke, note: e.note, err: () => e.err.value, jumps: () => e.jumps.value, fast: () => e.fast.value, where: () => fused?.probe?.why?.[e.where.value - 1], maskList: fused?.maskList, stepCode: fused?.probe?.step, slotList: debug && fused?.W.map(w => [w.a, w.n, w.l, w.dirty]), simple, kernels: K.length, fused: fused ? { masks: fused.masks, slots: fused.slots, kept: fused.kept, ins: fused.ins, probe: fused.probe?.ins, hot: fused.probe?.hot } : null, why, mem, read, write, bits, sig: S, rec, items: items.length,
    drain(f) { const end = e.ptr.value; for (let p = ringAt; p < end; p += rec) f(dv.getUint32(p, true), p + 8, dv); const n = (end - ringAt) / rec; e.ptr.value = ringAt; return n; } };
}

// Two engines for one design: four-state while a register is still x, two-state from then on. Only for designs in which the check found no way for x to come back (xRun empty).
// b4, b2: the two compiles; the change list has the same form (value, unknown bits) in both.
export function hybrid(b4, b2, opts) {
  let e = instantiate(b4, opts), two = false; const names = Object.keys(b4.layout.sig).filter(n => !n.startsWith('$') && b2.layout.sig[n]);
  // look at the registers the check named as state, and at the inputs; at everything if a name does not fit
  const st = opts.state && [...opts.state, ...(b4.inputs || []).filter(n => b4.layout.sig[n])], look = st?.every(n => b4.layout.sig[n] && b2.layout.sig[n]) ? st : names;
  // the unknown plane of every signal, only the bits that exist (the rest of a byte is filled with ones)
  const clean = () => { const u = new Uint8Array(e.mem.buffer); return look.every(n => { const [o, w, by, , four, arr] = b4.layout.sig[n]; if (!four) return true; const [ew, stride, count] = arr || [w, by, 1]; for (let k = 0; k < count; k++) for (let i = 0; i < Math.ceil(ew / 8); i++) if (u[o + by + k * stride + i] & (8 * i + 8 > ew ? (1 << ew % 8) - 1 : 255)) return false; return true; }); };
  // Only the bits of each signal go over: in the two-state program `wire w = sw[0]` has the byte of `sw`, and the bits above its width are filled with ones here (until 2027-01-01
  // they went into sw[7:1]). The registers and inputs come last, so that what decides the future is never covered by a wire.
  const order = [...names.filter(n => !look.includes(n)), ...look], shape = s => s[5] || [s[1], s[2], 1];
  const move = (n, a, c) => { const A = b4.layout.sig[n], B = b2.layout.sig[n], [w, sa, count] = shape(A), [w2, sb, count2] = shape(B); if (A[2] !== B[2] || w !== w2 || count !== count2) return false;
    for (let k = 0; k < count; k++) for (let i = 0; i < Math.ceil(w / 8); i++) { const m = 8 * i + 8 > w ? (1 << w % 8) - 1 : 255, q = B[0] + k * sb + i; c[q] = c[q] & ~m | a[A[0] + k * sa + i] & m; } return true; };
  const go = () => { const a = new Uint8Array(e.mem.buffer), f = instantiate(b2, { ...opts, pair: true }), c = new Uint8Array(f.mem.buffer); for (const n of order) if (!move(n, a, c)) return false; f.settleOnly(); e = f; two = true; return true; };
  let hold = false; return { run(n) { if (!two && !hold && clean() && !go()) hold = true; return e.run(n); }, half: h => e.half(h), init: () => e.init(), poke: () => e.poke(), note: (t) => e.note(t), write: (n, v) => e.write(n, v), read: (n, p) => p && two ? 0n : e.read(n, p), bits: n => e.bits(n), drain: f => e.drain(f), err: () => e.err(), jumps: () => e.jumps(), sig: e.sig, get two() { return two; }, get mem() { return e.mem; }, get why() { return e.why; }, get rec() { return e.rec; }, get fused() { return e.fused; } }; }

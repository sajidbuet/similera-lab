// A small WebAssembly reader for the kernels that Celox writes: sections, and one function body as a list of instructions.
// Instruction: [opcode, ...immediates]; prefixed ones: [0xfc or 0xfd, sub, ...raw bytes]. Encodings from the WebAssembly core specification, chapter 5.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
export const uleb = n => { const o = []; n = BigInt(n); do { let b = Number(n & 127n); n >>= 7n; if (n) b |= 128; o.push(b); } while (n); return o; };
export const sleb = n => { const o = []; n = BigInt(n); for (;;) { const b = Number(n & 127n); n >>= 7n; if ((n === 0n && !(b & 64)) || (n === -1n && (b & 64))) { o.push(b); return o; } o.push(b | 128); } };
export function parse(u) {
  let p = 8; const U = () => { let r = 0, s = 0, b; do { b = u[p++]; r += (b & 127) * 2 ** s; s += 7; } while (b & 128); return r; }, SL = bits => { let r = 0n, s = 0n, b; do { b = u[p++]; r |= BigInt(b & 127) << s; s += 7n; } while (b & 128); return BigInt.asIntN(bits, b & 64 ? r | (-1n << s) : r); };
  const m = { types: [], imports: [], funcs: [], globals: 0, exports: {}, codes: [], other: [] };
  while (p < u.length) { const id = u[p++], end = U() + p; // (evaluation order: the length is read first, then p is after it)
    if (id === 1) for (let n = U(); n--;) { p++; const a = [], r = []; for (let k = U(); k--;) a.push(u[p++]); for (let k = U(); k--;) r.push(u[p++]); m.types.push([a, r]); }
    else if (id === 2) for (let n = U(); n--;) { const s = () => { const l = U(), t = new TextDecoder().decode(u.subarray(p, p + l)); p += l; return t; }, a = s(), b = s(), k = u[p++]; if (k === 0) m.imports.push([a, b, U()]); else if (k === 2) { const f = u[p++]; U(); if (f & 1) U(); } else throw new Error('import kind ' + k); }
    else if (id === 3) for (let n = U(); n--;) m.funcs.push(U());
    else if (id === 7) for (let n = U(); n--;) { const l = U(), t = new TextDecoder().decode(u.subarray(p, p + l)); p += l; const k = u[p++]; m.exports[t] = [k, U()]; }
    else if (id === 10) for (let n = U(); n--;) { const size = U(), e = p + size, locals = []; for (let k = U(); k--;) { const c = U(), t = u[p++]; for (let i = 0; i < c; i++) locals.push(t); } const code = []; while (p < e) code.push(ins()); m.codes.push({ locals, code }); }
    else if (id !== 0) m.other.push(id); p = end; }
  function ins() { const op = u[p++];
    if (op === 2 || op === 3 || op === 4) { const t = u[p]; if (t === 64 || t >= 0x7b) { p++; return [op, t]; } return [op, 'T' + SL(33)]; }
    if (op === 12 || op === 13 || op === 16 || op >= 32 && op <= 36) return [op, U()];
    if (op === 14) { const l = []; for (let n = U(); n--;) l.push(U()); return [op, l, U()]; }
    if (op >= 40 && op <= 62) { const a = U(), o = U(); return [op, a, o]; }
    if (op === 63 || op === 64) { p++; return [op]; }
    if (op === 65) return [op, Number(SL(32))]; if (op === 66) return [op, SL(64)];
    if (op === 28) { const l = []; for (let n = U(); n--;) l.push(u[p++]); return [op, l]; }
    if (op === 67) { p += 4; return [op, u.slice(p - 4, p)]; } if (op === 68) { p += 8; return [op, u.slice(p - 8, p)]; }
    if (op === 0xfc || op === 0xfd) { const s = U(), q = p; if (op === 0xfc) { if (s === 10) p += 2; else if (s === 11) p += 1; else if (s > 7) throw new Error('bulk ' + s); } else { if (s <= 11 || s === 92 || s === 93) { const a = U(), o = U(); return [op, s, a, o]; } if (s === 12 || s === 13) p += 16; else if (s >= 21 && s <= 34) p += 1; else if (s >= 84 && s <= 91) { const a = U(), o = U(); return [op, s, a, o, u[p++]]; } } return [op, s, ...u.slice(q, p)]; }
    if (op === 17 || op >= 208 && op <= 210) throw new Error('opcode ' + op); return [op]; }
  return m; }
export function emit(i) { const op = i[0];
  if (op === 2 || op === 3 || op === 4) return typeof i[1] === 'string' ? [op, ...sleb(i[1].slice(1))] : [op, i[1]];
  if (op === 12 || op === 13 || op === 16 || op >= 32 && op <= 36) return [op, ...uleb(i[1])]; if (op === 14) return [op, ...uleb(i[1].length), ...i[1].flatMap(uleb), ...uleb(i[2])];
  if (op >= 40 && op <= 62) return [op, ...uleb(i[1]), ...uleb(i[2])]; if (op === 63 || op === 64) return [op, 0]; if (op === 65 || op === 66) return [op, ...sleb(i[1])]; if (op === 28) return [op, ...uleb(i[1].length), ...i[1]];
  if (op === 67 || op === 68) return [op, ...i[1]]; if (op === 0xfc) return [op, ...uleb(i[1]), ...i.slice(2)];
  if (op === 0xfd) { const s = i[1]; if (s <= 11 || s === 92 || s === 93) return [op, ...uleb(s), ...uleb(i[2]), ...uleb(i[3])]; if (s >= 84 && s <= 91) return [op, ...uleb(s), ...uleb(i[2]), ...uleb(i[3]), i[4]]; return [op, ...uleb(s), ...i.slice(2)]; }
  return [op]; }

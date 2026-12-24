// Several files as one byte string, the format of core/src/webproto.rs (`pack`/`unpack`): "SIMFILE1", u32 count, then per file
// u32 path length, UTF-8 path, u32 data length, data (little-endian). A path that ends with "/" is a folder.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
const MAGIC = 'SIMFILE1';

// files: iterable of [path, Uint8Array | string]
export function pack(files) {
  const enc = new TextEncoder();
  const items = [...files].map(([p, d]) => [enc.encode(p), typeof d === 'string' ? enc.encode(d) : d]);
  const n = 12 + items.reduce((a, [p, d]) => a + 8 + p.length + d.length, 0);
  const b = new Uint8Array(n), v = new DataView(b.buffer);
  b.set(enc.encode(MAGIC), 0); v.setUint32(8, items.length, true);
  let o = 12;
  for (const [p, d] of items) {
    v.setUint32(o, p.length, true); o += 4; b.set(p, o); o += p.length;
    v.setUint32(o, d.length, true); o += 4; b.set(d, o); o += d.length;
  }
  return b;
}

// -> Array of [path, Uint8Array]
export function unpack(b) {
  if (!b || b.length === 0) return [];
  const dec = new TextDecoder();
  if (b.length < 12 || dec.decode(b.subarray(0, 8)) !== MAGIC) throw new Error('not a SIMILERA file pack');
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const n = v.getUint32(8, true), out = [];
  let o = 12;
  for (let i = 0; i < n; i++) {
    const pl = v.getUint32(o, true); o += 4; const p = dec.decode(b.subarray(o, o + pl)); o += pl;
    const dl = v.getUint32(o, true); o += 4; out.push([p, b.slice(o, o + dl)]); o += dl;
    if (o > b.length) throw new Error('file pack cut short');
  }
  return out;
}

// SIMILERA Web's live board simulation (report 78 section 12): the SharedArrayBuffer the page and the simulation Worker share while a live
// run goes. The page writes the input files the live testbench reads (the control line of core/src/boardsim.rs `live_line`, the Force
// line), and sets the stop flag; the Worker's tool host answers vvp's reads of those files from it while vvp runs, and checks the flag at
// every WASI call. The files keep the desktop format, so the generated testbench is the same as on the desktop.
//
// Layout: Int32 header of HDR bytes: [0] stop flag, [1] number of slots, then per slot i: [2 + 2i] version (odd while the page writes),
// [3 + 2i] length in bytes; the bytes of slot i at HDR + i * SLOT. A reader copies a slot and keeps the copy only when the version was even
// and the same before and after (a sequence lock; the control line also repeats its sequence number at its end).
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

export const HDR = 64;
export const SLOT = 4096;
export const MAX_SLOTS = (HDR / 4 - 2) / 2;

// Why live runs cannot work in this page ('' when they can): they need SharedArrayBuffer, which a browser gives only to a cross-origin
// isolated page (COOP/COEP headers).
export function liveSupport(g = globalThis) {
  if (typeof g.SharedArrayBuffer !== 'function') return 'this browser gives the page no SharedArrayBuffer (the page is not cross-origin isolated: the server must send the COOP and COEP headers)';
  if (g.crossOriginIsolated === false) return 'the page is not cross-origin isolated (the server must send the headers Cross-Origin-Opener-Policy: same-origin and Cross-Origin-Embedder-Policy: require-corp)';
  return '';
}

export function liveBuffer(slots) {
  if (slots > MAX_SLOTS) throw new Error(`at most ${MAX_SLOTS} live input files`);
  const sab = new SharedArrayBuffer(HDR + slots * SLOT);
  new Int32Array(sab, 0, HDR / 4)[1] = slots;
  return sab;
}

// the page's side
export class LiveWriter {
  constructor(sab) { this.sab = sab; this.h = new Int32Array(sab, 0, HDR / 4); this.last = []; }
  stop() { Atomics.store(this.h, 0, 1); }
  stopped() { return Atomics.load(this.h, 0) !== 0; }
  // writes `bytes` into slot `i` when they differ from what was written there last; returns true when written
  set(i, bytes) {
    const old = this.last[i];
    if (old && old.length === bytes.length && old.every((b, k) => b === bytes[k])) return false;
    if (bytes.length > SLOT) throw new Error(`a live input file is longer than ${SLOT} bytes`);
    const v = Atomics.load(this.h, 2 + 2 * i);
    Atomics.store(this.h, 2 + 2 * i, v + 1);
    new Uint8Array(this.sab, HDR + i * SLOT, SLOT).set(bytes);
    Atomics.store(this.h, 3 + 2 * i, bytes.length);
    Atomics.store(this.h, 2 + 2 * i, v + 2);
    this.last[i] = Uint8Array.from(bytes);
    return true;
  }
}

// the Worker's side
export class LiveReader {
  constructor(sab) { this.sab = sab; this.h = new Int32Array(sab, 0, HDR / 4); this.reads = 0; }
  stopped() { return Atomics.load(this.h, 0) !== 0; }
  // a copy of slot `i` (empty when nothing was written yet)
  read(i) {
    for (let tries = 0; ; tries++) {
      const v1 = Atomics.load(this.h, 2 + 2 * i);
      if (v1 & 1 && tries < 1000) continue;
      const n = Math.min(Atomics.load(this.h, 3 + 2 * i), SLOT);
      const out = new Uint8Array(n);
      out.set(new Uint8Array(this.sab, HDR + i * SLOT, n));
      if (Atomics.load(this.h, 2 + 2 * i) === v1 || tries >= 1000) { this.reads++; return out; }
    }
  }
}

// The host's live hooks for one run (minwasi.js `live`): `inputs` the paths of the input files in slot order, `vcd` the path whose writes
// are streamed to `onVcd(bytes)`.
// `frames`, `onFile(path, bytes)`: the folder of the VGA pictures and what gets each finished file of it.
export function liveHooks(sab, inputs, vcd, onVcd, frames, onFile) {
  const r = new LiveReader(sab);
  const slot = new Map(inputs.map((p, i) => [p, i]));
  return { reader: r, has: (p) => slot.has(p), read: (p) => r.read(slot.get(p)), stopped: () => r.stopped(), vcd, onVcd, frames: onFile ? frames : null, onFile };
}

// Least time between two VCD pieces of a live run sent to the page (ms).
export const LIVE_POST_MS = 40;

// The Worker's side of one run: `fn()` runs the request; when `live` ({ sab, inputs, vcd }) is given, the tool host
// (globalThis.simileraHost, host.js) gets the live hooks while it runs and the VCD pieces go to `post(chunk)`, at most every `postMs`
// and the rest before the function returns. Used by flow-worker.js and the Node test.
// `fast` (optional): the fast engine for this run ({ celox, compile, run, Refused, info(text) } or { error }, host.js fastRun).
// `postFile(path, bytes)` (optional): gets the VGA pictures of the folder `live.frames`.
export function runLive(live, post, fn, postMs = LIVE_POST_MS, fast = null, postFile = null) {
  const host = globalThis.simileraHost;
  if (!live || !host) return fn();
  let parts = [], n = 0, last = performance.now();
  const flush = () => {
    if (!n) return;
    const chunk = new Uint8Array(n); let o = 0;
    for (const p of parts) { chunk.set(p, o); o += p.length; }
    parts = []; n = 0; last = performance.now();
    post(chunk);
  };
  host.live = liveHooks(live.sab, live.inputs || [], live.vcd, (b) => {
    parts.push(b); n += b.length;
    if (performance.now() - last >= postMs) flush();
  }, live.frames, postFile);
  host.live.fast = fast;
  try { return fn(); } finally { flush(); host.live = null; }
}

// SIMILERA Web's fast live engine (reports 80 to 82): runs a live board simulation in place of Icarus' vvp. It writes the same VCD and reads
// the same control line as the generated testbench (core/src/boardsim.rs `testbench`), so the page and the board pane need no other path.
//
// The one part's model it has itself is the VGA monitor (vga.js), which writes the same frame files.
//
// It is strict: a testbench line it does not know (another part's model, a forced signal), a design the check of accept.js refuses, or a design in
// which an `x` could appear later gives a Refused error with the reason, and host.js lets vvp do the run. Desktop runs never come here.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import { build, instantiate, hybrid } from './engine.js';
import { accept } from './accept.js';
import { prepare, portTrouble } from './prep.js';
import { Monitor, readMonitor } from './vga.js';

export class Refused extends Error {}
const refuse = (why) => { throw new Refused(why); };

// Reads the generated live testbench: { top, params, clk, halfNs, pollNs, ctl, fields: [[port, bit]], init: { port: value }, vcd, dump: [port],
// width: { port: n } }. Every line must be known.
export function readTestbench(text) {
  const mon = readMonitor(text); if (mon) text = mon.rest;
  const p = { mon, params: '', fields: [], init: {}, dump: [], width: {}, wires: new Set() };
  const TB = 'similera_board_tb';
  // the loop's fixed lines (live_block)
  const fixed = [/^`timescale 1ns\/1ps$/, new RegExp(`^module ${TB};$`), /^reg similera_live_t = 1'b0;$/, /^integer similera_fd, similera_n, similera_seq, similera_seq2, similera_last = -1;$/,
    /^integer similera_v\d+;$/, /^initial forever begin$/, /^similera_live_t = ~similera_live_t;$/, /^if \(similera_fd != 0\) begin$/, /^similera_n = \$fscanf\(similera_fd, "[%d ]+", [\w, ]+\);$/,
    /^\$fclose\(similera_fd\);$/, /^if \(similera_n == \d+ && similera_seq == similera_seq2 && similera_seq != similera_last\) begin$/, /^similera_last = similera_seq;$/, /^end$/, /^\$dumpflush;$/,
    /^initial begin$/, /^endmodule$/];
  for (const raw of text.split(/\r?\n/)) {
    const l = raw.replace(/\s*\/\/.*$/, '').trim();
    if (!l) continue;
    let m;
    if ((m = /^reg\s+(?:\[(\d+):0\]\s+)?(\w+) = (\d+)'b([01]+);$/.exec(l)) && m[2] !== 'similera_live_t') { p.width[m[2]] = m[1] ? +m[1] + 1 : 1; p.init[m[2]] = BigInt('0b' + m[4]); continue; }
    if ((m = /^wire\s+(?:\[(\d+):0\]\s+)?(\w+);$/.exec(l))) { p.width[m[2]] = m[1] ? +m[1] + 1 : 1; p.wires.add(m[2]); continue; }
    if ((m = /^(\w+)(?: #\((.*)\))? dut \((.*)\);$/.exec(l)) && !p.top) { p.top = m[1]; p.params = m[2] || ''; continue; }
    if ((m = /^always #([\d.]+) (\w+) = ~(\w+);$/.exec(l)) && m[2] === m[3] && !p.clk) { p.halfNs = +m[1]; p.clk = m[2]; continue; }
    if ((m = /^#(\d+);$/.exec(l)) && !p.pollNs) { p.pollNs = +m[1]; continue; }
    if ((m = /^similera_fd = \$fopen\("([^"]+)", "r"\);$/.exec(l)) && !p.ctl) { p.ctl = m[1]; continue; }
    if ((m = /^(\w+)(?:\[(\d+)\])? = similera_v(\d+);$/.exec(l)) && +m[3] === p.fields.length) { p.fields.push([m[1], m[2] ? +m[2] : 0]); continue; }
    if ((m = /^\$dumpfile\("([^"]+)"\);$/.exec(l))) { p.vcd = m[1]; continue; }
    if ((m = /^\$dumpvars\(0, (.*)\);$/.exec(l))) { p.dump = m[1].split(', ').map((x) => x.startsWith(TB + '.') ? x.slice(TB.length + 1) : refuse(`the testbench records ${x}`)).filter((x) => x !== 'similera_live_t'); continue; }
    if (/\bsimilera_ffd\b/.test(l)) refuse('a signal is held with Force, which Icarus does');
    if (!fixed.some((r) => r.test(l))) refuse('the board parts of this design are simulated by Icarus only');
  }
  if (!p.top || !p.clk || !p.pollNs || !p.ctl || !p.vcd) refuse(!p.clk ? 'the design has no board clock' : 'the testbench is not a live one');
  for (const [n] of p.fields) if (p.init[n] === undefined) refuse(`the input ${n} is not a plain input`);
  return p;
}

// the ports of the design's instance, from Icarus' own output: [dir, width, name]
function portsOf(vvp) {
  const i = vvp.search(/\.scope module, "dut"/), o = [];
  if (i < 0) refuse('the design is not found in the compiled file');
  for (const l of vvp.slice(i).split(/\r?\n/).slice(1)) { const m = /\.port_info \d+ \/(INPUT|OUTPUT|INOUT) (\d+) "([^"]+)"/.exec(l); if (m) o.push([m[1].toLowerCase(), +m[2], m[3]]); else if (o.length || /\.scope/.test(l)) break; }
  return o;
}

// `always @*` waits for a first change in Verilog, so its result is x until then; the board has no such wait
const comb = (t) => t.replace(/\balways\s*@\s*(\*|\(\s*\*\s*\))/g, 'always_comb');

// Compiles the design of a live run. files: [[path, text]] the design sources (without the testbench); vvp: Icarus' compiled file; tb: the
// testbench; log: Icarus' messages; read(name): the text of an include or memory file. Throws Refused with the reason.
export function compile(celox, { tb, vvp, files, log, defines = [], read }) {
  const p = readTestbench(tb), A = accept(vvp, 'dut', p.clk), pt = portTrouble(files, log || '');
  if (pt) A.reasons.push(pt);
  if (!A.ok || pt) refuse(A.reasons[0] || 'the design is not in the checked set');
  if (A.xRun.length) refuse(`an unknown value (x) can appear while the design runs: ${A.xRun[0]}`);
  const ports = portsOf(vvp), rg = (n) => (n > 1 ? `[${n - 1}:0] ` : '');
  if (ports.some((q) => q[0] === 'inout')) refuse('an inout port');
  const head = defines.map((d) => { const [k, ...v] = d.split('='); return `\`define ${k} ${v.length ? v.join('=') : '1'}\n`; }).join('');
  let b, b2;
  try {
    const src = prepare(files, read, A).files; let top = p.top; const extra = [];
    if (p.params) { top = 'similera_fast_top'; extra.push(['src/similera_fast_top.sv', `module ${top}(${ports.map((q) => `${q[0]} wire ${rg(q[1])}${q[2]}`).join(', ')}); ${p.top} #(${p.params}) dut(${ports.map((q) => `.${q[2]}(${q[2]})`).join(', ')}); endmodule\n`]); }
    const set = (f) => [...src.map(([n, t]) => ['src/' + n.replace(/^\/+/, ''), head + f(t)]), ...extra];
    let use = set(comb);
    try { b = build(celox, top, use, 1); } catch (e) { if (src.every(([, t]) => comb(t) === t)) throw e; use = set((t) => t); b = build(celox, top, use, 1); }
    b2 = build(celox, top, use, 0);
  } catch (e) { refuse(String(e.message || e).split('\n')[0].slice(0, 160)); }
  const S = b.layout.sig;
  b.inputs = b2.inputs = ports.filter((q) => q[0] === 'input' && q[2] !== p.clk).map((q) => q[2]);
  const out = p.dump.filter((n) => p.wires.has(n));
  for (const n of out) if (!S[n]) refuse(`the output ${n} is not driven`);
  // the VGA lines are watched after the recorded outputs
  const vga = p.mon ? vgaLines(p.mon, p.width) : null, watch = vga ? [...out, ...vga.ports] : out;
  for (const n of vga ? vga.ports : []) if (!S[n]) refuse(`the output ${n} is not driven`);
  let e;
  try { e = hybrid(b, b2, { clk: p.clk, clkRead: A.clkRead !== false, computed: A.computed, state: A.state, watch }); } catch (er) { refuse(String(er.message || er).split('\n')[0].slice(0, 160)); }
  return { p, e, out, vga };
}

// Where the monitor's lines are: { ports: [name], bits: per port [[bit of the port, bit of the word]] }; the word is {hs, vs, R, G, B}.
function vgaLines(mon, width) {
  const ports = [], bits = [];
  [mon.hs, mon.vs, ...mon.rgb].forEach((x, i) => {
    if (!x) return;
    const m = /^(\w+)(?:\[(\d+)\])?$/.exec(x); if (!m || (width[m[1]] || 1) > 32) refuse('the VGA lines are not plain port bits');
    let k = ports.indexOf(m[1]); if (k < 0) { k = ports.push(m[1]) - 1; bits.push([]); }
    bits[k].push([m[2] ? +m[2] : 0, 13 - i]);
  });
  return { ports, bits };
}
// One change of the watched lines for the monitor: f(t, dv, q), q at the first VGA line of the record.
function vgaFeed({ ports, bits }, mon) {
  const n = ports.length, v = new Uint32Array(n), u = new Uint32Array(n), word = new Uint32Array(n), unk = new Uint32Array(n).fill(0); let first = true;
  return (t, dv, q) => {
    let ch = first; first = false;
    for (let i = 0; i < n; i++, q += 16) {
      const a = dv.getUint32(q, true), b = dv.getUint32(q + 8, true);
      if (a === v[i] && b === u[i] && !ch) continue;
      ch = true; v[i] = a; u[i] = b; let w = 0, x = 0;
      for (const [k, to] of bits[i]) { if (a >>> k & 1) w |= 1 << to; if (b >>> k & 1) x |= 1 << to; }
      word[i] = w; unk[i] = x;
    }
    if (!ch) return;
    let w = 0, x = 0; for (let i = 0; i < n; i++) { w |= word[i]; x |= unk[i]; }
    mon.change(t, w & 0xfff, x & 0xfff, x >> 13 & 1 ? -1 : w >> 13 & 1, x >> 12 & 1 ? -1 : w >> 12 & 1);
  };
}

const ids = (k) => String.fromCharCode(33 + k % 90) + (k >= 90 ? String.fromCharCode(33 + (k / 90 | 0)) : '');
const xz = (v, m, w) => { let s = ''; for (let i = w - 1; i >= 0; i--) { const a = v >> BigInt(i) & 1n; s += m >> BigInt(i) & 1n ? (a ? 'x' : 'z') : a; } return s; };

// Runs the compiled design until Stop. live: the hooks of live.js; opts: speed (1: the board's speed), cap (bytes of the VCD), info(text).
// Returns { stopped: 'stop' | 'cap' | 'timeout', vcd } or { error }.
export const MAX_BYTES_S = 1.5e6;   // at most this much VCD a second: a design that changes its outputs all the time runs slower instead
// The VGA pictures sent to the page: at most one every FRAME_MS, and at most FRAME_BYTES_S; the simulation goes on at its speed in between.
export const FRAME_MS = 40, FRAME_BYTES_S = 10e6;
export function run({ p, e, out, vga }, live, { speed = 1, cap = Infinity, deadline, info, file, allFrames = false } = {}) {
  const enc = new TextEncoder(), parts = []; let bytes = 0, buf = '';
  const send = () => { if (!buf) return; const b = enc.encode(buf); buf = ''; parts.push(b); bytes += b.length; live.onVcd(b); };
  // The inputs are read between two clocks: every whole number of clocks nearest to the polling period (27 MHz: 5400 clocks, 200.005 us; 100 MHz:
  // 20000 clocks, exactly 200 us). The testbench gives the half period in whole ps; the product is rounded because 18.519 has no exact double.
  const periodNs = 2 * p.halfNs, pollClk = Math.max(1, Math.round(p.pollNs / periodNs)), half = Math.round(p.halfNs * 1000);
  if (!(half > 0) || Math.abs(half - p.halfNs * 1000) > 1e-6) refuse('the half period of the board clock is not a whole number of ps');
  const halfPs = BigInt(half), S = e.sig, val = { ...p.init };
  const put = (n) => { if (S[n]) e.write(n, val[n]); };
  for (const n of Object.keys(val)) if (n !== p.clk) put(n);
  if (S[p.clk]) e.write(p.clk, 0);
  try { e.init(); } catch (er) { refuse(String(er.message || er)); }
  // the header, as vvp writes it
  const id = {}, all = [...p.dump, 'similera_live_t'];
  buf = '$version\n\tSIMILERA fast engine\n$end\n$timescale\n\t1ps\n$end\n$scope module similera_board_tb $end\n' + all.map((n, k) => { const w = p.width[n] || 1; id[n] = ids(k); return `$var ${n === 'similera_live_t' || p.init[n] !== undefined ? 'reg' : 'wire'} ${w} ${id[n]} ${n}${w > 1 ? ` [${w - 1}:0]` : ''} $end\n`; }).join('') + '$upscope $end\n$enddefinitions $end\n';
  const line = (n, s) => ((p.width[n] || 1) > 1 ? `b${s.replace(/^0+(?=0[xz]|[01])/, '')} ${id[n]}\n` : `${s}${id[n]}\n`);
  let now = -1n; const at = (t) => { if (t !== now) { buf += `#${t}\n`; now = t; } };
  const inText = (n) => val[n].toString(2).padStart(p.width[n], '0'), last = {}, lastV = out.map(() => -1n), lastM = out.map(() => -1n);
  const outputs = (t) => out.forEach((n, i) => { const s = e.bits(n); if (s !== last[n]) { at(t); buf += line(n, s); last[n] = s; lastV[i] = -1n; } });
  at(0n); buf += '$dumpvars\n'; for (const n of p.dump) if (p.init[n] !== undefined) buf += line(n, inText(n)); outputs(0n); buf += line('similera_live_t', '0') + '$end\n';
  send();
  let nextPic = 0;
  const mon = vga ? new Monitor(p.mon, file, (size) => { const now = performance.now(); if (!allFrames && now < nextPic) return false; nextPic = now + Math.max(FRAME_MS, size * 1000 / FRAME_BYTES_S); return true; }) : null, feed = mon ? vgaFeed(vga, mon) : null, vgaAt = 16 * out.length;
  // what the inputs (or the start) just gave: recorded above; the monitor gets it here
  const noted = (t) => { e.note(0); e.drain((w, q, dv) => { if (feed) feed(t, dv, q + vgaAt); }); };
  noted(0);
  let clocks = 0, tick = 0, seq = null, slice = pollClk, t0 = performance.now(), base = 0, budget = MAX_BYTES_S / 5, tb = t0;
  const dec = new TextDecoder(), nap = new Int32Array(new SharedArrayBuffer(4)), nsPerMs = 1e6 * speed;
  for (;;) {
    if (live.stopped()) { send(); return { stopped: 'stop', vcd: parts }; }
    if (deadline !== undefined && performance.now() > deadline) { send(); return { stopped: 'timeout', vcd: parts }; }
    const s0 = performance.now(), n0 = bytes; let left = slice;
    while (left > 0) {
      const from = clocks, d = e.run(left);
      e.drain((w, q, dv) => { if (feed) feed((2 * from + w + 1) * p.halfNs, dv, q + vgaAt); if (!out.length) return; const t = halfPs * BigInt(2 * from + w + 1); for (let i = 0; i < out.length; i++) { const v = dv.getBigUint64(q + 16 * i, true), m = dv.getBigUint64(q + 16 * i + 8, true); if (v === lastV[i] && m === lastM[i]) continue; lastV[i] = v; lastM[i] = m; const s = xz(v, m, p.width[out[i]]); if (s !== last[out[i]]) { at(t); buf += line(out[i], s); last[out[i]] = s; } } });
      clocks += d; left -= d;
      if (mon) mon.advance(2 * clocks * p.halfNs);
      if (e.err()) { send(); return { error: 'the design does not come to rest', vcd: parts }; }
      if (!d) return { error: 'the fast engine stopped', vcd: parts };
      if (buf.length > 65536) { send(); if (bytes > cap || live.stopped()) break; }
    }
    // a poll of the testbench: the heartbeat, then the control line; a slice cut short by Stop or the cap ends here
    const t = halfPs * BigInt(2 * clocks);
    if (left <= 0) {
      at(t); tick ^= 1; buf += line('similera_live_t', String(tick));
      const w = dec.decode(live.read(p.ctl)).trim().split(/\s+/).map(Number);
      if (w.length === p.fields.length + 2 && w[0] === w[w.length - 1] && w[0] !== seq) {
        seq = w[0]; const old = { ...val };
        p.fields.forEach(([n, k], i) => { const one = 1n << BigInt(k); val[n] = w[i + 1] & 1 ? val[n] | one : val[n] & ~one; });
        const ch = Object.keys(val).filter((n) => val[n] !== old[n]);
        for (const n of ch) { put(n); if (id[n]) buf += line(n, inText(n)); }
        if (ch.some((n) => S[n])) e.poke();   // all changes first, then the design, as in the testbench
        // the engine compares with the last levels it noted: it must know the ones the inputs just gave, or it misses an output that the next
        // clock edge sets back
        if (ch.length) { outputs(t); noted(2 * clocks * p.halfNs); }
      }
    }
    send();
    if (bytes > cap) return { stopped: 'cap', vcd: parts };
    // the pace: never ahead of the board; slices of about 10 ms; and not more VCD than the page can take
    const s1 = performance.now(), used = Math.max(0.02, s1 - s0), simMs = (clocks - base) * periodNs / nsPerMs;
    slice = Math.max(1, Math.round(Math.min(slice * 4, slice * 8 / used, 10 * nsPerMs / periodNs) / pollClk)) * pollClk;
    budget = Math.min(MAX_BYTES_S / 5, budget + (s1 - tb) * MAX_BYTES_S / 1000 - (bytes - n0)); tb = s1;
    let wait = Math.max(simMs - (s1 - t0), -budget * 1000 / MAX_BYTES_S);
    if (simMs < s1 - t0 - 50) { t0 = s1; base = clocks; }   // behind the board: no catching up later
    while (wait > 0.5 && !live.stopped()) { const q = Math.min(wait, 20); Atomics.wait(nap, 0, 0, q); wait -= q; }
  }
}

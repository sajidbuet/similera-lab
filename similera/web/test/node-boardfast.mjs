// Node test of SIMILERA Web's fast live engine (web/js/fast) in the Worker's own code (node-boardlive-worker.mjs): each design runs live in the
// fast engine while the inputs change; then Icarus runs the same project with the same changes at the same simulated times (a normal board
// simulation). Every change of every recorded signal must be the same, x included; only an x that Icarus shows may be a known value here.
//
//   node similera/web/test/node-boardfast.mjs --flow <dist/flow> --celox <celox.wasm> [--only <name>] [--speed-test]
// Exit code 0 when everything passed.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import fs from 'node:fs';
import path from 'node:path';
import { Worker } from 'node:worker_threads';
import { pack, unpack } from '../js/pack.js';
import { liveBuffer, LiveWriter } from '../js/live.js';

const argv = process.argv.slice(2);
const opt = (k) => { const i = argv.indexOf(k); return i >= 0 ? argv.splice(i, 2)[1] : undefined; };
const flowDir = opt('--flow'), celox = opt('--celox'), only = opt('--only'), speedTest = argv.includes('--speed-test');
if (!flowDir || !celox) { console.error('usage: see the head of node-boardfast.mjs'); process.exit(2); }
const FX = new URL('../../core/tests/fixtures/', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const ALL = [
  { fx: 'web-board', ov: [['SCAN_BITS', '10']], runs: true },
  { fx: 'web-board', ov: [], runs: true },
  { fx: 'led4', ov: [], runs: true },
  { fx: 'mini-cpu', ov: [], runs: true },
  { fx: 'uart-square', ov: [], runs: null },
  { fx: 'sensor-demo', ov: [], runs: false },
  { fx: 'vga-paddle320', ov: [], runs: null },
  ...['board-demo', 'lab-station', 'logo-breaker', 'pmod-demo', 'vga-demo', 'vga-paddle', 'xadc-demo', 'web-readmem', 'uart-hi', 'twoclk', 'ps2-keys', 'sd-demo', 'qspi-demo', 'eth-demo', 'vga-mmcm'].map((fx) => ({ fx, ov: [], runs: null })),
].filter((d) => (!only || only.split(',').includes(d.fx)) && fs.existsSync(FX + d.fx));

const POLL = 200_000, SKIP = /^(build|runs)(\/|$)|\.vcd$/;
function readTree(dir, rel = '') {
  const out = [];
  for (const e of fs.readdirSync(path.join(dir, rel), { withFileTypes: true })) {
    const r = rel ? `${rel}/${e.name}` : e.name;
    if (SKIP.test(r)) continue;
    if (e.isDirectory()) out.push(...readTree(dir, r)); else out.push([r, fs.readFileSync(path.join(dir, r))]);
  }
  return out;
}
const nsPer = (text) => { const m = /\$timescale\s+(\d+)\s*(fs|ps|ns|us|ms|s)\b/.exec(text); return m ? Number(m[1]) * { fs: 1e-6, ps: 1e-3, ns: 1, us: 1e3, ms: 1e6, s: 1e9 }[m[2]] : 1; };
// per signal of the testbench: its changes [time ns, value] (several values at one time: the last one)
function parseVcd(text) {
  const ids = {}, w = {}, k = nsPer(text), hdr = text.indexOf('$enddefinitions'), ch = {}; let t = 0;
  for (const m of text.slice(0, hdr).matchAll(/\$var\s+\S+\s+(\d+)\s+(\S+)\s+(\w+)(?:\s+\[[^\]]*\])?\s+\$end/g)) if (!ids[m[2]]) { ids[m[2]] = m[3]; w[m[3]] = +m[1]; }
  for (const l of text.slice(hdr).split(/\r?\n/)) {
    let m;
    if (l[0] === '#') { t = Math.round(Number(l.slice(1)) * k * 1000) / 1000; continue; }
    if ((m = /^b([01xz]+)\s+(\S+)$/i.exec(l)) || (m = /^([01xz])(\S+)$/i.exec(l))) { const n = ids[m[2]]; if (!n) continue; const v = m[1].padStart(w[n], /[xz]/i.test(m[1][0]) ? m[1][0] : '0'), c = ch[n] ||= []; if (c.length && c.at(-1)[0] === t) c.at(-1)[1] = v; else c.push([t, v]); }
  }
  for (const n in ch) ch[n] = ch[n].filter(([, v], i) => i === 0 || v !== ch[n][i - 1][1]);
  return { ch, end: t };
}
const worker = new Worker(new URL('./node-boardlive-worker.mjs', import.meta.url), { workerData: { flowDir, icarusDir: path.join(flowDir, 'icarus'), celox } });
await new Promise((res, rej) => { worker.once('message', res); worker.once('error', rej); });
const enc = new TextEncoder(), dec = new TextDecoder();
let ok = true, s0 = 0;
const check = (c, what) => { console.log(`  ${c ? 'ok  ' : 'FAIL'} ${what}`); if (!c) ok = false; };

function go(dir, files, board, { fast, onPiece, first } = {}) {
  const live = board.live, sab = live && liveBuffer(2), w = live && new LiveWriter(sab); if (first) w.set(0, enc.encode(first));
  let info = '', bytes = 0; const seen = { end: 0, text: '' };
  return new Promise((resolve) => {
    const on = (m) => {
      if (m.type === 'info') info = m.text;
      else if (m.type === 'live') { bytes += m.chunk.length; const s = seen.text + dec.decode(m.chunk); const i = [...s.slice(-4000).matchAll(/\n#(\d+)/g)].at(-1); if (i) seen.end = +i[1] / 1000; seen.text = s.slice(-200); if (!seen.tb) seen.tb = true; onPiece?.(w, seen.end, bytes); }
      else if (m.type === 'done') { worker.off('message', on); resolve({ resp: JSON.parse(m.resp), files: unpack(m.files), ms: m.ms, calls: m.calls, info }); }
    };
    worker.on('message', on);
    worker.postMessage({ req: { dir, steps: [], board }, files: pack(files), live: live && { sab, inputs: [live.ctl, live.force_file], vcd: `${dir}/build/board.vcd` }, fast });
  });
}
for (const d of ALL) {
  console.log(`== ${d.fx}${d.ov.length ? ' ' + d.ov.map((o) => o.join('=')).join(' ') : ''}`);
  const dir = `/home/similera/projects/${d.fx}`, files = readTree(FX + d.fx).map(([r, b]) => [`${dir}/${r}`, b]), text = (r, p) => { const f = r.files.find(([q]) => q === p); return f ? dec.decode(f[1]) : ''; };
  const live = { ctl: `${dir}/build/board_live.txt`, poll_ns: POLL, forces: [], force_file: `${dir}/build/board_force.txt` }, base = { board: 'nexys_a7_100', run_ns: 0, overrides: d.ov, initial: [], changes: [], live };
  // the order of the control line and the levels at the start, from the testbench of a run stopped at once
  const probe = await go(dir, files, base, { onPiece: (w) => w.stop() }), tb = text(probe, `${dir}/build/board_tb.v`);
  const fields = [...tb.matchAll(/^\s+(\S+) = similera_v(\d+);$/gm)].map((m) => m[1]), lv = Object.fromEntries(fields.map((f) => { const [n, i] = f.split(/[[\]]/), m = new RegExp(`^\\s+reg\\s+(?:\\[\\d+:0\\] )?${n.replace('.', '\\.')} = \\d+'b([01]+);`, 'm').exec(tb); return [f, m ? +[...m[1]].reverse()[+(i || 0)] : 0]; }));
  let seq = 1; const line = () => `${seq} ${fields.map((f) => lv[f]).join(' ')} ${seq}\n`, line0 = line();
  if (d.runs === false) { const r = await go(dir, files, base, { fast: { speed: 1 }, first: line0, onPiece: (w) => w.stop() }); check(r.info.startsWith('off|') && r.calls.some((c) => c.startsWith('vvp')), `runs in Icarus, with the reason: ${r.info.replace(/^off\|/, "")}`); continue; }
  // the fast engine at 3 ms of simulated time a second; an input changes every 0.6 ms
  const plan = ['sw[0]', 'sw[3]', 'btnc', 'btnc', 'sw[15]', 'cpu_resetn', 'cpu_resetn', 'btnu', 'btnu', 'sw[0]', 'uart_txd_in', 'uart_txd_in'].filter((f) => f in lv); let k = 0; const STOP = 600_000 * (plan.length + 2);
  const r = await go(dir, files, base, { fast: { speed: 0.003 }, first: line0, onPiece: (w, end) => { if (k < plan.length && end >= 600_000 * (k + 1)) { lv[plan[k]] ^= 1; k++; seq++; w.set(0, enc.encode(line())); } if (end >= STOP) w.stop(); } });
  if (r.info.startsWith('off|')) { check(d.runs === null, `runs in Icarus, with the reason: ${r.info.replace(/^off\|/, "")}`); continue; }
  const b = r.resp.board || {}, A = parseVcd(text(r, `${dir}/build/board.vcd`));
  check(r.info.startsWith('on|') && b.stopped === 'cancelled', `ran in the fast engine (ready in ${r.info.slice(3)} ms), stopped at ${A.end} ns; ${r.resp.board.error || ''}`);
  // the same run in Icarus: the changes at the times the fast run took them
  const changes = []; for (const f of fields) { const [n, i] = f.split(/[[\]]/); let last = null; for (const [t, v] of A.ch[n] || []) { const x = [...v].reverse()[+(i || 0)]; if (last !== null && x !== last) changes.push([t, f, x === '1']); last = x; } }
  changes.sort((x, y) => x[0] - y[0]); const end = Math.floor(A.end);
  check(changes.length === plan.length && changes.every((c) => c[0] % POLL === 0), `${changes.length} of ${plan.length} input changes arrived, each at a poll`);
  const I = await go(dir, files, { ...base, live: null, run_ns: end, changes, vcd_cap: 1 << 30 }), B = parseVcd(text(I, `${dir}/build/board.vcd`));
  for (const n of Object.keys(B.ch).filter((n) => n !== 'similera_live_t')) {
    // values over time; at equal times only the last value counts
    const x = A.ch[n] || [], y = B.ch[n], ts = [...new Set([...x, ...y].map((q) => q[0]))].filter((t) => t < end).sort((p, q) => p - q); let i = -1, j = -1, bad = '', moved = 0;
    for (const t of ts) { while (i + 1 < x.length && x[i + 1][0] <= t) i++; while (j + 1 < y.length && y[j + 1][0] <= t) { j++; moved++; } const a = x[i]?.[1] ?? '', c = y[j]?.[1] ?? ''; if (a !== c && !(a.length === c.length && [...c].every((q, z) => q === a[z] || /[xz]/i.test(q)))) { bad = `at ${t} ns: fast ${a}, Icarus ${c}`; break; } }
    check(!bad && B.end > 0, `${n}: ${moved} changes the same${bad ? '; ' + bad : ''}`);
  }
  if (speedTest) {
    let t0 = 0, e0 = 0, e1 = 0, n1 = 0; const s = await go(dir, files, base, { fast: { speed: 1 }, first: line0, onPiece: (w, e, n) => { const t = performance.now(); if (!t0) { t0 = t; e0 = e; } e1 = e; n1 = n; if (t - t0 > 3000) { if (!s0) s0 = t; w.stop(); } } }); void s;
    console.log(`       at full speed: ${((e1 - e0) / 1e6 / (s0 - t0) * 100).toFixed(0)} % of the board's speed, ${(n1 / 1024 / ((s0 - t0) / 1000)).toFixed(0)} KB of VCD a second`); s0 = 0;
  }
}
// a signal held with Force: Icarus runs the design, and the reason says so
if (!only || only === 'force') {
  console.log('== a signal held with Force');
  const dir = '/home/similera/projects/force', files = readTree(FX + 'web-board').map(([r, b]) => [`${dir}/${r}`, b]);
  const r = await go(dir, files, { board: 'nexys_a7_100', run_ns: 0, overrides: [], initial: [], changes: [], live: { ctl: `${dir}/build/board_live.txt`, poll_ns: POLL, forces: ['led'], force_file: `${dir}/build/board_force.txt` } }, { fast: { speed: 1 }, onPiece: (w) => w.stop() });
  check(/^off\|a signal is held with Force/.test(r.info) && r.calls.some((c) => c.startsWith('vvp')), `runs in Icarus: ${r.info}`);
}
// the size limit of the waveform file (project key board_vcd_cap_mb) ends a fast run as it ends one of vvp
if (!only || only === 'cap') {
  console.log('== the size limit of the waveform file (1 MB)');
  const dir = '/home/similera/projects/cap', files = readTree(FX + 'web-board').map(([r, b]) => [`${dir}/${r}`, r === 'similera.proj' ? Buffer.concat([b, Buffer.from('\nboard_vcd_cap_mb=1\n')]) : b]);
  const live = { ctl: `${dir}/build/board_live.txt`, poll_ns: POLL, forces: [], force_file: `${dir}/build/board_force.txt` };
  const r = await go(dir, files, { board: 'nexys_a7_100', run_ns: 0, overrides: [['SCAN_BITS', '4']], initial: [], changes: [], live }, { fast: { speed: 1 } });
  const f = r.files.find(([q]) => q.endsWith('/board.vcd')), n = f ? f[1].length : 0;
  check(r.info.startsWith('on|') && JSON.stringify(r.resp).includes('SIM-004') && n >= 1 << 20 && n < 3 << 20, `ended with SIM-004 after ${n} bytes in ${Math.round(r.ms)} ms`);
}
worker.terminate();
console.log(`\n  => ${ok ? 'PASS' : 'FAIL'}`);
process.exit(ok ? 0 : 1);

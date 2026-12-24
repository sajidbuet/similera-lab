// Node test of SIMILERA Web's live board simulation (report 78 section 12) without a browser: the Worker module and the Worker's tool host
// run in a worker thread (node-boardlive-worker.mjs, the same code as web/js/flow-worker.js: host.js, live.js runLive); this main thread
// is the page: it shares the SharedArrayBuffer of web/js/live.js, writes the live control line (the desktop format of core/src/boardsim.rs
// live_line) into it while the run goes, reads the VCD pieces the worker streams, and sets the stop flag.
//
//   A: a live run is stopped (stop flag) after 0.5 ms of simulated time: it ends as "cancelled", in how long; its testbench gives the order
//      of the control line's fields.
//   B: a live run of web-board (SCAN_BITS=10) with switch and button changes written at given simulated times (the "schedule"); the run is
//      stopped at the end of it. Checks: each change reaches the running simulation (the input in the VCD changes within two polls of the
//      write), the LEDs follow, the streamed VCD equals the file of the answer. With --cli, the desktop `similera-cli board-sim --engine
//      icarus --run-sim` is run with --set at the times the live run applied the changes and the same run length: the LED and display
//      changes must be the same.
//
//   node similera/web/test/node-boardlive.mjs --flow <dist/flow> --icarus <dist/flow/icarus> --out <work dir>
//        [--cli <similera-cli.exe> --bundle <bundle dir>] <web-board fixture dir>
// Exit code 0 when everything passed.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { Worker } from 'node:worker_threads';
import { pack, unpack } from '../js/pack.js';
import { liveBuffer, LiveWriter, liveSupport } from '../js/live.js';

const argv = process.argv.slice(2);
const opt = (k) => { const i = argv.indexOf(k); return i >= 0 ? argv.splice(i, 2)[1] : undefined; };
const flowDir = opt('--flow'), icarusDir = opt('--icarus'), outDir = opt('--out'), cli = opt('--cli'), bundle = opt('--bundle');
const fx = argv[0];
if (!flowDir || !icarusDir || !outDir || !fx) { console.error('usage: see the head of node-boardlive.mjs'); process.exit(2); }
fs.mkdirSync(outDir, { recursive: true });

const POLL = 200_000;
const SKIP = /^(build|runs)(\/|$)|\.vcd$/;
function readTree(dir, rel = '') {
  const out = [];
  for (const e of fs.readdirSync(path.join(dir, rel), { withFileTypes: true })) {
    const r = rel ? `${rel}/${e.name}` : e.name;
    if (SKIP.test(r)) continue;
    if (e.isDirectory()) out.push(...readTree(dir, r)); else out.push([r, fs.readFileSync(path.join(dir, r))]);
  }
  return out;
}
const name = path.basename(path.resolve(fx));
const dir = `/home/similera/projects/${name}`;
const ctl = `${dir}/build/board_live.txt`, force = `${dir}/build/board_force.txt`, vcdPath = `${dir}/build/board.vcd`;
const files = () => pack(readTree(fx).map(([r, d]) => [`${dir}/${r}`, d]));
const overrides = [['SCAN_BITS', '10']];
const liveReq = () => ({ dir, steps: [], board: { board: 'nexys_a7_100', run_ns: 0, overrides, initial: [], changes: [], live: { ctl, poll_ns: POLL, forces: [], force_file: force } } });

// VCD times in ns (the board testbench's VCD counts in ps)
const nsPer = (text) => { const m = /\$timescale\s+(\d+)\s*(fs|ps|ns|us|ms|s)\b/.exec(text); return m ? Number(m[1]) * { fs: 1e-6, ps: 1e-3, ns: 1, us: 1e3, ms: 1e6, s: 1e9 }[m[2]] : 1; };
// VCD: the variables of the first scope (the testbench) by id, and the changes of the named ones (times in ns)
function parseVcd(text) {
  const ids = {}; const hdrEnd = text.indexOf('$enddefinitions'); const k = nsPer(text);
  for (const m of text.slice(0, hdrEnd).matchAll(/\$var\s+\S+\s+(\d+)\s+(\S+)\s+(\w+)(?:\s+\[[^\]]*\])?\s+\$end/g)) if (!ids[m[2]]) ids[m[2]] = m[3];
  const ch = {}; let t = 0, end = 0;
  for (const line of text.slice(hdrEnd).split(/\r?\n/)) {
    let m;
    if (line.startsWith('#')) { t = Math.round(Number(line.slice(1)) * k); end = t; continue; }
    if ((m = /^b([01xz]+)\s+(\S+)$/i.exec(line)) || (m = /^([01xz])(\S+)$/i.exec(line))) { const n = ids[m[2]]; if (n) (ch[n] ||= []).push([t, m[1]]); }
  }
  return { ch, end };
}
const lastTime = (text) => { const m = text.match(/\n#(\d+)\s*(?:\n[^#]*)?$/); return m ? Math.round(Number(m[1]) * nsPer(text)) : 0; };
const bin = (s, w) => (s.length < w ? s.padStart(w, s[0] === '1' ? '0' : s[0]) : s);
const valueAt = (list, t) => { let v; for (const [tt, x] of list || []) { if (tt <= t) v = x; else break; } return v; };

const worker = new Worker(new URL('./node-boardlive-worker.mjs', import.meta.url), { workerData: { flowDir, icarusDir } });
await new Promise((res, rej) => { worker.once('message', (m) => (m.type === 'ready' ? res() : rej(new Error('worker')))); worker.once('error', rej); });

// one live run: `onPiece(text so far, simulated end)` after each VCD piece; returns the answer and the streamed VCD
function liveRun(onPiece, init) {
  const sab = liveBuffer(2), writer = new LiveWriter(sab);
  if (init) init(writer);
  let streamed = '', pieces = 0, firstAt = 0;
  const dec = new TextDecoder();
  return new Promise((resolve) => {
    const onMsg = (m) => {
      if (m.type === 'live') {
        streamed += dec.decode(m.chunk, { stream: true }); pieces++;
        if (!firstAt) firstAt = performance.now();
        onPiece(writer, streamed, lastTime(streamed));
      } else if (m.type === 'done') {
        worker.off('message', onMsg);
        resolve({ resp: JSON.parse(m.resp), files: unpack(m.files), ms: m.ms, calls: m.calls, streamed, pieces, firstAt });
      }
    };
    worker.on('message', onMsg);
    worker.postMessage({ req: liveReq(), files: files(), live: { sab, inputs: [ctl, force], vcd: vcdPath } });
  });
}
const log = [];
const say = (s) => { console.log(s); log.push(s); };
let ok = true;
const check = (c, what) => { say(`  ${c ? 'ok  ' : 'FAIL'} ${what}`); if (!c) ok = false; };

// ---- the page's check (WEB-003 when it fails)
say('== liveSupport (web/js/live.js)');
check(liveSupport({}) !== '' && liveSupport({ SharedArrayBuffer, crossOriginIsolated: false }).includes('cross-origin isolated') && liveSupport({ SharedArrayBuffer, crossOriginIsolated: true }) === '',
  'no SharedArrayBuffer or not cross-origin isolated: a reason; isolated: none');

// ---- A: Stop
say(`== A: live run of ${name} stopped after 0.5 ms of simulated time`);
let stopAt = 0;
const a = await liveRun((w, _t, end) => { if (!stopAt && end >= 500_000) { stopAt = performance.now(); w.stop(); } });
const aStop = Math.round(performance.now() - stopAt);
const ab = a.resp.board || {};
say(`  answer after ${a.ms} ms in the worker (compile ${ab.compile_s} s, vvp ${ab.sim_s} s), ${a.pieces} VCD pieces, stopped: ${ab.stopped}, exit ${ab.exit}; calls: ${a.calls.join(', ')}`);
say(`  from the stop flag to the answer: ${aStop} ms`);
check(ab.stopped === 'cancelled', 'the run ends as stopped (Stopped::Cancelled)');
check(a.calls.some((c) => c.startsWith('vvp') && c.includes('stopped')), 'vvp was stopped by the flag');
const tb = new TextDecoder().decode((a.files.find(([p]) => p === `${dir}/build/board_tb.v`) || [, new Uint8Array(0)])[1]);
const fields = [...tb.matchAll(/^\s+(\S+) = similera_v(\d+);$/gm)].map((m) => [Number(m[2]), m[1]]).sort((x, y) => x[0] - y[0]).map((x) => x[1]);
say(`  control line fields (from the live testbench): ${fields.join(' ')}`);
check(fields.length > 0 && tb.includes('similera_live_t'), 'the testbench is the live one (heartbeat, control file)');
fs.writeFileSync(path.join(outDir, 'A-board_tb.v'), tb);

// ---- B: inputs changed mid-run
const schedule = [[300_000, 'sw[3]', 1], [700_000, 'btnc', 1], [900_000, 'btnc', 0], [1_300_000, 'sw[12]', 1], [1_700_000, 'btnu', 1], [1_900_000, 'btnu', 0]];
const STOP_NS = 2_500_000;
say(`\n== B: live run with inputs written while it runs (simulated time when written: ${schedule.map(([t, b, v]) => `${b}=${v}@${t / 1000}us`).join(', ')}; stop at ${STOP_NS / 1000} us)`);
const level = Object.fromEntries(fields.map((f) => [f, f === 'cpu_resetn' ? 1 : 0]));
let seq = 1, next = 0, stopB = 0;
const written = [];
const line = () => `${seq} ${fields.map((f) => level[f]).join(' ')} ${seq}\n`;
const enc = new TextEncoder();
const b = await liveRun((w, _t, end) => {
  while (next < schedule.length && end >= schedule[next][0]) {
    const [, bit, v] = schedule[next++];
    level[bit] = v; seq++;
    w.set(0, enc.encode(line()));
    written.push({ bit, v, at: end, wall: performance.now() });
  }
  if (!stopB && end >= STOP_NS) { stopB = performance.now(); w.stop(); }
}, (w) => w.set(0, enc.encode(line())));
const bb = b.resp.board || {};
const final = new TextDecoder().decode((b.files.find(([p]) => p === vcdPath) || [, new Uint8Array(0)])[1]);
fs.writeFileSync(path.join(outDir, 'B-live.vcd'), final);
const pv = parseVcd(final);
const wallS = (stopB - b.firstAt) / 1000;
say(`  answer after ${b.ms} ms (compile ${bb.compile_s} s, vvp ${bb.sim_s} s), ${b.pieces} VCD pieces, simulated end ${pv.end} ns, stopped: ${bb.stopped}; calls: ${b.calls.join(', ')}`);
say(`  speed: ${(STOP_NS / wallS / 1e6).toFixed(2)} ms simulated per second (first VCD piece to the stop flag: ${wallS.toFixed(2)} s for ${STOP_NS / 1e6} ms)`);
check(bb.stopped === 'cancelled', 'Stop ends the run');
check(final === b.streamed, `the streamed VCD (${b.streamed.length} bytes) equals the VCD of the answer`);
// each written change: the input changes in the VCD at the next poll or the one after
const port = (bit) => bit.replace(/\[\d+\]$/, '');
const bitOf = (bit, val) => { const m = /\[(\d+)\]$/.exec(bit); if (!m) return val; const s = bin(val, 16); return s[15 - Number(m[1])]; };
const applied = [];
for (const w of written) {
  const list = (pv.ch[port(w.bit)] || []).filter(([t, v]) => t > w.at && bitOf(w.bit, v) === String(w.v));
  const t = list.length ? list[0][0] : null;
  applied.push({ ...w, t });
  check(t !== null && t % POLL === 0 && t - w.at <= 2 * POLL, `${w.bit}=${w.v} written at ${w.at} ns reached the simulation at ${t} ns (${t === null ? '-' : t - w.at} ns later, a poll)`);
}
const ledEnd = valueAt(pv.ch.led, pv.end);
say(`  led at the end: ${ledEnd}`);
// switches 3 and 12 on, count = 1 + 16 = 0x11: led = 0x1008 ^ 0x0011 = 0x1019
check(ledEnd && parseInt(ledEnd, 2) === 0x1019, 'the LEDs follow the inputs (sw3, sw12 on; BTNC and BTNU pressed once: 0x1019)');

if (cli) {
  const ddir = path.join(outDir, 'desktop', name);
  fs.rmSync(ddir, { recursive: true, force: true });
  for (const [r, d] of readTree(fx)) { fs.mkdirSync(path.dirname(path.join(ddir, r)), { recursive: true }); fs.writeFileSync(path.join(ddir, r), d); }
  const res = (bit) => bit.replace(/\[(\d+)\]$/, '$1');
  const sets = applied.filter((x) => x.t !== null).flatMap((x) => ['--set', `${res(x.bit)}=${x.v}@${x.t}ns`]);
  const args = ['board-sim', ddir, '--run', `${pv.end}ns`, '--param', 'SCAN_BITS=10', ...sets, '--engine', 'icarus', '--run-sim', ...(bundle ? ['--bundle', bundle] : [])];
  const t1 = performance.now();
  const r = spawnSync(cli, args, { encoding: 'utf8' });
  fs.writeFileSync(path.join(outDir, 'B-desktop.txt'), `${cli} ${args.join(' ')}\nexit ${r.status}\n--- stdout\n${r.stdout}\n--- stderr\n${r.stderr}`);
  say(`\n== desktop: similera-cli ${args.slice(0, 1).concat(args.slice(2)).join(' ')}\n  exit ${r.status} in ${Math.round(performance.now() - t1)} ms`);
  const dv = fs.existsSync(path.join(ddir, 'build', 'board.vcd')) ? parseVcd(fs.readFileSync(path.join(ddir, 'build', 'board.vcd'), 'utf8')) : { ch: {}, end: 0 };
  const upto = Math.min(dv.end, pv.end);
  for (const sig of ['sw', 'btnc', 'btnu', 'led', 'seg', 'an', 'dp']) {
    const norm = (l) => JSON.stringify((l || []).filter(([t]) => t <= upto).map(([t, v]) => [t, v.replace(/^0+(?=.)/, '')]));
    const same = norm(pv.ch[sig]) === norm(dv.ch[sig]);
    check(same, `${sig}: the changes up to ${upto} ns are the same in the live run and the desktop run (${(pv.ch[sig] || []).filter(([t]) => t <= upto).length} changes)`);
    if (!same) {
      const x = JSON.parse(norm(pv.ch[sig])), y = JSON.parse(norm(dv.ch[sig])); const i = x.findIndex((e, k) => JSON.stringify(e) !== JSON.stringify(y[k]));
      say(`    first difference at change ${i}: live ${JSON.stringify(x[i])} desktop ${JSON.stringify(y[i])}`);
    }
  }
  check(r.status === 0, 'the desktop run finished');
}
worker.terminate();
say(`\n  => ${ok ? 'PASS' : 'FAIL'}`);
fs.writeFileSync(path.join(outDir, 'summary.txt'), log.join('\n') + '\n');
process.exit(ok ? 0 : 1);

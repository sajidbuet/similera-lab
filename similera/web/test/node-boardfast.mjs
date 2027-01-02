// Node test of SIMILERA Web's fast live engine (web/js/fast) in the Worker's own code (node-boardlive-worker.mjs): each design runs live in the
// fast engine while the inputs change; then Icarus runs the same project with the same changes at the same simulated times (a normal board
// simulation). Every change of every recorded signal must be the same, x included; only an x that Icarus shows may be a known value here.
//
//   node similera/web/test/node-boardfast.mjs --flow <dist/flow> --celox <celox.wasm> [--only <name>] [--speed-test]
// The desktop's program instead of the browser's engine (phase 9h; Icarus' part of the comparison stays the browser's):
//   ... --exe <similera-celox.exe> --iverilog <iverilog.exe> --work <folder for the projects>
// Projects of your own for the Nexys A7 instead of the fixtures (they are only read): --dirs <folder>[;<folder>...]
// Exit code 0 when everything passed.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import fs from 'node:fs';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { Worker } from 'node:worker_threads';
import { pack, unpack } from '../js/pack.js';
import { liveBuffer, LiveWriter } from '../js/live.js';

const argv = process.argv.slice(2);
const opt = (k) => { const i = argv.indexOf(k); return i >= 0 ? argv.splice(i, 2)[1] : undefined; };
const flowDir = opt('--flow'), celox = opt('--celox'), only = opt('--only'), speedTest = argv.includes('--speed-test'), exe = opt('--exe'), iverilog = opt('--iverilog'), work = opt('--work'), dirs = opt('--dirs');
if (!flowDir || !celox) { console.error('usage: see the head of node-boardfast.mjs'); process.exit(2); }
const FX = new URL('../../core/tests/fixtures/', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
// the Tang Nano 9K's examples as New Project writes them (27 MHz: the polling period is no whole number of clocks)
const EX = FX.replace(/tests\/fixtures\/$/, 'examples/'), tang = (top, list, part = 'GW1NR-LV9QN88PC6/I5', board = 'tang_nano_9k') => () => [['similera.proj', Buffer.from(`format=1\nname=${top}\npart=${part}\nboard=${board}\ntop=${top}\nsources=${list.map((q) => q[0]).filter((n) => !n.endsWith('.cst')).join(',')}\nconstraints=${list.map((q) => q[0]).filter((n) => n.endsWith('.cst')).join(',')}\n`)],
  ...list.map(([n, f]) => [n, Buffer.from(f.includes('NAME') ? fs.readFileSync(EX + f, 'utf8').replaceAll('NAME', top) : fs.readFileSync(EX + f))])];
const MINI = [...['alu.sv', 'board_top.sv', 'ce_gen.sv', 'cpu.sv', 'ctrl.sv', 'debounce.sv', 'defs.svh', 'ram.sv', 'rom.sv', 'sync.sv'].map((n) => [`mini_${n}`, `../tests/fixtures/mini-cpu/mini_${n}`]), ['mini_tang_top.sv', 'tang_nano_9k/mini-cpu/mini_tang_top.sv'], ['mini_tang.cst', 'tang_nano_9k/mini-cpu/mini_tang.cst']];
const COUNT3 = tang('count3', [['count3.v', 'tang_nano_4k/count3/NAME.v'], ['count3.cst', 'tang_nano_4k/count3/NAME.cst'], ['breadboard.json', 'tang_nano_4k/count3/breadboard.json']], 'GW1NSR-LV4CQN48PC6/I5', 'tang_nano_4k');
const bounce = (d) => { for (const p of d.parts) if (p.kind === 'button') p.bounce = true; return d; };
const ALL = dirs ? dirs.split(';').map((q) => ({ fx: path.basename(q), ov: [], runs: null, files: () => readTree(q) })) : [
  { fx: 'tang-led6', ov: [['W', '14']], runs: true, mhz: 27, files: tang('led6', [['led6.v', 'tang_nano_9k/led6/NAME.v'], ['led6.cst', 'tang_nano_9k/led6/NAME.cst']]) },
  { fx: 'tang-mini-cpu', ov: [['SLOW_BITS', '4'], ['DEBOUNCE_CYCLES', '10']], runs: true, mhz: 27, files: tang('mini_tang_top', MINI) },
  { fx: 'tang20-mini-cpu', ov: [['SLOW_BITS', '4'], ['DEBOUNCE_CYCLES', '10']], runs: true, mhz: 27, board: 'tang_nano_20k', files: tang('mini_tang_top', MINI.map(([n, f]) => [n, f.replace('tang_nano_9k', 'tang_nano_20k')]), 'GW2AR-LV18QN88C8/I7', 'tang_nano_20k') },
  { fx: 'tang4-blink', ov: [['W', '12']], runs: true, mhz: 27, board: 'tang_nano_4k', files: tang('blink', [['blink.v', 'tang_nano_4k/blink/NAME.v'], ['blink.cst', 'tang_nano_4k/blink/NAME.cst']], 'GW1NSR-LV4CQN48PC6/I5', 'tang_nano_4k') },
  { fx: 'tang1-rgb3', ov: [['W', '14']], runs: true, mhz: 27, board: 'tang_nano_1k', files: tang('rgb3', [['rgb3.v', 'tang_nano_1k/rgb3/NAME.v'], ['rgb3.cst', 'tang_nano_1k/rgb3/NAME.cst']], 'GW1NZ-LV1QN48C6/I5', 'tang_nano_1k') },
  // a design beside a breadboard (breadboard.json): the drawing's wiring as generated Verilog, once with a button that bounces
  { fx: 'tang4-breadboard', ov: [['SLOW_BITS', '12']], runs: true, mhz: 27, board: 'tang_nano_4k', files: COUNT3 },
  { fx: 'tang4-bounce', ov: [['SLOW_BITS', '12']], runs: true, mhz: 27, board: 'tang_nano_4k', files: () => COUNT3().map(([n, b]) => [n, n === 'breadboard.json' ? Buffer.from(JSON.stringify(bounce(JSON.parse(b)))) : b]) },
  // an output that an input changes at once and the next clock edge sets back (fault found on 2026-12-31: the second change was lost)
  { fx: 'set-back', ov: [], runs: true, board: 'nexys_a7_100', files: () => [['similera.proj', Buffer.from('format=1\nname=set-back\ntop=set_back\npart=xc7a100tcsg324-1\nconstraints=set_back.xdc\n')],
    ['set_back.v', Buffer.from("module set_back(input wire clk, input wire [3:0] sw, output wire [3:0] led);\n  reg [15:0] n = 0;\n  always @(posedge clk) n <= n + 1'b1;\n  assign led = {4{n[15:5] == 0}} & sw | {4{n[3:0] == 0}} & sw;\nendmodule\n")],
    ['set_back.xdc', Buffer.from([['clk', 'E3'], ['{sw[0]}', 'J15'], ['{sw[1]}', 'L16'], ['{sw[2]}', 'M13'], ['{sw[3]}', 'R15'], ['{led[0]}', 'H17'], ['{led[1]}', 'K15'], ['{led[2]}', 'J13'], ['{led[3]}', 'N14']].map(([p, q]) => `set_property -dict {PACKAGE_PIN ${q} IOSTANDARD LVCMOS33} [get_ports ${p}]\n`).join('') + 'create_clock -period 10.000 [get_ports clk]\n')]] },
  // an output and a wire that are the lowest bits of a register and of the switches (fault found on 2027-01-01: the change from four to two states set the bits above them)
  { fx: 'low-slices', ov: [], runs: true, board: 'nexys_a7_100', files: () => [['similera.proj', Buffer.from('format=1\nname=low-slices\ntop=low_slices\npart=xc7a100tcsg324-1\nconstraints=low_slices.xdc\n')],
    ['low_slices.v', Buffer.from("module low_slices(input wire clk, input wire [3:0] sw, output wire [3:0] led);\n  reg [1:0] y = 1, t; reg [7:0] n = 0;\n  wire w = sw[0];\n  always @* case (y) 0: if (sw[1]) t = 1; else t = y; 1: t = 0; default: t = 0; endcase\n  always @(posedge clk) begin y <= t; n <= n + 1'b1; end\n  wire [2:0] low = n[2:0];\n  assign led = {y, n[7], low[2]};\nendmodule\n")],
    ['low_slices.xdc', Buffer.from([['clk', 'E3'], ['{sw[0]}', 'J15'], ['{sw[1]}', 'L16'], ['{sw[2]}', 'M13'], ['{sw[3]}', 'R15'], ['{led[0]}', 'H17'], ['{led[1]}', 'K15'], ['{led[2]}', 'J13'], ['{led[3]}', 'N14']].map(([p, q]) => `set_property -dict {PACKAGE_PIN ${q} IOSTANDARD LVCMOS33} [get_ports ${p}]\n`).join('') + 'create_clock -period 10.000 [get_ports clk]\n')]] },
  { fx: 'web-board', ov: [['SCAN_BITS', '10']], runs: true },
  { fx: 'web-board', ov: [], runs: true },
  { fx: 'web-rgb', ov: [], runs: true },
  { fx: 'web-rgb', ov: [['PRE', '0']], runs: true },
  { fx: 'led4', ov: [], runs: true },
  { fx: 'mini-cpu', ov: [], runs: true },
  { fx: 'uart-square', ov: [], runs: null },
  { fx: 'sensor-demo', ov: [], runs: false },
  // VGA: the pictures of both runs are compared byte by byte (stop: ns, long enough for a few of them; speed: of the board's)
  { fx: 'vga-paddle320', ov: [], runs: true, stop: 5.2e6 },
  { fx: 'vga-demo', ov: [], runs: true, stop: 52e6, speed: 0.02 },
  { fx: 'vga-paddle', ov: [], runs: null, stop: 52e6, speed: 0.02 },
  ...['board-demo', 'lab-station', 'logo-breaker', 'pmod-demo', 'xadc-demo', 'web-readmem', 'uart-hi', 'twoclk', 'ps2-keys', 'sd-demo', 'qspi-demo', 'eth-demo', 'vga-mmcm'].map((fx) => ({ fx, ov: [], runs: null })),
].filter((d) => (!only || only.split(',').includes(d.fx)) && (d.files || fs.existsSync(FX + d.fx)));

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
  let info = '', bytes = 0; const seen = { end: 0, text: '' }, frames = {};
  return new Promise((resolve) => {
    const on = (m) => {
      if (m.type === 'info') info = m.text;
      else if (m.type === 'file') frames[m.path.split('/').at(-1)] = m.bytes;
      else if (m.type === 'live') { bytes += m.chunk.length; const s = seen.text + dec.decode(m.chunk); const i = [...s.slice(-4000).matchAll(/\n#(\d+)/g)].at(-1); if (i) seen.end = +i[1] / 1000; seen.text = s.slice(-200); if (!seen.tb) seen.tb = true; onPiece?.(w, seen.end, bytes); }
      else if (m.type === 'done') { worker.off('message', on); resolve({ resp: JSON.parse(m.resp), files: unpack(m.files), ms: m.ms, calls: m.calls, info, frames }); }
    };
    worker.on('message', on);
    worker.postMessage({ req: { dir, steps: [], board }, files: pack(files), live: live && { sab, inputs: [live.ctl, live.force_file], vcd: `${dir}/build/board.vcd`, frames: `${dir}/build/board_vga` }, fast });
  });
}
// The desktop's program: the project of `probe` (the browser's testbench and sources) in a folder of its own, compiled by the desktop's Icarus.
async function goNative(dir, files, probe, { speed = 1, allFrames, first, onPiece, ctl }) {
  const root = path.join(path.resolve(work), path.basename(dir)).replaceAll('\\', '/'), at = (p) => p.replace(dir, root), frames = {}, t0 = performance.now();
  fs.rmSync(root, { recursive: true, force: true });
  for (const [p, b] of [...files, ...probe.files]) { if (/\/build\/board_vga\//.test(p) || !p.startsWith(dir + '/') || p.endsWith('/')) continue; fs.mkdirSync(path.dirname(at(p)), { recursive: true }); fs.writeFileSync(at(p), p.endsWith('board_tb.v') ? dec.decode(b).replaceAll(dir, root) : b); }
  fs.mkdirSync(`${root}/build/board_vga`, { recursive: true });
  const old = dec.decode(probe.files.find(([p]) => p.endsWith('/build/board.vvp'))[1]), srcs = [...old.slice(old.lastIndexOf(':file_names')).matchAll(/"([^"]+\.s?v)"/g)].map((m) => m[1]).filter((p) => !p.endsWith('/board_tb.v'));
  const f = { tb: `${root}/build/board_tb.v`, vvp: `${root}/build/board.vvp`, dir: root, files: srcs.map(at), defines: ['SIMILERA_BOARD_SIM'], state: `${root}/build/board_celox.txt` }, vcd = `${root}/build/board.vcd`;
  const c = spawnSync(iverilog, ['-g2012', '-DSIMILERA_BOARD_SIM', '-s', 'similera_board_tb', '-o', f.vvp, '-I', root, f.tb, ...f.files], { encoding: 'utf8' }); f.log = c.stdout + c.stderr;
  if (c.status !== 0) throw new Error(f.log);
  fs.writeFileSync(`${root}/build/board_celox.json`, JSON.stringify(f)); const put = (b) => fs.writeFileSync(at(ctl), b); if (first) put(first);
  fs.rmSync(vcd, { force: true });
  const p = spawn(exe, [`${root}/build/board_celox.json`, '--speed', String(speed), ...(allFrames ? ['--all-pictures'] : [])], { stdio: ['ignore', 'pipe', 'inherit'] }); let said = '', over = null, stop = false; p.stdout.on('data', (b) => { said += b; }); p.on('exit', (rc) => { over = rc ?? -1; });
  const w = { stop() { stop = true; }, set(_, b) { put(b); } }; let bytes = 0, end = 0, tail = '', fd = null; const buf = Buffer.alloc(1 << 20);
  while (over === null && !stop) {
    await new Promise((r) => setTimeout(r, 2)); if (fd === null) { if (!fs.existsSync(vcd)) continue; fd = fs.openSync(vcd, 'r'); }
    for (let n; (n = fs.readSync(fd, buf, 0, buf.length, bytes)) > 0;) { bytes += n; const s = tail + buf.toString('latin1', 0, n), i = [...s.slice(-4000).matchAll(/\n#(\d+)/g)].at(-1); if (i) end = +i[1] / 1000; tail = s.slice(-200); onPiece?.(w, end, bytes); if (stop) break; }
  }
  if (over === null) { p.kill(); await new Promise((r) => p.once('exit', r)); }
  if (fd !== null) fs.closeSync(fd);
  for (const n of fs.readdirSync(`${root}/build/board_vga`)) frames[n] = new Uint8Array(fs.readFileSync(`${root}/build/board_vga/${n}`));
  const on = /SIMILERA celox on: ready after (\d+) ms/.exec(said), off = /SIMILERA celox off: (.*)/.exec(said), err = /SIMILERA error: (.*)/.exec(said);
  return { resp: { board: { stopped: stop ? 'cancelled' : null, error: err ? err[1] : undefined } }, files: fs.existsSync(vcd) ? [[`${dir}/build/board.vcd`, new Uint8Array(fs.readFileSync(vcd))]] : [], ms: performance.now() - t0, calls: off ? ['vvp (would follow)'] : [], info: on ? `on|${on[1]}` : `off|${off ? off[1] : `no answer (exit code ${over}): ${said}`}`, frames };
}
for (const d of ALL) {
  console.log(`== ${d.fx}${d.ov.length ? ' ' + d.ov.map((o) => o.join('=')).join(' ') : ''}`);
  const dir = `/home/similera/projects/${d.fx}`, files = (d.files ? d.files() : readTree(FX + d.fx)).map(([r, b]) => [`${dir}/${r}`, b]), text = (r, p) => { const f = r.files.find(([q]) => q === p); return f ? dec.decode(f[1]) : ''; };
  const live = { ctl: `${dir}/build/board_live.txt`, poll_ns: POLL, forces: [], force_file: `${dir}/build/board_force.txt` }, base = { board: d.board || (d.mhz ? 'tang_nano_9k' : 'nexys_a7_100'), run_ns: 0, overrides: d.ov, initial: [], changes: [], live };
  // the order of the control line and the levels at the start, from the testbench of a run stopped at once
  const probe = await go(dir, files, base, { onPiece: (w) => w.stop() }), tb = text(probe, `${dir}/build/board_tb.v`);
  const fields = [...tb.matchAll(/^\s+(\S+) = similera_v(\d+);$/gm)].map((m) => m[1]), lv = Object.fromEntries(fields.map((f) => { const [n, i] = f.split(/[[\]]/), m = new RegExp(`^\\s+reg\\s+(?:\\[\\d+:0\\] )?${n.replace('.', '\\.')} = \\d+'b([01]+);`, 'm').exec(tb); return [f, m ? +[...m[1]].reverse()[+(i || 0)] : 0]; }));
  const fastGo = (o) => (exe ? goNative(dir, files, probe, { ...o.fast, ...o, ctl: live.ctl }) : go(dir, files, base, o));
  let seq = 1; const line = () => `${seq} ${fields.map((f) => lv[f]).join(' ')} ${seq}\n`, line0 = line();
  if (d.runs === false) { const r = await fastGo({ fast: { speed: 1 }, first: line0, onPiece: (w) => w.stop() }); check(r.info.startsWith('off|') && r.calls.some((c) => c.startsWith('vvp')), `runs in Icarus, with the reason: ${r.info.replace(/^off\|/, "")}`); continue; }
  // the fast engine at 3 ms of simulated time a second; an input changes every 0.6 ms
  const plan = ['sw[0]', 'sw[3]', 'btnc', 'btnc', 'sw[5]', 'sw[10]', 'sw[15]', 'cpu_resetn', 'cpu_resetn', 'btnu', 'btnu', 'sw[0]', 'uart_txd_in', 'uart_txd_in', 'btn_s1', 'btn_s1', 'btn_s2', 'btn_s2', 'btn_s1', 'btn_s1', 'bb_S1_sw', 'bb_S1_sw', 'bb_S1_sw'].filter((f) => f in lv); let k = 0; const STOP = Math.max(d.stop || 0, 600_000 * (plan.length + 2));
  const r = await fastGo({ fast: { speed: d.speed || 0.003, allFrames: true }, first: line0, onPiece: (w, end) => { if (k < plan.length && end >= 600_000 * (k + 1)) { lv[plan[k]] ^= 1; k++; seq++; w.set(0, enc.encode(line())); } if (end >= STOP) w.stop(); } });
  if (r.info.startsWith('off|')) { check(d.runs === null, `runs in Icarus, with the reason: ${r.info.replace(/^off\|/, "")}`); continue; }
  const b = r.resp.board || {}, A = parseVcd(text(r, `${dir}/build/board.vcd`));
  check(r.info.startsWith('on|') && b.stopped === 'cancelled', `ran in the fast engine (ready in ${r.info.slice(3)} ms), stopped at ${A.end} ns; ${r.resp.board.error || ''}`);
  // a board clock whose edges are not at whole ns: both runs are compared to the ns (an input change is given to Icarus in whole ns)
  const ps = d.mhz ? Math.round(5e5 / d.mhz) : 5000, EVERY = Math.round(POLL * 1000 / (2 * ps)) * 2 * ps / 1000, whole = (V) => { if (ps % 1000) for (const n in V.ch) for (const q of V.ch[n]) q[0] = Math.floor(q[0]); return V; };
  whole(A);
  // the same run in Icarus: the changes at the times the fast run took them
  const changes = []; for (const f of fields) { const [n, i] = f.split(/[[\]]/); let last = null; for (const [t, v] of A.ch[n] || []) { const x = [...v].reverse()[+(i || 0)]; if (last !== null && x !== last) changes.push([t, f, x === '1']); last = x; } }
  changes.sort((x, y) => x[0] - y[0]); const end = Math.floor(A.end);
  check(changes.length === plan.length && changes.every((c) => Math.abs(c[0] / EVERY - Math.round(c[0] / EVERY)) * EVERY < 1), `${changes.length} of ${plan.length} input changes arrived, each at a poll`);
  const I = await go(dir, files, { ...base, live: null, run_ns: end, changes, vcd_cap: 1 << 30 }), B = whole(parseVcd(text(I, `${dir}/build/board.vcd`)));
  for (const n of Object.keys(B.ch).filter((n) => n !== 'similera_live_t')) {
    // values over time; at equal times only the last value counts
    const x = A.ch[n] || [], y = B.ch[n], ts = [...new Set([...x, ...y].map((q) => q[0]))].filter((t) => t < end).sort((p, q) => p - q); let i = -1, j = -1, bad = '', moved = 0;
    for (const t of ts) { while (i + 1 < x.length && x[i + 1][0] <= t) i++; while (j + 1 < y.length && y[j + 1][0] <= t) { j++; moved++; } const a = x[i]?.[1] ?? '', c = y[j]?.[1] ?? ''; if (a !== c && !(a.length === c.length && [...c].every((q, z) => q === a[z] || /[xz]/i.test(q)))) { bad = `at ${t} ns: fast ${a}, Icarus ${c}`; break; } }
    check(!bad && B.end > 0, `${n}: ${moved} changes the same${bad ? '; ' + bad : ''}`);
  }
  if (d.stop) {
    const pic = Object.fromEntries(I.files.filter(([q]) => q.includes('/board_vga/')).map(([q, x]) => [q.split('/').at(-1), x])), list = (x) => dec.decode(x || new Uint8Array(0)).trim().split('\n').filter(Boolean), ia = list(r.frames['index.txt']), ib = list(pic['index.txt']);
    const n = Math.min(ia.length, ib.length), same = (a, c) => { const x = a.split(' '), y = c.split(' '); return x.length === y.length && x.every((q, i) => q === y[i] || i === (x[0] === 'frame' ? 2 : 1) && Math.abs(q - y[i]) <= 1); };
    check(n > 0 && Math.abs(ia.length - ib.length) <= 1 && ia.slice(0, n).every((q, i) => same(q, ib[i])), `VGA index: ${ia.length} lines, Icarus ${ib.length}; ${ia[0]} | ${ib[0]} | last ${ia[n - 1]} | ${ib[n - 1]}`);
    for (let i = 0; i < n; i++) { const m = /^frame (\d+)/.exec(ia[i]); if (!m) continue; const a = r.frames[`f${m[1]}.txt`], c = pic[`f${m[1]}.txt`]; let at = -1; if (a && c) at = a.length !== c.length ? 0 : a.findIndex((q, k) => q !== c[k] && (q | 32) !== (c[k] | 32)); check(a && c && at < 0, `picture ${m[1]}: ${a?.length} bytes the same${at >= 0 ? `; different at byte ${at}` : ''}`); }
  }
  if (speedTest) {
    let t0 = 0, e0 = 0, e1 = 0, n1 = 0; const s = await fastGo({ fast: { speed: 1 }, first: line0, onPiece: (w, e, n) => { const t = performance.now(); if (!t0) { t0 = t; e0 = e; } e1 = e; n1 = n; if (t - t0 > 3000) { if (!s0) s0 = t; w.stop(); } } }); void s;
    console.log(`       at full speed: ${((e1 - e0) / 1e6 / (s0 - t0) * 100).toFixed(0)} % of the board's speed, ${(n1 / 1024 / ((s0 - t0) / 1000)).toFixed(0)} KB of VCD a second${d.stop ? `, ${Object.keys(s.frames).length - 1} pictures sent in ${((s0 - t0) / 1000).toFixed(1)} s` : ''}`); s0 = 0;
  }
}
// a signal held with Force: Icarus runs the design, and the reason says so
if ((!only || only === 'force') && !exe) {
  console.log('== a signal held with Force');
  const dir = '/home/similera/projects/force', files = readTree(FX + 'web-board').map(([r, b]) => [`${dir}/${r}`, b]);
  const r = await go(dir, files, { board: 'nexys_a7_100', run_ns: 0, overrides: [], initial: [], changes: [], live: { ctl: `${dir}/build/board_live.txt`, poll_ns: POLL, forces: ['led'], force_file: `${dir}/build/board_force.txt` } }, { fast: { speed: 1 }, onPiece: (w) => w.stop() });
  check(/^off\|a signal is held with Force/.test(r.info) && r.calls.some((c) => c.startsWith('vvp')), `runs in Icarus: ${r.info}`);
}
// the size limit of the waveform file (project key board_vcd_cap_mb) ends a fast run as it ends one of vvp
if ((!only || only === 'cap') && !exe) {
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

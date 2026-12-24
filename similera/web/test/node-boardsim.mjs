// Node test of SIMILERA Web's batch board simulation without a browser (author 2026-12-23: LEDs, seven-segment display, buttons and slide
// switches only): the Worker module (similera_webflow) with the Worker's JavaScript host (web/js/host.js), a webproto::FlowReq with a
// `board` request (webproto::BoardReq) on a project fixture, the same path the page takes (core/src/webclient.rs start_board). Optionally the
// same project and inputs through the desktop `similera-cli board-sim ... --engine icarus --run-sim`, compared: the VCD (byte for byte apart
// from $date and CRLF line ends), the end values of the outputs, and the digits the seven-segment display last showed.
//
//   node similera/web/test/node-boardsim.mjs --flow <dir with similera_webflow.js> --icarus <dir with ivlpp/ivl/vvp.wasm> --out <work dir>
//        [--cli <similera-cli.exe> --bundle <bundle dir>] [--run 2ms] [--param NAME=VALUE]... [--set <res>=<0|1>@<time>]...
//        [--press <res>@<time>[+<width>]]... [--expect-led <binary>] [--expect-digits <8 characters, digit 7 first>] <fixture dir>
// Resources are named as on the CLI (sw3, btnc); the board request names port bits (sw[3], btnc): `swN` and `ledN` become `sw[N]` and
// `led[N]` (the fixtures declare `sw` and `led` as vectors; --scalar keeps every name, for scalar ports such as board-demo's sw0), other names stay. Exit code 0 when the run passed (and matched the desktop).
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { installHost } from '../js/host.js';
import { pack, unpack } from '../js/pack.js';

const argv = process.argv.slice(2);
const opt = (k) => { const i = argv.indexOf(k); return i >= 0 ? argv.splice(i, 2)[1] : undefined; };
const opts = (k) => { const r = []; let v; while ((v = opt(k)) !== undefined) r.push(v); return r; };
const flowDir = opt('--flow'), icarusDir = opt('--icarus'), outDir = opt('--out'), cli = opt('--cli'), bundle = opt('--bundle');
const run = opt('--run') || '2ms', params = opts('--param'), sets = opts('--set'), presses = opts('--press');
const expectLed = opt('--expect-led'), expectDigits = opt('--expect-digits');
const scalar = argv.includes('--scalar'); if (scalar) argv.splice(argv.indexOf('--scalar'), 1);
const fx = argv[0];
if (!flowDir || !icarusDir || !outDir || !fx) { console.error('usage: see the head of node-boardsim.mjs'); process.exit(2); }

const ns = (s) => { const m = /^([\d._]+)\s*(ns|us|ms|s)?$/.exec(s.trim()); if (!m) throw new Error(`not a time: ${s}`); return Math.round(Number(m[1].replace(/_/g, '')) * { ns: 1, us: 1e3, ms: 1e6, s: 1e9 }[m[2] || 'ns']); };
const bit = (res) => scalar ? res : res.replace(/^(sw|led)(\d+)$/, '$1[$2]');
// the board request of the inputs (the GUI's Timeline::set / Timeline::press: a press is the button high, then low after its width)
const changes = [];
for (const s of sets) { const [lhs, t] = s.split('@'); const [res, v] = lhs.split('='); changes.push([ns(t), bit(res.trim()), v.trim() === '1']); }
for (const s of presses) { const [res, rest] = s.split('@'); const [t, w] = rest.split('+'); const t0 = ns(t); changes.push([t0, bit(res.trim()), true], [t0 + (w ? ns(w) : 1_000_000), bit(res.trim()), false]); }
changes.sort((a, b) => a[0] - b[0]);
const overrides = params.map((p) => { const i = p.indexOf('='); return [p.slice(0, i).trim(), p.slice(i + 1).trim()]; });

const flow = await import(pathToFileURL(path.join(flowDir, 'similera_webflow.js')).href);
let t0 = performance.now();
await flow.default({ module_or_path: fs.readFileSync(path.join(flowDir, 'similera_webflow_bg.wasm')) });
const mods = {};
for (const m of ['ivlpp', 'ivl', 'vvp']) mods[m] = new WebAssembly.Module(fs.readFileSync(path.join(icarusDir, `${m}.wasm`)));
console.log(`loaded the Worker module and Icarus in ${Math.round(performance.now() - t0)} ms (similera ${flow.similera_version()})`);
const calls = [];
installHost(flow, mods, (req, resp, ms) => calls.push(`${req.tool} rc=${resp.rc} ${Math.round(ms)} ms`));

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
const vcdBody = (t) => t.replace(/\r\n/g, '\n').replace(/\$date[\s\S]*?\$end/, '$date $end');

// The seven-segment display from a board VCD: for each digit (an[d] low, the only one), the segment pattern it last had while enabled,
// decoded as a hex character ('?' for another pattern, '-' for a digit never enabled). Active-low seg[0] = segment a .. seg[6] = g.
const HEX = { 0x40: '0', 0x79: '1', 0x24: '2', 0x30: '3', 0x19: '4', 0x12: '5', 0x02: '6', 0x78: '7', 0x00: '8', 0x10: '9', 0x08: 'A', 0x03: 'b', 0x46: 'C', 0x21: 'd', 0x06: 'E', 0x0e: 'F' };
function digits(vcdText) {
  const ids = {}; const val = {};
  for (const m of vcdText.matchAll(/\$var\s+\S+\s+\d+\s+(\S+)\s+(\w+)(?:\s+\[[^\]]*\])?\s+\$end/g)) ids[m[1]] = m[2];
  const shown = Array(8).fill('-');
  const look = () => {
    const an = val.an, seg = val.seg;
    if (an === undefined || seg === undefined || /[xz]/i.test(an + seg)) return;
    const a = parseInt(an, 2), low = []; for (let d = 0; d < 8; d++) if (!(a >> d & 1)) low.push(d);
    if (low.length === 1) shown[low[0]] = HEX[parseInt(seg, 2)] ?? '?';
  };
  const body = vcdText.slice(vcdText.indexOf('$enddefinitions'));
  for (const line of body.split(/\r?\n/)) {
    let m;
    if (line.startsWith('#')) { look(); continue; }
    if ((m = /^b([01xz]+)\s+(\S+)$/i.exec(line))) { const n = ids[m[2]]; if (n) val[n] = m[1]; }
    else if ((m = /^([01xz])(\S+)$/i.exec(line))) { const n = ids[m[2]]; if (n) val[n] = m[1]; }
  }
  look();
  return shown.reverse().join('');
}

const name = path.basename(path.resolve(fx));
const dir = `/home/similera/projects/${name}`;
const files = readTree(fx).map(([r, d]) => [`${dir}/${r}`, d]);
const req = { dir, steps: [], board: { board: 'nexys_a7_100', run_ns: ns(run), overrides, initial: [], changes } };
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, `${name}.request.json`), JSON.stringify(req, null, 1));
t0 = performance.now();
const resp = JSON.parse(flow.flow_run(JSON.stringify(req), pack(files)));
const outFiles = unpack(flow.flow_take_files());
const webMs = Math.round(performance.now() - t0);
fs.writeFileSync(path.join(outDir, `${name}.response.json`), JSON.stringify(resp, null, 1));
const b = resp.board || {};
const vcdFile = outFiles.find(([p]) => p === `${dir}/build/board.vcd`);
const wvcd = vcdFile ? new TextDecoder().decode(vcdFile[1]) : '';
fs.writeFileSync(path.join(outDir, `${name}.web.vcd`), wvcd);
console.log(`\n== ${name}: board run in the Worker module ${resp.ok ? 'ok' : 'FAILED'} in ${webMs} ms (compile ${b.compile_s} s, simulation ${b.sim_s} s, ${b.cycles} cycles${b.rate ? `, ${(b.rate / 1e6).toFixed(2)} million cycles per second` : ''}); ${outFiles.length} files back; calls: ${calls.join(', ')}`);
if (b.error) console.log(`  error: ${b.error}`);
for (const l of b.log || []) console.log(`  log: ${l}`);
for (const m of b.msgs || []) console.log(`  [${m.id}] ${m.sev}: ${m.text.slice(0, 160)}`);
const wend = Object.fromEntries(b.end_values || []);
const wdig = digits(wvcd);
console.log(`  web end values ${JSON.stringify(wend)}; seven-segment display (digit 7 first) "${wdig}"`);
let ok = resp.ok && !!vcdFile;
if (expectLed && wend.led !== expectLed) { console.log(`  expected led = ${expectLed}`); ok = false; }
if (expectDigits && wdig !== expectDigits) { console.log(`  expected the display "${expectDigits}"`); ok = false; }

if (cli) {
  const ddir = path.join(outDir, 'desktop', name);
  fs.rmSync(ddir, { recursive: true, force: true });
  for (const [r, d] of readTree(fx)) { fs.mkdirSync(path.dirname(path.join(ddir, r)), { recursive: true }); fs.writeFileSync(path.join(ddir, r), d); }
  const args = ['board-sim', ddir, '--run', run, ...params.flatMap((p) => ['--param', p]), ...sets.flatMap((s) => ['--set', s]), ...presses.flatMap((s) => ['--press', s]),
    '--engine', 'icarus', '--run-sim', ...(bundle ? ['--bundle', bundle] : [])];
  const t1 = performance.now();
  const r = spawnSync(cli, args, { encoding: 'utf8' });
  const deskMs = Math.round(performance.now() - t1);
  fs.writeFileSync(path.join(outDir, `${name}.desktop.txt`), `${cli} ${args.join(' ')}\nexit ${r.status}\n--- stdout\n${r.stdout}\n--- stderr\n${r.stderr}`);
  const timing = (r.stdout.match(/compile [\d.]+ s, simulation [\d.]+ s[^\r\n]*/) || [''])[0];
  console.log(`  desktop similera-cli board-sim: exit ${r.status} in ${deskMs} ms (${timing})`);
  const dend = Object.fromEntries([...r.stdout.matchAll(/end value (\S+) = (\S+)/g)].map((m) => [m[1], m[2]]));
  const dvcd = fs.existsSync(path.join(ddir, 'build', 'board.vcd')) ? fs.readFileSync(path.join(ddir, 'build', 'board.vcd'), 'utf8') : '';
  const ddig = digits(dvcd);
  console.log(`  desktop end values ${JSON.stringify(dend)}; seven-segment display "${ddig}"`);
  const same = vcdBody(dvcd) === vcdBody(wvcd);
  console.log(`  VCD build/board.vcd: ${vcdBody(dvcd).split('\n').length} lines, ${same ? 'identical to the desktop apart from $date and line ends' : 'DIFFERS from the desktop'}`);
  if (!same) {
    const al = vcdBody(dvcd).split('\n'), bl = vcdBody(wvcd).split('\n'); const i = al.findIndex((x, k) => x !== bl[k]);
    console.log(`    first difference at line ${i + 1}: desktop ${JSON.stringify(al[i])} / web ${JSON.stringify(bl[i])}`);
    ok = false;
  }
  if (r.status !== 0 || JSON.stringify(dend) !== JSON.stringify(wend)) { console.log('  end values differ'); ok = false; }
  if (ddig !== wdig) { console.log('  seven-segment display differs'); ok = false; }
  console.log(`  times: web (Worker module in Node, Icarus WebAssembly) ${webMs} ms, desktop CLI (native Icarus, whole process) ${deskMs} ms`);
}
console.log(`  => ${ok ? 'PASS' : 'FAIL'}`);
process.exit(ok ? 0 : 1);

// Node test of SIMILERA Web's simulation path without a browser: the Worker module (similera_webflow, wasm-bindgen output) with the same
// JavaScript host as the Worker (web/js/host.js, icarus.js, minwasi.js, pack.js), run on project fixtures; optionally compared with the
// desktop `similera-cli simulate` of the same project (VCD byte for byte apart from its $date and CRLF line ends, the TB RESULT line, the message ids).
//
//   node similera/web/test/node-flow.mjs --flow <dir with similera_webflow.js> --icarus <dir with ivlpp/ivl/vvp.wasm> --out <work dir>
//        [--cli <similera-cli.exe> --bundle <bundle dir>] [--expect "<fixture>=<text>"]... <fixture dir>...
// Exit code 0 when every fixture passed (and matched the desktop run when --cli is given).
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
const expect = Object.fromEntries(opts('--expect').map((e) => e.split(/=(.*)/s).slice(0, 2)));
const fixtures = argv;
if (!flowDir || !icarusDir || !outDir || fixtures.length === 0) { console.error('usage: see the head of node-flow.mjs'); process.exit(2); }

const flow = await import(pathToFileURL(path.join(flowDir, 'similera_webflow.js')).href);
let t0 = performance.now();
await flow.default({ module_or_path: fs.readFileSync(path.join(flowDir, 'similera_webflow_bg.wasm')) });
const mods = {};
for (const m of ['ivlpp', 'ivl', 'vvp']) mods[m] = new WebAssembly.Module(fs.readFileSync(path.join(icarusDir, `${m}.wasm`)));
console.log(`loaded the Worker module and Icarus in ${Math.round(performance.now() - t0)} ms (similera ${flow.similera_version()})`);
let calls = [];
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
// the desktop vvp writes CRLF line ends (Windows text mode), the WebAssembly vvp LF: compared after CRLF -> LF; $date (the run's time) left out
const vcdBody = (t) => t.replace(/\r\n/g, '\n').replace(/\$date[\s\S]*?\$end/, '$date $end');
const findVcds = (dir) => { const r = []; const walk = (d) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, e.name); if (e.isDirectory()) { if (e.name !== 'runs') walk(p); } else if (e.name.endsWith('.vcd')) r.push(p); } }; walk(dir); return r; };

let allOk = true;
for (const fx of fixtures) {
  const name = path.basename(path.resolve(fx));
  const dir = `/home/${name}`;
  const files = readTree(fx).map(([r, d]) => [`${dir}/${r}`, d]);
  calls = [];
  t0 = performance.now();
  const resp = JSON.parse(flow.flow_run(JSON.stringify({ dir, steps: ['Sim'] }), pack(files)));
  const outFiles = unpack(flow.flow_take_files());
  const ms = Math.round(performance.now() - t0);
  const wdir = path.join(outDir, 'web', name);
  fs.rmSync(wdir, { recursive: true, force: true });
  for (const [r, d] of readTree(fx)) { fs.mkdirSync(path.dirname(path.join(wdir, r)), { recursive: true }); fs.writeFileSync(path.join(wdir, r), d); }
  for (const [p, d] of outFiles) {
    const local = path.join(wdir, p.slice(dir.length + 1));
    if (p.endsWith('/')) fs.mkdirSync(local, { recursive: true }); else { fs.mkdirSync(path.dirname(local), { recursive: true }); fs.writeFileSync(local, d); }
  }
  fs.writeFileSync(path.join(outDir, 'web', `${name}.events.json`), JSON.stringify(resp, null, 1));
  const msgs = resp.events.filter((e) => e.Msg).map((e) => e.Msg);
  const lines = resp.events.filter((e) => e.Line).map((e) => e.Line);
  const tb = lines.filter((l) => /TB RESULT/.test(l.text)).map((l) => l.text.trim());
  console.log(`\n== ${name}: ${resp.ok ? 'ok' : 'FAILED'} in ${ms} ms; ${resp.events.length} events, ${outFiles.length} files back; calls: ${calls.join(', ')}`);
  for (const m of msgs) console.log(`  [${m.id} ${m.key}] ${m.sev}: ${m.text.slice(0, 160)}`);
  for (const l of lines.filter((l) => l.sev !== 'Info' || l.promote)) console.log(`  line ${l.tool}/${l.sev}: ${l.text.trim().slice(0, 160)}`);
  let ok = resp.ok;
  if (expect[name] && !tb.some((t) => t.includes(expect[name]))) { console.log(`  expected "${expect[name]}", got ${JSON.stringify(tb)}`); ok = false; }
  if (cli) {
    const ddir = path.join(outDir, 'desktop', name);
    fs.rmSync(ddir, { recursive: true, force: true });
    for (const [r, d] of readTree(fx)) { fs.mkdirSync(path.dirname(path.join(ddir, r)), { recursive: true }); fs.writeFileSync(path.join(ddir, r), d); }
    const t1 = performance.now();
    const r = spawnSync(cli, ['simulate', ddir, ...(bundle ? ['--bundle', bundle] : [])], { encoding: 'utf8' });
    console.log(`  desktop similera-cli simulate: exit ${r.status} in ${Math.round(performance.now() - t1)} ms`);
    const dv = findVcds(ddir).map((p) => path.relative(ddir, p).replace(/\\/g, '/')).sort();
    const wv = findVcds(wdir).map((p) => path.relative(wdir, p).replace(/\\/g, '/')).sort();
    if (JSON.stringify(dv) !== JSON.stringify(wv)) { console.log(`  VCD files differ: desktop ${dv} / web ${wv}`); ok = false; }
    for (const v of dv) {
      const a = vcdBody(fs.readFileSync(path.join(ddir, v), 'utf8')), b = vcdBody(fs.readFileSync(path.join(wdir, v), 'utf8'));
      const same = a === b;
      console.log(`  VCD ${v}: ${a.split('\n').length} lines, ${same ? 'identical to the desktop apart from $date and line ends' : 'DIFFERS from the desktop'}`);
      if (!same) {
        const al = a.split('\n'), bl = b.split('\n');
        const i = al.findIndex((x, k) => x !== bl[k]);
        console.log(`    first difference at line ${i + 1}: desktop ${JSON.stringify(al[i])} / web ${JSON.stringify(bl[i])}`);
        ok = false;
      }
    }
    const dtb = (r.stdout.match(/TB RESULT: [^\r\n]*/g) || []);
    const wtb = tb.map((t) => t.match(/TB RESULT: .*/)[0]);
    console.log(`  TB RESULT desktop ${JSON.stringify(dtb)} / web ${JSON.stringify(wtb)}`);
    if (JSON.stringify(dtb) !== JSON.stringify(wtb)) ok = false;
    const dids = [...r.stdout.matchAll(/\[([A-Z]+-\d+)\]/g)].map((x) => x[1]);
    // the CLI's own filter (cli.rs cmd_flow): Important and Error, tb-pass, ICV-004 and ICV-023
    const wids = msgs.filter((m) => m.sev === 'Important' || m.sev === 'Error' || m.key === 'tb-pass' || m.id === 'ICV-004' || m.id === 'ICV-023').map((m) => m.id);
    console.log(`  message ids printed by the desktop CLI ${JSON.stringify(dids)} / web (same filter) ${JSON.stringify(wids)}`);
    if (JSON.stringify(dids) !== JSON.stringify(wids)) ok = false;
  }
  console.log(`  => ${ok ? 'PASS' : 'FAIL'}`);
  allOk = allOk && ok;
}
process.exit(allOk ? 0 : 1);

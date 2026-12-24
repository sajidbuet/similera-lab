// Node test of web/icarus.js + web/minwasi.js (the same code the browser page runs).
// Usage: node scripts/node-run.mjs <fixture dir> <out dir> [runs]
import fs from 'node:fs';
import path from 'node:path';
import { simulate } from '../web/icarus.js';

const [fix, outDir, runsArg] = process.argv.slice(2);
const W = process.env.WASM_DIR || 'C:/Research/similera-icarus-wasm/out';
let t0 = performance.now();
const mods = Object.fromEntries(['ivlpp', 'ivl', 'vvp'].map((m) => [m, new WebAssembly.Module(fs.readFileSync(`${W}/${m}.wasm`))]));
const tCompile = performance.now() - t0;
const order = ['tb_mini_cpu.sv', 'mini_board_top.sv', 'mini_cpu.sv', 'mini_ctrl.sv', 'mini_alu.sv', 'mini_rom.sv', 'mini_ram.sv', 'mini_sync.sv', 'mini_debounce.sv', 'mini_ce_gen.sv'];
const sources = {};
for (const f of fs.readdirSync(fix)) if (/\.(sv|svh|v)$/.test(f)) sources[f] = fs.readFileSync(path.join(fix, f));
fs.mkdirSync(outDir, { recursive: true });
const runs = Number(runsArg || 1);
for (let i = 0; i < runs; i++) {
  const t1 = performance.now();
  const r = simulate(mods, { sources, order, tops: ['tb_mini_cpu'] });
  const total = performance.now() - t1;
  console.log(JSON.stringify({ run: i, ok: r.ok, stage: r.stage, t: r.t, total: Math.round(total), moduleCompileMs: Math.round(tCompile) }));
  if (i === runs - 1) {
    if (!r.ok) { console.log(r.log || r.stderr); process.exit(1); }
    process.stdout.write(r.stdout);
    fs.writeFileSync(path.join(outDir, 'vvp.out'), r.stdout);
    fs.writeFileSync(path.join(outDir, 'sim.vvp'), r.files.get('/sim.vvp'));
    fs.writeFileSync(path.join(outDir, 'tb_mini_cpu.vcd'), r.files.get('/tb_mini_cpu.vcd'));
  }
}

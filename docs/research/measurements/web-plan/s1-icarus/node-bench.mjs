// vvp speed check: compile work/bench/bench.v with the wasm ivlpp/ivl, run vvp.wasm twice, print timings.
import fs from 'node:fs';
import { simulate } from '../web/icarus.js';
const W = 'C:/Research/similera-icarus-wasm/out';
const mods = Object.fromEntries(['ivlpp', 'ivl', 'vvp'].map((m) => [m, new WebAssembly.Module(fs.readFileSync(`${W}/${m}.wasm`))]));
const src = fs.readFileSync('C:/Research/similera-icarus-wasm/work/bench/bench.v');
for (let i = 0; i < 2; i++) {
  const r = simulate(mods, { sources: { 'bench.v': src }, order: ['bench.v'], tops: ['bench'] });
  console.log(JSON.stringify(r.t), r.stdout.trim());
}

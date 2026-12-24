// Edge cases: a compile error must come back as a message (not a crash); $readmemh must read a file of the in-memory file system.
import fs from 'node:fs';
import { simulate } from '../web/icarus.js';
const W = 'C:/Research/similera-icarus-wasm/out';
const mods = Object.fromEntries(['ivlpp', 'ivl', 'vvp'].map((m) => [m, new WebAssembly.Module(fs.readFileSync(`${W}/${m}.wasm`))]));
const r = simulate(mods, { sources: { 'bad.v': 'module bad; reg a; initial begin a = ; end endmodule\n' }, order: ['bad.v'], tops: ['bad'] });
console.log('compile error case:', r.ok, r.stage, JSON.stringify(r.log));
const r2 = simulate(mods, {
  sources: { 'm.v': 'module m; reg [7:0] mem[0:3]; initial begin $readmemh("m.hex", mem); $display("%h %h", mem[0], mem[3]); end endmodule\n', 'm.hex': 'aa\nbb\ncc\ndd\n' },
  order: ['m.v'], tops: ['m'],
});
console.log('readmemh case:', r2.ok, JSON.stringify(r2.stdout), JSON.stringify(r2.stderr));

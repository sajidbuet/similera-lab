// Runs Icarus Verilog's three stages (ivlpp -> ivl -> vvp) as WebAssembly with an in-memory
// file system, replacing the iverilog driver for the command line SIMILERA uses:
//   iverilog -g2012 -s <top> -o sim.vvp <files>   then   vvp sim.vvp
// The config files are those the native driver writes (captured 2026-12-23, report s1-icarus-wasm.md).
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import { runWasi } from './minwasi.js';

const MODS = ['system', 'vhdl_sys', 'vhdl_textio', 'v2005_math', 'va_math', 'v2009'];
const LIB = '/ivl/lib/ivl';

function ivlConfig(tops, out) {
  return [
    ...tops.map((t) => `root:${t}`),
    `basedir:${LIB}`,
    ...MODS.map((m) => `module:${LIB}/${m}.vpi`),
    'generation:2012', 'generation:no-specify', 'generation:no-interconnect', 'generation:assertions',
    'generation:xtypes', 'generation:io-range-error', 'generation:no-strict-ca-eval', 'generation:no-strict-expr-width',
    'generation:shared-loop-index', 'generation:no-allow-real-arg-to-bits', 'generation:no-verilog-ams',
    'generation:strict-net-var-declaration', 'generation:strict-parameter-declaration', 'generation:icarus-misc',
    'warnings:nu', 'ignore_missing_modules:false', `out:${out}`, 'iwidth:32', 'widthcap:65536', '',
  ].join('\n');
}

export function simulate(mods, { sources, order, tops }) {
  const enc = new TextEncoder(), dec = new TextDecoder();
  const files = new Map();
  for (const [name, text] of Object.entries(sources)) files.set('/' + name, typeof text === 'string' ? enc.encode(text) : text);
  for (const m of MODS) files.set(`${LIB}/${m}.vpi`, enc.encode('linked into vvp.wasm\n'));
  files.set(`${LIB}/vvp.conf`, enc.encode('functor:cprop\nfunctor:nodangle\nflag:DLL=vvp.tgt\n'));
  files.set(`${LIB}/include/.keep`, new Uint8Array(0));
  files.set('/ivlpp.defines', enc.encode(`D:__ICARUS__=1\nI:${LIB}/include\nrelative include:false\n`));
  files.set('/ivlpp.files', enc.encode(order.join('\n') + '\n'));
  files.set('/ivlpp.paths', new Uint8Array(0));
  files.set('/ivl.cfg', enc.encode(ivlConfig(tops, 'sim.vvp')));
  const t = {}; let t0 = performance.now();
  const pp = runWasi(mods.ivlpp, { args: ['ivlpp', '-L', '-F/ivlpp.defines', '-f/ivlpp.files', '-p/ivlpp.paths'], files });
  t.ivlpp = performance.now() - t0;
  if (pp.code !== 0) return { ok: false, stage: 'ivlpp', log: dec.decode(pp.stderr), t };
  t0 = performance.now();
  const c = runWasi(mods.ivl, { args: ['ivl', '-C/ivl.cfg', `-C${LIB}/vvp.conf`, '--', '-'], files, stdin: pp.stdout });
  t.ivl = performance.now() - t0;
  const clog = dec.decode(c.stdout) + dec.decode(c.stderr);
  if (c.code !== 0) return { ok: false, stage: 'ivl', log: clog, t };
  t0 = performance.now();
  const v = runWasi(mods.vvp, { args: ['vvp', 'sim.vvp'], files });
  t.vvp = performance.now() - t0;
  return { ok: v.code === 0, stage: 'vvp', code: v.code, compileLog: clog, stdout: dec.decode(v.stdout), stderr: dec.decode(v.stderr), files, ppOut: pp.stdout, t };
}

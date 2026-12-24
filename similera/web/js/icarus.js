// The `iverilog` and `vvp` commands of SIMILERA Web: Icarus Verilog's three WebAssembly programs (ivlpp -> ivl -> vvp) run in sequence with
// the WASI host of minwasi.js. `iverilog` replaces the native driver (Icarus' driver/main.c, revision 633cc63a1a8f of the bundle): it
// writes the same three files the driver writes (source list, defines, ivl configuration), in the same order of lines, and runs
//   ivlpp [-v] -L [-Wredef-all|-Wredef-chg] -F<defines> -f<sources> -p<precompiled defines>  |  ivl [-v] -C<config> -C<vvp.conf> -- -
// The pipe is a buffer: ivlpp runs to its end, then ivl reads its output. Options handled: -g<year>, -s, -o, -D, -I, -W<class>, -v
// (others are refused with a line that says so). Differences from the desktop, by design: no `ivlpp:` line in the configuration (ivl
// starts no programs in a browser); the version banner of -v names the WebAssembly build.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import { runWasi } from './minwasi.js';

export const LIB = '/ivl/lib/ivl';
const TMP = '/ivl/tmp';
const MODS = ['system', 'vhdl_sys', 'vhdl_textio', 'v2005_math', 'va_math', 'v2009'];
// the generation lines that follow `generation:<year>` with the driver's defaults (main.c; the same with -g2012, measured 2026-12-23)
const GEN_REST = ['no-specify', 'no-interconnect', 'assertions', 'xtypes', 'io-range-error', 'no-strict-ca-eval', 'no-strict-expr-width',
  'shared-loop-index', 'no-allow-real-arg-to-bits', 'no-verilog-ams', 'strict-net-var-declaration', 'strict-parameter-declaration', 'icarus-misc'];
const YEARS = ['1995', '2001', '2001-noconfig', '2005', '2005-sv', '2009', '2012', '2017', '2023'];
const WCLASS = { anachronisms: 'n', 'declaration-after-use': 'u', 'floating-nets': 'f', implicit: 'i', 'implicit-dimensions': 'd',
  'macro-redefinition': 'r', 'macro-replacement': 'R', portbind: 'p', 'select-range': 's', timescale: 't', infloop: 'l',
  'sensitivity-entire-vector': 'v', 'sensitivity-entire-array': 'a' };
const WALL = ['anachronisms', 'declaration-after-use', 'implicit', 'implicit-dimensions', 'macro-replacement', 'portbind', 'select-range', 'timescale', 'sensitivity-entire-array'];

// the files every run needs under /ivl (the VPI modules are linked into vvp.wasm and ivl.wasm; their files only have to exist)
export function libFiles() {
  const enc = new TextEncoder(), m = new Map();
  for (const x of MODS) m.set(`${LIB}/${x}.vpi`, enc.encode('linked into vvp.wasm\n'));
  m.set(`${LIB}/vvp.conf`, enc.encode('functor:cprop\nfunctor:nodangle\nflag:DLL=vvp.tgt\n'));
  m.set(`${LIB}/include/.keep`, new Uint8Array(0));
  m.set(`${TMP}/.keep`, new Uint8Array(0));
  return m;
}

function warningSwitch(flags, name, err) {
  if (name === 'all') { for (const w of WALL) flags = warningSwitch(flags, w, err); return flags; }
  if (WCLASS[name]) return flags.includes(WCLASS[name]) ? flags : flags + WCLASS[name];
  if (name.startsWith('no-') && WCLASS[name.slice(3)] && name !== 'no-infloop') {
    const c = WCLASS[name.slice(3)];
    flags = flags.replace(c, '');
    if (name === 'no-macro-redefinition') flags = flags.replace('R', '');
    return flags;
  }
  err(`Ignoring unknown warning class ${name}\n`);
  return flags;
}

// Parses the driver's command line (getopt "B:c:D:d:Ef:g:hl:I:iL:M:m:N:o:P:p:RSs:T:t:uvVW:y:Y:"); options stop at the first file name,
// as with the MinGW driver of the desktop bundle (SIMILERA puts every option first, flow.rs S1).
export function parseIverilog(args) {
  const o = { roots: [], defines: [], gen: '2012', warn: 'nu', out: 'a.out', verbose: false, files: [], refused: null, unknownW: [], order: [] };
  const withArg = 'BcDdfgIlLMmNoPpsTtWyY';
  let i = 0;
  for (; i < args.length; i++) {
    const a = args[i];
    if (a === '--') { i++; break; }
    if (!a.startsWith('-') || a === '-') break;
    const flag = a[1];
    let val = null;
    if (withArg.includes(flag)) { val = a.length > 2 ? a.slice(2) : args[++i]; if (val === undefined) { o.refused = `iverilog: option requires an argument -- '${flag}'`; return o; } }
    switch (flag) {
      case 'g': if (YEARS.includes(val)) o.gen = val; else o.refused = `iverilog -g${val}: not available in the browser build (it takes -g with a language year, e.g. -g2012)`; break;
      case 's': o.roots.push(val); break;
      case 'o': o.out = val; break;
      case 'D': o.defines.push(`D:${val}`); break;
      case 'I': o.defines.push(`I:${val}`); break;
      case 'W': o.order.push(val); break;
      case 'v': o.verbose = true; break;
      default: o.refused = `iverilog ${a}${val !== null && a.length === 2 ? ' ' + val : ''}: this option is not available in SIMILERA Web's simulator`;
    }
    if (o.refused) return o;
  }
  o.files = args.slice(i);
  return o;
}

function ivlConfig(o) {
  const g = o.gen;
  // icarus-misc is on by default, so v2005_math and va_math are listed for every year (main.c); v2009 for SystemVerilog years
  const mods = ['system', 'vhdl_sys', 'vhdl_textio', 'v2005_math', 'va_math'];
  if (['2005-sv', '2009', '2012', '2017', '2023'].includes(g)) mods.push('v2009');
  return [
    ...o.roots.map((t) => `root:${t}`),
    `basedir:${LIB}`,
    ...mods.map((m) => `module:${LIB}/${m}.vpi`),
    `generation:${g}`, ...GEN_REST.map((x) => `generation:${x}`),
    `warnings:${o.warn}`, 'ignore_missing_modules:false', `out:${o.out}`, 'iwidth:32', 'widthcap:65536', '',
  ].join('\n');
}

// mods: { ivlpp, ivl, vvp } compiled WebAssembly.Module; ctx: { fs, cwd, out(stream, bytes), deadline, watch, live } (live: minwasi.js)
export function iverilog(mods, args, ctx) {
  const enc = new TextEncoder();
  const err = (s) => ctx.out(2, enc.encode(s));
  const o = parseIverilog(args);
  if (o.refused) { err(o.refused + '\n'); return { rc: 1 }; }
  for (const w of o.order) o.warn = warningSwitch(o.warn, w, err);
  const sources = [];
  for (const f of o.files) {
    if (/\.vpi$/i.test(f) || /\.sft$/i.test(f)) { err(`iverilog ${f}: extra VPI modules are not available in the browser build\n`); return { rc: 1 }; }
    sources.push(f);
  }
  if (sources.length === 0) { err('iverilog: no source files.\n'); return { rc: 1 }; }
  const fs = ctx.fs;
  const defs = ['D:__ICARUS__=1', ...o.defines, `vhdlpp:${LIB}/vhdlpp`, 'vhdlpp-work:ivl_vhdl_work', `I:${LIB}/include`, 'relative include:false', ''].join('\n');
  fs.set(`${TMP}/ivrlg2`, enc.encode(defs));
  fs.set(`${TMP}/ivrlg`, enc.encode(sources.join('\n') + '\n'));
  fs.set(`${TMP}/ivrli`, new Uint8Array(0));
  fs.set(`${TMP}/ivrlh`, enc.encode(ivlConfig(o)));
  const redef = o.warn.includes('r') ? ['-Wredef-all'] : o.warn.includes('R') ? ['-Wredef-chg'] : [];
  const ppArgs = ['ivlpp', ...(o.verbose ? ['-v'] : []), '-L', ...redef, `-F${TMP}/ivrlg2`, `-f${TMP}/ivrlg`, `-p${TMP}/ivrli`];
  const ivlArgs = ['ivl', ...(o.verbose ? ['-v'] : []), `-C${TMP}/ivrlh`, `-C${LIB}/vvp.conf`, '--', '-'];
  if (o.verbose) {
    ctx.out(1, enc.encode('Icarus Verilog version 14.0 (devel) (WebAssembly build of 633cc63a1a8f, SIMILERA Web)\n\n'));
    ctx.out(1, enc.encode(`translate: ${ppArgs.join(' ')} | ${ivlArgs.join(' ')}\n`));
  }
  const base = { fs, cwd: ctx.cwd, out: ctx.out, deadline: ctx.deadline, watch: ctx.watch, live: ctx.live };
  // ivlpp's stdout is the pipe into ivl; its stderr goes to the user
  const pp = runWasi(mods.ivlpp, { ...base, args: ppArgs, out: (s, b) => { if (s === 2) ctx.out(2, b); } });
  if (pp.stopped) return { rc: null, stopped: pp.stopped };
  const c = runWasi(mods.ivl, { ...base, args: ivlArgs, stdin: pp.stdout });
  if (c.stopped) return { rc: null, stopped: c.stopped };
  // as on the desktop (MinGW driver: the exit status of the pipeline is ivl's)
  return { rc: c.code };
}

export function vvp(mods, args, ctx) {
  const r = runWasi(mods.vvp, { fs: ctx.fs, cwd: ctx.cwd, out: ctx.out, deadline: ctx.deadline, watch: ctx.watch, live: ctx.live, args: ['vvp', ...args] });
  return r.stopped ? { rc: null, stopped: r.stopped } : { rc: r.code };
}

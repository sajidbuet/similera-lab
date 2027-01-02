// SIMILERA Web's simulation Worker (a module Worker). It loads the Worker module similera_webflow (wasm-bindgen output, next to this file)
// and Icarus Verilog's three WebAssembly programs (icarus/ivlpp.wasm, ivl.wasm, vvp.wasm), compiles them once and keeps them, installs the
// tool host (host.js) and answers flow runs. Everything runs synchronously inside the Worker, so the page never waits.
//
// Messages to the Worker:   { type: 'run', id, req, files, live }   req: a webproto::FlowReq object (or its JSON), files: Uint8Array pack;
//                           live (a live board run, optional): { sab, inputs: [paths], vcd: path, fast } (live.js); fast: the compiled
//                           engine (WebAssembly.Module: run it in the fast engine, fast/board.js, when the design is in its checked
//                           set), a string (the reason why there is none) or null (not asked for)
//                           { type: 'load' }                   load and compile now (optional; 'run' loads on first use)
//                           { type: 'warm' }                   load the fast engine's own scripts now (optional)
// Messages from the Worker: { type: 'ready', ms, sizes }      after loading
//                           { type: 'started', id }
//                           { type: 'live', id, chunk }      a live run: the bytes vvp wrote to the VCD since the last piece (live.js
//                                                            runLive), sent while the run goes on
//                           { type: 'info', id, text }       a live run with `fast`: 'on|<ms to prepare>' or 'off|<reason>' (vvp runs it)
//                           { type: 'done', id, resp, files, ms, calls }   resp: FlowResp JSON text; files: Uint8Array pack (transferred)
//                           { type: 'error', id, error }       the Worker itself failed (a load error or a crash)
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import init, * as flow from './similera_webflow.js';
import { installHost } from './host.js';
import { runLive } from './live.js';

let ready = null;

async function compile(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  if (WebAssembly.compileStreaming && (res.headers.get('content-type') || '').startsWith('application/wasm')) {
    return WebAssembly.compileStreaming(res);
  }
  return new WebAssembly.Module(await res.arrayBuffer());
}

async function load() {
  const t0 = performance.now();
  const base = new URL('./', import.meta.url);
  await init({ module_or_path: new URL('similera_webflow_bg.wasm', base) });
  const [ivlpp, ivl, vvp] = await Promise.all(['ivlpp', 'ivl', 'vvp'].map((m) => compile(new URL(`icarus/${m}.wasm`, base))));
  installHost(flow, { ivlpp, ivl, vvp }, (req, resp, ms) => { if (current) current.push({ tool: req.tool, rc: resp.rc, ms: Math.round(ms) }); });
  const ms = Math.round(performance.now() - t0);
  self.postMessage({ type: 'ready', ms, version: flow.similera_version() });
}

let current = null;

// The fast engine of a run: its scripts, and the compiled engine the page sent with the run (or the reason why there is none).
async function fastEngine(celox) {
  class Refused extends Error {}
  if (!(celox instanceof WebAssembly.Module)) return { Refused, error: String(celox) };
  try { const m = await import('./fast/board.js'); return { compile: m.compile, run: m.run, Refused: m.Refused, celox }; }
  catch (e) { return { Refused, error: `the fast engine could not be loaded (${e && e.message || e})` }; }
}

self.onmessage = async (ev) => {
  const m = ev.data || {};
  try {
    if (!ready) ready = load();
    await ready;
    if (m.type === 'warm') { import('./fast/board.js').catch(() => {}); return; }
    if (m.type !== 'run') return;
    self.postMessage({ type: 'started', id: m.id });
    const engine = m.live && m.live.fast ? { ...await fastEngine(m.live.fast), info: (text) => self.postMessage({ type: 'info', id: m.id, text }) } : null;
    const t0 = performance.now();
    current = [];
    const resp = runLive(m.live, (chunk) => self.postMessage({ type: 'live', id: m.id, chunk }, [chunk.buffer]),
      () => flow.flow_run(typeof m.req === 'string' ? m.req : JSON.stringify(m.req), m.files || new Uint8Array(0)), undefined, engine,
      (path, bytes) => self.postMessage({ type: 'file', id: m.id, path, bytes }, [bytes.buffer]));
    const files = flow.flow_take_files();
    const calls = current; current = null;
    self.postMessage({ type: 'done', id: m.id, resp, files, ms: Math.round(performance.now() - t0), calls }, [files.buffer]);
  } catch (e) {
    ready = null;   // a failed load is tried again with the next message; a crash leaves the module in an unknown state: the page should start a new Worker
    self.postMessage({ type: 'error', id: m.id, error: String(e && e.stack || e) });
  }
};

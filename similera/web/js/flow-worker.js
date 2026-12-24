// SIMILERA Web's simulation Worker (a module Worker). It loads the Worker module similera_webflow (wasm-bindgen output, next to this file)
// and Icarus Verilog's three WebAssembly programs (icarus/ivlpp.wasm, ivl.wasm, vvp.wasm), compiles them once and keeps them, installs the
// tool host (host.js) and answers flow runs. Everything runs synchronously inside the Worker, so the page never waits.
//
// Messages to the Worker:   { type: 'run', id, req, files, live }   req: a webproto::FlowReq object (or its JSON), files: Uint8Array pack;
//                           live (a live board run, optional): { sab, inputs: [paths], vcd: path } (live.js)
//                           { type: 'load' }                   load and compile now (optional; 'run' loads on first use)
// Messages from the Worker: { type: 'ready', ms, sizes }      after loading
//                           { type: 'started', id }
//                           { type: 'live', id, chunk }      a live run: the bytes vvp wrote to the VCD since the last piece (live.js
//                                                            runLive), sent while the run goes on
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

self.onmessage = async (ev) => {
  const m = ev.data || {};
  try {
    if (!ready) ready = load();
    await ready;
    if (m.type !== 'run') return;
    self.postMessage({ type: 'started', id: m.id });
    const t0 = performance.now();
    current = [];
    const resp = runLive(m.live, (chunk) => self.postMessage({ type: 'live', id: m.id, chunk }, [chunk.buffer]),
      () => flow.flow_run(typeof m.req === 'string' ? m.req : JSON.stringify(m.req), m.files || new Uint8Array(0)));
    const files = flow.flow_take_files();
    const calls = current; current = null;
    self.postMessage({ type: 'done', id: m.id, resp, files, ms: Math.round(performance.now() - t0), calls }, [files.buffer]);
  } catch (e) {
    ready = null;   // a failed load is tried again with the next message; a crash leaves the module in an unknown state: the page should start a new Worker
    self.postMessage({ type: 'error', id: m.id, error: String(e && e.stack || e) });
  }
};

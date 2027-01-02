// The Worker side of node-boardlive.mjs: a Node worker thread that does what web/js/flow-worker.js does in the browser (the Worker module
// similera_webflow, the tool host web/js/host.js, the live hooks of web/js/live.js runLive), so that the live run is synchronous here while
// the test's main thread changes the inputs in the SharedArrayBuffer and reads the VCD pieces.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import fs from 'node:fs';
import path from 'node:path';
import { parentPort, workerData } from 'node:worker_threads';
import { pathToFileURL } from 'node:url';
import { installHost } from '../js/host.js';
import { runLive } from '../js/live.js';

const { flowDir, icarusDir, celox } = workerData;   // celox: the fast engine's wasm file (node-boardfast.mjs), optional
const flow = await import(pathToFileURL(path.join(flowDir, 'similera_webflow.js')).href);
await flow.default({ module_or_path: fs.readFileSync(path.join(flowDir, 'similera_webflow_bg.wasm')) });
const mods = {};
for (const m of ['ivlpp', 'ivl', 'vvp']) mods[m] = new WebAssembly.Module(fs.readFileSync(path.join(icarusDir, `${m}.wasm`)));
globalThis.SIMILERA_DEBUG = !!process.env.SIMILERA_DEBUG;
const calls = [];
installHost(flow, mods, (req, resp, ms) => calls.push(`${req.tool} rc=${resp.rc}${resp.stopped ? ' stopped' : ''} ${Math.round(ms)} ms`));
const board = celox ? { ...await import('../js/fast/board.js'), celox: new WebAssembly.Module(fs.readFileSync(celox)) } : null;
parentPort.postMessage({ type: 'ready' });

parentPort.on('message', (m) => {
  calls.length = 0;
  const t0 = performance.now();
  const engine = m.fast && board ? { compile: board.compile, run: board.run, Refused: board.Refused, celox: board.celox, ...m.fast, info: (text) => parentPort.postMessage({ type: 'info', text }) } : null;
  const resp = runLive(m.live, (chunk) => parentPort.postMessage({ type: 'live', chunk }, [chunk.buffer]), () => flow.flow_run(JSON.stringify(m.req), m.files), undefined, engine,
    (path, bytes) => parentPort.postMessage({ type: 'file', path, bytes }, [bytes.buffer]));
  const files = flow.flow_take_files();
  parentPort.postMessage({ type: 'done', resp, files, ms: Math.round(performance.now() - t0), calls: [...calls] }, [files.buffer]);
});

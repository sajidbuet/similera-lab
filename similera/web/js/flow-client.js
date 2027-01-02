// The page's side of SIMILERA Web's simulation Worker. `installFlowClient(app)` (app: the GUI module's wasm-bindgen exports, which hold
// similera_flow_reply and similera_flow_failed from core/src/webclient.rs) installs globalThis.simileraFlow = { start, cancel, liveSupport, fastStatus },
// the functions core's webclient::start, webclient::cancel and webclient::live_support call. The Worker is made at once, so that it loads in the background, and kept;
// cancel ends it and the next run makes a new one. `FlowClient` can also be used on its own (tests): run(req, filesPack) -> Promise<{ resp,
// files, ms, calls }>.
//
// Live board runs (`start` with a live description, live.js): the page and the Worker share a SharedArrayBuffer. Every LIVE_SYNC_MS the
// client asks the app for the live input files (similera_live_inputs: the control line and the Force line the board pane writes) and puts
// the changed ones into the buffer, which the Worker's host reads when vvp opens them; the VCD pieces the Worker sends while it runs go to
// similera_live_chunk. cancel of a live run sets the stop flag (vvp stops at its next WASI call and the Worker answers as usual, with what was
// simulated); a Worker that has not answered after LIVE_STOP_MS is ended and the run ends with similera_flow_stopped.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import { liveBuffer, LiveWriter, liveSupport } from './live.js';
import { unpack } from './pack.js';

export const LIVE_SYNC_MS = 20;
export const LIVE_STOP_MS = 5000;

// The engine of Celox (fast/celox.wasm), loaded once by the page and given to the Worker with each run, so that a run going on or a
// Worker that was ended does not stop or repeat the loading. parts.json (build-webflow.ps1) says whether this build has it, and its size.
export class FastLoader {
  constructor(base = new URL('./', import.meta.url)) { this.base = base; this.state = 'loading'; this.got = 0; this.total = 0; this.why = ''; this.module = null; this.p = null; }
  load() { return this.p ||= this.go(); }
  // 'absent', 'loading|<percent>', 'ready' or 'failed|<reason>' (webclient.rs FastLoad)
  status() { return this.state === 'loading' ? `loading|${this.total ? Math.min(99, Math.floor(this.got / this.total * 100)) : 0}` : this.state === 'failed' ? `failed|${this.why}` : this.state; }
  async go() {
    for (let k = 0; ; k++) {
      try {
        const parts = await fetch(new URL('parts.json', this.base));
        this.total = parts.ok ? (await parts.json()).fast || 0 : 0;
        if (!this.total) { if (parts.ok || parts.status === 404) { this.state = 'absent'; return; } throw new Error(`parts.json: HTTP ${parts.status}`); }
        const res = await fetch(new URL('fast/celox.wasm', this.base), { priority: 'low' });
        if (!res.ok) throw new Error(`celox.wasm: HTTP ${res.status}`);
        this.got = 0;
        const count = new TransformStream({ transform: (chunk, out) => { this.got += chunk.length; out.enqueue(chunk); } });
        this.module = await WebAssembly.compileStreaming(new Response(res.body.pipeThrough(count), { headers: { 'content-type': 'application/wasm' } }));
        this.state = 'ready';
        return;
      } catch (e) {
        this.why = String(e && e.message || e);
        if (k === 3) { this.state = 'failed'; return; }
        await new Promise((r) => setTimeout(r, 2000 * (k + 1)));
      }
    }
  }
}

export class FlowClient {
  constructor(workerUrl = new URL('./flow-worker.js', import.meta.url)) { this.url = workerUrl; this.w = null; this.pending = new Map(); this.next = 1; }
  worker() {
    if (this.w) return this.w;
    this.w = new Worker(this.url, { type: 'module' });
    this.w.onmessage = (ev) => {
      const m = ev.data, p = this.pending.get(m.id);
      if (m.type === 'ready') { this.onReady?.(m); return; }
      if (!p) return;
      if (m.type === 'started') p.onStarted?.();
      else if (m.type === 'live') p.onLive?.(m.chunk);
      else if (m.type === 'file') p.onFile?.(m.path, m.bytes);
      else if (m.type === 'info') p.onInfo?.(m.text);
      else if (m.type === 'done') { this.pending.delete(m.id); p.resolve({ resp: m.resp, files: m.files, ms: m.ms, calls: m.calls }); }
      else if (m.type === 'error') { this.pending.delete(m.id); p.reject(new Error(m.error)); this.drop(); }
    };
    this.w.onerror = (e) => { const err = new Error(`simulation worker: ${e.message || 'failed to load'}`); for (const p of this.pending.values()) p.reject(err); this.pending.clear(); this.drop(); };
    return this.w;
  }
  drop() { if (this.w) this.w.terminate(); this.w = null; }
  // load the Worker and Icarus now, before the first run
  load() { this.worker().postMessage({ type: 'load' }); }
  // live: { sab, inputs, vcd } for a live board run; onLive(chunk) gets its VCD pieces, onFile(path, bytes) its VGA pictures (live.frames)
  run(req, files, { id = this.next++, onStarted, live, onLive, onInfo, onFile } = {}) {
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, onStarted, onLive, onInfo, onFile });
      const buf = files instanceof Uint8Array ? files : new Uint8Array(files || 0);
      this.worker().postMessage({ type: 'run', id, req, files: buf, live }, [buf.buffer]);
    });
  }
  cancel() { const err = new Error('cancelled'); err.cancelled = true; for (const p of this.pending.values()) p.reject(err); this.pending.clear(); this.drop(); }
}

export function installFlowClient(app, client = new FlowClient(), fast = new FastLoader()) {
  // the background loading: first the Worker with Icarus Verilog, then the engine of Celox
  client.onReady = () => { fast.load().then(() => { if (fast.module) client.w?.postMessage({ type: 'warm' }); }); };
  client.load();
  // the live run going on: { id, writer, timer, inputs }
  let live = null;
  const endLive = (id) => { if (live && live.id === id) { clearInterval(live.timer); clearTimeout(live.kill); live = null; } };
  const syncLive = () => {
    if (!live) return;
    let files;
    try { files = unpack(app.similera_live_inputs(live.id)); } catch (e) { console.warn('SIMILERA live inputs:', e); return; }
    files.forEach(([, bytes], i) => live.writer.set(i, bytes));
  };
  globalThis.simileraFlow = {
    // liveJson: '' for a batch run, else webclient's LiveIo { inputs: [paths], vcd: path, fast: bool }
    start(id, reqJson, files, liveJson) {
      let opt = { id };
      if (liveJson) {
        const why = liveSupport();
        if (why) throw new Error(`live board simulation: ${why}`);
        const cfg = JSON.parse(liveJson);
        const sab = liveBuffer(cfg.inputs.length);
        live = { id, writer: new LiveWriter(sab), timer: 0, kill: 0 };
        syncLive();
        live.timer = setInterval(syncLive, LIVE_SYNC_MS);
        opt = { id, live: { sab, inputs: cfg.inputs, vcd: cfg.vcd, frames: cfg.frames, fast: cfg.fast ? fast.module || `Celox is not ready: ${fast.status().replace('|', ' ')}${fast.state === 'loading' ? ' %' : ''}` : null }, onLive: (chunk) => app.similera_live_chunk(id, chunk), onInfo: (text) => app.similera_live_info(id, text), onFile: (path, bytes) => app.similera_live_file(id, path, bytes) };
      }
      // the pack is a copy of wasm memory owned by JS (wasm-bindgen passes &[u8] as a view): copy before transferring
      client.run(reqJson, new Uint8Array(files), opt).then(
        (r) => { endLive(id); app.similera_flow_reply(id, r.resp, r.files); },
        (e) => { endLive(id); if (!e.cancelled) app.similera_flow_failed(id, String(e && e.message || e)); });
    },
    // true: a live run was asked to stop (its answer follows); false: the Worker was ended, every pending run with it
    cancel() {
      if (live && !live.writer.stopped()) {
        const id = live.id;
        syncLive();
        live.writer.stop();
        live.kill = setTimeout(() => {
          if (!live || live.id !== id) return;
          endLive(id);
          const ids = [...client.pending.keys()];
          client.cancel();
          for (const k of ids) app.similera_flow_stopped(k);
        }, LIVE_STOP_MS);
        return true;
      }
      if (live) endLive(live.id);
      client.cancel();
      return false;
    },
    liveSupport() { return liveSupport(); },
    fastStatus() { return fast.status(); },
  };
  return client;
}

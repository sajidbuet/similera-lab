// The tool host of SIMILERA Web's simulation Worker: `globalThis.simileraHost.runTool(requestJson) -> responseJson`, which
// similera-core's `exec::run` calls in a browser build (core/src/webhost.rs; request and answer: core/src/webproto.rs ToolReq/ToolResp).
// The tools read and write the Worker module's in-memory file system through its exports (vfs_read, vfs_write, vfs_is_file, vfs_is_dir),
// called while Rust waits in exec::run; Icarus' own files (/ivl/...) stay in a JavaScript overlay.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import { iverilog, vvp, libFiles } from './icarus.js';

export const NOT_IN_BROWSER = 'not available in the browser';

// a minwasi.js file system over the Worker module's VFS (`flow`: the wasm-bindgen exports of similera-webflow) with the /ivl overlay
export class VfsFs {
  constructor(flow, overlay = libFiles()) { this.flow = flow; this.ov = overlay; }
  mine(p) { return p === '/ivl' || p.startsWith('/ivl/'); }
  get(p) { return this.mine(p) ? this.ov.get(p) : this.flow.vfs_read(p); }
  has(p) { return this.mine(p) ? this.ov.has(p) : this.flow.vfs_is_file(p); }
  size(p) { const d = this.get(p); return d ? d.length : 0; }
  set(p, d) {
    if (this.mine(p)) { this.ov.set(p, d); return; }
    if (!this.flow.vfs_write(p, d)) throw new Error(`cannot write ${p}`);
  }
  isDir(p) {
    if (p === '/') return true;
    if (this.mine(p)) { const pre = p + '/'; for (const k of this.ov.keys()) if (k.startsWith(pre)) return true; return false; }
    return this.flow.vfs_is_dir(p);
  }
}

// Runs one ToolReq with the compiled Icarus modules `mods` over the file system `fs`; returns a ToolResp object.
export function runTool(mods, fs, req, live) {
  const outs = [], dec = [new TextDecoder(), new TextDecoder()];
  const push = (s, bytes) => {
    const t = dec[s - 1].decode(bytes, { stream: true });
    if (!t) return;
    const last = outs[outs.length - 1];
    if (last && last[0] === s) last[1] += t; else outs.push([s, t]);
  };
  let stdoutFile = null;
  const out = (s, b) => { if (s === 1 && stdoutFile) stdoutFile.push(b); else push(s, b); };
  if (req.stdout_file) stdoutFile = [];
  const ctx = { fs, cwd: req.cwd || '/', out, deadline: req.timeout_ms != null ? performance.now() + req.timeout_ms : undefined, watch: req.watch ? { path: req.watch[0], cap: req.watch[1] } : undefined, live };
  let r;
  if (req.tool === 'iverilog') r = iverilog(mods, req.args, ctx);
  else if (req.tool === 'vvp') r = vvp(mods, req.args, ctx);
  else return { rc: 127, out: [], error: `${req.tool}: ${NOT_IN_BROWSER} (SIMILERA Web runs only the simulator, Icarus Verilog); use the desktop SIMILERA for this step` };
  push(1, new Uint8Array(0)); push(2, new Uint8Array(0));
  if (stdoutFile) {
    const n = stdoutFile.reduce((a, c) => a + c.length, 0), all = new Uint8Array(n); let o = 0;
    for (const c of stdoutFile) { all.set(c, o); o += c.length; }
    fs.set(req.stdout_file, all);
  }
  return { rc: r.rc, out: outs, timed_out: r.stopped === 'timeout', capped: r.stopped === 'cap', stopped: r.stopped === 'stop' };
}

// Installs globalThis.simileraHost for the Worker module `flow` and the compiled Icarus modules `mods` ({ ivlpp, ivl, vvp }).
// `onCall(req, resp, ms)` (optional) sees every call, e.g. for timing. `simileraHost.live` (live.js `liveHooks`, or null) is given to
// every tool while it is set: a live board run (its input files, its VCD stream and the stop flag).
export function installHost(flow, mods, onCall) {
  const fs = new VfsFs(flow);
  globalThis.simileraHost = {
    live: null,
    runTool(json) {
      const req = JSON.parse(json);
      const t0 = performance.now();
      let resp;
      try { resp = runTool(mods, fs, req, globalThis.simileraHost.live || undefined); }
      catch (e) { resp = { rc: null, out: [], error: `${req.tool} stopped with an internal error in the browser: ${e && e.message || e}` }; }
      if (onCall) onCall(req, resp, performance.now() - t0);
      return JSON.stringify(resp);
    },
  };
  return fs;
}

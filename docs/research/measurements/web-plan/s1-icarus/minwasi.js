// Minimal WASI preview1 host with an in-memory file system, for running the Icarus Verilog
// WebAssembly builds (ivlpp, ivl, vvp) in Node or in a browser (main thread or Worker).
// Written for the SIMILERA Web spike S-1, 2026-12-23. Synchronous; no threads.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

const E = { SUCCESS: 0, BADF: 8, EXIST: 20, INVAL: 28, ISDIR: 31, NOENT: 44, NOSYS: 52, NOTDIR: 54 };
const FT = { CHAR: 2, DIR: 3, FILE: 4 };

export class WasiExit extends Error {
  constructor(code) { super(`exit ${code}`); this.code = code; }
}

function norm(p) {
  const out = [];
  for (const s of p.split('/')) {
    if (s === '' || s === '.') continue;
    if (s === '..') out.pop(); else out.push(s);
  }
  return '/' + out.join('/');
}

// files: Map<absolute path, Uint8Array>; directories are implied by the paths of files
export function runWasi(module, { args = [], env = {}, files = new Map(), stdin = new Uint8Array(0), onStdout, onStderr } = {}) {
  const enc = new TextEncoder();
  let memory;
  const view = () => new DataView(memory.buffer);
  const u8 = () => new Uint8Array(memory.buffer);
  const str = (ptr, len) => new TextDecoder().decode(u8().subarray(ptr, ptr + len));
  const isDir = (p) => {
    if (p === '/') return true;
    const pre = p + '/';
    for (const k of files.keys()) if (k.startsWith(pre)) return true;
    return false;
  };
  const stdout = [], stderr = [];
  const fds = new Map();
  fds.set(0, { kind: 'in', data: stdin, pos: 0 });
  fds.set(1, { kind: 'out', sink: stdout, cb: onStdout });
  fds.set(2, { kind: 'out', sink: stderr, cb: onStderr });
  fds.set(3, { kind: 'dir', path: '/', preopen: true });
  let nextFd = 4;

  // growable file buffers: path -> { buf, size }
  const fileObj = (path) => {
    const d = files.get(path);
    return { path, buf: d, size: d.length };
  };
  const flush = (f) => { files.set(f.path, f.buf.subarray(0, f.size)); };

  const argv = args.map((a) => enc.encode(a + '\0'));
  const envv = Object.entries(env).map(([k, v]) => enc.encode(`${k}=${v}\0`));

  const iovs = (ptr, n) => {
    const v = view(), r = [];
    for (let i = 0; i < n; i++) r.push([v.getUint32(ptr + 8 * i, true), v.getUint32(ptr + 8 * i + 4, true)]);
    return r;
  };
  const writeStat = (ptr, ft, size) => {
    const v = view();
    for (let i = 0; i < 64; i += 8) v.setBigUint64(ptr + i, 0n, true);
    v.setUint8(ptr + 16, ft);
    v.setBigUint64(ptr + 24, 1n, true);
    v.setBigUint64(ptr + 32, BigInt(size), true);
  };
  const resolve = (dirfd, ptr, len) => {
    const d = fds.get(dirfd);
    if (!d || d.kind !== 'dir') return null;
    const p = str(ptr, len);
    return norm(p.startsWith('/') ? p : d.path + '/' + p);
  };

  const wasi = {
    args_sizes_get(c, s) { const v = view(); v.setUint32(c, argv.length, true); v.setUint32(s, argv.reduce((a, b) => a + b.length, 0), true); return 0; },
    args_get(pp, bp) { const v = view(), m = u8(); for (const a of argv) { v.setUint32(pp, bp, true); pp += 4; m.set(a, bp); bp += a.length; } return 0; },
    environ_sizes_get(c, s) { const v = view(); v.setUint32(c, envv.length, true); v.setUint32(s, envv.reduce((a, b) => a + b.length, 0), true); return 0; },
    environ_get(pp, bp) { const v = view(), m = u8(); for (const a of envv) { v.setUint32(pp, bp, true); pp += 4; m.set(a, bp); bp += a.length; } return 0; },
    clock_time_get(id, _prec, ptr) {
      const ns = id === 0 ? BigInt(Date.now()) * 1000000n : BigInt(Math.round(performance.now() * 1e6));
      view().setBigUint64(ptr, ns, true); return 0;
    },
    random_get(ptr, len) { crypto.getRandomValues(u8().subarray(ptr, ptr + len)); return 0; },
    poll_oneoff() { return E.NOSYS; },
    proc_exit(code) { throw new WasiExit(code); },
    fd_prestat_get(fd, ptr) {
      const d = fds.get(fd);
      if (!d || !d.preopen) return E.BADF;
      const v = view(); v.setUint8(ptr, 0); v.setUint32(ptr + 4, enc.encode(d.path).length, true); return 0;
    },
    fd_prestat_dir_name(fd, ptr, len) { const d = fds.get(fd); if (!d || !d.preopen) return E.BADF; u8().set(enc.encode(d.path).subarray(0, len), ptr); return 0; },
    fd_fdstat_get(fd, ptr) {
      const d = fds.get(fd); if (!d) return E.BADF;
      const v = view();
      v.setUint8(ptr, d.kind === 'dir' ? FT.DIR : d.kind === 'file' ? FT.FILE : FT.CHAR);
      v.setUint16(ptr + 2, d.append ? 1 : 0, true);
      v.setBigUint64(ptr + 8, 0xFFFFFFFFFFFFFFFFn, true); v.setBigUint64(ptr + 16, 0xFFFFFFFFFFFFFFFFn, true);
      return 0;
    },
    fd_fdstat_set_flags() { return 0; },
    fd_filestat_get(fd, ptr) {
      const d = fds.get(fd); if (!d) return E.BADF;
      if (d.kind === 'file') writeStat(ptr, FT.FILE, d.f.size);
      else writeStat(ptr, d.kind === 'dir' ? FT.DIR : FT.CHAR, 0);
      return 0;
    },
    path_filestat_get(dirfd, _flags, p, l, ptr) {
      const path = resolve(dirfd, p, l); if (!path) return E.BADF;
      if (files.has(path)) { writeStat(ptr, FT.FILE, files.get(path).length); return 0; }
      if (isDir(path)) { writeStat(ptr, FT.DIR, 0); return 0; }
      return E.NOENT;
    },
    path_open(dirfd, _dflags, p, l, oflags, _rb, _ri, fdflags, outPtr) {
      const path = resolve(dirfd, p, l); if (!path) return E.BADF;
      const CREAT = 1, DIRECTORY = 2, EXCL = 4, TRUNC = 8;
      if (isDir(path) && !files.has(path)) {
        if (oflags & (CREAT | TRUNC)) return E.ISDIR;
        const fd = nextFd++; fds.set(fd, { kind: 'dir', path }); view().setUint32(outPtr, fd, true); return 0;
      }
      if (oflags & DIRECTORY) return files.has(path) ? E.NOTDIR : E.NOENT;
      if (files.has(path)) { if (oflags & EXCL) return E.EXIST; }
      else if (oflags & CREAT) files.set(path, new Uint8Array(0));
      else return E.NOENT;
      if (oflags & TRUNC) files.set(path, new Uint8Array(0));
      const f = fileObj(path);
      const fd = nextFd++; fds.set(fd, { kind: 'file', f, pos: 0, append: !!(fdflags & 1) });
      view().setUint32(outPtr, fd, true); return 0;
    },
    fd_close(fd) { const d = fds.get(fd); if (!d) return E.BADF; if (d.kind === 'file') flush(d.f); fds.delete(fd); return 0; },
    fd_read(fd, iov, n, outPtr) {
      const d = fds.get(fd); if (!d) return E.BADF;
      let total = 0; const m = u8();
      const src = d.kind === 'in' ? d.data : d.kind === 'file' ? d.f.buf.subarray(0, d.f.size) : null;
      if (!src) return E.BADF;
      for (const [ptr, len] of iovs(iov, n)) {
        const k = Math.min(len, src.length - d.pos); if (k <= 0) break;
        m.set(src.subarray(d.pos, d.pos + k), ptr); d.pos += k; total += k;
      }
      view().setUint32(outPtr, total, true); return 0;
    },
    fd_write(fd, iov, n, outPtr) {
      const d = fds.get(fd); if (!d) return E.BADF;
      let total = 0; const m = u8();
      for (const [ptr, len] of iovs(iov, n)) {
        const chunk = m.slice(ptr, ptr + len);
        if (d.kind === 'out') { d.sink.push(chunk); if (d.cb) d.cb(chunk); }
        else if (d.kind === 'file') {
          const f = d.f; if (d.append) d.pos = f.size;
          const end = d.pos + len;
          if (end > f.buf.length) { const nb = new Uint8Array(Math.max(end, f.buf.length * 2, 4096)); nb.set(f.buf.subarray(0, f.size)); f.buf = nb; }
          f.buf.set(chunk, d.pos); d.pos = end; if (end > f.size) f.size = end;
        } else return E.BADF;
        total += len;
      }
      view().setUint32(outPtr, total, true); return 0;
    },
    fd_seek(fd, offset, whence, outPtr) {
      const d = fds.get(fd); if (!d || (d.kind !== 'file' && d.kind !== 'in')) return E.BADF;
      const size = d.kind === 'file' ? d.f.size : d.data.length;
      const base = whence === 0 ? 0 : whence === 1 ? d.pos : size;
      const np = base + Number(offset); if (np < 0) return E.INVAL;
      d.pos = np; view().setBigUint64(outPtr, BigInt(np), true); return 0;
    },
    fd_readdir(_fd, _buf, _len, _cookie, outPtr) { view().setUint32(outPtr, 0, true); return 0; },
  };

  const instance = new WebAssembly.Instance(module, { wasi_snapshot_preview1: wasi });
  memory = instance.exports.memory;
  let code = 0;
  try { instance.exports._start(); } catch (e) { if (e instanceof WasiExit) code = e.code; else throw e; }
  for (const d of fds.values()) if (d.kind === 'file') flush(d.f);
  const cat = (a) => { const n = a.reduce((s, c) => s + c.length, 0), r = new Uint8Array(n); let o = 0; for (const c of a) { r.set(c, o); o += c.length; } return r; };
  return { code, stdout: cat(stdout), stderr: cat(stderr), files };
}

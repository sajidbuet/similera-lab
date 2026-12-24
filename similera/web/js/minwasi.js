// Minimal WASI preview1 host for running the Icarus Verilog WebAssembly programs (ivlpp, ivl, vvp) in a Worker or in Node.
// Synchronous; no threads. Written for SIMILERA Web (report 78); grown from the spike S-1 host (docs/research/measurements/web-plan/s1-icarus).
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
//
// The file system is an object `fs` with get(path) -> Uint8Array | undefined, has(path), set(path, bytes), isDir(path) and optionally
// size(path); paths are absolute and use `/`. `MapFs` below is one over a Map (tests); web/js/host.js has one over the Worker's VFS.
//
// Working folder: the programs see one preopened folder, `/`. wasi-libc hands every path to the host relative to it, so `x.hex` and
// `/x.hex` arrive alike. A path is therefore looked up as given (absolute) first and then under `cwd`; a new file goes under `cwd`
// unless its path starts with an existing top-level folder (`home/...`, `tmp/...`). Nothing is stored at `/` itself.
//
// Limits: `deadline` (performance.now() value) stops the program at the next host call after it (HostStop 'timeout'); `watch`
// = { path, cap } stops it when that file grows beyond cap bytes (HostStop 'cap'). Files written so far are kept.
//
// Live board simulation (live.js `liveHooks`): `live.has(path)` / `live.read(path)` answer the opening of the live input files from the
// page's SharedArrayBuffer (read when opened, never written to `fs`); every write to `live.vcd` also goes to `live.onVcd(bytes)`; and
// `live.stopped()`, checked at every call that checks the deadline, stops the program (HostStop 'stop').

const E = { SUCCESS: 0, BADF: 8, EXIST: 20, INVAL: 28, ISDIR: 31, NOENT: 44, NOSYS: 52, NOTDIR: 54 };
const FT = { CHAR: 2, DIR: 3, FILE: 4 };

export class WasiExit extends Error {
  constructor(code) { super(`exit ${code}`); this.code = code; }
}
export class HostStop extends Error {
  constructor(why) { super(`stopped: ${why}`); this.why = why; }
}

export function norm(p) {
  const out = [];
  for (const s of p.split('/')) {
    if (s === '' || s === '.') continue;
    if (s === '..') out.pop(); else out.push(s);
  }
  return '/' + out.join('/');
}

export class MapFs {
  constructor(map = new Map()) { this.map = map; }
  get(p) { return this.map.get(p); }
  has(p) { return this.map.has(p); }
  set(p, d) { this.map.set(p, d); }
  size(p) { const d = this.map.get(p); return d ? d.length : 0; }
  isDir(p) {
    if (p === '/') return true;
    const pre = p + '/';
    for (const k of this.map.keys()) if (k.startsWith(pre)) return true;
    return false;
  }
}

// out(stream, Uint8Array): every write to fd 1 or 2, in order
export function runWasi(module, { args = [], env = {}, fs, cwd = '/', stdin = new Uint8Array(0), out, deadline, watch, live } = {}) {
  const enc = new TextEncoder();
  let memory;
  const view = () => new DataView(memory.buffer);
  const u8 = () => new Uint8Array(memory.buffer);
  const str = (ptr, len) => new TextDecoder().decode(u8().subarray(ptr, ptr + len));
  const stdout = [], stderr = [];
  const fds = new Map();
  fds.set(0, { kind: 'in', data: stdin, pos: 0 });
  fds.set(1, { kind: 'out', sink: stdout, stream: 1 });
  fds.set(2, { kind: 'out', sink: stderr, stream: 2 });
  fds.set(3, { kind: 'dir', path: '/', preopen: true });
  let nextFd = 4;
  const check = () => {
    if (deadline !== undefined && performance.now() > deadline) throw new HostStop('timeout');
    if (live && live.stopped()) throw new HostStop('stop');
  };

  const fileObj = (path) => { const d = fs.get(path) || new Uint8Array(0); return { path, buf: d, size: d.length, dirty: false }; };
  const flush = (f) => { if (f.dirty) { fs.set(f.path, f.buf.subarray(0, f.size)); f.dirty = false; } };
  const sizeOf = (p) => (fs.size ? fs.size(p) : (fs.get(p) || []).length);
  const exists = (p) => fs.has(p) || fs.isDir(p);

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
  // the host path of a guest path (see the notes at the top); `creating`: the file may not exist yet
  const resolve = (dirfd, ptr, len, creating) => {
    const d = fds.get(dirfd);
    if (!d || d.kind !== 'dir') return null;
    const q = str(ptr, len);
    if (!d.preopen) return norm(d.path + '/' + q);
    const abs = norm('/' + q);
    if (cwd === '/' || abs === '/') return abs;
    const rel = norm(cwd + '/' + q);
    if (exists(abs)) return abs;
    if (exists(rel)) return rel;
    if (!creating) return rel;
    const first = abs.split('/')[1];
    return abs.indexOf('/', 1) > 0 && fs.isDir('/' + first) ? abs : rel;
  };

  const wasi = {
    args_sizes_get(c, s) { const v = view(); v.setUint32(c, argv.length, true); v.setUint32(s, argv.reduce((a, b) => a + b.length, 0), true); return 0; },
    args_get(pp, bp) { const v = view(), m = u8(); for (const a of argv) { v.setUint32(pp, bp, true); pp += 4; m.set(a, bp); bp += a.length; } return 0; },
    environ_sizes_get(c, s) { const v = view(); v.setUint32(c, envv.length, true); v.setUint32(s, envv.reduce((a, b) => a + b.length, 0), true); return 0; },
    environ_get(pp, bp) { const v = view(), m = u8(); for (const a of envv) { v.setUint32(pp, bp, true); pp += 4; m.set(a, bp); bp += a.length; } return 0; },
    clock_time_get(id, _prec, ptr) {
      check();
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
      const path = resolve(dirfd, p, l, false); if (!path) return E.BADF;
      if (fs.has(path)) { writeStat(ptr, FT.FILE, sizeOf(path)); return 0; }
      if (fs.isDir(path)) { writeStat(ptr, FT.DIR, 0); return 0; }
      return E.NOENT;
    },
    path_open(dirfd, _dflags, p, l, oflags, _rb, _ri, fdflags, outPtr) {
      check();
      const CREAT = 1, DIRECTORY = 2, EXCL = 4, TRUNC = 8;
      if (live && !(oflags & (CREAT | TRUNC))) {
        // a live input file: its content now, from the page (a read-only copy)
        const d0 = fds.get(dirfd), q = str(p, l);
        const lp = d0 && d0.kind === 'dir' && !d0.preopen ? norm(d0.path + '/' + q) : norm('/' + q), lp2 = norm(cwd + '/' + q);
        const hit = live.has(lp) ? lp : live.has(lp2) ? lp2 : null;
        if (hit) {
          const d = live.read(hit);
          const fd = nextFd++; fds.set(fd, { kind: 'file', f: { path: hit, buf: d, size: d.length, dirty: false }, pos: 0, append: false });
          view().setUint32(outPtr, fd, true); return 0;
        }
      }
      const path = resolve(dirfd, p, l, !!(oflags & CREAT)); if (!path) return E.BADF;
      if (!fs.has(path) && fs.isDir(path)) {
        if (oflags & (CREAT | TRUNC)) return E.ISDIR;
        const fd = nextFd++; fds.set(fd, { kind: 'dir', path }); view().setUint32(outPtr, fd, true); return 0;
      }
      if (oflags & DIRECTORY) return fs.has(path) ? E.NOTDIR : E.NOENT;
      let f;
      if (fs.has(path)) { if (oflags & EXCL) return E.EXIST; f = (oflags & TRUNC) ? { path, buf: new Uint8Array(0), size: 0, dirty: true } : fileObj(path); }
      else if (oflags & CREAT) { const parent = path.slice(0, path.lastIndexOf('/')) || '/'; if (!fs.isDir(parent)) return E.NOENT; f = { path, buf: new Uint8Array(0), size: 0, dirty: true }; }
      else return E.NOENT;
      if (f.size === 0) fs.set(path, new Uint8Array(0));
      const fd = nextFd++; fds.set(fd, { kind: 'file', f, pos: 0, append: !!(fdflags & 1) });
      view().setUint32(outPtr, fd, true); return 0;
    },
    fd_close(fd) { const d = fds.get(fd); if (!d) return E.BADF; if (d.kind === 'file') flush(d.f); fds.delete(fd); return 0; },
    fd_read(fd, iov, n, outPtr) {
      check();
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
      check();
      const d = fds.get(fd); if (!d) return E.BADF;
      let total = 0; const m = u8();
      for (const [ptr, len] of iovs(iov, n)) {
        const chunk = m.slice(ptr, ptr + len);
        if (d.kind === 'out') { d.sink.push(chunk); if (out) out(d.stream, chunk); }
        else if (d.kind === 'file') {
          const f = d.f; if (d.append) d.pos = f.size;
          const end = d.pos + len;
          if (end > f.buf.length) { const nb = new Uint8Array(Math.max(end, f.buf.length * 2, 4096)); nb.set(f.buf.subarray(0, f.size)); f.buf = nb; }
          f.buf.set(chunk, d.pos); d.pos = end; if (end > f.size) f.size = end; f.dirty = true;
          if (live && f.path === live.vcd && live.onVcd) live.onVcd(chunk);
          if (watch && f.path === watch.path && f.size > watch.cap) { total += len; view().setUint32(outPtr, total, true); throw new HostStop('cap'); }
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
  let code = 0, stopped = null;
  try { instance.exports._start(); }
  catch (e) {
    if (e instanceof WasiExit) code = e.code;
    else if (e instanceof HostStop) { stopped = e.why; code = null; }
    else throw e;
  } finally {
    for (const d of fds.values()) if (d.kind === 'file') flush(d.f);
  }
  const cat = (a) => { const n = a.reduce((s, c) => s + c.length, 0), r = new Uint8Array(n); let o = 0; for (const c of a) { r.set(c, o); o += c.length; } return r; };
  return { code, stopped, stdout: cat(stdout), stderr: cat(stderr) };
}

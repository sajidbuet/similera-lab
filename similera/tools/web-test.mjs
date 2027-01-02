// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// SIMILERA Web (report 78, section 7): automated browser test of the web build. No dependencies: Node 23 (built-in WebSocket, fetch, http, zlib)
// and the locally installed Microsoft Edge, driven over the Chrome DevTools Protocol (CDP).
//
//   node similera/tools/web-test.mjs --out <results folder> [--dist <folder>] [--scenario <json>] [--edge <msedge.exe>]
//        [--csp worker|none] [--encoding br|gzip|identity] [--brotli-quality 0..11] [--format jpeg|png] [--quality 1..100] [--headful] [--timeout <s>]
//
// What it does:
//  1. Serves the dist folder (default similera/target-web/dist, the output of tools/build-web.ps1; it builds nothing) on 127.0.0.1 at a free port
//     (never 8765), with application/wasm for .wasm and the headers the Cloudflare Worker sends for /similera/web/ (CSP, COOP/COEP/CORP, nosniff;
//     docs/research/measurements/web-plan/worker-web.patch). .wasm/.js/.json/.tar are sent compressed (brotli by default) as the Worker does.
//  2. Starts headless Edge with a temporary profile and --remote-debugging-port=0, opens one tab per viewport of the scenario, waits until the app
//     is ready (the page's status element hidden by the app, and a screenshot with more than a few colours), and records every console message,
//     exception, log entry and failed request. Any panic text ("panicked at", "RuntimeError: unreachable") or error fails the run.
//  3. Runs the scenario's steps with CDP input events at CSS-pixel coordinates (egui draws on a canvas; eframe 0.38 web has no AccessKit/DOM
//     tree: app_runner.rs "accesskit_update: _, // not currently implemented"), and checks with screenshot differences that clicks did something.
//  4. Writes report.md, results.json, console.log and the screenshots into the results folder. Exit code: 0 = no error and every expectation met,
//     1 = an error or a failed expectation, 2 = the harness itself failed.
//
// Scenario (JSON): { "name", "allow": [regex...], "viewports": [ { "name", "width", "height", "dsf", "mobile", "touch", "userAgent",
//   "steps": [ step... ] } ] }. A step is one of (an optional "note" may be added to any):
//   {"click":[x,y], "button":"left|right|middle", "count":1}   {"tap":[x,y]}   {"move":[x,y]}   {"drag":[x1,y1,x2,y2]}   {"scroll":[x,y,dy]}
//   {"type":"text"}   {"key":"Escape", "modifiers":["ctrl","shift","alt","meta"]}   {"wait":ms}
//   {"screenshot":"name", "expectChange":true|false, "minChange":0.2, "like":"earlier name", "maxChange":0.2}
//      (change = % of pixels with a channel differing by more than 24 from the previous screenshot; "like" compares with a named earlier one)
//   {"expectNoError":true}   {"reload":true}  (Page.reload, then the same readiness wait as the first load)
//   {"expectFlow":"regex", "timeout":60000}  (waits for a reply of the simulation Worker that matches; recorded by a probe that wraps Worker)
//   {"expectLive":n, "timeout":60000}  (a live board run: waits until the Worker has sent n VCD pieces since the viewport started)
//   {"expectInfo":"regex", "timeout":60000}  (what the Worker said last about the fast live engine: "on|<ms>" or "off|<reason>")
//   {"expectStore":"key regex", "contains":"content regex"}  (IndexedDB similera-vfs/files, the browser copy of the virtual file system)
//   {"seedFiles":"folder relative to similera/", "to":"/home/similera/projects/<name>"}  (writes its files into IndexedDB and sets last=<to> in
//      gui.cfg, and the lines of an optional "cfg": ["key=value"]: after a {"reload":true} the app opens that project)
//   screenshot options: "region":[x,y,w,h] (CSS px; analysis and saved file of that region only), "unlike":"earlier name", "minColours":8
//   {"eval":"js expression", "expect":"regex", "label"}  (awaited in the page; its JSON value must match "expect")
//   {"fileChooser":"path relative to similera/" | "download:<regex>"}  (answers the next intercepted file picker: Page.setInterceptFileChooserDialog
//      and DOM.setFileInputFiles)
//   {"expectDownload":"name regex", "archive":true, "base", "files":[...]}  (a completed download, Browser.setDownloadBehavior into <out>/downloads;
//      "archive": checked as a project archive of core/src/archive.rs: one top folder, ARCHIVE-MANIFEST.txt sizes and SHA-256, no build/ or dumps)
//   {"alive":ms}  (a requestAnimationFrame callback runs within ms: the page is not frozen)
//   {"sweep":"label", ...}  (clicks every item of a menu or ribbon tab once, each from a fresh start: see the comment of function sweep)
//   Probe hooks: window.__wtRuns / __wtEnded / __wtTerminated count the simulation Worker's runs, answers and Stops; with localStorage
//   "wt-fail-idb" set, indexedDB.open throws (storage failure check). A scenario's "forceDsf" starts Edge with --force-device-scale-factor.
//   Viewport options: "keepStorage":true (default: this origin's storage is cleared before the viewport starts), "settleMs",
//   "mbytesPerS" (the page's downloads are held to this rate: what is seen while something loads does not depend on the PC).
import http from "node:http";
import fs from "node:fs";
import fsp from "node:fs/promises";
import path from "node:path";
import os from "node:os";
import net from "node:net";
import zlib from "node:zlib";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
// the page's own database name, evaluated in the page: the rule of dbName() in web/storage/vfs-store.js
const DB_NAME_JS = '((p) => p === "/" || p === "/similera/web/" ? "similera-vfs" : "similera-vfs:" + p)(location.pathname.replace(/index\\.html$/, "").replace(/\\/*$/, "/"))';
const WS_ROOT = path.resolve(HERE, "..");                           // similera/
// 8765: another local program; 18990: the author's preview server; 19020: the author's logo review page; 9334: another session's headless Edge (E-W3);
// 18940, 19080: the author's preview servers (2026-12-24)
const FORBIDDEN_PORTS = new Set([8765, 18990, 19020, 9334, 18940, 19080]);
const PANIC_RE = /panicked at|RuntimeError: unreachable|unreachable executed|wasm trap/i;

// ---------------------------------------------------------------- arguments
function parseArgs(argv) {
  const a = { dist: path.join(WS_ROOT, "target-web", "dist"), scenario: path.join(HERE, "web-test-scenarios", "menus.json"), out: "",
    edge: "", encoding: "br", brotliQuality: 11, format: "jpeg", quality: 80, headful: false, timeout: 120, csp: "worker" };
  for (let i = 2; i < argv.length; i++) {
    const k = argv[i], v = () => { if (i + 1 >= argv.length) throw new Error(`${k} needs a value`); return argv[++i]; };
    switch (k) {
      case "--dist": a.dist = path.resolve(v()); break;
      case "--scenario": a.scenario = path.resolve(v()); break;
      case "--out": a.out = path.resolve(v()); break;
      case "--edge": a.edge = v(); break;
      case "--encoding": a.encoding = v(); break;
      case "--brotli-quality": a.brotliQuality = Number(v()); break;
      case "--format": a.format = v(); break;
      case "--quality": a.quality = Number(v()); break;
      case "--timeout": a.timeout = Number(v()); break;
      case "--headful": a.headful = true; break;
      case "--csp": a.csp = v(); break;
      case "--rate": a.rate = Number(v()); break;   // a slow connection: KB a second for everything together
      case "--force-dsf": a.forceDsf = Number(v()); break;   // Edge --force-device-scale-factor (for viewports with "emulate": false)
      case "-h": case "--help": console.log(fs.readFileSync(fileURLToPath(import.meta.url), "utf8").split("\nimport ")[0]); process.exit(0);
      default: throw new Error(`unknown argument ${k}`);
    }
  }
  if (!a.out) throw new Error("--out <results folder> is required");
  if (!["br", "gzip", "identity"].includes(a.encoding)) throw new Error("--encoding must be br, gzip or identity");
  if (!["jpeg", "png"].includes(a.format)) throw new Error("--format must be jpeg or png");
  if (!["worker", "none"].includes(a.csp)) throw new Error("--csp must be worker or none");
  return a;
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const t = () => performance.now();

// ---------------------------------------------------------------- free port (checked: bind succeeds, never a forbidden one)
async function freePort() {
  for (let i = 0; i < 20; i++) {
    const p = await new Promise((res, rej) => {
      const s = net.createServer();
      s.once("error", rej);
      s.listen(0, "127.0.0.1", () => { const port = s.address().port; s.close(() => res(port)); });
    });
    if (!FORBIDDEN_PORTS.has(p)) return p;
  }
  throw new Error("no free port found");
}

// ---------------------------------------------------------------- static server with the Worker's headers
const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm", ".json": "application/json", ".css": "text/css; charset=utf-8", ".svg": "image/svg+xml", ".png": "image/png",
  ".jpg": "image/jpeg", ".ico": "image/x-icon", ".txt": "text/plain; charset=utf-8", ".tar": "application/x-tar", ".webmanifest": "application/manifest+json",
  ".woff2": "font/woff2", ".ttf": "font/ttf" };
// Same values as WEB_SECURITY in worker-web.patch (2026-12-23)
const WEB_SECURITY = {
  "x-content-type-options": "nosniff",
  "referrer-policy": "strict-origin-when-cross-origin",
  "x-frame-options": "DENY",
  "content-security-policy":
    "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; " +
    "img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; worker-src 'self'; manifest-src 'self'; " +
    "base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
  "cross-origin-opener-policy": "same-origin",
  "cross-origin-embedder-policy": "require-corp",
  "cross-origin-resource-policy": "same-origin",
};
const COMPRESSIBLE = /\.(wasm|js|json|tar)$/i;

async function startServer(dist, encoding, brotliQuality, csp, log, rate = 0) {
  const base = { ...WEB_SECURITY };
  if (csp === "none") delete base["content-security-policy"];
  const cache = new Map();                       // path -> { enc, body }
  // compress once before the browser starts, so the load time does not include the compression
  const pre = [];
  for (const f of (await fsp.readdir(dist, { recursive: true })).map((x) => x.replace(/\\/g, "/"))) {
    if (!COMPRESSIBLE.test(f) || encoding === "identity") continue;
    const full = path.join(dist, f), raw = await fsp.readFile(full);
    const pc = path.join(dist, f + (encoding === "br" ? ".br" : ".gz"));
    const t0 = t();
    let body, how;
    if (fs.existsSync(pc)) { body = await fsp.readFile(pc); how = "pre-compressed file"; }
    else if (encoding === "br") { body = zlib.brotliCompressSync(raw, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: brotliQuality, [zlib.constants.BROTLI_PARAM_SIZE_HINT]: raw.length } }); how = `brotli q${brotliQuality}`; }
    else { body = zlib.gzipSync(raw, { level: 9 }); how = "gzip -9"; }
    cache.set("/" + f, { enc: encoding, body });
    pre.push({ file: f, raw: raw.length, sent: body.length, how, ms: Math.round(t() - t0) });
  }
  const requests = [];
  let free = 0;   // --rate: when the line is free again
  const slowly = async (res, body) => { for (let o = 0; o < body.length; o += 16384) { const c = body.subarray(o, o + 16384); free = Math.max(free, t()) + c.length / 1.024 / rate; await sleep(Math.max(0, free - t())); if (res.destroyed) return; res.write(c); } res.end(); };
  const server = http.createServer(async (req, res) => {
    let p = decodeURIComponent(new URL(req.url, "http://x").pathname);
    if (p.endsWith("/")) p += "index.html";
    const full = path.normalize(path.join(dist, p));
    const send = (status, body, headers = {}) => {
      res.writeHead(status, { ...base, "cache-control": "no-store", ...headers });
      if (rate && Buffer.isBuffer(body)) slowly(res, body); else res.end(body);
      requests.push({ method: req.method, path: p, status, bytes: body ? body.length : 0, enc: headers["content-encoding"] || "" });
    };
    if (!full.startsWith(path.normalize(dist + path.sep)) || !fs.existsSync(full) || !fs.statSync(full).isFile()) return send(404, "not found", { "content-type": "text/plain" });
    const type = MIME[path.extname(full).toLowerCase()] || "application/octet-stream";
    const ae = String(req.headers["accept-encoding"] || "");
    const c = cache.get(p);
    if (c && ae.includes(c.enc)) return send(200, c.body, { "content-type": type, "content-encoding": c.enc, vary: "Accept-Encoding" });
    return send(200, await fsp.readFile(full), { "content-type": type });
  });
  const port = await freePort();
  await new Promise((res, rej) => { server.once("error", rej); server.listen(port, "127.0.0.1", res); });
  log(`server: http://127.0.0.1:${port}/ (dist ${dist})`);
  return { server, port, pre, requests };
}

// ---------------------------------------------------------------- Edge
function findEdge(given) {
  const c = [given, process.env.EDGE_PATH,
    path.join(process.env["ProgramFiles(x86)"] || "C:\\Program Files (x86)", "Microsoft", "Edge", "Application", "msedge.exe"),
    path.join(process.env.ProgramFiles || "C:\\Program Files", "Microsoft", "Edge", "Application", "msedge.exe")].filter(Boolean);
  for (const p of c) if (fs.existsSync(p)) return p;
  throw new Error("msedge.exe not found (give --edge <path>)");
}

async function startEdge(exe, headful, log, forceDsf) {
  const profile = await fsp.mkdtemp(path.join(os.tmpdir(), "similera-web-test-"));
  const args = [headful ? "" : "--headless=new", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--remote-debugging-port=0",
    `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-sync",
    "--disable-background-networking", "--disable-component-update", "--disable-default-apps", "--mute-audio", "--window-size=1440,900",
    forceDsf ? `--force-device-scale-factor=${forceDsf}` : "",
    "about:blank"].filter(Boolean);
  const proc = spawn(exe, args, { stdio: ["ignore", "ignore", "pipe"] });
  let stderr = "";
  proc.stderr.on("data", (d) => { stderr += d; if (stderr.length > 200000) stderr = stderr.slice(-100000); });
  const portFile = path.join(profile, "DevToolsActivePort");
  const t0 = t();
  while (!fs.existsSync(portFile) || fs.readFileSync(portFile, "utf8").split("\n").length < 2) {
    if (proc.exitCode !== null) throw new Error(`Edge exited (${proc.exitCode}): ${stderr.slice(-2000)}`);
    if (t() - t0 > 30000) throw new Error("Edge did not open its DevTools port in 30 s");
    await sleep(100);
  }
  const [port, wsPath] = fs.readFileSync(portFile, "utf8").split("\n").map((s) => s.trim());
  if (FORBIDDEN_PORTS.has(Number(port))) { proc.kill(); throw new Error(`Edge picked DevTools port ${port}, which is reserved on this PC: run again`); }
  log(`edge: ${exe} (CDP port ${port}, profile ${profile})`);
  return { proc, profile, ws: `ws://127.0.0.1:${port}${wsPath}`, args, stderr: () => stderr };
}

async function stopEdge(e, cdp) {
  try { if (cdp) await Promise.race([cdp.send("Browser.close"), sleep(3000)]); } catch { }
  await Promise.race([new Promise((r) => e.proc.once("exit", r)), sleep(5000)]);
  if (e.proc.exitCode === null) e.proc.kill();
  for (let i = 0; i < 10; i++) { try { await fsp.rm(e.profile, { recursive: true, force: true }); break; } catch { await sleep(500); } }
}

// ---------------------------------------------------------------- CDP client (one browser WebSocket, flattened sessions)
class Cdp {
  constructor(url) { this.url = url; this.id = 0; this.pending = new Map(); this.handlers = new Set(); }
  open() {
    return new Promise((res, rej) => {
      this.ws = new WebSocket(this.url);
      this.ws.onopen = () => res();
      this.ws.onerror = () => rej(new Error("CDP WebSocket error"));
      this.ws.onclose = () => { for (const p of this.pending.values()) p.rej(new Error("CDP connection closed")); this.pending.clear(); };
      this.ws.onmessage = (ev) => {
        const m = JSON.parse(ev.data);
        if (m.id !== undefined) {
          const p = this.pending.get(m.id); if (!p) return;
          this.pending.delete(m.id); clearTimeout(p.timer);
          if (m.error) p.rej(new Error(`${p.method}: ${m.error.message}`)); else p.res(m.result);
        } else for (const h of this.handlers) h(m);
      };
    });
  }
  send(method, params = {}, sessionId, timeoutMs = 60000) {
    const id = ++this.id, msg = { id, method, params };
    if (sessionId) msg.sessionId = sessionId;
    return new Promise((res, rej) => {
      const timer = setTimeout(() => { this.pending.delete(id); rej(new Error(`${method}: no answer in ${timeoutMs} ms`)); }, timeoutMs);
      this.pending.set(id, { res, rej, method, timer });
      this.ws.send(JSON.stringify(msg));
    });
  }
  on(h) { this.handlers.add(h); return () => this.handlers.delete(h); }
  close() { try { this.ws.close(); } catch { } }
}

async function newPage(cdp) {
  const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await cdp.send("Target.attachToTarget", { targetId, flatten: true });
  return { targetId, sessionId, send: (m, p, to) => cdp.send(m, p, sessionId, to), close: () => cdp.send("Target.closeTarget", { targetId }).catch(() => { }) };
}

// ---------------------------------------------------------------- image analysis in Node: a small PNG decoder (8-bit, non-interlaced, as CDP writes)
function decodePng(b64) {
  const buf = Buffer.from(b64, "base64");
  if (buf.readUInt32BE(0) !== 0x89504e47) throw new Error("not a PNG");
  let o = 8, w = 0, h = 0, depth = 0, ctype = 0, inter = 0; const idat = [];
  while (o < buf.length) {
    const len = buf.readUInt32BE(o), type = buf.toString("ascii", o + 4, o + 8), d = buf.subarray(o + 8, o + 8 + len);
    if (type === "IHDR") { w = d.readUInt32BE(0); h = d.readUInt32BE(4); depth = d[8]; ctype = d[9]; inter = d[12]; }
    else if (type === "IDAT") idat.push(d);
    else if (type === "IEND") break;
    o += 12 + len;
  }
  const ch = { 0: 1, 2: 3, 4: 2, 6: 4 }[ctype];
  if (depth !== 8 || inter !== 0 || !ch) throw new Error(`PNG format not handled (depth ${depth}, colour type ${ctype}, interlace ${inter})`);
  const raw = zlib.inflateSync(Buffer.concat(idat)), stride = w * ch, px = Buffer.alloc(w * h * 4);
  let prev = Buffer.alloc(stride), cur = Buffer.alloc(stride);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)], line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let i = 0; i < stride; i++) {
      const a = i >= ch ? cur[i - ch] : 0, b = prev[i], c = i >= ch ? prev[i - ch] : 0;
      let v = line[i];
      if (f === 1) v += a; else if (f === 2) v += b; else if (f === 3) v += (a + b) >> 1;
      else if (f === 4) { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      cur[i] = v & 255;
    }
    for (let x = 0; x < w; x++) {
      const s = x * ch, d = (y * w + x) * 4;
      if (ch >= 3) { px[d] = cur[s]; px[d + 1] = cur[s + 1]; px[d + 2] = cur[s + 2]; } else { px[d] = px[d + 1] = px[d + 2] = cur[s]; }
      px[d + 3] = 255;
    }
    [prev, cur] = [cur, prev];
  }
  return { w, h, px };
}
// colours: distinct RGB values in a sample (capped at 4096); diff: % of pixels with a channel differing by more than 24 (as gui-audit.ps1 Compare-Png)
function analyse(a, b = null) {
  const A = decodePng(a), d = A.px, colours = new Set();
  for (let i = 0; i < d.length; i += 4 * 7) { colours.add((d[i] << 16) | (d[i + 1] << 8) | d[i + 2]); if (colours.size > 4096) break; }
  let diff = null;
  if (b) {
    const B = decodePng(b), e = B.px;
    if (B.w !== A.w || B.h !== A.h) diff = 100;
    else { let n = 0; for (let i = 0; i < d.length; i += 4) if (Math.abs(d[i] - e[i]) > 24 || Math.abs(d[i + 1] - e[i + 1]) > 24 || Math.abs(d[i + 2] - e[i + 2]) > 24) n++; diff = 100 * n / (A.w * A.h); }
  }
  return { w: A.w, h: A.h, colours: colours.size, diff };
}
// ---------------------------------------------------------------- finding clickable items on the canvas (menu rows, ribbon buttons)
// eframe 0.38 on the web has no accessibility tree, so items are found in a screenshot of the region where they are drawn: a pixel is "ink"
// when a channel differs from the region's background colour (the most frequent colour of the region) by more than `ink`. A menu's rows are the
// horizontal bands of ink (separators are lower-contrast lines and fall under the threshold); ribbon buttons are found by splitting the region
// into columns of ink first (gaps of `colGap` px, 10 by default: a row button's icon and label stay one column), then each column into bands: a band taller than `bigIcon` px is a large button's icon (the
// band below it, its label, belongs to the same button), any other band is one row button.
function inkMask(b64, ink) {
  const A = decodePng(b64), d = A.px, n = A.w * A.h, count = new Map();
  for (let i = 0; i < n * 4; i += 4 * 3) { const k = (d[i] << 16) | (d[i + 1] << 8) | d[i + 2]; count.set(k, (count.get(k) || 0) + 1); }
  let bg = 0, best = -1; for (const [k, c] of count) if (c > best) { best = c; bg = k; }
  const br = bg >> 16, bgc = (bg >> 8) & 255, bb = bg & 255, m = new Uint8Array(n);
  for (let p = 0, i = 0; p < n; p++, i += 4) m[p] = Math.abs(d[i] - br) > ink || Math.abs(d[i + 1] - bgc) > ink || Math.abs(d[i + 2] - bb) > ink ? 1 : 0;
  return { w: A.w, h: A.h, m, bg: [br, bgc, bb] };
}
function bands(prof, minInk, maxGap) {
  const out = []; let s = -1, last = -1;
  for (let i = 0; i < prof.length; i++) {
    if (prof[i] >= minInk) { if (s < 0) s = i; last = i; }
    else if (s >= 0 && i - last > maxGap) { out.push([s, last]); s = -1; }
  }
  if (s >= 0) out.push([s, last]);
  return out;
}
// rows of a menu: [{ y (centre, region px), x (first ink, region px), h }]
function findRows(b64, o = {}) {
  const k = inkMask(b64, o.ink ?? 60), prof = new Array(k.h).fill(0), first = new Array(k.h).fill(k.w);
  for (let y = 0; y < k.h; y++) for (let x = 0; x < k.w; x++) if (k.m[y * k.w + x]) { prof[y]++; if (x < first[y]) first[y] = x; }
  return bands(prof, o.minInk ?? 2, o.rowGap ?? 3).filter(([a, b]) => b - a + 1 >= (o.minH ?? 6))
    .map(([a, b]) => ({ y: Math.round((a + b) / 2), h: b - a + 1, x: Math.min(...first.slice(a, b + 1)) }));
}
// the box of the pixels that changed between two screenshots of the same region (a menu that opened): [x, y, w, h] in region px, or null
function changedBox(b64a, b64b, thr = 24) {
  const A = decodePng(b64a), B = decodePng(b64b);
  if (A.w !== B.w || A.h !== B.h) return null;
  // the popup is the block of rows and columns where many pixels changed; a neighbour's shadow, a highlighted row of the parent menu or a
  // caret blink change only a few pixels per row or column and are left out (rows/columns under 30 % of the busiest one)
  const rows = new Array(A.h).fill(0), cols = new Array(A.w).fill(0);
  for (let y = 0; y < A.h; y++) for (let x = 0; x < A.w; x++) {
    const i = (y * A.w + x) * 4;
    if (Math.abs(A.px[i] - B.px[i]) > thr || Math.abs(A.px[i + 1] - B.px[i + 1]) > thr || Math.abs(A.px[i + 2] - B.px[i + 2]) > thr) { rows[y]++; cols[x]++; }
  }
  const span = (v, f) => { const m = Math.max(...v); if (!m) return null; const k = v.map((c) => c >= f * m); return [k.indexOf(true), k.lastIndexOf(true)]; };
  const ry = span(rows, 0.1), rx = span(cols, 0.3);
  if (!ry || !rx) return null;
  return [rx[0], ry[0], rx[1] - rx[0] + 1, ry[1] - ry[0] + 1];
}
// the inside of a menu popup that opened beside its parent row: on the parent row's line `seedY` (region px) the first pixel from the left that
// changed is the popup's left edge; a few px in is its padding, of the popup's fill colour; from there the fill runs up and down to the inside
// of the top and bottom border, and along the top padding line to the right border. [x, y, w, h] in region px, or null.
function popupBox(b64a, b64b, seedY, thr = 24) {
  const A = decodePng(b64a), B = decodePng(b64b), w = B.w, h = B.h;
  if (A.w !== w || A.h !== h || seedY < 0 || seedY >= h) return null;
  const px = (I, x, y) => { const i = (y * w + x) * 4; return [I.px[i], I.px[i + 1], I.px[i + 2]]; };
  const near = (a, b, t) => Math.abs(a[0] - b[0]) <= t && Math.abs(a[1] - b[1]) <= t && Math.abs(a[2] - b[2]) <= t;
  let x0 = -1;
  for (let x = 0; x < w; x++) if (!near(px(A, x, seedY), px(B, x, seedY), 6)) { x0 = x; break; }
  if (x0 < 0) return null;
  // the border and shadow are 1-3 px: the first run of 3 equal pixels is the padding
  // candidates from the left: a flat stretch of a neighbour's shadow may come first; the first that encloses a box of fill is taken
  for (let xi = x0; xi + 3 < w && xi - x0 <= 60; xi++) {
    // the fill may equal the colour behind (then it did not change), but the popup's border above and below it is new: checked with a low
    // threshold (a border differs from the fill by ~10 per channel in the dark theme)
    if (!(near(px(B, xi, seedY), px(B, xi + 1, seedY), 2) && near(px(B, xi, seedY), px(B, xi + 2, seedY), 2))) continue;
    const fill = px(B, xi, seedY), xs = xi + 1;
    let y0 = seedY; while (y0 > 0 && near(px(B, xs, y0 - 1), fill, 6)) y0--;
    let y1 = seedY; while (y1 < h - 1 && near(px(B, xs, y1 + 1), fill, 6)) y1++;
    let x1 = xs; while (x1 < w - 1 && near(px(B, x1 + 1, y0 + 1), fill, 6)) x1++;
    const newEdge = (y) => y >= 0 && y < h && !near(px(A, xs, y), px(B, xs, y), 6);
    if (y1 - y0 >= 14 && x1 - xi >= 40 && (newEdge(y0 - 1) || newEdge(y1 + 1))) return [xi, y0, x1 - xi + 1, y1 - y0 + 1];
  }
  return null;
}
// buttons of a ribbon: [{ x, y (click point, region px), w, h, big }]
function findButtons(b64, o = {}) {
  const k = inkMask(b64, o.ink ?? 50), colProf = new Array(k.w).fill(0);
  for (let y = 0; y < k.h; y++) for (let x = 0; x < k.w; x++) if (k.m[y * k.w + x]) colProf[x]++;
  const out = [];
  for (const [x0, x1] of bands(colProf, 1, o.colGap ?? 10)) {
    if (x1 - x0 + 1 < (o.minW ?? 6)) continue;                        // group dividers (thin vertical lines)
    const prof = new Array(k.h).fill(0);
    for (let y = 0; y < k.h; y++) for (let x = x0; x <= x1; x++) if (k.m[y * k.w + x]) prof[y]++;
    const bs = bands(prof, 1, o.rowGap ?? 2).filter(([a, b]) => b - a + 1 >= 4);
    for (let i = 0; i < bs.length; i++) {
      const [a, b] = bs[i], big = b - a + 1 > (o.bigIcon ?? 16);
      let rx0 = k.w, rx1 = 0;
      for (let y = a; y <= b; y++) for (let x = x0; x <= x1; x++) if (k.m[y * k.w + x]) { if (x < rx0) rx0 = x; if (x > rx1) rx1 = x; }
      out.push({ x: big ? Math.round((rx0 + rx1) / 2) : Math.min(rx0 + 6, rx1), y: Math.round((a + b) / 2), w: rx1 - rx0 + 1, h: b - a + 1, big });
      if (big && i + 1 < bs.length && bs[i + 1][0] - b < 20) i++;    // its label
    }
  }
  return out;
}

// ---------------------------------------------------------------- a small zip reader (stored and deflated entries, no Zip64), for downloads
function readZip(buf) {
  let e = buf.length - 22;
  while (e >= 0 && buf.readUInt32LE(e) !== 0x06054b50) e--;
  if (e < 0) throw new Error("not a zip (no end of central directory)");
  const n = buf.readUInt16LE(e + 10), cdOff = buf.readUInt32LE(e + 16), out = [];
  let o = cdOff;
  for (let i = 0; i < n; i++) {
    if (buf.readUInt32LE(o) !== 0x02014b50) throw new Error(`bad central directory entry ${i}`);
    const method = buf.readUInt16LE(o + 10), csize = buf.readUInt32LE(o + 20), size = buf.readUInt32LE(o + 24), crc = buf.readUInt32LE(o + 16);
    const nl = buf.readUInt16LE(o + 28), xl = buf.readUInt16LE(o + 30), cl = buf.readUInt16LE(o + 32), lho = buf.readUInt32LE(o + 42);
    const name = buf.toString("utf8", o + 46, o + 46 + nl);
    const lnl = buf.readUInt16LE(lho + 26), lxl = buf.readUInt16LE(lho + 28), data = buf.subarray(lho + 30 + lnl + lxl, lho + 30 + lnl + lxl + csize);
    const bytes = method === 0 ? Buffer.from(data) : method === 8 ? zlib.inflateRawSync(data) : null;
    if (!bytes) throw new Error(`${name}: compression method ${method} not handled`);
    if (bytes.length !== size) throw new Error(`${name}: ${bytes.length} bytes, the directory says ${size}`);
    if (zlib.crc32 && (zlib.crc32(bytes) >>> 0) !== crc) throw new Error(`${name}: CRC-32 differs`);
    out.push({ name, bytes, method });
    o += 46 + nl + xl + cl;
  }
  return out;
}
// checks a project archive against core/src/archive.rs: one top folder, ARCHIVE-MANIFEST.txt with "size<TAB>sha256<TAB>path" for every other
// entry (sizes and SHA-256 equal), no build/ folder, no generated files (.vcd .fst .vvp .zip .tmp), runs/ only when the manifest says included
async function checkArchive(buf) {
  const { createHash } = await import("node:crypto");
  const ents = readZip(buf), problems = [];
  const tops = new Set(ents.map((x) => x.name.split("/")[0]));
  if (tops.size !== 1) problems.push(`entries under ${tops.size} top folders (${[...tops].join(", ")}), archive.rs writes one`);
  const base = [...tops][0];
  const man = ents.find((x) => x.name === `${base}/ARCHIVE-MANIFEST.txt`);
  if (!man) problems.push("no ARCHIVE-MANIFEST.txt");
  const text = man ? man.bytes.toString("utf8") : "";
  if (man && !text.startsWith("SIMILERA project archive\n")) problems.push("the manifest does not start with 'SIMILERA project archive'");
  const listed = new Map();
  for (const l of text.split("\n")) { const m = l.match(/^(\d+)\t([0-9a-f]{64})\t(.+)$/); if (m) listed.set(m[3], { size: Number(m[1]), sha: m[2] }); }
  const runs = /run folders: included/.test(text);
  for (const x of ents) {
    if (x === man) continue;
    const rel = x.name.slice(base.length + 1);
    if (x.name.endsWith("/")) continue;
    if (/^build\//i.test(rel)) problems.push(`${rel}: build/ is left out by archive.rs`);
    if (/^runs\//i.test(rel) && !runs) problems.push(`${rel}: runs/ present but the manifest says not included`);
    if (/\.(vcd|fst|vvp|zip|tmp)$/i.test(rel)) problems.push(`${rel}: a generated file`);
    const l = listed.get(rel);
    if (!l) { problems.push(`${rel}: not in the manifest`); continue; }
    const sha = createHash("sha256").update(x.bytes).digest("hex");
    if (l.size !== x.bytes.length || l.sha !== sha) problems.push(`${rel}: size or SHA-256 differs from the manifest`);
    listed.delete(rel);
  }
  for (const k of listed.keys()) problems.push(`${k}: in the manifest, not in the zip`);
  return { base, entries: ents.length, files: ents.filter((x) => !x.name.endsWith("/") && x !== man).map((x) => x.name.slice(base.length + 1)), runs, problems };
}

// ---------------------------------------------------------------- input
const KEYS = { Escape: 27, Enter: 13, Tab: 9, Backspace: 8, Delete: 46, Space: 32, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40,
  Home: 36, End: 35, PageUp: 33, PageDown: 34, F1: 112, F2: 113, F3: 114, F4: 115, F5: 116, F6: 117, F7: 118, F8: 119, F9: 120, F10: 121, F11: 122, F12: 123 };
function keyInfo(k) {
  if (KEYS[k] !== undefined) return { key: k === "Space" ? " " : k, code: k, vk: KEYS[k], text: k === "Enter" ? "\r" : k === "Space" ? " " : "" };
  if (k === "/") return { key: k, code: "Slash", vk: 191, text: k };
  if (k.length === 1) {
    const up = k.toUpperCase(), isLetter = /[A-Z]/.test(up), isDigit = /[0-9]/.test(k);
    return { key: k, code: isLetter ? `Key${up}` : isDigit ? `Digit${k}` : "", vk: isLetter || isDigit ? up.charCodeAt(0) : 0, text: k };
  }
  throw new Error(`unknown key ${k}`);
}
const MODS = { alt: 1, ctrl: 2, meta: 4, shift: 8 };

async function doStep(page, step) {
  const mouse = (type, x, y, extra = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, ...extra });
  if (step.click) {
    const [x, y] = step.click, button = step.button || "left", buttons = { left: 1, right: 2, middle: 4 }[button];
    await mouse("mouseMoved", x - 1, y - 1); await sleep(50); await mouse("mouseMoved", x, y); await sleep(80);
    for (let i = 1; i <= (step.count || 1); i++) {
      await mouse("mousePressed", x, y, { button, buttons, clickCount: i }); await sleep(60);
      await mouse("mouseReleased", x, y, { button, buttons: 0, clickCount: i }); await sleep(60);
    }
  } else if (step.move) {
    await mouse("mouseMoved", step.move[0], step.move[1]);
  } else if (step.drag) {
    const [x1, y1, x2, y2] = step.drag, n = 10;
    await mouse("mouseMoved", x1, y1); await sleep(50);
    await mouse("mousePressed", x1, y1, { button: "left", buttons: 1, clickCount: 1 });
    for (let i = 1; i <= n; i++) { await sleep(30); await mouse("mouseMoved", x1 + (x2 - x1) * i / n, y1 + (y2 - y1) * i / n, { button: "left", buttons: 1 }); }
    await mouse("mouseReleased", x2, y2, { button: "left", buttons: 0, clickCount: 1 });
  } else if (step.scroll) {
    const [x, y, dy] = step.scroll;
    await mouse("mouseMoved", x, y); await sleep(300);              // egui scrolls the area under the pointer: hover first, for some frames
    await mouse("mouseWheel", x, y, { deltaX: 0, deltaY: dy }); await sleep(300);
  } else if (step.tap) {
    const [x, y] = step.tap;
    await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y, id: 1, radiusX: 4, radiusY: 4, force: 1 }] }); await sleep(90);
    await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  } else if (step.key) {
    const k = keyInfo(step.key), modifiers = (step.modifiers || []).reduce((m, s) => m | (MODS[s] || 0), 0);
    const text = modifiers & (MODS.ctrl | MODS.alt | MODS.meta) ? "" : k.text;
    await page.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key: k.key, code: k.code, windowsVirtualKeyCode: k.vk, nativeVirtualKeyCode: k.vk, modifiers, text, unmodifiedText: text });
    await sleep(40);
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k.key, code: k.code, windowsVirtualKeyCode: k.vk, nativeVirtualKeyCode: k.vk, modifiers });
  } else if (step.type !== undefined) {
    for (const ch of String(step.type)) {
      const k = keyInfo(ch);
      await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: k.key, code: k.code, windowsVirtualKeyCode: k.vk, text: ch, unmodifiedText: ch });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k.key, code: k.code, windowsVirtualKeyCode: k.vk });
      await sleep(25);
    }
  } else if (step.wait !== undefined) {
    await sleep(step.wait);
  } else if (!step.screenshot && !step.expectNoError) {
    throw new Error(`unknown step ${JSON.stringify(step)}`);
  }
}

function stepText(s) {
  if (s.click) return `click ${s.click.join(",")}${s.button && s.button !== "left" ? " " + s.button : ""}${s.count > 1 ? " x" + s.count : ""}`;
  if (s.tap) return `tap ${s.tap.join(",")}`;
  if (s.move) return `move ${s.move.join(",")}`;
  if (s.drag) return `drag ${s.drag.join(",")}`;
  if (s.scroll) return `scroll ${s.scroll.join(",")}`;
  if (s.key) return `key ${(s.modifiers || []).map((m) => m + "+").join("")}${s.key}`;
  if (s.type !== undefined) return `type "${s.type}"`;
  if (s.wait !== undefined) return `wait ${s.wait} ms`;
  if (s.screenshot && s.region) return `screenshot ${s.screenshot} region ${s.region.join(",")}${s.expectChange === true ? " (expect change)" : ""}${s.like ? ` (like ${s.like})` : ""}${s.unlike ? ` (unlike ${s.unlike})` : ""}`;
  if (s.screenshot) return `screenshot ${s.screenshot}${s.expectChange === true ? " (expect change)" : s.expectChange === false ? " (expect no change)" : ""}${s.like ? ` (like ${s.like})` : ""}`;
  if (s.expectNoError) return "expect no error";
  if (s.reload) return "reload";
  if (s.expectFlow !== undefined) return `expect Worker reply /${s.expectFlow}/`;
  if (s.expectInfo !== undefined) return `expect fast engine info /${s.expectInfo}/`;
  if (s.expectLive !== undefined) return `expect ${s.expectLive} live VCD pieces`;
  if (s.expectStore !== undefined) return `expect IndexedDB record /${s.expectStore}/${s.contains ? " containing /" + s.contains + "/" : ""}`;
  if (s.seedFiles !== undefined) return `seed IndexedDB with ${s.seedFiles} as ${s.to}`;
  if (s.fileChooser !== undefined) return `answer the file picker with ${s.fileChooser}`;
  if (s.expectDownload !== undefined) return `expect a download /${s.expectDownload}/${s.archive ? " (checked as a project archive)" : ""}`;
  if (s.alive !== undefined) return `page responds (a frame within ${s.alive || 3000} ms)`;
  if (s.sweep !== undefined) return `sweep ${s.sweep}: click every item once`;
  if (s.eval !== undefined) return `evaluate ${s.label || s.eval.slice(0, 60)}${s.expect ? ` (expect /${s.expect}/)` : ""}`;
  return JSON.stringify(s);
}

// ---------------------------------------------------------------- one viewport
const READY_PROBE = `(() => {
  window.__wt = { ready: 0 };
  const hook = () => { const s = document.getElementById('similera_status'); if (!s) return;
    const chk = () => { if (!window.__wt.ready && s.style.display === 'none') window.__wt.ready = performance.now(); };
    new MutationObserver(chk).observe(s, { attributes: true, childList: true, characterData: true, subtree: true }); chk(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hook); else hook();
  // test instrumentation: records the simulation Worker's replies ("done"/"error" messages of flow-worker.js) for expectFlow steps;
  // the app's own onmessage handler is untouched (this adds a second listener)
  window.__wtFlow = []; window.__wtRuns = 0; window.__wtEnded = 0;
  window.__wtLive = { pieces: 0, bytes: 0, last: 0, info: [] };
  const W = window.Worker;
  if (W) window.Worker = class extends W { constructor(u, o) { super(u, o); this.addEventListener('message', (ev) => { const m = ev.data;
    if (m && m.type === 'live') { window.__wtLive.pieces++; window.__wtLive.bytes += m.chunk ? m.chunk.byteLength : 0; window.__wtLive.last = performance.now(); }
    if (m && m.type === 'info') window.__wtLive.info.push(String(m.text));
    if (m && (m.type === 'done' || m.type === 'error')) { window.__wtEnded++; let s = typeof m.resp === 'string' ? m.resp : JSON.stringify(m.resp !== undefined ? m.resp : m.error);
      window.__wtFlow.push({ type: m.type, at: performance.now(), ms: m.ms, resp: String(s).slice(0, 200000) }); } }); }
    postMessage(m, t) { if (m && m.type === 'run') window.__wtRuns++; return super.postMessage(m, t); }
    terminate() { window.__wtTerminated = (window.__wtTerminated || 0) + 1; return super.terminate(); } };
  // a test hook for the storage-failure check: with localStorage key "wt-fail-idb" set before the load, indexedDB.open fails
  try { if (localStorage.getItem('wt-fail-idb')) { const f = () => { throw new DOMException('IndexedDB disabled by web-test (storage failure check)', 'UnknownError'); };
    Object.defineProperty(IDBFactory.prototype, 'open', { value: f, configurable: true }); } } catch (e) { }
})();`;

// Does the page still draw? A requestAnimationFrame callback must run within `ms` (a wasm loop that never returns blocks it; so does a hung
// Runtime.evaluate, which then times out).
async function alive(page, ms = 3000) {
  const t0 = t();
  try {
    const e = await page.send("Runtime.evaluate", { awaitPromise: true, returnByValue: true, expression: `new Promise((ok) => { const t = setTimeout(() => ok(false), ${ms}); requestAnimationFrame(() => { clearTimeout(t); ok(true); }); })` }, ms + 4000);
    const v = e.result && e.result.value;
    return v ? { ok: true, ms: Math.round(t() - t0) } : { ok: false, why: `no animation frame in ${ms} ms` };
  } catch (e) { return { ok: false, why: e.message }; }
}

// ---------------------------------------------------------------- sweep: click every item of a menu or a ribbon tab once
// { "sweep": "<label>", "kind": "rows"|"buttons", "open": [steps that show the items], "region": [x,y,w,h] (where the items are drawn, CSS px),
//   "names": [the item labels in drawing order, as in gui/src/main.rs; only used to name the items and to notice a changed layout],
//   "sub": { "<name>": { "region": [...], "names": [...] } } (a nested menu: its row is hovered, then its own rows are swept),
//   "skip": ["<name>"] (found but not clicked), "settle": ms after the click (1500), "runTimeout": ms (120000), "detect": {findRows/findButtons options},
//   "reset": "fresh" (default: about:blank, this origin's storage cleared, the page loaded again: every item starts from the first-start state)
//            | "reload" | "none" }
// For each item: reset, the "open" steps, a click on the item, "settle" ms; when the click started a simulation run (the Worker probe counts the
// run requests), the harness waits for its answer up to "runTimeout"; a screenshot; Escape twice (closes a menu, a popup and the topmost window:
// main.rs esc_top); the page must still draw a frame (`alive`); new page tabs are recorded and closed. An item misbehaves when it raised a console
// error, an exception or a panic, when the page stopped drawing, or when its run did not end. The found items and what each did go to
// results.json ("sweeps") and to sweep-<label>.json in the results folder: that file is the generated list of items and coordinates.
async function sweep(page, s, row, fail, ctx) {
  const { r, url, opt, outDir, waitReady, vp, log } = ctx;
  const origin = new URL(url).origin, kind = s.kind || "rows";
  const fresh = async () => {
    const how = s.reset || "fresh";
    if (how === "none") return;
    for (const c of r.choosers) c.used = true;
    if (how === "fresh") {
      await page.send("Page.navigate", { url: "about:blank" }); await sleep(300);
      await page.send("Storage.clearDataForOrigin", { origin, storageTypes: "indexeddb,local_storage,cache_storage,service_workers" }).catch(() => { });
      const t0 = t(); await page.send("Page.navigate", { url }); await waitReady(t0);
    } else { const t0 = t(); await page.send("Page.reload", { ignoreCache: true }); await waitReady(t0); }
    await sleep(s.loadSettle ?? 1200);
  };
  const shot = async (region) => {
    const [x, y, w, h] = region;
    return (await page.send("Page.captureScreenshot", { format: "png", clip: { x, y, width: w, height: h, scale: 1 } })).data;
  };
  const detect = async (region, k) => {
    const b64 = await shot(region);
    const found = k === "buttons" ? findButtons(b64, s.detect) : findRows(b64, s.detect);
    return found.map((f) => ({ ...f, cx: region[0] + f.x + (k === "buttons" ? 0 : 12), cy: region[1] + f.y }));
  };
  const counters = async () => (await page.send("Runtime.evaluate", { returnByValue: true, expression: "({ runs: window.__wtRuns || 0, ended: window.__wtEnded || 0, live: (window.__wtLive && window.__wtLive.pieces) || 0 })" })).result.value;
  const label = String(s.sweep).replace(/[^A-Za-z0-9]+/g, "-").replace(/^-|-$/g, "").toLowerCase();
  const list = { sweep: s.sweep, kind, region: s.region, generated: new Date().toISOString(), viewport: `${vp.width}x${vp.height}`, items: [] };
  const bad = [];

  // 1. the list: open once and find the items (and the nested menus' items). For a menu ("rows") the items are looked for only inside the box
  // of pixels that changed when it opened (the popup), so "region" may be generous and the window behind it does not count.
  // seedY (CSS px): the line of the parent row, where the popup's first row is drawn (popupBox); without it, the box of changed pixels
  const popup = async (region, show, seedY) => {
    const before = await shot(region);
    await show(); await sleep(450);
    const after = await shot(region);
    if (s.debug) { const n = `sweep-${label}-${Math.round(region[0])}-${Math.round(seedY ?? 0)}`; await fsp.writeFile(path.join(outDir, `${n}-before.png`), Buffer.from(before, "base64")); await fsp.writeFile(path.join(outDir, `${n}-after.png`), Buffer.from(after, "base64")); }
    const pb = seedY !== undefined ? popupBox(before, after, Math.round(seedY - region[1])) : null;
    if (pb) return [region[0] + pb[0], region[1] + pb[1], pb[2], pb[3]];
    const b = changedBox(before, after);
    if (!b) return null;
    const inset = s.inset ?? 4;
    return [region[0] + b[0] + inset, region[1] + b[1] + inset, Math.max(1, b[2] - 2 * inset), Math.max(1, b[3] - 2 * inset)];
  };
  await fresh();
  let box = s.region;
  const lastMove = [...(s.open || [])].reverse().find((x) => x.move);
  if (kind === "rows") box = await popup(s.region, async () => { for (const st of s.open || []) await doStep(page, st); }, s.seedY ?? (lastMove ? lastMove.move[1] : undefined));
  else { for (const st of s.open || []) await doStep(page, st); await sleep(400); }
  if (!box) { fail("nothing opened in the region"); return; }
  list.box = box;
  const items = (await detect(box, kind)).map((f, i) => ({ path: [i], name: (s.names || [])[i] ?? `#${i + 1}`, ...f }));
  if (s.names && items.length !== s.names.length) fail(`found ${items.length} items, the scenario names ${s.names.length}: the layout changed (look at sweep-${label}-found.png)`);
  await fsp.writeFile(path.join(outDir, `sweep-${label}-found.png`), Buffer.from(await shot(box), "base64"));
  const all = [];
  for (const it of items) {
    const sub = s.sub && s.sub[it.name];
    if (!sub) { all.push(it); continue; }
    await fresh(); for (const st of s.open || []) await doStep(page, st); await sleep(400);
    // the nested menu opens right of this one
    const right = box[0] + box[2] + (s.inset ?? 4);
    const sb = await popup(sub.region || [right, 30, vp.width - right, vp.height - 40], async () => { await doStep(page, { move: [it.cx, it.cy] }); }, it.cy);
    const subs = sb ? (await detect(sb, "rows")).map((f, j) => ({ path: [it.path[0], j], name: `${it.name} > ${(sub.names || [])[j] ?? `#${j + 1}`}`, parent: it, ...f })) : [];
    if (sub.names && subs.length !== sub.names.length) fail(`${it.name}: found ${subs.length} items, the scenario names ${sub.names.length}`);
    if (sb) await fsp.writeFile(path.join(outDir, `sweep-${label}-${it.path[0] + 1}-found.png`), Buffer.from(await shot(sb), "base64"));
    if (!subs.length) all.push({ ...it, note: "nested menu with no items (or disabled): the row itself is clicked" });
    all.push(...subs);
  }

  // 2. each item once (tabs open before the sweep, e.g. the browser's first about:blank, are not the items' doing)
  const before = new Set((await ctx.cdp.send("Target.getTargets")).targetInfos.map((x) => x.targetId));
  for (const it of all) {
    const rec = { name: it.name, x: it.cx, y: it.cy, big: it.big || undefined, result: "ok", notes: [] };
    list.items.push(rec);
    if (s.detectOnly || (s.skip || []).includes(it.name)) { rec.result = "skipped"; continue; }
    const errs0 = r.errors.length, ch0 = r.choosers.length;
    try {
      await fresh();
      for (const st of s.open || []) await doStep(page, st);
      if (it.parent) { await doStep(page, { move: [it.parent.cx, it.parent.cy] }); await sleep(500); await doStep(page, { move: [it.cx - 6, it.parent.cy] }); await sleep(150); }
      const c0 = await counters();
      await doStep(page, { click: [it.cx, it.cy] });
      await sleep(s.settle ?? 1500);
      let c1 = await counters();
      if (c1.runs > c0.runs) {
        const deadline = t() + (s.runTimeout ?? 120000);
        while (c1.ended < c1.runs && t() < deadline) { await sleep(500); c1 = await counters(); }
        if (c1.ended >= c1.runs) rec.notes.push(`started ${c1.runs - c0.runs} simulation run(s), answered`);
        else if (c1.live > c0.live) rec.notes.push(`started a live run (${c1.live - c0.live} waveform pieces streamed in ${(s.runTimeout ?? 120000) / 1000} s); it runs until Stop, ended by the next fresh start`);
        else { rec.notes.push(`a simulation run did not end in ${(s.runTimeout ?? 120000) / 1000} s`); rec.result = "FAIL"; }
        await sleep(800);
      }
      const file = `sweep-${label}-${String(list.items.length).padStart(2, "0")}.jpg`;
      const cap = await page.send("Page.captureScreenshot", { format: "jpeg", quality: 55, clip: { x: 0, y: 0, width: vp.width, height: vp.height, scale: 1 } });
      await fsp.writeFile(path.join(outDir, file), Buffer.from(cap.data, "base64"));
      rec.shot = file;
      if (r.choosers.length > ch0) rec.notes.push("opened the browser's file picker (intercepted, not answered)");
      const dl = ctx.downloads.filter((d) => !d.seen && d.at >= 0); for (const d of dl) { d.seen = true; rec.notes.push(`download ${d.name} (${d.state})`); }
      await doStep(page, { key: "Escape" }); await sleep(150); await doStep(page, { key: "Escape" }); await sleep(250);
      const a = await alive(page, 3000);
      if (!a.ok) { rec.result = "FAIL"; rec.notes.push(`page not responding: ${a.why}`); }
      // new tabs: recorded and closed; the browser's own pages (edge://, e.g. the downloads panel a download opens) are closed without a note
      const tg = (await ctx.cdp.send("Target.getTargets")).targetInfos.filter((x) => x.type === "page" && x.targetId !== page.targetId && !before.has(x.targetId));
      for (const x of tg) { if (!/^(edge|chrome):/.test(x.url)) rec.notes.push(`opened a new tab: ${x.url}`); await ctx.cdp.send("Target.closeTarget", { targetId: x.targetId }).catch(() => { }); }
      if (tg.length) await page.send("Page.bringToFront").catch(() => { });
    } catch (e) { rec.result = "FAIL"; rec.notes.push(`harness: ${e.message}`); }
    if (r.errors.length > errs0) { rec.result = "FAIL"; rec.notes.push(...r.errors.slice(errs0).map((x) => `${x.kind}/${x.level}: ${x.text.slice(0, 200)}`)); }
    if (rec.result !== "ok") bad.push(rec);
    log(`    ${s.sweep} ${list.items.length}/${all.length} ${it.name} @${it.cx},${it.cy}: ${rec.result}${rec.notes.length ? " (" + rec.notes.join("; ") + ")" : ""}`);
  }
  r.sweeps.push(list);
  await fsp.writeFile(path.join(outDir, `sweep-${label}.json`), JSON.stringify(list, null, 1));
  // errors inside the sweep are counted per item: they are not also new errors of this step
  row.sweptErrors = true;
  row.detail = `${list.items.length} items (${list.items.filter((x) => x.result === "ok").length} ok, ${list.items.filter((x) => x.result === "skipped").length} skipped, ${bad.length} misbehaved${bad.length ? ": " + bad.map((b) => b.name).join(", ") : ""}); list in sweep-${label}.json`;
  if (bad.length) fail(`${bad.length} item(s) misbehaved`);
}

async function runViewport(ctx, vp) {
  const { cdp, url, opt, outDir, allow, log } = ctx;
  const r = { name: vp.name, width: vp.width, height: vp.height, dsf: vp.emulate === false ? `browser (${opt.forceDsf || 1})` : vp.dsf === 0 ? `browser (${opt.forceDsf || 1})` : (vp.dsf ?? 1), mobile: !!vp.mobile, touch: !!vp.touch,
    console: [], errors: [], network: [], steps: [], shots: [], metrics: {}, ok: true, choosers: [], sweeps: [] };
  const page = await newPage(cdp);
  const reqs = new Map();
  const isAllowed = (text) => allow.some((re) => re.test(text));
  const addMsg = (kind, level, text, extra = "") => {
    const line = { at: Math.round(t() - r.t0 || 0), kind, level, text: String(text), extra };
    r.console.push(line);
    const bad = PANIC_RE.test(line.text) || ((level === "error" || kind === "exception" || kind === "crash") && !isAllowed(line.text));
    if (bad) { r.errors.push(line); r.ok = false; }
  };
  const off = cdp.on((m) => {
    if (m.sessionId !== page.sessionId) return;
    const p = m.params || {};
    switch (m.method) {
      case "Runtime.consoleAPICalled": {
        const text = (p.args || []).map((a) => a.value !== undefined ? (typeof a.value === "string" ? a.value : JSON.stringify(a.value)) : (a.description || a.type)).join(" ");
        addMsg("console", p.type === "error" || p.type === "assert" ? "error" : p.type === "warning" ? "warning" : p.type, text); break;
      }
      case "Runtime.exceptionThrown": {
        const d = p.exceptionDetails || {};
        addMsg("exception", "error", (d.exception && d.exception.description) || d.text, d.url ? `${d.url}:${d.lineNumber}` : ""); break;
      }
      case "Log.entryAdded": addMsg("log", /\/favicon\.ico$/.test(p.entry.url || "") ? "info" : p.entry.level, p.entry.text, p.entry.url || ""); break;
      case "Inspector.targetCrashed": addMsg("crash", "error", "the page crashed (Inspector.targetCrashed)"); break;
      case "Page.fileChooserOpened": r.choosers.push({ at: Math.round(t() - r.t0), mode: p.mode, backendNodeId: p.backendNodeId, used: false });
        r.console.push({ at: Math.round(t() - r.t0), kind: "page", level: "info", text: `file chooser opened (${p.mode}), intercepted`, extra: "" }); break;
      case "Network.requestWillBeSent": reqs.set(p.requestId, { url: p.request.url, type: p.type, status: 0, enc: "", wire: 0, body: 0, mime: "" }); break;
      case "Network.responseReceived": {
        const q = reqs.get(p.requestId); if (!q) break;
        q.status = p.response.status; q.mime = p.response.mimeType; q.type = p.type;
        const h = Object.fromEntries(Object.entries(p.response.headers || {}).map(([k, v]) => [k.toLowerCase(), v]));
        q.enc = h["content-encoding"] || ""; q.ctype = h["content-type"] || "";
        q.coop = h["cross-origin-opener-policy"] || ""; q.coep = h["cross-origin-embedder-policy"] || "";
        break;
      }
      case "Network.dataReceived": { const q = reqs.get(p.requestId); if (q) q.body += p.dataLength; break; }
      case "Network.loadingFinished": {
        const q = reqs.get(p.requestId); if (!q) break;
        q.wire = p.encodedDataLength; r.network.push(q);
        if (q.status >= 400) {
          const fav = /\/favicon\.ico$/.test(q.url);
          const line = { at: Math.round(t() - r.t0), kind: "network", level: fav ? "info" : "error", text: `HTTP ${q.status} ${q.url}${fav ? " (browser's automatic favicon request: not counted)" : ""}`, extra: "" };
          r.console.push(line); if (!fav && !isAllowed(line.text)) { r.errors.push(line); r.ok = false; }
        }
        break;
      }
      case "Network.loadingFailed": {
        const q = reqs.get(p.requestId) || { url: "?" };
        addMsg("network", "error", `request failed: ${q.url}: ${p.errorText}${p.blockedReason ? " (blocked: " + p.blockedReason + ")" : ""}${p.corsErrorStatus ? " (CORS " + p.corsErrorStatus.corsError + ")" : ""}`); break;
      }
    }
  });
  try {
    for (const d of ["Runtime.enable", "Log.enable", "Network.enable", "Page.enable", "Performance.enable", "Inspector.enable"]) await page.send(d);
    await page.send("Network.setCacheDisabled", { cacheDisabled: true });
    if (vp.mbytesPerS) await page.send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: vp.mbytesPerS * 1e6, uploadThroughput: -1 });
    // "dsf": 0 keeps the browser's own device scale factor (e.g. --force-device-scale-factor) while the size and mobile flag are emulated
    if (vp.emulate !== false) await page.send("Emulation.setDeviceMetricsOverride", { width: vp.width, height: vp.height, deviceScaleFactor: vp.dsf ?? 1, mobile: !!vp.mobile });
    if (vp.touch) await page.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
    if (vp.userAgent) await page.send("Emulation.setUserAgentOverride", { userAgent: vp.userAgent, platform: vp.mobile ? "Linux armv8l" : undefined });
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source: READY_PROBE });
    // the browser's file picker is intercepted (Page.fileChooserOpened); a "fileChooser" step answers it with DOM.setFileInputFiles
    await page.send("Page.setInterceptFileChooserDialog", { enabled: true });
    await page.send("Page.bringToFront");

    // a fresh start for every viewport: the tabs share one browser profile, so this origin's IndexedDB etc. are cleared first
    if (!vp.keepStorage) {
      const origin = new URL(url).origin;
      try { await page.send("Storage.clearDataForOrigin", { origin, storageTypes: "indexeddb,local_storage,cache_storage,service_workers" }); r.storageCleared = true; }
      catch (e) { try { await page.send("Storage.clearDataForOrigin", { origin, storageTypes: "indexeddb" }); r.storageCleared = true; } catch (e2) { r.storageCleared = `failed: ${e2.message}`; log(`  storage not cleared: ${e2.message}`); } }
    }

    // waits until the app hid its status element and a screenshot has more than 8 colours; returns the times
    const waitReady = async (t0) => {
      const deadline = t0 + opt.timeout * 1000, m = {};
      for (;;) {
        if (t() > deadline) throw new Error(`the app was not ready after ${opt.timeout} s`);
        const e = await page.send("Runtime.evaluate", { expression: `({ ready: (window.__wt && window.__wt.ready) || 0, status: (document.getElementById('similera_status') || {}).textContent || '', canvas: !!document.getElementById('similera_canvas') })`, returnByValue: true }).catch(() => null);
        const v = e && e.result && e.result.value;
        if (v && /could not/i.test(v.status)) throw new Error(`the page says: ${v.status}`);
        // "loadShot": "regex": a picture of the loading screen when its status line matches; its texts are kept in the metrics
        if (v && v.status && !v.ready) { const l = (r.metrics.loadTexts ||= []); if (l.at(-1) !== v.status) l.push(v.status); }
        if (v && !v.ready && vp.loadShot && !m.loadShot && new RegExp(vp.loadShot).test(v.status)) { const q = await page.send("Page.captureScreenshot", { format: "png" }); m.loadShot = `${vp.name}-loading.png`; await fsp.writeFile(path.join(opt.out, m.loadShot), Buffer.from(q.data, "base64")); }
        if (v && v.ready) { m.statusHiddenPageMs = Math.round(v.ready); m.statusHiddenWallMs = Math.round(t() - t0); m.canvas = v.canvas; break; }
        if (r.errors.some((x) => PANIC_RE.test(x.text))) throw new Error("panic during start-up");
        if (r.errors.length && t() - r.t0 - r.errors[r.errors.length - 1].at > 15000 && t() - t0 > 15000) throw new Error(`not ready 15 s after an error: ${r.errors[r.errors.length - 1].text.slice(0, 200)}`);
        await sleep(50);
      }
      for (;;) {                                         // first frame: quarter-size screenshot polled every ~100 ms
        if (t() > deadline) throw new Error(`no drawn frame after ${opt.timeout} s`);
        const s = await page.send("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: vp.width, height: vp.height, scale: 1 } });
        const a = analyse(s.data);
        if (a.colours > 8) { m.firstFrameWallMs = Math.round(t() - t0); m.firstFrameColours = a.colours; break; }
        await sleep(100);
      }
      return m;
    };

    // load and wait for the first frame
    r.t0 = t();
    const nav = await page.send("Page.navigate", { url });
    if (nav.errorText) throw new Error(`navigation failed: ${nav.errorText}`);
    Object.assign(r.metrics, await waitReady(r.t0));
    const timing = await page.send("Runtime.evaluate", { returnByValue: true, expression: `(() => { const n = performance.getEntriesByType('navigation')[0] || {};
      const w = performance.getEntriesByType('resource').filter(e => /\\.wasm$/.test(e.name)).map(e => ({ name: e.name, start: e.startTime, end: e.responseEnd, transfer: e.transferSize, encoded: e.encodedBodySize, decoded: e.decodedBodySize }));
      return { domContentLoaded: n.domContentLoadedEventEnd, load: n.loadEventEnd, wasm: w, crossOriginIsolated: self.crossOriginIsolated, ua: navigator.userAgent,
        dpr: devicePixelRatio, inner: [innerWidth, innerHeight], touch: navigator.maxTouchPoints }; })()` });
    r.metrics.timing = timing.result.value;
    await sleep(vp.settleMs ?? 1500);
    if (vp.memory !== false) r.metrics.memoryAtReady = await memory(page);   // takes many seconds: "memory": false skips it
    r.metrics.reloads = [];

    // steps
    const prev = new Map(), named = new Map(); let idx = 0, flowSeen = 0;
    for (const s of vp.steps || []) {
      idx++;
      const row = { i: idx, what: stepText(s), note: s.note || "", result: "ok", detail: "" };
      const fail = (why) => { row.result = "FAIL"; row.detail += ` (${why})`; };
      const errsBefore = r.errors.length;
      try {
        if (s.reload) {
          const t0 = t();
          await page.send("Page.reload", { ignoreCache: true });
          const m = await waitReady(t0); r.metrics.reloads.push({ step: idx, ...m });
          row.detail = `ready after ${m.statusHiddenWallMs} ms, first frame ${m.firstFrameWallMs} ms`;
          await sleep(s.settleMs ?? vp.settleMs ?? 1500);
        } else if (s.expectFlow !== undefined) {
          // the simulation Worker's replies, recorded by the probe (window.__wtFlow); waits for one that matches
          const re = new RegExp(s.expectFlow), deadline = t() + (s.timeout ?? 60000);
          let hit = null;
          for (;;) {
            const e = await page.send("Runtime.evaluate", { expression: "JSON.stringify(window.__wtFlow || [])", returnByValue: true });
            const list = JSON.parse(e.result.value || "[]");
            for (const f of list.slice(flowSeen)) r.console.push({ at: Math.round(t() - r.t0), kind: "flow", level: f.type === "error" ? "warning" : "info", text: `worker ${f.type} at page time ${Math.round(f.at)} ms${f.ms != null ? ` (Worker says ${f.ms} ms)` : ""}: ${f.resp}`, extra: "" });
            flowSeen = list.length;
            hit = list.map((f) => f.resp).find((x) => re.test(x));
            if (hit || t() > deadline) break;
            await sleep(250);
          }
          if (hit) { const m = hit.match(re); row.detail = `found "${m[0]}" in a Worker reply (${flowSeen} replies so far)`; }
          else fail(`no Worker reply matched /${s.expectFlow}/ in ${s.timeout ?? 60000} ms (${flowSeen} replies)`);
        } else if (s.expectLive !== undefined) {
          // a live board run: the VCD pieces the Worker sent while it runs (window.__wtLive, the probe)
          const deadline = t() + (s.timeout ?? 60000);
          let lv = {};
          for (;;) {
            const e = await page.send("Runtime.evaluate", { expression: "JSON.stringify(window.__wtLive || {})", returnByValue: true });
            lv = JSON.parse(e.result.value || "{}");
            if ((lv.pieces || 0) >= s.expectLive || t() > deadline) break;
            await sleep(250);
          }
          if ((lv.pieces || 0) >= s.expectLive) row.detail = `${lv.pieces} live VCD pieces, ${lv.bytes} bytes so far`;
          else fail(`fewer than ${s.expectLive} live VCD pieces in ${s.timeout ?? 60000} ms (${lv.pieces || 0})`);
        } else if (s.expectInfo !== undefined) {
          // the last word of the Worker about the fast live engine: "on|<ms>" or "off|<reason>"
          const deadline = t() + (s.timeout ?? 60000), re = new RegExp(s.expectInfo); let last = "";
          for (;;) {
            const e = await page.send("Runtime.evaluate", { expression: "String((window.__wtLive.info || []).at(-1) || '')", returnByValue: true });
            last = e.result.value || ""; if (re.test(last) || t() > deadline) break;
            await sleep(250);
          }
          if (re.test(last)) row.detail = last; else fail(`the Worker's last info "${last}" does not match /${s.expectInfo}/`);
        } else if (s.expectStore !== undefined) {
          // IndexedDB similera-vfs/files (vfs-store.js): a key matching expectStore, optionally with content matching "contains"
          const e = await page.send("Runtime.evaluate", { awaitPromise: true, returnByValue: true, expression: `new Promise((ok) => {
            const rq = indexedDB.open(${DB_NAME_JS}, 1);
            rq.onsuccess = () => { const st = rq.result.transaction("files").objectStore("files"); const k = st.getAllKeys(), v = st.getAll();
              v.onsuccess = () => { const kr = new RegExp(${JSON.stringify(s.expectStore)}), cr = ${s.contains ? `new RegExp(${JSON.stringify(s.contains)})` : "null"}, td = new TextDecoder();
                const keys = k.result.filter((x) => kr.test(x)); const hits = [];
                for (let i = 0; i < k.result.length; i++) { if (!kr.test(k.result[i])) continue; const b = v.result[i] && v.result[i].bytes;
                  if (!cr) { hits.push({ key: k.result[i] }); continue; } const txt = b ? td.decode(b) : ""; const m = txt.match(cr); if (m) hits.push({ key: k.result[i], match: m[0] }); }
                ok({ total: k.result.length, keys: keys.length, hits }); };
              v.onerror = () => ok({ error: String(v.error) }); };
            rq.onerror = () => ok({ error: String(rq.error) }); })` });
          const v = e.result.value || {};
          if (v.error) fail(`IndexedDB: ${v.error}`);
          else if (!v.hits.length) fail(`no record of ${v.total} matched${s.contains ? " with /" + s.contains + "/" : ""} (${v.keys} key(s) matched /${s.expectStore}/)`);
          else row.detail = `${v.hits.length} of ${v.total} records: ${v.hits.slice(0, 3).map((h) => h.key + (h.match ? ` "${h.match}"` : "")).join(", ")}`;
        } else if (s.fileChooser !== undefined) {
          // answers the next intercepted file picker with a file: a path relative to similera/, or "download:<regex>" (a file this run downloaded)
          const deadline = t() + (s.timeout ?? 10000);
          let ch; while (!(ch = r.choosers.find((c) => !c.used)) && t() < deadline) await sleep(100);
          let file = s.fileChooser;
          if (file.startsWith("download:")) { const re = new RegExp(file.slice(9)), d = ctx.downloads.find((x) => x.state === "completed" && re.test(x.name)); file = d ? d.path : ""; }
          else file = path.resolve(WS_ROOT, file);
          if (!ch) fail(`no file picker opened in ${s.timeout ?? 10000} ms`);
          else if (!file || !fs.existsSync(file)) fail(`no file for ${s.fileChooser}`);
          else { ch.used = true; await page.send("DOM.setFileInputFiles", { files: [file], backendNodeId: ch.backendNodeId }); row.detail = `file picker (${ch.mode}) answered with ${path.basename(file)} (${fs.statSync(file).size} B)`; }
        } else if (s.expectDownload !== undefined) {
          // waits for a completed download whose name matches; "archive": true checks it as a project archive (checkArchive)
          const re = new RegExp(s.expectDownload), deadline = t() + (s.timeout ?? 30000);
          let d; while (!(d = ctx.downloads.find((x) => !x.seen && x.state === "completed" && re.test(x.name))) && t() < deadline) await sleep(200);
          if (!d) fail(`no completed download matching /${s.expectDownload}/ (${ctx.downloads.map((x) => `${x.name} ${x.state}`).join(", ") || "none"})`);
          else {
            d.seen = true;
            const buf = fs.readFileSync(d.path);
            row.detail = `${d.name}: ${buf.length} B`;
            if (s.archive) {
              const a = await checkArchive(buf);
              row.detail += `; zip of ${a.entries} entries under ${a.base}/, run folders ${a.runs ? "included" : "not included"}; files: ${a.files.join(", ")}`;
              if (a.problems.length) fail(`archive format: ${a.problems.join("; ")}`);
              for (const f of s.files || []) if (!a.files.includes(f)) fail(`${f} not in the archive`);
              if (s.base && a.base !== s.base) fail(`top folder ${a.base}, expected ${s.base}`);
              r.archives = (r.archives || []).concat([{ name: d.name, bytes: buf.length, ...a }]);
            }
          }
        } else if (s.alive !== undefined) {
          const a = await alive(page, s.alive || 3000);
          row.detail = a.ok ? `a frame within ${a.ms} ms` : a.why;
          if (!a.ok) fail(`page not responding: ${a.why}`);
        } else if (s.sweep !== undefined) {
          await sweep(page, s, row, fail, { ...ctx, r, waitReady, vp });
        } else if (s.eval !== undefined) {
          // a JavaScript expression in the page (awaited; its value as JSON in the detail); "expect": a regex the JSON must match
          const e = await page.send("Runtime.evaluate", { expression: s.eval, awaitPromise: true, returnByValue: true, timeout: s.timeout ?? 30000 }, (s.timeout ?? 30000) + 5000);
          if (e.exceptionDetails) fail(`exception: ${(e.exceptionDetails.exception && e.exceptionDetails.exception.description) || e.exceptionDetails.text}`);
          const v = JSON.stringify(e.result ? e.result.value : null) ?? "undefined";
          row.detail = v.slice(0, 600);
          if (s.expect && !new RegExp(s.expect).test(v)) fail(`value does not match /${s.expect}/`);
        } else if (s.seedFiles !== undefined) {
          // writes the files of a folder of this repository (path relative to similera/; build/, runs/ and *.vcd left out) into IndexedDB
          // similera-vfs/files under s.to, and sets `last=<s.to>` in /home/similera/gui.cfg, so that the next reload opens that project
          const src = path.resolve(WS_ROOT, s.seedFiles), files = [];
          const walk = (d, rel) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const r = rel ? `${rel}/${e.name}` : e.name;
            if (/^(build|runs)$/.test(e.name) || /\.vcd$/i.test(e.name)) continue;
            if (e.isDirectory()) walk(path.join(d, e.name), r); else files.push([`${s.to}/${r}`, [...fs.readFileSync(path.join(d, e.name))]]); } };
          walk(src, "");
          const e = await page.send("Runtime.evaluate", { awaitPromise: true, returnByValue: true, expression: `new Promise((ok) => {
            const files = ${JSON.stringify(files)}, to = ${JSON.stringify(s.to)}, cfgKey = "/home/similera/gui.cfg";
            const rq = indexedDB.open(${DB_NAME_JS}, 1);
            rq.onupgradeneeded = () => { const db = rq.result; for (const n of ["files", "meta"]) if (!db.objectStoreNames.contains(n)) db.createObjectStore(n); };
            rq.onsuccess = () => { const tx = rq.result.transaction("files", "readwrite"), st = tx.objectStore("files"), now = Date.now();
              for (const [p, b] of files) st.put({ bytes: new Uint8Array(b), mtime: now }, p);
              const g = st.get(cfgKey);
              g.onsuccess = () => { const old = g.result && g.result.bytes ? new TextDecoder().decode(g.result.bytes) : "";
                const lines = old.split("\\n").filter((l) => l && !l.startsWith("last=")); lines.push("last=" + to, ...${JSON.stringify(s.cfg || [])});
                st.put({ bytes: new TextEncoder().encode(lines.join("\\n") + "\\n"), mtime: now }, cfgKey); };
              tx.oncomplete = () => ok({ n: files.length }); tx.onerror = () => ok({ error: String(tx.error) }); };
            rq.onerror = () => ok({ error: String(rq.error) }); })` });
          const v = e.result.value || {};
          if (v.error) fail(`IndexedDB: ${v.error}`); else row.detail = `${v.n} file(s) of ${s.seedFiles} stored under ${s.to}; gui.cfg last=${s.to}`;
        } else {
          await doStep(page, s);
        }
        if (s.screenshot) {
          await sleep(s.delay ?? 250);
          // analysis on a PNG; the saved file is a second capture of the same area (JPEG by default)
          const [rx, ry, rw, rh] = s.region || [0, 0, vp.width, vp.height], key = `${rx},${ry},${rw},${rh}`;
          const css = { x: rx, y: ry, width: rw, height: rh };
          const cap = await page.send("Page.captureScreenshot", { format: "png", clip: { ...css, scale: 1 } });
          const a = analyse(cap.data, prev.get(key) || null);
          // clip.scale is left at 1: with device emulation a scale below 1 shrinks the captured area (measured 2026-12-23, Edge 151), so
          // a phone screenshot is in device pixels (390x844 CSS px at DPR 3 = 1170x2532)
          const keep = await page.send("Page.captureScreenshot", { format: opt.format, ...(opt.format === "jpeg" ? { quality: opt.quality } : {}), clip: { ...css, scale: 1 } });
          const file = `${vp.name}-${String(idx).padStart(2, "0")}-${s.screenshot}.${opt.format === "jpeg" ? "jpg" : "png"}`;
          const bytes = Buffer.from(keep.data, "base64");
          await fsp.writeFile(path.join(outDir, file), bytes);
          r.shots.push({ file, step: idx, name: s.screenshot, region: s.region || null, w: a.w, h: a.h, bytes: bytes.length, colours: a.colours, change: a.diff });
          row.shot = file;
          row.detail += `${s.region ? "region " + key + ": " : ""}${a.w}x${a.h} px, ${a.colours > 4096 ? ">4096" : a.colours} colours` + (a.diff !== null ? `, ${a.diff.toFixed(2)} % changed` : "") + `, ${bytes.length} B`;
          if (a.colours <= (s.minColours ?? 8)) fail(`only ${a.colours} colours: blank region`);
          const min = s.minChange ?? 0.2;
          if (s.expectChange === true && (a.diff === null || a.diff < min)) fail(`expected a change of at least ${min} %`);
          if (s.expectChange === false && a.diff !== null && a.diff >= min) fail(`expected no change, less than ${min} %`);
          if (s.like) {                                   // compare with an earlier screenshot of this viewport (same region), by name
            const ref = named.get(s.like);
            if (!ref) fail(`no earlier screenshot "${s.like}"`);
            else { const d = analyse(cap.data, ref).diff, max = s.maxChange ?? 0.2; row.detail += `, ${d.toFixed(2)} % from ${s.like}`;
              if (d > max) fail(`expected at most ${max} % from ${s.like}`); }
          }
          if (s.unlike) {                                 // must differ from a named earlier screenshot (same region)
            const ref = named.get(s.unlike);
            if (!ref) fail(`no earlier screenshot "${s.unlike}"`);
            else { const d = analyse(cap.data, ref).diff, min2 = s.minChange ?? 0.2; row.detail += `, ${d.toFixed(2)} % from ${s.unlike}`;
              if (d < min2) fail(`expected at least ${min2} % change from ${s.unlike}`); }
          }
          named.set(s.screenshot, cap.data);
          prev.set(key, cap.data);
        }
        if (s.expectNoError && r.errors.length) fail(`${r.errors.length} error(s) so far`);
        await sleep(s.after ?? 0);
      } catch (e) { fail(e.message); }
      if (r.errors.length > errsBefore && !row.sweptErrors) fail(`new error: ${r.errors[r.errors.length - 1].text.slice(0, 160)}`);
      if (row.result !== "ok") r.ok = false;
      row.detail = row.detail.trim();
      r.steps.push(row);
      log(`  ${vp.name} ${idx} ${row.what}: ${row.result} ${row.detail}`);
    }    await sleep(500);
    r.metrics.memoryAtEnd = await memory(page);
  } catch (e) {
    r.ok = false; r.harnessError = e.message;
    r.errors.push({ at: Math.round(t() - (r.t0 || t())), kind: "harness", level: "error", text: e.message, extra: "" });
    try { const cap = await page.send("Page.captureScreenshot", { format: "png" }); await fsp.writeFile(path.join(outDir, `${vp.name}-failure.png`), Buffer.from(cap.data, "base64")); r.shots.push({ file: `${vp.name}-failure.png`, name: "failure" }); } catch { }
  } finally { off(); await page.close(); }
  return r;
}

async function memory(page) {
  const m = {};
  try {
    const { metrics } = await page.send("Performance.getMetrics");
    for (const x of metrics) if (["JSHeapUsedSize", "JSHeapTotalSize", "Nodes", "Documents", "JSEventListeners"].includes(x.name)) m[x.name] = x.value;
  } catch (e) { m.error = e.message; }
  // wasm linear memory: the glue's default export returns the already-initialised exports (wasm-bindgen: "if (wasm !== undefined) return wasm")
  try {
    const e = await page.send("Runtime.evaluate", { awaitPromise: true, returnByValue: true, expression: `(async () => { const m = await import('./similera_web.js'); const w = await m.default(); return w && w.memory ? w.memory.buffer.byteLength : null; })()` });
    m.wasmMemoryBytes = e.result ? e.result.value : null;
    if (e.exceptionDetails) m.wasmMemoryError = e.exceptionDetails.exception?.description || e.exceptionDetails.text;
  } catch (e) { m.wasmMemoryError = e.message; }
  // whole page (needs cross-origin isolation, which the COOP/COEP headers give)
  try {
    const e = await page.send("Runtime.evaluate", { awaitPromise: true, returnByValue: true, timeout: 30000, expression: `(async () => { if (!self.crossOriginIsolated || !performance.measureUserAgentSpecificMemory) return null;
      const r = await Promise.race([performance.measureUserAgentSpecificMemory(), new Promise(res => setTimeout(() => res(null), 25000))]); return r ? r.bytes : null; })()` }, 40000);
    m.uaSpecificBytes = e.result ? e.result.value : null;
  } catch (e) { m.uaSpecificError = e.message; }
  return m;
}

// ---------------------------------------------------------------- report
const mb = (b) => b == null ? "n/a" : `${(b / 1048576).toFixed(1)} MiB`;
const esc = (s) => String(s).replace(/\|/g, "\\|").replace(/\r?\n/g, " ");

function report(run) {
  const L = [];
  L.push(`# SIMILERA Web browser test: ${run.scenario.name}`, "", "Copyright (c) 2026 Sajid Muhaimin Choudhury.", "",
    `Generated by \`similera/tools/web-test.mjs\` on ${run.date}. All values below are measured by this run unless marked otherwise.`, "",
    `**Result: ${run.ok ? "PASS" : "FAIL"}** (${run.viewports.filter((v) => v.ok).length} of ${run.viewports.length} viewports without error)`, "",
    "## Set-up", "",
    `- Browser: ${run.browser.product} (${run.browser.userAgent}), ${run.headful ? "headful" : "headless (--headless=new)"}, WebGL on SwiftShader (--use-angle=swiftshader)`,
    `- Node ${process.version}, ${os.type()} ${os.release()}`,
    `- Served: ${run.url} from \`${run.dist}\`, cache disabled; headers as WEB_SECURITY in worker-web.patch (${run.csp === "worker" ? "CSP, " : "WITHOUT the CSP (--csp none), "}COOP same-origin, COEP require-corp, CORP same-origin, nosniff)`,
    `- Dist files: ${run.distFiles.map((f) => `${f.name} ${f.bytes} B`).join(", ")}`,
    `- Compression by the test server: ${run.pre.length ? run.pre.map((p) => `${p.file} ${p.raw} -> ${p.sent} B (${p.how}, ${p.ms} ms)`).join("; ") : "none"}`,
    `- Scenario: \`${run.scenarioFile}\``, "");
  for (const v of run.viewports) {
    const m = v.metrics, tm = m.timing || {};
    L.push(`## Viewport ${v.name}: ${v.width}x${v.height} CSS px, DPR ${v.dsf}${v.mobile ? ", mobile emulation" : ""}${v.touch ? ", touch" : ""}: ${v.ok ? "PASS" : "FAIL"}`, "");
    if (v.harnessError) L.push(`Harness error: ${v.harnessError}`, "");
    L.push("| Measure | Value |", "|---|---|",
      `| Status element hidden by the app (page clock, from navigation start) | ${m.statusHiddenPageMs ?? "n/a"} ms |`,
      `| First drawn frame (harness clock from Page.navigate; screenshot poll every ~100 ms + capture time) | ${m.firstFrameWallMs ?? "n/a"} ms |`,
      `| DOMContentLoaded / load event (page clock) | ${tm.domContentLoaded != null ? Math.round(tm.domContentLoaded) : "n/a"} / ${tm.load != null ? Math.round(tm.load) : "n/a"} ms |`);
    for (const w of tm.wasm || []) L.push(`| wasm ${path.basename(w.name)}: fetched ${Math.round(w.start)}-${Math.round(w.end)} ms, transfer ${w.transfer} B, body ${w.encoded} B encoded / ${w.decoded} B decoded | |`);
    L.push(`| crossOriginIsolated | ${tm.crossOriginIsolated} |`, `| innerWidth x innerHeight, devicePixelRatio, maxTouchPoints | ${(tm.inner || []).join("x")}, ${tm.dpr}, ${tm.touch} |`);
    for (const [k, mm] of [["at ready (+settle)", m.memoryAtReady], ["at end", m.memoryAtEnd]]) if (mm)
      L.push(`| Memory ${k}: JS heap used / total | ${mb(mm.JSHeapUsedSize)} / ${mb(mm.JSHeapTotalSize)} |`,
        `| Memory ${k}: wasm linear memory (memory.buffer.byteLength) | ${mm.wasmMemoryBytes != null ? `${mb(mm.wasmMemoryBytes)} (${mm.wasmMemoryBytes} B)` : "n/a " + (mm.wasmMemoryError || "")} |`,
        `| Memory ${k}: performance.measureUserAgentSpecificMemory | ${mm.uaSpecificBytes != null ? mb(mm.uaSpecificBytes) : "n/a " + (mm.uaSpecificError || "(not available or timed out)")} |`);
    L.push("", "Requests (as received by the browser; wire = encodedDataLength incl. headers):", "", "| URL | Status | Type | content-type | Encoding | Wire B | Body B (decoded) | COOP / COEP |", "|---|---|---|---|---|---|---|---|");
    for (const q of v.network) L.push(`| ${esc(q.url.replace(run.url, "/"))} | ${q.status} | ${q.type} | ${esc(q.ctype || q.mime)} | ${q.enc || "-"} | ${q.wire} | ${q.body} | ${q.coop || "-"} / ${q.coep || "-"} |`);
    L.push("", "Steps:", "", "| # | Step | Note | Result | Detail | Screenshot |", "|---|---|---|---|---|---|");
    for (const s of v.steps) L.push(`| ${s.i} | ${esc(s.what)} | ${esc(s.note)} | ${s.result} | ${esc(s.detail.trim())} | ${s.shot ? `[${s.shot}](${s.shot})` : ""} |`);
    L.push("", `Errors (${v.errors.length}):`, "");
    if (!v.errors.length) L.push("- none");
    for (const e of v.errors) L.push(`- [${e.at} ms] ${e.kind}/${e.level}: ${esc(e.text).slice(0, 600)} ${e.extra}`);
    L.push("", `Console and log (${v.console.length} lines, all in console.log):`, "", "```");
    for (const c of v.console.slice(0, 60)) L.push(`[${c.at} ms] ${c.kind}/${c.level}: ${String(c.text).slice(0, 300)}`);
    if (v.console.length > 60) L.push(`... ${v.console.length - 60} more`);
    L.push("```", "");
  }
  L.push("## What this harness does not check", "",
    "- Whether the right thing opened: a click counts as working when the screenshot changes; the screenshots must be looked at.",
    "- Targets are fixed CSS-pixel coordinates per viewport (no accessibility tree on the web in eframe 0.38), so a layout change moves them.",
    "- One browser engine (Edge/Chromium) with software WebGL; no GPU, Firefox, Safari or real phone; touch is CDP emulation.",
    "- The file picker and downloads only through CDP (Page.setInterceptFileChooserDialog, Browser.setDownloadBehavior), not the browser's own dialogs; no clipboard or IME input; no network throttling (load times are on loopback).", "");
  return L.join("\n");
}

// ---------------------------------------------------------------- main
async function main() {
  const opt = parseArgs(process.argv);
  await fsp.mkdir(opt.out, { recursive: true });
  const logLines = [];
  const log = (s) => { console.log(s); logLines.push(s); };
  if (!fs.existsSync(path.join(opt.dist, "index.html"))) throw new Error(`no index.html in ${opt.dist}: build first (pwsh -File similera/tools/build-web.ps1)`);
  const scenario = JSON.parse(await fsp.readFile(opt.scenario, "utf8"));
  const allow = (scenario.allow || []).map((s) => new RegExp(s, "i"));
  const distFiles = (await fsp.readdir(opt.dist, { recursive: true })).map((n) => n.replace(/\\/g, "/")).filter((n) => fs.statSync(path.join(opt.dist, n)).isFile()).map((n) => ({ name: n, bytes: fs.statSync(path.join(opt.dist, n)).size }));
  const srv = await startServer(opt.dist, opt.encoding, opt.brotliQuality, opt.csp, log, opt.rate);
  for (const p of srv.pre) log(`compressed ${p.file}: ${p.raw} -> ${p.sent} B (${p.how}, ${p.ms} ms)`);
  const url = `http://127.0.0.1:${srv.port}/`;
  // a scenario may ask for a real device scale factor of the browser ("forceDsf"; --force-dsf on the command line wins)
  if (opt.forceDsf === undefined && scenario.forceDsf) opt.forceDsf = scenario.forceDsf;
  const edge = await startEdge(findEdge(opt.edge), opt.headful, log, opt.forceDsf);
  let cdp, run;
  try {
    cdp = new Cdp(edge.ws); await cdp.open();
    const browser = await cdp.send("Browser.getVersion");
    log(`browser: ${browser.product}`);
    // downloads go to <out>/downloads (Browser.setDownloadBehavior); "expectDownload" steps and sweeps read them from `downloads`
    const downloads = [], dlDir = path.join(opt.out, "downloads");
    await fsp.mkdir(dlDir, { recursive: true });
    await cdp.send("Browser.setDownloadBehavior", { behavior: "allowAndName", downloadPath: dlDir, eventsEnabled: true });
    cdp.on((m) => {
      const p = m.params || {};
      if (m.method === "Browser.downloadWillBegin") downloads.push({ guid: p.guid, name: p.suggestedFilename, path: path.join(dlDir, p.guid), state: "begun", at: Date.now() });
      else if (m.method === "Browser.downloadProgress") {
        const d = downloads.find((x) => x.guid === p.guid); if (!d) return;
        d.state = p.state; d.bytes = p.receivedBytes;
        if (p.state === "completed") { const named = path.join(dlDir, d.name); try { fs.copyFileSync(d.path, named); fs.rmSync(d.path, { force: true }); d.path = named; } catch { } log(`  download completed: ${d.name} (${d.bytes} B)`); }
      }
    });
    run = { scenario: { name: scenario.name || path.basename(opt.scenario) }, scenarioFile: path.relative(path.resolve(WS_ROOT, ".."), opt.scenario).replace(/\\/g, "/"),
      date: new Date().toISOString(), url, dist: opt.dist, distFiles, pre: srv.pre, browser, headful: opt.headful, csp: opt.csp, viewports: [] };
    for (const vp of scenario.viewports) {
      log(`viewport ${vp.name} ${vp.width}x${vp.height}`);
      run.viewports.push(await runViewport({ cdp, url, opt, outDir: opt.out, allow, log, downloads }, vp));
    }
    run.ok = run.viewports.every((v) => v.ok);
  } finally {
    await stopEdge(edge, cdp); cdp && cdp.close(); srv.server.close();
  }
  const cl = [];
  for (const v of run.viewports) { cl.push(`== ${v.name}`); for (const c of v.console) cl.push(`[${c.at} ms] ${c.kind}/${c.level}: ${c.text}${c.extra ? " @" + c.extra : ""}`); }
  cl.push("== harness", ...logLines);
  await fsp.writeFile(path.join(opt.out, "console.log"), cl.join("\n") + "\n");
  await fsp.writeFile(path.join(opt.out, "results.json"), JSON.stringify(run, null, 1));
  await fsp.writeFile(path.join(opt.out, "report.md"), report(run));
  log(`${run.ok ? "PASS" : "FAIL"}: report ${path.join(opt.out, "report.md")}`);
  return run.ok ? 0 : 1;
}

main().then((c) => process.exit(c), (e) => { console.error(`web-test: harness failed: ${e.stack || e.message}`); process.exit(2); });

// Static server for the browser test of the simulation Worker (flow-browser.html), on 127.0.0.1 only.
//   node similera/web/test/serve.mjs --port <free port> --flow <dist/flow> --fixtures <core/tests/fixtures> --result <file.json>
// Serves /flow/* (the built Worker), /test/* (this folder), /fixtures/* and /list/<fixture> (its file list, JSON). The page POSTs its
// result to /result: the server writes it to --result and stops.
// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const a = process.argv.slice(2);
const opt = (k) => { const i = a.indexOf(k); return i >= 0 ? a[i + 1] : undefined; };
const port = Number(opt('--port')), result = opt('--result');
const roots = { flow: opt('--flow'), test: path.dirname(fileURLToPath(import.meta.url)), fixtures: opt('--fixtures') };
const types = { '.js': 'text/javascript', '.mjs': 'text/javascript', '.html': 'text/html', '.wasm': 'application/wasm', '.json': 'application/json' };
const SKIP = /^(build|runs)(\/|$)|\.vcd$/;
function list(dir, rel = '') {
  const out = [];
  for (const e of fs.readdirSync(path.join(dir, rel), { withFileTypes: true })) {
    const r = rel ? `${rel}/${e.name}` : e.name;
    if (SKIP.test(r)) continue;
    if (e.isDirectory()) out.push(...list(dir, r)); else out.push(r);
  }
  return out;
}
const server = http.createServer((req, res) => {
  const u = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (req.method === 'POST' && u === '/result') {
    const chunks = []; req.on('data', (c) => chunks.push(c));
    req.on('end', () => { fs.writeFileSync(result, Buffer.concat(chunks)); res.end('ok'); console.log(`result written to ${result}`); setTimeout(() => process.exit(0), 100); });
    return;
  }
  const [, top, ...rest] = u.split('/');
  if (top === 'list') { res.setHeader('content-type', 'application/json'); res.end(JSON.stringify(list(path.join(roots.fixtures, rest.join('/'))))); return; }
  const root = roots[top];
  const file = root && path.resolve(root, ...rest);
  if (!file || !file.startsWith(path.resolve(root)) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.statusCode = 404; res.end('not found'); return; }
  res.setHeader('content-type', types[path.extname(file)] || 'application/octet-stream');
  res.end(fs.readFileSync(file));
});
server.on('error', (e) => { console.error(`server: ${e.message}`); process.exit(3); });
server.listen(port, '127.0.0.1', () => console.log(`serving on http://127.0.0.1:${port}/test/flow-browser.html`));

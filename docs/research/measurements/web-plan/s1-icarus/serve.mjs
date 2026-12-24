// Static server for the spike page (127.0.0.1 only). Writes the page's POSTed result to work/browser/result.json and exits.
// Usage: node scripts/serve.mjs [port]
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = 'C:/Research/similera-icarus-wasm';
const port = Number(process.argv[2] || 8765);
const types = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.sv': 'text/plain', '.svh': 'text/plain' };
http.createServer((req, res) => {
  if (req.method === 'POST' && req.url === '/result') {
    let body = '';
    req.on('data', (c) => (body += c));
    req.on('end', () => {
      fs.mkdirSync(`${ROOT}/work/browser`, { recursive: true });
      const r = JSON.parse(body);
      if (r.vcd) { fs.writeFileSync(`${ROOT}/work/browser/tb_mini_cpu.vcd`, r.vcd); r.vcd = `(written to tb_mini_cpu.vcd, ${r.vcd.length} chars)`; }
      fs.writeFileSync(`${ROOT}/work/browser/result.json`, JSON.stringify(r, null, 2));
      res.end('ok');
      console.log('result received');
      setTimeout(() => process.exit(0), 200);
    });
    return;
  }
  const p = path.normalize(path.join(ROOT, decodeURIComponent(new URL(req.url, 'http://x').pathname)));
  if (!p.startsWith(path.normalize(ROOT)) || !fs.existsSync(p) || fs.statSync(p).isDirectory()) { res.statusCode = 404; return res.end(); }
  res.setHeader('Content-Type', types[path.extname(p)] || 'application/octet-stream');
  fs.createReadStream(p).pipe(res);
}).listen(port, '127.0.0.1', () => console.log(`http://127.0.0.1:${port}/web/index.html`));

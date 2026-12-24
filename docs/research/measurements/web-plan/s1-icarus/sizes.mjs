// Raw, gzip -9 and brotli q11 sizes and SHA-256 of the wasm files.
import fs from 'node:fs';
import zlib from 'node:zlib';
import crypto from 'node:crypto';
for (const dir of ['C:/Research/similera-icarus-wasm/out', 'C:/Research/similera-icarus-wasm/out/stripped']) {
  let tr = 0, tg = 0, tb = 0;
  for (const m of ['ivlpp', 'ivl', 'vvp']) {
    const b = fs.readFileSync(`${dir}/${m}.wasm`);
    const g = zlib.gzipSync(b, { level: 9 }).length;
    const br = zlib.brotliCompressSync(b, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 11, [zlib.constants.BROTLI_PARAM_SIZE_HINT]: b.length } }).length;
    tr += b.length; tg += g; tb += br;
    console.log(`${dir.split('/').pop()}/${m}.wasm raw ${b.length} gzip9 ${g} brotli11 ${br} sha256 ${crypto.createHash('sha256').update(b).digest('hex')}`);
  }
  console.log(`  total raw ${tr} gzip9 ${tg} brotli11 ${tb}`);
}

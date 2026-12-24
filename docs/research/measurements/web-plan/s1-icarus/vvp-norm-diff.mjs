// Compares two .vvp files after renaming every 0x... address to a sequence number in order of first
// appearance (32-bit wasm and 64-bit native builds print different pointers) and dropping the
// lines that name the host (#! interpreter line, :vpi_module paths).
import fs from 'node:fs';
const norm = (f) => {
  const ids = new Map();
  return fs.readFileSync(f, 'utf8').replace(/\r\n/g, '\n').split('\n')
    .filter((l) => !l.startsWith('#!') && !l.startsWith(':vpi_module') && !l.startsWith(':ivl_version'))
    .map((l) => l.replace(/\b([A-Za-z]{1,4}_?)(?:0x)?([0-9a-f]{6,16})(?=_|\b)/g, (_, p, h) => {
      h = h.replace(/^0+/, ''); if (!ids.has(h)) ids.set(h, ids.size); return p + 'A' + ids.get(h);
    }));
};
const [a, b] = process.argv.slice(2).map(norm);
let diff = 0;
for (let i = 0; i < Math.max(a.length, b.length); i++) if (a[i] !== b[i]) { if (diff++ < 5) console.log(`line ${i}:\n  ${a[i]}\n  ${b[i]}`); }
console.log(`lines ${a.length}/${b.length}, differing after normalisation: ${diff}`);

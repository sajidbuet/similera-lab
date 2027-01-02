// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// SIMILERA Web's fast live engine (reports 82, 83): puts the engine file into a folder together with what its licences ask for:
//   celox.wasm       the engine
//   LICENSES.txt     every Rust package linked in, with its licence field and the licence files it ships
//   SOURCE.txt       what the file was made from and where its source is
//   source/          the four packages under MPL-2.0 as published on crates.io (unchanged), and the changes made to Celox with the wrapper crate
//   node similera/tools/gen-fast-licenses.mjs --crate <wrapper crate folder> --wasm <built file> --out <new folder> [--toolchain <name>]
// With --exe <built similera-celox.exe> instead of --wasm: the same files for the simulator of the desktop's live board runs (phase 9h), --crate celoxsim/app.
// The package list comes from `cargo tree --locked --offline` for the target (normal dependencies). Not a legal review.
import fs from 'node:fs'; import path from 'node:path'; import crypto from 'node:crypto'; import { execFileSync } from 'node:child_process'; import { fileURLToPath } from 'node:url';
const a = process.argv.slice(2), opt = (k) => { const i = a.indexOf(k); return i >= 0 ? a[i + 1] : undefined; };
const desk = opt('--exe'), crate = opt('--crate'), wasm = desk || opt('--wasm'), OWN = desk ? 'similera-celox' : 'slim', FILE = desk ? 'similera-celox.exe' : 'celox.wasm', out = opt('--out'), tc = opt('--toolchain') || 'stable-x86_64-pc-windows-gnu';
if (!crate || !wasm || !out) { console.error('usage: see the head of gen-fast-licenses.mjs'); process.exit(2); }
const slim = fileURLToPath(new URL('../../docs/research/measurements/web-sim/slim/', import.meta.url));
const home = process.env.CARGO_HOME || path.join(process.env.USERPROFILE || process.env.HOME || '', '.cargo'), exe = path.join(home, 'bin', process.platform === 'win32' ? 'cargo.exe' : 'cargo'), CARGO = fs.existsSync(exe) ? exe : 'cargo';
const cargo = (args) => execFileSync(CARGO, ['+' + tc, ...args], { cwd: crate, encoding: 'utf8', maxBuffer: 1 << 28 });
const TARGET = desk ? cargo(['-vV']).match(/host: (\S+)/)[1] : 'wasm32-unknown-unknown', T = ['--filter-platform', TARGET];
const meta = JSON.parse(cargo(['metadata', '--format-version', '1', '--offline', '--locked', ...T]));
const used = new Set(cargo(['tree', '--target', TARGET, '-e', 'normal', '--prefix', 'none', '-f', '{p}', '--locked', '--offline']).split(/\r?\n/).map((l) => /^(\S+) v(\S+)/.exec(l)).filter(Boolean).map((m) => m[1] + ' ' + m[2]));
const pk = meta.packages.filter((p) => used.has(p.name + ' ' + p.version) && p.name !== OWN && p.name !== 'similera-fastsim').sort((x, y) => x.name.localeCompare(y.name) || x.version.localeCompare(y.version));
const found = new Set(pk.map((p) => p.name + ' ' + p.version)); for (const u of used) if (!found.has(u) && !u.startsWith(OWN + ' ') && !u.startsWith('similera-fastsim ')) throw new Error('not in the metadata: ' + u);
const RX = /^(licen[cs]e|copying|copyright|notice|unlicense)/i, texts = new Map(), rows = [], none = [];
const licFiles = (dir) => fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => (RX.test(e.name) ? (e.isDirectory() ? fs.readdirSync(path.join(dir, e.name)).map((f) => path.join(dir, e.name, f)) : [path.join(dir, e.name)]) : []));
const celox = path.dirname(path.dirname(path.dirname(pk.find((p) => p.name === 'celox').manifest_path)));
for (const p of pk) {
  const dir = path.dirname(p.manifest_path), own = dir.startsWith(celox); let f = licFiles(dir); if (!f.length && own) f = licFiles(celox);
  const lic = p.name === 'veryl-std' ? 'empty stand-in written for this build (no code of the original package)' : p.license || '(licence field empty)';
  rows.push(`${p.name} ${p.version}: ${lic}${p.repository ? ' - ' + p.repository : ''}`); if (!f.length && p.name !== 'veryl-std') none.push(`${p.name} ${p.version}: ${lic}${p.authors.length ? '; authors: ' + p.authors.map((q) => q.replace(/\s*<[^>]*>/, '')).join(', ') : ''}`);
  for (const q of f) { const t = fs.readFileSync(q, 'utf8').replace(/\r\n/g, '\n').trim(); if (!texts.has(t)) texts.set(t, []); texts.get(t).push(`${p.name} ${p.version} (${path.basename(q)})`); }
}
const mpl = pk.filter((p) => /MPL/.test(p.license || '')); if (mpl.map((p) => p.name).join() !== 'imbl,imbl-sized-chunks,indent,option-ext') throw new Error('the MPL-2.0 packages changed: ' + mpl.map((p) => p.name));
const odd = pk.filter((p) => p.license && !/MIT|Apache-2\.0|BSD|Zlib|Unicode-3\.0|MPL-2\.0|ISC/.test(p.license)); if (odd.length) throw new Error('a licence nobody looked at: ' + odd.map((p) => p.name + ' ' + p.license));
if (fs.existsSync(out)) throw new Error(out + ' exists already'); fs.mkdirSync(path.join(out, 'source'), { recursive: true });
fs.copyFileSync(wasm, path.join(out, FILE)); const sha = (f) => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
const src = []; for (const p of mpl) { const reg = path.dirname(p.manifest_path).replace(/([\\/])src([\\/])(?=[^\\/]+[\\/][^\\/]+$)/, '$1cache$2') + '.crate', n = path.basename(reg); fs.copyFileSync(reg, path.join(out, 'source', n)); src.push(`  source/${n}  sha256 ${sha(reg)}`); }
if (desk) fs.copyFileSync(path.join(crate, '../celox/celox-93c36b5.patch'), path.join(out, 'source/celox-93c36b5.patch')); else for (const f of ['Cargo.toml', 'lib.rs', 'celox-93c36b5.patch']) fs.copyFileSync(path.join(slim, f), path.join(out, 'source', f));
fs.copyFileSync(path.join(crate, 'Cargo.lock'), path.join(out, 'source', 'Cargo.lock'));
fs.writeFileSync(path.join(out, 'SOURCE.txt'), `${desk ? "similera-celox.exe, the simulator Celox of SIMILERA's live board runs" : 'celox.wasm, the fast live engine of SIMILERA Web (trial)'}
sha256 ${sha(wasm)}

Made from Celox 0.19.0, commit 93c36b5 of https://github.com/celox-sim/celox (MIT OR Apache-2.0), modified: source/celox-93c36b5.patch, with ${desk ? `SIMILERA's program\naround it (similera/celoxsim and similera/fastsim in SIMILERA's source; versions of all packages: source/Cargo.lock). One file of that program,\ninitial_memory.rs, is Celox's own` : `the\nwrapper crate source/lib.rs and source/Cargo.toml (versions of all packages: source/Cargo.lock). One more file of the wrapper is Celox's own`}
crates/celox-napi/src/initial_memory.rs without its two log calls. Licences of all packages: LICENSES.txt.

Four of the packages are under the Mozilla Public License 2.0. They are used unchanged; their source is here (a .crate file is a .tar.gz archive):
${src.join('\n')}
`);
fs.writeFileSync(path.join(out, 'LICENSES.txt'), `Packages linked into ${FILE} (${pk.length})\n\n${rows.join('\n')}\n\nPackages that ship no licence file; their licence is the one in the list above (${none.length})\n\n${none.join('\n')}\n\n${[...texts].map(([t, who]) => `${'='.repeat(100)}\n${who.join(', ')}\n${'='.repeat(100)}\n${t}\n`).join('\n')}`);
console.log(`${pk.length} packages, ${texts.size} licence texts, ${none.length} without a licence file, 4 under MPL-2.0 with source`); console.log(none.join('\n'));

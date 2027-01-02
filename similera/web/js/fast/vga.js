// The VGA monitor of Celox's live runs: the capture model of core/src/boardsim/models/vga.v, step by step, fed with the changes the fast engine
// lists. Same modes (read from the generated testbench), same files: DIR/f<n>.txt (a row per line, three hex digits per pixel) and the lines of
// DIR/index.txt ("frame n t_ns mode", "unknown t_ns lines line_hz"), so the board pane shows them as it shows those of Icarus.
// Times are in ns. Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
const HEX = [...'0123456789abcdef'].map((c) => c.charCodeAt(0)), X = 'x'.charCodeAt(0), NL = 10;
// a sample at the very time of a change still sees the old value (the change is a nonblocking assignment, after the sample)
const TIE = 1e-4;

// The monitor of the testbench text: { dir, rgb: [12 bit names or null], hs, vs, modes, tol, rest } or null; `rest` is the text without it.
export function readMonitor(text) {
  const i = /^ *similera_vga #\(\.DIR\("([^"]*)"\)\) \w+ \(\.rgb\(\{([^}]*)\}\), \.hs\((\S+)\), \.vs\((\S+)\)\);\r?\n/m.exec(text), m = /^module similera_vga #[\s\S]*?^endmodule\r?\n?/m.exec(text);
  if (!i || !m) return null;
  const rgb = i[2].split(',').map((x) => x.trim()).map((x) => (x === "1'b0" ? null : x));
  const modes = [...m[0].matchAll(/^ *pick\((\d+), (\d+), (\d+), (\d+), (\d+), (\d+), (\d+), ([\d.]+)\);/gm)].map((q) => q.slice(1).map(Number));
  const tol = /khz > \(1\.0 - ([\d.]+)\) \* f && khz < \(1\.0 \+ ([\d.]+)\) \* f && \(vframes < 2 \|\| vt == vtt\)/.exec(m[0]);
  if (rgb.length !== 12 || !modes.length || !tol || tol[1] !== tol[2]) return null;
  return { dir: i[1], rgb, hs: i[3], vs: i[4], modes, tol: +tol[1], rest: text.replace(i[0], '').replace(m[0], '') };
}

// write(name, bytes): a finished file of the folder (the index as a whole each time, after its frame). want(bytes): asked at the start of each
// frame; false leaves the frame out (its number stays free), which also saves the work of reading it.
export class Monitor {
  constructor({ modes, tol }, write, want = () => true) {
    Object.assign(this, { modes, tol, write, want, rgb: 0, bad: 0, hs: -1, vs: -1, hLast: 0, hHi: 0, hLo: 0, hStart: -1, line: 0, vLast: 0, vHi: 0, vLo: 0, hcnt: 0, vt: 0, vframes: 0, vNew: false, mode: -1, k: 0, n: 0, fno: -1, due: false, buf: null, x: -1, at: 0, index: '' });
  }
  // The levels from time t on: rgb (12 bits), bad (its unknown bits), hs and vs (0, 1, or -1 for unknown).
  change(t, rgb, bad, hs, vs) {
    this.advance(t);
    this.rgb = rgb; this.bad = bad;
    if (hs >= 0 && hs !== this.hs) this.hsync(t, hs);
    if (vs >= 0 && vs !== this.vs) this.vsync(t, vs);
  }
  // Everything before time t is known: take the samples up to it.
  advance(t) {
    if (this.due && t > this.hStart) this.row();
    if (this.x >= 0 && this.at <= t + TIE) this.sample(t);
  }
  hsync(t, hs) {
    if (this.hs === 1) this.hHi = t - this.hLast; else if (this.hs === 0) this.hLo = t - this.hLast;
    this.hs = hs; this.hLast = t;
    if (this.hHi > 0 && this.hLo > 0 && hs === (this.hHi < this.hLo ? 1 : 0)) {
      if (this.hStart >= 0) this.line = t - this.hStart;
      this.hStart = t; this.hcnt++;
      if (this.x < 0) this.due = true;   // a line that starts while the last one is still read is not seen, as in the model
    }
  }
  vsync(t, vs) {
    const d = t - this.vLast;
    if (this.vs === 1) this.vHi = d; else if (this.vs === 0) this.vLo = d;
    this.vs = vs; this.vLast = t;
    if (this.vHi > 0 && this.vLo > 0 ? vs === (this.vHi < this.vLo ? 1 : 0) : this.line > 0 && d > 50 * this.line) { this.vt = this.hcnt; this.hcnt = 0; this.vframes++; this.vNew = true; }
  }
  note(s) { this.index += s + '\n'; this.write('index.txt', new TextEncoder().encode(this.index)); }
  // a line has started
  row() {
    this.due = false;
    if (this.vNew) {
      this.vNew = false; this.k = 0;
      const khz = this.line > 0 ? 1e6 / this.line : 0;
      this.m = this.modes.find((q) => khz > (1 - this.tol) * q[7] && khz < (1 + this.tol) * q[7] && (this.vframes < 2 || this.vt === q[5]));
      if (this.m) this.fno = this.n++;
      else { this.fno = -1; if (this.vframes >= 2) this.note(`unknown ${Math.floor(this.hStart + TIE)} ${this.vt} ${Math.trunc(khz * 1000)}`); }
    } else this.k++;
    if (this.fno < 0 || !(this.line > 0)) return;
    const [, W, H, HT, HSB, , VSB] = this.m, y = this.k + 1 - VSB;
    if (y < 0 || y >= H) return;
    if (y === 0) { const size = (3 * W + 1) * H; this.buf = this.want(size) ? new Uint8Array(size) : null; }
    if (!this.buf) return;
    this.p = (3 * W + 1) * y; this.x = 0; this.W = W; this.tp = this.line / HT; this.t0 = this.hStart + (HSB + 0.5) * this.tp; this.at = this.t0; this.lastRow = y === H - 1;
  }
  // the pixels whose middle is not after t
  sample(t) {
    const { buf, W, tp, t0, rgb, bad } = this, lim = t + TIE; let { x, p, at } = this;
    const a = bad & 0xf00 ? X : HEX[rgb >> 8], b = bad & 0xf0 ? X : HEX[rgb >> 4 & 15], c = bad & 15 ? X : HEX[rgb & 15];
    while (x < W && at <= lim) { buf[p] = a; buf[p + 1] = b; buf[p + 2] = c; p += 3; x++; at = t0 + x * tp; }
    this.p = p; this.x = x; this.at = at;
    if (x < W) return;
    buf[p] = NL; this.x = -1;
    if (this.lastRow) { this.buf = null; this.write(`f${this.fno}.txt`, buf); this.note(`frame ${this.fno} ${Math.floor(t0 + (W - 1) * tp + TIE)} ${this.m[0]}`); }
  }
}

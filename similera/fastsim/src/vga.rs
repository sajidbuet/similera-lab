//! The VGA monitor of the live board run: the capture model of `core/src/boardsim/models/vga.v`, fed with the changes the engine lists.
//! Port of `web/js/fast/vga.js`; the same files: `f<n>.txt` and the lines of `index.txt`. Times are in ns.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

/// A sample at the very time of a change still sees the old value (the change is a nonblocking assignment, after the sample).
const TIE: f64 = 1e-4;
const HEX: &[u8; 16] = b"0123456789abcdef";

/// One mode: id, width, height, clocks a line, hsync+back porch, lines a frame, vsync+back porch, line rate in kHz.
pub type Mode = [f64; 8];

pub struct Monitor<F: FnMut(&str, &[u8])> {
    modes: Vec<Mode>, tol: f64, write: F,
    rgb: u32, bad: u32, hs: i8, vs: i8, h_last: f64, h_hi: f64, h_lo: f64, h_start: f64, line: f64, v_last: f64, v_hi: f64, v_lo: f64,
    hcnt: u32, vt: u32, vframes: u32, v_new: bool, mode: usize, k: i64, n: i64, fno: i64, due: bool, buf: Vec<u8>, have: bool,
    x: i64, at: f64, p: usize, w: i64, tp: f64, t0: f64, last_row: bool,
    /// Asked at the start of each picture: false leaves it out (its number stays free), which also saves the work of reading it.
    pub want: bool,
}

/// `write(name, bytes)`: a finished picture `f<n>.txt`, or a new line for the end of `index.txt`.
impl<F: FnMut(&str, &[u8])> Monitor<F> {
    pub fn new(modes: Vec<Mode>, tol: f64, write: F) -> Self {
        Monitor { modes, tol, write, rgb: 0, bad: 0, hs: -1, vs: -1, h_last: 0.0, h_hi: 0.0, h_lo: 0.0, h_start: -1.0, line: 0.0, v_last: 0.0, v_hi: 0.0, v_lo: 0.0,
            hcnt: 0, vt: 0, vframes: 0, v_new: false, mode: 0, k: 0, n: 0, fno: -1, due: false, buf: vec![], have: false, x: -1, at: 0.0, p: 0, w: 0, tp: 0.0, t0: 0.0, last_row: false, want: true }
    }
    /// The levels from time `t` on: rgb (12 bits), `bad` (its unknown bits), hs and vs (0, 1, or -1 for unknown).
    pub fn change(&mut self, t: f64, rgb: u32, bad: u32, hs: i8, vs: i8) {
        self.advance(t);
        self.rgb = rgb; self.bad = bad;
        if hs >= 0 && hs != self.hs { self.hsync(t, hs); }
        if vs >= 0 && vs != self.vs { self.vsync(t, vs); }
    }
    /// Everything before time `t` is known: take the samples up to it.
    pub fn advance(&mut self, t: f64) {
        if self.due && t > self.h_start { self.row(); }
        if self.x >= 0 && self.at <= t + TIE { self.sample(t); }
    }
    fn hsync(&mut self, t: f64, hs: i8) {
        if self.hs == 1 { self.h_hi = t - self.h_last } else if self.hs == 0 { self.h_lo = t - self.h_last }
        self.hs = hs; self.h_last = t;
        if self.h_hi > 0.0 && self.h_lo > 0.0 && hs == (self.h_hi < self.h_lo) as i8 {
            if self.h_start >= 0.0 { self.line = t - self.h_start; }
            self.h_start = t; self.hcnt += 1;
            if self.x < 0 { self.due = true; } // a line that starts while the last one is still read is not seen, as in the model
        }
    }
    fn vsync(&mut self, t: f64, vs: i8) {
        let d = t - self.v_last;
        if self.vs == 1 { self.v_hi = d } else if self.vs == 0 { self.v_lo = d }
        self.vs = vs; self.v_last = t;
        let start = if self.v_hi > 0.0 && self.v_lo > 0.0 { vs == (self.v_hi < self.v_lo) as i8 } else { self.line > 0.0 && d > 50.0 * self.line };
        if start { self.vt = self.hcnt; self.hcnt = 0; self.vframes += 1; self.v_new = true; }
    }
    fn note(&mut self, mut s: String) { s.push('\n'); (self.write)("index.txt", s.as_bytes()); }
    /// Pictures begun so far, left out or not, and the time of one in ns (0: not known yet).
    pub fn pictures(&self) -> (i64, f64) { (self.n, self.line * self.vt as f64) }
    /// A line has started.
    fn row(&mut self) {
        self.due = false;
        if self.v_new {
            self.v_new = false; self.k = 0;
            let khz = if self.line > 0.0 { 1e6 / self.line } else { 0.0 };
            match self.modes.iter().position(|q| khz > (1.0 - self.tol) * q[7] && khz < (1.0 + self.tol) * q[7] && (self.vframes < 2 || self.vt as f64 == q[5])) {
                Some(i) => { self.mode = i; self.fno = self.n; self.n += 1; }
                None => { self.fno = -1; if self.vframes >= 2 { self.note(format!("unknown {} {} {}", (self.h_start + TIE).floor(), self.vt, (khz * 1000.0).trunc())); } }
            }
        } else { self.k += 1; }
        if self.fno < 0 || self.line <= 0.0 { return; }
        let m = self.modes[self.mode]; let (w, h, y) = (m[1] as i64, m[2] as i64, self.k + 1 - m[6] as i64);
        if y < 0 || y >= h { return; }
        if y == 0 { self.have = self.want; if self.have { self.buf.clear(); self.buf.resize(((3 * w + 1) * h) as usize, 0); } }
        if !self.have { return; }
        self.p = ((3 * w + 1) * y) as usize; self.x = 0; self.w = w; self.tp = self.line / m[3]; self.t0 = self.h_start + (m[4] + 0.5) * self.tp; self.at = self.t0; self.last_row = y == h - 1;
    }
    /// The pixels whose middle is not after `t`.
    fn sample(&mut self, t: f64) {
        let lim = t + TIE; let hex = |sh: u32| if self.bad >> sh & 15 != 0 { b'x' } else { HEX[(self.rgb >> sh & 15) as usize] };
        let px = [hex(8), hex(4), hex(0)]; let (mut x, mut p, mut at) = (self.x, self.p, self.at);
        while x < self.w && at <= lim { self.buf[p..p + 3].copy_from_slice(&px); p += 3; x += 1; at = self.t0 + x as f64 * self.tp; }
        self.p = p; self.x = x; self.at = at;
        if x < self.w { return; }
        self.buf[p] = b'\n'; self.x = -1;
        if self.last_row {
            self.have = false; let name = format!("f{}.txt", self.fno); (self.write)(&name, &self.buf);
            self.note(format!("frame {} {} {}", self.fno, (self.t0 + (self.w - 1) as f64 * self.tp + TIE).floor(), self.modes[self.mode][0]));
        }
    }
}

/// Collects the watched ports into the monitor's word {hs, vs, R, G, B}.
pub struct Feed { bits: Vec<Vec<(u32, u32)>>, last: Vec<(u32, u32)>, word: Vec<(u32, u32)>, first: bool }
impl Feed {
    pub fn new(bits: Vec<Vec<(u32, u32)>>) -> Self { let n = bits.len(); Feed { bits, last: vec![(0, 0); n], word: vec![(0, 0); n], first: true } }
    /// `rec`: value and unknown plane (8 bytes each) of every port.
    pub fn feed<F: FnMut(&str, &[u8])>(&mut self, t: f64, rec: &[u8], mon: &mut Monitor<F>) {
        let mut ch = self.first; self.first = false; let rd = |o: usize| u32::from_le_bytes(rec[o..o + 4].try_into().unwrap());
        for i in 0..self.bits.len() {
            let now = (rd(16 * i), rd(16 * i + 8)); if now == self.last[i] && !ch { continue; }
            ch = true; self.last[i] = now; let mut w = (0, 0);
            for &(k, to) in &self.bits[i] { w.0 |= (now.0 >> k & 1) << to; w.1 |= (now.1 >> k & 1) << to; }
            self.word[i] = w;
        }
        if !ch { return; }
        let (w, x) = self.word.iter().fold((0, 0), |a, b| (a.0 | b.0, a.1 | b.1)); let lv = |b: u32| if x >> b & 1 != 0 { -1 } else { (w >> b & 1) as i8 };
        mon.change(t, w & 0xfff, x & 0xfff, lv(13), lv(12));
    }
}

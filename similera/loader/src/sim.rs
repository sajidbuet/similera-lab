// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! A model of an FT2232H in MPSSE mode wired to a 7-series TAP, for tests without hardware. It decodes the MPSSE byte stream the loader
//! writes, clocks a TAP state machine with it, and models the configuration port as UG470 v1.17 describes it: a 6-bit IR whose capture value
//! is `DONE INIT ISC_ENABLED ISC_DONE 0 1` (Table 10-3), the instructions of Table 10-2, an IDCODE register, a 1-bit BYPASS register, and
//! CFG_IN taking the bitstream MSB first (Table 10-4 note 2).
//!
//! What the model **proves**: that the loader's command stream, TMS paths, bit order, wait times and clock counts satisfy UG470's table *as
//! modelled here*. What it **cannot prove**: that the real chip decodes the same opcodes the same way (edge conventions, read alignment): those
//! come from AN_108 as used by openFPGALoader and are exercised by the hardware plan (tests/hw/d2xx-loader.md). Nothing here programs a board.
use crate::mpsse::*;
use crate::tap::{self, Tap};
use crate::transport::{LdrError, Transport};
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct SimCfg {
    /// the IDCODE the TAP shifts out (raw, with revision)
    pub idcode: u32,
    /// no device on the chain: TDO stays at `stuck_tdo`
    pub no_fpga: bool,
    pub stuck_tdo: bool,
    /// the chip does not answer MPSSE commands at all (wrong channel)
    pub mute: bool,
    /// BYPASS captures that must follow JPROGRAM before INIT reads 1
    pub init_after_polls: u32,
    /// configuration data the device must receive (compared bit for bit); `None` accepts any non-empty data
    pub expect: Option<Vec<u8>>,
    /// a Gowin GW1N chip behind Sipeed's USB firmware instead: 8-bit instructions, its status register, and no command but plain shifts,
    /// the divisor, loop-back off, the low pins and "send now"
    pub gowin: Option<GowinSim>,
}

#[derive(Clone, Debug, Default)]
pub struct GowinSim {
    /// the sum the chip's user code shows when it holds the right data
    pub checksum: u16,
    /// status reads until the erase is over
    pub erase_polls: u32,
    /// the chip never leaves this step (for the error paths)
    pub stuck: bool,
    /// bytes the USB chip still takes as data of a block that an ended program left unfinished
    pub owed: usize,
    /// an interrupted load left the chip with a CRC error and not ready: no design starts until the restart (0x3C)
    pub wedged: bool,
}

/// The state of the Gowin model (the instructions as in `gowin.rs`).
#[derive(Clone, Debug, Default)]
struct GowinState { edit: bool, leave: bool, erase: Option<u32>, erased: bool, write: bool, ended: bool, sum: Option<u32>, done: bool, started: bool }

impl Default for SimCfg { fn default() -> SimCfg { SimCfg { idcode: 0x1363_1093, no_fpga: false, stuck_tdo: true, mute: false, init_after_polls: 3, expect: None, gowin: None } } }

#[derive(Clone, Debug, Default)]
pub struct SimStats {
    /// instructions latched at UPDATE-IR, in order
    pub ir_log: Vec<u8>,
    /// TCK cycles spent in Run-Test/Idle between the INIT bit being seen high and the CFG_IN instruction being latched
    pub rti_clocks_before_cfg_in: u64,
    /// bits shifted into CFG_IN, first bit first
    pub cfg_bits: Vec<bool>,
    /// RTI clocks after JSTART was latched
    pub rti_clocks_after_jstart: u64,
    pub init_seen: bool,
    pub done: bool,
    pub tms_pin_writes: u32,
    pub tck_total: u64,
    /// commands the USB chip does not know (Gowin model)
    pub refused: Vec<u8>,
    /// clocks in Run-Test/Idle after each instruction were at least 6 (Gowin model)
    pub short_idle: u32,
}

pub struct SimFpga {
    pub cfg: SimCfg,
    pub stats: SimStats,
    pub tck_hz: u64,
    state: Tap,
    ir: u8,
    ir_sr: u8,
    dr_sr: u64,
    dr_len: usize,
    tms_pin: bool,
    tdi_pin: bool,
    jprogram_seen: bool,
    polls_since_jprogram: u32,
    init: bool,
    g: GowinState,
    idle: u32,
    cfg_ok: bool,
    cfg_wait: bool,
    jstart_latched: bool,
    pending: Vec<u8>,
    out: VecDeque<u8>,
    pub write_log: Vec<Vec<u8>>,
}

impl SimFpga {
    pub fn new(cfg: SimCfg) -> SimFpga {
        let first = if cfg.gowin.is_some() { 0x11 } else { IDCODE_IR };
        SimFpga { g: GowinState::default(), idle: 6, cfg, stats: SimStats::default(), tck_hz: 6_000_000, state: Tap::TestLogicReset, ir: first, ir_sr: 0, dr_sr: 0, dr_len: 32, tms_pin: true, tdi_pin: true,
            jprogram_seen: false, polls_since_jprogram: 0, init: false, cfg_ok: true, cfg_wait: false, jstart_latched: false, pending: vec![], out: VecDeque::new(), write_log: vec![] }
    }

    pub fn tap_state(&self) -> Tap { self.state }

    fn ir_capture(&self) -> u8 {
        let done = self.stats.done as u8;
        0b01 | (self.jstart_latched as u8) << 2 & 0 | (self.init as u8) << 4 | done << 5
    }

    fn tdo(&self) -> bool {
        if self.cfg.no_fpga { return self.cfg.stuck_tdo; }
        match self.state { Tap::ShiftIr => self.ir_sr & 1 == 1, Tap::ShiftDr => self.dr_sr & 1 == 1, _ => false }
    }

    /// One TCK: TDO is sampled at the rising edge, then the TAP moves (and shifts, when in a Shift state).
    fn clock(&mut self, tms: bool, tdi: bool) -> bool {
        let tdo = self.tdo();
        self.stats.tck_total += 1;
        match self.state {
            Tap::ShiftIr => { self.ir_sr = (self.ir_sr >> 1) | ((tdi as u8) << if self.cfg.gowin.is_some() { 7 } else { 5 }); }
            Tap::ShiftDr => {
                if self.cfg.gowin.is_some() { if self.ir == 0x17 && self.g.write { self.stats.cfg_bits.push(tdi); } }
                else if self.ir == CFG_IN_IR { self.stats.cfg_bits.push(tdi); }
                self.dr_sr = (self.dr_sr >> 1) | ((tdi as u64) << (self.dr_len - 1));
            }
            Tap::RunTestIdle => {
                self.idle += 1;
                if self.cfg_wait { self.stats.rti_clocks_before_cfg_in += 1; }
                if self.jstart_latched { self.stats.rti_clocks_after_jstart += 1; self.try_finish(); }
            }
            _ => {}
        }
        let n = tap::next(self.state, tms);
        self.state = n;
        match n {
            Tap::TestLogicReset => { self.ir = if self.cfg.gowin.is_some() { 0x11 } else { IDCODE_IR }; }
            Tap::CaptureDr if self.cfg.gowin.is_some() => { self.dr_len = 32; self.dr_sr = self.gowin_register() as u64; }
            Tap::UpdateDr if self.cfg.gowin.is_some() => if self.ir == 0x0A { self.g.sum = Some(self.dr_sr as u32); },
            Tap::UpdateIr if self.cfg.gowin.is_some() => { self.gowin_latch(self.ir_sr); }
            Tap::CaptureIr => {
                self.polls_since_jprogram += self.jprogram_seen as u32;
                if self.jprogram_seen && !self.init && self.polls_since_jprogram > self.cfg.init_after_polls { self.init = true; self.stats.init_seen = true; self.cfg_wait = true; self.stats.rti_clocks_before_cfg_in = 0; }
                self.ir_sr = self.ir_capture();
            }
            Tap::CaptureDr => match self.ir {
                IDCODE_IR => { self.dr_sr = self.cfg.idcode as u64; self.dr_len = 32; }
                CFG_IN_IR => { self.dr_sr = 0; self.dr_len = 32; }
                _ => { self.dr_sr = 0; self.dr_len = 1; }
            },
            Tap::UpdateIr => { self.latch(self.ir_sr & 0x3F); }
            _ => {}
        }
        tdo
    }

    fn gowin_register(&mut self) -> u32 {
        let c = self.cfg.gowin.clone().unwrap_or_default();
        match self.ir {
            0x11 => self.cfg.idcode,
            0x13 => if self.g.done { c.checksum as u32 } else { 0 },
            0x41 => {
                if let Some(n) = &mut self.g.erase { if *n == 0 && !c.stuck { self.g.erase = None; self.g.erased = true; self.stats.cfg_bits.clear(); self.g.done = false; self.g.started = false; } else { *n = n.saturating_sub(1); } }
                (self.g.edit as u32) << 7 | (self.g.erased as u32) << 5 | (self.g.done as u32) << 13 | (self.g.started as u32) << 14 | 1 << 15 | (c.wedged as u32) << 10
            }
            _ => 0,
        }
    }

    fn gowin_latch(&mut self, ir: u8) {
        if self.idle < 6 { self.stats.short_idle += 1; }
        self.idle = 0;
        self.ir = ir;
        self.stats.ir_log.push(ir);
        let g = &mut self.g;
        match ir {
            0x15 => { g.edit = true; g.leave = false; }
            0x3C => if let Some(c) = &mut self.cfg.gowin { c.wedged = false; },
            0x3A => g.leave = true,
            0x02 if g.leave => {
                g.leave = false; g.edit = false; g.write = false;
                if std::mem::take(&mut g.ended) {
                    let bytes: Vec<u8> = self.stats.cfg_bits.chunks(8).map(|c| c.iter().fold(0u8, |a, b| (a << 1) | *b as u8)).collect();
                    // as the real chip: DONE also with data missing, but the design does not start
                    g.done = !bytes.is_empty() && g.sum == self.cfg.gowin.as_ref().map(|c| c.checksum as u32);
                    g.started = g.done && !self.cfg.gowin.as_ref().map_or(false, |c| c.wedged) && self.cfg.expect.as_ref().map_or(true, |e| *e == bytes);
                    self.stats.done = g.started;
                }
            }
            0x05 if g.edit => { g.erased = false; g.erase = Some(self.cfg.gowin.as_ref().map_or(0, |c| c.erase_polls)); }
            // the data are taken only by an erased chip, from the first address
            0x12 if g.edit => g.write = g.erased,
            0x08 if g.edit => g.ended = true,
            _ => {}
        }
    }

    fn latch(&mut self, ir: u8) {
        self.ir = ir;
        self.stats.ir_log.push(ir);
        match ir {
            JPROGRAM_IR => { self.jprogram_seen = true; self.polls_since_jprogram = 0; self.init = false; self.cfg_wait = false; self.cfg_ok = true; self.stats.cfg_bits.clear(); self.stats.done = false; self.jstart_latched = false; self.stats.init_seen = false; }
            CFG_IN_IR => {
                // CFG_IN accepted only after INIT was seen and at least 10 ms of TCK went by (note 1 of Table 10-4)
                let need = (self.tck_hz as f64 * 0.010) as u64;
                self.cfg_ok = self.init && self.stats.rti_clocks_before_cfg_in >= need;
                self.cfg_wait = false;
            }
            JSTART_IR => { self.jstart_latched = true; self.stats.rti_clocks_after_jstart = 0; }
            _ => {}
        }
    }

    /// DONE rises when JSTART was followed by 2,000 TCK cycles and the data received is exactly the expected configuration data.
    fn try_finish(&mut self) {
        if self.stats.done || !self.cfg_ok || self.stats.rti_clocks_after_jstart < 2000 { return; }
        let bits = &self.stats.cfg_bits;
        if bits.is_empty() || bits.len() % 8 != 0 { return; }
        let bytes: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0u8, |a, b| (a << 1) | *b as u8)).collect(); // first bit = MSB of the byte
        let ok = match &self.cfg.expect { Some(e) => *e == bytes, None => true };
        if ok { self.stats.done = true; }
    }

    // ---- MPSSE decoding ------------------------------------------------------------------------------------------------------

    fn feed(&mut self, data: &[u8]) {
        self.pending.extend_from_slice(data);
        let mut p = 0usize;
        while p < self.pending.len() {
            match self.parse_one(p) { Some(n) => p += n, None => break }
        }
        self.pending.drain(..p);
    }

    /// Executes the command at `pending[p..]` when it is complete; returns its length.
    fn parse_one(&mut self, p: usize) -> Option<usize> {
        let b = self.pending.clone();
        let op = b[p];
        let need = |n: usize| -> Option<()> { if b.len() >= p + n { Some(()) } else { None } };
        if self.cfg.gowin.is_some() && (op & 0x80 != 0 && ![SET_BITS_LOW, LOOPBACK_END, SEND_IMMEDIATE, TCK_DIVISOR].contains(&op)) { self.stats.refused.push(op); return Some(1); }
        match op {
            SET_BITS_LOW => { need(3)?; self.tms_pin = b[p + 1] & 0x08 != 0; self.tdi_pin = b[p + 1] & 0x02 != 0; self.stats.tms_pin_writes += 1; Some(3) }
            SET_BITS_HIGH => { need(3)?; Some(3) }
            GET_BITS_LOW | GET_BITS_HIGH => { self.out.push_back(0); Some(1) }
            LOOPBACK_START | LOOPBACK_END | SEND_IMMEDIATE | DIS_DIV_5 | EN_DIV_5 | EN_3PHASE | DIS_3PHASE | DIS_ADAPTIVE => Some(1),
            TCK_DIVISOR => { need(3)?; let div = b[p + 1] as u64 | (b[p + 2] as u64) << 8; self.tck_hz = 60_000_000 / ((1 + div) * 2); Some(3) }
            CLK_BITS => { need(2)?; for _ in 0..=b[p + 1] as usize { let (t, d) = (self.tms_pin, self.tdi_pin); self.clock(t, d); } Some(2) }
            CLK_BYTES => { need(3)?; let n = (b[p + 1] as usize | (b[p + 2] as usize) << 8) + 1; for _ in 0..n * 8 { let (t, d) = (self.tms_pin, self.tdi_pin); self.clock(t, d); } Some(3) }
            o if o & 0x80 == 0 => {
                let lsb = o & LSB != 0;
                let read = o & DO_READ != 0;
                let write = o & DO_WRITE != 0;
                if o & WRITE_TMS != 0 {
                    need(3)?;
                    let n = b[p + 1] as usize + 1;
                    let d = b[p + 2];
                    let tdi = d & 0x80 != 0;
                    let mut v = 0u8;
                    for i in 0..n { let tms = (d >> i) & 1 == 1; let tdo = self.clock(tms, tdi); self.tms_pin = tms; self.tdi_pin = tdi; if tdo { v |= 1 << i; } }
                    if read { self.out.push_back(v << (8 - n)); }
                    Some(3)
                } else if o & BITMODE != 0 {
                    need(if write { 3 } else { 2 })?;
                    let n = b[p + 1] as usize + 1;
                    let d = if write { b[p + 2] } else { 0 };
                    let mut v = 0u8;
                    for i in 0..n {
                        let tdi = if write { if lsb { (d >> i) & 1 == 1 } else { (d >> (7 - i)) & 1 == 1 } } else { self.tdi_pin };
                        let tdo = self.clock(self.tms_pin, tdi);
                        self.tdi_pin = tdi;
                        if tdo { v |= if lsb { 1 << i } else { 0x80 >> i }; }
                    }
                    if read { self.out.push_back(v << (8 - n)); }
                    Some(if write { 3 } else { 2 })
                } else {
                    need(3)?;
                    let n = (b[p + 1] as usize | (b[p + 2] as usize) << 8) + 1;
                    let hdr = 3;
                    if write { need(hdr + n)?; }
                    let mut replies = Vec::new();
                    // the USB chip of a Tang Nano loses what is over 1024 bytes (measured)
                    for k in 0..if self.cfg.gowin.is_some() { n.min(1024) } else { n } {
                        let d = if write { b[p + hdr + k] } else { 0 };
                        let mut v = 0u8;
                        for i in 0..8 {
                            let tdi = if write { if lsb { (d >> i) & 1 == 1 } else { (d >> (7 - i)) & 1 == 1 } } else { self.tdi_pin };
                            let tdo = self.clock(self.tms_pin, tdi);
                            self.tdi_pin = tdi;
                            if tdo { v |= if lsb { 1 << i } else { 0x80 >> i }; }
                        }
                        replies.push(v);
                    }
                    if read { self.out.extend(replies); }
                    Some(hdr + if write { n } else { 0 })
                }
            }
            other => { self.out.push_back(0xFA); self.out.push_back(other); Some(1) }
        }
    }
}

const IDCODE_IR: u8 = 0x09;
const CFG_IN_IR: u8 = 0x05;
const JPROGRAM_IR: u8 = 0x0B;
const JSTART_IR: u8 = 0x0C;

impl Transport for SimFpga {
    fn write(&mut self, data: &[u8]) -> Result<(), LdrError> {
        self.write_log.push(data.to_vec());
        if self.cfg.mute { return Ok(()); }
        let skip = self.cfg.gowin.as_mut().map_or(0, |g| { let k = g.owed.min(data.len()); g.owed -= k; k });
        self.feed(&data[skip..]);
        Ok(())
    }
    fn read(&mut self, n: usize) -> Result<Vec<u8>, LdrError> {
        if self.out.len() < n { return Err(LdrError::Io { what: format!("read {n} bytes, {} queued", self.out.len()), code: 4 }); }
        Ok((0..n).map(|_| self.out.pop_front().unwrap()).collect())
    }
    fn purge(&mut self) -> Result<(), LdrError> { self.out.clear(); Ok(()) }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! IDCODE detect and the SRAM load of a 7-series FPGA over JTAG, following AMD UG470 v1.17 Table 10-4 "Single Device Configuration
//! Sequence" and its notes (read 2026-12-06, https://docs.amd.com/api/khub/documents/FOs3lXmlcWxBhTIFxVKyGA/content).
//!
//! Deviations from the table, each deliberate and checked against the table's own notes: (1) after JPROGRAM the loader ends the IR scan in
//! Run-Test/Idle (through UPDATE-IR) and then loads BYPASS until the INIT bit of the captured IR rises, which is note 3's recipe; the table's
//! step 7 (five TMS ones) is not used. (2) The wait of step 8 is 10 ms **at the real TCK** (note 1 gives 10 ms as the minimum and 10,000 cycles
//! as the 1 MHz example), plus 20 % margin, never fewer than 10,000 cycles. (3) JSTART is followed by 2,000 TCK cycles in Run-Test/Idle (step 24)
//! and then Test-Logic-Reset (step 25); DONE is read afterwards from the captured IR (Table 10-3, bit 5).
use crate::bitfile::BitFile;
use crate::gowin::{self, FsFile};
use crate::idcode;
use crate::jtag::{Cable, Jtag};
use crate::tap::Tap;
use crate::transport::{LdrError, Transport};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// IR length of monolithic 7-series devices (UG470 Table 10-2 text).
pub const IR_LEN: usize = 6;
pub const IDCODE: u32 = 0x09;
pub const CFG_IN: u32 = 0x05;
pub const JPROGRAM: u32 = 0x0B;
pub const JSTART: u32 = 0x0C;
pub const BYPASS: u32 = 0x3F;
/// IR capture bits (Table 10-3): IR[1:0] = 01, IR[2] ISC_DONE, IR[3] ISC_ENABLED, IR[4] INIT, IR[5] DONE.
pub const IR_INIT: u32 = 1 << 4;
pub const IR_DONE: u32 = 1 << 5;
/// Default TCK. The value openFPGALoader uses is 6 MHz (its default frequency, `--freq`); that is what the measured loads used.
pub const DEFAULT_TCK_HZ: u32 = 6_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct DetectInfo { pub raw_idcode: u32, pub idcode: u32, pub part: Option<&'static str>, pub tck_hz: u32 }

#[derive(Clone, Debug, PartialEq)]
pub enum Phase { Clearing, Sending, Starting, Done }

#[derive(Clone, Debug)]
pub struct Progress { pub phase: Phase, pub bytes_done: usize, pub bytes_total: usize }

#[derive(Clone, Debug, PartialEq)]
pub struct LoadReport { pub bytes: usize, pub secs: f32, pub ir_status: u32, pub init_polls: u32, pub tck_hz: u32 }

/// What the GUI and the CLI call. The openFPGALoader route stays the `hw::Loader` of the core; the D2XX route implements this trait.
pub trait Programmer {
    fn backend(&self) -> &'static str;
    fn detect(&mut self) -> Result<DetectInfo, LdrError>;
    fn load(&mut self, bit: &BitFile, progress: &mut dyn FnMut(Progress), cancel: &AtomicBool) -> Result<LoadReport, LdrError>;
    /// A Gowin chip and its `.fs` file; `ir_status` of the report is the chip's status register.
    fn load_gowin(&mut self, fs: &FsFile, progress: &mut dyn FnMut(Progress), cancel: &AtomicBool) -> Result<LoadReport, LdrError>;
}

pub struct JtagProgrammer<T: Transport> { pub j: Jtag<T>, pub tck_hz: u32, ready: bool, name: &'static str }

impl<T: Transport> JtagProgrammer<T> {
    pub fn new(t: T, tck_hz: u32, name: &'static str) -> JtagProgrammer<T> { JtagProgrammer::with_cable(t, Cable::Digilent, tck_hz, name) }
    pub fn with_cable(t: T, cable: Cable, tck_hz: u32, name: &'static str) -> JtagProgrammer<T> { JtagProgrammer { j: Jtag::with_cable(t, cable), tck_hz, ready: false, name } }

    fn ensure_init(&mut self) -> Result<(), LdrError> { if !self.ready { self.j.init(self.tck_hz)?; self.ready = true; } Ok(()) }

    /// Clock cycles for `ms` milliseconds at the real TCK, +20 %, at least `min`.
    fn cycles_for_ms(&self, ms: u32, min: u32) -> u32 { (((self.j.tck_hz as u64 * ms as u64) / 1000) * 12 / 10).max(min as u64) as u32 }
}

impl<T: Transport> Programmer for JtagProgrammer<T> {
    fn backend(&self) -> &'static str { self.name }

    /// Reads the IDCODE: reset to Test-Logic-Reset (where the IDCODE instruction is selected by default, IEEE 1149.1), shift 32 bits out.
    /// A single device on the chain is assumed (the Nexys A7 has only the FPGA on its JTAG chain: **not verified here**, schematic not read).
    fn detect(&mut self) -> Result<DetectInfo, LdrError> {
        self.ensure_init()?;
        self.j.go_tlr()?;
        // explicit IDCODE instruction (also right when the TLR default was left); on a Tang board the reset alone selects it, whatever the
        // length of the chip's instructions
        if self.j.cable == Cable::Digilent { self.j.shift_ir(IDCODE, IR_LEN, false, Tap::RunTestIdle)?; }
        let r = self.j.shift_dr(&[0xFF; 4], 32, true, true, Tap::RunTestIdle)?;
        let raw = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        self.j.go_tlr()?;
        if !idcode::plausible(raw) { return Err(LdrError::NoFpgaOnChain { raw_idcode: raw }); }
        Ok(DetectInfo { raw_idcode: raw, idcode: idcode::masked(raw), part: idcode::part(raw), tck_hz: self.j.tck_hz })
    }

    fn load(&mut self, bit: &BitFile, progress: &mut dyn FnMut(Progress), cancel: &AtomicBool) -> Result<LoadReport, LdrError> {
        let t0 = Instant::now();
        self.ensure_init()?;
        let total = bit.data.len();
        let mut prog = |phase: Phase, done: usize| progress(Progress { phase, bytes_done: done, bytes_total: total });
        prog(Phase::Clearing, 0);
        // steps 1-7: reset, JPROGRAM
        self.j.go_tlr()?;
        self.j.shift_ir(JPROGRAM, IR_LEN, false, Tap::RunTestIdle)?;
        // note 3: BYPASS until INIT (IR[4]) is 1
        let mut polls = 0u32;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let ir = self.j.shift_ir(BYPASS, IR_LEN, true, Tap::RunTestIdle)?;
            polls += 1;
            if ir & IR_INIT != 0 { break; }
            if Instant::now() > deadline { return Err(LdrError::ConfigNotDone { stage: "waiting for INIT after JPROGRAM".into(), ir_capture: ir as u8 }); }
            if cancel.load(Ordering::Relaxed) { self.j.go_tlr()?; return Err(LdrError::Cancelled); }
        }
        // step 8: at least 10 ms in Run-Test/Idle
        let wait = self.cycles_for_ms(10, 10_000);
        self.j.clocks(wait)?;
        // steps 9-12: CFG_IN
        self.j.shift_ir(CFG_IN, IR_LEN, false, Tap::RunTestIdle)?;
        // steps 13-18: the bitstream, MSB first (note 2), ending in Update-DR then Run-Test/Idle
        prog(Phase::Sending, 0);
        let mut stop = false;
        let sent = self.j.shift_dr_stream(&bit.data, Tap::RunTestIdle, &mut |done| {
            prog(Phase::Sending, done);
            if cancel.load(Ordering::Relaxed) { stop = true; return false; }
            true
        });
        if let Err(e) = sent { return Err(if stop { LdrError::Cancelled } else { e }); }
        // steps 19-25: JSTART, 2,000 clocks, reset
        prog(Phase::Starting, total);
        self.j.shift_ir(JSTART, IR_LEN, false, Tap::RunTestIdle)?;
        self.j.clocks(2000)?;
        self.j.go_tlr()?;
        // status: BYPASS scan captures IR (Table 10-3)
        let ir = self.j.shift_ir(BYPASS, IR_LEN, true, Tap::TestLogicReset)?;
        self.j.go_tlr()?;
        if ir & IR_DONE == 0 { return Err(LdrError::ConfigNotDone { stage: "after JSTART".into(), ir_capture: ir as u8 }); }
        prog(Phase::Done, total);
        Ok(LoadReport { bytes: total, secs: t0.elapsed().as_secs_f32(), ir_status: ir, init_polls: polls, tck_hz: self.j.tck_hz })
    }

    fn load_gowin(&mut self, fs: &FsFile, progress: &mut dyn FnMut(Progress), cancel: &AtomicBool) -> Result<LoadReport, LdrError> {
        let d = self.detect()?;
        if !gowin::is_gowin(d.raw_idcode) { return Err(LdrError::BitfileInvalid(format!("the bitstream is for a Gowin chip but the board has another one (IDCODE 0x{:07x}): nothing was sent", d.idcode))); }
        gowin::load(&mut self.j, d.raw_idcode, fs, progress, cancel)
    }
}

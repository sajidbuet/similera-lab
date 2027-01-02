// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! The SRAM load of a Gowin LittleBee FPGA (GW1N family: Tang Nano 9K) over JTAG, and the reader for its `.fs` bitstream file.
//!
//! The order of the instructions follows openFPGALoader's `Gowin::eraseSRAM`, `writeSRAM` and `checkCRC` (Apache-2.0, read 2027-01-02,
//! https://github.com/trabucayre/openFPGALoader/blob/master/src/gowin.cpp), which cites Gowin's TN653 and UG704; those two documents were not read here.
//! Only the SRAM is written: no instruction for the flash exists in this file, so the design is gone at power-off.
//!
//! The USB chip of these boards runs Sipeed's own firmware, not FTDI's: the cable set-up of [`crate::jtag::Cable::Sipeed`] sends it only plain shifts.
use crate::jtag::Jtag;
use crate::programmer::{LoadReport, Phase, Progress};
use crate::tap::Tap;
use crate::transport::{LdrError, Transport};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const IR_LEN: usize = 8;
pub const NOOP: u32 = 0x02;
pub const ERASE_SRAM: u32 = 0x05;
pub const XFER_DONE: u32 = 0x09;
pub const READ_IDCODE: u32 = 0x11;
pub const INIT_ADDR: u32 = 0x12;
pub const READ_USERCODE: u32 = 0x13;
pub const CONFIG_ENABLE: u32 = 0x15;
pub const XFER_WRITE: u32 = 0x17;
pub const CONFIG_DISABLE: u32 = 0x3A;
pub const STATUS_REGISTER: u32 = 0x41;
/// the checksum follows / the end of the configuration
pub const WRITE_CHECKSUM: u32 = 0x0A;
pub const CONFIG_END: u32 = 0x08;

pub const STATUS_CRC_ERROR: u32 = 1 << 0;
pub const STATUS_ID_FAILED: u32 = 1 << 2;
pub const STATUS_ERASED: u32 = 1 << 5;
pub const STATUS_EDIT_MODE: u32 = 1 << 7;
pub const STATUS_DONE: u32 = 1 << 13;
/// openFPGALoader calls it "Security Final". On the real chip it is set when the design has started; a load that lost data ended with DONE and the right
/// user code, but without this bit and without a running design (2027-01-02, 38 loads).
pub const STATUS_STARTED: u32 = 1 << 14;
/// Gone together with [`STATUS_CRC_ERROR`] set after some loads that were killed halfway; every later load then failed until the chip was restarted.
pub const STATUS_READY: u32 = 1 << 15;
/// openFPGALoader calls it "Non-JTAG Active". Set after some loads that followed a killed one: DONE, started and ready were set too, but the design did not run.
pub const STATUS_OTHER_PATH: u32 = 1 << 10;
/// Restart from the design stored on the board, as at power-on. Writes nothing.
pub const RELOAD: u32 = 0x3C;

/// Gowin's code in an IDCODE (bits 11 to 1).
pub const MANUFACTURER: u32 = 0x40D;
/// How long a status bit may take; the erase takes milliseconds.
const WAIT: Duration = Duration::from_secs(3);

/// A `.fs` file: lines of the characters 0 and 1, comment lines start with `/`.
#[derive(Clone, Debug, PartialEq)]
pub struct FsFile {
    /// the chip the file is for, as written in its header
    pub idcode: u32,
    /// every line of the file, the first character in the highest bit
    pub data: Vec<u8>,
    /// the sum the file ends with (command 0x0A); the chip's user code repeats it after the load
    pub checksum: u16,
}

pub fn parse(text: &str) -> Result<FsFile, LdrError> {
    let bad = |w: String| LdrError::BitfileInvalid(w);
    let (mut idcode, mut data, mut rows, mut left, mut checksum) = (None, Vec::new(), 0usize, 0usize, None);
    for (n, l) in text.lines().enumerate() {
        let l = l.trim_end();
        if l.is_empty() || l.starts_with('/') { continue; }
        if l.len() % 8 != 0 || !l.bytes().all(|c| c == b'0' || c == b'1') { return Err(bad(format!("line {} is not a row of 0 and 1 in whole bytes: this is not a Gowin .fs file, or it was cut off", n + 1))); }
        let row: Vec<u8> = l.as_bytes().chunks(8).map(|c| c.iter().fold(0u8, |a, b| a << 1 | (b - b'0'))).collect();
        if left > 0 { left -= 1; }
        else {
            let low = || row[row.len() - 4..].iter().fold(0u32, |a, b| a << 8 | *b as u32);
            match row[0] & 0x7F {
                0x06 if row.len() == 8 && rows == 0 => idcode = Some(low()),
                0x3B if row.len() == 4 && rows == 0 => { rows = (row[2] as usize) << 8 | row[3] as usize; left = rows; }
                0x0A if row.len() == 8 && rows > 0 => checksum = Some(low() as u16),
                _ => {}
            }
        }
        data.extend(row);
    }
    let idcode = idcode.ok_or_else(|| bad("no chip number in the file: this is not a Gowin .fs file".into()))?;
    if rows == 0 || left > 0 { return Err(bad(format!("the file has {} of its {rows} rows: it was cut off; run Generate Bitstream again", rows - left))); }
    Ok(FsFile { idcode, data, checksum: checksum.ok_or_else(|| bad("the file ends before its checksum; run Generate Bitstream again".into()))? })
}

pub fn read(path: &std::path::Path) -> Result<FsFile, LdrError> {
    let b = std::fs::read(path).map_err(|e| LdrError::BitfileInvalid(format!("cannot read {}: {e}", path.display())))?;
    parse(&String::from_utf8_lossy(&b))
}

pub fn is_gowin(raw_idcode: u32) -> bool { crate::idcode::manufacturer(raw_idcode) == MANUFACTURER }

fn command<T: Transport>(j: &mut Jtag<T>, c: u32) -> Result<(), LdrError> {
    j.shift_ir(c, IR_LEN, false, Tap::RunTestIdle)?;
    j.clocks(6)
}

fn register<T: Transport>(j: &mut Jtag<T>, c: u32) -> Result<u32, LdrError> {
    command(j, c)?;
    let r = j.shift_dr(&[0; 4], 32, true, true, Tap::RunTestIdle)?;
    Ok(u32::from_le_bytes([r[0], r[1], r[2], r[3]]))
}

pub fn status<T: Transport>(j: &mut Jtag<T>) -> Result<u32, LdrError> { register(j, STATUS_REGISTER) }
pub fn usercode<T: Transport>(j: &mut Jtag<T>) -> Result<u32, LdrError> { register(j, READ_USERCODE) }

fn wait_for<T: Transport>(j: &mut Jtag<T>, mask: u32, value: u32, stage: &str, polls: &mut u32) -> Result<(), LdrError> {
    let t0 = Instant::now();
    loop {
        let s = status(j)?;
        *polls += 1;
        if s & mask == value { return Ok(()); }
        if t0.elapsed() > WAIT { return Err(LdrError::GowinNotDone { stage: stage.into(), status: s }); }
    }
}

fn disable<T: Transport>(j: &mut Jtag<T>, polls: &mut u32) -> Result<(), LdrError> {
    command(j, CONFIG_DISABLE)?;
    command(j, NOOP)?;
    wait_for(j, STATUS_EDIT_MODE, 0, "leaving the configuration mode", polls)
}

/// Writes `fs` into the chip's SRAM. `raw_idcode`: the chip number just read; a file for another chip is refused before anything is sent.
/// What an interrupted load can leave behind: a new load does not clear it, a restart does (measured 2027-01-02).
fn stuck(s: u32) -> bool { s & (STATUS_CRC_ERROR | STATUS_OTHER_PATH) != 0 || s & STATUS_READY == 0 }

/// The design runs: all three marks set, and nothing of [`stuck`].
fn running(s: u32) -> bool { const ALL: u32 = STATUS_DONE | STATUS_STARTED | STATUS_READY; s & ALL == ALL && !stuck(s) }

/// Restarts the chip and waits until it is ready; a chip that does not get ready (nothing stored on the board) is no error here.
fn restart<T: Transport>(j: &mut Jtag<T>) -> Result<(), LdrError> {
    command(j, RELOAD)?;
    command(j, NOOP)?;
    j.go_tlr()?;
    let t = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(50));
        if !stuck(status(j)?) || t.elapsed() > Duration::from_millis(1500) { return Ok(()); }
    }
}

/// Loads the design; a chip that an interrupted load left stuck is restarted first, and once more if the load ends that way.
pub fn load<T: Transport>(j: &mut Jtag<T>, raw_idcode: u32, fs: &FsFile, progress: &mut dyn FnMut(Progress), cancel: &AtomicBool) -> Result<LoadReport, LdrError> {
    match load_once(j, raw_idcode, fs, progress, cancel) {
        Err(LdrError::GowinNotDone { status, .. }) if stuck(status) => load_once(j, raw_idcode, fs, progress, cancel),
        r => r,
    }
}

fn load_once<T: Transport>(j: &mut Jtag<T>, raw_idcode: u32, fs: &FsFile, progress: &mut dyn FnMut(Progress), cancel: &AtomicBool) -> Result<LoadReport, LdrError> {
    use crate::idcode::masked;
    if masked(raw_idcode) != masked(fs.idcode) { return Err(LdrError::BitfileInvalid(format!("the bitstream is for the chip 0x{:07x} but the board has 0x{:07x}: nothing was sent", masked(fs.idcode), masked(raw_idcode)))); }
    let t0 = Instant::now();
    let total = fs.data.len();
    let mut prog = |phase: Phase, done: usize| progress(Progress { phase, bytes_done: done, bytes_total: total });
    let mut polls = 0;
    prog(Phase::Clearing, 0);
    j.go_tlr()?;
    if stuck(status(j)?) { restart(j)?; }
    command(j, CONFIG_ENABLE)?;
    wait_for(j, STATUS_EDIT_MODE, STATUS_EDIT_MODE, "entering the configuration mode", &mut polls)?;
    command(j, ERASE_SRAM)?;
    command(j, NOOP)?;
    wait_for(j, STATUS_ERASED, STATUS_ERASED, "clearing the chip", &mut polls)?;
    command(j, XFER_DONE)?;
    command(j, NOOP)?;
    disable(j, &mut polls)?;
    if cancel.load(Ordering::Relaxed) { j.go_tlr()?; return Err(LdrError::Cancelled); }
    prog(Phase::Sending, 0);
    command(j, CONFIG_ENABLE)?;
    command(j, INIT_ADDR)?;
    command(j, XFER_WRITE)?;
    let mut stop = false;
    let sent = j.shift_dr_stream(&fs.data, Tap::RunTestIdle, &mut |done| {
        prog(Phase::Sending, done);
        if cancel.load(Ordering::Relaxed) { stop = true; }
        !stop
    });
    if let Err(e) = sent { return Err(if stop { LdrError::Cancelled } else { e }); }
    prog(Phase::Starting, total);
    command(j, WRITE_CHECKSUM)?;
    j.shift_dr(&(fs.checksum as u32).to_le_bytes(), 32, true, false, Tap::RunTestIdle)?;
    command(j, CONFIG_END)?;
    disable(j, &mut polls)?;
    let s = status(j)?;
    if !running(s) { j.go_tlr()?; return Err(LdrError::GowinNotDone { stage: "the start of the design".into(), status: s }); }
    // the sum the file ends with, as the chip has it: the end of the file arrived
    let u = usercode(j)?;
    j.go_tlr()?;
    if u as u16 != fs.checksum { return Err(LdrError::GowinNotDone { stage: format!("the checksum (the chip has 0x{:04x}, the file 0x{:04x})", u as u16, fs.checksum), status: s }); }
    prog(Phase::Done, total);
    Ok(LoadReport { bytes: total, secs: t0.elapsed().as_secs_f32(), ir_status: s, init_polls: polls, tck_hz: j.tck_hz })
}

/// A small `.fs` text for tests: header, `rows` rows of `row_bytes` bytes, checksum. Not a design.
pub fn fake_fs(idcode: u32, rows: usize, row_bytes: usize) -> String {
    let bits = |b: &[u8]| b.iter().map(|x| format!("{x:08b}")).collect::<String>() + "\n";
    let mut s = String::from("//a test file\n");
    s += &bits(&[0xFF; 20]); s += &bits(&[0xFF, 0xFF]); s += &bits(&[0xA5, 0xC3]);
    let i = idcode.to_be_bytes();
    s += &bits(&[0x06, 0, 0, 0, i[0], i[1], i[2], i[3]]);
    s += &bits(&[0x3B, 0x80, (rows >> 8) as u8, rows as u8]);
    // rows that look like header lines: they are data
    for r in 0..rows { s += &bits(&(0..row_bytes).map(|k| if k == 0 { [0x06, 0x3B, 0x0A, 0xF0][r % 4] } else { (r * 31 + k * 7) as u8 }).collect::<Vec<_>>()); }
    s += &bits(&[0xFF; 20]); s += &bits(&[0x0A, 0, 0, 0, 0, 0, 0xBE, 0xEF]); s += &bits(&[0x08, 0, 0, 0]);
    s + &bits(&[0xFF; 8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_read_to_its_end() {
        let t = fake_fs(0x1100_481B, 9, 8);
        let f = parse(&t).unwrap();
        assert_eq!((f.idcode, f.checksum), (0x1100_481B, 0xBEEF));
        assert_eq!(f.data.len(), 20 + 2 + 2 + 8 + 4 + 9 * 8 + 20 + 8 + 4 + 8);
        assert_eq!(&f.data[20..26], [0xFF, 0xFF, 0xA5, 0xC3, 0x06, 0x00]);
        assert_eq!(parse(&t.replace('\n', "\r\n")).unwrap(), f);
    }

    #[test]
    fn a_file_that_is_cut_off_or_of_another_kind_is_refused() {
        let t = fake_fs(0x1100_481B, 9, 8);
        let lines: Vec<&str> = t.lines().collect();
        for n in [0, 3, 5, 6, 10, 15] { assert!(matches!(parse(&lines[..n].join("\n")), Err(LdrError::BitfileInvalid(_))), "{n} lines"); }
        assert!(parse(&t[..t.len() / 2 + 3]).is_err());
        assert!(parse("PK\u{3}\u{4} something else").is_err());
    }
}

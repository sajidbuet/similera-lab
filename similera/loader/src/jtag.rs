// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! JTAG operations over an MPSSE transport: init and sync check, TAP navigation, IR and DR shifts, idle clocks.
//! Conventions (from AN_108/AN_135 as used by openFPGALoader, **to be confirmed on the chip**): data out on the falling edge, data in on the
//! rising edge; a bit-mode read of `k` bits returns them in the top `k` bits of the byte (first bit at bit `8-k`); TMS commands keep TDI at
//! bit 7 of their data byte.
use crate::mpsse::*;
use crate::tap::{self, Tap};
use crate::transport::{LdrError, Transport};

/// Pin set-up of the Digilent cable in openFPGALoader's table (`cable.hpp`, read 2026-12-06): ADBUS value 0xE8, direction 0xEB
/// (TCK = bit 0, TDI = bit 1, TDO = bit 2 input, TMS = bit 3; bits 5-7 outputs held high), ACBUS value 0x00, direction 0x60.
/// The Nexys A7 reference manual / schematic was **not read** (could not verify).
pub const PINS_LOW: (u8, u8) = (0xE8, 0xEB);
pub const PINS_HIGH: (u8, u8) = (0x00, 0x60);
/// Largest data block per MPSSE command and per write.
pub const CHUNK: usize = 16384;
/// The same for a Tang Nano. Its USB chip loses data of a larger block without a word: measured on the author's 9K on 2027-01-02, blocks of 256 to 1024
/// bytes gave a running design 20 times of 20, blocks of 2045 bytes and more 0 times of 18.
pub const CHUNK_SIPEED: usize = 512;

/// Which USB chip is on the other side of the transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cable {
    /// an FT2232H wired as on Digilent's boards
    Digilent,
    /// the USB chip of the Tang Nano boards with Sipeed's firmware, which answers as an FT2232 but knows fewer commands (openFPGALoader has
    /// special cases for it, `ftdiJtagMPSSE.cpp`): only plain shifts, the clock divisor and the pin set-up are sent; no self-test with a wrong
    /// command, no clock-only commands (0x8E, 0x8F)
    Sipeed,
}

pub struct Jtag<T: Transport> {
    pub cable: Cable,
    pub t: T,
    pub state: Tap,
    /// real TCK after the divisor rounding
    pub tck_hz: u32,
}

impl<T: Transport> Jtag<T> {
    pub fn new(t: T) -> Jtag<T> { Jtag::with_cable(t, Cable::Digilent) }
    pub fn with_cable(t: T, cable: Cable) -> Jtag<T> { Jtag { cable, t, state: Tap::TestLogicReset, tck_hz: 0 } }

    fn xfer(&mut self, c: &Cmd, read: usize) -> Result<Vec<u8>, LdrError> {
        if c.is_empty() && read == 0 { return Ok(vec![]); }
        let mut buf = c.buf.clone();
        if read > 0 { buf.push(SEND_IMMEDIATE); }
        self.t.write(&buf)?;
        if read > 0 { self.t.read(read) } else { Ok(vec![]) }
    }

    /// Sync check, clock set-up and pin set-up. `freq_hz` is the TCK asked for.
    pub fn init(&mut self, freq_hz: u32) -> Result<(), LdrError> {
        self.t.purge()?;
        if self.cable == Cable::Sipeed {
            // a program that was ended in the middle of a block leaves the USB chip waiting for the rest of it, and it swallows the next commands
            // (measured 2027-01-02): fill the block up with a one-byte command that changes nothing
            for _ in 0..2 { self.t.write(&[LOOPBACK_END; CHUNK_SIPEED / 2 + 8])?; }
            std::thread::sleep(std::time::Duration::from_millis(20));
            self.t.purge()?;
            let (div, real) = divisor_for(freq_hz);
            self.tck_hz = real;
            let mut c = Cmd::new();
            c.set_low(0x08, 0x0B).divisor(div).raw(&[LOOPBACK_END]);
            self.xfer(&c, 0)?;
            return self.go_tlr();
        }
        // sync check (AN_135): a command the chip does not know is echoed as FA <cmd>
        self.t.write(&[BAD_COMMAND, SEND_IMMEDIATE])?;
        let got = self.t.read(2).map_err(|_| LdrError::MpsseSync { got: vec![] })?;
        if got != [0xFA, BAD_COMMAND] { return Err(LdrError::MpsseSync { got }); }
        let (div, real) = divisor_for(freq_hz);
        self.tck_hz = real;
        let mut c = Cmd::new();
        c.raw(&[LOOPBACK_END, DIS_DIV_5, DIS_ADAPTIVE, DIS_3PHASE]).divisor(div).set_low(PINS_LOW.0, PINS_LOW.1).set_high(PINS_HIGH.0, PINS_HIGH.1);
        self.xfer(&c, 0)?;
        self.state = Tap::TestLogicReset; // unknown until the first reset
        self.go_tlr()
    }

    /// Five TMS ones: Test-Logic-Reset from any state (UG470 Table 10-4 step 1).
    pub fn go_tlr(&mut self) -> Result<(), LdrError> {
        let mut c = Cmd::new();
        c.tms(0x1F, 5, true, false);
        self.xfer(&c, 0)?;
        self.state = Tap::TestLogicReset;
        Ok(())
    }

    /// Moves to `to` along the shortest TMS path (7 bits per command at most).
    pub fn goto(&mut self, to: Tap) -> Result<(), LdrError> {
        let p = tap::path(self.state, to);
        let mut c = Cmd::new();
        for chunk in p.chunks(7) {
            let mut v = 0u8;
            for (i, b) in chunk.iter().enumerate() { if *b { v |= 1 << i; } }
            c.tms(v, chunk.len() as u8, true, false);
        }
        self.xfer(&c, 0)?;
        self.state = to;
        Ok(())
    }

    /// `n` TCK cycles with TMS held at its current level. Only meaningful in Run-Test/Idle (TMS low) or Test-Logic-Reset (TMS high).
    pub fn clocks(&mut self, n: u32) -> Result<(), LdrError> {
        assert!(matches!(self.state, Tap::RunTestIdle | Tap::TestLogicReset), "idle clocks only in RTI or TLR, not in {:?}", self.state);
        let mut left = n;
        let mut c = Cmd::new();
        if self.cable == Cable::Sipeed {
            let level = if self.state == Tap::TestLogicReset { 0x7F } else { 0 };
            while left > 0 { let k = left.min(6); c.tms(level, k as u8, true, false); left -= k; if c.buf.len() > 4096 { self.xfer(&c, 0)?; c.clear(); } }
            return self.xfer(&c, 0).map(|_| ());
        }
        while left >= 8 { let by = (left / 8).min(65536); c.clk_bytes(by); left -= by * 8; if c.buf.len() > 4096 { self.xfer(&c, 0)?; c.clear(); } }
        if left > 0 { c.clk_bits(left as u8); }
        self.xfer(&c, 0).map(|_| ())
    }

    /// Shifts `nbits` of `data` and ends with the last bit on TMS=1 (so the TAP is in Exit1 afterwards), then moves to `then`.
    /// `lsb`: bit order inside each byte; the bit sent first is bit 0 (LSB) or bit 7 (MSB) of `data[0]`.
    /// Returns the TDO bits (first bit received in bit 0 of byte 0) when `read`. `cb(bytes_done)` is called after every large chunk and
    /// may stop the shift by returning false (`Cancelled`; the TAP is reset).
    fn shift(&mut self, data: &[u8], nbits: usize, lsb: bool, read: bool, then: Tap, cb: &mut dyn FnMut(usize) -> bool) -> Result<Vec<u8>, LdrError> {
        assert!(matches!(self.state, Tap::ShiftIr | Tap::ShiftDr));
        assert!(nbits >= 1 && data.len() * 8 >= nbits);
        assert!(lsb || !read, "reads are LSB first only");
        let bit_at = |i: usize| -> bool { if lsb { (data[i / 8] >> (i % 8)) & 1 == 1 } else { (data[i / 8] >> (7 - i % 8)) & 1 == 1 } };
        let body = nbits - 1;
        let (nbytes, rem) = (body / 8, body % 8);
        let mut out = vec![0u8; (nbits + 7) / 8];
        let mut got_bits = 0usize;
        let put = |bits: u32, k: usize, out: &mut Vec<u8>, got: &mut usize| { for j in 0..k { if (bits >> j) & 1 == 1 { out[(*got + j) / 8] |= 1 << ((*got + j) % 8); } } *got += k; };
        let mut c = Cmd::new();
        let mut expect = 0usize; // reply bytes owed by `c`
        let mut layout: Vec<(usize, usize)> = vec![]; // (reply bytes, bits) per command in `c`, bulk byte commands count as 8 bits per byte
        let mut done = 0usize;
        let most = if self.cable == Cable::Sipeed { CHUNK_SIPEED } else { CHUNK };
        while done < nbytes {
            let n = most.min(nbytes - done);
            c.bytes(&data[done..done + n], lsb, read);
            if read { expect += n; layout.push((n, n * 8)); } else { self.xfer(&c, 0)?; c.clear(); }
            done += n;
            if !cb(done) { self.go_tlr()?; return Err(LdrError::Cancelled); }
        }
        if rem > 0 {
            let mut v = 0u8;
            for j in 0..rem { if bit_at(nbytes * 8 + j) { v |= if lsb { 1 << j } else { 0x80 >> j }; } }
            c.bits(v, rem as u8, lsb, read);
            if read { expect += 1; layout.push((1, rem)); }
        }
        c.tms(1, 1, bit_at(nbits - 1), read);
        if read { expect += 1; layout.push((1, 1)); }
        let reply = self.xfer(&c, expect)?;
        if read {
            let mut off = 0usize;
            for (bytes, bits) in layout {
                let r = &reply[off..off + bytes];
                off += bytes;
                if bits == bytes * 8 { for b in r { put(*b as u32, 8, &mut out, &mut got_bits); } } else { put((r[0] >> (8 - bits)) as u32, bits, &mut out, &mut got_bits); }
            }
        }
        self.state = if self.state == Tap::ShiftIr { Tap::Exit1Ir } else { Tap::Exit1Dr };
        self.goto(then)?;
        Ok(out)
    }

    /// Loads a 6-bit (or `len`-bit) instruction, LSB first, ends in `then`. With `read`, returns the captured IR value (UG470 Table 10-3).
    pub fn shift_ir(&mut self, ir: u32, len: usize, read: bool, then: Tap) -> Result<u32, LdrError> {
        self.goto(Tap::ShiftIr)?;
        let bytes = ir.to_le_bytes();
        let out = self.shift(&bytes, len, true, read, then, &mut |_| true)?;
        let mut v = 0u32;
        for (i, b) in out.iter().take(4).enumerate() { v |= (*b as u32) << (8 * i); }
        Ok(if len < 32 { v & ((1u32 << len) - 1) } else { v })
    }

    /// Shifts a data register. Returns the TDO bits when `read`.
    pub fn shift_dr(&mut self, data: &[u8], nbits: usize, lsb: bool, read: bool, then: Tap) -> Result<Vec<u8>, LdrError> {
        self.goto(Tap::ShiftDr)?;
        self.shift(data, nbits, lsb, read, then, &mut |_| true)
    }

    /// As [`shift_dr`] without read-back, MSB first, for the configuration data; `cb(bytes_done)` runs after every chunk.
    pub fn shift_dr_stream(&mut self, data: &[u8], then: Tap, cb: &mut dyn FnMut(usize) -> bool) -> Result<(), LdrError> {
        self.goto(Tap::ShiftDr)?;
        self.shift(data, data.len() * 8, false, false, then, cb).map(|_| ())
    }
}

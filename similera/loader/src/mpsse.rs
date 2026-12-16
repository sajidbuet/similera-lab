// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! MPSSE command builder. Opcode values are the ones in FTDI AN_108 (command processor for MPSSE) as used by the FT2232H; FTDI's own PDF
//! could not be fetched by the tool that wrote this file (HTTP 403 for automated clients), so the values were taken from the constants
//! used in the Apache-2.0 openFPGALoader sources (read 2026-12-06) and are **to be confirmed on the chip** by the sync check of `Jtag::init` and the IDCODE read
//! (tests/hw/d2xx-loader.md, steps 2 and 3; a loop-back self-test is not implemented).

pub const SET_BITS_LOW: u8 = 0x80;
pub const GET_BITS_LOW: u8 = 0x81;
pub const SET_BITS_HIGH: u8 = 0x82;
pub const GET_BITS_HIGH: u8 = 0x83;
pub const LOOPBACK_START: u8 = 0x84;
pub const LOOPBACK_END: u8 = 0x85;
pub const TCK_DIVISOR: u8 = 0x86;
pub const SEND_IMMEDIATE: u8 = 0x87;
pub const DIS_DIV_5: u8 = 0x8A;
pub const EN_DIV_5: u8 = 0x8B;
pub const EN_3PHASE: u8 = 0x8C;
pub const DIS_3PHASE: u8 = 0x8D;
pub const CLK_BITS: u8 = 0x8E;
pub const CLK_BYTES: u8 = 0x8F;
pub const DIS_ADAPTIVE: u8 = 0x97;
/// A byte the chip does not know as a command: it answers `0xFA, <byte>` (bad-command echo), the sync check of AN_135.
pub const BAD_COMMAND: u8 = 0xAB;

// flags of the data-shifting commands
pub const WRITE_NEG: u8 = 0x01;
pub const BITMODE: u8 = 0x02;
pub const READ_NEG: u8 = 0x04;
pub const LSB: u8 = 0x08;
pub const DO_WRITE: u8 = 0x10;
pub const DO_READ: u8 = 0x20;
pub const WRITE_TMS: u8 = 0x40;

/// Base clock of the FT2232H with the divide-by-5 prescaler off.
pub const BASE_HZ: u32 = 60_000_000;

/// TCK divisor value for `freq_hz` (`TCK = 60 MHz / ((1 + div) * 2)`), rounded so that TCK never exceeds the request; and the real TCK.
pub fn divisor_for(freq_hz: u32) -> (u16, u32) {
    let f = freq_hz.clamp(458, BASE_HZ / 2); // 60 MHz / (65536 * 2) = 457.8 Hz is the slowest TCK the 16-bit divisor gives
    let mut div = (BASE_HZ / f).saturating_sub(1) / 2;
    if BASE_HZ / ((1 + div) * 2) > f { div += 1; }
    let div = div.min(0xFFFF);
    (div as u16, BASE_HZ / ((1 + div) * 2))
}

/// An MPSSE command buffer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cmd { pub buf: Vec<u8> }

impl Cmd {
    pub fn new() -> Cmd { Cmd { buf: Vec::new() } }
    pub fn is_empty(&self) -> bool { self.buf.is_empty() }
    pub fn clear(&mut self) { self.buf.clear(); }
    pub fn raw(&mut self, b: &[u8]) -> &mut Cmd { self.buf.extend_from_slice(b); self }
    pub fn set_low(&mut self, value: u8, dir: u8) -> &mut Cmd { self.raw(&[SET_BITS_LOW, value, dir]) }
    pub fn set_high(&mut self, value: u8, dir: u8) -> &mut Cmd { self.raw(&[SET_BITS_HIGH, value, dir]) }
    pub fn divisor(&mut self, div: u16) -> &mut Cmd { self.raw(&[TCK_DIVISOR, (div & 0xFF) as u8, (div >> 8) as u8]) }
    pub fn send_immediate(&mut self) -> &mut Cmd { self.raw(&[SEND_IMMEDIATE]) }
    /// `n` clocks with no data (1..=8 bits form).
    pub fn clk_bits(&mut self, n: u8) -> &mut Cmd { assert!((1..=8).contains(&n)); self.raw(&[CLK_BITS, n - 1]) }
    /// `n` * 8 clocks with no data (`n` in 1..=65536).
    pub fn clk_bytes(&mut self, n: u32) -> &mut Cmd { assert!((1..=65536).contains(&n)); let l = n - 1; self.raw(&[CLK_BYTES, (l & 0xFF) as u8, (l >> 8) as u8]) }
    /// `count` (1..=7) TMS bits, first clock = bit 0 of `tms`; TDI is held at `tdi` (bit 7 of the data byte). Data goes out on the falling edge.
    pub fn tms(&mut self, tms: u8, count: u8, tdi: bool, read: bool) -> &mut Cmd {
        assert!((1..=7).contains(&count));
        let op = WRITE_TMS | LSB | BITMODE | WRITE_NEG | if read { DO_READ } else { 0 };
        self.raw(&[op, count - 1, (tms & 0x7F) | if tdi { 0x80 } else { 0 }])
    }
    /// Whole bytes on TDI. `lsb` selects the bit order inside each byte (IR and most data registers: LSB first; the configuration data of
    /// UG470 Table 10-4 note 2: MSB first). Data goes out on the falling edge; data in (if `read`) is sampled on the rising edge.
    pub fn bytes(&mut self, data: &[u8], lsb: bool, read: bool) -> &mut Cmd {
        assert!(!data.is_empty() && data.len() <= 65536);
        let op = DO_WRITE | WRITE_NEG | if lsb { LSB } else { 0 } | if read { DO_READ } else { 0 };
        let l = data.len() - 1;
        self.raw(&[op, (l & 0xFF) as u8, (l >> 8) as u8]);
        self.raw(data)
    }
    /// `count` (1..=7) bits on TDI taken from `value`: LSB first from bit 0, or MSB first from bit 7.
    pub fn bits(&mut self, value: u8, count: u8, lsb: bool, read: bool) -> &mut Cmd {
        assert!((1..=7).contains(&count));
        let op = BITMODE | DO_WRITE | WRITE_NEG | if lsb { LSB } else { 0 } | if read { DO_READ } else { 0 };
        self.raw(&[op, count - 1, value])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divisor_values() {
        assert_eq!(divisor_for(6_000_000), (4, 6_000_000)); // 60 MHz / (5 * 2)
        assert_eq!(divisor_for(30_000_000), (0, 30_000_000));
        assert_eq!(divisor_for(15_000_000), (1, 15_000_000));
        assert_eq!(divisor_for(1_000_000), (29, 1_000_000));
        assert_eq!(divisor_for(7_000_000).1, 6_000_000); // 60/(4*2) = 7.5 MHz would be above the request, so the next divisor (6 MHz) is used
    }

    #[test]
    fn real_tck_never_exceeds_the_request() {
        for f in [200_000, 457_000, 1_000_000, 3_000_000, 6_000_000, 7_000_000, 10_000_000, 12_345_678, 25_000_000, 29_999_999, 30_000_000, 99_000_000] {
            let (_, real) = divisor_for(f);
            assert!(real <= f.min(30_000_000), "{f} -> {real}");
        }
    }

    #[test]
    fn builders_are_byte_exact() {
        let mut c = Cmd::new();
        c.set_low(0xE8, 0xEB).set_high(0x00, 0x60).divisor(4).send_immediate();
        assert_eq!(c.buf, [0x80, 0xE8, 0xEB, 0x82, 0x00, 0x60, 0x86, 0x04, 0x00, 0x87]);
        let mut c = Cmd::new();
        c.tms(0x1F, 5, true, false); // five TMS ones, TDI high: the reset of step 1
        assert_eq!(c.buf, [0x4B, 0x04, 0x9F]);
        let mut c = Cmd::new();
        c.tms(0x01, 1, false, true);
        assert_eq!(c.buf, [0x6B, 0x00, 0x01]);
        let mut c = Cmd::new();
        c.bytes(&[0xAA, 0x99], false, false); // MSB first, write only: 0x11
        assert_eq!(c.buf, [0x11, 0x01, 0x00, 0xAA, 0x99]);
        let mut c = Cmd::new();
        c.bytes(&[1, 2, 3], true, true); // LSB first, with read: 0x39
        assert_eq!(c.buf, [0x39, 0x02, 0x00, 1, 2, 3]);
        let mut c = Cmd::new();
        c.bits(0x15, 5, true, false); // five bits LSB first: 0x1B
        assert_eq!(c.buf, [0x1B, 0x04, 0x15]);
        let mut c = Cmd::new();
        c.clk_bytes(10_000 / 8).clk_bits(3);
        assert_eq!(c.buf, [0x8F, 0xE1, 0x04, 0x8E, 0x02]);
    }
}

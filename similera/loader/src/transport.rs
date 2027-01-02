// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! The byte pipe to the FTDI chip and the error type of the loader. Message ids LDR-002..LDR-010 (family new in this branch; LDR-001 was replaced by LDR-010; the text for
//! the student is in `similera/core/explanations.md`, the title rows in `similera/core/src/messages.rs`).
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum LdrError {
    /// LDR-010 (was LDR-001): `ftd2xx.dll` could not be loaded (not installed, or not found on the DLL search path)
    DllMissing { tried: String, why: String },
    /// LDR-002: the driver lists no FT2232 channel A of a Digilent board (not plugged in, powered off, or the interface is held by another driver)
    /// `other_driver`: channel B of a Digilent FT2232 is listed but channel A is not, so interface 0 is on another driver (WinUSB from Zadig: board run 2026-12-14)
    NoDevice { listed: Vec<String>, other_driver: bool },
    /// LDR-003: the channel was listed but could not be opened or configured (another program holds it)
    OpenFailed { what: String, code: u32 },
    /// LDR-004: the chip did not answer the MPSSE sync check (wrong channel, or the chip is not in MPSSE mode)
    MpsseSync { got: Vec<u8> },
    /// LDR-005: the cable works but nothing answers on the JTAG chain (TDO stuck): power switch, power-source jumper, cable
    NoFpgaOnChain { raw_idcode: u32 },
    /// LDR-006: the whole bitstream was sent but the DONE bit stayed low (or INIT never rose)
    ConfigNotDone { stage: String, ir_capture: u8 },
    /// LDR-006 for a Gowin chip: a step of the load did not end (the chip's status register)
    GowinNotDone { stage: String, status: u32 },
    /// LDR-007: the bitstream file is not a usable `.bit`
    BitfileInvalid(String),
    /// LDR-008: stopped by the user
    Cancelled,
    /// LDR-009: a read or write on the device failed or timed out
    Io { what: String, code: u32 },
}

impl LdrError {
    pub fn id(&self) -> &'static str {
        match self {
            LdrError::DllMissing { .. } => "LDR-010", LdrError::NoDevice { .. } => "LDR-002", LdrError::OpenFailed { .. } => "LDR-003",
            LdrError::MpsseSync { .. } => "LDR-004", LdrError::NoFpgaOnChain { .. } => "LDR-005", LdrError::ConfigNotDone { .. } | LdrError::GowinNotDone { .. } => "LDR-006",
            LdrError::BitfileInvalid(_) => "LDR-007", LdrError::Cancelled => "LDR-008", LdrError::Io { .. } => "LDR-009",
        }
    }
    pub fn key(&self) -> &'static str {
        match self {
            LdrError::DllMissing { .. } => "ftd2xx-missing", LdrError::NoDevice { .. } => "no-ftdi-channel", LdrError::OpenFailed { .. } => "ftdi-open-failed",
            LdrError::MpsseSync { .. } => "mpsse-sync", LdrError::NoFpgaOnChain { .. } => "no-fpga-on-chain", LdrError::ConfigNotDone { .. } | LdrError::GowinNotDone { .. } => "config-not-done",
            LdrError::BitfileInvalid(_) => "bitfile-invalid", LdrError::Cancelled => "load-cancelled", LdrError::Io { .. } => "ftdi-io",
        }
    }
    /// One line for the student: what happened and what to do. No sentence asks for a driver change.
    pub fn hint(&self) -> String {
        match self {
            // the link is similera_core::drivers::FTDI_DRIVER_URL (the loader crate cannot use core); keep the two the same
            LdrError::DllMissing { .. } => "FTDI's driver library (ftd2xx.dll) was not found: plug the board in, switch it on and wait for Windows Update, or install FTDI's driver (the D2XX/CDM package, which includes ftd2xx.dll) from FTDI's download page https://ftdichip.com/drivers/d2xx-drivers/ (see Help > USB driver for the board).".into(),
            LdrError::NoDevice { other_driver: true, .. } => "The board is plugged in, but its JTAG interface is on another USB driver (for example WinUSB, set up with Zadig), so the FTDI driver loader cannot reach it. Choose Loader backend: Auto in Settings > Tools and paths (it then uses openFPGALoader), or see Help > USB driver for the board.".into(),
            LdrError::NoDevice { .. } => "No board was found by the FTDI driver. Check the USB cable (a data cable; on the Nexys A7 in the PROG port), the board's power switch if it has one, and the port, then try again.".into(),
            LdrError::OpenFailed { .. } => "The board's USB chip is there but could not be opened. Close any other program that uses the board (another programmer, a terminal on its JTAG channel) and try again. If a load was just ended by force, wait ten seconds first.".into(),
            LdrError::MpsseSync { .. } => "The board's USB chip did not answer the programmer's self-test. Unplug and plug the USB cable and try again.".into(),
            LdrError::NoFpgaOnChain { .. } => "The board's USB chip answers, but no FPGA answers on the JTAG chain. Check that the board's power switch is on and its power light is lit, and that its power-source jumper, if it has one, fits the way it is powered (USB). Check the USB cable, then try again. (On the Nexys A7 the programming-mode jumper does not matter for this.)".into(),
            LdrError::GowinNotDone { .. } => "The chip did not take the design. Unplug the USB cable, plug it in again and load once more; if it repeats, copy the log into a bug report.".into(),
            LdrError::ConfigNotDone { .. } => "The bitstream was sent but the FPGA did not report DONE. Build the design again and load it again; if it repeats, copy the log into a bug report.".into(),
            LdrError::BitfileInvalid(w) => format!("The bitstream file cannot be used: {w}"),
            LdrError::Cancelled => "The load was stopped. The FPGA may hold a partly loaded design until it is loaded again or powered off.".into(),
            LdrError::Io { .. } => "The USB connection to the board failed during the transfer. Unplug and plug the USB cable and try again.".into(),
        }
    }
}

impl fmt::Display for LdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.id())?;
        match self {
            LdrError::DllMissing { tried, why } => write!(f, "cannot load {tried}: {why}"),
            LdrError::NoDevice { listed, .. } => if listed.is_empty() { write!(f, "the D2XX driver lists no FTDI device") } else { write!(f, "no Digilent FT2232 channel A among the {} listed FTDI device(s): {}", listed.len(), listed.join("; ")) },
            LdrError::OpenFailed { what, code } => write!(f, "{what} failed (FT_STATUS {code})"),
            LdrError::MpsseSync { got } => write!(f, "MPSSE sync check failed (expected FA AB, got {})", hex(got)),
            LdrError::NoFpgaOnChain { raw_idcode } => write!(f, "no device on the JTAG chain (IDCODE read 0x{raw_idcode:08x})"),
            LdrError::ConfigNotDone { stage, ir_capture } => write!(f, "configuration not done at {stage} (IR capture 0x{ir_capture:02x})"),
            LdrError::GowinNotDone { stage, status } => write!(f, "configuration not done at {stage} (status 0x{status:08x})"),
            LdrError::BitfileInvalid(w) => write!(f, "{w}"),
            LdrError::Cancelled => write!(f, "cancelled"),
            LdrError::Io { what, code } => write!(f, "{what} failed (code {code})"),
        }
    }
}

impl std::error::Error for LdrError {}

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ") }

/// The byte pipe to the chip's MPSSE engine. Implementations: [`crate::d2xx::D2xxTransport`] (hardware), [`crate::sim::SimFpga`] (model),
/// and any recording mock in tests.
pub trait Transport {
    /// Sends `data` to the chip (the whole buffer or an error).
    fn write(&mut self, data: &[u8]) -> Result<(), LdrError>;
    /// Returns exactly `n` bytes from the chip, waiting up to the transport's timeout; fewer available is `LdrError::Io`.
    fn read(&mut self, n: usize) -> Result<Vec<u8>, LdrError>;
    /// Drops anything the chip has queued (before the sync check).
    fn purge(&mut self) -> Result<(), LdrError>;
}

/// Records every write and answers reads from a script; for tests of the command stream.
#[derive(Default)]
pub struct Recorder { pub writes: Vec<Vec<u8>>, pub replies: std::collections::VecDeque<u8> }

impl Transport for Recorder {
    fn write(&mut self, data: &[u8]) -> Result<(), LdrError> { self.writes.push(data.to_vec()); Ok(()) }
    fn read(&mut self, n: usize) -> Result<Vec<u8>, LdrError> {
        if self.replies.len() < n { return Err(LdrError::Io { what: "read".into(), code: 0 }); }
        Ok((0..n).map(|_| self.replies.pop_front().unwrap()).collect())
    }
    fn purge(&mut self) -> Result<(), LdrError> { Ok(()) } // scripted replies are kept: they are answers to what is written next
}

impl Recorder { pub fn stream(&self) -> Vec<u8> { self.writes.concat() } }

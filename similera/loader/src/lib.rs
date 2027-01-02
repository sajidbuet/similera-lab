// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! SIMILERA loader (docs/research/54-d2xx-loader.md, DEC-103): configures a 7-series FPGA over JTAG through an FTDI FT2232H in MPSSE mode,
//! reached through FTDI's D2XX driver, so that a student needs **no USB driver change** (no WinUSB, no Zadig).
//!
//! Layers (each tested without hardware):
//! * [`tap`]: the IEEE 1149.1 TAP state machine and shortest TMS paths.
//! * [`mpsse`]: byte-exact builder of the MPSSE commands (FTDI AN_108 opcodes).
//! * [`transport`]: the byte pipe to the chip (`Transport`) and its error type [`LdrError`] with message ids LDR-002..LDR-010.
//! * [`jtag`]: JTAG operations (reset, shift IR/DR, clocks) over a `Transport`.
//! * [`programmer`]: IDCODE detect and the SRAM load sequence of AMD UG470 v1.17 Table 10-4.
//! * [`gowin`]: the SRAM load of a Gowin GW1N chip (Tang Nano 9K) and its `.fs` file.
//! * [`bitfile`]: the `.bit` container parser.
//! * [`d2xx`]: the D2XX transport, with `ftd2xx.dll` loaded at run time (a missing DLL is an error value, never a start-up failure).
//! * [`sim`]: a model of the chip, the TAP and a 7-series configuration port that decodes the MPSSE byte stream; it proves the command
//!   sequence and the bit order against UG470 **in the model**. It is not the real chip: nothing here is a claim about a board.
pub mod bitfile;
pub mod d2xx;
pub mod gowin;
pub mod idcode;
pub mod jtag;
pub mod mpsse;
pub mod programmer;
pub mod sim;
pub mod tap;
pub mod transport;

pub use transport::{LdrError, Transport};

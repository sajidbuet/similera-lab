// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! JTAG IDCODE (IEEE 1149.1; AMD UG470 v1.17 "Device Identification (IDCODE) Register" and Table 1-1, read 2026-12-06).
//! Bits 31:28 are the revision (the 'X' of UG470's `X3631093`), bits 11:1 the manufacturer (Xilinx/AMD 0x049, so the last three hex digits
//! read 0x093) and bit 0 is always 1. The part table lists only IDCODEs **read from a board** (as `hw::IDCODES` in the core): the xc7a50t value
//! is documented in UG470 (`X362C093`) but no 50T board has been read here, so it is not listed.

pub const XILINX_MANUFACTURER: u32 = 0x049;
/// `(IDCODE with the revision nibble cleared, part)`; the xc7a100t value was printed by openFPGALoader 1.1.1 on the Nexys A7 (k1/detect-after.txt);
/// the GW1N-9C value was read from the author's Tang Nano 9K on 2027-01-02 (raw 0x1100481b).
pub const PARTS: &[(u32, &str)] = &[(0x0363_1093, "xc7a100t"), (0x0100_481B, "GW1N-9C")];

pub fn revision(raw: u32) -> u32 { raw >> 28 }
pub fn manufacturer(raw: u32) -> u32 { (raw >> 1) & 0x7FF }
/// The IDCODE with the revision field cleared; this is the value compared with the table (and the one `openFPGALoader --detect` prints).
pub fn masked(raw: u32) -> u32 { raw & 0x0FFF_FFFF }
pub fn part(raw: u32) -> Option<&'static str> { PARTS.iter().find(|(i, _)| *i == masked(raw)).map(|(_, p)| *p) }
/// True when the value can be an IDCODE at all: bit 0 set and neither all zeros nor all ones (a floating or grounded TDO).
pub fn plausible(raw: u32) -> bool { raw != 0 && raw != 0xFFFF_FFFF && raw & 1 == 1 }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xc7a100t() {
        // the revision nibble of the raw read is not known here (UG470 says the part is "revision 1 or later"); both are the same part
        for raw in [0x0363_1093u32, 0x1363_1093, 0x3363_1093] { assert_eq!(part(raw), Some("xc7a100t")); assert_eq!(manufacturer(raw), XILINX_MANUFACTURER); assert!(plausible(raw)); }
        assert_eq!(masked(0x1363_1093), 0x0363_1093);
        assert_eq!(revision(0x1363_1093), 1);
    }

    #[test]
    fn other_parts_are_not_guessed() {
        assert_eq!(part(0x0362_C093), None, "xc7a50t is documented in UG470 but not read from a board");
        assert!(!plausible(0) && !plausible(0xFFFF_FFFF) && !plausible(0x0363_1092));
    }
}

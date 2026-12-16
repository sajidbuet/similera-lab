// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! The `.bit` container written by the bitstream writer of the flow: a fixed field, then tagged fields `a` (design), `b` (part),
//! `c` (date), `d` (time) with a 16-bit big-endian length each, then `e` with a 32-bit big-endian length and the raw configuration data.
//! The layout is inferred from the header of the measured `led4.bit` of this repository (k1/led4) and from the way openFPGALoader and
//! Vivado-style tools describe it; no AMD document was read for it, so the parser is strict about what it checks and says what it found.
use crate::transport::LdrError;

#[derive(Clone, Debug, PartialEq)]
pub struct BitFile {
    pub design: String,
    pub part: String,
    pub date: String,
    pub time: String,
    /// raw configuration data (the bytes after the `e` length), first byte first
    pub data: Vec<u8>,
}

/// The fixed 13-byte prefix: length 9, the pattern `0F F0 0F F0 0F F0 0F F0 00`, then length 1.
const PREFIX: [u8; 13] = [0x00, 0x09, 0x0F, 0xF0, 0x0F, 0xF0, 0x0F, 0xF0, 0x0F, 0xF0, 0x00, 0x00, 0x01];

fn bad(s: impl Into<String>) -> LdrError { LdrError::BitfileInvalid(s.into()) }

fn text(b: &[u8]) -> String { String::from_utf8_lossy(b).trim_end_matches('\0').to_string() }

/// Base part of the `b` field: `7a100tcsg324-1` -> `xc7a100t` is **not** done here; the field is returned as written.
pub fn parse(bytes: &[u8]) -> Result<BitFile, LdrError> {
    if bytes.len() < PREFIX.len() + 4 { return Err(bad("the file is too short to be a .bit file")); }
    if bytes[..PREFIX.len()] != PREFIX { return Err(bad("the file does not start with the .bit header (a raw .bin or another format?)")); }
    let mut p = PREFIX.len();
    let mut f = BitFile { design: String::new(), part: String::new(), date: String::new(), time: String::new(), data: vec![] };
    loop {
        let tag = *bytes.get(p).ok_or_else(|| bad("the header ends before the data field 'e'"))?;
        p += 1;
        if tag == b'e' {
            let l = bytes.get(p..p + 4).ok_or_else(|| bad("the data length is cut off"))?;
            let n = u32::from_be_bytes([l[0], l[1], l[2], l[3]]) as usize;
            p += 4;
            let d = bytes.get(p..).unwrap_or(&[]);
            if d.len() < n { return Err(bad(format!("the file is cut off: the header says {n} data bytes, {} are present", d.len()))); }
            f.data = d[..n].to_vec();
            break;
        }
        let l = bytes.get(p..p + 2).ok_or_else(|| bad("a field length is cut off"))?;
        let n = u16::from_be_bytes([l[0], l[1]]) as usize;
        p += 2;
        let v = bytes.get(p..p + n).ok_or_else(|| bad(format!("field '{}' is cut off", tag as char)))?;
        p += n;
        match tag { b'a' => f.design = text(v), b'b' => f.part = text(v), b'c' => f.date = text(v), b'd' => f.time = text(v), _ => return Err(bad(format!("unknown header field '{}'", tag as char))) }
    }
    if f.data.is_empty() { return Err(bad("the data field is empty")); }
    // 7-series configuration data holds the sync word AA 99 55 66 near the start (UG470 chapter 5: the bus-width detect pattern comes first)
    let head = &f.data[..f.data.len().min(128)];
    if !head.windows(4).any(|w| w == [0xAA, 0x99, 0x55, 0x66]) { return Err(bad("the sync word AA 99 55 66 was not found in the first 128 data bytes")); }
    Ok(f)
}

pub fn read(path: &std::path::Path) -> Result<BitFile, LdrError> {
    let b = std::fs::read(path).map_err(|e| bad(format!("cannot read {}: {e}", path.display())))?;
    parse(&b)
}

/// Builds a minimal `.bit` for tests and fixtures (same layout as parsed above).
pub fn build(design: &str, part: &str, date: &str, time: &str, data: &[u8]) -> Vec<u8> {
    let mut v = PREFIX.to_vec();
    for (tag, s) in [(b'a', design), (b'b', part), (b'c', date), (b'd', time)] {
        v.push(tag);
        let mut z = s.as_bytes().to_vec();
        z.push(0);
        v.extend_from_slice(&(z.len() as u16).to_be_bytes());
        v.extend_from_slice(&z);
    }
    v.push(b'e');
    v.extend_from_slice(&(data.len() as u32).to_be_bytes());
    v.extend_from_slice(data);
    v
}

/// A small configuration-data stand-in: dummy words, the bus-width detect words, the sync word, then `n` filler bytes. **Not a real bitstream.**
pub fn fake_config_data(n: usize) -> Vec<u8> {
    let mut d = vec![0xFF; 16];
    d.extend_from_slice(&[0x00, 0x00, 0x00, 0xBB, 0x11, 0x22, 0x00, 0x44, 0xFF, 0xFF, 0xFF, 0xFF, 0xAA, 0x99, 0x55, 0x66]);
    for i in 0..n { d.push((i as u32).wrapping_mul(2654435761) as u8); }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let d = fake_config_data(100);
        let b = build("led4;UserID=0xFFFFFFFF;Version=2026", "7a100tcsg324-1", "2026/12/06", "10:00:00", &d);
        let f = parse(&b).unwrap();
        assert_eq!(f.part, "7a100tcsg324-1");
        assert_eq!(f.design, "led4;UserID=0xFFFFFFFF;Version=2026");
        assert_eq!(f.data, d);
    }

    #[test]
    fn rejects_bad_files() {
        let d = fake_config_data(10);
        let good = build("a", "7a100t", "d", "t", &d);
        assert!(matches!(parse(&[]), Err(LdrError::BitfileInvalid(_))));
        assert!(matches!(parse(&d), Err(LdrError::BitfileInvalid(_))), "a raw .bin has no header");
        assert!(matches!(parse(&good[..good.len() - 5]), Err(LdrError::BitfileInvalid(m)) if m.contains("cut off")));
        let nosync = build("a", "7a100t", "d", "t", &[0u8; 64]);
        assert!(matches!(parse(&nosync), Err(LdrError::BitfileInvalid(m)) if m.contains("sync word")));
        let mut tagged = good.clone();
        tagged[13] = b'z';
        assert!(matches!(parse(&tagged), Err(LdrError::BitfileInvalid(m)) if m.contains("unknown header field")));
    }

    /// Header and the first 256 data bytes of the measured `led4.bit` (k1/led4, built by the flow on 2026-12-04), length field rewritten to 256.
    #[test]
    fn real_header_fixture() {
        let b = include_bytes!("../tests/fixtures/led4-head.bit");
        let f = parse(b).unwrap();
        assert!(f.part.starts_with("xc7a100t"), "part field {:?}", f.part);
        assert_eq!(f.data.len(), 256);
        assert_eq!(&f.data[..4], &[0xFF; 4]);
    }
}

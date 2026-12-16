// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Four-state values (0, 1, X, Z) for waveform samples, their display in a radix and parsing of Verilog-style literals.
//
// Representation: three 64-bit masks. Bit i is X if `x` has bit i, Z if `z` has bit i, otherwise it is the bit i of `v`.
// Invariant (kept by every constructor): v, x and z do not overlap and have no bits above the signal width.
//
// Conventions (documented in the README of this folder):
//  * Invert: a known bit is flipped, X stays X, Z becomes X (as ~z is x in Verilog).
//  * Display in Binary: one character per bit, 0 1 X Z.
//  * Display in Octal/Hexadecimal: one character per 3/4-bit group. A group whose bits are all known gives its digit; all X gives X;
//    all Z gives Z; any other group with an unknown bit (partly unknown, or X mixed with Z) gives ?.
//  * Display in Unsigned/Signed decimal: any unknown bit makes the whole value X, except that all bits Z gives Z.
//  * Display in ASCII: one character per byte (MSB first); a known byte is the character if printable (0x20..0x7E) or '.' if not;
//    an all-X byte gives X, an all-Z byte gives Z, a partly unknown byte gives ?.
#![allow(dead_code)]

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct V4 { pub v: u64, pub x: u64, pub z: u64 }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bit4 { L, H, X, Z }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// `Enum` (G-04) shows the names of a SystemVerilog enum; the names live with the waveform (`enums.rs`), so `fmt_val` alone shows it in hexadecimal.
pub enum Radix { Bin, Oct, Hex, Dec, Sdec, Ascii, Enum }

impl Radix {
    pub const ALL: [Radix; 6] = [Radix::Hex, Radix::Bin, Radix::Oct, Radix::Dec, Radix::Sdec, Radix::Ascii];
    pub fn name(self) -> &'static str {
        match self { Radix::Bin => "Binary", Radix::Oct => "Octal", Radix::Hex => "Hexadecimal", Radix::Dec => "Unsigned decimal", Radix::Sdec => "Signed decimal", Radix::Ascii => "ASCII", Radix::Enum => "Enum names" }
    }
    pub fn key(self) -> &'static str {
        match self { Radix::Bin => "bin", Radix::Oct => "oct", Radix::Hex => "hex", Radix::Dec => "dec", Radix::Sdec => "sdec", Radix::Ascii => "ascii", Radix::Enum => "enum" }
    }
    pub fn from_key(k: &str) -> Option<Radix> { if k == "enum" { return Some(Radix::Enum); } Radix::ALL.iter().copied().find(|r| r.key() == k) }
}

pub fn mask_of(width: u8) -> u64 { if width >= 64 { u64::MAX } else { (1u64 << width) - 1 } }

impl V4 {
    pub const ZERO: V4 = V4 { v: 0, x: 0, z: 0 };
    pub fn known(v: u64, width: u8) -> V4 { V4 { v: v & mask_of(width), x: 0, z: 0 } }
    pub fn all_x(width: u8) -> V4 { V4 { v: 0, x: mask_of(width), z: 0 } }
    pub fn all_z(width: u8) -> V4 { V4 { v: 0, x: 0, z: mask_of(width) } }
    pub fn is_known(&self) -> bool { self.x | self.z == 0 }
    pub fn has_x(&self) -> bool { self.x != 0 }
    pub fn is_all_z(&self, width: u8) -> bool { self.z == mask_of(width) && self.x == 0 }
    pub fn bit(&self, i: u8) -> Bit4 {
        let m = 1u64 << i;
        if self.x & m != 0 { Bit4::X } else if self.z & m != 0 { Bit4::Z } else if self.v & m != 0 { Bit4::H } else { Bit4::L }
    }
    pub fn with_bit(mut self, i: u8, b: Bit4) -> V4 {
        let m = 1u64 << i;
        self.v &= !m; self.x &= !m; self.z &= !m;
        match b { Bit4::H => self.v |= m, Bit4::X => self.x |= m, Bit4::Z => self.z |= m, Bit4::L => {} }
        self
    }
    pub fn from_bit(b: Bit4) -> V4 { V4::ZERO.with_bit(0, b) }
    pub fn from_bits(bits: &[Bit4]) -> V4 { let mut r = V4::ZERO; for (i, b) in bits.iter().enumerate().take(64) { r = r.with_bit(i as u8, *b); } r }
    /// Known bits flipped, X stays X, Z becomes X.
    pub fn invert(self, width: u8) -> V4 {
        let m = mask_of(width);
        V4 { v: !self.v & m & !(self.x | self.z), x: (self.x | self.z) & m, z: 0 }
    }
    /// The value as a plain number if every bit is known.
    pub fn as_u64(&self) -> Option<u64> { if self.is_known() { Some(self.v) } else { None } }
    pub fn to_bin(&self, width: u8) -> String {
        (0..width).rev().map(|i| match self.bit(i) { Bit4::L => '0', Bit4::H => '1', Bit4::X => 'X', Bit4::Z => 'Z' }).collect()
    }
}

impl Bit4 {
    pub fn ch(self) -> char { match self { Bit4::L => '0', Bit4::H => '1', Bit4::X => 'X', Bit4::Z => 'Z' } }
}

/// Character for a group of `n` bits starting at bit `lo` (bits above `width` are not part of the group).
fn group_char(v: V4, lo: u8, n: u8, width: u8) -> char {
    let hi = (lo + n).min(width);
    let gm = mask_of(hi - lo) << lo;
    // all bits known: the digit (for groups wider than 4 bits, as used by the ASCII view, only "known" matters, so '0')
    if (v.x | v.z) & gm == 0 { return if n <= 4 { char::from_digit(((v.v & gm) >> lo) as u32, 16).unwrap().to_ascii_uppercase() } else { '0' }; }
    if v.x & gm == gm { 'X' } else if v.z & gm == gm { 'Z' } else { '?' }
}

pub fn fmt_val(v: V4, width: u8, radix: Radix) -> String {
    if width == 1 { return v.bit(0).ch().to_string(); }
    match radix {
        Radix::Bin => v.to_bin(width),
        Radix::Oct | Radix::Hex | Radix::Enum => {
            let g = if radix == Radix::Oct { 3u8 } else { 4 };
            let n = (width + g - 1) / g;
            (0..n).rev().map(|i| group_char(v, i * g, g, width)).collect()
        }
        Radix::Dec | Radix::Sdec => {
            if !v.is_known() { return if v.is_all_z(width) { "Z".into() } else { "X".into() }; }
            if radix == Radix::Dec { v.v.to_string() }
            else if v.v >> (width - 1) & 1 == 1 { ((v.v as i128) - (1i128 << width)).to_string() } else { v.v.to_string() }
        }
        Radix::Ascii => {
            let n = (width + 7) / 8;
            (0..n).rev().map(|i| {
                let c = group_char(v, i * 8, 8, width);
                if c == 'X' || c == 'Z' || c == '?' { c }
                else {
                    let b = ((v.v >> (i * 8)) & 0xFF) as u8;
                    if (0x20..=0x7e).contains(&b) { b as char } else { '.' }
                }
            }).collect()
        }
    }
}

/// Text for a tooltip: the value in the chosen radix together with binary, hexadecimal and decimal.
pub fn fmt_full(v: V4, width: u8, radix: Radix) -> String {
    if width == 1 { return v.bit(0).ch().to_string(); }
    let mut s = format!("{}", fmt_val(v, width, radix));
    let mut extra = vec![];
    for r in [Radix::Hex, Radix::Bin, Radix::Dec, Radix::Sdec] { if r != radix && !(r == Radix::Sdec && radix == Radix::Dec) { extra.push(format!("{} {}", match r { Radix::Hex => "hex", Radix::Bin => "bin", Radix::Dec => "dec", _ => "signed", }, fmt_val(v, width, r))); } }
    if !extra.is_empty() { s.push_str(&format!("   ({})", extra.join(", "))); }
    s
}

fn digit_bits(c: char, base: u32) -> Option<Vec<Bit4>> {
    // bits of one digit, LSB first
    let n = match base { 2 => 1, 8 => 3, 16 => 4, _ => return None };
    match c {
        'x' => Some(vec![Bit4::X; n]),
        'z' | '?' => Some(vec![Bit4::Z; n]),
        _ => { let d = c.to_digit(base)?; Some((0..n).map(|i| if d >> i & 1 == 1 { Bit4::H } else { Bit4::L }).collect()) }
    }
}

/// Digits (MSB first, lower-case) of the given base to bits, extended or truncated to `size` bits (Verilog rule: a leading x or z extends as x or z).
fn digits_to_v4(digits: &str, base: u32, size: u32, width: u8) -> Option<V4> {
    if digits.is_empty() { return None; }
    let mut bits: Vec<Bit4> = vec![];
    for c in digits.chars().rev() { bits.extend(digit_bits(c, base)?); }
    let lead = digits.chars().next().unwrap();
    let ext = if lead == 'x' { Bit4::X } else if lead == 'z' || lead == '?' { Bit4::Z } else { Bit4::L };
    let size = size.clamp(1, 64) as usize;
    while bits.len() < size { bits.push(ext); }
    bits.truncate(size);
    bits.truncate(width as usize);
    Some(V4::from_bits(&bits))
}

/// Parses a value for a signal of `width` bits. Accepts: x, z, a Verilog literal (4'bxx01, 8'hxF, 'b10z, 4'd5), 0x.., 0b.., 0o..,
/// or digits in the signal's radix (x and z allowed in binary, octal and hexadecimal; a decimal number may be negative; ASCII takes the text itself).
pub fn parse_val(text: &str, radix: Radix, width: u8) -> Option<V4> {
    let raw = text.trim();
    if raw.is_empty() { return None; }
    let t: String = raw.chars().filter(|c| *c != '_').collect::<String>().to_ascii_lowercase();
    if t == "x" { return Some(V4::all_x(width)); }
    if t == "z" || t == "?" { return Some(V4::all_z(width)); }
    if let Some(p) = t.find('\'') {
        let size = if p == 0 { width as u32 } else { t[..p].parse::<u32>().ok()? };
        let mut rest = &t[p + 1..];
        if let Some(r) = rest.strip_prefix('s') { rest = r; }
        let mut it = rest.chars();
        let b = it.next()?;
        let digits = it.as_str();
        return match b {
            'b' => digits_to_v4(digits, 2, size, width),
            'o' => digits_to_v4(digits, 8, size, width),
            'h' => digits_to_v4(digits, 16, size, width),
            'd' => {
                if digits == "x" { return Some(V4::all_x(width)); }
                if digits == "z" || digits == "?" { return Some(V4::all_z(width)); }
                let n: u64 = digits.parse().ok()?;
                Some(V4::known(n, width))
            }
            _ => None,
        };
    }
    if let Some(h) = t.strip_prefix("0x") { return digits_to_v4(h, 16, width as u32, width); }
    if let Some(b) = t.strip_prefix("0b") { return digits_to_v4(b, 2, width as u32, width); }
    if let Some(o) = t.strip_prefix("0o") { return digits_to_v4(o, 8, width as u32, width); }
    match radix {
        Radix::Bin => digits_to_v4(&t, 2, width as u32, width),
        Radix::Oct => digits_to_v4(&t, 8, width as u32, width),
        Radix::Hex | Radix::Enum => digits_to_v4(&t, 16, width as u32, width),
        Radix::Dec | Radix::Sdec => {
            if let Ok(n) = t.parse::<i64>() { Some(V4::known(n as u64, width)) } else { None }
        }
        Radix::Ascii => {
            let s = raw.trim_matches('"');
            if s.is_empty() || !s.is_ascii() || s.len() > 8 { return None; }
            let mut n = 0u64;
            for b in s.bytes() { n = (n << 8) | b as u64; }
            Some(V4::known(n, width))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(t: &str, r: Radix, w: u8) -> V4 { parse_val(t, r, w).unwrap() }

    #[test]
    fn bits_and_ops() {
        let a = V4::known(0b1010, 4);
        assert_eq!(a.bit(1), Bit4::H);
        assert_eq!(a.bit(0), Bit4::L);
        let b = a.with_bit(0, Bit4::X).with_bit(2, Bit4::Z);
        assert_eq!(b.to_bin(4), "1Z1X");
        assert_eq!(V4::all_x(3).to_bin(3), "XXX");
        assert_eq!(V4::all_z(3).to_bin(3), "ZZZ");
        assert!(a.is_known() && !b.is_known());
    }

    #[test]
    fn invert_rules() {
        assert_eq!(V4::known(0b0101, 4).invert(4), V4::known(0b1010, 4));
        let m = V4::known(0b0100, 4).with_bit(0, Bit4::X).with_bit(1, Bit4::Z);
        // bit3 0->1, bit2 1->0, bit1 Z->X, bit0 X->X
        assert_eq!(m.invert(4).to_bin(4), "10XX");
        assert_eq!(V4::all_x(2).invert(2), V4::all_x(2));
        assert_eq!(V4::all_z(2).invert(2), V4::all_x(2));
    }

    #[test]
    fn format_radixes() {
        let v = V4::known(0xA5, 8);
        assert_eq!(fmt_val(v, 8, Radix::Hex), "A5");
        assert_eq!(fmt_val(v, 8, Radix::Bin), "10100101");
        assert_eq!(fmt_val(v, 8, Radix::Oct), "245");
        assert_eq!(fmt_val(v, 8, Radix::Dec), "165");
        assert_eq!(fmt_val(v, 8, Radix::Sdec), "-91");
        assert_eq!(fmt_val(V4::known(0x41, 8), 8, Radix::Ascii), "A");
        assert_eq!(fmt_val(V4::known(0x4142, 16), 16, Radix::Ascii), "AB");
        assert_eq!(fmt_val(V4::known(0x0141, 16), 16, Radix::Ascii), ".A");
        assert_eq!(fmt_val(V4::known(5, 3), 3, Radix::Sdec), "-3");
        assert_eq!(fmt_val(V4::known(1, 1), 1, Radix::Hex), "1");
        // odd widths: 6 bits is 2 hex digits, top digit holds 2 bits
        assert_eq!(fmt_val(V4::known(0b101101, 6), 6, Radix::Hex), "2D");
    }

    #[test]
    fn format_unknown_bits() {
        // 8 bits: high nibble all X, low nibble 0101
        let v = V4 { v: 0x05, x: 0xF0, z: 0 };
        assert_eq!(fmt_val(v, 8, Radix::Hex), "X5");
        assert_eq!(fmt_val(v, 8, Radix::Bin), "XXXX0101");
        assert_eq!(fmt_val(v, 8, Radix::Dec), "X");
        assert_eq!(fmt_val(v, 8, Radix::Sdec), "X");
        // all Z
        assert_eq!(fmt_val(V4::all_z(8), 8, Radix::Hex), "ZZ");
        assert_eq!(fmt_val(V4::all_z(8), 8, Radix::Dec), "Z");
        // mixed group: one X bit inside a nibble, one Z bit in the other nibble
        let m = V4 { v: 0x0E, x: 0x01, z: 0x10 };
        assert_eq!(fmt_val(m, 8, Radix::Hex), "??");
        assert_eq!(fmt_val(m, 8, Radix::Ascii), "?");
        // X mixed with Z in a whole byte is partly unknown, not all-X
        let xz = V4 { v: 0, x: 0x0F, z: 0xF0 };
        assert_eq!(fmt_val(xz, 8, Radix::Ascii), "?");
        assert_eq!(fmt_val(V4::all_x(8), 8, Radix::Ascii), "X");
        assert_eq!(fmt_val(V4::all_z(16), 16, Radix::Ascii), "ZZ");
        assert_eq!(fmt_val(V4::all_x(1), 1, Radix::Bin), "X");
        assert_eq!(fmt_val(V4::all_z(1), 1, Radix::Bin), "Z");
        assert_eq!(fmt_val(V4 { v: 0, x: 0b100, z: 0 }, 3, Radix::Oct), "?");
    }

    #[test]
    fn parse_literals() {
        assert_eq!(p("4'bxx01", Radix::Hex, 4).to_bin(4), "XX01");
        assert_eq!(p("8'hxF", Radix::Hex, 8).to_bin(8), "XXXX1111");
        assert_eq!(p("8'hzF", Radix::Hex, 8).to_bin(8), "ZZZZ1111");
        assert_eq!(p("4'd5", Radix::Hex, 4), V4::known(5, 4));
        assert_eq!(p("'b10z", Radix::Hex, 4).to_bin(4), "010Z"); // unsized: takes the signal width, zero extended
        assert_eq!(p("x", Radix::Hex, 5), V4::all_x(5));
        assert_eq!(p("z", Radix::Dec, 5), V4::all_z(5));
        assert_eq!(p("0xF", Radix::Dec, 8), V4::known(15, 8));
        assert_eq!(p("0b1x0z", Radix::Dec, 4).to_bin(4), "1X0Z");
        assert_eq!(p("-3", Radix::Sdec, 4), V4::known(0b1101, 4));
        assert_eq!(p("A5", Radix::Hex, 8), V4::known(0xA5, 8));
        assert_eq!(p("1_0", Radix::Bin, 4), V4::known(2, 4));
        assert_eq!(p("AB", Radix::Ascii, 16), V4::known(0x4142, 16));
        // verilog extension rule: a leading x extends with x
        assert_eq!(p("8'bx1", Radix::Hex, 8).to_bin(8), "XXXXXXX1");
        assert_eq!(p("8'b01", Radix::Hex, 8).to_bin(8), "00000001");
        // value wider than the signal is truncated
        assert_eq!(p("8'hFF", Radix::Hex, 4), V4::known(0xF, 4));
        assert!(parse_val("", Radix::Hex, 4).is_none());
        assert!(parse_val("g", Radix::Hex, 4).is_none());
        assert!(parse_val("4'q1", Radix::Hex, 4).is_none());
        assert!(parse_val("2", Radix::Bin, 4).is_none());
    }

    #[test]
    fn radix_keys() {
        for r in Radix::ALL { assert_eq!(Radix::from_key(r.key()), Some(r)); }
        assert_eq!(Radix::from_key("nope"), None);
    }
}

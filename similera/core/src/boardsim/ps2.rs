// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The PS/2 keyboard of the board's USB HID host (report 62): the PC's keys as scan-code set 2 bytes, typed text as key packets, and the
// decoder of the two lines (both directions) that the GUI's log and the command line read. The codes of the main block are those of the
// Nexys A7 manual's Figure 7.2.1 (read 2026-12-08; its "1Z" for Z is a misprint, 1A is used); the arrows are not in that figure (common
// set-2 values, E0 75 / 72 / 6B / 74).
use crate::value4::Bit4;

/// One key: its name (`a`, `enter`, `f1`, `up`), its set-2 code, whether it is extended (E0 before its codes), the character it types
/// without and with Shift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key { pub name: &'static str, pub code: u8, pub ext: bool, pub ch: Option<char>, pub shifted: Option<char> }

const fn k(name: &'static str, code: u8, ch: Option<char>, shifted: Option<char>) -> Key { Key { name, code, ext: false, ch, shifted } }
const fn kx(name: &'static str, code: u8) -> Key { Key { name, code, ext: true, ch: None, shifted: None } }
const fn kc(name: &'static str, code: u8, ch: char, shifted: char) -> Key { k(name, code, Some(ch), Some(shifted)) }
const fn kn(name: &'static str, code: u8) -> Key { k(name, code, None, None) }

/// The keys this SIMILERA sends (report 62 section 2).
pub static KEYS: [Key; 69] = [
    kn("esc", 0x76), kn("f1", 0x05), kn("f2", 0x06), kn("f3", 0x04), kn("f4", 0x0C), kn("f5", 0x03), kn("f6", 0x0B), kn("f7", 0x83),
    kn("f8", 0x0A), kn("f9", 0x01), kn("f10", 0x09), kn("f11", 0x78), kn("f12", 0x07),
    kc("backquote", 0x0E, '`', '~'), kc("1", 0x16, '1', '!'), kc("2", 0x1E, '2', '@'), kc("3", 0x26, '3', '#'), kc("4", 0x25, '4', '$'),
    kc("5", 0x2E, '5', '%'), kc("6", 0x36, '6', '^'), kc("7", 0x3D, '7', '&'), kc("8", 0x3E, '8', '*'), kc("9", 0x46, '9', '('),
    kc("0", 0x45, '0', ')'), kc("minus", 0x4E, '-', '_'), kc("equals", 0x55, '=', '+'), kn("backspace", 0x66),
    k("tab", 0x0D, Some('\t'), None), kc("q", 0x15, 'q', 'Q'), kc("w", 0x1D, 'w', 'W'), kc("e", 0x24, 'e', 'E'), kc("r", 0x2D, 'r', 'R'),
    kc("t", 0x2C, 't', 'T'), kc("y", 0x35, 'y', 'Y'), kc("u", 0x3C, 'u', 'U'), kc("i", 0x43, 'i', 'I'), kc("o", 0x44, 'o', 'O'),
    kc("p", 0x4D, 'p', 'P'), kc("lbracket", 0x54, '[', '{'), kc("rbracket", 0x5B, ']', '}'), kc("backslash", 0x5D, '\\', '|'),
    kn("capslock", 0x58), kc("a", 0x1C, 'a', 'A'), kc("s", 0x1B, 's', 'S'), kc("d", 0x23, 'd', 'D'), kc("f", 0x2B, 'f', 'F'),
    kc("g", 0x34, 'g', 'G'), kc("h", 0x33, 'h', 'H'), kc("j", 0x3B, 'j', 'J'), kc("k", 0x42, 'k', 'K'), kc("l", 0x4B, 'l', 'L'),
    kc("semicolon", 0x4C, ';', ':'), kc("quote", 0x52, '\'', '"'), k("enter", 0x5A, Some('\n'), None), kn("lshift", 0x12),
    kc("z", 0x1A, 'z', 'Z'), kc("x", 0x22, 'x', 'X'), kc("c", 0x21, 'c', 'C'), kc("v", 0x2A, 'v', 'V'), kc("b", 0x32, 'b', 'B'),
    kc("n", 0x31, 'n', 'N'), kc("m", 0x3A, 'm', 'M'), kc("comma", 0x41, ',', '<'), kc("period", 0x49, '.', '>'), kc("slash", 0x4A, '/', '?'),
    kn("rshift", 0x59), kn("lctrl", 0x14), kn("lalt", 0x11), k("space", 0x29, Some(' '), None),
];
/// The extended keys (E0 prefix).
pub static EXT_KEYS: [Key; 6] = [kx("ralt", 0x11), kx("rctrl", 0x14), kx("up", 0x75), kx("down", 0x72), kx("left", 0x6B), kx("right", 0x74)];

/// A key by name (case ignored).
pub fn key(name: &str) -> Option<Key> {
    let n = name.trim().to_ascii_lowercase();
    KEYS.iter().chain(EXT_KEYS.iter()).find(|k| k.name == n).copied()
}
/// All key names, for messages.
pub fn key_names() -> Vec<&'static str> { KEYS.iter().chain(EXT_KEYS.iter()).map(|k| k.name).collect() }

impl Key {
    /// The bytes of a press.
    pub fn make(&self) -> Vec<u8> { if self.ext { vec![0xE0, self.code] } else { vec![self.code] } }
    /// The bytes of a release.
    pub fn brk(&self) -> Vec<u8> { if self.ext { vec![0xE0, 0xF0, self.code] } else { vec![0xF0, self.code] } }
}

/// The packets (one key's make or break each) that type `text`: Shift around upper-case letters and shifted symbols. Err: a character no
/// key types.
pub fn type_packets(text: &str) -> Result<Vec<Vec<u8>>, String> {
    let shift = key("lshift").expect("lshift is in the table");
    let mut v = vec![];
    for c in text.chars() {
        if let Some(k) = KEYS.iter().find(|k| k.ch == Some(c)) { v.push(k.make()); v.push(k.brk()); continue; }
        let Some(k) = KEYS.iter().find(|k| k.shifted == Some(c)) else { return Err(format!("no key of the keyboard types {c:?}")) };
        v.extend([shift.make(), k.make(), k.brk(), shift.brk()]);
    }
    Ok(v)
}

/// The words of a byte the keyboard sent, after the bytes before it (`F0`, `E0`): "make A", "break A", "self-test passed", "ack".
pub fn describe(prev: &[u8], b: u8, from_host: bool) -> String {
    if from_host {
        return match (prev.last(), b) { (Some(0xED), x) => format!("LEDs: Scroll {}, Num {}, Caps {}", x & 1, x >> 1 & 1, x >> 2 & 1), (_, 0xED) => "set LEDs".into(), (_, 0xFF) => "reset".into(), (_, 0xEE) => "echo".into(), (_, 0xF2) => "read ID".into(), (_, 0xF3) => "repeat rate".into(), (_, 0xFE) => "resend".into(), _ => String::new() };
    }
    let ext = prev.last() == Some(&0xE0) || (prev.len() >= 2 && prev[prev.len() - 2] == 0xE0 && prev[prev.len() - 1] == 0xF0);
    let brk = prev.last() == Some(&0xF0);
    match b {
        0xAA if !brk => "self-test passed".into(),
        0xFA => "ack".into(),
        0xFE => "resend".into(),
        0xE0 | 0xF0 => String::new(),
        c => {
            let set: &[Key] = if ext { &EXT_KEYS } else { &KEYS };
            match set.iter().find(|k| k.code == c) { Some(k) => format!("{} {}", if brk { "break" } else { "make" }, k.name.to_uppercase()), None => String::new() }
        }
    }
}

/// One byte on the two lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Ps2Byte {
    /// time of the stop bit's clock edge (ns)
    pub t_ns: u64,
    /// sent by the design (host to device), else by the keyboard
    pub from_host: bool,
    pub byte: u8,
    /// odd parity, start 0 and stop 1 (and, host to device, the keyboard's acknowledge)
    pub ok: bool,
}

/// A clock low longer than this is the host holding it (the keyboard's phases are 40 us, or 4 us fast; a host holds it at least 90 us).
pub const HOST_LOW_NS: u64 = 60_000;

/// The bytes on a PS/2 clock line and data line (their level changes, ascending; a level that is not low reads high: released, pulled up).
pub fn decode(clk: &[(u64, Bit4)], data: &[(u64, Bit4)]) -> Vec<Ps2Byte> {
    let lo = |v: Bit4| v == Bit4::L;
    let data_at = |t: u64| data.iter().take_while(|c| c.0 <= t).last().map_or(false, |c| lo(c.1));
    #[derive(PartialEq)]
    enum S { Idle, Dev, Host }
    let (mut s, mut bits, mut n, mut low_from) = (S::Idle, [false; 12], 0usize, 0u64);
    let mut out = vec![];
    let mut prev_low = false;
    for &(t, v) in clk {
        let low = lo(v);
        if low == prev_low { continue; }
        prev_low = low;
        if low {
            low_from = t;
            match s {
                S::Idle => if data_at(t) { s = S::Dev; bits[0] = false; n = 1; },
                S::Dev => { bits[n] = !data_at(t); n += 1;
                    if n == 11 {
                        let byte = (0..8).fold(0u8, |a, i| a | (bits[1 + i] as u8) << i);
                        let ok = !bits[0] && bits[9] == (byte.count_ones() % 2 == 0) && bits[10];
                        out.push(Ps2Byte { t_ns: t, from_host: false, byte, ok }); s = S::Idle;
                    } }
                S::Host => {}
            }
        } else {
            if t.saturating_sub(low_from) > HOST_LOW_NS {
                // the host held the clock: a byte in progress is abandoned; data low now is a request to send
                s = if data_at(t) { n = 0; S::Host } else { S::Idle };
                continue;
            }
            if s == S::Host {
                n += 1;
                if n <= 10 { bits[n - 1] = !data_at(t); }
                if n == 11 {
                    let byte = (0..8).fold(0u8, |a, i| a | (bits[i] as u8) << i);
                    let ok = bits[8] == (byte.count_ones() % 2 == 0) && bits[9] && data_at(t);
                    out.push(Ps2Byte { t_ns: t, from_host: true, byte, ok }); s = S::Idle;
                }
            }
        }
    }
    out
}

/// The lock LEDs (bit 0 Scroll, 1 Num, 2 Caps) the host last set with ED, up to `t_ns`.
pub fn leds(bytes: &[Ps2Byte], t_ns: u64) -> Option<u8> {
    let host: Vec<&Ps2Byte> = bytes.iter().filter(|b| b.from_host && b.ok && b.t_ns <= t_ns).collect();
    host.windows(2).filter(|w| w[0].byte == 0xED).last().map(|w| w[1].byte & 7)
}

/// The words of a mouse packet (3 bytes, or 4 with the wheel): "packet: dx +10, dy -5, buttons left".
pub fn packet_words(p: &[u8]) -> String {
    let s = p[0];
    let dx = p[1] as i32 - if s & 0x10 != 0 { 256 } else { 0 };
    let dy = p[2] as i32 - if s & 0x20 != 0 { 256 } else { 0 };
    let btn: Vec<&str> = [(1u8, "left"), (2, "right"), (4, "middle")].iter().filter(|b| s & b.0 != 0).map(|b| b.1).collect();
    let mut w = format!("packet: dx {dx:+}, dy {dy:+}, buttons {}", if btn.is_empty() { "none".to_string() } else { btn.join("+") });
    if p.len() == 4 { w.push_str(&format!(", wheel {:+}", p[3] as i8)); }
    if s & 0xC0 != 0 { w.push_str(", overflow"); }
    w
}

/// The words of each byte between the design and the mouse (report 72), in order: the host's commands and arguments, the mouse's answers,
/// and its packets (3 bytes, 4 once it answered F2 with 03), counted from the acknowledge of F4 (enable) on; the words of a packet are on its
/// last byte.
pub fn mouse_words(bytes: &[Ps2Byte]) -> Vec<String> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut host: Vec<u8> = vec![];
    let (mut rep, mut four) = (false, false);
    let mut due: Vec<&'static str> = vec![];
    let mut cmd: Option<u8> = None;
    let mut pk: Vec<u8> = vec![];
    let mut last_dev: Option<u8> = None;
    for b in bytes {
        if b.from_host {
            let arg = matches!(host.last(), Some(0xF3) | Some(0xE8));
            out.push(match (host.last(), b.byte) {
                (Some(0xF3), x) => format!("sample rate {x}/s"),
                (Some(0xE8), x) => format!("resolution {x}"),
                (_, 0xFF) => "reset".into(), (_, 0xF6) => "set defaults".into(), (_, 0xF5) => "disable reporting".into(), (_, 0xF4) => "enable reporting".into(),
                (_, 0xF3) => "set sample rate".into(), (_, 0xE8) => "set resolution".into(), (_, 0xF2) => "read ID".into(), (_, 0xE9) => "status request".into(),
                (_, 0xFE) => "resend".into(), _ => String::new(),
            });
            pk.clear();
            if arg { due = vec!["ack"]; cmd = None; } else {
                cmd = Some(b.byte);
                due = match b.byte { 0xFF => vec!["ack", "self-test passed", "mouse ID"], 0xF2 => vec!["ack", "ID"], 0xE9 => vec!["ack", "status", "resolution", "sample rate"], 0xFE => vec![], _ => vec!["ack"] };
            }
            host.push(b.byte);
        } else {
            if !due.is_empty() {
                let w = due.remove(0);
                out.push(match w {
                    "ack" if b.byte == 0xFE => "resend".to_string(),
                    "ID" => { four = b.byte == 3; format!("ID {:02X}{}", b.byte, if four { " (wheel)" } else { "" }) }
                    "mouse ID" => format!("ID {:02X}", b.byte),
                    x => x.to_string(),
                });
                if due.is_empty() { match cmd { Some(0xF4) => rep = true, Some(0xF5) | Some(0xF6) => rep = false, Some(0xFF) => { rep = false; four = false; } _ => {} } }
            } else if !rep {
                out.push(match (last_dev, b.byte) { (_, 0xAA) => "self-test passed".into(), (Some(0xAA), 0x00) => "ID 00".into(), _ => String::new() });
            } else {
                pk.push(b.byte);
                if pk.len() == if four { 4 } else { 3 } { out.push(packet_words(&pk)); pk.clear(); } else { out.push(String::new()); }
            }
            last_dev = Some(b.byte);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_conversation_is_put_in_words() {
        let mk = |v: &[(bool, u8)]| v.iter().enumerate().map(|(i, x)| Ps2Byte { t_ns: i as u64, from_host: x.0, byte: x.1, ok: true }).collect::<Vec<_>>();
        let (h, d) = (true, false);
        let b = mk(&[(d, 0xAA), (d, 0x00), (h, 0xFF), (d, 0xFA), (d, 0xAA), (d, 0x00), (h, 0xF3), (d, 0xFA), (h, 0xC8), (d, 0xFA), (h, 0xF2), (d, 0xFA), (d, 0x03),
                     (h, 0xF4), (d, 0xFA), (d, 0x29), (d, 0x0A), (d, 0xFB), (d, 0x01)]);
        let w = mouse_words(&b);
        assert_eq!(w[..6], ["self-test passed", "ID 00", "reset", "ack", "self-test passed", "ID 00"]);
        assert_eq!(w[6..13], ["set sample rate", "ack", "sample rate 200/s", "ack", "read ID", "ack", "ID 03 (wheel)"]);
        assert_eq!(w[13..15], ["enable reporting", "ack"]);
        assert_eq!(w[18], "packet: dx +10, dy -5, buttons left, wheel +1");
        assert_eq!(packet_words(&[0x1E, 0xFF, 0x02]), "packet: dx -1, dy +2, buttons right+middle");
    }

    #[test]
    fn keys_and_text_give_set_2_codes() {
        assert_eq!(key("A").unwrap().make(), vec![0x1C]);
        assert_eq!(key("a").unwrap().brk(), vec![0xF0, 0x1C]);
        assert_eq!(key("up").unwrap().brk(), vec![0xE0, 0xF0, 0x75]);
        assert_eq!(key("z").unwrap().code, 0x1A, "the manual's figure prints 1Z");
        assert_eq!(type_packets("aB").unwrap(), vec![vec![0x1C], vec![0xF0, 0x1C], vec![0x12], vec![0x32], vec![0xF0, 0x32], vec![0xF0, 0x12]]);
        assert!(type_packets("é").is_err());
        let names = key_names();
        assert_eq!(names.len(), 75);
        let mut sorted = names.clone(); sorted.sort(); sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "names are unique");
        assert_eq!(describe(&[0xF0], 0x1C, false), "break A");
        assert_eq!(describe(&[0xE0], 0x75, false), "make UP");
        assert_eq!(describe(&[0xED], 0x04, true), "LEDs: Scroll 0, Num 0, Caps 1");
    }

    /// A device word and a host word drawn as the model makes them decode to their bytes; a word cut by a long clock low is dropped.
    #[test]
    fn the_decoder_reads_both_directions() {
        let (h, l) = (Bit4::H, Bit4::L);
        let (mut clk, mut dat) = (vec![(0u64, h)], vec![(0u64, h)]);
        let ph = 40_000u64;
        let mut t = 100_000u64;
        // device: 0x1C, parity odd (0x1C has 3 ones: parity 0)
        let word = |v: u8| -> Vec<bool> { let mut b = vec![false]; for i in 0..8 { b.push(v >> i & 1 == 1); } b.push(v.count_ones() % 2 == 0); b.push(true); b };
        for (i, bit) in word(0x1C).into_iter().enumerate() {
            dat.push((t + ph / 2, if bit { h } else { l }));
            clk.push((t + ph, l)); clk.push((t + 2 * ph, h));
            t += 2 * ph; let _ = i;
        }
        dat.push((t + ph / 2, h));
        // host: clock low 120 us, data low, clock released, then the keyboard clocks 11 times; the host sets each bit while the clock is low
        t += 200_000;
        clk.push((t, l)); dat.push((t + 100_000, l)); clk.push((t + 120_000, h)); t += 120_000;
        let hw = word(0xED);
        for i in 0..11 {
            clk.push((t + ph / 2, l));
            if i < 10 { let v = hw[i + 1]; dat.push((t + ph / 2 + 5_000, if v { h } else { l })); } else { dat.push((t + ph / 2 + 5_000, l)); }
            clk.push((t + ph / 2 + ph, h));
            t += 2 * ph;
        }
        dat.push((t, h));
        clk.sort_by_key(|c| c.0); dat.sort_by_key(|c| c.0);
        let got = decode(&clk, &dat);
        assert_eq!(got.iter().map(|b| (b.from_host, b.byte, b.ok)).collect::<Vec<_>>(), vec![(false, 0x1C, true), (true, 0xED, true)], "{got:?}");
    }
}

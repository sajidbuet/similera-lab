// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The Ethernet PHY's run (report 68): the settings, the frames the virtual PC sends (built here, FCS included), the RX file the model reads,
// the frame journal and the log it writes, the checks done here rather than in Verilog (FCS, runts, oversize, the inter-frame gap), the PHY's
// state at a time (from the log), pcap export and import, and a decoder for the packet viewer.
//
// Files in the build folder (little-endian): the RX file `RX_FILE`, records 'R' flags(1: bit 0 RXER) errpos(2) len(2) bytes; the journal
// `JNL`, records 'F' t_start(8, ps) t_end(8) dir(1: 0 board -> PC, 1 PC -> board, 2 loopback) flags(2) len(2) bytes; the log `LOG`, lines
// `<ps>\t<event>`.
use std::path::{Path, PathBuf};

pub const RX_FILE: &str = "board_eth_rx.bin";
pub const JNL: &str = "board_eth.frames";
pub const LOG: &str = "board_eth.log";
/// The longest frame the model keeps (bytes after the SFD, FCS included).
pub const FMAX: usize = 1536;
/// pcap: nanosecond magic, LINKTYPE_ETHERNET with the P bit and an FCS length of 2 (16-bit words: a 4-octet FCS; pcap-savefile(5)).
pub const PCAP_MAGIC_NS: u32 = 0xA1B2_3C4D;
pub const PCAP_MAGIC_US: u32 = 0xA1B2_C3D4;
pub const PCAP_LINK_FCS: u32 = 0x2400_0001;

/// Journal flags (report 68 section 3.7).
pub const F_NOSFD: u16 = 1;
pub const F_PARTIAL: u16 = 2;
pub const F_BEFORE_LINK: u16 = 4;
pub const F_RXER: u16 = 8;
pub const F_REPLY: u16 = 16;
pub const F_CUT: u16 = 32;
pub const F_DROPPED: u16 = 64;
pub const F_10M: u16 = 128;
pub const F_COLLISION: u16 = 256;

pub type Mac = [u8; 6];
pub type Ip = [u8; 4];

/// The link partner (author Q2): it advertises its mode and every lower one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Partner { #[default] Fd100, Hd100, Fd10, Hd10 }
impl Partner {
    pub const ALL: [Partner; 4] = [Partner::Fd100, Partner::Hd100, Partner::Fd10, Partner::Hd10];
    pub fn name(self) -> &'static str { match self { Partner::Fd100 => "100fd", Partner::Hd100 => "100hd", Partner::Fd10 => "10fd", Partner::Hd10 => "10hd" } }
    pub fn code(self) -> u8 { match self { Partner::Fd100 => 0, Partner::Hd100 => 1, Partner::Fd10 => 2, Partner::Hd10 => 3 } }
    pub fn parse(s: &str) -> Option<Partner> { Partner::ALL.into_iter().find(|p| p.name().eq_ignore_ascii_case(s.trim())) }
}
/// The PHY's times (author Q6): scaled (link 20 us) or realistic (link 1.5 s).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Timing { #[default] Scaled, Realistic }
impl Timing {
    pub fn name(self) -> &'static str { match self { Timing::Scaled => "scaled", Timing::Realistic => "realistic" } }
    pub fn parse(s: &str) -> Option<Timing> { match s.trim().to_ascii_lowercase().as_str() { "scaled" => Some(Timing::Scaled), "realistic" => Some(Timing::Realistic), _ => None } }
    /// The time a frame blinks LD24 off (report 68 section 3.4), ps.
    pub fn blink_ps(self) -> u64 { match self { Timing::Scaled => 10_000_000, Timing::Realistic => 30_000_000_000 } }
    /// The link time, ns.
    pub fn link_ns(self) -> u64 { match self { Timing::Scaled => 20_000, Timing::Realistic => 1_500_000_000 } }
}

pub fn parse_mac(s: &str) -> Result<Mac, String> {
    let t = s.trim();
    let p: Vec<&str> = t.split(':').collect();
    let bad = || format!("bad MAC address '{t}' (six hex bytes with ':')");
    if p.len() != 6 { return Err(bad()); }
    let mut m = [0u8; 6];
    for (i, x) in p.iter().enumerate() { if x.is_empty() || x.len() > 2 { return Err(bad()); } m[i] = u8::from_str_radix(x, 16).map_err(|_| bad())?; }
    Ok(m)
}
pub fn parse_ip(s: &str) -> Result<Ip, String> {
    let t = s.trim();
    let p: Vec<&str> = t.split('.').collect();
    let bad = || format!("bad IPv4 address '{t}'");
    if p.len() != 4 { return Err(bad()); }
    let mut a = [0u8; 4];
    for (i, x) in p.iter().enumerate() { a[i] = x.parse::<u8>().map_err(|_| bad())?; }
    Ok(a)
}
pub fn mac_text(m: &[u8]) -> String { m.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":") }
pub fn ip_text(a: &[u8]) -> String { a.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(".") }
/// Hex bytes (spaces and ':' allowed between them).
pub fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    let t: String = s.chars().filter(|c| !c.is_whitespace() && *c != ':' && *c != '-').collect();
    if t.is_empty() || t.len() % 2 != 0 || !t.chars().all(|c| c.is_ascii_hexdigit()) { return Err(format!("bad hex '{}'", s.trim())); }
    Ok((0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).unwrap()).collect())
}

/// CRC-32 of Ethernet (reflected, polynomial EDB88320h).
pub fn crc32(b: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for x in b { c ^= *x as u32; for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } }
    !c
}
/// Whether the last 4 bytes are the FCS of the rest.
pub fn fcs_ok(f: &[u8]) -> bool { f.len() >= 5 && crc32(&f[..f.len() - 4]).to_le_bytes() == f[f.len() - 4..] }
/// The ones' complement checksum of IP, ICMP and UDP.
pub fn inet_sum(b: &[u8], init: u32) -> u16 {
    let mut s = init;
    for c in b.chunks(2) { s += (c[0] as u32) << 8 | *c.get(1).unwrap_or(&0) as u32; }
    while s >> 16 != 0 { s = (s & 0xFFFF) + (s >> 16); }
    !(s as u16)
}

/// What the PC sends (report 68 section 3.6).
#[derive(Clone, Debug, PartialEq)]
pub enum Kind { Arp, Ping { n: u32, every_ns: u64 }, Udp { src: u16, port: u16, data: Vec<u8> }, Raw(Vec<u8>), Pcap(PathBuf) }
#[derive(Clone, Debug, PartialEq)]
pub struct Send { pub kind: Kind, pub badfcs: bool, pub rxer: Option<u16> }
/// A frame from the PC, FCS included; due at `t_ns`; `what` in words for the viewer and the timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame { pub t_ns: u64, pub bytes: Vec<u8>, pub rxer: Option<u16>, pub what: String }

/// The Ethernet settings of a run and what the PC sends.
#[derive(Clone, Debug, PartialEq)]
pub struct EthCfg {
    pub partner: Partner,
    pub timing: Timing,
    pub pc_mac: Mac,
    pub pc_ip: Ip,
    pub board_mac: Mac,
    pub board_ip: Ip,
    pub replies: bool,
    /// the frames the PC sends, by time (equal times keep the order of sending)
    pub frames: Vec<Frame>,
    /// the cable put in (true) or taken out from a time on (in from the start unless an entry says otherwise)
    pub cable: Vec<(u64, bool)>,
    /// the next IP identification and ping sequence number
    pub ip_id: u16,
    pub ping_seq: u16,
}
pub const PC_MAC: Mac = [0x02, 0, 0, 0, 0, 0x01];
pub const PC_IP: Ip = [192, 168, 1, 1];
pub const BOARD_MAC: Mac = [0x02, 0, 0, 0, 0, 0x0A];
pub const BOARD_IP: Ip = [192, 168, 1, 10];
/// The ping's identifier ("SI") and its data.
pub const PING_ID: u16 = 0x5349;
pub const UDP_SRC_PORT: u16 = 50000;
impl Default for EthCfg {
    fn default() -> Self {
        EthCfg { partner: Partner::Fd100, timing: Timing::Scaled, pc_mac: PC_MAC, pc_ip: PC_IP, board_mac: BOARD_MAC, board_ip: BOARD_IP, replies: true,
                 frames: vec![], cable: vec![], ip_id: 1, ping_seq: 1 }
    }
}

impl EthCfg {
    /// The model's run-time settings.
    pub fn plusargs(&self) -> Vec<String> {
        vec![format!("+similera_eth_timing={}", (self.timing == Timing::Realistic) as u8), format!("+similera_eth_partner={}", self.partner.code()),
             format!("+similera_eth_pcmac={}", self.pc_mac.iter().map(|b| format!("{b:02x}")).collect::<String>()),
             format!("+similera_eth_pcip={}", self.pc_ip.iter().map(|b| format!("{b:02x}")).collect::<String>()), format!("+similera_eth_replies={}", self.replies as u8)]
    }
    pub fn cable_at(&self, t_ns: u64) -> bool { self.cable.iter().filter(|e| e.0 <= t_ns).last().map_or(true, |e| e.1) }
    pub fn set_cable(&mut self, t_ns: u64, on: bool) { self.cable.retain(|e| e.0 != t_ns); self.cable.push((t_ns, on)); self.cable.sort_by_key(|e| e.0); }
    /// Frames due at `t_ns` (the value `rxn` of the model).
    pub fn count_at(&self, t_ns: u64) -> usize { self.frames.iter().filter(|f| f.t_ns <= t_ns).count() }
    fn ether(&self, dst: Mac, ty: u16) -> Vec<u8> { let mut v = dst.to_vec(); v.extend(self.pc_mac); v.extend(ty.to_be_bytes()); v }
    fn ipv4(&mut self, proto: u8, payload: &[u8]) -> Vec<u8> {
        let tot = (20 + payload.len()) as u16;
        let mut h = vec![0x45, 0];
        h.extend(tot.to_be_bytes()); h.extend(self.ip_id.to_be_bytes()); h.extend([0, 0, 64, proto, 0, 0]); h.extend(self.pc_ip); h.extend(self.board_ip);
        let c = inet_sum(&h, 0); h[10..12].copy_from_slice(&c.to_be_bytes());
        self.ip_id = self.ip_id.wrapping_add(1);
        h.extend(payload);
        h
    }
    /// The frames a send makes (FCS added; not yet in the list). `base`: the folder relative pcap paths are taken from.
    pub fn build(&mut self, t_ns: u64, s: &Send, base: &Path) -> Result<Vec<Frame>, String> {
        let mut out: Vec<Frame> = vec![];
        match &s.kind {
            Kind::Arp => {
                let mut f = self.ether([0xFF; 6], 0x0806);
                f.extend([0, 1, 8, 0, 6, 4, 0, 1]); f.extend(self.pc_mac); f.extend(self.pc_ip); f.extend([0; 6]); f.extend(self.board_ip);
                out.push(Frame { t_ns, bytes: f, rxer: None, what: format!("ARP who has {}", ip_text(&self.board_ip)) });
            }
            Kind::Ping { n, every_ns } => {
                for k in 0..*n as u64 {
                    let seq = self.ping_seq;
                    self.ping_seq = self.ping_seq.wrapping_add(1);
                    let mut ic = vec![8, 0, 0, 0];
                    ic.extend(PING_ID.to_be_bytes()); ic.extend(seq.to_be_bytes()); ic.extend(0u8..32);
                    let c = inet_sum(&ic, 0); ic[2..4].copy_from_slice(&c.to_be_bytes());
                    let mut f = self.ether(self.board_mac, 0x0800);
                    let ip = self.ipv4(1, &ic);
                    f.extend(ip);
                    out.push(Frame { t_ns: t_ns + k * every_ns, bytes: f, rxer: None, what: format!("ping {} seq {seq}", ip_text(&self.board_ip)) });
                }
            }
            Kind::Udp { src, port, data } => {
                let len = (8 + data.len()) as u16;
                let mut u = src.to_be_bytes().to_vec(); u.extend(port.to_be_bytes()); u.extend(len.to_be_bytes()); u.extend([0, 0]); u.extend(data);
                let ps = |a: &[u8]| (a[0] as u32) << 8 | a[1] as u32;
                let init = ps(&self.pc_ip[0..2]) + ps(&self.pc_ip[2..4]) + ps(&self.board_ip[0..2]) + ps(&self.board_ip[2..4]) + 17 + len as u32;
                let mut c = inet_sum(&u, init); if c == 0 { c = 0xFFFF; }
                u[6..8].copy_from_slice(&c.to_be_bytes());
                let mut f = self.ether(self.board_mac, 0x0800);
                let ip = self.ipv4(17, &u);
                f.extend(ip);
                out.push(Frame { t_ns, bytes: f, rxer: None, what: format!("UDP {}:{} -> {}:{port}, {} bytes", ip_text(&self.pc_ip), src, ip_text(&self.board_ip), data.len()) });
            }
            Kind::Raw(b) => {
                if !(14..=1514).contains(&b.len()) { return Err(format!("frame of {} bytes: 14 to 1,514 bytes before the FCS", b.len())); }
                let mut f = b.clone(); f.extend(crc32(&f).to_le_bytes());
                out.push(Frame { t_ns, bytes: f, rxer: None, what: format!("raw, {} bytes", b.len()) });
            }
            Kind::Pcap(p) => {
                let p = if p.is_absolute() { p.clone() } else { base.join(p) };
                let (recs, _) = read_pcap(&p)?;
                let t0 = recs.first().map_or(0, |r| r.0);
                let name = p.file_name().map_or(String::new(), |x| x.to_string_lossy().to_string());
                for (i, (t, b)) in recs.into_iter().enumerate() {
                    if !(18..=FMAX).contains(&b.len()) { continue; }
                    out.push(Frame { t_ns: t_ns + (t - t0), bytes: b, rxer: None, what: format!("{name} #{}", i + 1) });
                }
                if out.is_empty() { return Err(format!("{}: no Ethernet frame of 14 to 1,532 bytes", p.display())); }
            }
        }
        for f in out.iter_mut() {
            if !matches!(s.kind, Kind::Raw(_) | Kind::Pcap(_)) {
                while f.bytes.len() < 60 { f.bytes.push(0); }
                let c = crc32(&f.bytes); f.bytes.extend(c.to_le_bytes());
            }
            if s.badfcs { let n = f.bytes.len(); for b in &mut f.bytes[n - 4..] { *b ^= 0xFF; } f.what.push_str(", bad FCS"); }
            if let Some(e) = s.rxer {
                if e as usize >= f.bytes.len() { return Err(format!("rxer={e}: the frame has {} bytes", f.bytes.len())); }
                f.rxer = Some(e); f.what.push_str(&format!(", RXER from byte {e}"));
            }
        }
        Ok(out)
    }
    /// A send at `t_ns`: its frames go into the list. Returns them.
    pub fn send(&mut self, t_ns: u64, s: &Send, base: &Path) -> Result<Vec<Frame>, String> {
        let v = self.build(t_ns, s, base)?;
        for f in &v { let i = self.frames.iter().position(|x| x.t_ns > f.t_ns).unwrap_or(self.frames.len()); self.frames.insert(i, f.clone()); }
        Ok(v)
    }
    /// The settings in words (the run log).
    pub fn text(&self) -> String {
        format!("{} timing, partner {}, PC {} {}, board {} {}, replies {}, {} frame(s) from the PC", self.timing.name(), self.partner.name(), mac_text(&self.pc_mac), ip_text(&self.pc_ip),
                mac_text(&self.board_mac), ip_text(&self.board_ip), if self.replies { "on" } else { "off" }, self.frames.len())
    }
}

/// `--eth-send` and the hook `ethsend=` without the time: `<kind>[,<args>][,badfcs][,rxer=<n>]`; `pcap,<file>` takes the rest as the path.
pub fn parse_send(s: &str) -> Result<Send, String> {
    let s = s.trim();
    if let Some(p) = s.strip_prefix("pcap,") { return Ok(Send { kind: Kind::Pcap(PathBuf::from(p.trim())), badfcs: false, rxer: None }); }
    let mut t: Vec<&str> = s.split(',').collect();
    let (mut badfcs, mut rxer) = (false, None);
    while let Some(l) = t.last().map(|x| x.trim()) {
        if l == "badfcs" { badfcs = true; t.pop(); }
        else if let Some(v) = l.strip_prefix("rxer=") { rxer = Some(v.trim().parse::<u16>().map_err(|_| format!("bad rxer '{l}': a byte number"))?); t.pop(); }
        else { break; }
    }
    let kind = match t.first().map(|x| x.trim().to_ascii_lowercase()).unwrap_or_default().as_str() {
        "arp" => { if t.len() > 1 { return Err("arp takes no arguments".into()); } Kind::Arp }
        "ping" => {
            let n = match t.get(1) { Some(x) => x.trim().parse::<u32>().ok().filter(|n| (1..=1000).contains(n)).ok_or(format!("bad ping count '{}' (1 to 1000)", x.trim()))?, None => 1 };
            let every_ns = match t.get(2) { Some(x) => super::parse_time(x.trim())?, None => 1_000_000 };
            Kind::Ping { n, every_ns: every_ns.max(1) }
        }
        "udp" => {
            let port = t.get(1).and_then(|x| x.trim().parse::<u16>().ok()).ok_or("udp,<port>,<data>: bad port".to_string())?;
            let d = t[2.min(t.len())..].join(",");
            let data = match d.strip_prefix("hex:") { Some(h) => parse_hex(h)?, None => d.into_bytes() };
            if data.len() > 1472 { return Err(format!("UDP data of {} bytes: at most 1,472", data.len())); }
            Kind::Udp { src: UDP_SRC_PORT, port, data }
        }
        "raw" => Kind::Raw(parse_hex(&t[1.min(t.len())..].join(""))?),
        k => return Err(format!("unknown frame kind '{k}' (arp, ping, udp, raw, pcap)")),
    };
    Ok(Send { kind, badfcs, rxer })
}
/// `<time>,<kind>...` (`--eth-send`): the time and the send.
pub fn parse_timed_send(s: &str) -> Result<(u64, Send), String> {
    let (t, rest) = s.split_once(',').ok_or(format!("bad --eth-send '{s}': expected <time>,<kind>[,<args>]"))?;
    Ok((super::parse_time(t.trim())?, parse_send(rest)?))
}
/// `<time>,in|out` (`--eth-cable`).
pub fn parse_cable(s: &str) -> Result<(u64, bool), String> {
    let (t, v) = s.split_once(',').ok_or(format!("bad --eth-cable '{s}': expected <time>,in|out"))?;
    let on = match v.trim() { "in" => true, "out" => false, x => return Err(format!("bad --eth-cable '{x}': in or out")) };
    Ok((super::parse_time(t.trim())?, on))
}
/// `<mac>,<ip>` (`--eth-pc`, `--eth-board`).
pub fn parse_addr(s: &str) -> Result<(Mac, Ip), String> {
    let (m, i) = s.split_once(',').ok_or(format!("bad address '{s}': expected <mac>,<ip>"))?;
    Ok((parse_mac(m)?, parse_ip(i)?))
}

// ------------------------------------------------------------------------------------------------------------------------- files
/// An RX file record.
pub fn rx_record(f: &Frame) -> Vec<u8> {
    let n = f.bytes.len().min(FMAX);
    let mut v = vec![b'R', f.rxer.is_some() as u8];
    v.extend(f.rxer.unwrap_or(0).to_le_bytes()); v.extend((n as u16).to_le_bytes()); v.extend(&f.bytes[..n]);
    v
}
/// The RX file of a run: every frame in order.
pub fn write_rx(path: &Path, frames: &[Frame]) -> Result<(), String> {
    let v: Vec<u8> = frames.iter().flat_map(rx_record).collect();
    crate::fsx::write(path, v).map_err(|e| format!("cannot write {}: {e}", path.display()))
}
/// Live runs: frames appended to the RX file (flushed and closed before the count that makes them due is written).
pub fn append_rx(path: &Path, frames: &[Frame]) -> Result<(), String> {
    use std::io::Write;
    let mut f = crate::fsx::OpenOptions::new().append(true).create(true).open(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    for x in frames { f.write_all(&rx_record(x)).map_err(|e| format!("cannot write {}: {e}", path.display()))?; }
    f.flush().map_err(|e| e.to_string())
}

/// A frame of the journal.
#[derive(Clone, Debug, PartialEq)]
pub struct JFrame { pub t0: u64, pub t1: u64, pub dir: u8, pub flags: u16, pub bytes: Vec<u8> }
impl JFrame {
    pub fn dir_text(&self) -> &'static str { match self.dir { 0 => "board -> PC", 1 => "PC -> board", _ => "loopback" } }
    /// The flags in words.
    pub fn flags_text(&self) -> String {
        let n = [(F_NOSFD, "no SFD"), (F_PARTIAL, "partial byte"), (F_BEFORE_LINK, "before link-up"), (F_RXER, "RXER"), (F_REPLY, "reply"), (F_CUT, "cut"), (F_DROPPED, "dropped"), (F_10M, "10 Mb/s"), (F_COLLISION, "collision")];
        n.iter().filter(|(b, _)| self.flags & b != 0).map(|x| x.1).collect::<Vec<_>>().join(", ")
    }
}
/// The frames of a journal; a record cut short at the end is left out.
pub fn records(j: &[u8]) -> Vec<JFrame> {
    let mut v = vec![];
    let mut i = 0;
    while i + 22 <= j.len() && j[i] == b'F' {
        let u64le = |a: usize| u64::from_le_bytes(j[a..a + 8].try_into().unwrap());
        let n = u16::from_le_bytes([j[i + 20], j[i + 21]]) as usize;
        if i + 22 + n > j.len() { break; }
        v.push(JFrame { t0: u64le(i + 1), t1: u64le(i + 9), dir: j[i + 17], flags: u16::from_le_bytes([j[i + 18], j[i + 19]]), bytes: j[i + 22..i + 22 + n].to_vec() });
        i += 22 + n;
    }
    v
}

/// What SIMILERA checks on a frame (report 68 section 3.5): FCS, runt, oversize; and the gap to the frame before it in the same direction.
pub fn checks(fs: &[JFrame]) -> Vec<Vec<String>> {
    let mut out = vec![];
    for (k, f) in fs.iter().enumerate() {
        let mut v = vec![];
        if f.flags & (F_NOSFD | F_PARTIAL) == 0 {
            if !fcs_ok(&f.bytes) { v.push("bad FCS".to_string()); }
            if f.bytes.len() < 64 { v.push(format!("runt ({} bytes, at least 64)", f.bytes.len())); }
            let tagged = f.bytes.len() >= 14 && f.bytes[12..14] == [0x81, 0x00];
            let max = if tagged { 1522 } else { 1518 };
            if f.bytes.len() > max { v.push(format!("oversize ({} bytes, at most {max})", f.bytes.len())); }
        }
        // 96 bit times: 0.96 us at 100 Mb/s, 9.6 us at 10 Mb/s
        if f.dir == 0 {
            if let Some(p) = fs[..k].iter().rev().find(|p| p.dir == 0) {
                let need = if f.flags & F_10M != 0 { 9_600_000 } else { 960_000 };
                if f.t0 >= p.t1 && f.t0 - p.t1 < need { v.push(format!("gap {} ns after the frame before (at least {} ns)", (f.t0 - p.t1) / 1000, need / 1000)); }
            }
        }
        out.push(v);
    }
    out
}

/// A line of the log: time (ps) and the event.
pub fn log_lines(text: &str) -> Vec<(u64, String)> {
    text.lines().filter_map(|l| { let (t, e) = l.split_once('\t')?; Some((t.trim().parse::<u64>().ok()?, e.to_string())) }).collect()
}

/// The PHY at a time, from the log (report 68 section 3.10).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhyState {
    pub in_reset: bool,
    /// the link's mode ("100fd"), None when down
    pub link: Option<String>,
    pub cable: bool,
    pub energy: bool,
    pub isolate: bool,
    pub power_down: bool,
    pub loopback: bool,
    /// nINT low (asserted)
    pub nint: bool,
    /// LD24 (link, off while blinking) and LD23 (100 Mb/s)
    pub ld24: bool,
    pub ld23: bool,
    /// the last value read or written of each register
    pub regs: std::collections::BTreeMap<u8, u16>,
    pub timing: Timing,
}
pub fn state_at(log: &[(u64, String)], t_ps: u64) -> PhyState {
    let mut s = PhyState { cable: true, energy: true, ..Default::default() };
    let mut last_act: Option<u64> = None;
    for (t, e) in log.iter().filter(|x| x.0 <= t_ps) {
        let w: Vec<&str> = e.split_whitespace().collect();
        match w.as_slice() {
            ["init", "timing", tm, ..] => s.timing = Timing::parse(tm).unwrap_or_default(),
            ["reset", "low"] => { s = PhyState { in_reset: true, cable: s.cable, timing: s.timing, regs: s.regs.clone(), energy: true, ..Default::default() }; }
            ["reset", "high", ..] => s.in_reset = false,
            ["soft", "reset"] => { s.link = None; s.isolate = false; s.power_down = false; s.loopback = false; }
            ["link", "up", m] => s.link = Some(m.to_string()),
            ["link", "down"] => s.link = None,
            ["cable", "in"] => s.cable = true,
            ["cable", "out"] => { s.cable = false; s.link = None; }
            ["energy", "on"] => s.energy = true,
            ["energy", "off"] => s.energy = false,
            ["isolate", v] => s.isolate = *v == "on",
            ["power", v] => { s.power_down = *v == "down"; if s.power_down { s.link = None; } }
            ["loopback", v] => s.loopback = *v == "on",
            ["nint", v] => s.nint = *v == "0",
            ["smi", _, _, r, v, ..] => if let (Ok(r), Ok(v)) = (u8::from_str_radix(r.trim_end_matches('h'), 16), u16::from_str_radix(v.trim_end_matches('h'), 16)) { s.regs.insert(r, v); },
            ["tx", ..] | ["rx", ..] => last_act = Some(*t),
            _ => {}
        }
    }
    let blink = last_act.map_or(false, |a| t_ps < a + s.timing.blink_ps());
    s.ld24 = s.link.is_some() && !s.in_reset && !blink;
    s.ld23 = s.link.as_deref().map_or(false, |m| m.starts_with("100")) && !s.isolate && !s.in_reset;
    s
}

// ------------------------------------------------------------------------------------------------------------------------- pcap
/// Save capture: the frames (not dropped) starting up to `t_ps` (None: all) as a pcap file with nanosecond times and the FCS kept.
pub fn save_pcap(fs: &[JFrame], t_ps: Option<u64>, out: &Path) -> Result<usize, String> {
    let mut v: Vec<u8> = vec![];
    v.extend(PCAP_MAGIC_NS.to_le_bytes()); v.extend(2u16.to_le_bytes()); v.extend(4u16.to_le_bytes()); v.extend([0u8; 8]); v.extend(65535u32.to_le_bytes()); v.extend(PCAP_LINK_FCS.to_le_bytes());
    let mut n = 0;
    for f in fs.iter().filter(|f| f.flags & F_DROPPED == 0 && t_ps.map_or(true, |t| f.t0 <= t)) {
        let ns = f.t0 / 1000;
        v.extend(((ns / 1_000_000_000) as u32).to_le_bytes()); v.extend(((ns % 1_000_000_000) as u32).to_le_bytes());
        v.extend((f.bytes.len() as u32).to_le_bytes()); v.extend((f.bytes.len() as u32).to_le_bytes()); v.extend(&f.bytes);
        n += 1;
    }
    crate::fsx::write(out, v).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    Ok(n)
}
/// The records of a pcap file: (time in ns, bytes with an FCS; one is added unless the file says its records carry one) and the warnings.
pub fn read_pcap(p: &Path) -> Result<(Vec<(u64, Vec<u8>)>, Vec<String>), String> {
    let b = crate::fsx::read(p).map_err(|_| format!("file not found: {}", p.display()))?;
    if b.len() < 24 { return Err(format!("{}: not a pcap file", p.display())); }
    let m = u32::from_le_bytes(b[0..4].try_into().unwrap());
    let (le, ns) = match m {
        PCAP_MAGIC_US => (true, false), PCAP_MAGIC_NS => (true, true),
        x if x == PCAP_MAGIC_US.swap_bytes() => (false, false), x if x == PCAP_MAGIC_NS.swap_bytes() => (false, true),
        _ => return Err(format!("{}: not a pcap file", p.display())),
    };
    let u32at = |a: usize| { let x: [u8; 4] = b[a..a + 4].try_into().unwrap(); if le { u32::from_le_bytes(x) } else { u32::from_be_bytes(x) } };
    let lt = u32at(20);
    if lt & 0xFFFF != 1 { return Err(format!("{}: link type {} is not Ethernet (1)", p.display(), lt & 0xFFFF)); }
    let has_fcs = lt & 0x0400_0000 != 0 && lt >> 28 == 2;
    let (mut v, mut warns) = (vec![], vec![]);
    let mut i = 24;
    while i + 16 <= b.len() {
        let (s, sub, cap, orig) = (u32at(i) as u64, u32at(i + 4) as u64, u32at(i + 8) as usize, u32at(i + 12) as usize);
        i += 16;
        if i + cap > b.len() { break; }
        let mut d = b[i..i + cap].to_vec();
        i += cap;
        if cap < orig { warns.push(format!("{}: a record cut short ({cap} of {orig} bytes) is skipped", p.display())); continue; }
        if has_fcs { if d.len() >= 4 { d.truncate(d.len() - 4); } }
        let c = crc32(&d); d.extend(c.to_le_bytes());
        v.push((s * 1_000_000_000 + if ns { sub } else { sub * 1000 }, d));
    }
    Ok((v, warns))
}

// ------------------------------------------------------------------------------------------------------------------------- decode
/// One line for the frame list: source -> destination, type, summary.
pub fn summary(b: &[u8]) -> (String, String, String) {
    if b.len() < 14 { return (String::new(), "short".into(), format!("{} bytes", b.len())); }
    let sd = format!("{} -> {}", mac_text(&b[6..12]), mac_text(&b[0..6]));
    let et = u16::from_be_bytes([b[12], b[13]]);
    match et {
        0x0806 if b.len() >= 42 => {
            let op = u16::from_be_bytes([b[20], b[21]]);
            let s = match op { 1 => format!("who has {}? tell {}", ip_text(&b[38..42]), ip_text(&b[28..32])), 2 => format!("{} is at {}", ip_text(&b[28..32]), mac_text(&b[22..28])), _ => format!("op {op}") };
            (sd, "ARP".into(), s)
        }
        0x0800 if b.len() >= 34 => {
            let ihl = (b[14] & 15) as usize * 4;
            let (src, dst, proto) = (ip_text(&b[26..30]), ip_text(&b[30..34]), b[23]);
            let p = 14 + ihl;
            match proto {
                1 if b.len() >= p + 8 => {
                    let (ty, seq) = (b[p], u16::from_be_bytes([b[p + 6], b[p + 7]]));
                    let w = match ty { 8 => "echo request", 0 => "echo reply", _ => "ICMP" };
                    (format!("{src} -> {dst}"), "IPv4 ICMP".into(), format!("{w} seq {seq}"))
                }
                17 if b.len() >= p + 8 => {
                    let (sp, dp, l) = (u16::from_be_bytes([b[p], b[p + 1]]), u16::from_be_bytes([b[p + 2], b[p + 3]]), u16::from_be_bytes([b[p + 4], b[p + 5]]));
                    (format!("{src}:{sp} -> {dst}:{dp}"), "IPv4 UDP".into(), format!("{} bytes of data", l.saturating_sub(8)))
                }
                6 => (format!("{src} -> {dst}"), "IPv4 TCP".into(), String::new()),
                x => (format!("{src} -> {dst}"), "IPv4".into(), format!("protocol {x}")),
            }
        }
        _ => (sd, format!("type {et:04X}h"), String::new()),
    }
}
/// The decoded headers of a frame: (depth, text) lines.
pub fn decode(b: &[u8]) -> Vec<(u8, String)> {
    let mut v: Vec<(u8, String)> = vec![];
    if b.len() < 14 { v.push((0, format!("{} bytes: too short for an Ethernet header", b.len()))); return v; }
    let et = u16::from_be_bytes([b[12], b[13]]);
    v.push((0, "Ethernet".into()));
    v.push((1, format!("destination {}", mac_text(&b[0..6]))));
    v.push((1, format!("source {}", mac_text(&b[6..12]))));
    v.push((1, format!("type {et:04X}h")));
    if b.len() >= 5 { v.push((1, format!("FCS {:08X}h ({})", u32::from_le_bytes(b[b.len() - 4..].try_into().unwrap()), if fcs_ok(b) { "right" } else { "wrong" }))); }
    if et == 0x0806 && b.len() >= 42 {
        v.push((0, "ARP".into()));
        v.push((1, format!("hardware {}, protocol {:04X}h, sizes {}/{}", u16::from_be_bytes([b[14], b[15]]), u16::from_be_bytes([b[16], b[17]]), b[18], b[19])));
        v.push((1, format!("operation {} ({})", u16::from_be_bytes([b[20], b[21]]), match b[21] { 1 => "request", 2 => "reply", _ => "?" })));
        v.push((1, format!("sender {} {}", mac_text(&b[22..28]), ip_text(&b[28..32]))));
        v.push((1, format!("target {} {}", mac_text(&b[32..38]), ip_text(&b[38..42]))));
    } else if et == 0x0800 && b.len() >= 34 {
        let ihl = (b[14] & 15) as usize * 4;
        v.push((0, "IPv4".into()));
        v.push((1, format!("version {}, header {} bytes, total length {}", b[14] >> 4, ihl, u16::from_be_bytes([b[16], b[17]]))));
        v.push((1, format!("identification {:04X}h, flags/fragment {:04X}h, TTL {}, protocol {}", u16::from_be_bytes([b[18], b[19]]), u16::from_be_bytes([b[20], b[21]]), b[22], b[23])));
        let ok = b.len() >= 14 + ihl && inet_sum(&b[14..14 + ihl], 0) == 0;
        v.push((1, format!("header checksum {:04X}h ({})", u16::from_be_bytes([b[24], b[25]]), if ok { "right" } else { "wrong" })));
        v.push((1, format!("source {}, destination {}", ip_text(&b[26..30]), ip_text(&b[30..34]))));
        let p = 14 + ihl;
        if b[23] == 1 && b.len() >= p + 8 {
            v.push((0, "ICMP".into()));
            v.push((1, format!("type {}, code {}, checksum {:04X}h", b[p], b[p + 1], u16::from_be_bytes([b[p + 2], b[p + 3]]))));
            v.push((1, format!("identifier {:04X}h, sequence {}", u16::from_be_bytes([b[p + 4], b[p + 5]]), u16::from_be_bytes([b[p + 6], b[p + 7]]))));
        } else if b[23] == 17 && b.len() >= p + 8 {
            let l = u16::from_be_bytes([b[p + 4], b[p + 5]]) as usize;
            v.push((0, "UDP".into()));
            v.push((1, format!("source port {}, destination port {}", u16::from_be_bytes([b[p], b[p + 1]]), u16::from_be_bytes([b[p + 2], b[p + 3]]))));
            v.push((1, format!("length {l}, checksum {:04X}h", u16::from_be_bytes([b[p + 6], b[p + 7]]))));
            let d = &b[(p + 8).min(b.len())..(p + l).min(b.len().saturating_sub(4)).max(p + 8)];
            v.push((1, format!("data \"{}\"", d.iter().map(|c| if (0x20..0x7F).contains(c) { *c as char } else { '.' }).collect::<String>())));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crc_and_frames() {
        // the check value of CRC-32 ("123456789")
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let mut c = EthCfg::default();
        let f = c.build(1000, &parse_send("arp").unwrap(), Path::new(".")).unwrap();
        assert_eq!(f[0].bytes.len(), 64);
        assert!(fcs_ok(&f[0].bytes));
        let p = c.build(0, &parse_send("ping,3,50us").unwrap(), Path::new(".")).unwrap();
        assert_eq!(p.iter().map(|x| x.t_ns).collect::<Vec<_>>(), vec![0, 50_000, 100_000]);
        assert_eq!(inet_sum(&p[0].bytes[14..34], 0), 0);
        assert_eq!(inet_sum(&p[0].bytes[34..74], 0), 0);
        let u = c.build(0, &parse_send("udp,5000,hello,badfcs").unwrap(), Path::new(".")).unwrap();
        assert!(!fcs_ok(&u[0].bytes));
        assert_eq!(summary(&u[0].bytes).1, "IPv4 UDP");
        assert_eq!(parse_send("bogus").unwrap_err(), "unknown frame kind 'bogus' (arp, ping, udp, raw, pcap)");
        assert_eq!(parse_mac("02:00:00:00:0A").unwrap_err(), "bad MAC address '02:00:00:00:0A' (six hex bytes with ':')");
        assert_eq!(parse_send("raw,0011").map(|s| c.build(0, &s, Path::new(".")).unwrap_err()).unwrap(), "frame of 2 bytes: 14 to 1,514 bytes before the FCS");
    }
    #[test]
    fn journal_log_and_pcap() {
        let mut c = EthCfg::default();
        let f = c.build(0, &parse_send("arp").unwrap(), Path::new(".")).unwrap();
        let mut j = vec![b'F']; j.extend(1000u64.to_le_bytes()); j.extend(6000u64.to_le_bytes()); j.push(1); j.extend(0u16.to_le_bytes()); j.extend((64u16).to_le_bytes()); j.extend(&f[0].bytes);
        j.extend([b'F', 1, 2]);
        let r = records(&j);
        assert_eq!(r.len(), 1);
        assert!(checks(&r)[0].is_empty());
        let d = crate::fsx::temp_dir().join(format!("similera-eth-{}.pcap", std::process::id()));
        assert_eq!(save_pcap(&r, None, &d).unwrap(), 1);
        let (back, w) = read_pcap(&d).unwrap();
        let _ = crate::fsx::remove_file(&d);
        assert!(w.is_empty());
        assert_eq!((back[0].0, &back[0].1), (1, &f[0].bytes));
        let log = log_lines("0\tinit timing scaled partner 100fd\n20000000\tlink up 100fd\n30000000\ttx 64 bytes\n");
        let s = state_at(&log, 35_000_000);
        assert_eq!((s.link.as_deref(), s.ld24, s.ld23), (Some("100fd"), false, true));
        assert!(state_at(&log, 45_000_000).ld24);
    }
}

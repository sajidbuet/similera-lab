// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! The host bridge (report 73): UDP datagrams that PC programs send to 127.0.0.2:<port> enter the simulated board as frames from the
//! virtual PC (source port = the program's own port); the design's UDP frames to the virtual PC from a bridged port go back to the program
//! that last used the destination port. UDP only, no administrator rights (author 2026-12-09, E1-E4). The caller puts the incoming
//! datagrams into the run at the live end and hands over the journal as it grows.
use super::eth::{fcs_ok, EthCfg, JFrame, F_DROPPED};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

pub const ADDR: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);
/// The project key with the bridged ports (a comma list; default 5000).
pub const PORTS_KEY: &str = "board_eth_bridge_ports";
pub const DEFAULT_PORTS: [u16; 1] = [5000];
/// The model's virtual PC echoes UDP sent to this port (eth_phy.v); bridged only while its replies are off.
pub const ECHO_PORT: u16 = 7;
pub const MAX_PORTS: usize = 16;
/// The largest UDP data a frame takes (1,500 - 20 - 8).
pub const MAX_DATA: usize = 1472;

/// `5000, 5001`: the ports, without repeats, in the order given.
pub fn parse_ports(s: &str) -> Result<Vec<u16>, String> {
    let mut v: Vec<u16> = vec![];
    for x in s.split(',').map(str::trim).filter(|x| !x.is_empty()) {
        let p = x.parse::<u16>().ok().filter(|p| *p > 0).ok_or(format!("bad port '{x}': 1 to 65535"))?;
        if !v.contains(&p) { v.push(p); }
    }
    if v.is_empty() { return Err("no port given".into()); }
    if v.len() > MAX_PORTS { return Err(format!("{} ports: at most {MAX_PORTS}", v.len())); }
    Ok(v)
}

/// A datagram from a PC program: the bridged port it was sent to, the sender, the data.
#[derive(Clone, Debug, PartialEq)]
pub struct Datagram { pub port: u16, pub from: SocketAddr, pub data: Vec<u8> }

/// The UDP part of a frame (FCS included) to `to_ip`: (source port, destination port, data); None for anything else.
pub fn udp_to(f: &[u8], to_ip: [u8; 4]) -> Option<(u16, u16, Vec<u8>)> {
    if f.len() < 14 + 20 + 8 + 4 || f[12..14] != [0x08, 0x00] { return None; }
    let ip = &f[14..f.len() - 4];
    let ihl = ((ip[0] & 0x0F) as usize) * 4;
    if ip[0] >> 4 != 4 || ihl < 20 || ip[9] != 17 || ip[16..20] != to_ip { return None; }
    let tot = u16::from_be_bytes([ip[2], ip[3]]) as usize;
    if tot > ip.len() || tot < ihl + 8 || (u16::from_be_bytes([ip[6], ip[7]]) & 0x3FFF) != 0 { return None; }
    let u = &ip[ihl..tot];
    let len = u16::from_be_bytes([u[4], u[5]]) as usize;
    if len < 8 || len > u.len() { return None; }
    Some((u16::from_be_bytes([u[0], u[1]]), u16::from_be_bytes([u[2], u[3]]), u[8..len].to_vec()))
}

pub struct Bridge {
    socks: Vec<(u16, UdpSocket)>,
    /// the PC program behind each source port seen in its datagrams
    peers: HashMap<u16, SocketAddr>,
    /// journal frames already looked at
    seen: usize,
    pub n_in: u64,
    pub n_out: u64,
    /// what went wrong, newest last (ports in use, datagrams too long, replies to no program)
    pub notes: Vec<String>,
}

impl Bridge {
    /// Binds 127.0.0.2:<port> for each port. A port that cannot be bound, or the echo port while the virtual PC's replies are on, is left
    /// out with a note; the bridge still runs on the others.
    pub fn open(ports: &[u16], replies: bool) -> Bridge {
        let mut b = Bridge { socks: vec![], peers: HashMap::new(), seen: 0, n_in: 0, n_out: 0, notes: vec![] };
        for &p in ports {
            if p == ECHO_PORT && replies { b.note(format!("port {p} not bridged: the virtual PC echoes it (turn its replies off to bridge it)")); continue; }
            match UdpSocket::bind((ADDR, p)).and_then(|s| s.set_nonblocking(true).map(|_| s)) {
                Ok(s) => b.socks.push((p, s)),
                Err(e) => b.note(format!("port {p} not bridged: {ADDR}:{p} cannot be opened ({e})")),
            }
        }
        b
    }
    fn note(&mut self, s: String) { if self.notes.len() >= 50 { self.notes.remove(0); } self.notes.push(s); }
    /// The ports open now.
    pub fn ports(&self) -> Vec<u16> { self.socks.iter().map(|s| s.0).collect() }
    /// The datagrams waiting on every port (never blocks). Data over 1,472 bytes is dropped with a note.
    pub fn take_in(&mut self) -> Vec<Datagram> {
        let mut out = vec![];
        let mut buf = vec![0u8; 65536];
        let mut notes = vec![];
        for (p, s) in &self.socks {
            while let Ok((n, from)) = s.recv_from(&mut buf) {
                if n > MAX_DATA { notes.push(format!("datagram of {n} bytes from {from} to port {p} dropped: at most {MAX_DATA}")); continue; }
                self.peers.insert(from.port(), from);
                out.push(Datagram { port: *p, from, data: buf[..n].to_vec() });
            }
        }
        for n in notes { self.note(n); }
        self.n_in += out.len() as u64;
        out
    }
    /// The journal's new frames: each good UDP frame from the board to the virtual PC, sent from a bridged port, goes to the program that
    /// last used its destination port. Returns how many were sent.
    pub fn give_out(&mut self, jnl: &[JFrame], cfg: &EthCfg) -> usize {
        if jnl.len() < self.seen { self.seen = 0; }
        let mut sent = 0;
        let new: Vec<JFrame> = jnl[self.seen..].to_vec();
        self.seen = jnl.len();
        for f in new {
            if f.dir != 0 || f.flags & F_DROPPED != 0 || !fcs_ok(&f.bytes) { continue; }
            let Some((sp, dp, data)) = udp_to(&f.bytes, cfg.pc_ip) else { continue };
            let Some(sock) = self.socks.iter().find(|s| s.0 == sp).map(|s| &s.1) else { continue };
            match self.peers.get(&dp).copied() {
                Some(to) => match sock.send_to(&data, to) { Ok(_) => sent += 1, Err(e) => self.note(format!("reply to {to} not sent: {e}")) },
                None => self.note(format!("the design sent UDP from port {sp} to port {dp}: no PC program has used port {dp}")),
            }
        }
        self.n_out += sent as u64;
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boardsim::eth::{crc32, Kind, Send};

    #[test]
    fn ports_are_parsed_without_repeats() {
        assert_eq!(parse_ports("5000, 5001,5000").unwrap(), vec![5000, 5001]);
        assert!(parse_ports("0").is_err());
        assert!(parse_ports("70000").is_err());
        assert!(parse_ports(" , ").is_err());
    }

    #[test]
    fn a_frame_from_the_pc_carries_the_programs_port_and_udp_to_finds_it_back() {
        let mut c = EthCfg::default();
        let f = c.build(0, &Send { kind: Kind::Udp { src: 61234, port: 5000, data: b"SIMILERA".to_vec() }, badfcs: false, rxer: None }, std::path::Path::new(".")).unwrap();
        // the same frame seen from the other side: to the board's IP, so not "to the PC"
        assert_eq!(udp_to(&f[0].bytes, c.pc_ip), None);
        assert_eq!(udp_to(&f[0].bytes, c.board_ip), Some((61234, 5000, b"SIMILERA".to_vec())));
        assert!(f[0].what.contains(":61234 ->"), "{}", f[0].what);
    }

    #[test]
    fn the_designs_reply_goes_back_to_the_program() {
        let c = EthCfg::default();
        let mut br = Bridge::open(&[0], false); // port 0: the system picks one (test only)
        assert!(br.notes.is_empty(), "{:?}", br.notes);
        let port = br.socks[0].1.local_addr().unwrap().port();
        br.socks[0].0 = port;
        let prog = UdpSocket::bind((ADDR, 0)).unwrap();
        prog.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        prog.send_to(b"hello", (ADDR, port)).unwrap();
        let mut got = vec![];
        for _ in 0..50 { got = br.take_in(); if !got.is_empty() { break; } std::thread::sleep(std::time::Duration::from_millis(20)); }
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].data, b"hello");
        let pp = prog.local_addr().unwrap().port();
        assert_eq!(got[0].from.port(), pp);
        // the design's reply: board -> PC, from the bridged port to the program's port
        let mut u = port.to_be_bytes().to_vec(); u.extend(pp.to_be_bytes()); u.extend(13u16.to_be_bytes()); u.extend([0, 0]); u.extend(b"HELLO");
        let mut ip = vec![0x45, 0, 0, 33, 0, 1, 0, 0, 64, 17, 0, 0]; ip.extend(c.board_ip); ip.extend(c.pc_ip); ip.extend(&u);
        let mut f = c.pc_mac.to_vec(); f.extend(c.board_mac); f.extend([0x08, 0x00]); f.extend(ip);
        while f.len() < 60 { f.push(0); }
        let k = crc32(&f); f.extend(k.to_le_bytes());
        let bad = { let mut b = f.clone(); let n = b.len(); b[n - 1] ^= 1; b };
        let j = vec![JFrame { t0: 0, t1: 1, dir: 0, flags: 0, bytes: bad }, JFrame { t0: 2, t1: 3, dir: 0, flags: 0, bytes: f }];
        assert_eq!(br.give_out(&j, &c), 1, "the frame with a bad FCS is not sent; {:?}", br.notes);
        let mut buf = [0u8; 64];
        let (n, from) = prog.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"HELLO");
        assert_eq!(from.port(), port);
        assert_eq!(br.give_out(&j, &c), 0, "frames already seen are not sent again");
    }

    #[test]
    fn a_port_in_use_is_left_out_with_a_note() {
        let busy = UdpSocket::bind((ADDR, 0)).unwrap();
        let p = busy.local_addr().unwrap().port();
        let b = Bridge::open(&[p], false);
        assert!(b.ports().is_empty());
        assert!(b.notes[0].contains("cannot be opened"), "{:?}", b.notes);
    }

    #[test]
    fn the_echo_port_is_left_to_the_virtual_pc_while_its_replies_are_on() {
        let b = Bridge::open(&[ECHO_PORT], true);
        assert!(b.ports().is_empty());
        assert!(b.notes[0].contains("echoes"), "{:?}", b.notes);
    }
}

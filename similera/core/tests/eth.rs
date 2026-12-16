// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The Ethernet PHY (report 68 section 3.13): the part and its binding, the PHY model driven directly (`fixtures/eth-model/tb.v`: registers,
// link, interrupts, RMII, the virtual PC's replies), `eth-demo` modes 0-4 and `eth-oddr` in the three simulator paths (same log and journal),
// ODDR, the plain-run model, capture files, the CLI. The runs need the tool bundle (SIMILERA_BUNDLE); without it they say "skipped".
use similera_core::board::BoardPack;
use similera_core::boardsim::{self, eth, parts, BoardRun, Engine, RunOpts, SimSpec};
use similera_core::bundle::Tools;
use similera_core::project::Project;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures") }
fn nexys() -> BoardPack { BoardPack::builtin("nexys_a7_100").unwrap() }
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (s, d) = (e.path(), to.join(e.file_name()));
        if s.is_dir() { if !["build", "runs", "board-state"].iter().any(|x| e.file_name() == *x) { copy_dir(&s, &d); } } else { std::fs::copy(&s, &d).unwrap(); }
    }
}
fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-eth-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn tools() -> Option<Tools> {
    let b = PathBuf::from(std::env::var("SIMILERA_BUNDLE").ok()?);
    b.join("oss/bin/iverilog.exe").is_file().then(|| Tools::from_bundle(&b))
}
/// A fresh copy of a fixture (with `edit` applied to its Verilog file `v`).
fn scratch(fixture: &str, v: &str, tag: &str, edit: &dyn Fn(String) -> String) -> PathBuf {
    let work = tmp(tag);
    copy_dir(&fixtures().join(fixture), &work);
    let f = work.join(v);
    std::fs::write(&f, edit(std::fs::read_to_string(&f).unwrap())).unwrap();
    work
}
fn have(e: Engine, tools: &Tools) -> bool { e == Engine::Icarus || similera_core::vlt::find(&tools.root).map_err(|err| println!("skipped: {err}")).is_ok() }
/// A delay the fast path cannot take: the run uses Verilator's timing testbench.
fn with_delay(t: String) -> String { let i = t.rfind("endmodule").unwrap(); format!("{}  reg similera_dly = 1'b0;\n  always #7 similera_dly = ~similera_dly;\n{}", &t[..i], &t[i..]) }
fn cfg(sends: &[&str]) -> eth::EthCfg {
    let mut c = eth::EthCfg::default();
    for s in sends { let (t, x) = eth::parse_timed_send(s).unwrap(); c.send(t, &x, &fixtures()).unwrap(); }
    c
}
fn spec(e: Engine, run_ns: u64, params: &[(&str, &str)], c: Option<eth::EthCfg>) -> SimSpec {
    let mut s = SimSpec { run_ns, engine: e, overrides: params.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), ..Default::default() };
    s.timeline.eth = c;
    s
}
/// A run: the result, the PHY's log and its journal.
fn run(work: &Path, tools: &Tools, spec: &SimSpec) -> (BoardRun, String, Vec<u8>) {
    let p = Project::load(work).unwrap();
    let r = boardsim::run(&p, &nexys(), spec, tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
    assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
    let b = work.join("build");
    (r, std::fs::read_to_string(b.join(eth::LOG)).unwrap_or_default(), std::fs::read(b.join(eth::JNL)).unwrap_or_default())
}
fn leds(r: &BoardRun) -> String { boardsim::final_outputs(r).into_iter().find(|(n, _)| n == "LED").map(|x| x.1).unwrap_or_default() }
fn sum(b: &[u8], init: u32) -> u16 {
    let mut s = init;
    for c in b.chunks(2) { s += ((c[0] as u32) << 8) | *c.get(1).unwrap_or(&0) as u32; }
    while s > 0xFFFF { s = (s & 0xFFFF) + (s >> 16); }
    !(s as u16)
}
fn with_fcs(mut f: Vec<u8>) -> Vec<u8> { while f.len() < 60 { f.push(0); } let c = eth::crc32(&f); f.extend(c.to_le_bytes()); f }
const PC: [u8; 6] = [2, 0, 0, 0, 0, 1];
const PCIP: [u8; 4] = [192, 168, 1, 1];
/// The virtual PC's reply to a board frame, built here from report 68 section 3.6 (not with the code under test).
fn reply(q: &[u8]) -> Option<Vec<u8>> {
    let q = &q[..q.len() - 4];
    let mut f = q[6..12].to_vec();
    f.extend(PC);
    match (q[12], q[13]) {
        (8, 6) => {
            f.extend([8, 6, 0, 1, 8, 0, 6, 4, 0, 2]); f.extend(PC); f.extend(PCIP); f.extend(&q[22..32]);
        }
        (8, 0) => {
            let mut ip = q[14..34].to_vec();
            ip[6] = 0; ip[7] = 0; ip[8] = 64; ip[10] = 0; ip[11] = 0;
            ip[12..16].copy_from_slice(&q[30..34]); ip[16..20].copy_from_slice(&q[26..30]);
            let c = sum(&ip, 0); ip[10..12].copy_from_slice(&c.to_be_bytes());
            let tot = u16::from_be_bytes([q[16], q[17]]) as usize;
            let mut p = q[34..14 + tot].to_vec();
            match q[23] {
                1 => { p[0] = 0; p[2] = 0; p[3] = 0; let c = sum(&p, 0); p[2..4].copy_from_slice(&c.to_be_bytes()); }
                17 => {
                    p.swap(0, 2); p.swap(1, 3); p[6] = 0; p[7] = 0;
                    let mut ph = ip[12..20].to_vec(); ph.extend([0, 17]); ph.extend((p.len() as u16).to_be_bytes()); ph.extend(&p);
                    let c = sum(&ph, 0); p[6..8].copy_from_slice(&(if c == 0 { 0xFFFF } else { c }).to_be_bytes());
                }
                _ => return None,
            }
            f.extend([8, 0]); f.extend(ip); f.extend(p);
        }
        _ => return None,
    }
    Some(with_fcs(f))
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 1
#[test]
fn the_part_binds_with_refclk_only() {
    assert_eq!(parts::KINDS.len(), 13);
    let p = Project::load(&fixtures().join("eth-demo")).unwrap();
    for id in ["nexys_a7_100", "nexys_a7_50"] {
        let b = BoardPack::builtin(id).unwrap();
        assert_eq!(b.parts.len(), 17, "{id}");
        let m = boardsim::map(&p, &b);
        let e = parts::first(&m, "eth-rmii").unwrap_or_else(|| panic!("{id}: the PHY is not bound"));
        let roles = ["refclk", "txen", "txd0", "txd1", "crsdv", "rxd0", "rxd1", "rxer", "rstn", "mdc", "mdio", "intn"];
        let want = ["ETH_REFCLK", "ETH_TXEN", "ETH_TXD[0]", "ETH_TXD[1]", "ETH_CRSDV", "ETH_RXD[0]", "ETH_RXD[1]", "ETH_RXERR", "ETH_RSTN", "ETH_MDC", "ETH_MDIO", "ETH_INTN"];
        for (r, w) in roles.iter().zip(want) { assert_eq!(e.bit(r), Some(w), "{id} {r}"); }
        assert!(m.prims.contains(&"MMCME2_BASE") && !m.prims.contains(&similera_core::xprims::ETH_PHY));
    }
    // no ETH_REFCLK: not bound, a note
    let nr = boardsim::map(&Project::load(&fixtures().join("eth-noref")).unwrap(), &nexys());
    assert!(!parts::has(&nr, "eth-rmii"));
    assert!(nr.notes.iter().any(|n| n == "the design does not drive ETH_REFCLK: on the board the PHY gets no clock (its CLKIN comes from the FPGA); the Ethernet PHY is not simulated"), "{:?}", nr.notes);
    let d = nr.parts.iter().find(|d| d.model == "eth-rmii").unwrap();
    assert_eq!(parts::needs_text(&nr, d), "RMII: ETH_REFCLK, and any of ETH_TXEN, ETH_TXD0, ETH_TXD1, ETH_CRSDV, ETH_RXD0, ETH_RXD1 and ETH_MDC; ETH_RXERR, ETH_RSTN, ETH_MDIO and ETH_INTN optional");
    // an MDIO-only design that drives ETH_REFCLK binds; the missing inputs are tied idle
    let w = scratch("eth-noref", "eth_noref.v", "mdio", &|s| s.replace("output wire [0:0] LED);", "output wire [0:0] LED, output wire ETH_REFCLK);\n  assign ETH_REFCLK = CLK100MHZ;"));
    std::fs::write(w.join("eth_noref.xdc"), std::fs::read_to_string(w.join("eth_noref.xdc")).unwrap() + "set_property PACKAGE_PIN D5 [get_ports ETH_REFCLK]\nset_property IOSTANDARD LVCMOS33 [get_ports ETH_REFCLK]\n").unwrap();
    let m = boardsim::map(&Project::load(&w).unwrap(), &nexys());
    assert!(parts::has(&m, "eth-rmii"), "{:?}", m.notes);
    let tb = boardsim::testbench(&m, &SimSpec { run_ns: 1000, ..Default::default() }).unwrap();
    assert!(tb.contains(".txen(1'b0), .txd({1'b0, 1'b0})") || tb.contains(".txen(1'b0)"), "{tb}");
    let _ = std::fs::remove_dir_all(&w);
    // led4: not on the PHY's lines
    assert!(!parts::has(&boardsim::map(&Project::load(&fixtures().join("led4")).unwrap(), &nexys()), "eth-rmii"));
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 2-7
/// Compiles and runs `eth-model/tb.v` with the RX file of its header; returns the CHECK lines, the other output, the log and the journal.
fn model_run(t: &Tools, tag: &str, defs: &[(&str, u32)]) -> (Vec<(String, String)>, String, String, Vec<eth::JFrame>) {
    let d = tmp(tag);
    let mut c = eth::EthCfg::default();
    for s in ["0,arp", "1us,arp,badfcs", "2us,arp,rxer=20", "3us,arp"] { let (tt, x) = eth::parse_timed_send(s).unwrap(); c.send(tt, &x, &d).unwrap(); }
    eth::write_rx(&d.join("rx.bin"), &c.frames).unwrap();
    std::fs::write(d.join("phy.v"), parts::eth_plain_text()).unwrap();
    let mut a: Vec<String> = vec!["-g2012".into(), "-s".into(), "tb".into(), "-o".into(), "tb.vvp".into()];
    for (k, v) in defs { a.push("-P".into()); a.push(format!("tb.{k}={v}")); }
    let o = Command::new(&t.iverilog).args(&a).arg(fixtures().join("eth-model/tb.v")).arg("phy.v").current_dir(&d).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = Command::new(&t.vvp).arg("tb.vvp").current_dir(&d).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let ck = out.lines().filter_map(|l| l.strip_prefix("CHECK ")).filter_map(|l| l.split_once(' ')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let log = std::fs::read_to_string(d.join("tb.log")).unwrap();
    let j = eth::records(&std::fs::read(d.join("tb.frames")).unwrap());
    let _ = std::fs::remove_dir_all(&d);
    (ck, out, log, j)
}
fn get<'a>(ck: &'a [(String, String)], k: &str) -> &'a str { ck.iter().find(|x| x.0 == k).map(|x| x.1.as_str()).unwrap_or_else(|| panic!("no CHECK {k}")) }

#[test]
fn the_model_registers_link_and_frames() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    for partner in 0..4u32 {
        let (ck, out, log, j) = model_run(&t, &format!("model{partner}"), &[("PARTNER", partner)]);
        let ten = partner >= 2;
        // reset values (3.3), with the cable out
        for (k, v) in [("r2_early", "ffff"), ("r0", "3100"), ("r1", "7809"), ("r2", "0007"), ("r3", "c0f1"), ("r4", "01e1"), ("r5", "0000"), ("r6", "0000"), ("r17", "0000"), ("r18", "40e1"),
                       ("r26", "0000"), ("r27", "0000"), ("r29", "0000"), ("r30", "0000"), ("r31", "0040"), ("r7", "ffff"), ("r16", "ffff"),
                       // R/W, RO and unsupported writes; PHYAD
                       ("r2_wr", "1234"), ("r1_wr", "7809"), ("r4_wr", "2dff"), ("r7_wr", "ffff"), ("r31_wr", "0fe0"), ("r18_old", "ffff"), ("r18_new", "40e3"),
                       // primary interrupts: ENERGYON, AN complete, page received; cleared on read
                       ("nint_idle", "0001"), ("nint_link", "0000"), ("r29_link", "00c2"), ("r29_again", "0000"), ("nint_read", "0001"),
                       ("r1_link", "782d"), ("r6_link", "0003"), ("r6_again", "0001"), ("r17_link", "0002"),
                       ("nint_down", "0000"), ("r29_down", "0010"), ("r1_down", "7809"), ("r17_out", "0000"),
                       // alternate interrupts: cleared by writing 1 once the condition is gone
                       ("r29_alt", "00c2"), ("nint_alt", "0000"), ("r29_altkeep", "00c2"), ("r29_altdn", "00d2"), ("r29_altw1", "0012"), ("nint_altw1", "0000"),
                       ("r29_altup", "00d2"), ("r29_altw2", "00c2"), ("nint_masked", "0001"),
                       // forced 10 Mb/s half duplex, no common mode, soft reset (NASR kept)
                       ("r31_f10hd", "0044"), ("r1_f10hd2", "780d"), ("r1_none", "7809"), ("r1_none2", "7809"), ("r1_back2", "782d"),
                       ("r0_srdone", "3100"), ("r27_sr", "0800"), ("r2_sr", "0007"), ("r18_sr", "40e1"), ("r17_sr", "0002"),
                       ("r26_rxer", if ten { "0000" } else { "0001" }), ("drv_iso", "0000"), ("drv_back", "0001"), ("r1_pd2", "7809"), ("r1_pu2", "782d"),
                       ("r2_addr9", "ffff"), ("rx_count", "0007")] {
            assert_eq!(get(&ck, k), v, "partner {partner}: {k}\n{out}");
        }
        // the partner (3.4)
        let (r5, r31, m) = [("41e1", "1058", "100fd"), ("40e1", "1048", "100hd"), ("4061", "1054", "10fd"), ("4021", "1044", "10hd")][partner as usize];
        assert_eq!((get(&ck, "r5_link"), get(&ck, "r31_link")), (r5, r31), "partner {partner}");
        assert!(log.contains(&format!("link up {m}")), "partner {partner}\n{log}");
        // forced 100 Mb/s full duplex: the mismatch warning, or no link against a 10 Mb/s partner
        if ten { assert_eq!(get(&ck, "r1_f100fd2"), "7809"); assert!(log.contains("no link: the partner has no 100 Mb/s mode")); }
        else { assert_eq!((get(&ck, "r31_f100fd"), get(&ck, "r1_f100fd2")), ("0058", "780d")); assert!(log.contains("warn duplex mismatch: forced full duplex, the partner takes half duplex")); }
        for w in ["warn ETH_RSTN low for 50 us (at least 100 us, Table 5.8)", "warn write to register 1: read-only bits ignored", "warn write to unsupported register 7",
                  "warn SMI frame to PHY address 1 ignored", "warn SMI frame to PHY address 9 ignored", "no link: no common mode", "soft reset done", "cable out", "energy off",
                  "reply arp", "reply icmp", "reply udp", "note the PC does not answer an IP packet with options", "note the PC does not answer a frame with a bad FCS",
                  "note the PC does not answer a frame over 1,518 bytes", "loopback on", "isolate on", "warn tx while isolated", "power down", "warn tx while powered down",
                  "drop rx: link down", "warn MDIO driven by the design while the PHY drives it", "warn MDC period 250 ns (at least 400 ns)", "warn MDC high/low 200/50 ns (at least 160 ns)",
                  " us after ETH_RSTN rose ignored: the PHY answers from 16 us (on the board the first read failed)"] {
            assert!(log.contains(w), "partner {partner}: `{w}` not in the log\n{log}");
        }
        // the soft reset takes 5 us (scaled)
        let ev = eth::log_lines(&log);
        let at = |s: &str| ev.iter().find(|e| e.1 == s).unwrap().0;
        assert_eq!(at("soft reset done") - at("soft reset"), 5_000_000);
        // the journal: three RX file frames (bad FCS and RXER flagged), replies equal to frames built here, Rust's checks
        let rx: Vec<&eth::JFrame> = j.iter().filter(|f| f.dir == 1 && f.flags & eth::F_REPLY == 0 && f.flags & eth::F_DROPPED == 0).collect();
        assert_eq!(rx.len(), 3, "partner {partner}");
        assert!(eth::fcs_ok(&rx[0].bytes) && !eth::fcs_ok(&rx[1].bytes) && rx[2].flags & eth::F_RXER != 0);
        assert!(rx.iter().all(|f| (f.flags & eth::F_10M != 0) == ten));
        let tx: Vec<&eth::JFrame> = j.iter().filter(|f| f.dir == 0).collect();
        let replies: Vec<&eth::JFrame> = j.iter().filter(|f| f.dir == 1 && f.flags & eth::F_REPLY != 0).collect();
        assert_eq!(replies.len(), 3, "partner {partner}");
        for (q, r) in tx.iter().take(3).zip(&replies) { assert_eq!(Some(r.bytes.clone()), reply(&q.bytes), "partner {partner}: the reply to {}", eth::summary(&q.bytes).2); }
        let chk = eth::checks(&j);
        let of = |f: &eth::JFrame| chk[j.iter().position(|x| std::ptr::eq(x, f)).unwrap()].join("; ");
        assert_eq!(of(tx[4]), "bad FCS");
        assert_eq!(of(tx[5]), "runt (34 bytes, at least 64)");
        assert!(of(tx[6]).starts_with("gap "), "{}", of(tx[6]));
        assert_eq!(of(tx[7]), "oversize (1534 bytes, at most 1518)");
        assert!(tx.iter().all(|f| (f.flags & eth::F_10M != 0) == ten));
        assert_eq!(j.iter().filter(|f| f.dir == 2).count(), 2, "loopback: sent and received");
        assert_eq!(j.iter().filter(|f| f.flags & eth::F_DROPPED != 0).count(), 3, "isolate, power down, link down");
    }
}

/// Realistic timing: the link comes 1.5 s after reset (REF_CLK slowed to 1 MHz in the test).
#[test]
fn realistic_timing_links_after_one_and_a_half_seconds() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let (ck, out, log, _) = model_run(&t, "real", &[("SEQ", 1), ("TIMING", 1)]);
    assert_eq!((get(&ck, "r1_before"), get(&ck, "r1"), get(&ck, "r31")), ("7809", "782d", "1058"), "{out}");
    let ev = eth::log_lines(&log);
    let at = |s: &str| ev.iter().find(|e| e.1.starts_with(s)).unwrap().0;
    assert_eq!(at("link up 100fd") - at("reset high"), 1_500_000_000_000);
    assert!(log.contains("warn REF_CLK is 1.00 MHz (50 MHz expected)"));
}

/// Author 2026-12-09: ETH_REFCLK is left out of a run's VCD (it was 85 % of the value changes, report 69) unless the project key
/// `board_vcd_eth_refclk` = 1 asks for it; the map says so. Icarus and the fast path; the frames are the same either way.
#[test]
fn eth_refclk_is_in_the_vcd_only_when_the_project_asks() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    for e in [Engine::Icarus, Engine::Verilator] {
        if !have(e, &t) { continue; }
        let mut jnl = vec![];
        for (k, ask) in [false, true].into_iter().enumerate() {
            let work = scratch("eth-demo", "eth_demo.v", &format!("refclk-{}-{k}", e.key()), &|s| s);
            if ask { let f = work.join("similera.proj"); std::fs::write(&f, std::fs::read_to_string(&f).unwrap() + &format!("{}=1\n", boardsim::VCD_CLOCKS_KEY)).unwrap(); }
            let m = boardsim::map(&Project::load(&work).unwrap(), &nexys());
            assert_eq!(m.notes.iter().any(|n| n.starts_with("ETH_REFCLK is not recorded in the run's VCD")), !ask, "{:?}", m.notes);
            let (r, _, jb) = run(&work, &t, &spec(e, 100_000, &[("MODE", "1")], Some(cfg(&[]))));
            let text = std::fs::read_to_string(&r.vcd).unwrap();
            let v = similera_core::vcd::parse(&text).unwrap();
            let refclk = v.find("ETH_REFCLK", None);
            assert_eq!(refclk.is_some(), ask, "{} ask={ask}: ETH_REFCLK in the VCD", e.key());
            assert!(v.find("ETH_TXEN", None).is_some(), "the other Ethernet lines stay");
            println!("{} ask={ask}: VCD {} bytes", e.key(), text.len());
            jnl.push(jb);
            let _ = std::fs::remove_dir_all(&work);
        }
        assert_eq!(jnl[0], jnl[1], "the same frames");
    }
}
// ------------------------------------------------------------------------------------------------------------------------- acceptance 5, 8
/// `eth-demo` modes 0-4 and `eth-oddr`: the LEDs, the frames, and the same log and journal in the three paths.
#[test]
fn eth_demo_modes_give_the_same_log_in_three_paths() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let cases: [(&str, &str, &[&str], &str); 6] = [
        ("eth-demo", "0", &[], "1100000011110001"),
        ("eth-demo", "1", &[], "1"),
        ("eth-demo", "2", &["200us,arp", "250us,ping,3,50us"], "100"),
        ("eth-demo", "3", &["200us,udp,5000,hello"], "1"),
        ("eth-demo", "4", &[], "10"),
        ("eth-oddr", "1", &[], "1"),
    ];
    let mut base: Vec<(String, Vec<u8>)> = vec![];
    let mut n = 0;
    for (name, e, delay) in [("icarus", Engine::Icarus, false), ("fast path", Engine::Verilator, false), ("timing testbench", Engine::Verilator, true)] {
        if !have(e, &t) { continue; }
        for (k, (fx, mode, sends, led)) in cases.iter().enumerate() {
            let work = scratch(fx, "eth_demo.v", &format!("demo{n}-{k}"), &|s| if delay { with_delay(s) } else { s });
            let (r, log, jb) = run(&work, &t, &spec(e, 400_000, &[("MODE", mode)], Some(cfg(sends))));
            assert_eq!(leds(&r), *led, "{name} {fx} mode {mode}\n{log}");
            assert!(!log.contains("\twarn "), "{name} {fx} mode {mode}: {log}");
            let j = eth::records(&jb);
            assert!(eth::checks(&j).iter().all(|c| c.is_empty()), "{name} {fx} mode {mode}: {:?}", eth::checks(&j));
            match (*fx, *mode) {
                ("eth-demo", "0") => assert!(log.contains("smi rd 01h 02h 0007h") && log.contains("smi rd 01h 03h c0f1h"), "{log}"),
                (_, "1") => {
                    assert_eq!(j.len(), 1);
                    assert_eq!((j[0].dir, j[0].bytes.len(), &j[0].bytes[42..50]), (0, 64, &b"SIMILERA"[..]));
                    assert_eq!(&j[0].bytes[34..38], &[0x13, 0x88, 0x13, 0x88], "ports 5000");
                    assert_eq!(sum(&j[0].bytes[14..34], 0), 0, "the IP header checksum");
                    assert_eq!(log.contains("note TXD/TXEN change at the REF_CLK edge"), *fx == "eth-oddr", "{log}");
                }
                ("eth-demo", "2") => {
                    assert_eq!((j.iter().filter(|f| f.dir == 0).count(), j.iter().filter(|f| f.dir == 1).count()), (4, 4));
                }
                ("eth-demo", "3") => {
                    let (q, a) = (&j[0].bytes, &j[1].bytes);
                    assert_eq!((j[1].dir, &a[34..36], &a[36..38], &a[42..47]), (0, &q[36..38], &q[34..36], &b"hello"[..]));
                }
                ("eth-demo", "4") => assert_eq!(j.iter().filter(|f| f.flags & eth::F_REPLY != 0).count(), 2),
                _ => {}
            }
            if e == Engine::Icarus { base.push((log.clone(), jb.clone())); }
            else { assert_eq!((&log, &jb), (&base[k].0, &base[k].1), "{name} {fx} mode {mode} against Icarus"); }
            let _ = std::fs::remove_dir_all(&work);
        }
        n += 1;
    }
    // eth-oddr sends the bytes of eth-demo mode 1
    if !base.is_empty() { assert_eq!(eth::records(&base[1].1)[0].bytes, eth::records(&base[5].1)[0].bytes); }
    println!("{n} path(s) compared");
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 12
#[test]
fn oddr_edges_init_reset_set_and_enable() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = tmp("oddr");
    let models = similera_core::xprims::models_cfg(&["ODDR"], &Default::default());
    let tb = r#"`timescale 1ns/1ps
module tb;
  reg c = 1'b0, d1 = 1'b1, d2 = 1'b0, s1 = 1'b1, s2 = 1'b0, r = 1'b0, s = 1'b0, ra = 1'b0, ce = 1'b1, dd = 1'b1;
  wire q1, q1b, q2, qi, q3, q4, q5;
  always #5 c = ~c;
  ODDR #(.DDR_CLK_EDGE("OPPOSITE_EDGE")) o1 (.Q(q1), .C(c), .CE(1'b1), .D1(d1), .D2(d2), .R(1'b0), .S(1'b0));
  ODDR #(.DDR_CLK_EDGE("OPPOSITE_EDGE")) o1b (.Q(q1b), .C(c), .CE(1'b1), .D1(s1), .D2(s2), .R(1'b0), .S(1'b0));
  ODDR #(.DDR_CLK_EDGE("SAME_EDGE")) o2 (.Q(q2), .C(c), .CE(1'b1), .D1(s1), .D2(s2), .R(1'b0), .S(1'b0));
  ODDR #(.INIT(1'b1)) oi (.Q(qi), .C(1'b0), .CE(1'b1), .D1(1'b0), .D2(1'b0), .R(1'b0), .S(1'b0));
  ODDR #(.SRTYPE("SYNC")) o3 (.Q(q3), .C(c), .CE(1'b1), .D1(1'b0), .D2(1'b0), .R(r), .S(s));
  ODDR #(.SRTYPE("ASYNC")) o4 (.Q(q4), .C(c), .CE(1'b1), .D1(1'b1), .D2(1'b1), .R(ra), .S(1'b0));
  ODDR o5 (.Q(q5), .C(c), .CE(ce), .D1(dd), .D2(dd), .R(1'b0), .S(1'b0));
  initial begin
    #2 $display("CHECK init %b%b", qi, q1);
    #5 $display("CHECK rise %b", q1);
    #5 $display("CHECK fall %b", q1);
    #2 s1 = 1'b0; s2 = 1'b1;
    #3 s2 = 1'b0;
    #5 $display("CHECK same %b%b", q2, q1b);
    #1 s = 1'b1;
    #1 $display("CHECK s_wait %b", q3);
    #3 $display("CHECK s_edge %b", q3);
    r = 1'b1;
    #5 $display("CHECK rs %b", q3);
    r = 1'b0; s = 1'b0;
    #1 ra = 1'b1;
    #1 $display("CHECK async %b", q4);
    #2 ra = 1'b0;
    #2 $display("CHECK async_hold %b", q4);
    #4 $display("CHECK async_edge %b", q4);
    #1 ce = 1'b0; dd = 1'b0;
    #9 $display("CHECK ce_hold %b", q5);
    ce = 1'b1;
    #5 $display("CHECK ce_on %b", q5);
    $finish;
  end
endmodule
"#;
    std::fs::write(d.join("tb.v"), format!("{tb}{models}")).unwrap();
    let o = Command::new(&t.iverilog).args(["-g2012", "-s", "tb", "-o", "tb.vvp", "tb.v"]).current_dir(&d).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = Command::new(&t.vvp).arg("tb.vvp").current_dir(&d).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let got: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("CHECK ")).collect();
    assert_eq!(got, ["init 10", "rise 1", "fall 0", "same 10", "s_wait 0", "s_edge 1", "rs 0", "async 0", "async_hold 0", "async_edge 1", "ce_hold 1", "ce_on 0"], "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 13
/// `similera_lan8720a` in a student's testbench: SMI answers, and a frame from an RX file written by `similera-cli eth-frames`.
#[test]
fn the_plain_model_answers_smi_and_receives_a_frame() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = tmp("plain");
    let o = Command::new(env!("CARGO_BIN_EXE_similera-cli")).args(["eth-frames", "rx.bin", "0,arp", "10us,udp,7,hi"]).current_dir(&d).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("wrote rx.bin: 2 frame(s)"));
    let tb = r#"`timescale 1ns/1ps
module tb;
  reg refclk = 1'b0, rstn = 1'b0, mdc = 1'b0, mo = 1'b1, moe = 1'b0;
  wire crsdv, rxer, intn, mdio;
  wire [1:0] rxd;
  assign mdio = moe ? mo : 1'bz;
  always #10 refclk = ~refclk;
  similera_lan8720a #(.RX("rx.bin")) phy (.refclk(refclk), .txen(1'b0), .txd(2'b00), .crsdv(crsdv), .rxd(rxd), .rxer(rxer), .rstn(rstn), .mdc(mdc), .mdio(mdio), .intn(intn));
  integer i, n = 0, frames = 0;
  reg [15:0] v;
  reg [13:0] h;
  reg lp = 1'b0;
  // a frame ends when CRS_DV is low at two edges in a row (the model toggles it over the last byte)
  always @(posedge refclk) if ($time > 101000) begin
    if (crsdv === 1'b1) begin n = n + (lp ? 2 : 1); lp = 1'b0; end
    else if (n > 0 && !lp) lp = 1'b1;
    else if (n > 0) begin frames = frames + 1; $display("CHECK frame %0d", n / 4 - 8); n = 0; lp = 1'b0; end
  end
  initial begin
    #1 $display("CHECK straps %b%b%b", crsdv, rxd, rxer);
    #100000 rstn = 1'b1;
    #16000;
    h = {2'b01, 2'b10, 5'd1, 5'd3};
    moe = 1'b1;
    for (i = 0; i < 32; i = i + 1) begin #200 mdc = 1'b1; #200 mdc = 1'b0; end
    for (i = 13; i >= 0; i = i - 1) begin mo = h[i]; #200 mdc = 1'b1; #200 mdc = 1'b0; end
    moe = 1'b0;
    repeat (2) begin #200 mdc = 1'b1; #200 mdc = 1'b0; end
    for (i = 15; i >= 0; i = i - 1) begin #199 v[i] = mdio; #1 mdc = 1'b1; #200 mdc = 1'b0; end
    $display("CHECK reg3 %h", v);
    #60000 $display("CHECK frames %0d", frames);
    $finish;
  end
endmodule
"#;
    std::fs::write(d.join("tb.v"), format!("{tb}{}", similera_core::xprims::models_cfg(&[similera_core::xprims::ETH_PHY], &Default::default()))).unwrap();
    let o = Command::new(&t.iverilog).args(["-g2012", "-s", "tb", "-o", "tb.vvp", "tb.v"]).current_dir(&d).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = Command::new(&t.vvp).arg("tb.vvp").current_dir(&d).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let got: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("CHECK ")).collect();
    assert_eq!(got, ["straps 1111", "frame 64", "frame 64", "reg3 c0f1", "frames 2"], "{out}");
    let log = std::fs::read_to_string(d.join("eth.log")).unwrap();
    assert!(log.contains("reset high mode 111 phyad 1") && log.contains("link up 100fd") && log.contains("smi rd 01h 03h c0f1h"), "{log}");
    let j = eth::records(&std::fs::read(d.join("eth.frames")).unwrap());
    assert_eq!(j.iter().map(|f| (f.dir, f.bytes.len())).collect::<Vec<_>>(), [(1, 64), (1, 64)]);
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 10
/// Save capture: a pcap file with the journal's frames, read back; imported again as frames to send (FCS recomputed).
#[test]
fn capture_files_round_trip() {
    let d = tmp("pcap");
    let c = cfg(&["1us,arp", "2us,ping,2,3us", "9us,udp,7,hello,badfcs"]);
    let j: Vec<eth::JFrame> = c.frames.iter().enumerate().map(|(i, f)| eth::JFrame { t0: f.t_ns * 1000, t1: f.t_ns * 1000 + 5_000_000, dir: 1, flags: if i == 2 { eth::F_DROPPED } else { 0 }, bytes: f.bytes.clone() }).collect();
    let p = d.join("cap.pcap");
    assert_eq!(eth::save_pcap(&j, Some(3_000_000), &p).unwrap(), 2, "up to 3 us; the dropped frame left out");
    assert_eq!(eth::save_pcap(&j, None, &p).unwrap(), 3);
    let b = std::fs::read(&p).unwrap();
    assert_eq!((&b[0..4], &b[4..8], &b[16..20], &b[20..24]), (&[0x4D, 0x3C, 0xB2, 0xA1][..], &[2, 0, 4, 0][..], &65535u32.to_le_bytes()[..], &[1, 0, 0, 0x24][..]));
    // the records as written (times in ns, the FCS kept: a bad FCS stays visible)
    let mut recs: Vec<(u64, Vec<u8>)> = vec![];
    let mut i = 24;
    while i + 16 <= b.len() {
        let u = |a: usize| u32::from_le_bytes(b[a..a + 4].try_into().unwrap()) as u64;
        let (n, orig) = (u(i + 8) as usize, u(i + 12) as usize);
        assert_eq!(n, orig);
        recs.push((u(i) * 1_000_000_000 + u(i + 4), b[i + 16..i + 16 + n].to_vec()));
        i += 16 + n;
    }
    assert_eq!(i, b.len());
    assert_eq!(recs, j.iter().filter(|f| f.flags & eth::F_DROPPED == 0).map(|f| (f.t0 / 1000, f.bytes.clone())).collect::<Vec<_>>());
    assert!(!eth::fcs_ok(&recs[2].1), "the bad FCS is kept");
    let (back, warns) = eth::read_pcap(&p).unwrap();
    assert!(warns.is_empty());
    assert_eq!(back.iter().map(|r| r.0).collect::<Vec<_>>(), [1_000, 2_000, 9_000]);
    // import: each record at the event time plus its offset from the first
    let mut c2 = eth::EthCfg::default();
    let (t0, s) = eth::parse_timed_send(&format!("100us,pcap,{}", p.display())).unwrap();
    let v = c2.send(t0, &s, &d).unwrap();
    assert_eq!(v.iter().map(|f| f.t_ns).collect::<Vec<_>>(), [100_000, 101_000, 108_000]);
    assert!(v.iter().all(|f| eth::fcs_ok(&f.bytes)));
    // errors
    std::fs::write(d.join("x.pcap"), [0u8; 30]).unwrap();
    let mut lt = b.clone(); lt[20] = 101; lt[23] = 0;
    std::fs::write(d.join("raw.pcap"), lt).unwrap();
    for (f, e) in [("none.pcap", "file not found: "), ("x.pcap", ": not a pcap file"), ("raw.pcap", ": link type 101 is not Ethernet (1)")] {
        let err = eth::EthCfg::default().send(0, &eth::parse_send(&format!("pcap,{}", d.join(f).display())).unwrap(), &d).unwrap_err();
        assert!(err.contains(e), "{f}: {err}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 11
fn cli(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_similera-cli")).args(args).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}
#[test]
fn the_cli_options_and_their_errors() {
    let demo = fixtures().join("eth-demo");
    let p = demo.to_str().unwrap();
    for (opt, val, err) in [
        ("--eth-send", "1us,foo", "unknown frame kind 'foo' (arp, ping, udp, raw, pcap)"),
        ("--eth-send", "1us,raw,zz", "bad hex 'zz'"),
        ("--eth-send", "1us,raw,0102", "frame of 2 bytes: 14 to 1,514 bytes before the FCS"),
        ("--eth-send", "1us,pcap,C:\\no\\such.pcap", "file not found: C:\\no\\such.pcap"),
        ("--eth-pc", "02:00:00:00:00,192.168.1.1", "bad MAC address '02:00:00:00:00' (six hex bytes with ':')"),
        ("--eth-board", "02:00:00:00:00:0a,192.168.1", "bad IPv4 address '192.168.1'"),
        ("--eth-partner", "1000fd", "--eth-partner 1000fd: expected 100fd, 100hd, 10fd or 10hd"),
        ("--eth-timing", "slow", "--eth-timing slow: expected scaled or realistic"),
        ("--eth-replies", "maybe", "--eth-replies maybe: expected on or off"),
    ] {
        let (code, out) = cli(&["board-sim", p, opt, val]);
        assert!(code != 0 && out.contains(err), "{opt} {val}: exit {code}\n{out}");
    }
    // the settings are shown; on a design without the PHY the options are a warning only
    let (code, out) = cli(&["board-sim", p, "--eth-send", "200us,ping,2", "--eth-partner", "10hd", "--eth-timing", "realistic", "--eth-replies", "off", "--eth-cable", "1ms,out"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("#200000 similera_eth.rxn = 1;  // t = 200000 ns") && out.contains("#800000 similera_eth.cable = 0;  // t = 1000000 ns"), "{out}");
    let (code, out) = cli(&["board-sim", fixtures().join("led4").to_str().unwrap(), "--eth-send", "1us,arp"]);
    assert!(code == 0 && out.contains("warning: the design does not use the Ethernet PHY; --eth options ignored"), "{out}");
    // eth-frames
    let (code, out) = cli(&["eth-frames"]);
    assert!(code == 2 && out.contains("usage: similera-cli eth-frames"), "{out}");
}

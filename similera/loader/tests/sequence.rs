// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The load sequence against the model of the chip and of a 7-series configuration port (src/sim.rs) and against recorded byte streams.
// These tests prove the command sequence and bit order against AMD UG470 v1.17 Table 10-4 AS MODELLED; they say nothing about a real board.
use similera_loader::bitfile::{self, BitFile};
use similera_loader::jtag::Jtag;
use similera_loader::programmer::{JtagProgrammer, Phase, Programmer, DEFAULT_TCK_HZ, IR_DONE};
use similera_loader::sim::{SimCfg, SimFpga};
use similera_loader::tap::Tap;
use similera_loader::transport::{LdrError, Recorder};
use std::sync::atomic::{AtomicBool, Ordering};

fn bit_with(data: Vec<u8>) -> BitFile { bitfile::parse(&bitfile::build("t", "xc7a100tcsg324-1", "d", "t", &data)).unwrap() }

fn sim_for(data: &[u8]) -> SimFpga { SimFpga::new(SimCfg { expect: Some(data.to_vec()), ..SimCfg::default() }) }

#[test]
fn init_stream_is_golden() {
    let mut r = Recorder::default();
    r.replies.extend([0xFA, 0xAB]);
    let mut j = Jtag::new(r);
    j.init(6_000_000).unwrap();
    assert_eq!(j.tck_hz, 6_000_000);
    let s = j.t.stream();
    // sync probe, then: loop-back off, clock /5 off, adaptive off, 3-phase off, divisor 4, ADBUS 0xE8/0xEB, ACBUS 0x00/0x60; then five TMS ones
    assert_eq!(s, [0xAB, 0x87, 0x85, 0x8A, 0x97, 0x8D, 0x86, 0x04, 0x00, 0x80, 0xE8, 0xEB, 0x82, 0x00, 0x60, 0x4B, 0x04, 0x9F]);
}

#[test]
fn ir_shift_stream_is_golden() {
    let mut r = Recorder::default();
    r.replies.extend([0xFA, 0xAB]);
    let mut j = Jtag::new(r);
    j.init(6_000_000).unwrap();
    let base = j.t.stream().len();
    j.shift_ir(0x09, 6, false, Tap::RunTestIdle).unwrap(); // IDCODE
    let s = j.t.stream()[base..].to_vec();
    // TLR -> SHIFT-IR: TMS 0,1,1,0,0 (LSB first = 0b00110, TDI high); five IR bits LSB first; the sixth bit with TMS=1; EXIT1-IR -> UPDATE-IR -> RTI: TMS 1,0
    assert_eq!(s, [0x4B, 0x04, 0x86, 0x1B, 0x04, 0x09, 0x4B, 0x00, 0x01, 0x4B, 0x01, 0x81]);
    assert_eq!(j.state, Tap::RunTestIdle);
}

#[test]
fn detect_reads_the_idcode_from_the_model() {
    let mut p = JtagProgrammer::new(SimFpga::new(SimCfg::default()), DEFAULT_TCK_HZ, "d2xx-sim");
    let d = p.detect().unwrap();
    assert_eq!(d.raw_idcode, 0x1363_1093);
    assert_eq!(d.idcode, 0x0363_1093);
    assert_eq!(d.part, Some("xc7a100t"));
    assert_eq!(d.tck_hz, 6_000_000);
    assert_eq!(p.j.t.tap_state(), Tap::TestLogicReset);
    assert!(p.j.t.stats.ir_log.contains(&0x09), "the IDCODE instruction was loaded");
}

#[test]
fn detect_with_no_fpga_on_the_chain() {
    for stuck in [false, true] {
        let mut p = JtagProgrammer::new(SimFpga::new(SimCfg { no_fpga: true, stuck_tdo: stuck, ..SimCfg::default() }), DEFAULT_TCK_HZ, "d2xx-sim");
        let e = p.detect().unwrap_err();
        assert!(matches!(e, LdrError::NoFpgaOnChain { raw_idcode } if raw_idcode == if stuck { 0xFFFF_FFFF } else { 0 }), "{e:?}");
        assert_eq!(e.id(), "LDR-005");
    }
}

#[test]
fn mute_chip_fails_the_sync_check() {
    let mut p = JtagProgrammer::new(SimFpga::new(SimCfg { mute: true, ..SimCfg::default() }), DEFAULT_TCK_HZ, "d2xx-sim");
    let e = p.detect().unwrap_err();
    assert_eq!(e.id(), "LDR-004", "{e}");
}

#[test]
fn load_follows_ug470_table_10_4() {
    let data = bitfile::fake_config_data(40_000); // more than two 16 KiB chunks, not a multiple of 8 bits per chunk edge
    let bit = bit_with(data.clone());
    let mut p = JtagProgrammer::new(sim_for(&data), DEFAULT_TCK_HZ, "d2xx-sim");
    let mut seen = vec![];
    let rep = p.load(&bit, &mut |pr| seen.push((pr.phase.clone(), pr.bytes_done, pr.bytes_total)), &AtomicBool::new(false)).unwrap();
    let st = &p.j.t.stats;
    // instruction order: JPROGRAM, BYPASS until INIT, CFG_IN, JSTART, BYPASS (status)
    let ir = &st.ir_log;
    assert_eq!(ir[0], 0x0B, "JPROGRAM first: {ir:?}");
    let polls = ir.iter().skip(1).take_while(|x| **x == 0x3F).count();
    assert!(polls >= 4, "BYPASS polled until INIT rose (the model raises it after 3 captures): {ir:?}");
    assert_eq!(&ir[1 + polls..], [0x05, 0x0C, 0x3F], "CFG_IN, JSTART, BYPASS: {ir:?}");
    assert_eq!(rep.init_polls as usize, polls);
    // timing: at least 10 ms at the real TCK between INIT and CFG_IN (step 8, note 1), 2,000 clocks after JSTART (step 24)
    assert!(st.rti_clocks_before_cfg_in >= 60_000, "{} clocks", st.rti_clocks_before_cfg_in);
    assert!(st.rti_clocks_after_jstart >= 2000, "{} clocks", st.rti_clocks_after_jstart);
    // the data: every bit, first bit = MSB of the first byte (note 2)
    assert_eq!(st.cfg_bits.len(), data.len() * 8);
    assert!(st.cfg_bits[..8].iter().all(|b| *b), "the first byte of the data is FF: eight ones first");
    assert!(st.done, "the model reports DONE only for the exact data in the exact order");
    assert!(rep.ir_status & IR_DONE != 0);
    assert_eq!(rep.bytes, data.len());
    assert_eq!(p.j.t.tap_state(), Tap::TestLogicReset, "step 25");
    // progress: starts at Clearing, bytes_done never decreases, ends at Done with everything sent
    assert_eq!(seen.first().unwrap().0, Phase::Clearing);
    assert_eq!(*seen.last().unwrap(), (Phase::Done, data.len(), data.len()));
    let sent: Vec<usize> = seen.iter().filter(|s| s.0 == Phase::Sending).map(|s| s.1).collect();
    assert!(sent.windows(2).all(|w| w[0] <= w[1]) && sent.contains(&16384), "{sent:?}");
}

#[test]
fn the_model_is_sensitive_to_bit_order() {
    // the same stream against a device that expects every byte bit-reversed must NOT reach DONE: proves the check above is not vacuous
    let data = bitfile::fake_config_data(512);
    let reversed: Vec<u8> = data.iter().map(|b| b.reverse_bits()).collect();
    let mut p = JtagProgrammer::new(sim_for(&reversed), DEFAULT_TCK_HZ, "d2xx-sim");
    let e = p.load(&bit_with(data), &mut |_| {}, &AtomicBool::new(false)).unwrap_err();
    assert_eq!(e.id(), "LDR-006", "{e}");
}

#[test]
fn the_model_is_sensitive_to_the_wait_time() {
    // a loader that skipped step 8 would not get DONE: run the sequence by hand with only 1,000 clocks before CFG_IN
    let data = bitfile::fake_config_data(256);
    let mut j = Jtag::new(sim_for(&data));
    j.init(6_000_000).unwrap();
    j.shift_ir(0x0B, 6, false, Tap::RunTestIdle).unwrap();
    for _ in 0..6 { j.shift_ir(0x3F, 6, true, Tap::RunTestIdle).unwrap(); }
    j.clocks(1000).unwrap();
    j.shift_ir(0x05, 6, false, Tap::RunTestIdle).unwrap();
    j.shift_dr_stream(&data, Tap::RunTestIdle, &mut |_| true).unwrap();
    j.shift_ir(0x0C, 6, false, Tap::RunTestIdle).unwrap();
    j.clocks(2000).unwrap();
    assert!(!j.t.stats.done, "too short a wait must leave DONE low in the model");
}

#[test]
fn cancel_stops_between_chunks_and_resets_the_tap() {
    let data = bitfile::fake_config_data(60_000);
    let mut p = JtagProgrammer::new(sim_for(&data), DEFAULT_TCK_HZ, "d2xx-sim");
    let cancel = AtomicBool::new(false);
    let e = p.load(&bit_with(data), &mut |pr| { if pr.phase == Phase::Sending && pr.bytes_done >= 16384 { cancel.store(true, Ordering::Relaxed); } }, &cancel).unwrap_err();
    assert_eq!(e, LdrError::Cancelled);
    assert_eq!(p.j.t.tap_state(), Tap::TestLogicReset);
    assert!(!p.j.t.stats.done);
}

#[test]
fn load_from_the_real_header_fixture() {
    let b = bitfile::parse(include_bytes!("fixtures/led4-head.bit")).unwrap();
    let mut p = JtagProgrammer::new(sim_for(&b.data), DEFAULT_TCK_HZ, "d2xx-sim");
    let rep = p.load(&b, &mut |_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(rep.bytes, 256);
    assert!(p.j.t.stats.done);
}

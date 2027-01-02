// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The load of a Gowin chip against the model (src/sim.rs), whose USB chip refuses every command Sipeed's firmware may not know.
use similera_loader::d2xx::{channels_a, DeviceListNode, ID_FT2232H};
use similera_loader::gowin::{self, fake_fs};
use similera_loader::jtag::Cable;
use similera_loader::programmer::{JtagProgrammer, Phase, Programmer, DEFAULT_TCK_HZ};
use similera_loader::sim::{GowinSim, SimCfg, SimFpga};
use similera_loader::LdrError;
use std::sync::atomic::{AtomicBool, Ordering};

const ID: u32 = 0x1100_481B;

fn chip(cfg: SimCfg) -> JtagProgrammer<SimFpga> { JtagProgrammer::with_cable(SimFpga::new(cfg), Cable::Sipeed, DEFAULT_TCK_HZ, "sim") }
fn cfg(data: &[u8]) -> SimCfg { SimCfg { idcode: ID, expect: Some(data.to_vec()), gowin: Some(GowinSim { checksum: 0xBEEF, erase_polls: 4, ..Default::default() }), ..SimCfg::default() } }

#[test]
fn the_chip_number_is_read_with_plain_shifts() {
    let mut p = chip(cfg(&[]));
    let d = p.detect().unwrap();
    assert_eq!((d.raw_idcode, d.part), (ID, Some("GW1N-9C")));
    assert!(p.j.t.stats.refused.is_empty() && p.j.t.stats.ir_log.is_empty(), "nothing was written to the chip");
}

#[test]
fn a_design_is_loaded_three_times_in_a_row() {
    // longer than one USB transfer
    let fs = gowin::parse(&fake_fs(ID, 712, 64)).unwrap();
    let mut p = chip(cfg(&fs.data));
    for _ in 0..3 {
        let mut phases = vec![];
        let r = p.load_gowin(&fs, &mut |x| if phases.last() != Some(&x.phase) { phases.push(x.phase) }, &AtomicBool::new(false)).unwrap();
        assert_eq!(r.bytes, fs.data.len());
        assert!(r.ir_status & gowin::STATUS_DONE != 0 && r.ir_status & gowin::STATUS_STARTED != 0);
        assert_eq!(phases, [Phase::Clearing, Phase::Sending, Phase::Starting, Phase::Done]);
    }
    let s = &p.j.t.stats;
    assert!(s.refused.is_empty(), "{:02x?}", s.refused);
    assert_eq!(s.short_idle, 0, "six clocks after every instruction");
    assert!(s.ir_log.iter().all(|i| [0x02, 0x05, 0x08, 0x09, 0x0A, 0x12, 0x13, 0x15, 0x17, 0x3A, 0x41].contains(i)), "no instruction for the flash: {:02x?}", s.ir_log);
}

/// The fault of the first load on a real board: blocks as large as for Digilent's cable.
#[test]
fn large_blocks_lose_data_and_the_load_says_so() {
    let fs = gowin::parse(&fake_fs(ID, 712, 64)).unwrap();
    let mut blocks = vec![];
    let mut p = chip(cfg(&fs.data));
    p.load_gowin(&fs, &mut |_| {}, &AtomicBool::new(false)).unwrap();
    for w in &p.j.t.write_log { if w[0] == 0x11 { blocks.push(w.len() - 3); } }
    assert!(blocks.len() > 80 && blocks.iter().all(|b| *b <= 1024), "{blocks:?}");
}

/// Seen on a real board after loads that were killed halfway: every later load failed until the chip was restarted.
#[test]
fn a_chip_left_stuck_by_an_interrupted_load_is_restarted_first() {
    let fs = gowin::parse(&fake_fs(ID, 712, 64)).unwrap();
    let mut c = cfg(&fs.data);
    c.gowin.as_mut().unwrap().wedged = true;
    let mut p = chip(c);
    let r = p.load_gowin(&fs, &mut |_| {}, &AtomicBool::new(false)).unwrap();
    assert!(r.ir_status & gowin::STATUS_READY != 0 && r.ir_status & (gowin::STATUS_CRC_ERROR | gowin::STATUS_OTHER_PATH) == 0);
    assert_eq!(p.j.t.stats.ir_log.iter().filter(|i| **i == 0x3C).count(), 1, "restarted once");
    assert_eq!(p.j.t.stats.short_idle, 0);
}

/// A load that was ended by force: the USB chip takes the next bytes as the rest of its block, whatever they are.
#[test]
fn a_block_left_unfinished_by_an_ended_program_is_filled_up_first() {
    for owed in [1, 2, 300, 511, 512] {
        let mut c = cfg(&[]);
        c.gowin.as_mut().unwrap().owed = owed;
        assert_eq!(chip(c).detect().unwrap().raw_idcode, ID, "{owed} bytes missing");
    }
}

#[test]
fn a_file_for_another_chip_sends_nothing() {
    let fs = gowin::parse(&fake_fs(0x0000_081B, 9, 8)).unwrap();
    let mut p = chip(cfg(&fs.data));
    let e = p.load_gowin(&fs, &mut |_| {}, &AtomicBool::new(false)).unwrap_err();
    assert!(e.to_string().contains("nothing was sent") && p.j.t.stats.ir_log.is_empty(), "{e}");
    // an Artix-7
    let fs = gowin::parse(&fake_fs(ID, 9, 8)).unwrap();
    let mut p = JtagProgrammer::new(SimFpga::new(SimCfg::default()), DEFAULT_TCK_HZ, "sim");
    assert!(p.load_gowin(&fs, &mut |_| {}, &AtomicBool::new(false)).unwrap_err().to_string().contains("nothing was sent"));
}

#[test]
fn wrong_data_a_wrong_sum_and_a_stop_are_reported() {
    let fs = gowin::parse(&fake_fs(ID, 712, 64)).unwrap();
    let mut other = fs.data.clone(); other[900] ^= 1;
    let e = chip(cfg(&other)).load_gowin(&fs, &mut |_| {}, &AtomicBool::new(false)).unwrap_err();
    assert_eq!(e.id(), "LDR-006", "{e}");
    let mut c = cfg(&fs.data); c.gowin.as_mut().unwrap().checksum = 1;
    assert_eq!(chip(c).load_gowin(&fs, &mut |_| {}, &AtomicBool::new(false)).unwrap_err().id(), "LDR-006");
    let stop = AtomicBool::new(false);
    let e = chip(cfg(&fs.data)).load_gowin(&fs, &mut |p| if p.bytes_done > 0 { stop.store(true, Ordering::Relaxed) }, &stop).unwrap_err();
    assert_eq!(e, LdrError::Cancelled);
    let mut c = cfg(&fs.data); c.gowin.as_mut().unwrap().stuck = true;
    let e = chip(c).load_gowin(&fs, &mut |_| {}, &AtomicBool::new(false)).unwrap_err();
    assert!(e.to_string().contains("clearing the chip"), "{e}");
}

#[test]
fn with_two_boards_the_projects_kind_comes_first() {
    let n = |s: &str, d: &str| { let mut n = DeviceListNode::zeroed(); n.id = ID_FT2232H; n.serial[..s.len()].copy_from_slice(s.as_bytes()); n.description[..d.len()].copy_from_slice(d.as_bytes()); n };
    let l = [n("A", "USB Debugger A"), n("B", "USB Debugger B"), n("210292AD3719A", "Digilent USB Device A"), n("210292AD3719B", "Digilent USB Device B")];
    assert_eq!(channels_a(&l, Some(true)), [0, 2]);
    assert_eq!(channels_a(&l, Some(false)), [2, 0]);
    assert_eq!(channels_a(&l, None), [0, 2]);
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! Phase 9h: a live board run in Celox through `boardsim::run`: a design of the checked set runs there and follows the control file; another one runs in
//! Icarus, with the reason. One test, as the state is one per process. Needs SIMILERA_BUNDLE and the program (SIMILERA_CELOX or the bundle's celox folder).
use similera_core::{board::BoardPack, boardsim::*, bundle::Tools, celox, project::Project};
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Arc}, time::{Duration, Instant}};

const NOT_MODELLED: &str = "the board parts of this design are simulated by Icarus only";

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() { let t = to.join(e.file_name()); if e.path().is_dir() { if e.file_name() != "build" && e.file_name() != "runs" { copy(&e.path(), &t); } } else { std::fs::copy(e.path(), t).unwrap(); } }
}

/// Runs `name` live until it has simulated `ns`, presses `press` at half of it, stops it, and gives the run, its log and the state meanwhile.
fn live(name: &str, tools: &Tools, press: &str, ns: u64) -> (BoardRun, Vec<String>, celox::State, u64) {
    let work = std::env::temp_dir().join(format!("similera_celox_live_{}", std::process::id())).join(format!("{name} x")); let _ = std::fs::remove_dir_all(&work);
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name), &work); std::fs::create_dir_all(work.join("build")).unwrap();
    let p = Project::load(&work).unwrap(); let b = BoardPack::for_part(&p.part).unwrap(); let m = map(&p, &b); let fields = live_fields(&m);
    let (ctl, vcd): (PathBuf, PathBuf) = (work.join("build").join("board_live.txt"), work.join("build").join("board.vcd")); let mut tl = Timeline::default();
    std::fs::write(&ctl, live_line(&m, &fields, 1, &tl, 0)).unwrap();
    let spec = SimSpec { live: Some(Live { ctl: similera_core::exec::fwd(&ctl), poll_ns: LIVE_POLL_NS }), ..Default::default() };
    let cancel = Arc::new(AtomicBool::new(false)); let (c2, p2, b2, t2) = (cancel.clone(), Project::load(&work).unwrap(), b.clone(), tools.clone());
    let h = std::thread::spawn(move || { let mut log = vec![]; let r = run(&p2, &b2, &spec, &t2, &RunOpts { record: false, celox: true, ..Default::default() }, Some(&c2), &mut |l| log.push(l.to_string())); (r, log) });
    let time = || { let t = std::fs::read_to_string(&vcd).unwrap_or_default(); let k = if t.contains("1ps") { 1000 } else { 1 }; t.lines().rev().find_map(|l| l.strip_prefix('#')?.parse::<u64>().ok()).unwrap_or(0) / k };
    let wait = |n: u64| { let t0 = Instant::now(); while time() < n { assert!(t0.elapsed() < Duration::from_secs(60) && !h.is_finished(), "{name}: the run stands at {} ns", time()); std::thread::sleep(Duration::from_millis(20)); } time() };
    let t = wait(ns / 2); tl.set(&m, press, t, true).unwrap(); std::fs::write(&ctl, live_line(&m, &fields, 2, &tl, t)).unwrap(); wait(t + ns / 2);
    let s = celox::state(); cancel.store(true, Ordering::Relaxed); let (r, log) = h.join().unwrap(); (r.unwrap(), log, s, t)
}

#[test]
fn a_live_run_uses_celox_when_it_can_and_icarus_when_not() {
    let Ok(root) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return }; let tools = Tools::from_bundle(Path::new(&root));
    if celox::find(&tools.root).is_none() { println!("skipped: {} not found", celox::EXE); return }
    // the switch lights its LED
    let (r, log, s, t) = live("web-board", &tools, "sw0", 4_000_000);
    assert_eq!((s, &r.stopped), (celox::State::On, &Some(Stopped::Cancelled)), "{log:?}"); assert!(std::fs::read_to_string(&r.vcd).unwrap().contains("SIMILERA with Celox"));
    use similera_core::value4::Bit4::{H, L}; let rp = Replay::of_run(&r, 0).unwrap();
    assert_eq!((rp.res_at("led0", t - 100_000), rp.res_at("led0", rp.end_ns - 10_000)), (Some(L), Some(H)));
    // a design with a sensor: Icarus, and why
    let (r, log, s, _) = live("sensor-demo", &tools, "sw0", 1_000_000);
    assert_eq!(s, celox::State::Off(NOT_MODELLED.into())); assert_eq!(r.stopped, Some(Stopped::Cancelled)); assert!(log.iter().any(|l| l.contains("Celox does not run this design, so Icarus Verilog does: ") && l.ends_with(NOT_MODELLED)), "{log:?}");
    assert!(!std::fs::read_to_string(&r.vcd).unwrap().contains("Celox"));
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("similera_celox_live_{}", std::process::id())));
}

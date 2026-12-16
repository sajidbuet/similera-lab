// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-7 acceptance (spec 43, section 5, row 9): editing the clock period rewrites `create_clock`, and the target in the nextpnr log is the field.
//   clock_field_rewrites_the_fixture_and_nothing_else   no tools: the led4 fixture's constraints at 100 MHz and 200 MHz, every other line the same
//   clock_field_target_in_the_log_equals_the_field      needs SIMILERA_BUNDLE: led4 built at 100 MHz and at 200 MHz (probe P5: the XDC create_clock
//                                                       wins over --freq): the Reports model's target is 100.00 and 200.00 MHz
//   clock_field_refusals                                several clocks and a bad value are refused and the file is not touched
// The tool test prints `skipped` and passes vacuously when SIMILERA_BUNDLE is unset: a report must say whether it ran.
use similera_core::clockcfg::{self, ClockError, Unit};
use similera_core::{cli, report};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }
fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }
}
fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-clock-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn clock_field_rewrites_the_fixture_and_nothing_else() {
    let xdc = std::fs::read_to_string(fixtures().join("led4").join("led4.xdc")).unwrap();
    assert_eq!(clockcfg::single_period(&xdc), Some(10.0));
    for (mhz, line) in [(100.0, "create_clock -period 10.000 [get_ports clk]"), (200.0, "create_clock -period 5.0 [get_ports clk]"), (50.0, "create_clock -period 20.0 [get_ports clk]")] {
        let out = clockcfg::set_period(&xdc, clockcfg::to_ns(mhz, Unit::Mhz), None).unwrap();
        assert!(out.lines().any(|l| l == line), "{mhz} MHz: {out}");
        assert_eq!(xdc.lines().filter(|l| !l.starts_with("create_clock")).collect::<Vec<_>>(), out.lines().filter(|l| !l.starts_with("create_clock")).collect::<Vec<_>>(), "only the create_clock line changes");
        assert!(clockcfg::target_line(&out).contains(&format!("{mhz:.2} MHz")));
    }
    // setting the value it already has leaves the text as it is (the number format `10.000` is kept)
    assert_eq!(clockcfg::set_period(&xdc, 10.0, None).unwrap(), xdc);
}

#[test]
fn clock_field_refusals() {
    let two = "create_clock -name a -period 10 [get_ports clk]\ncreate_clock -name b -period 20 [get_ports clk2]\n";
    assert!(matches!(clockcfg::set_period(two, 5.0, None), Err(ClockError::Several(_))));
    let one = "create_clock -period 10 [get_ports clk]\n";
    for bad in [0.0, -1.0, f64::NAN, 0.2, 99_999.0] { assert!(matches!(clockcfg::set_period(one, bad, None), Err(ClockError::Invalid(_))), "{bad}"); }
    assert_eq!(clockcfg::set_period("", 10.0, None), Err(ClockError::NoClock));
    // the refusal text carries the id of the table
    assert!(clockcfg::set_period(two, 5.0, None).unwrap_err().to_string().starts_with("CLK-001"));
    assert_eq!(clockcfg::ClockError::NoClock.to_msg("t").id, "CLK-003");
}

#[test]
fn clock_field_target_in_the_log_equals_the_field() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE is not set (no tools)"); return };
    let d = temp("led4");
    copy_dir(&fixtures().join("led4"), &d);
    let xdc_path = d.join("led4.xdc");
    let original = std::fs::read_to_string(&xdc_path).unwrap();
    let mut seen = vec![];
    for mhz in [100.0, 200.0] {
        std::fs::write(&xdc_path, clockcfg::set_period(&original, clockcfg::to_ns(mhz, Unit::Mhz), None).unwrap()).unwrap();
        let rc = cli::run(vec!["build".into(), d.to_string_lossy().into_owned(), "--to".into(), "impl".into(), "--bundle".into(), b.clone()]);
        assert_eq!(rc, 0, "build to implementation at {mhz} MHz");
        let r = report::load_with(&d, None);
        let t = r.clocks.first().expect("a clock in the report").target_mhz;
        assert!((t - mhz).abs() < 0.01, "target in the log {t} MHz, field {mhz} MHz");
        // the log says it in its own words too
        let log = std::fs::read_to_string(d.join("build").join("pnr.log")).unwrap();
        assert!(log.lines().filter(|l| l.contains("Max frequency for clock")).last().map_or(false, |l| l.contains(&format!("at {mhz:.2} MHz"))), "{}", log.lines().filter(|l| l.contains("Max frequency")).last().unwrap_or(""));
        seen.push(t);
    }
    eprintln!("targets in the nextpnr log: {seen:?}");
    let _ = std::fs::remove_dir_all(d);
}

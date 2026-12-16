// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-07: the two-clock fixture through Run Implementation: both input clocks constrained, the MMCM's clk50 derived by nextpnr, the paths
// between clocks listed, no TIM finding on the fixture's constraints file, and the report named by the ports. Runs only when SIMILERA_BUNDLE
// points at a bundle; otherwise it prints `skipped` and passes vacuously.
use similera_core::{cli, report};
use std::path::Path;

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn copy_dir(src: &Path, dst: &Path) { std::fs::create_dir_all(dst).unwrap(); for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } } }

#[test]
fn twoclk_report_has_derived_clocks_and_crossings() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let base = std::env::temp_dir().join(format!("similera-timing-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let proj = base.join("twoclk");
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("twoclk"), &proj);
    assert_eq!(cli::run(vec!["build".into(), proj.display().to_string(), "--to".into(), "impl".into(), "--bundle".into(), b.clone()]), 0, "Run Implementation");
    let r = report::load(&proj);
    let names: Vec<&str> = r.clocks.iter().map(|c| c.clock.as_str()).collect();
    eprintln!("clocks {names:?}");
    for n in ["clk", "clk2", "clk50"] { assert!(names.contains(&n), "{names:?}"); }
    assert_eq!(names.len(), 3, "no duplicate under nextpnr's own name: {names:?}");
    let t = r.timing.as_ref().expect("timing info after an implementation");
    assert_eq!(t.derived.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(), vec!["clk50"], "{:?}", t.derived);
    assert!((t.derived[0].1 - 50.0).abs() < 1e-6);
    let x: Vec<(&str, &str)> = t.crossings.iter().map(|c| (c.0.as_str(), c.1.as_str())).collect();
    eprintln!("crossings {x:?}");
    assert!(x.contains(&("clk", "clk50")) && x.contains(&("clk", "clk2")), "{x:?}");
    assert!(t.default_clocks.is_empty() && t.not_applied.is_empty(), "{t:?}");
    let c50 = r.clocks.iter().find(|c| c.clock == "clk50").unwrap();
    assert!((c50.target_mhz - 50.0).abs() < 1e-6, "the derived clock is timed at 50 MHz");
    let md = report::to_markdown(&r);
    assert!(md.contains("Derived by an MMCM/PLL: clk50") && md.contains("| clk -> clk2 |"), "{md}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn systemverilog_top_with_a_verilog_clocking_wrapper_builds() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let base = std::env::temp_dir().join(format!("similera-timing-sv-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let proj = base.join("twoclk-sv");
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("twoclk-sv"), &proj);
    assert_eq!(cli::run(vec!["build".into(), proj.display().to_string(), "--to".into(), "impl".into(), "--bundle".into(), b.clone()]), 0, "Synthesis and Implementation");
    let ys = std::fs::read_to_string(proj.join("build").join("synth.ys")).unwrap();
    assert!(ys.starts_with("read_verilog ") && ys.lines().nth(1).map_or(false, |l| l.starts_with("read_slang ")), "{ys}");
    let stat = std::fs::read_to_string(proj.join("build").join("stat.txt")).unwrap();
    assert!(stat.contains("MMCME2_ADV"), "the MMCM survives synthesis: {stat}");
    let r = report::load(&proj);
    let t = r.timing.as_ref().expect("timing info");
    assert_eq!(t.derived.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(), vec!["clk50"], "{:?}", t.derived);
    assert!(r.clocks.iter().any(|c| c.clock == "clk"), "the input clock is named as its port, not u_cg.clk: {:?}", r.clocks);
    let _ = std::fs::remove_dir_all(&base);
}
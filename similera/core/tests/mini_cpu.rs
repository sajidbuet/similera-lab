// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance for the MINI-CPU fixture (tests/fixtures/mini-cpu): replaces the SAP-1 checks (OQ-8: SAP-1 is never committed).
//   mini_cpu_fixture_is_consistent    no tools: project file, sources, XDC pins (21 unique pins, every top port constrained)
//   mini_cpu_simulates_headless       needs SIMILERA_BUNDLE: `similera-cli simulate` prints TB RESULT: PASS
//   mini_cpu_builds_headless          needs SIMILERA_BUNDLE: `similera-cli build` exits 0, bitstream 3,825,892 bytes, Fmax >= 100 MHz
// The two tool tests print `skipped` and pass vacuously when SIMILERA_BUNDLE is unset: a report must say whether they ran.
use similera_core::cli;
use similera_core::project::{Kind, Project};
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu") }
fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }
}
fn work(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-mini-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    copy_dir(&fixture(), &d);
    d
}
fn newest_run(d: &Path) -> PathBuf {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d.join("runs")).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    v.pop().unwrap()
}

#[test]
fn mini_cpu_fixture_is_consistent() {
    let p = Project::load(&fixture()).unwrap();
    assert_eq!(p.top, "mini_board_top");
    assert_eq!(p.part, "xc7a100tcsg324-1");
    assert_eq!(p.get("sim_top"), Some("tb_mini_cpu"));
    let designs: Vec<&str> = p.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| d.name.as_str()).collect();
    for m in ["mini_alu.sv", "mini_board_top.sv", "mini_ce_gen.sv", "mini_cpu.sv", "mini_ctrl.sv", "mini_debounce.sv", "mini_ram.sv", "mini_rom.sv", "mini_sync.sv"] {
        assert!(designs.contains(&m), "missing design source {m}: {designs:?}");
    }
    let sims: Vec<&str> = p.docs.iter().filter(|d| d.kind == Kind::Sim).map(|d| d.name.as_str()).collect();
    assert!(sims.contains(&"tb_mini_cpu.sv") && sims.contains(&"tb_mini_board.sv"), "{sims:?}");
    // no book code: no file of the fixture mentions SAP-1 sources or the book folder
    for e in std::fs::read_dir(fixture()).unwrap() {
        let path = e.unwrap().path();
        if path.extension().map_or(false, |x| x == "sv" || x == "svh" || x == "xdc" || x == "proj") {
            let t = std::fs::read_to_string(&path).unwrap().to_lowercase();
            assert!(!t.contains("sap1") && !t.contains("sap-1") && !t.contains("book-fles"), "{} mentions the book code", path.display());
        }
    }
    // constraints: 21 distinct pins, one per top-level port bit
    let xdc = std::fs::read_to_string(fixture().join("mini_cpu.xdc")).unwrap();
    let mut pins = vec![]; let mut ports = vec![];
    for l in xdc.lines() {
        if let Some(rest) = l.strip_prefix("set_property PACKAGE_PIN ") {
            let mut it = rest.split_whitespace();
            let pin = it.next().unwrap().to_string();
            let joined = it.collect::<Vec<_>>().join(" "); let port = joined.trim_start_matches("[get_ports ").trim_end_matches(']').to_string();
            pins.push(pin); ports.push(port.trim().trim_matches(|c| c == '{' || c == '}').to_string());
        }
    }
    assert_eq!(pins.len(), 21, "{pins:?}");
    let mut u = pins.clone(); u.sort(); u.dedup();
    assert_eq!(u.len(), 21, "duplicate pin in {pins:?}");
    let mut want: Vec<String> = ["clk", "cpu_resetn", "sw[0]", "sw[1]", "btnc"].iter().map(|s| s.to_string()).collect();
    want.extend((0..16).map(|i| format!("led[{i}]")));
    for w in &want { assert!(ports.contains(w), "port {w} has no PACKAGE_PIN: {ports:?}"); }
    assert!(xdc.contains("Digilent") && xdc.contains("MIT"), "the Digilent MIT notice must stay in the XDC");
    assert!(xdc.contains("create_clock -period 10.000"));
}

#[test]
fn mini_cpu_simulates_headless() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = work("sim");
    let rc = cli::run(vec!["simulate".into(), d.display().to_string(), "--bundle".into(), b]);
    assert_eq!(rc, 0);
    let run = newest_run(&d);
    let vvp = std::fs::read_to_string(run.join("02-vvp.log")).unwrap();
    assert!(vvp.contains("TB RESULT: PASS (32 checks)"), "{vvp}");
    assert!(d.join("tb_mini_cpu.vcd").exists(), "the testbench writes its own VCD");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn mini_cpu_builds_headless() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = work("build");
    let rc = cli::run(vec!["build".into(), d.display().to_string(), "--bundle".into(), b]);
    assert_eq!(rc, 0);
    assert_eq!(std::fs::metadata(d.join("build").join("mini_board_top.bit")).unwrap().len(), 3_825_892);
    let cmds = std::fs::read_to_string(newest_run(&d).join("commands.jsonl")).unwrap();
    assert_eq!(cmds.lines().count(), 3, "{cmds}");
    for l in cmds.lines() { let v: serde_json::Value = serde_json::from_str(l).unwrap(); assert_eq!(v["rc"], 0); }
    let pnr = std::fs::read_to_string(d.join("build").join("pnr.log")).unwrap();
    let fmax: f64 = pnr.lines().filter(|l| l.contains("Max frequency for clock")).last().and_then(|l| l.split(": ").nth(2)).and_then(|s| s.split(' ').next().map(str::to_string)).unwrap().parse().unwrap();
    assert!(fmax >= 100.0, "Fmax {fmax} MHz is below the 100 MHz constraint");
    let _ = std::fs::remove_dir_all(d);
}

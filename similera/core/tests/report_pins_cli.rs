// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// `similera-cli report` and `similera-cli pins` on stored fixtures (no tool bundle needed). Spec 4.4 and 4.7 acceptance.
use similera_core::{board, cli, report};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }
fn args(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn pins_check_mini_cpu_fixture_is_clean() {
    let d = fixtures().join("mini-cpu");
    assert_eq!(cli::run(args(&["pins", "check", d.to_str().unwrap()])), 0);
    // --auto assigns by name and reaches the same table
    assert_eq!(cli::run(args(&["pins", "check", d.to_str().unwrap(), "--auto"])), 0);
}

#[test]
fn pins_write_auto_reproduces_the_committed_xdc_pin_set() {
    let out = temp("pins-write").join("out.xdc");
    let d = fixtures().join("mini-cpu");
    assert_eq!(cli::run(args(&["pins", "write", d.to_str().unwrap(), "--auto", "--out", out.to_str().unwrap()])), 0);
    let got = board::package_pins(&std::fs::read_to_string(&out).unwrap());
    let want = board::package_pins(&std::fs::read_to_string(d.join("mini_cpu.xdc")).unwrap());
    assert_eq!(got.len(), 21);
    assert_eq!(got, want);
    let _ = std::fs::remove_dir_all(out.parent().unwrap());
}

#[test]
fn pins_check_reports_a_duplicate_pin_with_exit_1() {
    let d = temp("pins-dup");
    for f in ["led4.v", "led4.xdc", "similera.proj"] { std::fs::copy(fixtures().join("led4").join(f), d.join(f)).unwrap(); }
    // two ports on one pin
    let x = std::fs::read_to_string(d.join("led4.xdc")).unwrap().replace("PACKAGE_PIN K15", "PACKAGE_PIN H17");
    std::fs::write(d.join("led4.xdc"), x).unwrap();
    assert_eq!(cli::run(args(&["pins", "check", d.to_str().unwrap()])), 1);
    // and a project without any pin: every bit is PIN-001
    std::fs::write(d.join("led4.xdc"), "").unwrap();
    assert_eq!(cli::run(args(&["pins", "check", d.to_str().unwrap()])), 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn report_of_a_project_with_stored_outputs() {
    let d = temp("report-proj");
    let b = d.join("build");
    std::fs::create_dir_all(&b).unwrap();
    std::fs::copy(fixtures().join("report").join("hazard3-stat.txt"), b.join("stat.txt")).unwrap();
    std::fs::copy(fixtures().join("logs").join("n_F_freq400.log"), b.join("pnr.log")).unwrap();
    std::fs::copy(fixtures().join("logs").join("n_F_report.json"), b.join("led4_report.json")).unwrap();
    let r = report::load(&d);
    assert_eq!(r.synth.as_ref().map(|s| s.total), Some(4115));
    assert_eq!(r.clocks.len(), 1);
    assert_eq!(r.paths.len(), 1);
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    let out = d.join("r.md");
    assert_eq!(cli::run(args(&["report", d.to_str().unwrap(), "--format", "md", "--out", out.to_str().unwrap()])), 0);
    let md = std::fs::read_to_string(&out).unwrap();
    assert_eq!(md.lines().last(), Some(report::STAMP));
    // without the JSON the paths are missing and the report says so
    std::fs::remove_file(b.join("led4_report.json")).unwrap();
    let r2 = report::load(&d);
    assert!(r2.paths.is_empty() && r2.notes.iter().any(|n| n.contains("--report")));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn report_of_an_empty_folder_exits_1_and_a_bad_format_exits_2() {
    let d = temp("report-empty");
    assert_eq!(cli::run(args(&["report", d.to_str().unwrap()])), 1);
    let b = d.join("build");
    std::fs::create_dir_all(&b).unwrap();
    std::fs::copy(fixtures().join("report").join("hazard3-stat.txt"), b.join("stat.txt")).unwrap();
    assert_eq!(cli::run(args(&["report", d.to_str().unwrap(), "--format", "pdf"])), 2);
    let _ = std::fs::remove_dir_all(&d);
}

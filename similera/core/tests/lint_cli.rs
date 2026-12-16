// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GS-4 (spec 43, section 5): one bad file per rule gives its finding with a location, clean files give none, the MINI-CPU design
// gives no finding of severity Error, and the exit codes of `similera-cli lint`. These tests run the real Yosys of the bundle
// (SIMILERA_BUNDLE, as in docs/research/measurements/bundle/README.md); without it they print `skipped` and pass vacuously, so a report must
// say whether they ran.
use similera_core::bundle::{self, Tools};
use similera_core::lint::{self, LintOpts, LintResult};
use similera_core::messages::Sev;
use similera_core::cli;
use std::path::{Path, PathBuf};

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("oss").join("bin").join("yosys.exe").exists()) }

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("lint") }

/// A project folder in the temp dir with the given files (copied from `tests/lint` or written) and `top`.
fn project(tag: &str, top: &str, files: &[(&str, Option<&str>)]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-lint-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (name, text) in files {
        match text { Some(t) => std::fs::write(d.join(name), t).unwrap(), None => { std::fs::copy(fixtures().join(name), d.join(name)).unwrap(); } }
    }
    std::fs::write(d.join("similera.proj"), format!("format=1\nname={tag}\ntop={top}\npart=xc7a100tcsg324-1\n")).unwrap();
    d
}

fn lint_of(dir: &Path, b: &str) -> LintResult {
    let t = Tools::from_bundle(Path::new(b));
    lint::run(dir, &t, &LintOpts { record: true }, None, &mut |_| {}).expect("lint ran")
}

fn ids(r: &LintResult) -> Vec<&str> { r.msgs.iter().map(|m| m.id.as_str()).collect() }
fn at(r: &LintResult, id: &str) -> Option<(String, usize)> { r.msgs.iter().find(|m| m.id == id).and_then(|m| m.loc.clone()) }

#[test]
fn each_bad_file_gives_its_finding_with_a_location() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    // (file, top, expected id, expected location)
    let cases = [
        ("lint_loop.sv", "lint_loop", "LNT-001", ("lint_loop.sv", 5)),
        ("lint_multi.sv", "lint_multi", "LNT-002", ("lint_multi.sv", 4)),
        ("lint_width.sv", "lint_width", "LNT-003", ("lint_width.sv", 4)),
        ("lint_case.sv", "lint_case", "LNT-004", ("lint_case.sv", 5)),
        ("lint_latch.v", "lint_latch", "LNT-005", ("lint_latch.v", 4)),
        ("lint_delay.v", "lint_delay", "LNT-006", ("lint_delay.v", 4)),
    ];
    for (file, top, id, loc) in cases {
        let d = project(top, top, &[(file, None)]);
        let r = lint_of(&d, &b);
        assert!(ids(&r).contains(&id), "{file}: no {id} in {:?}", r.msgs);
        assert_eq!(at(&r, id), Some((loc.0.to_string(), loc.1)), "{file}: location of {id}");
        // the last row is always the not-checked row, with both gaps named
        let last = r.msgs.last().unwrap();
        assert_eq!(last.id, "LNT-000");
        assert!(last.text.contains("always_ff") && last.text.contains("unused signals"));
        // warnings and Important findings alone do not fail the command
        assert_eq!(r.exit, 0, "{file}: {:?}", r.msgs);
        assert_eq!(cli::run(vec!["lint".into(), d.display().to_string(), "--bundle".into(), b.clone()]), 0, "{file}");
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn the_delay_rule_flags_both_forms_and_the_case_gives_two_findings() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = project("delay2", "lint_delay", &[("lint_delay.v", None)]);
    let r = lint_of(&d, &b);
    let lines: Vec<usize> = r.msgs.iter().filter(|m| m.id == "LNT-006").filter_map(|m| m.loc.as_ref().map(|l| l.1)).collect();
    assert_eq!(lines, vec![4, 5], "assign #5 and <= #1: {:?}", r.msgs);
    assert_eq!(r.reader, "read_verilog");
    let _ = std::fs::remove_dir_all(d);
    let d = project("case2", "lint_case", &[("lint_case.sv", None)]);
    let r = lint_of(&d, &b);
    let v: Vec<&str> = ids(&r).into_iter().filter(|i| *i != "LNT-000").collect();
    assert_eq!(v, vec!["LNT-004", "LNT-001"], "{:?}", r.msgs);
    assert_eq!(r.reader, "read_slang");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_clean_design_has_only_the_not_checked_row() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = project("clean", "lint_clean", &[("lint_clean.sv", None)]);
    let r = lint_of(&d, &b);
    assert_eq!(ids(&r), vec!["LNT-000"], "{:?}", r.msgs);
    assert_eq!(r.exit, 0);
    // the lint step is a normal step of a run folder: raw log, step script, input and a command record
    let run = r.run_dir.clone().expect("run folder");
    let cmds = std::fs::read_to_string(run.join("commands.jsonl")).unwrap();
    assert!(cmds.contains("lint.ys") && cmds.contains("yosys"), "{cmds}");
    assert!(run.join("inputs").join("lint.ys").is_file(), "script saved as an input");
    let logs: Vec<_> = std::fs::read_dir(&run).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().extension().map_or(false, |x| x == "log")).collect();
    assert!(!logs.is_empty(), "no raw step log in {}", run.display());
    let _ = std::fs::remove_dir_all(d);
}

/// DEC-32 and the `.sv` path: with a SystemVerilog file in the project the slang reader reads the `.v` files too and rejects a `#` delay itself
/// (YOS-007, an Error, exit 1); the lint rule LNT-006 is then not applied (it would say the same thing twice).
#[test]
fn a_delay_next_to_a_sv_file_is_the_reader_error_not_the_lint_rule() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let top = "mix";
    let d = project("mix", top, &[
        ("mix.sv", Some("module mix (input logic a, output logic y);\n  helper h (.a(a), .y(y));\nendmodule\n")),
        ("helper.v", Some("module helper (input a, output y);\n  assign #5 y = a;\nendmodule\n")),
    ]);
    let r = lint_of(&d, &b);
    assert!(ids(&r).contains(&"YOS-007"), "{:?}", r.msgs);
    assert!(!ids(&r).contains(&"LNT-006"));
    assert_eq!(r.exit, 1);
    assert_eq!(cli::run(vec!["lint".into(), d.display().to_string(), "--bundle".into(), b.clone()]), 1);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_syntax_error_is_an_error_finding_and_exit_1() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = project("syntax", "bad", &[("bad.sv", Some("module bad (input logic a, output logic y);\n  assign y = a\nendmodule\n"))]);
    let r = lint_of(&d, &b);
    assert!(r.msgs.iter().any(|m| m.sev == Sev::Error && m.id.starts_with("YOS-")), "{:?}", r.msgs);
    assert_eq!(r.exit, 1);
    assert_eq!(r.msgs.last().unwrap().id, "LNT-000");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn mini_cpu_has_no_error_finding() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu");
    let d = std::env::temp_dir().join(format!("similera-lint-minicpu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(&src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), d.join(e.file_name())).unwrap(); } }
    let t0 = std::time::Instant::now();
    let r = lint_of(&d, &b);
    let secs = t0.elapsed().as_secs_f32();
    assert_eq!(r.exit, 0, "{:?}", r.msgs);
    assert!(r.msgs.iter().all(|m| m.sev != Sev::Error), "{:?}", r.msgs);
    // recorded 2026-12-03: one slang warning (comparison of differently signed types in mini_debounce.sv), nothing else
    let f: Vec<(&str, Option<(String, usize)>)> = r.msgs.iter().filter(|m| m.id != "LNT-000").map(|m| (m.id.as_str(), m.loc.clone())).collect();
    assert_eq!(f, vec![("LNT-007", Some(("mini_debounce.sv".to_string(), 18)))], "{:?}", r.msgs);
    eprintln!("MINI-CPU lint: {:?} in {secs:.1} s wall (yosys step {:.1} s)", f, r.secs);
    let _ = std::fs::remove_dir_all(d);
}

/// What the GUI action does: the job runs on its own thread and delivers the result once.
#[test]
fn the_gui_job_delivers_the_result_from_its_thread() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = project("job", "lint_multi", &[("lint_multi.sv", None)]);
    let job = lint::start(d.clone(), Tools::from_bundle(Path::new(&b)));
    let r = job.rx.recv_timeout(std::time::Duration::from_secs(60)).expect("no result in 60 s").expect("lint ran");
    assert!(ids(&r).contains(&"LNT-002"), "{:?}", r.msgs);
    let mut shown = vec![similera_core::messages::Msg::status(Sev::Info, "flow", "x".into(), "t")];
    assert_eq!(lint::replace_in(&mut shown, &r), 1);
    assert_eq!(shown.len(), 3, "flow row + finding + not-checked row");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn usage_and_missing_bundle_exit_codes() {
    assert_eq!(cli::run(vec!["lint".into()]), 2);
    assert_eq!(cli::run(vec!["lint".into(), "--json".into()]), 2);
    let nowhere = std::env::temp_dir().join("similera-no-such-bundle-lint");
    let d = project("nob", "lint_clean", &[("lint_clean.sv", None)]);
    // a folder that is not a bundle: the program is "not found" (FLW-001 text) and the command fails with exit 1, never a panic
    // (exit 3 is for "no bundle could be located at all": `bundle::find` returns the explicit path whatever it holds)
    assert_eq!(cli::run(vec!["lint".into(), d.display().to_string(), "--bundle".into(), nowhere.display().to_string()]), 1);
    let _ = std::fs::remove_dir_all(d);
    let _ = bundle::find(None); // the lookup itself must not panic
}

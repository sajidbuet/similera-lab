// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance of GS-1 (spec 43): the environment check.
//   doctor_is_ok_with_the_bundle              needs SIMILERA_BUNDLE: every required check passes, the chip databases verify against the recorded hashes
//   a_removed_tool_gives_the_fix_text         temp bundle made of hard links (no copy of the 570 MB), without yosys.exe: DOC-001, the fix text, exit 1
//   a_removed_chipdb_is_required_for_its_part the 100T database removed: DOC-004 and exit 1; the 50T removed only: information and exit 0
//   no_board_is_advice_not_a_failure          the board states never make the exit code 1
// The tool tests print `skipped` and pass vacuously when SIMILERA_BUNDLE is unset: a report must say whether they ran.
use similera_core::cli;
use similera_core::doctor::{self, Opts, Status};
use std::path::{Path, PathBuf};

fn bundle() -> Option<PathBuf> {
    std::env::var("SIMILERA_BUNDLE").ok().map(PathBuf::from).filter(|b| b.join("xilinx").join("nextpnr-himbaechel.exe").exists())
}

/// Hard-links every file of `src` into `dst` (same volume, no admin rights), except the files named in `skip` (file names, any folder).
fn link_tree(src: &Path, dst: &Path, skip: &[&str]) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().to_string_lossy().to_string();
        if e.path().is_dir() { link_tree(&e.path(), &dst.join(&name), skip); }
        else if !skip.iter().any(|s| s.eq_ignore_ascii_case(&name)) { std::fs::hard_link(e.path(), dst.join(&name)).expect("hard link (the bundle and the temp folder must be on one volume)"); }
    }
}

fn temp_bundle(b: &Path, tag: &str, skip: &[&str]) -> Option<PathBuf> {
    let d = std::env::temp_dir().join(format!("similera-doctor-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    // hard links need one volume: when the temp folder is elsewhere, the test is skipped and says so
    let probe = d.with_extension("probe");
    std::fs::create_dir_all(&d).ok()?;
    let any = std::fs::read_dir(b.join("xilinx")).ok()?.filter_map(|e| e.ok()).find(|e| e.path().is_file())?;
    let ok = std::fs::hard_link(any.path(), &probe).is_ok();
    let _ = std::fs::remove_file(&probe);
    if !ok { let _ = std::fs::remove_dir_all(&d); return None; }
    link_tree(b, &d, skip);
    Some(d)
}

fn by_key<'a>(r: &'a doctor::Report, key: &str) -> &'a doctor::Check { r.checks.iter().find(|c| c.key == key).unwrap_or_else(|| panic!("no row {key}: {:?}", r.checks.iter().map(|c| &c.key).collect::<Vec<_>>())) }

#[test]
fn doctor_is_ok_with_the_bundle() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let r = doctor::run(&Opts { bundle: Some(b.clone()), probe_board: false, ..Default::default() });
    for c in r.checks.iter().filter(|c| c.required) { assert_eq!(c.status, Status::Ok, "{}: {} {}", c.key, c.detail, c.fix); }
    assert_eq!(r.exit_code(), 0, "{}", r.to_text());
    assert_eq!(by_key(&r, "chipdb.chipdb-xc7a100t").status, Status::Ok);
    assert!(by_key(&r, "chipdb.chipdb-xc7a100t").detail.contains("SHA-256 equals"));
    assert!(by_key(&r, "tool.yosys").detail.to_ascii_lowercase().contains("yosys"), "{}", by_key(&r, "tool.yosys").detail);
    assert_eq!(by_key(&r, "tool.fpga-as").status, Status::Ok);
    assert!(r.to_text().contains("environment check"));
    // the command line gives the same answer
    assert_eq!(cli::run(vec!["doctor".into(), "--bundle".into(), b.display().to_string(), "--no-board".into()]), 0);
    assert_eq!(cli::run(vec!["doctor".into(), "--bundle".into()]), 2, "a flag without a value is a usage error");
    assert_eq!(cli::run(vec!["doctor".into(), "--nonsense".into()]), 2);
}

#[test]
fn a_removed_tool_gives_the_fix_text() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let Some(t) = temp_bundle(&b, "noyosys", &["yosys.exe"]) else { eprintln!("skipped: temp folder and bundle are on different volumes"); return };
    let r = doctor::run(&Opts { bundle: Some(t.clone()), probe_board: false, ..Default::default() });
    let y = by_key(&r, "tool.yosys");
    assert_eq!((y.id, y.status, y.required), ("DOC-001", Status::Fail, true));
    assert!(y.fix.contains("yosys.exe") && y.fix.contains("Settings"), "{}", y.fix);
    assert_eq!(r.exit_code(), 1);
    assert_eq!(cli::run(vec!["doctor".into(), "--bundle".into(), t.display().to_string(), "--no-board".into()]), 1);
    // the other tools are still reported as fine, so the page shows one problem, not a pile
    assert_eq!(by_key(&r, "tool.nextpnr-himbaechel").status, Status::Ok);
    let _ = std::fs::remove_dir_all(t);
}

#[test]
fn a_removed_chipdb_is_required_for_its_part() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let Some(t) = temp_bundle(&b, "nochipdb", &["chipdb-xc7a100t.bin"]) else { eprintln!("skipped: temp folder and bundle are on different volumes"); return };
    let r = doctor::run(&Opts { bundle: Some(t.clone()), probe_board: false, ..Default::default() });
    let c = by_key(&r, "chipdb.chipdb-xc7a100t");
    assert_eq!((c.id, c.status), ("DOC-004", Status::Fail));
    assert_eq!(r.exit_code(), 1);
    let _ = std::fs::remove_dir_all(&t);
    // only the optional 50T database missing: advice, exit 0
    let Some(t2) = temp_bundle(&b, "no50t", &["chipdb-xc7a50t.bin"]) else { return };
    let r2 = doctor::run(&Opts { bundle: Some(t2.clone()), probe_board: false, ..Default::default() });
    assert_eq!(by_key(&r2, "chipdb.chipdb-xc7a50t").status, Status::Info);
    assert_eq!(r2.exit_code(), 0, "{}", r2.to_text());
    let _ = std::fs::remove_dir_all(t2);
}

#[test]
fn no_board_is_advice_not_a_failure() {
    use similera_core::hw::BoardState;
    for st in [BoardState::NoBoard, BoardState::WrongDriver, BoardState::CannotOpen, BoardState::NoFpgaOnChain, BoardState::Unknown("x".into())] {
        let c = doctor::board_check(&st, None);
        assert!(!c.required && c.status != Status::Fail, "{:?}", st);
        assert!(!c.fix.is_empty(), "{:?} has no fix text", st);
    }
}

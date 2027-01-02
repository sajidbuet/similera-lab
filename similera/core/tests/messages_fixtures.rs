// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GB-M1 (1): stored tool logs through the pattern table (spec 4.2). Fixtures under tests/fixtures/logs come from measurements/gui-specs/probes.
use similera_core::messages::{parse_log, Sev};

fn fx(name: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("logs").join(name);
    String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).to_string()
}
fn ids(m: &[similera_core::messages::Msg]) -> Vec<String> { m.iter().map(|x| format!("{} {}", x.id, x.key)).collect() }

#[test]
fn p1_latch_loop_and_driver() {
    let m = parse_log("yosys", &fx("p1.log"));
    assert_eq!(m.iter().filter(|x| x.id == "YOS-003").count(), 3, "{:?}", ids(&m));
    assert_eq!(m.iter().filter(|x| x.id == "YOS-004").count(), 1);
    // two summary lines: `Build succeeded: 0 errors, 0 warnings` (read_slang) and `Found and reported 4 problems.` (check)
    let s: Vec<_> = m.iter().filter(|x| x.id == "YOS-000").collect();
    assert_eq!(s.len(), 2, "{:?}", ids(&m));
    assert!(s.iter().all(|x| x.sev == Sev::Info));
    assert!(s.iter().any(|x| x.text == "Build succeeded: 0 errors, 0 warnings"));
    // no other message of severity Important or Error
    assert_eq!(m.iter().filter(|x| x.sev >= Sev::Important).count(), 4, "{:?}", ids(&m));
    assert!(m.iter().filter(|x| x.id == "YOS-003" || x.id == "YOS-004").all(|x| x.sev == Sev::Important));
}

#[test]
fn p4_timing_control_precedes_generic_error() {
    let m = parse_log("yosys", &fx("p4_delay.txt"));
    let t: Vec<_> = m.iter().filter(|x| x.id == "YOS-007").collect();
    assert_eq!(t.len(), 2, "{:?}", ids(&m));
    assert_eq!(t[0].loc, Some(("delay.sv".into(), 5)));
    assert_eq!(t[1].loc, Some(("delay.sv".into(), 6)));
    assert!(t.iter().all(|x| x.sev == Sev::Error));
    // the generic follow-up line `ERROR: Design elaboration failed` is the only YOS-001, the summary is YOS-000
    assert_eq!(m.iter().filter(|x| x.id == "YOS-001").count(), 1, "{:?}", ids(&m));
    assert_eq!(m.iter().filter(|x| x.id == "YOS-000").count(), 1);
}

#[test]
fn nextpnr_clock_conflict() {
    let m = parse_log("nextpnr", &fx("n_E_sdc5.log"));
    assert_eq!(m.iter().filter(|x| x.id == "NPR-002").count(), 1, "{:?}", ids(&m));
    assert!(m.iter().all(|x| x.id != "NPR-001"));
}

#[test]
fn nextpnr_fmax_once_per_clock() {
    let m = parse_log("nextpnr", &fx("n_F_freq400.log"));
    let f: Vec<_> = m.iter().filter(|x| x.id == "NPR-001").collect();
    assert_eq!(f.len(), 1, "{:?}", ids(&m));
    assert_eq!(f[0].key, "fmax-pass");
}

#[test]
fn log_ref_points_at_the_line() {
    let m = parse_log("yosys", &fx("p4_delay.txt"));
    // line 0 is `Build failed: 2 errors...`, lines 1 and 2 are the two timing-control errors
    let t: Vec<_> = m.iter().filter(|x| x.id == "YOS-007").collect();
    assert_eq!(t[0].log_ref, Some((0, 1)));
    assert_eq!(t[1].log_ref, Some((0, 2)));
}

/// 2.0.0: a design too big for the Tang Nano 9K, in flip-flops (9,000 of 6,480) and in carry cells: both real logs give one message with the reason.
#[test]
fn a_design_that_does_not_fit_is_named() {
    for (log, word) in [("gowin_full_dff.log", "'DFF'"), ("gowin_full_alu.log", "ALUs")] {
        let m = parse_log("nextpnr", &fx(log));
        let e: Vec<_> = m.iter().filter(|x| x.sev == Sev::Error).collect();
        assert_eq!(e.len(), 1, "{log}: {:?}", ids(&m));
        assert!(e[0].id == "NPR-003" && e[0].text.contains(word), "{log}: {}", e[0].text);
    }
}

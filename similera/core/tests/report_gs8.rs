// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-8 acceptance (spec 5, row 12, with MINI-CPU in place of SAP-1): the exported report agrees with the tool outputs it was made from.
//   report_exports_of_stored_outputs   no tools: stored outputs of a real MINI-CPU build (tests/fixtures/report/mini-cpu-*), the stored
//                                      xc7a100tcsg324-1 package file as a fake X-Ray folder: Markdown LUT count = stat.txt, Fmax = the last
//                                      `Max frequency` line of the log, bank table = the 21 pads nextpnr placed, stamp last in every export
//   report_exports_of_a_real_build     needs SIMILERA_BUNDLE: the same checks on the outputs of `similera-cli build`, with the package file of
//                                      the bundle's own X-Ray data
// The tool test prints `skipped` and passes vacuously when SIMILERA_BUNDLE is unset: a report must say whether it ran.
use similera_core::{cli, report};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }
fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }
}
fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-gs8-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// LUT cells of `stat.txt`, read by a separate line scan (not by `report::parse_stat`): the `LUT1` to `LUT6` rows.
fn lut_cells(stat: &str) -> u32 {
    stat.lines().filter_map(|l| {
        let mut w = l.split_whitespace();
        let n = w.next()?.parse::<u32>().ok()?;
        let name = w.next()?;
        (name.len() == 4 && name.starts_with("LUT") && name.as_bytes()[3].is_ascii_digit()).then_some(n)
    }).sum()
}

/// Final `Max frequency` of a nextpnr log (it prints one after placement and one or two after routing; the last counts).
fn final_fmax(log: &str) -> f64 {
    log.lines().filter(|l| l.contains("Max frequency for clock")).last().and_then(|l| l.split(": ").nth(2)).and_then(|s| s.split(' ').next().map(str::to_string)).unwrap().parse().unwrap()
}

/// The sum of the `LUTn` rows of a Markdown report table.
fn md_luts(md: &str) -> u32 {
    md.lines().filter_map(|l| {
        let c: Vec<&str> = l.split('|').map(|x| x.trim()).collect();
        (c.len() >= 3 && c[1].len() == 4 && c[1].starts_with("LUT") && c[1].as_bytes()[3].is_ascii_digit()).then(|| c[2].parse::<u32>().unwrap())
    }).sum()
}

fn check_exports(r: &report::RunReport, stat: &str, log: &str) {
    let (text, md, csv) = (report::to_text(r), report::to_markdown(r), report::to_csv(r));
    assert_eq!(md_luts(&md), lut_cells(stat), "Markdown LUT cells against stat.txt");
    let mhz = final_fmax(log);
    assert!(md.contains(&format!("| {:.2} | ", mhz)), "Markdown carries the final Fmax {mhz:.2} of the log:\n{md}");
    assert!((r.clocks[0].achieved_mhz - mhz).abs() < 0.01);
    // the bank table covers every pad nextpnr placed
    let io = r.io.as_ref().expect("a bank table");
    let (pads, _) = r.pads().expect("a PAD row");
    assert_eq!(io.banks.iter().map(|b| b.used).sum::<u32>(), pads);
    assert_eq!(io.constrained, pads);
    assert!(md.contains("### I/O banks") && text.contains("I/O banks") && csv.contains("io_bank,"));
    // the stamp is the last line of every text export
    assert_eq!(text.lines().last(), Some(report::STAMP));
    assert_eq!(md.lines().last(), Some(report::STAMP));
    assert_eq!(csv.lines().last(), Some("# Estimates, not vendor timing."));
}

#[test]
fn report_exports_of_stored_outputs() {
    let d = temp("stored");
    copy_dir(&fixtures().join("mini-cpu"), &d);
    let b = d.join("build");
    std::fs::create_dir_all(&b).unwrap();
    let f = fixtures().join("report");
    let stat = std::fs::read_to_string(f.join("mini-cpu-stat.txt")).unwrap();
    let log = std::fs::read_to_string(f.join("mini-cpu-pnr.log")).unwrap();
    std::fs::write(b.join("stat.txt"), &stat).unwrap();
    std::fs::write(b.join("pnr.log"), &log).unwrap();
    std::fs::copy(f.join("mini-cpu_report.json"), b.join("mini_board_top_report.json")).unwrap();
    // a fake X-Ray folder holding the stored package file of the project's part
    let xr = d.join("xray");
    std::fs::create_dir_all(xr.join("xc7a100tcsg324-1")).unwrap();
    std::fs::copy(f.join("xc7a100tcsg324-1_package_pins.csv"), xr.join("xc7a100tcsg324-1").join("package_pins.csv")).unwrap();

    let r = report::load_with(&d, Some(&xr));
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    check_exports(&r, &stat, &log);
    let io = r.io.as_ref().unwrap();
    assert_eq!(io.part, "xc7a100tcsg324-1");
    assert_eq!(io.banks.iter().map(|b| (b.bank.as_str(), b.used)).collect::<Vec<_>>(), vec![("14", 15), ("15", 5), ("35", 1)]);

    // without the X-Ray folder (or with a part that has no package file) there is no table and the reason is a note
    let none = report::load_with(&d, None);
    assert!(none.io.is_none() && none.notes.iter().any(|n| n.contains("no tool bundle")), "{:?}", none.notes);
    let empty = d.join("xray-empty");
    std::fs::create_dir_all(&empty).unwrap();
    let missing = report::load_with(&d, Some(&empty));
    assert!(missing.io.is_none() && missing.notes.iter().any(|n| n.contains("package_pins.csv") && n.contains("not found")), "{:?}", missing.notes);
    // a table never changes the rest of the report
    assert_eq!(none.clocks, r.clocks);
    assert_eq!(none.util, r.util);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn report_exports_of_a_real_build() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = temp("real");
    copy_dir(&fixtures().join("mini-cpu"), &d);
    assert_eq!(cli::run(vec!["build".into(), d.display().to_string(), "--bundle".into(), b.clone()]), 0);
    let xr = Path::new(&b).join("data").join("prjxray-db").join("artix7");
    let r = report::load_with(&d, Some(&xr));
    let stat = std::fs::read_to_string(d.join("build").join("stat.txt")).unwrap();
    let log = std::fs::read_to_string(d.join("build").join("pnr.log")).unwrap();
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    check_exports(&r, &stat, &log);
    // the same through the command line (it finds the X-Ray data in the bundle by `--bundle`-less lookup only with SIMILERA_BUNDLE: use the file route)
    let out = d.join("r.md");
    assert_eq!(cli::run(vec!["report".into(), d.display().to_string(), "--format".into(), "md".into(), "--out".into(), out.display().to_string()]), 0);
    assert_eq!(std::fs::read_to_string(&out).unwrap().lines().last(), Some(report::STAMP));
    let _ = std::fs::remove_dir_all(&d);
}

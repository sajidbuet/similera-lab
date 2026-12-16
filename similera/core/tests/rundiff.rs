// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-11 acceptance (spec 43, section 5, row 13): run history, log diff, Keep and the retention cap. No tools are needed: the runs are written
// with the real run-folder writer (`runlog::Run`) from made-up logs, and read back with the real reader.
//   rundiff_injected_warning_shows_exactly_that_line_added   two runs that differ in time stamps, run ids, durations and a temporary path (all
//                                                            masked) and in ONE warning line: exactly that line is reported as added
//   rundiff_identical_runs_show_no_differences               the same runs without the warning: no differences, exit code 0
//   rundiff_cap_deletes_only_beyond_the_limit_and_never_keep 25 runs, Keep by marker file and by run.json: only runs beyond 20 are deleted
//   rundiff_keep_and_delete_rules, rundiff_step_pairing, rundiff_cli_exit_codes, rundiff_keep_setting
use similera_core::cli;
use similera_core::project::Project;
use similera_core::rundiff::{self, Kind, RunError};
use similera_core::runlog::{self, Run};
use std::path::{Path, PathBuf};

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-rundiff-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A finished run with the given steps `(tool, lines)`; returns its id.
fn make_run(proj: &Path, steps: &[(&str, Vec<String>)]) -> String {
    let mut r = Run::create(proj, "Generate Bitstream", "top").unwrap();
    for (tool, lines) in steps {
        let l = r.begin_step(tool).unwrap();
        for x in lines { l.push_raw(format!("{x}\n").as_bytes(), false); }
        r.end_step(&l, Some(0), 1.0);
    }
    r.finish("ok", None);
    r.id.clone()
}

/// The log lines of one run: the clock, the id, a duration and a temporary path differ between runs (`n` makes the difference), the rest is the same.
fn yosys_lines(n: u32, extra_warning: bool) -> Vec<String> {
    let mut v: Vec<String> = vec![
        format!("Yosys 0.69 started at 10:0{n}:1{n}"),
        format!("run folder runs/2026120{n}-10151{n}/01-yosys.log"),
        format!("writing C:\\Users\\sajid\\AppData\\Local\\Temp\\similera-{n}\\synth.ys"),
        "1. Executing READ_SLANG pass.".into(),
        "2. Executing SYNTH_XILINX pass.".into(),
        format!("Info: Router1 time 0.3{n}s"),
        "3. Printing statistics.".into(),
        "   91 FDRE".into(),
        "   80 LUT".into(),
        format!("End of script. Logfile hash: ab12cd34e{n}, CPU: user 0.1{n}s system 0.0{n}s, MEM: 2{n}.61 MB peak"),
    ];
    if extra_warning { v.insert(5, "Warning: Wire top.x has no driver.".into()); }
    v
}

fn nextpnr_lines(n: u32) -> Vec<String> {
    vec!["Info: Packing...".into(), format!("Info: Max frequency for clock 'clk': 155.28 MHz (PASS at 100.00 MHz) after {n}.5 seconds"), "Info: Program finished normally.".into()]
}

#[test]
fn rundiff_injected_warning_shows_exactly_that_line_added() {
    let d = temp("warn");
    let a = make_run(&d, &[("yosys", yosys_lines(1, false)), ("nextpnr", nextpnr_lines(1))]);
    let b = make_run(&d, &[("yosys", yosys_lines(2, true)), ("nextpnr", nextpnr_lines(2))]);
    let diff = rundiff::diff_runs(&d, &a, &b).unwrap();
    assert_eq!(diff.steps.len(), 2);
    assert!(!diff.identical());
    assert_eq!((diff.added(), diff.removed()), (1, 0), "{diff:#?}");
    let y = &diff.steps[0];
    assert_eq!(y.tool, "yosys");
    let changes: Vec<_> = y.lines.iter().filter(|l| l.kind != Kind::Same).collect();
    assert_eq!(changes.len(), 1);
    assert_eq!((changes[0].kind, changes[0].text.as_str(), changes[0].a, changes[0].b), (Kind::Add, "Warning: Wire top.x has no driver.", None, Some(5)));
    // the context around it comes from run B and is the lines that really precede and follow the warning
    let ctx: Vec<&str> = y.lines.iter().map(|l| l.text.as_str()).collect();
    assert!(ctx.contains(&"Warning: Wire top.x has no driver.") && ctx.contains(&"2. Executing SYNTH_XILINX pass.") && ctx.contains(&"3. Printing statistics."));
    // the other step is identical after masking (the clock, the duration and the "seconds" differ)
    assert!(!diff.steps[1].changed());
    // the command line says the same and exits 1
    assert_eq!(cli::run(vec!["runs".into(), "diff".into(), a, b, "--project".into(), d.to_string_lossy().into_owned()]), 1);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn rundiff_identical_runs_show_no_differences() {
    let d = temp("same");
    let a = make_run(&d, &[("yosys", yosys_lines(1, false)), ("nextpnr", nextpnr_lines(1))]);
    let b = make_run(&d, &[("yosys", yosys_lines(2, false)), ("nextpnr", nextpnr_lines(2))]);
    let diff = rundiff::diff_runs(&d, &a, &b).unwrap();
    assert!(diff.identical(), "{diff:#?}");
    assert_eq!((diff.added(), diff.removed()), (0, 0));
    assert!(diff.steps.iter().all(|s| s.lines.is_empty()));
    assert_eq!(cli::run(vec!["runs".into(), "diff".into(), a.clone(), b, "--project".into(), d.to_string_lossy().into_owned()]), 0);
    // a run against itself
    assert!(rundiff::diff_runs(&d, &a, &a).unwrap().identical());
    // masking does not hide a real change in a number that is content
    let c = make_run(&d, &[("yosys", { let mut y = yosys_lines(1, false); y[8] = "   81 LUT".into(); y }), ("nextpnr", nextpnr_lines(1))]);
    let diff2 = rundiff::diff_runs(&d, &a, &c).unwrap();
    assert_eq!((diff2.added(), diff2.removed()), (1, 1));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn rundiff_cap_deletes_only_beyond_the_limit_and_never_keep() {
    let d = temp("cap");
    let id = |i: usize| format!("20261201-{:06}", i + 1);
    for i in 0..25 {
        let p = d.join("runs").join(id(i));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("run.json"), "{\"keep\":false,\"status\":\"ok\",\"steps\":[]}").unwrap();
    }
    runlog::set_keep(&d.join("runs").join(id(1)), true).unwrap();                                    // marker file + run.json
    std::fs::write(d.join("runs").join(id(3)).join("run.json"), "{\"keep\":true,\"status\":\"ok\",\"steps\":[]}").unwrap(); // run.json only (older runs)
    std::fs::write(d.join("runs").join(id(2)).join(".keep"), b"").unwrap();                           // marker only
    assert_eq!(runlog::prune(&d, 20), 2, "5 beyond the limit, 3 of them marked Keep");
    let left: Vec<usize> = (0..25).filter(|i| d.join("runs").join(id(*i)).exists()).collect();
    assert_eq!(left, [1, 2, 3].iter().copied().chain(5..25).collect::<Vec<_>>(), "runs 0 and 4 were beyond the limit and not marked; 1, 2, 3 are Keep");
    // no run among the newest 20 is touched, and a second pass finds nothing more to delete
    assert_eq!(runlog::prune(&d, 20), 0);
    // a limit above the number of runs deletes nothing
    assert_eq!(runlog::prune(&d, 100), 0);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn rundiff_keep_and_delete_rules() {
    let d = temp("keep");
    let a = make_run(&d, &[("yosys", vec!["x".into()])]);
    let b = make_run(&d, &[("yosys", vec!["y".into()])]);
    assert!(!rundiff::run_infos(&d).iter().any(|r| r.keep));
    rundiff::set_keep(&d, &a, true).unwrap();
    let infos = rundiff::run_infos(&d);
    let ia = infos.iter().find(|r| r.id == a).unwrap();
    assert!(ia.keep && ia.dir.join(".keep").exists() && ia.status == "ok" && ia.steps == 1 && ia.rc == Some(0));
    // run.json says keep as well, and nothing else in it was lost
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(ia.dir.join("run.json")).unwrap()).unwrap();
    assert_eq!((j["keep"].as_bool(), j["id"].as_str(), j["steps"].as_array().map(|s| s.len())), (Some(true), Some(a.as_str()), Some(1)));
    // a Keep run is not deleted (RUN-003); the other one is
    assert_eq!(rundiff::delete_run(&d, &a), Err(RunError::Keep(a.clone())));
    assert_eq!(RunError::Keep(a.clone()).id_text().0, "RUN-003");
    assert!(d.join("runs").join(&a).exists());
    rundiff::delete_run(&d, &b).unwrap();
    assert!(!d.join("runs").join(&b).exists());
    // after switching Keep off the first one can go
    rundiff::set_keep(&d, &a, false).unwrap();
    assert!(!d.join("runs").join(&a).join(".keep").exists());
    rundiff::delete_run(&d, &a).unwrap();
    assert!(rundiff::run_infos(&d).is_empty());
    // an id that is not a run, or tries to leave the runs folder, is refused and deletes nothing
    std::fs::write(d.join("precious.txt"), "x").unwrap();
    for bad in ["..", "../..", "", "nope", "a/b"] { assert!(matches!(rundiff::delete_run(&d, bad), Err(RunError::NotFound(_))), "{bad}"); }
    assert!(d.join("precious.txt").exists());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn rundiff_step_pairing() {
    let d = temp("pair");
    let a = make_run(&d, &[("yosys", vec!["one".into()]), ("nextpnr", vec!["n".into()]), ("yosys", vec!["second".into()])]);
    let b = make_run(&d, &[("yosys", vec!["one".into()]), ("yosys", vec!["second changed".into()]), ("fpga-as", vec!["bits".into(), "more".into()])]);
    let diff = rundiff::diff_runs(&d, &a, &b).unwrap();
    // pairs by tool and order of the tool: A's 1st yosys with B's 1st, A's 2nd yosys with B's 2nd; nextpnr only in A, fpga-as only in B
    let find = |tool: &str, na: Option<u32>| diff.steps.iter().find(|s| s.tool == tool && s.n_a == na).unwrap();
    assert!(!find("yosys", Some(1)).changed());
    let second = find("yosys", Some(3));
    assert_eq!((second.n_b, second.added, second.removed), (Some(2), 1, 1));
    let only_a = diff.steps.iter().find(|s| s.tool == "nextpnr-himbaechel" || s.tool == "nextpnr").unwrap();
    assert!(only_a.n_a.is_some() && only_a.n_b.is_none() && only_a.changed());
    let only_b = diff.steps.iter().find(|s| s.tool == "fpga-as").unwrap();
    assert!(only_b.n_a.is_none() && only_b.n_b == Some(3) && only_b.lines_b == 2 && only_b.changed());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn rundiff_cli_exit_codes() {
    let d = temp("cli");
    let a = make_run(&d, &[("yosys", vec!["x".into()])]);
    let p = d.to_string_lossy().into_owned();
    let run = |v: &[&str]| cli::run(v.iter().map(|s| s.to_string()).collect());
    assert_eq!(run(&["runs"]), 2);
    assert_eq!(run(&["runs", "list", "--project", &p]), 0);
    assert_eq!(run(&["runs", "list", "--project", &p, "--json"]), 0);
    assert_eq!(run(&["runs", "diff", &a, "--project", &p]), 2, "needs two ids");
    assert_eq!(run(&["runs", "diff", &a, "20990101-000000", "--project", &p]), 2, "no such run");
    assert_eq!(run(&["runs", "keep", &a, "--project", &p]), 0);
    assert_eq!(run(&["runs", "rm", &a, "--project", &p]), 3, "Keep");
    assert_eq!(run(&["runs", "keep", &a, "--off", "--project", &p]), 0);
    assert_eq!(run(&["runs", "rm", &a, "--project", &p]), 0);
    assert_eq!(run(&["runs", "rm", &a, "--project", &p]), 2);
    assert_eq!(run(&["runs", "list", "--project", &p]), 0, "an empty list is not an error");
    assert_eq!(run(&["runs", "frobnicate"]), 2);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn rundiff_keep_setting() {
    let mk = |v: Option<&str>| Project { name: "p".into(), dir: PathBuf::new(), part: String::new(), top: String::new(), docs: vec![], format: 1, extra: v.map(|x| vec![("runs_keep".to_string(), x.to_string())]).unwrap_or_default() };
    assert_eq!(rundiff::keep_setting(&mk(None)), 20);
    assert_eq!(rundiff::keep_setting(&mk(Some("7"))), 7);
    assert_eq!(rundiff::keep_setting(&mk(Some(" 50 "))), 50);
    for bad in ["0", "abc", "-3", "5000", ""] { assert_eq!(rundiff::keep_setting(&mk(Some(bad))), 20, "{bad}"); }
}

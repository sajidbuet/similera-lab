// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GS-6p (spec 43, row GS-6p): the schematic of the MINI-CPU design is built from the real Yosys of the bundle (SIMILERA_BUNDLE, as in
// docs/research/measurements/bundle/README.md) in well under a second after the tool has run, the SVG is written, the box limit refuses a big graph,
// and the exit codes of `similera-cli schem`. Without the bundle these tests print `skipped` and pass vacuously, so a report must say whether they ran.
use similera_core::bundle::Tools;
use similera_core::cli;
use similera_core::schem::{self, Detail, Opts, SchemOpts};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("oss").join("bin").join("yosys.exe").exists()) }

fn fixture(name: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name) }

/// The MINI-CPU design files and its project file, copied to a temp folder (the run writes `build/` and `runs/` into the project).
fn mini_project(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-schem-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(fixture("mini-cpu")).unwrap().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with("tb_") || n == "README.md" || n == ".gitignore" { continue; }
        std::fs::copy(e.path(), d.join(&n)).unwrap();
    }
    d
}

#[test]
fn mini_cpu_schematic_is_built_from_real_yosys_in_under_a_second_of_our_own_time() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = mini_project("a");
    let t = Tools::from_bundle(Path::new(&b));
    let t0 = Instant::now();
    // GS-6v: the default asks `read_slang` to keep the hierarchy (one module per instance)
    let r = schem::run(&d, &t, &SchemOpts { record: true, ..Default::default() }, None, &mut |_| {}).expect("the Yosys step ran");
    let yosys = t0.elapsed();
    assert_eq!(r.reader, "read_slang");
    assert!(r.keep_hierarchy && r.hier_note.is_none(), "{:?}", r.hier_note);
    assert_eq!(r.netlist.modules.len(), 12, "the top module and one module per instance");
    assert_eq!(r.top, "mini_board_top");
    // the run folder has the step with its raw log and the script
    let rd = r.run_dir.clone().expect("a run folder");
    assert!(rd.join("run.json").exists() || rd.read_dir().unwrap().count() > 0, "run folder {}", rd.display());
    let t1 = Instant::now();
    let g = schem::build(&r.netlist, &r.top, &Opts::default()).expect("graph");
    let ours = t1.elapsed();
    eprintln!("GS-6v MINI-CPU (kept hierarchy): Yosys step {:.2} s, build + layout {:.1} ms, {} boxes, {} edges, {} crossings", yosys.as_secs_f32(), ours.as_secs_f32() * 1000.0, g.stats.boxes, g.stats.edges, g.stats.crossings);
    assert!(ours.as_secs_f32() < 1.0, "our part (parse is not counted, build + layout) took {ours:?}");
    assert!(yosys.as_secs_f32() < 10.0, "the whole step took {yosys:?}");
    assert_eq!(g.detail, Detail::Lines, "the top module is small: its boxes are the instances");
    assert_eq!(g.nodes.iter().filter(|n| matches!(n.kind, schem::NodeKind::Instance(_))).count(), 7, "7 instances in the top module (the four synchronisers apart), 4 more inside the CPU");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn flat_read_slang_is_still_available_and_levels_hold() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = mini_project("flat");
    let t = Tools::from_bundle(Path::new(&b));
    let r = schem::run(&d, &t, &SchemOpts { record: true, keep_hierarchy: false, ..Default::default() }, None, &mut |_| {}).expect("the flat step ran");
    assert!(!r.keep_hierarchy);
    assert_eq!(r.netlist.modules.len(), 1, "read_slang flattens");
    let o = |det: Detail| Opts { detail: det, split_instances: false, ..Default::default() };
    let g = schem::build(&r.netlist, &r.top, &o(Detail::Lines)).expect("graph");
    assert!(g.stats.boxes >= 30 && g.stats.boxes <= 100, "boxes {}", g.stats.boxes);
    // the module level has one box per file (9 designs) plus the cells without a source
    let m = schem::build(&r.netlist, &r.top, &o(Detail::Modules)).unwrap();
    assert!(m.stats.boxes <= 11 && m.stats.boxes >= 8, "module level boxes {}", m.stats.boxes);
    // Auto: more than 40 line boxes and few clusters: the cluster level (GS-6v)
    let a = schem::build(&r.netlist, &r.top, &Opts { split_instances: false, ..Default::default() }).unwrap();
    assert_eq!(a.detail, Detail::Clusters);
    // with the instances recovered from the net names the flat design shows its instances again
    let s = schem::build(&r.netlist, &r.top, &Opts { detail: Detail::Modules, ..Default::default() }).unwrap();
    assert!(s.nodes.iter().any(|n| n.label.starts_with("u_cpu")) && s.nodes.iter().filter(|n| n.label.starts_with("u_s_")).count() >= 3, "{:?}", s.nodes.iter().map(|n| &n.label).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn cli_writes_the_svg_and_the_exit_codes_hold() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = mini_project("b");
    let svg = d.join("out.svg");
    let args = |extra: &[&str]| -> Vec<String> { let mut v: Vec<String> = vec!["schem".into(), d.display().to_string(), "--bundle".into(), b.clone()]; v.extend(extra.iter().map(|s| s.to_string())); v };
    assert_eq!(cli::run(args(&["--svg", &svg.display().to_string()])), 0);
    let text = std::fs::read_to_string(&svg).expect("svg written");
    assert!(text.starts_with("<svg ") && text.trim_end().ends_with("</svg>"));
    assert!(text.contains("u_cpu") && text.contains("mini_sync"), "the kept hierarchy: boxes name the instances and their module types");
    // the box limit refuses (exit 1) and the level names work; a bad option is a usage error (2)
    assert_eq!(cli::run(args(&["--detail", "lines", "--max-boxes", "5"])), 1);
    assert_eq!(cli::run(args(&["--detail", "modules"])), 0);
    assert_eq!(cli::run(args(&["--detail", "clusters", "--no-keep-hierarchy"])), 0);
    // focus: a box with its cone; a label nothing has is an error; a depth outside 1..5 is a usage error
    assert_eq!(cli::run(args(&["--focus", "u_cpu", "--depth", "1"])), 0);
    assert_eq!(cli::run(args(&["--focus", "no-such-box"])), 1);
    assert_eq!(cli::run(args(&["--focus", "u_cpu", "--depth", "9"])), 2);
    assert_eq!(cli::run(args(&["--detail", "nonsense"])), 2);
    assert_eq!(cli::run(args(&["--max-boxes", "many"])), 2);
    // a folder without a project file is an error, not a crash
    let empty = std::env::temp_dir().join(format!("similera-schem-empty-{}", std::process::id()));
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(cli::run(vec!["schem".into(), empty.display().to_string(), "--bundle".into(), b.clone()]), 1);
    assert_eq!(cli::run(vec!["schem".into()]), 2);
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::remove_dir_all(empty);
}

#[test]
fn plain_verilog_keeps_the_hierarchy_in_the_real_tool_too() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = std::env::temp_dir().join(format!("similera-schem-hier-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::copy(fixture("schem").join("hier.v"), d.join("hier.v")).unwrap();
    std::fs::write(d.join("similera.proj"), "format=1\nname=hier\ntop=hier_top\npart=xc7a100tcsg324-1\n").unwrap();
    let r = schem::run(&d, &Tools::from_bundle(Path::new(&b)), &SchemOpts { record: false, ..Default::default() }, None, &mut |_| {}).expect("ran");
    assert_eq!(r.reader, "read_verilog");
    assert_eq!(r.netlist.modules.len(), 3, "the three modules of the file");
    let g = schem::build(&r.netlist, &r.top, &Opts::default()).unwrap();
    assert!(g.nodes.iter().any(|n| n.descend.as_deref() == Some("adder4")));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn cancelling_stops_the_yosys_step_at_once_and_a_json_over_the_cap_is_refused() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let t = Tools::from_bundle(Path::new(&b));
    // the cancel flag is set before the step starts: it ends with an error and no result, and does not wait for Yosys to finish
    let d = mini_project("cancel");
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let t0 = Instant::now();
    let r = schem::run(&d, &t, &SchemOpts { record: true, ..Default::default() }, Some(&cancel), &mut |_| {});
    assert!(r.is_err(), "a cancelled step has no result");
    assert!(t0.elapsed().as_secs_f32() < 5.0, "the cancel did not wait for the whole step: {:?}", t0.elapsed());
    // the cap: a size of 0 MiB refuses even the small MINI-CPU JSON, with the size and the cap in the message
    let d2 = mini_project("cap");
    let e = schem::run(&d2, &t, &SchemOpts { record: false, max_json_mib: 0, ..Default::default() }, None, &mut |_| {}).unwrap_err();
    assert!(e.contains("MiB") && e.contains("more than the 0 MiB"), "{e}");
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::remove_dir_all(d2);
}

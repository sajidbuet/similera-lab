// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-03: the technology map of MINI-CPU (the JSON Run Synthesis writes) drawn by the schematic builder in technology-map mode: primitives at the
// Lines level, recovered instances at the Modules and Clusters levels. Runs only when SIMILERA_BUNDLE points at a bundle; otherwise it prints
// `skipped` and passes vacuously.
use similera_core::cli;
use similera_core::schem::{self, Detail, NodeKind, Opts};
use std::path::Path;

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn copy_dir(src: &Path, dst: &Path) { std::fs::create_dir_all(dst).unwrap(); for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } } }

#[test]
fn mini_cpu_technology_map_at_three_levels() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let base = std::env::temp_dir().join(format!("similera-techmap-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let proj = base.join("mini-cpu");
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu"), &proj);
    assert_eq!(cli::run(vec!["build".into(), proj.display().to_string(), "--to".into(), "synth".into(), "--bundle".into(), b.clone()]), 0, "Run Synthesis");
    let t0 = std::time::Instant::now();
    let text = std::fs::read_to_string(proj.join("build").join("mini_board_top.json")).unwrap();
    let docs: Vec<String> = std::fs::read_dir(&proj).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    let nl = schem::parse_netlist(&text, &docs).unwrap();
    eprintln!("parse {:.0} ms ({} bytes)", t0.elapsed().as_secs_f64() * 1000.0, text.len());
    let mk = |d: Detail| schem::build(&nl, "mini_board_top", &Opts { detail: d, techmap: true, max_boxes: 2000, ..Opts::default() }).unwrap();
    let lines = mk(Detail::Lines);
    let prims: Vec<&schem::Node> = lines.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::PortIn | NodeKind::PortOut)).collect();
    eprintln!("lines: {} boxes, {} edges", prims.len(), lines.edges.len());
    assert!(prims.len() > 200, "one box per primitive: {}", prims.len());
    assert!(prims.iter().any(|n| n.label == "FDRE" && n.has_reg), "flip-flops are registers");
    assert!(prims.iter().any(|n| n.label.starts_with("LUT") && n.sub.first().map_or(false, |s| s.contains('I') || s.starts_with("INIT="))), "LUTs carry their function");
    assert!(prims.iter().any(|n| n.label == "CARRY4") && prims.iter().any(|n| n.label == "OBUF"));
    assert!(!prims.iter().any(|n| matches!(n.kind, NodeKind::Instance(_))), "no primitive is an instance to open");
    let files = mk(Detail::Modules);
    let labels: Vec<&str> = files.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::PortIn | NodeKind::PortOut)).map(|n| n.label.as_str()).collect();
    eprintln!("modules: {labels:?}");
    assert!(labels.contains(&"u_cpu") && labels.iter().any(|l| l.ends_with("(top level)")), "{labels:?}");
    assert!(labels.len() < 12, "{labels:?}");
    let clusters = mk(Detail::Clusters);
    let cl: Vec<&str> = clusters.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::PortIn | NodeKind::PortOut)).map(|n| n.label.as_str()).collect();
    eprintln!("clusters: {cl:?}");
    assert!(cl.iter().any(|l| l.starts_with("u_cpu.")), "the full instance paths: {cl:?}");
    let _ = std::fs::remove_dir_all(&base);
}

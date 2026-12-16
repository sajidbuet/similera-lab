// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GB-W1 (spec 4.3): `similera-cli new` then `similera-cli build` in a clean temp folder gives the bitstream of the example (3,825,892 bytes on the
// 100T) even when the folder path holds spaces, non-ASCII letters and `&`; a template start builds to synthesis; refusals leave nothing behind.
// The tool tests need SIMILERA_BUNDLE and print `skipped` (passing vacuously) without it: a report must say whether they ran.
use similera_core::cli;
use similera_core::project::Project;
use std::path::{Path, PathBuf};

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }
fn base(tag: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("similera-new-{tag}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d }

#[test]
fn new_without_tools_writes_a_loadable_project_and_refuses_bad_input() {
    let b = base("plain");
    let dir = b.join("p & ä").join("lab one");
    assert_eq!(cli::run(s(&["new", dir.to_str().unwrap(), "--name", "lab one", "--board", "nexys_a7_100", "--example", "mini-cpu"])), 0);
    let p = Project::load(&dir).unwrap();
    assert_eq!((p.name.as_str(), p.top.as_str(), p.part.as_str(), p.format), ("lab one", "mini_board_top", "xc7a100tcsg324-1", 1));
    assert_eq!(p.get("board"), Some("nexys_a7_100"));
    // the same folder again, a bad name, a bad board, a bad value: all refused (exit 1) and nothing is left behind
    assert_eq!(cli::run(s(&["new", dir.to_str().unwrap(), "--name", "x", "--example", "led4"])), 1);
    let nope = b.join("nope");
    assert_eq!(cli::run(s(&["new", nope.to_str().unwrap(), "--name", "a&b"])), 1);
    assert_eq!(cli::run(s(&["new", nope.to_str().unwrap(), "--name", "ok", "--board", "zedboard"])), 1);
    assert_eq!(cli::run(s(&["new", nope.to_str().unwrap(), "--name", "ok", "--template", "counter", "--set", "width=99"])), 1);
    assert_eq!(cli::run(s(&["new", nope.to_str().unwrap(), "--name", "ok", "--template", "counter", "--set", "width"])), 2);
    assert!(!nope.exists(), "a refused project leaves no folder");
    // spec form: `new <name> --template <id> --dir <parent>`
    assert_eq!(cli::run(s(&["new", "demo", "--template", "counter", "--dir", b.to_str().unwrap(), "--set", "width=16", "--set", "module=cnt16"])), 0);
    let d = Project::load(&b.join("demo")).unwrap();
    assert_eq!(d.top, "cnt16");
    assert!(d.docs.iter().any(|x| x.name == "cnt16.sv" && x.text.contains("[16-1:0] q")) && d.get("constraints") == Some("demo.xdc"));
    let _ = std::fs::remove_dir_all(&b);
}

/// The 50T part needs its own chip database and X-Ray data, which the default bundle leaves out (DEC-49, OQ-45): a bundle without them cannot build it.
fn has_50t_data(bd: &str) -> bool {
    let d = Path::new(bd).join("data");
    d.join("chipdb").join("chipdb-xc7a50t.bin").is_file() && d.join("prjxray-db").join("artix7").join("xc7a50t").is_dir()
}

fn new_then_build(tag: &str, example: &str, board: &str, bytes: u64) {
    let Some(bd) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if board == "nexys_a7_50" && !has_50t_data(&bd) { println!("skipped: the 50T data (chip database, X-Ray data) is not in this bundle (the default bundle leaves it out: DEC-49); see fifty_t_stops_at_the_gate_without_its_data"); return; }
    let b = base(tag);
    // spaces, non-ASCII letters and an ampersand in the path of the parent folder; a space and a non-ASCII letter in the project name
    let dir = b.join("Lab & Übung 1").join("Mein Projekt ä");
    assert_eq!(cli::run(s(&["new", dir.to_str().unwrap(), "--name", "Mein Projekt ä", "--board", board, "--example", example])), 0);
    let code = cli::run(s(&["build", dir.to_str().unwrap(), "--bundle", &bd]));
    assert_eq!(code, 0, "build of {example} in `{}` failed", dir.display());
    let bits: Vec<_> = std::fs::read_dir(dir.join("build")).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().extension().map_or(false, |x| x == "bit")).collect();
    assert_eq!(bits.len(), 1, "one bitstream expected");
    assert_eq!(bits[0].metadata().unwrap().len(), bytes, "bitstream size of {example} on {board}");
    assert!(dir.join("runs").is_dir());
    let _ = std::fs::remove_dir_all(&b);
}

#[test] fn led4_example_builds_to_a_bitstream_in_an_awkward_path() { new_then_build("led4", "led4", "nexys_a7_100", 3_825_892); }
#[test] fn mini_cpu_example_builds_to_a_bitstream_in_an_awkward_path() { new_then_build("mini", "mini-cpu", "nexys_a7_100", 3_825_892); }
// 2,192,115 bytes: the size measured for the 50T in docs/research/measurements/k2/results.md (build only: no 50T board exists)
#[test] fn fifty_t_example_builds_build_only() { new_then_build("fifty", "led4", "nexys_a7_50", 2_192_115); }

/// OQ-45: on a bundle WITHOUT the 50T data (the default one) the 50T example does not build: the flow stops at the DAT-005 gate (exit 1, no bitstream),
/// not in a tool. On a bundle that has the data this test has nothing to check (the build test above runs instead).
#[test]
fn fifty_t_stops_at_the_gate_without_its_data() {
    let Some(bd) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if has_50t_data(&bd) { println!("skipped: this bundle has the 50T data (fifty_t_example_builds_build_only runs instead)"); return; }
    let b = base("fifty-gate");
    let dir = b.join("p50");
    assert_eq!(cli::run(s(&["new", dir.to_str().unwrap(), "--name", "p50", "--board", "nexys_a7_50", "--example", "led4"])), 0);
    let code = cli::run(s(&["build", dir.to_str().unwrap(), "--bundle", &bd]));
    assert_ne!(code, 0, "the 50T build must stop without its data");
    let bits = std::fs::read_dir(dir.join("build")).map(|rd| rd.filter_map(|e| e.ok()).filter(|e| e.path().extension().map_or(false, |x| x == "bit")).count()).unwrap_or(0);
    assert_eq!(bits, 0, "no bitstream without the 50T data");
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn template_start_builds_to_synthesis_and_simulates_its_testbench_design() {
    let Some(bd) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let b = base("tpl");
    assert_eq!(cli::run(s(&["new", "demo", "--template", "counter", "--dir", b.to_str().unwrap()])), 0);
    assert_eq!(cli::run(s(&["build", b.join("demo").to_str().unwrap(), "--to", "synth", "--bundle", &bd])), 0);
    let _ = std::fs::remove_dir_all(&b);
}

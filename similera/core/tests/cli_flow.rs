// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GB-F0 (2) and GB-N1 (3), GB-L1: the headless flow on led4 through the real tools of the bundle. Runs only when SIMILERA_BUNDLE
// points at a bundle (docs/research/measurements/bundle/README.md); otherwise the test prints `skipped` and passes vacuously, so the
// report must say whether it ran.
use similera_core::cli;
use std::path::Path;

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }

fn copy_dir(src: &Path, dst: &Path) { std::fs::create_dir_all(dst).unwrap(); for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }

#[test]
fn led4_builds_headless_and_writes_the_run_folder() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = std::env::temp_dir().join(format!("similera-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("led4"), &d);
    let rc = cli::run(vec!["build".into(), d.display().to_string(), "--bundle".into(), b]);
    assert_eq!(rc, 0);
    let bit = std::fs::metadata(d.join("build").join("led4.bit")).unwrap().len();
    assert_eq!(bit, 3_825_892);
    let run = std::fs::read_dir(d.join("runs")).unwrap().next().unwrap().unwrap().path();
    let cmds = std::fs::read_to_string(run.join("commands.jsonl")).unwrap();
    assert_eq!(cmds.lines().count(), 3, "{cmds}"); // yosys, nextpnr, fpga-as
    for l in cmds.lines() { let v: serde_json::Value = serde_json::from_str(l).unwrap(); assert_eq!(v["rc"], 0); assert!(v["secs"].as_f64().unwrap() >= 0.0); }
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(run.join("run.json")).unwrap()).unwrap();
    assert_eq!(j["status"], "ok");
    assert_eq!(j["steps"].as_array().unwrap().len(), 3);
    for f in ["01-yosys.log", "01-yosys.idx", "02-nextpnr-himbaechel.log", "03-fpga-as.log", "steps/01-yosys.cmd", "inputs/synth.ys", "inputs/led4.xdc", "inputs/led4.fasm.head"] { assert!(run.join(f).exists(), "missing {f}"); }
    let fa = std::fs::read_to_string(run.join("03-fpga-as.log")).unwrap();
    assert!(fa.contains("stdout redirected to") && fa.contains("(3825892 bytes)"), "{fa}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn missing_tool_exits_3_without_panic() {
    let d = std::env::temp_dir().join(format!("similera-cli-miss-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("led4"), &d);
    let empty = d.join("no-bundle");
    std::fs::create_dir_all(&empty).unwrap();
    let rc = cli::run(vec!["build".into(), d.display().to_string(), "--to".into(), "synth".into(), "--bundle".into(), empty.display().to_string()]);
    assert_eq!(rc, 3);
    let _ = std::fs::remove_dir_all(d);
}

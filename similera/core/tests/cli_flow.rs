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

/// Runs the command-line program in `cwd` and returns its exit code and output.
fn program(cwd: &Path, args: &[&str], bundle: &str) -> (i32, String) {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_similera-cli")).args(args).current_dir(cwd).env("SIMILERA_BUNDLE", bundle).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

#[test]
fn a_step_that_a_tool_refuses_names_the_reason() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = std::env::temp_dir().join(format!("similera-cli-why-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("led4"), &d);
    // a pin the package does not have: nextpnr stops with an error line that no message pattern claims
    let x = d.join("led4.xdc");
    let t = std::fs::read_to_string(&x).unwrap();
    let i = t.find("PACKAGE_PIN").unwrap() + "PACKAGE_PIN ".len();
    let j = i + t[i..].find(char::is_whitespace).unwrap();
    std::fs::write(&x, format!("{}ZZ99{}", &t[..i], &t[j..])).unwrap();
    let (rc, out) = program(&d, &["build", ".", "--to", "impl", "--bundle", &b], &b);
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("Run Implementation FAILED") && out.lines().any(|l| l.starts_with("error: ERROR:") && l.contains("ZZ99")), "{out}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn line_coverage_takes_a_relative_project_folder() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = std::env::temp_dir().join(format!("similera-cli-cov-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let (rc, out) = program(&d, &["new", "m", "--dir", ".", "--example", "mini-cpu"], &b);
    assert_eq!(rc, 0, "{out}");
    let (rc, out) = program(&d, &["coverage", "m", "--lines"], &b);
    if out.contains("Verilator was not found") || out.contains("not found: ") { eprintln!("skipped: no Verilator in the bundle: {out}"); let _ = std::fs::remove_dir_all(d); return; }
    assert_eq!(rc, 0, "MINI-CPU includes mini_defs.svh from the project folder: {out}");
    assert!(out.contains("TB RESULT: PASS") && out.contains("line    coverage:"), "{out}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn coverage_does_not_take_the_waveform_of_the_mapped_netlist() {
    let d = std::env::temp_dir().join(format!("similera-cli-covnet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let (rc, out) = program(&d, &["new", "m", "--dir", ".", "--example", "led4"], "");
    assert_eq!(rc, 0, "{out}");
    let vcd = |s: &str| format!("$timescale 1ns $end\n$scope module tb_m $end\n$scope module dut $end\n$var wire 1 ! {s} $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n#5\n1!\n#9\n0!\n");
    std::fs::create_dir_all(d.join("m/build")).unwrap();
    std::fs::write(d.join("m/tb.vcd"), vcd("q")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    for n in ["netlist_net.vcd", "board_net.vcd"] { std::fs::write(d.join("m/build").join(n), vcd("cnt_LUT3_F")).unwrap(); }
    std::fs::write(d.join("m/build/board.vcd"), "$timescale 1ns $end\n$scope module similera_board_tb $end\n$var wire 1 ! led $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n").unwrap();
    let (rc, out) = program(&d, &["coverage", "m", "--all"], "");
    assert!(rc == 0 && out.contains("(tb.vcd)") && !out.contains("LUT3"), "{out}");
    let _ = std::fs::remove_dir_all(d);
}

/// The testbench of the first example shortens the counter (`#(.W(6))`): the mapped netlist is built with that value. Read by the Verilog and by
/// the SystemVerilog reader.
#[test]
fn the_netlist_simulation_takes_the_parameters_of_the_testbench() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = std::env::temp_dir().join(format!("similera-cli-netpar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for ext in ["v", "sv"] {
        let (rc, out) = program(&d, &["new", ext, "--dir", ".", "--example", "led4"], &b);
        assert_eq!(rc, 0, "{out}");
        if ext == "sv" {
            std::fs::rename(d.join("sv/sv.v"), d.join("sv/sv.sv")).unwrap();
            let p = d.join("sv/similera.proj");
            std::fs::write(&p, std::fs::read_to_string(&p).unwrap().replace("sv.v", "sv.sv")).unwrap();
        }
        let (rc, out) = program(&d, &["simulate-netlist", ext], &b);
        assert!(rc == 0 && out.contains("0 mismatches"), "{ext}: {out}");
        // a testbench with a waveform file of its own
        let tb = d.join(ext).join(format!("tb_{ext}.sv"));
        let t = std::fs::read_to_string(&tb).unwrap().replacen("    initial begin", "    initial begin $dumpfile(\"own.vcd\"); $dumpvars; end\n    initial begin", 1);
        std::fs::write(&tb, t).unwrap();
        let (rc, out) = program(&d, &["simulate-netlist", ext], &b);
        assert!(rc == 0 && out.contains("0 mismatches") && d.join(ext).join("own.vcd").is_file(), "{ext}: {out}");
    }
    let _ = std::fs::remove_dir_all(d);
}

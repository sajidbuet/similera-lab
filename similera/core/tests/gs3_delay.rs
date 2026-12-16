// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GS-3 (spec 43, section 5) and the CLI part of GS-2. The tests that run real tools need SIMILERA_BUNDLE (a bundle as in
// docs/research/measurements/bundle/README.md); without it they print `skipped` and pass vacuously, so a report must say whether they ran.
use similera_core::{cli, explain, messages};
use std::path::{Path, PathBuf};

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }

fn led4_copy(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-gs3-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("led4");
    for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); std::fs::copy(e.path(), d.join(e.file_name())).unwrap(); }
    d
}

/// Text of every `*.log` file of the newest run folder of a project, with the file name before each file.
fn run_logs(dir: &Path) -> Vec<(String, String)> {
    let mut runs: Vec<PathBuf> = std::fs::read_dir(dir.join("runs")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    runs.sort();
    let run = runs.pop().expect("no run folder");
    let mut v = vec![];
    for e in std::fs::read_dir(run).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map_or(false, |x| x == "log") { v.push((p.file_name().unwrap().to_string_lossy().to_string(), String::from_utf8_lossy(&std::fs::read(&p).unwrap()).to_string())); }
    }
    v.sort();
    v
}

const RTL_WITH_DELAY: &str = "// led4 with a simulation-only delay on the output\nmodule led4 (input wire clk, output wire [3:0] led);\n  reg [27:0] cnt = 28'd0;\n  always @(posedge clk) cnt <= cnt + 28'd1;\n  assign #5 led = cnt[27:24];\nendmodule\n";
const TB_WITH_DELAYS: &str = "`timescale 1ns/1ps\nmodule tb_led4;\n  logic clk = 1'b0;\n  wire [3:0] led;\n  led4 dut (.clk(clk), .led(led));\n  always #5 clk = ~clk;\n  initial begin\n    #100;\n    if (led === 4'd0) $display(\"TB RESULT: PASS (1 checks)\");\n    else $display(\"TB RESULT: FAIL (1 errors)\");\n    $finish;\n  end\nendmodule\n";

#[test]
fn explain_command_exit_codes() {
    assert_eq!(cli::run(vec!["explain".into(), "YOS-007".into()]), 0);
    assert_eq!(cli::run(vec!["explain".into(), "ICV-002".into()]), 0); // two keys
    assert_eq!(cli::run(vec!["explain".into(), "ICV-002/tb-fail".into()]), 0);
    assert_eq!(cli::run(vec!["explain".into(), "--list".into()]), 0);
    assert_eq!(cli::run(vec!["explain".into(), "ZZZ-999".into()]), 1);
    assert_eq!(cli::run(vec!["explain".into()]), 2);
    assert_eq!(cli::run(vec!["explain".into(), "--bogus".into()]), 2);
}

/// Stored real output (docs probe P4): the delay error is YOS-007 with the explanation and the hint; no real tool needed.
#[test]
fn stored_delay_output_gives_yos_007_with_the_explanation() {
    let log = include_str!("fixtures/logs/p4_delay.txt");
    let m = messages::parse_log("yosys", log);
    let d: Vec<_> = m.iter().filter(|x| x.id == "YOS-007").collect();
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].loc, Some(("delay.sv".into(), 5)));
    let e = explain::explain_msg(d[0]).expect("explanation");
    assert!(e.what.contains("delay") && e.fix.contains("clock"));
    assert!(explain::hint_of(d[0]).is_some());
}

/// An `assign #5` in a SystemVerilog (`.sv`) RTL file: the build stops at synthesis with Error YOS-007 (the slang reader), the message has
/// its explanation and hint (real tools).
#[test]
fn sv_rtl_with_a_delay_fails_synthesis_with_yos_007() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = led4_copy("rtl");
    std::fs::remove_file(d.join("led4.v")).unwrap();
    std::fs::write(d.join("led4.sv"), RTL_WITH_DELAY).unwrap();
    let rc = cli::run(vec!["build".into(), d.display().to_string(), "--to".into(), "synth".into(), "--bundle".into(), b]);
    assert_eq!(rc, 1, "synthesis of a SystemVerilog design with a delay must fail");
    let logs = run_logs(&d);
    let ylog = logs.iter().find(|(n, _)| n.contains("yosys")).expect("yosys log");
    let msgs = messages::parse_log("yosys", &ylog.1);
    let hit: Vec<_> = msgs.iter().filter(|m| m.id == "YOS-007").collect();
    assert!(!hit.is_empty(), "no YOS-007 in: {}", ylog.1);
    assert_eq!(hit[0].sev, messages::Sev::Error);
    assert_eq!(hit[0].loc.as_ref().map(|l| l.0.as_str()), Some("led4.sv"));
    assert!(explain::explain_msg(hit[0]).unwrap().id == "YOS-007");
    assert!(explain::hint_of(hit[0]).unwrap().contains("simulation"));
    let _ = std::fs::remove_dir_all(d);
}

/// Measured 2026-12-03: in a plain `.v` file the flow uses `read_verilog`, which silently ignores `#` delays. Synthesis succeeds with no
/// message at all, although the hardware has no delay: the simulation and the FPGA then differ without any warning. The explanation of YOS-007
/// says so; this test pins the behaviour so that a change of the tool shows up. (A future lint rule could flag it: spec GS-4.)
#[test]
fn v_file_delay_is_silently_ignored_by_the_verilog_reader() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = led4_copy("vfile");
    std::fs::write(d.join("led4.v"), RTL_WITH_DELAY).unwrap();
    let rc = cli::run(vec!["build".into(), d.display().to_string(), "--to".into(), "synth".into(), "--bundle".into(), b]);
    assert_eq!(rc, 0);
    for (n, t) in run_logs(&d) { assert!(messages::parse_log("yosys", &t).iter().all(|m| m.id != "YOS-007"), "YOS-007 in {n}"); }
    let _ = std::fs::remove_dir_all(d);
}

/// A testbench that uses `#` is not synthesized: no YOS-007, no hint, and the simulation passes (real tools).
#[test]
fn testbench_with_delays_gives_no_yos_007() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = led4_copy("tb");
    std::fs::write(d.join("tb_led4.sv"), TB_WITH_DELAYS).unwrap();
    let mut proj = std::fs::read_to_string(d.join("similera.proj")).unwrap();
    if !proj.ends_with('\n') { proj.push('\n'); }
    proj.push_str("sim_top=tb_led4\n");
    std::fs::write(d.join("similera.proj"), proj).unwrap();
    let rc = cli::run(vec!["build".into(), d.display().to_string(), "--to".into(), "synth".into(), "--bundle".into(), b.clone()]);
    assert_eq!(rc, 0, "a clean design must synthesize even if the testbench uses delays");
    for (n, t) in run_logs(&d) {
        let msgs = messages::parse_log(if n.contains("yosys") { "yosys" } else { "other" }, &t);
        assert!(msgs.iter().all(|m| m.id != "YOS-007"), "YOS-007 in {n}");
        assert!(msgs.iter().all(|m| explain::hint_of(m).map_or(true, |h| !h.contains("Delays like #5"))), "delay hint in {n}");
    }
    let rc = cli::run(vec!["simulate".into(), d.display().to_string(), "--bundle".into(), b]);
    assert_eq!(rc, 0, "the testbench with delays must simulate and pass");
    let all: String = run_logs(&d).into_iter().map(|x| x.1).collect::<Vec<_>>().join("\n");
    assert!(all.contains("TB RESULT: PASS"), "no PASS line: {all}");
    let _ = std::fs::remove_dir_all(d);
}

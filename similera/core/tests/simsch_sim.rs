// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-18 slice a, S1 (report 56): the Verilog exported from the schematic fixtures is simulated by the bundle's Icarus (acceptance 1: half adder truth
// table; acceptance 2: divide by two) and read by the bundle's Yosys with both readers the flow uses (`read_verilog`, `read_slang`). Plus the exit
// codes of `similera-cli simsch`. Without SIMILERA_BUNDLE the tool tests print `skipped` and pass vacuously, so a report must say whether they ran.
use similera_core::cli;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bundle_bin() -> Option<PathBuf> {
    std::env::var("SIMILERA_BUNDLE").ok().map(|b| Path::new(&b).join("oss").join("bin")).filter(|p| p.join("iverilog.exe").exists() && p.join("yosys.exe").exists())
}

fn fixture(name: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("simsch").join(name) }

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-simsch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn args(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

/// Exports a fixture with the command line into `dir`; returns the `.v` path.
fn export(name: &str, dir: &Path) -> PathBuf {
    let out = dir.join(format!("{name}.v"));
    assert_eq!(cli::run(args(&["simsch", "export", fixture(&format!("{name}.simsch")).to_str().unwrap(), "--out", out.to_str().unwrap()])), 0);
    out
}

fn sim(bin: &Path, dir: &Path, files: &[&Path]) -> String {
    let vvp = dir.join("sim.vvp");
    let o = Command::new(bin.join("iverilog.exe")).arg("-g2012").arg("-o").arg(&vvp).args(files).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "iverilog: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let o = Command::new(bin.join("vvp.exe")).arg("-n").arg(&vvp).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "vvp: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n")
}

#[test]
fn half_adder_from_the_schematic_has_the_right_truth_table_in_icarus() {
    let Some(bin) = bundle_bin() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = tmp("ha");
    let v = export("half_adder", &d);
    let tb = d.join("tb.v");
    std::fs::write(&tb, "`timescale 1ns/1ps\nmodule tb;\n  reg a = 0, b = 0;\n  wire s, c;\n  integer i;\n  half_adder dut (.a(a), .b(b), .s(s), .c(c));\n  initial begin\n    for (i = 0; i < 4; i = i + 1) begin {a, b} = i[1:0]; #5 $display(\"%b%b %b%b\", a, b, s, c); end\n    $finish;\n  end\nendmodule\n").unwrap();
    let out = sim(&bin, &d, &[&v, &tb]);
    let rows: Vec<&str> = out.lines().filter(|l| l.len() == 5 && l.as_bytes()[2] == b' ').collect();
    assert_eq!(rows, ["00 00", "01 10", "10 10", "11 01"], "a b | s c\n{out}");
}

#[test]
fn flip_flop_and_inverter_divide_the_clock_by_two_in_icarus() {
    let Some(bin) = bundle_bin() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = tmp("div2");
    let v = export("div2", &d);
    let tb = d.join("tb.v");
    std::fs::write(&tb, "`timescale 1ns/1ps\nmodule tb;\n  reg clk = 0;\n  wire q;\n  div2 dut (.clk(clk), .q(q));\n  initial begin\n    $display(\"q=%b\", q);\n    repeat (4) begin #5 clk = 1; #1 $display(\"q=%b\", q); #4 clk = 0; end\n    $finish;\n  end\nendmodule\n").unwrap();
    let out = sim(&bin, &d, &[&v, &tb]);
    let qs: Vec<&str> = out.lines().filter(|l| l.starts_with("q=")).collect();
    assert_eq!(qs, ["q=0", "q=1", "q=0", "q=1", "q=0"], "power-up 0, then a toggle on each rising edge\n{out}");
}

#[test]
fn exported_verilog_is_read_by_both_yosys_readers_of_the_flow() {
    let Some(bin) = bundle_bin() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = tmp("yosys");
    for name in ["half_adder", "div2", "mix"] {
        let v = export(name, &d);
        let f = v.file_name().unwrap().to_string_lossy().to_string();
        for script in [format!("read_verilog {f}; hierarchy -top {name}; proc; opt_clean"), format!("read_slang --top {name} {f}; hierarchy -top {name}; proc; opt_clean")] {
            let o = Command::new(bin.join("yosys.exe")).arg("-q").arg("-p").arg(&script).current_dir(&d).output().unwrap();
            assert!(o.status.success(), "{script}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        }
        // Icarus compiles every fixture too
        let o = Command::new(bin.join("iverilog.exe")).arg("-g2012").arg("-o").arg(d.join("x.vvp")).arg(&v).current_dir(&d).output().unwrap();
        assert!(o.status.success(), "iverilog {name}: {}", String::from_utf8_lossy(&o.stderr));
    }
}

#[test]
fn cli_exit_codes() {
    let d = tmp("cli");
    let ok = fixture("half_adder.simsch");
    assert_eq!(cli::run(args(&["simsch", "erc", ok.to_str().unwrap()])), 0);
    assert_eq!(cli::run(args(&["simsch", "erc", fixture("half_adder_bad.simsch").to_str().unwrap()])), 1);
    let out = d.join("bad.v");
    assert_eq!(cli::run(args(&["simsch", "export", fixture("half_adder_bad.simsch").to_str().unwrap(), "--out", out.to_str().unwrap()])), 1);
    assert!(!out.exists(), "an ERC error writes no Verilog");
    let broken = d.join("broken.simsch");
    std::fs::write(&broken, "{\"format\": 1}").unwrap();
    assert_eq!(cli::run(args(&["simsch", "erc", broken.to_str().unwrap()])), 2);
    assert_eq!(cli::run(args(&["simsch"])), 2);
    // fmt rewrites a copy in the canonical layout, and the result is stable
    let copy = d.join("copy.simsch");
    std::fs::copy(&ok, &copy).unwrap();
    assert_eq!(cli::run(args(&["simsch", "fmt", copy.to_str().unwrap()])), 0);
    let once = std::fs::read(&copy).unwrap();
    assert_eq!(cli::run(args(&["simsch", "fmt", copy.to_str().unwrap()])), 0);
    assert_eq!(std::fs::read(&copy).unwrap(), once);
    // the default output is <module>.v beside the file
    let c2 = d.join("ha.simsch");
    std::fs::copy(&ok, &c2).unwrap();
    assert_eq!(cli::run(args(&["simsch", "export", c2.to_str().unwrap()])), 0);
    assert!(d.join("half_adder.v").exists());
}

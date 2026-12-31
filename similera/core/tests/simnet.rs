// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance for GS-14 (b) "Post-synthesis functional simulation" (spec 43, 5.2) on the MINI-CPU fixture. Needs SIMILERA_BUNDLE; without it the
// test prints `skipped` and passes vacuously, so a report must say whether it ran. One test, in one temporary folder, because the steps share the
// mapped netlist (Yosys runs once):
//   1. RTL and netlist with the ports-only testbench: both PASS (30 checks), no mismatch, the number of samples recorded
//   2. the six-signal list of probe TS: the same, with the numbers of the spec text
//   3. a flipped LUT (the probe's `_087_`; another detectable cell is searched if the netlist has other names) gives SIM-002 with a named time
//   4. the hierarchical testbench: SIM-001 before the run (prescan) and from Icarus's own elaboration error (prescan off), lines 69, 70, 102
//   5. a signal that is not in the VCD: SIM-003, exit 1; a VCD over the cap: SIM-004
use similera_core::bundle::Tools;
use similera_core::cli;
use similera_core::simnet::{self, Opts};
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu") }
fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }
}

const SIX: [&str; 6] = ["out_reg", "pc", "acc", "state", "halted", "zero_flag"];

#[test]
fn mini_cpu_rtl_versus_netlist() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let tools = Tools::from_bundle(Path::new(&b));
    let d = std::env::temp_dir().join(format!("similera-simnet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    copy_dir(&fixture(), &d);
    let mut log = |l: &str| eprintln!("  | {l}");

    // 1. default run: ports testbench, all output ports
    let r = simnet::run(&d, &tools, &Opts::default(), None, &mut log).unwrap();
    for m in &r.msgs { eprintln!("msg: {} [{}] {}", m.sev.label(), m.id, m.text); }
    eprintln!("times: {:?}", r.times);
    eprintln!("vcd bytes: RTL {} netlist {}", r.vcd_bytes.0, r.vcd_bytes.1);
    assert_eq!(r.exit, 0, "{:?}", r.msgs);
    assert_eq!(r.tb_module, "tb_mini_cpu_ports");
    assert_eq!(r.dut, "mini_cpu");
    assert!(r.rtl_result.as_deref().unwrap_or("").contains("TB RESULT: PASS (30 checks)"), "{:?}", r.rtl_result);
    assert!(r.net_result.as_deref().unwrap_or("").contains("TB RESULT: PASS (30 checks)"), "{:?}", r.net_result);
    let c = r.compare.clone().unwrap();
    eprintln!("{} | x/z samples RTL {}, netlist {} | compared {:?}", c.summary_line(), c.x_rtl, c.x_net, c.signals);
    assert!(c.ok() && c.samples > 400 && c.skipped == 1, "{c:?}");
    assert!(r.vcd_bytes.1 > r.vcd_bytes.0 * 3, "the netlist VCD is several times larger [M probe: 9x]");
    assert!(r.mapped.is_file());
    let run_dir = r.run_dir.clone().unwrap();
    let cmds = std::fs::read_to_string(run_dir.join("commands.jsonl")).unwrap();
    assert_eq!(cmds.lines().count(), 5, "iverilog and vvp for the RTL, yosys, iverilog and vvp for the netlist:\n{cmds}");
    assert!(cmds.contains("write") || cmds.contains("netlist.ys"), "the Yosys step names the netlist script");
    for l in cmds.lines() { let v: serde_json::Value = serde_json::from_str(l).unwrap(); assert_eq!(v["rc"], 0, "{l}"); }
    assert!(run_dir.join("inputs").join("netlist.ys").is_file());
    // netlist copies live outside the project folder: every .v file of the folder is a design source
    let aux = std::env::temp_dir().join(format!("similera-simnet-aux-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&aux);
    std::fs::create_dir_all(&aux).unwrap();
    let mapped = aux.join("mapped_keep.v");
    std::fs::copy(&r.mapped, &mapped).unwrap();

    // 2. the six signals of probe TS from the same netlist (Yosys is not run again)
    let six = Opts { signals: Some(SIX.iter().map(|s| s.to_string()).collect()), mapped_override: Some(mapped.clone()), record: false, skip_edges: 0, ..Opts::default() };
    let r6 = simnet::run(&d, &tools, &six, None, &mut log).unwrap();
    assert_eq!(r6.exit, 0, "{:?}", r6.msgs);
    let c6 = r6.compare.clone().unwrap();
    eprintln!("{} | x/z samples RTL {}, netlist {}", c6.summary_line(), c6.x_rtl, c6.x_net);
    assert_eq!((c6.signals.len(), c6.n_mismatches), (6, 0));
    assert_eq!(c6.samples, c.samples + 1, "skip 0 samples every edge (516), the default skips the first");
    assert!(c6.summary_line().starts_with(&format!("compare: {} samples, 6 signals, 0 mismatches", c6.samples)));

    // 3. a flipped LUT: the probe's `_087_` (netlist names can change between Yosys runs: search a detectable cell if it is not there)
    let src = std::fs::read_to_string(&mapped).unwrap();
    let cells = simnet::lut_cells(&src);
    eprintln!("LUT cells in the netlist: {}", cells.len());
    assert!(cells.len() > 30);
    let mut order: Vec<String> = cells.clone();
    if let Some(i) = order.iter().position(|c| c == "_087_") { let c = order.remove(i); order.insert(0, c); }
    let mut found = None;
    let mut tried = 0;
    for cell in &order {
        let Some(mutant) = simnet::invert_lut_init(&src, cell) else { continue };
        let mp = aux.join("mutant.v");
        std::fs::write(&mp, mutant).unwrap();
        let o = Opts { signals: Some(SIX.iter().map(|s| s.to_string()).collect()), mapped_override: Some(mp), record: false, ..Opts::default() };
        let rm = simnet::run(&d, &tools, &o, None, &mut |_| {}).unwrap();
        tried += 1;
        let cm = rm.compare.clone().unwrap_or_default();
        if cm.n_mismatches > 0 { found = Some((cell.clone(), cm, rm)); break; }
        if tried >= 20 { break; }
    }
    let (cell, cm, rm) = found.expect("a flipped LUT must be detected within 20 cells");
    let f = cm.first().unwrap();
    eprintln!("flipped LUT {cell} (try {tried}): {} at {} ps, netlist {} RTL {}; {} differing samples; edges {:?}; message: {:?}", f.signal, simnet::grp(f.t_ps), f.net, f.rtl, cm.n_mismatches, cm.edges_differ, rm.msgs.iter().find(|m| m.id == "SIM-002").map(|m| m.text.clone()));
    assert_eq!(rm.exit, 1);
    let m = rm.msgs.iter().find(|m| m.id == "SIM-002").expect("SIM-002");
    assert!(m.text.contains(&f.signal) && m.text.contains(&simnet::grp(f.t_ps)), "{}", m.text);
    if cell == "_087_" { assert_eq!((f.signal.as_str(), f.t_ps), ("pc", 44_999), "probe TS [M]: the first mismatch on pc at 44,999 ps"); }

    // 4. the testbench with hierarchical references (lines 69, 70, 102 of tb_mini_cpu.sv)
    let full = d.join("tb_mini_cpu.sv");
    let o = Opts { tb: Some(full.clone()), record: false, ..Opts::default() };
    let rs = simnet::run(&d, &tools, &o, None, &mut |_| {}).unwrap();
    let m = rs.msgs.iter().find(|m| m.id == "SIM-001").expect("SIM-001 from the prescan");
    eprintln!("prescan: {}", m.text);
    assert!(m.text.contains("69, 70, 102"), "{}", m.text);
    assert!(rs.times.is_empty() && rs.net_result.is_none() && rs.exit == 1, "nothing was run");
    // with the prescan off Icarus's own error decides
    let o = Opts { tb: Some(full.clone()), prescan: false, mapped_override: Some(mapped.clone()), record: false, ..Opts::default() };
    let re = simnet::run(&d, &tools, &o, None, &mut |_| {}).unwrap();
    let m = re.msgs.iter().find(|m| m.id == "SIM-001").expect("SIM-001 from the elaboration error");
    eprintln!("elaboration: {}", m.text);
    assert!(m.text.contains("69, 70, 102"), "{}", m.text);
    assert!(m.text.contains("tb_mini_cpu_ports.sv"), "the message names the testbench to use: {}", m.text);
    assert!(re.rtl_result.as_deref().unwrap_or("").contains("PASS (32 checks)"), "the RTL run of this testbench passes: {:?}", re.rtl_result);
    assert!(re.net_result.is_none() && re.compare.is_none() && re.exit == 1);
    // the command line gives the same refusal and exit code
    let rc = cli::run(vec!["simulate-netlist".into(), d.display().to_string(), "--bundle".into(), b.clone(), "--tb".into(), full.display().to_string()]);
    assert_eq!(rc, 1);

    // 5. a signal that is not in the VCD, and a VCD over the cap
    let o = Opts { signals: Some(vec!["out_reg".into(), "no_such_signal".into()]), mapped_override: Some(mapped.clone()), record: false, ..Opts::default() };
    let ra = simnet::run(&d, &tools, &o, None, &mut |_| {}).unwrap();
    assert_eq!(ra.exit, 1);
    assert!(ra.msgs.iter().any(|m| m.id == "SIM-003" && m.text.contains("no_such_signal")), "{:?}", ra.msgs);
    let o = Opts { vcd_cap: 2000, mapped_override: Some(mapped.clone()), record: false, ..Opts::default() };
    let rcap = simnet::run(&d, &tools, &o, None, &mut |_| {}).unwrap();
    let m = rcap.msgs.iter().find(|m| m.id == "SIM-004").expect("SIM-004");
    eprintln!("cap: {}", m.text);
    assert_eq!(rcap.exit, 1);
    assert!(m.text.contains("netlist_vcd_cap_mb") && m.text.contains("--vcd-cap-mb"), "the message names the setting: {}", m.text);

    // the command line on the good case
    let rc = cli::run(vec!["simulate-netlist".into(), d.display().to_string(), "--bundle".into(), b.clone()]);
    assert_eq!(rc, 0);
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::remove_dir_all(&aux);
}

/// 1.0.5: a design with a block memory. Yosys has the block as an empty box, so the netlist gave x and a correct design was reported as faulty. The netlist
/// is made again with the memory in logic; a real difference must still be found.
#[test]
fn a_block_memory_is_simulated_as_logic() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let tools = Tools::from_bundle(Path::new(&b));
    let d = std::env::temp_dir().join(format!("similera-simnet-bram-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
    let w = |f: &str, t: &str| std::fs::write(d.join(f), t).unwrap();
    w("x.v", "module x (input clk, input we, output reg [7:0] q);\n  reg [7:0] m [0:2047]; reg [10:0] a = 0; integer i;\n  initial for (i = 0; i < 2048; i = i + 1) m[i] = i * 7;\n  always @(posedge clk) begin a <= a + 1; if (we) m[a] <= a[7:0] ^ 8'h3c; q <= m[a]; end\nendmodule\n");
    w("tb_x.v", "`timescale 1ns/1ps\nmodule tb_x;\n  reg clk = 0, we = 0; wire [7:0] q; integer sum = 0;\n  x dut (.clk(clk), .we(we), .q(q));\n  always #5 clk = ~clk;\n  always @(negedge clk) if (^q !== 1'bx) sum = sum + q;\n  \
        initial begin repeat (2048) @(negedge clk); we = 1; repeat (2048) @(negedge clk); we = 0; repeat (1000) @(negedge clk); $display(\"sum=%0d\", sum); if (sum > 100000) $display(\"TB RESULT: PASS (1 checks)\"); else $display(\"TB RESULT: FAIL\"); $finish; end\nendmodule\n");
    w("x.xdc", "set_property -dict {PACKAGE_PIN E3 IOSTANDARD LVCMOS33} [get_ports clk]\ncreate_clock -period 10.000 [get_ports clk]\n");
    w("similera.proj", "format=1\nname=x\npart=xc7a100tcsg324-1\ntop=x\nsources=x.v\nsim_sources=tb_x.v\nsim_top=tb_x\nconstraints=x.xdc\n");
    let mut text = String::new();
    let r = simnet::run(&d, &tools, &Opts::default(), None, &mut |l: &str| { text.push_str(l); text.push('\n'); }).unwrap();
    assert!(text.contains("RAMB") && text.contains("made again with logic"), "{text}");
    let c = r.compare.as_ref().unwrap();
    assert!(r.exit == 0 && c.ok() && c.samples > 5000, "{:?} {c:?}", r.msgs);
    let net = std::fs::read_to_string(&r.mapped).unwrap();
    assert!(!net.contains("RAMB18E1") && net.contains("RAM"), "distributed memory in place of the block");
    // Yosys itself still chooses the block when it builds the design: only the simulation differs
    assert_eq!(simnet::blocks_without_model(&d.join("none.v")), Vec::<String>::new());
    w("inst.v", "  wire RAMB18E1;\n  assign RAMB18E1 = 1;\n  RAMB36E1 #(\n  SDPB \\q_SDPB_1  (\n");
    assert_eq!(simnet::blocks_without_model(&d.join("inst.v")), ["RAMB36E1", "SDPB"]);
    let _ = std::fs::remove_dir_all(&d);
}

/// 1.0.5: gates, adders and decoders have no clock: their outputs are compared just before each change of the inputs. Before, nothing was compared and the
/// step failed with SIM-003.
#[test]
fn a_design_without_a_clock_is_compared() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let tools = Tools::from_bundle(Path::new(&b));
    let d = std::env::temp_dir().join(format!("similera-simnet-comb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
    let w = |f: &str, t: &str| std::fs::write(d.join(f), t).unwrap();
    w("dec.v", "module dec (input [2:0] sw, output [7:0] led, output any);\n  assign led = 8'd1 << sw;\n  assign any = |sw;\nendmodule\n");
    w("tb.v", "`timescale 1ns/1ps\nmodule tb;\n  reg [2:0] sw; wire [7:0] led; wire any; integer i;\n  dec dut (sw, led, any);\n  initial begin for (i = 0; i < 8; i = i + 1) begin sw = i; #10; end $display(\"TB RESULT: PASS (8 checks)\"); $finish; end\nendmodule\n");
    w("dec.xdc", "set_property -dict {PACKAGE_PIN J15 IOSTANDARD LVCMOS33} [get_ports {sw[0]}]\n");
    w("similera.proj", "format=1\nname=dec\npart=xc7a100tcsg324-1\ntop=dec\nconstraints=dec.xdc\n");
    let r = simnet::run(&d, &tools, &Opts::default(), None, &mut |_: &str| {}).unwrap();
    let c = r.compare.as_ref().unwrap();
    assert!(r.exit == 0 && c.ok() && c.samples == 8 && c.signals == ["led", "any"], "{:?} {c:?}", r.msgs);
    // a netlist that differs is found, with the time and the values
    let t = std::fs::read_to_string(&r.mapped).unwrap();
    let cell = simnet::lut_cells(&t).into_iter().next().expect("a LUT in the netlist");
    std::fs::write(d.join("build").join("bad.v"), simnet::invert_lut_init(&t, &cell).unwrap()).unwrap();
    let r = simnet::run(&d, &tools, &Opts { mapped_override: Some(d.join("build").join("bad.v")), ..Default::default() }, None, &mut |_: &str| {}).unwrap();
    assert!(r.exit == 1 && r.msgs.iter().any(|m| m.id == "SIM-002" && m.text.contains("(check ") && m.text.contains(" of 8)")), "{:?}", r.msgs);
    let _ = std::fs::remove_dir_all(&d);
}

/// 1.0.5, from the lab solutions: a testbench that prints its own words (no `TB RESULT` line) and one that puts two design modules side by side.
#[test]
fn a_testbench_with_its_own_words_and_two_modules() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let tools = Tools::from_bundle(Path::new(&b));
    let d = std::env::temp_dir().join(format!("similera-simnet-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
    let w = |f: &str, t: &str| std::fs::write(d.join(f), t).unwrap();
    w("gates.v", "// module fa is in fa.v\nmodule ha (input a, b, output s, c);\n  xor (s, a, b); and (c, a, b);\nendmodule\nmodule fa_gate (input a, b, ci, output s, co);\n  wire x, c1, c2; ha h1 (a, b, x, c1); ha h2 (x, ci, s, c2); or (co, c1, c2);\nendmodule\n");
    w("fa.v", "module fa (input a, b, ci, output s, co);\n  assign {co, s} = a + b + ci;\nendmodule\n");
    w("tb_fa.sv", "`timescale 1ns/1ps\nmodule tb_fa;\n  reg a, b, ci; wire s1, c1, s2, c2; integer i, errors = 0;\n  fa_gate u1 (a, b, ci, s1, c1);\n  fa u2 (a, b, ci, s2, c2);\n  initial begin\n    for (i = 0; i < 8; i = i + 1) begin {a, b, ci} = i; #10; if ({c1, s1} !== {c2, s2}) begin errors = errors + 1; $display(\"ERROR %0d\", i); end end\n    if (errors == 0) $display(\"PASS\"); else $display(\"FAIL %0d\", errors);\n    $finish;\n  end\nendmodule\n");
    w("fa.xdc", "set_property -dict {PACKAGE_PIN J15 IOSTANDARD LVCMOS33} [get_ports a]\n");
    w("similera.proj", "format=1\nname=fa\npart=xc7a100tcsg324-1\ntop=fa\nsim_top=tb_fa\nconstraints=fa.xdc\n");
    let r = simnet::run(&d, &tools, &Opts::default(), None, &mut |_: &str| {}).unwrap();
    assert!(r.exit == 0 && r.dut == "fa" && r.compare.as_ref().unwrap().ok(), "{} {:?} {:?}", r.dut, r.msgs, r.compare);
    // a faulty netlist: the testbench's own ERROR lines are a failure
    let t = std::fs::read_to_string(&r.mapped).unwrap();
    let cell = simnet::lut_cells(&t).into_iter().next().expect("a LUT in the netlist");
    std::fs::write(d.join("build").join("bad.v"), simnet::invert_lut_init(&t, &cell).unwrap()).unwrap();
    let r = simnet::run(&d, &tools, &Opts { mapped_override: Some(d.join("build").join("bad.v")), ..Default::default() }, None, &mut |_: &str| {}).unwrap();
    assert!(r.exit == 1 && r.msgs.iter().any(|m| m.text.contains("with FAIL or ERROR, in the RTL run 0")), "{:?}", r.msgs);
    let _ = std::fs::remove_dir_all(&d);
}

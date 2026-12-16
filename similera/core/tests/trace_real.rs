// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-01: debug backwards on the MINI-CPU simulation (Icarus and Yosys of the bundle): a register, a case item, a continuous assignment that only
// connects bits, a reset, a ternary, an input and a signal of the testbench. Runs only when SIMILERA_BUNDLE points at a bundle; otherwise it
// prints `skipped` and passes vacuously.
use similera_core::project::{self, Kind, Project};
use similera_core::trace::{self, End};
use std::path::Path;

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("oss").join("bin").join("yosys.exe").exists()) }
fn copy_dir(src: &Path, dst: &Path) { std::fs::create_dir_all(dst).unwrap(); for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } } }

#[test]
fn mini_cpu_signals_are_traced_one_step_back() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let base = std::env::temp_dir().join(format!("similera-trace-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("mini-cpu");
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu"), &dir);
    assert_eq!(similera_core::cli::run(vec!["simulate".into(), dir.display().to_string(), "--bundle".into(), b.clone()]), 0, "Run Simulation");
    let vcd_path = [dir.join("build"), dir.clone()].iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path()).find(|p| p.extension().map_or(false, |x| x == "vcd")).expect("a VCD");
    let vcd = similera_core::vcd::parse(&std::fs::read_to_string(&vcd_path).unwrap()).unwrap();
    let p = Project::load(&dir).unwrap();
    let designs: Vec<(String, String)> = p.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| (d.name.clone(), d.text.clone())).collect();
    let all: Vec<&str> = p.docs.iter().map(|d| d.text.as_str()).collect();
    let mods: Vec<String> = designs.iter().flat_map(|d| project::module_names(&d.1)).collect();
    let ds = trace::duts(&all, &mods, "tb_mini_cpu");
    assert_eq!(ds, vec![("tb_mini_cpu.dut".to_string(), "mini_cpu".to_string())]);
    let tools = similera_core::bundle::Tools::from_bundle(Path::new(&b));
    let dn = trace::load(&dir, &tools, "mini_cpu", None, &mut |_| {}).unwrap();
    let tb_text = std::fs::read_to_string(dir.join("tb_mini_cpu.sv")).ok();
    let cx = trace::Ctx::new(&dn, &vcd, "tb_mini_cpu.dut", &designs, Some("tb_mini_cpu.sv".into())).with_tb_text(tb_text);
    let var = |path: &str| vcd.vars.iter().position(|v| format!("{}.{}", v.scope, v.name) == path).unwrap_or_else(|| panic!("{path} not in the VCD"));
    let at = |path: &str, t: f64| { let s = trace::why(&cx, var(path), t); eprintln!("{}", trace::describe(&cx, &s).join("\n")); s };
    let labels = |s: &trace::Step| s.inputs.iter().map(|i| i.label.clone()).collect::<Vec<_>>();

    // a register loaded from the ALU: the always block, the decisions (each if once), line 46, the input alu_y can be traced further
    let s = at("tb_mini_cpu.dut.acc", 1400.0);
    assert_eq!(s.register, Some(("mini_cpu.sv".to_string(), 39)));
    assert_eq!((s.end.clone(), s.file.as_str(), s.line), (End::Statement, "mini_cpu.sv", 46));
    assert_eq!(labels(&s), vec!["alu_y"]);
    assert!(s.inputs[0].var.is_some());
    assert_eq!(s.decisions.iter().filter(|d| d.line == 40).count(), 1, "if (rst) once");
    assert!(s.decisions.iter().any(|d| d.line == 46 && d.outcome == "true"));

    // the ALU: a case item; somewhere in the run an ADD (line 12) with the inputs acc and b_val
    let s = at("tb_mini_cpu.dut.alu_y", 1400.0);
    assert_eq!((s.file.as_str(), s.line), ("mini_alu.sv", 14));
    assert_eq!(labels(&s), vec!["b_val"]);
    let y = var("tb_mini_cpu.dut.alu_y");
    let ns = |u: u64| u as f64 * vcd.ps_per_unit / 1000.0;
    let add = vcd.ch[y].iter().map(|c| trace::why(&cx, y, ns(c.0))).find(|s| s.line == 12).expect("an ADD in the run");
    assert_eq!(add.file, "mini_alu.sv");
    assert_eq!(labels(&add), vec!["acc", "b_val"]);
    assert!(add.decisions.iter().any(|d| d.outcome.contains("alu_op = 0")), "{:?}", add.decisions);

    // a state register in another module, and the case behind its next state (the case statement's own multiplexer is not a decision)
    let s = at("tb_mini_cpu.dut.u_ctrl.state", 1400.0);
    assert_eq!(s.register, Some(("mini_ctrl.sv".to_string(), 27)));
    assert_eq!(s.line, 29);
    assert_eq!(labels(&s), vec!["u_ctrl.next"]);
    let s = at("tb_mini_cpu.dut.u_ctrl.next", 1400.0);
    assert_eq!((s.file.as_str(), s.line), ("mini_ctrl.sv", 37));
    assert!(!s.decisions.iter().any(|d| d.text.starts_with("case")), "{:?}", s.decisions);

    // a continuous assignment that only connects bits
    let s = at("tb_mini_cpu.dut.imm_zx", 1400.0);
    assert_eq!(s.line, 33);
    assert!(labels(&s)[0].contains("ir[3:0]"), "{:?}", labels(&s));

    // the reset branch, and a ternary (two conditions on one line, both kept)
    let s = at("tb_mini_cpu.dut.acc", 20.0);
    assert_eq!(s.line, 41);
    assert!(s.decisions.iter().any(|d| d.line == 40 && d.outcome == "true"));
    let s = at("tb_mini_cpu.dut.b_val", 1400.0);
    assert_eq!(s.line, 35);
    assert_eq!(labels(&s), vec!["mdr"]);
    assert_eq!(s.decisions.len(), 2);

    // the testbench's wire on an output of the design (`.acc(acc)`) is traced into the design; its wire on an input (rst) is the testbench's
    let s = at("tb_mini_cpu.acc", 1400.0);
    assert_eq!((s.end.clone(), s.file.as_str(), s.line), (End::Statement, "mini_cpu.sv", 46));
    assert!(s.notes.iter().any(|n| n.contains("connected to the output `acc`")), "{:?}", s.notes);
    assert_eq!(at("tb_mini_cpu.rst", 40.0).end, End::Testbench);

    // what the testbench sets
    assert_eq!(at("tb_mini_cpu.dut.rst", 40.0).end, End::Testbench);
    let s = at("tb_mini_cpu.cycles", 1400.0);
    assert_eq!((s.end, s.file.as_str()), (End::Testbench, "tb_mini_cpu.sv"));
    let _ = std::fs::remove_dir_all(&base);
}

/// Plain Verilog (read_verilog keeps the hierarchy; `flatten` makes it flat): the else branch of a one-line if, the case items (read_verilog
/// marks their comparisons at the end of the previous item) and the default.
#[test]
fn a_plain_verilog_design_is_traced_too() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let dir = std::env::temp_dir().join(format!("similera-trace-vlog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let w = |n: &str, t: &str| std::fs::write(dir.join(n), t).unwrap();
    w("similera.proj", "format=1\nname=n01-vlog\ntop=top\npart=xc7a100tcsg324-1\nsim_top=tb_top\n");
    w("alu.v", "module alu (input wire [1:0] op, input wire [3:0] a, input wire [3:0] b, output reg [3:0] y);\n  always @(*) begin\n    case (op)\n      2'd0: y = a + b;\n      2'd1: y = a - b;\n      default: y = a;\n    endcase\n  end\nendmodule\n");
    w("top.v", "module top (input wire clk, input wire rst, input wire [1:0] op, output reg [3:0] acc);\n  wire [3:0] y;\n  alu u_alu (.op(op), .a(acc), .b(4'd3), .y(y));\n  always @(posedge clk) begin\n    if (rst) acc <= 4'd0;\n    else acc <= y;\n  end\nendmodule\n");
    w("tb_top.v", "`timescale 1ns/1ps\nmodule tb_top;\n  reg clk = 0, rst = 1; reg [1:0] op = 0; wire [3:0] acc;\n  top dut (.clk(clk), .rst(rst), .op(op), .acc(acc));\n  always #5 clk = ~clk;\n  initial begin\n    $dumpfile(\"tb_top.vcd\"); $dumpvars(0, tb_top);\n    #12 rst = 0;\n    #20 op = 1;\n    #20 op = 2;\n    #20 $finish;\n  end\nendmodule\n");
    assert_eq!(similera_core::cli::run(vec!["simulate".into(), dir.display().to_string(), "--bundle".into(), b.clone()]), 0, "Run Simulation");
    let vcd_path = [dir.join("build"), dir.clone()].iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path()).find(|p| p.extension().map_or(false, |x| x == "vcd")).expect("a VCD");
    let vcd = similera_core::vcd::parse(&std::fs::read_to_string(&vcd_path).unwrap()).unwrap();
    let p = Project::load(&dir).unwrap();
    let designs: Vec<(String, String)> = p.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| (d.name.clone(), d.text.clone())).collect();
    let tools = similera_core::bundle::Tools::from_bundle(Path::new(&b));
    let dn = trace::load(&dir, &tools, "top", None, &mut |_| {}).unwrap();
    let cx = trace::Ctx::new(&dn, &vcd, "tb_top.dut", &designs, Some("tb_top.v".into()));
    let var = |path: &str| vcd.vars.iter().position(|v| format!("{}.{}", v.scope, v.name) == path).unwrap();
    let at = |path: &str, t: f64| { let s = trace::why(&cx, var(path), t); eprintln!("{}", trace::describe(&cx, &s).join("\n")); s };
    let s = at("tb_top.dut.acc", 30.0);
    assert_eq!((s.file.as_str(), s.line), ("top.v", 6), "else acc <= y");
    assert_eq!(s.inputs[0].label, "y");
    let s = at("tb_top.dut.acc", 5.0);
    assert_eq!(s.line, 5, "if (rst) acc <= 4'd0");
    for (t, item) in [(30.0, 4), (50.0, 5), (70.0, 6)] {
        let s = at("tb_top.dut.u_alu.y", t);
        assert_eq!((s.file.as_str(), s.line), ("alu.v", item));
        assert_eq!(s.decisions.last().map(|d| d.line), Some(item), "{:?}", s.decisions);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

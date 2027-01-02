//! The design check on the compiled file of one small design (Icarus 14, names shortened), and on damaged copies of it. The comparison with the
//! JavaScript of SIMILERA Web over thousands of designs runs outside the test suite, with the program `fastsim-check`.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use similera_fastsim::accept::accept;

/// `n` counts on clk with an asynchronous reset; a loop turns `sw` round into `r`; `led` takes `r` on n[3], in a loop with the same `integer i`.
const VVP: &str = r#":vpi_time_precision - 12;
S_0000000000a00000 .scope module, "tb_wrap" "tb_wrap" 3 2;
v0000000000a00010_0 .var "clk", 0 0;
v0000000000a00020_0 .net "led", 3 0, v0000000000a00030_0;  1 drivers
v0000000000a00040_0 .var "rst_n", 0 0;
v0000000000a00050_0 .var "sw", 3 0;
S_0000000000a00060 .scope module, "dut" "top" 3 7, 4 1 0, S_0000000000a00000;
    .port_info 0 /INPUT 1 "clk";
    .port_info 1 /INPUT 1 "rst_n";
    .port_info 2 /INPUT 4 "sw";
    .port_info 3 /OUTPUT 4 "led";
v0000000000a00070_0 .net *"_ivl_7", 0 0, L_0000000000a00080;  1 drivers
v0000000000a00090_0 .net "clk", 0 0, v0000000000a00010_0;  1 drivers
v0000000000a000a0_0 .var/i "i", 31 0;
v0000000000a00030_0 .var "led", 3 0;
v0000000000a000b0_0 .var "n", 3 0;
v0000000000a000c0_0 .var "r", 3 0;
v0000000000a000d0_0 .net "rst_n", 0 0, v0000000000a00040_0;  1 drivers
v0000000000a000e0_0 .net "sw", 3 0, v0000000000a00050_0;  1 drivers
E_0000000000a000f0 .event posedge, L_0000000000a00080;
E_0000000000a00100 .event anyedge, v0000000000a000e0_0;
E_0000000000a00110/0 .event negedge, v0000000000a000d0_0;
E_0000000000a00110/1 .event posedge, v0000000000a00090_0;
E_0000000000a00110 .event/or E_0000000000a00110/0, E_0000000000a00110/1;
L_0000000000a00080 .part v0000000000a000b0_0, 3, 1;
    .scope S_0000000000a00060;
T_0 ;
    %pushi/vec4 0, 0, 4;
    %store/vec4 v0000000000a00030_0, 0, 4;
    %pushi/vec4 0, 0, 4;
    %store/vec4 v0000000000a000b0_0, 0, 4;
    %end;
    .thread T_0, $init;
    .scope S_0000000000a00060;
T_1 ;
    %wait E_0000000000a00110;
    %load/vec4 v0000000000a000d0_0;
    %nor/r;
    %flag_set/vec4 8;
    %jmp/0xz  T_1.0, 8;
    %pushi/vec4 0, 0, 4;
    %assign/vec4 v0000000000a000b0_0, 0;
    %jmp T_1.1;
T_1.0 ;
    %load/vec4 v0000000000a000b0_0;
    %addi 1, 0, 4;
    %assign/vec4 v0000000000a000b0_0, 0;
T_1.1 ;
    %jmp T_1;
    .thread T_1;
    .scope S_0000000000a00060;
T_2 ;
    %wait E_0000000000a00100;
    %pushi/vec4 0, 0, 32;
    %store/vec4 v0000000000a000a0_0, 0, 32;
T_2.0 ; Top of for-loop
    %load/vec4 v0000000000a000a0_0;
    %cmpi/s 4, 0, 32;
	  %jmp/0xz T_2.1, 5;
    %load/vec4 v0000000000a000e0_0;
    %pushi/vec4 3, 0, 32;
    %load/vec4 v0000000000a000a0_0;
    %sub;
    %part/s 1;
    %ix/getv/s 4, v0000000000a000a0_0;
    %store/vec4 v0000000000a000c0_0, 4, 1;
T_2.2 ; for-loop step statement
    %load/vec4 v0000000000a000a0_0;
    %addi 1, 0, 32;
    %store/vec4 v0000000000a000a0_0, 0, 32;
    %jmp T_2.0;
T_2.1 ; for-loop exit label
    %jmp T_2;
    .thread T_2, $push;
    .scope S_0000000000a00060;
T_3 ;
    %wait E_0000000000a000f0;
    %pushi/vec4 0, 0, 32;
    %store/vec4 v0000000000a000a0_0, 0, 32;
T_3.0 ; Top of for-loop
    %load/vec4 v0000000000a000a0_0;
    %cmpi/s 4, 0, 32;
	  %jmp/0xz T_3.1, 5;
    %load/vec4 v0000000000a000c0_0;
    %load/vec4 v0000000000a000a0_0;
    %part/s 1;
    %ix/load 5, 0, 0;
    %ix/getv/s 4, v0000000000a000a0_0;
    %assign/vec4/off/d v0000000000a00030_0, 4, 5;
T_3.2 ; for-loop step statement
    %load/vec4 v0000000000a000a0_0;
    %addi 1, 0, 32;
    %store/vec4 v0000000000a000a0_0, 0, 32;
    %jmp T_3.0;
T_3.1 ; for-loop exit label
    %jmp T_3;
    .thread T_3;
    .scope S_0000000000a00000;
T_4 ;
    %pushi/vec4 0, 0, 1;
    %store/vec4 v0000000000a00010_0, 0, 1;
    %pushi/vec4 0, 0, 1;
    %store/vec4 v0000000000a00040_0, 0, 1;
    %pushi/vec4 0, 0, 4;
    %store/vec4 v0000000000a00050_0, 0, 4;
    %end;
    .thread T_4, $init;
"#;
fn changed(a: &str, b: &str) -> String { assert!(VVP.contains(a), "{a}"); VVP.replace(a, b) }

#[test]
fn a_small_design_is_accepted() {
    let a = accept(VVP, "dut", "clk");
    assert!(a.ok && a.reasons.is_empty() && a.x_init.is_empty() && a.x_run.is_empty() && a.computed.is_empty() && !a.clk_read, "{a:?}");
    assert_eq!(a.shared, [("top".to_string(), "i".to_string())]);
    assert_eq!(a.state, ["led", "n"]);
    assert_eq!(a.clocks, ["in:rst_n", "in:clk", "v0000000000a000b0"]);
}

#[test]
fn the_names_of_the_browser_build_give_the_same_answer() {
    let web = regex::Regex::new("([vLES]_?)0000000000([0-9a-f]{6})").unwrap().replace_all(VVP, "${1}0x$2").into_owned();
    assert!(web.contains("S_0xa") && web != VVP); assert_eq!(accept(&web, "dut", "clk"), accept(VVP, "dut", "clk"));
    assert_eq!(accept(&VVP.replace('\n', "\r\n"), "dut", "clk"), accept(VVP, "dut", "clk"));
}

#[test]
fn reasons_to_refuse() {
    let why = |vvp: String| accept(&vvp, "dut", "clk").reasons;
    assert_eq!(accept(VVP, "other", "clk").reasons, ["design not found in the compiled file"]);
    assert_eq!(why(changed("/INPUT 4", "/INOUT 4")), ["an inout port"]);
    assert_eq!(why(changed(".event posedge, L_", ".event edge, L_")), ["a clock on both edges"]);
    assert_eq!(why(changed("%assign/vec4/off/d", "%force/vec4")), ["a statement the check does not know (%force/vec4)"]);
    // the loops stop at 3: the last bit of `r` keeps its value, which is safe with inputs straight from ports, but starts unknown
    let a = accept(&changed("%cmpi/s 4, 0, 32", "%cmpi/s 3, 0, 32"), "dut", "clk"); assert!(a.ok && a.x_init == ["`r` has no starting value"], "{a:?}");
    // a <= #n of 5 ns
    assert_eq!(why(changed("%ix/load 5, 0, 0", "%ix/load 5, 5000, 0")), ["a long or computed delay inside an assignment (<= #n)"]);
}

#[test]
fn damaged_files_never_stop_the_program() {
    for t in ["", "x", "\n\n", "    .port_info 0 /INPUT 1 \"clk\";", "S_0 .scope module, \"dut\" \"top\" 3 7;", "T_0 ;\n    %load/vec4 ;\n    .thread T_0;"] { let _ = accept(t, "dut", "clk"); }
    let lines: Vec<String> = VVP.lines().map(String::from).collect();
    for i in 0..lines.len() {
        let mut l = lines.clone(); let cut = l.remove(i); let _ = accept(&l.join("\n"), "dut", "clk");
        for part in [&cut[..cut.len() / 2], cut.split(',').next().unwrap_or("")] { l.insert(i, format!("{part};")); let _ = accept(&l.join("\n"), "dut", "clk"); l.remove(i); }
    }
}

/// Loops with `!=` (data/loops_ne.vvp): `%cmpi/ne` sets flag 4 to "not equal". Read the other way round, the body looked as if it never ran, so a value
/// read before it is set was not seen, and a memory filled in the loop looked empty (found 2027-01-01, in the JavaScript too).
#[test]
fn a_loop_with_not_equal_is_followed_to_its_end() {
    let v = include_str!("data/loops_ne.vvp"); let a = |d: &str| accept(v, d, "clk");
    let (ok, late, mem) = (a("d_ok"), a("d_late"), a("d_mem"));
    assert!(ok.ok && ok.x_run.is_empty(), "{ok:?}"); assert!(mem.ok && mem.x_init.is_empty() && mem.x_run.is_empty(), "{mem:?}");
    assert!(!late.ok || !late.x_run.is_empty(), "{late:?}");
}

/// `always @*` that reads nothing, or only its own result, never runs in Verilog (Icarus: x), but synthesis gives its value (found 2027-01-01).
#[test]
fn a_block_that_never_runs_is_refused() {
    let v = include_str!("data/blocks_never.vvp"); let a = |d: &str| accept(v, d, "clk");
    for d in ["d_own", "d_none"] { let r = a(d); assert!(!r.ok && r.reasons.iter().any(|x| x.contains("never runs")), "{d}: {r:?}"); }
    let r = a("d_sv"); assert!(!r.reasons.iter().any(|x| x.contains("never runs")), "always_comb runs once: {r:?}");
}

/// `default: next = 3'bxxx` of a state machine (data/fsm.v): accepted only when the state cannot get a value that leads there.
#[test]
fn an_x_that_no_state_reaches_is_accepted() {
    let v = include_str!("data/fsm.vvp");
    for (d, never) in [("d_moore", true), ("d_one", true), ("d_count", true), ("d_over", false), ("d_miss", false), ("d_input", false), ("d_start", false), ("d_task", false)] {
        let a = accept(v, d, "clk"); assert!(a.ok && a.x_run.is_empty() == never, "{d}: {a:?}");
    }
}

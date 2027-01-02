//! The reader of the generated live testbench, and the ports of the design.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use similera_fastsim::testbench::{comb, ports_of, read_monitor, read_testbench, Dir};

const TB: &str = r#"`timescale 1ns/1ps
module similera_board_tb;
  reg clk = 1'b0;
  reg [3:0] sw = 4'b0010;
  wire [7:0] led;
  led6 #(.W(14)) dut (.clk(clk), .sw(sw), .led(led));
  always #18.519 clk = ~clk;
  reg similera_live_t = 1'b0;
  integer similera_fd, similera_n, similera_seq, similera_seq2, similera_last = -1;
  integer similera_v0;
  integer similera_v1;
  initial forever begin
    #200000;
    similera_live_t = ~similera_live_t;
    similera_fd = $fopen("/p/build/board_live.txt", "r");
    if (similera_fd != 0) begin
      similera_n = $fscanf(similera_fd, "%d %d %d %d", similera_seq, similera_v0, similera_v1, similera_seq2);
      $fclose(similera_fd);
      if (similera_n == 4 && similera_seq == similera_seq2 && similera_seq != similera_last) begin
        similera_last = similera_seq;
        sw[0] = similera_v0;
        sw[1] = similera_v1;
      end
    end
    $dumpflush;
  end
  initial begin
    $dumpfile("board.vcd");
    $dumpvars(0, similera_board_tb.sw, similera_board_tb.led, similera_board_tb.similera_live_t);
  end
endmodule
"#;

#[test]
fn a_live_testbench() {
    let t = read_testbench(TB).unwrap();
    assert_eq!((t.top.as_str(), t.params.as_str(), t.clk.as_str(), t.half_ns, t.poll_ns), ("led6", ".W(14)", "clk", 18.519, 200000.0));
    assert_eq!((t.ctl.as_str(), t.vcd.as_str()), ("/p/build/board_live.txt", "board.vcd"));
    assert_eq!(t.fields, [("sw".to_string(), 0), ("sw".to_string(), 1)]); assert_eq!(t.init[1], ("sw".to_string(), vec![false, true, false, false]));
    assert_eq!(t.dump, ["sw", "led"]); assert_eq!((t.width_of("led"), t.width_of("clk"), t.width_of("none")), (8, 1, 1)); assert_eq!(t.wires, ["led"]); assert!(t.monitor.is_none());
    assert_eq!(read_testbench(&TB.replace('\n', "\r\n")), Ok(t));
}

#[test]
fn reasons_for_icarus() {
    let why = |a: &str, b: &str| { assert!(TB.contains(a)); read_testbench(&TB.replace(a, b)).unwrap_err() };
    assert_eq!(why("  always #18.519 clk = ~clk;\n", ""), "the design has no board clock");
    assert_eq!(why("    #200000;\n", ""), "the testbench is not a live one");
    assert_eq!(why("$dumpflush;", "$dumpflush; similera_ffd = 1;"), "a signal is held with Force, which Icarus does");
    assert_eq!(why("$dumpflush;", "similera_uart u0();"), "the board parts of this design are simulated by Icarus only");
    assert_eq!(why("(0, similera_board_tb.sw", "(0, other.sw"), "the testbench records other.sw");
    assert_eq!(why("sw[1] = similera_v1", "key = similera_v1"), "the input key is not a plain input");
}

#[test]
fn a_vga_monitor() {
    let t = "  similera_vga #(.DIR(\"d/v\")) m0 (.rgb({r[3], r[2], r[1], r[0], g[3], g[2], g[1], g[0], b[3], b[2], 1'b0, 1'b0}), .hs(h), .vs(v));\nmodule similera_vga #(parameter DIR = \"\") (input x);\n  pick(1, 640, 480, 800, 144, 525, 35, 31.469);\n  if (khz > (1.0 - 0.02) * f && khz < (1.0 + 0.02) * f && (vframes < 2 || vt == vtt)) x;\nendmodule\nend\n";
    let m = read_monitor(t).unwrap(); assert_eq!((m.dir.as_str(), m.hs.as_str(), m.vs.as_str(), m.tol, m.rest.as_str()), ("d/v", "h", "v", 0.02, "end\n"));
    assert_eq!((m.rgb.len(), m.rgb[0].as_deref(), m.rgb[11].as_deref()), (12, Some("r[3]"), None)); assert_eq!(m.modes, [[1.0, 640.0, 480.0, 800.0, 144.0, 525.0, 35.0, 31.469]]);
    assert!(read_monitor(&t.replace("1.0 + 0.02", "1.0 + 0.03")).is_none() && read_monitor("").is_none());
}

#[test]
fn ports_and_comb() {
    let p = ports_of("S_1 .scope module, \"dut\" \"t\" 1 1;\n .timescale 0 0;\n    .port_info 0 /INPUT 1 \"clk\";\n    .port_info 1 /OUTPUT 8 \"led\";\nv0 .net \"clk\";\n    .port_info 0 /INOUT 1 \"no\";\n").unwrap();
    assert_eq!(p.iter().map(|q| (q.dir, q.width, q.name.as_str())).collect::<Vec<_>>(), [(Dir::Input, 1, "clk"), (Dir::Output, 8, "led")]);
    assert_eq!(ports_of("").unwrap_err(), "the design is not found in the compiled file");
    assert_eq!(comb("always @* a; always@( * )b; always @(c) d;"), "always_comb a; always_combb; always @(c) d;");
}

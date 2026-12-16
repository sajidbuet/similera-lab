`timescale 1ns/1ps
// tb_mini_cpu_ports.sv -- netlist-safe variant of tb_mini_cpu.sv: it uses the PORTS of mini_cpu only (no hierarchical reference into the RTL), so the same
// file runs against the RTL and against the mapped netlist written by Yosys (block GS-14, simulate-netlist). 30 checks (tb_mini_cpu.sv has 32: the two checks of
// dut.u_ram.mem[0] and dut.u_ram.mem[1], and the same term in the last check, need the RTL memory and are not repeated here). Writes tb_mini_cpu_ports.vcd (or +vcd=<file>).
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Phase 1: ce = 1 (full speed). Checks the OUT sequence 5, 9, 12, 14, 15, 15, the exact cycle count to HLT (47 instructions x 3 cycles),
//          the memory contents, that the halted machine stays put, and that a reset in the middle of the run restarts the program.
// Phase 2: the same program with a pseudo-random clock enable (the result must not depend on ce).
module tb_mini_cpu_ports;
    logic clk = 1'b0;
    logic rst = 1'b1;
    logic ce  = 1'b1;
    wire [7:0] out_reg, acc;
    wire [3:0] pc;
    wire [1:0] state;
    wire       halted, zero_flag, out_strobe;

    mini_cpu dut (.clk(clk), .rst(rst), .ce(ce), .out_reg(out_reg), .pc(pc), .acc(acc), .state(state),
                  .halted(halted), .zero_flag(zero_flag), .out_strobe(out_strobe));

    always #5 clk = ~clk;

    int checks = 0, errors = 0;
    task automatic check(input bit ok, input string what);
        checks++;
        if (!ok) begin errors++; $display("ERROR: %s (t=%0t)", what, $time); end
    endtask

    localparam logic [7:0] EXPECT [6] = '{8'd5, 8'd9, 8'd12, 8'd14, 8'd15, 8'd15};
    int out_idx = 0;
    logic strobe_q = 1'b0;
    int cycles = 0;            // enabled cycles since reset was released

    always @(posedge clk) begin
        strobe_q <= out_strobe;
        if (!rst && ce && !halted) cycles <= cycles + 1;
        if (rst) cycles <= 0;
    end

    // every OUT instruction is checked one half cycle after it happened
    always @(negedge clk) if (strobe_q) begin
        if (out_idx < 6) check(out_reg === EXPECT[out_idx], $sformatf("OUT #%0d: out_reg=%0d expected %0d", out_idx, out_reg, EXPECT[out_idx]));
        else check(1'b0, "more OUT instructions than expected");
        out_idx++;
    end

    task automatic run_until_halt(input int limit);
        int n; n = 0;
        while (!halted && n < limit) begin @(posedge clk); n++; end
    endtask

    int seed_lfsr = 32'hACE1_2345;

    initial begin : main
        string vcdname;
        if (!$value$plusargs("vcd=%s", vcdname)) vcdname = "tb_mini_cpu_ports.vcd";
        $dumpfile(vcdname);
        $dumpvars(0, tb_mini_cpu_ports);

        // reset behaviour
        repeat (3) @(posedge clk);
        check(state === 2'd0 && pc === 4'd0 && out_reg === 8'd0 && !halted, "state after reset: fetch, pc 0, out 0");
        @(negedge clk); rst = 1'b0;

        // phase 1: full speed
        run_until_halt(400);
        check(halted, "halts within 400 cycles");
        check(cycles == 141, $sformatf("cycles to halt = %0d, expected 141 (47 instructions x 3)", cycles));
        check(out_idx == 6, $sformatf("number of OUT instructions = %0d, expected 6", out_idx));
        check(acc === 8'd15 && out_reg === 8'd15, "final acc and out_reg are 15");
        // (ports only) the check of ram[1] of tb_mini_cpu.sv is not repeated: it needs a hierarchical reference into the RTL memory
        // (ports only) the check of ram[0] of tb_mini_cpu.sv is not repeated for the same reason
        check(zero_flag === 1'b0, "zero flag clear: the last flag-setting instruction was LDA of the sum 15");
        begin : hold
            logic [3:0] pc0; pc0 = pc;
            repeat (20) @(posedge clk);
            check(halted && pc === pc0 && out_reg === 8'd15, "halted machine holds its state");
        end

        // reset in the middle of a second run
        @(negedge clk); rst = 1'b1; @(negedge clk); @(negedge clk); rst = 1'b0;
        out_idx = 0;
        repeat (30) @(posedge clk);
        check(!halted && out_idx > 0 && out_idx < 6, "second run in progress");
        @(negedge clk); rst = 1'b1; @(negedge clk); @(negedge clk);
        check(state === 2'd0 && pc === 4'd0 && out_reg === 8'd0 && !halted, "reset in the middle of a run restarts the machine");
        rst = 1'b0; out_idx = 0;
        run_until_halt(400);
        check(halted && out_idx == 6 && acc === 8'd15, "run after the mid-run reset completes with the same results");

        // phase 2: pseudo-random clock enable
        @(negedge clk); rst = 1'b1; @(negedge clk); @(negedge clk); rst = 1'b0; out_idx = 0;
        begin : slow
            int n; n = 0;
            while (!halted && n < 4000) begin
                @(negedge clk);
                seed_lfsr = {seed_lfsr[30:0], seed_lfsr[31] ^ seed_lfsr[21] ^ seed_lfsr[1] ^ seed_lfsr[0]};
                ce = seed_lfsr[3] | seed_lfsr[7];
                n++;
            end
            ce = 1'b1;
        end
        repeat (4) @(posedge clk);
        check(halted && out_idx == 6 && acc === 8'd15, "result does not depend on the clock-enable pattern");

        if (errors == 0) $display("TB RESULT: PASS (%0d checks)", checks);
        else $display("TB RESULT: FAIL (%0d of %0d checks failed)", errors, checks);
        $finish;
    end

    initial begin #2_000_000; $display("TB RESULT: FAIL (timeout)"); $finish; end
endmodule

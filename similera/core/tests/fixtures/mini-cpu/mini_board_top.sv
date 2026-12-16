// mini_board_top.sv -- Nexys A7 top level for MINI-CPU.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//   cpu_resetn (button, low = reset)      sw[0] = fast      sw[1] = manual step (press btnc)      neither = slow, about 6 instructions per second
//   led[7:0]  output register      led[11:8]  program counter      led[12]  halted      led[13]  zero flag      led[15:14]  state (0 fetch, 1 decode, 2 exec, 3 halt)
module mini_board_top #(
    parameter int SLOW_BITS = 22,
    parameter int DEBOUNCE_CYCLES = 1_000_000
) (
    input  logic        clk,
    input  logic        cpu_resetn,
    input  logic [1:0]  sw,
    input  logic        btnc,
    output logic [15:0] led
);
    logic rstn_s, fast_s, manual_s, btn_s, btn_clean, btn_press, ce, rst;
    logic [7:0] out_reg, acc;
    logic [3:0] pc;
    logic [1:0] state;
    logic halted, zero_flag, out_strobe;

    mini_sync #(.RESET_VALUE(1'b0)) u_s_rst (.clk(clk), .d(cpu_resetn), .q(rstn_s));
    mini_sync u_s_fast   (.clk(clk), .d(sw[0]), .q(fast_s));
    mini_sync u_s_manual (.clk(clk), .d(sw[1]), .q(manual_s));
    mini_sync u_s_btn    (.clk(clk), .d(btnc),  .q(btn_s));

    mini_debounce #(.CYCLES(DEBOUNCE_CYCLES)) u_deb (.clk(clk), .d(btn_s), .clean(btn_clean), .press(btn_press));
    mini_ce_gen   #(.SLOW_BITS(SLOW_BITS)) u_ce (.clk(clk), .fast(fast_s), .manual(manual_s), .step(btn_press), .ce(ce));

    assign rst = ~rstn_s;

    mini_cpu u_cpu (
        .clk(clk), .rst(rst), .ce(ce),
        .out_reg(out_reg), .pc(pc), .acc(acc), .state(state), .halted(halted), .zero_flag(zero_flag), .out_strobe(out_strobe)
    );

    assign led = {state, zero_flag, halted, pc, out_reg};
endmodule

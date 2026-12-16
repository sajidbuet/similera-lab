// mini_ce_gen.sv -- clock-enable generator: one clock (100 MHz), several speeds. The CPU is never clocked by a divided clock.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//   manual = 1 : one enable pulse per button press (`step`)
//   fast   = 1 : enable every cycle (full speed, 100 MHz)
//   otherwise  : slow, one enable every 2**SLOW_BITS cycles
module mini_ce_gen #(parameter int SLOW_BITS = 22) (
    input  logic clk,
    input  logic fast,
    input  logic manual,
    input  logic step,
    output logic ce
);
    logic [SLOW_BITS-1:0] cnt = '0;
    initial ce = 1'b0;

    always_ff @(posedge clk) begin
        cnt <= cnt + 1'b1;
        ce  <= manual ? step : (fast ? 1'b1 : (&cnt));
    end
endmodule

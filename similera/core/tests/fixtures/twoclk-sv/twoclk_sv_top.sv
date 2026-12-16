// twoclk_sv_top.sv -- N-07 fixture: a SystemVerilog top that uses an MMCM through the Verilog wrapper clkgen.v.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module twoclk_sv_top (input logic clk, input logic [1:0] sw, output logic [15:0] led);
    logic clk50, locked;
    clkgen u_cg (.clk(clk), .clk50(clk50), .locked(locked));
    logic [31:0] a = '0, b = '0;
    always_ff @(posedge clk)   a <= a + {30'd0, sw};
    always_ff @(posedge clk50) b <= b + 32'd1;
    assign led = {a[31:24], b[7:0] & {8{locked}}};
endmodule

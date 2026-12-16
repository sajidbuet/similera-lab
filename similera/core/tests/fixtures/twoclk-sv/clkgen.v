// clkgen.v -- N-07 fixture: the clocking primitives of twoclk-sv in a Verilog wrapper (read_slang cannot take a primitive with real-valued
// parameters such as MMCME2_ADV's CLKIN1_PERIOD; the flow reads a .v file that instantiates primitives with read_verilog first).
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module clkgen (input clk, output clk50, output locked);
    wire fb, c0u;
    MMCME2_ADV #(.CLKIN1_PERIOD(10.0), .CLKFBOUT_MULT_F(10.0), .CLKOUT0_DIVIDE_F(20.0), .DIVCLK_DIVIDE(1)) u_mmcm (
        .CLKIN1(clk), .CLKIN2(1'b0), .CLKINSEL(1'b1), .CLKFBIN(fb), .CLKFBOUT(fb), .CLKOUT0(c0u), .LOCKED(locked),
        .PWRDWN(1'b0), .RST(1'b0), .DADDR(7'd0), .DCLK(1'b0), .DEN(1'b0), .DI(16'd0), .DWE(1'b0), .PSCLK(1'b0), .PSEN(1'b0), .PSINCDEC(1'b0));
    BUFG u_bg (.I(c0u), .O(clk50));
endmodule

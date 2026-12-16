// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Board-simulation fixture (report 67 section 3.9): two STARTUPE2 instances; the device has one, so the board simulation refuses the design.
module qspi_two_startup (input wire CLK100MHZ, output reg QSPI_CSN = 1'b1, inout wire [3:0] QSPI_DQ, output reg [15:0] LED = 16'h0000);
  reg sck = 1'b0;
  assign QSPI_DQ = 4'bzzzz;
  always @(posedge CLK100MHZ) begin sck <= ~sck; LED <= {12'd0, QSPI_DQ}; end
  STARTUPE2 a (.CLK(1'b0), .GSR(1'b0), .GTS(1'b0), .KEYCLEARB(1'b1), .PACK(1'b0), .USRCCLKO(sck), .USRCCLKTS(1'b0), .USRDONEO(1'b1), .USRDONETS(1'b1));
  STARTUPE2 b (.CLK(1'b0), .GSR(1'b0), .GTS(1'b0), .KEYCLEARB(1'b1), .PACK(1'b0), .USRCCLKO(sck), .USRCCLKTS(1'b0), .USRDONEO(1'b1), .USRDONETS(1'b1));
endmodule

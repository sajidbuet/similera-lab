// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Board-simulation fixture (report 67 section 3.9): ports on the Quad-SPI flash's lines but no STARTUPE2, so the flash gets no clock on the
// board (SCK is CCLK). The part is not bound; the map has a note.
module qspi_nostartup (input wire CLK100MHZ, output reg QSPI_CSN = 1'b1, inout wire [3:0] QSPI_DQ, output reg [15:0] LED = 16'h0000);
  reg [7:0] n = 8'd0;
  assign QSPI_DQ = 4'bzzzz;
  always @(posedge CLK100MHZ) begin
    n <= n + 8'd1;
    QSPI_CSN <= n[7];
    LED <= {12'd0, QSPI_DQ};
  end
endmodule

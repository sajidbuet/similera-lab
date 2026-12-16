// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Report 68 fixture `eth-noref`: the PHY's SMI and reset pins driven, ETH_REFCLK not: the part is not bound (map note).
module eth_noref (input wire CLK100MHZ, output reg ETH_RSTN = 1'b0, output reg ETH_MDC = 1'b0, inout wire ETH_MDIO, output wire [0:0] LED);
  reg [7:0] n = 8'd0;
  always @(posedge CLK100MHZ) begin n <= n + 8'd1; if (n == 8'd255) ETH_RSTN <= 1'b1; if (n[4:0] == 5'd0) ETH_MDC <= ~ETH_MDC; end
  assign ETH_MDIO = 1'bz;
  assign LED[0] = ETH_MDIO;
endmodule
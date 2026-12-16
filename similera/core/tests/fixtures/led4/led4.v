// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// K1 test design: 4 LEDs show the top bits of a free-running counter (about 1.5 Hz step on led[0] at 100 MHz).
module led4 (input wire clk, output wire [3:0] led);
  reg [27:0] cnt = 28'd0;
  always @(posedge clk) cnt <= cnt + 28'd1;
  assign led = cnt[27:24];
endmodule

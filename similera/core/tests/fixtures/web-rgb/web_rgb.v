// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
// The two RGB LEDs with adjustable brightness (PWM). Fixture of SIMILERA Web's board simulation (phase 9g of 2.0.0).
//   LD16: SW0..SW3 red, SW4..SW7 green, SW8..SW11 blue, each as a brightness from 0 to 15 of 16.
//   LD17: one full colour; BTNC goes to the next one (red, green, blue, off).
// PRE sets the PWM period: 16 * 2^PRE clocks (PRE = 6: 10.24 us at 100 MHz).
module web_rgb #(parameter PRE = 6) (
  input  wire        clk, cpu_resetn, btnc,
  input  wire [11:0] sw,
  output wire        led16_r, led16_g, led16_b, led17_r, led17_g, led17_b
);
  reg [PRE+3:0] count = 0;
  reg [2:0]     press = 0;
  reg [1:0]     colour = 0;
  always @(posedge clk) begin
    count <= count + 1'b1;
    press <= {press[1:0], btnc};
    if (!cpu_resetn) colour <= 2'd0;
    else if (press[1] & ~press[2]) colour <= colour + 1'b1;
  end
  wire [3:0] level = count[PRE+3:PRE];
  assign led16_r = level < sw[3:0];
  assign led16_g = level < sw[7:4];
  assign led16_b = level < sw[11:8];
  assign led17_r = colour == 2'd0;
  assign led17_g = colour == 2'd1;
  assign led17_b = colour == 2'd2;
endmodule

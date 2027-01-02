// NAME.v -- a 3-bit counter on the RGB LED: off, blue, green, cyan, red, magenta, yellow, white.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module NAME #(parameter W = 27) (
    input  wire clk,      // 27 MHz: a new colour about every 0.6 seconds
    output wire led_r,    // the three colours light when driven low
    output wire led_g,
    output wire led_b
);
    reg [W-1:0] cnt = {W{1'b0}};

    always @(posedge clk) cnt <= cnt + 1'b1;

    assign {led_r, led_g, led_b} = ~cnt[W-1:W-3];
endmodule

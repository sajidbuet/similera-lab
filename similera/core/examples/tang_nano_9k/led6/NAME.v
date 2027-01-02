// NAME.v -- six LEDs show the top bits of a free-running counter.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module NAME #(parameter W = 27) (
    input  wire       clk,    // 27 MHz
    output wire [5:0] led     // the board's LEDs light when driven low
);
    reg [W-1:0] cnt = {W{1'b0}};

    always @(posedge clk) cnt <= cnt + 1'b1;

    assign led = ~cnt[W-1:W-6];
endmodule

// NAME.v -- the LED blinks; the buttons change how.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//   nothing pressed: about 0.8 times per second      S1 held: four times as fast      S2 held: always on
module NAME #(parameter W = 25) (
    input  wire clk,       // 27 MHz
    input  wire btn_s1,    // the buttons read 0 while they are pressed
    input  wire btn_s2,
    output wire led        // the board's LED lights when driven high
);
    reg [W-1:0] cnt = {W{1'b0}};
    reg [1:0]   s1  = 2'b11, s2 = 2'b11;    // two registers bring each button into the clock's time

    always @(posedge clk) begin
        cnt <= cnt + 1'b1;
        s1  <= {s1[0], btn_s1};
        s2  <= {s2[0], btn_s2};
    end

    assign led = !s2[1] ? 1'b1 : !s1[1] ? cnt[W-3] : cnt[W-1];
endmodule

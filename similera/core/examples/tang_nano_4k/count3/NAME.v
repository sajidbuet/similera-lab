// NAME.v -- a 3-bit counter on three LEDs of the breadboard; a push button sets it back to 0.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module NAME #(parameter SLOW_BITS = 24) (
    input  wire       clk,      // 27 MHz
    input  wire       btn,      // the button joins the pin to ground: it reads 0 while it is pressed
    output wire [2:0] led       // led[0] changes about 1.6 times per second
);
    reg [SLOW_BITS+2:0] cnt  = {(SLOW_BITS+3){1'b0}};
    reg [1:0]   sync = 2'b11;   // two registers bring the button into the clock's time

    always @(posedge clk) begin
        sync <= {sync[0], btn};
        if (!sync[1]) cnt <= {(SLOW_BITS+3){1'b0}};
        else          cnt <= cnt + 1'b1;
    end

    assign led = cnt[SLOW_BITS+2:SLOW_BITS];
endmodule

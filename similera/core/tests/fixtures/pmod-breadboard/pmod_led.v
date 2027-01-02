// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// An LED and a button on a breadboard at the Pmod connectors JA and JB of the Nexys A7.
module pmod_led(input wire clk, input wire btn_n, input wire sw, output wire led, output wire ld0);
    reg q = 1'b0;
    always @(posedge clk) q <= btn_n ^ sw;
    assign led = q;
    assign ld0 = q;
endmodule

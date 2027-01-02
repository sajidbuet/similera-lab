// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Reference design with a block RAM: a counter writes a pattern into 1024 x 16 bits and reads it back; the LEDs show the word read.
module blockram (input wire clk, output reg [3:0] led);
    (* ram_style = "block" *) reg [15:0] mem [0:1023];
    reg [31:0] n = 0;
    reg [15:0] q = 0;
    always @(posedge clk) begin
        n <= n + 1;
        if (n[0]) mem[n[10:1]] <= n[26:11] ^ {n[10:1], 6'd0};
        q <= mem[n[25:16]];
        led <= q[3:0] ^ q[7:4] ^ q[11:8] ^ q[15:12];
    end
endmodule

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// web-test fixture: a design for a testbench that never ends by itself (Stop during a long simulation, ew9).
module blink (input wire clk, output reg led = 1'b0);
    always @(posedge clk) led <= ~led;
endmodule

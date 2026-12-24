// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Testbench of rom_reader: reads the 16 words and checks each against (address * 17) xor 8'h5A, the contents of mem/rom.hex.
// No $dumpvars of its own, so SIMILERA's helper module writes build/sim.vcd.
`timescale 1ns/1ps
module tb_rom_reader;
    reg clk = 0;
    reg [3:0] addr = 0;
    wire [7:0] data;
    integer i, errors = 0, checks = 0;
    rom_reader dut (.clk(clk), .addr(addr), .data(data));
    always #5 clk = ~clk;
    initial begin
        for (i = 0; i < 16; i = i + 1) begin
            addr = i[3:0];
            @(posedge clk); #1;
            checks = checks + 1;
            if (data !== ((i * 17) ^ 8'h5A) % 256) begin
                errors = errors + 1;
                $display("ERROR: word %0d is %h, expected %h", i, data, ((i * 17) ^ 8'h5A) % 256);
            end
        end
        if (errors == 0) $display("TB RESULT: PASS (%0d checks)", checks);
        else $display("TB RESULT: FAIL (%0d of %0d checks failed)", errors, checks);
        $finish;
    end
endmodule

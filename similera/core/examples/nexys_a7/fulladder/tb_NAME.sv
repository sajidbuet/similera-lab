// tb_NAME.sv -- all eight rows of the truth table
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
`timescale 1ns/1ps
module tb_NAME;
    logic A, B, Cin;
    logic S, Cout;
    int   errors = 0;

    NAME dut (.A(A), .B(B), .Cin(Cin), .S(S), .Cout(Cout));

    initial begin
        $dumpfile("tb_NAME.vcd");
        $dumpvars(0, tb_NAME);
        for (int i = 0; i < 8; i++) begin
            {A, B, Cin} = i[2:0];
            #10;
            $display("A=%b B=%b Cin=%b  Cout=%b S=%b", A, B, Cin, Cout, S);
            if ({Cout, S} !== 2'(A) + 2'(B) + 2'(Cin)) begin
                errors++;
                $display("  wrong: expected %0d", A + B + Cin);
            end
        end
        if (errors == 0) $display("TB RESULT: PASS (8 rows)");
        else             $display("TB RESULT: FAIL (%0d)", errors);
        $finish;
    end
endmodule

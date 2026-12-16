// mini_alu.sv -- arithmetic unit: add, subtract, pass the second operand, shift left; also reports "result is zero".
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module mini_alu (
    input  logic [1:0] op,      // 0 add, 1 subtract, 2 pass b, 3 shift a left by one
    input  logic [7:0] a,
    input  logic [7:0] b,
    output logic [7:0] y,
    output logic       zero
);
    always_comb begin
        case (op)
            2'd0:    y = a + b;
            2'd1:    y = a - b;
            2'd2:    y = b;
            default: y = a << 1;
        endcase
    end

    assign zero = (y == 8'h00);
endmodule

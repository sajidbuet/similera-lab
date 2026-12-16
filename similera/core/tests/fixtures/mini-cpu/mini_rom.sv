// mini_rom.sv -- 16 x 8 program memory, combinational read. The program adds 5+4+3+2+1 and shows every partial sum.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
`include "mini_defs.svh"
module mini_rom (
    input  logic [3:0] addr,
    output logic [7:0] data
);
    always_comb begin
        case (addr)
            4'h0: data = {`OP_LDI,  4'd5};   //       n = 5
            4'h1: data = {`OP_STA,  4'd0};   //       ram[0] = n
            4'h2: data = {`OP_LDI,  4'd0};   //       sum = 0
            4'h3: data = {`OP_STA,  4'd1};   //       ram[1] = sum
            4'h4: data = {`OP_LDA,  4'd1};   // loop: acc = sum
            4'h5: data = {`OP_ADD,  4'd0};   //       acc = sum + n
            4'h6: data = {`OP_STA,  4'd1};   //       sum = acc
            4'h7: data = {`OP_OUT,  4'd0};   //       show the partial sum: 5, 9, 12, 14, 15
            4'h8: data = {`OP_LDA,  4'd0};   //       acc = n
            4'h9: data = {`OP_ADDI, 4'hF};   //       acc = n - 1   (sets the zero flag when n reaches 0)
            4'hA: data = {`OP_STA,  4'd0};   //       n = n - 1
            4'hB: data = {`OP_JNZ,  4'd4};   //       repeat while n != 0
            4'hC: data = {`OP_LDA,  4'd1};   //       acc = sum (15)
            4'hD: data = {`OP_OUT,  4'd0};   //       show the result
            4'hE: data = {`OP_HLT,  4'd0};   //       stop
            default: data = {`OP_NOP, 4'd0};
        endcase
    end
endmodule

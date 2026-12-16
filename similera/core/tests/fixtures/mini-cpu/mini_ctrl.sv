// mini_ctrl.sv -- control unit: a four-state Moore machine (one instruction = FETCH, DECODE, EXEC) that turns the opcode into control signals.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
`include "mini_defs.svh"
module mini_ctrl (
    input  logic       clk,
    input  logic       rst,
    input  logic       ce,        // clock enable: the machine moves only when ce is high
    input  logic [3:0] op,        // opcode field of the instruction register
    input  logic       zero,      // zero flag
    output logic [1:0] state_o,   // for the LEDs and the testbench: 0 fetch, 1 decode, 2 exec, 3 halted
    output logic       halted,
    // control signals
    output logic       ir_ld,     // FETCH:  instruction register <= rom[pc]
    output logic       pc_inc,    // FETCH:  pc <= pc + 1
    output logic       mdr_ld,    // DECODE: memory data register <= ram[operand]
    output logic       acc_ld,    // EXEC:   accumulator <= alu result
    output logic       z_ld,      // EXEC:   zero flag <= alu result is zero
    output logic       ram_we,    // EXEC:   ram[operand] <= accumulator
    output logic       out_ld,    // EXEC:   output register <= accumulator
    output logic       pc_ld,     // EXEC:   pc <= operand (a taken jump)
    output logic [1:0] alu_op,
    output logic [1:0] b_sel      // 0 memory data register, 1 immediate (zero-extended), 2 immediate (sign-extended)
);
    typedef enum logic [1:0] {S_FETCH, S_DECODE, S_EXEC, S_HALT} state_t;
    state_t state, next;

    always_ff @(posedge clk) begin
        if (rst)     state <= S_FETCH;
        else if (ce) state <= next;
    end

    always_comb begin
        next = state;
        case (state)
            S_FETCH:  next = S_DECODE;
            S_DECODE: next = S_EXEC;
            S_EXEC:   if (op == `OP_HLT) next = S_HALT; else next = S_FETCH;
            default:  next = S_HALT;
        endcase
    end

    assign state_o = state;
    assign halted  = (state == S_HALT);

    always_comb begin
        ir_ld  = (state == S_FETCH);
        pc_inc = (state == S_FETCH);
        mdr_ld = (state == S_DECODE);
        acc_ld = 1'b0; z_ld = 1'b0; ram_we = 1'b0; out_ld = 1'b0; pc_ld = 1'b0;
        alu_op = 2'd2;
        b_sel  = 2'd0;
        if (state == S_EXEC) begin
            case (op)
                `OP_LDI:  begin alu_op = 2'd2; b_sel = 2'd1; acc_ld = 1'b1; z_ld = 1'b1; end
                `OP_LDA:  begin alu_op = 2'd2; b_sel = 2'd0; acc_ld = 1'b1; z_ld = 1'b1; end
                `OP_STA:  ram_we = 1'b1;
                `OP_ADD:  begin alu_op = 2'd0; b_sel = 2'd0; acc_ld = 1'b1; z_ld = 1'b1; end
                `OP_SUB:  begin alu_op = 2'd1; b_sel = 2'd0; acc_ld = 1'b1; z_ld = 1'b1; end
                `OP_ADDI: begin alu_op = 2'd0; b_sel = 2'd2; acc_ld = 1'b1; z_ld = 1'b1; end
                `OP_SHL:  begin alu_op = 2'd3; acc_ld = 1'b1; z_ld = 1'b1; end
                `OP_JMP:  pc_ld = 1'b1;
                `OP_JZ:   pc_ld = zero;
                `OP_JNZ:  pc_ld = ~zero;
                `OP_OUT:  out_ld = 1'b1;
                default:  ;
            endcase
        end
    end
endmodule

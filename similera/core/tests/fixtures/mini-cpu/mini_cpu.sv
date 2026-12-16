// mini_cpu.sv -- MINI-CPU: an 8-bit accumulator machine. Datapath (pc, ir, mdr, acc, flag, out register, alu, memories) plus the control unit.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Every register changes only when `ce` is high, so the same design runs at full speed (ce = 1), slowly, or one step per button press.
module mini_cpu (
    input  logic       clk,
    input  logic       rst,
    input  logic       ce,
    output logic [7:0] out_reg,
    output logic [3:0] pc,
    output logic [7:0] acc,
    output logic [1:0] state,
    output logic       halted,
    output logic       zero_flag,
    output logic       out_strobe   // high in the cycle in which out_reg is loaded (testbench probe)
);
    logic [7:0] ir, mdr, alu_y, b_val, rom_data, ram_data;
    logic       alu_zero;
    logic       ir_ld, pc_inc, mdr_ld, acc_ld, z_ld, ram_we, out_ld, pc_ld;
    logic [1:0] alu_op, b_sel;

    mini_rom u_rom (.addr(pc), .data(rom_data));
    mini_ram u_ram (.clk(clk), .we(ram_we & ce), .addr(ir[3:0]), .din(acc), .dout(ram_data));
    mini_alu u_alu (.op(alu_op), .a(acc), .b(b_val), .y(alu_y), .zero(alu_zero));

    mini_ctrl u_ctrl (
        .clk(clk), .rst(rst), .ce(ce), .op(ir[7:4]), .zero(zero_flag),
        .state_o(state), .halted(halted),
        .ir_ld(ir_ld), .pc_inc(pc_inc), .mdr_ld(mdr_ld), .acc_ld(acc_ld), .z_ld(z_ld),
        .ram_we(ram_we), .out_ld(out_ld), .pc_ld(pc_ld), .alu_op(alu_op), .b_sel(b_sel)
    );

    logic [7:0] imm_zx, imm_sx;
    assign imm_zx = {4'h0, ir[3:0]};
    assign imm_sx = {{4{ir[3]}}, ir[3:0]};
    assign b_val  = (b_sel == 2'd1) ? imm_zx : (b_sel == 2'd2) ? imm_sx : mdr;

    assign out_strobe = out_ld & ce;

    always_ff @(posedge clk) begin
        if (rst) begin
            pc <= 4'h0; ir <= 8'h00; mdr <= 8'h00; acc <= 8'h00; zero_flag <= 1'b0; out_reg <= 8'h00;
        end else if (ce) begin
            if (ir_ld)  ir  <= rom_data;
            if (pc_inc) pc  <= pc + 4'd1;
            if (mdr_ld) mdr <= ram_data;
            if (acc_ld) acc <= alu_y;
            if (z_ld)   zero_flag <= alu_zero;
            if (out_ld) out_reg <= acc;
            if (pc_ld)  pc  <= ir[3:0];
        end
    end
endmodule

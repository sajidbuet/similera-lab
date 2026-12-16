// mini_sync.sv -- two-flip-flop synchroniser for an asynchronous input (switch, button, reset).
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module mini_sync #(parameter bit RESET_VALUE = 1'b0) (
    input  logic clk,
    input  logic d,
    output logic q
);
    logic meta;
    initial begin meta = RESET_VALUE; q = RESET_VALUE; end
    always_ff @(posedge clk) begin
        meta <= d;
        q    <= meta;
    end
endmodule

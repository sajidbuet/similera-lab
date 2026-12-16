// mini_debounce.sv -- accepts a new button level only after it stayed the same for CYCLES clock cycles; `press` is a one-cycle pulse on a clean rising edge.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module mini_debounce #(parameter int CYCLES = 1_000_000) (   // 10 ms at 100 MHz
    input  logic clk,
    input  logic d,          // already synchronised
    output logic clean,
    output logic press
);
    localparam int W = (CYCLES <= 2) ? 1 : $clog2(CYCLES);
    logic [W-1:0] cnt = '0;
    initial begin clean = 1'b0; press = 1'b0; end

    always_ff @(posedge clk) begin
        press <= 1'b0;
        if (d == clean) cnt <= '0;
        else begin
            cnt <= cnt + 1'b1;
            if (cnt == W'(CYCLES - 1)) begin
                clean <= d;
                cnt   <= '0;
                if (d) press <= 1'b1;
            end
        end
    end
endmodule

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// pmod_demo.v -- test design of the board simulation's Pmod pins (report 63 section 3.7). ja_cnt (JA1..JA4) steps every 1 us while jb1 (JB1)
// is 1; ja_ext (JA7..JA10) counts the rising edges of jb2 (JB2, an external clock, synchronised with two flip-flops); the design pulls jc1
// (JC1, PULLUP in the XDC) low from 20 to 30 us and releases it otherwise; led0 shows the level read on jc1; jc2 (JC2, no PULLUP) is released.
module pmod_demo (
    input  wire       clk,
    input  wire       jb1,
    input  wire       jb2,
    output wire [3:0] ja_cnt,
    output wire [3:0] ja_ext,
    inout  wire       jc1,
    inout  wire       jc2,
    output wire       led0
);
    reg [6:0]  div = 7'd0;
    reg [3:0]  cnt = 4'd0;
    reg [3:0]  ext = 4'd0;
    reg [2:0]  sync = 3'd0;
    reg [15:0] cyc = 16'd0;

    always @(posedge clk) begin
        if (jb1) begin
            if (div == 7'd99) begin div <= 7'd0; cnt <= cnt + 4'd1; end
            else div <= div + 7'd1;
        end
        sync <= {sync[1:0], jb2};
        if (sync[1] && !sync[2]) ext <= ext + 4'd1;
        if (cyc != 16'hffff) cyc <= cyc + 16'd1;
    end

    assign ja_cnt = cnt;
    assign ja_ext = ext;
    assign jc1 = (cyc >= 16'd2000 && cyc < 16'd3000) ? 1'b0 : 1'bz;
    assign jc2 = 1'bz;
    assign led0 = jc1;
endmodule

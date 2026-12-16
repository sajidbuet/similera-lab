// the synchroniser in a sub-module with a synchronous reset (no finding)
module sync2(input logic clk, input logic rst, input logic d, output logic q);
    logic m;
    always_ff @(posedge clk) if (rst) begin m <= 1'b0; q <= 1'b0; end else begin m <= d; q <= m; end
endmodule
module sync_top(input logic clk, input logic rst, input logic btnc, output logic [7:0] cnt);
    logic b;
    sync2 u_s(.clk(clk), .rst(rst), .d(btnc), .q(b));
    always_ff @(posedge clk) if (b) cnt <= cnt + 1'b1;
endmodule

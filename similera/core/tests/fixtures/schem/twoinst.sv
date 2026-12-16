module counter #(parameter W = 4) (input logic clk, input logic rst, output logic [W-1:0] q);
  always_ff @(posedge clk) if (rst) q <= '0; else q <= q + 1'b1;
endmodule
module twoinst (input logic clk, input logic rst, output logic [3:0] a, output logic [3:0] b, output logic eq);
  counter #(.W(4)) u_a (.clk(clk), .rst(rst), .q(a));
  counter #(.W(4)) u_b (.clk(clk), .rst(~rst), .q(b));
  assign eq = (a == b);
endmodule

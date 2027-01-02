// Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
// default: x of a state machine. d_moore, d_one, d_count: never reached. The others: it can be reached.
module d_moore(input clk, input rst_n, input w, output z); reg [2:0] y, Y;
  always @* case (y) 0: if (w) Y = 1; else Y = 0; 1: if (w) Y = 4; else Y = y; 4: Y = 0; default: Y = 3'bxxx; endcase
  always @(posedge clk or negedge rst_n) if (!rst_n) y <= 0; else y <= Y;  assign z = y[2]; endmodule
module d_one(input clk, input rst_n, input w, output reg z); reg [1:0] y;
  always @(posedge clk) if (!rst_n) y <= 1; else case (y) 1: y <= 2; 2: if (w) y <= 1; default: y <= 2'bxx; endcase
  always @* case (y) 1: z = 0; 2: z = 1; default: z = 1'bx; endcase endmodule
module d_count(input clk, input rst_n, input w, output reg z); reg [2:0] y;
  always @(posedge clk) if (!rst_n) y <= 0; else if (y == 4) y <= 0; else y <= y + 1;
  always @* case (y) 0, 1, 2, 3, 4: z = w; default: z = 1'bx; endcase endmodule
module d_over(input clk, input rst_n, input w, output reg z); reg [2:0] y;
  always @(posedge clk) if (!rst_n) y <= 0; else if (y == 5) y <= 0; else y <= y + 1;
  always @* case (y) 0, 1, 2, 3, 4: z = w; default: z = 1'bx; endcase endmodule
module d_miss(input clk, input rst_n, input w, output z); reg [1:0] y, Y;
  always @* case (y) 0: if (w) Y = 1; else Y = 0; 1: Y = 3; default: Y = 2'bxx; endcase
  always @(posedge clk) if (!rst_n) y <= 0; else y <= Y;  assign z = y[1]; endmodule
module d_input(input clk, input rst_n, input w, output reg z); reg [1:0] y;
  always @(posedge clk) case (y) 0: y <= 1; 1: y <= 0; default: y <= {w, rst_n}; endcase
  always @* case (y) 0: z = 0; 1: z = 1; default: z = 1'bx; endcase endmodule
module d_start(input clk, input rst_n, input w, output reg z); reg [1:0] y = 3;
  always @(posedge clk) if (!rst_n) y <= 0; else if (w) y <= 1;
  always @* case (y) 0: z = 0; 1: z = 1; default: z = 1'bx; endcase endmodule
module d_task(input clk, input rst_n, input w, output reg z); reg [1:0] y;
  task go; y <= {w, 1'b1}; endtask
  always @(posedge clk) if (!rst_n) y <= 0; else if (y == 0) y <= 1; else go;
  always @* case (y) 0: z = 0; 1: z = 1; default: z = 1'bx; endcase endmodule
module tb; reg clk = 0, rst_n = 0, w = 0; wire [7:0] z;
  d_moore d_moore(clk, rst_n, w, z[0]); d_one d_one(clk, rst_n, w, z[1]); d_count d_count(clk, rst_n, w, z[2]); d_over d_over(clk, rst_n, w, z[3]);
  d_miss d_miss(clk, rst_n, w, z[4]); d_input d_input(clk, rst_n, w, z[5]); d_start d_start(clk, rst_n, w, z[6]); d_task d_task(clk, rst_n, w, z[7]); endmodule

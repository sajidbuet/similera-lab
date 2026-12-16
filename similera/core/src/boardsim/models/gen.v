// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// A clock generator on a Pmod input pin (report 63 section 3.4): counts the falling edges of the board clock (no delays), so the same text
// runs in Icarus, Verilator's timing testbench and the fast path. `period` and `high` are in board-clock cycles (period 0: no generator);
// `start` and `stop` are falling-edge numbers (edge n at n cycles; stop 0: no stop). From edge `start` to edge `stop` the output is high for
// `high` cycles of each period, starting high; `on` tells the testbench to drive the pin from `out` instead of its timeline level. The level
// changes at falling edges, half a cycle from the rising edges a design samples on. The edge count stops at 2^31 - 1 (21 s at 100 MHz).
module similera_gen #(parameter integer PERIOD0 = 0, parameter integer HIGH0 = 0, parameter integer START0 = 0, parameter integer STOP0 = 0) (input wire clk, output reg on, output reg out);
  integer period = PERIOD0, high = HIGH0, start = START0, stop = STOP0;
  integer n = 0, ph = 0;
  initial begin on = 1'b0; out = 1'b0; end
  always @(negedge clk) begin
    if (n < 32'h7fffffff) n = n + 1;
    if (period > 0 && n >= start && (stop == 0 || n < stop)) begin
      if (n == start || ph + 1 >= period) ph = 0; else ph = ph + 1;
      on <= 1'b1;
      out <= (ph < high);
    end else begin
      on <= 1'b0;
      out <= 1'b0;
    end
  end
endmodule

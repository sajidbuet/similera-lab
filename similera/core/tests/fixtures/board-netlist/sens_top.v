// G-13 probe: sw[1] is missing from the sensitivity list. The RTL simulation updates led only when sw[0] changes; synthesis ignores the list and
// builds plain wires, so on the board (and in the netlist) led[1] follows sw[1] at once.
module sens_top(input wire clk, input wire [1:0] sw, output reg [1:0] led);
    always @(sw[0]) led = sw;
endmodule

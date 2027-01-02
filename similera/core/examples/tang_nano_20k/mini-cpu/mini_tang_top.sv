// mini_tang_top.sv -- Tang Nano 20K top level for MINI-CPU: the board's own ports around mini_board_top.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//   btn_s1 = reset      btn_s2 held down = fast      else slow, about 6 instructions per second
//   led[4:0]  output register, bits 4 to 0      led[5]  halted
// The buttons read 1 while they are pressed, and the LEDs light when driven low. The clock is 27 MHz.
module mini_tang_top #(
    parameter int SLOW_BITS = 20,
    parameter int DEBOUNCE_CYCLES = 270_000
) (
    input  logic       clk,
    input  logic       btn_s1,
    input  logic       btn_s2,
    output logic [5:0] led
);
    logic [15:0] full;

    mini_board_top #(.SLOW_BITS(SLOW_BITS), .DEBOUNCE_CYCLES(DEBOUNCE_CYCLES)) u_board (
        .clk(clk), .cpu_resetn(~btn_s1), .sw({1'b0, btn_s2}), .btnc(1'b0), .led(full)
    );

    assign led = ~{full[12], full[4:0]};
endmodule

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Test design for the board-level simulator's serial line (report 55 slice U, GS-21u). After power-up it sends "HI" on uart_rxd_out (8N1,
// CLKS_PER_BIT clock cycles per bit: 868 at 100 MHz is 115,207 baud, 0.006 % from 115,200), then sends back every byte it receives on
// uart_txd_in. LD7..LD0 show the last byte received. One byte waits while a byte is being sent; a byte that arrives while one already waits
// is lost (enough for the tests, not a FIFO).
module uart_hi #(parameter integer CLKS_PER_BIT = 868) (
  input  wire       clk,
  input  wire       uart_txd_in,   // from the PC to the FPGA
  output wire       uart_rxd_out,  // from the FPGA to the PC
  output reg  [7:0] led = 8'd0
);
  // ---------------------------------------------------------------- receiver: start bit found, sampled in the middle of each bit
  reg [1:0]  rx_sync  = 2'b11;
  reg        rx_busy  = 1'b0;
  reg [15:0] rx_cnt   = 16'd0;
  reg [3:0]  rx_bit   = 4'd0;
  reg [7:0]  rx_shift = 8'd0;
  reg        rx_valid = 1'b0;
  reg [7:0]  rx_byte  = 8'd0;
  always @(posedge clk) begin
    rx_sync  <= {rx_sync[0], uart_txd_in};
    rx_valid <= 1'b0;
    if (!rx_busy) begin
      if (!rx_sync[1]) begin rx_busy <= 1'b1; rx_cnt <= CLKS_PER_BIT / 2; rx_bit <= 4'd0; end
    end else if (rx_cnt != 16'd0) begin
      rx_cnt <= rx_cnt - 16'd1;
    end else begin
      rx_cnt <= CLKS_PER_BIT - 1;
      if (rx_bit == 4'd0) begin
        if (rx_sync[1]) rx_busy <= 1'b0;          // the start bit has gone: a glitch, not a byte
        rx_bit <= 4'd1;
      end else if (rx_bit <= 4'd8) begin
        rx_shift <= {rx_sync[1], rx_shift[7:1]};  // least significant bit first
        rx_bit   <= rx_bit + 4'd1;
      end else begin
        rx_busy <= 1'b0;
        if (rx_sync[1]) begin rx_valid <= 1'b1; rx_byte <= rx_shift; end  // stop bit high: a good byte
      end
    end
  end

  // ---------------------------------------------------------------- transmitter: start bit, 8 data bits, stop bit
  reg [9:0]  tx_shift = 10'h3ff;
  reg [3:0]  tx_left  = 4'd0;
  reg [15:0] tx_cnt   = 16'd0;
  reg [1:0]  greet    = 2'd0;   // bytes of "HI" sent
  reg        pend     = 1'b0;   // a received byte waits to be sent back
  reg [7:0]  pend_b   = 8'd0;
  assign uart_rxd_out = tx_shift[0];
  always @(posedge clk) begin
    if (tx_left != 4'd0) begin
      if (tx_cnt != 16'd0) tx_cnt <= tx_cnt - 16'd1;
      else begin tx_cnt <= CLKS_PER_BIT - 1; tx_shift <= {1'b1, tx_shift[9:1]}; tx_left <= tx_left - 4'd1; end
    end else if (greet < 2'd2) begin
      tx_shift <= {1'b1, (greet == 2'd0) ? 8'h48 : 8'h49, 1'b0};  // "H", "I"
      tx_left  <= 4'd10; tx_cnt <= CLKS_PER_BIT - 1; greet <= greet + 2'd1;
    end else if (pend) begin
      tx_shift <= {1'b1, pend_b, 1'b0};
      tx_left  <= 4'd10; tx_cnt <= CLKS_PER_BIT - 1; pend <= 1'b0;
    end
    if (rx_valid) begin pend <= 1'b1; pend_b <= rx_byte; led <= rx_byte; end  // after the send above, so a new byte is not lost
  end
endmodule

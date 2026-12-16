// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Demo design for the board-level simulator: a small serial calculator with the seven-segment display and the push buttons (Nexys A7-100T).
//
//   Serial (115,200 baud, 8N1 at 100 MHz with CLKS_PER_BIT = 868):
//     after power-up the design sends "Ready\r\n";
//     a line of 1 to 8 digits ended by Enter (\r or \n) is answered with its square in decimal ("12" -> "144\r\n"), and the number is shown
//     on the display;
//     a line of more than 8 digits is answered "Too big\r\n"; any other line (text) is answered "Hello!\r\n".
//   Display: the number, right-aligned, leading zeros blank. Each digit is on for 2^SCAN_BITS clock cycles in turn (active-low anodes and
//     segments, as on the board).
//   Buttons (debounced, DEBOUNCE_CYCLES clock cycles; a press acts once):
//     BTNU adds 1 to the number, BTND takes 1 away (not below 0), BTNL sets it to 0,
//     BTNC sends the square of the number shown, BTNR sends "Hello!".
//   LD7..LD0 show the last byte received.
// For the simulator: SCAN_BITS = 10 and DEBOUNCE_CYCLES = 10000 make a run of a few milliseconds show the display and the buttons.
module uart_square #(
  parameter integer CLKS_PER_BIT    = 868,
  parameter integer SCAN_BITS       = 17,
  parameter integer DEBOUNCE_CYCLES = 200000
) (
  input  wire       clk,
  input  wire       uart_txd_in,   // from the PC to the FPGA
  output wire       uart_rxd_out,  // from the FPGA to the PC
  input  wire       btnc,
  input  wire       btnu,
  input  wire       btnd,
  input  wire       btnl,
  input  wire       btnr,
  output reg  [7:0] led = 8'd0,
  output wire [6:0] seg,           // CA..CG, low = on
  output wire       dp,            // low = on
  output wire [7:0] an             // low = digit on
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

  // ---------------------------------------------------------------- buttons
  wire pc, pu, pd, pl, pr;
  uart_square_debounce #(.CYCLES(DEBOUNCE_CYCLES)) u_c (.clk(clk), .d(btnc), .press(pc));
  uart_square_debounce #(.CYCLES(DEBOUNCE_CYCLES)) u_u (.clk(clk), .d(btnu), .press(pu));
  uart_square_debounce #(.CYCLES(DEBOUNCE_CYCLES)) u_d (.clk(clk), .d(btnd), .press(pd));
  uart_square_debounce #(.CYCLES(DEBOUNCE_CYCLES)) u_l (.clk(clk), .d(btnl), .press(pl));
  uart_square_debounce #(.CYCLES(DEBOUNCE_CYCLES)) u_r (.clk(clk), .d(btnr), .press(pr));

  // ---------------------------------------------------------------- line input
  localparam [2:0] K_NONE = 3'd0, K_READY = 3'd1, K_HELLO = 3'd2, K_BIG = 3'd3, K_NUM = 3'd4;
  reg [26:0] line_val  = 27'd0;  // up to 99,999,999
  reg [31:0] line_bcd  = 32'd0;
  reg [3:0]  line_len  = 4'd0;   // characters so far (stops at 15)
  reg        line_num  = 1'b1;   // only digits so far
  reg [2:0]  done_kind = K_NONE; // a finished line waits for the sender
  reg [26:0] done_val  = 27'd0;
  reg [31:0] done_bcd  = 32'd0;

  // ---------------------------------------------------------------- the number shown, the answer and the sender
  reg [26:0] val    = 27'd0;     // the number shown, in binary
  reg [31:0] disp   = 32'd0;     // the same number, 8 BCD digits
  localparam [1:0] S_IDLE = 2'd0, S_CONV = 2'd1, S_SEND = 2'd2;
  reg [1:0]  state  = S_IDLE;
  reg        greeted = 1'b0;
  reg        want_c  = 1'b0;     // BTNC was pressed: send the square of the number shown
  reg        want_r  = 1'b0;     // BTNR was pressed: send "Hello!"
  reg [2:0]  kind   = K_NONE;    // what is being sent
  reg [53:0] rem    = 54'd0;     // square left to print (below 10^16 < 2^54)
  reg [3:0]  pw     = 4'd0;      // power of ten being printed
  reg [3:0]  dig    = 4'd0;
  reg        started = 1'b0;
  reg [7:0]  num [0:17];         // digits of the square, then \r \n
  reg [4:0]  len    = 5'd0;
  reg [4:0]  pos    = 5'd0;
  reg [9:0]  tx_shift = 10'h3ff;
  reg [3:0]  tx_left  = 4'd0;
  reg [15:0] tx_cnt   = 16'd0;
  assign uart_rxd_out = tx_shift[0];

  function [53:0] p10(input [3:0] i);
    case (i)
      4'd0: p10 = 54'd1;               4'd1: p10 = 54'd10;               4'd2: p10 = 54'd100;               4'd3: p10 = 54'd1000;
      4'd4: p10 = 54'd10000;           4'd5: p10 = 54'd100000;           4'd6: p10 = 54'd1000000;           4'd7: p10 = 54'd10000000;
      4'd8: p10 = 54'd100000000;       4'd9: p10 = 54'd1000000000;       4'd10: p10 = 54'd10000000000;      4'd11: p10 = 54'd100000000000;
      4'd12: p10 = 54'd1000000000000;  4'd13: p10 = 54'd10000000000000;  4'd14: p10 = 54'd100000000000000;  default: p10 = 54'd1000000000000000;
    endcase
  endfunction

  // the fixed texts, byte i of text k, and their lengths
  function [7:0] text_byte(input [2:0] k, input [4:0] i);
    reg [8*9-1:0] s;
    begin
      case (k)
        K_READY: s = {"Ready", 8'h0d, 8'h0a, 16'h0};
        K_HELLO: s = {"Hello!", 8'h0d, 8'h0a, 8'h0};
        default: s = {"Too big", 8'h0d, 8'h0a};
      endcase
      text_byte = s[8*(8-i) +: 8];
    end
  endfunction
  function [4:0] text_len(input [2:0] k);
    case (k) K_READY: text_len = 5'd7; K_HELLO: text_len = 5'd8; default: text_len = 5'd9; endcase
  endfunction

  function [31:0] bcd_inc(input [31:0] x);
    integer i; reg c;
    begin
      bcd_inc = x; c = 1'b1;
      for (i = 0; i < 8; i = i + 1)
        if (c) begin
          if (x[4*i +: 4] == 4'd9) bcd_inc[4*i +: 4] = 4'd0; else begin bcd_inc[4*i +: 4] = x[4*i +: 4] + 4'd1; c = 1'b0; end
        end
    end
  endfunction
  function [31:0] bcd_dec(input [31:0] x);
    integer i; reg b;
    begin
      bcd_dec = x; b = 1'b1;
      for (i = 0; i < 8; i = i + 1)
        if (b) begin
          if (x[4*i +: 4] == 4'd0) bcd_dec[4*i +: 4] = 4'd9; else begin bcd_dec[4*i +: 4] = x[4*i +: 4] - 4'd1; b = 1'b0; end
        end
    end
  endfunction

  always @(posedge clk) begin
    // the line being typed
    if (rx_valid) begin
      led <= rx_byte;
      if (rx_byte == 8'h0d || rx_byte == 8'h0a) begin
        if (line_len != 4'd0) begin
          done_kind <= !line_num ? K_HELLO : (line_len > 4'd8) ? K_BIG : K_NUM;
          done_val  <= line_val;
          done_bcd  <= line_bcd;
        end
        line_val <= 27'd0; line_bcd <= 32'd0; line_len <= 4'd0; line_num <= 1'b1;
      end else begin
        if (line_len != 4'd15) line_len <= line_len + 4'd1;
        if (rx_byte >= "0" && rx_byte <= "9") begin
          if (line_len < 4'd8) line_val <= line_val * 27'd10 + rx_byte[3:0];
          line_bcd <= {line_bcd[27:0], rx_byte[3:0]};
        end else line_num <= 1'b0;
      end
    end

    // buttons that change the number act at any time
    if (pu && val != 27'd99999999) begin val <= val + 27'd1; disp <= bcd_inc(disp); end
    else if (pd && val != 27'd0)   begin val <= val - 27'd1; disp <= bcd_dec(disp); end
    else if (pl)                   begin val <= 27'd0;       disp <= 32'd0; end
    // BTNC and BTNR wait while an answer is being sent (served below, when the sender is free)
    if (pc) want_c <= 1'b1;
    if (pr) want_r <= 1'b1;

    case (state)
      S_IDLE:
        if (!greeted) begin greeted <= 1'b1; kind <= K_READY; pos <= 5'd0; len <= text_len(K_READY); state <= S_SEND; end
        else if (done_kind == K_NUM) begin
          done_kind <= K_NONE; val <= done_val; disp <= done_bcd;
          rem <= done_val * done_val; pw <= 4'd15; dig <= 4'd0; started <= 1'b0; len <= 5'd0; pos <= 5'd0; kind <= K_NUM; state <= S_CONV;
        end else if (done_kind != K_NONE) begin
          kind <= done_kind; done_kind <= K_NONE; pos <= 5'd0; len <= text_len(done_kind); state <= S_SEND;
        end else if (want_c) begin
          want_c <= 1'b0;
          rem <= val * val; pw <= 4'd15; dig <= 4'd0; started <= 1'b0; len <= 5'd0; pos <= 5'd0; kind <= K_NUM; state <= S_CONV;
        end else if (want_r) begin
          want_r <= 1'b0;
          kind <= K_HELLO; pos <= 5'd0; len <= text_len(K_HELLO); state <= S_SEND;
        end
      S_CONV:   // decimal digits by repeated subtraction of 10^pw, leading zeros left out
        if (rem >= p10(pw)) begin rem <= rem - p10(pw); dig <= dig + 4'd1; end
        else begin
          if (dig != 4'd0 || started || pw == 4'd0) begin num[len] <= "0" + dig; len <= len + 5'd1; started <= 1'b1; end
          dig <= 4'd0;
          if (pw == 4'd0) state <= S_SEND;
          else pw <= pw - 4'd1;
        end
      default: ;
    endcase

    // the sender: start bit, 8 data bits, stop bit
    if (tx_left != 4'd0) begin
      if (tx_cnt != 16'd0) tx_cnt <= tx_cnt - 16'd1;
      else begin tx_cnt <= CLKS_PER_BIT - 1; tx_shift <= {1'b1, tx_shift[9:1]}; tx_left <= tx_left - 4'd1; end
    end else if (state == S_SEND) begin
      if (kind == K_NUM && pos == len) begin
        // the digits are out: \r \n follow
        kind <= K_HELLO; pos <= 5'd6; len <= 5'd8;   // bytes 6 and 7 of "Hello!\r\n" are \r \n
      end else if (pos < len) begin
        tx_shift <= {1'b1, (kind == K_NUM) ? num[pos] : text_byte(kind, pos), 1'b0};
        tx_left <= 4'd10; tx_cnt <= CLKS_PER_BIT - 1; pos <= pos + 5'd1;
      end else state <= S_IDLE;
    end
  end

  // ---------------------------------------------------------------- display: one digit at a time, leading zeros blank
  reg [SCAN_BITS+2:0] scan = 0;
  always @(posedge clk) scan <= scan + 1'b1;
  wire [2:0] sel   = scan[SCAN_BITS+2:SCAN_BITS];
  wire [3:0] digit = disp[4*sel +: 4];
  wire       shown = (sel == 3'd0) || ((disp >> (4 * sel)) != 32'd0);
  reg  [6:0] pat;
  always @* begin
    case (digit)
      4'd0: pat = 7'h3f; 4'd1: pat = 7'h06; 4'd2: pat = 7'h5b; 4'd3: pat = 7'h4f; 4'd4: pat = 7'h66;
      4'd5: pat = 7'h6d; 4'd6: pat = 7'h7d; 4'd7: pat = 7'h07; 4'd8: pat = 7'h7f; default: pat = 7'h6f;
    endcase
  end
  assign seg = ~pat;               // bit 0 = CA ... bit 6 = CG
  assign dp  = 1'b1;
  assign an  = shown ? ~(8'd1 << sel) : 8'hff;
endmodule

// A button cleaned of bounce: the input must keep a new level for CYCLES clock cycles; `press` is high for one cycle when it becomes pressed.
module uart_square_debounce #(parameter integer CYCLES = 200000) (input wire clk, input wire d, output reg press = 1'b0);
  reg [1:0]  s     = 2'b00;
  reg        state = 1'b0;
  reg [31:0] cnt   = 32'd0;
  always @(posedge clk) begin
    s <= {s[0], d};
    press <= 1'b0;
    if (s[1] == state) cnt <= 32'd0;
    else if (cnt >= CYCLES - 1) begin cnt <= 32'd0; state <= s[1]; press <= s[1]; end
    else cnt <= cnt + 32'd1;
  end
endmodule

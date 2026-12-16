// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Demo design for the board-level simulator's sensors (Nexys A7-100T): the accelerometer drives the RGB LEDs and a bubble level on LD15..LD0,
// the temperature sensor drives the seven-segment display, the microphone goes to the audio output, and BTNC beeps.
//
//   Accelerometer (SPI mode 0, SCLK = clock / (2 * SPI_DIV)): at start-up POWER_CTL (0x2D) <- 0x02 (measure); then every POLL_CYCLES clock
//     cycles XDATA, YDATA, ZDATA (0x08..0x0A, 8 bits each) are read. With T = TILT_T counts (16 = about 0.25 g):
//       LD16: red  when X >  T, green when Y >  T, blue when the board is about flat (|X| <= T, |Y| <= T, Z > 0);
//       LD17: red  when X < -T, green when Y < -T, blue when Z < 0 (upside down).
//     LD15..LD0: one LED lit, moved from the middle by X, like the bubble of a spirit level.
//   Temperature (I2C, SCL = clock / (4 * I2C_DIV), address 0x4B): every poll the temperature register (0x00, two bytes, 13-bit mode, 1/16
//     degree C per step) is read and shown as "25.0C" on the right of the display; a missing acknowledge shows "----".
//   Microphone: M_CLK = clock / (2 * MIC_DIV) (2 MHz at 100 MHz), L/R select low, the data read on the rising edge.
//   Audio: with SW0 on, each microphone bit goes straight to the audio output (0 or released), so the board's filter turns the bit stream
//     back into sound; while BTNC is held, a BEEP_HZ sine (8-bit PWM at clock / 256) plays instead. AUD_SD is high (amplifier on) only then.
// Not run on the board (simulation fixture of the board-level simulator).
module sensor_demo #(
  parameter integer CLK_HZ      = 100000000,
  parameter integer SPI_DIV     = 50,
  parameter integer I2C_DIV     = 250,
  parameter integer POLL_CYCLES = 100000,
  parameter integer SCAN_BITS   = 15,
  parameter integer MIC_DIV     = 25,
  parameter integer BEEP_HZ     = 1000,
  parameter integer TILT_T      = 16
) (
  input  wire        clk,
  input  wire        sw0,
  input  wire        btnc,
  output wire [15:0] led,
  output wire        led16_r,
  output wire        led16_g,
  output wire        led16_b,
  output wire        led17_r,
  output wire        led17_g,
  output wire        led17_b,
  output wire [6:0]  seg,       // CA..CG, low = on
  output wire        dp,        // low = on
  output wire [7:0]  an,        // low = digit on
  output wire        tmp_scl,
  inout  wire        tmp_sda,
  output reg         acl_sclk = 1'b0,
  output reg         acl_mosi = 1'b0,
  output reg         acl_csn  = 1'b1,
  input  wire        acl_miso,
  output reg         m_clk    = 1'b0,
  input  wire        m_data,
  output wire        m_lrsel,
  output wire        aud_pwm,
  output wire        aud_sd
);
  // ---------------------------------------------------------------- sequencer: accelerometer set-up, then poll both sensors in turn
  reg  [2:0]  seq = 3'd0;               // 0 start-up wait, 1 write POWER_CTL, 2 wait, 3 read XYZ, 4 read temperature
  reg  [31:0] wait_cnt = 32'd0;
  reg         spi_go = 1'b0, i2c_go = 1'b0;
  wire        spi_done, i2c_done;
  reg  [39:0] spi_tx = 40'd0;
  reg  [5:0]  spi_bits = 6'd0;
  wire [39:0] spi_rx;
  reg  signed [7:0] ax = 8'sd0, ay = 8'sd0, az = 8'sd64;
  wire [15:0] i2c_rx;
  wire        i2c_ok;
  reg  [15:0] traw = 16'h0C80;          // 25.0 degrees C until the first read
  reg         tok  = 1'b1;
  always @(posedge clk) begin
    spi_go <= 1'b0;
    i2c_go <= 1'b0;
    case (seq)
      3'd0: if (wait_cnt == 32'd100) begin wait_cnt <= 32'd0; seq <= 3'd1; spi_tx <= {8'h0A, 8'h2D, 8'h02, 16'h0}; spi_bits <= 6'd24; spi_go <= 1'b1; end
            else wait_cnt <= wait_cnt + 32'd1;
      3'd1: if (spi_done) seq <= 3'd2;
      3'd2: if (wait_cnt >= POLL_CYCLES) begin wait_cnt <= 32'd0; seq <= 3'd3; spi_tx <= {8'h0B, 8'h08, 24'h0}; spi_bits <= 6'd40; spi_go <= 1'b1; end
            else wait_cnt <= wait_cnt + 32'd1;
      3'd3: if (spi_done) begin ax <= spi_rx[23:16]; ay <= spi_rx[15:8]; az <= spi_rx[7:0]; seq <= 3'd4; i2c_go <= 1'b1; end
      3'd4: if (i2c_done) begin tok <= i2c_ok; if (i2c_ok) traw <= i2c_rx; seq <= 3'd2; end
      default: seq <= 3'd0;
    endcase
  end

  // ---------------------------------------------------------------- SPI master, mode 0, most significant bit first
  reg [1:0]  sp_st = 2'd0;              // 0 idle, 1 select, 2 bits, 3 deselect
  reg [15:0] sp_cnt = 16'd0;
  reg [5:0]  sp_n = 6'd0;
  reg [39:0] sp_sh = 40'd0, sp_in = 40'd0;
  reg        sp_done = 1'b0;
  assign spi_done = sp_done;
  assign spi_rx   = sp_in;
  always @(posedge clk) begin
    sp_done <= 1'b0;
    if (sp_st == 2'd0) begin
      if (spi_go) begin sp_st <= 2'd1; sp_cnt <= 16'd0; sp_sh <= spi_tx; sp_n <= 6'd0; acl_csn <= 1'b0; acl_sclk <= 1'b0; end
    end else if (sp_cnt != SPI_DIV - 1) sp_cnt <= sp_cnt + 16'd1;
    else begin
      sp_cnt <= 16'd0;
      case (sp_st)
        2'd1: begin sp_st <= 2'd2; acl_mosi <= sp_sh[39]; end
        2'd2: if (!acl_sclk) begin acl_sclk <= 1'b1; sp_in <= {sp_in[38:0], acl_miso}; end
              else begin
                acl_sclk <= 1'b0;
                sp_sh <= {sp_sh[38:0], 1'b0};
                acl_mosi <= sp_sh[38];
                sp_n <= sp_n + 6'd1;
                if (sp_n == spi_bits - 6'd1) sp_st <= 2'd3;
              end
        default: begin acl_csn <= 1'b1; sp_st <= 2'd0; sp_done <= 1'b1; end
      endcase
    end
  end

  // ---------------------------------------------------------------- I2C master: write pointer 0x00, repeated start, read two bytes
  // 48 slots of four quarter-bit steps: S, 0x96, ack, 0x00, ack, Sr, 0x97, ack, MSB, ACK, LSB, NACK, P.
  reg [5:0]  ic_slot = 6'd0;
  reg [1:0]  ic_q = 2'd0;
  reg [15:0] ic_cnt = 16'd0;
  reg        ic_busy = 1'b0, ic_done = 1'b0, ic_ack = 1'b1;
  reg        scl_r = 1'b1, sda_r = 1'b1;  // sda_r = 0: pull SDA low, 1: release
  reg [15:0] ic_in = 16'd0;
  assign i2c_done = ic_done;
  assign i2c_rx   = ic_in;
  assign i2c_ok   = ic_ack;
  assign tmp_scl  = scl_r;
  assign tmp_sda  = sda_r ? 1'bz : 1'b0;
  localparam [7:0] A_W = 8'h96, A_R = 8'h97;
  // SDA wanted in a slot: 0 low, 1 released
  function sda_of(input [5:0] s, input [1:0] q);
    begin
      if (s == 6'd0 || s == 6'd19) sda_of = (q < 2'd2);               // (repeated) start: high, then low while SCL is high
      else if (s >= 6'd1  && s <= 6'd8)  sda_of = A_W[8 - s];
      else if (s >= 6'd10 && s <= 6'd17) sda_of = 1'b0;               // pointer 0x00
      else if (s >= 6'd20 && s <= 6'd27) sda_of = A_R[27 - s];
      else if (s == 6'd37) sda_of = 1'b0;                              // ACK after the first byte read
      else if (s == 6'd47) sda_of = (q >= 2'd2);                       // stop: low, then high while SCL is high
      else sda_of = 1'b1;                                              // acks from the sensor, bytes read, NACK
    end
  endfunction
  always @(posedge clk) begin
    ic_done <= 1'b0;
    if (!ic_busy) begin
      if (i2c_go) begin ic_busy <= 1'b1; ic_slot <= 6'd0; ic_q <= 2'd0; ic_cnt <= 16'd0; ic_ack <= 1'b1; end
    end else if (ic_cnt != I2C_DIV - 1) ic_cnt <= ic_cnt + 16'd1;
    else begin
      ic_cnt <= 16'd0;
      // this quarter's levels
      scl_r <= (ic_slot == 6'd47) ? (ic_q != 2'd0) : (ic_q == 2'd1 || ic_q == 2'd2);
      sda_r <= sda_of(ic_slot, ic_q);
      if (ic_q == 2'd2) begin                                          // SCL high: sample
        if (ic_slot == 6'd9 || ic_slot == 6'd18 || ic_slot == 6'd28) ic_ack <= ic_ack & (tmp_sda === 1'b0);
        if ((ic_slot >= 6'd29 && ic_slot <= 6'd36) || (ic_slot >= 6'd38 && ic_slot <= 6'd45)) ic_in <= {ic_in[14:0], tmp_sda !== 1'b0};
      end
      ic_q <= ic_q + 2'd1;
      if (ic_q == 2'd3) begin
        if (ic_slot == 6'd47) begin ic_busy <= 1'b0; ic_done <= 1'b1; scl_r <= 1'b1; sda_r <= 1'b1; end
        ic_slot <= ic_slot + 6'd1;
      end
    end
  end

  // ---------------------------------------------------------------- tilt: RGB LEDs and the bubble level
  localparam signed [7:0] T = TILT_T;
  wire flat = (ax <= T) && (ax >= -T) && (ay <= T) && (ay >= -T) && (az > 0);
  assign led16_r = ax >  T;
  assign led16_g = ay >  T;
  assign led16_b = flat;
  assign led17_r = ax < -T;
  assign led17_g = ay < -T;
  assign led17_b = az < 0;
  wire signed [8:0] bpos = 9'sd8 + (ax >>> 3);                         // 1 g = 64 counts = 8 LEDs
  wire [3:0] bidx = (bpos < 0) ? 4'd0 : (bpos > 15) ? 4'd15 : bpos[3:0];
  assign led = 16'd1 << bidx;

  // ---------------------------------------------------------------- temperature on the display: [-]dd.dC
  wire signed [12:0] t13  = traw[15:3];                                 // 1/16 degree C
  wire               tneg = t13 < 0;
  wire        [12:0] tabs = tneg ? -t13 : t13;
  wire        [16:0] t10  = (tabs * 10 + 8) >> 4;                       // tenths of a degree
  wire [3:0] d_tenth = t10 % 10, d_one = (t10 / 10) % 10, d_ten = (t10 / 100) % 10, d_hun = (t10 / 1000) % 10;
  reg [SCAN_BITS+2:0] scan = 0;
  always @(posedge clk) scan <= scan + 1'b1;
  wire [2:0] sel = scan[SCAN_BITS+2:SCAN_BITS];
  localparam [6:0] P_C = 7'h39, P_DASH = 7'h40, P_OFF = 7'h00;
  function [6:0] digit7(input [3:0] d);
    case (d)
      4'd0: digit7 = 7'h3f; 4'd1: digit7 = 7'h06; 4'd2: digit7 = 7'h5b; 4'd3: digit7 = 7'h4f; 4'd4: digit7 = 7'h66;
      4'd5: digit7 = 7'h6d; 4'd6: digit7 = 7'h7d; 4'd7: digit7 = 7'h07; 4'd8: digit7 = 7'h7f; default: digit7 = 7'h6f;
    endcase
  endfunction
  reg [6:0] pat;
  always @* begin
    if (!tok) pat = (sel <= 3'd3) ? P_DASH : P_OFF;
    else case (sel)
      3'd0: pat = P_C;
      3'd1: pat = digit7(d_tenth);
      3'd2: pat = digit7(d_one);
      3'd3: pat = (d_ten != 0 || d_hun != 0) ? digit7(d_ten) : P_OFF;
      3'd4: pat = (d_hun != 0) ? digit7(d_hun) : (tneg ? P_DASH : P_OFF);
      3'd5: pat = (d_hun != 0 && tneg) ? P_DASH : P_OFF;
      default: pat = P_OFF;
    endcase
  end
  assign seg = ~pat;
  assign dp  = !(tok && sel == 3'd2);
  assign an  = (pat != P_OFF || (tok && sel == 3'd2)) ? ~(8'd1 << sel) : 8'hff;

  // ---------------------------------------------------------------- microphone in, audio out
  reg [15:0] mc_cnt = 16'd0;
  reg        mic_bit = 1'b0;
  always @(posedge clk) begin
    if (mc_cnt == MIC_DIV - 1) begin
      mc_cnt <= 16'd0;
      m_clk  <= ~m_clk;
      if (!m_clk) mic_bit <= m_data;                                    // the rising edge of M_CLK: the left (L/R low) bit
    end else mc_cnt <= mc_cnt + 16'd1;
  end
  assign m_lrsel = 1'b0;
  reg [1:0] bsync = 2'b00, ssync = 2'b00;
  always @(posedge clk) begin bsync <= {bsync[0], btnc}; ssync <= {ssync[0], sw0}; end
  wire beep = bsync[1];
  wire pass = ssync[1];
  // sine of BEEP_HZ, 32 steps per period, 8-bit PWM at CLK_HZ / 256
  localparam [31:0] STEP = (64'd4294967296 * BEEP_HZ) / (CLK_HZ / 256);
  reg [7:0]  pwm_cnt = 8'd0, level = 8'd128;
  reg [31:0] phase = 32'd0;
  function [7:0] sine32(input [4:0] i);
    case (i)
      5'd0: sine32 = 8'd128; 5'd1: sine32 = 8'd153; 5'd2: sine32 = 8'd177; 5'd3: sine32 = 8'd199; 5'd4: sine32 = 8'd218; 5'd5: sine32 = 8'd234;
      5'd6: sine32 = 8'd245; 5'd7: sine32 = 8'd253; 5'd8: sine32 = 8'd255; 5'd9: sine32 = 8'd253; 5'd10: sine32 = 8'd245; 5'd11: sine32 = 8'd234;
      5'd12: sine32 = 8'd218; 5'd13: sine32 = 8'd199; 5'd14: sine32 = 8'd177; 5'd15: sine32 = 8'd153; 5'd16: sine32 = 8'd128; 5'd17: sine32 = 8'd103;
      5'd18: sine32 = 8'd79; 5'd19: sine32 = 8'd57; 5'd20: sine32 = 8'd38; 5'd21: sine32 = 8'd22; 5'd22: sine32 = 8'd11; 5'd23: sine32 = 8'd3;
      5'd24: sine32 = 8'd1; 5'd25: sine32 = 8'd3; 5'd26: sine32 = 8'd11; 5'd27: sine32 = 8'd22; 5'd28: sine32 = 8'd38; 5'd29: sine32 = 8'd57;
      default: sine32 = (i == 5'd30) ? 8'd79 : 8'd103;
    endcase
  endfunction
  always @(posedge clk) begin
    pwm_cnt <= pwm_cnt + 8'd1;
    if (pwm_cnt == 8'd255) begin phase <= phase + STEP; level <= sine32(phase[31:27]); end
  end
  wire high = beep ? (pwm_cnt < level) : pass ? mic_bit : 1'b0;
  assign aud_pwm = high ? 1'bz : 1'b0;                                   // never driven high (as in Digilent's demo)
  assign aud_sd  = beep | pass;
endmodule

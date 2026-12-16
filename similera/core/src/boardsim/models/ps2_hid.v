// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The board's USB HID host as a PS/2 keyboard (report 62) or mouse (report 72): the device side of the two open-drain lines, on the board
// clock with counters (no delays), so the same text runs in Icarus, Verilator's timing testbench and the fast path. Clock phase 40 us
// (12.5 kHz; the manual's table: 30 to 50 us), or 4 us with the fast option; data changes in the middle of the high phase. `mode`: bits 1..0
// 0 unplugged, 1 plugged, 2 plugged with the fast clock; bit 2 the mouse (else the keyboard); bit 3 the mouse may take the wheel (not the
// board). A change of bit 2 is unplugging one device and plugging the other. `pkt`: a new sequence number (bits 30..26) brings the PC's input:
// keyboard: a key's bytes (bits 25..24 count, then the third, second and first byte); mouse: a move (bits 25..23 the buttons middle, right,
// left; 22..19 dZ, 18..10 dY, 9..1 dX, two's complement; dY up is positive). Keyboard: host commands are answered FA (FE on a parity or
// stop-bit error), the byte after ED is the lock LEDs. Mouse: FF, F6, F5, F4, F3 <rate>, E8 <res>, F2, E9, FE as a generic PS/2 mouse; with
// bit 3, the rates C8, 64, 50 in a row make the ID 03 and the packets four bytes. Generic PS/2, not checked against the board's PIC24.
module similera_ps2_hid #(parameter integer CLK_HZ = 100000000, parameter integer MODE0 = 1) (input wire clk, inout wire ps2c, inout wire ps2d);
  integer mode = MODE0, pkt = 0;
  localparam integer PH = CLK_HZ / 25000, PHF = CLK_HZ / 250000;     // clock phase: 40 us, fast 4 us
  localparam integer QUIET = CLK_HZ / 10000, QUIETF = CLK_HZ / 100000; // both lines high before a byte: 100 us, fast 10 us
  localparam integer AA_T = CLK_HZ / 1000;                             // AA 1 ms after plugging in
  localparam integer RTS_T = CLK_HZ / 11111;                           // a request to send: clock low at least 90 us (a host holds 100 us)
  localparam integer QN = 16;
  localparam [2:0] OFF = 3'd0, IDLE = 3'd1, TXH = 3'd2, TXL = 3'd3, RXW = 3'd4, RXL = 3'd5, RXH = 3'd6;
  reg dc = 1'b0, dd = 1'b0;                 // 1: the model pulls the line low
  assign ps2c = dc ? 1'b0 : 1'bz;
  assign ps2d = dd ? 1'b0 : 1'bz;
  wire c = (ps2c !== 1'b0), d = (ps2d !== 1'b0);
  reg [7:0] q [0:QN-1];
  integer n = 0, i, cnt = 0, quiet = 0, clow = 0, aa = -1, bitn = 0, ph = PH;
  reg [2:0] st = OFF;
  reg [4:0] lastseq = 5'd0;
  reg [10:0] rx = 11'd0;
  reg mc = 1'b0, md = 1'b0, led_next = 1'b0;
  reg [2:0] leds = 3'd0;
  reg [7:0] b, last = 8'hAA;
  // the mouse
  reg mouse = 1'b0, wheel_ok = 1'b0, rep = 1'b0, moved = 1'b0;
  reg [7:0] rate = 8'd100, res = 8'd2, id = 8'd0, r0 = 8'd0, r1 = 8'd0, r2 = 8'd0;
  reg [1:0] arg = 2'd0;                     // the next host byte is the argument of 1: F3 (rate), 2: E8 (resolution)
  reg [2:0] btn = 3'd0;
  integer ax = 0, ay = 0, az = 0, x, y, z, scnt = 0, per;
  task push(input [7:0] v);
    begin
      if (n < QN) begin q[n] = v; n = n + 1; end
      else $display("SIMILERA ps2: the %0s's queue is full at %0t ps; byte %02h dropped", mouse ? "mouse" : "keyboard", $time, v);
    end
  endtask
  task push_front(input [7:0] v);
    begin
      if (n == QN) n = QN - 1;
      for (i = QN - 1; i > 0; i = i - 1) q[i] = q[i - 1];
      q[0] = v; n = n + 1;
    end
  endtask
  task pop;
    begin
      last = q[0];
      for (i = 0; i < QN - 1; i = i + 1) q[i] = q[i + 1];
      if (n > 0) n = n - 1;
    end
  endtask
  task mouse_defaults;
    begin rep = 1'b0; rate = 8'd100; res = 8'd2; arg = 2'd0; ax = 0; ay = 0; az = 0; moved = 1'b0; end
  endtask
  // a value limited to lo..hi (what is left stays for the next packet)
  function integer lim(input integer v, input integer lo, input integer hi);
    lim = (v > hi) ? hi : (v < lo) ? lo : v;
  endfunction
  // the level of bit k of a device-to-host word (0 start, 1..8 data, 9 odd parity, 10 stop)
  function bitv(input [7:0] v, input integer k);
    case (k) 0: bitv = 1'b0; 9: bitv = ~^v; 10: bitv = 1'b1; default: bitv = v[k - 1]; endcase
  endfunction
  always @(posedge clk) begin
    mc = dc; md = dd;
    ph = ((mode & 3) == 2) ? PHF : PH;
    wheel_ok = mode[3];
    if ((mode & 3) == 0 || (st != OFF && mode[2] != mouse)) begin
      // unplugged, or the other device plugged in instead (it starts from OFF at the next edge)
      if (st != OFF) begin st = OFF; mc = 1'b0; md = 1'b0; n = 0; led_next = 1'b0; leds = 3'd0; end
    end else begin
      if (st == OFF) begin st = IDLE; n = 0; aa = AA_T; quiet = 0; clow = 0; mouse = mode[2]; id = 8'd0; mouse_defaults; end
      // the PC's input
      if (pkt[30:26] != lastseq) begin
        lastseq = pkt[30:26];
        if (mouse) begin
          btn = pkt[25:23];
          ax = ax + $signed(pkt[9:1]); ay = ay + $signed(pkt[18:10]); az = az + $signed(pkt[22:19]);
          moved = 1'b1;
        end else begin
          if (pkt[25:24] >= 2'd1) push(pkt[7:0]);
          if (pkt[25:24] >= 2'd2) push(pkt[15:8]);
          if (pkt[25:24] == 2'd3) push(pkt[23:16]);
        end
      end
      if (aa > 0) aa = aa - 1;
      else if (aa == 0) begin if (mouse) push_front(8'h00); push_front(8'hAA); aa = -1; end
      // the mouse's packets: one per sample period (the rate set by F3; a tenth of the period with the fast clock) while reporting is on
      // and something changed; a move larger than a packet takes carries over to the next ones (the overflow bits stay 0); F4 and F5 clear the counters
      if (mouse) begin
        per = CLK_HZ / ((rate == 8'd0) ? 100 : rate);
        if ((mode & 3) == 2) per = per / 10;
        if (scnt > 0) scnt = scnt - 1;
        else if (rep && moved && aa < 0 && QN - n >= 4) begin
          scnt = per;
          x = lim(ax, -255, 255); y = lim(ay, -255, 255); z = lim(az, -8, 7);
          push({2'b00, y[8], x[8], 1'b1, btn});
          push(x[7:0]); push(y[7:0]);
          if (id == 8'd3) push(z[7:0]);
          ax = ax - x; ay = ay - y; az = (id == 8'd3) ? az - z : 0;
          moved = (ax != 0 || ay != 0 || az != 0);
        end
      end
      // the host: the clock line low for the request-to-send time (the model's own last low phase counts: a host may start its inhibit there)
      if (c) begin
        if (st == IDLE && !d && clow >= RTS_T) begin st = RXW; cnt = ph / 2; bitn = 0; rx = 11'd0; end
        clow = 0;
      end else clow = clow + 1;
      case (st)
        IDLE: begin
          if (c && d) quiet = quiet + 1; else quiet = 0;
          if (n > 0 && aa < 0 && quiet >= (((mode & 3) == 2) ? QUIETF : QUIET)) begin st = TXH; cnt = ph; bitn = 0; end
        end
        TXH: begin
          cnt = cnt - 1;
          if (cnt == ph / 2) md = ~bitv(q[0], bitn);
          if (cnt <= 0) begin
            if (!c) begin
              // inhibited by the host: before the parity bit the byte is sent again later, from the parity bit on it counts as sent
              md = 1'b0; quiet = 0; st = IDLE;
              if (bitn >= 9) pop;
            end else begin mc = 1'b1; st = TXL; cnt = ph; end
          end
        end
        TXL: begin
          cnt = cnt - 1;
          if (cnt <= 0) begin
            mc = 1'b0; bitn = bitn + 1;
            if (bitn == 11) begin md = 1'b0; pop; quiet = 0; st = IDLE; end
            else begin st = TXH; cnt = ph; end
          end
        end
        RXW: begin cnt = cnt - 1; if (cnt <= 0) begin st = RXL; cnt = ph; mc = 1'b1; end end
        RXL: begin
          cnt = cnt - 1;
          if (cnt <= 0) begin mc = 1'b0; st = RXH; cnt = ph; end
        end
        RXH: begin
          cnt = cnt - 1;
          if (cnt == ph / 2 && bitn < 10) begin rx[bitn] = d; bitn = bitn + 1; if (bitn == 10) md = 1'b1; end
          else if (cnt == ph / 2 && bitn == 10) bitn = 11;
          if (cnt <= 0) begin
            if (bitn < 11) begin st = RXL; cnt = ph; mc = 1'b1; end
            else begin
              // the acknowledge clock is over: release the data line and answer
              md = 1'b0; quiet = 0; st = IDLE; b = rx[7:0];
              if (rx[8] != ~^b || !rx[9]) begin
                $display("SIMILERA ps2: the host's byte %02h at %0t ps has a %0s error; the %0s answers FE", b, $time, rx[9] ? "parity" : "stop-bit", mouse ? "mouse" : "keyboard");
                push_front(8'hFE);
              end else if (!mouse) begin
                push_front(8'hFA);
                if (led_next) begin leds = b[2:0]; led_next = 1'b0; end
                else if (b == 8'hED) led_next = 1'b1;
              end else if (arg != 2'd0) begin
                if (arg == 2'd1) begin
                  rate = b; r2 = r1; r1 = r0; r0 = b;
                  if (wheel_ok && r2 == 8'hC8 && r1 == 8'h64 && r0 == 8'h50) id = 8'd3;
                end else res = b;
                arg = 2'd0; push_front(8'hFA);
              end else begin
                case (b)
                  8'hFF: begin n = 0; id = 8'd0; mouse_defaults; push_front(8'h00); push_front(8'hAA); push_front(8'hFA); end
                  8'hF6: begin mouse_defaults; push_front(8'hFA); end
                  8'hF5: begin rep = 1'b0; ax = 0; ay = 0; az = 0; moved = 1'b0; push_front(8'hFA); end
                  8'hF4: begin rep = 1'b1; ax = 0; ay = 0; az = 0; moved = 1'b0; push_front(8'hFA); end
                  8'hF3: begin arg = 2'd1; push_front(8'hFA); end
                  8'hE8: begin arg = 2'd2; push_front(8'hFA); end
                  8'hF2: begin push_front(id); push_front(8'hFA); end
                  8'hE9: begin push_front(rate); push_front(res); push_front({2'b00, rep, 2'b00, btn[0], btn[2], btn[1]}); push_front(8'hFA); end
                  8'hFE: push_front(last);
                  default: push_front(8'hFA);
                endcase
              end
            end
          end
        end
        default: st = IDLE;
      endcase
    end
    dc <= mc; dd <= md;
  end
endmodule

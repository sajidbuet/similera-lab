// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// VGA monitor, own capture model for the board simulation. It reads the twelve colour bits {R3..R0, G3..G0, B3..B0} and the two sync lines.
// The sync pulse of each line is its shorter level (before both vertical levels have been seen, a level that lasted more than 50 lines was the
// idle one). The line period is the time between two horizontal pulse starts; the lines per frame, the pulses between two vertical pulse
// starts. A mode of the table is chosen by its line frequency (within @TOL@ of it) and, from the second frame on, its lines per frame. In a
// known mode each visible pixel is sampled in its middle, counted from the start of the horizontal pulse before it (pulse, back porch, then
// the pixels); the first row follows the vertical pulse and back porch. Each frame goes to DIR/f<n>.txt (a row per line, three hex digits per
// pixel), then the line "frame n t_ns mode" to DIR/index.txt; timing not in the table gives "unknown t_ns lines line_hz". Not modelled: the
// analogue levels, a monitor's own tolerance, interlaced modes, a vertical pulse that starts after the horizontal pulse of its line.
module similera_vga #(parameter DIR = "board_vga") (input wire [11:0] rgb, input wire hs, input wire vs);
  realtime h_last = 0.0, h_hi = 0.0, h_lo = 0.0, h_start = -1.0, line = 0.0;
  realtime v_last = 0.0, v_hi = 0.0, v_lo = 0.0, d = 0.0, t0 = 0.0, tp = 0.0, khz = 0.0;
  reg hl = 1'bx, vl = 1'bx;
  integer hcnt = 0, vt = 0, vframes = 0, v_new = 0;
  integer mode = -1, W = 0, H = 0, HT = 1, HSB = 0, VSB = 0;
  integer k = 0, y = 0, x = 0, n = 0, fd = 0, ix = 0, fno = -1;
  reg [8*1024-1:0] name;
  event line_ev;
  task pick(input integer m, input integer w, input integer h, input integer ht, input integer hsb, input integer vtt, input integer vsb, input real f);
    if (mode < 0 && khz > (1.0 - @TOL@) * f && khz < (1.0 + @TOL@) * f && (vframes < 2 || vt == vtt)) begin
      mode = m; W = w; H = h; HT = ht; HSB = hsb; VSB = vsb;
    end
  endtask
  always @(hs) if (hs === 1'b0 || hs === 1'b1) begin
    if (hl === 1'b1) h_hi = $realtime - h_last; else if (hl === 1'b0) h_lo = $realtime - h_last;
    hl = hs; h_last = $realtime;
    if (h_hi > 0.0 && h_lo > 0.0 && hs === (h_hi < h_lo)) begin
      if (h_start >= 0.0) line = $realtime - h_start;
      h_start = $realtime; hcnt = hcnt + 1;
      -> line_ev;
    end
  end
  always @(vs) if (vs === 1'b0 || vs === 1'b1) begin
    d = $realtime - v_last;
    if (vl === 1'b1) v_hi = d; else if (vl === 1'b0) v_lo = d;
    vl = vs; v_last = $realtime;
    if ((v_hi > 0.0 && v_lo > 0.0) ? (vs === (v_hi < v_lo)) : (line > 0.0 && d > 50.0 * line)) begin
      vt = hcnt; hcnt = 0; vframes = vframes + 1; v_new = 1;
    end
  end
  always @(line_ev) begin
    t0 = h_start;
    #0.001;  // after a vertical pulse that starts at the same time
    if (v_new) begin
      v_new = 0; k = 0; mode = -1;
      khz = (line > 0.0) ? 1.0e6 / line : 0.0;
    // MODES
      if (mode >= 0) begin fno = n; n = n + 1; end
      else begin
        fno = -1;
        if (vframes >= 2) begin
          $sformat(name, "%s/index.txt", DIR); ix = $fopen(name, "a");
          if (ix != 0) begin $fwrite(ix, "unknown %0d %0d %0d\n", $rtoi($realtime), vt, $rtoi(khz * 1000.0)); $fclose(ix); end
        end
      end
    end else k = k + 1;
    y = k + 1 - VSB;
    if (fno >= 0 && line > 0.0 && y >= 0 && y < H) begin
      tp = line / HT;
      if (y == 0) begin
        if (fd != 0) $fclose(fd);
        $sformat(name, "%s/f%0d.txt", DIR, fno); fd = $fopen(name, "w");
      end
      if (fd != 0) begin
        for (x = 0; x < W; x = x + 1) begin
          #(t0 + (HSB + x + 0.5) * tp - $realtime);
          $fwrite(fd, "%h", rgb);
        end
        $fwrite(fd, "\n");
        if (y == H - 1) begin
          $fclose(fd); fd = 0;
          $sformat(name, "%s/index.txt", DIR); ix = $fopen(name, "a");
          if (ix != 0) begin $fwrite(ix, "frame %0d %0d %0d\n", fno, $rtoi($realtime), mode); $fclose(ix); end
        end
      end
    end
  end
endmodule

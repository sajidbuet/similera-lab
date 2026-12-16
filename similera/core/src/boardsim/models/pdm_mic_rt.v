// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// PDM microphone for Verilator: the model above, with the sample count, the rate and the loop read at run time (+similera_mic_n,
// +similera_mic_rate, +similera_mic_loop) so that one compiled program serves every run, at most MAXN samples. The source and the
// generator's values are set at run time: by the stimulus or control file in the timing testbench; in the harness they are input ports
// (`parts::MIC_HEAD_H` replaces the first two lines).
module similera_pdm_mic_rt #(parameter integer MAXN = 2097152, parameter FILE = "") (input wire clk, input wire lrsel, output reg data);
  integer src = 0, shape = 0, level = 0, hz = 100000, tohz = 100000, dur_us = 0, lg = 0, seg = 0;
  reg [15:0] mem [0:MAXN - 1];
  integer acc = 0, x = 0, idx = 0, gi = 0, last = 0, seen = 0, tfd = 0, N = 0, RATE = 48000, LOOP = 0;
  real ph = 0.0, t0 = 0.0, f = 0.0, u = 0.0, v = 0.0;
  reg [8*512-1:0] tname;
  initial begin
    data = 1'b0;
    if (!$value$plusargs("similera_mic_n=%d", N)) N = 0;
    if (!$value$plusargs("similera_mic_rate=%d", RATE)) RATE = 48000;
    LOOP = $test$plusargs("similera_mic_loop") ? 1 : 0;
    if (N > MAXN) N = MAXN;
    if (N > 0) $readmemh(FILE, mem, 0, N - 1);
    if ($value$plusargs("similera_mic_trace=%s", tname)) tfd = $fopen(tname, "w");
  end
  // one step per microphone clock; the generator makes a new sample when the 48 kHz index changes (a gated clock skips indices, the phase
  // advances by all of them); the sample is held between indices. +similera_mic_trace=<file> writes each new sample (flushed at once: a live
  // run ends when its process is stopped)
  task step; begin
    if (src == 2) begin
      if (seg != seen) begin seen = seg; t0 = $realtime; if (tfd != 0) begin $fwrite(tfd, "seg %0d %0.3f\n", seg, t0); $fflush(tfd); end end
      gi = $rtoi($realtime * 48000.0 / 1.0e9);
      if (gi != last) begin
        u = (dur_us <= 0) ? 1.0 : (gi * 1.0e9 / 48000.0 - t0) / (dur_us * 1000.0);
        if (u < 0.0) u = 0.0;
        if (u > 1.0) u = 1.0;
        f = (lg != 0) ? hz * $pow(1.0 * tohz / hz, u) : hz + (tohz - hz) * u;
        ph = ph + f / 100.0 * (gi - last) / 48000.0;
        ph = ph - $floor(ph);
        if (shape != 0) x = (ph < 0.5) ? level : -level;
        else begin v = level * $sin(6.283185307179586 * ph); x = $rtoi(v + ((v >= 0.0) ? 0.5 : -0.5)); end
        last = gi;
        if (tfd != 0) begin $fwrite(tfd, "%0d %0d\n", gi, x); $fflush(tfd); end
      end
    end else begin
      idx = $rtoi($realtime * RATE / 1.0e9);
      x = (src == 1 && N > 0 && (LOOP != 0 || idx < N)) ? $signed(mem[(LOOP != 0) ? idx % N : idx]) : 0;
      if (tfd != 0 && src == 1 && idx != gi) begin gi = idx; $fwrite(tfd, "w %0d %0d\n", idx, x); $fflush(tfd); end
    end
    data = (acc >= 0);
    acc = acc + x - (data ? 32767 : -32767);
  end endtask
  always @(negedge clk) if (lrsel !== 1'b1) step;
  always @(posedge clk) if (lrsel === 1'b1) step;
endmodule

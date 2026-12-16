// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// PDM microphone (ADMP421-like), own behavioural model for the board simulation: a first-order sigma-delta modulator of the sound, one bit
// per microphone clock. With L/R select low the design reads the bit at the rising edge, so the model changes it at the falling edge (and
// the other way round with L/R select high). Not modelled: the microphone's own frequency response, noise, start-up time, the clock range.
// The sound (report 71): src 0 silence; 1 the samples of a WAV file (FILE, N samples at RATE per second, 16-bit two's complement; LOOP = 1,
// live runs, repeats them); 2 the generator, a sine or a square (shape) of amplitude level, 48 000 samples a second, its frequency from the
// current segment: hz to tohz (0.01 Hz) over dur_us, linear or logarithmic (lg), timed from when the segment number seg changed. The values
// at time 0 are parameters; the testbench sets later segments.
module similera_pdm_mic #(parameter integer N = 0, parameter integer RATE = 48000, parameter integer LOOP = 0, parameter FILE = "",
    parameter integer SRC0 = 0, parameter integer SHAPE0 = 0, parameter integer LEVEL0 = 0, parameter integer HZ0 = 100000, parameter integer TOHZ0 = 100000,
    parameter integer DUR0 = 0, parameter integer LOG0 = 0, parameter integer SEG0 = 0) (input wire clk, input wire lrsel, output reg data);
  integer src = SRC0, shape = SHAPE0, level = LEVEL0, hz = HZ0, tohz = TOHZ0, dur_us = DUR0, lg = LOG0, seg = SEG0;
  reg [15:0] mem [0:(N > 0 ? N - 1 : 0)];
  integer acc = 0, x = 0, idx = 0, gi = 0, last = 0, seen = 0, tfd = 0;
  real ph = 0.0, t0 = 0.0, f = 0.0, u = 0.0, v = 0.0;
  reg [8*512-1:0] tname;
  initial begin
    data = 1'b0;
    if (N > 0) $readmemh(FILE, mem);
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

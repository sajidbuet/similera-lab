# format: 1
# name: VGA timing for the board and Board Simulation
# lang: v
# description: 640x480 at 60 Hz on the board, SIMILERA's fast 320x240 simulation mode in Board Simulation (SIM), with the pixel in a 320 or 640 wide layout
# placement: file
# test: elab
# top: video_timing
# param: module | Module name | ident | video_timing
---
// {{module}}: VGA timing for a design that runs on the board and, fast, in SIMILERA's board simulation (own code, a template of SIMILERA; the
// samples Logo breaker and Lab station use it as dm_video).
//
// A board simulator works through every clock of the design, so a picture of 800 x 525 pixels costs 420 000 clocks a frame to simulate, and
// at about a million clocks a second of simulation that is two or three frames a second. SIMILERA's board simulator also accepts a 320x240
// "simulation mode" that no monitor takes: a pixel every clock and short blanking, 360 x 250 = 90 000 clocks a frame, 4.7 times fewer. This module gives either timing from one parameter, and the pixel in the design's own layout, so the
// rest of the design does not change between the two:
//   SIM = 0 (the board): 640x480 at 60 Hz, 800 x 525 pixels a frame, a pixel every clock of `clk` (run `clk` at 25 MHz from an MMCM:
//                        59.5 frames a second; the standard's pixel clock is 25.175 MHz, which monitors accept);
//   SIM = 1 (Board Simulation): the 320x240 simulation mode, a pixel every clock (100 MHz there).
// The layout is LW x (LW * 3 / 4) pixels, LW = 320 or 640. Each screen pixel shows layout pixel (x, y):
//   LW = 320: on the board every layout pixel is 2x2 screen pixels; in simulation one pixel;
//   LW = 640: on the board one pixel; in simulation every second layout pixel of every second line (the layout at half size; a one-pixel
//             line on an odd x or y is not seen there, so draw such lines two pixels wide, or at both k and k - 1, when they matter).
// In a design, set SIM from the define that SIMILERA's board simulator sets:
//   `ifdef SIMILERA_BOARD_SIM  localparam integer SIM = 1;  `else  localparam integer SIM = 0;  `endif
// The outputs are for the current clock: register the colour and delay hs_n / vs_n by the same number of clocks.
module {{module}} #(
  parameter integer SIM = 0,
  parameter integer LW = 320                          // the layout's width: 320 or 640
) (
  input  wire       clk,
  output reg  [9:0] hc = 10'd0,                       // the screen pixel's column and line, counting the blanking too
  output reg  [9:0] vc = 10'd0,
  output wire [9:0] x,                                // the layout pixel (meaningful when vis)
  output wire [9:0] y,
  output wire [9:0] yn,                               // the layout line drawn next: y during a line's visible part, the next line's after it
  output wire       vis,                              // a visible pixel
  output wire       ftick,                            // one clock a frame, just after the visible part
  output wire       eol,                              // the last clock of a line
  output wire       eof,                              // the last clock of a frame
  output wire       hs_n,                             // the sync pulses for this pixel (low-active)
  output wire       vs_n
);
  // each line: HA visible pixels, front porch HFP, sync pulse HSW, back porch HBP (HT in all); each frame: VA, VFP, VSW, VBP lines (VT)
  localparam integer HA = SIM ? 320 : 640, HFP = SIM ? 8 : 16, HSW = SIM ? 16 : 96, HBP = SIM ? 16 : 48, HT = HA + HFP + HSW + HBP;   // 360 / 800
  localparam integer VA = SIM ? 240 : 480, VFP = SIM ? 2 : 10, VSW = 2, VBP = SIM ? 6 : 33, VT = VA + VFP + VSW + VBP;                // 250 / 525
  assign eol = hc == HT - 1;
  assign eof = eol && vc == VT - 1;
  always @(posedge clk) begin
    if (eol) begin hc <= 10'd0; vc <= (vc == VT - 1) ? 10'd0 : vc + 10'd1; end
    else hc <= hc + 10'd1;
  end
  assign vis = hc < HA && vc < VA;
  assign ftick = hc == 10'd0 && vc == VA;
  assign hs_n = ~(hc >= HA + HFP && hc < HA + HFP + HSW);
  assign vs_n = ~(vc >= VA + VFP && vc < VA + VFP + VSW);
  // screen to layout: LW / HA is 1/2 (the board, LW 320), 1, or 2 (simulation, LW 640)
  wire [9:0] vnext = (hc < HA) ? vc : vc + 10'd1;
  function [9:0] lay(input [9:0] s);
    lay = (LW == HA) ? s : (LW < HA) ? s >> 1 : {s[8:0], 1'b0};
  endfunction
  assign x = lay(hc);
  assign y = lay(vc);
  assign yn = lay(vnext);
endmodule

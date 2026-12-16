// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// XADC demo (report 66): the XADC read over its DRP. Every 256 clocks the design reads 00h (temperature) and 13h (VAUX3, the JXADC1/7
// pair) in turn; LED[11:0] show the 12-bit result of 13h (SW0 up) or 00h (SW0 down), LED[15:12] the low bits of CHANNEL.
// MODE 0: default mode (the XADC's own sequence: calibration, temperature, VCCINT, VCCAUX, VCCBRAM, averaging 16; 13h is not converted)
// MODE 1: single channel VAUX3        MODE 2: continuous sequence temperature + VAUX3        MODE 3: event mode on VAUX3, CONVST at 10 kHz
// The clock divider is 4 in every mode (ADCCLK 25 MHz).
module xadc_demo #(parameter integer MODE = 1) (
    input wire CLK100MHZ,
    input wire vauxp3,
    input wire vauxn3,
    input wire SW0,
    output reg [15:0] LED = 16'h0000
);
    localparam [15:0] I40 = (MODE == 1) ? 16'h0013 : (MODE == 3) ? 16'h0213 : 16'h0000;
    localparam [15:0] I41 = (MODE == 1 || MODE == 3) ? 16'h310F : (MODE == 2) ? 16'h210F : 16'h0000;
    localparam [15:0] I48 = (MODE == 2) ? 16'h0100 : 16'h0000;
    localparam [15:0] I49 = (MODE == 2) ? 16'h0008 : 16'h0000;
    wire [15:0] dout;
    wire drdy, eoc, eos, busy;
    wire [4:0] channel;
    reg den = 1'b0;
    reg [6:0] addr = 7'h00;
    reg [7:0] cnt = 8'd0;
    reg [13:0] ev = 14'd0;
    reg convst = 1'b0;
    reg [15:0] r00 = 16'h0000, r13 = 16'h0000;
    XADC #(.INIT_40(I40), .INIT_41(I41), .INIT_42(16'h0400), .INIT_48(I48), .INIT_49(I49)) xadc_i (
        .DCLK(CLK100MHZ), .DEN(den), .DWE(1'b0), .DADDR(addr), .DI(16'h0000), .DO(dout), .DRDY(drdy), .RESET(1'b0),
        .CONVST(convst), .CONVSTCLK(1'b0), .VP(1'b0), .VN(1'b0),
        .VAUXP({12'h000, vauxp3, 3'b000}), .VAUXN({12'h000, vauxn3, 3'b000}),
        .ALM(), .OT(), .CHANNEL(channel), .MUXADDR(), .EOC(eoc), .EOS(eos), .BUSY(busy), .JTAGBUSY(), .JTAGLOCKED(), .JTAGMODIFIED());
    always @(posedge CLK100MHZ) begin
        cnt <= cnt + 1'b1;
        den <= (cnt == 8'd0);
        if (cnt == 8'd255) addr <= (addr == 7'h00) ? 7'h13 : 7'h00;
        if (drdy) begin if (addr == 7'h00) r00 <= dout; else r13 <= dout; end
        ev <= (ev == 14'd9999) ? 14'd0 : ev + 1'b1;
        convst <= (MODE == 3) && (ev == 14'd0);
        LED <= {channel[3:0], SW0 ? r13[15:4] : r00[15:4]};
    end
endmodule

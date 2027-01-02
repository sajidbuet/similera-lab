// NAME.v -- a full adder: three bits in, their sum in two bits out.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The Breadboard tab holds the same circuit made of a 7486, a 7408 and a 7432. Its Truth table page compares the two.
module NAME (
    input  wire A,
    input  wire B,
    input  wire Cin,
    output wire S,
    output wire Cout
);
    wire half = A ^ B;                  // the sum without the carry

    assign S    = half ^ Cin;
    assign Cout = (A & B) | (half & Cin);
endmodule

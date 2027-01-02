// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Reference design that must fail in synthesis: the module `not_there` does not exist.
module broken (input wire clk, output wire [3:0] led);
    not_there u0 (.clk(clk), .led(led));
endmodule

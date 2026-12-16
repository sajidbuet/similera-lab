// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Review design: the sensor demo and the VGA demo side by side (shared clock, SW0 and BTNC), so the sensor panel shows every section.
module board_demo #(
    parameter integer MODE = 0, parameter integer SPI_DIV = 50, parameter integer I2C_DIV = 250,
    parameter integer POLL_CYCLES = 100000, parameter integer SCAN_BITS = 15
) (
    input  wire clk, input wire sw0, input wire btnc,
    output wire [15:0] led, output wire led16_r, output wire led16_g, output wire led16_b, output wire led17_r, output wire led17_g, output wire led17_b,
    output wire [6:0] seg, output wire dp, output wire [7:0] an,
    output wire tmp_scl, inout wire tmp_sda, output wire acl_sclk, output wire acl_mosi, output wire acl_csn, input wire acl_miso,
    output wire m_clk, input wire m_data, output wire m_lrsel, output wire aud_pwm, output wire aud_sd,
    output wire [3:0] vga_r, output wire [3:0] vga_g, output wire [3:0] vga_b, output wire vga_hs, output wire vga_vs
);
    sensor_demo #(.SPI_DIV(SPI_DIV), .I2C_DIV(I2C_DIV), .POLL_CYCLES(POLL_CYCLES), .SCAN_BITS(SCAN_BITS)) s (
        .clk(clk), .sw0(sw0), .btnc(btnc), .led(led), .led16_r(led16_r), .led16_g(led16_g), .led16_b(led16_b), .led17_r(led17_r), .led17_g(led17_g), .led17_b(led17_b),
        .seg(seg), .dp(dp), .an(an), .tmp_scl(tmp_scl), .tmp_sda(tmp_sda), .acl_sclk(acl_sclk), .acl_mosi(acl_mosi), .acl_csn(acl_csn), .acl_miso(acl_miso),
        .m_clk(m_clk), .m_data(m_data), .m_lrsel(m_lrsel), .aud_pwm(aud_pwm), .aud_sd(aud_sd));
    vga_demo #(.MODE(MODE)) v (.clk(clk), .sw0(sw0), .btnc(btnc), .vga_r(vga_r), .vga_g(vga_g), .vga_b(vga_b), .vga_hs(vga_hs), .vga_vs(vga_vs));
endmodule

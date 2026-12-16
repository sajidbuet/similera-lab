# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Pins of the Nexys A7-100T (from the board pack): clock, ETH_RSTN, ETH_MDC, ETH_MDIO and LED0 (report 68; no ETH_REFCLK).
set_property PACKAGE_PIN E3 [get_ports CLK100MHZ]
set_property IOSTANDARD LVCMOS33 [get_ports CLK100MHZ]
create_clock -period 10.000 [get_ports CLK100MHZ]
set_property PACKAGE_PIN C9 [get_ports ETH_MDC]
set_property IOSTANDARD LVCMOS33 [get_ports ETH_MDC]
set_property PACKAGE_PIN A9 [get_ports ETH_MDIO]
set_property IOSTANDARD LVCMOS33 [get_ports ETH_MDIO]
set_property PACKAGE_PIN B3 [get_ports ETH_RSTN]
set_property IOSTANDARD LVCMOS33 [get_ports ETH_RSTN]
set_property PACKAGE_PIN H17 [get_ports {LED[0]}]
set_property IOSTANDARD LVCMOS33 [get_ports {LED[0]}]

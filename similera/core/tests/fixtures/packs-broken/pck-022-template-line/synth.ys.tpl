{read_sources}
synth_xilinx -flatten -top {top} -run :prepare
proc
flatten
tribuf -logic
synth_xilinx -flatten -top {top} -run prepare:map_luts
opt_expr -mux_undef -noclkinv
abc -luts 2:2,3,6:5,10,20
clean
xilinx_srl -fixed -minlen 3
techmap -map +/xilinx/lut_map.v -map +/xilinx/cells_map.v -D LUT_WIDTH=6
xilinx_dffopt
opt_lut_ins -tech xilinx
synth_xilinx -run finalize:
tee -q -o {stat} stat
write_json {json}

!echo hello

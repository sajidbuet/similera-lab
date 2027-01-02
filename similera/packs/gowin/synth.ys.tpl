{read_sources}
synth_gowin {settings.synth} -top {top} -run :map_luts
abc -lut 4
clean
synth_gowin {settings.synth} -top {top} -run map_cells:
tee -q -o {stat} stat
write_json {json}

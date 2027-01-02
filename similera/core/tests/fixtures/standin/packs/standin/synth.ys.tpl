{read_sources}
synth -flatten -top {top}
tee -q -o {stat} stat
write_json {json}

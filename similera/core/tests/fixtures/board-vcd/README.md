# Stored board-level simulation runs (report 55 slice B3)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

These are VCD files written by real runs of the board-level simulator, kept so that the replay tests are fast and deterministic. Each was made on
2026-12-06 with the release `similera-cli`, the rc.3 bundle's Icarus (`C:\Research\rc3\similera-rc3`), and a copy of the fixture project (runs
write `build/` and `runs/` into the project folder). The command output is stored in `docs/research/measurements/v2-board/b3/`.

| File | Project | Command | Wall time |
|---|---|---|---|
| `led4-900ms.vcd` | `../led4` | `similera-cli board-sim <copy> --run 900ms --run-sim --bundle <bundle>` | 572.3 s (run beside cargo builds; 0.16 million cycles per second) |
| `mini-cpu-2ms.vcd` | `../mini-cpu` | `similera-cli board-sim <copy> --run 2ms --param SLOW_BITS=8 --param DEBOUNCE_CYCLES=16 --run-sim --bundle <bundle>` | 5.45 s (beside a build) |

| `uart-hi-700us.vcd` | `../uart-hi` | `similera-cli board-sim <copy> --run 700us --send ok@300us --run-sim --bundle <bundle>` (slice U; output in `docs/research/measurements/v2-board/u/`) | 0.22 s simulation, 0.19 s compile |
| `pmod-demo-jb1.vcd` | `../pmod-demo` | `similera-cli board-sim <copy> --run 200us --set jb1=1@0 --run-sim` (2026-12-08, report 63; `SIMILERA_BUNDLE` set to the rc.3 bundle) | 0.19 s simulation, 0.35 s compile |
| `pmod-demo-jb1-vlt.vcd` | `../pmod-demo` | the same with `--engine verilator` (Verilator fast path; 2026-12-08, report 63 step B) | 0.35 s simulation, 5.5 s compile |

Tests that read them: `boardsim::tests::replay_of_led4_reads_bits_and_changes_from_the_vcd` (core), and in the GUI
`ui_board::tests::gs21_acceptance_1_and_5_led4_picture_equals_the_vcd_at_five_cursor_times` and
`ui_board::tests::gs21_acceptance_2_mini_cpu_shows_5_9_12_14_15_then_halt`; for `uart-hi-700us.vcd`,
`boardsim::tests::stored_uart_hi_run_decodes_as_hi_then_the_echo` and `ui_board::tests::gs21u_the_serial_rows_show_hi_then_the_echo_up_to_the_cursor`;
for `pmod-demo-jb1.vcd`, `ui_board::tests::pmod_dots_show_the_run_and_open_in_waveform_cuts_a_window`; for both pmod-demo runs,
`ui_board::tests::strip_b1_rows_equal_the_counter_in_icarus_and_verilator`.

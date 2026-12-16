// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// `similera-cli load` (D2XX backend, DEC-103) without hardware: the model backend `d2xx-sim` end to end, and the hardware backend on a PC where
// no board answers (the result is a clean failure with an LDR id, never a panic and never a driver change).
use similera_core::cli;
use similera_loader::bitfile;
use std::path::PathBuf;

fn run(args: &[&str]) -> i32 { cli::run(args.iter().map(|s| s.to_string()).collect()) }

fn project(tag: &str, part: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-d2xxcli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("build")).unwrap();
    std::fs::write(d.join("top.v"), "module top(input wire clk, output wire led); assign led = clk; endmodule\n").unwrap();
    std::fs::write(d.join("similera.proj"), format!("format=1\nname=t\npart={part}\ntop=top\ndesign=top.v\n")).unwrap();
    std::fs::write(d.join("build").join("top.bit"), bitfile::build("t", part, "d", "t", &bitfile::fake_config_data(5000))).unwrap();
    d
}

fn commands(d: &PathBuf) -> Vec<String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d.join("runs")).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    std::fs::read_to_string(v.pop().unwrap().join("commands.jsonl")).unwrap().lines().map(|s| s.to_string()).collect()
}

#[test]
fn simulated_detect_and_load_end_to_end() {
    let d = project("sim", "xc7a100tcsg324-1");
    let dir = d.display().to_string();
    let bit = d.join("build").join("top.bit").display().to_string();
    assert_eq!(run(&["load", "--detect", "--backend", "d2xx-sim", "--project", &dir]), 0);
    assert_eq!(run(&["load", "--bit", &bit, "--backend", "d2xx-sim", "--project", &dir]), 0);
    let l = commands(&d);
    assert!(l.iter().all(|x| x.contains("\"tool\":\"d2xx\"")), "every step is logged as the d2xx tool: {l:?}");
    assert!(l.iter().any(|x| x.contains(&bit.replace('\\', "/")) || x.contains("top.bit")), "{l:?}");
}

#[test]
fn simulated_load_refuses_a_part_mismatch_without_sending() {
    let d = project("mismatch", "xc7a35tcsg324-1");
    let bit = d.join("build").join("top.bit").display().to_string();
    // the model chip is an xc7a100t, the project is an xc7a35t: the guard refuses (exit 4), nothing is loaded
    assert_eq!(run(&["load", "--bit", &bit, "--backend", "d2xx-sim", "--project", &d.display().to_string()]), 4);
}

#[test]
fn unknown_backend_and_missing_arguments_are_usage_errors() {
    assert_eq!(run(&["load", "--detect", "--backend", "nope"]), 2);
    assert_eq!(run(&["load"]), 2);
}

/// Ignored by default: with a board plugged in this test would open its JTAG channel (a read of the IDCODE; no write to flash or the FPGA).
/// Run it on purpose with `cargo test --release -p similera-core --test d2xx_cli -- --ignored` (tests/hw/d2xx-loader.md, step 2).
#[test]
#[ignore]
fn hardware_backend_fails_cleanly_when_no_board_answers() {
    // With no board the exit is 4; with a free board it is 0. Either way: no panic.
    let code = run(&["load", "--detect", "--backend", "d2xx"]);
    assert!(code == 0 || code == 4, "exit {code}");
}

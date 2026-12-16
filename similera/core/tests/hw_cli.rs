// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance for the programmer CLI without hardware (spec 4.1 checks 2 and 3, `fake-ofl`): exit codes of `similera-cli detect` and
// `similera-cli program` with stored loader texts, and the command log of a refused program.
use similera_core::cli;
use std::path::{Path, PathBuf};

fn fx(name: &str) -> String { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("hw").join(name).display().to_string() }
fn run(args: &[&str]) -> i32 { cli::run(args.iter().map(|s| s.to_string()).collect()) }
fn project(tag: &str, part: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-hwcli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("build")).unwrap();
    std::fs::write(d.join("top.v"), "module top(input wire clk, output wire led); assign led = clk; endmodule\n").unwrap();
    std::fs::write(d.join("similera.proj"), format!("format=1\nname=t\npart={part}\ntop=top\ndesign=top.v\n")).unwrap();
    std::fs::write(d.join("build").join("top.bit"), b"fake bitstream").unwrap();
    d
}
fn lines(d: &Path) -> Vec<String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d.join("runs")).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    std::fs::read_to_string(v.pop().unwrap().join("commands.jsonl")).unwrap().lines().map(|s| s.to_string()).collect()
}

#[test]
fn detect_exit_codes_with_stored_texts() {
    assert_eq!(run(&["detect", "--fake", &fx("detect_ready_2026-12-03.txt"), "--fake-scan", &fx("scan_ready_2026-12-03.txt")]), 0);
    assert_eq!(run(&["detect", "--fake", &fx("detect_ready_k1.txt")]), 0);
    assert_eq!(run(&["detect", "--fake", &fx("detect_noboard.txt"), "--fake-scan", &fx("scan_empty.txt")]), 4);
    assert_eq!(run(&["detect", "--fake", &fx("detect_wrongdriver.txt")]), 4);
    assert_eq!(run(&["detect", "--fake", &fx("does-not-exist.txt")]), 2);
}

#[test]
fn no_fpga_on_the_chain_is_not_ready_and_refuses_a_load() {
    // real capture 2026-12-04: the USB chip is listed, --detect prints only its frequency line: state NoFpgaOnChain (HW-006), exit 4
    assert_eq!(run(&["detect", "--fake", &fx("detect_nofpga_2026-12-04.txt"), "--fake-scan", &fx("scan_nofpga_2026-12-04.txt")]), 4);
    let d = project("nofpga", "xc7a100tcsg324-1");
    let bit = d.join("build").join("top.bit").display().to_string();
    assert_eq!(run(&["program", &bit, "--project", &d.display().to_string(), "--fake-detect", &fx("detect_nofpga_2026-12-04.txt"), "--fake-scan", &fx("scan_nofpga_2026-12-04.txt")]), 4);
    let l = lines(&d);
    assert!(l.iter().all(|x| !x.contains("top.bit")), "no bitstream command was recorded: {l:?}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn detect_without_a_bundle_exits_3() {
    assert_eq!(run(&["detect", "--bundle", "Z:/no/such/bundle"]), 3);
}

#[test]
fn program_refuses_before_any_load_command() {
    // 100T board, 50T project: refused (exit 4), the command log has the scan and detect lines and no line with the bitstream
    let d = project("mismatch", "xc7a50tcsg324-1");
    let bit = d.join("build").join("top.bit").display().to_string();
    let c = run(&["program", &bit, "--project", &d.display().to_string(), "--fake-detect", &fx("detect_ready_2026-12-03.txt"), "--fake-scan", &fx("scan_ready_2026-12-03.txt")]);
    assert_eq!(c, 4);
    let l = lines(&d);
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(l.iter().any(|x| x.contains("--detect")));
    assert!(l.iter().all(|x| !x.contains("top.bit")), "{l:?}");
}

#[test]
fn program_succeeds_on_a_matching_board_and_logs_the_load() {
    let d = project("ok", "xc7a100tcsg324-1");
    let bit = d.join("build").join("top.bit").display().to_string();
    assert_eq!(run(&["program", &bit, "--project", &d.display().to_string(), "--fake-detect", &fx("detect_ready_2026-12-03.txt")]), 0);
    let l = lines(&d);
    assert_eq!(l.len(), 3);
    assert!(l[2].contains("top.bit") && l[2].contains("\"digilent\""));
    assert!(l.iter().all(|x| !x.contains("--write-flash")));
}

#[test]
fn program_unverifiable_board_needs_the_confirmation_flag() {
    let d = project("unv", "xc7a50tcsg324-1");
    let (bit, dir) = (d.join("build").join("top.bit").display().to_string(), d.display().to_string());
    assert_eq!(run(&["program", &bit, "--project", &dir, "--fake-detect", &fx("detect_unknown_idcode.txt")]), 4);
    assert_eq!(run(&["program", &bit, "--project", &dir, "--fake-detect", &fx("detect_unknown_idcode.txt"), "--allow-unverified"]), 0);
}

#[test]
fn program_usage_and_missing_file() {
    assert_eq!(run(&["program"]), 2);
    let d = project("usage", "xc7a100tcsg324-1");
    // no project and no part: usage error
    assert_eq!(run(&["program", &d.join("build").join("top.bit").display().to_string().replace("similera-hwcli", "similera-hwcli"), "--fake-detect", &fx("detect_ready_2026-12-03.txt")]), 0, "the project is found from the bitstream's folder");
    let missing = d.join("build").join("nope.bit").display().to_string();
    assert_eq!(run(&["program", &missing, "--project", &d.display().to_string(), "--fake-detect", &fx("detect_ready_2026-12-03.txt")]), 2);
    assert_eq!(run(&["program", "x.bit", "--fake-detect", &fx("detect_ready_2026-12-03.txt")]), 2, "no project and no --part");
}

#[test]
fn program_stops_on_no_board_with_exit_4() {
    let d = project("noboard", "xc7a100tcsg324-1");
    let bit = d.join("build").join("top.bit").display().to_string();
    assert_eq!(run(&["program", &bit, "--project", &d.display().to_string(), "--fake-detect", &fx("detect_noboard.txt"), "--fake-scan", &fx("scan_empty.txt")]), 4);
    assert_eq!(lines(&d).len(), 2);
}

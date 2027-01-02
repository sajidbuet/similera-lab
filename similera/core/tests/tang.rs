// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Tang Nano 9K, phase 4: New Project to bitstream with the real tools, and wrong pin files. The tools are looked for in SIMILERA_GOWIN_BUNDLE, else in
// SIMILERA_BUNDLE; without a `gowin` folder there the build tests print `skipped`.
use std::path::{Path, PathBuf};
use std::process::Command;

fn here() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("..") }

fn bundle() -> Option<PathBuf> {
    ["SIMILERA_GOWIN_BUNDLE", "SIMILERA_BUNDLE"].iter().filter_map(|k| std::env::var_os(k).map(PathBuf::from)).find(|b| b.join("gowin").is_dir())
}

fn cli(b: Option<&Path>, args: &[&str]) -> (bool, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_similera-cli"));
    c.args(args).env("SIMILERA_PACKS", here().join("packs")).env("SIMILERA_BOARDS", here().join("boards"));
    match b { Some(b) => c.env("SIMILERA_BUNDLE", b), None => c.env_remove("SIMILERA_BUNDLE") };
    let o = c.output().unwrap();
    (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera tang {tag} {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn new(d: &Path, name: &str, example: &str) -> PathBuf { new_for("tang_nano_9k", d, name, example) }

fn new_for(board: &str, d: &Path, name: &str, example: &str) -> PathBuf {
    let (ok, t) = cli(None, &["new", name, "--dir", d.to_str().unwrap(), "--board", board, "--example", example]);
    assert!(ok, "{t}");
    d.join(name)
}

#[test]
fn both_examples_build_from_new_project_to_bitstream() {
    let Some(b) = bundle() else { eprintln!("skipped: no bundle with the Gowin tools (SIMILERA_GOWIN_BUNDLE)"); return };
    let d = folder("build");
    for (ex, top) in [("led6", "led6"), ("mini-cpu", "mini_tang_top")] {
        let p = new(&d, ex, ex);
        let p = if p.is_dir() { p } else { panic!("{}", p.display()) };
        let (ok, t) = cli(Some(&b), &["build", p.to_str().unwrap()]);
        assert!(ok && t.contains(".fs"), "{ex}: {t}");
        assert!(!t.contains("PIN-"), "{ex}: {t}");
        let fs = std::fs::read_to_string(p.join("build").join(format!("{top}.fs"))).unwrap();
        // the packer's text form of the bitstream: comments, then lines of 0 and 1
        assert!(fs.len() > 2_000_000 && fs.lines().filter(|l| !l.starts_with("//")).all(|l| l.bytes().all(|c| c == b'0' || c == b'1')), "{ex}");
        let log = std::fs::read_to_string(p.join("build").join("pnr.log")).unwrap();
        assert!(log.contains("PASS at 27.00 MHz"), "{ex}: the target is the board's clock");
        // loading, against the simulated chip only (never a real board from a test): that one is the Nexys A7's, so the guard refuses
        let (ok, t) = cli(Some(&b), &["program", p.join("build").join(format!("{top}.fs")).to_str().unwrap(), "--project", p.to_str().unwrap(), "--backend", "d2xx-sim"]);
        assert!(!ok && t.contains("HW-001") && !t.contains("HW-007"), "{ex}: {t}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_wrong_pin_file_stops_before_place_and_route() {
    let Some(b) = bundle() else { eprintln!("skipped: no bundle with the Gowin tools (SIMILERA_GOWIN_BUNDLE)"); return };
    let d = folder("wrong");
    let p = new(&d, "p", "led6");
    let f = std::fs::read_dir(&p).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|x| x.extension().is_some_and(|e| e == "cst")).unwrap();
    let good = std::fs::read_to_string(&f).unwrap();
    for (from, to, id) in [("\"led[0]\" 10;", "\"led[0]\" 99;", "PIN-004"), ("\"led[0]\" IO_TYPE=LVCMOS18", "\"led[0]\" IO_TYPE=LVCMOS99", "PIN-008"), ("\"led[0]\" 10;", "\"led[0]\" 10", "PIN-007")] {
        assert!(good.contains(from));
        std::fs::write(&f, good.replacen(from, to, 1)).unwrap();
        let (ok, t) = cli(Some(&b), &["build", p.to_str().unwrap()]);
        assert!(!ok && t.contains(id) && t.contains("was not started"), "{to}: {t}");
        assert!(!p.join("build").join("p.fs").exists());
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn without_the_tools_the_reason_is_given() {
    let d = folder("none");
    let p = new(&d, "p", "led6");
    let empty = d.join("bundle"); std::fs::create_dir_all(&empty).unwrap();
    let (ok, t) = cli(Some(&empty), &["build", p.to_str().unwrap()]);
    assert!(!ok && !t.contains("X-Ray"), "{t}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Phase 4b: a chip database of another version is told as such, not as missing X-Ray data or a missing board.
#[test]
fn chip_data_of_another_version_is_named() {
    let d = folder("data");
    let b = d.join("bundle");
    std::fs::create_dir_all(b.join("data").join("chipdb")).unwrap();
    let p = new(&d, "led6", "led6");
    let (ok, t) = cli(Some(&b), &["build", p.to_str().unwrap()]);
    assert!(!ok && t.contains("DAT-005") && t.contains("Tang Nano 9K") && !t.contains("X-Ray"), "{t}");
    std::fs::write(b.join("data").join("chipdb").join("chipdb-GW1N-9C.bin"), b"old").unwrap();
    let (ok, t) = cli(Some(&b), &["build", p.to_str().unwrap()]);
    assert!(!ok && t.contains("PCK-002") && t.contains("chipdb-GW1N-9C.bin") && !t.contains("X-Ray"), "{t}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Phase 5: both examples in Board Simulation with Icarus, at the board's 27 MHz. The LEDs light when driven low: the picture must show them so.
#[test]
fn both_examples_run_in_board_simulation() {
    use similera_core::{board::BoardPack, boardsim::{map, Replay}, project::Project, value4::Bit4};
    let Some(b) = bundle() else { eprintln!("skipped: no bundle with the Gowin tools (SIMILERA_GOWIN_BUNDLE)"); return };
    let d = folder("board");
    // the counter shows bits 13 to 8 of the clock count: at 101 us 2727 cycles, so 10; MINI-CPU ends with 15 and halted (LED 6)
    let runs: [(&str, &[&str], u64, u32); 2] = [("led6", &["W=14"], 101_000, 0b001010), ("mini-cpu", &["SLOW_BITS=4", "DEBOUNCE_CYCLES=10"], 399_000, 0b101111)];
    for (ex, params, t, want) in runs {
        let p = new(&d, ex, ex);
        let mut args = vec!["board-sim", p.to_str().unwrap(), "--run", "400us", "--run-sim"];
        for x in params { args.extend(["--param", x]); }
        let (ok, out) = cli(Some(&b), &args);
        assert!(ok && out.contains("at 27 MHz") && out.contains("10800 cycles"), "{ex}: {out}");
        let m = map(&Project::load(&p).unwrap(), &BoardPack::builtin("tang_nano_9k").unwrap());
        let r = Replay::from_text(m, &std::fs::read_to_string(p.join("build").join("board.vcd")).unwrap(), 400_000).unwrap();
        let lit = (0..6).filter(|i| r.res_at(&format!("led{i}"), t) == Some(Bit4::L)).fold(0, |v, i| v | 1u32 << i);
        assert_eq!(lit, want, "{ex}: LEDs lit at {t} ns");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Phase 7 (GT-4, GT-5): every analysis command on both examples: check, state machines, simulation and coverage, the mapped netlist against the RTL
/// under the testbench and on the board (with the short counters of Speed up), the pictures of the schematic, Export for Vivado's plain refusal.
#[test]
fn every_analysis_works_on_both_examples() {
    let Some(b) = bundle() else { eprintln!("skipped: no bundle with the Gowin tools (SIMILERA_GOWIN_BUNDLE)"); return };
    let d = folder("tabs");
    for (ex, fsm) in [("led6", "no state machine found"), ("mini-cpu", "S_DECODE -> S_EXEC")] {
        let p = new(&d, ex, ex);
        let p = p.to_str().unwrap();
        let run = |args: &[&str], want: &str| { let (ok, t) = cli(Some(&b), args); assert!(ok && t.contains(want), "{ex} {args:?}: {t}"); t };
        run(&["lint", p], "lint: 0 error(s)");
        run(&["simulate", p], "PASS");
        let (_, t) = cli(Some(&b), &["fsm", p]);  // exit 1 when there is none
        assert!(t.contains(fsm), "{ex}: {t}");
        run(&["timing", p], "27 MHz");
        run(&["schem", p], "");
        run(&["simulate-netlist", p], "0 mismatches");
        let t = run(&["board-sim", p, "--run", "200us", "--run-sim", "--netlist", "--speed-up"], "0 mismatches");
        assert!(t.contains("simulation only: the netlist is built with"), "{ex}: {t}");
        let (ok, t) = cli(Some(&b), &["export-vivado", p]);
        assert!(!ok && t.contains("Vivado is for AMD parts"), "{ex}: {t}");
    }
    let p = d.join("mini-cpu");
    let (ok, t) = cli(Some(&b), &["coverage", p.to_str().unwrap()]);
    assert!(ok && t.contains("dut.u_alu.y"), "{t}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Phase 8: the examples of the Tang Nano 20K, 4K and 1K: every step from New Project to the bitstream, the analysis commands, the Device View, and
/// Board Simulation with what the LEDs show at one time (`lit`: the resources whose level means light) and a pressed button.
#[test]
fn the_other_tang_nano_boards_do_every_step_with_their_examples() {
    use similera_core::{board::BoardPack, boardsim::{map, Replay}, floorplan::{self, Floorplan}, project::Project, value4::Bit4};
    let Some(b) = bundle() else { eprintln!("skipped: no bundle with the Gowin tools (SIMILERA_GOWIN_BUNDLE)"); return };
    if !b.join("data/chipdb/chipdb-GW2A-18C.bin").is_file() { eprintln!("skipped: the bundle has the chip data of the Tang Nano 9K only"); return }
    struct Run { board: &'static str, ex: &'static str, top: &'static str, sim: &'static [&'static str], lit: &'static [(u64, &'static [&'static str])], fs: usize }
    let runs = [
        // bits 13 to 8 of the clock count: 2727 cycles at 101 us, so 10
        Run { board: "tang_nano_20k", ex: "led6", top: "led6", sim: &["--param", "W=14"], lit: &[(101_000, &["led1", "led3"])], fs: 4_000_000 },
        // the program ends with 15 and halted (LED 5); S1 is the reset: the display is dark right after it
        Run { board: "tang_nano_20k", ex: "mini-cpu", top: "mini_tang_top", sim: &["--param", "SLOW_BITS=4", "--param", "DEBOUNCE_CYCLES=10", "--press", "btn_s1@380us+10us"],
            lit: &[(379_000, &["led0", "led1", "led2", "led3", "led5"]), (389_000, &[])], fs: 4_000_000 },
        // S2 holds the LED on; before and after it bit 11 of the clock count: 1350 cycles at 50 us, 0; 6750 at 250 us, 1
        Run { board: "tang_nano_4k", ex: "blink", top: "blink", sim: &["--param", "W=12", "--press", "btn_s2@100us+100us"], lit: &[(190_000, &["led0"]), (50_000, &[]), (100_000 + 600, &["led0"]), (250_000, &["led0"])], fs: 1_000_000 },
        // the LEDs on the breadboard: bits 14 to 12 of the clock count, 6750 cycles at 250 us, so 1; the button on the breadboard sets it back
        Run { board: "tang_nano_4k", ex: "count3", top: "count3", sim: &["--param", "SLOW_BITS=12", "--press", "bb:S1_sw.0@260us+20us"], lit: &[(250_000, &["bb:LED1.0"]), (390_000, &[]), (250_000 + 60_000, &[])], fs: 1_000_000 },
        // bits 13 to 11: 2727 cycles at 101 us, so 1 (blue); 8100 cycles at 300 us, so 3 (green and blue)
        Run { board: "tang_nano_1k", ex: "rgb3", top: "rgb3", sim: &["--param", "W=14"], lit: &[(101_000, &["led_b"]), (300_000, &["led_g", "led_b"])], fs: 300_000 },
    ];
    let d = folder("others");
    std::thread::scope(|s| for r in &runs { let (b, d) = (&b, &d); s.spawn(move || {
        let tag = format!("{} {}", r.board, r.ex);
        let dir = d.join(r.board); std::fs::create_dir_all(&dir).unwrap();
        let p = new_for(r.board, &dir, r.ex, r.ex);
        let ps = p.to_str().unwrap();
        let run = |args: &[&str], want: &str| { let (ok, t) = cli(Some(b), args); assert!(ok && t.contains(want), "{tag} {args:?}: {t}"); t };
        let t = run(&["build", ps], ".fs");
        assert!(!t.contains("PIN-"), "{tag}: {t}");
        let fs = std::fs::read_to_string(p.join("build").join(format!("{}.fs", r.top))).unwrap();
        assert!(fs.len() > r.fs && fs.lines().filter(|l| !l.starts_with("//")).all(|l| l.bytes().all(|c| c == b'0' || c == b'1')), "{tag}: {} bytes", fs.len());
        assert!(std::fs::read_to_string(p.join("build").join("pnr.log")).unwrap().contains("PASS at 27.00 MHz"), "{tag}");
        run(&["lint", ps], "lint: 0 error(s)");
        run(&["simulate", ps], "TB RESULT: PASS");
        run(&["simulate-netlist", ps], "0 mismatches");
        run(&["timing", ps], "27 MHz");
        let t = run(&["report", ps], "MHz"); assert!(!t.contains("BANDGAP") && !t.contains("GSR"), "{tag}: {t}");
        let (ok, t) = cli(Some(b), &["program", p.join("build").join(format!("{}.fs", r.top)).to_str().unwrap(), "--project", ps]);
        assert!(!ok && t.contains("HW-007"), "{tag}: {t}");
        let proj = Project::load(&p).unwrap();
        let (g, placed, _) = floorplan::load(&p, r.top, &proj.part, Path::new(""), Path::new(""), None).unwrap();
        let f = Floorplan::new(&g, &placed);
        assert!(!placed.cells.is_empty() && f.unplaced.is_empty(), "{tag}: {} cells, {} outside", placed.cells.len(), f.unplaced.len());
        let mut args = vec!["board-sim", ps, "--run", "400us", "--run-sim"]; args.extend(r.sim);
        run(&args, "at 27 MHz");
        let pack = BoardPack::builtin(r.board).unwrap();
        let rep = Replay::from_text(map(&proj, &pack), &std::fs::read_to_string(p.join("build").join("board.vcd")).unwrap(), 400_000).unwrap();
        for (at, want) in r.lit {
            let lit: Vec<&str> = pack.resources.iter().filter(|x| x.group == "leds" || x.group == "rgb_leds").filter(|x| rep.res_at(&x.id, *at) == Some(if x.active == "low" { Bit4::L } else { Bit4::H })).map(|x| x.id.as_str())
                .chain(rep.map.bits.iter().map(|x| x.res.as_str()).filter(|x| x.starts_with("bb:LED") && rep.res_at(x, *at) == Some(Bit4::H))).collect();
            assert_eq!(&lit, want, "{tag}: lit at {at} ns");
        }
    }); });
    let _ = std::fs::remove_dir_all(&d);
}

/// The chip of the Tang Nano 1K has no multiplier blocks: a design that multiplies is built from look-up tables, with the memories it has.
#[test]
fn a_design_that_multiplies_builds_for_the_1k() {
    let Some(b) = bundle() else { eprintln!("skipped: no bundle with the Gowin tools (SIMILERA_GOWIN_BUNDLE)"); return };
    if !b.join("data/chipdb/chipdb-GW1NZ-1.bin").is_file() { eprintln!("skipped: the bundle has the chip data of the Tang Nano 9K only"); return }
    let d = folder("mul1k");
    let p = new_for("tang_nano_1k", &d, "rgb3", "rgb3");
    let v = std::fs::read_to_string(p.join("rgb3.v")).unwrap();
    let head = &v[..v.find(");").unwrap() + 2];
    std::fs::write(p.join("rgb3.v"), format!("{head}\n  reg [7:0] n = 0, x = 1; reg [7:0] rf [0:15]; reg [15:0] p = 0;\n  always @(posedge clk) begin n <= n + 1; x <= {{x[6:0], x[7] ^ x[5]}}; rf[n[3:0]] <= x; p <= rf[n[7:4]] * x; end\n  \
        assign {{led_r, led_g, led_b}} = {{^p[15:8], ^p[7:4], ^p[3:0]}};\nendmodule\n")).unwrap();
    let ps = p.to_str().unwrap();
    let (ok, t) = cli(Some(&b), &["build", ps]);
    assert!(ok && p.join("build").join("rgb3.fs").is_file(), "{t}");
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p.join("build").join("rgb3.json")).unwrap()).unwrap();
    let cells: Vec<&str> = json["modules"]["rgb3"]["cells"].as_object().unwrap().values().filter_map(|c| c["type"].as_str()).collect();
    assert!(cells.contains(&"RAM16SDP4") && cells.contains(&"ALU") && !cells.iter().any(|c| c.contains("MULT")), "{cells:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Phase 7: the clock a PLL makes is the target of the logic behind it (81 MHz from 27 MHz), in the build, the report and the timing; the netlist
/// simulation says why it does not run such a design, and Run Simulation has a model of the PLL.
#[test]
fn a_pll_clock_is_checked_against_its_own_frequency() {
    let Some(b) = bundle() else { eprintln!("skipped: no bundle with the Gowin tools (SIMILERA_GOWIN_BUNDLE)"); return };
    let d = folder("pll");
    let p = new(&d, "led6", "led6");
    let v = p.join("led6.v");
    std::fs::write(&v, "module led6 (input clk, output [5:0] led);\n  wire fast; reg [23:0] cnt = 0;\n  my_pll u (.i(clk), .o(fast));\n  always @(posedge fast) cnt <= cnt + 1;\n  assign led = ~cnt[23:18];\nendmodule\n\
        module my_pll (input i, output o);\n  rPLL #(.FCLKIN(\"27\"), .IDIV_SEL(0), .FBDIV_SEL(2), .ODIV_SEL(8), .DEVICE(\"GW1NR-9C\")) p (.CLKIN(i), .CLKOUT(o), .LOCK(), .CLKOUTP(), .CLKOUTD(), .CLKOUTD3(),\n    \
        .RESET(1'b0), .RESET_P(1'b0), .CLKFB(1'b0), .FBDSEL(6'b0), .IDSEL(6'b0), .ODSEL(6'b0), .PSDA(4'b0), .DUTYDA(4'b0), .FDLY(4'b0));\nendmodule\n").unwrap();
    let (ok, t) = cli(Some(&b), &["build", p.to_str().unwrap()]);
    assert!(ok, "{t}");
    let sdc = std::fs::read_to_string(p.join("build").join("led6.sdc")).unwrap();
    assert_eq!(sdc, "create_clock -period 12.3457 [get_nets {fast}]\n");
    assert!(std::fs::read_to_string(p.join("build").join("pnr.log")).unwrap().contains("(PASS at 81.00 MHz)"));
    let (ok, t) = cli(Some(&b), &["report", p.to_str().unwrap()]);
    assert!(ok && t.contains("fast: ") && t.contains("81.00 MHz target") && t.contains("(derived by an rPLL)"), "{t}");
    assert!(t.contains("bank 3") && t.contains("LVCMOS18") && t.contains("rPLL") && !t.contains("GSR") && !t.contains("X-Ray"), "{t}");
    let (ok, t) = cli(Some(&b), &["simulate-netlist", p.to_str().unwrap()]);
    assert!(!ok && t.contains("rPLL") && t.contains("not offered"), "{t}");
    std::fs::write(p.join("tb_led6.sv"), "`timescale 1ns/1ps\nmodule tb_led6;\n  reg clk = 0; wire [5:0] led; integer n = 0; real t0 = 0;\n  always #18.5185 clk = ~clk;\n  led6 dut (.clk(clk), .led(led));\n  \
        always @(posedge dut.fast) begin n = n + 1; if (n == 1) t0 = $realtime; if (n == 811) begin if ($realtime - t0 > 9950 && $realtime - t0 < 10050) $display(\"TB RESULT: PASS\"); else $display(\"TB RESULT: FAIL %f\", $realtime - t0); $finish; end end\n  \
        initial #100000 begin $display(\"TB RESULT: FAIL (no clock)\"); $finish; end\nendmodule\n").unwrap();
    let (ok, t) = cli(Some(&b), &["simulate", p.to_str().unwrap()]);
    assert!(ok && t.contains("TB RESULT: PASS"), "{t}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Phase 7: the Device View has the tile map of the chip, and every cell of both examples lies on a tile of the right kind.
#[test]
fn the_device_view_places_both_examples() {
    use similera_core::floorplan::{self, Floorplan, Kind};
    let Some(b) = bundle() else { eprintln!("skipped: no bundle with the Gowin tools (SIMILERA_GOWIN_BUNDLE)"); return };
    let d = folder("device");
    for (ex, top) in [("led6", "led6"), ("mini-cpu", "mini_tang_top")] {
        let p = new(&d, ex, ex);
        let (ok, t) = cli(Some(&b), &["build", p.to_str().unwrap(), "--to", "impl"]);
        assert!(ok, "{ex}: {t}");
        let (g, placed, rerun) = floorplan::load(&p, top, "GW1NR-LV9QN88PC6/I5", Path::new(""), Path::new(""), None).unwrap();
        let f = Floorplan::new(&g, &placed);
        assert!(!rerun && placed.cells.len() > 50 && f.unplaced.is_empty(), "{ex}: {} cells, {} outside", placed.cells.len(), f.unplaced.len());
        for (t, cells) in &f.used {
            for &c in cells {
                let c = &placed.cells[c];
                let want = if c.bel.starts_with("IOB") { Kind::Io } else { Kind::Clb };
                assert_eq!(g.tiles[*t].kind, want, "{ex}: {} at {}/{}", c.name, c.site, c.bel);
            }
        }
        assert_eq!(f.used_of(&g, Kind::Io), if ex == "led6" { 7 } else { 9 }, "{ex}: one tile per pin");
    }
    let _ = std::fs::remove_dir_all(&d);
}

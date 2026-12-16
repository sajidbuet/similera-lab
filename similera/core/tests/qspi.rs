// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The Quad-SPI flash and STARTUPE2 (report 67 section 3.10): the part and its binding, STARTUPE2's three swallowed cycles, the flash model
// driven directly (both chips), `qspi-demo` modes 0-5 in the three simulator paths (same log), the project's flash state (carry-over, Reset,
// sources and their errors, Save flash image), the program time. The runs need the tool bundle (SIMILERA_BUNDLE); without it they say
// "skipped".
use similera_core::board::BoardPack;
use similera_core::boardsim::{self, parts, qspi, BoardRun, Engine, RunOpts, SimSpec};
use similera_core::bundle::Tools;
use similera_core::project::Project;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures") }
fn nexys() -> BoardPack { BoardPack::builtin("nexys_a7_100").unwrap() }
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (s, d) = (e.path(), to.join(e.file_name()));
        if s.is_dir() { if !["build", "runs", "board-state"].iter().any(|x| e.file_name() == *x) { copy_dir(&s, &d); } } else { std::fs::copy(&s, &d).unwrap(); }
    }
}
fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-qspi-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn tools() -> Option<Tools> {
    let b = PathBuf::from(std::env::var("SIMILERA_BUNDLE").ok()?);
    b.join("oss/bin/iverilog.exe").is_file().then(|| Tools::from_bundle(&b))
}
/// A fresh copy of `qspi-demo` (with `edit` applied to its Verilog).
fn scratch(tag: &str, edit: &dyn Fn(String) -> String) -> PathBuf {
    let work = tmp(tag);
    copy_dir(&fixtures().join("qspi-demo"), &work);
    let f = work.join("qspi_demo.v");
    std::fs::write(&f, edit(std::fs::read_to_string(&f).unwrap())).unwrap();
    work
}
fn have(e: Engine, tools: &Tools) -> bool { e == Engine::Icarus || similera_core::vlt::find(&tools.root).map_err(|err| println!("skipped: {err}")).is_ok() }
/// A delay the fast path cannot take: the run uses Verilator's timing testbench.
fn with_delay(t: String) -> String { let i = t.rfind("endmodule").unwrap(); format!("{}  reg similera_dly = 1'b0;\n  always #7 similera_dly = ~similera_dly;\n{}", &t[..i], &t[i..]) }
fn spec(e: Engine, run_ns: u64, params: &[(&str, &str)], cfg: Option<qspi::FlashCfg>) -> SimSpec {
    let mut s = SimSpec { run_ns, engine: e, overrides: params.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), ..Default::default() };
    s.timeline.qspi = cfg;
    s
}
fn try_run(work: &Path, tools: &Tools, spec: &SimSpec) -> Result<(BoardRun, String), String> {
    let p = Project::load(work).unwrap();
    let r = boardsim::run(&p, &nexys(), spec, tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {})?;
    assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
    Ok((r, std::fs::read_to_string(work.join("build").join(parts::QSPI_LOG)).unwrap_or_default()))
}
fn run(work: &Path, tools: &Tools, spec: &SimSpec) -> (BoardRun, String) { try_run(work, tools, spec).unwrap() }
fn leds(r: &BoardRun) -> String { boardsim::final_outputs(r).into_iter().find(|(n, _)| n == "LED").map(|x| x.1).unwrap_or_default() }
fn hex16(v: u16) -> String { format!("{v:b}") }
/// The flash source: pattern.bin (00h..0Fh) at 400000h, made again before the run.
fn pattern_cfg(work: &Path) -> qspi::FlashCfg { qspi::FlashCfg { src: qspi::FlashSrc::Files(vec![(0x400000, work.join("pattern.bin"))]), reset: true, ..Default::default() } }

// ------------------------------------------------------------------------------------------------------------------------- acceptance 1
#[test]
fn the_part_binds_with_its_pins_and_startupe2() {
    assert_eq!(parts::KINDS.len(), 13);
    let p = Project::load(&fixtures().join("qspi-demo")).unwrap();
    for id in ["nexys_a7_100", "nexys_a7_50"] {
        let b = BoardPack::builtin(id).unwrap();
        assert_eq!(b.parts.len(), 17, "{id}");
        let m = boardsim::map(&p, &b);
        let q = parts::first(&m, "qspi-flash").unwrap_or_else(|| panic!("{id}: the flash is not bound"));
        assert_eq!((q.bit("csn"), q.bit("dq0"), q.bit("dq1"), q.bit("dq2"), q.bit("dq3")),
                   (Some("QSPI_CSN"), Some("QSPI_DQ[0]"), Some("QSPI_DQ[1]"), Some("QSPI_DQ[2]"), Some("QSPI_DQ[3]")), "{id}");
        assert!(m.prims.contains(&"STARTUPE2"));
    }
    let m = boardsim::map(&p, &nexys());
    // the testbench declares the clock the STARTUPE2 model writes, and the flash model reads it
    let tb = boardsim::testbench(&m, &SimSpec { run_ns: 1000, ..Default::default() }).unwrap();
    assert!(tb.contains("reg similera_qspi_cclk = 1'b0;") && tb.contains("similera_qspi_flash_core #(.JNL(") && tb.contains(".sck(similera_qspi_cclk)"), "{tb}");
    assert!(tb.contains("similera_board_tb.similera_qspi_cclk"), "CCLK is in the VCD");
    let cfg = parts::prim_cfg(&m, "C:/b", false, &[]);
    assert_eq!((cfg.startup.root.as_deref(), cfg.startup.csn.as_str(), cfg.startup.mclk), (Some("similera_board_tb."), "similera_board_tb.QSPI_CSN", false));
    let w = boardsim::harness::wrapper(&m, &[], "C:/b", false);
    assert!(w.contains("output wire out_similera_qspi_cclk") && w.contains("reg similera_qspi_cclk"), "{w}");
    // led4: not on the flash's lines
    let led4 = boardsim::map(&Project::load(&fixtures().join("led4")).unwrap(), &nexys());
    assert!(!parts::has(&led4, "qspi-flash"));
    // the pins without STARTUPE2: not bound, a note; the words of an unbound part name STARTUPE2
    let ns = boardsim::map(&Project::load(&fixtures().join("qspi-nostartup")).unwrap(), &nexys());
    assert!(!parts::has(&ns, "qspi-flash"));
    assert!(ns.notes.iter().any(|n| n.starts_with("the design has no STARTUPE2: on the board the flash gets no clock")), "{:?}", ns.notes);
    let d = ns.parts.iter().find(|d| d.model == "qspi-flash").unwrap();
    assert_eq!(parts::needs_text(&ns, d), "SPI: QSPI_CSN, QSPI_DQ0, QSPI_DQ1 and a STARTUPE2 (for SCK); QSPI_DQ2 and QSPI_DQ3 optional");
    // two STARTUPE2: refused
    let two = Project::load(&fixtures().join("qspi-two-startup")).unwrap();
    assert_eq!(boardsim::startup_count(&two), Err("the design has 2 STARTUPE2 instances; the device has one".into()));
    assert!(boardsim::map(&two, &nexys()).notes.iter().any(|n| n.contains("2 STARTUPE2 instances")));
    if let Some(t) = tools() {
        let e = boardsim::run(&two, &nexys(), &SimSpec { run_ns: 1000, ..Default::default() }, &t, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap_err();
        assert_eq!(e, "the design has 2 STARTUPE2 instances; the device has one");
    }
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 2
/// STARTUPE2: no CCLK edge for the first three rising edges of USRCCLKO (mode 0 and mode 3), then CCLK = USRCCLKO; with USRCCLKTS = 1 CCLK
/// keeps its level (the flash sees no edges); GSR high is warned.
#[test]
fn startupe2_swallows_three_cycles() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    for idle in [0, 1] {
        let d = tmp(&format!("startup{idle}"));
        let cfg = similera_core::xprims::PrimCfg { startup: similera_core::xprims::StartupCfg { root: Some("tb.".into()), csn: "tb.csn".into(), mclk: false }, ..Default::default() };
        let models = similera_core::xprims::models_cfg(&["STARTUPE2"], &cfg);
        let tb = format!("`timescale 1ns/1ps\nmodule tb;\n  reg similera_qspi_cclk = 1'b0;\n  reg [2:0] similera_qspi_wfl = 3'b000;\n  reg u = 1'b{idle}, ts = 1'b0, csn = 1'b1, gsr = 1'b0;\n  integer rises = 0, falls = 0;\n\
            always @(posedge similera_qspi_cclk) rises = rises + 1;\n  always @(negedge similera_qspi_cclk) falls = falls + 1;\n\
            STARTUPE2 s (.CLK(1'b0), .GSR(gsr), .GTS(1'b0), .KEYCLEARB(1'b1), .PACK(1'b0), .USRCCLKO(u), .USRCCLKTS(ts), .USRDONEO(1'b1), .USRDONETS(1'b1));\n\
            initial begin\n    #100;\n    repeat (3) begin #10 u = ~u; #10 u = ~u; end\n    #10 $display(\"CHECK after3 %0d %0d\", rises, falls);\n\
            repeat (5) begin #10 u = ~u; #10 u = ~u; end\n    #10 $display(\"CHECK after8 %0d\", rises);\n\
            ts = 1'b1; csn = 1'b0; repeat (2) begin #10 u = ~u; #10 u = ~u; end\n    #10 $display(\"CHECK ts %0d wfl %0d\", rises, similera_qspi_wfl);\n\
            ts = 1'b0; gsr = 1'b1; #10 $display(\"CHECK gsr %0d\", similera_qspi_wfl);\n    $finish;\n  end\nendmodule\n{models}");
        std::fs::write(d.join("tb.v"), tb).unwrap();
        let o = std::process::Command::new(&t.iverilog).args(["-g2012", "-s", "tb", "-o", "tb.vvp", "tb.v"]).current_dir(&d).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let o = std::process::Command::new(&t.vvp).arg("tb.vvp").current_dir(&d).output().unwrap();
        let out = String::from_utf8_lossy(&o.stdout).to_string();
        let checks: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("CHECK ")).collect();
        // mode 3 (USRCCLKO high when idle): CCLK low until the switch, its first rise is USRCCLKO's fourth
        assert_eq!(checks, vec!["after3 0 0", "after8 5", "ts 5 wfl 4", "gsr 5"], "idle {idle}: {out}");
        assert!(out.contains("SIMILERA qspi: USRCCLKTS is 1 while CS# is low") && out.contains("SIMILERA qspi: GSR or GTS of STARTUPE2 is driven high"), "{out}");
        let _ = std::fs::remove_dir_all(&d);
    }
}

// ------------------------------------------------------------------------------------------------------------------------- the model
/// The flash model driven directly (`fixtures/qspi-model/tb.v`), on both chips.
#[test]
fn the_model_answers_as_the_datasheet_says() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    for chip in [0, 1] {
        let d = tmp(&format!("model{chip}"));
        let mut img = vec![0xFFu8; 0x400000];
        img.extend(0u8..16);
        std::fs::write(d.join("img.bin"), &img).unwrap();
        std::fs::write(d.join("model.v"), similera_core::xprims::qspi_flash_text()).unwrap();
        let tbv = fixtures().join("qspi-model/tb.v");
        let o = std::process::Command::new(&t.iverilog).args(["-g2012", &format!("-DCHIP={chip}"), "-s", "tb", "-o", "tb.vvp"]).arg(&tbv).arg("model.v").current_dir(&d).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let o = std::process::Command::new(&t.vvp).arg("tb.vvp").current_dir(&d).output().unwrap();
        let out = String::from_utf8_lossy(&o.stdout).to_string();
        let got: Vec<String> = out.lines().filter_map(|l| l.strip_prefix("CHECK ").map(|s| s.to_string())).collect();
        let c = |a: &str, b: &str| if chip == 0 { a.to_string() } else { b.to_string() };
        let mut want: Vec<String> = ["cfi10 51", "cfi11 52", "cfi12 59"].iter().map(|s| s.to_string()).collect();
        want.extend([c("cfi2d 1f", "cfi2d f"), c("cfi31 fd", "cfi31 fe"), "cfi50 1".into(), "cfi51 ff".into(), "rdid 0120184d01803030".into(), "read_id 117".into(), "read_id1 1701".into(), "res 17".into()]);
        for s in ["read 78", "fast 78", "dor 78", "dior 78", "qor_q0 1fe", "read4 78", "fast4 78", "bar 80", "read_ext 78", "brac 80", "bar0 0", "hold 1", "cr1 2", "qor 78", "qior 78"] { want.push(s.into()); }
        for lc in 0..4 { for r in ["fast", "dor", "qor", "dior", "qior"] { want.push(format!("lc{lc}_{r} 78")); } }
        for s in ["wrr8_cr1 c2", "cont1 78", "cont2 78", "after_mbr 78", "wrap 1122", "ppwrap_hi 102", "ppwrap_lo 304", "and 4", "p4e ff", "p4e_no 0", "p4e_no_sr1 2", "se ff0",
                  "be_no 5a", "be_no_sr1 6", "perr 47", "wrdi_err 45", "clsr 4", "eerr 27", "clsr2 6", "srwd 80", "wp 8200", "wp_off 2", "reset 0", "wrr_wel 0", "tbprot 47", "freeze 423", "sr2 0"] { want.push(s.into()); }
        assert_eq!(got, want, "chip {chip}\n{out}");
        let log = std::fs::read_to_string(d.join("t.log")).unwrap();
        for w in ["hold on", "hold off", "warn QUAD = 0: qor ignored", "warn program without erase at 400101h", "warn P4E at 400000h: not a 4 KB parameter sector; not done",
                  "warn BE not done: BP2-0 = 1 (block protection on)", "warn pp at ffff00h: the page is protected (BP2-0 = 1): P_ERR", "warn WRR rejected: SRWD = 1 and WP# low",
                  "warn WRR with 8 data bits while QUAD = 1: not done (only the 16-bit form)", "warn RESET during pp: the operation is taken as finished", "cmd ffh - mbr"] {
            assert!(log.contains(w), "chip {chip}: `{w}` not in the log\n{log}");
        }
        assert!(log.contains(&c("warn ddr/dlp (0dh) is not modelled; ignored", "warn instruction 0dh is not a command of the S25FL127S; ignored")), "chip {chip}\n{log}");
        // a page program takes one page time (scaled: 2.5 us on the 128S, 3.95 us on the 127S)
        let ev: Vec<(u64, &str)> = log.lines().filter_map(|l| l.split_once('\t').and_then(|(a, b)| a.parse().ok().map(|t| (t, b)))).collect();
        let pp = ev.iter().find(|e| e.1.starts_with("cmd 02h ffffffh pp")).unwrap().0;
        let done = ev.iter().find(|e| e.1 == "done pp ffffffh").unwrap().0;
        assert_eq!(done - pp, if chip == 0 { 2_500_000 } else { 3_950_000 }, "chip {chip}");
        let _ = std::fs::remove_dir_all(&d);
    }
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 3-5, 7
/// `qspi-demo` modes 0-5: the LEDs, and the same log in the three paths (Icarus, the fast path, Verilator's timing testbench).
#[test]
fn qspi_demo_modes_give_the_same_log_in_three_paths() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let want = [(0, 0x0120u16, 200_000u64), (1, 0x0078, 200_000), (2, 0x0A50, 200_000), (3, 0x0078, 3_000_000), (4, 0x0FF0, 3_000_000), (5, 0x0078, 3_000_000)];
    let mut n = 0;
    let mut icarus: Vec<String> = vec![];
    for (name, e, delay) in [("icarus", Engine::Icarus, false), ("fast path", Engine::Verilator, false), ("timing testbench", Engine::Verilator, true)] {
        if !have(e, &t) { continue; }
        let work = scratch(&format!("modes-{}", n), &|s| if delay { with_delay(s) } else { s });
        for (mode, led, run_ns) in want {
            let m = mode.to_string();
            let (r, log) = run(&work, &t, &spec(e, run_ns, &[("MODE", &m)], Some(pattern_cfg(&work))));
            assert_eq!(leds(&r), hex16(led), "{name} mode {mode}\n{log}");
            assert!(!log.contains("\twarn "), "{name} mode {mode}: {log}");
            if e == Engine::Icarus { icarus.push(log.clone()); } else if let Some(i) = icarus.get(mode) { assert_eq!(&log, i, "{name} mode {mode} against Icarus"); }
            if mode == 5 { assert!(log.contains("qior.cont 8 sum 0000005c") && log.contains("cmd ffh - mbr"), "{log}"); }
            if mode == 0 { assert!(log.contains("cmd 9fh - rdid 2"), "{log}"); }
        }
        let _ = std::fs::remove_dir_all(&work);
        n += 1;
    }
    println!("{n} path(s) compared");
}

/// The fast path takes a design with STARTUPE2, with and without CFGMCLK connected (its 65 MHz then comes from the C++ loop).
#[test]
fn startupe2_stays_on_the_fast_path() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let Ok(vt) = similera_core::vlt::find(&t.root) else { println!("skipped: no Verilator"); return };
    for mclk in [false, true] {
        let work = scratch(&format!("fast{}", mclk as u8), &|s| if mclk {
            s.replace(".USRDONETS(1'b1));", ".USRDONETS(1'b1), .CFGMCLK(mclk));\n  wire mclk;\n  reg [7:0] mclk_n = 8'd0;\n  always @(posedge mclk) mclk_n <= mclk_n + 8'd1;")
        } else { s });
        let p = Project::load(&work).unwrap();
        let m = boardsim::map(&p, &nexys());
        let cfg = similera_core::flow::Cfg::from_project(&p, &t);
        let plan = boardsim::vlt_plan(&p, &m, &cfg.build, &[], &vt, &boardsim::vlt_sources(&p, &cfg), false).unwrap();
        assert_eq!(plan.kind, similera_core::vlt::Kind::Harness, "CFGMCLK {mclk}");
        assert_eq!(plan.main.as_deref().unwrap().contains("similera_pll_"), mclk, "the C++ edge loop only with CFGMCLK");
        let (r, _) = run(&work, &t, &spec(Engine::Verilator, 200_000, &[("MODE", "0")], Some(pattern_cfg(&work))));
        assert_eq!(leds(&r), hex16(0x0120), "CFGMCLK {mclk}");
        let _ = std::fs::remove_dir_all(&work);
    }
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 6, 8
/// The project's flash state: written bytes carry over to the next run; Reset flash restores the source; the sources and their errors; the
/// chip must match the state; Save flash image at the end and at a time; the source file is never written.
#[test]
fn the_flash_state_carries_over_and_resets() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let work = scratch("state", &|s| s);
    let pat = std::fs::read(work.join("pattern.bin")).unwrap();
    // mode 2 writes A5h x 16 at 400100h; mode 1 at 400100h then reads them
    run(&work, &t, &spec(Engine::Icarus, 200_000, &[("MODE", "2")], Some(pattern_cfg(&work))));
    let (r, _) = run(&work, &t, &spec(Engine::Icarus, 200_000, &[("MODE", "1"), ("ADDR", "24'h400100")], None));
    assert_eq!(leds(&r), hex16(0x0A50), "the state carries over");
    let state = std::fs::read(work.join("board-state").join(qspi::STATE_BIN)).unwrap();
    assert_eq!((state.len(), &state[0x400000..0x400010], &state[0x400100..0x400102]), (qspi::SIZE, &pat[..], &[0xA5u8, 0xA5][..]));
    // Save flash image: at the end, and at a time before mode 4's erase
    let out = work.join("saved.bin");
    let (_, log) = run(&work, &t, &spec(Engine::Icarus, 3_000_000, &[("MODE", "4")], None));
    assert!(log.contains("done se 400000h"), "{log}");
    assert_eq!(qspi::save(&work.join("build"), None, &out).map(|_| ()), Ok(()));
    let end = std::fs::read(&out).unwrap();
    assert_eq!((&end[0x400000..0x400002], &end[0x400100..0x400102]), (&[0xFFu8, 0xFF][..], &[0xFFu8, 0xFF][..]), "the sector is erased at the end");
    assert!(qspi::save(&work.join("build"), Some(1_000_000), &out).is_ok());
    let before = std::fs::read(&out).unwrap();
    assert_eq!((&before[0x400000..0x400010], &before[0x400100..0x400101]), (&pat[..], &[0xA5u8][..]), "before the erase");
    // the 127S needs a reset of the state
    let e = try_run(&work, &t, &spec(Engine::Icarus, 1000, &[("MODE", "0")], Some(qspi::FlashCfg { chip: qspi::Chip::Fl127s, ..Default::default() }))).unwrap_err();
    assert!(e.contains("belongs to the S25FL128S"), "{e}");
    // Reset flash: blank again
    let (r, _) = run(&work, &t, &spec(Engine::Icarus, 200_000, &[("MODE", "1")], Some(qspi::FlashCfg { reset: true, ..Default::default() })));
    assert_eq!(leds(&r), hex16(0x0FF0), "blank after Reset flash");
    assert_eq!(std::fs::read(work.join("pattern.bin")).unwrap(), pat, "the source is never written");
    // the source's errors
    let err = |src: qspi::FlashSrc| qspi::source_image(&src, &work.join("build/qspi_demo.bit")).unwrap_err();
    let p = |n: &str| work.join(n);
    assert_eq!(err(qspi::FlashSrc::Files(vec![(0, p("nope.bin"))])), format!("file not found: {}", p("nope.bin").display()));
    assert_eq!(err(qspi::FlashSrc::Files(vec![(0xFFFFF8, p("pattern.bin"))])), format!("{} at FFFFF8h runs past the end of the flash (16 MiB)", p("pattern.bin").display()));
    assert_eq!(err(qspi::FlashSrc::Files(vec![(0x10, p("pattern.bin")), (0x18, p("qspi_demo.xdc"))])), format!("{} overlaps {} at 000018h", p("qspi_demo.xdc").display(), p("pattern.bin").display()));
    assert_eq!(qspi::parse_offset("4M"), Err("bad offset '4M'".into()));
    assert_eq!(err(qspi::FlashSrc::Bitstream), "the project has no bitstream yet (run Build first)");
    // the bitstream source: the configuration data after the .bit header, at 0; the bitstream area ends there
    let mut bit = vec![0x00, 0x09, 0x0f, 0xf0, 0x0f, 0xf0, 0x0f, 0xf0, 0x0f, 0xf0, 0x00, 0x00, 0x01];
    for (k, s) in [(b'a', "qspi_demo\0"), (b'b', "7a100tcsg324\0"), (b'c', "2026/12/08\0"), (b'd', "12:00:00\0")] { bit.push(k); bit.extend((s.len() as u16).to_be_bytes()); bit.extend(s.bytes()); }
    let data: Vec<u8> = (0..4096u32).map(|i| (i * 13 + 1) as u8).collect();
    bit.push(b'e'); bit.extend((data.len() as u32).to_be_bytes()); bit.extend(&data);
    std::fs::create_dir_all(work.join("build")).unwrap();
    std::fs::write(work.join("build/qspi_demo.bit"), &bit).unwrap();
    let (_, log) = run(&work, &t, &spec(Engine::Icarus, 200_000, &[("MODE", "1"), ("ADDR", "24'h000000")], Some(qspi::FlashCfg { src: qspi::FlashSrc::Bitstream, reset: true, ..Default::default() })));
    assert!(log.contains("bitend 4096") && log.contains(&format!("read 16 sum {:08x}", data[..16].iter().map(|x| *x as u32).sum::<u32>())), "{log}");
    // a write inside the bitstream area is warned
    let (_, log) = run(&work, &t, &spec(Engine::Icarus, 200_000, &[("MODE", "2"), ("ADDR", "24'h000000")], Some(qspi::FlashCfg { src: qspi::FlashSrc::Bitstream, ..Default::default() })));
    assert!(log.contains("warn this pp is inside the configuration bitstream area (000000h-000fffh)"), "{log}");
    let _ = std::fs::remove_dir_all(&work);
}

/// A page program on the 128S: done at start + 2.5 us (scaled) or + 250 us (datasheet timing).
#[test]
fn the_program_time_follows_the_timing_mode() {
    let Some(t) = tools() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let work = scratch("timing", &|s| s);
    for (timing, us) in [(qspi::Timing::Scaled, 2.5), (qspi::Timing::Datasheet, 250.0)] {
        let cfg = qspi::FlashCfg { timing, reset: true, ..Default::default() };
        let (r, log) = run(&work, &t, &spec(Engine::Icarus, 400_000, &[("MODE", "2")], Some(cfg)));
        assert_eq!(leds(&r), hex16(0x0A50), "{log}");
        let at = |p: &str| log.lines().find(|l| l.split_once('\t').map_or(false, |x| x.1.starts_with(p))).and_then(|l| l.split('\t').next()?.parse::<u64>().ok()).unwrap();
        assert_eq!(at("done pp") - at("cmd 02h"), (us * 1e6) as u64, "{timing:?}\n{log}");
    }
    let _ = std::fs::remove_dir_all(&work);
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The XADC (report 66 section 3.8): the part binds on the primitive, the values in the three simulator paths (same DRP log), the timing and
// the registers of the model in Icarus, the alarms, the warnings, SIM_MONITOR_FILE in plain Run Simulation, the command-line settings and
// the Build stop. The runs need the tool bundle (SIMILERA_BUNDLE); without it they say "skipped".
use similera_core::board::BoardPack;
use similera_core::boardsim::{self, parts, BoardRun, Engine, RunOpts, SimSpec, Timeline, Wave, WaveShape};
use similera_core::bundle::Tools;
use similera_core::flow::{self, Cfg, Event, Step};
use similera_core::project::Project;
use similera_core::xprims::{self, XadcCfg, XadcSrc};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn fixtures() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures") }
fn nexys() -> BoardPack { BoardPack::builtin("nexys_a7_100").unwrap() }
fn bundle() -> Option<PathBuf> {
    let b = PathBuf::from(std::env::var("SIMILERA_BUNDLE").ok()?);
    if b.join("oss/bin/iverilog.exe").is_file() { Some(b) } else { None }
}
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (s, d) = (e.path(), to.join(e.file_name()));
        if s.is_dir() { if e.file_name() != "build" && e.file_name() != "runs" { copy_dir(&s, &d); } } else { std::fs::copy(&s, &d).unwrap(); }
    }
}
fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-xadc-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// A fresh copy of `xadc-demo`, its Verilog edited.
fn demo(tag: &str, edit: &dyn Fn(String) -> String) -> PathBuf {
    let work = tmp(tag);
    copy_dir(&fixtures().join("xadc-demo"), &work);
    let f = work.join("xadc_demo.v");
    std::fs::write(&f, edit(std::fs::read_to_string(&f).unwrap())).unwrap();
    work
}
/// A delay the fast path cannot take: the run uses Verilator's timing testbench.
fn with_delay(t: String) -> String { let i = t.rfind("endmodule").unwrap(); format!("{}  reg similera_dly = 1'b0;\n  always #7 similera_dly = ~similera_dly;\n{}", &t[..i], &t[i..]) }
fn have_vlt(tools: &Tools) -> bool { similera_core::vlt::find(&tools.root).map_err(|e| println!("skipped Verilator: {e}")).is_ok() }

fn run(work: &Path, tools: &Tools, spec: &SimSpec) -> (BoardRun, String) {
    let p = Project::load(work).unwrap();
    let r = boardsim::run(&p, &nexys(), spec, tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
    assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
    (r, std::fs::read_to_string(work.join("build").join(xprims::XADC_LOG_BOARD)).unwrap_or_default())
}
fn spec(e: Engine, run_ns: u64, mode: u8, tl: Timeline) -> SimSpec {
    SimSpec { run_ns, engine: e, timeline: tl, overrides: vec![("MODE".into(), mode.to_string())], ..Default::default() }
}
/// The log's lines without their times.
fn events(log: &str) -> Vec<String> { log.lines().map(|l| l.split_once('\t').map_or(l, |x| x.1).to_string()).collect() }
/// The values the design read from `addr` (two hex digits), with their times in ns.
fn reads(log: &str, addr: &str) -> Vec<(u64, u16)> {
    log.lines().filter_map(|l| {
        let (t, rest) = l.split_once('\t')?;
        let v = rest.strip_prefix(&format!("drp rd {addr}h "))?;
        Some((t.parse::<u64>().ok()? / 1000, u16::from_str_radix(v.trim_end_matches('h'), 16).ok()?))
    }).collect()
}
fn code_c(c: f64) -> u16 { ((c + 273.15) * 65536.0 / 503.975 + 0.5).floor() as u16 }
fn code_v(v: f64) -> u16 { (v * 65536.0 + 0.5).floor().clamp(0.0, 65535.0) as u16 }

// ------------------------------------------------------------------------------------------------------------------------- acceptance 2
#[test]
fn the_part_binds_on_the_primitive_on_both_packs() {
    assert_eq!(parts::KINDS.len(), 13);
    let p = Project::load(&fixtures().join("xadc-demo")).unwrap();
    for id in ["nexys_a7_100", "nexys_a7_50"] {
        let b = BoardPack::builtin(id).unwrap();
        assert_eq!(b.parts.len(), 17, "{id}");
        let m = boardsim::map(&p, &b);
        assert!(parts::has(&m, "xadc"), "{id}");
        assert_eq!(parts::xadc_pairs(&m), vec![(3, "JXADC1/7".to_string()), (10, "JXADC2/8".into()), (2, "JXADC3/9".into()), (11, "JXADC4/10".into())], "{id}");
        assert!(m.notes.iter().any(|n| n.contains("Build places it, with its analog inputs tied to 0")), "{:?}", m.notes);
        let v: Vec<String> = parts::vars(&m).iter().map(|v| v.target.clone()).collect();
        assert_eq!(v.len(), 5 * 4, "{v:?}");
        assert!(v.contains(&"similera_xadc.off3".to_string()) && v.contains(&"similera_xadc.per16".to_string()), "{v:?}");
    }
    // the pairs agree with the drawing's names of the JXADC pins
    let layout: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../boards/nexys_a7_100/layout.json")).unwrap()).unwrap();
    let names: Vec<String> = layout.to_string().split("\"xadc\":[").nth(1).unwrap().split(']').next().unwrap().split(',').map(|s| s.trim_matches('"').to_string()).collect();
    let m = boardsim::map(&p, &nexys());
    let want: Vec<String> = parts::xadc_pairs(&m).iter().flat_map(|(c, _)| [format!("(AD{c}P)"), format!("(AD{c}N)")]).collect();
    assert_eq!(names, want);
    // the JXADC pins are analog: no clicks, no clock generators
    assert!(parts::analog(&m, "xa_p1") && boardsim::gen_bits(&m).is_empty());
    let e = Timeline::default().set(&m, "xa_p1", 0, true).unwrap_err();
    assert!(e.contains("analog input of the XADC"), "{e}");
    // an XADC design with no port on the JXADC pins binds too; a design without the XADC does not
    let d = tmp("noports");
    std::fs::write(d.join("similera.proj"), "format=1\nname=t\ntop=t\npart=xc7a100tcsg324-1\nconstraints=t.xdc\n").unwrap();
    std::fs::write(d.join("t.v"), "module t(input wire CLK100MHZ, output wire [15:0] LED);\n  XADC x (.DCLK(CLK100MHZ), .DEN(1'b0), .DWE(1'b0), .DADDR(7'h0), .DI(16'h0), .DO(LED), .RESET(1'b0), .CONVST(1'b0), .CONVSTCLK(1'b0), .VP(1'b0), .VN(1'b0), .VAUXP(16'h0), .VAUXN(16'h0));\n  XADC y (.DCLK(CLK100MHZ));\nendmodule\n").unwrap();
    std::fs::write(d.join("t.xdc"), "set_property PACKAGE_PIN E3 [get_ports CLK100MHZ]\nset_property PACKAGE_PIN H17 [get_ports {LED[0]}]\n").unwrap();
    let m = boardsim::map(&Project::load(&d).unwrap(), &nexys());
    assert!(parts::has(&m, "xadc"));
    assert!(m.notes.iter().any(|n| n.contains("the device has one XADC")), "{:?}", m.notes);
    assert!(!parts::has(&boardsim::map(&Project::load(&fixtures().join("led4")).unwrap(), &nexys()), "xadc"));
}

#[test]
fn settings_parse_and_are_checked() {
    assert_eq!(Wave::parse("0.5"), Ok(Wave::dc(0.5)));
    assert_eq!(Wave::parse("sine:0.5,0.4,1ms"), Ok(Wave { shape: WaveShape::Sine, off: 0.5, amp: 0.4, period_ns: 1_000_000 }));
    assert_eq!(Wave::parse("sine:0.5,0.4,1ms").unwrap().text(), "sine:0.5,0.4,1ms");
    assert!(Wave::parse("saw:1,2,3ms").is_err() && Wave::parse("sine:1,2").is_err() && Wave::parse("x").is_err() && Wave::parse("square:0,1,0ns").is_err());
    let m = boardsim::map(&Project::load(&fixtures().join("xadc-demo")).unwrap(), &nexys());
    assert_eq!(boardsim::parse_xadc(&m, "vaux3", "0.5@1ms"), Ok((3, Wave::dc(0.5), 1_000_000)));
    assert_eq!(boardsim::parse_xadc(&m, "die", "85@0").map(|x| x.0), Ok(xprims::XADC_DIE));
    let e = boardsim::parse_xadc(&m, "vaux4", "0.5@0").unwrap_err();
    assert!(e.contains("VAUX4 has no pair on this board") && e.contains("vaux3 (JXADC1/7)"), "{e}");
    assert!(boardsim::parse_xadc(&m, "vaux16", "0@0").is_err() && boardsim::parse_xadc(&m, "vaux3", "0.5").is_err());
    let led4 = boardsim::map(&Project::load(&fixtures().join("led4")).unwrap(), &nexys());
    assert_eq!(boardsim::parse_xadc(&led4, "vaux3", "0@0"), Err("the design has no XADC instance".into()));
    // a DC value is kept to the control's range; the value at a time
    let mut tl = Timeline::default();
    tl.set_xadc(0, 3, Wave::dc(5.0));
    tl.set_xadc(1000, xprims::XADC_DIE, Wave::dc(200.0));
    assert_eq!((tl.xadc_at(3, 5).off, tl.xadc_at(xprims::XADC_DIE, 0).off, tl.xadc_at(xprims::XADC_DIE, 1000).off), (1.0, 25.0, 125.0));
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 3, 5
#[test]
fn the_three_paths_read_the_same_values() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let tools = Tools::from_bundle(&b);
    let mut tl = Timeline::default();
    tl.set_xadc(0, 3, Wave::dc(0.5));
    tl.set_xadc(40_000, 3, Wave::dc(1.0));
    tl.set_xadc(80_000, 3, Wave::dc(-0.1));
    let w = demo("paths", &|t| t);
    let (r, log_i) = run(&w, &tools, &spec(Engine::Icarus, 120_000, 1, tl.clone()));
    let r13 = reads(&log_i, "13");
    let at = |t: u64| r13.iter().filter(|x| x.0 > t).map(|x| x.1).next().unwrap();
    assert_eq!((at(5_000), at(50_000), at(90_000)), (0x8000, 0xFFFF, 0x0000), "{log_i}");
    assert!(r.msgs.iter().any(|m| m.id == "BSIM-006" && m.text.contains("outside the range of its mode")), "{:?}", r.msgs);
    if have_vlt(&tools) {
        let (_, log_f) = run(&w, &tools, &spec(Engine::Verilator, 120_000, 1, tl.clone()));
        assert_eq!(events(&log_f), events(&log_i), "fast path");
        let wt = demo("paths-timing", &with_delay);
        let (_, log_t) = run(&wt, &tools, &spec(Engine::Verilator, 120_000, 1, tl.clone()));
        assert_eq!(events(&log_t), events(&log_i), "timing testbench");
    }
    // default mode: the temperature after 16 passes (averaged), 25 degrees C by default and 85 when set
    let mut tl = Timeline::default();
    tl.set_xadc(0, xprims::XADC_DIE, Wave::dc(85.0));
    let (_, log) = run(&w, &tools, &spec(Engine::Icarus, 300_000, 0, Timeline::default()));
    let r00 = reads(&log, "00");
    assert_eq!(r00.first().map(|x| x.1), Some(0x0000), "no result before the 16 passes");
    assert_eq!(r00.last().map(|x| x.1), Some(code_c(25.0)));
    assert_eq!(code_c(25.0), 0x9773);
    let (_, log) = run(&w, &tools, &spec(Engine::Icarus, 300_000, 0, tl));
    assert_eq!(reads(&log, "00").last().map(|x| x.1), Some(code_c(85.0)));
}

#[test]
fn a_change_and_a_wave_reach_the_conversions() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let tools = Tools::from_bundle(&b);
    let w = demo("wave", &|t| t);
    let mut tl = Timeline::default();
    tl.set_xadc(0, 3, Wave::dc(0.2));
    tl.set_xadc(500_000, 3, Wave::dc(0.7));
    let (_, log) = run(&w, &tools, &spec(Engine::Icarus, 520_000, 1, tl));
    // a read shows the result of a conversion that sampled at least 16 + 2 DCLKs earlier: allow one conversion (1.04 us) after the change
    for (t, v) in reads(&log, "13") {
        if t < 500_000 { assert_eq!(v, code_v(0.2), "at {t} ns"); }
        if t > 502_500 { assert_eq!(v, code_v(0.7), "at {t} ns"); }
    }
    let mut tl = Timeline::default();
    tl.set_xadc(0, 3, Wave::parse("sine:0.5,0.4,1ms").unwrap());
    let (_, log) = run(&w, &tools, &spec(Engine::Icarus, 1_000_000, 1, tl));
    let v: Vec<u16> = reads(&log, "13").into_iter().filter(|x| x.0 > 2_000).map(|x| x.1).collect();
    let (lo, hi) = (*v.iter().min().unwrap(), *v.iter().max().unwrap());
    assert!(lo >= code_v(0.1) - 2 && hi <= code_v(0.9) + 2 && lo < code_v(0.12) && hi > code_v(0.88), "{lo:04x} {hi:04x}");
}

// ------------------------------------------------------------------------------------------------------------------------- the model in Icarus
/// Run a testbench around one XADC (inputs from the testbench's integers `shape3`.. and `shape16`..: VAUX3 has a pair) and return its output.
fn model(tag: &str, inits: &str, body: &str) -> Option<String> {
    let b = bundle()?;
    let d = tmp(tag);
    let x = XadcCfg { src: XadcSrc::Board { root: "t.".into(), chans: vec![3] }, log: boardsim::parts::in_build(&d.to_string_lossy().replace('\\', "/"), "x.log"), ..Default::default() };
    let tb = format!(r#"`timescale 1ns/1ps
module t;
  reg clk = 0; always #5 clk = ~clk;
  integer shape3 = 0, off3 = 500000, amp3 = 0, per3 = 0, shape16 = 0, off16 = 25000, amp16 = 0, per16 = 0;
  reg den = 0, dwe = 0, rst = 0, cst = 0; reg [6:0] da = 0; reg [15:0] di = 0;
  wire [15:0] dout; wire drdy, eoc, eos, busy, ot; wire [4:0] ch; wire [7:0] alm;
  XADC #({inits}) x (.DCLK(clk), .DEN(den), .DWE(dwe), .DADDR(da), .DI(di), .DO(dout), .DRDY(drdy), .EOC(eoc), .EOS(eos), .BUSY(busy), .CHANNEL(ch),
     .ALM(alm), .OT(ot), .RESET(rst), .CONVST(cst), .CONVSTCLK(1'b0), .VP(1'b0), .VN(1'b0), .VAUXP(16'h0), .VAUXN(16'h0));
  integer n_eoc = 0, n_eos = 0;
  real te = 0.0;
  always @(posedge clk) begin if (eoc) n_eoc = n_eoc + 1; if (eos) n_eos = n_eos + 1; end
  always @(posedge eoc) te = $realtime;
  task rd(input [6:0] a); begin @(posedge clk); #1 den = 1; da = a; dwe = 0; @(posedge clk); #1 den = 0; @(posedge drdy); #1 $display("RD %h %h", a, dout); end endtask
  task wr(input [6:0] a, input [15:0] v); begin @(posedge clk); #1 den = 1; da = a; dwe = 1; di = v; @(posedge clk); #1 den = 0; dwe = 0; @(posedge drdy); #1; end endtask
  initial begin
{body}
    $finish;
  end
endmodule
{}"#, xprims::models_cfg(&["XADC"], &x));
    std::fs::write(d.join("t.v"), tb).unwrap();
    let o = std::process::Command::new(b.join("oss/bin/iverilog.exe")).args(["-g2012", "-s", "t", "-o", "t.vvp", "t.v"]).current_dir(&d).output().unwrap();
    assert!(o.status.success(), "iverilog: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let o = std::process::Command::new(b.join("oss/bin/vvp.exe")).arg("t.vvp").current_dir(&d).output().unwrap();
    Some(String::from_utf8_lossy(&o.stdout).to_string())
}
fn line<'a>(out: &'a str, tag: &str) -> &'a str { out.lines().find(|l| l.starts_with(tag)).unwrap_or_else(|| panic!("no {tag} in\n{out}")) }
fn nums(l: &str) -> Vec<f64> { l.split_whitespace().skip(1).filter_map(|x| x.parse::<f64>().ok()).collect() }

#[test]
fn single_channel_timing_and_the_drp() {
    let Some(out) = model("timing", ".INIT_40(16'h0013), .INIT_41(16'h310F), .INIT_42(16'h0400)", r#"
    begin : m
      real b0, b1, b2, d0;
      @(posedge busy) b0 = $realtime; @(negedge busy) b1 = $realtime; @(posedge busy) b2 = $realtime;
      #1 $display("T %0.1f %0.1f %0.1f", b1 - b0, te - b1, b2 - b0);
      $display("CH %h", ch);
      @(posedge clk); #1 den = 1; da = 7'h13; @(posedge clk) d0 = $realtime; #1 den = 0; @(posedge drdy) $display("LAT %0.1f %h", $realtime - d0, dout);
    end
    rd(7'h3F); wr(7'h50, 16'h1234); rd(7'h50); wr(7'h00, 16'hABCD); rd(7'h00);
    @(posedge clk); #1 den = 1; da = 7'h13; @(posedge clk); @(posedge clk); #1 den = 0; @(posedge drdy); #1;"#) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    // CD 4: BUSY high 22 x 4 DCLKs, EOC 16 DCLKs after BUSY falls, a conversion every 26 x 4 DCLKs; CHANNEL 13h; DRDY three DCLKs after the
    // edge that took DEN (UG480 Figure 5-3: DEN at edge 2, DRDY and DO at edge 5)
    assert_eq!(nums(line(&out, "T ")), vec![880.0, 160.0, 1040.0], "{out}");
    assert_eq!(line(&out, "CH "), "CH 13");
    assert_eq!(line(&out, "LAT "), "LAT 30.0 8000", "DRDY three DCLKs after the edge that took DEN");
    assert!(out.contains("RD 3f 0200") && out.contains("RD 50 1234") && out.contains("RD 00 0000"), "{out}");
    assert!(out.contains("SIMILERA xadc: a write to the status register 00h is ignored"), "{out}");
    assert!(out.contains("SIMILERA xadc: DEN while a DRP access is still pending: ignored"), "{out}");
}

#[test]
fn default_mode_sequence_and_event_mode() {
    let Some(out) = model("default", ".INIT_42(16'h0400)", r#"
    #60000; rd(7'h00);
    #250000; $display("N %0d %0d", n_eoc, n_eos);
    rd(7'h00); rd(7'h01); rd(7'h02); rd(7'h06); rd(7'h13); rd(7'h20); rd(7'h24); rd(7'h21);"#) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    // a pass: calibration (88 x 4 + 4 x 4 DCLKs) and four conversions of 104 DCLKs = 7.84 us; averaging 16: EOS once per 125.44 us
    assert!(out.contains("RD 00 0000"), "no result before 16 passes: {out}");
    let n = nums(line(&out, "N "));
    assert_eq!(n[1], 2.0, "{out}");
    assert!((n[0] - 5.0 * (310_000.0f64 / 7840.0).floor()).abs() <= 5.0, "{out}");
    for (a, v) in [("00", 0x9773), ("01", 0x5555), ("02", 0x999A), ("06", 0x5555), ("13", 0x0000), ("20", 0x9773), ("24", 0x9773), ("21", 0x5555)] {
        assert!(out.contains(&format!("RD {a} {v:04x}")), "{a}: {out}");
    }
    // continuous sequence temperature + VAUX3: EOS after each pass, the last channel VAUX3
    let Some(out) = model("seq", ".INIT_41(16'h210F), .INIT_42(16'h0400), .INIT_48(16'h0100), .INIT_49(16'h0008)", r#"
    @(posedge eos) $display("EOSCH %h", ch);
    #100000; $display("N %0d %0d", n_eoc, n_eos); rd(7'h13); rd(7'h00);"#) else { return };
    assert_eq!(line(&out, "EOSCH "), "EOSCH 13");
    let n = nums(line(&out, "N "));
    assert!((n[0] - 2.0 * n[1]).abs() <= 1.0 && n[1] >= 45.0, "{out}");
    assert!(out.contains("RD 13 8000") && out.contains("RD 00 9773"), "{out}");
    // event mode: one conversion per CONVST edge; an edge during a conversion is ignored with a warning
    let Some(out) = model("event", ".INIT_40(16'h0213), .INIT_41(16'h310F), .INIT_42(16'h0400)", r#"
    #2000;
    repeat (5) begin @(posedge clk); #1 cst = 1; @(posedge clk); #1 cst = 0; #10000; end
    @(posedge clk); #1 cst = 1; @(posedge clk); #1 cst = 0; #200; cst = 1; #20; cst = 0;
    #5000; $display("N %0d %0d", n_eoc, n_eos); rd(7'h13);"#) else { return };
    assert_eq!(nums(line(&out, "N ")), vec![6.0, 6.0], "{out}");
    assert!(out.contains("RD 13 8000") && out.contains("SIMILERA xadc: CONVST during a conversion: ignored"), "{out}");
}

#[test]
fn alarms_max_min_and_reset() {
    let c = |t: f64| code_c(t);
    let inits = format!(".INIT_41(16'h2000), .INIT_42(16'h0400), .INIT_48(16'h0300), .INIT_50(16'h{:04X}), .INIT_54(16'h{:04X}), .INIT_51(16'h{:04X}), .INIT_55(16'h{:04X})",
                        c(80.0), c(70.0), code_v(1.05 / 3.0), code_v(0.95 / 3.0));
    let Some(out) = model("alarms", &inits, r#"
    #5000; $display("A0 %b %b", alm, ot);
    off16 = 85000; #5000; $display("A1 %b %b", alm, ot);
    off16 = 75000; #5000; $display("A2 %b %b", alm, ot);
    off16 = 65000; #5000; $display("A3 %b %b", alm, ot);
    off16 = 130000; #5000; $display("A4 %b %b", alm, ot); rd(7'h3F);
    off16 = 60000; #5000; $display("A5 %b %b", alm, ot);
    wr(7'h55, 16'h5800); #5000; $display("A6 %b %b", alm, ot);
    rd(7'h20); rd(7'h24);
    @(posedge clk); #1 rst = 1; @(posedge clk); #1 rst = 0; #300; rd(7'h20); rd(7'h24);"#) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    // ALM0 above 80 C, held until below 70 C; OT above 125 C (53h is 0) until below 70 C (57h is 0); ALM1 when VCCINT leaves its window; ALM7 the OR
    for (tag, want) in [("A0", "00000000 0"), ("A1", "10000001 0"), ("A2", "10000001 0"), ("A3", "00000000 0"), ("A4", "10000001 1"), ("A5", "00000000 0"), ("A6", "10000010 0")] {
        assert_eq!(line(&out, &format!("{tag} ")), format!("{tag} {want}"), "{out}");
    }
    assert!(out.contains("RD 3f 0209"), "3Fh: REF, OT, ALM0: {out}");
    assert!(out.contains(&format!("RD 20 {:04x}", c(130.0))) && out.contains(&format!("RD 24 {:04x}", c(25.0))), "{out}");
    assert!(out.contains("RD 20 0000") && out.contains("RD 24 ffff"), "RESET sets max and min back: {out}");
    // ALM3 (VCCBRAM, 58h/5Ch) is bit 4 of 3Fh and OT bit 3 (UG480 Figure 3-2, read 2026-12-09; report 66 open item O1)
    let inits = format!(".INIT_41(16'h2000), .INIT_42(16'h0400), .INIT_48(16'h4000), .INIT_58(16'h{:04X})", code_v(0.95 / 3.0));
    let Some(out) = model("alm3", &inits, r#"
    #5000; $display("B0 %b %b", alm, ot); rd(7'h3F);"#) else { return };
    assert_eq!(line(&out, "B0 "), "B0 10001000 0", "{out}");
    assert!(out.contains("RD 3f 0210"), "3Fh: REF, ALM3 at bit 4: {out}");
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 7
#[test]
fn the_model_warns() {
    let Some(out) = model("warn", ".INIT_40(16'h0013), .INIT_41(16'h310F), .INIT_42(16'h0100)", r#"
    #3000; rd(7'h10); wr(7'h42, 16'h0200); #3000; wr(7'h41, 16'h410F); #3000;"#) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    for w in ["the clock divider CD (42h) is below 2: 2 is used", "ADCCLK is 50.0 MHz (DCLK 100.0 MHz / 2), above 26 MHz",
              "a read of 10h (VAUX0), which has no JXADC pair on this board: it reads 0 V", "simultaneous and independent sampling are not modelled"] {
        assert!(out.contains(&format!("SIMILERA xadc: {w}")), "{w}: {out}");
    }
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 8
fn plain(tag: &str, mon: Option<&str>) -> Option<(Vec<Event>, String)> {
    let b = bundle()?;
    let d = demo(tag, &|t| t);
    std::fs::write(d.join("tb_xadc.v"), r#"`timescale 1ns/1ps
module tb_xadc;
  reg clk = 0; always #5 clk = ~clk;
  reg den = 0; reg [6:0] da = 0; wire [15:0] dout; wire drdy;
  XADC #(.INIT_40(16'h0013), .INIT_41(16'h310F), .INIT_42(16'h0400), .SIM_MONITOR_FILE("mon.txt")) x (.DCLK(clk), .DEN(den), .DWE(1'b0), .DADDR(da), .DI(16'h0),
     .DO(dout), .DRDY(drdy), .RESET(1'b0), .CONVST(1'b0), .CONVSTCLK(1'b0), .VP(1'b0), .VN(1'b0), .VAUXP(16'h0), .VAUXN(16'h0));
  task rd(input [6:0] a); begin @(posedge clk); #1 den = 1; da = a; @(posedge clk); #1 den = 0; @(posedge drdy); #1 $display("RD %h %h", a, dout); end endtask
  initial begin #10000; rd(7'h13); #20000; rd(7'h13); rd(7'h01); $finish; end
endmodule
"#).unwrap();
    if let Some(m) = mon { std::fs::write(d.join("mon.txt"), m).unwrap(); }
    let mut c = Cfg::from_project(&Project::load(&d).unwrap(), &Tools::from_bundle(&b));
    c.record = false;
    c.sim_top = Some("tb_xadc".into());
    let job = flow::start(Arc::new(|| {}), vec![Step::Sim], c);
    let mut evs = vec![];
    while let Ok(e) = job.rx.recv_timeout(Duration::from_secs(120)) { let done = matches!(e, Event::Done { .. }); evs.push(e); if done { break; } }
    let text = evs.iter().filter_map(|e| if let Event::Line { text, .. } = e { Some(text.clone()) } else { None }).collect::<Vec<_>>().join("\n");
    Some((evs, text))
}
fn ok(evs: &[Event]) -> bool { matches!(evs.last(), Some(Event::Done { ok: true })) }

#[test]
fn plain_simulation_reads_the_monitor_file() {
    let Some((evs, text)) = plain("mon", Some("TIME VAUXP[3] VAUXN[3] Temp\n// a comment\n0 0.25 0.0 30\n20000 0.80 0.05 40\n")) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    assert!(ok(&evs), "{text}");
    // single-channel mode converts VAUX3 only: 01h stays 0
    assert!(text.contains("RD 13 4000") && text.contains("RD 13 c000") && text.contains("RD 01 0000"), "{text}");
    assert!(text.contains(xprims::MONITOR_UNITS_NOTE), "{text}");
    // the errors stop the run before Icarus
    for (m, want) in [(None, "cannot read it"), (Some("TIME VAUXP[3]\n0 0.1 0.2\n"), "line 2: 3 values, the header names 2"), (Some("TIME VAUXP[3]\n0 x\n"), "line 2: `x` is not a number"),
                      (Some("TIME VAUXP[3]\n10 0.1\n5 0.2\n"), "line 3: the time 5 is not after"), (Some("VAUXP[3] TIME\n"), "the first column must be TIME")] {
        let (evs, text) = plain("monerr", m).unwrap();
        assert!(!ok(&evs) && text.contains(want) && !text.contains("RD 13"), "{want}: {text}");
    }
    // no attribute: the fixed values
    assert_eq!(xprims::monitor_files(&["XADC #(.SIM_MONITOR_FILE(\"a.txt\")) x (); // .SIM_MONITOR_FILE(\"b.txt\")"]), vec!["a.txt".to_string()]);
    let (conv, warns) = xprims::convert_monitor("TIME VAUXP[3] Bogus\n1.5 0.5 7\n").unwrap();
    assert!(conv.starts_with("1500 25000 1000000 1800000 0 1250000 0 1000000 ") && warns[0].contains("`Bogus` is not an XADC input"), "{conv} {warns:?}");
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 1
#[test]
fn build_explains_the_analog_inputs() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = demo("build", &|t| t);
    let go = |steps: Vec<Step>| {
        let mut c = Cfg::from_project(&Project::load(&d).unwrap(), &Tools::from_bundle(&b));
        c.record = false;
        let job = flow::start(Arc::new(|| {}), steps, c);
        let mut evs = vec![];
        while let Ok(e) = job.rx.recv_timeout(Duration::from_secs(300)) { let done = matches!(e, Event::Done { .. }); evs.push(e); if done { break; } }
        evs
    };
    // rc.4 bundle (author 2026-12-09): no gate any more; synthesis keeps the XADC, and placement stops on the demo's VAUX3 pin pair with
    // nextpnr's "dedicated analog routing" error, which the flow explains in one line
    let evs = go(vec![Step::Synth, Step::Impl]);
    assert!(evs.iter().any(|e| matches!(e, Event::Finished { step: Step::Synth, ok: true, .. })), "synthesis passes");
    assert!(!ok(&evs), "placement stops on the analog inputs");
    assert!(evs.iter().any(|e| matches!(e, Event::Line { text, .. } if text == flow::XADC_ANALOG_TEXT)));
}

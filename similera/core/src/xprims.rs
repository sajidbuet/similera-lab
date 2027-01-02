// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Behavioural simulation models of the 7-series clocking and I/O buffer primitives that student designs instantiate (MMCME2_BASE, MMCME2_ADV,
// PLLE2_BASE, PLLE2_ADV, BUFG, BUFGCE, BUFGMUX, BUFH, BUFR, IBUF, IBUFG, OBUF), written here for Icarus: without them a design that makes its
// pixel clock with an MMCM does not elaborate ("Unknown module type"). Only the primitives a design uses and does not define itself are added.
// The port and parameter lists follow the bundled Yosys library (`share/yosys/xilinx/cells_xtra.v` and `cells_sim.v`, OSS CAD Suite 20261007),
// so instances written for Vivado elaborate unchanged. These are models of the frequency arithmetic, not of the silicon:
// - the output periods come from the MEASURED input period (not from CLKIN1_PERIOD): VCO = f_in * M / D, CLKOUTn = VCO / On, CLKFBOUT = f_in / D;
// - outputs start after LOCK_EDGES rising input edges (a model choice, not the device's lock time); LOCKED then rises; RST or PWRDWN high, or
//   an input period change of more than 1 %, drops LOCKED and stops the outputs; phase (degrees of the output clock) and duty cycle are applied;
// - an output with an effective divide of 1 runs at the VCO frequency (at least 600 MHz); it is assumed unused (instances written by a wizard
//   leave the unused outputs at the default divide of 1) and held low, which keeps Icarus from spending its time on it; the log says so;
// - CLKFBOUT is the input clock itself when DIVCLK_DIVIDE is 1 (cheaper to simulate), else a generated f_in / D clock;
// - the Gowin PLLs (rPLL, PLLVR: 2.0.0) use the same clock core: VCO = f_in * (FBDIV_SEL + 1) * ODIV_SEL / (IDIV_SEL + 1), CLKOUT = VCO / ODIV_SEL,
//   CLKOUTP the same with the phase PSDA_SEL * 22.5 degrees, CLKOUTD = CLKOUT / DYN_SDIV_SEL, CLKOUTD3 = CLKOUT / 3; the limits of the VCO are the
//   ones of Apicula's gowin_pll.py for the chips of the Tang Nano boards (GW1NR-9 and GW1NSR-4C C6/I5, GW1NZ-1 C6/I5, GW2AR-18 C8/I7), chosen by DEVICE; dividers set through inputs, bypasses, fine delays and duty settings are not modelled;
// - not modelled: CLKFBIN (assumed wired to CLKFBOUT, directly or through a BUFG), CLKFBOUT_PHASE, jitter, bandwidth, spread spectrum, the
//   dynamic reconfiguration port (DRDY answers one DCLK after DEN, DO reads 0) and the fine phase shift (PSDONE answers one PSCLK after PSEN,
//   the phase does not move). CLKINSTOPPED and CLKFBSTOPPED stay 0.
// The VCO range check uses the default VCOCLK_FREQ_MIN/MAX of the ADV primitives in that library (MMCM 600-1600 MHz, PLL 800-2133 MHz); the
// real limits depend on the speed grade, so a design inside this range may still be out of range on the board.

/// Rising input edges the model waits for before it starts the outputs and raises LOCKED.
#[cfg(test)] use crate::fsx::PathExt as _;
pub const LOCK_EDGES: u32 = 64;

/// The models this module has, by primitive name (the clock core is added when one of the MMCM/PLL models is). `similera_qspi_flash` is not a
/// primitive: it is the Quad-SPI flash model a student's own testbench may instantiate (report 67 section 3.7), added the same way.
pub const PRIMS: [&str; 19] = ["MMCME2_BASE", "MMCME2_ADV", "PLLE2_BASE", "PLLE2_ADV", "BUFG", "BUFGCE", "BUFGMUX", "BUFH", "BUFR", "IBUF", "IBUFG", "OBUF", "XADC",
    "STARTUPE2", "ODDR", QSPI_FLASH, ETH_PHY, "rPLL", "PLLVR"];
/// The flash model's module for students' testbenches.
pub const QSPI_FLASH: &str = "similera_qspi_flash";
/// The Ethernet PHY's module for students' testbenches (report 68 section 3.11).
pub const ETH_PHY: &str = "similera_lan8720a";

/// What the STARTUPE2 model does with CCLK (report 67 section 3.2): in a board run it writes the clock the flash sees, and its warning flags,
/// into the testbench (`root`: `similera_board_tb.` or `similera_board_top.`; None: plain runs, nothing is written); `csn`: the flash's CS#
/// as the model reads it (`1'b1` when no flash is bound); `mclk`: the design connects CFGMCLK (65 MHz made only then).
#[derive(Clone, Debug, PartialEq)]
pub struct StartupCfg { pub root: Option<String>, pub csn: String, pub mclk: bool }
impl Default for StartupCfg { fn default() -> Self { StartupCfg { root: None, csn: "1'b1".into(), mclk: false } } }
/// The testbench's register of the clock the flash sees, and of STARTUPE2's warning flags.
pub const QSPI_CCLK: &str = "similera_qspi_cclk";
pub const QSPI_WFL: &str = "similera_qspi_wfl";

/// Where the XADC model's inputs come from (report 66 section 3.2).
#[derive(Clone, Debug, PartialEq)]
pub enum XadcSrc {
    /// fixed values: 25 degrees C, VCCINT 1.0 V, VCCAUX 1.8 V, VCCBRAM 1.0 V, VREFP 1.25 V, every VAUX 0 V
    Defaults,
    /// SIM_MONITOR_FILE converted by SIMILERA (`xadc_mon`): the file the model reads (forward slashes)
    Monitor(String),
    /// the board's sliders: the values (`shape<c>`, `off<c>`, `amp<c>`, `per<c>`, c = VAUX channel or 16 for the die temperature) are read by
    /// absolute name `<root><name>`; `chans`: the VAUX channels with a JXADC pair on the board
    Board { root: String, chans: Vec<u8> },
}
/// The primitive models' settings (report 67: one value built by one function for every path): the XADC's inputs and log file (forward
/// slashes), STARTUPE2's CCLK.
#[derive(Clone, Debug, PartialEq)]
pub struct PrimCfg { pub src: XadcSrc, pub log: String, pub startup: StartupCfg }
pub type XadcCfg = PrimCfg;
impl Default for PrimCfg { fn default() -> Self { PrimCfg { src: XadcSrc::Defaults, log: XADC_LOG_SIM.into(), startup: StartupCfg::default() } } }
/// The XADC model's log in the build folder: of board runs, of plain Run Simulation.
pub const XADC_LOG_BOARD: &str = "board_xadc.log";
pub const XADC_LOG_SIM: &str = "sim_xadc.log";
/// The converted SIM_MONITOR_FILE in the build folder.
pub const XADC_MON: &str = "similera_xadc_mon.txt";
/// The die temperature's place among the XADC values (after VAUX0..15).
pub const XADC_DIE: u8 = 16;

const XADC: &str = include_str!("xprims/xadc.v");

/// The XADC model's text for these inputs.
fn xadc_text(x: &XadcCfg) -> String {
    let (src, pairs, env, mon) = match &x.src {
        XadcSrc::Defaults => (0, 0u16, "            env = 0;".to_string(), String::new()),
        XadcSrc::Monitor(f) => (1, 0xFFFF, "            env = 0;".to_string(), f.clone()),
        XadcSrc::Board { root, chans } => {
            let mut e = String::from("            case (c * 4 + f)\n");
            for c in chans.iter().copied().filter(|c| *c < 16).chain(std::iter::once(XADC_DIE)) {
                let n = c as u32 * 4;
                e.push_str(&format!("                {}: env = {root}shape{c}; {}: env = {root}off{c}; {}: env = {root}amp{c}; {}: env = {root}per{c};\n", n, n + 1, n + 2, n + 3));
            }
            e.push_str("                default: env = 0;\n            endcase");
            (2, chans.iter().filter(|c| **c < 16).fold(0u16, |a, c| a | 1 << c), e, String::new())
        }
    };
    // the file's first line is its copyright line (the generated testbench names SIMILERA in its own header)
    let body = XADC.trim_start_matches('\n');
    let body = body.split_once('\n').map_or(body, |x| x.1);
    format!("\n{}", body.replace("@SRC@", &src.to_string()).replace("@PAIRS@", &format!("{pairs:04X}")).replace("@ENV@", &env).replace("@MON@", &mon).replace("@LOG@", &x.log))
}

fn strip_comments(t: &str) -> String { strip(t, false) }

/// `t` without comments (blanked; newlines kept), its string literals blanked too unless `keep_strings`.
fn strip(t: &str, keep_strings: bool) -> String {
    let b: Vec<char> = t.chars().collect();
    let mut o = String::with_capacity(t.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == '/' && b.get(i + 1) == Some(&'/') { while i < b.len() && b[i] != '\n' { o.push(' '); i += 1; } }
        else if b[i] == '/' && b.get(i + 1) == Some(&'*') {
            o.push_str("  "); i += 2;
            while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) { o.push(if b[i] == '\n' { '\n' } else { ' ' }); i += 1; }
            if i < b.len() { o.push_str("  "); i += 2; }
        } else if b[i] == '"' && keep_strings {
            o.push('"'); i += 1;
            while i < b.len() && b[i] != '"' && b[i] != '\n' { if b[i] == '\\' { o.push(b[i]); i += 1; } if i < b.len() { o.push(b[i]); i += 1; } }
            if i < b.len() && b[i] == '"' { o.push('"'); i += 1; }
        } else if b[i] == '"' {
            // string literals: blanked, so a name inside a string is not taken for an instance
            o.push(' '); i += 1;
            while i < b.len() && b[i] != '"' && b[i] != '\n' { if b[i] == '\\' { o.push(' '); i += 1; } if i < b.len() { o.push(' '); i += 1; } }
            if i < b.len() && b[i] == '"' { o.push(' '); i += 1; }
        } else { o.push(b[i]); i += 1; }
    }
    o
}

/// Identifiers of a text, in order (comments and strings skipped).
fn idents(t: &str) -> Vec<String> {
    let mut v = vec![];
    let mut cur = String::new();
    for c in strip_comments(t).chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '$' { cur.push(c); } else if !cur.is_empty() { v.push(std::mem::take(&mut cur)); }
    }
    if !cur.is_empty() { v.push(cur); }
    v
}

/// The primitives of [`PRIMS`] the sources use and do not define (`module NAME`), in the order of [`PRIMS`].
pub fn needed(sources: &[&str]) -> Vec<&'static str> {
    let (mut used, mut defined) = (std::collections::HashSet::new(), std::collections::HashSet::new());
    for s in sources {
        let ids = idents(s);
        for (i, w) in ids.iter().enumerate() {
            if i > 0 && (ids[i - 1] == "module" || ids[i - 1] == "macromodule") { defined.insert(w.clone()); } else { used.insert(w.clone()); }
        }
    }
    PRIMS.iter().copied().filter(|p| used.contains(*p) && !defined.contains(*p)).collect()
}

/// How many times the sources use `name` other than in its `module` line (the instances of a primitive, roughly).
pub fn instances(sources: &[&str], name: &str) -> usize {
    sources.iter().map(|s| { let ids = idents(s); ids.iter().enumerate().filter(|(i, w)| *w == name && !(*i > 0 && (ids[i - 1] == "module" || ids[i - 1] == "macromodule"))).count() }).sum()
}

/// The SIM_MONITOR_FILE settings of the sources (`.SIM_MONITOR_FILE("name")` or `defparam ... SIM_MONITOR_FILE = "name"`), in order; comments
/// are skipped.
pub fn monitor_files(sources: &[&str]) -> Vec<String> {
    let mut v = vec![];
    for s in sources {
        let t = strip(s, true);
        let mut rest = t.as_str();
        while let Some(i) = rest.find("SIM_MONITOR_FILE") {
            rest = &rest[i + "SIM_MONITOR_FILE".len()..];
            let r = rest.trim_start();
            let r = r.strip_prefix('(').or_else(|| r.strip_prefix('=')).map(|x| x.trim_start());
            if let Some(r) = r.and_then(|x| x.strip_prefix('"')) { if let Some(e) = r.find('"') { v.push(r[..e].to_string()); } }
        }
    }
    v
}

/// The units SIMILERA reads a SIM_MONITOR_FILE in (UG480 does not state them; report 66 section 3.4).
pub const MONITOR_UNITS_NOTE: &str = "SIM_MONITOR_FILE: TIME read as ns, voltages as V, Temp as degrees C (UG480 does not state the units)";

/// A SIM_MONITOR_FILE (AMD's analog stimulus file: a header line of column names, `TIME` first, then rows of numbers) converted for the
/// model: one line per row, `time_ps v0 .. v31`, the values by channel number (0 temperature in millidegrees C; 1 VCCINT, 2 VCCAUX, 3 VP - VN,
/// 4 VREFP, 5 VREFN, 6 VCCBRAM, 16 + n VAUXP[n] - VAUXN[n], in microvolts); a column the file does not have keeps the fixed value. Returns the
/// text and the warnings; Err: the first error, with its line number.
pub fn convert_monitor(text: &str) -> Result<(String, Vec<String>), String> {
    let mut warns = vec![];
    let mut cols: Vec<Option<(usize, i8)>> = vec![];   // per column: (channel, +1 or -1 for the N input of a pair; 0 a plain value)
    let mut out = String::new();
    let mut last: Option<f64> = None;
    let nominal = |ch: usize| -> f64 { match ch { 0 => 25000.0, 1 => 1.0e6, 2 => 1.8e6, 4 => 1.25e6, 6 => 1.0e6, _ => 0.0 } };
    let mut header = false;
    for (i, raw) in text.lines().enumerate() {
        let ln = i + 1;
        let l = raw.split("//").next().unwrap_or("").trim();
        if l.is_empty() || l.starts_with('#') { continue; }
        let f: Vec<&str> = l.split_whitespace().collect();
        if !header {
            header = true;
            if !f[0].eq_ignore_ascii_case("TIME") { return Err(format!("line {ln}: the first column must be TIME (found `{}`)", f[0])); }
            for name in &f[1..] {
                let u = name.to_ascii_uppercase();
                let c = match u.as_str() {
                    "TEMP" => Some((0, 0)), "VCCINT" => Some((1, 0)), "VCCAUX" => Some((2, 0)), "VP" => Some((3, 1)), "VN" => Some((3, -1)),
                    "VREFP" => Some((4, 0)), "VREFN" => Some((5, 0)), "VCCBRAM" => Some((6, 0)),
                    _ => {
                        let pair = |pre: &str| u.strip_prefix(pre).and_then(|r| r.strip_prefix('[')).and_then(|r| r.strip_suffix(']')).and_then(|n| n.parse::<usize>().ok()).filter(|n| *n < 16);
                        pair("VAUXP").map(|n| (16 + n, 1)).or_else(|| pair("VAUXN").map(|n| (16 + n, -1)))
                    }
                };
                if c.is_none() { warns.push(format!("line {ln}: the column `{name}` is not an XADC input; it is ignored")); }
                cols.push(c);
            }
            continue;
        }
        if f.len() != cols.len() + 1 { return Err(format!("line {ln}: {} values, the header names {}", f.len(), cols.len() + 1)); }
        let num = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or(format!("line {ln}: `{s}` is not a number"));
        let t = num(f[0])?;
        if t < 0.0 { return Err(format!("line {ln}: the time {t} is negative")); }
        if let Some(p) = last { if t <= p { return Err(format!("line {ln}: the time {t} is not after the time before it ({p})")); } }
        last = Some(t);
        // channels named by the header start from 0 (a pair: P - N); the others keep the fixed value
        let mut v: Vec<f64> = (0..32).map(nominal).collect();
        for c in cols.iter().flatten() { v[c.0] = 0.0; }
        for (k, c) in cols.iter().enumerate() {
            let Some((ch, sign)) = *c else { continue };
            let x = num(f[k + 1])?;
            v[ch] += if ch == 0 { x * 1000.0 } else { x * 1e6 * if sign < 0 { -1.0 } else { 1.0 } };
        }
        out.push_str(&format!("{}", (t * 1000.0).round() as u64));
        for x in v { out.push_str(&format!(" {}", x.round().clamp(i32::MIN as f64, i32::MAX as f64) as i64)); }
        out.push('\n');
    }
    if !header { return Err("the file has no header line (TIME and the column names)".into()); }
    if out.is_empty() { warns.push("the file has no rows: the fixed values are used".into()); }
    Ok((out, warns))
}

/// Does a design with these primitives need the clock core (an MMCM or a PLL)?
pub fn has_clock_core(prims: &[&str]) -> bool { prims.iter().any(|p| p.starts_with("MMCM") || p.starts_with("PLL") || *p == "rPLL") }

/// Verilog text of the models of `prims` (with the clock core when needed); empty when `prims` is. The XADC, if any, reads fixed values.
pub fn models(prims: &[&str]) -> String { models_with(prims, CORE, &XadcCfg::default(), false) }
/// [`models`] with the XADC's inputs and log.
pub fn models_cfg(prims: &[&str], x: &XadcCfg) -> String { models_with(prims, CORE, x, false) }

/// The same models for the fast Verilator path (`boardsim::harness`): the clock core without delays, its output edges made by the
/// harness's C++ loop (report 61 L5).
pub fn harness_models(prims: &[&str], x: &XadcCfg) -> String { models_with(prims, CORE_HARNESS, x, true) }

/// Whether the sources connect STARTUPE2's CFGMCLK (`.CFGMCLK(net)`; comments skipped): the 65 MHz clock is made only then.
pub fn cfgmclk_used(sources: &[&str]) -> bool {
    sources.iter().any(|s| {
        let t = strip_comments(s);
        let mut rest = t.as_str();
        while let Some(i) = rest.find(".CFGMCLK") {
            rest = &rest[i + 8..];
            let r = rest.trim_start();
            if let Some(inner) = r.strip_prefix('(') { if inner.trim_start().chars().next().map_or(false, |c| c != ')') { return true; } }
        }
        false
    })
}

/// The flash model (both modules: the core and the module for students' testbenches), without its copyright line.
pub fn qspi_flash_text() -> String {
    let body = QSPI_V.trim_start_matches('\n');
    format!("\n{}", body.split_once('\n').map_or(body, |x| x.1))
}
const QSPI_V: &str = include_str!("boardsim/models/qspi_flash.v");

/// The STARTUPE2 model (report 67 section 3.2) for these settings; `harness`: CFGMCLK from the harness's C++ edge loop (no delays).
fn startup_text(s: &StartupCfg, harness: bool) -> String {
    let w = |bit: u8| s.root.as_ref().map_or(String::new(), |r| format!(" {r}{QSPI_WFL} = {r}{QSPI_WFL} | 3'd{};", 1u8 << bit));
    let write = s.root.as_ref().map_or(String::new(), |r| format!(" {r}{QSPI_CCLK} = cclk;"));
    let mclk = if !s.mclk { "  // CFGMCLK is not connected in the design: not made\n".to_string() }
        else if harness {
            "  // CFGMCLK, 65 MHz, from the harness's edge loop\n  import \"DPI-C\" function int similera_pll_new();\n  import \"DPI-C\" function void similera_pll_start(input int id, input int k, input real t_ns, input real period_ns, input real high_ns);\n  import \"DPI-C\" function int similera_pll_get(input int id);\n  integer mid = -1, lv;\n  initial begin mid = similera_pll_new(); similera_pll_start(mid, 0, 0.0, 15.3846, 7.6923); end\n  always @(similera_board_top.in_similera_pll_tick) if (mid >= 0) begin lv = similera_pll_get(mid); mclk = lv[0]; end\n".to_string()
        } else { "  // CFGMCLK, 65 MHz typical (UG470)\n  initial forever #7.692 mclk = ~mclk;\n".to_string() };
    STARTUP.replace("@MCLK@\n", &mclk).replace("@CSN@", &s.csn).replace("@W0@", &w(0)).replace("@W1@", &w(1)).replace("@W2@", &w(2)).replace("@WRITE@", &write)
}

/// STARTUPE2 (report 67 section 3.2): EOS 1 from the start (the board is configured when the simulation starts); CCLK follows USRCCLKO after
/// three clean rising edges of USRCCLKO (UG470: "the first three clock cycles on USRCCLKO after End of Startup" are not output), from the next
/// falling edge, so the switch makes no edge; with USRCCLKTS = 1 CCLK keeps its level (not Z: 0 -> Z would be a rising edge for the flash).
const STARTUP: &str = r#"
module STARTUPE2 #(parameter PROG_USR = "FALSE", parameter real SIM_CCLK_FREQ = 0.0) (output CFGCLK, output CFGMCLK, output EOS, output PREQ,
    input CLK, input GSR, input GTS, input KEYCLEARB, input PACK, input USRCCLKO, input USRCCLKTS, input USRDONEO, input USRDONETS);
  assign EOS = 1'b1;
  assign CFGCLK = 1'b0;
  assign PREQ = 1'b0;
  reg mclk = 1'b0;
  assign CFGMCLK = mclk;
@MCLK@
  integer n = 0;
  reg prev = 1'b0, sw = 1'b0, cclk = 1'b0, w0 = 1'b0, w1 = 1'b0, w2 = 1'b0;
  function [63:0] tp(input integer dummy); tp = $realtime * 1000.0; endfunction
  always @(USRCCLKO or USRCCLKTS) begin
    // no edge at time 0 (a USRCCLKO that starts high, mode 3, is not a rising edge)
    if ($realtime > 0 && prev === 1'b0 && USRCCLKO === 1'b1 && n < 3) begin
      n = n + 1;
      if (!w1 && (@CSN@) === 1'b0) begin
        w1 = 1'b1;@W1@
        $display("SIMILERA qspi: a USRCCLKO edge while CS# is low before the switch: the first three USRCCLKO cycles after configuration do not reach the flash (UG470) (at %0d ps)", tp(0));
      end
    end
    prev = USRCCLKO;
    if (n >= 3 && !sw && USRCCLKO === 1'b0) sw = 1'b1;
    if (USRCCLKTS === 1'b1) begin
      if (!w2 && (@CSN@) === 1'b0) begin
        w2 = 1'b1;@W2@
        $display("SIMILERA qspi: USRCCLKTS is 1 while CS# is low: CCLK is not driven, the flash gets no clock (at %0d ps)", tp(0));
      end
    end else if (sw && (USRCCLKO === 1'b1) != cclk) begin
      cclk = (USRCCLKO === 1'b1);@WRITE@
    end
  end
  always @(GSR or GTS) if (!w0 && (GSR === 1'b1 || GTS === 1'b1)) begin
    w0 = 1'b1;@W0@
    $display("SIMILERA qspi: GSR or GTS of STARTUPE2 is driven high: not modelled; tie them low (UG470) (at %0d ps)", tp(0));
  end
endmodule
"#;

/// ODDR (UG953, read 2026-12-08; report 68 sections 2.5 and 3.11). Ports and attributes as UG953 lists them. Model choices [I], the guide
/// does not state them: OPPOSITE_EDGE gives D1 at the rising edge of C and D2 at the falling edge; SAME_EDGE takes both at the rising edge
/// and gives D2 at the following falling edge; R wins over S; SRTYPE "SYNC" acts at the next edge, "ASYNC" at once; CE = 0 holds Q (R and
/// S still act). Q is set with blocking assignments, so a clock forwarded through ODDR has no extra delta delay.
const ODDR: &str = r#"
module ODDR #(parameter DDR_CLK_EDGE = "OPPOSITE_EDGE", parameter INIT = 1'b0, parameter SRTYPE = "SYNC", parameter IS_C_INVERTED = 1'b0,
    parameter IS_D1_INVERTED = 1'b0, parameter IS_D2_INVERTED = 1'b0) (output Q, input C, input CE, input D1, input D2, input R, input S);
  reg q = INIT;
  reg d2s = 1'b0, rose = 1'b0;
  assign Q = q;
  wire c = C ^ IS_C_INVERTED;
  wire d1 = D1 ^ IS_D1_INVERTED, d2 = D2 ^ IS_D2_INVERTED;
  localparam integer same = (DDR_CLK_EDGE == "SAME_EDGE") || (DDR_CLK_EDGE == "SAME_EDGE_PIPELINED");
  localparam integer async = (SRTYPE == "ASYNC");
  always @(R or S) if (async) begin if (R === 1'b1) q = 1'b0; else if (S === 1'b1) q = 1'b1; end
  always @(posedge c) begin
    rose = 1'b1;
    if (R === 1'b1) q = 1'b0;
    else if (S === 1'b1) q = 1'b1;
    else if (CE !== 1'b0) begin q = d1; d2s = d2; end
  end
  // a falling edge counts after the first rising edge (Icarus takes the clock's x to 0 at time 0 as one; INIT stays until then)
  always @(negedge c) if (rose) begin
    if (R === 1'b1) q = 1'b0;
    else if (S === 1'b1) q = 1'b1;
    else if (CE !== 1'b0) q = same ? d2s : d2;
  end
endmodule
"#;

fn models_with(prims: &[&str], core: &str, x: &XadcCfg, harness: bool) -> String {
    if prims.is_empty() { return String::new(); }
    let mut o = String::from("\n// ---- SIMILERA behavioural models of 7-series primitives (simulation only; see the SIMILERA notes in the run log) ----\n`timescale 1ns/1ps\n");
    if has_clock_core(prims) { o.push_str(&core.replace("@LOCK@", &LOCK_EDGES.to_string())); }
    for p in prims {
        if *p == "XADC" { o.push_str(&xadc_text(x)); continue; }
        if *p == "STARTUPE2" { o.push_str(&startup_text(&x.startup, harness)); continue; }
        if *p == QSPI_FLASH { o.push_str(&qspi_flash_text()); continue; }
        if *p == ETH_PHY { o.push_str(&crate::boardsim::parts::eth_plain_text()); continue; }
        if *p == "ODDR" { o.push_str(ODDR); continue; }
        if *p == "rPLL" { o.push_str(&GOWIN_PLL.replace("@NAME@", p).replace("@VREN@", "")); continue; }
        if *p == "PLLVR" { o.push_str(&GOWIN_PLL.replace("@NAME@", p).replace("@VREN@", ", input VREN")); continue; }
        o.push_str(match *p {
            "MMCME2_BASE" => MMCME2_BASE, "MMCME2_ADV" => MMCME2_ADV, "PLLE2_BASE" => PLLE2_BASE, "PLLE2_ADV" => PLLE2_ADV,
            "BUFG" => BUFG, "BUFGCE" => BUFGCE, "BUFGMUX" => BUFGMUX, "BUFH" => BUFH, "BUFR" => BUFR, "IBUF" => IBUF, "IBUFG" => IBUFG, "OBUF" => OBUF,
            _ => "",
        });
    }
    o
}

/// The shared clock core: seven outputs and the feedback clock from the measured input period.
const CORE: &str = r#"
module similera_clk_core #(
    parameter NAME = "MMCM", parameter real MULT = 5.0, parameter integer DIVCLK = 1,
    parameter real D0 = 1.0, parameter real D1 = 1.0, parameter real D2 = 1.0, parameter real D3 = 1.0, parameter real D4 = 1.0, parameter real D5 = 1.0, parameter real D6 = 1.0,
    parameter real P0 = 0.0, parameter real P1 = 0.0, parameter real P2 = 0.0, parameter real P3 = 0.0, parameter real P4 = 0.0, parameter real P5 = 0.0, parameter real P6 = 0.0,
    parameter real C0 = 0.5, parameter real C1 = 0.5, parameter real C2 = 0.5, parameter real C3 = 0.5, parameter real C4 = 0.5, parameter real C5 = 0.5, parameter real C6 = 0.5,
    parameter integer CASCADE4 = 0, parameter integer NOUT = 7, parameter real CLKIN_PERIOD = 0.0, parameter real VCO_MIN = 600.0, parameter real VCO_MAX = 1600.0
) (input clkin, input rst, output [6:0] out, output fb, output reg locked);
    localparam integer LOCK_EDGES = @LOCK@;
    reg [7:0] v = 8'd0;
    reg run = 1'b0;
    real tin = 0.0, t_last = 0.0, t0 = 0.0, tnow = 0.0;
    integer edges = 0, gen = 0;
    initial locked = 1'b0;
    assign out = v[6:0];
    // with DIVCLK_DIVIDE 1 the feedback clock is the input clock itself (aligned at lock): a net, much cheaper for Icarus than a generated clock
    assign fb = (DIVCLK == 1) ? (run & clkin) : v[7];
    // effective divide of output k (8: the feedback clock, which runs at f_in / DIVCLK)
    function real div(input integer k);
        case (k)
            0: div = D0; 1: div = D1; 2: div = D2; 3: div = D3; 4: div = (CASCADE4 != 0) ? D4 * D6 : D4; 5: div = D5; 6: div = D6; default: div = MULT;
        endcase
    endfunction
    function real phase(input integer k);
        case (k) 0: phase = P0; 1: phase = P1; 2: phase = P2; 3: phase = P3; 4: phase = P4; 5: phase = P5; 6: phase = P6; default: phase = 0.0; endcase
    endfunction
    function real duty(input integer k);
        case (k) 0: duty = C0; 1: duty = C1; 2: duty = C2; 3: duty = C3; 4: duty = C4; 5: duty = C5; 6: duty = C6; default: duty = 0.5; endcase
    endfunction
    task stop_all(input reg lost);
        begin
            if (lost && run) $display("SIMILERA %0s %m: the input period changed from %.3f ns to %.3f ns at %0t ps: LOCKED falls, the outputs stop until it locks again", NAME, tin, tnow, $time);
            run = 1'b0; locked = 1'b0; edges = 0; gen = gen + 1;
        end
    endtask
    always @(posedge rst) begin stop_all(1'b0); t_last = 0.0; end
    always @(posedge clkin) if (rst !== 1'b1) begin
        if (t_last > 0.0) begin
            tnow = $realtime - t_last;
            if (run && (tnow > tin * 1.01 || tnow < tin * 0.99)) stop_all(1'b1);
            tin = tnow;
        end
        t_last = $realtime;
        if (!run) begin
            edges = edges + 1;
            if (edges >= LOCK_EDGES && tin > 0.0) begin
                t0 = $realtime; gen = gen + 1; run = 1'b1; locked = 1'b1;
                report;
            end
        end
    end
    task report;
        integer k;
        real vco;
        begin
            vco = 1000.0 * MULT / (DIVCLK * tin);
            $display("SIMILERA %0s %m: locked at %0t ps after %0d input clocks; input %.4f MHz (measured), VCO %.3f MHz", NAME, $time, LOCK_EDGES, 1000.0 / tin, vco);
            if (vco < VCO_MIN || vco > VCO_MAX) $display("SIMILERA warning: %0s %m: VCO %.3f MHz is outside %.0f..%.0f MHz; the board would not lock (simulated anyway)", NAME, vco, VCO_MIN, VCO_MAX);
            if (CLKIN_PERIOD > 0.0 && (CLKIN_PERIOD > tin * 1.01 || CLKIN_PERIOD < tin * 0.99)) $display("SIMILERA warning: %0s %m: CLKIN1_PERIOD is %.3f ns but the input clock has %.3f ns (the outputs follow the input)", NAME, CLKIN_PERIOD, tin);
            for (k = 0; k < NOUT; k = k + 1)
                if (div(k) == 1.0) $display("SIMILERA %0s %m: CLKOUT%0d has divide 1 (the VCO, %.3f MHz): taken as unused and held low", NAME, k, vco);
                else $display("SIMILERA %0s %m: CLKOUT%0d %.4f MHz (period %.4f ns), phase %.3f deg, duty %.3f", NAME, k, vco / div(k), tin * DIVCLK / MULT * div(k), phase(k), duty(k));
        end
    endtask
    // one output: a rising edge at t0 + (phase / 360 + n) * period every 1024 periods (so the rounding of the delays to 1 ps does not add up);
    // in between, whole high and low times
    task automatic wave(input integer k);
        real p, ph, dc, t;
        integer my, n, j;
        real hi, lo;
        begin
            my = gen; n = 0;
            p = tin * DIVCLK / MULT * div(k); ph = phase(k) / 360.0; dc = duty(k);
            ph = ph - $floor(ph); hi = dc * p; lo = p - hi;
            if (k < 7 && div(k) == 1.0) wait (!run || my != gen);
            else while (run && my == gen) begin
                t = t0 + (ph + n) * p;
                if (t > $realtime) #(t - $realtime);
                for (j = 0; j < 1024 && run && my == gen; j = j + 1) begin
                    v[k] = 1'b1; #(hi); v[k] = 1'b0;
                    if (j < 1023) #(lo);
                end
                n = n + 1024;
            end
        end
    endtask
    genvar g;
    generate for (g = 0; g < 8; g = g + 1) begin : o
        if (g < NOUT || (g == 7 && DIVCLK != 1)) always begin wait (run); wave(g); end
    end endgenerate
endmodule
"#;

/// The clock core for the fast Verilator path (no delays, `--no-timing`). The input measurement, the lock, the loss of lock and the notes are
/// the timing core's; the output waves are not made here: at lock the core gives each output's first rising edge, period and high time to the
/// harness's C++ loop (`similera_pll_start`), which evaluates the design at each edge and toggles the wrapper's `in_similera_pll_tick`; the
/// core then reads the levels (`similera_pll_get`). A stop sets every output low at once (the timing core finishes the high time first).
const CORE_HARNESS: &str = r#"
module similera_clk_core #(
    parameter NAME = "MMCM", parameter real MULT = 5.0, parameter integer DIVCLK = 1,
    parameter real D0 = 1.0, parameter real D1 = 1.0, parameter real D2 = 1.0, parameter real D3 = 1.0, parameter real D4 = 1.0, parameter real D5 = 1.0, parameter real D6 = 1.0,
    parameter real P0 = 0.0, parameter real P1 = 0.0, parameter real P2 = 0.0, parameter real P3 = 0.0, parameter real P4 = 0.0, parameter real P5 = 0.0, parameter real P6 = 0.0,
    parameter real C0 = 0.5, parameter real C1 = 0.5, parameter real C2 = 0.5, parameter real C3 = 0.5, parameter real C4 = 0.5, parameter real C5 = 0.5, parameter real C6 = 0.5,
    parameter integer CASCADE4 = 0, parameter integer NOUT = 7, parameter real CLKIN_PERIOD = 0.0, parameter real VCO_MIN = 600.0, parameter real VCO_MAX = 1600.0
) (input clkin, input rst, output [6:0] out, output fb, output reg locked);
    import "DPI-C" function int similera_pll_new();
    import "DPI-C" function void similera_pll_start(input int id, input int k, input real t_ns, input real period_ns, input real high_ns);
    import "DPI-C" function void similera_pll_stop(input int id);
    import "DPI-C" function int similera_pll_get(input int id);
    localparam integer LOCK_EDGES = @LOCK@;
    reg [7:0] v = 8'd0;
    reg run = 1'b0;
    real tin = 0.0, t_last = 0.0, t0 = 0.0, tnow = 0.0;
    integer edges = 0, id = -1, k, lv;
    initial locked = 1'b0;
    assign out = v[6:0];
    assign fb = (DIVCLK == 1) ? (run & clkin) : v[7];
    function real div(input integer k);
        case (k)
            0: div = D0; 1: div = D1; 2: div = D2; 3: div = D3; 4: div = (CASCADE4 != 0) ? D4 * D6 : D4; 5: div = D5; 6: div = D6; default: div = MULT;
        endcase
    endfunction
    function real phase(input integer k);
        case (k) 0: phase = P0; 1: phase = P1; 2: phase = P2; 3: phase = P3; 4: phase = P4; 5: phase = P5; 6: phase = P6; default: phase = 0.0; endcase
    endfunction
    function real duty(input integer k);
        case (k) 0: duty = C0; 1: duty = C1; 2: duty = C2; 3: duty = C3; 4: duty = C4; 5: duty = C5; 6: duty = C6; default: duty = 0.5; endcase
    endfunction
    task stop_all(input reg lost);
        begin
            if (lost && run) $display("SIMILERA %0s %m: the input period changed from %.3f ns to %.3f ns at %0t ps: LOCKED falls, the outputs stop until it locks again", NAME, tin, tnow, $time);
            run = 1'b0; locked = 1'b0; edges = 0;
            if (id >= 0) similera_pll_stop(id);
            v = 8'd0;
        end
    endtask
    task start;
        real p, ph;
        begin
            if (id < 0) id = similera_pll_new();
            for (k = 0; k < 8; k = k + 1)
                if ((k < NOUT && div(k) != 1.0) || (k == 7 && DIVCLK != 1)) begin
                    p = tin * DIVCLK / MULT * div(k); ph = phase(k) / 360.0; ph = ph - $floor(ph);
                    similera_pll_start(id, k, t0 + ph * p, p, duty(k) * p);
                end
            lv = similera_pll_get(id); v = lv[7:0];
        end
    endtask
    always @(posedge rst) begin stop_all(1'b0); t_last = 0.0; end
    always @(posedge clkin) if (rst !== 1'b1) begin
        if (t_last > 0.0) begin
            tnow = $realtime - t_last;
            if (run && (tnow > tin * 1.01 || tnow < tin * 0.99)) stop_all(1'b1);
            tin = tnow;
        end
        t_last = $realtime;
        if (!run) begin
            edges = edges + 1;
            if (edges >= LOCK_EDGES && tin > 0.0) begin
                t0 = $realtime; run = 1'b1; locked = 1'b1;
                report;
                start;
            end
        end
    end
    // the harness toggles the tick after it moved an output of any clock core
    always @(similera_board_top.in_similera_pll_tick) if (id >= 0) begin lv = similera_pll_get(id); v = lv[7:0]; end
    task report;
        integer k;
        real vco;
        begin
            vco = 1000.0 * MULT / (DIVCLK * tin);
            $display("SIMILERA %0s %m: locked at %0t ps after %0d input clocks; input %.4f MHz (measured), VCO %.3f MHz", NAME, $time, LOCK_EDGES, 1000.0 / tin, vco);
            if (vco < VCO_MIN || vco > VCO_MAX) $display("SIMILERA warning: %0s %m: VCO %.3f MHz is outside %.0f..%.0f MHz; the board would not lock (simulated anyway)", NAME, vco, VCO_MIN, VCO_MAX);
            if (CLKIN_PERIOD > 0.0 && (CLKIN_PERIOD > tin * 1.01 || CLKIN_PERIOD < tin * 0.99)) $display("SIMILERA warning: %0s %m: CLKIN1_PERIOD is %.3f ns but the input clock has %.3f ns (the outputs follow the input)", NAME, CLKIN_PERIOD, tin);
            for (k = 0; k < NOUT; k = k + 1)
                if (div(k) == 1.0) $display("SIMILERA %0s %m: CLKOUT%0d has divide 1 (the VCO, %.3f MHz): taken as unused and held low", NAME, k, vco);
                else $display("SIMILERA %0s %m: CLKOUT%0d %.4f MHz (period %.4f ns), phase %.3f deg, duty %.3f", NAME, k, vco / div(k), tin * DIVCLK / MULT * div(k), phase(k), duty(k));
        end
    endtask
endmodule
"#;

const MMCME2_BASE: &str = r#"
module MMCME2_BASE #(
    parameter BANDWIDTH = "OPTIMIZED", parameter real CLKFBOUT_MULT_F = 5.000, parameter real CLKFBOUT_PHASE = 0.000, parameter real CLKIN1_PERIOD = 0.000,
    parameter real CLKOUT0_DIVIDE_F = 1.000, parameter real CLKOUT0_DUTY_CYCLE = 0.500, parameter real CLKOUT0_PHASE = 0.000,
    parameter integer CLKOUT1_DIVIDE = 1, parameter real CLKOUT1_DUTY_CYCLE = 0.500, parameter real CLKOUT1_PHASE = 0.000,
    parameter integer CLKOUT2_DIVIDE = 1, parameter real CLKOUT2_DUTY_CYCLE = 0.500, parameter real CLKOUT2_PHASE = 0.000,
    parameter integer CLKOUT3_DIVIDE = 1, parameter real CLKOUT3_DUTY_CYCLE = 0.500, parameter real CLKOUT3_PHASE = 0.000,
    parameter CLKOUT4_CASCADE = "FALSE", parameter integer CLKOUT4_DIVIDE = 1, parameter real CLKOUT4_DUTY_CYCLE = 0.500, parameter real CLKOUT4_PHASE = 0.000,
    parameter integer CLKOUT5_DIVIDE = 1, parameter real CLKOUT5_DUTY_CYCLE = 0.500, parameter real CLKOUT5_PHASE = 0.000,
    parameter integer CLKOUT6_DIVIDE = 1, parameter real CLKOUT6_DUTY_CYCLE = 0.500, parameter real CLKOUT6_PHASE = 0.000,
    parameter integer DIVCLK_DIVIDE = 1, parameter real REF_JITTER1 = 0.010, parameter STARTUP_WAIT = "FALSE"
) (
    output CLKFBOUT, output CLKFBOUTB, output CLKOUT0, output CLKOUT0B, output CLKOUT1, output CLKOUT1B, output CLKOUT2, output CLKOUT2B,
    output CLKOUT3, output CLKOUT3B, output CLKOUT4, output CLKOUT5, output CLKOUT6, output LOCKED,
    input CLKFBIN, input CLKIN1, input PWRDWN, input RST
);
    wire [6:0] o;
    wire fb;
    similera_clk_core #(.NAME("MMCME2_BASE"), .MULT(CLKFBOUT_MULT_F), .DIVCLK(DIVCLK_DIVIDE),
        .D0(CLKOUT0_DIVIDE_F), .D1(CLKOUT1_DIVIDE), .D2(CLKOUT2_DIVIDE), .D3(CLKOUT3_DIVIDE), .D4(CLKOUT4_DIVIDE), .D5(CLKOUT5_DIVIDE), .D6(CLKOUT6_DIVIDE),
        .P0(CLKOUT0_PHASE), .P1(CLKOUT1_PHASE), .P2(CLKOUT2_PHASE), .P3(CLKOUT3_PHASE), .P4(CLKOUT4_PHASE), .P5(CLKOUT5_PHASE), .P6(CLKOUT6_PHASE),
        .C0(CLKOUT0_DUTY_CYCLE), .C1(CLKOUT1_DUTY_CYCLE), .C2(CLKOUT2_DUTY_CYCLE), .C3(CLKOUT3_DUTY_CYCLE), .C4(CLKOUT4_DUTY_CYCLE), .C5(CLKOUT5_DUTY_CYCLE), .C6(CLKOUT6_DUTY_CYCLE),
        .CASCADE4(CLKOUT4_CASCADE == "TRUE"), .NOUT(7), .CLKIN_PERIOD(CLKIN1_PERIOD), .VCO_MIN(600.0), .VCO_MAX(1600.0))
        c (.clkin(CLKIN1), .rst(RST === 1'b1 || PWRDWN === 1'b1), .out(o), .fb(fb), .locked(LOCKED));
    assign {CLKOUT0, CLKOUT1, CLKOUT2, CLKOUT3, CLKOUT4, CLKOUT5, CLKOUT6} = {o[0], o[1], o[2], o[3], o[4], o[5], o[6]};
    assign {CLKOUT0B, CLKOUT1B, CLKOUT2B, CLKOUT3B} = ~{o[0], o[1], o[2], o[3]};
    assign CLKFBOUT = fb;
    assign CLKFBOUTB = ~fb;
endmodule
"#;

const MMCME2_ADV: &str = r#"
module MMCME2_ADV #(
    parameter real CLKIN_FREQ_MAX = 1066.000, parameter real CLKIN_FREQ_MIN = 10.000, parameter real CLKPFD_FREQ_MAX = 550.000, parameter real CLKPFD_FREQ_MIN = 10.000,
    parameter real VCOCLK_FREQ_MAX = 1600.000, parameter real VCOCLK_FREQ_MIN = 600.000, parameter BANDWIDTH = "OPTIMIZED",
    parameter real CLKFBOUT_MULT_F = 5.000, parameter real CLKFBOUT_PHASE = 0.000, parameter CLKFBOUT_USE_FINE_PS = "FALSE",
    parameter real CLKIN1_PERIOD = 0.000, parameter real CLKIN2_PERIOD = 0.000,
    parameter real CLKOUT0_DIVIDE_F = 1.000, parameter real CLKOUT0_DUTY_CYCLE = 0.500, parameter real CLKOUT0_PHASE = 0.000, parameter CLKOUT0_USE_FINE_PS = "FALSE",
    parameter integer CLKOUT1_DIVIDE = 1, parameter real CLKOUT1_DUTY_CYCLE = 0.500, parameter real CLKOUT1_PHASE = 0.000, parameter CLKOUT1_USE_FINE_PS = "FALSE",
    parameter integer CLKOUT2_DIVIDE = 1, parameter real CLKOUT2_DUTY_CYCLE = 0.500, parameter real CLKOUT2_PHASE = 0.000, parameter CLKOUT2_USE_FINE_PS = "FALSE",
    parameter integer CLKOUT3_DIVIDE = 1, parameter real CLKOUT3_DUTY_CYCLE = 0.500, parameter real CLKOUT3_PHASE = 0.000, parameter CLKOUT3_USE_FINE_PS = "FALSE",
    parameter CLKOUT4_CASCADE = "FALSE", parameter integer CLKOUT4_DIVIDE = 1, parameter real CLKOUT4_DUTY_CYCLE = 0.500, parameter real CLKOUT4_PHASE = 0.000, parameter CLKOUT4_USE_FINE_PS = "FALSE",
    parameter integer CLKOUT5_DIVIDE = 1, parameter real CLKOUT5_DUTY_CYCLE = 0.500, parameter real CLKOUT5_PHASE = 0.000, parameter CLKOUT5_USE_FINE_PS = "FALSE",
    parameter integer CLKOUT6_DIVIDE = 1, parameter real CLKOUT6_DUTY_CYCLE = 0.500, parameter real CLKOUT6_PHASE = 0.000, parameter CLKOUT6_USE_FINE_PS = "FALSE",
    parameter COMPENSATION = "ZHOLD", parameter integer DIVCLK_DIVIDE = 1,
    parameter [0:0] IS_CLKINSEL_INVERTED = 1'b0, parameter [0:0] IS_PSEN_INVERTED = 1'b0, parameter [0:0] IS_PSINCDEC_INVERTED = 1'b0,
    parameter [0:0] IS_PWRDWN_INVERTED = 1'b0, parameter [0:0] IS_RST_INVERTED = 1'b0,
    parameter real REF_JITTER1 = 0.010, parameter real REF_JITTER2 = 0.010, parameter SS_EN = "FALSE", parameter SS_MODE = "CENTER_HIGH",
    parameter integer SS_MOD_PERIOD = 10000, parameter STARTUP_WAIT = "FALSE"
) (
    output CLKFBOUT, output CLKFBOUTB, output CLKFBSTOPPED, output CLKINSTOPPED, output CLKOUT0, output CLKOUT0B, output CLKOUT1, output CLKOUT1B,
    output CLKOUT2, output CLKOUT2B, output CLKOUT3, output CLKOUT3B, output CLKOUT4, output CLKOUT5, output CLKOUT6, output [15:0] DO, output DRDY,
    output LOCKED, output PSDONE, input CLKFBIN, input CLKIN1, input CLKIN2, input CLKINSEL, input [6:0] DADDR, input DCLK, input DEN, input [15:0] DI,
    input DWE, input PSCLK, input PSEN, input PSINCDEC, input PWRDWN, input RST
);
    wire [6:0] o;
    wire fb;
    wire sel2 = (CLKINSEL ^ IS_CLKINSEL_INVERTED) === 1'b0;
    similera_clk_core #(.NAME("MMCME2_ADV"), .MULT(CLKFBOUT_MULT_F), .DIVCLK(DIVCLK_DIVIDE),
        .D0(CLKOUT0_DIVIDE_F), .D1(CLKOUT1_DIVIDE), .D2(CLKOUT2_DIVIDE), .D3(CLKOUT3_DIVIDE), .D4(CLKOUT4_DIVIDE), .D5(CLKOUT5_DIVIDE), .D6(CLKOUT6_DIVIDE),
        .P0(CLKOUT0_PHASE), .P1(CLKOUT1_PHASE), .P2(CLKOUT2_PHASE), .P3(CLKOUT3_PHASE), .P4(CLKOUT4_PHASE), .P5(CLKOUT5_PHASE), .P6(CLKOUT6_PHASE),
        .C0(CLKOUT0_DUTY_CYCLE), .C1(CLKOUT1_DUTY_CYCLE), .C2(CLKOUT2_DUTY_CYCLE), .C3(CLKOUT3_DUTY_CYCLE), .C4(CLKOUT4_DUTY_CYCLE), .C5(CLKOUT5_DUTY_CYCLE), .C6(CLKOUT6_DUTY_CYCLE),
        .CASCADE4(CLKOUT4_CASCADE == "TRUE"), .NOUT(7), .CLKIN_PERIOD(CLKIN1_PERIOD), .VCO_MIN(VCOCLK_FREQ_MIN), .VCO_MAX(VCOCLK_FREQ_MAX))
        c (.clkin(sel2 ? CLKIN2 : CLKIN1), .rst((RST ^ IS_RST_INVERTED) === 1'b1 || (PWRDWN ^ IS_PWRDWN_INVERTED) === 1'b1), .out(o), .fb(fb), .locked(LOCKED));
    assign {CLKOUT0, CLKOUT1, CLKOUT2, CLKOUT3, CLKOUT4, CLKOUT5, CLKOUT6} = {o[0], o[1], o[2], o[3], o[4], o[5], o[6]};
    assign {CLKOUT0B, CLKOUT1B, CLKOUT2B, CLKOUT3B} = ~{o[0], o[1], o[2], o[3]};
    assign CLKFBOUT = fb;
    assign CLKFBOUTB = ~fb;
    assign {CLKFBSTOPPED, CLKINSTOPPED} = 2'b00;
    // dynamic reconfiguration and fine phase shift: answered, not modelled
    reg drdy = 1'b0, psdone = 1'b0;
    always @(posedge DCLK) drdy <= (DEN === 1'b1);
    always @(posedge PSCLK) psdone <= ((PSEN ^ IS_PSEN_INVERTED) === 1'b1);
    assign DRDY = drdy;
    assign PSDONE = psdone;
    assign DO = 16'h0000;
endmodule
"#;

const PLLE2_BASE: &str = r#"
module PLLE2_BASE #(
    parameter BANDWIDTH = "OPTIMIZED", parameter integer CLKFBOUT_MULT = 5, parameter real CLKFBOUT_PHASE = 0.000, parameter real CLKIN1_PERIOD = 0.000,
    parameter integer CLKOUT0_DIVIDE = 1, parameter real CLKOUT0_DUTY_CYCLE = 0.500, parameter real CLKOUT0_PHASE = 0.000,
    parameter integer CLKOUT1_DIVIDE = 1, parameter real CLKOUT1_DUTY_CYCLE = 0.500, parameter real CLKOUT1_PHASE = 0.000,
    parameter integer CLKOUT2_DIVIDE = 1, parameter real CLKOUT2_DUTY_CYCLE = 0.500, parameter real CLKOUT2_PHASE = 0.000,
    parameter integer CLKOUT3_DIVIDE = 1, parameter real CLKOUT3_DUTY_CYCLE = 0.500, parameter real CLKOUT3_PHASE = 0.000,
    parameter integer CLKOUT4_DIVIDE = 1, parameter real CLKOUT4_DUTY_CYCLE = 0.500, parameter real CLKOUT4_PHASE = 0.000,
    parameter integer CLKOUT5_DIVIDE = 1, parameter real CLKOUT5_DUTY_CYCLE = 0.500, parameter real CLKOUT5_PHASE = 0.000,
    parameter integer DIVCLK_DIVIDE = 1, parameter real REF_JITTER1 = 0.010, parameter STARTUP_WAIT = "FALSE"
) (
    output CLKFBOUT, output CLKOUT0, output CLKOUT1, output CLKOUT2, output CLKOUT3, output CLKOUT4, output CLKOUT5, output LOCKED,
    input CLKFBIN, input CLKIN1, input PWRDWN, input RST
);
    wire [6:0] o;
    similera_clk_core #(.NAME("PLLE2_BASE"), .MULT(CLKFBOUT_MULT), .DIVCLK(DIVCLK_DIVIDE),
        .D0(CLKOUT0_DIVIDE), .D1(CLKOUT1_DIVIDE), .D2(CLKOUT2_DIVIDE), .D3(CLKOUT3_DIVIDE), .D4(CLKOUT4_DIVIDE), .D5(CLKOUT5_DIVIDE),
        .P0(CLKOUT0_PHASE), .P1(CLKOUT1_PHASE), .P2(CLKOUT2_PHASE), .P3(CLKOUT3_PHASE), .P4(CLKOUT4_PHASE), .P5(CLKOUT5_PHASE),
        .C0(CLKOUT0_DUTY_CYCLE), .C1(CLKOUT1_DUTY_CYCLE), .C2(CLKOUT2_DUTY_CYCLE), .C3(CLKOUT3_DUTY_CYCLE), .C4(CLKOUT4_DUTY_CYCLE), .C5(CLKOUT5_DUTY_CYCLE),
        .NOUT(6), .CLKIN_PERIOD(CLKIN1_PERIOD), .VCO_MIN(800.0), .VCO_MAX(2133.0))
        c (.clkin(CLKIN1), .rst(RST === 1'b1 || PWRDWN === 1'b1), .out(o), .fb(CLKFBOUT), .locked(LOCKED));
    assign {CLKOUT0, CLKOUT1, CLKOUT2, CLKOUT3, CLKOUT4, CLKOUT5} = {o[0], o[1], o[2], o[3], o[4], o[5]};
endmodule
"#;

const PLLE2_ADV: &str = r#"
module PLLE2_ADV #(
    parameter BANDWIDTH = "OPTIMIZED", parameter COMPENSATION = "ZHOLD", parameter STARTUP_WAIT = "FALSE",
    parameter integer CLKOUT0_DIVIDE = 1, parameter integer CLKOUT1_DIVIDE = 1, parameter integer CLKOUT2_DIVIDE = 1, parameter integer CLKOUT3_DIVIDE = 1,
    parameter integer CLKOUT4_DIVIDE = 1, parameter integer CLKOUT5_DIVIDE = 1, parameter integer DIVCLK_DIVIDE = 1, parameter integer CLKFBOUT_MULT = 5,
    parameter real CLKFBOUT_PHASE = 0.000, parameter real CLKIN1_PERIOD = 0.000, parameter real CLKIN2_PERIOD = 0.000,
    parameter real CLKOUT0_DUTY_CYCLE = 0.500, parameter real CLKOUT0_PHASE = 0.000, parameter real CLKOUT1_DUTY_CYCLE = 0.500, parameter real CLKOUT1_PHASE = 0.000,
    parameter real CLKOUT2_DUTY_CYCLE = 0.500, parameter real CLKOUT2_PHASE = 0.000, parameter real CLKOUT3_DUTY_CYCLE = 0.500, parameter real CLKOUT3_PHASE = 0.000,
    parameter real CLKOUT4_DUTY_CYCLE = 0.500, parameter real CLKOUT4_PHASE = 0.000, parameter real CLKOUT5_DUTY_CYCLE = 0.500, parameter real CLKOUT5_PHASE = 0.000,
    parameter [0:0] IS_CLKINSEL_INVERTED = 1'b0, parameter [0:0] IS_PWRDWN_INVERTED = 1'b0, parameter [0:0] IS_RST_INVERTED = 1'b0,
    parameter real REF_JITTER1 = 0.010, parameter real REF_JITTER2 = 0.010, parameter real VCOCLK_FREQ_MAX = 2133.000, parameter real VCOCLK_FREQ_MIN = 800.000,
    parameter real CLKIN_FREQ_MAX = 1066.000, parameter real CLKIN_FREQ_MIN = 19.000, parameter real CLKPFD_FREQ_MAX = 550.0, parameter real CLKPFD_FREQ_MIN = 19.0
) (
    output CLKFBOUT, output CLKOUT0, output CLKOUT1, output CLKOUT2, output CLKOUT3, output CLKOUT4, output CLKOUT5, output DRDY, output LOCKED,
    output [15:0] DO, input CLKFBIN, input CLKIN1, input CLKIN2, input CLKINSEL, input DCLK, input DEN, input DWE, input PWRDWN, input RST,
    input [15:0] DI, input [6:0] DADDR
);
    wire [6:0] o;
    wire sel2 = (CLKINSEL ^ IS_CLKINSEL_INVERTED) === 1'b0;
    similera_clk_core #(.NAME("PLLE2_ADV"), .MULT(CLKFBOUT_MULT), .DIVCLK(DIVCLK_DIVIDE),
        .D0(CLKOUT0_DIVIDE), .D1(CLKOUT1_DIVIDE), .D2(CLKOUT2_DIVIDE), .D3(CLKOUT3_DIVIDE), .D4(CLKOUT4_DIVIDE), .D5(CLKOUT5_DIVIDE),
        .P0(CLKOUT0_PHASE), .P1(CLKOUT1_PHASE), .P2(CLKOUT2_PHASE), .P3(CLKOUT3_PHASE), .P4(CLKOUT4_PHASE), .P5(CLKOUT5_PHASE),
        .C0(CLKOUT0_DUTY_CYCLE), .C1(CLKOUT1_DUTY_CYCLE), .C2(CLKOUT2_DUTY_CYCLE), .C3(CLKOUT3_DUTY_CYCLE), .C4(CLKOUT4_DUTY_CYCLE), .C5(CLKOUT5_DUTY_CYCLE),
        .NOUT(6), .CLKIN_PERIOD(CLKIN1_PERIOD), .VCO_MIN(VCOCLK_FREQ_MIN), .VCO_MAX(VCOCLK_FREQ_MAX))
        c (.clkin(sel2 ? CLKIN2 : CLKIN1), .rst((RST ^ IS_RST_INVERTED) === 1'b1 || (PWRDWN ^ IS_PWRDWN_INVERTED) === 1'b1), .out(o), .fb(CLKFBOUT), .locked(LOCKED));
    assign {CLKOUT0, CLKOUT1, CLKOUT2, CLKOUT3, CLKOUT4, CLKOUT5} = {o[0], o[1], o[2], o[3], o[4], o[5]};
    reg drdy = 1'b0;
    always @(posedge DCLK) drdy <= (DEN === 1'b1);
    assign DRDY = drdy;
    assign DO = 16'h0000;
endmodule
"#;

/// The PLL of the Gowin GW1N family (`rPLL`; `PLLVR` is the same with VREN).
const GOWIN_PLL: &str = r#"
module @NAME@ #(
    parameter FCLKIN = "100.0", parameter DYN_IDIV_SEL = "false", parameter integer IDIV_SEL = 0, parameter DYN_FBDIV_SEL = "false", parameter integer FBDIV_SEL = 0,
    parameter DYN_ODIV_SEL = "false", parameter integer ODIV_SEL = 8, parameter [8*4-1:0] PSDA_SEL = "0000", parameter DYN_DA_EN = "false", parameter DUTYDA_SEL = "1000",
    parameter CLKOUT_FT_DIR = 1'b1, parameter CLKOUTP_FT_DIR = 1'b1, parameter integer CLKOUT_DLY_STEP = 0, parameter integer CLKOUTP_DLY_STEP = 0,
    parameter CLKFB_SEL = "internal", parameter CLKOUT_BYPASS = "false", parameter CLKOUTP_BYPASS = "false", parameter CLKOUTD_BYPASS = "false",
    parameter integer DYN_SDIV_SEL = 2, parameter CLKOUTD_SRC = "CLKOUT", parameter CLKOUTD3_SRC = "CLKOUT", parameter DEVICE = "GW1N-1"
) (
    output CLKOUT, output CLKOUTP, output CLKOUTD, output CLKOUTD3, output LOCK,
    input CLKIN, input CLKFB, input [5:0] FBDSEL, input [5:0] IDSEL, input [5:0] ODSEL, input [3:0] DUTYDA, input [3:0] PSDA, input [3:0] FDLY, input RESET, input RESET_P@VREN@
);
    wire [6:0] o;
    // the digits "0101" of PSDA_SEL: steps of 22.5 degrees
    localparam integer PH = PSDA_SEL[24] * 8 + PSDA_SEL[16] * 4 + PSDA_SEL[8] * 2 + PSDA_SEL[0];
    // the limits of the chip (Tang Nano 1K; 20K; else 9K and 4K)
    localparam integer NZ = DEVICE == "GW1NZ-1" || DEVICE == "GW1NZ-1C", A18 = DEVICE == "GW2A-18" || DEVICE == "GW2A-18C" || DEVICE == "GW2AR-18" || DEVICE == "GW2AR-18C";
    similera_clk_core #(.NAME("@NAME@"), .MULT((FBDIV_SEL + 1) * ODIV_SEL), .DIVCLK(IDIV_SEL + 1),
        .D0(ODIV_SEL), .D1(ODIV_SEL), .D2(ODIV_SEL * DYN_SDIV_SEL), .D3(ODIV_SEL * 3), .P1(PH * 22.5), .NOUT(4), .VCO_MIN(A18 ? 500.0 : 400.0), .VCO_MAX(A18 ? 1250.0 : NZ ? 800.0 : 1200.0))
        c (.clkin(CLKIN), .rst(RESET === 1'b1 || RESET_P === 1'b1), .out(o), .fb(), .locked(LOCK));
    assign {CLKOUT, CLKOUTP, CLKOUTD, CLKOUTD3} = {o[0], o[1], o[2], o[3]};
    initial begin
        $display("SIMILERA @NAME@ %m: CLKOUT0 to CLKOUT3 in the lines of this PLL are CLKOUT, CLKOUTP, CLKOUTD and CLKOUTD3");
        if (DYN_IDIV_SEL == "true" || DYN_FBDIV_SEL == "true" || DYN_ODIV_SEL == "true" || CLKOUT_BYPASS == "true" || CLKOUTP_BYPASS == "true" || CLKOUTD_BYPASS == "true")
            $display("SIMILERA warning: @NAME@ %m: dividers set through inputs and bypasses are not modelled; the clocks follow IDIV_SEL, FBDIV_SEL and ODIV_SEL");
    end
endmodule
"#;

const BUFG: &str = "\nmodule BUFG (output O, input I);\n    assign O = I;\nendmodule\n";
const BUFH: &str = "\nmodule BUFH (output O, input I);\n    assign O = I;\nendmodule\n";
const BUFGCE: &str = r#"
module BUFGCE #(parameter CE_TYPE = "SYNC", parameter [0:0] IS_CE_INVERTED = 1'b0, parameter [0:0] IS_I_INVERTED = 1'b0, parameter SIM_DEVICE = "7SERIES",
    parameter STARTUP_SYNC = "FALSE") (output O, input CE, input I);
    // the enable is taken while the clock is low, so a change of CE does not cut a high pulse short
    wire i = I ^ IS_I_INVERTED;
    reg en = 1'b0;
    always @(i or CE) if (i !== 1'b1) en = (CE ^ IS_CE_INVERTED) === 1'b1;
    assign O = i & en;
endmodule
"#;
const BUFGMUX: &str = r#"
module BUFGMUX #(parameter CLK_SEL_TYPE = "SYNC") (output O, input I0, input I1, input S);
    assign O = S ? I1 : I0;
endmodule
"#;
const BUFR: &str = r#"
module BUFR #(parameter BUFR_DIVIDE = "BYPASS", parameter SIM_DEVICE = "7SERIES") (output O, input CE, input CLR, input I);
    // BYPASS or a divide of 1..8; CLR resets the divider, CE high lets it run
    localparam integer N = (BUFR_DIVIDE == "BYPASS") ? 1 : (BUFR_DIVIDE == "2") ? 2 : (BUFR_DIVIDE == "3") ? 3 : (BUFR_DIVIDE == "4") ? 4
        : (BUFR_DIVIDE == "5") ? 5 : (BUFR_DIVIDE == "6") ? 6 : (BUFR_DIVIDE == "7") ? 7 : (BUFR_DIVIDE == "8") ? 8 : 1;
    reg q = 1'b0;
    integer c = 0;
    always @(posedge CLR) begin q = 1'b0; c = 0; end
    always @(I) if (CLR !== 1'b1 && N > 1 && CE !== 1'b0) begin c = c + 1; if (c >= N) begin c = 0; q = ~q; end end
    assign O = (N == 1) ? (I & (CE !== 1'b0)) : q;
endmodule
"#;
const IBUF: &str = r#"
module IBUF #(parameter CCIO_EN = "TRUE", parameter CAPACITANCE = "DONT_CARE", parameter IBUF_DELAY_VALUE = "0", parameter IBUF_LOW_PWR = "TRUE",
    parameter IFD_DELAY_VALUE = "AUTO", parameter IOSTANDARD = "DEFAULT") (output O, input I);
    assign O = I;
endmodule
"#;
const IBUFG: &str = r#"
module IBUFG #(parameter CAPACITANCE = "DONT_CARE", parameter IBUF_DELAY_VALUE = "0", parameter IBUF_LOW_PWR = "TRUE", parameter IOSTANDARD = "DEFAULT") (output O, input I);
    assign O = I;
endmodule
"#;
const OBUF: &str = r#"
module OBUF #(parameter CAPACITANCE = "DONT_CARE", parameter IOSTANDARD = "DEFAULT", parameter DRIVE = 12, parameter SLEW = "SLOW") (output O, input I);
    assign O = I;
endmodule
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_used_and_undefined_primitives_are_needed() {
        let a = "module top(input clk); wire c; // BUFR in a comment\n MMCME2_BASE #(.CLKFBOUT_MULT_F(10)) m (.CLKIN1(clk)); BUFG b (.I(x), .O(c));\n initial $display(\"IBUF\"); endmodule";
        let b = "module BUFG(output O, input I); assign O = I; endmodule";
        assert_eq!(needed(&[a]), vec!["MMCME2_BASE", "BUFG"]);
        assert_eq!(needed(&[a, b]), vec!["MMCME2_BASE"], "a design's own BUFG wins");
        assert!(needed(&["module t; endmodule"]).is_empty());
        assert_eq!(models(&[]), "");
        let m = models(&["BUFG", "PLLE2_BASE"]);
        assert!(m.contains("module similera_clk_core") && m.contains("module PLLE2_BASE") && m.contains("module BUFG") && !m.contains("module MMCME2_BASE"));
        assert!(!m.contains("@LOCK@") && m.contains(&format!("LOCK_EDGES = {LOCK_EDGES};")));
        assert!(!models(&["IBUF"]).contains("similera_clk_core"));
    }

    /// The four clock models in Icarus (skipped without SIMILERA_BUNDLE): output periods from the measured 100 MHz input, phase, duty, the
    /// fractional MMCM divides, the cascade of CLKOUT4, LOCKED after LOCK_EDGES input clocks, and RST dropping LOCKED and stopping the outputs.
    #[test]
    fn the_clock_models_make_the_right_periods_in_icarus() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        let (iv, vvp) = (b.join("oss/bin/iverilog.exe"), b.join("oss/bin/vvp.exe"));
        if !iv.fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = crate::fsx::temp_dir().join(format!("similera-xprims-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&work);
        crate::fsx::create_dir_all(&work).unwrap();
        let tb = r#"`timescale 1ns/1ps
module t;
    reg clk = 0, rst = 0;
    always #5 clk = ~clk;
    wire m0, m1, m4, ml, a0, al, p0, p1, pl, q0, ql, fb, fbb;
    MMCME2_BASE #(.CLKFBOUT_MULT_F(9.125), .CLKOUT0_DIVIDE_F(36.25), .CLKOUT1_DIVIDE(10), .CLKOUT1_PHASE(90.0), .CLKOUT1_DUTY_CYCLE(0.25),
        .CLKOUT4_CASCADE("TRUE"), .CLKOUT4_DIVIDE(4), .CLKOUT6_DIVIDE(5), .CLKIN1_PERIOD(10.0))
        m (.CLKIN1(clk), .CLKFBIN(fb), .CLKFBOUT(fb), .CLKOUT0(m0), .CLKOUT1(m1), .CLKOUT4(m4), .LOCKED(ml), .PWRDWN(1'b0), .RST(rst));
    MMCME2_ADV #(.CLKFBOUT_MULT_F(20.0), .DIVCLK_DIVIDE(2), .CLKOUT0_DIVIDE_F(10.0))
        a (.CLKIN1(clk), .CLKIN2(1'b0), .CLKINSEL(1'b1), .CLKFBIN(fbb), .CLKFBOUT(fbb), .CLKOUT0(a0), .LOCKED(al), .PWRDWN(1'b0), .RST(1'b0),
           .DADDR(7'd0), .DCLK(1'b0), .DEN(1'b0), .DI(16'd0), .DWE(1'b0), .PSCLK(1'b0), .PSEN(1'b0), .PSINCDEC(1'b0));
    PLLE2_BASE #(.CLKFBOUT_MULT(8), .CLKOUT0_DIVIDE(16), .CLKOUT1_DIVIDE(32)) p (.CLKIN1(clk), .CLKFBIN(), .CLKOUT0(p0), .CLKOUT1(p1), .LOCKED(pl), .PWRDWN(1'b0), .RST(1'b0));
    PLLE2_ADV #(.CLKFBOUT_MULT(16), .DIVCLK_DIVIDE(1), .CLKOUT0_DIVIDE(32)) q (.CLKIN1(clk), .CLKIN2(1'b0), .CLKINSEL(1'b1), .CLKFBIN(), .CLKOUT0(q0), .LOCKED(ql),
        .PWRDWN(1'b0), .RST(1'b0), .DCLK(1'b0), .DEN(1'b0), .DWE(1'b0), .DI(16'd0), .DADDR(7'd0));
    // period between two rising edges, and the high time, of a signal
    task measure(input integer which, output real per, output real high);
        real r1, r2, f1;
        begin
            case (which)
                0: begin @(posedge m0) r1 = $realtime; @(negedge m0) f1 = $realtime; @(posedge m0) r2 = $realtime; end
                1: begin @(posedge m1) r1 = $realtime; @(negedge m1) f1 = $realtime; @(posedge m1) r2 = $realtime; end
                2: begin @(posedge m4) r1 = $realtime; @(negedge m4) f1 = $realtime; @(posedge m4) r2 = $realtime; end
                3: begin @(posedge a0) r1 = $realtime; @(negedge a0) f1 = $realtime; @(posedge a0) r2 = $realtime; end
                4: begin @(posedge p0) r1 = $realtime; @(negedge p0) f1 = $realtime; @(posedge p0) r2 = $realtime; end
                5: begin @(posedge p1) r1 = $realtime; @(negedge p1) f1 = $realtime; @(posedge p1) r2 = $realtime; end
                default: begin @(posedge q0) r1 = $realtime; @(negedge q0) f1 = $realtime; @(posedge q0) r2 = $realtime; end
            endcase
            per = r2 - r1; high = f1 - r1;
        end
    endtask
    real per, high, t_lock, t_m1;
    integer k;
    initial begin
        @(posedge ml) t_lock = $realtime;
        #0.001;   // the ADV models see the clock through the CLKINSEL mux, one delta later
        $display("LOCK %.3f %b %b %b %b", t_lock, ml, al, pl, ql);
        @(posedge m1) t_m1 = $realtime;
        $display("M1PHASE %.3f", t_m1 - t_lock);
        for (k = 0; k < 7; k = k + 1) begin measure(k, per, high); $display("OUT %0d %.4f %.4f", k, per, high); end
        rst = 1; #100;
        $display("RST %b %b", ml, m0);
        rst = 0;
        @(posedge ml) $display("RELOCK %.3f", $realtime);
        $finish;
    end
endmodule
"#;
        let prims = needed(&[tb]);
        assert_eq!(prims, vec!["MMCME2_BASE", "MMCME2_ADV", "PLLE2_BASE", "PLLE2_ADV"]);
        crate::fsx::write(work.join("t.v"), format!("{tb}{}", models(&prims))).unwrap();
        let o = std::process::Command::new(&iv).args(["-g2012", "-s", "t", "-o", "t.vvp", "t.v"]).current_dir(&work).output().unwrap();
        assert!(o.status.success(), "iverilog: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        let o = std::process::Command::new(&vvp).arg("t.vvp").current_dir(&work).output().unwrap();
        let out = String::from_utf8_lossy(&o.stdout).to_string();
        let line = |tag: &str| out.lines().find(|l| l.starts_with(tag)).unwrap_or_else(|| panic!("no {tag} in\n{out}")).to_string();
        let nums = |l: String| l.split_whitespace().skip(1).filter_map(|x| x.parse::<f64>().ok()).collect::<Vec<_>>();
        // LOCKED after LOCK_EDGES rising edges of the 10 ns clock (the first at 5 ns), all four at the same edge
        let lock = line("LOCK ");
        assert!(lock.ends_with("1 1 1 1"), "{lock}");
        assert!((nums(lock)[0] - (5.0 + 10.0 * (LOCK_EDGES as f64 - 1.0))).abs() < 1e-6);
        // CLKOUT1: period 10 * 10 / 9.125 = 10.959 ns; 90 degrees = a quarter period after the lock edge
        assert!((nums(line("M1PHASE"))[0] - 100.0 / 9.125 / 4.0).abs() < 0.002, "{out}");
        let want = [(36.25 * 10.0 / 9.125, 0.5), (100.0 / 9.125, 0.25), (20.0 * 10.0 / 9.125, 0.5), (10.0, 0.5), (20.0, 0.5), (40.0, 0.5), (20.0, 0.5)];
        for (k, (per, duty)) in want.iter().enumerate() {
            let v = nums(line(&format!("OUT {k} ")));
            assert!((v[1] - per).abs() < 0.002 && (v[2] - per * duty).abs() < 0.002, "output {k}: {v:?}, want {per} ns, duty {duty}\n{out}");
        }
        assert!(line("RST ").ends_with("0 0"), "{out}");
        line("RELOCK");
        // the notes: lock report, the unused divide-1 outputs, no VCO warning for these settings
        assert!(out.contains("SIMILERA MMCME2_BASE") && out.contains("CLKOUT2 has divide 1") && !out.contains("SIMILERA warning"), "{out}");
        let _ = crate::fsx::remove_dir_all(&work);
    }
}

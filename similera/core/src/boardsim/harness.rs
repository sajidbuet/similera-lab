// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The fast Verilator path of the board simulation ("harness", 2026-12-07). Verilator's timing scheduler runs the board testbench's clock,
// delays and VGA monitor at about 1.6 M cycles/s on `vga-paddle`; the same design in a plain C++ loop runs at 12.5 M cycles/s [M] (probe,
// `docs/research/measurements/v2-board/verilator/README.md`). The harness is that loop:
// - a Verilog wrapper (`similera_board_top`) with the design, the parts' models (their temperature and axes as inputs, `parts::vars`) and the microphone
//   model; every design port is a wire inside, reached from C++ through `in_<port>` and `out_<port>`;
// - a generated C++ `main`: it toggles the clock, applies the stimulus file (`--stim`, the lines of `stim_text`) or, live, the control file
//   (`--live`, read every `--poll-ms` of wall time), captures the VGA picture as the monitor model does (same files: `f<n>.txt`, `index.txt`)
//   and writes the VCD of the board's ports.
// It needs a design without delays (those use the timing testbench). The clock models (MMCM, PLL) run here too (report 61 L5): their core
// for this path (`xprims::harness_models`) has no delays, and the loop below makes their output edges (`similera_pll_*`, `PLL_CPP`).
use super::*;

/// The wrapper module (the Verilated top).
pub const TOP: &str = "similera_board_top";

/// Whether the design can run in the harness; Err: why not (then the timing testbench is used). `_prims`: the primitive models it needs
/// (all of them run here since 2026-12-08).
pub fn eligible(m: &BoardMap, _prims: &[&str]) -> Result<(), String> {
    let clk = m.clock.as_deref().ok_or("the design has no port on the board's clock")?;
    if m.ports.iter().find(|p| p.name == clk).map_or(true, |p| p.width != 1) { return Err(format!("the clock `{clk}` is not a one-bit port")); }
    if let Some(p) = m.ports.iter().find(|p| p.width > 64) { return Err(format!("port `{}` is wider than 64 bits", p.name)); }
    Ok(())
}

fn vspec() -> SimSpec { SimSpec { engine: Engine::Verilator, ..Default::default() } }
fn rng(w: u8) -> String { if w > 1 { format!("[{}:0] ", w - 1) } else { String::new() } }
/// A 32-bit signed Verilog literal of `n` (taken as the C++ side takes it: its low 32 bits, signed).
fn sv_int(n: i64) -> String { let v = n as i32 as i64; if v < 0 { format!("-32'sd{}", -v) } else { format!("32'sd{v}") } }
/// The wrapper: ports `in_<p>` for the inputs the C++ sets, `out_<p>` for every other port (outputs and the lines a model drives), the
/// values the parts' models read (`parts::vars`), the design and the models (each kind's harness piece). `build`: the build folder (forward slashes; empty: files next to
/// the program), where the models' files are (the microphone's samples, the microSD card's journal and log). `pll`: the design has a clock core (`xprims::has_clock_core`): the wrapper gets the tick input
/// the core listens to.
pub fn wrapper(m: &BoardMap, overrides: &[(String, String)], build: &str, pll: bool) -> String {
    let wires = periph_tb(m, &vspec()).3;
    let gp = gen_ports(m);
    let vars = parts::vars(m);
    let mut ports: Vec<String> = vec![];
    let mut o = String::new();
    for pt in &m.ports {
        o.push_str(&format!("  wire {}{};\n", rng(pt.width), pt.name));
        if pt.input && !wires.contains(&pt.name) && gp.contains(&pt.name) {
            // a generator port (report 63): set through in_<p>, driven inside (`gen_assigns`), read back through out_<p>
            ports.push(format!("input wire {}in_{}", rng(pt.width), pt.name));
            ports.push(format!("output wire {}out_{}", rng(pt.width), pt.name)); o.push_str(&format!("  assign out_{0} = {0};\n", pt.name));
        }
        else if pt.input && !wires.contains(&pt.name) { ports.push(format!("input wire {}in_{}", rng(pt.width), pt.name)); o.push_str(&format!("  assign {0} = in_{0};\n", pt.name)); }
        else { ports.push(format!("output wire {}out_{}", rng(pt.width), pt.name)); o.push_str(&format!("  assign out_{0} = {0};\n", pt.name)); }
    }
    // U-11 (report 74): the values the parts' models read are registers here, not inputs: Verilator checks every input for a change at
    // every evaluation, and these change only when the user moves a control (53 of them in the samples cost 29-37 % of the run [M]). The
    // C++ keeps them (`SETV`) and counts the one input `in_similera_set_tick` up when one changes (a count, not a toggle: several changes at
    // the same time must not cancel); the block below then reloads them all.
    if !vars.is_empty() {
        ports.push("input wire [31:0] in_similera_set_tick".into());
        o.push_str("  import \"DPI-C\" function int similera_set_get(input int k);\n");
        for v in &vars { o.push_str(&format!("  reg signed [31:0] {} = {};\n", v.port, sv_int(v.env.initial()))); }
        o.push_str("  always @(in_similera_set_tick) begin\n");
        for v in &vars { o.push_str(&format!("    {} = similera_set_get({});\n", v.port, v.k)); }
        o.push_str("  end\n");
    }
    if pll { ports.push("input wire in_similera_pll_tick".into()); }
    // report 67: the clock STARTUPE2 gives the flash, written by its model, read by the VCD writer
    if m.prims.contains(&"STARTUPE2") {
        o.push_str(&qspi_roots(m));
        ports.push(format!("output wire out_{}", crate::xprims::QSPI_CCLK));
        o.push_str(&format!("  assign out_{0} = {0};\n", crate::xprims::QSPI_CCLK));
    }
    let params = if overrides.is_empty() { String::new() } else { format!(" #({})", overrides.iter().map(|(n, v)| format!(".{n}({v})")).collect::<Vec<_>>().join(", ")) };
    o.push_str(&format!("  {}{} dut ({});\n", m.top, params, m.ports.iter().map(|p| format!(".{0}({0})", p.name)).collect::<Vec<_>>().join(", ")));
    let mut pieces = parts::TbOut::default();
    for b in parts::bound(m) { b.kind.model.harness(&b, m, build, &vars, &mut pieces); }
    o.push_str(&pieces.inst);
    o.push_str(&gen_assigns(m, &|p| format!("in_{p}")));
    format!("// Generated by SIMILERA (board-level simulator, fast Verilator path) for top `{}` on board `{}`. Simulation only, not the board. Do not edit.\n\
             `timescale 1ns/1ps\nmodule {TOP} (\n  {}\n);\n{o}endmodule\n{}", m.top, m.board, ports.join(",\n  "), pieces.mods)
}
/// C++ expression of one port bit (`vga_r[3]`, `vga_hs`) of the wrapper's outputs.
fn bit_expr(m: &BoardMap, wires: &[String], bit: &str) -> String {
    let (port, idx) = match bit.split_once('[') { Some((p, i)) => (p, i.trim_end_matches(']').parse::<u32>().unwrap_or(0)), None => (bit, 0) };
    let side = if m.ports.iter().any(|p| p.name == port && p.input && !wires.iter().any(|w| w == port)) && !gen_ports(m).iter().any(|g| g == port) { "in" } else { "out" };
    format!("((T->{side}_{port} >> {idx}) & 1)")
}

/// The generated C++ loop of the harness (see the module notes). Its arguments: `--stim <file>` or `--live <file>` (with `--poll-ms <n>`),
/// `--vcd <file>`, `--vga <dir>`; the microphone's `+similera_mic_n=`, `+similera_mic_rate=` go to the model. `pll`: as for `wrapper`.
pub fn main_cpp(m: &BoardMap, pll: bool) -> String {
    let wires = periph_tb(m, &vspec()).3;
    let bits = stim_bits(m, &wires);
    let vars = parts::vars(m);
    let clk = m.clock.clone().unwrap_or_default();
    let mhz = if m.clock_mhz > 0.0 { m.clock_mhz } else { 100.0 };
    let half_ps = (500_000.0 / mhz).round().max(1.0) as u64;
    let mut c = String::new();
    c.push_str(&format!("// Generated by SIMILERA (board-level simulator, fast Verilator path) for top `{}`. Simulation only, not the board. Do not edit.\n", m.top));
    c.push_str(r#"#include "Vtb.h"
#include "verilated.h"
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <thread>
#include <vector>
static VerilatedContext* C;
static Vtb* T;
static bool DIRTY = true;   // an input changed since the last VCD check
"#);
    // inputs: idle levels, the stimulus indices and the live fields
    c.push_str("static void idle() {\n");
    for p in m.ports.iter().filter(|p| p.input && !wires.contains(&p.name)) {
        let mut v: u64 = 0;
        for i in 0..p.width as usize {
            let bit = if p.width > 1 { format!("{}[{i}]", p.name) } else { p.name.clone() };
            if m.by_bit(&bit).map_or(false, |b| idle_level(m, &b.res)) { v |= 1 << i; }
        }
        c.push_str(&format!("  T->in_{} = {v}ULL;\n", p.name));
    }
    c.push_str("}\n");
    // U-11: the parts' values (see `wrapper`), read by the model through `similera_set_get`
    if !vars.is_empty() {
        let mut init = vec!["0".to_string(); vars.iter().map(|v| v.k + 1).max().unwrap_or(0)];
        for v in &vars { init[v.k] = (v.env.initial() as i32).to_string(); }
        c.push_str(&format!("#include \"Vtb__Dpi.h\"\nstatic int32_t SETV[{}] = {{ {} }};\nextern \"C\" int similera_set_get(int k) {{ return k >= 0 && k < {} ? SETV[k] : 0; }}\n",
            init.len(), init.join(", "), init.len()));
        // after the first evaluation: one more count, so that values set at time 0 (before Verilator has a previous value to compare) load
        c.push_str("static inline void set_reload() { T->in_similera_set_tick++; T->eval(); }\n");
    } else {
        c.push_str("static inline void set_reload() {}\n");
    }
    let set_bit = |b: &str| -> String {
        let (port, idx) = match b.split_once('[') { Some((p, i)) => (p.to_string(), i.trim_end_matches(']').parse::<u32>().unwrap_or(0)), None => (b.to_string(), 0) };
        format!("T->in_{port} = (T->in_{port} & ~(1ULL << {idx})) | ((uint64_t)(v & 1) << {idx});")
    };
    c.push_str("static void set_in(long long i, long long v) {\n  DIRTY = true;\n  switch (i) {\n");
    for (i, b) in bits.iter().enumerate() { c.push_str(&format!("  case {i}: {} break;\n", set_bit(b))); }
    for v in &vars { c.push_str(&format!("  case {}: SETV[{}] = (int32_t)v; T->in_similera_set_tick++; break;\n", parts::stim_var(v.k), v.k)); }
    c.push_str("  default: break;\n  }\n}\n");
    let fields = live_fields(m);
    let fidx: Vec<i64> = fields.iter().map(|f| match f {
        LiveField::Bit(b) => bits.iter().position(|x| x == b).map_or(i64::MIN, |i| i as i64),
        LiveField::Var(v) => parts::stim_var(v.k),
    }).collect();
    c.push_str(&format!("static const int NF = {};\nstatic const long long FIDX[] = {{ {} }};\n", fields.len(), if fidx.is_empty() { "0".to_string() } else { fidx.iter().map(|x| if *x == i64::MIN { "-999".to_string() } else { x.to_string() }).collect::<Vec<_>>().join(", ") }));
    // the VCD's variables: the dumped ports (sensor buses not in live runs), then the live heartbeat
    let dump = dump_list(m, false);
    let mut vars: Vec<(String, u8, bool, String)> = vec![];
    for d in &dump {
        let name = d.trim_start_matches(&format!("{TB_MODULE}.")).to_string();
        let Some(p) = m.ports.iter().find(|p| p.name == name) else { continue };
        let sensor = m.bits.iter().any(|b| b.port == name && not_live(m, &b.res));
        let side = if p.input && !wires.contains(&p.name) && !gen_ports(m).contains(&p.name) { "in" } else { "out" };
        vars.push((name.clone(), p.width.max(1), sensor, format!("T->{side}_{name}")));
    }
    // report 67: CCLK as the flash sees it (not in live runs, like the sensor buses)
    if m.prims.contains(&"STARTUPE2") { let n = crate::xprims::QSPI_CCLK; vars.push((n.to_string(), 1, true, format!("T->out_{n}"))); }
    c.push_str(&format!("static const int NV = {};\nstatic uint64_t LAST[NV + 1];\n", vars.len()));
    c.push_str("static uint64_t get(int i) {\n  switch (i) {\n");
    for (i, v) in vars.iter().enumerate() { c.push_str(&format!("  case {i}: return (uint64_t){};\n", v.3)); }
    c.push_str("  default: return 0;\n  }\n}\n");
    // the per-step check: the outputs only (the inputs change through set_in, which marks them)
    // (live runs: without the lines a live VCD does not record, e.g. ETH_REFCLK, which changes at every edge of its clock)
    let outs_of = |live: bool| -> String {
        let o: Vec<String> = vars.iter().enumerate().filter(|(_, v)| v.3.starts_with("T->out_") && !(live && v.2)).map(|(i, v)| format!("(uint64_t){} != LAST[{i}]", v.3)).collect();
        if o.is_empty() { "false".to_string() } else { o.join(" || ") }
    };
    c.push_str(&format!("static inline bool outs_changed() {{ return {}; }}\n", outs_of(false)));
    c.push_str(&format!("static inline bool outs_changed_live() {{ return {}; }}\n", outs_of(true)));
    c.push_str(&format!("static const char* VNAME[] = {{ {} }};\nstatic const int VW[] = {{ {} }};\nstatic const bool VSENSOR[] = {{ {} }};\n",
        if vars.is_empty() { "\"\"".to_string() } else { vars.iter().map(|v| format!("\"{}\"", v.0)).collect::<Vec<_>>().join(", ") },
        if vars.is_empty() { "1".to_string() } else { vars.iter().map(|v| v.1.to_string()).collect::<Vec<_>>().join(", ") },
        if vars.is_empty() { "false".to_string() } else { vars.iter().map(|v| v.2.to_string()).collect::<Vec<_>>().join(", ") }));
    // the VGA picture
    let vga = parts::vga(m);
    if let Some(v) = &vga {
        // a colour whose four bits are one 4-bit port, most significant first (`vga_r[3]..vga_r[0]`), is read whole
        let whole = |c: usize| -> Option<String> {
            let first = v.rgb[c * 4].as_deref()?;
            let port = first.split_once('[')?.0;
            let four = (0..4).all(|k| v.rgb[c * 4 + k].as_deref() == Some(format!("{port}[{}]", 3 - k).as_str()));
            let w4 = m.ports.iter().find(|p| p.name == port).map_or(false, |p| p.width == 4);
            (four && w4).then(|| { let side = if bit_expr(m, &wires, first).contains("T->in_") { "in" } else { "out" }; format!("((int)T->{side}_{port} << {})", 8 - 4 * c) })
        };
        let rgb: Vec<String> = (0..3).flat_map(|c| match whole(c) {
            Some(e) => vec![e],
            None => (0..4).map(|k| match &v.rgb[c * 4 + k] { Some(b) => format!("({} << {})", bit_expr(m, &wires, b), 11 - (c * 4 + k)), None => "0".into() }).collect(),
        }).collect();
        c.push_str(&format!("static const bool HAS_VGA = true;\nstatic inline int vga_rgb() {{ return (int)({}); }}\nstatic inline int vga_hs() {{ return (int){}; }}\nstatic inline int vga_vs() {{ return (int){}; }}\n",
            rgb.join(" | "), bit_expr(m, &wires, &v.hs), bit_expr(m, &wires, &v.vs)));
    } else {
        c.push_str("static const bool HAS_VGA = false;\nstatic inline int vga_rgb() { return 0; }\nstatic inline int vga_hs() { return 0; }\nstatic inline int vga_vs() { return 0; }\n");
    }
    c.push_str("struct Mode { int w, h, ht, hsb, vt, vsb; double khz; };\nstatic const Mode MODES[] = {\n");
    for md in &VGA_MODES { c.push_str(&format!("  {{ {}, {}, {}, {}, {}, {}, {:.4} }},  // {}\n", md.w, md.h, md.ht, md.hsb, md.vt, md.vsb, md.khz(), md.name)); }
    c.push_str(&format!("}};\nstatic const int NMODES = {};\nstatic const double TOL = {VGA_TOL};\n", VGA_MODES.len()));
    c.push_str(&format!("static const uint64_t HALF_PS = {half_ps}ULL;\nstatic const uint64_t TICK_PS = {}ULL;\n", LIVE_POLL_NS * 1000));
    c.push_str(if pll { PLL_CPP } else { "static const uint64_t PLL_NEXT = UINT64_MAX;   // no clock core (MMCM, PLL) in the design\nstatic inline void pll_step(uint64_t) {}\n" });
    c.push_str(&HARNESS_BODY.replace("in_clk_port_placeholder", &format!("in_{clk}")));
    c
}

/// The output edges of the clock cores (MMCM, PLL; `xprims::harness_models`): each core gives, at lock, each output's first rising edge,
/// period and high time; the loop evaluates the design at every edge (each edge at its exact time from the first one, rounded to 1 ps, so
/// the rounding does not add up) and toggles `in_similera_pll_tick`, on which the cores read their levels.
const PLL_CPP: &str = r#"
// ---------------------------------------------------------------- the clock cores' output edges (MMCM, PLL)
#include "Vtb__Dpi.h"
#include <algorithm>
struct PllOut { int id, k; double t0, p, hi; long long n; bool high; uint64_t next; };
static std::vector<PllOut> PLL;
static std::vector<int> PLL_LEVELS;   // per core: bit k = output k
static uint64_t PLL_NEXT = UINT64_MAX;
static uint64_t pll_at(const PllOut& o) { double t = o.t0 + (double)o.n * o.p + (o.high ? o.hi : 0.0); return t <= 0.0 ? 0 : (uint64_t)(t + 0.5); }
static void pll_fire(PllOut& o) {
    if (!o.high) { o.high = true; PLL_LEVELS[o.id] |= 1 << o.k; } else { o.high = false; PLL_LEVELS[o.id] &= ~(1 << o.k); o.n++; }
    o.next = pll_at(o);
}
static void pll_next() { PLL_NEXT = UINT64_MAX; for (auto& o : PLL) if (o.next < PLL_NEXT) PLL_NEXT = o.next; }
extern "C" int similera_pll_new() { PLL_LEVELS.push_back(0); return (int)PLL_LEVELS.size() - 1; }
extern "C" void similera_pll_start(int id, int k, double t_ns, double period_ns, double high_ns) {
    PllOut o{ id, k, t_ns * 1000.0, period_ns * 1000.0, high_ns * 1000.0, 0, false, 0 };
    o.next = pll_at(o);
    uint64_t now = C->time();
    while (o.next <= now) pll_fire(o);   // an edge at the lock itself (phase 0) is taken at once; the core reads the levels after starting
    PLL.push_back(o); pll_next();
}
extern "C" void similera_pll_stop(int id) {
    PLL.erase(std::remove_if(PLL.begin(), PLL.end(), [id](const PllOut& o) { return o.id == id; }), PLL.end());
    if (id >= 0 && id < (int)PLL_LEVELS.size()) PLL_LEVELS[id] = 0;
    pll_next();
}
extern "C" int similera_pll_get(int id) { return id >= 0 && id < (int)PLL_LEVELS.size() ? PLL_LEVELS[id] : 0; }
// the edges due at `t` (ps), before the evaluation at `t`
static void pll_step(uint64_t t) {
    if (PLL_NEXT > t) return;
    for (auto& o : PLL) while (o.next <= t) pll_fire(o);
    T->in_similera_pll_tick ^= 1;
    pll_next();
}
"#;

/// The fixed part of the harness's C++ (the loop, the VCD writer, the VGA capture, the stimulus and control files).
const HARNESS_BODY: &str = r#"
// ---------------------------------------------------------------- VCD of the board's ports
static FILE* VCD = nullptr;
static std::string VBUF;
static bool LIVE = false;
static int TICK = 0;
static void vcd_id(int i, char* b) { int n = 0; do { b[n++] = (char)(33 + i % 94); i /= 94; } while (i > 0); b[n] = 0; }
static void vcd_val(int i, uint64_t v, int w) {
    char id[8]; vcd_id(i, id);
    if (w == 1) { VBUF += (char)('0' + (int)(v & 1)); VBUF += id; VBUF += '\n'; return; }
    VBUF += 'b';
    for (int k = w - 1; k >= 0; k--) VBUF += (char)('0' + (int)((v >> k) & 1));
    VBUF += ' '; VBUF += id; VBUF += '\n';
}
static void vcd_flush() { if (VCD && !VBUF.empty()) { fwrite(VBUF.data(), 1, VBUF.size(), VCD); VBUF.clear(); fflush(VCD); } }
static void vcd_header() {
    VBUF += "$version SIMILERA board simulation (Verilator, fast path) $end\n$timescale 1ps $end\n $scope module similera_board_tb $end\n";
    char id[8];
    for (int i = 0; i < NV; i++) {
        if (LIVE && VSENSOR[i]) continue;
        vcd_id(i, id);
        VBUF += "  $var wire " + std::to_string(VW[i]) + " " + id + " " + VNAME[i];
        if (VW[i] > 1) VBUF += " [" + std::to_string(VW[i] - 1) + ":0]";
        VBUF += " $end\n";
    }
    if (LIVE) { vcd_id(NV, id); VBUF += std::string("  $var wire 1 ") + id + " similera_live_t $end\n"; }
    VBUF += " $upscope $end\n$enddefinitions $end\n#0\n";
    for (int i = 0; i < NV; i++) { LAST[i] = get(i); if (LIVE && VSENSOR[i]) continue; vcd_val(i, LAST[i], VW[i]); }
    DIRTY = false;
    if (LIVE) { LAST[NV] = 0; vcd_val(NV, 0, 1); }
}
static inline void vcd_dump(uint64_t now) {
    if (!DIRTY && !(LIVE ? outs_changed_live() : outs_changed()) && (!LIVE || (uint64_t)TICK == LAST[NV])) return;
    DIRTY = false;
    bool stamped = false;
    for (int i = 0; i < NV; i++) {
        if (LIVE && VSENSOR[i]) continue;   // not in live VCDs, and not in the live check above
        uint64_t v = get(i);
        if (v != LAST[i]) {
            LAST[i] = v;
            if (!stamped) { VBUF += '#'; VBUF += std::to_string(now); VBUF += '\n'; stamped = true; }
            vcd_val(i, v, VW[i]);
        }
    }
    if (LIVE && (uint64_t)TICK != LAST[NV]) {
        if (!stamped) { VBUF += '#'; VBUF += std::to_string(now); VBUF += '\n'; }
        LAST[NV] = (uint64_t)TICK; vcd_val(NV, LAST[NV], 1);
    }
    if (VBUF.size() > (1u << 20)) { fwrite(VBUF.data(), 1, VBUF.size(), VCD); VBUF.clear(); }
}

// ---------------------------------------------------------------- VGA capture (the monitor model's rules, in C++)
static std::string VGA_DIR;
static double h_last = 0, h_hi = 0, h_lo = 0, h_start = -1, line_ns = 0, v_last = 0, v_hi = 0, v_lo = 0, khz = 0, t0 = 0, tp = 0, t_px = 0;
static int hl = -1, vl = -1, hcnt = 0, vt = 0, vframes = 0, v_new = 0, mode = -1, W = 0, H = 0, HT = 1, HSB = 0, VSB = 0, kline = 0, nframe = 0, fno = -1;
static int row_y = -1, row_x = 0;
static uint64_t VGA_NEXT_PS = UINT64_MAX;   // a lower bound of the next pixel's sampling time (ps): no work before it
static inline void vga_next(double ts) { double p = ts * 1000.0 - 2.0; VGA_NEXT_PS = p > 0 ? (uint64_t)p : 0; }
static std::vector<char> FRAME;   // the frame's text so far (rows of three hex digits a pixel), written at FP
static size_t FP = 0;
// live runs show at most LIVE_MAX_FPS frames a second of wall time (a real monitor's rate): a design in the fast simulation mode would
// otherwise run its game faster than the board; behind that rate (a slow PC) nothing waits, and the pace starts again from there
static double LIVE_MAX_FPS = 15.0;   // `--max-fps` (report 74: Board Simulation's target is 15 frames a second; the samples count 15 frames a demo second)
// 1 ms sleeps (Windows sleeps in steps of about 15.6 ms otherwise); winmm, declared here so <windows.h> and its macros stay out
extern "C" __declspec(dllimport) unsigned int __stdcall timeBeginPeriod(unsigned int);
static std::chrono::steady_clock::time_point PACE_T0, PACE_DUE;
static long long PACE_N = -1;
static bool PACE_WAIT = false;
// at a frame's end: the wall time the next frame may start (the main loop waits for it, reading the inputs meanwhile, so a click is not held
// back by the wait)
static void pace() {
    auto now = std::chrono::steady_clock::now();
    if (PACE_N < 0) { PACE_T0 = now; PACE_N = 0; return; }
    PACE_N++;
    auto due = PACE_T0 + std::chrono::duration_cast<std::chrono::steady_clock::duration>(std::chrono::duration<double>(PACE_N / LIVE_MAX_FPS));
    if (due > now) { PACE_DUE = due; PACE_WAIT = true; }
    else if (now - due > std::chrono::milliseconds(100)) { PACE_T0 = now; PACE_N = 0; }
}
static FILE* VGA_IX = nullptr;   // the index, open for the run (shared for reading; flushed after each line)
static void vga_index(const std::string& s) {
    if (!VGA_IX) VGA_IX = fopen((VGA_DIR + "/index.txt").c_str(), "ab");
    if (VGA_IX) { fputs(s.c_str(), VGA_IX); fflush(VGA_IX); }
}
static void vga_line(double t) {
    t0 = t;
    if (v_new) {
        v_new = 0; kline = 0; mode = -1;
        khz = line_ns > 0 ? 1.0e6 / line_ns : 0.0;
        for (int i = 0; i < NMODES; i++) {
            const Mode& m = MODES[i];
            if (mode < 0 && khz > (1.0 - TOL) * m.khz && khz < (1.0 + TOL) * m.khz && (vframes < 2 || vt == m.vt)) { mode = i; W = m.w; H = m.h; HT = m.ht; HSB = m.hsb; VSB = m.vsb; }
        }
        if (mode >= 0) { fno = nframe; nframe++; }
        else { fno = -1; if (vframes >= 2) vga_index("unknown " + std::to_string((long long)t) + " " + std::to_string(vt) + " " + std::to_string((long long)(khz * 1000.0)) + "\n"); }
    } else kline++;
    int y = kline + 1 - VSB;
    if (fno >= 0 && line_ns > 0 && y >= 0 && y < H) {
        tp = line_ns / HT; row_y = y; row_x = 0; vga_next(t0 + (HSB + 0.5) * tp);
        if (y == 0) FP = 0;
        size_t need = FP + (size_t)W * 3 + 1;
        if (FRAME.size() < need) FRAME.resize(need > (size_t)(W * 3 + 1) * H ? need : (size_t)(W * 3 + 1) * H);
    }
    else { row_y = -1; VGA_NEXT_PS = UINT64_MAX; }
}
// the pixels sampled before time `t` (ns) read the outputs as they are now (before the evaluation at `t`)
static void vga_until(double t) {
    static const char* HEX = "0123456789abcdef";
    if (row_y < 0) return;
    int rgb = -1;
    char* p = FRAME.data() + FP;
    while (row_x < W) {
        double ts = t0 + (HSB + row_x + 0.5) * tp;
        if (ts > t + 1e-6) { FP = p - FRAME.data(); vga_next(ts); return; }
        if (rgb < 0) rgb = vga_rgb();
        p[0] = HEX[(rgb >> 8) & 15]; p[1] = HEX[(rgb >> 4) & 15]; p[2] = HEX[rgb & 15]; p += 3;
        t_px = ts; row_x++;
    }
    *p++ = '\n';
    FP = p - FRAME.data();
    if (row_y == H - 1) {
        FILE* f = fopen((VGA_DIR + "/f" + std::to_string(fno) + ".txt").c_str(), "wb");
        if (f) { fwrite(FRAME.data(), 1, FP, f); fclose(f); }
        vga_index("frame " + std::to_string(fno) + " " + std::to_string((long long)t_px) + " " + std::to_string(mode) + "\n");
        if (LIVE) pace();
    }
    row_y = -1; VGA_NEXT_PS = UINT64_MAX;
}
// after the evaluation at `t`: the sync lines' changes (the vertical one first, as the model's #0.001 orders them)
static void vga_edges(double t) {
    int hs = vga_hs(), vs = vga_vs();
    bool pulse = false;
    if (hs != hl) {
        if (hl == 1) h_hi = t - h_last; else if (hl == 0) h_lo = t - h_last;
        hl = hs; h_last = t;
        if (h_hi > 0 && h_lo > 0 && hs == (h_hi < h_lo ? 1 : 0)) { if (h_start >= 0) line_ns = t - h_start; h_start = t; hcnt++; pulse = true; }
    }
    if (vs != vl) {
        double d = t - v_last;
        if (vl == 1) v_hi = d; else if (vl == 0) v_lo = d;
        vl = vs; v_last = t;
        bool start = (v_hi > 0 && v_lo > 0) ? (vs == (v_hi < v_lo ? 1 : 0)) : (line_ns > 0 && d > 50.0 * line_ns);
        if (start) { vt = hcnt; hcnt = 0; vframes++; v_new = 1; }
    }
    if (pulse) vga_line(t);
}

// ---------------------------------------------------------------- the loop
struct Ev { uint64_t t; long long i, v; };
// `--out-every n` (coarse waveform): the outputs are checked every n-th evaluation, or at once when an input was set (DIRTY)
static unsigned OUT_EVERY = 1, OUT_N = 0;
static void step(uint64_t t) {
    if (HAS_VGA && t >= VGA_NEXT_PS) vga_until(t / 1000.0);
    C->time(t);
    T->eval();
    if (HAS_VGA) vga_edges(t / 1000.0);
    if (OUT_EVERY <= 1 || DIRTY || ++OUT_N >= OUT_EVERY) { OUT_N = 0; vcd_dump(t); }
}
int main(int argc, char** argv) {
    C = new VerilatedContext;
    C->commandArgs(argc, argv);
    T = new Vtb{C};
    std::string stim, ctl, vcd = "board.vcd";
    int poll_ms = 20;
    for (int i = 1; i + 1 < argc; i++) {
        std::string a = argv[i];
        if (a == "--stim") stim = argv[++i]; else if (a == "--live") ctl = argv[++i]; else if (a == "--vcd") vcd = argv[++i];
        else if (a == "--vga") VGA_DIR = argv[++i]; else if (a == "--poll-ms") poll_ms = atoi(argv[++i]);
        else if (a == "--max-fps") { double x = atof(argv[++i]); if (x > 0) LIVE_MAX_FPS = x; }
        else if (a == "--out-every") { int x = atoi(argv[++i]); if (x > 0) OUT_EVERY = (unsigned)x; }
    }
    LIVE = !ctl.empty();
    if (LIVE) timeBeginPeriod(1);
    std::vector<Ev> ev;
    uint64_t end_ps = UINT64_MAX;
    if (!LIVE) {
        FILE* f = fopen(stim.c_str(), "rb");
        if (!f) { printf("SIMILERA error: cannot read the stimulus file %s\n", stim.c_str()); return 1; }
        unsigned long long dt; long long i, v; uint64_t now = 0;
        while (fscanf(f, "%llu %lld %lld", &dt, &i, &v) == 3) { now += dt * 1000ULL; if (i == -1) { end_ps = now; break; } ev.push_back({now, i, v}); }
        fclose(f);
        if (end_ps == UINT64_MAX) { printf("SIMILERA error: the stimulus file ends early\n"); return 1; }
    }
    VCD = fopen(vcd.c_str(), "wb");
    if (!VCD) { printf("SIMILERA error: cannot write %s\n", vcd.c_str()); return 1; }
    idle();
    T->in_clk_port_placeholder = 0;
    size_t e = 0;
    while (e < ev.size() && ev[e].t == 0) { set_in(ev[e].i, ev[e].v); e++; }
    C->time(0);
    T->eval();
    set_reload();
    vcd_header();
    if (HAS_VGA) vga_edges(0.0);
    uint64_t now = 0, tick = TICK_PS;
    long long seq_last = -1;
    // the control file: the inputs' values, written whole by the GUI between two copies of its sequence number (a half-written file is skipped)
    auto poll = [&]() {
        FILE* f = fopen(ctl.c_str(), "rb");
        if (!f) return;
        long long s1 = 0, s2 = -2, v[256]; int got = (fscanf(f, "%lld", &s1) == 1) ? 1 : 0;
        for (int k = 0; k < NF && k < 256 && got == k + 1; k++) if (fscanf(f, "%lld", &v[k]) == 1) got++;
        if (got == NF + 1 && fscanf(f, "%lld", &s2) == 1 && s1 == s2 && s1 != seq_last) { seq_last = s1; for (int k = 0; k < NF; k++) set_in(FIDX[k], v[k]); }
        fclose(f);
    };
    auto wall = std::chrono::steady_clock::now();
    unsigned n = 0;
    while (!C->gotFinish()) {
        uint64_t t = now + HALF_PS;
        // before the clock's next edge: the stimulus changes and the clock cores' edges, in time order
        for (;;) {
            uint64_t te = e < ev.size() ? ev[e].t : UINT64_MAX, tn = te < PLL_NEXT ? te : PLL_NEXT;
            if (tn >= t || tn >= end_ps) break;
            while (e < ev.size() && ev[e].t == tn) { set_in(ev[e].i, ev[e].v); e++; }
            pll_step(tn);
            step(tn); now = tn;
        }
        if (!LIVE && t > end_ps) {
            if (HAS_VGA) vga_until(end_ps / 1000.0);
            if (OUT_EVERY > 1) vcd_dump(now);   // the outputs since the last check (coarse waveform)
            if (now < end_ps) { VBUF += '#'; VBUF += std::to_string(end_ps); VBUF += '\n'; }
            break;
        }
        pll_step(t);
        T->in_clk_port_placeholder ^= 1;
        if (LIVE && t >= tick) { TICK ^= 1; tick += TICK_PS; }
        step(t); now = t;
        if (LIVE) {
            if (PACE_WAIT) {
                // ahead of LIVE_MAX_FPS: wait in steps of poll_ms, reading the inputs after each (they go in at the time the run stands at)
                PACE_WAIT = false;
                vcd_flush();
                for (;;) {
                    auto w = std::chrono::steady_clock::now();
                    if (w >= PACE_DUE) break;
                    auto nx = w + std::chrono::milliseconds(poll_ms);
                    std::this_thread::sleep_until(nx < PACE_DUE ? nx : PACE_DUE);
                    poll();
                }
                wall = std::chrono::steady_clock::now();
            }
            if ((++n & 1023) == 0) {
                auto w = std::chrono::steady_clock::now();
                if (std::chrono::duration_cast<std::chrono::milliseconds>(w - wall).count() >= poll_ms) { wall = w; poll(); vcd_flush(); }
            }
        }
    }
    vcd_flush();
    fclose(VCD);
    if (VGA_IX) fclose(VGA_IX);
    T->final();
    delete T;
    delete C;
    return 0;
}
"#;

/// Live runs show at most this many frames a second of wall time (report 74, author 2026-12-12: 15).
pub const LIVE_MAX_FPS: u32 = 15;
/// "Waveform detail: coarse" (RunOpts::coarse_wave): the outputs are checked for the VCD every this many evaluations (4 clocks) [M report 74:
/// +4-5 % on both samples]; an input change is still recorded at once.
pub const WAVE_COARSE_EVERY: u32 = 8;
/// The harness's arguments for a run (paths as given), live or with the stimulus file; `out_every` > 1: `--out-every` (coarse waveform).
pub fn args(stim: &str, ctl: Option<&str>, vcd: &str, vga_dir: &str, out_every: u32) -> Vec<String> {
    let mut a: Vec<String> = match ctl { Some(c) => vec!["--live".into(), c.into(), "--poll-ms".into(), "20".into(), "--max-fps".into(), LIVE_MAX_FPS.to_string()], None => vec!["--stim".into(), stim.into()] };
    a.extend(["--vcd".to_string(), vcd.into(), "--vga".into(), vga_dir.into()]);
    if out_every > 1 { a.extend(["--out-every".to_string(), out_every.to_string()]); }
    a
}

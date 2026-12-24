// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// G-07 (report 64): testbench skeleton from a module's ports. A SystemVerilog file tb_<module>.sv with every input as a variable, every output as a
// wire, the instance `dut` (parameters passed with their default values, so they are visible and easy to change), a clock and a reset when the module
// has them, a place for the stimulus and the checks, the result line that the G-02 summary reads, and $finish (G-01). Until the student adds a check,
// the result line says "no checks yet", never PASS. Ports come from `project::parse_ports` (ANSI or non-ANSI headers); widths are numbers from the parameter
// defaults.
use crate::fsx::PathExt as _;
use crate::project::{parse_ports, Port};

/// The clock: a one-bit input named clk, clock, clk_i, i_clk or ending in _clk.
fn is_clock(p: &Port) -> bool {
    let n = p.name.to_ascii_lowercase();
    p.input && p.width == 1 && (n == "clk" || n == "clock" || n == "clk_i" || n == "i_clk" || n.ends_with("_clk") || n == "clk100mhz" || n == "sysclk")
}

/// A reset: a one-bit input named rst, reset or a variant; Some(true) when it is active low (rst_n, rstn, resetn, cpu_resetn, nrst, rst_b).
fn reset_kind(p: &Port) -> Option<bool> {
    if !p.input || p.width != 1 { return None; }
    let n = p.name.to_ascii_lowercase();
    let low = ["rst_n", "rstn", "reset_n", "resetn", "nrst", "nreset", "rst_b", "reset_b"];
    if low.iter().any(|x| n == *x || n.ends_with(&format!("_{x}"))) || n.ends_with("resetn") { return Some(true); }
    if n == "rst" || n == "reset" || n == "rst_i" || n == "i_rst" || n.ends_with("_rst") || n.ends_with("_reset") || n == "areset" { return Some(false); }
    None
}

/// `#(parameter W = 28, parameter int N = 4)` of `module` -> [("W", "28"), ("N", "4")] (the default text as written).
pub fn params(text: &str, module: &str) -> Vec<(String, String)> {
    let clean = crate::simnet::strip_comments(text);
    let Some(m) = find_module(&clean, module) else { return vec![] };
    let rest = clean[m..].trim_start();
    let Some(r) = rest.strip_prefix('#') else { return vec![] };
    let r = r.trim_start();
    if !r.starts_with('(') { return vec![]; }
    let mut d = 0; let mut end = 0;
    for (i, c) in r.char_indices() { if c == '(' { d += 1; } else if c == ')' { d -= 1; if d == 0 { end = i; break; } } }
    let body = &r[1..end];
    let mut out = vec![];
    let mut depth = 0; let mut cur = String::new(); let mut items = vec![];
    for c in body.chars() { match c { '(' | '[' | '{' => { depth += 1; cur.push(c) } ')' | ']' | '}' => { depth -= 1; cur.push(c) } ',' if depth == 0 => items.push(std::mem::take(&mut cur)), _ => cur.push(c) } }
    items.push(cur);
    for it in items {
        let Some((lhs, rhs)) = it.split_once('=') else { continue };
        let name = lhs.split_whitespace().last().unwrap_or("").trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).to_string();
        if !name.is_empty() { out.push((name, rhs.trim().to_string())); }
    }
    out
}

/// Index just after `module <name>` in comment-free text (a whole-word match).
fn find_module(clean: &str, module: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(p) = clean[from..].find("module") {
        let at = from + p;
        let before_ok = at == 0 || !clean[..at].chars().last().map_or(false, |c| c.is_ascii_alphanumeric() || c == '_');
        let rest = &clean[at + "module".len()..];
        let r = rest.trim_start();
        if before_ok && r.starts_with(module) && !r[module.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            return Some(at + "module".len() + (rest.len() - r.len()) + module.len());
        }
        from = at + 6;
    }
    None
}

/// True when the port list of `module` names directions in the list itself (ANSI style). The skeleton takes both styles since S7.
pub fn ansi_ports(text: &str, module: &str) -> bool {
    let clean = crate::simnet::strip_comments(text);
    let Some(m) = find_module(&clean, module) else { return false };
    let head = &clean[m..clean[m..].find(';').map_or(clean.len(), |e| m + e)];
    head.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| w == "input" || w == "output" || w == "inout")
}

/// `tb_<module>.sv`, or `tb_<module>_2.sv`... when `taken(name)` says the name is in use.
pub fn file_name(module: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let base = format!("tb_{module}");
    if !taken(&format!("{base}.sv")) { return format!("{base}.sv"); }
    (2..).map(|n| format!("{base}_{n}.sv")).find(|n| !taken(n)).unwrap()
}

/// The testbench text for `module` found in `text`, as module `tb_name` (the file stem). `period_ns` is the clock period (the board's clock).
pub fn skeleton(text: &str, module: &str, tb_name: &str, period_ns: f64) -> Result<String, String> {
    if find_module(&crate::simnet::strip_comments(text), module).is_none() { return Err(format!("module {module} is not in this file")); }
    // S7: both header styles (`parse_ports` reads the directions of a non-ANSI header from the body)
    let ports = parse_ports(text, module);
    if ports.is_empty() { return Err(format!("no ports found in module {module}")); }
    let ps = params(text, module);
    let clk = ports.iter().find(|p| is_clock(p)).map(|p| p.name.clone());
    let rst = ports.iter().find_map(|p| reset_kind(p).map(|low| (p.name.clone(), low)));
    let range = |w: u8| if w > 1 { format!("[{}:0]", w - 1) } else { String::new() };
    let rw = ports.iter().map(|p| range(p.width).len()).max().unwrap_or(0);
    let mut s = String::new();
    s.push_str("`timescale 1ns/1ps\n");
    s.push_str(&format!("// {tb_name}.sv -- testbench for {module}, a skeleton made by SIMILERA (Sources > right-click > New Testbench).\n"));
    s.push_str("// Add the stimulus and the checks below the TODO line. A failed check prints an ERROR line; after Run Simulation the\n");
    s.push_str("// summary in Messages counts them and says PASSED or FAILED. The run ends at $finish.\n");
    s.push_str(&format!("module {tb_name};\n"));
    let ins: Vec<&Port> = ports.iter().filter(|p| p.input).collect();
    let outs: Vec<&Port> = ports.iter().filter(|p| !p.input).collect();
    if !ins.is_empty() { s.push_str(&format!("    // inputs of {module} (driven by this testbench)\n")); }
    for p in &ins {
        let init = if Some(&p.name) == clk.as_ref() { "1'b0".to_string() } else if let Some((r, low)) = &rst { if *r == p.name { if *low { "1'b0".into() } else { "1'b1".into() } } else { "'0".into() } } else { "'0".into() };
        s.push_str(&format!("    logic {:<rw$} {} = {init};\n", range(p.width), p.name));
    }
    if !outs.is_empty() { s.push_str(&format!("    // outputs of {module} (read by this testbench)\n")); }
    for p in &outs { s.push_str(&format!("    wire  {:<rw$} {};\n", range(p.width), p.name)); }
    s.push_str("\n    int errors = 0, checks = 0;\n\n");
    let pp = if ps.is_empty() { String::new() } else { format!("#({}) ", ps.iter().map(|(n, v)| format!(".{n}({v})")).collect::<Vec<_>>().join(", ")) };
    let nw = ports.iter().map(|p| p.name.len()).max().unwrap_or(0);
    s.push_str(&format!("    {module} {pp}dut (\n"));
    for (k, p) in ports.iter().enumerate() {
        s.push_str(&format!("        .{:<nw$}({}){}\n", p.name, p.name, if k + 1 < ports.len() { "," } else { "" }));
    }
    s.push_str("    );\n\n");
    let half = period_ns / 2.0;
    let fmt_ns = |x: f64| if (x - x.round()).abs() < 1e-9 { format!("{}", x.round() as i64) } else { format!("{x}") };
    if let Some(c) = &clk { s.push_str(&format!("    always #{} {c} = ~{c};   // {} ns period ({} MHz)\n\n", fmt_ns(half), fmt_ns(period_ns), fmt_ns(1000.0 / period_ns))); }
    s.push_str("    initial begin\n");
    match (&rst, &clk) {
        (Some((r, low)), Some(c)) => {
            s.push_str(&format!("        // reset for two clock edges\n        {r} = {};\n        repeat (2) @(posedge {c});\n        {r} = {};\n\n", if *low { "1'b0" } else { "1'b1" }, if *low { "1'b1" } else { "1'b0" }));
        }
        (Some((r, low)), None) => { s.push_str(&format!("        // reset\n        {r} = {};\n        #20;\n        {r} = {};\n\n", if *low { "1'b0" } else { "1'b1" }, if *low { "1'b1" } else { "1'b0" })); }
        _ => {}
    }
    let ex_in = ins.iter().find(|p| Some(&p.name) != clk.as_ref() && rst.as_ref().map_or(true, |r| r.0 != p.name));
    let ex_out = outs.first();
    s.push_str("        // TODO: stimulus and checks, for example:\n");
    if let Some(i) = ex_in { s.push_str(&format!("        //   {} = {}'d1;\n", i.name, i.width)); }
    match &clk { Some(c) => s.push_str(&format!("        //   @(posedge {c}); #1;\n")), None => s.push_str("        //   #10;\n") }
    if let Some(o) = ex_out { s.push_str(&format!("        //   checks++;\n        //   if ({} !== {}'d0) begin errors++; $error(\"{} is %0d, expected 0\", {}); end\n", o.name, o.width, o.name, o.name)); }
    s.push('\n');
    match &clk { Some(c) => s.push_str(&format!("        repeat (10) @(posedge {c});\n")), None => s.push_str("        #100;\n") }
    s.push_str("        if (checks == 0) $display(\"TB RESULT: no checks yet (add them below the TODO line)\");\n");
    s.push_str("        else if (errors == 0) $display(\"TB RESULT: PASS (%0d checks)\", checks);\n");
    s.push_str("        else $display(\"TB RESULT: FAIL (%0d errors in %0d checks)\", errors, checks);\n");
    s.push_str("        $finish;\n    end\nendmodule\n");
    Ok(s)
}

/// `similera-cli testbench <project-dir> [--module <name>] [--force]`: writes tb_<module>.sv (the top module by default) into the project.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|x| !x.starts_with("--")) else { eprintln!("usage: similera-cli testbench <project-dir> [--module <name>]"); return 2 };
    let p = match crate::project::Project::load(std::path::Path::new(dir)) { Ok(p) => p, Err(e) => { eprintln!("Error: {e}"); return 1 } };
    let module = a.iter().position(|x| x == "--module").and_then(|i| a.get(i + 1)).cloned().unwrap_or_else(|| p.top.clone());
    let Some(doc) = p.docs.iter().find(|d| crate::project::module_names(&d.text).iter().any(|m| *m == module)) else { eprintln!("Error: no source of the project defines module {module}"); return 1 };
    let name = file_name(&module, &|n| p.dir.join(n).fs_exists());
    let stem = name.trim_end_matches(".sv").to_string();
    match skeleton(&doc.text, &module, &stem, 10.0) {
        Ok(t) => match crate::fsx::write(p.dir.join(&name), t) { Ok(()) => { println!("wrote {} (testbench of {module})", p.dir.join(&name).display()); 0 } Err(e) => { eprintln!("Error: cannot write {name}: {e}"); 1 } },
        Err(e) => { eprintln!("Error: {e}"); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LED: &str = crate::project::LED_V;

    #[test]
    fn a_clocked_module_gets_a_clock_its_inputs_outputs_parameters_and_a_finish() {
        let v = LED.replace("NAME", "led4");
        let t = skeleton(&v, "led4", "tb_led4", 10.0).unwrap();
        assert!(t.contains("module tb_led4;"), "{t}");
        assert!(t.contains("logic       clk = 1'b0;") && t.contains("wire  [3:0] led;"), "{t}");
        assert!(t.contains("led4 #(.W(28)) dut ("), "parameters with their defaults: {t}");
        assert!(t.contains(".clk(clk),") && t.contains(".led(led)\n"), "{t}");
        assert!(t.contains("always #5 clk = ~clk;   // 10 ns period (100 MHz)"), "{t}");
        assert!(t.contains("$finish;") && t.contains("TB RESULT: no checks yet"), "{t}");
        // the G-02 summary reads the result line of an unchanged skeleton as "no checks", not as a pass
        let s = crate::simcheck::summarize(&["TB RESULT: no checks yet (add them below the TODO line)".to_string()]);
        assert_eq!(s.verdict(), crate::simcheck::Verdict::NoChecks);
    }

    #[test]
    fn resets_are_driven_with_their_active_level_and_released() {
        let v = "module c(input logic clk, input logic cpu_resetn, input logic [1:0] sw, output logic [15:0] led); endmodule\n";
        let t = skeleton(v, "c", "tb_c", 10.0).unwrap();
        assert!(t.contains("logic        cpu_resetn = 1'b0;"), "active low starts in reset: {t}");
        assert!(t.contains("cpu_resetn = 1'b0;\n        repeat (2) @(posedge clk);\n        cpu_resetn = 1'b1;"), "{t}");
        let v2 = "module d(input wire clk, rst, input wire [7:0] a, output reg [7:0] q); endmodule\n";
        let t2 = skeleton(v2, "d", "tb_d", 20.0).unwrap();
        assert!(t2.contains("rst = 1'b1;\n        repeat (2) @(posedge clk);\n        rst = 1'b0;"), "{t2}");
        assert!(t2.contains("always #10 clk = ~clk;   // 20 ns period (50 MHz)"), "{t2}");
    }

    #[test]
    fn a_combinational_module_gets_time_steps_and_no_clock() {
        let v = "module add4 #(parameter W = 4) (\n    input  wire [W-1:0] a, b,\n    input  wire cin,\n    output wire [W-1:0] s,\n    output wire cout\n);\nendmodule\n";
        let t = skeleton(v, "add4", "tb_add4", 10.0).unwrap();
        assert!(!t.contains("always #") && t.contains("#100;") && t.contains("//   #10;"), "{t}");
        assert!(t.contains("logic [3:0] a = '0;") && t.contains("logic [3:0] b = '0;") && t.contains("wire  [3:0] s;"), "{t}");
    }

    #[test]
    fn non_ansi_port_lists_get_a_skeleton_and_missing_modules_are_refused() {
        // S7: the directions and widths of a non-ANSI header come from the body
        let v = "module old(a, y);\n  input [3:0] a;\n  output y;\n  assign y = ^a;\nendmodule\n";
        assert!(!ansi_ports(v, "old"));
        let t = skeleton(v, "old", "tb_old", 10.0).unwrap();
        assert!(t.contains("logic [3:0] a = '0;") && t.contains("wire") && t.contains(".y(y)"), "{t}");
        assert!(skeleton(v, "other", "tb_other", 10.0).unwrap_err().contains("not in this file"));
    }

    #[test]
    fn the_file_name_does_not_overwrite_an_existing_testbench() {
        assert_eq!(file_name("cnt", &|_| false), "tb_cnt.sv");
        assert_eq!(file_name("cnt", &|n| n == "tb_cnt.sv" || n == "tb_cnt_2.sv"), "tb_cnt_3.sv");
    }
}

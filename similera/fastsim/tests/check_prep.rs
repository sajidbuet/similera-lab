//! The source preparation: one short text for each rule. The expected texts are those of the JavaScript (web/js/fast/prep.js).
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use similera_fastsim::prep::{port_trouble, prepare};

fn files(t: &str) -> Vec<(String, String)> { vec![("a.v".to_string(), t.to_string())] }
fn read(n: &str) -> Result<String, String> {
    match n { "x.v" => Ok("wire é;\n".into()), "m.hex" => Ok("12 // c\n@4 a_b zz".into()), _ => Err(format!("missing file {n}")) }
}
fn prepared(t: &str, shared: &[(&str, &str)]) -> Result<String, String> {
    let shared: Vec<_> = shared.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    prepare(&files(t), &read, &shared).map(|(f, _)| { assert_eq!(f[0].0, "a.sv"); f[0].1.clone() })
}
fn same(t: &str, want: &str) { assert_eq!(prepared(t, &[]).as_deref(), Ok(want)); }

#[test]
fn includes_and_memory_files() {
    same("a\n\n  `include \"x.v\" // é\nb", "a\nwire é;\n\nb");
    same("a\r\n`include \"x.v\"\r\nb", "a\rwire é;\n\r\nb");   // the empty line between CR and LF belongs to the match, as in JavaScript
    same("initial $readmemh(\"m.hex\", mem); x", "initial begin mem[0] = 8'h12; mem[4] = 8'ha_b; mem[5] = 8'hzz; end x");
    assert_eq!(prepared("`include \"no.v\"", &[]), Err("missing file no.v".into()));
    for t in ["$readmemh(name, mem);", "$readmemh(\"m.hex\", mem, 0, 3);"] { assert_eq!(prepared(t, &[]), Err("a $readmem call with a computed name or a range".into())); }
    assert!(prepared("initial $readmemh(\"m.hex\", mem", &[]).is_err());   // the JavaScript does not end here
}

#[test]
fn delays_and_clock_bits() {
    same("q <= #1 d; p <= /* é */ # (2) e; // <= #1", "q <=    d; p <=               e; // <= #1");
    same("always @(posedge c[ 3 ] or negedge r) q <= d;", "wire similera_ck_0 = c[3]; always @(posedge similera_ck_0 or negedge r) q <= d;");
    assert_eq!(prepared("posedge c[1]", &[]), Err("a clock bit outside an always block".into()));
}

#[test]
fn nonblocking_in_a_combinational_block() {
    same("always @* begin if (a <= b) q <= c <= d; else case (s) 0: {p, r[1]} <= 1; default: p <= 2; endcase end", "always @* begin if (a <= b) q  = c <= d; else case (s) 0: {p, r[1]}  = 1; default: p  = 2; endcase end");
    same("always @(posedge k) q <= d;", "always @(posedge k) q <= d;");
    assert_eq!(prepared("always @* begin q = 1;", &[]), Err("a block without its end".into()));
    assert_eq!(prepared("always @* q = 1", &[]), Err("a statement without its end".into()));
}

#[test]
fn a_counter_for_each_block() {
    let t = "module m; integer i; always @* for (i = 0; i < 4; i = i + 1) a[i] = u.i; always @(posedge k) begin i = 1; end endmodule";
    let want = "module m; integer i; integer  i_similera_1; always @* for (i_similera_1 = 0; i_similera_1 < 4; i_similera_1 = i_similera_1 + 1) a[i_similera_1] = u.i; integer  i_similera_0; always @(posedge k) begin i_similera_0 = 1; end endmodule";
    assert_eq!(prepared(t, &[("m", "i")]).as_deref(), Ok(want)); assert_eq!(prepared(t, &[("other", "i")]).as_deref(), Ok(t)); assert!(prepared(t, &[("m(", "i")]).is_err());
}

#[test]
fn signed_shifts_and_deep_nesting() {
    same("a = b >>> 2; c = $signed(d[3:0]) >>> n;", "a = b >>> 2; c = $signed(d[3:0]) >>> n;");
    assert_eq!(prepared("a = 1 + b >>> 2;", &[]), Err("a signed >>> shift inside a larger expression".into()));
    let deep = format!("always @* {} q = 1;", "if (a) ".repeat(200_000)); assert!(prepared(&deep, &[]).is_ok());
}

#[test]
fn ports_wider_than_their_expression() {
    let log = "a.v:3: warning: Port 2 (d) of module m expects 16 bit(s), given 8.\n"; let trouble = |t: &str| port_trouble(&files(t), log);
    for t in ["m u(.d(a), .e(x + y));", "m u(.d({a, b[3:0]}));", "m u(.d(8'hFF));", "m u(.d( /* none */ ));"] { assert_eq!(trouble(t), "", "{t}"); }
    assert_eq!(trouble("m u(.d(a + b));"), "an expression on a wider port"); assert_eq!(trouble("module t;\nm #(3) u(a, b);"), "an instance with ports by position and different widths");
    assert_eq!(port_trouble(&files("m u(.d(a + b));"), &log.replace("given 8", "given 32")), "");
}

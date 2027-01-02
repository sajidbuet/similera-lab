//! The design check, the source preparation and the testbench reader on files, for the comparison with the JavaScript of SIMILERA Web.
//!
//!   fastsim-check <list>        one line of JSON for each case of the list
//!   fastsim-check -t <list>     the same, with the time in ms of accept (first run, best of ten) and prepare (the same)
//!
//! A list has one `key value` a line: `case <name>`, `dut <instance>` (default: dut), `clk <port>` (default: clk), `vvp <path>`, `log <path>`,
//! `tb <path>`, `file <path> <name>` (a source), `read <path> <name>` (an include or memory file), and `end`, which runs the case. Paths have no
//! spaces. Without a dependency for JSON: the lines are written by hand.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use similera_fastsim::{accept::{accept, Accept}, prep::{port_trouble, prepare}, testbench::{comb, ports_of, read_testbench, Dir, Testbench}};
use std::time::Instant;

/// A text as JSON.stringify writes it.
fn text(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o += "\\\"", '\\' => o += "\\\\", '\n' => o += "\\n", '\r' => o += "\\r", '\t' => o += "\\t", '\u{8}' => o += "\\b", '\u{c}' => o += "\\f",
            c if (c as u32) < 32 => o += &format!("\\u{:04x}", c as u32), c => o.push(c),
        }
    }
    o + "\""
}
fn list<T>(l: &[T], f: impl Fn(&T) -> String) -> String { format!("[{}]", l.iter().map(f).collect::<Vec<_>>().join(",")) }
fn texts(l: &[String]) -> String { list(l, |s| text(s)) }
fn pairs(l: &[(String, String)]) -> String { list(l, |(a, b)| format!("[{},{}]", text(a), text(b))) }
fn number(v: f64) -> String { if v.is_finite() { v.to_string() } else { "null".into() } }

fn show_accept(a: &Accept) -> String {
    format!("{{\"ok\":{},\"reasons\":{},\"shared\":{},\"computed\":{},\"xInit\":{},\"xRun\":{},\"state\":{},\"clkRead\":{},\"clocks\":{}}}",
        a.ok, texts(&a.reasons), pairs(&a.shared), texts(&a.computed), texts(&a.x_init), texts(&a.x_run), texts(&a.state), a.clk_read, texts(&a.clocks))
}
fn show_testbench(t: &Testbench) -> String {
    let mon = t.monitor.as_ref().map_or("null".into(), |m| format!("{{\"dir\":{},\"rgb\":{},\"hs\":{},\"vs\":{},\"modes\":{},\"tol\":{},\"rest\":{}}}", text(&m.dir),
        list(&m.rgb, |b| b.as_ref().map_or("null".into(), |b| text(b))), text(&m.hs), text(&m.vs), list(&m.modes, |q| list(q, |v| number(*v))), number(m.tol), text(&m.rest)));
    // the value as a binary number without leading zeros
    let bits = |v: &Vec<bool>| { let s: String = v.iter().rev().map(|&b| if b { '1' } else { '0' }).collect(); let s = s.trim_start_matches('0'); if s.is_empty() { "0".to_string() } else { s.to_string() } };
    format!("{{\"mon\":{mon},\"top\":{},\"params\":{},\"clk\":{},\"halfNs\":{},\"pollNs\":{},\"ctl\":{},\"vcd\":{},\"fields\":{},\"init\":{},\"dump\":{},\"width\":{},\"wires\":{}}}",
        text(&t.top), text(&t.params), text(&t.clk), number(t.half_ns), number(t.poll_ns), text(&t.ctl), text(&t.vcd), list(&t.fields, |(n, b)| format!("[{},{b}]", text(n))),
        list(&t.init, |(n, v)| format!("[{},{}]", text(n), text(&bits(v)))), texts(&t.dump), list(&t.width, |(n, w)| format!("[{},{w}]", text(n))), texts(&t.wires))
}

#[derive(Default)]
struct Case { name: String, dut: String, clk: String, vvp: String, log: String, tb: Option<String>, files: Vec<(String, String)>, reads: Vec<(String, String)> }

fn run(c: &Case, timed: bool) -> String {
    let read = |n: &str| c.reads.iter().find(|q| q.0 == n).map(|q| q.1.clone()).ok_or_else(|| format!("missing file {n}"));
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now(); let a = accept(&c.vvp, &c.dut, &c.clk); let first_a = ms(t); let t = Instant::now(); let p = prepare(&c.files, &read, &a.shared); let first_p = ms(t);
    let mut o = format!("{{\"case\":{},\"accept\":{},\"trouble\":{}", text(&c.name), show_accept(&a), text(&port_trouble(&c.files, &c.log)));
    o += &match &p { Ok((f, n)) => format!(",\"prepare\":{{\"files\":{},\"comb\":{},\"notes\":{}}}", pairs(f), list(f, |q| text(&comb(&q.1))), texts(n)), Err(e) => format!(",\"prepare\":{{\"error\":{}}}", text(e)) };
    if let Some(tb) = &c.tb { o += &format!(",\"testbench\":{}", read_testbench(tb).map_or_else(|e| format!("{{\"refused\":{}}}", text(&e)), |t| show_testbench(&t))); }
    let dir = |d: Dir| match d { Dir::Input => "input", Dir::Output => "output", Dir::Inout => "inout" };
    if c.dut == "dut" { o += &format!(",\"ports\":{}", ports_of(&c.vvp).map_or_else(|e| format!("{{\"refused\":{}}}", text(&e)), |l| list(&l, |q| format!("[\"{}\",{},{}]", dir(q.dir), q.width, text(&q.name))))); }
    if timed {
        let best = |f: &dyn Fn()| (0..10).map(|_| { let t = Instant::now(); f(); ms(t) }).fold(f64::INFINITY, f64::min);
        o += &format!(",\"ms\":[{first_a:.3},{:.3},{first_p:.3},{:.3}]", best(&|| { accept(&c.vvp, &c.dut, &c.clk); }), best(&|| { let _ = prepare(&c.files, &read, &a.shared); }));
    }
    o + "}"
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); let timed = args.first().is_some_and(|a| a == "-t");
    let Some(path) = args.last().filter(|a| *a != "-t") else { eprintln!("usage: fastsim-check [-t] <list>"); std::process::exit(2) };
    let load = |p: &str| match std::fs::read(p) { Ok(b) => String::from_utf8_lossy(&b).into_owned(), Err(e) => { eprintln!("{p}: {e}"); std::process::exit(2) } };
    let new = || Case { dut: "dut".into(), clk: "clk".into(), ..Case::default() }; let mut c = new();
    for l in load(path).lines() {
        let (key, v) = l.split_once(' ').unwrap_or((l, "")); let named = || { let (p, n) = v.split_once(' ').unwrap_or((v, v)); (n.to_string(), load(p)) };
        match key {
            "case" => c.name = v.into(), "dut" => c.dut = v.into(), "clk" => c.clk = v.into(), "vvp" => c.vvp = load(v), "log" => c.log = load(v), "tb" => c.tb = Some(load(v)),
            "file" => c.files.push(named()), "read" => c.reads.push(named()),
            "end" => { println!("{}", run(&c, timed)); c = new(); }
            "" => {}
            _ => { eprintln!("unknown line: {l}"); std::process::exit(2) }
        }
    }
}

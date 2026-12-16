// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Waveform figures (core/src/wavefig.rs): golden SVG and TikZ files compared byte for byte, determinism, and the edge cases (X and Z,
// bus radixes, a glitch narrower than one drawable unit, a long constant run, a window that cuts a pulse, busy bands, errors).
// `SIMILERA_SNAPSHOT_WRITE=1` writes the golden files instead (only when a change of the output is intended and reviewed).
use similera_core::vcd::{self, Vcd};
use similera_core::wavefig::{self, FigOpts, Format, Marker, Names, Style};
use std::path::PathBuf;
use std::process::Command;

fn dir() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wave-figure") }
fn demo_text() -> String { std::fs::read_to_string(dir().join("demo.vcd")).expect("fixture demo.vcd") }
fn demo() -> Vcd { vcd::parse(&demo_text()).expect("fixture parses") }
const SIGS: [&str; 7] = ["tb.clk", "tb.rst_n", "tb.en", "tb.q", "tb.data[7:0]:hex", "tb.hold", "tb.noise"];

fn opts(v: &Vcd, sigs: &[&str], format: Format) -> FigOpts {
    FigOpts {
        signals: sigs.iter().map(|s| wavefig::resolve(v, s).unwrap()).collect(),
        clock: Some(wavefig::resolve(v, "tb.clk").unwrap()),
        markers: vec![Marker { t_ps: 35_000.0, label: "A".into() }, Marker { t_ps: 103_000.0, label: "glitch".into() }],
        format,
        ..Default::default()
    }
}
fn render(v: &Vcd, o: &FigOpts) -> wavefig::Figure { wavefig::render(v, o, &Style::default()).unwrap_or_else(|e| panic!("{e}")) }
fn svg_of(v: &Vcd, sigs: &[&str], f: impl FnOnce(&mut FigOpts)) -> String {
    let mut o = FigOpts { signals: sigs.iter().map(|s| wavefig::resolve(v, s).unwrap()).collect(), ..Default::default() };
    f(&mut o);
    render(v, &o).text
}
fn count(s: &str, class: &str) -> usize { s.matches(&format!("class=\"{class}\"")).count() }

/// The same small check as the GUI's export tests: every opening tag is closed or self-closed, attribute values are quoted, no stray `&`
/// or `<` in text (mirrors `gui/src/export.rs` `well_formed`).
fn well_formed(x: &str) -> Result<(), String> {
    let mut stack: Vec<String> = vec![];
    let b = x.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' {
            let end = x[i..].find('>').ok_or("unterminated tag")? + i;
            let tag = &x[i + 1..end];
            if tag.starts_with('?') || tag.starts_with('!') { i = end + 1; continue; }
            if let Some(name) = tag.strip_prefix('/') { if stack.pop().as_deref() != Some(name.trim()) { return Err(format!("mismatched </{name}>")); } }
            else {
                let self_closed = tag.ends_with('/');
                let name = tag.trim_end_matches('/').split_whitespace().next().unwrap_or("").to_string();
                if tag.matches('"').count() % 2 != 0 { return Err(format!("odd quotes in <{tag}>")); }
                if tag.contains('<') { return Err("'<' inside a tag".into()); }
                if !self_closed { stack.push(name); }
            }
            i = end + 1;
        } else if b[i] == b'&' {
            let end = x[i..].find(';').ok_or("unterminated entity")? + i;
            if !["amp", "lt", "gt", "quot", "apos"].contains(&&x[i + 1..end]) { return Err(format!("unknown entity &{};", &x[i + 1..end])); }
            i = end + 1;
        } else { i += 1; }
    }
    if stack.is_empty() { Ok(()) } else { Err(format!("unclosed {:?}", stack)) }
}

#[test]
fn golden_files_match_byte_for_byte() {
    let v = demo();
    let write = std::env::var("SIMILERA_SNAPSHOT_WRITE").map_or(false, |x| x == "1");
    let mut bad = vec![];
    for (file, fmt) in [("demo.svg", Format::Svg), ("demo.tex", Format::Tikz), ("demo-body.tex", Format::TikzBody)] {
        let got = render(&v, &opts(&v, &SIGS, fmt)).text;
        let p = dir().join(file);
        if write { if std::fs::read(&p).map_or(true, |w| w != got.as_bytes()) { std::fs::write(&p, got.as_bytes()).unwrap(); } continue; }
        let want = std::fs::read(&p).unwrap_or_else(|_| panic!("golden {} missing (SIMILERA_SNAPSHOT_WRITE=1 writes it)", p.display()));
        if want != got.as_bytes() {
            let w = String::from_utf8_lossy(&want).to_string();
            let line = w.lines().zip(got.lines()).position(|(a, b)| a != b).unwrap_or(w.lines().count().min(got.lines().count()));
            bad.push(format!("{file}: first difference at line {} (golden {} bytes, now {} bytes):\n  was: {:?}\n  now: {:?}", line + 1, want.len(), got.len(), w.lines().nth(line), got.lines().nth(line)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn svg_is_well_formed_and_tikz_is_complete() {
    let v = demo();
    let svg = render(&v, &opts(&v, &SIGS, Format::Svg)).text;
    well_formed(&svg).unwrap_or_else(|e| panic!("{e}"));
    assert!(svg.starts_with("<?xml") && svg.ends_with("</svg>\n"));
    // a label with XML characters is escaped
    let mut o = opts(&v, &["tb.q=q<1> & \"q\""], Format::Svg);
    o.clock = None;
    let s = render(&v, &o).text;
    well_formed(&s).unwrap_or_else(|e| panic!("{e}\n{s}"));
    assert!(s.contains("q&lt;1&gt; &amp; &quot;q&quot;"));
    let tex = render(&v, &opts(&v, &SIGS, Format::Tikz)).text;
    assert!(tex.contains("\\documentclass[tikz,border=1pt]{standalone}") && tex.contains("\\begin{tikzpicture}") && tex.trim_end().ends_with("\\end{document}"));
    assert_eq!(tex.matches("\\begin{tikzpicture}").count(), 1);
    let body = render(&v, &opts(&v, &SIGS, Format::TikzBody)).text;
    assert!(!body.contains("\\documentclass") && body.trim_end().ends_with("\\end{tikzpicture}"));
    assert!(tex.contains(&body), "the standalone document holds the body unchanged");
    // TeX characters in names are escaped (rst_n has an underscore)
    assert!(body.contains("{rst\\_n}"), "{body}");
}

#[test]
fn rendering_is_deterministic_and_order_free_where_order_does_not_matter() {
    let v = demo();
    let a = render(&v, &opts(&v, &SIGS, Format::Svg)).text;
    let b = render(&demo(), &opts(&demo(), &SIGS, Format::Svg)).text;
    assert_eq!(a, b, "the same VCD and options give the same bytes");
    // markers given in the other order
    let mut o = opts(&v, &SIGS, Format::Svg);
    o.markers.reverse();
    assert_eq!(render(&v, &o).text, a, "markers are sorted by time");
    // the bus named with and without its range
    let mut o = opts(&v, &SIGS, Format::Svg);
    o.signals[4] = wavefig::resolve(&v, "tb.data:hex").unwrap();
    assert_eq!(render(&v, &o).text, a);
    // a style file with the keys in another order, giving the built-in values
    let s1 = Style::from_json(r##"{"line_width": 0.8, "font_size": 7, "x_hatch": true}"##).unwrap();
    let s2 = Style::from_json(r##"{"x_hatch": true, "font_size": 7, "line_width": 0.8}"##).unwrap();
    assert_eq!(s1, s2);
    assert_eq!(wavefig::render(&v, &opts(&v, &SIGS, Format::Svg), &s1).unwrap().text, a);
    // the command line with its options in two orders
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wave-figure-order");
    std::fs::create_dir_all(&tmp).unwrap();
    let vcd = dir().join("demo.vcd").display().to_string();
    let (o1, o2) = (tmp.join("one.svg").display().to_string(), tmp.join("two.svg").display().to_string());
    let args1: Vec<String> = [vcd.as_str(), "-o", &o1, "--signals", "tb.clk,tb.q", "--from", "0", "--to", "100ns", "--marker", "10ns:a", "--marker", "20ns:b", "--clock", "tb.clk"].iter().map(|s| s.to_string()).collect();
    let args2: Vec<String> = ["--clock", "tb.clk", "--marker", "20ns:b", "--to", "100ns", "--marker", "10ns:a", "--signals", "tb.clk,tb.q", "-o", &o2, "--from", "0", vcd.as_str()].iter().map(|s| s.to_string()).collect();
    assert_eq!(wavefig::cli(&args1), 0);
    assert_eq!(wavefig::cli(&args2), 0);
    assert_eq!(std::fs::read(&o1).unwrap(), std::fs::read(&o2).unwrap());
}

#[test]
fn x_and_z_are_drawn_by_their_rules() {
    let v = demo();
    // en: X until 12 ns (a hatched band), Z from 120 ns to 160 ns (a dashed line at mid level)
    let s = svg_of(&v, &["tb.en"], |_| {});
    assert_eq!(count(&s, "x"), 1, "{s}");
    assert!(count(&s, "hatch") > 0);
    assert_eq!(count(&s, "z"), 1);
    assert!(s.contains("class=\"z\"") && s.contains("stroke-dasharray=\"2 1.5\""));
    // the bus: all X at the start (an X shape with hatching), partly X at 55 ns shown as 0X, all Z at 75 ns as a line, partly Z at 140 ns as 0Z
    let s = svg_of(&v, &["tb.data"], |_| {});
    assert_eq!(count(&s, "x"), 1);
    assert_eq!(count(&s, "z"), 1);
    assert_eq!(count(&s, "bus-partial"), 2);
    for t in [">XX<", ">0X<", ">0Z<", ">A5<", ">FF<", ">3C<", ">01<", ">00<"] { assert!(s.contains(t), "{t} missing:\n{s}"); }
    // X and Z styling follows the style: no hatching, no dash
    let st = Style::from_json(r##"{"x_hatch": false, "z_dash": false, "x_fill": "#FF0000"}"##).unwrap();
    let o = FigOpts { signals: vec![wavefig::resolve(&v, "tb.en").unwrap()], ..Default::default() };
    let s = wavefig::render(&v, &o, &st).unwrap().text;
    assert_eq!(count(&s, "hatch"), 0);
    assert!(!s.contains("stroke-dasharray"));
    assert!(s.contains("fill=\"#FF0000\""));
}

#[test]
fn bus_values_follow_the_radix() {
    let v = demo();
    let val = |r: &str| svg_of(&v, &[&format!("tb.data:{r}")], |o| { o.from_ps = Some(36_000.0); o.to_ps = Some(54_000.0); });
    // 0xA5 from 35 ns to 55 ns, the only value in this window
    assert!(val("hex").contains(">A5<"));
    assert!(val("bin").contains(">10100101<"));
    assert!(val("dec").contains(">165<"));
    assert!(val("sdec").contains(">-91<"));
    assert!(val("oct").contains(">245<"));
    // a partly unknown value in decimal is X (value4 rule)
    let s = svg_of(&v, &["tb.data:dec"], |o| { o.from_ps = Some(56_000.0); o.to_ps = Some(74_000.0); });
    assert!(s.contains(">X<"), "{s}");
    // a value that does not fit is left out, never cut: 8 binary digits in a 3-unit-wide piece
    let s = svg_of(&v, &["tb.data:bin"], |o| { o.width = Some(60.0); });
    assert!(!s.contains(">10100101<"));
    // one bit of the bus is a 1-bit row
    let s = svg_of(&v, &["tb.data[0]"], |_| {});
    assert!(s.contains(">data[0]<") && count(&s, "level") > 0 && count(&s, "bus") == 0);
    // enum names replace the number when the value has one
    let mut o = FigOpts { signals: vec![wavefig::resolve(&v, "tb.data").unwrap()], from_ps: Some(36_000.0), to_ps: Some(54_000.0), ..Default::default() };
    o.signals[0].names = vec![(0xA5, "BUSY".into())];
    assert!(render(&v, &o).text.contains(">BUSY<"));
}

#[test]
fn a_glitch_narrower_than_a_drawable_unit_is_kept_and_marked() {
    let v = demo();
    let s = svg_of(&v, &["tb.q"], |_| {});
    let f = render(&v, &FigOpts { signals: vec![wavefig::resolve(&v, "tb.q").unwrap()], ..Default::default() });
    assert_eq!(count(&s, "glitch"), 1, "{s}");
    assert!(f.notes.iter().any(|n| n.contains("1 value(s) shorter than 1 unit(s) drawn 1 wide and marked")), "{:?}", f.notes);
    // the pulse is in the level line: q is drawn as one line with the glitch's rise and fall
    let pts = s.split("class=\"level\" points=\"").nth(1).unwrap().split('"').next().unwrap();
    let ys: Vec<&str> = pts.split(' ').map(|p| p.split(',').nth(1).unwrap()).collect();
    let highs = ys.windows(2).filter(|w| w[0] != w[1] && w[1] == "4").count();
    assert_eq!(highs, 3, "three rises: 45 ns, the glitch at 103 ns, 150 ns: {pts}");
    // without the mark (style), the pulse is still drawn
    let st = Style::from_json(r#"{"glitch_mark": false}"#).unwrap();
    let s2 = wavefig::render(&v, &FigOpts { signals: vec![wavefig::resolve(&v, "tb.q").unwrap()], ..Default::default() }, &st).unwrap().text;
    assert_eq!(count(&s2, "glitch"), 0);
    assert_eq!(s2.matches(",4 ").count(), s.matches(",4 ").count());
    // zoomed in, the glitch is wider than a unit: no mark, no note
    let f = render(&v, &FigOpts { signals: vec![wavefig::resolve(&v, "tb.q").unwrap()], from_ps: Some(102_000.0), to_ps: Some(104_000.0), ..Default::default() });
    assert_eq!(count(&f.text, "glitch"), 0);
    assert!(f.notes.is_empty(), "{:?}", f.notes);
}

#[test]
fn dense_changes_become_one_busy_band() {
    let v = demo();
    let f = render(&v, &FigOpts { signals: vec![wavefig::resolve(&v, "tb.noise").unwrap()], ..Default::default() });
    assert_eq!(count(&f.text, "busy"), 1, "{}", f.text);
    assert_eq!(count(&f.text, "glitch"), 0);
    assert!(f.notes.iter().any(|n| n.contains("busy")));
    // zoomed in to the burst, every toggle is drawn
    let f = render(&v, &FigOpts { signals: vec![wavefig::resolve(&v, "tb.noise").unwrap()], from_ps: Some(59_000.0), to_ps: Some(63_000.0), ..Default::default() });
    assert_eq!(count(&f.text, "busy"), 0);
    let pts = f.text.split("class=\"level\" points=\"").nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(pts.split(' ').count(), 2 * 21, "21 runs of 0 and 1 (20 changes), two points each: {pts}");
}

#[test]
fn a_long_constant_run_is_one_line_and_a_cut_pulse_starts_at_the_window() {
    let v = demo();
    let s = svg_of(&v, &["tb.hold"], |_| {});
    assert_eq!(count(&s, "level"), 1);
    let pts = s.split("class=\"level\" points=\"").nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(pts.split(' ').count(), 2, "one straight line for 200 ns of 1: {pts}");
    // q is 1 from 45 ns to 85 ns; a window from 60 ns starts high and falls at 85 ns
    let s = svg_of(&v, &["tb.q"], |o| { o.from_ps = Some(60_000.0); o.to_ps = Some(100_000.0); });
    let pts = s.split("class=\"level\" points=\"").nth(1).unwrap().split('"').next().unwrap();
    let ys: Vec<&str> = pts.split(' ').map(|p| p.split(',').nth(1).unwrap()).collect();
    assert_eq!((ys.first().copied(), ys.last().copied()), (Some("4"), Some("18")), "{pts}");
    // the bus cut by the window has a flat edge there (no slant at the window's start)
    let s = svg_of(&v, &["tb.data"], |o| { o.from_ps = Some(40_000.0); o.to_ps = Some(50_000.0); });
    let pts = s.split("class=\"bus\" points=\"").nth(1).unwrap().split('"').next().unwrap();
    let first: Vec<&str> = pts.split(' ').take(2).collect();
    assert_eq!(first[0].split(',').next(), first[1].split(',').next(), "flat left edge: {pts}");
}

#[test]
fn clock_edges_markers_and_axis() {
    let v = demo();
    let f = render(&v, &opts(&v, &SIGS, Format::Svg));
    // rising edges of clk at 5, 15, ..., 195 ns
    assert_eq!(count(&f.text, "clock-edge"), 20);
    assert_eq!(count(&f.text, "clock-line"), 20);
    assert_eq!(count(&f.text, "marker"), 2);
    assert!(f.text.contains(">glitch<") && f.text.contains(">A<"));
    assert!(f.text.contains(">t (ns)<") && f.text.contains(">200<"));
    // falling edges, and a marker outside the window is noted, not drawn
    let st = Style::from_json(r#"{"clock_edges": "both", "clock_lines": false, "axis": "none"}"#).unwrap();
    let mut o = opts(&v, &["tb.clk"], Format::Svg);
    o.markers.push(Marker { t_ps: 900_000.0, label: "late".into() });
    let f = wavefig::render(&v, &o, &st).unwrap();
    assert_eq!(count(&f.text, "clock-edge"), 39, "every edge after the first value: 5 ns .. 195 ns rising, 10 ns .. 190 ns falling");
    assert_eq!(count(&f.text, "clock-line"), 0);
    assert_eq!(count(&f.text, "tick-label"), 0);
    assert!(f.notes.iter().any(|n| n.contains("late")));
    // a picosecond window gets a ps axis, a microsecond one us
    let s = svg_of(&v, &["tb.q"], |o| { o.from_ps = Some(103_000.0); o.to_ps = Some(103_400.0); });
    assert!(s.contains(">t (ps)<"), "{s}");
    // full names
    let s = svg_of(&v, &["tb.dut.q"], |o| o.names = Names::Full);
    assert!(s.contains(">tb.dut.q<"));
}

#[test]
fn names_resolve_and_errors_say_why() {
    let v = demo();
    // `q` is in tb and in tb.dut: the shallower one is taken; dut.q is the inner one
    assert_eq!(v.vars[wavefig::resolve(&v, "q").unwrap().var].scope, "tb");
    assert_eq!(v.vars[wavefig::resolve(&v, "dut.q").unwrap().var].scope, "tb.dut");
    assert_eq!(wavefig::resolve(&v, "tb.data[3]").unwrap().bit, Some(3));
    assert_eq!(wavefig::resolve(&v, "tb.data:bin=Data").unwrap().label.as_deref(), Some("Data"));
    let e = wavefig::resolve(&v, "tb.nope").unwrap_err();
    assert!(e.contains("`tb.nope` is not in the VCD"), "{e}");
    assert!(wavefig::resolve(&v, "tb.data[9]").unwrap_err().contains("outside"));
    assert!(wavefig::resolve(&v, "tb.data[3:0]").unwrap_err().contains("4 bits"));
    assert!(wavefig::resolve(&v, "tb.data:hexx").unwrap_err().contains("unknown radix"));
    // two at the same depth
    let two = vcd::parse("$timescale 1ns $end\n$scope module t $end\n$scope module a $end\n$var wire 1 ! q $end\n$upscope $end\n$scope module b $end\n$var wire 1 \" q $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n1\"\n#10\n").unwrap();
    assert!(wavefig::resolve(&two, "q").unwrap_err().contains("ambiguous"));
    // empty selection, empty window, a bus as the clock
    let e = wavefig::render(&v, &FigOpts::default(), &Style::default()).unwrap_err();
    assert!(e.contains("no signals selected"), "{e}");
    let e = wavefig::render(&v, &FigOpts { signals: vec![wavefig::resolve(&v, "tb.q").unwrap()], from_ps: Some(50_000.0), to_ps: Some(50_000.0), ..Default::default() }, &Style::default()).unwrap_err();
    assert!(e.contains("window is empty"), "{e}");
    let e = wavefig::render(&v, &FigOpts { signals: vec![wavefig::resolve(&v, "tb.q").unwrap()], clock: Some(wavefig::resolve(&v, "tb.data").unwrap()), ..Default::default() }, &Style::default()).unwrap_err();
    assert!(e.contains("8 bits wide"), "{e}");
    // style errors name the key
    let e = Style::from_json(r##"{"colour": "#000000"}"##).unwrap_err();
    assert!(e.contains("unknown field `colour`"), "{e}");
    assert!(Style::from_json(r#"{"line_color": "black"}"#).unwrap_err().contains("line_color"));
    assert!(Style::from_json(r#"{"axis": "left"}"#).unwrap_err().contains("axis"));
    assert!(Style::from_json(r#"{"min_pulse": 0}"#).unwrap_err().contains("min_pulse"));
}

#[test]
fn changes_at_one_time_stamp_keep_the_last() {
    let v = vcd::parse("$timescale 1ns $end\n$scope module t $end\n$var wire 1 ! a $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n#10\n1!\n0!\n#20\n0!\n#40\n").unwrap();
    let s = svg_of(&v, &["a"], |_| {});
    // 0 throughout: the 1 at 10 ns lasts no time, and the 0 at 20 ns is no change
    let pts = s.split("class=\"level\" points=\"").nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(pts.split(' ').count(), 2, "{pts}");
    assert_eq!(count(&s, "glitch"), 0);
}

#[test]
fn the_built_in_and_example_styles_parse() {
    let d = Style::default();
    assert_eq!(Style::from_json(&d.to_json()).unwrap(), d, "the built-in style written as JSON reads back the same");
    let ex = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/user/wave-figure-style.example.json");
    let t = std::fs::read_to_string(&ex).unwrap_or_else(|e| panic!("{}: {e}", ex.display()));
    let st = Style::from_json(&t).unwrap_or_else(|e| panic!("{e}"));
    let v = demo();
    let s = wavefig::render(&v, &opts(&v, &SIGS, Format::Svg), &st).unwrap().text;
    well_formed(&s).unwrap();
}

#[test]
fn the_command_line_writes_files_and_uses_exit_codes() {
    let exe = env!("CARGO_BIN_EXE_similera-cli");
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wave-figure-cli");
    std::fs::create_dir_all(&tmp).unwrap();
    let vcd = dir().join("demo.vcd");
    let run = |args: &[&str]| { let o = Command::new(exe).args(args).output().unwrap(); (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string()) };
    let out = tmp.join("cli.tex");
    let (c, so, se) = run(&["wave-figure", vcd.to_str().unwrap(), "-o", out.to_str().unwrap(), "--signals", "tb.clk,tb.q", "--to", "120ns"]);
    assert_eq!(c, 0, "{so}{se}");
    assert!(std::fs::read_to_string(&out).unwrap().contains("\\documentclass"), "the .tex extension picks the standalone TikZ format");
    assert!(se.contains("note:"), "the glitch is noted: {se}");
    let (c, so, _) = run(&["wave-figure", vcd.to_str().unwrap(), "-o", "-", "--format", "tikz-body", "--signals", "tb.q"]);
    assert_eq!(c, 0);
    assert!(so.starts_with("% SIMILERA waveform figure") && !so.contains("\\documentclass"));
    let (c, _, se) = run(&["wave-figure", vcd.to_str().unwrap(), "-o", "-", "--signals", "tb.nope"]);
    assert_eq!(c, 1, "{se}");
    assert!(se.contains("not in the VCD"));
    let (c, _, se) = run(&["wave-figure", vcd.to_str().unwrap(), "-o", "-", "--format", "svg"]);
    assert_eq!(c, 1, "no signals: {se}");
    let (c, _, se) = run(&["wave-figure", vcd.to_str().unwrap(), "-o", "x.svg", "--signal", "tb.q"]);
    assert_eq!(c, 2, "a misspelt option: {se}");
    let (c, _, _) = run(&["wave-figure", vcd.to_str().unwrap(), "-o", "x.pdf", "--signals", "tb.q"]);
    assert_eq!(c, 2, "no PDF in this version");
    let (c, so, _) = run(&["wave-figure", "--default-style"]);
    assert_eq!(c, 0);
    assert_eq!(Style::from_json(&so).unwrap(), Style::default());
    let (c, so, _) = run(&["help", "wave-figure"]);
    assert_eq!(c, 0);
    assert!(so.contains("wave-figure <file.vcd>"));
}

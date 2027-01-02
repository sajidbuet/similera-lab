// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The virtual breadboard (docs/release/breadboard-plan.md): nets, levels, checks, and the generated Verilog against the levels worked out here.
use similera_core::board::BoardPack;
use similera_core::boardlayout::Layout;
use similera_core::messages::Sev;
use similera_core::breadboard::{checks, compare, truth_table, verilog, wiring_list, BoardPins, Circuit, Doc, Part, Place, Wire, L, PITCH};
use similera_core::project::Project;
use std::collections::BTreeSet;

fn part(id: &str, kind: &str, pins: &[&str]) -> Part { Part { id: id.into(), kind: kind.into(), pins: pins.iter().map(|s| s.to_string()).collect(), ohm: if kind == "resistor" { 330 } else { 0 }, ..Default::default() } }
fn wire(from: &str, to: &str, color: &str) -> Wire { Wire { from: from.into(), to: to.into(), color: color.into(), ..Default::default() } }
fn ids(d: &Doc, b: Option<&BoardPins>) -> Vec<&'static str> { let mut v: Vec<&str> = checks::check(d, &Circuit::new(d, b), b).iter().map(|n| n.id).collect(); v.dedup(); v }

/// A full adder from a 7486, a 7408 and a 7432 with slide switches A, B, Cin and LEDs S, Cout: EEE 304 experiment 2.
fn full_adder() -> Doc {
    let mut d = Doc::new("");
    d.parts = vec![part("U1", "7486", &["e20"]), part("U2", "7408", &["e30"]), part("U3", "7432", &["e40"])];
    for (i, (l, c)) in [("A", 2), ("B", 7), ("Cin", 12)].iter().enumerate() { d.parts.push(Part { label: l.to_string(), ..part(&format!("SW{}", i + 1), "slide", &[&format!("c{c}")]) }); }
    let w = |d: &mut Doc, a: &str, b: &str, c: &str| d.wires.push(wire(a, b, c));
    w(&mut d, "supply.5V", "T+1", "red"); w(&mut d, "supply.GND", "T-1", "black"); w(&mut d, "T+63", "B+63", "red"); w(&mut d, "T-63", "B-63", "black");
    // the rails have no hole in every sixth column: 63 is one
    for (k, u) in [(0, 20), (1, 30), (2, 40)] { let t = [21, 31, 41][k]; w(&mut d, &format!("T+{t}"), &format!("j{u}"), "red"); w(&mut d, &format!("B-{}", [26 + 1, 37, 47][k]), &format!("a{}", u + 6), "black"); }
    // slide switches: left pin to ground, right pin to +, the middle one is the signal
    for c in [2, 7, 12] { let r = |x: i32| if x % 6 == 0 { x + 1 } else { x }; w(&mut d, &format!("a{c}"), &format!("B-{}", r(c)), "black"); w(&mut d, &format!("a{}", c + 2), &format!("B+{}", r(c + 2)), "red"); }
    // S = A ^ B ^ Cin; Cout = A & B | (A ^ B) & Cin
    for (a, b) in [("b3", "a20"), ("b8", "a21"), ("a22", "a23"), ("b13", "a24"), ("d3", "a30"), ("d8", "a31"), ("b22", "a33"), ("d13", "a34"), ("a32", "a40"), ("a35", "a41")] { w(&mut d, a, b, "blue"); }
    d.parts.extend([part("R1", "resistor", &["b25", "b28"]), Part { label: "S".into(), ..part("LED1", "led", &["c28", "c29"]) }, part("R2", "resistor", &["b42", "b48"]), Part { label: "Cout".into(), ..part("LED2", "led", &["c48", "c49"]) }]);
    w(&mut d, "a29", "B-29", "black"); w(&mut d, "a49", "B-49", "black");
    d
}

#[test]
fn places_and_legs() {
    for s in ["a1", "j63", "T+5", "B-7", "board.27", "board.GND/2", "supply.5V", "supply.GND", "TM1.CLK"] { assert_eq!(Place::parse(s).unwrap().text(), s); }
    for s in ["", "k1", "a0", "a64", "a", "T5", "board.", "supply.3V", "a1b", "ä1"] { assert!(Place::parse(s).is_err(), "{s}"); }
    let l = part("U1", "7400", &["e10"]).legs(63).unwrap();
    assert_eq!(l.iter().map(|x| x.1.text()).collect::<Vec<_>>().join(" "), "e10 e11 e12 e13 e14 e15 e16 f16 f15 f14 f13 f12 f11 f10");
    assert_eq!(part("D1", "digit1", &["d5"]).legs(63).unwrap().iter().map(|x| x.1.text()).collect::<Vec<_>>().join(" "), "d5 d6 d7 d8 d9 h9 h8 h7 h6 h5");
    for (k, at) in [("7400", "d10"), ("7400", "e58"), ("7483", "e24"), ("digit4", "a3"), ("button", "f3"), ("nothing", "e1")] { assert!(part("X1", k, &[at]).legs(30).is_err() || k == "7400" && at == "e58", "{k} {at}"); }
}

#[test]
fn a_full_adder_from_chips_has_the_right_truth_table() {
    let d = full_adder();
    assert_eq!(Doc::parse(&d.text()).unwrap(), d, "saved and read again");
    let c = Circuit::new(&d, None);
    assert!(c.errors.is_empty(), "{:?}", c.errors);
    let t = truth_table(&d).unwrap();
    assert_eq!((t.inputs.join(" "), t.outputs.join(" ")), ("A B Cin".to_string(), "S Cout".to_string()));
    assert_eq!(t.rows.len(), 8);
    for (i, o) in &t.rows {
        let n = i.iter().filter(|l| **l == L::Hi).count();
        assert_eq!(*o, [L::of(n % 2 == 1), L::of(n >= 2)], "{i:?}\n{}", t.text());
    }
    // a hint for each chip with unused gates, nothing else
    let v = checks::check(&d, &c, None);
    assert!(v.len() == 3 && v.iter().all(|n| n.id == "BB-008" && n.sev == Sev::Info), "{v:#?}");
    assert!(v[2].text.contains("U3: pins 4, 5, 9, 10, 12, 13 "), "{}", v[2].text);
    assert!(wiring_list(&d).iter().any(|l| l == "blue wire: hole a22 to hole a23"));
}

// ------------------------------------------------------------------------------------------------ beside the Tang Nano 4K
fn tang4() -> (BoardPack, Layout) { let b = BoardPack::builtin("tang_nano_4k").unwrap(); let l = Layout::builtin("tang_nano_4k").unwrap(); (b, l) }
/// A project of one design file in a new folder.
fn project(tag: &str, top: &str, v: &str, cst: &str, bb: &str) -> Project {
    let d = std::env::temp_dir().join(format!("similera-bb-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(format!("{top}.v")), v).unwrap();
    std::fs::write(d.join(format!("{top}.cst")), cst).unwrap();
    std::fs::write(d.join("similera.proj"), format!("format=1\nname={top}\ntop={top}\npart=GW1NSR-LV4CQN48PC6/I5\nboard=tang_nano_4k\nconstraints={top}.cst\n")).unwrap();
    if !bb.is_empty() { std::fs::write(d.join("breadboard.json"), bb).unwrap(); }
    Project::load(&d).unwrap()
}
const COUNT3: [&str; 3] = [include_str!("../examples/tang_nano_4k/count3/NAME.v"), include_str!("../examples/tang_nano_4k/count3/NAME.cst"), include_str!("../examples/tang_nano_4k/count3/breadboard.json")];
fn count3(tag: &str) -> Project { project(tag, "count3", &COUNT3[0].replace("NAME", "count3"), &COUNT3[1].replace("NAME", "count3"), COUNT3[2]) }

#[test]
fn the_counter_of_the_4k_is_wired_right_and_each_mistake_is_named() {
    let (b, l) = tang4();
    let p = count3("checks");
    let pins = BoardPins::of(&b, &l, Some(&p));
    let good = Doc::parse(COUNT3[2]).unwrap();
    assert_eq!(checks::check(&good, &Circuit::new(&good, Some(&pins)), Some(&pins)), vec![]);
    let with = |f: &dyn Fn(&mut Doc)| { let mut d = good.clone(); f(&mut d); ids(&d, Some(&pins)) };
    let led = |d: &mut Doc, i: &str| d.parts.iter().position(|p| p.id == i).unwrap();
    assert_eq!(with(&|d| { let i = led(d, "LED1"); d.parts[i].pins.swap(0, 1); }), ["BB-007"], "LED the wrong way round");
    assert_eq!(with(&|d| { let i = led(d, "R1"); d.parts.remove(i); d.wires.push(wire("b20", "b24", "green")); }), ["BB-006"], "no resistor");
    assert_eq!(with(&|d| d.wires.push(wire("T-3", "board.3V3", "red"))), ["BB-002"], "short circuit");
    assert_eq!(with(&|d| d.wires.push(wire("i27", "board.5V", "red"))), ["BB-002", "BB-004"], "5 V on a pin, and on ground when the button is pressed");
    assert_eq!(with(&|d| d.wires.push(wire("e4", "e12", "red"))), ["BB-005"], "two outputs joined");
    assert_eq!(with(&|d| d.wires.push(wire("e4", "board.7", "red"))), ["BB-012"], "a pin of the programming connection");
    assert_eq!(with(&|d| d.wires.push(wire("board.39", "e30", "red"))), ["BB-015"], "a pin without a port");
    assert_eq!(with(&|d| d.wires.push(wire("a4", "d30", "red"))), ["BB-003"], "two in one hole");
    assert_eq!(with(&|d| d.wires[0].color = "red".into()), ["BB-017"], "a red ground wire");
    assert_eq!(with(&|d| { d.wires.pop(); }), [""; 0], "a button with one end open is no danger to the pin that pulls itself up");
    assert_eq!(with(&|d| d.wires.push(wire("a64", "b1", "red"))), ["BB-001"], "no such hole");
    // without the pin's own pull-up the button leaves it open
    let q = project("nopull", "count3", &COUNT3[0].replace("NAME", "count3"), &COUNT3[1].replace("IO_PORT \"btn\" IO_TYPE=LVCMOS33 PULL_MODE=UP", "IO_PORT \"btn\" IO_TYPE=LVCMOS33"), "");
    let pins = BoardPins::of(&b, &l, Some(&q));
    assert_eq!(ids(&good, Some(&pins)), ["BB-009"]);
    for p in [p, q] { let _ = std::fs::remove_dir_all(&p.dir); }
}

fn bundle() -> Option<similera_core::bundle::Tools> {
    let b = std::env::var("SIMILERA_BUNDLE").ok().map(std::path::PathBuf::from).filter(|b| b.join("oss").join("bin").join("iverilog.exe").exists());
    if b.is_none() { eprintln!("skipped: SIMILERA_BUNDLE not set"); }
    b.map(|b| similera_core::bundle::Tools::from_bundle(&b))
}

/// Many random circuits: the generated Verilog in Icarus shows on every lamp and at every input pin what `Circuit::settle` works out.
/// Celox takes no design in which a value can be unknown: the open case is written only for an input that can be open.
#[test]
fn only_an_input_that_can_be_open_gets_the_open_case() {
    let (b, l) = tang4();
    let text = |p: &Project| { let d = Doc::load(&p.dir).unwrap().unwrap(); let a = verilog::apply(p, &b, &d).unwrap(); a.project.docs.last().unwrap().text.clone() };
    let p = count3("open_case");
    assert!(!text(&p).contains("1'bx"), "the button's pin has a pull-up");
    let q = project("open_case2", "count3", &COUNT3[0].replace("NAME", "count3"), &COUNT3[1].replace("NAME", "count3").replace("PULL_MODE=UP", "PULL_MODE=NONE"), COUNT3[2]);
    assert!(text(&q).contains("1'bx"), "without it the pin is open while the button is up");
    // a slide switch between + and ground always gives a level, a button to ground without a pull-up does not
    let mut d = Doc::new("tang_nano_4k");
    d.parts.extend([part("SW1", "slide", &["a5"]), part("S1", "button", &["e11"])]);
    d.wires.extend([wire("board.GND", "b5", "black"), wire("board.3V3", "b7", "red")]);
    let pins = BoardPins::of(&b, &l, None);
    let c = Circuit::new(&d, Some(&pins));
    let (slide, button) = (c.controls[0].net.unwrap(), c.controls[1].net.unwrap());
    assert!(c.always_known(slide, &d) && !c.always_known(button, &d));
}

#[test]
fn the_generated_verilog_follows_the_levels() {
    let Some(t) = bundle() else { return };
    let (b, l) = tang4();
    let v = "module probe(input wire btn_s1, input wire [1:0] in, output wire [3:0] q, output wire led);\n assign q = btn_s1 ? 4'b0110 : 4'b1001;\n assign led = ^in;\nendmodule\n";
    let pin = ["39", "40", "41", "42", "43", "44"];
    let cst: String = (0..6).map(|i| if i < 4 { format!("IO_LOC \"q[{i}]\" {};\n", pin[i]) } else { format!("IO_LOC \"in[{}]\" {};\n", i - 4, pin[i]) }).collect::<String>() + "IO_LOC \"btn_s1\" 14;\nIO_LOC \"led\" 10;\nIO_PORT \"in[1]\" PULL_MODE=UP;\n";
    let p = project("random", "probe", v, &cst, "");
    let pins = BoardPins::of(&b, &l, Some(&p));
    let mut seed = 20261231u32;
    let mut rnd = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed as usize % n };
    let names: Vec<&str> = similera_core::breadboard::chips::CHIPS.iter().map(|c| c.name).collect();
    let (mut compared, mut known, mut circuits) = (0, 0, 0);
    while circuits < 30 {
        let mut d = Doc::new("tang_nano_4k");
        d.columns = 63;
        d.parts.extend([part("SW1", "dip8", &["e1"]), part("S1", "button", &["e11"]), part("SW2", "slide", &["a15"])]);
        let mut at = 20;
        while at < 45 {
            let q = part(&format!("U{at}"), names[rnd(names.len())], &[&format!("e{at}")]);
            let g = similera_core::breadboard::chips::logic(&q.kind).unwrap();
            let legs = q.legs(63).unwrap();
            d.wires.push(wire("board.5V", &legs[g.vcc].1.text(), "red"));
            d.wires.push(wire("board.GND", &legs[g.gnd].1.text(), "black"));
            at += g.pins.len() / 2 + 1;
            d.parts.push(q);
        }
        let mut place = |rnd: &mut dyn FnMut(usize) -> usize| match rnd(12) { 0 => "board.3V3".to_string(), 1 => "board.GND".into(), 2 | 3 => format!("board.{}", pin[rnd(6)]), k => format!("{}{}", if k % 2 == 0 { 'c' } else { 'h' }, 1 + rnd(48)) };
        for i in 0..6 { let (x, y) = (place(&mut rnd), place(&mut rnd)); d.parts.push(part(&format!("LED{i}"), "led", &[&x, &y])); }
        for i in 0..5 { let (x, y) = (place(&mut rnd), place(&mut rnd)); d.parts.push(Part { ohm: [330, 1000, 10000][rnd(3)], ..part(&format!("R{i}"), "resistor", &[&x, &y]) }); }
        for _ in 0..22 { let (x, y) = (place(&mut rnd), place(&mut rnd)); d.wires.push(wire(&x, &y, "blue")); }
        d.parts.push(Part { anode: rnd(2) == 0, ..part("D1", "digit1", &["d50"]) });
        for k in 0..5 { let y = place(&mut rnd); d.wires.push(wire(&format!("a{}", 50 + k), &y, "green")); }
        let c = Circuit::new(&d, Some(&pins));
        if !c.errors.is_empty() { continue; }
        circuits += 1;
        // the switches in the order of `controls`, then the board's button
        let bench: Vec<Vec<bool>> = (0..12).map(|_| (0..c.controls.len() + 1).map(|_| rnd(2) == 1).collect()).collect();
        let a = verilog::apply(&p, &b, &d).unwrap();
        let text = &a.project.docs.last().unwrap().text;
        let lamps: Vec<&Part> = d.parts.iter().filter(|p| p.lamps() > 0).collect();
        let mut tb = String::from("module tb;\n reg [7:0] sw1; reg s1, sw2, btn;\n wire led; wire [3:0] q;\n");
        for q in &lamps { tb += &format!(" wire [{}:0] l_{};\n", q.lamps() - 1, q.id); }
        // the design's own inputs that the breadboard does not reach stay ports
        let left = text.contains("input wire [1:0] in");
        tb += &format!(" {} t(.btn_s1(btn), .q(q), .led(led), .bb_SW1_sw(sw1), .bb_S1_sw(s1), .bb_SW2_sw(sw2){}{});\n initial begin\n", verilog::TOP, if left { ", .in(2'b00)" } else { "" }, lamps.iter().map(|q| format!(", .bb_{0}(l_{0})", q.id)).collect::<String>());
        for r in &bench {
            tb += &format!("  sw1 = 8'b{}; s1 = {}; sw2 = {}; btn = {}; #10 $display(\"{}\"{});\n", r[..8].iter().rev().map(|x| *x as u8).map(|x| x.to_string()).collect::<String>(), r[8] as u8, r[9] as u8, r[10] as u8,
                "%b ".repeat(lamps.len()) + "%b", lamps.iter().map(|q| format!(", l_{}", q.id)).collect::<String>() + ", led");
        }
        tb += "  $finish;\n end\nendmodule\n";
        let (f, o) = (p.dir.join("tb.v"), p.dir.join("tb.vvp"));
        std::fs::write(&f, format!("{tb}{text}{v}")).unwrap();
        let r = std::process::Command::new(&t.iverilog).args(["-g2012", "-o"]).arg(&o).arg(&f).output().unwrap();
        assert!(r.status.success(), "{}\n{text}", String::from_utf8_lossy(&r.stderr));
        let r = std::process::Command::new(&t.vvp).arg(&o).output().unwrap();
        let out = String::from_utf8_lossy(&r.stdout).to_string();
        let lines: Vec<&str> = out.lines().filter(|l| !l.contains("$finish")).collect();
        assert_eq!(lines.len(), bench.len(), "{out}");
        for (r, line) in bench.iter().zip(lines) {
            let fpga = |k: usize| L::of((if r[10] { 0b0110 } else { 0b1001 }) >> c.taps[k].port.off & 1 == 1);
            let s = c.settle(&r[..10], &fpga, &d, None);
            // a circuit that keeps a state, or never rests, has more than one answer
            if !s.steady || s != c.settle(&r[..10], &fpga, &d, Some(&s)) { continue; }
            let got: Vec<&str> = line.split_whitespace().collect();
            let mut k = 0;
            for (q, g) in lamps.iter().zip(&got) {
                for ch in g.chars().rev() {
                    compared += 1;
                    match s.lamp[k] { L::Hi => { known += 1; assert_eq!(ch, '1', "{} {}\n{}", q.id, d.text(), text) } L::Lo => { known += 1; assert_eq!(ch, '0', "{} lamp {k} {}\n{}", q.id, d.text(), text) } L::X => assert_ne!(ch, '1', "{} {}", q.id, d.text()) }
                    k += 1;
                }
            }
            // the design reads its two inputs
            let lv = |i: usize| c.taps.iter().find(|t| t.port.input && t.port.off == i).map(|t| s.net[t.net]);
            if let (Some(x), Some(y)) = (lv(0), lv(1)) { compared += 1; match x.xor(y) { L::X => assert_eq!(*got.last().unwrap(), "x"), v => { known += 1; assert_eq!(*got.last().unwrap(), if v == L::Hi { "1" } else { "0" }) } } }
        }
    }
    eprintln!("{circuits} circuits, {compared} levels compared, {known} of them known");
    assert!(known > 500 && compared > known);
    let _ = std::fs::remove_dir_all(&p.dir);
}

/// EEE 304, experiment 2: the full adder from chips and the one in Verilog, for a board without a breadboard (Nexys A7).
#[test]
fn chips_and_verilog_give_the_same_table() {
    let Some(t) = bundle() else { return };
    let d = std::env::temp_dir().join(format!("similera-bb-fa-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let write = |sum: &str| std::fs::write(d.join("full_adder.v"), format!("module full_adder(input a, input b, input cin, output s, output cout);\n assign {{cout, s}} = {sum};\nendmodule\n")).unwrap();
    std::fs::write(d.join("similera.proj"), "format=1\nname=fa\ntop=full_adder\npart=xc7a100tcsg324-1\n").unwrap();
    let doc = full_adder();
    write("a + b + cin");
    let r = compare::compare(&doc, &Project::load(&d).unwrap(), &t).unwrap();
    assert_eq!((r.table.rows.len(), r.wrong(), r.notes), (8, vec![], vec![]));
    write("a + b");
    assert_eq!(compare::compare(&doc, &Project::load(&d).unwrap(), &t).unwrap().wrong(), [1, 3, 5, 7], "the rows with a carry in");
    // names that do not fit are named
    let mut other = doc.clone();
    other.parts.iter_mut().find(|p| p.label == "Cin").unwrap().label = "carry".into();
    let e = compare::compare(&other, &Project::load(&d).unwrap(), &t).unwrap_err();
    assert!(e.contains("`carry`") && e.contains("a, b, cin"), "{e}");
    write("a +");
    assert!(compare::compare(&doc, &Project::load(&d).unwrap(), &t).unwrap_err().contains("could not be simulated"));
    let _ = std::fs::remove_dir_all(&d);
}

/// The example project: nothing to correct, and the chips and its Verilog agree.
#[test]
fn the_full_adder_example_agrees_with_its_verilog() {
    use similera_core::newproject::{create, NewSpec, Starter};
    let d = std::env::temp_dir().join(format!("similera-bb-ex-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let mut s = NewSpec::new(d.join("adder 1"), "adder 1");
    s.starter = Starter::Example("fulladder".into());
    let p = create(&s).unwrap().project;
    let doc = Doc::load(&p.dir).unwrap().unwrap();
    let v = checks::check(&doc, &Circuit::new(&doc, None), None);
    assert!(v.len() == 3 && v.iter().all(|n| n.sev == Sev::Info), "{v:#?}");
    if let Some(t) = bundle() {
        let r = compare::compare(&doc, &p, &t).unwrap();
        assert_eq!((r.table.rows.len(), r.wrong(), r.notes), (8, vec![], vec![]));
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A latch of two NOR gates keeps its state; a ring of inverters never rests; a floating input is unknown.
#[test]
fn feedback_and_open_inputs() {
    let mut d = Doc::new("");
    d.parts = vec![part("U1", "7402", &["e10"]), part("U2", "7404", &["e20"]), part("S1", "button", &["e1"]), part("S2", "button", &["e5"]), part("R1", "resistor", &["b3", "b30"]), part("R2", "resistor", &["b7", "b31"])];
    for (a, b) in [("supply.5V", "T+1"), ("supply.GND", "B-1"), ("T+10", "j10"), ("B-16", "a16"), ("T+20", "j20"), ("B-26", "a26"), ("B-31", "a30"), ("B-32", "a31"),
        ("T+2", "j1"), ("T+5", "j5"), ("c3", "c11"), ("c7", "c15"),   // S on 1A (pin 2), R on 2B (pin 6)
        ("a10", "a14"), ("a13", "a12"),                               // 1Y to 2A, 2Y to 1B
        ("a21", "a20")] { d.wires.push(wire(a, b, "green")); }          // an inverter that feeds itself
    let c = Circuit::new(&d, None);
    assert!(c.errors.is_empty(), "{:?}", c.errors);
    let at = |s: &similera_core::breadboard::Levels, h: &str| s.net[c.net_at(&Place::parse(h).unwrap()).unwrap()];
    let go = |ctl: [bool; 2], prev: Option<&similera_core::breadboard::Levels>| c.settle(&ctl, &|_| L::X, &d, prev);
    let s0 = go([false, false], None);
    assert_eq!((at(&s0, "a10"), at(&s0, "a13"), at(&s0, "a20")), (L::X, L::X, L::X), "nothing has set the latch");
    let s1 = go([true, false], Some(&s0));
    assert_eq!((at(&s1, "a10"), at(&s1, "a13")), (L::Lo, L::Hi));
    let s2 = go([false, false], Some(&s1));
    assert_eq!((at(&s2, "a10"), at(&s2, "a13")), (L::Lo, L::Hi), "it keeps its state");
    let s3 = go([false, false], Some(&go([false, true], Some(&s2))));
    assert_eq!((at(&s3, "a10"), at(&s3, "a13")), (L::Hi, L::Lo));
    assert_eq!(at(&s3, "e23"), L::X, "the output of an inverter with an open input");
}

/// The TM1638 module: a design writes two digits and an LED and reads the buttons back onto the board's LED.
#[test]
fn the_tm1638_shows_what_is_written_and_gives_its_buttons() {
    let Some(t) = bundle() else { return };
    let (b, _) = tang4();
    // one byte at a time: 40h | C0h 3Fh 01h 06h 00h | 88h+7 | 42h and four bytes read
    let v = r#"module tm(input wire clk, output reg stb, output reg sck, inout wire dio, output reg led);
  reg [15:0] t = 0; reg oe = 0, q = 0; reg [31:0] got = 0;
  assign dio = oe ? q : 1'bz;
  // each step is one byte (or a gap): 16 half clocks and 4 for the strobe
  wire [4:0] step = t[9:5]; wire [4:0] k = t[4:0];
  reg [7:0] d; reg act, first, last, rd;
  always @* begin d = 0; act = 1; first = 0; last = 0; rd = 0;
    case (step) 1: begin d = 8'h40; first = 1; last = 1; end 2: begin d = 8'hC0; first = 1; end 3: d = 8'h3F; 4: d = 8'h01; 5: d = 8'h06; 6: begin d = 8'h00; last = 1; end
      7: begin d = 8'h8F; first = 1; last = 1; end 8: begin d = 8'h42; first = 1; end 9, 10, 11: rd = 1; 12: begin rd = 1; last = 1; end default: act = 0; endcase end
  initial begin stb = 1; sck = 1; led = 0; end
  always @(posedge clk) begin
    if (t != 16'h3FF) t <= t + 1;
    if (act) begin
      if (k == 0 && first) stb <= 0;
      if (k >= 4 && k < 20) begin if (!k[0]) begin sck <= 0; oe <= !rd; q <= d[(k - 4) >> 1]; end else begin sck <= 1; if (rd) got <= {dio, got[31:1]}; end end
      if (k == 24 && last) begin stb <= 1; oe <= 0; end
    end
    if (step == 13) led <= (got == 32'h00010010);
  end
endmodule
"#;
    let cst = "IO_LOC \"clk\" 45;\nIO_LOC \"stb\" 41;\nIO_LOC \"sck\" 42;\nIO_LOC \"dio\" 43;\nIO_PORT \"dio\" PULL_MODE=UP;\nIO_LOC \"led\" 10;\n";
    let mut d = Doc::new("tang_nano_4k");
    d.parts = vec![part("TM1", "tm1638", &[])];
    for (a, b) in [("board.3V3", "TM1.VCC"), ("board.GND", "TM1.GND"), ("board.41", "TM1.STB"), ("board.42", "TM1.CLK"), ("board.43", "TM1.DIO")] { d.wires.push(wire(a, b, "green")); }
    let p = project("tm", "tm", v, cst, &d.text());
    let pins = BoardPins::of(&b, &Layout::builtin("tang_nano_4k").unwrap(), Some(&p));
    assert_eq!(ids(&d, Some(&pins)), [""; 0]);
    use similera_core::boardsim::{run, Replay, RunOpts, SimSpec};
    // S5 (byte 0, bit 4) and S3 (byte 2, bit 0) are held
    let mut spec = SimSpec { run_ns: 40_000, ..Default::default() };
    for k in [4, 2] { spec.initial.insert(format!("bb_TM1_sw[{k}]"), true); }
    let r = run(&p, &b, &spec, &t, &RunOpts::for_project(&p), None, &mut |_| {}).unwrap();
    let rep = Replay::of_run(&r, 40_000).unwrap();
    let lit: Vec<usize> = (0..72).filter(|i| rep.res_at(&format!("bb:TM1.{i}"), 39_000) == Some(similera_core::value4::Bit4::H)).collect();
    // digit 0 shows 0 (a to f), digit 1 shows 1 (b and c), LED 0 is on
    assert_eq!(lit, [0, 1, 2, 3, 4, 5, 9, 10, 64]);
    assert_eq!(rep.res_at("led0", 39_000), Some(similera_core::value4::Bit4::H), "the design read the two buttons");
    let _ = std::fs::remove_dir_all(&p.dir);
}

/// Placing and moving as the window does it.
#[test]
fn parts_are_placed_and_moved_to_holes() {
    use similera_core::breadboard::{art::{self, Geo}, edit::{self, Item}};
    let mut d = Doc::new("");
    let g = Geo::new(&d, None);
    let at = |s: &str| g.text_at(s).unwrap();
    // every hole is found again from its place on the drawing, and nothing is found where there is no hole
    for r in 'a'..='j' { for c in 1..=63 { let q = Place::Hole(r, c); let (x, y) = g.at(&q).unwrap(); assert_eq!(g.near(x + 14.0, y - 14.0, 24.0), Some(q)); } }
    assert_eq!(g.near(at("T+5").0 + PITCH, at("T+5").1, 20.0), None, "the gap between two groups of a rail");
    for (kind, point, pins) in [("led", "c8", vec!["c8", "c9"]), ("resistor", "c62", vec!["c58", "c62"]), ("7400", "f4", vec!["e1"]), ("7483", "g62", vec!["e56"]), ("button", "d20", vec!["e19"]), ("digit1", "f30", vec!["e28"]), ("digit4", "e44", vec!["b42"]), ("slide", "b12", vec!["b11"])] {
        let (x, y) = at(point);
        let p = edit::new_part(&d, &g, 5.0, kind, x, y).unwrap();
        assert_eq!(p.pins, pins, "{kind} at {point}");
        d.parts.push(p.clone());
        assert_eq!(edit::fits(&d, &g, &p.id), Ok(()), "{kind}");
        if g.body(&p).is_some() { let b = g.part_box(&p).unwrap(); assert!(x > b.0 && x < b.0 + b.2 && b.3 > 0.0, "{kind}: under the pointer"); }
    }
    assert_eq!(d.parts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["LED1", "R1", "U1", "U2", "S1", "D1", "D2", "SW1"]);
    assert_eq!(ids(&d, None).iter().filter(|i| **i == "BB-018").count(), 0);
    let one = |s: &str| BTreeSet::from([Item::Part(s.to_string())]);
    let m = edit::moved(&d, &g, &one("LED1"), 2.0 * PITCH, -PITCH).unwrap();
    assert_eq!(m.part("LED1").unwrap().pins, ["d10", "d11"]);
    let m = edit::moved(&d, &g, &one("U1"), 5.2 * PITCH, 40.0).unwrap();
    assert_eq!(m.part("U1").unwrap().pins, ["e6"]);
    assert_eq!(edit::moved(&d, &g, &one("U1"), -PITCH, 0.0), None, "over the edge");
    let m = edit::moved(&d, &g, &one("S1"), -13.0 * PITCH, 0.0).unwrap();
    assert!(edit::fits(&m, &g, "S1").unwrap_err().contains("U1"));
    d.wires.push(edit::new_wire(&d, &Place::parse("a1").unwrap(), &Place::parse("T+1").unwrap(), "red").unwrap());
    for (a, b, why) in [("a1", "c30", "taken"), ("c8", "c30", "taken"), ("b2", "d2", "inside"), ("b2", "b2", "different")] { assert!(edit::new_wire(&d, &Place::parse(a).unwrap(), &Place::parse(b).unwrap(), "red").unwrap_err().contains(why), "{a} {b}"); }
    let m = edit::without(&d, &BTreeSet::from([Item::Wire(0), Item::Part("U2".into())]));
    assert_eq!((m.parts.len(), m.wires.len()), (d.parts.len() - 1, 0));
    // a covered hole and two parts on each other are named
    let mut e = Doc::new("");
    e.parts = vec![part("D1", "digit1", &["d10"]), part("S1", "button", &["e12"])];
    e.wires.push(wire("e11", "a30", "blue"));
    assert_eq!(ids(&e, None).iter().filter(|i| **i == "BB-018").count(), 2);
    // the picture: every wire has a path, and the SVG file holds the names
    let (g, v) = art::Pen::sheet(&d, None, &art::Live::default());
    assert!(art::wire_path(&g, &d, 0).unwrap().len() > 1);
    let s = art::svg(g.size, &v);
    assert!(s.starts_with("<svg") && s.ends_with("</svg>\n") && s.contains("74LS00") && s.contains("74LS83"));
    assert_eq!(art::bands(330).map(|c| c[0]), [236, 236, 112, 196], "orange orange brown gold");
}

// ------------------------------------------------------------------------------------------------ beside the Nexys A7, on its Pmod connectors
/// The 3-LED circuit of the 4K example, on the Pmod connectors JA and JB and, for one LED, JC on the board's other side.
fn on_pmods() -> Doc {
    let mut d = Doc::parse(include_str!("../examples/tang_nano_4k/count3/breadboard.json")).unwrap();
    d.board = "nexys_a7_100".into();
    for w in d.wires.iter_mut() { for e in [&mut w.from, &mut w.to] {
        if let Some(k) = e.strip_prefix("board.") { *e = format!("board.{}", match k { "GND" => "JA5", "GND/2" => "JB5", "41" => "JA1", "42" => "JA2", "43" => "JC1", "44" => "JB1", o => panic!("{o}") }); }
    } }
    d
}
fn nexys_project(tag: &str, xdc: &str, d: Option<&Doc>) -> Project {
    let dir = std::env::temp_dir().join(format!("similera-bb-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.v"), "module t(input wire sw, input wire reset, output wire [2:0] led, output wire ld);\n assign led = reset ? 3'b101 : 3'b010;\n assign ld = sw ^ reset;\nendmodule\n").unwrap();
    std::fs::write(dir.join("t.xdc"), xdc).unwrap();
    std::fs::write(dir.join("similera.proj"), "format=1\nname=t\ntop=t\npart=xc7a100tcsg324-1\nboard=nexys_a7_100\nconstraints=t.xdc\n").unwrap();
    if let Some(d) = d { std::fs::write(dir.join("breadboard.json"), d.text()).unwrap(); }
    Project::load(&dir).unwrap()
}

#[test]
fn the_nexys_has_its_four_pmods_where_they_are_drawn() {
    for id in ["nexys_a7_100", "nexys_a7_50"] {
        let (b, l) = (BoardPack::builtin(id).unwrap(), Layout::builtin(id).unwrap());
        assert!(b.breadboard);
        let pins = BoardPins::of(&b, &l, None);
        assert!(pins.beside && pins.pins.len() == 48, "{}", pins.pins.len());
        for p in &pins.pins {
            let (j, n) = similera_core::breadboard::pmod_pin(&p.key).unwrap();
            assert_eq!(p.volts, match n { 5 | 11 => Some(0.0), 6 | 12 => Some(3.3), _ => None }, "{}", p.key);
            if p.volts.is_some() { continue; }
            // the signal pins are where the board's drawing has them, with the resource of that name
            assert_eq!((p.res.as_deref(), p.io), (Some(p.key.to_lowercase().as_str()), Some(3.3)));
            let s = l.shapes.iter().find(|s| s.kind == "pin" && s.str_field("on") == Some(format!("Pmod {j} pin {n}").as_str())).unwrap();
            assert!(((s.x + s.w / 2.0) * pins.scale - p.x).abs() < 0.1 && ((s.y + s.h / 2.0) * pins.scale - p.y).abs() < 0.1, "{}", p.key);
        }
        // the web version hides the connectors' pins in its drawing: the breadboard has them all the same
        let mut web = l.clone();
        for s in web.shapes.iter_mut().filter(|s| s.kind == "pin") { s.kind = "hidden".into(); }
        assert_eq!(format!("{:?}", BoardPins::of(&b, &web, None).pins), format!("{:?}", pins.pins));
        // two neighbours are one hole distance apart
        assert!((pins.pin("JA2").unwrap().y - pins.pin("JA1").unwrap().y - PITCH).abs() < 0.01);
    }
    assert_eq!(Place::parse("board.JC11").unwrap().words(), "Pmod JC pin 11 (GND)");
    assert_eq!(Place::parse("board.27").unwrap().words(), "board pin 27");
}

#[test]
fn leds_and_a_button_on_the_pmods_get_their_pins_and_run() {
    use similera_core::breadboard::pins;
    let (b, l) = (BoardPack::builtin("nexys_a7_100").unwrap(), Layout::builtin("nexys_a7_100").unwrap());
    let d = on_pmods();
    let start = "## kept comment: set_property PACKAGE_PIN C17 [get_ports { led[0] }]\nset_property -dict { PACKAGE_PIN J15 IOSTANDARD LVCMOS33 } [get_ports { sw }]\nset_property -dict { PACKAGE_PIN H17 IOSTANDARD LVCMOS33 } [get_ports { ld }]\nset_property PACKAGE_PIN K15 [get_ports {led[0]}]\nset_property IOSTANDARD LVCMOS33 [get_ports {led[0]}]\ncreate_clock -period 10 [get_ports led[0]]\n";
    let p = nexys_project("pmod", start, Some(&d));
    let pn = BoardPins::of(&b, &l, Some(&p));
    let c = Circuit::new(&d, Some(&pn));
    assert!(c.errors.is_empty(), "{:?}", c.errors);
    // the proposals go by the labels of the parts, and only the port's own lines are replaced
    let t = similera_core::board::PinTable::from_project(&p, &b);
    let rows = pins::rows(&d, &c, &pn, &t.bits, &t.assign);
    let (file, mut text) = pins::file_of(&p);
    for r in &rows {
        let port = r.propose.clone().or(Some(d.parts.iter().find(|q| r.to.starts_with(&q.id)).unwrap().label.clone())).unwrap();
        text = pins::set_pin(&file, &text, &port, b.by_id(&r.res), r.out == Some(false) && pins::wants_pull(&c, c.net_at(&Place::Board(r.key.clone())).unwrap()));
    }
    assert!(text.contains("## kept comment") && text.contains("create_clock") && !text.contains("K15"), "{text}");
    let bb = similera_core::board::read_pins(&file, &text);
    let pin = |n: &str| bb.iter().find(|x| x.port == n).and_then(|x| x.pin.clone()).unwrap();
    for (port, res) in [("sw", "sw0"), ("ld", "led0"), ("reset", "jb1")] { assert_eq!(pin(port), b.by_id(res).unwrap().pin); }
    let mut leds: Vec<String> = (0..3).map(|i| pin(&format!("led[{i}]"))).collect(); leds.sort();
    let mut want: Vec<String> = ["ja1", "ja2", "jc1"].iter().map(|r| b.by_id(r).unwrap().pin.clone()).collect(); want.sort();
    assert_eq!(leds, want);
    assert!(similera_core::board::pullups(&file, &text).contains("reset"), "{text}");
    // no pin: the lines go again
    assert!(!similera_core::board::read_pins(&file, &pins::set_pin(&file, &text, "led[1]", None, false)).iter().any(|x| x.port == "led[1]"));
    std::fs::write(p.dir.join("t.xdc"), &text).unwrap();
    let p = Project::load(&p.dir).unwrap();
    assert!(!ids(&d, Some(&BoardPins::of(&b, &l, Some(&p)))).iter().any(|i| ["BB-001", "BB-002", "BB-004", "BB-005", "BB-012", "BB-015"].contains(i)));
    // in the browser the Pmod pins are simulated with a breadboard, and left out without one
    let m = similera_core::boardsim::map(&p, &b);
    assert!(similera_core::boardsim::basic(&m, &b).left_out.is_empty(), "{:?}", similera_core::boardsim::basic(&m, &b).left_out);
    let _ = std::fs::remove_file(p.dir.join("breadboard.json"));
    let m = similera_core::boardsim::map(&p, &b);
    assert_eq!(similera_core::boardsim::basic(&m, &b).left_out.len(), 4);
    std::fs::write(p.dir.join("breadboard.json"), d.text()).unwrap();
    // the run: with the button open the design gets 1 through the pull-up, pressed it gets 0; the board's own switch and LED work too
    let Some(tools) = bundle() else { return };
    use similera_core::{boardsim::{run, Replay, RunOpts, SimSpec}, value4::Bit4};
    for (pressed, sw) in [(false, false), (true, false), (false, true)] {
        let mut spec = SimSpec { run_ns: 5_000, ..Default::default() };
        spec.initial.insert("bb_S1_sw".into(), pressed);
        spec.initial.insert("sw".into(), sw);
        let r = run(&p, &b, &spec, &tools, &RunOpts::for_project(&p), None, &mut |_| {}).unwrap();
        let rep = Replay::of_run(&r, 5_000).unwrap();
        let at = |s: &str| rep.res_at(s, 4_000);
        let on = |x: bool| Some(if x { Bit4::H } else { Bit4::L });
        assert_eq!([at("bb:LED1.0"), at("bb:LED2.0"), at("bb:LED3.0")], [on(!pressed), on(pressed), on(!pressed)], "pressed {pressed}");
        assert_eq!(at("led0"), on(sw ^ !pressed), "the board's own LED, pressed {pressed}, switch {sw}");
    }
    let _ = std::fs::remove_dir_all(&p.dir);
}

#[test]
fn a_drawing_goes_from_the_supply_to_the_board_and_back() {
    use similera_core::breadboard::with_board;
    let (b, l) = (BoardPack::builtin("nexys_a7_100").unwrap(), Layout::builtin("nexys_a7_100").unwrap());
    let pn = BoardPins::of(&b, &l, None);
    let d = full_adder();
    let (on, gone) = with_board(&d, Some(&pn), None);
    assert!(gone == 0 && on.board == "nexys_a7_100" && on.wires.iter().any(|w| w.from == "board.JA6") && on.wires.iter().any(|w| w.from == "board.JA5"));
    assert!(Circuit::new(&on, Some(&pn)).errors.is_empty());
    assert!(ids(&on, Some(&pn)).contains(&"BB-011"), "74LS chips at 3.3 V are named");
    // on the Pmod's 3.3 V a 74LS chip does not work; 74HC chips do
    let hc = |d: &Doc| { let mut d = d.clone(); for p in d.parts.iter_mut().filter(|p| p.kind.starts_with("74")) { p.family = "74HC".into(); } d };
    for (d, works) in [(on.clone(), false), (hc(&on), true)] {
        let c = Circuit::new(&d, Some(&pn));
        assert!(c.chips.len() == 3 && c.chips.iter().all(|q| q.powered == works));
        let lv = c.settle(&[true, false, false], &|_| L::X, &d, None);
        assert_eq!(lv.lamp[0], if works { L::Hi } else { L::X }, "S = 1 for A = 1, B = 0, Cin = 0");
        assert_eq!(ids(&d, Some(&pn)).iter().any(|i| ["BB-011", "BB-019"].contains(i)), !works);
    }
    let (back, gone) = with_board(&on, None, Some(&pn));
    assert!(gone == 0 && back == d);
    // the wires on signal pins have no place beside the supply
    let (off, gone) = with_board(&on_pmods(), None, Some(&pn));
    assert!(gone == 4 && Circuit::new(&off, None).errors.is_empty(), "{gone}");
    // an empty drawing takes the usual size
    assert_eq!((with_board(&Doc::new("nexys_a7_100"), None, Some(&pn)).0, with_board(&Doc::new(""), Some(&pn), None).0), (Doc::new(""), Doc::new("nexys_a7_100")));
}

/// Author 2027-01-02: mixed 74LS and 74HC chips, a Pmod pin on a 74LS chip and a 3.3 V pin on a 5 V 74HC chip are named.
#[test]
fn levels_that_do_not_suit_each_other_are_named() {
    let notes = |d: &Doc, b: Option<&BoardPins>| checks::check(d, &Circuit::new(d, b), b).into_iter().filter(|n| n.id == "BB-019").map(|n| { assert_eq!(n.sev, Sev::Warning); n.text }).collect::<Vec<_>>();
    // U2 is 74HC: U1 (74LS) drives it nowhere, U1 and U2 drive U3; then U3 is the 74HC one
    let mut d = full_adder();
    assert!(notes(&d, None).is_empty() && { let mut h = d.clone(); for p in h.parts.iter_mut() { p.family = "74HC".into(); } notes(&h, None).is_empty() }, "one family: nothing to say");
    d.parts.iter_mut().find(|p| p.id == "U3").unwrap().family = "74HC".into();
    let v = notes(&d, None);
    assert!(v[0].contains("74LS (U1, U2) and 74HC (U3)") && v.iter().any(|t| t.contains("U2 pin 3 (74LS) drives U3 pin 1 (74HC)")), "{v:#?}");
    // beside the Nexys: JA1 on an input of a 74LS chip
    let (b, l) = (BoardPack::builtin("nexys_a7_100").unwrap(), Layout::builtin("nexys_a7_100").unwrap());
    let pn = BoardPins::of(&b, &l, None);
    let mut d = Doc::new("nexys_a7_100");
    d.parts = vec![part("U1", "7404", &["e10"])];
    d.wires = vec![wire("board.JA6", "j10", "red"), wire("board.JA5", "a16", "black"), wire("board.JA1", "a10", "blue")];
    let v = notes(&d, Some(&pn));
    assert!(v.len() == 1 && v[0].starts_with("Pmod pin JA1 is wired to U1, a 74LS chip"), "{v:#?}");
    d.parts[0].family = "74HC".into();
    assert!(notes(&d, Some(&pn)).is_empty());
    // a Tang Nano has a 5 V pin: its 3.3 V output is too low for a 74HC chip on 5 V, and right for one on 3.3 V
    let (b, l) = tang4();
    let p = project("levels", "t", "module t(output wire q);\n assign q = 1'b1;\nendmodule\n", "IO_LOC \"q\" 41;\n", "");
    let pins = BoardPins::of(&b, &l, Some(&p));
    d.board = "tang_nano_4k".into();
    for (supply, n) in [("board.5V", 1), ("board.3V3", 0)] {
        d.wires = vec![wire(supply, "j10", "red"), wire("board.GND", "a16", "black"), wire("board.41", "a10", "blue")];
        assert_eq!(notes(&d, Some(&pins)).len(), n, "{supply}");
    }
    let _ = std::fs::remove_dir_all(&p.dir);
}

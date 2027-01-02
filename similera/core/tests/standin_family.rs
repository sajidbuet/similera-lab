// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Phase 3 of 2.0.0-alpha: nothing in the flow is fixed to the Nexys A7. A made-up family (`fixtures/standin`: a pack of format 2, a board with a
// 27 MHz clock, a project with a `.pins` file) goes through synthesis, implementation and bitstream with small programs of its own.
//
// The programs are this test itself (`harness = false`): it copies itself into a made-up tool bundle as `standin-pnr.exe` and `standin-pack.exe`, and
// as `yosys.exe` for the runs that need no real tools. With SIMILERA_BUNDLE set, the synthesis is also done by the real Yosys.
use serde_json::Value;
use similera_core::bundle::Tools;
use similera_core::flow::{self, Cfg, Event, Step};
use similera_core::pack::{self, DiskResolver, Registry};
use similera_core::project::{self, Kind, Project};
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

// ------------------------------------------------------------------------------------------------------------------ the stand-in programs

fn arg(a: &[String], name: &str) -> String { a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).cloned().unwrap_or_else(|| { println!("ERROR: {name} is missing"); exit(2) }) }
fn read(p: &str) -> String { std::fs::read_to_string(p).unwrap_or_else(|e| { println!("ERROR: cannot read {p}: {e}"); exit(1) }) }

/// `read_verilog` and `write_json` of a Yosys script: the ports of the top module, in the layout of Yosys's JSON.
fn standin_yosys(a: &[String]) {
    let script = read(a.last().unwrap());
    let word = |l: &str, n: usize| l.split_whitespace().nth(n).unwrap_or("").trim_matches('"').to_string();
    let (mut text, mut top) = (String::new(), String::new());
    for l in script.lines() {
        if l.starts_with("read_verilog ") { text += &read(&word(l, 1)); }
        if l.starts_with("synth ") { top = word(l, 3); }
        if l.starts_with("write_json ") {
            let ports: serde_json::Map<String, Value> = project::parse_ports(&text, &top).iter().map(|p| (p.name.clone(), serde_json::json!({ "direction": if p.input { "input" } else { "output" }, "bits": vec![0; p.width as usize] }))).collect();
            std::fs::write(word(l, 1), serde_json::json!({ "modules": { top.clone(): { "ports": ports } } }).to_string()).unwrap();
        }
    }
}

/// Every port bit needs a pin; the log has the lines SIMILERA reads from nextpnr.
fn standin_pnr(a: &[String]) {
    let (netlist, pins): (Value, String) = (serde_json::from_str(&read(&arg(a, "--json"))).unwrap(), read(&arg(a, "--pins")));
    read(&arg(a, "--chipdb"));
    let known: Vec<&str> = pins.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_whitespace().next()).collect();
    let mut placed = vec![];
    for m in netlist["modules"].as_object().unwrap().values().filter(|m| m["ports"].as_object().is_some_and(|p| !p.is_empty())) {
        for (name, p) in m["ports"].as_object().unwrap() {
            let n = p["bits"].as_array().unwrap().len();
            for i in 0..n {
                let bit = if n == 1 { name.clone() } else { format!("{name}[{i}]") };
                if !known.contains(&bit.as_str()) { println!("ERROR: port '{bit}' has no pin"); exit(1); }
                placed.push(bit);
            }
        }
    }
    let f: f32 = arg(a, "--freq").parse().unwrap();
    let log = format!("Info: \t            LUT4: 4/ 8640 0%\nInfo: Routing complete.\nInfo: Max frequency for clock 'clk': 210.50 MHz (PASS at {f:.2} MHz)\n");
    print!("{log}");
    std::fs::write(arg(a, "-l"), log).unwrap();
    std::fs::write(arg(a, "-o"), serde_json::json!({ "family": arg(a, "--family"), "device": arg(a, "--device"), "placed": placed }).to_string()).unwrap();
}

/// Family `SILENT`: ends without an error and writes nothing.
fn standin_pack(a: &[String]) {
    let routed: Value = serde_json::from_str(&read(a.last().unwrap())).unwrap();
    if arg(a, "-d") == "SILENT" { return; }
    std::fs::write(arg(a, "-o"), format!("STANDIN {} {}\n", routed["family"].as_str().unwrap(), routed["placed"].as_array().unwrap().len())).unwrap();
}

// ------------------------------------------------------------------------------------------------------------------------------ the tests

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }
fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }
}

struct Bench { root: PathBuf, tools: Tools }
impl Bench {
    /// A bundle with the stand-in programs only: no Xilinx tool, no X-Ray data.
    fn new() -> Bench {
        let root = std::env::temp_dir().join(format!("similera-standin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (me, b) = (std::env::current_exe().unwrap(), root.join("bundle"));
        for f in ["standin/standin-pnr.exe", "standin/standin-pack.exe", "oss/bin/yosys.exe"] { let t = b.join(f); std::fs::create_dir_all(t.parent().unwrap()).unwrap(); std::fs::copy(&me, t).unwrap(); }
        Bench { tools: Tools::from_bundle(&b), root }
    }
    fn packs(&self) -> (PathBuf, PathBuf) { let f = fixtures().join("standin"); (f.join("packs"), f.join("boards")) }
    fn project(&self, tag: &str, edit: impl FnOnce(&Path)) -> PathBuf { let d = self.root.join(tag); copy_dir(&fixtures().join("standin").join("blink"), &d); edit(&d); d }
    fn cfg(&self, d: &Path) -> Cfg { let (p, b) = self.packs(); Cfg::with_resolver(&Project::load(d).unwrap(), &self.tools, Default::default(), &DiskResolver::new(&p, &b, self.tools.clone())) }
    fn build(&self, d: &Path) -> (bool, String, flow::Report) { self.build_with(self.cfg(d)) }
    fn build_with(&self, c: Cfg) -> (bool, String, flow::Report) {
        let (mut ok, mut text, mut rep) = (false, String::new(), flow::Report::default());
        for e in flow::start(std::sync::Arc::new(|| {}), vec![Step::Synth, Step::Impl, Step::Bit], c).rx.iter() {
            match e { Event::Line { text: t, .. } => { text += &t; text.push('\n'); } Event::Report(r) => rep = r, Event::Done { ok: o } => ok = o, _ => {} }
        }
        (ok, text, rep)
    }
}
fn set(d: &Path, from: &str, to: &str) { let f = d.join("similera.proj"); let t = std::fs::read_to_string(&f).unwrap().replace("\r\n", "\n"); assert!(t.contains(from)); std::fs::write(f, t.replace(from, to)).unwrap(); }

fn three_steps(b: &Bench) {
    let d = b.project("three", |_| ());
    let (ok, text, rep) = b.build(&d);
    assert!(ok, "{text}");
    assert_eq!(std::fs::read_to_string(d.join("build").join("blink.sbs")).unwrap(), "STANDIN S9 3\n", "the file has the pack's name and holds the three placed pins");
    assert!(rep.bit_bytes == Some(13) && rep.util.iter().any(|u| u.kind == "LUT4" && u.total == 8640), "{rep:?}");
    // the board's clock: the pin file names none
    assert!(rep.timing.len() == 1 && rep.timing[0].target == 27.0 && rep.timing[0].pass, "{:?}", rep.timing);
    let run = std::fs::read_dir(d.join("runs")).unwrap().next().unwrap().unwrap().path();
    let cmds = std::fs::read_to_string(run.join("commands.jsonl")).unwrap();
    let tools: Vec<String> = cmds.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["tool"].as_str().unwrap().to_string()).collect();
    assert_eq!(tools, ["yosys", "standin-pnr", "standin-pack"]);
    assert!(cmds.contains(r#""--family","S9""#) && cmds.contains(r#""--freq","27""#), "{cmds}");
    assert!(!d.join("build").join("blink.bit").exists() && !d.join("build").join("blink.fasm").exists());
    // the same through the command line, which finds the packs by itself
    let d = b.project("cli", |_| ());
    let (p, bo) = b.packs();
    let o = Command::new(env!("CARGO_BIN_EXE_similera-cli")).args(["build"]).arg(&d).arg("--bundle").arg(&b.tools.root).env("SIMILERA_PACKS", p).env("SIMILERA_BOARDS", bo).output().unwrap();
    let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success() && out.contains("blink.sbs"), "{out}");
}

fn faults_stop_the_build(b: &Bench) {
    // a port without a pin: the program's own words, no bitstream step
    let d = b.project("nopin", |d| std::fs::write(d.join("blink.pins"), "clk 52\nled[0] 10\n").unwrap());
    let (ok, text, _) = b.build(&d);
    assert!(!ok && text.contains("port 'led[1]' has no pin") && !text.contains("standin-pack"), "{text}");
    // no pin file: the message names the family's ending
    let d = b.project("nofile", |d| std::fs::remove_file(d.join("blink.pins")).unwrap());
    assert!(b.build(&d).1.contains("No constraints file (.pins)"));
    // a packer that writes nothing: an error, and the file of an earlier build is not left in place
    let d = b.project("silent", |d| { set(d, "part=standin-9\nboard=standin_board\n", "part=standin-9-silent\n"); std::fs::create_dir_all(d.join("build")).unwrap(); std::fs::write(d.join("build").join("blink.sbs"), "old").unwrap(); });
    let (ok, text, _) = b.build(&d);
    assert!(!ok && text.contains("did not write") && !d.join("build").join("blink.sbs").exists(), "{text}");
    // a program that is not there, and a chip database that is not there: said before or by the flow
    let mut c = b.cfg(&b.project("noprog", |_| ()));
    c.pack.as_mut().unwrap().place_route.program = Some(b.root.join("none.exe"));
    let (ok, text, _) = b.build_with(c);
    assert!(!ok && text.contains("not found at"), "{text}");
    let mut c = b.cfg(&b.project("nodb", |_| ()));
    c.chipdb = b.root.join("chipdb-none.bin");
    let (ok, text, _) = b.build_with(c);
    assert!(!ok && text.contains("DAT-005") && text.contains("chipdb-none.bin") && !text.contains("X-Ray"), "{text}");
}

fn clock_and_pin_files(b: &Bench) {
    assert_eq!(b.cfg(&b.project("c1", |_| ())).freq, 27.0);
    assert_eq!(b.cfg(&b.project("c2", |d| set(d, "board=standin_board\n", ""))).freq, 100.0, "no board named: as before");
    let d = b.project("c3", |d| std::fs::write(d.join("blink.pins"), "# -period 20\nclk 52\n").unwrap());
    assert_eq!(b.cfg(&d).freq, 50.0, "the pin file's own clock wins");
    // an .xdc in this project is not its pin file, and a .pins file in a Nexys project is none either
    let d = b.project("c4", |d| std::fs::write(d.join("a.xdc"), "# not mine\n").unwrap());
    let p = Project::load(&d).unwrap();
    assert_eq!(p.docs.iter().filter(|x| x.kind == Kind::Constraint).map(|x| x.name.as_str()).collect::<Vec<_>>(), ["blink.pins"]);
    assert_eq!(pack::bit_file(&p), d.join("build").join("blink.sbs"));
    let d = b.root.join("nexys"); copy_dir(&fixtures().join("led4"), &d); std::fs::write(d.join("a.pins"), "clk 1\n").unwrap();
    let p = Project::load(&d).unwrap();
    assert!(p.docs.iter().all(|x| x.name != "a.pins") && p.xdc_used().as_deref() == Some("led4.xdc"));
    assert_eq!(pack::bit_file(&p), d.join("build").join("led4.bit"));
    // file work keeps to the ending
    let mut p = Project::load(&b.project("c5", |_| ())).unwrap();
    let i = p.docs.iter().position(|x| x.kind == Kind::Constraint).unwrap();
    assert!(p.name_problem(i, "x.xdc", false).is_some_and(|m| m.contains(".pins")));
    p.rename_doc(i, "x.pins").unwrap();
    assert_eq!((p.xdc_used().as_deref(), p.get("constraints")), (Some("x.pins"), Some("x.pins")));
}

fn a_bundle_without_xilinx_tools_is_found(b: &Bench) {
    let bundle = b.tools.root.clone();
    assert_eq!(similera_core::bundle::beside(&bundle), Some(bundle.clone()));
    // the folder with the Xilinx place and route still comes first
    let full = bundle.join("similera-bundle"); std::fs::create_dir_all(full.join("xilinx")).unwrap(); std::fs::write(full.join("xilinx").join("nextpnr-himbaechel.exe"), "x").unwrap();
    assert_eq!(similera_core::bundle::beside(&bundle), Some(full.clone()));
    std::fs::remove_dir_all(full).unwrap();
}

fn with_the_real_yosys(b: &Bench) {
    let Some(real) = std::env::var("SIMILERA_BUNDLE").ok().map(|x| Tools::from_bundle(Path::new(&x)).yosys).filter(|y| y.exists()) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = b.project("yosys", |_| ());
    let mut c = b.cfg(&d);
    c.yosys = real;
    let (ok, text, _) = b.build_with(c);
    assert!(ok, "{text}");
    assert_eq!(std::fs::read_to_string(d.join("build").join("blink.sbs")).unwrap(), "STANDIN S9 3\n");
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match std::env::current_exe().unwrap().file_stem().and_then(|s| s.to_str()) {
        Some("yosys") => return standin_yosys(&a[1..]), Some("standin-pnr") => return standin_pnr(&a[1..]), Some("standin-pack") => return standin_pack(&a[1..]), _ => {}
    }
    let b = Bench::new();
    let (p, bo) = b.packs();
    let reg = Registry::from_dirs(&p, &bo, b.tools.clone());
    assert!(reg.problems.is_empty(), "{:?}", reg.problems);
    pack::install_registry(reg);
    let tests: [(&str, fn(&Bench)); 5] = [("three_steps", three_steps), ("faults_stop_the_build", faults_stop_the_build), ("clock_and_pin_files", clock_and_pin_files),
        ("a_bundle_without_xilinx_tools_is_found", a_bundle_without_xilinx_tools_is_found), ("with_the_real_yosys", with_the_real_yosys)];
    // the lines of the usual test harness, so tools/full-tests.sh counts these too
    println!("\nrunning {} tests", tests.len());
    let mut bad = 0;
    for (n, f) in tests { let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&b))).is_ok(); println!("test {n} ... {}", if ok { "ok" } else { bad += 1; "FAILED" }); }
    println!("\ntest result: {}. {} passed; {bad} failed; 0 ignored; 0 measured; 0 filtered out", if bad == 0 { "ok" } else { "FAILED" }, tests.len() - bad);
    let _ = std::fs::remove_dir_all(&b.root);
    exit(if bad == 0 { 0 } else { 101 });
}

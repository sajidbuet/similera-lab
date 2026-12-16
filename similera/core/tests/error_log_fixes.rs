// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Regression tests for the faculty error log of 2026-12-16 (SIMILERA-error-log.md, rows S1, S2, S29, S30, S31):
//   s1_every_synthesis_script_uses_abc_luts_never_abc9     no tools: the pack's templates, the built-in pack and the legacy script never let
//                                                          synth_xilinx reach its map_luts step (abc9) and always run `abc -luts`
//   s1_one_gate_design_synthesizes_with_the_pack_script    needs SIMILERA_BUNDLE: a one-AND-gate design through the flow's Synthesis step with
//                                                          the pack's script and the bundled Yosys; prints `skipped` and passes without it
//   s2_already_driven_is_translated, s30_source_warnings_are_messages, s29_pnr_verdicts_are_read_from_error_and_warning_lines
//                                                          no tools: message parsing on lines measured with the bundled tools
use similera_core::bundle::Tools;
use similera_core::flow::{self, Cfg, Event, Step};
use similera_core::messages::{parse_log, Sev};
use similera_core::pack::{self, BuiltinArtix7Resolver, PackResolver};
use similera_core::project::Project;
use similera_core::verbosity::Level;
use std::path::{Path, PathBuf};

/// The labels of synth_xilinx in order (`yosys -p "help synth_xilinx"`, Yosys 0.69+212 of the bundle, read 2026-12-16).
const LABELS: &[&str] = &["begin", "prepare", "map_dsp", "coarse", "map_memory", "map_ffram", "fine", "map_cells", "map_ffs", "map_luts", "finalize", "check", "edif", "blif", "json"];

/// The labels a `synth_xilinx ... -run A:B` line runs (`-run` absent: all of them).
fn labels_run(line: &str) -> Vec<&'static str> {
    let w: Vec<&str> = line.split_whitespace().collect();
    let Some(r) = w.iter().position(|x| *x == "-run").and_then(|i| w.get(i + 1)) else { return LABELS.to_vec() };
    let (a, b) = r.split_once(':').unwrap_or((r, ""));
    let ia = if a.is_empty() { 0 } else { LABELS.iter().position(|l| *l == a).unwrap_or_else(|| panic!("unknown label {a} in {line}")) };
    let ib = if b.is_empty() { LABELS.len() } else { LABELS.iter().position(|l| *l == b).unwrap_or_else(|| panic!("unknown label {b} in {line}")) };
    LABELS[ia..ib].to_vec()
}

fn check_script(name: &str, s: &str) {
    assert!(!s.contains("abc9"), "{name}: abc9 named");
    assert!(s.lines().any(|l| l.trim().starts_with("abc -luts ")), "{name}: no `abc -luts` line");
    let mut n = 0;
    for l in s.lines().map(str::trim).filter(|l| l.starts_with("synth_xilinx") || l.starts_with("synth ")) {
        assert!(l.starts_with("synth_xilinx"), "{name}: generic synth: {l}");
        let run = labels_run(l);
        assert!(!run.contains(&"map_luts"), "{name}: `{l}` runs synth_xilinx's map_luts step (abc9)");
        n += 1;
    }
    assert!(n >= 2, "{name}: expected the split synth_xilinx calls");
}

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }

#[test]
fn s1_every_synthesis_script_uses_abc_luts_never_abc9() {
    check_script("synth.ys.tpl", pack::ARTIX7_SYNTH_TPL);
    check_script("netlist.ys.tpl", pack::ARTIX7_NETLIST_TPL);
    let tools = Tools::from_bundle(Path::new("C:\\similera fake bundle"));
    for name in ["led4", "mini-cpu"] {
        let proj = Project::load(&fixtures().join(name)).unwrap();
        let r = BuiltinArtix7Resolver::new(tools.clone()).resolve(&proj).unwrap();
        check_script(&format!("{name} synth"), &r.synth_script);
        check_script(&format!("{name} netlist"), r.netlist_script.as_deref().unwrap());
        check_script(&format!("{name} legacy"), &flow::legacy_synth_script(&Cfg::base(&proj, &tools)));
        // S31: tribuf runs before the CHECK of synth_xilinx's prepare step
        let s = &r.synth_script;
        let (t, p) = (s.find("tribuf -logic").unwrap(), s.find("-run prepare:map_luts").unwrap());
        assert!(t < p, "{name}: tribuf must come before the prepare step");
    }
    // the shipped pack folder (what make-bundle.ps1 copies) is the built-in one
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("packs").join("artix7");
    for f in ["synth.ys.tpl", "netlist.ys.tpl"] { check_script(f, &std::fs::read_to_string(dir.join(f)).unwrap()); }
}

fn bundle() -> Option<PathBuf> { std::env::var("SIMILERA_BUNDLE").ok().map(PathBuf::from).filter(|b| b.join("oss").join("bin").join("yosys.exe").exists()) }

#[test]
fn s1_one_gate_design_synthesizes_with_the_pack_script() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE is not set (no bundled Yosys)"); return };
    let d = std::env::temp_dir().join(format!("similera-s1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("and_top.v"), "module and_top(input a, input b, output y);\n  assign y = a & b;\nendmodule\n").unwrap();
    std::fs::write(d.join("similera.proj"), "format=1\nname=and_top\ntop=and_top\npart=xc7a100tcsg324-1\n").unwrap();
    let proj = Project::load(&d).unwrap();
    let tools = Tools::from_bundle(&b);
    // the repository's pack (built in), not the one in the bundle folder: this test checks the script of this source tree
    let mut c = Cfg::with_resolver(&proj, &tools, Level::Normal, &BuiltinArtix7Resolver::new(tools.clone()));
    c.record = false;
    let job = flow::start(std::sync::Arc::new(|| {}), vec![Step::Synth], c);
    let mut ok = None;
    let mut errors = vec![];
    for e in job.rx.iter() {
        match e {
            Event::Msg(m) if m.sev == Sev::Error => errors.push(m.text),
            Event::Done { ok: o } => { ok = Some(o); break; }
            _ => {}
        }
    }
    let log = std::fs::read_to_string(d.join("build").join("yosys.log")).unwrap_or_default();
    assert_eq!(ok, Some(true), "synthesis failed: {errors:?}\n{log}");
    assert!(errors.is_empty(), "{errors:?}");
    // the cell library names $__ABC9_LUT7 and so on; the pass itself must be ABC, never ABC9
    assert!(log.contains("Executing ABC pass") && !log.contains("Executing ABC9 pass"), "the log must show the ABC pass and no ABC9 pass");
    let stat = std::fs::read_to_string(d.join("build").join("stat.txt")).unwrap();
    assert!(stat.contains("LUT2"), "one LUT2 for the AND gate:\n{stat}");
    assert!(d.join("build").join("and_top.json").is_file());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn s2_already_driven_is_translated() {
    // measured 2026-12-16: the July 2025 SAP-1 (4-bit tri-state drivers on an 8-bit bus) through the pack's script, bundled Yosys 0.69+212
    for line in ["ERROR: Cell $auto$tribuf.cc:165:run$1472 Y port signal \\DUT.acc.in already driven by $auto$tribuf.cc:165:run$1474",
                 "ERROR: Cell $auto$tribuf.cc:165:run$1470 Y port signal \\DUT.acc.in [3:0] already driven by $auto$tribuf.cc:165:run$1468"] {
        let m = parse_log("yosys", &format!("{line}\n"));
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].id.as_str(), m[0].key.as_str(), m[0].sev), ("YOS-009", "bus-drivers", Sev::Error));
        assert!(m[0].text.starts_with("Net DUT.acc.in"), "{}", m[0].text);
        assert!(m[0].text.contains("$auto$tribuf.cc:165:run$1472") || m[0].text.contains("run$1470"), "{}", m[0].text);
        assert!(m[0].text.contains("{4'b0000, value}") && m[0].text.ends_with(&format!("(Yosys said: {line})")), "{}", m[0].text);
    }
    let m = parse_log("yosys", "ERROR: Cell $auto$tribuf.cc:165:run$1470 Y port signal \\DUT.acc.in [3:0] already driven by $auto$tribuf.cc:165:run$1468\n");
    assert!(m[0].text.starts_with("Net DUT.acc.in bits [3:0] has two drivers"), "{}", m[0].text);
}

#[test]
fn s30_source_warnings_are_messages() {
    let m = parse_log("yosys", "segment7.v:9: Warning: non-edge sensitivity on a signal will be synthesized as @* sensitivity\n");
    assert_eq!(m.len(), 1);
    assert_eq!((m[0].id.as_str(), m[0].sev), ("YOS-008", Sev::Warning));
    assert_eq!(m[0].loc, Some(("segment7.v".to_string(), 9)));
    // a full path with a space, as Yosys prints it for a project folder with a space
    let m = parse_log("yosys", "C:/Courses/EEE 304/exp04/segment7.v:12: Warning: Replacing memory \\x with list of registers.\n");
    assert_eq!(m.first().map(|x| (x.id.as_str(), x.loc.clone())), Some(("YOS-008", Some(("segment7.v".to_string(), 12)))));
    // the specific rules still win, ABC's own warnings are not rows, the general tri-state note is one Info row per run
    assert_eq!(parse_log("yosys", "m.v:3: Warning: Latch inferred for signal `\\m.\\q' from process\n")[0].id, "YOS-002");
    assert!(parse_log("yosys", "ABC: Warning: The network is combinational (run \"fraig\" or \"fraig_sweep\").\n").is_empty());
    let tri = parse_log("yosys", "tri_top.v:3: Warning: Yosys has only limited support for tri-state logic at the moment.\n\
                                  tri_top.v:4: Warning: Yosys has only limited support for tri-state logic at the moment.\n");
    assert_eq!(tri.iter().map(|m| (m.id.as_str(), m.key.as_str(), m.sev)).collect::<Vec<_>>(), vec![("YOS-008", "tristate-note", similera_core::messages::Sev::Info)]);
    // NPR-001 reports the routed clock table only, not nextpnr's estimate after placement
    let npr = parse_log("nextpnr", "Info: Max frequency for clock 'clk': 54.07 MHz (FAIL at 100.00 MHz)\nInfo: Routing complete.\n\
                                    Info: Max frequency for clock 'clk': 51.59 MHz (FAIL at 100.00 MHz)\n");
    assert_eq!(npr.len(), 1);
    assert!(npr[0].text.contains("51.59"), "{}", npr[0].text);
    // the flow classes the line as a warning, so the Messages panel and the counts see it
    assert_eq!(flow::classify("yosys", "segment7.v:9: Warning: non-edge sensitivity on a signal will be synthesized as @* sensitivity"), (flow::Sev::Warning, true));
    assert_eq!(flow::classify("yosys", "ABC: Warning: The network is combinational (run \"fraig\" or \"fraig_sweep\")."), (flow::Sev::Info, false));
}

#[test]
fn s29_pnr_verdicts_are_read_from_error_and_warning_lines() {
    let log = "Info: Max frequency for clock '$iopadmap$CLK100MHZ': 150.02 MHz (PASS at 100.00 MHz)\n\
               ERROR: Max frequency for clock 'BTN_MIDDLE': 85.40 MHz (FAIL at 100.00 MHz)\n\
               Warning: Max frequency for clock 'slow': 40.00 MHz (PASS at 25.00 MHz)\n\
               Info: Program finished normally.\n";
    let r = flow::parse_pnr(log, 100.0);
    let t: Vec<(&str, f32, f32, bool)> = r.timing.iter().map(|t| (t.clock.as_str(), t.mhz, t.target, t.pass)).collect();
    assert_eq!(t, vec![("$iopadmap$CLK100MHZ", 150.02, 100.0, true), ("BTN_MIDDLE", 85.4, 100.0, false), ("slow", 40.0, 25.0, true)]);
}

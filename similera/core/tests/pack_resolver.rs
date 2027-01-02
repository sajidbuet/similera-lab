// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance D1-2 of the pack seed (spec 43, GB-D1): the command lines that the built-in pack resolver yields equal the ones `flow.rs` records
// today, for the led4 and MINI-CPU fixtures.
//   golden_command_lines_equal_pack_derived   no tools: the resolver against golden files captured from real runs
//                                             (tests/pack-capture-golden.ps1; project and bundle paths masked) and against `flow::synth_script`
//   pack_matches_the_recorded_run              needs SIMILERA_BUNDLE: runs `similera-cli build` and compares the resolver's arguments with the
//                                             run's commands.jsonl, byte for byte (no masking), and the bitstream size 3,825,892
//   selection_rules_and_errors                 no tools: PCK-004, PCK-014, PCK-015, PCK-016 and the `pack=` choice among two packs
//   fifty_t_uses_its_own_chip_database         no tools: the 50T part resolves to chipdb-xc7a50t.bin
// The tool test prints `skipped` and passes vacuously when SIMILERA_BUNDLE is unset: a report must say whether it ran.
use similera_core::bundle::Tools;
use similera_core::cli;
use similera_core::flow::{legacy_synth_script, synth_script, Cfg};
use similera_core::pack::{BuiltinArtix7Resolver, DiskResolver, PackResolver};
use similera_core::project::Project;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }
fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn norm(s: &str) -> String { s.replace("\r\n", "\n") }
fn fake_tools() -> Tools { Tools::from_bundle(Path::new("C:\\similera fake bundle")) }

fn mask(s: &str, proj: &Path, bundle: &Path) -> String {
    let fw = |p: &Path| p.display().to_string().replace('\\', "/");
    s.replace(&proj.display().to_string(), "<PROJECT>").replace(&fw(proj), "<PROJECT>")
        .replace(&bundle.display().to_string(), "<BUNDLE>").replace(&fw(bundle), "<BUNDLE>")
}

/// (tool, args) lines of a golden or recorded commands file.
fn read_commands(text: &str) -> Vec<(String, Vec<String>)> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| {
        let v: serde_json::Value = serde_json::from_str(l.trim_start_matches('\u{feff}')).unwrap();
        (v["tool"].as_str().unwrap().to_string(), v["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect())
    }).collect()
}

#[test]
fn golden_command_lines_equal_pack_derived() {
    for name in ["led4", "mini-cpu"] {
        let proj = Project::load(&fixtures().join(name)).unwrap();
        let tools = fake_tools();
        let r = BuiltinArtix7Resolver::new(tools.clone()).resolve(&proj).unwrap();
        let golden = read_commands(&std::fs::read_to_string(fixtures().join("pack").join(format!("golden-commands-{name}.jsonl"))).unwrap());
        assert_eq!(golden.len(), 3, "{name}");
        let derived = [("yosys", &r.synth), ("nextpnr", &r.place_route), ("fpga-as", &r.bitstream)];
        for (i, (flow_tool, call)) in derived.iter().enumerate() {
            let masked: Vec<String> = call.args.iter().map(|a| mask(a, &proj.dir, &tools.root)).collect();
            assert_eq!(golden[i].0, *flow_tool, "{name}: tool of line {i}");
            assert_eq!(masked, golden[i].1, "{name}: {} arguments differ from the recorded run", call.tool_id);
        }
        // the tool ids are registry ids
        assert_eq!((r.synth.tool_id.as_str(), r.place_route.tool_id.as_str(), r.bitstream.tool_id.as_str()), ("yosys", "nextpnr-himbaechel", "fpga-as"));
        // fpga-as reads the FASM from stdin and writes the bitstream to stdout (flow.rs: no shell redirection)
        let build = proj.dir.join("build");
        assert_eq!(r.bitstream.stdin, Some(build.join(format!("{}.fasm", proj.top))));
        assert_eq!(r.bitstream.stdout, Some(build.join(format!("{}.bit", proj.top))));
        assert!(r.synth.stdin.is_none() && r.place_route.stdout.is_none());
        // the Yosys script: golden file (masked), and the live function of flow.rs (unmasked)
        let golden_ys = norm(&std::fs::read_to_string(fixtures().join("pack").join(format!("golden-synth-{name}.ys"))).unwrap());
        assert_eq!(norm(&mask(&r.synth_script, &proj.dir, &tools.root)), golden_ys, "{name}: synth script differs from the golden file");
        assert_eq!(r.synth_script, legacy_synth_script(&Cfg::base(&proj, &tools)), "{name}: the pack's script differs from the script flow.rs built in code before the resolver");
        assert_eq!(r.synth_script, synth_script(&Cfg::from_project(&proj, &tools)), "{name}: flow::synth_script is not the pack's script");
        // pack facts
        assert_eq!((r.pack.id.as_str(), r.pack.revision, r.pack.pack_json_sha256.len()), ("artix7", 2, 64));
        assert_eq!((r.part.as_str(), r.package.as_str(), r.speed.as_str(), r.build_only), ("xc7a100tcsg324-1", "csg324", "-1", false));
        assert_eq!(r.xdc_dialect.name, "xdc-one-property-per-line");
        assert!(r.xdc_dialect.dict_form_rejected);
        assert_eq!(r.netlist_script.as_deref().map(|s| s.lines().last().unwrap_or("").starts_with("write_verilog -noattr ")), Some(true));
        assert!(r.synth_template.to_string_lossy().starts_with("builtin:artix7/"));
    }
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }
}
fn newest_run(d: &Path) -> PathBuf {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d.join("runs")).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    v.pop().unwrap()
}

#[test]
fn pack_matches_the_recorded_run() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    for name in ["led4", "mini-cpu"] {
        let d = std::env::temp_dir().join(format!("similera-packcmp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        copy_dir(&fixtures().join(name), &d);
        assert_eq!(cli::run(vec!["build".into(), d.display().to_string(), "--bundle".into(), b.clone()]), 0, "{name}: build failed");
        let recorded = read_commands(&std::fs::read_to_string(newest_run(&d).join("commands.jsonl")).unwrap());
        assert_eq!(recorded.len(), 3);
        let proj = Project::load(&d).unwrap();
        let tools = Tools::from_bundle(Path::new(&b));
        let r = BuiltinArtix7Resolver::new(tools).resolve(&proj).unwrap();
        assert_eq!(r.synth.args, recorded[0].1, "{name}: yosys");
        assert_eq!(r.place_route.args, recorded[1].1, "{name}: nextpnr");
        assert_eq!(r.bitstream.args, recorded[2].1, "{name}: fpga-as");
        // the script the run wrote is the one the pack fills in
        let written = std::fs::read_to_string(d.join("build").join("synth.ys")).unwrap();
        assert_eq!(norm(&written), norm(&r.synth_script), "{name}: synth.ys");
        // the chip database the pack names exists in the bundle and the build used it
        assert!(r.chipdb.is_file(), "{}", r.chipdb.display());
        assert_eq!(std::fs::metadata(d.join("build").join(format!("{}.bit", proj.top))).unwrap().len(), 3_825_892, "{name}: bitstream size");
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn selection_rules_and_errors() {
    let mut proj = Project::load(&fixtures().join("led4")).unwrap();
    let r = BuiltinArtix7Resolver::new(fake_tools());
    assert!(r.resolve(&proj).is_ok());
    // pack= names no pack
    proj.set("pack", "nope");
    assert_eq!(r.resolve(&proj).unwrap_err().id, "PCK-004");
    // pack= names a pack that does not list the part
    proj.set("pack", "artix7"); proj.part = "xc7a35tcpg236-1".into();
    assert_eq!(r.resolve(&proj).unwrap_err().id, "PCK-016");
    // no pack lists the part
    let mut p2 = Project::load(&fixtures().join("led4")).unwrap();
    p2.part = "xc7a35tcpg236-1".into();
    assert_eq!(r.resolve(&p2).unwrap_err().id, "PCK-016");
    // board= names a board with another part, or no board
    let mut p3 = Project::load(&fixtures().join("led4")).unwrap();
    p3.set("board", "nexys_a7_50");
    assert_eq!(r.resolve(&p3).unwrap_err().id, "PCK-014");
    p3.set("board", "no_such_board");
    assert_eq!(r.resolve(&p3).unwrap_err().id, "PCK-004");
    p3.set("board", "nexys_a7_100");
    assert!(r.resolve(&p3).is_ok());

    // two packs that list the same part: `pack=` decides, without it the build is refused
    let root = std::env::temp_dir().join(format!("similera-two-packs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("packs").join("artix7");
    copy_dir(&src, &root.join("a"));
    copy_dir(&src, &root.join("b"));
    let txt = std::fs::read_to_string(src.join("pack.json")).unwrap().replace("\"id\": \"artix7\"", "\"id\": \"artix7b\"");
    std::fs::write(root.join("b").join("pack.json"), txt).unwrap();
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("boards");
    let disk = DiskResolver::new(&root, &boards, fake_tools());
    assert!(disk.0.problems.iter().all(|(_, e)| e.id != "PCK-003"), "{:?}", disk.0.problems);
    assert_eq!(disk.devices().iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), vec!["artix7", "artix7b"]);
    let mut p4 = Project::load(&fixtures().join("led4")).unwrap();
    assert_eq!(disk.resolve(&p4).unwrap_err().id, "PCK-015");
    p4.set("pack", "artix7b");
    let ok = disk.resolve(&p4).unwrap();
    assert_eq!(ok.pack.id, "artix7b");
    assert!(ok.synth_template.ends_with("synth.ys.tpl") && !ok.synth_template.to_string_lossy().starts_with("builtin:"));
    // the same id twice is refused for both
    copy_dir(&src, &root.join("c"));
    let disk2 = DiskResolver::new(&root, &boards, fake_tools());
    assert!(disk2.0.problems.iter().any(|(_, e)| e.id == "PCK-003"), "{:?}", disk2.0.problems);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fifty_t_uses_its_own_chip_database() {
    let mut proj = Project::load(&fixtures().join("led4")).unwrap();
    proj.part = "xc7a50tcsg324-1".into();
    let tools = fake_tools();
    let r = BuiltinArtix7Resolver::new(tools.clone()).resolve(&proj).unwrap();
    assert!(r.build_only);
    assert_eq!(r.chipdb, tools.chipdb_dir.join("chipdb-xc7a50t.bin"));
    assert!(r.place_route.args.contains(&"xc7a50tcsg324-1".to_string()));
    assert!(r.idcodes.iter().any(|(i, p)| i == "Could not verify" && p == "xc7a50t"), "the 50T IDCODE stays the sentinel");
    // every step resolves, and differs from the 100T's only in the part and the chip database (phase 3 of 2.0.0-alpha; the pack of the Basys 3 of 1.2)
    let r100 = BuiltinArtix7Resolver::new(tools.clone()).resolve(&Project::load(&fixtures().join("led4")).unwrap()).unwrap();
    let as50 = |a: &[String]| -> Vec<String> { a.iter().map(|x| x.replace("xc7a100t", "xc7a50t")).collect() };
    for (a, b) in [(&r.synth, &r100.synth), (&r.place_route, &r100.place_route), (&r.bitstream, &r100.bitstream)] {
        assert_eq!((a.args.clone(), &a.tool_id, &a.program, &a.stdin, &a.stdout), (as50(&b.args), &b.tool_id, &None, &b.stdin, &b.stdout));
    }
    assert_eq!((&r.synth_script, &r.routed, &r.bit), (&r100.synth_script, &r100.routed, &r100.bit));
    assert!(r.needs_xray && r.pin_file == "xdc" && r.freq_mhz == 100.0);
}

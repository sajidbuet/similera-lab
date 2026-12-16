// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance of GS-12 (spec 43), verbosity level:
//   levels_fill_the_pack_arguments_per_tool    no tools: the resolver puts the extra arguments of each tool in front of today's arguments; normal is
//                                              unchanged; fpga-as has no level
//   verbose_changes_the_command_and_the_log    needs SIMILERA_BUNDLE: `similera-cli build --to synth --verbosity <level>` for the three levels: the
//                                              recorded command line changes, the raw log of the Yosys step grows with the level, run.json says the level;
//                                              and one implementation at `debug` (nextpnr --debug writes megabytes)
//   unknown_level_is_a_usage_error             exit 2
// The tool test prints `skipped` and passes vacuously when SIMILERA_BUNDLE is unset: a report must say whether it ran.
use similera_core::bundle::Tools;
use similera_core::cli;
use similera_core::pack::{BuiltinArtix7Resolver, PackResolver};
use similera_core::project::Project;
use similera_core::verbosity::Level;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }
fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }

#[test]
fn levels_fill_the_pack_arguments_per_tool() {
    let proj = Project::load(&fixtures().join("led4")).unwrap();
    let r = BuiltinArtix7Resolver::new(Tools::from_bundle(Path::new("C:\\similera fake bundle")));
    let normal = r.resolve_at(&proj, Level::Normal).unwrap();
    let verbose = r.resolve_at(&proj, Level::Verbose).unwrap();
    let debug = r.resolve_at(&proj, Level::Debug).unwrap();
    // normal is `resolve`
    assert_eq!(normal.synth.args, r.resolve(&proj).unwrap().synth.args);
    assert_eq!(normal.synth.args[0], "-l", "normal starts with today's first argument");
    assert_eq!(&verbose.synth.args[..2], ["-t", "-l"]);
    assert_eq!(&debug.synth.args[..3], ["-t", "-d", "-l"]);
    assert_eq!(normal.place_route.args[0], "--device");
    assert_eq!(&verbose.place_route.args[..2], ["-v", "--device"]);
    assert_eq!(&debug.place_route.args[..2], ["--debug", "--device"]);
    // the tail of every command is the same at every level
    assert_eq!(verbose.synth.args[1..], normal.synth.args[..]);
    assert_eq!(debug.synth.args[2..], normal.synth.args[..]);
    assert_eq!(debug.place_route.args[1..], normal.place_route.args[..]);
    // fpga-as has no verbosity option
    assert_eq!(normal.bitstream.args, debug.bitstream.args);
    // the Yosys script does not change with the level
    assert_eq!(normal.synth_script, debug.synth_script);
}

#[test]
fn unknown_level_is_a_usage_error() {
    assert_eq!(cli::run(vec!["build".into(), "C:\\nowhere".into(), "--verbosity".into(), "loud".into()]), 2);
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

/// (run.json verbosity, args of the first recorded command line, bytes of the step log of step `n`)
fn run_facts(proj: &Path, step_tool: &str) -> (String, Vec<String>, u64) {
    let run = newest_run(proj);
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(run.join("run.json")).unwrap()).unwrap();
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(run.join("commands.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l.trim_start_matches('\u{feff}')).unwrap()).collect();
    let cmd = lines.iter().find(|c| c["tool"] == step_tool).expect("command record");
    let args = cmd["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect();
    let bytes = j["steps"].as_array().unwrap().iter().find(|s| s["tool"].as_str().map_or(false, |t| t.starts_with(match step_tool { "nextpnr" => "nextpnr", t => t }))).unwrap()["bytes"].as_u64().unwrap();
    (j["verbosity"].as_str().unwrap().to_string(), args, bytes)
}

#[test]
fn verbose_changes_the_command_and_the_log() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = std::env::temp_dir().join(format!("similera-verb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    copy_dir(&fixtures().join("mini-cpu"), &d);
    let mut sizes = vec![];
    for (lv, first) in [("normal", "-l"), ("verbose", "-t"), ("debug", "-t")] {
        assert_eq!(cli::run(vec!["build".into(), d.display().to_string(), "--to".into(), "synth".into(), "--bundle".into(), b.clone(), "--verbosity".into(), lv.into()]), 0, "{lv}");
        let (level, args, bytes) = run_facts(&d, "yosys");
        assert_eq!(level, lv, "run.json records the level");
        assert_eq!(args[0], first, "{lv}: first recorded argument");
        if lv == "debug" { assert_eq!(&args[..3], ["-t", "-d", "-l"]); }
        sizes.push(bytes);
        eprintln!("{lv}: yosys log {bytes} bytes");
    }
    assert!(sizes[1] > sizes[0], "verbose (-t) adds a time stamp to each line: {sizes:?}");
    assert!(sizes[2] >= sizes[1], "debug is not smaller than verbose: {sizes:?}");
    // one implementation at debug: nextpnr --debug writes far more than a normal run (one run each: the size, not the time, is the evidence)
    assert_eq!(cli::run(vec!["build".into(), d.display().to_string(), "--to".into(), "impl".into(), "--bundle".into(), b.clone(), "--verbosity".into(), "debug".into()]), 0);
    let (level, args, bytes) = run_facts(&d, "nextpnr");
    assert_eq!(level, "debug");
    assert_eq!(args[0], "--debug");
    assert!(bytes > 1_000_000, "nextpnr --debug writes megabytes, got {bytes}");
    eprintln!("debug: nextpnr log {bytes} bytes");
    let _ = std::fs::remove_dir_all(d);
}

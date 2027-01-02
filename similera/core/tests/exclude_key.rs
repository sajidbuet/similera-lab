// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// U-5 (D4): the `exclude=` key of similera.proj. A file it names stays in the folder but is not part of the project: `Project::load`, the
// flow's inputs and `similera-cli build` all skip it. The CLI part runs only when SIMILERA_BUNDLE points at a bundle (else it prints `skipped`).
use similera_core::bundle::Tools;
use similera_core::flow::Cfg;
use similera_core::project::{self, Project};
use std::path::{Path, PathBuf};

fn led4_copy(tag: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("led4");
    let d = std::env::temp_dir().join(format!("similera-excl-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(&src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), d.join(e.file_name())).unwrap(); } }
    d
}

#[test]
fn u5_exclude_key_skipped_by_load_flow_and_cli() {
    let d = led4_copy("a");
    // a design file that does not compile: with it in the project, synthesis fails
    std::fs::write(d.join("broken.v"), "module broken(input a, output b);\n  assign b = ;\nendmodule\n").unwrap();
    let p = Project::load(&d).unwrap();
    assert!(p.docs.iter().any(|x| x.name == "broken.v"), "without exclude= every file of the folder is loaded");
    // exclude it (case is ignored, as for Windows file names)
    let proj = d.join("similera.proj");
    let mut text = std::fs::read_to_string(&proj).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); }
    text.push_str("exclude=BROKEN.v\n");
    std::fs::write(&proj, &text).unwrap();
    let p = Project::load(&d).unwrap();
    assert!(!p.docs.iter().any(|x| x.name == "broken.v"), "load skips the excluded file");
    assert!(d.join("broken.v").exists(), "the file stays on disk");
    assert_eq!(p.excluded(), vec!["BROKEN.v".to_string()]);
    let c = project::candidates(&d, &p.excluded(), "xdc");
    assert!(c.iter().any(|(n, _, x)| n == "broken.v" && *x) && c.iter().any(|(n, _, x)| n == "led4.v" && !*x), "candidates list it as left out");
    // the flow's inputs
    let cfg = Cfg::base(&p, &Tools::from_bundle(Path::new("C:\\similera fake bundle")));
    assert!(cfg.designs.iter().all(|x| !x.ends_with("broken.v")) && cfg.designs.iter().any(|x| x.ends_with("led4.v")), "{:?}", cfg.designs);
    // the key survives a save, after the other keys
    p.save_proj_file().unwrap();
    assert!(std::fs::read_to_string(&proj).unwrap().contains("exclude=BROKEN.v"));
    // everything excluded: load says why
    let all: Vec<String> = project::candidates(&d, &[], "xdc").into_iter().map(|x| x.0).collect();
    let d2 = led4_copy("b");
    std::fs::write(d2.join("similera.proj"), format!("format=1\nexclude={}\n", all.join(","))).unwrap();
    let e = Project::load(&d2).err().expect("no file left");
    assert!(e.contains("left out by exclude="), "{e}");
    let _ = std::fs::remove_dir_all(&d2);
    // the CLI: synthesis passes because broken.v is left out
    match std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("oss").join("bin").join("yosys.exe").exists()) {
        None => eprintln!("skipped: SIMILERA_BUNDLE not set (CLI part)"),
        Some(b) => {
            let rc = similera_core::cli::run(vec!["build".into(), d.display().to_string(), "--to".into(), "synth".into(), "--bundle".into(), b.clone()]);
            assert_eq!(rc, 0, "the excluded file is not given to Yosys");
            // and with the key removed, the same build fails: the check above is not vacuous
            std::fs::write(&proj, text.replace("exclude=BROKEN.v\n", "")).unwrap();
            let rc = similera_core::cli::run(vec!["build".into(), d.display().to_string(), "--to".into(), "synth".into(), "--bundle".into(), b]);
            assert_ne!(rc, 0, "with broken.v in the project, synthesis fails");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}
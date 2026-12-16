// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-06 (report 64, row E1): the live check runs the lint on a copy that holds the editor's unsaved text, and leaves the project folder alone.
// Runs only when SIMILERA_BUNDLE points at a bundle; otherwise it prints `skipped` and passes vacuously.
use similera_core::bundle::Tools;
use similera_core::lint;
use similera_core::project::Project;
use std::path::Path;

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }

fn copy_dir(src: &Path, dst: &Path) { std::fs::create_dir_all(dst).unwrap(); for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } } }

fn listing(d: &Path) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = std::fs::read_dir(d).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().to_string(), e.metadata().map_or(0, |m| m.len()))).collect();
    v.sort();
    v
}

#[test]
fn live_check_sees_unsaved_text_and_never_touches_the_project() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let tools = Tools::from_bundle(Path::new(&b));
    let base = std::env::temp_dir().join(format!("similera-live-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let proj = base.join("mini-cpu");
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu"), &proj);
    let before = listing(&proj);
    let p = Project::load(&proj).unwrap();
    let mut docs: Vec<(String, String)> = p.docs.iter().map(|d| (d.name.clone(), d.text.clone())).collect();
    let scratch = base.join("scratch");
    // the saved design: no error, the one known warning
    let (m, secs) = lint::run_live(&proj, &docs, &p.proj_text(), &scratch, &tools, None).unwrap();
    assert!(!m.iter().any(|x| x.sev == similera_core::messages::Sev::Error), "{m:?}");
    assert!(m.iter().any(|x| x.loc == Some(("mini_debounce.sv".into(), 18))), "{m:?}");
    assert!(secs > 0.0);
    // an unsaved line 20 without its `;` in mini_alu.sv: an Error at line 20 or 21 (the reader may name the next token), while the file on disk is unchanged
    let alu = docs.iter_mut().find(|d| d.0 == "mini_alu.sv").unwrap();
    alu.1 = alu.1.replace("endmodule", "    wire [3:0] q = 4'h1\nendmodule");
    let (m, _) = lint::run_live(&proj, &docs, &p.proj_text(), &scratch, &tools, None).unwrap();
    assert!(m.iter().any(|x| x.sev == similera_core::messages::Sev::Error && matches!(&x.loc, Some((f, l)) if f == "mini_alu.sv" && (*l == 20 || *l == 21))), "{m:?}");
    let sd = scratch.display().to_string();
    assert!(!m.iter().any(|x| x.text.contains(&sd)), "no path of the copy in a text: {m:?}");
    assert_eq!(listing(&proj), before, "the project folder is unchanged: no build folder, no run record, no saved file");
    let _ = std::fs::remove_dir_all(&base);
}

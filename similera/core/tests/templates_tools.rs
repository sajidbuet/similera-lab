// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GB-T1 with parameters (spec 4.6): every template, rendered with the default values AND with variations (width 1/2, 8, 32; active-high reset;
// other module, clock and reset names), elaborates with read_slang and compiles with iverilog -g2012; every testbench passes together with the counter
// it tests. Needs SIMILERA_BUNDLE (prints `skipped` and passes vacuously without it: a report must say whether it ran).
use similera_core::templates::{self, ParamKind, Template};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bundle() -> Option<PathBuf> { std::env::var("SIMILERA_BUNDLE").ok().map(PathBuf::from).filter(|b| b.join("oss").join("bin").join("yosys.exe").exists()) }

fn run(exe: &Path, args: &[String], cwd: &Path) -> (i32, String) {
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let mut c = Command::new(exe);
    c.args(args).current_dir(cwd).env_clear().env("SystemRoot", &sys).env("windir", &sys).env("PATH", format!("{sys}\\System32;{sys}"));
    for k in ["TEMP", "TMP"] { if let Ok(v) = std::env::var(k) { c.env(k, v); } }
    let o = c.output().expect("tool starts");
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn variants(t: &Template) -> Vec<(String, BTreeMap<String, String>)> {
    let d = templates::default_values(t);
    let mut out = vec![("defaults".to_string(), d.clone())];
    if let Some(p) = t.params.iter().find(|p| p.id == "width") {
        let min = match p.kind { ParamKind::Int { min, .. } => min, _ => 1 };
        for w in [min, 8, 32] { let mut v = d.clone(); v.insert("width".into(), w.to_string()); out.push((format!("width={w}"), v)); }
    }
    let mut v = d.clone();
    for (k, val) in [("module", format!("m_{}", t.id)), ("clk", "clock".to_string()), ("rst", "reset".to_string()), ("rst_pol", "high".to_string()), ("reg", "state_r".to_string()), ("next", "next_v".to_string()), ("out", "res".to_string()), ("in", "din".to_string()), ("cond", "en_sel".to_string())] {
        if v.contains_key(k) { v.insert(k.to_string(), val); }
    }
    if v != d { out.push(("renamed, reset active high".into(), v)); }
    out
}

#[test]
fn every_template_compiles_for_every_variation() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let (yosys, iv, vvp) = (b.join("oss/bin/yosys.exe"), b.join("oss/bin/iverilog.exe"), b.join("oss/bin/vvp.exe"));
    let work = std::env::temp_dir().join(format!("similera-tpl-rs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work); std::fs::create_dir_all(&work).unwrap();
    let all = templates::all(None, None);
    assert!(all.len() >= 9);
    let (mut checks, mut failures) = (0, vec![]);
    for t in &all {
        for (vname, vals) in variants(t) {
            let tag = format!("{} [{vname}]", t.id);
            let (rendered, top, extra): (String, String, Option<String>) = match t.test.as_str() {
                "wrap" => { let r = templates::render_wrapped(t, &vals).unwrap(); (r, "wrap_t".into(), None) }
                "sim" => {
                    let r = templates::render(t, &vals).unwrap();
                    // the design the testbench tests: rendered with the values both templates share
                    let dt = all.iter().find(|x| Some(&x.id) == t.design.as_ref()).unwrap();
                    let mut dv = templates::default_values(dt);
                    for (k, v) in &vals { if dv.contains_key(k) { dv.insert(k.clone(), v.clone()); } }
                    let ds = templates::render(dt, &dv).unwrap();
                    let top = templates::first_module(&r).unwrap();
                    (r, top, Some(ds))
                }
                _ => { let r = templates::render(t, &vals).unwrap(); let top = templates::first_module(&r).unwrap(); (r, top, None) }
            };
            let f = work.join(format!("{}-{}.sv", t.id, checks)); std::fs::write(&f, &rendered).unwrap();
            let mut files = vec![f.display().to_string()];
            if let Some(ds) = &extra { let g = work.join(format!("{}-{}-design.sv", t.id, checks)); std::fs::write(&g, ds).unwrap(); files.push(g.display().to_string()); }
            let vvp_out = work.join(format!("{}-{}.vvp", t.id, checks));
            let mut args: Vec<String> = vec!["-g2012".into(), "-s".into(), top.clone(), "-o".into(), vvp_out.display().to_string()];
            args.extend(files.iter().cloned());
            let (rc, out) = run(&iv, &args, &work); checks += 1;
            if rc != 0 { failures.push(format!("{tag}: iverilog rc {rc}\n{out}")); continue; }
            if t.test == "sim" {
                let (rc, out) = run(&vvp, &[vvp_out.display().to_string()], &work); checks += 1;
                if rc != 0 || !out.contains("TB RESULT: PASS") { failures.push(format!("{tag}: vvp rc {rc}, no PASS\n{out}")); }
            } else {
                let cmd = format!("read_slang --top {top} {}", f.display());
                let (rc, out) = run(&yosys, &["-q".into(), "-p".into(), cmd], &work); checks += 1;
                if rc != 0 { failures.push(format!("{tag}: read_slang rc {rc}\n{out}")); }
            }
        }
    }
    println!("templates: {}, tool checks: {checks}, failures: {}", all.len(), failures.len());
    let _ = std::fs::remove_dir_all(&work);
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}

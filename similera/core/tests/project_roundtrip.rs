// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GB-F0 (5): unknown keys of similera.proj survive a load/save round trip; a file without `format` is migrated to 1.
use similera_core::project::Project;

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("similera-proj-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn unknown_keys_survive_and_v0_is_migrated() {
    let d = tmp("rt");
    std::fs::write(d.join("a.v"), "module a_top (input wire clk, output wire q); assign q = clk; endmodule\n").unwrap();
    std::fs::write(d.join("similera.proj"), "name=demo\ntop=a_top\npart=xc7a100tcsg324-1\nsim_top=tb_a\nfuture_key=some value\nsources=a.v\n").unwrap();
    let p = Project::load(&d).unwrap();
    assert_eq!(p.format, 0);
    assert_eq!(p.get("sim_top"), Some("tb_a"));
    p.save_proj_file().unwrap();
    let text = std::fs::read_to_string(d.join("similera.proj")).unwrap();
    assert!(text.starts_with("format=1\nname=demo\ntop=a_top\npart=xc7a100tcsg324-1\n"));
    let p2 = Project::load(&d).unwrap();
    assert_eq!(p2.format, 1);
    assert_eq!((p2.name.as_str(), p2.top.as_str(), p2.part.as_str()), ("demo", "a_top", "xc7a100tcsg324-1"));
    assert_eq!(p2.extra, vec![("sim_top".to_string(), "tb_a".to_string()), ("future_key".to_string(), "some value".to_string()), ("sources".to_string(), "a.v".to_string())]);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn suppression_list_is_stored_in_the_project_file() {
    use similera_core::messages::{format_suppressed, parse_suppressed};
    let d = tmp("sup");
    std::fs::write(d.join("a.v"), "module a_top (input wire clk, output wire q); assign q = clk; endmodule\n").unwrap();
    let mut p = Project::load(&d).unwrap();
    let mut set = parse_suppressed("");
    set.insert("ICV-002/tb-pass".into());
    set.insert("FLW-000/status".into());
    p.set("suppress", &format_suppressed(&set));
    p.save_proj_file().unwrap();
    let p2 = Project::load(&d).unwrap();
    assert_eq!(parse_suppressed(p2.get("suppress").unwrap()), set);
    let mut p3 = p2;
    p3.set("suppress", ""); // an empty value removes the key
    p3.save_proj_file().unwrap();
    assert!(Project::load(&d).unwrap().get("suppress").is_none());
    let _ = std::fs::remove_dir_all(d);
}
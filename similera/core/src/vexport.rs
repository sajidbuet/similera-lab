// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// G-09 (report 64, L8): Export to Vivado. Writes a folder another lab PC can open in Vivado: the project's files under src/ (same relative layout as
// the project folder, so `$readmemh` names keep pointing at the same place) and a Tcl script, create_project.tcl, that builds a Vivado project from
// them with the same part, top module, constraints and simulation top. No Vivado project file is written: only documented Tcl commands
// (create_project, add_files, set_property top), so nothing of the proprietary project format is copied. The set of files is the set the open flow
// uses (flow::Cfg::base): design and simulation sources, the one constraint file, and the memory files their `$readmemh`/`$readmemb` calls name.
use crate::fsx::PathExt as _;
use crate::project::{Kind, Project};
use std::path::{Path, PathBuf};

/// Name of the script inside the export folder.
pub const SCRIPT: &str = "create_project.tcl";
/// Read-me that also marks the folder as a SIMILERA export (an existing folder without it is never written into).
pub const README: &str = "SIMILERA-EXPORT.txt";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// project-relative paths with `/`, per Vivado fileset
    pub sources: Vec<String>,
    pub constrs: Vec<String>,
    pub sims: Vec<String>,
    pub mems: Vec<String>,
    pub top: String,
    pub sim_top: Option<String>,
    pub part: String,
    pub name: String,
    /// files of the project the export does not carry, with the reason (a second constraint file, a memory file outside the project)
    pub left_out: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary { pub dir: PathBuf, pub files: usize, pub left_out: Vec<(String, String)> }

fn rel(p: &Project, path: &Path) -> Option<String> {
    path.strip_prefix(&p.dir).ok().map(|r| r.to_string_lossy().replace('\\', "/"))
}

fn is_hdl(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [".v", ".sv", ".vh", ".svh"].iter().any(|e| l.ends_with(e))
}

/// The files of the export, from the project as the flow sees it.
pub fn plan(p: &Project) -> Result<Plan, String> {
    if p.top.is_empty() { return Err("the project has no top module".into()); }
    if p.pin_file() != crate::pack::XDC { return Err(format!("Vivado is for AMD parts: a project for the {} cannot be exported to it", p.part)); }
    let mut pl = Plan { top: p.top.clone(), part: p.part.clone(), name: crate::project::ident(&p.name), ..Default::default() };
    for d in &p.docs {
        let Some(r) = rel(p, &d.path) else { continue };
        match d.kind {
            Kind::Design if is_hdl(&d.name) => pl.sources.push(r),
            Kind::Sim if is_hdl(&d.name) => pl.sims.push(r),
            _ => {}
        }
    }
    if pl.sources.is_empty() { return Err("the project has no design sources".into()); }
    // the constraint file the flow uses (flow::Cfg::base); any other one is listed, not exported, so that Vivado does not see two sets of pins
    let xdc = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == Kind::Constraint));
    for d in p.docs.iter().filter(|d| d.kind == Kind::Constraint) {
        let Some(r) = rel(p, &d.path) else { continue };
        if xdc.map_or(false, |x| x.path == d.path) { pl.constrs.push(r); } else { pl.left_out.push((r, "not the project's constraint file".into())); }
    }
    let sim_docs: Vec<&crate::project::Doc> = p.docs.iter().filter(|d| d.kind == Kind::Sim && is_hdl(&d.name)).collect();
    pl.sim_top = p.get("sim_top").filter(|s| !s.is_empty()).map(|s| s.to_string())
        .or_else(|| sim_docs.first().and_then(|d| { let m = crate::project::module_names(&d.text); m.iter().find(|x| x.starts_with("tb")).or(m.first()).cloned() }));
    // memory files: names are relative to the project folder (the simulator runs there, simcheck::readmem_precheck)
    for d in p.docs.iter().filter(|d| matches!(d.kind, Kind::Design | Kind::Sim)) {
        for (_, name) in crate::simcheck::readmem_refs(&d.text) {
            let f = p.dir.join(&name);
            let shown = name.replace('\\', "/");
            match f.fs_canonicalize().ok().zip(p.dir.fs_canonicalize().ok()) {
                Some((fc, dc)) if fc.starts_with(&dc) && fc.fs_is_file() => {
                    let r = fc.strip_prefix(&dc).unwrap().to_string_lossy().replace('\\', "/");
                    if !pl.mems.contains(&r) { pl.mems.push(r); }
                }
                Some(_) => { if !pl.left_out.iter().any(|x| x.0 == shown) { pl.left_out.push((shown, "outside the project folder".into())); } }
                None => { if !pl.left_out.iter().any(|x| x.0 == shown) { pl.left_out.push((shown, "not found".into())); } }
            }
        }
    }
    Ok(pl)
}

/// A Tcl word for a value: braces keep spaces, `$` and `[` literal. A value with a brace or backslash cannot be braced safely and is refused.
pub fn tcl_word(s: &str) -> Result<String, String> {
    if s.is_empty() || s.contains(['{', '}', '\\', '\n', '\r']) { return Err(format!("the name `{s}` cannot be written into a Tcl script")); }
    Ok(format!("{{{s}}}"))
}

fn file_list(files: &[String]) -> Result<String, String> {
    let mut s = String::from("[list");
    for f in files { s.push_str(&format!(" \\\n    [file join $here src {}]", tcl_word(f)?)); }
    s.push_str(" \\\n]");
    Ok(s)
}

/// The text of create_project.tcl.
pub fn script(pl: &Plan, written: &str) -> Result<String, String> {
    let mut s = String::new();
    s.push_str(&format!("# {SCRIPT} -- written by SIMILERA from project {} on {written}.\n", pl.name));
    s.push_str("# Makes a Vivado project from the files in src/ next to this script. Run it in Vivado with Tools > Run Tcl Script,\n");
    s.push_str(&format!("# or from a command prompt: vivado -mode batch -source {SCRIPT}\n"));
    s.push_str("# The project is made in the folder vivado/ next to this script; a project of the same name already there is replaced.\n\n");
    s.push_str("set here [file normalize [file dirname [info script]]]\n");
    s.push_str(&format!("create_project {} [file join $here vivado] -part {} -force\n\n", tcl_word(&pl.name)?, tcl_word(&pl.part)?));
    s.push_str("# design sources\n");
    s.push_str(&format!("add_files -norecurse -fileset sources_1 {}\n", file_list(&pl.sources)?));
    if !pl.mems.is_empty() {
        s.push_str("# memory files named by $readmemh / $readmemb\n");
        s.push_str(&format!("add_files -norecurse -fileset sources_1 {}\n", file_list(&pl.mems)?));
    }
    s.push_str(&format!("set_property top {} [current_fileset]\n\n", tcl_word(&pl.top)?));
    if !pl.constrs.is_empty() {
        s.push_str("# constraints (pins and clock)\n");
        s.push_str(&format!("add_files -norecurse -fileset constrs_1 {}\n\n", file_list(&pl.constrs)?));
    }
    if !pl.sims.is_empty() {
        s.push_str("# simulation sources (testbenches)\n");
        s.push_str(&format!("add_files -norecurse -fileset sim_1 {}\n", file_list(&pl.sims)?));
        if let Some(t) = &pl.sim_top { s.push_str(&format!("set_property top {} [get_filesets sim_1]\n", tcl_word(t)?)); }
        s.push('\n');
    }
    s.push_str(&format!("puts \"SIMILERA export: project {} made in [file join $here vivado]\"\n", pl.name));
    Ok(s)
}

fn readme(pl: &Plan, written: &str) -> String {
    let mut s = format!("SIMILERA export of project {} for Vivado ({written})\n\n", pl.name);
    s.push_str(&format!("Part: {}\nTop module: {}\nSimulation top: {}\n\n", pl.part, pl.top, pl.sim_top.as_deref().unwrap_or("(none)")));
    s.push_str(&format!("To open it in Vivado: start Vivado, choose Tools > Run Tcl Script and pick {SCRIPT} in this folder,\n"));
    s.push_str(&format!("or run `vivado -mode batch -source {SCRIPT}` here. The Vivado project is made in vivado/.\n\n"));
    s.push_str("The sources in src/ are copies: edits made in Vivado do not change the SIMILERA project.\n");
    s.push_str("A $readmemh / $readmemb file name is relative to the folder the simulator runs in; if Vivado's simulator does not find a memory\n");
    s.push_str("file, give its path from the simulation run folder or copy it there.\n");
    if !pl.left_out.is_empty() {
        s.push_str("\nLeft out:\n");
        for (f, why) in &pl.left_out { s.push_str(&format!("  {f}: {why}\n")); }
    }
    s
}

/// `<parent of the project folder>/<project folder>-vivado`
pub fn default_dir(dir: &Path) -> PathBuf {
    let base = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
    dir.parent().unwrap_or(dir).join(format!("{base}-vivado"))
}

/// Writes the export of `p` to the folder `dest`: a new or empty folder, or an earlier export (it has SIMILERA-EXPORT.txt). Files are overwritten,
/// none are deleted.
pub fn write(p: &Project, dest: &Path) -> Result<Summary, String> {
    let pl = plan(p)?;
    // the folder need not exist yet: compare its nearest existing ancestor
    let near = dest.ancestors().find(|a| a.fs_exists()).and_then(|a| a.fs_canonicalize().ok());
    if let (Some(a), Ok(b)) = (near, p.dir.fs_canonicalize()) { if a.starts_with(&b) { return Err("the export folder cannot be inside the project folder".into()); } }
    if dest.fs_is_dir() {
        let empty = crate::fsx::read_dir(dest).map(|mut r| r.next().is_none()).unwrap_or(false);
        if !empty && !dest.join(README).fs_is_file() { return Err(format!("{} is not empty and is not an earlier export: choose another folder", dest.display())); }
    } else if dest.fs_exists() { return Err(format!("{} is a file", dest.display())); }
    let written = crate::timeutil::now().iso();
    let text = script(&pl, &written)?;
    let src = dest.join("src");
    let all: Vec<&String> = pl.sources.iter().chain(&pl.mems).chain(&pl.constrs).chain(&pl.sims).collect();
    for r in &all {
        let to = src.join(r);
        if let Some(d) = to.parent() { crate::fsx::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?; }
        crate::fsx::copy(p.dir.join(r), &to).map_err(|e| format!("cannot copy {r}: {e}"))?;
    }
    crate::fsx::write(dest.join(SCRIPT), text).map_err(|e| format!("cannot write {SCRIPT}: {e}"))?;
    crate::fsx::write(dest.join(README), readme(&pl, &written)).map_err(|e| format!("cannot write {README}: {e}"))?;
    Ok(Summary { dir: dest.to_path_buf(), files: all.len(), left_out: pl.left_out })
}

/// One line for the Messages panel and the command line.
pub fn describe(s: &Summary) -> String {
    let left = if s.left_out.is_empty() { String::new() } else { format!("; left out: {}", s.left_out.iter().map(|(p, w)| format!("{p} ({w})")).collect::<Vec<_>>().join(", ")) };
    format!("Exported {} file(s) and {SCRIPT} to {}{left}", s.files, s.dir.display())
}

/// `similera-cli export-vivado <project-dir> [--out <folder>]`: exit 0 written, 1 refused or failed, 2 usage.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|x| !x.starts_with("--")) else { eprintln!("usage: similera-cli export-vivado <project-dir> [--out <folder>]"); return 2 };
    let p = match Project::load(Path::new(dir)) { Ok(p) => p, Err(e) => { eprintln!("Error: {e}"); return 1 } };
    let out = a.iter().position(|x| x == "--out").and_then(|i| a.get(i + 1)).map(PathBuf::from).unwrap_or_else(|| default_dir(&p.dir));
    match write(&p, &out) {
        Ok(s) => { println!("{}", describe(&s)); 0 }
        Err(e) => { eprintln!("Error: {e}"); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("vexport_{tag}_{}", std::process::id())); let _ = crate::fsx::remove_dir_all(&d); d }

    fn project(d: &Path) -> Project {
        crate::fsx::create_dir_all(d.join("mem")).unwrap();
        crate::fsx::write(d.join("similera.proj"), "format=1\nname=lab 3\ntop=cpu\npart=xc7a50tcsg324-1\nconstraints=pins.xdc\nsim_top=tb_cpu\n").unwrap();
        crate::fsx::write(d.join("cpu.sv"), "module cpu(input logic clk); logic [7:0] m [0:3];\ninitial $readmemh(\"mem/prog.hex\", m); // load\nendmodule\n").unwrap();
        crate::fsx::write(d.join("alu.v"), "module alu; endmodule\n").unwrap();
        crate::fsx::write(d.join("defs.vh"), "`define W 8\n").unwrap();
        crate::fsx::write(d.join("tb_cpu.sv"), "module tb_cpu; cpu dut(.clk(1'b0)); initial $readmemh(\"../far.hex\", x); endmodule\n").unwrap();
        crate::fsx::write(d.join("pins.xdc"), "# pins\n").unwrap();
        crate::fsx::write(d.join("old.xdc"), "# old pins\n").unwrap();
        crate::fsx::write(d.join("mem").join("prog.hex"), "00\n01\n").unwrap();
        Project::load(d).unwrap()
    }

    #[test]
    fn the_plan_has_the_flows_files_one_constraint_file_and_the_memory_files() {
        let d = tmp("plan");
        let p = project(&d);
        let pl = plan(&p).unwrap();
        assert_eq!(pl.sources, vec!["alu.v", "cpu.sv", "defs.vh"]);
        assert_eq!(pl.sims, vec!["tb_cpu.sv"]);
        assert_eq!(pl.constrs, vec!["pins.xdc"]);
        assert_eq!(pl.mems, vec!["mem/prog.hex"]);
        assert_eq!((pl.top.as_str(), pl.sim_top.as_deref(), pl.part.as_str(), pl.name.as_str()), ("cpu", Some("tb_cpu"), "xc7a50tcsg324-1", "lab_3"));
        assert!(pl.left_out.contains(&("old.xdc".into(), "not the project's constraint file".into())), "{:?}", pl.left_out);
        assert!(pl.left_out.iter().any(|(f, _)| f == "../far.hex"), "{:?}", pl.left_out);
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn the_script_names_the_part_top_filesets_and_braces_every_path() {
        let pl = Plan { sources: vec!["a b.v".into()], constrs: vec!["pins.xdc".into()], sims: vec!["tb.sv".into()], mems: vec!["mem/p.hex".into()], top: "a".into(), sim_top: Some("tb".into()), part: "xc7a100tcsg324-1".into(), name: "p".into(), left_out: vec![] };
        let s = script(&pl, "2026-12-08").unwrap();
        for want in ["create_project {p} [file join $here vivado] -part {xc7a100tcsg324-1} -force", "[file join $here src {a b.v}]", "set_property top {a} [current_fileset]",
                     "-fileset constrs_1", "[file join $here src {mem/p.hex}]", "set_property top {tb} [get_filesets sim_1]"] {
            assert!(s.contains(want), "missing `{want}` in\n{s}");
        }
        assert!(tcl_word("x{y").is_err() && tcl_word("a\\b").is_err() && tcl_word("$x [y]").unwrap() == "{$x [y]}");
    }

    #[test]
    fn the_export_copies_the_files_and_refuses_a_folder_it_did_not_write() {
        let d = tmp("w");
        let p = project(&d);
        let out = tmp("w_out");
        let s = write(&p, &out).unwrap();
        assert_eq!(s.files, 6);
        assert_eq!(crate::fsx::read(out.join("src").join("mem").join("prog.hex")).unwrap(), b"00\n01\n");
        assert!(out.join(SCRIPT).fs_is_file() && out.join(README).fs_is_file() && !out.join("src").join("old.xdc").fs_exists());
        assert!(write(&p, &out).is_ok(), "an earlier export is written again");
        assert!(describe(&s).starts_with("Exported 6 file(s)"));
        let other = tmp("w_other");
        crate::fsx::create_dir_all(&other).unwrap();
        crate::fsx::write(other.join("notes.txt"), "mine").unwrap();
        assert!(write(&p, &other).unwrap_err().contains("not an earlier export"));
        assert!(write(&p, &d.join("exp")).unwrap_err().contains("inside the project folder") && !d.join("exp").fs_exists());
        let _ = crate::fsx::remove_dir_all(&d);
        let _ = crate::fsx::remove_dir_all(&out);
        let _ = crate::fsx::remove_dir_all(&other);
    }
}

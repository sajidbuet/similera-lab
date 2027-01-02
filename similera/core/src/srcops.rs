// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! The file operations of the Sources panel's right-click menu (2.0.0, A2): rename, duplicate, remove from the project, put back. Every operation
//! checks first and writes afterwards; an error leaves the project and the disk as they were. Nothing is ever deleted, and text that is not saved
//! yet is kept: a renamed file keeps it in the editor, a removed file is saved before it leaves the project.
//!
//! Which constraints file and which testbench are used is a matter of file names when the project does not say it (the first of its kind). A new
//! name or a copy could change that silently, so the choice is written into `similera.proj` when it would change.
use crate::fsx::PathExt as _;
use crate::lang::Lang;
use crate::project::{self, Doc, Kind, Project};
use crate::simsch;

/// What an operation did besides its main effect, one sentence each, for the Messages panel.
pub type Notes = Vec<String>;

fn stem(n: &str) -> &str { n.rsplit_once('.').map_or(n, |x| x.0) }
fn is_word(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '$' }

/// `text` with every whole word `old` replaced.
fn replace_word(text: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(k) = text[at..].find(old) {
        let (a, b) = (at + k, at + k + old.len());
        let whole = !text[..a].chars().next_back().is_some_and(is_word) && !text[b..].chars().next().is_some_and(is_word);
        out.push_str(&text[at..a]);
        out.push_str(if whole { new } else { old });
        at = b;
    }
    out.push_str(&text[at..]);
    out
}

/// The module `old` of `text` under the name `new`: its declaration and the label of its `endmodule`; in a testbench (`all`) every use of the
/// name too (`$dumpvars(0, tb_x)`).
fn rename_module(text: &str, old: &str, new: &str, all: bool) -> String {
    if all { return replace_word(text, old, new); }
    let mut out = String::with_capacity(text.len());
    let mut last: Vec<String> = vec![]; // the last two words or signs before the current one
    let mut it = text.char_indices().peekable();
    while let Some((a, c)) = it.next() {
        if !is_word(c) { if !c.is_whitespace() { last.push(c.to_string()); } out.push(c); continue; }
        let mut b = a + c.len_utf8();
        while let Some(&(k, d)) = it.peek() { if !is_word(d) { break; } b = k + d.len_utf8(); it.next(); }
        let w = &text[a..b];
        let n = last.len();
        let decl = w == old && n > 0 && (last[n - 1] == "module" || n > 1 && last[n - 1] == ":" && last[n - 2] == "endmodule");
        out.push_str(if decl { new } else { w });
        last.push(w.to_string());
        if last.len() > 8 { last.drain(..4); }
    }
    out
}

impl Project {
    /// The constraints file the flow uses: `constraints=` when it names a file of the project, else the first one by name.
    pub fn xdc_used(&self) -> Option<String> {
        self.get("constraints").and_then(|c| self.docs.iter().find(|d| d.name == c)).or_else(|| self.docs.iter().filter(|d| d.kind == Kind::Constraint).min_by(|a, b| a.path.cmp(&b.path))).map(|d| d.name.clone())
    }

    /// The testbench Run Simulation starts, when it is in a simulation file: `sim_top=`, else the first simulation file's (as `flow::Cfg::base`).
    pub fn sim_top_used(&self) -> Option<String> {
        if let Some(s) = self.get("sim_top").filter(|s| !s.is_empty()) { return Some(s.to_string()); }
        let d = self.docs.iter().filter(|d| d.kind == Kind::Sim && matches!(d.name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).as_deref(), Some("v" | "sv"))).min_by(|a, b| a.path.cmp(&b.path))?;
        let m = project::module_names(&d.text);
        m.iter().find(|x| x.starts_with("tb")).or(m.first()).cloned()
    }

    /// The schematic of the project that writes file `i` (its generated Verilog), when there is one.
    pub fn schematic_of(&self, i: usize) -> Option<String> {
        let d = self.docs.get(i)?;
        if d.kind == Kind::Schematic || simsch::generated_state(&d.saved) == simsch::GenState::NotGenerated { return None; }
        self.docs.iter().filter(|s| s.kind == Kind::Schematic).find(|s| simsch::parse(&s.saved).is_ok_and(|x| simsch::gen_path(&s.path, &x) == d.path)).map(|s| s.name.clone())
    }

    /// The files of the project folder that `exclude=` leaves out.
    pub fn left_out(&self) -> Vec<(String, Kind)> { project::candidates(&self.dir, &self.excluded(), &self.pin_file()).into_iter().filter(|c| c.2).map(|c| (c.0, c.1)).collect() }

    /// Why file `i` cannot get the name `new` (rename), or a copy of it (`copy`); `None` when it can.
    pub fn name_problem(&self, i: usize, new: &str, copy: bool) -> Option<String> {
        let Some(d) = self.docs.get(i) else { return Some("the file is not in the project".into()) };
        let n = new.trim();
        if n.is_empty() || stem(n).is_empty() { return Some("type a name".into()); }
        if !n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) || n.starts_with(['.', '-']) || n.len() > 120 { return Some("use letters, digits, _ and - only, starting with a letter, a digit or _".into()); }
        let base = stem(n).split('.').next().unwrap_or("").to_ascii_uppercase();
        if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.as_bytes()[3].is_ascii_digit()) { return Some(format!("Windows does not allow the name {}", stem(n))); }
        let Some((lang, kind)) = self.classify_text(n, &d.text) else { return Some(format!("keep the ending of {} (.v, .sv, .{} ...)", d.name, self.pin_file())) };
        if lang != d.lang { return Some(format!("keep the ending of {}: this name makes it another type of file", d.name)); }
        if copy && lang != Lang::Xdc && project::ident(stem(n)) != stem(n) { return Some("the name is also the module name of the copy: letters, digits and _ only, starting with a letter or _".into()); }
        if !copy && kind == Kind::Sim && d.kind == Kind::Design && self.is_top_doc(i) { return Some(format!("{} holds the top module: a name with tb_ would make it a simulation file", d.name)); }
        if !copy && n == d.name { return Some("this is the name it has".into()); }
        // the same name in other capitals is the same file on Windows
        if (copy || !n.eq_ignore_ascii_case(&d.name)) && (self.dir.join(n).fs_exists() || self.docs.iter().any(|x| x.name.eq_ignore_ascii_case(n))) { return Some(format!("{n} already exists in the project folder")); }
        None
    }

    /// Writes `constraints=` or `sim_top=` when the file or testbench in use would no longer be the one in use before.
    fn keep_choices(&mut self, xdc: Option<String>, sim: Option<String>, notes: &mut Notes) {
        if let Some(x) = xdc { if self.xdc_used().as_ref() != Some(&x) || self.docs.iter().find(|d| d.kind == Kind::Constraint).is_some_and(|d| d.name != x) && self.get("constraints") != Some(x.as_str()) {
            self.set("constraints", &x); notes.push(format!("{x} stays the constraints file (now written in similera.proj)"));
        } }
        if let Some(t) = sim { if self.sim_top_used().as_ref() != Some(&t) { self.set("sim_top", &t); notes.push(format!("{t} stays the simulation top (now written in similera.proj)")); } }
    }

    fn no_longer_excluded(&mut self, name: &str) {
        let v = self.excluded();
        if project::is_excluded(&v, name) { let v: Vec<String> = v.into_iter().filter(|x| !x.eq_ignore_ascii_case(name)).collect(); self.set("exclude", &v.join(",")); }
    }

    /// Renames file `i` on the disk and in the project; its place in `docs` and its unsaved text stay. The module inside keeps its name.
    pub fn rename_doc(&mut self, i: usize, new: &str) -> Result<Notes, String> {
        let new = new.trim();
        if let Some(p) = self.name_problem(i, new, false) { return Err(p); }
        if let Some(s) = self.schematic_of(i) { return Err(format!("{} is written by the schematic {s}: its name is the schematic's module name", self.docs[i].name)); }
        let (old, from) = (self.docs[i].name.clone(), self.docs[i].path.clone());
        let to = self.dir.join(new);
        let (extra, xdc, sim) = (self.extra.clone(), self.xdc_used(), self.sim_top_used());
        crate::fsx::rename(&from, &to).map_err(|e| format!("cannot rename {old}: {e}"))?;
        let mut notes = vec![];
        let kind = self.docs[i].kind;
        let new_kind = self.classify_text(new, &self.docs[i].text).map_or(kind, |x| x.1);
        { let d = &mut self.docs[i]; d.name = new.to_string(); d.path = to.clone(); d.kind = new_kind; }
        self.no_longer_excluded(new); // a left-over entry of a file that is gone would hide the renamed one
        if let Some(v) = self.get("sources").map(|v| v.split(',').map(|x| if x.trim().eq_ignore_ascii_case(&old) { new } else { x }).collect::<Vec<_>>().join(",")) { self.set("sources", &v); }
        if self.get("constraints") == Some(old.as_str()) { self.set("constraints", new); }
        self.keep_choices(xdc.map(|x| if x == old { new.to_string() } else { x }), sim, &mut notes);
        if self.extra != extra {
            if let Err(e) = self.save_proj_file() {
                self.extra = extra;
                let back = crate::fsx::rename(&to, &from);
                if back.is_ok() { let d = &mut self.docs[i]; d.name = old.clone(); d.path = from; d.kind = kind; }
                return Err(format!("cannot write similera.proj ({e}); {}", if back.is_ok() { format!("{old} keeps its name") } else { format!("{old} is now {new}") }));
            }
        }
        if self.docs[i].kind != kind { notes.push(format!("{new} is now a {} file, because of its name", if self.docs[i].kind == Kind::Sim { "simulation" } else { "design" })); }
        let users: Vec<String> = self.docs.iter().filter(|d| d.lang == Lang::Verilog && d.text.lines().any(|l| l.trim_start().starts_with("`include") && l.contains(&format!("\"{old}\"")))).map(|d| d.name.clone()).collect();
        if !users.is_empty() { notes.push(format!("change the `include \"{old}\"` line in {}", users.join(", "))); }
        Ok(notes)
    }

    /// Writes a copy of file `i` (with its unsaved text) as `new` and adds it at the end of `docs`. The module named like the file gets the
    /// copy's name, because two modules of one name do not build. Returns the notes; the copy is `docs.last()`.
    pub fn duplicate_doc(&mut self, i: usize, new: &str) -> Result<Notes, String> {
        let new = new.trim();
        if let Some(p) = self.name_problem(i, new, true) { return Err(p); }
        if let Some(s) = self.schematic_of(i) { return Err(format!("{} is written by the schematic {s}: duplicate the schematic", self.docs[i].name)); }
        let (lang, kind) = self.classify_text(new, &self.docs[i].text).ok_or("not a source file")?;
        let (old, src) = (self.docs[i].name.clone(), self.docs[i].text.clone());
        let mut notes = vec![];
        let text = match lang {
            Lang::Schematic => {
                let mut d = simsch::parse(&src).map_err(|e| format!("{old} cannot be read: {e}"))?;
                d.module = stem(new).to_string();
                if self.dir.join(format!("{}.v", d.module)).fs_exists() { return Err(format!("{}.v already exists: the copy would write its Verilog there", d.module)); }
                simsch::to_text(&d)
            }
            Lang::Verilog => {
                let mods = project::module_names(&src);
                let (from, to) = (mods.iter().find(|m| *m == stem(&old)).or(if mods.len() == 1 { mods.first() } else { None }).cloned(), stem(new));
                let taken = |p: &Project, m: &str| p.docs.iter().any(|d| d.lang == Lang::Verilog && project::module_names(&d.text).iter().any(|x| x == m));
                let t = match &from {
                    Some(m) if !taken(self, to) => { notes.push(format!("the module of the copy is {to}")); rename_module(&src, m, to, kind == Kind::Sim) }
                    _ => src.clone(),
                };
                let twice: Vec<String> = project::module_names(&t).into_iter().filter(|m| taken(self, m)).collect();
                if !twice.is_empty() { notes.push(format!("{new} and another file both define {}: give the module in the copy another name", twice.join(", "))); }
                t
            }
            Lang::Xdc => src.clone(),
        };
        let (path, extra, xdc, sim) = (self.dir.join(new), self.extra.clone(), self.xdc_used(), self.sim_top_used());
        crate::fsx::write(&path, &text).map_err(|e| format!("cannot write {new}: {e}"))?;
        self.docs.push(Doc { name: new.to_string(), path: path.clone(), lang, kind, saved: text.clone(), text });
        self.no_longer_excluded(new);
        if kind == Kind::Design { if let Some(v) = self.get("sources").filter(|v| !v.is_empty()).map(|v| format!("{v},{new}")) { self.set("sources", &v); } }
        self.keep_choices(xdc, sim, &mut notes);
        if self.extra != extra {
            if let Err(e) = self.save_proj_file() { self.extra = extra; self.docs.pop(); let _ = crate::fsx::remove_file(&path); return Err(format!("cannot write similera.proj ({e}); nothing was changed")); }
        }
        Ok(notes)
    }

    /// The modules that can be the top module when file `i` leaves the project (empty: the file holds the last design module).
    pub fn tops_without(&self, i: usize) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for (j, d) in self.docs.iter().enumerate() { if j != i && d.kind == Kind::Design { for m in project::module_names(&d.text) { if !v.contains(&m) { v.push(m); } } } }
        v
    }

    /// Takes file `i` out of the project (`exclude=`); the file stays in the folder. Unsaved text is saved first. When the file holds the top
    /// module, `new_top` names the next one. A testbench chosen by `sim_top=` in this file is no longer chosen.
    pub fn leave_out(&mut self, i: usize, new_top: Option<&str>) -> Result<Notes, String> {
        let Some(d) = self.docs.get(i) else { return Err("the file is not in the project".into()) };
        let name = d.name.clone();
        if let Some(s) = self.schematic_of(i) { return Err(format!("{name} is written by the schematic {s}: remove the schematic first")); }
        if d.kind == Kind::Design && !self.docs.iter().enumerate().any(|(j, x)| j != i && x.kind == Kind::Design) { return Err(format!("{name} is the only design file: a project needs one")); }
        let mut top = self.top.clone();
        if self.is_top_doc(i) && !self.tops_without(i).contains(&top) {
            if self.tops_without(i).is_empty() { return Err(format!("{name} holds the top module, and no other design file has a module")); }
            match new_top { Some(t) if self.tops_without(i).iter().any(|m| m == t) => top = t.to_string(), Some(t) => return Err(format!("no other design file has the module {t}")), None => return Err(format!("{name} holds the top module {top}: choose another one")) }
        }
        let mut notes = vec![];
        let (extra, old_top, xdc) = (self.extra.clone(), self.top.clone(), self.xdc_used());
        if self.docs[i].text != self.docs[i].saved { self.save_doc(i)?; notes.push(format!("{name} was saved first")); }
        let made = (self.docs[i].kind == Kind::Schematic).then(|| simsch::parse(&self.docs[i].saved).ok().map(|x| format!("{}.v", x.module))).flatten().filter(|v| self.docs.iter().any(|d| &d.name == v));
        let mut ex = self.excluded();
        ex.push(name.clone());
        self.set("exclude", &ex.join(","));
        let doc = self.docs.remove(i);
        if self.get("sim_top").is_some_and(|t| doc.kind != Kind::Constraint && project::module_names(&doc.text).iter().any(|m| m == t) && !self.docs.iter().any(|d| project::module_names(&d.text).iter().any(|m| m == t))) {
            self.set("sim_top", ""); notes.push("the simulation top is chosen automatically again".into());
        }
        self.top = top;
        if let Err(e) = self.save_proj_file() { self.extra = extra; self.top = old_top; self.docs.insert(i, doc); return Err(format!("cannot write similera.proj ({e}); {name} stays in the project")); }
        if self.top != old_top { notes.push(format!("the top module is now {}", self.top)); }
        if xdc.as_deref() == Some(name.as_str()) { notes.push(match self.xdc_used() { Some(x) => format!("the constraints file is now {x}"), None => "the project has no constraints file now".into() }); }
        if let Some(v) = made { notes.push(format!("{v}, the Verilog made from it, stays in the project")); }
        Ok(notes)
    }

    /// Brings the file `from` into the project: a copy of it in the project folder, at the end of `docs`; a left-out file of the folder itself is
    /// put back. An existing file is never replaced. Returns the name and the notes.
    pub fn add_file(&mut self, from: &std::path::Path) -> Result<(String, Notes), String> {
        let n = from.file_name().map(|x| x.to_string_lossy().to_string()).ok_or_else(|| format!("{} is not a file", from.display()))?;
        let Some((lang, kind)) = project::classify_file(from, &self.pin_file()) else { return Err(format!("{n}: only .v, .sv, .vh, .svh, .simsch and .{} files can be added", self.pin_file())) };
        if n.contains(',') { return Err(format!("{n}: a comma in the name cannot be written in similera.proj; rename the file first")); }
        if self.docs.iter().any(|d| d.name.eq_ignore_ascii_case(&n)) { return Err(format!("{n} is already in the project")); }
        let to = self.dir.join(&n);
        if to.fs_exists() {
            let same = from.parent().is_some_and(|d| d == self.dir || crate::fsx::canonicalize(d).ok().is_some_and(|x| crate::fsx::canonicalize(&self.dir).ok() == Some(x)));
            if same { self.put_back(&n)?; return Ok((n, vec!["it was in the folder and left out; it is back in the project".into()])); }
            return Err(format!("another {n} is already in the project folder"));
        }
        // a file that is not UTF-8 text would keep the whole project from opening
        let text = crate::fsx::read_to_string(from).map_err(|e| format!("cannot read {n}: {e}"))?;
        let (extra, xdc, sim, mut notes) = (self.extra.clone(), self.xdc_used(), self.sim_top_used(), vec![]);
        crate::fsx::write(&to, &text).map_err(|e| format!("cannot write {n}: {e}"))?;
        self.docs.push(Doc { name: n.clone(), path: to.clone(), lang, kind, saved: text.clone(), text });
        self.no_longer_excluded(&n);
        if kind == Kind::Design { if let Some(v) = self.get("sources").filter(|v| !v.is_empty()).map(|v| format!("{v},{n}")) { self.set("sources", &v); } }
        self.keep_choices(xdc, sim, &mut notes);
        if self.extra != extra {
            if let Err(e) = self.save_proj_file() { self.extra = extra; self.docs.pop(); let _ = crate::fsx::remove_file(&to); return Err(format!("cannot write similera.proj ({e}); nothing was changed")); }
        }
        Ok((n, notes))
    }

    /// Makes module `m` the simulation top (`sim_top=`), or the constraints file `m` the one in use (`constraints=`).
    pub fn choose(&mut self, key: &str, m: &str) -> Result<(), String> {
        let extra = self.extra.clone();
        self.set(key, m);
        self.save_proj_file().map_err(|e| { self.extra = extra; format!("cannot write similera.proj: {e}") })
    }

    /// Puts a file left out by `exclude=` back (at the end of `docs`).
    pub fn put_back(&mut self, name: &str) -> Result<(), String> {
        let Some((n, _)) = self.left_out().into_iter().find(|x| x.0.eq_ignore_ascii_case(name)) else { return Err(format!("{name} is not in the project folder, or not left out")) };
        let path = self.dir.join(&n);
        let text = crate::fsx::read_to_string(&path).map_err(|e| format!("cannot read {n}: {e}"))?;
        let (lang, kind) = self.classify_text(&n, &text).ok_or("not a source file")?;
        let extra = self.extra.clone();
        self.no_longer_excluded(&n);
        if let Err(e) = self.save_proj_file() { self.extra = extra; return Err(format!("cannot write similera.proj: {e}")); }
        self.docs.push(Doc { name: n, path, lang, kind, saved: text.clone(), text });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const PROJ: &str = "format=1\nname=p\ntop=alu\npart=xc7a100tcsg324-1\nsources=alu.v,reg8.v\nboard=nexys_a7_100\n";
    fn proj(tag: &str) -> Project {
        let d: PathBuf = crate::fsx::temp_dir().join(format!("similera-srcops-{tag}-{}", crate::plat::pid()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        for (n, t) in [("alu.v", "`include \"defs.vh\"\nmodule alu (input wire [3:0] a, output wire [3:0] y);\n  reg8 u (.d(a), .q(y));\nendmodule\n"), ("reg8.v", "module reg8 (input wire [3:0] d, output wire [3:0] q);\n  assign q = d;\nendmodule // reg8\n"),
            ("defs.vh", "`define W 4\n"), ("pins.xdc", "# pins\n"), ("tb_alu.sv", "module tb_alu;\n  alu dut (.a(4'd1), .y());\n  initial begin $dumpvars(0, tb_alu); $finish; end\nendmodule\n"), ("tb_reg8.sv", "module tb_reg8;\n  initial $finish;\nendmodule\n"), ("similera.proj", PROJ)] {
            crate::fsx::write(d.join(n), t).unwrap();
        }
        Project::load(&d).unwrap()
    }
    fn at(p: &Project, n: &str) -> usize { p.docs.iter().position(|d| d.name == n).unwrap_or_else(|| panic!("{n} is not in the project")) }
    fn file(p: &Project, n: &str) -> Option<String> { crate::fsx::read_to_string(p.dir.join(n)).ok() }
    /// what is in memory equals what the project folder gives when it is opened again
    fn same_as_reloaded(p: &Project) {
        let q = Project::load(&p.dir).unwrap();
        let names = |x: &Project| { let mut v: Vec<(String, String)> = x.docs.iter().map(|d| (d.name.clone(), d.saved.clone())).collect(); v.sort(); v };
        assert_eq!(names(p), names(&q));
        assert_eq!((p.top.clone(), p.xdc_used(), p.sim_top_used()), (q.top.clone(), q.xdc_used(), q.sim_top_used()));
    }
    fn end(p: Project) { let _ = crate::fsx::remove_dir_all(&p.dir); }

    /// A testbench whose name does not show it (`testbench.v`) is known by its text, after each of the file commands too.
    #[test]
    fn a_testbench_known_by_its_text_stays_one() {
        const TB: &str = "module check;\n  wire [3:0] y;\n  alu dut (.a(4'd1), .y(y));\n  initial begin #10 $finish; end\nendmodule\n";
        let mut p = proj("tbtext");
        let from = p.dir.join("other"); crate::fsx::create_dir_all(&from).unwrap();
        crate::fsx::write(from.join("testbench.v"), TB).unwrap();
        p.add_file(&from.join("testbench.v")).unwrap();
        let sources = p.get("sources").map(String::from);
        let kind = |p: &Project, n: &str| p.docs[at(p, n)].kind;
        assert!(kind(&p, "testbench.v") == Kind::Sim && sources.as_deref() == Some("alu.v,reg8.v"), "{sources:?}");
        let i = at(&p, "testbench.v"); p.rename_doc(i, "bench2.v").unwrap();
        assert!(kind(&p, "bench2.v") == Kind::Sim);
        let i = at(&p, "bench2.v"); p.duplicate_doc(i, "bench3.v").unwrap();
        assert!(kind(&p, "bench3.v") == Kind::Sim);
        let i = at(&p, "bench2.v"); p.leave_out(i, None).unwrap();
        assert!(p.left_out().iter().any(|x| x.0 == "bench2.v" && x.1 == Kind::Sim));
        p.put_back("bench2.v").unwrap();
        assert!(kind(&p, "bench2.v") == Kind::Sim && p.get("sources").map(String::from) == sources);
        same_as_reloaded(&p);
        end(p);
    }

    #[test]
    fn rename_follows_the_lists_and_keeps_unsaved_text() {
        let mut p = proj("ren");
        let i = at(&p, "reg8.v");
        p.docs[i].text.push_str("// not saved\n");
        assert!(p.rename_doc(i, "register8.v").unwrap().is_empty());
        assert_eq!((p.docs[i].name.as_str(), p.docs[i].text.ends_with("// not saved\n")), ("register8.v", true));
        assert!(file(&p, "reg8.v").is_none() && !file(&p, "register8.v").unwrap().contains("not saved"), "the disk keeps the saved text");
        assert_eq!(p.get("sources"), Some("alu.v,register8.v"));
        let n = p.rename_doc(at(&p, "defs.vh"), "widths.vh").unwrap();
        assert!(n.iter().any(|x| x.contains("alu.v")), "the include line to change is named: {n:?}");
        same_as_reloaded(&p);
        end(p);
    }

    #[test]
    fn the_constraints_file_and_the_testbench_in_use_do_not_change_silently() {
        let mut p = proj("used");
        assert_eq!((p.xdc_used().as_deref(), p.sim_top_used().as_deref()), (Some("pins.xdc"), Some("tb_alu")));
        p.duplicate_doc(at(&p, "pins.xdc"), "a_copy.xdc").unwrap();
        assert_eq!((p.xdc_used().as_deref(), p.get("constraints")), (Some("pins.xdc"), Some("pins.xdc")), "a copy that sorts first does not take over");
        p.rename_doc(at(&p, "pins.xdc"), "z.xdc").unwrap();
        assert_eq!((p.xdc_used().as_deref(), p.get("constraints")), (Some("z.xdc"), Some("z.xdc")));
        p.rename_doc(at(&p, "tb_alu.sv"), "tb_z.sv").unwrap();
        assert_eq!(p.sim_top_used().as_deref(), Some("tb_alu"), "tb_reg8.sv sorts first now");
        same_as_reloaded(&p);
        end(p);
    }

    #[test]
    fn a_refused_name_changes_nothing() {
        let mut p = proj("bad");
        let i = at(&p, "alu.v");
        for n in ["", ".v", "alu.v", "ALU", "alu.xdc", "a b.v", "a,b.v", "../x.v", "a/b.v", "reg8.v", "REG8.V", "tb_alu2.v", "nul.v", "COM1.sv", "-x.v"] { assert!(p.rename_doc(i, n).is_err(), "{n:?} must be refused"); }
        for n in ["1x.v", "a-b.v", "alu.v", "pins2.xdc"] { assert!(p.duplicate_doc(i, n).is_err(), "copy {n:?} must be refused"); }
        assert_eq!((p.proj_text().as_str(), file(&p, "similera.proj").as_deref()), (PROJ, Some(PROJ)));
        assert!(p.rename_doc(i, "Alu.v").is_ok(), "other capitals of the same name are allowed");
        same_as_reloaded(&p);
        end(p);
    }

    #[test]
    fn a_copy_builds_beside_the_original() {
        let mut p = proj("dup");
        let i = at(&p, "reg8.v");
        p.docs[i].text = p.docs[i].text.replace("assign q = d;", "assign q = ~d;");
        p.duplicate_doc(i, "reg8b.v").unwrap();
        let t = file(&p, "reg8b.v").unwrap();
        assert!(t.starts_with("module reg8b (") && t.contains("~d") && t.contains("endmodule // reg8\n"), "{t}");
        assert!(p.docs[i].text != p.docs[i].saved, "the original stays unsaved");
        p.duplicate_doc(at(&p, "tb_alu.sv"), "tb_alu2.sv").unwrap();
        let t = file(&p, "tb_alu2.sv").unwrap();
        assert!(t.contains("module tb_alu2;") && t.contains("$dumpvars(0, tb_alu2)") && t.contains("alu dut ("), "{t}");
        assert_eq!(p.get("sources"), Some("alu.v,reg8.v,reg8b.v"));
        p.docs[i].text = p.docs[i].saved.clone();
        same_as_reloaded(&p);
        end(p);
    }

    #[test]
    fn remove_and_put_back_give_the_same_project_file() {
        let mut p = proj("out");
        for n in ["reg8.v", "pins.xdc", "tb_alu.sv", "defs.vh"] {
            let i = at(&p, n);
            p.leave_out(i, None).unwrap();
            assert!(file(&p, n).is_some() && !p.docs.iter().any(|d| d.name == n), "{n} stays on the disk");
            assert_eq!(p.left_out().iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), vec![n]);
            same_as_reloaded(&p);
            p.put_back(n).unwrap();
            assert_eq!(file(&p, "similera.proj").as_deref(), Some(PROJ), "{n}");
            same_as_reloaded(&p);
        }
        end(p);
    }

    #[test]
    fn removing_the_top_asks_for_another_and_saves_unsaved_text() {
        let mut p = proj("top");
        let i = at(&p, "alu.v");
        assert!(p.leave_out(i, None).unwrap_err().contains("choose another"));
        assert!(p.leave_out(i, Some("nothing")).is_err());
        assert_eq!(file(&p, "similera.proj").as_deref(), Some(PROJ));
        assert_eq!(p.tops_without(i), vec!["reg8"]);
        p.docs[i].text.push_str("// mine\n");
        p.leave_out(i, Some("reg8")).unwrap();
        assert!(file(&p, "alu.v").unwrap().ends_with("// mine\n"));
        assert_eq!(p.top, "reg8");
        same_as_reloaded(&p);
        // defs.vh is a design file by its name; with it out, reg8.v is the last one
        assert!(p.leave_out(at(&p, "reg8.v"), None).unwrap_err().contains("no other design file has a module"));
        p.leave_out(at(&p, "defs.vh"), None).unwrap();
        assert!(p.leave_out(at(&p, "reg8.v"), None).unwrap_err().contains("only design file"));
        end(p);
    }

    #[test]
    fn a_chosen_testbench_that_leaves_is_no_longer_chosen() {
        let mut p = proj("simtop");
        p.set("sim_top", "tb_reg8"); p.save_proj_file().unwrap();
        p.leave_out(at(&p, "tb_reg8.sv"), None).unwrap();
        assert_eq!((p.get("sim_top"), p.sim_top_used().as_deref()), (None, Some("tb_alu")));
        same_as_reloaded(&p);
        end(p);
    }

    #[test]
    fn existing_files_are_copied_in_and_never_replace_one() {
        let mut p = proj("add");
        let out = crate::fsx::temp_dir().join(format!("similera-srcops-from-{}", crate::plat::pid()));
        crate::fsx::create_dir_all(&out).unwrap();
        for (n, t) in [("a.xdc", "# other pins\n"), ("cnt.v", "module cnt;\nendmodule\n"), ("alu.v", "// another\n"), ("x.txt", "x")] { crate::fsx::write(out.join(n), t).unwrap(); }
        assert_eq!(p.add_file(&out.join("cnt.v")).unwrap().0, "cnt.v");
        assert_eq!(p.get("sources"), Some("alu.v,reg8.v,cnt.v"));
        p.add_file(&out.join("a.xdc")).unwrap();
        assert_eq!(p.xdc_used().as_deref(), Some("pins.xdc"), "an added file does not take over");
        let alu = file(&p, "alu.v");
        for n in ["alu.v", "x.txt", "none.v"] { assert!(p.add_file(&out.join(n)).is_err(), "{n}"); }
        assert_eq!(file(&p, "alu.v"), alu);
        p.leave_out(at(&p, "cnt.v"), None).unwrap();
        assert!(p.add_file(&out.join("cnt.v")).unwrap_err().contains("already in the project folder"), "a left-out file is not replaced either");
        p.add_file(&p.dir.join("cnt.v")).unwrap();
        assert!(p.left_out().is_empty());
        same_as_reloaded(&p);
        let _ = crate::fsx::remove_dir_all(&out);
        end(p);
    }

    #[test]
    fn module_names_are_replaced_as_whole_words() {
        assert_eq!(rename_module("module a (input b);\n a_b x();\nendmodule : a\n", "a", "c", false), "module c (input b);\n a_b x();\nendmodule : c\n");
        assert_eq!(replace_word("tb_a tb_ab xtb_a tb_a.dut", "tb_a", "tb_c"), "tb_c tb_ab xtb_a tb_c.dut");
    }
}

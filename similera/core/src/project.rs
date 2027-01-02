// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Project model: a folder of sources plus a small similera.proj file (name, top, part). Light-weight Verilog scanning for module names and ports.
use crate::fsx::PathExt as _;
use crate::lang::Lang;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Design, Constraint, Sim, Schematic }

#[derive(Clone)]
pub struct Doc { pub name: String, pub path: PathBuf, pub lang: Lang, pub kind: Kind, pub text: String, pub saved: String }

/// `similera.proj` v1 (spec 9.1). `extra` holds every key this version does not interpret (`sources`, `constraints`, `sim_top`, `board`, keys of
/// later versions), in file order, so that a load/save round trip never drops them. `format` is the version read from the file (0 = none).
#[derive(Clone)]
pub struct Project { pub name: String, pub dir: PathBuf, pub part: String, pub top: String, pub docs: Vec<Doc>, pub format: u32, pub extra: Vec<(String, String)> }

pub const PROJ_FORMAT: u32 = 1;

/// A top-level port. `lsb` is the declared index of the value's least significant bit (the right-hand index: 1 in `[4:1]`, 3 in `[0:3]`);
/// `asc` is true for an ascending range (`[0:3]`, the index falls towards the LSB). `[W-1:0]` gives `lsb` 0 and `asc` false.
#[derive(Clone, Debug, Default)]
pub struct Port { pub name: String, pub width: u8, pub input: bool, pub inout: bool, pub lsb: i64, pub asc: bool }
impl Port {
    /// The declared index of the bit at `off` places above the LSB (`[4:1]`: 0 -> 1; `[0:3]`: 0 -> 3).
    pub fn index_of(&self, off: usize) -> i64 { if self.asc { self.lsb - off as i64 } else { self.lsb + off as i64 } }
    /// The range does not start at 0 or is ascending (`[4:1]`, `[1:1]`, `[0:3]`): the declared indices are not the bit offsets.
    pub fn offset_range(&self) -> bool { self.lsb != 0 || self.asc }
}

pub const PARTS: [&str; 2] = ["xc7a100tcsg324-1", "xc7a50tcsg324-1"];

pub(crate) const LED_V: &str = "// NAME.v -- four LEDs show the top bits of a free-running counter.\n// Copyright (c) 2026 Sajid Muhaimin Choudhury.\nmodule NAME #(parameter W = 28) (\n    input  wire       clk,\n    output wire [3:0] led\n);\n    reg [W-1:0] cnt = {W{1'b0}};\n\n    always @(posedge clk) cnt <= cnt + 1'b1;\n\n    assign led = cnt[W-1:W-4];\nendmodule\n";
pub(crate) const LED_XDC: &str = "# NAME.xdc -- Nexys A7: 100 MHz clock and four LEDs\nset_property PACKAGE_PIN E3 [get_ports clk]\nset_property IOSTANDARD LVCMOS33 [get_ports clk]\ncreate_clock -period 10.000 [get_ports clk]\nset_property PACKAGE_PIN H17 [get_ports {led[0]}]\nset_property IOSTANDARD LVCMOS33 [get_ports {led[0]}]\nset_property PACKAGE_PIN K15 [get_ports {led[1]}]\nset_property IOSTANDARD LVCMOS33 [get_ports {led[1]}]\nset_property PACKAGE_PIN J13 [get_ports {led[2]}]\nset_property IOSTANDARD LVCMOS33 [get_ports {led[2]}]\nset_property PACKAGE_PIN N14 [get_ports {led[3]}]\nset_property IOSTANDARD LVCMOS33 [get_ports {led[3]}]\n";
pub(crate) const LED_TB: &str = "`timescale 1ns/1ps\n// tb_NAME.sv -- checks led[3:0] against a reference counter (W = 6 so that it finishes quickly).\nmodule tb_NAME;\n    logic clk = 1'b0;\n    wire [3:0] led;\n    int errors = 0, checks = 0;\n    logic [5:0] model = 6'd0;\n\n    NAME #(.W(6)) dut (.clk(clk), .led(led));\n\n    always #5 clk = ~clk;\n    always @(posedge clk) model <= model + 6'd1;\n\n    always @(negedge clk) begin\n        checks++;\n        if (led !== model[5:2]) begin\n            errors++;\n            $display(\"ERROR: led=%h expected %h at %0t\", led, model[5:2], $time);\n        end\n    end\n\n    initial begin\n        #1999; // between two checks, so that no check comes after the result\n        if (errors == 0) $display(\"TB RESULT: PASS (%0d checks)\", checks);\n        else $display(\"TB RESULT: FAIL (%0d errors)\", errors);\n        $finish;\n    end\nendmodule\n";

pub fn ident(s: &str) -> String {
    let mut o: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if o.is_empty() || o.chars().next().unwrap().is_ascii_digit() { o.insert(0, 'p'); }
    o
}

/// The names of an `exclude=` value (comma-separated file names of the project folder).
pub fn exclude_list(v: &str) -> Vec<String> { v.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).map(String::from).collect() }

/// True when `name` is in `list` (Windows file names: case is ignored).
pub fn is_excluded(list: &[String], name: &str) -> bool { list.iter().any(|x| x.eq_ignore_ascii_case(name)) }

/// Every file of `dir` a project can hold (the names `classify` knows), sorted by name, with its kind and whether `exclude` leaves it out.
pub fn candidates(dir: &Path, exclude: &[String], pins: &str) -> Vec<(String, Kind, bool)> {
    let mut v: Vec<(String, Kind, bool)> = crate::fsx::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().fs_is_file())
        .filter_map(|e| { let n = e.file_name().to_string_lossy().to_string(); classify_file(&e.path(), pins).map(|(_, k)| { let x = is_excluded(exclude, &n); (n, k, x) }) }).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// The backup of a constraints file (U-5, author 2026-12-12): `<name>.xdc.bak` beside it, overwritten by each write.
pub fn xdc_backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".bak");
    PathBuf::from(s)
}

/// Writes one document. Every write of a constraints file (Timing Constraints, Edit Project, Pin Assignment's Write constraints, the
/// editor's save) first keeps the file's previous text as `<name>.xdc.bak`, when the file exists and its text changes. The `.bak` name is
/// not a project file (`classify`), so the flow never reads it.
fn write_doc(d: &mut Doc) -> Result<(), String> {
    if d.kind == Kind::Constraint { write_xdc(&d.path, &d.text)?; } else { crate::fsx::write(&d.path, &d.text).map_err(|e| format!("cannot write {}: {e}", d.name))?; }
    d.saved = d.text.clone();
    if let Some((_, k)) = classify_text(&d.name, &d.text) { d.kind = k; } // a testbench typed into a new file
    Ok(())
}

/// Writes a constraints file, first keeping its previous text as `<name>.xdc.bak` when the file exists and the text changes (U-5).
pub fn write_xdc(path: &Path, text: &str) -> Result<(), String> {
    let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    if let Ok(old) = crate::fsx::read(path) {
        if old != text.as_bytes() { crate::fsx::write(xdc_backup_path(path), &old).map_err(|e| format!("cannot keep the previous {name} as .bak: {e}"))?; }
    }
    crate::fsx::write(path, text).map_err(|e| format!("cannot write {name}: {e}"))
}

/// `classify` in a project whose pin files end in `pins` (`pack::pin_file`): only that ending is a constraints file, so an `.xdc` in a project of
/// another family, or another family's pin file in a Xilinx project, is not a file of the project.
pub fn classify_for(file: &str, pins: &str) -> Option<(Lang, Kind)> {
    if pins == crate::pack::XDC { return classify(file); }
    let ending = file.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
    if ending == pins { return Some((Lang::Xdc, Kind::Constraint)); }
    classify(file).filter(|x| x.1 != Kind::Constraint)
}

pub fn classify(file: &str) -> Option<(Lang, Kind)> {
    let l = file.to_ascii_lowercase();
    if l.ends_with(".xdc") { return Some((Lang::Xdc, Kind::Constraint)); }
    // a schematic (GS-18) is not itself a source of the flow: its generated `<module>.v` is (report 56 3.1)
    if l.ends_with(".simsch") { return Some((Lang::Schematic, Kind::Schematic)); }
    if l.ends_with(".v") || l.ends_with(".sv") || l.ends_with(".vh") || l.ends_with(".svh") {
        let stem = l.rsplit_once('.').map(|x| x.0).unwrap_or(&l);
        return Some((Lang::Verilog, if stem.starts_with("tb_") || stem.ends_with("_tb") || stem.starts_with("tb") && stem.len() > 2 && stem.as_bytes()[2] == b'_' { Kind::Sim } else { Kind::Design }));
    }
    None
}

/// `classify` with the file's text: a Verilog file whose name is not a testbench's (`tb.v`, `testbench.v`, `adder_test.v`) but whose text is one is a
/// simulation file too; as a design file it stopped the synthesis ("System task `$finish' executed").
pub fn classify_text(file: &str, text: &str) -> Option<(Lang, Kind)> { classify_text_for(file, text, crate::pack::XDC) }
/// The same in a project whose pin files end in `pins` (`classify_for`).
pub fn classify_text_for(file: &str, text: &str, pins: &str) -> Option<(Lang, Kind)> {
    let (lang, kind) = classify_for(file, pins)?;
    let l = file.to_ascii_lowercase();
    Some((lang, if kind == Kind::Design && (l.ends_with(".v") || l.ends_with(".sv")) && is_testbench(text) { Kind::Sim } else { kind }))
}

/// `classify_text_for` of a file on the disk (by its name alone when it cannot be read).
pub fn classify_file(path: &Path, pins: &str) -> Option<(Lang, Kind)> {
    let name = path.file_name()?.to_string_lossy().to_string();
    match classify_for(&name, pins)? { (_, Kind::Design) => classify_text(&name, &crate::fsx::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()), k => Some(k) }
}

/// A testbench by its text: every module of the file is without ports, and one has an `initial` block that waits, prints or ends the simulation.
/// A file with a design module in it is never one: the design would be missing in the build.
pub fn is_testbench(text: &str) -> bool {
    if !text.contains("initial") { return false; }
    let t = crate::simnet::strip_comments(text);
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let (mut n, mut at) = (0, 0);
    while let Some(i) = t[at..].find("module").map(|i| i + at) {
        at = i + 6;
        if t[..i].chars().next_back().is_some_and(word) || !t[at..].starts_with(|c: char| c.is_whitespace()) { continue; } // endmodule, module_x
        let head = t[at..].trim_start().trim_start_matches(word).trim_start();
        let mut rest = head;
        if let Some(p) = head.strip_prefix('#') {
            // the parameter list up to its closing bracket
            let mut d = 0;
            let end = p.char_indices().find(|(_, c)| { if *c == '(' { d += 1; } if *c == ')' { d -= 1; } *c == ')' && d == 0 }).map(|x| x.0 + 1);
            rest = end.map_or("", |e| p[e..].trim_start());
        }
        if let Some(p) = rest.strip_prefix('(') { rest = p.trim_start().strip_prefix(')').map_or("x", |q| q.trim_start()); }
        if !rest.starts_with(';') { return false; }
        n += 1;
    }
    let has_initial = t.split(|c: char| !word(c)).any(|w| w == "initial");
    n > 0 && has_initial && (t.contains('#') || ["$finish", "$stop", "$display", "$monitor", "$dumpvars"].iter().any(|k| t.contains(k)))
}

/// Names after the keyword `module` (comments and strings are not skipped: good enough for the sources of a course).
pub fn module_names(text: &str) -> Vec<String> {
    let mut v = vec![];
    for line in text.lines() {
        let l = line.split("//").next().unwrap_or("");
        let toks: Vec<&str> = l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')).filter(|t| !t.is_empty()).collect();
        for w in toks.windows(2) { if w[0] == "module" || w[0] == "macromodule" { v.push(w[1].to_string()); } }
    }
    v
}

/// The packages a text declares (`package name;`) and the packages it imports (`import name::...`), outside comments.
fn packages_of(text: &str) -> (Vec<String>, Vec<String>) {
    let clean = crate::simnet::strip_comments(text);
    let toks: Vec<&str> = clean.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == ':')).filter(|t| !t.is_empty()).collect();
    let (mut decl, mut imp) = (vec![], vec![]);
    for w in toks.windows(2) {
        if w[0] == "package" && !w[1].contains(':') { decl.push(w[1].to_string()); }
        if w[0] == "import" { if let Some((p, _)) = w[1].split_once("::") { if !p.is_empty() { imp.push(p.to_string()); } } }
    }
    for t in &toks { if let Some((p, _)) = t.split_once("::") { if !p.is_empty() && !p.starts_with('$') { imp.push(p.to_string()); } } }
    (decl, imp)
}

/// S4 (book dual run 2026-12-18): the order in which simulation files are compiled. Files that declare a SystemVerilog `package` go first,
/// a package file after the package files it imports from; every other file keeps its place. Unreadable files and import cycles keep their
/// given order.
pub fn compile_order(files: Vec<String>) -> Vec<String> {
    let info: Vec<(Vec<String>, Vec<String>)> = files.iter().map(|f| crate::fsx::read_to_string(f).map(|t| packages_of(&t)).unwrap_or_default()).collect();
    let pkg_files: Vec<usize> = (0..files.len()).filter(|&i| !info[i].0.is_empty()).collect();
    if pkg_files.is_empty() { return files; }
    let mut done: Vec<usize> = vec![];
    let mut left = pkg_files.clone();
    while !left.is_empty() {
        // the first package file whose imports are all declared by files already placed (or by no package file at all)
        let ready = left.iter().position(|&i| info[i].1.iter().all(|p| {
            let by: Vec<usize> = pkg_files.iter().copied().filter(|&j| j != i && info[j].0.contains(p)).collect();
            by.is_empty() || by.iter().all(|j| done.contains(j))
        }));
        let k = ready.unwrap_or(0); // a cycle: keep the given order
        done.push(left.remove(k));
    }
    let mut out: Vec<String> = done.iter().map(|&i| files[i].clone()).collect();
    out.extend((0..files.len()).filter(|i| !pkg_files.contains(i)).map(|i| files[i].clone()));
    out
}

fn word_count(text: &str, w: &str) -> usize {
    let mut n = 0;
    for line in text.lines() {
        let l = line.split("//").next().unwrap_or("");
        for t in l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')) { if t == w { n += 1; } }
    }
    n
}

pub fn guess_top(docs: &[Doc]) -> String {
    let designs: Vec<&Doc> = docs.iter().filter(|d| d.kind == Kind::Design && d.lang == Lang::Verilog).collect();
    // S24: a testbench kept in a design file is never the top, and its instance of the design does not count as a use
    let tbs = testbench_modules(&designs);
    let tb_bodies: Vec<String> = designs.iter().flat_map(|d| { let c = crate::simnet::strip_comments(&d.text); tbs.iter().filter_map(|t| module_text(&c, t).map(|m| m.body)).collect::<Vec<_>>() }).collect();
    let mods: Vec<String> = designs.iter().flat_map(|d| module_names(&d.text)).filter(|m| !tbs.contains(m)).collect();
    let mut tops = vec![];
    for m in &mods {
        let in_tb: usize = tb_bodies.iter().map(|b| word_count(b, m)).sum();
        let uses: usize = (designs.iter().map(|d| word_count(&d.text, m)).sum::<usize>() - mods.iter().filter(|x| *x == m).count()).saturating_sub(in_tb);
        if uses == 0 { tops.push(m.clone()); }
    }
    tops.iter().find(|m| m.ends_with("_top") || m.as_str() == "top").or(tops.first()).or(mods.first()).cloned().unwrap_or_default()
}

/// The value of a constant expression of a range or a parameter: decimal and based numbers (`8`, `4'd10`, `'hF`), parameter names, `+ - * / %`,
/// parentheses, a unary minus and `$clog2(...)`. `None` when anything else appears (an unknown name, a function call), so no width is guessed.
pub(crate) fn eval_expr(e: &str, params: &[(String, i64)]) -> Option<i64> {
    struct P<'a> { s: &'a [u8], i: usize, params: &'a [(String, i64)] }
    impl P<'_> {
        fn ws(&mut self) { while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() { self.i += 1; } }
        fn peek(&mut self) -> Option<u8> { self.ws(); self.s.get(self.i).copied() }
        fn expr(&mut self) -> Option<i64> {
            let mut v = self.term()?;
            while let Some(c) = self.peek() { match c { b'+' => { self.i += 1; v = v.checked_add(self.term()?)?; } b'-' => { self.i += 1; v = v.checked_sub(self.term()?)?; } _ => break } }
            Some(v)
        }
        fn term(&mut self) -> Option<i64> {
            let mut v = self.factor()?;
            while let Some(c) = self.peek() {
                match c {
                    b'*' if self.s.get(self.i + 1) != Some(&b'*') => { self.i += 1; v = v.checked_mul(self.factor()?)?; }
                    b'/' => { self.i += 1; let d = self.factor()?; if d == 0 { return None; } v /= d; }
                    b'%' => { self.i += 1; let d = self.factor()?; if d == 0 { return None; } v %= d; }
                    _ => break,
                }
            }
            Some(v)
        }
        fn factor(&mut self) -> Option<i64> {
            match self.peek()? {
                b'(' => { self.i += 1; let v = self.expr()?; if self.peek()? != b')' { return None; } self.i += 1; Some(v) }
                b'-' => { self.i += 1; self.factor().map(|v| -v) }
                b'+' => { self.i += 1; self.factor() }
                b'0'..=b'9' | b'\'' => self.number(),
                c if c.is_ascii_alphabetic() || c == b'_' || c == b'$' => {
                    let st = self.i;
                    while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_' || self.s[self.i] == b'$') { self.i += 1; }
                    let name = std::str::from_utf8(&self.s[st..self.i]).ok()?;
                    if name == "$clog2" {
                        if self.peek()? != b'(' { return None; }
                        self.i += 1; let v = self.expr()?; if self.peek()? != b')' { return None; } self.i += 1;
                        let mut n = 0i64; while (1i64 << n) < v { n += 1; if n > 62 { return None; } }
                        return Some(n);
                    }
                    self.params.iter().rev().find(|p| p.0 == name).map(|p| p.1)
                }
                _ => None,
            }
        }
        fn digits(&mut self, radix: u32) -> Option<i64> {
            let st = self.i;
            while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') { self.i += 1; }
            let t: String = std::str::from_utf8(&self.s[st..self.i]).ok()?.chars().filter(|c| *c != '_').collect();
            i64::from_str_radix(&t, radix).ok()
        }
        fn number(&mut self) -> Option<i64> {
            // `8`, `4'd10`, `'hF`, `8'sb1010`: the size before the quote is not needed for the value
            if self.s[self.i] != b'\'' {
                let st = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'_') { self.i += 1; }
                let v: String = std::str::from_utf8(&self.s[st..self.i]).ok()?.chars().filter(|c| *c != '_').collect();
                self.ws();
                if self.s.get(self.i) != Some(&b'\'') { return v.parse().ok(); }
            }
            self.i += 1; // the quote
            if matches!(self.s.get(self.i), Some(b's' | b'S')) { self.i += 1; }
            let radix = match self.s.get(self.i)?.to_ascii_lowercase() { b'd' => 10, b'h' => 16, b'b' => 2, b'o' => 8, _ => return None };
            self.i += 1; self.ws();
            self.digits(radix)
        }
    }
    let mut p = P { s: e.trim().as_bytes(), i: 0, params };
    let v = p.expr()?;
    if p.peek().is_some() { return None; }
    Some(v)
}

fn is_ident_char(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '$' }

/// The byte position just after the name in `module <name>` (whole words; `endmodule` and `macromodule` do not count) in comment-free text.
fn find_module(clean: &str, module: &str) -> Option<usize> {
    if module.is_empty() { return None; }
    let mut from = 0;
    while let Some(i) = clean[from..].find("module").map(|i| i + from) {
        let after = i + "module".len();
        from = after;
        let before_ok = clean[..i].chars().next_back().map_or(true, |c| !is_ident_char(c));
        if !before_ok || clean[after..].chars().next().map_or(true, is_ident_char) { continue; }
        let rest = &clean[after..];
        let t = rest.trim_start();
        if t.starts_with(module) && !t[module.len()..].chars().next().map_or(false, is_ident_char) { return Some(after + (rest.len() - t.len()) + module.len()); }
    }
    None
}

/// The content of the first balanced `(...)` of `s` that starts at its first non-blank character, and the index just after it.
fn grab_parens(s: &str) -> Option<(String, usize)> {
    let st = s.len() - s.trim_start().len();
    if !s[st..].starts_with('(') { return None; }
    let mut d = 0;
    for (i, c) in s[st..].char_indices() {
        if c == '(' { d += 1; }
        if c == ')' { d -= 1; if d == 0 { return Some((s[st + 1..st + i].to_string(), st + i + 1)); } }
    }
    None
}

/// Splits at the commas (or `sep`) that are outside brackets.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut items = vec![]; let mut d = 0i32; let mut cur = String::new();
    for c in s.chars() {
        match c { '[' | '(' | '{' => { d += 1; cur.push(c); } ']' | ')' | '}' => { d -= 1; cur.push(c); } c if c == sep && d == 0 => items.push(std::mem::take(&mut cur)), _ => cur.push(c) }
    }
    if !cur.trim().is_empty() { items.push(cur); }
    items
}

/// The word at the start of `t` and the rest after it.
fn first_word(t: &str) -> (&str, &str) {
    let t = t.trim_start();
    let n = t.find(|c: char| !is_ident_char(c)).unwrap_or(t.len());
    (&t[..n], &t[n..])
}

/// Text with every `function ... endfunction` and `task ... endtask` blanked (their `input` declarations are not ports of the module).
fn blank_subprograms(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    loop {
        let hit = ["function", "task"].iter().filter_map(|kw| {
            let mut from = 0;
            while let Some(i) = rest[from..].find(kw).map(|i| i + from) {
                let e = i + kw.len();
                let ok = rest[..i].chars().next_back().map_or(true, |c| !is_ident_char(c)) && rest[e..].chars().next().map_or(true, |c| !is_ident_char(c));
                if ok { return Some((i, *kw)); }
                from = e;
            }
            None
        }).min_by_key(|x| x.0);
        let Some((i, kw)) = hit else { out.push_str(rest); break };
        out.push_str(&rest[..i]);
        let end_kw = format!("end{kw}");
        match rest[i..].find(&end_kw) {
            Some(j) => { out.push_str(&" ".repeat(j + end_kw.len())); rest = &rest[i + j + end_kw.len()..]; }
            None => break,
        }
    }
    out
}

/// A declared range `[hi:lo]`: (width, lsb, ascending).
type Range = (u8, i64, bool);

/// Strips the net and data-type words (`wire`, `reg`, `logic`, `signed`, ...) and one packed range from the front of a declaration, then
/// returns the range (if it was given and could be evaluated; `Some(None)` when it was given but could not be) and the rest.
fn strip_type(t: &str, params: &[(String, i64)]) -> (Option<Option<Range>>, String) {
    let mut t = t.trim().to_string();
    let mut fixed: Option<Range> = None;
    loop {
        let (w, r) = first_word(&t);
        match w {
            "wire" | "reg" | "logic" | "signed" | "unsigned" | "var" | "bit" | "tri" | "wand" | "wor" | "uwire" => { t = r.trim_start().to_string(); }
            "integer" | "int" => { fixed = Some((32, 0, false)); t = r.trim_start().to_string(); }
            "byte" => { fixed = Some((8, 0, false)); t = r.trim_start().to_string(); }
            _ => break,
        }
    }
    let mut range = fixed.map(Some);
    if t.starts_with('[') {
        let mut d = 0; let mut end = None;
        for (i, c) in t.char_indices() { if c == '[' { d += 1; } if c == ']' { d -= 1; if d == 0 { end = Some(i); break; } } }
        if let Some(e) = end {
            let rng = &t[1..e];
            let r = rng.split_once(':').and_then(|(hi, lo)| Some((eval_expr(hi, params)?, eval_expr(lo, params)?))).map(|(h, l)| (((h - l).abs() + 1).clamp(1, 63) as u8, l, h < l));
            range = Some(r);
            t = t[e + 1..].trim().to_string();
        }
    }
    (range, t)
}

/// `name = value` items of a parameter list or a `parameter`/`localparam` statement, added to `params` in order (later ones may use earlier ones).
fn add_params(items: &str, params: &mut Vec<(String, i64)>) {
    for item in split_top(items, ',') {
        let Some((n, v)) = item.split_once('=') else { continue };
        let n = n.trim_end().rsplit(|c: char| !is_ident_char(c)).next().unwrap_or("").to_string();
        if n.is_empty() { continue; }
        if let Some(x) = eval_expr(v, params) { params.push((n, x)); }
    }
}

/// The parts of `module` in comment-free text: the parameter list (if any), the port list (`None`: the header has no parentheses) and the body
/// up to `endmodule`.
struct ModuleText { params: Option<String>, ports: Option<String>, body: String }

fn module_text(clean: &str, module: &str) -> Option<ModuleText> {
    let after = find_module(clean, module)?;
    let mut rest = &clean[after..];
    let mut params = None;
    if rest.trim_start().starts_with('#') {
        let t = rest.trim_start()[1..].trim_start();
        if let Some((b, end)) = grab_parens(t) { params = Some(b); rest = &t[end..]; }
    }
    let ports = match grab_parens(rest) { Some((b, end)) => { rest = &rest[end..]; Some(b) } None => None };
    let semi = rest.find(';').map_or(0, |i| i + 1);
    let rest = &rest[semi..];
    // the body ends at the first whole word `endmodule`
    let mut end = rest.len();
    let mut from = 0;
    while let Some(i) = rest[from..].find("endmodule").map(|i| i + from) {
        let e = i + "endmodule".len();
        if rest[..i].chars().next_back().map_or(true, |c| !is_ident_char(c)) && rest[e..].chars().next().map_or(true, |c| !is_ident_char(c)) { end = i; break; }
        from = e;
    }
    Some(ModuleText { params, ports, body: rest[..end].to_string() })
}

/// The ports of `module` in `text`, from either style of header that Verilog-2001 allows:
/// - ANSI: `module m #(parameter W = 8) (input wire [W-1:0] a, b, output reg q);` (a port without a direction takes the one before it);
/// - non-ANSI: `module m(clk, w, z); input clk, w; output reg [6:0] z;` (direction and width from the declarations in the body; a width may
///   also come from a separate `reg [6:0] z;`). A name of the header that the body does not declare is taken as a one-bit input.
/// Widths come from numbers, `$clog2` and the parameters of the header and the body (`parameter`, `localparam`); a range that cannot be evaluated
/// gives width 1. Comments are left out; the `input`s of functions and tasks are not ports.
pub fn parse_ports(text: &str, module: &str) -> Vec<Port> {
    let clean = crate::simnet::strip_comments(text);
    let Some(m) = module_text(&clean, module) else { return vec![] };
    let mut params: Vec<(String, i64)> = vec![];
    if let Some(p) = &m.params { add_params(p, &mut params); }
    let Some(header) = m.ports else { return vec![] };
    // the body's statements: parameters, direction declarations and net declarations
    let body = blank_subprograms(&m.body);
    let mut dirs: Vec<(String, bool, bool, Option<Range>)> = vec![]; // name, input, inout, range
    let mut nets: Vec<(String, Range)> = vec![];
    for st in split_top(&body, ';') {
        let mut st = st.trim();
        while st.starts_with("(*") { st = st.find("*)").map_or("", |i| st[i + 2..].trim_start()); }
        let (w, r) = first_word(st);
        match w {
            "parameter" | "localparam" => { let (_, r) = strip_type(r, &params); add_params(&r, &mut params); }
            "input" | "output" | "inout" => {
                let (rng, names) = strip_type(r, &params);
                for n in split_top(&names, ',') {
                    let name: String = n.trim().chars().take_while(|c| is_ident_char(*c)).collect();
                    if !name.is_empty() { dirs.push((name, w == "input", w == "inout", rng.flatten())); }
                }
            }
            "wire" | "reg" | "logic" | "bit" | "var" | "tri" | "integer" => {
                let (rng, names) = strip_type(st, &params);
                if let Some(Some(r)) = rng {
                    for n in split_top(&names, ',') {
                        let name: String = n.trim().chars().take_while(|c| is_ident_char(*c)).collect();
                        if !name.is_empty() { nets.push((name, r)); }
                    }
                }
            }
            _ => {}
        }
    }
    let (mut input, mut inout, mut range): (bool, bool, Range) = (true, false, (1, 0, false));
    let mut ansi = false;
    let mut out = vec![];
    for it in split_top(&header, ',') {
        let mut t = it.trim().to_string();
        let (w, r) = first_word(&t);
        let dir_seen = matches!(w, "input" | "output" | "inout");
        if dir_seen { input = w == "input"; inout = w == "inout"; range = (1, 0, false); ansi = true; t = r.trim().to_string(); }
        let (rng, rest) = strip_type(&t, &params);
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if name.is_empty() { continue; }
        if ansi {
            match rng { Some(Some(r)) => range = r, Some(None) => range = (1, 0, false), None => {} }
            out.push(Port { name, width: range.0, input, inout, lsb: range.1, asc: range.2 });
        } else {
            // non-ANSI: the body says what the port is
            let d = dirs.iter().find(|d| d.0 == name);
            let r = d.and_then(|d| d.3).or_else(|| nets.iter().find(|n| n.0 == name).map(|n| n.1)).unwrap_or((1, 0, false));
            let (i, io) = d.map_or((true, false), |d| (d.1, d.2));
            out.push(Port { name, width: r.0, input: i, inout: io, lsb: r.1, asc: r.2 });
        }
    }
    out
}

/// Modules of the design sources that look like testbenches by their content (S24): no ports, an `initial` block or a `$finish`/`$stop`,
/// and not instantiated by another module of `docs`. Names that start with `tb` or end with `_tb` come first, then those that call `$finish`.
pub fn testbench_modules(docs: &[&Doc]) -> Vec<String> {
    let cleaned: Vec<String> = docs.iter().map(|d| crate::simnet::strip_comments(&d.text)).collect();
    let all: Vec<String> = cleaned.iter().flat_map(|c| module_names(c)).collect();
    let mut found: Vec<(u8, String)> = vec![];
    for c in &cleaned {
        for m in module_names(c) {
            let Some(mt) = module_text(c, &m) else { continue };
            if mt.ports.as_ref().is_some_and(|p| !p.trim().is_empty()) { continue; }
            let words: Vec<&str> = mt.body.split(|ch: char| !is_ident_char(ch)).filter(|w| !w.is_empty()).collect();
            let finish = words.iter().any(|w| *w == "$finish" || *w == "$stop");
            if !finish && !words.contains(&"initial") { continue; }
            // instantiated by another module: its name appears in another module's text
            let used = all.iter().filter(|o| **o != m).any(|o| cleaned.iter().filter_map(|t| module_text(t, o)).any(|ot| ot.body.split(|ch: char| !is_ident_char(ch)).any(|w| w == m)));
            if used { continue; }
            let l = m.to_ascii_lowercase();
            let rank = if l.starts_with("tb") || l.ends_with("_tb") { 0 } else if finish { 1 } else { 2 };
            found.push((rank, m));
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

impl Project {
    pub fn top_doc(&self) -> Option<usize> {
        self.docs.iter().position(|d| d.kind == Kind::Design && module_names(&d.text).iter().any(|m| *m == self.top))
    }
    pub fn is_top_doc(&self, i: usize) -> bool { self.docs[i].kind == Kind::Design && module_names(&self.docs[i].text).iter().any(|m| *m == self.top) }
    pub fn top_ports(&self) -> Vec<Port> { self.top_doc().map(|i| parse_ports(&self.docs[i].text, &self.top)).unwrap_or_default() }

    pub fn load(dir: &Path) -> Result<Project, String> {
        // tools run with the project folder as working directory, so every path derived from it must be absolute
        let abs: PathBuf = if dir.is_absolute() { dir.to_path_buf() } else { crate::fsx::current_dir().map_err(|e| e.to_string())?.join(dir) };
        let dir = abs.as_path();
        let rd = crate::fsx::read_dir(dir).map_err(|e| format!("cannot read folder {}: {e}", dir.display()))?;
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.fs_is_file()).collect();
        files.sort();
        let mut name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
        let mut top = String::new();
        let mut part = PARTS[0].to_string();
        let (mut format, mut extra) = (0u32, vec![]);
        if let Ok(t) = crate::fsx::read_to_string(dir.join("similera.proj")) {
            for l in t.lines() {
                let l = l.trim_end_matches('\r');
                if l.trim().is_empty() || l.trim_start().starts_with('#') { continue; }
                let Some((k, v)) = l.split_once('=') else { continue };
                let (k, v) = (k.trim(), v.trim());
                match k { "format" => format = v.parse().unwrap_or(0), "name" => name = v.into(), "top" => top = v.into(), "part" => part = v.into(), _ => extra.push((k.to_string(), v.to_string())) }
            }
        }
        // U-5 (D4): the files named by `exclude=` stay on disk but are not part of the project (the flow, lint and the CLI all start here)
        let excl = extra.iter().find(|(k, _)| k == "exclude").map(|(_, v)| exclude_list(v)).unwrap_or_default();
        let mut docs = vec![];
        let mut skipped = 0;
        let pins = crate::pack::pin_file(&part, extra.iter().find(|(k, _)| k == "pack").map(|x| x.1.as_str()));
        for p in files {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if let Some((lang, kind)) = classify_for(&name, &pins) {
                if is_excluded(&excl, &name) { skipped += 1; continue; }
                let text = crate::fsx::read_to_string(&p).map_err(|e| format!("cannot read {name}: {e}"))?;
                let kind = classify_text(&name, &text).map_or(kind, |x| x.1);
                docs.push(Doc { name, path: p, lang, kind, saved: text.clone(), text });
            }
        }
        // S21: a folder with a project file is a project even before its first source (New Project > Empty project: "add sources later"); a
        // project whose every file is left out by exclude= is still refused
        if docs.is_empty() && (skipped > 0 || !dir.join("similera.proj").fs_is_file()) { return Err(format!("no .v, .sv, .simsch or .{pins} files in {}{}", dir.display(), if skipped > 0 { format!(" ({skipped} left out by exclude= in similera.proj)") } else { String::new() })); }
        if top.is_empty() { top = guess_top(&docs); }
        Ok(Project { name, dir: dir.to_path_buf(), part, top, docs, format, extra })
    }

    /// The ending of this project's pin files, from the pack of its part.
    pub fn pin_file(&self) -> String { crate::pack::pin_file(&self.part, self.get("pack")) }
    /// `classify_text` for a file of this project.
    pub fn classify_text(&self, file: &str, text: &str) -> Option<(Lang, Kind)> { classify_text_for(file, text, &self.pin_file()) }
    /// `classify` for a file of this project.
    pub fn classify(&self, file: &str) -> Option<(Lang, Kind)> { classify_for(file, &self.pin_file()) }

    /// The file names `exclude=` leaves out of the project (U-5).
    pub fn excluded(&self) -> Vec<String> { self.get("exclude").map(exclude_list).unwrap_or_default() }

    /// Value of an uninterpreted key of `similera.proj` (`sources`, `constraints`, `sim_top`, `board`).
    pub fn get(&self, key: &str) -> Option<&str> { self.extra.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()) }

    /// Sets (or adds at the end) an uninterpreted key; an empty value removes the key. The file is written by `save_proj_file`.
    pub fn set(&mut self, key: &str, value: &str) {
        match self.extra.iter().position(|(k, _)| k == key) {
            Some(i) if value.is_empty() => { self.extra.remove(i); }
            Some(i) => self.extra[i].1 = value.to_string(),
            None if value.is_empty() => {}
            None => self.extra.push((key.to_string(), value.to_string())),
        }
    }

    /// Text of `similera.proj` as written on save: always `format=1` first (a file without `format` is version 0 and is migrated), then the
    /// known keys, then the preserved keys in their original order.
    pub fn proj_text(&self) -> String {
        let mut s = format!("format={PROJ_FORMAT}\nname={}\ntop={}\npart={}\n", self.name, self.top, self.part);
        for (k, v) in &self.extra { s.push_str(&format!("{k}={v}\n")); }
        s
    }

    pub fn save_proj_file(&self) -> Result<(), String> {
        crate::fsx::write(self.dir.join("similera.proj"), self.proj_text()).map_err(|e| e.to_string())
    }

    /// Saves document `i` only (its text to its file); the other documents keep their unsaved changes. U-5: the one write path of the
    /// constraints file for the Timing Constraints tab and the Edit Project wizard.
    pub fn save_doc(&mut self, i: usize) -> Result<(), String> {
        let d = self.docs.get_mut(i).ok_or("no such document")?;
        write_doc(d)
    }

    pub fn save_all(&mut self) -> Result<usize, String> {
        let mut n = 0;
        for d in self.docs.iter_mut() { if d.text != d.saved { write_doc(d)?; n += 1; } }
        self.save_proj_file()?;
        Ok(n)
    }

    /// Creates the folder `parent/name` with the four-LED starter design, a testbench and constraints.
    pub fn create(parent: &Path, name: &str) -> Result<Project, String> {
        let id = ident(name);
        let dir = parent.join(name);
        if dir.join("similera.proj").fs_exists() { return Err(format!("{} already holds a project", dir.display())); }
        crate::fsx::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        for (f, t) in [(format!("{id}.v"), LED_V), (format!("{id}.xdc"), LED_XDC), (format!("tb_{id}.sv"), LED_TB)] {
            crate::fsx::write(dir.join(&f), t.replace("NAME", &id)).map_err(|e| format!("cannot write {f}: {e}"))?;
        }
        let mut p = Project::load(&dir)?;
        p.name = name.to_string(); p.top = id;
        p.save_proj_file()?;
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(p: &[Port]) -> Vec<String> { p.iter().map(|x| format!("{}:{}:{}{}", x.name, if x.inout { "inout" } else if x.input { "in" } else { "out" }, x.width, if x.lsb != 0 || x.asc { format!("@{}{}", x.lsb, if x.asc { "a" } else { "" }) } else { String::new() })).collect() }

    /// 1.0.5: `tb.v`, `testbench.v` and `adder_test.v` are testbenches by their text; a design is never taken for one.
    #[test]
    fn a_testbench_is_known_by_its_text() {
        let tb = "`timescale 1ns/1ps\n// module x(a);\nmodule tb;\n reg a; adder u(a);\n initial begin a = 0; #10 $finish; end\nendmodule\n";
        for (f, t) in [("tb.v", tb), ("testbench.sv", tb), ("adder_test.v", &tb.replace("tb;", "adder_test();")), ("t.sv", &tb.replace("tb;", "t #(parameter N = (4), M = 2) ( );"))] {
            assert_eq!(classify_text(f, t).unwrap().1, Kind::Sim, "{f}");
        }
        for (f, t) in [("top.v", "module top(input clk, output reg q); initial q = 0; always @(posedge clk) q <= ~q; endmodule"), ("both.v", &format!("module adder(input a); endmodule\n{tb}")),
            ("both2.v", &format!("{tb}module adder(input a); endmodule\n")), ("rom.v", "module rom #(parameter N = 4) (input [3:0] a, output [7:0] d); reg [7:0] m [0:15]; initial $readmemh(\"a.hex\", m); assign d = m[a]; endmodule"),
            ("defs.vh", tb), ("pkg.sv", "package p; localparam initial_value = 1; endpackage"), ("osc.v", "module osc; wire a; endmodule"), ("old.v", "module old(a, b); input a; output b; initial #1 $display(\"x\"); endmodule"), ("empty.v", "")] {
            assert_eq!(classify_text(f, t).unwrap().1, Kind::Design, "{f}");
        }
        assert_eq!((classify_text("tb_x.v", "").unwrap().1, classify_text("a.xdc", tb).unwrap().1, classify_text("a.txt", tb)), (Kind::Sim, Kind::Constraint, None));
        // from the folder, after typing it into a new file, and in the list of Edit Project
        let d = std::env::temp_dir().join(format!("similera-role-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("adder.v"), "module adder(input a); endmodule\n").unwrap(); std::fs::write(d.join("tb.v"), tb).unwrap(); std::fs::write(d.join("bench.v"), "").unwrap();
        let mut p = Project::load(&d).unwrap();
        let kind = |p: &Project, n: &str| p.docs.iter().find(|d| d.name == n).unwrap().kind;
        assert_eq!((kind(&p, "adder.v"), kind(&p, "tb.v"), kind(&p, "bench.v"), p.top.as_str()), (Kind::Design, Kind::Sim, Kind::Design, "adder"));
        let i = p.docs.iter().position(|d| d.name == "bench.v").unwrap(); p.docs[i].text = tb.replace("tb;", "bench;");
        write_doc(&mut p.docs[i]).unwrap();
        assert_eq!(kind(&p, "bench.v"), Kind::Sim);
        assert_eq!(candidates(&d, &[], "xdc").iter().filter(|c| c.1 == Kind::Sim).count(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ansi_ports_keep_their_directions_widths_and_parameters() {
        let t = "module m #(parameter W = 8, parameter H = W/2) (\n  input wire clk, // the clock\n  input  [W-1:0] a, b,\n  output reg [H-1:0] q,\n  inout  wire [1:0] io,\n  output logic signed [$clog2(16)-1:0] c\n);\nendmodule\n";
        assert_eq!(sig(&parse_ports(t, "m")), vec!["clk:in:1", "a:in:8", "b:in:8", "q:out:4", "io:inout:2", "c:out:4"]);
    }

    /// S7: the July 2025 listings declare the ports in the body (Verilog-2001 allows both styles).
    #[test]
    fn non_ansi_ports_take_direction_and_width_from_the_body() {
        let t = "module sequence_moore(clk, Resetn, w, z,CLK0, an, seg);\ninput clk, Resetn, w;\noutput z;\noutput wire CLK0;\noutput reg[6:0] seg;\noutput reg [7:0] an;\nreg [2:0] y;\nendmodule\n";
        assert_eq!(sig(&parse_ports(t, "sequence_moore")), vec!["clk:in:1", "Resetn:in:1", "w:in:1", "z:out:1", "CLK0:out:1", "an:out:8", "seg:out:7"]);
        let bits = crate::board::port_bits(&parse_ports(t, "sequence_moore"));
        assert_eq!(bits.len(), 20, "7 + 8 + 5 one-bit ports");
    }

    /// S7, Exp04 LE-1: a parameterised non-ANSI header; a width from a separate `reg` declaration and from a body `localparam`.
    #[test]
    fn parameterised_non_ansi_header_and_split_declarations() {
        let t = "/* D flip-flop */ module D_FF #(parameter integer DIV_BIT = 26) (D0, RST0, clk, Q, CLK0, cnt, n);\n  input D0, RST0;\n  input clk;\n  output Q;\n  output CLK0;\n  output cnt; reg [DIV_BIT-1:0] cnt;\n  localparam N = 3;\n  output [N:0] n;\n  reg Q;\n  function f; input a; f = a; endfunction\nendmodule\n";
        assert_eq!(sig(&parse_ports(t, "D_FF")), vec!["D0:in:1", "RST0:in:1", "clk:in:1", "Q:out:1", "CLK0:out:1", "cnt:out:26", "n:out:4"]);
    }

    /// Mixed sources: an ANSI module and a non-ANSI one in one file, a name that is a prefix of another, comments in the header, an ascending range.
    #[test]
    fn mixed_styles_in_one_file_and_whole_word_module_names() {
        let t = "module top2(input a, output [0:3] y); endmodule\nmodule top(a, /* b, */ y, io);\n  input a; // input zz;\n  output [3:0] y;\n  inout io;\nendmodule\n";
        assert_eq!(sig(&parse_ports(t, "top")), vec!["a:in:1", "y:out:4", "io:inout:1"]);
        assert_eq!(sig(&parse_ports(t, "top2")), vec!["a:in:1", "y:out:4@3a"]);
        assert!(parse_ports(t, "to").is_empty());
        assert!(parse_ports("module tb; initial $finish; endmodule", "tb").is_empty());
        // a name the body does not declare stays a one-bit input (as before)
        assert_eq!(sig(&parse_ports("module u(p); endmodule", "u")), vec!["p:in:1"]);
    }

    #[test]
    fn constant_expressions() {
        let p = vec![("W".to_string(), 8i64)];
        for (e, v) in [("W-1", Some(7)), ("2*W-1", Some(15)), ("(W+2)/2", Some(5)), ("4'd10", Some(10)), ("'hF", Some(15)), ("8'b1010", Some(10)), ("$clog2(W)", Some(3)), ("-1", Some(-1)), ("X", None), ("W**2", None), ("W/0", None)] {
            assert_eq!(eval_expr(e, &p), v, "{e}");
        }
    }

    /// S24: a testbench written in a design file is found by its content, never chosen as the top, and does not hide the real top.
    #[test]
    fn testbench_found_by_content() {
        let doc = |n: &str, t: &str| Doc { name: n.into(), path: PathBuf::from(n), lang: Lang::Verilog, kind: Kind::Design, text: t.into(), saved: t.into() };
        let d = doc("new_1.v", "module and2(input a, b, output y); assign y = a & b; endmodule\nmodule check; reg a, b; wire y; and2 u(.a(a), .b(b), .y(y)); initial begin a = 0; b = 0; #10 $finish; end endmodule\n");
        assert_eq!(testbench_modules(&[&d]), vec!["check"]);
        assert_eq!(guess_top(std::slice::from_ref(&d)), "and2");
        // a portless module that another module instantiates is not a testbench; one with ports is not either
        let e = doc("x.v", "module leaf; initial $display(\"x\"); endmodule\nmodule user(input c); leaf l(); endmodule\n");
        assert!(testbench_modules(&[&e]).is_empty());
        // a name that starts with tb comes first
        let f = doc("y.v", "module zcheck; initial $finish; endmodule\nmodule tb_y; initial #5; endmodule\n");
        assert_eq!(testbench_modules(&[&f]), vec!["tb_y", "zcheck"]);
    }

    /// S21: a folder with a project file and no source yet is an (empty) project; a folder without one is not.
    #[test]
    fn empty_project_loads_only_with_its_project_file() {
        let d = crate::fsx::temp_dir().join(format!("similera-empty-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        assert!(Project::load(&d).is_err());
        crate::fsx::write(d.join("similera.proj"), "format=1\nname=e\ntop=\npart=xc7a100tcsg324-1\n").unwrap();
        let p = Project::load(&d).unwrap();
        assert!(p.docs.is_empty() && p.top.is_empty() && p.top_ports().is_empty());
        let _ = crate::fsx::remove_dir_all(&d);
    }
}
#[cfg(test)]
mod tests_compile_order {
    use super::*;
    fn dir(tag: &str) -> std::path::PathBuf { let d = crate::fsx::temp_dir().join(format!("similera-order-{tag}-{}", std::process::id())); let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap(); d }
    fn put(d: &std::path::Path, n: &str, t: &str) -> String { let p = d.join(n); crate::fsx::write(&p, t).unwrap(); p.to_string_lossy().to_string() }
    fn names(v: &[String]) -> Vec<String> { v.iter().map(|p| std::path::Path::new(p).file_name().unwrap().to_string_lossy().to_string()).collect() }

    #[test]
    fn package_after_its_testbench_moves_first() {
        // the book's appd_decode case: tb_ file imports a package declared in a file that sorts after it
        let d = dir("a");
        let tb = put(&d, "tb_sap1_appd.sv", "module tb_sap1_appd; import sap1_appd_pkg::*; initial $finish; endmodule\n");
        let dut = put(&d, "sap1_appd.sv", "module sap1_appd; endmodule\n");
        let pkg = put(&d, "sap1_appd_expected.sv", "// package helper\npackage sap1_appd_pkg;\n  localparam int N = 4;\nendpackage\n");
        assert_eq!(names(&compile_order(vec![tb, dut, pkg])), vec!["sap1_appd_expected.sv", "tb_sap1_appd.sv", "sap1_appd.sv"]);
    }

    #[test]
    fn packages_in_import_order_and_no_package_keeps_order() {
        let d = dir("b");
        let b = put(&d, "b_pkg.sv", "package b_pkg; import a_pkg::*; endpackage\n");
        let a = put(&d, "a_pkg.sv", "package a_pkg; endpackage\n");
        let m = put(&d, "m.sv", "module m; endmodule\n");
        assert_eq!(names(&compile_order(vec![m.clone(), b, a])), vec!["a_pkg.sv", "b_pkg.sv", "m.sv"]);
        let n = put(&d, "n.sv", "module n; // package not_really;\nendmodule\n");
        assert_eq!(names(&compile_order(vec![n.clone(), m.clone()])), vec!["n.sv", "m.sv"]);
    }

    #[test]
    fn scoped_use_without_import_and_cycles() {
        let d = dir("c");
        let user = put(&d, "user_pkg.sv", "package user_pkg; localparam int X = base_pkg::W; endpackage\n");
        let base = put(&d, "base_pkg.sv", "package base_pkg; localparam int W = 8; endpackage\n");
        assert_eq!(names(&compile_order(vec![user, base])), vec!["base_pkg.sv", "user_pkg.sv"]);
        let x = put(&d, "x.sv", "package x; import y::*; endpackage\n");
        let y = put(&d, "y.sv", "package y; import x::*; endpackage\n");
        assert_eq!(names(&compile_order(vec![x, y])), vec!["x.sv", "y.sv"]);
    }
}

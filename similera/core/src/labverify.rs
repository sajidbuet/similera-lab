// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// `similera-cli lab verify` (report 76 fix j, author 2026-12-13): the TA's check of submitted zips. For each zip (or unzipped folder) it
// recomputes the submission code from the zip's own files with the lab file the submission names and with the published lab file, compares
// it with the codes the TAs recorded at the board demo (a CSV, e.g. the Microsoft Forms responses saved as CSV, report 76 section 10, route
// b1), checks the student id against the zip name, SUBMISSION.txt and the roster, and flags submissions whose files are identical to
// another student's. It writes one CSV line per submission. Marks never come from here: a mismatch is a flag for a person (N-02 P7).
use crate::fsx::PathExt as _;
use crate::lab;
use crate::labkey::SessionKey;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A submission read from a zip or a folder: its files (paths inside the project folder) and where it came from.
pub struct Sub { pub from: PathBuf, pub entries: Vec<(String, Vec<u8>)> }

/// Reads a submission zip (entries under one project folder, as Archive Project writes them) or an unzipped project folder.
pub fn read_sub(p: &Path) -> Result<Sub, String> {
    if p.fs_is_dir() { return Ok(Sub { from: p.to_path_buf(), entries: crate::archive::read_selected(p, crate::archive::Opts { with_runs: false }, None)?.0 }); }
    let src = crate::datapack::Source::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut entries = vec![];
    for e in &src.entries {
        let Some((_, rel)) = e.path.split_once('/') else { continue };
        if rel.is_empty() || rel.ends_with('/') { continue; }
        crate::datapack::check_rel_path(rel).map_err(|x| format!("{}: entry {rel}: {x}", p.display()))?;
        let mut d = vec![];
        src.read(e, None, &mut |b| { d.extend_from_slice(b); Ok(()) }).map_err(|x| format!("{}: {rel}: {x}", p.display()))?;
        entries.push((rel.to_string(), d));
    }
    Ok(Sub { from: p.to_path_buf(), entries })
}

impl Sub {
    fn file(&self, name: &str) -> Option<&[u8]> { self.entries.iter().find(|(r, _)| r.eq_ignore_ascii_case(name)).map(|(_, d)| d.as_slice()) }
    fn summary_line(&self, key: &str) -> Option<String> {
        let t = String::from_utf8_lossy(self.file(lab::SUBMISSION_TXT)?).to_string();
        t.lines().find_map(|l| l.strip_prefix(key).map(|s| s.trim().to_string()))
    }
    /// The lab file the submission names in SUBMISSION.txt, else its first `.simlab`, else the built-in Lab 1: (name, bytes).
    fn lab_file(&self) -> (String, Vec<u8>) {
        if let Some(n) = self.summary_line("lab file: ") { if let Some(d) = self.file(&n) { return (n, d.to_vec()); } }
        let mut labs: Vec<&(String, Vec<u8>)> = self.entries.iter().filter(|(r, _)| r.to_ascii_lowercase().ends_with(".simlab") && !r.contains('/')).collect();
        labs.sort_by(|a, b| a.0.cmp(&b.0));
        labs.first().map(|(r, d)| (r.clone(), d.clone())).unwrap_or(("built-in Lab 1".into(), lab::LAB1.as_bytes().to_vec()))
    }
}

/// A minimal CSV reader for the files TAs export (Microsoft Forms and Excel "CSV UTF-8"): a byte-order mark, quoted fields with commas,
/// doubled quotes and line breaks; `;` as the separator when the header has more `;` than `,` (some locales).
pub fn read_csv(text: &str) -> Vec<Vec<String>> {
    let t = text.trim_start_matches('\u{feff}');
    let head = t.lines().next().unwrap_or("");
    let sep = if head.matches(';').count() > head.matches(',').count() { ';' } else { ',' };
    let (mut rows, mut row, mut cell, mut q) = (vec![], vec![], String::new(), false);
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        if q {
            if c == '"' { if it.peek() == Some(&'"') { cell.push('"'); it.next(); } else { q = false; } } else { cell.push(c); }
        } else if c == '"' { q = true; }
        else if c == sep { row.push(std::mem::take(&mut cell)); }
        else if c == '\n' { row.push(std::mem::take(&mut cell)); rows.push(std::mem::take(&mut row)); }
        else if c != '\r' { cell.push(c); }
    }
    if !cell.is_empty() || !row.is_empty() { row.push(cell); rows.push(row); }
    rows.into_iter().filter(|r| r.iter().any(|c| !c.trim().is_empty())).collect()
}

/// One recorded code: the student, the lab, the code as typed or scanned (`code`, normalised when its check character is right), the time
/// and who recorded it, as far as the file has them.
#[derive(Clone, Debug, PartialEq)]
/// `section`: the lab section the student chose (author 2026-12-13: students fill in the form themselves, with the code and their section).
pub struct Signoff { pub student: String, pub lab: String, pub code: Option<String>, pub raw: String, pub time: String, pub by: String, pub section: String }

/// The sign-off rows of a CSV whose header names the columns (case ignored): one containing "student", one containing "code", optionally
/// "lab", a time ("completion time", "time") and who ("email", "name"); a code written as a whole pre-filled link is also understood.
pub fn signoff_rows(text: &str) -> Result<Vec<Signoff>, String> { signoff_from_rows(&read_csv(text)) }
/// The same for rows already read (`read_table`: CSV or the Excel file Microsoft Forms exports).
pub fn signoff_from_rows(rows: &[Vec<String>]) -> Result<Vec<Signoff>, String> {
    let Some(h) = rows.first() else { return Ok(vec![]) };
    let lower: Vec<String> = h.iter().map(|c| c.trim().to_ascii_lowercase()).collect();
    let col = |keys: &[&str]| lower.iter().position(|c| keys.iter().any(|k| c.contains(k)));
    // the student: a column named "Student ...", else the responder's e-mail whose local part is the student id (BUET Office 365:
    // 2006001@eee.buet.ac.bd is student 2006001; author 2026-12-13)
    let s = col(&["student"]);
    let mail = col(&["email", "e-mail"]);
    if s.is_none() && mail.is_none() { return Err("the sign-off file has no column whose name contains \"student\" or \"email\"".into()); }
    let c = col(&["code"]).ok_or("the sign-off file has no column whose name contains \"code\"")?;
    // the lab id: a column named exactly "Lab" (or "Lab id"); "Lab section" is the section, not the lab
    let l = lower.iter().position(|c| c == "lab" || c == "lab id" || c == "lab name");
    let sec = col(&["section"]);
    let (t, b) = (col(&["completion time"]).or(col(&["time"])), col(&["name"]).or(mail));
    let get = |r: &Vec<String>, i: Option<usize>| i.and_then(|i| r.get(i)).map_or(String::new(), |v| v.trim().to_string());
    Ok(rows[1..].iter().map(|r| {
        let raw = get(r, Some(c));
        let typed = get(r, s);
        let from_mail = get(r, mail).split('@').next().and_then(lab::student_norm);
        let student = if typed.is_empty() { from_mail.unwrap_or_default() } else { lab::student_norm(&typed).unwrap_or(typed) };
        Signoff { student, lab: get(r, l), code: lab::code_norm(&raw), raw, time: get(r, t), by: get(r, b), section: get(r, sec) }
    }).collect())
}

/// The student ids of a roster CSV: the column whose name contains "student" or "id", else the first column.
pub fn roster(text: &str) -> Vec<String> { roster_from_rows(&read_csv(text)) }
/// The same for rows already read.
pub fn roster_from_rows(rows: &[Vec<String>]) -> Vec<String> {
    let Some(h) = rows.first() else { return vec![] };
    let i = h.iter().position(|c| { let c = c.to_ascii_lowercase(); c.contains("student") || c == "id" || c.ends_with(" id") }).unwrap_or(0);
    rows[1..].iter().filter_map(|r| r.get(i)).filter_map(|v| lab::student_norm(v)).collect()
}

// ---- tables: CSV, or the .xlsx workbook Microsoft Forms exports (author 2026-12-13: TAs should not have to re-save the responses as CSV)

/// The rows of a table file: `.xlsx` (the first worksheet) or text CSV.
pub fn read_table(p: &Path) -> Result<Vec<Vec<String>>, String> {
    if p.extension().map_or(false, |e| e.eq_ignore_ascii_case("xlsx")) { return read_xlsx(p); }
    crate::fsx::read_to_string(p).map(|t| read_csv(&t)).map_err(|e| format!("cannot read {}: {e}", p.display()))
}
fn xml_unescape(s: &str) -> String {
    let mut o = String::new(); let mut r = s;
    while let Some(i) = r.find('&') {
        o.push_str(&r[..i]); r = &r[i..];
        let Some(j) = r.find(';') else { break };
        let e = &r[1..j];
        match e { "amp" => o.push('&'), "lt" => o.push('<'), "gt" => o.push('>'), "quot" => o.push('"'), "apos" => o.push('\''),
            _ if e.starts_with("#x") => { if let Some(c) = u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32) { o.push(c) } }
            _ if e.starts_with('#') => { if let Some(c) = e[1..].parse::<u32>().ok().and_then(char::from_u32) { o.push(c) } }
            _ => o.push_str(&r[..=j]) }
        r = &r[j + 1..];
    }
    o.push_str(r); o
}
/// The texts of the elements `<tag ...>text</tag>` in order (no nesting of the same tag).
fn elements<'a>(x: &'a str, tag: &str) -> Vec<(&'a str, &'a str)> {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut v = vec![]; let mut r = x;
    while let Some(i) = r.find(&open) {
        let after = &r[i + open.len()..];
        if !after.starts_with(|c: char| c == '>' || c == ' ' || c == '/') { r = after; continue; }
        let Some(gt) = after.find('>') else { break };
        let attrs = &after[..gt];
        if attrs.ends_with('/') { v.push((attrs, "")); r = &after[gt + 1..]; continue; }
        let body = &after[gt + 1..];
        let Some(end) = body.find(&close) else { break };
        v.push((attrs, &body[..end])); r = &body[end + close.len()..];
    }
    v
}
fn attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let k = format!(" {name}=\""); let i = attrs.find(&k)? + k.len(); let j = attrs[i..].find('"')?; Some(&attrs[i..i + j])
}
/// The first worksheet of an .xlsx workbook as rows of cell texts (shared strings, inline strings and plain values; empty cells keep their
/// column).
pub fn read_xlsx(p: &Path) -> Result<Vec<Vec<String>>, String> {
    let src = crate::datapack::Source::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let get = |name: &str| -> Option<String> {
        let e = src.entries.iter().find(|e| e.path.eq_ignore_ascii_case(name))?;
        let mut d = vec![]; src.read(e, None, &mut |b| { d.extend_from_slice(b); Ok(()) }).ok()?;
        Some(String::from_utf8_lossy(&d).to_string())
    };
    let shared: Vec<String> = get("xl/sharedStrings.xml").map(|x| elements(&x, "si").into_iter().map(|(_, b)| elements(b, "t").iter().map(|(_, t)| xml_unescape(t)).collect::<String>()).collect()).unwrap_or_default();
    let mut sheets: Vec<String> = src.entries.iter().map(|e| e.path.clone()).filter(|n| n.to_ascii_lowercase().starts_with("xl/worksheets/sheet") && n.ends_with(".xml")).collect();
    sheets.sort_by_key(|n| n.trim_start_matches("xl/worksheets/sheet").trim_end_matches(".xml").parse::<u32>().unwrap_or(u32::MAX));
    let sheet = sheets.first().and_then(|n| get(n)).ok_or_else(|| format!("{}: no worksheet", p.display()))?;
    let mut rows = vec![];
    for (_, row) in elements(&sheet, "row") {
        let mut r: Vec<String> = vec![];
        for (a, body) in elements(row, "c") {
            let col = attr(a, "r").map(|c| c.chars().take_while(|x| x.is_ascii_alphabetic()).fold(0usize, |n, x| n * 26 + (x.to_ascii_uppercase() as usize - 64)) - 1).unwrap_or(r.len());
            let v = elements(body, "v").first().map(|(_, t)| xml_unescape(t)).unwrap_or_default();
            let text = match attr(a, "t") {
                Some("s") => v.parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                Some("inlineStr") => elements(body, "t").iter().map(|(_, t)| xml_unescape(t)).collect(),
                _ => v,
            };
            while r.len() < col { r.push(String::new()); }
            if r.len() == col { r.push(text); } else { r[col] = text; }
        }
        rows.push(r);
    }
    Ok(rows.into_iter().filter(|r| r.iter().any(|c| !c.trim().is_empty())).collect())
}

/// The inputs of a check of many submissions (the command line and the TA's window).
#[derive(Default)]
/// `keys`: the TA session keys of the sessions checked (author 2026-12-16; kept in memory only).
pub struct Inputs { pub zips: Vec<PathBuf>, pub published: Option<String>, pub roster: Vec<String>, pub signoff: Option<Vec<Signoff>>, pub base: std::collections::BTreeSet<u64>, pub threshold: f64, pub keys: Vec<SessionKey> }
/// The submissions named by paths: a folder that is not a project folder stands for the `.zip` files in it.
pub fn expand_inputs(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = vec![];
    for p in paths {
        if p.fs_is_dir() && !p.join("similera.proj").fs_is_file() {
            let mut z: Vec<PathBuf> = crate::fsx::read_dir(p).map(|rd| rd.flatten().map(|e| e.path()).filter(|q| q.extension().map_or(false, |e| e.eq_ignore_ascii_case("zip"))).collect()).unwrap_or_default();
            z.sort(); out.extend(z);
        } else { out.push(p.clone()); }
    }
    out
}
/// Checks every submission, then the identical-files and similarity flags across them.
pub fn verify_all(inp: &Inputs) -> Vec<Verdict> {
    let mut out: Vec<Verdict> = vec![];
    let mut prints = vec![];
    for p in &inp.zips {
        match read_sub(p) {
            Ok(s) => { out.push(verify_keyed(&s, inp.published.as_deref(), &inp.roster, inp.signoff.as_deref(), &inp.keys)); prints.push(design_prints(&s.entries)); }
            Err(e) => { out.push(Verdict { from: p.display().to_string(), flags: vec![format!("unreadable({e})")], ..Verdict::default() }); prints.push(Default::default()); }
        }
    }
    flag_copies(&mut out);
    flag_similar(&mut out, &prints, &inp.base, inp.threshold);
    out
}
/// The results as CSV text.
pub fn results_csv(vs: &[Verdict]) -> String { std::iter::once(CSV_HEAD.to_string()).chain(vs.iter().map(Verdict::csv)).collect::<Vec<_>>().join("\n") + "\n" }

/// The result for one submission.
#[derive(Clone, Debug, Default)]
pub struct Verdict {
    pub from: String, pub student: String, pub lab: String, pub code: String, pub code_published: String, pub recorded: Vec<String>,
    pub fingerprint: String, pub flags: Vec<String>, /** the student's variant (`name=value; ...`), for the marking testbench's plusargs */ pub variant: String,
    /** the lab section(s) the student chose in the form */ pub section: String,
    /** the TA session key of the code (its label and key id, never the key), "unkeyed", or empty when not known */ pub key: String,
}
impl Verdict {
    pub fn ok(&self) -> bool { self.flags.is_empty() }
    pub fn csv(&self) -> String {
        let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
        [self.from.as_str(), &self.student, &self.lab, &self.variant, &self.code, &self.code_published, &self.recorded.join(" "), if self.ok() { "ok" } else { "check" }, &self.flags.join(" "), &self.section, &self.key].iter().map(|s| q(s)).collect::<Vec<_>>().join(",")
    }
}
pub const CSV_HEAD: &str = "submission,student,lab,variant,code_from_zip,code_with_published_lab,codes_recorded,result,flags,section,key";

/// Checks one submission. `published`: the SHA-256 of the published lab file (`lab::lab_file_hash`); `roster`: the class list (empty:
/// not checked); `signoff`: the recorded codes (None: not checked).
pub fn verify(sub: &Sub, published: Option<&str>, roster: &[String], signoff: Option<&[Signoff]>) -> Verdict { verify_keyed(sub, published, roster, signoff, &[]) }

/// `verify` with the TA session keys of the session (author 2026-12-16, option 1). A recorded code that is the HMAC of one of the keys is
/// accepted and the key is named (`Verdict::key`); one that matches only the unkeyed code is accepted with the flag `unkeyed` (raised only
/// when keys are given, so a check without keys reads as before); neither is `code_mismatch`. The edition rules (DEC-120) apply to keyed
/// and unkeyed codes alike. A SUBMISSION.txt naming a key id that none of the given keys has adds `key_not_loaded(<id>)`.
pub fn verify_keyed(sub: &Sub, published: Option<&str>, roster: &[String], signoff: Option<&[Signoff]>, keys: &[SessionKey]) -> Verdict {
    let mut v = Verdict { from: sub.from.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string()), ..Verdict::default() };
    let (lab_name, lab_bytes) = sub.lab_file();
    let lab_hash = lab::lab_file_hash(&lab_bytes);
    let lab = match lab::parse(&String::from_utf8_lossy(&lab_bytes)) { Ok(l) => l, Err(e) => { v.flags.push(format!("lab_unreadable({})", e.id)); return v; } };
    v.lab = lab.id.clone();
    // the student id: SUBMISSION.txt, the student file, the zip's name: all must agree
    let from_summary = sub.summary_line("student: ").and_then(|s| lab::student_norm(&s));
    let from_file = sub.file(lab::STUDENT_FILE).and_then(|d| lab::student_norm(&String::from_utf8_lossy(d)));
    let from_name = v.from.strip_suffix(".zip").and_then(|n| n.strip_suffix(&format!("-{}", lab.id))).and_then(lab::student_norm);
    let ids: Vec<&String> = [&from_summary, &from_file, &from_name].into_iter().flatten().collect();
    v.student = ids.first().map_or(String::new(), |s| s.to_string());
    if v.student.is_empty() { v.flags.push("no_student_id".into()); return v; }
    if ids.iter().any(|s| **s != v.student) { v.flags.push(format!("id_mismatch({})", ids.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("/"))); }
    // a team lab's id is the members joined by +: each must be on the roster
    let missing: Vec<&str> = v.student.split('+').filter(|m| !roster.is_empty() && !roster.iter().any(|r| r == m)).collect();
    if !missing.is_empty() { v.flags.push(format!("not_in_roster({})", missing.join("/"))); }
    if sub.file(lab::SUBMISSION_TXT).is_none() { v.flags.push("no_SUBMISSION.txt".into()); }
    // per-student variant: recomputed from the id; a different one in SUBMISSION.txt means the lab was done for other ids
    if !lab.variants.is_empty() {
        v.variant = lab::variant_line(&lab::variant_of(&lab, &v.student));
        if let Some(got) = sub.summary_line("variant: ") { if got != v.variant { v.flags.push(format!("variant_mismatch({got})")); } }
    }
    // the lab's own file checks (port, pin, testbench connection) with the student's variant, on the submitted files: a project copied from a
    // student with another variant fails the pin (report 76 section 11)
    let applied = lab::with_variant(&lab, &lab::variant_of(&lab, &v.student));
    let text = |n: &str| sub.file(n).map(|d| String::from_utf8_lossy(d).to_string()).unwrap_or_default();
    let xdc: String = sub.entries.iter().filter(|(r, _)| r.to_ascii_lowercase().ends_with(".xdc") && !r.contains('/')).map(|(_, d)| String::from_utf8_lossy(d).to_string()).collect::<Vec<_>>().join("\n");
    for s in applied.steps() {
        for c in &s.check {
            let ok = match c {
                lab::Check::Pin { port, pin, iostandard } => lab::xdc_has_pin(&xdc, port, pin, iostandard.as_deref()),
                lab::Check::Port { file, module, name, dir, width } => crate::project::parse_ports(&text(file), module).iter().any(|x| {
                    let d = if x.inout { "inout" } else if x.input { "input" } else { "output" };
                    &x.name == name && d == dir && width.map_or(true, |w| w == x.width)
                }),
                lab::Check::TbConnects { file, port } => lab::tb_connects(&text(file), port),
                _ => true,
            };
            if !ok { v.flags.push(format!("check_failed({}:{})", applied.label(s), lab::hint(c))); }
        }
    }
    // file access a marking run must not allow (probe P-b): at most five flags, the rest counted
    let hits = scan(&sub.entries);
    v.flags.extend(hits.iter().take(5).map(hit_flag));
    if hits.len() > 5 { v.flags.push(format!("file_access(+{}_more)", hits.len() - 5)); }
    let fp = lab::design_fingerprint(&lab::entry_hashes(&sub.entries));
    v.fingerprint = fp.clone();
    // DEC-120: the edition named in SUBMISSION.txt (a file from before the lab edition has none: the full edition); the codes are those of
    // that edition, and the other edition's codes are kept to see which one the TA recorded at the demo
    let edition = if sub.summary_line("edition: ").as_deref() == Some("lab") { "lab" } else { "full" };
    let other = if edition == "lab" { "full" } else { "lab" };
    let needs_lab = lab.edition.as_deref() == Some("lab");
    if needs_lab && edition != "lab" { v.flags.push("full_edition".into()); }
    // the session key SUBMISSION.txt names by its key id ("key_id: ABCD ..."; "none" or no line: unkeyed); shown codes use it
    let named_id = sub.summary_line("key_id: ").and_then(|s| s.split_whitespace().next().map(str::to_string)).filter(|s| s != "none");
    let shown_key = named_id.as_deref().and_then(|id| keys.iter().find(|k| k.id() == id));
    if let (Some(id), None) = (&named_id, shown_key) { v.flags.push(format!("key_not_loaded({id})")); }
    let student = v.student.clone();
    let code_of = |k: Option<&SessionKey>, h: &str, ed: &str| lab::submission_code_keyed(k, &student, &lab.id, h, &fp, ed);
    v.code = code_of(shown_key, &lab_hash, edition);
    if let Some(ph) = published {
        v.code_published = code_of(shown_key, ph, edition);
        if ph != lab_hash { v.flags.push(format!("lab_modified({lab_name})")); }
    }
    v.key = match shown_key { Some(k) => k.name(), None if named_id.is_none() && !keys.is_empty() => "unkeyed".into(), None => String::new() };
    if let Some(rows) = signoff {
        let mine: Vec<&Signoff> = rows.iter().filter(|r| r.student == v.student && (r.lab.is_empty() || r.lab.eq_ignore_ascii_case(&lab.id))).collect();
        v.recorded = mine.iter().map(|r| r.code.clone().unwrap_or_else(|| format!("{}(bad check character)", r.raw))).collect();
        v.recorded.dedup();
        let mut secs: Vec<&str> = mine.iter().map(|r| r.section.as_str()).filter(|s| !s.is_empty()).collect();
        secs.sort(); secs.dedup();
        v.section = secs.join(" ");
        // every code the design can have: each key (then no key), the submitted and the published lab file, this edition and the other
        let hashes: Vec<&str> = std::iter::once(lab_hash.as_str()).chain(published).collect();
        let mut cands: Vec<(String, Option<&SessionKey>, bool)> = vec![];
        for k in keys.iter().map(Some).chain(std::iter::once(None)) {
            for h in &hashes { for (ed, same) in [(edition, true), (other, false)] { cands.push((code_of(k, h, ed), k, same)); } }
        }
        let recorded: Vec<&str> = mine.iter().filter_map(|r| r.code.as_deref()).collect();
        let hit = |keyed: bool, same: bool| -> Option<Option<&SessionKey>> {
            recorded.iter().find_map(|c| cands.iter().find(|(x, k, s)| k.is_some() == keyed && *s == same && crate::labkey::ct_eq(x, c)).map(|(_, k, _)| *k))
        };
        let edition_flags = |v: &mut Verdict| { v.flags.push(format!("edition_mismatch(recorded_{other})")); if other == "full" && needs_lab { v.flags.push("full_edition".into()); } };
        if mine.is_empty() { v.flags.push("no_signoff".into()); }
        else if let Some(Some(k)) = hit(true, true) {
            v.key = k.name();
            v.code = code_of(Some(k), &lab_hash, edition);
            if let Some(ph) = published { v.code_published = code_of(Some(k), ph, edition); }
        }
        // the recorded code is the other edition's: the design matches, but the program shown at the demo was not the one SUBMISSION.txt names
        else if let Some(Some(k)) = hit(true, false) { v.key = k.name(); edition_flags(&mut v); }
        else if hit(false, true).is_some() { if !keys.is_empty() { v.key = "unkeyed".into(); v.flags.push("unkeyed".into()); } }
        else if hit(false, false).is_some() { edition_flags(&mut v); if !keys.is_empty() { v.key = "unkeyed".into(); v.flags.push("unkeyed".into()); } }
        else { v.flags.push("code_mismatch".into()); }
        if recorded.iter().collect::<std::collections::BTreeSet<_>>().len() > 1 { v.flags.push("several_codes_recorded".into()); }
    }
    v
}

// ---- file-access scan (report 75 section 10.1, probe P-b, author 2026-12-13: built before the pilot). In the bundled vvp a submitted design
// cannot run programs or load plug-ins, but it can read and write any file the marker can and print lines that look like the marking
// testbench's. The scan finds those uses in the submitted Verilog so that a person looks at them before any marking run. It is a flag, not
// a mark: a testbench writing `wave.vcd` or a ROM read from `rom.hex` in the project are normal and not flagged.

/// One use found by the scan: the file, the line (from 1), what was found and why it matters.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit { pub file: String, pub line: usize, pub what: String, pub why: &'static str }

/// A path a submitted file may name: relative and staying inside the project folder (no drive, no leading `/` or `\`, no `..`).
pub fn path_stays_inside(p: &str) -> bool {
    let p = p.trim();
    !p.is_empty() && !p.starts_with(['/', '\\']) && !p.contains(':') && !p.split(['/', '\\']).any(|c| c == "..")
}

/// The text with comments blanked (line breaks kept, so line numbers stay right); strings are kept.
fn blank_comments(t: &str) -> Vec<char> {
    let mut c: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '"' { i += 1; while i < c.len() && c[i] != '"' && c[i] != '\n' { if c[i] == '\\' { i += 1; } i += 1; } i += 1; continue; }
        if c[i] == '/' && c.get(i + 1) == Some(&'/') { while i < c.len() && c[i] != '\n' { c[i] = ' '; i += 1; } continue; }
        if c[i] == '/' && c.get(i + 1) == Some(&'*') { while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) { if c[i] != '\n' { c[i] = ' '; } i += 1; } if i < c.len() { c[i] = ' '; } if i + 1 < c.len() { c[i + 1] = ' '; } i += 2; continue; }
        i += 1;
    }
    c
}

/// Scans one Verilog/SystemVerilog file. `design`: a design source (synthesised and used by the marking run) rather than the student's
/// own testbench (which the marking run replaces).
pub fn scan_text(file: &str, text: &str, design: bool) -> Vec<Hit> {
    const PATHS: &[&str] = &["$fopen", "$readmemh", "$readmemb", "$writememh", "$writememb", "$dumpfile"];
    const DESIGN_ONLY: &[&str] = &["$fopen", "$fgets", "$fgetc", "$fscanf", "$fread", "$ungetc", "$value$plusargs", "$test$plusargs"];
    const PRINTS: &[&str] = &["$display", "$displayb", "$displayh", "$displayo", "$write", "$strobe", "$monitor", "$fdisplay", "$fwrite"];
    let c = blank_comments(text);
    let mut out = vec![];
    let line_of = |i: usize| c[..i].iter().filter(|x| **x == '\n').count() + 1;
    // the first argument when it is a string literal: Some(Some(text)); not a literal: Some(None); no argument list: None
    let first_arg = |mut j: usize| -> Option<Option<String>> {
        while j < c.len() && c[j].is_whitespace() { j += 1; }
        if c.get(j) != Some(&'(') { return None; }
        j += 1; while j < c.len() && c[j].is_whitespace() { j += 1; }
        if c.get(j) != Some(&'"') { return Some(None); }
        let s = j + 1; let mut e = s; while e < c.len() && c[e] != '"' && c[e] != '\n' { if c[e] == '\\' { e += 1; } e += 1; }
        Some(Some(c[s..e.min(c.len())].iter().collect()))
    };
    let mut i = 0;
    while i < c.len() {
        if c[i] == '"' { i += 1; while i < c.len() && c[i] != '"' && c[i] != '\n' { if c[i] == '\\' { i += 1; } i += 1; } i += 1; continue; }
        if c[i] == '`' {
            let s = i; i += 1; while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1; }
            let w: String = c[s..i].iter().collect();
            if w == "`include" {
                let mut j = i; while j < c.len() && (c[j] == ' ' || c[j] == '\t') { j += 1; }
                let name: String = if c.get(j) == Some(&'"') { c[j + 1..].iter().take_while(|x| **x != '"' && **x != '\n').collect() } else { String::new() };
                if !path_stays_inside(&name) { out.push(Hit { file: file.into(), line: line_of(s), what: format!("`include \"{name}\""), why: "includes a file outside the project" }); }
            }
            continue;
        }
        if c[i] != '$' { i += 1; continue; }
        let s = i; i += 1; while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') { i += 1; }
        let w: String = c[s..i].iter().collect();
        let line = line_of(s);
        if w == "$system" { out.push(Hit { file: file.into(), line, what: w.clone(), why: "runs a program (refused by the bundled simulator)" }); continue; }
        if design && DESIGN_ONLY.contains(&w.as_str()) { out.push(Hit { file: file.into(), line, what: w.clone(), why: "file or command-line access in a design file" }); continue; }
        if PATHS.contains(&w.as_str()) {
            match first_arg(i) {
                Some(Some(p)) if !path_stays_inside(&p) => out.push(Hit { file: file.into(), line, what: format!("{w}(\"{p}\")"), why: "names a file outside the project" }),
                Some(None) => out.push(Hit { file: file.into(), line, what: format!("{w}(<computed name>)"), why: "a file name made while running: where it points cannot be checked" }),
                _ => {}
            }
            continue;
        }
        if design && PRINTS.contains(&w.as_str()) {
            if let Some(Some(f)) = first_arg(i) { if f.contains("CHECK") { out.push(Hit { file: file.into(), line, what: format!("{w}(\"{f}\")"), why: "prints a CHECK line like the marking testbench's" }); } }
        }
    }
    out
}

/// Scans every Verilog/SystemVerilog file of a submission (paths inside the project folder; the project's rule tells design files from
/// testbenches: `tb_*`, `*_tb`).
pub fn scan(entries: &[(String, Vec<u8>)]) -> Vec<Hit> {
    let mut out = vec![];
    for (r, d) in entries {
        let n = r.rsplit('/').next().unwrap_or(r);
        let Some((crate::lang::Lang::Verilog, kind)) = crate::project::classify(n) else { continue };
        out.extend(scan_text(r, &String::from_utf8_lossy(d), kind == crate::project::Kind::Design));
    }
    out
}
/// A hit as a CSV flag word (no spaces).
pub fn hit_flag(h: &Hit) -> String { format!("file_access({}:{}:{})", h.file, h.line, h.what.replace(['"', ' '], "")) }

/// `similera-cli lab scan <zip|folder>...`: the scan's hits, one line each; exit 0 when none, 1 when any, 2 on a file error.
pub fn scan_cli(a: &[String]) -> i32 {
    let paths: Vec<PathBuf> = a.iter().map(PathBuf::from).collect();
    let subs = expand_inputs(&paths);
    if subs.is_empty() { eprintln!("usage: similera-cli lab scan <submission zip | project folder | folder of zips>..."); return 2; }
    let mut any = false;
    for p in &subs {
        match read_sub(p) {
            Ok(s) => { let h = scan(&s.entries); any |= !h.is_empty(); for x in &h { println!("{}: {}:{}: {} ({})", p.display(), x.file, x.line, x.what, x.why); } if h.is_empty() { println!("{}: no file access found", p.display()); } }
            Err(e) => { eprintln!("Error: {e}"); return 2; }
        }
    }
    if any { 1 } else { 0 }
}

// ---- similarity (author 2026-12-13: students may share a zip with friends and change names or layout): the design files' tokens with
// names and numbers replaced by placeholders and comments dropped, cut into k-grams, hashed and winnowed (k-gram winnowing;
// its published source was not read for this code); two submissions are compared by the share of the smaller one's fingerprints found in the other.
const KW: &[&str] = &["module", "endmodule", "input", "output", "inout", "wire", "reg", "logic", "assign", "always", "always_ff", "always_comb", "always_latch",
    "begin", "end", "if", "else", "case", "casez", "casex", "endcase", "default", "for", "while", "posedge", "negedge", "or", "and", "not", "parameter",
    "localparam", "integer", "genvar", "generate", "endgenerate", "function", "endfunction", "task", "endtask", "initial", "signed", "unsigned", "typedef",
    "enum", "struct", "packed", "bit", "int", "int unsigned"];
/// The tokens of Verilog text: keywords kept, other names `I`, numbers `N`, strings `S`, comments dropped, other characters one by one.
pub fn tokens(t: &str) -> Vec<String> {
    let c: Vec<char> = t.chars().collect();
    let (mut v, mut i) = (vec![], 0);
    while i < c.len() {
        let x = c[i];
        if x.is_whitespace() { i += 1; continue; }
        if x == '/' && c.get(i + 1) == Some(&'/') { while i < c.len() && c[i] != '\n' { i += 1; } continue; }
        if x == '/' && c.get(i + 1) == Some(&'*') { i += 2; while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') { i += 1; } i += 2; continue; }
        if x == '"' { i += 1; while i < c.len() && c[i] != '"' { if c[i] == '\\' { i += 1; } i += 1; } i += 1; v.push("S".into()); continue; }
        if x.is_ascii_digit() || (x == '\'' && c.get(i + 1).map_or(false, |n| n.is_ascii_alphanumeric())) {
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '\'' || c[i] == '_' || c[i] == '.' || c[i] == '?') { i += 1; }
            v.push("N".into()); continue;
        }
        if x.is_alphabetic() || x == '_' || x == '$' || x == '`' {
            let s = i; while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$' || c[i] == '`') { i += 1; }
            let w: String = c[s..i].iter().collect();
            v.push(if KW.contains(&w.as_str()) || w.starts_with('$') || w.starts_with('`') { w } else { "I".into() }); continue;
        }
        v.push(x.to_string()); i += 1;
    }
    v
}
fn fnv(s: &[String]) -> u64 { let mut h: u64 = 0xcbf29ce484222325; for t in s { for b in t.bytes().chain(std::iter::once(0)) { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } } h }
/// The winnowed fingerprints of a token list (k-grams of 8 tokens, windows of 4).
pub fn winnow(t: &[String]) -> std::collections::BTreeSet<u64> {
    const K: usize = 8; const W: usize = 4;
    let mut out = std::collections::BTreeSet::new();
    if t.len() < K { return out; }
    let h: Vec<u64> = t.windows(K).map(fnv).collect();
    if h.len() < W { out.extend(h.iter().min()); return out; }
    for w in h.windows(W) { if let Some(m) = w.iter().min() { out.insert(*m); } }
    out
}
/// The fingerprints of a submission's design files (Verilog and SystemVerilog; not testbenches, whose names start with `tb`).
pub fn design_prints(entries: &[(String, Vec<u8>)]) -> std::collections::BTreeSet<u64> {
    let mut all = vec![];
    for (r, d) in entries {
        let n = r.rsplit('/').next().unwrap_or(r).to_ascii_lowercase();
        if n.starts_with("tb") || ![".v", ".sv", ".vh", ".svh"].iter().any(|e| n.ends_with(e)) { continue; }
        all.extend(tokens(&String::from_utf8_lossy(d)));
        all.push(";;".into());
    }
    winnow(&all)
}
/// Flags pairs of submissions (not of one team) whose design fingerprints overlap by at least `threshold` of the smaller set, after removing
/// fingerprints of the starter files (`base`) and, with four or more submissions, those found in more than half of them. Sets with fewer
/// than 10 fingerprints are not compared.
pub fn flag_similar(vs: &mut [Verdict], prints: &[std::collections::BTreeSet<u64>], base: &std::collections::BTreeSet<u64>, threshold: f64) {
    if threshold <= 0.0 { return; }
    let n = prints.len();
    let mut count: HashMap<u64, usize> = HashMap::new();
    for p in prints { for h in p { *count.entry(*h).or_default() += 1; } }
    let common = |h: &u64| base.contains(h) || (n >= 4 && count.get(h).copied().unwrap_or(0) * 2 > n);
    let clean: Vec<std::collections::BTreeSet<u64>> = prints.iter().map(|p| p.iter().copied().filter(|h| !common(h)).collect()).collect();
    for i in 0..n { for j in i + 1..n {
        if vs[i].student.is_empty() || vs[i].student == vs[j].student || vs[i].lab != vs[j].lab { continue; }
        let (a, b) = (&clean[i], &clean[j]);
        let m = a.len().min(b.len());
        if m < 10 { continue; }
        let share = a.intersection(b).count() as f64 / m as f64;
        if share >= threshold {
            let pct = (share * 100.0).round();
            let (si, sj) = (vs[i].student.clone(), vs[j].student.clone());
            vs[i].flags.push(format!("similar_to({sj}:{pct}%)"));
            vs[j].flags.push(format!("similar_to({si}:{pct}%)"));
        }
    } }
}

/// Flags submissions whose files are identical (same fingerprint and lab) to another student's.
pub fn flag_copies(vs: &mut [Verdict]) {
    let mut by: HashMap<(String, String), Vec<String>> = HashMap::new();
    for v in vs.iter() { if !v.fingerprint.is_empty() { by.entry((v.lab.clone(), v.fingerprint.clone())).or_default().push(v.student.clone()); } }
    for v in vs.iter_mut() {
        if let Some(g) = by.get(&(v.lab.clone(), v.fingerprint.clone())) {
            let others: Vec<&String> = g.iter().filter(|s| **s != v.student).collect();
            if !others.is_empty() { v.flags.push(format!("same_files_as({})", others.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("/"))); }
        }
    }
}

/// Unpacks a submission (zip or folder) into a new folder under `parent` (paths checked) for a spot check: `<student>-<lab>-<time>`.
pub fn unpack_for_check(sub: &Sub, v: &Verdict, parent: &Path) -> Result<PathBuf, String> {
    let name: String = format!("{}-{}-{}", if v.student.is_empty() { "unknown" } else { &v.student }, if v.lab.is_empty() { "lab" } else { &v.lab }, crate::timeutil::now().id())
        .chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '+' { c } else { '_' }).collect();
    let dir = parent.join(name);
    for (r, d) in &sub.entries {
        crate::datapack::check_rel_path(r).map_err(|e| format!("entry {r}: {e}"))?;
        let p = dir.join(r);
        if let Some(q) = p.parent() { crate::fsx::create_dir_all(q).map_err(|e| format!("cannot create {}: {e}", q.display()))?; }
        crate::fsx::write(&p, d).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
    }
    if !dir.join("similera.proj").fs_is_file() { return Err("the submission has no similera.proj".into()); }
    Ok(dir)
}

/// `similera-cli lab spotcheck <zip|folder> [--bundle <dir>] [--published <lab.simlab>] [--out <folder>] [--program]` (report 76 Q4, author
/// 2026-12-13): the TA's spot check at the bench: the submission's code and flags (as `lab verify`), then the design built to a bitstream from
/// exactly the submitted files in a fresh folder, and with `--program` loaded into the board on the TA's PC (SRAM only), so the board runs
/// the submitted sources. Exit: the build's or the loader's exit code; 2 on a usage or file error.
pub fn spotcheck_cli(a: &[String]) -> i32 {
    let opt = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let Some(src) = a.first().filter(|x| !x.starts_with("--")) else { eprintln!("usage: similera-cli lab spotcheck <zip|folder> [--bundle <dir>] [--published <lab.simlab>] [--out <folder>] [--program]"); return 2 };
    let sub = match read_sub(Path::new(src)) { Ok(s) => s, Err(e) => { eprintln!("Error: {e}"); return 2 } };
    let published = match opt("--published") { Some(p) => match crate::fsx::read(&p) { Ok(b) => Some(lab::lab_file_hash(&b)), Err(e) => { eprintln!("Error: cannot read {p}: {e}"); return 2 } }, None => None };
    let v = verify(&sub, published.as_deref(), &[], None);
    println!("student: {}\nlab: {}{}\nsubmission code (from the zip): {}\nflags: {}", v.student, v.lab, if v.variant.is_empty() { String::new() } else { format!("\nvariant: {}", v.variant) }, v.code, if v.flags.is_empty() { "-".to_string() } else { v.flags.join(" ") });
    let parent = opt("--out").map(PathBuf::from).unwrap_or_else(|| crate::fsx::temp_dir().join("similera-spotcheck"));
    let dir = match unpack_for_check(&sub, &v, &parent) { Ok(d) => d, Err(e) => { eprintln!("Error: {e}"); return 2 } };
    println!("unpacked: {}", dir.display());
    let mut b = vec![dir.display().to_string(), "--to".into(), "bit".into()];
    if let Some(x) = opt("--bundle") { b.push("--bundle".into()); b.push(x); }
    let rc = crate::cli::cmd_flow(&b, true);
    if rc != 0 || !a.iter().any(|x| x == "--program") { return rc; }
    let top = crate::project::Project::load(&dir).map(|p| p.top).unwrap_or_default();
    let bit = dir.join("build").join(format!("{top}.bit"));
    let mut p = vec![bit.display().to_string(), "--project".into(), dir.display().to_string()];
    if let Some(x) = opt("--bundle") { p.push("--bundle".into()); p.push(x); }
    crate::cli::cmd_program(&p)
}

/// `similera-cli lab verify <zip|folder>... [--published <lab.simlab> | --lab-sha256 <hex>] [--roster <csv>] [--signoff <csv>] [--keys <file>] [--out <csv>]`:
/// a folder argument that is not a project folder is searched for `*.zip`. Exit 0 when every submission is ok, 1 when any has a flag, 2 on
/// a usage or file error.
pub fn cli(a: &[String]) -> i32 {
    let opt = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let flagged: Vec<usize> = ["--published", "--lab-sha256", "--roster", "--signoff", "--out", "--base", "--similarity", "--keys"].iter().filter_map(|k| a.iter().position(|x| x == *k)).flat_map(|i| [i, i + 1]).collect();
    let paths: Vec<PathBuf> = a.iter().enumerate().filter(|(i, _)| !flagged.contains(i)).map(|(_, x)| PathBuf::from(x)).collect();
    let mut inp = Inputs { zips: expand_inputs(&paths), threshold: opt("--similarity").and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.8), ..Inputs::default() };
    if inp.zips.is_empty() { eprintln!("usage: similera-cli lab verify <zip|folder>... [--published <lab.simlab> | --lab-sha256 <hex>] [--roster <csv|xlsx>] [--signoff <csv|xlsx>] [--base <starter zip|folder>] [--similarity <0..1, default 0.8; 0 off>] [--keys <TA session keys file>] [--out <csv>]"); return 2; }
    // the TA session keys (author 2026-12-16): one per line, optional label after whitespace, # comments; only key ids are printed
    if let Some(p) = opt("--keys") {
        match crate::fsx::read_to_string(&p).map_err(|e| format!("cannot read {p}: {e}")).and_then(|t| crate::labkey::parse_keys(&t).map_err(|e| format!("{p}: {e}"))) {
            Ok(k) if k.is_empty() => { eprintln!("Error: [LAB-020] {p}: no session key in the file"); return 2; }
            Ok(k) => { eprintln!("{} session key(s): {}", k.len(), k.iter().map(SessionKey::name).collect::<Vec<_>>().join(", ")); inp.keys = k; }
            Err(e) => { eprintln!("Error: {e}"); return 2; }
        }
    }
    inp.published = match (opt("--published"), opt("--lab-sha256")) {
        (Some(p), _) => match crate::fsx::read(&p) { Ok(b) => Some(lab::lab_file_hash(&b)), Err(e) => { eprintln!("Error: cannot read {p}: {e}"); return 2 } },
        (None, Some(h)) => Some(h.trim().to_ascii_lowercase()),
        _ => None,
    };
    if let Some(p) = opt("--roster") { match read_table(Path::new(&p)) { Ok(r) => inp.roster = roster_from_rows(&r), Err(e) => { eprintln!("Error: {e}"); return 2 } } }
    if let Some(p) = opt("--signoff") { match read_table(Path::new(&p)).and_then(|r| signoff_from_rows(&r)) { Ok(r) => inp.signoff = Some(r), Err(e) => { eprintln!("Error: {p}: {e}"); return 2 } } }
    if let Some(b) = opt("--base") { match read_sub(Path::new(&b)) { Ok(s) => inp.base = design_prints(&s.entries), Err(e) => { eprintln!("Error: --base {b}: {e}"); return 2 } } }
    let out = verify_all(&inp);
    let text = results_csv(&out);
    match opt("--out") { Some(f) => { if let Err(e) = crate::fsx::write(&f, &text) { eprintln!("Error: cannot write {f}: {e}"); return 2; } println!("{} submissions, {} to check: {f}", out.len(), out.iter().filter(|v| !v.ok()).count()); } None => print!("{text}") }
    if out.iter().all(Verdict::ok) { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flags other than the lab's own file checks (the test projects do not do part B of Lab 1).
    fn real(v: &Verdict) -> Vec<&String> { v.flags.iter().filter(|f| !f.starts_with("check_failed(")).collect() }
    fn tmp(name: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("similera-verify-{name}-{}", crate::plat::pid())); let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap(); d }
    fn project(base: &Path, name: &str) -> PathBuf {
        let d = base.join(name);
        crate::newproject::create(&crate::newproject::NewSpec::new(d.clone(), "led4")).unwrap();
        crate::fsx::write(d.join(lab::PROJECT_LAB), lab::LAB1).unwrap();
        d
    }
    fn submit(d: &Path, student: &str) -> (PathBuf, String) {
        let l = lab::parse(lab::LAB1).unwrap();
        let h = lab::lab_file_hash(lab::LAB1.as_bytes());
        let (z, _, code) = lab::make_submission(d, &lab::SubmissionInfo { student, lab: &l, lab_file: lab::PROJECT_LAB, lab_hash: &h, progress: &[], key: None }, true).unwrap();
        (z, code)
    }

    /// Similarity: renamed signals, new comments and another layout do not hide a copy; another design is not flagged; starter code is
    /// left out; one team is not compared with itself.
    #[test]
    fn similarity_survives_renaming() {
        let a = "module alu(input [3:0] a, b, input [1:0] op, output reg [3:0] y);\n  always @* begin\n    case (op)\n      2'd0: y = a + b;\n      2'd1: y = a - b;\n      2'd2: y = a & b;\n      default: y = a | b;\n    endcase\n  end\nendmodule\n";
        let b = "// my own ALU!\nmodule calc(input [3:0] x, z, input [1:0] sel, output reg [3:0] res);\n always @* begin case (sel) 2'd0: res = x + z; /* add */ 2'd1: res = x - z; 2'd2: res = x & z; default: res = x | z; endcase end\nendmodule";
        let c = "module cnt(input clk, rst, output reg [7:0] q);\n  always @(posedge clk) begin\n    if (rst) q <= 8'd0;\n    else if (q == 8'd200) q <= 8'd0;\n    else q <= q + 8'd1;\n  end\n  wire unused = ^q;\nendmodule\n";
        assert_eq!(tokens(a), tokens(b), "names, numbers' spelling, comments and layout do not change the tokens");
        let pr = |s: &str| design_prints(&[("d.v".to_string(), s.as_bytes().to_vec())]);
        let v = |s: &str| Verdict { student: s.into(), lab: "lab1".into(), ..Verdict::default() };
        let mut vs = vec![v("A"), v("B"), v("C")];
        flag_similar(&mut vs, &[pr(a), pr(b), pr(c)], &Default::default(), 0.8);
        assert!(vs[0].flags.iter().any(|f| f.starts_with("similar_to(B:")) && vs[2].flags.is_empty(), "{:?}", vs);
        let mut vs = vec![v("A"), v("B")];
        flag_similar(&mut vs, &[pr(a), pr(b)], &pr(a), 0.8);
        assert!(vs[0].flags.is_empty(), "the starter code is left out");
        let mut vs = vec![v("A+B"), v("A+B")];
        flag_similar(&mut vs, &[pr(a), pr(b)], &Default::default(), 0.8);
        assert!(vs[0].flags.is_empty(), "one team is not compared with itself");
        assert!(design_prints(&[("tb_alu.sv".to_string(), a.as_bytes().to_vec())]).is_empty(), "testbenches are left out");
    }

    /// Variants: lab verify recomputes the student's variant; a SUBMISSION.txt naming another one is flagged.
    #[test]
    fn variant_checked() {
        let lab_src = lab::LAB1.replacen("\"project\":", "\"variants\": { \"pin\": [\"J15\", \"L16\"] }, \"project\":", 1);
        let l = lab::parse(&lab_src).unwrap();
        let mine = lab::variant_line(&lab::variant_of(&l, "2006001"));
        let other = if mine == "pin=J15" { "pin=L16" } else { "pin=J15" };
        let mk = |var: &str| Sub { from: PathBuf::from("2006001-lab1.zip"), entries: vec![
            (lab::PROJECT_LAB.to_string(), lab_src.as_bytes().to_vec()),
            (lab::SUBMISSION_TXT.to_string(), format!("SIMILERA submission\nstudent: 2006001\nvariant: {var}\nlab file: {}\n", lab::PROJECT_LAB).into_bytes()),
            ("led4.v".to_string(), b"module led4; endmodule".to_vec())] };
        let ok = verify(&mk(&mine), None, &[], None);
        assert!(real(&ok).is_empty() && ok.variant == mine, "{:?}", ok);
        let bad = verify(&mk(other), None, &[], None);
        assert!(bad.flags.iter().any(|f| f.starts_with("variant_mismatch")), "{:?}", bad.flags);
    }

    /// The file-access scan (probe P-b): paths outside the project, computed names, design-file reads and plusargs, forged CHECK lines,
    /// `$system`, `include outside; comments ignored; the usual testbench and ROM uses not flagged.
    #[test]
    fn file_access_scan() {
        let tb = "module tb_x; integer f; reg [7:0] m [0:3];\ninitial begin $dumpfile(\"wave.vcd\"); $readmemh(\"mem/rom.hex\", m);\n f = $fopen(\"out.txt\",\"w\"); // $fopen(\"C:/x\")\n /* $readmemh(\"../a\") */ $display(\"CHECK in my own testbench\"); end endmodule\n";
        assert!(scan_text("tb_x.sv", tb, false).is_empty(), "{:?}", scan_text("tb_x.sv", tb, false));
        let bad_tb = "module tb_x; reg [7:0] m [0:3]; integer f;\ninitial begin\n $readmemh(\"../../tb_mark.sv\", m);\n f = $fopen(\"C:\\\\marks\\\\r.csv\",\"w\");\n $dumpfile(name);\n end endmodule\n`include \"/etc/x.vh\"\n";
        let h = scan_text("tb_x.sv", bad_tb, false);
        assert_eq!(h.iter().map(|x| (x.line, x.what.as_str())).collect::<Vec<_>>(), vec![(3, "$readmemh(\"../../tb_mark.sv\")"), (4, "$fopen(\"C:\\\\marks\\\\r.csv\")"), (5, "$dumpfile(<computed name>)"), (7, "`include \"/etc/x.vh\"")]);
        let design = "module top(input clk, output reg [3:0] led); reg [3:0] rom [0:15]; integer f, k;\ninitial $readmemh(\"rom.hex\", rom);\ninitial begin f = $fopen(\"tb_mark.sv\",\"r\"); if ($value$plusargs(\"key=%d\", k)) $display(\"CHECK B4 pass\"); r = $system(\"x\"); end\nendmodule\n";
        let h = scan_text("top.v", design, true);
        assert_eq!(h.iter().map(|x| x.what.as_str()).collect::<Vec<_>>(), vec!["$fopen", "$value$plusargs", "$display(\"CHECK B4 pass\")", "$system"]);
        assert!(h.iter().all(|x| x.line == 3));
        assert!(path_stays_inside("a/b.hex") && !path_stays_inside("..\\a") && !path_stays_inside("D:x") && !path_stays_inside("\\\\srv\\s") && !path_stays_inside(""));
        // in a submission: the project's rule picks design files; the flag word has no spaces
        let entries = vec![("top.v".to_string(), design.as_bytes().to_vec()), ("tb_x.sv".to_string(), tb.as_bytes().to_vec()), ("notes.txt".to_string(), b"$system".to_vec())];
        let h = scan(&entries);
        assert_eq!(h.len(), 4);
        assert_eq!(hit_flag(&h[2]), "file_access(top.v:3:$display(CHECKB4pass))");
    }

    /// The Forms responses as an Excel workbook: shared strings (with an entity and rich-text runs), a number cell, an empty cell, a
    /// second sheet ignored; the sign-off rows read from it as from the CSV.
    #[test]
    fn forms_xlsx_is_read() {
        let d = tmp("xlsx");
        let sst = r#"<sst xmlns="x"><si><t>ID</t></si><si><t>Completion time</t></si><si><t>Email</t></si><si><t>Student ID</t></si><si><t>Lab</t></si><si><t>Submission code</t></si><si><r><t>ta1@</t></r><r><t>x.edu</t></r></si><si><t>2006001</t></si><si><t>lab1</t></si><si><t>ABCDE-FGHJK-MNPQR-STVWX-Y</t></si><si><t>A &amp; B</t></si></sst>"#;
        let sheet = r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>2</v></c><c r="D1" t="s"><v>3</v></c><c r="E1" t="s"><v>4</v></c><c r="F1" t="s"><v>5</v></c></row><row r="2"><c r="A2"><v>1</v></c><c r="B2"><v>46370.4</v></c><c r="C2" t="s"><v>6</v></c><c r="D2" t="s"><v>7</v></c><c r="E2" t="s"><v>8</v></c><c r="F2" t="s"><v>9</v></c></row><row r="3"><c r="A3"><v>2</v></c><c r="D3" t="inlineStr"><is><t>2006002</t></is></c><c r="F3" t="s"><v>10</v></c></row></sheetData></worksheet>"#;
        let files = vec![("[Content_Types].xml".to_string(), b"<Types/>".to_vec()), ("xl/sharedStrings.xml".to_string(), sst.as_bytes().to_vec()),
            ("xl/worksheets/sheet2.xml".to_string(), b"<worksheet><sheetData><row><c t=\"inlineStr\"><is><t>other</t></is></c></row></sheetData></worksheet>".to_vec()),
            ("xl/worksheets/sheet1.xml".to_string(), sheet.as_bytes().to_vec())];
        let f = d.join("responses.xlsx");
        crate::fsx::write(&f, crate::datapack::build::zip_of(&files, true, b"")).unwrap();
        let rows = read_table(&f).unwrap();
        assert_eq!(rows[0], vec!["ID", "Completion time", "Email", "Student ID", "Lab", "Submission code"]);
        assert_eq!(rows[1][2], "ta1@x.edu", "rich-text runs joined");
        assert_eq!(rows[2], vec!["2", "", "", "2006002", "", "A & B"], "empty cells keep their column");
        let s = signoff_from_rows(&rows).unwrap();
        assert_eq!((s[0].student.as_str(), s[0].code.as_deref(), s[0].by.as_str()), ("2006001", None, "ta1@x.edu"));
        assert_eq!(s[1].student, "2006002");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    /// Students fill in the form themselves (author 2026-12-13): no Student ID column, the id is the local part of the responder's
    /// e-mail; "Lab section" is the section, not the lab id; the completion time is taken over the start time.
    #[test]
    fn signoff_from_student_email() {
        let csv = "ID,Start time,Completion time,Email,Name,Lab section,Submission code\n1,9:00,9:05,2006001@eee.buet.ac.bd,A Student,B2,291rx-11111-22222-33333-x\n2,9:01,9:06,teacher@eee.buet.ac.bd,T,B1,ABCDE-FGHJK-MNPQR-STVWX-Y\n";
        let s = signoff_rows(csv).unwrap();
        assert_eq!((s[0].student.as_str(), s[0].section.as_str(), s[0].lab.as_str(), s[0].time.as_str(), s[0].by.as_str()), ("2006001", "B2", "", "9:05", "A Student"));
        assert_eq!(s[1].student, "TEACHER", "a non-numeric local part is still an id; the roster check flags it");
        assert!(signoff_rows("When,Code\n1,2\n").is_err());
    }

    /// CSV: quotes, doubled quotes, commas and line breaks in quotes, a byte-order mark, `;` separators.
    #[test]
    fn csv_reader() {
        let r = read_csv("\u{feff}Student ID,Code,Note\r\n2006001,\"AB,CD\",\"say \"\"hi\"\"\nthere\"\r\n\r\n");
        assert_eq!(r, vec![vec!["Student ID", "Code", "Note"], vec!["2006001", "AB,CD", "say \"hi\"\nthere"]]);
        assert_eq!(read_csv("a;b\n1;2\n")[1], vec!["1", "2"]);
    }

    /// The whole check: matching codes pass; a design changed after the demo, a lab file not the published one, an id that disagrees
    /// with the zip name, a student missing from the roster or the sign-off, and identical files of two students are flagged.
    #[test]
    fn verify_submissions() {
        let base = tmp("all");
        let a = project(&base, "a");
        let (za, ca) = submit(&a, "2006001");
        let b = project(&base, "b");
        let (zb, cb) = submit(&b, "2006002");
        let ph = lab::lab_file_hash(lab::LAB1.as_bytes());
        let sign = format!("ID,Start time,Completion time,Email,Name,Student ID,Lab,Submission code\n1,x,13/12/2026 10:00,ta@x,TA,2006001,lab1,{}\n2,x,t,ta@x,TA,2006002,lab1,{}\n", ca.to_lowercase(), cb);
        let rows = signoff_rows(&sign).unwrap();
        assert_eq!(rows[0].code.as_deref(), Some(ca.as_str()), "case forgiven");
        let roster = roster("Student ID,Name\n2006001,A\n2006002,B\n");
        let va = verify(&read_sub(&za).unwrap(), Some(&ph), &roster, Some(&rows));
        assert!(real(&va).is_empty(), "{:?}", va.flags);
        assert!(va.flags.iter().any(|f| f.starts_with("check_failed(B1:")), "part B not done: the lab's own file checks say so: {:?}", va.flags);
        assert_eq!((va.student.as_str(), va.code.as_str()), ("2006001", ca.as_str()));
        // identical files: the two projects come from the same example, so their fingerprints agree
        let mut vs = vec![va.clone(), verify(&read_sub(&zb).unwrap(), Some(&ph), &roster, Some(&rows))];
        flag_copies(&mut vs);
        assert!(vs[0].flags.iter().any(|f| f.starts_with("same_files_as(2006002")), "{:?}", vs[0].flags);
        // a design changed after the demo: the recorded code no longer matches
        crate::fsx::write(a.join("led4.v"), crate::fsx::read_to_string(a.join("led4.v")).unwrap().replace("cnt + 1", "cnt + 2")).unwrap();
        let (za2, _) = submit(&a, "2006001");
        let v = verify(&read_sub(&za2).unwrap(), Some(&ph), &roster, Some(&rows));
        assert!(v.flags.contains(&"code_mismatch".to_string()), "{:?}", v.flags);
        // the lab file edited: flagged, with the code using the published file shown too
        crate::fsx::write(a.join(lab::PROJECT_LAB), lab::LAB1.replace("Lab 1: from source", "Lab 1: changed")).unwrap();
        let (za3, _) = submit(&a, "2006001");
        let v = verify(&read_sub(&za3).unwrap(), Some(&ph), &roster, None);
        assert!(v.flags.iter().any(|f| f.starts_with("lab_modified")) && !v.code_published.is_empty() && v.code_published != v.code);
        // a renamed zip: the id disagrees; not in the roster; no sign-off
        let renamed = base.join("2009999-lab1.zip");
        crate::fsx::copy(&za3, &renamed).unwrap();
        let v = verify(&read_sub(&renamed).unwrap(), None, &roster, Some(&[]));
        assert!(v.flags.iter().any(|f| f.starts_with("id_mismatch")) && v.flags.contains(&"no_signoff".to_string()), "{:?}", v.flags);
        let v = verify(&read_sub(&za3).unwrap(), None, &["2007000".to_string()], None);
        assert!(v.flags.iter().any(|f| f.starts_with("not_in_roster")));
        // a team lab: the id is the members; each checked against the roster; the sign-off row may list them in any order
        let t = project(&base, "t");
        crate::fsx::write(t.join(lab::PROJECT_LAB), lab::LAB1.replacen("\"project\":", "\"work\": \"team\", \"project\":", 1)).unwrap();
        let tl = lab::parse(&crate::fsx::read_to_string(t.join(lab::PROJECT_LAB)).unwrap()).unwrap();
        let th = lab::lab_file_hash(&crate::fsx::read(t.join(lab::PROJECT_LAB)).unwrap());
        let (zt, _, ct) = lab::make_submission(&t, &lab::SubmissionInfo { student: "2006002 2006001", lab: &tl, lab_file: lab::PROJECT_LAB, lab_hash: &th, progress: &[], key: None }, true).unwrap();
        assert!(zt.file_name().unwrap().to_string_lossy().starts_with("2006001+2006002-"));
        let rows = signoff_rows(&format!("Student,Code\n2006002+2006001,{ct}\n")).unwrap();
        let v = verify(&read_sub(&zt).unwrap(), None, &roster, Some(&rows));
        assert!(real(&v).is_empty(), "{:?}", v.flags);
        let v = verify(&read_sub(&zt).unwrap(), None, &["2006001".to_string()], None);
        assert!(v.flags.iter().any(|f| f == "not_in_roster(2006002)"), "{:?}", v.flags);
        // a mistyped recorded code is shown as such and counts as a mismatch
        let bad = signoff_rows("Student,Code\n2006002,ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-0\n").unwrap();
        let v = verify(&read_sub(&zb).unwrap(), None, &[], Some(&bad));
        assert!(v.flags.contains(&"code_mismatch".to_string()) && v.recorded[0].contains("bad check character"), "{:?}", v);
        // an unzipped folder reads the same as its zip
        assert_eq!(verify(&read_sub(&b).unwrap(), None, &[], None).code, cb);
        let _ = crate::fsx::remove_dir_all(&base);
    }

    /// Every file under a folder, read (for the "the key is never written" checks).
    fn all_files(d: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for e in crate::fsx::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.fs_is_dir() { all_files(&p, out); } else { out.push((p.clone(), crate::fsx::read(&p).unwrap())); }
        }
    }
    fn contains(hay: &[u8], needle: &str) -> bool { hay.windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle.as_bytes())) }

    /// TA session key (author 2026-12-16): the keyed code has the usual form, differs from the unkeyed code and per key; SUBMISSION.txt
    /// names the key id and never the key; verify with the right key passes and names it, with a wrong key or without keys it does not;
    /// an unkeyed recorded code is accepted with `unkeyed`; the edition rules hold for keyed codes; Make Submission from the command line
    /// with --key writes no file that holds the key.
    #[test]
    fn verify_session_keys() {
        let base = tmp("keys");
        let a = project(&base, "a");
        let ka = SessionKey::new("7K3M-Q9TV-2XHD-8RWN", "Sec A2").unwrap();
        let kb = SessionKey::new("ZZZZ-YYYY-XXXX-WWWW", "Sec B1").unwrap();
        let l = lab::parse(lab::LAB1).unwrap();
        let h = lab::lab_file_hash(lab::LAB1.as_bytes());
        let (za, _, code) = lab::make_submission(&a, &lab::SubmissionInfo { student: "2006001", lab: &l, lab_file: lab::PROJECT_LAB, lab_hash: &h, progress: &[], key: Some(&ka) }, true).unwrap();
        let fp = lab::design_fingerprint(&lab::project_files(&a).unwrap());
        let unkeyed = lab::submission_code("2006001", "lab1", &h, &fp, crate::EDITION);
        assert_eq!(lab::submission_code_keyed(None, "2006001", "lab1", &h, &fp, crate::EDITION), unkeyed, "no key: the unkeyed code");
        assert_eq!(lab::submission_code_keyed(Some(&ka), "2006001", "lab1", &h, &fp, crate::EDITION), code, "the zip's code is the keyed one");
        assert_ne!(code, unkeyed, "keyed and unkeyed codes differ");
        assert_ne!(lab::submission_code_keyed(Some(&kb), "2006001", "lab1", &h, &fp, crate::EDITION), code, "another key, another code");
        assert_ne!(lab::submission_code_keyed(Some(&ka), "2006002", "lab1", &h, &fp, crate::EDITION), code, "another student");
        assert_eq!(lab::code_norm(&code).as_deref(), Some(code.as_str()), "same form and check character: {code}");
        assert_eq!(code.len(), 25);
        let txt = crate::fsx::read_to_string(a.join(lab::SUBMISSION_TXT)).unwrap();
        assert!(txt.contains(&format!("submission code: {code}\nkey_id: {} ", ka.id())), "{txt}");
        // the key is in no file of the project and in no entry of the zip (raw and normalised spellings)
        let spellings = ["7K3M-Q9TV-2XHD-8RWN", "7K3MQ9TV2XHD8RWN"];
        let mut files = vec![];
        all_files(&a, &mut files);
        files.push((za.clone(), crate::fsx::read(&za).unwrap()));
        files.extend(read_sub(&za).unwrap().entries.into_iter().map(|(r, d)| (PathBuf::from(r), d)));
        for (p, d) in &files { for s in spellings { assert!(!contains(d, s), "{} holds the key", p.display()); } }
        // verify: right key; wrong key; no keys; unkeyed recorded code; another student's code
        let sub = read_sub(&za).unwrap();
        let rows = |c: &str| signoff_rows(&format!("Student,Code\n2006001,{c}\n")).unwrap();
        let v = verify_keyed(&sub, Some(&h), &[], Some(&rows(&code)), &[kb.clone(), ka.clone()]);
        assert!(real(&v).is_empty(), "{:?}", v.flags);
        assert_eq!((v.code.as_str(), v.code_published.as_str(), v.key.as_str()), (code.as_str(), code.as_str(), ka.name().as_str()));
        assert!(v.csv().ends_with(&format!(",Sec A2 (key id {})", ka.id())), "{}", v.csv());
        let v = verify_keyed(&sub, None, &[], Some(&rows(&code)), &[kb.clone()]);
        assert!(v.flags.contains(&"code_mismatch".to_string()) && v.flags.contains(&format!("key_not_loaded({})", ka.id())), "{:?}", v.flags);
        let v = verify(&sub, None, &[], Some(&rows(&code)));
        assert!(v.flags.contains(&"code_mismatch".to_string()) && v.flags.iter().any(|f| f.starts_with("key_not_loaded(")), "without keys a keyed code cannot be checked: {:?}", v.flags);
        let v = verify_keyed(&sub, None, &[], Some(&rows(&unkeyed)), &[ka.clone()]);
        assert!(real(&v) == vec!["unkeyed"] && v.key == "unkeyed", "an unkeyed code is accepted with a flag: {:?}", v.flags);
        let v = verify_keyed(&sub, None, &[], Some(&rows(&lab::submission_code_keyed(Some(&ka), "2006001", "lab1", &h, "f", crate::EDITION))), &[ka.clone()]);
        assert!(v.flags.contains(&"code_mismatch".to_string()), "a changed design: {:?}", v.flags);
        // an unkeyed submission checked with keys: the unkeyed recorded code passes with `unkeyed`; without keys exactly as before
        let b = project(&base, "b");
        let (zb, cb) = submit(&b, "2006002");
        let sb = read_sub(&zb).unwrap();
        assert!(std::str::from_utf8(sb.file(lab::SUBMISSION_TXT).unwrap()).unwrap().contains("key_id: none"));
        let v = verify_keyed(&sb, None, &[], Some(&signoff_rows(&format!("Student,Code\n2006002,{cb}\n")).unwrap()), &[ka.clone()]);
        assert_eq!(real(&v), vec!["unkeyed"]);
        assert!(real(&verify(&sb, None, &[], Some(&signoff_rows(&format!("Student,Code\n2006002,{cb}\n")).unwrap()))).is_empty());
        // the edition rules with a keyed code: the other edition's keyed code is edition_mismatch, not code_mismatch, and names the key
        let other = if crate::EDITION == "lab" { "full" } else { "lab" };
        let oc = lab::submission_code_keyed(Some(&ka), "2006001", "lab1", &h, &v_fp(&sub), other);
        let v = verify_keyed(&sub, None, &[], Some(&rows(&oc)), &[ka.clone()]);
        assert!(v.flags.contains(&format!("edition_mismatch(recorded_{other})")) && !v.flags.contains(&"code_mismatch".to_string()) && v.key == ka.name(), "{:?}", v.flags);
        // the command line: --key with a short key is refused (exit 2); with the key the zip is keyed and no file holds the key
        let c = project(&base, "c");
        let args = |k: &str| vec!["submit".to_string(), c.display().to_string(), "--student".into(), "2006003".into(), "--replace".into(), "--key".into(), k.into()];
        assert_eq!(lab::lab_cli(&args("short")), 2);
        assert_eq!(lab::lab_cli(&args("7k3m q9tv 2xhd 8rwn")), 0);
        let mut files = vec![];
        all_files(&base, &mut files);
        for (p, d) in &files { for s in spellings { assert!(!contains(d, s), "{} holds the key", p.display()); } }
        let zc = read_sub(&lab::submission_zip(&c, "2006003", "lab1")).unwrap();
        assert!(std::str::from_utf8(zc.file(lab::SUBMISSION_TXT).unwrap()).unwrap().contains(&format!("key_id: {} ", ka.id())));
        for (_, d) in &zc.entries { for s in spellings { assert!(!contains(d, s)); } }
        let _ = crate::fsx::remove_dir_all(&base);
    }
    fn v_fp(s: &Sub) -> String { lab::design_fingerprint(&lab::entry_hashes(&s.entries)) }

    /// DEC-120: a lab that asks for the lab edition flags a submission made by another edition, and a recorded code of the other edition
    /// shows as `edition_mismatch`, not as a changed design; a lab without "edition" flags nothing about editions.
    #[test]
    fn verify_edition() {
        let base = tmp("edition");
        let e = project(&base, "e");
        crate::fsx::write(e.join(lab::PROJECT_LAB), lab::LAB1.replacen("\"project\":", "\"edition\": \"lab\", \"project\":", 1)).unwrap();
        let el = lab::parse(&crate::fsx::read_to_string(e.join(lab::PROJECT_LAB)).unwrap()).unwrap();
        assert_eq!(el.edition.as_deref(), Some("lab"));
        assert_eq!(lab::parse(&lab::LAB1.replacen("\"project\":", "\"edition\": \"full\", \"project\":", 1)).unwrap_err().id, "LAB-010", "only \"lab\"");
        let eh = lab::lab_file_hash(&crate::fsx::read(e.join(lab::PROJECT_LAB)).unwrap());
        let (ze, _, code) = lab::make_submission(&e, &lab::SubmissionInfo { student: "2006001", lab: &el, lab_file: lab::PROJECT_LAB, lab_hash: &eh, progress: &[], key: None }, true).unwrap();
        let sub = read_sub(&ze).unwrap();
        assert_eq!(sub.summary_line("edition: ").as_deref(), Some(crate::EDITION));
        let v = verify(&sub, None, &[], Some(&signoff_rows(&format!("Student,Code\n2006001,{code}\n")).unwrap()));
        assert_eq!(v.code, code);
        assert_eq!(v.flags.contains(&"full_edition".to_string()), crate::EDITION != "lab", "{:?}", v.flags);
        assert!(!v.flags.iter().any(|f| f == "code_mismatch" || f.starts_with("edition_mismatch")), "{:?}", v.flags);
        // the code the other edition would show for the same design
        let other = if crate::EDITION == "lab" { "full" } else { "lab" };
        let oc = lab::submission_code("2006001", &el.id, &eh, &v.fingerprint, other);
        let v = verify(&sub, None, &[], Some(&signoff_rows(&format!("Student,Code\n2006001,{oc}\n")).unwrap()));
        assert!(v.flags.contains(&format!("edition_mismatch(recorded_{other})")) && !v.flags.contains(&"code_mismatch".to_string()), "{:?}", v.flags);
        // the built-in Lab 1 asks for no edition: no edition flag
        let a = project(&base, "a");
        let (za, _) = submit(&a, "2006002");
        assert!(!verify(&read_sub(&za).unwrap(), None, &[], None).flags.iter().any(|f| f.contains("edition")));
        let _ = crate::fsx::remove_dir_all(&base);
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Lab files (`.simlab`), report 75 stage P1 (author's go 2026-12-13): a lab is data, not program code. The file is strict JSON
// (report 75 section 3.2, decision Q1): unknown keys are refused, so a typo is never silently ignored. P1 reads step cells only; the other
// cell kinds of report 75 section 3.1 come with stage P3 and are shown as "unsupported" until then (kept, never an error).
// The check vocabulary is report 75 section 3.4: parameterised, so a new lab needs no rebuild. The built-in Lab 1 is `labs/lab1.simlab`
// (the G-05 walkthrough, moved out of gui/src/lab1.rs); a project's own `lab.simlab` overrides it.
// P3 (author's go 2026-12-13) adds the notebook cells text, answer, file, question and check (core/src/notebook.rs keeps the answers and
// writes the report).
// Messages: LAB-010 (the file cannot be read), LAB-011 (a duplicate id), LAB-017 (a step names a step that does not exist).
use crate::fsx::PathExt as _;
use crate::runlog::RunSummary;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The built-in Lab 1 (report 75 P1).
pub const LAB1: &str = include_str!("../labs/lab1.simlab");
/// The SHA-256 of the built-in Lab 1 of 1.0.0 to 1.0.2 (version 1.0): the same steps and checks with other wording in a4, b2 and b3, so ticks
/// earned with it stay valid (as `lab_file_hash` gives it).
pub const LAB1_EARLIER: &[&str] = &["2a482c4b700f9e650d3024d520ba71d355bad5eaeb4a6155fc2f816b0735f141"];
/// The file name of a project's own lab.
pub const PROJECT_LAB: &str = "lab.simlab";
/// The SHA-256 of a lab file's bytes, as shown on top of the Lab panel and printed by `similera-cli lab validate`: the TA publishes it
/// with the file, so students and TAs can see that a copy is the one given out (author 2026-12-13). It identifies the file; it does not
/// stop anyone from editing a copy, and marking takes the task from the instructor's source (report 75 section 3.3).
pub fn sha256(bytes: &[u8]) -> String { crate::pack::sha256_hex(bytes) }

/// The lab files of a project folder: `lab.simlab` first, then any other `*.simlab`, by name (the TA hands one to the students, who put it
/// in the project folder).
pub fn project_labs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = crate::fsx::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.fs_is_file() && p.extension().map_or(false, |e| e.eq_ignore_ascii_case("simlab"))).collect()).unwrap_or_default();
    v.sort_by_key(|p| (p.file_name().map_or(true, |n| !n.eq_ignore_ascii_case(PROJECT_LAB)), p.file_name().map(|n| n.to_string_lossy().to_lowercase())));
    v
}

// ---- Make Submission (author 2026-12-13; reviewed in report 76): SIMILERA writes the student's zip and a submission code. The code is
// evidence only because the TA records it at the board demo: a code made on the student's PC can be made again after any change. Marks
// never depend on it; they come from the TA's re-run (report 75 section 3.3). Report 76 fixes: the code covers exactly the bytes in the
// zip (one selection with Archive Project), memory files, subfolders and similera.proj included; 100 bits in Crockford base32 with a check
// character; text hashed with LF line endings (the lab file too); the student id normalised; an existing zip is not overwritten silently.

/// The name of the summary file written into the project folder (and so into the zip).
pub const SUBMISSION_TXT: &str = "SUBMISSION.txt";
/// The file in the project folder that keeps the student id.
pub const STUDENT_FILE: &str = "lab-student.txt";

/// A student id: 1 to 32 of letters, digits, `_` and `-` (it names the zip).
pub fn student_ok(s: &str) -> bool { !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') }
/// The student id as it enters the code and the zip name: trimmed and upper-case; a team (ids separated by `+`, `,`, `;`, spaces or line
/// breaks) sorted, without repeats, joined by `+` (None: an id is not valid).
pub fn student_norm(s: &str) -> Option<String> {
    let mut v: Vec<String> = s.split(|c: char| c == '+' || c == ',' || c == ';' || c.is_whitespace()).filter(|x| !x.is_empty()).map(|x| x.to_ascii_uppercase()).collect();
    if v.is_empty() || !v.iter().all(|x| student_ok(x)) { return None; }
    v.sort(); v.dedup();
    Some(v.join("+"))
}
/// The variant of a student or team (`ids`, normalised): for each parameter, the value at the index given by a SHA-256 of the lab id, the
/// parameter and the ids; the same ids always get the same variant. Empty when the lab has no variants.
pub fn variant_of(l: &Lab, ids: &str) -> std::collections::BTreeMap<String, String> {
    l.variants.iter().map(|(k, vals)| {
        let h = sha256(format!("similera-variant-1\n{}\n{k}\n{ids}\n", l.id).as_bytes());
        let n = u64::from_str_radix(&h[..16], 16).unwrap_or(0) as usize % vals.len();
        (k.clone(), vals[n].clone())
    }).collect()
}
/// A variant as one line: `name=value; name=value` (SUBMISSION.txt, the Lab panel, `lab verify`).
pub fn variant_line(v: &std::collections::BTreeMap<String, String>) -> String { v.iter().map(|(k, x)| format!("{k}={x}")).collect::<Vec<_>>().join("; ") }
/// The lab with `{v:name}` replaced by the variant's values in every step's text, code and check parameters.
pub fn with_variant(l: &Lab, v: &std::collections::BTreeMap<String, String>) -> Lab {
    if v.is_empty() { return l.clone(); }
    let sub = |s: &str| { let mut o = s.to_string(); for (k, x) in v { o = o.replace(&format!("{{v:{k}}}"), x); } o };
    let mut out = l.clone();
    for c in out.cells.iter_mut() {
        if let Cell::Step(s) = c {
            s.title = sub(&s.title); s.body = sub(&s.body); s.code = sub(&s.code);
            for ch in s.check.iter_mut() {
                match ch {
                    Check::Port { file, module, name, .. } => { *file = sub(file); *module = sub(module); *name = sub(name); }
                    Check::TbConnects { file, port } => { *file = sub(file); *port = sub(port); }
                    Check::Pin { port, pin, iostandard } => { *port = sub(port); *pin = sub(pin); if let Some(x) = iostandard { *x = sub(x); } }
                    Check::SimPass { newer_than } | Check::SimRun { newer_than } => { for f in newer_than.iter_mut() { *f = sub(f); } }
                    Check::Groups { tb, .. } => { *tb = sub(tb); }
                    _ => {}
                }
            }
        }
        match c {
            Cell::Text(t) => t.body = sub(&t.body),
            Cell::Answer(a) => { a.title = sub(&a.title); a.prompt = sub(&a.prompt); }
            Cell::File(f) => f.body = sub(&f.body),
            Cell::Question(q) => { q.prompt = sub(&q.prompt); for x in q.choices.iter_mut() { *x = sub(x); } }
            _ => {}
        }
    }
    out
}

/// Whether the lab is team work.
pub fn is_team(l: &Lab) -> bool { l.work.as_deref() == Some("team") }
/// The ids for this lab: one for an individual lab, 1 to `team_max` (default 3) for a team lab.
pub fn ids_for(l: &Lab, s: &str) -> Result<String, String> {
    let n = student_norm(s).ok_or("a student id is 1 to 32 of letters, digits, _ and -")?;
    let k = n.split('+').count();
    if !is_team(l) && k > 1 { return Err("this lab is individual work: one student id".into()); }
    let max = l.team_max.unwrap_or(3) as usize;
    if k > max { return Err(format!("a team has at most {max} members")); }
    Ok(n)
}

/// The SHA-256 of a file's content: text (UTF-8 without NUL) with CRLF turned into LF, so an editor's or git's line endings do not change
/// it; other files as they are.
pub fn text_hash(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) { Ok(t) if !t.contains('\0') => sha256(t.replace("\r\n", "\n").as_bytes()), _ => sha256(bytes) }
}
/// The SHA-256 of a lab file, as the Lab panel shows it and `similera-cli lab validate` prints it (line endings do not matter).
pub fn lab_file_hash(bytes: &[u8]) -> String { text_hash(bytes) }

/// Files of the zip that do not enter the design fingerprint: the summary, the student id, lab files (their hash enters on its own) and the
/// archive manifest.
pub fn fingerprint_skips(rel: &str) -> bool {
    let l = rel.to_ascii_lowercase();
    l == SUBMISSION_TXT.to_ascii_lowercase() || l == STUDENT_FILE || l.ends_with(".simlab") || l == crate::archive::MANIFEST.to_ascii_lowercase()
        || l == crate::labsave::OWNER_FILE || l == crate::labsave::HISTORY_FILE || l == crate::notebook::REPORT_FILE
}

/// The files that the zip holds (Archive Project's selection, relative paths with `/`) and the SHA-256 of each (`text_hash`), without the
/// files of `fingerprint_skips`, sorted.
pub fn entry_hashes(entries: &[(String, Vec<u8>)]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = entries.iter().filter(|(r, _)| !fingerprint_skips(r)).map(|(r, d)| (r.clone(), text_hash(d))).collect();
    v.sort();
    v
}
/// The same for a project folder, read now.
pub fn project_files(dir: &Path) -> Result<Vec<(String, String)>, String> { Ok(entry_hashes(&crate::archive::read_selected(dir, crate::archive::Opts { with_runs: false }, None)?.0)) }

/// One SHA-256 over the files' names and hashes.
pub fn design_fingerprint(files: &[(String, String)]) -> String { sha256(files.iter().map(|(n, h)| format!("{n}\t{h}\n")).collect::<String>().as_bytes()) }
/// The fingerprint Check Lab keeps with its result: the project's files without the answers file (`notebook::ANSWERS_FILE`), so writing an
/// answer does not make a practice result old. The submission's fingerprint keeps the answers file (it is part of the submission code).
pub fn practice_fingerprint(dir: &Path) -> Result<String, String> {
    let mut fs = project_files(dir)?;
    fs.retain(|(n, _)| !n.eq_ignore_ascii_case(crate::notebook::ANSWERS_FILE));
    Ok(design_fingerprint(&fs))
}

// the 32 Crockford digits and five check-only symbols chosen inside the QR code alphanumeric set (author 2026-12-13, report 76 Q8), so a
// QR code of the code stays in alphanumeric mode (Crockford's own check symbols ~ and = are not in that set)
const B32: &[u8; 37] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ*$%+U";
fn code_format(v: u128) -> String {
    let mut s = String::new();
    for i in 0..20 { if i > 0 && i % 5 == 0 { s.push('-'); } s.push(B32[((v >> (95 - 5 * i)) & 31) as usize] as char); }
    s.push('-');
    s.push(B32[(v % 37) as usize] as char);
    s
}
/// The submission code: 100 bits of a SHA-256 over the student id, the lab id, the lab file's hash and the design fingerprint, as 20
/// Crockford base32 characters in four groups and a check character (`XXXXX-XXXXX-XXXXX-XXXXX-C`): long enough that no change can be
/// made to fit a recorded code, and the check character catches a mistyped character.
/// `edition` (DEC-120): "lab" (the lab edition, `crate::EDITION`) adds a line to what is hashed, so a code made by the full edition differs and
/// `lab verify` can flag it; any other value gives the code of the full edition, the same as before the lab edition existed.
pub fn submission_code(student: &str, lab_id: &str, lab_hash: &str, fingerprint: &str, edition: &str) -> String {
    let h = sha256(format!("similera-submission-2\n{}", code_message(student, lab_id, lab_hash, fingerprint, edition)).as_bytes());
    let v = u128::from_str_radix(&h[..26], 16).unwrap_or(0) >> 4;   // 104 bits, keep 100
    code_format(v)
}
/// What the code covers, after its version line: each field with its length first, so no two different inputs read the same.
fn code_message(student: &str, lab_id: &str, lab_hash: &str, fingerprint: &str, edition: &str) -> String {
    let ed = if edition == "lab" { "edition:lab\n" } else { "" };
    format!("{ed}{}:{student}\n{}:{lab_id}\n{lab_hash}\n{fingerprint}\n", student.len(), lab_id.len())
}
/// The submission code with a TA session key (author 2026-12-16, option 1; `labkey`): HMAC-SHA-256 keyed with the session key over the
/// same message as `submission_code` under the version line `similera-submission-3`, formatted the same way (100 bits, check character),
/// so forms and QR codes do not change. Without a key: the unkeyed code of `submission_code`.
pub fn submission_code_keyed(key: Option<&crate::labkey::SessionKey>, student: &str, lab_id: &str, lab_hash: &str, fingerprint: &str, edition: &str) -> String {
    let Some(k) = key else { return submission_code(student, lab_id, lab_hash, fingerprint, edition) };
    let m = k.mac(format!("similera-submission-3\n{}", code_message(student, lab_id, lab_hash, fingerprint, edition)).as_bytes());
    let v = m[..13].iter().fold(0u128, |v, b| (v << 8) | *b as u128) >> 4;   // 104 bits, keep 100
    code_format(v)
}
/// A typed or scanned code in its normal form, if its check character is right (case, `-` and spaces ignored; O read as 0, I and L as 1).
pub fn code_norm(s: &str) -> Option<String> {
    let c: Vec<u8> = s.to_ascii_uppercase().bytes().filter(|b| *b != b'-' && *b != b' ').map(|b| match b { b'O' => b'0', b'I' | b'L' => b'1', x => x }).collect();
    if c.len() != 21 { return None; }
    let mut v: u128 = 0;
    for &b in &c[..20] { let d = B32[..32].iter().position(|x| *x == b)? as u128; v = (v << 5) | d; }
    let chk = B32.iter().position(|x| *x == c[20])? as u128;
    (v % 37 == chk).then(|| code_format(v))
}

/// The lab's sign-off link for this student and code: `{student}`, `{lab}` and `{code}` (also as `%7Bstudent%7D` and so on, as a pre-filled
/// link carries them) replaced by the values; None when the lab has no sign-off form.
pub fn signoff_url(l: &Lab, student: &str, code: &str) -> Option<String> {
    let mut u = l.signoff_form.clone()?;
    for (k, v) in [("student", student), ("lab", l.id.as_str()), ("code", code)] {
        let enc: String = v.bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        for pat in [format!("{{{k}}}"), format!("%7B{k}%7D"), format!("%7b{k}%7d")] { u = u.replace(&pat, &enc); }
    }
    Some(u)
}

/// What a submission records.
/// `key`: the TA session key typed into the Lab panel (None: the unkeyed code); only its key id is written.
pub struct SubmissionInfo<'a> { pub student: &'a str, pub lab: &'a Lab, pub lab_file: &'a str, pub lab_hash: &'a str, pub progress: &'a [String], pub key: Option<&'a crate::labkey::SessionKey> }

/// The `key_id:` line of SUBMISSION.txt: the key id of the session key, or `none` for the unkeyed code. Never the key.
pub fn key_id_line(key: Option<&crate::labkey::SessionKey>) -> String {
    match key { Some(k) => format!("key_id: {} (the TA session key that made the code; the key itself is not stored)\n", k.id()), None => "key_id: none (unkeyed code: no TA session key was set)\n".into() }
}

/// The text of SUBMISSION.txt.
pub fn submission_text(i: &SubmissionInfo, files: &[(String, String)], made_utc: &str) -> String {
    let fp = design_fingerprint(files);
    let var = variant_line(&variant_of(i.lab, i.student));
    let mut s = format!("SIMILERA submission\nstudent: {}{}{}\nlab: {} {} ({})\nlab file: {}\nlab file SHA-256: {}\ndesign fingerprint: {fp}\n{}submission code: {}\n{}made (UTC): {made_utc}\nSIMILERA: {}\nedition: {}\nsteps ticked (information only, not marks): {}\n\nThis file and the code are made on the student's PC: they show mistakes, and they are evidence only where the TA recorded the code at the demo. Marks come from the TA's own re-run.\n\nfiles in the fingerprint (SHA-256; text with LF line endings):\n",
        i.student, if i.student.contains('+') { format!("\nteam: {}", i.student.replace('+', ", ")) } else { String::new() }, if var.is_empty() { String::new() } else { format!("\nvariant: {var}") }, i.lab.id, i.lab.version, i.lab.title, i.lab_file, i.lab_hash, answers_line(files), submission_code_keyed(i.key, i.student, &i.lab.id, i.lab_hash, &fp, crate::EDITION), key_id_line(i.key), crate::VERSION, crate::EDITION, if i.progress.is_empty() { "-".to_string() } else { i.progress.join(",") });
    for (n, h) in files { s.push_str(&format!("  {h}  {n}\n")); }
    s
}
/// The line of SUBMISSION.txt that names the answers file's SHA-256 (author 2026-12-13: the answers' hash goes into the zip; the file is also
/// in the fingerprint above, so the submission code covers it).
fn answers_line(files: &[(String, String)]) -> String {
    match files.iter().find(|(n, _)| n.eq_ignore_ascii_case(crate::notebook::ANSWERS_FILE)) {
        Some((_, h)) => format!("answers file: {} SHA-256 {h} (in the design fingerprint and the submission code)\n", crate::notebook::ANSWERS_FILE),
        None => format!("answers file: none ({})\n", crate::notebook::ANSWERS_FILE),
    }
}
/// SUBMISSION.txt with the project's history (opened from someone else's saved file), when there is any.
fn submission_text_with_history(dir: &Path, i: &SubmissionInfo, files: &[(String, String)], made_utc: &str) -> String {
    let mut s = submission_text(i, files, made_utc);
    let h = crate::labsave::history(dir);
    if !h.is_empty() { s.push_str("\nhistory (information only, written by SIMILERA when the project was opened from a file saved by others):\n"); for l in h { s.push_str(&format!("  {l}\n")); } }
    s
}

/// The zip Make Submission writes: `<student>-<lab id>.zip` beside the project folder.
pub fn submission_zip(dir: &Path, student: &str, lab_id: &str) -> PathBuf { dir.parent().unwrap_or(dir).join(format!("{student}-{lab_id}.zip")) }

/// Make Submission: reads the project once (Archive Project's selection), computes the code from those bytes, writes SUBMISSION.txt into the
/// project folder and the zip from the same bytes plus SUBMISSION.txt, so the code always matches the zip. An existing zip is replaced only
/// with `replace`. Returns the zip, its SHA-256 and the code.
pub fn make_submission(dir: &Path, i: &SubmissionInfo, replace: bool) -> Result<(PathBuf, String, String), String> {
    let student = ids_for(i.lab, i.student)?;
    let out = submission_zip(dir, &student, &i.lab.id);
    if out.fs_exists() && !replace { return Err(format!("{} exists: replace it, or move it away first", out.display())); }
    let o = crate::archive::Opts { with_runs: false };
    let made = crate::timeutil::from_epoch(web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)).iso() + "Z";
    // the notebook report, made again from the project as it is now (P3); it is not in the fingerprint (made from the other files)
    let vlab = with_variant(i.lab, &variant_of(i.lab, &student));
    crate::notebook::write_report(&crate::notebook::ReportIn { dir, lab: &vlab, lab_file: i.lab_file, lab_hash: i.lab_hash, student: &student, ticked: i.progress, made_utc: &made })?;
    let (mut entries, skipped) = crate::archive::read_selected(dir, o, Some(&out))?;
    let files = entry_hashes(&entries);
    let fp = design_fingerprint(&files);
    let code = submission_code_keyed(i.key, &student, &i.lab.id, i.lab_hash, &fp, crate::EDITION);
    let txt = submission_text_with_history(dir, &SubmissionInfo { student: &student, ..*i }, &files, &made);
    crate::fsx::write(dir.join(SUBMISSION_TXT), &txt).map_err(|e| format!("cannot write {SUBMISSION_TXT}: {e}"))?;
    entries.retain(|(r, _)| !r.eq_ignore_ascii_case(SUBMISSION_TXT));
    entries.push((SUBMISSION_TXT.to_string(), txt.into_bytes()));
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let s = crate::archive::write_data(dir, &out, o, entries, skipped)?;
    let zip_hash = sha256(&crate::fsx::read(&s.path).map_err(|e| format!("cannot read {}: {e}", s.path.display()))?);
    Ok((s.path, zip_hash, code))
}

/// The lab file a submission names in SUBMISSION.txt (`lab file:`), else the first lab file of the folder.
pub fn submitted_lab_file(dir: &Path) -> Option<PathBuf> {
    let named = crate::fsx::read_to_string(dir.join(SUBMISSION_TXT)).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("lab file: ").map(|s| s.trim().to_string())));
    named.map(|n| dir.join(n)).filter(|p| p.fs_is_file()).or_else(|| project_labs(dir).into_iter().next())
}

/// The newest file format this program reads.
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Lab {
    pub format: u32,
    pub id: String,
    pub version: String,
    pub title: String,
    /// the project the lab works on: every check is false while another project is open
    pub project: ProjectReq,
    /// the TA's sign-off form (report 76 section 10, route b1): a Microsoft Forms pre-filled link whose sample answers are `{student}`,
    /// `{lab}` and `{code}`; the Lab panel shows it filled in as a QR code for the TA's phone (https only)
    #[serde(default)]
    pub signoff_form: Option<String>,
    /// DEC-120: "lab" when the lab must be done with the lab edition (no command line); `lab verify` then flags `full_edition` for a
    /// submission whose SUBMISSION.txt names another edition. Absent (default): no edition is required
    #[serde(default)]
    pub edition: Option<String>,
    /// "individual" (default) or "team": in a team lab the student id is the list of the members (author 2026-12-13: two or three
    /// students often share a lab PC; whether they hand in one design depends on the lab)
    #[serde(default)]
    pub work: Option<String>,
    /// the largest team (default 3)
    #[serde(default)]
    pub team_max: Option<u8>,
    /// per-student variants (report 75 section 3.6; author 2026-12-13): each parameter with its possible values; steps use them as
    /// `{v:name}`; the variant of a student (or team) is fixed by their ids (`variant_of`); the marking testbench gets them as plusargs
    #[serde(default)]
    pub variants: std::collections::BTreeMap<String, Vec<String>>,
    pub parts: Vec<Part>,
    /// read cell by cell in `parse` (so that an unknown kind is kept)
    #[serde(skip)]
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectReq { pub top: String, #[serde(default)] pub files: Vec<String> }

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Part { pub id: String, pub title: String, #[serde(default)] pub intro: String }

/// A cell. P1 knows `step`; P3 adds the notebook cells `text`, `answer`, `file`, `question` and `check` (read as a step with one `groups`
/// check); any other kind is kept as `Other` and shown as unsupported. Every cell of the lab file is the instructor's: the student's
/// answers are kept in the project's answers file (`notebook::ANSWERS_FILE`, author 2026-12-13), so the lab file and its hash never change.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell { Step(Step), Text(TextCell), Answer(AnswerCell), File(FileCell), Question(QuestionCell), Other { kind: String, id: String } }

impl Cell {
    pub fn id(&self) -> &str {
        match self { Cell::Step(s) => &s.id, Cell::Text(c) => &c.id, Cell::Answer(c) => &c.id, Cell::File(c) => &c.id, Cell::Question(c) => &c.id, Cell::Other { id, .. } => id }
    }
    /// The part the cell is in (None: an unknown kind).
    pub fn part(&self) -> Option<&str> {
        match self { Cell::Step(s) => Some(&s.part), Cell::Text(c) => Some(&c.part), Cell::Answer(c) => Some(&c.part), Cell::File(c) => Some(&c.part), Cell::Question(c) => Some(&c.part), Cell::Other { .. } => None }
    }
}

/// Instructor's text (Markdown; raw HTML is shown as text in the window and dropped from the report).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TextCell { pub id: String, pub part: String, pub body: String }

/// A written answer: the prompt (Markdown) and, in the answers file, the student's Markdown. Marked by people (report 75 section 3.1).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AnswerCell { pub id: String, pub part: String, #[serde(default)] pub title: String, pub prompt: String, /** the longest answer, in characters (default 4000) */ #[serde(default)] pub max_chars: Option<u32> }

/// Shows a project file (it stays on disk; the student edits it in the editor).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FileCell { pub id: String, pub part: String, pub file: String, #[serde(default)] pub body: String }

/// A question with a short answer: `form` is `choice` (one of `choices`), `number` (a number; `unit` shown after it) or `text` (one line,
/// at most 200 characters). The right answers are never in the lab file the students get (report 75 section 3.3): P3 records the answer;
/// marking (P5) takes the right answers from the instructor's source.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct QuestionCell { pub id: String, pub part: String, pub prompt: String, pub form: String, #[serde(default)] pub choices: Vec<String>, #[serde(default)] pub unit: String }

/// The `check` cell as written in the file: a titled practice run (Check Lab) with its testbench and groups; read into a `Step` whose only
/// check is `groups`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct CheckCell { id: String, part: String, title: String, #[serde(default)] body: String, tb: String, groups: std::collections::BTreeMap<String, u32>, #[serde(default)] requires: Vec<String> }

/// The longest text an `answer` cell keeps by default, and the hard limit an instructor may set.
pub const ANSWER_MAX: u32 = 4000;
pub const ANSWER_LIMIT: u32 = 20000;
/// The longest one-line answer of a `text` question.
pub const SHORT_MAX: usize = 200;

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub part: String,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub code: String,
    /// the "Do it" action: new_example:<id> | open:<file> | sim | wave | pins | board | bit | detect | program (`Do::parse`)
    #[serde(default, rename = "do")]
    pub act: Option<String>,
    /// all must hold; empty or only `manual`: the student ticks it
    #[serde(default)]
    pub check: Vec<Check>,
    /// steps that must be done first
    #[serde(default)]
    pub requires: Vec<String>,
    /// "Show me": routes to the step's control, alternatives in order, each a list of keys ending with the control (gui/src/guide.rs:
    /// ribtab:, rib:, nav:, tool:, tab:, src:); empty: the default route of the step's action
    #[serde(default)]
    pub show: Vec<Vec<String>>,
}

/// The check vocabulary (report 75 section 3.4). File names are relative to the project folder.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Check {
    /// the student ticks the step
    Manual,
    /// the lab's project is open (its top and files)
    Project,
    /// the newest simulation printed TB RESULT: PASS and is newer than these files
    SimPass { #[serde(default)] newer_than: Vec<String> },
    /// the newest simulation (any result) is newer than these files
    SimRun { #[serde(default)] newer_than: Vec<String> },
    /// `module` in `file` has the port `name` with this direction (input, output, inout) and, if given, width
    Port { file: String, module: String, name: String, dir: String, #[serde(default)] width: Option<u8> },
    /// `file` connects `.port(` in an instantiation
    TbConnects { file: String, port: String },
    /// the constraints file puts `port` on `pin` (and, if given, the I/O standard)
    Pin { port: String, pin: String, #[serde(default)] iostandard: Option<String> },
    /// the bitstream is up to date with its sources
    BitFresh,
    /// a Detect Board or Program Device run ended ok
    Detected,
    /// a Program Device run ended ok and is newer than the bitstream, which is up to date
    Programmed,
    /// Check Lab (report 75 P2, author 2026-12-13): the lab's practice testbench `tb` (in the project) run on the saved files with the key
    /// `practice` reports PASS for every group, on the files as they are now; `groups`: each group's weight (for marking later, P5)
    Groups { tb: String, groups: std::collections::BTreeMap<String, u32> },
}

/// A step's action.
#[derive(Debug, Clone, PartialEq)]
pub enum Do { NewExample(String), Open(String), Sim, Wave, Pins, Board, Bit, Detect, Program }

impl Do {
    pub fn parse(s: &str) -> Option<Do> {
        if let Some(x) = s.strip_prefix("new_example:") { return (!x.is_empty()).then(|| Do::NewExample(x.into())); }
        if let Some(x) = s.strip_prefix("open:") { return crate::datapack::check_rel_path(x).ok().map(|_| Do::Open(x.into())); }
        Some(match s { "sim" => Do::Sim, "wave" => Do::Wave, "pins" => Do::Pins, "board" => Do::Board, "bit" => Do::Bit, "detect" => Do::Detect, "program" => Do::Program, _ => return None })
    }
    /// The button's text.
    pub fn label(&self) -> String {
        match self {
            Do::NewExample(_) => "New Project...".into(), Do::Open(f) => format!("Open {f}"), Do::Sim => "Run Simulation".into(), Do::Wave => "Show Waveform".into(),
            Do::Pins => "Pin Assignment".into(), Do::Board => "Board Simulation".into(), Do::Bit => "Generate Bitstream".into(), Do::Detect => "Detect Board".into(), Do::Program => "Program Device".into(),
        }
    }
}

/// A reading error: the message id and the text.
#[derive(Debug, Clone, PartialEq)]
pub struct LabError { pub id: &'static str, pub text: String }
impl std::fmt::Display for LabError { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "[{}] {}", self.id, self.text) } }

fn e010(t: String) -> LabError { LabError { id: "LAB-010", text: t } }

/// Reads a lab file's text: strict JSON, the format no newer than this program, ids of the form `[a-z0-9_-]{1,32}` and unique, every
/// part and required step known, every action and file path valid.
pub fn parse(text: &str) -> Result<Lab, LabError> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e010(format!("the lab file is not valid JSON: {e}")))?;
    let fmt = v.get("format").and_then(|x| x.as_u64()).ok_or_else(|| e010("the lab file has no \"format\" number".into()))?;
    if fmt > FORMAT as u64 { return Err(e010(format!("the lab file has format {fmt}; this SIMILERA reads format {FORMAT} (made by a newer SIMILERA)"))); }
    // the cells are read one by one, so that an unknown kind is kept instead of refused
    let mut head = v.clone();
    let raw_cells = head.as_object_mut().and_then(|o| o.remove("cells")).unwrap_or(serde_json::Value::Null);
    let mut lab: Lab = serde_json::from_value(head).map_err(|e| e010(format!("the lab file's header: {e}")))?;
    let arr = raw_cells.as_array().ok_or_else(|| e010("\"cells\" must be a list".into()))?;
    for (n, c) in arr.iter().enumerate() {
        let kind = c.get("kind").and_then(|k| k.as_str()).ok_or_else(|| e010(format!("cell {} has no \"kind\"", n + 1)))?;
        if kind == "step" {
            check_keys(c, n)?;
            let mut c = c.clone();
            if let Some(o) = c.as_object_mut() { o.remove("kind"); }
            let s: Step = serde_json::from_value(c).map_err(|e| e010(format!("cell {} (step): {e}", n + 1)))?;
            lab.cells.push(Cell::Step(s));
        } else if ["text", "answer", "file", "question", "check"].contains(&kind) {
            let mut c = c.clone();
            if let Some(o) = c.as_object_mut() { o.remove("kind"); }
            let err = |e: serde_json::Error| e010(format!("cell {} ({kind}): {e}", n + 1));
            lab.cells.push(match kind {
                "text" => Cell::Text(serde_json::from_value(c).map_err(err)?),
                "answer" => Cell::Answer(serde_json::from_value(c).map_err(err)?),
                "file" => Cell::File(serde_json::from_value(c).map_err(err)?),
                "question" => Cell::Question(serde_json::from_value(c).map_err(err)?),
                _ => {
                    let k: CheckCell = serde_json::from_value(c).map_err(err)?;
                    Cell::Step(Step { id: k.id, part: k.part, title: k.title, body: k.body, code: String::new(), act: None, check: vec![Check::Groups { tb: k.tb, groups: k.groups }], requires: k.requires, show: vec![] })
                }
            });
        } else {
            let id = c.get("id").and_then(|k| k.as_str()).unwrap_or("").to_string();
            lab.cells.push(Cell::Other { kind: kind.into(), id });
        }
    }
    validate(&lab)?;
    Ok(lab)
}

/// The keys each check kind accepts: serde's `deny_unknown_fields` does not act on an internally tagged enum, so they are checked here.
fn check_keys(cell: &serde_json::Value, n: usize) -> Result<(), LabError> {
    let Some(list) = cell.get("check").and_then(|c| c.as_array()) else { return Ok(()) };
    for c in list {
        let Some(o) = c.as_object() else { return Err(e010(format!("cell {}: each check must be an object", n + 1))) };
        let kind = o.get("kind").and_then(|k| k.as_str()).unwrap_or("");
        let allowed: &[&str] = match kind {
            "sim_pass" | "sim_run" => &["newer_than"], "port" => &["file", "module", "name", "dir", "width"], "tb_connects" => &["file", "port"],
            "pin" => &["port", "pin", "iostandard"], "groups" => &["tb", "groups"], _ => &[],
        };
        if let Some(k) = o.keys().find(|k| *k != "kind" && !allowed.contains(&k.as_str())) { return Err(e010(format!("cell {}: check \"{kind}\" has no key \"{k}\"", n + 1))); }
    }
    Ok(())
}

fn id_ok(s: &str) -> bool { !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') }

fn validate(l: &Lab) -> Result<(), LabError> {
    if let Some(w) = &l.work { if w != "individual" && w != "team" { return Err(e010(format!("\"work\" is \"individual\" or \"team\", not \"{w}\""))); } }
    if l.team_max == Some(0) { return Err(e010("\"team_max\" must be at least 1".into())); }
    for (k, vals) in &l.variants {
        if !id_ok(k) { return Err(e010(format!("variant \"{k}\": a name is 1 to 32 of a-z, 0-9, _ and -"))); }
        if vals.is_empty() || vals.len() > 64 { return Err(e010(format!("variant \"{k}\" needs 1 to 64 values"))); }
        if vals.iter().any(|v| v.is_empty() || v.len() > 64 || v.contains(['{', '}'])) { return Err(e010(format!("variant \"{k}\": a value is 1 to 64 characters without braces"))); }
    }
    // every {v:name} a step uses must be a variant of the lab
    for s in l.steps() {
        let mut all = vec![s.title.clone(), s.body.clone(), s.code.clone()];
        for c in &s.check { all.push(format!("{c:?}")); }
        for t in all { let mut r = t.as_str(); while let Some(i) = r.find("{v:") { let rest = &r[i + 3..]; let n = rest.split('}').next().unwrap_or(""); if !l.variants.contains_key(n) { return Err(e010(format!("step \"{}\" uses {{v:{n}}}, which the lab's \"variants\" do not have", s.id))); } r = &rest[n.len()..]; } }
    }
    if let Some(e) = &l.edition { if e != "lab" { return Err(e010(format!("\"edition\" must be \"lab\" (or left out), not \"{e}\""))); } }
    if let Some(u) = &l.signoff_form {
        if !u.starts_with("https://") || u.chars().any(|c| c.is_whitespace()) { return Err(e010("\"signoff_form\" must be an https:// link without spaces".into())); }
        if !u.to_ascii_lowercase().contains("code") { return Err(e010("\"signoff_form\" must hold the placeholder {code} (fill the sample answer with {code} when you make the pre-filled link)".into())); }
    }
    if !id_ok(&l.id) { return Err(e010(format!("the lab id \"{}\" must be 1 to 32 of a-z, 0-9, _ and -", l.id))); }
    let mut seen: Vec<&str> = vec![];
    for p in &l.parts {
        if !id_ok(&p.id) { return Err(e010(format!("the part id \"{}\" must be 1 to 32 of a-z, 0-9, _ and -", p.id))); }
        if seen.contains(&p.id.as_str()) { return Err(LabError { id: "LAB-011", text: format!("the id \"{}\" is used twice", p.id) }); }
        seen.push(&p.id);
    }
    let parts = seen.clone();
    let mut ids: Vec<&str> = vec![];
    for c in &l.cells {
        let id = c.id();
        if !id_ok(id) { return Err(e010(format!("the cell id \"{id}\" must be 1 to 32 of a-z, 0-9, _ and -"))); }
        if ids.contains(&id) || parts.contains(&id) { return Err(LabError { id: "LAB-011", text: format!("the id \"{id}\" is used twice") }); }
        ids.push(id);
    }
    for f in &l.project.files { crate::datapack::check_rel_path(f).map_err(|e| e010(format!("project file \"{f}\": {e}")))?; }
    // the notebook cells (P3)
    let var_ok = |id: &str, t: &str| -> Result<(), LabError> {
        let mut r = t;
        while let Some(i) = r.find("{v:") { let rest = &r[i + 3..]; let n = rest.split('}').next().unwrap_or(""); if !l.variants.contains_key(n) { return Err(e010(format!("cell \"{id}\" uses {{v:{n}}}, which the lab's \"variants\" do not have"))); } r = &rest[n.len()..]; }
        Ok(())
    };
    for c in &l.cells {
        if let Some(p) = c.part() { if !parts.contains(&p) { return Err(e010(format!("cell \"{}\" is in part \"{p}\", which the lab does not have", c.id()))); } }
        let long = |id: &str, what: &str, t: &str| if t.chars().count() > 20000 { Err(e010(format!("cell \"{id}\": the {what} is longer than 20000 characters"))) } else { Ok(()) };
        match c {
            Cell::Text(t) => { if t.body.trim().is_empty() { return Err(e010(format!("cell \"{}\": a text cell needs a body", t.id))); } long(&t.id, "body", &t.body)?; var_ok(&t.id, &t.body)?; }
            Cell::Answer(a) => {
                if a.prompt.trim().is_empty() { return Err(e010(format!("cell \"{}\": an answer cell needs a prompt", a.id))); }
                if a.max_chars.map_or(false, |m| m == 0 || m > ANSWER_LIMIT) { return Err(e010(format!("cell \"{}\": max_chars is 1 to {ANSWER_LIMIT}", a.id))); }
                long(&a.id, "prompt", &a.prompt)?; var_ok(&a.id, &a.prompt)?; var_ok(&a.id, &a.title)?;
            }
            Cell::File(f) => {
                crate::datapack::check_rel_path(&f.file).map_err(|e| e010(format!("cell \"{}\", file \"{}\": {e}", f.id, f.file)))?;
                long(&f.id, "body", &f.body)?; var_ok(&f.id, &f.body)?;
            }
            Cell::Question(q) => {
                if q.prompt.trim().is_empty() { return Err(e010(format!("cell \"{}\": a question needs a prompt", q.id))); }
                long(&q.id, "prompt", &q.prompt)?; var_ok(&q.id, &q.prompt)?;
                match q.form.as_str() {
                    "choice" => {
                        if q.choices.len() < 2 || q.choices.len() > 12 { return Err(e010(format!("cell \"{}\": a choice question has 2 to 12 choices", q.id))); }
                        if q.choices.iter().any(|c| c.trim().is_empty() || c.chars().count() > 500) { return Err(e010(format!("cell \"{}\": a choice is 1 to 500 characters", q.id))); }
                        let mut s: Vec<&String> = q.choices.iter().collect(); s.sort(); s.dedup();
                        if s.len() != q.choices.len() { return Err(e010(format!("cell \"{}\": two choices are the same", q.id))); }
                        for x in &q.choices { var_ok(&q.id, x)?; }
                    }
                    "number" | "text" => { if !q.choices.is_empty() { return Err(e010(format!("cell \"{}\": only a choice question has choices", q.id))); } }
                    f => return Err(e010(format!("cell \"{}\": \"form\" is choice, number or text, not \"{f}\"", q.id))),
                }
                if q.unit.chars().count() > 16 || (q.form != "number" && !q.unit.is_empty()) { return Err(e010(format!("cell \"{}\": a unit (at most 16 characters) is for a number question only", q.id))); }
            }
            _ => {}
        }
    }
    for s in l.steps() {
        if !parts.contains(&s.part.as_str()) { return Err(e010(format!("step \"{}\" is in part \"{}\", which the lab does not have", s.id, s.part))); }
        if let Some(a) = &s.act { if Do::parse(a).is_none() { return Err(e010(format!("step \"{}\": unknown action \"{a}\"", s.id))); } }
        for k in s.show.iter().flatten() {
            if !["ribtab:", "rib:", "nav:", "tool:", "tab:", "src:"].iter().any(|p| k.starts_with(p) && k.len() > p.len()) { return Err(e010(format!("step \"{}\": \"show\" key \"{k}\" must start with ribtab:, rib:, nav:, tool:, tab: or src:", s.id))); }
        }
        for r in &s.requires { if !ids.contains(&r.as_str()) { return Err(LabError { id: "LAB-017", text: format!("step \"{}\" requires \"{r}\", which the lab does not have", s.id) }); } }
        for c in &s.check {
            let files: Vec<&String> = match c { Check::SimPass { newer_than } | Check::SimRun { newer_than } => newer_than.iter().collect(), Check::Port { file, dir, .. } => {
                if !["input", "output", "inout"].contains(&dir.as_str()) { return Err(e010(format!("step \"{}\": dir must be input, output or inout", s.id))); }
                vec![file] } Check::TbConnects { file, .. } => vec![file], Check::Groups { tb, groups } => {
                if groups.is_empty() || groups.len() > 32 { return Err(e010(format!("step \"{}\": a groups check names 1 to 32 groups", s.id))); }
                if let Some(g) = groups.keys().find(|g| !crate::labrun::group_ok(g)) { return Err(e010(format!("step \"{}\": group \"{g}\" must be 1 to 32 of a-z, 0-9, _ and -", s.id))); }
                if groups.values().any(|w| *w == 0 || *w > 1000) { return Err(e010(format!("step \"{}\": a group's weight is 1 to 1000", s.id))); }
                let l = tb.to_ascii_lowercase();
                if !(l.ends_with(".v") || l.ends_with(".sv")) { return Err(e010(format!("step \"{}\": the testbench \"{tb}\" must be a .v or .sv file", s.id))); }
                vec![tb] } _ => vec![] };
            for f in files { crate::datapack::check_rel_path(f).map_err(|e| e010(format!("step \"{}\", file \"{f}\": {e}", s.id)))?; }
        }
    }
    Ok(())
}

impl Lab {
    pub fn steps(&self) -> impl Iterator<Item = &Step> { self.cells.iter().filter_map(|c| if let Cell::Step(s) = c { Some(s) } else { None }) }
    /// The label shown to the student: the part's letter (its position: A, B, ...) and the step's number in the part.
    pub fn label(&self, step: &Step) -> String {
        let pi = self.parts.iter().position(|p| p.id == step.part).unwrap_or(0);
        let n = self.steps().filter(|s| s.part == step.part).position(|s| s.id == step.id).map_or(0, |i| i + 1);
        format!("{}{}", (b'A' + (pi as u8).min(25)) as char, n)
    }
}

/// Whether a step is ticked by the student (no automatic check).
pub fn is_manual(s: &Step) -> bool { s.check.iter().all(|c| *c == Check::Manual) }

/// The project facts the checks read (made by the caller only when a check is due).
#[derive(Clone, Debug)]
pub struct Facts { pub dir: PathBuf, pub top: String, pub constraints: Option<PathBuf>, pub runs: Vec<RunSummary>, pub bit_fresh: bool, /** the saved Check Lab results (`labrun::practice_results`) */ pub practice: Vec<crate::labrun::Practice> }

fn mtime(p: &Path) -> Option<SystemTime> { crate::fsx::metadata(p).and_then(|m| m.modified()).ok() }
fn read(p: &Path) -> String { crate::fsx::read_to_string(p).unwrap_or_default() }
fn no_comments(t: &str) -> impl Iterator<Item = &str> { t.lines().map(|l| l.split("//").next().unwrap_or("")) }
fn run_time(r: &RunSummary) -> Option<SystemTime> { mtime(&r.dir.join("run.json")) }
fn newer(r: &RunSummary, files: &[PathBuf]) -> bool { match run_time(r) { Some(t) => files.iter().all(|f| mtime(f).map_or(true, |m| t >= m)), None => false } }
fn ok_run(r: &RunSummary) -> bool { r.status == "ok" && r.steps.iter().all(|s| s.rc.map_or(false, |c| c == 0)) }
/// The testbench's verdict in a simulation run's vvp log (the layout of a real run folder is checked by `p1_verdict_reads_a_real_run_folder`).
fn verdict(r: &RunSummary) -> Option<bool> {
    let s = r.steps.iter().find(|s| s.tool == "vvp")?;
    // a run folder keeps its logs at its top (runs/<id>/NN-tool.log); steps/ holds the command lines
    let t = read(&r.dir.join(&s.log));
    if t.contains("TB RESULT: PASS") { Some(true) } else if t.contains("TB RESULT: FAIL") { Some(false) } else { None }
}
/// `file` instantiates something with `.port(` (comments left out).
pub fn tb_connects(text: &str, port: &str) -> bool { let pat = format!(".{port}("); no_comments(text).any(|l| l.replace([' ', '\t'], "").contains(&pat)) }
/// The constraints text puts `port` on `pin` (and the I/O standard, if given); `#` comments left out; `[get_ports p]` or `{p}` forms.
pub fn xdc_has_pin(x: &str, port: &str, pin: &str, iostd: Option<&str>) -> bool {
    let names = [format!("[get_ports {port}]"), format!("[get_ports {{{port}}}]"), format!("{{{port}}}")];
    let lines: Vec<&str> = x.lines().map(|l| l.split('#').next().unwrap_or("")).filter(|l| names.iter().any(|n| l.contains(n.as_str()))).collect();
    let has = |k: &str, v: &str| lines.iter().any(|l| { let w: Vec<&str> = l.split(|c: char| c.is_whitespace() || c == '{' || c == '}').filter(|s| !s.is_empty()).collect(); w.windows(2).any(|p| p[0] == k && p[1] == v) });
    has("PACKAGE_PIN", pin) && iostd.map_or(true, |s| has("IOSTANDARD", s))
}

/// Whether one check holds now.
pub fn check_holds(l: &Lab, c: &Check, f: &Facts) -> bool {
    let p = |n: &String| f.dir.join(n);
    match c {
        Check::Manual => false,
        Check::Project => true,
        Check::SimPass { newer_than } => { let fs: Vec<PathBuf> = newer_than.iter().map(p).collect(); sim(f).map_or(false, |r| verdict(r) == Some(true) && newer(r, &fs)) }
        Check::SimRun { newer_than } => { let fs: Vec<PathBuf> = newer_than.iter().map(p).collect(); sim(f).map_or(false, |r| newer(r, &fs)) }
        Check::Port { file, module, name, dir, width } => crate::project::parse_ports(&read(&p(file)), module).iter().any(|x| {
            let d = if x.inout { "inout" } else if x.input { "input" } else { "output" };
            &x.name == name && d == dir && width.map_or(true, |w| w == x.width)
        }),
        Check::TbConnects { file, port } => tb_connects(&read(&p(file)), port),
        Check::Pin { port, pin, iostandard } => f.constraints.as_ref().map_or(false, |x| xdc_has_pin(&read(x), port, pin, iostandard.as_deref())),
        Check::BitFresh => f.bit_fresh,
        Check::Detected => f.runs.iter().any(|r| (r.target == "Detect Board" || r.target == "Program Device") && ok_run(r)),
        Check::Programmed => {
            let bit = f.dir.join("build").join(format!("{}.bit", l.project.top));
            f.bit_fresh && f.runs.iter().find(|r| r.target == "Program Device").map_or(false, |r| ok_run(r) && newer(r, &[bit]))
        }
        Check::Groups { tb, groups } => f.practice.iter().find(|x| x.tb == *tb).map_or(false, |x| {
            crate::labrun::practice_passes(x, groups.keys()) && practice_fingerprint(&f.dir).map_or(false, |fp| fp == x.fingerprint)
        }),
    }
}
fn sim(f: &Facts) -> Option<&RunSummary> { f.runs.iter().find(|r| r.target == "Run Simulation") }

/// Whether the lab's project is open: its top module and files.
pub fn is_lab_project(l: &Lab, f: &Facts) -> bool { f.top == l.project.top && l.project.files.iter().all(|n| f.dir.join(n).fs_is_file()) }

/// Whether a step is done now by its checks: the lab's project is open, every step it requires is done (`done`), and every check holds.
/// A manual step is never done by checks.
pub fn step_met(l: &Lab, s: &Step, f: &Facts, done: &dyn Fn(&str) -> bool) -> bool {
    if is_manual(s) || !is_lab_project(l, f) { return false; }
    s.requires.iter().all(|r| done(r)) && s.check.iter().filter(|c| **c != Check::Manual).all(|c| check_holds(l, c, f))
}

/// What a check waits for, in a sentence for the student.
pub fn hint(c: &Check) -> String {
    match c {
        Check::Manual => String::new(),
        Check::Project => "the lab's project is open".into(),
        Check::SimPass { newer_than } if newer_than.is_empty() => "a simulation ends in PASS".into(),
        Check::SimPass { newer_than } => format!("a simulation after your last change to {} ends in PASS", newer_than.join(" and ")),
        Check::SimRun { newer_than } => format!("a simulation runs after your last change to {}", newer_than.join(" and ")),
        Check::Port { file, name, dir, .. } => format!("{file} has the {dir} {name} (saved)"),
        Check::TbConnects { file, port } => format!("{file} connects {port} (saved)"),
        Check::Pin { port, pin, .. } => format!("the constraints put {port} on {pin} (saved)"),
        Check::BitFresh => "the bitstream is up to date".into(),
        Check::Detected => "Detect Board finds the board".into(),
        Check::Programmed => "Program Device loads the up-to-date bitstream".into(),
        Check::Groups { tb, groups } => format!("Check Lab with {tb} passes {} on your saved files", groups.keys().cloned().collect::<Vec<_>>().join(", ")),
    }
}

/// `similera-cli lab ...`: `validate <file.simlab>` (reads it as the program does, prints its outline and SHA-256; exit 0 valid, 1 not);
/// `builtin lab1`; `code <project-dir> [--student <id>] [--published <lab.simlab> | --lab-sha256 <hex>]` (the TA recomputes a submission's
/// code from the unzipped folder: with the lab file the submission names and, if given, with the published one; exit 0, or 1 when the
/// submitted lab file is not the published one); `submit <project-dir> --student <id> [--replace]` (the zip, as the Lab panel makes it).
/// `code` and `submit` take `--key <session key>` (the keyed code; only the key id is printed); `key new [--label <text>]` prints a new
/// random TA session key and its key id (author 2026-12-16).
pub fn lab_cli(a: &[String]) -> i32 {
    let opt = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    match (a.first().map(String::as_str), a.get(1)) {
        (Some("validate"), Some(f)) => match crate::fsx::read(f) {
            Err(e) => { eprintln!("Error: [LAB-010] cannot read {f}: {e}"); 1 }
            Ok(b) => match parse(&String::from_utf8_lossy(&b)) {
                Err(e) => { eprintln!("Error: {e}"); 1 }
                Ok(l) => {
                    let nb = l.cells.iter().filter(|c| matches!(c, Cell::Text(_) | Cell::Answer(_) | Cell::File(_) | Cell::Question(_))).count();
                    println!("{} ({} {}, format {}): {} parts, {} steps, {} notebook cells ({} take an answer)", l.title, l.id, l.version, l.format, l.parts.len(), l.steps().count(), nb, crate::notebook::answered(&l, None).1);
                    println!("SHA-256 {}  (shown on top of the Lab panel: publish it with the file; line endings do not change it)", lab_file_hash(&b));
                    for s in l.steps() { println!("  {}  {}{}", l.label(s), s.title, if is_manual(s) { "  (ticked by the student)" } else { "" }); }
                    let other: Vec<String> = l.cells.iter().filter_map(|c| if let Cell::Other { kind, id } = c { Some(format!("{id} ({kind})")) } else { None }).collect();
                    if !other.is_empty() { println!("  not shown by this SIMILERA: {}", other.join(", ")); }
                    0
                }
            },
        },
        (Some("builtin"), Some(name)) if name == "lab1" => { print!("{LAB1}"); 0 }
        (Some("verify"), Some(_)) => crate::labverify::cli(&a[1..]),
        (Some("spotcheck"), Some(_)) => crate::labverify::spotcheck_cli(&a[1..]),
        (Some("scan"), Some(_)) => crate::labverify::scan_cli(&a[1..]),
        (Some("run"), Some(_)) => crate::labrun::cli(&a[1..]),
        // the notebook report of a project folder (an unzipped submission): with the lab file it names, the student id it holds or --student
        (Some("report"), Some(dir)) => {
            let dir = Path::new(dir);
            let student = opt("--student").or_else(|| crate::fsx::read_to_string(dir.join(STUDENT_FILE)).ok()).as_deref().and_then(student_norm).unwrap_or_default();
            let Some(f) = submitted_lab_file(dir) else { eprintln!("Error: [LAB-010] no .simlab file in {}", dir.display()); return 1 };
            let (lab, bytes) = match crate::fsx::read(&f).map_err(|e| e.to_string()).and_then(|b| parse(&String::from_utf8_lossy(&b)).map(|l| (l, b)).map_err(|e| e.to_string())) { Ok(x) => x, Err(e) => { eprintln!("Error: {e}"); return 1 } };
            let vlab = with_variant(&lab, &variant_of(&lab, &student));
            let ticked: Vec<String> = opt("--ticked").map(|t| t.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
            let made = crate::timeutil::from_epoch(web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)).iso() + "Z";
            let name = f.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
            let r = crate::notebook::ReportIn { dir, lab: &vlab, lab_file: &name, lab_hash: &lab_file_hash(&bytes), student: &student, ticked: &ticked, made_utc: &made };
            match opt("--out") {
                Some(o) => match crate::fsx::write(&o, crate::notebook::report_html(&r)) { Ok(_) => { println!("{o}"); 0 } Err(e) => { eprintln!("Error: cannot write {o}: {e}"); 1 } },
                None => match crate::notebook::write_report(&r) { Ok(p) => { println!("{}", p.display()); 0 } Err(e) => { eprintln!("Error: {e}"); 1 } },
            }
        }
        // the variant of a student or team, and the plusargs for the marking testbench
        (Some("variant"), Some(f)) => {
            let Some(ids) = opt("--student").as_deref().and_then(student_norm) else { eprintln!("usage: similera-cli lab variant <lab.simlab> --student <id>[+<id>...]"); return 2 };
            match crate::fsx::read(f).map_err(|e| e.to_string()).and_then(|b| parse(&String::from_utf8_lossy(&b)).map_err(|e| e.to_string())) {
                Err(e) => { eprintln!("Error: {e}"); 1 }
                Ok(l) => { let v = variant_of(&l, &ids); println!("student: {ids}\nvariant: {}\nplusargs: {}", variant_line(&v), v.iter().map(|(k, x)| format!("+{k}={x}")).collect::<Vec<_>>().join(" ")); 0 }
            }
        }
        (Some(cmd @ ("code" | "submit")), Some(dir)) => {
            let dir = Path::new(dir);
            let typed = opt("--student").or_else(|| crate::fsx::read_to_string(dir.join(STUDENT_FILE)).ok());
            let Some(student) = typed.as_deref().and_then(student_norm) else { eprintln!("usage: similera-cli lab {cmd} <project-dir> --student <id> (letters, digits, _ and -)"); return 2 };
            let (lab, file, bytes) = match submitted_lab_file(dir) {
                Some(f) => match crate::fsx::read(&f) { Ok(b) => match parse(&String::from_utf8_lossy(&b)) { Ok(l) => (l, f.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string()), b), Err(e) => { eprintln!("Error: {e}"); return 1 } }, Err(e) => { eprintln!("Error: [LAB-010] {e}"); return 1 } },
                None => (parse(LAB1).expect("built-in"), "built-in Lab 1".into(), LAB1.as_bytes().to_vec()),
            };
            let lab_hash = lab_file_hash(&bytes);
            // the TA session key (author 2026-12-16): only its key id is printed
            let key = match opt("--key").map(|k| crate::labkey::SessionKey::new(&k, "")) { Some(Ok(k)) => Some(k), Some(Err(e)) => { eprintln!("Error: {e}"); return 2 } None => None };
            if cmd == "submit" {
                return match make_submission(dir, &SubmissionInfo { student: &student, lab: &lab, lab_file: &file, lab_hash: &lab_hash, progress: &[], key: key.as_ref() }, a.iter().any(|x| x == "--replace")) {
                    Ok((zip, h, code)) => { println!("{}\nSHA-256 {h}\nsubmission code: {code}", zip.display()); 0 }
                    Err(e) => { eprintln!("Error: {e}"); 1 }
                };
            }
            let published = match (opt("--published"), opt("--lab-sha256")) {
                (Some(p), _) => match crate::fsx::read(&p) { Ok(b) => Some(lab_file_hash(&b)), Err(e) => { eprintln!("Error: cannot read {p}: {e}"); return 2 } },
                (None, Some(h)) => Some(h.trim().to_ascii_lowercase()),
                _ => None,
            };
            match project_files(dir) {
                Err(e) => { eprintln!("Error: {e}"); 1 }
                Ok(files) => {
                    let fp = design_fingerprint(&files);
                    println!("student: {student}\nlab: {} ({file}, SHA-256 {lab_hash})\ndesign fingerprint: {fp}\nsubmission code: {}\nsubmission code (lab edition): {}", lab.id, submission_code(&student, &lab.id, &lab_hash, &fp, "full"), submission_code(&student, &lab.id, &lab_hash, &fp, "lab"));
                    if let Some(k) = &key {
                        println!("session key: key id {}\nsubmission code with the key: {}\nsubmission code with the key (lab edition): {}", k.id(), submission_code_keyed(Some(k), &student, &lab.id, &lab_hash, &fp, "full"), submission_code_keyed(Some(k), &student, &lab.id, &lab_hash, &fp, "lab"));
                    }
                    match published {
                        Some(ph) if ph != lab_hash => {
                            println!("lab_modified: the submitted lab file is not the published one\nsubmission code with the published lab file: {}\nsubmission code with the published lab file (lab edition): {}", submission_code(&student, &lab.id, &ph, &fp, "full"), submission_code(&student, &lab.id, &ph, &fp, "lab"));
                            if let Some(k) = &key { println!("submission code with the key and the published lab file: {}\nsubmission code with the key and the published lab file (lab edition): {}", submission_code_keyed(Some(k), &student, &lab.id, &ph, &fp, "full"), submission_code_keyed(Some(k), &student, &lab.id, &ph, &fp, "lab")); }
                            1
                        }
                        Some(_) => { println!("lab file: the published one"); 0 }
                        None => 0,
                    }
                }
            }
        }
        // a new TA session key (author 2026-12-16): printed once, never stored by SIMILERA
        (Some("key"), Some(sub)) if sub == "new" => match crate::labkey::generate() {
            Err(e) => { eprintln!("Error: {e}"); 1 }
            Ok(k) => {
                let label = opt("--label").unwrap_or_default();
                let sk = match crate::labkey::SessionKey::new(&k, &label) { Ok(x) => x, Err(e) => { eprintln!("Error: {e}"); return 1 } };
                println!("key: {k}\nkey_id: {}\nkeys file line: {k}{}{}", sk.id(), if label.trim().is_empty() { "" } else { "  " }, label.trim());
                eprintln!("Give this key to the TAs of this session only (80 bits from the system's random number generator). SIMILERA does not store it: keep it in the instructor's keys file for lab verify --keys.");
                0
            }
        },
        _ => { eprintln!("usage: similera-cli lab validate <file.simlab> | lab builtin lab1 | lab code <project-dir> [--student <id>] [--published <lab.simlab> | --lab-sha256 <hex>] [--key <session key>] | lab submit <project-dir> --student <id> [--replace] [--key <session key>] | lab key new [--label <text>] | lab verify <zips|folder>... [--keys <file>] ... | lab report <project-dir> [--student <id>] [--ticked a1,a2] [--out <file.html>]"); 2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runlog::StepSummary;

    fn tmp(name: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("similera-lab-{name}-{}", std::process::id())); let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap(); d }

    /// P1: the built-in Lab 1 reads, with the 16 steps of G-05 and their labels A1..A9, B1..B7.
    #[test]
    fn p1_builtin_lab1_reads() {
        let l = parse(LAB1).unwrap();
        assert_eq!((l.id.as_str(), l.parts.len(), l.steps().count()), ("lab1", 2, 16));
        let labels: Vec<String> = l.steps().map(|s| l.label(s)).collect();
        assert_eq!(labels.first().map(String::as_str), Some("A1"));
        assert_eq!(labels[8], "A9"); assert_eq!(labels[9], "B1"); assert_eq!(labels[15], "B7");
        assert!(l.steps().all(|s| s.body.ends_with('.') || s.body.ends_with('?')));
        assert_eq!(l.steps().filter(|s| is_manual(s)).count(), 5, "A2 A4 A5 A6 B5");
    }

    /// P2 Check Lab: the `groups` check reads with its keys, refuses bad groups, weights and testbench names, and holds only while the
    /// saved practice result passes every named group, has no flag and matches the files as they are now.
    #[test]
    fn p2_groups_check() {
        let step = |chk: &str| LAB1.replacen("\"kind\": \"bit_fresh\" }", &format!("\"kind\": \"bit_fresh\" }}, {chk}"), 1);
        let good = r#"{ "kind": "groups", "tb": "tb_led4_practice.sv", "groups": { "count": 20, "hold": 10 } }"#;
        let l = parse(&step(good)).unwrap();
        let s = l.steps().find(|s| s.check.iter().any(|c| matches!(c, Check::Groups { .. }))).unwrap().clone();
        for bad in [r#"{ "kind": "groups", "tb": "tb.sv", "groups": {} }"#, r#"{ "kind": "groups", "tb": "tb.sv", "groups": { "Bad": 1 } }"#,
            r#"{ "kind": "groups", "tb": "tb.sv", "groups": { "a": 0 } }"#, r#"{ "kind": "groups", "tb": "../tb.sv", "groups": { "a": 1 } }"#,
            r#"{ "kind": "groups", "tb": "tb.txt", "groups": { "a": 1 } }"#, r#"{ "kind": "groups", "tb": "tb.sv", "groups": { "a": 1 }, "x": 1 }"#] {
            assert_eq!(parse(&step(bad)).unwrap_err().id, "LAB-010", "{bad}");
        }
        let c = s.check.iter().find(|c| matches!(c, Check::Groups { .. })).unwrap();
        assert!(hint(c).contains("count, hold"), "{}", hint(c));
        let d = tmp("groups");
        crate::fsx::write(d.join("similera.proj"), "format=1\nname=led4\ntop=led4\n").unwrap();
        crate::fsx::write(d.join("led4.v"), "module led4; endmodule\n").unwrap();
        let fp = design_fingerprint(&project_files(&d).unwrap());
        let pr = |groups: &[(&str, &str)], flags: &[&str], fp: &str| crate::labrun::Practice { tb: "tb_led4_practice.sv".into(), fingerprint: fp.into(), when: String::new(), status: "ok".into(),
            groups: groups.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), flags: flags.iter().map(|x| x.to_string()).collect(), compile_errors: vec![] };
        let mut f = fx(&d, "led4", vec![], false, None);
        assert!(!check_holds(&l, c, &f), "no result yet");
        f.practice = vec![pr(&[("count", "PASS"), ("hold", "PASS")], &[], &fp)];
        assert!(check_holds(&l, c, &f));
        f.practice = vec![pr(&[("count", "PASS"), ("hold", "FAIL got 3")], &[], &fp)];
        assert!(!check_holds(&l, c, &f), "a group failed");
        f.practice = vec![pr(&[("count", "PASS"), ("hold", "PASS")], &["untrusted(led4.v:3:$display)"], &fp)];
        assert!(!check_holds(&l, c, &f), "a flag");
        f.practice = vec![pr(&[("count", "PASS"), ("hold", "PASS")], &[], &fp)];
        crate::fsx::write(d.join("led4.v"), "module led4; wire x; endmodule\n").unwrap();
        assert!(!check_holds(&l, c, &f), "the files changed after the run");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    /// P1: strict reading: an unknown key anywhere, a newer format, a duplicate id, an unknown required step, an unknown action or a path
    /// outside the project are refused with their message id; an unknown cell kind is kept.
    #[test]
    fn p1_strict_reading() {
        let ok = |t: &str| parse(t);
        let base = LAB1.to_string();
        assert_eq!(ok(&base.replacen("\"format\": 1", "\"format\": 2", 1)).unwrap_err().id, "LAB-010");
        assert_eq!(ok(&base.replacen("\"version\": \"1.1\"", "\"version\": \"1.1\", \"colour\": 1", 1)).unwrap_err().id, "LAB-010");
        assert_eq!(ok(&base.replacen("\"kind\": \"bit_fresh\"", "\"kind\": \"bit_fresh\", \"x\": 1", 1)).unwrap_err().id, "LAB-010", "unknown key in a check");
        assert_eq!(ok(&base.replacen("\"kind\": \"detected\"", "\"kind\": \"detectd\"", 1)).unwrap_err().id, "LAB-010", "unknown check kind");
        assert_eq!(ok(&base.replacen("\"id\": \"a2\"", "\"id\": \"a1\"", 1)).unwrap_err().id, "LAB-011");
        assert_eq!(ok(&base.replacen("\"requires\": [\"b1\"]", "\"requires\": [\"b9\"]", 1)).unwrap_err().id, "LAB-017");
        assert_eq!(ok(&base.replacen("\"do\": \"wave\"", "\"do\": \"dance\"", 1)).unwrap_err().id, "LAB-010");
        assert_eq!(ok(&base.replacen("\"open:led4.v\"", "\"open:../x.v\"", 1)).unwrap_err().id, "LAB-010");
        assert_eq!(ok("not json").unwrap_err().id, "LAB-010");
        let other = base.replacen("\"cells\": [", "\"cells\": [\n    { \"kind\": \"kmap\", \"id\": \"k1\", \"vars\": [\"a\", \"b\"] },", 1);
        let l = ok(&other).unwrap();
        assert!(matches!(&l.cells[0], Cell::Other { kind, id } if kind == "kmap" && id == "k1"));
        assert_eq!(l.steps().count(), 16);
    }

    /// The TA's file: lab.simlab first, then the other .simlab files by name; other files are not labs; the hash is of the bytes.
    #[test]
    fn ta_lab_files_and_hash() {
        let d = tmp("files");
        assert!(project_labs(&d).is_empty());
        for n in ["b.simlab", "c.SIMLAB", "a.simlab", "notes.txt"] { crate::fsx::write(d.join(n), "{}").unwrap(); }
        crate::fsx::write(d.join(PROJECT_LAB), "{}").unwrap();
        let names: Vec<String> = project_labs(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names.first().map(String::as_str), Some(PROJECT_LAB));
        assert_eq!(names.len(), 4, "{names:?}");
        assert!(!names.iter().any(|n| n.ends_with(".txt")));
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    /// Make Submission (report 76 fix a, b, e, h): the zip beside the project with SUBMISSION.txt; the code is computed from the bytes in
    /// the zip, so the same code comes back from the zip's files; it covers memory files, subfolders and similera.proj but not
    /// SUBMISSION.txt, the student file or lab files; line endings do not matter, one character does; the id is normalised; an existing zip
    /// is kept unless replaced.
    #[test]
    fn submission_zip_and_code() {
        let base = tmp("submit");
        let dir = base.join("led4");
        crate::newproject::create(&crate::newproject::NewSpec::new(dir.clone(), "led4")).unwrap();
        crate::fsx::create_dir_all(dir.join("mem")).unwrap();
        crate::fsx::write(dir.join("mem").join("rom.hex"), "00\n01\n").unwrap();
        let lab = parse(LAB1).unwrap();
        let lh = lab_file_hash(LAB1.as_bytes());
        let info = SubmissionInfo { student: " u2006001 ", lab: &lab, lab_file: "built-in Lab 1", lab_hash: &lh, progress: &["a1".into()], key: None };
        let (zip, zh, code) = make_submission(&dir, &info, false).unwrap();
        assert_eq!(zip, base.join("U2006001-lab1.zip"), "the id trimmed and upper-case");
        assert_eq!(zh, sha256(&crate::fsx::read(&zip).unwrap()));
        assert_eq!(code_norm(&code).as_deref(), Some(code.as_str()), "{code}");
        assert_eq!(code.len(), 25);
        assert!(make_submission(&dir, &info, false).is_err(), "an existing zip is not overwritten");
        assert!(make_submission(&dir, &info, true).is_ok());
        let txt = crate::fsx::read_to_string(dir.join(SUBMISSION_TXT)).unwrap();
        assert!(txt.contains(&format!("submission code: {code}")) && txt.contains("student: U2006001") && txt.contains("mem/rom.hex") && txt.contains("similera.proj"));
        assert!(txt.contains("made (UTC): ") && txt.lines().any(|l| l.starts_with("made (UTC): ") && l.ends_with('Z')));
        // the same code from the zip's own files
        let src = crate::datapack::Source::open(&zip).unwrap();
        let entries: Vec<(String, Vec<u8>)> = src.entries.iter().filter_map(|e| {
            let rel = e.path.split_once('/')?.1.to_string();
            let mut d = vec![];
            src.read(e, None, &mut |b| { d.extend_from_slice(b); Ok(()) }).ok()?;
            Some((rel, d))
        }).collect();
        assert_eq!(submission_code("U2006001", "lab1", &lh, &design_fingerprint(&entry_hashes(&entries)), crate::EDITION), code, "recomputed from the zip");
        let fp = design_fingerprint(&project_files(&dir).unwrap());
        assert_eq!(submission_code("U2006001", "lab1", &lh, &fp, crate::EDITION), code, "recomputed from the folder");
        assert_ne!(submission_code("U2006002", "lab1", &lh, &fp, crate::EDITION), code, "another student");
        assert_ne!(submission_code("U2006001", "lab1", "other", &fp, crate::EDITION), code, "another lab file");
        // DEC-120: the lab edition's code differs from the full edition's for the same inputs; the full one is the code of before
        assert_ne!(submission_code("U2006001", "lab1", &lh, &fp, "lab"), submission_code("U2006001", "lab1", &lh, &fp, "full"), "lab and full editions give different codes");
        // files that do not count, and files that do
        crate::fsx::write(dir.join(STUDENT_FILE), "U2006001\n").unwrap();
        crate::fsx::write(dir.join("other.simlab"), "{}").unwrap();
        assert_eq!(design_fingerprint(&project_files(&dir).unwrap()), fp);
        crate::fsx::write(dir.join("mem").join("rom.hex"), "00\n02\n").unwrap();
        assert_ne!(design_fingerprint(&project_files(&dir).unwrap()), fp, "a memory file in a subfolder counts");
        crate::fsx::write(dir.join("mem").join("rom.hex"), "00\r\n01\r\n").unwrap();
        assert_eq!(design_fingerprint(&project_files(&dir).unwrap()), fp, "line endings do not count");
        let p = dir.join("similera.proj");
        let pt = crate::fsx::read_to_string(&p).unwrap();
        crate::fsx::write(&p, format!("{pt}exclude=led4.v\n")).unwrap();
        assert_ne!(design_fingerprint(&project_files(&dir).unwrap()), fp, "similera.proj counts");
        assert!(make_submission(&dir, &SubmissionInfo { student: "a b", ..info }, true).is_err(), "two ids in an individual lab");
        let _ = crate::fsx::remove_dir_all(&base);
    }

    /// Variants: the same ids give the same values, the text and checks take them, SUBMISSION.txt records them; an unknown {v:...} is
    /// refused.
    #[test]
    fn variants_per_student() {
        let src = LAB1.replacen("\"project\":", "\"variants\": { \"pin\": [\"J15\", \"L16\", \"M13\"], \"op\": [\"add\", \"sub\"] }, \"project\":", 1)
            .replace("\"pin\": \"J15\"", "\"pin\": \"{v:pin}\"").replace("put sw0 on J15", "put sw0 on {v:pin}");
        let l = parse(&src).unwrap();
        let a = variant_of(&l, "2006001");
        assert_eq!(a, variant_of(&l, "2006001"), "fixed by the ids");
        assert!(["J15", "L16", "M13"].contains(&a["pin"].as_str()) && ["add", "sub"].contains(&a["op"].as_str()));
        let spread: std::collections::BTreeSet<String> = (0..40).map(|i| variant_of(&l, &format!("20060{i:02}"))["pin"].clone()).collect();
        assert_eq!(spread.len(), 3, "the students spread over the values");
        let v = with_variant(&l, &a);
        let b4 = v.steps().find(|s| s.id == "b4").unwrap();
        assert!(b4.body.contains(&format!("put sw0 on {}", a["pin"])));
        assert!(matches!(&b4.check[0], Check::Pin { pin, .. } if *pin == a["pin"]));
        assert_eq!(parse(&LAB1.replace("put sw0 on J15", "put sw0 on {v:nope}")).unwrap_err().id, "LAB-010", "unknown variant");
        let txt = submission_text(&SubmissionInfo { student: "2006001", lab: &l, lab_file: "x", lab_hash: "h", progress: &[], key: None }, &[], "t");
        assert!(txt.contains(&format!("variant: {}", variant_line(&a))));
    }

    /// The code's check character catches a mistyped character; case, spaces and look-alike letters are forgiven.
    #[test]
    fn submission_code_check_character() {
        let c = submission_code("U1", "lab1", "h", "f", "full");
        assert_eq!(code_norm(&c.to_lowercase().replace('-', " ")), Some(c.clone()));
        let mut bad: Vec<char> = c.chars().collect();
        bad[2] = if bad[2] == 'A' { 'B' } else { 'A' };
        assert_eq!(code_norm(&bad.iter().collect::<String>()), None, "one wrong character");
        let mut swap: Vec<char> = c.chars().collect();
        if swap[0] != swap[1] { swap.swap(0, 1); assert_eq!(code_norm(&swap.iter().collect::<String>()), None, "two swapped characters"); }
        assert_eq!(code_norm("short"), None);
        assert!(c.chars().all(|x| x.is_ascii_digit() || x.is_ascii_uppercase() || "$%*+-./: ".contains(x)), "inside the QR alphanumeric set: {c}");
        let mut l = parse(LAB1).unwrap();
        l.signoff_form = Some("https://forms.office.com/r/X?a=%7Bstudent%7D&b={lab}&c=%7Bcode%7D".into());
        assert_eq!(signoff_url(&l, "U1", "AB-C+").as_deref(), Some("https://forms.office.com/r/X?a=U1&b=lab1&c=AB-C%2B"));
        assert_eq!(parse(&LAB1.replacen("\"project\":", "\"signoff_form\": \"http://x/{code}\", \"project\":", 1)).unwrap_err().id, "LAB-010", "https only");
        assert_eq!(lab_file_hash(b"a\r\nb"), lab_file_hash(b"a\nb"));
        assert_eq!(student_norm(" ab_1 ").as_deref(), Some("AB_1")); assert_eq!(student_norm("a b").as_deref(), Some("A+B"));
        assert_eq!(student_norm("2006002, 2006001+2006002").as_deref(), Some("2006001+2006002"), "sorted, no repeats");
        assert_eq!(student_norm("a!b"), None);
        let mut l = parse(LAB1).unwrap();
        assert!(ids_for(&l, "a b").is_err(), "individual lab: one id");
        l.work = Some("team".into());
        assert_eq!(ids_for(&l, "b a").as_deref(), Ok("A+B"));
        assert!(ids_for(&l, "a b c d").is_err(), "at most 3");
        assert_eq!(parse(&LAB1.replacen("\"project\":", "\"work\": \"pairs\", \"project\":", 1)).unwrap_err().id, "LAB-010");
    }

    /// P1: the text checks of the vocabulary: ports through parse_ports, testbench connections and pins with comments left out.
    #[test]
    fn p1_text_checks() {
        assert!(tb_connects("led4 #(.W(6)) dut (.clk(clk), .sw0(1'b0), .led(led));", "sw0"));
        assert!(!tb_connects("// .sw0(1'b0)\nled4 dut (.clk(clk));", "sw0"));
        assert!(xdc_has_pin("set_property PACKAGE_PIN J15 [get_ports sw0]", "sw0", "J15", None));
        assert!(xdc_has_pin("set_property -dict { PACKAGE_PIN J15 IOSTANDARD LVCMOS33 } [get_ports {sw0}]", "sw0", "J15", Some("LVCMOS33")));
        assert!(!xdc_has_pin("set_property PACKAGE_PIN J15 [get_ports sw0]", "sw0", "J15", Some("LVCMOS33")));
        assert!(!xdc_has_pin("# set_property PACKAGE_PIN J15 [get_ports sw0]", "sw0", "J15", None));
        assert!(!xdc_has_pin("set_property PACKAGE_PIN L16 [get_ports sw0]", "sw0", "J15", None));
        assert!(!xdc_has_pin("set_property PACKAGE_PIN J15 [get_ports sw01]", "sw0", "J15", None));
    }

    fn run(dir: &Path, id: &str, target: &str, tools: &[(&str, i32)], vvp: Option<&str>) -> RunSummary {
        let rd = dir.join("runs").join(id);
        crate::fsx::create_dir_all(rd.join("steps")).unwrap();
        if let Some(t) = vvp { crate::fsx::write(rd.join("02-vvp.log"), t).unwrap(); }
        crate::fsx::write(rd.join("run.json"), "{}").unwrap();
        let steps = tools.iter().enumerate().map(|(n, (t, rc))| StepSummary { n: n as u32 + 1, tool: t.to_string(), log: format!("{:02}-{t}.log", n + 1), rc: Some(*rc), secs: 0.1, lines: 0, dropped: 0 }).collect();
        RunSummary { id: id.into(), dir: rd, target: target.into(), top: "led4".into(), status: "ok".into(), started: String::new(), secs: 0.1, steps, verbosity: "normal".into() }
    }
    fn fx(d: &Path, top: &str, runs: Vec<RunSummary>, bit_fresh: bool, constraints: Option<PathBuf>) -> Facts { Facts { dir: d.to_path_buf(), top: top.into(), constraints, runs, bit_fresh, practice: vec![] } }

    /// P1: the verdict is read where `runlog` writes the log: a run folder made by `runlog::Run`, as the flow makes it.
    #[test]
    fn p1_verdict_reads_a_real_run_folder() {
        let d = tmp("realrun");
        let mut r = crate::runlog::Run::create(&d, "Run Simulation", "led4").unwrap();
        let lg = r.begin_step("vvp").unwrap();
        lg.push_raw(b"TB RESULT: PASS (199 checks)\n", false);
        r.end_step(&lg, Some(0), 0.1);
        drop(lg);
        r.finish("ok", None);
        let runs = crate::runlog::list_runs(&d);
        assert_eq!(runs.len(), 1);
        assert_eq!(verdict(&runs[0]), Some(true), "log file {:?}", runs[0].steps.iter().map(|s| s.log.clone()).collect::<Vec<_>>());
        let _ = crate::fsx::remove_dir_all(&d);
    }

    /// P1: the G-05 behaviour of every Lab 1 step, now from the data file (the former `g05_checks_from_the_project`).
    #[test]
    fn p1_lab1_checks_from_the_project() {
        let l = parse(LAB1).unwrap();
        let st: Vec<&Step> = l.steps().collect();
        let none = |_: &str| false;
        // a required step counts when it is met now (the panel also counts steps ticked earlier)
        let met = |i: usize, f: &Facts| { let live = |id: &str| l.steps().find(|s| s.id == id).map_or(false, |s| step_met(&l, s, f, &none)); step_met(&l, st[i], f, &live) };
        let d = tmp("checks");
        let ms = || std::thread::sleep(std::time::Duration::from_millis(30));
        let sim = |id: &str, out: &str| run(&d, id, "Run Simulation", &[("iverilog", 0), ("vvp", 0)], Some(out));
        assert!(!met(0, &fx(&d, "led4", vec![], false, None)), "no led4 files yet");
        crate::fsx::write(d.join("led4.v"), "module led4 (input wire clk, output wire [3:0] led);\nendmodule\n").unwrap();
        crate::fsx::write(d.join("tb_led4.sv"), "led4 #(.W(6)) dut (.clk(clk), .led(led));\n").unwrap();
        let other = fx(&d, "mini_cpu", vec![], true, None);
        assert!(!met(0, &other) && !met(6, &other), "another top is not the lab");
        let f0 = fx(&d, "led4", vec![], false, None);
        assert!(met(0, &f0) && !met(2, &f0) && !met(1, &f0), "project yes; simulation no; manual never");
        ms();
        let pass = sim("r1", "TB RESULT: PASS (199 checks)\n");
        let f = fx(&d, "led4", vec![pass.clone()], false, None);
        assert!(met(2, &f) && !met(10, &f), "A3 pass; B2 needs the sw0 edit");
        assert!(!met(2, &fx(&d, "led4", vec![sim("r2", "TB RESULT: FAIL (184 errors)\n")], false, None)));
        ms();
        crate::fsx::write(d.join("led4.v"), "module led4 (\n  input wire clk,\n  input wire sw0,\n  output wire [3:0] led);\nendmodule\n").unwrap();
        let f = fx(&d, "led4", vec![pass], false, None);
        assert!(met(9, &f) && !met(10, &f), "B1 yes; B2 needs a newer simulation");
        ms();
        let f = fx(&d, "led4", vec![sim("r3", "TB RESULT: FAIL (184 errors)\n")], false, None);
        assert!(met(10, &f) && !met(11, &f), "B2 yes (any result); B3 no");
        assert!(!step_met(&l, st[10], &f, &none), "B2 requires B1 done");
        crate::fsx::write(d.join("tb_led4.sv"), "led4 #(.W(6)) dut (.clk(clk), .sw0(1'b0), .led(led));\n").unwrap();
        ms();
        assert!(met(11, &fx(&d, "led4", vec![sim("r4", "TB RESULT: PASS (199 checks)\n")], false, None)));
        let x = d.join("led4.xdc");
        crate::fsx::write(&x, "set_property PACKAGE_PIN J15 [get_ports sw0]\n").unwrap();
        assert!(met(12, &fx(&d, "led4", vec![], false, Some(x.clone()))));
        crate::fsx::create_dir_all(d.join("build")).unwrap();
        crate::fsx::write(d.join("build").join("led4.bit"), "bit").unwrap();
        ms();
        let hw = vec![run(&d, "r6", "Program Device", &[("ofl", 0), ("ofl", 0)], None), run(&d, "r5", "Detect Board", &[("ofl", 0)], None)];
        let f = fx(&d, "led4", hw.clone(), true, None);
        assert!(met(6, &f) && met(7, &f) && met(8, &f));
        assert!(!met(14, &f) && !met(15, &f), "part B's build and load need B1 and B4 done");
        assert!(met(14, &fx(&d, "led4", hw.clone(), true, Some(x.clone()))) && met(15, &fx(&d, "led4", hw.clone(), true, Some(x.clone()))));
        assert!(!met(8, &fx(&d, "led4", hw, false, None)), "an out-of-date bitstream is not the lab's");
        let bad = fx(&d, "led4", vec![run(&d, "r7", "Program Device", &[("ofl", 0), ("ofl", 1)], None)], true, None);
        assert!(!met(8, &bad) && !met(7, &bad), "a failed load is neither");
        let _ = crate::fsx::remove_dir_all(&d);
    }
}
